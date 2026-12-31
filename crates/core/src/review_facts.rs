//! The facts beside the sentences of the review document (the review page's design, part 9): what a sentence is about,
//! as values, so that the desktop app can say it in its own words. `lazymkvctl review` goes on saying the sentences. A
//! fact is made where its sentence is made and from the same values, so the two cannot differ. Names in it are as TMDb,
//! TheDiscDB, the disc or the library have them, so whoever prints one cleans it (`review_doc::shown_text`). Pure.
//! Def: the review page's answers, task 4. Use: `review_doc`, `review_tv`, `review_cuts`, the desktop app.

use serde::de::{Deserialize, DeserializeOwned, Deserializer};

use crate::codec::ObjectAudio;
use crate::decision::{FileDecision, MisnumberedEpisode, UnlistedEpisode};
use crate::disc::{Stream, StreamKind, Title};
use crate::keep::MissingPass;
use crate::lookup::Kind;
use crate::menu::AudioRole;
use crate::plan::guards::{OffLength, ShortFilm};
use crate::review::ReviewReason;
use crate::review_doc::{can_be_kept, counts_as_english, first_sound, RipCheck, WhatToKeep};
use crate::tracks::audio::{AudioDecision, AudioDrop};
use crate::tracks::layout::language_tag;
use crate::tracks::subtitle::SubtitleDrop;
use crate::tracks::{SoundKind, SubtitleRole};

/// What one sentence of a point is about. `title` and `titles` are title keys. Written with its kind under "what".
/// Def: the review page's answers, task 4. Use: `Point.facts`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "what", rename_all = "snake_case")]
pub enum Fact {
    /// A review reason of the point, and the title that a title's own point is about. Where a sentence says the reason
    /// more exactly, the fact for that one stands beside it.
    Reason {
        reason: ReviewReason,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
    },
    /// The disc holds far less than the movie. `long_enough` names the titles of the disc that are long enough to be it
    /// and are not filed as it; `held` then has the length of the title that is. One that was not copied has no key and
    /// is not on the sheet: it is named `title<NN>`, by its number in the scan.
    ShortMovie {
        held: ShortFilm,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        long_enough: Vec<String>,
    },
    /// TMDb's season does not list the episode number of a title.
    Unlisted { title: String, held: UnlistedEpisode },
    /// TMDb gives the name of a title's episode to another number. `taken`: which of the numbers that the sheet
    /// proposes for the title another disc of the season has already.
    Misnumbered {
        title: String,
        held: MisnumberedEpisode,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        taken: Vec<u32>,
    },
    /// A title's length is far from what TMDb gives for its episode.
    LengthOff { title: String, held: OffLength },
    /// These titles would be filed under one name.
    OneName { titles: Vec<String> },
    /// The library folder that the user picked is not there any more.
    FolderGone { name: String },
    /// How many folders of the library look like this movie or show.
    FoldersFound { count: u32 },
    /// The folders cannot be shown; an approval looks for them again.
    FoldersNotListed,
    /// No library folder is set for the kind of the sheet, so nothing was filed.
    NoLibraryFolder { kind: Kind },
    /// So many titles of the right length were not copied, because the disc was copied as `kind`, which is not the kind
    /// of the sheet.
    NotCopied { count: u32, kind: Kind },
    /// Nothing is at the title's path any more.
    NothingThere { title: String },
    /// A check that was due for a title's tracks has no result, so nobody knows what it would have said.
    NotMeasured { title: String, pass: MissingPass },
    /// The disc's menu says that the main sound track is something else; None: the menu names other tracks, and without
    /// those another one would be the main track.
    MenuOnMain {
        title: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<AudioRole>,
    },
    /// Why a title would have no sound of its own in a wanted language.
    NoOwnSound { title: String, why: NoOwnSound },
    /// The disc was copied whole, and nothing is taken out of the copy before the user says what is what.
    CopiedWhole,
    /// After such a copy a title that is left open is kept as an extra.
    LeftOpenIsExtra,
    /// An approval without an answer files the movie as it stands.
    FilesAsItStands,
    /// The titles that a show's sheet suggests to leave out: `titles` look like special features, `plays_all` repeat
    /// other titles. One that is suggested as an extra is not among them.
    LeftOut {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        titles: Vec<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        plays_all: Vec<String>,
    },
    /// A fact of a newer engine that this version cannot read.
    #[serde(other)]
    Other,
}

