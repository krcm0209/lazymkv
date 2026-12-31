//! What a review still misses, and the requests that its answers make: an approval, or the deletion of the copy (the
//! review page's design, parts 7 and 8).

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::lookup::tmdb::TmdbIdentity;
use crate::lookup::Kind;
use crate::plan::movie::is_theatrical;
use crate::refusal::{Refusal, RefusalCode};
use crate::remembered::{Overrides, TitleRole};
use crate::review_doc::{
    answers_given, answers_of, check_after, is_open, naming_every_title, standing_role, without_own_sound, Answers,
    DocTitle, HeldAs, Item, ItemKind, PointKind, FOLDER_ID, IDENTITY_ID, SEASON_ID,
};
use crate::review_facts::NotChangeable;
use crate::review_tv::{self, EXTRA, NOT_WANTED};
use crate::settings::same_path;

use super::questions::{is_a_proposal, members, Question};
use super::{
    film_role, positions, row_of, By, Flow, Given, AS_IT_IS, COPIED_ID, DAMAGE_ID, DELETE, DELETE_AND_REMEMBER,
    KEEP_OLD, LOOK_AGAIN,
};

/// Something without which an approval is refused or only holds the job again. Titles are named by their keys. Def: the
/// review page's answers, task 7.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Missing {
    /// Which movie or show it is.
    Identity,
    /// Which folder of the library it goes in.
    Folder,
    /// No library folder is set for movies, or for shows; that is no answer of a review.
    NoLibraryFolder(Kind),
    Season,
    /// These titles have no episode number and are not left out; or, where only the season is answered, they stand in
    /// another one.
    Episodes(Vec<String>),
    /// No title is kept, or one that was planned as an episode is not said to be the movie or not.
    Video,
    /// These titles would be one file: two versions with one name, or one episode twice.
    SameName(Vec<String>),
    /// What becomes of the file at this title's path.
    FileInTheWay(String),
    /// This title would have no sound of the movie's own.
    OwnSound(String),
    /// What this field, by its ID, may have wrong is not answered by the user, or only passed by Next or Enter
    /// (`Field.must_choose`), and nothing else here is about it: a number that TMDb does not have or whose length is
    /// far off, a movie that is too short, a damaged copy. Nothing is refused for it. The page asks for it, since it
    /// shows nothing as chosen there (RF-R15).
    Choice(String),
}

/// The answers in the words that the engine reads.
#[derive(Default)]
struct Words {
    /// Each with the ID it answers.
    given: Vec<(String, String)>,
    /// The IDs whose words are not the user's own.
    by_enter: BTreeSet<String>,
}

impl Words {
    fn push(&mut self, id: &str, word: &str, by: By) {
        self.given.push((id.to_string(), word.to_string()));
        if by == By::Proposal {
            self.by_enter.insert(id.to_string());
        }
    }
}

impl Flow {
    /// What has to be answered before an approval does more than hold the job again, in the order of the questions.
    /// What stands counts, and what is only proposed does not until it is accepted. Where it may be bad
    /// (`Field.must_choose`) neither counts, only the user's own word. It is about the sheet in hand, so while another
    /// one is wanted (`wants`) that comes first. Empty for a copy that is deleted.
    pub fn missing(&self) -> Vec<Missing> {
        if self.deletes() {
            return Vec::new();
        }
        let mut missing = Vec::new();
        missing.extend(self.lacks_identity().then_some(Missing::Identity));
        missing.extend(self.lacks_folder().then_some(Missing::Folder));
        let kind = if self.doc.tv { Kind::Tv } else { Kind::Movie };
        missing.extend(self.doc.no_library_folder.then_some(Missing::NoLibraryFolder(kind)));
        match self.doc.show.is_some() {
            true => self.episodes_missing(&mut missing),
            false => self.titles_missing(&mut missing),
        }
        self.choices_missing(self.titles_question(), &mut missing);
        let open = self.files_in_the_way().into_iter().filter(|(_, _, item)| !self.given.contains_key(&item.id));
        missing.extend(open.map(|(_, title, _)| Missing::FileInTheWay(title.key.clone())));
        missing.extend(self.without_sound().into_iter().map(Missing::OwnSound));
        self.choices_missing(self.damage_question(), &mut missing);
        missing
    }

