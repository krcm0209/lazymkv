//! The questions of a sheet (the review page's design, part 6): their order, their choices, what is proposed and what
//! may be bad.

use crate::lookup::tmdb::{TmdbIdentity, TmdbKind};
use crate::review_cuts;
use crate::review_doc::{
    folder_by_enter, is_open, DocShow, DocTitle, FirstEpisode, HeldAs, Item, ItemKind, Point, PointKind, FOLDER_ID,
    FOLDER_NEW, IDENTITY_ID, SEASON_ID,
};
use crate::review_facts::Fact;
use crate::review_tv::{self, EXTRA, FIRST_ID, NOT_WANTED};

use super::{
    identity_word, is_out_of_reach, positions, row_of, stands_first, By, Flow, Given, ANOTHER_MOVIE, AS_IT_IS,
    COPIED_ID, DAMAGE_ID, DEFAULT, DELETE, DELETE_AND_REMEMBER, GO_ON, KEEP, KEEP_OLD, LOOK_AGAIN, USE, WHOLE_ID,
};

/// Which question one is. A title key stands for its title, and that of a group's first title for the group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestionId {
    Identity,
    Folder,
    /// A show's season, first episode and rows: one question of three kinds of fields (RF-R14).
    Episodes,
    /// What each title of a movie's disc is, and whether a movie that is too short is the whole one.
    Titles,
    Sound(String),
    Subtitles(String),
    Collision(String),
    Damage,
}

/// One question of the sheet, answered or not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub id: QuestionId,
    /// Whether the job waits for it. Not open is what a sheet asked for with `all` has besides, all of a filed job, and
    /// the movie or show where it is among the questions only since it was answered. It can still be answered.
    pub open: bool,
    /// What it is about, each fact once. `Fact::Reason` stands beside the exact fact for the same thing.
    pub facts: Vec<Fact>,
    /// The keys of the titles it is about, in the sheet's order; of a group only those that are kept. Empty for the
    /// movie or show and for its folder.
    pub titles: Vec<String>,
    pub fields: Vec<Field>,
}

/// One thing of a question that takes an answer of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    /// "identity", "copied", "folder", "season", "first", "whole", "damage" or an item's ID. For a group of titles it
    /// is the item of the group's first title, also while that title is left out (`review_tv::group_items` finds the
    /// other titles' own).
    pub id: String,
    /// Whether a reason of the question is about this item (`Item.in_doubt`).
    pub in_doubt: bool,
    /// Whether what stands or is proposed may be bad, so that the user has to choose: a number that TMDb does not list
    /// or whose length is far off, a movie that is too short, a file in the way, a copy that may be damaged (RF-R15).
    /// The page has nothing chosen there. `lazymkvctl` takes Enter as it did, so `proposed` still has the word.
    pub must_choose: bool,
    /// The answers it offers; empty for a title that has no file to answer for. An identity also takes one that is not
    /// listed, the season and the first episode take a number, and a title's row as `Does` says.
    pub choices: Vec<Choice>,
    /// The word that counts without the user's (`Flow::accept`). None where nothing stands or is proposed.
    pub proposed: Option<String>,
    pub given: Option<Given>,
}

/// One answer that a field offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// What `Flow::answer` takes for it. Two are only the start of the answer: `cut`, which the version's name follows
    /// as in `cut Extended Cut`, and `episode`, in place of which the number is the answer.
    pub word: String,
    pub does: Does,
    /// Whether the page asks a second time before it does this (RF-R15).
    pub confirm: bool,
    /// Whether the request says it. The words that only a `Flow` has are never sent.
    pub sends: bool,
}

