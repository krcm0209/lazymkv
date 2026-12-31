//! Tests of the sheet of a job whose own settings have the answers on what to keep (the what-to-keep design, parts 8
//! and 9; plan 3, Task 7).

use super::*;
use crate::audio::rule::Verdict;
use crate::decision::{decide, remember, DecisionInputs, Made};
use crate::job::{decision_done, reduce, Event};
use crate::keep::{todays_answers, Cuts, Keep, Key, MissingPass, Pass};
use crate::lookup::discdb::{DiscDbRecord, DiscDbTitle};
use crate::lookup::LookupInputs;
use crate::menu::AudioRole;
use crate::plan::movie::LibraryFacts;
use crate::plan::PlanInputs;
use crate::remembered::{matched_titles, signature, By, Remembered};
use crate::subtitle::text::{Decision, Role, COMMENTARY_NOTE};
use crate::tracks::audio::{AudioDrop, AudioFacts, MenuConfirmation, MenuOutcome};
use crate::tracks::subtitle::SubtitleFacts;
use crate::tracks::SoundKind;

/// The key of `Movie`'s one title.
pub(crate) const MOVIE: &str = "t00-00800";
const NO_SOUND: &str = "title t00-00800 would have no sound. Keep at least one of its sound tracks.";
/// The same while another title of the sheet would be filed.
const NO_SOUND_OF_TWO: &str = "title t00-00800 would have no sound. Keep at least one of its sound tracks, or say that \
     the title is not wanted.";
const SPECIAL_ALONE: &str = "title t00-00800 would have only a commentary or another special track, not the movie's \
     own sound. Answer \"keep\" on that track to use it all the same, or keep another one.";
/// How a refusal ends where the title has sound in a language that is not chosen and the sheet does not list it.
const USE_ALL: &str = " To see its sound tracks in other languages too: lazymkvctl review job-1 --all";

pub(super) const SPA_AC3_6CH: &[(u32, &str)] =
    &[(1, "Audio"), (3, "spa"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "640 Kb/s"), (14, "6")];
pub(crate) const GER_AC3_2CH: &[(u32, &str)] =
    &[(1, "Audio"), (3, "deu"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "192 Kb/s"), (14, "2")];
pub(crate) const FRA_AC3_6CH: &[(u32, &str)] =
    &[(1, "Audio"), (3, "fra"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "640 Kb/s"), (14, "6")];
/// A sound track without a language.
pub(super) const NAMELESS_AC3_2CH: &[(u32, &str)] =
    &[(1, "Audio"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, "192 Kb/s"), (14, "2")];
/// The disc's flags of a commentary and of a description for blind viewers, and MakeMKV's of a simpler copy.
pub(crate) const COMMENTARY: &str = "1";
pub(crate) const DESCRIPTION: &str = "4";
pub(crate) const SIMPLER_COPY: &str = "2048";

/// `stream` with these flags.
pub(crate) fn flagged(stream: &[(u32, &'static str)], flags: &'static str) -> Vec<(u32, &'static str)> {
    stream.iter().copied().chain([(22, flags)]).collect()
}

/// Today's rules as a group, with these changes.
pub(crate) fn group(changes: &[(Key, &str)]) -> Keep {
    let mut keep = todays_answers();
    for (key, value) in changes {
        keep.set(*key, Some(value)).unwrap();
    }
    keep
}

pub(crate) fn sound_id(stream: u32) -> String {
    format!("{MOVIE} audio {stream}")
}

pub(super) fn sub_id(stream: u32) -> String {
    format!("{MOVIE} sub {stream}")
}

/// `count` start times, the first at `first` seconds, one every 6 s.
fn times(count: u32, first: f64) -> Vec<f64> {
    (0..count).map(|line| first + 6.0 * f64::from(line)).collect()
}

/// 1,000 lines of dialogue.
pub(crate) fn dialogue() -> Vec<f64> {
    times(1000, 10.0)
}

/// The same dialogue with 200 sounds between its lines.
pub(crate) fn for_the_deaf() -> Vec<f64> {
    let mut all = dialogue();
    all.extend(times(200, 13.0));
    all.sort_by(f64::total_cmp);
    all
}

/// 800 lines, none of which starts with one of the dialogue.
pub(crate) fn other_lines() -> Vec<f64> {
    times(800, 12.5)
}

/// A movie of one title, `MOVIE`, with what a rip measured of it.
pub(crate) struct Movie {
    pub(crate) disc: Disc,
    plan: Plan,
    /// The event times of its subtitle streams.
    pub(crate) events: BTreeMap<u32, Vec<f64>>,
    /// What the disc's menu calls its sound tracks.
    menu: BTreeMap<u32, MenuConfirmation>,
    /// What the content rule heard on its sound tracks, against the track of the second value.
    heard: (BTreeMap<u32, Verdict>, Option<u32>),
    /// The packet MD5 of its sound tracks.
    pub(crate) md5: BTreeMap<u32, String>,
    pub(crate) discdb: Option<DiscDbTitle>,
    text: Option<BTreeMap<u32, Decision>>,
    /// The lines that the file counts of its subtitle streams.
    pub(crate) counts: BTreeMap<u32, Option<usize>>,
    /// The passes that were due and have no result, with the tracks they leave to the user.
    pub(crate) missing: Vec<MissingPass>,
}

impl Movie {
    /// The movie on a Blu-ray with these streams after the picture (stream 0), and a TMDb original language.
    pub(crate) fn of(original: &str, streams: &[&[(u32, &str)]]) -> Movie {
        Movie::on("Blu-ray disc", (16, "00800.mpls"), original, streams)
    }

    /// The same on a DVD.
    fn on_dvd(original: &str, streams: &[&[(u32, &str)]]) -> Movie {
        Movie::on("DVD disc", (24, "01"), original, streams)
    }

    fn on(kind: &str, source: (u32, &str), original: &str, streams: &[&[(u32, &str)]]) -> Movie {
        let picture = std::iter::once(UHD_VIDEO).chain(streams.iter().copied());
        let streams: Vec<(u32, &[(u32, &str)])> = (0..).zip(picture).collect();
        let title: &[(u32, &str)] = &[(8, "24"), (9, "1:58:42"), (11, "40000000000"), source, (26, "1,2,3")];
        let disc = disc(&parse(&scan_text(&[(1, kind)], &[(SCAN_TITLE, title, &streams)]))).unwrap();
        let mut plan = plan(&disc);
        plan.titles[0].key = MOVIE.to_string();
        plan.wanted = wanted_languages(Some(original));
        let (events, menu, heard) = (BTreeMap::new(), BTreeMap::new(), (BTreeMap::new(), None));
        let (md5, counts) = (BTreeMap::new(), BTreeMap::new());
        Movie { disc, plan, events, menu, heard, md5, discdb: None, text: None, counts, missing: Vec::new() }
    }

    /// An English movie with one sound track and, from stream 2 on, English subtitle tracks with these lines.
    fn with_subtitles(events: &[Vec<f64>]) -> Movie {
        let mut streams = vec![ENG_PGS; events.len() + 1];
        streams[0] = ENG_TRUEHD_ATMOS;
        let mut movie = Movie::of("en", &streams);
        movie.events = (2..).zip(events.iter().cloned()).collect();
        movie
    }

    pub(crate) fn calls(mut self, stream: u32, role: AudioRole) -> Movie {
        let (choices, labels) = (vec!["c010".to_string()], vec!["Made-up label".to_string()]);
        self.menu.insert(stream, MenuConfirmation { role, choices, labels });
        self
    }

    /// The movie with a sound track that sounds like people talking over the one of `reference`.
    pub(crate) fn talks_over(mut self, reference: u32, stream: u32) -> Movie {
        self.heard = (BTreeMap::from([(stream, Verdict::Commentary)]), Some(reference));
        self
    }

    /// The held job of a rip under `keep`, with what `earlier` gives under these answers, and with this job's answers.
    pub(crate) fn held(&self, keep: &Keep, earlier: Option<&Remembered>, answers: &Overrides) -> JobRecord {
        self.held_under(Some(keep), earlier, answers)
    }

    /// `held`; without `keep` it is a job from before the choices.
    fn held_under(&self, keep: Option<&Keep>, earlier: Option<&Remembered>, answers: &Overrides) -> JobRecord {
        let settings = settings_of(keep);
        let earlier = earlier.map(|file| file.under(&settings.answers().unwrap(), &self.disc, &self.plan.wanted));
        let matched = earlier.as_deref().map(|file| matched_titles(file, &self.disc)).unwrap_or_default();
        let remembered = matched.get(&SCAN_TITLE);
        let library = LibraryFacts::default();
        let decision = decide(&DecisionInputs {
            plan: &self.plan,
            disc: &self.disc,
            planned: &self.plan.titles[0],
            title: self.disc.title(SCAN_TITLE).unwrap(),
            audio: AudioFacts {
                menu: self.menu.clone(),
                verdicts: self.heard.0.clone(),
                verdict_reference: self.heard.1,
                md5: self.md5.clone(),
                discdb: self.discdb.as_ref(),
                remembered: remembered.map(|title| title.audio.as_slice()),
                ..AudioFacts::default()
            },
            subtitles: SubtitleFacts {
                events: self.events.clone(),
                counts: self.counts.clone(),
                discdb: self.discdb.as_ref(),
                text: self.text.as_ref(),
                remembered: remembered.map(|title| title.subtitles.as_slice()),
                ..SubtitleFacts::default()
            },
            record: None,
            library: &library,
            rip_reviews: Vec::new(),
            read_errors: Vec::new(),
            overrides: Some(answers),
            remembered_differs: false,
            missing: self.missing.clone(),
            folder: None,
            settings: &settings,
        })
        .unwrap();
        let mut held = record(&film_disc());
        held.plan = Some(self.plan.clone());
        held.titles[0].key = MOVIE.to_string();
        held.titles[0].decision = Some(decision);
        held
    }

    /// The held job of a first rip without an answer.
    pub(crate) fn first(&self, keep: &Keep) -> JobRecord {
        self.held(keep, None, &Overrides::default())
    }

    /// The remembered file of `held`, whose reviews asked about `asked` and named what `said` names.
    pub(super) fn file(
        &self,
        held: &JobRecord,
        keep: &Keep,
        answers: &Overrides,
        asked: &[String],
        said: &Answers,
    ) -> Remembered {
        let decision = held.titles[0].decision.clone().unwrap();
        let (asked, named) = (asked.iter().cloned().collect(), said.named.clone());
        let made = Made { earlier: None, keep: Some(keep), asked, named };
        remember("5b0f8a3c9d2e4f6071829a3b4c5d6e7f", &self.disc, &self.plan, &[decision], answers, &made).unwrap()
    }

    fn sheet(&self, held: &JobRecord, keep: &Keep) -> ReviewDoc {
        sheet_of(held, &self.disc, Some(keep))
    }

    /// The remembered entry of the subtitle stream `stream`.
    fn subtitle_entry(&self, file: &Remembered, stream: u32) -> Option<(SubtitleOverride, Option<By>)> {
        let streams = &self.disc.title(SCAN_TITLE).unwrap().streams;
        let at = streams.iter().position(|each| each.number == stream).unwrap();
        let wanted = signature(streams, at);
        let found = file.titles[0].subtitles.iter().find(|entry| entry.signature == wanted);
        found.map(|entry| (entry.action.clone(), entry.by))
    }
}

/// The settings of a job with these answers on what to keep, or of one from before them.
fn settings_of(keep: Option<&Keep>) -> Settings {
    Settings { keep: keep.cloned(), ..library_folders() }
}

/// The document that `make` makes of `record` for a job with these answers, with `--all` or without it.
fn made(
    make: fn(&DocInputs<'_>) -> Result<ReviewDoc, Refusal>,
    all: bool,
    record: &JobRecord,
    disc: &Disc,
    keep: Option<&Keep>,
) -> ReviewDoc {
    let none = BTreeMap::new();
    make(&DocInputs {
        record,
        disc,
        staged: &none,
        lines: &BTreeMap::new(),
        unread: &BTreeMap::new(),
        collisions: &none,
        nothing_at: &BTreeSet::new(),
        all,
        rip: RipCheck::Kept,
        search: None,
        with: ReviewWith::default(),
        tmdb: None,
        tmdb_missing: None,
        folder: None,
        sessions: &[],
        session_order: &[],
        settings: &settings_of(keep),
    })
    .unwrap()
}

/// The whole sheet of `record` for a job with these answers.
pub(crate) fn sheet_of(record: &JobRecord, disc: &Disc, keep: Option<&Keep>) -> ReviewDoc {
    made(build, true, record, disc, keep)
}

/// Its sheet without `--all`.
pub(crate) fn short_sheet_of(record: &JobRecord, disc: &Disc, keep: Option<&Keep>) -> ReviewDoc {
    made(build, false, record, disc, keep)
}

/// The document that the engine checks the answers against.
fn checked_doc_of(record: &JobRecord, disc: &Disc, keep: Option<&Keep>) -> ReviewDoc {
    made(build_to_check, false, record, disc, keep)
}

/// What `said` answers on `doc`.
pub(super) fn answered(doc: &ReviewDoc, said: &[(String, &str)]) -> Answers {
    let words: Vec<(String, String)> = said.iter().map(|(id, word)| (id.clone(), word.to_string())).collect();
    answers_of(doc, &words).unwrap()
}

/// `check` of what `said` answers on `doc`.
fn checked(doc: &ReviewDoc, said: &[(String, &str)]) -> Result<(), String> {
    check(doc, &answered(doc, said).overrides)
}

/// The item's stands word, and the verdict on it.
fn stands(doc: &ReviewDoc, id: &str) -> (String, String) {
    let found = item(doc, id);
    let verdict = found.evidence.iter().find(|each| each.kind == "verdict").unwrap();
    (found.stands.clone(), verdict.text.clone())
}

fn has_item(doc: &ReviewDoc, id: &str) -> bool {
    doc.titles.iter().flat_map(|title| &title.items).any(|item| item.id == id)
}

fn kept_subtitles(held: &JobRecord) -> Vec<u32> {
    held.titles[0].decision.as_ref().unwrap().subtitles.kept.iter().map(|track| track.stream).collect()
}

/// `rivals` as two episodes of one show, each with its two sound tracks.
pub(super) fn a_show(disc: &Disc) -> JobRecord {
    let mut show = rivals(disc);
    let plan = show.plan.as_mut().unwrap();
    (plan.kind, plan.reviews) = (Kind::Tv, vec![]);
    plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Tv, id: 1 });
    for (episode, planned) in (1..).zip(&mut plan.titles) {
        let name = None;
        planned.role =
            PlannedRole::Episode(crate::plan::tv::Episode { season: Some(1), episodes: vec![episode], name });
    }
    for title in &mut show.titles {
        let decision = title.decision.as_mut().unwrap();
        (decision.path, decision.reviews) = (None, vec![]);
    }
    show
}

#[test]
fn the_word_commentary_says_whether_the_track_stays() {
    let movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_AC3_2CH, ENG_PGS]);
    let kept = [(Key::Commentaries, "keep"), (Key::SpecialSubtitles, "keep")];
    let (sound, sub) = (sound_id(2), sub_id(3));
    for (changes, sound_stays, sub_stays) in
        [(&kept[..0], false, false), (&kept[..1], true, false), (&kept[1..], false, true), (&kept[..], true, true)]
    {
        let keep = group(changes);
        let doc = movie.sheet(&movie.first(&keep), &keep);
        for (id, name, stays) in [(&sound, "track 2", sound_stays), (&sub, "track 3", sub_stays)] {
            let item = item(&doc, id);
            assert_eq!(item.commentary_stays, stays, "{id} {changes:?}");
            let word = if stays { "commentary (kept)" } else { "commentary (dropped)" };
            let other = if stays { "commentary (dropped)" } else { "commentary (kept)" };
            assert_eq!(answer_line(item, "commentary"), format!("{name}: {word}"));
            for line in [question(item), group_question(item)] {
                assert!(line.contains(&format!("   c {word}   d drop")), "{line}");
                assert!(!line.contains(other), "{line}");
            }
            let written = serde_json::to_value(item).unwrap();
            assert_eq!(written.get("commentary_stays"), stays.then_some(&serde_json::json!(true)));
        }
    }
    // "Commentary" says only what a track is: one the user kept in another language, or one that is there twice, is
    // left out by it.
    let keep = group(&kept);
    let movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, SPA_AC3_6CH, ENG_PGS, FRA_PGS]);
    let regular = SubtitleOverride::Keep { role: SubtitleRole::Regular };
    let answers = Overrides {
        audio: vec![AudioTrackOverride {
            title: SCAN_TITLE,
            stream: 2,
            action: AudioOverride::Keep { order: Some(1), default: false },
        }],
        subtitles: vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 4, action: regular }],
        ..Overrides::default()
    };
    let mut held = movie.held(&keep, None, &answers);
    let doc = movie.sheet(&held, &keep);
    let stays = |doc: &ReviewDoc, id: String| item(doc, &id).commentary_stays;
    assert_eq!([sound_id(1), sound_id(2), sub_id(3), sub_id(4)].map(|id| stays(&doc, id)), [true, false, true, false]);
    decided(&mut held).audio.dropped = vec![(2, AudioDrop::Duplicate { of: 1 })];
    decided(&mut held).audio.kept.retain(|track| track.stream == 1);
    assert!(!stays(&movie.sheet(&held, &keep), sound_id(2)));
    // A job from before the choices drops it as it did, and its document has none of the new keys.
    let written = serde_json::to_string(&sheet_of(&held, &movie.disc, None)).unwrap();
    for key in ["commentary_stays", "special", "out_by_rules", "with_choices"] {
        assert!(!written.contains(&format!("\"{key}\"")), "{key}");
    }
}

