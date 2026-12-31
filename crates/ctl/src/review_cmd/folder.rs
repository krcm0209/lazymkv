//! The folder question of `lazymkvctl review` (the library folders plan, Task 5; LF-R4, LF-R6, LF-R14): which folder
//! of the library a film or show goes in, and where its answer is shown.

use lazymkv_core::folders::FolderAnswer;
use lazymkv_core::review_doc::{self, PointKind, FOLDER_ID};

use super::{Session, Stop};

impl Session<'_> {
    /// Whether the sheet's folder point takes an answer: it is there, open or closed, and the engine looked in the
    /// library. Never at a hold after the copy, which asks no folder.
    pub(super) fn asks_folder(&self) -> bool {
        !self.after_copy() && self.is_asked(FOLDER_ID)
    }

    /// Whether the sheet holds the job for its folder, also where the point takes no answer.
    pub(super) fn folder_is_open(&self) -> bool {
        let doc = self.flow.doc();
        doc.points.iter().any(|point| point.kind == PointKind::Folder && review_doc::is_open(doc, point))
    }

    /// Asks `review_doc::folder_question` where the sheet has the question, until the owner types an answer that core
    /// reads, or Enter; a wrong one is refused in core's words. Enter gives the number that the question shows, which
    /// the user did not name (KP3-E1); where it shows none the question stays open, or the folder stays as it is.
    pub(super) fn ask_folder(&mut self) -> Result<(), Stop> {
        if !self.asks_folder() {
            return Ok(());
        }
        loop {
            let _ = writeln!(self.out, "{}", review_doc::folder_question(self.flow.doc()));
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if typed.is_empty() {
                if review_doc::folder_by_enter(self.flow.doc()).is_some() {
                    // What Enter takes there is the question's proposal, so it is not refused.
                    let _ = self.flow.accept(FOLDER_ID);
                }
                return Ok(());
            }
            let word = if typed.eq_ignore_ascii_case("new") { "new".to_string() } else { typed };
            match self.flow.answer_typed(&[(FOLDER_ID.to_string(), word)]) {
                Ok(()) => return Ok(()),
                Err(refusal) => {
                    let _ = writeln!(self.out, "{refusal}");
                }
            }
        }
    }

    /// Sentence 4: the folder answered, as the list before the last question and the one-line form show it. None when
    /// none was.
    pub(super) fn folder_line(&self) -> Option<String> {
        self.flow.folder().map(|folder| match folder {
            FolderAnswer::Use(name) => format!("  the folder: {}", review_doc::shown_text(&name)),
            FolderAnswer::New => "  the folder: a new one".to_string(),
        })
    }
}

/// The last part of `path`, which the engine may have written with either separator.
pub(super) fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}