/// What an answer does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// It is this movie or show.
    ThisOne,
    /// What was copied goes on without what was not.
    GoOn,
    /// The copy is deleted, and the movie or show is remembered for the disc.
    DeleteAndRemember,
    UseFolder,
    NewFolder,
    /// lazymkv looks again for the folder that was picked and is gone.
    LookAgain,
    TheMovie,
    /// Another version of the movie; its name is typed.
    Version,
    Extra,
    /// The title, or the track, is left out.
    LeaveOut,
    /// An episode; its number is typed.
    Episode,
    /// The track is the movie's own sound.
    Keep,
    /// A track that is kept as something else than the movie's own sound stays that. Nothing is sent.
    KeepAsItIs,
    /// The movie's own sound, which plays first.
    PlayFirst,
    KeepAsCommentary,
    LeaveOutAsCommentary,
    /// The usual subtitles.
    KeepUsual,
    /// Subtitles for the deaf and hard of hearing.
    KeepForDeaf,
    /// Subtitles for the parts in another language alone.
    KeepParts,
    /// Further subtitles of a kind that the track stands as.
    KeepFurther,
    /// Both files are kept.
    Both,
    /// The new file takes the place of the one that is there.
    TheNewOne,
    /// The file that is there stays: this title is left out, or, where nothing else is kept, the copy is deleted
    /// (`Flow::deletes`), which the program asks about by itself.
    TheOldOne,
    /// The short movie is the whole one.
    UseAsItIs,
    AnotherMovie,
    /// The copy that may be damaged is used.
    UseAnyway,
    DeleteCopy,
}

impl Choice {
    fn new(word: &str, does: Does) -> Choice {
        let confirm = matches!(does, Does::TheNewOne | Does::DeleteCopy | Does::DeleteAndRemember);
        let own = [GO_ON, DELETE_AND_REMEMBER, LOOK_AGAIN, USE, ANOTHER_MOVIE, DELETE, KEEP_OLD, AS_IT_IS];
        Choice { word: word.to_string(), does, confirm, sends: !own.contains(&word) }
    }
}

/// What Next or Enter on a show's row gives.
enum Shown {
    /// The answer word of the row as shown: its numbers (`14`, `12-13`, `s2e5` for another season than the sheet's), or
    /// `not_wanted` or `extra` for a title that stands or is suggested as one.
    Word(String),
    /// Numbers that no answer word writes (not one run): the row then stands as shown.
    Unwritten,
    /// Nothing is shown.
    Nothing,
}

impl Flow {
    /// The questions of the sheet in the design's order: the movie or show, its folder, the episodes or titles, the
    /// sound, the subtitles, the files in the way, a damaged copy. Those that are answered are among them. A sheet
    /// asked for without `all` has only open ones. Not among them are those about a title that is left out, a file in
    /// the way of one that goes elsewhere, and a point of the sheet that takes no answer. A filed job that cannot be
    /// changed any more has none.
    pub fn questions(&self) -> Vec<Question> {
        if self.doc.cannot_refile.is_some() {
            return Vec::new();
        }
        let first = [self.identity_question(), self.folder_question(), self.titles_question()];
        let mut questions: Vec<Question> = first.into_iter().flatten().collect();
        questions.extend(self.track_questions(PointKind::Audio));
        questions.extend(self.track_questions(PointKind::Subtitles));
        questions.extend(self.collision_questions());
        questions.extend(self.damage_question());
        questions
    }

    // ---- The movie or show ----

    /// It is asked where the sheet has a point for it, after "It is another movie", and where a copy made again would
    /// have titles that this one lacks. It is there, and not open, where it is answered.
    fn identity_question(&self) -> Option<Question> {
        let point = self.point(PointKind::Identity);
        let copied = self.asks_what_was_copied();
        let another = self.says(WHOLE_ID, ANOTHER_MOVIE);
        if point.is_none() && !copied && !another && !self.given.contains_key(IDENTITY_ID) {
            return None;
        }
        let listed = self.doc.identity.candidates.iter();
        let this_one = |kind, id| identity_word(TmdbIdentity { kind, id });
        let field = Field {
            choices: listed.map(|each| Choice::new(&this_one(each.kind, each.id), Does::ThisOne)).collect(),
            proposed: self.proposed_identity(),
            ..self.field(IDENTITY_ID)
        };
        let mut fields = vec![field];
        let mut facts = point.map(|point| point.facts.clone()).unwrap_or_default();
        if copied {
            facts.extend(self.not_copied().cloned());
            fields.push(Field {
                choices: vec![
                    Choice::new(GO_ON, Does::GoOn),
                    Choice::new(DELETE_AND_REMEMBER, Does::DeleteAndRemember),
                ],
                proposed: Some(GO_ON.to_string()),
                ..self.field(COPIED_ID)
            });
        }
        let open = point.is_some_and(|point| is_open(&self.doc, point)) || copied || another;
        Some(Question { id: QuestionId::Identity, open, facts: once(facts), titles: Vec::new(), fields })
    }

