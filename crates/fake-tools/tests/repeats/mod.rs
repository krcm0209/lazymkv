//! What only repeats among a disc's extras (the design of 2026-12-30), on the stand-in disc `movie-extras-twice`:
//! titles 1 and 2 have the same picture and the same sound, which each of them holds three times, and other subtitles.
//! Title 3 is a trailer that repeats nothing. TheDiscDB names titles 2 and 3.

use super::*;
use common::kept_tracks;

/// Title 1's file when TheDiscDB names it too.
const ANOTHER: &str = "Other/Another One.mkv";
/// Title 1's file when the name it takes over is another file's already.
const SECOND_MAKING: &str = "Featurettes/Making the Movie (2).mkv";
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
    let read = |spawn: Spawn| {
        let hashes = spawn.args.iter().any(|arg| arg == "streamhash");
        EXTRAS.into_iter().find(|key| hashes && spawn.args.iter().any(|arg| arg.ends_with(&rip_of(key))))
    };
    h.spawns().into_iter().filter_map(read).collect()
}

/// The last remux of `key`.
fn last_remux(h: &Harness, key: &str) -> Spawn {
    let of_it = |spawn: &Spawn| spawn.args.iter().any(|arg| arg.contains(key));
    remuxes_run(h).into_iter().rfind(of_it).unwrap_or_else(|| panic!("no remux of {key}"))
}

/// The tracks of `kind` that the last remux of `key` took from its rip.
fn tracks(h: &Harness, key: &str, kind: &str) -> String {
    kept_tracks(h, &last_remux(h, key), &format!("header-{}.json", &key[1..3]), kind)
}

fn sounds(h: &Harness, key: &str) -> String {
    tracks(h, key, "audio")
}

/// How often job.log has a line that ends with `line`.
fn logged(h: &Harness, id: &str, line: &str) -> usize {
    job_log(h, id).lines().filter(|logged| logged.ends_with(line)).count()
}

/// Gives each new file of `key`, or the first one alone, the header that it has with every track of its rip, and the
/// copy that makes it its report.
fn whole(h: &Harness, key: &str, first_alone: bool) {
    let set = |file: &str, needles: &[&str], field: &str, name: String| {
        let set = |answer: &mut Value| answer[field] = json!(name);
        match first_alone {
            true => first_answer(h, file, needles, set),
            false => change_answer(h, file, needles, set),
        }
    };
    let (number, partial) = (&key[1..3], format!("{key}.mkv.partial"));
    set("ffprobe-files.json", &["stream_disposition", &partial], "stdout", format!("header-whole-{number}.json"));
    set("ffmpeg-files.json", &remux_of(key), "stderr", format!("whole-report-{number}.txt"));
}

/// Gives the library's file `file` the header of the new file of the title `number`: with every track of its rip when
/// `form` is `whole`, and without the copies when it is `partial`.
fn stands_there(h: &Harness, file: &str, form: &str, number: &str) {
    header_answer(h, file, |answer| answer["stdout"] = json!(format!("header-{form}-{number}.json")));
}

/// Makes a copy fail.
fn fails(remux: &mut Value) {
    remux["exit_code"] = json!(1);
    remux["stderr"] = json!("copy-error.txt");
}

