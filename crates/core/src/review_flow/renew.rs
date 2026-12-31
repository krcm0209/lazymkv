//! What stays of the answers when the engine gives another sheet of the job (the review page's design, part 5.4): an
//! answer stays where its question, the choices and what is proposed are the same.

use std::collections::BTreeSet;

use crate::folders::FoundFolder;
use crate::lookup::tmdb::TmdbIdentity;
use crate::review_doc::{Item, ItemKind, Point, PointKind, ReviewDoc, ReviewWith, FOLDER_ID, IDENTITY_ID, SEASON_ID};
use crate::review_facts::Fact;
use crate::review_tv::FIRST_ID;

use super::questions::members;
use super::request::is_track;
use super::{
    identity_word, positions, By, Choice, Field, Flow, Given, Question, QuestionId, ANOTHER_MOVIE, COPIED_ID,
    DAMAGE_ID, LOOK_AGAIN, WHOLE_ID,
};

/// What became of the answers. Def: the review page's answers, task 7.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Renewed {
    /// How many answers are still given.
    pub kept: usize,
    /// The questions that are not answered and were not asked like this before, or whose answer is among `dropped`.
    /// Also, answered or not, those that say something that the old sheet did not, or that are about a track or title
    /// that is in doubt only now; and the episodes of another show, since the numbers that stay were typed for the
    /// first one's (RF-E29).
    pub new: Vec<QuestionId>,
    /// The fields whose answers are gone, since something about their question is different. Not among them is an
    /// answer about a file in the way whose video goes elsewhere now (RF-R17).
    pub dropped: Vec<String>,
}

impl Flow {
    /// Takes `doc` in place of the sheet in hand: the one that `wants` asked for, or the job's present one after the
    /// job changed. A sheet that says that it was made for something else is taken too, and `wants` asks again.
    ///
    /// What the user picked or typed as the movie or show, the season, the first episode and a title's episodes stays,
    /// for another show too (RF-E25, RF-E29); its episodes are then among `Renewed.new`. A folder is found again by its
    /// name, the answer about a file in the way stays while it is the same file, and the one about damage while no
    /// other damage is asked about. What was only passed goes once the track or title is in doubt, and the job's own
    /// movie or show that was passed once the job asks which one it is.
    pub fn renew(&mut self, doc: ReviewDoc) -> Renewed {
        let asked = made_with(&doc, self.wants().unwrap_or_else(|| self.asked.clone()));
        let mut next = Flow { asked, own_season: self.own_season, ..Flow::new(doc) };
        let is_own = next.built().0 == next.doc.identity.tmdb;
        if is_own && next.asked.season.is_none() {
            next.own_season = next.doc.show.as_ref().and_then(|show| show.season);
        }
        let old = std::mem::replace(self, next);
        let mut dropped = old.moved_to(self);
        self.group_again(&old);
        // An answer that the new sheet does not take is none, whatever stayed the same.
        // The one about damage is not read, since all the videos it is about may be left out and come back.
        let is_unread = |(field, given): &(&String, &Given)| {
            given.by == By::User && *field != DAMAGE_ID && self.read(field, &given.word).is_err()
        };
        let unread: Vec<String> = self.given.iter().filter(is_unread).map(|(field, _)| field.clone()).collect();
        for field in unread {
            self.given.remove(&field);
            dropped.push(field);
        }
        let was_about_damage = self.given.contains_key(DAMAGE_ID);
        self.settle();
        if was_about_damage && !self.given.contains_key(DAMAGE_ID) {
            dropped.push(DAMAGE_ID.to_string());
        }
        let before: Vec<Asks> = old.questions().iter().map(|question| old.asks(question)).collect();
        let is_another = old.built().0 != self.built().0;
        let is_new = |question: &&Question| {
            let open: Vec<&Field> = question.fields.iter().filter(|field| field.given.is_none()).collect();
            let lost = || open.iter().any(|field| dropped.contains(&field.id));
            let of_another = is_another && question.id == QuestionId::Episodes;
            let is_open_again = || !open.is_empty() && (lost() || !before.contains(&self.asks(question)));
            of_another || self.says_more(question, &old) || is_open_again()
        };
        let questions = self.questions();
        let new = questions.iter().filter(is_new).map(|question| question.id.clone()).collect();
        Renewed { kept: self.given.len(), new, dropped }
    }