/// A job can be approved again on the sheet from before its first approval. Then "Keep it." is the later word for a
/// track that the first answers left out, though the sheet still has it as kept (RP-E82).
#[test]
fn keep_it_counts_after_an_answer_that_left_the_track_out() {
    let movie = Movie::with_subtitles(&[dialogue()]);
    let keep = group(&[]);
    let doc = movie.sheet(&movie.first(&keep), &keep);
    let action = AudioOverride::Drop;
    let sound = AudioTrackOverride { title: SCAN_TITLE, stream: 1, action };
    let subtitles = SubtitleTrackOverride { title: SCAN_TITLE, stream: 2, action: SubtitleOverride::Drop };
    let earlier = Overrides { audio: vec![sound], subtitles: vec![subtitles], ..Overrides::default() };
    let later = answered(&doc, &[(sound_id(1), "default"), (sub_id(2), "regular")]).overrides;
    assert_eq!(check_after(&doc, &earlier, &later), Ok(()));
    let now = movie.held(&keep, None, &earlier.merged(&later));
    let decision = now.titles[0].decision.as_ref().unwrap();
    assert_eq!((decision.audio.kept.len(), decision.audio.kept[0].default, kept_subtitles(&now)), (1, true, vec![2]));
}

#[test]
fn a_kept_commentary_stands_as_one() {
    let (commentary, described) = (flagged(ENG_AC3_2CH, COMMENTARY), flagged(ENG_AC3_2CH, DESCRIPTION));
    let movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, &commentary, &described]);
    let keep = group(&[(Key::Commentaries, "keep"), (Key::SoundForBlind, "keep")]);
    let held = movie.first(&keep);
    let kinds: Vec<Option<SoundKind>> =
        held.titles[0].decision.as_ref().unwrap().audio.kept.iter().map(|track| track.kind).collect();
    assert_eq!(kinds, [None, Some(SoundKind::Commentary), Some(SoundKind::AudioDescription)]);
    let doc = movie.sheet(&held, &keep);
    let of = |stream: u32| {
        let item = item(&doc, &sound_id(stream));
        (item.stands.as_str(), item.special)
    };
    assert_eq!([of(1), of(2), of(3)], [("default", false), ("commentary", true), ("keep", true)]);
    assert!(question(item(&doc, &sound_id(2))).ends_with("[Enter = c]"));
    assert!(render(&doc).contains("As it stands: track 1 default, track 2 commentary, track 3 keep."));
    // "Keep" says that the track is the movie's own sound, also where it is what stands (KP1-R4).
    for (stream, order) in [(2, 1), (3, 2)] {
        assert!(!stands_as(item(&doc, &sound_id(stream)), "keep"));
        let said = answered(&doc, &[(sound_id(stream), "keep")]);
        let action = AudioOverride::Keep { order: Some(order), default: false };
        assert_eq!(said.overrides.audio, [AudioTrackOverride { title: SCAN_TITLE, stream, action }]);
        assert_eq!(check(&doc, &said.overrides), Ok(()));
        let again = movie.held(&keep, None, &said.overrides);
        let own = again.titles[0].decision.as_ref().unwrap().audio.kept.iter().find(|track| track.stream == stream);
        assert_eq!(own.unwrap().kind, None);
    }
    // "Commentary" is what the one stands as, and an answer on the other.
    assert!(stands_as(item(&doc, &sound_id(2)), "commentary"));
    let said = answered(&doc, &[(sound_id(2), "commentary")]).overrides;
    assert!(said.ask_nothing_new());
    assert_eq!(said.stays.audio[0].action, AudioOverride::Commentary);
    assert_eq!(answered(&doc, &[(sound_id(3), "commentary")]).overrides.audio[0].action, AudioOverride::Commentary);
    // The movie's own sound stands as it did.
    assert!(stands_as(item(&doc, &sound_id(1)), "default") && !stands_as(item(&doc, &sound_id(1)), "keep"));
}

#[test]
fn a_lone_commentary_says_what_is_missing() {
    const MISSING: &str = "Audio: the only sound in your languages is a commentary or another special track, not the \
         movie's own sound.";
    let keep = group(&[(Key::SoundLanguages, "deu"), (Key::Commentaries, "keep"), (Key::SoundForBlind, "keep")]);
    for (flags, word) in [(COMMENTARY, "commentary"), (DESCRIPTION, "keep")] {
        let special = flagged(GER_AC3_2CH, flags);
        let movie = Movie::of("es", &[SPA_AC3_6CH, &special]);
        let held = movie.first(&keep);
        assert_eq!(held.titles[0].decision.as_ref().unwrap().reviews, [ReviewReason::NoWantedAudio]);
        let doc = movie.sheet(&held, &keep);
        assert_eq!(audio_point(&doc).sentence, MISSING);
        // It plays first, having no other beside it, and still stands as what it is.
        assert_eq!(item(&doc, &sound_id(2)).stands, word);
        assert!(render(&doc).contains(MISSING));
    }
    // With no track kept the sentence is the one of today.
    let movie = Movie::of("es", &[SPA_AC3_6CH]);
    let doc = movie.sheet(&movie.first(&keep), &keep);
    assert_eq!(audio_point(&doc).sentence, format!("Audio: {NO_WANTED_AUDIO}"));
}

