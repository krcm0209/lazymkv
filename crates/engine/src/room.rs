//! Room made from filed jobs' rips before a job waits for space (design part 9.5; T35-R21 to T35-R25): when a space
//! check is short on the staging volume, the job's own thread asks the owner thread for a filed job whose rip may go
//! early (`RoomDesk`). The owner picks the job, writes the day into its record and only then answers (T35-R23); the
//! asking thread deletes that job's staging folder but its `replaced` folder, with the cleanup's one deletion of a rip
//! (`cleanup::delete_rip_but_replaced`, ruling T35-E12), and checks again. No share is read and nothing is deleted on
//! the owner thread.

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lazymkv_core::job::Event;
use lazymkv_core::record::job_id_shaped;
use lazymkv_core::settings::configured_root;

use crate::cleanup::delete_rip_but_replaced;
use crate::owner::Msg;
use crate::space::SpaceCheck;

/// The filed job whose rip the owner marked for early deletion, and the staging root of its own settings, under which
/// its folder is. Def: T35-13. Use: T35-13.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RoomGrant {
    pub job: String,
    pub staging_root: String,
}

/// Where a job short of room on `volume` asks for a filed job's rip (T35-R22, T35-R23). An answer is a job whose record
/// already says its rip went early; None when no job may give its rip. Def: T35-13. Use: T35-13.
pub(crate) trait RoomDesk: Send + Sync {
    /// `free` is the free room of the short check that made the asker ask (T35-E32). Def: T35-13. Changed: T35-E32.
    fn ask(&self, for_job: &str, volume: &str, free: u64) -> Option<RoomGrant>;

    /// Reports how the deletion of the rip `job`, which an earlier ask on `volume` was granted, ended (T35-E32): one
    /// report per deletion that succeeded, made with the reading of the asker's next check, before its next ask. It
    /// waits for no answer. A deletion that failed and a grant that was refused report nothing: the hold stands.
    /// Def: T35-E32. Use: `with_room`.
    fn done(&self, volume: &str, job: &str, end: RoomEnd);
}

/// How a granted early deletion ended, as its asker reports it with the next check's reading (T35-E32). Def: T35-E32.
/// Use: `with_room`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RoomEnd {
    /// The deletion succeeded and the check after it passed, was short on another volume or showed more room.
    Deleted,
    /// The deletion succeeded and the check after it, still short on the volume, read `free`, no higher than before.
    NoGain { free: u64 },
}

/// The longest an asking thread waits for the owner thread before it gives up. The owner reads no share to answer,
/// so its answer normally comes in milliseconds; the limit only bounds a wait on an owner that is busy or gone.
const ANSWER_LIMIT: Duration = Duration::from_secs(30);

/// How often an asking thread looks at the engine's stop flag while it waits.
const STOP_LOOK: Duration = Duration::from_millis(50);

/// One ask's handshake between the asking thread and the owner thread (fix round 1 of Task 13): it starts waiting.
/// The owner claims it before it writes a mark, and grants nothing when it cannot; the asker abandons it before it
/// gives up, and when it cannot, the owner has claimed it and its answer is on its way. So a mark is never written
/// for an asker that is no longer waiting. Def: T35-13. Use: T35-13.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ask(Arc<AtomicU8>);

const WAITING: u8 = 0;
const CLAIMED: u8 = 1;
const ABANDONED: u8 = 2;

impl Ask {
    /// A waiting ask. Def: T35-13. Use: T35-13.
    pub(crate) fn new() -> Ask {
        Ask(Arc::new(AtomicU8::new(WAITING)))
    }

