//! The conversation of a review (the review page's design, parts 5.3, 5.4 and 6): which questions a sheet asks and in
//! which order, what each answer does, what counts without a word of the user, what is still missing, and the request
//! that the answers make. Both programs that ask, `lazymkvctl review` and the desktop app, hold a `Flow` and show its
//! questions, each in its own words. It says nothing about pages, prompts or rows: what is being asked, printed or
//! waited for is the program's own. Pure: no clock, no file, no connection.
//!
//! `questions` makes the questions of a sheet, `request` what is missing and what is sent, and `renew` what stays of
//! the answers when the engine gives another sheet of the job.
//! Def: the review page's answers, task 7. Use: `lazymkvctl review`, the desktop app.

mod questions;
mod renew;
mod request;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::{BTreeMap, BTreeSet};

use crate::folders::FolderAnswer;
use crate::lookup::tmdb::{TmdbIdentity, TmdbKind};
use crate::naming::{cut_name, names_episodes};
use crate::plan::movie::is_theatrical;
use crate::refusal::{Refusal, RefusalCode};
use crate::remembered::TitleRole;
use crate::review_doc::{
    answers_given, cut_needs_name, cut_word, folder_answer, has_no_file, identity_of, no_item, not_copied_for,
    not_in_copy, offered, DocTitle, HeldAs, Item, ItemKind, Point, PointKind, ReviewDoc, ReviewWith, FOLDER_ID,
    FOLDER_NEW, IDENTITY_ID, SEASON_ID,
};
use crate::review_tv::{self, EXTRA, FIRST_ID, NOT_WANTED};

pub use questions::{Choice, Does, Field, Question, QuestionId};
pub use renew::Renewed;
pub use request::Missing;

/// The field that asks what becomes of the titles of the right length that were not copied (design part 6.1).
pub const COPIED_ID: &str = "copied";
/// The field that asks whether a movie that is too short for the disc is the whole one (design part 6.4).
pub const WHOLE_ID: &str = "whole";
/// The field that asks what becomes of a copy that may be damaged (design part 6.8).
pub const DAMAGE_ID: &str = "damage";

/// The words that only a `Flow` has. None of them is ever in a request.
const GO_ON: &str = "go_on";
const DELETE_AND_REMEMBER: &str = "delete_and_remember";
const LOOK_AGAIN: &str = "look_again";
const USE: &str = "use";
const ANOTHER_MOVIE: &str = "another_movie";
const DELETE: &str = "delete";
const KEEP_OLD: &str = "keep_old";
pub(crate) const AS_IT_IS: &str = "as_it_is";

/// The sheet's words for sound that the rules here and `review_words::filed` speak of.
pub(crate) const KEEP: &str = "keep";
pub(crate) const DEFAULT: &str = "default";

/// Who gave an answer. A later rip of the disc treats the two differently (KP3-E1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    /// The user, by a click or a typed word, also when it was the choice made already.
    User,
    /// Next or Enter on what was proposed or stood. It is sent, but the user named nothing by it.
    Proposal,
}

/// The answer that a field has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Given {
    pub word: String,
    pub by: By,
}

/// One review: the sheet in hand and the answers given to it so far.
#[derive(Clone, Debug)]
pub struct Flow {
    doc: ReviewDoc,
    /// The answers by field ID. That of a group of titles is under its first title's items, also while that title is
    /// left out.
    given: BTreeMap<String, Given>,
    /// The titles whose sound or subtitles are asked one by one and not as a group's.
    alone: BTreeSet<(PointKind, String)>,
    /// The damaged videos that the answer about damage was given for, by their keys as the sheet's points have them.
    damage_given_for: BTreeSet<Option<String>>,
    /// What the sheet in hand was asked for with. The job's own is asked for with nothing.
    asked: ReviewWith,
    /// The season that the job's own sheet has, which a season answered is compared with.
    own_season: Option<u32>,
}

