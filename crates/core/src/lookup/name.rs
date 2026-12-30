//! The disc's own name (spec 8.1: "The disc's own name is the `bdmt` disc name, else the volume label", the season
//! and disc numbers parsed from it before cleaning, its cleaning, the generic names that are never searched, and the
//! plausibility of a TMDb search result) and spec 8.2's season marker. Defined by Task 4; used by `lookup::identify`
//! (Task 4), `plan::kind::disc_kind` (Task 5), `plan::tv` (Task 6), `plan::plan` (Task 7) and `lazymkv-dev plan`
//! (Task 15).
//!
//! A name is read in tokens, parts and pieces. The tokens are its words once underscores are spaces (split on
//! whitespace); each token splits on hyphens into parts; each part splits into pieces, the maximal runs of ASCII
//! digits and of other characters. `EXAMPLE SHOW S3D3` has the pieces `EXAMPLE`, `SHOW`, `S`, `3`, `D`, `3`, and `Pan's`
//! is one piece. A season marker is a piece `season`, `series` or `s` (any case) followed by a digit piece, or a season
//! number in words after the show's name, such as `Season One` and `The Complete First Season` (`season_in_words`). A
//! disc number is a piece `disc` or `d` followed by a digit piece, or `disc` followed by a number in words or in Roman
//! numerals, with or without brackets around the two (`marker_at`). A piece of a tag token or of a tag part belongs to
//! no marker, so the `S` and the `D` of the format tag `S3D` (stereoscopic 3D) start none (spec 8.2, ruling OR6).
//! Cleaning drops a part whose every piece belongs to a marker, and the region and format tags; the name with its tags kept
//! (`tagged`, ruling H1) drops the same parts but keeps the tags. Both drop a trailing format phrase, such as
//! `- Ultra HD Blu-ray™` (PU-14). When no search result has the cleaned name, it is compared once more without a part
//! mark and a bracketed edition mark at its end, such as `(EXT.) PT. 1` (`without_marks`).

use std::collections::BTreeSet;
use std::ops::Range;

use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

use crate::lookup::tmdb::TmdbSearchResult;

/// One piece of a name (see the module doc): a run of ASCII digits or a run of other characters, inside one hyphen
/// part of one token.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Piece {
    /// The index of the token (a whitespace-separated word once underscores are spaces).
    token: usize,
    /// The index of the hyphen-separated part within that token.
    part: usize,
    text: String,
    digits: bool,
    /// Whether the token or the hyphen part holding this piece is a region or format tag (`is_tag`); such a piece
    /// belongs to no marker (spec 8.2, ruling OR6).
    tag: bool,
}

/// The tokens of a name: underscores read as spaces (spec 8.1 "Cleaning replaces underscores with spaces"), then split
/// on whitespace.
fn tokens(raw: &str) -> Vec<String> {
    raw.replace('_', " ").split_whitespace().map(str::to_string).collect()
}

/// Every piece of `tokens`, in order.
fn pieces(tokens: &[String]) -> Vec<Piece> {
    let mut found = Vec::new();
    for (token, word) in tokens.iter().enumerate() {
        for (part, text) in word.split('-').enumerate() {
            let tag = is_tag(word) || is_tag(text);
            let mut run = String::new();
            let mut run_digits = false;
            for character in text.chars() {
                let digit = character.is_ascii_digit();
                if !run.is_empty() && digit != run_digits {
                    found.push(Piece { token, part, text: std::mem::take(&mut run), digits: run_digits, tag });
                }
                run_digits = digit;
                run.push(character);
            }
            if !run.is_empty() {
                found.push(Piece { token, part, text: run, digits: run_digits, tag });
            }
        }
    }
    found
}

/// What a marker numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MarkerKind {
    Season,
    Disc,
}

/// A season marker or a disc number: its number, and the pieces that are the marker.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Marker {
    kind: MarkerKind,
    number: u32,
    pieces: Range<usize>,
}

/// The words that start a season marker (spec 8.2 "`season`, `series` or `s` followed by a number").
const SEASON_WORDS: [&str; 3] = ["season", "series", "s"];
/// Those of them after which the number may be in words, and after whose number a sign goes with it (PU14-W1, W3).
const LONG_SEASON_WORDS: [&str; 2] = ["season", "series"];
/// The words that start a disc number (spec 8.1 "`DISC 1`, `D1`").
const DISC_WORDS: [&str; 2] = ["disc", "d"];
/// The numbers after `disc` or a part word that are no digits, folded: one to ten in words, then in Roman numerals.
const NUMBER_WORDS: [&str; 20] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "i", "ii", "iii", "iv", "v", "vi",
    "vii", "viii", "ix", "x",
];

/// One to nineteen in words, folded, as a cardinal and as an ordinal: the number is the index plus one.
const UNITS: [[&str; 2]; 19] = [
    ["one", "first"],
    ["two", "second"],
    ["three", "third"],
    ["four", "fourth"],
    ["five", "fifth"],
    ["six", "sixth"],
    ["seven", "seventh"],
    ["eight", "eighth"],
    ["nine", "ninth"],
    ["ten", "tenth"],
    ["eleven", "eleventh"],
    ["twelve", "twelfth"],
    ["thirteen", "thirteenth"],
    ["fourteen", "fourteenth"],
    ["fifteen", "fifteenth"],
    ["sixteen", "sixteenth"],
    ["seventeen", "seventeenth"],
    ["eighteen", "eighteenth"],
    ["nineteen", "nineteenth"],
];
/// Twenty to ninety in the same way: the number is ten times the index plus two.
const TENS: [[&str; 2]; 8] = [
    ["twenty", "twentieth"],
    ["thirty", "thirtieth"],
    ["forty", "fortieth"],
    ["fifty", "fiftieth"],
    ["sixty", "sixtieth"],
    ["seventy", "seventieth"],
    ["eighty", "eightieth"],
    ["ninety", "ninetieth"],
];

/// `word` without one comma, colon or semicolon at its end.
fn without_sign(word: &str) -> &str {
    word.strip_suffix([',', ':', ';']).unwrap_or(word)
}

/// The number from one to ninety-nine that `words` begin with, and how many of them it takes: a cardinal, whose last
/// word may carry a sign (`without_sign`), or an ordinal, which carries none.
fn number_in_words(words: &[String], ordinal: bool) -> Option<(u32, usize)> {
    let form = usize::from(ordinal);
    let find = |table: &[[&str; 2]], at: usize| {
        let word = words.get(at).map(|word| if ordinal { word } else { without_sign(word) })?;
        table.iter().position(|spelled| spelled[form] == word).map(|index| index as u32)
    };
    // `Twenty: One` is twenty and something else, so the tens word before a unit carries no sign.
    let tens = words.first().and_then(|word| TENS.iter().position(|spelled| spelled[0] == word));
    if let (Some(tens), Some(unit)) = (tens, find(&UNITS[..9], 1)) {
        return Some(((tens as u32 + 2) * 10 + unit + 1, 2));
    }
    let number = find(&TENS, 0).map(|tens| (tens + 2) * 10).or_else(|| find(&UNITS, 0).map(|unit| unit + 1))?;
    Some((number, 1))
}

/// Words that show that the ordinal after them is only the end of a longer number or list: `The First Season` is read
/// from `The` or not at all, and `First and Second Season` names no one season.
const NOT_BEFORE_ORDINAL: [&str; 6] = ["the", "complete", "and", "&", "to", "through"];

/// The season marker in words that starts at the piece `start`: `season` or `series` and a cardinal (`Season One`), or
/// an ordinal and `season` or `series`, with `The`, `Complete` or both before it (`The Complete First Season`). A comma,
/// a colon or a semicolon at its end goes with it. Its words stand together, and a hyphen joins no other word to it but
/// a tag after it (`Mini-Series One` has none). An ordinal without `Complete` is the title's own when another season
/// number follows (`Safety First Season 2`). The caller sees to it that a title stands before it (the owner,
/// 2026-12-29; PU14-W1 to W5).
fn season_in_words(pieces: &[Piece], start: usize) -> Option<Marker> {
    let apart = |first: &Piece, second: &Piece| second.token > first.token + 1;
    let before = pieces[..start].last().filter(|piece| !apart(piece, &pieces[start]));
    if before.is_some_and(|piece| piece.token == pieces[start].token) {
        return None;
    }
    let together = pieces[start..].windows(2).take_while(|pair| !apart(&pair[0], &pair[1])).count() + 1;
    let words: Vec<String> =
        pieces[start..start + together].iter().map(|piece| piece.text.to_ascii_lowercase()).collect();
    let (number, length) = if LONG_SEASON_WORDS.contains(&words[0].as_str()) {
        let (number, length) = number_in_words(&words[1..], false)?;
        (number, 1 + length)
    } else {
        let the = usize::from(words[0] == "the");
        let complete = words.get(the).is_some_and(|word| word == "complete");
        let leading = the + usize::from(complete);
        let (number, length) = number_in_words(&words[leading..], true)?;
        let season = words.get(leading + length)?;
        if !LONG_SEASON_WORDS.contains(&without_sign(season)) {
            return None;
        }
        // Not from its middle: `Twenty Fifth Season` is not season 5.
        let from_the_middle = before.is_some_and(|piece| {
            let before = piece.text.to_ascii_lowercase();
            NOT_BEFORE_ORDINAL.contains(&before.as_str())
                || (leading == 0 && TENS.iter().any(|spelled| spelled[0] == before))
        });
        let length = leading + length + 1;
        let digits_follow = words.get(length).is_some_and(|word| pieces[start + length].digits && !is_year(word));
        let number_follows = without_sign(season) == season
            && (digits_follow || number_in_words(&words[length..], false).is_some());
        if from_the_middle || (number_follows && !complete) {
            return None;
        }
        (number, length)
    };
    let last = &pieces[start + length - 1];
    if pieces.get(start + length).is_some_and(|piece| piece.token == last.token && !piece.tag) {
        return None;
    }
    Some(Marker { kind: MarkerKind::Season, number, pieces: start..start + length })
}

/// The marker that starts at the piece `start`: a season number in words (`season_in_words`), or a season word or a disc
/// word and the digits after it. A comma, a colon or a semicolon at the end of the digits after `season` or `series`
/// goes with them (`Example Show Season 7, Disc 1`; PU14-W3). The words and the sign count only when `named`: a part of
/// a title stands before the marker (`markers`; PU14-W4). A disc number may stand in round or square brackets of its
/// own (`(Disc 1)`, but not `(Disc 1 of 2)`), and after `disc` it may be a word of `NUMBER_WORDS` that is a whole
/// hyphen part (`DISC ONE`, `Disc II`; not `D II`, not `Disc V2`), with no further part but a tag after it in its
/// token (`Disc II-UHD`, not `Disc X-Example`; the owner, 2026-12-29).
fn marker_at(pieces: &[Piece], start: usize, named: bool) -> Option<Marker> {
    if let Some(season) = season_in_words(pieces, start).filter(|_| named) {
        return Some(season);
    }
    let (word, number) = (&pieces[start], pieces.get(start + 1)?);
    if word.digits || word.tag || number.tag {
        return None;
    }
    let lower = word.text.to_ascii_lowercase();
    let bare = lower.strip_prefix(['(', '[']).unwrap_or(&lower);
    let in_brackets = bare.len() < lower.len();
    let kind = if SEASON_WORDS.contains(&lower.as_str()) {
        MarkerKind::Season
    } else if DISC_WORDS.contains(&bare) {
        MarkerKind::Disc
    } else {
        return None;
    };
    let after = pieces.get(start + 2).filter(|piece| piece.token == number.token);
    if number.digits {
        let ends_with = |ends: &[&str]| {
            after.is_some_and(|piece| piece.part == number.part && ends.contains(&piece.text.as_str()))
        };
        if in_brackets && !ends_with(&[")", "]"]) {
            return None;
        }
        let signed = named && LONG_SEASON_WORDS.contains(&lower.as_str()) && ends_with(&[",", ":", ";"]);
        let end = start + if in_brackets || signed { 3 } else { 2 };
        return Some(Marker { kind, number: number.text.parse().ok()?, pieces: start..end });
    }
    if bare != "disc" || after.is_some_and(|piece| piece.part == number.part || !piece.tag) {
        return None;
    }
    let text = if in_brackets { number.text.strip_suffix([')', ']'])? } else { number.text.as_str() };
    let index = NUMBER_WORDS.iter().position(|word| text.eq_ignore_ascii_case(word))?;
    Some(Marker { kind, number: index as u32 % 10 + 1, pieces: start..start + 2 })
}

/// Every marker of `pieces`, left to right; a piece belongs to one marker at most.
fn markers(pieces: &[Piece]) -> Vec<Marker> {
    let mut found: Vec<Marker> = Vec::new();
    // Whether a part of a title stands before `start`: a piece with a letter or a digit, no tag and in no marker.
    let mut named = false;
    for (start, piece) in pieces.iter().enumerate() {
        if found.last().is_some_and(|marker| start < marker.pieces.end) {
            continue;
        }
        match marker_at(pieces, start, named) {
            Some(marker) => found.push(marker),
            None => named |= !piece.tag && piece.text.chars().any(char::is_alphanumeric),
        }
    }
    found
}

