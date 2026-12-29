//! Which folders of the library look like the film or show of a job, by their names alone: LF-R5 and LF-R10 of the
//! library folders plan; and what a look at the library gave (`WorkFolder`), with the user's answer to its question
//! (`FolderAnswer`). A folder's name is Jellyfin's `Name (year) [metadata provider id]`, with the year and the ID
//! optional (LF-R0). Pure: the engine lists the library and hands the names in.

use std::collections::BTreeMap;

use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use crate::lookup::name::fold_name;
use crate::lookup::tmdb::{TmdbIdentity, TmdbRecord};
use crate::review_doc::shown_text;

/// The longest name of a folder that is filed into, in bytes (LF-R2): it leaves room for what the namer adds to it in
/// a file's name of 255 bytes.
pub const FOLDER_MAX_BYTES: usize = 160;

/// `WorkFolder.format`.
pub const WORK_FOLDER_FORMAT: &str = "lazymkv folder v1";

/// The user's answer to "Which folder should it go in?" (LF-R1): `{"use": "<name>"}`, a folder that is in the library,
/// or `"new"`, the namer's own folder.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderAnswer {
    Use(String),
    New,
}

/// How the folder in use was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderHow {
    /// It is the one folder with an ID of the work (LF-R4).
    Id,
    /// The user named it.
    Answer,
    /// An earlier job of the same work was filed in it (LF-R12).
    Remembered,
}

/// A folder of the library that looks like the work.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FoundFolder {
    pub name: String,
    /// The title of another film or show that this folder is remembered for (LF-R4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used_for: Option<String>,
}

/// What a look at the library gave for one film or show, a job's `folder.json` (LF-R15). While `open` is true the
/// question is not answered. Then, or with `using` None, the work's folder is the namer's own.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WorkFolder {
    /// `WORK_FOLDER_FORMAT`.
    pub format: String,
    /// The film or show that was looked for. For any other one this says nothing.
    pub identity: TmdbIdentity,
    /// The folder to file into. None is the namer's own folder, by the answer `new`.
    pub using: Option<String>,
    /// How `using` was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub how: Option<FolderHow>,
    /// The folders that look like the work, in the order of the question's list. They stay after the answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub found: Vec<FoundFolder>,
    /// A folder that was picked and is no longer there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gone: Option<String>,
    /// Whether the question is still to be answered (LF-R6).
    pub open: bool,
    /// A show's season folders inside `using`, by season (`season_folders`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub seasons: BTreeMap<u32, String>,
}

/// Err when a folder called `name` is never filed into (LF-R2): the name is empty or longer than `FOLDER_MAX_BYTES`, it
/// starts with a period (a hidden folder, and `.lazymkv-partial`, where files are written before they are filed) or
/// ends in a space or a period, or it holds `/`, `\`, `:` or a control character. So it is always one folder directly
/// under a library's root. The refusal shows the name as `shown_text` does.
pub fn usable(name: &str) -> Result<(), String> {
    let refused = name.is_empty()
        || name.len() > FOLDER_MAX_BYTES
        || name.starts_with('.')
        || name.ends_with([' ', '.'])
        || name.chars().any(|c| matches!(c, '/' | '\\' | ':') || c.is_control());
    if refused {
        return Err(format!("folder: \"{}\" is not the name of a folder", shown_text(name)));
    }
    Ok(())
}

/// Why a folder's name looks like a work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// It carries an ID of the work.
    SameId,
    /// It has the work's title or original title, and no year further than one from the work's.
    SameTitle,
}

/// Whether a folder called `name` looks like `record`'s work (LF-R5). An ID tag that contradicts an ID of the record
/// rules the folder out, whatever else the name says; one for an ID that the record lacks says nothing. A folder with
/// an `{edition-…}` tag belongs to one cut and never fits. In a root that films and shows share (`shared_root`) a TMDb
/// number means two things, so an ID without the title is not enough there, and the answer is never `SameId`.
pub fn fit(name: &str, record: &TmdbRecord, shared_root: bool) -> Option<Fit> {
    if is_one_cuts_own(name) {
        return None;
    }
    let (tags, rest) = read_id_tags(name);
    let agreements: Vec<bool> = tags.iter().filter_map(|tag| tag.agrees_with(record)).collect();
    if agreements.contains(&false) {
        return None;
    }
    if !agreements.is_empty() && !shared_root {
        return Some(Fit::SameId);
    }
    has_title_of(&rest, record).then_some(Fit::SameTitle)
}

