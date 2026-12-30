use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::naming::cut_name;
use lazymkv_core::refusal::Refusal;
use lazymkv_core::review_doc::{self, Item, ItemKind, ReviewWith};
use lazymkv_core::review_flow::{By, Flow, Given};
use lazymkv_core::review_tv;

use crate::argument_error;

use super::folder::file_name;
use super::identity::kind_word;
use super::one_line::one_line;
use super::{
    is_proposal, Session, Stop, CHANGED_MEANWHILE, CUT_NAME, FILE_IT_AGAIN, FILE_IT_NOW, ITS_NEW_SHEET,
    NOT_A_CHOICE, NO_CHANGE_FILED, NO_LINE_AGAIN, NO_PLAIN_LINE, NO_TITLE_ANSWERED,
};

/// What the owner typed at an item's question.
pub(super) enum Asked {
    /// A letter of the item's: the answer word it stands for; for a title's `c`, `cut <name>`.
    Word(String),
    /// Enter: the item keeps what it stands as, or takes the film that is proposed for it.
    Enter,
    /// `e` at a grouped point's first question: each title of the group is asked by itself (T43-R19).
    Each,
}

/// What the owner typed at the last question.
pub(super) enum Verdict {
    File,
    NotYet,
    Discard,
    /// `r`, then `y`: discard the job and remember its film or show (T43-R23).
    Remember,
}