    /// Gives `next` the answers that still fit, those of a group for each of its titles, and returns the fields of the
    /// others. An answer that no title of a group keeps is named once, by the group's field.
    fn moved_to(&self, next: &mut Flow) -> Vec<String> {
        let mut dropped = Vec::new();
        let is_no_track = |(field, _): &(&String, &Given)| !self.item(field).is_some_and(|(_, item)| is_track(item));
        // The movie or show comes first: what was not copied is asked about once it is known. "It is another movie"
        // comes before that too, since it says which one is shown as chosen.
        let mut fields: Vec<(&String, &Given)> = self.given.iter().filter(is_no_track).collect();
        fields.sort_by_key(|(field, _)| match field.as_str() {
            IDENTITY_ID => 0,
            WHOLE_ID => 1,
            _ => 2,
        });
        for (field, given) in fields {
            match self.moved(field, given, next) {
                Some(given) => {
                    next.given.insert(field.clone(), given);
                }
                // The other movie is picked, so whether the first one is whole is settled.
                None if field == WHOLE_ID && given.word == ANOTHER_MOVIE => {}
                None => dropped.push(field.clone()),
            }
        }
        for title in &self.doc.titles {
            for item in title.items.iter().filter(|item| is_track(item)) {
                let Some(given) = self.track_answer(title, item).0 else { continue };
                let stays = given.by == By::User || !self.is_in_doubt_only_on(next, item);
                match stays && self.is_the_same_track(item, next) {
                    true => {
                        next.given.insert(item.id.clone(), given.clone());
                    }
                    false => dropped.push(item.id.clone()),
                }
            }
        }
        for point in self.doc.points.iter().filter(|point| point.group.len() > 1 && self.is_asked_as_one(point)) {
            let places: Vec<(String, String)> =
                point.group.iter().flat_map(|key| positions(&self.doc, point, key)).collect();
            for field in &point.items {
                let theirs = |id: &String| places.iter().any(|(first, id_of_it)| first == field && id_of_it == id);
                let all = places.iter().filter(|(first, _)| first == field).all(|(_, id)| dropped.contains(id));
                dropped.retain(|id| !all || id == field || !theirs(id));
            }
        }
        dropped
    }

    /// The answer `given` of `field`, which is no track's, in the words of the sheet of `next`; None when it no longer
    /// fits.
    fn moved(&self, field: &str, given: &Given, next: &mut Flow) -> Option<Given> {
        let is_the_users = given.by == By::User;
        let same = |stays: bool| stays.then(|| given.clone());
        let same_work = self.built().0 == next.built().0;
        match field {
            IDENTITY_ID => {
                let is_it = |identity: Option<TmdbIdentity>| identity.map(identity_word).as_ref() == Some(&given.word);
                // The job asks only now, and the job's own went along without a question. Another one that was passed
                // was asked about, and the new sheet is made for it.
                let is_asked_now = next.is_open_kind(PointKind::Identity) && !self.is_open_kind(PointKind::Identity);
                let is_no_answer = is_asked_now && is_it(next.doc.identity.tmdb);
                // What the new sheet was asked for is not taken back, though the list proposes another one.
                let likely = |flow: &Flow| (flow.listed_identity(), flow.doc.identity.tmdb);
                let still_fits = is_it(next.built().0) || likely(self) == likely(next);
                same(is_the_users || (still_fits && !is_no_answer))
            }
            SEASON_ID => {
                let proposed = next.doc.show.as_ref().map(|show| show.season.map(|season| season.to_string()));
                same(proposed.is_some_and(|season| is_the_users || season.as_ref() == Some(&given.word)))
            }
            FIRST_ID => {
                let start = next.doc.show.as_ref().map(|show| show.start.to_string());
                same(next.asks_the_first() && (is_the_users || start.as_ref() == Some(&given.word)))
            }
            FOLDER_ID => self.moved_folder(given, next).filter(|_| same_work),
            COPIED_ID | WHOLE_ID => {
                let (old, new) = (self.facts_of(field), next.facts_of(field));
                // The answer about what was not copied is given for the movie or show that would be remembered, which
                // is the one shown as chosen.
                let is_of_this_one = field != COPIED_ID || self.shown_identity() == next.shown_identity();
                same(is_of_this_one && old.is_some() && old == new)
            }
            // What it was given for goes with it, so that it is known which damage is another one.
            DAMAGE_ID => {
                let same_damage = |key: &&Option<String>| {
                    let new = next.damage_of(key);
                    new.is_some() && new.map(|point| &point.facts) == self.damage_of(key).map(|point| &point.facts)
                };
                let still: BTreeSet<Option<String>> =
                    self.damage_given_for.iter().filter(same_damage).cloned().collect();
                let stays = !still.is_empty();
                next.damage_given_for = still;
                same(stays)
            }
            _ => {
                let ((old_title, old), (title, new)) = (self.item(field)?, next.item(field)?);
                same(match old.kind {
                    ItemKind::Collision => is_the_same_file(old, new),
                    _ if !is_the_users && self.is_in_doubt_only_on(next, new) => false,
                    _ if self.asks_about(&old_title.key, old) && !next.asks_about(&title.key, new) => false,
                    // A number that the user typed stays. What the sheet doubts is its own number.
                    ItemKind::Episode if is_the_users => {
                        next.starts_as(title, new).as_ref() != Some(&given.word) || self.has_no_new_doubt(field, next)
                    }
                    _ => self.is_the_same_row(field, next),
                })
            }
        }
    }