/// The number of the first marker of `kind` in `raw`.
fn first_marker(raw: &str, kind: MarkerKind) -> Option<u32> {
    markers(&pieces(&tokens(raw))).into_iter().find(|marker| marker.kind == kind).map(|marker| marker.number)
}

/// A season number from `season N`, `series N`, `sN` or `sNN` (case-insensitive; `S3D3` gives 3; `S3D` and `3D`, format
/// tags, give none (ruling OR6); tokens split on spaces, underscores, hyphens and the letter boundary of `S3D3`), and
/// from `Season One`, `First Season` and the like after the show's name (`season_in_words`). Spec 8.1 "a season number
/// and a disc number are parsed". Def: T4. Use: T4.
pub fn parse_season(raw: &str) -> Option<u32> {
    first_marker(raw, MarkerKind::Season)
}

/// A disc number from `disc N`, `disc_N`, `discN`, `dN`, `D1` (`CHERNOBYL_D1` gives 1, `S3D3` gives 3), each also in
/// brackets of its own (`(Disc 1)`), and from `disc` with `one` to `ten` or `I` to `X` (`marker_at`); the D of `3D` or
/// `S3D` starts none (ruling OR6). Spec 8.1. Def: T4. Use: T4.
pub fn parse_disc_number(raw: &str) -> Option<u32> {
    first_marker(raw, MarkerKind::Disc)
}

/// The disc number that cleaning takes out of `raw`: the first one whose hyphen parts hold nothing but markers. In
/// `D2: Example Film` the `D2:` stays in the name, so it is the title's and says nothing about the disc (PU14-D4).
pub fn dropped_disc_number(raw: &str) -> Option<u32> {
    let pieces = pieces(&tokens(raw));
    let found = markers(&pieces);
    let in_marker: BTreeSet<usize> = found.iter().flat_map(|marker| marker.pieces.clone()).collect();
    let part_of = |index: usize| (pieces[index].token, pieces[index].part);
    let kept: BTreeSet<(usize, usize)> =
        (0..pieces.len()).filter(|index| !in_marker.contains(index)).map(part_of).collect();
    found
        .iter()
        .filter(|marker| marker.kind == MarkerKind::Disc)
        .find(|marker| marker.pieces.clone().all(|index| !kept.contains(&part_of(index))))
        .map(|marker| marker.number)
}

/// Spec 8.2: the name contains a season number, in digits or in words (as `parse_season` finds it). A disc number alone
/// never counts, and neither do the format tags `S3D` and `3D` (ruling OR6). Def: T4. Use: T4, T5.
pub fn has_season_marker(raw: &str) -> bool {
    parse_season(raw).is_some()
}

/// The region tags spec 8.1's cleaning removes ("region and format tags"), upper-case. A region tag that cleaning leaves
/// with nothing else of letters is the name (rulings OR6 and G8), since a disc labelled `US` or `US_UHD` is the film Us.
const REGION_TAGS: [&str; 12] = ["US", "UK", "EU", "WW", "DOM", "INT", "R1", "R2", "R3", "R4", "R5", "R6"];

/// The format tags spec 8.1's cleaning removes ("region and format tags"), upper-case, with `S3D` and `3D`
/// (stereoscopic 3D) added by ruling OR6; the pieces of `S3D` belong to no season marker (spec 8.2).
const FORMAT_TAGS: [&str; 14] = [
    "UHD", "4K", "BD", "BD50", "BLURAY", "BLU-RAY", "BDROM", "DVD", "DVD9", "NTSC", "PAL", "RETAIL", "S3D", "3D",
];

/// `token` without surrounding round or square brackets (`(UHD)`, `[2006]`).
fn unbracketed(token: &str) -> &str {
    token.trim_matches(|character: char| matches!(character, '(' | ')' | '[' | ']'))
}

/// A region tag, in any case, with or without brackets (spec 8.1, ruling OR6).
fn is_region_tag(token: &str) -> bool {
    REGION_TAGS.contains(&unbracketed(token).to_ascii_uppercase().as_str())
}

/// A region or format tag, in any case, with or without brackets (spec 8.1).
fn is_tag(token: &str) -> bool {
    is_region_tag(token) || FORMAT_TAGS.contains(&unbracketed(token).to_ascii_uppercase().as_str())
}

/// A year from 1900 to 2099, with or without brackets (spec 8.1 "trailing years").
fn is_year(token: &str) -> bool {
    let digits = unbracketed(token);
    digits.len() == 4
        && digits.bytes().all(|byte| byte.is_ascii_digit())
        && matches!(digits.parse::<u32>(), Ok(1900..=2099))
}

/// The words a trailing format phrase is made of, upper-case, beside `ULTRA` followed by `HD`, `DISC` after a Blu-ray
/// word and `3D` or `S3D` after any of them (PU-14, PU14-R1).
const PHRASE_WORDS: [&str; 8] = ["ULTRA-HD", "ULTRAHD", "4K", "UHD", "BLU-RAY", "BLURAY", "BD", "DVD"];

/// A trademark sign.
fn is_sign(character: char) -> bool {
    matches!(character, '™' | '®')
}

/// A token of separators alone: a hyphen, a dash, a colon or a bar.
fn is_separator(token: &str) -> bool {
    !token.is_empty() && token.chars().all(|character| matches!(character, '-' | '–' | '—' | ':' | '|'))
}

/// Drops the separators at the end of `tokens`.
fn drop_separators(tokens: &mut Vec<String>) {
    while tokens.last().is_some_and(|token| is_separator(token)) {
        tokens.pop();
    }
}

/// Whether `tokens` are one format phrase and nothing else (PU14-R1, R2): it starts with a word of `PHRASE_WORDS` or
/// with `Ultra HD`, every further token is such a word, `Disc` right after a Blu-ray word, `3D` or `S3D`, a sign, or a
/// token cleaning drops for its marker (`in_marker`), and the phrase holds a trademark sign. A word may stand in
/// brackets and carry a sign. A separator fits only with nothing but such markers after it (`Blu-ray™ - Disc 1`), so
/// in `Example 4K - Ultra HD™` the `4K` stays the title's.
fn is_format_phrase(tokens: &[String], in_marker: &[bool]) -> bool {
    let words: Vec<String> = tokens
        .iter()
        .map(|token| token.trim_matches(|c| matches!(c, '(' | ')' | '[' | ']') || is_sign(c)).to_ascii_uppercase())
        .collect();
    let mut index = 0;
    while index < tokens.len() {
        let started = index > 0;
        let word = words[index].as_str();
        let two_words = word == "ULTRA" && words.get(index + 1).is_some_and(|next| next == "HD");
        let only_markers_follow =
            || (index + 1..tokens.len()).all(|next| in_marker[next] || is_separator(&tokens[next]));
        let fits = two_words
            || PHRASE_WORDS.contains(&word)
            || (started && (in_marker[index] || matches!(word, "" | "3D" | "S3D")))
            || (started && is_separator(&tokens[index]) && only_markers_follow())
            || (started && word == "DISC" && matches!(words[index - 1].as_str(), "BLU-RAY" | "BLURAY"));
        if !fits {
            return false;
        }
        index += if two_words { 2 } else { 1 };
    }
    tokens.iter().any(|token| token.contains(is_sign))
}

/// Whether each of `tokens` holds pieces of markers and nothing else.
fn marker_only(tokens: &[String]) -> Vec<bool> {
    let pieces = pieces(tokens);
    let in_marker: BTreeSet<usize> = markers(&pieces).into_iter().flat_map(|marker| marker.pieces).collect();
    (0..tokens.len())
        .map(|token| {
            let mut own = pieces.iter().enumerate().filter(|(_, piece)| piece.token == token).peekable();
            own.peek().is_some() && own.all(|(index, _)| in_marker.contains(&index))
        })
        .collect()
}

/// The tokens of `raw` that may be its title's: every token but a trailing format phrase, the separators before it and
/// what follows it (PU-14, finding F15 of phase 4's acceptance). A disc number or a season marker after the phrase does
/// not hide it, since cleaning drops those. All the tokens when the name has no such phrase.
fn title_tokens(raw: &str) -> Vec<String> {
    let mut tokens = tokens(raw);
    let marker_only = marker_only(&tokens);
    let phrase = (0..tokens.len()).find(|&start| is_format_phrase(&tokens[start..], &marker_only[start..]));
    if let Some(start) = phrase {
        tokens.truncate(start);
        drop_separators(&mut tokens);
    }
    tokens
}

/// What cleaning keeps of `tokens`, token by token: the token's index, its text without its region and format tags (the
/// cleaned text, empty for a token that is a tag) and its text with them (ruling H1). A hyphen part whose every piece
/// belongs to a marker is dropped from both, and a token whose text with its tags is then empty is not kept (`D1-` in
/// `SHOW D1- X`, ruling J6). The trailing year is dropped from both too: the last token with a cleaned text, when that
/// text is a year and an earlier token has one as well, so a year before a trailing tag (`ALIEN_1979_UHD`) goes as
/// cleaning removes it. With them comes that year when it has no brackets, since it may be the title's own
/// (`BLADE_RUNNER_2049`, PU14-Y1). Spec 8.1 "Cleaning".
fn kept_tokens(tokens: &[String]) -> (Vec<(usize, String, String)>, Option<String>) {
    let pieces = pieces(tokens);
    let in_marker: BTreeSet<usize> = markers(&pieces).into_iter().flat_map(|marker| marker.pieces).collect();
    let mut kept: Vec<(usize, String, String)> = Vec::new();
    for (token, word) in tokens.iter().enumerate() {
        if is_tag(word) {
            kept.push((token, String::new(), word.clone()));
            continue;
        }
        let mut untagged: Vec<&str> = Vec::new();
        let mut with_tags: Vec<&str> = Vec::new();
        for (part, text) in word.split('-').enumerate() {
            let of_part: Vec<usize> = pieces
                .iter()
                .enumerate()
                .filter(|(_, piece)| piece.token == token && piece.part == part)
                .map(|(index, _)| index)
                .collect();
            if !of_part.is_empty() && of_part.iter().all(|index| in_marker.contains(index)) {
                continue;
            }
            with_tags.push(text);
            if !is_tag(text) {
                untagged.push(text);
            }
        }
        // J6: the joined text is tested, so a token whose only part left is empty (`D1-`) keeps nothing.
        let with_tags = with_tags.join("-");
        if !with_tags.is_empty() {
            kept.push((token, untagged.join("-"), with_tags));
        }
    }
    let cleaned: Vec<usize> = (0..kept.len()).filter(|&index| !kept[index].1.is_empty()).collect();
    let mut year = None;
    if let [_, .., last] = cleaned.as_slice() {
        if is_year(&kept[*last].1) {
            year = Some(kept.remove(*last).1).filter(|year| unbracketed(year) == year);
        }
    }
    (kept, year)
}

/// Spec 8.1 "Cleaning": underscores to spaces; disc numbers (`DISC 1`, `D1`, `DISC_1`, and since 2026-12-29 `(Disc 1)`,
/// `DISC ONE` and `Disc II`, `marker_at`), season markers (`SEASON 3`, `S3`, `S3D3`,
/// `SERIES 2`), region and format tags (whole tokens, case-insensitive: UHD, 4K, BD, BD50, BLURAY,
/// BLU-RAY, BDROM, DVD, DVD9, NTSC, PAL, US, UK, EU, WW, DOM, INT, R1 to R6, RETAIL, and S3D and 3D, the stereoscopic
/// 3D tags of ruling OR6) and a trailing year (1900 to 2099 as the last token) removed; repeated spaces collapsed;
/// trimmed. A bare number that is not a tag stays (`EXPENDABLES_3` gives `EXPENDABLES 3`). A marker or a tag that is a
/// whole hyphen part goes too (`MOVIE-D2` gives `MOVIE`, `X-MEN-UHD` gives `X-MEN`, `HUGO-S3D` gives `HUGO`); a
/// trailing format phrase that holds a trademark sign goes with its sign and the separators before it
/// (`EXAMPLE FILM - Ultra HD Blu-ray™` gives `EXAMPLE FILM`; PU-14, finding F15 of phase 4's acceptance); a tag
/// may sit in round or square brackets; a year that is the only token left stays. When exactly one token of the name is
/// a region tag, nothing kept holds a letter (after the trailing-year step) and nothing kept comes before the tag, the
/// name is that tag without its brackets, since a disc labelled `US` is the film Us: `US`, `(US)`, `US_UHD`, `US_2019`
/// and `US_D1` give `US`, and `Us (2019)` gives `Us` (rulings OR6 and G8, which replaces SR2's single-token scope; G8a
/// adds "nothing kept before it", so `1917_US` gives `1917` and stays generic). A format tag alone (`UHD`) or a name of
/// two region tags (`US UK`) cleans to nothing, and a region tag beside a word is removed (`THE UK FILES` gives
/// `THE FILES`). A title whose tags are part of it (`PIRANHA_3D`, Piranha 3D) loses them here; `tagged` keeps them for
/// plausibility (ruling H1). Def: T4. Use: T4.
pub fn clean(raw: &str) -> String {
    let tokens = title_tokens(raw);
    // Each kept token's cleaned text with the index of its token (G8a reads the order).
    let kept: Vec<(usize, String)> = kept_tokens(&tokens)
        .0
        .into_iter()
        .filter(|(_, cleaned, _)| !cleaned.is_empty())
        .map(|(token, cleaned, _)| (token, cleaned))
        .collect();
    // G8: a region tag that cleaning leaves with nothing else of letters is the name (`US_UHD`, `US_2019`: the film Us);
    // G8a: only when nothing kept comes before it, so a title of digits (`1917_US`) is not renamed.
    let regions: Vec<usize> = (0..tokens.len()).filter(|&index| is_region_tag(&tokens[index])).collect();
    if let [region] = regions.as_slice() {
        let lettered = kept.iter().any(|(_, piece)| piece.chars().any(char::is_alphabetic));
        let before = kept.iter().any(|(token, _)| token < region);
        if !lettered && !before {
            return unbracketed(&tokens[*region]).to_string();
        }
    }
    kept.into_iter().map(|(_, piece)| piece).collect::<Vec<String>>().join(" ")
}

