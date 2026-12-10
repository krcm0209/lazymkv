//! Whole jobs over the stand-in tools that keep a Java menu's files while they are `Detected` (plan: agent mode step 3,
//! KF-9 to KF-14): the new job's recording and the Fingerprint step of a restart, with agent mode off and on.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lazymkv_core::job::{Event, State};
use lazymkv_core::record::{JobRecord, Transition};
use lazymkv_core::review::{Note, Noted};
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

/// The scenario whose stand-in tools the harness copies; the discs below are synthetic, so only the recording runs.
const SCENARIO: &str = "movie-direct";
/// A synthetic disc, as `Harness::insert` builds any name that is not the scenario's.
const DISC: &str = "java-disc";
/// The five files a Java disc adds to the synthetic disc, all of them menu files (KF-3).
const JAVA_FILES: [(&str, &[u8]); 5] = [
    ("BDMV/BDJO/00000.bdjo", b"BDJO0200"),
    ("BDMV/JAR/00000.jar", b"PK\x03\x04jar"),
    ("BDMV/JAR/00000/a.png", b"\x89PNG"),
    ("BDMV/CLIPINF/00001.clpi", b"HDMV0200"),
    ("CERTIFICATE/id.bdmv", b"BDID0200"),
];
const JAR: &str = "BDMV/JAR/00000.jar";
const MIB: u64 = 1024 * 1024;

fn off() -> Value {
    json!({"keep_tuning_evidence": false, "drive_settle_s": 0, "drive_ready_timeout_s": 1})
}

fn on() -> Value {
    let mut settings = off();
    settings["menu_agent_command"] = json!(["agent"]);
    settings
}

fn harness(settings: Value) -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &[SCENARIO], settings)
}

/// The synthetic disc `DISC` with the five Java files added, built before `insert`.
fn java_disc(h: &Harness) -> PathBuf {
    let root = h.volume_root(DISC);
    for (path, bytes) in JAVA_FILES {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
    }
    root
}

fn only_job(h: &Harness) -> String {
    let ids = h.job_ids();
    assert_eq!(ids.len(), 1, "{ids:?}");
    ids[0].clone()
}

fn job_log(dir: &Path) -> String {
    fs::read_to_string(dir.join("job.log")).unwrap_or_default()
}

fn state_json(dir: &Path) -> JobRecord {
    serde_json::from_slice(&fs::read(dir.join("state.json")).unwrap()).unwrap()
}

fn our_note(record: &JobRecord) -> Option<&Noted> {
    record.notes.iter().find(|noted| noted.note == Note::MenuFilesNotKept)
}

/// Every file under `dir`, by its `/`-joined path relative to `dir`, with its bytes; empty when `dir` is missing.
fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(base: &Path, dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(base, &path, files);
            } else {
                let parts: Vec<String> = path
                    .strip_prefix(base)
                    .unwrap()
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                files.insert(parts.join("/"), fs::read(&path).unwrap());
            }
        }
    }
    let mut files = BTreeMap::new();
    if dir.is_dir() {
        walk(dir, dir, &mut files);
    }
    files
}

/// The job's lines about its menu files: those `menu_keep` writes, which start with `menu files:` or are a note's
/// sentence.
fn menu_lines(log: &str) -> Vec<&str> {
    log.lines().filter(|line| line.starts_with("menu files:") || line.starts_with("the disc's menu files")).collect()
}

/// Puts a job that reached Fingerprinted back in Detected with only its first transition, as a stop during the
/// recording leaves it (as `engine_restart.rs`' `a_restart_in_detected_after_a_finished_recording_fingerprints_again`
/// does), and restarts the engine, which resumes Detected with the Fingerprint step.
fn restart_in_detected(h: &Harness, dir: &Path) {
    let mut record = state_json(dir);
    record.state = State::Detected;
    fs::write(dir.join("state.json"), serde_json::to_vec(&record).unwrap()).unwrap();
    let text = fs::read_to_string(dir.join("transitions.jsonl")).unwrap();
    fs::write(dir.join("transitions.jsonl"), format!("{}\n", text.lines().next().unwrap())).unwrap();
    h.restart();
}

