//! The engine's Decide over a job's own menu map (plan: agent mode step 5, Task 5): `<job folder>/menu-map.json` is
//! read, when it is there, through the reader `lazymkv-dev decide --menu` uses.

use std::fs;
use std::path::Path;

use lazymkv_core::menu::{FILE_NAME, FIXTURE};
use lazymkv_core::review::Note;
use lazymkv_engine::testkit::Harness;
use serde_json::{json, Value};

const KEY: &str = "t00-00800";

fn harness() -> Harness {
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &["movie-direct"], json!({}))
}

fn job_id(h: &Harness) -> String {
    format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase())
}

/// The made-up map of `lazymkv-core`'s tests with `disc_id` as its disc ID.
fn map_for(disc_id: &str) -> String {
    let mut map: Value = serde_json::from_str(FIXTURE).unwrap();
    map["disc"]["disc_id_sha1"] = json!(disc_id);
    serde_json::to_string_pretty(&map).unwrap()
}

/// The job's meta.json `disc_id`, which the stand-in disc's recording wrote.
fn disc_id_of(dir: &Path) -> String {
    let meta: Value = serde_json::from_slice(&fs::read(dir.join("meta.json")).unwrap()).unwrap();
    meta["disc_id"].as_str().expect("the job's meta.json has a disc_id").to_string()
}

/// Runs the job to Filed and returns its id. With `map` given, `menu-map.json` gets the text `map` makes from the job's
/// own disc ID before the title is ripped, so before Decide.
fn run(h: &Harness, map: Option<Box<dyn Fn(&str) -> String + Send + Sync>>) -> String {
    let id = job_id(h);
    if let Some(map) = map {
        let dir = h.job_dir(&id);
        h.on_spawn(&["mkv", "disc:0", KEY], move || {
            let text = map(&disc_id_of(&dir));
            fs::write(dir.join(FILE_NAME), text).unwrap();
        });
    }
    h.insert("tok0", "movie-direct");
    h.wait("Filed", |h| h.transitions(&id).iter().any(|line| line.new.as_str() == "Filed"));
    id
}

/// decide.json with the harness's own folder (which differs from one harness to the next) written as `<harness>`.
fn decide_text(h: &Harness, id: &str) -> String {
    let text = fs::read_to_string(h.job_dir(id).join(KEY).join("decide.json")).unwrap();
    text.replace(&h.data().parent().unwrap().display().to_string(), "<harness>")
}

fn decision_of(text: &str) -> Value {
    serde_json::from_str::<Value>(text).unwrap()["decision"].clone()
}

fn job_log(h: &Harness, id: &str) -> String {
    fs::read_to_string(h.job_dir(id).join("job.log")).unwrap()
}

fn has_note(h: &Harness, id: &str) -> bool {
    h.record(id).notes.iter().any(|noted| noted.note == Note::MenuMapNotUsed)
}

#[test]
fn a_job_with_a_map_decides_with_it() {
    let h = harness();
    let id = run(&h, Some(Box::new(map_for)));
    let text = decide_text(&h, &id);
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert!(doc["menu"]["identity"].as_str().unwrap().starts_with("disc_id matches"), "{}", doc["menu"]);
    let at = |word: &str| text.find(word).unwrap_or_else(|| panic!("{word}"));
    assert!(at("\"menu\"") < at("\"audio_rule_version\""));
    assert!(at("\"menu\"") < at("\"lazymkv_version\""));
    assert!(!has_note(&h, &id));
    assert!(!job_log(&h, &id).contains("menu map:"));
}

#[test]
fn a_map_of_another_disc_is_shown_and_does_not_act() {
    let without = harness();
    let plain = run(&without, None);
    let h = harness();
    let id = run(&h, Some(Box::new(|_| map_for("0123456789ABCDEF0123456789ABCDEF01234567"))));
    let doc: Value = serde_json::from_str(&decide_text(&h, &id)).unwrap();
    let skipped = doc["menu"]["skipped"].as_str().unwrap().to_string();
    assert!(skipped.starts_with("the map is for another disc: disc_id differs"), "{skipped}");
    assert_eq!(doc["decision"], decision_of(&decide_text(&without, &plain)));
    assert!(!has_note(&h, &id));
}

#[test]
fn a_map_that_does_not_read_decides_as_today() {
    let without = harness();
    let plain = run(&without, None);
    let h = harness();
    let id = run(&h, Some(Box::new(|_| "{".to_string())));
    assert_eq!(decide_text(&h, &id), decide_text(&without, &plain));
    let log = job_log(&h, &id);
    assert!(log.lines().any(|line| line.starts_with("menu map: not used: ")), "{log}");
    let record = h.record(&id);
    let noted: Vec<_> = record.notes.iter().filter(|noted| noted.note == Note::MenuMapNotUsed).collect();
    assert_eq!(noted.len(), 1, "{:?}", record.notes);
    assert_eq!(noted[0].detail, "the job's menu map does not read");
    assert!(!job_log(&without, &plain).contains("menu map:"));
}
