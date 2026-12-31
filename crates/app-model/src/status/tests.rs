use std::collections::BTreeMap;

use lazymkv_core::check_text::CheckCode;
use lazymkv_core::ipc::DriveState::{Disc, Empty, Reading};
use lazymkv_core::ipc::{DiscPlace, DiscWaiting, JobSummary, Plain, CANCELLED, MAKEMKV_RUNS, MAKEMKV_STAYS};
use lazymkv_core::job::{FailureClass, Held, NotifyEvent};
use lazymkv_core::keep::{Keep, KeepOrLeave, Key, Scope};
use lazymkv_core::plan::Mode;
use lazymkv_core::review::ReviewReason;
use lazymkv_core::settings::SettingsProblem;
use lazymkv_platform::TaskState;

use super::*;
use crate::asks::{Asks, Do};
use crate::focus::{item, places, Place};
use crate::pipe::Ids;
use crate::samples::{
    all_well, answered_before_the_extras, at, check, drive, failed, filed, first_try, in_the_other_drive, job,
    lighthouse, samples, second_try, with_disc, SampleClock, Story, E, HARBOUR, KETTLES, LABEL, LIGHTHOUSE, NOW,
    STATION, Times,
};

const F: &str = "F:";

/// An engine that has no job yet.
fn quiet() -> Story {
    Story::begins(all_well(), Vec::new())
}

fn boxed(state: State) -> Box<State> {
    Box::new(state)
}

/// The lighthouse's disc comes in at 8:06 PM, its job takes `state` at 8:08 PM, and at 8:10 PM the disc goes unless
/// `disc_in`.
fn in_state(state: State, disc_in: bool, change: impl FnOnce(&mut JobSummary)) -> Story {
    let mut job = lighthouse(at(20, 8), state);
    change(&mut job);
    let story = quiet().disc(at(20, 6), Some(LABEL), job.clone()).job(job);
    if disc_in { story } else { story.drive(at(20, 10), E, Empty, None) }
}

/// The disc is copied since 8:08 PM, to `share` by now.
fn copied_to(share: f64, times: Times) -> Story {
    let job = lighthouse(at(20, 8), State::Ripping);
    quiet().disc(at(20, 6), Some(LABEL), job.clone()).job_expected(job, times).copied(NOW, "lighthouse", share)
}

/// Another disc than the lighthouse's, of the drive F:.
fn kettles(updated: u64, state: State) -> JobSummary {
    JobSummary { drive: F.into(), ..job("kettles", Some(KETTLES), updated, state) }
}

/// The same while its disc is in the drive and waits for the one in work.
fn kettles_in_line(updated: u64, state: State) -> JobSummary {
    JobSummary { disc: Some(DiscPlace::InLine), ..kettles(updated, state) }
}

const EXPECTED: Times = Times { disc_out: Some(at(20, 40)), in_library: Some(at(21, 5)) };

/// The page of an app that is not connected.
fn page_of(link: &Link, picture: &Picture) -> Status {
    status(link, picture, &BTreeSet::new(), &SampleClock, NOW)
}

/// What the sign and the large digits say.
fn sign(status: &Status) -> [&str; 4] {
    [&status.sign.small, &status.sign.title, &status.sign.line, &status.digits.large]
}

fn row<'a>(status: &'a Status, name: &str) -> Option<&'a str> {
    status.digits.rows.iter().find(|(row, _)| *row == name).map(|(_, said)| said.as_str())
}

fn card<'a>(status: &'a Status, heading: &str) -> &'a Card {
    let found = status.cards.iter().find(|card| card.heading == heading);
    found.unwrap_or_else(|| panic!("no card {heading}: {:?}", headings(status)))
}

fn headings(status: &Status) -> Vec<&str> {
    status.cards.iter().map(|card| card.heading.as_str()).collect()
}

/// The entries of "Waiting for you".
fn entries(status: &Status) -> &[Entry] {
    match &card(status, "Waiting for you").body {
        Body::Entries { entries, .. } => entries,
        Body::Text { .. } => &[],
        other => panic!("not what waits: {other:?}"),
    }
}

fn labels(entry: &Entry) -> Vec<&str> {
    entry.buttons.iter().map(|button| button.label).collect()
}

fn paragraphs(card: &Card) -> Vec<&str> {
    match &card.body {
        Body::Text { paragraphs, .. } => paragraphs.iter().map(String::as_str).collect(),
        other => panic!("no text: {other:?}"),
    }
}

fn button(card: &Card) -> Option<&PageButton> {
    match &card.body {
        Body::Text { button, .. } | Body::Steps { button, .. } | Body::Checks { button, .. } => button.as_ref(),
        Body::Entries { .. } | Body::Tickets(_) => None,
    }
}

/// The steps of the first card.
fn steps(status: &Status) -> (&[StepRow; 4], &[String]) {
    match &status.cards[0].body {
        Body::Steps { rows, also, .. } => (rows, also),
        other => panic!("no steps: {other:?}"),
    }
}

fn tickets(status: &Status) -> Vec<(&str, &str, bool)> {
    match &card(status, "Done today").body {
        Body::Tickets(tickets) => {
            tickets.iter().map(|ticket| (ticket.title.as_str(), ticket.line.as_str(), ticket.show)).collect()
        }
        _ => Vec::new(),
    }
}

/// Every text that somebody can see or hear.
fn texts(status: &Status) -> Vec<String> {
    let mut texts = vec![
        status.sign.small.clone(),
        status.sign.title.clone(),
        status.sign.line.clone(),
        status.digits.large.clone(),
        status.running.words().to_string(),
        status.said.clone(),
    ];
    texts.extend(status.note.clone());
    texts.extend(status.banner.iter().map(|banner| banner.text.clone()));
    texts.extend(status.banner.iter().filter_map(|banner| banner.next.as_ref()).map(|next| next.label()));
    texts.extend(status.digits.rows.iter().flat_map(|(name, said)| [name.to_string(), said.clone()]));
    for card in &status.cards {
        texts.push(card.heading.clone());
        texts.extend(button(card).map(|button| button.label.to_string()));
        match &card.body {
            Body::Text { paragraphs, .. } => texts.extend(paragraphs.clone()),
            Body::Steps { rows, also, .. } => {
                texts.extend(rows.iter().flat_map(|row| [row.label.to_string(), row.right.clone()]));
                texts.extend(also.clone());
            }
            Body::Checks { rows, .. } => {
                texts.extend(rows.iter().flat_map(|(verdict, name)| [verdict.word().to_string(), name.to_string()]));
            }
            Body::Entries { entries, below } => {
                for entry in entries {
                    texts.extend([entry.title.clone(), entry.said.clone()]);
                    texts.extend(entry.details.clone());
                    texts.extend(entry.buttons.iter().map(|button| button.label.to_string()));
                }
                texts.extend(below.clone());
            }
            Body::Tickets(tickets) => {
                texts.extend(tickets.iter().flat_map(|ticket| [ticket.title.clone(), ticket.line.clone()]));
            }
        }
    }
    texts
}

/// All rows of "Which state has which row", each `State` with its disc in the drive and out of it.
#[test]
fn every_state_has_its_sign() {
    let reading = ["Now showing", LABEL, "Reading the disc", "12 min"];
    let copying = |digits| ["Now showing", LIGHTHOUSE, "Copying from the disc", digits];
    let disc_again = ["Intermission", LIGHTHOUSE, "Put the disc in again", "Waits"];
    let out = ["All copied", "The disc is out", "You can put the next one in", "Out"];
    // Of a job that waits for something else nobody asks whether its disc is in the drive.
    let waiting = |line| [["Intermission", LIGHTHOUSE, line, "Waits"]; 2];
    let failed_sign = ["No show", LIGHTHOUSE, "Could not be copied", "Stopped"];
    let nothing = ["Intermission", LABEL, "Nothing happens with this disc right now", "Waits"];
    let no_disc = ["Next show", "Put a disc in", "lazymkv does the rest", "Ready"];
    let back = || boxed(State::Ripping);
    // The sign with the disc in the drive, and without it.
    let table = [
        (State::Detected, [reading, disc_again]),
        (State::Fingerprinted, [reading, disc_again]),
        (State::Scanned, [reading, disc_again]),
        (State::Planned { mode: Mode::Direct }, [copying("0%"), disc_again]),
        (State::Ripping, [copying("0%"), disc_again]),
        (State::Copying, [copying("0%"), disc_again]),
        (State::RipVerified { after_copy: false }, [copying("100%"), disc_again]),
        (State::Ejected { after_copy: false }, [out; 2]),
        (State::Extracting, [out; 2]),
        (State::Inspecting, [out; 2]),
        (State::Decided { approved: None }, [out; 2]),
        (State::Remuxing, [out; 2]),
        (State::Verified, [out; 2]),
        (State::AwaitingSpace { return_to: back() }, waiting("Waiting for free space")),
        (State::AwaitingShare { return_to: back() }, waiting("Waiting for the network folder")),
        (State::AwaitingMakeMkv { return_to: back() }, waiting("Waiting for MakeMKV")),
        (State::AwaitingNetwork { return_to: back() }, waiting("Waiting for the internet")),
        (State::AwaitingLookup { return_to: back() }, waiting("Waiting for its name")),
        (State::AwaitingTool { return_to: back() }, waiting("Waiting for a missing program")),
        (State::NeedsReview { held: Held::DispositionGate }, [nothing, no_disc]),
        (State::Filed, [nothing, no_disc]),
        (State::Discarded, [nothing, no_disc]),
        (failed(FailureClass::Unknown, State::Ripping), [failed_sign; 2]),
    ];
    assert_eq!(table.len(), 23);
    for (state, signs) in table {
        for (disc_in, expected) in [true, false].into_iter().zip(signs) {
            let page = in_state(state.clone(), disc_in, |_| {}).page();
            assert_eq!(sign(&page), expected, "{state:?}, disc in: {disc_in}");
            assert!(page.sign.lit && page.digits.lit);
        }
    }

    // T35-R33: this program is there, and it does not end.
    for why in [format!("{MAKEMKV_RUNS}: makemkvcon64.exe"), format!("made up; {MAKEMKV_STAYS}")] {
        let runs = |job: &mut JobSummary| job.message = Some(why.clone());
        let page = in_state(State::AwaitingTool { return_to: back() }, false, runs).page();
        assert_eq!(sign(&page), waiting("Waiting for MakeMKV")[1], "{why}");
    }

    let stopped = |job: &mut JobSummary| job.message = Some(CANCELLED.into());
    let stopped = in_state(failed(FailureClass::Unknown, State::Ripping), true, stopped);
    assert_eq!(sign(&stopped.page()), ["Stopped", LIGHTHOUSE, "You stopped this copy", "Stopped"]);
}

/// The other rows: what no job's state tells of.
#[test]
fn every_state_without_a_job_has_its_sign() {
    let refused = || NotifyEvent::Failed { class: FailureClass::Unknown };
    let read = || quiet().drive(at(20, 6), E, Reading, None);
    assert_eq!(sign(&read().page()), ["Now showing", "Your disc", "Reading the disc", "12 min"]);

    let known = filed("harbour", HARBOUR, None, at(16, 12));
    let before = read().notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&known), "Said.");
    let seen = ["Seen before", HARBOUR, "You already have this one. The disc comes out.", "Done"];
    assert_eq!(sign(&before.page()), seen);
    assert_eq!(sign(&before.drive(at(20, 7), E, Disc, Some("TIN_HARBOUR")).page()), seen);

    let line = "lazymkv does not copy this disc";
    let not_taken = |label| read().notice(at(20, 7), E, refused(), None, "Said.").drive(at(20, 7), E, Disc, label);
    assert_eq!(sign(&not_taken(Some("PHOTOS")).page()), ["No show", "PHOTOS", line, "Stopped"]);
    assert_eq!(sign(&not_taken(None).page()), ["No show", "This disc", line, "Stopped"]);

    // The drive did not open: after a copy, and after a failure.
    let stuck = |state: State| {
        let job = lighthouse(at(20, 8), state.clone());
        in_state(state, true, |_| {}).notice(at(20, 9), E, NotifyEvent::EjectFailed, Some(&job), "Said.").page()
    };
    let shut = ["All copied", "Take the disc out", "The drive did not let it go", "Out"];
    assert_eq!(sign(&stuck(State::Inspecting)), shut);
    let by_hand = ["No show", LIGHTHOUSE, "Take it out by hand", "Out"];
    assert_eq!(sign(&stuck(failed(FailureClass::Unknown, State::Ripping))), by_hand);

    let waits = |open: Vec<Key>| {
        read().then(at(20, 7), |overview| {
            overview.keep_open = open;
            overview.drives[0].state = Disc;
            let label = Some("KETTLES".into());
            overview.discs_waiting = vec![DiscWaiting { drive: E.into(), label, reason: "It waits.".into() }];
        })
    };
    assert_eq!(sign(&waits(vec![Key::Cuts]).page()), ["Intermission", "KETTLES", "Waiting for your answers", "Waits"]);
    assert_eq!(sign(&waits(Vec::new()).page()), ["Intermission", "KETTLES", "Waiting for a setting", "Waits"]);

    let open = ["Before the first show", "Finish the set-up first", "No disc starts before that", "Set-up"];
    for setup_done in [None, Some(false)] {
        assert_eq!(sign(&quiet().then(at(20, 0), |overview| overview.settings.setup_done = setup_done).page()), open);
    }
}

#[test]
fn every_link_has_its_sign() {
    let not_running = |stopped| Link::NotRunning { stopped, task: TaskState::Ready, reason: None };
    let other = |asked: bool, hopeless| Link::OtherVersion { idle: !asked, asked, hopeless };
    let not_copied = "A disc you put in now is not copied";
    let table = [
        (not_running(Some(NOW)), ["Closed", "lazymkv is not running", not_copied, "Off"], Running::No),
        (Link::DidNotStart { reason: None }, ["Closed", "lazymkv did not start", not_copied, "Off"], Running::No),
        (
            Link::Starting,
            ["One moment", "lazymkv is starting", "This takes up to half a minute", "Soon"],
            Running::Starting,
        ),
        (
            Link::Looking,
            ["One moment", "lazymkv", "Checking what your discs are doing", "Soon"],
            Running::NotConnected,
        ),
        (
            Link::Unreachable,
            ["Closed", "lazymkv can't be reached", "Another Windows user may be running it", "Off"],
            Running::NotConnected,
        ),
        (
            Link::Updating,
            ["One moment", "lazymkv is being updated", "This takes about a minute", "Soon"],
            Running::NotConnected,
        ),
        (
            other(false, false),
            ["One moment", "lazymkv was updated", "Start it again to finish", "Soon"],
            Running::NotConnected,
        ),
        // SP-E77: as the card below it says.
        (
            other(true, false),
            ["One moment", "lazymkv was updated", "lazymkv does the rest", "Soon"],
            Running::NotConnected,
        ),
        (
            other(false, true),
            ["One moment", "lazymkv was updated", "Restart the PC to finish the update.", "Soon"],
            Running::NotConnected,
        ),
    ];
    for (link, expected, running) in table {
        let page = page_of(&link, &Picture::new());
        assert_eq!((sign(&page), page.running), (expected, running), "{link:?}");
        assert!(!page.sign.lit && !page.digits.lit, "{link:?}");
        let stopped = matches!(link, Link::NotRunning { .. }).then_some("8:18 PM");
        assert_eq!(row(&page, "Stopped"), stopped, "{link:?}");
    }
    assert_eq!(page_of(&not_running(None), &Picture::new()).digits.rows, []);
    // The connection is there a moment before the first snapshot is.
    assert_eq!(sign(&page_of(&Link::Live, &Picture::new()))[1], "lazymkv");
    assert_eq!(quiet().page().running, Running::Yes);
}

