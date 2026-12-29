//! A show's sheet in `lazymkvctl review` (phase 4 design, parts 8.2 to 8.5; rulings T43-R11, T43-R19, T43-R21,
//! T43-R23): the sheet asked for again when the owner gives another show or season, the season question, the question
//! for the first episode of a later disc (PU-15), one question per title's episode line, the grouped track points with
//! the letter `e`, and each title's file before the last question. A show held after its copy (design part 11;
//! T44-R21) is asked the show, the season, the first episode where its sheet asks it, and each line, with its file of
//! the copy to play, and nothing else: the answers go once after the last line.

use lazymkv_core::folders::FolderAnswer;
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbKind};
use lazymkv_core::remembered::{TitleOverrideEntry, TitleRole};
use lazymkv_core::review_doc::{
    self, DocShow, DocTitle, FirstEpisode, Item, ItemKind, Point, PointKind, IDENTITY_ID, SEASON_ID,
};
use lazymkv_core::review_tv;
use serde_json::json;

use crate::argument_error;
use crate::peer::ask;

use super::folder::file_name;
use super::guided::{Asked, Verdict};
use super::identity::kind_word;
use super::one_line::answer_text;
use super::{
    is_no_main_title, readable, Built, Session, EXTRA, NOT_WANTED, NO_CHANGE_FILED, NO_EPISODE_ANSWERED,
    UNREADABLE_DOCUMENT,
};

/// Sentence 12, said once before the first title's line is asked: what each line takes.
const EACH_TITLE: &str =
    "Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted";
/// `EACH_TITLE` while extras are kept (the what-to-keep design, plan 6, T7).
const EACH_TITLE_WITH_EXTRAS: &str = "Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another \
     season   x an extra   n not wanted";
/// Sentence 12 at a show's copy hold: the same words the sheet says there (T44-R19).
const EACH_TITLE_AFTER_COPY: &str = "Each title:  Enter = as shown, or not wanted where nothing is shown   a number, \
     or 12-13 for two   s2e5 for another season   n not wanted";
/// `EACH_TITLE_AFTER_COPY` while extras are kept: lazymkv decides on a line left open.
const EACH_TITLE_AFTER_COPY_WITH_EXTRAS: &str = "Each title:  Enter = as shown, or lazymkv decides where nothing is \
     shown   a number, or 12-13 for two   s2e5 for another season   x an extra   n not wanted";
/// Sentence 11's last form: Enter on a line with no suggestion.
const NO_SUGGESTION: &str = "This title has no suggestion. Type a number, or n.";
/// `NO_SUGGESTION` while extras are kept (KP6-E17).
const NO_SUGGESTION_WITH_EXTRAS: &str = "This title has no suggestion. Type a number, x for an extra, or n.";
/// The question for the first episode of a later disc with no earlier one known (PU-15).
const FIRST_EPISODE: &str =
    "First episode on this disc?  Type its number, or Enter to type each title's number yourself.";

/// Why the steps before the episodes stopped.
pub(super) enum Stop {
    /// The input ended: nothing was sent.
    Ended,
    /// The `review` asked again was refused or not read: the exit code, after the failure was printed.
    Failed(i32),
}

