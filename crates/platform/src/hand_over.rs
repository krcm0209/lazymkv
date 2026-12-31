//! What is said on the pipe between the desktop app and the helper that stores a secret (the app's design, part 9.9).
//! The app sends the value's length, as four bytes with the lowest first, and the value in UTF-8. The helper answers
//! with one line: `ok`, or why it stored nothing. Compiled and tested on every system. `win::hand_over` and
//! `win::take_over` make the pipe and open it.

use std::io::{self, BufRead, Read, Write};

use crate::IpcStream;

/// The most bytes a value has: as many as an entry of Credential Manager holds.
pub const MOST: usize = 2560;
/// The most bytes of the answer, without its line's end.
const MOST_SAID: usize = 500;
/// What the name of every such pipe begins with.
const PIPES: &str = r"\\.\pipe\lazymkv-secret-";
/// The answer once the value is stored.
const STORED: &str = "ok";
/// Why a value of more than `MOST` bytes is neither sent nor taken.
const TOO_LONG: &str = "the value is longer than 2560 bytes";

/// The name of the pipe for one value, with `random` in it as 32 hexadecimal digits.
pub fn pipe_name(random: [u8; 16]) -> String {
    format!("{PIPES}{:032x}", u128::from_be_bytes(random))
}

/// Whether `name` is one that `pipe_name` makes.
pub fn is_pipe_name(name: &str) -> bool {
    let digit = |digit: u8| matches!(digit, b'0'..=b'9' | b'a'..=b'f');
    name.strip_prefix(PIPES).is_some_and(|digits| digits.len() == 32 && digits.bytes().all(digit))
}

/// The app's part: sends `value` once and waits for the answer. Err is the helper's reason, or `TOO_LONG` with nothing
/// sent. It is empty when the stream ended before an answer came.
pub fn give(stream: &mut IpcStream, value: &str) -> Result<(), String> {
    if value.len() > MOST {
        return Err(TOO_LONG.to_string());
    }
    let answer = send(&mut *stream.writer, value).and_then(|()| {
        let mut answer = Vec::new();
        stream.reader.by_ref().take(MOST_SAID as u64 + 1).read_until(b'\n', &mut answer)?;
        Ok(answer)
    });
    let answer = answer.unwrap_or_default();
    let line = answer.strip_suffix(b"\n").ok_or_else(String::new)?;
    if line == STORED.as_bytes() {
        return Ok(());
    }
    Err(one_line(&String::from_utf8_lossy(line)))
}

/// Writes the length of `value` and the value, in one piece.
fn send(writer: &mut dyn Write, value: &str) -> io::Result<()> {
    let mut bytes = (value.len() as u32).to_le_bytes().to_vec();
    bytes.extend(value.as_bytes());
    writer.write_all(&bytes)?;
    writer.flush()
}

/// The helper's part: takes the value, gives it to `store`, and answers with what that said. Err is why nothing was
/// stored. A value that is too long, no text or not all there never gets to `store`.
pub fn take(stream: &mut IpcStream, store: impl FnOnce(&str) -> Result<(), String>) -> Result<(), String> {
    let stored = receive(&mut *stream.reader).and_then(|value| store(&value));
    let line = match &stored {
        Ok(()) => STORED.to_string(),
        Err(reason) => one_line(reason),
    };
    // Where the answer does not arrive, the app counts it as none.
    let _ = stream.writer.write_all(format!("{line}\n").as_bytes()).and_then(|()| stream.writer.flush());
    stored
}

/// Reads what `send` wrote. No error holds any of it.
fn receive(reader: &mut dyn BufRead) -> Result<String, String> {
    let half = |_| "the value did not arrive whole".to_string();
    let mut length = [0; 4];
    reader.read_exact(&mut length).map_err(half)?;
    let length = u32::from_le_bytes(length) as usize;
    if length > MOST {
        return Err(TOO_LONG.to_string());
    }
    let mut value = vec![0; length];
    reader.read_exact(&mut value).map_err(half)?;
    String::from_utf8(value).map_err(|_| "the value is not a text".to_string())
}

