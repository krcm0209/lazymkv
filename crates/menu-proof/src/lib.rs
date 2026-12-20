#![deny(unsafe_code)]

/// The probe's whole program: `args` without the program's own name, `out` the standard output, the result the exit
/// code.
pub fn probe_main(_args: Vec<std::ffi::OsString>, out: &mut dyn std::io::Write) -> i32 {
    let _ = writeln!(out, "not built yet");
    2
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
    fn the_stubs_say_not_built_yet() {
        for f in [probe_main, table_main] {
            let mut out = Vec::new();
            assert_eq!(f(Vec::new(), &mut out), 2);
            assert_eq!(String::from_utf8(out).unwrap(), "not built yet\n");
        }
    }
}
