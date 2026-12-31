//! A show's review sheet (phase 4 design, parts 8.1 to 8.4; rulings T43-R6, T43-R10, T43-R21, T43-R23): the kind of
//! the sheet, its show block with the season and where it came from, one episode line per ripped title with the
//! suggestions made when the sheet is built (Z4-3), each line's mark (Z4-5) and file, and the sheet's words for them.
//! The document's types stay in `review_doc` (T43-R24). Pure.

use std::collections::{BTreeMap, BTreeSet};

use crate::decision::MisnumberedEpisode;
use crate::disc::{Disc, StreamKind};
use crate::job::State;
use crate::keep::Key;
use crate::lookup::tmdb::{TmdbEpisode, TmdbIdentity, TmdbKind, TmdbRecord, Work};
use crate::lookup::{IdentityStep, Kind};
use crate::naming::tv_path_in;
use crate::plan::season::episode_numbers_text;
use crate::plan::kind::{
    candidate_filter, groups, is_episode_length, play_all_by_length, Group, EPISODE_MAX_S, EPISODE_MIN_S,
};
use crate::plan::tv::{self, Found, SeasonSession, SuggestOrder};
use crate::plan::{Plan, PlannedRole, PlannedTitle};
use crate::record::TitleRecord;
use crate::refusal::{Refusal, RefusalCode};
use crate::remembered::{signature, Overrides, StreamSignature, TitleOverrideEntry, TitleRole};
use crate::review::ReviewReason;
use crate::review_doc::{
    did_not_rip, has_no_file, identity_standing, in_a_folder_that_is_gone, label_unanswered_line, library_folder,
    listed_row, named_twice, not_in_copy, not_offered, nothing_to_extract, shown_text, DocEpisode, DocIdentity,
    DocInputs, DocNaming, DocShow, DocTitle, EpisodeLine, FirstEpisode, HeldAs, Item, ItemKind, Point, PointKind,
    ReviewDoc, ReviewWith, SeasonFrom, IDENTITY_ID, NOT_IN_COPY, SEASON_ID,
};
use crate::review_facts::Fact;
use crate::settings::{configured_root, Settings};

/// Sentence 16 (Z4-35, T43-R23): on a film's sheet of a TV plan whose scan lists a title of film length that was
/// not ripped, and on that of a film held for its length where it gets at such a title
/// (`review_cuts::remembering_helps`).
pub(crate) const REMEMBER_THE_FILM: &str = "If the movie is a title that was not ripped, discard the job and remember \
     the movie: the disc is then planned as a movie when you put it in again.";

/// Sentence 28's first form: a held show's sheet with no Shows folder set. An approval takes the folder that is set by
/// then (design 4.5), so this review is where the job is filed.
const NO_SHOWS_FOLDER: &str = "Nothing was filed: no Shows folder is set. Set tv_root, then answer this review.";

/// `NO_SHOWS_FOLDER` for a held film's sheet with no Movies folder set.
const NO_MOVIES_FOLDER: &str = "Nothing was filed: no Movies folder is set. Set movies_root, then answer this review.";

/// The role word, and the answer word, of a title that is not wanted.
pub(crate) const NOT_WANTED: &str = "not_wanted";
/// The role word, and the answer word, of an extra (`DocTitle.role`, a title item's `stands`). Def: what-to-keep plan
/// 6, T3.
pub(crate) const EXTRA: &str = "extra";
/// The row of an extra that was left out (`DocTitle.left_out`); its reason follows (what-to-keep plan 6, T7).
pub(crate) const EXTRA_NOT_COPIED: &str = "an extra, not copied";

/// Sentence 12: what each episode line takes. `lazymkvctl review` has its own copy of this text and the next three.
const EACH_TITLE: &str =
    "Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted";
/// `EACH_TITLE` while extras are kept (KP6-R12).
const EACH_TITLE_WITH_EXTRAS: &str = "Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another \
     season   x an extra   n not wanted";

/// What each episode line takes at a hold after the copy, where a title the answers do not name is not wanted (T44-R19;
/// the plan's "New sentences").
const EACH_TITLE_AFTER_COPY: &str = "Each title:  Enter = as shown, or not wanted where nothing is shown   a number, \
     or 12-13 for two   s2e5 for another season   n not wanted";
/// `EACH_TITLE_AFTER_COPY` while extras are kept: the plan made again settles a title the answers do not name (KP6-E3).
const EACH_TITLE_AFTER_COPY_WITH_EXTRAS: &str = "Each title:  Enter = as shown, or lazymkv decides where nothing is \
     shown   a number, or 12-13 for two   s2e5 for another season   x an extra   n not wanted";

/// Sentence 16 for a show (the plan's "New sentences"): the titles point of a show held after its copy, after its
/// reasons. Def: phase 4 pull request 4, Task 7. Use: Tasks 8 and 9.
pub const COPIED_WHOLE_SHOW: &str = "The disc was copied whole. Say which titles are episodes. Nothing is extracted \
     until you do. Each title names a file of the copy to play.";

/// Sentence 11's mark (Z4-5).
const DOES_NOT_FIT: &str = "length does not fit";

/// Sentence 3's mark of the show of the last disc filed with this name (Z4-7).
pub(crate) const LAST_FILED: &str = "<- the show of the last disc you filed with this name";

/// T43-R6: the kind of the identity the sheet is built for (`with`'s, else the plan's); with no identity, the plan's
/// kind. Def: phase 4 pull request 3, Task 4. Use: Tasks 5, 7.
pub fn sheet_kind(plan: &Plan, with: &ReviewWith) -> Kind {
    match with.identity.or(plan.identity.tmdb) {
        Some(identity) => Kind::from(identity.kind),
        None => plan.kind,
    }
}

/// The show the sheet is built for: `with`'s identity, else the plan's, when it is a show.
fn show_of(plan: &Plan, with: &ReviewWith) -> Option<TmdbIdentity> {
    with.identity.or(plan.identity.tmdb).filter(|identity| identity.kind == TmdbKind::Tv)
}

/// What a planned title's role stands as on a show's sheet: nothing for a suggestion or an episode with no number.
enum Stands {
    /// An episode role with numbers that is not a suggestion: its season, its numbers and the plan's own name.
    Episode { season: Option<u32>, episodes: Vec<u32>, name: Option<String> },
    /// A title the plan does not want (planned or remembered): it gets no number and is not suggested one.
    NotWanted,
    /// An extra: it gets no number either (what-to-keep plan 6, T7).
    Extra,
}

/// What `planned` stands as, if anything (`Stands`).
fn standing(planned: Option<&PlannedTitle>) -> Option<Stands> {
    let planned = planned?;
    match &planned.role {
        PlannedRole::NotWanted => Some(Stands::NotWanted),
        PlannedRole::Extra { .. } => Some(Stands::Extra),
        PlannedRole::Episode(episode) if !planned.suggested && !episode.episodes.is_empty() => {
            let (season, episodes, name) = (episode.season, episode.episodes.clone(), episode.name.clone());
            Some(Stands::Episode { season, episodes, name })
        }
        _ => None,
    }
}

/// Whether `title`, planned as an extra, may be an episode on a show's sheet: the disc was planned as a film, so
/// nothing looked for episodes yet, and it is of episode length. Not when the user called it an extra, nor when it was
/// left out, since it has no file then.
fn may_be_an_episode(plan: &Plan, title: &TitleRecord) -> bool {
    let planned = plan.titles.iter().find(|planned| planned.key == title.key && planned.role.is_extra());
    plan.kind == Kind::Movie
        && title.left_out.is_none()
        && planned.is_some_and(|planned| !planned.remembered && planned.seconds.is_some_and(is_long))
}

/// Whether a title of `seconds` is of episode length (`kind::is_episode_length`, for one title).
fn is_long(seconds: u32) -> bool {
    (EPISODE_MIN_S..=EPISODE_MAX_S).contains(&seconds)
}

/// Whether the job keeps the disc's extras. Use: the sheets, the engine's Decide.
pub fn keeps_extras(settings: &Settings) -> bool {
    settings.answers().is_ok_and(|answers| !answers.before_choices && answers.keeps(Key::Extras) == Some(true))
}

/// Of the titles that `suggestions` leave out, those that the sheet suggests as extras (`tv::suggested_as_extras`),
/// beside the titles that stand as episodes; none for a job that keeps no extras.
fn as_extras(inputs: &DocInputs<'_>, suggestions: &[tv::Suggested], standing: &[u32]) -> BTreeSet<u32> {
    match keeps_extras(inputs.settings) {
        true => tv::suggested_as_extras(inputs.disc, suggestions, standing),
        false => BTreeSet::new(),
    }
}

/// Whether the sheet is built for the plan's own identity: `with` names none, or that one. Use: `BuiltFor.another`, and
/// the engine, which looks for no file in the way of another one's sheet.
pub fn own_identity(plan: &Plan, with: &ReviewWith) -> bool {
    with.identity.is_none() || with.identity == plan.identity.tmdb
}

/// The titles held for `episode_misnumbered` (PU-2), in the record's order, each with what holds it. None on a filed
/// job's sheet, whose numbers were approved with it, nor on a sheet built for another show than the plan's, since the
/// numbers and the names are the plan's show's.
pub(crate) fn misnumbered<'a>(inputs: &DocInputs<'a>, plan: &Plan) -> Vec<(&'a TitleRecord, &'a MisnumberedEpisode)> {
    if inputs.record.state == State::Filed || !own_identity(plan, &inputs.with) {
        return Vec::new();
    }
    let held = |title: &'a TitleRecord| Some((title, title.decision.as_ref()?.misnumbered.as_ref()?));
    inputs.record.titles.iter().filter_map(held).collect()
}

/// The numbers the names of the `misnumbered` titles fit (PU-2), proposed as suggestions on the sheet of `season`: a
/// title's numbers in order. All are taken together: a title is left out when one of its numbers is among `standing`,
/// the numbers that stand on the sheet, or is a number another title's name fits too. So is a title of another season,
/// and one whose numbers are no run, which no answer word writes (one number twice among them).
fn fitting_numbers(
    misnumbered: &[(&TitleRecord, &MisnumberedEpisode)],
    season: Option<u32>,
    standing: &[u32],
) -> Vec<tv::Suggested> {
    let mut found: Vec<tv::Suggested> = misnumbered
        .iter()
        .filter(|(_, held)| Some(held.season) == season)
        .map(|(title, held)| tv::Suggested { title: title.scan_title, episodes: held.fitting.clone(), left_out: None })
        .collect();
    found.iter_mut().for_each(|fitting| fitting.episodes.sort_unstable());
    let of_another = |own: &tv::Suggested, number: &u32| {
        found.iter().any(|other| other.title != own.title && other.episodes.contains(number))
    };
    let free = |own: &tv::Suggested| {
        !own.episodes.iter().any(|number| standing.contains(number) || of_another(own, number))
    };
    found.iter().filter(|fitting| is_run(&fitting.episodes) && free(fitting)).cloned().collect()
}

/// Of `proposed`, the numbers suggested for a title held for `episode_misnumbered`, those that another disc of the
/// plan's show and of `season` holds, and how many discs hold them (PU-2). This job's own entries never count.
pub(crate) fn taken_by_others(inputs: &DocInputs<'_>, plan: &Plan, season: u32, proposed: &[u32]) -> (Vec<u32>, usize) {
    let sessions = tv::release(inputs.sessions, &inputs.record.fingerprint);
    let found = show_of(plan, &inputs.with).map(|show| tv::find(&sessions, show.id, Some(season)));
    let Some(Found::Session(session)) = found else { return (Vec::new(), 0) };
    let held: Vec<_> = proposed.iter().filter_map(|number| session.get(*number)).collect();
    let discs: BTreeSet<&str> = held.iter().map(|entry| entry.fingerprint.as_str()).collect();
    (held.iter().map(|entry| entry.episode).collect(), discs.len())
}

/// The sheet's season and where it came from (design part 8.1): `with`'s; else `misnumbered`, the season TheDiscDB
/// gives the first title held for `episode_misnumbered`, so that the sheet proposes its number also when a special or
/// an earlier season comes first (PU-2); else the season the plan's episodes hold (the owner's when the plan's identity
/// is the owner's or a title is remembered, TheDiscDB's when they stand, else the name's when it says the same, else
/// the session's the planner found); else the disc name's; else the show's single open session's (`tv::find`); else
/// none.
fn sheet_season(
    plan: &Plan,
    misnumbered: Option<u32>,
    with: &ReviewWith,
    show: Option<TmdbIdentity>,
    sessions: &[SeasonSession],
) -> (Option<u32>, SeasonFrom) {
    if let Some(season) = with.season {
        return (Some(season), SeasonFrom::Answer);
    }
    if let Some(season) = misnumbered {
        return (Some(season), SeasonFrom::Discdb);
    }
    let named = plan.evidence.name.as_ref().and_then(|name| name.season);
    let owners = matches!(plan.identity.step, IdentityStep::Reviewed | IdentityStep::Remembered);
    let planned = plan.titles.iter().find_map(|planned| match &planned.role {
        PlannedRole::Episode(episode) => episode.season.map(|season| (season, planned)),
        _ => None,
    });
    if let Some((season, planned)) = planned {
        let from = match planned.suggested {
            false if owners || planned.remembered => SeasonFrom::Answer,
            false => SeasonFrom::Discdb,
            true if named == Some(season) => SeasonFrom::Name,
            true => SeasonFrom::Session,
        };
        return (Some(season), from);
    }
    if let Some(season) = named {
        return (Some(season), SeasonFrom::Name);
    }
    if let Some(Found::SingleOpen(session)) = show.map(|show| tv::find(sessions, show.id, None)) {
        return (Some(session.season), SeasonFrom::Session);
    }
    (None, SeasonFrom::Unknown)
}

/// The folder to play the ripped titles from (sentence 9): each staged file's folder, or the folder above it when that
/// folder is named for the title's key; None when they differ or none is staged.
fn play_from(inputs: &DocInputs<'_>) -> Option<String> {
    let folder = |path: &str| path.rfind(['/', '\\']).map(|at| path[..at].to_string());
    let mut found: Option<String> = None;
    for title in &inputs.record.titles {
        let Some(staged) = inputs.staged.get(&title.key) else { continue };
        let mut shown = folder(staged)?;
        if shown.rsplit(['/', '\\']).next() == Some(title.key.as_str()) {
            shown = folder(&shown)?;
        }
        match &found {
            Some(seen) if *seen != shown => return None,
            _ => found = Some(shown),
        }
    }
    found
}

/// The film or show `identity` as filing names it: from TMDb's record in hand when it is that one's
/// (`TmdbRecord::work`), else from the title and year of the plan's identity when that is the one, with no other
/// site's ID; None with neither.
pub(crate) fn work_of(inputs: &DocInputs<'_>, plan: &Plan, identity: TmdbIdentity) -> Option<Work> {
    let from_plan = || {
        let title = plan.identity.title.clone().filter(|_| plan.identity.tmdb == Some(identity))?;
        let (kind, tmdb_id, year) = (identity.kind, identity.id, plan.identity.year);
        Some(Work { kind, tmdb_id, title, year, imdb_id: None, tvdb_id: None })
    };
    inputs.tmdb.filter(|record| record.identity == identity).map(TmdbRecord::work).or_else(from_plan)
}

/// What `naming::tv_path_in` needs for `show` under the Shows folder: its title, year and TVDB ID (`work_of`), and the
/// folder of the library it is filed in once that is settled (LF-R9); None with no Shows folder, no show, or no title.
fn naming(inputs: &DocInputs<'_>, plan: &Plan, show: Option<TmdbIdentity>) -> Option<DocNaming> {
    let root = configured_root(inputs.settings.tv_root.as_deref())?;
    let show = show?;
    let work = work_of(inputs, plan, show)?;
    let folder = library_folder(inputs, plan).filter(|folder| !folder.open && folder.using.is_some());
    Some(DocNaming {
        root: root.to_string(),
        title: work.title,
        year: work.year,
        tmdb: show.id,
        tvdb: work.tvdb_id,
        jellyfin10_compat: inputs.settings.jellyfin10_compat,
        folder: folder.and_then(|folder| folder.using.clone()),
        season_folders: folder.map(|folder| folder.seasons.clone()).unwrap_or_default(),
    })
}

/// Sentence 13 for `why`.
fn tmdb_missing(why: &str) -> String {
    format!(
        "TMDb did not answer ({why}), so episode names and running times are not shown. You can still type the \
         numbers, or come back later."
    )
}

/// The show block both sheets share (design part 8.1), with no folder to play from, TMDb's episodes of its season
/// when the show's record is in hand, and the session of the show's season (the sessions without the disc's own
/// entries, `tv::release`), when one is stored. The season is `sheet_season`'s; the suggestions start at the first
/// episode given with the request, else at the session's next free episode, or 1, in the order of the disc's format
/// (`tv::suggest_order`). A later disc of a season whose episode 1 no other disc holds (`tv::first_unknown`, PU-15) has
/// its first episode asked for, unless a title is held for `episode_misnumbered`: that disc is mapped (`settle_first`
/// takes the question back when no line wants a number).
fn block_of(inputs: &DocInputs<'_>, plan: &Plan) -> (DocShow, Vec<TmdbEpisode>, Option<SeasonSession>) {
    let show = show_of(plan, &inputs.with);
    let sessions = tv::release(inputs.sessions, &inputs.record.fingerprint);
    let misnumbered = misnumbered(inputs, plan).first().map(|(_, held)| held.season);
    let (season, season_from) = sheet_season(plan, misnumbered, &inputs.with, show, &sessions);
    let session = match (show, season) {
        (Some(show), Some(season)) => match tv::find(&sessions, show.id, Some(season)) {
            Found::Session(session) => Some(session.clone()),
            _ => None,
        },
        _ => None,
    };
    let episodes: Vec<TmdbEpisode> = inputs
        .tmdb
        .filter(|record| Some(record.identity) == show)
        .zip(season)
        .and_then(|(record, season)| record.season(season))
        .map(|season| season.episodes.clone())
        .unwrap_or_default();
    let listed = episodes
        .iter()
        .map(|episode| DocEpisode {
            number: episode.episode_number,
            name: episode.name.as_deref().map(shown_text),
            minutes: episode.runtime,
        })
        .collect();
    let next = session.as_ref().map_or(1, SeasonSession::next_unassigned);
    let disc_number = plan.evidence.name.as_ref().and_then(|name| name.disc);
    let first = match inputs.with.first {
        Some(_) => Some(FirstEpisode::Given),
        None if misnumbered.is_some() => None,
        None => tv::first_unknown(disc_number, session.as_ref()).map(FirstEpisode::Ask),
    };
    let block = DocShow {
        season,
        season_from,
        listed,
        tmdb_missing: inputs.tmdb_missing.map(tmdb_missing),
        order: tv::suggest_order(tv::disc_format(inputs.disc)),
        start: inputs.with.first.unwrap_or(next),
        first,
        after: session.as_ref().and_then(|session| session.assigned.iter().map(|entry| entry.episode).max()),
        play_from: None,
        naming: naming(inputs, plan, show),
    };
    (block, episodes, session)
}

/// Whether `line` wants a number the sheet cannot suggest, since the disc's first episode is not known (PU-15). Def:
/// PU-15. Use: `settle_first`, `numbers_words`, `item_order`, ctl's `as_shown`.
pub fn wants_a_number(line: &EpisodeLine) -> bool {
    line.suggested && line.episodes.is_empty() && line.left_out.is_none() && !line.extra
}

/// Takes the question for the first episode off `block` when none of `lines` wants a number (PU-15).
fn settle_first(block: &mut DocShow, lines: &BTreeMap<String, EpisodeLine>) {
    let asked = matches!(block.first, Some(FirstEpisode::Ask(_)));
    if asked && !lines.values().any(wants_a_number) {
        block.first = None;
    }
}

/// The suggestions for the scan titles `numbers` (design part 8.3): their groups (`kind::groups`) of episode length in
/// the order of `block`, from its start, skipping the episodes `taken` holds, through `tv::suggest_titles` with a DVD's
/// play-alls by length among all candidates of the scan (PU-16: a part that was not ripped, or whose number stands,
/// counts too), the picture rule of the disc's format (`tv::leave_out`, LO-R6) and TMDb's `episodes` for the
/// running-time rule. When `block` asks for the first episode they have no numbers (PU-15).
fn suggestions(
    inputs: &DocInputs<'_>,
    block: &DocShow,
    episodes: &[TmdbEpisode],
    mut numbers: Vec<u32>,
    taken: &SeasonSession,
) -> Vec<tv::Suggested> {
    numbers.sort_unstable();
    let found: Vec<Group> = groups(inputs.disc, &numbers);
    let lengthy: Vec<&Group> = found.iter().filter(|group| is_episode_length(group)).collect();
    let ordered = tv::in_order(&lengthy, inputs.disc, block.order);
    let rule = tv::leave_out(tv::disc_format(inputs.disc));
    let scanned = groups(inputs.disc, &candidate_filter(inputs.disc, inputs.settings));
    let play_alls = play_all_by_length(&scanned, inputs.disc.is_dvd);
    let start = match block.first {
        Some(FirstEpisode::Ask(_)) => None,
        Some(FirstEpisode::Given) | None => Some(block.start),
    };
    tv::suggest_titles(&ordered, inputs.disc, rule, &play_alls, episodes, start, Some(taken))
}

/// The episodes taken before any line of the sheet stands: the session's, else none of the sheet's show.
fn taken_of(session: Option<SeasonSession>, plan: &Plan, with: &ReviewWith) -> SeasonSession {
    let show = show_of(plan, with);
    session.unwrap_or_else(|| SeasonSession::new(show.map_or(0, |show| show.id), 0, None))
}

/// The line of a title whose numbers do not stand, in the sheet's season: `suggestion`'s numbers, or its reason to be
/// left out, or nothing; its mark (`fits`) and its file (`episode_path`).
fn open_line(block: &DocShow, suggestion: Option<&tv::Suggested>, seconds: Option<u32>) -> EpisodeLine {
    let (episodes, suggested, left_out) = match suggestion {
        Some(suggestion) => (suggestion.episodes.clone(), true, suggestion.left_out),
        None => (Vec::new(), false, None),
    };
    let season = block.season;
    let mut line = EpisodeLine { season, episodes, suggested, fits: None, file: None, left_out, extra: false };
    line.fits = fits(block, &line, seconds);
    line.file = episode_path(block, line.season, &line.episodes);
    line
}

/// The show block and one line per ripped title, keyed by title key, for a sheet whose kind is TV (design part 8.3,
/// Z4-3). The season is `sheet_season`'s. A ripped title whose planned role is an episode that is not suggested keeps
/// its numbers: they stand. A ripped title the plan does not want gets an empty line and no suggestion, and so does an
/// extra, whose line says that it is one (`EpisodeLine.extra`), but for one that a film's plan took for an extra and
/// that may be an episode (`may_be_an_episode`). Every other ripped title of episode length is suggested
/// (`suggestions`): an episode another disc or a standing line holds is skipped, and a title the picture rule leaves
/// out gets no numbers and `left_out`, its reason (LO-R7), suggested as an extra where the job keeps them
/// (`as_extras`); when the disc's first episode is not known, a suggestion has no numbers (PU-15). A ripped title of no
/// episode length gets an empty line. A title held for `episode_misnumbered` (`misnumbered`) is none of these: its
/// number does not stand, and its line is a suggestion of the numbers its name fits (`fitting_numbers`, also when
/// another disc holds one, as for a number that stands), which the other suggestions skip, or empty. `fits` is
/// `tv::fits` over TMDb's running times of the line's episodes of the sheet's season. `file` is what approving files
/// (T43-E17): for numbers that stand, on a sheet built for the plan's own identity, the title's decision's path but for
/// one in a folder that is gone (LF-R6), else the path named with the plan's own episode name first (`named_path`); for
/// a suggestion, or on a sheet built for another identity, `episode_path`'s. The folder to play from is the staged
/// files' (`play_from`). Def: phase 4 pull request 3, Task 4. Use: Tasks 5, 7. Changed: pull request 4, Task 7 (its
/// parts shared with `show_block_after_copy`); phase 4b, PU-2.
pub fn show_block(inputs: &DocInputs<'_>, plan: &Plan) -> (DocShow, BTreeMap<String, EpisodeLine>) {
    let record = inputs.record;
    let (mut block, episodes, session) = block_of(inputs, plan);
    block.play_from = play_from(inputs);
    let season = block.season;
    let misnumbered = misnumbered(inputs, plan);
    let is_misnumbered = |title: &TitleRecord| misnumbered.iter().any(|(held, _)| held.key == title.key);
    let stands = |title: &TitleRecord| {
        let planned = plan.titles.iter().find(|planned| planned.key == title.key);
        standing(planned).filter(|_| !is_misnumbered(title) && !may_be_an_episode(plan, title))
    };
    // The episodes taken: the session's, those that stand on this sheet in its season, and those proposed on it.
    let mut taken = taken_of(session, plan, &inputs.with);
    let mut numbers_standing: Vec<u32> = Vec::new();
    let mut titles_standing: Vec<u32> = misnumbered.iter().map(|(title, _)| title.scan_title).collect();
    let mut to_suggest: Vec<u32> = Vec::new();
    let mut take = |title: u32, episodes: &[u32]| {
        let pairs: Vec<(u32, u32)> = episodes.iter().map(|number| (*number, title)).collect();
        tv::assign(&mut taken, "", &pairs);
    };
    for title in &record.titles {
        if matches!(stands(title), Some(Stands::Episode { .. })) {
            titles_standing.push(title.scan_title);
        }
        match stands(title) {
            Some(Stands::Episode { season: stood, episodes, .. }) if stood.or(season) == season => {
                take(title.scan_title, &episodes);
                numbers_standing.extend(episodes);
            }
            Some(_) => {}
            None if is_misnumbered(title) => {}
            None => to_suggest.push(title.scan_title),
        }
    }
    let mut suggested = fitting_numbers(&misnumbered, season, &numbers_standing);
    for fitting in &suggested {
        take(fitting.title, &fitting.episodes);
    }
    suggested.extend(suggestions(inputs, &block, &episodes, to_suggest, &taken));
    let as_extras = as_extras(inputs, &suggested, &titles_standing);
    // The decisions' paths and the plan's episode names are for the plan's own identity only.
    let own_identity = own_identity(plan, &inputs.with);
    let mut lines = BTreeMap::new();
    for title in &record.titles {
        let suggestion = suggested.iter().find(|suggested| suggested.title == title.scan_title);
        let seconds = inputs.disc.titles.get(&title.scan_title).and_then(|scanned| scanned.seconds);
        let line = match stands(title) {
            Some(Stands::Episode { season: stood, episodes, name }) => {
                let season = stood.or(season);
                let (suggested, left_out, extra) = (false, None, false);
                let mut line = EpisodeLine { season, episodes, suggested, fits: None, file: None, left_out, extra };
                line.fits = fits(&block, &line, seconds);
                line.file = match own_identity {
                    true => {
                        let decided = title.decision.as_ref().and_then(|decision| decision.path.as_ref());
                        let decided = decided.filter(|_| !in_a_folder_that_is_gone(inputs, plan, title));
                        let named = || named_path(&block, line.season, &line.episodes, name.as_deref());
                        decided.map(|path| path.path.clone()).or_else(named)
                    }
                    false => episode_path(&block, line.season, &line.episodes),
                };
                line
            }
            Some(Stands::NotWanted) => open_line(&block, None, seconds),
            Some(Stands::Extra) => EpisodeLine { extra: true, ..open_line(&block, None, seconds) },
            None => {
                let extra = as_extras.contains(&title.scan_title);
                EpisodeLine { extra, ..open_line(&block, suggestion, seconds) }
            }
        };
        lines.insert(title.key.clone(), line);
    }
    settle_first(&mut block, &lines);
    (block, lines)
}

/// The show block and one line per offered title, keyed by title key, of a show held after its copy (T44-R16 to
/// T44-R18, T44-R22): `show_block`'s block with no folder to play from, since each title names its own file of the
/// copy. Nothing stands (T44-R17): the plan's roles are no answers, so every offered title's line is open. The titles
/// suggested are those the copy's scan holds (a `copy_index`), that pass spec 8.2's candidate filter
/// (`kind::candidate_filter`), whose group is of episode length (`suggestions`), and that are no play-all among the
/// groups of episode length (`tv::without_play_all` over those groups only, T44-E6, which amends T44-R18): a TV plan
/// has no title exactly when each episode-length group was dropped as a play-all of shorter clips, so those groups
/// are what is left to suggest, but a play-all of them is no episode. Every other offered title, a play-all dropped
/// here included, gets an empty line. An extra of the plan is suggested no number, unless it may be an episode
/// (`may_be_an_episode`), and its line says that it is one, though nothing stands; `as_extras` acts as in
/// `show_block`. Def: phase 4 pull request 4, Task 7. Use: Task 8. Changed: the fix wave (T44-E6).
pub(crate) fn show_block_after_copy(inputs: &DocInputs<'_>, plan: &Plan) -> (DocShow, BTreeMap<String, EpisodeLine>) {
    let record = inputs.record;
    let (mut block, episodes, session) = block_of(inputs, plan);
    let taken = taken_of(session, plan, &inputs.with);
    let passing = candidate_filter(inputs.disc, inputs.settings);
    let is_extra = |title: &TitleRecord| plan.is_extra(&title.key) && !may_be_an_episode(plan, title);
    let mut to_suggest: Vec<u32> = record
        .titles
        .iter()
        .filter(|title| title.copy_index.is_some() && passing.contains(&title.scan_title) && !is_extra(title))
        .map(|title| title.scan_title)
        .collect();
    // A play-all of episodes that is itself of episode length is dropped among the groups of episode length only
    // (T44-E6): the clips the plan's own play-alls are made of are not episodes, so they make no play-all here.
    let lengthy: Vec<Group> =
        groups(inputs.disc, &to_suggest).into_iter().filter(|group| is_episode_length(group)).collect();
    let (_, play_all) = tv::without_play_all(&lengthy, inputs.disc.is_dvd);
    to_suggest.retain(|number| !play_all.contains(number));
    let suggested = suggestions(inputs, &block, &episodes, to_suggest, &taken);
    let as_extras = as_extras(inputs, &suggested, &[]);
    let mut lines = BTreeMap::new();
    for title in &record.titles {
        let suggestion = suggested.iter().find(|suggested| suggested.title == title.scan_title);
        let seconds = inputs.disc.titles.get(&title.scan_title).and_then(|scanned| scanned.seconds);
        let extra = is_extra(title) || as_extras.contains(&title.scan_title);
        lines.insert(title.key.clone(), EpisodeLine { extra, ..open_line(&block, suggestion, seconds) });
    }
    settle_first(&mut block, &lines);
    (block, lines)
}

/// Z4-5's mark of `line`: `tv::fits` over TMDb's running times of its episodes, when they are of the sheet's season
/// and TMDb's list is in hand; else None.
fn fits(show: &DocShow, line: &EpisodeLine, seconds: Option<u32>) -> Option<bool> {
    if line.season != show.season || show.listed.is_empty() {
        return None;
    }
    let minutes: Vec<Option<u32>> =
        line.episodes.iter().map(|number| listed(show, *number).and_then(|episode| episode.minutes)).collect();
    tv::fits(seconds?, &minutes)
}

/// TMDb's episode `number` of the sheet's season.
fn listed(show: &DocShow, number: u32) -> Option<&DocEpisode> {
    show.listed.iter().find(|episode| episode.number == number)
}

/// The file a title would be filed as (T43-R21), through `naming::tv_path_in`: one episode of the sheet's season takes
/// TMDb's name of it, as a decision names it (`decision::episode_name`); several, or another season's, take none.
/// None with no naming, no season or no episode. Def: phase 4 pull request 3, Task 4. Use: Tasks 7, 10.
pub fn episode_path(show: &DocShow, season: Option<u32>, episodes: &[u32]) -> Option<String> {
    named_path(show, season, episodes, None)
}

/// The path `naming::tv_path_in` gives for `episodes` of `season`, named as `decision::episode_name` names a filed
/// title: `own` (the plan's own episode name) first, else TMDb's name when the title holds one episode of the sheet's
/// season; none otherwise. The show's TVDB ID goes into the `Work` as filing's does (T43-E18). None with no naming, no
/// season or no episode.
fn named_path(show: &DocShow, season: Option<u32>, episodes: &[u32], own: Option<&str>) -> Option<String> {
    let naming = show.naming.as_ref()?;
    let season = season?;
    if episodes.is_empty() {
        return None;
    }
    let work = Work {
        kind: TmdbKind::Tv,
        tmdb_id: naming.tmdb,
        title: naming.title.clone(),
        year: naming.year,
        imdb_id: None,
        tvdb_id: naming.tvdb,
    };
    let settings = Settings { jellyfin10_compat: naming.jellyfin10_compat, ..Settings::default() };
    let tmdbs = || match episodes {
        [only] if Some(season) == show.season => listed(show, *only).and_then(|episode| episode.name.clone()),
        _ => None,
    };
    let name = own.map(str::to_string).or_else(tmdbs);
    let season_folder = naming.season_folders.get(&season).map(String::as_str);
    let folder = naming.folder.as_deref().map(|folder| (folder, season_folder));
    let (path, _) = tv_path_in(folder, &naming.root, &work, season, episodes, name.as_deref(), None, &settings);
    Some(path.path)
}

/// A title's length as `m:ss`, or `h:mm:ss` from an hour; `?` when the scan gives none.
fn length(seconds: Option<u32>) -> String {
    match seconds {
        Some(seconds) if seconds >= 3600 => {
            format!("{}:{:02}:{:02}", seconds / 3600, seconds % 3600 / 60, seconds % 60)
        }
        Some(seconds) => format!("{}:{:02}", seconds / 60, seconds % 60),
        None => "?".to_string(),
    }
}

/// Whether each of `episodes` follows the one before it.
fn is_run(episodes: &[u32]) -> bool {
    episodes.windows(2).all(|pair| pair[1] == pair[0] + 1)
}

/// `12`, `12-13` for a run, else the numbers joined by `, `.
fn numbers_text(episodes: &[u32], separator: &str) -> String {
    match episodes {
        [first, .., last] if is_run(episodes) => format!("{first}-{last}"),
        _ => episodes.iter().map(u32::to_string).collect::<Vec<String>>().join(separator),
    }
}

/// A line's numbers in words: `episode 14`, `episodes 12-13`, with `season 2 ` before them for another season than
/// the sheet's; for none, `?` when the line wants a number (PU-15), else `no suggestion` (sentence 11).
fn numbers_words(line: &EpisodeLine, show: &DocShow) -> String {
    if wants_a_number(line) {
        return "?".to_string();
    }
    if line.episodes.is_empty() {
        return "no suggestion".to_string();
    }
    let words = episodes_words(&line.episodes);
    match line.season {
        Some(season) if line.season != show.season => format!("season {season} {words}"),
        _ => words,
    }
}

/// `episode 14`, or `episodes 12-13` for several (a line's words, sentence 11).
fn episodes_words(episodes: &[u32]) -> String {
    match episodes {
        [only] => format!("episode {only}"),
        several => format!("episodes {}", numbers_text(several, ", ")),
    }
}

/// The answer word of what a line stands as (T43-R7): `14`, `12-13`, `s2e5` for another season than the sheet's; ""
/// for a suggestion or a line with nothing, which nothing stands for. Def: phase 4 pull request 3, Task 4.
pub(crate) fn line_word(line: &EpisodeLine, season: Option<u32>) -> String {
    if line.suggested || line.episodes.is_empty() {
        return String::new();
    }
    let numbers = numbers_text(&line.episodes, ",");
    match line.season {
        Some(other) if line.season != season => format!("s{other}e{numbers}"),
        _ => numbers,
    }
}

/// The columns of a title's row (sentence 11): `title <n>`, its length, its numbers, TMDb's names in quotes, TMDb's
/// running times, the mark. A title whose role stands as not wanted reads `not wanted` in place of its numbers; a title
/// the suggestions leave out reads `not wanted?` and its reason (`left_out_words`) in place of TMDb's names (LO-R7).
/// While extras are kept such a title reads `an extra?` when it is suggested as one, an extra of the plan reads `an
/// extra`, and one that was not copied from the disc `an extra, not copied` and why (KP6-R12). At a hold after the copy
/// a title the copy's scan lacks has sentence 17 for its mark.
fn row_parts(title: &DocTitle, show: &DocShow) -> [String; 6] {
    let empty = EpisodeLine {
        season: show.season,
        episodes: Vec::new(),
        suggested: false,
        fits: None,
        file: None,
        left_out: None,
        extra: false,
    };
    let line = title.episode.as_ref().unwrap_or(&empty);
    let own = line.season == show.season;
    let found: Vec<Option<&DocEpisode>> =
        line.episodes.iter().map(|number| listed(show, *number).filter(|_| own)).collect();
    let names: Vec<String> =
        found.iter().flatten().filter_map(|episode| episode.name.as_ref()).map(|name| format!("\"{name}\"")).collect();
    let minutes: Option<Vec<String>> =
        found.iter().map(|episode| episode.and_then(|e| e.minutes).map(|m| m.to_string())).collect();
    let tmdb = match minutes.filter(|minutes| !minutes.is_empty()) {
        Some(minutes) => format!("TMDb {} min", minutes.join(" + ")),
        None => String::new(),
    };
    // A title the copy's scan lacks is never suggested, so it has no fit to mark: it says why it takes no episode.
    let mark = match (title.missing_from_copy, line.fits) {
        (true, _) => NOT_IN_COPY.to_string(),
        (false, Some(false)) => DOES_NOT_FIT.to_string(),
        (false, _) => String::new(),
    };
    let shown = format!("title {}", title.scan_title);
    let (numbers, names) = match (line.left_out, title.role.as_str()) {
        // `show_block` sets `left_out` only on a line whose role does not stand, so these arms cannot shadow a standing
        // not wanted.
        (Some(why), _) => {
            let suggested = if line.extra { "an extra?" } else { "not wanted?" };
            (suggested.to_string(), tv::left_out_words(why).to_string())
        }
        (None, _) if line.extra => match &title.left_out {
            Some(why) => (EXTRA_NOT_COPIED.to_string(), shown_text(why)),
            None => ("an extra".to_string(), String::new()),
        },
        (None, NOT_WANTED) if line.episodes.is_empty() => ("not wanted".to_string(), names.join(" / ")),
        (None, _) => (numbers_words(line, show), names.join(" / ")),
    };
    [shown, length(title.seconds), numbers, names, tmdb, mark]
}

/// Sentence 11 for one title: its columns three spaces apart, the empty ones left out; for a title offered at a hold
/// after the copy, a second line with its file of the copy to play, `To play: <path>`, when it has one (T44-R22). Def:
/// phase 4 pull request 3, Task 4. Use: Task 10. Changed: pull request 4, Task 7.
pub fn episode_row(title: &DocTitle, show: &DocShow) -> String {
    let parts = row_parts(title, show);
    let row = parts.iter().filter(|part| !part.is_empty()).cloned().collect::<Vec<String>>().join("   ");
    match to_play(title) {
        Some(path) => format!("{row}\nTo play: {path}"),
        None => row,
    }
}

/// The file of the copy to play of a title offered at a hold after the copy (T44-R22): its `staged_path`; None on any
/// other sheet. Only such a title has an empty role (`DocTitle.role`: nothing stands until the owner answers).
fn to_play(title: &DocTitle) -> Option<&String> {
    title.staged_path.as_ref().filter(|_| title.role.is_empty())
}

/// The titles of a show's sheet in the order of their lines: first the titles suggested as not wanted, by scan title
/// (the plan's "New sentences" sheet), then by season and first episode, then the titles with no episode by scan
/// title. Def: phase 4 pull request 3, Task 4. Use: `files_line`, `group_tracks`, `item_order`.
pub(crate) fn line_order(titles: &[DocTitle]) -> Vec<&DocTitle> {
    let mut ordered: Vec<&DocTitle> = titles.iter().filter(|title| title.episode.is_some()).collect();
    ordered.sort_by_key(|title| {
        let line = title.episode.as_ref();
        let first = line.and_then(|line| line.episodes.iter().min().copied());
        let kept = line.is_none_or(|line| line.left_out.is_none());
        (kept, first.is_none(), line.and_then(|line| line.season), first, title.scan_title)
    });
    ordered
}

/// The titles of `show`'s sheet in the order their items are asked and listed: `line_order`'s, but beside the question
/// for the first episode (PU-15) the titles that want a number follow the ones that have one or are suggested as not
/// wanted, in the order `suggestions` numbers them, and the titles with no suggestion come last. So the first title
/// that wants a number takes the first episode given, unless TMDb's running times, which act only from a known start
/// (`tv::suggest_titles`), then leave it out: the next one takes it.
pub(crate) fn item_order<'a>(titles: &'a [DocTitle], show: Option<&DocShow>, disc: &Disc) -> Vec<&'a DocTitle> {
    let mut ordered = line_order(titles);
    let Some(show) = show.filter(|show| matches!(show.first, Some(FirstEpisode::Ask(_)))) else { return ordered };
    let wants = |title: &DocTitle| title.episode.as_ref().is_some_and(wants_a_number);
    let mut numbers: Vec<u32> = titles.iter().filter(|title| wants(title)).map(|title| title.scan_title).collect();
    numbers.sort_unstable();
    // Only the first title of a group is suggested, so each of these is a group of its own.
    let found: Vec<Group> = groups(disc, &numbers);
    let wanted = tv::in_order(&found.iter().collect::<Vec<&Group>>(), disc, show.order);
    let place = |title: &DocTitle| wanted.iter().position(|group| group.titles.contains(&title.scan_title));
    // The sort is stable: the titles of one class keep `line_order`'s order.
    ordered.sort_by_key(|title| match title.episode.as_ref() {
        Some(line) if wants_a_number(line) => (1, place(title)),
        Some(line) if line.episodes.is_empty() && line.left_out.is_none() => (2, None),
        _ => (0, None),
    });
    ordered
}

/// Whether an item waits for an answer that nothing stands for: a show's episode line with no number that stands, or
/// a title of a film's sheet that stands as an episode. Def: phase 4 pull request 3, Task 4.
pub(crate) fn waits_for_an_answer(item: &Item) -> bool {
    match item.kind {
        ItemKind::Episode => item.stands.is_empty(),
        ItemKind::Title => item.stands == "episode",
        _ => false,
    }
}

/// Titles of the scan that fit the sheet's kind and were not ripped (Z4-9, Z4-35, T43-R23): on a show's sheet of a film
/// plan the episode-length groups of the candidates (after `without_play_all`, which takes nothing off a DVD) none of
/// whose titles was ripped; on a film's sheet of a TV plan the groups longer than episode length, or dropped as a
/// play-all, none of whose titles was ripped; else 0. Def: phase 4 pull request 3, Task 4.
pub(crate) fn not_ripped(inputs: &DocInputs<'_>, plan: &Plan, tv: bool) -> u32 {
    let ripped: BTreeSet<u32> = inputs.record.titles.iter().map(|title| title.scan_title).collect();
    let found = groups(inputs.disc, &candidate_filter(inputs.disc, inputs.settings));
    let unripped = |group: &&Group| group.titles.iter().all(|title| !ripped.contains(title));
    let (rest, dropped) = tv::without_play_all(&found, inputs.disc.is_dvd);
    let count = if tv {
        // Only a film plan left episodes unripped for a reason the owner can undo (T43-R23, Z4-9).
        match plan.kind == Kind::Movie {
            true => rest.iter().filter(|group| is_episode_length(group)).filter(unripped).count(),
            false => 0,
        }
    } else if plan.kind == Kind::Tv {
        let film_like =
            |group: &&Group| group.seconds > EPISODE_MAX_S || group.titles.iter().any(|title| dropped.contains(title));
        found.iter().filter(film_like).filter(unripped).count()
    } else {
        0
    };
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// `one` to `ten`, else the digits.
fn spelled(n: usize) -> String {
    const WORDS: [&str; 10] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    n.checked_sub(1).and_then(|at| WORDS.get(at)).map_or(n.to_string(), |word| word.to_string())
}

/// `text` with its first letter in upper case.
fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |first| first.to_uppercase().chain(chars).collect())
}

/// `one show`, `two shows and one movie`: the list's kinds, counted.
fn counted(identity: &DocIdentity) -> String {
    let of = |kind: TmdbKind| identity.candidates.iter().filter(|each| each.kind == kind).count();
    let mut parts = Vec::new();
    for (count, one, more) in [(of(TmdbKind::Tv), "show", "shows"), (of(TmdbKind::Movie), "movie", "movies")] {
        match count {
            0 => {}
            1 => parts.push(format!("one {one}")),
            n => parts.push(format!("{} {more}", spelled(n))),
        }
    }
    parts.join(" and ")
}

/// The identity point's sentence on a show's sheet (sentence 2): `Which show` (`Which movie or show` with no identity
/// standing), then what TMDb's list holds and the name it was searched by: the plan's title, else the first row's.
/// With no list, that the show could not be told when a reason raised the point, else that nothing is open.
pub(crate) fn identity_sentence(
    identity: &DocIdentity,
    standing: Option<TmdbIdentity>,
    raised: &[ReviewReason],
) -> String {
    let label = if standing.is_some() { "Which show" } else { "Which movie or show" };
    let name = identity.title.clone().or_else(|| identity.candidates.first().map(|first| first.title.clone()));
    match (identity.candidates.is_empty(), name) {
        (false, Some(name)) => format!("{label}: TMDb has {} called \"{}\".", counted(identity), shown_text(&name)),
        _ if !raised.is_empty() => format!("{label}: lazymkv could not tell which show this disc holds."),
        _ => format!("{label}: nothing is open here, and the show can still be changed."),
    }
}

/// The episodes point's sentence (sentence 5), then `more`.
pub(crate) fn episodes_sentence(titles: &[DocTitle], more: &[String]) -> String {
    let long = titles
        .iter()
        .filter(|title| title.seconds.is_some_and(|seconds| (EPISODE_MIN_S..=EPISODE_MAX_S).contains(&seconds)))
        .count();
    let first = match long {
        0 => "Episodes: no title is long enough to be an episode.".to_string(),
        1 => "Episodes: 1 title is long enough to be an episode.".to_string(),
        n => format!("Episodes: {n} titles are long enough to be episodes."),
    };
    std::iter::once(first).chain(more.iter().cloned()).collect::<Vec<String>>().join(" ")
}

/// What the episodes point says after the unlisted lines on a film plan whose scan lists `not_ripped` titles of episode
/// length: sentence 15 (Z4-9), and its fact.
pub(crate) fn episodes_not_ripped(plan: &Plan, not_ripped: u32) -> Option<(String, Fact)> {
    if plan.kind != Kind::Movie || not_ripped == 0 {
        return None;
    }
    let titles = match not_ripped {
        1 => "1 more title long enough to be an episode. It was".to_string(),
        n => format!("{n} more titles long enough to be episodes. They were"),
    };
    let sentence = format!(
        "The scan lists {titles} not ripped, because the disc was planned as a movie. You can file what was ripped, \
         or discard the job and remember the show: the disc is then planned as TV when you put it in again."
    );
    Some((sentence, Fact::NotCopied { count: not_ripped, kind: Kind::Movie }))
}

/// The titles that a show's sheet suggests as not wanted, which it counts above their rows (`show_rows`): the ones that
/// look like special features, and the play-alls. None when it suggests none. Def: the review page's answers, task 4.
pub(crate) fn left_out(titles: &[DocTitle]) -> Option<Fact> {
    let (mut special, mut plays_all) = (Vec::new(), Vec::new());
    for title in titles {
        let line = title.episode.as_ref().filter(|line| !line.extra);
        match line.and_then(|line| line.left_out) {
            None => {}
            Some(tv::LeftOut::PlayAll) => plays_all.push(title.key.clone()),
            Some(tv::LeftOut::Picture | tv::LeftOut::Rate | tv::LeftOut::Lengths) => special.push(title.key.clone()),
        }
    }
    (!special.is_empty() || !plays_all.is_empty()).then_some(Fact::LeftOut { titles: special, plays_all })
}

/// What a held job's titles point says while `settings` name no library folder for `kind`, so that no title can be
/// filed; None when they name one. Design part 8.6 (sentence 28), and 4.5 for both kinds. Def: phase 4 pull request 3,
/// Task 7.
pub(crate) fn no_library_folder(kind: Kind, settings: &Settings) -> Option<&'static str> {
    let said = match kind {
        Kind::Movie => NO_MOVIES_FOLDER,
        Kind::Tv => NO_SHOWS_FOLDER,
    };
    settings.library_root(kind).is_none().then_some(said)
}

/// The head line's words after the date on a show's sheet (sentence 1): `A TV disc that TheDiscDB does not know.`
/// unless every line's numbers stand and the job is not held for tv_unmapped, or a reason only a title TheDiscDB maps
/// raises holds it (episode_unlisted, episode_misnumbered, episode_length_off), then the open points, counted in
/// words.
pub(crate) fn head(doc: &ReviewDoc, answerable: usize, unanswerable: usize) -> String {
    let lines: Vec<&EpisodeLine> = doc.titles.iter().filter_map(|title| title.episode.as_ref()).collect();
    let stand = !doc.reasons.contains(&ReviewReason::TvUnmapped)
        && lines.iter().any(|line| !line.episodes.is_empty())
        && lines.iter().all(|line| !line.suggested);
    let mapped =
        [ReviewReason::EpisodeUnlisted, ReviewReason::EpisodeMisnumbered, ReviewReason::EpisodeLengthOff];
    let known = stand || mapped.iter().any(|reason| doc.reasons.contains(reason));
    let disc = if known { "A TV disc." } else { "A TV disc that TheDiscDB does not know." };
    format!("{disc} {}", open_words(answerable, unanswerable))
}

/// How many open points this sheet can answer and how many it cannot yet, counted in words (sentence 1).
fn open_words(answerable: usize, unanswerable: usize) -> String {
    match (answerable, unanswerable) {
        (0, 0) => "Nothing is open.".to_string(),
        (0, 1) => "One point is open and cannot be answered yet.".to_string(),
        (0, b) => format!("{} points are open and cannot be answered yet.", capital(&spelled(b))),
        (1, 0) => "One point needs your answer.".to_string(),
        (a, 0) => format!("{} points need your answer.", capital(&spelled(a))),
        (a, b) => format!("{} {} more cannot be answered yet.", open_words(a, 0), capital(&spelled(b))),
    }
}

/// The identity point's rows on a show's sheet (sentence 3): its list numbered from 1, each with its mark; that TMDb
/// did not answer for the disc's label, when it did not (PU14-S5); with no list, the identity as it stands.
pub(crate) fn identity_rows(out: &mut String, indent: &str, identity: &DocIdentity) {
    for (at, found) in identity.candidates.iter().enumerate() {
        out.push_str(&format!("{indent}{}\n", listed_row(at + 1, found)));
    }
    if let Some(reason) = &identity.label_unanswered {
        out.push_str(&format!("{indent}{}\n", label_unanswered_line(reason)));
    }
    if identity.candidates.is_empty() {
        out.push_str(&format!("{indent}As it stands: {}.\n", identity_standing(identity)));
    }
}

/// The text of `text` as the sheet's lines: one sentence per line.
fn sentence_lines(out: &mut String, indent: &str, text: &str) {
    for sentence in text.split_inclusive(". ") {
        out.push_str(&format!("{indent}{}\n", sentence.trim_end()));
    }
}

/// The episodes point's rows on a show's sheet: where the season came from (sentence 6), what the suggestions follow
/// and where they start (7, 8) when a line is a suggestion, but not on a point raised for episode_misnumbered, whose
/// suggestions are the numbers the names fit (PU-2), or in place of both that the first episode is not known and what
/// order the titles are listed in (PU-15), where to play a title (9), TMDb's silence (13), then the season (10), the
/// question for the first episode (PU-15), each title's line in `items`' order with its columns aligned (11), and what
/// a line takes (12) when the point can be answered; at a hold after the copy, each row followed by its file of the
/// copy to play (T44-R22) and what a line takes there (T44-R19).
pub(crate) fn show_rows(out: &mut String, indent: &str, doc: &ReviewDoc, show: &DocShow, point: &Point) {
    let season_from = match (show.season_from, show.season) {
        (_, None) | (SeasonFrom::Unknown, _) => "The season is not known.".to_string(),
        (SeasonFrom::Name, Some(season)) => format!("The disc's name says season {season}."),
        (SeasonFrom::Session, Some(season)) => format!("The disc before was season {season}."),
        (SeasonFrom::Discdb, Some(season)) => format!("TheDiscDB says season {season}."),
        (SeasonFrom::Answer, Some(season)) => format!("You answered season {season}."),
    };
    out.push_str(&format!("{indent}{season_from}\n"));
    let titles: Vec<&DocTitle> = point
        .items
        .iter()
        .filter_map(|id| doc.titles.iter().find(|title| title.items.iter().any(|item| &item.id == id)))
        .collect();
    // Why each title is suggested as not wanted (LO-R7), or as an extra (KP6-R12), if it is.
    let reasons: Vec<Option<tv::LeftOut>> =
        titles.iter().map(|title| title.episode.as_ref().and_then(|line| line.left_out)).collect();
    // A plan TheDiscDB maps suggests no title in the disc's order, so the suggestions there are the fitting numbers.
    let in_order = !point.reasons.contains(&ReviewReason::EpisodeMisnumbered);
    let asked = match show.first {
        Some(FirstEpisode::Ask(disc)) => Some(disc),
        Some(FirstEpisode::Given) | None => None,
    };
    let suggests = titles.iter().any(|title| title.episode.as_ref().is_some_and(|line| line.suggested));
    if asked.is_some() || (in_order && suggests) {
        if let Some(disc) = asked {
            let unknown = match (show.season, show.after) {
                (None, _) => "so its first episode is not known.".to_string(),
                (Some(_), Some(after)) => {
                    format!("and no disc with episode 1 is known. The last episode taken by another disc is {after}.")
                }
                (Some(_), None) => "and no earlier disc of this season is known.".to_string(),
            };
            out.push_str(&format!("{indent}The disc's name says disc {disc}, {unknown}\n"));
            let listed = match show.order {
                SuggestOrder::Source => "The titles are listed in the order of the disc's playlists.",
                SuggestOrder::TitleNumber => "The titles are listed in MakeMKV's title order.",
            };
            out.push_str(&format!("{indent}{listed}\n"));
        } else {
            let order = match show.order {
                SuggestOrder::Source => "The suggestions follow the order of the disc's playlists",
                SuggestOrder::TitleNumber => "The suggestions follow MakeMKV's title order",
            };
            out.push_str(&format!("{indent}{order}\n"));
            // The numbers skip an episode that is taken, so they can start after the one given.
            let numbers = titles.iter().filter_map(|title| title.episode.as_ref()).filter(|line| line.suggested);
            let lowest = numbers.flat_map(|line| line.episodes.iter().copied()).min();
            let start = match (show.first, show.after) {
                (Some(_), _) => match lowest.filter(|lowest| *lowest != show.start) {
                    Some(lowest) => {
                        format!("and start at episode {lowest}: episode {}, the first you said, is taken.", show.start)
                    }
                    None => format!("and start at episode {}, the first on this disc as you said.", show.start),
                },
                (None, Some(after)) if show.start > after => {
                    format!("and start after episode {after}, the last one taken by the disc before.")
                }
                // Another disc holds a later episode: this one was put in after it.
                (None, Some(_)) => {
                    format!("and start at episode {}, the first one that no other disc holds.", show.start)
                }
                (None, None) => "and start at episode 1: no earlier disc of this season is known.".to_string(),
            };
            out.push_str(&format!("{indent}{start}\n"));
        }
        // A DVD's play-all (PU-16) repeats other titles, so it is counted apart from the special features.
        let play_alls = reasons.iter().filter(|reason| **reason == Some(tv::LeftOut::PlayAll)).count();
        let suggested_extra = |title: &&&DocTitle| {
            title.episode.as_ref().is_some_and(|line| line.extra && line.left_out.is_some())
        };
        let extras = titles.iter().filter(suggested_extra).count();
        let specials = reasons.iter().flatten().count() - play_alls - extras;
        let special = match specials {
            0 => None,
            1 => Some("1 title looks like a special feature and is suggested as not wanted.".to_string()),
            n => Some(format!("{n} titles look like special features and are suggested as not wanted.")),
        };
        let extra = match extras {
            0 => None,
            1 => Some("1 title looks like a special feature and is suggested as an extra.".to_string()),
            n => Some(format!("{n} titles look like special features and are suggested as extras.")),
        };
        let play_all = match play_alls {
            0 => None,
            1 => Some("1 title looks like a play-all of other titles and is suggested as not wanted.".to_string()),
            n => Some(format!("{n} titles look like play-alls of other titles and are suggested as not wanted.")),
        };
        for count in [special, extra, play_all].into_iter().flatten() {
            out.push_str(&format!("{indent}{count}\n"));
        }
    }
    if let Some(folder) = &show.play_from {
        out.push_str(&format!("{indent}To check one, play it from: {folder}\n"));
    }
    if let Some(missing) = &show.tmdb_missing {
        sentence_lines(out, indent, missing);
    }
    out.push('\n');
    match show.season {
        Some(season) => out.push_str(&format!("{indent}Season?     [Enter = {season}]\n")),
        None => out.push_str(&format!("{indent}Season?  Type a number, or 0 for the specials.\n")),
    }
    if asked.is_some() {
        out.push_str(&format!("{indent}First episode on this disc?  Type its number.\n"));
    }
    let rows: Vec<[String; 6]> = titles.iter().map(|title| row_parts(title, show)).collect();
    // The title, length, numbers and names columns are padded to their widest; an empty column is left out. The
    // reason of a title left out stands in the names column but does not widen it: it ends its row. So does the reason
    // of an extra that was not copied.
    let ends = |title: &DocTitle, reason: &Option<tv::LeftOut>| reason.is_some() || title.left_out.is_some();
    let ends: Vec<bool> = titles.iter().zip(&reasons).map(|(title, reason)| ends(title, reason)).collect();
    let widths: Vec<usize> = (0..4)
        .map(|column| {
            let shown = rows.iter().zip(&ends).filter(|(_, ends)| column != 3 || !**ends);
            shown.map(|(row, _)| row[column].chars().count()).max().unwrap_or(0)
        })
        .collect();
    for (row, title) in rows.iter().zip(&titles) {
        let mut text = String::new();
        for (column, part) in row.iter().enumerate() {
            let width = widths.get(column).copied();
            if part.is_empty() && width.unwrap_or(0) == 0 {
                continue;
            }
            if !text.is_empty() {
                text.push_str("   ");
            }
            text.push_str(&format!("{part:<width$}", width = width.unwrap_or(0)));
        }
        out.push_str(&format!("{indent}{}\n", text.trim_end()));
        if let Some(path) = to_play(title).filter(|_| doc.held == HeldAs::AfterCopy) {
            out.push_str(&format!("{indent}To play: {path}\n"));
        }
    }
    if point.answerable {
        let each = match (doc.held == HeldAs::AfterCopy, doc.extras_kept) {
            (true, true) => EACH_TITLE_AFTER_COPY_WITH_EXTRAS,
            (true, false) => EACH_TITLE_AFTER_COPY,
            (false, true) => EACH_TITLE_WITH_EXTRAS,
            (false, false) => EACH_TITLE,
        };
        out.push_str(&format!("{indent}{each}\n"));
    }
}

/// The `Files as:` line of a show's sheet (sentence 18): the first line's file in the lines' order, and how many more
/// lines have one; None when no line has a file.
pub(crate) fn files_line(doc: &ReviewDoc) -> Option<String> {
    let files: Vec<&String> =
        line_order(&doc.titles).iter().filter_map(|title| title.episode.as_ref()?.file.as_ref()).collect();
    let (first, rest) = files.split_first()?;
    Some(match rest.len() {
        0 => format!("Files as: {}", shown_text(first)),
        more => format!("Files as: {}  and {more} more", shown_text(first)),
    })
}

/// The letter a grouped track point's question offers to answer each title of the group by itself (sentence 19).
/// Def: phase 4 pull request 3, Task 6. Use: Task 10.
pub const EACH_LETTER: &str = "e";

/// What makes the track points of two titles one group (T43-R19): the point's kind, its reasons, how it says them and
/// whether it can be answered; the signatures of the title's streams of the point's kind, in order; and for each item,
/// in order, its stream's place among those streams, what stands, whether it is a special sound track, whether no
/// "drop" of the user's leaves it out, the answers it allows and its verdict.
#[derive(PartialEq)]
struct Likeness {
    kind: PointKind,
    reasons: Vec<ReviewReason>,
    sentence: String,
    answerable: bool,
    signatures: Vec<StreamSignature>,
    tracks: Vec<(usize, String, [bool; 2], Vec<String>, Vec<String>)>,
}

/// The likeness of a title's audio or subtitles point; None for any other point, or one whose title or stream the
/// sheet or the scan lacks, which is then never grouped.
fn likeness(point: &Point, titles: &[DocTitle], disc: &Disc) -> Option<Likeness> {
    let kind = match point.kind {
        PointKind::Audio => StreamKind::Audio,
        PointKind::Subtitles => StreamKind::Subtitles,
        _ => return None,
    };
    let key = point.title_key.as_ref()?;
    let title = titles.iter().find(|title| &title.key == key)?;
    let streams = &disc.title(title.scan_title).ok()?.streams;
    let of_kind: Vec<usize> = (0..streams.len()).filter(|&at| streams[at].kind == kind).collect();
    let mut tracks = Vec::new();
    for id in &point.items {
        let item = title.items.iter().find(|item| &item.id == id)?;
        let place = of_kind.iter().position(|&at| Some(streams[at].number) == item.stream)?;
        let verdict = item.evidence.iter().filter(|each| each.kind == "verdict").map(|each| each.text.clone());
        let marks = [item.special, item.out_by_rules];
        tracks.push((place, item.stands.clone(), marks, item.answers.clone(), verdict.collect()));
    }
    Some(Likeness {
        kind: point.kind,
        reasons: point.reasons.clone(),
        sentence: point.sentence.clone(),
        answerable: point.answerable,
        signatures: of_kind.iter().map(|&at| signature(streams, at)).collect(),
        tracks,
    })
}

/// What a grouped point covers (sentence 19): its titles' episodes as their lines show them (`episodes 12 to 19`,
/// `episodes 1, 3 and 5 to 6`), when every line shows numbers of one season; else the titles by their scan numbers
/// (`titles 2, 3 and 5`).
fn covered(titles: &[&DocTitle]) -> String {
    let lines: Option<Vec<&EpisodeLine>> =
        titles.iter().map(|title| title.episode.as_ref().filter(|line| !line.episodes.is_empty())).collect();
    match lines {
        Some(lines) if lines.windows(2).all(|pair| pair[0].season == pair[1].season) => {
            let numbers: Vec<u32> = lines.iter().flat_map(|line| line.episodes.iter().copied()).collect();
            episode_numbers_text(&numbers)
        }
        _ => {
            let numbers: Vec<String> = titles.iter().map(|title| title.scan_title.to_string()).collect();
            match numbers.as_slice() {
                [rest @ .., last] if !rest.is_empty() => format!("titles {} and {last}", rest.join(", ")),
                _ => format!("title {}", numbers.join("")),
            }
        }
    }
}

/// T43-R19: the audio and subtitle points of a show's sheet folded into groups. Not called when `all`. The titles of
/// one group have equal `Likeness`; a group of two or more becomes one point that keeps its first title's
/// `title_key`, `items`, reasons and evidence, lists every title's key in `group` (first title first, in
/// `line_order`'s order, then the titles with no line by key), has the facts of each, and says sentence 19. A group of
/// one title keeps its point as it was, and every other point is kept as it is. The points are returned unsorted. Def:
/// phase 4 pull request 3, Task 6. Use: `review_doc::build`.
pub fn group_tracks(points: Vec<Point>, titles: &[DocTitle], disc: &Disc) -> Vec<Point> {
    let mut order: Vec<&DocTitle> = line_order(titles);
    let lined = |title: &&DocTitle| order.iter().any(|in_order| in_order.key == title.key);
    let mut rest: Vec<&DocTitle> = titles.iter().filter(|title| !lined(title)).collect();
    rest.sort_by(|a, b| a.key.cmp(&b.key));
    order.extend(rest);
    let rank = |point: &Point| order.iter().position(|title| point.title_key.as_deref() == Some(title.key.as_str()));
    let (mut tracked, mut out): (Vec<(Point, Likeness)>, Vec<Point>) = (Vec::new(), Vec::new());
    for point in points {
        match likeness(&point, titles, disc) {
            Some(like) => tracked.push((point, like)),
            None => out.push(point),
        }
    }
    tracked.sort_by_key(|(point, _)| rank(point));
    let mut groups: Vec<(Likeness, Vec<Point>)> = Vec::new();
    for (point, like) in tracked {
        match groups.iter_mut().find(|(other, _)| *other == like) {
            Some((_, members)) => members.push(point),
            None => groups.push((like, vec![point])),
        }
    }
    for (_, members) in groups {
        let mut members = members.into_iter();
        let Some(mut first) = members.next() else { continue };
        let mut others: Vec<Point> = members.collect();
        if !others.is_empty() {
            first.facts.extend(others.iter_mut().flat_map(|point| std::mem::take(&mut point.facts)));
            first.group = std::iter::once(&first).chain(&others).filter_map(|point| point.title_key.clone()).collect();
            let shown: Vec<&DocTitle> =
                first.group.iter().filter_map(|key| titles.iter().find(|title| &title.key == key)).collect();
            let (label, said) = first.sentence.split_once(": ").unwrap_or((first.sentence.as_str(), ""));
            let (covers, count) = (covered(&shown), shown.len());
            first.sentence = format!("{label}, {covers} ({count} titles with the same tracks): {said}");
        }
        out.push(first);
    }
    out
}

/// The item kind a track point's items are; None for any other point.
fn track_kind(point: &Point) -> Option<ItemKind> {
    match point.kind {
        PointKind::Audio => Some(ItemKind::Audio),
        PointKind::Subtitles => Some(ItemKind::Subtitle),
        _ => None,
    }
}

/// The items of `key` that stand at the positions of `point`'s items: (the first title's item ID, this title's), one
/// pair per item of `point` in its order. An item's position is its place among its title's items of the point's kind,
/// which is its stream's place among the title's streams of that kind, since the titles of a group have the same
/// streams and the same items (T43-R19). Empty when `key` is not a title of the point's group. Def: phase 4 pull
/// request 3, Task 6. Use: `expand_groups`, Task 10.
pub fn group_items(doc: &ReviewDoc, point: &Point, key: &str) -> Vec<(String, String)> {
    let (Some(kind), Some(first)) = (track_kind(point), point.group.first()) else { return Vec::new() };
    if !point.group.iter().any(|each| each == key) {
        return Vec::new();
    }
    let of = |title_key: &str| -> Vec<&Item> {
        let title = doc.titles.iter().find(|title| title.key == title_key);
        title.map(|title| title.items.iter().filter(|item| item.kind == kind).collect()).unwrap_or_default()
    };
    let (firsts, these) = (of(first), of(key));
    point
        .items
        .iter()
        .filter_map(|id| {
            let at = firsts.iter().position(|item| &item.id == id)?;
            Some((id.clone(), these.get(at)?.id.clone()))
        })
        .collect()
}

/// T43-R19 for the one-line form: an answer to an item of a group's first title, repeated for every other title of
/// the group that has no answer of its own at that position. An answer to an item of the group's first title is the
/// group's. A pair for another title of the group is that title's own, wherever it stands in `words`, and blocks the
/// repeat for that position, also when its word is what stands (which `answers_of` then turns into an answer that
/// changes nothing). So a caller that asks each title by itself must give each title its pair, its standing word
/// included (T43-E27). Each repeat follows the answer it repeats, so a later answer to the same item still wins. Every
/// other pair is kept as it is, in its order. Def: phase 4 pull request 3, Task 6. Use: `review_doc::answers_of`,
/// Task 10.
pub fn expand_groups(doc: &ReviewDoc, words: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (id, word) in words {
        out.push((id.clone(), word.clone()));
        for point in doc.points.iter().filter(|point| point.group.len() > 1 && point.items.contains(id)) {
            for key in &point.group[1..] {
                for (first, theirs) in group_items(doc, point, key) {
                    if &first == id && !words.iter().any(|(other, _)| *other == theirs) {
                        out.push((theirs, word.clone()));
                    }
                }
            }
        }
    }
    out
}

/// The most episodes one range answer holds. T43-R7 sets no upper size for the files' sake, but a mistyped range of
/// billions would fill the memory before the `Files as:` line could show it.
const RANGE_MAX: u32 = 1000;

/// Sentence 10's third form: a season answer that is not a whole number.
const NOT_A_SEASON: &str = "Not a season. Type a number, or 0 for the specials.";
/// The first episode on a disc is no whole number from 1 (PU-15).
const NOT_A_FIRST: &str = "Not an episode number. Type a number from 1.";

/// The place of a refusal of the first episode on a disc (PU-15), which is given with the request and is no item.
pub const FIRST_ID: &str = "first";

/// Sentence 26 for the item `id`'s `word`, with the word for an extra while `extras` are kept.
fn not_an_episode(id: &str, word: &str, extras: bool) -> Refusal {
    let or_else = if extras { ", x for an extra, or n." } else { ", or n." };
    let message =
        format!("\"{word}\" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season{or_else}");
    Refusal::new(RefusalCode::NotAnEpisode, message).about(id)
}

/// A whole number written in digits alone (no sign, no space); None for anything else or a number past `u32`.
fn whole(text: &str) -> Option<u32> {
    match !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
        true => text.parse().ok(),
        false => None,
    }
}

/// `14` or `12-13` as the episodes they name: each from 1, a range's last not before its first, at most `RANGE_MAX`.
fn episode_numbers(text: &str) -> Option<Vec<u32>> {
    let episode = |text: &str| whole(text).filter(|number| *number > 0);
    match text.split_once('-') {
        Some((first, last)) => {
            let (first, last) = (episode(first)?, episode(last)?);
            (last >= first && last - first < RANGE_MAX).then(|| (first..=last).collect())
        }
        None => Some(vec![episode(text)?]),
    }
}

/// T43-R7: "14", "12-13", "s2e5", "s0e3-4", "n", "not_wanted". `season` is the sheet's; a plain number with no
/// season is sentence 25. Anything else is sentence 26. Letters are read in either case and spaces around the word are
/// not part of it. "x" and "extra" are answers only while `extras` are kept (`ReviewDoc.extras_kept`). Def: phase 4
/// pull request 3, Task 5. Use: Tasks 7, 10. Changed: what-to-keep plan 6, T7.
pub fn episode_answer(id: &str, word: &str, season: Option<u32>, extras: bool) -> Result<TitleRole, Refusal> {
    let typed = word.trim();
    let lower = typed.to_ascii_lowercase();
    if lower == "n" || lower == NOT_WANTED {
        return Ok(TitleRole::Ignored);
    }
    if extras && (lower == "x" || lower == EXTRA) {
        return Ok(TitleRole::Extra);
    }
    if let Some(rest) = lower.strip_prefix('s') {
        let (season, episodes) = rest
            .split_once('e')
            .and_then(|(season, numbers)| Some((whole(season)?, episode_numbers(numbers)?)))
            .ok_or_else(|| not_an_episode(id, word, extras))?;
        return Ok(TitleRole::Episodes { season, episodes });
    }
    let episodes = episode_numbers(&lower).ok_or_else(|| not_an_episode(id, word, extras))?;
    match season {
        Some(season) => Ok(TitleRole::Episodes { season, episodes }),
        None => {
            let message = format!("\"{id}={typed}\" needs a season. Add --answer season=N, or write sNe{typed}.");
            Err(Refusal::new(RefusalCode::NotAnEpisode, message).about(id))
        }
    }
}

/// A whole number; 0 is the specials. Else sentence 10's third form. Spaces around the word are not part of it. Def:
/// phase 4 pull request 3, Task 5. Use: Tasks 7, 10.
pub fn season_answer(word: &str) -> Result<u32, Refusal> {
    whole(word.trim()).ok_or_else(|| Refusal::new(RefusalCode::NotASeason, NOT_A_SEASON).about(SEASON_ID))
}

/// The first episode on a disc (PU-15): a whole number from 1. Else what to type. Spaces around the word are not part
/// of it.
pub fn first_answer(word: &str) -> Result<u32, Refusal> {
    let first = whole(word.trim()).filter(|number| *number >= 1);
    first.ok_or_else(|| Refusal::new(RefusalCode::NotAFirst, NOT_A_FIRST).about(FIRST_ID))
}

/// Sentence 14, once for each answered episode that `show.listed` does not hold; empty when `listed` is empty. Only
/// episodes of the sheet's season are said, since `listed` is that season's; each is said once, in the order of
/// `titles` and then of its numbers (Z4-27). Def: phase 4 pull request 3, Task 5. Use: Task 10.
pub fn unlisted_notes(show: &DocShow, titles: &[TitleOverrideEntry]) -> Vec<String> {
    let Some(sheets) = show.season.filter(|_| !show.listed.is_empty()) else { return Vec::new() };
    let count = match show.listed.len() {
        1 => "1 episode".to_string(),
        n => format!("{n} episodes"),
    };
    let mut said: BTreeSet<u32> = BTreeSet::new();
    let mut notes = Vec::new();
    for entry in titles {
        let TitleRole::Episodes { season, episodes } = &entry.role else { continue };
        for number in episodes.iter().filter(|_| *season == sheets) {
            if listed(show, *number).is_none() && said.insert(*number) {
                notes.push(format!(
                    "Episode {number} is not in TMDb's list for season {season} ({count}), so its file will carry \
                     no episode name."
                ));
            }
        }
    }
    notes
}

/// Sentence 20, which while extras are kept names that word too.
pub(crate) fn no_episode(doc: &ReviewDoc, title: &DocTitle) -> Refusal {
    let mark = if doc.extras_kept { "mark it an extra or not wanted" } else { "mark it not wanted" };
    let message = format!(
        "job {}: title {} has no episode. Give every title an episode number, or {mark}.",
        doc.job, title.scan_title
    );
    Refusal::new(RefusalCode::NeedsAnEpisode, message).about(&title.key)
}

/// The refusal `message` of answers for the other kind: what is wrong is what the disc is, a film or a show.
fn other_kind(message: String) -> Refusal {
    Refusal::new(RefusalCode::OtherKind, message).about(IDENTITY_ID)
}

/// Sentence 22.
pub(crate) fn mixed(job: &str) -> Refusal {
    other_kind(format!("job {job}: the answers mix movie roles and episodes. A disc is filed as a movie or as a show."))
}

/// Sentence 23's first form: film roles on a show's sheet, or a show given on a film's.
pub(crate) fn shows_take_episodes(job: &str) -> Refusal {
    other_kind(format!("job {job}: a show's titles take episode numbers, not movie roles."))
}

/// Sentence 23's other form: episodes on a film's sheet, or a film given on a show's.
pub(crate) fn films_take_roles(job: &str) -> Refusal {
    other_kind(format!("job {job}: a movie's titles take movie roles, not episode numbers."))
}

/// Sentence 24, about the first title that waits for its number, whose key is `key`.
fn no_number_yet(job: &str, key: &str) -> Refusal {
    let message = format!("job {job} has titles with no episode number yet. Answer them with: lazymkvctl review {job}");
    Refusal::new(RefusalCode::NeedsAnEpisode, message).about(key)
}

/// The refusal of a title whose line shows numbers but no season, when no season is answered (design part 8.6).
fn no_season(job: &str, title: u32) -> Refusal {
    let message = format!("job {job}: title {title} has no season. Answer the season too (season=N).");
    Refusal::new(RefusalCode::NeedsASeason, message).about(SEASON_ID)
}

/// The refusal of answers that leave no title of a show's sheet to file.
fn nothing_to_file(job: &str) -> Refusal {
    let message = format!(
        "job {job}: the answers leave no title to file. Give at least one title an episode number, or discard the job."
    );
    Refusal::new(RefusalCode::NothingKept, message)
}

/// The episode item of `title`, if its sheet is a show's.
fn episode_item_of(title: &DocTitle) -> Option<&Item> {
    title.items.iter().find(|item| item.kind == ItemKind::Episode)
}

/// What a title's episode item stands as, as a role: not wanted, an extra, or its line's numbers in its line's season
/// when they stand (never read from the `stands` word, which shows a pair that is no run with a comma); None for a
/// suggestion, an empty line, or a line with no season. Def: phase 4 pull request 3, Task 5.
pub(crate) fn standing_episodes(title: &DocTitle, item: &Item) -> Option<TitleRole> {
    if item.stands == NOT_WANTED {
        return Some(TitleRole::Ignored);
    }
    if item.stands == EXTRA {
        return Some(TitleRole::Extra);
    }
    let line = title.episode.as_ref().filter(|line| !item.stands.is_empty() && !line.episodes.is_empty())?;
    Some(TitleRole::Episodes { season: line.season?, episodes: line.episodes.clone() })
}

/// A show's sheet's answers with every other title named as it stands, once one title is named (T34-R8, T43-R11):
/// not wanted or an extra for a title that stands so, else the numbers that stand in their line's season, or in the
/// answered season when the line has none. A title whose line is a suggestion or shows nothing, or stands with no
/// season to give it, is left out, and `check_episodes` refuses it: the engine files only numbers it was sent, a
/// database gave or a remembered decision holds (design part 8.3, T43-E55). Sorted by title number. Def: phase 4 pull
/// request 3, Task 5. Changed: the final review's fix wave.
pub(crate) fn named_as_shown(doc: &ReviewDoc, mut overrides: Overrides) -> Overrides {
    if overrides.titles.is_empty() {
        return overrides;
    }
    for title in &doc.titles {
        if overrides.titles.iter().any(|entry| entry.title == title.scan_title) {
            continue;
        }
        let Some(item) = episode_item_of(title) else { continue };
        let role = standing_episodes(title, item).or_else(|| {
            let line = title.episode.as_ref().filter(|line| !item.stands.is_empty() && !line.episodes.is_empty())?;
            Some(TitleRole::Episodes { season: overrides.season?, episodes: line.episodes.clone() })
        });
        if let Some(role) = role {
            overrides.titles.push(TitleOverrideEntry { title: title.scan_title, role });
        }
    }
    overrides.titles.sort_by_key(|entry| entry.title);
    overrides
}

/// Whether `title`'s line stands with numbers but no season (a database gave numbers and no season): a season answer
/// gives it one.
pub(crate) fn stands_without_season(title: &DocTitle) -> bool {
    let Some(item) = episode_item_of(title) else { return false };
    let numbers = title.episode.as_ref().is_some_and(|line| !line.episodes.is_empty());
    numbers && !item.stands.is_empty() && item.stands != NOT_WANTED
}

/// The refusal of a season answer that would leave `title`'s standing numbers in another season (T43-E56).
fn stands_in_another_season(job: &str, title: &DocTitle, standing: u32, episodes: &[u32], answered: u32) -> Refusal {
    let first = episodes.first().copied().unwrap_or_default();
    let message = format!(
        "job {job}: title {} already has season {standing} {}. To move it, answer the title itself, as in \
         s{answered}e{first}.",
        title.scan_title,
        episodes_words(episodes)
    );
    Refusal::new(RefusalCode::OtherSeason, message).about(&title.key)
}

/// Ok when every title of a show's sheet has a role once one title is named (T43-R11, design part 8.3): the
/// answers with every other title named as it stands (`named_as_shown`); else a title with numbers that stand and no
/// season is refused with the season's sentence, and any other with sentence 20, the first in title order. Ok with
/// no title answered, and at a hold after the copy, where a title the answers do not name is not wanted (T44-R19).
/// Def: the final review's fix wave (T43-E55). Use: `check_episodes`, `review_flow`. Changed: phase 4 pull
/// request 4, Task 7.
pub(crate) fn every_title_named(doc: &ReviewDoc, overrides: &Overrides) -> Result<(), Refusal> {
    if overrides.titles.is_empty() || doc.held == HeldAs::AfterCopy {
        return Ok(());
    }
    let every = named_as_shown(doc, overrides.clone()).titles;
    let mut shown: Vec<&DocTitle> = doc.titles.iter().filter(|title| episode_item_of(title).is_some()).collect();
    shown.sort_by_key(|title| title.scan_title);
    for title in shown {
        match every.iter().find(|entry| entry.title == title.scan_title).map(|entry| &entry.role) {
            Some(TitleRole::Episodes { episodes, .. }) if episodes.is_empty() => {
                return Err(no_episode(doc, title));
            }
            Some(_) => {}
            None if stands_without_season(title) => return Err(no_season(&doc.job, title.scan_title)),
            None => return Err(no_episode(doc, title)),
        }
    }
    Ok(())
}

/// Design 8.6 for a show's sheet: sentences 20 to 23. Called by `check`. Refused in this order: a film given as the
/// identity (sentence 23's other form); film roles beside episodes (22); a film role (23); a title the job did not rip
/// and a title named twice, in `check_titles`' words; an extra that was left out called an episode (`has_no_file`,
/// what-to-keep plan 6, T7), in title answers' order; a season answer beside a title the answers leave out whose
/// numbers stand in another season (T43-E56), the first in title order; with no title answered, a wanted title whose
/// line has no number that stands (24, T43-R12); else, with every other title named as it stands
/// (`every_title_named`), a title with no episode (20) or with numbers and no season, answers that want no title, and
/// two titles that name one episode of one season (21): the first such pair in title order, at its lowest shared
/// episode. At a hold after the copy (T44-R20), where a title the answers do not name is not wanted (T44-R19), a title
/// the sheet does not offer is refused with pull request 6's sentence 21 in place of the title the job did not rip; a
/// title the answers leave out is not wanted, but an episodes answer with no number is still refused with sentence
/// 20; and in place of answers that leave nothing to file come a role for a title the copy does not hold (its
/// sentence 13) and answers that want no title (its sentence 12). Def: phase 4 pull request 3,
/// Task 5. Use: Task 7. Changed: the final review's fix wave; pull request 4, Task 7.
pub fn check_episodes(doc: &ReviewDoc, overrides: &Overrides) -> Result<(), Refusal> {
    let job = doc.job.as_str();
    let after_copy = doc.held == HeldAs::AfterCopy;
    if overrides.identity.is_some_and(|identity| identity.kind == TmdbKind::Movie) {
        return Err(films_take_roles(job));
    }
    let film = overrides.titles.iter().any(|entry| matches!(entry.role, TitleRole::Feature | TitleRole::Cut { .. }));
    let episodic = overrides.titles.iter().any(|entry| matches!(entry.role, TitleRole::Episodes { .. }));
    if film {
        return Err(if episodic { mixed(job) } else { shows_take_episodes(job) });
    }
    let mut shown: Vec<&DocTitle> = doc.titles.iter().filter(|title| episode_item_of(title).is_some()).collect();
    shown.sort_by_key(|title| title.scan_title);
    let mut named: BTreeSet<u32> = BTreeSet::new();
    for entry in &overrides.titles {
        let Some(title) = shown.iter().find(|title| title.scan_title == entry.title) else {
            return Err(if after_copy { not_offered(entry.title) } else { did_not_rip(entry.title) });
        };
        if !named.insert(entry.title) {
            return Err(named_twice(&format!("{} episode", title.key)));
        }
        // Numbers for a title of a copy job that was never extracted are not refused here, as before.
        let numbered = title.left_out.is_none() && matches!(entry.role, TitleRole::Episodes { .. });
        if let Some(refused) = has_no_file(doc, title, &entry.role).filter(|_| !numbered) {
            return Err(refused);
        }
    }
    if let Some(answered) = overrides.season {
        for title in shown.iter().filter(|title| !named.contains(&title.scan_title)) {
            let Some(item) = episode_item_of(title) else { continue };
            if let Some(TitleRole::Episodes { season, episodes }) = standing_episodes(title, item) {
                if season != answered {
                    return Err(stands_in_another_season(job, title, season, &episodes, answered));
                }
            }
        }
    }
    if overrides.titles.is_empty() {
        let waiting = doc.titles.iter().filter(|title| title.items.iter().any(waits_for_an_answer));
        let first = waiting.min_by_key(|title| title.scan_title);
        return first.map_or(Ok(()), |title| Err(no_number_yet(job, &title.key)));
    }
    // An extra is no episode, so it is no title to file by itself.
    let is_left = |entry: &TitleOverrideEntry| matches!(entry.role, TitleRole::Ignored | TitleRole::Extra);
    if after_copy {
        // An episodes answer with no number is malformed, not an unnamed title: sentence 20, as `every_title_named`
        // gives it at the gate, the first in title order.
        let numberless = |number: u32| {
            overrides.titles.iter().any(|entry| {
                entry.title == number
                    && matches!(&entry.role, TitleRole::Episodes { episodes, .. } if episodes.is_empty())
            })
        };
        if let Some(title) = shown.iter().find(|title| numberless(title.scan_title)) {
            return Err(no_episode(doc, title));
        }
        let missing = |number: u32| shown.iter().find(|title| title.scan_title == number && title.missing_from_copy);
        let wanted = |entry: &&TitleOverrideEntry| !is_left(entry);
        if let Some(title) = overrides.titles.iter().filter(wanted).find_map(|entry| missing(entry.title)) {
            return Err(not_in_copy(title.scan_title, &title.key));
        }
        if overrides.titles.iter().all(is_left) {
            return Err(nothing_to_extract());
        }
    }
    every_title_named(doc, overrides)?;
    // Nothing stands after the copy, so there the answers are what is named.
    let every = named_as_shown(doc, overrides.clone()).titles;
    if every.iter().all(is_left) {
        return Err(nothing_to_file(job));
    }
    for (at, first) in every.iter().enumerate() {
        let TitleRole::Episodes { season, episodes } = &first.role else { continue };
        for second in &every[at + 1..] {
            let TitleRole::Episodes { season: other, episodes: others } = &second.role else { continue };
            let shared = episodes.iter().filter(|number| other == season && others.contains(number)).min();
            if let Some(episode) = shared {
                let message = format!(
                    "job {job}: titles {} and {} both name season {season} episode {episode}. One episode is one file.",
                    first.title, second.title
                );
                let about = shown.iter().find(|title| title.scan_title == second.title).map(|title| title.key.clone());
                return Err(Refusal { about, ..Refusal::new(RefusalCode::SameEpisode, message) });
            }
        }
    }
    Ok(())
}


#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use std::collections::{BTreeMap, BTreeSet};

    use crate::decision::{Confidences, Disposition, FileDecision, MisnumberedEpisode, UnlistedEpisode};
    use crate::disc::{disc, Disc, StreamKind};
    use crate::folders::{FolderHow, FoundFolder, WorkFolder, WORK_FOLDER_FORMAT};
    use crate::job::{Held, State};
    use crate::keep::{todays_answers, Keep, KeepOrLeave};
    use crate::naming::{tv_path, NamedPath};
    use crate::tracks::audio::{AudioDecision, AudioTrack, LangGroup};
    use crate::tracks::layout::Layout;
    use crate::tracks::subtitle::{SubtitleCase, SubtitleDecision, SubtitleDrop, SubtitleTrack};
    use crate::tracks::SubtitleRole;
    use crate::lang::wanted_languages;
    use crate::lookup::discdb::DiscDbRecord;
    use crate::lookup::name::disc_name;
    use crate::lookup::tmdb::{
        TmdbEpisode, TmdbIdentity, TmdbKind, TmdbRecord, TmdbSearch, TmdbSearchResult, TmdbSeason,
    };
    use crate::lookup::{Identity, IdentityStep, Kind, LookupInputs, RuntimeFacts};
    use crate::plan::extras::ExtraKind;
    use crate::plan::guards::{OffLength, ShortFilm};
    use crate::plan::movie::LibraryFacts;
    use crate::plan::tv::{AssignedEpisode, Episode, LeftOut, SeasonSession};
    use crate::plan::{KindSource, Mode, Plan, PlanEvidence, PlanInputs, PlannedRole, PlannedTitle};
    use crate::record::{JobRecord, TitleRecord, JOB_FORMAT};
    use crate::refusal::assert_refusals;
    use crate::review::ReviewReason;
    use crate::review_facts::Fact;
    use crate::remembered::{Overrides, Remembered, TitleOverrideEntry, TitleRole};
    use crate::review_doc::{
        self, build, group_question, letter_word, naming_every_title, question, render, Answers, DocInputs,
        FirstEpisode, ItemKind, PointKind, ReviewDoc, ReviewWith, RipCheck, SeasonFrom, IDENTITY_ID, SEASON_ID,
    };
    use crate::remembered::SubtitleOverride;
    use crate::robot::parse;
    use crate::settings::Settings;
    use crate::testsupport::scan_text;

    pub(crate) const SHOW: i64 = 900401;
    const FINGERPRINT: &str = "FP-THIS";
    const OTHER: &str = "FP-OTHER";
    /// 14 Dec 2026, 09:00 UTC.
    const HELD_UNIX: u64 = 1_797_238_800;

    const VIDEO: &[(u32, &str)] =
        &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, "Mpeg4 AVC High@L4.1"), (19, "1920x1080")];
    /// `VIDEO` at 2160 lines: the picture of a UHD's episodes.
    const VIDEO_UHD: &[(u32, &str)] =
        &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, "Mpeg4 AVC High@L4.1"), (19, "3840x2160")];
    const ENG_AC3: &[(u32, &str)] =
        &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "6")];

    /// A synthetic Blu-ray of `titles`: (scan title, length, playlist number), each with video and one English track,
    /// one chapter and its own one-clip segment map (the playlist number).
    fn bluray(titles: &[(u32, &str, u32)]) -> Disc {
        let looks: Vec<Look> = titles
            .iter()
            .map(|(number, length, playlist)| (*number, *length, *playlist, VIDEO, "1000000000"))
            .collect();
        pictured(&looks)
    }

    /// One title of `pictured`: its scan title number, its length, its playlist number, its video stream's attributes
    /// and its size in bytes.
    type Look<'a> = (u32, &'a str, u32, &'a [(u32, &'a str)], &'a str);

    /// `bluray`'s disc with each title's own picture and size, for the picture rules.
    fn pictured(titles: &[Look]) -> Disc {
        let attrs: Vec<(u32, Vec<(u32, String)>)> = titles
            .iter()
            .map(|(number, length, playlist, _, size)| {
                let attrs = vec![
                    (8, "1".to_string()),
                    (9, length.to_string()),
                    (11, size.to_string()),
                    (16, format!("{playlist:05}.mpls")),
                    (26, playlist.to_string()),
                ];
                (*number, attrs)
            })
            .collect();
        let borrowed: Vec<(u32, Vec<(u32, &str)>)> = attrs
            .iter()
            .map(|(number, attrs)| (*number, attrs.iter().map(|(id, value)| (*id, value.as_str())).collect()))
            .collect();
        let streams: Vec<[(u32, &[(u32, &str)]); 2]> =
            titles.iter().map(|(_, _, _, video, _)| [(0, *video), (1, ENG_AC3)]).collect();
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = borrowed
            .iter()
            .zip(&streams)
            .map(|((number, attrs), streams)| (*number, attrs.as_slice(), streams.as_slice()))
            .collect();
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap()
    }

    /// The key of scan title `number` on `disc`: `t<NN>-<playlist>`.
    pub(crate) fn key(disc: &Disc, number: u32) -> String {
        let playlist = disc.titles[&number].segment_map.clone();
        format!("t{number:02}-{:0>5}", playlist)
    }

    pub(crate) fn show_identity() -> TmdbIdentity {
        TmdbIdentity { kind: TmdbKind::Tv, id: SHOW }
    }

    fn suggestion(season: Option<u32>, episodes: Vec<u32>) -> PlannedRole {
        PlannedRole::Episode(Episode { season, episodes, name: None })
    }

    /// A plan of `kind` over `ripped` (each with its planned role and whether it is a suggestion), named `name`.
    fn plan(disc: &Disc, kind: Kind, ripped: &[(u32, PlannedRole, bool)], name: Option<&str>) -> Plan {
        let titles = ripped
            .iter()
            .map(|(number, role, suggested)| {
                let title = &disc.titles[number];
                PlannedTitle {
                    key: key(disc, *number),
                    title: *number,
                    role: role.clone(),
                    seconds: title.seconds,
                    size: title.size,
                    source_file: title.source_file.clone(),
                    suggested: *suggested,
                    remembered: false,
                }
            })
            .collect();
        let tmdb = match kind {
            Kind::Tv => show_identity(),
            Kind::Movie => TmdbIdentity { kind: TmdbKind::Movie, id: 900403 },
        };
        Plan {
            identity: Identity {
                step: IdentityStep::TmdbSeveral,
                confidence: 0.50,
                tmdb: Some(tmdb),
                title: Some("Made Up".to_string()),
                year: Some(2005),
                original_language: Some("en".to_string()),
                review: Some(ReviewReason::IdentityAmbiguous),
                plausible: vec![],
                runtime_check: None,
                lookup_pending: false,
                evidence: vec![],
            },
            kind,
            kind_source: KindSource::Structure,
            titles,
            mode: Mode::Direct,
            identity_confidence: 0.50,
            title_confidence: 0.60,
            reviews: vec![],
            notes: vec![],
            versions_left_out: vec![],
            disc_number: None,
            wanted: wanted_languages(Some("en")),
            session: None,
            evidence: PlanEvidence {
                name: name.and_then(|name| disc_name(None, Some(name))),
                candidates: vec![],
                groups: vec![],
                rivals: vec![],
                title_rule: None,
                labels: vec![],
                discdb_matches: vec![],
                runtime: RuntimeFacts::default(),
                sentences: vec![],
                kind_lookup_pending: false,
                kind_match_fit: false,
            },
        }
    }

    /// A job held at the gate with `plan`'s titles ripped and no decision.
    fn held(disc: &Disc, plan: Plan) -> JobRecord {
        let titles = plan
            .titles
            .iter()
            .enumerate()
            .map(|(at, planned)| TitleRecord {
                key: planned.key.clone(),
                scan_title: planned.title,
                rip_index: Some(at as u32),
                attempts: 1,
                verified: true,
                verify_failures: 0,
                read_errors: vec![],
                rip_reviews: vec![],
                decision: None,
                filed: None,
                in_library: None,
                rip_started_ms: None,
                copy_index: None,
                read_failures: 0,
                left_out: None,
            })
            .collect();
        let _ = disc;
        JobRecord {
            format: JOB_FORMAT.to_string(),
            id: "job-1".to_string(),
            fingerprint: FINGERPRINT.to_string(),
            disc_id: None,
            drive: "drive-0".to_string(),
            created_unix: HELD_UNIX - 900,
            updated_unix: HELD_UNIX,
            state: State::NeedsReview { held: Held::DispositionGate },
            message: None,
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan: Some(plan),
            titles,
            filed_unix: None,
            collisions: vec![],
            notes: vec![],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    /// The English names of the episodes the design's example shows.
    const NAMES: [(u32, &str); 8] = [
        (12, "Twelve"),
        (13, "Thirteen"),
        (14, "Fourteen"),
        (15, "Fifteen"),
        (16, "Sixteen"),
        (17, "Seventeen"),
        (18, "Eighteen"),
        (19, "Nineteen"),
    ];

    /// The show's record with `season`: 22 episodes of 22 minutes, episode 18 of 30, named `Made Up <n>` and, for 12
    /// to 19, `Made Up Twelve` and so on.
    pub(crate) fn show_record(season: u32) -> TmdbRecord {
        let episodes = (1..=22)
            .map(|number| {
                let word = NAMES.iter().find(|(n, _)| *n == number).map_or(number.to_string(), |(_, w)| w.to_string());
                TmdbEpisode {
                    episode_number: number,
                    name: Some(format!("Made Up {word}")),
                    runtime: Some(if number == 18 { 30 } else { 22 }),
                }
            })
            .collect();
        TmdbRecord {
            identity: show_identity(),
            title: "Made Up".to_string(),
            original_title: "Made Up".to_string(),
            year: Some(2005),
            original_language: Some("en".to_string()),
            runtime: None,
            imdb_id: None,
            tvdb_id: None,
            seasons: vec![TmdbSeason { season_number: season, episode_count: Some(22), episodes }],
        }
    }

    /// A season session of the show holding `episodes` from the disc `fingerprint`.
    fn session(season: u32, fingerprint: &str, episodes: std::ops::RangeInclusive<u32>) -> SeasonSession {
        let mut held = SeasonSession::new(SHOW, season, Some(22));
        held.discs.push(fingerprint.to_string());
        held.assigned = episodes
            .map(|episode| AssignedEpisode { episode, fingerprint: fingerprint.to_string(), title: episode })
            .collect();
        held
    }

    pub(crate) fn result(kind: TmdbKind, id: i64, title: &str, day: &str) -> TmdbSearchResult {
        let (name, date) = (Some(title.to_string()), Some(day.to_string()));
        let movie = kind == TmdbKind::Movie;
        TmdbSearchResult {
            media_type: kind.as_str().to_string(),
            id,
            title: if movie { name.clone() } else { None },
            name: if movie { None } else { name.clone() },
            original_title: if movie { name.clone() } else { None },
            original_name: if movie { None } else { name },
            release_date: if movie { date.clone() } else { None },
            first_air_date: if movie { None } else { date },
        }
    }

    /// What a test hands `build` beside the record and the scan.
    pub(crate) struct Given {
        pub(crate) with: ReviewWith,
        pub(crate) tmdb: Option<TmdbRecord>,
        pub(crate) tmdb_missing: Option<String>,
        pub(crate) folder: Option<WorkFolder>,
        pub(crate) sessions: Vec<SeasonSession>,
        pub(crate) session_order: Vec<i64>,
        pub(crate) settings: Settings,
        pub(crate) search: Option<TmdbSearch>,
        pub(crate) nothing_at: BTreeSet<String>,
        pub(crate) all: bool,
    }

    impl Default for Given {
        fn default() -> Given {
            Given {
                with: ReviewWith::default(),
                tmdb: Some(show_record(3)),
                tmdb_missing: None,
                folder: None,
                sessions: vec![],
                session_order: vec![],
                settings: Settings {
                    movies_root: Some(r"M:\Movies".to_string()),
                    tv_root: Some(r"M:\Shows".to_string()),
                    ..Settings::default()
                },
                search: None,
                nothing_at: BTreeSet::new(),
                all: false,
            }
        }
    }

    /// The document of `record` over `disc`, each title staged at `S:\staging\job-1\rip\<key>\title.mkv`.
    pub(crate) fn sheet(record: &JobRecord, disc: &Disc, given: &Given) -> ReviewDoc {
        sheet_with_lines(record, disc, given, &BTreeMap::new())
    }

    /// `sheet`'s document with the subtitle lines `lines` read for its tracks.
    fn sheet_with_lines(
        record: &JobRecord,
        disc: &Disc,
        given: &Given,
        lines: &BTreeMap<(String, u32), Vec<String>>,
    ) -> ReviewDoc {
        let staged: BTreeMap<String, String> = record
            .titles
            .iter()
            .map(|title| (title.key.clone(), format!(r"S:\staging\job-1\rip\{}\title.mkv", title.key)))
            .collect();
        let none = BTreeMap::new();
        build(&DocInputs {
            record,
            disc,
            staged: &staged,
            lines,
            unread: &BTreeMap::new(),
            collisions: &none,
            nothing_at: &given.nothing_at,
            all: given.all,
            rip: RipCheck::Kept,
            search: given.search.as_ref(),
            with: given.with.clone(),
            tmdb: given.tmdb.as_ref(),
            tmdb_missing: given.tmdb_missing.as_deref(),
            folder: given.folder.as_ref(),
            sessions: &given.sessions,
            session_order: &given.session_order,
            settings: &given.settings,
        })
        .unwrap()
    }

    /// The episodes of each title's line, in the record's order.
    fn lines(doc: &ReviewDoc) -> Vec<Vec<u32>> {
        doc.titles.iter().map(|title| title.episode.as_ref().unwrap().episodes.clone()).collect()
    }

    /// Three 22-minute titles, 0 to 2, in playlist order, planned as unmapped suggestions of season 3, episodes 1 to 3
    /// (stale: made before another disc took them), on a disc named for season 3.
    pub(crate) fn three() -> (Disc, JobRecord) {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(3), vec![number + 1]), true)).collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D1"));
        planned.reviews = vec![ReviewReason::TvUnmapped];
        let record = held(&disc, planned);
        (disc, record)
    }

    /// The design's example (part 8.1): seven ripped titles in playlist order 3, 2, 1, 0, 7, 6, 5, and title 4, a
    /// short extra that was not ripped.
    pub(crate) fn example() -> (Disc, JobRecord, Given) {
        let mut disc = bluray(&[
            (0, "0:22:12", 13),
            (1, "0:21:40", 12),
            (2, "0:22:05", 11),
            (3, "0:44:10", 10),
            (4, "0:08:02", 20),
            (5, "0:27:15", 16),
            (6, "0:30:02", 15),
            (7, "0:21:58", 14),
        ]);
        // The two-episode title holds twice the data, as a real one does: `bluray`'s one size for every title would
        // give it about half the others' data per minute, and the picture rule would sit on the edge of leaving it out.
        disc.titles.get_mut(&3).unwrap().size = Some(2_000_000_000);
        let ripped: Vec<(u32, PlannedRole, bool)> = [0, 1, 2, 3, 5, 6, 7]
            .iter()
            .enumerate()
            .map(|(at, number)| (*number, suggestion(Some(3), vec![at as u32 + 1]), true))
            .collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D2"));
        planned.reviews = vec![ReviewReason::IdentityAmbiguous, ReviewReason::TvUnmapped];
        let shows = [TmdbIdentity { kind: TmdbKind::Tv, id: 900402 }, show_identity()];
        planned.identity.plausible = vec![shows[1], shows[0], TmdbIdentity { kind: TmdbKind::Movie, id: 900403 }];
        let record = held(&disc, planned);
        let search = TmdbSearch {
            results: vec![
                result(TmdbKind::Tv, SHOW, "Made Up", "2005-09-01"),
                result(TmdbKind::Tv, 900402, "Made Up", "2001-03-01"),
                result(TmdbKind::Movie, 900403, "Made Up", "1999-06-01"),
            ],
        };
        let given = Given {
            sessions: vec![session(3, OTHER, 1..=11)],
            session_order: vec![SHOW],
            search: Some(search),
            ..Given::default()
        };
        (disc, record, given)
    }

    #[test]
    fn the_sheet_of_an_unknown_tv_disc_is_the_designs_example() {
        let (disc, record, given) = example();
        let doc = sheet(&record, &disc, &given);
        let text = render(&doc);
        let expected = r#"Held since 14 Dec. A TV disc that TheDiscDB does not know. Two points need your answer.

1. Which show: TMDb has two shows and one movie called "Made Up".
   1. TV show   Made Up (2005)   TMDb 900401   <- the show of the last disc you filed with this name
   2. TV show   Made Up (2001)   TMDb 900402
   3. movie   Made Up (1999)   TMDb 900403

2. Episodes: 7 titles are long enough to be episodes.
   The disc's name says season 3.
   The suggestions follow the order of the disc's playlists
   and start after episode 11, the last one taken by the disc before.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 3]
   title 3   44:10   episodes 12-13   "Made Up Twelve" / "Made Up Thirteen"   TMDb 22 + 22 min
   title 2   22:05   episode 14       "Made Up Fourteen"                      TMDb 22 min
   title 1   21:40   episode 15       "Made Up Fifteen"                       TMDb 22 min
   title 0   22:12   episode 16       "Made Up Sixteen"                       TMDb 22 min
   title 7   21:58   episode 17       "Made Up Seventeen"                     TMDb 22 min
   title 6   30:02   episode 18       "Made Up Eighteen"                      TMDb 30 min
   title 5   27:15   episode 19       "Made Up Nineteen"                      TMDb 22 min   length does not fit
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted

Files as: M:\Shows\Made Up (2005) {tmdb-900401}\Season 03\Made Up (2005) - S03E12-E13.mkv  and 6 more
"#;
        assert_eq!(text, expected, "\n{text}");
        // What the sheet is made of.
        assert!(doc.tv);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.season, show.season_from, show.start, show.after), (Some(3), SeasonFrom::Name, 12, Some(11)));
        assert_eq!(show.listed.len(), 22);
        assert_eq!(doc.not_ripped, 0);
        let five = doc.titles.iter().find(|title| title.scan_title == 5).unwrap().episode.clone().unwrap();
        assert_eq!((five.episodes, five.suggested, five.fits), (vec![19], true, Some(false)));
        let file = r"M:\Shows\Made Up (2005) {tmdb-900401}\Season 03\Made Up (2005) - S03E14 - Made Up Fourteen.mkv";
        let two = doc.titles.iter().find(|title| title.scan_title == 2).unwrap();
        assert_eq!(two.episode.as_ref().unwrap().file.as_deref(), Some(file));
        assert_eq!(episode_row(two, show), r#"title 2   22:05   episode 14   "Made Up Fourteen"   TMDb 22 min"#);
        let items = doc.titles.iter().flat_map(|title| &title.items);
        let episodes: Vec<&str> = items.map(|item| item.id.as_str()).collect();
        assert_eq!(episodes.len(), 7);
        assert!(doc.titles.iter().flat_map(|title| &title.items).all(|item| item.kind == ItemKind::Episode));
        assert_eq!(doc.identity.default, Some(0));
    }

    /// The read disc's shape on a Blu-ray of season 1: a feature of 35 minutes first in playlist order, then three
    /// episodes, held by the build before this one with its suggestions, episodes 1 to 4. TMDb lists six episodes.
    fn read_disc() -> (Disc, JobRecord, Given) {
        let disc = bluray(&[(0, "0:35:00", 1), (1, "0:42:00", 2), (2, "0:33:20", 3), (3, "0:31:00", 4)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..4).map(|number| (number, suggestion(Some(1), vec![number + 1]), true)).collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S1_D1"));
        planned.reviews = vec![ReviewReason::TvUnmapped];
        let record = held(&disc, planned);
        let mut tmdb = show_record(1);
        for (episode, minutes) in tmdb.seasons[0].episodes.iter_mut().zip([42, 33, 31, 34, 37, 31]) {
            episode.runtime = Some(minutes);
        }
        tmdb.seasons[0].episodes.truncate(6);
        (disc, record, Given { tmdb: Some(tmdb), ..Given::default() })
    }

    /// Review Focus 2: a job held by the earlier build keeps its stored plan; its sheet, built again, suggests the
    /// feature as not wanted and the episodes 1, 2 and 3.
    #[test]
    fn a_sheet_built_again_for_a_job_held_by_the_earlier_build_suggest_titles_anew() {
        let (disc, record, given) = read_disc();
        let stored = record.plan.clone();
        let doc = sheet(&record, &disc, &given);
        assert_eq!(lines(&doc), vec![vec![], vec![1], vec![2], vec![3]]);
        let feature = doc.titles[0].episode.as_ref().unwrap();
        let shown = (feature.suggested, feature.left_out, feature.fits, feature.file.as_deref());
        assert_eq!(shown, (true, Some(LeftOut::Lengths), None, None));
        assert!(doc.titles[1..].iter().all(|title| title.episode.as_ref().unwrap().left_out.is_none()));
        assert_eq!(doc.titles[0].items[0].stands, "");
        assert_eq!(record.plan, stored);
    }

    /// The season and the first episode a show's sheet was made for (the review page's answers, task 3).
    #[test]
    fn the_show_sheet_says_its_season_and_first_episode() {
        let (disc, record) = three();
        let made = |given: &Given| sheet(&record, &disc, given).built_for.unwrap();
        let season_and_first = |given: &Given| (made(given).season, made(given).first);
        let own = made(&Given::default());
        assert_eq!((own.identity, own.year), (Some(show_identity()), Some(2005)));
        assert_eq!(own.title.as_deref(), Some("Made Up"));
        assert_eq!((own.season, own.first, own.another), (Some(3), Some(1), false));
        let with = ReviewWith { season: Some(4), first: Some(5), ..ReviewWith::default() };
        assert_eq!(season_and_first(&Given { with, ..Given::default() }), (Some(4), Some(5)));
        // With another disc's episodes in the season, the sheet assumes the next one.
        let sessions = vec![session(3, OTHER, 1..=11)];
        assert_eq!(season_and_first(&Given { sessions, ..Given::default() }), (Some(3), Some(12)));
        // A later disc whose first episode is asked for: the sheet assumes none.
        let mut later = record.clone();
        later.plan.as_mut().unwrap().evidence.name = disc_name(None, Some("MADE_UP_S3_D2"));
        let asked = sheet(&later, &disc, &Given::default());
        assert!(matches!(asked.show.as_ref().unwrap().first, Some(FirstEpisode::Ask(2))));
        assert_eq!(asked.built_for.unwrap().first, None);
    }

    /// Review Focus 5: a title whose role stands, as an episode or as not wanted, is not suggested again.
    #[test]
    fn a_title_that_stands_is_not_suggest_titles_again() {
        let (disc, mut record, given) = read_disc();
        let plan = record.plan.as_mut().unwrap();
        plan.titles[0].role = PlannedRole::NotWanted;
        plan.titles[0].suggested = false;
        plan.titles[1].role = suggestion(Some(1), vec![1]);
        plan.titles[1].suggested = false;
        let doc = sheet(&record, &disc, &given);
        assert_eq!(lines(&doc), vec![vec![], vec![1], vec![2], vec![3]]);
        let line = |at: usize| doc.titles[at].episode.clone().unwrap();
        assert_eq!((line(0).suggested, line(0).left_out), (false, None));
        assert_eq!((line(1).suggested, line(1).left_out), (false, None));
        assert!(line(2).suggested && line(3).suggested);
        // The feature standing as episode 1 keeps it, with its mark, and is not left out.
        let plan = record.plan.as_mut().unwrap();
        plan.titles[0].role = suggestion(Some(1), vec![1]);
        plan.titles[1].role = suggestion(Some(1), vec![2]);
        let doc = sheet(&record, &disc, &given);
        assert_eq!(lines(&doc), vec![vec![1], vec![2], vec![3], vec![4]]);
        let feature = doc.titles[0].episode.clone().unwrap();
        assert_eq!((feature.suggested, feature.left_out, feature.fits), (false, None, Some(false)));
    }

    /// A document written without `left_out` reads as one with None, and the key is written only when it is set.
    #[test]
    fn a_line_without_left_out_reads_as_none_and_suggest_titles_reason_is_written() {
        let (disc, record) = three();
        let doc = sheet(&record, &disc, &Given::default());
        let text = serde_json::to_string(&doc).unwrap();
        assert!(!text.contains("left_out"), "{text}");
        assert_eq!(serde_json::from_str::<ReviewDoc>(&text).unwrap(), doc);
        let old = r#"{"season":3,"episodes":[1],"suggested":true,"fits":null,"file":null}"#;
        let line: EpisodeLine = serde_json::from_str(old).unwrap();
        assert_eq!(line.left_out, None);
        let (disc, record, given) = read_disc();
        let doc = sheet(&record, &disc, &given);
        let feature = doc.titles[0].episode.as_ref().unwrap();
        let written = serde_json::to_string(feature).unwrap();
        assert!(written.ends_with(r#","left_out":"lengths"}"#), "{written}");
        assert_eq!(&serde_json::from_str::<EpisodeLine>(&written).unwrap(), feature);
        assert_eq!(serde_json::from_str::<ReviewDoc>(&serde_json::to_string(&doc).unwrap()).unwrap(), doc);
    }

    /// A show's season 1 held by the earlier build, over the disc of `looks` in playlist order: each title planned as
    /// the next episode, and TMDb listing the first three episodes as `Made Up One` to `Three` of 42, 33 and 31
    /// minutes.
    fn held_pictured(looks: &[Look]) -> (Disc, JobRecord, Given) {
        let disc = pictured(looks);
        let ripped: Vec<(u32, PlannedRole, bool)> = looks
            .iter()
            .enumerate()
            .map(|(at, look)| (look.0, suggestion(Some(1), vec![at as u32 + 1]), true))
            .collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S1_D1"));
        planned.reviews = vec![ReviewReason::TvUnmapped];
        let record = held(&disc, planned);
        let mut tmdb = show_record(1);
        let listed = ["One", "Two", "Three"].into_iter().zip([42, 33, 31]);
        for (episode, (word, minutes)) in tmdb.seasons[0].episodes.iter_mut().zip(listed) {
            (episode.name, episode.runtime) = (Some(format!("Made Up {word}")), Some(minutes));
        }
        (disc, record, Given { tmdb: Some(tmdb), ..Given::default() })
    }

    /// `held_pictured`'s job on a made-up DVD, with the show's season as `show_record` has it: episodes of 22 minutes.
    fn held_dvd(looks: &[Look]) -> (Disc, JobRecord, Given) {
        let (mut disc, record, given) = held_pictured(looks);
        disc.is_dvd = true;
        (disc, record, Given { tmdb: Some(show_record(1)), ..given })
    }

    /// The episodes point of a sheet's text: from its `Episodes:` line to the blank line before `Files as:`.
    fn episodes_point(text: &str) -> &str {
        let from = text.find("Episodes: ").expect("an episodes point");
        let rest = &text[from..];
        &rest[..rest.find("\n\nFiles as:").unwrap_or(rest.len())]
    }

    /// The made-up UHD of the plan's "New sentences": a feature of 35 minutes with the lower picture, first in the
    /// order of the playlists, then three episodes.
    fn feature_and_three_episodes() -> [Look<'static>; 4] {
        [
            (7, "0:35:00", 1, VIDEO, "1000000000"),
            (1, "0:42:00", 2, VIDEO_UHD, "1000000000"),
            (2, "0:33:20", 3, VIDEO_UHD, "1000000000"),
            (3, "0:31:00", 4, VIDEO_UHD, "1000000000"),
        ]
    }

    /// The sheet of "New sentences": the count line after the sentence about the start, and the row of the title
    /// left out, with `not wanted?` where the numbers are and its reason after it.
    #[test]
    fn the_sheet_of_a_disc_with_a_title_left_out_says_so() {
        let (disc, record, given) = held_pictured(&feature_and_three_episodes());
        let text = render(&sheet(&record, &disc, &given));
        let expected = r#"Episodes: 4 titles are long enough to be episodes.
   The disc's name says season 1.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.
   1 title looks like a special feature and is suggested as not wanted.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 1]
   title 7   35:00   not wanted?   smaller picture than the other titles
   title 1   42:00   episode 1     "Made Up One"     TMDb 42 min
   title 2   33:20   episode 2     "Made Up Two"     TMDb 33 min
   title 3   31:00   episode 3     "Made Up Three"   TMDb 31 min
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted"#;
        assert_eq!(episodes_point(&text), expected, "\n{text}");
        // The row alone, as `episode_row` joins it.
        let doc = sheet(&record, &disc, &given);
        let feature = doc.titles.iter().find(|title| title.scan_title == 7).unwrap();
        let shown = episode_row(feature, doc.show.as_ref().unwrap());
        assert_eq!(shown, "title 7   35:00   not wanted?   smaller picture than the other titles");
    }

    /// Two titles left out: the plural count line, and each row's own words for its reason.
    #[test]
    fn two_titles_left_out_are_counted_in_the_plural() {
        let looks = [
            (8, "0:36:00", 1, VIDEO, "1000000000"),
            (7, "0:35:00", 2, VIDEO, "1000000000"),
            (1, "0:42:00", 3, VIDEO_UHD, "1000000000"),
            (2, "0:33:20", 4, VIDEO_UHD, "1000000000"),
        ];
        let (disc, record, given) = held_pictured(&looks);
        let text = render(&sheet(&record, &disc, &given));
        let point = episodes_point(&text);
        let after_start = "   and start at episode 1: no earlier disc of this season is known.\n";
        let count = "   2 titles look like special features and are suggested as not wanted.\n   To check one";
        assert!(point.contains(&format!("{after_start}{count}")), "{point}");
        assert!(!point.contains("1 title looks like"), "{point}");
        let rows = |word: &str| point.lines().filter(|line| line.contains(word)).count();
        assert_eq!(rows("not wanted?   smaller picture than the other titles"), 2, "{point}");
    }

    /// PU-16: a DVD's play-all is counted in a sentence of its own, after the special features', which keeps its words.
    #[test]
    fn the_sheet_counts_a_play_all_apart_from_special_features() {
        // Title 1 plays titles 2 and 3 together. With title 0 left out, they fit episodes 1 and 2 by running time.
        let looks = [
            (0, "0:35:00", 1, VIDEO, "1000000000"),
            (1, "1:28:00", 2, VIDEO, "2000000000"),
            (2, "0:44:00", 3, VIDEO, "1000000000"),
            (3, "0:44:00", 4, VIDEO, "1000000000"),
        ];
        let (disc, record, mut given) = held_dvd(&looks);
        let episodes = &mut given.tmdb.as_mut().unwrap().seasons[0].episodes;
        for (episode, minutes) in episodes.iter_mut().zip([44, 44, 35]) {
            episode.runtime = Some(minutes);
        }
        let doc = sheet(&record, &disc, &given);
        let text = render(&doc);
        let point = episodes_point(&text);
        let count = "   1 title looks like a special feature and is suggested as not wanted.\n   \
                     1 title looks like a play-all of other titles and is suggested as not wanted.\n   To check one";
        assert!(point.contains(count), "{point}");
        let play_all = doc.titles.iter().find(|title| title.scan_title == 1).unwrap();
        let row = episode_row(play_all, doc.show.as_ref().unwrap());
        assert_eq!(row, "title 1   1:28:00   not wanted?   a play-all: as long as other titles in a row");
    }

    /// Two play-alls read the plural, and no sentence calls them special features.
    #[test]
    fn two_play_alls_are_counted_in_the_plural() {
        let looks = [
            (0, "1:28:00", 1, VIDEO, "4000000000"),
            (1, "0:44:00", 2, VIDEO, "2000000000"),
            (2, "0:22:00", 3, VIDEO, "1000000000"),
            (3, "0:22:00", 4, VIDEO, "1000000000"),
            (4, "0:22:00", 5, VIDEO, "1000000000"),
            (5, "0:22:00", 6, VIDEO, "1000000000"),
        ];
        let (disc, record, given) = held_dvd(&looks);
        let text = render(&sheet(&record, &disc, &given));
        let point = episodes_point(&text);
        let count = "   2 titles look like play-alls of other titles and are suggested as not wanted.\n   To check one";
        assert!(point.contains(count), "{point}");
        assert!(!point.contains("special feature"), "{point}");
    }

    /// The reason `rate`: a Blu-ray whose title has far less data per minute than the others.
    #[test]
    fn a_title_with_far_less_data_reads_its_rate_reason() {
        let looks = [
            (0, "0:35:00", 1, VIDEO, "100000000"),
            (1, "0:42:00", 2, VIDEO, "4000000000"),
            (2, "0:33:20", 3, VIDEO, "4000000000"),
        ];
        let (disc, record, given) = held_pictured(&looks);
        let text = render(&sheet(&record, &disc, &given));
        let point = episodes_point(&text);
        let row = "   title 0   35:00   not wanted?   far less data per minute than the other titles\n";
        assert!(point.contains(row), "{point}");
        assert!(point.contains("   1 title looks like a special feature and is suggested as not wanted.\n"), "{point}");
    }

    /// The reason `lengths`: the other titles fit TMDb's running times without it.
    #[test]
    fn a_title_the_other_titles_fit_without_reads_its_lengths_reason() {
        let (disc, record, given) = read_disc();
        let text = render(&sheet(&record, &disc, &given));
        let point = episodes_point(&text);
        let row = "   title 0   35:00   not wanted?   the other titles fit TMDb's running times without it\n";
        assert!(point.contains(row), "{point}");
        assert!(point.contains("   1 title looks like a special feature and is suggested as not wanted.\n"), "{point}");
    }

    /// Nothing left out: no count line, and no row with a reason (the design's example is pinned byte for byte by its
    /// own test).
    #[test]
    fn a_sheet_with_nothing_left_out_has_no_count_line() {
        let (disc, record) = three();
        let text = render(&sheet(&record, &disc, &Given::default()));
        assert!(!text.contains("special feature"), "{text}");
        assert!(!text.contains("not wanted?"), "{text}");
    }

    /// A title whose role stands as not wanted reads `not wanted` with no question mark and no reason, and is not
    /// counted: it is not suggested as anything.
    #[test]
    fn a_title_that_stands_as_not_wanted_reads_not_wanted_and_is_not_counted() {
        let (disc, mut record, given) = read_disc();
        let planned = record.plan.as_mut().unwrap();
        planned.titles[0].role = PlannedRole::NotWanted;
        planned.titles[0].suggested = false;
        let text = render(&sheet(&record, &disc, &given));
        let point = episodes_point(&text);
        assert!(point.contains("\n   title 0   35:00   not wanted\n"), "{point}");
        assert!(!point.contains("special feature") && !point.contains("not wanted?"), "{point}");
    }

    /// `Files as:` names the first wanted line and counts the others; the title left out has no file and is not one.
    #[test]
    fn files_as_counts_the_wanted_lines_and_not_a_title_left_out() {
        let (disc, record, given) = held_pictured(&feature_and_three_episodes());
        let doc = sheet(&record, &disc, &given);
        let feature = doc.titles.iter().find(|title| title.scan_title == 7).unwrap();
        assert_eq!(feature.episode.as_ref().unwrap().file, None);
        let text = render(&doc);
        let files = text.lines().find(|line| line.starts_with("Files as:")).expect("a Files as line");
        assert!(files.ends_with(r"\Season 01\Made Up (2005) - S01E01 - Made Up One.mkv  and 2 more"), "{files}");
    }

    /// Review Focus 5: on a filed job's sheet a title that stands, as an episode or as not wanted, is not suggested
    /// again, so it is not in the count and no row asks about it.
    #[test]
    fn a_filed_jobs_sheet_does_not_count_a_title_that_stands() {
        let (disc, mut record, given) = held_pictured(&feature_and_three_episodes());
        record.state = State::Filed;
        let planned = record.plan.as_mut().unwrap();
        planned.titles[0].role = PlannedRole::NotWanted;
        planned.titles[0].suggested = false;
        for (at, episode) in [(1, 1), (2, 2), (3, 3)] {
            planned.titles[at].role = suggestion(Some(1), vec![episode]);
            planned.titles[at].suggested = false;
        }
        let text = render(&sheet(&record, &disc, &given));
        assert!(!text.contains("special feature") && !text.contains("not wanted?"), "{text}");
        assert!(text.contains("title 7   35:00   not wanted\n"), "{text}");
        // Standing as an episode, the feature keeps its number and is not left out either.
        let planned = record.plan.as_mut().unwrap();
        planned.titles[0].role = suggestion(Some(1), vec![4]);
        let text = render(&sheet(&record, &disc, &given));
        assert!(!text.contains("special feature") && !text.contains("not wanted?"), "{text}");
    }

    #[test]
    fn suggestions_are_made_from_the_sessions_given_not_the_plans() {
        let (disc, record) = three();
        let given = Given { sessions: vec![session(3, OTHER, 1..=3)], ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(lines(&doc), vec![vec![4], vec![5], vec![6]]);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.start, show.after), (4, Some(3)));
    }

    #[test]
    fn the_discs_own_entries_in_a_session_are_left_out() {
        let (disc, record) = three();
        let given = Given { sessions: vec![session(3, FINGERPRINT, 1..=3)], ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(lines(&doc), vec![vec![1], vec![2], vec![3]]);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.start, show.after), (1, None));
    }

    #[test]
    fn a_number_that_stands_is_kept_and_skipped_by_the_suggestions() {
        let (disc, mut record) = three();
        let plan = record.plan.as_mut().unwrap();
        plan.titles[0].role = suggestion(Some(3), vec![2]);
        plan.titles[0].suggested = false;
        let doc = sheet(&record, &disc, &Given::default());
        assert_eq!(lines(&doc), vec![vec![2], vec![1], vec![3]]);
        let first = doc.titles[0].episode.as_ref().unwrap();
        assert!(!first.suggested);
        assert!(doc.titles[1].episode.as_ref().unwrap().suggested);
        assert_eq!(doc.titles[0].items[0].stands, "2");
        assert_eq!(doc.titles[1].items[0].stands, "");
    }

    #[test]
    fn with_no_earlier_disc_the_sheet_starts_at_1_and_says_so() {
        let (disc, record) = three();
        let doc = sheet(&record, &disc, &Given::default());
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.start, show.after), (1, None));
        let text = render(&doc);
        assert!(text.contains("\n   and start at episode 1: no earlier disc of this season is known.\n"), "{text}");
    }

    #[test]
    fn a_season_given_with_the_request_is_the_sheets_season() {
        let (disc, record) = three();
        let with = ReviewWith { season: Some(2), ..ReviewWith::default() };
        let given = Given { with, tmdb: Some(show_record(2)), ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.season, show.season_from), (Some(2), SeasonFrom::Answer));
        assert!(doc.titles.iter().all(|title| title.episode.as_ref().unwrap().season == Some(2)));
        let text = render(&doc);
        assert!(text.contains("\n   You answered season 2.\n"), "{text}");
        assert!(text.contains("\n   Season?     [Enter = 2]\n"), "{text}");
    }

    #[test]
    fn the_season_says_where_it_came_from() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3)]);
        let ripped = |season: Option<u32>, suggested: bool| -> Vec<(u32, PlannedRole, bool)> {
            (0..3).map(|number| (number, suggestion(season, vec![number + 1]), suggested)).collect()
        };
        let case = |ripped: Vec<(u32, PlannedRole, bool)>, name: Option<&str>, sessions: Vec<SeasonSession>| {
            let record = held(&disc, plan(&disc, Kind::Tv, &ripped, name));
            // With `all`, the episodes point is shown when every number stands.
            let doc = sheet(&record, &disc, &Given { sessions, tmdb: None, all: true, ..Given::default() });
            let show = doc.show.clone().unwrap();
            (show.season, show.season_from, render(&doc))
        };
        let (season, from, text) = case(ripped(Some(3), true), Some("MADE_UP_S3_D2"), vec![]);
        assert_eq!((season, from), (Some(3), SeasonFrom::Name));
        assert!(text.contains("\n   The disc's name says season 3.\n"), "{text}");
        let (season, from, text) = case(ripped(None, true), None, vec![session(4, OTHER, 1..=2)]);
        assert_eq!((season, from), (Some(4), SeasonFrom::Session));
        assert!(text.contains("\n   The disc before was season 4.\n"), "{text}");
        let (season, from, text) = case(ripped(Some(1), false), None, vec![]);
        assert_eq!((season, from), (Some(1), SeasonFrom::Discdb));
        assert!(text.contains("\n   TheDiscDB says season 1.\n"), "{text}");
        let (season, from, text) = case(ripped(None, true), None, vec![]);
        assert_eq!((season, from), (None, SeasonFrom::Unknown));
        assert!(text.contains("\n   The season is not known.\n"), "{text}");
        assert!(text.contains("\n   Season?  Type a number, or 0 for the specials.\n"), "{text}");
    }

    #[test]
    fn without_tmdbs_season_the_lines_show_lengths_and_numbers_only() {
        let (disc, record) = three();
        let given = Given { tmdb: None, tmdb_missing: Some("timed out".to_string()), ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        let show = doc.show.as_ref().unwrap();
        assert!(show.listed.is_empty());
        assert!(doc.titles.iter().all(|title| title.episode.as_ref().unwrap().fits.is_none()));
        let text = render(&doc);
        let missing = "TMDb did not answer (timed out), so episode names and running times are not shown. You can \
                       still type the numbers, or come back later.";
        assert_eq!(show.tmdb_missing.as_deref(), Some(missing));
        let missing = "\n   TMDb did not answer (timed out), so episode names and running times are not shown.\n";
        assert!(text.contains(missing), "{text}");
        assert!(text.contains("\n   title 0   22:00   episode 1\n"), "{text}");
    }

    #[test]
    fn a_show_with_a_stored_session_is_first_and_the_default() {
        let (disc, record) = three();
        let search = TmdbSearch {
            results: vec![
                result(TmdbKind::Movie, 900001, "Made Up", "1999-01-01"),
                result(TmdbKind::Tv, 900402, "Made Up", "2001-01-01"),
                result(TmdbKind::Tv, SHOW, "Made Up", "2005-01-01"),
            ],
        };
        let given = Given { search: Some(search.clone()), session_order: vec![SHOW], ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        let ids: Vec<(i64, bool)> = doc.identity.candidates.iter().map(|each| (each.id, each.last_filed)).collect();
        assert_eq!(ids, vec![(SHOW, true), (900001, false), (900402, false)]);
        assert_eq!(doc.identity.default, Some(0));
        let given = Given { search: Some(search.clone()), session_order: vec![900402, SHOW], ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        let ids: Vec<(i64, bool)> = doc.identity.candidates.iter().map(|each| (each.id, each.last_filed)).collect();
        assert_eq!(ids, vec![(900402, true), (900001, false), (SHOW, false)]);
        // With no stored session there is no default.
        let doc = sheet(&record, &disc, &Given { search: Some(search), ..Given::default() });
        assert_eq!(doc.identity.default, None);
        assert!(doc.identity.candidates.iter().all(|each| !each.last_filed));
    }

    /// PU14-S4, S5: the rows of the label's search come after a show's list and never take the default, and a search
    /// TMDb did not answer is said under the list.
    #[test]
    fn the_labels_rows_never_take_the_default() {
        let (disc, record) = three();
        let search = TmdbSearch { results: vec![result(TmdbKind::Tv, SHOW, "Made Up", "2005-01-01")] };
        let by_label = TmdbSearch { results: vec![result(TmdbKind::Tv, 900402, "Made Up", "2001-01-01")] };
        let given = Given { search: Some(search), session_order: vec![900402, SHOW], ..Given::default() };
        let mut doc = sheet(&record, &disc, &given);
        let label = crate::lookup::name::disc_name(None, Some("MADE_UP")).unwrap();
        crate::review_doc::add_label_results(&mut doc, &label, Ok(&by_label));
        let rows: Vec<(i64, bool, bool)> =
            doc.identity.candidates.iter().map(|each| (each.id, each.last_filed, each.by_label)).collect();
        assert_eq!((rows, doc.identity.default), (vec![(SHOW, true, false), (900402, false, true)], Some(0)));
        crate::review_doc::add_label_results(&mut doc, &label, Err("HTTP 503".to_string()));
        let mut rows = String::new();
        identity_rows(&mut rows, "   ", &doc.identity);
        let said = "\n   TMDb did not answer the search for the disc's label (HTTP 503).\n";
        assert!(rows.ends_with(said), "{rows}");
    }

    /// Z4-7 (Task 11's finding): the stored session's default is for a held sheet. A filed job's sheet keeps the
    /// search's order, marks no row and has no default, so Enter leaves the job's own identity.
    #[test]
    fn a_filed_jobs_sheet_has_no_session_default() {
        let (disc, mut record) = three();
        record.state = State::Filed;
        let search = TmdbSearch {
            results: vec![
                result(TmdbKind::Tv, 900402, "Made Up", "2001-01-01"),
                result(TmdbKind::Tv, SHOW, "Made Up", "2005-01-01"),
            ],
        };
        let given = Given { search: Some(search), session_order: vec![SHOW], ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        let ids: Vec<(i64, bool)> = doc.identity.candidates.iter().map(|each| (each.id, each.last_filed)).collect();
        assert_eq!(ids, vec![(900402, false), (SHOW, false)]);
        assert_eq!(doc.identity.default, None);
    }

    /// A held TV job of `disc`, whose titles 0, 1 and 2 were ripped as suggested episodes.
    fn three_ripped_as_episodes(disc: &Disc) -> JobRecord {
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(3), vec![number + 1]), true)).collect();
        let mut planned = plan(disc, Kind::Tv, &ripped, None);
        planned.reviews = vec![ReviewReason::TvUnmapped];
        held(disc, planned)
    }

    /// The sheet of a movie that was picked for a disc planned as a show, whose three titles were ripped as episodes;
    /// `longer`: a fourth one, as long as the movie, was not. Use: the tests of `review_flow` and `review_words`.
    pub(crate) fn a_movie_picked_for_a_show(longer: bool) -> ReviewDoc {
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let tmdb = TmdbRecord { identity: film, runtime: Some(130), seasons: vec![], ..show_record(3) };
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let all = [(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3), (3, "2:10:00", 4)];
        let disc = bluray(if longer { &all } else { &all[..3] });
        sheet(&three_ripped_as_episodes(&disc), &disc, &Given { with, tmdb: Some(tmdb), ..Given::default() })
    }

    /// PU-1: the ripped episodes are all the disc holds of a named film only when no film-length title was left
    /// unripped. With one, that title may be the whole film, so nothing is said of its length.
    #[test]
    fn a_film_named_on_a_tv_plan_is_measured_only_when_no_film_length_title_was_left_unripped() {
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let tmdb = TmdbRecord { identity: film, runtime: Some(130), seasons: vec![], ..show_record(3) };
        let given = || Given {
            with: ReviewWith { identity: Some(film), ..ReviewWith::default() },
            tmdb: Some(tmdb.clone()),
            ..Given::default()
        };
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3), (3, "2:10:00", 4)]);
        let doc = sheet(&three_ripped_as_episodes(&disc), &disc, &given());
        assert_eq!((doc.not_ripped, doc.identity.short), (1, None));
        assert!(!render(&doc).contains("of a movie that runs"), "{}", render(&doc));
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3)]);
        let doc = sheet(&three_ripped_as_episodes(&disc), &disc, &given());
        assert_eq!(doc.not_ripped, 0);
        assert_eq!(doc.identity.short, Some(ShortFilm { seconds: 1320, runtime_min: 130 }));
        assert!(render(&doc).contains("this disc holds 22 min of a movie that runs 2 h 10 min."), "{}", render(&doc));
    }

    /// The lookups of a disc whose film's `record` is in hand.
    fn recorded(record: &TmdbRecord) -> LookupInputs<'_> {
        LookupInputs { record: Some(record), ..LookupInputs::default() }
    }

    /// A real plan of `disc` after its `lookups`, under the owner's `answers`, the disc's `remembered` decision and the
    /// `earlier` plan its titles were ripped by.
    fn real_plan(
        disc: &Disc,
        lookups: LookupInputs<'_>,
        answers: Option<&Overrides>,
        remembered: Option<&Remembered>,
        earlier: Option<&Plan>,
    ) -> Plan {
        crate::plan::plan(&PlanInputs {
            disc,
            fingerprint: Some(FINGERPRINT),
            disc_id: None,
            lookups,
            remembered,
            overrides: answers,
            earlier,
            sessions: &[],
            library: &LibraryFacts::default(),
            settings: &Settings::default(),
        })
        .unwrap()
    }

    /// A job of `disc` held for `short` alone, whose `plan` files its first title as the film.
    fn held_for_its_length(disc: &Disc, plan: Plan, short: ShortFilm) -> JobRecord {
        let film = plan.titles[0].title;
        let mut record = held(disc, plan);
        let mut decision = decided(disc, film, r"M:\Movies\Made Up (2005)\Made Up (2005).mkv");
        (decision.reviews, decision.short) = (vec![ReviewReason::FilmTooShort], Some(short));
        record.titles[0].decision = Some(decision);
        record
    }

    /// PU-1 over real plans: a disc planned as TV leaves a title of film length unripped, and the owner answers it as a
    /// film all the same. The approval makes a film plan; the next sheet says that another title is long enough to be
    /// the film, and how to get at it, and counts that title as not ripped, so that the guided review offers `r`. The
    /// advice is true: with the film remembered, as a discard leaves it, the disc is planned as that title.
    #[test]
    fn a_tv_plan_answered_as_a_film_says_that_a_longer_title_was_not_ripped() {
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let tmdb = TmdbRecord { identity: film, runtime: Some(130), seasons: vec![], ..show_record(3) };
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3), (3, "2:10:00", 4)]);
        let first = real_plan(&disc, LookupInputs::default(), None, None, None);
        let ripped = |plan: &Plan| plan.titles.iter().map(|title| title.title).collect::<Vec<u32>>();
        assert_eq!((first.kind, ripped(&first)), (Kind::Tv, vec![0, 1, 2]));

        let role = |title, role| TitleOverrideEntry { title, role };
        let titles = vec![role(0, TitleRole::Feature), role(1, TitleRole::Ignored), role(2, TitleRole::Ignored)];
        let answers = Overrides { identity: Some(film), titles, ..Overrides::default() };
        let again = real_plan(&disc, recorded(&tmdb), Some(&answers), None, Some(&first));
        assert_eq!((again.kind, ripped(&again)), (Kind::Movie, vec![0, 1, 2]));
        let record = held_for_its_length(&disc, again, ShortFilm { seconds: 1320, runtime_min: 130 });
        let doc = sheet(&record, &disc, &Given { tmdb: Some(tmdb.clone()), ..Given::default() });
        assert_eq!((doc.tv, doc.not_ripped, doc.identity.tmdb), (false, 1, Some(film)));
        let titles = doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap();
        assert_eq!(
            titles.sentence,
            format!(
                "Titles: the title filed as the movie runs 22 min, and the movie runs 2 h 10 min. Another title on \
                 this disc is long enough to be the movie. Approving files it as it stands. {REMEMBER_THE_FILM}"
            )
        );

        let fingerprint = FINGERPRINT.to_string();
        let remembered = Remembered { fingerprint, tmdb: film, titles: vec![], by: None, keep: None };
        let next = real_plan(&disc, recorded(&tmdb), None, Some(&remembered), None);
        assert_eq!((next.kind, ripped(&next)), (Kind::Movie, vec![3]));
    }

    /// The other half: a film plan that left the long title out, here because TheDiscDB names the short one as the
    /// film, leaves it out again with the film remembered. So the sheet says that the title is long enough, does not
    /// give the advice, and counts nothing as not ripped.
    #[test]
    fn a_film_plan_that_left_the_longer_title_out_does_not_advise_remembering_the_film() {
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let tmdb = TmdbRecord { identity: film, runtime: Some(130), seasons: vec![], ..show_record(3) };
        let disc = bluray(&[(0, "1:05:00", 1), (1, "2:10:00", 2)]);
        let database: DiscDbRecord = serde_json::from_value(serde_json::json!({
            "media": {"title": "Made Up", "type": "Movie", "external_ids": {"tmdb": "900403"}},
            "titles": [{"index": 0, "source_file": "00001.mpls", "segment_map": "1", "duration": "1:05:00",
                "item": {"title": "Made Up", "type": "MainMovie"}}]
        }))
        .unwrap();
        let lookups = || LookupInputs { discdb_by_fingerprint: Some(&database), ..recorded(&tmdb) };
        let ripped = |plan: &Plan| plan.titles.iter().map(|title| title.title).collect::<Vec<u32>>();
        let first = real_plan(&disc, lookups(), None, None, None);
        assert_eq!((first.kind, first.identity.tmdb, ripped(&first)), (Kind::Movie, Some(film), vec![0]));
        let record = held_for_its_length(&disc, first, ShortFilm { seconds: 3900, runtime_min: 130 });
        let doc = sheet(&record, &disc, &Given { tmdb: Some(tmdb.clone()), ..Given::default() });
        let titles = doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap();
        assert_eq!(
            titles.sentence,
            "Titles: the title filed as the movie runs 1 h 5 min, and the movie runs 2 h 10 min. Another title on this \
             disc is long enough to be the movie. Approving files it as it stands."
        );
        assert_eq!(doc.not_ripped, 0);

        let fingerprint = FINGERPRINT.to_string();
        let remembered = Remembered { fingerprint, tmdb: film, titles: vec![], by: None, keep: None };
        let next = real_plan(&disc, lookups(), None, Some(&remembered), None);
        assert_eq!((next.kind, ripped(&next)), (Kind::Movie, vec![0]));
    }

    /// 8.2's candidate filter: a menu loop as long as the film is no title that could be it. The sheet of half a film
    /// keeps its words beside one, and so does the sheet built for another film of that length.
    #[test]
    fn a_menu_loop_as_long_as_the_film_is_not_long_enough_to_be_it() {
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let tmdb = TmdbRecord { identity: film, runtime: Some(130), seasons: vec![], ..show_record(3) };
        let mut disc = bluray(&[(0, "1:05:00", 1), (1, "2:10:00", 2)]);
        disc.titles.get_mut(&1).unwrap().chapters = 99;
        let first = real_plan(&disc, LookupInputs::default(), None, None, None);
        let answers = Overrides { identity: Some(film), ..Overrides::default() };
        let again = real_plan(&disc, recorded(&tmdb), Some(&answers), None, Some(&first));
        let short = ShortFilm { seconds: 3900, runtime_min: 130 };
        let record = held_for_its_length(&disc, again, short);
        let doc = sheet(&record, &disc, &Given { tmdb: Some(tmdb.clone()), ..Given::default() });
        let titles = doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap();
        assert_eq!(
            titles.sentence,
            "Titles: this disc holds 1 h 5 min of a movie that runs 2 h 10 min. It may be one of two discs. Approving \
             files it as it stands."
        );
        assert_eq!(doc.not_ripped, 0);

        let other = TmdbIdentity { kind: TmdbKind::Movie, id: 900404 };
        let with = ReviewWith { identity: Some(other), ..ReviewWith::default() };
        let given = Given { with, tmdb: Some(TmdbRecord { identity: other, ..tmdb }), ..Given::default() };
        assert_eq!(sheet(&record, &disc, &given).identity.short, Some(short));
    }

    #[test]
    fn a_sheet_built_for_a_film_on_a_tv_plan_offers_film_roles() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3), (3, "2:10:00", 4)]);
        let record = three_ripped_as_episodes(&disc);
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let given = Given { with, tmdb: None, ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        assert!(!doc.tv);
        assert!(doc.show.is_none());
        let items: Vec<(ItemKind, Vec<String>)> =
            doc.titles.iter().flat_map(|title| &title.items).map(|item| (item.kind, item.answers.clone())).collect();
        let film_words: Vec<String> = ["feature", "cut", "not_wanted"].iter().map(|word| word.to_string()).collect();
        assert_eq!(items, vec![(ItemKind::Title, film_words.clone()); 3]);
        assert_eq!(doc.not_ripped, 1);
        let text = render(&doc);
        let remember = "If the movie is a title that was not ripped, discard the job and remember the movie: the disc \
                        is then planned as a movie when you put it in again.";
        assert!(text.contains(&format!("\n   {remember}\n")), "{text}");
        let titles = doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap();
        assert!(titles.sentence.ends_with(remember), "{}", titles.sentence);
        assert!(titles.answerable);
    }

    #[test]
    fn a_sheet_built_for_a_show_on_a_film_plan_offers_episodes_and_counts_what_was_not_ripped() {
        let disc = bluray(&[(0, "1:28:00", 1), (1, "0:44:00", 2), (2, "0:44:00", 3), (3, "0:44:00", 4)]);
        let feature = PlannedRole::Feature { edition: None, theatrical: true };
        let record = held(&disc, plan(&disc, Kind::Movie, &[(0, feature, false)], None));
        let with = ReviewWith { identity: Some(show_identity()), season: Some(1), ..ReviewWith::default() };
        let given = Given { with, ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        assert!(doc.tv);
        let items: Vec<ItemKind> = doc.titles.iter().flat_map(|title| &title.items).map(|item| item.kind).collect();
        assert_eq!(items, vec![ItemKind::Episode]);
        assert_eq!(doc.not_ripped, 3);
        let text = render(&doc);
        assert!(text.contains("\n   The scan lists 3 more titles long enough to be episodes.\n"), "{text}");
        assert!(text.contains("\n   They were not ripped, because the disc was planned as a movie.\n"), "{text}");
        assert!(
            text.contains(
                "\n   You can file what was ripped, or discard the job and remember the show: the disc is then planned \
                 as TV when you put it in again.\n"
            ),
            "{text}"
        );
    }

    /// A made-up DVD of titles 0 to 4: title 0 lasts `long`, each of the four others `part`.
    fn play_all_dvd(long: &str, part: &str) -> Disc {
        let disc = bluray(&[(0, long, 1), (1, part, 2), (2, part, 3), (3, part, 4), (4, part, 5)]);
        Disc { is_dvd: true, ..disc }
    }

    /// The sheet, built for the show's season 1, of `play_all_dvd`'s disc planned as a film with title 0 alone ripped.
    fn play_all_filed_as_a_film(long: &str, part: &str) -> ReviewDoc {
        let disc = play_all_dvd(long, part);
        let feature = PlannedRole::Feature { edition: None, theatrical: true };
        let record = held(&disc, plan(&disc, Kind::Movie, &[(0, feature, false)], None));
        let with = ReviewWith { identity: Some(show_identity()), season: Some(1), ..ReviewWith::default() };
        sheet(&record, &disc, &Given { with, tmdb: Some(show_record(1)), ..Given::default() })
    }

    /// PU-16: the parts of a play-all count though they were not ripped.
    #[test]
    fn a_dvds_play_all_ripped_alone_is_suggested_as_not_wanted() {
        let doc = play_all_filed_as_a_film("1:28:00", "0:22:00");
        assert!(doc.tv);
        let line = doc.titles[0].episode.clone().unwrap();
        assert_eq!((line.left_out, line.episodes), (Some(tv::LeftOut::PlayAll), vec![]));
        assert_eq!(doc.not_ripped, 4);
    }

    /// PU-16: the parts of a play-all count though their numbers stand.
    #[test]
    fn a_dvds_play_all_beside_numbers_that_stand_is_suggested_as_not_wanted() {
        let disc = play_all_dvd("1:28:00", "0:22:00");
        let mut ripped = vec![(0, suggestion(Some(1), vec![5]), true)];
        ripped.extend((1..=4).map(|number| (number, suggestion(Some(1), vec![number]), false)));
        let record = held(&disc, plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S1_D1")));
        let doc = sheet(&record, &disc, &Given { tmdb: Some(show_record(1)), ..Given::default() });
        assert_eq!(lines(&doc), vec![vec![], vec![1], vec![2], vec![3], vec![4]]);
        let line = doc.titles[0].episode.clone().unwrap();
        assert_eq!(line.left_out, Some(tv::LeftOut::PlayAll));
    }

    // ---- The facts beside the sentences (the review page's answers, task 4) ----

    /// The facts of the episodes point that are no reason.
    fn exact_facts(doc: &ReviewDoc) -> Vec<Fact> {
        let point = doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the titles point");
        point.facts.iter().filter(|fact| !matches!(fact, Fact::Reason { .. })).cloned().collect()
    }

    /// Titles that were not copied, with the kind the disc was copied as.
    #[test]
    fn titles_that_were_not_copied_are_counted_with_the_kind_of_the_plan() {
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3), (3, "2:10:00", 4)]);
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let doc = sheet(&three_ripped_as_episodes(&disc), &disc, &Given { with, tmdb: None, ..Given::default() });
        assert_eq!(exact_facts(&doc), [Fact::NotCopied { count: 1, kind: Kind::Tv }]);

        let disc = bluray(&[(0, "1:28:00", 1), (1, "0:44:00", 2), (2, "0:44:00", 3), (3, "0:44:00", 4)]);
        let feature = PlannedRole::Feature { edition: None, theatrical: true };
        let record = held(&disc, plan(&disc, Kind::Movie, &[(0, feature, false)], None));
        let with = ReviewWith { identity: Some(show_identity()), season: Some(1), ..ReviewWith::default() };
        let doc = sheet(&record, &disc, &Given { with, ..Given::default() });
        assert_eq!(exact_facts(&doc), [Fact::NotCopied { count: 3, kind: Kind::Movie }]);
    }

    /// The titles that the sheet counts above its rows, as special features and as play-alls.
    #[test]
    fn the_titles_a_sheet_would_leave_out_are_named() {
        let (disc, record, given) = held_pictured(&feature_and_three_episodes());
        let doc = sheet(&record, &disc, &given);
        let special = doc.titles.iter().find(|title| title.scan_title == 7).unwrap().key.clone();
        assert_eq!(exact_facts(&doc), [Fact::LeftOut { titles: vec![special], plays_all: vec![] }]);
        // While extras are kept it is suggested as one, so it is not left out.
        assert_eq!(exact_facts(&sheet(&record, &disc, &keeping_extras(given))), []);
        let doc = play_all_filed_as_a_film("1:28:00", "0:22:00");
        let plays_all = vec![doc.titles[0].key.clone()];
        let not_copied = Fact::NotCopied { count: 4, kind: Kind::Movie };
        assert_eq!(exact_facts(&doc), [not_copied, Fact::LeftOut { titles: vec![], plays_all }]);
    }

    /// A misnumbered title with what TheDiscDB and TMDb say of it, and which of the numbers proposed are taken.
    #[test]
    fn a_misnumbered_title_is_named_with_the_numbers_that_are_taken() {
        let (disc, record, given) =
            wrongly_numbered(&[(&[1], "Seven Quiet Kettles", Some(&[11])), (&[12], "Marmalade Station", None)]);
        let held = record.titles[0].decision.as_ref().unwrap().misnumbered.clone().unwrap();
        let title = record.titles[0].key.clone();
        let free = Fact::Misnumbered { title: title.clone(), held: held.clone(), taken: vec![] };
        assert_eq!(exact_facts(&sheet(&record, &disc, &given)), [free]);
        let taken = Given { sessions: vec![session(1, OTHER, 11..=12)], ..given };
        let fact = Fact::Misnumbered { title, held, taken: vec![11] };
        assert_eq!(exact_facts(&sheet(&record, &disc, &taken)), [fact]);
    }

    /// PU-16: a play-all longer than an episode can be has an empty line, and no reason.
    #[test]
    fn a_dvds_play_all_over_two_hours_ripped_as_a_film_has_an_empty_line() {
        let line = play_all_filed_as_a_film("2:56:00", "0:44:00").titles[0].episode.clone().unwrap();
        assert_eq!((line.episodes, line.suggested, line.left_out), (vec![], false, None));
    }

    #[test]
    fn a_tv_job_with_no_shows_folder_has_no_file_names_and_says_why() {
        let (disc, record) = three();
        let doc = sheet(&record, &disc, &Given { settings: Settings::default(), ..Given::default() });
        let show = doc.show.as_ref().unwrap();
        assert_eq!(show.naming, None);
        assert!(doc.titles.iter().all(|title| title.episode.as_ref().unwrap().file.is_none()));
        let text = render(&doc);
        let why = "\n   Nothing was filed: no Shows folder is set.\n   Set tv_root, then answer this review.\n";
        assert!(text.contains(why), "{text}");
        assert!(!text.contains("Files as:"), "{text}");
    }

    /// Design part 8.6: a show's job whose numbers all stand is held again only because no Shows folder is set. No
    /// reason raises the episodes point, yet the sheet shows it, with sentence 28. Setting the folder is not an answer
    /// on the sheet, so the point takes no answer and the head line counts it as open and not answerable yet (fix
    /// round 1, item 2).
    #[test]
    fn a_held_show_with_no_shows_folder_shows_its_episodes_point() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(3), vec![number + 1]), false)).collect();
        let record = held(&disc, plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D2")));
        let doc = sheet(&record, &disc, &Given { settings: Settings::default(), ..Given::default() });
        let point = doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the episodes point");
        assert!(point.reasons.is_empty(), "{point:?}");
        assert!(point.sentence.ends_with(NO_SHOWS_FOLDER), "{}", point.sentence);
        assert!(!point.answerable, "{point:?}");
        let text = render(&doc);
        let head = text.lines().next().unwrap();
        assert!(head.ends_with("A TV disc. One point is open and cannot be answered yet."), "{text}");
        let with_shows_folder = sheet(&record, &disc, &Given::default());
        let points = &with_shows_folder.points;
        assert!(points.iter().all(|point| point.kind != PointKind::Titles), "{points:?}");
        let head = render(&with_shows_folder).lines().next().unwrap().to_string();
        assert!(head.ends_with("A TV disc. Nothing is open."), "{head}");
        // Fix round 2 (a): with `all` the point open only for the missing folder is still not answerable yet.
        let all = sheet(&record, &disc, &Given { settings: Settings::default(), all: true, ..Given::default() });
        let point = all.points.iter().find(|point| point.kind == PointKind::Titles).expect("the episodes point");
        assert!(!point.answerable, "{point:?}");
        let head = render(&all).lines().next().unwrap().to_string();
        assert!(head.ends_with("A TV disc. One point is open and cannot be answered yet."), "{head}");
        // (b): with the folder set, a titles point shown only because of `all` is not open.
        let all = sheet(&record, &disc, &Given { all: true, ..Given::default() });
        let point = all.points.iter().find(|point| point.kind == PointKind::Titles).expect("the episodes point");
        assert!(point.answerable && point.reasons.is_empty(), "{point:?}");
        let head = render(&all).lines().next().unwrap().to_string();
        assert!(head.ends_with("A TV disc. Nothing is open."), "{head}");
        // (b), (c): a show not in hand gives no naming, yet with the folder set the `all` point is not open.
        let elsewhere = TmdbIdentity { kind: TmdbKind::Tv, id: 900499 };
        let with = ReviewWith { identity: Some(elsewhere), season: Some(3), ..ReviewWith::default() };
        let other = Given { all: true, tmdb: None, with, ..Given::default() };
        let all = sheet(&record, &disc, &other);
        assert_eq!(all.show.as_ref().and_then(|show| show.naming.as_ref()), None);
        let head = render(&all).lines().next().unwrap().to_string();
        assert!(head.ends_with("Nothing is open."), "{head}");
    }

    #[test]
    fn the_identity_point_of_a_tv_job_can_be_answered() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..2).map(|number| (number, suggestion(Some(1), vec![number + 1]), false)).collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, None);
        planned.identity.review = None;
        let record = held(&disc, planned);
        let doc = sheet(&record, &disc, &Given { all: true, tmdb: Some(show_record(1)), ..Given::default() });
        let identity = doc.points.iter().find(|point| point.kind == PointKind::Identity).unwrap();
        assert!(identity.answerable, "{identity:?}");
        // The numbers of a mapped disc stand, and its sheet says it is known.
        assert!(doc.titles.iter().all(|title| !title.episode.as_ref().unwrap().suggested));
        assert!(render(&doc).starts_with("Held since 14 Dec. A TV disc. "), "{}", render(&doc));
    }

    #[test]
    fn the_file_of_a_line_is_naming_tv_paths() {
        let (disc, record, given) = example();
        let doc = sheet(&record, &disc, &given);
        let show = doc.show.as_ref().unwrap();
        let first = r"M:\Shows\Made Up (2005) {tmdb-900401}\Season 03\Made Up (2005) - S03E12-E13.mkv";
        assert_eq!(episode_path(show, Some(3), &[12, 13]).as_deref(), Some(first));
        assert_eq!(episode_path(show, None, &[12]), None);
        assert_eq!(episode_path(show, Some(3), &[]), None);
        // Another season's episode carries no name: the sheet holds only its own season's list.
        let other = r"M:\Shows\Made Up (2005) {tmdb-900401}\Season 02\Made Up (2005) - S02E05.mkv";
        assert_eq!(episode_path(show, Some(2), &[5]).as_deref(), Some(other));
    }

    /// LF-R9, LF-R10: the files of a show that is filed in a folder that is there already are in that folder and in its
    /// own season folder, else in `Season NN` there. Until the folder is answered they are in the namer's own.
    #[test]
    fn the_files_of_a_show_are_in_the_folder_that_is_used() {
        let (disc, record) = three();
        let folder = WorkFolder {
            format: WORK_FOLDER_FORMAT.to_string(),
            identity: show_identity(),
            using: Some("Made Up".to_string()),
            how: Some(FolderHow::Answer),
            found: vec![FoundFolder { name: "Made Up".to_string(), used_for: None }],
            gone: None,
            open: false,
            seasons: BTreeMap::from([(3, "season 3".to_string())]),
        };
        let with = |folder: WorkFolder| sheet(&record, &disc, &Given { folder: Some(folder), ..Given::default() });
        let doc = with(folder.clone());
        let file = |name: &str| format!(r"M:\Shows\Made Up\season 3\Made Up (2005) - {name}.mkv");
        assert_eq!(doc.titles[0].episode.as_ref().unwrap().file, Some(file("S03E01 - Made Up 1")));
        let text = render(&doc);
        assert!(text.contains(r"Files as: M:\Shows\Made Up\season 3\"), "{text}");
        assert!(!text.contains("{tmdb-900401}\\"), "{text}");
        let show = doc.show.as_ref().unwrap();
        assert_eq!(episode_path(show, Some(3), &[12, 13]), Some(file("S03E12-E13")));
        let other = r"M:\Shows\Made Up\Season 02\Made Up (2005) - S02E05.mkv";
        assert_eq!(episode_path(show, Some(2), &[5]).as_deref(), Some(other));
        // The document reads back as it was, and one without the folder has no key for it.
        let saved = serde_json::to_value(&doc).unwrap();
        assert_eq!(serde_json::from_value::<ReviewDoc>(saved).unwrap(), doc);
        let plain = serde_json::to_value(sheet(&record, &disc, &Given::default())).unwrap();
        let keys: Vec<&String> = plain["show"]["naming"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["root", "title", "year", "tmdb", "jellyfin10_compat"]);
        // The question is open, or the folder is another show's.
        let open = WorkFolder { using: None, how: None, open: true, seasons: BTreeMap::new(), ..folder.clone() };
        let others = WorkFolder { identity: TmdbIdentity { kind: TmdbKind::Tv, id: 900402 }, ..folder };
        for elsewhere in [open.clone(), others] {
            let line = with(elsewhere).titles[0].episode.clone().unwrap();
            assert_eq!(line.file, Some(shows_path("S03E01 - Made Up 1")));
        }
        // The question stands between the show and its episodes, and names the show's own folder as the new one.
        let asked = with(open);
        let kinds: Vec<PointKind> = asked.points.iter().map(|point| point.kind).collect();
        let folder = kinds.iter().position(|kind| *kind == PointKind::Folder);
        assert_eq!(folder.map(|at| at + 1), kinds.iter().position(|kind| *kind == PointKind::Titles), "{kinds:?}");
        let rows = "\n   1  Made Up\n   new  a new folder, Made Up (2005) {tmdb-900401}\n\n   As it stands: not \
                    answered.\n";
        assert!(render(&asked).contains(rows), "{}", render(&asked));
    }

    /// A sheet for another show than the job's own names the files as that show's, in the folder that was found for it.
    #[test]
    fn a_sheet_for_another_show_names_the_folder_found_for_it() {
        let (disc, record) = three();
        let other = TmdbIdentity { kind: TmdbKind::Tv, id: 900402 };
        let folder = WorkFolder {
            format: WORK_FOLDER_FORMAT.to_string(),
            identity: other,
            using: Some("Another".to_string()),
            how: Some(FolderHow::Remembered),
            found: vec![FoundFolder { name: "Another".to_string(), used_for: None }],
            gone: None,
            open: false,
            seasons: BTreeMap::new(),
        };
        let doc = sheet(&record, &disc, &Given {
            with: ReviewWith { identity: Some(other), ..ReviewWith::default() },
            tmdb: Some(TmdbRecord { identity: other, title: "Made Up Too".to_string(), ..show_record(3) }),
            folder: Some(folder),
            all: true,
            ..Given::default()
        });
        let text = render(&doc);
        assert!(text.contains("\n   Found for this show: the folder Another.\n"), "{text}");
        let first = r"M:\Shows\Another\Season 03\Made Up Too (2005) - S03E01 - Made Up 1.mkv";
        assert!(text.contains(&format!("\nFiles as: {first}  and 2 more\n")), "{text}");
    }

    /// LF-R6, LF-R11: a show held at filing has decisions whose path is in the folder that is gone, or in its season
    /// folder. Their lines show the namer's own path, as the lines without a decision do; Decide's own path stays.
    #[test]
    fn the_files_of_a_show_are_not_in_a_folder_that_is_gone() {
        let own = "Made Up (2005) {tmdb-900401}";
        let (disc, mut record) = three();
        for planned in &mut record.plan.as_mut().unwrap().titles {
            planned.suggested = false;
        }
        let path_of = |number: u32, folder: &str, season: &str| {
            let mut decision = decided(&disc, number, &format!("X:/decided/{number}.mkv"));
            let components = [folder, season, "Made Up.mkv"].map(str::to_string).to_vec();
            decision.path.as_mut().unwrap().components = components;
            Some(decision)
        };
        record.titles[2].decision = path_of(2, own, "Season 03");
        for gone in ["Made Up", own] {
            record.titles[0].decision = path_of(0, gone, "season 3");
            let folder = WorkFolder {
                format: WORK_FOLDER_FORMAT.to_string(),
                identity: show_identity(),
                using: None,
                how: None,
                found: vec![],
                gone: Some(gone.to_string()),
                open: true,
                seasons: BTreeMap::new(),
            };
            let doc = sheet(&record, &disc, &Given { folder: Some(folder), ..Given::default() });
            let files: Vec<Option<String>> =
                doc.titles.iter().map(|title| title.episode.as_ref().unwrap().file.clone()).collect();
            let decides = Some("X:/decided/2.mkv".to_string());
            let named = |file: &str| Some(shows_path(file));
            assert_eq!(files, [named("S03E01 - Made Up 1"), named("S03E02 - Made Up 2"), decides.clone()], "{gone}");
            let finals: Vec<Option<String>> = doc.titles.iter().map(|title| title.final_path.clone()).collect();
            assert_eq!(finals, [None, None, decides], "{gone}");
        }
    }

    /// A decision for scan title `number` of `disc` whose final path is `path`, with no track.
    fn decided(disc: &Disc, number: u32, path: &str) -> FileDecision {
        let audio = AudioDecision {
            kept: vec![],
            dropped: vec![],
            reference: None,
            verdict_reference: None,
            notes: vec![],
            reviews: vec![],
            confidence: 1.0,
            description_alignment: None,
            menu: Vec::new(),
            in_doubt: Vec::new(),
            remembered_by: Vec::new(),
            doubted_by_menu: false,
        };
        let subtitles = SubtitleDecision {
            kept: vec![],
            dropped: vec![],
            set_aside: vec![],
            full: vec![],
            groups: vec![],
            dialogue_group: None,
            dialogue_pick: None,
            pairs: vec![],
            case: SubtitleCase::NoEnglish,
            confidence: 1.0,
            notes: vec![],
            reviews: vec![],
            in_doubt: Vec::new(),
            remembered_by: Vec::new(),
            called_commentary: Vec::new(),
        };
        FileDecision {
            title_key: key(disc, number),
            audio,
            subtitles,
            layout: Layout { tracks: vec![], chapters_kept: true },
            resolution: Some("1080p".to_string()),
            edition: None,
            path: Some(NamedPath { root: "X:/decided".to_string(), components: vec![], path: path.to_string() }),
            copy: None,
            unlisted: None,
            misnumbered: None,
            off_length: None,
            short: None,
            missing: Vec::new(),
            confidences: Confidences { identity: 1.0, title: 1.0, track: 1.0 },
            reviews: vec![],
            notes: vec![],
            read_errors: vec![],
            disposition: Disposition::NeedsReview,
        }
    }

    /// Season 3's path of `file` under the example show's folder.
    fn shows_path(file: &str) -> String {
        format!(r"M:\Shows\Made Up (2005) {{tmdb-900401}}\Season 03\Made Up (2005) - {file}.mkv")
    }

    /// Fix round 1, finding 1: a title the plan does not want gets no number, the others take theirs as if it were
    /// absent, its row reads `not wanted` (sentence 11), and it opens no point.
    #[test]
    fn a_title_not_wanted_is_not_suggested_a_number_and_opens_nothing() {
        let (disc, mut record) = three();
        record.plan.as_mut().unwrap().titles[1].role = PlannedRole::NotWanted;
        record.plan.as_mut().unwrap().titles[1].suggested = false;
        let doc = sheet(&record, &disc, &Given::default());
        assert_eq!(lines(&doc), vec![vec![1], vec![], vec![2]]);
        let show = doc.show.as_ref().unwrap();
        assert_eq!(episode_row(&doc.titles[1], show), "title 1   22:00   not wanted");
        let item = &doc.titles[1].items[0];
        assert_eq!((item.kind, item.stands.as_str()), (ItemKind::Episode, "not_wanted"));
        assert!(!waits_for_an_answer(item));
        let text = render(&doc);
        assert!(text.contains("\n   title 1   22:00   not wanted\n"), "{text}");
        // With the other two titles' numbers standing and no reason, nothing opens the episodes point.
        let plan = record.plan.as_mut().unwrap();
        plan.reviews = vec![];
        plan.identity.review = None;
        for at in [0, 2] {
            plan.titles[at].suggested = false;
        }
        let doc = sheet(&record, &disc, &Given::default());
        assert!(doc.points.iter().all(|point| point.kind != PointKind::Titles), "{:?}", doc.points);
        assert_eq!(lines(&doc), vec![vec![1], vec![], vec![3]]);
    }

    /// T43-E17: the file of numbers that stand is what approving files: the decision's path, else the path named with
    /// the plan's own episode name first; a suggestion's is `episode_path`'s.
    #[test]
    fn a_standing_line_shows_the_file_approving_files() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3)]);
        let own = PlannedRole::Episode(Episode { season: Some(3), episodes: vec![2], name: Some("Own Name".into()) });
        let ripped =
            vec![(0, suggestion(Some(3), vec![1]), false), (1, own, false), (2, suggestion(Some(3), vec![3]), false)];
        let mut record = held(&disc, plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D2")));
        record.titles[0].decision = Some(decided(&disc, 0, "X:/decided/first.mkv"));
        let files = |doc: &ReviewDoc| -> Vec<Option<String>> {
            doc.titles.iter().map(|title| title.episode.as_ref().unwrap().file.clone()).collect()
        };
        // The decision's path; the plan's own name; TMDb's name of a single episode.
        let expected = vec![
            Some("X:/decided/first.mkv".to_string()),
            Some(shows_path("S03E02 - Own Name")),
            Some(shows_path("S03E03 - Made Up 3")),
        ];
        assert_eq!(files(&sheet(&record, &disc, &Given::default())), expected);
        // A sheet built for the plan's own identity, named with the request, is the same.
        let with = ReviewWith { identity: Some(show_identity()), ..ReviewWith::default() };
        assert_eq!(files(&sheet(&record, &disc, &Given { with, ..Given::default() })), expected);
        // On a sheet built for another show the decision's path and the plan's name are not that show's: the file
        // is `episode_path`'s, here none, as the other show's naming is not in hand.
        let other = TmdbIdentity { kind: TmdbKind::Tv, id: 900402 };
        let with = ReviewWith { identity: Some(other), ..ReviewWith::default() };
        assert_eq!(files(&sheet(&record, &disc, &Given { with, ..Given::default() })), vec![None, None, None]);
        // A suggested line with a decision is `episode_path`'s, not the decision's.
        let (disc, mut record) = three();
        record.titles[0].decision = Some(decided(&disc, 0, "X:/decided/first.mkv"));
        let doc = sheet(&record, &disc, &Given::default());
        assert_eq!(files(&doc)[0], Some(shows_path("S03E01 - Made Up 1")));
    }

    /// T43-E18: with jellyfin10_compat on and a TMDb ID that reads as a year, the show's folder carries the TVDB ID
    /// from TMDb's record, as filing's does.
    #[test]
    fn a_year_like_show_id_takes_the_tvdb_tag_as_filing_does() {
        let (disc, mut record) = three();
        let year_like = TmdbIdentity { kind: TmdbKind::Tv, id: 1999 };
        record.plan.as_mut().unwrap().identity.tmdb = Some(year_like);
        let mut tmdb = show_record(3);
        tmdb.identity = year_like;
        tmdb.tvdb_id = Some(81189);
        let root = Some(r"M:\Shows".to_string());
        let settings = Settings { tv_root: root, jellyfin10_compat: true, ..Settings::default() };
        let given = Given { tmdb: Some(tmdb.clone()), settings: settings.clone(), ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(doc.show.as_ref().unwrap().naming.as_ref().unwrap().tvdb, Some(81189));
        let file = doc.titles[0].episode.as_ref().unwrap().file.clone().unwrap();
        let (filed, _) = tv_path(r"M:\Shows", &tmdb.work(), 3, &[1], Some("Made Up 1"), None, &settings);
        assert_eq!(file, filed.path);
        assert!(file.contains(" [tvdbid-81189]"), "{file}");
    }

    /// A session that holds numbers past TMDb's list: the suggestions go on from its next free number, no line has a
    /// mark where TMDb lists no such episode, and nothing panics.
    #[test]
    fn a_session_past_tmdbs_list_suggests_on_with_no_mark() {
        let (disc, record) = three();
        let given = Given { sessions: vec![session(3, OTHER, 1..=23)], ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(lines(&doc), vec![vec![24], vec![25], vec![26]]);
        assert!(doc.titles.iter().all(|title| title.episode.as_ref().unwrap().fits.is_none()));
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.start, show.after), (24, Some(23)));
        assert_eq!(episode_row(&doc.titles[0], show), "title 0   22:00   episode 24");
    }

    /// A two-episode title at the end of TMDb's list takes its last two episodes, and fits their running times.
    #[test]
    fn a_two_episode_title_at_the_end_of_tmdbs_list() {
        let disc = bluray(&[(0, "0:44:00", 1)]);
        let ripped = vec![(0, suggestion(Some(3), vec![1]), true)];
        let record = held(&disc, plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D2")));
        let given = Given { sessions: vec![session(3, OTHER, 1..=20)], ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(lines(&doc), vec![vec![21, 22]]);
        let line = doc.titles[0].episode.as_ref().unwrap();
        assert_eq!(line.fits, Some(true));
        let show = doc.show.as_ref().unwrap();
        let row = episode_row(&doc.titles[0], show);
        assert_eq!(row, "title 0   44:00   episodes 21-22   \"Made Up 21\" / \"Made Up 22\"   TMDb 22 + 22 min");
    }

    // ---- A later disc with no earlier one known (PU-15) ----

    /// A job of a disc named `name`: three titles of 44:10, 0 to 2, in playlist order, planned as episodes of season 1
    /// with no numbers; and what its sheet is built with, TMDb's season 1.
    pub(crate) fn numberless(name: &str) -> (Disc, JobRecord, Given) {
        let disc = bluray(&[(0, "0:44:10", 1), (1, "0:44:10", 2), (2, "0:44:10", 3)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(1), vec![]), true)).collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, Some(name));
        planned.reviews = vec![ReviewReason::TvUnmapped];
        let record = held(&disc, planned);
        let mut tmdb = show_record(1);
        tmdb.seasons[0].episodes.iter_mut().for_each(|episode| episode.runtime = Some(44));
        (disc, record, Given { tmdb: Some(tmdb), ..Given::default() })
    }

    /// What the sheet asks or was told of the first episode, and each line's episodes.
    fn first_and_lines(doc: &ReviewDoc) -> (Option<FirstEpisode>, Vec<Vec<u32>>) {
        (doc.show.as_ref().unwrap().first, lines(doc))
    }

    /// The question of a sheet whose first episode is not known.
    const FIRST_QUESTION: &str = "First episode on this disc?";

    #[test]
    fn the_sheet_of_disc_3_alone_asks_for_the_first_episode() {
        let (disc, record, given) = numberless("MADE_UP_S1_D3");
        let doc = sheet(&record, &disc, &given);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.first, show.start, show.after), (Some(FirstEpisode::Ask(3)), 1, None));
        for title in &doc.titles {
            let line = title.episode.as_ref().unwrap();
            let shown = (line.suggested, line.episodes.as_slice(), line.left_out, line.fits, line.file.as_deref());
            assert_eq!(shown, (true, &[][..], None, None, None));
            assert_eq!(title.items[0].stands, "");
        }
        let text = render(&doc);
        let expected = r#"Episodes: 3 titles are long enough to be episodes.
   The disc's name says season 1.
   The disc's name says disc 3, and no earlier disc of this season is known.
   The titles are listed in the order of the disc's playlists.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 1]
   First episode on this disc?  Type its number.
   title 0   44:10   ?
   title 1   44:10   ?
   title 2   44:10   ?
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted"#;
        assert_eq!(episodes_point(&text).trim_end(), expected, "\n{text}");
        assert!(!text.contains("Files as:"), "{text}");
        assert_eq!(episode_row(&doc.titles[0], show), "title 0   44:10   ?");
    }

    /// The titles that look like special features are still left out by their picture, and counted. A title that is not
    /// long enough to be an episode is asked no number.
    #[test]
    fn a_sheet_that_asks_for_the_first_episode_still_leaves_the_feature_out() {
        let looks = [
            (7, "0:35:00", 1, VIDEO, "1000000000"),
            (1, "0:42:00", 2, VIDEO_UHD, "1000000000"),
            (2, "0:33:20", 3, VIDEO_UHD, "1000000000"),
            (8, "0:05:00", 4, VIDEO_UHD, "1000000000"),
        ];
        let (disc, mut record, given) = held_pictured(&looks);
        record.plan.as_mut().unwrap().evidence.name = disc_name(None, Some("MADE_UP_S1_D2"));
        let doc = sheet(&record, &disc, &given);
        assert_eq!(first_and_lines(&doc), (Some(FirstEpisode::Ask(2)), vec![vec![]; 4]));
        let text = render(&doc);
        let expected = r#"   The disc's name says disc 2, and no earlier disc of this season is known.
   The titles are listed in the order of the disc's playlists.
   1 title looks like a special feature and is suggested as not wanted.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 1]
   First episode on this disc?  Type its number.
"#;
        assert!(text.contains(expected), "{text}");
        let feature = "title 7   35:00   not wanted?     smaller picture than the other titles";
        let others = ["title 1   42:00   ?", "title 2   33:20   ?", "title 8   5:00    no suggestion"];
        assert_eq!(title_rows(&text)[0], feature);
        assert_eq!(title_rows(&text)[1..], others);
    }

    /// The scan titles of the episodes point's items, in the items' order.
    fn items_order(doc: &ReviewDoc) -> Vec<u32> {
        let point = doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the episodes point");
        let of = |id: &String| doc.titles.iter().find(|title| title.items.iter().any(|item| &item.id == id));
        point.items.iter().map(|id| of(id).expect("the item's title").scan_title).collect()
    }

    /// The rows of the titles on the sheet `text`.
    fn title_rows(text: &str) -> Vec<&str> {
        text.lines().filter(|line| line.starts_with("   title ")).map(str::trim).collect()
    }

    /// Beside the question for the first episode the titles that want a number are listed in the order the numbers will
    /// follow, before the title with no suggestion. With no running times from TMDb the first of them takes the number
    /// given.
    #[test]
    fn the_titles_that_want_a_number_are_listed_in_the_order_of_the_numbers() {
        let disc = bluray(&[(0, "0:05:00", 804), (1, "0:44:10", 803), (2, "0:44:10", 801), (3, "0:44:10", 802)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..4).map(|number| (number, suggestion(Some(1), vec![]), true)).collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S1_D3"));
        planned.reviews = vec![ReviewReason::TvUnmapped];
        let record = held(&disc, planned);
        let given = Given { tmdb: None, ..Given::default() };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(first_and_lines(&doc).0, Some(FirstEpisode::Ask(3)));
        assert_eq!(items_order(&doc), [2, 3, 1, 0]);
        let text = render(&doc);
        let rows = ["title 2   44:10   ?", "title 3   44:10   ?", "title 1   44:10   ?"];
        assert_eq!(title_rows(&text)[..3], rows, "{text}");
        assert_eq!(title_rows(&text)[3], "title 0   5:00    no suggestion");
        // The first episode given goes to the title listed first.
        let with = ReviewWith { first: Some(9), ..ReviewWith::default() };
        let numbered = sheet(&record, &disc, &Given { with, tmdb: None, ..Given::default() });
        assert_eq!(suggested(&numbered), vec![(1, vec![11]), (2, vec![9]), (3, vec![10])]);
        assert_eq!(items_order(&numbered), items_order(&doc));
        // On a DVD the numbers follow MakeMKV's titles, and so do the lines.
        let disc = Disc { is_dvd: true, ..disc };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(items_order(&doc), [1, 2, 3, 0]);
        let said = "   The disc's name says disc 3, and no earlier disc of this season is known.\n   The titles are \
                    listed in MakeMKV's title order.\n";
        assert!(render(&doc).contains(said), "{}", render(&doc));
    }

    /// The other lines keep their places: a title that looks like a special feature first, then one whose number
    /// stands, both before the titles that want a number.
    #[test]
    fn the_titles_that_want_a_number_come_after_the_ones_that_have_one() {
        let looks = [
            (0, "0:05:00", 805, VIDEO_UHD, "1000000000"),
            (1, "0:42:00", 803, VIDEO_UHD, "1000000000"),
            (2, "0:42:00", 801, VIDEO_UHD, "1000000000"),
            (4, "0:42:00", 802, VIDEO_UHD, "1000000000"),
            (7, "0:35:00", 804, VIDEO, "1000000000"),
        ];
        let (disc, mut record, given) = held_pictured(&looks);
        let planned = record.plan.as_mut().unwrap();
        planned.evidence.name = disc_name(None, Some("MADE_UP_S1_D2"));
        let stands = planned.titles.iter_mut().find(|title| title.title == 4).unwrap();
        (stands.role, stands.suggested) = (suggestion(Some(1), vec![8]), false);
        let doc = sheet(&record, &disc, &given);
        assert_eq!(first_and_lines(&doc).0, Some(FirstEpisode::Ask(2)));
        assert_eq!(items_order(&doc), [7, 4, 2, 1, 0]);
    }

    #[test]
    fn a_first_episode_given_starts_the_numbers_there() {
        let (disc, record, given) = numberless("MADE_UP_S1_D3");
        let nine = || ReviewWith { first: Some(9), ..ReviewWith::default() };
        let start = "   The suggestions follow the order of the disc's playlists\n   and start at episode 9, the first \
                     on this disc as you said.\n";
        // Also when an earlier disc of the season is known.
        for sessions in [vec![], vec![session(1, OTHER, 1..=3)]] {
            let given = Given { with: nine(), sessions, tmdb: given.tmdb.clone(), ..Given::default() };
            let doc = sheet(&record, &disc, &given);
            assert_eq!(first_and_lines(&doc), (Some(FirstEpisode::Given), vec![vec![9], vec![10], vec![11]]));
            assert_eq!(doc.show.as_ref().unwrap().start, 9);
            let text = render(&doc);
            assert!(text.contains(start), "{text}");
            assert!(!text.contains(FIRST_QUESTION), "{text}");
        }
    }

    /// A disc put in after a later one: the episodes that one holds say nothing of where this one starts.
    #[test]
    fn a_later_disc_is_asked_for_its_first_episode_when_no_disc_holds_episode_1() {
        let sheet_of = |name: &str, first: Option<u32>| {
            let (disc, record, given) = numberless(name);
            let with = ReviewWith { first, ..ReviewWith::default() };
            sheet(&record, &disc, &Given { with, sessions: vec![session(1, OTHER, 4..=6)], ..given })
        };
        let doc = sheet_of("MADE_UP_S1_D3", None);
        assert_eq!(first_and_lines(&doc), (Some(FirstEpisode::Ask(3)), vec![vec![]; 3]));
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.start, show.after), (1, Some(6)));
        let text = render(&doc);
        let expected = r#"   The disc's name says season 1.
   The disc's name says disc 3, and no disc with episode 1 is known. The last episode taken by another disc is 6.
   The titles are listed in the order of the disc's playlists.
"#;
        assert!(text.contains(expected), "{text}");
        assert!(text.contains(FIRST_QUESTION) && !text.contains("start after"), "{text}");
        assert_eq!(first_and_lines(&sheet_of("MADE_UP_S1_D1", None)), (None, vec![vec![1], vec![2], vec![3]]));
        let given = (Some(FirstEpisode::Given), vec![vec![7], vec![8], vec![9]]);
        assert_eq!(first_and_lines(&sheet_of("MADE_UP_S1_D3", Some(7))), given);
    }

    /// A disc that is asked nothing can start before an episode another disc holds. The sheet then does not say that it
    /// starts after that one.
    #[test]
    fn a_disc_that_starts_before_a_taken_episode_says_so() {
        let mut around = session(1, OTHER, 1..=3);
        around.assigned.extend(session(1, "FP-THIRD", 7..=9).assigned);
        let cases = [
            ("MADE_UP_S1_D1", session(1, OTHER, 4..=6), 1, [1, 2, 3]),
            ("MADE_UP_S1_D2", around, 4, [4, 5, 6]),
        ];
        for (name, held, start, numbers) in cases {
            let (disc, record, given) = numberless(name);
            let doc = sheet(&record, &disc, &Given { sessions: vec![held], ..given });
            assert_eq!(first_and_lines(&doc), (None, numbers.map(|number| vec![number]).to_vec()), "{name}");
            assert_eq!(doc.show.as_ref().unwrap().start, start, "{name}");
            let text = render(&doc);
            let said = format!(
                "   The suggestions follow the order of the disc's playlists\n   and start at episode {start}, the \
                 first one that no other disc holds.\n"
            );
            assert!(text.contains(&said), "{text}");
            assert!(!text.contains("start after"), "{text}");
        }
    }

    /// The numbers skip an episode another disc holds, so the sheet says where they start when that is the one given.
    #[test]
    fn a_first_episode_given_that_is_taken_is_said_to_be_taken() {
        let (disc, record, given) = numberless("MADE_UP_S1_D3");
        let with = ReviewWith { first: Some(5), ..ReviewWith::default() };
        let mut doc = sheet(&record, &disc, &Given { with, sessions: vec![session(1, OTHER, 4..=6)], ..given });
        assert_eq!(first_and_lines(&doc), (Some(FirstEpisode::Given), vec![vec![7], vec![8], vec![9]]));
        assert_eq!(doc.show.as_ref().unwrap().start, 5);
        let text = render(&doc);
        let start = "   The suggestions follow the order of the disc's playlists\n   and start at episode 7: \
                     episode 5, the first you said, is taken.\n";
        assert!(text.contains(start), "{text}");
        // With no number suggested the sentence is the one of a first episode that is free.
        doc.titles.iter_mut().for_each(|title| title.episode.as_mut().unwrap().episodes.clear());
        let text = render(&doc);
        assert!(text.contains("   and start at episode 5, the first on this disc as you said.\n"), "{text}");
    }

    /// With no season known, the sheet says nothing of the discs of a season.
    #[test]
    fn a_later_disc_of_an_unknown_season_is_asked_for_its_first_episode() {
        let (disc, mut record, _) = numberless("MADE_UP_D3");
        for planned in &mut record.plan.as_mut().unwrap().titles {
            planned.role = suggestion(None, vec![]);
        }
        for sessions in [vec![session(1, OTHER, 1..=3), session(2, OTHER, 1..=3)], vec![]] {
            let doc = sheet(&record, &disc, &Given { tmdb: None, sessions, ..Given::default() });
            assert_eq!(first_and_lines(&doc), (Some(FirstEpisode::Ask(3)), vec![vec![]; 3]));
            assert_eq!(doc.show.as_ref().unwrap().season, None);
            let text = render(&doc);
            let expected = r#"   The season is not known.
   The disc's name says disc 3, so its first episode is not known.
   The titles are listed in the order of the disc's playlists.
"#;
            assert!(text.contains(expected), "{text}");
            assert!(!text.contains("earlier disc"), "{text}");
        }
    }

    /// TMDb's running times act only once the first episode is given: they can then leave out the title listed first,
    /// and the next one takes the number.
    #[test]
    fn the_title_listed_first_can_be_left_out_once_the_first_episode_is_given() {
        let disc = bluray(&[(0, "0:42:00", 802), (1, "0:25:00", 801), (2, "0:33:20", 803)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(1), vec![]), true)).collect();
        let record = held(&disc, plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S1_D3")));
        let mut tmdb = show_record(1);
        for (episode, minutes) in tmdb.seasons[0].episodes[3..].iter_mut().zip([42, 33, 31]) {
            episode.runtime = Some(minutes);
        }
        let sheet_of = |first: Option<u32>| {
            let with = ReviewWith { first, ..ReviewWith::default() };
            sheet(&record, &disc, &Given { with, tmdb: Some(tmdb.clone()), ..Given::default() })
        };
        let doc = sheet_of(None);
        assert_eq!(first_and_lines(&doc), (Some(FirstEpisode::Ask(3)), vec![vec![]; 3]));
        assert_eq!(items_order(&doc), [1, 0, 2]);
        assert!(doc.titles.iter().all(|title| title.episode.as_ref().unwrap().left_out.is_none()));
        let doc = sheet_of(Some(4));
        assert_eq!(first_and_lines(&doc), (Some(FirstEpisode::Given), vec![vec![4], vec![], vec![5]]));
        assert_eq!(doc.titles[1].episode.as_ref().unwrap().left_out, Some(LeftOut::Lengths));
    }

    #[test]
    fn a_later_disc_whose_numbers_stand_is_asked_nothing() {
        let (disc, mut record, given) = numberless("MADE_UP_S1_D3");
        for (planned, number) in record.plan.as_mut().unwrap().titles.iter_mut().zip(7..) {
            (planned.role, planned.suggested) = (suggestion(Some(1), vec![number]), false);
        }
        let doc = sheet(&record, &disc, &Given { all: true, ..given });
        assert_eq!(first_and_lines(&doc), (None, vec![vec![7], vec![8], vec![9]]));
        let text = render(&doc);
        assert!(!text.contains(FIRST_QUESTION) && !text.contains("says disc 3"), "{text}");
    }

    #[test]
    fn a_later_disc_with_an_earlier_one_known_goes_on_after_it() {
        let (disc, record, given) = numberless("MADE_UP_S1_D3");
        let doc = sheet(&record, &disc, &Given { sessions: vec![session(1, OTHER, 1..=3)], ..given });
        assert_eq!(first_and_lines(&doc), (None, vec![vec![4], vec![5], vec![6]]));
        let text = render(&doc);
        assert!(text.contains("\n   and start after episode 3, the last one taken by the disc before.\n"), "{text}");
        assert!(!text.contains(FIRST_QUESTION), "{text}");
    }

    /// A sheet whose season the request changes is judged by the new season's session.
    #[test]
    fn the_first_episode_is_asked_for_by_the_sheets_own_season() {
        let (disc, record, _) = numberless("MADE_UP_S1_D3");
        let of_season = |season: u32, held: u32| {
            let with = ReviewWith { season: Some(season), ..ReviewWith::default() };
            let sessions = vec![session(held, OTHER, 1..=3)];
            first_and_lines(&sheet(&record, &disc, &Given { with, sessions, tmdb: None, ..Given::default() }))
        };
        assert_eq!(of_season(2, 1), (Some(FirstEpisode::Ask(3)), vec![vec![]; 3]));
        assert_eq!(of_season(2, 2), (None, vec![vec![4], vec![5], vec![6]]));
    }

    /// The disc's own entries in a session, from when it was put in before, make no earlier disc known.
    #[test]
    fn a_later_discs_own_entries_leave_its_first_episode_unknown() {
        let (disc, record, given) = numberless("MADE_UP_S1_D3");
        let doc = sheet(&record, &disc, &Given { sessions: vec![session(1, FINGERPRINT, 7..=9)], ..given });
        assert_eq!(first_and_lines(&doc), (Some(FirstEpisode::Ask(3)), vec![vec![]; 3]));
    }

    /// A disc TheDiscDB maps is not asked for its first episode when a title is held for `episode_misnumbered`: its
    /// sheet is the one of a first disc, also for a title the map gives no number.
    #[test]
    fn a_misnumbered_later_disc_is_asked_nothing() {
        let (disc, mut record, given) = counted_from_the_pilot();
        let unnumbered = &mut record.plan.as_mut().unwrap().titles[2];
        (unnumbered.role, unnumbered.suggested) = (suggestion(Some(1), vec![]), true);
        record.titles[2].decision.as_mut().unwrap().misnumbered = None;
        let mut shown = |name: &str| {
            record.plan.as_mut().unwrap().evidence.name = disc_name(None, Some(name));
            let doc = sheet(&record, &disc, &given);
            assert_eq!(doc.show.as_ref().unwrap().first, None, "{name}");
            shown_lines(&doc)
        };
        let first = shown("MADE_UP_S1_D1");
        assert_eq!(first, vec![(vec![11], true), (vec![1], true), (vec![2], true)]);
        assert_eq!(shown("MADE_UP_S1_D2"), first);
    }

    // ---- A number that does not fit its episode's name (phase 4b, PU-2) ----

    /// Season 1 as TMDb lists it in these tests, each episode of 44 minutes.
    const BY_NAME: [(u32, &str); 14] = [
        (1, "The Train Job"),
        (2, "Bushwhacked"),
        (3, "Our Mrs. Reynolds"),
        (4, "Jaynestown"),
        (5, "Out of Gas"),
        (6, "Shindig"),
        (7, "Safe"),
        (8, "Ariel"),
        (9, "War Stories"),
        (10, "Objects in Space"),
        (11, "Serenity"),
        (12, "Heart of Gold"),
        (13, "Trash"),
        (14, "The Message"),
    ];

    /// The show's record with `season` listed as `BY_NAME`.
    fn by_name(season: u32) -> TmdbRecord {
        let episode = |(number, name): (u32, &str)| TmdbEpisode {
            episode_number: number,
            name: Some(name.to_string()),
            runtime: Some(44),
        };
        let episodes = BY_NAME.into_iter().map(episode).collect();
        let seasons = vec![TmdbSeason { season_number: season, episode_count: Some(14), episodes }];
        TmdbRecord { seasons, ..show_record(season) }
    }

    /// A title TheDiscDB maps to season 1: its numbers and its name there, and the numbers TMDb gives that name when it
    /// is held for `episode_misnumbered`.
    type Mapped<'a> = (&'a [u32], &'a str, Option<&'a [u32]>);

    /// A held job of `titles`, scan titles 0, 1 and so on (keys `t00-00801`, `t01-00802`), 44 minutes an episode, each
    /// decided onto its own path; and what its sheet is built with, `by_name`'s season 1.
    fn wrongly_numbered(titles: &[Mapped]) -> (Disc, JobRecord, Given) {
        let looks: Vec<(u32, &str, u32)> = titles
            .iter()
            .zip(0..)
            .map(|((numbers, _, _), at)| (at, if numbers.len() == 1 { "0:44:00" } else { "1:28:00" }, 801 + at))
            .collect();
        let disc = bluray(&looks);
        let ripped: Vec<(u32, PlannedRole, bool)> = titles
            .iter()
            .zip(0..)
            .map(|((numbers, name, _), at)| {
                let episode = Episode { season: Some(1), episodes: numbers.to_vec(), name: Some(name.to_string()) };
                (at, PlannedRole::Episode(episode), false)
            })
            .collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, None);
        planned.identity.review = None;
        let mut record = held(&disc, planned);
        for ((title, (numbers, name, fitting)), at) in record.titles.iter_mut().zip(titles).zip(0..) {
            let mut decision = decided(&disc, at, &format!("X:/decided/{at}.mkv"));
            decision.misnumbered = fitting.map(|fitting| MisnumberedEpisode {
                season: 1,
                episodes: numbers.to_vec(),
                name: name.to_string(),
                fitting: fitting.to_vec(),
            });
            decision.reviews.extend(fitting.map(|_| ReviewReason::EpisodeMisnumbered));
            title.decision = Some(decision);
        }
        (disc, record, Given { tmdb: Some(by_name(1)), ..Given::default() })
    }

    /// The disc of the plan's example: TheDiscDB counts from the pilot, TMDb lists it as episode 11.
    pub(crate) fn counted_from_the_pilot() -> (Disc, JobRecord, Given) {
        wrongly_numbered(&[
            (&[1], "Serenity", Some(&[11])),
            (&[2], "The Train Job", Some(&[1])),
            (&[3], "Bushwhacked", Some(&[2])),
        ])
    }

    /// Title `at` of `record` numbered in `season` by TheDiscDB, in place of season 1.
    fn number_in_season(record: &mut JobRecord, at: usize, season: u32) {
        let PlannedRole::Episode(episode) = &mut record.plan.as_mut().unwrap().titles[at].role else { unreachable!() };
        episode.season = Some(season);
        if let Some(held) = record.titles[at].decision.as_mut().unwrap().misnumbered.as_mut() {
            held.season = season;
        }
    }

    /// Each line's numbers and whether they are suggested, in the record's order.
    fn shown_lines(doc: &ReviewDoc) -> Vec<(Vec<u32>, bool)> {
        let lines = doc.titles.iter().map(|title| title.episode.as_ref().unwrap());
        lines.map(|line| (line.episodes.clone(), line.suggested)).collect()
    }

    /// The sentence of the sheet's episodes point.
    fn episodes_sentence_of(doc: &ReviewDoc) -> &str {
        &doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the episodes point").sentence
    }

    /// Season 1's path of `file` under the show's folder.
    fn season_1_path(file: &str) -> String {
        format!(r"M:\Shows\Made Up (2005) {{tmdb-900401}}\Season 01\Made Up (2005) - {file}.mkv")
    }

    #[test]
    fn a_misnumbered_title_shows_the_fitting_number_as_a_suggestion() {
        let one = given(&[(0, episodes(1, &[11]))]);
        let every = given(&[(0, episodes(1, &[11])), (1, episodes(1, &[1])), (2, episodes(1, &[2]))]);
        let (disc, record, given) = counted_from_the_pilot();
        let doc = sheet(&record, &disc, &given);
        assert_eq!(shown_lines(&doc), vec![(vec![11], true), (vec![1], true), (vec![2], true)]);
        let files: Vec<Option<String>> =
            doc.titles.iter().map(|title| title.episode.as_ref().unwrap().file.clone()).collect();
        let expected = ["S01E11 - Serenity", "S01E01 - The Train Job", "S01E02 - Bushwhacked"];
        assert_eq!(files, expected.map(|file| Some(season_1_path(file))));
        assert!(doc.titles.iter().all(|title| title.items[0].stands.is_empty()), "{:?}", doc.titles);
        // Nothing stands, so approving as it stands is refused, and so are answers that leave a title out.
        let refused = "job job-1 has titles with no episode number yet. Answer them with: lazymkvctl review job-1";
        assert_eq!(check(&doc, &Overrides::default()), Err(refused.to_string()));
        assert!(check(&doc, &one).is_err());
        assert_eq!(check(&doc, &every), Ok(()));
        // The sheet says that TheDiscDB knows the disc, and nothing of the order of the playlists.
        let text = render(&doc);
        let expected = r#"Held since 14 Dec. A TV disc. One point needs your answer.

1. Episodes: 3 titles are long enough to be episodes.
   TheDiscDB's number for an episode does not fit its name: TMDb gives that name to another episode of the season.
   Filed as it stands, a media server would show the wrong episode.
   t00-00801 (season 1): TheDiscDB says episode 1, but names it "Serenity", and TMDb gives that name to episode 11.
   t01-00802 (season 1): TheDiscDB says episode 2, but names it "The Train Job", and TMDb gives that name to episode 1.
   t02-00803 (season 1): TheDiscDB says episode 3, but names it "Bushwhacked", and TMDb gives that name to episode 2.
   TheDiscDB says season 1.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 1]
   title 1   44:00   episode 1    "The Train Job"   TMDb 44 min
   title 2   44:00   episode 2    "Bushwhacked"     TMDb 44 min
   title 0   44:00   episode 11   "Serenity"        TMDb 44 min
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   n not wanted

Files as: M:\Shows\Made Up (2005) {tmdb-900401}\Season 01\Made Up (2005) - S01E01 - The Train Job.mkv  and 2 more
"#;
        assert_eq!(text, expected, "\n{text}");
        // The job's own show named with the request changes nothing.
        let with = ReviewWith { identity: Some(show_identity()), season: Some(1), ..ReviewWith::default() };
        assert_eq!(shown_lines(&sheet(&record, &disc, &Given { with, ..given })), shown_lines(&doc));
    }

    /// Review Focus 4: a number that stands on the sheet is not proposed for another title.
    #[test]
    fn a_fitting_number_another_title_stands_on_is_not_proposed() {
        let (disc, record, given) =
            wrongly_numbered(&[(&[1], "Bushwhacked", Some(&[2])), (&[2], "Bushwhacked", None)]);
        let doc = sheet(&record, &disc, &given);
        assert_eq!(shown_lines(&doc), vec![(vec![], false), (vec![2], false)]);
        let open = doc.titles[0].episode.as_ref().unwrap();
        assert_eq!((open.season, open.left_out, open.file.as_ref()), (Some(1), None, None));
        assert_eq!((doc.titles[0].items[0].stands.as_str(), doc.titles[1].items[0].stands.as_str()), ("", "2"));
        assert!(check(&doc, &Overrides::default()).is_err());
        let text = render(&doc);
        assert!(text.starts_with("Held since 14 Dec. A TV disc. One point needs your answer.\n"), "{text}");
        assert!(text.contains("\n   title 0   44:00   no suggestion\n"), "{text}");
    }

    #[test]
    fn two_titles_that_fit_one_number_are_both_left_open() {
        let (disc, record, given) = wrongly_numbered(&[
            (&[1], "Serenity", Some(&[11])),
            (&[2], "Serenity", Some(&[11])),
            (&[3], "Bushwhacked", Some(&[2])),
        ]);
        let doc = sheet(&record, &disc, &given);
        assert_eq!(shown_lines(&doc), vec![(vec![], false), (vec![], false), (vec![2], true)]);
    }

    /// A title of two episodes is proposed its numbers in order. One number for both, or two that no answer word
    /// writes (they are no run), is proposed for nobody: Enter would give one episode twice, or nothing.
    #[test]
    fn a_title_of_two_episodes_is_proposed_the_run_its_names_fit() {
        for (name, fitting, shown) in [
            ("Jaynestown / Our Mrs. Reynolds", [4, 3], (vec![3, 4], true)),
            ("Serenity / Serenity", [11, 11], (vec![], false)),
            ("Serenity / Our Mrs. Reynolds", [11, 3], (vec![], false)),
        ] {
            let (disc, record, given) = wrongly_numbered(&[(&[1, 2], name, Some(&fitting))]);
            assert_eq!(shown_lines(&sheet(&record, &disc, &given)), vec![shown], "{name}");
        }
    }

    #[test]
    fn the_sheet_of_another_show_does_not_use_the_fitting_numbers() {
        let (disc, record, given) = counted_from_the_pilot();
        let other = TmdbIdentity { kind: TmdbKind::Tv, id: 900402 };
        let given = Given {
            with: ReviewWith { identity: Some(other), ..ReviewWith::default() },
            tmdb: Some(TmdbRecord { identity: other, ..by_name(1) }),
            ..given
        };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(shown_lines(&doc), vec![(vec![1], false), (vec![2], false), (vec![3], false)]);
        assert!(doc.points.is_empty(), "{:?}", doc.points);
        assert_eq!(check(&doc, &Overrides { identity: Some(other), ..Overrides::default() }), Ok(()));
        // With every point shown, the episodes point has no reason and says nothing of the first show's names.
        let doc = sheet(&record, &disc, &Given { all: true, ..given });
        assert_eq!(episodes_sentence_of(&doc), "Episodes: 3 titles are long enough to be episodes.");
        assert!(doc.points.iter().all(|point| point.reasons.is_empty()), "{:?}", doc.points);
    }

    /// The numbers are of the season TheDiscDB gives, so the sheet of another season proposes none of them. Here the
    /// request names season 2: Enter would file the title in a season the owner has just said it is not of.
    #[test]
    fn the_sheet_of_another_season_proposes_no_fitting_number() {
        let (disc, record, given) = counted_from_the_pilot();
        let with = ReviewWith { season: Some(2), ..ReviewWith::default() };
        let doc = sheet(&record, &disc, &Given { with, tmdb: Some(by_name(2)), ..given });
        assert_eq!(shown_lines(&doc), vec![(vec![], false); 3]);
        assert!(doc.titles.iter().all(|title| title.episode.as_ref().unwrap().season == Some(2)));
        assert!(check(&doc, &Overrides { season: Some(2), ..Overrides::default() }).is_err());
    }

    /// A special comes first in the plan, but the sheet opens on the misnumbered titles' season, so that their numbers
    /// are proposed. The special stands in its own season, and answers that leave it out file it there.
    #[test]
    fn a_special_does_not_take_the_sheet_from_the_misnumbered_titles_season() {
        let named = given(&[(1, episodes(1, &[11])), (2, episodes(1, &[1])), (3, episodes(1, &[2]))]);
        let (disc, mut record, given) = wrongly_numbered(&[
            (&[1], "Making the Show", None),
            (&[1], "Serenity", Some(&[11])),
            (&[2], "The Train Job", Some(&[1])),
            (&[3], "Bushwhacked", Some(&[2])),
        ]);
        number_in_season(&mut record, 0, 0);
        let doc = sheet(&record, &disc, &given);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.season, show.season_from), (Some(1), SeasonFrom::Discdb));
        assert_eq!(shown_lines(&doc), vec![(vec![1], false), (vec![11], true), (vec![1], true), (vec![2], true)]);
        let seasons: Vec<Option<u32>> =
            doc.titles.iter().map(|title| title.episode.as_ref().unwrap().season).collect();
        assert_eq!(seasons, [Some(0), Some(1), Some(1), Some(1)]);
        assert_eq!(doc.titles[0].items[0].stands, "s0e1");
        let text = render(&doc);
        let rows = r#"
   TheDiscDB says season 1.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 1]
   title 0   44:00   season 0 episode 1
   title 2   44:00   episode 1            "The Train Job"   TMDb 44 min
   title 3   44:00   episode 2            "Bushwhacked"     TMDb 44 min
   title 1   44:00   episode 11           "Serenity"        TMDb 44 min
"#;
        assert!(text.contains(rows), "{text}");
        // What Enter on every line sends, and the same answers without the special.
        let special = TitleOverrideEntry { title: 0, role: episodes(0, &[1]) };
        let sent = named_as_shown(&doc, named.clone());
        assert_eq!(sent.titles, [vec![special], named.titles.clone()].concat());
        assert_eq!(check(&doc, &named), Ok(()));
        assert_eq!(check(&doc, &Overrides { season: Some(1), ..sent }), Ok(()));
        // The season is TheDiscDB's also when the owner gave the show.
        record.plan.as_mut().unwrap().identity.step = IdentityStep::Reviewed;
        let show = sheet(&record, &disc, &given).show.unwrap();
        assert_eq!((show.season, show.season_from), (Some(1), SeasonFrom::Discdb));
        // A season the request names wins.
        let with = ReviewWith { season: Some(0), ..ReviewWith::default() };
        let doc = sheet(&record, &disc, &Given { with, ..given });
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.season, show.season_from), (Some(0), SeasonFrom::Answer));
        assert_eq!(shown_lines(&doc), vec![(vec![1], false), (vec![], false), (vec![], false), (vec![], false)]);
    }

    /// Of several seasons the sheet is the first misnumbered title's. Another season's title stays open and empty, its
    /// number takes none from the sheet's, and its line in the point names its season.
    #[test]
    fn misnumbered_titles_of_two_seasons_open_the_sheet_on_the_first_ones() {
        let first = given(&[(1, episodes(2, &[11]))]);
        let both = given(&[(1, episodes(2, &[11])), (2, episodes(3, &[11]))]);
        let (disc, mut record, given) = wrongly_numbered(&[
            (&[13], "Trash", None),
            (&[4], "Serenity", Some(&[11])),
            (&[1], "Another Name", Some(&[11])),
        ]);
        number_in_season(&mut record, 1, 2);
        number_in_season(&mut record, 2, 3);
        let doc = sheet(&record, &disc, &Given { tmdb: Some(by_name(2)), ..given });
        assert_eq!(doc.show.as_ref().unwrap().season, Some(2));
        assert_eq!(shown_lines(&doc), vec![(vec![13], false), (vec![11], true), (vec![], false)]);
        assert_eq!(doc.titles[0].items[0].stands, "s1e13");
        let line = "t02-00803 (season 3): TheDiscDB says episode 1, but names it \"Another Name\", and TMDb gives that \
                    name to episode 11.";
        assert!(episodes_sentence_of(&doc).ends_with(line), "{}", episodes_sentence_of(&doc));
        assert!(check(&doc, &first).is_err());
        assert_eq!(check(&doc, &both), Ok(()));
    }

    /// A disc filed wrongly before is in the library under TheDiscDB's number. Its new job holds both reasons, but the
    /// title will not take that path: no collision point, no path of its own, and no collision answer needed.
    #[test]
    fn a_misnumbered_title_has_no_collision_point() {
        let every = given(&[(0, episodes(1, &[11])), (1, episodes(1, &[1])), (2, episodes(1, &[2]))]);
        let (disc, mut record, given) = counted_from_the_pilot();
        record.titles[0].decision.as_mut().unwrap().reviews.push(ReviewReason::PathCollision);
        let nothing_at = BTreeSet::from(["X:/decided/0.mkv".to_string()]);
        for nothing_at in [BTreeSet::new(), nothing_at] {
            let doc = sheet(&record, &disc, &Given { nothing_at, ..counted_from_the_pilot().2 });
            let kinds: Vec<(PointKind, &[ReviewReason])> =
                doc.points.iter().map(|point| (point.kind, point.reasons.as_slice())).collect();
            assert_eq!(kinds, [(PointKind::Titles, &[ReviewReason::EpisodeMisnumbered][..])]);
            assert!(doc.titles[0].items.iter().all(|item| item.kind != ItemKind::Collision), "{:?}", doc.titles[0]);
            assert_eq!(doc.titles[0].final_path, None);
            assert!(doc.reasons.contains(&ReviewReason::PathCollision), "{:?}", doc.reasons);
            assert_eq!(shown_lines(&doc), vec![(vec![11], true), (vec![1], true), (vec![2], true)]);
            assert!(!render(&doc).contains("X:/decided/0.mkv"), "{}", render(&doc));
            assert!(check(&doc, &Overrides::default()).is_err());
            assert_eq!(check(&doc, &every), Ok(()));
        }
        // The path is of the job's own show, so a sheet for another one has none.
        let other = TmdbIdentity { kind: TmdbKind::Tv, id: 900402 };
        let with = ReviewWith { identity: Some(other), ..ReviewWith::default() };
        let doc = sheet(&record, &disc, &Given { with, ..given });
        assert_eq!(doc.titles[0].final_path, None);
    }

    #[test]
    fn a_standing_title_beside_a_misnumbered_one_keeps_its_collision_point() {
        let (disc, mut record, given) =
            wrongly_numbered(&[(&[1], "Serenity", Some(&[11])), (&[2], "Bushwhacked", None)]);
        for title in &mut record.titles {
            title.decision.as_mut().unwrap().reviews.push(ReviewReason::PathCollision);
        }
        let doc = sheet(&record, &disc, &given);
        let collisions: Vec<Option<&str>> = doc
            .points
            .iter()
            .filter(|point| point.kind == PointKind::Collision)
            .map(|point| point.title_key.as_deref())
            .collect();
        assert_eq!(collisions, [Some("t01-00802")]);
        assert_eq!(doc.titles[1].final_path.as_deref(), Some("X:/decided/1.mkv"));
        assert!(doc.titles[1].items.iter().any(|item| item.kind == ItemKind::Collision), "{:?}", doc.titles[1]);
    }

    /// Two titles TheDiscDB gives one number and one name are decided onto one path, which neither takes: the sheet
    /// does not say that they would be filed as one file.
    #[test]
    fn misnumbered_titles_on_one_path_are_not_said_to_be_filed_as_one() {
        let (disc, mut record, given) =
            wrongly_numbered(&[(&[1], "Serenity", Some(&[11])), (&[1], "Serenity", Some(&[11]))]);
        for title in &mut record.titles {
            let decision = title.decision.as_mut().unwrap();
            decision.path.as_mut().unwrap().path = "X:/decided/one.mkv".to_string();
            decision.reviews.push(ReviewReason::PathCollision);
        }
        let doc = sheet(&record, &disc, &given);
        let kinds: Vec<(PointKind, &[ReviewReason])> =
            doc.points.iter().map(|point| (point.kind, point.reasons.as_slice())).collect();
        assert_eq!(kinds, [(PointKind::Titles, &[ReviewReason::EpisodeMisnumbered][..])]);
        assert!(!episodes_sentence_of(&doc).contains("one file"), "{}", episodes_sentence_of(&doc));
        assert_eq!(shown_lines(&doc), vec![(vec![], false), (vec![], false)]);
    }

    /// Another disc of the season holding the number does not take it from a title: a fitting number is proposed as
    /// a number that stands is kept (title 1's). A file at the same path then holds the job for `path_collision`.
    #[test]
    fn a_fitting_number_another_disc_holds_is_proposed_as_a_standing_one_is_kept() {
        let (disc, record, given) =
            wrongly_numbered(&[(&[1], "Serenity", Some(&[11])), (&[12], "Heart of Gold", None)]);
        let given = Given { sessions: vec![session(1, OTHER, 11..=12)], ..given };
        let doc = sheet(&record, &disc, &given);
        assert_eq!(shown_lines(&doc), vec![(vec![11], true), (vec![12], false)]);
        // Enter would file a second episode 11 beside the other disc's file, whose name differs, so the sheet says
        // it on the title's line. Nothing is said of episode 12, which stands.
        let line = "t00-00801 (season 1): TheDiscDB says episode 1, but names it \"Serenity\", and TMDb gives that \
                    name to episode 11; another disc of this season has already taken episode 11.";
        assert!(episodes_sentence_of(&doc).ends_with(line), "{}", episodes_sentence_of(&doc));
        assert_eq!(episodes_sentence_of(&doc).matches("already taken").count(), 1);
        let text = render(&doc);
        assert!(text.contains(&format!("\n   {line}\n")), "{text}");
    }

    /// What the sheet of `titles` says of the numbers another disc holds, after the line's last `; `.
    fn taken_said(titles: &[Mapped], sessions: Vec<SeasonSession>) -> Option<String> {
        let (disc, record, given) = wrongly_numbered(titles);
        let doc = sheet(&record, &disc, &Given { sessions, ..given });
        let sentence = episodes_sentence_of(&doc);
        assert_eq!(sentence.contains("already taken"), render(&doc).contains("already taken"));
        sentence.rsplit_once("; ").filter(|(_, said)| said.contains("already taken")).map(|(_, said)| said.to_string())
    }

    /// Only another disc's entries of the sheet's show and season count.
    #[test]
    fn this_jobs_own_entries_and_another_shows_or_seasons_are_not_said_to_be_taken() {
        let one: &[Mapped] = &[(&[1], "Serenity", Some(&[11]))];
        assert_eq!(taken_said(one, vec![session(1, FINGERPRINT, 11..=11)]), None);
        assert_eq!(taken_said(one, vec![session(2, OTHER, 11..=11)]), None);
        let another = SeasonSession { show_id: 900402, ..session(1, OTHER, 11..=11) };
        assert_eq!(taken_said(one, vec![another]), None);
        assert_eq!(taken_said(one, vec![session(1, OTHER, 12..=12)]), None);
    }

    /// A line left empty proposes nothing, so it says nothing: two titles that fit one number.
    #[test]
    fn a_number_that_is_not_proposed_is_not_said_to_be_taken() {
        let two: &[Mapped] = &[(&[1], "Serenity", Some(&[11])), (&[2], "Serenity", Some(&[11]))];
        assert_eq!(taken_said(two, vec![session(1, OTHER, 11..=11)]), None);
    }

    /// Of several numbers proposed for one title, those that are held are said, as `episode_numbers_text` words them;
    /// numbers held by more than one other disc are not said to be one disc's.
    #[test]
    fn the_held_numbers_of_a_title_of_several_episodes_are_said() {
        let two: &[Mapped] = &[(&[1, 2], "Our Mrs. Reynolds / Jaynestown", Some(&[3, 4]))];
        let one_disc = |numbers: &str| Some(format!("another disc of this season has already taken {numbers}."));
        assert_eq!(taken_said(two, vec![session(1, OTHER, 4..=4)]), one_disc("episode 4"));
        assert_eq!(taken_said(two, vec![session(1, OTHER, 3..=4)]), one_disc("episodes 3 to 4"));
        let mut both = session(1, OTHER, 3..=3);
        tv::assign(&mut both, "FP-THIRD", &[(4, 0)]);
        let two_discs = "other discs of this season have already taken episodes 3 to 4.";
        assert_eq!(taken_said(two, vec![both]), Some(two_discs.to_string()));
        let three: &[Mapped] = &[(&[1, 2, 3], "Safe / Ariel / War Stories", Some(&[5, 6, 7]))];
        let mut apart = session(1, OTHER, 5..=5);
        tv::assign(&mut apart, OTHER, &[(7, 0)]);
        assert_eq!(taken_said(three, vec![apart]), one_disc("episodes 5 and 7"));
    }

    /// Item 4 of the final review: a disc TheDiscDB maps is not one it does not know, whatever else holds it.
    #[test]
    fn a_disc_held_for_a_mapped_titles_episode_is_one_thediscdb_knows() {
        for reason in [ReviewReason::EpisodeLengthOff, ReviewReason::EpisodeUnlisted] {
            let (disc, mut record, given) = wrongly_numbered(&[(&[1], "Serenity", None), (&[2], "Bushwhacked", None)]);
            let plan = record.plan.as_mut().unwrap();
            plan.reviews = vec![ReviewReason::TvUnmapped];
            plan.titles[1].suggested = true;
            let decision = record.titles[0].decision.as_mut().unwrap();
            decision.reviews = vec![reason];
            let doc = sheet(&record, &disc, &given);
            assert!(doc.reasons.contains(&ReviewReason::TvUnmapped) && doc.reasons.contains(&reason));
            let text = render(&doc);
            assert!(text.starts_with("Held since 14 Dec. A TV disc. "), "{reason:?}: {text}");
        }
    }

    /// Item 6 of the final review: a title of each of the three reasons on one job.
    #[test]
    fn a_job_held_for_all_three_episode_reasons_says_each_in_order() {
        let answered = given(&[(0, episodes(1, &[11]))]);
        let (disc, mut record, given) = wrongly_numbered(&[
            (&[1], "Serenity", Some(&[11])),
            (&[2], "The Train Job", None),
            (&[15], "Another Name", None),
        ]);
        let decision = record.titles[1].decision.as_mut().unwrap();
        decision.reviews = vec![ReviewReason::EpisodeLengthOff];
        decision.off_length = Some(OffLength { season: 1, episodes: vec![2], seconds: 720, listed_min: 44 });
        let decision = record.titles[2].decision.as_mut().unwrap();
        decision.reviews = vec![ReviewReason::EpisodeUnlisted];
        decision.unlisted = Some(UnlistedEpisode { season: 1, episodes: vec![15], listed: Some(14) });
        let doc = sheet(&record, &disc, &given);
        let point = doc.points.iter().find(|point| point.kind == PointKind::Titles).expect("the episodes point");
        let reasons =
            [ReviewReason::EpisodeUnlisted, ReviewReason::EpisodeMisnumbered, ReviewReason::EpisodeLengthOff];
        assert_eq!(point.reasons, reasons);
        // `EPISODE_UNLISTED_WAITING`: it does not say that approving files the number as it stands.
        assert_eq!(
            point.sentence,
            "Episodes: 3 titles are long enough to be episodes. TheDiscDB gives an episode number that TMDb's season \
             does not list. Filed under that number, a media server that reads TMDb may not find the episode. The \
             number can be changed on this sheet. TheDiscDB's number for an episode does not fit its name: TMDb gives \
             that name to another episode of the season. Filed as it stands, a media server would show the wrong \
             episode. An episode's running time is far from what TMDb gives for its number. The title may be an \
             extra, or hold more than one episode. t02-00803: season 1, episode 15; TMDb lists 14 episodes in season \
             1. t00-00801 (season 1): TheDiscDB says episode 1, but names it \"Serenity\", and TMDb gives that name \
             to episode 11. t01-00802: this title runs 12 min, and TMDb gives 44 min for season 1, episode 2."
        );
        let text = render(&doc);
        assert!(text.starts_with("Held since 14 Dec. A TV disc. One point needs your answer.\n"), "{text}");
        assert!(check(&doc, &Overrides::default()).is_err());
        assert_eq!(check(&doc, &answered), Ok(()));
    }

    /// The proposed numbers are taken for a title suggested in order, and the wrong ones are free.
    #[test]
    fn the_suggestions_in_order_skip_the_fitting_numbers() {
        let (disc, mut record, given) = wrongly_numbered(&[
            (&[3], "The Train Job", Some(&[1])),
            (&[4], "Bushwhacked", Some(&[2])),
            (&[5], "Out of Gas", None),
        ]);
        record.plan.as_mut().unwrap().titles[2].suggested = true;
        let doc = sheet(&record, &disc, &given);
        assert_eq!(shown_lines(&doc), vec![(vec![1], true), (vec![2], true), (vec![3], true)]);
    }

    /// A filed job's numbers were approved with it: they stand, and nothing is open or proposed.
    #[test]
    fn a_filed_job_with_a_misnumbered_title_stands_as_filed() {
        let (disc, mut record, given) = counted_from_the_pilot();
        (record.state, record.filed_unix) = (State::Filed, Some(HELD_UNIX));
        let doc = sheet(&record, &disc, &given);
        assert_eq!(shown_lines(&doc), vec![(vec![1], false), (vec![2], false), (vec![3], false)]);
        assert!(doc.points.iter().all(|point| point.reasons.is_empty()), "{:?}", doc.points);
        assert_eq!(episodes_sentence_of(&doc), "Episodes: 3 titles are long enough to be episodes.");
        let text = render(&doc);
        assert!(text.starts_with("Filed on 14 Dec. A TV disc. Nothing is open.\n"), "{text}");
    }

    /// The whole point's sentence for a title of two episodes, its numbers in `episode_numbers_text`'s words. The full
    /// stop inside a name does not break the sheet's line.
    #[test]
    fn the_episodes_point_says_whose_name_a_misnumbered_title_has() {
        let (disc, record, given) =
            wrongly_numbered(&[(&[1, 2], "Our Mrs. Reynolds / Jaynestown", Some(&[3, 4]))]);
        let doc = sheet(&record, &disc, &given);
        let point = doc.points.iter().find(|point| point.kind == PointKind::Titles).unwrap();
        assert_eq!((point.reasons.as_slice(), point.answerable), (&[ReviewReason::EpisodeMisnumbered][..], true));
        assert_eq!(
            point.sentence,
            "Episodes: 1 title is long enough to be an episode. TheDiscDB's number for an episode does not fit its \
             name: TMDb gives that name to another episode of the season. Filed as it stands, a media server would \
             show the wrong episode. t00-00801 (season 1): TheDiscDB says episodes 1 to 2, but names it \"Our Mrs. \
             Reynolds / Jaynestown\", and TMDb gives that name to episodes 3 to 4."
        );
        let whole = "\n   t00-00801 (season 1): TheDiscDB says episodes 1 to 2, but names it \"Our Mrs. Reynolds / \
                     Jaynestown\", and TMDb gives that name to episodes 3 to 4.\n";
        let text = render(&doc);
        assert!(text.contains(whole), "{text}");
    }

    /// A number TMDb does not list, with another episode's name, has both reasons. The job cannot be approved as it
    /// stands then, so `episode_unlisted`'s sentence does not say that it can.
    #[test]
    fn a_misnumbered_title_tmdb_does_not_list_is_not_said_to_be_filed_by_approving() {
        let (disc, mut record, given) = wrongly_numbered(&[(&[15], "Serenity", Some(&[11]))]);
        let decision = record.titles[0].decision.as_mut().unwrap();
        decision.reviews = vec![ReviewReason::EpisodeUnlisted, ReviewReason::EpisodeMisnumbered];
        decision.unlisted = Some(UnlistedEpisode { season: 1, episodes: vec![15], listed: Some(14) });
        let doc = sheet(&record, &disc, &given);
        assert_eq!(shown_lines(&doc), vec![(vec![11], true)]);
        assert_eq!(
            episodes_sentence_of(&doc),
            "Episodes: 1 title is long enough to be an episode. TheDiscDB gives an episode number that TMDb's season \
             does not list. Filed under that number, a media server that reads TMDb may not find the episode. The \
             number can be changed on this sheet. TheDiscDB's number for an episode does not fit its name: TMDb gives \
             that name to another episode of the season. Filed as it stands, a media server would show the wrong \
             episode. t00-00801: season 1, episode 15; TMDb lists 14 episodes in season 1. t00-00801 (season 1): \
             TheDiscDB says episode 15, but names it \"Serenity\", and TMDb gives that name to episode 11."
        );
        assert!(check(&doc, &Overrides::default()).is_err());
    }

    // ---- The answers and the checks (Task 5; T43-R7, T43-R11, T43-R12, design part 8.6) ----

    fn words(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(id, word)| (id.to_string(), word.to_string())).collect()
    }

    fn episodes(season: u32, numbers: &[u32]) -> TitleRole {
        TitleRole::Episodes { season, episodes: numbers.to_vec() }
    }

    // Most tests here pin a refusal's sentence, so the next seven give it alone. Its code and its place are
    // `each_refusal_has_its_code_and_place`'s.

    fn answers_of(doc: &ReviewDoc, words: &[(String, String)]) -> Result<Answers, String> {
        review_doc::answers_of(doc, words).map_err(|refusal| refusal.message)
    }

    fn answers_given(
        doc: &ReviewDoc,
        words: &[(String, String)],
        by_enter: &BTreeSet<String>,
    ) -> Result<Answers, String> {
        review_doc::answers_given(doc, words, by_enter).map_err(|refusal| refusal.message)
    }

    fn check(doc: &ReviewDoc, overrides: &Overrides) -> Result<(), String> {
        review_doc::check(doc, overrides).map_err(|refusal| refusal.message)
    }

    fn every_title_named(doc: &ReviewDoc, overrides: &Overrides) -> Result<(), String> {
        super::every_title_named(doc, overrides).map_err(|refusal| refusal.message)
    }

    fn episode_answer(id: &str, word: &str, season: Option<u32>, extras: bool) -> Result<TitleRole, String> {
        super::episode_answer(id, word, season, extras).map_err(|refusal| refusal.message)
    }

    fn season_answer(word: &str) -> Result<u32, String> {
        super::season_answer(word).map_err(|refusal| refusal.message)
    }

    fn first_answer(word: &str) -> Result<u32, String> {
        super::first_answer(word).map_err(|refusal| refusal.message)
    }

    /// RF-R6: what is wrong and where, beside today's sentence, for each refusal of a show's sheet and of the sheet of
    /// a show held after its copy.
    #[test]
    fn each_refusal_has_its_code_and_place() {
        let said = |doc: &ReviewDoc, pairs: &[(&str, &str)]| review_doc::answers_of(doc, &words(pairs)).unwrap_err();
        let refused = |doc: &ReviewDoc, overrides: &Overrides| review_doc::check(doc, overrides).unwrap_err();
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let named = |identity: TmdbIdentity| Overrides { identity: Some(identity), ..Overrides::default() };
        let in_season = |season: u32| Overrides { season: Some(season), ..Overrides::default() };
        let (feature, ignored) = (TitleRole::Feature, TitleRole::Ignored);

        // Three titles whose numbers are suggestions; the same with numbers that stand in season 3; with numbers that
        // stand in no season; nine titles held after their copy, which lacks one; and three episodes with two extras,
        // the second of them left out.
        let (disc, mut record) = three();
        let show = sheet(&record, &disc, &Given::default());
        let (_, stands) = mapped();
        record.plan.as_mut().unwrap().evidence.name = None;
        for planned in &mut record.plan.as_mut().unwrap().titles {
            (planned.role, planned.suggested) = (suggestion(None, vec![planned.title + 1]), false);
        }
        let seasonless = sheet(&record, &disc, &Given::default());
        let copied = copied_disc(&COPIED);
        let copy = copy_sheet(&copy_hold(&copied, &[LACKING]), &season_1(), &copied);
        let lacking = copy.titles.iter().find(|title| title.scan_title == LACKING).unwrap().key.clone();
        let second = copy.titles.iter().find(|title| title.scan_title == 2).unwrap().key.clone();
        let (disc, mut record) = three_and_two_extras();
        record.titles[4].left_out = Some("it could not be read".to_string());
        let left_out = sheet(&record, &disc, &keeping_extras(Given::default()));
        let films = "job job-1: a movie's titles take movie roles, not episode numbers.";

        assert_refusals(vec![
            (refused(&show, &named(film)), films, RefusalCode::OtherKind, Some("identity")),
            (
                refused(&show, &given(&[(0, feature.clone()), (1, episodes(3, &[2]))])),
                "job job-1: the answers mix movie roles and episodes. A disc is filed as a movie or as a show.",
                RefusalCode::OtherKind,
                Some("identity"),
            ),
            (
                refused(&show, &given(&[(0, feature)])),
                "job job-1: a show's titles take episode numbers, not movie roles.",
                RefusalCode::OtherKind,
                Some("identity"),
            ),
            (
                said(&show, &[("t01-00002 episode", "1x4")]),
                "\"1x4\" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, or n.",
                RefusalCode::NotAnEpisode,
                Some("t01-00002 episode"),
            ),
            (
                said(&seasonless, &[("t01-00002 episode", "14")]),
                "\"t01-00002 episode=14\" needs a season. Add --answer season=N, or write sNe14.",
                RefusalCode::NotAnEpisode,
                Some("t01-00002 episode"),
            ),
            (said(&show, &[(SEASON_ID, "x")]), SEASON_WORDS, RefusalCode::NotASeason, Some("season")),
            (super::first_answer("0").unwrap_err(), FIRST_WORDS, RefusalCode::NotAFirst, Some("first")),
            (
                refused(&show, &given(&[(1, episodes(3, &[16]))])),
                "job job-1: title 0 has no episode. Give every title an episode number, or mark it not wanted.",
                RefusalCode::NeedsAnEpisode,
                Some("t00-00001"),
            ),
            (
                refused(&copy, &given(&[(2, episodes(1, &[]))])),
                "job job-1: title 2 has no episode. Give every title an episode number, or mark it not wanted.",
                RefusalCode::NeedsAnEpisode,
                Some(second.as_str()),
            ),
            (
                refused(&show, &Overrides::default()),
                "job job-1 has titles with no episode number yet. Answer them with: lazymkvctl review job-1",
                RefusalCode::NeedsAnEpisode,
                Some("t00-00001"),
            ),
            (
                refused(&seasonless, &given(&[(0, episodes(3, &[1]))])),
                "job job-1: title 1 has no season. Answer the season too (season=N).",
                RefusalCode::NeedsASeason,
                Some("season"),
            ),
            (
                refused(&show, &given(&[(0, episodes(3, &[2])), (1, episodes(3, &[2])), (2, episodes(3, &[3]))])),
                "job job-1: titles 0 and 1 both name season 3 episode 2. One episode is one file.",
                RefusalCode::SameEpisode,
                Some("t01-00002"),
            ),
            (
                refused(&stands, &in_season(2)),
                "job job-1: title 0 already has season 3 episode 1. To move it, answer the title itself, as in s2e1.",
                RefusalCode::OtherSeason,
                Some("t00-00001"),
            ),
            (
                refused(&show, &given(&[(0, ignored.clone()), (1, ignored.clone()), (2, ignored.clone())])),
                "job job-1: the answers leave no title to file. Give at least one title an episode number, or discard \
                 the job.",
                RefusalCode::NothingKept,
                None,
            ),
            (
                refused(&copy, &given(&[(1, ignored.clone())])),
                "the answers leave no title to extract: give at least one title a role, or discard the job",
                RefusalCode::NothingKept,
                None,
            ),
            (
                refused(&show, &given(&[(0, ignored.clone()), (0, ignored)])),
                "the answers name t00-00001 episode twice",
                RefusalCode::Twice,
                Some("t00-00001 episode"),
            ),
            // The sheet does not show the title, so its key is not known here.
            (
                refused(&show, &given(&[(7, episodes(3, &[1]))])),
                "the answers name title 7, which this job did not rip: to file it, rip the disc again (rip-again)",
                RefusalCode::NotCopied,
                None,
            ),
            (
                refused(&copy, &given(&[(40, episodes(1, &[1]))])),
                "the answers name title 40, which this sheet does not offer",
                RefusalCode::NotCopied,
                None,
            ),
            (
                refused(&copy, &given(&[(LACKING, episodes(1, &[7]))])),
                "title 8 is not in the copy's scan, so it cannot be extracted",
                RefusalCode::NotCopied,
                Some(lacking.as_str()),
            ),
            (
                refused(&left_out, &given(&[(4, episodes(3, &[4]))])),
                "title 4 was not copied from the disc: it could not be read. Rip the disc again to have it.",
                RefusalCode::NotCopied,
                Some("t04-00005"),
            ),
        ]);
    }

    /// Answers that give each (scan title, role) and nothing else.
    fn given(entries: &[(u32, TitleRole)]) -> Overrides {
        let titles = entries.iter().map(|(title, role)| TitleOverrideEntry { title: *title, role: role.clone() });
        Overrides { titles: titles.collect(), ..Overrides::default() }
    }

    /// The roles `answers_of` and `naming_every_title` give for `pairs` on `doc`, by scan title.
    fn named(doc: &ReviewDoc, pairs: &[(&str, &str)]) -> Vec<(u32, TitleRole)> {
        let answers = answers_of(doc, &words(pairs)).unwrap();
        let every = naming_every_title(doc, answers.overrides);
        every.titles.into_iter().map(|entry| (entry.title, entry.role)).collect()
    }

    /// Three titles of 44, 22 and 22 minutes on a disc named for season 3, after another disc took episodes 1 to 11:
    /// their lines are 12-13, 14 and 15, all suggested.
    pub(crate) fn after_eleven() -> (Disc, ReviewDoc) {
        let mut disc = bluray(&[(0, "0:44:10", 1), (1, "0:22:00", 2), (2, "0:22:00", 3)]);
        // The two-episode title holds twice the data, as a real one does: `bluray`'s one size for every title would
        // give it half the others' data per minute, and the picture rule would leave it out.
        disc.titles.get_mut(&0).unwrap().size = Some(2_000_000_000);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(3), vec![number + 1]), true)).collect();
        let mut planned = plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D2"));
        planned.reviews = vec![ReviewReason::TvUnmapped];
        let record = held(&disc, planned);
        let doc = sheet(&record, &disc, &Given { sessions: vec![session(3, OTHER, 1..=11)], ..Given::default() });
        (disc, doc)
    }

    /// `three()`'s titles with their numbers 1 to 3 standing, as a database gave them, and no reason.
    pub(crate) fn mapped() -> (Disc, ReviewDoc) {
        let (disc, mut record) = three();
        let plan = record.plan.as_mut().unwrap();
        plan.reviews = vec![];
        plan.identity.review = None;
        for planned in &mut plan.titles {
            planned.suggested = false;
        }
        let doc = sheet(&record, &disc, &Given { all: true, ..Given::default() });
        (disc, doc)
    }

    const SEASON_WORDS: &str = "Not a season. Type a number, or 0 for the specials.";

    fn not_an_episode(word: &str) -> String {
        format!("\"{word}\" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, or n.")
    }

    #[test]
    fn an_episode_answer_reads_each_form() {
        let role = |word, season| episode_answer("t00-00801 episode", word, season, false);
        assert_eq!(role("14", Some(3)), Ok(TitleRole::Episodes { season: 3, episodes: vec![14] }));
        assert_eq!(role("12-13", Some(3)), Ok(TitleRole::Episodes { season: 3, episodes: vec![12, 13] }));
        assert_eq!(role("s2e5", Some(3)), Ok(TitleRole::Episodes { season: 2, episodes: vec![5] }));
        assert_eq!(role("S0E3-4", None), Ok(TitleRole::Episodes { season: 0, episodes: vec![3, 4] }));
        assert_eq!(role("n", None), Ok(TitleRole::Ignored));
        assert_eq!(role("not_wanted", None), Ok(TitleRole::Ignored));
        // A range holds every episode from its first to its last; spaces around the word are not part of it.
        assert_eq!(role(" 3-6 ", Some(1)), Ok(TitleRole::Episodes { season: 1, episodes: vec![3, 4, 5, 6] }));
        assert_eq!(role("12-12", Some(1)), Ok(TitleRole::Episodes { season: 1, episodes: vec![12] }));
    }

    #[test]
    fn a_number_with_no_season_is_refused_with_the_way_to_give_one() {
        assert_eq!(
            episode_answer("t01-00802 episode", "14", None, false),
            Err("\"t01-00802 episode=14\" needs a season. Add --answer season=N, or write sNe14.".to_string())
        );
        assert_eq!(
            episode_answer("t01-00802 episode", "12-13", None, false),
            Err("\"t01-00802 episode=12-13\" needs a season. Add --answer season=N, or write sNe12-13.".to_string())
        );
    }

    #[test]
    fn anything_else_is_not_an_episode_answer() {
        let words = ["1x4", "13-12", "0", "", "s2", "e5", "0-3", "s2e0", "-1", "+5", "s-1e2", "se5", "s2e", "4-"];
        let words = words.into_iter().chain(["1-1001", "no"]);
        for word in words {
            let refused = Err(not_an_episode(word));
            assert_eq!(episode_answer("t00-00801 episode", word, Some(3), false), refused, "{word:?}");
        }
        // A range of a thousand episodes is the longest taken.
        let long = episode_answer("t00-00801 episode", "1-1000", Some(3), false).unwrap();
        assert!(matches!(long, TitleRole::Episodes { ref episodes, .. } if episodes.len() == 1000));
    }

    #[test]
    fn season_0_is_the_specials_and_a_word_is_refused() {
        assert_eq!(season_answer("0"), Ok(0));
        assert_eq!(season_answer("3"), Ok(3));
        assert_eq!(season_answer(" 12 "), Ok(12));
        for word in ["", "x", "-1", "+1", "s3", "3.5", "99999999999"] {
            assert_eq!(season_answer(word), Err(SEASON_WORDS.to_string()), "{word:?}");
        }
    }

    const FIRST_WORDS: &str = "Not an episode number. Type a number from 1.";

    #[test]
    fn a_first_episode_is_a_whole_number_from_1() {
        assert_eq!(first_answer("1"), Ok(1));
        assert_eq!(first_answer(" 90 "), Ok(90));
        for word in ["", "0", "x", "-1", "+1", "e5", "9-10", "3.5", "99999999999"] {
            assert_eq!(first_answer(word), Err(FIRST_WORDS.to_string()), "{word:?}");
        }
    }

    #[test]
    fn a_tv_identity_and_a_shows_list_number_are_taken() {
        let (disc, record, given) = example();
        let doc = sheet(&record, &disc, &given);
        let identity = |word: &str| answers_of(&doc, &words(&[(IDENTITY_ID, word)])).map(|a| a.overrides.identity);
        assert_eq!(identity("tv 900401"), Ok(Some(show_identity())));
        // The list is led by the show of the last disc filed with this name.
        assert_eq!(identity("1"), Ok(Some(show_identity())));
        assert_eq!(identity("2"), Ok(Some(TmdbIdentity { kind: TmdbKind::Tv, id: 900402 })));
        assert_eq!(identity("3"), Ok(Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900403 })));
        assert_eq!(identity("movie 900403"), Ok(Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900403 })));
        let not_an_answer = |word: &str| {
            let list = "a number of the list, or \"movie\" or \"tv\" and a TMDb ID";
            format!("\"{word}\" is not an answer for identity ({list})")
        };
        for word in ["tv", "tv 0", "tv x", "show 900401", "tv 1 2"] {
            assert_eq!(identity(word), Err(not_an_answer(word)), "{word:?}");
        }
        // A show given, its sheet passes once every title has its episode.
        let answers = answers_of(
            &doc,
            &words(&[
                (IDENTITY_ID, "1"),
                ("t03-00010 episode", "12-13"),
                ("t02-00011 episode", "14"),
                ("t01-00012 episode", "15"),
                ("t00-00013 episode", "16"),
                ("t07-00014 episode", "17"),
                ("t06-00015 episode", "18"),
                ("t05-00016 episode", "n"),
            ]),
        )
        .unwrap();
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
    }

    #[test]
    fn a_season_answer_alone_is_taken() {
        let (_, doc) = mapped();
        // A season that agrees with the numbers that stand (T43-E56: another is refused).
        let answers = answers_of(&doc, &words(&[(SEASON_ID, "3")])).unwrap();
        assert_eq!(answers.overrides.season, Some(3));
        assert!(answers.overrides.titles.is_empty());
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        // The specials, and a word that is no season.
        assert_eq!(answers_of(&doc, &words(&[(SEASON_ID, "0")])).unwrap().overrides.season, Some(0));
        assert_eq!(answers_of(&doc, &words(&[(SEASON_ID, "x")])).map(|_| ()), Err(SEASON_WORDS.to_string()));
        // An episode answer with no season of its own takes the answered season, before or after it.
        let (_, unmapped) = after_eleven();
        let before = named(&unmapped, &[(SEASON_ID, "2"), ("t00-00001 episode", "5")]);
        let after = named(&unmapped, &[("t00-00001 episode", "5"), (SEASON_ID, "2")]);
        assert_eq!(before, after);
        assert_eq!(before[0], (0, episodes(2, &[5])));
    }

    /// T43-E55 (design part 8.3): the engine files only numbers it was sent. One title answered beside lines that are
    /// suggestions names no other title: the first left out is sentence 20.
    /// T43-E56: a season answer beside titles left as they stand in another season is refused, naming the first such
    /// title; a title answered itself moves.
    #[test]
    fn a_season_answer_beside_numbers_of_another_season_is_refused() {
        let (_, doc) = mapped();
        let moved = |title: u32, episodes: &str, first: u32| {
            Err(format!(
                "job job-1: title {title} already has season 3 {episodes}. To move it, answer the title itself, as in \
                 s2e{first}."
            ))
        };
        let answers = answers_of(&doc, &words(&[(SEASON_ID, "2")])).unwrap();
        assert_eq!(check(&doc, &answers.overrides), moved(0, "episode 1", 1));
        let answers = answers_of(&doc, &words(&[(SEASON_ID, "2"), ("t00-00001 episode", "s2e1")])).unwrap();
        assert_eq!(check(&doc, &answers.overrides), moved(1, "episode 2", 2));
        let pairs =
            [(SEASON_ID, "2"), ("t00-00001 episode", "1"), ("t01-00002 episode", "2"), ("t02-00003 episode", "3")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap();
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        // A title of two episodes reads as its line does.
        let (disc, mut record) = three();
        let plan = record.plan.as_mut().unwrap();
        plan.reviews = vec![];
        plan.identity.review = None;
        for planned in &mut plan.titles {
            planned.role = suggestion(Some(3), vec![planned.title * 2 + 1, planned.title * 2 + 2]);
            planned.suggested = false;
        }
        let doc = sheet(&record, &disc, &Given { all: true, ..Given::default() });
        let answers = answers_of(&doc, &words(&[(SEASON_ID, "2")])).unwrap();
        assert_eq!(check(&doc, &answers.overrides), moved(0, "episodes 1-2", 1));
    }

    /// T43-E62: on a sheet whose lines stand in two seasons, a season answer with the other season's line answered as
    /// it stands keeps that line: it is sent, so the title is not left out and nothing is refused. Left out, it is.
    #[test]
    fn a_line_answered_as_it_stands_in_another_season_than_the_answered_one_is_kept() {
        let (disc, mut record) = three();
        let plan = record.plan.as_mut().unwrap();
        plan.reviews = vec![];
        plan.identity.review = None;
        for planned in &mut plan.titles {
            planned.suggested = false;
        }
        plan.titles[2].role = suggestion(Some(2), vec![5]);
        let doc = sheet(&record, &disc, &Given { all: true, ..Given::default() });
        assert_eq!(doc.show.as_ref().unwrap().season, Some(3));
        for kept in ["s2e5", "S2E5"] {
            let answers = answers_of(&doc, &words(&[(SEASON_ID, "3"), ("t02-00003 episode", kept)])).unwrap();
            assert_eq!(answers.overrides.titles, given(&[(2, episodes(2, &[5]))]).titles, "{kept}");
            assert_eq!(check(&doc, &answers.overrides), Ok(()), "{kept}");
            let every = naming_every_title(&doc, answers.overrides);
            let expected = given(&[(0, episodes(3, &[1])), (1, episodes(3, &[2])), (2, episodes(2, &[5]))]);
            assert_eq!(every.titles, expected.titles, "{kept}");
        }
        // Season 3's own lines answered as they stand are still nothing: they are not in another season.
        let pairs = [(SEASON_ID, "3"), ("t00-00001 episode", "1"), ("t02-00003 episode", "s2e5")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap();
        assert_eq!(answers.overrides.titles, given(&[(2, episodes(2, &[5]))]).titles);
        // Without a season answer the line's own word gives nothing, as before.
        let answers = answers_of(&doc, &words(&[("t02-00003 episode", "s2e5")])).unwrap();
        assert!(answers.overrides.titles.is_empty(), "{:?}", answers.overrides);
        // The season answer alone still leaves title 2 out, and is refused (T43-E56).
        let answers = answers_of(&doc, &words(&[(SEASON_ID, "3")])).unwrap();
        let refused = "job job-1: title 2 already has season 2 episode 5. To move it, answer the title itself, as in \
                       s3e5.";
        assert_eq!(check(&doc, &answers.overrides), Err(refused.to_string()));
    }

    /// The review page's answers, task 3 (ruling RF-E11): a special keeps its number on a sheet that names the disc's
    /// season, so its file in the way is still asked about and answered.
    #[test]
    fn a_named_season_takes_no_question_from_a_title_that_keeps_its_own() {
        let (disc, mut record) = three();
        let planned = &mut record.plan.as_mut().unwrap().titles[2];
        (planned.role, planned.suggested) = (suggestion(Some(2), vec![5]), false);
        let path = "X:/decided/special.mkv";
        let mut decision = decided(&disc, 2, path);
        decision.reviews = vec![ReviewReason::PathCollision];
        record.titles[2].decision = Some(decision);
        let collision = "t02-00003 collision";
        for season in [None, Some(3)] {
            let with = ReviewWith { season, ..ReviewWith::default() };
            let doc = sheet(&record, &disc, &Given { with, ..Given::default() });
            let title = &doc.titles[2];
            assert!(title.items.iter().any(|item| item.id == collision), "{season:?}: {:?}", title.items);
            let point = doc.points.iter().find(|point| point.kind == PointKind::Collision).expect("its point");
            assert_eq!(point.reasons, vec![ReviewReason::PathCollision]);
            assert_eq!(title.final_path.as_deref(), Some(path));
            assert_eq!(title.episode.as_ref().unwrap().file.as_deref(), Some(path));
            let pairs = [
                (SEASON_ID, "3"),
                ("t00-00001 episode", "1"),
                ("t01-00002 episode", "2"),
                ("t02-00003 episode", "s2e5"),
                (collision, "replace"),
            ];
            let answers = answers_of(&doc, &words(&pairs)).unwrap();
            assert_eq!(check(&doc, &naming_every_title(&doc, answers.overrides)), Ok(()), "{season:?}");
        }
    }

    /// T43-R23 (Z4-9): on a TV plan's show sheet nothing counts as not ripped, so `r` is not offered.
    #[test]
    fn a_tv_plans_sheet_counts_no_unripped_episode() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3), (3, "0:27:00", 4)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(3), vec![number + 1]), false)).collect();
        let record = held(&disc, plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D2")));
        let doc = sheet(&record, &disc, &Given::default());
        assert!(doc.tv);
        assert_eq!(doc.not_ripped, 0);
    }

    /// T43-E61: a TV plan answered as a film with no title answer is refused while its titles stand as episodes; a
    /// film plan's own sheet with no title answer passes as in phase 3.
    #[test]
    fn a_film_given_alone_on_a_tv_plans_titles_is_refused() {
        let (disc, record) = three();
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let given_film = Given { with, ..Given::default() };
        let film_sheet = sheet(&record, &disc, &given_film);
        let refused = "job job-1 has no title that is the movie yet. Answer the titles with: lazymkvctl review job-1";
        let alone = Overrides { identity: Some(film), ..Overrides::default() };
        assert_eq!(check(&film_sheet, &alone), Err(refused.to_string()));
        assert_eq!(check(&film_sheet, &Overrides::default()), Err(refused.to_string()));
        let roles = given(&[(0, TitleRole::Feature), (1, TitleRole::Ignored), (2, TitleRole::Ignored)]);
        assert_eq!(check(&film_sheet, &Overrides { identity: Some(film), ..roles }), Ok(()));
        let feature = PlannedRole::Feature { edition: None, theatrical: true };
        let record = held(&disc, plan(&disc, Kind::Movie, &[(0, feature, false)], None));
        let own = sheet(&record, &disc, &Given { tmdb: None, ..Given::default() });
        assert!(!own.tv);
        assert_eq!(check(&own, &alone), Ok(()));
        assert_eq!(check(&own, &Overrides::default()), Ok(()));
    }

    #[test]
    fn one_answered_episode_beside_suggestions_is_refused() {
        let (_, doc) = after_eleven();
        let lines: Vec<Vec<u32>> = doc.titles.iter().map(|title| title.episode.clone().unwrap().episodes).collect();
        assert_eq!(lines, vec![vec![12, 13], vec![14], vec![15]]);
        let answers = answers_of(&doc, &words(&[("t01-00002 episode", "16")])).unwrap();
        assert_eq!(answers.overrides.titles, given(&[(1, episodes(3, &[16]))]).titles);
        let refused = "job job-1: title 0 has no episode. Give every title an episode number, or mark it not wanted.";
        assert_eq!(check(&doc, &answers.overrides), Err(refused.to_string()));
        assert_eq!(every_title_named(&doc, &answers.overrides), Err(refused.to_string()));
        let every = naming_every_title(&doc, answers.overrides);
        assert_eq!(every.titles, given(&[(1, episodes(3, &[16]))]).titles);
        // Every title answered passes.
        let pairs = [("t00-00001 episode", "12-13"), ("t01-00002 episode", "16"), ("t02-00003 episode", "15")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap();
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        // With nothing answered nothing is named.
        assert_eq!(naming_every_title(&doc, Overrides::default()), Overrides::default());
    }

    /// T43-E55: titles whose numbers stand (a mapped disc, a filed job) are named as they stand when one is answered.
    #[test]
    fn one_answered_episode_names_the_titles_that_stand() {
        let (disc, mut record) = three();
        let plan = record.plan.as_mut().unwrap();
        plan.reviews = vec![];
        plan.identity.review = None;
        for planned in &mut plan.titles {
            planned.suggested = false;
        }
        let expected = given(&[(0, episodes(3, &[4])), (1, episodes(3, &[2])), (2, episodes(3, &[3]))]);
        for state in [State::NeedsReview { held: Held::DispositionGate }, State::Filed] {
            record.state = state;
            let doc = sheet(&record, &disc, &Given { all: true, ..Given::default() });
            let answers = answers_of(&doc, &words(&[("t00-00001 episode", "4")])).unwrap();
            assert_eq!(check(&doc, &answers.overrides), Ok(()));
            assert_eq!(naming_every_title(&doc, answers.overrides).titles, expected.titles);
        }
    }

    #[test]
    fn a_title_with_nothing_shown_must_be_answered() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:08:00", 3)]);
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(3), vec![number + 1]), true)).collect();
        let record = held(&disc, plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D2")));
        let doc = sheet(&record, &disc, &Given::default());
        assert!(doc.titles[2].episode.as_ref().unwrap().episodes.is_empty());
        let answers = answers_of(&doc, &words(&[("t00-00001 episode", "5"), ("t01-00002 episode", "6")])).unwrap();
        let refused = "job job-1: title 2 has no episode. Give every title an episode number, or mark it not wanted.";
        assert_eq!(check(&doc, &answers.overrides), Err(refused.to_string()));
        let pairs = [("t00-00001 episode", "5"), ("t01-00002 episode", "6"), ("t02-00003 episode", "n")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap();
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        // An episodes role with no number is no episode either.
        let empty = given(&[(0, episodes(3, &[1])), (1, episodes(3, &[2])), (2, episodes(3, &[]))]);
        assert_eq!(check(&doc, &empty), Err(refused.to_string()));
    }

    #[test]
    fn two_titles_naming_one_episode_are_refused() {
        let (disc, record) = three();
        let doc = sheet(&record, &disc, &Given::default());
        let refused = |a: u32, b: u32, episode: u32| {
            Err(format!("job job-1: titles {a} and {b} both name season 3 episode {episode}. One episode is one file."))
        };
        // Title 0 given 2, which title 1 is given as its line shows.
        let pairs = [("t00-00001 episode", "2"), ("t01-00002 episode", "2"), ("t02-00003 episode", "3")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap();
        assert_eq!(check(&doc, &answers.overrides), refused(0, 1, 2));
        // A range that holds it.
        let pairs = [("t00-00001 episode", "1"), ("t01-00002 episode", "2"), ("t02-00003 episode", "1-2")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap();
        assert_eq!(check(&doc, &answers.overrides), refused(0, 2, 1));
        // The first clash in title order, at its lowest episode, when there are several.
        let all = given(&[(0, episodes(3, &[4, 5])), (1, episodes(3, &[3])), (2, episodes(3, &[3, 4, 5]))]);
        assert_eq!(check(&doc, &all), refused(0, 2, 4));
        // Apart, they pass.
        let apart = given(&[(0, episodes(3, &[4, 5])), (1, episodes(3, &[3])), (2, episodes(3, &[6]))]);
        assert_eq!(check(&doc, &apart), Ok(()));
    }

    #[test]
    fn the_same_number_in_two_seasons_is_two_episodes() {
        let (disc, record) = three();
        let doc = sheet(&record, &disc, &Given::default());
        let pairs = [("t00-00001 episode", "s1e5"), ("t01-00002 episode", "s2e5"), ("t02-00003 episode", "5")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap();
        let expected = given(&[(0, episodes(1, &[5])), (1, episodes(2, &[5])), (2, episodes(3, &[5]))]);
        assert_eq!(answers.overrides.titles, expected.titles);
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
    }

    #[test]
    fn film_roles_on_a_shows_sheet_and_episodes_on_a_films_are_refused() {
        let (disc, record) = three();
        let show = sheet(&record, &disc, &Given::default());
        let shows = "job job-1: a show's titles take episode numbers, not movie roles.";
        let films = "job job-1: a movie's titles take movie roles, not episode numbers.";
        let film_roles = given(&[(0, TitleRole::Feature), (1, TitleRole::Ignored), (2, TitleRole::Ignored)]);
        assert_eq!(check(&show, &film_roles), Err(shows.to_string()));
        let cut = given(&[(0, TitleRole::Cut { edition: "Made Up Cut".to_string() })]);
        assert_eq!(check(&show, &cut), Err(shows.to_string()));
        // The film's sheet of the same job.
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let given_film = Given { with, ..Given::default() };
        let film_sheet = sheet(&record, &disc, &given_film);
        assert!(!film_sheet.tv);
        let episode_roles = given(&[(0, episodes(3, &[1])), (1, TitleRole::Ignored), (2, TitleRole::Ignored)]);
        assert_eq!(check(&film_sheet, &episode_roles), Err(films.to_string()));
        // An identity of the other kind: a film on a show's sheet, a show on a film's.
        let with_film = Overrides { identity: Some(film), ..given(&[(0, episodes(3, &[1]))]) };
        assert_eq!(check(&show, &with_film), Err(films.to_string()));
        let with_show = Overrides { identity: Some(show_identity()), ..Overrides::default() };
        assert_eq!(check(&film_sheet, &with_show), Err(shows.to_string()));
        // An identity of the sheet's own kind is taken.
        let roles = given(&[(0, TitleRole::Feature), (1, TitleRole::Ignored), (2, TitleRole::Ignored)]);
        let feature = Overrides { identity: Some(film), ..roles };
        assert_eq!(check(&film_sheet, &feature), Ok(()));
    }

    #[test]
    fn a_mix_of_film_roles_and_episodes_is_refused() {
        let (disc, record) = three();
        let mix = given(&[(0, TitleRole::Feature), (1, episodes(3, &[2])), (2, TitleRole::Ignored)]);
        let refused = "job job-1: the answers mix movie roles and episodes. A disc is filed as a movie or as a show.";
        assert_eq!(check(&sheet(&record, &disc, &Given::default()), &mix), Err(refused.to_string()));
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let given_film = Given { with, ..Given::default() };
        assert_eq!(check(&sheet(&record, &disc, &given_film), &mix), Err(refused.to_string()));
    }

    #[test]
    fn approve_as_it_stands_is_refused_while_an_episode_has_no_number() {
        let (disc, record) = three();
        let doc = sheet(&record, &disc, &Given::default());
        let refused = "job job-1 has titles with no episode number yet. Answer them with: lazymkvctl review job-1";
        assert_eq!(check(&doc, &Overrides::default()), Err(refused.to_string()));
        // A season alone, or the show alone, gives no title a number.
        let season = Overrides { season: Some(3), ..Overrides::default() };
        assert_eq!(check(&doc, &season), Err(refused.to_string()));
        let identity = Overrides { identity: Some(show_identity()), ..Overrides::default() };
        assert_eq!(check(&doc, &identity), Err(refused.to_string()));
        // One standing number is not enough while another line is a suggestion.
        let (disc, mut record) = three();
        record.plan.as_mut().unwrap().titles[0].suggested = false;
        let doc = sheet(&record, &disc, &Given::default());
        assert_eq!(check(&doc, &Overrides::default()), Err(refused.to_string()));
    }

    #[test]
    fn approve_as_it_stands_passes_when_every_number_stands() {
        let (_, doc) = mapped();
        assert_eq!(check(&doc, &Overrides::default()), Ok(()));
        // A title not wanted waits for nothing.
        let (disc, mut record) = three();
        let plan = record.plan.as_mut().unwrap();
        plan.titles[1].role = PlannedRole::NotWanted;
        for planned in &mut plan.titles {
            planned.suggested = false;
        }
        let doc = sheet(&record, &disc, &Given::default());
        assert_eq!(check(&doc, &Overrides::default()), Ok(()));
    }

    #[test]
    fn answers_that_want_no_title_are_refused() {
        let (disc, record) = three();
        let doc = sheet(&record, &disc, &Given::default());
        let pairs = [("t00-00001 episode", "n"), ("t01-00002 episode", "n"), ("t02-00003 episode", "n")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap();
        let refused = "job job-1: the answers leave no title to file. Give at least one title an episode number, or \
                       discard the job.";
        assert_eq!(check(&doc, &answers.overrides), Err(refused.to_string()));
        // An extra is no episode.
        let mut extras_alone = answers.overrides;
        extras_alone.titles[0].role = TitleRole::Extra;
        assert_eq!(check(&doc, &extras_alone), Err(refused.to_string()));
    }

    /// `given` for a job that keeps its extras (what-to-keep plan 6).
    pub(crate) fn keeping_extras(given: Given) -> Given {
        let keep = Keep { extras: Some(KeepOrLeave::Keep), ..todays_answers() };
        Given { settings: Settings { keep: Some(keep), ..given.settings }, ..given }
    }

    fn an_extra() -> PlannedRole {
        PlannedRole::Extra { kind: ExtraKind::Other, name: None }
    }

    /// Three episodes of 22 minutes, titles 0 to 2, suggested as 1 to 3, and two extras the plan found: title 3 of
    /// 22 minutes and title 4 of nine.
    pub(crate) fn three_and_two_extras() -> (Disc, JobRecord) {
        let disc = bluray(&[
            (0, "0:22:00", 1),
            (1, "0:22:00", 2),
            (2, "0:22:00", 3),
            (3, "0:22:00", 4),
            (4, "0:09:00", 5),
        ]);
        let mut ripped: Vec<(u32, PlannedRole, bool)> =
            (0..3).map(|number| (number, suggestion(Some(3), vec![number + 1]), true)).collect();
        ripped.extend([(3, an_extra(), false), (4, an_extra(), false)]);
        let mut planned = plan(&disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D1"));
        planned.reviews = vec![ReviewReason::TvUnmapped];
        let record = held(&disc, planned);
        (disc, record)
    }

    /// What each title's item of `doc` stands as.
    fn standing_words(doc: &ReviewDoc) -> Vec<&str> {
        doc.titles.iter().map(|title| title.items[0].stands.as_str()).collect()
    }

    /// The refusal of any other role for a title that was left out.
    fn not_copied_words(title: u32, why: &str) -> String {
        format!("title {title} was not copied from the disc: {why}. Rip the disc again to have it.")
    }

    /// An extra that the plan found stands as one: it is suggested no episode number and waits for no answer, and it
    /// stays one when the user names the other titles.
    #[test]
    fn a_show_s_sheet_has_a_row_for_each_extra() {
        let (disc, mut record) = three_and_two_extras();
        record.titles[4].rip_reviews = vec![ReviewReason::ReadErrors];
        let doc = sheet(&record, &disc, &keeping_extras(Given::default()));
        assert!(doc.extras_kept && doc.extras.is_empty());
        assert_eq!(standing_words(&doc), ["", "", "", EXTRA, EXTRA]);
        assert_eq!(lines(&doc), vec![vec![1], vec![2], vec![3], vec![], vec![]]);
        assert!(doc.titles[3..].iter().all(|title| !waits_for_an_answer(&title.items[0])));
        assert!(doc.titles.iter().all(|title| title.items[0].answers == ["episode", EXTRA, NOT_WANTED]));
        // What the drive said of an extra is no reason of the job.
        assert_eq!(doc.reasons, [ReviewReason::TvUnmapped]);
        assert!(doc.points.iter().all(|point| point.kind != PointKind::Rip), "{:?}", doc.points);
        let text = render(&doc);
        assert_eq!(title_rows(&text)[3..], ["title 3   22:00   an extra", "title 4   9:00    an extra"], "{text}");
        let each = "   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   \
                    x an extra   n not wanted\n";
        assert!(text.contains(each), "{text}");
        assert!(!text.contains("special feature") && !text.contains("beside the movie"), "{text}");

        let numbers = [("t00-00001 episode", "1"), ("t01-00002 episode", "x"), ("t02-00003 episode", "2")];
        let extra = || TitleRole::Extra;
        let expected = vec![(0, episodes(3, &[1])), (1, extra()), (2, episodes(3, &[2])), (3, extra()), (4, extra())];
        assert_eq!(named(&doc, &numbers), expected);
        let answers = answers_of(&doc, &words(&numbers)).unwrap().overrides;
        assert_eq!(every_title_named(&doc, &answers), Ok(()));
        assert_eq!(check(&doc, &answers), Ok(()));
        // The word of what stands is no answer, and an extra takes a number.
        assert!(answers_of(&doc, &words(&[("t03-00004 episode", "extra")])).unwrap().overrides.titles.is_empty());
        let numbered = [("t02-00003 episode", "3"), ("t03-00004 episode", "4")];
        let numbered = answers_of(&doc, &words(&[&numbers[..2], &numbered[..]].concat())).unwrap().overrides;
        assert_eq!(numbered.titles[3], TitleOverrideEntry { title: 3, role: episodes(3, &[4]) });
        assert_eq!(check(&doc, &numbered), Ok(()));
        // Extras alone are nothing to file.
        let alone = [("t00-00001 episode", "x"), ("t01-00002 episode", "n"), ("t02-00003 episode", "extra")];
        let alone = answers_of(&doc, &words(&alone)).unwrap().overrides;
        assert_eq!(check(&doc, &alone), Err(nothing_to_file("job-1").message));
    }

    /// The same through the plans: a disc that no database knows, whose episodes the user names on the sheet. The extra
    /// that the first plan found is one in the plan made again, and so is the title that the user calls one.
    #[test]
    fn an_extra_the_user_did_not_name_is_one_in_the_plan_made_again() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3), (3, "0:09:00", 4)]);
        let given = keeping_extras(season_1());
        let planned = |answers: Option<&Overrides>, earlier: Option<&Plan>| {
            crate::plan::plan(&PlanInputs {
                disc: &disc,
                fingerprint: Some(FINGERPRINT),
                disc_id: None,
                lookups: LookupInputs::default(),
                remembered: None,
                overrides: answers,
                earlier,
                sessions: &[],
                library: &LibraryFacts::default(),
                settings: &given.settings,
            })
            .unwrap()
        };
        let roles = |plan: &Plan| plan.titles.iter().map(|title| title.role.clone()).collect::<Vec<PlannedRole>>();
        let first = planned(None, None);
        assert_eq!((first.kind, first.titles.len(), &first.titles[3].role), (Kind::Tv, 4, &an_extra()));
        let doc = sheet(&held(&disc, first.clone()), &disc, &given);
        let pairs = [("t00-00001 episode", "1"), ("t01-00002 episode", "2"), ("t02-00003 episode", "x")];
        let mut answers = answers_of(&doc, &words(&pairs)).unwrap().overrides;
        (answers.identity, answers.season) = (Some(show_identity()), Some(1));
        let answers = naming_every_title(&doc, answers);
        assert_eq!(check(&doc, &answers), Ok(()));
        let again = planned(Some(&answers), Some(&first));
        let episode = |number: u32| suggestion(Some(1), vec![number]);
        assert_eq!(roles(&again), [episode(1), episode(2), an_extra(), an_extra()]);
    }

    /// An extra keeps the kind and the name it has when the plan made again knows neither, as when TheDiscDB's record
    /// is not at hand any more. Every title of a show's sheet is sent, so the extra is among the answers. For another
    /// show it is what the plan made again says.
    #[test]
    fn an_extra_keeps_its_kind_and_name_when_the_plan_made_again_knows_neither() {
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:22:00", 3), (3, "0:09:00", 4)]);
        let database: DiscDbRecord = serde_json::from_value(serde_json::json!({
            "media": {"title": "Made Up", "type": "Series", "external_ids": {"tmdb": SHOW.to_string()}},
            "titles": [{"index": 3, "source_file": "00004.mpls", "segment_map": "4", "duration": "0:09:00",
                "item": {"title": "Making of", "type": "Featurette"}}]
        }))
        .unwrap();
        let given = keeping_extras(season_1());
        let planned = |database: Option<&DiscDbRecord>, answers: Option<&Overrides>, earlier: Option<&Plan>| {
            crate::plan::plan(&PlanInputs {
                disc: &disc,
                fingerprint: Some(FINGERPRINT),
                disc_id: None,
                lookups: LookupInputs { discdb_by_fingerprint: database, ..LookupInputs::default() },
                remembered: None,
                overrides: answers,
                earlier,
                sessions: &[],
                library: &LibraryFacts::default(),
                settings: &given.settings,
            })
            .unwrap()
        };
        let extra = |name: Option<&str>| PlannedRole::Extra {
            kind: ExtraKind::Featurette,
            name: name.map(str::to_string),
        };
        let first = planned(Some(&database), None, None);
        assert_eq!((first.identity.tmdb, &first.titles[3].role), (Some(show_identity()), &extra(Some("Making of"))));
        let doc = sheet(&held(&disc, first.clone()), &disc, &given);
        let pairs = [("t00-00001 episode", "1"), ("t01-00002 episode", "2"), ("t02-00003 episode", "3")];
        let mut answers = answers_of(&doc, &words(&pairs)).unwrap().overrides;
        (answers.identity, answers.season) = (Some(show_identity()), Some(1));
        let mut answers = naming_every_title(&doc, answers);
        assert_eq!(check(&doc, &answers), Ok(()));
        assert_eq!(answers.titles[3], TitleOverrideEntry { title: 3, role: TitleRole::Extra });
        for database in [Some(&database), None] {
            let again = planned(database, Some(&answers), Some(&first));
            assert_eq!(again.titles[3].role, extra(Some("Making of")), "{}", database.is_some());
            assert_eq!(planned(database, Some(&answers), Some(&again)).titles, again.titles);
        }
        answers.identity = Some(TmdbIdentity { kind: TmdbKind::Tv, id: SHOW + 1 });
        assert_eq!(planned(None, Some(&answers), Some(&first)).titles[3].role, an_extra());
    }

    /// A disc planned as a film that is a show after all: what the plan took for extras may be its episodes, so a title
    /// of episode length is suggested a number, and a shorter one stands as an extra.
    #[test]
    fn a_film_that_turns_out_to_be_a_show_suggests_numbers_for_its_extras() {
        let looks = [
            (0, "0:46:00", 1, VIDEO, "1000000000"),
            (1, "0:44:00", 2, VIDEO, "1000000000"),
            (2, "0:44:00", 3, VIDEO, "1000000000"),
            (3, "0:44:00", 4, VIDEO, "1000000000"),
            (4, "0:09:00", 5, VIDEO, "200000000"),
        ];
        let disc = pictured(&looks);
        let feature = PlannedRole::Feature { edition: None, theatrical: true };
        let mut ripped = vec![(0, feature, false)];
        ripped.extend((1..5).map(|number| (number, an_extra(), false)));
        let mut record = held(&disc, plan(&disc, Kind::Movie, &ripped, None));
        let given = keeping_extras(Given { tmdb: None, ..season_1() });
        let doc = sheet(&record, &disc, &given);
        assert!(doc.tv && doc.extras.is_empty());
        assert_eq!(lines(&doc), vec![vec![1], vec![2], vec![3], vec![4], vec![]]);
        assert_eq!(standing_words(&doc), ["", "", "", "", EXTRA]);
        assert_eq!(doc.not_ripped, 0);
        let text = render(&doc);
        assert_eq!(title_rows(&text)[3..], ["title 3   44:00   episode 4", "title 4   9:00    an extra"], "{text}");

        // One that the user called an extra stays one, and one that was not copied has no file to be an episode.
        record.plan.as_mut().unwrap().titles[1].remembered = true;
        record.titles[2].left_out = Some("it could not be read".to_string());
        let doc = sheet(&record, &disc, &given);
        assert_eq!(lines(&doc), vec![vec![1], vec![], vec![], vec![2], vec![]]);
        assert_eq!(standing_words(&doc), ["", EXTRA, EXTRA, "", EXTRA]);
        let text = render(&doc);
        assert!(text.contains("\n   title 2   44:00   an extra, not copied   it could not be read\n"), "{text}");
    }

    /// The other way round (KP6-R12): the film may be among what the plan of a show took for extras, so each has its
    /// line on the film's sheet, and stays an extra when it is not named.
    #[test]
    fn a_show_that_turns_out_to_be_a_film_lists_its_extras() {
        let (disc, mut record) = three_and_two_extras();
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let given = keeping_extras(Given { with, tmdb: None, ..Given::default() });
        let doc = sheet(&record, &disc, &given);
        assert!(!doc.tv && doc.extras_kept && doc.extras.is_empty());
        assert_eq!(standing_words(&doc), ["episode", "episode", "episode", EXTRA, EXTRA]);
        assert!(doc.titles.iter().all(|title| title.items[0].answers == ["feature", "cut", EXTRA, NOT_WANTED]));
        let text = render(&doc);
        assert!(text.contains("title t04-00005   0:09:00   1 chapter   1.0 GB   an extra\n"), "{text}");
        assert!(!text.contains("beside the movie"), "{text}");
        let pairs = [("t00-00001 title", "not_wanted"), ("t01-00002 title", "extra"), ("t02-00003 title", "feature")];
        let answers = answers_of(&doc, &words(&pairs)).unwrap().overrides;
        let roles: Vec<&TitleRole> = answers.titles.iter().map(|entry| &entry.role).collect();
        let extra = &TitleRole::Extra;
        assert_eq!(roles, [&TitleRole::Ignored, extra, &TitleRole::Feature, extra, extra]);
        assert_eq!(check(&doc, &answers), Ok(()));

        // One that was not copied from the disc is no film either.
        record.titles[4].left_out = Some("there was no room for it".to_string());
        let doc = sheet(&record, &disc, &given);
        let refused = not_copied_words(4, "there was no room for it");
        let title = &doc.titles[4];
        assert!(title.not_extracted && title.items[0].path.is_none());
        assert_eq!(title.items[0].answers, [EXTRA, NOT_WANTED]);
        for word in ["feature", "cut Extended Cut", "cut"] {
            assert_eq!(answers_of(&doc, &words(&[("t04-00005 title", word)])), Err(refused.clone()), "{word}");
        }
        let mut film = answers.clone();
        film.titles[4].role = TitleRole::Feature;
        assert_eq!(check(&doc, &film), Err(refused));
        assert_eq!(check(&doc, &answers), Ok(()));
        let text = render(&doc);
        assert!(text.contains("1.0 GB   an extra, not copied   there was no room for it\n"), "{text}");
    }

    /// The film of a disc that was planned as a show can be one of its extras: the lengths that TMDb gives are held
    /// against them too, so the sheet does not say that no title fits. A shorter extra is no cut of the film.
    #[test]
    fn an_extra_as_long_as_the_film_is_suggested_as_it() {
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let tmdb = TmdbRecord { identity: film, runtime: Some(130), seasons: vec![], ..show_record(3) };
        let disc = bluray(&[(0, "0:22:00", 1), (1, "0:22:00", 2), (2, "0:09:00", 3), (3, "2:10:00", 4)]);
        let ripped = [
            (0, suggestion(Some(3), vec![1]), true),
            (1, suggestion(Some(3), vec![2]), true),
            (2, an_extra(), false),
            (3, an_extra(), false),
        ];
        let record = held(&disc, plan(&disc, Kind::Tv, &ripped, None));
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let doc = sheet(&record, &disc, &keeping_extras(Given { with, tmdb: Some(tmdb), ..Given::default() }));
        let proposed: Vec<Option<&str>> = doc.titles.iter().map(|title| title.items[0].proposed.as_deref()).collect();
        assert_eq!(proposed, [Some("cut"), Some("cut"), None, Some("feature")]);
        let text = render(&doc);
        assert!(text.contains("Title t03-00004 fits it and is suggested as the movie;"), "{text}");
        assert_eq!((doc.not_ripped, doc.identity.short), (0, None));
    }

    /// PU-15: where the disc's first episode is asked for, an extra wants no number and stands after the titles that
    /// do.
    #[test]
    fn an_extra_wants_no_number_beside_the_question_for_the_first_episode() {
        let (disc, mut record) = three_and_two_extras();
        record.plan.as_mut().unwrap().evidence.name = disc_name(None, Some("MADE_UP_S3_D2"));
        let doc = sheet(&record, &disc, &keeping_extras(Given::default()));
        assert_eq!(doc.show.as_ref().unwrap().first, Some(FirstEpisode::Ask(2)));
        let text = render(&doc);
        let expected = [
            "title 0   22:00   ?",
            "title 1   22:00   ?",
            "title 2   22:00   ?",
            "title 3   22:00   an extra",
            "title 4   9:00    an extra",
        ];
        assert_eq!(title_rows(&text), expected, "{text}");
    }

    /// A show that is held for a subtitle has no row for its titles, so the sheet counts its extras. With the rows on
    /// the sheet nothing counts them again.
    #[test]
    fn a_show_s_sheet_without_rows_counts_its_extras() {
        let (disc, mut record) = three_and_two_extras();
        let planned = record.plan.as_mut().unwrap();
        planned.reviews = vec![];
        planned.titles.iter_mut().for_each(|title| title.suggested = false);
        for title in &mut record.titles[..3] {
            let number = title.scan_title;
            title.decision = Some(decided(&disc, number, &format!(r"M:\Shows\Made Up\{number}.mkv")));
        }
        record.titles[0].decision.as_mut().unwrap().reviews = vec![ReviewReason::SubtitleAmbiguous];
        let given = |all: bool| keeping_extras(Given { all, ..Given::default() });
        let doc = sheet(&record, &disc, &given(false));
        assert!(doc.tv && doc.extras.is_empty());
        assert_eq!(doc.points.iter().map(|point| point.kind).collect::<Vec<_>>(), [PointKind::Subtitles]);
        let text = render(&doc);
        assert!(text.contains("\n\n2 extras are filed too. They need no answer.\n"), "{text}");
        let text = render(&sheet(&record, &disc, &given(true)));
        assert!(text.contains("title 4   9:00    an extra") && !text.contains("filed too"), "{text}");
        // One that was not copied is not filed.
        record.titles[4].left_out = Some("it could not be read".to_string());
        let text = render(&sheet(&record, &disc, &given(false)));
        assert!(text.contains("\n\n1 extra is filed too. It needs no answer.\n"), "{text}");
    }

    /// With a row for another extra the count says "more". `build` gives a show's sheet a row for every extra or for
    /// none, so one row is taken from the point by hand here.
    #[test]
    fn a_show_s_count_says_more_beside_a_row_for_another_extra() {
        let (disc, record) = three_and_two_extras();
        let mut doc = sheet(&record, &disc, &keeping_extras(Given::default()));
        let point = doc.points.iter_mut().find(|point| point.kind == PointKind::Titles).unwrap();
        let rows = point.items.len();
        point.items.retain(|id| id != "t04-00005 episode");
        assert_eq!(point.items.len(), rows - 1, "{:?}", point.items);
        let text = render(&doc);
        assert!(text.contains("\n1 more extra is filed too. It needs no answer.\n"), "{text}");
    }

    /// While extras are kept, a title that looks like a special feature is suggested as an extra, with today's reason.
    #[test]
    fn a_title_that_looks_like_a_special_feature_is_suggested_as_an_extra() {
        let (disc, record, given) = held_pictured(&feature_and_three_episodes());
        let doc = sheet(&record, &disc, &keeping_extras(given));
        let expected = r#"Episodes: 4 titles are long enough to be episodes.
   The disc's name says season 1.
   The suggestions follow the order of the disc's playlists
   and start at episode 1: no earlier disc of this season is known.
   1 title looks like a special feature and is suggested as an extra.
   To check one, play it from: S:\staging\job-1\rip

   Season?     [Enter = 1]
   title 7   35:00   an extra?   smaller picture than the other titles
   title 1   42:00   episode 1   "Made Up One"     TMDb 42 min
   title 2   33:20   episode 2   "Made Up Two"     TMDb 33 min
   title 3   31:00   episode 3   "Made Up Three"   TMDb 31 min
   Each title:  Enter = as shown   a number, or 12-13 for two   s2e5 for another season   x an extra   n not wanted"#;
        let text = render(&doc);
        assert_eq!(episodes_point(&text), expected, "\n{text}");
        // It is a suggestion, so the title still waits for its answer.
        let title = doc.titles.iter().find(|title| title.scan_title == 7).unwrap();
        let line = title.episode.as_ref().unwrap();
        assert_eq!((line.extra, line.suggested, line.left_out), (true, true, Some(LeftOut::Picture)));
        assert!(waits_for_an_answer(&title.items[0]) && !wants_a_number(line));
        let kept = [("t01-00002 episode", "1"), ("t02-00003 episode", "2"), ("t03-00004 episode", "3")];
        let answers = answers_of(&doc, &words(&kept)).unwrap().overrides;
        // The refusal names the word that the sheet suggests. Without extras it does not.
        let refused = "job job-1: title 7 has no episode. Give every title an episode number, or mark it an extra or \
                       not wanted.";
        assert_eq!(check(&doc, &answers), Err(refused.to_string()));
        assert_eq!(every_title_named(&doc, &answers), Err(refused.to_string()));
        let (disc, record, given) = held_pictured(&feature_and_three_episodes());
        let doc = sheet(&record, &disc, &given);
        let refused = "job job-1: title 7 has no episode. Give every title an episode number, or mark it not wanted.";
        assert_eq!(check(&doc, &answers), Err(refused.to_string()));

        // Two are counted in the plural.
        let looks = [
            (8, "0:36:00", 1, VIDEO, "1000000000"),
            (7, "0:35:00", 2, VIDEO, "1000000000"),
            (1, "0:42:00", 3, VIDEO_UHD, "1000000000"),
            (2, "0:33:20", 4, VIDEO_UHD, "1000000000"),
        ];
        let (disc, record, given) = held_pictured(&looks);
        let text = render(&sheet(&record, &disc, &keeping_extras(given)));
        assert!(text.contains("\n   2 titles look like special features and are suggested as extras.\n"), "{text}");
        assert!(!text.contains("not wanted?"), "{text}");
    }

    /// PU-16 beside extras: a play-all repeats other titles, so it is no extra, and it is counted by itself.
    #[test]
    fn a_play_all_stays_not_wanted_on_the_sheet() {
        let looks = [
            (0, "0:35:00", 1, VIDEO, "1000000000"),
            (1, "1:28:00", 2, VIDEO, "2000000000"),
            (2, "0:44:00", 3, VIDEO, "1000000000"),
            (3, "0:44:00", 4, VIDEO, "1000000000"),
        ];
        let (disc, record, mut given) = held_dvd(&looks);
        let listed = &mut given.tmdb.as_mut().unwrap().seasons[0].episodes;
        for (episode, minutes) in listed.iter_mut().zip([44, 44, 35]) {
            episode.runtime = Some(minutes);
        }
        let doc = sheet(&record, &disc, &keeping_extras(given));
        let text = render(&doc);
        let point = episodes_point(&text);
        let count = "   1 title looks like a special feature and is suggested as an extra.\n   \
                     1 title looks like a play-all of other titles and is suggested as not wanted.\n   To check one";
        assert!(point.contains(count), "{point}");
        let row = |number: u32| {
            let title = doc.titles.iter().find(|title| title.scan_title == number).unwrap();
            episode_row(title, doc.show.as_ref().unwrap())
        };
        assert_eq!(row(0), "title 0   35:00   an extra?   the other titles fit TMDb's running times without it");
        assert_eq!(row(1), "title 1   1:28:00   not wanted?   a play-all: as long as other titles in a row");
    }

    /// An extra that was left out has no file, on the sheet of a job that was not copied whole too: it can be an extra
    /// or not wanted, and nothing else.
    #[test]
    fn an_extra_that_was_left_out_takes_no_other_role() {
        let (disc, mut record) = three_and_two_extras();
        record.titles[4].left_out = Some("it could not be read".to_string());
        let doc = sheet(&record, &disc, &keeping_extras(Given::default()));
        let title = &doc.titles[4];
        assert_eq!(title.left_out.as_deref(), Some("it could not be read"));
        assert!(title.not_extracted && title.staged_path.is_none());
        assert_eq!((title.items[0].stands.as_str(), title.items[0].path.as_ref()), (EXTRA, None));
        assert_eq!(title.items[0].answers, [EXTRA, NOT_WANTED]);
        let text = render(&doc);
        assert!(text.contains("\n   title 4   9:00    an extra, not copied   it could not be read\n"), "{text}");
        let refused = not_copied_words(4, "it could not be read");
        for word in ["4", "s1e4", "episode", "4-5"] {
            assert_eq!(answers_of(&doc, &words(&[("t04-00005 episode", word)])), Err(refused.clone()), "{word}");
        }
        let numbers = |last: TitleRole| {
            let of = |title: u32| (title, episodes(3, &[title + 1]));
            given(&[of(0), of(1), of(2), (3, TitleRole::Extra), (4, last)])
        };
        assert_eq!(check(&doc, &numbers(episodes(3, &[4]))), Err(refused));
        for role in [TitleRole::Extra, TitleRole::Ignored] {
            assert_eq!(check(&doc, &numbers(role)), Ok(()));
        }
        let unwanted = answers_of(&doc, &words(&[("t04-00005 episode", "n")])).unwrap().overrides;
        assert_eq!(unwanted, given(&[(4, TitleRole::Ignored)]));

        // Said to be not wanted, it still has no file.
        record.plan.as_mut().unwrap().titles[4].role = PlannedRole::NotWanted;
        let doc = sheet(&record, &disc, &keeping_extras(Given::default()));
        assert_eq!(episode_row(&doc.titles[4], doc.show.as_ref().unwrap()), "title 4   9:00   not wanted");
        assert!(answers_of(&doc, &words(&[("t04-00005 episode", "4")])).is_err());
    }

    /// After a copy with the extras kept, a title that the user leaves open is not called unwanted: the answers do not
    /// name it, and the plan made again finds the extras among those titles (KP6-E3).
    #[test]
    fn a_title_left_open_after_a_copy_is_not_called_unwanted() {
        let mut titles = COPIED.to_vec();
        titles.push(MENU_LOOP);
        let disc = copied_disc(&titles);
        let mut record = copy_hold(&disc, &[LACKING]);
        // An extra that the plan found already shows so, though nothing stands.
        record.plan.as_mut().unwrap().titles[4].role = an_extra();
        let given_with = keeping_extras(season_1());
        let doc = copy_sheet(&record, &given_with, &disc);
        assert!(standing_words(&doc).iter().all(|stands| stands.is_empty()));
        let text = render(&doc);
        assert!(text.contains(&format!("\n   title 4   11:00   an extra\n   To play: {}\n", stream_file(4))), "{text}");
        assert!(text.contains("\n   title 3   11:00   no suggestion\n"), "{text}");
        let each = "   Each title:  Enter = as shown, or lazymkv decides where nothing is shown   a number, or 12-13 \
                    for two   s2e5 for another season   x an extra   n not wanted\n";
        assert!(text.contains(each), "{text}");

        let named = given(&[(1, episodes(1, &[1])), (2, episodes(1, &[2]))]);
        assert_eq!(naming_every_title(&doc, named.clone()), named);
        assert_eq!(check(&doc, &named), Ok(()));
        let answers = Overrides { identity: Some(show_identity()), season: Some(1), ..named };
        let again = crate::plan::plan(&PlanInputs {
            disc: &disc,
            fingerprint: Some(FINGERPRINT),
            disc_id: None,
            lookups: LookupInputs::default(),
            remembered: None,
            overrides: Some(&answers),
            earlier: record.plan.as_ref(),
            sessions: &[],
            library: &LibraryFacts::default(),
            settings: &given_with.settings,
        })
        .unwrap();
        let role = |number: u32| again.titles.iter().find(|title| title.title == number).unwrap().role.clone();
        assert_eq!(role(1), suggestion(Some(1), vec![1]));
        // Titles 3 and 4 are no part of the episodes named, so they are extras. Title 0, which plays both, is none, nor
        // are the clips of an episode and a loop.
        assert_eq!((role(3), role(4)), (an_extra(), an_extra()));
        assert!([0, 5, 6, 7, 9].into_iter().all(|number| role(number) == PlannedRole::NotWanted));

        // A title that the copy lacks can be called an extra, which is then left out, and no episode.
        let lacking = |role: TitleRole| given(&[(1, episodes(1, &[1])), (LACKING, role)]);
        assert_eq!(check(&doc, &lacking(TitleRole::Extra)), Ok(()));
        assert_eq!(check(&doc, &lacking(episodes(1, &[2]))), Err(not_in_copy(LACKING, "").message));
        assert_eq!(check(&doc, &given(&[(1, TitleRole::Extra)])), Err(nothing_to_extract().message));
    }

    /// Without extras a show's sheet has none of their words and keys, and refuses the word in today's sentence.
    #[test]
    fn without_extras_a_show_s_sheet_is_as_before() {
        let (disc, record, mut given) = held_pictured(&feature_and_three_episodes());
        let today = render(&sheet(&record, &disc, &given));
        given.settings.keep = Some(Keep { extras: Some(KeepOrLeave::LeaveOut), ..todays_answers() });
        let doc = sheet(&record, &disc, &given);
        assert_eq!(render(&doc), today);
        let written = serde_json::to_string(&doc).unwrap();
        assert!(!written.contains("extra"), "{written}");
        let refused = "\"x\" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, or n.";
        assert_eq!(answers_of(&doc, &words(&[("t01-00002 episode", "x")])), Err(refused.to_string()));
        // While extras are kept the refusal names the word for one.
        let refused = "\"y\" is not an episode answer. Type a number, 12-13 for two, s2e5 for another season, x for \
                       an extra, or n.";
        let doc = sheet(&record, &disc, &keeping_extras(given));
        assert_eq!(answers_of(&doc, &words(&[("t01-00002 episode", "y")])), Err(refused.to_string()));
    }

    #[test]
    fn a_title_with_numbers_but_no_season_is_refused() {
        // Numbers that stand with no season, as a database can give them (T43-E55: a suggestion is not named).
        let (disc, mut record) = three();
        record.plan.as_mut().unwrap().evidence.name = None;
        for planned in &mut record.plan.as_mut().unwrap().titles {
            planned.role = suggestion(None, vec![planned.title + 1]);
            planned.suggested = false;
        }
        let doc = sheet(&record, &disc, &Given::default());
        assert_eq!(doc.show.as_ref().unwrap().season, None);
        let answers = answers_of(&doc, &words(&[("t00-00001 episode", "s3e1")])).unwrap();
        let refused = "job job-1: title 1 has no season. Answer the season too (season=N).";
        assert_eq!(check(&doc, &answers.overrides), Err(refused.to_string()));
        // A season answer gives the shown lines their season.
        let answers = answers_of(&doc, &words(&[("t00-00001 episode", "s3e1"), (SEASON_ID, "3")])).unwrap();
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        let every = naming_every_title(&doc, answers.overrides);
        let expected = given(&[(0, episodes(3, &[1])), (1, episodes(3, &[2])), (2, episodes(3, &[3]))]);
        assert_eq!(every.titles, expected.titles);
        // The same numbers suggested with no season are not named: sentence 20, with or without a season answer.
        for planned in &mut record.plan.as_mut().unwrap().titles {
            planned.suggested = true;
        }
        let doc = sheet(&record, &disc, &Given::default());
        assert!(doc.titles.iter().all(|title| title.episode.as_ref().is_some_and(|line| line.suggested)));
        let no_episode =
            "job job-1: title 1 has no episode. Give every title an episode number, or mark it not wanted.";
        for pairs in [vec![("t00-00001 episode", "s3e1")], vec![("t00-00001 episode", "s3e1"), (SEASON_ID, "3")]] {
            let answers = answers_of(&doc, &words(&pairs)).unwrap();
            assert_eq!(check(&doc, &answers.overrides), Err(no_episode.to_string()), "{pairs:?}");
        }
    }

    #[test]
    fn an_episode_answer_equal_to_what_stands_gives_nothing() {
        let (_, doc) = mapped();
        let answers = answers_of(&doc, &words(&[("t00-00001 episode", "1"), ("t01-00002 episode", "s3e2")])).unwrap();
        assert!(answers.overrides.titles.is_empty(), "{:?}", answers.overrides);
        let answers = answers_of(&doc, &words(&[("t00-00001 episode", "4")])).unwrap();
        assert_eq!(answers.overrides.titles, given(&[(0, episodes(3, &[4]))]).titles);
        // An id the sheet does not hold, and a film's title id on a show's sheet.
        assert_eq!(
            answers_of(&doc, &words(&[("t09-00010 episode", "4")])).map(|_| ()),
            Err("no item \"t09-00010 episode\" on this sheet".to_string())
        );
        assert_eq!(
            answers_of(&doc, &words(&[("t00-00001 title", "feature")])).map(|_| ()),
            Err("no item \"t00-00001 title\" on this sheet".to_string())
        );
        assert_eq!(answers_of(&doc, &words(&[("t00-00001 episode", "1x4")])).map(|_| ()), Err(not_an_episode("1x4")));
    }

    #[test]
    fn an_episode_tmdb_does_not_list_is_noted_before_filing() {
        let (disc, record, given_example) = example();
        let doc = sheet(&record, &disc, &given_example);
        let show = doc.show.as_ref().unwrap();
        let answers = given(&[
            (0, episodes(3, &[22, 23])),
            (1, episodes(3, &[24])),
            (2, episodes(2, &[30])),
            (3, TitleRole::Ignored),
        ]);
        assert_eq!(
            unlisted_notes(show, &answers.titles),
            vec![
                "Episode 23 is not in TMDb's list for season 3 (22 episodes), so its file will carry no episode name."
                    .to_string(),
                "Episode 24 is not in TMDb's list for season 3 (22 episodes), so its file will carry no episode name."
                    .to_string(),
            ]
        );
        // With TMDb's list not in hand nothing is said.
        let doc = sheet(&record, &disc, &Given { tmdb: None, ..given_example });
        assert!(unlisted_notes(doc.show.as_ref().unwrap(), &answers.titles).is_empty());
    }

    const ENG_PGS: &[(u32, &str)] =
        &[(1, "Subtitles"), (3, "eng"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];

    /// A Blu-ray of 22-minute titles 0, 1 and so on (playlists 1, 2 and so on), each with video 0, English Dolby
    /// Digital 1 and English PGS at the stream numbers `subs` gives it.
    pub(crate) fn subtitled(subs: &[&[u32]]) -> Disc {
        let streams: Vec<Vec<(u32, &[(u32, &str)])>> = subs
            .iter()
            .map(|numbers| {
                let mut streams: Vec<(u32, &[(u32, &str)])> = vec![(0, VIDEO), (1, ENG_AC3)];
                streams.extend(numbers.iter().map(|number| (*number, ENG_PGS)));
                streams
            })
            .collect();
        let attrs: Vec<Vec<(u32, String)>> = (1..=subs.len())
            .map(|playlist| {
                vec![
                    (8, "1".to_string()),
                    (9, "0:22:00".to_string()),
                    (11, "1000000000".to_string()),
                    (16, format!("{playlist:05}.mpls")),
                    (26, playlist.to_string()),
                ]
            })
            .collect();
        let borrowed: Vec<Vec<(u32, &str)>> =
            attrs.iter().map(|attrs| attrs.iter().map(|(id, value)| (*id, value.as_str())).collect()).collect();
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = borrowed
            .iter()
            .zip(&streams)
            .enumerate()
            .map(|(at, (attrs, streams))| (at as u32, attrs.as_slice(), streams.as_slice()))
            .collect();
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap()
    }

    /// A subtitle track kept as regular English from the timing of its lines.
    fn regular(stream: u32) -> SubtitleTrack {
        SubtitleTrack {
            stream,
            role: SubtitleRole::Regular,
            name: "English".to_string(),
            forced: false,
            hearing_impaired: false,
            commentary: false,
            default: false,
            events: Some(900),
            closed_captions: false,
            parent: None,
            decided_by: "alignment".to_string(),
        }
    }

    /// Scan title `number`'s audio stream 1, kept and played by default.
    fn default_audio(disc: &Disc, number: u32) -> AudioTrack {
        let scanned = disc.titles[&number].streams.iter().find(|stream| stream.number == 1).unwrap();
        AudioTrack {
            stream: 1,
            language: scanned.language.clone(),
            group: LangGroup::English,
            codec: scanned.codec.clone(),
            file_codec: scanned.file_codec.clone(),
            channels: scanned.channels.unwrap_or(0),
            tier: None,
            object: scanned.codec.object,
            sample_size: None,
            sample_rate: None,
            bitrate_kbps: None,
            first_of_language: true,
            name: "Dolby Digital 5.1".to_string(),
            default: true,
            original: true,
            kind: None,
        }
    }

    /// A show's job over every title of `disc`, planned as unmapped suggestions of season 3 from episode 1, each title
    /// decided with its subtitle streams kept as regular English and held for `reasons`; a title held for
    /// commentary_detected keeps its audio stream 1.
    pub(crate) fn tracked(disc: &Disc, reasons: &[ReviewReason]) -> JobRecord {
        let count = disc.titles.len() as u32;
        let ripped: Vec<(u32, PlannedRole, bool)> =
            (0..count).map(|number| (number, suggestion(Some(3), vec![number + 1]), true)).collect();
        let mut planned = plan(disc, Kind::Tv, &ripped, Some("MADE_UP_S3_D1"));
        planned.reviews = vec![ReviewReason::TvUnmapped];
        let mut record = held(disc, planned);
        for title in &mut record.titles {
            let number = title.scan_title;
            let mut decision = decided(disc, number, &format!(r"M:\Shows\Made Up\{number}.mkv"));
            let streams = disc.titles[&number].streams.iter().filter(|stream| stream.kind == StreamKind::Subtitles);
            decision.subtitles.kept = streams.map(|stream| regular(stream.number)).collect();
            if reasons.contains(&ReviewReason::CommentaryDetected) {
                decision.audio.kept = vec![default_audio(disc, number)];
            }
            decision.reviews = reasons.to_vec();
            title.decision = Some(decision);
        }
        record
    }

    /// The document's points of `kind`.
    fn points_of(doc: &ReviewDoc, kind: PointKind) -> Vec<&Point> {
        doc.points.iter().filter(|point| point.kind == kind).collect()
    }

    const SUBTITLES_SAID: &str = "two full English tracks that do not match each other. lazymkv cannot tell which one \
         carries the movie's dialogue.";

    /// T43-R19, sentence 19: three episode titles with the same two English subtitle tracks, each held for
    /// subtitle_ambiguous, are one point that covers the three, with the first title's items and its three lines.
    #[test]
    fn titles_with_the_same_tracks_and_verdicts_are_one_group() {
        let disc = subtitled(&[&[2, 3], &[2, 3], &[2, 3]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let keys: Vec<String> = (0..3).map(|number| key(&disc, number)).collect();
        let said = |line: &str| vec![format!("{line} one"), format!("{line} two"), format!("{line} three")];
        let mut lines: BTreeMap<(String, u32), Vec<String>> = BTreeMap::new();
        for title in &keys {
            lines.insert((title.clone(), 2), said("Where is it"));
            lines.insert((title.clone(), 3), said("He went home"));
        }
        let doc = sheet_with_lines(&record, &disc, &Given::default(), &lines);
        let subtitles = points_of(&doc, PointKind::Subtitles);
        assert_eq!(subtitles.len(), 1, "{:?}", doc.points);
        let point = subtitles[0];
        assert_eq!(point.group, keys);
        assert_eq!(point.title_key.as_deref(), Some(keys[0].as_str()));
        assert_eq!(point.items, vec![format!("{} sub 2", keys[0]), format!("{} sub 3", keys[0])]);
        assert_eq!(point.reasons, vec![ReviewReason::SubtitleAmbiguous]);
        let grouped = format!("Subtitles, episodes 1 to 3 (3 titles with the same tracks): {SUBTITLES_SAID}");
        assert_eq!(point.sentence, grouped);
        let text = render(&doc);
        let expected = r#"
2. Subtitles, episodes 1 to 3 (3 titles with the same tracks): two full English tracks that do not match each other.
   lazymkv cannot tell which one carries the movie's dialogue.

   track 2  English  900 lines   "Where is it one" / "Where is it two" / "Where is it three"
   track 3  English  900 lines   "He went home one" / "He went home two" / "He went home three"
   To watch first: S:\staging\job-1\rip\t00-00001\title.mkv

   As it stands: track 2 regular, track 3 regular.
"#;
        assert!(text.contains(expected), "\n{text}");
        // The first title's lines only: each line is on the sheet once.
        assert_eq!(text.matches("He went home two").count(), 1, "\n{text}");
    }

    /// T43-R19: a title whose subtitle streams are not the others' is its own point.
    #[test]
    fn a_title_with_another_track_is_its_own_group() {
        let disc = subtitled(&[&[2, 3], &[2, 3], &[2, 3, 4]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let subtitles = points_of(&doc, PointKind::Subtitles);
        assert_eq!(subtitles.len(), 2, "{:?}", doc.points);
        assert_eq!(subtitles[0].group, vec![key(&disc, 0), key(&disc, 1)]);
        let grouped = format!("Subtitles, episodes 1 to 2 (2 titles with the same tracks): {SUBTITLES_SAID}");
        assert_eq!(subtitles[0].sentence, grouped);
        assert_eq!(subtitles[1].title_key, Some(key(&disc, 2)));
        assert!(subtitles[1].group.is_empty());
        assert_eq!(subtitles[1].sentence, format!("Subtitles: {SUBTITLES_SAID}"));
    }

    /// T43-R19: the same streams with another verdict on one title (its second track dropped as the disc's
    /// commentary) are another group.
    #[test]
    fn a_title_with_another_verdict_is_its_own_group() {
        let disc = subtitled(&[&[2, 3], &[2, 3], &[2, 3]]);
        let mut record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let decision = record.titles[1].decision.as_mut().unwrap();
        decision.subtitles.kept.truncate(1);
        decision.subtitles.dropped = vec![(3, SubtitleDrop::DirectorsComments)];
        let doc = sheet(&record, &disc, &Given::default());
        let subtitles = points_of(&doc, PointKind::Subtitles);
        assert_eq!(subtitles.len(), 2, "{:?}", doc.points);
        assert_eq!(subtitles[0].group, vec![key(&disc, 0), key(&disc, 2)]);
        // Episodes 1 and 3 are no run.
        assert!(subtitles[0].sentence.starts_with("Subtitles, episodes 1 and 3 (2 titles with the same tracks): "));
        assert_eq!(subtitles[1].title_key, Some(key(&disc, 1)));
        assert!(subtitles[1].group.is_empty());
    }

    /// T43-R19: a title's audio point and its subtitles point are grouped each with its own kind.
    #[test]
    fn audio_and_subtitle_points_are_grouped_apart() {
        let disc = subtitled(&[&[2, 3], &[2, 3], &[2, 3]]);
        let record = tracked(&disc, &[ReviewReason::CommentaryDetected, ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let keys: Vec<String> = (0..3).map(|number| key(&disc, number)).collect();
        let (audio, subtitles) = (points_of(&doc, PointKind::Audio), points_of(&doc, PointKind::Subtitles));
        assert_eq!((audio.len(), subtitles.len()), (1, 1), "{:?}", doc.points);
        assert_eq!(audio[0].group, keys);
        assert_eq!(audio[0].items, vec![format!("{} audio 1", keys[0])]);
        assert!(audio[0].sentence.starts_with("Audio, episodes 1 to 3 (3 titles with the same tracks): "));
        assert_eq!(subtitles[0].group, keys);
        assert_eq!(subtitles[0].items, vec![format!("{} sub 2", keys[0]), format!("{} sub 3", keys[0])]);
    }

    /// A film's sheet, and a group of one title, are as before: no group, the reason's own sentence, and no `group`
    /// key in the JSON.
    #[test]
    fn a_films_points_and_a_one_title_group_have_no_group() {
        let disc = subtitled(&[&[2, 3], &[2, 3]]);
        let mut record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let plan = record.plan.as_mut().unwrap();
        plan.kind = Kind::Movie;
        plan.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900403 });
        plan.reviews = vec![];
        for (at, planned) in plan.titles.iter_mut().enumerate() {
            planned.role = PlannedRole::Feature { edition: None, theatrical: at == 0 };
            planned.suggested = false;
        }
        let doc = sheet(&record, &disc, &Given::default());
        assert!(!doc.tv);
        let subtitles = points_of(&doc, PointKind::Subtitles);
        assert_eq!(subtitles.len(), 2, "{:?}", doc.points);
        for point in subtitles {
            assert!(point.group.is_empty());
            assert_eq!(point.sentence, format!("Subtitles: {SUBTITLES_SAID}"));
            let json = serde_json::to_string(point).unwrap();
            assert!(!json.contains("\"group\""), "{json}");
        }
        // A show's title whose tracks no other title has: its point alone, as before.
        let disc = subtitled(&[&[2, 3]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let subtitles = points_of(&doc, PointKind::Subtitles);
        assert_eq!(subtitles.len(), 1);
        assert!(subtitles[0].group.is_empty());
        assert_eq!(subtitles[0].sentence, format!("Subtitles: {SUBTITLES_SAID}"));
        assert!(!serde_json::to_string(subtitles[0]).unwrap().contains("\"group\""));
    }

    /// T43-R19: `--all` builds no groups.
    #[test]
    fn with_all_nothing_is_grouped() {
        let disc = subtitled(&[&[2, 3], &[2, 3], &[2, 3]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given { all: true, ..Given::default() });
        let subtitles = points_of(&doc, PointKind::Subtitles);
        assert_eq!(subtitles.len(), 3, "{:?}", doc.points);
        assert!(doc.points.iter().all(|point| point.group.is_empty()));
        assert!(subtitles.iter().all(|point| point.sentence == format!("Subtitles: {SUBTITLES_SAID}")));
    }

    /// T43-R19: the group's answer reaches each title's stream at the same position, not the same number.
    #[test]
    fn a_groups_answer_reaches_each_title_by_position_when_stream_numbers_differ() {
        let disc = subtitled(&[&[4, 5], &[6, 7]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let (a, b) = (key(&disc, 0), key(&disc, 1));
        let point = points_of(&doc, PointKind::Subtitles)[0];
        assert_eq!(point.group, vec![a.clone(), b.clone()]);
        assert_eq!(
            group_items(&doc, point, &b),
            vec![(format!("{a} sub 4"), format!("{b} sub 6")), (format!("{a} sub 5"), format!("{b} sub 7"))]
        );
        assert_eq!(group_items(&doc, point, "t09-00010"), vec![]);
        let given = words(&[("t00-00001 sub 5", "sdh")]);
        assert_eq!(expand_groups(&doc, &given), words(&[("t00-00001 sub 5", "sdh"), ("t01-00002 sub 7", "sdh")]));
        let answers = answers_of(&doc, &given).unwrap();
        let entries: Vec<(u32, u32)> =
            answers.overrides.subtitles.iter().map(|entry| (entry.title, entry.stream)).collect();
        assert_eq!(entries, vec![(0, 5), (1, 7)]);
        assert_eq!(answers.labels.len(), 2);
        // `check` takes the repeated answer as the title's own, once the episodes are given.
        let given = words(&[("t00-00001 sub 5", "sdh"), ("t00-00001 episode", "1"), ("t01-00002 episode", "2")]);
        let answers = answers_of(&doc, &given).unwrap();
        assert_eq!(answers.overrides.subtitles.len(), 2);
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
    }

    /// KP3-R9: a group's answer names the track of each title; one that came from Enter names none, and neither does
    /// Enter for one title beside a word for the group (KP3-E1).
    #[test]
    fn a_groups_answer_names_every_id_it_reaches() {
        let disc = subtitled(&[&[4, 5], &[6, 7]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let (first, second) = ("t00-00001 sub 5", "t01-00002 sub 7");
        let named = |given: &[(&str, &str)], by_enter: &[&str]| -> Vec<(String, String)> {
            let by_enter = by_enter.iter().map(|id| id.to_string()).collect();
            let answers = answers_given(&doc, &words(given), &by_enter).unwrap();
            let typed = answers_of(&doc, &words(given)).unwrap().overrides;
            let stays = answers.overrides.stays.clone();
            assert_eq!(answers.overrides, Overrides { stays: stays.clone(), ..typed });
            // Only a word of the user's own holds a track that stands so.
            let stands = answers.named.values().filter(|word| *word == "regular").count();
            assert_eq!((stays.subtitles.len(), stays.audio.len()), (stands, 0));
            answers.named.into_iter().collect()
        };
        // The word that stands is repeated as any other.
        for word in ["regular", "sdh"] {
            assert_eq!(named(&[(first, word)], &[]), words(&[(first, word), (second, word)]));
            assert_eq!(named(&[(first, word)], &[first]), vec![]);
        }
        let each = [(first, "sdh"), (second, "regular")];
        assert_eq!(named(&each, &[]), words(&each));
        assert_eq!(named(&each, &[second]), words(&[(first, "sdh")]));
        assert_eq!(named(&each, &[first]), words(&[(second, "regular")]));
    }

    /// T43-R19: an answer to another title of the group is that title's alone, and it outranks the group's.
    #[test]
    fn an_answer_to_another_title_of_the_group_is_that_titles_alone() {
        let disc = subtitled(&[&[4, 5], &[6, 7]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let given = words(&[("t00-00001 sub 5", "sdh"), ("t01-00002 sub 7", "drop")]);
        assert_eq!(expand_groups(&doc, &given), given);
        let alone = words(&[("t01-00002 sub 7", "drop")]);
        assert_eq!(expand_groups(&doc, &alone), alone);
        let answers = answers_of(&doc, &given).unwrap();
        let actions: Vec<(u32, u32, SubtitleOverride)> =
            answers.overrides.subtitles.iter().map(|entry| (entry.title, entry.stream, entry.action.clone())).collect();
        assert_eq!(
            actions,
            vec![(0, 5, SubtitleOverride::Keep { role: SubtitleRole::Sdh }), (1, 7, SubtitleOverride::Drop)]
        );
    }

    /// Sentence 19: a grouped item's question offers `e` to answer each title by itself.
    #[test]
    fn the_question_of_a_grouped_item_offers_each_title_by_itself() {
        let disc = subtitled(&[&[2, 3], &[2, 3]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let item = doc.titles[0].items.iter().find(|item| item.id == "t00-00001 sub 2").unwrap();
        assert_eq!(
            group_question(item),
            "track 2 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop   e each title by itself     \
             [Enter = r]"
        );
        assert!(!question(item).contains("each title"));
        assert_eq!(EACH_LETTER, "e");
        assert_eq!(letter_word(item, EACH_LETTER), None);
    }

    /// T43-E27: a title answered by itself with its standing word keeps it: no repeat, and no override for it.
    #[test]
    fn a_standing_word_given_to_another_title_blocks_the_groups_answer() {
        let disc = subtitled(&[&[4, 5], &[6, 7]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let b = doc.titles[1].items.iter().find(|item| item.id == "t01-00002 sub 7").unwrap();
        assert_eq!(b.stands, "regular");
        let given = words(&[("t00-00001 sub 5", "sdh"), ("t01-00002 sub 7", "regular")]);
        assert_eq!(expand_groups(&doc, &given), given);
        let answers = answers_of(&doc, &given).unwrap();
        let entries: Vec<(u32, u32)> =
            answers.overrides.subtitles.iter().map(|entry| (entry.title, entry.stream)).collect();
        assert_eq!(entries, vec![(0, 5)]);
        assert_eq!(answers.labels.len(), 1);
    }

    /// T43-R19: another title's own answer wins when it comes before the first title's in `words`.
    #[test]
    fn another_titles_own_answer_wins_when_it_comes_first() {
        let disc = subtitled(&[&[4, 5], &[6, 7]]);
        let record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        let doc = sheet(&record, &disc, &Given::default());
        let given = words(&[("t01-00002 sub 7", "drop"), ("t00-00001 sub 5", "sdh")]);
        assert_eq!(expand_groups(&doc, &given), given);
        let answers = answers_of(&doc, &given).unwrap();
        let actions: Vec<(u32, u32, SubtitleOverride)> =
            answers.overrides.subtitles.iter().map(|entry| (entry.title, entry.stream, entry.action.clone())).collect();
        assert_eq!(
            actions,
            vec![(0, 5, SubtitleOverride::Keep { role: SubtitleRole::Sdh }), (1, 7, SubtitleOverride::Drop)]
        );
    }

    /// T43-R19: the same streams and the same `stands`, with another verdict alone on one title (its track kept as
    /// regular from how many lines it has, not from their timing), are two points.
    #[test]
    fn another_verdict_text_alone_is_another_group() {
        let disc = subtitled(&[&[2, 3], &[2, 3]]);
        let mut record = tracked(&disc, &[ReviewReason::SubtitleAmbiguous]);
        record.titles[1].decision.as_mut().unwrap().subtitles.kept[1].decided_by = "count".to_string();
        let doc = sheet(&record, &disc, &Given::default());
        let stands =
            |at: usize| -> Vec<&str> { doc.titles[at].items.iter().map(|item| item.stands.as_str()).collect() };
        assert_eq!(stands(0), stands(1));
        let subtitles = points_of(&doc, PointKind::Subtitles);
        assert_eq!(subtitles.len(), 2, "{:?}", doc.points);
        assert!(subtitles.iter().all(|point| point.group.is_empty()));
    }

    // Phase 4 pull request 4, Task 7: a show held after its copy (T44-R16 to T44-R20, T44-R22).

    /// One title of `copied_disc`: its scan title number, length, playlist number and segment map.
    type Copied<'a> = (u32, &'a str, u32, &'a str);

    /// A TV disc whose plan has no title: three titles of 22:00, each two clips, whose playlists put title 1 first,
    /// title 2 second and title 0 last; and the six clips of 11:00 on their own.
    pub(crate) const COPIED: [Copied<'static>; 9] = [
        (0, "0:22:00", 803, "1,2"),
        (1, "0:22:00", 801, "3,4"),
        (2, "0:22:00", 802, "5,6"),
        (3, "0:11:00", 11, "1"),
        (4, "0:11:00", 12, "2"),
        (5, "0:11:00", 13, "3"),
        (6, "0:11:00", 14, "4"),
        (7, "0:11:00", 15, "5"),
        (8, "0:11:00", 16, "6"),
    ];
    /// A menu loop of 20 minutes, one clip played twice: spec 8.2's candidate filter takes it out.
    const MENU_LOOP: Copied<'static> = (9, "0:20:00", 20, "7,7");
    /// The clip the copy's scan does not list.
    pub(crate) const LACKING: u32 = 8;

    /// A Blu-ray of `titles`, each with video, one English track, one chapter, 1 GB and its own segment map.
    pub(crate) fn copied_disc(titles: &[Copied]) -> Disc {
        let attrs: Vec<(u32, Vec<(u32, String)>)> = titles
            .iter()
            .map(|(number, length, playlist, segments)| {
                let attrs = vec![
                    (8, "1".to_string()),
                    (9, length.to_string()),
                    (11, "1000000000".to_string()),
                    (16, format!("{playlist:05}.mpls")),
                    (26, segments.to_string()),
                ];
                (*number, attrs)
            })
            .collect();
        let borrowed: Vec<(u32, Vec<(u32, &str)>)> = attrs
            .iter()
            .map(|(number, attrs)| (*number, attrs.iter().map(|(id, value)| (*id, value.as_str())).collect()))
            .collect();
        let streams: [(u32, &[(u32, &str)]); 2] = [(0, VIDEO), (1, ENG_AC3)];
        let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
            borrowed.iter().map(|(number, attrs)| (*number, attrs.as_slice(), &streams[..])).collect();
        disc(&parse(&scan_text(&[(1, "Blu-ray disc")], &titles))).unwrap()
    }

    /// A TV plan with no title and no identity, held after its copy (T36-R8): every title of `disc` offered as not
    /// wanted by `plan::offering`, each with its index in the copy's scan but `lacking`, which that scan does not list.
    pub(crate) fn copy_hold(disc: &Disc, lacking: &[u32]) -> JobRecord {
        let mut planned = plan(disc, Kind::Tv, &[], None);
        planned.identity = Identity {
            step: IdentityStep::Nothing,
            confidence: 0.0,
            tmdb: None,
            title: None,
            year: None,
            original_language: None,
            review: Some(ReviewReason::IdentityUnknown),
            plausible: vec![],
            runtime_check: None,
            lookup_pending: false,
            evidence: vec![],
        };
        planned.identity_confidence = 0.0;
        planned.mode = Mode::Copy;
        planned.reviews = vec![ReviewReason::IdentityUnknown, ReviewReason::TvUnmapped];
        let numbers: Vec<u32> = disc.titles.keys().copied().collect();
        let mut record = held(disc, crate::plan::offering(&planned, disc, &numbers, false));
        record.state = State::NeedsReview { held: Held::AfterCopy };
        for (at, title) in record.titles.iter_mut().enumerate() {
            (title.rip_index, title.attempts, title.verified) = (None, 0, false);
            title.copy_index = (!lacking.contains(&title.scan_title)).then_some(at as u32);
        }
        record
    }

    /// The document of a hold after the copy, each title the copy holds to play from its own clip file.
    pub(crate) fn copy_sheet(record: &JobRecord, given: &Given, disc: &Disc) -> ReviewDoc {
        let staged: BTreeMap<String, String> = record
            .titles
            .iter()
            .filter(|title| title.copy_index.is_some())
            .map(|title| (title.key.clone(), stream_file(title.scan_title)))
            .collect();
        let none = BTreeMap::new();
        build(&DocInputs {
            record,
            disc,
            staged: &staged,
            lines: &BTreeMap::new(),
            unread: &BTreeMap::new(),
            collisions: &none,
            nothing_at: &given.nothing_at,
            all: given.all,
            rip: RipCheck::Kept,
            search: given.search.as_ref(),
            with: given.with.clone(),
            tmdb: given.tmdb.as_ref(),
            tmdb_missing: given.tmdb_missing.as_deref(),
            folder: given.folder.as_ref(),
            sessions: &given.sessions,
            session_order: &given.session_order,
            settings: &given.settings,
        })
        .unwrap()
    }

    /// `disc` with the title `number` of `gigabytes` GB: a play-all holds the bytes of the episodes it plays.
    fn sized(mut disc: Disc, number: u32, gigabytes: u64) -> Disc {
        disc.titles.get_mut(&number).unwrap().size = Some(gigabytes * 1_000_000_000);
        disc
    }

    /// The file of the copy that the title `number` plays from.
    fn stream_file(number: u32) -> String {
        format!(r"S:\staging\job-1\backup\BDMV\STREAM\{number:05}.m2ts")
    }

    /// What the sheet is built for: the show, its season 1 and its record.
    pub(crate) fn season_1() -> Given {
        let with = ReviewWith { identity: Some(show_identity()), season: Some(1), ..ReviewWith::default() };
        Given { with, tmdb: Some(show_record(1)), ..Given::default() }
    }

    /// The id of the episode item of the scan title `number` on `doc`.
    pub(crate) fn episode_id(doc: &ReviewDoc, number: u32) -> String {
        let title = doc.titles.iter().find(|title| title.scan_title == number).unwrap();
        format!("{} episode", title.key)
    }

    /// Each line's episodes by scan title, for the titles that have any.
    fn suggested(doc: &ReviewDoc) -> Vec<(u32, Vec<u32>)> {
        let mut found: Vec<(u32, Vec<u32>)> = doc
            .titles
            .iter()
            .filter_map(|title| {
                let line = title.episode.as_ref()?;
                (!line.episodes.is_empty()).then(|| (title.scan_title, line.episodes.clone()))
            })
            .collect();
        found.sort();
        found
    }

    /// Sentence 16 for a show, exact (the plan's "New sentences").
    const COPIED_WHOLE_SHOW_WORDS: &str = "The disc was copied whole. Say which titles are episodes. Nothing is \
         extracted until you do. Each title names a file of the copy to play.";

    #[test]
    fn a_show_held_after_its_copy_has_a_show_and_one_episode_line_per_offered_title() {
        let disc = copied_disc(&COPIED);
        let record = copy_hold(&disc, &[LACKING]);
        let doc = copy_sheet(&record, &Given { tmdb: None, ..Given::default() }, &disc);
        assert_eq!((doc.held, doc.tv), (crate::review_doc::HeldAs::AfterCopy, true));
        let show = doc.show.as_ref().expect("a show block");
        // The show block names no folder: each title names its own file of the copy (T44-R22).
        assert_eq!(show.play_from, None);
        let points: Vec<(PointKind, bool)> = doc.points.iter().map(|point| (point.kind, point.answerable)).collect();
        assert_eq!(points, vec![(PointKind::Identity, true), (PointKind::Titles, true)]);
        assert_eq!(doc.points[0].items, vec![IDENTITY_ID]);
        let titles = &doc.points[1];
        assert!(titles.sentence.ends_with(COPIED_WHOLE_SHOW_WORDS), "{}", titles.sentence);
        assert_eq!(COPIED_WHOLE_SHOW, COPIED_WHOLE_SHOW_WORDS);
        assert_eq!(titles.items.len(), COPIED.len(), "{:?}", titles.items);
        for title in &doc.titles {
            // One episode item each, standing as nothing: the plan's not wanted is no answer (T44-R17).
            assert_eq!(title.items.len(), 1, "{:?}", title.items);
            let only = &title.items[0];
            assert_eq!((only.kind, only.stands.as_str(), title.role.as_str()), (ItemKind::Episode, "", ""));
            assert!(titles.items.contains(&only.id), "{}", only.id);
            assert!(title.episode.is_some());
        }
        let lacking = doc.titles.iter().find(|title| title.scan_title == LACKING).unwrap();
        assert!(lacking.missing_from_copy);
        assert_eq!(lacking.items[0].evidence[0].text, "not in the copy's scan");
        // With no identity: the episode-length titles are suggested in the playlists' order, with no TMDb names,
        // running times or marks; the clips have empty lines.
        assert_eq!(suggested(&doc), vec![(0, vec![3]), (1, vec![1]), (2, vec![2])]);
        assert!(show.listed.is_empty() && show.season.is_none());
        let rows: Vec<String> = doc.titles.iter().map(|title| episode_row(title, show)).collect();
        assert_eq!(rows[1], format!("title 1   22:00   episode 1\nTo play: {}", stream_file(1)));
        assert_eq!(rows[3], format!("title 3   11:00   no suggestion\nTo play: {}", stream_file(3)));
        assert_eq!(rows[8], "title 8   11:00   no suggestion   not in the copy's scan");
        assert!(rows.iter().all(|row| !row.contains("TMDb")), "{rows:?}");
        // The document reads back as it was written.
        let text = serde_json::to_string(&doc).unwrap();
        assert_eq!(serde_json::from_str::<ReviewDoc>(&text).unwrap(), doc);
    }

    #[test]
    fn with_the_shows_record_the_titles_of_episode_length_are_suggested_in_the_formats_order() {
        let disc = copied_disc(&COPIED);
        let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &season_1(), &disc);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.season, show.start, show.after, show.play_from.as_deref()), (Some(1), 1, None, None));
        // A Blu-ray follows its playlists: 00801 (title 1), 00802 (title 2), 00803 (title 0).
        assert_eq!(suggested(&doc), vec![(0, vec![3]), (1, vec![1]), (2, vec![2])]);
        for title in &doc.titles {
            let line = title.episode.as_ref().unwrap();
            let long = title.seconds == Some(1320);
            assert_eq!((line.suggested, line.fits, line.season), (long, long.then_some(true), Some(1)), "{title:?}");
        }
        // A menu loop of 20 minutes among the offered titles is offered but never suggested (Review Focus 6).
        let mut with_loop = COPIED.to_vec();
        with_loop.push(MENU_LOOP);
        let looped = copied_disc(&with_loop);
        let doc = copy_sheet(&copy_hold(&looped, &[LACKING]), &season_1(), &looped);
        assert_eq!(doc.titles.len(), 10);
        assert_eq!(suggested(&doc), vec![(0, vec![3]), (1, vec![1]), (2, vec![2])]);
        let menu = doc.titles.iter().find(|title| title.scan_title == MENU_LOOP.0).unwrap();
        assert!(!menu.episode.as_ref().unwrap().suggested);
        // A title the copy's scan lacks takes no episode, and the others move up.
        let doc = copy_sheet(&copy_hold(&disc, &[1]), &season_1(), &disc);
        assert_eq!(suggested(&doc), vec![(0, vec![2]), (2, vec![1])]);
        // A session of another disc that holds episodes 1 to 3 starts them at 4.
        let given = Given { sessions: vec![session(1, OTHER, 1..=3)], ..season_1() };
        let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &given, &disc);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.start, show.after), (4, Some(3)));
        assert_eq!(suggested(&doc), vec![(0, vec![6]), (1, vec![4]), (2, vec![5])]);
    }

    /// PU-15: a later disc copied whole is asked for its first episode too; a first episode given starts the numbers.
    #[test]
    fn a_later_disc_copied_whole_is_asked_for_its_first_episode() {
        let disc = copied_disc(&COPIED);
        let mut record = copy_hold(&disc, &[LACKING]);
        record.plan.as_mut().unwrap().evidence.name = disc_name(None, Some("MADE_UP_S1_D2"));
        let doc = copy_sheet(&record, &season_1(), &disc);
        let show = doc.show.as_ref().unwrap();
        assert_eq!((show.first, show.start), (Some(FirstEpisode::Ask(2)), 1));
        assert_eq!(suggested(&doc), vec![]);
        let rows: Vec<String> = doc.titles.iter().map(|title| episode_row(title, show)).collect();
        assert_eq!(rows[1], format!("title 1   22:00   ?\nTo play: {}", stream_file(1)));
        assert_eq!(rows[3], format!("title 3   11:00   no suggestion\nTo play: {}", stream_file(3)));
        assert!(render(&doc).contains(FIRST_QUESTION));
        // The titles are listed in the order the numbers follow, then those with no suggestion.
        assert_eq!(items_order(&doc), [1, 2, 0, 3, 4, 5, 6, 7, 8]);
        assert!(render(&doc).contains("\n   The titles are listed in the order of the disc's playlists.\n"));
        let mut given = season_1();
        given.with.first = Some(4);
        let doc = copy_sheet(&record, &given, &disc);
        assert_eq!(doc.show.as_ref().unwrap().first, Some(FirstEpisode::Given));
        assert_eq!(suggested(&doc), vec![(0, vec![6]), (1, vec![4]), (2, vec![5])]);
    }

    /// T44-E6: a play-all of the episodes that is itself of episode length is dropped before suggesting, among the
    /// titles of episode length only, so it does not take episode 1 when its playlist sorts first; its row stays, with
    /// an empty line and its file to play. A title of episode length with segments of its own is still suggested.
    #[test]
    fn a_play_all_of_episode_length_at_a_shows_copy_hold_is_not_suggested() {
        // A play-all of all six clips (66 minutes) whose playlist sorts before the episodes'.
        let mut with_all = COPIED.to_vec();
        with_all.push((9, "1:06:00", 800, "1,2,3,4,5,6"));
        let disc = sized(copied_disc(&with_all), 9, 3);
        for given in [Given { tmdb: None, ..Given::default() }, season_1()] {
            let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &given, &disc);
            assert_eq!(suggested(&doc), vec![(0, vec![3]), (1, vec![1]), (2, vec![2])]);
            let all = doc.titles.iter().find(|title| title.scan_title == 9).expect("the play-all's row");
            let line = all.episode.as_ref().unwrap();
            assert!(!line.suggested && line.episodes.is_empty(), "{line:?}");
            let row = episode_row(all, doc.show.as_ref().unwrap());
            assert_eq!(row, format!("title 9   1:06:00   no suggestion\nTo play: {}", stream_file(9)));
        }
        // A play-all of two of the episodes (44 minutes) is dropped the same way.
        let mut with_two = COPIED.to_vec();
        with_two.push((9, "0:44:00", 800, "1,2,3,4"));
        let disc = sized(copied_disc(&with_two), 9, 2);
        let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &season_1(), &disc);
        assert_eq!(suggested(&doc), vec![(0, vec![3]), (1, vec![1]), (2, vec![2])]);
        // A long title with segments of its own is no play-all: it is suggested in its playlist's place.
        let mut with_own = COPIED.to_vec();
        with_own.push((9, "0:44:00", 800, "8,9"));
        let disc = sized(copied_disc(&with_own), 9, 2);
        let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &Given { tmdb: None, ..Given::default() }, &disc);
        assert_eq!(suggested(&doc), vec![(0, vec![4]), (1, vec![2]), (2, vec![3]), (9, vec![1])]);
    }

    #[test]
    fn a_copy_hold_built_for_a_film_is_the_films_copy_sheet_and_one_built_for_a_show_a_shows() {
        let disc = copied_disc(&COPIED);
        let record = copy_hold(&disc, &[LACKING]);
        let film = TmdbIdentity { kind: TmdbKind::Movie, id: 900403 };
        let with = ReviewWith { identity: Some(film), ..ReviewWith::default() };
        let given = Given { with, tmdb: None, ..Given::default() };
        let doc = copy_sheet(&record, &given, &disc);
        assert!(!doc.tv && doc.show.is_none());
        // The film's copy sheet of pull request 6 of phase 3: what a film's plan of the same titles gives.
        let mut as_film = record.clone();
        as_film.plan.as_mut().unwrap().kind = Kind::Movie;
        let today = copy_sheet(&as_film, &Given { tmdb: None, ..Given::default() }, &disc);
        assert!(!today.tv && today.show.is_none());
        // The same sheet, but for what each says it was made for.
        assert_eq!(doc.built_for.as_ref().map(|made| made.another), Some(true));
        assert_eq!(ReviewDoc { built_for: None, ..doc.clone() }, ReviewDoc { built_for: None, ..today });
        assert!(doc.titles.iter().all(|title| title.items[0].kind == ItemKind::Title && title.episode.is_none()));
        assert!(doc.points.iter().all(|point| point.answerable), "{:?}", doc.points);
        // A film's copy plan built for a show: a show's sheet over the plan's offered titles, none of whose roles
        // stands.
        let mut film_plan = copy_hold(&disc, &[LACKING]);
        let planned = film_plan.plan.as_mut().unwrap();
        planned.kind = Kind::Movie;
        for title in &mut planned.titles {
            title.role = PlannedRole::Feature { edition: None, theatrical: true };
        }
        let doc = copy_sheet(&film_plan, &season_1(), &disc);
        assert!(doc.tv && doc.show.is_some());
        assert_eq!(doc.titles.len(), COPIED.len());
        let open = |title: &DocTitle| title.items[0].kind == ItemKind::Episode && title.items[0].stands.is_empty();
        assert!(doc.titles.iter().all(open));
        assert_eq!(suggested(&doc), vec![(0, vec![3]), (1, vec![1]), (2, vec![2])]);
    }

    #[test]
    fn the_answers_at_a_shows_copy_hold_are_refused_in_the_rulings_order() {
        let disc = copied_disc(&COPIED);
        let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &season_1(), &disc);
        let (first, second) = (episode_id(&doc, 1), episode_id(&doc, 2));
        // Episode answers for two titles pass, as they are and with every other title named not wanted.
        let answers = answers_of(&doc, &words(&[(&first, "1"), (&second, "2")])).unwrap();
        assert_eq!(named_entries(&answers.overrides), vec![(1, episodes(1, &[1])), (2, episodes(1, &[2]))]);
        assert_eq!(check(&doc, &answers.overrides), Ok(()));
        assert_eq!(check(&doc, &naming_every_title(&doc, answers.overrides.clone())), Ok(()));
        let job = "job-1";
        // A track answer (sentence 15), before anything else, a film given as the show included.
        let tracks = format!("job {job} is held after its copy: its tracks are answered once its titles are extracted");
        let audio = vec![crate::remembered::AudioTrackOverride {
            title: 1,
            stream: 1,
            action: crate::remembered::AudioOverride::Drop,
        }];
        let with_audio = Overrides { audio, ..answers.overrides.clone() };
        assert_eq!(check(&doc, &with_audio), Err(tracks.clone()));
        let film = Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900403 });
        assert_eq!(check(&doc, &Overrides { identity: film, titles: vec![], ..with_audio.clone() }), Err(tracks));
        // No title answer (sentence 11), a season or a show alone included.
        let no_title = format!("job {job} is held after its copy: say which titles to extract (review {job})");
        assert_eq!(check(&doc, &Overrides::default()), Err(no_title.clone()));
        let season_only = Overrides { season: Some(1), identity: Some(show_identity()), ..Overrides::default() };
        assert_eq!(check(&doc, &season_only), Err(no_title));
        // A film role beside an episode role (sentence 22).
        let mixed = given(&[(1, episodes(1, &[1])), (2, TitleRole::Feature)]);
        let said = format!("job {job}: the answers mix movie roles and episodes. A disc is filed as a movie or as a \
             show.");
        assert_eq!(check(&doc, &mixed), Err(said));
        // A title the sheet does not offer (sentence 21).
        let elsewhere = given(&[(1, episodes(1, &[1])), (40, episodes(1, &[2]))]);
        let not_offered = "the answers name title 40, which this sheet does not offer";
        assert_eq!(check(&doc, &elsewhere), Err(not_offered.to_string()));
        // The title the copy lacks (sentence 13); not wanted is an answer it takes.
        let lacking = given(&[(1, episodes(1, &[1])), (LACKING, episodes(1, &[7]))]);
        let not_in_copy = format!("title {LACKING} is not in the copy's scan, so it cannot be extracted");
        assert_eq!(check(&doc, &lacking), Err(not_in_copy));
        assert_eq!(check(&doc, &given(&[(1, episodes(1, &[1])), (LACKING, TitleRole::Ignored)])), Ok(()));
        // Every title not wanted (sentence 12): those named, and with them those left unnamed.
        let nothing = "the answers leave no title to extract: give at least one title a role, or discard the job";
        assert_eq!(check(&doc, &given(&[(1, TitleRole::Ignored)])), Err(nothing.to_string()));
        let all_not: Vec<(u32, TitleRole)> =
            doc.titles.iter().map(|title| (title.scan_title, TitleRole::Ignored)).collect();
        assert_eq!(check(&doc, &given(&all_not)), Err(nothing.to_string()));
        // Two titles for one episode (the gate's refusal).
        let twice = given(&[(1, episodes(1, &[1])), (2, episodes(1, &[1]))]);
        let one_file = format!("job {job}: titles 1 and 2 both name season 1 episode 1. One episode is one file.");
        assert_eq!(check(&doc, &twice), Err(one_file));
        // A wanted title with no season: a sheet with no season takes a plain number with one only.
        let unknown = copy_sheet(&copy_hold(&disc, &[LACKING]), &Given { tmdb: None, ..Given::default() }, &disc);
        let id = episode_id(&unknown, 1);
        let refused = answers_of(&unknown, &words(&[(&id, "1")]));
        assert_eq!(refused, Err(format!("\"{id}=1\" needs a season. Add --answer season=N, or write sNe1.")));
        let answers = answers_of(&unknown, &words(&[(SEASON_ID, "1"), (&id, "1")])).unwrap();
        assert_eq!(check(&unknown, &answers.overrides), Ok(()));
        // One title named beside suggestions is enough here: the others are not wanted (T44-R19).
        assert_eq!(every_title_named(&doc, &given(&[(1, episodes(1, &[1]))])), Ok(()));
    }

    /// Sentence 20 at a show's copy hold: an episodes answer with no number is refused for the title it names, as at
    /// the gate, and is not taken as not wanted.
    #[test]
    fn an_episodes_answer_with_no_number_at_a_shows_copy_hold_is_refused() {
        let disc = copied_disc(&COPIED);
        let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &season_1(), &disc);
        let no_episode =
            "job job-1: title 2 has no episode. Give every title an episode number, or mark it not wanted.";
        let beside = given(&[(1, episodes(1, &[1])), (2, episodes(1, &[]))]);
        assert_eq!(check(&doc, &beside), Err(no_episode.to_string()));
        assert_eq!(check(&doc, &given(&[(2, episodes(1, &[]))])), Err(no_episode.to_string()));
    }

    #[test]
    fn the_titles_a_shows_copy_hold_does_not_name_are_not_wanted() {
        let disc = copied_disc(&COPIED);
        let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &season_1(), &disc);
        let named = naming_every_title(&doc, given(&[(2, episodes(1, &[2])), (1, episodes(1, &[1]))]));
        let mut expected: Vec<(u32, TitleRole)> = (0..9).map(|number| (number, TitleRole::Ignored)).collect();
        expected[1].1 = episodes(1, &[1]);
        expected[2].1 = episodes(1, &[2]);
        assert_eq!(named_entries(&named), expected);
        assert_eq!(check(&doc, &named), Ok(()));
    }

    #[test]
    fn the_sheet_of_a_show_held_after_its_copy_shows_each_rows_file_to_play() {
        let disc = copied_disc(&COPIED);
        let doc = copy_sheet(&copy_hold(&disc, &[LACKING]), &season_1(), &disc);
        let text = render(&doc);
        let stream = |number: u32| format!("   To play: {}", stream_file(number));
        let expected = [
            "Held since 14 Dec. A TV disc that TheDiscDB does not know. Two points need your answer.".to_string(),
            String::new(),
            "1. Which show: lazymkv could not tell which show this disc holds.".to_string(),
            "   As it stands: not known.".to_string(),
            String::new(),
            "2. Episodes: 3 titles are long enough to be episodes.".to_string(),
            "   The disc was copied whole.".to_string(),
            "   Say which titles are episodes.".to_string(),
            "   Nothing is extracted until you do.".to_string(),
            "   Each title names a file of the copy to play.".to_string(),
            "   You answered season 1.".to_string(),
            "   The suggestions follow the order of the disc's playlists".to_string(),
            "   and start at episode 1: no earlier disc of this season is known.".to_string(),
            String::new(),
            "   Season?     [Enter = 1]".to_string(),
            "   title 1   22:00   episode 1       \"Made Up 1\"   TMDb 22 min".to_string(),
            stream(1),
            "   title 2   22:00   episode 2       \"Made Up 2\"   TMDb 22 min".to_string(),
            stream(2),
            "   title 0   22:00   episode 3       \"Made Up 3\"   TMDb 22 min".to_string(),
            stream(0),
            "   title 3   11:00   no suggestion".to_string(),
            stream(3),
            "   title 4   11:00   no suggestion".to_string(),
            stream(4),
            "   title 5   11:00   no suggestion".to_string(),
            stream(5),
            "   title 6   11:00   no suggestion".to_string(),
            stream(6),
            "   title 7   11:00   no suggestion".to_string(),
            stream(7),
            "   title 8   11:00   no suggestion                 not in the copy's scan".to_string(),
            "   Each title:  Enter = as shown, or not wanted where nothing is shown   a number, or 12-13 for two   \
             s2e5 for another season   n not wanted"
                .to_string(),
        ];
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[..expected.len()], expected.iter().map(String::as_str).collect::<Vec<&str>>()[..], "\n{text}");
    }

    /// The title answers of `overrides` as (title, role) pairs.
    fn named_entries(overrides: &Overrides) -> Vec<(u32, TitleRole)> {
        overrides.titles.iter().map(|entry| (entry.title, entry.role.clone())).collect()
    }
}
