//! The page of words that the owner reads, `docs/phase5/review-words.md`: made-up discs, a real `Flow` over each, and
//! what `review_words` says of them. Only the tests have it, so no program that is given out holds the made-up discs.
//! The lists of what there is (`every_does` and the like) stand beside a `match` without an arm for the rest: a new
//! variant does not compile until it is listed, and so read.

use serde_json::{json, Value};

use super::reasons::DISC_LIST;
use super::{asks, choice, missing, not_changeable, notes, refusal, says, track, video as video_name, Said};
use crate::disc::StreamKind;
use crate::keep::{MissingPass, Pass};
use crate::lookup::{DescriptionKind, Kind};
use crate::menu::AudioRole;
use crate::refusal::RefusalCode;
use crate::review::ReviewReason;
use crate::review_doc::{ItemKind, ReviewDoc, DOC_FORMAT, FOLDER_ID, IDENTITY_ID};
use crate::review_facts::{Became, DocTrack, Fact, NoOwnSound, NotChangeable};
use crate::review_flow::{By, Choice, Does, Field, Flow, Missing, COPIED_ID, DAMAGE_ID, WHOLE_ID};
use crate::tracks::audio::AudioDrop;
use crate::tracks::subtitle::SubtitleDrop;
use crate::tracks::{SoundKind, SubtitleRole};

pub(super) const MOVIE: &str = "Seven Quiet Kettles";
pub(super) const SHOW: &str = "Marmalade Station";
/// 5 January of a made-up year.
pub(super) const DAY: u64 = 1_799_150_400;

// ---- The made-up sheets, written as the engine writes them ----

pub(super) fn read(doc: Value) -> ReviewDoc {
    serde_json::from_value(doc).expect("a made-up sheet")
}

pub(super) fn key(number: u32) -> String {
    format!("t{number:02}-{:05}", 800 + number)
}

fn sheet(kind: &str, name: &str, year: u32, points: &Value, titles: &Value) -> Value {
    let tmdb = json!({"kind": kind, "id": 900_001});
    json!({
        "format": DOC_FORMAT, "job": "job-1", "held": "gate", "since_unix": DAY, "reasons": [], "notes": [],
        "identity": {
            "step": "tmdb_one", "confidence": 0.9, "title": name, "year": year, "tmdb": tmdb, "candidates": [],
        },
        "built_for": {"identity": tmdb, "title": name, "year": year, "another": false, "all": false},
        "points": points, "titles": titles,
    })
}

pub(super) fn movie(points: Value, titles: Value) -> Value {
    sheet("movie", MOVIE, 1994, &points, &titles)
}

/// The show's season 1, which has three episodes at TMDb.
pub(super) fn show(points: Value, titles: Value) -> Value {
    let names = [(1, "The Copper Lid"), (2, "The Long Way Home"), (3, "Steam")];
    let listed = names.map(|(number, name)| json!({"number": number, "name": name, "minutes": 47}));
    let block = json!({
        "season": 1, "season_from": "name", "listed": listed, "order": "source", "start": 1, "after": null,
        "play_from": null, "naming": null,
    });
    with(sheet("tv", SHOW, 2008, &points, &titles), json!({"tv": true, "show": block}))
}

/// `doc` with each key of `changes` in place of its own.
pub(super) fn with(mut doc: Value, changes: Value) -> Value {
    let (Some(all), Value::Object(changes)) = (doc.as_object_mut(), changes) else { panic!("not an object") };
    all.extend(changes);
    doc
}

/// A point of the title `number`, or of the whole job. A fact that is a word alone is the reason of that name.
pub(super) fn point(kind: &str, number: Option<u32>, items: &[&str], facts: Value) -> Value {
    let title = number.map(key);
    let mut reasons = Vec::new();
    let mut all = Vec::new();
    for fact in facts.as_array().expect("a list of facts") {
        match fact.as_str() {
            Some(reason) => {
                reasons.push(json!(reason));
                all.push(match &title {
                    Some(title) => json!({"what": "reason", "reason": reason, "title": title}),
                    None => json!({"what": "reason", "reason": reason}),
                });
            }
            None => all.push(fact.clone()),
        }
    }
    json!({
        "kind": kind, "reasons": reasons, "title_key": title, "sentence": "", "answerable": kind != "rip",
        "items": items, "facts": all,
    })
}

pub(super) fn video(number: u32, seconds: u32, role: &str, items: Value) -> Value {
    json!({
        "key": key(number), "scan_title": number, "seconds": seconds, "chapters": 12, "bytes": null,
        "staged_path": null, "final_path": null, "role": role, "items": items,
    })
}

fn item(number: u32, id: &str, kind: &str, stands: &str, answers: Value) -> Value {
    json!({
        "id": format!("{} {id}", key(number)), "kind": kind, "title": number, "stream": null, "path": null,
        "describe": "", "stands": stands, "order_if_kept": null, "answers": answers, "evidence": [],
    })
}

/// The row of a movie's video.
pub(super) fn row(number: u32, stands: &str) -> Value {
    item(number, "title", "title", stands, json!(["feature", "cut", "not_wanted"]))
}

/// The file `<movie> - <name>` in the way of a video, and the name that a second one gets.
pub(super) fn file(number: u32, name: &str, second: Option<&str>) -> Value {
    let path = |name: &str| format!("M:/Movies/{MOVIE} (1994)/{MOVIE} (1994) - {name}.mkv");
    let changes = json!({"path": path(name), "second_path": second.map(path)});
    with(item(number, "collision", "collision", "", json!(["keep_both", "replace"])), changes)
}

/// A sound track's item and the track.
pub(super) fn sound(number: u32, place: u32, stands: &str, became: Value) -> (Value, Value) {
    let id = format!("audio {place}");
    let special = became.get("kind").is_some();
    let answers = json!(["keep", "default", "commentary", "drop"]);
    let own = with(item(number, &id, "audio", stands, answers), json!({"stream": place, "special": special}));
    let channels = if stands == "default" { 8 } else { 2 };
    let first = stands == "default";
    let made = json!({"kind": "audio", "language": "eng", "channels": channels, "became": became, "first": first});
    (own, with(track_json(place), made))
}

/// What becomes of a sound track that the disc list calls a commentary.
pub(super) fn called_a_commentary() -> Value {
    let why = AudioDrop::Described { kind: DescriptionKind::Commentary };
    json!(Became::LeftOutSound { why, by_rules: false })
}

/// A subtitle track's item and the track; `how`: what its place among the subtitles was decided by.
pub(super) fn subtitles(number: u32, place: u32, stands: &str, lines: u32, how: &str) -> (Value, Value) {
    let id = format!("sub {place}");
    let answers = json!(["regular", "sdh", "forced", "special", "commentary", "drop"]);
    let own = with(item(number, &id, "subtitle", stands, answers), json!({"stream": place, "in_doubt": true}));
    let became = json!({"as": "kept_subtitles", "role": stands, "how": how});
    let made = json!({"kind": "subtitles", "language": "eng", "lines": lines, "became": became});
    (own, with(track_json(place), made))
}

fn track_json(place: u32) -> Value {
    json!({"stream": place, "kind": "audio", "codec": "Dolby Digital"})
}

pub(super) fn track_with(changes: Value) -> DocTrack {
    serde_json::from_value(with(track_json(1), changes)).expect("a made-up track")
}

pub(super) fn a_track() -> DocTrack {
    track_with(json!({"language": "eng", "channels": 2}))
}

/// The movie as one video with these tracks, and a point about them.
pub(super) fn with_tracks(kind: &str, tracks: Vec<(Value, Value)>, facts: Value) -> ReviewDoc {
    let (items, tracks): (Vec<Value>, Vec<Value>) = tracks.into_iter().unzip();
    let ids: Vec<String> = items.iter().filter_map(|item| Some(item["id"].as_str()?.to_string())).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let title = with(video(1, 6360, "feature", json!(items)), json!({"tracks": tracks}));
    read(movie(json!([point(kind, Some(1), &ids, facts)]), json!([title])))
}

pub(super) fn with_sound(tracks: Vec<(Value, Value)>, facts: Value) -> ReviewDoc {
    with_tracks("audio", tracks, facts)
}

/// Two subtitle tracks that were compared and do not match.
pub(super) fn two_that_differ(facts: Value) -> ReviewDoc {
    let two = [(9, 1224), (10, 1410)].map(|(place, lines)| subtitles(1, place, "regular", lines, "alignment"));
    with_tracks("subtitles", two.to_vec(), facts)
}

/// So many subtitle tracks with a doubt about what a track is for, which is about the first `doubted` of them. 0 is a
/// sheet that does not say which ones.
pub(super) fn subtitles_in_doubt(count: u32, doubted: u32) -> ReviewDoc {
    let of = |place: u32| {
        let (item, track) = subtitles(1, place, "regular", 1224, "count");
        (with(item, json!({"in_doubt": place <= doubted})), track)
    };
    with_tracks("subtitles", (1..=count).map(of).collect(), json!(["subtitle_ambiguous"]))
}

/// Two sound tracks: the movie's own, and one that may be a commentary.
pub(super) fn two_sounds(facts: Value) -> ReviewDoc {
    let own = || json!({"as": "kept_sound"});
    with_sound(vec![sound(1, 1, "default", own()), sound(1, 2, "keep", own())], facts)
}

