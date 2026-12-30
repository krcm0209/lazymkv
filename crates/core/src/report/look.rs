//! The last look at a finished report (PR-R2). It knows nothing of the tables and the cleaners: it reads the finished
//! text and searches it for the private values of this PC, for TMDb's texts, and for the shapes of paths, keys and
//! addresses. It repairs nothing; what it finds costs the part it stands in. So that a mistake of the first net is not
//! made here too, the search shares no pattern, no list and no helper with `lines`, `values` and `tables`. One list is
//! theirs: `KNOWN_CUTS` of `values`. It serves only to gather the names of cuts that a person typed, for
//! `Private::for_sentences`; the search never sees them.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::LazyLock;

use regex::{Regex, RegexBuilder};
use serde_json::Value;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

use super::values::KNOWN_CUTS;
use super::{JobFiles, ThisPc};
use crate::lang::B_TO_T;
use crate::naming::{edition_label, episode_title, sanitise};

/// What the last look found (PR-R2): the kind of the value and never the value. `Display` gives it in words. When a
/// text holds more than one kind, `look` names the first of this list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Found {
    /// The name of a user of Windows, macOS or Linux.
    UserName,
    /// The name of this PC.
    ComputerName,
    /// A folder, a program, a server or a share that belongs to this PC or stands in the settings.
    Folder,
    /// The shape of a path.
    Path,
    /// The shape of a key.
    Key,
    /// The shape of a web, e-mail or network address.
    Address,
    /// A title or a name of an episode that TMDb gave.
    TmdbText,
}

impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Found::UserName => "the name of a Windows user",
            Found::ComputerName => "the name of this PC",
            Found::Folder => "a folder or a program of this PC",
            Found::Path => "a path",
            Found::Key => "a key",
            Found::Address => "an address",
            Found::TmdbText => "a title or a name from TMDb",
        })
    }
}

/// The private values of one job on one PC, made ready for the search (PR-R2). `private_values` makes it.
#[derive(Clone, Debug, Default)]
pub struct Private {
    /// What `for_sentences` gives.
    sentences: Vec<String>,
    /// The names and texts to search.
    phrases: Vec<Phrase>,
    /// The numbers of the phrases that start with a word.
    by_word: HashMap<String, Vec<usize>>,
    /// The folders and programs that have more than one part, as one pattern.
    folders: Option<Regex>,
    /// The disc's own names, folded.
    own: Vec<String>,
    /// Where an IPv4 address stands in one of the disc's own names.
    own_addresses: Vec<Place>,
}

impl Private {
    /// The values that `lines::sentence` cuts from free text (PR-R6): the names of this PC and of its users, the
    /// folders and programs that are whole paths, all of TMDb's texts, and the names of cuts that a person typed. A
    /// folder that is not a whole path is not among them, since a share or a folder is often called `video`.
    pub fn for_sentences(&self) -> &[String] {
        &self.sentences
    }
}

/// A place in one of the disc's own names: the number of the name, and the byte in it.
type Place = (usize, usize);

/// One name or text to search.
#[derive(Clone, Debug)]
struct Phrase {
    /// The text, folded and `trimmed`. It has a letter or a digit.
    text: String,
    /// What it is.
    kind: Found,
    /// Whether it counts only as a part of a path (PR-R4).
    only_in_path: bool,
    /// Where it stands in the disc's own names (PR-R4).
    own: Vec<Place>,
    /// Whether each of its words is a word of the name too, for `names_this_pc`. Not so for a name that a path ends
    /// in, which can have ordinary words after it.
    gives_words: bool,
}

/// How many letters or digits a hint of `names_this_pc` needs to be found inside other words.
const RUN_TOGETHER_MIN: usize = 5;

/// How many characters one of TMDb's texts needs to be searched: a shorter one is too often a plain word.
const TMDB_MIN: usize = 8;

/// How many characters a program's name or an agent's option needs to be searched outside of paths.
const PROGRAM_MIN: usize = 8;

/// How many characters of a name of the disc the report writes.
const OWN_MAX: usize = 200;

/// What stands for bytes that were not UTF-8, in the place of a letter or a quote. It is no part of a word here, since
/// nothing says which of the two it was.
const LOST: char = char::REPLACEMENT_CHARACTER;

/// The two characters that part a path.
const SLASHES: [char; 2] = ['\\', '/'];

/// The folders beside those of the users under `\Users\`, folded. They say nothing of a person.
const EVERYONES: [&str; 5] = ["public", "default", "all users", "default user", "shared"];

/// The folders at the top of a disc, folded. A path that starts with one is a path on the disc.
const DISC_ROOTS: [&str; 4] = ["bdmv", "video_ts", "certificate", "aacs"];

/// The attributes of the disc, of a title and of a stream that MakeMKV's line can carry into a report, by MakeMKV's
/// numbers. They are the first net's three lists, written here again, since the look shares none with it (PR-R2).
const OWN_DISC_CODES: &[u32] = &[1, 2, 28, 29, 30, 31, 32, 33, 49];
const OWN_TITLE_CODES: &[u32] = &[2, 8, 9, 10, 11, 16, 24, 25, 26, 27, 28, 29, 30, 31, 33, 49];
const OWN_STREAM_CODES: &[u32] = &[
    1, 2, 3, 4, 5, 6, 7, 13, 14, 17, 18, 19, 20, 21, 22, 28, 29, 30, 31, 33, 34, 38, 39, 40, 41, 42,
];

/// The words that lazymkv and MakeMKV write themselves, folded and in order.
pub(super) const OWN_WORDS: &[&str] = &[
    "aac", "about", "above", "absent", "ac3", "access", "action", "actions", "activated", "activation", "added",
    "addendum", "address", "addresses", "adl", "after", "again", "against", "agent", "aist", "aligned", "alignment",
    "alike",
    "all", "alone", "ambiguous", "among", "analysis", "and", "another", "answered", "answers", "anyone", "aost",
    "apart",
    "appears", "application", "apply", "approve", "approved", "are", "areas", "armripagain", "aside", "asked", "asking",
    "aspectratio", "assigned", "assuming", "atmos", "attachment", "attempt", "attempting", "attempts", "audio",
    "audiotype",
    "automatic", "available", "avc", "awaitinglookup", "awaitingmakemkv", "awaitingnetwork", "awaitingshare",
    "awaitingspace", "awaitingtool", "away", "backing", "backup", "based", "bda", "bdmt", "bdmv", "because", "been",
    "before", "began", "beginning", "beside", "blocks", "bluray", "both", "bps", "bug", "bup", "bus", "but", "bytes",
    "calculated", "called", "calls", "can", "candidate", "candidates", "cannot", "caption", "captions", "case", "cell",
    "cells", "centre", "change", "changed", "channel", "channels", "chapters", "characters", "check", "checked",
    "checking", "checkspace", "checksum", "checksums", "chev", "choice", "choices", "choose", "cinema", "cinfo",
    "class", "clean", "cleaned", "cleaning", "clip", "clips", "closed", "code", "codec", "collision", "collisions",
    "colour", "combined", "comes", "command", "commands", "comment", "commentaries", "commentary", "comments",
    "compare", "compared", "complete", "completed", "complex", "computer", "concealed", "confidence", "confidences",
    "confirmed", "confirms", "connection", "container", "contains", "content", "contenthash", "continue", "continuous",
    "control", "conversion", "converted", "copied", "copy", "copydisc", "copydone", "copyfailed", "copying",
    "copyright", "core",
    "corrections", "correlation", "corrupt", "corrupted", "could", "count", "counts", "cross", "cue", "cues",
    "currently", "cut", "cuts", "data", "database", "dataset", "date", "day", "days", "deaf", "debug", "decide",
    "decided", "decision", "decisiondone", "decisionfailed", "declared", "decrypt", "decrypted", "decryption",
    "default", "delete", "deleted", "deletedscene", "deletejobdata", "deletepartialfile", "derived", "described",
    "describes", "description", "dest", "detail", "detected", "device", "devices", "dialogue", "did", "diff",
    "differ", "differences", "different", "digital", "digitally", "direct", "director", "directory", "disabled",
    "disc", "discard", "discarded",
    "discdb", "dischash", "discid", "discinfo", "disclib", "discs", "discunfinished", "display", "displaysize",
    "disposition", "does", "dolby", "done", "down", "download", "downloading", "downmix", "drive", "driveincapable",
    "drives", "drop", "dropped", "dropping", "drv", "dts", "dubs", "due", "dump", "duplicate", "duration", "dvd",
    "eac3", "each", "earlier", "edition", "effects", "eject", "ejected", "ejectfailed", "empty", "emptycopydirectory",
    "emptytitledirectory", "enabled", "encountered", "encrypted", "encryption", "end", "eng", "engine", "enginerestart",
    "english", "enough", "enter", "envelope", "episode", "episodes", "equal", "error", "errors", "evaluate",
    "evaluation", "event", "events", "every", "everything", "evidence", "exact", "exe", "existing", "exists", "exit",
    "expected", "experiment", "expired", "express", "extra", "extract", "extractfailed", "extracting",
    "extractsubtitleevidence", "extracttitle", "extras", "facts", "fail", "failed", "failure", "fake", "fallback",
    "false", "family", "far", "fatal", "fault", "feature", "features", "featurette", "fewer", "ffmpeg", "ffprobe",
    "file",
    "filecollided", "filed", "filedone", "filefailed", "filename", "filephaseslot", "files", "fileverified",
    "fileverifyfailed", "filing", "film", "finds", "fingerprint", "fingerprintdone", "fingerprinted",
    "fingerprintfailed",
    "finished", "firmware", "first", "flac", "flag", "flagged", "flags", "folder", "folders", "for", "forced",
    "foreign", "form", "format", "found", "frame", "frames", "fre", "free", "from", "full", "functionality", "further",
    "future", "gap", "gaps", "generated", "generic", "get", "github", "give", "gives", "globaldiscid", "got", "group",
    "groups", "h264", "h265", "half", "harddrive", "has", "hash", "hashed", "have", "hdmv", "header", "hearing", "held",
    "here", "hevc", "high", "hold", "holdforreview", "holds", "host", "hosts", "how", "html", "identical", "identify",
    "identity", "ifo", "ignored", "illegal", "imdb", "impaired", "incomplete", "incorrect", "index", "initial", "input",
    "inserted", "inspecting", "installation", "installed", "instead", "insufficient", "integrity", "interface",
    "interrupted", "into", "invalid", "inverted", "issue", "issues", "item", "its", "jar", "java", "jellyfin", "job",
    "json", "jsonl", "judge", "judged", "karaoke", "keep", "kept", "key", "keys", "kind", "know", "known", "label",
    "labels", "lacks", "lag", "lang", "language", "languagecode", "languages", "large", "largest", "last", "latest",
    "layout",
    "lazymkv", "leave", "left", "length", "lengths", "less", "letters", "level", "levels", "library", "libredrive",
    "licence",
    "licencemessage", "license", "like", "limited", "line", "lines", "list", "listed", "listing", "lists", "loaded",
    "loading", "locale", "locate", "located", "location", "log", "logging", "long", "longest", "look", "looks",
    "lookup", "lookupanswered", "lookuppending", "lookups", "lookupunavailable", "lossless", "lossy", "lost", "low",
    "lpcm", "m2ts", "machine", "made", "main", "mainmovie", "makemenumap", "makemkv", "makemkvchanged", "makemkvcon",
    "malformed", "many", "map", "markers", "marks", "master", "match", "matching", "matroska", "maximum", "may", "md5",
    "measured", "measurements", "measures", "mechanism", "media", "mediaarrived", "median", "mediareaderror",
    "mediaremoved", "medium", "menu", "message", "messages", "meta", "minimum", "minutes", "mismatches", "misnumbered",
    "missing", "mix", "mixdown", "mkvmerge", "mlp", "mmcp", "mode", "mono", "more", "moved", "movie", "movies", "mpeg",
    "mpegh", "mpls", "msg", "multiple", "multiplex", "music", "must", "muxed", "name", "named", "names", "naming",
    "nav", "need",
    "needed", "needs", "needsmakemkvupdate", "needsnetwork", "needsreview", "neither", "network", "networkneeded",
    "networkretry", "never", "new", "newer", "next", "nobody", "none", "not", "note", "notes", "nothing", "notify",
    "null", "number", "numbers", "object", "occupy", "occurred", "ocr", "odd", "off", "offset", "old", "one", "only",
    "open", "opened", "opening", "operation", "optical", "option", "order", "ordinary", "original", "other", "out",
    "outcome", "output", "over", "overlap", "overlapping", "overridden", "overrides", "overwrite", "own", "owner",
    "pack", "packet", "packets", "padding", "pairing", "pairs", "parent", "parse", "parsing", "part", "partial",
    "parts", "pass", "passes", "patch", "path", "paths", "patient", "pattern", "pcm", "peer", "pending", "period",
    "pgs", "phrase", "picture", "piece", "pieces", "place", "placed", "plain", "plan", "plandone", "planfailed",
    "planned", "plausible",
    "playlist", "playlists", "please", "plex", "plus", "point", "position", "posix", "possible", "preceding", "present",
    "previous", "printed", "private", "probe", "probedone", "probefailed", "problem", "process", "processed",
    "processing", "profile", "profiles", "program", "programme", "programs", "progress", "progressive", "properties",
    "protected", "protection", "pts", "public", "purchase", "quality", "queries", "question", "ran", "rank", "ranked",
    "rate", "raw", "reached", "read", "readable", "reading", "reads", "real", "reason", "reasons", "recommended",
    "reconcile", "record", "recordnote", "recovered", "reference", "refinalise", "refreshidentity", "region",
    "registration", "regular", "related", "release", "remaining", "remembered", "removed", "remux", "remuxdone",
    "remuxfailed", "remuxing", "repeated", "replace", "replaced", "replay", "report", "reports", "request", "required",
    "rescan", "resolution", "restart", "restrictions", "result", "results", "resumed", "retail", "retry", "reverse",
    "review", "reviewapproved", "reviewdiscarded", "reviewed", "reviews", "revoked", "right", "rip", "ripagain",
    "ripping", "riptitle", "ripverified", "rivals", "role", "room", "row", "rows", "rule", "rules", "run", "runscan",
    "runtime",
    "same", "save", "saved", "saving", "say", "says", "scan", "scandone", "scanfailed", "scanned", "scanning", "scene",
    "scope", "scrambled", "scsi", "sdh", "search", "season", "second", "secondary", "seconds", "section", "sector",
    "sectors", "seek", "segment", "segmentmap", "segments", "selection", "send", "sent", "sentences", "serial",
    "series", "server", "session", "sessions", "set", "setting", "settings", "settle", "setup", "share", "shareback",
    "sharelost", "shares", "shareware", "short", "should", "shows", "side", "signature", "silent", "simple", "simpler",
    "since", "sinfo", "single", "sist", "size", "skew", "skip", "skipped", "slow", "slug", "small", "smi", "software",
    "some",
    "something", "sorry", "sost", "sound", "source", "sourcefile", "space", "spacefreed", "spaceok", "spaceshort",
    "speakers",
    "special", "speech", "speed", "spoken", "staging", "stalled", "stands", "start", "started", "starttimer", "state",
    "status", "stay", "stays", "stderr", "stdout", "step", "stereo", "still", "stop", "stopped", "stream", "streamhash",
    "streams", "structure", "sub", "subrip", "subs", "subset", "subtitle", "subtitled", "subtitles", "successful",
    "successfully", "such", "suggested", "summary", "support", "supported", "surround", "swapped", "sync", "system",
    "table", "tag", "tagged", "tags", "take", "taken", "tcount", "tell", "tenths", "terminate", "text", "than", "that",
    "the", "theatrical", "thediscdb", "their", "them", "then", "there", "therefore", "these", "they", "this", "tier",
    "time", "timed", "times", "timestamp", "timing", "tinfo", "title", "titleextracted", "titleripfailed",
    "titleripped", "titles", "titleunreadable", "titleverified", "titleverifyfailed", "tmdb", "tmp", "too", "took",
    "tool", "toolfound", "toolmissing", "tools", "track", "tracks", "trailer", "transcript", "transfer", "transitions",
    "transport", "tray", "treat", "treated", "trial", "true", "truehd", "truncated", "trying", "tsv", "tuning",
    "turned", "twice", "twin", "two", "txt", "type", "typed", "uhd", "unable", "unavailable", "unchecked", "unclear",
    "uncorrectable", "und", "unit", "unknown", "unlisted", "unlock", "unmatched", "unread", "unreadable", "unsupported",
    "until", "untitled", "upc", "update", "updated", "upgrade", "urn", "useful", "user", "users", "using", "utf",
    "valid", "value", "values", "verbose", "verdict", "verdicts", "verified", "verify", "verifyfile", "version",
    "versionmessage",
    "very", "veto", "video", "vist", "vob", "vobsub", "vobus", "volume", "vost", "vts", "wait", "waitfordisc",
    "waiting",
    "want",
    "wanted", "warning", "was", "watched", "webhook", "webm", "were", "what", "when", "where", "which", "while",
    "whole", "why",
    "will", "win", "window", "windows", "with", "word", "wordlike", "words", "work", "working", "would", "write",
    "writes", "writing", "written", "wrong", "wrote", "x64", "x86", "xml", "xmlns", "year", "yes", "you", "your",
    "zero",
];