    /// The word of what is shown as chosen where no movie or show is answered.
    pub(super) fn proposed_identity(&self) -> Option<String> {
        self.proposed_work().map(identity_word)
    }

    /// Where the job waits for the answer the list's proposal, else the job's own movie or show; where it does not, the
    /// job's own comes first. None after "It is another movie": the job's own is the one that it is not.
    fn proposed_work(&self) -> Option<TmdbIdentity> {
        let (listed, own) = (self.listed_identity(), self.own_identity());
        if self.is_open_kind(PointKind::Identity) { listed.or(own) } else { own.or(listed) }
    }

    /// The movie or show that is shown as chosen: the one answered, else the one proposed, else the job's own. Use: the
    /// words of "Delete this copy and remember it" (`review_words::choices`), what is remembered (`remembers`), and
    /// whether the answers still fit once another one is shown (`answered_for`, `renew`).
    pub(crate) fn shown_identity(&self) -> Option<TmdbIdentity> {
        self.answered_identity().or_else(|| self.proposed_work()).or(self.doc.identity.tmdb)
    }

    /// The job's own movie or show; None once it is said that it is another one.
    pub(super) fn own_identity(&self) -> Option<TmdbIdentity> {
        self.doc.identity.tmdb.filter(|_| !self.says(WHOLE_ID, ANOTHER_MOVIE))
    }

    /// The show of the last disc filed, which the list proposes. None where the sheet does not ask which movie or show
    /// this is: it has the list there too, but the job's own is settled, and another one is not taken unasked.
    pub(super) fn listed_identity(&self) -> Option<TmdbIdentity> {
        self.point(PointKind::Identity).filter(|point| point.answerable)?;
        let listed = self.doc.identity.default.and_then(|at| self.doc.identity.candidates.get(at));
        listed.map(|each| TmdbIdentity { kind: each.kind, id: each.id })
    }

    /// Whether titles of the right length for the movie or show were not copied and a copy made again would have them,
    /// now that it is known what the disc is. The sheet counts only those (`ReviewDoc.not_ripped`): a longer title that
    /// lazymkv would leave out again stays a fact at the short movie, and the copy is not deleted for it (RF-E27).
    pub(super) fn asks_what_was_copied(&self) -> bool {
        self.doc.held == HeldAs::Gate && self.doc.not_ripped > 0 && self.identity().is_some()
    }

    /// The facts about titles that were not copied. One that is long enough for the movie, and was not, is not on the
    /// sheet.
    pub(super) fn not_copied(&self) -> impl Iterator<Item = &Fact> {
        self.titles_facts().iter().filter(|fact| match fact {
            Fact::NotCopied { .. } => true,
            Fact::ShortMovie { long_enough, .. } => long_enough.iter().any(|key| self.title(key).is_none()),
            _ => false,
        })
    }

    // ---- The folder ----

    pub(super) fn folder_question(&self) -> Option<Question> {
        let point = self.point(PointKind::Folder).filter(|point| point.answerable)?;
        let folder = self.doc.folder.as_ref()?;
        let mut choices: Vec<Choice> =
            (1..=folder.found.len()).map(|place| Choice::new(&place.to_string(), Does::UseFolder)).collect();
        choices.push(Choice::new(FOLDER_NEW, Does::NewFolder));
        if folder.gone.is_some() {
            choices.push(Choice::new(LOOK_AGAIN, Does::LookAgain));
        }
        let open = is_open(&self.doc, point);
        // Nothing stands on the sheet of another movie or show than the job's own.
        let stands = || match &folder.using {
            _ if open || folder.another => None,
            Some(name) => folder.found.iter().position(|each| &each.name == name).map(|at| (at + 1).to_string()),
            None => Some(FOLDER_NEW.to_string()),
        };
        let proposed = folder_by_enter(&self.doc).map(|at| (at + 1).to_string()).or_else(stands);
        let fields = vec![Field { choices, proposed, ..self.field(FOLDER_ID) }];
        Some(Question { id: QuestionId::Folder, open, facts: once(point.facts.clone()), titles: Vec::new(), fields })
    }

