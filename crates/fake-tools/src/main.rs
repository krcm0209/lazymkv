mod scenario;

use scenario::{parse_timing, schedule, select_in, Create, Scenario, Stream};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;
use std::{env, fs, thread};

/// The least size of the counter file, filled up with spaces, which JSON allows at its end; the fullest scenario's
/// counts take about half of it. A later run then writes as many bytes as the file holds. Without it the file grew by
/// a byte when a count went from 9 to 10, and a read at that moment on Windows got the new counts cut at the old size,
/// `{"0":10` (CI, 2026-12-28).
const COUNTER_BYTES: usize = 256;

/// The lines of a file in the scenario folder, each with its newline, or none when the response names no file.
fn read_lines(dir: &Path, file: &Option<String>) -> Result<Vec<Vec<u8>>, String> {
    let Some(file) = file else { return Ok(Vec::new()) };
    let bytes = fs::read(dir.join(file)).map_err(|error| format!("{file}: {error}"))?;
    Ok(bytes.split_inclusive(|byte| *byte == b'\n').map(<[u8]>::to_vec).collect())
}

/// The arrival times of a timing file in the scenario folder, or none when the response names no file.
fn read_timing(dir: &Path, file: &Option<String>) -> Result<Vec<u64>, String> {
    let Some(file) = file else { return Ok(Vec::new()) };
    let text = fs::read_to_string(dir.join(file)).map_err(|error| format!("{file}: {error}"))?;
    Ok(parse_timing(&text))
}

/// The answer file at `path`, or None when there is none.
fn read_scenario(path: &Path) -> Result<Option<Scenario>, String> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{}: {error}", path.display())),
    };
    serde_json::from_str(&text).map(Some).map_err(|error| format!("{}: {error}", path.display()))
}

