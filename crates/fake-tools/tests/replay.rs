use lazymkv_core::testsupport::{Scratch, ScratchExt};
// Every direct run of a freshly copied stand-in goes through `retry_busy` (Rulings R29.c3, R29.c4).
use lazymkv_engine::testkit::ci_factor;
use lazymkv_engine::testkit::retry_busy;
use std::collections::BTreeSet;
use std::fs;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use std::time::Instant;

#[test]
fn replays_output_creates_files_and_returns_the_exit_code() {
    let dir = std::env::temp_dir().join(format!("lazymkv-fake-{}", std::process::id()));
    let out_dir = dir.join("out");
    fs::create_dir_all(&dir).unwrap();
    let tool = dir.join(if cfg!(windows) { "makemkvcon64.exe" } else { "makemkvcon64" });
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &tool).unwrap();

    let recorded = "TCOUNT:1\nMSG:5036,0,1,\"Copy complete. 1 titles saved.\"\n";
    fs::write(dir.join("rip.txt"), recorded).unwrap();
    fs::write(dir.join("sample.mkv"), b"not really an mkv").unwrap();
    fs::write(
        dir.join("makemkvcon64.json"),
        r#"{"responses":[
            {"args_contain":["mkv","disc:0"],"stdout":"rip.txt",
             "creates":[{"dir_arg":4,"name":"title_t00.mkv","copy_from":"sample.mkv"}]},
            {"args_contain":["backup"],"exit_code":7}
        ]}"#,
    )
    .unwrap();

    let run = |args: &[&str]| {
        retry_busy(|| Command::new(&tool).args(args).env("LAZYMKV_FAKE_DIR", &dir).output()).unwrap()
    };

    let rip = run(&["-r", "mkv", "disc:0", "0", out_dir.to_str().unwrap()]);
    assert_eq!(rip.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&rip.stdout), recorded);
    assert_eq!(fs::read(out_dir.join("title_t00.mkv")).unwrap(), b"not really an mkv");

    assert_eq!(run(&["-r", "backup", "disc:0", "x"]).status.code(), Some(7));
    assert_eq!(run(&["-r", "info", "disc:0"]).status.code(), Some(2));
}

#[test]
fn a_spawn_refused_as_busy_is_retried_and_the_error_kept_after_twenty_tries() {
    let busy = || io::Error::from(io::ErrorKind::ExecutableFileBusy);
    let mut calls = 0;
    let answered = retry_busy(|| {
        calls += 1;
        if calls < 3 { Err(busy()) } else { Ok(calls) }
    });
    assert_eq!(answered.unwrap(), 3);
    let mut calls = 0;
    let refused: io::Result<()> = retry_busy(|| {
        calls += 1;
        Err(busy())
    });
    assert_eq!((refused.unwrap_err().kind(), calls), (io::ErrorKind::ExecutableFileBusy, 20));
    let mut calls = 0;
    let missing: io::Result<()> = retry_busy(|| {
        calls += 1;
        Err(io::Error::from(io::ErrorKind::NotFound))
    });
    assert_eq!((missing.unwrap_err().kind(), calls), (io::ErrorKind::NotFound, 1));
}

const SAVED: &str = "MSG:5036,0,1,\"Copy complete. 1 titles saved.\"\n";

fn stand_in(dir: &Path, stem: &str) -> PathBuf {
    let tool = dir.join(format!("{stem}{}", std::env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_fake-tool"), &tool).unwrap();
    tool
}

fn run_in(tool: &Path, fake_dir: Option<&Path>, args: &[&str]) -> Output {
    let mut command = Command::new(tool);
    command.args(args);
    match fake_dir {
        Some(dir) => command.env("LAZYMKV_FAKE_DIR", dir),
        None => command.env_remove("LAZYMKV_FAKE_DIR"),
    };
    retry_busy(|| command.output()).unwrap()
}

const COPY: &str = r#"{"responses":[{"args_contain":["-f","matroska"],"stdout":"copy.txt",
    "creates":[{"arg_after":"matroska","copy_from":"placeholder.mkv"}]}]}"#;