#[test]
fn the_rows_beside_the_sign() {
    let rows = |status: &Status| status.digits.rows.clone();
    let said = |rows: &[(&'static str, &str)]| -> Vec<(&'static str, String)> {
        rows.iter().map(|(name, said)| (*name, said.to_string())).collect()
    };
    assert_eq!(rows(&quiet().page()), said(&[("Drive", "Empty"), ("Free space", "3.1 TB")]));
    let nothing = quiet().drive(at(20, 6), E, Disc, None).page();
    assert_eq!(rows(&nothing), said(&[("Drive", "Disc"), ("Free space", "3.1 TB")]));
    assert_eq!(rows(&quiet().drive(at(20, 6), E, Reading, None).page()), said(&[("Started", "8:06 PM")]));
    let out = copied_to(1.0, EXPECTED).job_expected(lighthouse(at(20, 9), State::Inspecting), EXPECTED).page();
    assert_eq!(rows(&out), said(&[("In your library", "9:05 PM")]));
    let waits = State::AwaitingSpace { return_to: boxed(State::Ripping) };
    assert_eq!(rows(&in_state(waits.clone(), true, |_| {}).page()), said(&[("Since", "8:08 PM")]));
    // Since its disc went, not since the copy began.
    assert_eq!(rows(&in_state(State::Ripping, false, |_| {}).page()), said(&[("Since", "8:10 PM")]));
    let yesterday = Story::begins(all_well(), vec![lighthouse(at(20, 8) - 86_400, waits)]);
    assert_eq!(rows(&yesterday.page()), said(&[("Since", "12/28/2026")]));
    // Nothing is known of a drive or of a check.
    let bare = quiet().then(at(20, 0), |overview| (overview.drives, overview.selftest.checks) = (vec![], vec![]));
    assert_eq!(rows(&bare.page()), []);
}

#[test]
fn a_doubtful_title_is_not_shown() {
    let doubt = |label: Option<&str>, title: Option<&str>, reasons: Vec<ReviewReason>| {
        let ripping = lighthouse(at(20, 8), State::Ripping);
        let job = JobSummary { title: title.map(str::to_string), review_reasons: reasons, ..ripping };
        let page = quiet().disc(at(20, 6), label, job.clone()).job(job).page();
        page.sign.title
    };
    for reason in [ReviewReason::IdentityAmbiguous, ReviewReason::IdentityUnknown] {
        assert_eq!(doubt(Some(LABEL), Some(LIGHTHOUSE), vec![reason]), LABEL);
        assert_eq!(doubt(None, Some(LIGHTHOUSE), vec![reason]), "Your disc");
    }
    assert_eq!(doubt(Some(LABEL), Some(LIGHTHOUSE), vec![ReviewReason::TitleAmbiguous]), LIGHTHOUSE);
    assert_eq!(doubt(Some(LABEL), None, vec![]), LABEL);
    assert_eq!(doubt(Some(" "), Some(""), vec![]), "Your disc");

    // The disc in the drive is another one than that of the job, so its name says nothing of the job.
    let held = State::NeedsReview { held: Held::DispositionGate };
    let doubtful = JobSummary { review_reasons: vec![ReviewReason::IdentityUnknown], ..lighthouse(at(20, 8), held) };
    let story = Story::begins(all_well(), vec![doubtful]).drive(at(20, 10), E, Disc, Some("KETTLES"));
    assert_eq!(entries(&story.page())[0].title, "Your disc");
}

/// SP-R11. Each state is there together with the next one, in another drive or as another job.
#[test]
fn what_wins_on_the_sign() {
    let one = |title: &str| Some(title.to_string());
    let on_f = |job: JobSummary| JobSummary { drive: F.into(), ..job };
    let other = |id: &str, state: State| on_f(job(id, Some(KETTLES), at(20, 9), state));
    let empty_f = |story: Story| story.drive(at(20, 5), F, Empty, None);
    let title = |story: &Story| one(&story.page().sign.title);

    // Not connected, and the set-up is open.
    let open = quiet().then(at(20, 0), |overview| overview.settings.setup_done = None);
    let not_running = Link::NotRunning { stopped: None, task: TaskState::Ready, reason: None };
    assert_eq!(page_of(&not_running, &open.picture).sign.title, "lazymkv is not running");
    // The set-up is open, and a disc is copied.
    let copying = copied_to(0.5, EXPECTED).then(at(20, 9), |overview| overview.settings.setup_done = Some(false));
    assert_eq!(title(&copying), one("Finish the set-up first"));
    // A disc is copied, and another could not be.
    let could_not = with_disc(other("kettles", failed(FailureClass::Unknown, State::Ripping)));
    let story = empty_f(copied_to(0.5, EXPECTED)).drive(at(20, 9), F, Disc, Some("K")).job(could_not.clone());
    assert_eq!(entries(&story.page())[0].title, KETTLES);
    assert_eq!(title(&story), one(LIGHTHOUSE));
    // One could not be copied, and the work on another goes on.
    let story = empty_f(in_state(State::Inspecting, false, |_| {})).drive(at(20, 9), F, Disc, Some("K")).job(could_not);
    assert_eq!(title(&story), one(KETTLES));
    // The work on one goes on, and another waits.
    let space = State::AwaitingSpace { return_to: boxed(State::Remuxing) };
    let story = in_state(State::Inspecting, false, |_| {}).job(other("kettles", space.clone()));
    assert_eq!(title(&story), one("The disc is out"));
    // One waits, and with the disc in the drive nothing happens.
    let story = quiet().job(other("kettles", space)).drive(at(20, 10), E, Disc, Some(LABEL));
    assert_eq!(title(&story), one(KETTLES));
    // Nothing happens with one disc, and the other drive is empty.
    let story = empty_f(quiet()).drive(at(20, 10), E, Disc, Some(LABEL));
    assert_eq!(title(&story), one(LABEL));
}

#[test]
fn of_two_in_the_same_state_the_newer_one_is_on_the_sign() {
    let second = JobSummary { drive: F.into(), ..job("kettles", Some(KETTLES), at(20, 12), State::Ripping) };
    let story = copied_to(0.5, EXPECTED).drive(at(20, 11), F, Disc, None).job(with_disc(second));
    let page = story.page();
    assert_eq!(page.sign.title, KETTLES);
    assert_eq!(steps(&page).1, ["Also in work: The Paper Lighthouse"]);
}

/// The app starts while a drive reads a disc, and counts from there (SP-E2). The job that failed there before had
/// another disc.
#[test]
fn a_drive_that_reads_is_in_work() {
    let job = lighthouse(at(18, 0), failed(FailureClass::Unknown, State::Ripping));
    let mut overview = all_well();
    overview.drives[0].state = Reading;
    let page = Story::begins(overview, vec![job]).page();
    assert_eq!(sign(&page), ["Now showing", "Your disc", "Reading the disc", "78 min"]);
    assert_eq!((row(&page, "Started"), headings(&page)[0]), (Some("7:00 PM"), "This disc"));
}

/// SP-R11: ten minutes, from the app's own look at the drive.
#[test]
fn a_failed_disc_gives_the_sign_back() {
    let shown = |story: &Story, now: u64| story.page_at(now).sign.title;
    let failure = || failed(FailureClass::Unknown, State::Ripping);
    let gone = at(20, 10);
    let in_drive = in_state(failure(), true, |_| {});
    assert_eq!(shown(&in_drive, gone + 86_400), LIGHTHOUSE);
    let out = in_state(failure(), false, |_| {});
    assert_eq!(shown(&out, gone + 599), LIGHTHOUSE);
    assert_eq!(shown(&out, gone + 601), "Put a disc in");
    assert_eq!(entries(&out.page_at(gone + 601))[0].title, LIGHTHOUSE);

    // The same for a disc without a job of its own.
    let known = filed("harbour", HARBOUR, None, at(16, 12));
    let before = quiet().drive(at(20, 6), E, Reading, None);
    let before = before.notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&known), "Said.");
    let before = before.drive(at(20, 7), E, Disc, None);
    assert_eq!(shown(&before, gone + 86_400), HARBOUR);
    let out = before.drive(gone, E, Empty, None);
    assert_eq!(shown(&out, gone + 599), HARBOUR);
    assert_eq!(shown(&out, gone + 601), "Put a disc in");
    assert_eq!(entries(&out.page_at(gone + 601))[0].title, HARBOUR);
}

#[test]
fn copying_shows_the_share_and_the_times() {
    let page = copied_to(0.62, EXPECTED).page();
    assert_eq!(page.digits.large, "62%");
    assert_eq!(page.bulbs, Some(Bulbs { percent: 62 }));
    assert_eq!(page.bulbs.as_ref().map(|bulbs| bulbs.lit(40)), Some(25));
    assert_eq!(page.digits.rows, [("Disc out", "8:40 PM".to_string()), ("In your library", "9:05 PM".to_string())]);
    let note = "62% copied. The disc comes out in about 20 minutes.";
    assert_eq!(page.note.as_deref(), Some(note));
    let soon = Times { disc_out: Some(NOW + 60), in_library: None };
    let note = "98% copied. The disc comes out in a few minutes.";
    assert_eq!(copied_to(0.98, soon).page().note.as_deref(), Some(note));
}

#[test]
fn the_share_is_whole_and_never_ahead_of_the_copy() {
    let shown = |share: f64| copied_to(share, EXPECTED).page().digits.large;
    for (share, expected) in [(0.0, "0%"), (0.29, "29%"), (0.57, "57%"), (0.999, "99%"), (1.0, "100%"), (1.5, "100%")] {
        assert_eq!(shown(share), expected, "{share}");
    }
    let lit = |percent: u8| [40, 20, 10].map(|count| Bulbs { percent }.lit(count));
    assert_eq!((lit(0), lit(62), lit(100)), ([0, 0, 0], [25, 12, 6], [40, 20, 10]));
    // One is lit as soon as something is copied, and one is dark until all is (SP-E43).
    assert_eq!((lit(1), lit(99)), ([1, 1, 1], [39, 19, 9]));
    // The copy is over, and the drive has not opened yet (SP-E17).
    let copied = in_state(State::RipVerified { after_copy: false }, true, |_| {}).page();
    assert_eq!((copied.bulbs, copied.note), (Some(Bulbs { percent: 100 }), None));
    assert_eq!(quiet().page().bulbs, None);
}

#[test]
fn without_times_it_says_so() {
    let over = Times { disc_out: Some(NOW - 360), in_library: Some(NOW - 300) };
    for times in [Times::default(), over] {
        let page = copied_to(0.62, times).page();
        assert_eq!([row(&page, "Disc out"), row(&page, "In your library")], [Some("no estimate yet"); 2]);
        let note = "62% copied. There is no estimate yet for the disc.";
        assert_eq!(page.note.as_deref(), Some(note));
    }
    let started = in_state(State::Ripping, true, |_| {}).page();
    assert_eq!(started.note.as_deref(), Some("The copy has just started."));
}

/// SP-E58: the engine tells of a new time only when it moved by five minutes or more, so the app hears nothing of a
/// copy that ends a little late.
#[test]
fn a_time_that_is_a_little_late_is_still_shown() {
    let copying = copied_to(0.98, EXPECTED);
    let shown = |minute: u64| {
        let page = copying.page_at(at(20, minute));
        (row(&page, "Disc out").unwrap_or_default().to_string(), page.note.unwrap_or_default())
    };
    let soon = "98% copied. The disc comes out in a few minutes.";
    assert_eq!(shown(42), ("8:40 PM".into(), soon.into()));
    let none = "98% copied. There is no estimate yet for the disc.";
    assert_eq!(shown(46), ("no estimate yet".into(), none.into()));

    // The movie in the library, beside the sign and in the last step.
    let library = |minute: u64| {
        let page = copying.page_at(at(21, minute));
        [row(&page, "In your library").unwrap_or_default(), &steps(&page).0[3].right].map(str::to_string)
    };
    assert_eq!(library(7), ["9:05 PM", "About 9:05\u{A0}PM"]);
    assert_eq!(library(11), ["no estimate yet", "Later"]);
}

/// SP-E9: a clock that cannot say a time leaves no hole on the page.
#[test]
fn a_time_that_is_not_known_leaves_no_hole() {
    struct Silent;
    impl Clock for Silent {
        fn time(&self, _: u64) -> String {
            String::new()
        }
        fn date(&self, _: u64) -> String {
            String::new()
        }
        fn day(&self, _: u64) -> String {
            String::new()
        }
    }
    let page = |story: &Story, link: &Link| status(link, &story.picture, &BTreeSet::new(), &Silent, NOW);
    let done = filed("harbour", HARBOUR, None, at(16, 12));
    let copying = copied_to(0.62, EXPECTED).job(done);
    let shown = page(&copying, &Link::Live);
    assert_eq!([row(&shown, "Disc out"), row(&shown, "In your library")], [Some("no estimate yet"); 2]);
    assert_eq!(steps(&shown).0[3].right, "Later");
    assert_eq!(tickets(&shown), [(HARBOUR, "Movie", false)]);
    let reading = page(&quiet().drive(at(20, 6), E, Reading, None), &Link::Live);
    assert_eq!((reading.digits.large.as_str(), reading.digits.rows.len()), ("12 min", 0));
    assert_eq!(page(&quiet(), &Link::Live).cards[0].heading, "Last check");
    let away = Link::NotRunning { stopped: Some(NOW), task: TaskState::Ready, reason: Some(String::new()) };
    let shown = page(&copying, &away);
    assert_eq!(shown.digits.rows, []);
    assert_eq!(paragraphs(&shown.cards[0]), ["Your library is safe. Nothing in it was changed."]);
}

#[test]
fn trouble_leaves_the_times_out() {
    let trouble = JobSummary { struggling: true, ..lighthouse(at(20, 9), State::Ripping) };
    let page = copied_to(0.62, EXPECTED).job_expected(trouble, EXPECTED).page();
    assert_eq!(page.note.as_deref(), Some("The drive has trouble with this disc. lazymkv keeps trying."));
    assert_eq!((page.digits.large.as_str(), row(&page, "Disc out")), ("62%", None));
    assert_eq!(row(&page, "In your library"), None);
    assert_eq!(steps(&page).0[3].right, "Later");
    assert_eq!(page.said, "The Paper Lighthouse: The drive has trouble with this disc. lazymkv keeps trying.");
}

/// In a sentence a line must not end between the number and AM or PM (SP-E54). The digits have a rule of their own.
#[test]
fn a_time_in_a_sentence_stays_on_one_line() {
    for (name, status) in samples() {
        let digits: Vec<&String> = status.digits.rows.iter().map(|(_, said)| said).collect();
        assert!(digits.iter().all(|said| !said.contains('\u{A0}')), "{name}: {digits:?}");
        for text in texts(&status).iter().filter(|text| !digits.contains(text)) {
            assert!(!text.contains(" AM") && !text.contains(" PM"), "{name}: {text}");
        }
    }
}

#[test]
fn the_four_steps_of_a_copy() {
    let shown = |status: &Status| -> Vec<(&'static str, StepState, String)> {
        steps(status).0.iter().map(|step| (step.label, step.state, step.right.clone())).collect()
    };
    let steps = |rights: [&str; 4], states: [StepState; 4]| -> Vec<(&'static str, StepState, String)> {
        let labels = ["Read the disc", "Copy the movie", "Check the copy", "Put it in your library"];
        labels.into_iter().zip(states).zip(rights).map(|((label, state), right)| (label, state, right.into())).collect()
    };
    use StepState::{Done, Later, Next, Now};
    let copy = [Done, Now, Next, Later];
    let page = copied_to(0.62, EXPECTED).page();
    assert_eq!(headings(&page)[0], "This disc");
    assert_eq!(shown(&page), steps(["Done", "Now", "Next", "About 9:05\u{A0}PM"], copy));
    assert_eq!(shown(&copied_to(0.62, Times::default()).page()), steps(["Done", "Now", "Next", "Later"], copy));
    let reading = quiet().drive(at(20, 6), E, Reading, None).page();
    assert_eq!(shown(&reading), steps(["Now", "Next", "Later", "Later"], [Now, Next, Later, Later]));
    let filing = in_state(State::Remuxing, false, |_| {}).page();
    assert_eq!(shown(&filing), steps(["Done", "Done", "Done", "Now"], [Done, Done, Done, Now]));

    // A show has words of its own: one that names its episodes, and one of which no database knows them.
    let episodes = |job: &mut JobSummary| job.episodes = Some("Marmalade Station, season 1, episode 1".into());
    let unmapped = |job: &mut JobSummary| job.review_reasons = vec![ReviewReason::TvUnmapped];
    for page in [in_state(State::Ripping, true, episodes).page(), in_state(State::Ripping, true, unmapped).page()] {
        let labels: Vec<&str> = shown(&page).iter().map(|(label, ..)| *label).collect();
        assert_eq!(labels, ["Read the disc", "Copy the episodes", "Check the copy", "Put them in your library"]);
    }
}

/// The sign then says "The disc is out", or tells of another disc.
#[test]
fn the_card_names_a_disc_that_the_sign_does_not() {
    let out = in_state(State::Inspecting, false, |_| {}).page();
    assert_eq!((out.sign.title.as_str(), headings(&out)[0]), ("The disc is out", LIGHTHOUSE));
    // It came back to that work, so there is no disc to take out (SP-R12).
    let back = Story::begins(all_well(), vec![lighthouse(at(18, 0), State::Remuxing)]).page();
    assert_eq!((back.sign.title.as_str(), headings(&back)[0]), ("Put a disc in", LIGHTHOUSE));
}

/// SP-E28: a new disc in the drive proves that the old one was taken out.
#[test]
fn a_new_disc_ends_the_disc_is_out() {
    let out = in_state(State::Inspecting, false, |_| {});
    assert_eq!(out.page().sign.title, "The disc is out");
    let read = out.drive(at(20, 12), E, Reading, None);
    assert_eq!(sign(&read.page()), ["Now showing", "Your disc", "Reading the disc", "6 min"]);
    assert_eq!(steps(&read.page()).1, ["Also in work: The Paper Lighthouse"]);

    let waits = read.then(at(20, 13), |overview| {
        overview.keep_open = vec![Key::Cuts];
        overview.drives[0].state = Disc;
        let label = Some("KETTLES".into());
        overview.discs_waiting = vec![DiscWaiting { drive: E.into(), label, reason: "It waits.".into() }];
    });
    let page = waits.page();
    assert_eq!(sign(&page), ["Intermission", "KETTLES", "Waiting for your answers", "Waits"]);
    assert_eq!(headings(&page)[0], LIGHTHOUSE);

    // The new disc comes out too, and the work on the first one goes on: its sentence does not come back.
    let gone = waits.then(at(20, 14), |overview| {
        overview.drives[0].state = Empty;
        overview.discs_waiting.clear();
    });
    let page = gone.job(lighthouse(at(20, 15), State::Remuxing)).page();
    assert_eq!((page.sign.title.as_str(), headings(&page)[0]), ("Put a disc in", LIGHTHOUSE));
}

/// SP-E33: the same for a disc that could not be copied. Else the old failure would hide that the new disc waits.
#[test]
fn a_new_disc_ends_the_sign_of_a_failed_one() {
    let out = in_state(failed(FailureClass::Unknown, State::Ripping), false, |_| {});
    assert_eq!(out.page().sign.title, LIGHTHOUSE);
    let waits = out.drive(at(20, 11), E, Reading, None).then(at(20, 12), |overview| {
        overview.keep_open = vec![Key::Cuts];
        overview.drives[0].state = Disc;
        let label = Some("KETTLES".into());
        overview.discs_waiting = vec![DiscWaiting { drive: E.into(), label, reason: "It waits.".into() }];
    });
    let page = waits.page();
    assert_eq!(sign(&page), ["Intermission", "KETTLES", "Waiting for your answers", "Waits"]);
    assert_eq!(entries(&page)[0].title, LIGHTHOUSE);

    // Eight minutes after the failed disc left, the new one is out too.
    let gone = waits.then(at(20, 13), |overview| {
        overview.drives[0].state = Empty;
        overview.discs_waiting.clear();
    });
    let page = gone.page();
    assert_eq!((page.sign.title.as_str(), entries(&page)[0].title.as_str()), ("Put a disc in", LIGHTHOUSE));
}

