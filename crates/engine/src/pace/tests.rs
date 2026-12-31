use std::fs;
use std::path::PathBuf;

use lazymkv_core::job::FailureClass;
use lazymkv_core::keep::{
    todays_answers, Keep, KeepOrLeave, Language, SoundLanguages, SubtitleLanguages, PASSES_FILE,
};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::lookup::LookupInputs;
use lazymkv_core::pace::{When, PACE_KEPT};
use lazymkv_core::plan::extras::ExtraKind;
use lazymkv_core::plan::movie::LibraryFacts;
use lazymkv_core::plan::{plan as make_plan, Mode, PlanInputs, PlannedRole};
use lazymkv_core::record::{TitleRecord, JOB_FORMAT};
use lazymkv_core::settings::AgentCommandSetting;
use lazymkv_core::testsupport::{Scratch, ScratchExt};
use lazymkv_platform::fakes::FakeHost;

use super::*;
use crate::menu_runtime::testparts::Access;
use PaceKind::{Checksums, Extract, ExtractExtra, Levels, MenuMap, Reading, Remux, Rip, RipExtra, Subtitles};

const JOB: &str = "a-1";
const SECOND: u64 = 1000;

/// A job of one scenario's disc that was just planned: its folder with scan.txt and meta.json, and its record.
struct Case {
    scratch: Scratch,
    record: JobRecord,
    settings: Settings,
    watch: Watch,
}

pub(crate) fn scan_text(scenario: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios").join(scenario).join("scan.txt");
    fs::read_to_string(path).unwrap()
}

/// The plan of the disc in `scan`, by `settings`.
pub(crate) fn plan_of(scan: &str, settings: &Settings) -> Plan {
    let typed = disc(&parse(scan)).unwrap();
    make_plan(&PlanInputs {
        disc: &typed,
        fingerprint: Some("ABC"),
        disc_id: None,
        lookups: LookupInputs::default(),
        remembered: None,
        overrides: None,
        earlier: None,
        sessions: &[],
        library: &LibraryFacts::default(),
        settings,
    })
    .unwrap()
}

fn title_of(planned: &PlannedTitle) -> TitleRecord {
    TitleRecord {
        key: planned.key.clone(),
        scan_title: planned.title,
        rip_index: None,
        attempts: 0,
        verified: false,
        verify_failures: 0,
        read_errors: Vec::new(),
        rip_reviews: Vec::new(),
        decision: None,
        filed: None,
        in_library: None,
        rip_started_ms: None,
        copy_index: None,
        read_failures: 0,
        left_out: None,
    }
}

pub(crate) fn record_of(plan: Plan) -> JobRecord {
    JobRecord {
        format: JOB_FORMAT.to_string(),
        id: JOB.to_string(),
        fingerprint: "ABC".to_string(),
        disc_id: None,
        drive: "tok0".to_string(),
        created_unix: 1,
        updated_unix: 1,
        state: State::Ripping,
        message: None,
        rip_again: false,
        profile: "job.mmcp.xml".to_string(),
        titles: plan.titles.iter().map(title_of).collect(),
        plan: Some(plan),
        filed_unix: None,
        collisions: Vec::new(),
        notes: Vec::new(),
        tuning_copy: None,
        rip_deleted_unix: None,
        copy_read_failures: 0,
        titles_read: 0,
        unread: false,
    }
}

/// A watch of an engine that has no menu program.
fn watch() -> Watch {
    let agent = AgentSeam {
        refused: None,
        starter: lazymkv_platform::native_user_starter(),
        home: None,
        runner: None,
        menu: None,
        worker: None,
        launcher: None,
        release_runtime: None,
        menu_work: None,
        path_var: None,
        registry: Arc::new(|_: &str, _: &str| None),
        access: Arc::new(Access::default()),
        lock: Arc::default(),
        env: Arc::new(|_: &str| None),
    };
    Watch::new(agent, Arc::new(FakeHost::new("2026-12-29", 1_800_000_000)))
}

/// Every track kept.
fn keep_all() -> Keep {
    let keep = Some(KeepOrLeave::Keep);
    Keep {
        sound_languages: Some(SoundLanguages::Every),
        commentaries: keep,
        sound_for_blind: keep,
        music_only: keep,
        picture_in_picture: keep,
        simpler_copy: keep,
        same_track_twice: keep,
        subtitle_languages: Some(SubtitleLanguages::Every),
        special_subtitles: keep,
        further_subtitles: keep,
        ..todays_answers()
    }
}

/// The settings with `keep` as the answers on what to keep; None is a job from before the choices.
fn settings(keep: Option<Keep>, evidence: bool) -> Settings {
    Settings { keep, keep_tuning_evidence: evidence, ..Settings::default() }
}