/// Three episodes, whose numbers lazymkv proposes, on a job that keeps extras.
pub(super) fn three_episodes(facts: Value) -> ReviewDoc {
    let ids: Vec<String> = (1..=3).map(|number| format!("{} episode", key(number))).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let title = |number: u32| {
        let items = json!([item(number, "episode", "episode", "", json!(["episode", "extra", "not_wanted"]))]);
        let line = json!({"season": 1, "episodes": [number], "suggested": true, "fits": true, "file": null});
        with(video(number, 2820, "episode", items), json!({"episode": line}))
    };
    let titles = json!([title(1), title(2), title(3)]);
    read(with(show(json!([point("titles", None, &ids, facts)]), titles), json!({"extras_kept": true})))
}

/// Three episodes on a job that keeps no extras, so that a video that looks like one is left out.
fn no_extras_kept(facts: Value) -> ReviewDoc {
    let mut doc = three_episodes(facts);
    doc.extras_kept = false;
    let items = doc.titles.iter_mut().flat_map(|title| &mut title.items);
    items.for_each(|item| item.answers.retain(|answer| answer != "extra"));
    doc
}

/// Three episodes, on a job that keeps extras, while lazymkv has no numbers.
fn without_numbers(facts: Value) -> ReviewDoc {
    let mut doc = three_episodes(facts);
    doc.titles.iter_mut().for_each(|title| title.episode = None);
    doc
}

/// Only the first of them is on the disc.
fn one_episode(mut doc: ReviewDoc) -> ReviewDoc {
    doc.titles.truncate(1);
    doc.points[0].items.truncate(1);
    doc
}

/// `doc` with so many extras that lazymkv is sure of, and one more that is asked about.
fn with_extras(mut doc: ReviewDoc, sure: u32, asked: bool) -> ReviewDoc {
    let extra = |number: u32| json!({"key": key(number), "scan_title": number});
    doc.extras = serde_json::from_value((7..7 + sure).map(extra).collect()).expect("extras");
    let last = doc.titles.last_mut().and_then(|title| title.items.first_mut());
    last.into_iter().filter(|_| asked).for_each(|item| item.stands = "extra".to_string());
    doc
}

/// A sheet whose only point takes no answer, so that what it says stands on the last page.
pub(super) fn unasked(kind: &str, facts: Value) -> Value {
    with(point(kind, None, &[], facts), json!({"answerable": false}))
}

/// Videos of a movie's disc with these lengths in seconds, the first one the movie.
pub(super) fn cards(lengths: &[u32], facts: Value) -> ReviewDoc {
    let ids: Vec<String> = (1..).zip(lengths).map(|(number, _)| format!("{} title", key(number))).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let title = |(number, seconds): (u32, &u32)| {
        let role = if number == 1 { "feature" } else { "not_wanted" };
        video(number, *seconds, role, json!([row(number, role)]))
    };
    let titles: Vec<Value> = (1..).zip(lengths).map(title).collect();
    read(movie(json!([point("titles", None, &ids, facts)]), json!(titles)))
}

/// A disc that was copied as the other kind than the one picked, so that `count` videos were left behind.
pub(super) fn picked(kind: &str, count: u32) -> ReviewDoc {
    let identity = point("identity", None, &["identity"], json!([]));
    let as_kind = if kind == "tv" { "movie" } else { "tv" };
    let left = json!([{"what": "not_copied", "count": count, "kind": as_kind}]);
    let points = json!([identity, point("titles", None, &[], left)]);
    let doc = if kind == "tv" { show(points, json!([])) } else { movie(points, json!([])) };
    read(with(doc, json!({"not_ripped": count})))
}

pub(super) fn unknown_disc() -> ReviewDoc {
    let mut doc = movie(json!([point("identity", None, &["identity"], json!(["identity_unknown"]))]), json!([]));
    doc["identity"]["tmdb"] = json!(null);
    doc["identity"]["candidates"] = json!([
        {"kind": "movie", "id": 900_001, "title": MOVIE, "year": 1994},
        {"kind": "tv", "id": 900_002, "title": MOVIE, "year": 2011},
        {"kind": "tv", "id": 900_003, "title": SHOW, "year": 2008, "last_filed": true},
        {"kind": "movie", "id": 900_004, "title": "Kettles at Sea", "year": null, "by_label": true},
    ]);
    read(doc)
}

/// A movie that is longer than what the disc holds, picked in place of the job's own.
pub(super) fn too_long_for_the_disc() -> ReviewDoc {
    let held = json!({"seconds": 6360, "runtime_min": 179});
    let short = json!([{"what": "short_movie", "held": held}]);
    let mut doc = movie(json!([point("identity", None, &["identity"], short)]), json!([]));
    doc["identity"]["short"] = held;
    read(doc)
}

pub(super) fn folders(changes: Value, facts: Value) -> ReviewDoc {
    let folder = with(json!({"new": format!("{MOVIE} (1994)")}), changes);
    read(with(movie(json!([point("folder", None, &["folder"], facts)]), json!([])), json!({"folder": folder})))
}

/// The movie with a file in its way; `others`: how many more videos of the disc are kept.
pub(super) fn file_there(others: u32, second: Option<&str>, until: Option<u64>) -> ReviewDoc {
    let id = format!("{} collision", key(1));
    let title = |number: u32| match number {
        1 => video(1, 6360, "feature", json!([row(1, "feature"), file(1, "2160p", second)])),
        _ => video(number, 6900, "cut Extended Cut", json!([row(number, "cut Extended Cut")])),
    };
    let titles: Vec<Value> = (1..=others + 1).map(title).collect();
    let points = json!([point("collision", Some(1), &[&id], json!(["path_collision"]))]);
    read(with(movie(points, json!(titles)), json!({"aside_until_unix": until})))
}

pub(super) fn damaged(videos: u32, facts: Value) -> ReviewDoc {
    let titles: Vec<Value> = (1..=videos).map(|number| video(number, 6360, "feature", json!([]))).collect();
    read(movie(json!([point("rip", Some(videos), &[], facts)]), json!(titles)))
}

fn exact(what: &str, changes: Value) -> Value {
    with(json!({"what": what, "title": key(1)}), changes)
}

// ---- What there is ----

pub(super) fn every_does() -> Vec<Does> {
    let next = |does: Does| match does {
        Does::ThisOne => Some(Does::GoOn),
        Does::GoOn => Some(Does::DeleteAndRemember),
        Does::DeleteAndRemember => Some(Does::UseFolder),
        Does::UseFolder => Some(Does::NewFolder),
        Does::NewFolder => Some(Does::LookAgain),
        Does::LookAgain => Some(Does::TheMovie),
        Does::TheMovie => Some(Does::Version),
        Does::Version => Some(Does::Extra),
        Does::Extra => Some(Does::LeaveOut),
        Does::LeaveOut => Some(Does::Episode),
        Does::Episode => Some(Does::Keep),
        Does::Keep => Some(Does::KeepAsItIs),
        Does::KeepAsItIs => Some(Does::PlayFirst),
        Does::PlayFirst => Some(Does::KeepAsCommentary),
        Does::KeepAsCommentary => Some(Does::LeaveOutAsCommentary),
        Does::LeaveOutAsCommentary => Some(Does::KeepUsual),
        Does::KeepUsual => Some(Does::KeepForDeaf),
        Does::KeepForDeaf => Some(Does::KeepParts),
        Does::KeepParts => Some(Does::KeepFurther),
        Does::KeepFurther => Some(Does::Both),
        Does::Both => Some(Does::TheNewOne),
        Does::TheNewOne => Some(Does::TheOldOne),
        Does::TheOldOne => Some(Does::UseAsItIs),
        Does::UseAsItIs => Some(Does::AnotherMovie),
        Does::AnotherMovie => Some(Does::UseAnyway),
        Does::UseAnyway => Some(Does::DeleteCopy),
        Does::DeleteCopy => None,
    };
    std::iter::successors(Some(Does::ThisOne), |does| next(*does)).collect()
}

/// Why each kind of sound track is left out.
fn audio_drops() -> Vec<AudioDrop> {
    let next = |drop: &AudioDrop| match drop {
        AudioDrop::Derived => Some(AudioDrop::Flagged { flags: 1 }),
        AudioDrop::Flagged { flags: 1 } => Some(AudioDrop::Flagged { flags: 4 }),
        AudioDrop::Flagged { flags: 4 } => Some(AudioDrop::Flagged { flags: 5 }),
        AudioDrop::Flagged { .. } => Some(AudioDrop::Secondary),
        AudioDrop::Secondary => Some(AudioDrop::Duplicate { of: 1 }),
        AudioDrop::Duplicate { .. } => Some(AudioDrop::Described { kind: DescriptionKind::Commentary }),
        AudioDrop::Described { kind } => Some(match kind {
            DescriptionKind::Commentary => AudioDrop::Described { kind: DescriptionKind::AudioDescription },
            DescriptionKind::AudioDescription => AudioDrop::Described { kind: DescriptionKind::IsolatedScore },
            DescriptionKind::IsolatedScore => AudioDrop::Described { kind: DescriptionKind::MusicAndEffects },
            // These two are never a reason to leave sound out.
            DescriptionKind::MusicAndEffects | DescriptionKind::Sdh | DescriptionKind::Dialogue => {
                AudioDrop::UnwantedLanguage
            }
        }),
        AudioDrop::UnwantedLanguage => Some(AudioDrop::Remembered),
        AudioDrop::Remembered => Some(AudioDrop::Reviewed),
        AudioDrop::Reviewed => Some(AudioDrop::Menu { role: AudioRole::Commentary }),
        AudioDrop::Menu { role: AudioRole::Commentary } => Some(AudioDrop::Menu { role: AudioRole::AudioDescription }),
        AudioDrop::Menu { role: AudioRole::AudioDescription | AudioRole::Programme } => Some(AudioDrop::NotFirst),
        AudioDrop::NotFirst => Some(AudioDrop::SaidCommentary),
        AudioDrop::SaidCommentary => None,
    };
    std::iter::successors(Some(AudioDrop::Derived), next).collect()
}

