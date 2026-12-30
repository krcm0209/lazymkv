//! `fake-engine`, the stand-in for an engine that the watcher starts (the installer's watcher, task 1). It adds its
//! arguments as one line to `starts.txt` in the folder after `--data`, takes the first word off `ends.txt` there and
//! ends so: a number is the exit code, `panic` panics on the main thread, `abort` aborts. With no word left it ends
//! with 0.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::process::{self, ExitCode};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    let data = args.iter().position(|arg| arg == "--data").and_then(|at| args.get(at + 1));
    let data = PathBuf::from(data.expect("--data DIR"));
    let mut starts = OpenOptions::new().create(true).append(true).open(data.join("starts.txt")).unwrap();
    writeln!(starts, "{}", args.join(" ")).unwrap();
    let ends = data.join("ends.txt");
    let text = fs::read_to_string(&ends).unwrap_or_default();
    let mut words = text.split_whitespace();
    let word = words.next();
    fs::write(&ends, words.collect::<Vec<_>>().join(" ")).unwrap();
    match word {
        None => ExitCode::SUCCESS,
        Some("panic") => panic!("fake-engine was told to panic"),
        Some("abort") => process::abort(),
        Some(code) => ExitCode::from(code.parse::<u8>().expect("a number, panic or abort")),
    }
}