/// SP-E87: the engine's sentence asks for the disc itself, and only when it is out.
#[test]
fn a_failed_copy_says_exactly_the_engines_sentence() {
    let (unread, unknown) = (FailureClass::MediaReadError, FailureClass::Unknown);
    for (message, class, said) in [
        (CANCELLED, unknown, "Stopped, as you asked. To start it again, put the disc in the drive first."),
        ("made up", unread, "The drive could not read the whole disc."),
        ("made up", unknown, "Something went wrong, and this disc is not filed. Before you try again, put the disc in \
            the drive."),
    ] {
        for (disc_in, buttons) in [(false, vec!["Delete this copy"]), (true, vec!["Try again", "Delete this copy"])] {
            let story = in_state(failed(class, State::Ripping), disc_in, |job| {
                (job.message, job.plain) = (Some(message.into()), Some(parts(LIGHTHOUSE, said, None)));
            });
            let page = story.page();
            let entry = &entries(&page)[0];
            assert_eq!((entry.said.as_str(), labels(entry)), (said, buttons), "{class:?}, in the drive: {disc_in}");
        }
    }
}

/// SP-E73: nobody has a movie that is not in the library yet. SP-E30: and none whose copy failed.
#[test]
fn a_disc_copied_before_says_whether_the_movie_is_there() {
    // The page while the disc comes out again, and what its entry says when the engine says nothing.
    let before = |state: Option<State>| {
        let known = state.clone().unwrap_or(State::Filed);
        let known = JobSummary { drive: F.into(), ..job("harbour", Some(HARBOUR), at(18, 0), known) };
        let jobs = state.map(|_| known.clone()).into_iter().collect();
        let story = Story::begins(all_well(), jobs).drive(at(20, 6), E, Reading, None);
        let story = story.notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&known), " ");
        let page = story.drive(at(20, 7), E, Disc, None).page();
        let entry = entries(&page).iter().find(|entry| entry.key == "disc E:").expect("the disc's entry").said.clone();
        (page, entry)
    };
    let there = "You already have this one. The disc comes out.";
    // A job that the engine no longer lists was filed long ago.
    for state in [Some(State::Filed), None] {
        let (page, entry) = before(state);
        assert_eq!((sign(&page), entry.as_str()), (["Seen before", HARBOUR, there, "Done"], there));
    }
    let not_there = "This one was copied before. The disc comes out.";
    for state in [
        State::NeedsReview { held: Held::DispositionGate },
        State::AwaitingShare { return_to: boxed(State::Remuxing) },
        State::Remuxing,
        failed(FailureClass::Unknown, State::Remuxing),
    ] {
        let (page, entry) = before(Some(state.clone()));
        assert_eq!(sign(&page), ["Seen before", HARBOUR, not_there, "Out"], "{state:?}");
        assert_eq!((entry.as_str(), row(&page, "Drive")), (not_there, Some("Disc")), "{state:?}");
    }
    let (page, _) = before(Some(failed(FailureClass::Unknown, State::Ripping)));
    assert_eq!(sign(&page), ["No show", HARBOUR, "Could not be copied", "Stopped"]);
    assert_eq!(row(&page, "Since"), Some("6:00 PM"));
}

/// SP-E72: the copy is good, and the sign would send the user to clean the disc.
#[test]
fn a_job_that_failed_after_its_copy_is_in_the_card_only() {
    for from in [State::Extracting, State::Remuxing, State::Verified] {
        let copied = in_state(State::Ripping, false, |_| {}).job(lighthouse(at(20, 10), from.clone()));
        assert_eq!(copied.page().sign.title, "The disc is out", "{from:?}");
        // Two minutes after its disc left, and well within the ten in which a failed disc keeps the sign.
        let page = copied.job(lighthouse(at(20, 12), failed(FailureClass::Unknown, from.clone()))).page();
        assert_eq!(sign(&page), ["Next show", "Put a disc in", "lazymkv does the rest", "Ready"], "{from:?}");
        assert_eq!(entries(&page)[0].title, LIGHTHOUSE, "{from:?}");
    }
}

/// SP-E106: the engine first says that a disc that was copied before comes out, and then that the drive keeps it.
#[test]
fn a_disc_copied_before_that_does_not_come_out_has_to_be_taken_out() {
    let harbour = filed("harbour", HARBOUR, None, at(16, 12));
    let story = Story::begins(all_well(), vec![harbour.clone()]).drive(at(20, 6), E, Reading, None);
    let comes = story.notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&harbour), "It comes out again.");
    let comes = comes.drive(at(20, 7), E, Disc, None);
    let there = "You already have this one. The disc comes out.";
    assert_eq!(sign(&comes.page()), ["Seen before", HARBOUR, there, "Done"]);
    let stays = comes.notice(at(20, 8), E, NotifyEvent::EjectFailed, Some(&harbour), "Take it out by hand.");
    let page = stays.page();
    assert_eq!(sign(&page), ["All copied", "Take the disc out", "The drive did not let it go", "Out"]);
    let said: Vec<_> = entries(&page).iter().map(|entry| (entry.title.as_str(), entry.said.as_str())).collect();
    assert_eq!(said, [(HARBOUR, "Take it out by hand.")]);
    assert_eq!(glance(&stays.picture, &SampleClock, NOW).and_then(|glance| glance.needs_you).as_deref(), Some(HARBOUR));
    let out = stays.drive(at(20, 9), E, Empty, None);
    assert_eq!(entries(&out.page()), []);
}

/// The engine tells of both in one second, the failure first. What the user has to do is worth more than the reason,
/// which the card has.
#[test]
fn a_failed_disc_that_did_not_come_out_has_to_be_taken_out() {
    let state = failed(FailureClass::Unknown, State::Ripping);
    let job = lighthouse(at(20, 8), state.clone());
    let story = in_state(state, true, |_| {}).notice(at(20, 8), E, NotifyEvent::EjectFailed, Some(&job), "Said.");
    assert_eq!(sign(&story.page()), ["No show", LIGHTHOUSE, "Take it out by hand", "Out"]);
}

/// SP-E31: a disc that waited, for an answer or behind another copy, gets its job only when the reading begins.
#[test]
fn the_minutes_of_the_reading_leave_the_waiting_out() {
    let reads = |page: &Status| (page.digits.large.clone(), row(page, "Started").map(str::to_string));
    let detected = |drive: &str, created: u64| {
        with_disc(JobSummary { drive: drive.into(), ..job("new", None, created, State::Detected) })
    };
    let expected = |minutes: &str, started: &str| (minutes.to_string(), Some(started.to_string()));

    // It waited for the user's answers.
    let waits = quiet().drive(at(19, 5), E, Reading, None).then(at(19, 6), |overview| {
        overview.keep_open = vec![Key::Cuts];
        overview.drives[0].state = Disc;
        overview.discs_waiting = vec![DiscWaiting { drive: E.into(), label: None, reason: "It waits.".into() }];
    });
    let answered = waits.then(at(20, 16), |overview| {
        overview.keep_open.clear();
        overview.discs_waiting.clear();
    });
    assert_eq!(reads(&answered.job(detected(E, at(20, 16))).page()), expected("2 min", "8:16 PM"));

    // It waited in the other drive until the copy was over.
    let copy = job("copy", Some(KETTLES), at(19, 10), State::Ripping);
    let queued = quiet().disc(at(19, 8), None, copy.clone()).job(copy);
    let queued = queued.drive(at(19, 30), F, Reading, None).in_line(at(19, 31), F, None);
    let over = queued.job(job("copy", Some(KETTLES), at(20, 14), State::Inspecting));
    assert_eq!(reads(&over.job(detected(F, at(20, 15))).page()), expected("3 min", "8:15 PM"));

    // A normal job comes while the drive still reads or a moment after it, and the minutes go on.
    let read = quiet().drive(at(20, 6), E, Reading, None);
    assert_eq!(reads(&read.page_at(at(20, 6) + 149)), expected("2 min", "8:06 PM"));
    let normal = read.clone().job(detected(E, at(20, 6) + 150));
    assert_eq!(reads(&normal.page_at(at(20, 6) + 151)), expected("2 min", "8:06 PM"));
    let slow = |after: u64| reads(&read.clone().job(detected(E, at(20, 6) + after)).page_at(at(20, 10)));
    assert_eq!((slow(180), slow(181)), (expected("4 min", "8:06 PM"), expected("1 min", "8:09 PM")));
}

/// SP-E32: a disc that goes into the other drive takes neither the percentage nor the button away.
#[test]
fn a_drive_that_only_reads_comes_after_a_disc_with_a_job() {
    let story = copied_to(0.62, EXPECTED).drive(at(20, 17), F, Reading, None);
    let page = story.page();
    assert_eq!(sign(&page), ["Now showing", LIGHTHOUSE, "Copying from the disc", "62%"]);
    assert_eq!(page.bulbs, Some(Bulbs { percent: 62 }));
    assert_eq!(headings(&page)[0], "This disc");
    assert_eq!(button(&page.cards[0]).map(|button| &button.press), Some(&Press::Stop("lighthouse".into())));
    assert_eq!(steps(&page).1, ["Also in work: Your disc"]);
}

#[test]
fn waiting_lists_the_oldest_first_with_its_buttons() {
    let title = |number: usize| format!("Number {number}");
    let made = |number: usize, minute: u64, state: State| {
        let title = title(number);
        let sentence = Some(format!("Sentence {number}."));
        JobSummary { sentence, ..job(&format!("j{number}"), Some(&title), at(15, minute), state) }
    };
    let held = State::NeedsReview { held: Held::DispositionGate };
    let waits = State::AwaitingShare { return_to: boxed(State::Remuxing) };
    let mut overview = all_well();
    overview.selftest.checks.retain(|check| check.name != "movies_root");
    overview.selftest.checks.insert(0, check("movies_root", CheckCode::Missing, false));
    let jobs = vec![
        made(3, 30, failed(FailureClass::Unknown, State::Remuxing)),
        made(1, 10, held),
        made(2, 20, waits),
    ];
    let known = JobSummary { title: Some(title(4)), ..filed("j4", "", None, at(14, 0)) };
    let story = Story::begins(overview, jobs).drive(at(20, 6), E, Reading, None);
    let story = story.notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&known), "Sentence 4.");
    let page = story.page();
    let shown: Vec<(&str, &str, Vec<&str>)> =
        entries(&page).iter().map(|entry| (entry.title.as_str(), entry.said.as_str(), labels(entry))).collect();
    let missing = "This folder does not exist. Choose another one, or make it first.";
    assert_eq!(shown, [
        ("Number 1", "Sentence 1.", vec!["Answer"]),
        ("Number 2", "Sentence 2.", vec!["Try again"]),
        ("Number 3", "Sentence 3.", vec!["Try again", "Delete this copy"]),
        ("Number 4", "Sentence 4.", vec!["Copy it again"]),
        ("Folder for movies", missing, vec!["Check again"]),
    ]);
    let buttons = entries(&page).iter().flat_map(|entry| &entry.buttons);
    let presses: Vec<&Press> = buttons.map(|button| &button.press).collect();
    assert_eq!(presses, [
        &Press::Answer("j1".into()),
        &Press::TryAgain("j2".into()),
        &Press::TryAgain("j3".into()),
        &Press::DeleteCopy("j3".into()),
        &Press::CopyAgain("j4".into()),
        &Press::CheckAgain(Some("movies_root".into())),
    ]);
    let keys: BTreeSet<&str> = entries(&page).iter().map(|entry| entry.key.as_str()).collect();
    assert_eq!(keys.len(), 5);
    assert!(keys.contains("j1"));
    assert!(card(&page, "Waiting for you").calls);
    assert!(!card(&page, "Done today").calls);
}

/// What the engine leaves out is said in the app's own words.
#[test]
fn an_entry_without_the_engines_sentence_is_not_empty() {
    let said = |state: State, message: Option<&str>| {
        let silent = |job: &mut JobSummary| {
            (job.sentence, job.message) = (Some(" ".into()), message.map(str::to_string));
        };
        entries(&in_state(state, true, silent).page())[0].said.clone()
    };
    let failure = || failed(FailureClass::Unknown, State::Ripping);
    assert_eq!(said(State::NeedsReview { held: Held::DispositionGate }, None), "Waiting for your answers");
    assert_eq!(said(State::AwaitingSpace { return_to: boxed(State::Ripping) }, None), "Waiting for free space");
    assert_eq!(said(failure(), None), "Could not be copied");
    assert_eq!(said(failure(), Some(CANCELLED)), "You stopped this copy");
}

/// A message of the engine in its parts.
fn parts(about: &str, said: &str, details: Option<&str>) -> Plain {
    Plain { about: about.into(), said: said.into(), details: details.map(str::to_string) }
}

/// SP-R25: beside a button the command in the whole text would be wrong. An older engine sends only that text.
#[test]
fn an_entry_says_the_engines_message_in_parts() {
    let entry = |state: State, plain: Option<Plain>| {
        let told = |job: &mut JobSummary| (job.sentence, job.plain) = (Some("The whole text.".into()), plain);
        let Entry { title, said, details, .. } = entries(&in_state(state, false, told).page())[0].clone();
        (title, said, details)
    };
    let held = || State::NeedsReview { held: Held::DispositionGate };
    let shown = |said: &str, details: Option<&str>| (LIGHTHOUSE.into(), said.into(), details.map(str::to_string));
    let full = parts(LIGHTHOUSE, "One question.", Some("A detail."));
    assert_eq!(entry(held(), Some(full)), shown("One question.", Some("A detail.")));
    assert_eq!(entry(held(), Some(parts(LIGHTHOUSE, "One question.", None))), shown("One question.", None));
    assert_eq!(entry(held(), None), shown("The whole text.", None));
    // Empty parts leave no hole.
    assert_eq!(entry(held(), Some(parts(LIGHTHOUSE, " ", Some(" ")))), shown("Waiting for your answers", None));
}

/// In the place of a title the engine names the disc, or its drive, also once the disc is out and the app no longer
/// knows its name.
#[test]
fn a_disc_without_a_sure_title_is_called_as_the_engine_calls_it() {
    let called = |from: State, title: Option<&str>, reasons: Vec<ReviewReason>, about: Option<&str>| {
        let page = in_state(State::AwaitingShare { return_to: boxed(from) }, true, |job| {
            (job.title, job.review_reasons) = (title.map(str::to_string), reasons);
            job.plain = about.map(|about| parts(about, "Said.", None));
        });
        let page = page.page();
        assert_eq!(page.sign.title, entries(&page)[0].title);
        page.sign.title
    };
    let named = "The disc \"PAPER LIGHTHOUSE\"";
    // Without the engine's name for it: the disc is in its drive, or it is out.
    for (from, without) in [(State::Ripping, LABEL), (State::Inspecting, "Your disc")] {
        let from = || from.clone();
        assert_eq!(called(from(), None, vec![], Some(named)), named);
        assert_eq!(called(from(), Some(LIGHTHOUSE), vec![ReviewReason::IdentityAmbiguous], Some(named)), named);
        assert_eq!(called(from(), Some(LIGHTHOUSE), vec![ReviewReason::MultipleFeatures], Some(named)), LIGHTHOUSE);
        assert_eq!(called(from(), None, vec![], Some(" ")), without);
        assert_eq!(called(from(), None, vec![], None), without);
    }
}

/// A disc that no job's state tells of has the parts of the engine's message.
#[test]
fn an_entry_of_a_disc_without_a_job_has_the_messages_parts() {
    let of = |event: NotifyEvent, job: Option<&JobSummary>, plain: Plain, label: Option<&str>| {
        let story = quiet().drive(at(20, 6), E, Reading, None).notice_in_parts(at(20, 7), E, event, job, plain);
        let page = story.drive(at(20, 7), E, Disc, label).page();
        let Entry { title, said, details, .. } = entries(&page)[0].clone();
        assert_eq!(page.sign.title, title);
        (title, said, details)
    };
    let shown = |title: &str, said: &str, details: Option<&str>| {
        (title.to_string(), said.to_string(), details.map(str::to_string))
    };
    // The engine no longer lists the job, and its message has no title.
    let untitled = job("old", None, at(16, 12), State::Filed);
    let named = "The disc \"TIN HARBOUR\"";
    let before = |label| of(NotifyEvent::AlreadyRipped, Some(&untitled), parts(named, "Copied before.", None), label);
    assert_eq!(before(None), shown(named, "Copied before.", None));
    assert_eq!(before(Some("TIN_HARBOUR")), shown(named, "Copied before.", None));
    let titled = job("old", Some(HARBOUR), at(16, 12), State::Filed);
    let before = of(NotifyEvent::AlreadyRipped, Some(&titled), parts(HARBOUR, "Copied before.", None), None);
    assert_eq!(before, shown(HARBOUR, "Copied before.", None));

    // One that lazymkv does not copy goes by its own name, or by none.
    let refused = |label| {
        let unread = parts("The disc in drive E", "The drive shows no files on it.", Some("a technical sentence"));
        of(NotifyEvent::Failed { class: FailureClass::Unknown }, None, unread, label)
    };
    let said = "The drive shows no files on it.";
    assert_eq!(refused(Some("PHOTOS")), shown("PHOTOS", said, Some("a technical sentence")));
    assert_eq!(refused(None), shown("This disc", said, Some("a technical sentence")));
}

