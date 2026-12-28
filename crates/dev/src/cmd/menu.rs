//! `lazymkv-dev menu show <map> | check <map> --scan <scan> [--evidence DIR] | off <map> | publish <map> --to ROOT |
//! keep ROOT --out DIR | build INPUTS --out DIR | tree JOB --out DIR | replay MAP --runtime FILE --disc NAME --job NAME
//! [--runs N] [--only ID] [--apply] [--launcher FILE --menu-work DIR --java-home DIR] | bind explorer|checker DIR
//! --runtime FILE --disc NAME --job NAME --work DIR [--program FILE] [--folder NAME] [--cap N] [--maxsec N]
//! [--map DIR --ids ID,ID,...] [--launcher FILE --menu-work DIR --java-home DIR] | run RUN --runtime FILE
//! --disc NAME --job NAME --agent FILE [--slug NAME] [--keep-sessions] ... [--launcher FILE --menu-work DIR
//! --java-home DIR] | user-start PROGRAM [ARG...]` (`keep` runs
//! a rip job's copy of the Java menu's files on any folder, see `run_keep`; `build` makes a map folder from stored
//! answers and sessions, see `run_build`; `tree` makes a playable disc tree from a job's kept files, `replay` plays a
//! map's scripts again and `bind` binds a role of the agent's command, see `menu_run.rs`; `run` runs one disc with
//! the user's agent program, see `menu_agent.rs`; `user-start` starts a program with the logged-on user's own rights
//! and prints `started` and `exit CODE`, see `run_user_start`):
//! menu maps at the command line (menu maps design 5.4 and parts 8 and 9; the format and rulings M3-1 to M3-8 are
//! docs/menu-maps/format.md). `show` prints a map, labels as they are; `check` ties it to a scanned disc and prints
//! ids, playlists and numbers only, never a label; `off` lists the choices that need an off-decision, each with its
//! state; `publish` checks a map and copies it and its off-decisions into a maps folder under the disc's ID. Exit:
//! show and off 0, or 2; check 0 when nothing failed, 1 otherwise; publish 0, or 2; 2 for an argument, map or scan
//! problem; 3 for a slug without the evidence clone. Refusals print `lazymkv-dev menu: error: <line>`, one per
//! problem. Only `publish` writes: nothing when a check fails, while a write that fails after the checks (exit 2) may
//! leave the disc's folder or the new map in place. `decide --menu` reads a map with `read_map`, the off-decisions
//! beside it with `read_off` and the recording's playlists with `read_playlists`, and its decision drops a commentary
//! or audio description the map confirms (design 5.4a).

use super::menu_agent::{run_run, RUN_HELP, RUN_USAGE};
use super::menu_run::{
    run_bind, run_replay, run_tree, BIND_HELP, BIND_USAGE, REPLAY_HELP, REPLAY_USAGE, TREE_HELP, TREE_USAGE,
};
use crate::evidence::{os_error_text, read_file_text, resolve_recording, Ctx, Recording, Refused};
use crate::{usage_error, Args};
use lazymkv_core::disc::{disc, Disc};
use lazymkv_core::menu::{
    self, audio_roles_in, disc_folder, needs_decision, parse_off, parse_playlist, role_text, DiscId, Effect, Kind,
    MenuMap, OffDecision, OffDecisions, Playlist, FILE_NAME, MAP_MAX_BYTES, META_WITHOUT_ID, NO_ID_IN_SCAN_FILE,
    NO_META, OFF_FILE_NAME, OFF_MAX_BYTES,
};
use lazymkv_core::recording::files::Meta;
use lazymkv_core::recording::{
    decode_text, py_float_repr, py_repr_str, read_json, read_text, text_mode, Encoding, Errors, Tree,
};
use lazymkv_core::robot::parse;
use lazymkv_core::snapshot::{MENU_FILES_MAX_BYTES, MENU_FILES_MAX_FILES};
use lazymkv_platform::{native_user_starter, UserSpawn};
use lazymkv_tools::MenuFilesKept;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

/// The command's name as typed.
pub(super) const NAME: &str = "menu";
/// argparse's usage lines, under the command's name.
pub(super) const USAGE: &str = "menu [-h] {show,check,off,publish,keep,build,tree,replay,bind,run,user-start} ...";
const SHOW_USAGE: &str = "menu show [-h] map";
const CHECK_USAGE: &str = "menu check [-h] map --scan SCAN [--evidence DIR]";
const OFF_USAGE: &str = "menu off [-h] map";
const PUBLISH_USAGE: &str = "menu publish [-h] map --to ROOT";
const KEEP_USAGE: &str = "menu keep [-h] ROOT --out DIR";
const BUILD_USAGE: &str = "menu build [-h] INPUTS --out DIR";
const USER_START_USAGE: &str = "menu user-start [-h] PROGRAM [ARG ...]";
/// A recording folder's files this command reads.
const SCAN_FILE: &str = "scan.txt";
const META_FILE: &str = "meta.json";
/// Why `read_playlists` read no file for a name: it is not five ASCII digits (MR-13), or the recording has no such
/// playlist file.
const NOT_A_PLAYLIST_NAME: &str = "not a playlist name";
const NO_SUCH_PLAYLIST: &str = "no such file";

/// What -h prints after the usage line.
const HELP: &str = "
Menu maps (menu maps design 5.4): what a disc's menu calls each choice, and the playlist and streams it selects.

  show <map>                 print a map, one line for each part of it, labels as they are
  check <map> --scan SCAN    check a map against a scanned disc; prints ids, playlists and numbers, never a label
  off <map>                  list the choices that need an off-decision, each with its state
  publish <map> --to ROOT    check a map and copy it, with its off-decisions, into ROOT under the disc's ID
  keep ROOT --out DIR        copy the files a disc's Java menu needs from a folder or drive into DIR/menu-files
  build INPUTS --out DIR     make a map folder from stored answers and session folders
  tree JOB --out DIR         make a playable disc tree from a job's kept files, with a stand-in for every clip
  replay MAP --runtime FILE --disc NAME --job NAME   play a map's scripts again and compare their effects
  bind ROLE DIR --runtime FILE --disc NAME --job NAME --work DIR   bind a role of the agent's command
  run RUN --runtime FILE --disc NAME --job NAME --agent FILE   run one disc with the user's own agent program
  user-start PROGRAM [ARG ...]   start a program with the logged-on user's own rights and wait for it

positional arguments:
  {show,check,off,publish,keep,build,tree,replay,bind,run,user-start}

optional arguments:
  -h, --help  show this help message and exit
";
/// What `user-start -h` prints after the usage line.
const USER_START_HELP: &str = "
Starts PROGRAM through the engine's start with the logged-on user's own rights (agent mode step 5, the engine step's
task 8), in PROGRAM's own folder and with no extra variable, and waits for it. Every word after PROGRAM is passed on
untouched, words that start with a dash too; only -h or --help directly after user-start is this verb's own. It is for
the proof of that start on a Windows machine and for nobody's daily use. Prints `started` as soon as the program is
running, then `exit CODE` when it ends (`exit none` when it ended without a code). The program's own output is not
shown. PROGRAM is the program's file, `.exe` included on Windows, and must be a program file, not a `.bat` or `.cmd`.

positional arguments:
  PROGRAM     the program's file to start (`.exe` included on Windows; not a `.bat` or `.cmd`)
  ARG         its arguments

optional arguments:
  -h, --help  show this help message and exit

exit status: 0 when the program was started and waited for, whatever its own code; 2 for an argument error, when the
start fails (the reason is printed on standard error) or when the wait fails.
";
/// What `show -h` prints after the usage line.
const SHOW_HELP: &str = "
positional arguments:
  map         a map folder (its menu-map.json is read) or a map file

optional arguments:
  -h, --help  show this help message and exit

exit status: 0 when the map is printed; 2 for an argument error, or a map that cannot be read or does not pass the
format's rules (every problem is printed on its own line).
";
/// What `check -h` prints after the usage line.
const CHECK_HELP: &str = "
positional arguments:
  map             a map folder (its menu-map.json is read) or a map file

optional arguments:
  -h, --help      show this help message and exit
  --scan SCAN     the scanned disc: a recording folder (its scan.txt and meta.json), a slug under the evidence clone,
                  or a bare scan file (which carries no disc ID, so the map's is not checked)
  --evidence DIR  the evidence clone (default: LAZYMKV_EVIDENCE, else corpus/owner)

exit status: 0 when nothing failed; 1 when an audio or shown subtitle number is outside its scan title's streams, or
the map is of another disc (a playlist the scan does not list is reported, not failed); 2 for an argument error, or a
map or scan that cannot be used; 3 when a slug is given and the evidence clone is absent.
";

/// What `off -h` prints after the usage line.
const OFF_HELP: &str = "
Each audio choice whose wording holds a role word (a commentary, an audio description, the main programme) and that
may mean a switch is off or a track is absent, or that a decision of the off file names, is printed as one line:
STATE<TAB>ID<TAB>TEXT. STATE is `off` or `role` (a decision of menu-off.tsv fits the TEXT), `stale` (a decision names
the ID with another text) or `undecided`. Saving a line with its STATE as `off` or `role` in menu-off.tsv decides it.

positional arguments:
  map         a map folder (its menu-map.json and menu-off.tsv are read) or a map file

optional arguments:
  -h, --help  show this help message and exit

exit status: 0 when the lines are printed; 2 for an argument error, or a map or off file that cannot be read or does
not pass the rules (every problem is printed on its own line).
";
/// What `publish -h` prints after the usage line.
const PUBLISH_HELP: &str = "
Checks a map and its off-decisions, then copies their files, byte for byte, to ROOT/ID/menu-map.json and
ROOT/ID/menu-off.tsv, ID being the map's disc ID in upper case. A menu-off.tsv left in ROOT/ID by an earlier publish
is removed when the map has none. Nothing is written when a check fails; a write that fails after the checks may leave
ROOT/ID or the new map in place. Prints PUBLISHED ID choices=N decisions=M undecided=K.

positional arguments:
  map         a map folder (its menu-map.json and menu-off.tsv are read) or a map file

optional arguments:
  -h, --help  show this help message and exit
  --to ROOT   the maps folder, which must exist; ID is made inside it when missing

exit status: 0 when the map is published; 2 for an argument error, when a check fails (every problem is printed on its
own line, and nothing is written), or when a write fails after the checks (which may leave ROOT/ID or the new map in
place).
";
/// What `keep -h` prints after the usage line (KF-17).
const KEEP_HELP: &str = "
Runs the copy a rip job makes of a disc's Java menu files on any folder or drive, so that the kept set can be checked
and timed by hand: the files a Java menu needs (those under BDMV/JAR, BDMV/BDJO, BDMV/CLIPINF, BDMV/AUXDATA and
CERTIFICATE) are copied, whole or not at all, into DIR/menu-files. The disc's streams and its AACS folder are never
copied. Prints one line: `kept N files, SIZE, in S s`, `already kept`,
`none kept: the disc has no Java menu`, `none kept: over the cap (SIZE in N files)` or `none kept: REASON`.

positional arguments:
  ROOT        the folder or drive holding the disc's files

optional arguments:
  -h, --help  show this help message and exit
  --out DIR   the folder to copy into, which must exist; the files go to DIR/menu-files

exit status: 0 when the files are kept, were already kept, or the disc has no Java menu; 1 when none were kept for
another reason (over the cap, a failed copy); 2 for an argument error or a ROOT that cannot be listed.
";

/// What `build -h` prints after the usage line (MB-13).
const BUILD_HELP: &str = "
Makes the map folder DIR from the answers of an explorer, a checker and a reader and the session folders they name,
which are already stored: it starts no agent and runs no session. INPUTS is a JSON file of the form `lazymkv menu
build inputs v1` (docs/menu-agent/step-4-map-builder.md shows one). The stages run in this order and each prints one
line: `explore choices=N dropped=N`, `select ids=N streams=N`, then, when the inputs hold what the stage needs,
`confirm checked=N kept=N relabelled=N split=N` and `replay replayed=N failed=N`. The last line is
`BUILD ok level=read|checked|replayed choices=N`, with ` reason=no role choice` or ` reason=play has no effect` when
there was nothing to confirm, or, after the lines of the stages that finished, `BUILD failed at STAGE: REASON`.
Nothing printed holds a label, a reading or a path from the inputs.

positional arguments:
  INPUTS      the inputs file (at most 1 MiB)

optional arguments:
  -h, --help  show this help message and exit
  --out DIR   the map folder to make, which must not exist (its parent folders are made when missing)

exit status: 0 when the build ends `BUILD ok`; 1 when it ends `BUILD failed at STAGE` (a failure at explore, a
missing sessions folder or explorer's folder among them, leaves no folder; a later one leaves the map as the last
finished stage made it); 2 for an argument error, an inputs file that cannot be read or does not follow its form (a
slug the map format refuses included), or a DIR that exists.
";

/// A refusal with exit code 2.
fn refused(line: String) -> Refused {
    Refused { code: 2, line }
}

/// The map at `given`: the file `<given>/menu-map.json` when `given` is a folder, else the file itself; the text of the
/// map's path as it is shown (the path as given; for a folder, the path as given without its trailing separators,
/// `/` and the file name, `/` on every system as the crate's other shown paths, or the file name alone for an empty
/// path, the working folder) and the map. The file is UTF-8 with an optional byte-order mark, read strictly. Every
/// problem of `menu::read` becomes one line `<shown>: <problem>` in the refusal (code 2), the lines joined with '\n'.
pub(crate) fn read_map(ctx: &Ctx, given: &str) -> Result<(String, MenuMap), Refused> {
    let (path, shown) = map_path(ctx, given);
    let text = read_file_text(&path, &shown, Encoding::Utf8Sig, Errors::Strict)
        .map_err(|problem| refused(format!("{shown}: {problem}")))?;
    parse_map(&text, &shown).map(|map| (shown, map))
}

/// The file the map `given` names and its shown path (see `read_map`).
fn map_path(ctx: &Ctx, given: &str) -> (PathBuf, String) {
    let path = ctx.abs(given);
    let (path, shown) = if path.is_dir() {
        let folder = given.trim_end_matches(['/', '\\']);
        // An empty folder is the working folder, shown as the file name alone; a folder of separators alone is a root.
        let shown = if given.is_empty() { FILE_NAME.to_string() } else { format!("{folder}/{FILE_NAME}") };
        (path.join(FILE_NAME), shown)
    } else {
        (path, given.to_string())
    };
    (path, shown)
}

/// The map in `text`, or a refusal with one line `<shown>: <problem>` for each problem of `menu::read`.
fn parse_map(text: &str, shown: &str) -> Result<MenuMap, Refused> {
    menu::read(text).map_err(|problems| {
        let lines: Vec<String> = problems.iter().map(|problem| format!("{shown}: {problem}")).collect();
        refused(lines.join("\n"))
    })
}

/// The off-decisions beside the map `given` names (`<folder>/menu-off.tsv`; for a map file, its folder's): none
/// when the file is absent; Refused { code: 2 } with one line `<shown>: <problem>` per problem otherwise (MR-6). The
/// file's shown path is built as `read_map` builds the map's, with `menu-off.tsv` as the file name (for a map file,
/// the given path's folder part, or the file name alone when it has none), and the file is read as the map is:
/// UTF-8 with an optional byte-order mark, strictly (`read_file_text` with `Utf8Sig`), then `menu::parse_off`.
pub(crate) fn read_off(ctx: &Ctx, given: &str) -> Result<OffDecisions, Refused> {
    let (path, shown) = off_path(ctx, given);
    if !path.exists() {
        return Ok(OffDecisions::default());
    }
    let text = read_file_text(&path, &shown, Encoding::Utf8Sig, Errors::Strict)
        .map_err(|problem| refused(format!("{shown}: {problem}")))?;
    parse_off_text(&text, &shown)
}

/// The off file beside the map `given` names and its shown path (see `read_off`).
fn off_path(ctx: &Ctx, given: &str) -> (PathBuf, String) {
    let path = ctx.abs(given);
    let (path, shown) = if path.is_dir() {
        let folder = given.trim_end_matches(['/', '\\']);
        let shown = if given.is_empty() { OFF_FILE_NAME.to_string() } else { format!("{folder}/{OFF_FILE_NAME}") };
        (path.join(OFF_FILE_NAME), shown)
    } else {
        let shown = match given.rfind(['/', '\\']) {
            Some(at) => format!("{}/{OFF_FILE_NAME}", &given[..at]),
            None => OFF_FILE_NAME.to_string(),
        };
        (path.parent().map_or_else(|| PathBuf::from(OFF_FILE_NAME), |folder| folder.join(OFF_FILE_NAME)), shown)
    };
    (path, shown)
}

/// The decisions in `text`, or a refusal with one line `<shown>: <problem>` for each problem of `parse_off`.
fn parse_off_text(text: &str, shown: &str) -> Result<OffDecisions, Refused> {
    parse_off(text).map_err(|problems| {
        let lines: Vec<String> = problems.iter().map(|problem| format!("{shown}: {problem}")).collect();
        refused(lines.join("\n"))
    })
}

/// Each named playlist of the recording, `nav/BDMV/PLAYLIST/<name>.mpls`: parsed, or why not (`not a playlist
/// name` for a name that is not five ASCII digits, which is not looked up (MR-13); `no such file`; the read error;
/// `parse_playlist`'s sentence). Every name requested has an entry, keyed as requested.
pub(crate) fn read_playlists(rec: &Recording, names: &BTreeSet<String>) -> BTreeMap<String, Result<Playlist, String>> {
    let folder = rec.dir.join("nav").join("BDMV").join("PLAYLIST");
    let read = |name: &str| -> Result<Playlist, String> {
        // MR-13: a map's playlist string reaches the file system only as five ASCII digits.
        if name.len() != 5 || !name.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(NOT_A_PLAYLIST_NAME.to_string());
        }
        let key = folder.join(&format!("{name}.mpls"));
        if !rec.tree.is_file(&key) {
            return Err(NO_SUCH_PLAYLIST.to_string());
        }
        let bytes = rec.tree.read(&key).map_err(|error| error.to_string())?;
        parse_playlist(&bytes)
    };
    names.iter().map(|name| (name.clone(), read(name))).collect()
}

/// A recording's disc ID, its meta.json `disc_id` (M3-6): `Absent(NO_META)` when the recording has no meta.json,
/// `Absent(META_WITHOUT_ID)` when `disc_id` is missing, null or empty (surrounding white space left off), else
/// `Known`. A meta.json that cannot be read or decoded is Refused { code: 2, "<path>: <problem>" }.
pub(crate) fn disc_id_of(rec: &Recording) -> Result<DiscId, Refused> {
    let key = rec.dir.join(META_FILE);
    if !rec.tree.is_file(&key) {
        return Ok(DiscId::Absent(NO_META.to_string()));
    }
    let meta: Meta =
        read_json(&rec.tree, &key).map_err(|problem| refused(format!("{}: {problem}", rec.tree.display(&key))))?;
    Ok(match meta.disc_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        Some(id) => DiscId::Known(id.to_string()),
        None => DiscId::Absent(META_WITHOUT_ID.to_string()),
    })
}

