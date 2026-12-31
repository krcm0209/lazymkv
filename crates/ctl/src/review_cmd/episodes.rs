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
    self, DocShow, DocTitle, FirstEpisode, Item, ItemKind, Point, PointKind, ReviewWith, IDENTITY_ID, SEASON_ID,
};
use lazymkv_core::review_flow::{By, Given, Question};
use lazymkv_core::review_tv::{self, FIRST_ID};

use crate::argument_error;

use super::folder::file_name;
use super::guided::{Asked, Verdict};
use super::one_line::answer_text;
use super::{
    is_no_main_title, stands, Session, Stop, EXTRA, NOT_WANTED, NO_CHANGE_FILED, NO_EPISODE_ANSWERED,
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

impl Session<'_> {
    /// Design part 8.2's two steps and the first episode's, after the identity question: when the sheet is, or with the
    /// identity answered becomes, a show's whose episodes point is open, the season is asked; then, when the show or
    /// the season differs from what the document was built for, `review` is asked again with them and the new sheet is
    /// printed. A film picked on a film's sheet is asked no season. A job held after its copy is asked the same way: a
    /// show on its sheet, or picked, asks the season and the sheet again (T44-R16, T44-R21), and a film picked on a
    /// show's copy sheet asks the sheet again for the film, whose copy questions follow. Another film picked on a
    /// film's sheet asks the sheet again too, but not at that hold (`wanted_sheet`): one that asks its titles is
    /// printed again whole (T44-E7), and so is one with folders to choose from, or that says why the job cannot be
    /// filed again; of any other only how short the disc is for that film is said (`say_how_short`, PU-1). Then, when
    /// the sheet now in hand asks for the first episode (`asks_first`), that is asked: a number asks `review` again
    /// with it and prints the new sheet (PU-15), and Enter sends nothing. Ok(true) when the sheet was asked for again.
    ///
    /// Each step asks for a sheet at most once, whatever the engine answers, so there is no loop (`Flow::wants`).
    pub(super) fn settle_the_sheet(&mut self) -> Result<bool, Stop> {
        let identity = self.flow.identity();
        if self.asks_season(identity) {
            self.ask_season()?;
        }
        let wanted = self.wanted_sheet();
        if let Some(with) = &wanted {
            let is_film = identity.is_some_and(|identity| identity.kind == TmdbKind::Movie);
            let asks_titles = self.sheet_items().iter().any(|(_, item)| item.kind == ItemKind::Title);
            let quiet = is_film && !self.flow.doc().tv && !asks_titles;
            self.take_sheet(with)?;
            if quiet && !self.asks_folder() && self.flow.doc().cannot_refile.is_none() {
                self.say_how_short();
            } else {
                let _ = writeln!(self.out);
                self.print_sheet();
            }
        }
        if !self.asks_first() || !self.ask_first()? {
            return Ok(wanted.is_some());
        }
        if let Some(with) = self.wanted_sheet() {
            self.take_sheet(&with)?;
            let _ = writeln!(self.out);
            self.print_sheet();
        }
        Ok(true)
    }

    /// The sheet that the answers so far need in place of the one in hand (`Flow::wants`). None at a hold after the
    /// copy for another film on a film's sheet: only its titles are asked there, which no other sheet changes.
    fn wanted_sheet(&self) -> Option<ReviewWith> {
        let is_film = self.flow.identity().is_some_and(|identity| identity.kind == TmdbKind::Movie);
        self.flow.wants().filter(|_| !(self.after_copy() && !self.flow.doc().tv && is_film))
    }

    /// Asks `review` again for `with` and goes on with its sheet. The answers that still fit it stay.
    fn take_sheet(&mut self, with: &ReviewWith) -> Result<(), Stop> {
        let doc = self.ask_for_sheet(with).map_err(Stop::Failed)?;
        self.flow.renew(doc);
        Ok(())
    }

    /// Whether the first episode is asked (PU-15): the sheet in hand asks for it, its episodes point takes answers, and
    /// it does not say why the job cannot be filed again, after which nothing more is asked.
    fn asks_first(&self) -> bool {
        let show = self.flow.doc().show.as_ref();
        show.is_some_and(|show| matches!(show.first, Some(FirstEpisode::Ask(_)))) && self.is_asked(FIRST_ID)
    }

    /// The first episode on the disc, until the owner types a number from 1 or presses Enter: each title's number is
    /// then typed at its line. A wrong answer says `review_tv::first_answer`'s sentence and asks again. Ok(true) when a
    /// number was typed.
    fn ask_first(&mut self) -> Result<bool, Stop> {
        loop {
            let _ = writeln!(self.out, "{FIRST_EPISODE}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if typed.is_empty() {
                return Ok(false);
            }
            match self.flow.answer(FIRST_ID, &typed, By::User) {
                Ok(()) => return Ok(true),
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
        let is = |kind| identity.is_some_and(|identity| identity.kind == kind);
        match &self.flow.doc().show {
            Some(_) => !is(TmdbKind::Movie) && self.is_asked(SEASON_ID),
            None => is(TmdbKind::Tv),
        }
    }

    /// Sentence 10 until the owner types a season: Enter takes the sheet's; with none, Enter is no answer, since every
    /// episode needs a season. A wrong answer says sentence 10's third form and asks again.
    fn ask_season(&mut self) -> Result<(), Stop> {
        let standing = self.flow.doc().show.as_ref().and_then(|show| show.season);
        let asked = match standing {
            Some(season) => format!("Season?     [Enter = {season}]"),
            None => "Season?  Type a number, or 0 for the specials.".to_string(),
        };
        loop {
            let _ = writeln!(self.out, "{asked}");
            let _ = self.out.flush();
            let typed = self.read_line()?;
            let answered = match standing.filter(|_| typed.is_empty()) {
                Some(_) => self.flow.accept(SEASON_ID),
                None => self.flow.answer(SEASON_ID, &typed, By::User),
            };
            match answered {
                Ok(()) => return Ok(()),
                Err(refusal) => {
                    let _ = writeln!(self.out, "{refusal}");
                }
            }
        }
    }

    /// The guided questions of a show's sheet after its steps (`settle_the_sheet`) and its folder: each title's episode
    /// line, then the track points (a group once, or each title by itself after `e`), then each title's file and the
    /// unlisted episodes, then the last question. `y` sends the identity and the season the owner answered in this run
    /// (T43-E47), the folder, every title's line once the episodes point was asked (T43-R11), and the track answers; a
    /// filed job whose answers change nothing sends nothing (T33-R13). `asked_again` says the sheet was asked for
    /// another show or season or with a first episode, which is a change. A show held after its copy asks no track and
    /// no last question (`guided_copied_show`, T44-R21).
    pub(super) fn guided_show(&mut self, asked_again: bool) -> Result<i32, Stop> {
        self.ask_episodes()?;
        if self.after_copy() {
            return self.guided_copied_show();
        }
        self.ask_tracks()?;
        if self.filed() && !asked_again && !self.flow.changes() {
            let _ = writeln!(self.out, "{NO_CHANGE_FILED}");
            return Ok(0);
        }
        let answers = match self.flow.answers() {
            Ok(answers) => answers,
            Err(refusal) => return Ok(argument_error(self.err, "review", &refusal.message)),
        };
        let said = self.said();
        self.print_show_answers(&said);
        self.print_files(&answers.overrides.titles);
        let unanswered = self.say_unanswered(false);
        match self.ask_file_it()? {
            Verdict::File => {}
            Verdict::NotYet => return Ok(self.nothing_changed()),
            Verdict::Discard => return self.discard(),
            Verdict::Remember => return self.discard_remembering(),
        }
        self.print_again(said);
        self.send(&answers, &unanswered).map_err(|failure| self.stopped_by(failure))
    }

    /// The questions of a show held after its copy (T44-R21), after its lines: no track and no last question. Every
    /// line asked has an answer (T44-R19), but for one that lazymkv decides on while extras are kept (`ask_episode`),
    /// which the plan made again then settles (KP6-E3). With no line an episode, sentence 20's show form is said and
    /// nothing is sent (`NO_EPISODE_ANSWERED`); otherwise the answers are sent once, as `approve`, and sentence 19 is
    /// the last line (`Session::send`). The show goes with them also when its sheet did not ask for it: it is
    /// the job's own then (`Flow::accept`).
    fn guided_copied_show(&mut self) -> Result<i32, Stop> {
        if !self.asks_identity() {
            // Refused is only a job that has no show. None is sent for it, and the engine asks for it.
            let _ = self.flow.accept(IDENTITY_ID);
        }
        let said = self.said();
        let is_episode = |(id, given): &(String, Given)| {
            self.item(id).is_some_and(|item| item.kind == ItemKind::Episode) && !is_no_main_title(&given.word)
        };
        if !said.iter().any(is_episode) {
            let _ = writeln!(self.out, "{NO_EPISODE_ANSWERED}");
            return Ok(0);
        }
        let answers = match self.flow.answers() {
            Ok(answers) => answers,
            Err(refusal) => return Ok(argument_error(self.err, "review", &refusal.message)),
        };
        self.print_files(&answers.overrides.titles);
        self.print_again(said);
        self.send(&answers, &[]).map_err(|failure| self.stopped_by(failure))
    }

    /// Each title's line asked in the sheet's order, after sentence 12, when the episodes point takes answers. Enter is
    /// an answer too, but on a line whose numbers no answer word can write, which is left to stand as shown, and on one
    /// that lazymkv decides on.
    fn ask_episodes(&mut self) -> Result<(), Stop> {
        let doc = self.flow.doc();
        let point = doc.points.iter().find(|point| point.kind == PointKind::Titles && point.answerable);
        let (Some(ids), Some(show)) = (point.map(|point| point.items.clone()), doc.show.clone()) else {
            return Ok(());
        };
        let each = match (self.after_copy(), doc.extras_kept) {
            (true, true) => EACH_TITLE_AFTER_COPY_WITH_EXTRAS,
            (true, false) => EACH_TITLE_AFTER_COPY,
            (false, true) => EACH_TITLE_WITH_EXTRAS,
            (false, false) => EACH_TITLE,
        };
        let _ = writeln!(self.out, "{each}");
        for id in ids {
            let mut titles = self.flow.doc().titles.iter();
            if let Some(title) = titles.find(|title| title.items.iter().any(|item| item.id == id)).cloned() {
                self.ask_episode(&title, &id, &show)?;
            }
        }
        Ok(())
    }

    /// One title's line (sentence 11) until the owner types an answer `review_tv::episode_answer` reads, or Enter on a
    /// line that shows numbers, or stands or is suggested as not wanted or as an extra; Enter on a line with nothing,
    /// or one that wants a number (PU-15), says `NO_SUGGESTION`, and a wrong answer its sentence, and the line is asked
    /// again. At a hold after the copy the row is two lines (the second names the file to play) and Enter on a line
    /// with nothing shown is not wanted (T44-R19), or left to lazymkv while extras are kept, unless the line wants a
    /// number.
    fn ask_episode(&mut self, title: &DocTitle, id: &str, show: &DocShow) -> Result<(), Stop> {
        let extras_kept = self.flow.doc().extras_kept;
        let wants_a_number = title.episode.as_ref().is_some_and(review_tv::wants_a_number);
        let can_stay_open = self.after_copy() && !wants_a_number;
        loop {
            let _ = writeln!(self.out, "{}", review_tv::episode_row(title, show));
            let _ = self.out.flush();
            let typed = self.read_line()?;
            if typed.is_empty() {
                if self.flow.accept(id).is_ok() && (can_stay_open || self.flow.given(id).is_some()) {
                    return Ok(());
                }
                let said = if extras_kept { NO_SUGGESTION_WITH_EXTRAS } else { NO_SUGGESTION };
                let _ = writeln!(self.out, "{said}");
                continue;
            }
            let word = match review_tv::episode_answer(id, &typed, show.season, extras_kept) {
                Ok(TitleRole::Ignored) => NOT_WANTED.to_string(),
                Ok(TitleRole::Extra) => EXTRA.to_string(),
                Ok(_) => typed.to_ascii_lowercase(),
                Err(refusal) => {
                    let _ = writeln!(self.out, "{refusal}");
                    continue;
                }
            };
            self.flow.keep_typed(id, &word);
            return Ok(());
        }
    }

    /// The track and collision points that take answers, in the sheet's order, as far as the conversation still asks
    /// them (`is_asked`). A grouped point is asked once (`ask_group`), unless each title of it is left out.
    fn ask_tracks(&mut self) -> Result<(), Stop> {
        let is_track = |point: &&Point| {
            let kinds = [PointKind::Audio, PointKind::Subtitles, PointKind::Collision];
            point.answerable && kinds.contains(&point.kind)
        };
        let points: Vec<Point> = self.flow.doc().points.iter().filter(is_track).cloned().collect();
        let mut named: Option<String> = None;
        for point in points {
            if point.group.len() > 1 {
                if let Some(question) = self.question_of(&point) {
                    self.ask_group(&point, &question)?;
                    named = None;
                }
                continue;
            }
            let Some(key) = point.title_key.clone() else { continue };
            for item in self.items_of(&key, &point.items) {
                if !self.is_asked(&item.id) {
                    continue;
                }
                self.name_title(&key, &mut named);
                if let Asked::Word(word) = self.ask_item(&item)? {
                    self.flow.keep_typed(&item.id, &word);
                }
            }
        }
        Ok(())
    }

    /// The question of the group `point`; None when no title of it is kept.
    fn question_of(&self, point: &Point) -> Option<Question> {
        let first = point.items.first()?;
        self.flow.questions().into_iter().find(|question| question.fields.iter().any(|field| field.id == *first))
    }

    /// A grouped point (sentence 19), headed by its sentence: the items of its first title that is kept, the first with
    /// `review_doc::group_question`. An answer is the group's and is given under the group's first title, which the
    /// conversation gives each title that is kept. `e` at the first question asks each title by itself instead
    /// (`ask_each_title`).
    fn ask_group(&mut self, point: &Point, question: &Question) -> Result<(), Stop> {
        let _ = writeln!(self.out, "{}", point.sentence);
        let Some(asked) = question.titles.first() else { return Ok(()) };
        // The asked title's items, each with the group's first title's item at its position.
        let pairs = review_tv::group_items(self.flow.doc(), point, asked);
        for (at, (first, own)) in pairs.iter().enumerate() {
            let Some(item) = self.item(own).cloned() else { continue };
            let line = if at == 0 { review_doc::group_question(&item) } else { review_doc::question(&item) };
            match self.ask_item_as(&item, &line, at == 0)? {
                Asked::Each => {
                    self.flow.one_by_one(&question.id);
                    return self.ask_each_title(point, &question.titles);
                }
                Asked::Word(word) => self.flow.keep_typed(first, &word),
                Asked::Enter => {}
            }
        }
        Ok(())
    }

    /// `e` (T43-R19, T43-E27): each title of `kept` by itself, under its own line, each item shown with its own
    /// evidence and asked. Each is sent with an answer at every position, its standing word for Enter included, so that
    /// no title's answer is repeated onto another (`Flow::one_by_one`).
    fn ask_each_title(&mut self, point: &Point, kept: &[String]) -> Result<(), Stop> {
        for key in kept {
            let _ = writeln!(self.out, "{}", self.title_line(key));
            let pairs = review_tv::group_items(self.flow.doc(), point, key);
            let theirs: Vec<String> = pairs.into_iter().map(|(_, id)| id).collect();
            for item in self.items_of(key, &theirs) {
                let _ = writeln!(self.out, "{}", track_row(&item));
                if let Asked::Word(word) = self.ask_item(&item)? {
                    self.flow.keep_typed(&item.id, &word);
                }
            }
        }
        Ok(())
    }

    /// The items of title `key` named by `ids`, in `ids`' order.
    fn items_of(&self, key: &str, ids: &[String]) -> Vec<Item> {
        let title = self.flow.doc().titles.iter().find(|title| title.key == key);
        let items = title.map(|title| title.items.as_slice()).unwrap_or_default();
        ids.iter().filter_map(|id| items.iter().find(|item| &item.id == id).cloned()).collect()
    }

    /// The folder answered (`folder_line`) and the track answers of `said` that change a track, before the last
    /// question (ruling T32-E27): `Your answers:`, the folder, and each track answer under its title's line, the titles
    /// and their items in the sheet's order. Under `e` a title's standing word is sent too (T43-E27), and is not
    /// listed. With neither, nothing is printed: `NO_CHANGE` is not said of a show.
    fn print_show_answers(&mut self, said: &[(String, Given)]) {
        let mut lines: Vec<String> = self.folder_line().into_iter().collect();
        let titles = &self.flow.doc().titles;
        for title in titles {
            let mut named = false;
            for item in title.items.iter().filter(|item| item.kind != ItemKind::Episode) {
                let given = said.iter().find(|(id, given)| *id == item.id && !stands(item, given));
                let Some((_, given)) = given else { continue };
                if titles.len() > 1 && !named {
                    lines.push(self.title_line(&title.key));
                    named = true;
                }
                lines.push(format!("  {}", answer_text(item, &given.word)));
            }
        }
        if lines.is_empty() {
            return;
        }
        let _ = writeln!(self.out, "Your answers:");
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
        let doc = self.flow.doc();
        let Some(show) = doc.show.clone() else { return };
        // The episodes point lists the lines in the sheet's order.
        let episodes = doc.points.iter().filter(|point| point.kind == PointKind::Titles);
        let order: Vec<String> = episodes.flat_map(|point| point.items.clone()).collect();
        let mut ordered: Vec<&DocTitle> = doc.titles.iter().filter(|title| title.episode.is_some()).collect();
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
        if !self.flow.moves_folder() {
            return Some(file);
        }
        let name = file_name(&file);
        match self.flow.folder()? {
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