/// The counts of runs in the file at `path`: none before the first run.
fn read_calls(path: &Path) -> Result<BTreeMap<String, u64>, String> {
    match fs::read(path) {
        Ok(bytes) if bytes.is_empty() => Ok(BTreeMap::new()),
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// Creates each of `creates` for a run with `args`, copying its bytes from the scenario folder `dir`.
fn create_files(dir: &Path, creates: &[Create], args: &[String]) -> Result<(), String> {
    for create in creates {
        let target = create.target(args)?;
        let parent = target.parent().unwrap_or(Path::new(""));
        if create.arg_after.is_some() {
            // As a tool that writes to a path it is given: the output's folder is the caller's to make.
            if !parent.as_os_str().is_empty() && !parent.exists() {
                return Err(format!("creates: {} does not exist", parent.display()));
            }
        } else if create.in_cwd.is_none() {
            fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
        }
        // An in_cwd file's folder is the working folder, which the spawn named (Spawn.cwd) and the caller made.
        fs::copy(dir.join(&create.copy_from), &target)
            .map_err(|error| format!("{}: {error}", create.copy_from))?;
    }
    Ok(())
}

fn run() -> Result<i32, String> {
    let exe = env::current_exe().map_err(|error| error.to_string())?;
    let tool = exe
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    // The scenario sits beside the executable unless LAZYMKV_FAKE_DIR names another folder.
    let dir = match env::var_os("LAZYMKV_FAKE_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => exe.parent().ok_or_else(|| format!("{}: has no folder", exe.display()))?.to_path_buf(),
    };
    let speed: f64 = env::var("LAZYMKV_FAKE_SPEED")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(0.0);

    // `<tool>-files.json` is asked before `<tool>.json` (FM-R29). A folder may hold either or both; with neither, the
    // error names `<tool>.json`.
    let mut scenarios = Vec::new();
    for name in [format!("{tool}-files"), tool.clone()] {
        if let Some(scenario) = read_scenario(&dir.join(format!("{name}.json")))? {
            scenarios.push((name, scenario));
        }
    }
    if scenarios.is_empty() {
        let path = dir.join(format!("{tool}.json"));
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        return Err(format!("{}: {missing}", path.display()));
    }

    // Each answer file has a counter file, which says how many runs each group of matching responses has had. A run
    // killed between making the file and writing it leaves it empty, and has counted nothing. One run at a time reads
    // and writes them, under a lock on a file of its own, because on Windows a lock on a counter would keep a test from
    // reading it.
    let lock_path = dir.join(format!("{tool}.calls.lock"));
    let one_at_a_time = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .and_then(|file| file.lock().map(|()| file))
        .map_err(|error| format!("{}: {error}", lock_path.display()))?;
    let mut files = Vec::new();
    for (name, scenario) in &scenarios {
        files.push((scenario, read_calls(&dir.join(format!("{name}.calls.json")))?));
    }

    let args: Vec<String> = env::args().skip(1).collect();
    let (answered, response) =
        select_in(&mut files, &args).ok_or_else(|| format!("{tool}: no response matches {args:?}"))?;
    let calls_path = dir.join(format!("{}.calls.json", scenarios[answered].0));
    let calls = &files[answered].1;
    let mut counted = serde_json::to_vec(calls).map_err(|error| error.to_string())?;
    counted.resize(counted.len().max(COUNTER_BYTES), b' ');
    // Written over the old counts in one call, never emptied first: a run killed here must not leave the next run a
    // counter it cannot read. The counts only grow, so no old byte is left behind the new ones.
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&calls_path)
        .and_then(|mut file| file.write_all(&counted))
        .map_err(|error| format!("{}: {error}", calls_path.display()))?;
    drop(one_at_a_time);

    if response.stop_after_line.is_some() && response.hang_after_line.is_some() {
        return Err("a response may not have both stop_after_line and hang_after_line".to_string());
    }

    let out_lines = read_lines(&dir, &response.stdout)?;
    let err_lines = read_lines(&dir, &response.stderr)?;
    let out_ms = read_timing(&dir, &response.timing)?;
    let err_ms = read_timing(&dir, &response.stderr_timing)?;
    create_files(&dir, &response.creates_first, &args)?;

    let (mut out, mut err) = (std::io::stdout(), std::io::stderr());
    let mut waited_ms = 0u64;
    let pause_before = |line: usize| {
        for pause in response.pauses.iter().filter(|pause| pause.after_line == line) {
            thread::sleep(Duration::from_millis(pause.ms));
        }
    };
    for (stream, index, t_ms) in schedule(&out_ms, out_lines.len(), &err_ms, err_lines.len()) {
        if stream == Stream::Out
            && (response.stop_after_line == Some(index) || response.hang_after_line == Some(index))
        {
            break;
        }
        if stream == Stream::Out {
            pause_before(index);
        }
        if speed > 0.0 {
            let due_ms = (t_ms as f64 * speed) as u64;
            if due_ms > waited_ms {
                thread::sleep(Duration::from_millis(due_ms - waited_ms));
                waited_ms = due_ms;
            }
        }
        let (writer, line): (&mut dyn Write, &[u8]) = match stream {
            Stream::Out => (&mut out, out_lines[index].as_slice()),
            Stream::Err => (&mut err, err_lines[index].as_slice()),
        };
        writer.write_all(line).map_err(|error| error.to_string())?;
        writer.flush().map_err(|error| error.to_string())?;
    }
    // A pause named past the last line is taken after it, unless the run was cut short.
    if response.stop_after_line.is_none() && response.hang_after_line.is_none() {
        for pause in response.pauses.iter().filter(|pause| pause.after_line >= out_lines.len()) {
            thread::sleep(Duration::from_millis(pause.ms));
        }
    }
    // The walk ends at the cut line, or at the last line when the cut is at or above the line count.
    if response.stop_after_line.is_some() {
        return Ok(response.exit_code);
    }
    if response.hang_after_line.is_some() {
        let _ = out.flush();
        let _ = err.flush();
        loop {
            thread::sleep(Duration::from_secs(3600));
        }
    }

    create_files(&dir, &response.creates, &args)?;

    Ok(response.exit_code)
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
