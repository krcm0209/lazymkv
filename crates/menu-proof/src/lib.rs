#![deny(unsafe_code)]

mod conduct;
pub mod java_rows;
pub mod judge;
mod probe;
pub mod rows;
mod table;
#[cfg(windows)]
#[allow(unsafe_code)]
mod win;

/// The probe's whole program: `args` without the program's own name, `out` the standard output, the result the exit
/// code. It writes one line to `out` (or, for `echo`, its arguments) and nothing else anywhere.
pub fn probe_main(args: Vec<std::ffi::OsString>, out: &mut dyn std::io::Write) -> i32 {
    probe::main(args, out)
}

/// The standard output the probe writes its line to. On Windows each write is one `WriteFile` on the standard output
/// handle, never a console call (inside the containment there is no console and the handle is a file); elsewhere it
/// is the standard library's.
pub fn probe_output() -> Box<dyn std::io::Write> {
    #[cfg(windows)]
    {
        Box::new(win::StandardOutput)
    }
    #[cfg(not(windows))]
    {
        Box::new(std::io::stdout())
    }
}

/// The table's whole program, of the same shape as `probe_main`: `containment`, `java`, `try` or `judge` (the
/// command line is in `table.rs`). A stop by an internal error prints one line naming nothing, and exits 1; every
/// program the table started is ended on the way out.
pub fn table_main(args: Vec<std::ffi::OsString>, out: &mut dyn std::io::Write) -> i32 {
    std::panic::set_hook(Box::new(|_| {}));
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| table::main(args, &mut *out))) {
        Ok(code) => code,
        Err(_) => {
            let _ = writeln!(out, "lazymkv-menu-table: stopped by an internal error");
            1
        }
    }
}
