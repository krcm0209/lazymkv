//! The set-up (`--setup --work DIR`) and the removal (`--teardown --work DIR`). Both check the work folder as a launch
//! does (MR2-R5) and hold the launcher's two locks while they work, taken and released in a launch's order: the work
//! folder's, then the user's; the user's released first (a failure of either is the form's).
//! The set-up makes the container's profile and takes the container's entries off it; it touches no folder's list
//! (MR2-R8). The removal takes the container's entries off everything under the work folder and deletes the profile,
//! and the user's lock file goes with it, whatever else came of the removal; the set-up leaves that file, as a launch
//! does. Neither deletes the work folder or the lock file in it.

use crate::args::{self, Refusal};
use crate::launch::{self, ARG_DEPTH};
use crate::line::{Failure, Reason, Stop, EXIT_REFUSED, EXIT_SETUP};
use crate::win::acl::Op;
use crate::win::sid;
use crate::win::walk::{self, WALK_DEPTH};
use crate::win::{fs, profile, Handle};

/// The two forms, by the word their lines start with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Form {
    Setup,
    Teardown,
}

impl Form {
    fn word(self) -> &'static str {
        match self {
            Form::Setup => "setup",
            Form::Teardown => "teardown",
        }
    }
}

/// A form's line and its exit code.
pub(crate) type Said = (String, i32);

fn failed(form: Form, f: Failure) -> Said {
    (format!("SBRUN {} failed call={} error={}\n", form.word(), f.call, f.error), EXIT_SETUP)
}

/// A refusal of the form's arguments: its usage line, `call=usage error=0`, or the spelling's or the folder's reason
/// in its place, exit 64. Nothing is made.
pub(crate) fn refused(form: Form, reason: Reason) -> Said {
    (format!("SBRUN {} failed call={} error=0\n", form.word(), reason.word()), EXIT_REFUSED)
}

/// The form a refused command line asked for (`Refusal::setup`), by its first word.
pub(crate) fn usage(first: Option<&str>, refusal: Refusal) -> Said {
    let form = if first == Some("--teardown") { Form::Teardown } else { Form::Setup };
    refused(form, refusal.reason)
}

/// The work folder spelled, opened without following a link and spelled as Windows names it, with `access`.
fn open_work(form: Form, work: &str, access: u32) -> Result<Handle, Said> {
    args::spelled(work).map_err(|r| refused(form, r))?;
    fs::open_folder(work, access).map_err(|stop| match stop {
        Stop::Refused(r) | Stop::Folders(r) => refused(form, r),
        Stop::Setup(f) => failed(form, f),
    })
}

/// Releases the user's lock, then the work folder's, whatever the first answered; the first failure.
fn release(user: Handle, work: Handle) -> Result<(), Failure> {
    let user = user.close();
    user.and(work.close())
}

/// `--setup --work DIR`: the profile made and stripped, its identity printed.
pub(crate) fn setup(work: &str) -> Said {
    let form = Form::Setup;
    let folder = match open_work(form, work, 0) {
        Ok(h) => h,
        Err(said) => return said,
    };
    let lock = match launch::lock(&folder) {
        Ok(h) => h,
        Err(f) => return failed(form, f),
    };
    let user = match launch::user_lock() {
        Ok(l) => l,
        Err(f) => return failed(form, f),
    };
    let done = profile::make_and_strip().and_then(|s| Ok((s, sid::text(&sid::container()?)?)));
    let closed = release(user, lock);
    let (stripped, sid) = match done {
        Ok(d) => d,
        Err(f) => return failed(form, f),
    };
    if let Err(f) = closed {
        return failed(form, f);
    }
    let line = format!(
        "SBRUN setup ok profile=1 removed_folder={} removed_key={} sid={sid}\n",
        stripped.removed_folder, stripped.removed_key
    );
    (line, 0)
}

/// `--teardown --work DIR`: every entry of the container taken off the work folder's tree, then the profile deleted.
pub(crate) fn teardown(work: &str) -> Said {
    let form = Form::Teardown;
    let folder = match open_work(form, work, fs::ROOT_ACCESS) {
        Ok(h) => h,
        Err(said) => return said,
    };
    let lock = match launch::lock(&folder) {
        Ok(h) => h,
        Err(f) => return failed(form, f),
    };
    let user = match launch::user_lock() {
        Ok(l) => l,
        Err(f) => return failed(form, f),
    };
    // A walk from the work folder gets the levels of the deepest session above the removal's own: the trial's rule,
    // its walk depth plus its argument depth, minus the level the walk starts at (here 0).
    let levels = WALK_DEPTH + ARG_DEPTH as u32;
    let done = sid::container()
        .and_then(|container| walk::apply_within(&folder, Op::Strip, &container, levels))
        .and_then(|_| profile::delete());
    // Whatever came of it, the user's lock file goes with the close below. Marked no earlier: while the lock is held, a
    // second launcher must meet a sharing violation.
    let marked = fs::delete_on_close(&user)
        .map_err(|f| Failure { call: "SetFileInformationByHandle_lock", error: f.error });
    let closed = release(user, lock);
    if let Err(f) = done.and(marked).and(closed) {
        return failed(form, f);
    }
    ("SBRUN teardown ok\n".to_string(), 0)
}
