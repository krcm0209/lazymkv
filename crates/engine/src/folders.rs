//! Decide's look at the library for a folder that the job's film or show already has (the library folders plan, LF-R1
//! to LF-R4 and LF-R10). It reads names of folders only. `core::folders` says which of them look like the work, and
//! the step keeps what was found as the job's `folder.json`.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use lazymkv_core::folders::{
    matches, season_folders, usable, FolderAnswer, FolderHow, FoundFolder, WorkFolder, WORK_FOLDER_FORMAT,
};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind, TmdbRecord};
use lazymkv_core::lookup::Kind;
use lazymkv_core::naming::work_folder;
use lazymkv_core::settings::{path_inside, same_path, Settings};
use lazymkv_platform::{did_not_answer, Reach, ShareConnector};

use crate::file_phase::folder_unread;
use crate::steps::{bounded_listing, library_unanswered, Unlisted};
use crate::store::StoredFolder;

/// The job folder's `WorkFolder`, which a replay reads as `--folder` (LF-R15).
pub(crate) const FOLDER_COPY: &str = "folder.json";

/// What `look` goes by.
#[derive(Clone, Debug)]
pub(crate) struct Ask {
    /// The library root of the plan's kind.
    pub(crate) root: String,
    /// The job's own settings.
    pub(crate) settings: Settings,
    /// The engine's settings at the time of the look, for `shared_root` alone.
    pub(crate) now: Settings,
    /// TMDb's record of the film or show.
    pub(crate) record: TmdbRecord,
    /// The user's answer in the job's review.json.
    pub(crate) answer: Option<FolderAnswer>,
    /// The job's `folder.json`.
    pub(crate) earlier: Option<WorkFolder>,
    /// Every entry of `folders.json`.
    pub(crate) remembered: Vec<StoredFolder>,
}

/// What `look` found.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Look {
    /// None when the namer's own folder is used and there was nothing to ask.
    pub(crate) folder: Option<WorkFolder>,
    /// The listing of the library root, when one was made.
    pub(crate) listed: Option<Listed>,
}

/// One listing of the library root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Listed {
    /// How many names of folders it gave.
    pub(crate) names: usize,
    pub(crate) seconds: f64,
}

/// The folder that is settled before the library is read (steps 1 to 3 of LF-R1).
enum Picked {
    /// The namer's own, by the answer `new`.
    ItsOwn,
    Folder { name: String, how: Option<FolderHow> },
}

impl Ask {
    /// The job's `folder.json` when it is about this work.
    fn earlier(&self) -> Option<&WorkFolder> {
        self.earlier.as_ref().filter(|earlier| earlier.identity == self.record.identity)
    }

    /// The user's answer, else the job's own `folder.json` once its question is closed, else the entry of this work
    /// under this root.
    fn picked(&self) -> Option<Picked> {
        if let Some(answer) = &self.answer {
            return Some(match answer {
                FolderAnswer::Use(name) => Picked::Folder { name: name.clone(), how: Some(FolderHow::Answer) },
                FolderAnswer::New => Picked::ItsOwn,
            });
        }
        if let Some(earlier) = self.earlier().filter(|earlier| !earlier.open) {
            return Some(match &earlier.using {
                Some(name) => Picked::Folder { name: name.clone(), how: earlier.how },
                None => Picked::ItsOwn,
            });
        }
        match &self.here().find(|entry| self.is_of_this_work(entry))?.folder {
            // A name that only a hand can have written there is no folder to file into.
            Some(name) => usable(name).is_ok().then(|| Picked::Folder {
                name: name.clone(),
                how: Some(FolderHow::Remembered),
            }),
            None => Some(Picked::ItsOwn),
        }
    }

    /// The remembered folders under this root.
    fn here(&self) -> impl Iterator<Item = &StoredFolder> {
        self.remembered.iter().filter(|entry| same_path(&entry.root, &self.root))
    }

    fn is_of_this_work(&self, entry: &StoredFolder) -> bool {
        (entry.kind, entry.tmdb_id) == (self.record.identity.kind, self.record.identity.id)
    }

    /// The folder `name` for the question's list, with the title of another work that it is remembered for (LF-R4). A
    /// share takes a name in any case, so the mark stays when only the case of the name has changed.
    fn found(&self, name: String) -> FoundFolder {
        let same = |folder: &String| folder.to_lowercase() == name.to_lowercase();
        let other = self.here().find(|entry| !self.is_of_this_work(entry) && entry.folder.as_ref().is_some_and(same));
        FoundFolder { used_for: other.map(|entry| entry.title.clone()), name }
    }

    /// Whether films and shows are in one root, where an ID in a folder's name is not enough (LF-R5): the root is the
    /// other kind's too, in the job's own settings or in the engine's. A job keeps the settings it began with and takes
    /// only the library folder it had none of (spec 4.5), so its own can lack the other kind's.
    fn shared_root(&self) -> bool {
        let other = match self.record.identity.kind {
            TmdbKind::Movie => Kind::Tv,
            TmdbKind::Tv => Kind::Movie,
        };
        let is_the_others =
            |settings: &Settings| settings.library_root(other).is_some_and(|root| same_path(root, &self.root));
        is_the_others(&self.settings) || is_the_others(&self.now)
    }

    /// The namer's own folder, with the list the user was asked with.
    fn its_own(&self) -> WorkFolder {
        WorkFolder {
            format: WORK_FOLDER_FORMAT.to_string(),
            identity: self.record.identity,
            using: None,
            how: None,
            found: self.earlier().map(|earlier| earlier.found.clone()).unwrap_or_default(),
            gone: None,
            open: false,
            seasons: BTreeMap::new(),
        }
    }

    /// The picked folder `name`, which is there, with the list the user was asked with. The folder that is used is
    /// always in the list (LF-R15), as its first when the job was not asked with it: one that is remembered, or one
    /// picked on a sheet built for another film.
    fn uses(&self, name: String, how: Option<FolderHow>, seasons: BTreeMap<u32, String>) -> WorkFolder {
        let mut folder = WorkFolder { using: Some(name.clone()), how, seasons, ..self.its_own() };
        if !folder.found.iter().any(|found| found.name == name) {
            folder.found.insert(0, self.found(name));
        }
        folder
    }
}

