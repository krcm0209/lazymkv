use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::naming::cut_name;
use lazymkv_core::review_doc::{self, Item, ItemKind, IDENTITY_ID};
use lazymkv_core::review_tv;

use crate::argument_error;

use super::episodes::Stop;
use super::folder::file_name;
use super::identity::{kind_word, Identified};
use super::one_line::one_line;
use super::{
    is_no_main_title, Session, CUT_NAME, FILE_IT_AGAIN, FILE_IT_NOW, NOT_A_CHOICE, NO_CHANGE_FILED, NO_LINE_AGAIN,
    NO_PLAIN_LINE, NO_TITLE_ANSWERED,
};

/// What the owner typed at an item's question.
pub(super) enum Asked {
    /// A letter of the item's: the answer word it stands for; for a title's `c`, `cut <name>`.
    Word(String),
    /// Enter: the item keeps what it stands as.
    Enter,
    /// `e` at a grouped point's first question: each title of the group is asked by itself (T43-R19).
    Each,
    /// The input ended.
    Ended,
}

/// What the owner typed at a cut's name prompt.
enum CutName {
    Named(String),
    /// Enter on an empty name: the title's question is asked again.
    Back,
    Ended,
}

/// What the owner typed at the last question.
pub(super) enum Verdict {
    File,
    NotYet,
    Discard,
    /// `r`, then `y`: discard the job and remember the identity the sheet is built for (T43-R23).
    Remember,
    Ended,
}

