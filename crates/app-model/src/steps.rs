//! The four steps of a disc as the status page shows them, from a job's state and the action that runs (SP-R14).


use lazymkv_core::job::{Action, NotifyEvent, State};
use lazymkv_core::review::Note;

use crate::words;

/// A step of a disc. The order of the variants counts: it is the order the steps come in, and [`step`] compares them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    /// The disc is read.
    Read,
    /// It is copied.
    Copy,
    /// The copy is checked.
    Check,
    /// It goes into the library.
    Library,
}

impl Step {
    /// The four steps in their order.
    pub const ALL: [Step; 4] = [Step::Read, Step::Copy, Step::Check, Step::Library];

    /// What the page calls the step, for the disc of a show or of a movie.
    pub fn label(self, show: bool) -> &'static str {
        match self {
            Step::Read => words::STEP_READ,
            Step::Copy if show => words::STEP_COPY_SHOW,
            Step::Copy => words::STEP_COPY,
            Step::Check => words::STEP_CHECK,
            Step::Library if show => words::STEP_LIBRARY_SHOW,
            Step::Library => words::STEP_LIBRARY,
        }
    }
}

/// Where an action of the engine belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// It is part of this step.
    Step(Step),
    /// It runs beside the steps and moves none.
    Beside,
}

/// Where `action` belongs. Every action is named, so that a new one does not compile until somebody decides.
pub fn place_of(action: &Action) -> Place {
    match action {
        Action::Fingerprint | Action::RunScan | Action::Plan => Place::Step(Step::Read),
        Action::CheckSpace
        | Action::RipTitle
        | Action::CopyDisc
        | Action::EmptyTitleDirectory
        | Action::EmptyCopyDirectory => Place::Step(Step::Copy),
        Action::VerifyFile
        | Action::Eject
        | Action::ExtractTitle
        | Action::Probe
        | Action::ExtractSubtitleEvidence
        | Action::RefreshIdentity
        | Action::MakeMenuMap
        | Action::Decide => Place::Step(Step::Check),
        Action::Remux | Action::File | Action::DeletePartialFile | Action::DeleteJobData => Place::Step(Step::Library),
        Action::Notify { .. }
        | Action::StartTimer { .. }
        | Action::RecordNote { .. }
        | Action::WaitForDisc
        | Action::ArmRipAgain => Place::Beside,
    }
}

/// The step a job in `state` stands at, None once it is discarded. A job that waits or failed stands where it stopped.
pub fn step_of_state(state: &State) -> Option<Step> {
    match state {
        State::Detected | State::Fingerprinted | State::Scanned => Some(Step::Read),
        State::Planned { .. } | State::Ripping | State::Copying => Some(Step::Copy),
        State::RipVerified { .. }
        | State::Ejected { .. }
        | State::Extracting
        | State::Inspecting
        | State::NeedsReview { .. } => Some(Step::Check),
        State::Decided { .. } | State::Remuxing | State::Verified | State::Filed => Some(Step::Library),
        State::AwaitingShare { return_to }
        | State::AwaitingSpace { return_to }
        | State::AwaitingMakeMkv { return_to }
        | State::AwaitingNetwork { return_to }
        | State::AwaitingLookup { return_to }
        | State::AwaitingTool { return_to } => step_of_state(return_to),
        State::Failed { from, .. } => step_of_state(from),
        State::Discarded => None,
    }
}

/// The step of a job in `state` whose running action is `action`, by its name on the pipe (SP-R14). It is the later of
/// the state's step and the action's, so that a disc never goes back a step (SP-E22): an action may run ahead of its
/// state, and some run again in a later one. Without an action, with one beside the steps, or with a word of a newer
/// engine it is the state's. A state without a step stays without one.
pub fn step(state: &State, action: Option<&str>) -> Option<Step> {
    let of_state = step_of_state(state)?;
    match action.and_then(action_named).map(|action| place_of(&action)) {
        Some(Place::Step(of_action)) => Some(of_state.max(of_action)),
        Some(Place::Beside) | None => Some(of_state),
    }
}