/// KP3-E18: the sentence says what the title has, never that a language is missing which is there.
#[test]
fn a_missing_sound_is_named_as_it_is() {
    const SUSPECTED: &str = "the only sound in your languages may be a commentary, not the movie's own sound.";
    const NAMELESS: &str = "no audio track is in a language you want. One track has no language on the disc and is \
         kept, since it may be the right one.";
    const SPECIAL: &str = "the only sound in your languages is a commentary or another special track, not the movie's \
         own sound.";
    let german = |changes: &[(Key, &str)]| group(&[&[(Key::SoundLanguages, "deu")], changes].concat());
    let said = |movie: &Movie, held: &JobRecord, keep: &Keep| {
        assert!(held.titles[0].decision.as_ref().unwrap().reviews.contains(&ReviewReason::NoWantedAudio));
        // The job from before the choices says what it said.
        let before = sheet_of(held, &movie.disc, None);
        assert!(audio_point(&before).sentence.contains(NO_WANTED_AUDIO), "{}", audio_point(&before).sentence);
        audio_point(&movie.sheet(held, keep)).sentence.clone()
    };
    let first = |movie: &Movie, keep: &Keep| said(movie, &movie.first(keep), keep);

    // The one kept track sounds like a commentary, whether the user keeps those or not.
    let suspected = Movie::of("es", &[SPA_AC3_6CH, GER_AC3_2CH]).talks_over(1, 2);
    let keep = german(&[(Key::Commentaries, "keep")]);
    assert_eq!(suspected.first(&keep).titles[0].decision.as_ref().unwrap().audio.kept[0].kind, None);
    assert_eq!(first(&suspected, &keep), format!("Audio: {SUSPECTED}"));
    let asked = format!("Audio: {SUSPECTED} {}", capitalised(COMMENTARY_DETECTED));
    assert_eq!(first(&suspected, &german(&[])), asked);

    // A track without a language is kept beside one in another language.
    let nameless = Movie::of("es", &[SPA_AC3_6CH, NAMELESS_AC3_2CH]);
    assert_eq!(first(&nameless, &german(&[])), format!("Audio: {NAMELESS}"));
    let two = Movie::of("es", &[SPA_AC3_6CH, NAMELESS_AC3_2CH, NAMELESS_AC3_2CH]);
    let several = NAMELESS.replace("One track has", "Some tracks have").replace("is kept, since it", "are kept, since \
        one of them");
    assert_eq!(first(&two, &german(&[])), format!("Audio: {several}"));

    // Its simpler copy is no special track and does not count.
    let copy = flagged(NAMELESS_AC3_2CH, SIMPLER_COPY);
    let with_copy = Movie::of("es", &[SPA_AC3_6CH, NAMELESS_AC3_2CH, &copy]);
    let keep = german(&[(Key::SimplerCopy, "keep")]);
    let kept = with_copy.first(&keep).titles[0].decision.as_ref().unwrap().audio.kept.clone();
    let kinds: Vec<Option<SoundKind>> = kept.iter().map(|track| track.kind).collect();
    assert_eq!(kinds, [None, Some(SoundKind::SimplerCopy)]);
    assert_eq!(first(&with_copy, &keep), format!("Audio: {NAMELESS}"));

    // Nothing is kept, but the disc has a special track in a chosen language, which the answers leave out.
    let marked = flagged(GER_AC3_2CH, COMMENTARY);
    let left_out = Movie::of("es", &[SPA_AC3_6CH, &marked]);
    let keep = german(&[]);
    assert!(left_out.first(&keep).titles[0].decision.as_ref().unwrap().audio.kept.is_empty());
    assert_eq!(first(&left_out, &keep), format!("Audio: {SPECIAL}"));
    // Or the user's own answer left out what was there.
    let plain = Movie::of("es", &[SPA_AC3_6CH, GER_AC3_2CH]);
    let dropped = Overrides {
        audio: vec![AudioTrackOverride { title: SCAN_TITLE, stream: 2, action: AudioOverride::Drop }],
        ..Overrides::default()
    };
    let sentence = said(&plain, &plain.held(&keep, None, &dropped), &keep);
    assert_eq!(sentence, "Audio: no audio track in a language you want is kept.");
    // The sentence of today where it is true.
    let foreign = Movie::of("es", &[SPA_AC3_6CH, FRA_AC3_6CH]);
    assert_eq!(first(&foreign, &keep), format!("Audio: {NO_WANTED_AUDIO}"));
}

#[test]
fn a_refused_drop_says_why_the_job_waits() {
    let keep = group(&[(Key::SoundLanguages, "deu")]);
    for (role, called) in
        [(AudioRole::Commentary, "a commentary"), (AudioRole::AudioDescription, "a track for blind viewers")]
    {
        let movie = Movie::of("es", &[SPA_AC3_6CH, GER_AC3_2CH]).calls(2, role);
        let held = movie.first(&keep);
        let decision = held.titles[0].decision.as_ref().unwrap();
        assert_eq!(decision.audio.menu[0].outcome, MenuOutcome::WouldLeaveNone);
        assert_eq!(decision.reviews, [ReviewReason::NoWantedAudio]);
        let doc = movie.sheet(&held, &keep);
        assert_eq!(stands(&doc, &sound_id(2)), ("default".to_string(), "kept, and played by default".to_string()));
        let sentence = format!(
            "Audio: the disc's menu calls the only sound in your languages {called}, so it may not be the movie's own \
             sound."
        );
        assert_eq!(audio_point(&doc).sentence, sentence);
        // The user may approve it as it stands.
        assert_eq!(checked(&doc, &[]), Ok(()));
        // The job from before the choices says what it said.
        let before = sheet_of(&held, &movie.disc, None);
        assert_eq!(audio_point(&before).sentence, format!("Audio: {NO_WANTED_AUDIO}"));
    }
}

/// KC-9, KP3-R10 and KP3-E19.
#[test]
fn a_title_with_sound_is_not_approved_without_any() {
    let refused = Err(NO_SOUND.to_string());
    let special_alone = Err(SPECIAL_ALONE.to_string());
    let (first, second) = (sound_id(1), sound_id(2));
    let movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_AC3_2CH, ENG_PGS]);
    for commentaries in ["keep", "leave_out"] {
        let keep = group(&[(Key::Commentaries, commentaries)]);
        let doc = movie.sheet(&movie.first(&keep), &keep);
        // A commentary that stays is what the title would have.
        let called = if commentaries == "keep" { &special_alone } else { &refused };
        for (word, refusal) in [("drop", &refused), ("commentary", called)] {
            assert_eq!(checked(&doc, &[(first.clone(), "drop"), (second.clone(), word)]), *refusal, "{word}");
            assert_eq!(checked(&doc, &[(second.clone(), word)]), Ok(()));
        }
        assert_eq!(checked(&doc, &[(first.clone(), "drop")]), Ok(()));
        assert_eq!(checked(&doc, &[(first.clone(), "drop"), (second.clone(), "keep")]), Ok(()));
        // A job from before the choices is approved as today.
        let before = sheet_of(&movie.first(&keep), &movie.disc, None);
        assert_eq!(checked(&before, &[(first.clone(), "drop"), (second.clone(), "drop")]), Ok(()));
    }

    // No answer while both stand as "drop": no track is in a chosen language.
    let keep = todays_answers();
    let foreign = Movie::of("en", &[SPA_AC3_6CH, SPA_AC3_6CH, ENG_PGS]);
    let mut held = foreign.first(&keep);
    let doc = foreign.sheet(&held, &keep);
    assert_eq!([&first, &second].map(|id| item(&doc, id).stands.as_str()), ["drop", "drop"]);
    assert_eq!(checked(&doc, &[]), refused);
    assert_eq!(checked(&doc, &[(sub_id(3), "sdh")]), refused);
    for word in ["keep", "default"] {
        assert_eq!(checked(&doc, &[(second.clone(), word)]), Ok(()));
    }
    assert_eq!(check(&sheet_of(&held, &foreign.disc, None), &Overrides::default()), Ok(()));
    // A filed job stays as it is filed, unless the answers name a sound track of the title.
    (held.state, held.filed_unix) = (State::Filed, Some(1_800_001_000));
    let filed = foreign.sheet(&held, &keep);
    assert_eq!(checked(&filed, &[]), Ok(()));
    assert_eq!(checked(&filed, &[(sub_id(3), "sdh")]), Ok(()));
    assert_eq!(checked(&filed, &[(first.clone(), "commentary")]), refused);
    assert_eq!(checked(&filed, &[(first.clone(), "keep")]), Ok(()));

    // No answer while the one kept track is an audio description; "keep" on it makes it the movie's own sound.
    let keep = group(&[(Key::SoundForBlind, "keep")]);
    let described = flagged(ENG_AC3_2CH, DESCRIPTION);
    let alone = Movie::of("en", &[SPA_AC3_6CH, &described]);
    let doc = alone.sheet(&alone.first(&keep), &keep);
    assert_eq!(item(&doc, &second).stands, "keep");
    assert_eq!(checked(&doc, &[]), special_alone);
    assert_eq!(checked(&doc, &[(first.clone(), "drop")]), special_alone);
    // The refusal names the word that the question offers.
    assert!(question(item(&doc, &second)).contains(":  k keep   "), "{}", question(item(&doc, &second)));
    // Called a commentary it is left out, as those are here, and nothing special is kept.
    assert_eq!(checked(&doc, &[(second.clone(), "commentary")]), refused);
    assert_eq!(checked(&doc, &[(second.clone(), "drop")]), refused);
    assert_eq!(checked(&doc, &[(second, "keep")]), Ok(()));
    assert_eq!(checked(&doc, &[(first, "keep")]), Ok(()));

    // A title without a sound track is filed as today.
    let silent = Movie::of("en", &[ENG_PGS]);
    let keep = todays_answers();
    assert_eq!(checked(&silent.sheet(&silent.first(&keep), &keep), &[]), Ok(()));

    // A title that is not wanted needs no sound, on a movie's sheet and on a show's.
    let disc = rival_disc();
    let both = |key: &str| [(format!("{key} audio 1"), "drop"), (format!("{key} audio 8"), "drop")];
    let alone = |key: &str| Err(NO_SOUND.replace(MOVIE, key));
    let of_two = |key: &str| Err(NO_SOUND_OF_TWO.replace(MOVIE, key));
    let mut titles = vec![("t00-00801 title".to_string(), "feature"), (SECOND_ID.to_string(), "not_wanted")];
    titles.extend(both(RIVAL));
    let doc = sheet_of(&rivals(&disc), &disc, Some(&keep));
    assert_eq!(checked(&doc, &titles), Ok(()));
    titles.extend(both(KEY));
    assert_eq!(checked(&doc, &titles), alone(KEY));
    // "Not wanted" is a way out only while another title would be filed.
    let cut = vec![("t00-00801 title".to_string(), "feature"), (SECOND_ID.to_string(), "cut Longer")];
    assert_eq!(checked(&doc, &[cut, both(KEY).to_vec()].concat()), of_two(KEY));
    let show = sheet_of(&a_show(&disc), &disc, Some(&keep));
    assert_eq!(checked(&show, &both(RIVAL)), of_two(RIVAL));
    let mut lines = both(RIVAL).to_vec();
    lines.push((format!("{RIVAL} episode"), "not_wanted"));
    assert_eq!(checked(&show, &lines), Ok(()));
    lines.extend(both(KEY));
    assert_eq!(checked(&show, &lines), alone(KEY));
    // So does one that stands as not wanted, unless an answer wants it again.
    let mut set_aside = rivals(&disc);
    set_aside.plan.as_mut().unwrap().titles[1].role = PlannedRole::NotWanted;
    decided(&mut set_aside).reviews = vec![];
    assert_eq!(checked(&sheet_of(&set_aside, &disc, Some(&keep)), &[]), Ok(()));

    // At a hold after the copy no track is known yet.
    let copy = copy_disc();
    let doc = sheet_of(&copy_hold(&copy), &copy, Some(&keep));
    assert_eq!(check(&doc, &roles(vec![entry(SECOND, TitleRole::Feature)])), Ok(()));
}