#[test]
fn the_file_after_the_named_argument_is_created() {
    let dir = Scratch::new("fake-o");
    let tool = stand_in(&dir.0, "ffmpeg");
    dir.write("ffmpeg.json", COPY);
    dir.write("copy.txt", "total_size=45\ntotal_size=100\n");
    dir.write("placeholder.mkv", b"0123456789abcdef");
    let partial = dir.0.join("lib/.lazymkv-partial/abc-1-t00-00800.mkv.partial");
    fs::create_dir_all(partial.parent().unwrap()).unwrap();

    let copy = run_in(&tool, None, &["-i", "raw.mkv", "-f", "matroska", partial.to_str().unwrap()]);

    assert_eq!(copy.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&copy.stdout), "total_size=45\ntotal_size=100\n");
    assert_eq!(fs::read(&partial).unwrap(), b"0123456789abcdef");
}

#[test]
fn the_file_after_the_named_argument_needs_its_folder_to_exist() {
    let dir = Scratch::new("fake-o-missing");
    let tool = stand_in(&dir.0, "ffmpeg");
    dir.write("ffmpeg.json", COPY);
    dir.write("copy.txt", "total_size=100\n");
    dir.write("placeholder.mkv", b"0123456789abcdef");
    let partial = dir.0.join("lib/.lazymkv-partial/abc-1-t00-00800.mkv.partial");

    let copy = run_in(&tool, None, &["-i", "raw.mkv", "-f", "matroska", partial.to_str().unwrap()]);

    assert_eq!(copy.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&copy.stderr).contains("does not exist"));
    assert!(!partial.parent().unwrap().exists());
}

#[test]
fn a_directory_counted_from_the_end_survives_an_added_flag() {
    let dir = Scratch::new("fake-end");
    let tool = stand_in(&dir.0, "makemkvcon64");
    dir.write(
        "makemkvcon64.json",
        r#"{"responses":[{"args_contain":["mkv","disc:0"],"stdout":"rip.txt",
            "creates":[{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"sample.mkv"}]}]}"#,
    );
    dir.write("rip.txt", SAVED);
    dir.write("sample.mkv", b"sample");
    let (plain, debug) = (dir.0.join("plain"), dir.0.join("debug"));
    let rip = |extra: &[&str], out: &Path| {
        let mut args = vec!["-r", "--messages=-stdout", "--progress=-same"];
        args.extend_from_slice(extra);
        args.extend(["mkv", "disc:0", "0", out.to_str().unwrap()]);
        run_in(&tool, None, &args)
    };

    assert_eq!(rip(&[], &plain).status.code(), Some(0));
    assert_eq!(rip(&["--debug"], &debug).status.code(), Some(0));
    assert_eq!(fs::read(plain.join("title_t00.mkv")).unwrap(), b"sample");
    assert_eq!(fs::read(debug.join("title_t00.mkv")).unwrap(), b"sample");
}

#[test]
fn stderr_is_replayed_from_its_file() {
    let dir = Scratch::new("fake-stderr");
    let tool = stand_in(&dir.0, "ffprobe");
    dir.write(
        "ffprobe.json",
        r#"{"responses":[{"args_contain":["-show_streams"],"stdout":"streams.json","stderr":"warn.txt",
            "stderr_timing":"warn.txt.timing.jsonl","exit_code":1}]}"#,
    );
    dir.write("streams.json", "{\"streams\":[]}\n");
    dir.write("warn.txt", "Warning: x\nWarning: y\n");
    dir.write("warn.txt.timing.jsonl", "{\"n\":0,\"t_ms\":5}\n{\"n\":1,\"t_ms\":9}\n");

    let probe = run_in(&tool, None, &["-show_streams", "a.mkv"]);

    assert_eq!(probe.status.code(), Some(1));
    assert_eq!(probe.stdout, b"{\"streams\":[]}\n");
    assert_eq!(probe.stderr, b"Warning: x\nWarning: y\n");
}

#[test]
fn the_same_arguments_get_the_next_response_by_a_counter_in_the_scenario_folder() {
    let dir = Scratch::new("fake-count");
    let tool = stand_in(&dir.0, "ffprobe");
    dir.write("ffprobe.json", r#"{"responses":[
        {"args_contain":["-show_streams"],"exit_code":1},{"args_contain":["-show_streams"],"exit_code":0}]}"#);

    let list = |_| run_in(&tool, None, &["-show_streams", "title_t00.mkv"]).status.code();
    let codes: Vec<_> = (0..3).map(list).collect();

    assert_eq!(codes, [Some(1), Some(0), Some(0)]);
    assert_eq!(counts(&dir), serde_json::json!({"0": 3}));
}

/// The counts in `dir`'s ffprobe.calls.json, whose end is filled up with spaces.
fn counts(dir: &Scratch) -> serde_json::Value {
    serde_json::from_slice(&fs::read(dir.0.join("ffprobe.calls.json")).unwrap()).unwrap()
}

