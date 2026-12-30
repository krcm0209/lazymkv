use lazymkv_core::lookup::tmdb::TmdbIdentity;
use lazymkv_core::review_doc::{
    self, identity_row, Answers, IdentityCandidate, Item, ItemKind, FOLDER_ID, IDENTITY_ID, SEASON_ID,
};
use lazymkv_core::review_tv;
use serde_json::{json, Value};

use crate::argument_error;
use crate::engine_cmds::print_refusal;

use super::identity::kind_word;
use super::{Options, Session, NO_CHANGE, NO_CHANGE_FILED, NO_PLAIN_LINE};

impl Session<'_> {
    /// `--answer` words, or `--yes`: no questions. When an identity or a season among them needs another sheet
    /// (`needs_sheet_again`), `review` is asked again with them first, and without `--yes` that sheet is printed
    /// (design part 8.2). So it is for a folder given beside another film: its number is one of that film's sheet. A
    /// filed job whose new sheet says that it cannot be filed again is sent nothing: that sentence is the answer, with
    /// the exit code of a re-filing that the engine refuses. Without `--yes` the one line that sends the answers is
    /// then shown, and nothing is sent. A folder answered is named first in both forms (`folder_line`): its number
    /// does not say which one it is.
    pub(super) fn on_the_command_line(mut self, options: &Options) -> i32 {
        let (identity, season) = match self.sheet_given(&options.answers, options.yes) {
            Ok(given) => given,
            Err(message) => return argument_error(self.err, "review", &message),
        };
        (self.picked, self.season_given) = (identity, season);
        let identity = identity.or(self.built.identity);
        let folder_given = options.answers.iter().any(|(id, _)| id == FOLDER_ID);
        let its_folders = folder_given && identity != self.built.identity;
        let asked_again = self.needs_sheet_again(identity, season) || its_folders;
        if asked_again {
            if let Err(code) = self.sheet_again(identity, season, None) {
                return code;
            }
            if !options.yes {
                self.print_sheet();
            }
            if let Some(reason) = self.doc.cannot_refile.as_deref().filter(|_| self.filed()) {
                // The sheet that was just printed ends with it.
                if options.yes {
                    print_refusal(self.err, reason, &[]);
                }
                return 1;
            }
        }
        // An identity given as a number of the list is sent as the film or show it named on the first sheet.
        let named = |id: &str, word: &str| match (id == IDENTITY_ID, identity) {
            (true, Some(identity)) => format!("{} {}", kind_word(identity.kind), identity.id),
            _ => word.to_string(),
        };
        let words: Vec<(String, String)> =
            options.answers.iter().map(|(id, word)| (self.full_id(id), named(id, word))).collect();
        if let Err(message) = self.refuse_given(&words) {
            return argument_error(self.err, "review", &message);
        }
        let answers = match self.answers_for(&words) {
            Ok(answers) => answers,
            Err(message) => return argument_error(self.err, "review", &message),
        };
        self.folder = answers.overrides.folder.clone();
        let folder = self.folder_line();
        if !options.yes {
            if let Some(folder) = &folder {
                let _ = writeln!(self.out, "{folder}");
            }
            match one_line(&self.job_again(), &words) {
                Some(line) => {
                    let _ = writeln!(self.out, "Nothing was sent. To send these answers, add --yes:");
                    let _ = writeln!(self.out, "{line}");
                }
                None => {
                    let _ = writeln!(self.out, "Nothing was sent. To send these answers, add --yes.");
                    let _ = writeln!(self.out, "{NO_PLAIN_LINE}");
                }
            }
            return 0;
        }
        let unchanged = answers.overrides.is_empty() && answers.labels.is_empty();
        if self.filed() && !asked_again && (unchanged || self.changes_nothing(&words)) {
            let _ = writeln!(self.out, "{NO_CHANGE_FILED}");
            return 0;
        }
        let mut unanswered = self.unanswered_points(&words);
        unanswered.extend(self.unanswered_collisions(&words).iter().map(|path| format!("the file at {path}")));
        if let Some(folder) = &folder {
            let _ = writeln!(self.out, "{folder}");
        }
        self.send(&answers, &unanswered)
    }

    /// The identity and the season `given` names, each read as `answers_of` reads it; None for one not given. Err is
    /// the refusal of a word that is neither, and with `yes` that of the number of a label's row (`label_row_refused`).
    fn sheet_given(
        &self,
        given: &[(String, String)],
        yes: bool,
    ) -> Result<(Option<TmdbIdentity>, Option<u32>), String> {
        let word = |wanted: &str| given.iter().rev().find(|(id, _)| id == wanted).map(|(_, word)| word.clone());
        let identity = match word(IDENTITY_ID) {
            Some(word) => {
                let answers = review_doc::answers_of(&self.doc, &[(IDENTITY_ID.to_string(), word.clone())])
                    .map_err(|refusal| refusal.message)?;
                if let Some(refusal) = self.label_row_refused(&word).filter(|_| yes) {
                    return Err(refusal);
                }
                answers.overrides.identity
            }
            None => None,
        };
        let season = word(SEASON_ID).map(|word| review_tv::season_answer(&word)).transpose();
        Ok((identity, season.map_err(|refusal| refusal.message)?))
    }

    /// Why `word` is not sent unseen when it is the number of a row the search for the disc's label found (PU14-S6).
    /// The engine makes that search again for each sheet, so the owner may have read the number on a sheet where it
    /// meant another film. None for any other word.
    fn label_row_refused(&self, word: &str) -> Option<String> {
        let number: usize = word.trim().parse().ok()?;
        let row = self.doc.identity.candidates.get(number.checked_sub(1)?).filter(|row| row.by_label)?;
        Some(format!(
            "{number} is a row found by the disc's label, and that search is made again for each sheet, so its number \
             can mean another film. It is now: {}. To take that one, give --answer \"identity={} {}\"",
            identity_row(number, row),
            kind_word(row.kind),
            row.id
        ))
    }

    /// The `--answer` words refused before anything is sent: a second answer for one item (its full and its short id
    /// count as one), in core's words for an item named twice; and, on a job with several titles, an id without its
    /// title key, with core's refusal and how to give the key. An id with the key of an extra that the sheet only
    /// counts has its key, so core's refusal stands alone.
    fn refuse_given(&self, words: &[(String, String)]) -> Result<(), String> {
        let ids: Vec<&String> = self.doc.titles.iter().flat_map(|title| &title.items).map(|item| &item.id).collect();
        let mut seen: Vec<&str> = Vec::new();
        for (id, word) in words {
            if seen.contains(&id.as_str()) {
                return Err(review_doc::named_twice(id).message);
            }
            seen.push(id);
            // The film or show, its season and its folder belong to no title: core refuses a word that is no answer,
            // and a title key would not help.
            if [IDENTITY_ID, SEASON_ID, FOLDER_ID].contains(&id.as_str()) {
                continue;
            }
            let keyed = self.doc.titles.iter().any(|title| id.starts_with(&format!("{} ", title.key)))
                || review_doc::counted_extra_of(&self.doc, id).is_some();
            if self.doc.titles.len() > 1 && !keyed && !ids.contains(&id) {
                let refusal = match review_doc::answers_of(&self.doc, &[(id.clone(), word.clone())]) {
                    Err(refusal) => refusal.message,
                    Ok(_) => continue,
                };
                let example = ids.iter().find(|each| each.ends_with(&format!(" {id}"))).or(ids.first());
                if let Some(example) = example {
                    return Err(format!("{refusal} (this job has several titles: give the title key, as in {example})"));
                }
                return Err(refusal);
            }
        }
        Ok(())
    }

    /// The answers that change an item, before `FILE_IT_NOW` (ruling T32-E27; design part 6.3): `Your answers:` and
    /// one line per answer (`review_doc::answer_line`), under each title's line when the job has several titles; or
    /// `NO_CHANGE` when none changes an item (nothing while the folder is left open or no library folder is set: the
    /// job may then be held again). A film picked at the identity question comes first, as `the film: <film>`, and then
    /// the folder (`folder_line`).
    pub(super) fn print_answers(&mut self, words: &[(String, String)], identity: Option<&str>) {
        let questions = self.questions();
        let changed: Vec<(&String, &Item, &str)> = questions
            .iter()
            .filter_map(|(key, item)| {
                words.iter().find(|(id, _)| *id == item.id).map(|(_, word)| (key, item, word.as_str()))
            })
            .collect();
        let folder = self.folder_line();
        if changed.is_empty() && identity.is_none() && folder.is_none() {
            // With no library folder the job does not file as it stands: `say_no_folder` says so.
            if !self.folder_is_open() && !self.doc.no_library_folder {
                let _ = writeln!(self.out, "{NO_CHANGE}");
            }
            return;
        }
        let _ = writeln!(self.out, "Your answers:");
        if let Some(film) = identity {
            let _ = writeln!(self.out, "  the film: {film}");
        }
        if let Some(folder) = folder {
            let _ = writeln!(self.out, "{folder}");
        }
        let mut named: Option<&str> = None;
        for (key, item, word) in changed {
            // A title's own line names it, so it needs no heading.
            if item.kind != ItemKind::Title && self.doc.titles.len() > 1 && named != Some(key.as_str()) {
                let _ = writeln!(self.out, "{}", self.title_line(key));
                named = Some(key);
            }
            let _ = writeln!(self.out, "  {}", answer_text(item, word));
        }
    }
}

