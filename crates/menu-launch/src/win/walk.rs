//! The walks over a tree, by handle (MR2-R9): every child is opened by its one name relative to its parent's open
//! handle, never following a link, and a folder is listed through its own handle. A tree the contained program
//! changes between two looks (a folder renamed, a link put at its old name) cannot move a walk off the folder it
//! opened. Reparse points are never entered and never granted; a file with more than one name is never granted;
//! `Strip` takes the container's entries off both, their own entries only.

use windows_sys::Win32::Foundation::ERROR_BUFFER_OVERFLOW;

use super::acl::{self, Op};
use super::fs::{self, Kind, Want};
use super::sid::Sid;
use super::Handle;
use crate::line::Failure;

/// How many levels below its starting folder a grant or a strip may go: a folder at this depth fails the walk
/// (`walk_depth`), after its own list is changed (the trial's).
pub(crate) const WALK_DEPTH: u32 = 32;
/// How many levels below the session the size count may go: a folder deeper than this is `TooDeep`.
pub(crate) const SIZE_DEPTH: u32 = 24;
/// How many names the size count reads before it answers `Over`.
pub(crate) const WALK_ENTRIES: u64 = 200_000;

/// The size count's answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Size {
    /// The plain files' bytes, at most the cap.
    Bytes(u64),
    /// Past the cap, past `WALK_ENTRIES` names, or not countable (a failed call): the run ends as at the cap.
    Over,
    /// Deeper than `SIZE_DEPTH`: the run ends as at the cap, with `tree=1`.
    TooDeep,
}