/// SP-R30.
#[test]
fn a_button_stands_only_where_the_engine_takes_it() {
    let entry = |state: State, disc_in: bool| {
        let said = |job: &mut JobSummary| job.sentence = Some("It failed.".into());
        entries(&in_state(state, disc_in, said).page())[0].clone()
    };
    let incapable = || failed(FailureClass::DriveIncapable, State::Ripping);
    for disc_in in [true, false] {
        let entry = entry(incapable(), disc_in);
        assert_eq!((labels(&entry), entry.said.as_str()), (vec!["Delete this copy"], "It failed."), "{disc_in}");
    }
    for class in [FailureClass::MediaReadError, FailureClass::Unknown] {
        let out = entry(failed(class, State::Ripping), false);
        assert_eq!((labels(&out), out.said.as_str()), (vec!["Delete this copy"], "It failed."), "{class:?}");
        let with_disc = entry(failed(class, State::Ripping), true);
        let both = vec!["Try again", "Delete this copy"];
        assert_eq!((labels(&with_disc), with_disc.said.as_str()), (both, "It failed."), "{class:?}");
    }
    // A step on the copy needs no disc.
    let filing = entry(failed(FailureClass::Unknown, State::Remuxing), false);
    assert_eq!((labels(&filing), filing.said.as_str()), (vec!["Try again", "Delete this copy"], "It failed."));

    let waits = entry(State::Ripping, false);
    assert_eq!((labels(&waits), waits.said.as_str()), (vec![], "Put the disc in again. lazymkv goes on with it."));

    let stop = |state: State| button(&in_state(state, true, |_| {}).page().cards[0]).map(|button| button.press.clone());
    for state in [State::Ripping, State::Copying] {
        assert_eq!(stop(state), Some(Press::Stop("lighthouse".into())));
    }
    for state in [State::Scanned, State::Planned { mode: Mode::Direct }, State::RipVerified { after_copy: false }] {
        assert_eq!(stop(state.clone()), None, "{state:?}");
    }
    assert_eq!(button(&in_state(State::Inspecting, false, |_| {}).page().cards[0]), None);
}

/// The engine copies a disc once more only for a job that has left the disc phase.
#[test]
fn a_disc_copied_before_is_copied_again_once() {
    let story = |state: State| {
        let known = JobSummary { drive: F.into(), ..job("harbour", Some(HARBOUR), at(18, 0), state) };
        let story = Story::begins(all_well(), vec![known.clone()]).drive(at(20, 6), E, Reading, None);
        story.notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&known), "Said.").drive(at(20, 7), E, Disc, None)
    };
    let found = |story: &Story| {
        let page = story.page();
        let entry = entries(&page).iter().find(|entry| entry.key == "disc E:").expect("the disc's entry").clone();
        (entry.said.clone(), entry.buttons.iter().map(|button| button.press.clone()).collect::<Vec<_>>())
    };
    let again = Press::CopyAgain("harbour".into());
    assert_eq!(found(&story(State::Filed)), ("Said.".into(), vec![again]));
    assert_eq!(found(&story(failed(FailureClass::Unknown, State::Ripping))), ("Said.".into(), vec![]));
    let mut asked = story(State::Filed);
    asked.picture.copy_again_asked("harbour");
    let said = "Put the disc in again. lazymkv then copies it once more.";
    assert_eq!(found(&asked), (said.into(), vec![]));
}

#[test]
fn a_press_without_an_answer_shows_on_its_button() {
    let story = copied_to(0.5, EXPECTED).job(job("held", Some(KETTLES), at(19, 0), State::NeedsReview {
        held: Held::DispositionGate,
    }));
    let page = |story: &Story, press: Press| {
        status(&Link::Live, &story.picture, &BTreeSet::from([press]), &SampleClock, NOW)
    };
    let shown = |button: &PageButton| (button.label, button.waits);
    let stopping = page(&story, Press::Stop("lighthouse".into()));
    assert_eq!(button(&stopping.cards[0]).map(shown), Some(("Stopping…", true)));
    assert_eq!(shown(&entries(&stopping)[0].buttons[0]), ("Answer", false));
    let answering = page(&story, Press::Answer("held".into()));
    assert_eq!(button(&answering.cards[0]).map(shown), Some(("Stop this copy", false)));
    assert_eq!(shown(&entries(&answering)[0].buttons[0]), ("One moment…", true));
    let checking = page(&quiet(), Press::CheckAgain(None));
    assert_eq!(button(&checking.cards[0]).map(shown), Some(("Checking…", true)));
    let away = Link::NotRunning { stopped: None, task: TaskState::Ready, reason: None };
    let pending = BTreeSet::from([Press::Link(LinkPress::Start)]);
    let starting = status(&away, &Picture::new(), &pending, &SampleClock, NOW);
    assert_eq!(button(&starting.cards[0]).map(shown), Some(("One moment…", true)));
}

/// A question before a press names the disc as the page does, and knows a show from a movie (SP-E34).
#[test]
fn a_press_names_its_disc_as_the_page_does() {
    let named = |story: &Story, press: Press| {
        let PressedDisc { title, show, .. } = disc_of(&press, &story.picture);
        (title, show)
    };
    let of_job = |story: &Story| {
        let presses = [Press::Answer, Press::TryAgain, Press::DeleteCopy, Press::CopyAgain, Press::Stop];
        let mut found = presses.map(|press| named(story, press("lighthouse".into()))).to_vec();
        found.dedup();
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0)
    };
    let stopped = || failed(FailureClass::Unknown, State::Ripping);
    let doubtful = |job: &mut JobSummary| job.review_reasons = vec![ReviewReason::IdentityAmbiguous];
    assert_eq!(of_job(&in_state(stopped(), true, |_| {})), (LIGHTHOUSE.into(), false));
    // A title that lazymkv is not sure of is not in a question either.
    assert_eq!(of_job(&in_state(stopped(), true, doubtful)), (LABEL.into(), false));
    assert_eq!(of_job(&in_state(stopped(), false, doubtful)), ("your disc".into(), false));
    let episodes = |job: &mut JobSummary| job.episodes = Some("season 1, episodes 1 to 3".into());
    assert_eq!(of_job(&in_state(stopped(), true, episodes)), (LIGHTHOUSE.into(), true));
    let unmapped = |job: &mut JobSummary| job.review_reasons = vec![ReviewReason::TvUnmapped];
    assert_eq!(of_job(&in_state(stopped(), true, unmapped)), (LIGHTHOUSE.into(), true));

    // A disc copied before: by a job that the app knows, and by one so old that the engine no longer lists it.
    let show = filed("station", STATION, Some("Marmalade Station, season 1, episode 1"), at(18, 0));
    let copied_before = |jobs: Vec<JobSummary>| {
        let story = Story::begins(all_well(), jobs).drive(at(20, 6), E, Reading, None);
        story.notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&show), "Said.").drive(at(20, 7), E, Disc, None)
    };
    let again = || Press::CopyAgain("station".into());
    assert_eq!(named(&copied_before(vec![show.clone()]), again()), (STATION.into(), true));
    assert_eq!(named(&copied_before(Vec::new()), again()), (STATION.into(), false));

    // The job is gone between the look and the press: the question still has no hole.
    assert_eq!(named(&quiet(), Press::Stop("gone".into())), ("your disc".into(), false));
    let nothing_known = disc_of(&Press::Stop("gone".into()), &Picture::new());
    assert_eq!(nothing_known, PressedDisc { title: "your disc".into(), show: false, in_library: false });
    for press in [Press::AnswerKeep, Press::CheckAgain(None), Press::Link(LinkPress::Start)] {
        assert_eq!(disc_of(&press, &quiet().picture), PressedDisc::default());
    }
}

/// A click on a message comes minutes after it, and leads to what the page has of the job by then.
#[test]
fn a_job_is_found_where_the_page_has_it() {
    let found = |story: &Story, job: &str| {
        let page = story.page();
        let key = key_of(job, &page, &story.picture);
        // Each key is one that the page leads to.
        key.map(|key| (item(&page, &key).unwrap_or_else(|| panic!("{key}")), key))
    };
    let entry = |key: &str| Some((Place::Item("waiting", key.into()), key.to_string()));
    let ticket = |key: &str| Some((Place::Item("done", key.into()), key.to_string()));

    // The question is open, and later the movie is filed.
    let asks = kettles(at(20, 9), State::NeedsReview { held: Held::DispositionGate });
    let asked = quiet().job(asks.clone());
    assert_eq!(found(&asked, "kettles"), entry("kettles"));
    // Without a connection the page has no entries.
    let not_running = page_of(&Link::Starting, &asked.picture);
    assert_eq!(key_of("kettles", &not_running, &asked.picture), None);
    let done = JobSummary { filed_unix: Some(at(20, 12)), state: State::Filed, updated_unix: at(20, 12), ..asks };
    assert_eq!(found(&asked.job(done), "kettles"), ticket("kettles"));

    // The disc was copied before, or did not come out: the entry is about the disc, and the job has a ticket too.
    let harbour = filed("harbour", HARBOUR, None, at(18, 0));
    let quiet_after = || Story::begins(all_well(), vec![harbour.clone()]);
    assert_eq!(found(&quiet_after(), "harbour"), ticket("harbour"));
    for event in [NotifyEvent::AlreadyRipped, NotifyEvent::EjectFailed] {
        let story = quiet_after().drive(at(20, 6), E, Disc, None);
        let story = story.notice(at(20, 7), E, event.clone(), Some(&harbour), "Said.");
        assert_eq!(found(&story, "harbour"), entry("disc E:"), "{event:?}");
        // The next disc is in the drive.
        let next = story.drive(at(20, 12), E, Empty, None).drive(at(20, 13), E, Reading, None);
        assert_eq!(found(&next, "harbour"), ticket("harbour"), "{event:?}");
    }

    // The sign tells of a disc that is copied, and nothing at all of one that is gone.
    let copied = copied_to(0.5, EXPECTED);
    assert_eq!((found(&copied, "lighthouse"), found(&copied, "gone"), found(&copied, "")), (None, None, None));
}

/// A disc that was copied again, or a filed job that was worked on again, can fail: what was filed before is still in
/// the library (SP-E40).
#[test]
fn a_press_knows_what_is_in_the_library() {
    let stopped = |change: fn(&mut JobSummary)| {
        let mut job = lighthouse(at(20, 8), failed(FailureClass::Unknown, State::Ripping));
        change(&mut job);
        job
    };
    // As (show, in the library), of the lighthouse's job after those of `before`.
    let found = |before: Vec<JobSummary>, job: JobSummary| {
        let story = Story::begins(all_well(), before).job(job);
        let PressedDisc { show, in_library, .. } = disc_of(&Press::DeleteCopy("lighthouse".into()), &story.picture);
        (show, in_library)
    };
    let as_a_show = |job: &mut JobSummary| job.episodes = Some("season 1, episodes 1 to 3".into());
    // A job of the lighthouse's disc that filed it at 6 PM.
    let first = |episodes: Option<&str>| JobSummary {
        fingerprint: "lighthouse".into(),
        ..filed("first", LIGHTHOUSE, episodes, at(18, 0))
    };
    assert_eq!(found(vec![], stopped(|_| {})), (false, false));
    assert_eq!(found(vec![], stopped(as_a_show)), (true, false));

    // The disc was copied again.
    assert_eq!(found(vec![first(None)], stopped(|_| {})), (false, true));
    let episodes = Some("season 1, episodes 1 to 3");
    assert_eq!(found(vec![first(episodes)], stopped(as_a_show)), (true, true));
    // The new copy failed before lazymkv knew its episodes. It is the same disc.
    assert_eq!(found(vec![first(episodes)], stopped(|_| {})), (true, true));
    // The first job is worked on again just now.
    let again = JobSummary { state: State::Decided { approved: None }, ..first(None) };
    assert_eq!(found(vec![again], stopped(|_| {})), (false, true));

    // The filed job itself was worked on again.
    assert_eq!(found(vec![], stopped(|job| job.filed_unix = Some(at(18, 0)))), (false, true));
    let filed_show = |job: &mut JobSummary| {
        job.filed_unix = Some(at(18, 0));
        job.episodes = Some("season 1, episodes 1 to 3".into());
    };
    assert_eq!(found(vec![], stopped(filed_show)), (true, true));

    // Another disc, one that nobody can tell from another, and a first copy that failed as well.
    assert_eq!(found(vec![filed("harbour", HARBOUR, None, at(18, 0))], stopped(|_| {})), (false, false));
    let unknown = JobSummary { fingerprint: String::new(), ..first(None) };
    assert_eq!(found(vec![unknown], stopped(|job| job.fingerprint = String::new())), (false, false));
    let failed_too = failed(FailureClass::Unknown, State::Ripping);
    let failed_too = JobSummary { state: failed_too, filed_unix: None, ..first(None) };
    assert_eq!(found(vec![failed_too], stopped(|_| {})), (false, false));
}

/// The question before `press`, where the engine found 48 GB to delete.
fn asks_about(story: &Story, press: Press) -> String {
    let (mut asks, mut ids) = (Asks::new(), Ids::new());
    let mut done = asks.press(press.clone(), &disc_of(&press, &story.picture), &mut ids, NOW);
    if matches!(press, Press::DeleteCopy(_)) {
        done = asks.answered(1, Ok(serde_json::json!({ "bytes": 48_300_000_000_u64, "files": 1 })));
    }
    match done.as_slice() {
        [Do::Ask { question, .. }] => question.clone(),
        other => panic!("no question: {other:?}"),
    }
}

/// Within a sentence "Your disc" would read like a title (SP-E39).
#[test]
fn a_question_about_a_disc_without_a_title() {
    let doubtful = |job: &mut JobSummary| job.review_reasons = vec![ReviewReason::IdentityUnknown];
    let failed = in_state(failed(FailureClass::Unknown, State::Ripping), false, doubtful);
    assert_eq!(
        asks_about(&failed, Press::DeleteCopy("lighthouse".into())),
        "Delete the copy of your disc? This frees 48 GB. To have the movie, you need to put the disc in again and copy \
         it once more."
    );
    // The card above the button keeps its own words.
    assert_eq!(entries(&failed.page())[0].title, "Your disc");
    let copied = in_state(State::Ripping, true, doubtful).drive(at(20, 9), E, Disc, None);
    let question = asks_about(&copied, Press::Stop("lighthouse".into()));
    assert_eq!(question, "Stop copying your disc? You can start it again later.");
    assert_eq!(sign(&copied.page())[1], "Your disc");
}

/// The engine's name for such a disc begins with a small letter there, as "your disc" does.
#[test]
fn a_question_about_a_disc_that_the_engine_names() {
    let stopped = |about: &'static str| {
        in_state(failed(FailureClass::Unknown, State::Ripping), false, move |job| {
            job.title = None;
            job.plain = Some(parts(about, "Stopped, as you asked.", None));
        })
    };
    for (about, called) in [
        ("The disc \"PAPER LIGHTHOUSE\"", "the disc \"PAPER LIGHTHOUSE\""),
        ("The disc in drive E", "the disc in drive E"),
        ("The disc that was in drive E", "the disc that was in drive E"),
    ] {
        let story = stopped(about);
        assert_eq!(
            asks_about(&story, Press::DeleteCopy("lighthouse".into())),
            format!(
                "Delete the copy of {called}? This frees 48 GB. To have the movie, you need to put the disc in again \
                 and copy it once more."
            )
        );
        assert_eq!(entries(&story.page())[0].title, about);
    }
}

/// A movie can be called so, and its title keeps its large letter. So does the own name of a disc.
#[test]
fn a_question_about_a_title_that_begins_like_the_engines_name() {
    let title = "The disc of the Winter Harbour";
    let stopped = |titled: bool| {
        in_state(failed(FailureClass::Unknown, State::Ripping), true, move |job| {
            job.title = titled.then(|| title.into());
            job.plain = titled.then(|| parts(title, "Stopped, as you asked.", None));
        })
    };
    let delete = Press::DeleteCopy("lighthouse".into());
    let labelled = stopped(false).drive(NOW, E, Disc, Some(title));
    for story in [stopped(true), labelled] {
        assert_eq!(entries(&story.page())[0].title, title);
        assert_eq!(disc_of(&delete, &story.picture).title, title);
    }

    // The same for a disc that was copied before, whose job the engine no longer lists.
    let again = Press::CopyAgain("old".into());
    let before = |own: Option<&str>, about: &str| {
        let old = job("old", own, at(16, 12), State::Filed);
        let said = parts(about, "Copied before.", None);
        let story = quiet().notice_in_parts(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&old), said);
        disc_of(&again, &story.picture).title
    };
    assert_eq!(before(Some(title), title), title);
    assert_eq!(before(None, "The disc \"TIN HARBOUR\""), "the disc \"TIN HARBOUR\"");
}

/// Otherwise nobody could tell which of two copies goes (SP-E56).
#[test]
fn a_question_names_the_disc_as_its_entry_does() {
    let (first, second) =
        ("Marmalade Station, season 1, episodes 1 to 4", "Marmalade Station (2019), season 1, episodes 5 to 8");
    let stopped = |id: &str, episodes: &str| JobSummary {
        episodes: Some(episodes.into()),
        ..job(id, Some(STATION), at(15, 0), failed(FailureClass::Unknown, State::Ripping))
    };
    let delete = |id: &str| Press::DeleteCopy(id.into());
    let question = |title: &str| {
        format!(
            "Delete the copy of {title}? This frees 48 GB. To have the episodes, you need to put the disc in again \
             and copy it once more."
        )
    };
    let two = Story::begins(all_well(), vec![stopped("a", first), stopped("b", second)]);
    let titles: Vec<String> = entries(&two.page()).iter().map(|entry| entry.title.clone()).collect();
    assert_eq!(titles, [first, second]);
    assert_eq!([asks_about(&two, delete("a")), asks_about(&two, delete("b"))], [first, second].map(question));
    // One alone has its short title in both places.
    let one = Story::begins(all_well(), vec![stopped("a", first)]);
    assert_eq!(asks_about(&one, delete("a")), question(STATION));

    // The entry of a disc that was copied before has the job of that copy.
    let known = filed("known", STATION, Some(second), at(14, 0));
    let again = Press::CopyAgain("known".into());
    let copied_before = |jobs: Vec<JobSummary>| {
        Story::begins(all_well(), jobs).notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&known), "Said.")
    };
    let title = |jobs: Vec<JobSummary>| disc_of(&again, &copied_before(jobs).picture).title;
    assert_eq!(title(vec![known.clone(), stopped("a", first)]), second);
    assert_eq!(title(vec![known.clone()]), STATION);

    // Two that lazymkv is not sure of have the same words in their entries, which do not go into a sentence.
    let unsure = |id: &str| JobSummary { review_reasons: vec![ReviewReason::IdentityUnknown], ..stopped(id, first) };
    let unsure = Story::begins(all_well(), vec![unsure("a"), unsure("b")]);
    assert_eq!(disc_of(&delete("a"), &unsure.picture).title, "your disc");
}