impl Session<'_> {
    /// Design part 8.2's two steps and the first episode's, after the identity question (`picked` is its answer, None
    /// for Enter): when the sheet is, or with `picked` becomes, a show's whose episodes point is open, the season is
    /// asked; then, when the show or the season differs from what the document was built for, `review` is asked again
    /// with them and the new sheet is printed. A film picked on a film's sheet is asked no season. A job held after its
    /// copy is asked the same way: a show on its sheet, or picked, asks the season and the sheet again (T44-R16,
    /// T44-R21), and a film picked on a show's copy sheet asks the sheet again for the film, whose copy questions
    /// follow. Another film picked on a film's sheet asks the sheet again too (`another_film`): one that asks its
    /// titles is printed again whole (T44-E7), and so is one with folders to choose from, or that says why the job
    /// cannot be filed again; of any other only how short the disc is for that film is said (`say_how_short`, PU-1).
    /// Then, when the sheet now in hand asks for the first episode (`asks_first`), that is asked: a number asks
    /// `review` again with it and prints the new sheet (PU-15), and Enter sends nothing. Ok(true) when the sheet was
    /// asked for again.
    pub(super) fn settle_the_sheet(&mut self, picked: Option<TmdbIdentity>) -> Result<bool, Stop> {
        self.picked = picked;
        let identity = picked.or(self.built.identity);
        let mut season = None;
        if self.asks_season(identity) {
            season = Some(self.ask_season().ok_or(Stop::Ended)?);
        }
        self.season_given = season;
        let another_film = self.another_film(identity);
        let again = another_film || self.needs_sheet_again(identity, season);
        if again {
            let quiet = another_film && !self.questions().iter().any(|(_, item)| item.kind == ItemKind::Title);
            self.sheet_again(identity, season, None).map_err(Stop::Failed)?;
            if quiet && !self.asks_folder() && self.doc.cannot_refile.is_none() {
                self.say_how_short();
            } else {
                let _ = writeln!(self.out);
                self.print_sheet();
            }
        }
        if !self.asks_first() {
            return Ok(again);
        }
        let Some(first) = self.ask_first().ok_or(Stop::Ended)? else { return Ok(again) };
        self.sheet_again(identity, season, Some(first)).map_err(Stop::Failed)?;
        let _ = writeln!(self.out);
        self.print_sheet();
        Ok(true)
    }

    /// Whether the first episode is asked (PU-15): the sheet in hand asks for it, its episodes point takes answers, and
    /// it does not say why the job cannot be filed again, after which `guided` asks nothing more.
    fn asks_first(&self) -> bool {
        let asks = self.doc.show.as_ref().is_some_and(|show| matches!(show.first, Some(FirstEpisode::Ask(_))));
        asks && self.episodes_open() && self.doc.cannot_refile.is_none()
    }

    /// Whether the sheet has an episodes point that takes answers.
    fn episodes_open(&self) -> bool {
        self.doc.points.iter().any(|point| point.kind == PointKind::Titles && point.answerable)
    }

    /// The first episode on the disc, until the owner types a number from 1 or presses Enter, which is Some(None):
    /// each title's number is then typed at its line. A wrong answer says `review_tv::first_answer`'s sentence and
    /// asks again. None when the input ended.
    fn ask_first(&mut self) -> Option<Option<u32>> {
        loop {
            let _ = writeln!(self.out, "{FIRST_EPISODE}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if typed.is_empty() {
                return Some(None);
            }
            match review_tv::first_answer(&typed) {
                Ok(first) => return Some(Some(first)),
                Err(refusal) => {
                    let _ = writeln!(self.out, "{refusal}");
                }
            }
        }
    }

    /// Whether the season is asked: `identity` is not a film, and the sheet is a show's with an episodes point that
    /// takes answers, or `identity` is a show given on a film's sheet, whose episodes point is not known yet. A film
    /// picked on a show's sheet (design part 8.4) is asked no season.
    fn asks_season(&self, identity: Option<TmdbIdentity>) -> bool {
        let film = identity.is_some_and(|identity| identity.kind == TmdbKind::Movie);
        match &self.doc.show {
            Some(_) => !film && self.episodes_open(),
            None => identity.is_some_and(|identity| identity.kind == TmdbKind::Tv),
        }
    }

    /// Sentence 10 until the owner types a season: Enter takes the sheet's; with none, Enter is no answer, since every
    /// episode needs a season. A wrong answer says sentence 10's third form and asks again. None when the input ended.
    fn ask_season(&mut self) -> Option<u32> {
        let standing = self.doc.show.as_ref().and_then(|show| show.season);
        let asked = match standing {
            Some(season) => format!("Season?     [Enter = {season}]"),
            None => "Season?  Type a number, or 0 for the specials.".to_string(),
        };
        loop {
            let _ = writeln!(self.out, "{asked}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if typed.is_empty() {
                if let Some(season) = standing {
                    self.by_enter.insert(SEASON_ID.to_string());
                    return Some(season);
                }
            }
            match review_tv::season_answer(&typed) {
                Ok(season) => return Some(season),
                Err(refusal) => {
                    let _ = writeln!(self.out, "{refusal}");
                }
            }
        }
    }

    /// Whether the sheet must be asked for again for `identity` and `season` (None: not answered): a show is involved
    /// (the sheet is a show's, or `identity` is a show) and the identity or the answered season differs from what the
    /// document was built for. A film for a film's sheet is `another_film`'s.
    pub(super) fn needs_sheet_again(&self, identity: Option<TmdbIdentity>, season: Option<u32>) -> bool {
        let shows = self.doc.tv || identity.is_some_and(|identity| identity.kind == TmdbKind::Tv);
        let other_identity = identity != self.built.identity;
        let other_season = season.is_some() && season != self.built.season;
        shows && (other_identity || other_season)
    }

    /// Whether `identity` is a film other than the one a film's sheet, held at the gate or filed, was built for:
    /// whether the disc is too short is said for that film (PU-1), and so are the titles' differences from TMDb's
    /// running time and their proposals, or Enter down the titles would file them by another film's length (T44-E7);
    /// and the folders to choose from are that film's (LF-R8). Only the guided questions ask this; the one-line form
    /// sends only what was typed, and asks again only for a folder.
    fn another_film(&self, identity: Option<TmdbIdentity>) -> bool {
        let film = identity.is_some_and(|identity| identity.kind == TmdbKind::Movie);
        !self.after_copy() && !self.doc.tv && film && identity != self.built.identity
    }

    /// Asks `review` again with `identity`, `season` and `first`, the first episode on the disc (each only when
    /// given), and `--all` as given, and takes its document in place of the one in hand (design part 8.2; PU-15).
    /// Err is the exit code: 1 for the engine's refusal, 4 for a document this lazymkvctl does not read or a closed
    /// connection, each printed.
    pub(super) fn sheet_again(&mut self, identity: Option<TmdbIdentity>, season: Option<u32>, first: Option<u32>)
        -> Result<(), i32>
    {
        let mut payload = json!({"job": self.job, "all": self.all});
        if let Some(identity) = identity {
            payload["identity"] = serde_json::to_value(identity).expect("an identity serialises");
        }
        if let Some(season) = season {
            payload["season"] = json!(season);
        }
        if let Some(first) = first {
            payload["first"] = json!(first);
        }
        let document = ask(self.connector, "review", payload).map_err(|failure| failure.report(self.err))?;
        let Some(doc) = readable(document) else {
            let _ = writeln!(self.err, "{UNREADABLE_DOCUMENT}");
            return Err(4);
        };
        let identity = identity.or(doc.identity.tmdb);
        self.built = Built { identity, season: doc.show.as_ref().and_then(|show| show.season) };
        self.doc = doc;
        Ok(())
    }

    /// The guided questions of a show's sheet after its steps (`settle_the_sheet`): the folder (`folder_word`), each
    /// title's episode line, then the track points (a group once, or each title by itself after `e`), then each
    /// title's file and the unlisted episodes, then the last question. `y` sends the identity and the season the owner
    /// answered in this run (T43-E47), the folder, every title's line once the episodes point was asked (T43-R11), and
    /// the track answers; a filed job whose answers change nothing sends nothing (T33-R13). `asked_again` says the
    /// sheet was asked for another show or season or with a first episode, which is a change. A show held after its
    /// copy asks no track and no last question (`guided_copied_show`, T44-R21).
    pub(super) fn guided_show(mut self, asked_again: bool) -> i32 {
        let Some(folder) = self.folder_word() else { return self.nothing_changed() };
        let Some(episodes) = self.ask_episodes() else { return self.nothing_changed() };
        if self.after_copy() {
            return self.guided_copied_show(&episodes);
        }
        let not_wanted: Vec<String> = episodes
            .iter()
            .filter(|(_, word)| is_no_main_title(word))
            .filter_map(|(id, _)| id.strip_suffix(" episode").map(str::to_string))
            .collect();
        let Some(tracks) = self.ask_tracks(&not_wanted) else { return self.nothing_changed() };
        let mut words = self.sheet_words();
        words.extend(folder);
        words.extend(episodes.iter().chain(&tracks).cloned());
        if self.filed() && !asked_again && self.changes_nothing(&words) {
            let _ = writeln!(self.out, "{NO_CHANGE_FILED}");
            return 0;
        }
        let answers = match self.answers_for(&words) {
            Ok(answers) => answers,
            Err(message) => return argument_error(self.err, "review", &message),
        };
        // Under `e` a title's standing word is sent too (T43-E27), but only an answer that changes a track is listed.
        let changed: Vec<(String, String)> =
            tracks.iter().filter(|(id, word)| self.changes(id, word)).cloned().collect();
        self.print_show_answers(&changed);
        self.print_files(&answers.overrides.titles);
        let mut unanswered = self.unanswered_points(&words);
        unanswered.extend(self.unanswered_collisions(&words).iter().map(|path| format!("the file at {path}")));
        for what in &unanswered {
            let said = self.not_answered(what);
            let _ = writeln!(self.out, "{said}");
        }
        self.say_no_folder();
        match self.ask_file_it() {
            Verdict::File => {}
            Verdict::NotYet | Verdict::Ended => return self.nothing_changed(),
            Verdict::Discard => return self.discard(),
            Verdict::Remember => return self.discard_remembering(),
        }
        self.print_again(words);
        self.send(&answers, &unanswered)
    }

    /// The questions of a show held after its copy (T44-R21), after its lines: no track and no last question.
    /// `episodes` holds a word for every line asked (T44-R19), but for one that lazymkv decides on while extras are
    /// kept (`as_shown`). With no line an episode, sentence 20's show form is said and nothing is sent
    /// (`NO_EPISODE_ANSWERED`); otherwise the answers are sent once, as `approve`, and sentence 19 is the last line
    /// (`Session::send`).
    fn guided_copied_show(mut self, episodes: &[(String, String)]) -> i32 {
        if episodes.iter().all(|(_, word)| is_no_main_title(word)) {
            let _ = writeln!(self.out, "{NO_EPISODE_ANSWERED}");
            return 0;
        }
        let mut words = self.sheet_words();
        // A line Enter took as `Shown::Unwritten` has no word here, so it is left out of the answers. That occurs only
        // while extras are kept, for a line that shows nothing, which the plan made again then settles (KP6-E3):
        // nothing stands at a copy hold, and a suggestion is one episode or two that follow each other, which a word
        // always writes.
        words.extend(episodes.iter().cloned());
        let answers = match self.answers_for(&words) {
            Ok(answers) => answers,
            Err(message) => return argument_error(self.err, "review", &message),
        };
        self.print_files(&answers.overrides.titles);
        self.print_again(words);
        self.send(&answers, &[])
    }

    /// The identity and the season the owner answered in this run, as answers (T43-E47): `identity=tv <id>` and
    /// `season=<n>`, each only when asked and answered (Enter on a default counts) or given. A show's sheet held for a
    /// track point alone sends its track answers only, as a film's does. At a hold after the copy the show is sent
    /// also when it is the one the sheet shows: the plan's identity there is usually unsettled, and an approval after
    /// the copy approves no reason, so the job would be held again at the gate without it. The user did not name that
    /// one (KP3-E1).
    fn sheet_words(&mut self) -> Vec<(String, String)> {
        let standing = self.built.identity.filter(|_| self.after_copy());
        if self.picked.is_none() && standing.is_some() {
            self.by_enter.insert(IDENTITY_ID.to_string());
        }
        let identity = self.picked.or(standing).map(|identity| format!("{} {}", kind_word(identity.kind), identity.id));
        let identity = identity.map(|word| (IDENTITY_ID.to_string(), word));
        let season = self.season_given.map(|season| (SEASON_ID.to_string(), season.to_string()));
        identity.into_iter().chain(season).collect()
    }

    /// Whether `words` leave the job as it stands (T33-R13): with the identity and the season the sheet is built for,
    /// each title's episode line as shown, and each track's standing word set aside, the rest gives no answer.
    pub(super) fn changes_nothing(&self, words: &[(String, String)]) -> bool {
        let show = self.doc.show.as_ref();
        let stands = |id: &str, word: &str| {
            let built = |identity: TmdbIdentity| format!("{} {}", kind_word(identity.kind), identity.id);
            if id == IDENTITY_ID {
                return self.built.identity.map(built).is_some_and(|built| built.eq_ignore_ascii_case(word));
            }
            if id == SEASON_ID {
                return self.built.season.is_some_and(|season| season.to_string() == word);
            }
            let found = self.doc.titles.iter().find_map(|title| {
                title.items.iter().find(|item| item.id == id).map(|item| (title, item))
            });
            let Some((title, item)) = found else { return false };
            match (item.kind, show) {
                (ItemKind::Episode, Some(show)) => {
                    matches!(as_shown(title, item, show, Shown::Nothing), Shown::Word(shown) if shown == word)
                }
                _ => self.stands(item, word),
            }
        };
        let changing: Vec<(String, String)> =
            words.iter().filter(|(id, word)| !stands(id, word)).cloned().collect();
        changing.is_empty()
            || review_doc::answers_of(&self.doc, &changing)
                .is_ok_and(|answers| answers.overrides.is_empty() && answers.labels.is_empty())
    }

    /// Each title's line asked in the sheet's order, after sentence 12, when the episodes point takes answers: one
    /// (`<key> episode`, word) per title, explicit for Enter too, but for a line whose numbers no answer word can
    /// write, which is left to stand as shown, and one that lazymkv decides on (`as_shown`). Empty when the point is
    /// not asked. None when the input ended.
    fn ask_episodes(&mut self) -> Option<Vec<(String, String)>> {
        let point = self.doc.points.iter().find(|point| point.kind == PointKind::Titles && point.answerable);
        let Some(ids) = point.map(|point| point.items.clone()) else { return Some(Vec::new()) };
        let Some(show) = self.doc.show.clone() else { return Some(Vec::new()) };
        let each = match (self.after_copy(), self.doc.extras_kept) {
            (true, true) => EACH_TITLE_AFTER_COPY_WITH_EXTRAS,
            (true, false) => EACH_TITLE_AFTER_COPY,
            (false, true) => EACH_TITLE_WITH_EXTRAS,
            (false, false) => EACH_TITLE,
        };
        let _ = writeln!(self.out, "{each}");
        let mut words = Vec::new();
        for id in ids {
            let found = self.doc.titles.iter().find_map(|title| {
                title.items.iter().find(|item| item.id == id).map(|item| (title.clone(), item.clone()))
            });
            let Some((title, item)) = found else { continue };
            if let Some(word) = self.ask_episode(&title, &item, &show)? {
                words.push((item.id.clone(), word));
            }
        }
        Some(words)
    }

    /// One title's line (sentence 11) until the owner types an answer `review_tv::episode_answer` reads, or Enter on a
    /// line that shows numbers, or stands or is suggested as not wanted or as an extra; Enter on a line with nothing,
    /// or one that wants a number (PU-15), says `NO_SUGGESTION`, and a wrong answer its sentence, and the line is asked
    /// again. At a hold after the copy the row is two lines (the second names the file to play) and Enter on a line
    /// with nothing shown is not wanted (T44-R19), or left to lazymkv while extras are kept, unless the line wants a
    /// number. Some(None) for Enter on a line no word can write or that is left to lazymkv. None when the input ended.
    fn ask_episode(&mut self, title: &DocTitle, item: &Item, show: &DocShow) -> Option<Option<String>> {
        loop {
            let _ = writeln!(self.out, "{}", review_tv::episode_row(title, show));
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if typed.is_empty() {
                match as_shown(title, item, show, self.when_open()) {
                    Shown::Word(word) => {
                        self.by_enter.insert(item.id.clone());
                        return Some(Some(word));
                    }
                    Shown::Unwritten => return Some(None),
                    Shown::Nothing => {
                        let said = if self.doc.extras_kept { NO_SUGGESTION_WITH_EXTRAS } else { NO_SUGGESTION };
                        let _ = writeln!(self.out, "{said}");
                    }
                }
                continue;
            }
            match review_tv::episode_answer(&item.id, &typed, show.season, self.doc.extras_kept) {
                Ok(TitleRole::Ignored) => return Some(Some(NOT_WANTED.to_string())),
                Ok(TitleRole::Extra) => return Some(Some(EXTRA.to_string())),
                Ok(_) => return Some(Some(typed.to_ascii_lowercase())),
                Err(refusal) => {
                    let _ = writeln!(self.out, "{refusal}");
                }
            }
        }
    }

    /// What Enter on a line that shows nothing is (`as_shown`): no answer at the gate; at a hold after the copy not
    /// wanted, or while extras are kept nothing is sent for it.
    fn when_open(&self) -> Shown {
        match (self.after_copy(), self.doc.extras_kept) {
            (false, _) => Shown::Nothing,
            (true, false) => Shown::Word(NOT_WANTED.to_string()),
            (true, true) => Shown::Unwritten,
        }
    }

    /// The track and collision points that take answers, in the sheet's order, but those of titles answered not wanted
    /// or an extra (a group's only when every title of it is) and, once a folder is answered that the sheet's paths are
    /// not in (`leaves_its_paths`), the collision points: each changed answer as (item ID, word). A grouped point is
    /// asked once (`ask_group`). None when the input ended.
    fn ask_tracks(&mut self, not_wanted: &[String]) -> Option<Vec<(String, String)>> {
        let left = self.leaves_its_paths();
        let tracks = |point: &&Point| {
            point.answerable
                && matches!(point.kind, PointKind::Audio | PointKind::Subtitles | PointKind::Collision)
                && !(left && point.kind == PointKind::Collision)
        };
        let points: Vec<Point> = self.doc.points.iter().filter(tracks).cloned().collect();
        let mut words = Vec::new();
        let mut named: Option<String> = None;
        for point in points {
            if point.group.len() > 1 {
                if !point.group.iter().all(|key| not_wanted.contains(key)) {
                    words.extend(self.ask_group(&point, not_wanted)?);
                    named = None;
                }
                continue;
            }
            let Some(key) = point.title_key.clone().filter(|key| !not_wanted.contains(key)) else { continue };
            for item in self.items_of(&key, &point.items) {
                if self.doc.titles.len() > 1 && named.as_deref() != Some(key.as_str()) {
                    let _ = writeln!(self.out, "{}", self.title_line(&key));
                    named = Some(key.clone());
                }
                words.extend(self.answered(&item)?);
            }
        }
        Some(words)
    }

    /// A grouped point (sentence 19), headed by its sentence: the items of its first wanted title, the first with
    /// `review_doc::group_question`. A changed answer is the group's: given for the group's first title, which
    /// `review_tv::expand_groups` repeats; when that title was answered not wanted, written out for each wanted title
    /// of the group, so that the not-wanted one gets none. It is written out in the same way on a sheet built with a
    /// first episode (PU-15): the printed line sends no `first`, so its sheet has no numbers, lists the titles by scan
    /// title and can start the group with another one, whose answer alone is repeated. `e` at the first question asks
    /// each title by itself instead (`ask_each_title`). A typed word that is what stands goes into `confirmed` in the
    /// same way. None when the input ended.
    fn ask_group(&mut self, point: &Point, not_wanted: &[String]) -> Option<Vec<(String, String)>> {
        let _ = writeln!(self.out, "{}", point.sentence);
        let wanted: Vec<String> = point.group.iter().filter(|key| !not_wanted.contains(key)).cloned().collect();
        let Some(asked) = wanted.first().cloned() else { return Some(Vec::new()) };
        // The asked title's items, each with the group's first title's item at its position.
        let pairs = review_tv::group_items(&self.doc, point, &asked);
        let theirs: Vec<String> = pairs.iter().map(|(_, id)| id.clone()).collect();
        let given_first = self.doc.show.as_ref().is_some_and(|show| show.first == Some(FirstEpisode::Given));
        let for_the_group = point.group.first() == Some(&asked) && !given_first;
        let mut words = Vec::new();
        for (at, item) in self.items_of(&asked, &theirs).into_iter().enumerate() {
            let line = if at == 0 { review_doc::group_question(&item) } else { review_doc::question(&item) };
            let word = match self.ask_item_as(&item, &line, at == 0) {
                Asked::Each => return self.ask_each_title(point, not_wanted),
                Asked::Word(word) => word,
                Asked::Enter => continue,
                Asked::Ended => return None,
            };
            let given = if self.stands(&item, &word) { &mut self.confirmed } else { &mut words };
            if for_the_group {
                given.push((item.id.clone(), word));
                continue;
            }
            let first_id = pairs.iter().find(|(_, id)| *id == item.id).map(|(first, _)| first.clone());
            for key in &wanted {
                let at_key = review_tv::group_items(&self.doc, point, key);
                let id = at_key.into_iter().find(|(first, _)| Some(first) == first_id.as_ref()).map(|(_, id)| id);
                given.extend(id.map(|id| (id, word.clone())));
            }
        }
        Some(words)
    }

    /// `e` (T43-R19, T43-E27): each wanted title of the group by itself, under its own line, each item shown with its
    /// own evidence and asked. Every title gets an explicit answer at every position, its standing word for Enter
    /// included, so that no title's answer is repeated onto another; Enter's are in `by_enter`. None when the input
    /// ended.
    fn ask_each_title(&mut self, point: &Point, not_wanted: &[String]) -> Option<Vec<(String, String)>> {
        let mut words = Vec::new();
        for key in point.group.iter().filter(|key| !not_wanted.contains(key)) {
            let _ = writeln!(self.out, "{}", self.title_line(key));
            let pairs = review_tv::group_items(&self.doc, point, key);
            let theirs: Vec<String> = pairs.into_iter().map(|(_, id)| id).collect();
            for item in self.items_of(key, &theirs) {
                let _ = writeln!(self.out, "{}", track_row(&item));
                match self.ask_item_as(&item, &review_doc::question(&item), false) {
                    Asked::Word(word) => words.push((item.id.clone(), word)),
                    Asked::Enter | Asked::Each => {
                        self.by_enter.insert(item.id.clone());
                        words.push((item.id.clone(), item.stands.clone()));
                    }
                    Asked::Ended => return None,
                }
            }
        }
        Some(words)
    }

    /// `item`'s question: the (item ID, word) of an answer that changes it; Some(None) for Enter, and for its standing
    /// word, which goes into `confirmed`; None when the input ended.
    fn answered(&mut self, item: &Item) -> Option<Option<(String, String)>> {
        match self.ask_item_as(item, &review_doc::question(item), false) {
            Asked::Word(word) if !self.stands(item, &word) => Some(Some((item.id.clone(), word))),
            Asked::Word(word) => {
                self.confirmed.push((item.id.clone(), word));
                Some(None)
            }
            Asked::Enter | Asked::Each => Some(None),
            Asked::Ended => None,
        }
    }

    /// Whether `word` changes the item `id`: it is not what the item stands as (`stands`).
    fn changes(&self, id: &str, word: &str) -> bool {
        self.doc.titles.iter().flat_map(|title| &title.items).any(|item| item.id == id && !self.stands(item, word))
    }

    /// The items of title `key` named by `ids`, in `ids`' order.
    fn items_of(&self, key: &str, ids: &[String]) -> Vec<Item> {
        let title = self.doc.titles.iter().find(|title| title.key == key);
        let items = title.map(|title| title.items.as_slice()).unwrap_or_default();
        ids.iter().filter_map(|id| items.iter().find(|item| &item.id == id).cloned()).collect()
    }

    /// The folder answered (`folder_line`) and the track answers `changed` before the last question (ruling T32-E27):
    /// `Your answers:`, the folder, and each track answer under its title's line, the titles and their items in the
    /// sheet's order. A track of any title of a group is found, not only of the group's first title, whose items alone
    /// are the point's. With neither, nothing is printed: `NO_CHANGE` is not said of a show.
    fn print_show_answers(&mut self, changed: &[(String, String)]) {
        let mut lines: Vec<String> = self.folder_line().into_iter().collect();
        if lines.is_empty() && changed.is_empty() {
            return;
        }
        let _ = writeln!(self.out, "Your answers:");
        let several = self.doc.titles.len() > 1;
        for title in &self.doc.titles {
            let mut named = false;
            for item in &title.items {
                let Some((_, word)) = changed.iter().find(|(id, _)| *id == item.id) else { continue };
                if several && !named {
                    lines.push(self.title_line(&title.key));
                    named = true;
                }
                lines.push(format!("  {}", answer_text(item, word)));
            }
        }
        for line in lines {
            let _ = writeln!(self.out, "{line}");
        }
    }

    /// Before the last question (design part 8.1, T43-R21): `Files as: <path>` for each wanted title in the order of
    /// the sheet's lines, from `titles` (the roles the answers send) else the line as shown, and sentence 14 for each
    /// episode TMDb's season does not list (Z4-27). A title whose role is its line's keeps the line's file, which is
    /// the one approving files; any other takes `review_tv::episode_path`'s. After a folder is answered that the
    /// sheet's paths are not in, each file is named in that one (`in_the_folder`).
    fn print_files(&mut self, titles: &[TitleOverrideEntry]) {
        let Some(show) = self.doc.show.clone() else { return };
        // The episodes point lists the lines in the sheet's order.
        let episodes = self.doc.points.iter().filter(|point| point.kind == PointKind::Titles);
        let order: Vec<String> = episodes.flat_map(|point| point.items.clone()).collect();
        let mut ordered: Vec<&DocTitle> = self.doc.titles.iter().filter(|title| title.episode.is_some()).collect();
        ordered.sort_by_key(|title| order.iter().position(|id| *id == format!("{} episode", title.key)));
        let mut roles = Vec::new();
        let mut files = Vec::new();
        for title in ordered {
            let line = title.episode.as_ref();
            let shown = line.filter(|line| !line.episodes.is_empty()).and_then(|line| {
                Some(TitleRole::Episodes { season: line.season.or(show.season)?, episodes: line.episodes.clone() })
            });
            let given = titles.iter().find(|entry| entry.title == title.scan_title).map(|entry| entry.role.clone());
            let Some(role) = given.or(shown.clone()) else { continue };
            let TitleRole::Episodes { season, episodes } = &role else { continue };
            let file = match (Some(&role) == shown.as_ref(), line.and_then(|line| line.file.clone())) {
                (true, Some(file)) => Some(file),
                _ => review_tv::episode_path(&show, Some(*season), episodes),
            };
            files.extend(file.and_then(|file| self.in_the_folder(&show, *season, episodes, file)));
            roles.push(TitleOverrideEntry { title: title.scan_title, role });
        }
        for file in files {
            let _ = writeln!(self.out, "Files as: {}", review_doc::shown_text(&file));
        }
        for note in review_tv::unlisted_notes(&show, &roles) {
            let _ = writeln!(self.out, "{note}");
        }
    }

    /// `file`, the path of `episodes` of `season` in the folder the sheet's paths are in, for the folder the owner
    /// answered: as it is when that is the same one or none; for `new` the file's name in the namer's own folder and
    /// season folder; for another folder of the library, whose season folder is not known here, the name and the
    /// folder.
    fn in_the_folder(&self, show: &DocShow, season: u32, episodes: &[u32], file: String) -> Option<String> {
        if !self.folder_moved() {
            return Some(file);
        }
        let name = file_name(&file);
        match self.folder.as_ref()? {
            FolderAnswer::Use(folder) => Some(format!("{name}, in the folder {folder}")),
            FolderAnswer::New => {
                let mut own = show.clone();
                own.naming.as_mut()?.folder = None;
                let path = review_tv::episode_path(&own, Some(season), episodes)?;
                Some(format!("{}{name}", &path[..path.len() - file_name(&path).len()]))
            }
        }
    }
}