/// The library folder of the work of `ask`: the first of LF-R1's steps that applies. All reads are in one bounded
/// listing, so a library that does not answer within the limit is an Err with `timed_out` set, which names the folder
/// that was being read, and is never read as a library without the folder (LF-R3). So is a library whose share does
/// not answer `reach` when a folder to be listed is not found (`Library::folders_in`), with the sentence of
/// `library_unanswered`. A folder that is not there is no Err, the root included. Any other error is `folder_unread`'s
/// sentence.
pub(crate) fn look(shares: &Arc<dyn ShareConnector>, ask: &Ask) -> Result<Look, Unlisted> {
    let (first, how) = match ask.picked() {
        Some(Picked::ItsOwn) => return Ok(Look { folder: Some(ask.its_own()), listed: None }),
        Some(Picked::Folder { name, how }) => (name, Some(how)),
        None => (work_folder(&ask.record.work(), &ask.settings), None),
    };
    let folder = Path::new(&ask.root).join(&first);
    let reading = Arc::new(Mutex::new(folder.clone()));
    let library = Library { shares: Arc::clone(shares), root: ask.root.clone(), reading: Arc::clone(&reading) };
    let (asked, path) = (ask.clone(), folder.clone());
    let read = move || {
        if !is_folder(&path)? {
            return list(&library, &asked, how.map(|how| (first, how)));
        }
        // The namer's own folder needs no word of it.
        let Some(how) = how else { return Ok(Look::default()) };
        let seasons = library.seasons(&asked, &path)?;
        Ok(Look { folder: Some(asked.uses(first, how, seasons)), listed: None })
    };
    let looked = bounded_listing(shares, &folder, &folder.display().to_string(), move || Ok(read()));
    looked.unwrap_or_else(|mut unlisted| {
        let last = reading.lock().unwrap_or_else(PoisonError::into_inner).display().to_string();
        unlisted.message = did_not_answer(&last, shares.listing_limit());
        Err(unlisted)
    })
}

/// Step 5 of LF-R1: the root's listing, and what its names give (LF-R4). `picked` is a picked folder that was not
/// there a moment ago; when the listing has it, it is there and is used.
fn list(library: &Library, ask: &Ask, picked: Option<(String, Option<FolderHow>)>) -> Result<Look, Unlisted> {
    let root = Path::new(&ask.root);
    let started = Instant::now();
    let names = library.folders_in(root)?;
    let listed = Some(Listed { names: names.len(), seconds: started.elapsed().as_secs_f64() });
    let settled = |folder| Ok(Look { folder: Some(folder), listed });
    let gone = match picked {
        Some((name, how)) if names.contains(&name) => {
            let seasons = library.seasons(ask, &root.join(&name))?;
            return settled(ask.uses(name, how, seasons));
        }
        picked => picked.map(|(name, _)| name),
    };
    let like_it = matches(&names, &ask.record, ask.shared_root());
    if let [only] = like_it.same_id.as_slice() {
        return settled(WorkFolder {
            using: Some(only.clone()),
            how: Some(FolderHow::Id),
            found: vec![FoundFolder { name: only.clone(), used_for: None }],
            seasons: library.seasons(ask, &root.join(only))?,
            ..ask.its_own()
        });
    }
    // A folder that was gone already when the question was asked still is, unless it has its name back (LF-R6).
    let asked_before = || ask.earlier()?.gone.clone().filter(|name| !names.contains(name));
    let gone = gone.or_else(asked_before);
    let found: Vec<FoundFolder> =
        like_it.same_id.into_iter().chain(like_it.same_title).map(|name| ask.found(name)).collect();
    if found.is_empty() && gone.is_none() {
        return Ok(Look { folder: None, listed });
    }
    settled(WorkFolder { found, gone, open: true, ..ask.its_own() })
}

/// The library as the look reads it, on the bounded listing's own thread.
struct Library {
    shares: Arc<dyn ShareConnector>,
    root: String,
    /// The folder that is being read, which the caller names when no answer came.
    reading: Arc<Mutex<PathBuf>>,
}

impl Library {
    /// The names of the folders in `dir` that can be filed into, none when `dir` is not there. No entry's metadata is
    /// read. A file, a link, a name that is not valid Unicode and one that `usable` refuses are left out (LF-R2).
    ///
    /// A share that drops for a moment reports `dir` as NotFound, its root included. So `dir` is read once more after
    /// a `reach` of the root that answers, and only a second NotFound says that `dir` is not there. A root that does
    /// not answer is an Err with `timed_out` set, as a listing with no answer in time is.
    fn folders_in(&self, dir: &Path) -> Result<Vec<String>, Unlisted> {
        *self.reading.lock().unwrap_or_else(PoisonError::into_inner) = dir.to_path_buf();
        let not_found = |error: &io::Error| error.kind() == io::ErrorKind::NotFound;
        let read = || {
            self.shares.before_listing(dir);
            fs::read_dir(dir)
        };
        let mut entries = read();
        if entries.as_ref().is_err_and(not_found) {
            if let Reach::Unreachable(why) = self.shares.reach(&self.root) {
                return Err(Unlisted { message: library_unanswered(&self.root, &why), timed_out: true });
            }
            entries = read();
        }
        let unread = |error: io::Error| folder_unread(dir, &error);
        let entries = match entries {
            Ok(entries) => entries,
            Err(error) if not_found(&error) => return Ok(Vec::new()),
            Err(error) => return Err(unread(error).into()),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(unread)?;
            if entry.file_type().map_err(unread)?.is_dir() {
                names.extend(entry.file_name().into_string().ok().filter(|name| usable(name).is_ok()));
            }
        }
        Ok(names)
    }

    /// The season folders in the show's folder `picked`; none for a film (LF-R10).
    fn seasons(&self, ask: &Ask, picked: &Path) -> Result<BTreeMap<u32, String>, Unlisted> {
        match ask.record.identity.kind {
            TmdbKind::Movie => Ok(BTreeMap::new()),
            TmdbKind::Tv => Ok(season_folders(&self.folders_in(picked)?)),
        }
    }
}

