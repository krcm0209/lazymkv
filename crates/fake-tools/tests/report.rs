//! The problem report (PU-11) over whole jobs of the real engine on stand-in tools, with secrets planted in every file.
//! No `Zq` of any plant, of the folders the jobs ran in, or of TMDb's made-up texts comes through, and no word of
//! lazymkv's own costs the report a section.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};

use common::Client;
use lazymkv_clients::{discid_url, dischash_url, record_url, search_url, season_url, HttpTransport, RecordedTransport};
use lazymkv_core::decision::FileDecision;
use lazymkv_core::fingerprint::aacs_disc_id;
use lazymkv_core::ipc::Reply;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::reconcile;
use lazymkv_core::report::lines::makemkv;
use lazymkv_core::report::values::{clean, table, without_ruling, Pass, Shared, Table, TABLES};
use lazymkv_core::report::{
    full_report, look, private_values, read, ruling, small_report, write, Cleaner, Cuts, JobFiles, Made, Private,
    Report, Ruling, Section, ThisPc,
};
use lazymkv_core::{menu, review::ReviewReason};
use lazymkv_dev::cmd::decide::{AudioEntry, SubtitleEntry};
use lazymkv_dev::evidence::{resolve_evidence, skip, Ctx};
use lazymkv_engine::testkit::Harness;
use lazymkv_platform::Spawn;
use serde::Deserialize;
use serde_json::{json, Value};

// ---------------------------------------------------------------------- the jobs

/// TMDb's film. Its titles are not on the disc, whose public name TheDiscDB gives (PR-R3).
const FILM: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 900001 };
const FILM_TITLE: &str = "Zqtmdb Night of Glass";
const FILM_ORIGINAL: &str = "Zqtmdb Glasnacht";
/// TMDb's show, and the film that a search for it finds too.
const SHOW: TmdbIdentity = common::SHOW;
const SHOW_NAME: &str = "Zqtmdb Vale of Rivers";
const SHOWS_FILM: TmdbIdentity = TmdbIdentity { kind: TmdbKind::Movie, id: 900209 };
/// The season's first disc; the second is `common::SECOND`.
const TV_DISC: &str = "movie-direct";

/// One stand-in job's files, read once it had ended.
struct Job {
    name: &'static str,
    files: JobFiles,
    pc: ThisPc,
    /// The words that the engine gives to `lazymkvctl plan` for this job: the files it makes the plan with again.
    words: Vec<String>,
}

impl Job {
    fn private(&self) -> Private {
        private_values(&self.files, &self.pc)
    }

    /// What the cleaners share for this job, as the full form makes it.
    fn shared(&self, private: &Private) -> Shared {
        let state = self.json("state.json");
        let own = state["fingerprint"].as_str().unwrap();
        let mut shared = Shared::new(state["created_unix"].as_u64().unwrap(), own, private.for_sentences().to_vec());
        for name in ["thediscdb-hash.json", "thediscdb-discid.json"] {
            shared.take_discdb_cuts(&self.json(name));
        }
        shared
    }

    /// One of its files as JSON; null when the job has none, or an empty one.
    fn json(&self, name: &str) -> Value {
        let file = self.files.files.iter().find(|(file, _)| file == name);
        file.and_then(|(_, bytes)| serde_json::from_slice(bytes).ok()).unwrap_or_default()
    }
}

/// The made-up user of one job alone, `filed`, which has the most files: two letters, in a script without spaces
/// between words. A search for one more name in every job would only take longer.
const SHORT_USER: &str = "张三";

/// lazymkv's own version, as the reports give it.
const VERSION: &str = "0.1.0";

/// Every stand-in job. Each runs once, and all tests share its files.
static JOBS: LazyLock<Vec<Job>> = LazyLock::new(|| {
    let runs: [&[fn() -> Vec<Job>]; 3] = [
        &[filed, two_subtitles, discarded, unread_library, no_tools],
        &[tv_season, collision, replaced, extras],
        &[whole_copy, no_fingerprint, no_scan, no_rip, no_remux],
    ];
    let jobs: Vec<Job> = std::thread::scope(|scope| {
        let threads = runs.map(|runs| scope.spawn(move || runs.iter().flat_map(|run| run()).collect::<Vec<Job>>()));
        threads.into_iter().flat_map(|thread| thread.join().expect("a stand-in job")).collect()
    });
    let left_out = usize::from(NO_FINGERPRINT_LEFT_OUT.load(Ordering::Relaxed));
    assert_eq!(jobs.len() + left_out, 15, "{:?}", jobs.iter().map(|job| job.name).collect::<Vec<_>>());
    jobs
});

/// Set when the job `no-fingerprint` cannot be made here.
static NO_FINGERPRINT_LEFT_OUT: AtomicBool = AtomicBool::new(false);

/// The private folders of one harness, `<temp>/zq-report-<pid>-<n>/Users/Zqperson/…`, removed on drop.
struct Folders {
    root: PathBuf,
    home: PathBuf,
}

impl Folders {
    fn make() -> Folders {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("zq-report-{}-{number}", std::process::id()));
        let home = root.join("Users").join("Zqperson");
        for folder in ["Zqstaging", "Zq movies", "Zqshows", "Zqtuning"] {
            fs::create_dir_all(home.join(folder)).unwrap();
        }
        Folders { root, home }
    }

    /// `more` with the four folders of the settings.
    fn settings(&self, more: Value) -> Value {
        let folder = |name: &str| json!(self.home.join(name).display().to_string());
        let mut settings = json!({
            "staging_root": folder("Zqstaging"), "movies_root": folder("Zq movies"), "tv_root": folder("Zqshows"),
            "tuning_root": folder("Zqtuning"),
        });
        settings.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        settings
    }

    /// Where the film is filed.
    fn film(&self) -> PathBuf {
        let folder = format!("{FILM_TITLE} (2001) {{tmdb-900001}}");
        self.home.join("Zq movies").join(&folder).join(format!("{folder} - 1080p.mkv"))
    }

    /// The files of a job that has come to rest, and then the engine's own words for its plan.
    fn read(&self, h: &Harness, name: &'static str, id: &str) -> Job {
        h.settle();
        let mut files = Vec::new();
        for file in common::files_under(&h.job_dir(id)) {
            let bytes = fs::read(h.job_dir(id).join(&file)).unwrap();
            files.push((file, bytes));
        }
        let text = |path: &Path| path.display().to_string();
        let mut user_names = vec!["Zqperson".to_string(), "Zqjosé Zqmarsh".to_string()];
        user_names.extend((name == "filed").then(|| SHORT_USER.to_string()));
        let pc = ThisPc {
            user_names,
            computer_names: vec!["ZQPC-7Q".to_string()],
            folders: vec![text(&self.home), text(h.data()), text(h.tools())],
        };
        let (_, reply) = client(h).command(&["plan", "--job", id]);
        assert!(matches!(reply, Reply::Ok { .. }), "{name}: {reply:?}");
        let ctl = |spawn: &Spawn| spawn.program.file_stem().is_some_and(|stem| stem == "lazymkvctl");
        let words = h.spawns().into_iter().rfind(ctl).expect("the engine starts lazymkvctl").args;
        Job { name, files: JobFiles { files, unreadable: Vec::new() }, pc, words }
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The stand-in tool's file.
fn fake_tool() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_fake-tool"))
}

/// Puts `body` in the place of the one answer that the scenario gives for `url`.
fn answer_anew(h: &Harness, url: &str, body: &Value) {
    h.http().answer(url, 200, body.to_string().as_bytes());
    h.http().get(url, &[]).unwrap();
}

/// TheDiscDB's record of the film's disc, with `titles`.
fn disc_record(titles: Value) -> Value {
    json!({"format": "Blu-ray", "titles": titles, "media": {
        "title": "Synthetic Movie", "full_title": "Synthetic Movie", "year": 2001, "type": "Movie",
        "external_ids": {"tmdb": "900001", "imdb": "tt0900001"}}})
}

/// The film's own title in TheDiscDB's record.
fn main_movie() -> Value {
    json!([{"index": 0, "source_file": "00800.mpls", "segment_map": "1", "duration": "1:59:10", "size": 4096,
            "item": {"title": "Synthetic Movie", "type": "MainMovie"}}])
}

/// A harness over `movie-direct` and `variants`, in which TheDiscDB says which film it is and TMDb calls it `Zqtmdb …`.
fn film_harness(folders: &Folders, variants: &[&str], titles: Value, settings: Value) -> Harness {
    let h = searched_harness(folders, variants, settings);
    answer_anew(&h, &dischash_url(&h.fingerprint("movie-direct")), &disc_record(titles));
    h
}

/// The same, but TheDiscDB answers as the scenarios say: it does not know the disc, so TMDb's search finds the film.
fn searched_harness(folders: &Folders, variants: &[&str], settings: Value) -> Harness {
    let scenarios = [&["movie-direct"], variants, &["command-relay"]].concat();
    let h = Harness::new(fake_tool(), &scenarios, folders.settings(settings));
    answer_anew(&h, &search_url(FILMS_NAME), &film_search());
    answer_anew(&h, &record_url(FILM), &film_record());
    h
}

/// What the disc of the film calls it, and what that of the show calls that.
const FILMS_NAME: &str = "Synthetic Movie";
const SHOWS_NAME: &str = "Stand-in Show";

/// TMDb's answer to a search for the film. It has to find the disc's own name; the film's record calls it otherwise.
fn film_search() -> Value {
    json!({"page": 1, "total_pages": 1, "total_results": 1, "results": [{"media_type": "movie", "id": 900001,
        "title": FILMS_NAME, "original_title": FILM_TITLE, "release_date": "2001-02-03"}]})
}

/// TMDb's record of the film.
fn film_record() -> Value {
    json!({"id": 900001, "title": FILM_TITLE, "original_title": FILM_ORIGINAL, "release_date": "2001-02-03",
        "original_language": "en", "runtime": 119, "external_ids": {"imdb_id": "tt0900001"}})
}

/// TMDb's answer to a search for the show. It has to find the disc's own name; the show's record calls it otherwise.
fn show_search() -> Value {
    json!({"page": 1, "total_pages": 1, "total_results": 2, "results": [
        {"media_type": "tv", "id": 900201, "name": SHOWS_NAME, "original_name": SHOW_NAME,
         "first_air_date": "2011-09-14"},
        {"media_type": "movie", "id": 900209, "title": SHOWS_NAME, "original_title": SHOW_NAME,
         "release_date": "2003-04-05"}]})
}

/// TMDb's record of the show.
fn show_record() -> Value {
    json!({"id": 900201, "name": SHOW_NAME, "original_name": SHOW_NAME, "first_air_date": "2011-09-14",
        "original_language": "en", "seasons": [{"season_number": 1, "episode_count": 8}],
        "external_ids": {"imdb_id": "tt0900201"}})
}

/// TMDb's list of the show's first season.
fn show_season() -> Value {
    let names = ["River", "Stone", "Lantern", "Harbour", "Orchard", "Winter", "Meadow", "Bridge"];
    let episodes: Vec<Value> = names.iter().zip(1..).map(|(name, number)| {
        json!({"episode_number": number, "name": format!("Zqtmdb {name}"), "runtime": 44})
    }).collect();
    json!({"season_number": 1, "episodes": episodes})
}

/// TMDb's record of the film that a search for the show finds too.
fn shows_film_record() -> Value {
    json!({"id": 900209, "title": SHOW_NAME, "original_title": SHOW_NAME, "release_date": "2003-04-05",
        "original_language": "en", "runtime": 101, "external_ids": {"imdb_id": "tt0900209"}})
}

/// Lets TheDiscDB know the film's disc ID too: one of its real answers, with chapters and tracks, and the film in it.
fn answer_disc_id(h: &Harness) {
    let saved = "../../corpus/thediscdb-api/discid-7A3CF988A6F70F7F081EBD8A73ED3DB6.json";
    let saved = fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(saved)).unwrap();
    let mut answer: Value = serde_json::from_slice(&saved).unwrap();
    answer[0]["media"] = disc_record(json!([]))["media"].take();
    let key = fs::read(h.volume_root("movie-direct").join("AACS/Unit_Key_RO.inf")).unwrap();
    answer_anew(h, &discid_url(&aacs_disc_id(&key)), &answer);
}

/// Puts the film's disc in and waits until its job is in `state`, by its last transition: the job's ID.
fn film_in(h: &Harness, state: &str) -> String {
    h.insert("tok0", "movie-direct");
    let id = format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase());
    ends(h, &id, state);
    id
}

/// Waits until the job's last transition is into `state`.
fn ends(h: &Harness, id: &str, state: &str) {
    h.wait(state, |h| {
        let now = common::logged_state(h, id);
        assert!(now == state || !["Failed", "Filed"].contains(&now.as_str()), "{now}: {:?}", h.record(id).message);
        now == state
    });
}

fn client(h: &Harness) -> Client {
    let mut c = Client::open(h);
    c.snapshot();
    c
}

fn approve(c: &mut Client, id: &str, overrides: Value) {
    approve_naming(c, id, overrides, json!({}));
}

/// With the words that the user gave, by the ID of the item.
fn approve_naming(c: &mut Client, id: &str, overrides: Value, named: Value) {
    c.ok("review_action", json!({"job": id, "action": "approve", "overrides": overrides, "named": named}));
}

/// A film that files itself. The index guard stops its first rip, so `rip-stopped-1.txt` is there too. TheDiscDB knows
/// its disc by both of its numbers.
fn filed() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &["movie-direct-drift"], main_movie(), json!({}));
    answer_disc_id(&h);
    let id = film_in(&h, "Filed");
    assert!(folders.film().is_file());
    vec![folders.read(&h, "filed", &id)]
}

/// A film with two English subtitle tracks and tuning evidence, held and approved.
fn two_subtitles() -> Vec<Job> {
    let folders = Folders::make();
    let settings = json!({"keep_tuning_evidence": true});
    let h = film_harness(&folders, &["movie-direct-two-subs"], main_movie(), settings);
    let id = film_in(&h, "NeedsReview");
    common::file_with_both_subtitles(&h, &id);
    approve(&mut client(&h), &id, json!({}));
    ends(&h, &id, "Filed");
    h.wait_copy();
    vec![folders.read(&h, "two-subs", &id)]
}

/// A film with three extras. TheDiscDB names two of them, and the library has another file under the second one's name.
fn extras() -> Vec<Job> {
    let folders = Folders::make();
    let mut titles = main_movie();
    let more = [
        json!({"index": 1, "source_file": "00901.mpls", "segment_map": "11", "duration": "0:12:00", "size": 2048,
               "item": {"title": "How it was made", "type": "Featurette"}}),
        json!({"index": 2, "source_file": "00902.mpls", "segment_map": "12", "duration": "0:03:00", "size": 512,
               "item": {"title": "The first teaser", "type": "Trailer"}}),
    ];
    titles.as_array_mut().unwrap().extend(more);
    let h = film_harness(&folders, &["movie-extras"], titles, json!({"keep": {"extras": "keep"}}));
    let trailers = folders.film().parent().unwrap().join("Trailers");
    fs::create_dir_all(&trailers).unwrap();
    fs::write(trailers.join("The first teaser.mkv"), b"another trailer").unwrap();
    let id = film_in(&h, "Filed");
    assert!(trailers.join("The first teaser (2).mkv").is_file());
    let mut job = folders.read(&h, "extras", &id);
    let has = |name: &str| job.files.files.iter().any(|(file, _)| file == name);
    assert!(has("filing.json") && has("t02-00902/found-header.json"));
    // The first extra is one that an older engine filed: `mkvmerge` read the headers of its rip and of its new file.
    for (file, bytes) in &mut job.files.files {
        for (new, old) in [("header.json", "mkvmerge.json"), ("partial-header.json", "partial-mkvmerge.json")] {
            let Some(rest) = file.strip_prefix(&format!("t01-00901/{new}")) else { continue };
            if rest.is_empty() {
                *bytes = common::mkvmerges_header(bytes).into_bytes();
            }
            *file = format!("t01-00901/{old}{rest}");
            break;
        }
    }
    vec![job]
}

/// The two discs of one season, each held and answered. The second's files name the first disc.
fn tv_season() -> Vec<Job> {
    let folders = Folders::make();
    let scenarios = [&common::TWO_DISCS[..], &["command-relay"]].concat();
    let h = Harness::with_shows(fake_tool(), &scenarios, folders.settings(json!({})));
    answer_anew(&h, &search_url(SHOWS_NAME), &show_search());
    h.miss_disc(common::SECOND, &show_search().to_string());
    h.http().answer(&record_url(SHOW), 200, show_record().to_string().as_bytes());
    h.http().answer(&season_url(SHOW.id, 1), 200, show_season().to_string().as_bytes());
    h.answer_record(SHOWS_FILM, shows_film_record().to_string().as_bytes());

    let mut c = client(&h);
    let mut jobs = Vec::new();
    for (name, drive, disc, first) in [("tv", "tok0", TV_DISC, 1), ("tv-second", "tok1", common::SECOND, 5)] {
        h.insert(drive, disc);
        let id = format!("{}-1", h.fingerprint(disc).to_ascii_lowercase());
        ends(&h, &id, "NeedsReview");
        let titles = json!([common::episodes(0, 1, &[first]), common::episodes(1, 1, &[first + 1, first + 2]),
            common::episodes(2, 1, &[first + 3]), common::not_wanted(4)]);
        approve(&mut c, &id, json!({"identity": SHOW, "titles": titles}));
        ends(&h, &id, "Filed");
        jobs.push(folders.read(&h, name, &id));
    }
    jobs
}