/// The typed disc of a scan's text (spec 9.4), read through text mode; `disc::disc`'s refusal is prefixed by `shown`,
/// the sentence as `menu::line_text` shows it (it may quote a scan's text, such as attribute 19's, which a scan line
/// can carry with a character that breaks a printed line). A disc with no title is refused too, `<shown>: the scan lists no title`: the robot reader skips every line it does
/// not know, so a file that is not a scan, or an empty scan.txt, would otherwise pass with nothing checked.
fn typed_disc(text: &str, shown: &str) -> Result<Disc, Refused> {
    let refusal = |sentence: String| refused(format!("{shown}: {}", menu::line_text(&sentence)));
    let typed = disc(&parse(&text_mode(text))).map_err(refusal)?;
    if typed.titles.is_empty() {
        return Err(refused(format!("{shown}: the scan lists no title")));
    }
    Ok(typed)
}

/// The scanned disc `--scan` names and its ID: a bare scan file (`ctx.abs(scan).is_file()`; its ID is absent, with the
/// reason `NO_ID_IN_SCAN_FILE`), else a recording (`resolve_recording`: a folder, or a slug under the evidence clone,
/// code 3 when the clone is absent) read as its scan.txt and meta.json. No stale-copy gate: the check reads no TMDb
/// copy.
fn scanned(ctx: &Ctx, scan: &str, evidence: Option<&str>) -> Result<(Disc, DiscId), Refused> {
    let file = ctx.abs(scan);
    if file.is_file() {
        let text = read_file_text(&file, scan, Encoding::Utf8, Errors::Replace).map_err(refused)?;
        return Ok((typed_disc(&text, scan)?, DiscId::Absent(NO_ID_IN_SCAN_FILE.to_string())));
    }
    let rec = resolve_recording(ctx, evidence, scan)?;
    let key = rec.dir.join(SCAN_FILE);
    let text = read_text(&rec.tree, &key, Encoding::Utf8, Errors::Replace).map_err(refused)?;
    let typed = typed_disc(&text, &rec.tree.display(&key))?;
    Ok((typed, disc_id_of(&rec)?))
}

/// Prints a refusal, one `lazymkv-dev menu: error: <line>` for each of its lines; its exit code.
fn refuse(err: &mut dyn Write, refusal: &Refused) -> i32 {
    for line in refusal.line.split('\n') {
        let _ = writeln!(err, "lazymkv-dev {NAME}: error: {line}");
    }
    refusal.code
}

/// A number of an effect: the digits, or `none`.
fn number(n: Option<i64>) -> String {
    n.map_or_else(|| "none".to_string(), |n| n.to_string())
}

/// What an entry selects: `playlist P, audio A, subtitle S shown|off` (P is `menu::playlist_text`), or `no effect
/// (<note>)` (the note as `menu::line_text` shows it).
fn effect_text(effect: Option<&Effect>, note: &str) -> String {
    match effect {
        Some(e) => format!(
            "playlist {}, audio {}, subtitle {} {}",
            menu::playlist_text(&e.playlist),
            number(e.audio),
            number(e.subtitle),
            if e.subtitle_shown { "shown" } else { "off" }
        ),
        None => format!("no effect ({})", menu::line_text(note)),
    }
}

/// The lines `menu show` prints, the map's text as it is, except that free text holding a character that breaks a
/// line (a control character, U+2028 or U+2029: the writer keeps them out of a label, not out of a section, a note, a
/// script, a `made` value or a `not_mapped` item) is quoted and escaped (`menu::line_text`), and the IDs and playlists
/// print as `menu::id_text` and `menu::playlist_text` show them, so that no text of a map can break a line or forge
/// one.
fn show_lines(map: &MenuMap) -> Vec<String> {
    let text = |value: Option<&str>, absent: &str| value.map_or_else(|| absent.to_string(), menu::line_text);
    let id = |value: Option<&str>| value.map_or_else(|| "none".to_string(), menu::id_text);
    let made = |key: &str| text(map.made.get(key).and_then(serde_json::Value::as_str), "unknown");
    let seconds = map.start.seconds_to_menu.map_or_else(|| "unknown".to_string(), py_float_repr);
    let mut lines = vec![
        format!(
            "map {}: format {}, level {}, {} choices",
            map.disc.slug,
            text(map.disc.format.as_deref(), "unknown"),
            menu::map_level(map).word(),
            map.choices.len()
        ),
        format!("made by {}, checked by {}, {}", made("by"), made("checked_by"), made("date")),
        format!("disc_id_sha1 {}", id(map.disc.disc_id_sha1.as_deref())),
        format!("listing_sig {}", id(map.disc.listing_sig.as_deref())),
        format!(
            "start: {}, {} passed, {} s to the menu",
            text(map.start.script.as_deref(), "none"),
            map.start.passed.len(),
            seconds
        ),
        format!(
            "play: {} -> {} [{}]",
            menu::line_text(&map.play.label),
            effect_text(map.play.effect.as_ref(), &map.play.check.note),
            map.play.check.level.word()
        ),
    ];
    for choice in &map.choices {
        let same = if choice.differs_from_play == Some(false) { ", same as play" } else { "" };
        lines.push(format!(
            "{} {} {} {} {} -> {}{} [{}]",
            choice.id,
            choice.kind.word(),
            choice.surface.word(),
            choice.applies.word(),
            menu::line_text(&choice.shown_label()),
            effect_text(choice.effect.as_ref(), &choice.check.note),
            same,
            choice.check.level.word()
        ));
    }
    lines.extend(map.not_mapped.iter().map(|item| format!("not mapped: {}", menu::line_text(item))));
    lines.push(format!("quirks: {}", map.quirks.len()));
    lines
}

/// `menu show <map>`: the map's lines on `out`, exit 0; a refusal as `refuse` prints it.
fn run_show(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let words = match Args::new(rest, &[]).positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let given = match words.as_slice() {
        [] => return usage_error(err, "menu show", SHOW_USAGE, "the following arguments are required: map"),
        [given] => given,
        [_, extra @ ..] => {
            return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", extra.join(" ")));
        }
    };
    match read_map(ctx, given) {
        Ok((_, map)) => {
            for line in show_lines(&map) {
                let _ = writeln!(out, "{line}");
            }
            0
        }
        Err(refusal) => refuse(err, &refusal),
    }
}

/// The lines `menu off` prints for a map: for each audio choice, in map order, that a decision names with another text
/// (whatever its role words: the lines `menu publish` refuses as stale), or whose `role_text` holds a role word and
/// that the net catches or a decision names, its state (`off` or `role` when a decision fits, `stale` when a decision
/// names the id with another text, else `undecided`), its id and its `role_text`.
fn off_rows(map: &MenuMap, off: &OffDecisions) -> Vec<(&'static str, String, String)> {
    let mut rows = Vec::new();
    for choice in map.choices.iter().filter(|choice| choice.kind == Kind::Audio) {
        let text = role_text(&choice.section, &choice.label);
        let named = off.text(&choice.id).is_some();
        let state = match off.fits(&choice.id, &text) {
            Some(OffDecision::Off) => "off",
            Some(OffDecision::Role) => "role",
            None if named => "stale",
            None => "undecided",
        };
        let stale = state == "stale";
        if !stale && (audio_roles_in(&text).is_empty() || !(named || needs_decision(&text))) {
            continue;
        }
        rows.push((state, choice.id.clone(), text));
    }
    rows
}

/// `menu off <map>`: one line for each choice that needs an off-decision, exit 0; a refusal as `refuse` prints it.
fn run_off(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let words = match Args::new(rest, &[]).positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let given = match words.as_slice() {
        [] => return usage_error(err, "menu off", OFF_USAGE, "the following arguments are required: map"),
        [given] => given,
        [_, extra @ ..] => {
            return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", extra.join(" ")));
        }
    };
    match read_map(ctx, given).and_then(|(_, map)| read_off(ctx, given).map(|off| (map, off))) {
        Ok((map, off)) => {
            for (state, id, text) in off_rows(&map, &off) {
                let _ = writeln!(out, "{state}\t{id}\t{text}");
            }
            0
        }
        Err(refusal) => refuse(err, &refusal),
    }
}

/// The bytes of the file at `path`, shown as `shown`, or why not: a refusal line is added to `lines` for a file over
/// `limit` bytes (its size read from its metadata, the file not read) or one that cannot be read.
fn read_source(path: &Path, shown: &str, limit: u64, lines: &mut Vec<String>) -> Option<Vec<u8>> {
    if let Ok(meta) = std::fs::metadata(path) {
        if meta.len() > limit {
            lines.push(format!("{shown}: {} bytes is over the limit of {limit}", meta.len()));
            return None;
        }
    }
    match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) => {
            lines.push(format!("{shown}: {}", os_error_text(&error, shown)));
            None
        }
    }
}

/// Adds the problems of a refusal to `lines`, and gives the value of an accepted one.
fn collect<T>(found: Result<T, Refused>, lines: &mut Vec<String>) -> Option<T> {
    match found {
        Ok(value) => Some(value),
        Err(refusal) => {
            lines.extend(refusal.line.split('\n').map(String::from));
            None
        }
    }
}

/// An I/O failure of a write at `shown` as a refusal.
fn write_failed(error: &std::io::Error, shown: &str) -> Refused {
    refused(format!("{shown}: {}", os_error_text(error, shown)))
}

/// What `check_publish` found fit to write: the disc's folder (as a path and as shown), the files' bytes (the off
/// file's only when the map has one) and the line to print.
struct Checked {
    folder: PathBuf,
    shown_folder: String,
    map_bytes: Vec<u8>,
    off_bytes: Option<Vec<u8>>,
    summary: String,
}

/// The `role_text` of the map's audio choice `id`, if it has one.
fn stale_wording(map: &MenuMap, id: &str) -> Option<String> {
    map.choices
        .iter()
        .find(|choice| choice.kind == Kind::Audio && choice.id == id)
        .map(|choice| role_text(&choice.section, &choice.label))
}

/// Checks everything `menu publish` needs, writing nothing: the map's and the off file's sizes (from their metadata,
/// before they are read), their problems, the map's disc ID, each stale line, and the folders.
fn check_publish(ctx: &Ctx, given: &str, to: &str) -> Result<Checked, Refused> {
    let mut lines = Vec::new();
    let (map_file, map_shown) = map_path(ctx, given);
    let (off_file, off_shown) = off_path(ctx, given);
    let decode = |bytes: &[u8], shown: &str| {
        decode_text(bytes, Encoding::Utf8Sig, Errors::Strict).map_err(|problem| refused(format!("{shown}: {problem}")))
    };
    let map_bytes = read_source(&map_file, &map_shown, MAP_MAX_BYTES, &mut lines);
    let map = map_bytes
        .as_deref()
        .and_then(|bytes| collect(decode(bytes, &map_shown).and_then(|text| parse_map(&text, &map_shown)), &mut lines));
    // No off file is no decisions; one too large to read or with problems is refused, and no decision is known.
    // Asked once, so the read and the meaning of its result rest on the same answer.
    let off_exists = off_file.exists();
    let off_bytes = if off_exists { read_source(&off_file, &off_shown, OFF_MAX_BYTES, &mut lines) } else { None };
    let off = match (&off_bytes, off_exists) {
        (Some(bytes), _) => collect(decode(bytes, &off_shown).and_then(|text| parse_off_text(&text, &off_shown)), &mut lines),
        (None, true) => None,
        (None, false) => Some(OffDecisions::default()),
    };
    let mut name = None;
    if let Some(map) = &map {
        name = disc_folder(map.disc.disc_id_sha1.as_deref().unwrap_or(""));
        if name.is_none() {
            lines.push(format!("{map_shown}: the map has no disc ID, so no job could find it"));
        }
        if let Some(off) = &off {
            for id in off.ids() {
                let Some(wording) = stale_wording(map, id) else { continue };
                if off.text(id) != Some(wording.as_str()) {
                    lines.push(format!(
                        "{off_shown}: {id} is stale: the map's text is {}, the line's is {}",
                        py_repr_str(&wording),
                        py_repr_str(off.text(id).unwrap_or(""))
                    ));
                }
            }
        }
    }
    let root = ctx.abs(to);
    let shown_root = to.trim_end_matches(['/', '\\']);
    let mut folder = None;
    if !root.is_dir() {
        lines.push(format!("{to}: not a folder"));
    } else if let Some(name) = &name {
        let path = root.join(name);
        let shown = format!("{shown_root}/{name}");
        if path.exists() && !path.is_dir() {
            lines.push(format!("{shown}: not a folder"));
        } else {
            folder = Some((path, shown));
        }
    }
    if !lines.is_empty() {
        return Err(refused(lines.join("\n")));
    }
    let (Some(map), Some(map_bytes), Some(name), Some((folder, shown_folder))) = (map, map_bytes, name, folder) else {
        return Err(refused(format!("{map_shown}: nothing to publish")));
    };
    let rows = off_rows(&map, &off.unwrap_or_default());
    let fitting = rows.iter().filter(|(state, _, _)| matches!(*state, "off" | "role")).count();
    let undecided = rows.iter().filter(|(state, _, _)| *state == "undecided").count();
    let summary = format!("PUBLISHED {name} choices={} decisions={fitting} undecided={undecided}", map.choices.len());
    Ok(Checked { folder, shown_folder, map_bytes, off_bytes, summary })
}

/// `menu publish <map> --to ROOT`: after every check has passed, makes ROOT/ID when it is missing, writes the map's
/// bytes and the off file's (or removes an old off file there when the map has none), and prints the `PUBLISHED` line.
fn run_publish(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut parsed = Args::new(rest, &["--to"]);
    let to = match parsed.flag("--to") {
        Ok(to) => to,
        Err(message) => return usage_error(err, "menu publish", PUBLISH_USAGE, &message),
    };
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("map");
    }
    if to.is_none() {
        missing.push("--to");
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, "menu publish", PUBLISH_USAGE, &message);
    }
    if words.len() > 1 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[1..].join(" ")));
    }
    let to = to.unwrap_or_default();
    let checked = match check_publish(ctx, &words[0], &to) {
        Ok(checked) => checked,
        Err(refusal) => return refuse(err, &refusal),
    };
    let written = (|| {
        if !checked.folder.exists() {
            std::fs::create_dir(&checked.folder).map_err(|error| write_failed(&error, &checked.shown_folder))?;
        }
        let map_at = checked.folder.join(FILE_NAME);
        lazymkv_platform::write_atomic(&map_at, &checked.map_bytes)
            .map_err(|error| write_failed(&error, &format!("{}/{FILE_NAME}", checked.shown_folder)))?;
        let off_at = checked.folder.join(OFF_FILE_NAME);
        let shown = format!("{}/{OFF_FILE_NAME}", checked.shown_folder);
        match &checked.off_bytes {
            Some(bytes) => lazymkv_platform::write_atomic(&off_at, bytes).map_err(|error| write_failed(&error, &shown)),
            None => match std::fs::remove_file(&off_at) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(write_failed(&error, &shown)),
                _ => Ok(()),
            },
        }
    })();
    match written {
        Ok(()) => {
            let _ = writeln!(out, "{}", checked.summary);
            0
        }
        Err(refusal) => refuse(err, &refusal),
    }
}

/// `menu keep ROOT --out DIR` (KF-17): lists ROOT, runs `keep_menu_files` into DIR with the two caps and no stop, and
/// prints its one line; exit 0 when the files are kept, were already kept or the disc has no Java menu, 1 for any
/// other outcome, 2 for a usage error or a ROOT that cannot be listed.
fn run_keep(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut parsed = Args::new(rest, &["--out"]);
    let dir = match parsed.flag("--out") {
        Ok(dir) => dir,
        Err(message) => return usage_error(err, "menu keep", KEEP_USAGE, &message),
    };
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("ROOT");
    }
    if dir.is_none() {
        missing.push("--out");
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, "menu keep", KEEP_USAGE, &message);
    }
    if words.len() > 1 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[1..].join(" ")));
    }
    let root = ctx.abs(&words[0]);
    let job_dir = ctx.abs(&dir.unwrap_or_default());
    let listing = match lazymkv_tools::list_files(&root) {
        Ok(listing) => listing,
        Err(error) => return refuse(err, &refused(os_error_text(&error, &words[0]))),
    };
    let never_stops = || None;
    let started = std::time::Instant::now();
    let kept = lazymkv_tools::keep_menu_files(
        &root,
        &listing,
        &job_dir,
        MENU_FILES_MAX_BYTES,
        MENU_FILES_MAX_FILES,
        &never_stops,
    );
    let seconds = started.elapsed().as_secs_f64();
    let (line, code) = match kept {
        MenuFilesKept::Kept { files, bytes } => {
            (format!("kept {files} files, {}, in {seconds:.1} s", lazymkv_tools::size_text(bytes)), 0)
        }
        MenuFilesKept::AlreadyKept => ("already kept".to_string(), 0),
        MenuFilesKept::NoJavaMenu => ("none kept: the disc has no Java menu".to_string(), 0),
        MenuFilesKept::OverCap { files, bytes } => {
            (format!("none kept: over the cap ({} in {files} files)", lazymkv_tools::size_text(bytes)), 1)
        }
        MenuFilesKept::Failed { reason } => (format!("none kept: {reason}"), 1),
        MenuFilesKept::Stopped(_) => ("none kept: the copy was stopped".to_string(), 1),
    };
    let _ = writeln!(out, "{line}");
    code
}