/// A pattern of this module.
fn shape(text: &str) -> Regex {
    Regex::new(text).expect("the last look's patterns are valid")
}

/// The folder of a user, with the name after it and the slash that ends it, if one does.
static HOME: LazyLock<Regex> =
    LazyLock::new(|| shape(r#"(?i)[\\/](?:users|home)[\\/]+([^\\/:*?"<>|\r\n\t]{1,80})([\\/])?"#));

/// The names of the files with MakeMKV's output about the disc, each as a whole: `rip-stopped-1.txt.makemkv-debug.txt`
/// is none of them.
static MAKEMKV_OUTPUT: LazyLock<Regex> = LazyLock::new(|| {
    shape(r"^(?:(?:copy-)?(?:scan|rescan-[0-9]+)|backup|t[0-9]+-[^/]+/(?:rip|extract)(?:-stopped-[0-9]+)?)\.txt$")
});

/// The name in a `bdmt` file.
static BDMT_NAME: LazyLock<Regex> = LazyLock::new(|| shape(r"(?is)<(?:\w+:)?name\b[^>]*>(.*?)</"));

/// Every shape of a path but the two below, in a folded text: a drive, a server, `file:`, the folders where private
/// things lie on macOS and Linux, and the home folder.
static PATHS: LazyLock<Regex> = LazyLock::new(|| {
    shape(
        r#"(?x) (?:^|[^\w]) [a-z]: (?: / | \\ (?:[^"]|$) )
        | \\\\ [^\s"'\\=]
        | (?:^|[^\w]) file: [^\s"\[\\]
        | [\\/] (?:users|home|volumes|mnt|private|tmp|var) [\\/]
        | (?:^|[^\w~.]) ~ [\\/]"#,
    )
});

/// Two slashes with a name after them, and the scheme of an address before them. Without a scheme they count only when
/// no letter or digit stands right before them: a disc can be called `.hack//SIGN`.
static TWO_SLASHES: LazyLock<Regex> =
    LazyLock::new(|| shape(r#"(?:\b([a-z][a-z0-9+.-]*):)?//[^\s/"'<>\\]"#));

/// A word that starts with a slash and has two parts or more; the first part is a group.
static TWO_PARTS: LazyLock<Regex> =
    LazyLock::new(|| shape(r#"(?:^|[\s"'`(\[{=,;|>])/([^\s/"'<>\\]+)/[^\s/"'<>]"#));

/// A `\` before a letter or a digit, in a text without escapes or whose escapes are read: a path without its start.
static BACKSLASH: LazyLock<Regex> = LazyLock::new(|| shape(r"\\[\w\x{FFFD}]"));

/// MakeMKV's key.
static MAKEMKV_KEY: LazyLock<Regex> = LazyLock::new(|| shape(r"(?:^|[^\w])[tm]-[a-z0-9_@]{40,}"));

/// A token in three parts, as many services give one. It counts from 40 characters on.
static TOKEN: LazyLock<Regex> = LazyLock::new(|| shape(r"eyj[\w-]*\.[\w-]+\.[\w-]*"));

/// An e-mail address. The end of its host is letters, so `Main10@L5.1` is none.
static MAIL: LazyLock<Regex> = LazyLock::new(|| shape(r"[\w.+-]@(?:[\w-]+\.)+\p{L}{2,}"));

/// Numbers with a dot between them.
static DOTTED: LazyLock<Regex> = LazyLock::new(|| shape(r"[0-9]+(?:\.[0-9]+)+"));

/// What stands in every report and is no hit: the made-up folders of the settings, and MakeMKV's own addresses, which
/// its messages about the licence give.
static HARMLESS: LazyLock<Regex> = LazyLock::new(|| {
    shape(
        r"(?x) /report/(?:staging|movies|shows|tuning)
        | https?://(?:[a-z0-9-]+\.)*makemkv\.com(?:[/?\#][\w./?&=%\#+~-]*)?",
    )
});

// ---------------------------------------------------------------------- the search

/// What of the private values, or of the shapes of paths, keys and addresses, a text still holds; None when it holds
/// nothing (PR-R2). It reads the text as it stands, and once more with its escapes read (`\\` as `\`, `\"`, `\n` and
/// `\u00e9`), so a value inside JSON or MakeMKV's output is found too. One of the disc's own names excuses a name, one
/// of TMDb's texts and an IPv4 address inside it, but only where it is a whole value (PR-R4). It never excuses a path,
/// a key or another address. In a text that was not UTF-8 a value is found also with U+FFFD in the place of its letters
/// outside ASCII.
///
/// In a text that is neither JSON nor MakeMKV's output a `\` starts no escape: `look_plain` is for those.
pub fn look(text: &str, private: &Private) -> Option<Found> {
    let plain = found_in(&folded(text), private);
    let escaped = text.contains('\\').then(|| folded(&with_escapes_read(text)));
    let read = escaped.and_then(|text| {
        let rest = BACKSLASH.is_match(&text).then_some(Found::Path);
        found_in(&text, private).into_iter().chain(rest).min()
    });
    plain.into_iter().chain(read).min()
}

/// `look` for a text without escapes, where `Zqshare\films` is a path and holds no `\f`.
pub fn look_plain(text: &str, private: &Private) -> Option<Found> {
    let path = BACKSLASH.is_match(&folded(text)).then_some(Found::Path);
    look(text, private).into_iter().chain(path).min()
}

/// The first kind of `Found` that a folded text holds.
fn found_in(text: &str, private: &Private) -> Option<Found> {
    let text = &without_harmless(text);
    let mut found: Vec<Found> = Vec::new();
    each_phrase(text, private, |phrase, start, token| {
        let end = start + phrase.text.len();
        if (!phrase.only_in_path || in_path(text, token, start, end)) && !is_own(text, start, &phrase.own, private) {
            found.push(phrase.kind);
        }
    });
    if private.folders.as_ref().is_some_and(|folders| folders.is_match(text)) {
        found.push(Found::Folder);
    }
    if PATHS.is_match(text) || TWO_PARTS.captures_iter(text).any(|path| !DISC_ROOTS.contains(&&path[1])) {
        found.push(Found::Path);
    }
    for slashes in TWO_SLASHES.captures_iter(text) {
        let start = slashes.get(0).map_or(0, |found| found.start());
        let ends_a_name = text[..start].ends_with(|c: char| c.is_alphanumeric() || is_combining_mark(c));
        match slashes.get(1).map(|scheme| scheme.as_str()) {
            Some("http" | "https") => found.push(Found::Address),
            None if ends_a_name => {}
            _ => found.push(Found::Path),
        }
    }
    if MAKEMKV_KEY.is_match(text) || TOKEN.find_iter(text).any(|token| token.len() >= 40) {
        found.push(Found::Key);
    }
    if MAIL.is_match(text) || ipv4_addresses(text).any(|at| !is_own(text, at, &private.own_addresses, private)) {
        found.push(Found::Address);
    }
    found.into_iter().min()
}

/// Whether one of the disc's own names holds the name of a user or of this PC, which `look` excuses in it (PR-R4). It
/// decides only whether the command advises the small form, so it reads more widely than `look`: it finds a whole name
/// as `look` does, with `_` for a space as a disc's label has it, and also a hint of one (`hints`). A short hint counts
/// as a whole word, a run of letters or of letters and digits; a longer one, and one in a script without spaces, also
/// inside other words. A wrong yes costs a sentence. A name that `look` searches only in a path is an ordinary word,
/// and does not count.
pub(super) fn names_this_pc(name: &str, private: &Private) -> bool {
    let is_of_this_pc = |phrase: &Phrase| {
        !phrase.only_in_path && matches!(phrase.kind, Found::UserName | Found::ComputerName)
    };
    let text = folded(name);
    let mut found = false;
    for text in [&text, &folded(&name.replace('_', " "))] {
        each_phrase(text, private, |phrase, _, _| found |= is_of_this_pc(phrase));
    }
    let (run_on, plain) = (run_together(&text), without_accents(&text));
    // A short hint can hold a digit, as `pc7` of a PC `PC-7` does, so letters with digits make a word too.
    let with_digits = plain.split(|c: char| !c.is_alphanumeric() && c != LOST);
    let words: Vec<&str> = letter_runs(&plain).chain(with_digits).collect();
    // A short name of Windows, with its `~`, is six letters of a name and not a word of it.
    let names = private.phrases.iter().filter(|phrase| is_of_this_pc(phrase) && !phrase.text.contains('~'));
    found
        || names.flat_map(hints).any(|(hint, only_whole)| {
            if only_whole {
                words.contains(&hint.as_str())
            } else {
                run_on.contains(&hint)
            }
        })
}

/// A folded text without its accents.
fn without_accents(text: &str) -> String {
    text.chars().filter(|&c| !is_combining_mark(c)).collect()
}

/// The runs of letters of a text without accents. U+FFFD stands for a letter.
fn letter_runs(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphabetic() && c != LOST).filter(|word| !word.is_empty())
}

/// A folded text without its accents and without all that parts its words.
fn run_together(text: &str) -> String {
    text.chars().filter(|&c| c == LOST || (c.is_alphanumeric() && !is_combining_mark(c))).collect()
}

/// What of a user's or a PC's name already points to it, without accents: the whole name run together, and each of its
/// words where the phrase gives them. Each needs three letters or digits, or two in a script without spaces between
/// words; a word that lazymkv or MakeMKV writes points to nothing. With each, whether it counts only as a whole word.
fn hints(phrase: &Phrase) -> Vec<(String, bool)> {
    let plain = without_accents(&phrase.text);
    let words = letter_runs(&plain).filter(|_| phrase.gives_words).map(str::to_string);
    let hint = |hint: String| {
        // Composed, so that a syllable of Korean counts as one letter and not as its parts.
        let letters: Vec<char> = hint.nfc().filter(|c| c.is_alphanumeric()).collect();
        let unspaced = letters.iter().any(|&c| is_unspaced(c));
        let least = if unspaced { 2 } else { 3 };
        let counts = letters.len() >= least && OWN_WORDS.binary_search(&hint.as_str()).is_err();
        counts.then(|| (hint, !unspaced && letters.len() < RUN_TOGETHER_MIN))
    };
    words.chain([run_together(&plain)]).filter_map(hint).collect()
}

/// Calls `visit` for each of the phrases that stands in a folded text as whole words, with the place where it starts
/// and the place where its run of characters without a space, a quote or a bracket starts.
fn each_phrase<'a>(text: &str, private: &'a Private, mut visit: impl FnMut(&'a Phrase, usize, usize)) {
    if private.phrases.is_empty() {
        return;
    }
    let (mut word, mut last, mut token) = (None, ' ', 0);
    for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
        if let Some(start) = word.take_if(|_| !goes_on(last, c)) {
            for &number in private.by_word.get(&text[start..at]).into_iter().flatten() {
                let phrase = &private.phrases[number];
                let lead = phrase.text.find(is_word).unwrap_or_default();
                let Some(from) = start.checked_sub(lead) else { continue };
                let after = text.get(from..).and_then(|text| text.strip_prefix(phrase.text.as_str()));
                let end = phrase.text.chars().next_back().unwrap_or(' ');
                if after.is_some_and(|after| !after.chars().next().is_some_and(|next| goes_on(end, next))) {
                    visit(phrase, from, token);
                }
            }
        }
        last = c;
        if is_word(c) {
            word.get_or_insert(at);
        } else if c.is_whitespace() || matches!(c, '"' | '\'' | '`' | '<' | '>' | '(' | ')' | '[' | ']' | '{' | '}') {
            token = at + c.len_utf8();
        } else if matches!(c, '=' | ',' | ';' | '|') {
            token = at + 1;
        }
    }
}

/// Whether the words from `start` to `end` are a part of a path: beside a `\` that is no escape, right after `users/`
/// or `home/`, or beside a `/` in a run of characters that starts as a path does. `V_MPEG4/ISO/AVC` and `</b>` are no
/// paths, and a path on the disc is none here.
fn in_path(text: &str, token: usize, start: usize, end: usize) -> bool {
    let (before, after) = (&text[..start], &text[end..]);
    if before.ends_with(r"\\") || (before.ends_with('\\') && !text[start..].starts_with(is_escape)) {
        return true;
    }
    if after.strip_prefix('\\').is_some_and(|rest| rest.starts_with(|c| c == '\\' || (is_word(c) && !is_escape(c)))) {
        return true;
    }
    if before.strip_suffix('/').is_some_and(|before| before.ends_with("users") || before.ends_with("home")) {
        return true;
    }
    let run = &text[token..];
    let on_disc = run.strip_prefix('/').is_some_and(|run| {
        DISC_ROOTS.iter().any(|root| run.strip_prefix(root).is_some_and(|rest| !rest.starts_with(is_word)))
    });
    (before.ends_with('/') || after.starts_with('/'))
        && run.starts_with(['/', '~', '.'])
        && !on_disc
        && !text[..token].ends_with('<')
}

/// Whether what stands at `start` of a folded text lies inside one of the disc's own names, and that name is a whole
/// value there (PR-R4): between two `"`, which can both have a `\` before them, or between `<di:name>` and `</`, as in
/// a `bdmt` file. So a Danish track's `dan` does not excuse `by Dan` in a sentence. `places` says where the same thing
/// stands in the disc's names.
fn is_own(text: &str, start: usize, places: &[Place], private: &Private) -> bool {
    places.iter().any(|&(number, offset)| {
        let name = private.own[number].as_str();
        let Some(from) = start.checked_sub(offset) else { return false };
        let Some(after) = text.get(from..).and_then(|text| text.strip_prefix(name)) else { return false };
        let before = &text[..from];
        let in_quotes = if before.ends_with(r#"\""#) {
            after.starts_with(r#"\""#)
        } else {
            before.ends_with('"') && after.starts_with('"')
        };
        in_quotes || (before.ends_with("name>") && after.starts_with("</"))
    })
}

/// Where the IPv4 addresses of a folded text start: four numbers up to 255 with dots between them. A version after a
/// `v` is none.
fn ipv4_addresses(text: &str) -> impl Iterator<Item = usize> + '_ {
    let numbers = DOTTED.find_iter(text).filter(|run| {
        let before = &text[..run.start()];
        let is_version = before.strip_suffix('v').is_some_and(|before| !before.ends_with(is_word));
        run.as_str().split('.').count() == 4
            && run.as_str().split('.').all(|part| part.parse::<u8>().is_ok())
            && !is_version
    });
    numbers.map(|run| run.start())
}

/// A folded text with spaces for what is `HARMLESS`. It is not harmless when it goes on: `/report/movies/x` is a path
/// that nobody made up, and `makemkv.com.example` is another host.
fn without_harmless(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for found in HARMLESS.find_iter(text) {
        let mut after = text[found.end()..].chars();
        let goes_on = match (after.next(), after.next()) {
            (Some('.'), next) => next.is_some_and(is_word),
            (Some('\\'), next) => next.is_some_and(|c| c == '\\' || (is_word(c) && !is_escape(c))),
            (Some(c), _) => is_word(c) || matches!(c, '/' | '@' | ':' | '-'),
            (None, _) => false,
        };
        let goes_before = text[..found.start()].ends_with(|c| is_word(c) || matches!(c, '/' | '\\' | '.' | '~' | ':'));
        if !goes_on && !goes_before {
            out.push_str(&text[from..found.start()]);
            out.extend(std::iter::repeat_n(' ', found.len()));
            from = found.end();
        }
    }
    out.push_str(&text[from..]);
    out
}

// ---------------------------------------------------------------------- the text

/// Whether `c` belongs to a word: a letter, a digit, an accent or `_`.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || is_combining_mark(c)
}

/// Whether the word that `c` belongs to goes on with the character after it. In a script without spaces between words
/// nothing says where one ends, so each letter of it counts as a word, and each syllable of Korean, which a folded text
/// has in its parts. After U+FFFD no word goes on.
fn goes_on(c: char, next: char) -> bool {
    let parts = is_unspaced(c) || is_unspaced(next);
    let is_vowel = |c| matches!(c, '\u{1160}'..='\u{11a7}');
    let in_a_syllable = (matches!(c, '\u{1100}'..='\u{115f}') && is_vowel(next))
        || (is_vowel(c) && matches!(next, '\u{11a8}'..='\u{11ff}'));
    is_word(c) && is_word(next) && (!parts || is_combining_mark(next) || in_a_syllable)
}

/// Whether `c` is of a script that is written without spaces between words: Thai, Lao, Tibetan and Burmese; Khmer; the
/// scripts of Japanese and Chinese. Or of Korean, which joins its particles to a name: its parts and its syllables.
fn is_unspaced(c: char) -> bool {
    matches!(c, '\u{e00}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{3005}'..='\u{312f}' | '\u{31a0}'..='\u{31ff}')
        || matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
        || matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3131}'..='\u{318e}' | '\u{a960}'..='\u{a97c}')
        || matches!(c, '\u{ac00}'..='\u{d7fb}' | '\u{ffa0}'..='\u{ffdc}')
}

/// The first word of a folded text.
fn first_word(text: &str) -> &str {
    let text = text.trim_start_matches(|c| !is_word(c));
    let mut pairs = text.chars().zip(text.char_indices().skip(1));
    let end = pairs.find(|&(c, (_, next))| !goes_on(c, next));
    &text[..end.map_or(text.len(), |(_, (at, _))| at)]
}

/// Whether `c` stands after a `\` for a control character or for a number, in JSON.
fn is_escape(c: char) -> bool {
    matches!(c, 'n' | 'r' | 't' | 'b' | 'f' | 'u')
}

/// Whether `c` shows nothing and would only part a name: a control character, or a mark of no width.
fn is_invisible(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}' | '\u{feff}')
        || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}')
        || matches!(c, '\u{fe00}'..='\u{fe0f}')
}

/// A text for the search: small letters, an accent apart from its letter, one kind of apostrophe, one space for any
/// white space, one U+FFFD for any number of them, and nothing invisible. So a name is found in every spelling of its
/// letters.
pub(super) fn folded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let (ascii, after) = rest.split_at(rest.find(|c: char| !c.is_ascii()).unwrap_or(rest.len()));
        ascii.chars().for_each(|c| push_folded(&mut out, c));
        let (other, after) = after.split_at(after.find(|c: char| c.is_ascii()).unwrap_or(after.len()));
        other.nfkd().for_each(|c| push_folded(&mut out, c));
        rest = after;
    }
    out
}

