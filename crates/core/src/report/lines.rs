//! The text files of a job, cleaned for the problem report (PU-11): MakeMKV's output, lazymkv's own sentences, and the
//! small files of the other tools. The rules here name what may pass; everything else is cut or dropped (PR-R1).
//! Every function takes text of any shape, a half-written file included, and none of them fails on it.

use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::{json, Map, Value};
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

use super::Cuts;
use crate::audio::pass::stream_hashes;
use crate::disc::bdmt_name;
use crate::ffmpeg_log::mark_and_text;
use crate::naming::is_hiding_mark;
use crate::recording::files::PacketsFile;
use crate::recording::universal_lines;
use crate::robot::split_fields;
use crate::toolver::release_number;

/// What stands in a cleaned text where something was taken out (PU-11).
pub const CUT: &str = "[cut]";

/// Stands for a private name that was cut before the other rules ran, until `sentence` ends. No text uses this
/// character: Unicode leaves it to private use.
const HELD: &str = "\u{E000}";

/// The start of the engine's message about a step that panicked; the panic's own text follows it.
const PANICKED: &str = "the step panicked: ";

/// How many lines `last_lines` keeps.
const LAST_LINES: usize = 20;

/// What stands for bytes that were not UTF-8, in the place of a letter.
const LOST: char = char::REPLACEMENT_CHARACTER;

/// The two characters that part a path.
const SLASHES: [char; 2] = ['/', '\\'];

/// The quotes that open a piece, each with the one that closes it.
const QUOTES: [(char, char); 11] = [
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
    ('“', '”'),
    ('‘', '’'),
    ('„', '“'),
    ('‚', '‘'),
    ('«', '»'),
    ('»', '«'),
    ('”', '”'),
    ('「', '」'),
];

/// The brackets that open, each with the one that closes it.
const BRACKETS: [(char, char); 4] = [('(', ')'), ('[', ']'), ('{', '}'), ('<', '>')];

/// The attributes of the disc, of a title and of a stream whose values may pass, by MakeMKV's numbers for them (PR-R1):
/// those that the recorded scans have. All that lazymkv reads (`disc::disc`, `robot::scan_json`) are among them. 23, a
/// date and a time, is not.
pub(super) const DISC_CODES: &[u32] = &[1, 2, 28, 29, 30, 31, 32, 33, 49];
pub(super) const TITLE_CODES: &[u32] = &[2, 8, 9, 10, 11, 16, 24, 25, 26, 27, 28, 29, 30, 31, 33, 49];
pub(super) const STREAM_CODES: &[u32] = &[
    1, 2, 3, 4, 5, 6, 7, 13, 14, 17, 18, 19, 20, 21, 22, 28, 29, 30, 31, 33, 34, 38, 39, 40, 41, 42,
];

/// A pattern of this module.
fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("the report's patterns are valid")
}

/// `MSG:1005`'s banner, such as `MakeMKV v2.0.0 win(x64-release)` (PR-R5).
static BANNER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9 .()-]+$"));
/// `MSG:2003`'s error text, such as `Scsi error - MEDIUM ERROR:L-EC UNCORRECTABLE ERROR`, `OS error -
/// STATUS_DEVICE_DATA_ERROR` or `Posix error - Input/output error` (PR-R5; the texts of spec 9.4 and 10.2).
static READ_ERROR: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z0-9 :_,().+/-]+$"));
/// A number (PR-R5).
static NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[0-9]+$"));
/// What MakeMKV says of a title: numbers with commas, `H:MM:SS`, or a file name of the disc such as `00800.mpls` or
/// `00800.mpls(1)` (PR-R5).
static TITLE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^(?: [0-9]+(?:,[0-9]+)* | [0-9]+:[0-9]{2}:[0-9]{2} | [0-9]+\.(?i:mpls|m2ts|ssif|clpi)(?:\([0-9]+\))?
        | (?:VIDEO_TS|VTS_[0-9]{2}_[0-9])\.(?:IFO|BUP|VOB) )$",
    )
});
/// The numbers of a title's segments (attribute 26), such as `1-3,(10,11)`; MakeMKV ends a long list with `...`.
static SEGMENTS: LazyLock<Regex> = LazyLock::new(|| {
    let part = r"\(?[0-9]+(?:-[0-9]+)?\)?";
    pattern(&format!(r"^{part}(?:,{part})*,?(?:\.\.\.)?$"))
});
/// A size, a rate or a shape of a picture: `25.9 GB`, `1.5 Mb/s`, `1920x1080`, `16:9`, `23.976 (24000/1001)`.
static MEASURE: LazyLock<Regex> = LazyLock::new(|| {
    let number = r"[0-9]+(?:\.[0-9]+)?";
    pattern(&format!(r"^{number}(?:[x:]{number}| [KMGT]?B| [KMG]?b/s| \([0-9]+/[0-9]+\))?$"))
});
/// The code of a language.
static LANGUAGE: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z]{3}$"));
/// A letter of a script that is written without spaces between words, or of Korean, which joins its particles to a
/// name. `ー` belongs to two such scripts, and Unicode gives it to neither; the last two are accents of Japanese.
static NO_SPACES: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^[\p{Han}\p{Hiragana}\p{Katakana}\p{Bopomofo}\p{Thai}\p{Lao}\p{Khmer}\p{Myanmar}\p{Tibetan}
        \p{Hangul}ー\x{3099}\x{309A}]",
    )
});
/// Two letters of one Korean syllable that stands in its parts: a vowel after a first consonant, or a last consonant
/// after a vowel.
static ONE_SYLLABLE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"^(?:[\x{1100}-\x{115F}][\x{1160}-\x{11A7}]|[\x{1160}-\x{11A7}][\x{11A8}-\x{11FF}])$")
});
/// What MakeMKV says of a track it changed: `H:MM:SS`, or a phrase (PR-R5).
static TRACK: LazyLock<Regex> = LazyLock::new(|| pattern(r"^(?:[0-9]+:[0-9]{2}:[0-9]{2}|[A-Za-z0-9 #,().+/-]+)$"));

/// A path on the disc, at the start of a text: capitals, digits, `_` and `.`, and the small letters of a Blu-ray's own
/// file types. No part starts with a `.`, so none leads out of the disc's folder.
static DISC_PATH: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^/(?:BDMV|VIDEO_TS|CERTIFICATE|AACS)
        (?: /[A-Z0-9_] (?: [A-Z0-9_.]*\.(?:m2ts|mpls|clpi|bdmv|bdjo|ssif|jar) | [A-Z0-9_.]* ) )+",
    )
});
/// A codec's name in Matroska, at the start of a text, such as `V_MPEG4/ISO/AVC`.
static CODEC: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[VAS]_[A-Z0-9_]+(?:/[A-Z0-9_]+)+"));
/// A web address at the start of a text, up to a character that no address holds.
static WEB: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^(?i:https?)://[^\s"'`<>\\]*"#));

/// What Windows adds to an error, at the end of a line: the one piece after a path that stays.
static OS_ERROR: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s*\(os error [0-9]{1,5}\)\.?\s*$"));

/// How the tag starts that a library's folder and file names carry after a title (`{tmdb-1}`, `{edition-Extended}`).
static TAG: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)\{(?:tmdb|edition)-"));

/// The addresses: one of the web, of e-mail or like `user@machine`; then an IPv6 address (with `::` or of eight
/// groups), a network card's address (six pairs), and an IPv4 address with or without a port. Two patterns, since one
/// for all would read the rest of a long word again after each short address in it.
static ADDRESSES: LazyLock<[Regex; 2]> = LazyLock::new(|| {
    [
        pattern(
            r#"(?x) (?i:https?://|www\.)\S*[^\s.,;:!?)\]}'"]
            | [^\s@<>()\[\]{}"'`,;:=|]+@[^\s@<>()\[\]{}"'`,;=|]+"#,
        ),
        pattern(
            r"(?x) \b{start-half} (?: (?: (?:[[:xdigit:]]{1,4}:){1,7} | :) (?: :[[:xdigit:]]{1,4}){1,7}
                    (?: (?:\.[0-9]{1,3}){3} )?
                | (?:[[:xdigit:]]{1,4}:){1,7}: | (?:[[:xdigit:]]{1,4}:){7}[[:xdigit:]]{1,4}
                | [[:xdigit:]]{2} (?: [:-][[:xdigit:]]{2}){5} ) (?:%[0-9A-Za-z]+)? \b{end-half}
            | [0-9]{1,3}(?:\.[0-9]{1,3}){3}(?::[0-9]+)?",
        ),
    ]
});
/// An e-mail address in a name of the disc. Its host ends in a dot and two or more letters: MakeMKV writes
/// `Main10@L5.1` and `Main@L4.1@High`, which `ADDRESSES` would take for `user@machine`.
static MAIL: LazyLock<Regex> = LazyLock::new(|| pattern(r#"[^\s@]@[^\s@<>()\[\]{}"'`,;:=|]*\.\p{L}{2,}"#));
/// A date, with the time of day after it if there is one (PR-R7). The number before a year is no zero, so Windows'
/// `10.0.26100` is no date.
static DATE: LazyLock<Regex> = LazyLock::new(|| {
    let month = r"(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.?";
    pattern(&format!(
        r"(?ix) (?: [0-9]{{4}}[-/.][0-9]{{1,2}}[-/.][0-9]{{1,2}}
            | [0-9]{{1,2}}[-/.](?:[0-3]?[1-9]|[1-3]0)[-/.][0-9]{{4}}
            | [0-9]{{1,2}}\ {month}\ [0-9]{{4}} | (?-u:\b){month}\ [0-9]{{1,2}},?\ [0-9]{{4}} )
        (?: (?: t | _ | - | ,?\ (?:at\ )? ) [0-9]{{1,2}}[:-][0-9]{{2}} (?: [:-][0-9]{{2}}(?:[.,][0-9]+)? )?
            (?: \ ?[ap]m(?-u:\b) )? (?: \ ?(?:z|utc|gmt)(?-u:\b) | \ ?[+-][0-9]{{2}}:?[0-9]{{2}} )? )?"
    ))
});

/// A line of mkvmerge's that says how a run went, in both of the ways it writes one (`--gui-mode` or not).
static MKVMERGE: LazyLock<Regex> = LazyLock::new(|| {
    pattern(r"(?x)^(?: (?:\#GUI\#(?:error|warning)|Error:|Warning:)\ .* | (?:\#GUI\#progress|Progress:)\ [0-9]+% )$")
});

/// The parts of FFmpeg that wrote a line, each with its address, such as `[in#0/matroska,webm @ 0x77] `. Windows
/// writes an address without `0x`.
static PARTS: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"^(?:\[[A-Za-z0-9_#:,./+-]+ @ (?:0x)?[0-9A-Fa-f]+\] )*$"));
/// What FFmpeg says at the end of a copy of a track that it read or wrote (FM-R16): numbers, and the kind of the track.
static COUNT: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^\ *(?:Input|Output)\ stream\ \#0:[0-9]+\ \((?:video|audio|subtitle|data|attachment)\):
        \ [0-9]+\ packets\ (?:read|muxed)\ \([0-9]+\ bytes\);\ *$",
    )
});

/// A number of a packet, as ffprobe writes it.
static PACKET_NUMBER: LazyLock<Regex> = LazyLock::new(|| pattern(r"^-?[0-9]{1,15}(?:\.[0-9]{1,15})?$"));
/// One line of `lookup-status.txt`: the lookup and how it ended, an HTTP status or `unparsed`.
static STATUS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?x)^(?: dischash | discid | search | search-tagged | search-entry | season-[0-9]{1,5}
            | tmdb(?:-replaced)?\ (?:movie|tv)/[0-9]{1,10} )\ (?:[0-9]{3}|unparsed)$",
    )
});

/// MakeMKV's robot-mode output, line by line (PR-R5). The disc's own lines (`CINFO`, `TINFO`, `SINFO`, `TCOUNT`) pass
/// in the shape that `robot::parse` reads; a value that holds a path, that belongs to no attribute of the lists, or
/// that has not the shape of its attribute is cut. A message is written anew from its fixed text. A drive keeps its
/// numbers and no text. Progress lines are dropped, and so is every other line, which counts as unknown.
pub fn makemkv(text: &str, cuts: &mut Cuts) -> String {
    let mut out = String::with_capacity(text.len());
    for line in universal_lines(text) {
        let line = line.trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }
        let (kind, rest) = line.split_once(':').unwrap_or((line, ""));
        let clean = match kind {
            "PRGV" | "PRGC" | "PRGT" => continue,
            "CINFO" | "TINFO" | "SINFO" => disc_value(kind, rest, cuts),
            "TCOUNT" => NUMBER.is_match(rest).then(|| rest.to_string()),
            "MSG" => message(rest, cuts),
            "DRV" => drive(rest),
            _ => None,
        };
        match clean {
            Some(clean) => {
                for piece in [kind, ":", &clean, "\n"] {
                    out.push_str(piece);
                }
            }
            None => count_cut(line, cuts),
        }
    }
    out
}

/// Counts what is taken out: as a path when it holds a path or an address, else as unknown. It changes nothing of what
/// is cut.
pub(super) fn count_cut(text: &str, cuts: &mut Cuts) {
    if holds_path(text, true) || holds_address(text) {
        cuts.paths += 1;
    } else {
        cuts.unknown += 1;
    }
}