    /// Whether anything of a filed job would be different (T33-R13): another movie or show, another season, a number
    /// that is not the one shown, or an answer that is not what stands.
    pub fn changes(&self) -> bool {
        if self.identity() != self.doc.identity.tmdb {
            return true;
        }
        let words = self.words();
        let stands = |id: &str, word: &str| {
            if id == IDENTITY_ID {
                return true;
            }
            if id == SEASON_ID {
                return self.own_season.is_some_and(|season| season.to_string() == word);
            }
            let Some((title, item)) = self.item(id) else { return false };
            match item.kind {
                ItemKind::Episode => self.is_as_shown(title, word),
                _ if words.by_enter.contains(id) => item.stands == word,
                _ => crate::review_doc::stands_as(item, word),
            }
        };
        let changing: Vec<(String, String)> =
            words.given.iter().filter(|(id, word)| !stands(id, word)).cloned().collect();
        let nothing = |answers: Answers| answers.overrides.is_empty() && answers.labels.is_empty();
        !changing.is_empty() && !answers_of(&self.doc, &changing).is_ok_and(nothing)
    }

    /// The movie or show to remember for the disc, when that is chosen with the deletion of its copy: the one that is
    /// shown as chosen, which is the one that the words of that answer name.
    pub fn remembers(&self) -> Option<TmdbIdentity> {
        let chosen = self.asks_what_was_copied() && self.says(COPIED_ID, DELETE_AND_REMEMBER);
        self.shown_identity().filter(|_| chosen)
    }

    /// Whether the answers delete the copy: by a word, or since the only title that is kept gives way to the file that
    /// is there (RF-R18). Then `discard` is the request, after the program has asked, and there is no approval.
    pub fn deletes(&self) -> bool {
        let gives_way = self.keeps_an_old_one();
        let kept = || self.doc.titles.iter().any(|title| row_of(title).is_some() && !self.is_left(&title.key));
        let damaged = self.says(DAMAGE_ID, DELETE) && !self.damaged().is_empty();
        damaged || self.remembers().is_some() || (gives_way && !kept())
    }

    /// The payload of `review_action`: `approve`, or `refinalise` for a filed job. Refused as the engine would refuse
    /// it, and for a filed job that nothing changes. Not refused for all that `missing` names: the engine takes some of
    /// it and holds the job again, and a copy that may be damaged or a movie that is too short it takes as it is. So a
    /// program that has nothing chosen there asks `missing` first, and this only once nothing is missing.
    ///
    /// It is made for the sheet in hand and is not refused while another one is wanted, so the program gets that one
    /// first (`wants`, `renew`). After a copy of the whole disc it names the movie or show only once that is answered
    /// or accepted (RF-R16). `missing` asks for it only where the sheet does, so where the sheet does not, the program
    /// calls `accept("identity")` before this, which takes the job's own there.
    pub fn approval(&self) -> Result<Value, Refusal> {
        if self.doc.held == HeldAs::Filed {
            if let Some(why) = &self.doc.cannot_refile {
                let silent = self.doc.not_changeable == Some(NotChangeable::NoAnswer);
                let code = if silent { RefusalCode::FolderSilent } else { RefusalCode::CopyGone };
                return Err(Refusal::new(code, why.clone()));
            }
            if !self.changes() {
                let message = format!("job {}: no answer was given, so there is nothing to file again", self.doc.job);
                return Err(Refusal::new(RefusalCode::NothingChanged, message));
            }
        }
        let answers = self.answers()?;
        check_after(&self.doc, &Overrides::default(), &answers.overrides)?;
        Ok(self.payload(&answers))
    }

    /// The payload of `discard`, with the movie or show to remember.
    pub fn discard(&self) -> Value {
        let mut payload = json!({"job": self.doc.job});
        if let Some(stamp) = &self.doc.stamp {
            payload["stamp"] = json!(stamp);
        }
        if let Some(identity) = self.remembers() {
            payload["remember"] = json!(identity);
        }
        payload
    }

    /// The answers as `approval` sends them, without the engine's check. On a show's sheet every other title is named
    /// as it stands once one is named (T43-R11). Refused is what cannot be said as answers: a copy that is deleted, a
    /// movie that is another one and not named, a title without a role. Use: `lazymkvctl review`, whose engine can take
    /// an answer that the sheet alone does not allow (`check_after`'s earlier answers).
    pub fn answers(&self) -> Result<Answers, Refusal> {
        let job = &self.doc.job;
        if self.deletes() {
            let message = format!("job {job}: the answers delete the copy, so there is nothing to file");
            return Err(Refusal::new(RefusalCode::NothingKept, message));
        }
        if self.wants_another_movie() {
            let message = format!("job {job}: it is another movie, and the answers do not say which one");
            return Err(Refusal::new(RefusalCode::NeedsAnAnswer, message).about(IDENTITY_ID));
        }
        let words = self.words();
        let mut answers = answers_given(&self.doc, &words.given, &words.by_enter)?;
        if self.doc.show.is_some() {
            review_tv::every_title_named(&self.doc, &answers.overrides)?;
            answers.overrides = naming_every_title(&self.doc, answers.overrides);
        }
        Ok(answers)
    }