    /// The owner's side: true when the asker still waits, and from then on it waits for the answer.
    pub(crate) fn claim(&self) -> bool {
        self.0.compare_exchange(WAITING, CLAIMED, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }

    /// The asker's side: true when the owner had not claimed the ask, which then can grant nothing.
    pub(crate) fn abandon(&self) -> bool {
        self.0.compare_exchange(WAITING, ABANDONED, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }
}

/// The engine's desk: it sends `Msg::RoomAsk` to the owner thread and waits for the answer. At a raised stop flag or
/// after `ANSWER_LIMIT` it abandons the ask and gives None, unless the owner has claimed it: then it waits for the
/// owner's answer, which is on its way. An owner that is gone gives None. Def: T35-13. Use: T35-13.
pub(crate) struct EngineDesk {
    sender: Sender<Msg>,
    stop: Arc<AtomicBool>,
}

impl EngineDesk {
    /// A desk over the owner thread's channel and the engine's stop flag. Def: T35-13. Use: T35-13.
    pub(crate) fn new(sender: Sender<Msg>, stop: Arc<AtomicBool>) -> EngineDesk {
        EngineDesk { sender, stop }
    }
}

impl RoomDesk for EngineDesk {
    fn ask(&self, for_job: &str, volume: &str, free: u64) -> Option<RoomGrant> {
        let (reply, answer) = channel();
        let ask = Ask::new();
        let (for_job, volume) = (for_job.to_string(), volume.to_string());
        let asked = Msg::RoomAsk { for_job, volume, free, ask: ask.clone(), reply };
        self.sender.send(asked).ok()?;
        let until = Instant::now() + ANSWER_LIMIT;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            if self.stop.load(Ordering::SeqCst) || left.is_zero() {
                if ask.abandon() {
                    return None;
                }
                return answer.recv().ok().flatten();
            }
            match answer.recv_timeout(left.min(STOP_LOOK)) {
                Ok(granted) => return granted,
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Sends `Msg::RoomDone` on this thread's own sender, so it reaches the owner before this thread's next ask.
    fn done(&self, volume: &str, job: &str, end: RoomEnd) {
        let _ = self.sender.send(Msg::RoomDone { volume: volume.to_string(), job: job.to_string(), end });
    }
}

/// A desk that never grants a rip, for the checks' tests. Def: T35-13. Use: T35-13.
#[cfg(test)]
pub(crate) struct NoRoom;

#[cfg(test)]
impl RoomDesk for NoRoom {
    fn ask(&self, _for_job: &str, _volume: &str, _free: u64) -> Option<RoomGrant> {
        None
    }

    fn done(&self, _volume: &str, _job: &str, _end: RoomEnd) {}
}

/// Sentence 18: `cleanup: <id>: its rip is deleted early to make room for job <other>`. Def: T35-13. Use: T35-13.
pub(crate) fn deleted_early(id: &str, other: &str) -> String {
    format!("cleanup: {id}: its rip is deleted early to make room for job {other}")
}

/// Sentence 19: `cleanup: <id>: its rip could not be deleted early: <error>`. Def: T35-13. Use: T35-13.
pub(crate) fn not_deleted_early(id: &str, error: &str) -> String {
    format!("cleanup: {id}: its rip could not be deleted early: {error}")
}

/// Sentence 22: `cleanup: <root> shows no more room after the rip of <id> was deleted; no other rip is deleted for job
/// <other>`, `<root>` as sentence 15 names it (ruling T35-E29). Def: whole-branch review B2. Use: `with_room`.
pub(crate) fn no_more_room(root: &str, id: &str, other: &str) -> String {
    format!(
        "cleanup: {root} shows no more room after the rip of {id} was deleted; no other rip is deleted for job {other}"
    )
}

/// Design part 9.5 (T35-R21, T35-R25): runs `check`; while it gives SpaceShort on `staging_volume`, asks `desk` for a
/// filed job's rip, deletes that job's staging folder but its `replaced` folder (`delete_rip_but_replaced`), and runs
/// `check` again. A deletion writes sentence 18 to both jobs' `job.log`; one that fails writes sentence 19 there and
/// to `engine.log`, and the run ends there with the short check, asking for no other job (ruling T35-E25: a share that
/// refuses deletions does not cost every filed job its rip). `log` gets a job's ID for its `job.log`, None for
/// `engine.log`. A grant whose name is not shaped like a job ID or names `for_job`, whose staging root is not set, or
/// that the desk gave before, deletes nothing and writes sentence 19, and the next is asked for. It ends with the last
/// check's answer: when it is not short, when it is short on another volume (nothing is deleted for a library on a
/// volume of its own, T35-R21), when the desk gives None, or when `cancelled` says the step or check was cancelled,
/// which is read before each ask (ruling T35-E26). After a deletion that succeeded, a next check still short on
/// `staging_volume` whose free room is no higher than before that deletion ends the run too, as on a share with a
/// recycle bin or snapshots: sentence 22 goes to `for_job`'s `job.log` and to `engine.log`, no other rip is asked for,
/// and the short check is the answer (ruling T35-E29). A deletion that raised the free room, but not enough, goes on.
/// Each ask carries the free room of the short check that made it (`short.free`), and the owner keeps one hold per
/// volume (ruling T35-E32; the owner's rulings OR-1 and OR-3): while an early deletion it granted has not finished, and
/// after one that freed nothing until the volume shows more room than that, it grants nothing more there. So the run
/// tells the desk how a granted deletion ended (`RoomDesk::done`), once per deletion that succeeded and with the
/// reading of the next check, right after it and before anything else: `RoomEnd::NoGain` with that free room when the
/// check is still short on `staging_volume` and reads no more than before the deletion (sentence 22 is written then,
/// before the cancel test, so a floor is never set without it), `RoomEnd::Deleted` for any other answer. So the owner's
/// hold on the deletion stands until the asker has read the room after it. A deletion that failed and a grant that was
/// refused report nothing, so the hold stands and a share that refuses deletions loses no other filed job's rip at each
/// later check.
/// The check that gave SpaceShort answered the staging volume's free space just before, so the share holding the
/// granted folder has answered. Def: T35-13. Use: T35-13. Changed: whole-branch review B2, T35-E32.
pub(crate) fn with_room(
    desk: &dyn RoomDesk,
    for_job: &str,
    staging_volume: &str,
    check: &mut dyn FnMut() -> SpaceCheck,
    log: &dyn Fn(Option<&str>, String),
    cancelled: &dyn Fn() -> bool,
) -> SpaceCheck {
    let mut granted = BTreeSet::new();
    // The job whose rip the last run deleted, and the free room the check before that deletion read.
    let mut deleted_last: Option<(String, u64)> = None;
    loop {
        let checked = check();
        let short = checked.short.as_ref().filter(|short| short.volume == staging_volume);
        let short = short.filter(|_| checked.event == Event::SpaceShort);
        // One report per deletion, made with this check's reading, before anything else (T35-E32).
        if let Some((job, before)) = deleted_last.take() {
            match short.filter(|short| short.free <= before) {
                Some(short) => {
                    let line = no_more_room(&short.root, &job, for_job);
                    log(Some(for_job), line.clone());
                    log(None, line);
                    desk.done(staging_volume, &job, RoomEnd::NoGain { free: short.free });
                    return checked;
                }
                None => desk.done(staging_volume, &job, RoomEnd::Deleted),
            }
        }
        let Some(short) = short else {
            return checked;
        };
        if cancelled() {
            return checked;
        }
        let free_before = short.free;
        let Some(RoomGrant { job, staging_root }) = desk.ask(for_job, staging_volume, short.free) else {
            return checked;
        };
        let refused = if !granted.insert(job.clone()) {
            Some("the job was granted before")
        } else if !job_id_shaped(&job) || job == for_job {
            Some("the name is not shaped like a job ID of another job")
        } else {
            None
        };
        let deleted = match (refused, configured_root(Some(&staging_root))) {
            (Some(refused), _) => Err((refused.to_string(), false)),
            (None, None) => Err(("staging_root is unset".to_string(), false)),
            (None, Some(root)) => delete_rip_but_replaced(root, &job).map_err(|error| (error.to_string(), true)),
        };
        match deleted {
            Ok(()) => {
                let line = deleted_early(&job, for_job);
                log(Some(&job), line.clone());
                log(Some(for_job), line);
                deleted_last = Some((job, free_before));
            }
            Err((error, failed)) => {
                let line = not_deleted_early(&job, &error);
                log(Some(&job), line.clone());
                log(Some(for_job), line.clone());
                log(None, line);
                if failed {
                    return checked;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::fs;
    use std::sync::Mutex;

    use lazymkv_core::testsupport::{Scratch, ScratchExt};

    use crate::file_phase::REPLACED_FOLDER;

    fn id(n: u64) -> String {
        format!("{n:032x}-1")
    }

    /// The job that asks for room.
    fn asker() -> String {
        id(9)
    }

    /// A desk made by hand: it grants the jobs it was given, in order, under `root`, then None, and keeps every ask.
    struct Desk {
        grants: Mutex<VecDeque<String>>,
        root: String,
        asked: Mutex<Vec<(String, String)>>,
        /// Each ask's free room and each `done`, in the order they came.
        events: Mutex<Vec<DeskEvent>>,
    }

    /// What reached the desk, in order.
    #[derive(Debug, PartialEq, Eq)]
    enum DeskEvent {
        Ask(u64),
        Done(String, String, RoomEnd),
        /// A check ran.
        Check,
    }

    impl Desk {
        fn new(root: &str, jobs: &[String]) -> Desk {
            Desk {
                grants: Mutex::new(jobs.iter().cloned().collect()),
                root: root.to_string(),
                asked: Mutex::default(),
                events: Mutex::default(),
            }
        }

        fn asked(&self) -> Vec<(String, String)> {
            self.asked.lock().unwrap().clone()
        }

        fn events(&self) -> Vec<DeskEvent> {
            std::mem::take(&mut *self.events.lock().unwrap())
        }
    }

    impl RoomDesk for Desk {
        fn ask(&self, for_job: &str, volume: &str, free: u64) -> Option<RoomGrant> {
            self.asked.lock().unwrap().push((for_job.to_string(), volume.to_string()));
            self.events.lock().unwrap().push(DeskEvent::Ask(free));
            let job = self.grants.lock().unwrap().pop_front()?;
            Some(RoomGrant { job, staging_root: self.root.clone() })
        }

        fn done(&self, volume: &str, job: &str, end: RoomEnd) {
            self.events.lock().unwrap().push(DeskEvent::Done(volume.to_string(), job.to_string(), end));
        }
    }

    /// A staging root in a scratch, holding a rip for each of jobs 1 to 3.
    fn staging(name: &str) -> (Scratch, String) {
        let s = Scratch::new(name);
        for n in 1..=3 {
            s.write(&format!("staging/{}/rip/t00-00800/title_t00.mkv", id(n)), "rip");
        }
        let root = s.0.join("staging").display().to_string();
        (s, root)
    }

    /// A check that is short on `volume` its first `short` runs and then passes, counting its runs. Its free room rises
    /// by one byte at each run, so each deletion shows more room (whole-branch review B2).
    fn short_then_ok<'a>(volume: &'static str, short: usize, runs: &'a Cell<usize>) -> impl FnMut() -> SpaceCheck + 'a {
        move || {
            runs.set(runs.get() + 1);
            if runs.get() <= short {
                SpaceCheck::short("/s", volume, 10, runs.get() as u64)
            } else {
                SpaceCheck::ok()
            }
        }
    }

    /// The lines `with_room` gave, as (job, line): None for engine.log.
    type Lines = RefCell<Vec<(Option<String>, String)>>;

    fn logger(lines: &Lines) -> impl Fn(Option<&str>, String) + '_ {
        move |job, line| lines.borrow_mut().push((job.map(str::to_string), line))
    }

    fn there(s: &Scratch, n: u64) -> bool {
        s.0.join("staging").join(id(n)).join("rip").is_dir()
    }

    #[test]
    fn room_is_asked_until_the_check_passes() {
        let (s, root) = staging("room-until-pass");
        let desk = Desk::new(&root, &[id(1), id(2), id(3)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        let checked =
            with_room(&desk, &asker(), "/s", &mut short_then_ok("/s", 2, &runs), &logger(&lines), &|| false);
        assert_eq!(checked, SpaceCheck::ok());
        assert_eq!(runs.get(), 3);
        assert_eq!(desk.asked(), vec![(asker(), "/s".to_string()); 2]);
        assert!(!s.0.join("staging").join(id(1)).join("rip").exists());
        assert!(!s.0.join("staging").join(id(2)).join("rip").exists());
        assert!(there(&s, 3));
        let mut expected = Vec::new();
        for n in [1, 2] {
            let line = deleted_early(&id(n), &asker());
            expected.push((Some(id(n)), line.clone()));
            expected.push((Some(asker()), line));
        }
        assert_eq!(lines.into_inner(), expected);
        let sentence = format!("cleanup: {}: its rip is deleted early to make room for job b-2", id(1));
        assert_eq!(deleted_early(&id(1), "b-2"), sentence);
    }

    #[test]
    fn room_ends_when_none_is_left_and_the_check_stays_short() {
        let (s, root) = staging("room-none-left");
        let desk = Desk::new(&root, &[id(1)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        let mut check = short_then_ok("/s", usize::MAX, &runs);
        let checked = with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| false);
        assert_eq!(checked, SpaceCheck::short("/s", "/s", 10, 2));
        assert_eq!(runs.get(), 2);
        assert_eq!(desk.asked().len(), 2);
        assert!(!there(&s, 1));
        assert!(there(&s, 2) && there(&s, 3));
        assert_eq!(lines.into_inner().len(), 2);
    }

    /// T35-R21: a check short on the library's own volume, or one that is not short, asks for nothing.
    #[test]
    fn a_check_short_on_another_volume_asks_for_nothing() {
        let (s, root) = staging("room-other-volume");
        let desk = Desk::new(&root, &[id(1)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        let mut check = short_then_ok("/m", usize::MAX, &runs);
        let checked = with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| false);
        assert_eq!(checked.short.map(|short| short.volume), Some("/m".to_string()));
        let mut lost = || SpaceCheck::lost("gone".to_string());
        let lost = with_room(&desk, &asker(), "/s", &mut lost, &logger(&lines), &|| false);
        assert_eq!(lost.event, Event::ShareLost);
        assert_eq!(runs.get(), 1);
        assert!(desk.asked().is_empty());
        assert!(there(&s, 1) && there(&s, 2) && there(&s, 3));
        assert!(lines.into_inner().is_empty());
    }

    /// Design part 9.5, part 6.7 (Z27): the `replaced` folder of a rip that went early is kept with its file, and so is
    /// an empty one.
    #[test]
    fn the_replaced_folder_of_a_rip_that_went_early_is_kept() {
        let (s, root) = staging("room-replaced");
        let moved = s.write_path(&format!("staging/{}/{REPLACED_FOLDER}/Film - 1080p.mkv", id(1)), "owner's film");
        s.write(&format!("staging/{}/notes.txt", id(1)), "n");
        fs::create_dir_all(s.0.join("staging").join(id(2)).join(REPLACED_FOLDER)).unwrap();
        let desk = Desk::new(&root, &[id(1), id(2)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        with_room(&desk, &asker(), "/s", &mut short_then_ok("/s", 2, &runs), &logger(&lines), &|| false);
        for n in [1, 2] {
            let left: Vec<String> = fs::read_dir(s.0.join("staging").join(id(n)))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            assert_eq!(left, [REPLACED_FOLDER], "{n}");
        }
        assert_eq!(fs::read(&moved).unwrap(), b"owner's film");
    }

    /// Ruling T35-E25: a job's staging folder that is a file, the same failure on every system, writes sentence 19 to
    /// both jobs' job.log and to engine.log, deletes nothing, and ends the run with the short check: no other job is
    /// asked for, so the other filed job's folder stays whole.
    #[test]
    fn a_rip_that_cannot_be_deleted_is_logged_and_no_other_is_asked() {
        let s = Scratch::new("room-cannot-delete");
        let file = s.write_path(&format!("staging/{}", id(1)), "not a folder");
        s.write(&format!("staging/{}/rip/t00-00800/title_t00.mkv", id(2)), "rip");
        let root = s.0.join("staging").display().to_string();
        let desk = Desk::new(&root, &[id(1), id(2)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        let checked =
            with_room(&desk, &asker(), "/s", &mut short_then_ok("/s", 2, &runs), &logger(&lines), &|| false);
        assert_eq!(checked, SpaceCheck::short("/s", "/s", 10, 1));
        assert_eq!(runs.get(), 1);
        assert_eq!(desk.asked().len(), 1);
        assert_eq!(fs::read(&file).unwrap(), b"not a folder");
        assert!(there(&s, 2));
        // The text names the path as the code joins it, so the separator is the system's own.
        let shown = std::path::Path::new(&root).join(id(1));
        let failed =
            format!("cleanup: {}: its rip could not be deleted early: {} is not a folder", id(1), shown.display());
        let expected = vec![(Some(id(1)), failed.clone()), (Some(asker()), failed.clone()), (None, failed)];
        assert_eq!(lines.into_inner(), expected);
    }

    /// Ruling T35-E26: a cancelled step or check asks for nothing and deletes nothing; a cancel that comes after the
    /// first deletion stops the asks there.
    #[test]
    fn a_cancelled_run_asks_for_nothing() {
        let (s, root) = staging("room-cancelled");
        let desk = Desk::new(&root, &[id(1), id(2), id(3)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        let mut check = short_then_ok("/s", usize::MAX, &runs);
        let checked = with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| true);
        assert_eq!(checked.event, Event::SpaceShort);
        assert!(desk.asked().is_empty());
        assert!(there(&s, 1) && there(&s, 2) && there(&s, 3));
        assert!(lines.borrow().is_empty());
        let (cancel, rounds) = (Cell::new(false), Cell::new(0));
        let mut check = || {
            rounds.set(rounds.get() + 1);
            cancel.set(rounds.get() > 1);
            SpaceCheck::short("/s", "/s", 10, 1)
        };
        with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| cancel.get());
        assert_eq!(desk.asked().len(), 1);
        assert!(!there(&s, 1) && there(&s, 2) && there(&s, 3));
    }

    /// B2, ruling T35-E29: a deletion that succeeded but shows no more free room on the next check, as on a share with
    /// a recycle bin or snapshots, ends the run. The desk grants three rips; only the first is asked for and deleted,
    /// sentence 22 goes to the asking job's job.log and to engine.log, and the run ends with the short check.
    #[test]
    fn a_deletion_that_frees_no_room_ends_the_run() {
        let (s, root) = staging("room-no-rise");
        let desk = Desk::new(&root, &[id(1), id(2), id(3)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        let mut check = || {
            runs.set(runs.get() + 1);
            SpaceCheck::short("/s", "/s", 10, 4)
        };
        let checked = with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| false);
        assert_eq!(checked, SpaceCheck::short("/s", "/s", 10, 4));
        assert_eq!(runs.get(), 2);
        assert_eq!(desk.asked().len(), 1, "the second and third rips were asked for");
        assert!(!there(&s, 1));
        assert!(there(&s, 2) && there(&s, 3));
        let deleted = deleted_early(&id(1), &asker());
        let none = no_more_room("/s", &id(1), &asker());
        let expected = vec![
            (Some(id(1)), deleted.clone()),
            (Some(asker()), deleted),
            (Some(asker()), none.clone()),
            (None, none),
        ];
        assert_eq!(lines.into_inner(), expected);
        let sentence = format!(
            "cleanup: /s shows no more room after the rip of {} was deleted; no other rip is deleted for job b-2",
            id(1)
        );
        assert_eq!(no_more_room("/s", &id(1), "b-2"), sentence);
    }

    /// B2's twin: free room that rises a little after each deletion, though not enough, goes on to the next rip; all
    /// three are asked for and deleted until the check passes, and no sentence 22 is written.
    #[test]
    fn a_deletion_that_frees_some_room_goes_on_to_the_next_rip() {
        let (s, root) = staging("room-small-rise");
        let desk = Desk::new(&root, &[id(1), id(2), id(3)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        let checked =
            with_room(&desk, &asker(), "/s", &mut short_then_ok("/s", 3, &runs), &logger(&lines), &|| false);
        assert_eq!(checked, SpaceCheck::ok());
        assert_eq!(runs.get(), 4);
        assert_eq!(desk.asked().len(), 3);
        assert!(!there(&s, 1) && !there(&s, 2) && !there(&s, 3));
        let lines = lines.into_inner();
        assert_eq!(lines.len(), 6, "{lines:?}");
        assert!(lines.iter().all(|(_, line)| !line.contains("shows no more room")), "{lines:?}");
    }

    /// T35-E32: each ask carries the free room of the short check that made it, and a deletion that succeeded is
    /// reported once, right after the next check ran and before the next ask.
    #[test]
    fn an_ask_carries_the_free_room_and_a_deletion_is_reported_after_the_next_check() {
        let (_s, root) = staging("room-reports");
        let desk = Desk::new(&root, &[id(1), id(2)]);
        let (lines, runs) = (Lines::default(), Cell::new(0));
        let mut check = || {
            runs.set(runs.get() + 1);
            desk.events.lock().unwrap().push(DeskEvent::Check);
            if runs.get() <= 2 {
                SpaceCheck::short("/s", "/s", 10, 100 * runs.get() as u64)
            } else {
                SpaceCheck::ok()
            }
        };
        with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| false);
        let done = |n: u64| DeskEvent::Done("/s".to_string(), id(n), RoomEnd::Deleted);
        let expected = [
            DeskEvent::Check,
            DeskEvent::Ask(100),
            DeskEvent::Check,
            done(1),
            DeskEvent::Ask(200),
            DeskEvent::Check,
            done(2),
        ];
        assert_eq!(desk.events(), expected);
    }

    /// T35-E32: a deletion after which the check is still short and reads no more than before it reports `NoGain` with
    /// the free room that check read (3, not the 4 read before), and no `Deleted`; the run ends there.
    #[test]
    fn a_deletion_after_which_the_room_is_no_higher_reports_no_gain_with_the_reading_after_it() {
        let (_s, root) = staging("room-reports-no-gain");
        let desk = Desk::new(&root, &[id(1), id(2)]);
        let (lines, runs) = (Lines::default(), Cell::new(0));
        let mut check = || {
            runs.set(runs.get() + 1);
            SpaceCheck::short("/s", "/s", 10, if runs.get() == 1 { 4 } else { 3 })
        };
        with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| false);
        let done = |end| DeskEvent::Done("/s".to_string(), id(1), end);
        assert_eq!(desk.events(), [DeskEvent::Ask(4), done(RoomEnd::NoGain { free: 3 })]);
        assert_eq!(lines.borrow().iter().filter(|(job, _)| job.is_none()).count(), 1);
    }

    /// T35-E32: a deletion after which the check passes reports `Deleted`; so does one after which the room rose but
    /// stays short, and the run goes on to the next ask.
    #[test]
    fn a_deletion_after_which_the_check_passes_or_the_room_rose_reports_deleted() {
        let (_s, root) = staging("room-reports-deleted");
        let desk = Desk::new(&root, &[id(1)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        with_room(&desk, &asker(), "/s", &mut short_then_ok("/s", 1, &runs), &logger(&lines), &|| false);
        assert_eq!(desk.events(), [DeskEvent::Ask(1), DeskEvent::Done("/s".to_string(), id(1), RoomEnd::Deleted)]);
        let (_s, root) = staging("room-reports-deleted-rose");
        let desk = Desk::new(&root, &[id(1), id(2)]);
        let runs = Cell::new(0);
        with_room(&desk, &asker(), "/s", &mut short_then_ok("/s", 2, &runs), &logger(&lines), &|| false);
        let done = |n: u64| DeskEvent::Done("/s".to_string(), id(n), RoomEnd::Deleted);
        assert_eq!(desk.events(), [DeskEvent::Ask(1), done(1), DeskEvent::Ask(2), done(2)]);
    }

    /// T35-E32: a run cancelled after a deletion that freed nothing still reports `NoGain` and writes sentence 22, so
    /// a floor is never set without it.
    #[test]
    fn a_cancelled_run_after_a_deletion_that_freed_nothing_still_reports_no_gain() {
        let (_s, root) = staging("room-reports-cancelled");
        let desk = Desk::new(&root, &[id(1), id(2)]);
        let (cancel, runs, lines) = (Cell::new(false), Cell::new(0), Lines::default());
        let mut check = || {
            runs.set(runs.get() + 1);
            // The step is cancelled while the second check runs.
            cancel.set(runs.get() == 2);
            SpaceCheck::short("/s", "/s", 10, if runs.get() == 1 { 4 } else { 3 })
        };
        with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| cancel.get());
        let events = desk.events();
        assert_eq!(events.last(), Some(&DeskEvent::Done("/s".to_string(), id(1), RoomEnd::NoGain { free: 3 })));
        let lines = lines.into_inner();
        assert!(lines.iter().any(|(job, line)| job.is_none() && line.contains("shows no more room")), "{lines:?}");
    }

    /// T35-E32: a deletion that failed reports nothing, and neither does a grant that was refused.
    #[test]
    fn a_deletion_that_failed_and_a_refused_grant_report_nothing() {
        let s = Scratch::new("room-reports-nothing");
        s.write(&format!("staging/{}", id(1)), "not a folder");
        let root = s.0.join("staging").display().to_string();
        let desk = Desk::new(&root, &[id(1)]);
        let (runs, lines) = (Cell::new(0), Lines::default());
        with_room(&desk, &asker(), "/s", &mut short_then_ok("/s", 2, &runs), &logger(&lines), &|| false);
        assert_eq!(desk.events(), [DeskEvent::Ask(1)]);
        let desk = Desk::new(&root, &["..".to_string(), asker()]);
        let mut check = short_then_ok("/s", usize::MAX, &runs);
        with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| false);
        let events = desk.events();
        assert!(events.iter().all(|event| matches!(event, DeskEvent::Ask(_))), "{events:?}");
        assert_eq!(events.len(), 3);
    }

    /// The engine's desk gives the owner's answer, and None once the engine stops or when the owner is gone, so a stop
    /// never waits on an ask.
    #[test]
    fn the_engine_desk_answers_none_at_a_stop_or_without_an_owner() {
        let (sender, inbox) = channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        let desk = EngineDesk::new(sender, Arc::clone(&stop));
        let owner = std::thread::spawn(move || {
            if let Ok(Msg::RoomAsk { for_job, volume, ask, reply, .. }) = inbox.recv() {
                assert!(ask.claim());
                let _ = reply.send(Some(RoomGrant { job: for_job, staging_root: volume }));
            }
            // The second ask is never answered; the third finds no owner.
            let second = inbox.recv();
            assert!(matches!(second, Ok(Msg::RoomAsk { .. })));
            second
        });
        let granted = desk.ask("a-1", "/s", 5);
        assert_eq!(granted, Some(RoomGrant { job: "a-1".to_string(), staging_root: "/s".to_string() }));
        stop.store(true, Ordering::SeqCst);
        assert_eq!(desk.ask("a-1", "/s", 5), None);
        drop(owner.join().unwrap());
        stop.store(false, Ordering::SeqCst);
        assert_eq!(desk.ask("a-1", "/s", 5), None);
    }

    /// A grant that is not a job's folder, or that names the asking job, deletes nothing.
    #[test]
    fn a_grant_that_is_not_another_jobs_folder_deletes_nothing() {
        let (s, root) = staging("room-bad-grant");
        let desk = Desk::new(&root, &["..".to_string(), asker(), id(1), id(1)]);
        s.write(&format!("staging/{}/rip/t00-00800/title_t00.mkv", asker()), "rip");
        let (runs, lines) = (Cell::new(0), Lines::default());
        let mut check = short_then_ok("/s", usize::MAX, &runs);
        with_room(&desk, &asker(), "/s", &mut check, &logger(&lines), &|| false);
        assert!(s.0.join("staging").join(asker()).join("rip").is_dir());
        assert!(!there(&s, 1));
        assert!(there(&s, 2) && there(&s, 3));
        let lines = lines.into_inner();
        assert_eq!(lines.iter().filter(|(job, _)| job.is_none()).count(), 3, "{lines:?}");
    }

    /// The handshake (fix round 1 of Task 13): an ask the asker gave up cannot be claimed, and a claimed ask cannot be
    /// given up, so the owner writes no mark for an asker that left and an asker never leaves a claimed ask.
    #[test]
    fn an_ask_is_either_claimed_or_abandoned_never_both() {
        let ask = Ask::new();
        assert!(ask.abandon());
        assert!(!ask.clone().claim());
        let ask = Ask::new();
        assert!(ask.claim());
        assert!(!ask.abandon());
        assert!(!ask.claim());
    }

    /// The asker gives up at a stop while the owner has not claimed its ask; the owner then cannot claim it. An ask the
    /// owner claimed is answered even though the stop flag is raised before the answer is sent.
    #[test]
    fn an_abandoned_ask_cannot_be_claimed_and_a_claimed_ask_is_always_answered() {
        let (sender, inbox) = channel::<Msg>();
        let stop = Arc::new(AtomicBool::new(false));
        let desk = EngineDesk::new(sender, Arc::clone(&stop));
        let owner_stop = Arc::clone(&stop);
        let (gave_up, given_up) = channel::<()>();
        let owner = std::thread::spawn(move || {
            // The first ask is claimed; the stop flag is raised before its answer is sent.
            let Ok(Msg::RoomAsk { ask, reply, .. }) = inbox.recv() else { panic!("no first ask") };
            assert!(ask.claim());
            owner_stop.store(true, Ordering::SeqCst);
            let _ = reply.send(Some(RoomGrant { job: id(1), staging_root: "/s".to_string() }));
            // The second ask comes while the flag is raised: the asker gives up before the owner looks at it.
            given_up.recv().unwrap();
            let Ok(Msg::RoomAsk { ask, reply, .. }) = inbox.recv() else { panic!("no second ask") };
            let claimed = ask.claim();
            drop(reply);
            claimed
        });
        assert_eq!(desk.ask(&asker(), "/s", 5), Some(RoomGrant { job: id(1), staging_root: "/s".to_string() }));
        assert_eq!(desk.ask(&asker(), "/s", 5), None);
        gave_up.send(()).unwrap();
        assert!(!owner.join().unwrap(), "the owner claimed an ask its asker gave up");
    }
}