/// A field as MakeMKV writes a text: in quotes, with a `\` before a `"` and a `\`.
fn quoted(field: &str) -> String {
    format!("\"{}\"", field.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Whether raw fields hold a path that `split_fields` took the backslashes out of. Only fields that are not as MakeMKV
/// writes them can: `written` is how it would write what was read. `relative` is as in `next_path`.
fn hides_path(raw: &str, written: &str, relative: bool) -> bool {
    raw != written && holds_path(&raw.replace("\\\"", "\""), relative)
}

/// The rest of a line about the disc: the numbers that `kind` has, the last but one of them the attribute's, and one
/// quoted value, else None. A value that holds a path or an e-mail address is cut, but not for slashes inside a name,
/// such as `V/H/S`. So is one of an attribute that no list has, and one that has not the shape of its attribute.
fn disc_value(kind: &str, rest: &str, cuts: &mut Cuts) -> Option<String> {
    let (numbers, codes) = match kind {
        "CINFO" => (2, DISC_CODES),
        "TINFO" => (3, TITLE_CODES),
        _ => (4, STREAM_CODES),
    };
    let fields = split_fields(rest);
    let (value, before) = fields.split_last()?;
    if before.len() != numbers || !before.iter().all(|field| NUMBER.is_match(field)) {
        return None;
    }
    let code = before[numbers - 2].parse().ok().filter(|code| codes.contains(code));
    let head = before.join(",");
    let raw = rest.strip_prefix(&head)?.strip_prefix(',')?;
    if raw.len() < 2 || !raw.starts_with('"') || !raw.ends_with('"') {
        return None;
    }
    let mut written = quoted(value);
    if holds_path_or_mail(value) || hides_path(raw, &written, false) {
        cuts.paths += 1;
        written = quoted(CUT);
    } else if !code.is_some_and(|code| has_its_shape(kind, code, value)) {
        // Not `count_cut`: here slashes inside a name are no path, and a path was looked for above.
        if holds_address(value) {
            cuts.paths += 1;
        } else {
            cuts.unknown += 1;
        }
        written = quoted(CUT);
    }
    Some(format!("{head},{written}"))
}

/// Whether the value of a known attribute has the shape that the attribute asks for. An empty one has: MakeMKV writes
/// one where it has nothing to say. An attribute with a text, such as a name, asks for none.
fn has_its_shape(kind: &str, code: u32, value: &str) -> bool {
    let shape = match (kind, code) {
        ("CINFO", 33) | ("TINFO", 8 | 11 | 24 | 25 | 33) | ("SINFO", 14 | 17 | 18 | 22 | 33) => &NUMBER,
        ("TINFO", 9 | 16) => &TITLE,
        ("TINFO", 26) => &SEGMENTS,
        ("TINFO", 10) | ("SINFO", 13 | 19 | 20 | 21) => &MEASURE,
        ("CINFO" | "TINFO", 28) | ("SINFO", 3 | 28) => &LANGUAGE,
        _ => return true,
    };
    value.is_empty() || shape.is_match(value)
}

/// The rest of a drive's line: its four numbers and three empty texts, else None.
fn drive(rest: &str) -> Option<String> {
    let fields = split_fields(rest);
    let numbers = fields.get(..4)?;
    numbers.iter().all(|field| NUMBER.is_match(field)).then(|| format!("{},\"\",\"\",\"\"", numbers.join(",")))
}

/// The rest of a message's line, written anew from its fixed text (PR-R5), or None when its first three fields are not
/// numbers. A format that holds a path or an address is cut whole. When the line is not what MakeMKV writes for these
/// fields, the parameters are cut too, since `split_fields` changed a text: `C:\Users` reads as `C:Users`, which looks
/// like a phrase, and words between a closing quote and the next comma stand in the text before them. None also when no
/// quote ends the line: MakeMKV writes nothing after the last text.
fn message(rest: &str, cuts: &mut Cuts) -> Option<String> {
    let fields = split_fields(rest);
    let [code, flags, count, filled_in, after @ ..] = fields.as_slice() else {
        return None;
    };
    if ![code, flags, count].iter().all(|field| NUMBER.is_match(field)) || !rest.ends_with('"') {
        return None;
    }
    let number: u32 = code.parse().ok()?;
    let head = format!("{code},{flags},{count}");
    let written = fields[3..].iter().fold(head.clone(), |line, field| line + "," + &quoted(field));
    let as_written = rest == written;
    let (format, params) = match after.split_first() {
        Some((format, params)) if as_written && is_fixed_text(format) => (format.as_str(), params),
        Some((format, params)) => {
            if is_fixed_text(format) && !hides_path(rest, &written, true) {
                cuts.unknown += 1;
            } else {
                cuts.paths += 1;
            }
            (CUT, params)
        }
        None => {
            count_cut(filled_in, cuts);
            (CUT, after)
        }
    };
    let mut kept = Vec::with_capacity(params.len());
    for (i, param) in params.iter().enumerate() {
        if as_written && passes(number, i + 1, param) {
            kept.push(param.as_str());
        } else {
            count_cut(param, cuts);
            kept.push(CUT);
        }
    }
    let texts = [filled(format, &kept)].into_iter().chain([format.to_string()]);
    let texts = texts.chain(kept.iter().map(|param| param.to_string()));
    Some(texts.fold(head, |line, text| line + "," + &quoted(&text)))
}

/// Whether parameter `number` (from 1) of the message `code` passes: the table names it, and it has the shape the table
/// asks for (PR-R5). A phrase passes only without a path and an address. The table names every parameter that a rule of
/// lazymkv reads.
fn passes(code: u32, number: usize, param: &str) -> bool {
    let is_phrase = |shape: &Regex| shape.is_match(param) && !holds_path(param, true) && !holds_address(param);
    match (code, number) {
        (1005, 1) => BANNER.is_match(param),
        (2003, 1) => is_phrase(&READ_ERROR),
        (2003, 2) => DISC_PATH.find(param).is_some_and(|path| path.end() == param.len()),
        (2003, 3) | (5004 | 5005 | 5036 | 5037, _) => NUMBER.is_match(param),
        (3025 | 3028 | 3307 | 3308 | 3309, _) => TITLE.is_match(param),
        (4007 | 4008 | 4047, _) => is_phrase(&TRACK),
        _ => false,
    }
}

/// `format` with each `%1`, `%2` and so on replaced by its parameter. A number without a parameter stays.
fn filled(format: &str, params: &[&str]) -> String {
    let mut out = String::with_capacity(format.len());
    let mut rest = format;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let digits = rest.bytes().take(2).take_while(u8::is_ascii_digit).count();
        let found = (1..=digits).rev().find_map(|length| {
            let number: usize = rest[..length].parse().ok()?;
            Some((length, *params.get(number.checked_sub(1)?)?))
        });
        match found {
            Some((length, param)) => {
                out.push_str(param);
                rest = &rest[length..];
            }
            None => out.push('%'),
        }
    }
    out.push_str(rest);
    out
}

/// Whether a message's format holds no path and no address but MakeMKV's own (PR-R5).
fn is_fixed_text(format: &str) -> bool {
    let rest = ADDRESSES[0].replace_all(format, |found: &Captures| {
        let address = &found[0];
        if is_makemkvs(address) { String::new() } else { address.to_string() }
    });
    !holds_path(&rest, true) && !holds_address(&rest)
}

/// Whether a text holds an address.
pub(super) fn holds_address(text: &str) -> bool {
    ADDRESSES.iter().any(|shape| shape.is_match(text))
}

/// Whether a name of the disc holds a path or an e-mail address (PR-R3).
pub(super) fn holds_path_or_mail(name: &str) -> bool {
    holds_path(name, false) || MAIL.is_match(name)
}

/// Whether an address is one of `makemkv.com`.
fn is_makemkvs(address: &str) -> bool {
    let bare = address.split_once("://").map_or(address, |(_, bare)| bare).to_ascii_lowercase();
    let host = bare.split(['/', ':', '?', '#']).next().unwrap_or_default();
    (host == "makemkv.com" || host.ends_with(".makemkv.com")) && !bare.contains(['@', '\\'])
}

/// A sentence of lazymkv or a line of a tool, without what could be private (PR-R6). In this order it cuts each path,
/// to the end of its line; each piece in quotes; each address and each date; and each of `private`, as a whole phrase,
/// ignoring case. The caller puts the names of this PC in `private`, and TMDb's titles as TMDb writes them and as
/// `naming::sanitise` does.
///
/// A name that itself holds a quote, a slash, an address or a date is cut first, since the other rules would take only
/// a part of it. A folder is not: cut first, it would take the start from the path that goes on after it, and the rest
/// of the path would stay. A name without a letter or a digit is not looked for. A name is cut also where one or more
/// U+FFFD stand for a letter of it outside ASCII, as in a text that was not UTF-8.
///
/// A panic's text goes from its first quote to the end of the whole message: Rust quotes the text that it could not
/// cut, such as a line of a subtitle (PR-R8), and does not mark the quotes inside it.
pub fn sentence(text: &str, private: &[String], cuts: &mut Cuts) -> String {
    let (first, last): (Vec<&String>, Vec<&String>) = private.iter().partition(|name| {
        !is_folder(name.trim())
            && (name.contains(|c| SLASHES.contains(&c) || is_quote(c)) || holds_address(name) || DATE.is_match(name))
    });
    let text = without_names(text, &first, HELD).0;
    // A name that was cut already can have held the first quote.
    let quoted = text.find(PANICKED).and_then(|at| {
        let from = at + PANICKED.len();
        text[from..].find(|c| is_quote(c) || HELD.contains(c)).map(|quote| from + quote)
    });
    let text = match quoted {
        Some(quote) => {
            count_cut(&text[quote..], cuts);
            format!("{}{CUT}", &text[..quote])
        }
        None => text,
    };
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive(['\n', '\r']) {
        let body = line.trim_end_matches(['\n', '\r']);
        out.push_str(&without_paths(body, cuts));
        out.push_str(&line[body.len()..]);
    }
    let out = without_pieces(&out, cuts);
    let out = ADDRESSES.iter().fold(out, |out, shape| without_matches(shape, &out, &mut cuts.paths));
    let out = without_matches(&DATE, &out, &mut cuts.unknown);
    let (out, names) = without_names(&out, &last, CUT);
    cuts.names += names + out.matches(HELD).count() as u32;
    out.replace(HELD, CUT)
}

/// Whether a private name is a path from its first character on, or ends as a folder does. A title such as `AC/DC` or
/// `V/H/S` is none.
fn is_folder(name: &str) -> bool {
    name.ends_with(SLASHES) || next_path(name, 0, false) == Some(0)
}

/// Whether `c` is a quote of any kind.
fn is_quote(c: char) -> bool {
    QUOTES.iter().any(|&(open, close)| c == open || c == close)
}

/// Whether the character at `at` is an apostrophe inside a word, as in `can't`: no quote.
fn is_apostrophe(text: &str, at: usize) -> bool {
    let mut from = text[at..].chars();
    matches!(from.next(), Some('\'' | '’'))
        && from.next().is_some_and(char::is_alphanumeric)
        && text[..at].ends_with(char::is_alphanumeric)
}

/// Whether a text holds a path or a web address. `relative` is as in `next_path`.
pub(super) fn holds_path(text: &str, relative: bool) -> bool {
    text.contains("://") || text.split(['\n', '\r']).any(|line| next_path(line, 0, relative).is_some())
}

/// Where the next path of a line starts, from `from` on. A path is a drive letter with `:\` or `:/`, a word that starts
/// with `/`, or with `~` and has a `/`, a `/` right after a `:`, or anything with a `\`; it starts where its word does.
/// With `relative`, as a sentence needs it, a `/` with another one after it is a path too, wherever the two stand
/// (`films/Zq/x`, `Zqnas//x`); a name of the disc can hold that (`V/H/S`, `.hack//SIGN`). A path on the disc, a codec's
/// name and a web address are none.
fn next_path(line: &str, from: usize, relative: bool) -> Option<usize> {
    let (mut from, mut at) = (from, from);
    while let Some(found) = line[at..].find(SLASHES) {
        let slash = at + found;
        let word = word_start(line, from, slash);
        if let Some(end) = harmless_end(&line[word..]).map(|end| word + end).filter(|end| *end > slash) {
            (from, at) = (end, end);
            continue;
        }
        let drive = line[from..slash].strip_suffix(':');
        if let Some(head) = drive.filter(|head| head.ends_with(|c: char| c.is_ascii_alphabetic())) {
            let letter = head.len() - 1;
            let alone = !head[..letter].ends_with(char::is_alphanumeric);
            return Some(if alone { from + letter } else { word });
        }
        let before = line[word..slash].trim_start_matches(is_hiding_mark);
        let after = &line[slash + 1..];
        let first_part = after.find(SLASHES).map(|end| &after[..end]).filter(|_| relative);
        // MakeMKV writes `<b>` and `</b>` around the headings among a disc's values.
        let closes_bold = line[..slash].ends_with('<') && after.starts_with("b>");
        // After a private name that was cut already, a path goes on.
        let starts_a_word =
            before.is_empty() || before.starts_with('~') || before.ends_with(':') || before.ends_with(HELD);
        let is_path = line[slash..].starts_with('\\')
            || first_part.is_some_and(|part| !part.starts_with(char::is_whitespace) && !part.contains(['<', '>']))
            || (starts_a_word && !closes_bold && names_a_part(after));
        if is_path {
            return Some(word);
        }
        at = slash + 1;
    }
    None
}

/// Whether the text after a slash starts with a part of a path: with no white space, quote or closing bracket.
fn names_a_part(after: &str) -> bool {
    let closes = |c: char| is_quote(c) || BRACKETS.iter().any(|&(_, close)| c == close);
    after.chars().next().is_some_and(|c| !c.is_whitespace() && !closes(c))
}

/// Where the word that holds the slash at `slash` starts, not before `from`.
fn word_start(line: &str, from: usize, slash: usize) -> usize {
    let ends_a_word = |at: usize, c: char| {
        c.is_whitespace()
            || matches!(c, ',' | ';' | '=' | '|' | '>')
            || BRACKETS.iter().any(|&(open, _)| c == open)
            || (is_quote(c) && !is_apostrophe(line, at))
    };
    let mut before = line[from..slash].char_indices().rev().map(|(at, c)| (from + at, c));
    before.find(|&(at, c)| ends_a_word(at, c)).map_or(from, |(at, c)| at + c.len_utf8())
}

/// Where a path on the disc, a codec's name or a web address at the start of `word` ends; None when there is none, or
/// when the first two go on with something else.
fn harmless_end(word: &str) -> Option<usize> {
    if let Some(web) = WEB.find(word) {
        return Some(web.end());
    }
    let end = DISC_PATH.find(word).or_else(|| CODEC.find(word))?.end();
    let mut after = word[end..].chars();
    let ends = match after.next() {
        None => true,
        Some('.') => after.next().is_none_or(char::is_whitespace),
        Some(c) => c.is_whitespace() || matches!(c, ',' | ';' | ':' | ')' | ']' | '}' | '>') || is_quote(c),
    };
    ends.then_some(end)
}

/// Where the last words of a line start that a cut to its end leaves: `(os error <n>)`, else the line's end.
fn kept_end(line: &str) -> usize {
    OS_ERROR.find(line).map_or(line.len(), |found| found.start())
}

/// A line without its paths. A path goes to the end of the line, since nothing says where it ends: names of folders and
/// films hold spaces, brackets and quotes. Only a bracket or a quote right before it does: then it ends at the last one
/// on the line that closes that. A line that keeps the start of a folder's tag is cut whole, since the words before the
/// tag are a title and its year.
fn without_paths(line: &str, cuts: &mut Cuts) -> String {
    let end = kept_end(line);
    let mut out = String::with_capacity(line.len());
    let (mut from, mut paths) = (0, 0);
    let mut tags = TAG.find_iter(line).map(|tag| tag.start()).peekable();
    loop {
        let start = next_path(&line[..end], from, true);
        while tags.next_if(|tag| *tag < from).is_some() {}
        if tags.peek().is_some_and(|tag| *tag < start.unwrap_or(end)) {
            cuts.paths += 1;
            return format!("{CUT}{}", &line[end..]);
        }
        let Some(start) = start else { break };
        out.push_str(&line[from..start]);
        out.push_str(CUT);
        paths += 1;
        let before = line[..start].chars().next_back();
        let partner = QUOTES.iter().chain(&BRACKETS).find(|(open, _)| before == Some(*open));
        from = partner.map_or(end, |&(_, close)| {
            let mut closing = line[start..end].rmatch_indices(close).map(|(at, _)| start + at);
            closing.find(|at| !is_apostrophe(line, *at)).unwrap_or(end)
        });
    }
    cuts.paths += paths;
    out.push_str(&line[from..]);
    out
}

/// A text without its pieces in quotes, the quotes included. An opening quote that nothing closes takes the rest of its
/// line. An empty piece stays.
fn without_pieces(text: &str, cuts: &mut Cuts) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut from, mut at) = (0, 0);
    while let Some((found, open)) = text[at..].char_indices().find(|&(_, c)| is_opening(c)) {
        let start = at + found;
        let inside = start + open.len_utf8();
        at = inside;
        if open == '\'' && text[..start].ends_with(|c: char| c.is_alphanumeric() || matches!(c, ')' | ']' | '}')) {
            continue;
        }
        let (end, next) = match closing_quote(text, start, open) {
            Some((end, close)) => (end, end + close.len_utf8()),
            None if opens(text, start, open) => {
                let line = text[start..].split(['\n', '\r']).next().unwrap_or_default();
                let end = inside.max(start + kept_end(line));
                (end, end)
            }
            None => continue,
        };
        at = next;
        let piece = &text[inside..end];
        if piece.is_empty() {
            continue;
        }
        out.push_str(&text[from..start]);
        if piece == HELD {
            out.push_str(HELD);
        } else {
            out.push_str(CUT);
            if piece != CUT {
                count_cut(piece, cuts);
            }
        }
        from = next;
    }
    out.push_str(&text[from..]);
    out
}