fn case(tag: &str, scenario: &str, settings: Settings) -> Case {
    let scan = scan_text(scenario);
    let mut plan = plan_of(&scan, &settings);
    if plan.titles.is_empty() {
        // Of a title without sound the plan makes no film by itself; a record of the disc does.
        plan.titles = plan_of(&scan_text("movie-direct"), &settings).titles;
    }
    let record = record_of(plan);
    let scratch = Scratch::new(tag);
    scratch.write("scan.txt", scan);
    scratch.write("meta.json", r#"{"volume_label":"SYNTHETIC_MOVIE","total_bytes":5000}"#);
    Case { scratch, record, settings, watch: watch() }
}

impl Case {
    /// The passes to come of the first title.
    fn passes(&self) -> Vec<PaceKind> {
        let scan = parse(&fs::read_to_string(self.scratch.0.join("scan.txt")).unwrap());
        let plan = self.record.plan.as_ref().unwrap();
        let typed = disc(&scan).unwrap();
        let (planned, mut listed) = (&plan.titles[0], Listed::new());
        passes_to_come(&self.scratch.0, &scan, &typed, plan, planned, &self.settings, &mut listed).unwrap().kinds
    }

    /// The job's line at `now_ms`, in the state of its record.
    fn line(&mut self, now_ms: u64) -> JobLine {
        self.line_in(&self.record.state.clone(), now_ms)
    }

    fn line_in(&mut self, state: &State, now_ms: u64) -> JobLine {
        self.watch.line(&self.scratch.0, &self.record, &self.settings, state, now_ms).expect("the job has a line")
    }

    /// The kinds and titles that are to come until the disc is out, and from then on.
    fn to_come(&mut self) -> Option<(Vec<Work>, Vec<Work>)> {
        let to_come = self.line(0).to_come?;
        Some((to_come.disc.unwrap_or_default(), to_come.library.unwrap_or_default()))
    }

    fn key(&self, at: usize) -> String {
        self.record.titles[at].key.clone()
    }

    fn piece(&self, kind: PaceKind, at: usize) -> Work {
        Work { kind, title: Some(self.key(at)), size: Some(4096) }
    }

    fn running(&mut self, now_ms: u64) -> (Option<f64>, f64, u64) {
        let running = self.line(now_ms).running.expect("a piece runs");
        (running.fraction, running.from, running.elapsed_ms)
    }
}

fn kinds(pieces: &[Work]) -> Vec<PaceKind> {
    pieces.iter().map(|piece| piece.kind).collect()
}

/// By the rules of what to keep over each scenario's listing: one English DTS-HD MA track; the same with two English
/// PGS tracks; no sound; two English tracks, DTS-HD MA and AC-3; and two English DTS-HD MA tracks.
#[test]
fn the_passes_to_come_follow_today_s_rules() {
    let leave = Some(KeepOrLeave::LeaveOut);
    let no_commentary = || Keep { commentaries: leave, ..keep_all() };
    let no_twin = || Keep { same_track_twice: leave, ..keep_all() };
    let no_further = || Keep { further_subtitles: leave, ..keep_all() };
    let (alone, subs, silent) = ("movie-direct", "movie-direct-two-subs", "movie-direct-no-audio");
    let (two, alike) = ("movie-direct-two-audio", "movie-direct-two-audio-alike");
    for (scenario, keep, evidence, expected) in [
        // From before the choices: step 10 with two subtitle tracks, and a sound pass wherever there is sound.
        (alone, None, true, vec![Levels]),
        (alone, None, false, vec![Checksums]),
        (subs, None, true, vec![Subtitles, Reading, Levels]),
        (subs, None, false, vec![Subtitles, Reading, Checksums]),
        (silent, None, true, vec![]),
        (silent, None, false, vec![]),
        // With the choices only what can change something, and with the evidence all of it.
        (alone, Some(keep_all()), true, vec![Levels]),
        (alone, Some(keep_all()), false, vec![]),
        (subs, Some(keep_all()), true, vec![Subtitles, Reading, Levels]),
        (subs, Some(keep_all()), false, vec![]),
        (silent, Some(keep_all()), true, vec![]),
        (subs, Some(no_further()), false, vec![Subtitles, Reading]),
        (two, Some(no_commentary()), false, vec![Levels]),
        (two, Some(no_twin()), false, vec![]),
        (alike, Some(no_twin()), false, vec![Checksums]),
    ] {
        let case = case("pace-rules", scenario, settings(keep.clone(), evidence));
        assert_eq!(case.passes(), expected, "{scenario} {evidence} {keep:?}");
    }
}

/// What the title's passes.json says goes before what the listing says.
#[test]
fn a_pass_that_does_not_run_is_not_counted() {
    let mut case = case("pace-nothing-due", "movie-direct-two-subs", settings(None, false));
    case.settings.keep = Some(todays_answers());
    assert!(!case.passes().is_empty(), "the listing alone asks for passes");
    let path = format!("{}/{PASSES_FILE}", case.key(0));
    let write = |case: &Case, passes: &PassesFile| {
        case.scratch.write(&path, serde_json::to_string(passes).unwrap());
    };
    write(&case, &nothing_due("made up"));
    assert_eq!(case.passes(), []);
    // The file's own word on the evidence counts, whatever the setting says now.
    write(&case, &PassesFile { evidence: true, ..nothing_due("made up") });
    assert_eq!(case.passes(), [Subtitles, Reading, Levels]);
    // One that does not read counts as absent.
    case.scratch.write(&path, "{");
    let read_from_the_listing = case.passes();
    fs::remove_file(case.scratch.0.join(&path)).unwrap();
    assert_eq!(read_from_the_listing, case.passes());
    // So does one of another form.
    write(&case, &PassesFile { form: "made up".to_string(), ..nothing_due("made up") });
    assert_eq!(read_from_the_listing, case.passes());
    // Nobody decides a title that is not wanted, so nothing of it is due but the evidence.
    case.record.plan.as_mut().unwrap().titles[0].role = PlannedRole::NotWanted;
    assert_eq!(case.passes(), []);
    case.settings.keep_tuning_evidence = true;
    assert_eq!(case.passes(), [Subtitles, Reading, Levels]);
}

/// Three films on one disc, each of one sound track, so each has one pass and one remux.
fn three_titles(tag: &str) -> Case {
    let mut case = case(tag, "movie-direct-three-playlists", settings(None, true));
    let mut plan = case.record.plan.take().unwrap();
    assert_eq!(plan.mode, Mode::Direct);
    let role = PlannedRole::Feature { edition: None, theatrical: true };
    let film = PlannedTitle { role, ..plan.titles[0].clone() };
    let each = |title: u32| PlannedTitle { key: format!("t{title:02}-0080{title}"), title, ..film.clone() };
    plan.titles = (0..3).map(each).collect();
    case.record = record_of(plan);
    case
}

/// A movie, the first title of `three_titles`, and its other two as extras.
fn movie_and_extras(tag: &str) -> Case {
    let mut case = three_titles(tag);
    let mut plan = case.record.plan.take().unwrap();
    for title in &mut plan.titles[1..] {
        title.role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
    }
    case.record = record_of(plan);
    case
}

/// KP6-E24: an extra that is left out has no rip and no final file to come.
#[test]
fn an_extra_that_is_left_out_is_not_to_come() {
    let mut case = movie_and_extras("pace-extra-left-out");
    case.record.titles[1].left_out = Some("it could not be read".to_string());
    let (rips, library) = case.to_come().unwrap();
    assert_eq!(rips, [case.piece(Rip, 0), case.piece(RipExtra, 2)]);
    assert_eq!(library, [case.piece(Levels, 0), case.piece(Remux, 0), case.piece(Remux, 2)]);
    // While the movie is filed only the other extra is left.
    let filing = case.line_in(&State::Verified, 0).to_come.unwrap().library;
    assert_eq!(filing, Some(vec![case.piece(Remux, 2)]));
}

/// KP6-E26: the job's own first drive listing and scan say how long it takes before an extra begins to rip, and the
/// scan of its copy says it of an extraction. Nothing is known without them.
#[test]
fn the_job_s_own_scans_say_how_long_the_disc_takes_to_open() {
    let mut case = movie_and_extras("pace-opening");
    let ran = |case: &Case, name: &str, ms: u64| {
        let exit = format!(r#"{{"exit_code":0,"elapsed_ms":{ms},"lines":21}}"#);
        fs::write(case.scratch.0.join(format!("{name}.exit.json")), exit).unwrap();
    };
    assert_eq!(case.line(0).opening_ms, 0);
    ran(&case, "scan.txt", 23_000);
    let film = case.piece(Rip, 0);
    case.watch.began(JOB, film.clone(), 0);
    assert_eq!(case.line(0).opening_ms, 23_000);
    ran(&case, "drive-list.txt", 5_000);
    ran(&case, "copy-scan.txt", 9_000);
    case.watch.ended(JOB, &film);
    assert_eq!(case.line(0).opening_ms, 28_000);
    assert_eq!(case.line_in(&State::Extracting, 0).opening_ms, 9_000);
}

/// An extraction can go by a plan that is newer than the record's, so that one of them calls a title an extra and the
/// other does not.
#[test]
fn a_piece_is_known_whether_it_is_called_an_extra_s_or_not() {
    let mut case = movie_and_extras("pace-either-kind");
    let extracts = |case: &mut Case| -> Vec<Work> {
        let library = case.line_in(&State::Extracting, 0).to_come.unwrap().library.unwrap();
        library.into_iter().filter(|piece| piece.kind.of_movie() == Extract).collect()
    };
    let (film, first, second) = (case.piece(Extract, 0), case.piece(ExtractExtra, 1), case.piece(ExtractExtra, 2));
    assert_eq!(extracts(&mut case), [film.clone(), first.clone(), second.clone()]);
    case.watch.began(JOB, case.piece(ExtractExtra, 0), 0);
    assert_eq!(extracts(&mut case), [first.clone(), second.clone()]);
    case.watch.ended(JOB, &film);
    assert_eq!(case.line_in(&State::Extracting, 0).running, None);
    case.watch.ended(JOB, &case.piece(Extract, 1));
    assert_eq!(extracts(&mut case), [second]);
    case.watch.began(JOB, first.clone(), 0);
    case.watch.stopped(JOB);
    assert_eq!(extracts(&mut case).len(), 2);
}

#[test]
fn an_extra_that_cannot_be_read_does_not_take_the_library_time() {
    let mut case = movie_and_extras("pace-extra-unread");
    case.record.titles[1].read_failures = 2;
    assert!(!is_lost(&case.record, &State::Ripping));
    assert!(case.line(0).to_come.unwrap().library.is_some());
}

/// An extra is read only when every main title is done (`next_title`), so a job that has given one up reads no extra.
#[test]
fn the_extras_of_a_job_with_a_given_up_title_are_not_to_come() {
    let mut case = three_titles("pace-extra-lost");
    let mut plan = case.record.plan.take().unwrap();
    plan.titles[2].role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
    case.record = record_of(plan);
    case.record.titles[0].read_failures = 2;
    assert!(is_lost(&case.record, &State::Ripping));
    let disc = case.line(0).to_come.unwrap().disc;
    assert_eq!(disc, Some(vec![case.piece(Rip, 1)]));
}

#[test]
fn a_piece_that_is_done_or_runs_is_not_to_come() {
    let mut case = three_titles("pace-done");
    let rips = |case: &mut Case| -> Vec<Option<String>> {
        case.to_come().unwrap().0.into_iter().map(|piece| piece.title).collect()
    };
    let (first, second, third) = (case.key(0), case.key(1), case.key(2));
    assert_eq!(rips(&mut case), [Some(first), Some(second.clone()), Some(third.clone())]);

    let (one, two) = (case.piece(Rip, 0), case.piece(Rip, 1));
    case.watch.began(JOB, one.clone(), 0);
    assert_eq!(case.watch.running(JOB), Some(Rip));
    case.watch.ended(JOB, &one);
    assert_eq!(case.watch.running(JOB), None);
    case.watch.began(JOB, two.clone(), 0);
    assert_eq!(rips(&mut case), [Some(third.clone())]);
    assert_eq!(case.line(0).running.unwrap().work, two);
    // It could not be read, and is tried again.
    case.watch.stopped(JOB);
    assert_eq!(rips(&mut case), [Some(second), Some(third)]);

    // The levels at -30 dB run a second time, and what follows the measured end says so once more without a time.
    let levels = case.piece(Levels, 0);
    let is_to_come = |case: &mut Case| case.to_come().unwrap().1.contains(&levels);
    assert!(is_to_come(&mut case));
    for _ in 0..2 {
        case.watch.began(JOB, levels.clone(), 0);
        case.watch.ended(JOB, &levels);
        assert!(!is_to_come(&mut case));
    }
    case.watch.ended(JOB, &levels);
    assert!(!is_to_come(&mut case));
}

/// While a reading runs its size is the number of its events, and the end that closes a title gives none.
#[test]
fn a_reading_is_known_by_its_title_and_not_by_its_size() {
    let mut case = case("pace-reading", "movie-direct-two-subs", settings(None, false));
    case.record.state = State::Inspecting;
    let reading = |size| Work { kind: Reading, title: Some(case.record.titles[0].key.clone()), size };
    let (begun, closing) = (reading(Some(40)), reading(None));
    assert_eq!(kinds(&case.to_come().unwrap().1), [Subtitles, Reading, Checksums, Remux]);
    case.watch.began(JOB, begun.clone(), 0);
    assert_eq!(kinds(&case.to_come().unwrap().1), [Subtitles, Checksums, Remux]);
    assert_eq!(case.line(0).running.unwrap().work, begun);
    case.watch.ended(JOB, &closing);
    assert_eq!(case.watch.running(JOB), None);
    assert_eq!(kinds(&case.to_come().unwrap().1), [Subtitles, Checksums, Remux]);
}

/// Four closing ends follow the passes of a title. They end no piece of another title.
#[test]
fn an_end_of_another_piece_leaves_the_running_one() {
    let mut case = three_titles("pace-other-end");
    let (first, second) = (case.piece(Levels, 0), case.piece(Levels, 1));
    case.watch.began(JOB, second.clone(), 0);
    case.watch.ended(JOB, &first);
    case.watch.ended(JOB, &Work { kind: Checksums, ..second.clone() });
    assert_eq!(case.watch.running(JOB), Some(Levels));
    case.watch.ended(JOB, &second);
    assert_eq!(case.watch.running(JOB), None);
}

/// A MakeMKV that names its opening of the disc by other numbers than the driver knows: it counts to the end there, and
/// then again from nothing. Until the new count says something, the time of the opening stays counted as gone, since
/// the time that such a piece takes has it too.
#[test]
fn a_rip_that_opens_the_disc_has_no_speed_yet() {
    let mut case = case("pace-opens", "movie-direct", settings(None, false));
    let rip = case.piece(Rip, 0);
    case.watch.began(JOB, rip, 0);
    for (fraction, at) in [(1.0, 2), (0.0, 6), (0.6, 90), (0.0, 92), (0.1, 200)] {
        case.watch.fraction(JOB, fraction, at * SECOND);
        assert_eq!(case.running(at * SECOND).0, None, "{at}");
    }
    assert_eq!(case.running(211 * SECOND), (None, 0.0, 211 * SECOND));
    assert_eq!(case.running(212 * SECOND), (Some(0.1), 0.0, 120 * SECOND));
}

/// The driver says nothing of the opening, so a rip's first fraction comes when it begins to copy. The minutes before
/// it are no part of its speed, but of the time that such a piece takes.
#[test]
fn the_opening_of_the_disc_is_no_part_of_a_rip_s_speed() {
    let mut case = case("pace-copies", "movie-direct", settings(None, false));
    let rip = case.piece(Rip, 0);
    case.watch.began(JOB, rip, 0);
    assert_eq!(case.running(89 * SECOND), (None, 0.0, 89 * SECOND));
    case.watch.fraction(JOB, 0.0, 90 * SECOND);
    case.watch.fraction(JOB, 0.09, 209 * SECOND);
    assert_eq!(case.running(209 * SECOND), (None, 0.0, 209 * SECOND));
    case.watch.fraction(JOB, 0.1, 210 * SECOND);
    assert_eq!(case.running(210 * SECOND), (Some(0.1), 0.0, 120 * SECOND));

    case.watch.fraction(JOB, 0.05, 300 * SECOND);
    assert_eq!(case.running(419 * SECOND), (None, 0.05, 419 * SECOND));
    assert_eq!(case.running(420 * SECOND), (Some(0.05), 0.05, 120 * SECOND));
}

/// All else works from its beginning on, however late it first says how far it is.
#[test]
fn only_what_makemkv_runs_counts_from_its_first_fraction() {
    let mut case = case("pace-first", "movie-direct", settings(None, false));
    for kind in [Rip, RipExtra, PaceKind::Copy, Extract, ExtractExtra] {
        let work = case.piece(kind, 0);
        case.watch.began(JOB, work, 0);
        case.watch.fraction(JOB, 0.5, 600 * SECOND);
        assert_eq!(case.running(720 * SECOND), (Some(0.5), 0.5, 120 * SECOND), "{kind:?}");
    }
    for kind in [Subtitles, Reading, Levels, Checksums, MenuMap, Remux] {
        let work = case.piece(kind, 0);
        case.watch.began(JOB, work, 0);
        case.watch.fraction(JOB, 0.5, 600 * SECOND);
        assert_eq!(case.running(720 * SECOND), (Some(0.5), 0.0, 720 * SECOND), "{kind:?}");
    }
}

#[test]
fn a_clock_set_back_counts_anew() {
    let mut case = case("pace-clock", "movie-direct", settings(None, false));
    let rip = case.piece(Rip, 0);
    case.watch.began(JOB, rip.clone(), 1000 * SECOND);
    case.watch.fraction(JOB, 0.5, 1600 * SECOND);
    assert_eq!(case.running(1300 * SECOND), (None, 0.5, 0));
    case.watch.fraction(JOB, 0.6, 1500 * SECOND);
    assert_eq!(case.running(1500 * SECOND), (Some(0.6), 0.5, 200 * SECOND));

    // The fraction itself can be the first word after the clock was set back.
    case.watch.began(JOB, rip, 1000 * SECOND);
    case.watch.fraction(JOB, 0.5, 1600 * SECOND);
    case.watch.fraction(JOB, 0.7, 1300 * SECOND);
    assert_eq!(case.running(1420 * SECOND), (Some(0.7), 0.7, 120 * SECOND));
}

#[test]
fn odd_fractions_do_no_harm() {
    let mut case = case("pace-odd", "movie-direct", settings(None, false));
    // Without a running piece there is nothing to count.
    case.watch.fraction(JOB, 0.5, 0);
    assert_eq!(case.line(0).running, None);
    let rip = case.piece(Rip, 0);
    case.watch.began(JOB, rip, 0);
    case.watch.fraction(JOB, 0.25, SECOND);
    for odd in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        case.watch.fraction(JOB, odd, 2 * SECOND);
    }
    assert_eq!(case.running(200 * SECOND), (Some(0.25), 0.25, 199 * SECOND));
    case.watch.fraction(JOB, 7.0, 201 * SECOND);
    assert_eq!(case.running(201 * SECOND), (Some(1.0), 0.25, 200 * SECOND));
    case.watch.fraction(JOB, -7.0, 202 * SECOND);
    assert_eq!(case.running(322 * SECOND), (Some(0.0), 0.0, 120 * SECOND));
}

/// A piece that says no fraction, as the menu map, counts down by its time however long it runs.
#[test]
fn a_piece_that_says_no_fraction_has_none() {
    let mut case = case("pace-silent", "movie-direct", settings(None, false));
    case.record.state = State::Inspecting;
    case.watch.began(JOB, Work { kind: MenuMap, title: None, size: None }, 0);
    assert_eq!(case.running(600 * SECOND), (None, 0.0, 600 * SECOND));
}

#[test]
fn a_title_ripped_again_counts_whole_from_its_second_start() {
    let mut case = case("pace-again", "movie-direct", settings(None, false));
    let rip = case.piece(Rip, 0);
    case.watch.began(JOB, rip.clone(), 0);
    case.watch.fraction(JOB, 0.9, 500 * SECOND);
    case.watch.ended(JOB, &rip);
    assert!(!case.record.titles[0].verified);
    assert_eq!(case.to_come().unwrap().0, []);
    case.watch.began(JOB, rip.clone(), 700 * SECOND);
    assert_eq!(case.running(900 * SECOND), (None, 0.0, 200 * SECOND));
    assert_eq!(case.to_come().unwrap().0, []);
}

#[test]
fn another_plan_is_read_again() {
    let mut case = three_titles("pace-plan");
    let library = |case: &mut Case| case.to_come().map(|(_, library)| library.len());
    // A pass and a remux of each of the three titles.
    assert_eq!(library(&mut case), Some(6));
    let whole = case.record.plan.clone().unwrap();
    let with = |titles: usize| {
        let mut plan = whole.clone();
        plan.titles.truncate(titles);
        Some(plan)
    };
    case.record.plan = with(2);
    assert_eq!(library(&mut case), Some(4));

    let scan = fs::read(case.scratch.0.join("scan.txt")).unwrap();
    fs::remove_file(case.scratch.0.join("scan.txt")).unwrap();
    // What was read for this plan stays.
    assert_eq!(library(&mut case), Some(4));
    case.record.plan = with(1);
    assert_eq!(library(&mut case), None);
    case.scratch.write("scan.txt", scan);
    assert_eq!(library(&mut case), None);
    let rip = case.piece(Rip, 0);
    case.watch.began(JOB, rip, 0);
    assert_eq!(library(&mut case), None, "a piece of news does not bring the listing back");
    case.record.plan = with(2);
    assert_eq!(library(&mut case), Some(4));
}

/// The measuring step writes passes.json before its first run, so the next news of the job shows it, and nothing is
/// read in between.
#[test]
fn the_passes_are_read_again_after_a_piece_of_news() {
    let mut case = case("pace-news", "movie-direct", settings(Some(keep_all()), true));
    case.record.state = State::Inspecting;
    let library = |case: &mut Case| kinds(&case.to_come().unwrap().1);
    assert_eq!(library(&mut case), [Levels, Remux]);
    let path = format!("{}/{PASSES_FILE}", case.key(0));
    case.scratch.write(&path, serde_json::to_string(&nothing_due("made up")).unwrap());
    case.watch.fraction(JOB, 0.5, 0);
    assert_eq!(library(&mut case), [Levels, Remux]);
    let other = Work { kind: Subtitles, title: Some("t09".to_string()), size: None };
    case.watch.ended(JOB, &other);
    assert_eq!(library(&mut case), [Remux]);
    fs::remove_file(case.scratch.0.join(&path)).unwrap();
    case.watch.began(JOB, other, 0);
    assert_eq!(library(&mut case), [Levels, Remux]);
    case.scratch.write(&path, serde_json::to_string(&nothing_due("made up")).unwrap());
    case.watch.stopped(JOB);
    assert_eq!(library(&mut case), [Remux]);
}

/// A job whose two English subtitle tracks are read only when English is the film's own language, which the record of
/// the film in the job's folder says.
fn subtitles_of_the_own_language(tag: &str) -> Case {
    let own = Some(SubtitleLanguages::List(vec![Language::Own]));
    let keep = Keep { subtitle_languages: own, further_subtitles: Some(KeepOrLeave::LeaveOut), ..keep_all() };
    let mut case = case(tag, "movie-direct-two-subs", settings(Some(keep), false));
    case.record.state = State::Inspecting;
    let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900_001 };
    case.record.plan.as_mut().unwrap().identity.tmdb = Some(film);
    case.scratch.write(&format!("{}/rip.txt", case.key(0)), "");
    case
}

