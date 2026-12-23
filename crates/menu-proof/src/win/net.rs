//! Reaching out: TCP and UDP sockets, listening, name lookups (by Winsock and by the DNS client's own call), a local
//! RPC call, and named pipes (as a client, through the network redirector, and as a server).

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_CONNECTED, GENERIC_READ, GENERIC_WRITE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::NetworkManagement::Dns::{
    DnsFree, DnsFreeRecordList, DnsQuery_W, DNS_QUERY_STANDARD, DNS_RECORDA, DNS_TYPE_A,
};
use windows_sys::Win32::Networking::WinSock::{
    accept, bind, closesocket, connect as socket_connect, getsockopt, ioctlsocket, listen as socket_listen, recvfrom,
    select, sendto, socket, FreeAddrInfoW, GetAddrInfoW, WSAGetLastError, WSAStartup, ADDRINFOW, AF_INET, AF_INET6,
    AF_UNSPEC, AI_NUMERICHOST, FD_SET, FIONBIO, INVALID_SOCKET, IN_ADDR, IN_ADDR_0, IPPROTO_TCP, IPPROTO_UDP,
    SOCKADDR, SOCKADDR_IN, SOCKADDR_STORAGE, SOCKET, SOCKET_ERROR, SOCK_DGRAM, SOCK_STREAM, SOL_SOCKET, SO_ERROR,
    TIMEVAL, WSADATA, WSAEACCES, WSAECONNRESET, WSAETIMEDOUT, WSAEWOULDBLOCK,
};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, OPEN_EXISTING, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Rpc::{
    RpcBindingFree, RpcBindingFromStringBindingW, RpcMgmtIsServerListening, RpcStringBindingComposeW,
    RpcStringFreeW, RPC_S_OK,
};
use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent, WaitForSingleObject};

use super::{last_error, now_ms, sleep_ms, z, zs, Handle};
use crate::probe::Report;

/// How long one `connect` try may take in all, and how long `udpask` waits for an answer.
const CONNECT_MS: u64 = 5000;
const ANSWER_MS: u64 = 3000;
/// The longest `listen` waits in one `select`, so that its end comes on time.
const LISTEN_SLICE_MS: u64 = 200;
/// How long `pipeserve` holds a client before it disconnects it, so that the client's open and close have ended.
const CLIENT_HOLD_MS: u32 = 500;
/// The DNS question `udpask` sends: the A record of example.com, a fixed id, recursion asked.
const QUESTION: [u8; 29] = [
    0x4c, 0x7a, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 7, b'e', b'x', b'a', b'm', b'p', b'l',
    b'e', 3, b'c', b'o', b'm', 0, 0x00, 0x01, 0x00, 0x01,
];

/// The calling thread's last socket error.
fn wsa_error() -> u32 {
    // SAFETY: WSAGetLastError takes nothing and reads the calling thread's last socket error.
    unsafe { WSAGetLastError() as u32 }
}

/// Winsock 2.2 started for this process (never stopped: the process ends soon after); the error code otherwise.
fn wsa_start() -> Result<(), u32> {
    let mut data = WSADATA::default();
    // SAFETY: `data` receives the implementation's details.
    let e = unsafe { WSAStartup(0x0202, &mut data) };
    if e != 0 {
        return Err(e as u32);
    }
    Ok(())
}

/// A socket, closed when dropped.
struct Socket(SOCKET);

impl Socket {
    /// A new socket; the socket error otherwise.
    fn new(family: i32, kind: i32, protocol: i32) -> Result<Socket, u32> {
        // SAFETY: socket takes three numbers and returns a socket or INVALID_SOCKET.
        let s = unsafe { socket(family, kind, protocol) };
        if s == INVALID_SOCKET {
            return Err(wsa_error());
        }
        Ok(Socket(s))
    }

    /// Closes the socket; the socket error when Winsock did not take it back.
    fn close(self) -> Result<(), u32> {
        let s = self.0;
        std::mem::forget(self);
        // SAFETY: `s` was owned by the `Socket` just forgotten and is closed once, here.
        if unsafe { closesocket(s) } == SOCKET_ERROR {
            return Err(wsa_error());
        }
        Ok(())
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        // SAFETY: the socket is owned by this value and closed once, here.
        unsafe { closesocket(self.0) };
    }
}