impl Fact {
    /// A fact for each of `reasons`, of the title `title` or of the whole job.
    pub(crate) fn of(reasons: &[ReviewReason], title: Option<&str>) -> Vec<Fact> {
        let fact = |reason: &ReviewReason| Fact::Reason { reason: *reason, title: title.map(str::to_string) };
        reasons.iter().map(fact).collect()
    }

    /// The key of the one title that this is about; None for a fact of several titles or of the job. Use:
    /// `review_flow`.
    pub(crate) fn title(&self) -> Option<&str> {
        match self {
            Fact::Reason { title, .. } => title.as_deref(),
            Fact::Unlisted { title, .. }
            | Fact::Misnumbered { title, .. }
            | Fact::LengthOff { title, .. }
            | Fact::NothingThere { title }
            | Fact::NotMeasured { title, .. }
            | Fact::MenuOnMain { title, .. }
            | Fact::NoOwnSound { title, .. } => Some(title),
            _ => None,
        }
    }

    /// Whether this says of its title what `other` says of its own. Only for what the points about tracks say, which
    /// one question asks of several episodes. Use: `review_flow`.
    pub(crate) fn says_the_same(&self, other: &Fact) -> bool {
        match (self, other) {
            (Fact::Reason { reason: a, .. }, Fact::Reason { reason: b, .. }) => a == b,
            (Fact::NotMeasured { pass: a, .. }, Fact::NotMeasured { pass: b, .. }) => a == b,
            (Fact::MenuOnMain { role: a, .. }, Fact::MenuOnMain { role: b, .. }) => a == b,
            (Fact::NoOwnSound { why: a, .. }, Fact::NoOwnSound { why: b, .. }) => a == b,
            _ => self == other,
        }
    }
}

/// Why a title would have no sound of its own, one for each text of no_wanted_audio. Def: the review page's answers,
/// task 4. Use: `Fact::NoOwnSound`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoOwnSound {
    /// No track is in a wanted language, and none is without a language.
    NoneWanted,
    /// Tracks in a wanted language, or without a language, were left out for more than their language.
    NoneKept,
    /// What there is in a wanted language is a commentary or another special track.
    OnlySpecial,
    /// The one track in a wanted language may be a commentary.
    MayBeCommentary,
    /// One track without a language is kept.
    OneWithoutLanguage,
    /// Several are.
    SomeWithoutLanguage,
    /// The disc's menu calls the only track in a wanted language a commentary.
    MenuSaysCommentary,
    /// The disc's menu calls it a track for blind viewers.
    MenuSaysForBlind,
}

/// One sound or subtitle track of a title and what becomes of it, also of one that no question is about. An item finds
/// its track by the stream. Def: the review page's answers, task 4. Use: `DocTitle.tracks`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DocTrack {
    /// The scan's stream number.
    pub stream: u32,
    pub kind: StreamKind,
    /// The code of the language that the finished file gives the track: the scan's, "eng" for a kept subtitle track
    /// without one that the rules take for English, which its name in the file says, and None for no language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The name of the format that the copied file has the track in ("Dolby Digital", "PGS").
    pub codec: String,
    #[serde(default, deserialize_with = "read_or_default", skip_serializing_if = "Option::is_none")]
    pub object: Option<ObjectAudio>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u32>,
    /// How many lines a kept subtitle track has, when that is known. The decision counts none that is left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<usize>,
    #[serde(default, deserialize_with = "read_or_default")]
    pub became: Became,
    /// Whether the player starts with this track, among those of its kind.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first: bool,
    /// The track's place in the FINISHED file among those of its kind, from 1, which is the order a player lists them
    /// in (RF-E16). A sound track that is left out, and that an answer can keep, has the place that "keep" gives it.
    /// None for one that no answer keeps, and for a subtitle track that is left out, whose place depends on the word
    /// that keeps it. `place` is another number: where the track stands in the staged file, which has the disc's order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<u32>,
    /// The track's place in the copied file among those of its kind, from 1, for a player that plays that file; not
    /// `order`. The engine puts it in, only for a finished rip whose tracks all matched the scan, and never for a disc
    /// that was copied whole (RF-R11); `document` gives None. Without it nothing says which track of the file this is,
    /// so no player can be told to start with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<u32>,
}