/// Fault 1 of the first real disc with extras.
#[test]
fn an_extra_holds_each_sound_once() {
    let h = two_names();
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(in_library(&h), beside(FOLDER, &[ANOTHER, MAKING, TEASER]));
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1", "1", "1"]);
    assert_eq!(tracks(&h, EXTRAS[0], "subtitles"), "4,5");
    let args = last_remux(&h, EXTRAS[0]).args;
    assert!(args.windows(2).any(|pair| pair == ["-disposition:1", "default"]), "{args:?}");
    assert_eq!(compared(&h), [EXTRAS[0], EXTRAS[1]]);
    let runs = h.spawns();
    let first = |needles: &[&str]| {
        let holds = |spawn: &Spawn| needles.iter().all(|needle| spawn.args.iter().any(|arg| arg.contains(needle)));
        runs.iter().position(holds).unwrap_or_else(|| panic!("no run with {needles:?}"))
    };
    let read = first(&["streamhash", &rip_of(EXTRAS[0])]);
    assert!(read > first(&remux_of(FILM)), "the movie does not wait for its extras");
    assert_eq!(logged(&h, &id, "t01-00901: left out 2 sound tracks that are copies of others"), 1);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

#[test]
fn with_both_answers_on_keep_every_track_stays() {
    let h = answered(json!({"extras": "keep", "same_track_twice": "keep", "further_subtitles": "keep"}));
    first_is_called(&h, "Another One");
    whole(&h, EXTRAS[0], false);
    whole(&h, EXTRAS[1], false);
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
    whole(&h, EXTRAS[0], false);
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1,2,3", "1", "1"]);
    assert_eq!(logged(&h, &id, &format!("t01-00901: {NOT_COMPARED}ffmpeg exited with code 1")), 1);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

/// FM-R28: the header of an old job's extra is read again before the extras are compared, and once more when the extra
/// is filed. One that is read only the second time is filed with every track, and job.log says why.
#[test]
fn an_old_extra_that_is_read_at_the_second_try_says_that_it_was_not_compared() {
    let h = two_names();
    whole(&h, EXTRAS[0], true);
    let id = stopped_before_the_filing(&h);
    swap_header_in(&h.job_dir(&id).join(EXTRAS[0]));
    fs::remove_file(h.tools().join("ffprobe-files.calls.json")).unwrap();
    let failed = |answer: &mut Value| answer["exit_code"] = json!(1);
    first_answer(&h, "ffprobe-files.json", &["stream_disposition", "title_t01.mkv"], failed);
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[ANOTHER, MAKING, TEASER]));
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1,2,3", "1", "1"]);
    let line = format!("t01-00901: {NOT_COMPARED}the rip: ffprobe exited with code 1");
    assert_eq!(logged(&h, &id, &line), 1, "{}", job_log(&h, &id));
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

/// FFmpeg both compares the extras and copies them. When it is gone once the movie is filed, job.log says of the two
/// that they were not compared, and nothing says of one that it repeats the other. Once it is back, filing the job
/// again brings the one that repeats nothing.
#[test]
fn without_ffmpeg_no_extra_is_taken_for_a_repeat() {
    let h = twice();
    let ffmpeg = h.tools().join(exe_name(Tool::Ffmpeg));
    let gone = ffmpeg.with_extension("gone");
    h.file_rename_with({
        let (ffmpeg, gone) = (ffmpeg.clone(), gone.clone());
        move |_, _| {
            let _ = fs::rename(&ffmpeg, &gone);
            None
        }
    });
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[]));
    assert_eq!((compared(&h), remuxes(&h)), (Vec::new(), [1, 0, 0, 0]));
    let log = job_log(&h, &id);
    for (key, times) in EXTRAS.into_iter().zip([1, 1, 0]) {
        let head = format!("{key}: {NOT_COMPARED}");
        let reasons: Vec<&str> = log.lines().filter_map(|line| Some(line.split_once(&head)?.1)).collect();
        assert_eq!(reasons, vec!["ffmpeg was not found"; times], "{log}");
    }
    assert_eq!(notes(&h, &id), EXTRAS.map(|key| format!("{key}: left out: ffmpeg was not found")));

    h.file_rename_with(|_, _| None);
    fs::rename(&gone, &ffmpeg).unwrap();
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(compared(&h), [EXTRAS[0], EXTRAS[1]]);
    assert_eq!(remuxes(&h).iter().sum::<usize>(), 2 + 2, "{:?}", notes(&h, &id));
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(!note.contains("not found"), "{note}");
}

/// Makes the first read of `key` break off as the real FFmpeg does: exit code 0, an error line, and checksums of what
/// it had read until then, here of nothing, so that every track seems to be a copy of the others.
fn first_read_breaks_off(h: &Harness, key: &str) {
    let nothing = "d41d8cd98f00b204e9800998ecf8427e";
    let kinds = ["v", "a", "a", "a", "s", "s"].into_iter().enumerate();
    let sums: String = kinds.map(|(id, kind)| format!("{id},{kind},MD5={nothing}\n")).collect();
    fs::write(h.tools().join("cut-hashes.txt"), sums).unwrap();
    let line = "[in#0/matroska,webm @ 0x7715014000] [error] Error during demuxing: Input/output error\n";
    fs::write(h.tools().join("cut-stderr.txt"), line).unwrap();
    first_answer(h, "ffmpeg.json", &["streamhash", &rip_of(key)], |answer| {
        answer["stdout"] = json!("cut-hashes.txt");
        answer["stderr"] = json!("cut-stderr.txt");
    });
}