impl Case {
    fn write_record(&self, language: &str) {
        let text = format!(
            r#"{{"id":900001,"title":"Synthetic Movie","original_title":"Synthetic Movie","release_date":"2001-02-03",
                "original_language":"{language}","kind":"movie","runtime":119,"fetched_at":"2026-10-01"}}"#
        );
        self.scratch.write("tmdb-record.json", text);
    }

    /// The kinds that are to come from the disc's end on, after a piece of news of something else.
    fn after_news(&mut self) -> Vec<PaceKind> {
        self.watch.ended(JOB, &Work { kind: Subtitles, title: Some("t09".to_string()), size: None });
        kinds(&self.to_come().unwrap().1)
    }
}

/// What the listing says of a title is worked out once for each plan, when it is first needed: the folder is not read
/// again for it while news come. The step's own passes.json counts from the next news on.
#[test]
fn what_the_listing_says_is_worked_out_once_for_each_plan() {
    let mut case = subtitles_of_the_own_language("pace-once");
    let path = format!("{}/{PASSES_FILE}", case.key(0));
    let fixed = serde_json::to_string(&nothing_due("made up")).unwrap();
    case.write_record("en");
    assert_eq!(case.after_news(), [Subtitles, Reading, Remux]);
    case.write_record("fr");
    assert_eq!(case.after_news(), [Subtitles, Reading, Remux]);
    case.scratch.write(&path, &fixed);
    assert_eq!(case.after_news(), [Remux]);
    fs::remove_file(case.scratch.0.join(&path)).unwrap();
    assert_eq!(case.after_news(), [Subtitles, Reading, Remux]);
    case.record.plan.as_mut().unwrap().evidence.sentences.push("made up".to_string());
    assert_eq!(case.after_news(), [Remux], "with another plan the record is read again");

    // While passes.json is there nothing is worked out, so the record counts as it is when the file is gone.
    let mut case = subtitles_of_the_own_language("pace-late");
    case.write_record("fr");
    case.scratch.write(&path, &fixed);
    assert_eq!(case.after_news(), [Remux]);
    case.write_record("en");
    fs::remove_file(case.scratch.0.join(&path)).unwrap();
    assert_eq!(case.after_news(), [Subtitles, Reading, Remux]);
}