/// A second approval of a job that still waits for its place: its answers count with those of the first one, as both
/// are written into review.json. Such a job's sheet is still the one from before the first approval.
#[test]
fn a_second_approval_is_judged_with_the_answers_of_the_first() {
    let keep = todays_answers();
    let (first, second) = (sound_id(1), sound_id(2));
    let said = |doc: &ReviewDoc, words: &[(&String, &str)]| {
        let words: Vec<(String, &str)> = words.iter().map(|(id, word)| (id.to_string(), *word)).collect();
        answered(doc, &words).overrides
    };
    // The track without a language stands as kept, and the other one is left out for its language.
    let movie = Movie::of("en", &[NAMELESS_AC3_2CH, GER_AC3_2CH]);
    let doc = checked_doc_of(&movie.first(&keep), &movie.disc, Some(&keep));
    assert_ne!(item(&doc, &first).stands, "drop");
    assert_eq!(item(&doc, &second).stands, "drop");
    let earlier = said(&doc, &[(&first, "drop"), (&second, "keep")]);
    assert_eq!(check(&doc, &earlier), Ok(()));
    let later = said(&doc, &[(&second, "drop")]);
    assert_eq!(check(&doc, &later), Ok(()));
    assert_eq!(check_after(&doc, &earlier, &later), Err(NO_SOUND.to_string()));
    for words in [&[][..], &[(&second, "default")], &[(&first, "keep"), (&second, "drop")]] {
        assert_eq!(check_after(&doc, &earlier, &said(&doc, words)), Ok(()), "{words:?}");
    }

    // Both stand as left out: an approval without words is refused, but not after one that named a track.
    let foreign = Movie::of("en", &[SPA_AC3_6CH, GER_AC3_2CH]);
    let doc = checked_doc_of(&foreign.first(&keep), &foreign.disc, Some(&keep));
    let none = Overrides::default();
    assert_eq!(check(&doc, &none), Err(NO_SOUND.to_string()));
    assert_eq!(check_after(&doc, &said(&doc, &[(&first, "keep")]), &none), Ok(()));

    // On a show's sheet the titles that the later answers leave out count as they stand there.
    let disc = rival_disc();
    let show = checked_doc_of(&a_show(&disc), &disc, Some(&keep));
    let both = [(format!("{RIVAL} audio 1"), "drop"), (format!("{RIVAL} audio 8"), "drop")];
    let (one, other) = (answered(&show, &both[..1]).overrides, answered(&show, &both[1..]).overrides);
    assert_eq!((check(&show, &one), check(&show, &other)), (Ok(()), Ok(())));
    assert_eq!(check_after(&show, &one, &other), Err(NO_SOUND_OF_TWO.replace(MOVIE, RIVAL)));
}

/// KP3-E24: the movie's own sound may be a track in another language. `--all` lists it, a refusal without it says so,
/// and the document that the engine checks takes an answer to it.
#[test]
fn sound_in_another_language_is_listed_with_all() {
    const OTHER_LANGUAGE: &str = "dropped: its language is not one you want";
    let movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, FRA_AC3_6CH]);
    let (english, french) = (sound_id(1), sound_id(2));
    let gate = State::NeedsReview { held: Held::DispositionGate };
    for (commentaries, word, refusal) in
        [("leave_out", "commentary", NO_SOUND), ("keep", "commentary", SPECIAL_ALONE), ("leave_out", "drop", NO_SOUND)]
    {
        let keep = group(&[(Key::Commentaries, commentaries)]);
        let held = movie.first(&keep);
        let decision = held.titles[0].decision.as_ref().unwrap();
        assert_eq!(decision.audio.dropped, [(2, AudioDrop::UnwantedLanguage)]);
        assert!(decision.reviews.is_empty());
        let all = movie.sheet(&held, &keep);
        assert_eq!(stands(&all, &french), ("drop".to_string(), OTHER_LANGUAGE.to_string()));
        let track = item(&all, &french);
        assert!(track.out_by_rules && !track.in_doubt && !track.commentary_stays);
        assert_eq!(audio_point(&all).items, [english.clone(), french.clone()]);
        let short = short_sheet_of(&held, &movie.disc, Some(&keep));
        assert!(!has_item(&short, &french));
        let engines = checked_doc_of(&held, &movie.disc, Some(&keep));

        // The one English track is no longer the movie's own sound.
        let mut said = vec![(english.clone(), word)];
        assert_eq!(checked(&all, &said), Err(refusal.to_string()));
        for doc in [&short, &engines] {
            assert_eq!(checked(doc, &said), Err(format!("{refusal}{USE_ALL}")), "{commentaries} {word}");
        }
        // The French one is.
        said.push((french.clone(), "keep"));
        for doc in [&all, &engines] {
            assert_eq!(checked(doc, &said), Ok(()), "{commentaries} {word}");
        }
        // The decision made again has it, and waits for a reason that is true: no sound is in the original language.
        let overrides = answered(&engines, &said).overrides;
        let again = movie.held(&keep, None, &overrides).titles[0].decision.clone().unwrap();
        let own = again.audio.kept.iter().find(|track| track.stream == 2).unwrap();
        assert_eq!(own.kind, None);
        assert_eq!(again.reviews, [ReviewReason::OriginalLanguageMissing]);
        let approved = Event::ReviewApproved { overrides, approved_reasons: engines.reasons.clone() };
        let (state, _) = reduce(&gate, &approved).unwrap();
        assert_eq!(reduce(&state, &decision_done(&[again])).unwrap().0, gate);
    }

    // A filed job's sheet is the same.
    let keep = todays_answers();
    let mut filed = movie.first(&keep);
    (filed.state, filed.filed_unix) = (State::Filed, Some(1_800_001_000));
    assert!(!has_item(&short_sheet_of(&filed, &movie.disc, Some(&keep)), &french));
    assert!(has_item(&movie.sheet(&filed, &keep), &french));
    let engines = checked_doc_of(&filed, &movie.disc, Some(&keep));
    let called = (english, "commentary");
    assert_eq!(checked(&engines, &[]), Ok(()));
    assert_eq!(checked(&engines, &[called.clone()]), Err(format!("{NO_SOUND}{USE_ALL}")));
    assert_eq!(checked(&engines, &[called, (french, "keep")]), Ok(()));

    // Another title that waits for no_wanted_audio already makes no dead end of this one.
    let disc = rival_disc();
    let mut show = a_show(&disc);
    decided(&mut show).reviews = vec![ReviewReason::NoWantedAudio];
    let second = show.titles[1].decision.as_mut().unwrap();
    second.audio.kept.retain(|track| track.stream == 1);
    second.audio.dropped = vec![(8, AudioDrop::UnwantedLanguage)];
    let called = (format!("{RIVAL} audio 1"), "commentary");
    let (all, engines) = (sheet_of(&show, &disc, Some(&keep)), checked_doc_of(&show, &disc, Some(&keep)));
    let refusal = NO_SOUND_OF_TWO.replace(MOVIE, RIVAL);
    assert_eq!(checked(&all, &[called.clone()]), Err(refusal.clone()));
    assert_eq!(checked(&engines, &[called.clone()]), Err(format!("{refusal}{USE_ALL}")));
    for doc in [&all, &engines] {
        assert_eq!(checked(doc, &[called.clone(), (format!("{RIVAL} audio 8"), "keep")]), Ok(()));
    }
}

/// KP3-E24: once the user calls the first track a commentary, the second one becomes the movie's own sound in the
/// decision made again, though it is a commentary too, and that decision does not say that such a sound is missing. So
/// an approval that leaves the second one without an answer is refused, whatever other sound the title has.
#[test]
fn a_track_without_an_answer_is_not_taken_for_the_movie_s_own_sound() {
    let named = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_AC3_2CH, FRA_AC3_6CH]).calls(2, AudioRole::Commentary);
    let mut copied = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_TRUEHD_ATMOS, FRA_AC3_6CH]);
    copied.md5 = BTreeMap::from([(1, "a1".to_string()), (2, "a1".to_string()), (3, "b2".to_string())]);
    for (movie, why) in [(named, "the menu"), (copied, "a second copy")] {
        for (commentaries, refusal) in [("keep", SPECIAL_ALONE), ("leave_out", NO_SOUND)] {
            let keep = group(&[(Key::Commentaries, commentaries)]);
            let held = movie.first(&keep);
            let doc = checked_doc_of(&held, &movie.disc, Some(&keep));
            assert_eq!(item(&doc, &sound_id(1)).stands, "default");
            assert_ne!(item(&doc, &sound_id(2)).stands, "default");
            let said = answered(&doc, &[(sound_id(1), "commentary")]);
            assert_eq!(check(&doc, &said.overrides), Err(format!("{refusal}{USE_ALL}")), "{why}, {commentaries}");
            let again = movie.held(&keep, None, &said.overrides).titles[0].decision.clone().unwrap();
            let own = again.audio.kept.iter().find(|track| track.stream == 2).unwrap();
            assert_eq!(own.kind, None, "{why}, {commentaries}");
            assert!(!again.reviews.contains(&ReviewReason::NoWantedAudio), "{why}, {commentaries}");
        }
    }
}