/// Why each kind of subtitle track is left out.
fn subtitle_drops() -> Vec<SubtitleDrop> {
    let next = |drop: &SubtitleDrop| match drop {
        SubtitleDrop::OtherLanguage => Some(SubtitleDrop::DerivedForcedOnlyEmpty),
        SubtitleDrop::DerivedForcedOnlyEmpty => Some(SubtitleDrop::DerivedForcedOnlyUnused),
        SubtitleDrop::DerivedForcedOnlyUnused => Some(SubtitleDrop::DirectorsComments),
        SubtitleDrop::DirectorsComments => Some(SubtitleDrop::OutsideDialogueGroup),
        SubtitleDrop::OutsideDialogueGroup => Some(SubtitleDrop::Partial),
        SubtitleDrop::Partial => Some(SubtitleDrop::ExtraDialogueTrack),
        SubtitleDrop::ExtraDialogueTrack => Some(SubtitleDrop::ExtraForced),
        SubtitleDrop::ExtraForced => Some(SubtitleDrop::ClosedCaptionsUnused),
        SubtitleDrop::ClosedCaptionsUnused => Some(SubtitleDrop::NoEvents),
        SubtitleDrop::NoEvents => Some(SubtitleDrop::Remembered),
        SubtitleDrop::Remembered => Some(SubtitleDrop::Reviewed),
        SubtitleDrop::Reviewed => Some(SubtitleDrop::NotThatKind),
        SubtitleDrop::NotThatKind => Some(SubtitleDrop::PartsOnly),
        SubtitleDrop::PartsOnly => Some(SubtitleDrop::SaidCommentary),
        SubtitleDrop::SaidCommentary => None,
    };
    std::iter::successors(Some(SubtitleDrop::OtherLanguage), next).collect()
}

/// Everything that can become of a track, with each value that its words depend on.
pub(super) fn every_became() -> Vec<Became> {
    let kept_sound = |kind: Option<SoundKind>| Became::KeptSound { kind };
    let sound_left_out = |why: AudioDrop| Became::LeftOutSound { why, by_rules: false };
    let kept_subtitles = |role: SubtitleRole, commentary: bool| {
        Became::KeptSubtitles { role, commentary, how: "count".to_string(), by_rules: false }
    };
    let left_out = |why: SubtitleDrop, role: Option<SubtitleRole>| {
        Became::LeftOutSubtitles { why, by_rules: false, role }
    };
    // Only this reason needs to know what the track is.
    let roles = |why: &SubtitleDrop| match why {
        SubtitleDrop::NotThatKind => vec![Some(SubtitleRole::Sdh), Some(SubtitleRole::Regular), None],
        _ => vec![None],
    };
    // The values of the kind that `became` starts, and the first value of the next one.
    let kind = |became: &Became| -> (Vec<Became>, Option<Became>) {
        match became {
            Became::KeptSound { .. } => {
                let kinds = std::iter::once(None).chain(SoundKind::ALL.map(Some));
                (kinds.map(kept_sound).collect(), Some(sound_left_out(AudioDrop::Derived)))
            }
            Became::LeftOutSound { .. } => {
                let all = audio_drops().into_iter().map(sound_left_out).collect();
                (all, Some(kept_subtitles(SubtitleRole::Regular, false)))
            }
            Became::KeptSubtitles { .. } => {
                let all = SubtitleRole::ALL.map(|role| kept_subtitles(role, false)).into_iter();
                let all = all.chain([kept_subtitles(SubtitleRole::Special, true)]).collect();
                (all, Some(left_out(SubtitleDrop::OtherLanguage, None)))
            }
            Became::LeftOutSubtitles { .. } => {
                let of = |why: SubtitleDrop| roles(&why).into_iter().map(move |role| left_out(why.clone(), role));
                (subtitle_drops().into_iter().flat_map(of).collect(), Some(Became::Other))
            }
            Became::Other => (vec![Became::Other], None),
        }
    };
    let first = kind(&kept_sound(None));
    std::iter::successors(Some(first), |(_, next)| next.as_ref().map(kind)).flat_map(|(all, _)| all).collect()
}

/// Those that become of tracks of this kind.
fn became_of(kind: StreamKind) -> Vec<Became> {
    let is_of = |became: &Became| match became {
        Became::KeptSound { .. } | Became::LeftOutSound { .. } => kind == StreamKind::Audio,
        Became::KeptSubtitles { .. } | Became::LeftOutSubtitles { .. } => kind == StreamKind::Subtitles,
        Became::Other => false,
    };
    every_became().into_iter().filter(is_of).collect()
}

pub(super) fn causes() -> Vec<NotChangeable> {
    let next = |cause: &NotChangeable| match cause {
        NotChangeable::Kept { .. } => Some(NotChangeable::MadeRoom { on_unix: DAY }),
        NotChangeable::MadeRoom { .. } => Some(NotChangeable::Gone),
        NotChangeable::Gone => Some(NotChangeable::NoAnswer),
        NotChangeable::NoAnswer => Some(NotChangeable::Other),
        NotChangeable::Other => None,
    };
    std::iter::successors(Some(NotChangeable::Kept { until_unix: DAY }), next).collect()
}

pub(super) fn every_missing() -> Vec<Missing> {
    let next = |lacks: &Missing| match lacks {
        Missing::Identity => Some(Missing::Folder),
        Missing::Folder => Some(Missing::NoLibraryFolder(Kind::Movie)),
        Missing::NoLibraryFolder(Kind::Movie) => Some(Missing::NoLibraryFolder(Kind::Tv)),
        Missing::NoLibraryFolder(Kind::Tv) => Some(Missing::Season),
        Missing::Season => Some(Missing::Episodes(vec![key(1)])),
        Missing::Episodes(_) => Some(Missing::Video),
        Missing::Video => Some(Missing::SameName(vec![key(1), key(2)])),
        Missing::SameName(_) => Some(Missing::FileInTheWay(key(1))),
        Missing::FileInTheWay(_) => Some(Missing::OwnSound(key(1))),
        Missing::OwnSound(_) => Some(Missing::Choice(DAMAGE_ID.to_string())),
        Missing::Choice(field) if field == DAMAGE_ID => Some(Missing::Choice(WHOLE_ID.to_string())),
        Missing::Choice(field) if field == WHOLE_ID => Some(Missing::Choice(format!("{} title", key(1)))),
        Missing::Choice(_) => None,
    };
    std::iter::successors(Some(Missing::Identity), next).collect()
}

/// Each place where an answer can lack that has a sentence of its own (`refusal`): a sheet that has it, the place, and
/// when it is said.
pub(super) fn places() -> Vec<(ReviewDoc, String, &'static str)> {
    let next = |kind: &ItemKind| match kind {
        ItemKind::Title => Some(ItemKind::Episode),
        ItemKind::Episode => Some(ItemKind::Collision),
        ItemKind::Collision => Some(ItemKind::Audio),
        ItemKind::Audio => Some(ItemKind::Subtitle),
        ItemKind::Subtitle => None,
    };
    let of_an_item = |kind: ItemKind| {
        let mut doc = cards(&[7140], json!([]));
        doc.titles[0].items[0].kind = kind;
        let when = match kind {
            ItemKind::Title | ItemKind::Episode => "a video has no answer",
            ItemKind::Collision => "nothing is chosen for a file in the way",
            ItemKind::Audio | ItemKind::Subtitle => "a track has no answer",
        };
        let id = doc.titles[0].items[0].id.clone();
        (doc, id, when)
    };
    let of_the_job = [
        (IDENTITY_ID, "no movie or show is picked"),
        (FOLDER_ID, "no folder is picked"),
        (DAMAGE_ID, "nothing is chosen for a copy that may be damaged"),
        (WHOLE_ID, "nothing is chosen for a movie that is too short"),
    ];
    let of_the_job = of_the_job.map(|(id, when)| (cards(&[7140], json!([])), id.to_string(), when));
    of_the_job.into_iter().chain(std::iter::successors(Some(ItemKind::Title), next).map(of_an_item)).collect()
}

fn no_own_sounds() -> Vec<NoOwnSound> {
    let next = |why: &NoOwnSound| match why {
        NoOwnSound::NoneWanted => Some(NoOwnSound::NoneKept),
        NoOwnSound::NoneKept => Some(NoOwnSound::OnlySpecial),
        NoOwnSound::OnlySpecial => Some(NoOwnSound::MayBeCommentary),
        NoOwnSound::MayBeCommentary => Some(NoOwnSound::OneWithoutLanguage),
        NoOwnSound::OneWithoutLanguage => Some(NoOwnSound::SomeWithoutLanguage),
        NoOwnSound::SomeWithoutLanguage => Some(NoOwnSound::MenuSaysCommentary),
        NoOwnSound::MenuSaysCommentary => Some(NoOwnSound::MenuSaysForBlind),
        NoOwnSound::MenuSaysForBlind => None,
    };
    std::iter::successors(Some(NoOwnSound::NoneWanted), next).collect()
}