/// Spec 8.1, ruling H1 (2026-10-19): the disc's own name with its region and format tags kept, which plausibility tries
/// before the cleaned name. Underscores read as spaces, and the disc numbers, season markers and trailing year that
/// `clean` removes go as it removes them, and so does a trailing format phrase (PU-14: `The Story of Us - Ultra HD™`
/// gives `The Story of Us`); every other region and format tag stays as written (with its brackets), and the
/// whole-label rule of G8 is not applied. `PIRANHA_3D` gives `PIRANHA 3D`, `The Last of Us` gives itself,
/// `ALIEN_1979_UHD` gives `ALIEN UHD`, `US_UHD` gives `US UHD`; a name without tags gives its cleaned form, also when a
/// marker leaves an empty hyphen part (`SHOW D1- X` gives `SHOW X`, ruling J6). When the tags add nothing to the
/// cleaned name, a bare trailing year stays, since it may be the title's own (`BLADE_RUNNER_2049` gives
/// `BLADE RUNNER 2049`, PU14-Y1); beside a tag that adds something it goes, so `PIRANHA_3D_2010` is still searched as
/// `PIRANHA 3D` (PU14-Y2). Def: H1. Use: H1 (`disc_name`).
pub fn tagged(raw: &str) -> String {
    let (kept, year) = kept_tokens(&title_tokens(raw));
    let mut words: Vec<String> = kept.into_iter().map(|(_, _, with_tags)| with_tags).collect();
    if fold_name(&words.join(" ")) == fold_name(&clean(raw)) {
        words.extend(year);
    }
    words.join(" ")
}

/// The cleaned name with the bare trailing year that `clean` removed, which may be the title's own: `BLADE_RUNNER_2049`
/// and `BLADE_RUNNER_2049_UHD` give `BLADE RUNNER 2049` (PU14-Y1). None when cleaning removed no year or one in
/// brackets, which is the release's.
fn with_year(raw: &str) -> Option<String> {
    Some(format!("{} {}", clean(raw), bare_year(raw)?))
}

/// The bare trailing year that `clean` removes from `raw`.
fn bare_year(raw: &str) -> Option<String> {
    kept_tokens(&title_tokens(raw)).1
}

/// The forms of the name that plausibility compares before the cleaned one, the most specific first, each with the
/// words that say what it keeps: with its tags and its bare trailing year, with its tags (ruling H1), with that year
/// (PU14-Y1, Y2). Only the forms that say something more: `PIRANHA_3D` has the second alone, `BLADE_RUNNER_2049` the
/// third alone, and a name with neither has none.
pub fn longer_forms(name: &DiscName) -> Vec<(&'static str, String)> {
    let with_year = with_year(&name.raw);
    let mut forms = Vec::new();
    // `tagged` is the form with the year when the tags add nothing.
    if name.has_tagged_form() && with_year.as_deref().map(fold_name) != Some(fold_name(&name.tagged)) {
        if let Some(year) = bare_year(&name.raw) {
            forms.push(("with its tags and its year kept", format!("{} {year}", name.tagged)));
        }
        forms.push(("with its tags kept", name.tagged.clone()));
    }
    forms.extend(with_year.map(|form| ("with its year kept", form)));
    forms
}

/// Spec 8.1's generic or placeholder names ("for example `DVD_VIDEO`, `DISC_1`, `LOGICAL_VOLUME_ID`, `VOLUME_SET_ID`")
/// and the other placeholders a disc carries, compared upper-case with spaces read as underscores. Def: T4. Use: T4.
pub const GENERIC_NAMES: [&str; 8] =
    ["DVD_VIDEO", "DISC_1", "LOGICAL_VOLUME_ID", "VOLUME_SET_ID", "BLURAY", "BDROM", "UNTITLED", "UNDEFINED"];

/// Spec 8.1: `DVD_VIDEO`, `DISC_1`, `LOGICAL_VOLUME_ID`, `VOLUME_SET_ID`, `BLURAY`, `BDROM`, `UNTITLED`, `UNDEFINED`, a
/// cleaned name that is empty, or one with no letter. The raw name is compared upper-case, its underscores and spaces
/// read alike (`dvd video` is `DVD_VIDEO`) and a trailing format phrase left out (`UNTITLED - Blu-ray™`, PU-14), and
/// so are the disc number and the season marker (`Untitled (Disc 1)`, PU14-D7); a generic name is never searched
/// (identity step 6). Def: T4. Use: T4.
pub fn is_generic(raw: &str, cleaned: &str) -> bool {
    let tokens = title_tokens(raw);
    let mut unmarked: Vec<String> =
        tokens.iter().zip(marker_only(&tokens)).filter(|(_, marker)| !marker).map(|(token, _)| token.clone()).collect();
    drop_separators(&mut unmarked);
    let placeholder = |tokens: &[String]| GENERIC_NAMES.contains(&tokens.join("_").to_ascii_uppercase().as_str());
    placeholder(&tokens) || placeholder(&unmarked) || !cleaned.chars().any(char::is_alphabetic)
}

/// Case-folded (Unicode lowercase), every character that is not alphanumeric or a space removed, spaces collapsed and
/// trimmed (`Pan's Labyrinth` and `PANS LABYRINTH` both give `pans labyrinth`). Spec 8.1 "after case-folding and
/// removing punctuation". Any whitespace counts as a space; accents stay (`Amélie` gives `amélie`). It does not call
/// `subtitle::text::fold` (ASCII folding for the text rule, other semantics). Def: T4. Use: T4.
pub fn fold_name(text: &str) -> String {
    let kept: String = text
        .to_lowercase()
        .chars()
        .map(|character| if character.is_whitespace() { ' ' } else { character })
        .filter(|character| character.is_alphanumeric() || *character == ' ')
        .collect();
    kept.split_whitespace().collect::<Vec<&str>>().join(" ")
}

/// A result is plausible when `fold_name` of its title or original title equals `fold_name(cleaned)` (spec 8.1 "A TMDb
/// search result is plausible when its title or original title equals the cleaned name after case-folding and
/// removing punctuation"); a cleaned name that folds to nothing makes no result plausible. `display_title` and
/// `original` give `name` and `original_name` for a TV result. The disc name's search (`lookup::identify`) compares
/// with the name with its tags kept (`DiscName.tagged`) first: when that differs from the cleaned name and some result
/// matches it, only those results are plausible (spec 8.1, ruling H1). Def: T4. Use: T4, H1.
pub fn plausible(result: &TmdbSearchResult, cleaned: &str) -> bool {
    let wanted = fold_name(cleaned);
    !wanted.is_empty() && (fold_name(result.display_title()) == wanted || fold_name(result.original()) == wanted)
}

/// The words that start a part mark, folded (finding H1 of phase 4b).
const PART_WORDS: [&str; 2] = ["pt", "part"];
/// The words that are an edition mark alone, folded: `(EXT.)`, `(Remastered)`.
const EDITION_WORDS: [&str; 7] =
    ["ext", "extended", "unrated", "uncut", "theatrical", "remastered", "restored"];
/// The words that are one only before a word of `EDITION_NOUNS`: `(Final Cut)`, but not `(Special)`.
const EDITION_WORDS_WITH_NOUN: [&str; 5] = ["directors", "special", "final", "ultimate", "international"];
const EDITION_NOUNS: [&str; 4] = ["cut", "edition", "version", "release"];

/// A disc's name without the marks for the part and the edition at its end (`without_marks`). Def: finding H1 of phase
/// 4b. Use: `lookup::found_by_name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WithoutMarks {
    /// The names to compare, at least one, the one that keeps the most first.
    pub forms: Vec<String>,
    /// Whether a part mark went, which a title may own (`Example Film: Part Two`): `names_a_part` then decides.
    pub part: bool,
}

/// Whether `text` is one or two digits.
fn is_part_digits(text: &str) -> bool {
    matches!(text.len(), 1 | 2) && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether the lower-case `word` is a part word and its digits in one: `pt1`, `pt.1`, `part12`.
fn is_part_in_one(word: &str) -> bool {
    let numbers = PART_WORDS.iter().filter_map(|part| word.strip_prefix(*part));
    numbers.map(|number| number.strip_prefix('.').unwrap_or(number)).any(is_part_digits)
}

/// How many tokens at the end of `tokens` are a part mark: `PT. 1`, `Part One`, `(Part II)` are two, `PT1` is one, and
/// 0 is no mark. A Roman number needs its own token, so a word such as `Partii` is none, and neither are two parts
/// (`Part 1&2`).
fn part_mark(tokens: &[String]) -> usize {
    let word = |token: &String| token.trim_matches(|character: char| !character.is_alphanumeric()).to_lowercase();
    let Some(last) = tokens.last().map(word) else { return 0 };
    if is_part_in_one(&last) {
        return 1;
    }
    let before = tokens.len().checked_sub(2).map(|index| word(&tokens[index])).unwrap_or_default();
    let numbered = is_part_digits(&last) || NUMBER_WORDS.contains(&last.as_str());
    if numbered && PART_WORDS.contains(&before.as_str()) {
        2
    } else {
        0
    }
}

/// How many tokens at the end of `tokens` are an edition mark in round or square brackets: `(EXT.)`, `[Extended Cut]`,
/// `(Director's Cut)`; 0 is none.
fn edition_mark(tokens: &[String]) -> usize {
    if !tokens.last().is_some_and(|token| token.ends_with([')', ']'])) {
        return 0;
    }
    let Some(start) = tokens.iter().rposition(|token| token.starts_with(['(', '['])) else { return 0 };
    let words: Vec<String> = tokens[start..].iter().map(|token| fold_name(token)).collect();
    let (marks, noun) = match words.split_last() {
        Some((last, before)) if EDITION_NOUNS.contains(&last.as_str()) => (before, true),
        _ => (words.as_slice(), false),
    };
    let is_mark = |word: &String| {
        EDITION_WORDS.contains(&word.as_str()) || (noun && EDITION_WORDS_WITH_NOUN.contains(&word.as_str()))
    };
    if !marks.is_empty() && marks.iter().all(is_mark) {
        words.len()
    } else {
        0
    }
}

/// Drops the mark that `mark` counts at the end of `tokens`, with the separators before it. Whether there was one.
fn drop_mark(tokens: &mut Vec<String>, mark: fn(&[String]) -> usize) -> bool {
    let count = mark(tokens);
    if count == 0 {
        return false;
    }
    tokens.truncate(tokens.len() - count);
    drop_separators(tokens);
    true
}

/// The disc's name without a part mark at its end and then without an edition mark in brackets at its end, each with
/// the separators before it: `EXAMPLE FILM (EXT.) - PT. 1` gives `EXAMPLE FILM`. A tag or a year may be the title's own
/// (ruling H1), so the forms are, those that say the same once: the name with its tags kept, the cleaned name, and what
/// cleaning leaves of the first, which drops a year that a mark hid (`Example 2049 (Extended)` gives `Example 2049`,
/// then `Example`). None when the name ends in neither mark, and when what is left would never be searched
/// (`is_generic`: `1917 Part 2`, `Untitled (Extended)`, `Part 2` alone). A name found only this way never files by
/// itself, and a title may own its part (`names_a_part`). Pure. Def: finding H1 of phase 4b. Use:
/// `lookup::found_by_name`.
pub fn without_marks(name: &DiscName) -> Option<WithoutMarks> {
    let mut part = false;
    let mut left: Vec<String> = Vec::new();
    for whole in [&name.tagged, &name.cleaned] {
        let mut tokens = tokens(whole);
        // `(Extended) - Disc 1`: cleaning took the disc number and left the hyphen after the mark.
        drop_separators(&mut tokens);
        let without_part = drop_mark(&mut tokens, part_mark);
        if drop_mark(&mut tokens, edition_mark) || without_part {
            part |= without_part;
            left.push(tokens.join(" "));
        }
    }
    let first = left.first()?;
    let shortest = clean(first);
    if is_generic(first, &shortest) {
        return None;
    }
    left.push(shortest);
    let mut seen = BTreeSet::from([String::new()]);
    left.retain(|form| seen.insert(fold_name(form)));
    Some(WithoutMarks { forms: left, part })
}

/// Whether `result` is itself called a part of the film or show named `short`: its title or original title is `short`,
/// then `Part` or `Pt` and a word (`Example Film: Part III`, `Example Film Part VI: The Return`) or both in one
/// (`Example Film Part2`). A dash, a colon or a dot counts as a space too (`Example Film-Part 2`, `Pt.2`). The part
/// mark of a disc's name may then be its title's, however it writes the number. Pure. Def: finding H1 of phase 4b. Use:
/// `lookup::found_by_name`.
pub fn names_a_part(result: &TmdbSearchResult, short: &str) -> bool {
    let spaced = |text: &str| fold_name(&text.replace(['-', '\u{2013}', '\u{2014}', ':', '|', '/', ',', '.'], " "));
    let is_part = |title: String, short: String| {
        let rest = title.strip_prefix(short.as_str()).and_then(|rest| rest.strip_prefix(' ')).unwrap_or_default();
        let mut words = rest.split(' ');
        let word = words.next().unwrap_or_default();
        is_part_in_one(word) || (PART_WORDS.contains(&word) && words.next().is_some())
    };
    [result.display_title(), result.original()]
        .iter()
        .any(|title| is_part(fold_name(title), fold_name(short)) || is_part(spaced(title), spaced(short)))
}

/// `text` with "&" read as "and" and its letters without their accents: `fold_name` of the rest (PU-14, ruling B2 of
/// 2026-12-27). For the order of a list only: `plausible`, which decides what may file, does not call it.
fn even_name(text: &str) -> String {
    let spelled = text.to_lowercase().replace('&', " and ").replace('ß', "ss");
    let plain: String = spelled.nfkd().filter(|&c| canonical_combining_class(c) == 0).collect();
    fold_name(&plain)
}

/// Whether `result` is `plausible` for `name`, or would be with accents and "&" evened out on both sides (`even_name`):
/// `AMELIE` fits `Amélie`. It never makes a result plausible; the review sheet lists such a result of the label's
/// search first (PU14-S4). Pure. Def: PU-14. Use: `review_doc::add_label_results`.
pub fn evenly_equal(result: &TmdbSearchResult, name: &str) -> bool {
    let wanted = even_name(name);
    let even = |title: &str| !wanted.is_empty() && even_name(title) == wanted;
    plausible(result, name) || even(result.display_title()) || even(result.original())
}

/// The disc's `volume_label`, read as a name, when TMDb is worth asking for it because `name` found nothing: a
/// suggestion on the review sheet only (PU-14, ruling B1 of 2026-12-27; PU14-S2, S3). Its cleaned form is what is
/// searched. None when the name came from the label itself, when there is no label or it is generic, and when it folds
/// to a form of the name that was searched. Pure. Def: PU-14. Use: the engine's review worker.
pub fn label_to_search(name: &DiscName, volume_label: Option<&str>) -> Option<DiscName> {
    if name.source == NameSource::VolumeLabel {
        return None;
    }
    let label = disc_name(None, volume_label).filter(|label| !label.generic)?;
    let folded = fold_name(&label.cleaned);
    let searched = !name.generic && [&name.cleaned, &name.tagged].iter().any(|form| fold_name(form) == folded);
    (!searched).then_some(label)
}

/// Where the disc's own name came from (8.1 "the bdmt disc name, else the volume label"). Def: T4. Use: T4, T7.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameSource {
    /// The `<di:name>` of `BDMV/META/DL/bdmt_*.xml` (6.1 step 2; `disc::bdmt_name` reads it).
    Bdmt,
    /// CINFO 32, the volume label.
    VolumeLabel,
}