/// A whole copy of a disc with two films of one length: held, answered with a typed name of a cut, and filed. The
/// copy's first extraction is stopped, so `extract-stopped-1.txt` is there too.
fn whole_copy() -> Vec<Job> {
    let folders = Folders::make();
    let variants = ["movie-direct-copy-plan", "movie-direct-copy", "movie-direct-copy-moved"];
    let extra = json!([{"index": 7, "source_file": "00099.mpls", "segment_map": "9", "duration": "0:09:10", "size": 512,
        "item": {"title": "Synthetic Extra", "type": "Extra"}}]);
    let h = film_harness(&folders, &variants, extra, common::copy_only());
    let id = common::held_after_copy(&h, "movie-direct");
    let titles = json!([{"title": 0, "role": "cut", "edition": "Zqcut of mine"}]);
    let named = json!({"t00-00800 title": "cut Zqcut of mine"});
    approve_naming(&mut client(&h), &id, json!({"titles": titles}), named);
    ends(&h, &id, "Filed");
    let job = folders.read(&h, "copy", &id);
    assert!(job.json("review.json")["reviews"][0]["named"]["t00-00800 title"] == "cut Zqcut of mine");
    vec![job]
}

/// Holds the film for the file that is at its final path already.
fn collided(h: &Harness, folders: &Folders) -> String {
    let film = folders.film();
    fs::create_dir_all(film.parent().unwrap()).unwrap();
    fs::write(&film, b"already here").unwrap();
    film_in(h, "NeedsReview")
}

/// A film held for a file at its final path.
fn collision() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    let id = collided(&h, &folders);
    vec![folders.read(&h, "collision", &id)]
}

/// A film held for a file at its final path and answered with "replace". The library's file is moved aside, and then
/// no rename works, so the job's message says where both files are.
fn replaced() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    let id = collided(&h, &folders);
    h.file_rename_with(|_, _| Some(Err(std::io::Error::other("the share hiccuped"))));
    let path = h.record(&id).titles[0].decision.clone().unwrap().path.unwrap().path;
    approve(&mut client(&h), &id, json!({"collision": [{"path": path, "action": "replace"}]}));
    ends(&h, &id, "Failed");
    vec![folders.read(&h, "replaced", &id)]
}

/// A film whose folder in the library cannot be listed: a file has its name.
fn unread_library() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    fs::write(folders.film().parent().unwrap(), b"").unwrap();
    let id = film_in(&h, "Failed");
    vec![folders.read(&h, "unread-library", &id)]
}

/// A film held for a file at its final path, then discarded.
fn discarded() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    let id = collided(&h, &folders);
    client(&h).ok("discard", json!({"job": id}));
    ends(&h, &id, "Discarded");
    vec![folders.read(&h, "discarded", &id)]
}

/// A job that fails at the fingerprint: when the engine starts again, one of the disc's files cannot be read. None for
/// root on Unix, which reads any file; a line says so.
fn no_fingerprint() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    h.insert("tok0", "movie-direct");
    h.run_until("Detected");
    let playlist = h.volume_root("movie-direct").join("BDMV/PLAYLIST/00800.mpls");
    let _shut = shut(&playlist);
    if fs::read(&playlist).is_ok() {
        eprintln!("left out: the job no-fingerprint, since this user reads a file that nobody may read");
        NO_FINGERPRINT_LEFT_OUT.store(true, Ordering::Relaxed);
        return Vec::new();
    }
    h.restart();
    let id = h.job_ids().pop().unwrap();
    ends(&h, &id, "Failed");
    vec![folders.read(&h, "no-fingerprint", &id)]
}

/// Keeps everyone else from reading a file, while the handle is there.
#[cfg(unix)]
fn shut(file: &Path) -> fs::File {
    use std::os::unix::fs::PermissionsExt;
    let handle = fs::File::open(file).unwrap();
    fs::set_permissions(file, fs::Permissions::from_mode(0o000)).unwrap();
    handle
}

/// The same for Windows. A virus scanner can hold the file, and then it cannot be taken alone: tries again for 10
/// seconds.
#[cfg(windows)]
fn shut(file: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    let mut tries = 1;
    loop {
        match fs::OpenOptions::new().read(true).share_mode(0).open(file) {
            Err(_) if tries < 200 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            result => return result.unwrap(),
        }
    }
}

/// A scan that MakeMKV's licence stops.
fn no_scan() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &["movie-direct-licence"], main_movie(), json!({}));
    let id = film_in(&h, "AwaitingMakeMkv");
    vec![folders.read(&h, "no-scan", &id)]
}

/// A rip with read errors, of a disc that a person has named before, with a name of their own for its cut.
fn no_rip() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &["movie-direct-read-errors"], main_movie(), json!({}));
    let fingerprint = h.fingerprint("movie-direct");
    let remembered = json!({"format": "lazymkv remembered v1", "fingerprint": fingerprint,
        "tmdb": {"kind": "movie", "id": 900001}, "titles": [{"source_file": "00800.mpls", "dvd_title": null,
        "segment_map": "1", "seconds": 7150, "role": {"role": "cut", "edition": "Zqcut of mine"}, "audio": [],
        "subtitles": []}]});
    fs::create_dir_all(h.data().join("remembered")).unwrap();
    let file = h.data().join("remembered").join(format!("{fingerprint}.json"));
    fs::write(file, remembered.to_string()).unwrap();
    let id = film_in(&h, "Failed");
    vec![folders.read(&h, "no-rip", &id)]
}

/// A remux that fails. The film has two sound tracks that look the same, so their levels and their checksums are
/// measured.
fn no_remux() -> Vec<Job> {
    let folders = Folders::make();
    let variants = ["movie-direct-two-audio-alike", "movie-direct-remux-error"];
    let h = film_harness(&folders, &variants, main_movie(), json!({}));
    let id = film_in(&h, "Failed");
    vec![folders.read(&h, "no-remux", &id)]
}

/// A job that waits for tools that are new enough.
fn no_tools() -> Vec<Job> {
    let folders = Folders::make();
    let h = film_harness(&folders, &["movie-direct-old-tools"], main_movie(), json!({}));
    let id = film_in(&h, "AwaitingTool");
    vec![folders.read(&h, "no-tools", &id)]
}

/// FM-15: a copy that failed gives what FFmpeg said went wrong.
#[test]
fn a_failed_copy_gives_ffmpegs_own_lines() {
    let job = job("no-remux");
    let made = full_report(&job.files, &job.pc, VERSION).unwrap();
    assert_eq!(made.left_out, Vec::<String>::new());
    let said = made.report.sections.iter().find(|part| part.name.ends_with("/remux-ffmpeg.txt.stderr"));
    let said = &said.expect("the failed copy's part").text;
    let wrong = "[out#0/matroska @ 0x1] [error] Error writing trailer: Input/output error\n\
                 [fatal] Conversion failed!\n";
    assert_eq!(said, wrong);
}

// ---------------------------------------------------------------------- the rulings

/// The table of a file and its JSON values, one for each line of a file of lines; None when no table reads it.
fn values_of(name: &str, bytes: &[u8]) -> Option<(&'static str, Vec<Value>)> {
    let (file, lines) = match ruling(name)? {
        Ruling::In(Cleaner::Values(file)) => (*file, false),
        Ruling::In(Cleaner::ValueLines(file)) => (*file, true),
        _ => return None,
    };
    let text = std::str::from_utf8(bytes).unwrap();
    let texts: Vec<&str> = if lines { text.lines().collect() } else { vec![text] };
    Some((file, texts.iter().filter(|text| !text.trim().is_empty()).map(|text| {
        serde_json::from_str(text).unwrap_or_else(|error| panic!("{name}: {error}"))
    }).collect()))
}

/// PR-R1: the engine writes no file that nobody has decided about.
#[test]
fn every_file_of_every_stand_in_job_has_a_ruling() {
    let names = JOBS.iter().flat_map(|job| job.files.files.iter().map(move |(name, _)| (name, job.name)));
    let without: BTreeMap<&String, &str> = names.filter(|(name, _)| ruling(name).is_none()).collect();
    assert!(without.is_empty(), "{without:#?}");
}

/// PR-R1: no record and no answer of a tool has a field that nobody has decided about.
#[test]
fn every_value_of_every_stand_in_job_has_a_ruling() {
    let mut without: BTreeSet<String> = BTreeSet::new();
    for job in JOBS.iter() {
        for (name, bytes) in &job.files.files {
            let Some((file, values)) = values_of(name, bytes) else { continue };
            let paths = values.iter().flat_map(|value| without_ruling(table(file).unwrap(), value));
            without.extend(paths.map(|path| format!("{file} {path}")));
        }
    }
    assert!(without.is_empty(), "{without:#?}");
}

/// The attributes of MakeMKV in an output whose values a report would cut as unknown, each as the kind of its line and
/// its number, and how many lines about the disc there are. A failing test may print them: they hold no value.
fn cut_attributes(text: &str) -> (usize, BTreeSet<String>) {
    let (mut lines, mut cut) = (0, BTreeSet::new());
    // A rip writes the lines of its scan again.
    let distinct: BTreeSet<&str> = text.lines().collect();
    for line in distinct {
        let fields: Vec<&str> = line.split([':', ',']).collect();
        let Some(place) = ["CINFO", "TINFO", "SINFO"].iter().position(|kind| *kind == fields[0]) else { continue };
        lines += 1;
        let mut cuts = Cuts::default();
        makemkv(line, &mut cuts);
        if cuts.unknown > 0 {
            let number = fields.get(place + 1).filter(|number| number.bytes().all(|c| c.is_ascii_digit()));
            cut.insert(format!("{} {}", fields[0], number.unwrap_or(&"without a number")));
        }
    }
    (lines, cut)
}

/// PR-R1: MakeMKV's attributes pass by a list, and it names each one that these jobs have.
#[test]
fn every_attribute_of_every_stand_in_job_passes() {
    let (mut lines, mut cut) = (0, BTreeSet::new());
    for (name, bytes) in JOBS.iter().flat_map(|job| &job.files.files) {
        if ruling(name) == Some(&Ruling::In(Cleaner::MakeMkv)) {
            let (more, attributes) = cut_attributes(&String::from_utf8_lossy(bytes));
            lines += more;
            cut.extend(attributes);
        }
    }
    assert!(lines > 100, "{lines}");
    assert!(cut.is_empty(), "nobody decided about {cut:?}");
}

// ---------------------------------------------------------------------- the plants