fn missing_passes() -> Vec<MissingPass> {
    let pass = |pass: Pass, for_menu: bool, both_named: bool| {
        // The other fields stay named, so that a new one is looked at too.
        MissingPass { pass, streams: vec![1, 2], for_menu, both_named }
    };
    let next = |missing: &MissingPass| match (missing.pass, missing.for_menu, missing.both_named) {
        (Pass::Levels, ..) => Some(pass(Pass::Checksums, false, false)),
        (Pass::Checksums, false, _) => Some(pass(Pass::Checksums, true, false)),
        (Pass::Checksums, true, false) => Some(pass(Pass::Checksums, true, true)),
        (Pass::Checksums, true, true) => Some(pass(Pass::Subtitles, false, false)),
        (Pass::Subtitles, ..) => Some(pass(Pass::MenuMap, false, false)),
        (Pass::MenuMap, ..) => None,
    };
    std::iter::successors(Some(pass(Pass::Levels, false, false)), next).collect()
}

/// Every fact that a sentence is made of, with each value that its words depend on (`is_like`). Not among them are the
/// ones that another sentence says: a file in the way, which the sign says, and a movie that is filed as it stands.
pub(super) fn every_fact() -> Vec<Fact> {
    let of = |value: Value| serde_json::from_value::<Fact>(value).expect("a fact");
    let one = key(1);
    let short = |long: &[&str]| of(json!({
        "what": "short_movie", "held": {"seconds": 6360, "runtime_min": 179}, "long_enough": long,
    }));
    let unlisted = |season: u32, episodes: &[u32], listed: Option<u32>| {
        let held = json!({"season": season, "episodes": episodes, "listed": listed});
        of(json!({"what": "unlisted", "title": key(1), "held": held}))
    };
    let misnumbered = |taken: &[u32]| {
        let held = json!({"season": 1, "episodes": [1], "name": "", "fitting": [11]});
        of(json!({"what": "misnumbered", "title": key(1), "held": held, "taken": taken}))
    };
    let length_off = |episodes: &[u32]| {
        let held = json!({"season": 1, "episodes": episodes, "seconds": 720, "listed_min": 47});
        of(json!({"what": "length_off", "title": key(1), "held": held}))
    };
    let left_out = |titles: usize, plays_all: usize| Fact::LeftOut {
        titles: vec![key(1); titles],
        plays_all: vec![key(1); plays_all],
    };
    let not_copied = |count: u32, kind: Kind| Fact::NotCopied { count, kind };
    let menu = |role: Option<AudioRole>| Fact::MenuOnMain { title: key(1), role };
    // The values of the kind that `fact` starts, and the first value of the next one.
    let kind = |fact: &Fact| -> (Vec<Fact>, Option<Fact>) {
        match fact {
            Fact::Reason { .. } => {
                let said = ReviewReason::ALL.into_iter().filter(|reason| *reason != ReviewReason::PathCollision);
                (said.map(|reason| Fact::Reason { reason, title: None }).collect(), Some(short(&[])))
            }
            Fact::ShortMovie { .. } => {
                (vec![short(&[]), short(&["title07"]), short(&["a", "b"])], Some(unlisted(1, &[14], Some(3))))
            }
            Fact::Unlisted { .. } => {
                let all = vec![
                    unlisted(1, &[14], Some(3)),
                    unlisted(2, &[14], Some(3)),
                    unlisted(2, &[13, 14], Some(3)),
                    unlisted(0, &[9], Some(3)),
                    unlisted(0, &[9], None),
                    unlisted(2, &[1], None),
                ];
                (all, Some(misnumbered(&[])))
            }
            Fact::Misnumbered { .. } => (vec![misnumbered(&[]), misnumbered(&[11])], Some(length_off(&[1]))),
            Fact::LengthOff { .. } => {
                (vec![length_off(&[1]), length_off(&[1, 2])], Some(Fact::OneName { titles: vec![key(1), key(2)] }))
            }
            Fact::OneName { .. } => (vec![fact.clone()], Some(Fact::FolderGone { name: String::new() })),
            Fact::FolderGone { .. } => (vec![fact.clone()], Some(Fact::FoldersFound { count: 1 })),
            Fact::FoldersFound { .. } => {
                (vec![Fact::FoldersFound { count: 1 }, Fact::FoldersFound { count: 3 }], Some(Fact::FoldersNotListed))
            }
            Fact::FoldersNotListed => (vec![fact.clone()], Some(Fact::NoLibraryFolder { kind: Kind::Movie })),
            Fact::NoLibraryFolder { .. } => {
                let all = [Kind::Movie, Kind::Tv].map(|kind| Fact::NoLibraryFolder { kind });
                (all.to_vec(), Some(not_copied(1, Kind::Movie)))
            }
            Fact::NotCopied { .. } => {
                let all = [(1, Kind::Movie), (5, Kind::Movie), (1, Kind::Tv), (5, Kind::Tv)];
                let nothing_there = Fact::NothingThere { title: one.clone() };
                (all.map(|(count, kind)| not_copied(count, kind)).to_vec(), Some(nothing_there))
            }
            Fact::NothingThere { .. } => {
                let first = Fact::NotMeasured { title: one.clone(), pass: missing_passes().remove(0) };
                (vec![fact.clone()], Some(first))
            }
            Fact::NotMeasured { .. } => {
                let all = missing_passes().into_iter().map(|pass| Fact::NotMeasured { title: one.clone(), pass });
                (all.collect(), Some(menu(None)))
            }
            Fact::MenuOnMain { .. } => {
                let all = [None, Some(AudioRole::Commentary), Some(AudioRole::AudioDescription)];
                (all.map(menu).to_vec(), Some(Fact::NoOwnSound { title: one.clone(), why: NoOwnSound::NoneWanted }))
            }
            Fact::NoOwnSound { .. } => {
                let all = no_own_sounds().into_iter().map(|why| Fact::NoOwnSound { title: one.clone(), why });
                (all.collect(), Some(Fact::CopiedWhole))
            }
            Fact::CopiedWhole => (vec![Fact::CopiedWhole], Some(Fact::LeftOpenIsExtra)),
            Fact::LeftOpenIsExtra => (vec![Fact::LeftOpenIsExtra], Some(Fact::FilesAsItStands)),
            Fact::FilesAsItStands => (Vec::new(), Some(left_out(1, 0))),
            Fact::LeftOut { .. } => {
                let all = [(1, 0), (2, 0), (0, 1), (0, 2), (1, 1), (2, 2)];
                (all.map(|(titles, plays_all)| left_out(titles, plays_all)).to_vec(), Some(Fact::Other))
            }
            Fact::Other => (vec![Fact::Other], None),
        }
    };
    let first = kind(&Fact::Reason { reason: ReviewReason::IdentityUnknown, title: None });
    std::iter::successors(Some(first), |(_, next)| next.as_ref().map(kind)).flat_map(|(all, _)| all).collect()
}

/// Whether two facts have the same words but for a disc's own numbers and names: one and several are not alike, and a
/// season is the specials, the first one, which the page's show has, or another.
pub(super) fn is_like(one: &Fact, other: &Fact) -> bool {
    fn outline(value: &Value) -> Value {
        match value {
            Value::Object(all) => {
                // Whose it is, and the numbers that a sentence has in any case.
                let own = ["title", "name", "fitting", "streams", "seconds", "listed_min", "runtime_min"];
                all.iter().filter(|(name, _)| !own.contains(&name.as_str())).map(|(name, value)| {
                    // How many episodes TMDb lists is not said, only whether it lists any.
                    let value = if name == "listed" { json!(value.is_null()) } else { outline(value) };
                    (name.clone(), value)
                }).collect()
            }
            Value::Array(all) => json!(all.len().min(2)),
            Value::Number(number) => json!(number.as_u64().unwrap_or_default().min(2)),
            other => other.clone(),
        }
    }
    let of = |fact: &Fact| outline(&serde_json::to_value(fact).expect("a fact"));
    of(one) == of(other)
}