/// The action that core writes as `word`. What an action carries says nothing of its place, so any value stands in.
fn action_named(word: &str) -> Option<Action> {
    Some(match word {
        "Fingerprint" => Action::Fingerprint,
        "RunScan" => Action::RunScan,
        "Plan" => Action::Plan,
        "RefreshIdentity" => Action::RefreshIdentity,
        "MakeMenuMap" => Action::MakeMenuMap,
        "CheckSpace" => Action::CheckSpace,
        "RipTitle" => Action::RipTitle,
        "CopyDisc" => Action::CopyDisc,
        "EmptyTitleDirectory" => Action::EmptyTitleDirectory,
        "EmptyCopyDirectory" => Action::EmptyCopyDirectory,
        "VerifyFile" => Action::VerifyFile,
        "Eject" => Action::Eject,
        "ExtractTitle" => Action::ExtractTitle,
        "Probe" => Action::Probe,
        "ExtractSubtitleEvidence" => Action::ExtractSubtitleEvidence,
        "Decide" => Action::Decide,
        "Remux" => Action::Remux,
        "File" => Action::File,
        "DeletePartialFile" => Action::DeletePartialFile,
        "DeleteJobData" => Action::DeleteJobData,
        "Notify" => Action::Notify { event: NotifyEvent::Resumed },
        "StartTimer" => Action::StartTimer { minutes: 0 },
        "RecordNote" => Action::RecordNote { note: Note::PossibleCommentary },
        "WaitForDisc" => Action::WaitForDisc,
        "ArmRipAgain" => Action::ArmRipAgain,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use lazymkv_core::job::{Action, FailureClass, NotifyEvent, State};
    use lazymkv_core::plan::Mode;
    use lazymkv_core::review::Note;

    use super::Place::Beside;
    use super::Step::{Check, Copy, Library, Read};
    use super::*;

    /// One of each action, with the place it belongs to.
    fn actions() -> Vec<(Action, Place)> {
        let step = Place::Step;
        vec![
            (Action::Fingerprint, step(Read)),
            (Action::RunScan, step(Read)),
            (Action::Plan, step(Read)),
            (Action::RefreshIdentity, step(Check)),
            (Action::MakeMenuMap, step(Check)),
            (Action::CheckSpace, step(Copy)),
            (Action::RipTitle, step(Copy)),
            (Action::CopyDisc, step(Copy)),
            (Action::EmptyTitleDirectory, step(Copy)),
            (Action::EmptyCopyDirectory, step(Copy)),
            (Action::VerifyFile, step(Check)),
            (Action::Eject, step(Check)),
            (Action::ExtractTitle, step(Check)),
            (Action::Probe, step(Check)),
            (Action::ExtractSubtitleEvidence, step(Check)),
            (Action::Decide, step(Check)),
            (Action::Remux, step(Library)),
            (Action::File, step(Library)),
            (Action::DeletePartialFile, step(Library)),
            (Action::DeleteJobData, step(Library)),
            (Action::Notify { event: NotifyEvent::DiscDone }, Beside),
            (Action::StartTimer { minutes: 10 }, Beside),
            (Action::RecordNote { note: Note::NoEnglishAudio }, Beside),
            (Action::WaitForDisc, Beside),
            (Action::ArmRipAgain, Beside),
        ]
    }

    /// The name of `action` on the pipe, as core writes it.
    fn word(action: &Action) -> String {
        serde_json::to_value(action).unwrap()["action"].as_str().unwrap().to_string()
    }

    #[test]
    fn every_action_has_its_place() {
        let actions = actions();
        assert_eq!(actions.len(), 25);
        for (action, place) in &actions {
            assert_eq!(place_of(action), *place, "{action:?}");
            // Asked of the table itself: `step` would hide a wrong word behind the state's step.
            let found = action_named(&word(action)).map(|named| place_of(&named));
            assert_eq!(found, Some(*place), "{action:?}");
        }
    }

    #[test]
    fn an_action_beside_the_steps_leaves_the_states_step() {
        for (action, _) in actions().iter().filter(|(_, place)| *place == Beside) {
            assert_eq!(step(&State::Ripping, Some(&word(action))), Some(Copy), "{action:?}");
        }
    }

    #[test]
    fn an_unknown_word_leaves_the_states_step() {
        assert_eq!(step(&State::Inspecting, Some("SomethingNewer")), Some(Check));
        assert_eq!(step(&State::Inspecting, None), Some(Check));
        assert_eq!(step(&State::Discarded, None), None);
    }

    #[test]
    fn a_disc_never_goes_back_a_step() {
        let decided = || State::Decided { approved: None };
        let cases = [
            (State::Inspecting, Action::MakeMenuMap, Some(Check)),
            (decided(), Action::CheckSpace, Some(Library)),
            (State::Remuxing, Action::VerifyFile, Some(Library)),
            (decided(), Action::RefreshIdentity, Some(Library)),
            // An action that runs ahead of its state shows its own step.
            (State::Inspecting, Action::Remux, Some(Library)),
            // A discarded job stands nowhere, whatever still runs for it.
            (State::Discarded, Action::DeleteJobData, None),
        ];
        for (state, action, expected) in cases {
            assert_eq!(step(&state, Some(&word(&action))), expected, "{state:?} {action:?}");
        }
    }

    #[test]
    fn each_state_has_its_step() {
        let states = [
            (State::Detected, Some(Read)),
            (State::Fingerprinted, Some(Read)),
            (State::Scanned, Some(Read)),
            (State::Planned { mode: Mode::Direct }, Some(Copy)),
            (State::Ripping, Some(Copy)),
            (State::Copying, Some(Copy)),
            (State::RipVerified { after_copy: false }, Some(Check)),
            (State::Ejected { after_copy: false }, Some(Check)),
            (State::Extracting, Some(Check)),
            (State::Inspecting, Some(Check)),
            (State::NeedsReview { held: lazymkv_core::job::Held::DispositionGate }, Some(Check)),
            (State::Decided { approved: None }, Some(Library)),
            (State::Remuxing, Some(Library)),
            (State::Verified, Some(Library)),
            (State::Filed, Some(Library)),
            (State::Discarded, None),
        ];
        for (state, expected) in states {
            assert_eq!(step_of_state(&state), expected, "{state:?}");
        }
    }

    #[test]
    fn a_waiting_job_stands_where_it_stopped() {
        let from = || Box::new(State::Remuxing);
        let states = [
            State::AwaitingShare { return_to: from() },
            State::AwaitingSpace { return_to: from() },
            State::AwaitingMakeMkv { return_to: from() },
            State::AwaitingNetwork { return_to: from() },
            State::AwaitingLookup { return_to: from() },
            State::AwaitingTool { return_to: from() },
            State::Failed { class: FailureClass::Unknown, from: from() },
        ];
        for state in states {
            assert_eq!(step(&state, None), Some(Library), "{state:?}");
        }
        let failed_waiting = State::Failed {
            class: FailureClass::Unknown,
            from: Box::new(State::AwaitingShare { return_to: Box::new(State::Ripping) }),
        };
        assert_eq!(step_of_state(&failed_waiting), Some(Copy));
    }
}