    /// The answers in the sheet's words as `answers` reads them, each with the ID it answers and who gave it. So those
    /// that only a `Flow` has are not among them, nor those about the tracks of a title that is left out
    /// (`is_settled_as_left`). The tracks of a group's titles are all there, also where they are left as they stand.
    /// Use: `lazymkvctl review`, which lists what is answered and prints the command that gives it again.
    pub fn sent(&self) -> Vec<(String, Given)> {
        let Words { given, by_enter } = self.words();
        let by = |id: &String| if by_enter.contains(id) { By::Proposal } else { By::User };
        let is_left = |id: &String| {
            self.item(id).is_some_and(|(title, item)| is_track(item) && self.is_settled_as_left(title))
        };
        let kept = given.into_iter().filter(|(id, _)| !is_left(id));
        kept.map(|(id, word)| (id.clone(), Given { by: by(&id), word })).collect()
    }

    /// The payload of `review_action` for `answers` to this sheet, with its stamp (RF-R3). A key without a value is
    /// left out.
    pub fn payload(&self, answers: &Answers) -> Value {
        let action = if self.doc.held == HeldAs::Filed { "refinalise" } else { "approve" };
        let mut payload = json!({"job": self.doc.job, "action": action});
        if let Some(stamp) = &self.doc.stamp {
            payload["stamp"] = json!(stamp);
        }
        if !answers.overrides.is_empty() {
            payload["overrides"] = json!(answers.overrides);
        }
        if !answers.labels.is_empty() {
            payload["labels"] = json!(answers.labels);
        }
        if !answers.named.is_empty() {
            payload["named"] = json!(answers.named);
        }
        payload
    }

    // ---- The answers in the engine's words ----

    /// The answers in the sheet's words, without those that only a `Flow` has and without those about a title that is
    /// left out.
    fn words(&self) -> Words {
        let mut words = Words::default();
        let doc = &self.doc;
        if let Some(given) = self.given.get(IDENTITY_ID) {
            // Passing the job's own movie or show says nothing new, but after a copy of the whole disc: there the job
            // would be held again for it once its titles are taken out (RF-R16).
            let is_own = self.identity() == doc.identity.tmdb && self.listed_identity().is_none();
            if given.by == By::User || !is_own || doc.held == HeldAs::AfterCopy {
                words.push(IDENTITY_ID, &given.word, given.by);
            }
        }
        if let Some(given) = self.given.get(SEASON_ID).filter(|_| doc.show.is_some()) {
            words.push(SEASON_ID, &given.word, given.by);
        }
        if let Some(given) = self.given.get(FOLDER_ID) {
            // A folder that stands is not answered by passing it. One of another movie or show is none of this one's.
            let passed = is_a_proposal(given) && !self.is_open_kind(PointKind::Folder);
            if given.word != LOOK_AGAIN && !passed && self.is_built_for_this_one() {
                words.push(FOLDER_ID, &given.word, given.by);
            }
        }
        for title in &doc.titles {
            self.words_of_a_title(title, &mut words);
        }
        for (_, _, item) in self.files_in_the_way() {
            if let Some(given) = self.given.get(&item.id).filter(|given| given.word != KEEP_OLD) {
                words.push(&item.id, &given.word, given.by);
            }
        }
        words
    }

    fn words_of_a_title(&self, title: &DocTitle, words: &mut Words) {
        if let Some(row) = row_of(title) {
            match self.given.get(&row.id) {
                // The file that is there stays, and this title is left out for it: the user's own word.
                _ if self.keeps_the_old(&title.key) => words.push(&row.id, NOT_WANTED, By::User),
                Some(given) if self.is_unwritten(row, given) => {}
                Some(given) => words.push(&row.id, &given.word, given.by),
                None => {}
            }
        }
        let is_left = self.is_settled_as_left(title);
        for item in title.items.iter().filter(|item| is_track(item)) {
            let (given, in_a_group) = self.track_answer(title, item);
            match given.filter(|_| !is_left) {
                Some(given) if given.by == By::User && given.word != AS_IT_IS => {
                    words.push(&item.id, &given.word, By::User);
                }
                // What stands is said for a title of a group too, or it would get the answer of the group's first one
                // (`review_tv::expand_groups`). It gives no override.
                given if (given.is_some() || in_a_group) && !item.stands.is_empty() => {
                    words.push(&item.id, &item.stands, By::Proposal);
                }
                _ => {}
            }
        }
    }