#[cfg(test)]
thread_local! {
    /// Test builds only: called with a folder's depth after the folder is listed and before its children are opened.
    pub(crate) static AFTER_LIST: std::cell::RefCell<Option<Box<dyn FnMut(u32)>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn after_list(depth: u32) {
    AFTER_LIST.with(|hook| {
        if let Some(f) = hook.borrow_mut().as_mut() {
            f(depth);
        }
    });
}

/// Applies `op` for `who` to the tree at `root` (opened with READ_CONTROL and WRITE_DAC), pre-order, at most
/// `WALK_DEPTH` levels down. For `GrantSession` the walk sets `root` itself: true at `root`, false below. Returns how
/// many entries were taken off; the first failure ends the walk and is the answer.
pub(crate) fn apply(root: &Handle, op: Op, who: &Sid) -> Result<u32, Failure> {
    apply_within(root, op, who, WALK_DEPTH)
}

/// As `apply`, with `levels` in place of `WALK_DEPTH`: for a walk that starts above the deepest a session may be and
/// gets the extra levels (the trial's sweep; Task 5 decides).
pub(crate) fn apply_within(root: &Handle, op: Op, who: &Sid, levels: u32) -> Result<u32, Failure> {
    let fs::Info { kind, names } = fs::info(root)?;
    let mut removed = 0;
    visit(root, kind, names, 0, op, who, levels, &mut removed)?;
    Ok(removed)
}

#[allow(clippy::too_many_arguments)]
fn visit(
    h: &Handle,
    kind: Kind,
    names: u32,
    depth: u32,
    op: Op,
    who: &Sid,
    levels: u32,
    removed: &mut u32,
) -> Result<(), Failure> {
    if kind == Kind::Link || (kind == Kind::File && names > 1) {
        // The link itself, or the many-named file itself, opened unfollowed: only ever stripped, never entered.
        if op == Op::Strip {
            *removed += acl::apply(h, kind, Op::Strip, who)?;
        }
        return Ok(());
    }
    // The walk decides `root` by depth, true only at the folder it starts at, and ignores the caller's value.
    let here = match op {
        Op::GrantSession { .. } => Op::GrantSession { root: depth == 0 },
        other => other,
    };
    *removed += acl::apply(h, kind, here, who)?;
    if kind != Kind::Folder {
        return Ok(());
    }
    if depth >= levels {
        return Err(Failure { call: "walk_depth", error: ERROR_BUFFER_OVERFLOW });
    }
    // The folder is read one buffer at a time and each buffer's children are done before the next is read: no entry
    // limit (a removal must get through any folder the contained program made), and the launcher's memory is one
    // buffer of names per level, at most WALK_DEPTH levels. The listing goes on from where it stopped and is never
    // restarted, so it ends: a grant or a removal runs while the launcher holds its lock and nothing contained runs,
    // so no contained program adds names meanwhile, and the walk itself adds none (it changes access lists only).
    let mut lister = fs::Lister::open(h)?;
    #[cfg(test)]
    let mut first = true;
    while let Some(batch) = lister.next_batch()? {
        #[cfg(test)]
        if std::mem::take(&mut first) {
            after_list(depth);
        }
        for e in batch {
            let child = match fs::open_child(h, &e.name, Want::Change) {
                Ok(c) => c,
                Err(f) if fs::is_gone(f) => continue,
                Err(f) => return Err(f),
            };
            visit(&child.handle, child.kind, child.names, depth + 1, op, who, levels, removed)?;
        }
    }
    Ok(())
}

/// The bytes of the plain files under `root` (their unnamed streams, as the listing gives them), counted against
/// `cap_bytes`. Reparse points are neither counted nor entered; a file with more than one name is counted under each.
pub(crate) fn size(root: &Handle, cap_bytes: u64) -> Size {
    size_within(root, cap_bytes, WALK_ENTRIES)
}

/// As `size`, answering `Over` past `max_entries` names in place of `WALK_ENTRIES` (the tests' small bound).
fn size_within(root: &Handle, cap_bytes: u64, max_entries: u64) -> Size {
    let mut total = 0u64;
    let mut entries = 0u64;
    match count(root, 0, cap_bytes, max_entries, &mut total, &mut entries) {
        Ok(()) if total <= cap_bytes => Size::Bytes(total),
        Ok(()) => Size::Over,
        Err(stop) => stop,
    }
}

fn count(h: &Handle, depth: u32, cap: u64, max: u64, total: &mut u64, entries: &mut u64) -> Result<(), Size> {
    if depth > SIZE_DEPTH {
        return Err(Size::TooDeep);
    }
    // One buffer of names at a time, as the access-list walk reads; the count stops at the first name past `max`,
    // without reading the rest of the folder. (The program is running while it counts and may add names: the bound
    // on names, not the end of the folder, is what ends a count.)
    let mut lister = fs::Lister::open(h).map_err(|_| Size::Over)?;
    #[cfg(test)]
    let mut first = true;
    while let Some(batch) = lister.next_batch().map_err(|_| Size::Over)? {
        #[cfg(test)]
        if std::mem::take(&mut first) {
            after_list(depth);
        }
        count_batch(h, batch, depth, cap, max, total, entries)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn count_batch(
    h: &Handle,
    batch: Vec<fs::Entry>,
    depth: u32,
    cap: u64,
    max: u64,
    total: &mut u64,
    entries: &mut u64,
) -> Result<(), Size> {
    for e in batch {
        *entries += 1;
        if *entries > max {
            return Err(Size::Over);
        }
        if e.is_link() {
            continue;
        }
        if e.is_folder() {
            let child = match fs::open_child(h, &e.name, Want::Look) {
                Ok(c) => c,
                Err(f) if fs::is_gone(f) => continue,
                Err(_) => return Err(Size::Over),
            };
            // What the name is now, read from its handle: a folder swapped for a link since the listing is skipped.
            if child.kind == Kind::Folder {
                count(&child.handle, depth + 1, cap, max, total, entries)?;
            }
            continue;
        }
        *total = total.saturating_add(e.size);
        if *total > cap {
            return Err(Size::Over);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::acl::{entries, Ace};
    use crate::win::fs::{open_child, open_folder, ROOT_ACCESS};
    use crate::win::scratch::Scratch;
    use crate::win::sid;
    use std::path::{Path, PathBuf};
    use windows_sys::Win32::Foundation::GENERIC_EXECUTE;
    use windows_sys::Win32::Foundation::GENERIC_ALL;
    use windows_sys::Win32::Storage::FileSystem::{DELETE, FILE_EXECUTE};

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn open_path(p: &Path) -> Handle {
        open_folder(p.to_str().unwrap(), ROOT_ACCESS).unwrap()
    }

    /// The container's entries on the object at `p`, opened unfollowed (relative to its folder, by its one name).
    fn mine_at(p: &Path, who: &Sid) -> Vec<Ace> {
        let parent = open_path(p.parent().unwrap());
        let name = p.file_name().unwrap().to_str().unwrap();
        let child = open_child(&parent, &w(name), fs::Want::Change).unwrap();
        entries(&child.handle).unwrap().expect("no access list").into_iter().filter(|a| a.is_for(who)).collect()
    }

    fn all_entries_at(p: &Path) -> Option<Vec<Ace>> {
        let parent = open_path(p.parent().unwrap());
        let name = p.file_name().unwrap().to_str().unwrap();
        let child = open_child(&parent, &w(name), fs::Want::Change).unwrap();
        entries(&child.handle).unwrap()
    }

    /// Every path under `p`, not entering links (std's metadata of a junction is the junction's own).
    fn everything_under(p: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(p).unwrap() {
            let path = e.unwrap().path();
            let meta = path.symlink_metadata().unwrap();
            out.push(path.clone());
            if meta.is_dir() && !meta.file_type().is_symlink() && !is_junction(&path) {
                out.extend(everything_under(&path));
            }
        }
        out
    }

    fn is_junction(p: &Path) -> bool {
        use std::os::windows::fs::MetadataExt;
        p.symlink_metadata().map(|m| m.file_attributes() & 0x400 != 0).unwrap_or(false)
    }

    fn nested(s: &Scratch, top: &str, levels: usize) -> PathBuf {
        let mut p = s.dir(top);
        for _ in 0..levels {
            p = p.join("d");
        }
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn a_grant_reaches_every_plain_entry_and_no_link() {
        let s = Scratch::new("grant-reaches");
        let outside = s.dir("outside");
        s.file(r"outside\o.txt", 1);
        let tree = s.dir("tree");
        s.dir(r"tree\folder");
        s.file(r"tree\folder\inner.txt", 1);
        s.file(r"tree\file.txt", 1);
        s.file(r"tree\two.txt", 1);
        std::fs::hard_link(s.at(r"tree\two.txt"), s.at(r"tree\folder\two-again.txt")).unwrap();
        let Some(link) = s.junction(r"tree\link", &outside) else {
            println!("skipped: junction: mklink /J made no junction on this machine");
            return;
        };
        let who = sid::container().unwrap();
        let root = open_path(&tree);
        assert_eq!(apply(&root, Op::GrantSession { root: true }, &who).unwrap(), 0);
        for plain in [tree.clone(), s.at(r"tree\folder"), s.at(r"tree\folder\inner.txt"), s.at(r"tree\file.txt")] {
            assert!(!mine_at(&plain, &who).is_empty(), "no entry on {}", plain.display());
        }
        let two = [s.at(r"tree\two.txt"), s.at(r"tree\folder\two-again.txt")];
        for never in [link, outside.clone(), s.at(r"outside\o.txt"), two[0].clone(), two[1].clone()] {
            assert!(mine_at(&never, &who).is_empty(), "an entry on {}", never.display());
        }
        apply(&root, Op::Strip, &who).unwrap();
    }

    #[test]
    fn a_strip_takes_the_entry_off_links_too() {
        let s = Scratch::new("strip-links");
        let outside = s.dir("outside");
        let tree = s.dir("tree");
        s.dir(r"tree\folder");
        s.file(r"tree\two.txt", 1);
        std::fs::hard_link(s.at(r"tree\two.txt"), s.at(r"tree\folder\two-again.txt")).unwrap();
        let Some(_link) = s.junction(r"tree\link", &outside) else {
            println!("skipped: junction: mklink /J made no junction on this machine");
            return;
        };
        let who = sid::container().unwrap();
        let target_before = all_entries_at(&outside);
        let root = open_path(&tree);
        apply(&root, Op::GrantSession { root: true }, &who).unwrap();
        // By hand, on the junction itself and on the two-named file (granted as plain files: a walk never would).
        let link = open_child(&root, &w("link"), fs::Want::Change).unwrap();
        assert_eq!(link.kind, Kind::Link);
        acl::apply(&link.handle, Kind::File, Op::GrantSession { root: false }, &who).unwrap();
        let two = open_child(&root, &w("two.txt"), fs::Want::Change).unwrap();
        assert_eq!(two.names, 2);
        acl::apply(&two.handle, Kind::File, Op::GrantSession { root: false }, &who).unwrap();
        assert!(!mine_at(&s.at(r"tree\link"), &who).is_empty());
        assert!(!mine_at(&s.at(r"tree\folder\two-again.txt"), &who).is_empty());
        let removed = apply(&root, Op::Strip, &who).unwrap();
        assert!(removed >= 3 + 2 + 1 + 1, "only {removed} entries were taken off");
        let mut everywhere = vec![tree.clone()];
        everywhere.extend(everything_under(&tree));
        for p in &everywhere {
            assert!(mine_at(p, &who).is_empty(), "an entry is left on {}", p.display());
        }
        assert_eq!(all_entries_at(&outside), target_before, "the junction's target changed");
    }

    #[test]
    fn the_walk_stays_on_the_opened_folder() {
        let s = Scratch::new("walk-stays");
        let first = s.dir("first");
        s.dir(r"first\a\b");
        s.file(r"first\a\f.txt", 1);
        s.file(r"first\a\b\g.txt", 1);
        let second = s.dir("second");
        s.dir(r"second\x\b");
        s.file(r"second\x\f.txt", 1);
        s.file(r"second\x\b\g.txt", 1);
        if s.junction("probe", &second).is_none() {
            println!("skipped: junction: mklink /J made no junction on this machine");
            return;
        }
        std::fs::remove_dir(s.at("probe")).unwrap();
        let (old, moved, swap_to) = (s.at(r"first\a"), s.at(r"first\a-moved"), s.at(r"second\x"));
        let fired = std::rc::Rc::new(std::cell::Cell::new(false));
        let seen = fired.clone();
        AFTER_LIST.with(|h| {
            *h.borrow_mut() = Some(Box::new(move |depth| {
                if depth == 1 && !seen.get() {
                    seen.set(true);
                    std::fs::rename(&old, &moved).expect("the listed folder could not be renamed");
                    let made = std::process::Command::new("cmd")
                        .arg("/c")
                        .arg("mklink")
                        .arg("/J")
                        .arg(&old)
                        .arg(&swap_to)
                        .output()
                        .unwrap();
                    assert!(made.status.success(), "the junction at the old name was not made");
                }
            }))
        });
        let who = sid::container().unwrap();
        let root = open_path(&first);
        let result = apply(&root, Op::GrantSession { root: true }, &who);
        AFTER_LIST.with(|h| *h.borrow_mut() = None);
        result.unwrap();
        assert!(fired.get(), "the hook never ran");
        for on_first in [r"first\a-moved", r"first\a-moved\b", r"first\a-moved\f.txt", r"first\a-moved\b\g.txt"] {
            assert!(!mine_at(&s.at(on_first), &who).is_empty(), "no entry on {on_first}");
        }
        let mut on_second = vec![second.clone()];
        on_second.extend(everything_under(&second));
        for p in &on_second {
            assert!(mine_at(p, &who).is_empty(), "an entry on {}", p.display());
        }
        apply(&root, Op::Strip, &who).unwrap();
    }

    #[test]
    fn files_never_get_traverse() {
        let s = Scratch::new("no-traverse");
        let who = sid::container().unwrap();
        for (top, op) in [("disc", Op::GrantDisc), ("session", Op::GrantSession { root: true })] {
            let tree = s.dir(top);
            s.dir(&format!(r"{top}\sub"));
            s.file(&format!(r"{top}\f.bin"), 1);
            s.file(&format!(r"{top}\sub\g.bin"), 1);
            let root = open_path(&tree);
            apply(&root, op, &who).unwrap();
            // Made after the grant: their entries are inherited from the folders'.
            s.file(&format!(r"{top}\later.bin"), 1);
            s.file(&format!(r"{top}\sub\later.bin"), 1);
            let mut files = 0;
            for p in everything_under(&tree) {
                if p.is_file() {
                    files += 1;
                    let mine = mine_at(&p, &who);
                    assert!(!mine.is_empty(), "no entry on {}", p.display());
                    for a in mine {
                        let execute = a.mask & (FILE_EXECUTE | GENERIC_EXECUTE | GENERIC_ALL);
                        assert_eq!(execute, 0, "{}: {a:?}", p.display());
                    }
                }
            }
            assert_eq!(files, 4);
            apply(&root, Op::Strip, &who).unwrap();
        }
    }

    #[test]
    fn the_session_folder_itself_cannot_be_deleted() {
        let s = Scratch::new("no-delete");
        let session = s.dir("session");
        s.dir(r"session\sub");
        let who = sid::container().unwrap();
        let root = open_path(&session);
        apply(&root, Op::GrantSession { root: true }, &who).unwrap();
        let own: Vec<Ace> = mine_at(&session, &who).into_iter().filter(Ace::applies_here).collect();
        assert_eq!(own.len(), 1, "{own:?}");
        assert_eq!(own[0].mask & DELETE, 0, "the session folder's own entry holds delete");
        let sub: Vec<Ace> = mine_at(&s.at(r"session\sub"), &who).into_iter().filter(Ace::applies_here).collect();
        assert_eq!(sub.len(), 1, "{sub:?}");
        assert_ne!(sub[0].mask & DELETE, 0, "a subfolder's entry lacks delete");
        apply(&root, Op::Strip, &who).unwrap();
    }

    #[test]
    fn a_tree_past_the_limits_fails_closed() {
        let s = Scratch::new("limits");
        let who = sid::container().unwrap();
        // 33 levels below the walk's start: the folder 32 levels down fails the walk, grant and strip alike.
        nested(&s, "deep", 33);
        let deep = open_path(&s.at("deep"));
        let failure = Failure { call: "walk_depth", error: ERROR_BUFFER_OVERFLOW };
        assert_eq!(apply(&deep, Op::GrantSession { root: true }, &who).unwrap_err(), failure);
        assert_eq!(apply(&deep, Op::Strip, &who).unwrap_err(), failure);
        // 31 levels: the deepest folder is 31 down, and the walk passes.
        nested(&s, "edge", 31);
        let edge = open_path(&s.at("edge"));
        apply(&edge, Op::GrantSession { root: true }, &who).unwrap();
        apply(&edge, Op::Strip, &who).unwrap();
        // The size count: 25 levels below is too deep, 24 is counted.
        nested(&s, "size25", 25);
        assert_eq!(size(&open_path(&s.at("size25")), u64::MAX), Size::TooDeep);
        let bottom = nested(&s, "size24", 24);
        std::fs::write(bottom.join("f"), [0u8; 7]).unwrap();
        assert_eq!(size(&open_path(&s.at("size24")), u64::MAX), Size::Bytes(7));
    }

    #[test]
    fn the_count_stops_at_its_bound() {
        let s = Scratch::new("count-bound");
        let tree = s.dir("tree");
        for i in 0..4 {
            s.file(&format!(r"tree\f{i}"), 1);
        }
        let root = open_path(&tree);
        assert_eq!(size_within(&root, u64::MAX, 4), Size::Bytes(4));
        assert_eq!(size_within(&root, u64::MAX, 3), Size::Over);
        assert_eq!(size_within(&root, u64::MAX, 0), Size::Over);
    }

    #[test]
    fn a_folder_of_many_buffers_is_granted_and_stripped_whole() {
        let s = Scratch::new("many");
        let tree = s.dir("tree");
        s.dir(r"tree\sub");
        let mut files = Vec::new();
        for i in 0..600 {
            files.push(s.file(&format!(r"tree\file-{i:03}"), 0));
        }
        for i in 0..30 {
            files.push(s.file(&format!(r"tree\sub\file-{i:03}"), 0));
        }
        let root = open_path(&tree);
        // The names take many listing calls (the tests' buffer is 1 KiB): one call reads only some of them.
        let mut lister = fs::Lister::open(&root).unwrap();
        let first = lister.next_batch().unwrap().unwrap();
        assert!(first.len() < 100, "one buffer held {} names", first.len());
        drop(lister);
        assert_eq!(fs::list_all(&root).unwrap().len(), 601);
        let who = sid::container().unwrap();
        apply(&root, Op::GrantSession { root: true }, &who).unwrap();
        for f in &files {
            assert!(!mine_at(f, &who).is_empty(), "no entry on {}", f.display());
        }
        let removed = apply(&root, Op::Strip, &who).unwrap();
        assert_eq!(removed, 3 + 2 + 630);
        for f in files.iter().chain([&tree, &s.at(r"tree\sub")]) {
            assert!(mine_at(f, &who).is_empty(), "an entry is left on {}", f.display());
        }
    }

    #[test]
    fn the_size_counts_plain_files_and_skips_links() {
        let s = Scratch::new("size");
        let outside = s.dir("outside");
        s.file(r"outside\big.bin", 1000);
        let tree = s.dir("tree");
        s.file(r"tree\a.bin", 100);
        s.dir(r"tree\sub");
        s.file(r"tree\sub\b.bin", 200);
        std::fs::hard_link(s.at(r"tree\a.bin"), s.at(r"tree\sub\a-again.bin")).unwrap();
        let root = open_path(&tree);
        assert_eq!(size(&root, u64::MAX), Size::Bytes(400), "a file with two names counts under each");
        if s.junction(r"tree\link", &outside).is_none() {
            println!("skipped: junction: mklink /J made no junction on this machine");
            return;
        }
        assert_eq!(size(&root, u64::MAX), Size::Bytes(400), "the junction's target was counted");
        assert_eq!(size(&root, 400), Size::Bytes(400));
        assert_eq!(size(&root, 399), Size::Over);
    }
}