const LISTING: &str = r#"{"responses":[{"args_contain":["-show_streams"]}]}"#;

/// FM-R29: a stand-in with both answer files. `<tool>-files.json` is asked first and counts its own runs.
#[test]
fn a_stand_in_reads_both_of_its_answer_files() {
    let dir = Scratch::new("fake-two-files");
    let tool = stand_in(&dir.0, "ffprobe");
    dir.write("ffprobe-files.json", r#"{"responses":[
        {"args_contain":["header"],"stdout":"first.txt"},{"args_contain":["header"],"stdout":"second.txt"}]}"#);
    dir.write("ffprobe.json", r#"{"responses":[
        {"args_contain":["header"],"stdout":"never.txt"},{"args_contain":["probe"],"stdout":"probe.txt"}]}"#);
    for name in ["first", "second", "probe", "never"] {
        dir.write(&format!("{name}.txt"), name);
    }
    let said = |arg: &str| {
        let run = run_in(&tool, None, &[arg]);
        assert_eq!(run.status.code(), Some(0), "{arg}: {}", String::from_utf8_lossy(&run.stderr));
        String::from_utf8(run.stdout).unwrap()
    };
    let answers = ["header", "probe", "header", "header"].map(said);
    assert_eq!(answers, ["first", "probe", "second", "second"]);
}

/// A stand-in killed after it made the counter file and before it wrote it has counted no run, so the next run must
/// count from there. It ended with exit code 2 and no output, which a job reports as a failed run of the tool.
#[test]
fn a_counter_left_empty_by_a_killed_run_counts_as_no_run() {
    let dir = Scratch::new("fake-count-empty");
    let tool = stand_in(&dir.0, "ffprobe");
    dir.write("ffprobe.json", LISTING);
    dir.write("ffprobe.calls.json", "");

    let listed = run_in(&tool, None, &["-show_streams", "title_t00.mkv"]);

    assert_eq!((listed.status.code(), String::from_utf8_lossy(&listed.stderr).as_ref()), (Some(0), ""));
    assert_eq!(counts(&dir), serde_json::json!({"0": 1}));
}

/// A run never leaves the counter without its earlier counts, not even for a moment, so a run killed at any point
/// leaves a counter the next run can read. The reader stands for the kill: what one read call finds, a kill can leave
/// (`fs::read` makes two, and can join the counts of two runs). The counter's size stays the same, also from 9 runs to
/// 10: on Windows a read beside a write that made the file longer got the new counts cut at the old size.
#[test]
fn the_counter_is_whole_at_every_moment_of_a_later_run() {
    let dir = Scratch::new("fake-count-whole");
    let tool = stand_in(&dir.0, "ffprobe");
    dir.write("ffprobe.json", LISTING);
    let calls = dir.0.join("ffprobe.calls.json");
    let list = || assert_eq!(run_in(&tool, None, &["-show_streams", "title_t00.mkv"]).status.code(), Some(0));
    list();
    let size = || fs::metadata(&calls).unwrap().len();
    let mut sizes = BTreeSet::from([size()]);
    let done = AtomicBool::new(false);

    let broken = thread::scope(|scope| {
        let reader = scope.spawn(|| {
            let mut broken = Vec::new();
            while !done.load(Ordering::SeqCst) {
                let mut bytes = [0; 64];
                let found = fs::File::open(&calls).unwrap().read(&mut bytes).unwrap();
                if serde_json::from_slice::<serde_json::Value>(&bytes[..found]).is_err() {
                    broken.push(String::from_utf8_lossy(&bytes[..found]).into_owned());
                }
            }
            broken
        });
        (0..60).for_each(|_| {
            list();
            sizes.insert(size());
        });
        done.store(true, Ordering::SeqCst);
        reader.join().unwrap()
    });

    assert_eq!(broken, Vec::<String>::new());
    assert_eq!(counts(&dir), serde_json::json!({"0": 61}));
    assert_eq!(sizes, [size()].into(), "the counter's size changed");
}

/// Two runs of one tool at the same time are both counted, so neither writes an older, shorter count over a newer one.
#[test]
fn runs_at_the_same_time_are_all_counted() {
    let dir = Scratch::new("fake-count-overlap");
    let tool = stand_in(&dir.0, "ffprobe");
    dir.write("ffprobe.json", LISTING);

    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                for _ in 0..15 {
                    assert_eq!(run_in(&tool, None, &["-show_streams", "title_t00.mkv"]).status.code(), Some(0));
                }
            });
        }
    });

    assert_eq!(counts(&dir), serde_json::json!({"0": 60}));
}