/// What the answers are for (`Flow::answered_for`): an answer that depends on one of these goes when it changes.
#[derive(Clone, Copy)]
struct AnsweredFor {
    /// The movie or show answered, else the job's own.
    work: Option<TmdbIdentity>,
    season: Option<u32>,
    /// The movie or show that is shown as chosen, which can also be one that the list proposes.
    shown: Option<TmdbIdentity>,
}

impl Flow {
    /// A review of `doc`, the job's own sheet, without an answer.
    pub fn new(doc: ReviewDoc) -> Flow {
        let own_season = doc.show.as_ref().and_then(|show| show.season);
        let (given, alone, damage_given_for) = (BTreeMap::new(), BTreeSet::new(), BTreeSet::new());
        Flow { doc, given, alone, damage_given_for, asked: ReviewWith::default(), own_season }
    }

    pub fn doc(&self) -> &ReviewDoc {
        &self.doc
    }

    /// The answer of the field `field`, as it was given. Use: `lazymkvctl review`, which prints the answers.
    pub fn given(&self, field: &str) -> Option<&Given> {
        self.given.get(field)
    }

    /// The movie or show the answers are for: the one answered, else the job's own.
    pub fn identity(&self) -> Option<TmdbIdentity> {
        self.answered_identity().or(self.doc.identity.tmdb)
    }

    /// Answers `field` with `word`. A word that is no answer is refused as the engine refuses it, and nothing changes.
    /// So is one that is given as the proposal and is not it: what is only passed is sent as what stands. Of the movie
    /// or show both the list's proposal and the job's own can be passed, whichever of them is shown as chosen.
    ///
    /// A few answers change another one. Another movie or show takes back what was only proposed for the season and the
    /// first episode; another season takes back what was proposed for the first episode. Once another movie or show is
    /// shown as chosen, the answer about the copy goes, since "delete it and remember the movie" named the one before.
    /// A second sound track that plays first takes that from the one before it, which stays kept. An answer about a
    /// file in the way is forgotten once its video goes to another place (RF-R17), and one that comes after that is not
    /// kept, so the question is open again if the video comes back. "The old one" is forgotten too once the user keeps
    /// that video by a later answer. The answer about damage is forgotten once a damaged video is kept that it was not
    /// given for. And the copy is deleted for the movie or show that is shown as chosen: without an answer to that
    /// question, that one counts as passed.
    pub fn answer(&mut self, field: &str, word: &str, by: By) -> Result<(), Refusal> {
        let mut word = self.read(field, word.trim())?;
        if by == By::Proposal {
            let can_be_passed = match field {
                IDENTITY_ID => {
                    let mut either = [self.listed_identity(), self.own_identity()].into_iter().flatten();
                    either.any(|identity| identity_word(identity) == word)
                }
                _ => self.proposal(field)?.as_ref() == Some(&word),
            };
            if !can_be_passed {
                let message = format!("\"{word}\" is not what is proposed for {field}");
                return Err(Refusal::new(RefusalCode::NotAChoice, message).about(field));
            }
            word = self.as_accepted(field, word)?;
        }
        self.put(field, Given { word, by });
        Ok(())
    }

    /// Takes the words of one command, each with the ID it answers, as the user typed them: all of them, or none when
    /// the engine would refuse to read them. So the words that only a `Flow` has are none. Use: `lazymkvctl review`.
    pub fn answer_typed(&mut self, words: &[(String, String)]) -> Result<(), Refusal> {
        answers_given(&self.doc, words, &BTreeSet::new())?;
        words.iter().for_each(|(field, word)| self.keep_typed(field, word));
        Ok(())
    }

    /// Keeps `word`, which the user typed for `field`, as `answer` does, but for two things. It is not refused here:
    /// `answers` refuses it, or the engine. And of two sound tracks that are both to play first neither gives way, so
    /// that the engine refuses them (RF-E26).
    ///
    /// Only for a program that asks one question after the other, does not show an answer again once it is given, and
    /// has them all read at the end: `lazymkvctl review`. One that shows the questions with their answers, as the
    /// desktop app does, calls `answer`: it says at once what is wrong, and shows which track plays first.
    pub fn keep_typed(&mut self, field: &str, word: &str) {
        let word = word.trim();
        let word = self.read(field, word).unwrap_or_else(|_| word.to_string());
        self.keep(field, Given { word, by: By::User });
    }

