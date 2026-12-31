//! The made-up documents that the desktop app is tested and drawn with, `crates/app-model/src/review/samples/*.json`
//! (RP-R24). They are the sheets of `page`, and `as_sent` fills in what those leave out: what the engine's document
//! has beside the questions, such as the paths, the tracks' places, the file that is there and the stamp. What only
//! `lazymkvctl` prints stays empty: `Point.sentence`, `Item.describe` and the evidence that says the same as a fact.
//! Only the tests have them here, so `core` holds none in a program that is given out.
//! Def: the plan for the review page of a movie, task 2. Use: the app's tests and pictures, `review_words::tests`.

use std::path::PathBuf;

use serde_json::{json, Value};

use super::page::{self, key, point, row, sound, subtitles, track_with, video, with, DAY, MOVIE, SHOW};
use crate::disc::StreamKind;
use crate::lookup::tmdb::TmdbKind;
use crate::review::ReviewReason;
use crate::review_cuts::diff_of;
use crate::review_doc::{can_be_kept, DocTitle, Evidence, FileThere, HeldAs, Item, ItemKind, PointKind, ReviewDoc};
use crate::review_facts::{Became, DocTrack};
use crate::tracks::{SoundKind, SubtitleRole};

/// The movies of the made-up user's library, and where the job's copy is, in the form the engine gives on Windows.
const MOVIES: &str = r"\\homeserver\media\Movies";
const COPY: &str = r"\\homeserver\media\lazymkv-staging\job-1";
/// The movie's length at TMDb, in minutes.
const RUNTIME: u32 = 132;
/// A video of that length, one that is longer and one that is shorter, in seconds.
const FITS: u32 = 7920;
const LONGER: u32 = 8760;
const SHORTER: u32 = 7080;

/// Every sample by the name of its file.
pub(crate) fn samples() -> Vec<(&'static str, ReviewDoc)> {
    let all = vec![
        ("kettles", kettles()),
        ("unknown", unknown()),
        ("no-name", no_name()),
        ("guessed", guessed()),
        ("too-long", too_long()),
        ("copied-as-a-show", copied_as_a_show()),
        ("a-show", a_show()),
        ("one-folder", one_folder()),
        ("folders", folders(json!({"found": two_folders()}), folders_found(2))),
        ("folder-gone", folder_gone()),
        ("versions", versions()),
        ("too-short", too_short(&[6360], json!([]))),
        ("too-short-beside", too_short(&[6360, 10_740], json!([key(2)]))),
        ("whole-copy", whole_copy()),
        ("dvd-copy", dvd_copy()),
        ("tracks", tracks()),
        ("file-there", file_there()),
        ("damaged", page::damaged(1, json!(["verify_failed", "read_errors"]))),
        ("everything", everything()),
        ("nothing-asked", nothing_asked()),
        ("no-library-folder", no_library_folder()),
        ("unjudged", page::cards(&[FITS, LONGER], json!(["title_ambiguous"]))),
    ];
    (1..).zip(all).map(|(number, (name, doc))| (name, as_sent(number, doc))).collect()
}

pub(crate) fn sample(name: &str) -> ReviewDoc {
    let found = samples().into_iter().find(|(each, _)| *each == name);
    found.unwrap_or_else(|| panic!("no sample {name}")).1
}

/// The file of the sample `name`.
pub(super) fn file_of(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../app-model/src/review/samples").join(format!("{name}.json"))
}

/// `doc` as its file has it: indented, so that a change of a sheet can be read, and with a line end.
pub(super) fn written(doc: &ReviewDoc) -> String {
    serde_json::to_string_pretty(doc).expect("a sheet can be written") + "\n"
}

// ---- The sheets ----