/// The folders that look like a work, each in one list, both in the order of their names.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matches {
    pub same_id: Vec<String>,
    pub same_title: Vec<String>,
}

/// Those of `names` that `fit` the work of `record`.
pub fn matches(names: &[String], record: &TmdbRecord, shared_root: bool) -> Matches {
    let mut found = Matches::default();
    for name in names {
        match fit(name, record, shared_root) {
            Some(Fit::SameId) => found.same_id.push(name.clone()),
            Some(Fit::SameTitle) => found.same_title.push(name.clone()),
            None => {}
        }
    }
    found.same_id.sort_unstable();
    found.same_title.sort_unstable();
    found
}

/// The season folders among the names of a show's folders, by season (LF-R10): `Season N` in any case and with any
/// zeros, and `Specials` for season 0, each also with ID tags. Of two for one season, the namer's own spelling
/// (`Season 01`) wins, then the first by name.
pub fn season_folders(names: &[String]) -> BTreeMap<u32, String> {
    let mut by_name: Vec<&String> = names.iter().collect();
    by_name.sort_unstable();
    let mut found = BTreeMap::new();
    for name in by_name {
        let Some(season) = season_of(name) else { continue };
        if *name == format!("Season {season:02}") {
            found.insert(season, name.clone());
        } else {
            found.entry(season).or_insert_with(|| name.clone());
        }
    }
    found
}

/// The season that a folder called `name` holds.
fn season_of(name: &str) -> Option<u32> {
    let (_, rest) = read_id_tags(name);
    let rest = rest.trim_end();
    if rest.eq_ignore_ascii_case("specials") {
        return Some(0);
    }
    let (word, number) = rest.split_once(' ')?;
    // `parse` alone would take `+1`.
    let is_season = word.eq_ignore_ascii_case("season") && is_digits(number);
    is_season.then(|| number.parse().ok())?
}

/// Where an ID tag's number comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Provider {
    Tmdb,
    Tvdb,
    Imdb,
}

/// An ID tag of a folder's name: `tmdbid-900001`, `tvdb=5`, `imdb-tt9000001`.
#[derive(Clone, Debug, PartialEq, Eq)]
struct IdTag {
    provider: Provider,
    /// The number's digits, without leading zeros and without an IMDb ID's `tt`.
    number: String,
}

impl IdTag {
    /// The tag that stands between two brackets as `inside`, in any case.
    fn read(inside: &str) -> Option<IdTag> {
        let inside = inside.to_ascii_lowercase();
        let (name, number) = inside.split_once(['-', '='])?;
        let (provider, number) = match name.strip_suffix("id").unwrap_or(name) {
            "tmdb" => (Provider::Tmdb, number),
            "tvdb" => (Provider::Tvdb, number),
            "imdb" => (Provider::Imdb, number.strip_prefix("tt").unwrap_or(number)),
            _ => return None,
        };
        is_digits(number).then(|| IdTag { provider, number: without_zeros(number) })
    }

    /// Whether the tag names the work of `record`; None when the record has no ID of this provider.
    fn agrees_with(&self, record: &TmdbRecord) -> Option<bool> {
        let id = match self.provider {
            Provider::Tmdb => record.identity.id.to_string(),
            Provider::Tvdb => record.tvdb_id?.to_string(),
            Provider::Imdb => record.imdb_id.clone().filter(|id| !id.is_empty())?,
        };
        Some(self.number == without_zeros(id.trim_start_matches("tt")))
    }
}

/// Whether `text` is one ASCII digit or more, and nothing else.
fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn without_zeros(digits: &str) -> String {
    digits.trim_start_matches('0').to_string()
}

const ROUND: (char, char) = ('(', ')');
const SQUARE: (char, char) = ('[', ']');
const CURLY: (char, char) = ('{', '}');

/// The ID tags of `name`, in any of the three brackets, and the name without them.
fn read_id_tags(name: &str) -> (Vec<IdTag>, String) {
    let mut tags = Vec::new();
    let rest = without_groups(name, &[ROUND, SQUARE, CURLY], |inside| {
        let tag = IdTag::read(inside);
        let is_tag = tag.is_some();
        tags.extend(tag);
        is_tag
    });
    (tags, rest)
}