/// FM-R9: exit code 0 does not say that the rip was read to its end.
#[test]
fn a_read_that_breaks_off_is_not_believed() {
    let h = two_names();
    first_read_breaks_off(&h, EXTRAS[0]);
    whole(&h, EXTRAS[0], true);
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(EXTRAS.map(|key| sounds(&h, key)), ["1,2,3", "1", "1"]);
    let why = "ffmpeg did not read the rip to its end (Error during demuxing)";
    assert_eq!(logged(&h, &id, &format!("t01-00901: {NOT_COMPARED}{why}")), 1, "{}", job_log(&h, &id));
    assert_eq!(notes(&h, &id), Vec::<String>::new());

    // What it left in the job folder is not used later either.
    review(&h, &id, "refinalise", another_film(&h));
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(compared(&h), [EXTRAS[0], EXTRAS[1], EXTRAS[0]]);
    assert_eq!((sounds(&h, EXTRAS[0]), tracks(&h, EXTRAS[0], "subtitles")), ("1".into(), "4,5".into()));
}

#[test]
fn a_share_lost_while_the_extras_are_compared_goes_on_later() {
    let h = two_names();
    let needles = ["streamhash", "title_t01.mkv"];
    first_read_breaks_off(&h, EXTRAS[0]);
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
    assert_eq!(compared(&h), [EXTRAS[0], EXTRAS[0], EXTRAS[1]]);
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
    for key in [EXTRAS[0], EXTRAS[1]] {
        first_answer(h, "ffmpeg.json", &["streamhash", &rip_of(key)], failed);
        whole(h, key, true);
    }
    later_remux(h, EXTRAS[0], |remux| remux["creates"][0]["copy_from"] = json!("proxy-placeholder.mka"));
    stands_there(h, "Another One.mkv", "whole", "01");
    let id = run_job(h, "tok0", DISC);
    film_is_filed(h, &id);
    assert_eq!(EXTRAS.map(|key| sounds(h, key)), ["1,2,3", "1,2,3", "1"]);
    id
}