    // ---- The episodes and the titles ----

    pub(super) fn titles_question(&self) -> Option<Question> {
        let point = self.point(PointKind::Titles).filter(|point| point.answerable)?;
        let rows: Vec<(&DocTitle, &Item)> = point.items.iter().filter_map(|id| self.item(id)).collect();
        let mut fields = Vec::new();
        let id = match &self.doc.show {
            Some(show) => {
                let season = show.season.map(|season| season.to_string());
                fields.push(Field { proposed: season, ..self.field(SEASON_ID) });
                if self.asks_the_first() {
                    let start = (!matches!(show.first, Some(FirstEpisode::Ask(_)))).then(|| show.start.to_string());
                    fields.push(Field { proposed: start, ..self.field(FIRST_ID) });
                }
                QuestionId::Episodes
            }
            None => {
                fields.extend(self.short_alone().map(|_| Field {
                    must_choose: true,
                    choices: vec![
                        Choice::new(USE, Does::UseAsItIs),
                        Choice::new(ANOTHER_MOVIE, Does::AnotherMovie),
                    ],
                    proposed: Some(USE.to_string()),
                    ..self.field(WHOLE_ID)
                }));
                QuestionId::Titles
            }
        };
        fields.extend(rows.iter().map(|(title, item)| self.row(title, item)));
        let titles = rows.iter().map(|(title, _)| title.key.clone()).collect();
        Some(Question { id, open: is_open(&self.doc, point), facts: once(point.facts.clone()), titles, fields })
    }

    /// The row of `title`: what it is, on a movie's sheet or a show's.
    pub(super) fn row(&self, title: &DocTitle, item: &Item) -> Field {
        let choice = |word: &String| {
            let does = match word.as_str() {
                "feature" => Does::TheMovie,
                "cut" => Does::Version,
                EXTRA => Does::Extra,
                NOT_WANTED => Does::LeaveOut,
                _ => Does::Episode,
            };
            Choice::new(word, does)
        };
        let choices = if is_out_of_reach(title) { Vec::new() } else { item.answers.iter().map(choice).collect() };
        let (must_choose, proposed) = (self.is_doubtful(title, item), self.starts_as(title, item));
        Field { must_choose, choices, proposed, ..self.field(&item.id) }
    }

    /// Whether what the row stands as may be wrong (RF-R15): the number is not on TMDb's list or the length is far off;
    /// or the title is the movie and too short for it, while another title of the disc is long enough.
    fn is_doubtful(&self, title: &DocTitle, item: &Item) -> bool {
        self.titles_facts().iter().any(|fact| match fact {
            Fact::Unlisted { title: key, .. } | Fact::LengthOff { title: key, .. } => *key == title.key,
            Fact::ShortMovie { long_enough, .. } => {
                item.kind == ItemKind::Title && !long_enough.is_empty() && !self.is_out(&item.stands)
            }
            _ => false,
        })
    }

    fn is_out(&self, word: &str) -> bool {
        [NOT_WANTED, EXTRA].contains(&word)
    }

    /// What the row starts as, so what Next or Enter gives: a proposal, else what stands. After a copy of the whole
    /// disc nothing stands. There a show's rows have their suggestions, lazymkv's favourite of a movie's disc starts as
    /// the movie if it has one, and any other title is left out, as the engine does with one that nobody named; while
    /// extras are kept lazymkv decides on those, and nothing is proposed.
    pub(super) fn starts_as(&self, title: &DocTitle, item: &Item) -> Option<String> {
        let after_copy = self.doc.held == HeldAs::AfterCopy;
        let left_open = || (after_copy && !self.doc.extras_kept).then(|| NOT_WANTED.to_string());
        if let Some(show) = &self.doc.show {
            return match as_shown(title, item, show) {
                Shown::Word(word) => Some(word),
                Shown::Unwritten => Some(item.stands.clone()).filter(|stands| !stands.is_empty()),
                Shown::Nothing if title.episode.as_ref().is_some_and(review_tv::wants_a_number) => None,
                Shown::Nothing => left_open(),
            };
        }
        if after_copy {
            return match self.favourite() == Some(title.key.as_str()) {
                true => Some("feature".to_string()),
                false => left_open(),
            };
        }
        // A word of a newer engine is no proposal.
        let proposed = item.proposed.as_ref().filter(|word| matches!(word.as_str(), "feature" | "cut"));
        // A title of a TV plan stands as an episode, which is nothing on a movie's sheet.
        Some(proposed.unwrap_or(&item.stands).clone()).filter(|word| word != "episode")
    }

