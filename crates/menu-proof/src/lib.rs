#![deny(unsafe_code)]

pub mod java_rows;
pub mod judge;
mod probe;
pub mod rows;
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

/// The table's whole program, of the same shape as `probe_main`.
pub fn table_main(_args: Vec<std::ffi::OsString>, out: &mut dyn std::io::Write) -> i32 {
    let _ = writeln!(out, "not built yet");
    2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_stub_says_not_built_yet() {
        let mut out = Vec::new();
        assert_eq!(table_main(Vec::new(), &mut out), 2);
        assert_eq!(String::from_utf8(out).unwrap(), "not built yet\n");
    }
}