/// passes.json is read by its own path and the job's folder is not listed for it: a folder that cannot be listed, as
/// one that a step deletes at that moment, does not hide it.
#[cfg(unix)]
#[test]
fn passes_json_is_read_without_a_look_at_the_rest_of_the_folder() {
    use std::os::unix::fs::PermissionsExt;
    let mut case = subtitles_of_the_own_language("pace-path");
    let fixed = serde_json::to_string(&nothing_due("made up")).unwrap();
    case.scratch.write(&format!("{}/{PASSES_FILE}", case.key(0)), fixed);
    let closed = case.scratch.0.join("closed");
    fs::create_dir(&closed).unwrap();
    let mode = |mode: u32| fs::set_permissions(&closed, fs::Permissions::from_mode(mode)).unwrap();
    mode(0o000);
    let found = case.after_news();
    // Open again before the assertion, so that the test's folder can be deleted.
    mode(0o755);
    assert_eq!(found, [Remux]);
}

#[test]
fn a_job_that_is_over_is_forgotten() {
    let mut case = case("pace-forget", "movie-direct", settings(None, false));
    let rip = case.piece(Rip, 0);
    case.watch.began(JOB, rip.clone(), 0);
    case.watch.ended(JOB, &rip);
    assert_eq!(case.to_come().unwrap().0, []);
    case.watch.forget(JOB);
    assert_eq!(case.to_come().unwrap().0, [rip]);

    // A state that needs no file reads none.
    let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) };
    let (dir, record, settings) = (PathBuf::from("/made up"), &case.record, &case.settings);
    assert_eq!(case.watch.line(&dir, record, settings, &failed, 0), None);
    let waits = State::AwaitingSpace { return_to: Box::new(State::Ripping) };
    let line = case.watch.line(&dir, record, settings, &waits, 0).unwrap();
    assert_eq!((line.stage, line.running, line.to_come), (Stage::Waits(Wait::Space), None, None));
}