/// Whether `c` is a quote that opens a piece. Some of them close a piece of another kind.
fn is_opening(c: char) -> bool {
    QUOTES.iter().any(|&(open, _)| c == open)
}

/// The quote that closes the piece opened at `start`: the last one on the line before another piece opens, so a piece
/// that holds a quote or an apostrophe goes whole. When the line has none, the first one on a later line, if no other
/// piece opens before it. A quote of the closing kind that starts a word opens a piece too, when it is one that can:
/// the `»` of `»b«` does not close a `«`.
fn closing_quote(text: &str, start: usize, open: char) -> Option<(usize, char)> {
    let close = QUOTES.iter().find(|quotes| quotes.0 == open)?.1;
    let mut found = None;
    let mut same_line = true;
    let inside = start + open.len_utf8();
    for (at, c) in text[inside..].char_indices().map(|(at, c)| (inside + at, c)) {
        if c == '\n' || c == '\r' {
            if found.is_some() {
                break;
            }
            same_line = false;
        } else if (c != open && c != close) || is_apostrophe(text, at) {
            continue;
        } else if (c == open && opens(text, at, open)) || (c != open && is_opening(c) && starts_a_piece(text, at)) {
            if found.is_some() || !same_line {
                break;
            }
        } else if c == close {
            found = Some((at, close));
            if !same_line {
                break;
            }
        }
    }
    found
}

/// Whether the quote at `at` looks like one that opens a piece. `”`, `»` and the plain ones close pieces too.
fn opens(text: &str, at: usize, quote: char) -> bool {
    matches!(quote, '“' | '‘' | '„' | '‚' | '«' | '「') || starts_a_piece(text, at)
}

/// Whether something follows the quote at `at`, and the quote does not end a word.
fn starts_a_piece(text: &str, at: usize) -> bool {
    let Some(after) = text[at..].chars().nth(1).filter(|c| !c.is_whitespace()) else {
        return false;
    };
    match text[..at].chars().next_back() {
        None => true,
        Some(c) if c.is_alphanumeric() || matches!(c, ')' | ']' | '}' | '>') => false,
        Some('.' | '!' | '?' | '%' | '*' | '…') => after.is_alphanumeric(),
        Some(_) => true,
    }
}

/// A text with every match of `shape` cut, each one counted.
fn without_matches(shape: &Regex, text: &str, count: &mut u32) -> String {
    let cut = shape.replace_all(text, |_: &Captures| {
        *count += 1;
        CUT
    });
    cut.into_owned()
}

/// A text with `mark` for each of `names` that stands there as a whole phrase, and how many there were. Of two that
/// start at one place the longer one is taken.
fn without_names(text: &str, names: &[&String], mark: &str) -> (String, u32) {
    let phrase = |name: String| folded(name.trim()).into_iter().map(|(_, c)| c).collect::<Vec<char>>();
    let lost = |c: char| if c.is_ascii() { c } else { LOST };
    let spellings = |name: &&String| [name.to_string(), name.nfc().map(lost).collect(), name.nfd().map(lost).collect()];
    let mut names: Vec<Vec<char>> = names.iter().flat_map(spellings).map(phrase).collect();
    names.sort();
    names.dedup();
    names.retain(|name| name.iter().any(|c| c.is_alphanumeric()));
    if names.is_empty() {
        return (text.to_string(), 0);
    }
    names.sort_by_key(|name| std::cmp::Reverse(name.len()));
    let read = folded(text);
    let mut out = String::with_capacity(text.len());
    let (mut from, mut at, mut count) = (0, 0, 0);
    while at < read.len() {
        if text[read[at].0..].starts_with(CUT) {
            at += CUT.len();
        } else if let Some(name) = names.iter().find(|name| stands_at(&read, at, name)) {
            out.push_str(&text[from..read[at].0]);
            out.push_str(mark);
            count += 1;
            at += name.len();
            from = read.get(at).map_or(text.len(), |(byte, _)| *byte);
        } else {
            at += 1;
        }
    }
    out.push_str(&text[from..]);
    (out, count)
}

/// A text for comparing names: each character with the byte where it stands. Small letters, an accent apart from its
/// letter and the accents of a letter in one order, `ss` for `ß`, one small sigma, one kind of apostrophe, one space
/// for any white space, one U+FFFD for any number of them, and nothing invisible. A test holds it equal to the last
/// look's own way (PR-R2): a name that only that one knows costs a whole part of the report.
fn folded(text: &str) -> Vec<(usize, char)> {
    let mut apart: Vec<(usize, char)> = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        apart.extend(std::iter::once(c).nfkd().map(|c| (at, c)));
    }
    // Only the accents change places, and the bytes stay in order.
    for accents in apart.chunk_by_mut(|(_, a), (_, b)| is_accent(*a) && is_accent(*b)) {
        let mut order: Vec<char> = accents.iter().map(|&(_, c)| c).collect();
        order.sort_by_key(|&c| canonical_combining_class(c));
        accents.iter_mut().zip(order).for_each(|(accent, c)| accent.1 = c);
    }
    let mut out: Vec<(usize, char)> = Vec::with_capacity(apart.len());
    for (at, c) in apart {
        if c.is_whitespace() || c == LOST {
            let one = if c == LOST { LOST } else { ' ' };
            if out.last().is_none_or(|(_, last)| *last != one) {
                out.push((at, one));
            }
        } else if !is_unseen(c) {
            for c in c.to_lowercase() {
                match c {
                    '‘' | '’' | 'ʼ' => out.push((at, '\'')),
                    'ß' => out.extend([(at, 's'), (at, 's')]),
                    'ς' => out.push((at, 'σ')),
                    _ => out.push((at, c)),
                }
            }
        }
    }
    out
}

/// Whether `c` is an accent that Unicode gives a place among those of one letter.
fn is_accent(c: char) -> bool {
    canonical_combining_class(c) != 0
}

/// Whether `c` shows nothing and could part a name: a control character, or a mark that only changes how its
/// neighbours look.
fn is_unseen(c: char) -> bool {
    c.is_control()
        || is_hiding_mark(c)
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}')
        || matches!(c, '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}')
}

/// Whether `c` belongs to a script that is written without spaces between words, or to Korean.
fn has_no_spaces(c: char) -> bool {
    !c.is_ascii() && NO_SPACES.is_match(c.encode_utf8(&mut [0; 4]))
}

/// Whether `name` stands at `at` of a folded text as a whole phrase: no word of the text goes on over its ends. Next to
/// a letter of a script without spaces nothing says where a word ends, so there none goes on; but a syllable of Korean
/// does.
fn stands_at(read: &[(usize, char)], at: usize, name: &[char]) -> bool {
    let end = at + name.len();
    let goes_on_over = |i: usize| {
        let (Some(before), Some(after)) = (i.checked_sub(1).and_then(|i| read.get(i)), read.get(i)) else {
            return false;
        };
        let in_a_word = |c: char| c.is_alphanumeric() && !has_no_spaces(c);
        let in_a_syllable = || ONE_SYLLABLE.is_match(&String::from_iter([before.1, after.1]));
        before.0 == after.0 || (in_a_word(before.1) && in_a_word(after.1)) || in_a_syllable()
    };
    read.get(at..end).is_some_and(|found| found.iter().map(|(_, c)| c).eq(name))
        && !goes_on_over(at)
        && !goes_on_over(end)
}

/// A tool's name and release from the first line of its version text: `mkvmerge v96.0`, `ffprobe 9.0.2` or `ffmpeg
/// 9.0.2`. The rest of the text holds paths of the build. None for another program, and for a build without a release
/// number (`toolver::release_number`).
pub fn version(text: &str) -> Option<String> {
    let mut words = text.trim_start_matches('\u{feff}').split(['\n', '\r']).next()?.split_whitespace();
    let program = words.next()?;
    let (sign, word) = match program {
        "mkvmerge" => ("v", words.next()?.strip_prefix('v')?),
        "ffprobe" | "ffmpeg" if words.next() == Some("version") => ("", words.next()?),
        _ => return None,
    };
    release_number(word)?;
    let release = word.strip_prefix('n').unwrap_or(word).split(['-', '+', '~']).next()?;
    Some(format!("{program} {sign}{release}"))
}

/// The lines of `lookup-status.txt` that have its shape: a lookup's key and how it ended. TMDb's kind and number of the
/// film or show pass in them (question 3 of the plan).
pub fn lookup_status(text: &str) -> String {
    universal_lines(text).into_iter().filter(|line| STATUS.is_match(line)).flat_map(|line| [line, "\n"]).collect()
}

/// The audio streams' hashes of `streamhash.txt`, one line `<k>,a,MD5=<32 hex digits>` each, by ascending k. It reads
/// both of FFmpeg's formats as the audio pass does (`audio::pass::parse_streamhash`) and always writes the older one.
pub fn streamhash(text: &str) -> String {
    stream_hashes(text).into_iter().map(|(k, md5)| format!("{k},a,MD5={md5}\n")).collect()
}

/// A `bdmt` file written anew with the one name that `disc::bdmt_name` reads from it (PR-R3). None when it has no name.
/// None also when the name holds a path or an e-mail address, as `makemkv` finds one in a disc's value: then the file
/// stays out of the report whole. Nothing is counted here, so the caller has to say that the file was left out.
pub fn bdmt(text: &str) -> Option<String> {
    let name = bdmt_name(text).filter(|name| !holds_path_or_mail(name))?;
    let mut escaped = String::with_capacity(name.len());
    for c in name.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '\t' | '\n' | '\r' => escaped.push_str(&format!("&#{};", u32::from(c))),
            _ => escaped.push(c),
        }
    }
    Some(format!("<disclib xmlns:di=\"urn:BDA:bdmv;discinfo\"><di:name>{escaped}</di:name></disclib>\n"))
}

/// Of the last 20 lines of mkvmerge's output its errors, warnings and progress, through `sentence` (PR-R6). mkvmerge
/// works on the subtitles too, so a line of any other shape could hold one of theirs (PR-R8): it counts as unknown.
pub fn last_lines(text: &str, private: &[String], cuts: &mut Cuts) -> String {
    let lines = universal_lines(text);
    let last = &lines[lines.len().saturating_sub(LAST_LINES)..];
    let (known, other): (Vec<&str>, Vec<&str>) = last.iter().partition(|line| MKVMERGE.is_match(line));
    other.iter().filter(|line| !line.is_empty()).for_each(|line| count_cut(line, cuts));
    sentence(&known.into_iter().flat_map(|line| [line, "\n"]).collect::<String>(), private, cuts)
}