/// What Enter on a title's line gives.
enum Shown {
    /// The answer word of the line as shown: its numbers (`14`, `12-13`, `s2e5` for another season than the sheet's),
    /// or `not_wanted` or `extra` for a line that stands or is suggested as one.
    Word(String),
    /// Numbers that no answer word writes (not one run): nothing is sent for the line, which then stands as shown. So
    /// too a line that shows nothing at a hold after the copy while extras are kept: lazymkv decides on it.
    Unwritten,
    /// No numbers to take: Enter is no answer.
    Nothing,
}

/// Enter on `title`'s line (T43-R11): the line as shown. A line that wants a number (suggested, with no episodes and
/// not left out; PU-15) gives nothing at either hold. A line suggested as not wanted (`left_out`) gives what a
/// typed `n` gives (LO-R8), and a line that stands or is suggested as an extra what a typed `x` gives. A line that
/// shows nothing gives `when_open`: at a hold after the copy a title the answers do not name is not wanted (T44-R19),
/// or while extras are kept what the plan made again makes of it (KP6-E3).
fn as_shown(title: &DocTitle, item: &Item, show: &DocShow, when_open: Shown) -> Shown {
    let numbers = title.episode.as_ref().map(|line| line.episodes.as_slice()).unwrap_or_default();
    if title.episode.as_ref().is_some_and(review_tv::wants_a_number) {
        return Shown::Nothing;
    }
    if numbers.is_empty() {
        if title.episode.as_ref().is_some_and(|line| line.extra) {
            return Shown::Word(EXTRA.to_string());
        }
        let left_out = title.episode.as_ref().is_some_and(|line| line.left_out.is_some());
        let not_wanted = item.stands == NOT_WANTED || left_out;
        return if not_wanted { Shown::Word(NOT_WANTED.to_string()) } else { when_open };
    }
    let run = numbers.windows(2).all(|pair| pair[1] == pair[0] + 1);
    let written = match numbers {
        [only] => only.to_string(),
        [first, .., last] if run => format!("{first}-{last}"),
        _ => return Shown::Unwritten,
    };
    let season = title.episode.as_ref().and_then(|line| line.season);
    match season {
        Some(season) if Some(season) != show.season => Shown::Word(format!("s{season}e{written}")),
        _ => Shown::Word(written),
    }
}

/// A track's row as the sheet shows it, before its own question under `e`: `track <n>`, what it is, and its
/// evidence (its lines in double quotes, or why it has none).
fn track_row(item: &Item) -> String {
    let lines: Vec<String> =
        item.evidence.iter().filter(|each| each.kind == "lines").map(|each| format!("\"{}\"", each.text)).collect();
    let unread = item.evidence.iter().find(|each| each.kind == "unread");
    let unread = unread.map(|each| format!("(not read: {})", each.text));
    let evidence = match lines.is_empty() {
        false => Some(lines.join(" / ")),
        true => unread,
    };
    let name = match (item.kind, item.stream) {
        (ItemKind::Collision, _) | (_, None) => review_doc::shown_path(item),
        (_, Some(stream)) => format!("track {stream}"),
    };
    let row = format!("{name}  {}", review_doc::shown_text(&item.describe));
    match evidence {
        Some(evidence) => format!("{row}   {evidence}"),
        None => row,
    }
}