/// The design's example: the movie and its folder are known, and two subtitle tracks do not match.
fn kettles() -> ReviewDoc {
    let mut doc = page::two_that_differ(json!(["subtitle_ambiguous"]));
    said(&mut doc, 9, &["Where are you going?", "Put the kettle on.", "She never came back."]);
    said(&mut doc, 10, &["Hi, I'm the director.", "We shot this scene in March.", "That was his own hat."]);
    doc.titles[0].seconds = Some(FITS);
    let folder = json!({"found": [{"name": FOLDER}], "using": FOLDER, "new": own_folder()});
    doc.folder = Some(serde_json::from_value(folder).expect("a folder"));
    put(&mut doc.titles[0], usual_sound(1), vec![left_out("subtitles", 11, "fra")]);
    doc
}

/// No movie is known, and the search for the disc's name gave four.
fn unknown() -> ReviewDoc {
    let mut doc = page::unknown_disc();
    (doc.identity.step, doc.identity.confidence) = ("nothing".to_string(), 0.0);
    (doc.identity.title, doc.identity.year) = (None, None);
    let built = doc.built_for.as_mut().expect("what the sheet was made for");
    (built.identity, built.title, built.year) = (None, None, None);
    // The show of the last disc would be proposed (`DocIdentity.default`), and here nothing is.
    doc.identity.candidates.iter_mut().for_each(|each| each.last_filed = false);
    doc.disc_name = Some("KETTLES_D1".to_string());
    doc.titles = videos(&[(1, FITS, "feature")]);
    doc
}

/// The same for a disc that has no name either, so that there was nothing to search for.
fn no_name() -> ReviewDoc {
    let mut doc = unknown();
    doc.identity.candidates.clear();
    doc.disc_name = None;
    doc
}

fn guessed() -> ReviewDoc {
    let mut doc = page::read(page::movie(
        json!([point("identity", None, &["identity"], json!(["identity_ambiguous"]))]),
        json!([video(1, FITS, "feature", json!([]))]),
    ));
    (doc.identity.step, doc.identity.confidence) = ("tmdb_several".to_string(), 0.5);
    doc.identity.candidates = serde_json::from_value(json!([
        {"kind": "movie", "id": 900_001, "title": MOVIE, "year": 1994},
        {"kind": "movie", "id": 900_005, "title": "The Kettles", "year": 2003},
        {"kind": "tv", "id": 900_006, "title": "Kettles", "year": 2011},
    ]))
    .expect("a list");
    doc.disc_name = Some("KETTLES_D1".to_string());
    doc
}

/// `unknown`, made again for the movie that was picked from its list: the disc holds only a part of it.
fn too_long() -> ReviewDoc {
    let mut doc = unknown();
    let short = page::too_long_for_the_disc();
    doc.identity.short = short.identity.short;
    doc.points[0].facts.extend(short.points.into_iter().flat_map(|point| point.facts));
    doc.titles = videos(&[(1, 6360, "feature")]);
    doc.built_for = short.built_for;
    doc.built_for.as_mut().expect("what the sheet was made for").another = true;
    doc
}

/// A disc that lazymkv took for a show, made again for the movie that was picked: its longest video was not copied.
fn copied_as_a_show() -> ReviewDoc {
    let mut doc = page::picked("movie", 1);
    let show = json!({"kind": "tv", "id": 900_003});
    (doc.identity.step, doc.identity.confidence) = ("tmdb_several".to_string(), 0.5);
    (doc.identity.title, doc.identity.year) = (Some(SHOW.to_string()), Some(2008));
    doc.identity.tmdb = serde_json::from_value(show).expect("a show");
    doc.identity.candidates = serde_json::from_value(json!([
        {"kind": "tv", "id": 900_003, "title": SHOW, "year": 2008},
        {"kind": "movie", "id": 900_001, "title": MOVIE, "year": 1994},
    ]))
    .expect("a list");
    doc.built_for.as_mut().expect("what the sheet was made for").another = true;
    doc.titles = videos(&[(1, 2820, "episode"), (2, 2820, "episode"), (3, 2820, "episode")]);
    compared(&mut doc.titles);
    let points = page::read(page::movie(
        json!([
            point("identity", None, &["identity"], json!(["identity_ambiguous"])),
            point("titles", None, &[], json!(["tv_unmapped", {"what": "not_copied", "count": 1, "kind": "tv"}])),
        ]),
        json!([]),
    ));
    doc.points = points.points;
    doc.points[1].items = doc.titles.iter().map(|title| title.items[0].id.clone()).collect();
    doc
}