impl NameSource {
    /// The serde spelling: "bdmt" or "volume_label". Spec 8.1.
    pub fn as_str(self) -> &'static str {
        match self {
            NameSource::Bdmt => "bdmt",
            NameSource::VolumeLabel => "volume_label",
        }
    }

    /// Both sources, in 8.1's order of preference. Spec 8.1.
    pub const ALL: [NameSource; 2] = [NameSource::Bdmt, NameSource::VolumeLabel];
}

impl std::str::FromStr for NameSource {
    type Err = String;

    /// Only the `as_str` spellings.
    fn from_str(text: &str) -> Result<NameSource, String> {
        NameSource::ALL
            .into_iter()
            .find(|source| source.as_str() == text)
            .ok_or_else(|| format!("'{text}' is not a name source (bdmt or volume_label)"))
    }
}

/// The disc's own name with the evidence parsed from it before cleaning, its cleaned form and its form with its tags
/// kept (ruling H1). Spec 8.1, 8.2. Def: T4. Use: T4 (identify), T5 (season marker), T6 (season), T7.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DiscName {
    /// The name as given, trimmed.
    pub raw: String,
    pub source: NameSource,
    /// `parse_season(raw)`.
    pub season: Option<u32>,
    /// `parse_disc_number(raw)`.
    pub disc: Option<u32>,
    /// `clean(raw)`.
    pub cleaned: String,
    /// `tagged(raw)`: the name with its region and format tags kept, which plausibility tries before `cleaned` (spec
    /// 8.1, ruling H1), or with its bare trailing year when the tags add nothing (PU14-Y1); equal to `cleaned` for a
    /// name with neither.
    pub tagged: String,
    /// `is_generic(raw, cleaned)`.
    pub generic: bool,
    /// `has_season_marker(raw)` (8.2).
    pub season_marker: bool,
}

impl DiscName {
    /// Whether the name has a tagged form worth its own search: `tagged` differs from `cleaned` once both are folded
    /// (`fold_name`, so `Piranha (US)` and `Piranha US` are one name). It is the one definition of ruling J8's second
    /// query and of ruling H1's tagged-first plausibility; core's queries and plausibility, the live round and the
    /// restart all ask it. Pure: no I/O. Def: T4-8 (PR #15 review round 1, R10). Use: T4-9, T4-13.
    pub fn has_tagged_form(&self) -> bool {
        fold_name(&self.tagged) != fold_name(&self.cleaned)
    }
}