/// The restart's transition and the one after it: EngineRestart from Detected, then FingerprintDone, so the
/// recording was put in place.
fn assert_fingerprinted_after_restart(dir: &Path) {
    let lines: Vec<Transition> = fs::read_to_string(dir.join("transitions.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let at = lines.iter().position(|t| matches!(t.event, Some(Event::EngineRestart { .. }))).expect("a restart");
    assert_eq!(lines[at].old, Some(State::Detected));
    assert_eq!(lines[at + 1].event, Some(Event::FingerprintDone), "{lines:?}");
    assert_eq!(lines[at + 1].new, State::Fingerprinted);
}

fn pad_the_jar(root: &Path, length: u64) {
    fs::OpenOptions::new().write(true).open(root.join(JAR)).unwrap().set_len(length).unwrap();
}

/// The job folder's recording: files.json, meta.json and every nav file with its bytes.
fn recording(dir: &Path) -> (Vec<u8>, Vec<u8>, BTreeMap<String, Vec<u8>>) {
    (fs::read(dir.join("files.json")).unwrap(), fs::read(dir.join("meta.json")).unwrap(), tree(&dir.join("nav")))
}

#[test]
fn with_the_mode_off_a_java_disc_leaves_no_menu_files_no_line_and_no_note() {
    let h = harness(off());
    java_disc(&h);
    h.insert("tok0", DISC);
    h.run_until("Fingerprinted");
    let dir = h.job_dir(&only_job(&h));
    assert!(!dir.join("menu-files").exists());
    assert!(!dir.join("menu-files.lazymkv-new").exists());
    let log = job_log(&dir);
    assert!(menu_lines(&log).is_empty(), "{log}");
    assert_eq!(our_note(&state_json(&dir)), None);
}

#[test]
fn with_the_mode_on_a_java_disc_s_menu_files_are_in_the_job_folder_when_it_is_fingerprinted() {
    let h = harness(on());
    java_disc(&h);
    h.insert("tok0", DISC);
    h.run_until("Fingerprinted");
    let dir = h.job_dir(&only_job(&h));
    let expected: BTreeMap<String, Vec<u8>> =
        JAVA_FILES.iter().map(|(path, bytes)| (path.to_string(), bytes.to_vec())).collect();
    assert_eq!(tree(&dir.join("menu-files")), expected);
    assert!(!dir.join("menu-files.lazymkv-new").exists());
    let log = job_log(&dir);
    assert_eq!(menu_lines(&log), vec!["menu files: kept 5 files, 0.0 MiB"], "{log}");
    assert_eq!(our_note(&state_json(&dir)), None);
    // The same disc with the mode off gives the same recording. Nothing in these three files is run-specific here:
    // meta.json's captured_unix is the FakeHost's clock, which starts at the same second in every harness and is not
    // moved, the label is the disc's name, and files.json and nav hold paths relative to the disc.
    let without = harness(off());
    java_disc(&without);
    without.insert("tok0", DISC);
    without.run_until("Fingerprinted");
    let other = without.job_dir(&only_job(&without));
    assert_eq!(recording(&dir), recording(&other));
}

#[test]
fn with_the_mode_on_a_disc_without_a_java_menu_keeps_nothing_and_notes_nothing() {
    let h = harness(on());
    h.insert("tok0", DISC);
    h.run_until("Fingerprinted");
    let dir = h.job_dir(&only_job(&h));
    assert!(!dir.join("menu-files").exists());
    assert!(!dir.join("menu-files.lazymkv-new").exists());
    let log = job_log(&dir);
    assert_eq!(menu_lines(&log), vec!["menu files: none kept, the disc has no Java menu"], "{log}");
    assert_eq!(our_note(&state_json(&dir)), None);
}

#[test]
fn a_padded_java_folder_keeps_nothing_notes_it_and_the_job_goes_on() {
    let h = harness(on());
    let root = java_disc(&h);
    pad_the_jar(&root, 600 * MIB);
    h.insert("tok0", DISC);
    h.run_until("Fingerprinted");
    let dir = h.job_dir(&only_job(&h));
    assert!(!dir.join("menu-files").exists());
    assert!(!dir.join("menu-files.lazymkv-new").exists());
    let record = state_json(&dir);
    assert_eq!(record.state, State::Fingerprinted);
    let detail = &our_note(&record).expect("the note").detail;
    let start = "the disc's menu files are 600.0 MiB in 5 files, over the cap of 512 MiB";
    assert!(detail.starts_with(start), "{detail}");
    let log = job_log(&dir);
    assert_eq!(menu_lines(&log), vec![detail.as_str()], "{log}");
}

/// Restores a file's mode when the test ends, so the harness can remove its scratch folder.
#[cfg(unix)]
struct Readable(PathBuf);

#[cfg(unix)]
impl Drop for Readable {
    fn drop(&mut self) {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o644));
    }
}