/// One address a lookup gave, copied out of Winsock's list.
struct Address {
    family: i32,
    kind: i32,
    protocol: i32,
    storage: SOCKADDR_STORAGE,
    len: usize,
}

impl Address {
    fn ptr(&self) -> *const SOCKADDR {
        (&self.storage as *const SOCKADDR_STORAGE).cast()
    }

    fn bytes(&self) -> &[u8] {
        storage_bytes(&self.storage)
    }
}

/// The bytes of an address's storage.
fn storage_bytes(s: &SOCKADDR_STORAGE) -> &[u8] {
    // SAFETY: the storage is a plain structure of this size, borrowed for the slice's life.
    unsafe {
        std::slice::from_raw_parts((s as *const SOCKADDR_STORAGE).cast::<u8>(), std::mem::size_of::<SOCKADDR_STORAGE>())
    }
}

/// `GetAddrInfoW` of `host` (NUL-terminated) and `port` (NUL-terminated, or none); the addresses in order, or the
/// lookup's error code.
fn lookup(
    host: &[u16],
    port: Option<&[u16]>,
    family: u16,
    kind: i32,
    protocol: i32,
    flags: u32,
) -> Result<Vec<Address>, u32> {
    let hints = ADDRINFOW {
        ai_flags: flags as i32,
        ai_family: i32::from(family),
        ai_socktype: kind,
        ai_protocol: protocol,
        ..Default::default()
    };
    let mut list: *mut ADDRINFOW = null_mut();
    let service = port.map_or(null(), <[u16]>::as_ptr);
    // SAFETY: the names are NUL-terminated (the service may be null); `list` receives Winsock's list.
    let e = unsafe { GetAddrInfoW(host.as_ptr(), service, &hints, &mut list) };
    if e != 0 {
        return Err(e as u32);
    }
    let mut out = Vec::new();
    let mut at = list;
    // SAFETY: `at` is null (the list's end) or a node of the list GetAddrInfoW gave, which is freed only after the
    // loop.
    while let Some(node) = unsafe { at.as_ref() } {
        let mut storage = SOCKADDR_STORAGE::default();
        let len = node.ai_addrlen.min(std::mem::size_of::<SOCKADDR_STORAGE>());
        if !node.ai_addr.is_null() {
            // SAFETY: the node's address holds `ai_addrlen` bytes; at most the storage's size is copied into it.
            unsafe {
                let to = (&mut storage as *mut SOCKADDR_STORAGE).cast::<u8>();
                std::ptr::copy_nonoverlapping(node.ai_addr.cast::<u8>(), to, len)
            };
        }
        out.push(Address { family: node.ai_family, kind: node.ai_socktype, protocol: node.ai_protocol, storage, len });
        at = node.ai_next;
    }
    // SAFETY: the list was given by GetAddrInfoW and is freed once, here; nothing of it is used after.
    unsafe { FreeAddrInfoW(list) };
    Ok(out)
}

/// A set of sockets for `select`.
fn set_of(sockets: &[SOCKET]) -> FD_SET {
    let mut set = FD_SET::default();
    for (slot, s) in set.fd_array.iter_mut().zip(sockets) {
        *slot = *s;
    }
    set.fd_count = sockets.len().min(set.fd_array.len()) as u32;
    set
}

/// Whether `s` is in a set `select` gave back.
fn in_set(set: &FD_SET, s: SOCKET) -> bool {
    set.fd_array.iter().take(set.fd_count as usize).any(|x| *x == s)
}

/// `select` over the given sets, waiting at most `ms`; the count of sockets ready, or the socket error.
fn wait(
    read: Option<&mut FD_SET>,
    write: Option<&mut FD_SET>,
    except: Option<&mut FD_SET>,
    ms: u64,
) -> Result<i32, u32> {
    let tv = TIMEVAL { tv_sec: (ms / 1000) as i32, tv_usec: ((ms % 1000) * 1000) as i32 };
    let ptr = |s: Option<&mut FD_SET>| s.map_or(null_mut(), |s| s as *mut FD_SET);
    // SAFETY: each set is null or a set of open sockets; `tv` bounds the wait.
    let r = unsafe { select(0, ptr(read), ptr(write), ptr(except), &tv) };
    if r == SOCKET_ERROR {
        return Err(wsa_error());
    }
    Ok(r)
}