/// KP3-E24: the document that the engine checks is the sheet without `--all`, but for the tracks in other languages.
/// A job from before the questions on what to keep has them on no document.
#[test]
fn the_document_the_engine_checks_asks_what_the_sheet_asks() {
    let keep = todays_answers();
    let movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_AC3_2CH, FRA_AC3_6CH]).talks_over(1, 2);
    let held = movie.first(&keep);
    let french = sound_id(3);
    let short = short_sheet_of(&held, &movie.disc, Some(&keep));
    let mut engines = checked_doc_of(&held, &movie.disc, Some(&keep));
    assert!(has_item(&engines, &french) && !has_item(&short, &french));
    assert_eq!(audio_point(&engines).items, [sound_id(1), sound_id(2)]);
    assert_eq!(asked_items(&engines), BTreeSet::from([sound_id(2)]));
    engines.titles[0].items.retain(|item| item.id != french);
    assert_eq!(engines, short);
    // The sheet says that the track is there, for a job with the answers on what to keep alone.
    let written = |doc: &ReviewDoc| serde_json::to_value(&doc.titles[0]).unwrap().get("sound_not_listed").cloned();
    assert_eq!(written(&short), Some(serde_json::json!(true)));
    assert_eq!(written(&movie.sheet(&held, &keep)), None);
    let listed = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_AC3_2CH]);
    assert_eq!(written(&short_sheet_of(&listed.first(&keep), &listed.disc, Some(&keep))), None);
    let before = short_sheet_of(&held, &movie.disc, None);
    assert_eq!(checked_doc_of(&held, &movie.disc, None), before);
    assert_eq!((written(&before), has_item(&sheet_of(&held, &movie.disc, None), &french)), (None, false));

    // Two titles with the same tracks are one point on both.
    let disc = rival_disc();
    let mut show = a_show(&disc);
    for title in &mut show.titles {
        let decision = title.decision.as_mut().unwrap();
        decision.reviews = vec![ReviewReason::CommentaryDetected];
        decision.audio.kept.retain(|track| track.stream == 1);
        decision.audio.dropped = vec![(8, AudioDrop::UnwantedLanguage)];
    }
    let engines = checked_doc_of(&show, &disc, Some(&keep));
    assert!([KEY, RIVAL].iter().all(|key| has_item(&engines, &format!("{key} audio 8"))));
    let sound = engines.points.iter().filter(|point| point.kind == PointKind::Audio);
    assert_eq!(sound.map(|point| (point.group.len(), point.items.len())).collect::<Vec<_>>(), [(2, 1)]);
    assert_eq!(engines.points, short_sheet_of(&show, &disc, Some(&keep)).points);
}

const NOT_MEASURED: &str =
    "the sound levels were not measured for these tracks, so a commentary could pass for the movie's sound.";
const NOT_COMPARED: &str = "the sound tracks were not compared, so one of them could be there twice.";
const NOT_TIMED: &str = "the subtitles were not timed and read, so only their number of lines says what they are.";

/// Two English sound tracks, 1 and 2, a French one, 3, and two English subtitle tracks, 4 and 5. These passes were due
/// and have no result. Without the one of the subtitles only the file's counts say how many lines those have.
pub(super) fn without(missing: &[(Pass, &[u32])]) -> Movie {
    let mut movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_AC3_2CH, FRA_AC3_6CH, ENG_PGS, ENG_PGS]);
    if missing.iter().any(|(pass, _)| *pass == Pass::Subtitles) {
        movie.counts = BTreeMap::from([(4, Some(1000)), (5, Some(1200))]);
    } else {
        movie.events = BTreeMap::from([(4, dialogue()), (5, for_the_deaf())]);
    }
    let without = |(pass, streams): &(Pass, &[u32])| MissingPass {
        pass: *pass,
        streams: streams.to_vec(),
        for_menu: false,
        both_named: false,
    };
    movie.missing = missing.iter().map(without).collect();
    movie
}

/// KP4-E18: a question that only a missing pass raised is asked in its words, since nobody found what the sentence of
/// the reason says. It is about the tracks that the pass was due for.
#[test]
fn a_missing_pass_says_that_nobody_measured() {
    let keep = todays_answers();
    let nothing_missing = without(&[]);
    assert_eq!(short_sheet_of(&nothing_missing.first(&keep), &nothing_missing.disc, Some(&keep)).points, []);
    let (sound, subtitles) = (vec![sound_id(1), sound_id(2)], vec![sub_id(4), sub_id(5)]);
    let both_said = format!("Audio: {NOT_MEASURED} {}", capitalised(NOT_COMPARED));
    for (missing, kind, reason, sentence, asked) in [
        // The French track is not on the sheet, so nobody was asked about it.
        (
            &[(Pass::Levels, &[1, 2, 3][..])][..],
            PointKind::Audio,
            ReviewReason::AudioReferenceUnclear,
            format!("Audio: {NOT_MEASURED}"),
            &sound,
        ),
        (
            &[(Pass::Checksums, &[1, 2])],
            PointKind::Audio,
            ReviewReason::AudioReferenceUnclear,
            format!("Audio: {NOT_COMPARED}"),
            &sound,
        ),
        (
            &[(Pass::Levels, &[1]), (Pass::Checksums, &[2])],
            PointKind::Audio,
            ReviewReason::AudioReferenceUnclear,
            both_said.clone(),
            &sound,
        ),
        (
            &[(Pass::Subtitles, &[4, 5])],
            PointKind::Subtitles,
            ReviewReason::SubtitleAmbiguous,
            format!("Subtitles: {NOT_TIMED}"),
            &subtitles,
        ),
    ] {
        let movie = without(missing);
        let held = movie.first(&keep);
        for doc in [checked_doc_of(&held, &movie.disc, Some(&keep)), short_sheet_of(&held, &movie.disc, Some(&keep))] {
            let [point] = &doc.points[..] else { panic!("{:?}", doc.points) };
            assert_eq!((point.kind, &point.reasons[..], &point.sentence), (kind, &[reason][..], &sentence));
            assert_eq!(asked_items(&doc), asked.iter().cloned().collect());
            assert!(render(&doc).contains(&format!("1. {}\n", sentence.replace(". ", ".\n   "))), "{}", render(&doc));
        }
        // An approval settles these tracks for the next rip.
        let doc = checked_doc_of(&held, &movie.disc, Some(&keep));
        let file = movie.file(&held, &keep, &Overrides::default(), asked, &answered(&doc, &[]));
        let title = &file.titles[0];
        let marks = title.audio.iter().map(|entry| entry.by).chain(title.subtitles.iter().map(|entry| entry.by));
        assert_eq!(marks.filter(|by| *by == Some(By::User)).count(), asked.len(), "{:?}", doc.points);
    }
}

/// KP4-E18: where something else raised the reason too, both are said, and so is any other reason of the point.
#[test]
fn a_missing_pass_stands_beside_another_cause() {
    let keep = todays_answers();
    let point_of = |movie: &Movie, kind: PointKind| {
        let doc = short_sheet_of(&movie.first(&keep), &movie.disc, Some(&keep));
        let asked: Vec<String> = asked_items(&doc).into_iter().collect();
        let point = doc.points.iter().find(|point| point.kind == kind).unwrap();
        (point.reasons.clone(), point.sentence.clone(), asked)
    };
    let sound = vec![sound_id(1), sound_id(2)];
    let unclear = lower_first(AUDIO_REFERENCE_UNCLEAR);
    let reference = || vec![ReviewReason::AudioReferenceUnclear];
    // The menu calls the main track a commentary. Nobody measured which track sounds most like the movie, so the sheet
    // says what the menu says (KP4-E20).
    for (role, called) in
        [(AudioRole::Commentary, "a commentary"), (AudioRole::AudioDescription, "a track for blind viewers")]
    {
        let movie = without(&[(Pass::Levels, &[1, 2])]).calls(1, role);
        let menu = format!("the disc's menu calls the main sound track {called}");
        let expected =
            format!("Audio: {menu}, so it may not be the movie's own sound. {}", capitalised(NOT_MEASURED));
        assert_eq!(point_of(&movie, PointKind::Audio), (reference(), expected, sound.clone()));
    }
    // The levels say that the main track could be one.
    let mut movie = without(&[(Pass::Checksums, &[1, 2])]);
    movie.heard = (BTreeMap::from([(2, Verdict::ReferenceUnclear)]), Some(1));
    let expected = format!("Audio: {unclear} {}", capitalised(NOT_COMPARED));
    assert_eq!(point_of(&movie, PointKind::Audio), (reference(), expected, sound.clone()));
    // The menu names the twin of the main track, and nobody compared the two (KP4-E21).
    let mut movie = without(&[(Pass::Checksums, &[1, 2])]);
    movie.missing[0].for_menu = true;
    let expected = "Audio: two sound tracks look the same and the disc's menu names one of them, but they were not \
                    compared, so its word could be about both.";
    assert_eq!(point_of(&movie, PointKind::Audio), (reference(), expected.to_string(), sound.clone()));
    // Or it names both, each as something else (KP4-E24).
    movie.missing[0].both_named = true;
    let expected = "Audio: two sound tracks look the same and the disc's menu names them differently, but they were \
                    not compared, so each word could be about both.";
    assert_eq!(point_of(&movie, PointKind::Audio), (reference(), expected.to_string(), sound.clone()));
    // Another reason of the point is not one of this question.
    let movie = without(&[(Pass::Checksums, &[1])]).talks_over(1, 2);
    let expected = format!("Audio: {NOT_COMPARED} {}", capitalised(COMMENTARY_DETECTED));
    let reasons = vec![ReviewReason::AudioReferenceUnclear, ReviewReason::CommentaryDetected];
    assert_eq!(point_of(&movie, PointKind::Audio), (reasons, expected, sound));
    // Without the times the rules have a doubt of their own about the two tracks. It is the same one, and nobody found
    // that they do not match. An earlier rip with other tracks is another cause.
    let movie = without(&[(Pass::Subtitles, &[4, 5])]);
    let mut held = movie.first(&keep);
    let decision = held.titles[0].decision.as_mut().unwrap();
    assert_eq!(decision.subtitles.reviews, [ReviewReason::SubtitleAmbiguous]);
    decision.reviews.push(ReviewReason::RememberedStreamsDiffer);
    let doc = short_sheet_of(&held, &movie.disc, Some(&keep));
    let point = doc.points.iter().find(|point| point.kind == PointKind::Subtitles).unwrap();
    assert_eq!(point.sentence, format!("Subtitles: {NOT_TIMED} {}", capitalised(REMEMBERED_STREAMS_DIFFER)));
    assert_eq!(asked_items(&doc), BTreeSet::from([sub_id(4), sub_id(5)]));
}

const MENU_CALLS_THE_MAIN: &str =
    "the disc's menu calls the main sound track a commentary, so it may not be the movie's own sound.";

/// KP4-E22: only a verdict of the levels says that a track sounds most like the film. A doubt that the menu alone has
/// is asked about in the menu's words, whether the levels were due or not.
#[test]
fn a_doubt_of_the_menu_alone_is_asked_about_in_the_menu_s_words() {
    let asked = |movie: &Movie, keep: Option<&Keep>| {
        let held = movie.held_under(keep, None, &Overrides::default());
        let doc = short_sheet_of(&held, &movie.disc, keep);
        let [point] = &doc.points[..] else { panic!("{:?}", doc.points) };
        assert_eq!((point.kind, &point.reasons[..]), (PointKind::Audio, &[ReviewReason::AudioReferenceUnclear][..]));
        point.sentence.clone()
    };
    let todays = todays_answers();
    let commentary = || without(&[]).calls(1, AudioRole::Commentary);
    // The levels were measured and have no doubt.
    let mut heard = commentary();
    heard.heard = (BTreeMap::from([(2, Verdict::Keep)]), Some(1));
    assert_eq!(asked(&heard, Some(&todays)), format!("Audio: {MENU_CALLS_THE_MAIN}"));
    // They were not due, with commentaries kept.
    let kept = group(&[(Key::Commentaries, "keep")]);
    let blind = without(&[]).calls(1, AudioRole::AudioDescription);
    let called = "the disc's menu calls the main sound track a track for blind viewers";
    let expected = format!("Audio: {called}, so it may not be the movie's own sound.");
    assert_eq!(asked(&blind, Some(&kept)), expected);
    // They have a doubt too, or alone.
    let unclear = format!("Audio: {}", lower_first(AUDIO_REFERENCE_UNCLEAR));
    heard.heard = (BTreeMap::from([(2, Verdict::ReferenceUnclear)]), Some(1));
    assert_eq!(asked(&heard, Some(&todays)), unclear);
    heard.menu.clear();
    assert_eq!(asked(&heard, Some(&todays)), unclear);
    // A job from before the choices keeps its words.
    assert_eq!(asked(&commentary(), None), unclear);
}