    /// The title of a whole copy that lazymkv would take as the movie (RF-E28): the one that the sheet proposes, else
    /// the only one there is, else the only one that is as long as TMDb says, when the length of each is known. None
    /// where several could be it: their order is that of their numbers and says nothing. A title that the copy lacks
    /// counts among them, since it may be the movie, but is never the favourite.
    fn favourite(&self) -> Option<&str> {
        let rows = self.point(PointKind::Titles)?.items.iter().filter_map(|id| self.item(id));
        let rows: Vec<(&DocTitle, &Item)> = rows.filter(|(title, _)| title.left_out.is_none()).collect();
        let proposed = |(_, item): &&(&DocTitle, &Item)| item.proposed.as_deref() == Some("feature");
        let fits = |(title, item): &&(&DocTitle, &Item)| {
            let lengths = title.seconds.zip(item.tmdb_diff.as_ref());
            lengths.is_some_and(|(seconds, diff)| review_cuts::fits(seconds, diff.tmdb_minutes))
        };
        let measured = rows.iter().all(|(title, _)| title.seconds.is_some());
        let found = the_only(rows.iter().filter(proposed))
            .or_else(|| the_only(rows.iter()))
            .or_else(|| the_only(rows.iter().filter(fits)).filter(|_| measured));
        found.filter(|(title, _)| !title.missing_from_copy).map(|(title, _)| title.key.as_str())
    }

    pub(super) fn titles_facts(&self) -> &[Fact] {
        self.point(PointKind::Titles).map(|point| point.facts.as_slice()).unwrap_or_default()
    }

    /// The fact of a movie that is too short for the disc, where no other title of the disc is long enough: it is then
    /// asked whether this is the whole movie.
    pub(super) fn short_alone(&self) -> Option<&Fact> {
        let mut facts = self.titles_facts().iter();
        facts.find(|fact| matches!(fact, Fact::ShortMovie { long_enough, .. } if long_enough.is_empty()))
    }

    /// Whether the season can be answered: the sheet is a show's, or a show is picked on a movie's sheet.
    pub(super) fn takes_a_season(&self) -> bool {
        self.doc.show.is_some() || self.identity().is_some_and(|identity| identity.kind == TmdbKind::Tv)
    }

    /// Whether the first episode of the disc can be answered: a row's number is proposed in the disc's order, or wanted
    /// (PU-15), or the sheet was made with a first episode. A number that is proposed because the episode's name has it
    /// (PU-2) does not count from the first one.
    pub(super) fn asks_the_first(&self) -> bool {
        let Some(show) = &self.doc.show else { return false };
        let by_name = |key: &str| {
            let mut facts = self.titles_facts().iter();
            facts.any(|fact| matches!(fact, Fact::Misnumbered { title, .. } if title == key))
        };
        let in_order = |title: &DocTitle| {
            let line = title.episode.as_ref().filter(|line| line.suggested && !line.extra && line.left_out.is_none());
            line.is_some() && !by_name(&title.key)
        };
        show.first == Some(FirstEpisode::Given) || self.doc.titles.iter().any(in_order)
    }

    // ---- The tracks ----

    fn track_questions(&self, kind: PointKind) -> Vec<Question> {
        let id = |key: &str| match kind {
            PointKind::Audio => QuestionId::Sound(key.to_string()),
            _ => QuestionId::Subtitles(key.to_string()),
        };
        let mut questions = Vec::new();
        for point in self.doc.points.iter().filter(|point| point.kind == kind && point.answerable) {
            let members = members(point);
            let kept: Vec<String> = members.iter().filter(|key| !self.is_left(key)).cloned().collect();
            let (Some(first), false) = (members.first(), kept.is_empty()) else { continue };
            let open = is_open(&self.doc, point);
            let of_these = |titles: &[String]| {
                let theirs = |fact: &&Fact| fact.title().is_none_or(|title| titles.iter().any(|key| key == title));
                once_for_all(point.facts.iter().filter(theirs).cloned().collect())
            };
            if self.is_asked_as_one(point) {
                let fields = point.items.iter().filter_map(|id| self.track(id)).collect();
                questions.push(Question { id: id(first), open, facts: of_these(&kept), titles: kept, fields });
                continue;
            }
            for key in kept {
                let own = positions(&self.doc, point, &key);
                let fields = own.iter().filter_map(|(_, id)| self.track(id)).collect();
                let titles = vec![key];
                questions.push(Question { id: id(&titles[0]), open, facts: of_these(&titles), titles, fields });
            }
        }
        questions
    }