/// When a refusal is said, for the page.
fn when_refused(code: RefusalCode) -> &'static str {
    match code {
        RefusalCode::AnsweredAlready => "somebody answered it in another window",
        RefusalCode::OutOfDate => "lazymkv found out more about the disc while you answered",
        RefusalCode::Busy => "lazymkv has too much to do; the app asks again by itself",
        RefusalCode::NoJob => "the disc is not in lazymkv's list any more",
        RefusalCode::NotWaiting => "the disc goes on already, or was stopped",
        RefusalCode::StepRunning => "you delete or answer while it works on the copy",
        RefusalCode::NotSaved => "the answer could not be written down",
        RefusalCode::NothingChanged => "you look at a finished movie and change nothing",
        RefusalCode::CopyGone => "you change a finished movie whose copy was deleted",
        RefusalCode::FolderSilent => "the disk or server with the copies is off",
        RefusalCode::LibraryFolder => "the folder for your movies or shows is not there",
        RefusalCode::TmdbSilent => "you search or pick a movie, and TMDb is not there",
        RefusalCode::TmdbUnknown => "the address or number you typed belongs to nothing",
        RefusalCode::NeedsAName => "you search for nothing",
        RefusalCode::NothingToRemember => "no movie or show is known for it, or it does not wait any more",
        RefusalCode::NotAnIdentity => "you typed something that is no movie and no show",
        RefusalCode::NotOnSheet => "the answer is for something that is not asked any more",
        RefusalCode::NotAChoice => "the answer does not fit the question",
        RefusalCode::Twice => "one question has two answers",
        RefusalCode::FolderNotInList => "you name a folder that is not in the list",
        RefusalCode::VersionNeedsName => "you keep another version and type no name",
        RefusalCode::SameName => "two versions have one name",
        RefusalCode::NothingKept => "you leave out every video",
        RefusalCode::NeedsAnAnswer => "any other question has no answer",
        RefusalCode::NotCopied => "you choose a video that stayed on the disc",
        RefusalCode::NoSound => "you leave out all sound that is not a commentary or the like",
        RefusalCode::TwoFirst => "two sound tracks are to play first",
        RefusalCode::NoMovieYet => "you answer about tracks before a video is the movie",
        RefusalCode::TracksLater => "the whole disc was copied, and no video is taken from the copy yet",
        RefusalCode::OtherKind => "the answer is for the other kind of disc",
        RefusalCode::NotAnEpisode => "you type something else at a video of a show",
        RefusalCode::NotASeason => "you type something else at the season",
        RefusalCode::NotAFirst => "you type something else at the first episode",
        RefusalCode::NeedsAnEpisode => "a video of a show has no number",
        RefusalCode::NeedsASeason => "the numbers have no season",
        RefusalCode::SameEpisode => "two videos have one number",
        RefusalCode::OtherSeason => "you change the season, and a video stays in the old one",
        RefusalCode::Other => "",
    }
}

// ---- The page ----

/// The page as it is made.
#[derive(Default)]
pub(super) struct Made {
    pub(super) text: String,
    /// Each sentence of `review_words` on it, and whether it is a head, which needs no full stop.
    pub(super) said: Vec<(String, bool)>,
    /// What the answers on it do.
    pub(super) does: Vec<Does>,
    /// The discs whose questions it shows, each with what the page says of it.
    pub(super) flows: Vec<(String, Flow)>,
}

const SAYS: [&str; 2] = ["What it says", "When"];

/// When the row of the disc list's explanation is said. It stands beside another sentence, which has its own row.
const NAMES_THE_LIST: &str = "the first time that a sentence or a track of the disc names the disc list; one time only";

impl Made {
    /// A heading or a paragraph, in lines of 120 columns.
    fn paragraph(&mut self, text: &str) {
        let mut width = 0;
        for word in text.split(' ') {
            let gap = usize::from(width > 0);
            if width + gap + word.chars().count() > 120 {
                self.text.push('\n');
                width = 0;
            } else if gap > 0 {
                self.text.push(' ');
                width += 1;
            }
            self.text.push_str(word);
            width += word.chars().count();
        }
        self.text.push_str("\n\n");
    }

    fn say(&mut self, text: String, is_head: bool) -> String {
        self.said.push((text.clone(), is_head));
        text
    }

    fn table<const N: usize>(&mut self, head: [&str; N], rows: Vec<[String; N]>) {
        for cells in [head.map(str::to_string), [(); N].map(|()| "-".to_string())].iter().chain(&rows) {
            for cell in cells {
                self.text.push('|');
                if !cell.is_empty() {
                    self.text.push(' ');
                    self.text.push_str(cell);
                }
                self.text.push(' ');
            }
            self.text.push_str("|\n");
        }
        self.text.push('\n');
    }

    /// One disc as the page shows it: the question, why it is asked, and the answers of `fields`. A field that is not
    /// the question's only one has a line above its answers that says what they are for. A sentence about one video
    /// stands in the line of that one.
    fn disc(&mut self, about: &str, doc: ReviewDoc, fields: &[&str]) {
        self.flow(about, &Flow::new(doc), fields);
    }

    fn flow(&mut self, about: &str, flow: &Flow, fields: &[&str]) {
        self.flows.push((about.to_string(), flow.clone()));
        let question = flow.questions().into_iter().next().expect("a question");
        self.paragraph(&format!("### {about}"));
        let asked = self.say(asks(flow, &question), true);
        self.paragraph(&format!("**{asked}**"));
        let with_a_row: Vec<&String> =
            fields.iter().filter_map(|id| super::item_of(flow.doc(), id)).map(|(title, _)| &title.key).collect();
        let has_a_row = |said: &Said| said.title.as_ref().is_some_and(|title| with_a_row.contains(&title));
        let (of_a_row, others): (Vec<Said>, Vec<Said>) = says(flow, &question).into_iter().partition(has_a_row);
        for said in others {
            let place = said.title.map(|title| format!("{} ", of_a_video(flow.doc(), &title))).unwrap_or_default();
            let said = self.say(said.text, false);
            self.paragraph(&format!("{place}{said}"));
        }
        for id in fields {
            let field = question.fields.iter().find(|field| field.id == *id).unwrap_or_else(|| panic!("no {id}"));
            if let Some(above) = self.above(flow, field, &of_a_row) {
                self.paragraph(&above);
            }
            let rows = field.choices.iter().map(|each| self.answer(flow, field, each)).collect();
            self.table(["Answer", "Under it"], rows);
        }
    }

    fn answer(&mut self, flow: &Flow, field: &Field, each: &crate::review_flow::Choice) -> [String; 2] {
        let said = choice(flow, field, each);
        self.does.push(each.does);
        let more = said.more.map(|more| self.say(more, false)).unwrap_or_default();
        [self.say(said.head, true), more]
    }

    /// The video or the track that the answers of `field` are for, and what `said` has about that video.
    fn above(&mut self, flow: &Flow, field: &Field, said: &[Said]) -> Option<String> {
        let (title, item) = super::item_of(flow.doc(), &field.id)?;
        if let Some(found) = title.tracks.iter().find(|each| Some(each.stream) == item.stream) {
            let said = track(found);
            return Some(format!("*{}.* {}", self.say(said.name, true), self.say(said.became, false)));
        }
        if field.id.ends_with("collision") {
            return None;
        }
        let own = said.iter().filter(|said| said.title.as_ref() == Some(&title.key));
        let own = own.map(|said| self.say(said.text.clone(), false)).collect::<Vec<String>>();
        Some([vec![of_a_video(flow.doc(), &title.key)], own].concat().join(" "))
    }

    /// The sentence that the sheet is made for, at its question or on the last page where it has none: the last one,
    /// since what a question says beside its facts comes after them. The disc list is explained after all of them.
    fn said_on(&mut self, when: &str, doc: ReviewDoc) -> String {
        let flow = Flow::new(doc);
        let said = match flow.questions().first() {
            Some(question) => says(&flow, question),
            None => notes(&flow),
        };
        self.flows.push((when.to_string(), flow));
        let is_the_row_s = |said: &String| (said == DISC_LIST) == (when == NAMES_THE_LIST);
        let own = said.into_iter().map(|said| said.text).filter(is_the_row_s).next_back();
        own.unwrap_or_else(|| panic!("nothing is said when {when}"))
    }

    /// A table of what else a question says: for each sheet the sentence that it is made for, and when that is said.
    fn reasons(&mut self, rows: Vec<(&str, ReviewDoc)>) {
        self.paragraph("### Other reasons it gives");
        let mut cells = Vec::new();
        for (when, doc) in rows {
            let said = self.said_on(when, doc);
            cells.push([self.say(said, false), when.to_string()]);
        }
        self.table(SAYS, cells);
    }

    /// A table of single answers of the question, as (when it is there, the sheet, the field, what the answer does).
    fn answers(&mut self, rows: Vec<(&str, Flow, String, Does)>) {
        let rows = rows.into_iter().map(|(when, flow, id, does)| {
            let field = flow.questions().into_iter().flat_map(|question| question.fields).find(|field| field.id == id);
            let field = field.unwrap_or_else(|| panic!("no {id}"));
            let each = field.choices.iter().find(|each| each.does == does).expect("the answer").clone();
            (when, flow, field, each)
        });
        self.other_answers(rows.collect());
    }

    fn other_answers(&mut self, rows: Vec<(&str, Flow, Field, Choice)>) {
        self.paragraph("### Other answers it has");
        let mut cells = Vec::new();
        for (when, flow, field, each) in rows {
            let [head, more] = self.answer(&flow, &field, &each);
            self.flows.push((when.to_string(), flow));
            cells.push([head, more, when.to_string()]);
        }
        self.table(["Answer", "Under it", "When"], cells);
    }

    /// The first answer of the list, with a word that the list does not have. `when` that is.
    fn an_old_answer(&mut self, doc: ReviewDoc, when: &str) {
        let flow = Flow::new(doc);
        let field = flow.questions().remove(0).fields.remove(0);
        let gone = Choice { word: "99".to_string(), ..field.choices[0].clone() };
        self.other_answers(vec![(when, flow, field, gone)]);
    }

    /// Each sentence once: two causes can have the same one.
    fn list(&mut self, sentences: Vec<String>, is_head: bool) {
        let mut listed: Vec<String> = Vec::new();
        for said in sentences {
            if !listed.contains(&said) {
                listed.push(self.say(said, is_head));
            }
        }
        listed.iter().for_each(|said| self.text.push_str(&format!("- {said}\n")));
        self.text.push('\n');
    }
}

