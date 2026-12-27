//! What the score counts (PU-7, design 16.1): how many discs were filed without a question, after one and after a
//! failure, and why lazymkv asked. A disc is one fingerprint, whatever number of jobs it took. `story` reads one job's
//! history (LF-R16: at the time of asking, never replayed into a state) and `score` counts the discs of many jobs
//! (LF-R17 to R19). Pure: the engine reads the files and says which jobs are for the library folders set now.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use crate::job::{Action, Event, NotifyEvent, State};
use crate::record::Transition;
use crate::review::ReviewReason;

/// What one job's history says. `asked`, `failed` and `reasons` are from before its first Filed, or from the whole
/// history when it was never filed. Def: LF-T7. Use: LF-T8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Story {
    /// The job was in NeedsReview.
    pub asked: bool,
    /// The job was in Failed.
    pub failed: bool,
    /// The reasons of its `needs_review` notifications, each once, in the table's order (LF-R18).
    pub reasons: Vec<ReviewReason>,
    /// When it was first filed, in Unix seconds; None when it never was.
    pub filed_unix: Option<u64>,
    /// A Re-finalise was accepted after the first Filed (LF-R19).
    pub corrected: bool,
}

/// The story of a job now in `state`. None is a gap (LF-R16): there are no lines, a line's `old` is not the `new` of
/// the line before it (the first line has none), or the last line does not end in `state`. Def: LF-T7. Use: LF-T8.
pub fn story(lines: &[Transition], state: &State) -> Option<Story> {
    let mut reached = None;
    for line in lines {
        if line.old.as_ref() != reached {
            return None;
        }
        reached = Some(&line.new);
    }
    if reached != Some(state) {
        return None;
    }
    let first_filed = lines.iter().position(|line| line.new == State::Filed);
    let (before, after) = lines.split_at(first_filed.unwrap_or(lines.len()));
    let reasons: BTreeSet<ReviewReason> = before
        .iter()
        .flat_map(|line| &line.actions)
        .filter_map(|action| match action {
            Action::Notify { event: NotifyEvent::NeedsReview { reasons } } => Some(reasons),
            _ => None,
        })
        .flatten()
        .copied()
        .collect();
    Some(Story {
        asked: before.iter().any(|line| matches!(line.new, State::NeedsReview { .. })),
        failed: before.iter().any(|line| matches!(line.new, State::Failed { .. })),
        reasons: reasons.into_iter().collect(),
        filed_unix: after.first().map(|line| line.time_unix),
        corrected: after.iter().any(|line| matches!(line.event, Some(Event::ReFinalise { .. }))),
    })
}

/// One job as the score takes it. Def: LF-T7. Use: LF-T8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoreJob {
    /// The disc's fingerprint: jobs with the same one are one disc.
    pub fingerprint: String,
    /// The job's number among its disc's jobs, the last part of its ID.
    pub number: u32,
    /// The job's state now.
    pub state: State,
    /// The job is for the library folders set now (LF-R20).
    pub here: bool,
    /// Its history's story; None is a gap.
    pub story: Option<Story>,
}

/// One row of filed discs. Def: LF-T7. Use: LF-T8.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Row {
    /// The discs in the row.
    pub discs: u32,
    /// Those corrected later.
    pub corrected: u32,
    /// Those ripped again: a later job than the one that filed them filed too.
    pub ripped_again: u32,
}

/// The counts. Every disc is in exactly one of the three rows, `waiting`, `failed`, `at_work`, `discarded`, `gaps` or
/// `elsewhere`. Counts and reasons only, no title (LF-R21). Def: LF-T7. Use: LF-T8.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Score {
    /// The earliest filing among the filed discs counted in the rows, in Unix seconds; None when there is none.
    pub since_unix: Option<u64>,
    /// Filed discs that neither asked nor failed before their first filing.
    pub without_question: Row,
    /// Filed discs that asked before their first filing.
    pub after_question: Row,
    /// Filed discs that failed, and never asked, before their first filing.
    pub after_failure: Row,
    /// How many discs, filed or not, asked for each reason: most first, then the table's order.
    pub reasons: Vec<(ReviewReason, u32)>,
    /// Discs never filed whose last job waits for the owner's answer.
    pub waiting: u32,
    /// Discs never filed whose last job failed.
    pub failed: u32,
    /// Discs never filed whose last job is neither held, failed nor discarded.
    pub at_work: u32,
    /// Discs never filed whose last job was discarded.
    pub discarded: u32,
    /// Discs with a job whose history has a gap.
    pub gaps: u32,
    /// Discs whose first job was for other library folders.
    pub elsewhere: u32,
}