/// The disc's bytes and its format come from the job's files, and the drive from its record.
#[test]
fn a_line_says_where_the_disc_is_read() {
    let mut case = case("pace-origin", "movie-direct", settings(None, false));
    let origin = Origin { drive: "tok0".to_string(), disc: DiscFormat::BluRay };
    assert_eq!(case.line(0).origin, Some(origin.clone()));
    assert_eq!(case.watch.origin(&case.scratch.0, &case.record), Some(origin.clone()));
    case.watch.forget(JOB);
    assert_eq!(case.watch.origin(&case.scratch.0, &case.record), Some(origin));
    let copying = case.line_in(&State::Copying, 0).to_come.unwrap();
    assert_eq!(copying.disc, Some(vec![Work { kind: PaceKind::Copy, title: None, size: Some(5000) }]));
    case.watch.forget(JOB);
    assert_eq!(case.watch.origin(Path::new("/made up"), &case.record), None);
}

/// KP5-E4: a title that no try can read any more is ripped no more. Its job fails once the disc is out, so it takes no
/// place in the file phase, and its library time is not known.
#[test]
fn a_job_of_which_a_title_was_given_up_has_no_library_time() {
    let mut case = three_titles("pace-given-up");
    let rips = |case: &mut Case| case.to_come().unwrap().0.into_iter().map(|piece| piece.title).collect::<Vec<_>>();
    let keys: Vec<Option<String>> = (0..3).map(|at| Some(case.key(at))).collect();
    // The first could not be read and is tried again after the others.
    case.record.titles[0].read_failures = 1;
    case.record.titles[1].verified = true;
    case.record.titles_read = 1;
    assert_eq!(rips(&mut case), [keys[0].clone(), keys[2].clone()]);
    assert!(!is_lost(&case.record, &State::Ripping));
    assert!(case.line(0).to_come.unwrap().library.is_some());

    case.record.titles[0].read_failures = 2;
    assert_eq!(rips(&mut case), [keys[2].clone()]);
    assert_eq!(case.line(0).to_come.unwrap().library, None);
    for (state, expected) in [
        (State::Planned { mode: Mode::Direct }, true),
        (State::Ripping, true),
        (State::RipVerified { after_copy: false }, true),
        // A copy of the whole disc is made instead, or the disc is out already.
        (State::Planned { mode: Mode::Copy }, false),
        (State::Copying, false),
        (State::Inspecting, false),
        (State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) }, false),
    ] {
        assert_eq!(is_lost(&case.record, &state), expected, "{state:?}");
    }

    // `estimate` takes that job as one whose user is asked, and this says the rest.
    let at = |unix| Some(When::At(unix));
    let times = |disc, library| Expected::Times { disc, library };
    let mut expected = BTreeMap::from([(JOB.to_string(), times(at(60), None))]);
    say_lost(&mut expected, JOB);
    assert_eq!(expected[JOB], times(at(60), Some(When::NotYet)));
    let mut waits = BTreeMap::from([(JOB.to_string(), Expected::Waits(Wait::OwnDisc))]);
    say_lost(&mut waits, JOB);
    say_lost(&mut waits, "b-1");
    assert_eq!(waits, BTreeMap::from([(JOB.to_string(), Expected::Waits(Wait::OwnDisc))]));
}