/// The line of a video.
fn of_a_video(doc: &ReviewDoc, title: &str) -> String {
    let seconds = super::title_of(doc, title).and_then(|title| title.seconds).unwrap_or_default();
    format!("*{}, {}.*", video_name(doc, title), super::length(seconds))
}

/// The whole page.
pub(super) fn made() -> Made {
    let mut page = Made::default();
    page.paragraph("# What the review page says");
    page.paragraph(
        "When lazymkv is not sure about a disc, it waits and asks you. This page has every sentence of its questions, \
         so that you can read them all once.",
    );
    page.paragraph(
        "Each question starts with a disc as the app shows it: the question in bold, why lazymkv asks, and the \
         answers. The tables after that have what else the question can say, and when. A question can say more than \
         one of these sentences. One about a single video stands at that video.",
    );
    page.paragraph(&format!(
        "The movie \"{MOVIE}\" and the show \"{SHOW}\" are made up. Names, lengths, numbers and days are those of your \
         own disc. For a show, a sentence says \"the show\" where it says \"the movie\" here. TMDb (themoviedb.org) is \
         where lazymkv looks up movies and shows.",
    ));
    page.paragraph(
        "Not here are the buttons, the hints beside a field and most of the last page, \"Look it over\". They are on \
         [a page of their own](app-review-words.md).",
    );
    page.paragraph("## When there is nothing special to ask");
    page.paragraph(
        "Then the last page opens at once, with this sentence. It also stands for a reason that is too new for the \
         app.",
    );
    let general = [
        page.said_on("nothing is asked", read(movie(json!([]), json!([])))),
        page.said_on("the reason is too new", cards(&[7140], json!([{"what": "a newer reason"}]))),
    ];
    page.list(general.to_vec(), false);
    identity(&mut page);
    folder(&mut page);
    episodes(&mut page);
    versions(&mut page);
    sounds(&mut page);
    subtitle_tracks(&mut page);
    files(&mut page);
    damage(&mut page);
    tracks(&mut page);
    lacks(&mut page);
    refusals(&mut page);
    let text = page.text.trim_end().to_string() + "\n";
    Made { text, ..page }
}

fn identity(page: &mut Made) {
    page.paragraph("## The movie or show");
    page.disc("lazymkv has no name for the disc", unknown_disc(), &[IDENTITY_ID]);
    page.disc("You pick a movie that is much longer than the disc", too_long_for_the_disc(), &[]);
    page.paragraph("You can go on with it, or pick another one from the list.");
    page.disc("You pick a show, and the disc was copied as a movie", picked("tv", 5), &[COPIED_ID]);
    page.disc("You pick a movie, and the disc was copied as a show", picked("movie", 1), &[COPIED_ID]);
    let unsure = movie(json!([point("identity", None, &["identity"], json!(["identity_ambiguous"]))]), json!([]));
    page.reasons(vec![
        ("lazymkv has a guess", read(unsure)),
        ("you pick a show, and one video was not copied", picked("tv", 1)),
        ("you pick a movie, and several videos were not copied", picked("movie", 2)),
    ]);
    page.an_old_answer(unknown_disc(), "the list changed after you chose, or you typed only the address of a movie");
}

fn folder(page: &mut Made) {
    page.paragraph("## The folder");
    let name = format!("{MOVIE} (1994)");
    let one = || {
        let folder = json!({"found": [{"name": name}], "new": format!("{name} {{tmdb-900001}}")});
        folders(folder, json!(["folder_found", {"what": "folders_found", "count": 1}]))
    };
    page.disc("Your library has a folder with nearly the same name", one(), &[FOLDER_ID]);
    let used = json!([{"name": format!("{MOVIE} (1995)")}, {"name": MOVIE, "used_for": "Kettles at Sea"}]);
    let gone = json!({"found": used, "gone": "Kettles", "new": name});
    let two = json!({"what": "folders_found", "count": 2});
    let facts = json!(["folder_found", {"what": "folder_gone", "name": "Kettles"}, two]);
    page.disc("You picked a folder before, and it is gone", folders(gone, facts), &[FOLDER_ID]);
    let last_page = |point: Value| read(movie(json!([point]), json!([])));
    let no_folder = |kind: &str| unasked("titles", json!([{"what": "no_library_folder", "kind": kind}]));
    page.reasons(vec![
        ("there are several such folders", folders(json!({}), json!([{"what": "folders_found", "count": 3}]))),
        (
            "lazymkv can't read its own list of the folders it found; this stands on the last page, and nothing is \
             asked",
            last_page(unasked("folder", json!(["folder_found", {"what": "folders_not_listed"}]))),
        ),
        ("you have not set a folder for movies yet; this stands on the last page too", last_page(no_folder("movie"))),
        ("the same, for shows", last_page(no_folder("tv"))),
    ]);
    page.an_old_answer(one(), "the list changed after you chose");
}

fn episodes(page: &mut Made) {
    page.paragraph("## The episodes");
    let row = |number: u32| format!("{} episode", key(number));
    let plays_all = json!({"what": "left_out", "titles": [], "plays_all": [key(6)]});
    let proposed = three_episodes(json!(["tv_unmapped", plays_all]));
    page.disc("lazymkv proposes a number for each video", proposed, &[&row(2)]);
    let off_at = |number: u32, episodes: Value, seconds: u32, listed: u32| {
        let held = json!({"season": 1, "episodes": episodes, "seconds": seconds, "listed_min": listed});
        json!({"what": "length_off", "title": key(number), "held": held})
    };
    let two_off = json!(["episode_length_off", off_at(1, json!([1]), 720, 47), off_at(3, json!([3]), 900, 47)]);
    let mut two_off = three_episodes(two_off);
    (two_off.titles[0].seconds, two_off.titles[2].seconds) = (Some(720), Some(900));
    page.disc("Two videos have the wrong length", two_off, &[]);
    page.paragraph("The answers are the same as above.");
    let unmapped = || json!(["tv_unmapped"]);
    let alone = one_episode(without_numbers(unmapped()));
    page.disc("The disc has one video, and lazymkv has no number", alone, &[&row(1)]);
    let one = |fact: Value| three_episodes(json!([fact]));
    let unlisted = |season: u32, episodes: Value, listed: Value| {
        one(exact("unlisted", json!({"held": {"season": season, "episodes": episodes, "listed": listed}})))
    };
    let misnumbered = |episodes: Value, fitting: Value, taken: Value| {
        let held = json!({"season": 1, "episodes": episodes, "name": "The Long Way Home", "fitting": fitting});
        one(exact("misnumbered", json!({"held": held, "taken": taken})))
    };
    let off = |episodes: Value, seconds: u32, listed: u32| one(off_at(1, episodes, seconds, listed));
    let out = |titles: u32, plays_all: u32| {
        let keys = |from: u32, count: u32| (from..from + count).map(key).collect::<Vec<String>>();
        no_extras_kept(json!([{"what": "left_out", "titles": keys(4, titles), "plays_all": keys(8, plays_all)}]))
    };
    page.reasons(vec![
        ("lazymkv has no numbers", without_numbers(unmapped())),
        ("the disc has one video, and lazymkv proposes a number", one_episode(three_episodes(unmapped()))),
        ("the number is not on TMDb's list; at the video", unlisted(1, json!([14]), json!(3))),
        ("the same, for two episodes in one video", unlisted(1, json!([13, 14]), json!(3))),
        ("the same, in another season than the one above the videos", unlisted(2, json!([14]), json!(3))),
        ("the same, for two episodes in one video", unlisted(2, json!([13, 14]), json!(13))),
        ("the same, for three", unlisted(2, json!([12, 13, 14]), json!(13))),
        ("the number is not among TMDb's specials", unlisted(0, json!([9]), json!(3))),
        ("TMDb lists no specials", unlisted(0, json!([9]), json!(null))),
        ("TMDb does not know the season", unlisted(7, json!([1]), json!(null))),
        ("the name belongs to another number; at the video", misnumbered(json!([1]), json!([11]), json!([]))),
        ("the same, and you have that episode", misnumbered(json!([1]), json!([11]), json!([11]))),
        (NAMES_THE_LIST, misnumbered(json!([1]), json!([11]), json!([]))),
        ("the video is much shorter or longer than its episode; at the video", off(json!([1]), 720, 47)),
        ("the video runs only a few seconds", off(json!([1]), 20, 47)),
        ("the length is wrong for two episodes in one video", off(json!([1, 2]), 2820, 94)),
        ("lazymkv cannot say which video has such a number", one(json!("episode_unlisted"))),
        ("lazymkv cannot say which video has such a name", one(json!("episode_misnumbered"))),
        ("lazymkv cannot say which video has such a length", one(json!("episode_length_off"))),
        ("a video looks like an extra, and you keep none; above the videos", out(1, 0)),
        ("the same, for several", out(2, 0)),
        ("a video repeats the others; above the videos", out(0, 1)),
        ("the same, for several", out(0, 2)),
        ("one of each", out(1, 1)),
        ("several of each", out(2, 2)),
        ("you keep extras, and lazymkv is sure of some", with_extras(without_numbers(unmapped()), 2, false)),
        ("the same, and it asks about another one", with_extras(without_numbers(unmapped()), 1, true)),
        ("the same, for several", with_extras(without_numbers(unmapped()), 2, true)),
        ("the whole disc was copied", one(json!({"what": "copied_whole"}))),
    ]);
    let typed = |word: &str| {
        let mut flow = Flow::new(three_episodes(unmapped()));
        flow.answer(&row(1), word, By::User).expect("a number");
        flow
    };
    page.answers(vec![
        ("you type a number that TMDb does not have", typed("14"), row(1), Does::Episode),
        ("the video has two episodes", typed("2-3"), row(1), Does::Episode),
        ("you type a number of another season", typed("s2e5"), row(1), Does::Episode),
        ("you type a number of the specials", typed("s0e4"), row(1), Does::Episode),
        ("the video has no number", typed("not_wanted"), row(1), Does::Episode),
    ]);
}