fn a_show() -> ReviewDoc {
    let mut doc = page::three_episodes(json!(["tv_unmapped"]));
    let built = doc.built_for.as_mut().expect("what the sheet was made for");
    (built.season, built.first) = (Some(1), Some(1));
    doc.disc_name = Some("MARMALADE_STATION_S1_D1".to_string());
    doc
}

/// The question about the folder, on a disc with one video.
fn folders(changes: Value, facts: Value) -> ReviewDoc {
    let mut doc = page::folders(changes, facts);
    doc.titles = videos(&[(1, FITS, "feature")]);
    doc
}

fn one_folder() -> ReviewDoc {
    folders(json!({"found": [{"name": FOLDER}]}), folders_found(1))
}

fn folder_gone() -> ReviewDoc {
    let mut facts = folders_found(2);
    facts.as_array_mut().expect("a list").insert(1, json!({"what": "folder_gone", "name": "Kettles"}));
    folders(json!({"found": two_folders(), "gone": "Kettles"}), facts)
}

/// A disc that was copied whole, once its videos were taken out of the copy: three of them could be the movie, and a
/// fourth one was not taken out.
fn versions() -> ReviewDoc {
    let of_one_name = json!({"what": "one_name", "titles": [key(1), key(2), key(3)]});
    let facts = json!(["title_ambiguous", "path_collision", of_one_name]);
    let mut doc = page::cards(&[FITS, LONGER, SHORTER, 6000], facts);
    for (title, proposed) in doc.titles.iter_mut().zip(["feature", "cut", "cut"]) {
        title.role = "feature".to_string();
        title.items[0].stands = "feature".to_string();
        title.items[0].proposed = Some(proposed.to_string());
    }
    compared(&mut doc.titles[..3]);
    doc.titles[3].not_extracted = true;
    doc
}

/// A movie that is much shorter than TMDb says; `long`: the videos that are long enough.
fn too_short(lengths: &[u32], long: Value) -> ReviewDoc {
    let held = json!({"seconds": lengths[0], "runtime_min": 179});
    let mut short = json!({"what": "short_movie", "held": held});
    if long.as_array().is_some_and(|long| !long.is_empty()) {
        short = with(short, json!({"long_enough": long}));
    }
    page::cards(lengths, json!(["film_too_short", short, {"what": "files_as_it_stands"}]))
}

/// Five videos of a disc that was copied whole. The first one alone has the movie's length, and the scan of the copy
/// does not have the last one. Some of the copy is damaged: the sheet does not say which video that is.
fn whole_copy() -> ReviewDoc {
    let facts = json!(["title_ambiguous", "copy_hash_errors", {"what": "copied_whole"}]);
    let mut doc = page::cards(&[FITS, LONGER, 1500, 1200, 900], facts);
    doc.held = HeldAs::AfterCopy;
    for title in &mut doc.titles {
        title.role = String::new();
        title.segments = Some(format!("{},{}", 10 * title.scan_title, 10 * title.scan_title + 1));
        title.items[0].stands = String::new();
    }
    compared(&mut doc.titles);
    let last = &mut doc.titles[4];
    last.missing_from_copy = true;
    last.items[0].evidence.push(evidence("note", "not in the copy's scan"));
    doc
}

/// The same of a DVD, whose copy is one file: no video has a file of its own to play.
fn dvd_copy() -> ReviewDoc {
    let mut doc = whole_copy();
    doc.disc_name = Some(DVD.to_string());
    doc
}

/// The name by which `as_sent` knows the DVD, whose videos have no files.
const DVD: &str = "SEVEN_QUIET_KETTLES_DVD";