/// Makes every remux of `key` but the first one go as `change` says.
fn later_remux(h: &Harness, key: &str, change: impl FnOnce(&mut Value)) {
    let path = h.tools().join("ffmpeg-files.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let needles = json!(remux_of(key));
    let answers = scenario["responses"].as_array_mut().unwrap().iter_mut();
    let mut of_it: Vec<&mut Value> = answers.filter(|answer| answer["args_contain"] == needles).collect();
    assert_eq!(of_it.len(), 2, "the first remux of {key} and the later ones");
    change(of_it.pop().unwrap());
    put(&path, &serde_json::to_vec(&scenario).unwrap());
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

/// FM-13: from the disc to the last filed extra no `mkvmerge` runs, not even for its version. The job reads what it has
/// ripped and made, its own file that is made again, and a file that somebody has put in the place of another one.
#[test]
fn no_mkvmerge_runs_in_a_job_with_extras() {
    let h = two_names();
    let id = filed_whole(&h);
    fs::write(h.library().join(FOLDER).join(MAKING), THEIRS).unwrap();
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(remuxes(&h), [2, 2, 1, 1]);
    for key in [EXTRAS[0], EXTRAS[1]] {
        assert!(h.job_dir(&id).join(key).join("found-header.json").is_file(), "{key}");
    }
    let is_mkvmerge = |spawn: &Spawn| spawn.program.file_stem().is_some_and(|stem| stem == "mkvmerge");
    let runs: Vec<Spawn> = h.spawns().into_iter().filter(is_mkvmerge).collect();
    assert!(runs.is_empty(), "{runs:?}");
}

/// FM-R3: the job's own file, without the copies, is one that an older engine made with `mkvmerge`, which calls its
/// sound "AC-3 Dolby Surround EX", as it called the rip's. `ffprobe` says AC-3 of both now, so the file has nothing
/// that the new one would not have, and it stays.
#[test]
fn an_older_engine_s_file_without_copies_is_not_made_again() {
    let h = two_names();
    let old_name = |file: &Path| {
        let old = fs::read_to_string(file).unwrap();
        assert!(old.contains(r#""AC-3""#), "{old}");
        put(file, old.replace(r#""AC-3""#, r#""AC-3 Dolby Surround EX""#).as_bytes());
    };
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    let old = EXTRAS.map(|key| title(&h.record(&id), key).in_library.clone());
    old_name(&h.tools().join("partial-ident-01.json"));
    let folder = h.job_dir(&id).join(EXTRAS[0]);
    swap_header_in(&folder);
    old_name(&folder.join("mkvmerge.json"));
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(remuxes(&h), [2, 1, 1, 1], "{}", job_log(&h, &id));
    assert_eq!(EXTRAS.map(|key| title(&h.record(&id), key).in_library.clone()), old);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

/// The file it has is better than none, and nothing was left out.
#[test]
fn an_extra_that_cannot_be_made_again_keeps_its_file() {
    let h = two_names();
    let id = filed_whole(&h);
    let old = title(&h.record(&id), EXTRAS[0]).in_library.clone();
    later_remux(&h, EXTRAS[0], fails);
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

/// FM-R31: the cancel is met after the read of its file, not taken for a file without copies.
#[test]
fn a_cancel_while_the_file_of_an_extra_is_read_leaves_the_file() {
    let h = two_names();
    hold_without_watchdogs(&h);
    let id = filed_whole(&h);
    let old = title(&h.record(&id), EXTRAS[0]).in_library.clone();
    let needles = ["stream_disposition", "Another One.mkv"];
    change_answer(&h, "ffprobe-files.json", &needles, |answer| answer["hang_after_line"] = json!(0));
    review(&h, &id, "refinalise", the_film_again());
    let is_read = |spawn: Spawn| needles.iter().all(|needle| spawn.args.iter().any(|arg| arg.contains(needle)));
    h.wait("its file is read", |h| h.spawns().into_iter().any(is_read));
    let mut c = Client::open(&h);
    c.snapshot();
    assert_eq!(c.ok("cancel", json!({"job": id})), Value::Null);
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[ANOTHER, MAKING, TEASER]));
    assert_eq!(title(&h.record(&id), EXTRAS[0]).in_library, old);
    assert_eq!(notes(&h, &id), EXTRAS.map(|key| format!("{key}: left out: it was stopped")));
    assert_eq!(remuxes(&h), [2, 1, 1, 1]);
}

/// Design part "How it works", 9: the file of another job of this disc, from before the copies were left out.
#[test]
fn an_extra_filed_with_every_track_is_known_on_a_second_disc() {
    let h = twice();
    let commentary = |answer: &mut Value| answer["stdout"] = json!("hashes-02-commentary.txt");
    change_answer(&h, "ffmpeg.json", &["streamhash", "title_t02.mkv"], commentary);
    stands_there(&h, "Extra 01 (5 min).mkv", "whole", "01");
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

// ---- Two extras with the same picture and sound ----

/// Why title 2 is left out when title 1 is there: the note without the title's key.
const LEFT_OUT: &str =
    "left out: same picture and sound as Making the Movie; only its Japanese subtitles are missing there";

/// Checks that the job is filed with the movie, title 1 under the name of title 2, and the trailer.
fn filed_once(h: &Harness, id: &str) {
    assert_eq!(h.state_of(id), "Filed", "{:?}", h.record(id).message);
    assert_eq!(in_library(h), beside(FOLDER, &[MAKING, TEASER]), "{}", job_log(h, id));
    recorded(h, id, FOLDER, [Some(MAKING), None, Some(TEASER)]);
    assert_eq!(notes(h, id), [format!("t02-00902: {LEFT_OUT}")]);
    assert_eq!(h.record(id).notes.len(), 1, "{:?}", h.record(id).notes);
}

/// Fault 2 of the first real disc with extras.
#[test]
fn an_extra_with_the_same_picture_and_sound_is_filed_once() {
    let h = twice();
    let id = run_job(&h, "tok0", DISC);
    filed_once(&h, &id);
    assert_eq!(remuxes(&h), [1, 1, 0, 1]);
    assert_eq!(logged(&h, &id, &format!("t02-00902: {LEFT_OUT}")), 1);
    assert!(filed_words(&h).contains("with 2 extras. The file is "), "{}", filed_words(&h));
}

/// FM-R28: an older engine has ripped the job. `mkvmerge` gave the sound of title 1 another name than `ffprobe` gives
/// that of title 2, whose header a stop has cut off. Both rips are read again before anything is compared.
#[test]
fn the_extras_of_an_old_job_repeat_too() {
    let h = twice();
    let id = stopped_before_the_filing(&h);
    let [first, second] = [EXTRAS[0], EXTRAS[1]].map(|key| h.job_dir(&id).join(key));
    for folder in [&first, &second] {
        swap_header_in(folder);
    }
    let old = fs::read_to_string(first.join("mkvmerge.json")).unwrap();
    assert!(old.contains(r#""AC-3""#), "{old}");
    put(&first.join("mkvmerge.json"), old.replace(r#""AC-3""#, r#""AC-3 Dolby Surround EX""#).as_bytes());
    fs::write(second.join("header.json"), "{ \"streams\": [").unwrap();
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    filed_once(&h, &id);
    assert_eq!((compared(&h), remuxes(&h)), (vec![EXTRAS[0], EXTRAS[1]], [1, 1, 0, 1]));
}

#[test]
fn the_extra_with_the_chosen_subtitles_stays() {
    let h = answered(json!({"extras": "keep", "subtitle_languages": ["eng", "jpn"]}));
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER]));
    recorded(&h, &id, FOLDER, [None, Some(MAKING), Some(TEASER)]);
    let french = "same picture and sound as Making the Movie; only its French subtitles are missing there";
    assert_eq!(notes(&h, &id), [format!("t01-00901: left out: {french}")]);
    assert_eq!(remuxes(&h), [1, 0, 1, 1]);

    // Each has some that the other one lacks.
    let h = answered(json!({"extras": "keep", "subtitle_languages": ["eng", "fra", "jpn"]}));
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    recorded(&h, &id, FOLDER, [Some(UNNAMED), Some(MAKING), Some(TEASER)]);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

/// Review Focus 1: the counts in the headers are the same, but the sound is not.
#[test]
fn the_same_scenes_with_a_commentary_are_filed_too() {
    let h = twice();
    let commentary = |answer: &mut Value| answer["stdout"] = json!("hashes-02-commentary.txt");
    change_answer(&h, "ffmpeg.json", &["streamhash", "title_t02.mkv"], commentary);
    let id = run_job(&h, "tok0", DISC);
    film_is_filed(&h, &id);
    assert_eq!(in_library(&h), beside(FOLDER, &[UNNAMED, MAKING, TEASER]));
    recorded(&h, &id, FOLDER, [Some(UNNAMED), Some(MAKING), Some(TEASER)]);
    assert_eq!(notes(&h, &id), Vec::<String>::new());
}

/// Review Focus 3: the repeat is not lost with the extra that it repeats.
#[test]
fn a_repeat_is_filed_when_the_other_one_cannot_be() {
    let h = twice();
    change_answer(&h, "ffmpeg-files.json", &remux_of(EXTRAS[0]), fails);
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, TEASER]));
    recorded(&h, &id, FOLDER, [None, Some(MAKING), Some(TEASER)]);
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t01-00901: left out: ") && !note.contains("same picture"), "{note}");
}

/// Review Focus 5.
#[test]
fn a_stop_after_the_first_one_files_no_repeat() {
    let h = twice();
    hold_without_watchdogs(&h);
    hang_the_first_remux(&h, EXTRAS[2]);
    h.insert("tok0", DISC);
    let id = job_of(&h, DISC);
    h.wait("the trailer's partial file", |h| partial_of(h, &id, EXTRAS[2]).is_file());
    h.restart();
    wait_filed(&h, &id);
    h.settle();
    filed_once(&h, &id);
    assert_eq!(remuxes(&h), [1, 1, 0, 2]);
}

/// Review Focus 4: a job of the version before this one, which had filed both of them, is filed again.
#[test]
fn filing_again_takes_the_repeat_out_of_the_library() {
    let h = twice();
    let id = filed_whole(&h);
    recorded(&h, &id, FOLDER, [Some(UNNAMED), Some(MAKING), Some(TEASER)]);
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    filed_once(&h, &id);
    assert!(!h.library().join(FOLDER).join("Other").exists());
    let bytes = |file: PathBuf| fs::read(file).unwrap();
    let made = h.tools().join("proxy-placeholder.mka");
    assert_eq!(bytes(h.library().join(FOLDER).join(MAKING)), bytes(made), "title 1's remux");
    assert_eq!(remuxes(&h), [2, 2, 1, 1]);

    // And once more: nothing changes. The file there is title 1's now.
    stands_there(&h, "Making the Movie.mkv", "partial", "01");
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    filed_once(&h, &id);
    assert_eq!(remuxes(&h), [3, 2, 1, 1]);
}

#[test]
fn a_repeat_s_file_that_the_user_has_changed_stays() {
    let h = twice();
    let id = filed_whole(&h);
    let theirs = h.library().join(FOLDER).join(MAKING);
    fs::write(&theirs, THEIRS).unwrap();
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, SECOND_MAKING, TEASER]));
    assert_eq!(fs::read(&theirs).unwrap(), THEIRS);
    recorded(&h, &id, FOLDER, [Some(SECOND_MAKING), None, Some(TEASER)]);
    let record = h.record(&id);
    let kept: Vec<&str> =
        record.notes.iter().filter(|noted| noted.note == Note::OldFileKept).map(|noted| &*noted.detail).collect();
    let [kept] = kept[..] else { panic!("{kept:?}") };
    // As the engine writes it, with one kind of separator: `MAKING` has a `/`, on Windows too.
    let shown = theirs.components().collect::<std::path::PathBuf>().display().to_string();
    assert!(kept.starts_with("t02-00902: ") && kept.contains(&shown), "{kept}");

    // And once more: the job's own file is not given up for theirs, which no title of the record has now.
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 2), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, SECOND_MAKING, TEASER]), "{}", job_log(&h, &id));
    assert_eq!(fs::read(&theirs).unwrap(), THEIRS);
    recorded(&h, &id, FOLDER, [Some(SECOND_MAKING), None, Some(TEASER)]);
}

