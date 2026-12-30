//! What only repeats among a disc's extras (the design of 2026-12-30), on the stand-in disc `movie-extras-twice`:
//! titles 1 and 2 have the same picture and the same sound, which each of them holds three times, and other subtitles.
//! Title 3 is a trailer that repeats nothing. TheDiscDB names titles 2 and 3.

use super::*;

/// Title 1's file when TheDiscDB names it too.
const ANOTHER: &str = "Other/Another One.mkv";
const NOT_COMPARED: &str = "its tracks were not compared: ";

/// The disc in an engine with `keep` as the user's answers on what to keep, beside those of today.
fn answered(keep: Value) -> Harness {
    let layers = ["movie-direct", "movie-extras", "movie-extras-twice"];
    Harness::new(Path::new(env!("CARGO_BIN_EXE_fake-tool")), &layers, json!({ "keep": keep }))
}

fn twice() -> Harness {
    answered(json!({"extras": "keep"}))
}

/// The same with a name for title 1, so that titles 1 and 2 are two extras, whatever is in them.
fn two_names() -> Harness {
    let h = twice();
    first_is_called(&h, "Another One");
    h
}

/// TheDiscDB's record of the disc with a name for title 1 too.
fn first_is_called(h: &Harness, name: &str) {
    let url = dischash_url(&h.fingerprint(DISC));
    let answer = fs::read(h.tools().join("thediscdb-extras.json")).unwrap();
    let mut record: Value = serde_json::from_slice(&answer).unwrap();
    let mut first = record["titles"][1].clone();
    assert_eq!(first["index"], 2);
    first["index"] = json!(1);
    first["source_file"] = json!("00901.mpls");
    first["segment_map"] = json!("11");
    first["item"] = json!({"title": name, "type": "Extra"});
    record["titles"].as_array_mut().unwrap().insert(1, first);
    h.http().answer(&url, 200, record.to_string().as_bytes());
    // The scenario's own answer is served first.
    h.http().get(&url, &[]).expect("the scenario answers its disc");
}

/// The staged file of the extra `key`.
fn rip_of(key: &str) -> String {
    format!("title_{}.mkv", &key[..3])
}

/// The extras whose tracks were read to compare them, one for each run.
fn compared(h: &Harness) -> Vec<&'static str> {
    let read = |spawn: lazymkv_platform::Spawn| {
        let hashes = spawn.args.iter().any(|arg| arg == "streamhash");
        EXTRAS.into_iter().find(|key| hashes && spawn.args.iter().any(|arg| arg.ends_with(&rip_of(key))))
    };
    h.spawns().into_iter().filter_map(read).collect()
}

/// The arguments of the last remux of `key`.
fn last_remux(h: &Harness, key: &str) -> Vec<String> {
    let is_remux = |args: &Vec<String>| args.iter().any(|arg| arg == "--gui-mode");
    let mut remuxes = h.spawns().into_iter().map(|spawn| spawn.args).filter(is_remux);
    remuxes.rfind(|args| args.iter().any(|arg| arg.contains(key))).unwrap_or_else(|| panic!("no remux of {key}"))
}

/// The tracks that the last remux of `key` took: those that follow `flag`.
fn tracks(h: &Harness, key: &str, flag: &str) -> String {
    let args = last_remux(h, key);
    let at = args.iter().position(|arg| arg == flag).unwrap_or_else(|| panic!("no {flag} in {args:?}"));
    args[at + 1].clone()
}

fn sounds(h: &Harness, key: &str) -> String {
    tracks(h, key, "--audio-tracks")
}

/// How often job.log has a line that ends with `line`.
fn logged(h: &Harness, id: &str, line: &str) -> usize {
    job_log(h, id).lines().filter(|logged| logged.ends_with(line)).count()
}

/// Gives the new file of `key` the header that it has with every track of its rip.
fn whole(h: &Harness, key: &str) {
    let header = format!("whole-ident-{}.json", &key[1..3]);
    let partial = format!("{key}.mkv.partial");
    change_answer(h, "mkvmerge.json", &["-J", &partial], |answer| answer["stdout"] = json!(header));
}

