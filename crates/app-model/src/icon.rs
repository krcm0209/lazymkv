//! What the icon beside the clock shows and says (design part 10, SP-R27): its picture, its tooltip and the plain lines
//! of its menu. For weeks it is all that most users see, so it says only what the page says too: both are made from the
//! same functions of [`crate::status`].

use lazymkv_platform::tray::fit_units;
use lazymkv_platform::{TrayIcon, TrayView};

use crate::link::Link;
use crate::picture::Picture;
use crate::status::{glance, Glance, Told};
use crate::times::Clock;
use crate::words::{self, filled};

/// The room for a tooltip in Windows' own structure, without the NUL that ends it. Windows counts UTF-16 units.
const TOOLTIP_UNITS: usize = 127;
/// The room for a title in the menu, which gets as wide as its longest line.
const TITLE_IN_MENU_UNITS: usize = 60;

/// The icon for what the page shows of the same arguments ([`crate::status::status`]).
pub fn tray_view(link: &Link, picture: &Picture, clock: &dyn Clock, now_unix: u64) -> TrayView {
    let page = match link {
        Link::Live => glance(picture, clock, now_unix),
        Link::Looking => None,
        Link::Starting => return only(TrayIcon::Ready, words::TITLE_STARTING.into()),
        Link::Updating => return only(TrayIcon::Ready, words::TITLE_UPDATING.into()),
        Link::NotRunning { .. } | Link::DidNotStart { .. } | Link::Unreachable | Link::OtherVersion { .. } => {
            return cannot_work();
        }
    };
    // Between the connection and the first snapshot nothing is known yet.
    let Some(Glance { work, disc_out, needs_you, sign, set_up_open }) = page else {
        return only(TrayIcon::Ready, tooltip(&[row_of(&Told::of(words::NAME, words::LINE_LOOKING))]));
    };
    let icon = match (&needs_you, &work) {
        (Some(_), _) => TrayIcon::NeedsYou,
        (None, Some(_)) => TrayIcon::Working,
        // "Ready for a disc" would be untrue (SP-E90).
        (None, None) if set_up_open => return cannot_work(),
        (None, None) => TrayIcon::Ready,
    };
    let mut rows: Vec<Row> = work.iter().map(row_of).collect();
    rows.extend(needs_you.map(|title| Row { sentence: words::ICON_NEEDS_YOU.into(), title: in_one_line(&title) }));
    if rows.is_empty() {
        rows.extend(sign.iter().map(row_of));
    }
    let tooltip = if rows.is_empty() { words::ICON_READY.into() } else { tooltip(&rows) };
    let in_menu = |row: Row| row.with(&fit_units(&row.title, TITLE_IN_MENU_UNITS));
    let mut lines: Vec<String> = work.iter().map(row_of).map(in_menu).collect();
    lines.extend(disc_out.map(|time| filled(words::MENU_DISC_OUT, &[("time", &time)])));
    TrayView { icon, tooltip, lines }
}

/// An icon that tells of no disc.
fn only(icon: TrayIcon, tooltip: String) -> TrayView {
    TrayView { icon, tooltip, lines: Vec::new() }
}

fn cannot_work() -> TrayView {
    only(TrayIcon::CannotWork, words::ICON_CANNOT_WORK.into())
}

/// A row of the tooltip: a sentence with a place for the title, which alone is cut when the room is short.
struct Row {
    sentence: String,
    title: String,
}

impl Row {
    fn with(&self, title: &str) -> String {
        filled(&self.sentence, &[("title", title)])
    }
}

fn row_of(told: &Told) -> Row {
    Row { sentence: filled(words::NEW_STATE, &[("state", &told.state)]), title: in_one_line(&told.title) }
}

/// `title` without the line breaks and tabs that the name of a disc can have.
pub(crate) fn in_one_line(title: &str) -> String {
    title.replace(char::is_control, " ")
}