/// The user has a file of title 2's name, with title 2's subtitles. Title 1, which would take that name, has French
/// ones that the user chose and the file lacks.
#[test]
fn a_file_without_the_chosen_subtitles_does_not_stand_for_an_extra() {
    let h = answered(json!({"extras": "keep", "subtitle_languages": ["eng", "fra"]}));
    let theirs = h.library().join(FOLDER).join(MAKING);
    let put_there = theirs.clone();
    h.on_spawn(&["streamhash", "title_t01.mkv"], move || {
        fs::create_dir_all(put_there.parent().unwrap()).unwrap();
        fs::write(&put_there, THEIRS).unwrap();
    });
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    assert_eq!(in_library(&h), beside(FOLDER, &[MAKING, SECOND_MAKING, TEASER]), "{}", job_log(&h, &id));
    assert_eq!(fs::read(&theirs).unwrap(), THEIRS);
    recorded(&h, &id, FOLDER, [Some(SECOND_MAKING), None, Some(TEASER)]);
    let why = LEFT_OUT.replace("Making the Movie", "Making the Movie (2)");
    assert_eq!(notes(&h, &id), [format!("t02-00902: {why}")]);
}

/// Title 1 was to take the name and the place of title 2's file, but its new file cannot be made.
#[test]
fn both_files_stay_when_the_one_cannot_take_the_other_s_place() {
    let h = twice();
    let id = filed_whole(&h);
    later_remux(&h, EXTRAS[0], fails);
    review(&h, &id, "refinalise", the_film_again());
    assert_eq!(refiling_end(&h, &id, 1), "Filed", "{:?}", h.record(&id).message);
    h.settle();
    assert_eq!(in_library(&h), beside(FOLDER, &[UNNAMED, MAKING, TEASER]), "{}", job_log(&h, &id));
    recorded(&h, &id, FOLDER, [Some(UNNAMED), Some(MAKING), Some(TEASER)]);
    let [note] = &notes(&h, &id)[..] else { panic!("{:?}", notes(&h, &id)) };
    assert!(note.starts_with("t01-00901: left out: ") && !note.contains("same picture"), "{note}");
}