impl Session<'_> {
    /// The sheet, a question per open item in the sheet's order, then `FILE_IT_NOW` (`FILE_IT_AGAIN` for a filed job,
    /// which is asked only when an answer changes an item, and offers no discard; ruling T33-R13). A filed job that
    /// cannot be filed again is shown and not asked. A job held after its copy is asked its identity and its titles
    /// only, which are its sheet's points, and no last question: with no title answered it gets `NO_TITLE_ANSWERED`
    /// (sentence 20) and nothing is sent, else its answers are sent (T36-R10). A show's copy hold is asked the show,
    /// the season, the first episode where its sheet asks it (PU-15) and each line by `guided_show` (T44-R21), and a
    /// film picked there is asked the film's questions below. On a film's sheet, except at that hold, another film
    /// picked asks the sheet again for it before the next question (`settle_the_sheet`; T44-E7, PU-1); for a filed job
    /// that is a change, and one that cannot be filed again by then is asked nothing more. The folder is asked before
    /// the titles (`folder_word`); a file in the way at a path the job then leaves is not asked about. A film held for
    /// its length whose identity is not asked is told once, before the first question, how to name another
    /// (`say_how_to_name_another_film`).
    pub(super) fn guided(mut self) -> i32 {
        self.print_sheet();
        if self.filed() && self.doc.cannot_refile.is_some() {
            return 0;
        }
        self.say_how_to_name_another_film();
        let mut words: Vec<(String, String)> = Vec::new();
        let mut identity: Option<String> = None;
        let mut picked = None;
        // The identity is asked before the titles and the tracks (T34-R17).
        if self.asks_identity() {
            match self.ask_identity() {
                Identified::Word(word, film, chosen) => {
                    words.push((IDENTITY_ID.to_string(), word));
                    identity = Some(film);
                    picked = Some(chosen);
                }
                Identified::Enter => {}
                Identified::Ended => return self.nothing_changed(),
                Identified::Failed(code) => return code,
            }
        }
        // A show's sheet asks its season next, and is asked for again when either answer differs (design part 8.2), and
        // again with the first episode, where it asks for one and a number is typed (PU-15).
        let asked_again = match self.settle_the_sheet(picked) {
            Ok(asked_again) => asked_again,
            Err(Stop::Ended) => return self.nothing_changed(),
            Err(Stop::Failed(code)) => return code,
        };
        if self.filed() && self.doc.cannot_refile.is_some() {
            return 0;
        }
        if self.doc.show.is_some() {
            return self.guided_show(asked_again);
        }
        match self.folder_word() {
            Some(word) => words.extend(word),
            None => return self.nothing_changed(),
        }
        let mut named: Option<String> = None;
        // The titles the owner has said are not wanted, or extras: their tracks are not asked (T34-R17).
        let mut not_wanted: Vec<String> = Vec::new();
        for (key, item) in self.questions() {
            // Nothing is filed at the sheet's paths once a folder is answered that they are not in.
            if item.kind == ItemKind::Collision && self.leaves_its_paths() {
                continue;
            }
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
            let (word, typed) = match self.ask_item(&item) {
                Asked::Word(word) => (word, true),
                Asked::Enter | Asked::Each => (item.stands.clone(), false),
                Asked::Ended => return self.nothing_changed(),
            };
            // A title with a proposal sends the word it was answered with, also one equal to what stands (T44-R7).
            // Only `feature` and `cut` are a proposal: an unknown word from a newer engine is none (`is_proposal`).
            if (typed && !self.stands(&item, &word)) || is_proposal(&item) {
                words.push((item.id.clone(), word.clone()));
            } else if typed {
                self.confirmed.push((item.id.clone(), word.clone()));
            }
            if is_title && is_no_main_title(&word) {
                not_wanted.push(key);
            }
        }
        // The one-line form's test (T33-R13): the job's own film typed again is no change either.
        if self.filed() && !asked_again && self.changes_nothing(&words) {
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
            let said = self.not_answered(what);
            let _ = writeln!(self.out, "{said}");
        }
        self.say_no_folder();
        // A job held after its copy is not asked "File it now?": its answered titles are sent (T36-R10).
        let verdict = if self.after_copy() { Verdict::File } else { self.ask_file_it() };
        match verdict {
            Verdict::File => {}
            Verdict::NotYet | Verdict::Ended => return self.nothing_changed(),
            Verdict::Discard => return self.discard(),
            Verdict::Remember => return self.discard_remembering(),
        }
        let answers = match self.answers_for(&words) {
            Ok(answers) => answers,
            Err(message) => return argument_error(self.err, "review", &message),
        };
        self.print_again(words);
        self.send(&answers, &unanswered)
    }

    /// The line that gives `words` again without the questions, in the document's order (`one_line`), after its
    /// heading; `NO_PLAIN_LINE` when a shell may change them, `NO_LINE_AGAIN` when no line gives the same answers
    /// (`as_typed`). Said before the guided answers are sent, on a film's sheet, a show's and a show's copy hold alike.
    pub(super) fn print_again(&mut self, words: Vec<(String, String)>) {
        let Some(words) = self.as_typed(words) else {
            let _ = writeln!(self.out, "{NO_LINE_AGAIN}");
            return;
        };
        match one_line(&self.job_again(), &self.in_document_order(words)) {
            Some(line) => {
                let _ = writeln!(self.out, "To give these answers again without the questions:");
                let _ = writeln!(self.out, "{line}");
            }
            None => {
                let _ = writeln!(self.out, "{NO_PLAIN_LINE}");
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
    /// name of the `Files as:` line the sheet shows for it. A film's file is named after its folder (LF-R9), so its
    /// name is left out once a folder is answered that the sheet's paths are not in (`leaves_its_paths`).
    pub(super) fn title_line(&self, key: &str) -> String {
        let renamed = self.doc.show.is_none() && self.leaves_its_paths();
        let title = self.doc.titles.iter().find(|title| title.key == key);
        let path = title.and_then(|title| title.final_path.as_deref()).filter(|_| !renamed);
        let file = path.map(file_name);
        match file {
            Some(file) => format!("Title {key} (files as {}):", review_doc::shown_text(file)),
            None => format!("Title {key}:"),
        }
    }

    /// Asks `item`'s question until the owner types a letter it offers, or Enter.
    fn ask_item(&mut self, item: &Item) -> Asked {
        self.ask_item_as(item, &review_doc::question(item), false)
    }

    /// Asks `item` with the question line `line` until the owner types a letter it offers, or Enter; with `each`, the
    /// letter `review_tv::EACH_LETTER` is one too, and gives `Asked::Each` (a grouped point's first question).
    pub(super) fn ask_item_as(&mut self, item: &Item, line: &str, each: bool) -> Asked {
        loop {
            let _ = writeln!(self.out, "{line}");
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Asked::Ended };
            if typed.is_empty() {
                // Enter takes the proposal the line shows (T44-R7); an item without one keeps what stands. The user
                // named nothing by it, but a proposed cut's name is typed (KP3-E1).
                match item.proposed.as_deref().filter(|_| is_proposal(item)) {
                    Some("feature") => {
                        self.by_enter.insert(item.id.clone());
                        return Asked::Word("feature".to_string());
                    }
                    Some("cut") => match self.ask_cut_name() {
                        CutName::Named(name) => return Asked::Word(format!("cut {name}")),
                        CutName::Back => continue,
                        CutName::Ended => return Asked::Ended,
                    },
                    _ => return Asked::Enter,
                }
            }
            if each && typed.eq_ignore_ascii_case(review_tv::EACH_LETTER) {
                return Asked::Each;
            }
            // A title's `c` is no word of its own: the cut's name follows it (sentence 6).
            let offers_cut = item.answers.iter().any(|answer| answer == "cut");
            if item.kind == ItemKind::Title && typed.eq_ignore_ascii_case("c") && offers_cut {
                match self.ask_cut_name() {
                    CutName::Named(name) => return Asked::Word(format!("cut {name}")),
                    CutName::Back => continue,
                    CutName::Ended => return Asked::Ended,
                }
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
    /// characters. The name is given as `cut_name` gives it. Enter on an empty name goes back to the title's question
    /// (T44-R7), for a proposed cut and a typed `c` alike.
    fn ask_cut_name(&mut self) -> CutName {
        loop {
            let _ = writeln!(self.out, "{CUT_NAME}");
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return CutName::Ended };
            if typed.is_empty() {
                return CutName::Back;
            }
            if let Ok(name) = cut_name(&typed) {
                return CutName::Named(name);
            }
        }
    }

    /// Whether the owner typed the word `replace` for `item`; None when the input ended.
    fn confirm_replace(&mut self, item: &Item) -> Option<bool> {
        let path = review_doc::shown_path(item);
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
    /// letters, or Enter, which is "not yet" (ruling T32-E29). Where `remembers` gives an identity, the question is
    /// sentence 17's and offers `r`, which asks its second question: `y` there is `Verdict::Remember`, and `n` or
    /// Enter asks the last question again.
    pub(super) fn ask_file_it(&mut self) -> Verdict {
        let filed = self.filed();
        let remembered = self.remembers();
        let asked = match remembered {
            Some(identity) => file_it_or_remember(identity.kind),
            None if filed => FILE_IT_AGAIN.to_string(),
            None => FILE_IT_NOW.to_string(),
        };
        loop {
            let _ = writeln!(self.out, "{asked}");
            let _ = self.out.flush();
            let Some(typed) = self.read_line() else { return Verdict::Ended };
            match typed.to_lowercase().as_str() {
                "y" | "yes" => return Verdict::File,
                "n" | "no" | "" => return Verdict::NotYet,
                "x" if !filed => return Verdict::Discard,
                "r" if remembered.is_some() => match remembered.map(|identity| self.confirm_remember(identity)) {
                    Some(Some(true)) => return Verdict::Remember,
                    Some(Some(false)) => {}
                    _ => return Verdict::Ended,
                },
                _ => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }

    /// Sentence 17's second question for `identity`; Some(true) only for `y`, None when the input ended.
    fn confirm_remember(&mut self, identity: TmdbIdentity) -> Option<bool> {
        let named = format!("{} {}", kind_word(identity.kind), identity.id);
        let _ = writeln!(self.out, "Discard the job and remember {named}?  y yes   n no     [Enter = n]");
        let _ = self.out.flush();
        let typed = self.read_line()?;
        Some(matches!(typed.to_lowercase().as_str(), "y" | "yes"))
    }
}

/// Whether `item` is a title item with a proposal this lazymkvctl knows (T44-R6): `feature` or `cut`. Any other
/// `proposed` word, from a newer engine, is shown and asked as no proposal.
fn is_proposal(item: &Item) -> bool {
    item.kind == ItemKind::Title && matches!(item.proposed.as_deref(), Some("feature" | "cut"))
}

/// Sentence 17: the last question with `r`, which names the show or the film as `kind` says.
fn file_it_or_remember(kind: TmdbKind) -> String {
    let what = if kind == TmdbKind::Tv { "the show" } else { "the film" };
    format!("File it now?  y yes   n not yet   x discard the job   r discard it and remember {what}     [Enter = n]")
}