/// One answer as the list before `File it now?` shows it: `answer_line`'s, but a cut reads as the sheet reads it,
/// `the cut "<name>"`, and not as the raw word `cut <name>`.
pub(super) fn answer_text(item: &Item, word: &str) -> String {
    match (item.kind, word.strip_prefix("cut ")) {
        (ItemKind::Title, Some(name)) => {
            format!("title {}: the cut \"{name}\"", item.id.strip_suffix(" title").unwrap_or(&item.id))
        }
        _ => review_doc::answer_line(item, word),
    }
}

/// A listed film's title with its year in brackets when it has one.
pub(super) fn titled(found: &IdentityCandidate) -> String {
    match found.year {
        Some(year) => format!("{} ({year})", found.title),
        None => found.title.clone(),
    }
}

/// The command line that gives `words` in one go: `lazymkvctl review JOB --answer "ID=WORD" ... --yes`, where `job` is
/// `Session::job_again`'s. None when an answer holds a character that is not plain, which a shell may change inside
/// double quotes (ruling T34-E28).
pub(super) fn one_line(job: &str, words: &[(String, String)]) -> Option<String> {
    let plain = |text: &str| text.chars().all(|c| c.is_alphanumeric() || " .,-_()+=".contains(c));
    if !words.iter().all(|(id, word)| plain(id) && plain(word)) {
        return None;
    }
    let answers: String = words.iter().map(|(id, word)| format!("--answer \"{id}={word}\" ")).collect();
    Some(format!("lazymkvctl review {job} {answers}--yes"))
}

/// The payload of the `review_action` of `action` (`approve`, or `refinalise` for a filed job) with `answers` to the
/// sheet with `stamp`, by which the engine refuses an answer to an outdated sheet (RF-R3): with no answers, no labels,
/// nothing that the user named or no stamp it does not carry that key.
pub(super) fn approval(job: &str, stamp: Option<&str>, answers: &Answers, action: &str) -> Value {
    let mut payload = json!({"job": job, "action": action});
    if let Some(stamp) = stamp {
        payload["stamp"] = json!(stamp);
    }
    if !answers.overrides.is_empty() {
        payload["overrides"] = serde_json::to_value(&answers.overrides).expect("overrides serialise");
    }
    if !answers.labels.is_empty() {
        payload["labels"] = serde_json::to_value(&answers.labels).expect("labels serialise");
    }
    if !answers.named.is_empty() {
        payload["named"] = json!(answers.named);
    }
    payload
}