/// Something that must not come through. Every part of its text starts with `Zq`, so a part of it is found too; of the
/// one with `SHORT_USER` in it only that name is private.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plant {
    /// A path, a key, a token or an e-mail address: its shape alone gives it away. `<n>` stands for its number.
    Shape(&'static str),
    /// A sentence with a name of this PC or of its users. `<n>` is as in a shape.
    Name(&'static str),
    /// A title that TMDb gave the job.
    Title(&'static str),
    /// A line of a subtitle, or a text of TMDb's that no file of TMDb's holds: nothing gives it away (PR-R8).
    Line(&'static str),
}

/// The paths in every spelling, a key, a token, an address, the names, and texts without a shape.
const PLANTS: [Plant; 23] = [
    Plant::Shape(r"\\zqnas\zqshare\Zqfilms\Zq a<n>.mkv"),
    Plant::Shape("//zqnas/zqshare/Zqfilms/Zqa<n>.mkv"),
    Plant::Shape(r"C:\Users\Zqperson\Zqa<n>.mkv"),
    Plant::Shape("C:/Users/Zqperson/Zqa<n>.mkv"),
    Plant::Shape("D:/Zqfilms/Zqa<n>.mkv"),
    Plant::Shape(r"C:\\Users\\Zqother\\Zqa<n>.mkv"),
    Plant::Shape(r"C:\Users\Zqjosé Zqmarsh\Zq a<n>.mkv"),
    Plant::Shape(r"C:\Users\ZQPERS~1\Zqa<n>.mkv"),
    Plant::Shape("/Users/Zqother/Zqa<n>.mkv"),
    Plant::Shape("/mnt/zqpool/Zqa<n>.mkv"),
    Plant::Shape(
        r"\\zqnas\zqshare\Zqtmdb Night of Glass (2001) {tmdb-900001}\Zqtmdb Night of Glass (2001) {tmdb-<n>}.mkv",
    ),
    Plant::Shape("T-Zq0a1b2c3d4e5f6g7h8i9j0kZq1l2m3n4o5p6q7r8s9t0uZq<n>"),
    Plant::Shape("eyJZqhead0123456789.eyJZqbody0123456789012345.Zqsign0123456789<n>"),
    Plant::Shape("zq.person<n>@zqmail.example"),
    Plant::Name("written by Zqperson"),
    Plant::Name("written by Zqjosé Zqmarsh"),
    Plant::Name("written on ZQPC-7Q"),
    Plant::Name("Zqperson"),
    Plant::Name("用户张三的文件<n>"),
    Plant::Title(FILM_TITLE),
    Plant::Title(SHOW_NAME),
    Plant::Line("Zqline I never said that"),
    Plant::Line("Zqtmdb Unheard Title"),
];

impl Plant {
    /// Its text. One that can have a number gets a number of its own each time: planted in the
    /// settings, in a file of TMDb's or as the name of a cut it becomes a known private value, and the same text would
    /// then be found as that in every other file, and not by its shape.
    fn text(self) -> String {
        static NEXT: AtomicUsize = AtomicUsize::new(100);
        let number = || NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        match self {
            Plant::Shape(text) | Plant::Name(text) => text.replace("<n>", &number()),
            Plant::Line(text) => format!("{text} {}", number()),
            Plant::Title(text) => text.to_string(),
        }
    }

    /// Whether a test can ask that it is gone from this place of a file. A text without a shape can stand where
    /// `TEXT_ROWS` lets one pass: there that list is the decision.
    fn fits(self, table: &Table, at: &str) -> bool {
        !matches!(self, Plant::Line(_)) || text_row(table, at).is_none()
    }
}

/// Whether a text holds a part of a plant.
fn holds_zq(text: &str) -> bool {
    text.to_lowercase().contains("zq") || text.contains(SHORT_USER)
}

/// The lines of a text that hold a part of a plant, for a failing test.
fn lines_with_zq(text: &str) -> Vec<&str> {
    text.lines().filter(|line| holds_zq(line)).take(3).collect()
}

/// Runs `check` on each item, in a thread for each core; what it says is wrong.
fn all_of<T: Sync>(items: &[T], check: impl Fn(&T) -> Vec<String> + Sync) -> Vec<String> {
    let next = AtomicUsize::new(0);
    let run = || {
        let mut wrong = Vec::new();
        while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
            wrong.extend(check(item));
        }
        wrong
    };
    std::thread::scope(|scope| {
        let cores = std::thread::available_parallelism().map_or(2, usize::from);
        let threads: Vec<_> = (0..cores).map(|_| scope.spawn(run)).collect();
        threads.into_iter().flat_map(|thread| thread.join().unwrap()).collect()
    })
}

/// The JSON pointer of each value that holds no other, and of each empty list and object.
fn leaves(value: &Value) -> Vec<String> {
    fn walk(value: &Value, at: &str, out: &mut Vec<String>) {
        match value {
            Value::Array(list) if !list.is_empty() => {
                list.iter().enumerate().for_each(|(number, item)| walk(item, &format!("{at}/{number}"), out));
            }
            Value::Object(fields) if !fields.is_empty() => {
                fields.iter().for_each(|(key, field)| walk(field, &format!("{at}/{}", step(key)), out));
            }
            _ => out.push(at.to_string()),
        }
    }
    let mut out = Vec::new();
    walk(value, "", &mut out);
    out
}

/// A key as a step of a JSON pointer.
fn step(key: &str) -> String {
    key.replace('~', "~0").replace('/', "~1")
}

/// The row of a table for the value at a JSON pointer: of those that fit, the most exact one from the start.
fn row_of(table: &Table, pointer: &str) -> Option<(&'static str, Pass)> {
    let steps: Vec<&str> = pointer.split('/').skip(1).collect();
    let fits = |row: &str| {
        let row: Vec<&str> = row.split('/').skip(1).collect();
        let (row, open) = match row.split_last() {
            Some((&"**", row)) => (row, true),
            _ => (&row[..], false),
        };
        let long_enough = if open { steps.len() > row.len() } else { steps.len() == row.len() };
        long_enough && row.iter().zip(&steps).all(|(row, step)| *row == "*" || row == step)
    };
    let exact = |row: &str| -> Vec<u8> {
        row.split('/').skip(1).map(|step| ["**", "*"].iter().position(|any| *any == step).unwrap_or(2) as u8).collect()
    };
    table.rows.iter().filter(|(row, _)| fits(row)).max_by_key(|(row, _)| exact(row)).copied()
}

/// How a text passes at this place of a file, when `TEXT_ROWS` says that it may. It is that list and not the table that
/// is asked, so a row of the table that lets a text pass without a decision is found with a plant too.
fn text_row(table: &Table, at: &str) -> Option<Pass> {
    static ROWS: LazyLock<BTreeSet<(&str, &str)>> = LazyLock::new(|| {
        TEXT_ROWS.iter().flat_map(|(file, _, rows)| rows.split_whitespace().map(move |row| (*file, row))).collect()
    });
    let (row, pass) = row_of(table, at)?;
    ROWS.contains(&(table.file, row)).then_some(pass)
}

/// Where the plant goes in every file of a job at once.
#[derive(Clone, Copy, Debug)]
enum Place {
    /// A line of its own, first and last; in JSON, each text that no rule of lazymkv has to read.
    Lines,
    /// The parameter of messages of MakeMKV, and a name that it or a `bdmt` file gives the disc; in JSON, each value.
    Values,
    /// After the end of each line; in JSON, a new field and a new key in each object.
    LineEnds,
    /// The end of a long line, which makes JSON unreadable.
    LongLine,
}

const PLACES: [Place; 4] = [Place::Lines, Place::Values, Place::LineEnds, Place::LongLine];

/// A text file with the plant in it.
fn planted_text(text: &str, plant: Plant, place: Place) -> String {
    let value = plant.text();
    let escaped = value.replace('\\', r"\\");
    match place {
        Place::Lines => format!("{value}\n{text}{value}\n"),
        Place::Values => {
            // The parameters of these three can be phrases of MakeMKV's.
            let phrases = ["1005", "2003", "4007"].iter().filter(|_| !matches!(plant, Plant::Line(_)));
            let codes = ["3307", "5003", "5005", "5015", "5021", "9999"].iter().chain(phrases);
            let mut out = text.to_string();
            for (code, param) in codes.flat_map(|code| [(code, &value), (code, &escaped)]) {
                out += &format!("MSG:{code},0,2,\"Zqa {param} b\",\"A %1 b %2\",\"{param}\",\"{param}\"\n");
            }
            // What the disc itself is called stays in, also when a private value is the same (PR-R3, PR-R4).
            if matches!(plant, Plant::Shape(_)) {
                for line in ["CINFO:2,0", "CINFO:32,0", "TINFO:0,2,0", "SINFO:0,1,30,0"] {
                    out += &format!("{line},\"{escaped}\"\n");
                }
                out.insert_str(0, &format!("<di:name>{value}</di:name>\n"));
            }
            out
        }
        Place::LineEnds => text.lines().map(|line| format!("{line} {value}\n")).collect(),
        Place::LongLine => format!("{text}{} {value}\n", "one word after another".repeat(100)),
    }
}

/// What FFmpeg wrote of a copy, with the plant in FFmpeg's own forms: in errors and warnings, which go in, and in the
/// lines that stay out. A line without a shape stands in the second only, since FFmpeg's errors and warnings are its
/// own sentences, which lazymkv lets pass (PR-R8).
fn planted_copy_lines(text: &str, plant: Plant) -> String {
    let value = plant.text();
    let mut out = text.to_string();
    if !matches!(plant, Plant::Line(_)) {
        out += &format!(
            "[in#0/matroska,webm @ 0x1] [warning] could not read {value}\n[error] {value}: Input/output error\n\
             [fatal] stream \"{value}\" failed\n"
        );
    }
    out += &format!("{value}\n[info]     title           : {value}\n");
    out + &format!("[verbose]   Input stream #0:1 (audio): {value} packets read (1 bytes); \n")
}

/// A JSON value with the plant in it; `table` is None for a file that stays out, or that is no record.
fn planted_value(value: &Value, table: Option<&Table>, plant: Plant, place: Place) -> Value {
    let mut out = value.clone();
    // In a whole report a name in the disc's own name is no secret (PR-R4).
    let fits = |at: &str| {
        table.is_none_or(|table| {
            let is_disc = text_row(table, at) == Some(Pass::Disc);
            plant.fits(table, at) && (matches!(plant, Plant::Shape(_)) || !is_disc)
        })
    };
    for at in leaves(value) {
        let old = value.pointer(&at).unwrap();
        let pass = table.and_then(|table| row_of(table, &at)).map(|(_, pass)| pass);
        let read = matches!(pass, Some(Pass::Word | Pass::Rule | Pass::Segments | Pass::Number | Pass::Time));
        let here = match place {
            Place::Lines => old.is_string() && !read,
            Place::Values => true,
            Place::LineEnds | Place::LongLine => false,
        };
        if here && fits(&at) {
            *out.pointer_mut(&at).unwrap() = json!(plant.text());
        }
    }
    if matches!(place, Place::LineEnds) {
        add_fields(&mut out, "", &|at, fields| {
            for key in ["zz_new".to_string(), plant.text()] {
                if fits(&format!("{at}/{}", step(&key))) {
                    fields.insert(key, json!([plant.text(), { "zz_new": plant.text() }]));
                }
            }
        });
    }
    out
}

/// Calls `add` on each object of a JSON value, with its place.
fn add_fields(value: &mut Value, at: &str, add: &dyn Fn(&str, &mut serde_json::Map<String, Value>)) {
    match value {
        Value::Array(list) => {
            list.iter_mut().enumerate().for_each(|(number, item)| add_fields(item, &format!("{at}/{number}"), add));
        }
        Value::Object(fields) => {
            fields.iter_mut().for_each(|(key, field)| add_fields(field, &format!("{at}/{}", step(key)), add));
            add(at, fields);
        }
        _ => {}
    }
}

/// A job's file with the plant in it. Each text of TheDiscDB's record is a name of the disc, so a name of this PC or a
/// title there is no secret in a whole report (PR-R4).
fn planted(name: &str, bytes: &[u8], plant: Plant, place: Place) -> Vec<u8> {
    if name.starts_with("thediscdb-") && matches!(plant, Plant::Name(_) | Plant::Title(_)) {
        return bytes.to_vec();
    }
    let text = String::from_utf8_lossy(bytes);
    if name.ends_with("/remux-ffmpeg.txt.stderr") {
        return planted_copy_lines(&text, plant).into_bytes();
    }
    if !name.ends_with(".json") && name != "transitions.jsonl" {
        return planted_text(&text, plant, place).into_bytes();
    }
    if matches!(place, Place::LongLine) {
        return planted_text(&text, plant, place).into_bytes();
    }
    match values_of(name, bytes) {
        Some((file, values)) => {
            let lines = values.iter().map(|value| planted_value(value, table(file), plant, place).to_string());
            lines.collect::<Vec<_>>().join("\n").into_bytes()
        }
        None => {
            let value = serde_json::from_str(&text).unwrap_or_default();
            planted_value(&value, None, plant, place).to_string().into_bytes()
        }
    }
}

/// The plants that count in a job: a title that TMDb never gave it is a text without a shape there, and so is the name
/// of a user that its PC does not have. The job's own files say which titles it has, and not `private_values`: a title
/// that this forgets would be tried nowhere.
fn plants_of(job: &Job) -> impl Iterator<Item = Plant> {
    let answer = job.json("tmdb.json");
    let has = move |title: &str| ["title", "name"].iter().any(|key| answer[*key] == title);
    let has_short_user = job.pc.user_names.iter().any(|name| name == SHORT_USER);
    PLANTS.into_iter().filter(move |plant| match plant {
        Plant::Title(title) => has(title),
        Plant::Name(text) => has_short_user || !text.contains(SHORT_USER),
        _ => true,
    })
}

/// PU-11, the whole of it: whatever stands in a job's files, no path, key, address, name of this PC, line of a subtitle
/// or text of TMDb's comes through in either form. The plant is in every file at once, in one place of each at a time,
/// so that a part that is left out for one plant hides no other. The tables and cleaners may leave a plant to the last
/// look, which then keeps that part out; but there is always a report.
///
/// Each plant is tried in every job. The five jobs that are enough to try every file ruling are most of the work, so
/// to plant only those would save less than a third of this file's time.
#[test]
fn nothing_planted_comes_through() {
    let mut runs = Vec::new();
    for job in JOBS.iter() {
        for made in [full_report(&job.files, &job.pc, VERSION), small_report(&job.files, &job.pc, VERSION)] {
            let made = made.unwrap();
            assert_eq!(made.left_out, Vec::<String>::new(), "a clean job's report lacks a part: {}", job.name);
            let text = write(&made.report);
            assert!(!holds_zq(&text) && !text.contains("engine-harness"), "{}: {:?}", job.name, lines_with_zq(&text));
        }
        // The name of a cut that a person typed in these two jobs is in their records (PR-R10).
        let raw = job.json("review.json").to_string() + &job.json("remembered.json").to_string();
        let is_typed = raw.contains("Zqcut of mine");
        assert_eq!(is_typed, ["copy", "no-rip"].contains(&job.name), "{}: {raw}", job.name);
        let plants: Vec<Plant> = plants_of(job).collect();
        let title_of = |plant: &Plant| if let Plant::Title(title) = plant { Some(*title) } else { None };
        let own_title = plants.iter().find_map(title_of);
        assert_eq!(own_title.is_some(), !job.json("tmdb.json").is_null(), "{}: {own_title:?}", job.name);
        let private = job.private();
        let knows = |title: &str| private.for_sentences().iter().any(|text| text == title);
        assert!(own_title.is_none_or(knows), "{}: {own_title:?} is not known as TMDb's", job.name);
        runs.extend(plants.iter().flat_map(|&plant| PLACES.map(|place| (job, plant, place))));
    }
    let wrong = all_of(&runs, |&(job, plant, place)| {
        let files = job.files.files.iter();
        let files = files.map(|(name, bytes)| (name.clone(), planted(name, bytes, plant, place))).collect();
        let files = JobFiles { files, unreadable: Vec::new() };
        let mut wrong = Vec::new();
        for made in [full_report(&files, &job.pc, VERSION), small_report(&files, &job.pc, VERSION)] {
            match made {
                Ok(made) => {
                    let text = write(&made.report);
                    if holds_zq(&text) {
                        wrong.push(format!("{} {plant:?} {place:?}: {:?}", job.name, lines_with_zq(&text)));
                    }
                }
                Err(error) => wrong.push(format!("{} {plant:?} {place:?}: {error}", job.name)),
            }
        }
        wrong
    });
    assert!(wrong.is_empty(), "{} of {}: {:#?}", wrong.len(), runs.len(), &wrong[..wrong.len().min(12)]);
}

/// A JSON value of a job's file, or one line of a file of such lines, with the places in it that are tried.
struct Tried {
    job: &'static Job,
    name: &'static str,
    table: &'static Table,
    value: Value,
    places: Vec<String>,
    private: Arc<Private>,
    shared: Arc<Shared>,
}

impl Tried {
    /// The rows of the table that its places try, each with the table's file.
    fn rows(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        self.places.iter().filter_map(|at| row_of(self.table, at)).map(|(row, _)| (self.table.file, row))
    }

    /// The value cleaned with a table, as a report writes it.
    fn cleaned(&self, table: &Table, value: &Value) -> String {
        format!("{:#}", clean(table, value, &mut Shared::clone(&self.shared), &mut Cuts::default()))
    }
}

/// A JSON value with `text` in one place.
fn with(value: &Value, at: &str, text: &str) -> Value {
    let mut value = value.clone();
    *value.pointer_mut(at).unwrap() = json!(text);
    value
}

/// A job's record with a value where all these jobs have an empty list of pairs: the label of a title, and a subtitle
/// track that was set aside.
fn with_pairs(file: &str, mut value: Value) -> Value {
    let aside = json!([[3, "described as commentary by TheDiscDB (R6)"]]);
    for (table, at, pairs) in [
        ("state.json", "/plan/evidence/labels", json!([[0, "SPA_Main"]])),
        ("state.json", "/titles/0/decision/subtitles/set_aside", aside.clone()),
        ("decide.json", "/decision/decision/subtitles/set_aside", aside),
    ] {
        if let Some(list) = value.pointer_mut(at).filter(|list| table == file && **list == json!([])) {
            *list = pairs;
        }
    }
    value
}

/// Every row of a file's table at which one of these jobs has a value. Each is tried once, in the first job that has a
/// value there, and not for each item of a list and in each job: that would take minutes, and the same row decides
/// about them all. Where no row fits, as in an empty list, the place itself is tried. The private values are the job's
/// own, from before the plant, so a name counts also where the disc's own name stands.
static TRIED: LazyLock<Vec<Tried>> = LazyLock::new(|| {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for job in JOBS.iter() {
        let private = Arc::new(job.private());
        let shared = Arc::new(job.shared(&private));
        for (name, bytes) in &job.files.files {
            let Some((file, values)) = values_of(name, bytes) else { continue };
            for value in values.into_iter().map(|value| with_pairs(file, value)) {
                let table = table(file).unwrap();
                let mut places = leaves(&value);
                places.retain(|at| {
                    let row = row_of(table, at).map(|(row, _)| row.to_string());
                    seen.insert((file, row.unwrap_or_else(|| at.clone())))
                });
                if !places.is_empty() {
                    let (private, shared) = (private.clone(), shared.clone());
                    out.push(Tried { job, name, table, value, places, private, shared });
                }
            }
        }
    }
    out
});

/// PR-R1, PR-R2: each value of each JSON file alone, also one that is empty or a number in these jobs. The file is
/// cleaned and looked at; it stays out, or it holds nothing of the plant.
#[test]
fn nothing_planted_in_any_json_value_comes_through() {
    let rows: BTreeSet<(&str, &str)> = TRIED.iter().flat_map(Tried::rows).collect();
    let is_tried = |file: &str| rows.iter().any(|(tried, _)| *tried == file);
    let untried: Vec<&str> = TABLES.iter().map(|table| table.file).filter(|file| !is_tried(file)).collect();
    assert!(untried.is_empty(), "no job has a value in {untried:?}");
    // The members of a list with a fixed length have rows of their own. These hold a text beside the numbers.
    for (file, row) in [
        ("state.json", "/plan/evidence/labels/*/1"),
        ("state.json", "/titles/*/decision/subtitles/set_aside/*/1"),
        ("state.json", "/titles/*/decision/subtitles/pairs/*/3"),
        ("decide.json", "/decision/decision/subtitles/set_aside/*/1"),
        ("decide.json", "/decision/decision/subtitles/pairs/*/3"),
    ] {
        assert!(rows.contains(&(file, row)), "no job has a value at {row} of {file}");
    }
    let wrong = all_of(&TRIED, |tried| {
        let mut wrong = Vec::new();
        for at in &tried.places {
            for plant in plants_of(tried.job).filter(|plant| plant.fits(tried.table, at)) {
                let text = tried.cleaned(tried.table, &with(&tried.value, at, &plant.text()));
                if holds_zq(&text) && look(&text, &tried.private).is_none() {
                    wrong.push(format!("{} {} {at} {plant:?}: {:?}", tried.job.name, tried.name, lines_with_zq(&text)));
                }
            }
        }
        wrong
    });
    assert!(wrong.is_empty(), "{}: {:#?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

/// PR-R12: the small form reads the records itself, and what it gives of them are words that it knows. So nothing
/// planted in one value comes through, not even a text that has the shape of a word, and the last look finds nothing.
#[test]
fn nothing_planted_in_any_json_value_comes_through_the_small_form() {
    let wrong = all_of(&TRIED, |tried| {
        let mut wrong = Vec::new();
        let plants = [Plant::Line("Zqline I never said that"), Plant::Name("Zqperson"), PLANTS[2]];
        for (at, plant) in tried.places.iter().flat_map(|at| plants.map(|plant| (at, plant))) {
            let mut files = tried.job.files.clone();
            let file = files.files.iter_mut().find(|(name, _)| name == tried.name).unwrap();
            file.1 = with(&tried.value, at, &plant.text()).to_string().into_bytes();
            let text = small_report(&files, &tried.job.pc, VERSION).map(|made| write(&made.report));
            if text.as_ref().map_or(true, |text| holds_zq(text)) {
                let text = text.as_ref().map(|text| lines_with_zq(text));
                wrong.push(format!("{} {} {at} {plant:?}: {text:?}", tried.job.name, tried.name));
            }
        }
        wrong
    });
    assert!(wrong.is_empty(), "{}: {:#?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

/// PR-R2: the last look does not lean on the tables. With a table that lets every text pass, and with none at all, each
/// path, key, address and name is found in a file that was clean before.
#[test]
fn the_last_look_alone_finds_a_path_that_the_tables_let_through() {
    let open = Table { file: "open.json", rows: &[("", Pass::Disc), ("/**", Pass::Disc)] };
    let wrong = all_of(&TRIED, |tried| {
        let clean: Value = serde_json::from_str(&tried.cleaned(tried.table, &tried.value)).unwrap();
        let places = tried.places.iter().filter(|at| clean.pointer(at).is_some());
        let plants = plants_of(tried.job).filter(|plant| matches!(plant, Plant::Shape(_) | Plant::Name(_)));
        let plants: Vec<String> = plants.map(Plant::text).collect();
        let mut wrong = Vec::new();
        for (at, plant) in places.flat_map(|at| plants.iter().map(move |plant| (at, plant))) {
            let value = with(&clean, at, plant);
            let passed = tried.cleaned(&open, &value);
            let is_found = |text: &str| look(text, &tried.private).is_some();
            if (holds_zq(&passed) && !is_found(&passed)) || !is_found(&format!("{value:#}")) {
                wrong.push(format!("{} {} {at} {plant}", tried.job.name, tried.name));
            }
        }
        wrong
    });
    assert!(wrong.is_empty(), "{}: {:#?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

/// PR-R6: a message of the engine names the final path, and that holds TMDb's title and year. These three jobs write
/// one: files that are in the way, a file that cannot take their place, and a library folder that cannot be read.
#[test]
fn a_message_with_tmdbs_title_loses_it() {
    for (name, at, says) in [
        ("collision", "/collisions/0", None),
        ("replaced", "/message", Some("[cut]")),
        ("unread-library", "/message", Some("the library folder [cut]")),
    ] {
        let job = JOBS.iter().find(|job| job.name == name).unwrap();
        let state = job.json("state.json");
        assert!(state.pointer(at).unwrap().as_str().unwrap().contains(FILM_TITLE), "{name}: {state:#}");
        let report = full_report(&job.files, &job.pc, VERSION).unwrap().report;
        assert!(!write(&report).to_lowercase().contains("zqtmdb"), "{name}");
        let state = report.sections.iter().find(|section| section.name == "engine/state.json").unwrap();
        let state: Value = serde_json::from_str(&state.text).unwrap();
        let message = state["message"].as_str();
        assert!(message.unwrap_or_default().starts_with(says.unwrap_or_default()), "{name}: {message:?}");
        assert_eq!(message.is_some(), says.is_some(), "{name}: {message:?}");
    }
}

/// PR-R9: a replay takes the measured parts of `decide.json` from the report, so they still read as what they are.
#[test]
fn a_cleaned_decide_json_still_reads_as_its_parts() {
    let (mut audio, mut subtitles) = (0, 0);
    for job in JOBS.iter() {
        let report = full_report(&job.files, &job.pc, VERSION).unwrap().report;
        for section in report.sections.iter().filter(|section| section.name.ends_with("/decide.json")) {
            let raw = job.json(&section.name);
            let doc: Value = serde_json::from_str(&section.text).unwrap();
            let place = format!("{} {}", job.name, section.name);
            reconcile::Report::deserialize(&doc["reconcile"]).unwrap_or_else(|error| panic!("{place}: {error}"));
            FileDecision::deserialize(&doc["decision"]["decision"]).unwrap_or_else(|error| panic!("{place}: {error}"));
            let entries = doc["audio"].as_array().unwrap();
            let raw_entries = raw["audio"].as_array().unwrap();
            assert_eq!(entries.len(), raw_entries.len(), "{place}");
            for (entry, raw) in entries.iter().zip(raw_entries) {
                let is_read = |entry| matches!(AudioEntry::deserialize(entry).unwrap(), AudioEntry::Results(_));
                assert_eq!(is_read(entry), is_read(raw), "{place}: {entry:#}");
                audio += usize::from(is_read(raw));
            }
            let is_read = |entry| matches!(SubtitleEntry::deserialize(entry).unwrap(), SubtitleEntry::Results(_));
            assert_eq!(is_read(&doc["subtitles"]), is_read(&raw["subtitles"]), "{place}: {:#}", doc["subtitles"]);
            subtitles += usize::from(is_read(&raw["subtitles"]));
        }
    }
    assert!(audio > 0 && subtitles > 0, "no job measured anything: {audio} {subtitles}");
}

/// The plain words of 3 letters or more in a text.
fn words_of(text: &str) -> impl Iterator<Item = String> + '_ {
    let words = text.split(|c: char| !c.is_alphabetic()).filter(|word| word.chars().count() > 2);
    words.map(str::to_lowercase)
}

/// The words that lazymkv and the tools write in a report: all but the texts of the disc's own names and of sentences.
fn own_words_of(report: &Report) -> BTreeSet<String> {
    let mut words: BTreeSet<String> = words_of(&report.intro).collect();
    for section in &report.sections {
        words.extend(words_of(&section.name));
        let name = section.name.strip_prefix("engine/").unwrap_or(&section.name);
        match ruling(name) {
            Some(Ruling::In(Cleaner::Values(_) | Cleaner::ValueLines(_))) => {
                let (file, values) = values_of(name, section.text.as_bytes()).unwrap();
                for value in &values {
                    for at in leaves(value) {
                        words.extend(words_of(&at));
                        let row = row_of(table(file).unwrap(), &at).map(|(_, pass)| pass);
                        if !matches!(row, Some(Pass::Disc | Pass::Sentence)) {
                            words.extend(words_of(value.pointer(&at).unwrap().as_str().unwrap_or_default()));
                        }
                    }
                }
            }
            Some(Ruling::In(Cleaner::MakeMkv)) => {
                for line in section.text.lines() {
                    let is_name = ["CINFO:", "TINFO:", "SINFO:"].iter().any(|kind| line.starts_with(kind));
                    words.extend(words_of(if is_name { line.split('"').next().unwrap() } else { line }));
                }
            }
            Some(Ruling::In(Cleaner::Bdmt)) => {
                let (before, rest) = section.text.split_once("<di:name>").unwrap();
                words.extend(words_of(before).chain(words_of(rest.split_once("</di:name>").unwrap().1)));
            }
            _ => words.extend(words_of(&section.text)),
        }
    }
    words
}

/// PR-R2: a user can be called `Owner` or `Video`. A word that lazymkv and the tools write themselves costs no part of
/// the report, so each of them stands in `look::OWN_WORDS`.
#[test]
fn no_word_of_lazymkv_or_makemkv_as_a_user_name_costs_a_section() {
    type Form = fn(&JobFiles, &ThisPc, &str) -> Result<Made, String>;
    let parts = |form: Form, job: &Job, words: &[String]| {
        let mut pc = job.pc.clone();
        pc.user_names.extend(words.iter().cloned());
        let made = form(&job.files, &pc, VERSION);
        made.map(|made| made.report.sections.into_iter().map(|section| section.name).collect::<Vec<_>>())
    };
    let runs = JOBS.iter().flat_map(|job| [(job, full_report as Form), (job, small_report)]);
    let runs: Vec<(&Job, Form)> = runs.collect();
    let costly = all_of(&runs, |&(job, form)| {
        let words = own_words_of(&form(&job.files, &job.pc, VERSION).unwrap().report);
        let words: Vec<String> = words.into_iter().collect();
        assert!(words.len() > 20, "{}: {words:?}", job.name);
        let whole = parts(form, job, &[]);
        if parts(form, job, &words) == whole {
            return Vec::new();
        }
        // Something is lost with all of them at once: name those that cost it.
        words.into_iter().filter(|word| parts(form, job, std::slice::from_ref(word)) != whole).collect()
    });
    let costly: BTreeSet<String> = costly.into_iter().collect();
    assert!(costly.is_empty(), "these are not in OWN_WORDS: {costly:?}");
}

/// The rows of the tables that let a text pass as the file has it. A new one belongs here once somebody has read the
/// code that writes the value and has seen that no line of a subtitle and no text of TMDb's can stand there (PR-R3,
/// PR-R6, PR-R8): the last look finds neither of the two.
const TEXT_ROWS: &[(&str, Pass, &str)] = &[
    (
        "state.json",
        Pass::Disc,
        "/plan/evidence/name/raw /plan/evidence/name/cleaned /plan/evidence/name/tagged /plan/evidence/labels/*/1",
    ),
    ("meta.json", Pass::Disc, "/volume_label"),
    ("tmdb-search.json", Pass::Disc, "/queries/*"),
    (
        "thediscdb-hash.json",
        Pass::Disc,
        "/media/title /media/full_title /release/title /release/slug /disc/name /disc/slug /titles/*/comment \
         /titles/*/chapters/*/title /titles/*/tracks/*/name /titles/*/tracks/*/audio_type /titles/*/tracks/*/language \
         /titles/*/tracks/*/description /titles/*/file_name /titles/*/item/title",
    ),
    (
        "thediscdb-discid.json",
        Pass::Disc,
        "/*/media/title /*/media/full_title /*/release/title /*/release/slug /*/disc/name /*/disc/slug \
         /*/titles/*/comment /*/titles/*/chapters/*/title /*/titles/*/tracks/*/name /*/titles/*/tracks/*/audio_type \
         /*/titles/*/tracks/*/language /*/titles/*/tracks/*/description /*/titles/*/file_name /*/titles/*/item/title",
    ),
    ("header.json", Pass::Disc, "/streams/*/tags/title"),
    ("mkvmerge.json", Pass::Disc, "/tracks/*/properties/track_name"),
    ("ffprobe-streams.json", Pass::Disc, "/streams/*/tags/title"),
    ("subs/index.json", Pass::Disc, "/*/track_name"),
    (
        "state.json",
        Pass::Sentence,
        "/message /notes/*/detail /titles/*/read_errors/*/message /titles/*/decision/audio/notes/*/detail \
         /titles/*/decision/subtitles/notes/*/detail /titles/*/decision/notes/*/detail \
         /titles/*/decision/read_errors/*/message /titles/*/left_out /plan/notes/*/detail",
    ),
    (
        "decide.json",
        Pass::Sentence,
        "/audio/*/skipped /subtitles/skipped /decision/skipped /decision/verify/mismatches/* \
         /decision/verify/unchecked/* /decision/verify/read_errors/*/message /decision/decision/audio/notes/*/detail \
         /decision/decision/subtitles/notes/*/detail /decision/decision/notes/*/detail \
         /decision/decision/read_errors/*/message",
    ),
    ("subs-ocr/summary.json", Pass::Sentence, "/streams/*/why"),
    ("state.json", Pass::Rule, "/titles/*/decision/subtitles/set_aside/*/1"),
    (
        "decide.json",
        Pass::Rule,
        "/audio/*/veto/why /audio/*/veto_line /audio/*/candidates/*/not_judged /subtitles/streams/*/pairing \
         /subtitles/streams/*/m/why /audio/*/candidates/*/measures/error /audio/*/candidates/*/measures/rev_error \
         /audio/*/candidates/*/reverse/error /audio/*/candidates/*/reverse/rev_error \
         /audio/*/candidates/*/swapped/error /audio/*/candidates/*/swapped/rev_error \
         /audio/*/candidates/*/peer/measures/error /audio/*/candidates/*/peer/measures/rev_error \
         /decision/decision/subtitles/set_aside/*/1 /passes/levels /passes/checksums /passes/subtitles",
    ),
    ("copy-check.json", Pass::Rule, "/differences/*"),
    ("passes.json", Pass::Rule, "/levels/why /checksums/why /subtitles/why /menu_map/why"),
    (
        "passes.json",
        Pass::Word,
        "/form /evidence /levels/due /checksums/due /checksums/only_for_menu /subtitles/due /menu_map/due",
    ),
    (
        "state.json",
        Pass::Word,
        "/format /id /fingerprint /disc_id /rip_again /unread /profile /titles/*/key /titles/*/verified \
         /state/state /state/mode /state/after_copy /state/approved/* /state/held /state/class /state/from/state \
         /state/from/mode /state/from/after_copy /state/from/approved/* /state/from/held /state/from/class \
         /state/return_to/state /state/return_to/mode /state/return_to/after_copy /state/return_to/approved/* \
         /state/return_to/held /state/return_to/class \
         /titles/*/rip_reviews/* /tuning_copy /notes/*/note /titles/*/decision/title_key \
         /titles/*/decision/audio/kept/*/language /titles/*/decision/audio/kept/*/group \
         /titles/*/decision/audio/kept/*/tier /titles/*/decision/audio/kept/*/object \
         /titles/*/decision/audio/kept/*/first_of_language /titles/*/decision/audio/kept/*/name \
         /titles/*/decision/audio/kept/*/default /titles/*/decision/audio/kept/*/original \
         /titles/*/decision/audio/dropped/*/1/why /titles/*/decision/audio/dropped/*/1/kind \
         /titles/*/decision/audio/dropped/*/1/role /titles/*/decision/audio/reviews/* \
         /titles/*/decision/audio/description_alignment /titles/*/decision/audio/menu/*/role \
         /titles/*/decision/audio/menu/*/outcome /titles/*/decision/audio/remembered_by/*/1 \
         /titles/*/decision/audio/doubted_by_menu \
         /titles/*/decision/subtitles/remembered_by/*/1 /titles/*/decision/subtitles/kept/*/role \
         /titles/*/decision/subtitles/kept/*/name /titles/*/decision/subtitles/kept/*/forced \
         /titles/*/decision/subtitles/kept/*/hearing_impaired /titles/*/decision/subtitles/kept/*/default \
         /titles/*/decision/subtitles/kept/*/closed_captions /titles/*/decision/subtitles/kept/*/decided_by \
         /titles/*/decision/subtitles/kept/*/commentary \
         /titles/*/decision/subtitles/dropped/*/1/why /titles/*/decision/subtitles/dialogue_pick \
         /titles/*/decision/subtitles/pairs/*/3 /titles/*/decision/subtitles/case \
         /titles/*/decision/subtitles/reviews/* /titles/*/decision/layout/tracks/*/kind \
         /titles/*/decision/layout/tracks/*/language /titles/*/decision/layout/tracks/*/name \
         /titles/*/decision/layout/tracks/*/default /titles/*/decision/layout/tracks/*/forced \
         /titles/*/decision/layout/tracks/*/hearing_impaired /titles/*/decision/layout/tracks/*/original \
         /titles/*/decision/audio/kept/*/kind /titles/*/decision/layout/tracks/*/commentary \
         /titles/*/decision/layout/tracks/*/visual_impaired \
         /titles/*/decision/layout/chapters_kept /titles/*/decision/resolution /titles/*/decision/reviews/* \
         /titles/*/decision/disposition /titles/*/decision/audio/kept/*/codec/family \
         /titles/*/decision/audio/kept/*/codec/display /titles/*/decision/audio/kept/*/codec/object \
         /titles/*/decision/audio/kept/*/codec/lossless /titles/*/decision/audio/kept/*/file_codec/family \
         /titles/*/decision/audio/kept/*/file_codec/display /titles/*/decision/audio/kept/*/file_codec/object \
         /titles/*/decision/audio/kept/*/file_codec/lossless /titles/*/decision/audio/notes/*/note \
         /titles/*/decision/subtitles/notes/*/note /titles/*/decision/notes/*/note \
         /titles/*/decision/missing/*/pass /titles/*/decision/missing/*/for_menu \
         /titles/*/decision/missing/*/both_named /plan/identity/step \
         /plan/identity/tmdb/kind /plan/identity/review /plan/identity/plausible/*/kind /plan/identity/runtime_check \
         /plan/identity/lookup_pending /plan/kind /plan/kind_source /plan/titles/*/key /plan/titles/*/role/role \
         /plan/titles/*/role/kind /plan/titles/*/role/theatrical /plan/titles/*/source_file /plan/titles/*/suggested \
         /plan/titles/*/remembered /plan/mode /plan/reviews/* /plan/wanted/english/* /plan/evidence/name/source \
         /plan/evidence/name/generic /plan/evidence/name/season_marker /plan/evidence/groups/*/truncated \
         /plan/evidence/title_rule /plan/evidence/kind_lookup_pending /plan/evidence/kind_match_fit /plan/notes/*/note \
         /plan/session/closed",
    ),
    (
        "transitions.jsonl",
        Pass::Word,
        "/event/event /event/failure/class /event/failure/output /event/mode /event/last /event/second \
         /event/scan_listed_titles /event/hash_errors /event/reasons/* /event/disposition /event/has_path /event/tool \
         /event/approved_reasons/* /event/disc_present /event/overrides/identity/kind \
         /old/state /old/mode /old/after_copy /old/approved/* /old/held /old/class /old/from/state /old/from/mode \
         /old/from/after_copy /old/from/approved/* /old/from/held /old/from/class /old/return_to/state \
         /old/return_to/mode /old/return_to/after_copy /old/return_to/approved/* /old/return_to/held \
         /old/return_to/class /new/state /new/mode /new/after_copy /new/approved/* /new/held /new/class \
         /new/from/state /new/from/mode /new/from/after_copy /new/from/approved/* /new/from/held /new/from/class \
         /new/return_to/state /new/return_to/mode /new/return_to/after_copy /new/return_to/approved/* \
         /new/return_to/held /new/return_to/class \
         /actions/*/action /actions/*/note /actions/*/event/event /actions/*/event/reasons/* \
         /actions/*/event/reason /actions/*/event/class \
         /event/overrides/titles/*/role /event/overrides/audio/*/action /event/overrides/audio/*/default \
         /event/overrides/subtitles/*/action /event/overrides/subtitles/*/role /event/overrides/collision/*/action \
         /event/overrides/stays/audio/*/action /event/overrides/stays/audio/*/default \
         /event/overrides/stays/subtitles/*/action /event/overrides/stays/subtitles/*/role",
    ),
    (
        "review.json",
        Pass::Word,
        "/format /reviews/*/action /reviews/*/reasons/* /reviews/*/asked/* /overrides/identity/kind \
         /overrides/titles/*/role /overrides/audio/*/action /overrides/audio/*/default /overrides/subtitles/*/action \
         /overrides/subtitles/*/role /overrides/collision/*/action /overrides/stays/audio/*/action \
         /overrides/stays/audio/*/default /overrides/stays/subtitles/*/action /overrides/stays/subtitles/*/role",
    ),
    ("review.json", Pass::Answer, "/reviews/*/named/*"),
    (
        "remembered.json",
        Pass::Word,
        "/format /by /titles/*/audio/*/by /titles/*/subtitles/*/by \
         /keep/scope /keep/sound_languages /keep/sound_languages/* /keep/sound_tracks /keep/commentaries \
         /keep/sound_for_blind /keep/music_only /keep/picture_in_picture /keep/simpler_copy /keep/same_track_twice \
         /keep/first_language /keep/first_track /keep/first_subtitles /keep/subtitle_languages \
         /keep/subtitle_languages/* /keep/subtitles_for_deaf /keep/foreign_parts /keep/special_subtitles \
         /keep/further_subtitles /keep/cuts /keep/extras /keep/picture_3d \
         /tmdb/kind /titles/*/source_file /titles/*/dvd_title /titles/*/role/role /titles/*/audio/*/action \
         /titles/*/audio/*/default /titles/*/subtitles/*/action /titles/*/subtitles/*/role /titles/*/streams/*/kind \
         /titles/*/streams/*/language /titles/*/streams/*/codec /titles/*/audio/*/signature/kind \
         /titles/*/audio/*/signature/language /titles/*/audio/*/signature/codec /titles/*/subtitles/*/signature/kind \
         /titles/*/subtitles/*/signature/language /titles/*/subtitles/*/signature/codec",
    ),
    ("sessions.json", Pass::Word, "/format /sessions/*/closed"),
    (
        "settings.json",
        Pass::Word,
        "/tmdb_only_autofile /prefer_most_channels /original_language_first /edition_style /jellyfin10_compat \
         /keep_tuning_evidence /setup_done \
         /keep/scope /keep/sound_languages /keep/sound_languages/* /keep/sound_tracks /keep/commentaries \
         /keep/sound_for_blind /keep/music_only /keep/picture_in_picture /keep/simpler_copy /keep/same_track_twice \
         /keep/first_language /keep/first_track /keep/first_subtitles /keep/subtitle_languages \
         /keep/subtitle_languages/* /keep/subtitles_for_deaf /keep/foreign_parts /keep/special_subtitles \
         /keep/further_subtitles /keep/cuts /keep/extras /keep/picture_3d \
         /messages/windows /messages/home_assistant /messages/webhook /version_check",
    ),
    ("meta.json", Pass::Word, "/format /fingerprint /disc_id"),
    (
        "thediscdb-hash.json",
        Pass::Word,
        "/content_hash /global_disc_id /format /media/type /media/external_ids/tmdb /media/external_ids/imdb \
         /release/locale /release/region_code /release/upc /titles/*/source_file /titles/*/duration \
         /titles/*/display_size /titles/*/resolution /titles/*/tracks/*/type /titles/*/tracks/*/resolution \
         /titles/*/tracks/*/aspect_ratio /titles/*/tracks/*/language_code /titles/*/item/type /titles/*/item/season \
         /titles/*/item/episode",
    ),
    (
        "thediscdb-discid.json",
        Pass::Word,
        "/*/content_hash /*/global_disc_id /*/format /*/media/type /*/media/external_ids/tmdb \
         /*/media/external_ids/imdb /*/release/locale /*/release/region_code /*/release/upc /*/titles/*/source_file \
         /*/titles/*/duration /*/titles/*/display_size /*/titles/*/resolution /*/titles/*/tracks/*/type \
         /*/titles/*/tracks/*/resolution /*/titles/*/tracks/*/aspect_ratio /*/titles/*/tracks/*/language_code \
         /*/titles/*/item/type /*/titles/*/item/season /*/titles/*/item/episode",
    ),
    ("rip-summary.json", Pass::Word, "/ok /result /slug /label /profile"),
    (
        "header.json",
        Pass::Word,
        "/streams/*/codec_type /streams/*/codec_name /streams/*/profile /streams/*/channel_layout \
         /streams/*/tags/language /streams/*/tags/NUMBER_OF_BYTES /streams/*/tags/NUMBER_OF_BYTES-eng \
         /streams/*/tags/NUMBER_OF_FRAMES /streams/*/tags/NUMBER_OF_FRAMES-eng",
    ),
    (
        "mkvmerge.json",
        Pass::Word,
        "/tracks/*/type /tracks/*/codec /tracks/*/properties/language /tracks/*/properties/default_track \
         /tracks/*/properties/forced_track /tracks/*/properties/flag_hearing_impaired \
         /tracks/*/properties/flag_commentary /tracks/*/properties/flag_visual_impaired \
         /tracks/*/properties/flag_original /tracks/*/properties/tag_number_of_bytes \
         /tracks/*/properties/tag_number_of_frames",
    ),
    (
        "ffprobe-streams.json",
        Pass::Word,
        "/streams/*/codec_type /streams/*/codec_name /streams/*/profile /streams/*/channel_layout \
         /streams/*/tags/language",
    ),
    (
        "decide.json",
        Pass::Word,
        "/slug /label /reconcile/selection /reconcile/got/*/type /reconcile/got/*/lang /reconcile/got/*/lang_raw \
         /reconcile/got/*/codec /reconcile/got/*/tags/* /reconcile/verdicts/count /reconcile/verdicts/order \
         /reconcile/verdicts/video /reconcile/verdicts/chapters /reconcile/verdicts/duration \
         /reconcile/statistics_tags /audio/*/main/main /audio/*/main/codec /audio/*/main/profile \
         /audio/*/main/channels /audio/*/main/layout /audio/*/main/layout_guessed /audio/*/main/language \
         /audio/*/main/fc /audio/*/main/frames /audio/*/main/md5 /audio/*/dialogue /audio/*/veto/holds \
         /audio/*/candidates/*/stream /audio/*/candidates/*/duplicate_of /audio/*/candidates/*/verdict \
         /audio/*/candidates/*/cross_language /audio/*/candidates/*/before_veto /audio/*/candidates/*/swapped_verdict \
         /audio/*/candidates/*/peer/stream /audio/*/candidates/*/peer/verdict /subtitles/reading \
         /subtitles/streams/*/tag /subtitles/streams/*/codec /subtitles/streams/*/forced /subtitles/streams/*/status \
         /subtitles/streams/*/m/readable /subtitles/streams/*/m/lang /subtitles/streams/*/m/caps_style \
         /subtitles/streams/*/m/class /subtitles/streams/*/decide/role /subtitles/streams/*/decide/review \
         /subtitles/streams/*/spec87 /subtitles/streams/*/before_yes /subtitles/pairs/*/timing \
         /subtitles/pairs/*/content /subtitles/pairs/*/subset /reviews/* /decision/title_key \
         /decision/verify/duration_ok /decision/verify/chapters_ok /decision/verify/tracks_ok /decision/verify/ok \
         /lazymkv_version /reconcile/want/*/type /reconcile/want/*/lang /reconcile/want/*/lang_raw \
         /reconcile/want/*/codec /reconcile/want/*/out /reconcile/want/*/ch /reconcile/dropped/*/type \
         /reconcile/dropped/*/lang /reconcile/dropped/*/lang_raw /reconcile/dropped/*/codec /reconcile/dropped/*/out \
         /reconcile/dropped/*/ch /decision/decision/title_key /decision/decision/audio/kept/*/language \
         /decision/decision/audio/kept/*/group /decision/decision/audio/kept/*/tier \
         /decision/decision/audio/kept/*/object /decision/decision/audio/kept/*/first_of_language \
         /decision/decision/audio/kept/*/name /decision/decision/audio/kept/*/default \
         /decision/decision/audio/kept/*/original /decision/decision/audio/dropped/*/1/why \
         /decision/decision/audio/dropped/*/1/kind /decision/decision/audio/dropped/*/1/role \
         /decision/decision/audio/reviews/* /decision/decision/audio/description_alignment \
         /decision/decision/audio/menu/*/role /decision/decision/audio/menu/*/outcome \
         /decision/decision/audio/remembered_by/*/1 /decision/decision/subtitles/remembered_by/*/1 \
         /decision/decision/audio/doubted_by_menu \
         /decision/decision/subtitles/kept/*/role /decision/decision/subtitles/kept/*/name \
         /decision/decision/subtitles/kept/*/forced /decision/decision/subtitles/kept/*/hearing_impaired \
         /decision/decision/subtitles/kept/*/default /decision/decision/subtitles/kept/*/closed_captions \
         /decision/decision/subtitles/kept/*/decided_by /decision/decision/subtitles/dropped/*/1/why \
         /decision/decision/subtitles/kept/*/commentary \
         /decision/decision/subtitles/dialogue_pick /decision/decision/subtitles/pairs/*/3 \
         /decision/decision/subtitles/case /decision/decision/subtitles/reviews/* \
         /decision/decision/layout/tracks/*/kind /decision/decision/layout/tracks/*/language \
         /decision/decision/layout/tracks/*/name /decision/decision/layout/tracks/*/default \
         /decision/decision/layout/tracks/*/forced /decision/decision/layout/tracks/*/hearing_impaired \
         /decision/decision/layout/tracks/*/original /decision/decision/layout/chapters_kept \
         /decision/decision/audio/kept/*/kind /decision/decision/layout/tracks/*/commentary \
         /decision/decision/layout/tracks/*/visual_impaired \
         /decision/decision/resolution /decision/decision/reviews/* /decision/decision/disposition \
         /decision/decision/audio/kept/*/codec/family /decision/decision/audio/kept/*/codec/display \
         /decision/decision/audio/kept/*/codec/object /decision/decision/audio/kept/*/codec/lossless \
         /decision/decision/audio/kept/*/file_codec/family /decision/decision/audio/kept/*/file_codec/display \
         /decision/decision/audio/kept/*/file_codec/object /decision/decision/audio/kept/*/file_codec/lossless \
         /decision/decision/audio/notes/*/note /decision/decision/subtitles/notes/*/note \
         /decision/decision/notes/*/note /decision/decision/missing/*/pass /decision/decision/missing/*/for_menu \
         /decision/decision/missing/*/both_named",
    ),
    ("subs/index.json", Pass::Word, "/*/language /*/codec /*/forced /*/default"),
    ("subs-ocr/summary.json", Pass::Word, "/streams/*/codec /streams/*/read"),
];

#[test]
fn the_rows_that_pass_a_text_are_these() {
    let is_text = |pass| matches!(pass, Pass::Disc | Pass::Sentence | Pass::Rule | Pass::Word | Pass::Answer);
    let rows = TABLES.iter().flat_map(|table| table.rows.iter().map(|(row, pass)| (table.file, *row, *pass)));
    let rows: BTreeSet<String> =
        rows.filter(|(.., pass)| is_text(*pass)).map(|(file, row, pass)| format!("{file} {row} {pass:?}")).collect();
    let decided = TEXT_ROWS.iter().flat_map(|(file, pass, rows)| {
        rows.split_whitespace().map(move |row| format!("{file} {row} {pass:?}"))
    });
    let decided: BTreeSet<String> = decided.collect();
    let (new, gone): (Vec<_>, Vec<_>) = (rows.difference(&decided).collect(), decided.difference(&rows).collect());
    assert!(new.is_empty() && gone.is_empty(), "nobody decided about {new:#?}; not in the tables: {gone:#?}");
}

// ---------------------------------------------------------------------- the private recordings

/// The folder of the private recordings; None when it is not here.
fn recordings() -> Option<PathBuf> {
    let mut ctx = Ctx::for_test(&std::env::current_dir().expect("a current directory"));
    if let Ok(value) = std::env::var("LAZYMKV_EVIDENCE") {
        ctx.env.insert("LAZYMKV_EVIDENCE".to_string(), value);
    }
    resolve_evidence(&ctx, None).ok()
}

/// `values_of` for a recorded file, with how many of its texts are no JSON: a message may not hold any of them.
fn recorded_values(name: &str, bytes: &[u8]) -> Option<(&'static str, Vec<Value>, usize)> {
    let (file, lines) = match ruling(name) {
        Some(Ruling::In(Cleaner::Values(file))) => (*file, false),
        Some(Ruling::In(Cleaner::ValueLines(file))) => (*file, true),
        _ => return None,
    };
    let text = String::from_utf8_lossy(bytes);
    let text = text.trim_start_matches('\u{feff}');
    let texts: Vec<&str> = if lines { text.lines().collect() } else { vec![text] };
    let texts: Vec<&str> = texts.into_iter().filter(|text| !text.trim().is_empty()).collect();
    let values: Vec<Value> = texts.iter().filter_map(|text| serde_json::from_str(text).ok()).collect();
    let unreadable = texts.len() - values.len();
    Some((file, values, unreadable))
}

/// PR-R1 on real jobs: the private clone of recordings holds folders of whole jobs, and each value of theirs that has a
/// table has a ruling. It says how many there are and at which fields, and never a value, a path or a folder's name.
#[test]
fn no_recorded_job_has_a_value_without_a_ruling() {
    let Some(evidence) = recordings() else { return skip("the private recordings are not here") };
    let jobs = job_folders(&evidence);
    let (mut files, mut no_json) = (0, 0);
    let mut without: BTreeMap<String, usize> = BTreeMap::new();
    let mut unread: BTreeSet<String> = BTreeSet::new();
    for job in &jobs {
        for name in common::files_under(job) {
            let bytes = fs::read(job.join(&name)).unwrap_or_default();
            let Some((file, values, unreadable)) = recorded_values(&name, &bytes) else { continue };
            files += 1;
            no_json += unreadable;
            for value in &values {
                for path in without_ruling(table(file).unwrap(), value) {
                    *without.entry(format!("{file} {}", masked(&path))).or_default() += 1;
                }
                unread.extend(unread_paths(file, value).iter().map(|path| format!("{file} {}", masked(path))));
            }
        }
    }
    eprintln!("private recordings: {} jobs, {files} files, {no_json} texts that are no JSON", jobs.len());
    assert!(!jobs.is_empty() && no_json == 0, "{} jobs, {no_json} texts that are no JSON", jobs.len());
    assert!(without.is_empty(), "nobody decided about {without:#?}");
    let new: Vec<&String> = unread.iter().filter(|path| !is_known_unread(path)).collect();
    assert!(new.is_empty(), "the tools write these, and nobody decided about them: {new:#?}");
}

/// The same for MakeMKV's attributes, in every text of the recordings and not only in those of whole jobs. It says the
/// kind of a line and the number of the attribute, and never a value.
#[test]
fn no_recorded_job_has_an_attribute_that_no_list_names() {
    let Some(evidence) = recordings() else { return skip("the private recordings are not here") };
    let names: Vec<String> = common::files_under(&evidence).into_iter().filter(|name| name.ends_with(".txt")).collect();
    let lines = AtomicUsize::new(0);
    let cut = all_of(&names, |name| {
        let bytes = fs::read(evidence.join(name)).unwrap_or_default();
        let (more, attributes) = cut_attributes(&String::from_utf8_lossy(&bytes));
        lines.fetch_add(more, Ordering::Relaxed);
        attributes.into_iter().collect()
    });
    let lines = lines.into_inner();
    eprintln!("private recordings: {lines} lines about a disc");
    assert!(lines > 1000, "{lines} lines about a disc");
    let cut: BTreeSet<String> = cut.into_iter().collect();
    assert!(cut.is_empty(), "nobody decided about {cut:?}");
}

/// The fields of mkvmerge and ffprobe that no plan, decision or check of the finished file reads, written out by hand.
/// The engine reads some of them for its tuning evidence, which no report and no replay has. The row `/**` keeps them
/// out of every report, and with it any other field; so one that is not here fails a test, and somebody decides whether
/// a plan, a decision or a check reads it. Then it needs a row of its own, or a replay goes by another file than the
/// engine did. Each line is a file, a place in it, and the fields there.
const UNREAD: &[(&str, &str, &str)] = &[
    ("header.json", "/", "programs stream_groups"),
    (
        "header.json", "/format/",
        "bit_rate filename format_long_name format_name nb_programs nb_stream_groups nb_streams probe_score size \
         start_time",
    ),
    // The title is the film's name, as `ffprobe` gives it.
    ("header.json", "/format/tags/", "creation_time encoder title"),
    ("header.json", "/chapters/*/", "end end_time start start_time time_base"),
    ("header.json", "/chapters/*/tags/", "title"),
    ("header.json", "/streams/*/", FFPROBE_STREAM),
    (
        "header.json", "/streams/*/disposition/",
        "captions clean_effects dependent descriptions dub karaoke lyrics metadata multilayer non_diegetic \
         still_image timed_thumbnails",
    ),
    ("header.json", "/streams/*/side_data_list/*/", FFPROBE_SIDE_DATA),
    (
        "mkvmerge.json", "/",
        "attachments errors file_name global_tags identification_format_version track_tags warnings",
    ),
    ("mkvmerge.json", "/container/", "recognized supported type"),
    (
        "mkvmerge.json", "/container/properties/",
        "container_type date_local date_utc is_providing_timestamps muxing_application segment_uid timestamp_scale \
         title writing_application",
    ),
    (
        "mkvmerge.json", "/tracks/*/properties/",
        "audio_bits_per_sample audio_sampling_frequency codec_id codec_private_data codec_private_length \
         content_encoding_algorithms default_duration display_dimensions display_unit enabled_track language_ietf \
         minimum_timestamp num_index_entries number packetizer pixel_dimensions uid",
    ),
    (
        "ffprobe-streams.json", "/format/",
        "bit_rate duration filename format_long_name format_name nb_programs nb_stream_groups nb_streams \
         probe_score size start_time",
    ),
    ("ffprobe-streams.json", "/format/tags/", "creation_time encoder title"),
    ("ffprobe-streams.json", "/streams/*/", FFPROBE_STREAM),
    (
        "ffprobe-streams.json", "/streams/*/disposition/",
        "attached_pic captions clean_effects comment default dependent descriptions dub forced hearing_impaired \
         karaoke lyrics metadata multilayer non_diegetic original still_image timed_thumbnails visual_impaired",
    ),
    ("ffprobe-streams.json", "/streams/*/side_data_list/*/", FFPROBE_SIDE_DATA),
    (
        "ffprobe-streams.json", "/streams/*/tags/",
        "BPS-eng DURATION-eng NUMBER_OF_BYTES-eng NUMBER_OF_FRAMES-eng SOURCE_ID-eng _STATISTICS_TAGS-eng \
         _STATISTICS_WRITING_APP-eng _STATISTICS_WRITING_DATE_UTC-eng",
    ),
];

/// The fields of a stream in `ffprobe`'s answers that `UNREAD` has, and those of the data beside a stream.
const FFPROBE_STREAM: &str = "\
    avg_frame_rate bit_rate bits_per_raw_sample bits_per_sample codec_long_name codec_tag codec_tag_string \
    display_aspect_ratio dmix_mode duration duration_ts extradata_size has_b_frames height initial_padding \
    level loro_cmixlev loro_surmixlev ltrt_cmixlev ltrt_surmixlev mime_codec_string r_frame_rate \
    sample_aspect_ratio sample_fmt sample_rate start_pts start_time time_base width";
const FFPROBE_SIDE_DATA: &str = "\
    bl_present_flag dv_bl_signal_compatibility_id dv_level dv_md_compression dv_profile dv_version_major \
    dv_version_minor el_present_flag rpu_present_flag side_data_type";

/// Whether `UNREAD` has the field; `path` begins with the name of its file.
fn is_known_unread(path: &str) -> bool {
    path.split_once(' ').is_some_and(|(file, path)| {
        UNREAD.iter().filter(|(own, ..)| *own == file).any(|(_, place, fields)| {
            path.strip_prefix(place).is_some_and(|field| fields.split_whitespace().any(|known| known == field))
        })
    })
}

/// The paths of a file's values that only the row `/**` matches, down to the last value, with `*` for a place in a
/// list. None for a table without that row.
fn unread_paths(file: &str, value: &Value) -> BTreeSet<String> {
    static OTHERS: LazyLock<Vec<Table>> = LazyLock::new(|| {
        let blanket = TABLES.iter().filter(|table| table.rows.iter().any(|(path, _)| *path == "/**"));
        blanket.map(|table| {
            let rows: Vec<_> = table.rows.iter().filter(|(path, _)| *path != "/**").copied().collect();
            Table { file: table.file, rows: rows.leak() }
        }).collect()
    });
    let mut paths = BTreeSet::new();
    let Some(others) = OTHERS.iter().find(|table| table.file == file) else { return paths };
    for path in without_ruling(others, value) {
        let steps: Vec<&str> = path.split('/').skip(1).collect();
        last_values(value, &steps, String::new(), &mut paths);
    }
    paths
}

/// The paths of the last values below `steps`.
fn last_values(value: &Value, steps: &[&str], path: String, paths: &mut BTreeSet<String>) {
    let below = |step: &str| format!("{path}/{step}");
    match (steps.split_first(), value) {
        (Some((_, steps)), Value::Array(list)) => {
            list.iter().for_each(|item| last_values(item, steps, below("*"), paths));
        }
        (Some((step, steps)), _) => {
            value.get(step).into_iter().for_each(|field| last_values(field, steps, below(step), paths));
        }
        (None, Value::Array(list)) if !list.is_empty() => {
            list.iter().for_each(|item| last_values(item, steps, below("*"), paths));
        }
        (None, Value::Object(fields)) if !fields.is_empty() => {
            fields.iter().for_each(|(key, field)| last_values(field, steps, below(key), paths));
        }
        (None, _) => {
            paths.insert(path);
        }
    }
}

/// The same for the stand-in jobs, whose files are always here.
#[test]
fn every_field_of_a_tool_that_no_row_names_is_known() {
    let mut unread: BTreeSet<String> = BTreeSet::new();
    for (name, bytes) in JOBS.iter().chain(REPLAYED.iter()).flat_map(|job| &job.files.files) {
        let Some((file, values)) = values_of(name, bytes) else { continue };
        unread.extend(values.iter().flat_map(|value| unread_paths(file, value)).map(|path| format!("{file} {path}")));
    }
    let new: Vec<&String> = unread.iter().filter(|path| !is_known_unread(path)).collect();
    assert!(new.is_empty(), "nobody decided about {new:#?}");
    // A field that is not in the list is seen, wherever it stands.
    let changed = json!({"streams": [{"index": 0, "zq": 1, "disposition": {"default": 1, "zq": 0}}], "zq": [{"a": 1}]});
    let changed = unread_paths("ffprobe-streams.json", &changed);
    let known = |path: &String| is_known_unread(&format!("ffprobe-streams.json {path}"));
    let (known, new): (Vec<&String>, Vec<&String>) = changed.iter().partition(|path| known(path));
    assert_eq!(known, ["/streams/*/disposition/default"]);
    assert_eq!(new, ["/streams/*/disposition/zq", "/streams/*/zq", "/zq/*/a"]);
    // `verify::verify_final` reads these of the remuxed file.
    for flag in ["flag_commentary", "flag_visual_impaired", "flag_hearing_impaired", "flag_original"] {
        let read = json!({"tracks": [{"id": 1, "properties": {flag: true}}]});
        assert_eq!(unread_paths("mkvmerge.json", &read), BTreeSet::new(), "{flag}");
    }
}

/// The folders below `folder` that an engine's job lies in. A hidden folder, such as git's own, is not searched.
fn job_folders(folder: &Path) -> Vec<PathBuf> {
    if ["state.json", "transitions.jsonl"].iter().all(|name| folder.join(name).is_file()) {
        return vec![folder.to_path_buf()];
    }
    let entries = fs::read_dir(folder).into_iter().flatten().filter_map(Result::ok);
    let shown = entries.filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'));
    shown.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir())).flat_map(|entry| job_folders(&entry.path()))
        .collect()
}

/// A path in which only the names of fields that lazymkv or a tool has stay: any other key could be a name.
fn masked(path: &str) -> String {
    static FIELDS: LazyLock<BTreeSet<&str>> = LazyLock::new(|| {
        let rows = TABLES.iter().flat_map(|table| table.rows).map(|(path, _)| *path);
        let unread = UNREAD.iter().flat_map(|(_, place, fields)| fields.split_whitespace().chain([*place]));
        rows.chain(unread).flat_map(|path| path.split('/')).collect()
    });
    let shown = |step| if FIELDS.contains(step) { step } else { "<key>" };
    path.split('/').map(shown).collect::<Vec<_>>().join("/")
}

#[test]
fn a_masked_path_keeps_only_the_names_of_fields() {
    assert_eq!(masked("/plan/titles/*/episodes"), "/plan/titles/*/episodes");
    assert_eq!(masked("/streams/*/disposition/forced"), "/streams/*/disposition/forced");
    assert_eq!(masked("/C:\\Zqfilms/Zq/zq name/ä/9"), "/<key>/<key>/<key>/<key>/<key>");
    // A name in small letters looks like a field.
    assert_eq!(masked("/plan/zqname/zq_film_2"), "/plan/<key>/<key>");
}

// ---------------------------------------------------------------------- the replay

/// The jobs that only the replay's tests need.
static REPLAYED: LazyLock<Vec<Job>> = LazyLock::new(|| {
    let runs: [fn() -> Job; 7] =
        [no_evidence, late_lookup, mapped_menu, foreign_film, half_a_film, counted, library_folder];
    std::thread::scope(|scope| {
        let threads = runs.map(|run| scope.spawn(run));
        threads.into_iter().map(|thread| thread.join().expect("a stand-in job")).collect()
    })
});

/// The film with two English subtitle tracks, without tuning evidence.
fn no_evidence() -> Job {
    let folders = Folders::make();
    let settings = json!({"keep_tuning_evidence": false});
    let h = film_harness(&folders, &["movie-direct-two-subs"], main_movie(), settings);
    let id = film_in(&h, "NeedsReview");
    common::file_with_both_subtitles(&h, &id);
    approve(&mut client(&h), &id, json!({}));
    ends(&h, &id, "Filed");
    folders.read(&h, "no-evidence", &id)
}

/// A film that was planned while TheDiscDB did not answer.
fn late_lookup() -> Job {
    let folders = Folders::make();
    let h = searched_harness(&folders, &["movie-direct-lookup-late"], json!({}));
    h.scan_waits_for_lookups(false);
    let id = film_in(&h, "Filed");
    folders.read(&h, "late-lookup", &id)
}

/// A film with a map of its disc's menu, which the engine reads when it decides.
fn mapped_menu() -> Job {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    let dir = h.job_dir(&format!("{}-1", h.fingerprint("movie-direct").to_ascii_lowercase()));
    h.on_spawn(&["mkv", "disc:0", "t00-00800"], move || {
        let meta: Value = serde_json::from_slice(&fs::read(dir.join("meta.json")).unwrap()).unwrap();
        let mut map: Value = serde_json::from_str(menu::FIXTURE).unwrap();
        map["disc"]["disc_id_sha1"] = meta["disc_id"].clone();
        fs::write(dir.join(menu::FILE_NAME), map.to_string()).unwrap();
    });
    let id = film_in(&h, "Filed");
    folders.read(&h, "mapped-menu", &id)
}

/// A film whose original language is not English. Only TMDb says so, and the disc has no sound in that language, so the
/// job is held.
fn foreign_film() -> Job {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    answer_anew(&h, &record_url(FILM), &foreign_record());
    let id = film_in(&h, "NeedsReview");
    folders.read(&h, "foreign-film", &id)
}

/// TMDb's record of the film as a German one.
fn foreign_record() -> Value {
    let mut record = film_record();
    record["original_language"] = json!("de");
    record
}

/// A disc with about two thirds of the film, by TMDb's running time, so the job is held.
fn half_a_film() -> Job {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    answer_anew(&h, &record_url(FILM), &long_record());
    let id = film_in(&h, "NeedsReview");
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    assert_eq!(decision.reviews, [ReviewReason::FilmTooShort]);
    folders.read(&h, "half-a-film", &id)
}

/// TMDb's record of the film with a running time of 2 h 59 min.
fn long_record() -> Value {
    let mut record = film_record();
    record["runtime"] = json!(179);
    record
}

/// A film whose tracks only the file's counts tell apart: two sound tracks of one format and different size, and a long
/// and a short subtitle track in German. No pass is due for them, so the decision reads the counts.
fn counted() -> Job {
    let folders = Folders::make();
    let settings = json!({"keep": {"commentaries": "keep", "subtitle_languages": "every"}});
    let h = film_harness(&folders, &["movie-direct-two-audio-alike"], main_movie(), settings);
    let german = |id: u32, more: Value| {
        let mut properties = json!({"language": "ger"});
        properties.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({"id": id, "type": "subtitles", "codec": "HDMV PGS", "properties": properties})
    };
    let with_german = |file: &str, tracks: [Value; 2]| {
        let mut ident = common::ident_of(&h.tools().join(file));
        ident["tracks"].as_array_mut().unwrap().extend(tracks);
        ident
    };
    let frames = |frames: &str| json!({"tag_number_of_frames": frames});
    let mut raw = with_german(common::RAW_HEADER, [german(3, frames("3000")), german(4, frames("60"))]);
    raw["tracks"][2]["properties"]["tag_number_of_bytes"] = json!("1900000000");
    let short = json!({"track_name": "German (Forced)", "forced_track": true});
    let made = with_german(common::PARTIAL_HEADER, [german(3, short), german(4, json!({"track_name": "German"}))]);
    common::write_header(&h, common::RAW_HEADER, &raw);
    common::write_header(&h, common::PARTIAL_HEADER, &made);
    // The rip's numbers, and the finished file's in its order, where the forced subtitles come first.
    let track = (1000, 4_000_000);
    let report = common::copy_report(&[track, track, (1000, 1_900_000_000), (3000, 4000), (60, 900)], &[0, 1, 2, 4, 3]);
    fs::write(h.tools().join("copy-report.txt"), report).unwrap();
    let mut scan = fs::read_to_string(h.tools().join("scan.txt")).unwrap();
    for stream in [3, 4] {
        for (field, text) in [
            ("1,6203", "Subtitles"), ("3,0", "ger"), ("4,0", "German"), ("5,0", "S_HDMV/PGS"), ("6,0", "PGS"),
            ("7,0", "HDMV PGS Subtitles"), ("22,0", "0"), ("33,0", "90"),
        ] {
            scan.push_str(&format!("SINFO:0,{stream},{field},\"{text}\"\n"));
        }
    }
    fs::write(h.tools().join("scan.txt"), scan).unwrap();
    let id = film_in(&h, "Filed");
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    let names: Vec<(u32, &str)> =
        decision.subtitles.kept.iter().map(|track| (track.stream, track.name.as_str())).collect();
    assert_eq!(names, [(4, "German (Forced)"), (3, "German")]);
    folders.read(&h, "counted", &id)
}

/// The folder that a person made for the film, in a spelling of its own.
const BY_HAND: &str = "Zqtmdb Night of Glass (2001) [Zqshelf 7]";

/// A film held for a folder of the library that looks like it, answered with that folder and filed there.
fn library_folder() -> Job {
    let folders = Folders::make();
    let h = film_harness(&folders, &[], main_movie(), json!({}));
    let by_hand = folders.home.join("Zq movies").join(BY_HAND);
    fs::create_dir(&by_hand).unwrap();
    let id = film_in(&h, "NeedsReview");
    let decision = h.record(&id).titles[0].decision.clone().unwrap();
    assert_eq!(decision.reviews, [ReviewReason::FolderFound]);
    approve(&mut client(&h), &id, json!({"folder": {"use": BY_HAND}}));
    ends(&h, &id, "Filed");
    assert!(by_hand.join(format!("{BY_HAND} - 1080p.mkv")).is_file());
    folders.read(&h, "library-folder", &id)
}

/// A stand-in job by its name.
fn job(name: &str) -> &'static Job {
    let more = REPLAYED.iter().filter(|job| job.name == name);
    more.chain(JOBS.iter().filter(|job| job.name == name)).next().unwrap_or_else(|| panic!("no job {name}"))
}

/// The full report of a job.
fn report_of(job: &Job) -> String {
    write(&full_report(&job.files, &job.pc, VERSION).unwrap().report)
}

/// The report without some of its parts, as a person deletes them.
fn without_parts(text: &str, gone: impl Fn(&str) -> bool) -> String {
    let mut report = read(text).unwrap();
    report.sections.retain(|section| !gone(&section.name));
    write(&report)
}

/// The report with another value in one place of one of its JSON parts.
fn with_value(text: &str, part: &str, at: &str, value: Value) -> String {
    let mut report = read(text).unwrap();
    let section = report.sections.iter_mut().find(|section| section.name == part).unwrap();
    let mut json: Value = serde_json::from_str(&section.text).unwrap();
    *json.pointer_mut(at).unwrap_or_else(|| panic!("{part} has no {at}")) = value;
    section.text = format!("{json:#}\n");
    write(&report)
}

/// TMDb as the replay meets it: with the answers that the harnesses give.
fn tmdb(film: Value) -> Arc<RecordedTransport> {
    let http = RecordedTransport::new();
    for (url, body) in [
        (record_url(FILM), film),
        (search_url(FILMS_NAME), film_search()),
        (record_url(SHOW), show_record()),
        (season_url(SHOW.id, 1), show_season()),
        (record_url(SHOWS_FILM), shows_film_record()),
        (search_url(SHOWS_NAME), show_search()),
        // The second disc of the show writes it so.
        (search_url(&SHOWS_NAME.to_uppercase()), show_search()),
    ] {
        http.answer(&url, 200, body.to_string().as_bytes());
    }
    Arc::new(http)
}

/// The TMDb that knows this job's film.
fn tmdb_for(job: &Job) -> Arc<RecordedTransport> {
    tmdb(match job.name {
        "foreign-film" => foreign_record(),
        "half-a-film" => long_record(),
        _ => film_record(),
    })
}

/// The PC of a maintainer: a folder that they work in and one for temporary files, both removed on drop. Its path and
/// its token hold `Zq`, so a command that shows one of them is found.
struct Desk {
    root: PathBuf,
}

/// What a command gave.
struct Ran {
    code: i32,
    out: String,
    err: String,
}

impl Desk {
    /// A desk with `report.txt` on it.
    fn with(text: &str) -> Desk {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("zq-desk-{}-{number}", std::process::id()));
        fs::create_dir_all(root.join("temp")).unwrap();
        fs::create_dir_all(root.join("work")).unwrap();
        fs::write(root.join("work/report.txt"), text).unwrap();
        Desk { root }
    }

    fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    /// Runs `lazymkv-dev report` in the folder; with a transport also with a token. Whatever it does, it shows neither
    /// the token nor the folder nor a title of TMDb's, and it leaves no temporary file.
    fn run(&self, words: &[&str], http: Option<&Arc<RecordedTransport>>) -> Ran {
        let mut ctx = Ctx::for_test(&self.work());
        ctx.env.insert("TMPDIR".to_string(), self.root.join("temp").display().to_string());
        if let Some(http) = http {
            ctx.env.insert("TMDB_TOKEN".to_string(), "Zqtoken0123456789".to_string());
            ctx.http = Some(http.clone());
        }
        let argv: Vec<String> = ["report"].iter().chain(words).map(|word| word.to_string()).collect();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = lazymkv_dev::dispatch(&ctx, &argv, &mut out, &mut err);
        let ran = Ran { code, out: String::from_utf8(out).unwrap(), err: String::from_utf8(err).unwrap() };
        for text in [&ran.out, &ran.err] {
            assert!(!holds_zq(text), "{words:?}: {:?}", lines_with_zq(text));
        }
        assert_eq!(fs::read_dir(self.root.join("temp")).unwrap().count(), 0, "{words:?} left a temporary file");
        ran
    }

    /// Everything on the desk.
    fn files(&self) -> BTreeSet<String> {
        common::files_under(&self.root)
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// Replays a report with TMDb's answers.
fn replay(text: &str, http: &Arc<RecordedTransport>) -> Ran {
    Desk::with(text).run(&["replay", "report.txt"], Some(http))
}

/// The last line of a replay that found no difference.
const SAME: &str = "The replay gives the same as the report.";
/// How the last line starts when something differs.
const DIFFERS: &str = "The replay differs from the report in";
/// The last line when there was less to compare.
const ONLY_THE_PLAN: &str =
    "The plan is the same as in the report. Nothing else was compared: the job has no decision.";
const ONE_AND_ONE: &str =
    "The plan and 1 decision are the same as in the report. 1 title has no decision to compare.";
const IDENTITY_ONLY: &str = "The plan's identity and 1 decision are the same as in the report. The rest of the plan \
                             was not compared: the job was planned with a lookup pending.";
/// What a replay says when TMDb cannot be asked.
const NO_TOKEN: &str =
    "No TMDB_TOKEN: the film or show cannot be looked up, so the plan will differ where TMDb decided.";

/// The lines of a replay that name a difference.
fn differences(out: &str) -> Vec<&str> {
    out.lines().filter(|line| line.starts_with("plan: ") || line.starts_with("decide ")).collect()
}

/// PR-R9: today's rules give the plan and the decision of the report, the list of facts included.
#[test]
fn a_filed_film_replays_the_same() {
    let names = [
        "filed", "tv", "tv-second", "copy", "two-subs", "no-evidence", "late-lookup", "foreign-film", "half-a-film",
        "counted",
    ];
    let wrong = all_of(&names, |name| {
        let job = job(name);
        let text = report_of(job);
        let http = tmdb_for(job);
        let ran = replay(&text, &http);
        // A title that nobody wants has no decision.
        let titles = job.json("state.json")["titles"].as_array().unwrap().clone();
        let keys = titles.iter().map(|title| title["key"].as_str().unwrap().to_string());
        let undecided = keys.filter(|key| job.json(&format!("{key}/decide.json")).is_null());
        let undecided: Vec<String> =
            undecided.map(|key| format!("not compared: title {key} has no decide.json")).collect();
        let left = ran.out.lines().filter(|line| line.starts_with("not compared") || line.contains("cannot be"));
        // The last line says all is the same only when all was compared.
        let last = match (*name, undecided.len(), titles.len() - undecided.len()) {
            ("late-lookup", ..) => IDENTITY_ONLY.to_string(),
            (_, 0, _) => SAME.to_string(),
            (_, 1, 1) => ONE_AND_ONE.to_string(),
            (_, 1, decisions) => ONE_AND_ONE.replace("1 decision", &format!("{decisions} decisions")),
            other => panic!("{other:?}"),
        };
        let same = ran.out.lines().last() == Some(&last) && left.eq(undecided.iter().map(String::as_str));
        let too_few = undecided.len() == titles.len();
        if ran.code != 0 || !same || too_few || !ran.err.is_empty() || !http.unrecorded().is_empty() {
            return vec![format!("{name}: {} {}{} {:?}", ran.code, ran.out, ran.err, http.unrecorded())];
        }
        Vec::new()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // The film that was planned without TheDiscDB's answer was planned again, so only its identity is compared.
    let late = replay(&report_of(job("late-lookup")), &tmdb(film_record())).out;
    assert!(late.contains("the job was planned with a lookup pending: only the plan's identity is compared"), "{late}");
}

/// The list of facts and every other part of a decision are compared, and the plan too: another value in the report is
/// a difference.
#[test]
fn a_replay_compares_the_facts_the_decision_and_the_plan() {
    let text = report_of(job("two-subs"));
    let decide = "t00-00800/decide.json";
    for (part, at, value, line) in [
        (decide, "/decision/facts/event_streams/0", json!(99), "decide t00-00800: /decision/facts/event_streams/0: 99"),
        (decide, "/decision/facts/text_streams/0", json!(99), "decide t00-00800: /decision/facts/text_streams/0: 99"),
        (decide, "/decision/decision/disposition", json!("odd"), "decide t00-00800: /decision/decision/disposition: "),
        (decide, "/reviews", json!([]), "decide t00-00800: /reviews/0: "),
        ("engine/state.json", "/plan/title_confidence", json!(0.1), "plan: /title_confidence: 0.1 != "),
    ] {
        let ran = replay(&with_value(&text, part, at, value), &tmdb(film_record()));
        let found = differences(&ran.out);
        assert!(ran.code == 1 && found.len() == 1 && found[0].starts_with(line), "{at}: {} {}", ran.code, ran.out);
        assert!(ran.out.ends_with("The replay differs from the report in 1 place.\n"), "{}", ran.out);
    }
}

/// Every stand-in job, and what a replay of its report gives. Those that end before a plan have nothing to compare.
#[test]
fn what_a_replay_gives_for_each_stand_in_job() {
    let expected = [
        ("filed", 0, SAME),
        ("two-subs", 0, SAME),
        // Each of these has a title that nobody wanted.
        ("tv", 0, "The plan and 3 decisions are the same as in the report. 1 title has no decision to compare."),
        ("tv-second", 0, "The plan and 3 decisions are the same as in the report. 1 title has no decision to compare."),
        ("copy", 0, ONE_AND_ONE),
        ("no-evidence", 0, SAME),
        ("late-lookup", 0, IDENTITY_ONLY),
        ("foreign-film", 0, SAME),
        ("half-a-film", 0, SAME),
        ("mapped-menu", 0, SAME),
        ("counted", 0, SAME),
        // The folder is answered for, and its name is cut on both sides.
        ("library-folder", 0, SAME),
        // The library's file is moved aside, so the rules decide without it.
        ("replaced", 0, SAME),
        // No extra is decided.
        ("extras", 0, "The plan and 1 decision are the same as in the report. 3 titles have no decision to compare."),
        // These met the library, which is in no report.
        ("collision", 1, DIFFERS),
        ("discarded", 1, DIFFERS),
        // These have a plan and no decision.
        ("unread-library", 0, ONLY_THE_PLAN),
        ("no-rip", 0, ONLY_THE_PLAN),
        // This one was decided before its remux failed.
        ("no-remux", 0, SAME),
        // These have no plan.
        ("no-scan", 2, "This report has no plan: the job did not get that far."),
        ("no-fingerprint", 2, "This report has no scan: the job failed before it."),
        ("no-tools", 2, "This report has no scan: the job failed before it."),
    ];
    let jobs: Vec<&Job> = JOBS.iter().chain(REPLAYED.iter()).collect();
    let wrong = all_of(&jobs, |job| {
        let (_, code, end) = expected.iter().find(|(name, ..)| *name == job.name).expect("a row for the job");
        let ran = replay(&report_of(job), &tmdb_for(job));
        let last = ran.out.lines().chain(ran.err.lines()).last().unwrap_or_default();
        let ends = last == *end || (*code == 2 && last.ends_with(end)) || (*end == DIFFERS && last.starts_with(end));
        // Every field of a plan and a decision has its ruling. The words are those of the command's own test.
        let all_ruled = !ran.out.contains("no ruling for a report");
        if ran.code == *code && ends && all_ruled { Vec::new() } else {
            vec![format!("{}: {}\n{}{}", job.name, ran.code, ran.out, ran.err)]
        }
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// FM-11: a job whose rip `mkvmerge` still checked has that header in its report, and it is decided again from it.
#[test]
fn a_job_from_before_ffprobe_checked_the_rip_replays_the_same() {
    let job = job("two-subs");
    let old = include_str!("old-job/mkvmerge.json");
    let mut files = job.files.files.clone();
    files.retain(|(name, _)| !name.starts_with("t00-00800/header.json"));
    files.push(("t00-00800/mkvmerge.json".to_string(), old.as_bytes().to_vec()));
    let made = full_report(&JobFiles { files, unreadable: Vec::new() }, &job.pc, VERSION).unwrap();
    assert_eq!(made.left_out, Vec::<String>::new());
    let ran = replay(&write(&made.report), &tmdb_for(job));
    assert_eq!((ran.code, ran.out.lines().last()), (0, Some(SAME)), "{}{}", ran.out, ran.err);
}

/// The replay's line for a title whose `part` is not in the report.
fn cannot_be_decided(t: &str, part: &str) -> String {
    let lacking = match part {
        "header.json" => format!("neither {t}/header.json nor {t}/mkvmerge.json is here"),
        _ => format!("{t}/{part} is not here"),
    };
    format!("{t} cannot be decided again: {lacking}.\n")
}

/// A title that the engine decided and the replay cannot decide is no success, whatever else is the same: today's code
/// may be what no longer reads the report.
#[test]
fn a_title_that_cannot_be_decided_again_is_never_the_same() {
    let film = "The plan is the same as in the report. 1 title could not be decided again.";
    let last = |ran: &Ran| ran.out.lines().last().unwrap_or_default().to_string();
    let (t, text) = ("t00-00800", report_of(job("two-subs")));
    for part in ["header.json", "rip-summary.json", "decide.json"] {
        let ran = replay(&without_parts(&text, |name| name == format!("{t}/{part}")), &tmdb(film_record()));
        assert_eq!((ran.code, last(&ran).as_str()), (1, film), "{part}: {}{}", ran.out, ran.err);
        assert!(ran.out.contains(&cannot_be_decided(t, part)), "{}", ran.out);
    }
    // A recorded part that today's code does not read.
    for (part, value) in [("/audio", json!("changed")), ("/subtitles", json!(["changed"]))] {
        let ran = replay(&with_value(&text, &format!("{t}/decide.json"), part, value), &tmdb(film_record()));
        assert_eq!((ran.code, last(&ran).as_str()), (1, film), "{part}: {}{}", ran.out, ran.err);
        let why = format!("{t} cannot be decided again: {t}/decide.json: {part}: ");
        assert!(ran.out.lines().any(|line| line.starts_with(&why)), "{}", ran.out);
        assert!(!ran.out.contains(SAME), "{}", ran.out);
    }
    // The other titles are still compared, and a difference is still counted. The disc has three episodes, and a title
    // that nobody wanted.
    let text = report_of(job("tv"));
    let broken = with_value(&text, "t00-00801/decide.json", "/audio", json!("changed"));
    let ran = replay(&broken, &tmdb(film_record()));
    let rest = "1 title has no decision to compare. 1 title could not be decided again.";
    let two = format!("The plan and 2 decisions are the same as in the report. {rest}");
    assert_eq!((ran.code, last(&ran)), (1, two), "{}{}", ran.out, ran.err);
    let changed = with_value(&broken, "engine/state.json", "/plan/title_confidence", json!(0.123));
    let ran = replay(&changed, &tmdb(film_record()));
    let both = format!("The replay differs from the report in 1 place. {rest}");
    assert_eq!((ran.code, last(&ran)), (1, both), "{}{}", ran.out, ran.err);
}

/// PR-R9: the engine may not have known how many episodes the season has, and the report does not say.
#[test]
fn a_difference_in_a_session_names_the_count_of_episodes() {
    let line = "The report does not say whether the engine knew how many episodes the season has. The replay took \
                TMDb's number, so a difference in the session can come from there.";
    let says = |ran: &Ran| ran.out.lines().any(|said| said == line);
    let text = report_of(job("tv-second"));
    assert!(!says(&replay(&text, &tmdb(film_record()))));
    let closed = with_value(&text, "engine/state.json", "/plan/session/closed", json!(false));
    let ran = replay(&closed, &tmdb(film_record()));
    assert!(ran.code == 1 && says(&ran), "{}", ran.out);
    let other = with_value(&text, "engine/state.json", "/plan/title_confidence", json!(0.123));
    let ran = replay(&other, &tmdb(film_record()));
    assert!(ran.code == 1 && !says(&ran), "{}", ran.out);
}

/// Neither the library nor the map of the disc's menu is in a report, so a replay names them (PR-R9).
#[test]
fn a_job_that_met_the_library_or_a_menu_map_says_so() {
    let library = "The engine found something in the library for this job";
    let map = "The engine read a map of the disc's menu for this job";
    let never = "What the library held and the map of the disc's menu are in no report. Names, paths, typed names and \
                 what a sentence quotes are cut on both sides, so they are not compared.";
    for (name, met_library, had_map) in [
        ("filed", false, false),
        ("collision", true, false),
        ("replaced", true, false),
        ("library-folder", true, false),
        ("mapped-menu", false, true),
    ] {
        let out = replay(&report_of(job(name)), &tmdb(film_record())).out;
        assert!(out.contains(never), "{name}: {out}");
        assert_eq!((out.contains(library), out.contains(map)), (met_library, had_map), "{name}: {out}");
    }
    let out = replay(&report_of(job("collision")), &tmdb(film_record())).out;
    let reason = ReviewReason::PathCollision.as_str();
    assert!(differences(&out).iter().any(|line| line.contains("/reviews/") && line.contains(reason)), "{out}");
}

/// LF-R22: no form of a report holds the name of a folder of the library. The answer has it, and so has folder.json,
/// which stays out whole.
#[test]
fn the_name_of_a_library_folder_is_in_no_report() {
    let job = job("library-folder");
    assert_eq!(job.json("folder.json")["using"], BY_HAND);
    assert_eq!(job.json("review.json")["overrides"]["folder"]["use"], BY_HAND);
    let small = write(&small_report(&job.files, &job.pc, VERSION).unwrap().report);
    let full = report_of(job);
    for text in [&small, &full] {
        assert!(!holds_zq(text) && !text.contains("shelf 7"), "{:?}", lines_with_zq(text));
    }
    assert!(full.lines().any(|line| line.contains("the names of folders in the library")), "{full}");
    assert!(!read(&full).unwrap().sections.iter().any(|part| part.name.ends_with("folder.json")));
}

/// A rule that decides otherwise shows: here the job's threshold is above every confidence.
#[test]
fn a_changed_rule_is_seen() {
    let text = with_value(&report_of(job("filed")), "engine/settings.json", "/auto_threshold", json!(1.0));
    let ran = replay(&text, &tmdb(film_record()));
    assert_eq!((ran.code, ran.err.as_str()), (1, ""), "{}", ran.out);
    let line = "decide t00-00800: /decision/decision/disposition: ";
    assert!(differences(&ran.out).iter().any(|found| found.starts_with(line)), "{}", ran.out);
}

#[test]
fn without_a_token_the_replay_says_what_it_cannot_compare() {
    // The transport is there, but no token: nothing may be sent.
    let http = tmdb(film_record());
    let desk = Desk::with(&report_of(job("filed")));
    let mut ctx = Ctx::for_test(&desk.work());
    ctx.http = Some(http.clone());
    ctx.env.insert("TMDB_TOKEN".to_string(), String::new());
    let words = ["report", "replay", "report.txt"].map(str::to_string);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(&ctx, &words, &mut out, &mut err);
    let out = String::from_utf8(out).unwrap();
    assert_eq!((code, err.len()), (1, 0), "{out}");
    assert!(out.lines().any(|line| line == NO_TOKEN), "{out}");
    assert!(!differences(&out).is_empty(), "{out}");
    assert_eq!(http.requests(), Vec::new());
}

/// A lookup that fails is as good as none, and the reason holds no token.
#[test]
fn a_replay_says_why_tmdb_could_not_be_asked() {
    let http = Arc::new(RecordedTransport::new());
    http.answer(&record_url(FILM), 401, b"{}");
    let ran = replay(&report_of(job("filed")), &http);
    assert_eq!((ran.code, ran.err.as_str()), (1, ""), "{}", ran.out);
    assert!(ran.out.contains("TMDb could not be asked again (") && ran.out.contains("401"), "{}", ran.out);
    assert!(!ran.out.contains(NO_TOKEN), "{}", ran.out);
    // Without the season's list of episodes the show's record is not taken either.
    for (status, why) in [(503, "(season 1: HTTP 503)"), (404, "(it no longer has season 1)")] {
        let http = Arc::new(RecordedTransport::new());
        http.answer(&record_url(SHOW), 200, show_record().to_string().as_bytes());
        http.answer(&season_url(SHOW.id, 1), status, b"{}");
        let ran = replay(&report_of(job("tv")), &http);
        assert!(ran.code == 1 && ran.out.contains(why), "{} {}{}", ran.code, ran.out, ran.err);
    }
}

/// Review Focus 4: a job that ended at its first step has three parts.
#[test]
fn an_early_failure_is_opened_and_not_replayed() {
    let text = report_of(job("no-tools"));
    let no_scan = "This report has no scan: the job failed before it.";
    let desk = Desk::with(&text);
    let opened = desk.run(&["open", "report.txt", "--out", "opened"], None);
    assert_eq!((opened.code, opened.err.as_str()), (0, ""));
    assert!(opened.out.contains(no_scan), "{}", opened.out);
    assert!(desk.files().iter().any(|file| file.ends_with("/engine/state.json")), "{:?}", desk.files());
    let before = desk.files();
    for words in [&["replay", "report.txt"][..], &["replay", "report.txt", "--out", "again"]] {
        let ran = desk.run(words, Some(&tmdb(film_record())));
        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{}", ran.err);
        assert_eq!(ran.err, format!("lazymkv-dev report: error: {no_scan}\n"));
    }
    assert_eq!(desk.files(), before);
}

#[test]
fn a_small_report_cannot_be_replayed() {
    let job = job("filed");
    let desk = Desk::with(&write(&small_report(&job.files, &job.pc, VERSION).unwrap().report));
    let small = "lazymkv-dev report: error: This is a small report: it holds no files of the job, so there is nothing \
                 to open or to replay.\n";
    for words in [&["replay", "report.txt"][..], &["open", "report.txt", "--out", "opened"]] {
        let ran = desk.run(words, Some(&tmdb(film_record())));
        assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (2, "", small));
    }
    assert_eq!(desk.files().len(), 1);
}

/// Review Focus 5: a person can delete any part. The report still opens, and it says what is gone.
#[test]
fn a_report_with_a_section_deleted_says_what_it_lacks() {
    let text = report_of(job("two-subs"));
    let t = "t00-00800";
    let answered = report_of(job("tv"));
    let says_of = |whole: &str, gone: &str, code: i32, line: &str| {
        let text = without_parts(whole, |name| name.starts_with(gone));
        let desk = Desk::with(&text);
        let opened = desk.run(&["open", "report.txt", "--out", "opened"], None);
        assert!(opened.code == 0 && opened.out.contains(line), "{gone}: {} {}{}", opened.code, opened.out, opened.err);
        let ran = desk.run(&["replay", "report.txt"], Some(&tmdb(film_record())));
        let shown = if code == 2 { &ran.err } else { &ran.out };
        assert!(ran.code == code && shown.contains(line), "{gone}: {} {}{}", ran.code, ran.out, ran.err);
    };
    let says = |gone: &str, code: i32, line: &str| says_of(&text, gone, code, line);
    // Without these there is no plan to make or to compare.
    says("scan.txt", 2, "This report has no scan: it was left out or deleted.");
    says("engine/state.json", 2, "This report has no engine/state.json, so there is no plan to compare with.");
    // Without these the rules have less to go by.
    // The job's settings answer the questions on what to keep, and only a decision by those names the tracks in doubt.
    let defaults = "engine/settings.json is not here: the replay takes lazymkv's defaults, in which no question on what \
                    to keep is answered.";
    says("engine/settings.json", 1, defaults);
    let line = "engine/review.json is not here: the answers of the review are missing.";
    says_of(&answered, "engine/review.json", 1, line);
    says("lookup-status.txt", 1, "lookup-status.txt is not here: nothing says which lookups were made.");
    says("thediscdb-hash.json", 1, "thediscdb-hash.json is not here: TheDiscDB's answer is missing.");
    let used = |part: &str| format!("{t}/{part} is not here: the decision used it.");
    says_of(&report_of(job("no-remux")), &format!("{t}/streamhash.txt"), 1, &used("streamhash.txt"));
    // All that was due was measured here, which is what a replay takes without this file. So only the line says it.
    says(&format!("{t}/passes.json"), 0, &used("passes.json"));
    says(&format!("{t}/ffprobe-streams.json"), 1, &used("ffprobe-streams.json"));
    says(&format!("{t}/subs/"), 1, &used("subs/index.json"));
    // A title without these cannot be decided again; the plan is still compared.
    for part in ["header.json", "rip-summary.json", "decide.json"] {
        says(&format!("{t}/{part}"), 1, cannot_be_decided(t, part).trim_end());
    }
    // A list of packets with a line that a hand has changed is no list any more, and the report still opens.
    let mut changed = read(&text).unwrap();
    let packets = changed.sections.iter_mut().find(|part| part.name.ends_with("/sub-1.packets.txt")).unwrap();
    packets.text += "1 2\n";
    let desk = Desk::with(&write(&changed));
    let opened = desk.run(&["open", "report.txt", "--out", "opened"], None);
    let line = used("subs/sub-1.packets.json");
    assert!(opened.code == 0 && opened.out.contains(&line), "{} {}{}", opened.code, opened.out, opened.err);
    assert!(desk.files().iter().any(|file| file.ends_with("/subs/sub-1.packets.txt")), "{:?}", desk.files());
    // A whole report lacks nothing.
    for text in [&text, &answered] {
        let whole = Desk::with(text).run(&["open", "report.txt", "--out", "opened"], None);
        assert!(whole.out.ends_with("It has all that a replay needs.\n"), "{}", whole.out);
    }
}

/// A browser or an editor can change the line ends and add a mark at the start.
#[test]
fn a_report_with_windows_line_ends_replays_the_same() {
    let text = format!("\u{feff}{}", report_of(job("two-subs")).replace('\n', "\r\n"));
    let ran = replay(&text, &tmdb(film_record()));
    assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{}", ran.out);
}

/// PR-R13: an opened report is the job's folder again, but for the engine's own files, which lie in `engine/`, and the
/// packets are JSON again.
#[test]
fn an_opened_report_is_the_folder_of_the_job() {
    let job = job("two-subs");
    let text = report_of(job);
    let desk = Desk::with(&text);
    let ran = desk.run(&["open", "report.txt", "--out", "opened"], None);
    assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{}", ran.out);
    let id = job.json("state.json")["id"].as_str().unwrap().to_string();
    assert!(ran.out.starts_with(&format!("Opened in opened/{id}: ")), "{}", ran.out);
    let opened = desk.work().join("opened");
    let parts = read(&text).unwrap().sections;
    let names: BTreeSet<String> =
        parts.iter().map(|part| format!("{id}/{}", part.name.replace(".packets.txt", ".packets.json"))).collect();
    assert_eq!(common::files_under(&opened), names);
    assert!(!opened.join(&id).join("state.json").exists());
    let mut packets = 0;
    for Section { name, text } in &parts {
        let Some(stream) = name.strip_suffix(".packets.txt") else {
            assert_eq!(&fs::read_to_string(opened.join(&id).join(name)).unwrap(), text, "{name}");
            continue;
        };
        let json = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).unwrap()["packets"].clone();
        let (_, own) = job.files.files.iter().find(|(file, _)| *file == format!("{stream}.packets.json")).unwrap();
        let back = json(&fs::read(opened.join(&id).join(format!("{stream}.packets.json"))).unwrap());
        let times = |packets: &Value| packets.as_array().unwrap().iter().map(|packet| packet["pts_time"].clone())
            .collect::<Vec<_>>();
        assert_eq!(times(&back), times(&json(own)), "{name}");
        packets += 1;
    }
    assert!(packets >= 2, "{packets}");
}

/// A report with these parts, as a hand can write it.
fn hand_made(names: &[&str]) -> String {
    let parts: String = names.iter().map(|name| format!("===== {name} =====\n1 2 3\n")).collect();
    format!("lazymkv report v1 (full)\n{parts}===== end =====\n")
}

/// A job's ID, as the engine makes them.
const JOB_ID: &str = "0123456789abcdef0123456789abcdef-1";

/// `open` and `replay` write only what they checked before: no name leaves the folder, and none is refused on one
/// system and written on another. `cmd::report` has the test of each reason.
#[test]
fn open_writes_only_inside_its_folder() {
    let state = |id: &str| {
        let state = json!({"id": id, "plan": {}, "titles": []}).to_string();
        hand_made(&["scan.txt", "engine/state.json"]).replace("json =====\n1 2 3", &format!("json =====\n{state}"))
    };
    let mut texts: Vec<String> = Vec::new();
    // What `read` refuses.
    let unread = ["../x", "a/../x", "./x", "/x", "x/", "C:x", "a\\b", "a//b", "a b", "é", "", "C:/x", "//nas/x", ".."];
    texts.extend(unread.iter().map(|name| hand_made(&["scan.txt", name])));
    // What Windows cannot hold.
    let windows = ["NUL", "con", "CON.txt", "a/Aux.tar.gz", "com1", "LPT9.x", "prn/x", "a.", "t00-x./rip.txt", "..."];
    texts.extend(windows.iter().map(|name| hand_made(&["scan.txt", name])));
    // Two names for one file, and a file that would have to be a folder.
    let pairs = [
        ["scan.txt", "scan.txt"], ["scan.txt", "SCAN.TXT"], ["t00-a/rip.txt", "t00-A/rip.txt"],
        ["t00-a/rip.txt", "t00-A/extract.txt"], ["t00-a", "t00-a/rip.txt"],
        ["t00-a/subs/sub-1.packets.txt", "t00-a/subs/sub-1.packets.json"],
    ];
    texts.extend(pairs.iter().map(|names| hand_made(names)));
    // The mark of the engine's own folder (PR-R13).
    texts.extend(["state.json", "State.JSON"].iter().map(|name| hand_made(&["scan.txt", name])));
    texts.push(hand_made(&["scan.txt", &format!("t00-{}/rip.txt", "a".repeat(300))]));
    // The folder has the job's ID as its name, and only the engine makes one.
    let ids = [
        "../x", "/x", "C:x", "a/b", "a\\b", "..", ".", "", "NUL", "x.", "x ", ".git", "job", "0123-1",
        "0123456789ABCDEF0123456789ABCDEF-1", "0123456789abcdef0123456789abcdef-0",
    ];
    texts.extend(ids.iter().map(|id| state(id)));
    for text in &texts {
        is_refused(text, "");
    }
    let desk = Desk::with(&state(JOB_ID));
    let ran = desk.run(&["open", "report.txt", "--out", "opened"], None);
    assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{}", ran.out);
    assert_eq!(common::files_under(&desk.work().join("opened")).len(), 2);
}

/// `open` and `replay` refuse the report, with this in the message, before they write anything.
fn is_refused(text: &str, why: &str) {
    let desk = Desk::with(text);
    for words in [&["open", "report.txt", "--out", "opened"][..], &["replay", "report.txt", "--out", "opened"]] {
        let ran = desk.run(words, None);
        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{text}{}", ran.err);
        assert!(ran.err.starts_with("lazymkv-dev report: error: ") && ran.err.contains(why), "{text}{}", ran.err);
        assert_eq!(desk.files().len(), 1, "{text}{:?}", desk.files());
        assert!(!desk.work().join("opened").exists(), "{text}");
    }
}

/// A folder can hold orders for the programs that look into it: git runs what `core.fsmonitor` of a `.git/config`
/// names, and many shells ask git at each prompt. So only a part that lazymkv writes itself becomes a file.
#[test]
fn a_part_that_no_report_has_is_refused() {
    let git = [".git/HEAD", ".git/config", ".git/objects/x", ".git/refs/x"];
    let bare = ["HEAD", "config", "objects/x", "refs/x"];
    is_refused(&hand_made(&git), "`.git/HEAD`");
    is_refused(&hand_made(&bare), "`HEAD`");
    let editors = [".vscode/tasks.json", ".envrc", "CLAUDE.md", ".claude/settings.json", ".hidden", "Makefile"];
    // These are near to names that a report has. `tmdb.json` and `job.log` stay out of every report.
    let near = [
        "console.txt", "scan.txt.bak", "engine/scan.txt", "engine/x", "settings.json", "review.json", "tmdb.json",
        "job.log", "nav/x", "t0-a/rip.txt", "t00-a/x", "t00-a/subs/sub-1.packets.json", "t00-a/subs/x.packets.txt",
        "t00-a/audio-levels-20ms-1/streamhash.txt", "x.exit.json", "t00-a/.git/config",
    ];
    for name in git.iter().chain(&bare).chain(&editors).chain(&near) {
        is_refused(&hand_made(&["scan.txt", name]), &format!("`{name}`"));
    }
}

/// Every part of the stand-in jobs' reports is one that lazymkv writes, so no such report is refused.
#[test]
fn every_part_of_a_whole_report_is_taken() {
    for job in JOBS.iter().chain(REPLAYED.iter()) {
        let text = report_of(job);
        let desk = Desk::with(&text);
        let ran = desk.run(&["open", "report.txt", "--out", "opened"], None);
        assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{}: {}", job.name, ran.out);
        let parts = read(&text).unwrap().sections.len();
        assert_eq!(common::files_under(&desk.work().join("opened")).len(), parts, "{}", job.name);
    }
}

/// A report can come from anyone, and what a terminal reads as an order stands in it like any other text.
#[test]
fn no_control_character_of_a_report_reaches_the_terminal() {
    let evil = "\u{1b}]0;x\u{7}\u{9b}2J\r\n\u{202e}";
    let (t, text) = ("t00-00800", report_of(job("two-subs")));
    let reports = [
        with_value(&text, "engine/state.json", "/titles/0/key", json!(evil)),
        with_value(&text, &format!("{t}/decide.json"), "/subtitles", json!({"reading": evil, "streams": evil})),
        with_value(&text, "engine/settings.json", "/auto_threshold", json!(evil)),
        with_value(&text, "engine/state.json", "/id", json!(evil)),
        with_value(&text, &format!("{t}/decide.json"), "/decision/decision/disposition", json!(evil)),
    ];
    let mut shown = 0;
    for text in &reports {
        let desk = Desk::with(text);
        for words in [&["open", "report.txt", "--out", "opened"][..], &["replay", "report.txt"]] {
            let ran = desk.run(words, Some(&tmdb(film_record())));
            let said = format!("{}{}", ran.out, ran.err);
            let odd = |c: char| (c.is_control() && c != '\n') || c == '\u{202e}';
            assert!(!said.contains(odd), "{words:?}: {said:?}");
            shown += usize::from(said.contains("\\u{1b}") || said.contains("\\u001b"));
        }
    }
    assert!(shown >= 4, "{shown}");
}

/// The number of lookups comes from the file, and each is a request with the maintainer's token.
#[test]
fn a_report_that_asks_for_too_many_lookups_is_refused() {
    let queries: Vec<String> = (0..200).map(|number| format!("query {number}")).collect();
    let text = with_value(&report_of(job("late-lookup")), "tmdb-search.json", "/queries", json!(queries));
    let seasons: String = (1..=200).map(|season| format!("season-{season} 200\n")).collect();
    let mut shows = read(&report_of(job("tv"))).unwrap();
    shows.sections.iter_mut().find(|part| part.name == "lookup-status.txt").unwrap().text += &seasons;
    for text in [text, write(&shows)] {
        let http = tmdb(film_record());
        let ran = replay(&text, &http);
        assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{}", ran.err);
        assert!(ran.err.contains("lookups at TMDb") && ran.err.contains("at most 100"), "{}", ran.err);
        assert_eq!(http.requests(), Vec::new());
    }
}

/// `Desk::run` looks for the temporary folder after each run. Here the plan is refused once the folder is made.
#[test]
fn a_replay_that_fails_leaves_no_temporary_folder() {
    let mut report = read(&report_of(job("tv"))).unwrap();
    report.sections.iter_mut().find(|part| part.name == "engine/review.json").unwrap().text = "{\n".to_string();
    let ran = replay(&write(&report), &tmdb(film_record()));
    assert_eq!(ran.code, 2, "{}", ran.out);
    assert!(ran.err.contains("/engine/review.json: "), "{}", ran.err);
}

#[test]
fn a_folder_that_is_not_empty_is_refused() {
    let text = report_of(job("filed"));
    for verb in ["open", "replay"] {
        let desk = Desk::with(&text);
        fs::create_dir_all(desk.work().join("full/x")).unwrap();
        for (folder, fault) in [("full", "the folder is not empty"), ("report.txt", "it is not a folder")] {
            let ran = desk.run(&[verb, "report.txt", "--out", folder], Some(&tmdb(film_record())));
            assert_eq!((ran.code, ran.out.as_str()), (2, ""), "{verb}");
            assert_eq!(ran.err, format!("lazymkv-dev report: error: {folder}: {fault}.\n"));
        }
        assert_eq!(desk.files().len(), 1);
        // An empty folder and a new one, also one in another new one, are taken.
        fs::create_dir(desk.work().join("empty")).unwrap();
        for folder in ["empty", "new", "newer/one"] {
            let ran = desk.run(&[verb, "report.txt", "--out", folder], Some(&tmdb(film_record())));
            assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{verb} {folder}: {}", ran.out);
            assert_eq!(fs::read_dir(desk.work().join(folder)).unwrap().count(), 1);
        }
    }
}

#[test]
fn a_file_that_is_no_report_is_refused() {
    let desk = Desk::with("hello\n");
    fs::write(desk.work().join("bytes.txt"), [0xff, 0xfe, 0x00]).unwrap();
    for (file, fault) in [
        ("report.txt", "report.txt: This file is not a lazymkv report."),
        ("bytes.txt", "bytes.txt: it is not UTF-8 text."),
        ("absent.txt", "[Errno 2] No such file or directory: 'absent.txt'"),
    ] {
        for words in [&["replay", file][..], &["open", file, "--out", "opened"]] {
            let ran = desk.run(words, None);
            assert_eq!((ran.code, ran.out.as_str()), (2, ""));
            assert_eq!(ran.err, format!("lazymkv-dev report: error: {fault}\n"));
        }
    }
    assert_eq!(desk.files().len(), 2);
}

/// A replay in a folder of its own leaves what it worked with, and nothing else on the desk.
#[test]
fn a_replay_with_a_folder_keeps_it() {
    let job = job("tv");
    let desk = Desk::with(&report_of(job));
    let ran = desk.run(&["replay", "report.txt", "--out", "opened"], Some(&tmdb(film_record())));
    assert_eq!((ran.code, ran.err.as_str()), (0, ""), "{}", ran.out);
    let id = job.json("state.json")["id"].as_str().unwrap().to_string();
    let files = desk.files();
    for name in ["tmdb.json", "tmdb-record.json", "tmdb-search.json", "engine/state.json"] {
        assert!(files.contains(&format!("work/opened/{id}/{name}")), "{name}: {files:?}");
    }
    assert!(files.iter().all(|file| *file == "work/report.txt" || file.starts_with("work/opened/")), "{files:?}");
}

/// PR-R9: the replay plans with the files that the engine's `replay_options` finds in the job's own folder. The words
/// that the engine gives to `lazymkvctl plan` are made from those options and nothing else.
#[test]
fn a_replay_plans_with_the_files_that_the_engine_plans_with() {
    let mut compared = BTreeSet::new();
    for job in JOBS.iter().chain(REPLAYED.iter()) {
        let desk = Desk::with(&report_of(job));
        let ran = desk.run(&["replay", "report.txt", "--out", "opened"], Some(&tmdb_for(job)));
        if ran.code == 2 {
            continue;
        }
        let id = job.json("state.json")["id"].as_str().unwrap().to_string();
        let own = lazymkv_dev::cmd::report::replay_options(&Ctx::for_test(&desk.work().join("opened")), &id);
        let has_answers = own.overrides.is_some();
        let own = [
            ("--settings", own.settings), ("--tmdb-search", own.tmdb_search), ("--tmdb-record", own.tmdb_record),
            ("--remembered", own.remembered), ("--overrides", own.overrides),
            // The engine gives this one only beside the answers, and the plan does not read it without them.
            ("--again", own.again.filter(|_| has_answers)), ("--sessions", own.sessions), ("--planned", own.planned),
        ];
        let own: BTreeMap<&str, String> = own.into_iter().filter_map(|(flag, path)| {
            let path = path?;
            let parts: Vec<String> = path.iter().map(|part| part.to_string_lossy().into_owned()).collect();
            Some((flag, parts.join("/")))
        }).collect();
        let [verb, _, flags @ ..] = job.words.as_slice() else { panic!("{:?}", job.words) };
        assert_eq!(verb, "plan");
        let engines: BTreeMap<&str, String> = flags.chunks(2).map(|pair| {
            let name = Path::new(&pair[1]).file_name().unwrap().to_string_lossy().into_owned();
            let folder = if name.starts_with("tmdb-") { "" } else { "engine/" };
            (pair[0].as_str(), format!("{id}/{folder}{name}"))
        }).collect();
        assert_eq!(own, engines, "{}", job.name);
        compared.extend(engines.into_keys().map(str::to_string));
    }
    let flags = ["--again", "--overrides", "--planned", "--remembered", "--sessions", "--settings", "--tmdb-record",
        "--tmdb-search"];
    assert_eq!(compared.iter().map(String::as_str).collect::<Vec<_>>(), flags);
}