    /// Whether the titles of `point` are asked as one: always for the point of a single title.
    pub fn is_asked_as_one(&self, point: &Point) -> bool {
        !point.group.iter().any(|key| self.alone.contains(&(point.kind, key.clone())))
    }

    /// The field of the track item `id`. What stands is proposed; for a track that is kept as something else than the
    /// movie's own sound that is "as it is", since the word "keep" would make it the movie's own (KP1-R4).
    fn track(&self, id: &str) -> Option<Field> {
        let (title, item) = self.item(id)?;
        let mut choices = Vec::new();
        for word in &item.answers {
            let does = match word.as_str() {
                KEEP => Does::Keep,
                DEFAULT => Does::PlayFirst,
                "commentary" if item.commentary_stays => Does::KeepAsCommentary,
                "commentary" => Does::LeaveOutAsCommentary,
                "drop" => Does::LeaveOut,
                "regular" => Does::KeepUsual,
                "sdh" => Does::KeepForDeaf,
                "forced" => Does::KeepParts,
                _ => Does::KeepFurther,
            };
            choices.push(Choice::new(word, does));
            if does == Does::Keep && item.special {
                choices.push(Choice::new(AS_IT_IS, Does::KeepAsItIs));
            }
        }
        let gives_way = item.stands == DEFAULT && self.another_plays_first(title, item);
        let proposed = match item.kind {
            ItemKind::Audio if item.special => AS_IT_IS,
            ItemKind::Audio if gives_way => KEEP,
            _ => &item.stands,
        };
        let proposed = Some(proposed.to_string()).filter(|word| !word.is_empty());
        let mut field = Field { choices, proposed, ..self.field(id) };
        // A track that plays first as it stands is kept behind the one that was given that place.
        if let Some(given) = field.given.as_mut().filter(|given| gives_way && stands_first(item, given)) {
            given.word = KEEP.to_string();
        }
        Some(field)
    }

    // ---- The files in the way, and the damaged copy ----

    /// The collision items that are asked about: their points take an answer, their videos are kept and still go there
    /// (RF-R17).
    pub(super) fn files_in_the_way(&self) -> Vec<(&Point, &DocTitle, &Item)> {
        let points = self.doc.points.iter().filter(|point| point.kind == PointKind::Collision && point.answerable);
        let items = points.flat_map(|point| point.items.iter().filter_map(move |id| Some((point, self.item(id)?))));
        let stays = |(_, (title, item)): &(&Point, (&DocTitle, &Item))| !self.goes_elsewhere(title, item);
        items.filter(stays).map(|(point, (title, item))| (point, title, item)).collect()
    }

    fn collision_questions(&self) -> Vec<Question> {
        let question = |(point, title, item): (&Point, &DocTitle, &Item)| {
            let does = |word: &String| Choice::new(word, if word == "replace" { Does::TheNewOne } else { Does::Both });
            let mut choices: Vec<Choice> = item.answers.iter().map(does).collect();
            choices.push(Choice::new(KEEP_OLD, Does::TheOldOne));
            Question {
                id: QuestionId::Collision(title.key.clone()),
                open: is_open(&self.doc, point),
                facts: once(point.facts.clone()),
                titles: vec![title.key.clone()],
                fields: vec![Field { must_choose: true, choices, ..self.field(&item.id) }],
            }
        };
        self.files_in_the_way().into_iter().map(question).collect()
    }

    /// The points about a rip that may be damaged, of the titles that are kept. There is none at a hold after the copy
    /// of the whole disc: what is known of it there is a fact of the titles' question.
    pub(super) fn damaged(&self) -> Vec<&Point> {
        let rips = self.doc.points.iter().filter(|point| point.kind == PointKind::Rip);
        rips.filter(|point| !point.title_key.as_ref().is_some_and(|key| self.is_left(key))).collect()
    }