    /// Next or Enter on `field`: its proposal becomes the answer. An answer that is there already stays. Refused where
    /// nothing is proposed, but where the field can stay open: the first episode, a title that lazymkv decides on, and
    /// one that takes no answer. Also for a field that must be chosen (`Field.must_choose`), as `lazymkvctl` takes
    /// Enter there; `missing` still names it, and the page asks for a choice instead.
    ///
    /// The movie or show can be accepted without its question too, since the answers after a copy of the whole disc
    /// carry it (RF-R16). Where the sheet of such a disc does not ask for it, neither does `missing`, so the program
    /// calls `accept("identity")` by itself before the approval; else a show would not be named in it. The job's own is
    /// taken there, whatever the list starts with, also on a sheet asked for with `all`, which has the question.
    pub fn accept(&mut self, field: &str) -> Result<(), Refusal> {
        if self.given.contains_key(field) {
            return Ok(());
        }
        let Some(word) = self.proposal(field)? else {
            return if self.can_stay_open(field) { Ok(()) } else { Err(self.not_answered(field)) };
        };
        let word = self.as_accepted(field, word)?;
        self.put(field, Given { word, by: By::Proposal });
        Ok(())
    }

    /// What is proposed for `field`; refused for a field that no question has.
    fn proposal(&self, field: &str) -> Result<Option<String>, Refusal> {
        if field == IDENTITY_ID {
            return Ok(self.proposed_identity());
        }
        let mut fields = self.questions().into_iter().flat_map(|question| question.fields);
        Ok(fields.find(|each| each.id == field).ok_or_else(|| no_item(&self.doc, field))?.proposed)
    }

    /// The proposal `word` of `field` in the form it is kept in.
    fn as_accepted(&self, field: &str, mut word: String) -> Result<String, Refusal> {
        if let Some((title, item)) = self.item(field) {
            if item.kind == ItemKind::Title && cut_word(&word) == Some("") {
                return Err(cut_needs_name(title.scan_title, field));
            }
            // What is accepted is how the track stands, also while another one plays first (`shown`).
            if item.kind == ItemKind::Audio && word != AS_IT_IS {
                word.clone_from(&item.stands);
            }
        }
        Ok(word)
    }

    /// Takes the answer of `field` back.
    pub fn take_back(&mut self, field: &str) {
        let before = self.answered_for();
        self.given.remove(field);
        if field == WHOLE_ID {
            self.forget_the_other_movie();
        }
        self.forget_what_was_of_another(before);
        self.settle();
    }

    /// Makes a question of each title of the group `group` ("Answer for each episode"). Each starts with the group's
    /// answers.
    pub fn one_by_one(&mut self, group: &QuestionId) {
        let (kind, first) = match group {
            QuestionId::Sound(first) => (PointKind::Audio, first),
            QuestionId::Subtitles(first) => (PointKind::Subtitles, first),
            _ => return,
        };
        let points = self.doc.points.iter().filter(|point| point.kind == kind && point.group.first() == Some(first));
        for point in points {
            for key in &point.group {
                self.alone.insert((kind, key.clone()));
                for (of_the_first, theirs) in positions(&self.doc, point, key) {
                    if let Some(given) = self.given.get(&of_the_first).cloned() {
                        self.given.entry(theirs).or_insert(given);
                    }
                }
            }
        }
    }