    /// Whether `title` is left out by an answer, or stands so. One that the sheet only suggests to leave out can still
    /// be kept, so what the user said about its tracks is sent.
    fn is_settled_as_left(&self, title: &DocTitle) -> bool {
        let is_out = |row: &Item| [NOT_WANTED, EXTRA].contains(&row.stands.as_str());
        let is_settled = row_of(title).is_some_and(|row| self.given.contains_key(&row.id) || is_out(row));
        self.keeps_the_old(&title.key) || (is_settled && self.is_left(&title.key))
    }

    /// Whether `given` only accepts numbers of the row that no answer word can write: the row then stands as shown.
    fn is_unwritten(&self, row: &Item, given: &Given) -> bool {
        let read = || review_tv::episode_answer(&row.id, &given.word, Some(0), self.doc.extras_kept);
        row.kind == ItemKind::Episode && is_a_proposal(given) && read().is_err()
    }

    /// The answer that the track `item` of `title` has, and whether its title is one of a group: its own, else the
    /// one of the group's first title at its place, unless the titles are asked one by one.
    pub(crate) fn track_answer(&self, title: &DocTitle, item: &Item) -> (Option<&Given>, bool) {
        let kind = if item.kind == ItemKind::Audio { PointKind::Audio } else { PointKind::Subtitles };
        let mut points = self.doc.points.iter().filter(|point| point.kind == kind && point.group.len() > 1);
        let group = points.find(|point| members(point).contains(&title.key));
        let own = self.given.get(&item.id);
        let Some(point) = group else { return (own, false) };
        let of_the_group = || {
            let place = positions(&self.doc, point, &title.key).into_iter().find(|(_, theirs)| *theirs == item.id);
            self.given.get(&place.filter(|_| self.is_asked_as_one(point))?.0)
        };
        (own.or_else(of_the_group), true)
    }

    /// What the user answered about the track `item` of `title`, where the engine is told of it: not that it stays as
    /// it is, and no word that it stands as already. Def: the plan for the review page of a movie, after its first half.
    /// Use: `review_words::filed`, the desktop app's sentences about the tracks.
    pub fn told_of_a_track(&self, title: &DocTitle, item: &Item) -> Option<&str> {
        let given = self.track_answer(title, item).0.filter(|given| given.by == By::User)?;
        (given.word != AS_IT_IS && !crate::review_doc::stands_as(item, &given.word)).then_some(given.word.as_str())
    }

    // ---- What is missing ----

    pub(super) fn is_open_kind(&self, kind: PointKind) -> bool {
        self.point(kind).is_some_and(|point| is_open(&self.doc, point))
    }

    /// Whether the sheet in hand is the one of the movie or show that the answers are for.
    fn is_built_for_this_one(&self) -> bool {
        self.identity() == self.built().0
    }

    fn lacks_identity(&self) -> bool {
        let is_open = self.is_open_kind(PointKind::Identity);
        let after_copy = self.doc.held == HeldAs::AfterCopy;
        let filed_without = |title: &DocTitle| title.final_path.is_some() || self.is_left(&title.key);
        match self.identity() {
            _ if self.wants_another_movie() => true,
            // The engine asks the same again once the titles are taken out, unless it is sent (RF-R16).
            Some(_) => after_copy && is_open && !self.given.contains_key(IDENTITY_ID),
            None if self.doc.show.is_some() || after_copy => true,
            None => is_open && !self.doc.titles.iter().all(filed_without),
        }
    }

    fn lacks_folder(&self) -> bool {
        let asks = self.point(PointKind::Folder).is_some_and(|point| point.answerable && is_open(&self.doc, point));
        asks && self.is_built_for_this_one() && !self.given.contains_key(FOLDER_ID)
    }