/// `text` trimmed, when Some and not blank.
fn given(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// The bdmt name when Some and not blank, else the volume label when Some and not blank, else None. The caller builds
/// it once (`disc_name(bdmt, disc.volume_label.as_deref())`), searches TMDb with its `cleaned` (and with its `tagged`
/// too when the two differ once folded, passing both answer pages merged as `LookupInputs.search` says, ruling J8), and
/// passes it as `LookupInputs.name`; `plan::plan` reads it from there and copies it into `PlanEvidence.name`. Spec 8.1
/// "The disc's own name is the `bdmt` disc name, else the volume label". Def: T4. Use: T7 (tests), T15.
pub fn disc_name(bdmt: Option<&str>, volume_label: Option<&str>) -> Option<DiscName> {
    let (raw, source) = match (given(bdmt), given(volume_label)) {
        (Some(name), _) => (name, NameSource::Bdmt),
        (None, Some(label)) => (label, NameSource::VolumeLabel),
        (None, None) => return None,
    };
    let cleaned = clean(raw);
    Some(DiscName {
        raw: raw.to_string(),
        source,
        season: parse_season(raw),
        disc: parse_disc_number(raw),
        generic: is_generic(raw, &cleaned),
        season_marker: has_season_marker(raw),
        cleaned,
        tagged: tagged(raw),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_label_is_searched_only_when_it_says_something_else() {
        let query = |name: &str, label: Option<&str>| {
            label_to_search(&disc_name(Some(name), label).unwrap(), label).map(|label| label.cleaned)
        };
        assert_eq!(
            query("Example Show: The Complete Series", Some("EXAMPLE_SHOW_S3D2")).as_deref(),
            Some("EXAMPLE SHOW")
        );
        // A generic name was never searched, so any label with letters says something else.
        assert_eq!(query("Disc 1", Some("EXAMPLE_FILM")).as_deref(), Some("EXAMPLE FILM"));
        for (name, label) in [
            ("Example Show", Some("EXAMPLE_SHOW")),
            ("Example Show", Some("EXAMPLE_SHOW_S1_D1")),
            ("Example Show: Season Three", Some("EXAMPLE_SHOW_S3D2")),
            ("Piranha 3D", Some("PIRANHA")),
            ("Example Show", Some("DVD_VIDEO")),
            ("Example Show", Some("  ")),
            ("Example Show", None),
        ] {
            assert_eq!(query(name, label), None, "{name} {label:?}");
        }
        // The label was the name, so it was searched already.
        let named = disc_name(None, Some("EXAMPLE_SHOW")).unwrap();
        assert_eq!(label_to_search(&named, Some("EXAMPLE_SHOW")), None);
    }

    #[test]
    fn accents_and_the_ampersand_are_evened_out() {
        let titled = |title: &str| -> TmdbSearchResult {
            serde_json::from_value(serde_json::json!({"media_type": "movie", "id": 1, "title": title})).unwrap()
        };
        for (title, name) in [
            ("Amélie", "AMELIE"),
            ("Amelie", "AMÉLIE"),
            ("Romeo & Juliet", "ROMEO AND JULIET"),
            ("Romeo and Juliet", "ROMEO & JULIET"),
            ("Made Up Straße", "MADE UP STRASSE"),
        ] {
            assert!(evenly_equal(&titled(title), name), "{title} {name}");
            assert!(!plausible(&titled(title), name), "{title} {name}: only the list's order knows this");
        }
        // Whatever `plausible` takes is taken here too.
        for (title, name) in [("Example™", "EXAMPLE"), ("Romeo & Juliet", "ROMEO JULIET"), ("Example", "EXAMPLE")] {
            assert!(plausible(&titled(title), name) && evenly_equal(&titled(title), name), "{title} {name}");
        }
        assert!(!evenly_equal(&titled("Amélie"), "AMELIE 2"));
        assert!(!evenly_equal(&titled("&"), ""));
        assert!(!evenly_equal(&titled(""), ""));
    }

    #[test]
    fn a_season_number_is_parsed_from_every_spelling() {
        assert_eq!(parse_season("EXAMPLE SHOW S3D3"), Some(3));
        assert_eq!(parse_season("FRIENDS_SEASON_1"), Some(1));
        assert_eq!(parse_season("Friends Season 10 Disc 2"), Some(10));
        assert_eq!(parse_season("season3"), Some(3));
        assert_eq!(parse_season("BLACKADDER SERIES 2"), Some(2));
        assert_eq!(parse_season("SHOW_S03"), Some(3));
        assert_eq!(parse_season("show s1 d2"), Some(1));
        assert_eq!(parse_season("SHOW-S2"), Some(2));
    }

    #[test]
    fn a_name_without_a_season_marker_has_no_season() {
        for raw in [
            "CHERNOBYL_D1",
            "Chernobyl Disc 1",
            "EXPENDABLES_3",
            "Pan's Labyrinth",
            "Ocean's 11",
            "THE COMPLETE SERIES DISC 1",
            "SMILE",
            "",
        ] {
            assert_eq!(parse_season(raw), None, "{raw}");
        }
    }

    #[test]
    fn a_disc_number_is_parsed_from_every_spelling() {
        assert_eq!(parse_disc_number("CHERNOBYL_D1"), Some(1));
        assert_eq!(parse_disc_number("Chernobyl Disc 2"), Some(2));
        assert_eq!(parse_disc_number("FIREFLY_DISC_3"), Some(3));
        assert_eq!(parse_disc_number("firefly disc4"), Some(4));
        assert_eq!(parse_disc_number("EXAMPLE SHOW S3D3"), Some(3));
        assert_eq!(parse_disc_number("SHOW_d02"), Some(2));
        for raw in ["EXPENDABLES_3", "JOHN_WICK_UHD", "BLACKADDER SERIES 2", "DVD9", "R2", ""] {
            assert_eq!(parse_disc_number(raw), None, "{raw}");
        }
    }

    #[test]
    fn a_disc_number_in_brackets_is_read_and_removed_with_them() {
        for (raw, number) in [
            ("Example Film (Disc 1)", 1),
            ("Example Film [Disc 2]", 2),
            ("EXAMPLE_FILM_(DISC_3)", 3),
            ("Example Film (disc4)", 4),
            ("Example Film (Disc-5)", 5),
            ("Example Film (D6)", 6),
            ("(Disc 12) Example Film", 12),
            ("Example Film (Disc 1) UHD", 1),
        ] {
            assert_eq!(parse_disc_number(raw), Some(number), "{raw}");
            assert_eq!(fold_name(&clean(raw)), "example film", "{raw}");
        }
        assert_eq!(tagged("Example 3D (Disc 1)"), "Example 3D");
        let name = disc_name(Some("Example Show: Season 2 (Disc 3)"), None).unwrap();
        assert_eq!((name.cleaned.as_str(), name.season, name.disc), ("Example Show:", Some(2), Some(3)));
    }

    #[test]
    fn a_disc_number_in_words_or_roman_numerals_is_read_and_removed() {
        let words = ["One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten"];
        let romans = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];
        for written in [words, romans] {
            for (number, text) in (1..).zip(written) {
                for raw in [
                    format!("Example Film Disc {text}"),
                    format!("EXAMPLE_FILM_DISC_{}", text.to_uppercase()),
                    format!("example film - disc {}", text.to_lowercase()),
                    format!("Example Film Disc-{text}"),
                    format!("Example Film (Disc {text})"),
                    format!("Disc {text} Example Film"),
                    format!("Example Film Disc {text} - Blu-ray™"),
                ] {
                    assert_eq!(parse_disc_number(&raw), Some(number), "{raw}");
                    assert_eq!(fold_name(&clean(&raw)), "example film", "{raw}");
                    assert_eq!(fold_name(&tagged(&raw)), "example film", "{raw}");
                }
            }
        }
        let name = disc_name(Some("Example Show Season 12 - Disc Two"), None).unwrap();
        assert_eq!((name.cleaned.as_str(), name.season, name.disc), ("Example Show -", Some(12), Some(2)));
    }

    #[test]
    fn what_only_looks_like_a_disc_number_stays_in_the_name() {
        for raw in [
            "Example Film Disc",
            "Example Film Disc A",
            "Example Film Disc Eleven",
            "Example Film Disc Onehundred",
            "Example Film Disc V2",
            "Example Film Bonus Disc",
            "Example Film Discs One",
            "Example Discovery One",
            "Example Film D One",
            "Example Film D II",
            "Example Film One",
            "Example Film II",
            "Example Film (Disc 1",
            "Example Film (Disc One",
            "Example Film Disc One)",
            "Example Film (Disc 1 of 2)",
            "Example Film (Disc One of Two)",
            "Example Film (Discs 1)",
            "Example Film (1)",
        ] {
            assert_eq!(parse_disc_number(raw), None, "{raw}");
            assert_eq!(clean(raw), raw, "{raw}");
        }
    }

    #[test]
    fn a_season_number_in_words_is_read_and_removed() {
        let spelled = [
            (1, "One", "First"),
            (2, "Two", "Second"),
            (3, "Three", "Third"),
            (4, "Four", "Fourth"),
            (5, "Five", "Fifth"),
            (6, "Six", "Sixth"),
            (7, "Seven", "Seventh"),
            (8, "Eight", "Eighth"),
            (9, "Nine", "Ninth"),
            (10, "Ten", "Tenth"),
            (11, "Eleven", "Eleventh"),
            (12, "Twelve", "Twelfth"),
            (13, "Thirteen", "Thirteenth"),
            (14, "Fourteen", "Fourteenth"),
            (15, "Fifteen", "Fifteenth"),
            (16, "Sixteen", "Sixteenth"),
            (17, "Seventeen", "Seventeenth"),
            (18, "Eighteen", "Eighteenth"),
            (19, "Nineteen", "Nineteenth"),
            (20, "Twenty", "Twentieth"),
            (21, "Twenty-One", "Twenty-First"),
            (25, "Twenty Five", "Twenty Fifth"),
            (30, "Thirty", "Thirtieth"),
            (48, "Forty-Eight", "Forty-Eighth"),
            (99, "Ninety-Nine", "Ninety-Ninth"),
        ];
        for (number, cardinal, ordinal) in spelled {
            for raw in [
                format!("Example Show Season {cardinal}"),
                format!("EXAMPLE_SHOW_SEASON_{}_D1", cardinal.to_uppercase()),
                format!("example show - series {} - disc 1", cardinal.to_lowercase()),
                format!("Example Show: Season {cardinal}: Disc One"),
                format!("Example Show Season {cardinal}, Disc 1"),
                format!("Example Show Season {cardinal} - Blu-ray™"),
                format!("Example Show: The Complete {ordinal} Season"),
                format!("EXAMPLE_SHOW_COMPLETE_{}_SEASON_D1", ordinal.to_uppercase()),
                format!("Example Show - The {ordinal} Season, Disc 1"),
                format!("example show {} series (disc 1)", ordinal.to_lowercase()),
            ] {
                assert_eq!(parse_season(&raw), Some(number), "{raw}");
                assert!(has_season_marker(&raw), "{raw}");
                assert_eq!(fold_name(&clean(&raw)), "example show", "{raw}");
                assert_eq!(fold_name(&tagged(&raw)), "example show", "{raw}");
            }
        }
        let name = disc_name(Some("Example Show: The Complete Second Season - Disc Three"), None).unwrap();
        assert_eq!((name.cleaned.as_str(), name.season, name.disc), ("Example Show: -", Some(2), Some(3)));
        assert_eq!(clean("Example Show Season One-UHD"), "Example Show");
    }

    #[test]
    fn a_sign_after_a_season_number_goes_with_it() {
        for (raw, number) in [
            ("Example Show - Season 7,  Disc 1", 7),
            ("Example Show: Season 12: Disc 1", 12),
            ("EXAMPLE_SHOW_SERIES_2;_DISC_1", 2),
        ] {
            assert_eq!(parse_season(raw), Some(number), "{raw}");
            assert_eq!(fold_name(&clean(raw)), "example show", "{raw}");
        }
        // Only a sign that stands at the end of the number, and only after the whole word.
        assert_eq!(clean("Example Show Season 4.5 (Disc 1)"), "Example Show 4.5");
        assert_eq!(clean("Example Show Season 1,2"), "Example Show 1,2");
        assert_eq!(clean("Example S4: The Example"), "Example S4: The Example");
        // A film may be named like this, so a name that begins with it keeps what it kept.
        assert_eq!(clean("Series 7: The Example"), "7: The Example");
    }

    #[test]
    fn what_only_looks_like_a_season_in_words_stays_in_the_name() {
        for raw in [
            // Nothing stands before it, so it may be the title.
            "Season One",
            "Series Seven: The Example",
            "First Season",
            "The First Season",
            "The Complete First Season",
            "Twenty-Fifth Season",
            "The Twenty Fifth Season",
            "4K The Fifth Season",
            "UK Season One",
            "– Season One",
            // No number, or one of another form.
            "Example Show: The Final Season",
            "Example Show: The Complete Series",
            "Example Show Season",
            "Example Show Season First",
            "Example Show First, Season",
            "Example Show One Season",
            "Example Show Season Oneida",
            "Example Show Season Zero",
            "Example Show Seasons One",
            "Example Show S One",
            "Example Show Series II",
            // Joined to more, or apart.
            "Example Show Season One-Two",
            "Example Show Season Twenty-One-Two",
            "Example Show First Season-Example",
            "Example Mini-Series One",
            "Example Show: The Complete First and Second Season",
            "Example Show First & Second Season",
            "Example Show Season - One Example",
            "Example Show First - Season Example",
            // In brackets.
            "Example Show (Season One)",
            "Example Show (The First Season)",
            "Example Show (Season 2)",
            "Example Show (S2)",
        ] {
            assert_eq!(parse_season(raw), None, "{raw}");
            assert!(!has_season_marker(raw), "{raw}");
            assert_eq!(fold_name(&tagged(raw)), fold_name(raw), "{raw}");
        }
        assert_eq!(clean("Disc 1 - The Fifth Season"), "- The Fifth Season");
        assert_eq!(clean("4K Series 7: The Example"), "7: The Example");
        // Twenty twelve is no number of a season, and surely not 32.
        assert_eq!(parse_season("Example Show Season Twenty Twelve"), Some(20));
        // A sign ends the number: this is season 20.
        assert_eq!(parse_season("Example Show Season Twenty: One Example"), Some(20));
        assert_eq!(clean("Example Show Season Twenty: One Example"), "Example Show One Example");
        // Two seasons leave the second in the name, as `Season 1 & 2` does, so no show is taken for the first alone.
        assert_eq!(clean("Example Show Season One & Two"), "Example Show & Two");
    }

    #[test]
    fn an_ordinal_that_ends_the_shows_title_is_not_its_season() {
        for (raw, title, number) in [
            ("EXAMPLE_FIRST_SEASON_2_DISC_1", "EXAMPLE FIRST", 2),
            ("Example the Seventh Season 1", "Example the Seventh", 1),
            ("Example The Third Series 3", "Example The Third", 3),
            ("Example First Season Two", "Example First", 2),
            ("Example First: Season Two", "Example First:", 2),
        ] {
            assert_eq!((clean(raw).as_str(), parse_season(raw)), (title, Some(number)), "{raw}");
        }
        // After `Complete` it is the season's, and a year after the season is no season number.
        for raw in ["Example Show The Complete Fifth Season 2005", "Example Show Fifth Season 2005"] {
            assert_eq!((clean(raw).as_str(), parse_season(raw)), ("Example Show", Some(5)), "{raw}");
        }
        // A sign ends the season, so the word after it is no second number of it.
        let signed = "Example Show First Season, Two Films";
        assert_eq!((clean(signed).as_str(), parse_season(signed)), ("Example Show Two Films", Some(1)));
    }

    #[test]
    fn a_word_of_the_title_before_a_hyphen_does_not_hide_the_season() {
        for (raw, title, number) in [
            ("Example, The - The Complete First Season - Disc 1", "Example, The - -", 1),
            ("Example, The - Second Season", "Example, The -", 2),
            ("Example Thirty - The First Season", "Example Thirty -", 1),
            ("Example Thirty The First Season", "Example Thirty", 1),
        ] {
            assert_eq!((clean(raw).as_str(), parse_season(raw)), (title, Some(number)), "{raw}");
        }
    }

    #[test]
    fn brackets_around_more_than_the_disc_number_are_read_as_before() {
        for raw in ["Example Show (Season 1 Disc 2)", "[Example Show S1 D2]"] {
            assert_eq!(parse_disc_number(raw), Some(2), "{raw}");
        }
        assert_eq!(clean("[Example Show S1 D2]"), "[Example Show D2]");
    }

    #[test]
    fn a_name_that_is_only_a_disc_number_in_words_or_brackets_is_generic() {
        for raw in ["DISC ONE", "DISC_II", "(Disc 1)", "[Disc Two]", "Blu-ray™ (Disc 1)", "UHD (Disc 2)"] {
            assert_eq!(clean(raw), "", "{raw}");
            assert!(is_generic(raw, &clean(raw)), "{raw}");
        }
    }

    #[test]
    fn a_disc_number_in_brackets_does_not_hide_a_format_phrase() {
        for raw in [
            "Example Film - Ultra HD Blu-ray™ (Disc 1)",
            "Example Film - Blu-ray™ - Disc One",
            "Example Film (Disc 1) - Ultra HD™",
        ] {
            assert_eq!((clean(raw).as_str(), tagged(raw).as_str()), ("Example Film", "Example Film"), "{raw}");
            assert_eq!(parse_disc_number(raw), Some(1), "{raw}");
        }
    }

    #[test]
    fn a_disc_number_after_the_marks_of_the_name_uncovers_them() {
        assert_eq!(short("Example Film (Extended) (Disc 1)"), Some(("Example Film".to_string(), false)));
        // The hyphen that a dropped disc number leaves behind does not hide them.
        for raw in ["Example Film (Restored Version) – Disc 1", "Example Film (Extended) - DISC ONE"] {
            assert_eq!(short(raw), Some(("Example Film".to_string(), false)), "{raw}");
        }
        assert_eq!(short("EXAMPLE FILM PT. 2 - DISC TWO"), Some(("EXAMPLE FILM".to_string(), true)));
        assert_eq!(short("Example Film - Disc One"), None);
    }

    #[test]
    fn a_number_word_that_a_hyphen_joins_to_more_is_no_disc_number() {
        for raw in ["Example Disc I-II", "Example Film Disc One-Two", "Disc X-Example", "Example Film (Disc One)-Two"] {
            assert_eq!(parse_disc_number(raw), None, "{raw}");
            assert_eq!(clean(raw), raw, "{raw}");
        }
        // A tag after the hyphen is no part of the title.
        assert_eq!((clean("Example Film Disc II-UHD").as_str(), parse_disc_number("Disc II-UHD")), ("Example Film", Some(2)));
    }

    #[test]
    fn a_bare_year_at_the_end_may_be_the_titles_own() {
        // Without it, `Example 2000` would be taken for the film `Example`.
        for raw in [
            "EXAMPLE_2000",
            "Example 2000 Disc 1",
            "EXAMPLE_2000_D1",
            "Example 2000 (Disc 1)",
            "EXAMPLE_2000_DISC_ONE",
            "Example 2000 - Ultra HD™",
        ] {
            assert_eq!((fold_name(&clean(raw)).as_str(), fold_name(&tagged(raw)).as_str()), ("example", "example 2000"), "{raw}");
            assert_eq!(with_year(raw).map(|form| fold_name(&form)).as_deref(), Some("example 2000"), "{raw}");
        }
        // A year in brackets is the release's, a year alone is the name, and a year inside the name is no year at its end.
        for raw in ["Example (2000)", "Example [2000] Disc 1", "Example (2000) - Ultra HD™", "2000", "Example", "Example 2000 Film"] {
            assert_eq!(tagged(raw), clean(raw), "{raw}");
            assert_eq!(with_year(raw), None, "{raw}");
        }
    }

    #[test]
    fn a_year_does_not_take_the_place_of_a_tag_that_may_be_the_titles_own() {
        for (raw, with_tags, year) in [
            ("EXAMPLE_3D_2010", "EXAMPLE 3D", "EXAMPLE 2010"),
            ("Example 3D 2010 (Disc 1)", "Example 3D", "Example 2010"),
            ("Example 3D 2010 - Blu-ray™", "Example 3D", "Example 2010"),
            ("The Example of Us 2023 Disc 1", "The Example of Us", "The Example of 2023"),
            ("EXAMPLE_2049_UHD", "EXAMPLE UHD", "EXAMPLE 2049"),
        ] {
            assert_eq!((tagged(raw).as_str(), with_year(raw).as_deref()), (with_tags, Some(year)), "{raw}");
        }
    }

    #[test]
    fn a_placeholder_with_a_disc_number_is_still_a_placeholder() {
        for raw in ["Untitled (Disc 1)", "UNTITLED_DISC_ONE", "UNTITLED - Disc II", "DVD_VIDEO_DISC_ONE", "UNTITLED_DISC_1"] {
            assert!(is_generic(raw, &clean(raw)), "{raw}");
        }
        for raw in ["Untitled (2019)", "Untitled Example (Disc 1)", "The Untitled (Disc 1)"] {
            assert!(!is_generic(raw, &clean(raw)), "{raw}");
        }
    }

    #[test]
    fn a_disc_number_alone_is_not_a_season_marker() {
        assert!(has_season_marker("EXAMPLE SHOW S3D3"));
        assert!(has_season_marker("FRIENDS_SEASON_1"));
        assert!(has_season_marker("BLACKADDER SERIES 2"));
        assert!(!has_season_marker("CHERNOBYL_D1"));
        assert!(!has_season_marker("FIREFLY_DISC_1"));
        assert!(!has_season_marker("EXPENDABLES_3"));
        assert!(!has_season_marker("SMILE"));
    }

    #[test]
    fn a_number_too_large_for_a_marker_is_not_one() {
        assert_eq!(parse_season("SHOW S99999999999"), None);
        assert_eq!(parse_disc_number("SHOW D99999999999"), None);
    }

    /// The volume label of each pinned log and recording, its cleaned form (spec 8.1 "Cleaning") and its form with its
    /// region and format tags kept (ruling H1), which is the cleaned form for a name without tags.
    const THIRTEEN: [(&str, &str, &str); 13] = [
        ("JOHN_WICK_UHD", "JOHN WICK", "JOHN WICK UHD"),
        ("JOHN_WICK", "JOHN WICK", "JOHN WICK"),
        ("KNOWING", "KNOWING", "KNOWING"),
        ("SMILE", "SMILE", "SMILE"),
        ("EXPENDABLES_3", "EXPENDABLES 3", "EXPENDABLES 3"),
        ("CHERNOBYL_D1", "CHERNOBYL", "CHERNOBYL"),
        ("CHERNOBYL_D2", "CHERNOBYL", "CHERNOBYL"),
        ("FIREFLY_D1", "FIREFLY", "FIREFLY"),
        ("FIREFLY_D2", "FIREFLY", "FIREFLY"),
        ("PANS_LABYRINTH", "PANS LABYRINTH", "PANS LABYRINTH"),
        ("EXAMPLE SHOW S3D3", "EXAMPLE SHOW", "EXAMPLE SHOW"),
        ("EXAMPLE_FILM", "EXAMPLE FILM", "EXAMPLE FILM"),
        ("DVD_VIDEO", "VIDEO", "DVD VIDEO"),
    ];

    #[test]
    fn the_thirteen_recorded_and_pinned_names_clean_to_these() {
        for (raw, cleaned, kept) in THIRTEEN {
            assert_eq!(clean(raw), cleaned, "{raw}");
            assert_eq!(tagged(raw), kept, "{raw} with its tags kept");
        }
    }

    #[test]
    fn the_pinned_logs_volume_labels_and_names_clean_as_listed() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/thediscdb");
        let logs = [
            ("movie/John Wick (2014)/4k-ultra-hd--blu-ray/disc01.txt", "JOHN_WICK_UHD", "JOHN_WICK_UHD", "JOHN WICK", "JOHN WICK"),
            ("movie/John Wick (2014)/4k-ultra-hd--blu-ray/disc02.txt", "JOHN_WICK", "JOHN_WICK", "JOHN WICK", "JOHN WICK"),
            ("movie/Knowing (2009)/2010-dvd/disc01.txt", "KNOWING", "KNOWING", "KNOWING", "KNOWING"),
            ("movie/Smile (2022)/2022-4k/disc01.txt", "SMILE", "Smile", "SMILE", "Smile"),
            (
                "movie/The Expendables 3 (2014)/the-expendables-3-film-collection/disc01.txt",
                "EXPENDABLES_3",
                "Expendables 3",
                "EXPENDABLES 3",
                "Expendables 3",
            ),
            ("series/Chernobyl (2019)/2020-4k-US/disc01.txt", "CHERNOBYL_D1", "Chernobyl Disc 1", "CHERNOBYL", "Chernobyl"),
            ("series/Chernobyl (2019)/2020-4k-US/disc02.txt", "CHERNOBYL_D2", "Chernobyl Disc 2", "CHERNOBYL", "Chernobyl"),
            ("series/Firefly (2002)/2003-dvd-the-complete-series/disc01.txt", "FIREFLY_D1", "FIREFLY_D1", "FIREFLY", "FIREFLY"),
            ("series/Firefly (2002)/2003-dvd-the-complete-series/disc02.txt", "FIREFLY_D2", "FIREFLY_D2", "FIREFLY", "FIREFLY"),
        ];
        for (relative, label, name, cleaned_label, cleaned_name) in logs {
            let text = std::fs::read_to_string(root.join(relative)).unwrap_or_else(|error| panic!("{relative}: {error}"));
            let scan = crate::robot::parse(&text);
            assert_eq!(scan.disc.get(&32).map(String::as_str), Some(label), "{relative}: CINFO 32");
            assert_eq!(scan.disc.get(&2).map(String::as_str), Some(name), "{relative}: CINFO 2");
            assert_eq!(clean(label), cleaned_label, "{relative}");
            assert_eq!(clean(name), cleaned_name, "{relative}");
            assert_eq!(
                THIRTEEN.iter().find(|(raw, _, _)| *raw == label).map(|(_, cleaned, _)| *cleaned),
                Some(cleaned_label),
                "{relative}"
            );
        }
    }

    #[test]
    fn the_bdmt_and_scan_names_clean_too() {
        assert_eq!(clean("Pan's Labyrinth"), "Pan's Labyrinth");
        assert_eq!(clean("Example Film 2"), "Example Film 2");
        assert_eq!(clean("Chernobyl Disc 1"), "Chernobyl");
        assert_eq!(clean("Expendables 3"), "Expendables 3");
    }

    #[test]
    fn underscores_become_spaces_and_repeated_spaces_collapse() {
        assert_eq!(clean("  EXAMPLE__SHOW   S3D3 "), "EXAMPLE SHOW");
        assert_eq!(clean("A__B"), "A B");
        assert_eq!(clean("PANS_LABYRINTH"), "PANS LABYRINTH");
        assert_eq!(clean(""), "");
    }

    #[test]
    fn disc_numbers_are_removed_in_every_spelling() {
        for raw in ["MOVIE DISC 1", "MOVIE_D1", "MOVIE_DISC_1", "MOVIE disc2", "MOVIE-D2", "MOVIE d02", "DISC 1 MOVIE"] {
            assert_eq!(clean(raw), "MOVIE", "{raw}");
        }
    }

    #[test]
    fn season_markers_are_removed_in_every_spelling() {
        for raw in [
            "SHOW SEASON 3",
            "SHOW_S3",
            "SHOW S03",
            "SHOW SERIES 2",
            "SHOW_S3D3",
            "SHOW S1 D2",
            "SHOW-S2",
            "SHOW season3",
            "SHOW_SEASON_1_DISC_2",
        ] {
            assert_eq!(clean(raw), "SHOW", "{raw}");
        }
    }

    #[test]
    fn every_region_and_format_tag_is_removed_as_a_whole_token_in_any_case() {
        let tags = [
            "UHD", "4K", "BD", "BD50", "BLURAY", "BLU-RAY", "BDROM", "DVD", "DVD9", "NTSC", "PAL", "US", "UK", "EU", "WW",
            "DOM", "INT", "R1", "R2", "R3", "R4", "R5", "R6", "RETAIL", "S3D", "3D",
        ];
        for tag in tags {
            assert_eq!(clean(&format!("NAME_{tag}")), "NAME", "{tag}");
            assert_eq!(clean(&format!("name {}", tag.to_lowercase())), "name", "{tag} lower-case");
            assert_eq!(clean(&format!("NAME ({tag})")), "NAME", "{tag} in brackets");
        }
        assert_eq!(clean("NAME [4k]"), "NAME");
        assert_eq!(clean("X-MEN-UHD"), "X-MEN");
        assert_eq!(clean("Smile_WW"), "Smile");
        // a tag token beside other words is removed, so a real word such as PAL is lost; alone, a region tag is the
        // name (OR6)
        assert_eq!(clean("THE UK FILES"), "THE FILES");
        assert_eq!(clean("MY_PAL_GUS"), "MY GUS");
        assert_eq!(clean("US"), "US");
    }

    #[test]
    fn a_tag_inside_a_word_stays() {
        assert_eq!(clean("PALADIN"), "PALADIN");
        assert_eq!(clean("THE USUAL SUSPECTS"), "THE USUAL SUSPECTS");
        assert_eq!(clean("DVDS"), "DVDS");
        assert_eq!(clean("UHDTV"), "UHDTV");
        assert_eq!(clean("Spider-Man"), "Spider-Man");
    }

    #[test]
    fn a_trailing_year_is_removed_but_not_a_leading_or_a_sole_one() {
        assert_eq!(clean("ALIEN 1979"), "ALIEN");
        assert_eq!(clean("ALIEN_(1979)"), "ALIEN");
        assert_eq!(clean("ALIEN 1979 UHD"), "ALIEN");
        assert_eq!(clean("2001 A SPACE ODYSSEY"), "2001 A SPACE ODYSSEY");
        assert_eq!(clean("1917"), "1917");
        assert_eq!(clean("ALIEN 1899"), "ALIEN 1899");
        assert_eq!(clean("ALIEN 2100"), "ALIEN 2100");
        // Spec 8.1's rule read literally: a title that ends in a year loses it; the owner ruled the year still goes
        // (OR6).
        assert_eq!(clean("BLADE_RUNNER_2049"), "BLADE RUNNER");
    }

    #[test]
    fn a_bare_number_that_is_not_a_tag_or_a_marker_stays() {
        assert_eq!(clean("EXPENDABLES_3"), "EXPENDABLES 3");
        assert_eq!(clean("OCEANS_11"), "OCEANS 11");
        assert_eq!(clean("Ocean's 8"), "Ocean's 8");
        assert_eq!(clean("TOY STORY 3 UHD"), "TOY STORY 3");
    }

    #[test]
    fn s3d_and_3d_are_format_tags_not_a_season_marker() {
        // OR6: `S3D` (stereoscopic 3D) is a format tag, so its pieces S, 3, D belong to no marker.
        assert_eq!(parse_season("HUGO_S3D"), None);
        assert_eq!(parse_disc_number("HUGO_S3D"), None);
        assert!(!has_season_marker("HUGO_S3D"));
        assert_eq!(clean("HUGO_S3D"), "HUGO");
        assert_eq!(clean("AVATAR 3D"), "AVATAR");
        assert_eq!(clean("HUGO-S3D"), "HUGO");
        assert_eq!(clean("HUGO (3D)"), "HUGO");
        assert_eq!(parse_disc_number("AVATAR 3D 2"), None, "the D of the 3D tag starts no marker, even beside a following number");
        // `S3D3` is not a tag: season 3, disc 3, as before.
        assert_eq!((parse_season("EXAMPLE SHOW S3D3"), parse_disc_number("EXAMPLE SHOW S3D3")), (Some(3), Some(3)));
        assert_eq!(clean("EXAMPLE SHOW S3D3"), "EXAMPLE SHOW");
    }

    #[test]
    fn a_separator_split_s3d_marker_is_read_as_the_3d_tag() {
        // OR6 reads `S3D` as the stereoscopic format tag wherever it stands, so `SHOW_S3D_1` has no season marker and no
        // disc number, and cleans to `SHOW 1`; `SHOW_S2D_1` is season 2, disc 1 (listed for the owner, G6).
        assert_eq!(parse_season("SHOW_S3D_1"), None);
        assert_eq!(parse_disc_number("SHOW_S3D_1"), None);
        assert_eq!(clean("SHOW_S3D_1"), "SHOW 1");
        assert_eq!((parse_season("SHOW_S2D_1"), parse_disc_number("SHOW_S2D_1")), (Some(2), Some(1)));
        assert_eq!(clean("SHOW_S2D_1"), "SHOW");
    }

    #[test]
    fn a_region_tag_left_alone_by_cleaning_is_the_name() {
        // OR6 and G8: a disc labelled US is the film Us, and so is one whose other tokens cleaning removes or leaves
        // without a letter (a format tag, a year, a disc number); a format tag alone is still a placeholder.
        assert_eq!(clean("US"), "US");
        assert_eq!(clean("us"), "us");
        assert_eq!(clean("(US)"), "US");
        assert_eq!(clean("UK"), "UK");
        assert_eq!(clean("US_UHD"), "US");
        assert_eq!(clean("US_2019"), "US");
        assert_eq!(clean("US_D1"), "US");
        assert_eq!(clean("Us (2019)"), "Us");
        assert!(!is_generic("US_UHD", &clean("US_UHD")));
        // G8a: a region tag after a kept piece is not the name, so a title of digits keeps it and stays generic.
        assert_eq!(clean("1917_US"), "1917");
        assert_eq!(clean("2012_UK"), "2012");
        assert_eq!(clean("24_S1_D1_US"), "24");
        assert!(is_generic("1917_US", &clean("1917_US")));
        // A region tag before a number is still the name, so these read as the film Us (G8a's residual, accepted by the
        // owner, H5).
        assert_eq!(clean("US 1917"), "US");
        assert_eq!(clean("US_300"), "US");
        // Two region tags name no film, and a format tag alone is a placeholder.
        assert_eq!(clean("US UK"), "");
        assert_eq!(clean("UHD"), "");
        assert_eq!(clean("BLU-RAY"), "");
        assert!(!is_generic("US", &clean("US")));
        assert!(is_generic("UHD", &clean("UHD")));
        // a region tag beside other words is still removed
        assert_eq!(clean("THE UK FILES"), "THE FILES");
    }

    #[test]
    fn the_name_with_its_tags_kept_loses_only_its_markers_and_its_trailing_year() {
        // H1: what cleaning keeps, with the region and format tags put back where they stood and no whole-label rule.
        assert_eq!(tagged("PIRANHA_3D"), "PIRANHA 3D");
        assert_eq!(tagged("The Last of Us"), "The Last of Us");
        assert_eq!(tagged("HUGO_S3D"), "HUGO S3D");
        assert_eq!(tagged("HUGO-S3D"), "HUGO-S3D");
        assert_eq!(tagged("X-MEN-UHD"), "X-MEN-UHD");
        assert_eq!(tagged("NAME (UHD)"), "NAME (UHD)");
        assert_eq!(tagged("THE UK FILES"), "THE UK FILES");
        // Markers go as cleaning removes them, and so does the year cleaning removes, even before a tag.
        assert_eq!(tagged("SHOW_S3D3_UHD"), "SHOW UHD");
        assert_eq!(tagged("MOVIE_D2_BLU-RAY"), "MOVIE BLU-RAY");
        assert_eq!(tagged("ALIEN_1979_UHD"), "ALIEN UHD");
        assert_eq!(tagged("PIRANHA_3D_2010"), "PIRANHA 3D");
        // No whole-label rule: a lone region tag stays beside what cleaning keeps.
        assert_eq!((clean("US_UHD"), tagged("US_UHD")), ("US".to_string(), "US UHD".to_string()));
        assert_eq!((clean("1917_US"), tagged("1917_US")), ("1917".to_string(), "1917 US".to_string()));
        assert_eq!(tagged("US"), "US");
        assert_eq!(tagged("UHD"), "UHD");
        // A name without tags is its cleaned form, also when a marker leaves an empty hyphen part (`D1-`, J6).
        assert_eq!((clean("SHOW D1- X"), tagged("SHOW D1- X")), ("SHOW X".to_string(), "SHOW X".to_string()));
        for raw in ["SMILE", "Pan's Labyrinth", "EXPENDABLES_3", "2001 A SPACE ODYSSEY", "", "SHOW D1- X"] {
            assert_eq!(tagged(raw), clean(raw), "{raw}");
        }
    }

    #[test]
    fn a_trailing_format_phrase_is_removed_with_its_sign_and_separator() {
        // PU-14 (F15): the phrase goes from the cleaned name and from the name with its tags kept.
        for raw in [
            "Example Film - Ultra HD Blu-ray™",
            "Example Film - Ultra HD™",
            "Example Film - Blu-ray™",
            "Example Film - 4K Ultra HD™",
            "Example Film – 4K Ultra HD Blu-ray™",
            "Example Film (Ultra HD™)",
            "Example Film [Blu-ray™]",
            "Example_Film_ULTRA_HD™",
            "Example Film Ultra-HD™",
            "Example Film UltraHD®",
            "Example Film | Blu-ray™",
            "Example Film \u{2014} DVD™",
            "Example Film - Blu-ray 3D™",
            "Example Film - Blu-ray Disc™",
            "Example Film : DVD®",
            "Example Film - Ultra HD ™",
            "Example Film - Blu-ray™ Disc 1",
            "Example Film - Blu-ray™ - Disc 1",
            "Example Film - Blu-ray™ - S1D1",
            "Example Film (2009) - Ultra HD™",
        ] {
            assert_eq!((clean(raw).as_str(), tagged(raw).as_str()), ("Example Film", "Example Film"), "{raw}");
        }
        // A separator written against the title's last word is that word's.
        assert_eq!(clean("Example Film: Blu-ray®"), "Example Film:");
        let name = disc_name(Some("Example Film - Ultra HD Blu-ray™"), None).unwrap();
        assert!(!name.has_tagged_form(), "one search, not two");
        // The season and the disc number are still read from the whole name.
        let name = disc_name(Some("Example Show Season 2 - Blu-ray™ - Disc 3"), None).unwrap();
        assert_eq!((name.cleaned.as_str(), name.season, name.disc), ("Example Show", Some(2), Some(3)));
    }

    #[test]
    fn a_bare_year_before_a_format_phrase_stays_in_the_name_with_its_tags() {
        // A title may end in a year. Cut to `Blade Runner` alone, the disc could take the other film's name.
        for (raw, cleaned, with_tags) in [
            ("Blade Runner 2049 - Ultra HD Blu-ray™", "Blade Runner", "Blade Runner 2049"),
            ("DEATH_RACE_2000 - Blu-ray™", "DEATH RACE", "DEATH RACE 2000"),
            ("US 2019 - Ultra HD™", "US", "US 2019"),
            ("Example Film (2009) - Ultra HD™", "Example Film", "Example Film"),
        ] {
            assert_eq!((clean(raw).as_str(), tagged(raw).as_str()), (cleaned, with_tags), "{raw}");
        }
        assert_eq!(tagged("BLADE_RUNNER_2049"), "BLADE RUNNER 2049");
    }

    #[test]
    fn a_format_phrase_leaves_the_title_before_it_alone() {
        assert_eq!(clean("Us - Ultra HD Blu-ray™"), "Us");
        assert_eq!(tagged("Us - Ultra HD Blu-ray™"), "Us");
        assert_eq!(tagged("The Story of Us - Ultra HD™"), "The Story of Us");
        for raw in ["PIRANHA 3D - Blu-ray™", "PIRANHA 3D Blu-ray™"] {
            assert_eq!((clean(raw).as_str(), tagged(raw).as_str()), ("PIRANHA", "PIRANHA 3D"), "{raw}");
        }
        assert_eq!(clean("Example Film (Unrated) - Ultra HD™"), "Example Film (Unrated)");
    }

    #[test]
    fn only_a_trailing_phrase_with_a_trademark_sign_counts() {
        for raw in [
            "EXAMPLE HD", "EXAMPLE ULTRA", "ULTRA HD EXAMPLE", "Example™", "Example® Film™", "Example Disc™",
            "Example Ultra HD", "Example - Ultra HD", "Example (Ultra HD)", "Step Up 3D™",
        ] {
            assert_eq!((clean(raw).as_str(), tagged(raw).as_str()), (raw, raw), "{raw}");
        }
        // Without a sign `Ultra HD` may be the title's own words, so the name with its tags keeps them.
        assert_eq!(tagged("Fireplace 4K Ultra HD"), "Fireplace 4K Ultra HD");
        // A phrase starts after the last separator: what stands before it may be the title's.
        let raw = "Example 4K - Ultra HD™";
        assert_eq!((clean(raw).as_str(), tagged(raw).as_str()), ("Example", "Example 4K"));
        // Plain tags keep the rule they had (ruling H1).
        assert_eq!((clean("EXAMPLE - UHD").as_str(), tagged("EXAMPLE - UHD").as_str()), ("EXAMPLE -", "EXAMPLE - UHD"));
        assert_eq!((clean("EXAMPLE - 3D").as_str(), tagged("EXAMPLE - 3D").as_str()), ("EXAMPLE -", "EXAMPLE - 3D"));
        // A separator with no phrase stays.
        assert_eq!(clean("Example Show - Season 1 Disc 2"), "Example Show -");
    }

    #[test]
    fn a_name_that_is_only_a_format_phrase_is_generic() {
        for raw in ["Ultra HD Blu-ray™", "Blu-ray™", "ULTRA_HD™", "4K Ultra HD®", "Blu-ray Disc™"] {
            assert_eq!(clean(raw), "", "{raw}");
            assert!(is_generic(raw, &clean(raw)), "{raw}");
        }
        // A title of digits has no letter (spec 8.1), so it is not searched, with a phrase as without one.
        for raw in ["1917", "1917 - Ultra HD Blu-ray™"] {
            assert_eq!(clean(raw), "1917", "{raw}");
            assert!(is_generic(raw, &clean(raw)), "{raw}");
        }
    }

    #[test]
    fn a_generic_name_with_a_format_phrase_is_still_generic() {
        // Else a disc named `UNTITLED - Blu-ray™` would be searched for a film named Untitled.
        for name in GENERIC_NAMES {
            for raw in [format!("{name} - Blu-ray™"), format!("{name}_ULTRA_HD™")] {
                assert!(is_generic(&raw, &clean(&raw)), "{raw}");
            }
        }
        assert!(!is_generic("KNOWING - Blu-ray™", &clean("KNOWING - Blu-ray™")));
    }

    #[test]
    fn the_generic_names_are_spec_8_1s_list() {
        assert_eq!(
            GENERIC_NAMES,
            ["DVD_VIDEO", "DISC_1", "LOGICAL_VOLUME_ID", "VOLUME_SET_ID", "BLURAY", "BDROM", "UNTITLED", "UNDEFINED"]
        );
    }

    #[test]
    fn every_generic_name_is_generic_whatever_its_case_or_separator() {
        for name in GENERIC_NAMES {
            for raw in [name.to_string(), name.to_lowercase(), name.replace('_', " "), format!(" {name} ")] {
                assert!(is_generic(&raw, &clean(&raw)), "{raw:?}");
            }
        }
    }

    #[test]
    fn a_name_with_no_letters_or_nothing_left_after_cleaning_is_generic() {
        for raw in ["12345", "2012", "DISC_2", "BLU-RAY", "UHD 4K", "S3D3", "   ", ""] {
            assert!(is_generic(raw, &clean(raw)), "{raw:?}");
        }
        assert!(is_generic("KNOWING", ""));
        assert!(!is_generic("US", &clean("US")), "the film Us is searched (OR6)");
    }

    #[test]
    fn dvd_video_is_generic_by_its_raw_name_though_it_cleans_to_video() {
        assert_eq!(clean("DVD_VIDEO"), "VIDEO");
        assert!(is_generic("DVD_VIDEO", "VIDEO"));
        assert!(!is_generic("VIDEO", "VIDEO"));
    }

    #[test]
    fn the_twelve_named_discs_are_not_generic() {
        for (raw, cleaned, _) in THIRTEEN.iter().filter(|(raw, _, _)| *raw != "DVD_VIDEO") {
            assert!(!is_generic(raw, cleaned), "{raw}");
        }
        assert!(!is_generic("Pan's Labyrinth", &clean("Pan's Labyrinth")));
        assert!(!is_generic("Example Film 2", &clean("Example Film 2")));
    }

    fn movie_result(id: i64, title: &str, original: &str) -> TmdbSearchResult {
        TmdbSearchResult {
            media_type: "movie".to_string(),
            id,
            title: Some(title.to_string()),
            name: None,
            original_title: Some(original.to_string()),
            original_name: None,
            release_date: Some("2006-10-11".to_string()),
            first_air_date: None,
        }
    }

    fn tv_result(id: i64, name: &str, original: &str) -> TmdbSearchResult {
        TmdbSearchResult {
            media_type: "tv".to_string(),
            id,
            title: None,
            name: Some(name.to_string()),
            original_title: None,
            original_name: Some(original.to_string()),
            release_date: None,
            first_air_date: Some("2005-03-24".to_string()),
        }
    }

    #[test]
    fn has_tagged_form_holds_only_when_the_folded_forms_differ() {
        let tagged = disc_name(Some("PIRANHA_3D"), None).unwrap();
        assert_ne!(tagged.tagged, tagged.cleaned);
        assert!(tagged.has_tagged_form());
        let plain = disc_name(Some("Casablanca"), None).unwrap();
        assert!(!plain.has_tagged_form());
        let mut punctuation = disc_name(Some("Piranha"), None).unwrap();
        punctuation.cleaned = "Piranha (US)".to_string();
        punctuation.tagged = "Piranha US".to_string();
        assert!(!punctuation.has_tagged_form());
    }

    /// `without_marks` of a disc named `raw`: its last form, the shortest, and whether a part mark went.
    fn short(raw: &str) -> Option<(String, bool)> {
        let left = without_marks(&disc_name(Some(raw), None).unwrap())?;
        Some((left.forms.last().unwrap().clone(), left.part))
    }

    /// The forms of a disc named `raw` without its marks, in the order they are compared.
    fn forms(raw: &str) -> Vec<String> {
        without_marks(&disc_name(Some(raw), None).unwrap()).map(|left| left.forms).unwrap_or_default()
    }

    #[test]
    fn the_forms_that_keep_a_tag_or_a_year_come_first() {
        // Ruling H1: a tag or a year may be the title's own, so the name that keeps it is compared first.
        assert_eq!(forms("Example 3D (Unrated)"), ["Example 3D", "Example"]);
        assert_eq!(forms("The Last of Us (Extended)"), ["The Last of Us", "The Last of"]);
        assert_eq!(forms("EXAMPLE_FILM_2049_PART_1"), ["EXAMPLE FILM 2049", "EXAMPLE FILM"]);
        assert_eq!(forms("Example Film (EXT.) PT. 1"), ["Example Film"]);
        // The tag after the marks hides them from the form that keeps it.
        assert_eq!(forms("Example Film (Extended) UHD"), ["Example Film"]);
    }

    #[test]
    fn a_part_mark_and_a_bracketed_edition_mark_at_the_end_are_dropped_together() {
        for raw in [
            "Example Film (EXT.) PT. 1",
            "Example Film (EXT.) - PT. 2",
            "Example Film [Extended Edition] (Part 1)",
            "Example Film (Extended) Part Two UHD",
        ] {
            assert_eq!(short(raw), Some(("Example Film".to_string(), true)), "{raw}");
        }
        assert_eq!(short("THE EXAMPLE SAGA: FIRST (EXT.) PT. 1"), Some(("THE EXAMPLE SAGA: FIRST".to_string(), true)));
    }

    #[test]
    fn a_part_mark_at_the_end_is_dropped_in_each_of_its_spellings() {
        for mark in ["PT. 1", "PT 1", "PT1", "PT.1", "PART 12", "part1", "Part One", "PART TEN", "Part II", "(Part 1)", "[Pt. 2]"] {
            assert_eq!(short(&format!("Example Film {mark}")), Some(("Example Film".to_string(), true)), "{mark}");
            assert_eq!(short(&format!("Example Film - {mark}")), Some(("Example Film".to_string(), true)), "- {mark}");
        }
        assert_eq!(short("EXAMPLE_FILM_PART_1"), Some(("EXAMPLE FILM".to_string(), true)));
        assert_eq!(short("Example Show Season 6 Part 1 Disc 2"), Some(("Example Show".to_string(), true)));
    }

    #[test]
    fn an_edition_mark_is_dropped_only_in_brackets() {
        for mark in [
            "EXT.", "Extended", "Extended Cut", "Unrated", "Unrated Cut", "Uncut", "Theatrical", "Theatrical Cut",
            "Remastered", "Restored Version", "Director's Cut", "Director’s Cut", "Special Edition", "Final Cut",
            "Extended Director's Cut",
        ] {
            assert_eq!(short(&format!("Example Film ({mark})")), Some(("Example Film".to_string(), false)), "{mark}");
            assert_eq!(short(&format!("Example Film [{mark}]")), Some(("Example Film".to_string(), false)), "[{mark}]");
            assert_eq!(short(&format!("Example Film {mark}")), None, "{mark} without brackets");
        }
    }

    #[test]
    fn a_name_without_such_a_mark_at_its_end_has_no_shorter_form() {
        for raw in [
            "Example Film",
            "Example Film 2",
            "Example Film (Live Action)",
            "Example Film (Cut)",
            "Example Film (Special)",
            "Example Film ()",
            "Example Film (Extended",
            "Example Film Extended)",
            "Example Film (Extended) Bonus",
            "Part One: Example Film",
            "Example Film Part",
            "Example Film Part 123",
            "Example Film Partii",
            "Example Counterpart 2",
            "Example Film Volume 1",
            "Example Film Part 1&2",
            "Example Film Part 1-2",
        ] {
            assert_eq!(short(raw), None, "{raw}");
        }
    }

    #[test]
    fn a_name_of_marks_alone_or_of_a_placeholder_and_marks_has_no_shorter_form() {
        for raw in ["Part 2", "PT. 1", "(EXT.) PT. 1", "(Extended)", "1917 Part 2", "Untitled (Extended)", "- Part 1", "DVD_VIDEO_PART_1"] {
            assert_eq!(short(raw), None, "{raw}");
        }
    }

    #[test]
    fn a_year_the_marks_hid_goes_as_cleaning_removes_it() {
        assert_eq!(short("Example Film (1959) Part 1"), Some(("Example Film".to_string(), true)));
        assert_eq!(short("EXAMPLE_FILM_1959_PART_2"), Some(("EXAMPLE FILM".to_string(), true)));
    }

    #[test]
    fn a_part_before_the_edition_mark_stays_the_titles() {
        assert_eq!(short("Example Film Part 1 (Extended)"), Some(("Example Film Part 1".to_string(), false)));
    }

    #[test]
    fn a_result_named_as_a_part_of_the_shorter_name_is_told_from_one_that_is_not() {
        for title in [
            "Example Film: Part III",
            "Example Film Part 2",
            "Example Film Part VI: The Return",
            "Example Film, Pt. 2",
            "Example Film Part Deux",
            "Example Film Pt.2",
            "Example Film Part2: The Return",
            "Example Film-Part 2",
            "Example Film – Part Two",
        ] {
            assert!(names_a_part(&movie_result(1, title, title), "EXAMPLE FILM"), "{title}");
            assert!(names_a_part(&movie_result(1, "Anders", title), "EXAMPLE FILM"), "{title} as the original title");
            assert!(names_a_part(&tv_result(1, title, title), "EXAMPLE FILM"), "{title} as a show");
        }
        for title in [
            "Example Film",
            "Example Film 2",
            "Example Film Party",
            "Example Film: Part",
            "Example Filming Part 2",
            "Another Example Film Part 2",
        ] {
            assert!(!names_a_part(&movie_result(1, title, title), "EXAMPLE FILM"), "{title}");
        }
        // A hyphen inside the name is no word of its own on either side.
        for title in ["Exa-Man Part 2", "Exa-Man-Part 2", "Exa Man Part 2"] {
            assert!(names_a_part(&movie_result(1, title, title), "Exa-Man"), "{title}");
        }
    }

    #[test]
    fn fold_name_case_folds_and_removes_punctuation() {
        assert_eq!(fold_name("Pan's Labyrinth"), "pans labyrinth");
        assert_eq!(fold_name("PANS LABYRINTH"), "pans labyrinth");
        assert_eq!(fold_name("John Wick: Chapter 2"), "john wick chapter 2");
        assert_eq!(fold_name("  The   Office! "), "the office");
        assert_eq!(fold_name("The\tOffice\n"), "the office");
        assert_eq!(fold_name("El laberinto del fauno"), "el laberinto del fauno");
        assert_eq!(fold_name("Spider-Man"), "spiderman");
        assert_eq!(fold_name("!!!"), "");
    }

    #[test]
    fn fold_name_lower_cases_beyond_ascii_and_keeps_accents() {
        assert_eq!(fold_name("ÉCOLE"), "école");
        assert_eq!(fold_name("Amélie"), "amélie");
        assert_ne!(fold_name("AMELIE"), fold_name("Amélie"));
    }

    #[test]
    fn a_result_is_plausible_by_its_title_or_its_original_title() {
        let result = movie_result(1417, "Pan's Labyrinth", "El laberinto del fauno");
        assert!(plausible(&result, "PANS LABYRINTH"));
        assert!(plausible(&result, "Pan's Labyrinth"));
        assert!(plausible(&result, "EL LABERINTO DEL FAUNO"));
    }

    #[test]
    fn a_tv_result_is_plausible_by_its_name_or_original_name() {
        let result = tv_result(2316, "The Office", "The Office");
        assert!(plausible(&result, "THE OFFICE"));
        let renamed = tv_result(9, "Le Bureau", "The Office");
        assert!(plausible(&renamed, "THE OFFICE"));
    }

    #[test]
    fn a_near_miss_is_not_plausible() {
        let result = movie_result(1417, "Pan's Labyrinth", "El laberinto del fauno");
        assert!(!plausible(&result, "PANS LABYRINTH 2"));
        assert!(!plausible(&result, "LABYRINTH"));
        assert!(!plausible(&tv_result(2316, "The Office", "The Office"), "THE OFFICE US"));
    }

    #[test]
    fn an_empty_cleaned_name_makes_nothing_plausible() {
        let untitled = TmdbSearchResult { title: None, original_title: None, ..movie_result(1, "", "") };
        assert!(!plausible(&untitled, ""));
        assert!(!plausible(&movie_result(2, "", ""), ""));
        assert!(!plausible(&movie_result(3, "!!!", "!!!"), "!!!"));
    }

    #[test]
    fn the_thirteen_names_give_this_evidence() {
        // (raw, cleaned, tagged (H1), season, disc, generic, season marker)
        let expected: [(&str, &str, &str, Option<u32>, Option<u32>, bool, bool); 13] = [
            ("JOHN_WICK_UHD", "JOHN WICK", "JOHN WICK UHD", None, None, false, false),
            ("JOHN_WICK", "JOHN WICK", "JOHN WICK", None, None, false, false),
            ("KNOWING", "KNOWING", "KNOWING", None, None, false, false),
            ("SMILE", "SMILE", "SMILE", None, None, false, false),
            ("EXPENDABLES_3", "EXPENDABLES 3", "EXPENDABLES 3", None, None, false, false),
            ("CHERNOBYL_D1", "CHERNOBYL", "CHERNOBYL", None, Some(1), false, false),
            ("CHERNOBYL_D2", "CHERNOBYL", "CHERNOBYL", None, Some(2), false, false),
            ("FIREFLY_D1", "FIREFLY", "FIREFLY", None, Some(1), false, false),
            ("FIREFLY_D2", "FIREFLY", "FIREFLY", None, Some(2), false, false),
            ("PANS_LABYRINTH", "PANS LABYRINTH", "PANS LABYRINTH", None, None, false, false),
            ("EXAMPLE SHOW S3D3", "EXAMPLE SHOW", "EXAMPLE SHOW", Some(3), Some(3), false, true),
            ("EXAMPLE_FILM", "EXAMPLE FILM", "EXAMPLE FILM", None, None, false, false),
            ("DVD_VIDEO", "VIDEO", "DVD VIDEO", None, None, true, false),
        ];
        for (raw, cleaned, kept, season, disc, generic, season_marker) in expected {
            assert_eq!(
                disc_name(None, Some(raw)),
                Some(DiscName {
                    raw: raw.to_string(),
                    source: NameSource::VolumeLabel,
                    season,
                    disc,
                    cleaned: cleaned.to_string(),
                    tagged: kept.to_string(),
                    generic,
                    season_marker,
                }),
                "{raw}"
            );
        }
    }

    #[test]
    fn the_bdmt_name_wins_over_the_volume_label() {
        assert_eq!(
            disc_name(Some("Pan's Labyrinth"), Some("PANS_LABYRINTH")),
            Some(DiscName {
                raw: "Pan's Labyrinth".to_string(),
                source: NameSource::Bdmt,
                season: None,
                disc: None,
                cleaned: "Pan's Labyrinth".to_string(),
                tagged: "Pan's Labyrinth".to_string(),
                generic: false,
                season_marker: false,
            })
        );
    }

    #[test]
    fn a_blank_name_falls_back_and_two_blank_names_give_none() {
        let label = disc_name(Some("   "), Some("PANS_LABYRINTH")).unwrap();
        assert_eq!((label.source, label.raw.as_str(), label.cleaned.as_str()), (NameSource::VolumeLabel, "PANS_LABYRINTH", "PANS LABYRINTH"));
        let bdmt = disc_name(Some("Pan's Labyrinth"), None).unwrap();
        assert_eq!(bdmt.source, NameSource::Bdmt);
        assert_eq!(disc_name(None, None), None);
        assert_eq!(disc_name(Some(""), Some("   ")), None);
    }

    #[test]
    fn the_name_is_trimmed_before_it_is_read() {
        let name = disc_name(None, Some("  CHERNOBYL_D1 ")).unwrap();
        assert_eq!((name.raw.as_str(), name.cleaned.as_str(), name.disc), ("CHERNOBYL_D1", "CHERNOBYL", Some(1)));
    }

    #[test]
    fn name_source_spellings_round_trip() {
        assert_eq!(NameSource::ALL, [NameSource::Bdmt, NameSource::VolumeLabel]);
        for (source, text) in [(NameSource::Bdmt, "bdmt"), (NameSource::VolumeLabel, "volume_label")] {
            assert_eq!(source.as_str(), text);
            assert_eq!(serde_json::to_string(&source).unwrap(), format!("\"{text}\""));
            assert_eq!(serde_json::from_str::<NameSource>(&format!("\"{text}\"")).unwrap(), source);
            assert_eq!(text.parse::<NameSource>(), Ok(source));
        }
        assert_eq!(
            "VolumeLabel".parse::<NameSource>(),
            Err("'VolumeLabel' is not a name source (bdmt or volume_label)".to_string())
        );
    }

    #[test]
    fn a_disc_name_serialises_with_its_fields_in_order() {
        let name = disc_name(None, Some("EXAMPLE SHOW S3D3")).unwrap();
        let text = serde_json::to_string(&name).unwrap();
        assert_eq!(
            text,
            r#"{"raw":"EXAMPLE SHOW S3D3","source":"volume_label","season":3,"disc":3,"cleaned":"EXAMPLE SHOW","tagged":"EXAMPLE SHOW","generic":false,"season_marker":true}"#
        );
        assert_eq!(serde_json::from_str::<DiscName>(&text).unwrap(), name);
    }
}