/// The menu calls another track a commentary, a quieter one of the same language, and without that one the ranking
/// would put another track in front (MR-4).
#[test]
fn a_main_track_that_only_the_menu_would_move_is_asked_about() {
    let dolby = |channels: &'static str, rate: &'static str| {
        [(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (13, rate), (14, channels)]
    };
    let [quiet, mono, stereo] = [dolby("1", "192 Kb/s"), dolby("1", "640 Kb/s"), dolby("2", "448 Kb/s")];
    let keep = todays_answers();
    let menu = "Audio: without the tracks that the disc's menu calls a commentary or a track for blind viewers, \
                another track would be the main one.";
    let levels = MissingPass { pass: Pass::Levels, streams: vec![1, 2, 3], for_menu: false, both_named: false };
    let not_measured = format!("{menu} {}", capitalised(NOT_MEASURED));
    for (missing, expected) in [(vec![], menu), (vec![levels], &not_measured)] {
        let mut movie = Movie::of("en", &[&quiet, &mono, &stereo]).calls(1, AudioRole::Commentary);
        movie.missing = missing;
        let held = movie.first(&keep);
        let audio = &held.titles[0].decision.as_ref().unwrap().audio;
        assert_eq!((audio.reference, audio.menu[0].outcome), (Some(3), MenuOutcome::ReferenceWouldChange));
        assert_eq!(short_sheet_of(&held, &movie.disc, Some(&keep)).points[0].sentence, expected);
    }
}

/// KP4-E18: titles of a show are one point only when the same is said of them.
#[test]
fn a_missing_pass_and_a_measured_doubt_are_two_points() {
    let keep = todays_answers();
    let disc = rival_disc();
    let mut show = a_show(&disc);
    for title in &mut show.titles {
        let decision = title.decision.as_mut().unwrap();
        decision.reviews = vec![ReviewReason::AudioReferenceUnclear];
        decision.missing =
            vec![MissingPass { pass: Pass::Levels, streams: vec![1, 8], for_menu: false, both_named: false }];
    }
    let sound = |show: &JobRecord| {
        let points = short_sheet_of(show, &disc, Some(&keep)).points;
        let sound = points.into_iter().filter(|point| point.kind == PointKind::Audio);
        sound.map(|point| point.sentence).collect::<Vec<_>>()
    };
    let both = "Audio, episodes 1 to 2 (2 titles with the same tracks)";
    assert_eq!(sound(&show), [format!("{both}: {NOT_MEASURED}")]);
    let measured = show.titles[1].decision.as_mut().unwrap();
    (measured.missing, measured.audio.reviews) = (vec![], vec![ReviewReason::AudioReferenceUnclear]);
    let unclear = lower_first(AUDIO_REFERENCE_UNCLEAR);
    assert_eq!(sound(&show), [format!("Audio: {NOT_MEASURED}"), format!("Audio: {unclear}")]);
}

/// KP3-R11: what the rules left out at the last rip is not called the user's answer.
#[test]
fn only_an_answer_reads_as_an_answer() {
    const BY_RULES: &str = "dropped: decided so at the last rip of this disc";
    const BY_THE_USER: &str = "dropped: an earlier answer for this disc said so";
    let nothing = Overrides::default();
    // The first rip leaves out a track for what the menu calls it, and a third subtitle track of the same dialogue.
    let keep = todays_answers();
    let streams: &[&[(u32, &str)]] = &[ENG_TRUEHD_ATMOS, ENG_AC3_2CH, ENG_PGS, ENG_PGS, ENG_PGS];
    let mut movie = Movie::of("en", streams).calls(2, AudioRole::Commentary);
    movie.events = BTreeMap::from([(3, dialogue()), (4, for_the_deaf()), (5, dialogue())]);
    let (sound, sub) = (sound_id(2), sub_id(5));
    let first = movie.first(&keep);
    let doc = movie.sheet(&first, &keep);
    let marks = ["the disc's menu calls it a commentary", "another kept track carries the same dialogue"];
    assert_eq!([&sound, &sub].map(|id| stands(&doc, id).1), marks.map(|mark| format!("dropped: {mark}")));
    let file = movie.file(&first, &keep, &nothing, &[], &answered(&doc, &[]));
    // The next rip has no menu map, and finds the sounds of the movie in the third subtitle track.
    movie.menu.clear();
    movie.events = BTreeMap::from([(3, dialogue()), (4, dialogue()), (5, for_the_deaf())]);
    let doc = movie.sheet(&movie.held(&keep, Some(&file), &nothing), &keep);
    for id in [&sound, &sub] {
        assert_eq!(stands(&doc, id), ("drop".to_string(), BY_RULES.to_string()), "{id}");
        assert!(item(&doc, id).out_by_rules);
    }
    let kept = "kept as regular English, as decided at the last rip of this disc";
    assert_eq!(stands(&doc, &sub_id(3)).1, kept);

    let said = answered(&doc, &[(sound.clone(), "drop"), (sub.clone(), "drop"), (sub_id(3), "regular")]);
    let held = movie.held(&keep, Some(&file), &said.overrides);
    let file = movie.file(&held, &keep, &said.overrides, &[], &said);
    let held = movie.held(&keep, Some(&file), &nothing);
    let doc = movie.sheet(&held, &keep);
    for id in [&sound, &sub] {
        assert_eq!(stands(&doc, id), ("drop".to_string(), BY_THE_USER.to_string()), "{id}");
        assert!(!item(&doc, id).out_by_rules);
    }
    assert_eq!(stands(&doc, &sub_id(3)).1, "kept as regular English, from an earlier answer for this disc");
    // A job from before the choices reads as it did, whoever decided.
    let mut old = held.clone();
    decided(&mut old).audio.remembered_by.clear();
    decided(&mut old).subtitles.remembered_by.clear();
    let doc = sheet_of(&old, &movie.disc, None);
    assert_eq!([&sound, &sub].map(|id| stands(&doc, id).1), [BY_THE_USER, BY_THE_USER]);
}

#[test]
fn the_sheet_names_what_was_left_out() {
    let noted = |note: Note, detail: &str| Noted { note, stream: None, detail: detail.to_string() };
    let version = noted(Note::TitleLeftOut, "title 3 is another version of title 2, and only the longest is kept");
    let label = noted(
        Note::UnlistedLabelCut,
        "title 2's label A\u{202e} Cut names a cut TheDiscDB does not list as a main movie",
    );
    let other = noted(Note::PossibleCommentary, "another note of the plan");
    let own = noted(Note::OldFileKept, "a note of the job");
    let disc = film_disc();
    let mut held = record(&disc);
    held.notes = vec![own.clone()];
    held.plan.as_mut().unwrap().notes = vec![version.clone(), other, label.clone()];
    let keep = todays_answers();
    let version_line = "Title 3 is another version of title 2, and only the longest is kept.\n";
    let label_line = "Title 2's label A Cut names a cut TheDiscDB does not list as a main movie.\n";

    // Between the last point and the files.
    let doc = sheet_of(&held, &disc, Some(&keep));
    assert_eq!(doc.notes, [own.clone(), version.clone(), label.clone()]);
    let sheet = render(&doc);
    assert!(sheet.ends_with(&format!(".\n\n{version_line}{label_line}\nFiles as: {FINAL}\n")), "{sheet}");
    assert!(!sheet.contains("note of the"), "{sheet}");
    assert_eq!(job_summary(&held).notes, doc.notes);
    // A filed job says so too, and a job held after its copy.
    let mut filed = held.clone();
    (filed.state, filed.filed_unix) = (State::Filed, Some(1_800_001_000));
    assert!(render(&sheet_of(&filed, &disc, Some(&keep))).contains(version_line));
    let copy = copy_disc();
    let mut copied = copy_hold(&copy);
    copied.plan.as_mut().unwrap().notes = vec![version.clone()];
    let doc = sheet_of(&copied, &copy, Some(&keep));
    assert_eq!(doc.notes, [version]);
    assert!(render(&doc).ends_with(&format!("\n\n{version_line}")), "{}", render(&doc));

    // Where a review or a remembered file assigned the titles, the plan's own choice is not said.
    held.plan.as_mut().unwrap().titles[0].remembered = true;
    let doc = sheet_of(&held, &disc, Some(&keep));
    assert_eq!(doc.notes, [own.clone(), label.clone()]);
    assert!(render(&doc).ends_with(&format!(".\n\n{label_line}\nFiles as: {FINAL}\n")));
    assert_eq!(job_summary(&held).notes, [own.clone(), label]);

    // A job from before the choices has the document and the sheet it had.
    held.plan.as_mut().unwrap().titles[0].remembered = false;
    let before = sheet_of(&held, &disc, None);
    assert_eq!(before.notes, [own]);
    held.plan.as_mut().unwrap().notes = vec![];
    assert_eq!(before, sheet_of(&held, &disc, None));
}

/// KP2-E16: a track that is out only because another of its language is kept comes back when that one goes.
#[test]
fn drop_on_a_track_that_is_out_already_counts() {
    let ordinary = group(&[(Key::SubtitlesForDeaf, "ordinary")]);
    let movie = Movie::with_subtitles(&[dialogue(), for_the_deaf()]);
    let (plain, deaf) = (sub_id(2), sub_id(3));
    let held = movie.first(&ordinary);
    assert_eq!(kept_subtitles(&held), [2]);
    let doc = movie.sheet(&held, &ordinary);
    assert_eq!([&plain, &deaf].map(|id| item(&doc, id).out_by_rules), [false, true]);
    assert_eq!((item(&doc, &deaf).stands.as_str(), stands_as(item(&doc, &deaf), "drop")), ("drop", false));
    // The one word alone brings the other track back, and both leave no track.
    let one = answered(&doc, &[(plain.clone(), "commentary")]);
    assert_eq!(kept_subtitles(&movie.held(&ordinary, None, &one.overrides)), [3]);
    let said = answered(&doc, &[(plain.clone(), "commentary"), (deaf.clone(), "drop")]);
    assert_eq!(
        said.overrides.subtitles,
        [(2, SubtitleOverride::Commentary), (3, SubtitleOverride::Drop)]
            .map(|(stream, action)| SubtitleTrackOverride { title: SCAN_TITLE, stream, action })
    );
    assert_eq!(check(&doc, &said.overrides), Ok(()));
    let mut held = movie.held(&ordinary, None, &said.overrides);
    assert_eq!(kept_subtitles(&held), [0; 0]);

    // The track left out as a commentary is not out by the word "drop", the other one is.
    (held.state, held.filed_unix) = (State::Filed, Some(1_800_001_000));
    let filed = movie.sheet(&held, &ordinary);
    assert_eq!([&plain, &deaf].map(|id| item(&filed, id).out_by_rules), [true, false]);
    let again = answered(&filed, &[(plain.clone(), "drop"), (deaf.clone(), "drop")]);
    let dropped = SubtitleTrackOverride { title: SCAN_TITLE, stream: 2, action: SubtitleOverride::Drop };
    assert_eq!((&again.overrides.subtitles, again.named.len()), (&vec![dropped.clone()], 2));
    // It is stored as "drop", and the next rip takes it as the user's.
    let mut both = said.overrides.clone();
    both.subtitles[0] = dropped;
    let after = movie.held(&ordinary, None, &both);
    let file = movie.file(&after, &ordinary, &both, &[], &again);
    for stream in [2, 3] {
        assert_eq!(movie.subtitle_entry(&file, stream), Some((SubtitleOverride::Drop, Some(By::User))));
    }
    let next = movie.sheet(&movie.held(&ordinary, Some(&file), &Overrides::default()), &ordinary);
    assert_eq!([&plain, &deaf].map(|id| item(&next, id).out_by_rules), [false, false]);
    assert!(answered(&next, &[(deaf.clone(), "drop")]).overrides.ask_nothing_new());

    // The same for sound: a track left out as a commentary is dropped by the word.
    let keep = todays_answers();
    let two = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_AC3_2CH]);
    let second = sound_id(2);
    let said = answered(&two.sheet(&two.first(&keep), &keep), &[(second.clone(), "commentary")]).overrides;
    let doc = two.sheet(&two.held(&keep, None, &said), &keep);
    assert_eq!(stands(&doc, &second).0, "drop");
    assert!(item(&doc, &second).out_by_rules);
    let drop = answered(&doc, &[(second.clone(), "drop")]).overrides;
    assert_eq!(drop.audio, [AudioTrackOverride { title: SCAN_TITLE, stream: 2, action: AudioOverride::Drop }]);
    assert!(!item(&two.sheet(&two.held(&keep, None, &drop), &keep), &second).out_by_rules);

    // Enter gives what stands and no answer (KP3-E1), on a kept audio description too.
    let entered = |doc: &ReviewDoc, id: &String| {
        let words = vec![(id.clone(), item(doc, id).stands.clone())];
        let given = answers_given(doc, &words, &BTreeSet::from([id.clone()])).unwrap();
        assert_eq!(given, Answers { overrides: Overrides::default(), labels: vec![], named: BTreeMap::new() }, "{id}");
    };
    let doc = movie.sheet(&movie.first(&ordinary), &ordinary);
    entered(&doc, &plain);
    entered(&doc, &deaf);
    entered(&filed, &plain);
    let keep = group(&[(Key::SoundForBlind, "keep")]);
    let described = flagged(ENG_AC3_2CH, DESCRIPTION);
    let blind = Movie::of("en", &[ENG_TRUEHD_ATMOS, &described]);
    let doc = blind.sheet(&blind.first(&keep), &keep);
    assert!(item(&doc, &second).special);
    entered(&doc, &second);
}

