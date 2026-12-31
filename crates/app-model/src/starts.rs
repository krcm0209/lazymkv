//! What the page about a disc has Windows start: a player, or a folder. Whoever sees nothing happen presses again, and
//! would get two of them (RP-E50). A double click is no matter here, since a button takes only its first click.

use std::fmt;

use crate::review::Wants;

/// In how many seconds after Windows took it the same button starts the same thing once. Nothing tells when a player
/// is on the screen.
const STARTS_ONCE_IN_S: u64 = 2;

/// What was started and is not on the screen for sure.
#[derive(Default)]
pub(crate) struct Starts(Vec<Start>);

/// One [`Wants::OpenVideo`] or [`Wants::ShowInFolder`].
struct Start {
    wants: Wants,
    /// When Windows took it. None before that: a share that sleeps takes up to half a minute to say whether the file is
    /// there.
    went: Option<u64>,
}

impl Starts {
    /// Whether `wants` is to be done now: not if it starts what is on its way already. Anything else always is.
    pub fn begins(&mut self, wants: &Wants, now_unix: u64) -> bool {
        // The difference and not the order: the PC's clock can be set back.
        self.0.retain(|start| start.went.is_none_or(|went| now_unix.abs_diff(went) < STARTS_ONCE_IN_S));
        if !matches!(wants, Wants::OpenVideo { .. } | Wants::ShowInFolder { .. }) {
            return true;
        }
        let is_new = self.0.iter().all(|start| start.wants != *wants);
        if is_new {
            self.0.push(Start { wants: wants.clone(), went: None });
        }
        is_new
    }

    /// What was started at `field` on the page about `job` has its answer: Windows took it, or `went` is false. Then
    /// the next press tries again at once. Where a player and a folder are on their way from there, it is for the one
    /// that was asked for first.
    pub fn ended(&mut self, job: &str, field: &str, went: bool, now_unix: u64) {
        let is_from_there = |start: &Start| match &start.wants {
            Wants::OpenVideo { job: of, field: at, .. } | Wants::ShowInFolder { job: of, field: at, .. } => {
                start.went.is_none() && of == job && at == field
            }
            _ => false,
        };
        let Some(place) = self.0.iter().position(is_from_there) else { return };
        if went {
            self.0[place].went = Some(now_unix);
        } else {
            self.0.remove(place);
        }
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

    fn play(field: &str) -> Wants {
        Wants::OpenVideo { job: "job-1".into(), field: field.into(), path: PATH.into() }
    }

    fn folder(field: &str) -> Wants {
        Wants::ShowInFolder { job: "job-1".into(), field: field.into(), path: PATH.into() }
    }

    #[test]
    fn a_player_that_is_on_its_way_is_not_started_again() {
        let mut starts = Starts::default();
        assert!(starts.begins(&play("sub 1"), 100));
        // However long the look at the file takes.
        assert!(!starts.begins(&play("sub 1"), 100) && !starts.begins(&play("sub 1"), 130));
        starts.ended("job-1", "sub 1", true, 131);
        assert!(!starts.begins(&play("sub 1"), 131) && !starts.begins(&play("sub 1"), 132));
        assert!(starts.begins(&play("sub 1"), 133));
        // The PC's clock was set back meanwhile.
        starts.ended("job-1", "sub 1", true, 134);
        assert!(!starts.begins(&play("sub 1"), 133) && starts.begins(&play("sub 1"), 50));
    }

    #[test]
    fn what_did_not_go_can_be_tried_again_at_once() {
        let mut starts = Starts::default();
        assert!(starts.begins(&play("sub 1"), 100) && !starts.begins(&play("sub 1"), 100));
        starts.ended("job-1", "sub 1", false, 100);
        assert!(starts.begins(&play("sub 1"), 100));
    }

    #[test]
    fn each_button_is_one_of_its_own() {
        let mut starts = Starts::default();
        for wants in [play("sub 1"), folder("sub 1"), play("sub 2")] {
            assert!(starts.begins(&wants, 100), "{wants:?}");
        }
        // An answer for another place, or for another disc, is none for these.
        starts.ended("job-1", "sub 3", false, 100);
        starts.ended("job-2", "sub 1", false, 100);
        assert!(!starts.begins(&play("sub 1"), 100));
        // Two that were asked for at one place have two answers.
        starts.ended("job-1", "sub 1", false, 100);
        assert!(starts.begins(&play("sub 1"), 100) && !starts.begins(&folder("sub 1"), 100));
    }

    #[test]
    fn whatever_starts_no_program_is_always_done() {
        let mut starts = Starts::default();
        for wants in [Wants::CopyText(PATH.into()), Wants::LookUp("https://a.b/".into()), Wants::ToFolders] {
            assert!(starts.begins(&wants, 100) && starts.begins(&wants, 100), "{wants:?}");
        }
    }

    #[test]
    fn a_debug_text_has_no_path() {
        let mut starts = Starts::default();
        starts.begins(&play("sub 1"), 100);
        assert_eq!(format!("{starts:?}"), "Starts(1)");
    }
}