/// `text` without each group in one of `brackets` whose inside `goes`. A group runs to the first closing bracket of its
/// kind, and a bracket that never closes is text.
fn without_groups(text: &str, brackets: &[(char, char)], mut goes: impl FnMut(&str) -> bool) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(first) = chars.next() {
        let after = chars.as_str();
        let closing = brackets.iter().find(|(open, _)| *open == first).map(|(_, close)| *close);
        match closing.and_then(|close| after.split_once(close)) {
            Some((inside, behind)) if goes(inside) => chars = behind.chars(),
            _ => kept.push(first),
        }
    }
    kept
}

/// Whether `name` carries Plex's `{edition-…}` tag, in any case.
fn is_one_cuts_own(name: &str) -> bool {
    name.to_ascii_lowercase().split("{edition-").skip(1).any(|behind| behind.contains('}'))
}

/// Whether the folder's name `untagged`, without its ID tags, has a title of `record` and no year further than one
/// from the record's.
fn has_title_of(untagged: &str, record: &TmdbRecord) -> bool {
    let wanted = [title_key(&record.title), title_key(&record.original_title)];
    readings(untagged).iter().any(|(title, year)| {
        let key = title_key(title);
        let near = year.zip(record.year).is_none_or(|(year, own)| year.abs_diff(own) <= 1);
        near && !key.is_empty() && wanted.contains(&key)
    })
}

/// The titles, each with its year, that a folder's name without its ID tags can stand for. What is left in square or
/// curly brackets is no part of it. `_` is read as a space, and so is `.` in a name that then has no whitespace. With a
/// year in parentheses there is one reading. Without, there are two, since a title can end in a year of its own: the
/// whole name, and the text before the last word that is a year.
fn readings(untagged: &str) -> Vec<(String, Option<i32>)> {
    let bare = without_groups(untagged, &[SQUARE, CURLY], |_| true).replace('_', " ");
    let bare = bare.trim();
    let spaced = if bare.contains(char::is_whitespace) { bare.to_string() } else { bare.replace('.', " ") };
    if let Some((title, year)) = before_year_in_parentheses(&spaced) {
        return vec![(title.to_string(), Some(year))];
    }
    let words: Vec<&str> = spaced.split_whitespace().collect();
    let last_year = words.iter().enumerate().rev().find_map(|(at, word)| Some((at, year_word(word)?)));
    let cut = last_year.map(|(at, year)| (words[..at].join(" "), Some(year)));
    [(spaced.clone(), None)].into_iter().chain(cut).collect()
}

/// The text before the last `(YYYY)` of `text`, and that year.
fn before_year_in_parentheses(text: &str) -> Option<(&str, i32)> {
    text.rmatch_indices('(').find_map(|(at, _)| {
        let (inside, _) = text[at + 1..].split_once(')')?;
        Some((&text[..at], four_digits(inside)?))
    })
}

/// `word` as a year when it is one from 1900 to 2099: outside parentheses another number is no year.
fn year_word(word: &str) -> Option<i32> {
    four_digits(word).filter(|year| (1900..=2099).contains(year))
}

/// The number that `text` is, when it is four ASCII digits.
fn four_digits(text: &str) -> Option<i32> {
    (text.len() == 4 && is_digits(text)).then(|| text.parse().ok())?
}

/// What two spellings of one title share: its letters and digits in lower case, without accents, with `&` read as
/// "and", and without the article before it or behind it (`…, The`). An article that is the whole title stays. Empty
/// for a title without a letter or digit.
fn title_key(title: &str) -> String {
    let plain: String = title.nfd().filter(|c| !is_combining_mark(*c)).collect();
    let front = match plain.rsplit_once(", ") {
        Some((front, last)) if is_article(last.trim()) => front,
        _ => &plain,
    };
    let folded = fold_name(&front.replace('&', " and "));
    let named = match folded.split_once(' ') {
        Some((first, others)) if is_article(first) => others,
        _ => &folded,
    };
    named.replace(' ', "")
}

