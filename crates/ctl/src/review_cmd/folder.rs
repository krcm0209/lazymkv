//! The folder question of `lazymkvctl review` (the library folders plan, Task 5; LF-R4, LF-R6, LF-R14): which folder
//! of the library a film or show goes in, and where its answer is shown.

use lazymkv_core::folders::FolderAnswer;
use lazymkv_core::review_doc::{self, PointKind, FOLDER_ID};

use super::Session;

/// What the owner typed at the folder question.
pub(super) enum Foldered {
    /// A number of the list or `new`, as `review_doc::answers_of` reads it; Enter's number too.
    Word(String),
    /// Enter where it takes no folder: the question stays open, or the folder stays as it is.
    Enter,
    /// The input ended.
    Ended,
}

impl Session<'_> {
    /// Whether the sheet's folder point takes an answer: it is there, open or closed, and the engine looked in the
    /// library. Never at a hold after the copy, which asks no folder.
    pub(super) fn asks_folder(&self) -> bool {
        !self.after_copy() && self.doc.points.iter().any(|point| point.kind == PointKind::Folder && point.answerable)
    }

    /// Whether the sheet holds the job for its folder, also where the point takes no answer.
    pub(super) fn folder_is_open(&self) -> bool {
        self.doc.points.iter().any(|point| point.kind == PointKind::Folder && !point.reasons.is_empty())
    }

    /// Whether the folder is still open once `words` are sent: the sheet asks for it and they name none. The open
    /// folder of a sheet built for another film than the one given says nothing of that film's. Where the point takes
    /// no answer the approval looks in the library again, so what it finds is not known here.
    pub(super) fn folder_left_open(&self, words: &[(String, String)]) -> bool {
        let its_sheet = self.picked.is_none_or(|picked| self.built.identity == Some(picked));
        self.asks_folder() && self.folder_is_open() && its_sheet && !words.iter().any(|(id, _)| id == FOLDER_ID)
    }

    /// The folder question where the sheet has one, as the (ID, word) of an answer to send. Some(None) when nothing is
    /// asked, for Enter where it takes no folder, and for the folder a filed job is in, which goes into `confirmed`.
    /// None when the input ended.
    pub(super) fn folder_word(&mut self) -> Option<Option<(String, String)>> {
        if !self.asks_folder() {
            return Some(None);
        }
        match self.ask_folder() {
            Foldered::Word(word) if self.folder.is_some() => Some(Some((FOLDER_ID.to_string(), word))),
            Foldered::Word(word) => {
                self.confirmed.push((FOLDER_ID.to_string(), word));
                Some(None)
            }
            Foldered::Enter => Some(None),
            Foldered::Ended => None,
        }
    }

    /// Asks `review_doc::folder_question` until the owner types an answer that core reads, or Enter; a wrong one is
    /// refused in core's words. Enter gives the number the question shows, which the user did not name (KP3-E1). The
    /// folder answered is kept in `folder`.
    fn ask_folder(&mut self) -> Foldered {
        loop {
            let _ = writeln!(self.out, "{}", review_doc::folder_question(&self.doc));
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Foldered::Ended };
            let word = match (typed.is_empty(), review_doc::folder_by_enter(&self.doc)) {
                (true, Some(at)) => (at + 1).to_string(),
                (true, None) => return Foldered::Enter,
                (false, _) if typed.eq_ignore_ascii_case("new") => "new".to_string(),
                (false, _) => typed.clone(),
            };
            match review_doc::answers_of(&self.doc, &[(FOLDER_ID.to_string(), word.clone())]) {
                Ok(answers) => {
                    if typed.is_empty() {
                        self.by_enter.insert(FOLDER_ID.to_string());
                    }
                    self.folder = answers.overrides.folder;
                    return Foldered::Word(word);
                }
                Err(refusal) => {
                    let _ = writeln!(self.out, "{refusal}");
                }
            }
        }
    }

    /// Sentence 4: the folder answered, as the list before the last question and the one-line form show it. None when
    /// none was.
    pub(super) fn folder_line(&self) -> Option<String> {
        self.folder.as_ref().map(|folder| match folder {
            FolderAnswer::Use(name) => format!("  the folder: {}", review_doc::shown_text(name)),
            FolderAnswer::New => "  the folder: a new one".to_string(),
        })
    }

    /// Whether the folder answered is another than the one the sheet's paths are in: `DocFolder.using`, else the
    /// namer's own.
    pub(super) fn folder_moved(&self) -> bool {
        let using = self.doc.folder.as_ref().and_then(|folder| folder.using.as_ref());
        match &self.folder {
            Some(FolderAnswer::Use(name)) => using != Some(name),
            Some(FolderAnswer::New) => using.is_some(),
            None => false,
        }
    }

    /// Whether the job leaves the paths the sheet shows for it once the folder answered is used: it is another one than
    /// theirs, or one for another film or show than the job's own, whose paths they are.
    pub(super) fn leaves_its_paths(&self) -> bool {
        self.folder_moved() || (self.folder.is_some() && self.built.identity != self.doc.identity.tmdb)
    }
}

/// The last part of `path`, which the engine may have written with either separator.
pub(super) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}