#[test]
fn a_second_disc_files_neither_of_the_two() {
    let h = twice();
    let first = run_job(&h, "tok0", DISC);
    filed_once(&h, &first);
    let mut c = Client::open(&h);
    c.snapshot();
    c.ok("rip_again", json!({"job": first}));
    h.remove("tok0");
    h.insert("tok0", DISC);
    let second = first.replace("-1", "-2");
    h.wait("the second job is held", |h| h.job_ids().contains(&second) && logged_state(h, &second) == "NeedsReview");
    let doc: ReviewDoc = serde_json::from_value(c.ok("review", json!({"job": second}))).unwrap();
    let answers = answers_of(&doc, &[(collision_item(&doc).id, "keep_both".to_string())]).unwrap();
    let overrides = serde_json::to_value(&answers.overrides).unwrap();
    c.ok("review_action", json!({"job": second, "action": "approve", "overrides": overrides}));
    wait_filed(&h, &second);
    h.settle();
    let copy = format!("{FOLDER} - 1080p 2.mkv");
    assert_eq!(in_library(&h), beside(FOLDER, &[&copy, MAKING, TEASER]));
    recorded(&h, &second, FOLDER, [None, None, None]);
    let at = |extra: &str| h.library().join(FOLDER).join(extra);
    let [one, two, three] = &notes(&h, &second)[..] else { panic!("{:?}", notes(&h, &second)) };
    for (note, key, extra) in [(one, EXTRAS[0], MAKING), (three, EXTRAS[2], TEASER)] {
        let shown = note.strip_prefix(&format!("{key}: left out: ")).and_then(|rest| rest.strip_suffix(THERE));
        assert_eq!(shown.map(Path::new), Some(at(extra).as_path()), "{note}");
    }
    assert_eq!(*two, format!("t02-00902: {LEFT_OUT}"));
    assert_eq!(remuxes(&h), [2, 1, 0, 1]);
}