/// KP2-R3: the word says what the track is, and its language still counts.
#[test]
fn a_commentary_in_another_language_stays_on_the_sheet() {
    const OTHER: &str = "dropped: you said it is a commentary, and its language is not one you want";
    let mut movie = Movie::of("en", &[ENG_TRUEHD_ATMOS, ENG_PGS, FRA_PGS]);
    movie.events = BTreeMap::from([(2, dialogue()), (3, dialogue())]);
    let french = sub_id(3);
    let (keep, nothing) = (todays_answers(), Overrides::default());
    let rip = |file: &Remembered, answers: &Overrides| movie.held(&keep, Some(file), answers);
    let no_words = answered(&movie.sheet(&movie.first(&keep), &keep), &[]);
    // The rules' own "drop" makes no item, in the first rip or in the next one.
    let first = movie.first(&keep);
    assert!(!has_item(&movie.sheet(&first, &keep), &french));
    let by_rules = movie.file(&first, &keep, &nothing, &[], &no_words);
    assert_eq!(movie.subtitle_entry(&by_rules, 3), Some((SubtitleOverride::Drop, Some(By::Rules))));
    assert!(!has_item(&movie.sheet(&rip(&by_rules, &nothing), &keep), &french));

    // The user kept it in an earlier rip, and now calls it a commentary.
    let answer = |action| Overrides {
        subtitles: vec![SubtitleTrackOverride { title: SCAN_TITLE, stream: 3, action }],
        ..Overrides::default()
    };
    let regular = answer(SubtitleOverride::Keep { role: SubtitleRole::Regular });
    let kept = movie.file(&movie.held(&keep, None, &regular), &keep, &regular, &[], &no_words);
    let held = rip(&kept, &nothing);
    assert_eq!(kept_subtitles(&held), [2, 3]);
    let said = answered(&movie.sheet(&held, &keep), &[(french.clone(), "commentary")]);
    assert_eq!(said.overrides, answer(SubtitleOverride::Commentary));
    let held = rip(&kept, &said.overrides);
    assert_eq!(kept_subtitles(&held), [2]);
    let doc = movie.sheet(&held, &keep);
    assert_eq!(stands(&doc, &french), ("drop".to_string(), OTHER.to_string()));
    assert!(item(&doc, &french).out_by_rules);
    // The next rip shows it too, and the word can be taken back.
    let called = movie.file(&held, &keep, &said.overrides, &[], &no_words);
    assert_eq!(movie.subtitle_entry(&called, 3), Some((SubtitleOverride::Commentary, Some(By::User))));
    let doc = movie.sheet(&rip(&called, &nothing), &keep);
    assert_eq!(stands(&doc, &french), ("drop".to_string(), OTHER.to_string()));
    let back = answered(&doc, &[(french.clone(), "regular")]);
    assert_eq!(kept_subtitles(&rip(&called, &back.overrides)), [2, 3]);
    // The user's own "drop" stays on the sheet as well.
    let gone = answer(SubtitleOverride::Drop);
    let file = movie.file(&rip(&kept, &gone), &keep, &gone, &[], &no_words);
    let doc = movie.sheet(&rip(&file, &nothing), &keep);
    assert_eq!(stands(&doc, &french).1, "dropped: an earlier answer for this disc said so");
    assert!(!item(&doc, &french).out_by_rules);
}

#[test]
fn only_the_user_s_word_reads_as_the_user_s() {
    let kept = group(&[(Key::SpecialSubtitles, "keep")]);
    let left_out = todays_answers();
    let said = "dropped: you said it is a commentary, and special subtitles are left out";
    // The DVD's flag.
    let comments = flagged(ENG_PGS, COMMENTARY);
    let mut by_flag = Movie::on_dvd("en", &[ENG_TRUEHD_ATMOS, ENG_PGS, ENG_PGS, &comments]);
    // TheDiscDB's description, in a list of tracks that is the scan's.
    let subtitles = |index: u32, description: &str| {
        serde_json::json!({"index": index, "type": "Subtitles", "name": "HDMV PGS Subtitles", "language_code": "eng",
                           "language": "English", "description": description})
    };
    let listed = [
        serde_json::json!({"index": 0, "type": "Video", "name": "MpegH HEVC Main10@L5.1"}),
        serde_json::json!({"index": 1, "type": "Audio", "name": "TrueHD Atmos", "audio_type": "Surround 7.1",
                           "language_code": "eng", "language": "English"}),
        subtitles(2, ""),
        subtitles(3, ""),
        subtitles(4, "Commentary by the director"),
    ];
    let lines = [dialogue(), for_the_deaf(), other_lines()];
    let mut by_description = Movie::with_subtitles(&lines);
    by_description.discdb = Some(serde_json::from_value(serde_json::json!({"index": 0, "tracks": listed})).unwrap());
    // The text, which is not sure.
    let mut by_text = Movie::with_subtitles(&lines);
    let review = Some("subtitle_ambiguous".to_string());
    let read = Decision { role: Role::Drop, review, note: Some(COMMENTARY_NOTE.to_string()) };
    by_text.text = Some(BTreeMap::from([(4, read)]));
    by_flag.events = by_text.events.clone();

    let commentary = sub_id(4);
    for (movie, mark) in [
        (&by_flag, "dropped: the disc marks it as a director's commentary"),
        (&by_description, "dropped: its timing does not follow the movie's dialogue"),
        (&by_text, "dropped: its timing does not follow the movie's dialogue"),
    ] {
        let held = movie.first(&kept);
        let doc = movie.sheet(&held, &kept);
        assert_eq!(stands(&doc, &commentary).0, "commentary", "{mark}");
        // Approved as it stood, so the entry is the user's (KP3-R9), but the word was the mark's.
        let nothing = Overrides::default();
        let file = movie.file(&held, &kept, &nothing, &[commentary.clone()], &answered(&doc, &[]));
        assert_eq!(movie.subtitle_entry(&file, 4), Some((SubtitleOverride::Commentary, Some(By::User))));
        let doc = movie.sheet(&movie.held(&left_out, Some(&file), &nothing), &left_out);
        let (word, verdict) = stands(&doc, &commentary);
        assert_eq!(word, "drop");
        assert!(verdict.starts_with(mark), "{verdict}");
        // As the first rip of the disc under these answers says it.
        assert_eq!(stands(&movie.sheet(&movie.first(&left_out), &left_out), &commentary).1, verdict);
        assert!(item(&doc, &commentary).out_by_rules);
    }

    // A track that no mark calls a commentary is one by the user's word alone.
    let movie = Movie::with_subtitles(&lines[..2]);
    let doc = movie.sheet(&movie.first(&kept), &kept);
    let word = answered(&doc, &[(sub_id(3), "commentary")]);
    let file = movie.file(&movie.held(&kept, None, &word.overrides), &kept, &word.overrides, &[], &word);
    let doc = movie.sheet(&movie.held(&left_out, Some(&file), &Overrides::default()), &left_out);
    assert_eq!(stands(&doc, &sub_id(3)), ("drop".to_string(), said.to_string()));
}

/// A group's one sentence and one question speak for every title of it, so titles whose sound is held for different
/// causes, or is not the same, are no group (T43-R19).
#[test]
fn titles_whose_sound_differs_in_kind_are_no_group() {
    let disc = rival_disc();
    let keep = group(&[(Key::Commentaries, "keep"), (Key::SoundForBlind, "keep")]);
    let groups = |show: &JobRecord| {
        let doc = short_sheet_of(show, &disc, Some(&keep));
        let sound = doc.points.iter().filter(|point| point.kind == PointKind::Audio);
        sound.map(|point| (point.group.len(), point.sentence.clone())).collect::<Vec<_>>()
    };
    let mut show = a_show(&disc);
    for title in &mut show.titles {
        title.decision.as_mut().unwrap().reviews = vec![ReviewReason::CommentaryDetected];
    }
    assert_eq!(groups(&show).iter().map(|(titles, _)| *titles).collect::<Vec<_>>(), [2]);
    // The second title's stereo track is one for blind viewers.
    show.titles[1].decision.as_mut().unwrap().audio.kept[1].kind = Some(SoundKind::AudioDescription);
    assert_eq!(groups(&show).iter().map(|(titles, _)| *titles).collect::<Vec<_>>(), [0, 0]);
    // Both wait for the movie's own sound, the one because of what the menu says.
    for title in &mut show.titles {
        let decision = title.decision.as_mut().unwrap();
        decision.reviews = vec![ReviewReason::NoWantedAudio];
        decision.audio.kept[1].kind = Some(SoundKind::AudioDescription);
    }
    let said = groups(&show);
    assert_eq!(said.len(), 1);
    assert!(said[0].1.contains("a commentary or another special track"), "{}", said[0].1);
    // Both leave the stereo track out for the disc's mark, the one title after the user's "drop" on it.
    for title in &mut show.titles {
        let audio = &mut title.decision.as_mut().unwrap().audio;
        audio.kept.retain(|track| track.stream == 1);
        audio.dropped = vec![(8, AudioDrop::Secondary)];
    }
    assert_eq!(groups(&show).len(), 1);
    show.titles[1].decision.as_mut().unwrap().audio.remembered_by = vec![(8, By::User)];
    assert_eq!(groups(&show).iter().map(|(titles, _)| *titles).collect::<Vec<_>>(), [0, 0]);
}