/// What FFmpeg wrote of a copy to standard error, by the form of each line (PR-R6): the last 20 errors and warnings,
/// each with its text through `sentence`, and behind them the counts of FM-R16, which hold numbers only. The last 20
/// lines of the whole record can be FFmpeg's report alone. Its info and verbose lines name the files and the tracks, so
/// they stay out without being counted; a line of any other form, or with a letter that could not be read, counts as
/// unknown. Def: FM-15. Use: FM-15.
pub fn copy_lines(text: &str, private: &[String], cuts: &mut Cuts) -> String {
    let (mut wrong, mut counts) = (Vec::new(), String::new());
    for line in universal_lines(text).into_iter().filter(|line| !line.is_empty()) {
        // Stands for bytes that were no UTF-8 (`full::cleaned`).
        if line.contains(char::REPLACEMENT_CHARACTER) {
            count_cut(line, cuts);
            continue;
        }
        let (mark, said) = mark_and_text(line);
        // The parts that wrote the line and its mark. They are taken apart from the text, since `sentence` would read
        // the slash of a part such as `in#0/matroska` as the start of a path.
        let head = &line[..line.len() - said.len()];
        let parts = mark.map(|mark| &head[..head.len() - mark.len() - "[] ".len()]);
        match mark.filter(|_| parts.is_some_and(|parts| PARTS.is_match(parts))) {
            Some("error" | "warning" | "fatal" | "panic") => wrong.push((head, said)),
            Some("verbose") if COUNT.is_match(said) => counts.extend([line, "\n"]),
            Some("info" | "verbose") => {}
            _ => count_cut(line, cuts),
        }
    }
    let mut out = String::new();
    for (head, said) in &wrong[wrong.len().saturating_sub(LAST_LINES)..] {
        out.extend([head, sentence(said, private, cuts).as_str(), "\n"]);
    }
    out + &counts
}

/// The packets of `sub-<n>.packets.json` as numbers, one packet a line: its time, its length and its size, with one
/// space between them and `-` for a missing one (PR-R8). It takes both shapes of `PacketsFile`. A packet with anything
/// but a number in one of the three is not written, and no other field is. None when the file does not read.
pub fn packets(json: &str) -> Option<String> {
    let file: PacketsFile = serde_json::from_str(json.trim_start_matches('\u{feff}')).ok()?;
    let mut out = String::new();
    for packet in file.packets() {
        let fields = [&packet.pts_time, &packet.duration_time, &packet.size];
        if let Some(numbers) = fields.into_iter().map(packet_number).collect::<Option<Vec<String>>>() {
            out.push_str(&numbers.join(" "));
            out.push('\n');
        }
    }
    Some(out)
}

/// One field of a packet as `packets` writes it, or None when it is no number.
fn packet_number(value: &Option<Value>) -> Option<String> {
    let text = match value {
        None => return Some("-".to_string()),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(_) => return None,
    };
    PACKET_NUMBER.is_match(&text).then_some(text)
}