/// KP5-E3: a job in its disc phase waits for its own disc while that is out of the drive. One that stands in line for
/// the drive waits for the disc that is in it, until it goes on (KP5-E12: also when its own disc is back).
#[test]
fn a_job_without_its_disc_waits_for_it() {
    let (disc_in, placed, back) = (true, true, true);
    let waits = |wait| Some(Stage::Waits(wait));
    let share = State::AwaitingShare { return_to: Box::new(State::Inspecting) };
    let back_to_the_disc = State::AwaitingSpace { return_to: Box::new(State::Ripping) };
    let failed = State::Failed { class: FailureClass::Unknown, from: Box::new(State::Ripping) };
    for (state, is_in, in_line, expected) in [
        (State::Ripping, disc_in, false, Some(Stage::Disc)),
        (State::Ripping, false, false, waits(Wait::OwnDisc)),
        (State::Scanned, disc_in, false, Some(Stage::Planning)),
        (State::Scanned, false, false, waits(Wait::OwnDisc)),
        (State::Copying, false, false, waits(Wait::OwnDisc)),
        (State::RipVerified { after_copy: false }, false, false, waits(Wait::OwnDisc)),
        // Its disc was put in again, and is read when the drive is free.
        (State::Ripping, false, back, waits(Wait::Disc)),
        (State::Scanned, false, back, waits(Wait::Disc)),
        // The file phase needs no disc.
        (State::Ejected { after_copy: false }, false, false, Some(Stage::File)),
        (State::Inspecting, false, false, Some(Stage::File)),
        (share, false, false, waits(Wait::Share)),
        (back_to_the_disc.clone(), false, false, waits(Wait::Space)),
        // It was answered, and goes on when the drive is free.
        (back_to_the_disc, disc_in, placed, waits(Wait::Disc)),
        (failed.clone(), disc_in, placed, waits(Wait::Disc)),
        (failed, disc_in, false, None),
        // Its place in the line is still kept while its first new state is told.
        (State::Ripping, disc_in, placed, Some(Stage::Disc)),
        (State::Filed, false, false, None),
    ] {
        assert_eq!(stage_of(&state, is_in, in_line), expected, "{state:?} {is_in} {in_line}");
    }
}