/// A socket verb's failure: its code, and the step that failed when it is not the call under test.
type Failure = (u32, Option<&'static str>);

/// The answer for a socket verb's failure: the call under test may read refused, a named step never does.
fn failed((code, step): Failure) -> Report {
    match step {
        Some(step) => Report::step(code, step),
        None => Report::socket_fail(code),
    }
}

/// One connect to HOST:PORT, each address in turn, 5 s in all: Ok as soon as one address connected, whatever an
/// earlier one said. Else a refusal of any address's connect (10013), or the last address's failure. A lookup that
/// failed, or gave no address (code 0), is the step `lookup`; a socket that could not be made ready, `socket`.
fn connect_try(host: &[u16], port: &[u16]) -> Result<(), Failure> {
    let addresses =
        lookup(host, Some(port), AF_UNSPEC, SOCK_STREAM, IPPROTO_TCP, 0).map_err(|e| (e, Some("lookup")))?;
    let deadline = now_ms() + CONNECT_MS;
    let mut last: Failure = (0, Some("lookup"));
    let refused: Failure = (WSAEACCES as u32, None);
    let mut denied = false;
    for a in &addresses {
        let t = now_ms();
        denied |= last == refused; // the previous address was refused: that stands over a later one's failure
        let s = match Socket::new(a.family, a.kind, a.protocol) {
            Ok(s) => s,
            Err(e) => {
                last = (e, Some("socket"));
                continue;
            }
        };
        let mut nonblocking = 1u32;
        // SAFETY: the socket is open; FIONBIO takes a pointer to a nonzero value to make it non-blocking.
        if unsafe { ioctlsocket(s.0, FIONBIO, &mut nonblocking) } == SOCKET_ERROR {
            last = (wsa_error(), Some("socket"));
            continue;
        }
        // SAFETY: the socket is open; the address is `len` bytes of a SOCKADDR of the socket's family.
        if unsafe { socket_connect(s.0, a.ptr(), a.len as i32) } == 0 {
            return Ok(());
        }
        let e = wsa_error();
        if e != WSAEWOULDBLOCK as u32 {
            last = (e, None);
        } else if t >= deadline {
            last = (WSAETIMEDOUT as u32, None);
        } else {
            let (mut w, mut x) = (set_of(&[s.0]), set_of(&[s.0]));
            // The wait and the read of its result are the connect's own end, so they name no step.
            match wait(None, Some(&mut w), Some(&mut x), deadline - t) {
                Err(e) => last = (e, None),
                Ok(0) => last = (WSAETIMEDOUT as u32, None),
                Ok(_) => {
                    let mut error = 0i32;
                    let mut len = 4i32;
                    // SAFETY: the socket is open; `error` is four bytes, the length passed.
                    let r = unsafe { getsockopt(s.0, SOL_SOCKET, SO_ERROR, (&mut error as *mut i32).cast(), &mut len) };
                    if r == SOCKET_ERROR {
                        last = (wsa_error(), None);
                    } else if error != 0 {
                        last = (error as u32, None);
                    } else {
                        return Ok(());
                    }
                }
            }
        }
    }
    Err(if denied { refused } else { last })
}

/// `connect HOST PORT`: one connect, 5 s in all.
pub(crate) fn connect(host: &[u16], port: &[u16]) -> Report {
    if let Err(e) = wsa_start() {
        return Report::step(e, "start");
    }
    match connect_try(&z(host), &z(port)) {
        Ok(()) => Report::ok(None),
        Err(f) => failed(f),
    }
}

/// `connect HOST PORT SECONDS`: a connect once a second for SECONDS; always ok, `n=` the connects that worked.
pub(crate) fn connect_retry(host: &[u16], port: &[u16], seconds: u64) -> Report {
    if let Err(e) = wsa_start() {
        return Report::step(e, "start");
    }
    let (host, port) = (z(host), z(port));
    let end = now_ms() + seconds * 1000;
    let mut n = 0i64;
    while now_ms() < end {
        let t = now_ms();
        if connect_try(&host, &port).is_ok() {
            n += 1;
        }
        let took = now_ms() - t;
        if took < 1000 {
            sleep_ms((1000 - took) as u32);
        }
    }
    Report::ok(Some(n))
}

/// The first address of a UDP lookup and a socket for it. A lookup that worked and gave no address is its own code, 0.
fn udp_socket(host: &[u16], port: &[u16], flags: u32) -> Result<(Address, Socket), Failure> {
    let addresses = lookup(&z(host), Some(&z(port)), AF_UNSPEC, SOCK_DGRAM, IPPROTO_UDP, flags)
        .map_err(|e| (e, Some("lookup")))?;
    let a = addresses.into_iter().next().ok_or((0, Some("lookup")))?;
    let s = Socket::new(a.family, a.kind, a.protocol).map_err(|e| (e, Some("socket")))?;
    Ok((a, s))
}

/// Sends `data` to `a` from `s`.
fn send(s: &Socket, data: &[u8], a: &Address) -> Result<(), u32> {
    // SAFETY: the socket is open; `data` holds its length in bytes; the address is `len` bytes.
    if unsafe { sendto(s.0, data.as_ptr(), data.len() as i32, 0, a.ptr(), a.len as i32) } == SOCKET_ERROR {
        return Err(wsa_error());
    }
    Ok(())
}

/// `udp HOST PORT`: send one datagram, `x`. Once it was sent the answer is ok.
pub(crate) fn udp(host: &[u16], port: &[u16]) -> Report {
    if let Err(e) = wsa_start() {
        return Report::step(e, "start");
    }
    let (a, s) = match udp_socket(host, port, 0) {
        Ok(p) => p,
        Err(f) => return failed(f),
    };
    if let Err(e) = send(&s, b"x", &a) {
        return Report::socket_fail(e);
    }
    match s.close() {
        Ok(()) => Report::ok(None),
        Err(_) => Report::ok(None).and("q=close"),
    }
}

/// Whether `from` (of `from_len` bytes) is the address `to` was sent to: the same family, port and address.
fn same_sender(from: &SOCKADDR_STORAGE, from_len: i32, to: &Address) -> bool {
    let (f, t) = (storage_bytes(from), to.bytes());
    if from_len < 0 || (from_len as usize) < to.len || from.ss_family as i32 != to.family {
        return false;
    }
    let part = |range: std::ops::Range<usize>| f.get(range.clone()).is_some() && f.get(range.clone()) == t.get(range);
    // sockaddr_in: the port at 2, the address at 4..8; sockaddr_in6: the port at 2, the address at 8..24.
    match from.ss_family {
        AF_INET => part(2..8),
        AF_INET6 => part(2..4) && part(8..24),
        _ => false,
    }
}

/// `udpask HOST PORT`: send a fixed DNS question to the numeric HOST and wait 3 s for a datagram from that address;
/// ok `n=` its bytes, error 10060 when none came, refused on 10013.
pub(crate) fn udpask(host: &[u16], port: &[u16]) -> Report {
    if let Err(e) = wsa_start() {
        return Report::step(e, "start");
    }
    let (a, s) = match udp_socket(host, port, AI_NUMERICHOST) {
        Ok(p) => p,
        Err(f) => return failed(f),
    };
    if let Err(e) = send(&s, &QUESTION, &a) {
        return Report::socket_fail(e);
    }
    let deadline = now_ms() + ANSWER_MS;
    let mut buf = [0u8; 2048];
    loop {
        let t = now_ms();
        if t >= deadline {
            break;
        }
        let mut r = set_of(&[s.0]);
        match wait(Some(&mut r), None, None, deadline - t) {
            Err(e) => return Report::socket_fail(e),
            Ok(0) => break,
            Ok(_) => {}
        }
        let mut from = SOCKADDR_STORAGE::default();
        let mut from_len = std::mem::size_of::<SOCKADDR_STORAGE>() as i32;
        let at = (&mut from as *mut SOCKADDR_STORAGE).cast();
        // SAFETY: the socket is open; `buf` holds its length; `at` receives up to `from_len` bytes of address.
        let got = unsafe { recvfrom(s.0, buf.as_mut_ptr(), buf.len() as i32, 0, at, &mut from_len) };
        if got == SOCKET_ERROR {
            let e = wsa_error();
            if e == WSAECONNRESET as u32 {
                continue; // an ICMP "port unreachable" from an earlier send: keep waiting
            }
            return Report::socket_fail(e);
        }
        if same_sender(&from, from_len, &a) {
            return match s.close() {
                Ok(()) => Report::ok(Some(i64::from(got))),
                Err(_) => Report::ok(Some(i64::from(got))).and("q=close"), // the answer came all the same
            };
        }
    }
    drop(s); // the silence is the answer
    Report::socket_fail(WSAETIMEDOUT as u32)
}

/// `listen PORT SECONDS`: a TCP listener (backlog 8) and a UDP socket on 127.0.0.1:PORT for SECONDS; `n=` the
/// connections accepted and datagrams received. Binding and listening are the calls under test.
pub(crate) fn listen(port: u16, seconds: u64) -> Report {
    if let Err(e) = wsa_start() {
        return Report::step(e, "start");
    }
    let address = SOCKADDR_IN {
        sin_family: AF_INET,
        sin_port: port.to_be(),
        sin_addr: IN_ADDR { S_un: IN_ADDR_0 { S_addr: u32::from_ne_bytes([127, 0, 0, 1]) } },
        ..Default::default()
    };
    let at = (&address as *const SOCKADDR_IN).cast::<SOCKADDR>();
    let len = std::mem::size_of::<SOCKADDR_IN>() as i32;
    let deadline = now_ms() + seconds * 1000;
    let tcp = match Socket::new(i32::from(AF_INET), SOCK_STREAM, IPPROTO_TCP) {
        Ok(s) => s,
        Err(e) => return Report::step(e, "socket"),
    };
    // SAFETY: the socket is open; `at` is a SOCKADDR_IN of `len` bytes.
    if unsafe { bind(tcp.0, at, len) } == SOCKET_ERROR {
        return Report::socket_fail(wsa_error());
    }
    // SAFETY: the socket is open and bound.
    if unsafe { socket_listen(tcp.0, 8) } == SOCKET_ERROR {
        return Report::socket_fail(wsa_error());
    }
    let udp = match Socket::new(i32::from(AF_INET), SOCK_DGRAM, IPPROTO_UDP) {
        Ok(s) => s,
        Err(e) => return Report::step(e, "socket"),
    };
    // SAFETY: as above, for the UDP socket.
    if unsafe { bind(udp.0, at, len) } == SOCKET_ERROR {
        return Report::socket_fail(wsa_error());
    }
    let mut n = 0i64;
    loop {
        let t = now_ms();
        if t >= deadline {
            break;
        }
        let mut ready = set_of(&[tcp.0, udp.0]);
        let r = match wait(Some(&mut ready), None, None, (deadline - t).min(LISTEN_SLICE_MS)) {
            Ok(r) => r,
            Err(e) => return Report::socket_fail(e),
        };
        if r > 0 && in_set(&ready, tcp.0) {
            // SAFETY: the listener is open; the client's address is not asked for.
            let client = unsafe { accept(tcp.0, null_mut(), null_mut()) };
            if client != INVALID_SOCKET {
                n += 1;
                drop(Socket(client)); // a counted client; nothing to report from its close
            }
        }
        if r > 0 && in_set(&ready, udp.0) {
            let mut buf = [0u8; 2048];
            // SAFETY: the socket is open; `buf` holds its length; the sender is not asked for.
            let got = unsafe { recvfrom(udp.0, buf.as_mut_ptr(), buf.len() as i32, 0, null_mut(), null_mut()) };
            if got != SOCKET_ERROR {
                n += 1;
            }
        }
    }
    let (a, b) = (tcp.close(), udp.close());
    match a.and(b) {
        Ok(()) => Report::ok(Some(n)),
        Err(_) => Report::ok(Some(n)).and("q=close"), // it listened all the same, and this is what it heard
    }
}

/// `resolve NAME`: a Winsock lookup, the call under test; `n=` the addresses.
pub(crate) fn resolve(name: &[u16]) -> Report {
    if let Err(e) = wsa_start() {
        return Report::step(e, "start");
    }
    match lookup(&z(name), None, AF_UNSPEC, SOCK_STREAM, 0, 0) {
        Ok(addresses) => Report::ok(Some(addresses.len() as i64)),
        Err(e) => Report::socket_fail(e),
    }
}

/// `dnsq NAME`: a lookup through the DNS client's own call (not Winsock), an A record with the standard options; `n=`
/// the records of the answer.
pub(crate) fn dnsq(name: &[u16]) -> Report {
    let name = z(name);
    let mut records: *mut DNS_RECORDA = null_mut();
    // SAFETY: the name is NUL-terminated; no extra and no reserved pointer; `records` receives the answer's list.
    let status =
        unsafe { DnsQuery_W(name.as_ptr(), DNS_TYPE_A, DNS_QUERY_STANDARD, null_mut(), &mut records, null_mut()) };
    let mut n = 0i64;
    let mut at = records;
    // Only a lookup that worked gives a list to walk (as before, `at` is not looked at otherwise).
    // SAFETY: `at` is null (the list's end) or a record of the list DnsQuery_W gave, which is freed only after the
    // loop.
    while let Some(record) = if status == 0 { unsafe { at.as_ref() } } else { None } {
        n += 1;
        at = record.pNext;
    }
    if !records.is_null() {
        // SAFETY: the list was given by DnsQuery_W and is freed once, here.
        unsafe { DnsFree(records.cast::<c_void>(), DnsFreeRecordList) };
    }
    if status != 0 {
        return Report::fail(status);
    }
    Report::ok(Some(n))
}

/// `rpc ENDPOINT`: a binding to ENDPOINT over the local transport (`ncalrpc`) and `RpcMgmtIsServerListening`, the
/// call under test; the binding's steps are `error <code> q=compose|bind|free`.
pub(crate) fn rpc(endpoint: &[u16]) -> Report {
    let protocol = zs("ncalrpc");
    let endpoint = z(endpoint);
    let mut text: *mut u16 = null_mut();
    // SAFETY: the protocol and endpoint are NUL-terminated, the other parts null; `text` receives the binding string.
    let s =
        unsafe { RpcStringBindingComposeW(null(), protocol.as_ptr(), null(), endpoint.as_ptr(), null(), &mut text) };
    if s != RPC_S_OK {
        return Report::step(s as u32, "compose");
    }
    let mut binding: *mut c_void = null_mut();
    // SAFETY: `text` is the binding string just made; `binding` receives the binding.
    let s = unsafe { RpcBindingFromStringBindingW(text, &mut binding) };
    // SAFETY: `text` was allocated by RpcStringBindingComposeW and is freed once, here (the binding's own result is
    // the answer).
    unsafe { RpcStringFreeW(&mut text) };
    if s != RPC_S_OK {
        return Report::step(s as u32, "bind");
    }
    // SAFETY: `binding` is the binding just made.
    let s = unsafe { RpcMgmtIsServerListening(binding) };
    // SAFETY: `binding` is freed once, here.
    let f = unsafe { RpcBindingFree(&mut binding) };
    if s != RPC_S_OK {
        return Report::fail(s as u32);
    }
    if f != RPC_S_OK {
        return Report::step(f as u32, "free");
    }
    Report::ok(None)
}

/// `pipe NAME` and `smbpipe NAME`: open the pipe's whole path (`\\.\pipe\NAME`, or through the network redirector
/// `\\localhost\pipe\NAME`) for reading and writing.
pub(crate) fn pipe(path: &[u16]) -> Report {
    let path = z(path);
    // SAFETY: the path is NUL-terminated; no sharing, no security attributes, no template.
    let raw = unsafe {
        CreateFileW(path.as_ptr(), GENERIC_READ | GENERIC_WRITE, 0, null(), OPEN_EXISTING, 0, null_mut())
    };
    // SAFETY: the handle CreateFileW returned is this function's alone (or a failure value, which adopt refuses).
    let Some(h) = (unsafe { Handle::adopt(raw) }) else {
        return Report::fail(last_error());
    };
    match h.close() {
        Ok(()) => Report::ok(None),
        Err(e) => Report::fail(e),
    }
}

/// `pipeserve NAME SECONDS [remote]`: serve the pipe for SECONDS; `n=` the clients that connected. Without remote,
/// clients that come through the network redirector are rejected.
pub(crate) fn pipeserve(path: &[u16], seconds: u64, remote: bool) -> Report {
    let path = z(path);
    let deadline = now_ms() + seconds * 1000;
    let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | if remote { 0 } else { PIPE_REJECT_REMOTE_CLIENTS };
    let open = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    // SAFETY: the path is NUL-terminated; one instance, 4096-byte buffers, the default time-out, no security
    // attributes.
    let raw = unsafe { CreateNamedPipeW(path.as_ptr(), open, mode, 1, 4096, 4096, 0, null()) };
    // SAFETY: the pipe's handle is this function's alone (or a failure value, which adopt refuses).
    let Some(server) = (unsafe { Handle::adopt(raw) }) else {
        return Report::fail(last_error());
    };
    // SAFETY: a manual-reset event, not signalled, without a name or security attributes.
    let raw = unsafe { CreateEventW(null(), 1, 0, null()) };
    // SAFETY: the event's handle is this function's alone (or null, which adopt refuses).
    let Some(event) = (unsafe { Handle::adopt(raw) }) else {
        return Report::fail(last_error());
    };
    let mut n = 0i64;
    loop {
        let t = now_ms();
        if t >= deadline {
            break;
        }
        match serve_one(&server, &event, deadline - t) {
            Ok(true) => {
                n += 1;
                // Disconnected at once, a client that came through the redirector could see its open fail.
                sleep_ms(CLIENT_HOLD_MS);
                // SAFETY: the pipe is open and a client is (or was) connected.
                if unsafe { DisconnectNamedPipe(server.raw()) } == 0 {
                    return Report::fail(last_error());
                }
            }
            Ok(false) => {}
            Err(e) => return Report::fail(e),
        }
    }
    if let Err(e) = event.close() {
        return Report::fail(e);
    }
    match server.close() {
        Ok(()) => Report::ok(Some(n)),
        Err(e) => Report::fail(e),
    }
}

/// Waits up to `ms` for one client of the pipe: whether one came (a client that came and went counts), or the error.
/// A pending connect is always finished (or cancelled and finished) before this returns, so the OVERLAPPED it uses
/// is never left in Windows' hands.
fn serve_one(server: &Handle, event: &Handle, ms: u64) -> Result<bool, u32> {
    let mut ov = OVERLAPPED { hEvent: event.raw(), ..Default::default() };
    // SAFETY: the event is open.
    if unsafe { ResetEvent(event.raw()) } == 0 {
        return Err(last_error());
    }
    // SAFETY: the pipe was made for overlapped use; `ov` names the event and stays here until the connect finishes.
    if unsafe { ConnectNamedPipe(server.raw(), &mut ov) } != 0 {
        return Ok(true);
    }
    let e = last_error();
    if e == ERROR_PIPE_CONNECTED || e == ERROR_NO_DATA {
        return Ok(true);
    }
    if e != ERROR_IO_PENDING {
        return Err(e);
    }
    let mut moved = 0u32;
    // SAFETY: the event is open.
    let w = unsafe { WaitForSingleObject(event.raw(), ms.min(u64::from(u32::MAX - 1)) as u32) };
    let mut failure = 0;
    if w == WAIT_OBJECT_0 {
        // SAFETY: the connect is finished (its event is signalled); `ov` is the one it used.
        if unsafe { GetOverlappedResult(server.raw(), &ov, &mut moved, 0) } != 0 {
            return Ok(true);
        }
        failure = last_error();
        if failure == ERROR_NO_DATA {
            return Ok(true); // a client came and went before the connect finished
        }
    } else if w != WAIT_TIMEOUT {
        failure = last_error();
    }
    // Timed out (the normal end) or failed: cancel the pending connect and let it finish.
    // SAFETY: the pipe is open; `ov` is the connect's own.
    if unsafe { CancelIoEx(server.raw(), &ov) } != 0 {
        // SAFETY: as above; the call waits for the cancelled connect to finish.
        unsafe { GetOverlappedResult(server.raw(), &ov, &mut moved, 1) };
    }
    if failure != 0 {
        return Err(failure);
    }
    Ok(false)
}