    /// What the engine has to be asked for before the questions go on: a sheet for this movie or show, this season and
    /// this first episode (each None as the job has it). None while the sheet in hand fits. The new one goes to
    /// `renew`. An engine that does not make what it is asked for leaves the same wish, so a program that asks in a
    /// loop stops there; else the loop has no end.
    pub fn wants(&self) -> Option<ReviewWith> {
        let (built, season, first) = self.built();
        let identity = self.identity();
        let is_show = identity.map_or(self.doc.tv, |identity| identity.kind == TmdbKind::Tv);
        let number = |field: &str| self.number(field).filter(|_| is_show);
        let with = ReviewWith { identity, season: number(SEASON_ID), first: number(FIRST_ID) };
        // An answer that was taken back counts too: the sheet in hand was made with it.
        let differs = |given: Option<u32>, has: Option<u32>, asked: Option<u32>| match given {
            Some(_) => given != has,
            None => is_show && asked.is_some(),
        };
        let other = identity != built
            || differs(with.season, season, self.asked.season)
            || differs(with.first, first, self.asked.first);
        (other && with != self.asked).then_some(with)
    }

    /// What the sheet in hand was asked for with: the same is asked for again when the job changed and nothing else is
    /// wanted (`wants`).
    pub fn asked(&self) -> &ReviewWith {
        &self.asked
    }

    /// The folder answered; None without an answer, for "look again", and for the folder that a filed job is in.
    pub fn folder(&self) -> Option<FolderAnswer> {
        let word = &self.given.get(FOLDER_ID)?.word;
        folder_answer(&self.doc, self.doc.folder.as_ref()?, word).ok().flatten()
    }

    /// Whether the folder answered is another than the one the sheet's paths are in: `DocFolder.using`, else the
    /// namer's own.
    pub fn moves_folder(&self) -> bool {
        let using = self.doc.folder.as_ref().and_then(|folder| folder.using.as_ref());
        match self.folder() {
            Some(FolderAnswer::Use(name)) => using != Some(&name),
            Some(FolderAnswer::New) => using.is_some(),
            None => false,
        }
    }

    /// Whether the job leaves the paths that the sheet shows for it: it goes to another folder, or is another movie or
    /// show than the one whose paths they are.
    pub fn leaves_its_paths(&self) -> bool {
        self.moves_folder() || self.identity() != self.doc.identity.tmdb
    }

    // ---- What the answers say so far ----

    fn answered_identity(&self) -> Option<TmdbIdentity> {
        identity_of(&self.doc, &self.given.get(IDENTITY_ID)?.word).ok()
    }

    /// The number answered for the season or the first episode.
    fn number(&self, field: &str) -> Option<u32> {
        self.given.get(field)?.word.parse().ok()
    }

    /// What the answers are for now (`forget_what_was_of_another`).
    fn answered_for(&self) -> AnsweredFor {
        let is_own = self.identity() == self.doc.identity.tmdb;
        let without_an_answer = match self.asked.season {
            // The sheet in hand was made with a season that is not answered any more, so it does not say which one the
            // next sheet has. Of the job's own movie or show that is known.
            Some(_) => self.own_season.filter(|_| is_own),
            None => self.doc.show.as_ref().and_then(|show| show.season),
        };
        let season = self.number(SEASON_ID).or(without_an_answer);
        AnsweredFor { work: self.identity(), season, shown: self.shown_identity() }
    }

    /// The season that a number without one is of.
    fn season(&self) -> Option<u32> {
        self.number(SEASON_ID).or(self.doc.show.as_ref().and_then(|show| show.season))
    }

    /// Whether "The old one" is the answer about any file in the way.
    fn keeps_an_old_one(&self) -> bool {
        self.doc.titles.iter().any(|title| self.keeps_the_old(&title.key))
    }

    /// The movie or show, the season and the first episode that the sheet in hand was made for. A sheet from before it
    /// said so is the job's own.
    fn built(&self) -> (Option<TmdbIdentity>, Option<u32>, Option<u32>) {
        match &self.doc.built_for {
            Some(built) => (built.identity, built.season, built.first),
            None => (self.doc.identity.tmdb, self.own_season, None),
        }
    }