/// A show's extra without a name that is its Gag Reel once more.
#[test]
fn extras_of_a_show_repeat_too() {
    let h = a_show_with_extras();
    let scan = h.tools().join("scan.txt");
    let longer = |text: String| {
        let text = text.replace("TINFO:6,9,0,\"0:04:00\"", "TINFO:6,9,0,\"0:06:00\"");
        text.replace("TINFO:6,8,0,\"1\"", "TINFO:6,8,0,\"2\"")
    };
    put(&scan, longer(fs::read_to_string(&scan).unwrap()).as_bytes());
    for file in ["title_t06.mkv", "t05-00812.mkv.partial"] {
        let of_title_5 = |answer: &mut Value| {
            answer["stdout"] = json!(answer["stdout"].as_str().unwrap().replace("t06", "t05"));
        };
        header_answer(&h, file, of_title_5);
    }
    let ffmpeg = h.tools().join("ffmpeg.json");
    let mut scenario: Value = serde_json::from_slice(&fs::read(&ffmpeg).unwrap()).unwrap();
    for file in ["title_t05.mkv", "title_t06.mkv"] {
        let answer = json!({"args_contain": ["streamhash", file], "stdout": "hashes.txt"});
        scenario["responses"].as_array_mut().unwrap().push(answer);
    }
    put(&ffmpeg, &serde_json::to_vec(&scenario).unwrap());
    let hashes = format!("0,v,MD5={}\n1,a,MD5={}\n", "a".repeat(32), "b".repeat(32));
    fs::write(h.tools().join("hashes.txt"), hashes).unwrap();
    let id = run_job(&h, "tok0", DISC);
    assert_eq!(h.state_of(&id), "Filed", "{:?}", h.record(&id).message);
    let files = [FIRST, SECOND_AND_THIRD, FOURTH, SHOWS_MAKING, GAG_REEL];
    assert_eq!(files_under(&h.shows()), of_the_show(&files), "{}", job_log(&h, &id));
    let why = "same picture, sound and subtitles as Season 01 - Gag Reel";
    assert_eq!(notes(&h, &id), [format!("t05-00812: left out: {why}")]);
}