/// `menu build INPUTS --out DIR` (MB-13): reads the inputs, runs `build_all` and prints the lines of the stages that
/// finished and the last line `BUILD ok level=L choices=N[ reason=WORDS]` or `BUILD failed at STAGE: REASON` (FR-1)
/// on `out`; exit 0 or 1; 2 for a
/// usage error, an inputs file that cannot be used or a DIR that exists. Nothing from the inputs is printed.
fn run_build(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut parsed = Args::new(rest, &["--out"]);
    let dir = match parsed.flag("--out") {
        Ok(dir) => dir,
        Err(message) => return usage_error(err, "menu build", BUILD_USAGE, &message),
    };
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("INPUTS");
    }
    if dir.is_none() {
        missing.push("--out");
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, "menu build", BUILD_USAGE, &message);
    }
    if words.len() > 1 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[1..].join(" ")));
    }
    let map_dir = ctx.abs(&dir.unwrap_or_default());
    if std::fs::symlink_metadata(&map_dir).is_ok() {
        return refuse(err, &refused("the --out folder already exists".to_string()));
    }
    let inputs = match lazymkv_tools::menu_build::read_inputs(&ctx.abs(&words[0])) {
        Ok(inputs) => inputs,
        Err(error) => return refuse(err, &refused(error.0)),
    };
    let built = lazymkv_tools::menu_build::build_all(&inputs, &map_dir);
    let outcome = match built {
        Ok(outcome) => outcome,
        Err(failure) => {
            for line in &failure.lines {
                let _ = writeln!(out, "{line}");
            }
            let _ = writeln!(out, "BUILD failed at {failure}");
            return 1;
        }
    };
    for line in &outcome.lines {
        let _ = writeln!(out, "{line}");
    }
    let read_back = lazymkv_platform::read_plain(&map_dir.join(FILE_NAME), MAP_MAX_BYTES)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| menu::read(&text).ok());
    let Some(map) = read_back else {
        let _ = writeln!(out, "BUILD failed at {}: the map cannot be read back", outcome.stage);
        return 1;
    };
    let reason = outcome.reason.map(|words| format!(" reason={words}")).unwrap_or_default();
    let _ = writeln!(out, "BUILD ok level={} choices={}{reason}", menu::map_level(&map).word(), map.choices.len());
    0
}

/// `menu check <map> --scan <scan> [--evidence DIR]`: the check's lines on `out`; exit 0 when nothing failed, else 1.
fn run_check(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut parsed = Args::new(rest, &["--scan", "--evidence"]);
    let (scan, evidence) = match (parsed.flag("--scan"), parsed.flag("--evidence")) {
        (Ok(scan), Ok(evidence)) => (scan, evidence),
        (Err(message), _) | (_, Err(message)) => return usage_error(err, "menu check", CHECK_USAGE, &message),
    };
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("map");
    }
    if scan.is_none() {
        missing.push("--scan");
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, "menu check", CHECK_USAGE, &message);
    }
    if words.len() > 1 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[1..].join(" ")));
    }
    let scan = scan.unwrap_or_default();
    let found = read_map(ctx, &words[0])
        .and_then(|(_, map)| scanned(ctx, &scan, evidence.as_deref()).map(|scanned| (map, scanned)));
    let (map, (disc, disc_id)) = match found {
        Ok(found) => found,
        Err(refusal) => return refuse(err, &refusal),
    };
    let report = menu::check(&map, &disc, menu::identity(&map, &disc_id));
    for line in &report.lines {
        let _ = writeln!(out, "{line}");
    }
    i32::from(report.failed != 0)
}

/// `menu user-start PROGRAM [ARG...]` (the engine step's task 8): starts PROGRAM, the program's file (`.exe` included
/// on Windows; a program file, not a `.bat` or `.cmd`), with `native_user_starter()` in PROGRAM's own folder and with
/// no extra variable, prints `started`, waits and prints `exit CODE` (`exit none` for a child that ended without a
/// code). Every word after PROGRAM is the program's. Exit 0 when the program was started and waited for, whatever its
/// code; 2 for a missing PROGRAM, a failed start (the `UserStartError`'s sentence on standard error) or a failed wait.
fn run_user_start(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some((program, args)) = rest.split_first() else {
        let message = "the following arguments are required: PROGRAM";
        return usage_error(err, "menu user-start", USER_START_USAGE, message);
    };
    let program = ctx.abs(program);
    let cwd = program.parent().map(Path::to_path_buf).unwrap_or_else(|| ctx.cwd.clone());
    let spawn = UserSpawn { program, args: args.to_vec(), env: Vec::new(), cwd };
    let mut child = match native_user_starter().start(&spawn) {
        Ok(child) => child,
        Err(error) => {
            let _ = writeln!(err, "lazymkv-dev menu user-start: {error}");
            return 2;
        }
    };
    let _ = writeln!(out, "started");
    let _ = out.flush();
    match child.wait() {
        Ok(Some(code)) => {
            let _ = writeln!(out, "exit {code}");
        }
        Ok(None) => {
            let _ = writeln!(out, "exit none");
        }
        Err(error) => {
            let _ = writeln!(err, "lazymkv-dev menu user-start: the wait failed: {}", error.kind());
            return 2;
        }
    }
    0
}

/// `lazymkv-dev menu`: `show <map>`, `check <map> --scan <scan> [--evidence DIR]`, `off <map>` and
/// `publish <map> --to ROOT` and `keep ROOT --out DIR`. `-h` before or after a verb
/// prints that usage and exits 0; an unknown verb is argparse's invalid-choice line, exit 2.
pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let Some(command) = args.first() else {
        return usage_error(err, NAME, USAGE, "the following arguments are required: command");
    };
    let rest = &args[1..];
    let help = rest.iter().take_while(|word| word.as_str() != "--").any(|word| word == "-h" || word == "--help");
    let (usage, text) = match command.as_str() {
        "-h" | "--help" => (USAGE, HELP),
        "user-start" if matches!(rest.first().map(String::as_str), Some("-h" | "--help")) => {
            (USER_START_USAGE, USER_START_HELP)
        }
        "user-start" => return run_user_start(ctx, rest, out, err),
        "show" if help => (SHOW_USAGE, SHOW_HELP),
        "check" if help => (CHECK_USAGE, CHECK_HELP),
        "off" if help => (OFF_USAGE, OFF_HELP),
        "publish" if help => (PUBLISH_USAGE, PUBLISH_HELP),
        "keep" if help => (KEEP_USAGE, KEEP_HELP),
        "build" if help => (BUILD_USAGE, BUILD_HELP),
        "tree" if help => (TREE_USAGE, TREE_HELP),
        "replay" if help => (REPLAY_USAGE, REPLAY_HELP),
        "bind" if help => (BIND_USAGE, BIND_HELP),
        "run" if help => (RUN_USAGE, RUN_HELP),
        "show" => return run_show(ctx, rest, out, err),
        "check" => return run_check(ctx, rest, out, err),
        "off" => return run_off(ctx, rest, out, err),
        "publish" => return run_publish(ctx, rest, out, err),
        "keep" => return run_keep(ctx, rest, out, err),
        "build" => return run_build(ctx, rest, out, err),
        "tree" => return run_tree(ctx, rest, out, err),
        "replay" => return run_replay(ctx, rest, out, err),
        "bind" => return run_bind(ctx, rest, out, err),
        "run" => return run_run(ctx, rest, out, err),
        other => {
            let message = format!(
                "argument command: invalid choice: {} \
                 (choose from 'show', 'check', 'off', 'publish', 'keep', 'build', 'tree', 'replay', 'bind', 'run', \
                 'user-start')",
                py_repr_str(other)
            );
            return usage_error(err, NAME, USAGE, &message);
        }
    };
    let _ = writeln!(out, "usage: lazymkv-dev {usage}");
    let _ = write!(out, "{text}");
    0
}

#[cfg(test)]
mod tests {
    use super::{disc_id_of, read_map, read_off, read_playlists, run};
    use std::fs;
    use crate::evidence::{resolve_recording, Ctx, Refused};
    use crate::testutil::{call, printed, Scratch, ScratchExt};
    use lazymkv_core::disc::disc;
    use lazymkv_core::menu::{
        self, made_up_playlist, parse_off, parse_playlist, DiscId, MadeUpItem, OffDecisions, FILE_NAME, FIXTURE,
        META_WITHOUT_ID, NO_META, OFF_FILE_NAME, MAP_MAX_BYTES, OFF_MAX_BYTES,
    };
    use std::collections::BTreeSet;
    use lazymkv_core::robot::parse;
    use lazymkv_core::testsupport::{menu_scan_text, scan_text};
    use lazymkv_platform::StdProcessGuard;
    use lazymkv_tools::menu_run::briefs::{brief, BriefRole};
    use lazymkv_tools::menu_run::command::{main_with, read_state, Role, StateView, CHECK_RUNS_DEFAULT, STATE_FILE};
    use lazymkv_tools::menu_run::places::real_path;

    /// The made-up map's `disc.disc_id_sha1`.
    const FIXTURE_ID: &str = "0123456789ABCDEF0123456789ABCDEF01234567";
    /// The map folder and the recording folder of `world`, as the command line gives them (relative to the context).
    const MAP_DIR: &str = "maps/made-up-1";
    const REC_DIR: &str = "rec/made-up-1";
    /// The usage line `menu -h` prints first.
    const ALL_USAGE: &str =
        "usage: lazymkv-dev menu [-h] {show,check,off,publish,keep,build,tree,replay,bind,run,user-start} ...\n";

    /// A scratch folder holding the made-up map in `MAP_DIR` and the made-up scan as `REC_DIR`'s scan.txt, with a
    /// meta.json holding `disc_id` when one is given.
    fn world(tag: &str, disc_id: Option<&str>) -> Scratch {
        let tmp = Scratch::new(tag);
        tmp.write(&format!("{MAP_DIR}/{FILE_NAME}"), FIXTURE);
        tmp.write(&format!("{REC_DIR}/scan.txt"), menu_scan_text());
        if let Some(id) = disc_id {
            tmp.write(&format!("{REC_DIR}/meta.json"), format!("{{\"disc_id\": \"{id}\"}}"));
        }
        tmp
    }

    /// One run of `menu` with the arguments, in `tmp`; (exit code, stdout, stderr).
    fn menu_run(tmp: &Scratch, args: &[&str]) -> (i32, String, String) {
        call(run, &Ctx::for_test(&tmp.0), args)
    }

    /// The path of the map file as `read_map` shows it for the folder `dir`: joined with `/` on every system.
    fn shown(dir: &str) -> String {
        format!("{dir}/{FILE_NAME}")
    }

    #[test]
    fn menu_show_prints_the_made_up_map_line_by_line() {
        let tmp = world("menu-show", None);
        let (code, out, err) = menu_run(&tmp, &["show", MAP_DIR]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(
            out,
            printed(&[
                "map made-up-1: format uhd, level read, 9 choices",
                "made by agent-explorer, checked by agent-checker, 2026-11-17",
                "disc_id_sha1 0123456789ABCDEF0123456789ABCDEF01234567",
                "listing_sig 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "start: scripts/start.txt, 1 passed, 12.5 s to the menu",
                "play: PLAY -> playlist 00800, audio 1, subtitle 1 off [replayed]",
                "c001 audio main at-play SETUP > AUDIO: Language A 5.1 -> playlist 00800, audio 1, subtitle 1 off, same as play [replayed]",
                "c002 audio main at-play SETUP > AUDIO: Language B 5.1 -> playlist 00800, audio 2, subtitle 3 shown [replayed]",
                "c003 audio main at-play SETUP > AUDIO: COMMENTARY 1 -> playlist 00800, audio 3, subtitle 1 off [checked]",
                "c004 subtitle main at-play SETUP > SUBTITLES: Language A -> playlist 00800, audio 1, subtitle 2 shown [replayed]",
                "c005 subtitle main at-play SETUP > SUBTITLES: OFF -> playlist 00800, audio 1, subtitle 2 off, same as play [replayed]",
                "c006 subtitle popup immediately POP-UP > SUBTITLES: Langue C — ÉTÉ -> playlist 00800, audio 1, subtitle 3 shown [read]",
                "c007 bonus main at-play EXTRAS: Bonus 1 -> playlist 01001, audio 1, subtitle none off [replayed]",
                "c008 version main at-play PLAY > VERSIONS: Version 2 -> playlist 00801, audio 1, subtitle 1 off [replayed]",
                "c009 audio main at-play SETUP > AUDIO: Language D -> no effect (no final state) [read]",
                "not mapped: SCENES",
                "quirks: 1",
            ])
        );
    }

    #[test]
    fn menu_show_prints_unknown_for_what_the_map_does_not_say_and_seconds_as_python_does() {
        let tmp = world("menu-show-unknown", None);
        let whole = FIXTURE.replacen("\"seconds_to_menu\": 12.5", "\"seconds_to_menu\": 13", 1);
        let bare = whole.replacen("\"seconds_to_menu\": 13", "\"seconds_to_menu\": null", 1);
        let bare = bare
            .replacen("\"format\": \"uhd\"", "\"format\": null", 1)
            .replacen("\"script\": \"scripts/start.txt\"", "\"script\": null", 1);
        let mut bare: serde_json::Value = serde_json::from_str(&bare).unwrap();
        bare["made"] = serde_json::json!({});
        let bare = bare.to_string();
        assert!(menu::read(&whole).is_ok() && menu::read(&bare).is_ok());
        tmp.write("whole.json", whole);
        tmp.write("bare.json", bare);
        let (code, out, _) = menu_run(&tmp, &["show", "whole.json"]);
        assert_eq!(code, 0);
        assert!(out.contains("\nstart: scripts/start.txt, 1 passed, 13.0 s to the menu\n"), "{out}");
        let (code, out, _) = menu_run(&tmp, &["show", "bare.json"]);
        assert_eq!(code, 0);
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "map made-up-1: format unknown, level read, 9 choices");
        assert_eq!(lines[1], "made by unknown, checked by unknown, unknown");
        assert_eq!(lines[4], "start: none, 1 passed, unknown s to the menu");
    }