    fn says(&self, field: &str, word: &str) -> bool {
        self.given.get(field).is_some_and(|given| given.word == word)
    }

    fn point(&self, kind: PointKind) -> Option<&Point> {
        self.doc.points.iter().find(|point| point.kind == kind)
    }

    fn title(&self, key: &str) -> Option<&DocTitle> {
        self.doc.titles.iter().find(|title| title.key == key)
    }

    fn item(&self, id: &str) -> Option<(&DocTitle, &Item)> {
        self.doc.titles.iter().find_map(|title| Some((title, title.items.iter().find(|item| item.id == id)?)))
    }

    /// Whether the video `key` is not kept as the movie or an episode: it is answered so or, without an answer, starts
    /// so; or the file that is there stays in its place.
    fn is_left(&self, key: &str) -> bool {
        self.keeps_the_old(key) || self.title(key).is_some_and(|title| self.is_left_by_its_row(title))
    }

    fn is_left_by_its_row(&self, title: &DocTitle) -> bool {
        let Some(row) = row_of(title) else { return false };
        let word = self.given.get(&row.id).map(|given| given.word.clone()).or_else(|| self.starts_as(title, row));
        word.is_some_and(|word| [NOT_WANTED, EXTRA].contains(&word.as_str()))
    }

    /// Whether "The old one" is the answer about the file in the way of the video `key`.
    fn keeps_the_old(&self, key: &str) -> bool {
        self.says(&format!("{key} collision"), KEEP_OLD)
    }

    /// Whether the video of the collision item `item` no longer goes to the path of the file there (RF-R17), whatever
    /// that item's own answer is: it is another movie or show, in another folder, another version, in another season,
    /// another episode, or left out. A number that stands and that nobody changes keeps its season when one is
    /// answered; a number that the sheet only suggests moves with the season and the first episode, while the path is
    /// still that of the old one.
    fn goes_elsewhere(&self, title: &DocTitle, item: &Item) -> bool {
        if self.leaves_its_paths() || self.is_left_by_its_row(title) {
            return true;
        }
        let Some(row) = row_of(title) else { return false };
        let given = self.given.get(&row.id).map(|given| given.word.as_str());
        if row.kind == ItemKind::Title {
            return given.is_some_and(|word| version(word) != version(&row.stands));
        }
        let role = match (given, &title.episode) {
            (Some(word), _) => review_tv::episode_answer(&row.id, word, self.season(), self.doc.extras_kept).ok(),
            (None, Some(line)) if line.suggested => {
                let season = self.season().or(line.season);
                season.map(|season| TitleRole::Episodes { season, episodes: line.episodes.clone() })
            }
            (None, _) => None,
        };
        let Some(TitleRole::Episodes { season, episodes }) = role else { return false };
        !item.path.as_deref().is_some_and(|path| names_episodes(path, season, &episodes))
    }

    /// Whether another sound track of the title than `item` was given the first place.
    fn another_plays_first(&self, title: &DocTitle, item: &Item) -> bool {
        title.items.iter().any(|other| other.id != item.id && self.was_given_the_first_place(other))
    }

    /// Whether the sound track `item` plays first by its answer, and not only as it stands.
    fn was_given_the_first_place(&self, item: &Item) -> bool {
        let given = self.given.get(&item.id).filter(|_| item.kind == ItemKind::Audio);
        given.is_some_and(|given| given.word == DEFAULT && !stands_first(item, given))
    }

    // ---- Reading and keeping an answer ----