fn versions(page: &mut Made) {
    page.paragraph("## The versions of a movie");
    let row = |number: u32| format!("{} title", key(number));
    let alike = || cards(&[7140, 7200], json!(["title_ambiguous"]));
    page.disc("Two videos could be the movie", with_extras(alike(), 3, false), &[&row(1)]);
    page.paragraph("After \"called\" stands a field for the name of the version, such as Extended Cut.");
    let short = |long: Value| json!({
        "what": "short_movie", "held": {"seconds": 6360, "runtime_min": 179}, "long_enough": long,
    });
    let too_short = |lengths: &[u32], long: Value| cards(lengths, json!(["film_too_short", short(long)]));
    page.disc("The disc is much shorter than the movie", too_short(&[6360], json!([])), &[WHOLE_ID]);
    let two = |facts: Value| cards(&[7140, 7200], facts);
    let one_name = |titles: Value| two(json!([{"what": "one_name", "titles": titles}]));
    let left_behind = json!([short(json!(["title07"])), {"what": "not_copied", "count": 1, "kind": "tv"}]);
    page.reasons(vec![
        ("the videos show different things", two(json!(["multiple_features"]))),
        ("lazymkv found another version without a name", two(json!(["unnamed_cut"]))),
        ("two videos would be one file", one_name(json!([key(1), key(2)]))),
        ("the same, and lazymkv does not say which ones", one_name(json!([]))),
        ("lazymkv took the disc for a show, and you picked a movie", two(json!(["tv_unmapped"]))),
        (
            "the chosen video is much shorter than the movie, and another one is not",
            too_short(&[6360, 600, 10_740], json!([key(3)])),
        ),
        ("the same, and several are not", too_short(&[6360, 600, 10_740, 10_800], json!([key(3), key(4)]))),
        ("the same, and the longer one was not copied", too_short(&[6360], json!(["title07"]))),
        ("the same, and lazymkv does not say which one it chose", too_short(&[7140], json!(["title07"]))),
        ("the same, on a disc that was copied as a show", cards(&[6360], left_behind)),
        ("the question about the movie said the lengths already", two(json!(["film_too_short"]))),
        ("lazymkv is sure of one extra", with_extras(alike(), 1, false)),
        ("the same, and it asks about another one", with_extras(alike(), 1, true)),
        ("the same, for several", with_extras(alike(), 2, true)),
        ("the whole disc was copied", two(json!([{"what": "copied_whole"}]))),
        ("the same, and you keep extras", two(json!([{"what": "left_open_is_extra"}]))),
    ]);
    let mut keeps_extras = cards(&[7140, 600], json!(["title_ambiguous"]));
    keeps_extras.titles[1].items[0].answers.push("extra".to_string());
    page.answers(vec![("you keep extras", Flow::new(keeps_extras), row(2), Does::Extra)]);
}

fn sounds(page: &mut Made) {
    page.paragraph("## The sound");
    let row = |place: u32| format!("{} audio {place}", key(1));
    let own = || json!({"as": "kept_sound"});
    let special = |kind: &str| json!({"as": "kept_sound", "kind": kind});
    let three = vec![
        sound(1, 1, "default", own()),
        sound(1, 2, "keep", own()),
        sound(1, 3, "keep", special("audio_description")),
    ];
    let doc = with_sound(three, json!(["commentary_detected"]));
    page.disc("One track sounds like a commentary", doc, &[&row(2), &row(3)]);
    let menu = |role: Value| two_sounds(json!([exact("menu_on_main", json!({"role": role}))]));
    let without = |why: &str| two_sounds(json!(["no_wanted_audio", exact("no_own_sound", json!({"why": why}))]));
    let unmeasured = |pass: &str, changes: Value| {
        let pass = with(json!({"pass": pass, "streams": [1, 2]}), changes);
        two_sounds(json!([exact("not_measured", json!({"pass": pass}))]))
    };
    page.reasons(vec![
        ("you want the original language, and the disc lacks it", two_sounds(json!(["original_language_missing"]))),
        ("no track has one of your languages", without("none_wanted")),
        ("there are some, and all are left out", without("none_kept")),
        ("nothing else is there in your languages", without("only_special")),
        ("the only track sounds like one", without("may_be_commentary")),
        ("the disc's menu names your only track", without("menu_says_commentary")),
        ("the same, for blind viewers", without("menu_says_for_blind")),
        ("one track may have your language", without("one_without_language")),
        ("the same, for several", without("some_without_language")),
        ("a later track sounds more like the movie than the first one", two_sounds(json!(["audio_reference_unclear"]))),
        ("the disc's menu and lazymkv do not agree", menu(json!("commentary"))),
        ("the same, for blind viewers", menu(json!("audio_description"))),
        ("the same, and the menu names other tracks", menu(json!(null))),
        ("lazymkv could not measure how loud the tracks are", unmeasured("levels", json!({}))),
        ("lazymkv could not compare the tracks", unmeasured("checksums", json!({}))),
        ("the same, and the menu names one of two alike", unmeasured("checksums", json!({"for_menu": true}))),
        (
            "the same, and the menu names both",
            unmeasured("checksums", json!({"for_menu": true, "both_named": true})),
        ),
        ("lazymkv could not read the disc's menu", unmeasured("menu_map", json!({}))),
        ("you answered an earlier copy of the disc", two_sounds(json!(["remembered_streams_differ"]))),
    ]);
    let kept = |kind: &str| {
        Flow::new(with_sound(vec![sound(1, 1, "default", own()), sound(1, 2, "keep", special(kind))], json!([])))
    };
    let mut keeps = two_sounds(json!([]));
    keeps.titles[0].items[1].commentary_stays = true;
    page.answers(vec![
        ("you keep commentaries", Flow::new(keeps), row(2), Does::KeepAsCommentary),
        ("the track is a commentary, and you keep those", kept("commentary"), row(2), Does::KeepAsItIs),
        ("the track is a simpler copy", kept("simpler_copy"), row(2), Does::KeepAsItIs),
        ("the track belongs to a small second picture", kept("picture_in_picture"), row(2), Does::KeepAsItIs),
        ("the track has only music", kept("music_only"), row(2), Does::KeepAsItIs),
        ("the track has no voices", kept("music_and_effects"), row(2), Does::KeepAsItIs),
        ("the track is of a kind that is too new for the app", kept("a new kind"), row(2), Does::KeepAsItIs),
    ]);
}

fn subtitle_tracks(page: &mut Made) {
    page.paragraph("## The subtitles");
    let row = format!("{} sub 9", key(1));
    page.disc("Two tracks do not match", two_that_differ(json!(["subtitle_ambiguous"])), &[&row]);
    page.disc("Two episodes have the same tracks", a_group(), &[]);
    page.paragraph("The answers are the same as above.");
    let pass = |place: u32| json!([exact("not_measured", json!({"pass": {"pass": "subtitles", "streams": [place]}}))]);
    page.reasons(vec![
        (
            "lazymkv has another doubt, about all of several tracks, or it did not write down about which ones",
            subtitles_in_doubt(3, 3),
        ),
        ("the same, about more than one of the tracks, but not all", subtitles_in_doubt(3, 2)),
        ("the same, about one of several tracks", subtitles_in_doubt(3, 1)),
        ("the same, and there is only one track", subtitles_in_doubt(1, 1)),
        ("lazymkv could not read the tracks", two_that_differ(pass(9))),
        ("the same, and it could not count the lines", two_that_differ(pass(40))),
        ("you answered an earlier copy of the disc", two_that_differ(json!(["remembered_streams_differ"]))),
    ]);
    let mut keeps = two_that_differ(json!([]));
    keeps.titles[0].items[0].commentary_stays = true;
    page.answers(vec![("you keep commentaries", Flow::new(keeps), row, Does::KeepAsCommentary)]);
}

/// Two episodes whose one subtitle track is asked about once.
pub(super) fn a_group() -> ReviewDoc {
    let title = |number: u32| {
        let (item, track) = subtitles(number, 9, "regular", 612, "count");
        let line = json!({"season": 1, "episodes": [number], "suggested": false, "fits": true, "file": null});
        with(video(number, 2820, "episode", json!([item])), json!({"tracks": [track], "episode": line}))
    };
    let id = format!("{} sub 9", key(1));
    let mut asked = point("subtitles", Some(1), &[&id], json!(["remembered_streams_differ"]));
    asked["group"] = json!([key(1), key(2)]);
    read(show(json!([asked]), json!([title(1), title(2)])))
}