/// `reason` as one line of at most `MOST_SAID` bytes, which is neither empty nor `STORED`: each of these says something
/// else.
fn one_line(reason: &str) -> String {
    let reason = reason.replace(char::is_control, " ");
    match reason[..reason.floor_char_boundary(MOST_SAID)].trim() {
        "" | STORED => "no reason was given".to_string(),
        line => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;
    use crate::fakes::MemoryIpc;
    use crate::{IpcConnector, IpcTransport};

    /// The app's end of a stream, and the helper's.
    fn ends() -> (IpcStream, IpcStream) {
        let (pipe, connector) = MemoryIpc::new();
        let helper = connector.connect().unwrap();
        (pipe.accept().unwrap(), helper)
    }

    /// `value` on its way to a store that says `says`: what `give` and what `take` answered, and what the store got.
    fn sent(value: &str, says: Result<(), String>) -> (Result<(), String>, Result<(), String>, Option<String>) {
        let (mut app, mut helper) = ends();
        let mut stored = None;
        let (given, taken) = thread::scope(|scope| {
            let store = |value: &str| {
                stored = Some(value.to_string());
                says
            };
            let taking = scope.spawn(move || take(&mut helper, store));
            let given = give(&mut app, value);
            // A helper that got nothing would wait for more.
            drop(app);
            (given, taking.join().unwrap())
        });
        (given, taken, stored)
    }

    /// What the helper makes of `bytes` when nothing comes after them. It must not store anything.
    fn refused(bytes: &[u8]) -> String {
        let (mut app, mut helper) = ends();
        app.writer.write_all(bytes).unwrap();
        drop(app);
        take(&mut helper, |_| panic!("something was stored")).unwrap_err()
    }

    /// What `give` makes of `answer` when the helper ends after it.
    fn answered(answer: &[u8]) -> Result<(), String> {
        let (mut app, mut helper) = ends();
        helper.writer.write_all(answer).unwrap();
        drop(helper.writer);
        give(&mut app, "made-up")
    }

    #[test]
    fn a_value_goes_over_whole() {
        for value in ["first \"line\"\r\nsecond 'line' ü", &"x".repeat(MOST)] {
            assert_eq!(sent(value, Ok(())), (Ok(()), Ok(()), Some(value.to_string())));
        }
    }

    #[test]
    fn the_helpers_reason_comes_back() {
        let reason = || Err("Windows' error 5".to_string());
        assert_eq!(sent("made-up", reason()), (reason(), reason(), Some("made-up".to_string())));
    }

    /// The other end reads the line that the reason became, so a reason can't be taken for a yes or for silence.
    #[test]
    fn a_reason_is_one_short_line() {
        let reason = |reason: &str| sent("made-up", Err(reason.to_string())).0.unwrap_err();
        assert_eq!(reason("one\r\ntwo\u{85}\n"), "one  two");
        assert_eq!(reason(&"ü".repeat(MOST)), "ü".repeat(250));
        assert_eq!(reason(&format!("x{}", "ü".repeat(MOST))), format!("x{}", "ü".repeat(249)));
        for nothing in ["", "\n", "ok", "ok\n"] {
            assert_eq!(reason(nothing), "no reason was given", "{nothing:?}");
        }
    }

    #[test]
    fn a_helper_that_ends_without_an_answer_gives_no_reason() {
        for answer in [&b""[..], b"o", b"ok", &[b'x'; 600]] {
            assert_eq!(answered(answer), Err(String::new()), "{answer:?}");
        }
        assert_eq!(answered(b"ok\n"), Ok(()));
        assert_eq!(answered(b"no\x1b[31m \xff\n"), Err("no [31m \u{fffd}".to_string()));
    }

    #[test]
    fn a_value_that_is_too_long_is_not_sent() {
        let long = "x".repeat(MOST + 1);
        let (mut app, mut helper) = ends();
        assert_eq!(give(&mut app, &long), Err("the value is longer than 2560 bytes".to_string()));
        drop(app);
        let mut came = Vec::new();
        helper.reader.read_to_end(&mut came).unwrap();
        assert_eq!(came.len(), 0);
        // One that another program sends is not read.
        assert_eq!(refused(&[&2561u32.to_le_bytes(), long.as_bytes()].concat()), "the value is longer than 2560 bytes");
    }

    #[test]
    fn half_a_value_is_not_stored() {
        for bytes in [&b""[..], b"\x07\x00", b"\x07\x00\x00\x00", b"\x07\x00\x00\x00made"] {
            assert_eq!(refused(bytes), "the value did not arrive whole", "{bytes:?}");
        }
        assert_eq!(refused(b"\x02\x00\x00\x00\xff\xfe"), "the value is not a text");
    }

    #[test]
    fn only_its_own_pipes_have_the_name() {
        let mut random = [0; 16];
        random[1] = 0xab;
        random[15] = 7;
        let name = pipe_name(random);
        assert_eq!(name, r"\\.\pipe\lazymkv-secret-00ab0000000000000000000000000007");
        assert!(is_pipe_name(&name));
        assert!(is_pipe_name(&pipe_name([0xff; 16])));
        for other in [
            r"\\.\pipe\lazymkv",
            r"\\.\pipe\lazymkv-secret-",
            &name[..name.len() - 1],
            &format!("{name}0"),
            &format!(r"{name}\"),
            &name.replace("ab", "AB"),
            &name.replace("ab", "xy"),
            &name.replace("ab", "+b"),
            &name.replace(r"\\.\", r"\\homeserver\"),
            &format!(" {name}"),
        ] {
            assert!(!is_pipe_name(other), "{other}");
        }
    }
}