impl Session<'_> {
    /// The sheet and its questions (`ask_the_sheet`). When the engine refuses the answers, or a discard, since the job
    /// was decided again meanwhile, that is said, and the new sheet is printed and asked from its beginning on the same
    /// input, as often as it is needed (the review page's answers, task 8): the answers were given to other questions,
    /// so none is carried over. Without a new sheet the review ends; that nothing was sent is said before the reason,
    /// since the user has just typed the last word.
    pub(super) fn guided(mut self) -> i32 {
        self.print_sheet();
        loop {
            match self.ask_the_sheet() {
                Ok(code) | Err(Stop::Failed(code)) => return code,
                Err(Stop::Ended) => return self.nothing_changed(),
                Err(Stop::JobChanged) => {}
            }
            match self.fetch_sheet(&ReviewWith::default()) {
                Ok(doc) => self.flow = Flow::new(doc),
                Err(failure) => {
                    let _ = writeln!(self.out, "{CHANGED_MEANWHILE}");
                    let _ = self.out.flush();
                    return failure.report(self.err);
                }
            }
            let _ = writeln!(self.out, "{CHANGED_MEANWHILE} {ITS_NEW_SHEET}\n");
            self.print_sheet();
        }
    }

    /// A question per open item in the sheet's order, then `FILE_IT_NOW` (`FILE_IT_AGAIN` for a filed job, which is
    /// asked only when an answer changes an item, and offers no discard; ruling T33-R13). A filed job that cannot be
    /// filed again is shown and not asked. A job held after its copy is asked its identity and its titles only, which
    /// are its sheet's points, and no last question: with no title answered it gets `NO_TITLE_ANSWERED` (sentence 20)
    /// and nothing is sent, else its answers are sent (T36-R10). A show's copy hold is asked the show, the season, the
    /// first episode where its sheet asks it (PU-15) and each line by `guided_show` (T44-R21), and a film picked there
    /// is asked the film's questions below. On a film's sheet, except at that hold, another film picked asks the sheet
    /// again for it before the next question (`settle_the_sheet`; T44-E7, PU-1); for a filed job that is a change, and
    /// one that cannot be filed again by then is asked nothing more. The folder is asked before the titles
    /// (`ask_folder`). A film held for its length whose identity is not asked is told once, before the first question,
    /// how to name another (`say_how_to_name_another_film`). Ok is the exit code.
    fn ask_the_sheet(&mut self) -> Result<i32, Stop> {
        if self.cannot_file_again() {
            return Ok(0);
        }
        self.say_how_to_name_another_film();
        // The identity is asked before the titles and the tracks (T34-R17).
        let film = if self.asks_identity() { self.ask_identity()? } else { None };
        // A show's sheet asks its season next, and is asked for again when either answer differs (design part 8.2), and
        // again with the first episode, where it asks for one and a number is typed (PU-15).
        let asked_again = self.settle_the_sheet()?;
        if self.cannot_file_again() {
            return Ok(0);
        }
        self.ask_folder()?;
        if self.flow.doc().show.is_some() {
            return self.guided_show(asked_again);
        }
        self.ask_items()?;
        // The one-line form's test (T33-R13): the job's own film typed again is no change either.
        if self.filed() && !asked_again && !self.flow.changes() {
            let _ = writeln!(self.out, "{NO_CHANGE_FILED}");
            return Ok(0);
        }
        let said = self.said();
        let is_title = |(id, _): &(String, Given)| self.item(id).is_some_and(|item| item.kind == ItemKind::Title);
        let titles_given = said.iter().any(is_title);
        // At a hold after the copy nothing is extracted until a title is answered (sentence 20, T36-R10).
        if self.after_copy() && !titles_given {
            let _ = writeln!(self.out, "{NO_TITLE_ANSWERED}");
            return Ok(0);
        }
        self.print_answers(&said, film.as_deref());
        let unanswered = self.say_unanswered(titles_given);
        // A job held after its copy is not asked "File it now?": its answered titles are sent (T36-R10).
        let verdict = if self.after_copy() { Verdict::File } else { self.ask_file_it()? };
        match verdict {
            Verdict::File => {}
            Verdict::NotYet => return Ok(self.nothing_changed()),
            Verdict::Discard => return self.discard(),
            Verdict::Remember => return self.discard_remembering(),
        }
        let answers = match self.flow.answers() {
            Ok(answers) => answers,
            Err(refusal) => return Ok(argument_error(self.err, "review", &refusal.message)),
        };
        self.print_again(said);
        self.send(&answers, &unanswered).map_err(|failure| self.stopped_by(failure))
    }

    /// Whether the job is a filed one that cannot be filed again: its sheet ends with why, and nothing is asked.
    fn cannot_file_again(&self) -> bool {
        self.filed() && self.flow.doc().cannot_refile.is_some()
    }

    /// Says before the last question what is left unanswered (`unanswered`, which it returns), and that no library
    /// folder is set.
    pub(super) fn say_unanswered(&mut self, titles_given: bool) -> Vec<String> {
        let unanswered = self.unanswered(titles_given);
        for what in &unanswered {
            let said = self.not_answered(what);
            let _ = writeln!(self.out, "{said}");
        }
        self.say_no_folder();
        unanswered
    }

    /// Asks each item of a film's sheet that the conversation still asks when its turn comes (`is_asked`). One whose
    /// proposal is refused is asked again, after the refusal.
    fn ask_items(&mut self) -> Result<(), Stop> {
        let mut named: Option<String> = None;
        for (key, item) in self.sheet_items() {
            if !self.is_asked(&item.id) {
                continue;
            }
            // The sheet names no title, so a job with several says which one the questions that follow are about. A
            // title's own question names it.
            if item.kind != ItemKind::Title {
                self.name_title(&key, &mut named);
            }
            loop {
                let passed = match self.ask_item(&item)? {
                    Asked::Word(word) => {
                        self.flow.keep_typed(&item.id, &word);
                        Ok(())
                    }
                    Asked::Enter | Asked::Each => self.pass_title(&item),
                };
                match passed {
                    Ok(()) => break,
                    Err(refusal) => {
                        let _ = writeln!(self.out, "{refusal}");
                    }
                }
            }
        }
        Ok(())
    }

    /// Enter at a title that is proposed as the film takes the proposal, also when it stands so already (T44-R7).
    /// Enter at anything else answers nothing: it keeps what it stands as. Err is the refusal of a proposal that the
    /// sheet shows and the conversation does not take, as of a title that the copy lacks.
    fn pass_title(&mut self, item: &Item) -> Result<(), Refusal> {
        match item.proposed.as_deref().filter(|_| is_proposal(item)) {
            Some(proposed) => self.flow.answer(&item.id, proposed, By::Proposal),
            None => Ok(()),
        }
    }

    /// Prints the line that names title `key` when the job has several and `named` is not this one, which it is then.
    pub(super) fn name_title(&mut self, key: &str, named: &mut Option<String>) {
        if self.flow.doc().titles.len() > 1 && named.as_deref() != Some(key) {
            let _ = writeln!(self.out, "{}", self.title_line(key));
            *named = Some(key.to_string());
        }
    }

    /// The line that gives `said` again without the questions, in its order (`one_line`), after its
    /// heading; `NO_PLAIN_LINE` when a shell may change them, `NO_LINE_AGAIN` when no line gives the same answers
    /// (`as_typed`). Said before the guided answers are sent, on a film's sheet, a show's and a show's copy hold alike.
    pub(super) fn print_again(&mut self, said: Vec<(String, Given)>) {
        let Some(words) = self.as_typed(said) else {
            let _ = writeln!(self.out, "{NO_LINE_AGAIN}");
            return;
        };
        match one_line(&self.job_again(), &words) {
            Some(line) => {
                let _ = writeln!(self.out, "To give these answers again without the questions:");
                let _ = writeln!(self.out, "{line}");
            }
            None => {
                let _ = writeln!(self.out, "{NO_PLAIN_LINE}");
            }
        }
    }

    /// The items of the points that this sheet answers, each with its title's key, in the sheet's order. A point it
    /// does not answer, or that has no item (the rip point; a collision point whose path holds nothing now), is shown
    /// and not asked. The identity has no item: `ask_identity` asks it before these.
    pub(super) fn sheet_items(&self) -> Vec<(String, Item)> {
        let doc = self.flow.doc();
        let items = doc.titles.iter().flat_map(|title| title.items.iter().map(move |item| (&title.key, item)));
        let asked = doc.points.iter().filter(|point| point.answerable).flat_map(|point| &point.items);
        asked
            .filter_map(|id| items.clone().find(|(_, item)| &item.id == id))
            .map(|(key, item)| (key.clone(), item.clone()))
            .collect()
    }

    /// The line that names title `key` before its questions: the key the sheet's points are made from, and the file
    /// name of the `Files as:` line the sheet shows for it. A film's file is named after its folder (LF-R9), so its
    /// name is left out once a folder is answered that the sheet's paths are not in.
    pub(super) fn title_line(&self, key: &str) -> String {
        let doc = self.flow.doc();
        let renamed = doc.show.is_none() && self.flow.folder().is_some() && self.flow.leaves_its_paths();
        let title = doc.titles.iter().find(|title| title.key == key);
        let path = title.and_then(|title| title.final_path.as_deref()).filter(|_| !renamed);
        let file = path.map(file_name);
        match file {
            Some(file) => format!("Title {key} (files as {}):", review_doc::shown_text(file)),
            None => format!("Title {key}:"),
        }
    }

    /// Asks `item`'s question until the owner types a letter it offers, or Enter.
    pub(super) fn ask_item(&mut self, item: &Item) -> Result<Asked, Stop> {
        self.ask_item_as(item, &review_doc::question(item), false)
    }

    /// Asks `item` with the question line `line` until the owner types a letter it offers, or Enter; with `each`, the
    /// letter `review_tv::EACH_LETTER` is one too, and gives `Asked::Each` (a grouped point's first question).
    pub(super) fn ask_item_as(&mut self, item: &Item, line: &str, each: bool) -> Result<Asked, Stop> {
        // A title's `c` is no word of its own: the cut's name follows it (sentence 6).
        let offers_cut = item.kind == ItemKind::Title && item.answers.iter().any(|answer| answer == "cut");
        let proposes_cut = is_proposal(item) && item.proposed.as_deref() == Some("cut");
        loop {
            let _ = writeln!(self.out, "{line}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            // Enter takes the proposal the line shows (T44-R7); an item without one keeps what stands. The user named
            // nothing by it, but a proposed cut's name is typed (KP3-E1).
            if typed.is_empty() && !proposes_cut {
                return Ok(Asked::Enter);
            }
            if each && typed.eq_ignore_ascii_case(review_tv::EACH_LETTER) {
                return Ok(Asked::Each);
            }
            if typed.is_empty() || (typed.eq_ignore_ascii_case("c") && offers_cut) {
                match self.ask_cut_name()? {
                    Some(name) => return Ok(Asked::Word(format!("cut {name}"))),
                    None => continue,
                }
            }
            match review_doc::letter_word(item, &typed.to_lowercase()) {
                Some("replace") if !self.confirm_replace(item)? => {}
                Some(word) => return Ok(Asked::Word(word.to_string())),
                None => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }

    /// The name of a cut, asked (sentence 6) until the owner types one that `naming::cut_name` takes: 1 to 32
    /// characters. The name is given as `cut_name` gives it. None for Enter on an empty name, which goes back to the
    /// title's question (T44-R7), for a proposed cut and a typed `c` alike.
    fn ask_cut_name(&mut self) -> Result<Option<String>, Stop> {
        loop {
            let _ = writeln!(self.out, "{CUT_NAME}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if typed.is_empty() {
                return Ok(None);
            }
            if let Ok(name) = cut_name(&typed) {
                return Ok(Some(name));
            }
        }
    }

    /// Whether the owner typed the word `replace` for `item`.
    fn confirm_replace(&mut self, item: &Item) -> Result<bool, Stop> {
        let path = review_doc::shown_path(item);
        let _ = writeln!(
            self.out,
            "Replace moves the file now at {path} into this job's replaced folder (kept until its retention ends) \
             and files this movie there. Type replace to go on, or anything else to choose again:"
        );
        let _ = self.out.flush();
        let typed = self.read_line()?;
        if typed != "replace" {
            let _ = writeln!(self.out, "Not replaced.");
        }
        Ok(typed == "replace")
    }

    /// Asks `FILE_IT_NOW` (`FILE_IT_AGAIN` for a filed job, where `x` is not a choice) until the owner types one of its
    /// letters, or Enter, which is "not yet" (ruling T32-E29). Where `can_remember` gives an identity, the question is
    /// sentence 17's and offers `r`, which asks its second question: `y` there is `Verdict::Remember`, and `n` or
    /// Enter asks the last question again.
    pub(super) fn ask_file_it(&mut self) -> Result<Verdict, Stop> {
        let filed = self.filed();
        let remembered = self.can_remember();
        let asked = match remembered {
            Some(identity) => file_it_or_remember(identity.kind),
            None if filed => FILE_IT_AGAIN.to_string(),
            None => FILE_IT_NOW.to_string(),
        };
        loop {
            let _ = writeln!(self.out, "{asked}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            match (typed.to_lowercase().as_str(), remembered) {
                ("y" | "yes", _) => return Ok(Verdict::File),
                ("n" | "no" | "", _) => return Ok(Verdict::NotYet),
                ("x", _) if !filed => return Ok(Verdict::Discard),
                ("r", Some(identity)) => {
                    if self.confirm_remember(identity)? {
                        return Ok(Verdict::Remember);
                    }
                }
                _ => {
                    let _ = writeln!(self.out, "{NOT_A_CHOICE}");
                }
            }
        }
    }

    /// Sentence 17's second question for `identity`; true only for `y`.
    fn confirm_remember(&mut self, identity: TmdbIdentity) -> Result<bool, Stop> {
        let named = format!("{} {}", kind_word(identity.kind), identity.id);
        let _ = writeln!(self.out, "Discard the job and remember {named}?  y yes   n no     [Enter = n]");
        let _ = self.out.flush();
        let typed = self.read_line()?;
        Ok(matches!(typed.to_lowercase().as_str(), "y" | "yes"))
    }
}

/// Sentence 17: the last question with `r`, which names the show or the film as `kind` says.
fn file_it_or_remember(kind: TmdbKind) -> String {
    let what = if kind == TmdbKind::Tv { "the show" } else { "the movie" };
    format!("File it now?  y yes   n not yet   x discard the job   r discard it and remember {what}     [Enter = n]")
}
