//! The page of words that the owner reads, `docs/phase5/review-words.md`: made-up discs, a real `Flow` over each, and
//! what `review_words` says of them. Only the tests have it, so no program that is given out holds the made-up discs.
//! The lists of what there is (`every_does` and the like) stand beside a `match` without an arm for the rest: a new
//! variant does not compile until it is listed, and so read.

use serde_json::{json, Value};

use super::{also, asks, choice, missing, not_changeable, refusal, track, video as video_name, why};
use crate::lookup::{DescriptionKind, Kind};
use crate::menu::AudioRole;
use crate::refusal::RefusalCode;
use crate::review_doc::{ReviewDoc, DOC_FORMAT, FOLDER_ID, IDENTITY_ID};
use crate::review_facts::{Became, DocTrack, Fact, NotChangeable};
use crate::review_flow::{By, Does, Field, Flow, Missing, Question, COPIED_ID, DAMAGE_ID, WHOLE_ID};
use crate::tracks::audio::AudioDrop;
use crate::tracks::subtitle::SubtitleDrop;
use crate::tracks::{SoundKind, SubtitleRole};

pub(super) const MOVIE: &str = "Seven Quiet Kettles";
const SHOW: &str = "Marmalade Station";
/// 5 January of a made-up year.
const DAY: u64 = 1_799_150_400;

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
fn with(mut doc: Value, changes: Value) -> Value {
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

/// A subtitle track's item and the track.
fn subtitles(number: u32, place: u32, stands: &str, lines: u32) -> (Value, Value) {
    let id = format!("sub {place}");
    let answers = json!(["regular", "sdh", "forced", "special", "commentary", "drop"]);
    let own = with(item(number, &id, "subtitle", stands, answers), json!({"stream": place, "in_doubt": true}));
    let became = json!({"as": "kept_subtitles", "role": stands, "how": "count"});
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
fn with_tracks(kind: &str, tracks: Vec<(Value, Value)>, facts: Value) -> ReviewDoc {
    let (items, tracks): (Vec<Value>, Vec<Value>) = tracks.into_iter().unzip();
    let ids: Vec<String> = items.iter().filter_map(|item| Some(item["id"].as_str()?.to_string())).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let title = with(video(1, 6360, "feature", json!(items)), json!({"tracks": tracks}));
    read(movie(json!([point(kind, Some(1), &ids, facts)]), json!([title])))
}

pub(super) fn with_sound(tracks: Vec<(Value, Value)>, facts: Value) -> ReviewDoc {
    with_tracks("audio", tracks, facts)
}

fn with_subtitles(facts: Value) -> ReviewDoc {
    with_tracks("subtitles", vec![subtitles(1, 9, "regular", 1224), subtitles(1, 10, "regular", 1410)], facts)
}

/// Two sound tracks: the movie's own, and one that may be a commentary.
fn two_sounds(facts: Value) -> ReviewDoc {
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

/// Videos of a movie's disc with these lengths in seconds, the first one the movie.
fn cards(lengths: &[u32], facts: Value) -> Value {
    let ids: Vec<String> = (1..).zip(lengths).map(|(number, _)| format!("{} title", key(number))).collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
    let title = |(number, seconds): (u32, &u32)| {
        let role = if number == 1 { "feature" } else { "not_wanted" };
        video(number, *seconds, role, json!([row(number, role)]))
    };
    let titles: Vec<Value> = (1..).zip(lengths).map(title).collect();
    movie(json!([point("titles", None, &ids, facts)]), json!(titles))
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

fn unknown_disc() -> ReviewDoc {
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
fn too_long_for_the_disc() -> ReviewDoc {
    let mut doc = movie(json!([point("identity", None, &["identity"], json!([]))]), json!([]));
    doc["identity"]["short"] = json!({"seconds": 6360, "runtime_min": 179});
    read(doc)
}

fn folders(changes: Value, facts: Value) -> ReviewDoc {
    let folder = with(json!({"new": format!("{MOVIE} (1994)")}), changes);
    read(with(movie(json!([point("folder", None, &["folder"], facts)]), json!([])), json!({"folder": folder})))
}

/// The movie with a file in its way; `others`: how many more videos of the disc are kept.
fn file_there(others: u32, second: Option<&str>, until: Option<u64>) -> ReviewDoc {
    let id = format!("{} collision", key(1));
    let title = |number: u32| match number {
        1 => video(1, 6360, "feature", json!([row(1, "feature"), file(1, "2160p", second)])),
        _ => video(number, 6900, "cut Extended Cut", json!([row(number, "cut Extended Cut")])),
    };
    let titles: Vec<Value> = (1..=others + 1).map(title).collect();
    let points = json!([point("collision", Some(1), &[&id], json!(["path_collision"]))]);
    read(with(movie(points, json!(titles)), json!({"aside_until_unix": until})))
}

fn damaged(videos: u32, facts: Value) -> ReviewDoc {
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

fn became_of_sound() -> Vec<Became> {
    let kinds = std::iter::once(None).chain(SoundKind::ALL.map(Some));
    let kept = kinds.map(|kind| Became::KeptSound { kind });
    kept.chain(audio_drops().into_iter().map(|why| Became::LeftOutSound { why, by_rules: false })).collect()
}

fn became_of_subtitles() -> Vec<Became> {
    let kept = |role: SubtitleRole, commentary: bool| {
        Became::KeptSubtitles { role, commentary, how: "count".to_string(), by_rules: false }
    };
    let roles = SubtitleRole::ALL.map(|role| kept(role, false)).into_iter().chain([kept(SubtitleRole::Special, true)]);
    roles.chain(subtitle_drops().into_iter().map(|why| Became::LeftOutSubtitles { why, by_rules: false })).collect()
}

pub(super) fn every_became() -> Vec<Became> {
    became_of_sound().into_iter().chain(became_of_subtitles()).chain([Became::Other]).collect()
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
        Missing::OwnSound(_) => None,
    };
    std::iter::successors(Some(Missing::Identity), next).collect()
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
        RefusalCode::NeedsAnAnswer => "a video has no answer",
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
}

const SAYS: [&str; 2] = ["What it says", "When"];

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
    /// the question's only one has a line above its answers that says what they are for.
    fn disc(&mut self, about: &str, doc: ReviewDoc, fields: &[&str]) {
        self.flow(about, &Flow::new(doc), fields);
    }

    fn flow(&mut self, about: &str, flow: &Flow, fields: &[&str]) {
        let question = flow.questions().into_iter().next().expect("a question");
        self.paragraph(&format!("### {about}"));
        let asked = self.say(asks(flow, &question), true);
        self.paragraph(&format!("**{asked}**"));
        for said in reasons_of(flow, &question).into_iter().chain(also(flow, &question)) {
            let said = self.say(said, false);
            self.paragraph(&said);
        }
        for id in fields {
            let field = question.fields.iter().find(|field| field.id == *id).unwrap_or_else(|| panic!("no {id}"));
            if let Some(above) = self.above(flow, field) {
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

    /// The video or the track that the answers of `field` are for.
    fn above(&mut self, flow: &Flow, field: &Field) -> Option<String> {
        let (title, item) = super::item_of(flow.doc(), &field.id)?;
        if let Some(found) = title.tracks.iter().find(|each| Some(each.stream) == item.stream) {
            let said = track(found);
            return Some(format!("*{}.* {}", self.say(said.name, true), self.say(said.became, false)));
        }
        let of_a_file = field.id.ends_with("collision");
        let name = video_name(flow.doc(), &title.key);
        (!of_a_file).then(|| format!("*{name}, {}*", super::length(title.seconds.unwrap_or_default())))
    }

    /// A table of what else a question says: for each sheet its sentences, and when they are said.
    fn reasons(&mut self, rows: Vec<(&str, ReviewDoc)>) {
        self.paragraph("### Other reasons it gives");
        let mut cells = Vec::new();
        for (when, doc) in rows {
            let said: Vec<String> = super::facts(&doc).filter_map(|fact| why(&doc, fact)).collect();
            assert!(!said.is_empty(), "nothing is said when {when}");
            let said: Vec<String> = said.into_iter().map(|each| self.say(each, false)).collect();
            cells.push([said.join(" "), when.to_string()]);
        }
        self.table(SAYS, cells);
    }

    /// A table of single answers of the question, as (the sheet, the field, what the answer does, when it is there).
    fn answers(&mut self, rows: Vec<(&str, Flow, String, Does)>) {
        self.paragraph("### Other answers it has");
        let mut cells = Vec::new();
        for (when, flow, id, does) in rows {
            let field = flow.questions().into_iter().flat_map(|question| question.fields).find(|field| field.id == id);
            let field = field.unwrap_or_else(|| panic!("no {id}"));
            let each = field.choices.iter().find(|each| each.does == does).expect("the answer");
            let [head, more] = self.answer(&flow, &field, each);
            cells.push([head, more, when.to_string()]);
        }
        self.table(["Answer", "Under it", "When"], cells);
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

fn reasons_of(flow: &Flow, question: &Question) -> Vec<String> {
    question.facts.iter().filter_map(|fact| why(flow.doc(), fact)).collect()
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
         answers. The tables after that have what else the question can say, and when.",
    );
    page.paragraph(&format!(
        "The movie \"{MOVIE}\" and the show \"{SHOW}\" are made up. Names, lengths, numbers and days are those of your \
         own disc. For a show, a sentence says \"the show\" where it says \"the movie\" here. A \
         sentence about several videos has a form for one video too. lazymkv takes the names \
         from TMDb (themoviedb.org) and from a list of discs (thediscdb.com), which it calls \"the disc list\".",
    ));
    page.paragraph(
        "Not here are the buttons, the hints beside a field and the last page, \"Look it over\". They come with the \
         page itself.",
    );
    page.paragraph("## When there is nothing special to ask");
    page.paragraph(
        "Then the last page opens at once, with this sentence. It also stands for a reason that is too new for the \
         app.",
    );
    let general = why(&unknown_disc(), &Fact::Other).into_iter().collect();
    page.list(general, false);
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
    page.reasons(vec![("lazymkv has a guess", read(unsure))]);
}

fn folder(page: &mut Made) {
    page.paragraph("## The folder");
    let name = format!("{MOVIE} (1994)");
    let one = json!({"found": [{"name": name}], "new": format!("{name} {{tmdb-900001}}")});
    page.disc(
        "Your library has a folder with nearly the same name",
        folders(one, json!(["folder_found", {"what": "folders_found", "count": 1}])),
        &[FOLDER_ID],
    );
    let used = json!([{"name": format!("{MOVIE} (1995)")}, {"name": MOVIE, "used_for": "Kettles at Sea"}]);
    let gone = json!({"found": used, "gone": "Kettles", "new": name});
    page.disc(
        "You picked a folder before, and it is gone",
        folders(gone, json!(["folder_found", {"what": "folder_gone", "name": "Kettles"}])),
        &[FOLDER_ID],
    );
    page.reasons(vec![
        ("there are several such folders", folders(json!({}), json!([{"what": "folders_found", "count": 3}]))),
        (
            "the library does not answer; this stands on the last page, and nothing is asked",
            folders(json!({}), json!([{"what": "folders_not_listed"}])),
        ),
    ]);
}

fn episodes(page: &mut Made) {
    page.paragraph("## The episodes");
    let row = |number: u32| format!("{} episode", key(number));
    let left_out = json!({"what": "left_out", "titles": [key(4), key(5)], "plays_all": [key(6)]});
    page.disc("lazymkv proposes a number for each video", three_episodes(json!(["tv_unmapped", left_out])), &[&row(2)]);
    let one = |fact: Value| three_episodes(json!([fact]));
    let unlisted = |season: u32, episodes: Value, listed: Value| {
        one(exact("unlisted", json!({"held": {"season": season, "episodes": episodes, "listed": listed}})))
    };
    let misnumbered = |episodes: Value, fitting: Value, taken: Value| {
        let held = json!({"season": 1, "episodes": episodes, "name": "The Long Way Home", "fitting": fitting});
        one(exact("misnumbered", json!({"held": held, "taken": taken})))
    };
    let off = |episodes: Value, seconds: u32, listed: u32| {
        let held = json!({"season": 1, "episodes": episodes, "seconds": seconds, "listed_min": listed});
        one(exact("length_off", json!({"held": held})))
    };
    let out = |titles: Value, plays_all: Value| {
        one(json!({"what": "left_out", "titles": titles, "plays_all": plays_all}))
    };
    let single = json!([video(1, 2820, "episode", json!([]))]);
    page.reasons(vec![
        ("the disc has one video", read(show(json!([point("titles", None, &[], json!(["tv_unmapped"]))]), single))),
        ("the number is not on TMDb's list; at the video", unlisted(1, json!([14]), json!(3))),
        ("the same, in another season than the one above the videos", unlisted(2, json!([14]), json!(3))),
        ("the same, for two episodes in one video", unlisted(2, json!([13, 14]), json!(13))),
        ("the same, for the specials", unlisted(0, json!([9]), json!(3))),
        ("TMDb does not know the season", unlisted(7, json!([1]), json!(null))),
        ("the name belongs to another number; at the video", misnumbered(json!([1]), json!([11]), json!([]))),
        ("the same, and you have that episode", misnumbered(json!([1]), json!([11]), json!([11]))),
        ("the video is much shorter or longer than its episode; at the video", off(json!([1]), 720, 47)),
        ("the same, for two episodes in one video", off(json!([1, 2]), 2820, 94)),
        ("lazymkv cannot say which video has such a number", one(json!("episode_unlisted"))),
        ("lazymkv cannot say which video has such a name", one(json!("episode_misnumbered"))),
        ("lazymkv cannot say which video has such a length", one(json!("episode_length_off"))),
        ("some videos look like extras; above the videos", out(json!([key(4)]), json!([]))),
        ("one video repeats the others; above the videos", out(json!([]), json!([key(4)]))),
        ("the whole disc was copied", one(json!({"what": "copied_whole"}))),
    ]);
    let typed = |word: &str| {
        let mut flow = Flow::new(three_episodes(json!(["tv_unmapped"])));
        flow.answer(&row(1), word, By::User).expect("a number");
        flow
    };
    page.answers(vec![
        ("you type a number that TMDb does not have", typed("14"), row(1), Does::Episode),
        ("you type a number of another season", typed("s2e5"), row(1), Does::Episode),
        ("the video has no number", typed("not_wanted"), row(1), Does::Episode),
    ]);
}

fn versions(page: &mut Made) {
    page.paragraph("## The versions of a movie");
    let row = |number: u32| format!("{} title", key(number));
    let alike = cards(&[7140, 7200], json!(["title_ambiguous"]));
    let extras: Vec<Value> = (7..=9).map(|number| json!({"key": key(number), "scan_title": number})).collect();
    page.disc("Two videos could be the movie", read(with(alike, json!({"extras": extras}))), &[&row(1)]);
    page.paragraph("After \"called\" stands a field for the name of the version, such as Extended Cut.");
    let short = |long: Value| json!({
        "what": "short_movie", "held": {"seconds": 6360, "runtime_min": 179}, "long_enough": long,
    });
    page.disc(
        "The disc is much shorter than the movie",
        read(cards(&[6360], json!(["film_too_short", short(json!([]))]))),
        &[WHOLE_ID],
    );
    let two = |facts: Value| read(cards(&[7140, 7200], facts));
    let one_name = json!({"what": "one_name", "titles": [key(1), key(2)]});
    let left_behind = json!([short(json!(["title07"])), {"what": "not_copied", "count": 1, "kind": "tv"}]);
    page.reasons(vec![
        ("the videos show different things", two(json!(["multiple_features"]))),
        ("lazymkv found another version without a name", two(json!(["unnamed_cut"]))),
        ("two videos would be one file", two(json!([one_name]))),
        (
            "the chosen video is much shorter than the movie, and another one is not",
            read(cards(&[6360, 600, 10_740], json!([short(json!([key(3)]))]))),
        ),
        ("the same, and the longer one was not copied", read(cards(&[6360], json!([short(json!(["title07"]))])))),
        ("the same, on a disc that was copied as a show", read(cards(&[6360], left_behind))),
        ("the disc is too short, and the app has no lengths to show", two(json!(["film_too_short"]))),
        ("the whole disc was copied", two(json!([{"what": "copied_whole"}]))),
        ("the same, and you keep extras", two(json!([{"what": "left_open_is_extra"}]))),
    ]);
    let mut keeps_extras = cards(&[7140, 600], json!(["title_ambiguous"]));
    keeps_extras["titles"][1]["items"][0]["answers"] = json!(["feature", "cut", "extra", "not_wanted"]);
    page.answers(vec![("you keep extras", Flow::new(read(keeps_extras)), row(2), Does::Extra)]);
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
    let without = |why: &str| two_sounds(json!([exact("no_own_sound", json!({"why": why}))]));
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
        ("the same", without("menu_says_for_blind")),
        ("the disc does not name one track's language", without("one_without_language")),
        ("the disc does not name several tracks' languages", without("some_without_language")),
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
        ("the track is a simpler copy", kept("simpler_copy"), row(2), Does::KeepAsItIs),
        ("the track belongs to a small second picture", kept("picture_in_picture"), row(2), Does::KeepAsItIs),
        ("the track has no voices", kept("music_and_effects"), row(2), Does::KeepAsItIs),
        ("the track is of a kind that is too new for the app", kept("a new kind"), row(2), Does::KeepAsItIs),
    ]);
}

fn subtitle_tracks(page: &mut Made) {
    page.paragraph("## The subtitles");
    let row = format!("{} sub 9", key(1));
    page.disc("Two tracks do not match", with_subtitles(json!(["subtitle_ambiguous"])), &[&row]);
    page.disc("Two episodes have the same tracks", a_group(), &[]);
    page.paragraph("The answers are the same as above.");
    let pass = |place: u32| json!({"pass": {"pass": "subtitles", "streams": [place]}});
    let one = with_tracks("subtitles", vec![subtitles(1, 9, "regular", 1224)], json!(["subtitle_ambiguous"]));
    page.reasons(vec![
        ("one track alone is not clear", one),
        ("lazymkv could not read the tracks", with_subtitles(json!([exact("not_measured", pass(9))]))),
        ("the same, and it could not count the lines", with_subtitles(json!([exact("not_measured", pass(40))]))),
        ("you answered an earlier copy of the disc", with_subtitles(json!(["remembered_streams_differ"]))),
    ]);
    let mut keeps = with_subtitles(json!([]));
    keeps.titles[0].items[0].commentary_stays = true;
    page.answers(vec![("you keep commentaries", Flow::new(keeps), row, Does::KeepAsCommentary)]);
}

/// Two episodes whose one subtitle track is asked about once.
fn a_group() -> ReviewDoc {
    let title = |number: u32| {
        let (item, track) = subtitles(number, 9, "regular", 612);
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
    let gone = json!(["path_collision", exact("nothing_there", json!({}))]);
    let nothing = movie(
        json!([point("collision", Some(1), &[], gone)]),
        json!([video(1, 6360, "feature", json!([]))]),
    );
    page.reasons(vec![(
        "the file that was in the way is gone; this stands on the last page, and nothing is asked",
        read(nothing),
    )]);
    let unknown = || Flow::new(file_there(1, None, None));
    page.answers(vec![
        ("lazymkv does not know the number yet", unknown(), row.clone(), Does::Both),
        ("lazymkv does not know the day yet", unknown(), row.clone(), Does::TheNewOne),
        ("the disc has other videos that you keep", unknown(), row, Does::TheOldOne),
    ]);
}

fn damage(page: &mut Made) {
    page.paragraph("## A damaged copy");
    page.disc("The drive had trouble with the disc", damaged(1, json!(["read_errors"])), &[DAMAGE_ID]);
    page.reasons(vec![
        ("the disc has several videos", damaged(2, json!(["read_errors"]))),
        ("the copy is not complete", damaged(1, json!(["verify_failed"]))),
        ("the same, on a disc with several videos", damaged(2, json!(["verify_failed"]))),
        ("the copy of the whole disc has errors", damaged(1, json!(["copy_hash_errors"]))),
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
    page.list(all("audio", became_of_sound()), false);
    page.paragraph("### Subtitles");
    page.list(all("subtitles", became_of_subtitles()), false);
    page.paragraph("### When lazymkv does not know");
    page.list(vec![track(&a_track()).became], false);
}

fn lacks(page: &mut Made) {
    page.paragraph("## What is still missing");
    page.paragraph("The page says this when you go on without an answer that lazymkv needs.");
    let one_video = || Flow::new(read(cards(&[7140], json!([]))));
    let three = || Flow::new(three_episodes(json!([])));
    let keys = |numbers: &[u32]| numbers.iter().map(|number| key(*number)).collect::<Vec<String>>();
    let mut other_season = three_episodes(json!([]));
    other_season.titles.iter_mut().filter_map(|title| title.episode.as_mut()).for_each(|line| line.suggested = false);
    let other_season = Flow::new(other_season);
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
        ("every video of a movie's disc is left out", one_video(), Missing::Video),
        ("every video of a show's disc is left out", three(), Missing::Video),
        ("two versions have one name", one_video(), Missing::SameName(keys(&[1, 2]))),
        ("two videos have one number", three(), Missing::SameName(keys(&[1, 2]))),
        ("nothing is chosen for a file in the way", one_video(), Missing::FileInTheWay(key(1))),
        ("the same, on a disc with several videos", three(), Missing::FileInTheWay(key(2))),
        ("all of the movie's own sound is left out", one_video(), Missing::OwnSound(key(1))),
        ("the same, on a disc with several videos", three(), Missing::OwnSound(key(2))),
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
    let (of_movie, of_show) = (read(cards(&[7140], json!([]))), three_episodes(json!([])));
    let mut cells = Vec::new();
    for code in RefusalCode::ALL {
        let said = refusal(&of_movie, *code).expect("a sentence");
        let of_a_show = refusal(&of_show, *code).expect("a sentence");
        let is_head = *code == RefusalCode::Busy;
        cells.push([page.say(said.clone(), is_head), when_refused(*code).to_string()]);
        if of_a_show != said {
            cells.push([page.say(of_a_show, is_head), "the same, for a show".to_string()]);
        }
    }
    page.table(SAYS, cells);
    page.paragraph("## When a finished movie can't be changed any more");
    page.list(causes().iter().map(not_changeable).collect(), false);
}