fn files(page: &mut Made) {
    page.paragraph("## A file in the way");
    let row = format!("{} collision", key(1));
    page.disc("The disc has one movie", file_there(0, Some("2160p 2"), Some(DAY)), &[&row]);
    let gone = || unasked("collision", json!(["path_collision", exact("nothing_there", json!({}))]));
    let titles = |role: &str| json!([video(1, 6360, role, json!([]))]);
    let folder_too = json!([unasked("folder", json!([])), gone()]);
    let mut folder_too = read(movie(folder_too, titles("feature")));
    folder_too.points[0].reasons = vec![ReviewReason::FolderFound];
    page.reasons(vec![
        (
            "the file that was in the way is gone; this stands on the last page, and nothing is asked",
            read(movie(json!([gone()]), titles("feature"))),
        ),
        ("the same, for an episode", read(show(json!([gone()]), titles("episode")))),
        (
            "the same, and the folder is not known yet, or you gave an answer that can change the name or the folder",
            folder_too,
        ),
    ]);
    let there = |others: u32, second: Option<&str>, until: Option<u64>| Flow::new(file_there(others, second, until));
    page.answers(vec![
        ("other videos have such a number already", there(0, Some("2160p 8"), Some(DAY)), row.clone(), Does::Both),
        ("lazymkv does not know the number yet", there(0, None, Some(DAY)), row.clone(), Does::Both),
        ("you chose that replaced files are kept for 0 days", there(0, None, None), row.clone(), Does::TheNewOne),
        ("the disc has other videos that you keep", there(1, None, Some(DAY)), row, Does::TheOldOne),
    ]);
}

fn damage(page: &mut Made) {
    page.paragraph("## A damaged copy");
    page.disc("The drive had trouble with the disc", damaged(1, json!(["read_errors"])), &[DAMAGE_ID]);
    page.reasons(vec![
        ("the disc has several videos", damaged(2, json!(["read_errors"]))),
        ("the copy is not complete", damaged(1, json!(["verify_failed"]))),
        ("the same, on a disc with several videos", damaged(2, json!(["verify_failed"]))),
        (
            "the whole disc was copied, and the copy has errors; before you choose the videos, this stands at the \
             question about them",
            damaged(1, json!(["copy_hash_errors"])),
        ),
    ]);
}

fn tracks(page: &mut Made) {
    page.paragraph("## What becomes of each track");
    page.paragraph("The page shows every sound track and every subtitle track with a name and what becomes of it.");
    page.paragraph("### Their names");
    let named = [
        json!({"kind": "audio", "language": "eng", "channels": 8}),
        json!({"kind": "subtitles", "language": "eng", "lines": 1224}),
        json!({"kind": "audio", "language": "qqz", "channels": 6}),
        json!({"kind": "audio", "channels": 2}),
        json!({"kind": "audio", "language": "fra", "channels": 1}),
        json!({"kind": "subtitles", "language": "fra", "lines": 1}),
    ];
    page.list(named.map(|changes| track(&track_with(changes)).name).into_iter().collect(), true);
    let all = |kind: &str, every: Vec<Became>| {
        // The first one is kept, and the player starts with it.
        let first = every.first().cloned().map(|became| (became, true));
        let each = first.into_iter().chain(every.into_iter().map(|became| (became, false)));
        let like = track_with(json!({"kind": kind}));
        each.map(|(became, first)| track(&DocTrack { became, first, ..like.clone() }).became).collect::<Vec<String>>()
    };
    page.paragraph("### Sound");
    page.list(all("audio", became_of(StreamKind::Audio)), false);
    page.paragraph("### Subtitles");
    // A sheet that this version makes says which kind the track is.
    let has_no_kind = |became: &Became| {
        matches!(became, Became::LeftOutSubtitles { why: SubtitleDrop::NotThatKind, role: None, .. })
    };
    let (older, now): (Vec<Became>, Vec<Became>) = became_of(StreamKind::Subtitles).into_iter().partition(has_no_kind);
    page.list(all("subtitles", now), false);
    let subtitles = track_with(json!({"kind": "subtitles"}));
    let rows = older.into_iter().map(|became| {
        let said = page.say(track(&DocTrack { became, ..subtitles.clone() }).became, false);
        let when = "only on a disc that an older lazymkv looked at, which did not write down the kind of the track";
        [said, when.to_string()]
    });
    let rows = rows.collect();
    page.table(SAYS, rows);
    page.paragraph("### When lazymkv does not know");
    page.list(vec![track(&a_track()).became], false);
}

fn lacks(page: &mut Made) {
    page.paragraph("## What is still missing");
    page.paragraph("The page says this when you go on without an answer that lazymkv needs.");
    let one_video = || Flow::new(cards(&[7140], json!([])));
    let three = || Flow::new(three_episodes(json!([])));
    let keys = |numbers: &[u32]| numbers.iter().map(|number| key(*number)).collect::<Vec<String>>();
    let mut other_season = three_episodes(json!([]));
    other_season.titles.iter_mut().filter_map(|title| title.episode.as_mut()).for_each(|line| line.suggested = false);
    let other_season = Flow::new(other_season);
    let mut nothing_kept = one_video();
    nothing_kept.answer(&format!("{} title", key(1)), "not_wanted", By::User).expect("left out");
    // A disc that was planned as a show: what a video is does not stand.
    let mut chosen = cards(&[7140, 7200], json!([]));
    chosen.titles[1].items[0].stands = "episode".to_string();
    let mut versions = Flow::new(cards(&[7140, 7200], json!([])));
    for number in [1, 2] {
        versions.answer(&format!("{} title", key(number)), "cut Extended Cut", By::User).expect("a version");
    }
    let mut movies = Flow::new(cards(&[7140, 7200], json!([])));
    movies.answer(&format!("{} title", key(2)), "feature", By::User).expect("the movie");
    let mut theatrical = Flow::new(cards(&[7140, 7200], json!([])));
    theatrical.answer(&format!("{} title", key(2)), "cut Theatrical Cut", By::User).expect("a version");
    let rows = vec![
        ("no movie or show is picked", one_video(), Missing::Identity),
        ("no folder is picked", one_video(), Missing::Folder),
        ("the set-up has no folder for movies", one_video(), Missing::NoLibraryFolder(Kind::Movie)),
        ("the set-up has no folder for shows", three(), Missing::NoLibraryFolder(Kind::Tv)),
        ("the season is empty", three(), Missing::Season),
        ("a video has no number", three(), Missing::Episodes(keys(&[2]))),
        ("several videos have none", three(), Missing::Episodes(keys(&[2, 3]))),
        ("you changed the season, and a video keeps its old one", other_season.clone(), Missing::Episodes(keys(&[2]))),
        ("the same, for several videos", other_season, Missing::Episodes(keys(&[2, 3]))),
        ("no video is the movie", nothing_kept, Missing::Video),
        ("the movie is chosen, and other videos have no answer", Flow::new(chosen), Missing::Video),
        ("every video of a show's disc is left out", three(), Missing::Video),
        ("two versions have one name", versions, Missing::SameName(keys(&[1, 2]))),
        ("you chose two videos as the movie", movies, Missing::SameName(keys(&[1, 2]))),
        ("one video is the movie, and you call a version \"Theatrical\"", theatrical, Missing::SameName(keys(&[1, 2]))),
        ("two videos have one number", three(), Missing::SameName(keys(&[1, 2]))),
        ("nothing is chosen for a file in the way", one_video(), Missing::FileInTheWay(key(1))),
        ("the same, on a disc with several videos", three(), Missing::FileInTheWay(key(2))),
        ("all of the movie's own sound is left out", one_video(), Missing::OwnSound(key(1))),
        ("the same, on a disc with several videos", three(), Missing::OwnSound(key(2))),
        (
            "nothing is chosen for a video whose number or length may be wrong",
            one_video(),
            Missing::Choice(format!("{} title", key(1))),
        ),
        ("the same, on a disc with several videos", three(), Missing::Choice(format!("{} episode", key(2)))),
        ("nothing is chosen for a copy that may be damaged", one_video(), Missing::Choice(DAMAGE_ID.to_string())),
        ("nothing is chosen for a movie that is too short", one_video(), Missing::Choice(WHOLE_ID.to_string())),
    ];
    let mut cells = Vec::new();
    for (when, flow, lacks) in rows {
        cells.push([page.say(missing(&flow, &lacks), false), when.to_string()]);
    }
    page.table(SAYS, cells);
}

fn refusals(page: &mut Made) {
    page.paragraph("## When an answer is not taken");
    page.paragraph(
        "Most of these are rare, since the page offers only what fits. Where a sentence speaks of a video, it stands \
         at that video.",
    );
    let (of_movie, of_show) = (cards(&[7140], json!([])), three_episodes(json!([])));
    let mut cells = Vec::new();
    for code in RefusalCode::ALL {
        let said = refusal(&of_movie, *code, None).expect("a sentence");
        let of_a_show = refusal(&of_show, *code, None).expect("a sentence");
        let is_head = *code == RefusalCode::Busy;
        if *code == RefusalCode::NeedsAnAnswer {
            let mut before: Vec<String> = vec![said.clone()];
            for (doc, place, when) in places() {
                let at_the_place = refusal(&doc, *code, Some(&place)).expect("a sentence");
                if !before.contains(&at_the_place) {
                    before.push(at_the_place.clone());
                    cells.push([page.say(at_the_place, false), when.to_string()]);
                }
            }
        }
        cells.push([page.say(said.clone(), is_head), when_refused(*code).to_string()]);
        if of_a_show != said {
            cells.push([page.say(of_a_show, is_head), "the same, for a show".to_string()]);
        }
    }
    page.table(SAYS, cells);
    page.paragraph("## When a finished movie can't be changed any more");
    page.list(causes().iter().map(not_changeable).collect(), false);
}