/// Adds one character as `folded` writes it.
fn push_folded(out: &mut String, c: char) {
    if c.is_whitespace() {
        if !out.ends_with(' ') {
            out.push(' ');
        }
    } else if c == LOST {
        if !out.ends_with(LOST) {
            out.push(LOST);
        }
    } else if !is_invisible(c) {
        for c in c.to_lowercase() {
            match c {
                '‘' | '’' | 'ʼ' => out.push('\''),
                'ß' => out.push_str("ss"),
                'ς' => out.push('σ'),
                _ => out.push(c),
            }
        }
    }
}

/// The ways in which a private value can stand in a folded text: with its own letters, and as it stands in a text that
/// was not UTF-8, with U+FFFD for each letter outside ASCII, or for the accents alone where they stand apart.
fn spellings(value: &str) -> Vec<String> {
    let lost = |c: char| if c.is_ascii() { c } else { LOST };
    let composed: String = value.nfc().map(lost).collect();
    let apart: String = value.nfd().map(lost).collect();
    let mut out = vec![folded(value), folded(&composed), folded(&apart)];
    out.dedup();
    out
}

/// The lines of a text that hold a `\`, with the escapes of JSON and of MakeMKV's output read. Any other `\` stays.
fn with_escapes_read(text: &str) -> String {
    let mut out = String::new();
    for line in text.split('\n').filter(|line| line.contains('\\')) {
        let mut rest = line;
        while let Some(at) = rest.find('\\') {
            out.push_str(&rest[..at]);
            let after = &rest[at + 1..];
            let (read, length) = match after.chars().next() {
                Some(c @ ('\\' | '"' | '/')) => (c, 1),
                Some('n' | 'r' | 't' | 'b' | 'f') => (' ', 1),
                Some('u') => character(after).unwrap_or(('\\', 0)),
                _ => ('\\', 0),
            };
            out.push(read);
            rest = &after[length..];
        }
        out.push_str(rest);
        // No phrase goes from one of these lines to the next.
        out.push_str(" | ");
    }
    out
}