/// What the decision made of a track. `by_rules`: the rules did, and not a word of the user's for this track. For one
/// that is left out it is `Item.out_by_rules`, so it is true also where the user called the track a commentary and the
/// answers leave those out. It is false for every track of a job from before the questions on what to keep, whoever
/// decided. Written with its kind under "as". Def: the review page's answers, task 4. Use: `DocTrack.became`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "as", rename_all = "snake_case")]
pub enum Became {
    /// `kind`: what it is when it is not the movie's own sound.
    KeptSound {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<SoundKind>,
    },
    LeftOutSound {
        why: AudioDrop,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        by_rules: bool,
    },
    /// `how`: `SubtitleTrack.decided_by`. With `by_rules` a "remembered" role is what the rules said at the last rip.
    KeptSubtitles {
        role: SubtitleRole,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        commentary: bool,
        how: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        by_rules: bool,
    },
    /// `role`: what the track is, where that alone is why it is left out (`SubtitleDrop::NotThatKind`).
    LeftOutSubtitles {
        why: SubtitleDrop,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        by_rules: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<SubtitleRole>,
    },
    /// The decision does not say it, or a newer engine says it in a way that this version cannot read.
    #[default]
    #[serde(other)]
    Other,
}

/// Why nothing of a filed job can be changed any more, beside `ReviewDoc.cannot_refile`. Written with its kind under
/// "why". Def: the review page's answers, task 4. Use: `ReviewDoc.not_changeable`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum NotChangeable {
    /// The copy was kept until then and is deleted.
    Kept { until_unix: u64 },
    /// The copy is not there any more.
    Gone,
    /// The staging share does not answer.
    NoAnswer,
    /// The copy was deleted then, to make room for another disc.
    MadeRoom { on_unix: u64 },
    /// A cause of a newer engine, or one whose day this version cannot read.
    #[serde(other)]
    Other,
}

/// `ReviewDoc.not_changeable` of a filed job, for what the engine found of its copy: None while the copy is there.
pub(crate) fn not_changeable(rip: RipCheck<'_>) -> Option<NotChangeable> {
    match rip {
        RipCheck::Kept => None,
        RipCheck::Gone { kept_until_unix: Some(until_unix) } => Some(NotChangeable::Kept { until_unix }),
        RipCheck::Gone { kept_until_unix: None } => Some(NotChangeable::Gone),
        RipCheck::Unanswered(_) => Some(NotChangeable::NoAnswer),
        RipCheck::DeletedEarly { on_unix } => Some(NotChangeable::MadeRoom { on_unix }),
    }
}

/// `DocTitle.tracks` of the title `scanned` with this decision (RF-R9): every sound and subtitle stream of the scan,
/// in the scan's order. What became of one is what the decision says, never the words of an item, and `Other` for a
/// stream that the decision does not name.
pub(crate) fn tracks_of(scanned: &Title, decision: &FileDecision, to_keep: &WhatToKeep) -> Vec<DocTrack> {
    let made = |scan: &Stream| match scan.kind {
        StreamKind::Video => None,
        StreamKind::Audio => Some(sound_track(scan, decision, to_keep)),
        StreamKind::Subtitles => Some(subtitle_track(scan, decision, to_keep)),
    };
    scanned.streams.iter().filter_map(made).collect()
}