    /// The role that `title` has so far: its answer's, else the one that stands. None for a title without one, and at
    /// a hold after the copy for one that nobody named.
    fn role_so_far(&self, title: &DocTitle, row: &Item) -> Option<TitleRole> {
        if self.keeps_the_old(&title.key) {
            return Some(TitleRole::Ignored);
        }
        let given = self.given.get(&row.id).filter(|given| !self.is_unwritten(row, given));
        match (given, row.kind) {
            (Some(given), ItemKind::Title) => film_role(&given.word),
            (Some(given), _) => {
                review_tv::episode_answer(&row.id, &given.word, self.season(), self.doc.extras_kept).ok()
            }
            (None, _) if self.doc.held == HeldAs::AfterCopy => None,
            (None, ItemKind::Title) => standing_role(row).ok(),
            (None, _) => review_tv::standing_episodes(title, row).or_else(|| {
                let line = title.episode.as_ref().filter(|_| review_tv::stands_without_season(title))?;
                Some(TitleRole::Episodes { season: self.season()?, episodes: line.episodes.clone() })
            }),
        }
    }

    /// Each title that has a row, with the row and the role it has so far. Use: `missing`, `review_words`, the desktop
    /// app.
    pub fn roles_so_far(&self) -> Vec<(&DocTitle, &Item, Option<TitleRole>)> {
        let rows = self.doc.titles.iter().filter_map(|title| Some((title, row_of(title)?)));
        rows.map(|(title, row)| (title, row, self.role_so_far(title, row))).collect()
    }

    /// The season, the numbers, a title to keep, and one episode twice, on a show's sheet.
    fn episodes_missing(&self, missing: &mut Vec<Missing>) {
        let after_copy = self.doc.held == HeldAs::AfterCopy;
        let roles = self.roles_so_far();
        // After a copy of the whole disc a title that nobody named is left out, but for one that wants a number.
        let is_waiting = |title: &DocTitle, row: &Item| {
            let wants = title.episode.as_ref().is_some_and(review_tv::wants_a_number);
            self.given.contains_key(&row.id) || !after_copy || wants
        };
        let waiting: Vec<(&DocTitle, &Item)> = roles
            .iter()
            .filter(|(title, row, role)| role.is_none() && is_waiting(title, row))
            .map(|(title, row, _)| (*title, *row))
            .collect();
        let has_no_number = |title: &DocTitle, row: &Item| {
            !self.given.contains_key(&row.id) && !review_tv::stands_without_season(title)
        };
        if self.season().is_none() && !waiting.is_empty() {
            missing.push(Missing::Season);
        }
        // A season alone does not move a number that stands in another one (T43-E56), and is refused beside it. It is
        // alone too beside a title that is answered as it stands, since the request does not name that one.
        let names_no_title = || {
            let words = self.words();
            let answers = answers_given(&self.doc, &words.given, &words.by_enter);
            answers.is_ok_and(|answers| answers.overrides.titles.is_empty())
        };
        let answered = self.number(SEASON_ID).filter(|_| names_no_title());
        let in_another = |(title, row, _): &&(&DocTitle, &Item, Option<TitleRole>)| {
            let stands = review_tv::standing_episodes(title, row);
            matches!(stands, Some(TitleRole::Episodes { season, .. }) if answered.is_some_and(|given| given != season))
        };
        let numberless = waiting.iter().filter(|(title, row)| has_no_number(title, row)).map(|(title, _)| *title);
        let numberless = numberless.chain(roles.iter().filter(in_another).map(|(title, _, _)| *title));
        let numberless: Vec<String> = numberless.map(|title| title.key.clone()).collect();
        if !numberless.is_empty() {
            missing.push(Missing::Episodes(numberless));
        }
        let is_kept = |role: &Option<TitleRole>| matches!(role, Some(TitleRole::Episodes { .. }));
        if waiting.is_empty() && !roles.is_empty() && !roles.iter().any(|(_, _, role)| is_kept(role)) {
            missing.push(Missing::Video);
        }
        let same = |a: usize, b: usize| match (&roles[a].2, &roles[b].2) {
            (
                Some(TitleRole::Episodes { season, episodes }),
                Some(TitleRole::Episodes { season: other, episodes: others }),
            ) => season == other && episodes.iter().any(|number| others.contains(number)),
            _ => false,
        };
        missing.extend(alike(roles.len(), same, |at| roles[at].0.key.clone()));
    }