/// A Yes that comes after the copy ended must not stop the work on it (SP-E38).
#[test]
fn the_page_offers_only_the_buttons_it_has() {
    let stop = || Press::Stop("lighthouse".into());
    let delete = || Press::DeleteCopy("lighthouse".into());
    let copied = copied_to(0.5, EXPECTED);
    assert!(copied.page().offers(&stop()));
    for press in [Press::Stop("another".into()), delete(), Press::CheckAgain(None), Press::Link(LinkPress::Start)] {
        assert!(!copied.page().offers(&press), "{press:?}");
    }
    // It waits for its answer, and is there all the same.
    let waiting = status(&Link::Live, &copied.picture, &BTreeSet::from([stop()]), &SampleClock, NOW);
    assert!(button(&waiting.cards[0]).is_some_and(|button| button.waits));
    assert!(waiting.offers(&stop()));
    for state in [State::RipVerified { after_copy: false }, State::Ejected { after_copy: false }, State::Remuxing] {
        assert!(!copied.clone().job(lighthouse(NOW, state.clone())).page().offers(&stop()), "{state:?}");
    }

    let failed = in_state(failed(FailureClass::Unknown, State::Ripping), true, |_| {});
    assert!(failed.page().offers(&delete()));
    assert!(failed.page().offers(&Press::TryAgain("lighthouse".into())));
    assert!(failed.page().offers(&Press::CheckAgain(None)));
    assert!(!failed.clone().job(lighthouse(NOW, State::Discarded)).page().offers(&delete()));

    // A press that comes after a loss would wait for an answer for ever.
    for story in [copied, failed] {
        let mut lost = story.picture;
        lost.forget();
        let page = page_of(&Link::NotRunning { stopped: None, task: TaskState::Ready, reason: None }, &lost);
        assert!(page.offers(&Press::Link(LinkPress::Start)));
        for press in [stop(), delete(), Press::CheckAgain(None), Press::Link(LinkPress::Repair)] {
            assert!(!page.offers(&press), "{press:?}");
        }
        assert!(!page_of(&Link::Starting, &lost).offers(&Press::Link(LinkPress::Start)));
    }
}

/// The app takes a press only when the page offers it, so a button that is not offered would do nothing.
#[test]
fn every_button_of_every_sample_is_offered() {
    let mut presses = BTreeSet::new();
    for (name, page) in samples() {
        for place in places(&page) {
            if let Place::Button(_, press) = place {
                assert!(page.offers(&press), "{name}: {press:?}");
                presses.insert(press);
            }
        }
    }
    // Of every kind of card that has buttons.
    for press in [Press::Stop("lighthouse".into()), Press::CheckAgain(None), Press::AnswerKeep] {
        assert!(presses.contains(&press), "{press:?}");
    }
    assert!(presses.iter().any(|press| matches!(press, Press::Link(_))));
}

/// Its button is also there when the list of what waits is not.
#[test]
fn the_banner_offers_the_next_disc() {
    let (_, page) = samples().into_iter().find(|(name, _)| *name == "thanks_for_the_answers").expect("the sample");
    let alone = Status { cards: Vec::new(), ..page };
    let next = Press::Answer("kettles".into());
    assert!(alone.offers(&next) && !alone.offers(&Press::Answer("lighthouse".into())));
    let banner = alone.banner.clone().map(|banner| Banner { next: None, ..banner });
    assert!(!Status { banner, ..alone }.offers(&next));
}

#[test]
fn a_disc_that_waits_without_a_job() {
    let waiting = |drive: &str, label: Option<&str>, reason: &str| DiscWaiting {
        drive: drive.into(),
        label: label.map(str::to_string),
        reason: reason.into(),
    };
    let wrong = |key: &str, problem: &str| SettingsProblem { key: key.into(), problem: problem.into() };
    let story = |open: Vec<Key>| {
        quiet().then(at(20, 7), |overview| {
            overview.keep_open = open;
            overview.discs_waiting =
                vec![waiting(E, Some("KETTLES"), "the set-up is open."), waiting(F, None, "lazymkv has to know more.")];
            overview.problems = vec![wrong("a", "no folder is set"), wrong("b", "staging_root is not set.")];
        })
    };
    let shown = |status: &Status| -> Vec<(String, String, Vec<Press>)> {
        let presses = |entry: &Entry| entry.buttons.iter().map(|button| button.press.clone()).collect();
        entries(status).iter().map(|entry| (entry.title.clone(), entry.said.clone(), presses(entry))).collect()
    };
    let page = story(vec![Key::Cuts]).page();
    // The program's name and a setting's name are never written with a large letter.
    assert_eq!(shown(&page), [
        ("KETTLES".into(), "The set-up is open.".into(), vec![Press::AnswerKeep]),
        ("Your disc".into(), "lazymkv has to know more.".into(), vec![Press::AnswerKeep]),
        ("A setting".into(), "No folder is set.".into(), vec![]),
        ("A setting".into(), "staging_root is not set.".into(), vec![]),
    ]);
    let keys = |status: &Status| entries(status).iter().map(|entry| entry.key.clone()).collect::<Vec<_>>();
    assert_eq!(keys(&page), ["waiting E:", "waiting F:", "setting a", "setting b"]);
    // A setting keeps its key when one before it is put right. Two problems of one setting are told apart.
    let later = story(Vec::new()).then(at(20, 8), |overview| {
        overview.discs_waiting = Vec::new();
        overview.problems = vec![wrong("b", "staging_root is not set."), wrong("b", "it is no folder.")];
    });
    assert_eq!(keys(&later.page()), ["setting b", "setting b 2"]);
    assert!(entries(&story(Vec::new()).page()).iter().all(|entry| entry.buttons.is_empty()));
}

/// The engine writes a reason as the end of a longer sentence, with a full stop or without one.
#[test]
fn a_reason_ends_like_a_sentence() {
    for (reason, said) in [
        ("no folder is set", "No folder is set."),
        ("no folder is set. ", "No folder is set."),
        ("is the drive on?", "Is the drive on?"),
        ("the drive is off!", "The drive is off!"),
        ("tv_root is 0: it must be at least 1", "tv_root is 0: it must be at least 1."),
        ("movies_root is blank (spec 7, 14)", "movies_root is blank (spec 7, 14)."),
    ] {
        let story = quiet().then(at(20, 7), |overview| {
            overview.discs_waiting = vec![DiscWaiting { drive: E.into(), label: None, reason: reason.into() }];
            overview.problems = vec![SettingsProblem { key: "a".into(), problem: reason.into() }];
        });
        let page = story.page();
        let all: Vec<&str> = entries(&page).iter().map(|entry| entry.said.as_str()).collect();
        assert_eq!(all, [said, said]);
        // Another sentence after it adds no second stop.
        assert_eq!(followed_by(all[0], "More."), format!("{said} More."));
    }
}

const NEW_QUESTION: &str = "lazymkv can now keep the extras of a disc: making-of movies, trailers, deleted scenes. \
                            Until you say what you want, they are left out as before.";

/// SP-E81: no disc waits for it, so nothing else on the page changes.
#[test]
fn a_new_question_after_an_update_is_an_entry() {
    let before = copied_to(0.62, EXPECTED).then(at(20, 9), |overview| {
        overview.selftest.checks.retain(|check| check.name != "movies_root");
        overview.selftest.checks.push(check("movies_root", CheckCode::Missing, false));
    });
    let updated = before.clone().keeps(at(20, 9), answered_before_the_extras());
    assert!(updated.overview.keep_open.is_empty());
    let page = updated.page();
    let [folder, asks] = entries(&page) else { panic!("not two: {:?}", entries(&page)) };
    assert_eq!(folder.title, "Folder for movies");
    assert_eq!([&asks.key, &asks.title, &asks.said], ["keep news", "What to keep", NEW_QUESTION]);
    assert_eq!(asks.details, None);
    let answer = PageButton { label: "Answer", press: Press::AnswerKeep, main: true, waits: false };
    assert_eq!(asks.buttons, [answer]);
    assert!(page.offers(&Press::AnswerKeep));

    // It is the only difference, and the engine is what says that there is news.
    let mut without = page.clone();
    let waiting = without.cards.iter_mut().find(|card| card.id == "waiting").expect("the card");
    let Body::Entries { entries: left, .. } = &mut waiting.body else { panic!("no entries") };
    left.pop();
    assert_eq!(without, before.page());
    assert_eq!(updated.clone().then(at(20, 10), |overview| overview.keep_news = None).page(), before.page());

    // Alone it makes the card call, and says nothing of other discs.
    let alone = quiet().keeps(at(20, 9), answered_before_the_extras()).page();
    let waiting = card(&alone, "Waiting for you");
    assert!(waiting.calls);
    assert!(matches!(&waiting.body, Body::Entries { entries, below: None } if entries.len() == 1), "{waiting:?}");
    assert_eq!(sign(&alone), sign(&quiet().page()));

    // The user has answered.
    for extras in [KeepOrLeave::Keep, KeepOrLeave::LeaveOut] {
        let answered = Keep { extras: Some(extras), asked: Some(2), ..answered_before_the_extras() };
        assert_eq!(entries(&quiet().keeps(at(20, 10), answered).page()), []);
    }
}

/// SP-E81: an entry with nothing to do would stand there for good.
#[test]
fn news_without_a_question_is_no_entry() {
    let everything = Keep { scope: Some(Scope::Everything), ..answered_before_the_extras() };
    let story = quiet().keeps(at(20, 9), everything);
    assert!(story.overview.keep_news.is_some());
    assert_eq!(entries(&story.page()), []);
    assert!(!card(&story.page(), "Waiting for you").calls);
}

/// Every button for the questions on what to keep opens the same sheet, with all of them.
#[test]
fn a_new_question_leaves_the_button_to_a_disc_that_waits() {
    let open = |story: Story| story.then(at(20, 10), |overview| overview.keep_open = vec![Key::Cuts]);
    let buttons = |story: &Story| -> Vec<(String, Vec<Press>)> {
        let presses = |entry: &Entry| entry.buttons.iter().map(|button| button.press.clone()).collect();
        entries(&story.page()).iter().map(|entry| (entry.title.clone(), presses(entry))).collect()
    };
    let story = open(quiet().keeps(at(20, 9), answered_before_the_extras()));
    // Without a disc that waits nothing else has the button.
    assert_eq!(buttons(&story), [("What to keep".into(), vec![Press::AnswerKeep])]);
    let waits = story.then(at(20, 11), |overview| {
        let label = Some("KETTLES".into());
        overview.discs_waiting = vec![DiscWaiting { drive: E.into(), label, reason: "It waits.".into() }];
    });
    assert_eq!(buttons(&waits), [("KETTLES".into(), vec![Press::AnswerKeep]), ("What to keep".into(), vec![])]);
}

/// SP-E52.
#[test]
fn two_discs_of_one_show_are_told_apart() {
    let (first, second) =
        ("Marmalade Station, season 1, episodes 1 to 4", "Marmalade Station (2019), season 1, episodes 5 to 8");
    let held = |id: &str, episodes: Option<&str>| JobSummary {
        episodes: episodes.map(str::to_string),
        ..job(id, Some(STATION), at(15, 0), State::NeedsReview { held: Held::DispositionGate })
    };
    let titles = |story: &Story| -> Vec<String> {
        entries(&story.page()).iter().map(|entry| entry.title.clone()).collect()
    };
    let of_jobs = |jobs: Vec<JobSummary>| titles(&Story::begins(all_well(), jobs));
    let kettles = job("c", Some(KETTLES), at(16, 0), State::NeedsReview { held: Held::DispositionGate });
    let (one, two) = (held("a", Some(first)), held("b", Some(second)));
    assert_eq!(of_jobs(vec![one.clone(), two.clone(), kettles.clone()]), [first, second, KETTLES]);
    // One alone keeps its short title.
    assert_eq!(of_jobs(vec![one.clone(), kettles]), [STATION, KETTLES]);
    // Where the engine names no episodes there is nothing to tell them apart by.
    assert_eq!(of_jobs(vec![held("a", None), held("b", None)]), [STATION; 2]);
    assert_eq!(of_jobs(vec![held("a", None), held("b", Some(" "))]), [STATION; 2]);
    assert_eq!(of_jobs(vec![one.clone(), held("b", None)]), [first, STATION]);
    assert_eq!(of_jobs(vec![one.clone(), held("b", Some(first))]), [first; 2]);
    // The page keeps to itself what the engine is not sure of, and so the episodes too.
    let unsure = |job: &JobSummary| JobSummary { review_reasons: vec![ReviewReason::IdentityUnknown], ..job.clone() };
    assert_eq!(of_jobs(vec![unsure(&one), unsure(&two)]), ["Your disc"; 2]);
    // The other one can be a disc without a job, whose own name happens to be the show's.
    let label = Some(STATION.to_string());
    let waits = |overview: &mut Overview| {
        overview.discs_waiting = vec![DiscWaiting { drive: F.into(), label, reason: "It waits.".into() }];
    };
    assert_eq!(titles(&Story::begins(all_well(), vec![one.clone()]).then(at(16, 0), waits)), [first, STATION]);
    // A disc that was copied before is called by the job that copied it.
    let known = filed("known", STATION, Some(second), at(14, 0));
    let story = Story::begins(all_well(), vec![known.clone(), one]);
    let story = story.notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&known), "Said.");
    assert_eq!(titles(&story), [first, second]);
}

/// SP-E75, SP-E80: the engine lets the second disc wait without a message, and it would look refused.
#[test]
fn a_disc_behind_another_is_next() {
    let below = |story: &Story| steps(&story.page()).1.to_vec();
    let next = |label: &str| vec![format!("Next: {label}")];
    let none: Vec<String> = Vec::new();
    let read = copied_to(0.62, EXPECTED).drive(at(20, 11), F, Reading, None);
    assert_eq!(below(&read), ["Also in work: Your disc"]);
    let story = read.clone().in_line(at(20, 13), F, Some("QUIET_KETTLES"));
    assert_eq!(below(&story), next("QUIET_KETTLES"));
    assert_eq!(sign(&story.page())[..3], ["Now showing", LIGHTHOUSE, "Copying from the disc"]);
    assert_eq!(below(&read.clone().in_line(at(20, 13), F, None)), next("Your disc"));
    let goes_on = story.clone().copied(NOW, "lighthouse", 0.7).then(NOW, |_| {});
    assert_eq!(below(&goes_on), next("QUIET_KETTLES"));
    // Only the engine knows that a disc waits.
    assert_eq!(below(&read.drive(at(20, 13), F, Disc, Some("QUIET_KETTLES"))), none);

    // It goes once something else tells of the disc, and once the disc is out.
    let refused = NotifyEvent::Failed { class: FailureClass::Unknown };
    assert_eq!(below(&story.clone().notice(at(20, 14), F, refused, None, "Said.")), none);
    let harbour = filed("harbour", HARBOUR, None, at(16, 12));
    let seen = story.clone().notice(at(20, 14), F, NotifyEvent::AlreadyRipped, Some(&harbour), "Said.");
    assert_eq!(below(&seen), none);
    let its_turn = |story: Story| story.drive(at(20, 14), F, Disc, Some("QUIET_KETTLES"));
    let waits = its_turn(story.clone()).then(at(20, 14), |overview| {
        overview.discs_waiting = vec![DiscWaiting { drive: F.into(), label: None, reason: "It waits.".into() }];
    });
    assert_eq!(below(&waits), none);
    let answered = waits.then(at(20, 15), |overview| overview.discs_waiting.clear());
    assert_eq!(below(&answered), none);
    assert_eq!(below(&answered.in_line(at(20, 15), F, Some("QUIET_KETTLES"))), next("QUIET_KETTLES"));
    let began = its_turn(story.clone().job(with_disc(kettles(at(20, 14), State::Detected))));
    assert_eq!(below(&began), ["Also in work: The Paper Lighthouse"]);
    assert_eq!(below(&began.clone().job(kettles(at(20, 15), State::Discarded))), none);
    let out = story.drive(at(20, 14), F, Empty, None);
    assert_eq!(below(&out), none);

    // Its copy is done, and the drive did not let it go.
    let copied = began.job(kettles(at(20, 15), State::Remuxing));
    assert_eq!(below(&copied), ["Also in work: Seven Quiet Kettles"]);
    let done = copied.job(kettles(at(20, 16), State::Filed));
    assert_eq!(below(&done), none);
    // Another disc comes into that drive.
    let another = done.drive(at(20, 16), F, Empty, None).drive(at(20, 17), F, Reading, None);
    assert_eq!(below(&another.in_line(NOW, F, Some("TIN_HARBOUR"))), next("TIN_HARBOUR"));

    // An app that starts now is told of it as well.
    let mut overview = all_well();
    let waits = DriveSummary { in_line: true, ..drive(F, Disc, Some("QUIET_KETTLES")) };
    overview.drives = vec![drive(E, Disc, Some(LABEL)), waits];
    let copied = with_disc(lighthouse(at(20, 8), State::Ripping));
    assert_eq!(below(&Story::begins(overview, vec![copied])), next("QUIET_KETTLES"));
}