/// The character of `u00e9`, or of `ud83d\ude00` in two halves, and how long it is.
fn character(after: &str) -> Option<(char, usize)> {
    let unit = |text: &str| u16::from_str_radix(text.strip_prefix('u')?.get(..4)?, 16).ok();
    let first = unit(after)?;
    let second = after.get(5..).and_then(|rest| rest.strip_prefix('\\')).and_then(unit);
    let mut read = char::decode_utf16([first].into_iter().chain(second));
    match read.next()? {
        Ok(c) => Some((c, if c.len_utf16() == 2 { 11 } else { 5 })),
        Err(_) => Some((char::REPLACEMENT_CHARACTER, 5)),
    }
}

/// A folded text from its first letter, digit or U+FFFD to its last.
fn trimmed(text: &str) -> &str {
    text.trim_matches(|c| !is_word(c) && c != LOST)
}

/// How many letters, digits and other characters a folded text has, an accent not counted.
fn length(text: &str) -> usize {
    text.chars().filter(|c| !is_combining_mark(*c)).count()
}

// ---------------------------------------------------------------------- the values

/// The private values of a job on this PC (PR-R2, PR-R4, PR-R6): the names and folders of `pc`; the four folders, the
/// programs and the agent's command of `settings.json`; the name of every user whose folder stands in any file of the
/// job, also in one that stays out of the report; and TMDb's titles and names of episodes, as TMDb writes them and as
/// lazymkv's names of files do. The names that a person typed for a cut go only into `Private::for_sentences`.
pub fn private_values(files: &JobFiles, pc: &ThisPc) -> Private {
    let mut gathered = Gathered { own: own_names(files), ..Gathered::default() };
    gathered.take_names(files, pc);
    gathered.take_folders(files, pc);
    gathered.take_tmdb(files);
    gathered.take_typed(files);
    let mut seen = BTreeSet::new();
    gathered.sentences.retain(|text| !text.is_empty() && seen.insert(text.clone()));
    prepared(gathered)
}

/// The private values as they come out of the files, before `prepared` makes them ready for the search.
#[derive(Default)]
struct Gathered {
    /// As in `Private`.
    sentences: Vec<String>,
    /// The text of each phrase, with whether it counts only in a path, and what it is.
    phrases: BTreeMap<String, (bool, Found)>,
    /// A pattern for each folder and program that has more than one part.
    folders: BTreeSet<String>,
    /// The disc's own names, folded.
    own: BTreeSet<String>,
    /// The texts of the names whose end is known, so that each of their words is a word of the name.
    with_words: BTreeSet<String>,
}

impl Gathered {
    /// Adds a folded text to the search. One that is there already keeps the wider search. One of which nothing is left
    /// but U+FFFD says nothing, and is not searched.
    fn search(&mut self, text: &str, kind: Found, only_in_path: bool) {
        let text = trimmed(text);
        if text.contains(is_word) {
            let phrase = self.phrases.entry(text.to_string()).or_insert((only_in_path, kind));
            *phrase = (*phrase).min((only_in_path, kind));
        }
    }

    /// The names of the users and of the PC. The name of a user can have the PC's before it, as in `PC\user`.
    fn take_names(&mut self, files: &JobFiles, pc: &ThisPc) {
        let users = pc.user_names.iter().flat_map(|name| name.split(SLASHES)).map(|name| (name.to_string(), true));
        let texts = files.files.iter().flat_map(|(_, bytes)| [text_of(bytes), String::from_utf8_lossy(bytes)]);
        // A folder ends where its text ends, so a slash put after it says that a user's name there is whole.
        let in_folders = pc.folders.iter().flat_map(|folder| users_in(&format!("{folder}/")));
        let users = users.chain(in_folders).chain(texts.flat_map(|text| users_in(&text)));
        let users: Vec<(String, bool)> = users.collect();
        // `zqmac.local` is `zqmac` too.
        let computers = pc.computer_names.iter().flat_map(|name| [name, name.split('.').next().unwrap_or_default()]);
        let names = users.iter().map(|(name, ended)| (name.as_str(), Found::UserName, *ended));
        for (name, kind, ended) in names.chain(computers.map(|name| (name, Found::ComputerName, true))) {
            for text in spellings(name) {
                self.search(&text, kind, is_plain(trimmed(&text)));
                if ended {
                    self.with_words.insert(trimmed(&text).to_string());
                }
            }
            self.sentences.push(name.trim().to_string());
        }
        for short in users.iter().flat_map(|(name, _)| short_names(name)) {
            self.search(&short, Found::UserName, false);
        }
    }

    /// The folders and programs, each whole. A name of one part can be a plain word, such as `ffmpeg` or `films`: then
    /// it is searched only in a path.
    fn take_folders(&mut self, files: &JobFiles, pc: &ThisPc) {
        let settings = json(files, "settings.json").unwrap_or_default();
        let keys = [
            "staging_root",
            "movies_root",
            "tv_root",
            "tuning_root",
            "tool_paths",
            "menu_agent_command",
            "menu_agent_env",
        ];
        let set = keys.iter().flat_map(|key| strings(&settings[*key]));
        let folders = set.chain(pc.folders.iter().map(String::as_str));
        for (folder, text) in folders.flat_map(|folder| spellings(folder).into_iter().map(move |text| (folder, text))) {
            let parts: Vec<&str> = text.split(SLASHES).map(str::trim).filter(|part| !part.is_empty()).collect();
            let starts_as_path = text.starts_with(SLASHES) && !parts.is_empty();
            let has_drive = parts.first().is_some_and(|part| part.len() == 2 && part.ends_with(':'));
            let name = trimmed(&text);
            if !text.contains(is_word) {
                continue;
            }
            if starts_as_path || parts.len() > 1 {
                let start = if starts_as_path { r"[\\/]+" } else { "" };
                let escaped: Vec<String> = parts.iter().map(|part| regex::escape(part)).collect();
                self.folders.insert(format!("{start}{}", escaped.join(r"[\\/]+")));
                // A path without its start would take the start from a longer one in a sentence, and leave the rest.
                if starts_as_path || has_drive {
                    self.sentences.push(folder.trim().to_string());
                }
            } else if length(name) >= PROGRAM_MIN && !is_all_own(name) {
                self.search(name, Found::Folder, false);
                self.sentences.push(folder.trim().to_string());
            } else if !has_drive {
                self.search(name, Found::Folder, true);
            }
            // PR-R4: the names of a server and a share alone.
            if text.starts_with(r"\\") || text.starts_with("//") {
                parts.iter().take(2).for_each(|name| self.search(name, Found::Folder, true));
            }
        }
    }

    /// TMDb's texts, from its saved answers and from the copies in lazymkv's plan. The search leaves out the ordinary
    /// ones (`is_ordinary`).
    fn take_tmdb(&mut self, files: &JobFiles) {
        let mut texts: Vec<String> = Vec::new();
        for (name, bytes) in &files.files {
            if name.starts_with("tmdb") && name.ends_with(".json") {
                tmdb_texts(&parsed(bytes).unwrap_or_default(), &mut texts);
            } else if name == "state.json" || name.ends_with("decide.json") {
                let file = parsed(bytes).unwrap_or_default();
                plan_texts(file.pointer("/plan/plan").unwrap_or(&file["plan"]), &mut texts);
            }
        }
        for text in texts {
            for text in [sanitise(&text, true), episode_title(&text), text] {
                for phrase in spellings(&text) {
                    let phrase = trimmed(&phrase);
                    if length(phrase) >= TMDB_MIN && !is_ordinary(phrase) {
                        self.search(phrase, Found::TmdbText, false);
                    }
                }
                self.sentences.push(text);
            }
        }
    }

    /// The names of cuts that a person typed (PR-R10), for the sentences alone. The search leaves them to the tables: a
    /// name like `The Long Cut` can stand in the names of the disc's tracks too.
    fn take_typed(&mut self, files: &JobFiles) {
        for file in ["state.json", "review.json", "remembered.json", "transitions.jsonl"] {
            let bytes = files.files.iter().find(|(name, _)| name == file).map(|(_, bytes)| bytes.as_slice());
            let text = text_of(bytes.unwrap_or_default());
            let values: Vec<&str> = if file.ends_with(".jsonl") { text.lines().collect() } else { vec![&text] };
            for value in values.into_iter().filter_map(|text| parsed(text.as_bytes())) {
                let mut typed = Vec::new();
                strings_under(&value, "edition", &mut typed);
                // A review also holds the word that the user gave: `cut <name>`.
                let reviews = value["reviews"].as_array().into_iter().flatten();
                let words = reviews.filter_map(|review| review["named"].as_object()).flat_map(|named| named.values());
                typed.extend(words.filter_map(|word| word.as_str()?.strip_prefix("cut ")).map(str::trim));
                for name in typed {
                    let is_known = KNOWN_CUTS.iter().any(|cut| cut.eq_ignore_ascii_case(name));
                    if !is_known && !self.own.contains(folded(name).trim()) {
                        self.sentences.extend([edition_label(name), name.to_string()]);
                    }
                }
            }
        }
    }
}

/// `Private` with its phrases by their first word, and with the places of all of them in the disc's own names.
fn prepared(gathered: Gathered) -> Private {
    let phrase = |(text, (only_in_path, kind))| {
        let gives_words = gathered.with_words.contains(&text);
        Phrase { text, kind, only_in_path, own: Vec::new(), gives_words }
    };
    let mut private = Private {
        sentences: gathered.sentences,
        phrases: gathered.phrases.into_iter().map(phrase).collect(),
        own: gathered.own.into_iter().collect(),
        ..Private::default()
    };
    for (number, phrase) in private.phrases.iter().enumerate() {
        private.by_word.entry(first_word(&phrase.text).to_string()).or_default().push(number);
    }
    if !gathered.folders.is_empty() {
        let any: Vec<String> = gathered.folders.into_iter().collect();
        let pattern = format!(r"(?:^|[^\w<])(?:{})(?:$|[^\w])", any.join("|"));
        let folders = RegexBuilder::new(&pattern).size_limit(usize::MAX).build();
        private.folders = Some(folders.expect("a pattern of escaped names is valid"));
    }
    let mut places: BTreeMap<String, Vec<Place>> = BTreeMap::new();
    for (number, name) in private.own.iter().enumerate() {
        each_phrase(name, &private, |phrase, start, _| {
            places.entry(phrase.text.clone()).or_default().push((number, start));
        });
    }
    for phrase in &mut private.phrases {
        // A folder is never excused.
        if phrase.kind != Found::Folder {
            phrase.own = places.remove(&phrase.text).unwrap_or_default();
        }
    }
    let own = private.own.iter().enumerate();
    private.own_addresses = own.flat_map(|(number, name)| ipv4_addresses(name).map(move |at| (number, at))).collect();
    private
}

/// Whether a folded name is searched only in a path (PR-R4): it has one or two characters or no letter, or it is a
/// word that lazymkv or MakeMKV writes. A short name counts so only when what is left of it is ASCII, as in
/// `is_ordinary`: `李雷` is a whole name, and no fixed text has it.
fn is_plain(name: &str) -> bool {
    let is_short = length(name) <= 2 && name.chars().all(|c| c.is_ascii() || c == LOST);
    is_short || !name.contains(char::is_alphabetic) || OWN_WORDS.binary_search(&name).is_ok()
}

/// Whether every word of a program's name, folded, is one that lazymkv or MakeMKV writes, such as `mkvmerge.exe`.
fn is_all_own(name: &str) -> bool {
    let mut words = name.split(|c| !is_word(c)).filter(|word| word.contains(char::is_alphabetic));
    words.all(|word| OWN_WORDS.binary_search(&word).is_ok())
}