    /// `word` as an answer of `field`, in the form it is kept in; Err is the refusal.
    fn read(&self, field: &str, word: &str) -> Result<String, Refusal> {
        let one_of = |words: &[&str]| match words.contains(&word) {
            true => Ok(word.to_string()),
            false => {
                let message = format!("\"{word}\" is not an answer for {field} ({})", words.join(", "));
                Err(Refusal::new(RefusalCode::NotAChoice, message).about(field))
            }
        };
        match field {
            IDENTITY_ID => identity_of(&self.doc, word).map(identity_word),
            SEASON_ID if self.takes_a_season() => review_tv::season_answer(word).map(|season| season.to_string()),
            FIRST_ID if self.asks_the_first() => review_tv::first_answer(word).map(|first| first.to_string()),
            COPIED_ID if self.asks_what_was_copied() => one_of(&[GO_ON, DELETE_AND_REMEMBER]),
            WHOLE_ID if self.short_alone().is_some() => one_of(&[USE, ANOTHER_MOVIE]),
            DAMAGE_ID if !self.damaged().is_empty() => one_of(&[USE, DELETE]),
            FOLDER_ID => self.read_folder(word),
            _ => self.read_item(field, word),
        }
    }

    fn read_folder(&self, word: &str) -> Result<String, Refusal> {
        let folder = self.doc.folder.as_ref().ok_or_else(|| no_item(&self.doc, FOLDER_ID))?;
        if word == LOOK_AGAIN && folder.gone.is_some() {
            return Ok(word.to_string());
        }
        let word = if word.eq_ignore_ascii_case(FOLDER_NEW) { FOLDER_NEW } else { word };
        folder_answer(&self.doc, folder, word)?;
        Ok(word.parse::<usize>().map_or_else(|_| word.to_string(), |place| place.to_string()))
    }

    fn read_item(&self, id: &str, word: &str) -> Result<String, Refusal> {
        let (title, item) = self.item(id).ok_or_else(|| no_item(&self.doc, id))?;
        match item.kind {
            ItemKind::Audio if word == AS_IT_IS && item.special => return Ok(word.to_string()),
            ItemKind::Collision if word == KEEP_OLD => return Ok(word.to_string()),
            ItemKind::Audio | ItemKind::Subtitle | ItemKind::Collision => {
                return offered(&self.doc, id, word).map(|_| word.to_string());
            }
            ItemKind::Title | ItemKind::Episode => {}
        }
        if let Some(refused) = not_copied_for(title, word) {
            return Err(refused);
        }
        let (kept, role) = match item.kind {
            ItemKind::Episode => {
                // A number without a season is taken: the season is asked in the same question (`Missing::Season`).
                let season = self.season().or(Some(0));
                let role = review_tv::episode_answer(id, word, season, self.doc.extras_kept)?;
                let kept = match role {
                    TitleRole::Ignored => NOT_WANTED.to_string(),
                    TitleRole::Extra => EXTRA.to_string(),
                    _ => word.to_ascii_lowercase(),
                };
                (kept, role)
            }
            _ => {
                offered(&self.doc, id, word)?;
                let role = film_role(word).ok_or_else(|| cut_needs_name(title.scan_title, id))?;
                (word.to_string(), role)
            }
        };
        let is_out = matches!(role, TitleRole::Ignored | TitleRole::Extra);
        if title.missing_from_copy && !is_out {
            return Err(not_in_copy(title.scan_title, &title.key));
        }
        // The numbers of a title that was never taken out of a copy are not refused, as `check_episodes` has it.
        let numbered = title.left_out.is_none() && item.kind == ItemKind::Episode && !is_out;
        has_no_file(&self.doc, title, &role).filter(|_| !numbered).map_or(Ok(kept), Err)
    }

    fn put(&mut self, field: &str, given: Given) {
        if given.word == DEFAULT {
            self.take_the_first_place(field, &given);
        }
        self.keep(field, given);
    }

