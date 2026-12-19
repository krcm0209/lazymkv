/* jvmprep: what a process must do before it loads jvm.dll inside the launcher's less privileged container (the
 * containment is not widened; the driver makes Java 8 startable in its own process, see part 10 of the design,
 * docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md, "The preparations are a standing cost").
 * Three steps, in this order, each printing one line; any failure is fatal (fail closed: the caller must not
 * start Java).
 *
 * 1. The loader's manifest prober off: LdrSetDllManifestProber(NULL), an ntdll export Microsoft does not document.
 *    jvm.dll carries a manifest (trust information only); inside the container the loader's activation context
 *    for it (CreateActCtxW) is refused (error 5, 0xC0000022), so the full load fails though the file maps and
 *    every import loads. With the prober off the load works.
 *      JHOST prober ok | JHOST prober error E
 * 2. Winsock: Java 8's start-up calls WSAStartup, which fails inside the container (Winsock cannot read its catalog
 *    in the registry), and the runtime then refuses to start. The real WSAStartup is called first; when it works
 *    (WSACleanup after) nothing changes. When it fails with E, ws2_32!WSAStartup is replaced in this process by a
 *    stand-in that says "started" (2.2) and does nothing; every later socket call still fails ("Successful
 *    WSAStartup not yet performed").
 *      JHOST winsock ok | JHOST winsock standin E | JHOST winsock error E
 * 3. Interfaces: Java 8 lists the network interfaces (GetIfTable) to seed its random numbers when it makes a temp
 *    file, and throws when that fails. The real GetIfTable(NULL, &size, FALSE) is called first; 0 or 122 (buffer too
 *    small) changes nothing. Any other answer E: iphlpapi!GetIfTable is replaced by a stand-in that reports no
 *    interface.
 *      JHOST iftable ok | JHOST iftable standin E | JHOST iftable error E
 *
 * No stand-in is placed where the real call works (the uncontained controls keep real Winsock). ws2_32.dll and
 * iphlpapi.dll are loaded from System32 only. A stand-in is placed by writing `mov rax, imm64; jmp rax` (12 bytes)
 * over the function's entry (VirtualProtect to PAGE_EXECUTE_READWRITE, the old protection put back,
 * FlushInstructionCache, the bytes read back): x86-64 only. A Windows that forbids this makes the step fail, and
 * Java is not started (the safe side).
 */
#define __USE_MINGW_ANSI_STDIO 1
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include <winsock2.h>
#include <windows.h>
#include <iphlpapi.h>
#include <stdint.h>
#include <string.h>

#include "jvmprep.h"

#if !defined(__x86_64__)
#error "jvmprep's stand-ins are written for x86-64 only"
#endif

#define PATCH_LEN 12

typedef VOID(NTAPI *set_prober_fn)(PVOID routine);
typedef int(WINAPI *startup_fn)(WORD version, LPWSADATA data);
typedef int(WINAPI *cleanup_fn)(void);
typedef DWORD(WINAPI *iftable_fn)(PMIB_IFTABLE table, PULONG size, BOOL order);

/* The Winsock stand-in: "started", version 2.2, nothing else. */
static int WINAPI standin_startup(WORD version, LPWSADATA data)
{
    (void)version;
    if (data != NULL) {
        memset(data, 0, sizeof *data);
        data->wVersion = MAKEWORD(2, 2);
        data->wHighVersion = MAKEWORD(2, 2);
    }
    return 0;
}

/* The interface-list stand-in: no interface. */
static DWORD WINAPI standin_iftable(PMIB_IFTABLE table, PULONG size, BOOL order)
{
    (void)order;
    if (size == NULL)
        return ERROR_INVALID_PARAMETER;
    if (table == NULL || *size < sizeof(DWORD)) {
        *size = sizeof(DWORD);
        return ERROR_INSUFFICIENT_BUFFER;
    }
    table->dwNumEntries = 0;
    return NO_ERROR;
}