/// A disc with thirty tracks. The user keeps commentaries, tracks with only the music, and subtitles in every language,
/// but sound only in the movie's own language. An engine comes to it so (the tests hold it against the rules):
/// - Sound tracks 2 and 3 look the same in the file. lazymkv had to compare them and could not, so one of them may be
///   there twice. With commentaries kept nobody is asked whether a track is one, so this is the doubt that is left.
/// - The disc marks track 4 as a commentary, which stays, and track 5, in German, as one for blind viewers, which the
///   rules leave out. To call that a commentary does not keep it, since its language is not one of the user's.
/// - TheDiscDB says of track 6 that it is the music alone.
/// - Of the English subtitles, 9 has half of its lines where 7 and 8 have theirs: too few for the same dialogue, too
///   many for a commentary. So all three are asked about. The text of 9 was not read, since the time was up.
///
/// One thing no engine sends today: lines of tracks 10 and 11. It reads only the subtitles that are English or have no
/// language. They are here since the page has to show any writing.
fn tracks() -> ReviewDoc {
    let own = || json!({"as": "kept_sound"});
    let for_the_blind = json!({"as": "left_out_sound", "why": {"why": "flagged", "flags": 4}, "by_rules": true});
    let german = |(item, track): (Value, Value)| (item, with(track, json!({"language": "deu"})));
    let six = vec![
        sound(1, 1, "default", own()),
        sound(1, 2, "keep", own()),
        sound(1, 3, "keep", own()),
        sound(1, 4, "commentary", json!({"as": "kept_sound", "kind": "commentary"})),
        german(sound(1, 5, "drop", for_the_blind)),
        sound(1, 6, "keep", json!({"as": "kept_sound", "kind": "music_only"})),
    ];
    let alike = json!({"pass": "checksums", "streams": [2, 3]});
    let mut doc =
        page::with_tracks("audio", six, json!([{"what": "not_measured", "title": key(1), "pass": alike}]));
    // The fact stands in place of the reason, which would say more than anybody knows.
    doc.points[0].reasons = vec![ReviewReason::AudioReferenceUnclear];
    for item in &mut doc.titles[0].items {
        item.in_doubt = [Some(2), Some(3)].contains(&item.stream);
        item.commentary_stays = item.stream != Some(5);
    }
    let languages = [
        "eng", "eng", "eng", "ara", "jpn", "fra", "deu", "spa", "ita", "por", "nld", "swe", "nor", "dan", "fin", "pol",
        "ces", "hun", "ell", "tur", "kor", "zho", "tha", "heb",
    ];
    let of = |(stream, language): (u32, &str)| {
        let role = if stream == 8 { "sdh" } else { "regular" };
        // The rules compare the English ones alone.
        let is_compared = language == "eng";
        let how = if is_compared { "alignment" } else { "no_mark" };
        let (item, track) = subtitles(1, stream, role, 1200 + stream, how);
        (with(item, json!({"in_doubt": is_compared})), with(track, json!({"language": language})))
    };
    let others = (7..).zip(languages).map(of).collect();
    let subtitles = page::with_tracks("subtitles", others, json!(["subtitle_ambiguous"]));
    doc.points.extend(subtitles.points);
    for title in subtitles.titles {
        doc.titles[0].items.extend(title.items);
        doc.titles[0].tracks.extend(title.tracks);
    }
    said(&mut doc, 7, &["Where are you going?", "Put the kettle on.", "She never came back."]);
    said(&mut doc, 8, &["[Kettle whistles]", "Put the kettle on.", "[Door closes]"]);
    said(&mut doc, 10, &["إلى أين أنت ذاهب؟", "ضع الغلاية على النار.", "لم تعد أبدًا."]);
    said(&mut doc, 11, &["どこへ行くの?", "やかんを火にかけて。", "彼女は二度と戻らなかった。"]);
    let unread = evidence("unread", "the time cap was reached");
    track_item(&mut doc, 9).evidence.push(unread);
    doc.titles[0].seconds = Some(FITS);
    doc
}

