use lazymkv_core::naming::cut_name;
use lazymkv_core::review_doc::{self, Item, ItemKind, IDENTITY_ID};

use crate::argument_error;

use super::identity::Identified;
use super::one_line::one_line;
use super::{
    Session, CUT_NAME, DISCARD_THE_JOB, FILE_IT_AGAIN, FILE_IT_NOW, NOT_A_CHOICE, NO_CHANGE_FILED, NO_PLAIN_LINE,
    NO_TITLE_ANSWERED,
};

/// What the owner typed at an item's question.
enum Asked {
    /// A letter of the item's: the answer word it stands for; for a title's `c`, `cut <name>`.
    Word(String),
    /// Enter: the item keeps what it stands as.
    Enter,
    /// The input ended.
    Ended,
}

/// What the owner typed at the last question.
enum Verdict {
    File,
    NotYet,
    Discard,
    Ended,
}

impl Session<'_> {
    /// The sheet, a question per open item in the sheet's order, then `FILE_IT_NOW` (`FILE_IT_AGAIN` for a filed job,
    /// which is asked only when an answer changes an item, and offers no discard; ruling T33-R13). A filed job that
    /// cannot be filed again is shown and not asked. A job held after its copy is asked its identity and its titles
    /// only, which are its sheet's points, and no last question: with no title answered it gets `NO_TITLE_ANSWERED`
    /// (sentence 20) and nothing is sent, else its answers are sent (T36-R10).
    pub(super) fn guided(mut self) -> i32 {
        self.print_sheet();
        if self.filed() && self.doc.cannot_refile.is_some() {
            return 0;
        }
        if self.doc.only_discard.is_some() {
            return self.only_discard();
        }
        let mut words: Vec<(String, String)> = Vec::new();
        let mut identity: Option<String> = None;
        // The identity is asked before the titles and the tracks (T34-R17).
        if self.asks_identity() {
            match self.ask_identity() {
                Identified::Word(word, film) => {
                    words.push((IDENTITY_ID.to_string(), word));
                    identity = Some(film);
                }
                Identified::Enter => {}
                Identified::Ended => return self.nothing_changed(),
                Identified::Failed(code) => return code,
            }
        }
        let mut named: Option<String> = None;
        // The titles the owner has said are not wanted: their tracks are not asked (T34-R17).
        let mut not_wanted: Vec<String> = Vec::new();
        for (key, item) in self.questions() {
            let is_title = item.kind == ItemKind::Title;
            if !is_title && not_wanted.contains(&key) {
                continue;
            }
            // The sheet names no title, so a job with several says which one the questions that follow are about. A
            // title's own question names it.
            if !is_title && self.doc.titles.len() > 1 && named.as_deref() != Some(key.as_str()) {
                let _ = writeln!(self.out, "{}", self.title_line(&key));
                named = Some(key.clone());
            }
            let word = match self.ask_item(&item) {
                Asked::Word(word) => word,
                Asked::Enter => item.stands.clone(),
                Asked::Ended => return self.nothing_changed(),
            };
            if word != item.stands {
                words.push((item.id.clone(), word.clone()));
            }
            if is_title && word == "not_wanted" {
                not_wanted.push(key);
            }
        }
        if self.filed() && words.is_empty() {
            let _ = writeln!(self.out, "{NO_CHANGE_FILED}");
            return 0;
        }
        // At a hold after the copy nothing is extracted until a title is answered (sentence 20, T36-R10).
        let title_answered = |item: &Item| item.kind == ItemKind::Title && words.iter().any(|(id, _)| *id == item.id);
        if self.after_copy() && !self.questions().iter().any(|(_, item)| title_answered(item)) {
            let _ = writeln!(self.out, "{NO_TITLE_ANSWERED}");
            return 0;
        }
        self.print_answers(&words, identity.as_deref());
        let mut unanswered = Vec::new();
        if !self.after_copy() {
            unanswered = self.unanswered_points(&words);
            unanswered.extend(self.unanswered_collisions(&words).iter().map(|path| format!("the file at {path}")));
        }
        for what in &unanswered {
            let _ = writeln!(self.out, "Not answered: {what}. Filing now would hold the job again.");
        }
        // A job held after its copy is not asked "File it now?": its answered titles are sent (T36-R10).
        let verdict = if self.after_copy() { Verdict::File } else { self.ask_file_it() };
        match verdict {
            Verdict::File => {}
            Verdict::NotYet | Verdict::Ended => return self.nothing_changed(),
            Verdict::Discard => return self.discard(),
        }
        let answers = match review_doc::answers_of(&self.doc, &words) {
            Ok(answers) => answers,
            Err(message) => return argument_error(self.err, "review", &message),
        };
        match one_line(&self.job, &self.in_document_order(words)) {
            Some(line) => {
                let _ = writeln!(self.out, "To give these answers again without the questions:");
                let _ = writeln!(self.out, "{line}");
            }
            None => {
                let _ = writeln!(self.out, "{NO_PLAIN_LINE}");
            }
        }
        self.send(&answers, &unanswered)
    }

    /// A TV job cannot be filed yet, so its only question is whether to discard it (sentence 10, T34-R10). A filed job
    /// is never discarded from here, so it is only shown.
    fn only_discard(&mut self) -> i32 {
        if self.filed() {
            return 0;
        }
        loop {
            let _ = writeln!(self.out, "{DISCARD_THE_JOB}");
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return self.nothing_changed() };
            match typed.to_lowercase().as_str() {
                "x" => return self.discard(),
                "n" | "no" | "" => return self.nothing_changed(),
                _ => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }

    /// The items to ask about, each with its title's key, in the sheet's order: those of the points this sheet
    /// answers. A point it does not answer, or that has no item (the rip point; a collision point whose path holds
    /// nothing now), is shown and not asked. The identity has no item: `ask_identity` asks it before these.
    pub(super) fn questions(&self) -> Vec<(String, Item)> {
        let items = self.doc.titles.iter().flat_map(|title| title.items.iter().map(move |item| (&title.key, item)));
        let asked = self.doc.points.iter().filter(|point| point.answerable).flat_map(|point| &point.items);
        asked
            .filter_map(|id| items.clone().find(|(_, item)| &item.id == id))
            .map(|(key, item)| (key.clone(), item.clone()))
            .collect()
    }

    /// The line that names title `key` before its questions: the key the sheet's points are made from, and the file
    /// name of the `Files as:` line the sheet shows for it.
    pub(super) fn title_line(&self, key: &str) -> String {
        let file = self
            .doc
            .titles
            .iter()
            .find(|title| title.key == key)
            .and_then(|title| title.final_path.as_deref())
            .and_then(|path| path.rsplit(['/', '\\']).next());
        match file {
            Some(file) => format!("Title {key} (files as {file}):"),
            None => format!("Title {key}:"),
        }
    }

    /// Asks `item`'s question until the owner types a letter it offers, or Enter.
    fn ask_item(&mut self, item: &Item) -> Asked {
        loop {
            let _ = writeln!(self.out, "{}", review_doc::question(item));
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Asked::Ended };
            if typed.is_empty() {
                return Asked::Enter;
            }
            // A title's `c` is no word of its own: the cut's name follows it (sentence 6).
            let offers_cut = item.answers.iter().any(|answer| answer == "cut");
            if item.kind == ItemKind::Title && typed.eq_ignore_ascii_case("c") && offers_cut {
                return match self.ask_cut_name() {
                    Some(name) => Asked::Word(format!("cut {name}")),
                    None => Asked::Ended,
                };
            }
            match review_doc::letter_word(item, &typed.to_lowercase()) {
                Some("replace") => match self.confirm_replace(item) {
                    Some(true) => return Asked::Word("replace".to_string()),
                    Some(false) => {}
                    None => return Asked::Ended,
                },
                Some(word) => return Asked::Word(word.to_string()),
                None => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }

    /// The name of a cut, asked (sentence 6) until the owner types one that `naming::cut_name` takes: 1 to 32
    /// characters. The name is returned as `cut_name` gives it. None when the input ended.
    fn ask_cut_name(&mut self) -> Option<String> {
        loop {
            let _ = writeln!(self.out, "{CUT_NAME}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if let Ok(name) = cut_name(&typed) {
                return Some(name);
            }
        }
    }

    /// Whether the owner typed the word `replace` for `item`; None when the input ended.
    fn confirm_replace(&mut self, item: &Item) -> Option<bool> {
        let path = item.path.as_deref().unwrap_or(&item.describe);
        let _ = writeln!(
            self.out,
            "Replace moves the file now at {path} into this job's replaced folder (kept until its retention ends) \
             and files this film there. Type replace to go on, or anything else to choose again:"
        );
        let _ = self.out.flush();
        let typed = self.read_line()?;
        if typed != "replace" {
            let _ = writeln!(self.out, "Not replaced.");
        }
        Some(typed == "replace")
    }

    /// Asks `FILE_IT_NOW` (`FILE_IT_AGAIN` for a filed job, where `x` is not a choice) until the owner types one of its
    /// letters, or Enter, which is "not yet" (ruling T32-E29).
    fn ask_file_it(&mut self) -> Verdict {
        let filed = self.filed();
        loop {
            let _ = writeln!(self.out, "{}", if filed { FILE_IT_AGAIN } else { FILE_IT_NOW });
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Verdict::Ended };
            match typed.to_lowercase().as_str() {
                "y" | "yes" => return Verdict::File,
                "n" | "no" | "" => return Verdict::NotYet,
                "x" if !filed => return Verdict::Discard,
                _ => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }
}