    fn moved_folder(&self, given: &Given, next: &Flow) -> Option<Given> {
        let (old, new) = (self.doc.folder.as_ref()?, next.doc.folder.as_ref()?);
        let found = |word: &str| -> Option<&FoundFolder> { old.found.get(word.parse::<usize>().ok()?.checked_sub(1)?) };
        let word = match found(&given.word) {
            Some(folder) => (new.found.iter().position(|each| each == folder)? + 1).to_string(),
            None => {
                let same = if given.word == LOOK_AGAIN { old.gone == new.gone } else { old.new == new.new };
                same.then(|| given.word.clone())?
            }
        };
        let is_proposed = next.folder_question()?.fields.first()?.proposed.as_ref() == Some(&word);
        (given.by == By::User || is_proposed).then_some(Given { word, by: given.by })
    }

    /// What the question of what was copied is about, or the one about the short movie; None when it is not asked.
    fn facts_of(&self, field: &str) -> Option<Vec<&Fact>> {
        match field {
            COPIED_ID => self.asks_what_was_copied().then(|| self.not_copied().collect()),
            _ => self.short_alone().map(|fact| vec![fact]),
        }
    }

    /// The sheet's point about the damage of the video `key`.
    fn damage_of(&self, key: &Option<String>) -> Option<&Point> {
        self.doc.points.iter().find(|point| point.kind == PointKind::Rip && point.title_key == *key)
    }

    /// Whether the row `id` offers and proposes the same on `next`, and nothing about it became doubtful.
    fn is_the_same_row(&self, id: &str, next: &Flow) -> bool {
        let row = |flow: &Flow| {
            let (title, item) = flow.item(id)?;
            let row = flow.row(title, item);
            Some((title.scan_title, row.choices, row.proposed))
        };
        row(self).is_some() && row(self) == row(next) && self.has_no_new_doubt(id, next)
    }

    /// Whether `next` says nothing doubtful of the row `id` that this sheet did not say.
    fn has_no_new_doubt(&self, id: &str, next: &Flow) -> bool {
        let doubts = |flow: &Flow| -> Vec<Fact> {
            let key = flow.item(id).map(|(title, _)| title.key.clone());
            let is_of = |fact: &&Fact| match fact {
                Fact::Unlisted { title, .. } | Fact::LengthOff { title, .. } => Some(title) == key.as_ref(),
                Fact::ShortMovie { .. } => true,
                _ => false,
            };
            flow.titles_facts().iter().filter(is_of).cloned().collect()
        };
        let marked = next.item(id).is_some_and(|(title, item)| next.row(title, item).must_choose);
        !marked || doubts(self) == doubts(next)
    }

    /// Whether the track `item` is the same one on `next`, and is still asked about if it was.
    fn is_the_same_track(&self, item: &Item, next: &Flow) -> bool {
        let Some((title, new)) = next.item(&item.id) else { return false };
        let of = |item: &Item| (item.kind, item.stream, item.special, item.commentary_stays);
        let same = of(item) == of(new)
            && item.describe == new.describe
            && item.answers == new.answers
            && item.stands == new.stands;
        same && (next.asks_about(&title.key, item) || !self.asks_about(&title.key, item))
    }

    /// Whether the track or the title of `item` is in doubt on the sheet of `next` and was not on this one.
    fn is_in_doubt_only_on(&self, next: &Flow, item: &Item) -> bool {
        let is_in_doubt = |flow: &Flow| flow.item(&item.id).is_some_and(|(_, item)| item.in_doubt);
        is_in_doubt(next) && !is_in_doubt(self)
    }

    /// Whether `question` says something that no question of its kind on the sheet of `old` did, or is about a track or
    /// title that is in doubt only now. How much too long a movie is for the disc is said of the movie that the sheet
    /// is made for, so of another one it is something else.
    fn says_more(&self, question: &Question, old: &Flow) -> bool {
        let kind = kind_of(&question.id);
        let is_another = old.built().0 != self.built().0;
        let points = old.doc.points.iter().filter(|point| point.kind == kind);
        let mut said: Vec<&Fact> = points.flat_map(|point| &point.facts).collect();
        if kind == PointKind::Identity {
            said.extend(old.not_copied());
            said.retain(|fact| !is_another || !matches!(fact, Fact::ShortMovie { .. }));
        }
        let titles = self.doc.titles.iter().filter(|title| question.titles.contains(&title.key));
        let mut asked = titles.flat_map(|title| title.items.iter().filter(move |item| point_of(item.kind) == kind));
        question.facts.iter().any(|fact| !said.contains(&fact)) || asked.any(|item| old.is_in_doubt_only_on(self, item))
    }