/// A file where the movie goes. It is from December 2026, the only month that the clock of the app's samples knows.
fn file_there() -> ReviewDoc {
    let mut doc = page::file_there(0, Some("2160p 2"), Some(DAY + 30 * 86_400));
    let in_the_way = doc.titles[0].items.iter_mut().find(|item| item.kind == ItemKind::Collision);
    let file = FileThere { bytes: 58_300_000_000, modified_unix: DAY - 20 * 86_400 };
    in_the_way.expect("the file in the way").file = Some(file);
    doc
}

/// Every kind of question at once but for the movie, which is known: two folders, two versions with a doubt about the
/// sound and the subtitles of each, a file where the first one goes, and a second one that may be damaged.
fn everything() -> ReviewDoc {
    let mut doc = page::folders(json!({"found": two_folders()}), folders_found(2));
    let own = || json!({"as": "kept_sound"});
    let mut titles = Vec::new();
    let mut points = vec![point("titles", None, &[&row_id(1), &row_id(2)], json!(["title_ambiguous"]))];
    for (number, seconds, role) in [(1, FITS, "feature"), (2, LONGER, "cut Extended Cut")] {
        let may_be_a_commentary = |(item, track): (Value, Value)| (with(item, json!({"in_doubt": true})), track);
        let four = [
            sound(number, 1, "default", own()),
            may_be_a_commentary(sound(number, 2, "keep", own())),
            subtitles(number, 3, "regular", 1224, "alignment"),
            subtitles(number, 4, "regular", 1410, "alignment"),
        ];
        let ids = |of: std::ops::Range<usize>| -> Vec<String> {
            four[of].iter().filter_map(|(item, _)| Some(item["id"].as_str()?.to_string())).collect()
        };
        let about = |kind: &str, of: std::ops::Range<usize>, reason: &str| {
            let ids = ids(of);
            point(kind, Some(number), &ids.iter().map(String::as_str).collect::<Vec<&str>>(), json!([reason]))
        };
        points.push(about("audio", 0..2, "commentary_detected"));
        points.push(about("subtitles", 2..4, "subtitle_ambiguous"));
        let (mut items, tracks): (Vec<Value>, Vec<Value>) = four.iter().cloned().unzip();
        items.insert(0, row(number, role));
        if number == 1 {
            items.push(page::file(1, "2160p", Some("2160p 2")));
        }
        titles.push(with(video(number, seconds, role, json!(items)), json!({"tracks": tracks})));
    }
    points.push(point("collision", Some(1), &[&format!("{} collision", key(1))], json!(["path_collision"])));
    points.push(point("rip", Some(2), &[], json!(["read_errors"])));
    // In the order of the kinds, and of the videos in each: a stable sort.
    points.sort_by_key(|point| ["titles", "audio", "subtitles", "collision", "rip"].map(|kind| point["kind"] != kind));
    let rest = page::read(page::movie(json!(points), json!(titles)));
    doc.points.extend(rest.points);
    doc.titles = rest.titles;
    doc.aside_until_unix = Some(DAY + 30 * 86_400);
    for number in [1, 2] {
        let of_the_video = &mut doc.titles[number - 1].items;
        let lines =
            [["Where are you going?", "Put the kettle on."], ["Hi, I'm the director.", "That was his own hat."]];
        for (item, lines) in of_the_video.iter_mut().filter(|item| item.kind == ItemKind::Subtitle).zip(lines) {
            item.evidence.extend(lines.map(|line| evidence("lines", line)));
        }
    }
    doc
}

/// The job waits, though nothing on its sheet is asked.
fn nothing_asked() -> ReviewDoc {
    page::read(page::movie(json!([]), json!([video(1, FITS, "feature", json!([]))])))
}

/// The user has not set a folder for movies.
fn no_library_folder() -> ReviewDoc {
    let nowhere = page::unasked("titles", json!([{"what": "no_library_folder", "kind": "movie"}]));
    let mut doc = page::read(page::movie(json!([nowhere]), json!([video(1, FITS, "feature", json!([]))])));
    doc.no_library_folder = true;
    doc
}

// ---- What the sheets share ----