    /// A title to keep, and two that would be one file, on a movie's sheet.
    fn titles_missing(&self, missing: &mut Vec<Missing>) {
        let roles = self.roles_so_far();
        let is_kept = |role: &Option<TitleRole>| matches!(role, Some(TitleRole::Feature | TitleRole::Cut { .. }));
        // At a hold after the copy a title that nobody named is left out.
        let unsaid = self.doc.held != HeldAs::AfterCopy && roles.iter().any(|(_, _, role)| role.is_none());
        if unsaid || (!roles.is_empty() && !roles.iter().any(|(_, _, role)| is_kept(role))) {
            missing.push(Missing::Video);
        }
        // While no title is given another role than it has, each goes to its own path, whatever the roles are called.
        let is_named = |(_, row, role): &(&DocTitle, &Item, Option<TitleRole>)| {
            role.is_some() && *role != standing_role(row).ok()
        };
        let named = roles.iter().any(is_named);
        let same = |a: usize, b: usize| {
            if !is_kept(&roles[a].2) || !is_kept(&roles[b].2) {
                return false;
            }
            match (&roles[a].0.final_path, &roles[b].0.final_path) {
                (Some(one), Some(other)) if !named => same_path(one, other),
                _ => file_name(&roles[a].2) == file_name(&roles[b].2),
            }
        };
        missing.extend(alike(roles.len(), same, |at| roles[at].0.key.clone()));
    }

    /// The fields of `question` that have to be chosen (RF-R15) and are not by the user, but for a title that `missing`
    /// names already or that gives way to the file that is there, and for one that offers no answer.
    fn choices_missing(&self, question: Option<Question>, missing: &mut Vec<Missing>) {
        let is_settled = |id: &str| {
            let Some((title, _)) = self.item(id) else { return false };
            self.keeps_the_old(&title.key)
                || missing.iter().any(|lacks| match lacks {
                    Missing::Video => true,
                    Missing::Episodes(titles) | Missing::SameName(titles) => titles.contains(&title.key),
                    _ => false,
                })
        };
        let open = question.into_iter().flat_map(|question| question.fields).filter(|field| {
            let is_chosen = field.given.as_ref().is_some_and(|given| given.by == By::User);
            field.must_choose && !is_chosen && !field.choices.is_empty() && !is_settled(&field.id)
        });
        let choices: Vec<Missing> = open.map(|field| Missing::Choice(field.id)).collect();
        missing.extend(choices);
    }

    /// The titles that the answers leave without sound of the movie's own (KC-9), as `review_doc::check_after` judges.
    /// None where the answers about sound cannot be read, which `approval` refuses by itself.
    fn without_sound(&self) -> Vec<String> {
        if !self.doc.with_choices || self.doc.held == HeldAs::AfterCopy {
            return Vec::new();
        }
        let mut words = Words::default();
        self.doc.titles.iter().for_each(|title| self.words_of_a_title(title, &mut words));
        let is_sound = |id: &str| self.item(id).is_some_and(|(_, item)| item.kind == ItemKind::Audio);
        words.given.retain(|(id, _)| is_sound(id));
        let Ok(answers) = answers_given(&self.doc, &words.given, &words.by_enter) else { return Vec::new() };
        let audio = answers.overrides.audio;
        let silent = |title: &&DocTitle| {
            let answered = audio.iter().any(|entry| entry.title == title.scan_title);
            let judged = answered || self.doc.held != HeldAs::Filed;
            judged && !self.is_left(&title.key) && without_own_sound(title, &audio)
        };
        self.doc.titles.iter().filter(silent).map(|title| title.key.clone()).collect()
    }
}

pub(super) fn is_track(item: &Item) -> bool {
    matches!(item.kind, ItemKind::Audio | ItemKind::Subtitle)
}

/// What a movie's title with `role` is told apart by in its file's name: nothing for the movie itself and the
/// theatrical cut, else the version's name.
fn file_name(role: &Option<TitleRole>) -> Option<String> {
    match role {
        Some(TitleRole::Cut { edition }) if !is_theatrical(Some(edition)) => Some(edition.to_lowercase()),
        _ => None,
    }
}

/// The titles 0 to `count` that `same` finds alike, each group of them once, by their keys.
fn alike(count: usize, same: impl Fn(usize, usize) -> bool, key: impl Fn(usize) -> String) -> Vec<Missing> {
    let mut found: Vec<Vec<usize>> = Vec::new();
    for at in 0..count {
        match found.iter_mut().find(|group| group.iter().any(|other| same(*other, at))) {
            Some(group) => group.push(at),
            None => found.push(vec![at]),
        }
    }
    found.retain(|group| group.len() > 1);
    found.into_iter().map(|group| Missing::SameName(group.into_iter().map(&key).collect())).collect()
}
