//! What the page about a disc has Windows start: a player, or a folder. Whoever sees nothing happen presses again, and
//! would get two of them (RP-E50). A double click is no matter here, since a button takes only its first click.

use std::fmt;
use std::mem::{discriminant, Discriminant};

use crate::review::Wants;

/// The same button starts the same thing once until so many seconds after Windows took it, and up to one second more,
/// since the times are whole seconds. Nothing tells when a player is on the screen.
const STARTS_ONCE_IN_S: u64 = 2;

/// So many seconds a start counts that has no answer. Windows can hold the look at a file on a share that is gone for
/// minutes, and nobody would know why the button does nothing.
const WAITS_FOR_S: u64 = 60;

/// What was started and is not on the screen for sure.
#[derive(Default)]
pub(crate) struct Starts(Vec<Start>);

/// One [`Wants::OpenVideo`] or [`Wants::ShowInFolder`].
struct Start {
    id: u64,
    button: Button,
    asked: u64,
    /// When Windows took it. None before that: a share that sleeps takes up to half a minute to say whether the file is
    /// there.
    went: Option<u64>,
}

/// Which of the two it is, and its job, its field and its path.
type Button = (Discriminant<Wants>, String, String, String);

impl Starts {
    /// Whether `wants` is to be done now: not if it starts what is on its way already. Anything else always is.
    pub fn begins(&mut self, wants: &Wants, now_unix: u64) -> bool {
        let (Wants::OpenVideo { id, job, field, path } | Wants::ShowInFolder { id, job, field, path }) = wants else {
            return true;
        };
        // The difference and not the order: the PC's clock can be set back.
        self.0.retain(|start| start.went.is_none_or(|went| now_unix.abs_diff(went) <= STARTS_ONCE_IN_S));
        let button = (discriminant(wants), job.clone(), field.clone(), path.clone());
        if let Some(place) = self.0.iter().position(|start| start.button == button) {
            let start = &self.0[place];
            if start.went.is_some() || now_unix.abs_diff(start.asked) < WAITS_FOR_S {
                return false;
            }
            // The new one takes its place, and its own answer counts for nothing from here on.
            self.0.remove(place);
        }
        self.0.push(Start { id: *id, button, asked: now_unix, went: None });
        true
    }

    /// The start `id` has its answer: Windows took it, or `went` is false. Then the next press tries again at once.
    /// False for one that another start has taken the place of: that one's answer is what the page waits for.
    pub fn ended(&mut self, id: u64, went: bool, now_unix: u64) -> bool {
        let Some(place) = self.0.iter().position(|start| start.id == id) else { return false };
        if went {
            self.0[place].went = Some(now_unix);
        } else {
            self.0.remove(place);
        }
        true
    }
}

/// Without what they are, since each holds a path.
impl fmt::Debug for Starts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Starts({})", self.0.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = r"\\homeserver\media\lazymkv-staging\job-1\extract\t01\title_t01.mkv";

    fn play(id: u64, field: &str) -> Wants {
        Wants::OpenVideo { id, job: "job-1".into(), field: field.into(), path: PATH.into() }
    }

    fn folder(id: u64, field: &str) -> Wants {
        Wants::ShowInFolder { id, job: "job-1".into(), field: field.into(), path: PATH.into() }
    }

    #[test]
    fn a_player_that_is_on_its_way_is_not_started_again() {
        let mut starts = Starts::default();
        assert!(starts.begins(&play(1, "sub 1"), 100));
        assert!(!starts.begins(&play(2, "sub 1"), 100) && !starts.begins(&play(3, "sub 1"), 130));
        assert!(starts.ended(1, true, 131));
        // Two whole seconds at the least: 131 can be the very end of that second.
        for now in [131, 132, 133] {
            assert!(!starts.begins(&play(4, "sub 1"), now), "{now}");
        }
        assert!(starts.begins(&play(5, "sub 1"), 134));
        // The PC's clock was set back meanwhile.
        assert!(starts.ended(5, true, 135));
        assert!(!starts.begins(&play(6, "sub 1"), 133) && starts.begins(&play(7, "sub 1"), 50));
    }

    #[test]
    fn what_did_not_go_can_be_tried_again_at_once() {
        let mut starts = Starts::default();
        assert!(starts.begins(&play(1, "sub 1"), 100) && !starts.begins(&play(2, "sub 1"), 100));
        assert!(starts.ended(1, false, 100));
        assert!(starts.begins(&play(3, "sub 1"), 100));
    }

    /// The look at a file on a share that is gone can take Windows minutes.
    #[test]
    fn a_start_without_an_answer_counts_for_a_minute() {
        let mut starts = Starts::default();
        assert!(starts.begins(&play(1, "sub 1"), 100) && !starts.begins(&play(2, "sub 1"), 159));
        assert!(starts.begins(&play(3, "sub 1"), 160));
        // The answer of the first one is none for the second.
        assert!(!starts.ended(1, false, 170) && !starts.begins(&play(4, "sub 1"), 170));
        assert!(starts.ended(3, true, 171) && !starts.begins(&play(5, "sub 1"), 173));
        // Nobody pressed again: then a late answer is still one.
        assert!(starts.begins(&play(6, "sub 2"), 200) && starts.begins(&play(7, "sub 3"), 300));
        assert!(starts.ended(6, false, 301));
    }

    #[test]
    fn each_button_is_one_of_its_own() {
        let mut starts = Starts::default();
        for wants in [play(1, "sub 1"), folder(2, "sub 1"), play(3, "sub 2")] {
            assert!(starts.begins(&wants, 100), "{wants:?}");
        }
        // The folder has its answer before the player that was asked for first.
        assert!(starts.ended(2, false, 100));
        assert!(!starts.begins(&play(4, "sub 1"), 100) && starts.begins(&folder(5, "sub 1"), 100));
        assert!(starts.ended(1, false, 100));
        assert!(starts.begins(&play(6, "sub 1"), 100) && !starts.begins(&folder(7, "sub 1"), 100));
    }

    #[test]
    fn whatever_starts_no_program_is_always_done() {
        let mut starts = Starts::default();
        let copies = Wants::CopyText { page: 1, field: "sub 1".into(), text: PATH.into() };
        for wants in [copies, Wants::LookUp("https://a.b/".into()), Wants::ToFolders] {
            assert!(starts.begins(&wants, 100) && starts.begins(&wants, 100), "{wants:?}");
        }
    }

    #[test]
    fn a_debug_text_has_no_path() {
        let mut starts = Starts::default();
        starts.begins(&play(1, "sub 1"), 100);
        assert_eq!(format!("{starts:?}"), "Starts(1)");
    }
}