/// `scan` with what the scan says of it alone.
fn scanned_track(scan: &Stream) -> DocTrack {
    DocTrack {
        stream: scan.number,
        kind: scan.kind,
        language: language_tag(scan.language.as_deref()),
        codec: scan.file_codec.display.clone(),
        object: scan.codec.object,
        channels: scan.channels,
        lines: None,
        became: Became::Other,
        first: false,
        order: None,
        place: None,
    }
}

/// The place of a kept track in the finished file among those of its kind, from 1.
fn place_in_the_file(scan: &Stream, decision: &FileDecision) -> Option<u32> {
    let mut of_kind = (1..).zip(decision.layout.tracks.iter().filter(|out| out.kind == scan.kind));
    of_kind.find(|(_, out)| out.stream == scan.number).map(|(place, _)| place)
}

/// The place that the answer "keep" gives a sound track that is left out. It makes the track the movie's own sound,
/// which stands behind the rest of that and its simpler copies, and before every other special track
/// (`tracks::audio::add_special`). `Item.order_if_kept` counts those too, which serves as the answer's order but not as
/// a place.
fn place_if_kept(sound: &AudioDecision) -> u32 {
    let own = sound.kept.iter().filter(|kept| matches!(kept.kind, None | Some(SoundKind::SimplerCopy)));
    own.count() as u32 + 1
}

fn sound_track(scan: &Stream, decision: &FileDecision, to_keep: &WhatToKeep) -> DocTrack {
    let sound = &decision.audio;
    let track = scanned_track(scan);
    if let Some(kept) = sound.kept.iter().find(|kept| kept.stream == scan.number) {
        return DocTrack {
            // The decision may know more than the scan: it has read the copied file.
            object: kept.object.or(track.object),
            became: Became::KeptSound { kind: kept.kind },
            first: first_sound(sound) == Some(scan.number),
            order: place_in_the_file(scan, decision),
            ..track
        };
    }
    let Some((_, why)) = sound.dropped.iter().find(|(stream, _)| *stream == scan.number) else { return track };
    let by_rules = to_keep.sound_out_by_rules(scan.number, why, sound);
    let order = can_be_kept(why).then(|| place_if_kept(sound));
    DocTrack { became: Became::LeftOutSound { why: why.clone(), by_rules }, order, ..track }
}

fn subtitle_track(scan: &Stream, decision: &FileDecision, to_keep: &WhatToKeep) -> DocTrack {
    let subtitles = &decision.subtitles;
    let track = scanned_track(scan);
    if let Some(kept) = subtitles.kept.iter().find(|kept| kept.stream == scan.number) {
        let mut in_the_file = decision.layout.tracks.iter().filter(|out| out.kind == StreamKind::Subtitles);
        return DocTrack {
            language: if counts_as_english(kept) { Some("eng".to_string()) } else { track.language },
            lines: kept.events,
            became: Became::KeptSubtitles {
                role: kept.role,
                commentary: kept.commentary,
                how: kept.decided_by.clone(),
                by_rules: to_keep.subtitles_kept_by_rules(kept, subtitles),
            },
            first: in_the_file.any(|out| out.default && out.stream == scan.number),
            order: place_in_the_file(scan, decision),
            ..track
        };
    }
    let Some((_, why)) = subtitles.dropped.iter().find(|(stream, _)| *stream == scan.number) else { return track };
    let by_rules = to_keep.subtitles_out_by_rules(scan.number, why, subtitles);
    let role = to_keep.kind_left_out(why);
    DocTrack { became: Became::LeftOutSubtitles { why: why.clone(), by_rules, role }, ..track }
}

/// A list whose entries are read one by one: None for one that this version cannot read, since a newer engine may
/// know a kind or a word that this one does not (RF-E2).
fn pieces<'de, D: Deserializer<'de>, T: DeserializeOwned>(from: D) -> Result<Vec<Option<T>>, D::Error> {
    let all = Vec::<serde_json::Value>::deserialize(from)?;
    Ok(all.into_iter().map(|each| serde_json::from_value(each).ok()).collect())
}