/// A folder of the user's own library, which has no number.
const FOLDER: &str = "Seven Quiet Kettles (1994)";

/// The folder that lazymkv makes itself.
fn own_folder() -> String {
    format!("{FOLDER} {{tmdb-900001}}")
}

fn two_folders() -> Value {
    json!([{"name": format!("{MOVIE} (1995)")}, {"name": MOVIE, "used_for": "Kettles at Sea"}])
}

fn folders_found(count: u32) -> Value {
    json!(["folder_found", {"what": "folders_found", "count": count}])
}

fn row_id(number: u32) -> String {
    format!("{} title", key(number))
}

/// Videos with these numbers, lengths and roles, each with its row.
fn videos(of: &[(u32, u32, &str)]) -> Vec<DocTitle> {
    let made = |(number, seconds, role): &(u32, u32, &str)| video(*number, *seconds, role, json!([row(*number, role)]));
    page::read(page::movie(json!([]), json!(of.iter().map(made).collect::<Vec<Value>>()))).titles
}

fn evidence(kind: &str, text: &str) -> Evidence {
    Evidence { kind: kind.to_string(), text: text.to_string() }
}

/// Says of each video how far it is from the movie's length at TMDb.
fn compared(titles: &mut [DocTitle]) {
    for title in titles {
        title.items[0].tmdb_diff = title.seconds.map(|seconds| diff_of(seconds, RUNTIME));
    }
}

fn track_item(doc: &mut ReviewDoc, stream: u32) -> &mut Item {
    doc.titles[0].items.iter_mut().find(|item| item.stream == Some(stream)).expect("a track")
}

/// What the track `stream` of the first video says.
fn said(doc: &mut ReviewDoc, stream: u32, lines: &[&str]) {
    track_item(doc, stream).evidence.extend(lines.iter().map(|line| evidence("lines", line)));
}

/// A track in a language that the user does not keep. The sheet has no answer for it.
fn left_out(kind: &str, stream: u32, language: &str) -> DocTrack {
    let made = json!({"stream": stream, "kind": kind, "language": language});
    track_with(with(made, match kind {
        "audio" => json!({
            "channels": 6, "became": {"as": "left_out_sound", "why": {"why": "unwanted_language"}, "by_rules": true},
        }),
        _ => json!({
            "codec": "PGS",
            "became": {"as": "left_out_subtitles", "why": {"why": "other_language"}, "by_rules": true},
        }),
    }))
}

/// The movie's own sound.
fn usual_sound(number: u32) -> Vec<(Value, Value)> {
    vec![sound(number, 1, "default", json!({"as": "kept_sound"}))]
}

/// Puts these tracks on `title`: `with_answers` has the item of each too.
fn put(title: &mut DocTitle, with_answers: Vec<(Value, Value)>, without: Vec<DocTrack>) {
    for (item, track) in with_answers {
        title.items.push(serde_json::from_value(item).expect("an item"));
        title.tracks.push(serde_json::from_value(track).expect("a track"));
    }
    title.tracks.extend(without);
}

// ---- What the engine fills in ----