#[test]
fn a_hanging_run_sleeps_until_killed() {
    let dir = Scratch::new("fake-hang");
    let tool = stand_in(&dir.0, "makemkvcon64");
    dir.write("makemkvcon64.json", r#"{"responses":[{"args_contain":["mkv"],"stdout":"rip.txt","hang_after_line":1}]}"#);
    dir.write("rip.txt", format!("MSG:5015,0,0,\"Saving 1 titles\"\n{SAVED}"));
    let mut child = retry_busy(|| {
        Command::new(&tool)
            .args(["-r", "mkv", "disc:0", "0", "out"])
            .env_remove("LAZYMKV_FAKE_DIR")
            .stdout(Stdio::piped())
            .spawn()
    })
    .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());

    // The blocking read waits for the first line however slowly a freshly copied executable starts.
    let mut first = String::new();
    stdout.read_line(&mut first).unwrap();
    assert_eq!(first, "MSG:5015,0,0,\"Saving 1 titles\"\n");
    std::thread::sleep(Duration::from_millis(150));
    assert!(child.try_wait().unwrap().is_none(), "the stand-in exited before it was killed");
    child.kill().unwrap();
    child.wait().unwrap();

    let mut rest = String::new();
    stdout.read_to_string(&mut rest).unwrap();
    assert_eq!(rest, "");
}

/// T5-R48: the files a response creates first exist while it hangs, so a stand-in worker can be killed after writing
/// its records. The wait for the file scales by ci_factor; the 150 ms check that it still runs is the hang test's.
#[test]
fn files_created_first_exist_while_the_run_hangs() {
    let dir = Scratch::new("fake-first");
    let tool = stand_in(&dir.0, "lazymkv-ocr");
    dir.write(
        "lazymkv-ocr.json",
        r#"{"responses":[{"args_contain":["--stream"],"hang_after_line":0,
            "creates_first":[{"dir_arg_from_end":1,"name":"sub-0.ocr.jsonl","copy_from":"records.txt"}]}]}"#,
    );
    dir.write("records.txt", "{\"pts\":1.0,\"size\":900}\n");
    let out = dir.0.join("out");
    let mut child = retry_busy(|| {
        Command::new(&tool)
            .args(["evidence.mks", "--stream", "0", "--clear-max", "64", "--out", out.to_str().unwrap()])
            .env_remove("LAZYMKV_FAKE_DIR")
            .spawn()
    })
    .unwrap();
    let file = out.join("sub-0.ocr.jsonl");
    let deadline = Instant::now() + Duration::from_secs(10) * ci_factor();
    while !file.is_file() {
        assert!(Instant::now() < deadline, "sub-0.ocr.jsonl was not created within 10 s");
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(150) * ci_factor());
    assert!(child.try_wait().unwrap().is_none(), "the stand-in exited before it was killed");
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"pts\":1.0,\"size\":900}\n");
}

/// T35-R30: a response pauses once it has printed the lines a pause names. No upper bound is asserted (T35-E4).
/// The pause is 1000 ms but the gap asserted is 300 ms, so a reader that wakes up to 700 ms late for line 1 still passes.
#[test]
fn a_response_pauses_after_the_lines_it_names() {
    let dir = Scratch::new("fake-pause");
    let tool = stand_in(&dir.0, "makemkvcon64");
    dir.write(
        "makemkvcon64.json",
        r#"{"responses":[{"args_contain":["mkv"],"stdout":"rip.txt","pauses":[{"after_line":1,"ms":1000}]}]}"#,
    );
    dir.write("rip.txt", "one\ntwo\nthree\n");
    let started = Instant::now();
    let mut child = retry_busy(|| {
        Command::new(&tool)
            .args(["-r", "mkv", "disc:0", "0", "out"])
            .env_remove("LAZYMKV_FAKE_DIR")
            .stdout(Stdio::piped())
            .spawn()
    })
    .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let (mut first, mut second, mut third) = (String::new(), String::new(), String::new());
    stdout.read_line(&mut first).unwrap();
    let first_at = Instant::now();
    stdout.read_line(&mut second).unwrap();
    let second_at = Instant::now();
    stdout.read_line(&mut third).unwrap();
    assert!(child.wait().unwrap().success());
    let took = started.elapsed();

    assert_eq!((first.as_str(), second.as_str(), third.as_str()), ("one\n", "two\n", "three\n"));
    assert!(second_at - first_at >= Duration::from_millis(300), "no pause after line 1: {:?}", second_at - first_at);
    assert!(took >= Duration::from_millis(1000), "the run took {took:?}");
}