/// Whether each word of one of TMDb's texts, folded, is one that lazymkv or MakeMKV writes, a number, or a word with at
/// most two letters. `The Number`, `Time of Day` and `Episode 3` are such texts. They say nothing, and the fixed texts
/// of every report would hit them. A short word counts so only in ASCII, since no fixed text has another one: two
/// letters of Japanese can be a whole name.
fn is_ordinary(text: &str) -> bool {
    text.split(|c| !is_word(c)).all(|word| {
        let is_short = word.is_ascii() && word.chars().filter(|c| c.is_alphabetic()).count() <= 2;
        is_short || OWN_WORDS.binary_search(&word).is_ok()
    })
}

/// The names that Windows' short names can give a user, folded: `ZQPERS~1` for a name that is longer than eight
/// characters or has a space.
fn short_names(name: &str) -> Vec<String> {
    let text: String = folded(name).chars().filter(|c| is_word(*c)).collect();
    if length(&text) <= 8 && !name.trim().contains([' ', '.']) {
        return Vec::new();
    }
    let without_accents: String = text.chars().filter(|c| !is_combining_mark(*c)).collect();
    let mut heads = BTreeSet::new();
    for text in [text, without_accents] {
        let mut letters = 0;
        let head: String = text
            .chars()
            .take_while(|c| {
                letters += usize::from(!is_combining_mark(*c));
                letters <= 6
            })
            .collect();
        heads.extend(spellings(&head));
    }
    heads.iter().flat_map(|head| (1..=4).map(move |number| format!("{head}~{number}"))).collect()
}

/// The names of the users whose folders a text holds, each with whether a slash ends it. A name with no slash after it
/// can go on with other words, so the first words are names too.
fn users_in(text: &str) -> Vec<(String, bool)> {
    let mut names = Vec::new();
    let mut take = |text: &str| {
        for found in HOME.captures_iter(text) {
            let name = found[1].replace("%20", " ");
            let name = name.trim_matches(|c: char| c.is_whitespace() || "'`.,;()[]{}".contains(c));
            let words: Vec<&str> = name.split(' ').collect();
            let ended = found.get(2).is_some();
            let starts = if ended { 0 } else { words.len().min(4) };
            let mut starts: Vec<String> = (1..starts).map(|count| words[..count].join(" ")).collect();
            // U+FFFD at an end can stand for a letter, and for a quote around the path.
            starts.extend([name.to_string(), name.trim_matches(LOST).to_string()]);
            if !starts.iter().any(|name| EVERYONES.contains(&folded(name).as_str())) && !name.starts_with(['%', '$']) {
                names.extend(starts.into_iter().map(|name| (name, ended)));
            }
        }
    };
    take(text);
    if text.contains(r"\u") && HOME.is_match(text) {
        take(&with_escapes_read(text));
    }
    names.sort();
    names.dedup();
    names.retain(|(name, _)| !name.is_empty());
    names
}

/// TMDb's titles and names in one of its answers, and each title with its year, as a library's folder has it.
fn tmdb_texts(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Array(values) => values.iter().for_each(|value| tmdb_texts(value, out)),
        Value::Object(fields) => {
            let date = ["release_date", "first_air_date"].iter().find_map(|key| fields.get(*key)?.as_str());
            let year = date.and_then(|date| date.get(..4)).filter(|year| year.bytes().all(|c| c.is_ascii_digit()));
            for key in ["title", "original_title", "name", "original_name"] {
                if let Some(text) = fields.get(key).and_then(Value::as_str) {
                    out.push(text.to_string());
                    out.extend(year.map(|year| format!("{text} ({year})")));
                }
            }
            for (_, value) in fields.iter().filter(|(key, _)| *key != "queries") {
                tmdb_texts(value, out);
            }
        }
        _ => {}
    }
}

/// TMDb's title and names of episodes in a plan of lazymkv.
fn plan_texts(plan: &Value, out: &mut Vec<String>) {
    let identity = &plan["identity"];
    if let Some(title) = identity["title"].as_str() {
        out.push(title.to_string());
        out.extend(identity["year"].as_i64().map(|year| format!("{title} ({year})")));
    }
    let titles = plan["titles"].as_array().into_iter().flatten();
    out.extend(titles.filter_map(|title| title["role"]["name"].as_str()).map(str::to_string));
}

/// The disc's own names, folded (PR-R3): the label, the name in the `bdmt` files, every text that MakeMKV gives of the
/// disc and its titles, the names of the tracks, the names that lazymkv read from the label, and TheDiscDB's record;
/// and with them the codes of the languages that the user chose to keep.
/// Each stands as the report can write it: also with the escapes of JSON and of XML, and cut to its length.
fn own_names(files: &JobFiles) -> BTreeSet<String> {
    let mut names: Vec<String> = Vec::new();
    for (name, bytes) in &files.files {
        let file = name.rsplit('/').next().unwrap_or(name);
        let part = |at: &str| parsed(bytes).and_then(|file| file.pointer(at).cloned()).unwrap_or_default();
        let mut take = |values: &mut dyn Iterator<Item = &Value>| {
            names.extend(values.filter_map(Value::as_str).map(str::to_string));
        };
        if MAKEMKV_OUTPUT.is_match(name) {
            names.extend(makemkv_names(&String::from_utf8_lossy(bytes)));
        } else if file.starts_with("bdmt_") {
            names.extend(BDMT_NAME.captures_iter(&text_of(bytes)).map(|name| without_entities(&name[1])));
        } else if name.starts_with("thediscdb-") {
            for text in strings(&parsed(bytes).unwrap_or_default()) {
                names.extend([sanitise(text, true), edition_label(text), text.to_string()]);
            }
        } else if name == "meta.json" {
            take(&mut [part("/volume_label")].iter());
        } else if name == "tmdb-search.json" {
            take(&mut part("/queries").as_array().into_iter().flatten());
        } else if matches!(name.as_str(), "settings.json" | "remembered.json") {
            // The languages that the user chose are codes like the disc's own: `dan` there is no user called Dan.
            let is_code = |text: &&str| text.len() == 3 && text.bytes().all(|c| c.is_ascii_lowercase());
            names.extend(strings(&part("/keep")).into_iter().filter(is_code).map(str::to_string));
        } else if name == "state.json" {
            let evidence = part("/plan/evidence");
            take(&mut ["raw", "cleaned", "tagged"].iter().map(|key| &evidence["name"][*key]));
            take(&mut evidence["labels"].as_array().into_iter().flatten().map(|label| &label[1]));
        } else if matches!(file, "mkvmerge.json" | "partial-mkvmerge.json") {
            take(&mut part("/tracks").as_array().into_iter().flatten().map(|track| &track["properties"]["track_name"]));
        } else if matches!(file, "header.json" | "partial-header.json" | "ffprobe-streams.json") {
            take(&mut part("/streams").as_array().into_iter().flatten().map(|stream| &stream["tags"]["title"]));
        } else if name.ends_with("subs/index.json") {
            take(&mut part("").as_array().into_iter().flatten().map(|sub| &sub["track_name"]));
        }
    }
    let mut own = BTreeSet::new();
    for name in names {
        let short: String = name.chars().filter(|c| !c.is_control()).take(OWN_MAX).collect();
        for name in [short, name] {
            let json = name.replace('\\', r"\\").replace('"', "\\\"");
            let xml = name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            for name in [name, json, xml].map(|name| folded(&name)) {
                own.extend([name.trim().to_string(), name]);
            }
        }
    }
    // Of some languages lazymkv writes the other code: `ron` for a track that MakeMKV calls `rum`.
    for (code, other) in B_TO_T {
        if own.contains(code) {
            own.insert(other.to_string());
        }
    }
    own.retain(|name| !name.trim().is_empty());
    own
}

/// The values that MakeMKV's output gives of the disc, its titles and its tracks, those of the attributes whose values
/// can pass into a report. A drive and a message are not of the disc alone, so their texts are not among them.
fn makemkv_names(text: &str) -> Vec<String> {
    let values: BTreeSet<&str> = text.split(['\n', '\r']).filter_map(disc_value_of).collect();
    values.into_iter().map(|value| value.replace("\\\"", "\"").replace(r"\\", r"\")).collect()
}

/// The raw value of a line about the disc, a title or a stream, when its attribute is one of those whose values pass.
fn disc_value_of(line: &str) -> Option<&str> {
    let (kind, rest) = line.split_once(':')?;
    // The attribute's number follows the title's and the stream's.
    let (before, codes) = match kind {
        "CINFO" => (0, OWN_DISC_CODES),
        "TINFO" => (1, OWN_TITLE_CODES),
        "SINFO" => (2, OWN_STREAM_CODES),
        _ => return None,
    };
    let (numbers, value) = rest.split_once('"')?;
    let code = numbers.split(',').nth(before)?.parse().ok()?;
    codes.contains(&code).then_some(())?;
    value.trim_end().strip_suffix('"')
}

/// A text of XML with its entities read.
fn without_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let read = after.split_once(';').and_then(|(name, after)| {
            let number = |text: &str, radix: u32| u32::from_str_radix(text, radix).ok().and_then(char::from_u32);
            let read = match name {
                "amp" => '&',
                "lt" => '<',
                "gt" => '>',
                "quot" => '"',
                "apos" => '\'',
                _ => match (name.strip_prefix("#x"), name.strip_prefix('#')) {
                    (Some(digits), _) => number(digits, 16)?,
                    (None, Some(digits)) => number(digits, 10)?,
                    (None, None) => return None,
                },
            };
            Some((read, after))
        });
        let (read, after) = read.unwrap_or(('&', after));
        out.push(read);
        rest = after;
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------- the files

/// The text of a file. One that is not UTF-8 is read as Latin-1, where every byte is a letter: old programs write the
/// names of users so.
fn text_of(bytes: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => Cow::Borrowed(text),
        Err(_) => bytes.iter().map(|&byte| char::from(byte)).collect(),
    }
}

/// A JSON text, or None when it is none.
fn parsed(bytes: &[u8]) -> Option<Value> {
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).ok()
}

/// The JSON file `name` of a job.
fn json(files: &JobFiles, name: &str) -> Option<Value> {
    files.files.iter().find(|(other, _)| other == name).and_then(|(_, bytes)| parsed(bytes))
}

/// Every text in a value, at any depth.
fn strings(value: &Value) -> Vec<&str> {
    match value {
        Value::String(text) => vec![text],
        Value::Array(values) => values.iter().flat_map(strings).collect(),
        Value::Object(fields) => fields.values().flat_map(strings).collect(),
        _ => Vec::new(),
    }
}