#[cfg(unix)]
#[test]
fn an_unreadable_menu_file_keeps_nothing_notes_it_and_the_job_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    let h = harness(on());
    let root = java_disc(&h);
    let jar = root.join(JAR);
    let _readable = Readable(jar.clone());
    fs::set_permissions(&jar, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::File::open(&jar).is_ok() {
        // A user who reads every file (root) cannot make this failure; the test says nothing then.
        eprintln!("skipped: {} is readable with mode 000", jar.display());
        return;
    }
    h.insert("tok0", DISC);
    h.run_until("Fingerprinted");
    let dir = h.job_dir(&only_job(&h));
    assert!(!dir.join("menu-files").exists());
    assert!(!dir.join("menu-files.lazymkv-new").exists());
    let record = state_json(&dir);
    assert_eq!(record.state, State::Fingerprinted);
    let detail = &our_note(&record).expect("the note").detail;
    assert!(detail.starts_with("the disc's menu files could not be kept (BDMV/JAR/00000.jar: "), "{detail}");
}

#[test]
fn a_restart_in_detected_keeps_the_kept_folder_and_removes_a_leftover() {
    let h = harness(on());
    java_disc(&h);
    h.insert("tok0", DISC);
    h.run_until("Fingerprinted");
    let dir = h.job_dir(&only_job(&h));
    let kept = tree(&dir.join("menu-files"));
    assert_eq!(kept.len(), 5);
    fs::create_dir_all(dir.join("menu-files.lazymkv-new")).unwrap();
    fs::write(dir.join("menu-files.lazymkv-new").join("stale"), b"stale").unwrap();
    restart_in_detected(&h, &dir);
    h.run_until("Fingerprinted");
    assert_fingerprinted_after_restart(&dir);
    assert_eq!(tree(&dir.join("menu-files")), kept);
    assert!(!dir.join("menu-files.lazymkv-new").exists());
    assert!(!dir.join("fingerprint.lazymkv-new").exists());
    assert!(!dir.join("fingerprint.lazymkv-old").exists());
    let log = job_log(&dir);
    assert_eq!(menu_lines(&log).last(), Some(&"menu files: already kept"), "{log}");
    assert_eq!(our_note(&state_json(&dir)), None);
}

/// The ruling made after the plan: the first pass fails by the cap rather than by an unreadable file, so this runs on
/// every system. The restart's recording writes a new files.json; the fingerprint reads only the clips' sizes, so it
/// does not change.
#[test]
fn a_restart_in_detected_keeps_the_files_a_first_pass_could_not() {
    let h = harness(on());
    let root = java_disc(&h);
    pad_the_jar(&root, 600 * MIB);
    h.insert("tok0", DISC);
    h.run_until("Fingerprinted");
    let dir = h.job_dir(&only_job(&h));
    assert!(our_note(&state_json(&dir)).is_some(), "the first pass notes the cap");
    assert!(!dir.join("menu-files").exists());
    pad_the_jar(&root, 6);
    restart_in_detected(&h, &dir);
    h.run_until("Fingerprinted");
    assert_fingerprinted_after_restart(&dir);
    let kept = tree(&dir.join("menu-files"));
    assert_eq!(kept.len(), 5, "{:?}", kept.keys());
    assert_eq!(kept[JAR], b"PK\x03\x04ja".to_vec());
    assert_eq!(our_note(&state_json(&dir)), None);
    let log = job_log(&dir);
    assert_eq!(menu_lines(&log).last(), Some(&"menu files: kept 5 files, 0.0 MiB"), "{log}");
}