/// SP-E80: the disc of a job that stopped for it is put in again while another one is in work. Nobody has to do
/// anything then.
#[test]
fn a_disc_in_line_asks_for_nothing() {
    let below = |story: &Story| steps(&story.page()).1.to_vec();
    for state in [State::Ripping, failed(FailureClass::MediaReadError, State::Ripping)] {
        let out = copied_to(0.62, EXPECTED).job(kettles(at(20, 9), state.clone()));
        assert_eq!(entries(&out.page())[0].title, KETTLES, "{state:?}");
        let back = out.drive(at(20, 11), F, Reading, None).job(kettles_in_line(at(20, 9), state.clone()));
        let back = back.in_line(at(20, 12), F, Some("QUIET_KETTLES"));
        assert_eq!((entries(&back.page()), below(&back)), (&[][..], vec![format!("Next: {KETTLES}")]), "{state:?}");
        assert_eq!(sign(&back.page())[..3], ["Now showing", LIGHTHOUSE, "Copying from the disc"], "{state:?}");

        // Also while the disc before it is out, and only the work on its copy keeps it waiting.
        let extracts = back.clone().job(lighthouse(at(20, 14), State::Extracting)).drive(at(20, 15), E, Reading, None);
        let page = extracts.drive(at(20, 16), E, Empty, None).page();
        assert_eq!(sign(&page), ["Intermission", KETTLES, "This disc waits for its turn", "Waits"]);
        assert_eq!(entries(&page), [], "{state:?}");

        // It is taken out once more.
        let again = back.drive(at(20, 17), F, Empty, None);
        assert_eq!((entries(&again.page())[0].title.as_str(), below(&again)), (KETTLES, vec![]), "{state:?}");
    }

    // A title that lazymkv is not sure of is not shown here either.
    let doubtful = |label: Option<&str>| {
        let reasons = vec![ReviewReason::IdentityAmbiguous];
        let job = JobSummary { review_reasons: reasons, ..kettles_in_line(at(20, 9), State::Ripping) };
        below(&copied_to(0.62, EXPECTED).job(job).in_line(at(20, 12), F, label))
    };
    assert_eq!(doubtful(Some("QUIET_KETTLES")), ["Next: QUIET_KETTLES"]);
    assert_eq!(doubtful(None), ["Next: Your disc"]);
}

/// SP-E85: the engine has the user's answer, and the disc waits for the one in work.
#[test]
fn an_answered_disc_says_so_until_it_goes_on() {
    let ended = failed(FailureClass::Unknown, State::Remuxing);
    let before = copied_to(0.62, EXPECTED).job(job("harbour", Some(HARBOUR), at(18, 0), ended.clone()));
    let before = before.job(job("station", Some(STATION), at(19, 50), ended));
    let asked = JobSummary {
        plain: Some(parts(KETTLES, "One question.", Some("A detail."))),
        ..kettles(at(19, 40), State::NeedsReview { held: Held::DispositionGate })
    };
    let asks = before.clone().job(asked.clone());
    let answered = asks.clone().job(JobSummary { answered: true, ..asked.clone() });
    let shown = |story: &Story| entries(&story.page())[1].clone();
    let question = shown(&asks);
    assert_eq!((question.said.as_str(), question.details.as_deref()), ("One question.", Some("A detail.")));
    assert_eq!(labels(&question), ["Answer"]);
    let answer = "Answered. It goes on in a moment.";
    let expected = Entry { said: answer.into(), details: None, buttons: Vec::new(), calls: false, ..question };
    assert_eq!(shown(&answered), expected);
    let press = Press::Answer("kettles".into());
    assert!(asks.page().offers(&press) && !answered.page().offers(&press));

    // Nothing else changes: not the other entries, the sign or the ticket.
    let (page, mut other) = (answered.page(), asks.page());
    let waiting = other.cards.iter_mut().find(|card| card.id == "waiting").expect("the card");
    let Body::Entries { entries, below } = &mut waiting.body else { panic!("no entries") };
    entries[1] = expected;
    assert_eq!(below.take().as_deref(), Some("Other discs go on while this one waits."));
    assert_eq!(page, other);
    // Nobody has to hear of it either: the user has just answered. When that could not be saved, the disc waits again.
    assert_eq!(heard_of(&[&asks, &answered, &asks]), [None, said("Seven Quiet Kettles: Waiting for you")]);

    // The answer could not be saved, or the disc goes on.
    assert_eq!(answered.clone().job(asked).page(), asks.page());
    let goes_on = kettles(at(20, 18), State::Remuxing);
    assert_eq!(answered.job(goes_on.clone()).page(), before.job(goes_on).page());
}

/// SP-E102: pink is the frame of what needs the user. Anything else in the card keeps it, as before.
#[test]
fn a_card_with_answered_discs_alone_does_not_call() {
    let held = |id: &str, answered: bool| JobSummary {
        answered,
        ..job(id, Some(KETTLES), at(19, 40), State::NeedsReview { held: Held::DispositionGate })
    };
    let answered = quiet().job(held("one", true));
    assert!(!calls(&answered));
    assert!(!calls(&answered.clone().job(held("two", true))));
    assert!(calls(&answered.clone().job(held("two", false))));
    assert!(calls(&answered.clone().keeps(at(20, 9), answered_before_the_extras())));
    let share = job("harbour", Some(HARBOUR), at(19, 50), State::AwaitingShare { return_to: boxed(State::Remuxing) });
    assert!(calls(&answered.job(share.clone())));
    assert!(calls(&quiet().job(share)));
}

/// What the card says of the job `id`: the entry's sentence, its details and its buttons.
fn told_of(story: &Story, id: &str) -> (String, Option<String>, Vec<&'static str>) {
    let page = story.page();
    let entry = entries(&page).iter().find(|entry| entry.key == id).expect("the entry of the job");
    (entry.said.clone(), entry.details.clone(), entry.buttons.iter().map(|button| button.label).collect())
}

fn calls(story: &Story) -> bool {
    card(&story.page(), "Waiting for you").calls
}

const EARLIER_TRY: &str = "This is an earlier try. The disc was put in again after it.";

/// SP-E103: the engine makes a new job for such a disc and leaves the old one as it is. The page itself says that the
/// other drive may help.
#[test]
fn an_earlier_try_of_a_disc_asks_for_nothing() {
    let earlier = (EARLIER_TRY.to_string(), None, vec!["Delete this copy"]);
    // The old words stay while nobody knows whether the disc comes again.
    let first = told_of(&first_try(), "lighthouse");
    assert_eq!(first.0, "This drive cannot read this kind of disc. Try the other drive.");
    assert!(first.1.is_some() && calls(&first_try()));
    let out = first_try().drive(at(19, 5), E, Empty, None);
    assert_eq!((told_of(&out, "lighthouse"), calls(&out)), (first.clone(), true));

    let copied = in_the_other_drive();
    let filed = copied.clone().job(second_try(at(20, 14), State::Filed)).drive(at(20, 14), F, Empty, None);
    for story in [&copied, &filed] {
        assert_eq!((told_of(story, "lighthouse"), calls(story)), (earlier.clone(), false));
    }
    // The younger one can need the user, and then the card calls.
    let held = copied.clone().job(second_try(at(20, 1), State::NeedsReview { held: Held::DispositionGate }));
    assert_eq!((told_of(&held, "lighthouse"), calls(&held)), (earlier.clone(), true));
    assert_eq!(told_of(&held, "second").2, ["Answer"]);
    let unread = failed(FailureClass::MediaReadError, State::Ripping);
    let both = copied.job(second_try(at(20, 1), unread));
    assert_eq!((told_of(&both, "lighthouse"), calls(&both)), (earlier.clone(), true));
    assert_eq!(told_of(&both, "second").2, ["Try again", "Delete this copy"]);

    // Without the younger one it is no earlier try, and a screen reader hears of it like of a new one.
    let deleted = filed.clone().job(second_try(at(20, 15), State::Discarded));
    assert_eq!((told_of(&deleted, "lighthouse"), calls(&deleted)), (first, true));
    assert_eq!(heard_of(&[&out, &filed, &deleted]), [None, said("The Paper Lighthouse: Waiting for you")]);
}

/// The same for a copy that the user stopped, whose disc comes into the same drive again.
#[test]
fn a_stopped_copy_is_an_earlier_try_once_the_disc_comes_again() {
    let stopped = |job: &mut JobSummary| job.message = Some(CANCELLED.into());
    let story = in_state(failed(FailureClass::Unknown, State::Ripping), true, stopped);
    let first = told_of(&story, "lighthouse");
    assert_eq!(first.2, ["Try again", "Delete this copy"]);
    let again = |state: State| {
        JobSummary { drive: E.into(), created_unix: at(20, 12), ..second_try(at(20, 12), state) }
    };
    let story = story.drive(at(20, 10), E, Empty, None).drive(at(20, 11), E, Reading, None);
    let story = story.job(with_disc(again(State::Detected))).drive(at(20, 12), E, Disc, Some(LABEL));
    let earlier = (EARLIER_TRY.to_string(), None, vec!["Delete this copy"]);
    assert_eq!((told_of(&story, "lighthouse"), calls(&story)), (earlier, false));
    // It was put into the line of the work before. That changes nothing here.
    let mut waits = story.clone();
    waits.picture.tries_again("lighthouse");
    assert_eq!(told_of(&waits, "lighthouse"), told_of(&story, "lighthouse"));
    let deleted = story.job(again(State::Discarded));
    assert_eq!((told_of(&deleted, "lighthouse").0, calls(&deleted)), (first.0, true));
}

/// Two discs of which nobody knows that they are one are two, also when they have one title.
#[test]
fn a_younger_job_of_another_disc_makes_no_earlier_try() {
    let first = told_of(&first_try(), "lighthouse");
    for fingerprint in ["another", ""] {
        let other = JobSummary { fingerprint: fingerprint.into(), ..second_try(at(20, 14), State::Filed) };
        let story = first_try().job(other);
        assert_eq!((told_of(&story, "lighthouse"), calls(&story)), (first.clone(), true), "{fingerprint:?}");
    }
    // Nor does an older one of the same disc.
    let older = JobSummary { created_unix: at(18, 0), ..second_try(at(18, 30), State::Filed) };
    assert_eq!(told_of(&first_try().job(older), "lighthouse"), first);
}

/// SP-E103: else the sign would say for some minutes that a disc could not be copied that is in the library.
#[test]
fn the_sign_tells_of_the_younger_try() {
    let at_once = |state: State| {
        let story = in_the_other_drive().job(second_try(at(19, 9), state)).drive(at(19, 9), F, Empty, None);
        story.page_at(at(19, 10))
    };
    let ready = ["Next show", "Put a disc in", "lazymkv does the rest", "Ready"];
    assert_eq!(sign(&at_once(State::Filed)), ready);
    let space = State::AwaitingSpace { return_to: boxed(State::Remuxing) };
    assert_eq!(sign(&at_once(space)), ["Intermission", LIGHTHOUSE, "Waiting for free space", "Waits"]);
    let gone = sign(&first_try().drive(at(19, 5), E, Empty, None).page_at(at(19, 10))).map(str::to_string);
    assert_eq!(gone, ["No show", LIGHTHOUSE, "Could not be copied", "Stopped"]);
}

/// A new answer to a filed disc waits for its turn like any other. It has a ticket and no entry.
#[test]
fn a_filed_disc_that_was_answered_again_stays_as_it_is() {
    let done = filed("harbour", HARBOUR, None, at(16, 12));
    let page = |answered: bool| Story::begins(all_well(), vec![JobSummary { answered, ..done.clone() }]).page();
    assert_eq!(page(true), page(false));
    assert_eq!((entries(&page(true)), tickets(&page(true)).len()), (&[][..], 1));
}

/// SP-E80: a job says at once that its disc came, went or has its turn, and the drive says the same up to a second
/// later. The page is right in between, and it is the same in the end if the drive is heard first.
#[test]
fn a_job_and_its_drive_are_heard_one_after_the_other() {
    /// What the first card says below its steps, and which entries there are.
    fn shown(story: &Story) -> (String, Vec<String>, Vec<String>) {
        let page = story.page();
        let entries = entries(&page).iter().map(|entry| format!("{}: {}", entry.title, entry.said)).collect();
        (page.sign.title.clone(), steps(&page).1.to_vec(), entries)
    }
    let expected = |title: &str, below: &[&str], entries: &[&str]| {
        let all = |texts: &[&str]| texts.iter().map(|text| text.to_string()).collect::<Vec<_>>();
        (title.to_string(), all(below), all(entries))
    };
    let ripping = || kettles(at(20, 9), State::Ripping);
    let label = Some("QUIET_KETTLES");
    let out = copied_to(0.62, EXPECTED).job(ripping());
    let read = out.clone().drive(at(20, 11), F, Reading, None);
    let waits = read.clone().job(kettles_in_line(at(20, 9), State::Ripping)).in_line(at(20, 12), F, label);
    let has_it = waits.clone().job(lighthouse(at(20, 13), State::Inspecting)).drive(at(20, 13), E, Empty, None);
    let new = copied_to(0.62, EXPECTED).drive(at(20, 11), F, Reading, None).in_line(at(20, 12), F, label);
    let new = new.job(lighthouse(at(20, 13), State::Inspecting)).drive(at(20, 13), E, Empty, None);

    let asks = "Seven Quiet Kettles: Put the disc in again. lazymkv goes on with it.";
    let next = ["Next: Seven Quiet Kettles"];
    let also = ["Also in work: The Paper Lighthouse"];
    let place = |disc: Option<DiscPlace>| JobSummary { disc, ..ripping() };
    let in_drive = |state| DriveSummary { ..drive(F, state, label.filter(|_| state == Disc)) };
    let detected = with_disc(kettles(at(20, 14), State::Detected));
    for (what, before, job, drive, page) in [
        (
            "it joins the line",
            read,
            place(Some(DiscPlace::InLine)),
            DriveSummary { in_line: true, ..in_drive(Disc) },
            expected(LIGHTHOUSE, &next, &[]),
        ),
        ("it leaves the line", waits, place(None), in_drive(Empty), expected(LIGHTHOUSE, &[], &[asks])),
        ("it has its turn", has_it, place(Some(DiscPlace::In)), in_drive(Disc), expected(KETTLES, &also, &[])),
        ("a new job has its turn", new, detected, in_drive(Disc), expected("QUIET_KETTLES", &also, &[])),
    ] {
        let heard = |story: Story| story.told(at(20, 14), job.clone());
        let seen = |story: Story| story.holds(at(20, 14), drive.clone());
        let between = heard(before.clone());
        assert_eq!(shown(&between), page, "{what}, before the drive says so");
        assert_eq!(shown(&seen(between)), page, "{what}");
        assert_eq!(shown(&heard(seen(before))), page, "{what}, the drive first");
    }

    // A copy that is taken out of its drive.
    let copying = copied_to(0.62, EXPECTED);
    let gone = copying.clone().place(at(20, 14), "lighthouse", None);
    let empty = |story: Story| story.holds(at(20, 14), drive(E, Empty, None));
    let again = ["Intermission", LIGHTHOUSE, "Put the disc in again", "Waits"];
    assert_eq!((sign(&gone.page()), sign(&empty(gone.clone()).page())), (again, again));
    assert_eq!(sign(&empty(copying).place(at(20, 14), "lighthouse", None).page()), again);
}

/// An app that starts in the middle of a copy did not see which disc came last. An older failed job of the same drive
/// took the sign for ten minutes then, once the copy was done (SP-E80).
#[test]
fn an_older_failed_job_of_the_drive_does_not_take_the_disc() {
    let older = job("kettles", Some(KETTLES), at(18, 0), failed(FailureClass::Unknown, State::Ripping));
    let mut overview = all_well();
    overview.drives = vec![drive(E, Disc, Some(LABEL))];
    let story = Story::begins(overview, vec![older, with_disc(lighthouse(at(20, 8), State::Ripping))]);
    let of_the_older = |page: &Status| {
        let entry = &entries(page)[0];
        assert_eq!((entry.title.as_str(), labels(entry)), (KETTLES, vec!["Delete this copy"]));
    };
    assert_eq!(sign(&story.page())[..3], ["Now showing", LIGHTHOUSE, "Copying from the disc"]);
    of_the_older(&story.page());

    let story = story.job(lighthouse(at(20, 16), State::Ejected { after_copy: false }));
    assert_eq!(sign(&story.page())[..2], ["All copied", "The disc is out"]);
    of_the_older(&story.page());
    let story = story.drive(at(20, 16), E, Empty, None).job(lighthouse(at(20, 17), State::Inspecting));
    assert_eq!(sign(&story.page())[..2], ["All copied", "The disc is out"]);
    of_the_older(&story.page());
}

/// Two drives and three discs: each is told of from the moment it lies in its drive.
#[test]
fn every_disc_in_a_row_has_its_place() {
    let first = |story: &Story| {
        let page = story.page();
        (page.sign.title.clone(), page.sign.line.clone(), steps(&page).1.to_vec())
    };
    let shown = |title: &str, line: &str, below: &[&str]| {
        (title.to_string(), line.to_string(), below.iter().map(|line| line.to_string()).collect::<Vec<_>>())
    };
    let copying = "Copying from the disc";
    let story = copied_to(0.62, EXPECTED).drive(at(20, 11), F, Reading, None);
    let story = story.in_line(at(20, 13), F, Some("QUIET_KETTLES"));
    assert_eq!(first(&story), shown(LIGHTHOUSE, copying, &["Next: QUIET_KETTLES"]));
    // The first is copied, and its disc comes out. The second begins, and the third comes in.
    let story = story.job(lighthouse(NOW, State::Inspecting)).drive(NOW, E, Empty, None);
    // Reading the files of a whole-disc copy keeps the drives waiting too, and else this lasts for a moment.
    assert_eq!(first(&story), shown("The disc is out", "You can put the next one in", &["Next: QUIET_KETTLES"]));
    let story = story.job(with_disc(kettles(NOW + 1, State::Detected)));
    let story = story.drive(NOW + 1, F, Disc, Some("QUIET_KETTLES"));
    let read = "Reading the disc";
    assert_eq!(first(&story), shown("QUIET_KETTLES", read, &["Also in work: The Paper Lighthouse"]));
    let story = story.job(kettles(NOW + 60, State::Ripping)).drive(NOW + 70, E, Reading, None);
    let below = ["Also in work: Your disc", "Also in work: The Paper Lighthouse"];
    assert_eq!(first(&story), shown(KETTLES, copying, &below));
    let story = story.in_line(NOW + 80, E, Some("TIN_HARBOUR"));
    let below = ["Also in work: The Paper Lighthouse", "Next: TIN_HARBOUR"];
    assert_eq!(first(&story), shown(KETTLES, copying, &below));
    let harbour = with_disc(job("harbour", Some(HARBOUR), NOW + 300, State::Detected));
    let story = story.job(kettles(NOW + 290, State::Inspecting)).drive(NOW + 291, F, Empty, None).job(harbour);
    let below = ["Also in work: Seven Quiet Kettles", "Also in work: The Paper Lighthouse"];
    assert_eq!(first(&story), shown("TIN_HARBOUR", read, &below));
}