    /// One question for all of them: today's sheet shows them and takes any approval as a yes (RC-8, RF-R14).
    pub(super) fn damage_question(&self) -> Option<Question> {
        let damaged = self.damaged();
        if damaged.is_empty() {
            return None;
        }
        let choices = vec![Choice::new(USE, Does::UseAnyway), Choice::new(DELETE, Does::DeleteCopy)];
        Some(Question {
            id: QuestionId::Damage,
            open: damaged.iter().any(|point| is_open(&self.doc, point)),
            facts: once(damaged.iter().flat_map(|point| point.facts.iter().cloned()).collect()),
            titles: damaged.iter().filter_map(|point| point.title_key.clone()).collect(),
            fields: vec![Field { must_choose: true, choices, ..self.field(DAMAGE_ID) }],
        })
    }

    /// A field without choices and without a proposal, with the answer it has.
    fn field(&self, id: &str) -> Field {
        Field {
            id: id.to_string(),
            in_doubt: self.item(id).is_some_and(|(_, item)| item.in_doubt),
            must_choose: false,
            choices: Vec::new(),
            proposed: None,
            given: self.given.get(id).cloned(),
        }
    }

    /// Whether `word` is what the row of `title` shows, so that it changes nothing of a filed show.
    pub(super) fn is_as_shown(&self, title: &DocTitle, word: &str) -> bool {
        let (Some(show), Some(row)) = (&self.doc.show, row_of(title)) else { return false };
        matches!(as_shown(title, row, show), Shown::Word(shown) if shown == word)
    }
}

/// The titles that `point` is about: its group, else the one.
pub(super) fn members(point: &Point) -> &[String] {
    match point.group.len() > 1 {
        true => &point.group,
        false => point.title_key.as_slice(),
    }
}

/// The row of `title` as shown (T43-R11). A row that wants a number (suggested, with no episodes and not left out;
/// PU-15) shows nothing. One suggested as not wanted (`left_out`) gives what a typed `n` gives (LO-R8), and one that
/// stands or is suggested as an extra what a typed `x` gives.
fn as_shown(title: &DocTitle, item: &Item, show: &DocShow) -> Shown {
    let Some(line) = title.episode.as_ref().filter(|line| !review_tv::wants_a_number(line)) else {
        return Shown::Nothing;
    };
    let run = line.episodes.windows(2).all(|pair| pair[1] == pair[0] + 1);
    let written = match line.episodes.as_slice() {
        [] if line.extra => return Shown::Word(EXTRA.to_string()),
        [] if item.stands == NOT_WANTED || line.left_out.is_some() => return Shown::Word(NOT_WANTED.to_string()),
        [] => return Shown::Nothing,
        [only] => only.to_string(),
        [first, .., last] if run => format!("{first}-{last}"),
        _ => return Shown::Unwritten,
    };
    match line.season {
        Some(season) if Some(season) != show.season => Shown::Word(format!("s{season}e{written}")),
        _ => Shown::Word(written),
    }
}

/// The one that `found` gives; None for none and for several.
fn the_only<T>(mut found: impl Iterator<Item = T>) -> Option<T> {
    found.next().filter(|_| found.next().is_none())
}

/// `facts` with each one once, in their order.
fn once(facts: Vec<Fact>) -> Vec<Fact> {
    once_by(facts, |a, b| a == b)
}

/// `facts` of a question that is about several titles at once: what is said of each of them alike is one fact, the
/// first title's.
fn once_for_all(facts: Vec<Fact>) -> Vec<Fact> {
    once_by(facts, Fact::says_the_same)
}

fn once_by(facts: Vec<Fact>, alike: fn(&Fact, &Fact) -> bool) -> Vec<Fact> {
    let mut kept: Vec<Fact> = Vec::new();
    for fact in facts {
        if !kept.iter().any(|each| alike(each, &fact)) {
            kept.push(fact);
        }
    }
    kept
}

/// Whether `given` is only what was proposed.
pub(super) fn is_a_proposal(given: &Given) -> bool {
    given.by == By::Proposal
}