/// The JSON of a packets file from the text that `packets` wrote, for `PacketsFile` and `align::load_packets`. Empty
/// lines are ignored. The error names the first line that is not three numbers, and not what it holds.
pub fn packets_back(text: &str) -> Result<String, String> {
    let mut packets = Vec::new();
    for (i, line) in universal_lines(text).into_iter().enumerate().filter(|(_, line)| !line.is_empty()) {
        let fields: Vec<&str> = line.split(' ').collect();
        if fields.len() != 3 || !fields.iter().all(|field| *field == "-" || PACKET_NUMBER.is_match(field)) {
            return Err(format!("Line {} of the packets is not three numbers.", i + 1));
        }
        let named = ["pts_time", "duration_time", "size"].into_iter().zip(fields).filter(|(_, field)| *field != "-");
        packets.push(named.map(|(name, field)| (name.to_string(), Value::from(field))).collect::<Map<_, _>>());
    }
    Ok(json!({ "packets": packets }).to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::audio::pass::parse_streamhash;
    use crate::disc::{bdmt_name, disc, equal_titles, TitleSource};
    use crate::recording::files::SubsIndexEntry;
    use crate::reconcile::removed_streams;
    use crate::robot::lines::{Call, LineEvent, LineReader, RunSummary};
    use crate::robot::parse;
    use crate::subtitle::align::load_packets;
    use crate::verify::{read_errors, subtitle_events_of, PacketsFile as ReadPackets, VerifyReport};

    /// `sentence` with these private names, and what it counted.
    fn cleaned(text: &str, private: &[&str]) -> (String, Cuts) {
        let private: Vec<String> = private.iter().map(|name| name.to_string()).collect();
        let mut cuts = Cuts::default();
        (sentence(text, &private, &mut cuts), cuts)
    }

    /// `makemkv` of one text, and what it counted.
    fn robot(text: &str) -> (String, Cuts) {
        let mut cuts = Cuts::default();
        (makemkv(text, &mut cuts), cuts)
    }

    fn corpus() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus")
    }

    /// Every text of MakeMKV's output under `dir`, by its path.
    fn makemkv_texts(dir: &Path) -> Vec<(PathBuf, String)> {
        let mut texts = Vec::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                texts.extend(makemkv_texts(&path));
            } else if path.extension().is_some_and(|extension| extension == "txt") {
                let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
                if text.lines().any(|line| line.starts_with("MSG:")) {
                    texts.push((path, text));
                }
            }
        }
        texts
    }

    /// Every text of MakeMKV's output that the public repository has. `corpus/owner` is the clone of a private one.
    fn public_texts() -> Vec<(PathBuf, String)> {
        ["scenarios", "thediscdb"].iter().flat_map(|folder| makemkv_texts(&corpus().join(folder))).collect()
    }

    /// What `LineReader` says of a text: its events but the progress, and its summary but the drives.
    fn heard(call: &Call, text: &str) -> (Vec<LineEvent>, RunSummary) {
        let mut reader = LineReader::new(call.clone());
        let mut events: Vec<LineEvent> = text.lines().flat_map(|line| reader.feed(line)).collect();
        events.retain(|event| !matches!(event, LineEvent::Progress { .. }));
        (events, RunSummary { drives: Vec::new(), ..reader.finish() })
    }

    /// Every call a text could come from: a scan, a copy, and a rip of each title that it adds.
    fn calls(text: &str) -> Vec<Call> {
        let mut calls = vec![Call::Scan, Call::Backup];
        for message in parse(text).messages {
            let source = match (message.code, message.params.first()) {
                (3307 | 3308, Some(name)) => TitleSource::File { name: name.clone() },
                (3028, Some(number)) => TitleSource::DvdTitle { number: number.parse().unwrap() },
                _ => continue,
            };
            calls.extend((0..3).map(|index| Call::Rip { index, source: source.clone() }));
        }
        calls
    }

    #[test]
    fn a_cleaned_scan_reads_as_the_same_disc() {
        let john_wick = "thediscdb/movie/John Wick (2014)/4k-ultra-hd--blu-ray/disc01.txt";
        for name in ["scenarios/movie-direct/scan.txt", john_wick] {
            let text = String::from_utf8_lossy(&std::fs::read(corpus().join(name)).unwrap()).into_owned();
            let before = disc(&parse(&text)).unwrap();
            assert!(!before.titles.is_empty(), "{name}");
            assert_eq!(disc(&parse(&robot(&text).0)).unwrap(), before, "{name}");
        }
        let texts = public_texts();
        assert!(texts.len() > 60, "{}", texts.len());
        for (path, text) in texts {
            assert_eq!(disc(&parse(&robot(&text).0)), disc(&parse(&text)), "{}", path.display());
        }
    }

    #[test]
    fn every_reader_of_a_rip_gives_the_same_answer_after_cleaning() {
        let texts = makemkv_texts(&corpus().join("scenarios"));
        assert!(texts.len() > 50, "{}", texts.len());
        for (path, text) in texts {
            let (clean, _) = robot(&text);
            for call in calls(&text) {
                assert_eq!(heard(&call, &clean), heard(&call, &text), "{} {call:?}", path.display());
            }
            assert_eq!(read_errors(&clean), read_errors(&text), "{}", path.display());
            assert_eq!(removed_streams(&clean), removed_streams(&text), "{}", path.display());
            assert_eq!(equal_titles(&parse(&clean)), equal_titles(&parse(&text)), "{}", path.display());
        }
    }

    #[test]
    fn a_removed_track_and_a_read_error_read_the_same_after_cleaning() {
        // The corpus has neither shape: MakeMKV's texts are those of spec 9.4 and `reconcile`'s tests.
        let removed = "Forced subtitles track #2 turned out to be empty and was removed from output file";
        let text = format!(
            "MSG:4047,16,3,\"AV sync issue in stream 2 at 0:00:00 : {removed}\",\"AV sync issue in stream %1 at %2 : \
             %3\",\"2\",\"0:00:00\",\"{removed}\"\n\
             MSG:2003,0,3,\"Error 'OS error - STATUS_DEVICE_DATA_ERROR' occurred while reading 'BD-RE Zqdrive 1.00 \
             Zqserial' at offset '1048576'\",\"Error '%1' occurred while reading '%2' at offset '%3'\",\"OS error - \
             STATUS_DEVICE_DATA_ERROR\",\"BD-RE Zqdrive 1.00 Zqserial\",\"1048576\"\n\
             MSG:2003,0,3,\"x\",\"Error '%1' occurred while reading '%2' at offset '%3'\",\"Scsi error - MEDIUM \
             ERROR:L-EC UNCORRECTABLE ERROR\",\"/BDMV/STREAM/00001.m2ts\",\"6144\"\n"
        );
        let (clean, cuts) = robot(&text);
        assert_eq!(removed_streams(&clean), std::collections::BTreeSet::from([2]));
        assert_eq!(heard(&Call::Scan, &clean).1.removed, heard(&Call::Scan, &text).1.removed);
        assert_eq!(read_errors(&clean), read_errors(&text));
        assert!(!clean.contains("Zq"), "{clean}");
        assert!(clean.contains("while reading '/BDMV/STREAM/00001.m2ts' at offset '6144'"), "{clean}");
        assert_eq!(cuts, Cuts { unknown: 1, ..Cuts::default() });
    }

    #[test]
    fn a_read_errors_text_and_a_tracks_phrase_keep_their_punctuation() {
        let line = |error: &str| {
            format!(
                "MSG:2003,0,3,\"Error '{error}' occurred while reading '/BDMV/STREAM/00001.m2ts' at offset '6144'\",\
                 \"Error '%1' occurred while reading '%2' at offset '%3'\",\"{error}\",\
                 \"/BDMV/STREAM/00001.m2ts\",\"6144\"\n"
            )
        };
        for error in [
            "Scsi error - NOT READY:LOGICAL UNIT NOT READY, CAUSE NOT REPORTABLE",
            "Scsi error - ILLEGAL REQUEST:READ OF SCRAMBLED SECTOR WITHOUT AUTHENTICATION",
            "Posix error - Input/output error",
            "OS error - The request failed (code 1.2+3).",
        ] {
            let text = line(error);
            assert_eq!(robot(&text), (text.clone(), Cuts::default()));
            assert_eq!(read_errors(&text)[0].message, error);
        }
        let (clean, cuts) = robot(&line("OS error - D:/Zq/x"));
        assert_eq!(clean, line(CUT));
        assert_eq!(cuts, Cuts { paths: 1, ..Cuts::default() });
        for code in [4007, 4008, 4047] {
            let phrase = "DTS-HD MA 5.1+core track #2 (24/7), removed.";
            let text = format!("MSG:{code},0,1,\"{phrase}\",\"%1\",\"{phrase}\"\n");
            assert_eq!(robot(&text), (text.clone(), Cuts::default()));
        }
    }

    #[test]
    fn a_message_keeps_its_fixed_text_and_loses_a_path() {
        let format = "Error '%1' occurred while writing '%2' at offset '%3'";
        let line = format!(
            "MSG:2018,0,3,\"Error 'OS error - The network path was not found' occurred while writing \
             '\\\\\\\\Zqnas\\\\Zqshare\\\\x.mkv' at offset '4096'\",\"{format}\",\"OS error - The network path was not \
             found\",\"\\\\\\\\Zqnas\\\\Zqshare\\\\x.mkv\",\"4096\"\r\n"
        );
        let (clean, cuts) = robot(&line);
        let message = "Error '[cut]' occurred while writing '[cut]' at offset '[cut]'";
        assert_eq!(clean, format!("MSG:2018,0,3,\"{message}\",\"{format}\",\"[cut]\",\"[cut]\",\"[cut]\"\n"));
        assert_eq!(cuts, Cuts { paths: 1, unknown: 2, ..Cuts::default() });
    }

    #[test]
    fn a_format_that_holds_a_path_or_an_address_is_cut_with_its_message() {
        for format in [
            "Saved to C:\\\\Users\\\\Zqperson\\\\x",
            "Saved to C:\\Users\\Zqperson\\x",
            "Saved to /home/Zqperson/x",
            "See https://zq.example/Zqperson",
            "See https://makemkv.com.zq.example/Zqperson",
            "Write to Zqperson@zq.example",
            "Asked 10.1.2.3",
            "Asked fe80::1",
            "Saved to /Zqx",
        ] {
            let (clean, cuts) = robot(&format!("MSG:5099,0,0,\"{format}\",\"{format}\"\n"));
            assert_eq!(clean, "MSG:5099,0,0,\"[cut]\",\"[cut]\"\n", "{format}");
            assert_eq!(cuts, Cuts { paths: 1, ..Cuts::default() }, "{format}");
        }
        let own = "MSG:5021,0,0,\"Get the latest version at https://www.makemkv.com/download/ now\",\"Get the latest \
                   version at https://www.makemkv.com/download/ now\"\n";
        assert_eq!(robot(own), (own.to_string(), Cuts::default()));
    }

    #[test]
    fn a_message_without_a_format_loses_its_text() {
        let (clean, cuts) = robot("MSG:2018,0,1,\"Failed on Zqperson\"\nMSG:Zq,0,0,\"a\",\"a\"\nMSG:5011\n");
        assert_eq!(clean, "MSG:2018,0,1,\"[cut]\",\"[cut]\"\n");
        assert_eq!(cuts.unknown, 3);
    }

    #[test]
    fn a_parameter_of_another_shape_than_the_table_asks_for_is_cut() {
        for (code, param, path) in [
            (1005, "MakeMKV v2.0.0 C:\\\\Zq", true),
            (3307, "Zqperson.mpls", false),
            (3307, "00800.mpls Zq", false),
            (3307, "Zq", false),
            (4047, "at /Zq/x", true),
            (4007, "at a/Zq/x", true),
            (4008, "at 10.1.2.3", true),
            (2003, "OS error - C:/Zq/x", true),
            (2003, "Posix error - /Zqx, not found", true),
            (2003, "Error (www.zq.example)", true),
            (5005, "1 Zq", false),
            (5005, "", false),
            (2003, "Zq's error", false),
        ] {
            let (clean, cuts) = robot(&format!("MSG:{code},0,1,\"{param}\",\"%1\",\"{param}\"\n"));
            assert_eq!(clean, format!("MSG:{code},0,1,\"[cut]\",\"%1\",\"[cut]\"\n"), "{code} {param}");
            // One with a path or an address in it counts as a path.
            let counted = Cuts { paths: u32::from(path), unknown: u32::from(!path), ..Cuts::default() };
            assert_eq!(cuts, counted, "{code} {param}");
        }
        for (code, param) in [(3307, "01193.mpls(1)"), (3025, "00800.m2ts"), (3028, "1:59:10"), (3309, "1,2,15")] {
            let line = format!("MSG:{code},0,1,\"{param}\",\"%1\",\"{param}\"\n");
            assert_eq!(robot(&line), (line.clone(), Cuts::default()));
        }
    }

    /// MakeMKV says where it saves and where its log lies. A path that is cut from such a line is counted as a path, so
    /// that the count says what went.
    #[test]
    fn a_cut_parameter_that_holds_a_path_or_an_address_counts_as_a_path() {
        for param in ["file://C:\\\\Zqstage", "C:\\\\Users\\\\Zq\\\\log.txt", "/Zq/stage", "www.zq.example"] {
            let line = format!("MSG:1004,131072,1,\"Log saved as {param}\",\"Log saved as %1\",\"{param}\"\n");
            assert_eq!(robot(&line).1, Cuts { paths: 1, ..Cuts::default() }, "{param}");
        }
    }

    /// In a value about the disc, slashes inside a name or a date are no path, so they do not count as one either.
    #[test]
    fn a_disc_value_that_is_cut_counts_as_a_path_only_when_it_holds_one() {
        for (value, path) in [("V/H/S", false), ("07/04/2026", false), ("www.zq.example", true), ("C:\\\\Zq", true)] {
            let (clean, cuts) = robot(&format!("CINFO:9999,0,\"{value}\"\n"));
            assert_eq!(clean, "CINFO:9999,0,\"[cut]\"\n", "{value}");
            assert_eq!(cuts, Cuts { paths: u32::from(path), unknown: u32::from(!path), ..Cuts::default() }, "{value}");
        }
    }

    /// The same for what else goes out and holds one: a line of no known kind, a message without a format, what follows
    /// a panic's first quote, a piece in quotes and a line of mkvmerge's output.
    #[test]
    fn whatever_else_is_cut_with_a_path_or_an_address_counts_as_a_path() {
        let one = Cuts { paths: 1, ..Cuts::default() };
        assert_eq!(robot("Zqdebug C:\\Zq\\x\n").1, one);
        assert_eq!(robot("MSG:2018,0,1,\"Failed on C:\\\\Zq\\\\x\"\n").1, one);
        for text in ["the step panicked: 'C:\\Zq\\x", "It said 'www.zq.example' twice"] {
            let mut cuts = Cuts::default();
            sentence(text, &[], &mut cuts);
            assert_eq!(cuts, one, "{text}");
        }
        let mut cuts = Cuts::default();
        last_lines("Zqline of C:\\Zq\\x\n", &[], &mut cuts);
        assert_eq!(cuts, one);
    }

    #[test]
    fn a_drive_line_keeps_no_name_and_no_serial() {
        let (clean, _) = robot("DRV:0,2,999,12,\"BD-RE Zqdrive 1.03 Zqserial\",\"ZQLABEL\",\"D:\"\nDRV:1,Zq,9,0\n");
        assert_eq!(clean, "DRV:0,2,999,12,\"\",\"\",\"\"\n");
    }

    #[test]
    fn libredrives_line_keeps_no_drive_id() {
        let (clean, _) = robot(
            "MSG:1011,0,1,\"Using LibreDrive mode (v06.3 id=Zq6A98CB9C4E)\",\"%1\",\"Using LibreDrive mode (v06.3 \
             id=Zq6A98CB9C4E)\"\n",
        );
        assert_eq!(clean, "MSG:1011,0,1,\"[cut]\",\"%1\",\"[cut]\"\n");
    }

    #[test]
    fn the_debug_lines_parameters_are_cut() {
        let (clean, _) = robot(concat!(
            r#"MSG:1003,32,3,"DEBUG: Code 155 at 3}Zq\"V,&S#:f:213","DEBUG: Code %1 at %2:%3","155","#,
            r#""3}Zq\"V,&S#:f","213""#,
            "\n",
            r#"MSG:1004,131072,1,"Log saved as file://C:\\Users\\Zq/log.txt","Log saved as %1","#,
            r#""file://C:\\Users\\Zq/log.txt""#,
            "\n",
        ));
        assert_eq!(
            clean,
            "MSG:1003,32,3,\"DEBUG: Code [cut] at [cut]:[cut]\",\"DEBUG: Code %1 at %2:%3\",\"[cut]\",\"[cut]\",\
             \"[cut]\"\n\
             MSG:1004,131072,1,\"Log saved as [cut]\",\"Log saved as %1\",\"[cut]\"\n"
        );
    }

    #[test]
    fn a_parameter_with_a_quote_or_a_comma_inside_stays_one_parameter() {
        let line = "MSG:5003,0,2,\"m\",\"Title %1, \\\"file\\\" %2\",\"a\\\",\\\"Zq, \\\"b\\\"\",\"Zq,c\"\n";
        let (clean, cuts) = robot(line);
        assert_eq!(
            clean,
            "MSG:5003,0,2,\"Title [cut], \\\"file\\\" [cut]\",\"Title %1, \\\"file\\\" %2\",\"[cut]\",\"[cut]\"\n"
        );
        assert_eq!(cuts.unknown, 2);
    }

    #[test]
    fn a_format_is_filled_once_and_a_number_without_a_parameter_stays() {
        let (clean, _) = robot("MSG:5005,0,2,\"m\",\"%2 of %1, %3, %0, 5%\",\"10\",\"9\"\n");
        assert_eq!(clean, "MSG:5005,0,2,\"9 of 10, %3, %0, 5%\",\"%2 of %1, %3, %0, 5%\",\"10\",\"9\"\n");
        let eleven = "\"1\",".repeat(10) + "\"7\"";
        let (clean, _) = robot(&format!("MSG:5005,0,11,\"m\",\"%11 %1\",{eleven}\n"));
        assert!(clean.starts_with("MSG:5005,0,11,\"7 1\",\"%11 %1\","), "{clean}");
    }

    #[test]
    fn progress_lines_are_dropped_and_a_line_of_no_known_kind_is_counted() {
        let text = "PRGV:0,1,2\nPRGC:5018,0,\"Zq\"\nPRGT:5018,0,\"Zq\"\n\nTCOUNT:1\nHSH:0,Zq\nZq said this\n\
                    TCOUNT:Zq\n";
        let (clean, cuts) = robot(text);
        assert_eq!(clean, "TCOUNT:1\n");
        assert_eq!(cuts, Cuts { unknown: 3, ..Cuts::default() });
    }

    #[test]
    fn a_disc_value_passes_only_in_its_shape_and_without_a_path() {
        let good = "CINFO:2,0,\"Zq \\\"A\\\", b\"\nTINFO:0,31,6120,\"<b>Title</b><br>\"\n\
                    SINFO:0,0,5,0,\"V_MPEG4/ISO/AVC\"\n";
        assert_eq!(robot(good), (good.to_string(), Cuts::default()));
        for path in [
            "C:\\\\Users\\\\Zq",
            "C:\\Users\\Zq",
            "\\\\\\\\Zqnas\\\\x",
            "//Zqnas/x",
            "/home/Zq/x",
            "file:///Zq",
            "smb://Zqnas",
            "~/Zqx",
            "V/H/S, C:/Zq",
        ] {
            let (clean, cuts) = robot(&format!("CINFO:2,0,\"film at {path}\"\n"));
            assert_eq!(clean, "CINFO:2,0,\"[cut]\"\n", "{path}");
            assert_eq!(cuts, Cuts { paths: 1, ..Cuts::default() }, "{path}");
        }
        let bad = "CINFO:2,0,Zq\nCINFO:2,\"Zq\"\nTINFO:0,2,0,\"a\",\"Zq\"\nSINFO:0,0,Zq,0,\"a\"\nCINFO:2,0,\"Zq\n\
                   CINFO:2,0,\"\n";
        let (clean, cuts) = robot(bad);
        assert_eq!(clean, "");
        assert_eq!(cuts, Cuts { unknown: 6, ..Cuts::default() });
    }

    /// PR-R1: MakeMKV's numbers for its attributes are a list too, one for each kind of line. 23 is a date and a time.
    #[test]
    fn an_attribute_that_no_list_names_keeps_its_line_and_loses_its_value() {
        for (head, value) in [
            ("TINFO:0,23,0", "2026-07-04 12:33:00"),
            ("TINFO:0,99,0", "Zqnew attribute, Zqmia"),
            ("CINFO:23,0", "2026-07-04 12:33:00"),
            ("SINFO:0,1,23,0", "2026-07-04 12:33:00"),
            ("SINFO:0,1,32,0", "ZQLABEL"),
            ("CINFO:3,0", "Zqlanguage"),
            ("CINFO:99999999999,0", "Zq"),
        ] {
            let (clean, cuts) = robot(&format!("{head},\"{value}\"\n"));
            assert_eq!(clean, format!("{head},\"[cut]\"\n"));
            assert_eq!(cuts, Cuts { unknown: 1, ..Cuts::default() }, "{head}");
        }
    }

    #[test]
    fn a_number_a_size_a_length_and_a_language_of_the_disc_pass_only_as_such() {
        for (head, good, bad) in [
            ("CINFO:28,0", "eng", "Zqmia"),
            ("CINFO:33,0", "0", "Zqmia"),
            ("TINFO:0,8,0", "10", "2026-07-04"),
            ("TINFO:0,9,0", "1:59:10", "2026-07-04 12:33:00"),
            ("TINFO:0,10,0", "25.9 GB", "2026-07-04 12:33:00"),
            ("TINFO:0,11,0", "27875315712", "27 Zq"),
            ("TINFO:0,16,0", "01193.mpls(1)", "Zqmia.mpls"),
            ("TINFO:0,24,0", "01", "Zq"),
            ("TINFO:0,25,0", "3", "Zq"),
            ("TINFO:0,26,0", "1-3,10,12...", "2026-07-04"),
            ("TINFO:0,26,0", "1,(2,3-4),5", "1,(Zq)"),
            ("TINFO:0,28,0", "eng", "Zqmia"),
            ("SINFO:0,1,3,0", "eng", "Zqmia"),
            ("SINFO:0,1,13,0", "1.5 Mb/s", "1.5 Zq"),
            ("SINFO:0,1,14,0", "6", "Zq"),
            ("SINFO:0,1,17,0", "48000", "2026-07-04"),
            ("SINFO:0,1,18,0", "24", "Zq"),
            ("SINFO:0,0,19,0", "1920x1080", "1920x1080 Zq"),
            ("SINFO:0,0,20,0", "16:9", "Zq"),
            ("SINFO:0,0,21,0", "23.976 (24000/1001)", "23.976 (Zq)"),
            ("SINFO:0,1,22,0", "2048", "Zq"),
        ] {
            for passes in [good, ""] {
                let line = format!("{head},\"{passes}\"\n");
                assert_eq!(robot(&line), (line.clone(), Cuts::default()));
            }
            let (clean, cuts) = robot(&format!("{head},\"{bad}\"\n"));
            assert_eq!(clean, format!("{head},\"[cut]\"\n"), "{bad}");
            assert_eq!(cuts, Cuts { unknown: 1, ..Cuts::default() }, "{head} {bad}");
        }
    }

    #[test]
    fn every_attribute_of_the_public_scans_passes() {
        let (mut lines, mut lost) = (0, std::collections::BTreeSet::new());
        let kinds = ["CINFO", "TINFO", "SINFO"];
        for (_, text) in public_texts() {
            for line in universal_lines(&text) {
                let head: Vec<&str> = line.split([':', ',']).collect();
                let Some(place) = kinds.iter().position(|kind| *kind == head[0]) else { continue };
                lines += 1;
                if robot(line).1 != Cuts::default() {
                    lost.insert(format!("{} {}", head[0], head[place + 1]));
                }
            }
        }
        assert!(lines > 10_000, "{lines}");
        assert!(lost.is_empty(), "{lost:?}");
    }

    /// One such name would make the last look leave the whole scan out.
    #[test]
    fn a_name_of_the_disc_with_an_e_mail_address_is_cut_and_a_codecs_name_is_not() {
        for name in ["zq.person@zqmail.example", "Zq by zq.person@zqmail.example, 2"] {
            let (clean, cuts) = robot(&format!("CINFO:2,0,\"{name}\"\nTINFO:0,2,0,\"{name}\"\n"));
            assert_eq!(clean, "CINFO:2,0,\"[cut]\"\nTINFO:0,2,0,\"[cut]\"\n", "{name}");
            assert_eq!(cuts, Cuts { paths: 2, ..Cuts::default() }, "{name}");
            assert_eq!(bdmt(&format!("<di:name>{name}</di:name>")), None, "{name}");
        }
        for name in ["Main10@L5.1", "Main@L4.1@High", "Zq @ Home"] {
            let line = format!("SINFO:0,0,7,0,\"{name}\"\n");
            assert_eq!(robot(&line), (line.clone(), Cuts::default()));
            let clean = bdmt(&format!("<di:name>{name}</di:name>")).unwrap();
            assert_eq!(bdmt_name(&clean).as_deref(), Some(name));
        }
    }

    #[test]
    fn a_name_of_the_disc_with_slashes_in_it_is_no_path() {
        for name in ["V/H/S", "AC/DC Live / Zq", "Disc 1/2 / Disque 1/2"] {
            let line = format!("CINFO:2,0,\"{name}\"\nTINFO:0,30,0,\"{name} - 1 chapter(s)\"\n");
            assert_eq!(robot(&line), (line.clone(), Cuts::default()));
            let clean = bdmt(&format!("<di:name>{name}</di:name>")).unwrap();
            assert_eq!(bdmt_name(&clean).as_deref(), Some(name));
        }
        assert_eq!(cleaned("V/H/S is held", &[]).0, "[cut]");
    }

    #[test]
    fn a_text_cut_anywhere_and_a_very_long_line_do_not_panic() {
        let text = "MSG:3307,0,2,\"Zé %1\",\"é %1 \\\"%2\\\"\",\"00800.mpls\",\"é\\\\\"\r\n\
                    CINFO:2,0,\"é’“\"\n'C:\\é’ “x/é/ü@é";
        for (at, _) in text.char_indices() {
            robot(&text[..at]);
            for private in ["é", "“x", "ü"] {
                cleaned(&text[at..], &[private]);
                cleaned(&text[..at], &[private]);
            }
        }
        // Long enough that a rule which reads a line again and again would take minutes.
        for piece in [
            "'a ", "' ", "“ ", "\"a\" ", "é'é", "a/b ", "a/<", "/BDMV/A", "V_A/B ", "(/a/)", "(C:", "x@", "1.", "1-",
            "may ", "https:", "%1", "[cut]", "(os error 5) ", "Zq a ",
            "1:", "a::", "aa-", " /a", "{tmdb-1} ", "(/a{tmdb-)", "{tmdb-(/a)",
        ] {
            let long = piece.repeat(20_000);
            cleaned(&long, &["Zq a", "a b"]);
            cleaned(&long.replace(' ', "\n"), &["Zq a"]);
            robot(&format!("MSG:1,0,0,\"{long}\",\"{long}\"\nCINFO:2,0,\"{long}\"\n{long}"));
        }
    }

    #[test]
    fn a_sentence_loses_paths_in_every_spelling() {
        for path in [
            r"\\Zqserver\Zqshare\x.mkv",
            "//Zqserver/Zqshare/x.mkv",
            r"\\Zqserver\Zq share\Zq films\x.mkv",
            "C:/Users/Zqperson/x",
            r"C:\Users\Zqperson\x",
            r"c:\Users\Zqperson",
            r"C:\\Users\\Zqperson\\x",
            r"\\\\Zqserver\\Zqshare",
            r"C:\Users\Zq Person\x",
            r"C:\Users\Zqé\x",
            r"C:\Users\ZQPERS~1\x",
            r"\\?\C:\Users\Zqperson",
            r"\Users\Zqperson\x",
            r"Zqfolder\Zqperson",
            r"Zqdomain\Zqperson",
            r"%Zqhome%\x",
            r"C:Zqperson\x",
            r"\/Zqserver/x",
            "C:\u{202e}\\Zq\u{a0}person\\x",
            "/home/Zqperson/x",
            "/home/Zqperson",
            "/Zq person/x",
            "Zqperson/films/x",
            "~Zqperson/films/x",
            "file:///C:/Users/Zqperson/x",
            "smb://Zqserver/Zq share/x",
            "/Zqx",
            "~/Zqx",
            r"~\Zqx",
            "~Zqperson/x",
            "Zqnas2:/Zqx",
            "\u{200b}/Zqx",
            "/b>Zqx",
            "Zqserver:/Zqvolume/x",
            "C:\\Users\\Zq\tperson\\x",
            "C:\\Users\\Zq\u{2028}Zqperson",
            r"C:\Users\Zqperson\BDMV\STREAM",
            "/BDMV/../Zqperson/x",
            "/BDMV/Zqperson/x",
        ] {
            for (text, clean) in [
                (format!("Could not read {path}"), "Could not read [cut]"),
                (format!("Could not read {path} (os error 5)"), "Could not read [cut] (os error 5)"),
                (format!("Could not read {path}: Zq denied (os error 5)"), "Could not read [cut] (os error 5)"),
                (format!("Could not read \"{path}\" today"), "Could not read [cut] today"),
                (format!("Could not read '{path}' today"), "Could not read [cut] today"),
                (format!("Could not read ({path}) today"), "Could not read ([cut]) today"),
                (format!("{path}\r\nThe next line"), "[cut]\r\nThe next line"),
                (format!("{path}\rThe next line"), "[cut]\rThe next line"),
            ] {
                let expected = (clean.to_string(), Cuts { paths: 1, ..Cuts::default() });
                assert_eq!(cleaned(&text, &[]), expected, "{text}");
                // A folder of the path as a private value: each one above it, with and without the separator at its
                // end, and one beside it whose name is the start of its name.
                for (at, c) in path.char_indices().filter(|(_, c)| SLASHES.contains(c) || c.is_whitespace()) {
                    for folder in [&path[..at], &path[..at + c.len_utf8()]] {
                        assert_eq!(cleaned(&text, &[folder]), expected, "{text}, private {folder}");
                    }
                }
            }
        }
    }

    /// A text that was not UTF-8 has one or more U+FFFD in the place of each letter outside ASCII.
    #[test]
    fn a_private_name_is_cut_also_with_its_letters_replaced() {
        for (text, private, clean) in [
            ("by Zqjos\u{fffd}.", "Zqjosé", "by [cut]."),
            ("by Zqjos\u{fffd}\u{fffd}.", "Zqjosé", "by [cut]."),
            ("by ZQJOSE\u{fffd}\u{fffd}, now", "Zqjosé", "by [cut], now"),
            ("by \u{fffd}zqnal", "Önzqal", "by \u{fffd}zqnal"),
            ("by \u{fffd}nzqal", "Önzqal", "by [cut]"),
            ("by Zqgro\u{fffd}", "Zqgroß", "by [cut]"),
            ("by O\u{fffd}Zqbrien now", "O’Zqbrien", "by [cut] now"),
            ("by \u{fffd}Zqpers\u{fffd}", "Zqpers", "by \u{fffd}[cut]\u{fffd}"),
            ("by Zqjos\u{fffd}\u{fffd}", "Zqjos\u{fffd}", "by [cut]"),
            ("a \u{fffd} and \u{fffd}\u{fffd}", "éè", "a \u{fffd} and \u{fffd}\u{fffd}"),
            ("by Zqjos", "Zqjosé", "by Zqjos"),
        ] {
            let (got, cuts) = cleaned(text, &[private]);
            assert_eq!(got, clean, "{text}, private {private}");
            assert_eq!(cuts.names, u32::from(got != text), "{text}, private {private}");
        }
    }

    #[test]
    fn a_private_folder_takes_the_rest_of_the_path_with_it() {
        for (text, private, clean) in [
            (r"D:\Zq Person rips\job\x.mkv could not be read", r"D:\", "[cut]"),
            (r"\\Zqnas\media\Zq Home (1999).mkv is held", r"\\Zqnas\media\", "[cut]"),
            (r"D:\Media Zqperson Two\x is held", r"D:\Media", "[cut]"),
            ("/srv/Zq/staging/Zq Home.mkv: denied (os error 13)", "/srv/Zq/staging", "[cut] (os error 13)"),
            ("/srv/Zq/staging/Zq Home.mkv: denied (os error 13)", "/srv/Zq/staging/", "[cut] (os error 13)"),
            ("Zqrips/staging/Zq Home.mkv: denied (os error 13)", "Zqrips/staging", "[cut] (os error 13)"),
            ("Zqrips/staging/Zq Home.mkv: denied (os error 13)", "Zqrips/staging/", "[cut] (os error 13)"),
            (r"The folder (D:\Media) is full", r"d:\media", "The folder ([cut]) is full"),
        ] {
            let (got, cuts) = cleaned(text, &[private]);
            assert_eq!(got, clean, "{text}, private {private}");
            assert_eq!(cuts, Cuts { paths: 1, ..Cuts::default() }, "{text}, private {private}");
        }
    }

    #[test]
    fn a_path_on_the_disc_and_a_codecs_name_are_no_paths() {
        for text in [
            "Read /BDMV/STREAM/00001.m2ts at 6144",
            "Read /VIDEO_TS/VTS_01_1.VOB",
            "Read (/AACS/UNIT_KEY_RO.INF), then more",
            "The codec V_MPEG4/ISO/AVC is known",
            "The rate is 24000/1001 or 192 Kb per s",
            "This and/or that",
            "Copy 1/2",
            "The language is n/a",
            "either / or",
            "a (/) and a <b>title</b>",
        ] {
            assert_eq!(cleaned(text, &[]), (text.to_string(), Cuts::default()));
        }
        let (clean, _) = cleaned("Read /BDMV/STREAM/00001.m2ts from D:\\Zq", &[]);
        assert_eq!(clean, "Read /BDMV/STREAM/00001.m2ts from [cut]");
    }

    #[test]
    fn a_final_path_takes_tmdbs_title_and_year_with_it() {
        let film = r"\\Zqnas\Zqshare\Zqtm (1999) {tmdb-1}\Zqtm (1999) {tmdb-1} - 2160p.mkv";
        for (text, clean) in [
            (format!("{film} could not be replaced: denied (os error 5)"), "[cut] (os error 5)"),
            (r"C:\Users\Zq (work)\x could not be replaced: denied (os error 5)".to_string(), "[cut] (os error 5)"),
            (format!("The file ({film}) is held (os error 5)"), "The file ([cut]) is held (os error 5)"),
            (format!("The file [{film}] is held"), "The file [[cut]] is held"),
            (r"'C:\Zq's films\x' is held (os error 5)".to_string(), "[cut] is held (os error 5)"),
            (r"'C:\Zqs' films\x' is held (os error 5)".to_string(), "[cut] is held (os error 5)"),
            (r"(C:\Zq) films\x) is held".to_string(), "([cut]) is held"),
            (format!("{film} could not be moved to {film}: denied"), "[cut]"),
        ] {
            assert_eq!(cleaned(&text, &[]).0, clean, "{text}");
        }
    }

    #[test]
    fn a_line_that_still_holds_a_library_folders_tag_is_cut_whole() {
        for (text, clean) in [
            ("Zq Show (2011) {tmdb-2}/Season 01/x could not be read (os error 5)", "[cut] (os error 5)"),
            ("Zq Film (2011) {edition-Zq Cut} is held", "[cut]"),
            ("'Zq Film (2011) {TMDB-2}' is held\r\nThe next line", "[cut]\r\nThe next line"),
            ("(C:\\Zq\\x) and Zq (2011) {tmdb-2} are held", "[cut]"),
            ("Zq (2011) {tmdb-2} and (C:\\Zq\\x) are held", "[cut]"),
            ("(C:\\Zq {tmdb-2}\\x) is held", "([cut]) is held"),
        ] {
            let (got, cuts) = cleaned(text, &[]);
            assert_eq!(got, clean, "{text}");
            assert_eq!(cuts, Cuts { paths: 1, ..Cuts::default() }, "{text}");
        }
        assert_eq!(cleaned("The {tmdb} and {edition} tags", &[]).0, "The {tmdb} and {edition} tags");
    }

    #[test]
    fn a_quoted_piece_is_cut_in_every_kind_of_quotes() {
        for (text, clean) in [
            ("It said \"Zq, a\" and 'Zq b' and `Zq c`", "It said [cut] and [cut] and [cut]"),
            ("It said “Zq a” and ‘Zq’s b’ and «Zq c» and „Zq d“", "It said [cut] and [cut] and [cut] and [cut]"),
            ("It said ‚Zq e‘ today", "It said [cut] today"),
            ("It's 'Zq's film', isn't it", "It's [cut], isn't it"),
            ("Is 'The Zqs' film' there", "Is [cut] there"),
            ("The films' list has \"Zq \"x\" Zq\" in it", "The films' list has [cut] in it"),
            ("It said \"Zq a and then no more (os error 2)", "It said [cut] (os error 2)"),
            ("It said \"Zq is at C:\\Zq\\x\" today", "It said [cut]"),
            ("It said \"Zq first\nZq second\" today", "It said [cut] today"),
            ("It said \"Zq first\nThe next line", "It said [cut]\nThe next line"),
            ("The name is \"\" now", "The name is \"\" now"),
            ("It said 「Zq a」 and ”Zq b” and »Zq c« today", "It said [cut] and [cut] and [cut] today"),
            ("字幕「Zq「a」b」と「Zq」", "字幕[cut]と[cut]"),
            ("It said «Zq a» and »Zq b« today", "It said [cut] and [cut] today"),
            ("It said “Zq a” and ”Zq b” today", "It said [cut] and [cut] today"),
            ("It said „Zq a“ and “Zq b” today", "It said [cut] and [cut] today"),
            ("It said «Zq »a« Zq» today", "It said [cut] today"),
            ("It said »Zq a\nZq b« today", "It said [cut] today"),
            ("It said 「Zq a and then no more", "It said [cut]"),
            ("Setup » Sound", "Setup » Sound"),
            ("{\"Zqkey\":\"Zq, x\",\"n\":1}", "{[cut]:[cut],[cut]:1}"),
        ] {
            assert_eq!(cleaned(text, &[]).0, clean, "{text}");
        }
        assert_eq!(cleaned("'Zq a' and 'Zq b'", &[]).1, Cuts { unknown: 2, ..Cuts::default() });
    }

    #[test]
    fn a_sentence_loses_addresses() {
        for (text, clean) in [
            ("See https://zq.example/Zqperson?q=Zq for more", "See [cut] for more"),
            ("It answered (HTTP://zq.example/Zq).", "It answered ([cut])."),
            ("See www.zq.example/Zqperson.", "See [cut]."),
            ("Write to Zq.person+x@zq.example today", "Write to [cut] today"),
            ("Signed in as Zqperson@Zqserver", "Signed in as [cut]"),
            ("Asked 10.1.2.30:8096 twice", "Asked [cut] twice"),
            ("Asked fe80::1ff:fe23:4567:890a%en0 twice", "Asked [cut] twice"),
            ("Asked address:2001:db8::1.", "Asked address:[cut]."),
            ("Asked ::1, [2001:DB8::]:8096", "Asked [cut], [[cut]]:8096"),
            ("Asked 2001:db8:0:0:0:0:0:1: denied", "Asked [cut]: denied"),
            ("Asked ::ffff:10.1.2.3 twice", "Asked [cut] twice"),
            ("The card 0a:1B:2c:3d:4e:5f is off", "The card [cut] is off"),
            ("The card 0A-1B-2C-3D-4E-5F is off", "The card [cut] is off"),
            ("https://zq.example/x then C:\\Zq\\x", "[cut] then [cut]"),
        ] {
            let (got, cuts) = cleaned(text, &[]);
            assert_eq!(got, clean, "{text}");
            assert_eq!(cuts.unknown + cuts.names, 0, "{text}");
        }
    }

    #[test]
    fn a_sentence_loses_a_date_and_a_short_title() {
        let (clean, cuts) = cleaned("waiting since 2026-12-27 18:02 for Zqup", &["Zqup"]);
        assert_eq!(clean, "waiting since [cut] for [cut]");
        assert_eq!(cuts, Cuts { paths: 0, names: 1, unknown: 1 });
        for date in [
            "2026-12-27",
            "2026-12-27T18:02:11Z",
            "2026-12-27T18:02:11.123+01:00",
            "2026-12-27 6:02 PM",
            "27.12.2026, 18:02",
            "12-27-2026 at 18:02:11",
            "2026-12-27-18-02-11",
            "27 Dec 2026 18:02:11 GMT",
            "December 27, 2026",
        ] {
            assert_eq!(cleaned(&format!("since {date} now"), &[]).0, "since [cut] now", "{date}");
        }
    }

    #[test]
    fn a_sentence_keeps_its_own_words() {
        for text in [
            "The share can't be reached (os error 53)",
            "the disc's scan ended without MSG:5011 and a TCOUNT line: direct mode for 3 titles",
            "season 1's answer did not parse; title 2 is 1:59:10 long, version 9.0.2",
            "Windows 10.0.26100 and 10.0.19045 have it",
            "from 0:01:00 to 1:02:03.456, 12:34:56:78 and 1:2:3:4:5:6:7",
            "core::robot::parse, std::fs::File and a :: b",
            "Zq needs 12.5 GB more room (40 GB needed, 27.5 GB free)",
            "",
            "\n\n",
        ] {
            assert_eq!(cleaned(text, &["Zqperson"]), (text.to_string(), Cuts::default()));
        }
    }

    #[test]
    fn a_private_name_is_cut_only_as_a_whole_word() {
        for (text, private, clean) in [
            ("for max on the maximum", "max", "for [cut] on the maximum"),
            ("MAX_1, Max's and (max)", "max", "[cut]_1, [cut]'s and ([cut])"),
            ("Zqé, ZQÉ and Zqe\u{301}", "zqé", "[cut], [cut] and [cut]"),
            ("Zq  Two\nWords and Zq Two", "Zq Two Words", "[cut] and Zq Two"),
            ("It is Zq’s film", "Zq's Film", "It is [cut]"),
            ("Is Zq\u{200b}up there", "Zqup", "Is [cut] there"),
            ("cut a [cut] here", "cut", "[cut] a [cut] here"),
            ("since 2012-12-27 in 2012", "2012", "since [cut] in [cut]"),
            ("at 10.1.2.3 of 10", "10", "at [cut] of [cut]"),
            ("Zq 'n' Zw is it", "Zq 'n' Zw", "[cut] is it"),
            ("Zq a/b/c is it", "Zq a/b/c", "[cut] is it"),
            ("AC/DC is it", "AC/DC", "[cut] is it"),
            ("V/H/S is it", "V/H/S", "[cut] is it"),
            ("Zq AC\\DC is it", "Zq AC\\DC", "[cut] is it"),
            ("C:\\Zqup\\x or Zqup", "Zqup", "[cut]"),
            ("nothing here", "", "nothing here"),
        ] {
            assert_eq!(cleaned(text, &[private]).0, clean, "{text}");
        }
        assert_eq!(cleaned("Zq Film Two and Zq Film", &["Zq Film", "Zq Film Two"]).0, "[cut] and [cut]");
        assert_eq!(cleaned("C:\\Zqup\\x and 'Zqup'", &["Zqup"]).1, Cuts { paths: 1, ..Cuts::default() });
    }

    /// Chinese, Japanese, Thai and the like have no spaces between words, and Korean joins its particles to a name.
    #[test]
    fn a_private_name_in_a_script_without_spaces_is_cut_inside_a_longer_run() {
        for (text, private, clean) in [
            ("用户李雷的文件", "李雷", "用户[cut]的文件"),
            ("用户Zqmia的文件", "Zqmia", "用户[cut]的文件"),
            ("やまだはなこさん", "はなこ", "やまだ[cut]さん"),
            ("ヤマダハナコサン", "ハナコ", "ヤマダ[cut]サン"),
            ("ไฟล์ของสมชายอยู่", "สมชาย", "ไฟล์ของ[cut]อยู่"),
            ("max李雷 and Zqmax", "max", "[cut]李雷 and Zqmax"),
            ("はなご", "はなこ", "はなご"),
            ("철수가", "철수", "[cut]가"),
            ("철수가", "\u{110e}\u{1165}\u{11af}\u{1109}\u{116e}", "[cut]가"),
            ("\u{110e}\u{1165}\u{11af}\u{1109}\u{116e}\u{1100}\u{1161}", "철수", "[cut]\u{1100}\u{1161}"),
            // Another syllable that starts as the name's last one.
            ("철순", "철수", "철순"),
            (
                "\u{110e}\u{1165}\u{11af}\u{1109}\u{116e}\u{11ab}",
                "철수",
                "\u{110e}\u{1165}\u{11af}\u{1109}\u{116e}\u{11ab}",
            ),
        ] {
            assert_eq!(cleaned(text, &[private]).0, clean, "{text}");
        }
    }

    /// PR-R2: the two nets share no code, but a name that only one of them knows costs a whole part.
    #[test]
    fn a_text_reads_for_its_names_as_in_the_last_look() {
        let same = |text: &str| {
            let read: String = folded(text).into_iter().map(|(_, c)| c).collect();
            read == super::super::look::folded(text)
        };
        for text in [
            "Zqstraße", "ZQSTRASSE", "ZQSTRAẞE", "Zqİstan", "Zqıstan", "Zqjosé", "Zqjose\u{301}", "ＺＱｐｅｒｓｏｎ",
            "Σοφός ΣΟΦΌΣ", "Zqa\u{301}\u{323}", "Zqa\u{323}\u{301}", "Zqa\u{34f}\u{301}\u{323}", "Zq\u{ad}up",
            "Zq\u{61c}\u{180e}up", "Zq\u{7}up \u{85}\u{a0}\t x", "Zq\u{fe0f}\u{206a}up", "O’Zq O‘Zq OʼZq", "ﬁlm",
            "が カ\u{3099}", "한글", "\u{fffd}\u{fffd}a\u{fffd}", "Zq´s", "",
        ] {
            assert!(same(text), "{text:?}");
        }
        let all: Vec<char> = ('\0'..='\u{ffff}').collect();
        for some in all.chunks(64) {
            assert!(same(&some.iter().collect::<String>()), "from {:?}", some[0]);
        }
    }

    #[test]
    fn a_name_with_a_sharp_s_is_cut_in_each_of_its_spellings() {
        for (text, private) in
            [("by Zqstrasse now", "Zqstraße"), ("by ZQSTRAẞE now", "Zqstrasse"), ("by Zqσ now", "Zqς")]
        {
            assert_eq!(cleaned(text, &[private]).0, "by [cut] now", "{text}");
        }
    }

    /// PR-R8: Rust quotes the text that it could not cut, so a line of a subtitle can stand there, with any quote in it
    /// and on more than one line.
    #[test]
    fn a_panics_text_ends_at_its_first_quote() {
        let boundary = "byte index 5 is not a char boundary; it is inside 'é' (bytes 4..6) of";
        for (text, clean) in [
            (format!("the step panicked: {boundary} `Zqa `b` Zqline`"), "the step panicked: byte index 5 is not a char \
              boundary; it is inside [cut]"),
            ("the step panicked: no `Zq` one\nZqline two\r\nZqline".to_string(), "the step panicked: no [cut]"),
            ("the step panicked: 「Zq」 Zqline (os error 5)".to_string(), "the step panicked: [cut]"),
            ("the step panicked: “Zq a” Zqline ”b”".to_string(), "the step panicked: [cut]"),
            ("t00: the step panicked: Zqmia's \"x\" Zqline `a`".to_string(), "t00: the step panicked: [cut]"),
            ("the step panicked: at C:\\Zq\\x `a` Zqline".to_string(), "the step panicked: at [cut]"),
            ("the step panicked: it is empty".to_string(), "the step panicked: it is empty"),
        ] {
            let (got, cuts) = cleaned(&text, &["Zqmia's \"x\""]);
            assert_eq!(got, clean, "{text}");
            assert_eq!(cuts == Cuts::default(), got == text, "{text}");
        }
        assert_eq!(cleaned("It is `Zq` or not", &[]).0, "It is [cut] or not");
    }

    /// The events of one VobSub track whose packets file holds `json`.
    fn events(json: &str) -> BTreeMap<u32, Vec<f64>> {
        let index: Vec<SubsIndexEntry> =
            serde_json::from_str(r#"[{"n": 0, "track_id": 2, "language": "eng", "codec": "VobSub"}]"#).unwrap();
        let read = ReadPackets { shown: "packets".to_string(), packets: load_packets(json, "packets") };
        let report = VerifyReport {
            duration_ok: true,
            expected_seconds: 0.0,
            file_seconds: 0.0,
            chapters_ok: true,
            scan_chapters: 0,
            file_chapters: 0,
            tracks_ok: true,
            pairs: vec![(3, Some(2))],
            extra_tracks: Vec::new(),
            unknown_removed: Vec::new(),
            mismatches: Vec::new(),
            unchecked: Vec::new(),
            read_errors: Vec::new(),
            ok: true,
        };
        subtitle_events_of(&index, &BTreeMap::from([(0, read)]), &report, 64).unwrap()
    }

    #[test]
    fn packets_are_three_numbers_a_line_and_read_back() {
        let json = r#"{"packets": [{"pts_time": "1.500000", "duration_time": "2.000000", "size": "900", "data": "Zq"},
            {"pts_time": 3, "size": 30}, {"duration_time": "1.0", "size": "1200"}, {"pts_time": "-0.25", "size": "70"},
            {"pts_time": "Zq", "duration_time": "1.0", "size": "900"}, {"pts_time": "7.0", "size": ["Zq"]}],
            "note": "Zq"}"#;
        let text = packets(json).unwrap();
        assert_eq!(text, "1.500000 2.000000 900\n3 - 30\n- 1.0 1200\n-0.25 - 70\n");
        let back = packets_back(&text).unwrap();
        assert_eq!(events(&back), BTreeMap::from([(3, vec![-0.25, 1.5])]));
        assert_eq!(packets(&back).as_deref(), Some(text.as_str()));
        assert_eq!(packets_back(&text.replace('\n', "\r\n")).as_ref(), Ok(&back));

        let image = include_str!("../../../../corpus/scenarios/movie-direct-two-subs/packets-s0.json");
        assert!(!events(image)[&3].is_empty());
        assert_eq!(events(&packets_back(&packets(image).unwrap()).unwrap()), events(image));
        assert_eq!(packets(r#"[{"pts_time": "1.0", "size": "9"}]"#).as_deref(), Some("1.0 - 9\n"));
        assert_eq!(packets("{\"packets\": []}").as_deref(), Some(""));
        assert_eq!(packets("Zq"), None);
    }

    #[test]
    fn a_packets_line_that_is_not_three_numbers_is_an_error_without_its_text() {
        for line in ["1.0 2.0", "1.0 2.0 3 4", "1.0 Zq 3", "1.0  3", "Zq"] {
            let error = packets_back(&format!("1.0 - 9\n{line}\n")).unwrap_err();
            assert!(error.contains("ine 2") && !error.contains("Zq"), "{error}");
        }
    }

    #[test]
    fn a_streamhash_line_of_another_shape_is_dropped() {
        let hash = "0f343b0931126a20f133d67c2b018a3b";
        let text = format!(
            "0,a,MD5={hash}\r\n1,a,MD5=Zq\n#software: Zq\n2,a,MD5={hash} Zq\nZq,a,MD5={hash}\n3,a,MD5={hash}"
        );
        assert_eq!(streamhash(&text), format!("0,a,MD5={hash}\n3,a,MD5={hash}\n"));
    }

    #[test]
    fn a_cleaned_streamhash_file_reads_as_the_same_hashes_in_both_formats() {
        let hashes = ["0f343b0931126a20f133d67c2b018a3b", "1F343B0931126A20F133D67C2B018A3B"];
        let [zero, one] = hashes;
        let first = format!("1,a,MD5={one}\r\n#Zq\r\n2,v,MD5={zero}\r\n0,a,MD5={zero}\r\n");
        let second = format!(
            "#format: stream checksums\n#version: 2\n#hash: MD5\n#software: Zq\n#media_type 0: audio\n#codec_id 0: Zq\n\
             #media_type 1: audio\n#media_type 2: video\n#stream#, size, hash\n#Zq\n\
             1,      512000, {one}, S=1,       12, {zero}\n2,          12, {zero}\n0,     1536000, {zero}\n"
        );
        for text in [&first, &second] {
            let clean = streamhash(text);
            assert_eq!(clean, format!("0,a,MD5={zero}\n1,a,MD5={one}\n"));
            for streams in 0..4 {
                assert_eq!(parse_streamhash(&clean, streams), parse_streamhash(text, streams), "{streams}");
            }
        }
        assert_eq!(parse_streamhash(&second, 2).unwrap().len(), 2);
        assert_eq!(streamhash(&second.replace("#hash: MD5", "#hash: SHA256")), "");
    }

    #[test]
    fn a_version_line_keeps_no_build_text() {
        for (text, clean) in [
            ("mkvmerge v96.0 ('Zq') 64-bit\nZq", Some("mkvmerge v96.0")),
            ("ffprobe version 9.0.2-full_build-www.zq.example Copyright (c) Zq\r\nbuilt by Zq", Some("ffprobe 9.0.2")),
            ("ffmpeg version n7.1.5-12-g1fdbca85aa Copyright (c) Zq", Some("ffmpeg 7.1.5")),
            ("ffmpeg version N-121000-gZq Copyright", None),
            ("mkvmerge vZq", None),
            ("Zq version 1.0", None),
            ("", None),
        ] {
            assert_eq!(version(text).as_deref(), clean, "{text}");
        }
    }

    #[test]
    fn an_unknown_status_line_is_dropped() {
        let good = "discid 404\ndischash 200\nsearch 000\nsearch-entry 200\nsearch-tagged unparsed\nseason-1 200\n\
                    tmdb movie/603 200\ntmdb-replaced tv/1437 200\n";
        let bad = "Zq 200\nsearch Zq\nseason-Zq 200\ntmdb Zq/1 200\ntmdb movie/603 200 Zq\nsearch\n\n search 200\n";
        assert_eq!(lookup_status(&format!("{bad}{good}{bad}")), good);
        assert_eq!(lookup_status(&good.replace('\n', "\r\n")), good);
    }

    #[test]
    fn a_bdmt_file_keeps_only_its_name() {
        let xml = "\u{feff}<disclib><di:discinfo><di:title><di:name>Zw &amp; &lt;Zé&gt; &amp;copy;\nTwo</di:name>\
                   </di:title><di:description><di:thumbnail href=\"Zq.jpg\"/>Zq</di:description></di:discinfo>\
                   </disclib>";
        let clean = bdmt(xml).unwrap();
        assert!(!clean.contains("Zq") && clean.ends_with('\n'), "{clean}");
        assert_eq!(bdmt_name(&clean).as_deref(), Some("Zw & <Zé> &copy;\nTwo"));
        assert_eq!(bdmt_name(&clean), bdmt_name(xml));
        assert_eq!(bdmt("<disclib>Zq</disclib>"), None);
        for path in ["C:\\Users\\Zq\\film", "V/H/S at /Zqx", "file://Zq"] {
            assert_eq!(bdmt(&format!("<di:name>{path}</di:name>")), None, "{path}");
        }
    }

    #[test]
    fn the_last_lines_are_at_most_twenty() {
        let text: String = (1..=30).map(|n| format!("Error: line {n} of C:\\Zq\\x\r\n")).collect();
        let mut cuts = Cuts::default();
        let clean = last_lines(&text, &[], &mut cuts);
        assert_eq!(clean, (11..=30).map(|n| format!("Error: line {n} of [cut]\n")).collect::<String>());
        assert_eq!(cuts.paths, 20);
        assert_eq!(last_lines("Error: Zqup failed", &["Zqup".to_string()], &mut cuts), "Error: [cut] failed\n");
        assert_eq!(last_lines("", &[], &mut cuts), "");
    }

    /// PR-R8: mkvmerge works on the subtitles too, and nothing gives a line of theirs away but that it has no shape of
    /// mkvmerge's own.
    #[test]
    fn a_line_that_is_no_message_of_mkvmerge_stays_out() {
        let text = "#GUI#progress 45%\nZqline I never said that\n#GUI#progress 46% Zqline\n\n#GUI#error It failed.\n\
                    #GUI#warning One track is empty.\nError: It failed.\nWarning: Late.\nProgress: 7%\nProgress: Zq\n";
        let mut cuts = Cuts::default();
        let clean = last_lines(text, &[], &mut cuts);
        let kept = "#GUI#progress 45%\n#GUI#error It failed.\n#GUI#warning One track is empty.\nError: It failed.\n\
                    Warning: Late.\nProgress: 7%\n";
        assert_eq!((clean.as_str(), cuts.unknown), (kept, 3));
    }

    /// `copy_lines` of one text with these private names, and what it counted.
    fn copied(text: &str, private: &[&str]) -> (String, Cuts) {
        let private: Vec<String> = private.iter().map(|name| name.to_string()).collect();
        let mut cuts = Cuts::default();
        (copy_lines(text, &private, &mut cuts), cuts)
    }

    /// FM-15: a line of FFmpeg's that says what went wrong goes in, behind the parts that wrote it, and loses what is
    /// private. A part's name holds slashes, which are no path.
    #[test]
    fn what_ffmpeg_says_went_wrong_goes_in_without_what_is_private() {
        let text = "[in#0/matroska,webm @ 0x55d1] [warning] odd packet in D:\\Zqstage\\Zq Film\\title_t00.mkv\r\n\
                    [out#0/matroska @ 000001f5a3b0] [error] Error writing trailer: Input/output error\n\
                    [vist#0:0/h264 @ 0x1] [dec:h264 @ 0x2] [error] no frame\n\
                    [error] Could not open \\\\zqnas\\Zqshare\\x.partial\n\
                    [fatal] Conversion failed for Zqpers\n\
                    [panic] Assertion failed\n";
        let kept = "[in#0/matroska,webm @ 0x55d1] [warning] odd packet in [cut]\n\
                    [out#0/matroska @ 000001f5a3b0] [error] Error writing trailer: Input/output error\n\
                    [vist#0:0/h264 @ 0x1] [dec:h264 @ 0x2] [error] no frame\n\
                    [error] Could not open [cut]\n\
                    [fatal] Conversion failed for [cut]\n\
                    [panic] Assertion failed\n";
        assert_eq!(copied(text, &["Zqpers"]), (kept.to_string(), Cuts { paths: 2, names: 1, unknown: 0 }));
    }

    /// FM-15: info and verbose lines are left out without a count, but for the counts of FM-R16, which hold numbers
    /// only and stand behind the rest. A line of any other form counts as unknown.
    #[test]
    fn of_ffmpegs_other_lines_only_the_counts_go_in() {
        let read = "[in#0/matroska,webm @ 0x1] [verbose]   Input stream #0:1 (audio): 5 packets read (30 bytes); \n";
        let muxed = "[out#0/matroska @ 0x2] [verbose]   Output stream #0:0 (video): 7 packets muxed (40 bytes); \n";
        let left_out = "[info]   Stream #0:1(eng): Audio: ac3\n\
            [info]       title           : Input stream #0:1 (audio): 5 packets read (3 bytes); \n\
            [verbose]   Output stream #0:0 (video): 7 packets muxed (40 bytes); Zqline\n\
            [verbose]   Output stream #0:0 (Zqline): 7 packets muxed (40 bytes); \n\
            [verbose] \n\
            \n";
        let unknown = "Zqline I never said that\n[debug] Zqline\n[trace] Zqline\n[Zq made up @ 0x1] [error] Zqline\n\
            [Zq @ here] [verbose]   Input stream #0:1 (audio): 5 packets read (30 bytes); \n";
        let text = format!("{read}{left_out}{unknown}{muxed}[error] it failed\n");
        let cuts = Cuts { unknown: 5, ..Cuts::default() };
        assert_eq!(copied(&text, &[]), (format!("[error] it failed\n{read}{muxed}"), cuts));
    }

    /// The engine keeps FFmpeg's bytes as they came. A letter that is not whole, in the name of a track or where FFmpeg
    /// was killed, takes its own line out, whatever its form, and no other.
    #[test]
    fn a_line_of_ffmpegs_that_is_not_utf8_stays_out_alone() {
        let text = String::from_utf8_lossy(b"[info]       title           : Zqline \xe2\x80\n\
            [error] Error writing trailer: Input/output error\n[error] Zqline \xff\n\
            [verbose]   Input stream #0:1 (audio): 5 packets read (30 bytes); \n[error] Zqline \xc3").into_owned();
        let kept = "[error] Error writing trailer: Input/output error\n\
            [verbose]   Input stream #0:1 (audio): 5 packets read (30 bytes); \n";
        assert_eq!(copied(&text, &[]), (kept.to_string(), Cuts { unknown: 3, ..Cuts::default() }));
    }

    /// FM-15: FFmpeg's report of a copy can fill the end of its record, so the last 20 are of the lines that say what
    /// went wrong, and every count stays.
    #[test]
    fn the_last_twenty_of_what_ffmpeg_says_went_wrong_go_in() {
        let wrong: String = (1..=30).map(|n| format!("[error] line {n}\n[info] noise\n")).collect();
        let counts = "[verbose]   Input stream #0:0 (video): 1 packets read (2 bytes); \n".repeat(25);
        let kept: String = (11..=30).map(|n| format!("[error] line {n}\n")).collect();
        assert_eq!(copied(&format!("{wrong}{counts}"), &[]).0, format!("{kept}{counts}"));
    }

    /// MakeMKV ends each message with a quote. What stands after it is none of its text.
    #[test]
    fn a_message_with_more_text_after_its_end_stays_out() {
        let mut cuts = Cuts::default();
        for line in [
            r#"MSG:1005,0,1,"MakeMKV v2.0.0 started","%1 started","MakeMKV v2.0.0" Zqline I never said that"#,
            r#"MSG:5011,0,0,"Operation successfully completed","Operation successfully completed" Zqline"#,
        ] {
            assert_eq!(makemkv(line, &mut cuts), "", "{line}");
        }
        assert_eq!(cuts, Cuts { unknown: 2, ..Cuts::default() });
    }

    /// `split_fields` joins what stands between a closing quote and the next comma to the text before it. MakeMKV
    /// writes nothing there, and a `"` inside a text only as `\"`.
    #[test]
    fn a_message_with_more_text_after_a_quote_loses_its_texts() {
        for line in [
            r#"MSG:5011,0,0,"Operation successfully completed","Operation successfully completed" said "no""#,
            r#"MSG:5011,0,0,"Operation successfully completed","Operation successfully completed"" said no""#,
            r#"MSG:5011,0,0,"Operation successfully completed" said "no","Operation successfully completed""#,
            r#"MSG:5011,0,0,"Operation successfully completed",Zqline "Operation successfully completed""#,
        ] {
            let mut cuts = Cuts::default();
            let clean = makemkv(line, &mut cuts);
            assert_eq!(clean, "MSG:5011,0,0,\"[cut]\",\"[cut]\"\n", "{line}");
            assert_eq!(cuts, Cuts { unknown: 1, ..Cuts::default() }, "{line}");
        }
        let line = r#"MSG:4007,0,1,"DTS removed","%1 removed","DTS" said "no""#;
        assert_eq!(makemkv(line, &mut Cuts::default()), "MSG:4007,0,1,\"[cut]\",\"[cut]\",\"[cut]\"\n");
    }

    /// Every message in the public corpus is in the form that its fields give back, so none loses its format for its
    /// form. The other lines are as MakeMKV writes a quote and a backslash inside a text.
    #[test]
    fn a_message_as_makemkv_writes_it_keeps_its_format() {
        let mut messages = 0;
        // How many formats of each message are lost, by its number.
        let mut lost: BTreeMap<String, usize> = BTreeMap::new();
        for (_, text) in public_texts() {
            for line in universal_lines(&text).into_iter().filter(|line| line.starts_with("MSG:")) {
                let format = |line: &str| split_fields(line).get(4).cloned();
                let (before, after) = (format(line), format(robot(line).0.trim_end()));
                if after != before && before.is_none_or(|before| is_fixed_text(&before)) {
                    let number = line["MSG:".len()..].split(',').next().unwrap_or_default();
                    *lost.entry(number.to_string()).or_default() += 1;
                }
                messages += 1;
            }
        }
        assert!(lost.is_empty(), "{lost:?}");
        assert!(messages > 1000, "{messages}");
        for line in [
            r#"MSG:5011,0,0,"The \"main\" title is done","The \"main\" title is done""#,
            r#"MSG:4007,0,1,"Track (\"core\") removed: DTS","Track (\"core\") removed: %1","DTS""#,
        ] {
            assert_eq!(robot(line), (format!("{line}\n"), Cuts::default()));
        }
        // A folder is cut from its message, and the format stays.
        let line = r#"MSG:5014,0,2,"Saving 1 titles into \"D:\\Zq\"","Saving %1 titles into \"%2\"","1","D:\\Zq""#;
        let kept = r#"MSG:5014,0,2,"Saving [cut] titles into \"[cut]\"","Saving %1 titles into \"%2\"","[cut]""#;
        let kept = format!("{kept},\"[cut]\"");
        assert_eq!(robot(line), (format!("{kept}\n"), Cuts { paths: 1, unknown: 1, ..Cuts::default() }));
    }

    /// A path whose backslashes are not doubled loses them when the line is read. It must not come through as a phrase.
    #[test]
    fn a_path_that_lost_its_backslashes_is_no_phrase() {
        for code in [2003, 4007] {
            let line = format!(r#"MSG:{code},0,1,"Error 'C:\Zq\x'","Error '%1'","C:\Zq\x""#);
            let clean = makemkv(&line, &mut Cuts::default());
            assert_eq!(clean, format!("MSG:{code},0,1,\"[cut]\",\"[cut]\",\"[cut]\"\n"), "{line}");
        }
    }
}