    #[test]
    fn menu_show_escapes_map_text_that_would_break_a_line() {
        let tmp = world("menu-show-escaped", None);
        let mut map: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        map["choices"][0]["section"] = "SETUP\nAUDIO".into();
        map["choices"][1]["section"] = "SETUP\u{2028}AUDIO".into();
        map["choices"][7]["effect"]["playlist"] = "00801\nquirks: 0".into();
        map["choices"][8]["check"]["note"] = "no final\nstate".into();
        map["disc"]["format"] = "uhd\nmap x".into();
        map["disc"]["disc_id_sha1"] = "ABC\rDEF".into();
        map["disc"]["listing_sig"] = "not hex".into();
        map["made"]["by"] = "agent\u{85}explorer".into();
        map["start"]["script"] = "scripts/start\n.txt".into();
        map["not_mapped"][0] = "SCENES\nquirks: 0".into();
        assert!(menu::read(&map.to_string()).is_ok());
        tmp.write("odd.json", map.to_string());
        let (code, out, err) = menu_run(&tmp, &["show", "odd.json"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines.len(), 17, "{out}");
        assert_eq!(lines[0], "map made-up-1: format 'uhd\\nmap x', level read, 9 choices");
        assert_eq!(lines[1], "made by 'agent\\x85explorer', checked by agent-checker, 2026-11-17");
        assert_eq!(lines[2..4], ["disc_id_sha1 'ABC\\rDEF'", "listing_sig 'not hex'"]);
        assert_eq!(lines[4], "start: 'scripts/start\\n.txt', 1 passed, 12.5 s to the menu");
        assert_eq!(
            lines[6],
            "c001 audio main at-play 'SETUP\\nAUDIO: Language A 5.1' -> playlist 00800, audio 1, subtitle 1 off, \
             same as play [replayed]"
        );
        assert_eq!(
            lines[7],
            "c002 audio main at-play 'SETUP\\u2028AUDIO: Language B 5.1' -> playlist 00800, audio 2, subtitle 3 shown \
             [replayed]"
        );
        assert_eq!(
            lines[13],
            "c008 version main at-play PLAY > VERSIONS: Version 2 -> playlist '00801\\nquirks: 0', audio 1, subtitle 1 \
             off [replayed]"
        );
        assert_eq!(lines[14], "c009 audio main at-play SETUP > AUDIO: Language D -> no effect ('no final\\nstate') [read]");
        assert_eq!(lines[15], "not mapped: 'SCENES\\nquirks: 0'");
        assert_eq!(out.lines().filter(|line| line.starts_with("quirks: ")).count(), 1, "{out}");
        // Split as Python's `str.splitlines` splits (U+2028, U+0085 and a lone '\r' end a line too), the output has
        // the same 17 lines.
        let breaks = ['\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}'];
        assert_eq!(out.trim_end_matches('\n').split(breaks).count(), 17, "{out}");
    }

    #[test]
    fn menu_show_takes_the_map_folder_or_the_file() {
        let tmp = world("menu-show-both", None);
        let by_folder = menu_run(&tmp, &["show", MAP_DIR]);
        let by_file = menu_run(&tmp, &["show", &format!("{MAP_DIR}/{FILE_NAME}")]);
        assert_eq!(by_folder.0, 0);
        assert_eq!(by_folder, by_file);
        assert!(by_folder.1.contains("Langue C — ÉTÉ"), "labels are printed as they are: {}", by_folder.1);
    }

    #[test]
    fn menu_show_lists_every_problem_of_an_invalid_map_and_exits_2() {
        let tmp = world("menu-show-invalid", None);
        let mut map: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        map["format"] = serde_json::Value::Null;
        map["choices"][0]["kind"] = "video".into();
        map["choices"][0]["script"] = "../x".into();
        tmp.write("bad/menu-map.json", map.to_string());
        let (code, out, err) = menu_run(&tmp, &["show", "bad"]);
        let at = shown("bad");
        assert_eq!(code, 2);
        assert_eq!(out, "");
        assert_eq!(
            err,
            printed(&[
                &format!("lazymkv-dev menu: error: {at}: format is None, not 'lazymkv menu map v1'"),
                &format!("lazymkv-dev menu: error: {at}: choices[0] (c001): kind 'video' is not one of audio, subtitle, version, bonus, other"),
                &format!("lazymkv-dev menu: error: {at}: choices[0] (c001): script has a \"..\" part"),
            ])
        );
    }

    #[test]
    fn menu_show_refuses_a_newer_format_with_one_line() {
        let tmp = world("menu-show-v2", None);
        tmp.write("v2.json", FIXTURE.replacen("\"lazymkv menu map v1\"", "\"lazymkv menu map v2\"", 1));
        let (code, out, err) = menu_run(&tmp, &["show", "v2.json"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(
            err,
            "lazymkv-dev menu: error: v2.json: this lazymkv reads only 'lazymkv menu map v1'; the map says it is 'lazymkv menu map v2'\n"
        );
    }

    #[test]
    fn menu_show_of_a_missing_map_or_a_bad_text_exits_2() {
        let tmp = world("menu-show-missing", None);
        let (code, out, err) = menu_run(&tmp, &["show", "nowhere/menu-map.json"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.starts_with("lazymkv-dev menu: error: nowhere/menu-map.json: "), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        tmp.write("not-text.json", [0xffu8, 0xfe, 0x41]);
        let (code, _, err) = menu_run(&tmp, &["show", "not-text.json"]);
        assert_eq!(code, 2);
        assert!(err.starts_with("lazymkv-dev menu: error: not-text.json: "), "{err}");
        tmp.write("not-json.json", "{");
        let (code, _, err) = menu_run(&tmp, &["show", "not-json.json"]);
        assert_eq!(code, 2);
        assert!(err.starts_with("lazymkv-dev menu: error: not-json.json: not JSON: "), "{err}");
    }

    #[test]
    fn menu_check_on_a_recording_folder_matches_the_disc_id_and_exits_0() {
        let tmp = world("menu-check-match", Some(FIXTURE_ID));
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", REC_DIR]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(
            out,
            printed(&[
                &format!("identity: disc_id matches ({FIXTURE_ID})"),
                "listing_sig: not checked (lazymkv does not recompute it)",
                "play: playlist 00800, title 0: audio 1 = stream 1, subtitle 1 off",
                "c001: playlist 00800, title 0: audio 1 = stream 1, subtitle 1 off",
                "c002: playlist 00800, title 0: audio 2 = stream 3, subtitle 3 = stream 8",
                "c003: playlist 00800, title 0: audio 3 = stream 4, subtitle 1 off",
                "c004: playlist 00800, title 0: audio 1 = stream 1, subtitle 2 = stream 7",
                "c005: playlist 00800, title 0: audio 1 = stream 1, subtitle 2 off",
                "c006: playlist 00800, title 0: audio 1 = stream 1, subtitle 3 = stream 8",
                "c007: playlist 01001, title 1: audio 1 = stream 1, subtitle none",
                "c008: playlist 00801 not in the scan",
                "c009: no effect recorded",
                "CHECK ok entries=10 on_scan=8 not_in_scan=1 no_effect=1 warnings=0 failed=0; \
                 streams of not_in_scan entries were not checked",
            ])
        );
    }

    #[test]
    fn menu_check_on_a_bare_scan_file_says_identity_was_not_checked() {
        let tmp = world("menu-check-bare", Some(FIXTURE_ID));
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", &format!("{REC_DIR}/scan.txt")]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(
            out.lines().next(),
            Some("identity: not checked: a scan file carries no disc ID; give the recording folder")
        );
        assert!(out.lines().last().unwrap().starts_with("CHECK ok "), "{out}");
    }

    #[test]
    fn menu_check_of_another_discs_map_exits_1_naming_both_ids() {
        let tmp = world("menu-check-other", Some("FFFF"));
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", REC_DIR]);
        assert_eq!((code, err.as_str()), (1, ""));
        assert_eq!(out.lines().next(), Some(format!("identity: disc_id differs: the map's is {FIXTURE_ID}, the disc's is FFFF").as_str()));
        assert_eq!(
            out.lines().last(),
            Some(
                "CHECK FAILED entries=10 on_scan=8 not_in_scan=1 no_effect=1 warnings=0 failed=1; \
                 streams of not_in_scan entries were not checked"
            )
        );
        // A meta.json `disc_id` that would break the line is quoted, so it cannot forge a CHECK line.
        let tmp = world("menu-check-forged", Some("FFFF\\nCHECK ok entries=0"));
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", REC_DIR]);
        assert_eq!((code, err.as_str()), (1, ""));
        let first = format!("identity: disc_id differs: the map's is {FIXTURE_ID}, the disc's is 'FFFF\\nCHECK ok entries=0'");
        assert_eq!(out.lines().next(), Some(first.as_str()));
        assert_eq!(out.lines().count(), 13, "{out}");
        assert_eq!(out.lines().filter(|line| line.starts_with("CHECK ")).count(), 1, "{out}");
    }

    #[test]
    fn menu_check_reports_a_playlist_not_in_the_scan_and_exits_0() {
        let tmp = world("menu-check-not-in-scan", Some(FIXTURE_ID));
        let (code, out, _) = menu_run(&tmp, &["check", MAP_DIR, "--scan", REC_DIR]);
        assert_eq!(code, 0);
        assert!(out.lines().any(|line| line == "c008: playlist 00801 not in the scan"), "{out}");
        assert!(out.lines().any(|line| line == "c009: no effect recorded"), "{out}");
    }

    #[test]
    fn menu_check_prints_no_label_text() {
        let tmp = world("menu-check-labels", Some(FIXTURE_ID));
        let (_, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", REC_DIR]);
        let map = menu::read(FIXTURE).unwrap();
        let mut words = vec![map.play.label.clone()];
        for choice in &map.choices {
            words.push(choice.label.clone());
            words.push(choice.section.clone());
            words.push(choice.shown_label());
        }
        assert!(words.len() > 20);
        for word in words {
            assert!(!out.contains(&word) && !err.contains(&word), "{word:?} is printed: {out}");
        }
        // The ids and the numbers are there.
        assert!(out.contains("c002: playlist 00800, title 0: audio 2 = stream 3, subtitle 3 = stream 8"), "{out}");
    }

    #[test]
    fn menu_check_with_a_slug_and_no_evidence_clone_exits_3() {
        let tmp = world("menu-check-slug", Some(FIXTURE_ID));
        tmp.write("Cargo.toml", "[workspace]\nmembers = []\n");
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", "made-up-1"]);
        assert_eq!((code, out.as_str()), (3, ""));
        assert!(err.starts_with("lazymkv-dev menu: error: corpus/owner: no such folder; the evidence repository"), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        // A slug under --evidence is found there.
        tmp.write("clone/made-up-1/scan.txt", menu_scan_text());
        let (code, out, _) = menu_run(&tmp, &["check", MAP_DIR, "--scan", "made-up-1", "--evidence", "clone"]);
        assert_eq!(code, 0);
        assert!(out.starts_with("identity: not checked: the recording has no meta.json\n"), "{out}");
    }

    #[test]
    fn menu_check_refuses_a_map_or_a_scan_it_cannot_use_with_exit_2() {
        let tmp = world("menu-check-refused", Some(FIXTURE_ID));
        let (code, out, err) = menu_run(&tmp, &["check", "nowhere", "--scan", REC_DIR]);
        assert_eq!((code, out.as_str()), (2, ""));
        // The rest of the line is the operating system's.
        assert!(err.starts_with("lazymkv-dev menu: error: nowhere: "), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", "rec/nowhere"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, "lazymkv-dev menu: error: rec/nowhere: no such folder\n");
        // A scan `disc::disc` refuses: an audio stream whose flags are not a number.
        let broken = scan_text(&[], &[(0, &[(16, "00800.mpls")], &[(1, &[(1, "Audio"), (22, "x")])])]);
        let sentence = disc(&parse(&broken)).unwrap_err();
        tmp.write("rec/broken/scan.txt", broken);
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", "rec/broken"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, format!("lazymkv-dev menu: error: rec/broken/scan.txt: {sentence}\n"));
        // A scan's text in the sentence that would break the line is quoted with it, so it cannot forge a line.
        let size = "1x\u{2028}CHECK ok entries=10";
        let forged = scan_text(&[], &[(0, &[(16, "00800.mpls")], &[(1, &[(1, "Video"), (19, size)])])]);
        let sentence = disc(&parse(&forged)).unwrap_err();
        assert!(sentence.contains(size), "{sentence}");
        tmp.write("scan-forged.txt", forged);
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", "scan-forged.txt"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, format!("lazymkv-dev menu: error: scan-forged.txt: {}\n", menu::line_text(&sentence)));
        assert!(err.contains("\\u2028CHECK ok") && !err.contains('\u{2028}'), "{err}");
        // A file that is not a scan, and a recording whose scan.txt is empty, list no title: refused, not passed.
        tmp.write("scan-not-a-disc.txt", "this is not a robot log\n");
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", "scan-not-a-disc.txt"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, "lazymkv-dev menu: error: scan-not-a-disc.txt: the scan lists no title\n");
        tmp.write("rec/empty/scan.txt", "");
        tmp.write("rec/empty/meta.json", format!("{{\"disc_id\": \"{FIXTURE_ID}\"}}"));
        let (code, out, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan", "rec/empty"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, "lazymkv-dev menu: error: rec/empty/scan.txt: the scan lists no title\n");
    }

    #[test]
    fn the_disc_id_of_a_recording_is_known_or_says_why_not() {
        let tmp = Scratch::new("menu-disc-id");
        let ctx = Ctx::for_test(&tmp.0);
        let of = |dir: &str| disc_id_of(&resolve_recording(&ctx, None, dir).unwrap());
        tmp.write("a/scan.txt", "");
        assert_eq!(of("a"), Ok(DiscId::Absent(NO_META.to_string())));
        tmp.write("b/meta.json", "{\"fingerprint\": \"x\"}");
        assert_eq!(of("b"), Ok(DiscId::Absent(META_WITHOUT_ID.to_string())));
        tmp.write("c/meta.json", "{\"disc_id\": null}");
        assert_eq!(of("c"), Ok(DiscId::Absent(META_WITHOUT_ID.to_string())));
        tmp.write("d/meta.json", "{\"disc_id\": \"\"}");
        assert_eq!(of("d"), Ok(DiscId::Absent(META_WITHOUT_ID.to_string())));
        tmp.write("e/meta.json", "{\"disc_id\": \"ABCD\"}");
        assert_eq!(of("e"), Ok(DiscId::Known("ABCD".to_string())));
        tmp.write("g/meta.json", "{\"disc_id\": \" ABCD \"}");
        assert_eq!(of("g"), Ok(DiscId::Known("ABCD".to_string())));
        tmp.write("f/meta.json", "{\"disc_id\": ");
        let refusal: Refused = of("f").unwrap_err();
        assert_eq!(refusal.code, 2);
        assert!(refusal.line.contains("meta.json: "), "{}", refusal.line);
    }

    #[test]
    fn read_map_shows_the_path_it_was_given_and_the_map() {
        let tmp = world("menu-read-map", None);
        let ctx = Ctx::for_test(&tmp.0);
        let (at, map) = read_map(&ctx, MAP_DIR).unwrap();
        assert_eq!(at, shown(MAP_DIR));
        assert_eq!(map, menu::read(FIXTURE).unwrap());
        let (at, _) = read_map(&ctx, &format!("{MAP_DIR}/{FILE_NAME}")).unwrap();
        assert_eq!(at, format!("{MAP_DIR}/{FILE_NAME}"));
        // A folder given with trailing separators is shown without them, joined with one `/`.
        let (at, _) = read_map(&ctx, &format!("{MAP_DIR}//")).unwrap();
        assert_eq!(at, "maps/made-up-1/menu-map.json");
        // A leading byte-order mark is dropped.
        tmp.write("bom.json", format!("\u{feff}{FIXTURE}"));
        assert_eq!(read_map(&ctx, "bom.json").unwrap().1, map);
        // An empty path is the working folder: its map is shown by the file name alone, not under the root.
        let refusal = read_map(&ctx, "").unwrap_err();
        assert!(refusal.line.starts_with(&format!("{FILE_NAME}: ")), "{}", refusal.line);
        tmp.write(FILE_NAME, FIXTURE);
        assert_eq!(read_map(&ctx, "").unwrap(), (FILE_NAME.to_string(), map));
    }

    #[test]
    fn read_off_reads_the_file_beside_the_map() {
        let tmp = world("menu-read-off", None);
        let ctx = Ctx::for_test(&tmp.0);
        let map_file = format!("{MAP_DIR}/{FILE_NAME}");
        // An absent file is no decision.
        assert_eq!(read_off(&ctx, MAP_DIR).unwrap(), OffDecisions::default());
        assert_eq!(read_off(&ctx, &map_file).unwrap(), OffDecisions::default());
        // The folder form and the file form read the same file, the map folder's.
        let text = "# made-up decisions\noff\tc003\tAUDIO: COMMENTARY 1\nrole\tc002\tAUDIO: Language B 5.1\n";
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), text);
        let expected = parse_off(text).unwrap();
        assert_ne!(expected, OffDecisions::default());
        assert_eq!(read_off(&ctx, MAP_DIR).unwrap(), expected);
        assert_eq!(read_off(&ctx, &map_file).unwrap(), expected);
        // A malformed file is refused with one `<shown>: <problem>` line per problem, either form.
        let bad = "of\tc003\tA\noff\tx1\tA\n";
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), bad);
        let at = format!("{MAP_DIR}/{OFF_FILE_NAME}");
        let lines: Vec<String> = parse_off(bad).unwrap_err().iter().map(|problem| format!("{at}: {problem}")).collect();
        assert_eq!(lines.len(), 2);
        for given in [MAP_DIR, map_file.as_str()] {
            let refusal = read_off(&ctx, given).unwrap_err();
            assert_eq!((refusal.code, refusal.line.clone()), (2, lines.join("\n")), "{given}");
            assert!(refusal.line.starts_with(&format!("{at}: line 1: ")), "{}", refusal.line);
        }
        // A map file named without a folder: the off-decisions of the working folder, shown by the file name alone.
        tmp.write("loose.json", FIXTURE);
        assert_eq!(read_off(&ctx, "loose.json").unwrap(), OffDecisions::default());
        tmp.write(OFF_FILE_NAME, "off c003\n");
        let refusal = read_off(&ctx, "loose.json").unwrap_err();
        assert!(refusal.line.starts_with(&format!("{OFF_FILE_NAME}: line 1: ")), "{}", refusal.line);
        // A file that is not UTF-8 is refused, read strictly as the map is.
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), [0xffu8, 0xfe, 0x41]);
        let refusal = read_off(&ctx, MAP_DIR).unwrap_err();
        assert!(refusal.line.starts_with(&format!("{at}: ")), "{}", refusal.line);
        assert_eq!(refusal.line.lines().count(), 1, "{}", refusal.line);
    }

    #[test]
    fn read_playlists_reads_only_five_digit_names() {
        let tmp = world("menu-read-playlists", None);
        let item = |audio: Vec<(u16, u8, &'static str)>| MadeUpItem {
            clip: "00055",
            in_time: 0,
            out_time: 90_000,
            audio,
            subtitles: vec![(0x1200, "eng")],
        };
        let bytes = made_up_playlist(&[item(vec![(0x1100, 0x86, "eng"), (0x1101, 0x81, "spa")])]);
        let folder = format!("{REC_DIR}/nav/BDMV/PLAYLIST");
        tmp.write(&format!("{folder}/00800.mpls"), &bytes);
        tmp.write(&format!("{folder}/00802.mpls"), &bytes[..20]);
        // A playlist where `../x` would lead: never looked up.
        tmp.write(&format!("{REC_DIR}/nav/BDMV/x.mpls"), &bytes);
        tmp.write(&format!("{folder}/0080.mpls"), &bytes);
        let ctx = Ctx::for_test(&tmp.0);
        let rec = resolve_recording(&ctx, None, REC_DIR).unwrap();
        let names: BTreeSet<String> = ["00800", "../x", "0080", "00801", "00802"].map(String::from).into();
        let read = read_playlists(&rec, &names);
        assert_eq!(read.keys().collect::<Vec<_>>(), names.iter().collect::<Vec<_>>());
        assert_eq!(read["00800"], parse_playlist(&bytes));
        assert!(read["00800"].is_ok());
        assert_eq!(read["../x"], Err("not a playlist name".to_string()));
        assert_eq!(read["0080"], Err("not a playlist name".to_string()));
        assert_eq!(read["00801"], Err("no such file".to_string()));
        let cut = parse_playlist(&bytes[..20]).unwrap_err();
        assert_eq!(read["00802"], Err(cut));
    }

    /// `world`'s map with c002 labelled "Commentary  |  Été   Off" and c003 "Commentary: None", both at level replayed.
    fn tricky_world(tag: &str) -> Scratch {
        let tmp = world(tag, None);
        let mut map: serde_json::Value = serde_json::from_str(FIXTURE).unwrap();
        map["choices"][1]["label"] = "Commentary  |  Été   Off".into();
        map["choices"][2]["label"] = "Commentary: None".into();
        map["choices"][2]["check"] = map["choices"][1]["check"].clone();
        tmp.write(&format!("{MAP_DIR}/{FILE_NAME}"), map.to_string());
        tmp
    }

    #[test]
    fn menu_off_lists_every_choice_the_net_catches_with_its_state() {
        let tmp = tricky_world("menu-off-list");
        let (code, out, err) = menu_run(&tmp, &["off", MAP_DIR]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out, "undecided\tc002\tAUDIO: Commentary / Été Off\nundecided\tc003\tAUDIO: Commentary: None\n");
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), "off\tc002\tAUDIO: Commentary / Été Off\nrole\tc003\tAUDIO: Other\n");
        let (_, out, _) = menu_run(&tmp, &["off", MAP_DIR]);
        assert_eq!(out, "off\tc002\tAUDIO: Commentary / Été Off\nstale\tc003\tAUDIO: Commentary: None\n");
    }

    #[test]
    fn menu_off_lists_a_decided_choice_the_net_no_longer_catches_and_nothing_else() {
        // The made-up map's c003 (COMMENTARY 1) holds a role word the net does not catch: listed only once decided.
        let tmp = world("menu-off-named", None);
        let (code, out, err) = menu_run(&tmp, &["off", MAP_DIR]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "", ""));
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), "role\tc003\tAUDIO: COMMENTARY 1\nrole\tc001\tAUDIO: Language A 5.1\n");
        let (_, out, _) = menu_run(&tmp, &["off", MAP_DIR]);
        assert_eq!(out, "role\tc003\tAUDIO: COMMENTARY 1\n");
    }

    #[test]
    fn menu_off_lists_as_stale_a_decision_on_a_choice_without_a_role_word_that_publish_refuses() {
        // The made-up map's c001 (Language A 5.1) holds no role word; a decision naming it with another text is stale.
        let tmp = world("menu-off-stale-plain", None);
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), "role\tc001\tAUDIO: Other\n");
        let (code, out, err) = menu_run(&tmp, &["off", MAP_DIR]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "stale\tc001\tAUDIO: Language A 5.1\n", ""));
        fs::create_dir_all(tmp.0.join("root")).unwrap();
        assert_publish_refused(
            &tmp,
            &[&format!(
                "{MAP_DIR}/{OFF_FILE_NAME}: c001 is stale: the map's text is 'AUDIO: Language A 5.1', the line's is 'AUDIO: Other'"
            )],
        );
    }

    #[test]
    fn menu_off_refuses_a_map_or_an_off_file_it_cannot_read_with_exit_2() {
        let tmp = world("menu-off-refused", None);
        let (code, out, err) = menu_run(&tmp, &["off", "missing"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.starts_with("lazymkv-dev menu: error: missing: "), "{err}");
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), "off\tc003\n");
        let (code, out, err) = menu_run(&tmp, &["off", MAP_DIR]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains(&format!("error: {MAP_DIR}/{OFF_FILE_NAME}: line 1: ")), "{err}");
    }

    #[test]
    fn a_line_menu_off_prints_fits_its_choice_when_saved_as_the_off_file() {
        let tmp = tricky_world("menu-off-round-trip");
        let (_, listed, _) = menu_run(&tmp, &["off", MAP_DIR]);
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), listed.replace("undecided\t", "off\t"));
        let (code, out, err) = menu_run(&tmp, &["off", MAP_DIR]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.lines().count() == 2 && out.lines().all(|line| line.starts_with("off\t")), "{out}");
    }

    #[test]
    fn menu_publish_copies_the_pair_under_the_disc_id() {
        let tmp = tricky_world("menu-publish");
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), "off\tc002\tAUDIO: Commentary / Été Off\noff\tc099\tAUDIO: Gone\n");
        fs::create_dir_all(tmp.0.join("root/OTHER")).unwrap();
        tmp.write("root/OTHER/menu-map.json", "untouched");
        // An earlier publish left other bytes in the disc's folder: both files are replaced.
        tmp.write(&format!("root/{FIXTURE_ID}/{FILE_NAME}"), "an older map");
        tmp.write(&format!("root/{FIXTURE_ID}/{OFF_FILE_NAME}"), "off\tc003\tAUDIO: Older\n");
        let (code, out, err) = menu_run(&tmp, &["publish", MAP_DIR, "--to", "root"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out, format!("PUBLISHED {FIXTURE_ID} choices=9 decisions=1 undecided=1\n"));
        let folder = tmp.0.join("root").join(FIXTURE_ID);
        assert_eq!(fs::read(folder.join(FILE_NAME)).unwrap(), fs::read(tmp.0.join(MAP_DIR).join(FILE_NAME)).unwrap());
        assert_eq!(fs::read(folder.join(OFF_FILE_NAME)).unwrap(), fs::read(tmp.0.join(MAP_DIR).join(OFF_FILE_NAME)).unwrap());
        let mut names: Vec<String> = fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, [FILE_NAME, OFF_FILE_NAME]);
        assert_eq!(fs::read_to_string(tmp.0.join("root/OTHER/menu-map.json")).unwrap(), "untouched");
        // Again, now without an off file: the map is replaced, the old off file goes, and nothing else is left behind.
        fs::remove_file(tmp.0.join(MAP_DIR).join(OFF_FILE_NAME)).unwrap();
        let (code, out, _) = menu_run(&tmp, &["publish", MAP_DIR, "--to", "root"]);
        assert_eq!((code, out), (0, format!("PUBLISHED {FIXTURE_ID} choices=9 decisions=0 undecided=2\n")));
        let names: Vec<String> = fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(names, [FILE_NAME]);
    }

    /// Runs `publish` of `MAP_DIR` into `root` in `tmp`; asserts exit 2, no stdout, every `wanted` text on stderr and
    /// no folder for the disc under `root`.
    fn assert_publish_refused(tmp: &Scratch, wanted: &[&str]) {
        let (code, out, err) = menu_run(tmp, &["publish", MAP_DIR, "--to", "root"]);
        assert_eq!((code, out.as_str()), (2, ""), "{err}");
        for text in wanted {
            assert!(err.contains(text), "{text:?} not in {err}");
        }
        assert!(err.lines().all(|line| line.starts_with("lazymkv-dev menu: error: ")), "{err}");
        assert!(!tmp.0.join("root").join(FIXTURE_ID).is_dir(), "a folder was made for the disc");
        if tmp.0.join("root").is_dir() {
            assert!(!tmp.0.join("root").join(FIXTURE_ID).join(FILE_NAME).exists());
        }
    }

    /// A tricky world with the map's text changed by `change`, and an empty `root`.
    fn publish_world(tag: &str, change: impl FnOnce(&mut serde_json::Value)) -> Scratch {
        let tmp = tricky_world(tag);
        let at = tmp.0.join(MAP_DIR).join(FILE_NAME);
        let mut map: serde_json::Value = serde_json::from_str(&fs::read_to_string(&at).unwrap()).unwrap();
        change(&mut map);
        fs::write(&at, map.to_string()).unwrap();
        fs::create_dir_all(tmp.0.join("root")).unwrap();
        tmp
    }

    #[test]
    fn menu_publish_refuses_and_writes_nothing() {
        // The map has no disc ID.
        let tmp = publish_world("menu-publish-no-id", |map| map["disc"]["disc_id_sha1"] = serde_json::Value::Null);
        assert_publish_refused(&tmp, &[&format!("{}: the map has no disc ID, so no job could find it", shown(MAP_DIR))]);
        // A disc ID that is not forty hex digits is no ID either.
        let tmp = publish_world("menu-publish-bad-id", |map| map["disc"]["disc_id_sha1"] = "../../x".into());
        assert_publish_refused(&tmp, &["the map has no disc ID, so no job could find it"]);
        // A stale off line.
        let tmp = publish_world("menu-publish-stale", |_| {});
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), "off\tc002\tAUDIO: Other\n");
        assert_publish_refused(
            &tmp,
            &[&format!(
                "{MAP_DIR}/{OFF_FILE_NAME}: c002 is stale: the map's text is 'AUDIO: Commentary / Été Off', the line's is 'AUDIO: Other'"
            )],
        );
        // A malformed off line.
        let tmp = publish_world("menu-publish-bad-off", |_| {});
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), "off\tc002\n");
        assert_publish_refused(
            &tmp,
            &[&format!("{MAP_DIR}/{OFF_FILE_NAME}: line 1: expected \"off<TAB><choice id><TAB><the choice's text>\"")],
        );
        // A map over the limit, and an off file over its limit: refused by their sizes.
        let tmp = publish_world("menu-publish-big-map", |_| {});
        let at = tmp.0.join(MAP_DIR).join(FILE_NAME);
        let mut text = fs::read_to_string(&at).unwrap();
        text.push_str(&" ".repeat(MAP_MAX_BYTES as usize));
        fs::write(&at, &text).unwrap();
        assert_publish_refused(&tmp, &[&format!("{}: {} bytes is over the limit of 4194304", shown(MAP_DIR), text.len())]);
        let tmp = publish_world("menu-publish-big-off", |_| {});
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), " ".repeat(OFF_MAX_BYTES as usize + 1));
        assert_publish_refused(&tmp, &[&format!("{MAP_DIR}/{OFF_FILE_NAME}: 1048577 bytes is over the limit of 1048576")]);
        // An invalid map: every problem, as `show` prints them.
        let tmp = publish_world("menu-publish-invalid", |map| {
            map["format"] = serde_json::Value::Null;
            map["choices"][0]["kind"] = "video".into();
        });
        assert_publish_refused(
            &tmp,
            &[
                &format!("{}: format is None, not 'lazymkv menu map v1'", shown(MAP_DIR)),
                &format!("{}: choices[0] (c001): kind 'video' is not one of", shown(MAP_DIR)),
            ],
        );
        // A missing map.
        let tmp = publish_world("menu-publish-no-map", |_| {});
        fs::remove_file(tmp.0.join(MAP_DIR).join(FILE_NAME)).unwrap();
        assert_publish_refused(&tmp, &[&format!("{}: ", shown(MAP_DIR))]);
        // ROOT missing, and ROOT a file.
        let tmp = publish_world("menu-publish-no-root", |_| {});
        fs::remove_dir(tmp.0.join("root")).unwrap();
        assert_publish_refused(&tmp, &["error: root: not a folder"]);
        assert!(!tmp.0.join("root").exists(), "publish made the root");
        tmp.write("root", "a file");
        assert_publish_refused(&tmp, &["error: root: not a folder"]);
        // The disc's folder a file.
        let tmp = publish_world("menu-publish-id-is-a-file", |_| {});
        tmp.write(&format!("root/{FIXTURE_ID}"), "a file");
        assert_publish_refused(&tmp, &[&format!("error: root/{FIXTURE_ID}: not a folder")]);
        assert_eq!(fs::read_to_string(tmp.0.join("root").join(FIXTURE_ID)).unwrap(), "a file");
        // Every problem is printed, not the first: a stale line and a root that is not a folder together.
        let tmp = publish_world("menu-publish-all-problems", |_| {});
        tmp.write(&format!("{MAP_DIR}/{OFF_FILE_NAME}"), "off\tc002\tAUDIO: Other\n");
        fs::remove_dir(tmp.0.join("root")).unwrap();
        assert_publish_refused(&tmp, &["c002 is stale", "root: not a folder"]);
    }

    #[test]
    fn menu_publish_names_the_folder_in_upper_case_for_a_lower_case_id() {
        let tmp = publish_world("menu-publish-lower", |map| {
            map["disc"]["disc_id_sha1"] = FIXTURE_ID.to_lowercase().into();
        });
        let (code, out, err) = menu_run(&tmp, &["publish", MAP_DIR, "--to", "root"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert_eq!(out, format!("PUBLISHED {FIXTURE_ID} choices=9 decisions=0 undecided=2\n"));
        let names: Vec<String> =
            fs::read_dir(tmp.0.join("root")).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(names, [FIXTURE_ID]);
        // The bytes are the source's, the lower-case ID and all.
        let published = fs::read(tmp.0.join("root").join(FIXTURE_ID).join(FILE_NAME)).unwrap();
        assert_eq!(published, fs::read(tmp.0.join(MAP_DIR).join(FILE_NAME)).unwrap());
    }

    #[test]
    fn menu_publish_takes_an_absolute_root_and_a_map_file() {
        let tmp = tricky_world("menu-publish-absolute");
        let root = tmp.0.join("abs-root");
        fs::create_dir_all(&root).unwrap();
        let file = format!("{MAP_DIR}/{FILE_NAME}");
        let (code, out, err) = menu_run(&tmp, &["publish", &file, "--to", root.to_str().unwrap()]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with(&format!("PUBLISHED {FIXTURE_ID} ")), "{out}");
        assert!(root.join(FIXTURE_ID).join(FILE_NAME).is_file());
    }

    #[test]
    fn an_unknown_verb_is_a_usage_error_with_exit_2() {
        let tmp = Scratch::new("menu-verb");
        let (code, out, err) = menu_run(&tmp, &["frob", "x"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(
            err,
            "usage: lazymkv-dev menu [-h] {show,check,off,publish,keep,build,tree,replay,bind,run,user-start} ...\n\
             lazymkv-dev menu: error: argument command: invalid choice: 'frob' \
             (choose from 'show', 'check', 'off', 'publish', 'keep', 'build', 'tree', 'replay', 'bind', 'run', \
             'user-start')\n"
        );
        let (code, _, err) = menu_run(&tmp, &[]);
        assert_eq!(code, 2);
        assert!(err.ends_with("lazymkv-dev menu: error: the following arguments are required: command\n"), "{err}");
    }

    #[test]
    fn missing_and_extra_arguments_are_usage_errors_with_exit_2() {
        let tmp = world("menu-usage", Some(FIXTURE_ID));
        let (code, _, err) = menu_run(&tmp, &["show"]);
        assert_eq!(code, 2);
        assert_eq!(
            err,
            "usage: lazymkv-dev menu show [-h] map\nlazymkv-dev menu show: error: the following arguments are required: map\n"
        );
        let (code, _, err) = menu_run(&tmp, &["show", MAP_DIR, "extra"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("lazymkv-dev menu: error: unrecognized arguments: extra\n"), "{err}");
        let usage = "usage: lazymkv-dev menu check [-h] map --scan SCAN [--evidence DIR]\n";
        let (code, _, err) = menu_run(&tmp, &["check", MAP_DIR]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu check: error: the following arguments are required: --scan\n"));
        let (code, _, err) = menu_run(&tmp, &["check"]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu check: error: the following arguments are required: map, --scan\n"));
        let (code, _, err) = menu_run(&tmp, &["check", MAP_DIR, "--scan"]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu check: error: argument --scan: expected one argument\n"));
        let (code, _, err) = menu_run(&tmp, &["off"]);
        assert_eq!(code, 2);
        assert_eq!(
            err,
            "usage: lazymkv-dev menu off [-h] map\nlazymkv-dev menu off: error: the following arguments are required: map\n"
        );
        let (code, _, err) = menu_run(&tmp, &["off", MAP_DIR, "extra"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("lazymkv-dev menu: error: unrecognized arguments: extra\n"), "{err}");
        let usage = "usage: lazymkv-dev menu publish [-h] map --to ROOT\n";
        let (code, _, err) = menu_run(&tmp, &["publish", MAP_DIR]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu publish: error: the following arguments are required: --to\n"));
        let (code, _, err) = menu_run(&tmp, &["publish"]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu publish: error: the following arguments are required: map, --to\n"));
        let (code, _, err) = menu_run(&tmp, &["publish", MAP_DIR, "--to"]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu publish: error: argument --to: expected one argument\n"));
        let (code, _, err) = menu_run(&tmp, &["publish", MAP_DIR, "other", "--to", "root"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("lazymkv-dev menu: error: unrecognized arguments: other\n"), "{err}");
    }

    #[test]
    fn menu_run_without_its_required_arguments_is_a_usage_error_with_exit_2() {
        let tmp = Scratch::new("menu-run-usage");
        let usage = "usage: lazymkv-dev menu run [-h] RUN --runtime FILE --disc NAME --job NAME --agent FILE \
                     [--slug NAME] [--disc-id SHA1] [--listing-sig SIG] [--region R] [--country C] [--menu-lang L] \
                     [--audio-lang L] [--pg-lang L] [--program FILE] [--worker FILE] [--keep-sessions] \
                     [--launcher FILE --menu-work DIR --java-home DIR]\n";
        let (code, out, err) = menu_run(&tmp, &["run", "r", "--runtime", "x", "--disc", "d", "--job", "j"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, format!("{usage}lazymkv-dev menu run: error: the following arguments are required: --agent\n"));
        let (code, _, err) = menu_run(&tmp, &["run"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("required: RUN, --runtime, --disc, --job, --agent\n"), "{err}");
        let (code, out, err) = menu_run(&tmp, &["run", "-h"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with(usage), "{out}");
    }

    #[test]
    fn help_before_or_after_a_verb_prints_that_usage_and_exits_0() {
        let tmp = Scratch::new("menu-help");
        for (args, usage) in [
            (&["-h"][..], ALL_USAGE),
            (&["--help"][..], ALL_USAGE),
            (&["off", "-h"][..], "usage: lazymkv-dev menu off [-h] map\n"),
            (&["off", "x", "--help"][..], "usage: lazymkv-dev menu off [-h] map\n"),
            (&["publish", "-h"][..], "usage: lazymkv-dev menu publish [-h] map --to ROOT\n"),
            (&["publish", "x", "--to", "y", "-h"][..], "usage: lazymkv-dev menu publish [-h] map --to ROOT\n"),
            (&["keep", "-h"][..], "usage: lazymkv-dev menu keep [-h] ROOT --out DIR\n"),
            (&["keep", "x", "--out", "y", "-h"][..], "usage: lazymkv-dev menu keep [-h] ROOT --out DIR\n"),
            (&["user-start", "-h"][..], "usage: lazymkv-dev menu user-start [-h] PROGRAM [ARG ...]\n"),
            (&["user-start", "--help"][..], "usage: lazymkv-dev menu user-start [-h] PROGRAM [ARG ...]\n"),
            (&["show", "-h"][..], "usage: lazymkv-dev menu show [-h] map\n"),
            (&["show", "x", "--help"][..], "usage: lazymkv-dev menu show [-h] map\n"),
            (&["check", "-h"][..], "usage: lazymkv-dev menu check [-h] map --scan SCAN [--evidence DIR]\n"),
            (
                &["check", "x", "--scan", "y", "-h"][..],
                "usage: lazymkv-dev menu check [-h] map --scan SCAN [--evidence DIR]\n",
            ),
        ] {
            let (code, out, err) = menu_run(&tmp, args);
            assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
            assert!(out.starts_with(usage), "{args:?}: {out}");
        }
    }

    /// Writes a made-up Java disc under `root` in `tmp`: five files a menu needs and two it does not.
    fn java_disc(tmp: &Scratch, root: &str) {
        for name in [
            "BDMV/BDJO/00000.bdjo",
            "BDMV/JAR/00000.jar",
            "BDMV/JAR/00000/a.png",
            "BDMV/CLIPINF/00001.clpi",
            "CERTIFICATE/id.bdmv",
            "BDMV/STREAM/00001.m2ts",
            "BDMV/index.bdmv",
        ] {
            tmp.write(&format!("{root}/{name}"), name);
        }
    }

    #[test]
    fn menu_keep_copies_a_made_up_java_menu_and_prints_one_line() {
        let tmp = Scratch::new("menu-keep");
        java_disc(&tmp, "disc");
        fs::create_dir(tmp.0.join("job")).unwrap();
        let (code, out, err) = menu_run(&tmp, &["keep", "disc", "--out", "job"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with("kept 5 files, ") && out.ends_with(" s\n"), "{out}");
        assert_eq!(out.lines().count(), 1, "{out}");
        let kept = tmp.0.join("job/menu-files");
        for name in [
            "BDMV/BDJO/00000.bdjo",
            "BDMV/JAR/00000.jar",
            "BDMV/JAR/00000/a.png",
            "BDMV/CLIPINF/00001.clpi",
            "CERTIFICATE/id.bdmv",
        ] {
            assert_eq!(fs::read_to_string(kept.join(name)).unwrap(), name);
        }
        assert!(!kept.join("BDMV/STREAM").exists() && !kept.join("BDMV/index.bdmv").exists());
        // A second run finds the folder and leaves it alone.
        let (code, out, err) = menu_run(&tmp, &["keep", "disc", "--out", "job"]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "already kept\n", ""));
    }

    #[test]
    fn menu_keep_of_a_disc_without_a_java_menu_exits_0_and_says_so() {
        let tmp = Scratch::new("menu-keep-no-java");
        tmp.write("disc/BDMV/index.bdmv", "x");
        tmp.write("disc/BDMV/STREAM/00001.m2ts", "x");
        fs::create_dir(tmp.0.join("job")).unwrap();
        let (code, out, err) = menu_run(&tmp, &["keep", "disc", "--out", "job"]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "none kept: the disc has no Java menu\n", ""));
        assert!(!tmp.0.join("job/menu-files").exists());
    }

    #[test]
    fn menu_keep_of_a_menu_over_the_cap_exits_1_and_keeps_nothing() {
        let tmp = Scratch::new("menu-keep-over");
        java_disc(&tmp, "disc");
        let jar = fs::OpenOptions::new().write(true).open(tmp.0.join("disc/BDMV/JAR/00000.jar")).unwrap();
        jar.set_len(600 * 1024 * 1024).unwrap();
        drop(jar);
        fs::create_dir(tmp.0.join("job")).unwrap();
        let (code, out, err) = menu_run(&tmp, &["keep", "disc", "--out", "job"]);
        assert_eq!((code, err.as_str()), (1, ""));
        assert!(out.starts_with("none kept: over the cap (600.") && out.ends_with(" MiB in 5 files)\n"), "{out}");
        assert!(!tmp.0.join("job/menu-files").exists());
    }

    #[test]
    fn menu_keep_into_a_missing_folder_exits_1_with_the_reason() {
        let tmp = Scratch::new("menu-keep-no-out");
        java_disc(&tmp, "disc");
        let (code, out, err) = menu_run(&tmp, &["keep", "disc", "--out", "job"]);
        assert_eq!((code, err.as_str()), (1, ""));
        assert!(out.starts_with("none kept: ") && out.ends_with("\n") && out.lines().count() == 1, "{out}");
        assert!(!out.contains("over the cap") && !out.contains("no Java menu"), "{out}");
        assert!(!tmp.0.join("job").exists());
    }

    #[test]
    fn menu_keep_of_a_root_that_cannot_be_listed_exits_2_on_stderr() {
        let tmp = Scratch::new("menu-keep-no-root");
        fs::create_dir(tmp.0.join("job")).unwrap();
        let (code, out, err) = menu_run(&tmp, &["keep", "nowhere", "--out", "job"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(err, "lazymkv-dev menu: error: [Errno 2] No such file or directory: 'nowhere'\n");
    }

    #[test]
    fn menu_keep_missing_and_extra_arguments_are_usage_errors_and_help_prints_its_usage() {
        let tmp = Scratch::new("menu-keep-usage");
        let usage = "usage: lazymkv-dev menu keep [-h] ROOT --out DIR\n";
        let (code, _, err) = menu_run(&tmp, &["keep", "disc"]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu keep: error: the following arguments are required: --out\n"));
        let (code, _, err) = menu_run(&tmp, &["keep"]);
        assert_eq!(code, 2);
        assert_eq!(
            err,
            format!("{usage}lazymkv-dev menu keep: error: the following arguments are required: ROOT, --out\n")
        );
        let (code, _, err) = menu_run(&tmp, &["keep", "disc", "--out"]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu keep: error: argument --out: expected one argument\n"));
        let (code, _, err) = menu_run(&tmp, &["keep", "disc", "other", "--out", "job"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("lazymkv-dev menu: error: unrecognized arguments: other\n"), "{err}");
        for args in [&["keep", "-h"][..], &["keep", "disc", "--out", "job", "--help"][..]] {
            let (code, out, err) = menu_run(&tmp, args);
            assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
            assert!(out.starts_with(usage), "{args:?}: {out}");
            assert!(out.contains("menu-files"), "{args:?}: {out}");
        }
    }

    // ---- menu build (Task 8): the verb over made-up answers and session folders, written as plain files.

    use lazymkv_core::testsupport::menu_log_text;
    use lazymkv_tools::menu_build::picture::{write_png_new, Picture};
    use serde_json::{json, Value};

    const SECTION: &str = "Made-up audio menu";
    const LABEL: &str = "Made-up commentary";
    const READING: &str = "made-up  COMMENTARY";
    const THIRD: &str = "made-up third reading";
    const GUARD_LINE: &str = "Made-up guard commentary line";

    fn made_up_script(name: &str) -> String {
        format!("# made-up script {name}\nDOWN\nENTER\nwait 4000\nstate\nquit\n")
    }

    fn put_png(tmp: &Scratch, rel: &str, seed: u8) {
        let path = tmp.0.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let rgb = (0..40 * 20).flat_map(|i| [seed, (i % 200) as u8 + 40, 90]).collect();
        write_png_new(&path, &Picture { width: 40, height: 20, rgb }).unwrap();
    }

    /// A session folder `sessions/<rel>` with the script of `script_of` and a log giving audio `audio` on `00800`.
    fn put_session(tmp: &Scratch, rel: &str, script_of: &str, audio: i64) {
        tmp.write(&format!("sessions/{rel}/script.txt"), made_up_script(script_of));
        tmp.write(&format!("sessions/{rel}/log.txt"), menu_log_text("00800", audio, 4095, false, 4.25));
    }

    fn explorer_answer(label_of_first: &str) -> Value {
        let claim = |label: &str, session: &str| {
            json!({"section": SECTION, "label": label, "kind": "audio", "surface": "main", "applies": "at-play",
                   "session": session, "label_shot": "a1"})
        };
        json!({"form": "lazymkv menu agent answer v1", "role": "explorer",
               "start": {"session": "e001", "passed": [], "seconds_to_menu": null},
               "play": {"label": "PLAY", "session": "e002"},
               "choices": [claim(label_of_first, "e003"), claim("Made-up stereo", "e004")],
               "not_mapped": [], "quirks": [], "blocker": ""})
    }

    /// Every session folder and answer of one made-up disc: the explorer's claims, the checks of Play and c001, three
    /// replays of each, and the answers of an explorer, a checker and a reader.
    fn build_world(tmp: &Scratch) {
        tmp.write("sessions/explorer-1/e001/script.txt", made_up_script("e001"));
        put_session(tmp, "explorer-1/e002", "e002", 1);
        put_session(tmp, "explorer-1/e003", "e003", 2);
        put_session(tmp, "explorer-1/e004", "e004", 3);
        put_png(tmp, "sessions/explorer-1/e003/a1_half.png", 30);
        put_png(tmp, "sessions/explorer-1/e004/a1_half.png", 60);
        put_session(tmp, "play/v-play-1", "e002", 1);
        put_session(tmp, "checker-1/v-c001-1", "e003", 2);
        put_png(tmp, "sessions/checker-1/v-c001-1/a1_half.png", 90);
        put_png(tmp, "sessions/checker-1/v-c001-1/a1.png", 90);
        for n in 1..=3 {
            put_session(tmp, &format!("replay-play-{n}"), "e002", 1);
            put_session(tmp, &format!("replay-c001-{n}"), "e003", 2);
        }
        tmp.write("answers/explorer.json", explorer_answer(LABEL).to_string());
        let check =
            json!({"id": "c001", "highlights": "one", "printed": "text", "heading": SECTION, "reading": READING});
        let checker = json!({"form": "lazymkv menu agent answer v1", "role": "checker", "checks": [check]});
        tmp.write("answers/checker.json", checker.to_string());
        let reading = json!({"id": "c001", "printed": "text", "heading": SECTION, "reading": THIRD});
        let reader = json!({"form": "lazymkv menu agent answer v1", "role": "reader", "readings": [reading]});
        tmp.write("answers/reader.json", reader.to_string());
    }

    fn at(tmp: &Scratch, rel: &str) -> String {
        tmp.0.join(rel).to_str().unwrap().to_string()
    }

    /// The inputs of the made-up disc; `checker` and `replays` choose how far the build goes.
    fn build_inputs(tmp: &Scratch, checker: bool, replays: bool) -> Value {
        let mut inputs = json!({
            "form": "lazymkv menu build inputs v1", "slug": "made-up-1", "disc_id_sha1": null, "listing_sig": null,
            "made": {"by": "agent-explorer", "checked_by": "agent-checker", "date": "2026-12-10"},
            "sessions": at(tmp, "sessions"),
            "explorer": {"folder": "explorer-1", "answer": at(tmp, "answers/explorer.json")},
            "reader": {"answer": at(tmp, "answers/reader.json")},
            "guard": {"c001": {"luma": [GUARD_LINE], "inverted": null}},
        });
        if checker {
            inputs["checker"] = json!({"answer": at(tmp, "answers/checker.json"),
                                       "sessions": {"play": "play/v-play-1", "c001": "checker-1/v-c001-1"}});
        }
        if replays {
            let runs = |name: &str| {
                (1..=3).map(|n| json!({"session": format!("replay-{name}-{n}"), "exit": 0})).collect::<Vec<_>>()
            };
            inputs["replays"] = json!({"play": runs("play"), "c001": runs("c001")});
        }
        inputs
    }

    /// Writes `inputs` as `inputs.json` and runs `menu build inputs.json --out out`.
    fn build_run(tmp: &Scratch, inputs: &Value) -> (i32, String, String) {
        tmp.write("inputs.json", inputs.to_string());
        menu_run(tmp, &["build", "inputs.json", "--out", "out"])
    }

    #[test]
    fn build_runs_every_stage_and_prints_counts() {
        let tmp = Scratch::new("menu-build-all");
        build_world(&tmp);
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, true, true));
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        // The second choice (stereo) is not selected, so it stays at `read` and holds the map's level down.
        assert_eq!(
            out,
            printed(&[
                "explore choices=2 dropped=0",
                "select ids=2 streams=1",
                "confirm checked=2 kept=0 relabelled=0 split=0",
                "replay replayed=2 failed=0",
                "BUILD ok level=read choices=2",
            ])
        );
        let (code, shown, err) = menu_run(&tmp, &["show", "out"]);
        assert_eq!((code, err.as_str()), (0, ""), "{shown}");
        let (_, map) = read_map(&Ctx::for_test(&tmp.0), "out").unwrap();
        assert_eq!(map.play.check.level, menu::Level::Replayed);
        assert_eq!(map.choices[0].check.level, menu::Level::Replayed);
        assert_eq!(map.choices[1].check.level, menu::Level::Read);
    }

    #[test]
    fn build_of_a_map_whose_every_choice_is_replayed_ends_at_level_replayed() {
        let tmp = Scratch::new("menu-build-replayed");
        build_world(&tmp);
        let mut answer = explorer_answer(LABEL);
        answer["choices"].as_array_mut().unwrap().pop();
        tmp.write("answers/explorer.json", answer.to_string());
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, true, true));
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        assert_eq!(
            out,
            printed(&[
                "explore choices=1 dropped=0",
                "select ids=2 streams=1",
                "confirm checked=2 kept=0 relabelled=0 split=0",
                "replay replayed=2 failed=0",
                "BUILD ok level=replayed choices=1",
            ])
        );
        let (code, shown, err) = menu_run(&tmp, &["show", "out"]);
        assert_eq!((code, err.as_str()), (0, ""), "{shown}");
        assert!(shown.contains(LABEL), "{shown}");
    }

    #[test]
    fn build_without_a_checker_stops_after_select() {
        let tmp = Scratch::new("menu-build-no-checker");
        build_world(&tmp);
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, false, false));
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        assert_eq!(
            out,
            printed(&["explore choices=2 dropped=0", "select ids=2 streams=1", "BUILD ok level=read choices=2"])
        );
    }

    #[test]
    fn build_with_no_role_choice_says_so_and_ends_ok() {
        let tmp = Scratch::new("menu-build-no-role");
        build_world(&tmp);
        tmp.write("answers/explorer.json", explorer_answer("Made-up stereo too").to_string());
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, true, true));
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        assert_eq!(
            out,
            printed(&[
                "explore choices=2 dropped=0",
                "select ids=1 streams=0",
                "BUILD ok level=read choices=2 reason=no role choice",
            ])
        );
    }

    #[test]
    fn a_bad_explorer_answer_fails_at_explore_with_exit_1_and_makes_no_folder() {
        let tmp = Scratch::new("menu-build-bad-explorer");
        build_world(&tmp);
        tmp.write("answers/explorer.json", "{\"form\": \"made-up secret-key\"}");
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, true, true));
        assert_eq!((code, err.as_str()), (1, ""), "{out}");
        assert_eq!(out, printed(&["BUILD failed at explore: the explorer's answer is not of its form"]));
        assert!(!tmp.0.join("out").exists());
    }

    #[test]
    fn a_failure_after_explore_prints_the_lines_before_it_and_leaves_the_map() {
        let tmp = Scratch::new("menu-build-late-failure");
        build_world(&tmp);
        fs::create_dir(tmp.0.join("outside")).unwrap();
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(tmp.0.join("outside"), tmp.0.join("sessions/linked"));
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(tmp.0.join("outside"), tmp.0.join("sessions/linked"));
        if let Err(error) = made {
            eprintln!("skipped: a link could not be made ({:?})", error.kind());
            return;
        }
        let mut inputs = build_inputs(&tmp, true, true);
        inputs["checker"]["sessions"]["c001"] = json!("linked/v-c001-1");
        let (code, out, err) = build_run(&tmp, &inputs);
        assert_eq!((code, err.as_str()), (1, ""), "{out}");
        assert_eq!(
            out,
            printed(&[
                "explore choices=2 dropped=0",
                "select ids=2 streams=1",
                "BUILD failed at confirm: the check session of c001 is outside the sessions folder",
            ])
        );
        let (code, shown, _) = menu_run(&tmp, &["show", "out"]);
        assert_eq!(code, 0, "{shown}");
    }

    #[test]
    fn a_missing_sessions_folder_fails_at_explore_with_exit_1_and_makes_no_folder() {
        let tmp = Scratch::new("menu-build-no-sessions");
        build_world(&tmp);
        let mut inputs = build_inputs(&tmp, true, true);
        inputs["explorer"]["folder"] = json!("explorer-9");
        let (code, out, err) = build_run(&tmp, &inputs);
        assert_eq!((code, err.as_str()), (1, ""), "{out}");
        assert_eq!(out, printed(&["BUILD failed at explore: the explorer's sessions folder is missing"]));
        assert!(!tmp.0.join("out").exists());
        inputs["sessions"] = json!(at(&tmp, "sessions-misspelt"));
        let (code, out, _) = build_run(&tmp, &inputs);
        assert_eq!(code, 1, "{out}");
        assert_eq!(out, printed(&["BUILD failed at explore: the sessions folder is missing"]));
        assert!(!tmp.0.join("out").exists());
    }

    #[test]
    fn a_bad_checker_answer_fails_at_check_with_exit_1_and_leaves_the_map_as_explored() {
        let tmp = Scratch::new("menu-build-bad-checker");
        build_world(&tmp);
        tmp.write("answers/checker.json", format!("{{\"form\": \"{LABEL}\"}}"));
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, true, true));
        assert_eq!((code, err.as_str()), (1, ""), "{out}");
        assert_eq!(
            out,
            printed(&[
                "explore choices=2 dropped=0",
                "select ids=2 streams=1",
                "BUILD failed at check: the checker's answer is not of its form",
            ])
        );
        let (_, map) = read_map(&Ctx::for_test(&tmp.0), "out").unwrap();
        assert_eq!(map.play.check.level, menu::Level::Read);
        assert_eq!(map.choices[0].check.level, menu::Level::Read);
    }

    #[test]
    fn a_slug_the_map_format_refuses_is_a_usage_error() {
        let tmp = Scratch::new("menu-build-bad-slug");
        build_world(&tmp);
        let mut inputs = build_inputs(&tmp, true, true);
        inputs["slug"] = json!("Made Up");
        let (code, out, err) = build_run(&tmp, &inputs);
        assert_eq!((code, out.as_str()), (2, ""));
        let want = "lazymkv-dev menu: error: the inputs file: `slug` is not a slug the map format takes\n";
        assert!(err.ends_with(want), "{err}");
        assert!(!tmp.0.join("out").exists());
    }

    #[test]
    fn an_existing_out_folder_is_a_usage_error() {
        let tmp = Scratch::new("menu-build-out-exists");
        build_world(&tmp);
        fs::create_dir(tmp.0.join("out")).unwrap();
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, true, true));
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(fs::read_dir(tmp.0.join("out")).unwrap().count(), 0, "the folder is left as it was");
    }

    #[test]
    fn an_unknown_key_in_the_inputs_is_refused() {
        let tmp = Scratch::new("menu-build-unknown-key");
        build_world(&tmp);
        let mut inputs = build_inputs(&tmp, true, true);
        inputs["explorer"]["made-up-secret-key"] = json!(1);
        let (code, out, err) = build_run(&tmp, &inputs);
        assert_eq!((code, out.as_str()), (2, ""));
        let want = "lazymkv-dev menu: error: the inputs file: `explorer` has a key the form does not have\n";
        assert!(err.ends_with(want), "{err}");
        assert!(!err.contains("made-up-secret-key"), "{err}");
        assert!(!tmp.0.join("out").exists());
    }

    #[test]
    fn unreadable_inputs_are_a_usage_error() {
        let tmp = Scratch::new("menu-build-no-inputs");
        let (code, out, err) = menu_run(&tmp, &["build", "nowhere.json", "--out", "out"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.ends_with("lazymkv-dev menu: error: the inputs file cannot be read\n"), "{err}");
    }

    #[test]
    fn no_line_of_output_holds_a_label_or_a_recognised_line() {
        let tmp = Scratch::new("menu-build-no-quotes");
        build_world(&tmp);
        let first = build_run(&tmp, &build_inputs(&tmp, true, true));
        let existing = menu_run(&tmp, &["build", "inputs.json", "--out", "out"]);
        tmp.write("answers/explorer.json", format!("{{\"form\": \"{LABEL}\"}}"));
        let bad = menu_run(&tmp, &["build", "inputs.json", "--out", "out-2"]);
        for (code, out, err) in [first, existing, bad] {
            for text in [LABEL, READING, THIRD, GUARD_LINE, SECTION, "Made-up stereo"] {
                assert!(!out.contains(text) && !err.contains(text), "{code}: {text} in {out}{err}");
            }
        }
    }

    #[test]
    fn a_stream_with_one_choice_left_at_read_gets_no_role() {
        let tmp = Scratch::new("menu-build-read-no-role");
        build_world(&tmp);
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, false, false));
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        let (_, map) = read_map(&Ctx::for_test(&tmp.0), "out").unwrap();
        assert_eq!(map.choices[0].check.level, menu::Level::Read);
        let typed = disc(&parse(&menu_scan_text())).unwrap();
        let items = [menu::MadeUpItem {
            clip: "00001",
            in_time: 0,
            out_time: 900,
            audio: vec![(0x1100, 0x83, "eng"), (0x1101, 0x81, "eng"), (0x1102, 0x81, "spa")],
            subtitles: Vec::new(),
        }];
        let list = parse_playlist(&menu::made_up_playlist(&items)).unwrap();
        let playlists = std::collections::BTreeMap::from([("00800".to_string(), Ok(list))]);
        let report = menu::audio_roles(&map, &OffDecisions::default(), typed.title(0).unwrap(), &playlists);
        let row = report.audio.iter().find(|row| row.choices == ["c001"]).expect("the stream c001 labels");
        assert_eq!(row.role, Some(menu::AudioRole::Commentary), "{row:?}");
        assert_eq!(row.confirms(), None, "{row:?}");
    }

    #[test]
    fn a_stream_with_one_choice_replayed_and_another_left_at_read_gets_no_role() {
        // Review Focus 5: c001 and c002 both name the same stream (audio 2); only c001 is checked and replayed.
        let tmp = Scratch::new("menu-build-replayed-and-read");
        build_world(&tmp);
        put_session(&tmp, "explorer-1/e004", "e004", 2);
        let mut answer = explorer_answer(LABEL);
        answer["choices"][1]["label"] = json!("Made-up commentary two");
        tmp.write("answers/explorer.json", answer.to_string());
        let (code, out, err) = build_run(&tmp, &build_inputs(&tmp, true, true));
        assert_eq!((code, err.as_str()), (0, ""), "{out}");
        let (_, map) = read_map(&Ctx::for_test(&tmp.0), "out").unwrap();
        assert_eq!(map.choices[0].check.level, menu::Level::Replayed);
        assert_eq!(map.choices[1].check.level, menu::Level::Read);
        let typed = disc(&parse(&menu_scan_text())).unwrap();
        let items = [menu::MadeUpItem {
            clip: "00001",
            in_time: 0,
            out_time: 900,
            audio: vec![(0x1100, 0x83, "eng"), (0x1101, 0x81, "eng"), (0x1102, 0x81, "spa")],
            subtitles: Vec::new(),
        }];
        let list = parse_playlist(&menu::made_up_playlist(&items)).unwrap();
        let playlists = std::collections::BTreeMap::from([("00800".to_string(), Ok(list))]);
        let report = menu::audio_roles(&map, &OffDecisions::default(), typed.title(0).unwrap(), &playlists);
        let row = report.audio.iter().find(|row| row.choices.contains(&"c001".to_string())).expect("the stream");
        assert_eq!(row.choices, ["c001", "c002"], "{row:?}");
        assert_eq!(row.confirms(), None, "{row:?}");
    }

    #[test]
    fn the_help_lists_build() {
        let tmp = Scratch::new("menu-build-help");
        let (code, out, err) = menu_run(&tmp, &["-h"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.contains("build INPUTS --out DIR"), "{out}");
        assert!(out.starts_with(ALL_USAGE), "{out}");
        for args in [&["build", "-h"][..], &["build", "inputs.json", "--out", "out", "--help"][..]] {
            let (code, out, err) = menu_run(&tmp, args);
            assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
            assert!(out.starts_with("usage: lazymkv-dev menu build [-h] INPUTS --out DIR\n"), "{args:?}: {out}");
            assert!(out.contains("BUILD ok level="), "{args:?}: {out}");
        }
    }

    #[test]
    fn build_missing_and_extra_arguments_are_usage_errors() {
        let tmp = Scratch::new("menu-build-usage");
        let usage = "usage: lazymkv-dev menu build [-h] INPUTS --out DIR\n";
        let (code, _, err) = menu_run(&tmp, &["build", "inputs.json"]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu build: error: the following arguments are required: --out\n"));
        let (code, _, err) = menu_run(&tmp, &["build"]);
        assert_eq!(code, 2);
        assert_eq!(
            err,
            format!("{usage}lazymkv-dev menu build: error: the following arguments are required: INPUTS, --out\n")
        );
        let (code, _, err) = menu_run(&tmp, &["build", "a", "b", "--out", "out"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("lazymkv-dev menu: error: unrecognized arguments: b\n"), "{err}");
    }

    // ---- menu tree (agent mode step 4, pull request 2): the verb over a made-up job folder.

    /// A made-up job folder `job` in `tmp`: three kept files and a listing that also names two clips.
    fn tree_job(tmp: &Scratch) {
        tmp.write("job/nav/BDMV/index.bdmv", "i");
        tmp.write("job/nav/BDMV/PLAYLIST/00001.mpls", "p");
        tmp.write("job/menu-files/BDMV/JAR/00000.jar", "j");
        tmp.write(
            "job/files.json",
            r#"[{"path": "BDMV/index.bdmv", "size": 1}, {"path": "BDMV/PLAYLIST/00001.mpls", "size": 1},
                {"path": "BDMV/JAR/00000.jar", "size": 1}, {"path": "BDMV/STREAM/00001.m2ts", "size": 3000000000},
                {"path": "BDMV/STREAM/00002.m2ts", "size": 0}]"#,
        );
    }

    #[test]
    fn menu_tree_makes_the_tree_and_prints_its_counts() {
        let tmp = Scratch::new("menu-tree");
        tree_job(&tmp);
        let (code, out, err) = menu_run(&tmp, &["tree", "job", "--out", "tree"]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "tree copied=3 stand_ins=2\nTREE ok\n", ""));
        assert_eq!(fs::metadata(tmp.0.join("tree/BDMV/STREAM/00001.m2ts")).unwrap().len(), 3_000_000_000);
    }

    #[test]
    fn menu_tree_refuses_an_existing_target_with_exit_1() {
        let tmp = Scratch::new("menu-tree-taken");
        tree_job(&tmp);
        fs::create_dir(tmp.0.join("tree")).unwrap();
        let (code, out, err) = menu_run(&tmp, &["tree", "job", "--out", "tree"]);
        assert_eq!((code, err.as_str()), (1, ""));
        assert!(out.starts_with("TREE failed: ") && out.ends_with('\n') && out.lines().count() == 1, "{out}");
    }

    #[test]
    fn menu_tree_missing_and_extra_arguments_are_usage_errors_and_help_prints_its_usage() {
        let tmp = Scratch::new("menu-tree-usage");
        let usage = "usage: lazymkv-dev menu tree [-h] JOB --out DIR\n";
        let (code, _, err) = menu_run(&tmp, &["tree", "job"]);
        assert_eq!(code, 2);
        assert_eq!(err, format!("{usage}lazymkv-dev menu tree: error: the following arguments are required: --out\n"));
        let (code, _, err) = menu_run(&tmp, &["tree"]);
        assert_eq!(code, 2);
        assert_eq!(
            err,
            format!("{usage}lazymkv-dev menu tree: error: the following arguments are required: JOB, --out\n")
        );
        let (code, _, err) = menu_run(&tmp, &["tree", "job", "other", "--out", "tree"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("lazymkv-dev menu: error: unrecognized arguments: other\n"), "{err}");
        for args in [&["tree", "-h"][..], &["tree", "job", "--out", "tree", "--help"][..]] {
            let (code, out, err) = menu_run(&tmp, args);
            assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
            assert!(out.starts_with(usage), "{args:?}: {out}");
        }
    }

    // ---- menu replay (agent mode step 4, pull request 2): the faults that start no process.

    #[test]
    fn menu_replay_missing_and_bad_arguments_are_usage_errors_and_help_prints_its_usage() {
        let tmp = Scratch::new("menu-replay-usage");
        let usage = "usage: lazymkv-dev menu replay [-h] MAP --runtime FILE --disc NAME --job NAME [--runs N] \
                     [--only ID] [--apply] [--launcher FILE --menu-work DIR --java-home DIR]\n";
        let (code, out, err) = menu_run(&tmp, &["replay", "map", "--disc", "d01", "--job", "job"]);
        assert_eq!((code, out.as_str()), (2, ""));
        let missing = "lazymkv-dev menu replay: error: the following arguments are required: --runtime\n";
        assert_eq!(err, format!("{usage}{missing}"));
        let (code, _, err) = menu_run(&tmp, &["replay"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("required: MAP, --runtime, --disc, --job\n"), "{err}");
        for runs in ["0", "10", "x"] {
            let args = ["replay", "map", "--runtime", "r", "--disc", "d01", "--job", "job", "--runs", runs];
            let (code, out, err) = menu_run(&tmp, &args);
            assert_eq!((code, out.as_str()), (2, ""), "{runs}");
            assert!(err.ends_with("error: argument --runs: expected a number from 1 to 9\n"), "{err}");
        }
        for args in [&["replay", "-h"][..], &["replay", "map", "--apply", "--help"][..]] {
            let (code, out, err) = menu_run(&tmp, args);
            assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
            assert!(out.starts_with(usage), "{args:?}: {out}");
        }
    }

    #[test]
    fn menu_replay_with_a_runtime_that_does_not_read_fails_with_one_last_line_and_exit_1() {
        let tmp = Scratch::new("menu-replay-nothing");
        let args = ["replay", "map", "--runtime", "no-such-runtime.json", "--disc", "d01", "--job", "job"];
        let (code, out, err) = menu_run(&tmp, &args);
        assert_eq!((code, err.as_str()), (1, ""));
        assert!(out.starts_with("REPLAY failed") && out.ends_with('\n') && out.lines().count() == 1, "{out}");
    }

    // ---- menu replay, bind and run: the three options of a runtime file of the second form.

    const PLACE_OPTIONS: [&str; 6] = ["--launcher", "launch", "--menu-work", "menu work", "--java-home", "java"];

    /// The arguments of each of the three verbs up to its own required ones, with the runtime file `runtime.json`.
    fn verb_args() -> [(&'static str, Vec<&'static str>); 3] {
        let mut bind = vec!["bind", "explorer", "cmd"];
        bind.extend(BIND_FLAGS);
        [
            ("replay", vec!["replay", MAP_DIR, "--runtime", "runtime.json", "--disc", "d01", "--job", "job"]),
            ("bind", bind),
            (
                "run",
                vec!["run", "r", "--runtime", "runtime.json", "--disc", "d01", "--job", "job", "--agent", "a.json"],
            ),
        ]
    }

    /// The one line the verb `verb` ends with when it refuses for `reason`.
    fn verb_refusal(verb: &str, reason: &str) -> String {
        match verb {
            "replay" => format!("REPLAY failed: {reason}\n"),
            "bind" => format!("BIND failed: {reason}\n"),
            _ => format!("RUN failed stage=prepare reason={}\n", reason.replace(' ', "-")),
        }
    }

    /// `bind_world` with what each of the three verbs reads before it looks at its places.
    fn places_world(tag: &str, runtime: &Value) -> Scratch {
        let tmp = bind_world(tag);
        tmp.write("runtime.json", runtime.to_string());
        tmp.write("a.json", r#"["made-up-agent", "{brief}"]"#);
        tmp
    }

    fn made_up_v1(tmp: &Scratch) -> Value {
        let hash = "0".repeat(64);
        json!({
            "form": "lazymkv menu runtime v1", "root": tmp.0.join("rt").to_string_lossy(), "launcher": "bin/l",
            "result": "exit-code", "launcher_options": [], "driver": "bin/d",
            "files": {"bin/l": hash, "bin/d": hash},
        })
    }

    fn made_up_v2() -> Value {
        json!({
            "form": "lazymkv menu runtime v2", "result": "last-line", "driver": "menu-drive.exe",
            "libbluray": "1.5.0", "files": {"menu-drive.exe": "0".repeat(64)},
        })
    }

    #[test]
    fn the_three_options_go_together() {
        // No file of the verb exists here: the fault is found before any is read.
        let tmp = Scratch::new("menu-places-together");
        for (verb, args) in verb_args() {
            for some in [&PLACE_OPTIONS[..2], &PLACE_OPTIONS[2..4], &PLACE_OPTIONS[4..], &PLACE_OPTIONS[..4]] {
                let mut args = args.clone();
                args.extend(some);
                let (code, out, err) = menu_run(&tmp, &args);
                assert_eq!((code, out.as_str()), (2, ""), "{verb} {some:?}: {err}");
                assert!(err.starts_with(&format!("usage: lazymkv-dev menu {verb} [-h] ")), "{err}");
                let message = "error: --launcher, --menu-work and --java-home go together\n";
                assert!(err.ends_with(&format!("lazymkv-dev menu {verb}: {message}")), "{verb} {some:?}: {err}");
            }
            let mut args = args.clone();
            args.push("--java-home");
            let (code, _, err) = menu_run(&tmp, &args);
            assert_eq!(code, 2);
            assert!(err.ends_with("error: argument --java-home: expected one argument\n"), "{err}");
        }
    }

    #[test]
    fn a_v1_file_refuses_them() {
        let tmp = places_world("menu-places-v1", &json!({}));
        tmp.write("runtime.json", made_up_v1(&tmp).to_string());
        for (verb, mut args) in verb_args() {
            args.extend(PLACE_OPTIONS);
            let (code, out, err) = menu_run(&tmp, &args);
            let reason = "a runtime file of the first form names its own launcher";
            assert_eq!((code, out, err.as_str()), (1, verb_refusal(verb, reason), ""), "{verb}");
        }
        assert!(!tmp.0.join("cmd").exists() && !tmp.0.join("work").exists() && !tmp.0.join("r").exists());
    }

    #[test]
    fn a_v2_file_without_them_is_refused_in_the_files_own_words() {
        let tmp = places_world("menu-places-none", &made_up_v2());
        for (verb, args) in verb_args() {
            let (code, out, err) = menu_run(&tmp, &args);
            let reason = "the runtime file needs a launcher, a work folder and Java's folder";
            assert_eq!((code, out, err.as_str()), (1, verb_refusal(verb, reason), ""), "{verb}");
        }
        assert!(!tmp.0.join("cmd").exists() && !tmp.0.join("work").exists() && !tmp.0.join("r").exists());
    }

    #[test]
    fn a_menu_work_folder_or_a_java_home_that_cannot_be_read_is_refused() {
        let tmp = places_world("menu-places-unreal", &made_up_v2());
        let work = "the menu work folder cannot be used: its path cannot be read";
        let java = "Java's folder cannot be used: its path cannot be read";
        for (there, reason) in [("java", work), ("menu work", java)] {
            fs::create_dir(tmp.0.join(there)).unwrap();
            for (verb, mut args) in verb_args() {
                args.extend(PLACE_OPTIONS);
                let (code, out, err) = menu_run(&tmp, &args);
                assert_eq!((code, out, err.as_str()), (1, verb_refusal(verb, reason), ""), "{verb}");
            }
            fs::remove_dir(tmp.0.join(there)).unwrap();
        }
    }

    #[test]
    fn bind_hands_the_places_on_as_real_paths() {
        let tmp = places_world("menu-places-bind", &made_up_v2());
        for folder in ["menu work/disc/d01", "java"] {
            fs::create_dir_all(tmp.0.join(folder)).unwrap();
        }
        // In a folder of its own: the programs' folder is the runtime file's, and the agent's work folder is beside it.
        tmp.write("rel/runtime.json", made_up_v2().to_string());
        // A `..` in what is given: the folders are made real, the launcher is only made absolute.
        let more = ["--launcher", "launch", "--menu-work", "java/../menu work", "--java-home", "menu work/../java"];
        let mut args = vec!["bind", "explorer", "cmd", "--runtime", "java/../rel/runtime.json"];
        args.extend(&BIND_FLAGS[2..]);
        args.extend(more);
        let (code, out, err) = menu_run(&tmp, &args);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "BIND ok\n", ""));
        let state: Value = serde_json::from_slice(&fs::read(tmp.0.join("cmd").join(STATE_FILE)).unwrap()).unwrap();
        let real = |name: &str| json!(real_path(&tmp.0.join(name)).unwrap().to_string_lossy());
        assert_eq!(state["launcher"], json!(tmp.0.join("launch").to_string_lossy()));
        assert_eq!(state["menu_work"], real("menu work"));
        assert_eq!(state["java_home"], real("java"));
        // The runtime file too: its folder goes to the launcher as the programs' folder.
        assert_eq!(state["runtime"], real("rel/runtime.json"));
    }

    // ---- menu bind (agent mode step 4, pull request 2, Task 8): the verb over made-up files.

    /// The bound copy's file name in the command folder: `lazymkv-menu` with the system's suffix.
    fn copy_name() -> String {
        format!("lazymkv-menu{}", std::env::consts::EXE_SUFFIX)
    }

    /// `world` with a made-up runtime file `runtime.json` and a made-up program `prog/lazymkv-menu`; the verb only
    /// reads and hashes the first and copies the second.
    fn bind_world(tag: &str) -> Scratch {
        let tmp = world(tag, None);
        tmp.write("runtime.json", "{}");
        tmp.write("prog/lazymkv-menu", "made-up program bytes");
        tmp
    }

    /// The arguments every bind of the tests share, after `bind ROLE DIR`.
    const BIND_FLAGS: [&str; 10] = [
        "--runtime",
        "runtime.json",
        "--disc",
        "d01",
        "--job",
        "job",
        "--work",
        "work",
        "--program",
        "prog/lazymkv-menu",
    ];

    /// `menu bind ROLE DIR` with the shared flags and `more`.
    fn bind_run(tmp: &Scratch, role: &str, dir: &str, more: &[&str]) -> (i32, String, String) {
        let mut args = vec!["bind", role, dir];
        args.extend(BIND_FLAGS);
        args.extend(more);
        menu_run(tmp, &args)
    }

    /// `menu bind explorer cmd` with the shared flags but the program's, which `program` gives (none for the default).
    fn bind_run_program(tmp: &Scratch, program: Option<&str>) -> (i32, String, String) {
        let mut args = vec!["bind", "explorer", "cmd"];
        args.extend(&BIND_FLAGS[..8]);
        args.extend(program.map(|program| ["--program", program]).into_iter().flatten());
        menu_run(tmp, &args)
    }

    /// The made-up state of `cmd`, read as the command reads it.
    fn bound_state(tmp: &Scratch) -> StateView {
        read_state(&tmp.0.join("cmd").join(STATE_FILE)).unwrap()
    }

    /// `status` of the state in `cmd`, as the bound program prints it.
    fn bound_status(tmp: &Scratch) -> String {
        let state = tmp.0.join("cmd").join(STATE_FILE);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = main_with(&["status".to_string()], Some(&state), &StdProcessGuard, &mut out, &mut err);
        assert_eq!((code, err.as_slice()), (0, &b""[..]));
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn bind_explorer_prepares_the_work_folder_and_writes_the_state() {
        let tmp = bind_world("menu-bind-explorer");
        let (code, out, err) = bind_run(&tmp, "explorer", "cmd", &[]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "BIND ok\n", ""));
        assert_eq!(fs::read_to_string(tmp.0.join("work/BRIEF.md")).unwrap(), brief(BriefRole::Explorer));
        assert!(tmp.0.join("work/scripts").is_dir());
        assert_eq!(fs::read(tmp.0.join("cmd").join(copy_name())).unwrap(), b"made-up program bytes");
        let view = bound_state(&tmp);
        assert_eq!((view.role, view.used, view.closed, view.running), (Role::Explorer, 0, false, false));
        assert_eq!(bound_status(&tmp), "sessions used 0 of 150\n");
    }

    #[test]
    fn bind_explorer_takes_a_cap_a_folder_and_a_time() {
        let tmp = bind_world("menu-bind-explorer-flags");
        let more = ["--cap", "7", "--folder", "explorer-9", "--maxsec", "120"];
        let (code, out, _) = bind_run(&tmp, "explorer", "cmd", &more);
        assert_eq!((code, out.as_str()), (0, "BIND ok\n"));
        assert_eq!(bound_status(&tmp), "sessions used 0 of 7\n");
        let bytes = fs::read(tmp.0.join("cmd").join(STATE_FILE)).unwrap();
        let state: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!((state["folder"].as_str(), state["maxsec"].as_u64()), (Some("explorer-9"), Some(120)));
        let profile = serde_json::json!({
            "region": "A", "country": "us", "menu_lang": "eng", "audio_lang": "eng", "pg_lang": "eng"
        });
        assert_eq!(state["profile"], profile);
    }

    #[test]
    fn bind_checker_takes_its_scripts_from_the_map_and_writes_ids_txt() {
        let tmp = bind_world("menu-bind-checker");
        let (code, out, err) = bind_run(&tmp, "checker", "cmd", &["--map", MAP_DIR, "--ids", "c001,c002"]);
        assert_eq!((code, out.as_str(), err.as_str()), (0, "BIND ok\n", ""));
        assert_eq!(fs::read_to_string(tmp.0.join("work/BRIEF.md")).unwrap(), brief(BriefRole::Checker));
        assert_eq!(fs::read_to_string(tmp.0.join("work/ids.txt")).unwrap(), "c001\nc002\n");
        assert!(!tmp.0.join("work/scripts").exists());
        assert_eq!(bound_state(&tmp).role, Role::Checker);
        assert_eq!(bound_status(&tmp), "sessions used 0 of 4\n", "two runs of each of two ids");
        assert_eq!(CHECK_RUNS_DEFAULT, 2);
    }

    #[cfg(unix)]
    #[test]
    fn bind_refuses_a_map_script_that_is_a_link_into_the_work_folder_before_anything_is_made() {
        let tmp = bind_world("menu-bind-script-link");
        tmp.write("work/mine.txt", "mine");
        fs::create_dir_all(tmp.0.join(MAP_DIR).join("scripts")).unwrap();
        let link = tmp.0.join(MAP_DIR).join("scripts/c001.txt");
        std::os::unix::fs::symlink(tmp.0.join("work/mine.txt"), link).unwrap();
        let (code, out, _) = bind_run(&tmp, "checker", "cmd", &["--map", MAP_DIR, "--ids", "c001"]);
        assert_eq!((code, out.as_str()), (1, "BIND failed: the map is inside the work folder\n"));
        let made = ["cmd", "work/BRIEF.md", "work/ids.txt"].iter().any(|name| tmp.0.join(name).exists());
        assert!(!made, "nothing was made");
        assert_eq!(fs::read_to_string(tmp.0.join("work/mine.txt")).unwrap(), "mine");
    }

    #[test]
    fn bind_the_state_stands_beside_a_real_copy_of_the_program_and_reads_back() {
        let tmp = bind_world("menu-bind-copy");
        assert_eq!(bind_run(&tmp, "explorer", "cmd", &[]).0, 0);
        let copy = tmp.0.join("cmd").join(copy_name());
        assert_eq!(fs::read(&copy).unwrap(), fs::read(tmp.0.join("prog/lazymkv-menu")).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, PermissionsExt};
            let meta = fs::metadata(&copy).unwrap();
            assert_eq!(meta.permissions().mode() & 0o777, 0o755, "rwxr-xr-x whatever the umask");
            assert_eq!(meta.nlink(), 1, "a copy, not a link");
        }
        assert!(tmp.0.join("cmd").join(STATE_FILE).is_file());
        assert_eq!(bound_state(&tmp).used, 0);
    }

    #[test]
    fn bind_copies_a_program_of_another_name_as_lazymkv_menu() {
        // FW-8: the copy is always named lazymkv-menu, so the state's name stands beside it.
        let tmp = bind_world("menu-bind-other-name");
        tmp.write("prog/made-up-build", "made-up program bytes");
        let (code, out, err) = bind_run_program(&tmp, Some("prog/made-up-build"));
        assert_eq!((code, out.as_str(), err.as_str()), (0, "BIND ok\n", ""));
        let copy = tmp.0.join("cmd").join(copy_name());
        assert_eq!(fs::read(&copy).unwrap(), b"made-up program bytes");
        assert!(!tmp.0.join("cmd/made-up-build").exists());
        assert!(tmp.0.join("cmd").join(STATE_FILE).is_file());
    }

    #[test]
    fn bind_refuses_a_program_inside_the_work_folder_and_makes_nothing() {
        let tmp = bind_world("menu-bind-program-in-work");
        tmp.write("work/lazymkv-menu", "made-up program bytes");
        let (code, out, err) = bind_run_program(&tmp, Some("work/lazymkv-menu"));
        assert_eq!((code, out.as_str(), err.as_str()), (1, "BIND failed: the program is inside the work folder\n", ""));
        assert!(!tmp.0.join("cmd").exists() && !tmp.0.join("work/BRIEF.md").exists(), "nothing was made");
    }

    #[test]
    fn bind_refuses_an_existing_state_an_existing_program_or_an_existing_brief_and_overwrites_nothing() {
        for (tag, existing) in [
            ("menu-bind-taken-state", "cmd/lazymkv-menu.state.json".to_string()),
            ("menu-bind-taken-program", format!("cmd/{}", copy_name())),
            ("menu-bind-taken-brief", "work/BRIEF.md".to_string()),
        ] {
            let tmp = bind_world(tag);
            tmp.write(&existing, "mine");
            let (code, out, err) = bind_run(&tmp, "explorer", "cmd", &[]);
            assert_eq!((code, err.as_str()), (1, ""), "{existing}");
            assert!(out.starts_with("BIND failed: ") && out.ends_with('\n') && out.lines().count() == 1, "{out}");
            assert_eq!(fs::read_to_string(tmp.0.join(&existing)).unwrap(), "mine", "{existing}");
            let state = tmp.0.join("cmd").join(STATE_FILE);
            assert_eq!(state.exists(), existing.ends_with(".state.json"), "no state is written: {existing}");
        }
        let tmp = bind_world("menu-bind-taken-brief-only");
        tmp.write("work/BRIEF.md", "mine");
        assert_eq!(bind_run(&tmp, "explorer", "cmd", &[]).0, 1);
        let copy = tmp.0.join("cmd").join(copy_name());
        assert!(!copy.exists(), "the program is copied after the work folder is prepared");
        assert!(!tmp.0.join("work/scripts").exists());
    }

    #[test]
    fn bind_refuses_a_command_folder_inside_the_work_folder_and_writes_nothing() {
        let tmp = bind_world("menu-bind-inside");
        let (code, out, err) = bind_run(&tmp, "explorer", "work/cmd", &[]);
        assert_eq!((code, err.as_str()), (1, ""));
        assert_eq!(out, "BIND failed: the command folder must not be inside the work folder\n");
        assert!(!tmp.0.join("work").exists(), "nothing was made");
    }

    #[test]
    fn bind_without_the_program_beside_the_developer_program_is_the_fixed_failure() {
        let tmp = bind_world("menu-bind-no-program");
        let (code, out, err) = bind_run_program(&tmp, None);
        assert_eq!((code, err.as_str()), (1, ""));
        assert_eq!(out, "BIND failed: the program lazymkv-menu was not found beside lazymkv-dev\n");
        assert!(!tmp.0.join("work").exists() && !tmp.0.join("cmd").exists(), "nothing was made");
        let (code, out, _) = bind_run_program(&tmp, Some("prog/absent"));
        assert_eq!((code, out.as_str()), (1, "BIND failed: the program file cannot be read\n"));
        assert!(!tmp.0.join("work").exists() && !tmp.0.join("cmd").exists(), "nothing was made");
    }

    #[test]
    fn bind_refuses_a_bad_value_before_anything_is_written() {
        let tmp = bind_world("menu-bind-bad-values");
        let plain = "the disc, the job and the folder must be plain names";
        for (more, reason) in [
            (&["--disc", "d/01"][..], plain),
            (&["--folder", "a b"][..], plain),
            (&["--runtime", "absent.json"][..], "the runtime file does not read"),
        ] {
            let (code, out, err) = bind_run(&tmp, "explorer", "cmd", more);
            assert_eq!((code, err.as_str()), (1, ""), "{more:?}");
            assert_eq!(out, format!("BIND failed: {reason}\n"), "{more:?}");
            assert!(!tmp.0.join("work").exists() && !tmp.0.join("cmd").exists(), "{more:?}");
        }
        let (code, out, _) = bind_run(&tmp, "checker", "cmd", &["--map", MAP_DIR, "--ids", "c900"]);
        assert_eq!((code, out.as_str()), (1, "BIND failed: no id has a script in the map\n"));
        let (code, out, _) = bind_run(&tmp, "checker", "cmd", &["--map", "maps/absent", "--ids", "c001"]);
        assert_eq!((code, out.as_str()), (1, "BIND failed: the map cannot be read\n"));
        assert!(!tmp.0.join("work").exists() && !tmp.0.join("cmd").exists());
    }

    #[test]
    fn bind_checker_without_a_map_or_ids_is_a_usage_fault() {
        let tmp = bind_world("menu-bind-checker-usage");
        for more in [&[][..], &["--map", MAP_DIR][..], &["--ids", "c001"][..]] {
            let (code, out, err) = bind_run(&tmp, "checker", "cmd", more);
            assert_eq!((code, out.as_str()), (2, ""), "{more:?}");
            assert!(err.starts_with("usage: lazymkv-dev menu bind [-h] "), "{err}");
            assert!(err.contains("lazymkv-dev menu bind: error: the following arguments are required: "), "{err}");
        }
        assert!(!tmp.0.join("work").exists() && !tmp.0.join("cmd").exists());
    }

    #[test]
    fn bind_missing_extra_and_bad_arguments_are_usage_faults_and_help_prints_its_usage() {
        let tmp = bind_world("menu-bind-usage");
        let usage = "usage: lazymkv-dev menu bind [-h] {explorer,checker} DIR --runtime FILE --disc NAME --job NAME \
                     --work DIR [--program FILE] [--folder NAME] [--cap N] [--maxsec N] [--map DIR] \
                     [--ids ID,ID,...] [--launcher FILE --menu-work DIR --java-home DIR]\n";
        let (code, out, err) = menu_run(&tmp, &["bind"]);
        assert_eq!((code, out.as_str()), (2, ""));
        let missing = "the following arguments are required: ROLE, DIR, --runtime, --disc, --job, --work";
        assert_eq!(err, format!("{usage}lazymkv-dev menu bind: error: {missing}\n"));
        let (code, _, err) = bind_run(&tmp, "player", "cmd", &[]);
        assert_eq!(code, 2);
        let invalid = "error: argument ROLE: invalid choice: 'player' (choose from 'explorer', 'checker')\n";
        assert!(err.ends_with(invalid), "{err}");
        for (more, reason) in [
            (&["--cap", "0"][..], "argument --cap: expected a number of 1 or more"),
            (&["--cap", "x"][..], "argument --cap: expected a number of 1 or more"),
            (&["--maxsec", "0"][..], "argument --maxsec: expected a number from 1 to 3600"),
            (&["--maxsec", "3601"][..], "argument --maxsec: expected a number from 1 to 3600"),
            (&["--map", MAP_DIR][..], "--map and --ids are for the checker only"),
        ] {
            let (code, out, err) = bind_run(&tmp, "explorer", "cmd", more);
            assert_eq!((code, out.as_str()), (2, ""), "{more:?}");
            assert!(err.ends_with(&format!("lazymkv-dev menu bind: error: {reason}\n")), "{more:?}: {err}");
        }
        let (code, _, err) = bind_run(&tmp, "explorer", "cmd", &["other"]);
        assert_eq!(code, 2);
        assert!(err.ends_with("lazymkv-dev menu: error: unrecognized arguments: other\n"), "{err}");
        assert!(!tmp.0.join("work").exists() && !tmp.0.join("cmd").exists());
        for args in [&["bind", "-h"][..], &["bind", "explorer", "cmd", "--help"][..]] {
            let (code, out, err) = menu_run(&tmp, args);
            assert_eq!((code, err.as_str()), (0, ""), "{args:?}");
            assert!(out.starts_with(usage), "{args:?}: {out}");
            assert!(out.contains("BIND ok"), "{out}");
        }
        assert!(menu_run(&tmp, &["-h"]).1.contains("  bind ROLE DIR "));
    }

    /// A runtime file `runtime.json` of `tmp` that parses, whose root is `root` (relative to `tmp`).
    fn runtime_file_with_root(tmp: &Scratch, root: &str) {
        let hash = "0123456789abcdef".repeat(4);
        let value = serde_json::json!({
            "form": "lazymkv menu runtime v1", "root": tmp.0.join(root).to_string_lossy(), "launcher": "bin/l",
            "result": "exit-code", "launcher_options": [], "driver": "bin/d",
            "files": {"bin/l": hash, "bin/d": hash},
        });
        tmp.write("runtime.json", serde_json::to_vec(&value).unwrap());
    }

    #[cfg(unix)]
    fn set_mode(path: &std::path::Path, mode: u32) {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn bind_failing_removes_what_it_made_leaves_the_rest_and_the_same_bind_then_succeeds() {
        // The program cannot be read: the copy fails after the command folder, BRIEF.md and scripts were made.
        for (tag, folder_before) in [("menu-bind-undo-new", false), ("menu-bind-undo-old", true)] {
            let tmp = bind_world(tag);
            tmp.write("work/mine.txt", "mine");
            if folder_before {
                tmp.write("cmd/keep.txt", "kept");
            }
            set_mode(&tmp.0.join("prog/lazymkv-menu"), 0o000);
            if fs::File::open(tmp.0.join("prog/lazymkv-menu")).is_ok() {
                set_mode(&tmp.0.join("prog/lazymkv-menu"), 0o644);
                continue; // a user that reads any file: the failure cannot be made here
            }
            let (code, out, err) = bind_run(&tmp, "explorer", "cmd", &[]);
            assert_eq!((code, out.as_str(), err.as_str()), (1, "BIND failed: the program cannot be copied\n", ""));
            assert!(!tmp.0.join("work/BRIEF.md").exists() && !tmp.0.join("work/scripts").exists());
            let mine = fs::read_to_string(tmp.0.join("work/mine.txt")).unwrap();
            assert_eq!(mine, "mine", "the owner's file is untouched");
            assert_eq!(tmp.0.join("cmd").exists(), folder_before, "{tag}: an old folder stays, a new one goes");
            assert!(!tmp.0.join("cmd").join(copy_name()).exists() && !tmp.0.join("cmd").join(STATE_FILE).exists());
            if folder_before {
                assert_eq!(fs::read_to_string(tmp.0.join("cmd/keep.txt")).unwrap(), "kept");
            }
            set_mode(&tmp.0.join("prog/lazymkv-menu"), 0o644);
            let (code, out, _) = bind_run(&tmp, "explorer", "cmd", &[]);
            assert_eq!((code, out.as_str()), (0, "BIND ok\n"), "{tag}: the same bind runs again");
        }
    }

    #[test]
    fn bind_refuses_a_taken_name_before_anything_is_made_and_runs_when_it_is_gone() {
        // The command folder exists already and holds the program: nothing else is made, and it stays as it was.
        let tmp = bind_world("menu-bind-taken-early");
        tmp.write(&format!("cmd/{}", copy_name()), "mine");
        let (code, out, _) = bind_run(&tmp, "explorer", "cmd", &[]);
        let reason = "the command folder holds the program or the state file already";
        assert_eq!((code, out), (1, format!("BIND failed: {reason}\n")));
        assert!(!tmp.0.join("work").exists(), "the work folder was not made");
        assert_eq!(fs::read_to_string(tmp.0.join("cmd").join(copy_name())).unwrap(), "mine");
        fs::remove_file(tmp.0.join("cmd").join(copy_name())).unwrap();
        assert_eq!(bind_run(&tmp, "explorer", "cmd", &[]).1, "BIND ok\n");
        // The work folder holds `scripts` already: the command folder is not made and no brief is written.
        let tmp = bind_world("menu-bind-taken-scripts");
        tmp.write("work/scripts/s01.txt", "mine");
        let (code, out, _) = bind_run(&tmp, "explorer", "cmd", &[]);
        let reason = "the work folder already holds a file this bind would write";
        assert_eq!((code, out), (1, format!("BIND failed: {reason}\n")));
        assert!(!tmp.0.join("cmd").exists() && !tmp.0.join("work/BRIEF.md").exists());
        assert_eq!(fs::read_to_string(tmp.0.join("work/scripts/s01.txt")).unwrap(), "mine");
        fs::remove_dir_all(tmp.0.join("work/scripts")).unwrap();
        assert_eq!(bind_run(&tmp, "explorer", "cmd", &[]).1, "BIND ok\n");
    }

    #[test]
    fn bind_refuses_what_the_command_trusts_standing_in_the_work_folder() {
        let inside = |what: &str| format!("BIND failed: the {what} is inside the work folder\n");
        // The runtime file in the work folder.
        let tmp = bind_world("menu-bind-trust-file");
        tmp.write("work/runtime.json", "{}");
        let more = ["--runtime", "work/runtime.json"];
        let (code, out, _) = bind_run(&tmp, "explorer", "cmd", &more);
        assert_eq!((code, out), (1, inside("runtime file")));
        assert!(!tmp.0.join("cmd").exists() && !tmp.0.join("work/BRIEF.md").exists());
        // The runtime's root in the work folder, and equal to it.
        for root in ["work/rt", "work"] {
            let tmp = bind_world("menu-bind-trust-root");
            runtime_file_with_root(&tmp, root);
            let (code, out, _) = bind_run(&tmp, "explorer", "cmd", &[]);
            assert_eq!((code, out), (1, inside("runtime root")), "{root}");
            assert!(!tmp.0.join("cmd").exists() && !tmp.0.join("work").exists(), "{root}");
        }
        // The map in the work folder (the work folder is the map's parent here).
        let tmp = bind_world("menu-bind-trust-map");
        let (code, out, _) = bind_run(&tmp, "checker", "cmd", &["--map", MAP_DIR, "--ids", "c001", "--work", "maps"]);
        assert_eq!((code, out), (1, inside("map")));
        assert!(!tmp.0.join("cmd").exists() && !tmp.0.join("maps/BRIEF.md").exists());
        // The work folder in the command folder.
        let tmp = bind_world("menu-bind-trust-work");
        let (code, out, _) = bind_run(&tmp, "explorer", "cmd", &["--work", "cmd/work"]);
        assert_eq!((code, out.as_str()), (1, "BIND failed: the work folder is inside the command folder\n"));
        assert!(!tmp.0.join("cmd").exists());
    }

    #[test]
    fn bind_ids_that_are_not_plain_words_are_a_usage_fault_and_not_dropped() {
        let tmp = bind_world("menu-bind-ids");
        for ids in [" c002", "c001,", "c001,,c002", "c001, c002", "c0-1"] {
            let (code, out, err) = bind_run(&tmp, "checker", "cmd", &["--map", MAP_DIR, "--ids", ids]);
            assert_eq!((code, out.as_str()), (2, ""), "{ids:?}");
            assert!(err.ends_with("menu bind: error: argument --ids: expected ids separated by commas\n"), "{err}");
        }
        assert!(!tmp.0.join("work").exists() && !tmp.0.join("cmd").exists());
    }
}