/// Every text in a value under `key`, at any depth.
fn strings_under<'a>(value: &'a Value, key: &str, out: &mut Vec<&'a str>) {
    match value {
        Value::Array(values) => values.iter().for_each(|value| strings_under(value, key, out)),
        Value::Object(fields) => {
            for (name, value) in fields {
                match value {
                    Value::String(text) if name == key => out.push(text),
                    _ => strings_under(value, key, out),
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::report::lines;

    fn texts(of: &[&str]) -> Vec<String> {
        of.iter().map(|text| text.to_string()).collect()
    }

    /// A PC with a made-up user, name and folder.
    fn pc() -> ThisPc {
        ThisPc {
            user_names: texts(&["Zqpérs Önal", "Zqperson"]),
            computer_names: texts(&["ZQDESKTOP-7", "zqmac.local"]),
            folders: texts(&["D:\\Zq data\\lazymkv"]),
        }
    }

    fn job(files: &[(&str, &str)]) -> JobFiles {
        let files = files.iter().map(|(name, text)| (name.to_string(), text.as_bytes().to_vec())).collect();
        JobFiles { files, unreadable: Vec::new() }
    }

    fn settings() -> String {
        json!({
            "staging_root": "D:\\Zqstage", "movies_root": "\\\\zqnas\\video\\films", "tv_root": "/zqshows",
            "tuning_root": "zqtuning/data", "tool_paths": { "ffmpeg": "C:\\Zqtools\\ffmpeg.exe", "java": "java" },
            "menu_agent_command": ["C:\\Zqagent\\zq.exe", "--zq-long-option", "-p", "12345678"],
            "menu_agent_env": ["ZQ_AGENT_TOKEN"],
        })
        .to_string()
    }

    fn tmdb() -> String {
        json!({
            "id": 900201, "title": "Zqtmdb: The Title", "original_title": "Zqoriginal Title",
            "release_date": "1913-01-01", "name": null,
            "seasons": [{ "episodes": [{ "name": "Zqlong Episode" }, { "name": "Zqshort" }, { "name": "Episode 3" }] }],
        })
        .to_string()
    }

    /// The private values of a job with settings and TMDb's data, on the made-up PC.
    fn private() -> Private {
        private_values(&job(&[("settings.json", &settings()), ("tmdb.json", &tmdb())]), &pc())
    }

    /// What the look finds in `text` on a PC with this user, for a job with these files.
    fn found_by(user: &str, files: &[(&str, &str)], text: &str) -> Option<Found> {
        look(text, &private_values(&job(files), &ThisPc { user_names: texts(&[user]), ..ThisPc::default() }))
    }

    // ------------------------------------------------------------------ what is found

    #[test]
    fn each_kind_of_private_value_is_found() {
        let private = private();
        let key = format!("T-{}", "aB3_@".repeat(13));
        let token = format!("eyJ{}.{}.{}", "aB3-".repeat(5), "c_D".repeat(5), "e".repeat(9));
        let rows: Vec<(String, Found)> = [
            ("made by zqperson.", Found::UserName),
            ("on ZqDesktop-7, today", Found::ComputerName),
            ("on zqmac, today", Found::ComputerName),
            ("in zqtuning/data now", Found::Folder),
            ("in zqtuning\\data now", Found::Folder),
            ("in /zqshows now", Found::Folder),
            ("d:/zq DATA/lazymkv", Found::Folder),
            ("with --zq-long-option", Found::Folder),
            ("with ZQ_AGENT_TOKEN set", Found::Folder),
            ("in E:\\x", Found::Path),
            ("in E:/x", Found::Path),
            ("a file:x", Found::Path),
            ("ftp://zqhost", Found::Path),
            ("x/Users/y", Found::Path),
            ("x/home/y", Found::Path),
            ("x/Volumes/y", Found::Path),
            ("x/mnt/y", Found::Path),
            ("x/private/y", Found::Path),
            ("x/tmp/y", Found::Path),
            ("x/var/y", Found::Path),
            ("in /opt/zq/bin", Found::Path),
            ("in ~/zq", Found::Path),
            (key.as_str(), Found::Key),
            (&key.replace("T-", "M-"), Found::Key),
            (token.as_str(), Found::Key),
            ("http://zq.example", Found::Address),
            ("HTTPS://zq.example/x", Found::Address),
            ("to zq.x+y@mail.zq.example", Found::Address),
            ("from 192.168.4.20:80", Found::Address),
            ("this is Zqtmdb: The Title", Found::TmdbText),
            ("this is Zqtmdb - The Title", Found::TmdbText),
            ("ZQORIGINAL  TITLE", Found::TmdbText),
            ("the zqlong episode!", Found::TmdbText),
            // Review Focus 2.
            ("in \\\\zqserver\\share", Found::Path),
            ("in //zqserver/share", Found::Path),
            ("in C:/Users/zqother/x", Found::Path),
            (r#"{ "a": "C:\\Users\\zqother" }"#, Found::Path),
            (r#"{ "a": "\\\\zqserver\\share" }"#, Found::Path),
            (r#"{ "a": "zqpart\\zqfile" }"#, Found::Path),
            ("C:\\Users\\Zqpérs Önal\\x", Found::UserName),
            ("Users/ZQPÉRS ÖNAL/x", Found::UserName),
            ("by Zqpe\u{301}rs O\u{308}nal", Found::UserName),
            ("by Zq\u{200b}person", Found::UserName),
            (r#""by Zqp\u00e9rs \u00D6nal""#, Found::UserName),
            (r#""by\nZqperson""#, Found::UserName),
            ("in ZQPERS~1", Found::UserName),
            ("\\\\zqnas\\video\\films\\Zqtmdb - The Title (1913) {tmdb-900201}\\x.mkv", Found::Folder),
            ("\\Zqtmdb - The Title (1913) {tmdb-900201}\\x.mkv", Found::Path),
            ("Zqtmdb - The Title (1913) {tmdb-900201}", Found::TmdbText),
        ]
        .into_iter()
        .map(|(text, kind)| (text.to_string(), kind))
        .collect();
        for (text, kind) in rows {
            assert_eq!(look(&text, &private), Some(kind), "{text}");
            assert_eq!(look(&format!("fine\n{text}\nfine\n"), &private), Some(kind), "{text}, inside a text");
        }
    }

    #[test]
    fn a_report_s_own_texts_are_no_hit() {
        let private = private();
        for text in [
            "",
            "SINFO:0,1,5,0,\"A_TRUEHD/x\"\nSINFO:0,0,5,0,\"V_MPEG4/ISO/AVC\"",
            "HEVC/H.265/MPEG-H, S_HDMV/PGS, Main10@L5.1, Main@L4.1@High (dvhe.07.06 BL+FEL+RPU)",
            "ffprobe 9.0.2, MakeMKV v1.18.4.1 win(x64-release), 7.1.4, 1.2.3.4.5, 300.1.1.1",
            "Error reading '/BDMV/STREAM/00800.m2ts' at offset '123456789012'",
            "</b>, </di:name>, V/H/S, AC/DC, 24/7, and/or, tmdb movie/900201 200, 1:41:13",
            r#"{ "staging_root": "/report/staging", "movies_root": "/report/movies" }"#,
            r#"{ "tv_root": "/report/shows", "tuning_root": "/report/tuning", "ffmpeg": "java" }"#,
            r#""quoted \"piece\", a line\nand a tab\tand a slash\/ here""#,
            "one / two // three \\ four, file: none, source_file: 1",
            "===== scan.txt =====\n\\===== scan.txt =====\n\\\\=x\n",
            "T-12345, M-1, format-0123456789012345678901234567890123456789, eyJhb.x.y",
            "Zqshort, Zqpersonal, zqperson_1, Episode 3, video, films, ZQDESKTOP, 12345678",
        ] {
            assert_eq!(look(text, &private), None, "{text}");
        }
    }

    #[test]
    fn a_folder_of_the_report_with_more_after_it_is_a_path() {
        for text in ["/report/movies/Zq", r#""/report/shows\\Zq""#, "/report/other/x", "/report/moviesZq/x"] {
            assert_eq!(look(text, &Private::default()), Some(Found::Path), "{text}");
        }
    }

    // ------------------------------------------------------------------ the names

    #[test]
    fn a_user_called_john_can_report_john_wick() {
        let scan = concat!(
            "CINFO:2,0,\"John Wick\"\nCINFO:32,0,\"JOHN_WICK_UHD\"\n",
            "SINFO:0,3,30,0,\"Talk by \\\"John\\\" & Zq\"\n",
        );
        let answer = json!({ "Title": "John Wick", "Slug": "john-wick-2014" }).to_string();
        let files = [("scan.txt", scan), ("thediscdb-hash.json", answer.as_str())];
        let pretty = format!("{{\n  \"Title\": \"John Wick\",\n  \"Slug\": \"john-wick-2014\"\n}}\n");
        for text in [scan, answer.as_str(), pretty.as_str(), "<di:name>Talk by \"John\" &amp; Zq</di:name>"] {
            assert_eq!(found_by("john", &files, text), None, "{text}");
        }
        for text in ["by john", "John Wicked", "a John Wick by John", "John", "john-wick", "John Wick", "'John Wick'"] {
            assert_eq!(found_by("john", &files, text), Some(Found::UserName), "{text}");
        }
        assert_eq!(found_by("john", &files, "D:\\John Wick\\x"), Some(Found::UserName));
        assert_eq!(found_by("Zqperson", &files, "D:\\John Wick\\x"), Some(Found::Path));
    }

    #[test]
    fn a_name_of_the_disc_excuses_a_hit_only_where_it_is_a_whole_value() {
        let scan = concat!(
            "SINFO:0,1,3,0,\"dan\"\nCINFO:2,0,\"Zqtmdb Title\"\n",
            "CINFO:32,0,\"ZQBOX\"\nTINFO:0,2,0,\"10.0.0.1\"\n",
        );
        let files = job(&[("scan.txt", scan), ("tmdb.json", r#"{ "title": "Zqtmdb Title" }"#)]);
        let pc = ThisPc { user_names: texts(&["Dan"]), computer_names: texts(&["zqbox"]), folders: Vec::new() };
        let private = private_values(&files, &pc);
        assert_eq!(look(scan, &private), None);
        for (name, kind) in [
            ("dan", Found::UserName),
            ("ZQBOX", Found::ComputerName),
            ("Zqtmdb Title", Found::TmdbText),
            ("10.0.0.1", Found::Address),
        ] {
            for text in [
                format!(r#"{{ "lang": "{name}" }}"#),
                format!(r#"["{name}","{name}"]"#),
                format!(r#"{{ "why": "it says \"{name}\" there" }}"#),
                format!("<disclib><di:name>{name}</di:name></disclib>"),
            ] {
                assert_eq!(look(&text, &private), None, "{text}");
            }
            for text in [
                format!(r#"MSG:1,0,0,"by {name} now","by {name} now""#),
                format!(r#"{{ "why": "by {name}" }}"#),
                format!(r#"{{ "why": "{name} now" }}"#),
                format!(r#"{{ "why": "by \"{name}" }}"#),
                format!(r#"{{ "why": "{name}\" now" }}"#),
                format!("by {name}, now"),
                format!("'{name}'"),
                format!("<b>{name}</b>"),
                name.to_string(),
            ] {
                assert_eq!(look(&text, &private), Some(kind), "{text}");
            }
        }
    }

    #[test]
    fn a_two_letter_name_and_an_own_word_are_found_in_a_path() {
        for name in ["zq", "Owner", "video", "2024"] {
            for text in [
                format!("C:\\Users\\{name}\\x"),
                format!("Users/{name}"),
                format!(r#""{name}\\Documents""#),
                format!("~/{name}"),
                format!("../{name}/x"),
                format!("/{name}"),
            ] {
                assert_eq!(found_by(name, &[], &text), Some(Found::UserName), "{text}");
            }
            for text in [
                format!("the {name} is here"),
                format!("tmdb {name}/900201"),
                format!("V_X/{name}/AVC"),
                format!("</{name}>"),
                format!("/BDMV/STREAM/{name}"),
                format!(r#""{name}\nnext \"{name}\"""#),
            ] {
                assert_eq!(found_by(name, &[], &text), None, "{text}");
            }
        }
    }

    /// No fixed text has a word in another script, so two letters of one are a whole name.
    #[test]
    fn a_short_name_that_is_not_ascii_is_found_outside_of_a_path() {
        for (name, text) in [("李雷", "by 李雷 now"), ("Øl", "by Øl now"), ("Jö", "by jo\u{308} now")] {
            assert_eq!(found_by(name, &[], text), Some(Found::UserName), "{name}");
        }
        assert_eq!(found_by("Al", &[], "by Al now"), None);
    }

    /// Chinese, Japanese, Thai and the like have no spaces between words, and Korean joins its particles to a name.
    #[test]
    fn a_name_in_a_script_without_spaces_is_found_inside_a_longer_run() {
        for (name, text) in [
            ("李雷", "用户李雷的文件"),
            ("Zqmia", "用户Zqmia的文件"),
            ("Zq李雷", "用户Zq李雷的文件"),
            ("はなこ", "やまだはなこさん"),
            ("ハナコ", "ヤマダハナコサン"),
            ("สมชาย", "ไฟล์ของสมชายอยู่"),
            ("철수", "철수가"),
            ("\u{110e}\u{1165}\u{11af}\u{1109}\u{116e}", "철수가"),
            ("철수", "\u{110e}\u{1165}\u{11af}\u{1109}\u{116e}\u{1100}\u{1161}"),
        ] {
            assert_eq!(found_by(name, &[], text), Some(Found::UserName), "{name}");
        }
        // `철순` has another syllable that starts as the name's last one.
        for (name, text) in [("はなこ", "はなご"), ("Zqmia", "Zqmiam"), ("李雷", "李 雷"), ("철수", "철순")] {
            assert_eq!(found_by(name, &[], text), None, "{name}");
        }
        // The disc's own name excuses it, as any other.
        let scan = "CINFO:2,0,\"李雷的电影\"\n";
        assert_eq!(found_by("李雷", &[("scan.txt", scan)], scan), None);
        assert_eq!(found_by("李雷", &[("scan.txt", scan)], "by 李雷"), Some(Found::UserName));
        let tmdb = r#"{ "title": "映画の題名はとても長い" }"#;
        let private = private_values(&job(&[("tmdb.json", tmdb)]), &ThisPc::default());
        assert_eq!(look("これは映画の題名はとても長いです", &private), Some(Found::TmdbText));
    }

    #[test]
    fn the_names_of_a_server_and_a_share_are_searched_only_in_a_path() {
        let private = private();
        for text in ["zqnas and video", "Video/Zq", "films"] {
            assert_eq!(look(text, &private), None, "{text}");
        }
        for text in ["/zqnas", "/video", r#""zqnas\\x""#] {
            assert_eq!(look(text, &private), Some(Found::Folder), "{text}");
        }
    }

    #[test]
    fn a_user_name_found_only_in_a_file_that_stays_out_is_still_searched() {
        for (line, name) in [
            ("run C:\\Users\\Zqnew\\x.exe", "Zqnew"),
            ("run \"C:/users/Zq New Name/x.exe\"", "zq new name"),
            ("\"C:\\\\Users\\\\Zqnew\\\\x.exe\"", "Zqnew"),
            ("\"C:\\\\Users\\\\Zqn\\u00e9w\\\\x.exe\"", "ZQNÉW"),
            ("cannot open /home/Zqnew for reading", "Zqnew"),
            ("cannot open /Users/Zq New for reading", "Zq New"),
            ("in file:///Users/Zq%20New/x", "Zq New"),
            ("in '/Users/Zqnew'.", "Zqnew"),
        ] {
            for file in ["job.log", "scan.txt.stderr", "t00-00800/evidence-mkvmerge.txt", "Zq unknown"] {
                let files = [(file, line)];
                assert_eq!(found_by("Zqperson", &files, &format!("by {name}.")), Some(Found::UserName), "{line}");
            }
        }
        let private = private_values(&job(&[("job.log", "C:\\Users\\Zqnew\\x")]), &pc());
        assert!(private.for_sentences().contains(&"Zqnew".to_string()));
    }

    /// The bytes of a text in Windows-1252, for the letters that it shares with Latin-1 and for `’`.
    fn in_1252(text: &str) -> Vec<u8> {
        text.chars().map(|c| if c == '’' { 0x92 } else { u8::try_from(u32::from(c)).unwrap() }).collect()
    }

    #[test]
    fn a_private_name_is_found_in_a_text_that_was_not_utf8() {
        for name in ["Zqjosé", "Zqjosé Önal", "Önzqal", "Zqgroß", "O’Zqbrien", "Zqéëvan", "Zoë"] {
            let private = private_values(&job(&[]), &ThisPc { user_names: texts(&[name]), ..ThisPc::default() });
            let read = String::from_utf8_lossy(&in_1252(name)).into_owned();
            assert!(read.contains('\u{fffd}') && !read.contains(name), "{read}");
            let apart: String = name.nfd().map(|c| if c.is_ascii() { c } else { '\u{fffd}' }).collect();
            let longer = read.replace('\u{fffd}', "\u{fffd}\u{fffd}\u{fffd}");
            for name in [read.clone(), longer, read.to_uppercase(), apart] {
                for text in [
                    format!("by {name}."),
                    format!("fine\n{name}\nfine"),
                    format!("by \u{fffd}{name}\u{fffd}, today"),
                    format!(r#""C:\\Users\\{name}\\x""#),
                ] {
                    assert_eq!(look(&text, &private), Some(Found::UserName), "{text}");
                }
            }
            assert_eq!(look("by Zqjos, Zqgro, Zqvan, nzqal, Zo and \u{fffd}", &private), None, "{name}");
        }
    }

    #[test]
    fn each_kind_of_name_is_found_with_its_letters_replaced() {
        let settings = json!({ "movies_root": "Zqfilmé/data", "tuning_root": "\\\\zqnés\\x" }).to_string();
        let tmdb = json!({ "title": "Zqamélie – The Title", "original_title": "映画映画映画映画映画 2" }).to_string();
        let files = job(&[("settings.json", &settings), ("tmdb.json", &tmdb)]);
        let pc = ThisPc { computer_names: texts(&["ZQBÜRO"]), user_names: texts(&["éèê", "Øl"]), folders: Vec::new() };
        let private = private_values(&files, &pc);
        for (text, kind) in [
            ("on zqb\u{fffd}ro.", Found::ComputerName),
            ("in zqfilm\u{fffd}/data now", Found::Folder),
            (r#""zqn\u{fffd}s\\x""#, Found::Folder),
            ("Zqam\u{fffd}lie \u{fffd}\u{fffd}\u{fffd} The Title", Found::TmdbText),
            ("~/\u{fffd}l", Found::UserName),
        ] {
            assert_eq!(look(&text.replace(r"\u{fffd}", "\u{fffd}"), &private), Some(kind), "{text}");
        }
        // Nothing is left of these but marks, or no more than a letter or a number.
        for text in ["a \u{fffd}\u{fffd}\u{fffd} b", "the \u{fffd}l is here", "\u{fffd} 2", "zqn\u{fffd}s"] {
            assert_eq!(look(text, &private), None, "{text}");
        }
    }

    #[test]
    fn a_name_in_a_text_that_was_not_utf8_is_the_discs_own_as_the_report_writes_it() {
        let scan = in_1252("CINFO:2,0,\"Zqjosé Wick\"\nTINFO:0,2,0,\"Vive Zqjosé\"\n");
        let files = JobFiles { files: vec![("scan.txt".to_string(), scan.clone())], unreadable: Vec::new() };
        let private = private_values(&files, &ThisPc { user_names: texts(&["Zqjosé"]), ..ThisPc::default() });
        assert_eq!(look(&String::from_utf8_lossy(&scan), &private), None);
        assert_eq!(look("by Zqjos\u{fffd}", &private), Some(Found::UserName));
    }

    /// One bad byte does not hide a name that stands in the same file in whole letters.
    #[test]
    fn a_user_is_known_from_a_file_that_is_only_in_part_utf8() {
        let log = [b"in C:\\Users\\Zqjos\xc3\xa9\\x".as_slice(), b" and C:\\Users\\Zqren\xe9\\x"].concat();
        let files = JobFiles { files: vec![("job.log".to_string(), log)], unreadable: Vec::new() };
        let private = private_values(&files, &ThisPc::default());
        for text in ["by Zqjosé", "by Zqjos\u{fffd}", "by Zqrené", "by Zqren\u{fffd}"] {
            assert_eq!(look(text, &private), Some(Found::UserName), "{text}");
        }
    }

    #[test]
    fn a_folder_that_windows_makes_for_everyone_is_no_user() {
        let log = "C:\\Users\\Public\\x C:\\Users\\Default\\x C:\\Users\\All Users\\x C:\\Users\\Default User\\x";
        let private = private_values(&job(&[("job.log", log)]), &ThisPc::default());
        assert_eq!(look("Public, Default, All Users and Default User", &private), None);
        assert!(private.for_sentences().is_empty(), "{:?}", private.for_sentences());
    }

    #[test]
    fn a_language_of_the_disc_is_no_users_name() {
        let scan = "SINFO:0,1,3,0,\"rum\"\nSINFO:0,2,3,0,\"dan\"\n";
        for (name, text) in [("Ron", r#""lang": "ron""#), ("Dan", r#""lang": "dan""#)] {
            assert_eq!(found_by(name, &[("scan.txt", scan)], text), None, "{name}");
            assert_eq!(found_by(name, &[], text), Some(Found::UserName), "{name}");
            for file in ["settings.json", "remembered.json"] {
                let chosen = r#"{ "keep": { "sound_languages": ["own", "dan"], "first_language": "ron" } }"#;
                assert_eq!(found_by(name, &[(file, chosen)], text), None, "{name} {file}");
                assert_eq!(found_by(name, &[(file, chosen)], &format!("by {name}")), Some(Found::UserName), "{name}");
            }
        }
    }

    /// Also in the output of a run that the engine stopped, which goes into a report like any other.
    #[test]
    fn a_name_in_any_output_of_makemkv_that_goes_in_is_the_discs() {
        let scan = "CINFO:2,0,\"Zqperson\"\n";
        let go_in = [
            "scan.txt",
            "rescan-12.txt",
            "copy-scan.txt",
            "copy-rescan-2.txt",
            "backup.txt",
            "t00-00800/rip.txt",
            "t00-00800/extract.txt",
            "t00-00800/rip-stopped-1.txt",
            "t00-00800/extract-stopped-2.txt",
        ];
        for name in go_in {
            assert_eq!(found_by("Zqperson", &[(name, scan)], scan), None, "{name}");
        }
        let stay_out = [
            "job.log",
            "drive-list.txt",
            "scan.txt.stderr",
            "t00-00800/rip-stopped-1.txt.makemkv-debug.txt",
            "rescan-2.txt.makemkv-debug.txt",
            "copy-rescan-.txt",
            "t00-00800/attempt-1/rip.txt",
            "t00-00800/scan.txt",
            "rip.txt",
        ];
        for name in stay_out {
            assert_eq!(found_by("Zqperson", &[(name, scan)], scan), Some(Found::UserName), "{name}");
        }
    }

    // ------------------------------------------------------------------ TMDb and the disc

    #[test]
    fn an_episode_name_from_tmdb_is_found_and_the_same_name_on_the_disc_is_not() {
        let tmdb = json!({
            "name": "Zqshow Name",
            "seasons": [{ "episodes": [{ "name": "Zqfirst Part" }, { "name": "Zqsecond Part" }] }],
        })
        .to_string();
        let state = json!({
            "plan": {
                "identity": { "title": "Zqplan Title", "year": 1913 },
                "titles": [{ "role": { "role": "episode", "name": "Zqthird: Part?" } }],
                "evidence": { "name": { "raw": "Zqlabel Name" } },
            },
        })
        .to_string();
        let discdb = json!([{ "Titles": [{ "Item": { "Title": "ZQSECOND PART" } }] }]).to_string();
        let files = [
            ("tmdb.json", tmdb.as_str()),
            ("state.json", state.as_str()),
            ("thediscdb-discid.json", discdb.as_str()),
            ("t00-00800/mkvmerge.json", r#"{ "tracks": [{ "properties": { "track_name": "zqshow name" } }] }"#),
        ];
        let private = private_values(&job(&files), &ThisPc::default());
        for text in [
            "Zqfirst Part",
            "the zqfirst part!",
            "Zqplan Title",
            "Zqplan Title (1913)",
            "Zqthird: Part?",
            "by Zqsecond Part",
            "Zqshow Name",
        ] {
            assert_eq!(look(text, &private), Some(Found::TmdbText), "{text}");
        }
        for text in ["\"Zqsecond Part\"", "\"zqshow name\"", "Zqlabel Name", "Zqfirst Parting"] {
            assert_eq!(look(text, &private), None, "{text}");
        }
        let sentences = private.for_sentences();
        for text in ["Zqshow Name", "Zqsecond Part", "Zqthird: Part?", &sanitise("Zqthird: Part?", true)] {
            assert!(sentences.contains(&text.to_string()), "{text}");
        }
    }

    /// The rip's header names the disc's tracks, whichever program wrote it, and so does the finished file's. The name
    /// of a chapter and the name in the file's own tags are no names of the disc: they stay out of the report, and what
    /// stays out clears no other part.
    #[test]
    fn a_track_name_in_ffprobes_header_is_the_discs_own_and_a_chapters_name_is_not() {
        let tmdb = json!({ "name": "Zqshow Name", "seasons": [{ "episodes": [{ "name": "Zqfirst Part" }] }] });
        let header = json!({
            "streams": [{ "tags": { "title": "zqshow name" } }],
            "chapters": [{ "id": 1, "tags": { "title": "Zqfirst Part" } }],
            "format": { "tags": { "title": "Zqfirst Part" } },
        });
        for name in ["t00-00800/header.json", "t00-00800/partial-header.json"] {
            let files = [("tmdb.json", tmdb.to_string()), (name, header.to_string())];
            let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
            let private = private_values(&job(&files), &ThisPc::default());
            assert_eq!(look("\"Zqshow Name\"", &private), None, "{name}");
            assert_eq!(look("\"Zqfirst Part\"", &private), Some(Found::TmdbText), "{name}");
        }
    }

    /// Such a title stands in the fixed texts of every report. A show has hundreds of names of episodes.
    #[test]
    fn a_title_of_ordinary_words_is_not_searched() {
        let names = [
            "The Number", "The File", "The Reference", "Time of Day", "What Is Missing", "Episode 12", "Commentary",
            "The 2nd File", "24 of 48 to 96", "Zqtitle of the File", "Time à la", "Of ßß The Time",
        ];
        let episodes: Vec<Value> = names.iter().map(|name| json!({ "name": name })).collect();
        let tmdb = json!({ "seasons": [{ "episodes": episodes }] }).to_string();
        let private = private_values(&job(&[("tmdb.json", &tmdb)]), &ThisPc::default());
        for name in &names[..9] {
            assert_eq!(look(&format!("it is {name}, then"), &private), None, "{name}");
        }
        for name in &names[9..] {
            assert_eq!(look(&format!("it is {name}, then"), &private), Some(Found::TmdbText), "{name}");
        }
    }

    #[test]
    fn two_slashes_after_a_letter_or_a_digit_are_no_path() {
        for text in [".hack//SIGN", "\"raw\": \".hack//SIGN\"", "Zqé//x", "24//7"] {
            assert_eq!(look(text, &Private::default()), None, "{text}");
        }
        for text in ["//zqserver", "a //zqserver", "\"//zqserver\"", ".//zqserver", "smb://zqserver", "a\\//zqserver"] {
            assert_eq!(look(text, &Private::default()), Some(Found::Path), "{text}");
        }
    }

    /// In JSON and in MakeMKV's output `\f` stands for one character; in any other text it starts a folder's name.
    #[test]
    fn a_text_without_escapes_is_read_as_it_stands() {
        for text in ["cannot open Zqshare\\films", "cannot open Zqshare\\new", "Zqshare\\\u{fffd}t\u{fffd}"] {
            assert_eq!(look_plain(text, &Private::default()), Some(Found::Path), "{text}");
        }
        assert_eq!(look_plain("by Zqperson", &private()), Some(Found::UserName));
        assert_eq!(look_plain("C:\\Users\\Zqperson\\x", &private()), Some(Found::UserName));
        for text in ["one \\ two", "\\===== x", "AC/DC, 24/7"] {
            assert_eq!(look_plain(text, &private()), None, "{text}");
        }
        assert_eq!(look("{ \"why\": \"one\\ntwo\" }", &private()), None);
    }

    #[test]
    fn an_address_of_four_numbers_in_the_name_of_the_disc_is_no_hit() {
        let files = [("meta.json", r#"{ "volume_label": "ZQ 10.0.0.1 LIVE" }"#)];
        assert_eq!(found_by("Zqperson", &files, r#""volume_label": "ZQ 10.0.0.1 LIVE""#), None);
        assert_eq!(found_by("Zqperson", &files, "at 10.0.0.1"), Some(Found::Address));
    }

    #[test]
    fn makemkvs_own_address_is_no_hit() {
        let line = "MSG:5021,260,1,\"This application version is too old. Please download the latest version at \
                    http://www.makemkv.com/ or enter a registration key.\",\"%1\",\"http://www.makemkv.com/\"";
        for text in [line, "see https://forum.makemkv.com/forum/viewtopic.php?f=1&t=5.", "http://makemkv.com"] {
            assert_eq!(look(text, &Private::default()), None, "{text}");
        }
        for text in [
            "http://makemkv.com.zq.example/",
            "http://zqmakemkv.com/",
            "http://makemkv.com@zq.example/",
            "http://zq.example/makemkv.com",
        ] {
            assert_eq!(look(text, &Private::default()), Some(Found::Address), "{text}");
        }
    }

    // ------------------------------------------------------------------ the names for the sentences

    #[test]
    fn a_sentence_gets_the_names_the_whole_folders_and_what_was_typed() {
        let review = json!({ "overrides": { "titles": [
            { "role": "cut", "edition": "Zqtyped Cut" }, { "edition": "Extended" }, { "edition": "Zqpublic Cut" },
        ] }, "reviews": [{ "named": { "t00 title": "cut Zqearlier Cut", "t01 title": "feature" } }] })
        .to_string();
        let discdb = json!({ "Titles": [{ "Item": { "Title": "Zqpublic Cut" } }] }).to_string();
        let files = [
            ("settings.json", settings()),
            ("tmdb.json", tmdb()),
            ("review.json", review),
            ("thediscdb-hash.json", discdb),
        ];
        let files: Vec<(&str, &str)> = files.iter().map(|(name, text)| (*name, text.as_str())).collect();
        let private = private_values(&job(&files), &pc());
        let sentences = private.for_sentences();
        for text in [
            "Zqperson", "Zqpérs Önal", "ZQDESKTOP-7", "D:\\Zq data\\lazymkv", "D:\\Zqstage", "\\\\zqnas\\video\\films",
            "/zqshows", "C:\\Zqtools\\ffmpeg.exe", "C:\\Zqagent\\zq.exe", "Zqtmdb: The Title", "Zqoriginal Title",
            "Zqlong Episode", "Zqshort", "Zqtyped Cut", "Zqearlier Cut",
        ] {
            assert!(sentences.contains(&text.to_string()), "{text} is not in {sentences:?}");
        }
        for text in ["zqtuning/data", "java", "Extended", "Zqpublic Cut", "video", "films", "-p"] {
            assert!(!sentences.contains(&text.to_string()), "{text}");
        }
        assert_eq!(look("Zqtyped Cut", &private), None, "a typed name is the first net's alone");
    }

    // ------------------------------------------------------------------ what is told of the disc's names

    /// The advice to use the small form reads more widely than the last look, which stays as it is: a wrong yes costs a
    /// sentence, and a name that it misses can cost the person more.
    #[test]
    fn a_hint_of_a_user_or_of_the_pc_in_a_name_is_told_without_accents_and_word_borders() {
        for (user, name, told) in [
            ("Zqjosé", "ZQJOSE_PARTY", true),
            ("Zqjose", "Zqjosé's party", true),
            ("Zqperson", "Zqperson2019 birthday", true),
            ("Zqperson", "ZQPERSONBIRTHDAY", true),
            ("Zqperson2019", "ZQPERSON_WEDDING", true),
            ("Zqanna Zqberg", "Zqanna party", true),
            ("Zqanna Zqberg", "The ZQBERGS", true),
            ("Zqanna Zqberg", "ZQANNAZQBERG", true),
            ("Zqanna Zqberg", "Zqmia party", false),
            // A word of two letters says too little, but two letters of a script without spaces are a name.
            ("Al Zqberg", "Alpine", false),
            ("张伟 Zqberg", "张伟的婚礼", true),
            ("张 Zqberg", "张力", false),
            // A word that lazymkv writes itself does not count, whether it is the whole name or one word of it.
            ("Video", "Home video", false),
            ("Zqanna Video", "Home video", false),
            ("Vidéo", "VIDEOTHEQUE", false),
            // A hint of fewer than five letters counts only as a whole word, a run of letters.
            ("Eric", "Error Region Code Generic", false),
            ("Eric", "ERIC_PARTY", true),
            ("Eric", "ERIC2019", true),
            ("Eric", "ERICPARTY", false),
            ("Ian", "ALLIANCE_2004_Disclaimer", false),
        ] {
            let private = private_values(&job(&[]), &ThisPc { user_names: texts(&[user]), ..ThisPc::default() });
            assert_eq!(names_this_pc(name, &private), told, "{user}, {name}");
        }
        for (computer, name, told) in [
            ("ZQPC-7", "Backup of ZQPC 7", true),
            ("ZQPC-7", "ZQPCBACKUP", false),
            ("makemkv-rig", "The Rigging", false),
            ("makemkv-rig", "MakeMKVRig backup", true),
            // A short hint with a digit is a run of letters and digits.
            ("ZQ-7", "ZQ7_BACKUP", true),
            ("ZQ-7", "ZQ78_BACKUP", false),
        ] {
            let pc = ThisPc { computer_names: texts(&[computer]), ..ThisPc::default() };
            assert_eq!(names_this_pc(name, &private_values(&job(&[]), &pc)), told, "{computer}, {name}");
        }
    }

    /// The data folder can lie in a user's own folder, and nothing else may say who that is.
    #[test]
    fn a_user_whose_folder_holds_one_of_the_pc_s_folders_is_known_by_name() {
        let private = |folder: &str| {
            let pc = ThisPc { folders: texts(&[folder]), ..ThisPc::default() };
            private_values(&job(&[]), &pc)
        };
        for folder in ["C:\\Users\\Zqother\\copy", "/home/Zqother/copy", "C:\\Users\\Zqother"] {
            assert_eq!(look_plain("Zqother was here", &private(folder)), Some(Found::UserName), "{folder}");
            assert!(names_this_pc("ZQOTHER_FILM", &private(folder)), "{folder}");
        }
        // A folder ends where its text ends, so each word of the name is of the name.
        assert!(names_this_pc("Zqberg party", &private("C:\\Users\\Zqanna Zqberg")));
    }

    /// A name that a path ends in can have ordinary words after it, so its words alone point to nothing.
    #[test]
    fn a_name_that_a_path_ends_in_is_a_hint_only_as_a_whole() {
        let told = |user: &[&str], log: &str, name: &str| {
            let pc = ThisPc { user_names: texts(user), ..ThisPc::default() };
            names_this_pc(name, &private_values(&job(&[("job.log", log)]), &pc))
        };
        // A slash after it says where the name ends, so each of its words is of the name.
        assert!(told(&[], "C:\\Users\\Zqbert Zqtailword\\x", "Zqtailword party"));
        let open = "C:\\Users\\Zqbert Zqtailword";
        assert!(!told(&[], open, "Zqtailword party"));
        assert!(told(&[], open, "ZQBERTZQTAILWORD"));
        assert!(told(&[], open, "Zqbert party"));
        // The same name from the environment is whole, so it gives its words all the same.
        assert!(told(&["Zqbert Zqtailword"], open, "Zqtailword party"));
    }

    /// PR-R4: a value of the disc's own names is excused only where MakeMKV's line can carry it into the report. A
    /// value of an attribute that the first net cuts must not let a private name through in another place. PR-R2 keeps
    /// the two lists apart, so this holds them equal.
    #[test]
    fn a_name_of_the_disc_is_one_that_the_first_net_lets_pass() {
        assert_eq!(OWN_DISC_CODES, lines::DISC_CODES);
        assert_eq!(OWN_TITLE_CODES, lines::TITLE_CODES);
        assert_eq!(OWN_STREAM_CODES, lines::STREAM_CODES);
        let scan = "CINFO:2,0,\"Zq disc\"\nCINFO:23,0,\"Zq date\"\nTINFO:0,2,0,\"Zq title\"\n\
                    TINFO:0,23,0,\"Zq when\"\nSINFO:0,1,2,0,\"Zq track\"\nSINFO:0,1,23,0,\"Zq then\"\n\
                    CINFO:x,0,\"Zq odd\"\nTCOUNT:\"Zq count\"\n";
        assert_eq!(makemkv_names(scan), ["Zq disc", "Zq title", "Zq track"]);
        let pc = ThisPc { user_names: texts(&["Zqperson"]), ..ThisPc::default() };
        let cut = "TINFO:0,23,0,\"Zqperson\"\n";
        assert_eq!(look("\"Zqperson\"", &private_values(&job(&[("scan.txt", cut)]), &pc)), Some(Found::UserName));
    }

    // ------------------------------------------------------------------ the words

    #[test]
    fn the_own_words_are_in_order_and_each_stands_once() {
        for pair in OWN_WORDS.windows(2) {
            assert!(pair[0] < pair[1], "{} and {}", pair[0], pair[1]);
        }
        for word in OWN_WORDS {
            assert!(word.chars().count() > 2 && word.chars().all(is_word) && *word == folded(word), "{word}");
        }
    }

    #[test]
    fn each_kind_has_its_words() {
        let kinds = [
            Found::UserName, Found::ComputerName, Found::Folder, Found::Path, Found::Key, Found::Address,
            Found::TmdbText,
        ];
        let words: std::collections::BTreeSet<String> = kinds.iter().map(Found::to_string).collect();
        assert_eq!(words.len(), kinds.len());
        assert_eq!(Found::UserName.to_string(), "the name of a Windows user");
    }

    /// The look reads a text of several megabytes in one go, also one of a single line or a single word.
    #[test]
    fn a_long_text_takes_no_longer_than_its_length() {
        let private = private();
        let line = "  \"zq\": \"123.4.5 /x//zq zqtmdb zqlong a@b T-aaaa \\\"x\\\" C zqpers\",\n";
        for text in [
            line.repeat(40_000), "a".repeat(2_000_000), "a.1@".repeat(500_000), "/x".repeat(1_000_000),
            "\u{fffd}".repeat(700_000), "x\u{fffd} ".repeat(400_000),
        ] {
            let start = std::time::Instant::now();
            look(&text, &private);
            let head: String = text.chars().take(20).collect();
            assert!(start.elapsed().as_secs() < 60, "{head} took {:?}", start.elapsed());
        }
    }
}