/// `doc` as the engine sends it (`review_doc::document` and the engine's `review_build`), for a job with the answers on
/// what to keep; `number`: a different stamp for each.
fn as_sent(number: u64, mut doc: ReviewDoc) -> ReviewDoc {
    doc.stamp = Some(format!("{:016x}-{:016x}", 0x5e7e_0000_0000_0000 + number, 0x1994_0000_0000_0000 + number));
    doc.with_choices = true;
    if doc.disc_name.is_none() && doc.identity.title.is_some() {
        doc.disc_name = Some("SEVEN_QUIET_KETTLES".to_string());
    }
    // The list has the known movie or show alone, where the job is sure of it.
    let identity = &mut doc.identity;
    if let (Some(tmdb), Some(title), true) = (identity.tmdb, &identity.title, identity.candidates.is_empty()) {
        let known = json!([{"kind": tmdb.kind, "id": tmdb.id, "title": title, "year": identity.year}]);
        identity.candidates = serde_json::from_value(known).expect("a list");
    }
    identity.searched = !identity.candidates.is_empty();
    let reasons = doc.points.iter().flat_map(|point| point.reasons.clone()).collect();
    doc.reasons = crate::review::sorted_unique(reasons);
    if let Some(folder) = &mut doc.folder {
        folder.new = own_folder();
    }
    let titles_asked = doc.points.iter().any(|point| point.kind == PointKind::Titles && !point.reasons.is_empty());
    let final_folder = final_folder(&doc);
    let is_a_dvd = doc.disc_name.as_deref() == Some(DVD);
    let is_from_a_copy = doc.titles.iter().any(|title| title.not_extracted);
    for title in &mut doc.titles {
        if title.items.first().is_none_or(|first| !matches!(first.kind, ItemKind::Title | ItemKind::Episode)) {
            let first = serde_json::from_value(row(title.scan_title, &title.role)).expect("a row");
            title.items.insert(0, first);
        }
        title.items[0].in_doubt = titles_asked;
        title.bytes = title.seconds.map(|seconds| u64::from(seconds) * 8_312_500);
        if doc.held == HeldAs::AfterCopy {
            // The file of its first part (`segments`).
            let file = format!(r"{COPY}\backup\BDMV\STREAM\{:05}.m2ts", 10 * title.scan_title);
            title.staged_path = Some(file).filter(|_| !is_a_dvd && !title.missing_from_copy);
        } else {
            let step = if is_from_a_copy { "extract" } else { "rip" };
            let file = format!(r"{COPY}\{step}\{}\title_t{:02}.mkv", title.key, title.scan_title);
            title.staged_path = Some(file).filter(|_| !title.not_extracted);
            give_tracks(title, is_from_a_copy);
            title.final_path = final_folder.as_deref().and_then(|folder| final_path(folder, &title.role));
        }
        title.items[0].path = title.staged_path.clone();
        for item in &mut title.items {
            as_offered(item, title.final_path.as_deref());
        }
    }
    doc
}

/// The folder that the movie's files go in as the sheet stands. None while the job has no path for them: without a
/// movie or a library folder, on a sheet made for another movie, and at a disc that was only copied whole. A show's
/// sample has none either, since no test of the app reads it.
fn final_folder(doc: &ReviewDoc) -> Option<String> {
    let is_a_movie = doc.identity.tmdb.is_some_and(|tmdb| tmdb.kind == TmdbKind::Movie);
    let is_its_own = doc.built_for.as_ref().is_some_and(|built| !built.another);
    let has_one = is_a_movie && is_its_own && !doc.no_library_folder && doc.held == HeldAs::Gate;
    let using = doc.folder.as_ref().and_then(|folder| folder.using.clone());
    has_one.then(|| using.unwrap_or_else(own_folder))
}

fn final_path(folder: &str, role: &str) -> Option<String> {
    let version = match role {
        "feature" => String::new(),
        _ => format!(" {}", role.strip_prefix("cut ")?),
    };
    Some(format!(r"{MOVIES}\{folder}\{folder} - 2160p{version}.mkv"))
}

/// The answers that lazymkv offers for `item`, and the file that is at the video's path.
fn as_offered(item: &mut Item, final_path: Option<&str>) {
    match item.kind {
        ItemKind::Collision => {
            let path = final_path.expect("a path that a file can be at");
            item.path = Some(path.to_string());
            item.second_path = Some(path.replace(".mkv", " 2.mkv"));
            item.file.get_or_insert(FileThere { bytes: 58_300_000_000, modified_unix: DAY - 200 * 86_400 });
        }
        // Only a track that stands as one of the further kinds offers that word.
        ItemKind::Subtitle => item.answers.retain(|word| word != "special" || item.stands == "special"),
        _ => {}
    }
}