/// The counts over `jobs`, in any order. A disc first ripped for other library folders is only `elsewhere`; after that,
/// one with a gap in any job is only `gaps`. A filed disc's row and reasons are from what happened in its jobs, by
/// number, up to the first filing of the first job that filed (LF-R17); a disc never filed counts by its last job's
/// state. Def: LF-T7. Use: LF-T8.
pub fn score(jobs: &[ScoreJob]) -> Score {
    let mut discs: BTreeMap<&str, Vec<&ScoreJob>> = BTreeMap::new();
    for job in jobs {
        discs.entry(&job.fingerprint).or_default().push(job);
    }
    let mut score = Score::default();
    let mut reasons: BTreeMap<ReviewReason, u32> = BTreeMap::new();
    for mut disc in discs.into_values() {
        disc.sort_by_key(|job| job.number);
        score.count(&disc, &mut reasons);
    }
    score.reasons = reasons.into_iter().collect();
    // Stable, so reasons with equal counts stay in the table's order.
    score.reasons.sort_by_key(|&(_, discs)| Reverse(discs));
    score
}

impl Score {
    /// Counts one disc, given its jobs by number (never none), and adds the reasons it asked for to `reasons`.
    fn count(&mut self, disc: &[&ScoreJob], reasons: &mut BTreeMap<ReviewReason, u32>) {
        if !disc[0].here {
            self.elsewhere += 1;
            return;
        }
        let Some(stories) = disc.iter().map(|job| job.story.as_ref()).collect::<Option<Vec<&Story>>>() else {
            self.gaps += 1;
            return;
        };
        let filing = stories.iter().position(|story| story.filed_unix.is_some());
        // The jobs up to the one that filed the disc: its story already ends at its first Filed.
        let until_filed = &stories[..filing.map_or(stories.len(), |index| index + 1)];
        let asked_for: BTreeSet<ReviewReason> =
            until_filed.iter().flat_map(|story| story.reasons.iter().copied()).collect();
        for reason in asked_for {
            *reasons.entry(reason).or_default() += 1;
        }
        let Some(filing) = filing else {
            let count = match disc[disc.len() - 1].state {
                State::NeedsReview { .. } => &mut self.waiting,
                State::Failed { .. } => &mut self.failed,
                State::Discarded => &mut self.discarded,
                _ => &mut self.at_work,
            };
            *count += 1;
            return;
        };
        let row = if until_filed.iter().any(|story| story.asked) {
            &mut self.after_question
        } else if until_filed.iter().any(|story| story.failed) {
            &mut self.after_failure
        } else {
            &mut self.without_question
        };
        row.discs += 1;
        row.corrected += u32::from(stories.iter().any(|story| story.corrected));
        row.ripped_again += u32::from(stories[filing + 1..].iter().any(|story| story.filed_unix.is_some()));
        // A later job can have filed before the first one did, so the earliest time is taken over all of them.
        let first_filed = stories.iter().filter_map(|story| story.filed_unix).min();
        self.since_unix = self.since_unix.into_iter().chain(first_filed).min();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision::Disposition;
    use crate::job::{new_job, reduce, Failure, FailureClass};
    use crate::plan::Mode;
    use crate::remembered::Overrides;
    use crate::review::ReviewReason::*;

    /// The lines the engine writes for a new job fed `events`, a second apart from `start`, and the job's state after.
    fn history(start: u64, events: &[Event]) -> (Vec<Transition>, State) {
        let (mut state, actions) = new_job();
        let mut lines = vec![Transition { time_unix: start, event: None, old: None, new: state.clone(), actions }];
        for (time_unix, event) in (start + 1..).zip(events) {
            let (new, actions) = reduce(&state, event).expect("the event list follows the reducer table");
            let old = Some(state);
            lines.push(Transition { time_unix, event: Some(event.clone()), old, new: new.clone(), actions });
            state = new;
        }
        (lines, state)
    }

    fn story_of(events: &[Event]) -> Story {
        let (lines, state) = history(100, events);
        story(&lines, &state).expect("a whole history")
    }

    /// A job that is here, with its story, its first line at `start`.
    fn job_at(fingerprint: &str, number: u32, start: u64, events: &[Event]) -> ScoreJob {
        let (lines, state) = history(start, events);
        let story = story(&lines, &state);
        ScoreJob { fingerprint: fingerprint.to_string(), number, state, here: true, story }
    }

    fn job(fingerprint: &str, number: u32, events: &[Event]) -> ScoreJob {
        job_at(fingerprint, number, 1000 * u64::from(number), events)
    }

    fn row(discs: u32, corrected: u32, ripped_again: u32) -> Row {
        Row { discs, corrected, ripped_again }
    }

    /// Up to the Direct rip.
    fn ripping() -> Vec<Event> {
        vec![Event::FingerprintDone, Event::ScanDone, Event::PlanDone { mode: Mode::Direct }, Event::SpaceOk]
    }

    /// Up to the decision.
    fn inspecting() -> Vec<Event> {
        let mut events = ripping();
        events.extend([
            Event::TitleRipped,
            Event::TitleVerified { last: true },
            Event::Ejected,
            Event::FilePhaseSlot,
            Event::ProbeDone,
        ]);
        events
    }

    fn decided(reasons: &[ReviewReason]) -> Event {
        let disposition = if reasons.is_empty() { Disposition::AutoFile } else { Disposition::NeedsReview };
        Event::DecisionDone { disposition, reasons: reasons.to_vec(), has_path: true }
    }

    fn approved(reasons: &[ReviewReason]) -> Event {
        Event::ReviewApproved { overrides: Overrides::default(), approved_reasons: reasons.to_vec() }
    }

    fn re_finalise() -> Event {
        Event::ReFinalise { approved_reasons: Vec::new() }
    }

    fn failed(class: FailureClass) -> Event {
        Event::TitleRipFailed { failure: Failure { class, output: None } }
    }

    /// From a decided job to Filed.
    fn finishing() -> Vec<Event> {
        vec![Event::SpaceOk, Event::RemuxDone, Event::FileVerified, Event::FileDone]
    }

    fn joined(parts: &[&[Event]]) -> Vec<Event> {
        parts.concat()
    }

    fn at_once() -> Vec<Event> {
        joined(&[&inspecting(), &[decided(&[])], &finishing()])
    }

    fn held(reasons: &[ReviewReason]) -> Vec<Event> {
        joined(&[&inspecting(), &[decided(reasons)]])
    }

    fn held_then_filed(reasons: &[ReviewReason]) -> Vec<Event> {
        joined(&[&held(reasons), &[approved(reasons), decided(reasons)], &finishing()])
    }

    #[test]
    fn a_disc_filed_at_once_is_without_a_question() {
        let told = story_of(&at_once());
        assert!(!told.asked && !told.failed && !told.corrected);
        assert!(told.reasons.is_empty());
        assert_eq!(told.filed_unix, Some(100 + at_once().len() as u64));
        let counted = score(&[job_at("a", 1, 100, &at_once())]);
        assert_eq!(counted.without_question, row(1, 0, 0));
        assert_eq!(counted.after_question, Row::default());
        assert_eq!(counted.after_failure, Row::default());
        assert!(counted.reasons.is_empty());
        assert_eq!(counted.since_unix, told.filed_unix);
    }

    #[test]
    fn a_disc_held_once_counts_each_of_its_reasons() {
        let counted = score(&[job("a", 1, &held_then_filed(&[CopyHashErrors, SubtitleAmbiguous]))]);
        assert_eq!(counted.after_question, row(1, 0, 0));
        assert_eq!(counted.without_question, Row::default());
        assert_eq!(counted.reasons, vec![(SubtitleAmbiguous, 1), (CopyHashErrors, 1)]);
    }

    #[test]
    fn a_disc_held_twice_for_one_reason_counts_it_once() {
        // The decision made again has no final path, which holds the job a second time.
        let again = Event::DecisionDone {
            disposition: Disposition::NeedsReview,
            reasons: vec![SubtitleAmbiguous],
            has_path: false,
        };
        let events = joined(&[
            &held(&[SubtitleAmbiguous]),
            &[approved(&[SubtitleAmbiguous]), again, approved(&[SubtitleAmbiguous]), decided(&[SubtitleAmbiguous])],
            &finishing(),
        ]);
        let counted = score(&[job("a", 1, &events)]);
        assert_eq!(counted.after_question, row(1, 0, 0));
        assert_eq!(counted.reasons, vec![(SubtitleAmbiguous, 1)]);
    }

    #[test]
    fn a_disc_held_after_the_copy_is_after_a_question() {
        let events = joined(&[
            &[
                Event::FingerprintDone,
                Event::ScanDone,
                Event::PlanDone { mode: Mode::Copy },
                Event::SpaceOk,
                Event::CopyDone { scan_listed_titles: true, hash_errors: false },
                Event::Ejected,
                Event::HoldForReview { reasons: vec![TitleAmbiguous] },
                approved(&[TitleAmbiguous]),
                Event::SpaceOk,
                Event::TitleExtracted,
                Event::TitleVerified { last: true },
                Event::ProbeDone,
                decided(&[]),
            ],
            &finishing(),
        ]);
        let counted = score(&[job("a", 1, &events)]);
        assert_eq!(counted.after_question, row(1, 0, 0));
        assert_eq!(counted.reasons, vec![(TitleAmbiguous, 1)]);
    }

    #[test]
    fn a_disc_that_failed_and_was_retried_is_after_a_failure() {
        let events = joined(&[
            &ripping(),
            &[failed(FailureClass::Unknown), Event::Retry],
            &at_once()[ripping().len()..],
        ]);
        let told = story_of(&events);
        assert!(told.failed && !told.asked);
        let counted = score(&[job("a", 1, &events)]);
        assert_eq!(counted.after_failure, row(1, 0, 0));
        assert_eq!(counted.without_question, Row::default());
    }

    #[test]
    fn a_disc_held_and_retried_is_after_a_question() {
        let remux_failed = Event::RemuxFailed { failure: Failure { class: FailureClass::Unknown, output: None } };
        let events = joined(&[
            &held(&[SubtitleAmbiguous]),
            &[approved(&[SubtitleAmbiguous]), decided(&[]), Event::SpaceOk, remux_failed, Event::Retry],
            // Retry of a failed remux remuxes again, with no space check.
            &finishing()[1..],
        ]);
        let told = story_of(&events);
        assert!(told.failed && told.asked);
        assert_eq!(score(&[job("a", 1, &events)]).after_question, row(1, 0, 0));
    }

    #[test]
    fn a_disc_put_in_again_after_a_failure_is_not_without_a_question() {
        let same_job = joined(&[
            &ripping(),
            &[failed(FailureClass::MediaReadError), Event::MediaArrived],
            &at_once()[ripping().len()..],
        ]);
        let first = joined(&[&ripping(), &[failed(FailureClass::Unknown)]]);
        let counted = score(&[job("a", 1, &same_job), job("b", 1, &first), job("b", 2, &at_once())]);
        assert_eq!(counted.after_failure, row(2, 0, 0));
        assert_eq!(counted.without_question, Row::default());
        assert_eq!(counted.failed, 0);
    }

    #[test]
    fn a_disc_answered_and_discarded_before_is_after_a_question() {
        let first = joined(&[&held(&[IdentityUnknown]), &[Event::ReviewDiscarded]]);
        let counted = score(&[job("a", 2, &at_once()), job("a", 1, &first)]);
        assert_eq!(counted.after_question, row(1, 0, 0));
        assert_eq!(counted.without_question, Row::default());
        assert_eq!(counted.reasons, vec![(IdentityUnknown, 1)]);
        assert_eq!(counted.discarded, 0);
    }

    /// Filed, then re-finalised, held, approved and Filed again.
    fn corrected_once() -> Vec<Event> {
        joined(&[
            &at_once(),
            &[re_finalise(), decided(&[SubtitleAmbiguous]), approved(&[SubtitleAmbiguous]), decided(&[])],
            &finishing(),
        ])
    }

    #[test]
    fn a_correction_keeps_the_disc_in_its_row() {
        let told = story_of(&corrected_once());
        assert!(told.corrected && !told.asked && told.reasons.is_empty());
        assert_eq!(told.filed_unix, story_of(&at_once()).filed_unix);
        let counted = score(&[job("a", 1, &corrected_once())]);
        assert_eq!(counted.without_question, row(1, 1, 0));
        assert_eq!(counted.after_question, Row::default());
        assert!(counted.reasons.is_empty());
    }

    #[test]
    fn two_corrections_of_one_disc_are_one_corrected_disc() {
        let events = joined(&[&corrected_once(), &[re_finalise(), decided(&[])], &finishing()]);
        assert_eq!(score(&[job("a", 1, &events)]).without_question, row(1, 1, 0));
    }

    #[test]
    fn a_correction_that_fails_or_waits_still_counts() {
        let failure = Failure { class: FailureClass::Unknown, output: None };
        let fails = joined(&[&at_once(), &[re_finalise(), Event::DecisionFailed { failure }]]);
        let waits = joined(&[&at_once(), &[re_finalise(), Event::ShareLost]]);
        let holds = joined(&[&at_once(), &[re_finalise(), decided(&[SubtitleAmbiguous])]]);
        let counted = score(&[job("a", 1, &fails), job("b", 1, &waits), job("c", 1, &holds)]);
        assert_eq!(counted.without_question, row(3, 3, 0));
        assert_eq!((counted.failed, counted.waiting, counted.at_work), (0, 0, 0));
    }

    #[test]
    fn an_automatic_wait_and_return_is_no_question() {
        let events =
            joined(&[&ripping(), &[Event::ShareLost, Event::ShareBack], &at_once()[ripping().len()..]]);
        assert_eq!(score(&[job("a", 1, &events)]).without_question, row(1, 0, 0));
    }

    #[test]
    fn a_history_with_a_line_missing_or_not_ending_in_the_state_is_a_gap() {
        let (lines, state) = history(100, &at_once());
        assert!(story(&lines, &state).is_some());
        let mut middle = lines.clone();
        middle.remove(3);
        assert_eq!(story(&middle, &state), None);
        assert_eq!(story(&lines[1..], &state), None, "the first line");
        assert_eq!(story(&lines[..lines.len() - 1], &state), None, "the last line");
        assert_eq!(story(&[], &State::Detected), None, "no line at all");
    }

    #[test]
    fn one_job_with_a_gap_makes_its_disc_a_gap() {
        let mut second = job("a", 2, &at_once());
        second.story = None;
        let counted = score(&[job("a", 1, &held_then_filed(&[CopyHashErrors])), second]);
        assert_eq!(counted.gaps, 1);
        assert_eq!(counted.after_question, Row::default());
        assert!(counted.reasons.is_empty());
        assert_eq!(counted.since_unix, None);
    }

    #[test]
    fn two_filed_jobs_of_one_disc_are_one_disc_in_the_first_ones_row() {
        let second = held_then_filed(&[CopyHashErrors]);
        let counted = score(&[job("a", 2, &second), job("a", 1, &at_once())]);
        assert_eq!(counted.without_question, row(1, 0, 1));
        assert_eq!(counted.after_question, Row::default());
        assert!(counted.reasons.is_empty(), "asked only after the first filing");
    }

    #[test]
    fn a_correction_of_a_later_job_counts_for_its_disc() {
        let counted = score(&[job("a", 1, &at_once()), job("a", 2, &corrected_once())]);
        assert_eq!(counted.without_question, row(1, 1, 1));
    }

    #[test]
    fn a_disc_first_ripped_elsewhere_counts_there_alone() {
        let mut first = job("a", 1, &held(&[CopyHashErrors]));
        first.here = false;
        first.story = None;
        let counted = score(&[job("a", 2, &held_then_filed(&[CopyHashErrors])), first]);
        assert_eq!(counted, Score { elsewhere: 1, ..Score::default() });
    }

    #[test]
    fn a_later_job_elsewhere_does_not_move_its_disc() {
        let mut second = job("a", 2, &at_once());
        second.here = false;
        let counted = score(&[job("a", 1, &at_once()), second]);
        assert_eq!(counted.without_question, row(1, 0, 1));
        assert_eq!(counted.elsewhere, 0);
    }

    #[test]
    fn the_reasons_come_most_first_and_then_in_the_tables_order() {
        let counted = score(&[
            job("a", 1, &held(&[CopyHashErrors, ReadErrors])),
            job("b", 1, &held(&[ReadErrors])),
            job("c", 1, &held(&[IdentityUnknown])),
        ]);
        assert_eq!(counted.reasons, vec![(ReadErrors, 2), (IdentityUnknown, 1), (CopyHashErrors, 1)]);
    }

    #[test]
    fn since_is_the_earliest_first_filing_of_the_counted_discs() {
        let mut elsewhere = job_at("c", 1, 10, &at_once());
        elsewhere.here = false;
        let jobs = [job_at("a", 1, 900, &at_once()), job_at("b", 1, 500, &at_once()), elsewhere];
        assert_eq!(score(&jobs).since_unix, Some(500 + at_once().len() as u64));
    }

    #[test]
    fn every_disc_is_counted_once_and_the_counts_add_up() {
        let mut gap = job("gap", 1, &at_once());
        gap.story = None;
        let mut elsewhere_and_gap = job("elsewhere", 1, &at_once());
        elsewhere_and_gap.here = false;
        elsewhere_and_gap.story = None;
        let discarded = joined(&[&held(&[CopyHashErrors]), &[Event::ReviewDiscarded]]);
        let jobs = [
            job("without", 1, &at_once()),
            job("question", 1, &held_then_filed(&[CopyHashErrors])),
            job("failure", 1, &joined(&[&ripping(), &[failed(FailureClass::Unknown)]])),
            job("failure", 2, &at_once()),
            job("waiting", 1, &held(&[CopyHashErrors])),
            job("failed", 1, &discarded),
            job("failed", 2, &joined(&[&ripping(), &[failed(FailureClass::Unknown)]])),
            job("discarded", 1, &discarded),
            job("running", 1, &ripping()),
            job("awaiting", 1, &joined(&[&ripping(), &[Event::ShareLost]])),
            gap,
            elsewhere_and_gap,
        ];
        let counted = score(&jobs);
        assert_eq!(counted.without_question, row(1, 0, 0));
        assert_eq!(counted.after_question, row(1, 0, 0));
        assert_eq!(counted.after_failure, row(1, 0, 0));
        assert_eq!((counted.waiting, counted.failed, counted.at_work, counted.discarded), (1, 1, 2, 1));
        assert_eq!((counted.gaps, counted.elsewhere), (1, 1));
        let rows = counted.without_question.discs + counted.after_question.discs + counted.after_failure.discs;
        let unfiled = counted.waiting + counted.failed + counted.at_work + counted.discarded;
        assert_eq!(rows + unfiled + counted.gaps + counted.elsewhere, 10);
        // The filed disc, the waiting one and both discarded-once discs were asked for that reason.
        assert_eq!(counted.reasons, vec![(CopyHashErrors, 4)]);
    }

    #[test]
    fn a_reason_of_a_discarded_job_and_of_the_filed_one_counts_once() {
        let first = joined(&[&held(&[CopyHashErrors]), &[Event::ReviewDiscarded]]);
        let counted = score(&[job("a", 1, &first), job("a", 2, &held_then_filed(&[CopyHashErrors]))]);
        assert_eq!(counted.after_question, row(1, 0, 0));
        assert_eq!(counted.reasons, vec![(CopyHashErrors, 1)]);
    }

    #[test]
    fn since_is_the_second_jobs_filing_when_it_filed_before_the_first() {
        let jobs = [job_at("a", 1, 900, &at_once()), job_at("a", 2, 500, &at_once())];
        let counted = score(&jobs);
        assert_eq!(counted.without_question, row(1, 0, 1));
        assert_eq!(counted.since_unix, Some(500 + at_once().len() as u64));
    }

    #[test]
    fn a_score_round_trips_through_json() {
        let counted = score(&[job("a", 1, &held_then_filed(&[CopyHashErrors]))]);
        let text = serde_json::to_string(&counted).unwrap();
        assert_eq!(serde_json::from_str::<Score>(&text).unwrap(), counted);
    }
}