    /// Whether a point of the sheet asks about the track or the row `item` of the title `key`.
    fn asks_about(&self, key: &str, item: &Item) -> bool {
        let mut points = self.doc.points.iter().filter(|point| point.answerable);
        points.any(|point| match point.kind {
            PointKind::Titles => point.items.contains(&item.id),
            _ => {
                members(point).iter().any(|each| each == key)
                    && positions(&self.doc, point, key).iter().any(|(_, theirs)| *theirs == item.id)
            }
        })
    }

    /// Puts the answers of each group of titles together again, which `moved_to` gave to each of its titles. A group
    /// whose titles do not have the same answers, or that was asked one by one before, is asked one by one.
    fn group_again(&mut self, old: &Flow) {
        let mut repeated: Vec<String> = Vec::new();
        for point in self.doc.points.iter().filter(|point| point.group.len() > 1) {
            let places: Vec<Vec<(String, String)>> =
                point.group.iter().map(|key| positions(&self.doc, point, key)).collect();
            let answer = |id: &String| self.given.get(id);
            let agree = places.iter().flatten().all(|(first, theirs)| answer(first) == answer(theirs));
            let alone = point.group.iter().any(|key| old.alone.contains(&(point.kind, key.clone())));
            if alone || !agree {
                self.alone.extend(point.group.iter().map(|key| (point.kind, key.clone())));
                continue;
            }
            repeated.extend(places.into_iter().flatten().filter(|(first, theirs)| first != theirs).map(|(_, id)| id));
        }
        for id in repeated {
            self.given.remove(&id);
        }
    }

    /// `question` without its answers: with what each track and file in the way is, and with what stands for a track in
    /// place of what the other answers make of it.
    fn asks(&self, question: &Question) -> Asks {
        let field = |field: &Field| {
            let item = self.item(&field.id).map(|(_, item)| item);
            let stands = item.filter(|item| is_track(item)).map(|item| item.stands.clone());
            let about = item.filter(|item| !matches!(item.kind, ItemKind::Title | ItemKind::Episode));
            Asked {
                id: field.id.clone(),
                about: about.map(|item| (item.describe.clone(), item.path.clone())),
                must_choose: field.must_choose,
                choices: field.choices.clone(),
                proposed: stands.or_else(|| field.proposed.clone()),
            }
        };
        Asks { id: question.id.clone(), fields: question.fields.iter().map(field).collect() }
    }
}

/// A question as it is asked, to compare one of the old sheet with one of the new.
#[derive(PartialEq)]
struct Asks {
    id: QuestionId,
    fields: Vec<Asked>,
}

#[derive(PartialEq)]
struct Asked {
    id: String,
    /// What the track or the file in the way is, and its path.
    about: Option<(String, Option<String>)>,
    must_choose: bool,
    choices: Vec<Choice>,
    proposed: Option<String>,
}

/// The kind of the sheet's points that the question `id` is made of.
fn kind_of(id: &QuestionId) -> PointKind {
    match id {
        QuestionId::Identity => PointKind::Identity,
        QuestionId::Folder => PointKind::Folder,
        QuestionId::Episodes | QuestionId::Titles => PointKind::Titles,
        QuestionId::Sound(_) => PointKind::Audio,
        QuestionId::Subtitles(_) => PointKind::Subtitles,
        QuestionId::Collision(_) => PointKind::Collision,
        QuestionId::Damage => PointKind::Rip,
    }
}

/// The kind of the points that ask about an item of the kind `kind`.
fn point_of(kind: ItemKind) -> PointKind {
    match kind {
        ItemKind::Title | ItemKind::Episode => PointKind::Titles,
        ItemKind::Audio => PointKind::Audio,
        ItemKind::Subtitle => PointKind::Subtitles,
        ItemKind::Collision => PointKind::Collision,
    }
}

/// What `doc` was asked for with, where `wanted` was asked for: the same, unless the sheet says that it was made for
/// another movie or show, or with another season or first episode than those named. It cannot say what was not named,
/// so the sheet that comes once a season is taken back is taken as the one wanted.
fn made_with(doc: &ReviewDoc, wanted: ReviewWith) -> ReviewWith {
    let Some(built) = &doc.built_for else { return wanted };
    let same_work = wanted.identity.map_or(!built.another, |identity| built.identity == Some(identity));
    let same_number = |named: Option<u32>, built: Option<u32>| named.is_none() || named == built;
    match same_work && same_number(wanted.season, built.season) && same_number(wanted.first, built.first) {
        true => wanted,
        false => ReviewWith { identity: built.identity, season: built.season, first: built.first },
    }
}

fn is_the_same_file(old: &Item, new: &Item) -> bool {
    old.path == new.path && old.describe == new.describe && old.answers == new.answers && old.file == new.file
}