#[test]
fn output_stops_at_the_given_line_and_exits_with_the_given_code() {
    let dir = Scratch::new("fake-stop");
    let tool = stand_in(&dir.0, "makemkvcon64");
    dir.write(
        "makemkvcon64.json",
        r#"{"responses":[{"args_contain":["mkv"],"stdout":"rip.txt","stop_after_line":2,"exit_code":4,
            "creates":[{"dir_arg_from_end":1,"name":"title_t00.mkv","copy_from":"sample.mkv"}]}]}"#,
    );
    dir.write("rip.txt", format!("MSG:5015,0,0,\"Saving 1 titles\"\nPRGV:10,32768,65536\n{SAVED}"));
    dir.write("sample.mkv", b"sample");
    let out = dir.0.join("out");

    let rip = run_in(&tool, None, &["-r", "mkv", "disc:0", "0", out.to_str().unwrap()]);

    assert_eq!(rip.status.code(), Some(4));
    assert_eq!(String::from_utf8_lossy(&rip.stdout), "MSG:5015,0,0,\"Saving 1 titles\"\nPRGV:10,32768,65536\n");
    assert!(!out.join("title_t00.mkv").exists());
}

#[test]
fn without_lazymkv_fake_dir_the_scenario_beside_the_executable_is_used() {
    let (dir, other) = (Scratch::new("fake-beside"), Scratch::new("fake-env"));
    let tool = stand_in(&dir.0, "makemkvcon64");
    dir.write("makemkvcon64.json", r#"{"responses":[{"args_contain":["info"],"exit_code":3}]}"#);
    other.write("makemkvcon64.json", r#"{"responses":[{"args_contain":["info"],"exit_code":5}]}"#);

    assert_eq!(run_in(&tool, None, &["-r", "--cache=1", "info", "disc:9999"]).status.code(), Some(3));
    assert_eq!(run_in(&tool, Some(&other.0), &["-r", "--cache=1", "info", "disc:9999"]).status.code(), Some(5));
}

#[test]
fn the_ffmpeg_stem_selects_ffmpeg_json() {
    let dir = Scratch::new("fake-ffmpeg");
    let tool = stand_in(&dir.0, "ffmpeg");
    dir.write("ffmpeg.json", r#"{"responses":[{"args_contain":["-f","streamhash"],"stdout":"hash.txt"}]}"#);
    dir.write("makemkvcon64.json", r#"{"responses":[{"args_contain":["-f"],"exit_code":9}]}"#);
    dir.write("hash.txt", "0,a,MD5=00\n");

    let hashed = run_in(&tool, None, &["-i", "raw.mkv", "-map", "0:1", "-f", "streamhash", "-hash", "md5", "-"]);

    assert_eq!(hashed.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&hashed.stdout), "0,a,MD5=00\n");
}

#[test]
fn a_create_in_cwd_writes_the_file_in_the_stand_ins_working_folder() {
    let (dir, work) = (Scratch::new("fake-cwd"), Scratch::new("fake-cwd-work"));
    let tool = stand_in(&dir.0, "ffmpeg");
    dir.write(
        "ffmpeg.json",
        r#"{"responses":[{"args_contain":["-/filter_complex"],"creates":[{"in_cwd":"raw-main-mix.txt","copy_from":"raw.txt"}]}]}"#,
    );
    dir.write("raw.txt", "lavfi.astats.Overall.RMS_level=-20.100000\n");
    let mut command = Command::new(&tool);
    command.args(["-v", "warning", "-i", "raw.mkv", "-/filter_complex", "graph.txt"]).current_dir(&work.0);
    command.env_remove("LAZYMKV_FAKE_DIR");
    let ran = retry_busy(|| command.output()).unwrap();
    assert_eq!(ran.status.code(), Some(0), "{}", String::from_utf8_lossy(&ran.stderr));
    assert_eq!(fs::read_to_string(work.0.join("raw-main-mix.txt")).unwrap(), "lavfi.astats.Overall.RMS_level=-20.100000\n");
    assert!(!dir.0.join("raw-main-mix.txt").exists(), "the file is in the working folder, not the scenario's");
}