/// Fault 1 of the first real disc with extras.
#[test]
fn an_extra_holds_each_sound_once() {
    let h = two_names();
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(in_library(&h), beside(FOLDER, &[ANOTHER, MAKING, TEASER]));
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1", "1", "1"]);
    assert_eq!(tracks(&h, EXTRAS[0], "--subtitle-tracks"), "4,5");
    let args = last_remux(&h, EXTRAS[0]);
    assert!(args.windows(2).any(|pair| pair == ["--default-track-flag", "1:yes"]), "{args:?}");
    assert_eq!(compared(&h), [EXTRAS[0], EXTRAS[1]]);
    let runs: Vec<Vec<String>> = h.spawns().into_iter().map(|spawn| spawn.args).collect();
    let first = |needle: &str| runs.iter().position(|args| args.iter().any(|arg| arg == needle)).expect("the run");
    let is_read = |args: &Vec<String>| args.iter().any(|arg| arg.ends_with(&rip_of(EXTRAS[0]))) && args[0] == "-i";
    let read = runs.iter().position(is_read).expect("the first read");
    assert!(read > first("--gui-mode"), "the movie does not wait for its extras");
    assert_eq!(logged(&h, &id, "t01-00901: left out 2 sound tracks that are copies of others"), 1);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

#[test]
fn with_both_answers_on_keep_every_track_stays() {
    let h = answered(json!({"extras": "keep", "same_track_twice": "keep", "further_subtitles": "keep"}));
    first_is_called(&h, "Another One");
    whole(&h, EXTRAS[0]);
    whole(&h, EXTRAS[1]);
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(compared(&h), Vec::<&str>::new());
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1,2,3", "1,2,3", "1"]);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

/// Review Focus: nothing about an extra that cannot be read leaves it out.
#[test]
fn an_extra_that_cannot_be_compared_is_filed_whole() {
    let h = two_names();
    change_answer(&h, "ffmpeg.json", &["streamhash", "title_t01.mkv"], |answer| answer["exit_code"] = json!(1));
    whole(&h, EXTRAS[0]);
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1,2,3", "1", "1"]);
    assert_eq!(logged(&h, &id, &format!("t01-00901: {NOT_COMPARED}ffmpeg exited with code 1")), 1);
    assert_eq!(notes(&h, &id), Vec::<String>::new());

    // FFmpeg is gone once the movie is filed.
    let h = two_names();
    whole(&h, EXTRAS[0]);
    whole(&h, EXTRAS[1]);
    let ffmpeg = h.tools().join(exe_name(Tool::Ffmpeg));
    h.on_spawn(&["--gui-mode", "-o", FILM], move || fs::rename(&ffmpeg, ffmpeg.with_extension("gone")).unwrap());
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1,2,3", "1,2,3", "1"]);
    let log = job_log(&h, &id);
    for key in [EXTRAS[0], EXTRAS[1]] {
        let head = format!("{key}: {NOT_COMPARED}");
        let reasons: Vec<&str> = log.lines().filter_map(|line| Some(line.split_once(&head)?.1)).collect();
        assert_eq!(reasons, ["ffmpeg was not found"], "{log}");
    }
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

#[test]
fn a_share_lost_while_the_extras_are_compared_goes_on_later() {
    let h = two_names();
    let needles = ["streamhash", "title_t01.mkv"];
    first_answer(&h, "ffmpeg.json", &needles, |answer| answer["exit_code"] = json!(1));
    let staging = h.staging().to_str().unwrap().to_string();
    let lost = lose_at_spawn(&h, &needles);
    h.insert("tok0", DISC);
    h.deliver();
    lost.lose(&h, &staging);
    let id = job_of(&h, DISC);
    h.wait("the job waits for the share", |h| logged_state(h, &id) == "AwaitingShare");
    h.settle();
    let message = h.record(&id).message.unwrap_or_default();
    assert!(message.starts_with("t01-00901: ") && message.contains(&staging), "{message}");
    assert_eq!(in_library(&h), beside(FOLDER, &[]));
    h.shares().set_reach(&staging, Reach::Reachable);
    h.timers().fire_lasting(SHARE_CHECK_MINUTES);
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[ANOTHER, MAKING, TEASER]));
    assert_eq!(remuxes(&h), [1, 1, 1, 1]);
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1", "1", "1"]);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
    assert!(!job_log(&h, &id).contains(NOT_COMPARED), "{}", job_log(&h, &id));
}

#[test]
fn a_cancel_while_the_extras_are_compared_ends_filed() {
    let h = two_names();
    hold_without_watchdogs(&h);
    let hangs = |answer: &mut Value| answer["hang_after_line"] = json!(0);
    change_answer(&h, "ffmpeg.json", &["streamhash", "title_t01.mkv"], hangs);
    h.insert("tok0", DISC);
    let id = job_of(&h, DISC);
    h.wait("the first extra is read", |h| compared(h) == [EXTRAS[0]]);
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("cancel", json!({"job": id})), Value::Null);
    h.settle();
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[]));
    assert_eq!(notes(&h, &id), EXTRAS.map(|key| format!("{key}: left out: it was stopped")));
    assert_eq!(compared(&h), [EXTRAS[0]]);
    assert!(!job_log(&h, &id).contains(NOT_COMPARED), "{}", job_log(&h, &id));
}

#[test]
fn a_second_filing_does_not_read_again() {
    let h = two_names();
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(compared(&h), [EXTRAS[0], EXTRAS[1]]);
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(compared(&h), [EXTRAS[0], EXTRAS[1]]);
    assert_eq!(sounds(&h, EXTRAS[0]), "1");

    // A run that did not end well is no answer.
    fs::remove_file(h.job_dir(&id).join(EXTRAS[0]).join("extra-streamhash.txt.exit.json")).unwrap();
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(compared(&h), [EXTRAS[0], EXTRAS[1], EXTRAS[0]]);
}