/* Write a jump to `to` over the entry of `at`. 0 on success, else a Windows error code. */
static DWORD place(void *at, void (*to)(void))
{
    unsigned char code[PATCH_LEN] = {0x48, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF, 0xE0}; /* mov rax, imm64; jmp rax */
    uint64_t target = (uint64_t)(uintptr_t)to;
    DWORD old, ignored;
    memcpy(code + 2, &target, sizeof target);
    if (!VirtualProtect(at, PATCH_LEN, PAGE_EXECUTE_READWRITE, &old))
        return GetLastError();
    memcpy(at, code, PATCH_LEN);
    if (!VirtualProtect(at, PATCH_LEN, old, &ignored))
        return GetLastError();
    if (!FlushInstructionCache(GetCurrentProcess(), at, PATCH_LEN))
        return GetLastError();
    return memcmp(at, code, PATCH_LEN) == 0 ? 0 : ERROR_INVALID_DATA;
}

/* An export of a System32 DLL, or NULL with *err set. */
static FARPROC system_export(const wchar_t *dll, const char *name, DWORD *err)
{
    HMODULE h = LoadLibraryExW(dll, NULL, LOAD_LIBRARY_SEARCH_SYSTEM32);
    FARPROC p = h == NULL ? NULL : GetProcAddress(h, name);
    if (p == NULL)
        *err = GetLastError();
    return p;
}

static int step_prober(FILE *out)
{
    HMODULE ntdll = GetModuleHandleW(L"ntdll.dll");
    FARPROC p = ntdll == NULL ? NULL : GetProcAddress(ntdll, "LdrSetDllManifestProber");
    if (p == NULL) {
        fprintf(out, "JHOST prober error %lu\n", GetLastError());
        return 1;
    }
    ((set_prober_fn)(void (*)(void))p)(NULL);
    fprintf(out, "JHOST prober ok\n");
    return 0;
}

static int step_winsock(FILE *out)
{
    DWORD err = 0;
    WSADATA data;
    FARPROC start = system_export(L"ws2_32.dll", "WSAStartup", &err);
    FARPROC clean = start == NULL ? NULL : system_export(L"ws2_32.dll", "WSACleanup", &err);
    int r;
    if (clean == NULL) {
        fprintf(out, "JHOST winsock error %lu\n", err);
        return 1;
    }
    r = ((startup_fn)(void (*)(void))start)(MAKEWORD(2, 2), &data);
    if (r == 0) {
        ((cleanup_fn)(void (*)(void))clean)();
        fprintf(out, "JHOST winsock ok\n");
        return 0;
    }
    err = place((void *)start, (void (*)(void))standin_startup);
    if (err != 0) {
        fprintf(out, "JHOST winsock error %lu\n", err);
        return 1;
    }
    fprintf(out, "JHOST winsock standin %d\n", r);
    return 0;
}

static int step_iftable(FILE *out)
{
    DWORD err = 0, r;
    ULONG size = 0;
    FARPROC get = system_export(L"iphlpapi.dll", "GetIfTable", &err);
    if (get == NULL) {
        fprintf(out, "JHOST iftable error %lu\n", err);
        return 1;
    }
    r = ((iftable_fn)(void (*)(void))get)(NULL, &size, FALSE);
    if (r == NO_ERROR || r == ERROR_INSUFFICIENT_BUFFER) {
        fprintf(out, "JHOST iftable ok\n");
        return 0;
    }
    err = place((void *)get, (void (*)(void))standin_iftable);
    if (err != 0) {
        fprintf(out, "JHOST iftable error %lu\n", err);
        return 1;
    }
    fprintf(out, "JHOST iftable standin %lu\n", r);
    return 0;
}

int jvmprep(FILE *out)
{
    int failed = step_prober(out) || step_winsock(out) || step_iftable(out);
    fflush(out);
    return failed;
}