/// A Blu-ray that TheDiscDB knows, with the cinema version of film 1 (title 0, 2 h 24 min) and the extended one (title
/// 1, 3 h 14 min), and the settings of a job whose answer keeps the cinema version only.
struct TwoVersions {
    disc: Disc,
    database: DiscDbRecord,
    settings: Settings,
}

impl TwoVersions {
    /// The disc, with a title 2 of the length `other` that TheDiscDB does not name.
    fn beside(other: Option<&str>) -> TwoVersions {
        let streams: &[(u32, &[(u32, &str)])] = &[(0, UHD_VIDEO), (1, ENG_TRUEHD_ATMOS)];
        let title = |length, playlist, clip| [(8, "24"), (9, length), (11, "40000000000"), (16, playlist), (26, clip)];
        let cinema = title("2:24:00", "00800.mpls", "1");
        let extended = title("3:14:00", "00801.mpls", "2");
        let unnamed = title(other.unwrap_or_default(), "00802.mpls", "3");
        let mut titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            vec![(0, &cinema, streams), (1, &extended, streams)];
        titles.extend(other.map(|_| (2, &unnamed[..], streams)));
        let database = serde_json::json!({
            "media": {"title": "F", "type": "Movie", "external_ids": {"tmdb": "1"}},
            "titles": [
                {"index": 0, "source_file": "00800.mpls", "segment_map": "1", "duration": "2:24:00",
                    "item": {"title": "F", "type": "MainMovie"}},
                {"index": 1, "source_file": "00801.mpls", "segment_map": "2", "duration": "3:14:00",
                    "item": {"title": "F (Extended Edition)", "type": "MainMovie"}}
            ]
        });
        let mut keep = todays_answers();
        keep.cuts = Some(Cuts::Cinema);
        TwoVersions {
            disc: disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap(),
            database: serde_json::from_value(database).unwrap(),
            settings: Settings { movies_root: Some("M:/Movies".to_string()), ..settings_of(Some(&keep)) },
        }
    }

    /// The job's plan and decision with the TMDb record `film` in hand, after its review gave `answers`, if any; the
    /// plan is then made again from the first one.
    fn job(&self, film: &TmdbRecord, answers: Option<&Overrides>) -> JobRecord {
        let library = LibraryFacts::default();
        let planned = |earlier: Option<&Plan>| {
            let discdb_by_fingerprint = Some(&self.database);
            crate::plan::plan(&PlanInputs {
                disc: &self.disc,
                fingerprint: None,
                disc_id: None,
                lookups: LookupInputs { discdb_by_fingerprint, record: Some(film), ..LookupInputs::default() },
                remembered: None,
                overrides: earlier.and(answers),
                earlier,
                sessions: &[],
                library: &library,
                settings: &self.settings,
            })
            .unwrap()
        };
        let first = planned(None);
        assert_eq!(first.titles.iter().map(|title| title.title).collect::<Vec<_>>(), [0]);
        let plan = if answers.is_some() { planned(Some(&first)) } else { first };
        assert_eq!(plan.identity.tmdb, Some(film.identity));
        let decision = decide(&DecisionInputs {
            plan: &plan,
            disc: &self.disc,
            planned: &plan.titles[0],
            title: self.disc.title(0).unwrap(),
            audio: AudioFacts::default(),
            subtitles: SubtitleFacts::default(),
            record: Some(film),
            library: &library,
            rip_reviews: Vec::new(),
            read_errors: Vec::new(),
            overrides: answers,
            remembered_differs: false,
            missing: Vec::new(),
            folder: None,
            settings: &self.settings,
        })
        .unwrap();
        let mut held = record(&film_disc());
        held.titles[0].key = plan.titles[0].key.clone();
        held.titles[0].scan_title = 0;
        held.titles[0].decision = Some(decision);
        held.plan = Some(plan);
        held
    }

    /// The sheet of `job` built for `with`, with the TMDb record `film` in hand.
    fn sheet(&self, job: &JobRecord, film: &TmdbRecord, with: ReviewWith) -> ReviewDoc {
        let none = BTreeMap::new();
        build(&DocInputs {
            record: job,
            disc: &self.disc,
            staged: &none,
            lines: &BTreeMap::new(),
            unread: &BTreeMap::new(),
            collisions: &none,
            nothing_at: &BTreeSet::new(),
            all: false,
            rip: RipCheck::Kept,
            search: None,
            with,
            tmdb: Some(film),
            tmdb_missing: None,
            folder: None,
            sessions: &[],
            session_order: &[],
            settings: &self.settings,
        })
        .unwrap()
    }
}

/// What the check of the film's length found in `job` (PU-1).
fn short_of(job: &JobRecord) -> Option<ShortFilm> {
    job.titles[0].decision.as_ref().unwrap().short
}

/// KP3-E35: the check counts the version that the answer leaves out, so the disc holds as much of the film as that one
/// runs. The title that is filed is named with its own length.
#[test]
fn the_sheet_of_a_short_film_counts_a_version_left_out() {
    let film = film_of(300);
    for (other, line) in [
        (None, "this disc holds 3 h 14 min of a movie that runs 5 h. It may be one of two discs."),
        (
            Some("4:00:00"),
            "the title filed as the movie runs 2 h 24 min, and the movie runs 5 h. Another title on this disc is long \
             enough to be the movie.",
        ),
    ] {
        let two = TwoVersions::beside(other);
        let job = two.job(&film, None);
        assert_eq!(short_of(&job), Some(ShortFilm { seconds: 11_640, runtime_min: 300 }), "{other:?}");
        let doc = two.sheet(&job, &film, ReviewWith::default());
        assert_eq!(titles_point(&doc).sentence, format!("Titles: {line} Approving files it as it stands."));
        assert_eq!(doc.not_ripped, 0);
    }
}

/// KP3-E35: what the sheet says of a film that the user names is what the job's next decision finds.
#[test]
fn the_sheet_and_the_check_measure_a_named_film_alike() {
    let two = TwoVersions::beside(None);
    let own = film_of(194);
    let job = two.job(&own, None);
    assert_eq!(short_of(&job), None);
    let answers = Overrides { identity: named(2).identity, ..Overrides::default() };
    for (minutes, short) in [(240, None), (300, Some(ShortFilm { seconds: 11_640, runtime_min: 300 }))] {
        let film = tmdb_of(TmdbKind::Movie, 2, Some(minutes));
        assert_eq!(two.sheet(&job, &film, named(2)).identity.short, short, "{minutes}");
        assert_eq!(short_of(&two.job(&film, Some(&answers))), short, "{minutes}");
    }
    // With no title ripped there is nothing to measure, as on every other sheet.
    let mut copied = job;
    copied.plan.as_mut().unwrap().mode = Mode::Copy;
    copied.titles[0].rip_index = None;
    let film = tmdb_of(TmdbKind::Movie, 2, Some(300));
    assert_eq!(two.sheet(&copied, &film, named(2)).identity.short, None);
}

/// KP3-E35: the user names the title, so it is measured alone. The longer version was left out by their answer, and
/// remembering the film would leave it out again, so the sheet does not advise that.
#[test]
fn a_version_left_out_is_not_got_at_by_remembering_the_film() {
    let two = TwoVersions::beside(None);
    let film = film_of(194);
    let titles = vec![TitleOverrideEntry { title: 0, role: TitleRole::Feature }];
    let job = two.job(&film, Some(&Overrides { titles, ..Overrides::default() }));
    assert_eq!(short_of(&job), Some(ShortFilm { seconds: 8640, runtime_min: 194 }));
    let doc = two.sheet(&job, &film, ReviewWith::default());
    assert_eq!(
        titles_point(&doc).sentence,
        "Titles: the title filed as the movie runs 2 h 24 min, and the movie runs 3 h 14 min. Another title on this \
         disc is long enough to be the movie. Approving files it as it stands."
    );
    assert_eq!(doc.not_ripped, 0);
}

/// KP3-E36: the sheet of a short film says that approving files it only where the approval is taken. KC-9 refuses one
/// that leaves a wanted title without the movie's own sound.
#[test]
fn a_short_film_that_would_be_silent_is_not_said_to_be_filed_as_it_stands() {
    let path = |file: &str| {
        Some(NamedPath { root: "M:/Movies".to_string(), components: vec![], path: format!("M:/Movies/{file}.mkv") })
    };
    let line = format!("Titles: {}", lower_first(HALF_LINE));
    let promised = format!("{line} {FILES_AS_IT_STANDS}");
    let described = flagged(ENG_AC3_2CH, DESCRIPTION);
    let today = todays_answers();
    let for_the_blind = group(&[(Key::SoundForBlind, "keep")]);
    // Its sound: in other languages only, only one for blind viewers, one track without a language, and its own.
    let foreign: &[&[(u32, &str)]] = &[SPA_AC3_6CH, SPA_AC3_6CH];
    for (streams, keep, files) in [
        (foreign, &today, false),
        (&[SPA_AC3_6CH, &described][..], &for_the_blind, false),
        (&[NAMELESS_AC3_2CH][..], &today, true),
        (&[ENG_TRUEHD_ATMOS][..], &today, true),
    ] {
        let movie = Movie::of("en", streams);
        let mut held = held_as_short(movie.first(keep));
        decided(&mut held).path = path("F");
        let doc = short_sheet_of(&held, &movie.disc, Some(keep));
        assert_eq!(check(&doc, &Overrides::default()).is_ok(), files, "{streams:?}");
        assert_eq!(&titles_point(&doc).sentence, if files { &promised } else { &line }, "{streams:?}");
        // A job from before the choices is not judged by its sound.
        let before = short_sheet_of(&held, &movie.disc, None);
        assert_eq!(check(&before, &Overrides::default()), Ok(()));
        assert_eq!(titles_point(&before).sentence, promised, "{streams:?}");
    }

    // One wanted title without sound is enough, beside one that has it; not wanted, it needs none.
    let disc = rival_disc();
    let mut two = held_as_short(rivals(&disc));
    two.plan.as_mut().unwrap().reviews = vec![];
    for (title, file) in two.titles.iter_mut().zip(["F", "F - Longer"]) {
        let decision = title.decision.as_mut().unwrap();
        (decision.path, decision.reviews) = (path(file), vec![ReviewReason::FilmTooShort]);
    }
    let sentence = |two: &JobRecord| titles_point(&short_sheet_of(two, &disc, Some(&today))).sentence.clone();
    assert_eq!(sentence(&two), promised);
    let audio = &mut two.titles[1].decision.as_mut().unwrap().audio;
    audio.kept = vec![];
    audio.dropped = vec![(1, AudioDrop::Secondary), (8, AudioDrop::Secondary)];
    assert_eq!(sentence(&two), line);
    two.plan.as_mut().unwrap().titles[1].role = PlannedRole::NotWanted;
    assert_eq!(sentence(&two), promised);
}