/// A job whose extras could not be read when it was filed, so that titles 1 and 2 were filed with every track, and that
/// can be read now. The header of title 1's file says so. A later remux of title 1 gives other bytes.
fn filed_whole(h: &Harness) -> String {
    let failed = |answer: &mut Value| answer["exit_code"] = json!(1);
    let later = |answer: &mut Value| answer["creates"][0]["copy_from"] = json!("proxy-placeholder.mka");
    change_answer(h, "mkvmerge.json", &["--gui-mode", "-o", EXTRAS[0]], later);
    first_remux(h, EXTRAS[0], |remux| remux["creates"][0]["copy_from"] = json!("placeholder.mkv"));
    for key in [EXTRAS[0], EXTRAS[1]] {
        first_answer(h, "ffmpeg.json", &["streamhash", &rip_of(key)], failed);
        let header = format!("whole-ident-{}.json", &key[1..3]);
        let partial = format!("{key}.mkv.partial");
        first_answer(h, "mkvmerge.json", &["-J", &partial], |answer| answer["stdout"] = json!(header));
    }
    change_answer(h, "mkvmerge.json", &["-J", "Another One.mkv"], |answer| {
        answer["stdout"] = json!("whole-ident-01.json");
    });
    let id = run_job(h, "tok0", DISC);
    film_is_filed(h, &id);
    assert_eq!(EXTRAS.map(|key| sounds(h, key)), ["1,2,3", "1,2,3", "1"]);
    id
}

#[test]
fn an_extra_filed_with_every_track_is_made_again() {
    let h = two_names();
    let id = filed_whole(&h);
    let theirs = h.library().join(FOLDER).join(MAKING);
    fs::write(&theirs, THEIRS).unwrap();
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[ANOTHER, MAKING, TEASER]));
    assert_eq!(remuxes(&h), [2, 2, 1, 1]);
    assert_eq!(sounds(&h, EXTRAS[0]), "1");
    let made = fs::read(h.library().join(FOLDER).join(ANOTHER)).unwrap();
    assert_eq!(made, fs::read(h.tools().join("proxy-placeholder.mka")).unwrap());
    let filed = title(&h.record(&id), EXTRAS[0]).in_library.clone().unwrap();
    assert_eq!((PathBuf::from(&filed.path), filed.size), (h.library().join(FOLDER).join(ANOTHER), made.len() as u64));
    assert_eq!(fs::read(&theirs).unwrap(), THEIRS);
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t02-00902: left out: ") && note.ends_with(THERE), "{note}");
}

/// The file it has is better than none, and nothing was left out.
#[test]
fn an_extra_that_cannot_be_made_again_keeps_its_file() {
    let h = two_names();
    let id = filed_whole(&h);
    let old = title(&h.record(&id), EXTRAS[0]).in_library.clone();
    // The first answer has been given, so this is the later one.
    let path = h.tools().join("mkvmerge.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let needles = json!(["--gui-mode", "-o", EXTRAS[0]]);
    let mut answers = scenario["responses"].as_array_mut().unwrap().iter_mut();
    answers.rfind(|answer| answer["args_contain"] == needles).unwrap()["exit_code"] = json!(2);
    put(&path, &serde_json::to_vec(&scenario).unwrap());
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[ANOTHER, MAKING, TEASER]));
    assert_eq!(remuxes(&h)[1], 2);
    let kept = fs::read(h.library().join(FOLDER).join(ANOTHER)).unwrap();
    assert_eq!(kept, fs::read(h.tools().join("placeholder.mkv")).unwrap());
    let record = h.record(&id);
    assert_eq!((&title(&record, EXTRAS[0]).filed, &title(&record, EXTRAS[0]).in_library), (&old, &old));
    assert_eq!(notes(&h, &id), Vec::<String>::new());
    let log = job_log(&h, &id);
    assert!(log.contains("t01-00901: its file in the library stays as it is: "), "{log}");
}

/// Design part "How it works", 9: the file of another job of this disc, from before the copies were left out.
#[test]
fn an_extra_filed_with_every_track_is_known_on_a_second_disc() {
    let h = twice();
    let commentary = |answer: &mut Value| answer["stdout"] = json!("hashes-02-commentary.txt");
    change_answer(&h, "ffmpeg.json", &["streamhash", "title_t02.mkv"], commentary);
    let whole = |answer: &mut Value| answer["stdout"] = json!("whole-ident-01.json");
    change_answer(&h, "mkvmerge.json", &["-J", "Extra 01 (5 min).mkv"], whole);
    let old = h.library().join(FOLDER).join(UNNAMED);
    fs::create_dir_all(old.parent().unwrap()).unwrap();
    fs::write(&old, THEIRS).unwrap();
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[UNNAMED, MAKING, TEASER]));
    assert_eq!(fs::read(&old).unwrap(), THEIRS);
    recorded(&h, &id, FOLDER, [None, Some(MAKING), Some(TEASER)]);
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t01-00901: left out: ") && note.ends_with(THERE), "{note}");
}