/// A job whose disc is just out is told of before it gets its place in the line.
#[test]
fn a_disc_that_is_just_out_is_last_in_line() {
    let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<String>>();
    let with = |queue: &[&str]| Places { count: 1, holders: ids(&["a-1"]), queue: ids(queue) };
    let just_out = |out: &[&str]| with_just_out(with(&["b-1"]), ids(out).into_iter());
    assert_eq!(just_out(&["c-1"]), with(&["b-1", "c-1"]));
    assert_eq!(just_out(&["a-1", "b-1"]), with(&["b-1"]));
}

/// Only a time that was measured makes a sample, and only a rip and a disc copy keep where the disc was read.
#[test]
fn a_measured_piece_is_a_sample() {
    let origin = || Some(Origin { drive: "tok0".to_string(), disc: DiscFormat::Uhd });
    let work = |kind, size| Work { kind, title: Some("t00".to_string()), size };
    let rip = sample_of(&work(Rip, Some(9)), 5, origin);
    let from_the_disc = Sample {
        kind: Rip,
        drive: Some("tok0".to_string()),
        disc: Some(DiscFormat::Uhd),
        size: Some(9),
        ms: 5,
    };
    assert_eq!(rip, from_the_disc);
    assert_eq!(sample_of(&work(RipExtra, Some(9)), 5, origin), Sample { kind: RipExtra, ..from_the_disc });
    let remux = sample_of(&work(Remux, Some(9)), 5, || panic!("a remux reads no disc"));
    assert_eq!(remux, Sample { kind: Remux, drive: None, disc: None, size: Some(9), ms: 5 });
    // Of a disc whose listing does not read nothing is kept.
    let mut pace = Pace::default();
    assert!(!pace.add(sample_of(&work(Rip, Some(9)), 5, || None)));
    assert!(pace.add(rip));
    assert_eq!((pace.samples.len(), PACE_KEPT), (1, 10));
}