/// `Point.facts`: one that cannot be read is `Other`.
pub(crate) fn read_facts<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<Fact>, D::Error> {
    Ok(pieces(from)?.into_iter().map(|fact| fact.unwrap_or(Fact::Other)).collect())
}

/// `DocTitle.tracks`: one that cannot be read, as of a kind that nobody knows, is left out.
pub(crate) fn read_tracks<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<DocTrack>, D::Error> {
    Ok(pieces(from)?.into_iter().flatten().collect())
}

/// `ReviewDoc.not_changeable`: a cause that cannot be read is `Other`, since the job can still not be changed.
pub(crate) fn read_cause<'de, D: Deserializer<'de>>(from: D) -> Result<Option<NotChangeable>, D::Error> {
    let cause = Option::<serde_json::Value>::deserialize(from)?;
    Ok(cause.map(|cause| serde_json::from_value(cause).unwrap_or(NotChangeable::Other)))
}

/// One field that cannot be read is what it is without a value, and the others of its track stand.
fn read_or_default<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(from: D) -> Result<T, D::Error> {
    let value = serde_json::Value::deserialize(from)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;
    use crate::keep::Pass;
    use crate::review_doc::{DocTitle, Point};

    /// A point with these facts, as an engine writes it.
    fn point_with(facts: Value) -> Point {
        let point = json!({
            "kind": "titles", "reasons": [], "title_key": null, "sentence": "Titles: nothing.", "answerable": true,
            "items": [], "facts": facts
        });
        serde_json::from_value(point).unwrap()
    }

    /// A title with these tracks, as an engine writes it.
    fn title_with(tracks: Value) -> DocTitle {
        let title = json!({
            "key": "t00-00800", "scan_title": 0, "seconds": 7122, "chapters": 24, "bytes": null, "staged_path": null,
            "final_path": null, "role": "feature", "items": [], "tracks": tracks
        });
        serde_json::from_value(title).unwrap()
    }

    fn title() -> String {
        "t00-00800".to_string()
    }

    /// Each fact as it is written, and read back as it was.
    #[test]
    fn a_fact_is_written_with_its_kind() {
        let pass = MissingPass { pass: Pass::Levels, streams: vec![1, 2], for_menu: false, both_named: false };
        for (fact, written) in [
            (
                Fact::Reason { reason: ReviewReason::NoWantedAudio, title: Some(title()) },
                json!({"what": "reason", "reason": "no_wanted_audio", "title": "t00-00800"}),
            ),
            (
                Fact::Reason { reason: ReviewReason::TitleAmbiguous, title: None },
                json!({"what": "reason", "reason": "title_ambiguous"}),
            ),
            (
                Fact::ShortMovie { held: ShortFilm { seconds: 6360, runtime_min: 179 }, long_enough: vec![] },
                json!({"what": "short_movie", "held": {"seconds": 6360, "runtime_min": 179}}),
            ),
            (Fact::FoldersNotListed, json!({"what": "folders_not_listed"})),
            (Fact::NoLibraryFolder { kind: Kind::Tv }, json!({"what": "no_library_folder", "kind": "tv"})),
            (
                Fact::NotMeasured { title: title(), pass },
                json!({"what": "not_measured", "title": "t00-00800", "pass": {"pass": "levels", "streams": [1, 2]}}),
            ),
            (Fact::MenuOnMain { title: title(), role: None }, json!({"what": "menu_on_main", "title": "t00-00800"})),
            (
                Fact::NoOwnSound { title: title(), why: NoOwnSound::MayBeCommentary },
                json!({"what": "no_own_sound", "title": "t00-00800", "why": "may_be_commentary"}),
            ),
            (
                Fact::LeftOut { titles: vec![], plays_all: vec![title()] },
                json!({"what": "left_out", "plays_all": ["t00-00800"]}),
            ),
        ] {
            assert_eq!(serde_json::to_value(&fact).unwrap(), written);
            assert_eq!(serde_json::from_value::<Fact>(written).unwrap(), fact);
        }
    }

    /// RF-E2: whatever a newer engine says that this version does not know, the document is read, and the other facts
    /// are as they were.
    #[test]
    fn a_kind_nobody_knows_reads_as_other() {
        let known = json!({"what": "reason", "reason": "no_wanted_audio"});
        let point = point_with(json!([
            {"what": "of_tomorrow", "count": [1, 2]},
            known,
            {"what": "reason", "reason": "of_tomorrow"},
            {"what": "not_measured", "title": "t00-00800", "pass": {"pass": "of_tomorrow", "streams": []}},
            {"what": "menu_on_main", "title": "t00-00800", "role": "of_tomorrow"},
            {"what": "no_own_sound", "title": "t00-00800", "why": "of_tomorrow"},
            {"what": "one_name"},
            7
        ]));
        let reason = Fact::Reason { reason: ReviewReason::NoWantedAudio, title: None };
        let expected = [&[Fact::Other, reason][..], &vec![Fact::Other; 6]].concat();
        assert_eq!(point.facts, expected);
        let why: NotChangeable = serde_json::from_value(json!({"why": "of_tomorrow", "until_unix": 7})).unwrap();
        assert_eq!(why, NotChangeable::Other);
    }

    /// A track keeps what can be read of it. One of a kind that nobody knows is no sound and no subtitle track.
    #[test]
    fn a_track_keeps_what_can_be_read_of_it() {
        let tracks = title_with(json!([
            {"stream": 1, "kind": "audio", "language": "eng", "codec": "TrueHD", "object": "Of Tomorrow",
             "channels": 8, "became": {"as": "kept_sound"}, "first": true},
            {"stream": 2, "kind": "audio", "codec": "Dolby Digital",
             "became": {"as": "left_out_sound", "why": {"why": "of_tomorrow"}, "by_rules": true}},
            {"stream": 3, "kind": "of_tomorrow", "codec": "?", "became": {"as": "kept_sound"}},
            {"stream": 4, "kind": "subtitles", "language": "fra", "codec": "PGS", "became": {"as": "of_tomorrow"}},
            {"stream": 5, "kind": "subtitles", "codec": "PGS",
             "became": {"as": "kept_subtitles", "role": "of_tomorrow", "how": "events"}, "place": 1}
        ]))
        .tracks;
        let kept = Became::KeptSound { kind: None };
        let track = |stream: u32, kind: StreamKind, codec: &str, became: Became| DocTrack {
            stream,
            kind,
            language: None,
            codec: codec.to_string(),
            object: None,
            channels: None,
            lines: None,
            became,
            first: false,
            order: None,
            place: None,
        };
        let (eng, fra) = (Some("eng".to_string()), Some("fra".to_string()));
        let (sound, subtitles) = (StreamKind::Audio, StreamKind::Subtitles);
        let expected = [
            DocTrack { language: eng, channels: Some(8), first: true, ..track(1, sound, "TrueHD", kept) },
            track(2, sound, "Dolby Digital", Became::Other),
            DocTrack { language: fra, ..track(4, subtitles, "PGS", Became::Other) },
            DocTrack { place: Some(1), ..track(5, subtitles, "PGS", Became::Other) },
        ];
        assert_eq!(tracks, expected);
    }

    /// A document from before the facts has none, and nothing that is empty is written.
    #[test]
    fn what_is_empty_is_left_out() {
        let (point, title) = (point_with(json!([])), title_with(json!([])));
        let point = serde_json::to_value(point).unwrap();
        assert_eq!(point.get("facts"), None);
        assert!(serde_json::from_value::<Point>(point).unwrap().facts.is_empty());
        let title = serde_json::to_value(title).unwrap();
        assert_eq!(title.get("tracks"), None);
        assert!(serde_json::from_value::<DocTitle>(title).unwrap().tracks.is_empty());
    }
}