/// The tracks of a video that lazymkv judged, with their places in both files; of a disc that was copied whole nobody
/// knows the places in the copy (the engine's `give_places`). One that is left out was not judged, and neither was an
/// episode while nobody knows which one it is.
fn give_tracks(title: &mut DocTitle, is_from_a_copy: bool) {
    if ["", "not_wanted", "extra", "episode"].contains(&title.role.as_str()) {
        return;
    }
    if title.tracks.is_empty() {
        let number = title.scan_title;
        let (item, track) = subtitles(number, 3, "regular", 1224, "count");
        let own = [usual_sound(number), vec![(with(item, json!({"in_doubt": false})), track)]].concat();
        put(title, own, vec![left_out("audio", 2, "fra"), left_out("subtitles", 4, "fra")]);
    }
    title.tracks.sort_by_key(|track| track.stream);
    let is_listed = |track: &DocTrack| title.items.iter().any(|item| item.stream == Some(track.stream));
    let not_listed = |track: &DocTrack| track.kind == StreamKind::Audio && !is_listed(track);
    title.sound_not_listed = title.tracks.iter().any(not_listed);
    // On such a job the rules decided everything that no answer did.
    for track in &mut title.tracks {
        track.codec = match (track.kind, track.channels) {
            (StreamKind::Subtitles, _) => "PGS",
            (_, Some(8)) => "TrueHD",
            _ => "Dolby Digital",
        }
        .to_string();
        match &mut track.became {
            Became::LeftOutSound { by_rules, .. }
            | Became::KeptSubtitles { by_rules, .. }
            | Became::LeftOutSubtitles { by_rules, .. } => *by_rules = true,
            Became::KeptSound { .. } | Became::Other => {}
        }
    }
    let place = |item: &Item| match item.kind {
        ItemKind::Title | ItemKind::Episode => 0,
        ItemKind::Audio => 1,
        ItemKind::Subtitle => 2,
        ItemKind::Collision => 3,
    };
    title.items.sort_by_key(|item| (place(item), item.stream));
    for kind in [StreamKind::Audio, StreamKind::Subtitles] {
        for (at, track) in (1..).zip(title.tracks.iter_mut().filter(|track| track.kind == kind)) {
            track.place = Some(at).filter(|_| !is_from_a_copy);
        }
        order(title, kind);
    }
}

/// Gives the tracks of this kind their places in the finished file (`DocTrack.order`, `Item.order_if_kept`).
fn order(title: &mut DocTitle, kind: StreamKind) {
    let of_kind = || title.tracks.iter().filter(|track| track.kind == kind);
    let languages: Vec<Option<String>> = of_kind().map(|track| track.language.clone()).collect();
    let language = |track: &DocTrack| languages.iter().position(|each| *each == track.language);
    // What stands behind all others, the language, the role.
    let place = |track: &DocTrack| match &track.became {
        Became::KeptSound { kind: None | Some(SoundKind::SimplerCopy) } => Some((false, None, None)),
        Became::KeptSound { .. } => Some((true, language(track), None)),
        Became::KeptSubtitles { role, .. } => {
            let is_last = matches!(role, SubtitleRole::Special | SubtitleRole::Further);
            Some((is_last, language(track), Some(*role)))
        }
        _ => None,
    };
    let mut kept: Vec<_> = of_kind().filter_map(|track| Some((place(track)?, track.stream))).collect();
    kept.sort();
    let own = kept.iter().filter(|((is_last, ..), _)| !is_last).count() as u32;
    for track in title.tracks.iter_mut().filter(|track| track.kind == kind) {
        let at = kept.iter().position(|(_, stream)| *stream == track.stream);
        let if_kept = matches!(&track.became, Became::LeftOutSound { why, .. } if can_be_kept(why));
        track.order = at.map(|at| at as u32 + 1).or(if_kept.then_some(own + 1));
        let item = title.items.iter_mut().find(|item| item.stream == Some(track.stream));
        let Some(item) = item.filter(|item| item.kind == ItemKind::Audio) else { continue };
        item.order_if_kept = Some(at.unwrap_or(kept.len()) as u32);
        item.out_by_rules = matches!(track.became, Became::LeftOutSound { by_rules: true, .. });
    }
}