    /// Keeps the answer `given` of `field`, and forgets what was said of something else than it now is. Each word that
    /// a program gives comes through here, by `answer`, `accept` or `keep_typed`.
    fn keep(&mut self, field: &str, given: Given) {
        if field == COPIED_ID && given.word == DELETE_AND_REMEMBER {
            self.pass_the_shown_identity();
        }
        let before = self.answered_for();
        if field == DAMAGE_ID {
            self.damage_given_for = self.damaged().into_iter().map(|point| point.title_key.clone()).collect();
        }
        let by = given.by;
        self.given.insert(field.to_string(), given);
        match field {
            WHOLE_ID if self.says(WHOLE_ID, USE) => self.forget_the_other_movie(),
            // Next says nothing new of the video, so it does not take back what the user said of the file.
            _ if by == By::User => self.forget_the_old_one(field),
            _ => {}
        }
        self.forget_what_was_of_another(before);
        // The movie of the job is no other one, so whether it is the whole movie is open again.
        if field == IDENTITY_ID && self.wants_another_movie() {
            self.given.remove(WHOLE_ID);
        }
        self.settle();
    }

    /// Only one sound track of a title plays first: one that was given the place before `field` stays kept. One that
    /// only stands there gives it up by itself (`shown`).
    fn take_the_first_place(&mut self, field: &str, given: &Given) {
        let Some((title, item)) = self.item(field).filter(|(_, item)| item.kind == ItemKind::Audio) else { return };
        if stands_first(item, given) {
            return;
        }
        let others = title.items.iter().filter(|other| other.id != field && self.was_given_the_first_place(other));
        let ids: Vec<String> = others.map(|other| other.id.clone()).collect();
        for id in ids {
            self.given.entry(id).and_modify(|given| given.word = KEEP.to_string());
        }
    }

    /// Forgets what was only proposed, or said, for another movie, show or season than the answers are for now: each
    /// answer, and each one that is taken back, comes through here with what they were for `before` (`answered_for`).
    fn forget_what_was_of_another(&mut self, before: AnsweredFor) {
        let now = self.answered_for();
        if now.work != before.work {
            self.drop_proposal(SEASON_ID);
        }
        if (now.work, now.season) != (before.work, before.season) {
            self.drop_proposal(FIRST_ID);
        }
        // Its words named the one that was shown, which would no longer be the one that is remembered.
        if now.shown != before.shown {
            self.given.remove(COPIED_ID);
        }
    }

    /// "Delete this copy and remember it" names the movie or show that is shown as chosen. Where that question has no
    /// answer, that one is passed, so that it is the one that is remembered.
    fn pass_the_shown_identity(&mut self) {
        let shown = self.proposed_identity().filter(|_| !self.given.contains_key(IDENTITY_ID));
        if let Some(word) = shown {
            self.keep(IDENTITY_ID, Given { word, by: By::Proposal });
        }
    }

    /// Forgets "The old one" at a video that the answer `field` keeps after all.
    fn forget_the_old_one(&mut self, field: &str) {
        let kept = self.doc.titles.iter().find(|title| row_of(title).is_some_and(|row| row.id == field));
        let kept = kept.filter(|title| self.keeps_the_old(&title.key) && !self.is_left_by_its_row(title));
        if let Some(file) = kept.map(|title| format!("{} collision", title.key)) {
            self.given.remove(&file);
        }
    }

    fn drop_proposal(&mut self, field: &str) {
        if self.given.get(field).is_some_and(|given| given.by == By::Proposal) {
            self.given.remove(field);
        }
    }

    /// Whether the short movie is said to be another one, and which one is not answered.
    fn wants_another_movie(&self) -> bool {
        self.says(WHOLE_ID, ANOTHER_MOVIE)
            && self.answered_identity().is_none_or(|identity| Some(identity) == self.doc.identity.tmdb)
    }

    /// The movie picked after "It is another movie" goes with that answer, when nothing else asks for it.
    fn forget_the_other_movie(&mut self) {
        if self.point(PointKind::Identity).is_none() {
            self.given.remove(IDENTITY_ID);
        }
    }

    /// Whether a damaged video is asked about that the answer about damage was not given for. One that is no longer
    /// asked about does not count.
    fn asks_about_other_damage(&self) -> bool {
        self.damaged().iter().any(|point| !self.damage_given_for.contains(&point.title_key))
    }