/// With one drive the sign tells of the disc in it. lazymkv still reads from the whole copy of the one before.
#[test]
fn a_disc_in_the_drive_of_the_one_in_work_is_not_next() {
    let copied = in_state(State::Extracting, false, |_| {}).drive(at(20, 12), E, Reading, None);
    let page = copied.in_line(at(20, 14), E, Some("QUIET_KETTLES")).page();
    let waits = ["Intermission", "QUIET_KETTLES", "This disc waits for its turn", "Waits"];
    assert_eq!((sign(&page), steps(&page).1), (waits, &[][..]));
}

/// Else nothing on the page would tell of that disc.
#[test]
fn a_disc_in_that_drive_is_next_while_the_sign_tells_of_something_else() {
    let first = |story: &Story| {
        let page = story.page();
        (page.sign.title.clone(), steps(&page).1.to_vec())
    };
    let shown = |title: &str, below: &[&str]| {
        (title.to_string(), below.iter().map(|line| line.to_string()).collect::<Vec<_>>())
    };
    let copied = in_state(State::Extracting, false, |_| {}).drive(at(20, 12), E, Reading, None);
    let waits = copied.in_line(at(20, 14), E, Some("QUIET_KETTLES"));
    let refused = NotifyEvent::Failed { class: FailureClass::Unknown };
    let photos = waits.clone().drive(at(20, 15), F, Reading, None).notice(at(20, 16), F, refused, None, "Said.");
    let photos = photos.drive(at(20, 16), F, Disc, Some("HOLIDAY_PHOTOS"));
    assert_eq!(first(&photos), shown("HOLIDAY_PHOTOS", &["Next: QUIET_KETTLES"]));
    let space = State::AwaitingSpace { return_to: boxed(State::Remuxing) };
    let space = waits.job(job("harbour", Some(HARBOUR), at(19, 50), space));
    assert_eq!(first(&space), shown(HARBOUR, &["Next: QUIET_KETTLES"]));

    // The other drive's disc was read first, and the sign tells of that one.
    let both = in_state(State::Extracting, false, |_| {}).drive(at(20, 11), F, Reading, None);
    let both = both.in_line(at(20, 12), F, Some("TIN_HARBOUR")).drive(at(20, 13), E, Reading, None);
    let both = both.in_line(at(20, 14), E, Some("QUIET_KETTLES"));
    assert_eq!(first(&both), shown("TIN_HARBOUR", &["Next: TIN_HARBOUR", "Next: QUIET_KETTLES"]));
}

/// SP-E88: the engine says that it waits, so "Nothing happens" would be untrue. That is left for a disc of which nobody
/// knows anything.
#[test]
fn a_disc_that_waits_for_its_turn_is_called_that() {
    let two = |first: DriveSummary, second: DriveSummary| {
        sign(&quiet().holds(at(20, 6), first).holds(at(20, 7), second).page()).map(str::to_string)
    };
    let in_line = |id: &str, label: &str| DriveSummary { in_line: true, ..drive(id, Disc, Some(label)) };
    let unknown = |id: &str| drive(id, Disc, Some("TIN_HARBOUR"));
    let waits = ["Intermission", "QUIET_KETTLES", "This disc waits for its turn", "Waits"].map(str::to_string);
    assert_eq!(two(unknown(E), in_line(F, "QUIET_KETTLES")), waits);
    assert_eq!(two(in_line(E, "QUIET_KETTLES"), unknown(F)), waits);
    let nothing = ["Intermission", "TIN_HARBOUR", "Nothing happens with this disc right now", "Waits"];
    assert_eq!(two(unknown(E), unknown(F)), nothing);

    // Of two that wait it is the one whose turn comes first.
    let read = |story: Story, now, id| story.drive(now, id, Reading, None);
    let both = read(read(quiet(), at(20, 6), F), at(20, 7), E);
    let both = both.in_line(at(20, 8), E, Some("TIN_HARBOUR")).in_line(at(20, 9), F, Some("QUIET_KETTLES"));
    assert_eq!(sign(&both.page()), waits);

    // A job says so of its disc up to a second before the drive does.
    let story = quiet().drive(at(20, 6), F, Disc, Some("QUIET_KETTLES"));
    let story = story.job(kettles_in_line(at(20, 7), State::Ripping));
    assert_eq!(sign(&story.page()), ["Intermission", KETTLES, "This disc waits for its turn", "Waits"]);
    assert_eq!(story.page().said, "Seven Quiet Kettles: This disc waits for its turn");
}

#[test]
fn nothing_happens_with_a_disc_that_nothing_tells_of() {
    let story = quiet().drive(at(20, 6), E, Disc, None);
    let nothing = ["Intermission", "Your disc", "Nothing happens with this disc right now", "Waits"];
    assert_eq!(sign(&story.page()), nothing);
}

#[test]
fn java_needs_nobody() {
    let story = quiet().then(at(20, 0), |overview| {
        overview.selftest.checks.retain(|check| check.name != "java");
        overview.selftest.checks.push(check("java", CheckCode::NotFound, false));
    });
    let page = story.page();
    assert_eq!(entries(&page), []);
    let waiting = card(&page, "Waiting for you");
    assert_eq!(paragraphs(waiting), ["Nothing. If lazymkv is not sure about a disc, it asks you here."]);
    assert!(!waiting.calls);
}

/// Two programs that are missing say the same: one entry is enough.
#[test]
fn the_same_problem_is_said_once() {
    let story = quiet().then(at(20, 0), |overview| {
        overview.selftest.checks = ["ffprobe", "ffmpeg", "movies_root", "tv_root"]
            .map(|name| check(name, CheckCode::NotRun, false))
            .to_vec();
    });
    let page = story.page();
    let titles: Vec<&str> = entries(&page).iter().map(|entry| entry.title.as_str()).collect();
    assert_eq!(titles, ["Parts of lazymkv", "Folder for movies", "Folder for TV shows"]);
}

#[test]
fn a_filed_job_waits_for_nothing() {
    let reasons = vec![ReviewReason::IdentityAmbiguous, ReviewReason::TitleAmbiguous];
    let done = JobSummary { review_reasons: reasons, ..filed("harbour", HARBOUR, None, at(16, 12)) };
    let page = Story::begins(all_well(), vec![done]).page();
    assert_eq!(entries(&page), []);
    // The user agreed to that title.
    assert_eq!(tickets(&page), [(HARBOUR, "Movie, added at 4:12\u{A0}PM", false)]);
}

#[test]
fn done_today_has_at_least_two() {
    let day = 86_400;
    let before = filed("a", LIGHTHOUSE, None, at(22, 0) - 5 * day);
    let older = filed("b", HARBOUR, None, at(12, 0) - 6 * day);
    let today = [
        filed("c", KETTLES, None, at(18, 31)),
        filed("d", STATION, Some("Marmalade Station, season 1, episode 4"), at(16, 12)),
        filed("e", "Number 3", None, at(9, 0)),
    ];
    let shown = |jobs: Vec<JobSummary>| -> Vec<(String, String, bool)> {
        let page = Story::begins(all_well(), jobs).page();
        tickets(&page).into_iter().map(|(title, line, show)| (title.into(), line.into(), show)).collect()
    };
    let ticket = |title: &str, line: &str, show: bool| (title.to_string(), line.to_string(), show);
    let mut jobs = today.to_vec();
    jobs.push(before.clone());
    assert_eq!(shown(jobs), [
        ticket("Number 3", "Movie, added at 9:00\u{A0}AM", false),
        ticket(STATION, "Season 1, episode 4, added at 4:12\u{A0}PM", true),
        ticket(KETTLES, "Movie, added at 6:31\u{A0}PM", false),
    ]);
    assert_eq!(shown(vec![before.clone(), older.clone()]), [
        ticket(HARBOUR, "Movie, added on 12/23/2026", false),
        ticket(LIGHTHOUSE, "Movie, added on 12/24/2026", false),
    ]);
    assert_eq!(shown(vec![before, older, today[0].clone()]), [
        ticket(LIGHTHOUSE, "Movie, added on 12/24/2026", false),
        ticket(KETTLES, "Movie, added at 6:31\u{A0}PM", false),
    ]);

    let empty = quiet().page();
    let none = "Nothing yet. What lazymkv puts in your library shows here.";
    assert_eq!(paragraphs(card(&empty, "Done today")), [none]);

    /// Eight hours behind the samples' clock.
    struct West;
    impl Clock for West {
        fn time(&self, unix: u64) -> String {
            SampleClock.time(unix - 8 * 3_600)
        }
        fn date(&self, unix: u64) -> String {
            SampleClock.date(unix - 8 * 3_600)
        }
        fn day(&self, unix: u64) -> String {
            self.date(unix)
        }
    }
    // Both are of today in London. In the west the first was filed yesterday.
    let jobs = vec![filed("a", HARBOUR, None, at(7, 0)), filed("b", KETTLES, None, at(9, 0))];
    let story = Story::begins(all_well(), jobs);
    let page = status(&Link::Live, &story.picture, &BTreeSet::new(), &West, NOW);
    assert_eq!(tickets(&page), [
        (HARBOUR, "Movie, added on 12/28/2026", false),
        (KETTLES, "Movie, added at 1:00\u{A0}AM", false),
    ]);
}

#[test]
fn a_show_names_its_episodes() {
    let line = |title: &str, episodes: &str| {
        let page = Story::begins(all_well(), vec![filed("a", title, Some(episodes), at(18, 31))]).page();
        tickets(&page)[0].1.to_string()
    };
    let expected = "Season 1, episodes 1 to 3, added at 6:31\u{A0}PM";
    assert_eq!(line(STATION, "Marmalade Station (2019), season 1, episodes 1 to 3"), expected);
    assert_eq!(line(STATION, "Marmalade Station, season 1, episodes 1 to 3"), expected);
    let comma = "Kettles, Lamps (and Others)";
    assert_eq!(line(comma, "Kettles, Lamps (and Others) (2019), season 1, episodes 1 to 3"), expected);
    assert_eq!(line("", "season 1, episodes 1 to 3"), expected);
    assert_eq!(line("Season", "Season, specials, episode 2"), "Specials, episode 2, added at 6:31\u{A0}PM");

    let unmapped = JobSummary {
        review_reasons: vec![ReviewReason::TvUnmapped],
        ..filed("a", STATION, None, at(18, 31))
    };
    let page = Story::begins(all_well(), vec![unmapped]).page();
    assert_eq!(tickets(&page), [(STATION, "TV show, added at 6:31\u{A0}PM", true)]);
}

#[test]
fn the_last_check_has_its_lines() {
    let story = |change: fn(&mut Overview)| quiet().then(at(20, 0), change);
    let first = |story: Story| story.page().cards[0].clone();
    let rows = |card: &Card| match &card.body {
        Body::Checks { rows, .. } => rows.iter().map(|(verdict, name)| (*name, verdict.word())).collect::<Vec<_>>(),
        other => panic!("no check: {other:?}"),
    };
    let well = first(quiet());
    assert_eq!(well.heading, "Last check, 6:00\u{A0}PM");
    let all_ok = [("MakeMKV", "OK"), ("Folders", "OK"), ("Movie names", "OK"), ("Messages", "OK")];
    assert_eq!(rows(&well), all_ok);
    let again = button(&well).map(|button| (&button.press, button.label));
    assert_eq!(again, Some((&Press::CheckAgain(None), "Check again")));

    let part = first(story(|overview| {
        overview.selftest.checks.retain(|check| check.name != "ffmpeg" && check.name != "tmdb_token");
        overview.selftest.checks.push(check("ffmpeg", CheckCode::NotFound, false));
        overview.selftest.finished_unix = Some(at(18, 0) - 5 * 86_400);
    }));
    assert_eq!(part.heading, "Last check, 12/24/2026");
    assert_eq!(rows(&part)[2..], [
        ("Movie names", "Not checked yet"),
        ("Messages", "OK"),
        ("Parts of lazymkv", "Problem"),
    ]);

    let none = first(story(|overview| overview.selftest.finished_unix = None));
    assert_eq!((none.heading.as_str(), paragraphs(&none)), ("Last check", vec!["No check yet"]));
    assert_eq!(button(&none).map(|button| button.label), Some("Check again"));
}

#[test]
fn each_link_has_its_cards() {
    let copying = copied_to(0.5, EXPECTED);
    assert_eq!(headings(&copying.page()), ["This disc", "Waiting for you", "Done today"]);
    assert_eq!(headings(&quiet().page()), ["Last check, 6:00\u{A0}PM", "Waiting for you", "Done today"]);
    let open = |story: Story| story.then(at(20, 9), |overview| overview.settings.setup_done = None).page();
    let set_up = open(quiet());
    assert_eq!(headings(&set_up), ["Set-up", "Waiting for you", "Done today"]);
    assert_eq!(paragraphs(&set_up.cards[0]), ["The set-up comes with the next version of this app."]);
    assert_eq!(headings(&open(copying.clone()))[0], LIGHTHOUSE);

    let mut lost = copying.picture;
    lost.forget();
    let never = Picture::new();
    let safe = "Your library is safe. Nothing in it was changed.";
    let not_running = |task: TaskState, reason: Option<&str>| Link::NotRunning {
        stopped: None,
        task,
        reason: reason.map(str::to_string),
    };
    let pressed = |card: &Card| button(card).map(|button| (button.label, button.press.clone(), button.main));
    let link = |label, press| Some((label, Press::Link(press), true));
    let all = ["Start it again", "The disc in the drive", "If it stops again"];
    let page = page_of(&not_running(TaskState::Ready, None), &lost);
    assert_eq!(headings(&page), all);
    assert_eq!(paragraphs(&page.cards[0]), [safe]);
    assert_eq!(pressed(&page.cards[0]), link("Start lazymkv", LinkPress::Start));
    let in_drive = "The Paper Lighthouse was being copied. Leave the disc in. lazymkv goes on with it after it starts.";
    assert_eq!(paragraphs(&page.cards[1]), [in_drive]);
    let again = "Restart the PC. If that does not help, choose Help at the top. It shows what went wrong.";
    assert_eq!(paragraphs(&page.cards[2]), [again]);
    assert!(page.cards.iter().all(|card| !card.calls));
    for task in [TaskState::Missing, TaskState::Off] {
        let page = page_of(&not_running(task, Some("No room.")), &never);
        assert_eq!(headings(&page), ["Start it again", "If it stops again"]);
        let said = [safe, "Windows no longer starts it by itself.", "It gave this reason: No room."];
        assert_eq!(paragraphs(&page.cards[0]), said);
        assert_eq!(pressed(&page.cards[0]), link("Repair", LinkPress::Repair), "{task:?}");
    }
    let page = page_of(&Link::DidNotStart { reason: Some("No room.".into()) }, &lost);
    assert_eq!(headings(&page), all);
    assert_eq!(paragraphs(&page.cards[0]), [safe, "It gave this reason: No room."]);
    assert_eq!(pressed(&page.cards[0]), link("Start again", LinkPress::Start));

    let page = page_of(&Link::Unreachable, &lost);
    assert_eq!(headings(&page), ["Try again"]);
    assert_eq!(paragraphs(&page.cards[0]), ["Perhaps another Windows user on this PC is running it."]);
    assert_eq!(pressed(&page.cards[0]), link("Try again", LinkPress::TryAgain));

    let other = |idle, asked, hopeless| page_of(&Link::OtherVersion { idle, asked, hopeless }, &lost);
    let finish = "lazymkv was updated. Start it again to finish.";
    let by_itself = "It restarts by itself when the disc in work is done.";
    let idle = "Restart when lazymkv is idle";
    for (page, said, press) in [
        (other(true, false, false), finish, link("Restart lazymkv", LinkPress::Restart)),
        (other(false, false, false), finish, link(idle, LinkPress::Restart)),
        (other(false, true, false), by_itself, link(idle, LinkPress::Restart)),
        (other(true, false, true), "Restart the PC to finish the update.", None),
    ] {
        assert_eq!(headings(&page), ["Finish the update"]);
        assert_eq!((paragraphs(&page.cards[0]), pressed(&page.cards[0])), (vec![said], press));
    }
    assert_eq!(button(&other(false, true, false).cards[0]).map(|button| button.waits), Some(true));

    let without = [Link::Looking, Link::Starting, Link::Updating];
    assert_eq!(without.map(|link| page_of(&link, &lost).cards.len()), [0; 3]);
}