/// What filing `job`, a disc of `work`, says of the remembered folders `entries` (LF-R12). An entry that the job wrote
/// for another film or show, which it was corrected from, goes. `entry` is the folder the job was filed in when that is
/// to be remembered; it takes the place of the work's one entry, whatever root that was for. With `again` the job was
/// filed in that folder before, so what was remembered or forgotten since is newer and stays, unless the job said it of
/// the other work until now, or its own entry is for another folder: a filing that was cut short after its files had
/// moved goes on so. An entry that already says `new` stays with the job that wrote it.
pub(crate) fn note_filing(
    entries: &mut Vec<StoredFolder>,
    job: &str,
    work: Option<TmdbIdentity>,
    entry: Option<StoredFolder>,
    again: bool,
) {
    let before = entries.len();
    entries.retain(|entry| entry.job != job || Some(entry.work()) == work);
    let corrected = entries.len() < before;
    let Some(entry) = entry else { return };
    let same_place = |old: &StoredFolder| old.folder == entry.folder && same_path(&old.root, &entry.root);
    let has_left = entries.iter().any(|old| old.job == job && old.work() == entry.work() && !same_place(old));
    if again && !corrected && !has_left {
        return;
    }
    let says_new = |old: &StoredFolder| old.folder.is_none() && same_path(&old.root, &entry.root);
    if entry.folder.is_none() && entries.iter().any(|old| old.work() == entry.work() && says_new(old)) {
        return;
    }
    entries.retain(|old| old.work() != entry.work());
    entries.push(entry);
}

/// Whether the files `a` and `b` are in one work's folder under `root`. A share takes a name in any case. In the Plex
/// style an edition has a folder of its own beside the work's, `<folder> {edition-<Ed>}`, which counts as the work's.
pub(crate) fn in_one_folder(root: &str, a: &str, b: &str) -> bool {
    let parts = |path: &str| -> Vec<String> {
        path.split(['/', '\\']).filter(|part| !part.is_empty()).map(str::to_lowercase).collect()
    };
    let folder = |path: &str| {
        let below = path_inside(path, root).then(|| parts(path).into_iter().nth(parts(root).len()))??;
        below.split(" {edition-").next().map(str::to_string)
    };
    folder(a).is_some_and(|a| Some(a) == folder(b))
}

/// Whether the library's folder `path` is there, asked for within the limit of a listing. Err as `look`'s.
pub(crate) fn is_there(shares: &Arc<dyn ShareConnector>, path: &Path) -> Result<bool, Unlisted> {
    let folder = path.to_path_buf();
    bounded_listing(shares, path, &path.display().to_string(), move || is_folder(&folder))
}

