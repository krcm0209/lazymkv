#![deny(unsafe_code)]

#[cfg(windows)]
#[allow(unsafe_code)]
mod win;

// The three modules below hold the launcher's rules that need no Windows call. `run` does not use them yet: the
// Task 5, which wires the run, the set-up and the tear-down to them, removes these allowances.
#[allow(dead_code)]
pub(crate) mod args;
#[allow(dead_code)]
pub(crate) mod env;
#[allow(dead_code)]
pub(crate) mod line;

const NOT_WINDOWS: &str = "SBRUN rc=70 cause=setup call=not_windows error=0 seconds=0.0 peak_mb=0 left=0";

/// The whole program: `args` without the program's own name, `out` the standard output, the result the exit code.
pub fn run(_args: Vec<std::ffi::OsString>, out: &mut dyn std::io::Write) -> i32 {
    let _ = writeln!(out, "{NOT_WINDOWS}");
    70
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stub_says_it_is_not_windows() {
        let mut out = Vec::new();
        assert_eq!(run(Vec::new(), &mut out), 70);
        assert_eq!(String::from_utf8(out).unwrap(), format!("{NOT_WINDOWS}\n"));
    }
}