    /// Forgets the answer about each file in the way whose video goes elsewhere (RF-R17), and the one about damage once
    /// it would count for a video that nobody was asked about.
    fn settle(&mut self) {
        let collisions = self.doc.titles.iter().flat_map(|title| title.items.iter().map(move |item| (title, item)));
        let moved = collisions
            .filter(|(title, item)| item.kind == ItemKind::Collision && self.goes_elsewhere(title, item))
            .map(|(_, item)| item.id.clone());
        for id in moved.collect::<Vec<String>>() {
            self.given.remove(&id);
        }
        // After that: a video that gave way to the file that is there can be kept again.
        if self.asks_about_other_damage() {
            self.given.remove(DAMAGE_ID);
        }
    }

    /// Whether `field` may be left without an answer where nothing is proposed.
    fn can_stay_open(&self, field: &str) -> bool {
        if field == FIRST_ID {
            return true;
        }
        let row = self.item(field).filter(|(_, item)| matches!(item.kind, ItemKind::Title | ItemKind::Episode));
        row.is_some_and(|(title, _)| {
            let decides = self.doc.held == HeldAs::AfterCopy && self.doc.extras_kept;
            is_out_of_reach(title) || (decides && !title.episode.as_ref().is_some_and(review_tv::wants_a_number))
        })
    }

    /// The refusal of Next or Enter on `field`, which has no proposal and needs an answer.
    fn not_answered(&self, field: &str) -> Refusal {
        let job = &self.doc.job;
        if field == SEASON_ID {
            let message = format!("job {job}: the season is not known. Give its number, or 0 for the specials.");
            return Refusal::new(RefusalCode::NeedsASeason, message).about(SEASON_ID);
        }
        if let Some((title, _)) = self.item(field).filter(|(_, item)| item.kind == ItemKind::Episode) {
            return review_tv::no_episode(&self.doc, title);
        }
        Refusal::new(RefusalCode::NeedsAnAnswer, format!("job {job}: {field} needs an answer")).about(field)
    }
}

/// The word that an identity is answered and sent with.
fn identity_word(identity: TmdbIdentity) -> String {
    format!("{} {}", identity.kind.as_str(), identity.id)
}

/// The item that says what a title is: a movie's title item or a show's episode item.
fn row_of(title: &DocTitle) -> Option<&Item> {
    title.items.iter().find(|item| matches!(item.kind, ItemKind::Title | ItemKind::Episode))
}

/// The role of a movie's title that `word` says; None for a version without a name that can be used.
fn film_role(word: &str) -> Option<TitleRole> {
    match cut_word(word) {
        Some(name) => cut_name(name).ok().map(|edition| TitleRole::Cut { edition }),
        None if word == NOT_WANTED => Some(TitleRole::Ignored),
        None if word == EXTRA => Some(TitleRole::Extra),
        None => Some(TitleRole::Feature),
    }
}

/// The name in the file of the version that `word` says, in lower case; None for the movie itself, which the
/// theatrical cut is too, and for a word that is no version.
fn version(word: &str) -> Option<String> {
    let name = cut_word(word).and_then(|name| cut_name(name).ok())?;
    (!is_theatrical(Some(&name))).then(|| name.to_lowercase())
}

/// Whether `given` only confirms that the sound track `item` plays first, as it stands.
fn stands_first(item: &Item, given: &Given) -> bool {
    given.by == By::Proposal && item.stands == DEFAULT
}

/// Whether the title has no file that an answer could put in the library: the copy does not hold it, or it was never
/// taken out of it. An extra that was left out has none either, but it can still be called one.
fn is_out_of_reach(title: &DocTitle) -> bool {
    title.missing_from_copy || (title.not_extracted && title.left_out.is_none())
}

/// The items of the title `key` on `point`, each as (the item of the group's first title at its place, its own).
fn positions(doc: &ReviewDoc, point: &Point, key: &str) -> Vec<(String, String)> {
    match point.group.len() > 1 {
        true => review_tv::group_items(doc, point, key),
        false => point.items.iter().map(|id| (id.clone(), id.clone())).collect(),
    }
}