/// Whether `word` is an English article, in any case.
fn is_article(word: &str) -> bool {
    ["the", "a", "an"].iter().any(|article| word.eq_ignore_ascii_case(article))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lookup::tmdb::{TmdbIdentity, TmdbKind};

    /// A made-up film without a TVDB ID.
    fn film() -> TmdbRecord {
        TmdbRecord {
            identity: TmdbIdentity { kind: TmdbKind::Movie, id: 900001 },
            title: "The Synthetic Movie: Part & Parcel".to_string(),
            original_title: "Película Sintética".to_string(),
            year: Some(2001),
            original_language: Some("es".to_string()),
            runtime: Some(119),
            imdb_id: Some("tt9000001".to_string()),
            tvdb_id: None,
            seasons: Vec::new(),
        }
    }

    /// The made-up film under another title and year.
    fn titled(title: &str, year: Option<i32>) -> TmdbRecord {
        TmdbRecord { title: title.to_string(), original_title: title.to_string(), year, ..film() }
    }

    fn owned(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn an_id_tag_of_the_work_is_the_same_id_whatever_the_title() {
        let names = [
            "Old Name (1999) {tmdb-900001}", "Old Name [tmdbid-900001]", "x [TMDBID=900001]", "x {imdb-tt9000001}",
            "Old Name (1999) (tmdbid-900001)", "Old_Name (1999) [tmdbid-900001] [imdbid-9000001]",
        ];
        for name in names {
            assert_eq!(fit(name, &film(), false), Some(Fit::SameId), "{name}");
        }
    }

    #[test]
    fn an_id_tag_of_another_work_is_never_offered() {
        let names = [
            "Synthetic Movie Part and Parcel (2001) {tmdb-900002}",
            "The Synthetic Movie - Part & Parcel (2001) [imdbid-tt9000002]",
            "The Synthetic Movie - Part & Parcel (2001) [tmdbid-900001] [imdbid-tt9000002]",
        ];
        for name in names {
            assert_eq!(fit(name, &film(), false), None, "{name}");
        }
    }

    #[test]
    fn the_same_title_ignores_the_article_accents_punctuation_and_a_year_one_apart() {
        let names = [
            "The Synthetic Movie - Part & Parcel (2001)", "synthetic movie part and parcel (2002)",
            "Synthetic Movie Part and Parcel", "Synthetic Movie Part and Parcel, The (2001) [1080p]",
            "Synthetic.Movie.Part.and.Parcel.2001.1080p", "Pelicula Sintetica (2000)",
            "The Synthetic Movie - Part & Parcel (2001) {tvdb-5}", "The_Synthetic_Movie_Part_and_Parcel (2001)",
        ];
        for name in names {
            assert_eq!(fit(name, &film(), false), Some(Fit::SameTitle), "{name}");
        }
    }

    #[test]
    fn another_year_another_title_and_a_cuts_own_folder_do_not_match() {
        let names = [
            "The Synthetic Movie - Part & Parcel (2003)", "The Synthetic Movie (2001)",
            "The Synthetic Movie - Part & Parcel (2001) {edition-Long Cut}", "(2001)", "",
        ];
        for name in names {
            assert_eq!(fit(name, &film(), false), None, "{name}");
        }
    }

    #[test]
    fn a_cuts_own_folder_is_not_offered_for_its_id_either() {
        for name in ["Old Name {tmdb-900001} {edition-Long Cut}", "Old Name {Edition-Long Cut} [tmdbid-900001]"] {
            assert_eq!(fit(name, &film(), false), None, "{name}");
        }
        // Only the tag in braces is an edition's.
        assert_eq!(fit("Old Name [edition-Long Cut] {tmdb-900001}", &film(), false), Some(Fit::SameId));
    }

    #[test]
    fn dots_are_spaces_in_a_name_without_one_also_with_a_year_in_parentheses() {
        let names = [
            "The.Synthetic.Movie.Part.and.Parcel.(2001)", "The.Synthetic.Movie.Part.and.Parcel.(2002) [1080p]",
        ];
        for name in names {
            assert_eq!(fit(name, &film(), false), Some(Fit::SameTitle), "{name}");
        }
        assert_eq!(fit("The.Synthetic.Movie.Part.and.Parcel.(2003)", &film(), false), None);
        // This name has a space, so its dots stay and its article is not a word of its own.
        assert_eq!(fit("The.Synthetic.Movie.Part.and.Parcel (2001)", &film(), false), None);
    }

    #[test]
    fn a_title_that_ends_in_a_year_matches_with_and_without_its_own() {
        let later = titled("Stand-in 2049", Some(2017));
        for name in ["Stand-in 2049", "Stand-in 2049 (2017)", "Stand-in 2049 2017", "Stand-in.2049.2017.1080p"] {
            assert_eq!(fit(name, &later, false), Some(Fit::SameTitle), "{name}");
        }
        assert_eq!(fit("Stand-in (2049)", &later, false), None);
        assert_eq!(fit("Stand-in 2049", &titled("Stand-in", Some(1982)), false), None);
    }

    #[test]
    fn the_last_year_in_parentheses_counts_and_what_follows_it_does_not() {
        let film = titled("Stand-in", Some(1982));
        for name in ["Stand-in (1982) (Long Cut)", "Stand-in (1982) - 1080p", "Stand-in (1981) 2049"] {
            assert_eq!(fit(name, &film, false), Some(Fit::SameTitle), "{name}");
        }
        for name in ["Stand-in (1982) (2049)", "Stand-in (Long Cut) (1982)", "Stand-in (198) 1984"] {
            assert_eq!(fit(name, &film, false), None, "{name}");
        }
    }

    #[test]
    fn a_year_missing_on_either_side_leaves_the_title_to_match() {
        assert_eq!(fit("Stand-in (1950)", &titled("Stand-in", None), false), Some(Fit::SameTitle));
        assert_eq!(fit("Stand-in", &titled("Stand-in", Some(1982)), false), Some(Fit::SameTitle));
    }

    #[test]
    fn a_bare_year_is_one_from_1900_to_2099_and_one_in_parentheses_is_any() {
        let film = titled("Stand-in", None);
        for name in ["Stand-in 1900", "Stand-in 2099", "Stand-in (1888)"] {
            assert_eq!(fit(name, &film, false), Some(Fit::SameTitle), "{name}");
        }
        for name in ["Stand-in 1899", "Stand-in 2100", "Stand-in 1080", "Stand-in 20011", "Stand-in (188)"] {
            assert_eq!(fit(name, &film, false), None, "{name}");
        }
    }

    #[test]
    fn an_article_before_or_behind_the_title_does_not_count() {
        for title in ["Stand-in", "The Stand-in", "A Stand-in", "An Stand-in"] {
            for name in ["Stand-in", "the Stand-in", "Stand-in, the", "Stand-in, A", "Stand-in, AN", "THE_Stand-in"] {
                assert_eq!(fit(name, &titled(title, None), false), Some(Fit::SameTitle), "{name} for {title}");
            }
        }
        assert_eq!(fit("Then Stand-in", &titled("Stand-in", None), false), None);
        assert_eq!(fit("Stand-in The", &titled("Stand-in", None), false), None);
    }

    #[test]
    fn a_title_of_punctuation_alone_matches_no_title() {
        assert_eq!(fit("??? (2001)", &titled("!!!", Some(2001)), false), None);
    }

    #[test]
    fn a_title_that_is_only_an_article_keeps_it() {
        assert_eq!(fit("The (2001)", &titled("The", Some(2001)), false), Some(Fit::SameTitle));
        assert_eq!(fit("An (2001)", &titled("The", Some(2001)), false), None);
    }

    #[test]
    fn in_a_root_shared_with_shows_an_id_needs_the_title_too() {
        assert_eq!(fit("Old Name {tmdb-900001}", &film(), true), None);
        let tagged = "The Synthetic Movie - Part & Parcel (2001) {tmdb-900001}";
        assert_eq!(fit(tagged, &film(), true), Some(Fit::SameTitle));
        let of_another = "The Synthetic Movie - Part & Parcel (2001) {tmdb-900002}";
        assert_eq!(fit(of_another, &film(), true), None);
    }

    #[test]
    fn a_decomposed_name_matches() {
        assert_eq!(fit("Peli\u{301}cula Sintética", &film(), false), Some(Fit::SameTitle));
    }

    #[test]
    fn a_tag_counts_only_for_an_id_the_record_has() {
        let show = TmdbRecord { tvdb_id: Some(5), imdb_id: Some(String::new()), ..film() };
        assert_eq!(fit("Old Name [tvdbid-5]", &show, false), Some(Fit::SameId));
        assert_eq!(fit("Pelicula Sintetica [tvdb=6]", &show, false), None);
        // TMDb gives an empty IMDb ID for some works.
        assert_eq!(fit("Pelicula Sintetica {imdb-tt9000002}", &show, false), Some(Fit::SameTitle));
    }

    #[test]
    fn a_number_is_the_same_with_leading_zeros() {
        let film = TmdbRecord { imdb_id: Some("tt0009001".to_string()), ..film() };
        for name in ["x {imdb-tt0009001}", "x {imdb-9001}", "x {imdb-TT00009001}", "x {tmdb-0900001}"] {
            assert_eq!(fit(name, &film, false), Some(Fit::SameId), "{name}");
        }
    }

    #[test]
    fn what_only_looks_like_a_tag_is_none() {
        let names = [
            "x tmdb-900001", "x {tmdb-900001", "x {tmdb-900001]", "x {tmdb900001}", "x {tmdb-}", "x {tmdb-900001a}",
            "x {tmdb-tt900001}", "x {tmdbidid-900001}", "x {id-900001}", "x {-900001}",
        ];
        for name in names {
            assert_eq!(fit(name, &film(), false), None, "{name}");
        }
    }

    #[test]
    fn odd_names_are_read_without_a_panic() {
        // A tag inside other brackets counts; a bracket that never closes is text.
        assert_eq!(fit("[x [tmdbid-900001]]", &film(), false), Some(Fit::SameId));
        assert_eq!(fit("({[tmdbid-900001", &film(), false), None);
        assert_eq!(fit("Pelicula Sintetica [1080p", &film(), false), None);
        assert_eq!(fit("Pelicula Sintetica ]}) (2001)", &film(), false), Some(Fit::SameTitle));
        let huge = format!("Pelicula Sintetica {{tmdb-{}}}", "9".repeat(60));
        assert_eq!(fit(&huge, &film(), false), None);
        let names = [
            "2001", "900001", "(", ")", "[", "]", "{", "}", "()", "[]{}", "][", "}{", "(200", "(2001", "(20é1)", "(é",
            "(字幕)", "[字", "{edition-", "{edition-字", "字字字字", "２００１", "(２００１)", "-", "=", ".", "...", "_", " ",
            ", The", ",", "&", "\u{301}", "(\u{301}2001)", "[=]", "{-}",
        ];
        for name in names {
            assert_eq!(fit(name, &film(), false), None, "{name}");
            assert_eq!(season_folders(&owned(&[name])), BTreeMap::new(), "{name}");
        }
    }

    #[test]
    fn a_title_of_digits_is_a_title() {
        let film = titled("2001", Some(1950));
        for name in ["2001", "2001 (1950)", "2001 1950"] {
            assert_eq!(fit(name, &film, false), Some(Fit::SameTitle), "{name}");
        }
        assert_eq!(fit("(1950)", &film, false), None);
    }

    #[test]
    fn matches_puts_each_name_in_one_list() {
        let names = owned(&[
            "Synthetic Movie Part and Parcel (2002)", "Pelicula Sintetica (2001) [tmdbid-900001]",
            "Another Synthetic Movie (2001)", "Old Name {tmdb-900001}", "Pelicula Sintetica (2001)",
            "Pelicula Sintetica {tmdb-7}",
        ]);
        let expected = Matches {
            same_id: owned(&["Old Name {tmdb-900001}", "Pelicula Sintetica (2001) [tmdbid-900001]"]),
            same_title: owned(&["Pelicula Sintetica (2001)", "Synthetic Movie Part and Parcel (2002)"]),
        };
        assert_eq!(matches(&names, &film(), false), expected);
        let shared = Matches {
            same_id: Vec::new(),
            same_title: owned(&[
                "Pelicula Sintetica (2001)", "Pelicula Sintetica (2001) [tmdbid-900001]",
                "Synthetic Movie Part and Parcel (2002)",
            ]),
        };
        assert_eq!(matches(&names, &film(), true), shared);
        assert_eq!(matches(&[], &film(), false), Matches::default());
    }

    #[test]
    fn season_folders_read_season_1_and_specials() {
        let one = |name: &str, season: u32| {
            assert_eq!(season_folders(&owned(&[name])), BTreeMap::from([(season, name.to_string())]), "{name}");
        };
        one("Season 1", 1);
        one("season 002", 2);
        one("Season 03 [tvdbid-5]", 3);
        one("SEASON 4 {tmdb-6} (imdbid-tt7)", 4);
        one("Season 2001", 2001);
        one("Season 00", 0);
        one("Specials", 0);
        one("specials [tvdbid-5]", 0);
        let none = [
            "Season One", "Extras", "Season 1 - Bonus", "Season", "Season ", "Season1", "Season +1", "Season -1",
            "Season 1 [1080p]", "Season 99999999999", "Specials 2", "My Season 1", "[tvdbid-5]", "",
        ];
        for name in none {
            assert_eq!(season_folders(&owned(&[name])), BTreeMap::new(), "{name}");
        }
    }

    #[test]
    fn of_two_folders_for_one_season_the_namers_spelling_wins_then_the_first_by_name() {
        let picked = |names: &[&str]| season_folders(&owned(names)).into_values().collect::<Vec<String>>();
        for names in [["Season 1", "Season 01"], ["Season 01", "Season 1"]] {
            assert_eq!(picked(&names), ["Season 01"]);
        }
        assert_eq!(picked(&["Specials", "Season 00", "Season 0"]), ["Season 00"]);
        assert_eq!(picked(&["season 1", "Season 001", "Season 1"]), ["Season 001"]);
        assert_eq!(picked(&["Specials", "Season 2", "Season 01", "Season 1"]), ["Specials", "Season 01", "Season 2"]);
    }

    #[test]
    fn a_name_is_usable_when_it_is_one_folders_own_name() {
        let longest = "F".repeat(FOLDER_MAX_BYTES);
        let good = [
            "Synthetic Movie (2001)", "Synthetic  Movie", " Synthetic Movie", "Pel\u{301}icula", "字幕",
            "Synthetic Movie? [2001] {tmdb-900001}", "S.H", longest.as_str(),
        ];
        for name in good {
            assert_eq!(usable(name), Ok(()), "{name}");
        }
        let long = "F".repeat(FOLDER_MAX_BYTES + 1);
        // 54 letters of three bytes each: the limit counts bytes.
        let wide = "字".repeat(54);
        let bad = [
            "", ".", "..", ".Synthetic Movie", ".lazymkv-partial", "Synthetic/Movie", "Synthetic\\Movie", "C:",
            "Synthetic Movie ", "Synthetic Movie.", " ", long.as_str(), wide.as_str(),
        ];
        for name in bad {
            assert_eq!(usable(name), Err(format!("folder: \"{name}\" is not the name of a folder")));
        }
        // What could move the cursor of the terminal that shows the refusal is not in it.
        for name in ["Synthetic\nMovie", "Synthetic\u{1b}Movie", "Synthetic\u{85}Movie\u{202e}"] {
            assert_eq!(usable(name), Err("folder: \"SyntheticMovie\" is not the name of a folder".to_string()));
        }
    }

    #[test]
    fn a_work_folder_reads_back_and_leaves_out_what_it_does_not_have() {
        let own = WorkFolder {
            format: WORK_FOLDER_FORMAT.to_string(),
            identity: TmdbIdentity { kind: TmdbKind::Movie, id: 900001 },
            using: None,
            how: None,
            found: Vec::new(),
            gone: None,
            open: false,
            seasons: BTreeMap::new(),
        };
        let text = serde_json::to_string(&own).unwrap();
        assert_eq!(
            text,
            r#"{"format":"lazymkv folder v1","identity":{"kind":"movie","id":900001},"using":null,"open":false}"#
        );
        assert_eq!(serde_json::from_str::<WorkFolder>(&text).unwrap(), own);
        let found = |name: &str, used_for: Option<&str>| FoundFolder {
            name: name.to_string(),
            used_for: used_for.map(str::to_string),
        };
        let show = WorkFolder {
            format: WORK_FOLDER_FORMAT.to_string(),
            identity: TmdbIdentity { kind: TmdbKind::Tv, id: 900002 },
            using: Some("Stand-in Show".to_string()),
            how: Some(FolderHow::Remembered),
            found: vec![found("Stand-in Show", None), found("Stand-in Show (2011)", Some("Another Stand-in"))],
            gone: Some("Stand-in Show (2010)".to_string()),
            open: true,
            seasons: BTreeMap::from([(0, "Specials".to_string()), (1, "Season 1".to_string())]),
        };
        let value = serde_json::to_value(&show).unwrap();
        assert_eq!(value["how"], "remembered");
        assert_eq!(value["found"][0], serde_json::json!({ "name": "Stand-in Show" }));
        assert_eq!(value["seasons"], serde_json::json!({ "0": "Specials", "1": "Season 1" }));
        assert_eq!(serde_json::from_str::<WorkFolder>(&value.to_string()).unwrap(), show);
        for (how, word) in [(FolderHow::Id, "id"), (FolderHow::Answer, "answer")] {
            assert_eq!(serde_json::to_value(how).unwrap(), word);
        }
    }
}