/// "Other discs go on while this one waits" is not said while something stops them all, or where no disc is above it.
#[test]
fn a_question_stops_no_other_disc() {
    let below = |story: &Story| match &card(&story.page(), "Waiting for you").body {
        Body::Entries { below, .. } => below.clone(),
        _ => None,
    };
    let held = in_state(State::NeedsReview { held: Held::DispositionGate }, false, |_| {});
    assert_eq!(below(&held).as_deref(), Some("Other discs go on while this one waits."));
    // One that was answered is no question (SP-E101).
    let answered = in_state(State::NeedsReview { held: Held::DispositionGate }, false, |job| job.answered = true);
    assert_eq!(below(&answered), None);
    let both = answered.job(kettles(at(19, 40), State::NeedsReview { held: Held::DispositionGate }));
    assert_eq!(below(&both).as_deref(), Some("Other discs go on while this one waits."));
    let wrong = SettingsProblem { key: "a".into(), problem: "no folder is set".into() };
    // Below "What to keep" it would read as if it were about that (SP-E89).
    let with_news = held.clone().keeps(at(20, 12), answered_before_the_extras());
    assert_eq!(entries(&with_news.page()).last().map(|entry| entry.title.as_str()), Some("What to keep"));
    assert_eq!(below(&with_news), None);
    assert_eq!(below(&held.then(at(20, 12), |overview| overview.problems = vec![wrong])), None);
    assert_eq!(below(&in_state(State::Ripping, false, |_| {})), None);
}

#[test]
fn nothing_is_ever_empty() {
    for (name, page) in &samples() {
        for text in texts(page) {
            assert!(!text.trim().is_empty(), "{name}: {page:?}");
            for never in ["lazymkvctl", "film", "None", "{", "}"] {
                assert!(!text.contains(never), "{name}: {text}");
            }
        }
        for card in &page.cards {
            match &card.body {
                Body::Text { paragraphs, .. } => assert!(!paragraphs.is_empty(), "{name}"),
                Body::Checks { rows, .. } => assert!(!rows.is_empty(), "{name}"),
                Body::Entries { entries, .. } => assert!(!entries.is_empty(), "{name}"),
                Body::Tickets(tickets) => assert!(!tickets.is_empty(), "{name}"),
                Body::Steps { .. } => {}
            }
        }
    }
}

/// The samples are what the window is drawn and tested with, so each sign has one.
#[test]
fn every_sign_has_a_sample() {
    let samples = samples();
    let shown: BTreeSet<[&str; 2]> = samples.iter().map(|(_, page)| [&*page.sign.small, &*page.sign.line]).collect();
    for sign in [
        ["Next show", "lazymkv does the rest"],
        ["Now showing", "Reading the disc"],
        ["Now showing", "Copying from the disc"],
        ["All copied", "You can put the next one in"],
        ["All copied", "The drive did not let it go"],
        ["No show", "Take it out by hand"],
        ["Intermission", "Waiting for free space"],
        ["Intermission", "Put the disc in again"],
        ["Seen before", "You already have this one. The disc comes out."],
        ["Seen before", "This one was copied before. The disc comes out."],
        ["No show", "Could not be copied"],
        ["Stopped", "You stopped this copy"],
        ["No show", "lazymkv does not copy this disc"],
        ["Intermission", "Nothing happens with this disc right now"],
        ["Intermission", "This disc waits for its turn"],
        ["Before the first show", "No disc starts before that"],
        ["Closed", "A disc you put in now is not copied"],
        ["One moment", "This takes up to half a minute"],
        ["One moment", "Checking what your discs are doing"],
        ["Closed", "Another Windows user may be running it"],
        ["One moment", "This takes about a minute"],
        ["One moment", "Start it again to finish"],
        ["One moment", "lazymkv does the rest"],
        ["One moment", "Restart the PC to finish the update."],
        ["Intermission", "Waiting for your answers"],
        ["Intermission", "Waiting for a setting"],
    ] {
        assert!(shown.contains(&sign), "{sign:?}");
    }
}

/// SP-R24.
#[test]
fn a_new_state_is_said_once() {
    let said = |story: Story| story.page().said;
    let sixty_two = said(copied_to(0.62, EXPECTED));
    assert_eq!(sixty_two, "The Paper Lighthouse: Copying from the disc");
    assert_eq!(said(copied_to(0.63, EXPECTED)), sixty_two);
    assert_eq!(heard_of(&[&copied_to(0.62, EXPECTED), &copied_to(0.63, EXPECTED)]), [None]);
    let second = |state: State| {
        let job = job("kettles", Some(KETTLES), at(20, 8), state);
        quiet().disc(at(20, 6), Some("KETTLES"), job.clone()).job(job)
    };
    assert_ne!(said(second(State::Ripping)), sixty_two);
    // The sign says the same of both.
    let (first, second) = (in_state(State::Inspecting, false, |_| {}), second(State::Inspecting));
    assert_eq!(first.page().sign, second.page().sign);
    assert_eq!(said(first), "The Paper Lighthouse: The disc is out");
    assert_eq!(said(second), "Seven Quiet Kettles: The disc is out");
}

/// What is said of each page when it takes the place of the one before it.
fn heard(pages: &[Status]) -> Vec<Option<String>> {
    let mut last = String::new();
    let say = |two: &[Status]| {
        let said = news(&two[0], &two[1], &last);
        last = said.clone().unwrap_or(last.clone());
        said
    };
    pages.windows(2).map(say).collect()
}

/// The same of the pages of an app that is connected.
fn heard_of(stories: &[&Story]) -> Vec<Option<String>> {
    heard(&stories.iter().map(|story| story.page()).collect::<Vec<_>>())
}

fn said(text: &str) -> Option<String> {
    Some(text.into())
}

/// SP-E74: whoever only hears the page would else not learn of it while the sign tells of another disc.
#[test]
fn what_comes_to_wait_for_the_user_is_said_once() {
    let copying = copied_to(0.62, EXPECTED);
    let held = kettles(at(20, 18), State::NeedsReview { held: Held::DispositionGate });
    let comes = copying.clone().job(held.clone());
    let goes_on = comes.clone().copied(NOW, "lighthouse", 0.63);
    // Its text changes, then it goes, and then it comes once more. A line that stays the same is not said again.
    let other_text = goes_on.clone().job(JobSummary { sentence: Some("Another question.".into()), ..held.clone() });
    let goes = other_text.clone().job(kettles(at(20, 18), State::Remuxing));
    let comes_again = goes.clone().job(held);
    let first = said("Seven Quiet Kettles: Waiting for you");
    let once_more = said("Seven Quiet Kettles: Waiting for you ");
    let stories = [&copying, &comes, &goes_on, &other_text, &goes, &comes_again, &goes, &comes];
    assert_eq!(heard_of(&stories), [first.clone(), None, None, None, once_more, None, first]);
}

#[test]
fn all_that_comes_at_once_is_said_together() {
    let copying = copied_to(0.62, EXPECTED);
    let story = copying.clone().then(at(20, 18), |overview| {
        overview.problems = vec![SettingsProblem { key: "tv_root".into(), problem: "is not set".into() }];
        let label = Some("STATION_D2".into());
        overview.discs_waiting = vec![DiscWaiting { drive: F.into(), label, reason: "its folder is closed".into() }];
    });
    let both = "STATION_D2: Waiting for you. A setting: Waiting for you";
    assert_eq!(heard_of(&[&copying, &story]), [said(both)]);
    // The sign's own news come first. The copy is good, so the sign goes on to the next disc (SP-E72).
    let work = in_state(State::Verified, false, |_| {});
    let fails = work.clone().job(lighthouse(NOW, failed(FailureClass::Unknown, State::Verified)));
    let both = "Put a disc in: lazymkv does the rest. The Paper Lighthouse: Waiting for you";
    assert_eq!(heard_of(&[&work, &fails]), [said(both)]);
}

/// SP-E81: it is announced like every other entry, and once.
#[test]
fn a_new_question_is_said_once() {
    let copying = copied_to(0.62, EXPECTED);
    let asks = copying.clone().keeps(NOW, answered_before_the_extras());
    let goes_on = asks.clone().copied(NOW, "lighthouse", 0.63);
    assert_eq!(heard_of(&[&copying, &asks, &goes_on]), [said("What to keep: Waiting for you"), None]);
}

/// The engine can say several things before the window draws once.
#[test]
fn two_changes_between_two_drawings_are_both_said() {
    let copying = copied_to(0.62, EXPECTED);
    let mut checked = copying.clone();
    checked.picture.check_ended();
    let held = |story: &Story| story.clone().job(kettles(NOW, State::NeedsReview { held: Held::DispositionGate }));
    let mut page = Shown::new(copying.page());
    assert!(page.show(checked.page()));
    assert!(page.show(held(&checked).page()));
    page.draw();
    assert_eq!(page.said(), "Seven Quiet Kettles: Waiting for you. Last check: OK");

    // The other way round, with the sign as the third.
    let mut checked = held(&copying);
    checked.picture.check_ended();
    let out = checked.clone().job(lighthouse(NOW, State::Inspecting));
    let mut page = Shown::new(copying.page());
    for story in [&held(&copying), &checked, &out] {
        assert!(page.show(story.page()));
    }
    page.draw();
    let all = "The Paper Lighthouse: The disc is out. Seven Quiet Kettles: Waiting for you. Last check: OK";
    assert_eq!(page.said(), all);
}

/// The disc is on the page, and needs nobody any more.
#[test]
fn a_question_that_was_answered_before_a_drawing_is_not_said() {
    let copying = copied_to(0.62, EXPECTED);
    let asked = kettles(NOW, State::NeedsReview { held: Held::DispositionGate });
    let held = copying.clone().job(asked.clone());
    let answered = held.clone().job(JobSummary { answered: true, ..asked });
    let mut page = Shown::new(copying.page());
    assert!(page.show(held.page()) && page.show(answered.page()));
    page.draw();
    assert_eq!((entries(page.status()).len(), page.said()), (1, ""));
    // The answer could not be saved. Whoever only hears the page has not been told of the disc yet.
    assert!(page.show(held.page()));
    page.draw();
    assert_eq!(page.said(), "Seven Quiet Kettles: Waiting for you");
}

/// What came and went before the window drew was never there for anybody.
#[test]
fn only_what_a_drawing_changes_is_said() {
    let (copying, goes_on) = (copied_to(0.62, EXPECTED), copied_to(0.63, EXPECTED));
    let held = copying.clone().job(kettles(NOW, State::NeedsReview { held: Held::DispositionGate }));
    let mut page = Shown::new(copying.page());
    assert_eq!((page.status(), page.said()), (&copying.page(), ""));
    assert!(!page.show(copying.page()), "an equal page needs no drawing");
    assert_eq!((page.draw(), page.said()), (None, ""));

    assert!(page.show(held.page()));
    assert_eq!((page.status(), page.said()), (&held.page(), ""), "it is said when it is drawn");
    assert!(page.show(goes_on.page()));
    assert_eq!((page.draw(), page.said()), (Some(copying.page()), ""));

    // The line stays until there is something new, also when the window is drawn for another reason.
    let waits = "Seven Quiet Kettles: Waiting for you";
    assert!(page.show(held.page()));
    assert_eq!((page.draw(), page.said()), (Some(goes_on.page()), waits));
    assert_eq!((page.draw(), page.said()), (None, waits));
    // The same once more is heard only as another text.
    for (story, expected) in [(&copying, waits), (&held, "Seven Quiet Kettles: Waiting for you ")] {
        assert!(page.show(story.page()));
        page.draw();
        assert_eq!(page.said(), expected);
    }
}

#[test]
fn a_disc_that_is_new_on_the_sign_is_not_said_twice() {
    let copying = copied_to(0.62, EXPECTED);
    let broken = lighthouse(NOW, failed(FailureClass::Unknown, State::Ripping));
    let fails = copying.clone().job(broken.clone());
    // Then the drive does not let the disc go, which is an entry of its own.
    let stuck = fails.clone().notice(NOW, E, NotifyEvent::EjectFailed, Some(&broken), "Said.");
    let not_copied = said("The Paper Lighthouse: Could not be copied");
    let by_hand = said("The Paper Lighthouse: Take it out by hand");
    assert_eq!(heard_of(&[&copying, &fails, &stuck]), [not_copied, by_hand]);

    let reading = quiet().drive(at(20, 6), E, Reading, None);
    let harbour = filed("harbour", HARBOUR, None, at(16, 12));
    let before = reading.clone().notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&harbour), "Said.");
    let waits = reading.clone().then(at(20, 7), |overview| {
        overview.drives[0].state = Disc;
        let label = Some("STATION_D2".into());
        overview.discs_waiting = vec![DiscWaiting { drive: E.into(), label, reason: "its folder is closed".into() }];
    });
    let already = said("Winter at Tin Harbour: You already have this one. The disc comes out.");
    assert_eq!(heard_of(&[&reading, &before]), [already]);
    assert_eq!(heard_of(&[&reading, &waits]), [said("STATION_D2: Waiting for a setting")]);

    // Discs of one show: an entry has a longer title than the sign (SP-E52). The sign says the same of the last two.
    let disc = |id: &str, episodes: &str, updated, state: State| JobSummary {
        episodes: Some(format!("{STATION}, season 1, episodes {episodes}")),
        ..job(id, Some(STATION), updated, state)
    };
    let waits = || State::AwaitingShare { return_to: boxed(State::Remuxing) };
    let one = quiet().job(disc("one", "1 to 3", at(20, 1), State::NeedsReview { held: Held::DispositionGate }));
    let two = one.clone().job(disc("two", "4 to 6", at(20, 9), waits()));
    let three = two.clone().job(disc("three", "7 to 9", at(20, 12), waits()));
    assert_eq!(entries(&two.page())[1].title, "Marmalade Station, season 1, episodes 4 to 6");
    let expected = [
        said("Marmalade Station: Waiting for you"),
        said("Marmalade Station: Waiting for the network folder"),
        said("Marmalade Station, season 1, episodes 7 to 9: Waiting for you"),
    ];
    assert_eq!(heard_of(&[&quiet(), &one, &two, &three]), expected);
}

/// SP-E74: also while a disc has the card of the last check, and for a check of one row.
#[test]
fn a_check_that_ended_is_said() {
    let problem = |overview: &mut Overview| {
        overview.selftest.checks.retain(|check| check.name != "movies_root");
        overview.selftest.checks.push(check("movies_root", CheckCode::Missing, false));
    };
    let ended = |story: &Story| {
        let mut story = story.clone();
        story.picture.check_ended();
        story
    };
    for story in [quiet(), copied_to(0.62, EXPECTED)] {
        let well = ended(&story);
        let again = ended(&well);
        assert_eq!(heard_of(&[&story, &well, &again]), [said("Last check: OK"), said("Last check: OK ")]);
        // The rows come before the answer. An engine that looks by itself ends no check of the user.
        let found = again.clone().then(NOW, problem);
        let told = ended(&found);
        let expected = [said("Folder for movies: Waiting for you"), said("Last check: Problem")];
        assert_eq!(heard_of(&[&again, &found, &told]), expected);
        let both = "Folder for movies: Waiting for you. Last check: Problem";
        assert_eq!(heard_of(&[&again, &told]), [said(both)]);
    }
}

/// Whoever starts lazymkv reads the page. Else all that waits since yesterday would be read out.
#[test]
fn the_first_page_of_a_connection_says_only_the_sign() {
    let looking = page_of(&Link::Looking, &Picture::new());
    let held = kettles(at(20, 18), State::NeedsReview { held: Held::DispositionGate });
    let mut story = copied_to(0.62, EXPECTED).job(held);
    story.picture.check_ended();
    let copying = said("The Paper Lighthouse: Copying from the disc");
    let looks = said("lazymkv: Checking what your discs are doing");
    assert_eq!(heard(&[looking.clone(), story.page(), looking, story.page()]), [copying.clone(), looks, copying]);
}

#[test]
fn the_page_changes_only_when_something_visible_does() {
    assert_eq!(copied_to(0.621, EXPECTED).page(), copied_to(0.629, EXPECTED).page());
    assert_ne!(copied_to(0.62, EXPECTED).page(), copied_to(0.63, EXPECTED).page());
    let story = copied_to(0.62, EXPECTED);
    assert_eq!(story.page_at(NOW), story.page_at(NOW + 5));
}

/// The texts of `words.rs`, by the names of their constants.
fn words_of_the_app() -> BTreeMap<&'static str, String> {
    let source = include_str!("../words.rs");
    let constants = source.split("pub const ").skip(1);
    let read = |constant: &'static str| {
        let (name, rest) = constant.split_once(": &str").expect("a constant's type");
        let mut text = String::new();
        let mut letters = rest.split_once('"').expect("a constant's text").1.chars();
        while let Some(letter) = letters.next().filter(|letter| *letter != '"') {
            text.push(if letter == '\\' { letters.next().expect("a letter after \\") } else { letter });
        }
        (name, text)
    };
    constants.map(read).collect()
}

/// The app's sentences on the owner's page. One part of it has the engine's, which are not in the app's words.rs.
fn apps_sentences(page: &str) -> BTreeSet<&str> {
    let mut is_engines = false;
    let lines = page.lines().filter(|line| {
        if line.starts_with("## ") {
            is_engines = *line == "## What lazymkv says about a disc";
        }
        !is_engines
    });
    let cells = lines.filter_map(|line| line.strip_prefix("| ")?.split(" |").next());
    cells.filter(|cell| *cell != "Text").collect()
}

/// The owner reads the page and says yes to every sentence, so none may be missing on it, and none may stand there
/// that the app no longer says.
#[test]
fn every_sentence_is_on_the_owners_page() {
    // A checkout on Windows can have either line end.
    let page = include_str!("../../../../docs/phase5/app-status-words.md").replace("\r\n", "\n");
    let on_page = apps_sentences(&page);
    assert_eq!(apps_sentences(&page.replace('\n', "\r\n")), on_page);
    let words = words_of_the_app();
    assert!(words.len() > 100);
    assert_eq!(words["LINE_COPIED_BEFORE"], words::LINE_COPIED_BEFORE);
    let missing: Vec<_> = words.iter().filter(|(_, text)| !on_page.contains(text.as_str())).collect();
    assert!(missing.is_empty(), "not on the page: {missing:?}");
    let texts: BTreeSet<&str> = words.values().map(String::as_str).collect();
    let gone: Vec<_> = on_page.difference(&texts).collect();
    assert!(gone.is_empty(), "no longer in words.rs: {gone:?}");
}