/// The rows as one text that Windows takes whole. What the sentences leave is for the titles: the short ones have what
/// they need, and the others get the same share of the rest.
fn tooltip(rows: &[Row]) -> String {
    let sentences: usize = rows.iter().map(|row| units(&row.with("")) + 1).sum();
    // The last row has no line break after it.
    let mut room = (TOOLTIP_UNITS + 1).saturating_sub(sentences);
    let mut by_length: Vec<usize> = (0..rows.len()).collect();
    by_length.sort_by_key(|&at| units(&rows[at].title));
    let mut said = vec![String::new(); rows.len()];
    for (done, at) in by_length.into_iter().enumerate() {
        let title = fit_units(&rows[at].title, room / (rows.len() - done));
        room -= units(&title);
        said[at] = rows[at].with(&title);
    }
    said.join("\n")
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use lazymkv_core::check_text::CheckCode;
    use lazymkv_core::ipc::DriveState::{Disc, Empty, Reading};
    use lazymkv_core::ipc::{DiscPlace, DiscWaiting, JobSummary, CANCELLED};
    use lazymkv_core::job::{FailureClass, Held, NotifyEvent, State};
    use lazymkv_core::keep::Key;
    use lazymkv_core::settings::SettingsProblem;
    use lazymkv_platform::TaskState;

    use super::*;
    use crate::samples::{
        all_well, answered_before_the_extras, at, check, failed, filed, first_try, in_the_other_drive, job, lighthouse,
        second_try, SampleClock, Story, Times, E, HARBOUR, KETTLES, LABEL, LIGHTHOUSE, NOW,
    };
    use crate::status::{Body, Status};

    const F: &str = "F:";
    const EXPECTED: Times = Times { disc_out: Some(at(20, 40)), in_library: Some(at(21, 5)) };

    /// An engine that has no job yet.
    fn quiet() -> Story {
        Story::begins(all_well(), Vec::new())
    }

    fn boxed(state: State) -> Box<State> {
        Box::new(state)
    }

    /// The disc of the lighthouse is copied, to `share` by now.
    fn copied_to(share: f64, times: Times) -> Story {
        copying(LIGHTHOUSE, share, times)
    }

    /// The same under another title.
    fn copying(title: &str, share: f64, times: Times) -> Story {
        let job = JobSummary { title: Some(title.into()), ..lighthouse(at(20, 8), State::Ripping) };
        let story = quiet().disc(at(20, 6), Some(LABEL), job.clone()).job_expected(job, times);
        story.copied(NOW, "lighthouse", share)
    }

    /// The disc of the lighthouse is out, and the work on its copy goes on.
    fn out(story: Story) -> Story {
        let story = story.job(lighthouse(at(20, 16), State::Ejected { after_copy: false }));
        story.drive(at(20, 16), E, Empty, None).job(lighthouse(at(20, 17), State::Inspecting))
    }

    /// Another job than the lighthouse's, without its disc.
    fn kettles(state: State) -> JobSummary {
        JobSummary { drive: F.into(), ..job("kettles", Some(KETTLES), at(19, 40), state) }
    }

    fn held() -> JobSummary {
        kettles(State::NeedsReview { held: Held::DispositionGate })
    }

    fn view(story: &Story) -> TrayView {
        tray_view(&Link::Live, &story.picture, &SampleClock, NOW)
    }

    fn away(link: &Link) -> TrayView {
        tray_view(link, &Picture::new(), &SampleClock, NOW)
    }

    fn shows(icon: TrayIcon, tooltip: &str) -> (TrayIcon, String) {
        (icon, tooltip.into())
    }

    fn told(view: TrayView) -> (TrayIcon, String) {
        (view.icon, view.tooltip)
    }

    /// The titles of the entries in "Waiting for you".
    fn entries(page: &Status) -> Vec<String> {
        let of_card = |body: &Body| match body {
            Body::Entries { entries, .. } => entries.iter().map(|entry| entry.title.clone()).collect(),
            _ => Vec::new(),
        };
        page.cards.iter().flat_map(|card| of_card(&card.body)).collect()
    }

    #[test]
    fn four_icons() {
        assert_eq!(told(view(&quiet().job(held()))), shows(TrayIcon::NeedsYou, "Needs you: Seven Quiet Kettles"));
        let working = copied_to(0.62, EXPECTED);
        assert_eq!(told(view(&working)), shows(TrayIcon::Working, "The Paper Lighthouse: 62%"));
        assert_eq!(told(view(&out(working))), shows(TrayIcon::Working, "The Paper Lighthouse: Take the disc out"));
        assert_eq!(told(view(&quiet())), shows(TrayIcon::Ready, "Ready for a disc"));

        assert_eq!(told(away(&Link::Starting)), shows(TrayIcon::Ready, "lazymkv is starting"));
        assert_eq!(told(away(&Link::Updating)), shows(TrayIcon::Ready, "lazymkv is being updated"));
        // Between the connection and what the engine says first nothing is known yet.
        for link in [Link::Looking, Link::Live] {
            let checking = "lazymkv: Checking what your discs are doing";
            assert_eq!(told(away(&link)), shows(TrayIcon::Ready, checking), "{link:?}");
        }
        for link in [
            Link::NotRunning { stopped: None, task: TaskState::Ready, reason: None },
            Link::DidNotStart { reason: None },
            Link::Unreachable,
            Link::OtherVersion { idle: true, asked: false, hopeless: false },
        ] {
            assert_eq!(told(away(&link)), shows(TrayIcon::CannotWork, "Cannot work: open to see why"), "{link:?}");
            assert_eq!(away(&link).lines, Vec::<String>::new());
        }
    }

    #[test]
    fn needs_you_wins_over_working() {
        let story = copied_to(0.62, EXPECTED).job(held());
        let both = "The Paper Lighthouse: 62%\nNeeds you: Seven Quiet Kettles";
        assert_eq!(told(view(&story)), shows(TrayIcon::NeedsYou, both));
        // Cannot work wins over both, whatever was known before.
        let lost = tray_view(&Link::Unreachable, &story.picture, &SampleClock, NOW);
        assert_eq!(told(lost), shows(TrayIcon::CannotWork, "Cannot work: open to see why"));
    }

    #[test]
    fn a_disc_in_work_says_how_far_it_is() {
        let tooltip = |story: &Story| {
            let view = view(story);
            assert_eq!(view.icon, TrayIcon::Working, "{}", view.tooltip);
            view.tooltip
        };
        assert_eq!(tooltip(&quiet().drive(at(20, 6), E, Reading, None)), "Your disc: Reading the disc");
        let read = quiet().disc(at(20, 6), Some(LABEL), lighthouse(at(20, 7), State::Detected));
        assert_eq!(tooltip(&read), "PAPER_LIGHTHOUSE: Reading the disc");
        let trouble = JobSummary { struggling: true, ..lighthouse(at(20, 7), State::Detected) };
        let note = "PAPER_LIGHTHOUSE: The drive has trouble with this disc. lazymkv keeps trying.";
        assert_eq!(tooltip(&read.job(trouble)), note);
        assert_eq!(tooltip(&copied_to(0.0, EXPECTED)), "The Paper Lighthouse: 0%");
        // The drive only opens now.
        let done = copied_to(0.99, EXPECTED).job(lighthouse(at(20, 16), State::RipVerified { after_copy: false }));
        assert_eq!(tooltip(&done), "The Paper Lighthouse: 100%");
        // The share stays while the drive has trouble.
        let trouble = JobSummary { struggling: true, ..lighthouse(at(20, 12), State::Ripping) };
        assert_eq!(tooltip(&copied_to(0.44, EXPECTED).job(trouble)), "The Paper Lighthouse: 44%");
        // An app that has not seen the end of the copy does not ask for the disc, and neither does its page.
        let in_work = Story::begins(all_well(), vec![lighthouse(at(18, 0), State::Remuxing)]);
        assert_eq!(tooltip(&in_work), "The Paper Lighthouse: lazymkv does the rest");
        // The next disc comes first, as on the sign.
        let next = out(copied_to(1.0, EXPECTED)).drive(at(20, 17), E, Reading, None);
        assert_eq!(tooltip(&next), "Your disc: Reading the disc");
    }

    /// What goes on by itself does not need the user: its disc and what it waits for are still told.
    #[test]
    fn a_disc_that_goes_on_by_itself_needs_nobody() {
        let waits = |state: fn(Box<State>) -> State| quiet().job(kettles(state(boxed(State::Remuxing))));
        for (story, tooltip) in [
            (waits(|to| State::AwaitingShare { return_to: to }), "Seven Quiet Kettles: Waiting for the network folder"),
            (waits(|to| State::AwaitingNetwork { return_to: to }), "Seven Quiet Kettles: Waiting for the internet"),
            (waits(|to| State::AwaitingLookup { return_to: to }), "Seven Quiet Kettles: Waiting for its name"),
            (quiet().in_line(at(20, 6), E, Some(LABEL)), "PAPER_LIGHTHOUSE: This disc waits for its turn"),
            (
                quiet().drive(at(20, 6), E, Disc, Some(LABEL)),
                "PAPER_LIGHTHOUSE: Nothing happens with this disc right now",
            ),
            // No disc waits for the new question (SP-E82).
            (quiet().keeps(at(20, 0), answered_before_the_extras()), "Ready for a disc"),
            // Java stops no disc (SP-R31).
            (
                quiet().then(at(20, 0), |overview| {
                    overview.selftest.checks = vec![check("java", CheckCode::NotFound, false)];
                }),
                "Ready for a disc",
            ),
        ] {
            assert_eq!(told(view(&story)), shows(TrayIcon::Ready, tooltip));
        }
    }

    #[test]
    fn a_disc_that_waits_for_somebody_needs_you() {
        let waits = |state: fn(Box<State>) -> State| quiet().job(kettles(state(boxed(State::Remuxing))));
        let in_drive = DiscWaiting { drive: E.into(), label: Some(LABEL.into()), reason: "a made-up reason".into() };
        let wrong = SettingsProblem { key: "staging_root".into(), problem: "a made-up reason".into() };
        let failed_copy = lighthouse(at(20, 10), failed(FailureClass::MediaReadError, State::Ripping));
        let stopped = JobSummary { message: Some(CANCELLED.into()), ..failed_copy.clone() };
        let mut no_answer = quiet();
        no_answer.overview.selftest.checks = vec![check("movies_root", CheckCode::NoAnswer, false)];
        for (story, title) in [
            (waits(|to| State::AwaitingSpace { return_to: to }), KETTLES),
            (waits(|to| State::AwaitingMakeMkv { return_to: to }), KETTLES),
            (waits(|to| State::AwaitingTool { return_to: to }), KETTLES),
            (quiet().job(held()), KETTLES),
            (quiet().job(kettles(failed(FailureClass::Unknown, State::Remuxing))), KETTLES),
            (copied_to(0.31, EXPECTED).job(failed_copy), LIGHTHOUSE),
            (copied_to(0.31, EXPECTED).job(stopped), LIGHTHOUSE),
            // It waits for its disc.
            (copied_to(0.31, EXPECTED).drive(NOW - 60, E, Empty, None), LIGHTHOUSE),
            (
                quiet().drive(at(20, 6), E, Disc, Some(LABEL)).then(at(20, 7), |overview| {
                    overview.keep_open = vec![Key::Cuts];
                    overview.discs_waiting = vec![in_drive];
                }),
                LABEL,
            ),
            (quiet().then(at(20, 7), |overview| overview.problems = vec![wrong]), "A setting"),
            (no_answer.then(at(20, 7), |_| ()), "Folder for movies"),
        ] {
            assert_eq!(told(view(&story)), shows(TrayIcon::NeedsYou, &format!("Needs you: {title}")));
            assert_eq!(entries(&story.page()), [title]);
        }
    }

    /// A job that was started again waits for its turn (SP-E68), and one whose disc is in line too (SP-E80).
    #[test]
    fn what_waits_for_its_turn_needs_nobody() {
        let failed = kettles(failed(FailureClass::Unknown, State::Remuxing));
        let mut story = copied_to(0.62, EXPECTED).job(failed);
        assert_eq!(view(&story).icon, TrayIcon::NeedsYou);
        story.picture.tries_again("kettles");
        assert_eq!(told(view(&story)), shows(TrayIcon::Working, "The Paper Lighthouse: 62%"));
        assert_eq!(entries(&story.page()), [KETTLES]);

        let gone = copied_to(0.62, EXPECTED).job(kettles(State::Ripping));
        assert_eq!(view(&gone).icon, TrayIcon::NeedsYou);
        let in_line = gone.place(at(20, 17), "kettles", Some(DiscPlace::InLine));
        assert_eq!(told(view(&in_line)), shows(TrayIcon::Working, "The Paper Lighthouse: 62%"));
    }

    /// SP-E85: its entry is still in the card, and says that it goes on.
    #[test]
    fn a_disc_that_was_answered_needs_nobody() {
        let answered = || JobSummary { answered: true, ..held() };
        let story = quiet().job(held()).job(answered());
        assert_eq!(told(view(&story)), shows(TrayIcon::Ready, "Ready for a disc"));
        assert_eq!(entries(&story.page()), [KETTLES]);
        let working = copied_to(0.62, EXPECTED).job(answered());
        assert_eq!(told(view(&working)), shows(TrayIcon::Working, "The Paper Lighthouse: 62%"));
        // Another disc still asks, whichever of the two came first.
        for minute in [30, 50] {
            let harbour = JobSummary { created_unix: at(19, minute), title: Some(HARBOUR.into()), ..held() };
            let both = quiet().job(answered()).job(JobSummary { id: "harbour".into(), ..harbour });
            assert_eq!(entries(&both.page()).len(), 2);
            assert_eq!(told(view(&both)), shows(TrayIcon::NeedsYou, "Needs you: Winter at Tin Harbour"));
        }
        // The answer could not be saved.
        assert_eq!(told(view(&story.job(held()))), shows(TrayIcon::NeedsYou, "Needs you: Seven Quiet Kettles"));
    }

    /// SP-E103: the disc is in the other drive, or in the library already. The entry of the first try stays.
    #[test]
    fn an_earlier_try_of_a_disc_needs_nobody() {
        let needs_you = shows(TrayIcon::NeedsYou, "Needs you: The Paper Lighthouse");
        assert_eq!(told(view(&first_try())), needs_you);
        let copied = in_the_other_drive().copied(NOW, "second", 0.62);
        assert_eq!(told(view(&copied)), shows(TrayIcon::Working, "The Paper Lighthouse: 62%"));
        let filed = copied.clone().job(second_try(at(20, 14), State::Filed)).drive(at(20, 14), F, Empty, None);
        assert_eq!(told(view(&filed)), shows(TrayIcon::Ready, "Ready for a disc"));
        assert_eq!(entries(&filed.page()), [LIGHTHOUSE]);
        // Also a few minutes after the first drive gave the disc back.
        let soon = copied.job(second_try(at(19, 9), State::Filed)).drive(at(19, 9), F, Empty, None);
        let soon = tray_view(&Link::Live, &soon.picture, &SampleClock, at(19, 10));
        assert_eq!(told(soon), shows(TrayIcon::Ready, "Ready for a disc"));
        assert_eq!(told(view(&filed.job(second_try(at(20, 15), State::Discarded)))), needs_you);
    }

    /// It has come out, and its movie is in the library. "Copy it again" is an offer, which the page has for as long as
    /// no other disc comes into that drive, so the icon does not call for it (SP-E91).
    #[test]
    fn a_disc_that_was_copied_before_needs_you_only_to_be_copied_again() {
        let harbour = filed("harbour", HARBOUR, None, at(16, 12));
        let story = Story::begins(all_well(), vec![harbour.clone()]).drive(at(20, 6), E, Reading, None);
        let said = "This disc was copied before, so it comes out again.";
        let story = story.notice(at(20, 7), E, NotifyEvent::AlreadyRipped, Some(&harbour), said);
        let mut story = story.drive(at(20, 8), E, Empty, None);
        let has_it = "Winter at Tin Harbour: You already have this one. The disc comes out.";
        assert_eq!(told(view(&story)), shows(TrayIcon::Ready, has_it));
        let later = tray_view(&Link::Live, &story.picture, &SampleClock, NOW + 3_600);
        assert_eq!(told(later), shows(TrayIcon::Ready, "Ready for a disc"));
        assert_eq!(entries(&story.page_at(NOW + 3_600)), [HARBOUR]);
        // Now it has to be put in once more.
        story.picture.copy_again_asked("harbour");
        assert_eq!(told(view(&story)), shows(TrayIcon::NeedsYou, "Needs you: Winter at Tin Harbour"));
    }

    /// It has to be taken out. After that there is nothing to do, and the icon would call for good.
    #[test]
    fn a_disc_that_is_not_copied_needs_you_while_it_is_in_its_drive() {
        let refused = NotifyEvent::Failed { class: FailureClass::Unknown };
        let photos = quiet().drive(at(20, 6), E, Reading, None);
        let photos = photos.notice(at(20, 7), E, refused, None, "This is no Blu-ray or DVD movie disc.");
        let photos = photos.drive(at(20, 7), E, Disc, Some("HOLIDAY_PHOTOS"));
        assert_eq!(told(view(&photos)), shows(TrayIcon::NeedsYou, "Needs you: HOLIDAY_PHOTOS"));
        let taken_out = photos.drive(at(20, 8), E, Empty, None);
        assert_eq!(entries(&taken_out.page()).len(), 1);
        assert_eq!(told(view(&taken_out)), shows(TrayIcon::Ready, "This disc: lazymkv does not copy this disc"));
        let later = tray_view(&Link::Live, &taken_out.picture, &SampleClock, NOW + 3_600);
        assert_eq!(told(later), shows(TrayIcon::Ready, "Ready for a disc"));
    }

    /// The drive did not let it go, while the work on its copy goes on. "lazymkv does the rest" would be untrue then.
    #[test]
    fn a_disc_that_is_in_work_and_needs_you_has_one_line() {
        let job = lighthouse(at(20, 16), State::Inspecting);
        let story = copied_to(1.0, EXPECTED).job(job.clone());
        let story = story.notice(at(20, 16), E, NotifyEvent::EjectFailed, Some(&job), "Take it out by hand.");
        assert_eq!(told(view(&story)), shows(TrayIcon::NeedsYou, "Needs you: The Paper Lighthouse"));
        assert_eq!(view(&story).lines, Vec::<String>::new());

        // While something else has waited longer, that is what needs you, and the first line tells of this disc.
        let by_hand = "The Paper Lighthouse: The drive did not let it go";
        let both = format!("{by_hand}\nNeeds you: Seven Quiet Kettles");
        let story = story.job(held());
        assert_eq!(entries(&story.page()), [KETTLES, LIGHTHOUSE]);
        assert_eq!(told(view(&story)), shows(TrayIcon::NeedsYou, &both));
        assert_eq!(view(&story).lines, [by_hand]);
        // Also while the sign tells of a newer disc.
        let refused = NotifyEvent::Failed { class: FailureClass::Unknown };
        let story = story.drive(at(20, 17), F, Reading, None);
        let story = story.notice(at(20, 17), F, refused, None, "This is no Blu-ray or DVD movie disc.");
        assert_eq!(story.page().sign.line, "lazymkv does not copy this disc");
        assert_eq!(told(view(&story)), shows(TrayIcon::NeedsYou, &both));
        assert_eq!(view(&story).lines, [by_hand]);
    }

    /// "Needs you" names the first entry of the card that is for a person, with the words the card has for it.
    #[test]
    fn needs_you_names_the_first_that_waits_for_a_person() {
        let by_itself = State::AwaitingShare { return_to: boxed(State::Remuxing) };
        let story = quiet().job(held()).job(job("harbour", Some(HARBOUR), at(19, 20), by_itself));
        assert_eq!(entries(&story.page()), [HARBOUR, KETTLES]);
        assert_eq!(view(&story).tooltip, "Needs you: Seven Quiet Kettles");

        // Two discs of one show are told apart (SP-E52).
        let of_show = |id: &str, minute, episodes: &str| JobSummary {
            episodes: Some(episodes.into()),
            ..job(id, Some("Marmalade Station"), at(19, minute), State::NeedsReview { held: Held::DispositionGate })
        };
        let first = "Marmalade Station (2019), season 1, episodes 1 to 3";
        let second = "Marmalade Station (2019), season 1, episodes 4 to 6";
        let story = quiet().job(of_show("one", 10, first)).job(of_show("two", 20, second));
        assert_eq!(entries(&story.page()), [first, second]);
        assert_eq!(view(&story).tooltip, format!("Needs you: {first}"));
    }

    /// No disc starts before the set-up is finished, so "Ready for a disc" would be untrue.
    #[test]
    fn an_open_set_up_is_not_ready() {
        let open = |story: Story| story.then(at(20, 7), |overview| overview.settings.setup_done = None);
        let cannot = shows(TrayIcon::CannotWork, "Cannot work: open to see why");
        assert_eq!(told(view(&open(quiet()))), cannot);
        assert_eq!(told(view(&open(quiet().drive(at(20, 6), E, Disc, Some(LABEL))))), cannot);
        // What the page can tell more of comes first.
        assert_eq!(view(&open(quiet().job(held()))).tooltip, "Needs you: Seven Quiet Kettles");
        assert_eq!(view(&open(copied_to(0.62, EXPECTED))).tooltip, "The Paper Lighthouse: 62%");
    }

    #[test]
    fn a_long_title_leaves_room_for_the_share() {
        let long = "a".repeat(200);
        let tooltip = view(&copying(&long, 0.62, EXPECTED)).tooltip;
        assert_eq!(tooltip, format!("{}…: 62%", "a".repeat(127 - 6)));
        assert_eq!(units(&tooltip), 127);

        // Two long titles share the room, and a short one leaves the other what it does not need.
        let held_as = |title: &str| JobSummary { title: Some(title.into()), ..held() };
        let both = view(&copying(&long, 0.62, EXPECTED).job(held_as(&"b".repeat(200)))).tooltip;
        assert_eq!(both, format!("{}…: 62%\nNeeds you: {}…", "a".repeat(54), "b".repeat(54)));
        assert_eq!(units(&both), 127);
        for (first, second) in [(long.as_str(), KETTLES), (LIGHTHOUSE, long.as_str())] {
            let tooltip = view(&copying(first, 0.62, EXPECTED).job(held_as(second))).tooltip;
            assert_eq!(units(&tooltip), 127, "{tooltip}");
            let short = if first == long { second } else { first };
            assert!(tooltip.contains(short) && tooltip.contains(": 62%\nNeeds you: "), "{tooltip}");
        }
    }

    /// Windows counts UTF-16 units, and some letters have two of them.
    #[test]
    fn no_letter_is_cut_in_two() {
        for title in ["𝄞".repeat(100), format!("a{}", "𝄞".repeat(100)), "月".repeat(200)] {
            let view = view(&copying(&title, 0.62, EXPECTED));
            assert!(units(&view.tooltip) <= 127 && units(&view.tooltip) >= 126, "{}", view.tooltip);
            for text in [&view.tooltip, &view.lines[0]] {
                let cut = text.strip_suffix("…: 62%").expect("a cut title before the share");
                assert!(title.starts_with(cut) && !cut.is_empty(), "{text}");
            }
        }
    }

    /// The menu doubles the sign itself (`platform::tray`), and a title is never more than a line.
    #[test]
    fn a_title_goes_into_the_icon_as_it_is() {
        let view = |title: &str| view(&copying(title, 0.62, EXPECTED));
        assert_eq!(view("Salt & Pepper").tooltip, "Salt & Pepper: 62%");
        assert_eq!(view("Salt & Pepper").lines[0], "Salt & Pepper: 62%");
        assert_eq!(view("{state} {title}").tooltip, "{state} {title}: 62%");
        assert_eq!(view("Two\nlines\tof it").tooltip, "Two lines of it: 62%");
        assert_eq!(view("Two\nlines\tof it").lines[0], "Two lines of it: 62%");
        // A job without a title goes by the name of its disc.
        assert_eq!(view(" ").tooltip, "PAPER_LIGHTHOUSE: 62%");
    }

    #[test]
    fn the_menu_has_the_disc_and_its_time() {
        let lines = |story: &Story| view(story).lines;
        let time = "Disc comes out at about 8:40 PM";
        assert_eq!(lines(&copied_to(0.62, EXPECTED)), ["The Paper Lighthouse: 62%", time]);
        assert_eq!(lines(&copied_to(0.62, EXPECTED).job(held())), ["The Paper Lighthouse: 62%", time]);
        assert_eq!(lines(&copied_to(0.62, Times::default())), ["The Paper Lighthouse: 62%"]);
        // A time that is over is none (SP-E58), and so is one that Windows gives no text for (SP-E9).
        let over = Times { disc_out: Some(NOW - 300), in_library: None };
        assert_eq!(lines(&copied_to(0.62, over)), ["The Paper Lighthouse: 62%"]);
        let no_clock = tray_view(&Link::Live, &copied_to(0.62, EXPECTED).picture, &crate::status::NoTime, NOW);
        assert_eq!(no_clock.lines, ["The Paper Lighthouse: 62%"]);
        // Nobody can tell the time while the drive has trouble, so the page has none then.
        let trouble = JobSummary { struggling: true, ..lighthouse(at(20, 12), State::Ripping) };
        assert_eq!(lines(&copied_to(0.44, EXPECTED).job_expected(trouble, EXPECTED)), ["The Paper Lighthouse: 44%"]);
        assert_eq!(lines(&out(copied_to(1.0, EXPECTED))), ["The Paper Lighthouse: Take the disc out"]);
        assert_eq!(lines(&quiet()), Vec::<String>::new());
        // A menu is as wide as its longest line.
        let long = lines(&copying(&"a".repeat(200), 0.62, EXPECTED));
        assert_eq!(long, [format!("{}…: 62%", "a".repeat(59)), time.into()]);
    }

    #[test]
    fn nothing_changes_inside_a_percent() {
        let at_share = |share| view(&copied_to(share, EXPECTED));
        assert_eq!(at_share(0.6201), at_share(0.6299));
        assert_ne!(at_share(0.6299), at_share(0.6301));
        for (share, percent) in [(0.29, "29%"), (0.62, "62%"), (0.999, "99%")] {
            let story = copied_to(share, EXPECTED);
            assert_eq!(view(&story).tooltip, format!("The Paper Lighthouse: {percent}"));
            assert_eq!(story.page().digits.large, percent);
        }
    }
}