/// Agent mode is off in all of the cases here, so no map is to come of a job from before the choices either.
#[test]
fn a_map_is_to_come_only_with_a_title_that_needs_it() {
    let mut case = case("pace-menu", "movie-direct-two-audio", settings(None, false));
    case.record.state = State::Inspecting;
    let library = |case: &mut Case| kinds(&case.to_come().unwrap().1);
    assert_eq!(library(&mut case), [Checksums, Remux]);

    let command = vec!["/made up/agent".to_string(), "{brief}".to_string()];
    case.settings.menu_agent_command = AgentCommandSetting::One(command);
    let needs_it = |case: &Case| {
        let scan = parse(&fs::read_to_string(case.scratch.0.join("scan.txt")).unwrap());
        let plan = case.record.plan.as_ref().unwrap();
        let typed = disc(&scan).unwrap();
        let (planned, mut listed) = (&plan.titles[0], Listed::new());
        passes_to_come(&case.scratch.0, &scan, &typed, plan, planned, &case.settings, &mut listed).unwrap().menu
    };
    assert!(needs_it(&case), "each job from before the choices makes its map");
    case.settings.keep = Some(keep_all());
    assert!(!needs_it(&case), "nothing in the menu can change what is kept");
    case.settings.keep = Some(Keep { commentaries: Some(KeepOrLeave::LeaveOut), ..keep_all() });
    assert!(needs_it(&case), "the menu can name a commentary");
    case.record.plan.as_mut().unwrap().titles[0].role = PlannedRole::NotWanted;
    assert!(!needs_it(&case), "nobody decides the title");
    // It is needed, and the engine has no program for it.
    case.watch.forget(JOB);
    case.record.plan.as_mut().unwrap().titles[0].role = PlannedRole::Feature { edition: None, theatrical: true };
    assert_eq!(library(&mut case), [Levels, Remux]);
}