/// Whether `path` is a folder: neither a file nor a link is one. Err is `folder_unread`'s sentence.
fn is_folder(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(metadata.is_dir()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(folder_unread(path, &error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::settings::EditionStyle;
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_platform::fakes::FakeShares;
    use lazymkv_platform::{Bounded, NoReach};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    /// The folder that the namer gives the film.
    const NAMERS: &str = "Synthetic Movie (2001) {tmdb-900001}";
    const BY_HAND: &str = "Synthetic Movie (2001)";
    const SAME_ID: &str = "Old Name (2001) {tmdb-900001}";

    /// A library root, and the share that counts its listings.
    struct Library {
        scratch: Scratch,
        shares: Arc<FakeShares>,
    }

    impl Library {
        fn with(folders: &[&str]) -> Library {
            let library = Library { scratch: Scratch::new("library-folders"), shares: Arc::new(FakeShares::new()) };
            folders.iter().for_each(|name| library.add(name));
            library
        }

        fn add(&self, name: &str) {
            fs::create_dir_all(self.scratch.0.join(name)).unwrap();
        }

        fn root(&self) -> String {
            self.scratch.0.to_str().unwrap().to_string()
        }

        fn listings(&self) -> usize {
            self.shares.listings(&self.root())
        }

        /// The film, with nothing settled yet.
        fn film(&self) -> Ask {
            let settings = Settings { movies_root: Some(self.root()), ..Settings::default() };
            Ask {
                root: self.root(),
                settings,
                now: Settings::default(),
                record: film(),
                answer: None,
                earlier: None,
                remembered: Vec::new(),
            }
        }

        /// The show, with nothing settled yet.
        fn show(&self) -> Ask {
            let identity = TmdbIdentity { kind: TmdbKind::Tv, id: 900201 };
            let record = TmdbRecord { identity, year: Some(2011), ..titled("Stand-in Show") };
            let settings = Settings { tv_root: Some(self.root()), ..Settings::default() };
            Ask { settings, record, ..self.film() }
        }

        fn look(&self, ask: &Ask) -> Look {
            let shares: Arc<dyn ShareConnector> = Arc::clone(&self.shares) as _;
            look(&shares, ask).unwrap()
        }

        /// The folder of a look at a library where there is something to say.
        fn folder(&self, ask: &Ask) -> WorkFolder {
            self.look(ask).folder.expect("a folder.json")
        }

        /// An entry of `folders.json` under this root.
        fn entry(&self, id: i64, title: &str, folder: Option<&str>) -> StoredFolder {
            StoredFolder {
                kind: TmdbKind::Movie,
                tmdb_id: id,
                title: title.to_string(),
                root: self.root(),
                folder: folder.map(str::to_string),
                how: FolderHow::Answer,
                job: "abc-1".to_string(),
                time_unix: 7,
            }
        }
    }

    fn film() -> TmdbRecord {
        titled("Synthetic Movie")
    }

    fn titled(title: &str) -> TmdbRecord {
        TmdbRecord {
            identity: TmdbIdentity { kind: TmdbKind::Movie, id: 900001 },
            title: title.to_string(),
            original_title: title.to_string(),
            year: Some(2001),
            original_language: None,
            runtime: None,
            imdb_id: None,
            tvdb_id: None,
            seasons: Vec::new(),
        }
    }

    fn use_folder(name: &str) -> Option<FolderAnswer> {
        Some(FolderAnswer::Use(name.to_string()))
    }

    /// A `folder.json` of the film.
    fn earlier(using: Option<(&str, FolderHow)>, found: &[&str], open: bool) -> WorkFolder {
        WorkFolder {
            format: WORK_FOLDER_FORMAT.to_string(),
            identity: film().identity,
            using: using.map(|(name, _)| name.to_string()),
            how: using.map(|(_, how)| how),
            found: found.iter().map(|name| FoundFolder { name: name.to_string(), used_for: None }).collect(),
            gone: None,
            open,
            seasons: BTreeMap::new(),
        }
    }

    fn names(folder: &WorkFolder) -> Vec<&str> {
        folder.found.iter().map(|found| found.name.as_str()).collect()
    }

    /// What the names of the library's folders give for the film: the question's list.
    fn offered(library: &Library) -> Vec<String> {
        let folder = library.look(&library.film()).folder;
        folder.map(|folder| folder.found.into_iter().map(|found| found.name).collect()).unwrap_or_default()
    }

    #[test]
    fn the_users_answer_ends_the_look_and_the_list_stays() {
        let library = Library::with(&[NAMERS, BY_HAND, SAME_ID]);
        let asked = earlier(None, &[BY_HAND, "Synthetic Movie"], true);
        let ask = Ask {
            answer: use_folder(BY_HAND),
            earlier: Some(asked),
            remembered: vec![library.entry(900001, "Synthetic Movie", Some(SAME_ID))],
            ..library.film()
        };
        let answered = earlier(Some((BY_HAND, FolderHow::Answer)), &[BY_HAND, "Synthetic Movie"], false);
        assert_eq!(library.look(&ask), Look { folder: Some(answered), listed: None });
        let new = Ask { answer: Some(FolderAnswer::New), ..ask };
        let its_own = earlier(None, &[BY_HAND, "Synthetic Movie"], false);
        assert_eq!(library.look(&new), Look { folder: Some(its_own), listed: None });
        assert_eq!(library.listings(), 0);
    }

    /// LF-R15: a folder that is used is always in the list. An answer can name one that the job was not asked with, as
    /// when it was picked on a sheet built for another film.
    #[test]
    fn a_folder_that_is_used_is_always_in_the_list() {
        let library = Library::with(&[BY_HAND]);
        let answered = Ask { answer: use_folder(BY_HAND), ..library.film() };
        assert_eq!(library.folder(&answered), earlier(Some((BY_HAND, FolderHow::Answer)), &[BY_HAND], false));
        let using = Some((BY_HAND, FolderHow::Answer));
        for (asked_with, list) in [
            (vec!["Synthetic Movie", SAME_ID], vec![BY_HAND, "Synthetic Movie", SAME_ID]),
            (vec!["Synthetic Movie", BY_HAND], vec!["Synthetic Movie", BY_HAND]),
        ] {
            let ask = Ask { earlier: Some(earlier(None, &asked_with, true)), ..answered.clone() };
            assert_eq!(library.folder(&ask), earlier(using, &list, false), "{asked_with:?}");
        }
        // One that is remembered for another film keeps its mark there (LF-R4).
        let another = library.entry(900002, "Another Synthetic Movie", Some(BY_HAND));
        let marked = library.folder(&Ask { remembered: vec![another], ..answered });
        assert_eq!(marked.found[0].used_for.as_deref(), Some("Another Synthetic Movie"));
    }

    /// A film that is filed already and answered for again moves: step 1 comes before step 2.
    #[test]
    fn the_users_answer_comes_before_the_jobs_own_folder_json() {
        let library = Library::with(&[BY_HAND, SAME_ID]);
        let closed = earlier(Some((SAME_ID, FolderHow::Answer)), &[BY_HAND, SAME_ID], false);
        let ask = Ask { answer: use_folder(BY_HAND), earlier: Some(closed), ..library.film() };
        let moved = earlier(Some((BY_HAND, FolderHow::Answer)), &[BY_HAND, SAME_ID], false);
        assert_eq!(library.look(&ask), Look { folder: Some(moved), listed: None });
        let new = Ask { answer: Some(FolderAnswer::New), ..ask };
        assert_eq!(library.folder(&new), earlier(None, &[BY_HAND, SAME_ID], false));
    }

    #[test]
    fn the_jobs_own_folder_json_ends_the_look_once_its_question_is_closed() {
        let library = Library::with(&[NAMERS, BY_HAND, SAME_ID]);
        let remembered = vec![library.entry(900001, "Synthetic Movie", Some(BY_HAND))];
        for closed in [
            earlier(Some((SAME_ID, FolderHow::Id)), &[SAME_ID], false),
            earlier(Some((SAME_ID, FolderHow::Remembered)), &[SAME_ID], false),
            earlier(None, &[BY_HAND], false),
        ] {
            let ask = Ask { earlier: Some(closed.clone()), remembered: remembered.clone(), ..library.film() };
            assert_eq!(library.look(&ask), Look { folder: Some(closed), listed: None });
        }
        assert_eq!(library.listings(), 0);
    }

    #[test]
    fn a_folder_json_that_is_open_or_of_another_work_ends_nothing() {
        let library = Library::with(&[BY_HAND]);
        let mut others = earlier(Some((SAME_ID, FolderHow::Answer)), &[SAME_ID], false);
        others.identity.id = 900002;
        let mut a_shows = others.clone();
        a_shows.identity = TmdbIdentity { kind: TmdbKind::Tv, id: 900001 };
        let open = earlier(None, &["Synthetic Movie"], true);
        for (count, ends_nothing) in (1..).zip([others, a_shows, open]) {
            let looked = library.look(&Ask { earlier: Some(ends_nothing), ..library.film() });
            assert_eq!(looked.folder, Some(earlier(None, &[BY_HAND], true)));
            assert_eq!(library.listings(), count);
        }
    }

    #[test]
    fn a_remembered_folder_ends_the_look() {
        let library = Library::with(&[NAMERS, BY_HAND]);
        let mut a_shows = library.entry(900001, "Another", Some("Another"));
        a_shows.kind = TmdbKind::Tv;
        let of_the_film = |folder| {
            let entries = vec![a_shows.clone(), library.entry(900001, "Synthetic Movie", folder)];
            library.look(&Ask { remembered: entries, ..library.film() })
        };
        let used = earlier(Some((BY_HAND, FolderHow::Remembered)), &[BY_HAND], false);
        assert_eq!(of_the_film(Some(BY_HAND)), Look { folder: Some(used), listed: None }, "it lists itself (LF-R14)");
        assert_eq!(of_the_film(None), Look { folder: Some(earlier(None, &[], false)), listed: None });
        // A name that is no folder's settles nothing, so the namer's own folder does.
        assert_eq!(of_the_film(Some("../elsewhere")), Look::default());
        // The list that this job was asked with stays, once another job's answer is remembered.
        let ask = Ask {
            earlier: Some(earlier(None, &[BY_HAND, "Synthetic Movie"], true)),
            remembered: vec![library.entry(900001, "Synthetic Movie", Some(BY_HAND))],
            ..library.film()
        };
        let used = earlier(Some((BY_HAND, FolderHow::Remembered)), &[BY_HAND, "Synthetic Movie"], false);
        assert_eq!(library.folder(&ask), used);
        assert_eq!(library.listings(), 0);
    }

    #[test]
    fn a_folder_remembered_under_another_root_is_not_used() {
        let library = Library::with(&[BY_HAND, "Synthetic Movie"]);
        let mut entry = library.entry(900001, "Synthetic Movie", Some(BY_HAND));
        entry.root = library.scratch.0.join("elsewhere").to_str().unwrap().to_string();
        let folder = library.folder(&Ask { remembered: vec![entry], ..library.film() });
        assert_eq!(folder, earlier(None, &["Synthetic Movie", BY_HAND], true));
    }

    #[test]
    fn the_namers_own_folder_ends_the_look() {
        let library = Library::with(&[NAMERS, BY_HAND, SAME_ID]);
        assert_eq!(library.look(&library.film()), Look::default());
        assert_eq!(library.listings(), 0);
    }

    #[test]
    fn an_edition_with_its_own_folder_is_looked_up_without_its_tag() {
        let library = Library::with(&[NAMERS, BY_HAND]);
        let mut ask = library.film();
        ask.settings.edition_style = EditionStyle::Plex;
        assert_eq!(library.look(&ask), Look::default(), "the folder of the film without an edition is the film's");
        assert_eq!(library.listings(), 0);
        let library = Library::with(&["Synthetic Movie (2001) {tmdb-900001} {edition-Final Cut}"]);
        ask.root = library.root();
        let looked = library.look(&ask);
        assert_eq!(looked.folder, None, "another cut's own folder is not offered");
        assert_eq!(looked.listed.map(|listed| listed.names), Some(1));
    }

    #[test]
    fn a_library_without_such_a_folder_has_nothing_to_say() {
        let library = Library::with(&["Another Film (1999)", "Synthetic Movie (2011)"]);
        let looked = library.look(&library.film());
        assert_eq!(looked.folder, None);
        let listed = looked.listed.unwrap();
        assert_eq!(listed.names, 2);
        assert!((0.0..30.0).contains(&listed.seconds), "{listed:?}");
        assert_eq!(library.listings(), 1);
        let ask = Ask { root: library.scratch.0.join("not-made-yet").to_str().unwrap().to_string(), ..library.film() };
        let looked = library.look(&ask);
        assert_eq!((looked.folder, looked.listed.map(|listed| listed.names)), (None, Some(0)), "a root to come");
    }

    #[test]
    fn exactly_one_folder_with_the_same_id_is_used() {
        let library = Library::with(&[SAME_ID, BY_HAND]);
        let used = earlier(Some((SAME_ID, FolderHow::Id)), &[SAME_ID], false);
        assert_eq!(library.folder(&library.film()), used);
        assert_eq!(library.listings(), 1);
        library.add("A Copy (2001) [tmdbid-900001]");
        let asked = earlier(None, &["A Copy (2001) [tmdbid-900001]", SAME_ID, BY_HAND], true);
        assert_eq!(library.folder(&library.film()), asked, "with two, the ones with the ID come first");
    }

    #[test]
    fn in_one_root_for_films_and_shows_an_id_is_asked_about() {
        let library = Library::with(&["Synthetic Movie {tmdb-900001}", "Old Name (2001) {tmdb-900001}"]);
        let asked = earlier(None, &["Synthetic Movie {tmdb-900001}"], true);
        let shared = Settings { tv_root: Some(library.root()), ..library.film().settings };
        assert_eq!(library.folder(&Ask { settings: shared.clone(), ..library.film() }), asked);
        // The job's own settings lack the Shows folder, which the engine has by now.
        assert_eq!(library.folder(&Ask { now: shared, ..library.film() }), asked);
    }

    #[test]
    fn a_folder_that_is_remembered_for_another_film_is_marked() {
        let library = Library::with(&[BY_HAND, "Synthetic Movie (2002)"]);
        let mut a_shows = library.entry(900001, "Synthetic Show", Some(BY_HAND));
        a_shows.kind = TmdbKind::Tv;
        let another = library.entry(900002, "Another Synthetic Movie", Some("Synthetic Movie (2002)"));
        let folder = library.folder(&Ask { remembered: vec![another.clone(), a_shows], ..library.film() });
        let marks: Vec<Option<&str>> = folder.found.iter().map(|found| found.used_for.as_deref()).collect();
        assert_eq!(names(&folder), [BY_HAND, "Synthetic Movie (2002)"]);
        assert_eq!(marks, [Some("Synthetic Show"), Some("Another Synthetic Movie")]);
        assert!(folder.open);
        let in_another_case = StoredFolder { folder: Some("synthetic movie (2002)".to_string()), ..another.clone() };
        let folder = library.folder(&Ask { remembered: vec![in_another_case], ..library.film() });
        assert_eq!(folder.found[1].used_for.as_deref(), Some("Another Synthetic Movie"), "a share ignores case");
        let elsewhere = StoredFolder { root: "/srv/other".to_string(), ..another };
        let folder = library.folder(&Ask { remembered: vec![elsewhere], ..library.film() });
        assert!(folder.found.iter().all(|found| found.used_for.is_none()), "{folder:?}");
    }

    #[test]
    fn a_picked_folder_that_is_gone_is_asked_about() {
        let library = Library::with(&[NAMERS]);
        let gone = |found: &[&str]| WorkFolder { gone: Some(BY_HAND.to_string()), ..earlier(None, found, true) };
        let used = earlier(Some((BY_HAND, FolderHow::Answer)), &[BY_HAND], false);
        let entry = library.entry(900001, "Synthetic Movie", Some(BY_HAND));
        let asks = [
            Ask { answer: use_folder(BY_HAND), ..library.film() },
            Ask { earlier: Some(used), ..library.film() },
            Ask { remembered: vec![entry], ..library.film() },
        ];
        for ask in &asks {
            // The namer's own folder has the film's ID, so the listing finds it.
            assert_eq!(library.folder(ask), earlier(Some((NAMERS, FolderHow::Id)), &[NAMERS], false));
        }
        fs::rename(library.scratch.0.join(NAMERS), library.scratch.0.join("Watched already")).unwrap();
        for ask in &asks {
            let looked = library.look(ask);
            assert_eq!(looked.folder, Some(gone(&[])), "asked with an empty list too");
            assert_eq!(looked.listed.map(|listed| listed.names), Some(1));
        }
        library.add("Synthetic Movie");
        for ask in &asks {
            assert_eq!(library.folder(ask), gone(&["Synthetic Movie"]));
        }
        assert_eq!(library.listings(), 9);
        // A file in its place is not the folder.
        fs::write(library.scratch.0.join(BY_HAND), "").unwrap();
        assert_eq!(library.folder(&asks[0]), gone(&["Synthetic Movie"]));
    }

    /// A picked folder that the metadata read did not find and the listing does is there: a share can say NotFound
    /// for a moment.
    #[test]
    fn a_picked_folder_that_the_listing_finds_is_used() {
        let library = Library::with(&[BY_HAND, SAME_ID, "Stand-in Show (2011)"]);
        fs::create_dir(library.scratch.0.join("Stand-in Show (2011)").join("Season 1")).unwrap();
        let reading = Arc::new(Mutex::new(PathBuf::new()));
        let listing = super::Library { shares: Arc::clone(&library.shares) as _, root: library.root(), reading };
        let listed = |ask: &Ask, name: &str, how| list(&listing, ask, Some((name.to_string(), how))).unwrap();
        let asked = earlier(None, &[BY_HAND, "Synthetic Movie"], true);
        let ask = Ask { answer: use_folder(BY_HAND), earlier: Some(asked), ..library.film() };
        let looked = listed(&ask, BY_HAND, Some(FolderHow::Answer));
        let used = earlier(Some((BY_HAND, FolderHow::Answer)), &[BY_HAND, "Synthetic Movie"], false);
        assert_eq!(looked.folder, Some(used));
        assert_eq!(looked.listed.map(|listed| listed.names), Some(3));
        let show = listed(&library.show(), "Stand-in Show (2011)", Some(FolderHow::Remembered)).folder.unwrap();
        assert_eq!((show.how, names(&show)), (Some(FolderHow::Remembered), vec!["Stand-in Show (2011)"]));
        assert_eq!((show.gone, show.open, show.seasons), (None, false, [(1, "Season 1".to_string())].into()));
    }

    #[test]
    fn a_folder_that_was_found_gone_is_asked_about_until_it_is_answered() {
        let library = Library::with(&["Watched already"]);
        let asked = WorkFolder { gone: Some(SAME_ID.to_string()), ..earlier(None, &[], true) };
        let ask = Ask { earlier: Some(asked.clone()), ..library.film() };
        assert_eq!(library.folder(&ask), asked, "approved without an answer");
        library.add(BY_HAND);
        let found = WorkFolder { gone: Some(SAME_ID.to_string()), ..earlier(None, &[BY_HAND], true) };
        assert_eq!(library.folder(&ask), found);
        let back = WorkFolder { gone: Some(BY_HAND.to_string()), ..asked };
        let ask = Ask { earlier: Some(back), ..library.film() };
        assert_eq!(library.folder(&ask), earlier(None, &[BY_HAND], true), "it has its name back");
    }

    #[test]
    fn only_a_folder_that_can_be_filed_into_is_offered() {
        let padded = |length: usize| format!("{BY_HAND} [{}]", "x".repeat(length - BY_HAND.len() - 3));
        let (longest, too_long) = (padded(160), padded(161));
        assert_eq!((longest.len(), too_long.len()), (160, 161));
        let library = Library::with(&[&longest, &too_long, ".Synthetic Movie (2001)", ".lazymkv-partial"]);
        fs::write(library.scratch.0.join(BY_HAND), "a file named like the film").unwrap();
        #[cfg(unix)]
        {
            library.add("Synthetic Movie (2001).");
            library.add("Synthetic Movie (2001) ");
            library.add("Synthetic Movie: (2001)");
            library.add("Elsewhere");
            let (to, link) = (library.scratch.0.join("Elsewhere"), library.scratch.0.join("Synthetic Movie"));
            std::os::unix::fs::symlink(to, link).unwrap();
        }
        assert_eq!(offered(&library), [longest]);
        #[cfg(unix)]
        for name in ["Synthetic Movie", BY_HAND] {
            let folder = library.folder(&Ask { answer: use_folder(name), ..library.film() });
            assert_eq!(folder.gone.as_deref(), Some(name), "neither a link nor a file is the folder");
        }
    }

    /// Names alone are read: no folder is opened.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_opened_is_still_offered() {
        use std::os::unix::fs::PermissionsExt;
        let library = Library::with(&[BY_HAND]);
        let path = library.scratch.0.join(BY_HAND);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        let found = offered(&library);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(found, [BY_HAND]);
    }

    #[test]
    fn five_thousand_folders_cost_one_listing() {
        let library = Library::with(&[BY_HAND]);
        for n in 0..5_000 {
            fs::create_dir(library.scratch.0.join(format!("Another Film {n} (1999)"))).unwrap();
        }
        let looked = library.look(&library.film());
        assert_eq!(looked.folder, Some(earlier(None, &[BY_HAND], true)));
        assert_eq!(looked.listed.map(|listed| listed.names), Some(5_001));
        assert_eq!(library.listings(), 1);
        assert_eq!(library.shares.listings(library.scratch.0.join(BY_HAND).to_str().unwrap()), 0);
    }

    #[test]
    fn a_shows_folder_brings_its_season_folders() {
        let library = Library::with(&["Stand-in Show (2011)"]);
        let show = library.scratch.0.join("Stand-in Show (2011)");
        for season in ["season 1", "Season 02 [tvdbid-5]", "Specials", "Extras"] {
            fs::create_dir(show.join(season)).unwrap();
        }
        fs::write(show.join("Season 3"), "a file").unwrap();
        let asked = library.folder(&library.show());
        assert_eq!((names(&asked), asked.open), (vec!["Stand-in Show (2011)"], true));
        assert!(asked.seasons.is_empty(), "no folder is opened before it is picked");
        assert_eq!(library.shares.listings(show.to_str().unwrap()), 0);
        let used = library.folder(&Ask { answer: use_folder("Stand-in Show (2011)"), ..library.show() });
        let seasons = [(0, "Specials"), (1, "season 1"), (2, "Season 02 [tvdbid-5]")];
        assert_eq!(used.seasons, seasons.map(|(season, name)| (season, name.to_string())).into());
        let library = Library::with(&["Old Name [tmdbid-900201]"]);
        fs::create_dir(library.scratch.0.join("Old Name [tmdbid-900201]").join("Season 1")).unwrap();
        let used = library.folder(&library.show());
        assert_eq!((used.how, used.seasons), (Some(FolderHow::Id), [(1, "Season 1".to_string())].into()));
    }

    #[test]
    fn a_library_that_cannot_be_read_is_an_error_and_never_no_folder() {
        let library = Library::with(&[]);
        let root = library.scratch.0.join("Movies");
        fs::write(&root, "a file").unwrap();
        let shares: Arc<dyn ShareConnector> = Arc::clone(&library.shares) as _;
        let refused = look(&shares, &Ask { root: root.to_str().unwrap().to_string(), ..library.film() }).unwrap_err();
        let sentence = format!("the library folder {}", root.display());
        assert!(refused.message.starts_with(&sentence) && !refused.timed_out, "{refused:?}");
    }

    #[test]
    fn a_library_that_does_not_answer_is_told_apart_and_named() {
        let limit = Duration::from_millis(300);
        let bounded = |library: &Library| -> Arc<dyn ShareConnector> {
            Arc::new(Bounded::new(Arc::clone(&library.shares) as _, limit))
        };
        let named = |path: PathBuf| Unlisted {
            message: format!("{} did not answer within 0.3 s", path.display()),
            timed_out: true,
        };
        let library = Library::with(&[BY_HAND]);
        let gate = library.shares.stall_listings(&library.root());
        assert_eq!(look(&bounded(&library), &library.film()), Err(named(library.scratch.0.join(NAMERS))));
        gate.release();
        // Of a show's folder that the listing found, the season folders are listed last.
        let library = Library::with(&["Old Name [tmdbid-900201]"]);
        let show = library.scratch.0.join("Old Name [tmdbid-900201]");
        let gate = library.shares.stall_listings(show.to_str().unwrap());
        assert_eq!(look(&bounded(&library), &library.show()), Err(named(show)));
        gate.release();
    }

    /// A share that drops once, just before `folder` is listed for the first time, so nothing is found there. At the
    /// next `reach` it answers, and has the folder again, unless it is `away`.
    struct Drops {
        folder: PathBuf,
        away: Option<&'static str>,
        dropped: AtomicBool,
    }

    impl Drops {
        /// The look of `ask` through a share that drops at `folder`.
        fn look(folder: &Path, away: Option<&'static str>, ask: &Ask) -> Result<Look, Unlisted> {
            let shares = Drops { folder: folder.to_path_buf(), away, dropped: AtomicBool::new(false) };
            look(&(Arc::new(shares) as Arc<dyn ShareConnector>), ask)
        }

        fn elsewhere(&self) -> PathBuf {
            self.folder.with_file_name("elsewhere")
        }
    }

    impl ShareConnector for Drops {
        fn reach(&self, _root: &str) -> Reach {
            if let Some(why) = self.away {
                return Reach::Unreachable(why.to_string());
            }
            fs::rename(self.elsewhere(), &self.folder).unwrap();
            Reach::Reachable
        }

        fn free_bytes(&self, _root: &str) -> io::Result<u64> {
            Ok(u64::MAX)
        }

        fn volume(&self, _root: &str) -> Option<String> {
            None
        }

        fn before_listing(&self, dir: &Path) {
            if dir == self.folder && !self.dropped.swap(true, Ordering::SeqCst) {
                fs::rename(&self.folder, self.elsewhere()).unwrap();
            }
        }

        fn try_login(&self, share: &str, _: &str, _: &str) -> Result<(), (NoReach, String)> {
            panic!("a login was tried at {share}")
        }
    }

    /// The film's folder by hand in a root of its own, and a show's folder with one season in another, each with what
    /// looks for it.
    fn film_and_show(library: &Library) -> [(PathBuf, Ask); 2] {
        library.add("Movies/Synthetic Movie (2001)");
        library.add("Shows/Old Name [tmdbid-900201]/season 1");
        let [movies, shows] = ["Movies", "Shows"].map(|name| library.scratch.0.join(name));
        let below = |root: &Path, ask: Ask| Ask { root: root.to_str().unwrap().to_string(), ..ask };
        let (film, show) = (below(&movies, library.film()), below(&shows, library.show()));
        [(movies, film), (shows.join("Old Name [tmdbid-900201]"), show)]
    }

    /// A share that drops for a moment has none of its folders, its root included, and may answer again right after
    /// that: the folder is read once more before the library counts as one without it.
    #[test]
    fn a_folder_that_a_dropped_share_did_not_have_is_read_again() {
        let library = Library::with(&[]);
        let [(root, film), (shows_own, show)] = film_and_show(&library);
        let looked = Drops::look(&root, None, &film).unwrap();
        assert_eq!(looked.folder, Some(earlier(None, &[BY_HAND], true)));
        assert_eq!(looked.listed.map(|listed| listed.names), Some(1));
        // The season folders of a show's folder, too: without them a second season folder is made.
        let looked = Drops::look(&shows_own, None, &show).unwrap();
        assert_eq!(looked.folder.unwrap().seasons, BTreeMap::from([(1, "season 1".to_string())]));
    }

    /// While the share does not answer, a folder that is not found is as one that gave no answer in time.
    #[test]
    fn a_folder_that_is_not_there_while_the_share_is_away_is_no_missing_folder() {
        let library = Library::with(&[]);
        for (folder, ask) in film_and_show(&library) {
            let message = format!("the library share holding {} does not answer (cable out)", ask.root);
            let looked = Drops::look(&folder, Some("cable out"), &ask);
            assert_eq!(looked, Err(Unlisted { message, timed_out: true }), "{}", folder.display());
        }
    }

    /// The film's entry by the job `job`.
    fn by(job: &str, id: i64, folder: Option<&str>) -> StoredFolder {
        StoredFolder { job: job.to_string(), ..Library::with(&[]).entry(id, "Synthetic Movie", folder) }
    }

    fn work(id: i64) -> Option<TmdbIdentity> {
        Some(TmdbIdentity { kind: TmdbKind::Movie, id })
    }

    /// LF-R12: one entry for each film, whatever library root the old one is for.
    #[test]
    fn a_filing_replaces_the_entry_of_its_film_alone() {
        let other = by("def-1", 900002, Some("Another"));
        let show = StoredFolder { kind: TmdbKind::Tv, ..by("def-1", 900001, Some("Stand-in Show")) };
        let elsewhere = StoredFolder { root: "/srv/other".to_string(), ..by("def-1", 900001, None) };
        for old in [by("def-1", 900001, Some(SAME_ID)), by("def-1", 900001, None), elsewhere] {
            let mut entries = vec![old, other.clone(), show.clone()];
            let new = by("abc-1", 900001, Some(BY_HAND));
            note_filing(&mut entries, "abc-1", work(900001), Some(new.clone()), false);
            assert_eq!(entries, [other.clone(), show.clone(), new]);
        }
    }

    #[test]
    fn an_entry_that_says_new_already_stays_with_its_job() {
        let root = Library::with(&[]).root();
        let said = StoredFolder { root: root.clone(), ..by("def-1", 900001, None) };
        let new = StoredFolder { root, ..by("abc-1", 900001, None) };
        let mut entries = vec![said.clone()];
        note_filing(&mut entries, "abc-1", work(900001), Some(new.clone()), false);
        assert_eq!(entries, [said]);
        let elsewhere = StoredFolder { root: "/srv/other".to_string(), ..by("def-1", 900001, None) };
        let mut entries = vec![elsewhere];
        note_filing(&mut entries, "abc-1", work(900001), Some(new.clone()), false);
        assert_eq!(entries, [new], "under another root it says nothing");
    }

    /// Filed again where it was: what was said or forgotten since stays. Unless the job was another film's until now:
    /// that entry of its own goes, and this film's takes its place.
    #[test]
    fn a_job_filed_again_says_nothing_new_unless_it_was_corrected() {
        let own = by("abc-1", 900001, Some(BY_HAND));
        for since in [vec![], vec![by("def-1", 900001, None)]] {
            let mut entries = since.clone();
            note_filing(&mut entries, "abc-1", work(900001), Some(own.clone()), true);
            assert_eq!(entries, since);
        }
        let of_the_other_film = by("abc-1", 900002, Some(BY_HAND));
        for (corrected_to, entry, left) in [
            (work(900001), Some(own.clone()), vec![own.clone()]),
            (work(900001), None, vec![]),
            (None, None, vec![]),
        ] {
            let mut entries = vec![of_the_other_film.clone()];
            note_filing(&mut entries, "abc-1", corrected_to, entry, true);
            assert_eq!(entries, left);
        }
    }

    /// A filing in another folder that was cut short goes on with every earlier file moved already. What the job said
    /// of the folder it has left is then replaced. What it said of this one stays as it is, and so does another job's
    /// entry.
    #[test]
    fn a_job_filed_again_replaces_what_it_said_of_a_folder_it_has_left() {
        let root = Library::with(&[]).root();
        let said_by = |job: &str, folder| StoredFolder { root: root.clone(), ..by(job, 900001, folder) };
        let elsewhere = StoredFolder { root: "/srv/other".to_string(), ..said_by("abc-1", None) };
        let new = StoredFolder { time_unix: 9, ..said_by("abc-1", None) };
        for left in [said_by("abc-1", Some(BY_HAND)), elsewhere] {
            let mut entries = vec![left];
            note_filing(&mut entries, "abc-1", work(900001), Some(new.clone()), true);
            assert_eq!(entries, [new.clone()]);
        }
        for stays in [said_by("abc-1", None), said_by("def-1", Some(BY_HAND))] {
            let mut entries = vec![stays.clone()];
            note_filing(&mut entries, "abc-1", work(900001), Some(new.clone()), true);
            assert_eq!(entries, [stays]);
        }
    }

    #[test]
    fn two_files_are_in_one_folder_as_a_share_takes_names() {
        let root = r"\\media-host\share\Movies";
        let same = |a: &str, b: &str| in_one_folder(root, &format!(r"{root}\{a}"), &format!(r"{root}\{b}"));
        assert!(same(r"Synthetic Movie (2001)\a.mkv", r"synthetic movie (2001)\b.mkv"));
        assert!(same(r"SYNTHÈSE ÉTÉ (2001)\a.mkv", r"Synthèse été (2001)\b.mkv"), "not only A to Z");
        assert!(same(r"Stand-in Show\Season 01\a.mkv", r"Stand-in Show\Specials\b.mkv"));
        assert!(same(r"Synthetic Movie\a.mkv", r"Synthetic Movie {edition-Long Cut}\b.mkv"));
        assert!(!same(r"Synthetic Movie (2001)\a.mkv", r"Synthetic Movie\a.mkv"));
        let path = |root: &str| format!("{root}/Synthetic Movie/a.mkv");
        assert!(in_one_folder("/srv/media/Movies/", &path("/srv/media/Movies"), &path("/srv/media/Movies")));
        assert!(!in_one_folder("/srv/media/Movies", &path("/srv/old"), &path("/srv/media/Movies")));
        assert!(!in_one_folder("/srv/media/Movies", &path("/srv/old"), &path("/srv/old")), "neither is under the root");
    }
}
