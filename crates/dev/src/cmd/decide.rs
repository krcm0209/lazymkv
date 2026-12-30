//! `lazymkv-dev decide (<slug> <label> | --rec DIR) [--text DIR] [--selection all|eng] [--settings FILE]
//! [--tmdb-search FILE] [--tmdb-record FILE] [--remembered FILE] [--overrides FILE] [--again FILE] [--menu MAP]
//! [--evidence DIR] [--sessions FILE] [--planned FILE] [--folder FILE]`
//! (port spec 3.4; `--settings FILE`, spec 14's settings for the plan and decision sections and the subtitles section's
//! event threshold, is phase 1's; the three replay flags are phase 2's; `--menu MAP` is menu maps increment 3's;
//! `--overrides FILE` is phase 3's): the first
//! form of the design spec's phase 1 command that reads a recording and prints its decisions.
//! For one rip label it prints one JSON document, `DecideDoc`: `reconcile` (the scan's streams against the rip's
//! header, header.json or mkvmerge.json, spec 3.3), `audio` (the content rule over every audio-levels-20ms-* folder
//! of the label, or why a folder was skipped), `subtitles` (the text rule over the title's OCR text, or why it was
//! skipped) and `reviews` (the review reasons of the audio verdicts and the subtitle decisions; the reconciler raises
//! none). No Python had this command: each section is a function an earlier task ported (reconcile; results and
//! folder_json; subs_run and subs_json), run on the inputs spec 3.3's `recording` derives (the title and the
//! selection from the rip's summary, the selection from the profile's file name split on '\'). Exit 0; 1 when a
//! reconcile verdict is no; 2 for an argument error, an unreadable scan.txt or header, a label that is not a rip
//! label, or a library root in the settings file that is not absolute; 3 when a slug is given and the evidence clone
//! is absent; 3 when a TMDb copy of the folder is more than six months old and cannot be fetched again (TMDB_TOKEN
//! unset, or the fetch failed; design part 8.4, K15); an engine job folder is read as it is. A level folder or OCR
//! text that is absent never changes the exit code: its section says why it was skipped.
//!
//! Phase 1 (RP14, design spec 6.4 step 11) appends two sections after `reviews` and leaves the six above, and their
//! goldens, byte-identical: `plan`, the document `lazymkv-dev plan` prints for the recording (`cmd::plan::plan_doc`
//! with the settings of `--settings FILE`, spec 14's defaults without it), and `decision`, the file phase of the rip
//! label's title: the rip verified against the scan (`verify::verify_rip`, spec 6.2 step 7), the facts read from the
//! label's files and from the audio and subtitles sections above, and `decision::decide`'s FileDecision (tracks,
//! layout, final path, the three confidences, review reasons, notes and disposition); either is skipped with its
//! reason, and neither changes the exit code or `reviews`. The command reads, then renders (K5): the readers
//! (`read_decide_inputs`) read every file of the rip label once into `DecideInputs`, holding back each read error of
//! the file phase, and the pure `decide_doc` renders the document from those inputs without a file, a `Ctx` or a
//! `Tree`. Phase 2's engine builds `DecideInputs` from what it measured and renders each title's decide.json through
//! the same function (R-B1).
//!
//! Phase 2 (design part 7.1) adds the replay flags `--tmdb-search FILE`, `--tmdb-record FILE` and `--remembered FILE`,
//! read as `lazymkv-dev plan` reads them, so that `lazymkvctl decide` over a job folder prints what the engine wrote
//! to decide.json (R-B1); `--tmdb-record` also replaces the recording's tmdb.json in the answers the decision reads
//! (`replay_answers`, S49), and `--remembered` also gives the decision the track overrides of the remembered title
//! matched to the label's title (`replay_remembered`; spec 5, phase 1's F10, the PR #6 review's V14 and RR1-14). A
//! library root in the settings file that is not absolute exits 2 before the recording is read (design part 9.5, OR13).
//!
//! Menu maps increment 3 (menu maps design 5.4) adds `--menu MAP` (a map folder or its menu-map.json, read by
//! `cmd::menu::read_map`): one last key, `menu`, the map's block for the label's title (`menu::title_block`) or why it
//! was skipped; without `--menu` the key is absent. A map `read_map` refuses exits 2 with one error line per problem;
//! a meta.json `disc_id_of` cannot read only skips the key, with the refusal's line, so the exit code and every other
//! key stay those of the run without a map. The menu-role increment (design 5.4a) also reads the off-decisions beside
//! the map (`cmd::menu::read_off`, MR-6; a file it refuses exits 2 as a refused map does) and the recording's
//! playlists (`cmd::menu::read_playlists`, MR-8, MR-13), and gives the block the title's roles (`menu::audio_roles`).
//! The roles a block that acts confirms (a commentary or an audio description with a strong tie, MR-5) reach the
//! decision, which drops such a track whatever the content rule's verdict (the owner's rulings of 2026-11-24, MA-1):
//! with a map, the `decision` key and the `menu` key are the only keys that can differ.
//!
//! Phase 3 (phase 3 design, part 6.4; ruling T32-R9) adds `--overrides FILE`, a job folder's review.json: its
//! `overrides`, the owner's answers, read strictly by `cmd::plan::replay_overrides`, reach the plan section and the
//! decision (`DecideInputs.overrides`). A file the flag names that cannot be read or that the strict reader refuses
//! exits 2 naming it; without the flag every key is what it was. Pull request 4 of phase 3 (ruling T34-R6) adds
//! `--again FILE`, a job folder's state.json: with answers that hold an identity, a season (phase 4, T43-R15) or a
//! title role, the plan section is the plan made again from the job's plan (`cmd::plan::PlanOptions.again`), and a
//! title that is not wanted is skipped with decide's sentence. Phase 4 pull request 4 (T44-R15) adds `--planned FILE`,
//! a job folder's state.json, read as plan's is (`cmd::plan::PlanOptions.planned`).
//!
//! The library folders plan (LF-R15) adds `--folder FILE`, a job folder's folder.json: the library folder that the
//! engine's look found for the film or show, so that a replay, which never reads the library, builds the same path and
//! raises the same reason (`DecideInputs.folder`). A file that `read_work_folder` refuses exits 2.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use lazymkv_core::audio::dataset::LEVELS_NOT_HERE;
use lazymkv_core::audio::levels::{parse_proxy, read_manifest};
use lazymkv_core::audio::measures::Constants;
use lazymkv_core::audio::pass::{parse_streamhash, pass_streams};
use lazymkv_core::audio::report::{folder_json, FolderJson};
use lazymkv_core::audio::rule::{results_of, AnalyseFn, Only, Plain, Rule as AudioRule, Verdict};
use lazymkv_core::decision::{decide as file_decision, same_path_reviews, wanted_of, DecisionInputs, FileDecision};
use lazymkv_core::disc::{self, Disc, StreamKind, Title};
use lazymkv_core::folders::{usable, WorkFolder, WORK_FOLDER_FORMAT};
use lazymkv_core::keep::{counted_events, Answers, FileTracks, PassesFile, TitleFacts};
use lazymkv_core::lang::Wanted;
use lazymkv_core::lookup::discdb::{match_titles, DiscDbRecord, DiscDbTitle};
use lazymkv_core::lookup::tmdb::{TmdbIdentity, TmdbRecord};
use lazymkv_core::menu::{self, AudioRole, DiscId, Identity, MenuBlock, MenuMap, OffDecisions, Playlist, RolesBlock};
use lazymkv_core::plan::movie::LibraryFacts;
use lazymkv_core::plan::{Plan, PlannedTitle};
use lazymkv_core::recording::files::{rip_label, FfprobeStreams, MkvmergeIdent, OcrSummary, Selection, SubsIndexEntry};
use lazymkv_core::recording::header::read_header;
use lazymkv_core::recording::{py_repr_str, read_json, read_text, text_mode, Encoding, Errors, PathKey, Tree};
use lazymkv_core::reconcile::{reconcile, Report, RipLog, RIP_LOG_NAMES};
use lazymkv_core::remembered::{self, AudioOverride, SubtitleOverride};
use lazymkv_core::robot::Scan;
use lazymkv_core::settings::{is_absolute_root, Settings};
use lazymkv_core::subtitle::labels::{READING, TEXT_HINT};
use lazymkv_core::subtitle::text::{subs_json, subs_run, Decision as TextDecision, Rule as TextRule, SubsJson};
use lazymkv_core::tracks::audio::{AudioFacts, MenuConfirmation};
use lazymkv_core::tracks::subtitle::{step10_runs, SubtitleFacts};
use lazymkv_core::verify::{
    by_scan_stream, failure_reviews, read_packets_file, rip_title, selected_streams, stream_of_track, subs_index,
    subs_streams, subtitle_events_of, verify_rip, PacketsFile, VerifyReport,
};

use crate::cmd::menu::{disc_id_of, read_map, read_off, read_playlists};
use crate::cmd::passes::{
    leave_out_unread, missing, read_facts, read_passes, read_sections, title_passes, PassWords,
};
use crate::cmd::plan::{
    option_text, parse_record, plan_doc, recorded_answers, replay_overrides, PlanDoc, PlanOptions, PlanSource,
    RecordedAnswers,
};
use crate::evidence::{ocr_text_dir, pathlib_split, read_scan_in, resolve_recording, Ctx, DiskTree, Recording, Refused};
use crate::pyjson::{dumps, Style};
use crate::{usage_error, Args};

/// The command's name as typed.
const NAME: &str = "decide";
/// The usage line, under the command's name: spec 3.4's synopsis with the --evidence flag every slug command takes.
const USAGE: &str = "decide (<slug> <label> | --rec DIR) [--text DIR] [--selection all|eng] [--settings FILE] \
                     [--tmdb-search FILE] [--tmdb-record FILE] [--remembered FILE] [--overrides FILE] [--again FILE] \
                     [--menu MAP] [--evidence DIR] [--sessions FILE] [--planned FILE] [--folder FILE]";
/// decide's long flags, as `run` declares them; lazymkvctl reads a relayed decide's words with them (V10's ruling).
/// `--overrides` is phase 3's (phase 3 design, part 6.4), `--again` pull request 4's (T34-R6) and `--sessions` phase
/// 4's (T42-R20), `--planned` phase 4 pull request 4's (T44-R15), `--folder` the library folders plan's (LF-R15). Def:
/// PR #14 review round 1 (V10), P3-T7. Use: T19, PR #14 review round 1 (V10), menu maps increment 3 (`--menu`), P3-T8,
/// P3-T12, P3-T16.
pub const FLAGS: [&str; 14] = [
    "--rec", "--text", "--selection", "--settings", "--tmdb-search", "--tmdb-record", "--remembered", "--overrides",
    "--again", "--evidence", "--menu", "--sessions", "--planned", "--folder",
];
/// What -h prints after the usage line.
const HELP: &str = "
One JSON document for one rip label (port spec 3.4): reconcile (the scan's streams against the rip's header, with
the title and the selection from the rip's summary), audio (the content rule over every audio-levels-20ms-*
folder of the label, or why a folder was skipped), subtitles (the text rule over the title's OCR text, or why it
was skipped), reviews (the review reasons they raise), plan (lazymkv-dev plan's document for the recording) and
decision (the file phase of the label's title: tracks, layout, final path, confidences and disposition); either of
the last two says why it was skipped when it was. With answers on what to keep in the settings, passes follows: what
became of each measuring pass, whose results are read only when it is due.

arguments:
  slug                  a recording: a folder under the evidence clone, or a recording folder's path
  label                 a rip label of the recording: a folder with an ok rip-summary.json or
                        extract-summary.json and a header.json or mkvmerge.json
  --rec DIR             the rip label folder itself, instead of slug and label (no evidence check)
  --text DIR            the OCR text: DIR/<slug>/<label>/subs-ocr/sub-<n>.ocr.jsonl, else DIR/sub-<n>.ocr.jsonl
                        (default: LAZYMKV_OCR_TEXT)
  --selection {all,eng} the rip's track selection (default: eng for the profile eng-only.mmcp.xml, else all)
  --settings FILE       spec 14's settings for the plan and decision sections and the subtitles section's event
                        threshold (sub_clear_max_bytes): a JSON file naming the keys it changes, such as movies_root
                        and tv_root (default: spec 14's defaults, which set no library root, so the decision has no
                        final path); a file it refuses skips both sections
  --tmdb-search FILE    a TMDb /search/multi answer for the disc's name, for the plan section (as plan's)
  --tmdb-record FILE    a TMDb /movie/{id} or /tv/{id} answer: replaces the recording's tmdb.json for the plan
                        section and names the decision's file
  --remembered FILE     a remembered decision for the disc's fingerprint, for the plan section and the
                        decision's track overrides (spec 5)
  --overrides FILE      a job's review.json: the owner's answers, for the plan section and the decision (phase 3
                        design, 6.4)
  --again FILE          a job's state.json: when the answers give an identity, a season or a title role, the plan
                        section is made again from its plan, and every ripped title keeps its key (phase 3 design,
                        6.5)
  --menu MAP            a menu map, its folder or its menu-map.json: adds the menu key, and a commentary or
                        audio description it confirms is dropped (docs/menu-maps/format.md)
  --sessions FILE       a job's sessions.json: the season sessions the plan section is made with (as plan's)
  --planned FILE        a job's state.json: the plan section follows that plan's record of the kind's TMDb
                        match: planned with a lookup pending, no match is read and the plan says so; planned with a
                        match that fit, the match is read whatever is pending now; neither, no match is read (as
                        plan's; phase 4 design, part 10)
  --folder FILE         a job's folder.json: the folder of the library that the film or show goes into, or the
                        question about it (default: a folder with lazymkv's own name)
  --evidence DIR        the evidence clone (default: LAZYMKV_EVIDENCE, else corpus/owner)

exit status: 0; 1 when a reconcile verdict is no; 2 for an argument error, an unreadable scan.txt, header.json or
mkvmerge.json, a label that is not a rip label, a review file or a folder file that cannot be read or is refused, a
menu map that cannot be read or does not pass the format's rules, a menu-off.tsv beside it that cannot be read or
parsed, or a library root in the settings file that is not absolute (a map never changes the exit code otherwise:
with a meta.json that cannot be read the menu key says so and decide exits as without a map); 3 when the evidence
clone is not there; 3 when a TMDb copy of the folder is more than six months old and cannot be fetched again
(TMDB_TOKEN unset, or the fetch failed; design part 8.4, K15); an engine job folder is read as it is. A sessions file
that is
missing, of another format or holds anything but sessions changes no exit code: the plan section is skipped, naming
the file.
";
/// The level folders of a label: the folders the tuning harness measures. Py: audio_dataset.find_folders' glob.
const LEVEL_FOLDERS: &str = "audio-levels-20ms-*";
/// The review reasons decide raises (design spec 8.6, 8.7 and 8.8).
const AUDIO_REFERENCE_UNCLEAR: &str = "audio_reference_unclear";
const COMMENTARY_DETECTED: &str = "commentary_detected";
const SUBTITLE_AMBIGUOUS: &str = "subtitle_ambiguous";
/// What a subtitle outcome that carries a review holds: spec87's "(review)", before_yes's "(review: ...)".
const REVIEW_MARK: &str = "(review";
/// The scan's sentence for a title it does not list (core::reconcile's), also used for a negative summary title.
const NO_SUCH_TITLE: &str = "the scan lists no title ";
/// Before the plan section's reason when the decision is skipped because the plan was (RP14).
pub(crate) const NO_PLAN: &str = "no plan: ";
/// The decision section while decide_doc builds the document; decide_doc replaces it before it returns.
const UNDECIDED: &str = "not decided yet";

/// decide's JSON document (spec 3.4). Field order is the output's key order.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DecideDoc {
    pub slug: String,
    pub label: String,
    pub reconcile: Report,
    /// One entry per level folder of the label, in PathKey order.
    pub audio: Vec<AudioEntry>,
    pub subtitles: SubtitleEntry,
    /// Sorted and unique: see audio_reviews and subtitle_reviews. The plan and decision sections add none here: their
    /// review reasons are in their own documents (RP14).
    pub reviews: Vec<String>,
    /// `lazymkv-dev plan`'s document for the recording, or why it was skipped (RP14).
    pub plan: PlanEntry,
    /// The file phase of the label's title, or why it was skipped (RP14, spec 6.4 step 11).
    pub decision: DecisionEntry,
    /// The menu map of `--menu` for the label's title, or why it was skipped (menu maps design 5.4, 5.4a): after the
    /// keys of phase 1 and absent without a map (RP14's append-only precedent). Its confirmed roles change the
    /// `decision` key only; every other key is the same with a map or without one. The engine sets it when the job's
    /// folder has a map (`file_phase::job_menu`), so in decide.json it sits before `EngineDecideDoc`'s two keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menu: Option<MenuEntry>,
    /// What became of the measuring passes (the what-to-keep design, part 10.3): the last key, absent in the rules from
    /// before the choices. In decide.json it sits before `EngineDecideDoc`'s two keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passes: Option<PassWords>,
}

/// A level folder's results (the same document as its audio-<folder>.json golden), or why it was skipped (the
/// refusal message, or the Python's "its level files are not here ..." line).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum AudioEntry {
    Results(FolderJson),
    Skipped { folder: String, skipped: String },
}

/// The title's subtitle outcome (the same document as its subs.json golden), or why it was skipped.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum SubtitleEntry {
    Results(SubsJson),
    Skipped { skipped: String },
}

/// The plan section (RP14): the document `lazymkv-dev plan` prints for the recording (`cmd::plan::plan_doc` with
/// decide's settings file, spec 14's defaults without one), or why it was skipped (plan_doc's refusal line, such as a
/// lookup file that exists and does not parse, or a settings file it refuses). A section that can be skipped, as
/// AudioEntry and SubtitleEntry are.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum PlanEntry {
    Results(PlanDoc),
    Skipped { skipped: String },
}

/// The decision section (RP14, spec 6.4 step 11): the file phase of the rip label's title, or why it was skipped (the
/// plan was skipped, the plan does not include the title, an input of the file phase cannot be read, or
/// `decision::decide` refused).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum DecisionEntry {
    Results(DecisionDoc),
    Skipped { skipped: String },
}

/// The menu section (menu maps design 5.3, 5.4): `menu::title_block` of the map for the label's title, or why it was
/// skipped (`<path>: <problem>` for a meta.json that cannot be read, `the map is for another disc: <Identity::text()>`,
/// the scan's typing error, or `the scan lists no title <n>`). Its `roles` are the ones the decision reads
/// (`title_menu`): what the block confirms changes the `decision` key and nothing else (design 5.4a).
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
pub enum MenuEntry {
    Results(MenuBlock),
    Skipped { skipped: String },
}

/// The map of `--menu` with the recording's disc ID (`cmd::menu::disc_id_of`, M3-6), the off-decisions beside the map
/// and the recording's playlists, as `decide_doc` renders it and the decision reads it (design 5.4a). `disc_id` is Err
/// with the refusal's line when the recording's meta.json cannot be read: the menu key is then skipped with that line,
/// and decide runs and exits as it does without a map.
#[derive(Clone, Debug)]
pub struct MenuInput {
    pub map: MenuMap,
    pub disc_id: Result<DiscId, String>,
    /// `cmd::menu::read_off` of the map (MR-6); no decision when the file is absent.
    pub off: OffDecisions,
    /// `cmd::menu::read_playlists` of `playlist_names` (MR-8, MR-13), keyed by name without `.mpls`.
    pub playlists: BTreeMap<String, Result<Playlist, String>>,
}

/// The file phase for one rip label (RP14, spec 6.4 step 11): the verify report that maps the file onto the scan (spec
/// 6.2 step 7), which scan streams each fact covered, and the FileDecision of `decision::decide`.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DecisionDoc {
    /// The planned title's key (spec 5), `PlannedTitle.key`.
    pub title_key: String,
    /// `verify::verify_rip` of the label's header against the scan's title, with the rip log.
    pub verify: VerifyReport,
    pub facts: FactsSummary,
    pub decision: FileDecision,
}

/// Which scan streams each fact of the file phase covered, each list sorted.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FactsSummary {
    /// Streams with a packet MD5 from a level folder's manifest.txt or audio-proxy.json (6.4 step 10a, D13).
    pub md5_streams: Vec<u32>,
    /// Audio streams with an ffprobe profile from ffprobe-streams.json (6.4 step 9).
    pub profile_streams: Vec<u32>,
    /// Subtitle streams with event start times from subs/ (6.4 step 10, 8.7 "Events").
    pub event_streams: Vec<u32>,
    /// Streams with a content-rule verdict from the audio section (8.6 "Content", RP7).
    pub verdict_streams: Vec<u32>,
    /// The stream those verdicts were measured against (the level folder's `main=`).
    pub verdict_reference: Option<u32>,
    /// Streams with a text-rule decision from the subtitles section that the decision used (8.7 "Text"): empty where 6.4
    /// step 10 does not run (`tracks::subtitle::step10_runs`: fewer than two English or no-language subtitle streams in
    /// the file), since `decide_subtitles` then leaves the text out, and empty when the title has a stream step 10 did not
    /// read (design part 10.8).
    pub text_streams: Vec<u32>,
    /// Selected streams MakeMKV removed from the file (`MSG:4047`, 6.2 step 7).
    pub removed: Vec<u32>,
    /// Streams a menu map confirms as a commentary or an audio description, the ones `AudioFacts.menu` holds (design
    /// 5.4a, MR-5): empty, and not written, without a map or when the map's roles may not act.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub menu_streams: Vec<u32>,
}

/// Review reasons of one folder, sorted and unique: "audio_reference_unclear" for a reference-unclear verdict (the
/// veto's and the reverse run's, MEANING), "commentary_detected" for commentary and commentary-cross-language
/// (MEANING's "flagged for review"); notes (possible_commentary, possible_audio_description) are not review
/// reasons, and nor are duplicate, keep and not-judged.
pub fn audio_reviews(folder: &FolderJson) -> Vec<&'static str> {
    let mut out = BTreeSet::new();
    for candidate in &folder.candidates {
        match candidate.verdict {
            Verdict::ReferenceUnclear => {
                out.insert(AUDIO_REFERENCE_UNCLEAR);
            }
            Verdict::Commentary | Verdict::CommentaryCrossLanguage => {
                out.insert(COMMENTARY_DETECTED);
            }
            _ => {}
        }
    }
    out.into_iter().collect()
}

/// "subtitle_ambiguous" when a decision has a review or a before_yes outcome holds "(review".
pub fn subtitle_reviews(subs: &SubsJson) -> Vec<&'static str> {
    let raised = subs.streams.iter().any(|stream| {
        stream.decide.as_ref().map_or(false, |decision| decision.review.is_some())
            || stream.before_yes.as_deref().map_or(false, |outcome| outcome.contains(REVIEW_MARK))
    });
    if raised {
        vec![SUBTITLE_AMBIGUOUS]
    } else {
        Vec::new()
    }
}

/// The rip's MakeMKV log as decide reads it (the first of `RIP_LOG_NAMES` beside the header, UTF-8 with
/// invalid bytes replaced, `text_mode` applied) and its path as printed. K5. Def: T19. Use: T19, T24.
#[derive(Clone, Debug)]
pub struct RipLogText {
    pub shown: String,
    pub text: String,
}

/// The file-phase reads of one rip label, each with its error held back, so the renderer surfaces only the
/// errors phase 1's decision_doc surfaced and in its order (K5, design part 5.7 step 3). Def: T19. Use: T19, T24.
#[derive(Clone, Debug)]
pub struct FileFacts {
    /// (file track, trimmed digest) in `read_level_md5`'s order: per audio-levels-20ms-* folder in PathKey order,
    /// each manifest.txt `main=` then `cand=` line's (`main`/`cand` value parsed as i64, `md5`), then each
    /// audio-proxy.json track's (`source_stream` as i64, `source.md5`); a level folder without audio-proxy.json also
    /// gives its own streamhash.txt's pairs after its manifest's, and, without any level folder pair, the bare
    /// `<label>/streamhash.txt` gives them, each mapped through ffprobe-streams.json's audio streams (design parts 5.10,
    /// 7.5). Err: the manifest read error, or "<audio-proxy.json shown>: <parse error>".
    pub level_md5: Result<Vec<(Option<i64>, Option<String>)>, String>,
    /// <label>/ffprobe-streams.json; None when absent; Err "<shown>: <serde error>".
    pub probes: Result<Option<FfprobeStreams>, String>,
    /// <label>/subs/index.json through `verify::subs_index`; None when it is not a file.
    pub subs_index: Result<Option<Vec<SubsIndexEntry>>, String>,
    /// `verify::read_packets_file` for every index entry's `n`, mapped or not; empty without an index.
    pub packets: BTreeMap<i64, PacketsFile>,
    /// The streams step 10 did not read, from <label>/subs-ocr/summary.json (`OcrSummary::unread`, design part 10.8):
    /// Ok(empty) when the file is absent; Err "<shown>: <serde error>" when it does not parse. Def: T5-2. Use: T5-2,
    /// T5-15.
    pub unread: Result<Vec<(i64, String)>, String>,
}

/// Everything `decide_doc` renders for one rip label (K5, R-B1, design part 5.7 step 3). `read_decide_inputs`
/// builds it from a recording folder; the engine builds it from what it measured (Task 24). Def: T19.
/// Use: T19, T20, T24, T25.
#[derive(Clone, Debug)]
pub struct DecideInputs {
    /// `rec.slug`, or the job ID.
    pub slug: String,
    /// The rip label, or the title key.
    pub label: String,
    /// `RipLabel.title` as read.
    pub title: i64,
    /// `--selection`, else `RipLabel.selection`.
    pub selection: Selection,
    /// <slug>/scan.txt, read as UTF-8 with invalid bytes replaced.
    pub scan: Scan,
    /// <label>/header.json, else <label>/mkvmerge.json.
    pub ident: MkvmergeIdent,
    pub rip_log: Option<RipLogText>,
    pub reconcile: Report,
    pub audio: Vec<AudioEntry>,
    pub subtitles: SubtitleEntry,
    pub plan: PlanEntry,
    /// `replay_answers(ctx, rec, options)`: the recording's answers with `--tmdb-record`'s record in place of
    /// tmdb.json's (S49), the refusal's line held back as the Err. The engine fills it the same way (R-B1).
    pub answers: Result<RecordedAnswers, String>,
    /// The remembered decision of `--remembered`, parsed by `replay_remembered`; the engine fills it the same way from
    /// the job's remembered.json (R-B1, spec 5, F10). `decision_section` gives the decision the track overrides of the
    /// remembered title matched to the label's title (the PR #6 review's V14, RR1-14).
    pub remembered: Option<remembered::Remembered>,
    pub file: FileFacts,
    /// The readers' are `LibraryFacts::default()`.
    pub library: LibraryFacts,
    /// The owner's answers: `replay_overrides` of `--overrides` in the readers, of the job's review.json in the engine
    /// (phase 3 design, part 6.4); None without them.
    pub overrides: Option<remembered::Overrides>,
    /// The map of `--menu` with the recording's disc ID, its off-decisions and the recording's playlists (menu maps
    /// design 5.4, 5.4a): `read_decide_inputs` and the engine give None and `run` fills it, so R-B1 keeps one renderer
    /// and the engine's documents stay as they are.
    pub menu: Option<MenuInput>,
    /// `passes::read_passes` of the label: which passes the title needed when it was measured. None in a recording.
    pub measured: Result<Option<PassesFile>, String>,
    /// `passes::title_passes` for `plan`: which it needs now (KP4-R7). None in the rules from before the choices, and
    /// for a title that is not decided. `passes::read_sections` fills it, then `audio` and `subtitles` by it.
    pub now: Option<PassesFile>,
    /// The library folder of the film or show (LF-R15): `run` fills it from `--folder` and the engine from its look at
    /// the library; the readers give None.
    pub folder: Option<WorkFolder>,
}

/// `<title key>/decide.json` as the engine writes it (design part 7.1): decide's document, then the audio content
/// rule's version and lazymkv's version as its last two keys. Def: T19. Use: T24, T29.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct EngineDecideDoc {
    #[serde(flatten)]
    pub doc: DecideDoc,
    /// `audio::rule::RULE_VERSION`.
    pub audio_rule_version: u32,
    /// lazymkv's package version.
    pub lazymkv_version: String,
}

/// decide's readers (spec 3.4, RP14, K5). They read the rip label, the scan, the header and the rip log, and run
/// reconcile; each failure is Refused { code: 2 }. Then come the audio and subtitle sections, `plan_doc` with
/// `options` (its refusal held as `PlanEntry::Skipped`), the recorded answers, and the file facts. The rip label
/// (rip_label, which also refuses a folder named golden) gives the title and the selection; `selection` overrides the
/// profile's, and a negative title is one the scan lacks. scan.txt, the header and the rip log are read as
/// compare_tracks.main reads them. `text` is taken against ctx.cwd when relative, and so are the files of `options`.
/// The library roots of `options.settings` are checked first, before the rip label (`check_library_roots`, design part
/// 9.5, OR13), `answers` are `replay_answers`: the recording's, with `--tmdb-record`'s record in place of tmdb.json's,
/// `remembered` is `replay_remembered`: `--remembered`'s decision, and `overrides` is `replay_overrides`: the owner's
/// answers of `--overrides` (phase 3 design, part 6.4), whose refusal is the readers' (exit 2, naming the file), checked
/// after the library roots. The subtitles section counts events at the plan
/// section's `settings.sub_clear_max_bytes`, spec 14's 64 without `--settings` or when the plan is skipped (T5-R59 as
/// amended at the review of pull request 16). Both sections read what is due (`passes::read_sections`). Def: T19. Use:
/// T19, T20, T25, T27.
pub fn read_decide_inputs(
    ctx: &Ctx,
    rec: &Recording,
    label: &str,
    text: Option<&Path>,
    selection: Option<Selection>,
    options: &PlanOptions,
) -> Result<DecideInputs, Refused> {
    let mut inputs = read_without_sections(ctx, rec, label, selection, options)?;
    let text = text.map(|dir| ctx.cwd.join(dir));
    // T5-R59 as amended: the event threshold of decide's settings (the job's in the relayed form), so the text rule's
    // events and the worker's records agree; spec 14's 64 without --settings or when the plan section is skipped.
    let clear_max = match &inputs.plan {
        PlanEntry::Results(found) => found.settings.sub_clear_max_bytes,
        PlanEntry::Skipped { .. } => TextRule::default().CLEAR_MAX_BYTES,
    };
    read_sections(&mut inputs, rec, text.as_deref(), clear_max);
    Ok(inputs)
}

/// `read_decide_inputs` without what `passes::read_sections` fills, for a caller that puts another plan in the place of
/// the one read here first.
pub fn read_without_sections(
    ctx: &Ctx,
    rec: &Recording,
    label: &str,
    selection: Option<Selection>,
    options: &PlanOptions,
) -> Result<DecideInputs, Refused> {
    let refused = |line: String| Refused { code: 2, line };
    check_library_roots(ctx, options)?;
    let overrides = replay_overrides(ctx, options)?;
    let tree: &dyn Tree = &rec.tree;
    let rip = rip_label(tree, &rec.dir, label).map_err(refused)?;
    let label_dir = rec.dir.join(label);
    let selection = selection.unwrap_or(rip.selection);
    let title = u32::try_from(rip.title).map_err(|_| refused(format!("{}{}", NO_SUCH_TITLE, rip.title)))?;
    let scan = read_scan_in(tree, &rec.dir.join("scan.txt"), Encoding::Utf8, Errors::Replace).map_err(refused)?;
    let ident = read_header(tree, &label_dir).map_err(refused)?;
    let rip_log = read_rip_log(tree, &label_dir)
        .map_err(refused)?
        .map(|(path, text)| RipLogText { shown: tree.display(&path), text });
    let log = rip_log.as_ref().map(|log| RipLog { shown: log.shown.clone(), text: log.text.as_str() });
    let report = reconcile(&scan, title, &ident, selection, log).map_err(refused)?;
    let plan = match plan_doc(ctx, &PlanSource::Recording(rec), options) {
        Ok(found) => PlanEntry::Results(found),
        Err(refused) => PlanEntry::Skipped { skipped: refused.line },
    };
    let answers = replay_answers(ctx, rec, options);
    let remembered = replay_remembered(ctx, options);
    let (index, packets) = read_subs(tree, &label_dir);
    let file = FileFacts {
        level_md5: read_level_md5(tree, &label_dir),
        probes: read_probes(tree, &label_dir),
        subs_index: index,
        packets,
        unread: read_unread(tree, &label_dir),
    };
    Ok(DecideInputs {
        slug: rec.slug.clone(),
        label: label.to_string(),
        title: rip.title,
        selection,
        scan,
        ident,
        rip_log,
        reconcile: report,
        audio: Vec::new(),
        subtitles: no_text_entry(),
        plan,
        answers,
        remembered,
        file,
        library: LibraryFacts::default(),
        overrides,
        menu: None,
        measured: read_passes(tree, &label_dir),
        now: None,
        folder: None,
    })
}

/// decide's inputs for the replay of a problem report (PU-11, PR-R9): `read_decide_inputs` over the opened report, with
/// `Selection::All` as the engine decides, and with the `audio` and `subtitles` parts of `recorded`, the title's own
/// decide.json, in the place of the sections: a report has neither the sound's levels nor the subtitles' text. So
/// `decide_doc` over them proves the rules and not the measuring. Of the two parts only the results of the passes that
/// are due now are read (`passes::leave_out_unread`), as they are of a title's files. A part that does not read is
/// Refused { code: 2, line: "<label>/decide.json: /<part>: <error>" }.
pub fn recorded_decide_inputs(
    ctx: &Ctx,
    rec: &Recording,
    label: &str,
    recorded: &serde_json::Value,
    options: &PlanOptions,
) -> Result<DecideInputs, Refused> {
    let refused = |name: &str, error: serde_json::Error| Refused {
        code: 2,
        line: format!("{label}/decide.json: /{name}: {error}"),
    };
    let part = |name: &str| recorded[name].clone();
    let audio = serde_json::from_value(part("audio")).map_err(|error| refused("audio", error))?;
    let subtitles = serde_json::from_value(part("subtitles")).map_err(|error| refused("subtitles", error))?;
    let inputs = read_without_sections(ctx, rec, label, Some(Selection::All), options)?;
    // As in `read_sections`: an Err stops the decision too.
    let now = title_passes(&inputs).unwrap_or_default();
    let mut inputs = DecideInputs { audio, subtitles, now, ..inputs };
    if let Some(now) = inputs.now.clone() {
        leave_out_unread(&mut inputs, &now);
    }
    Ok(inputs)
}

/// The answers decide's decision reads (S49): `recorded_answers(rec)`, its Refused.line held back as the Err, with
/// `recorded` replaced by `--tmdb-record`'s record when `options.tmdb_record` is Some and both `option_text` and
/// `parse_record` succeed. read_decide_inputs and the engine (Task 24) both fill `DecideInputs.answers` with it, so
/// the two documents of R-B1 read the answers one way. A record file that cannot be read or parsed leaves the answers
/// as read: `plan_doc` refuses that file, so the plan and the decision are skipped. Design part 7.1, ruling S49.
/// Def: T20. Use: T20, T24.
pub fn replay_answers(ctx: &Ctx, rec: &Recording, options: &PlanOptions) -> Result<RecordedAnswers, String> {
    let mut answers = recorded_answers(rec).map_err(|refused| refused.line)?;
    if let Some(path) = &options.tmdb_record {
        let record = option_text(ctx, path).ok().and_then(|(shown, text)| parse_record(&text, &shown).ok());
        if record.is_some() {
            answers.recorded = record;
        }
    }
    Ok(answers)
}

/// The remembered decision decide's decision reads (spec 5, phase 1's F10; the PR #6 review's V14, RR1-14):
/// `options.remembered` read with `option_text` and parsed as `Remembered`, as `plan_doc` reads it. None without the
/// flag, and when the file cannot be read or parsed: `plan_doc` then refuses that file, so the plan and the decision
/// are skipped (S49's reasoning in `replay_answers`). A file that remembers another disc is given back: `plan_doc`
/// refuses it too. read_decide_inputs and the engine both fill `DecideInputs.remembered` with it, the engine with the
/// job's own remembered.json, the copy its plan applied, never the data folder's file, so the two documents of R-B1
/// read one file one way. Def: PR #6 review (V14). Use: T20, T24.
pub fn replay_remembered(ctx: &Ctx, options: &PlanOptions) -> Option<remembered::Remembered> {
    let path = options.remembered.as_ref()?;
    let (_, text) = option_text(ctx, path).ok()?;
    serde_json::from_str(&text).ok()
}

/// Design part 9.5 (OR13): a library root of `options.settings` that is not absolute is an argument error, exit 2, so
/// `lazymkvctl` and the engine's replay meet the rule `plan` prints as a problem. The file is read with `option_text`;
/// when that read or `Settings::from_json` fails, nothing is refused here, and `plan_doc` refuses the file. The first of
/// `movies_root` and `tv_root` (spec 14's key order, which `validate` keeps) that is set and not `is_absolute_root` is
/// refused with `<file>: <key>: <problem>`, the problem being the first `SettingsProblem` of that key.
fn check_library_roots(ctx: &Ctx, options: &PlanOptions) -> Result<(), Refused> {
    let Some(path) = &options.settings else {
        return Ok(());
    };
    let Ok((shown, text)) = option_text(ctx, path) else {
        return Ok(());
    };
    let Ok((settings, problems)) = Settings::from_json(&text) else {
        return Ok(());
    };
    for (key, root) in [("movies_root", &settings.movies_root), ("tv_root", &settings.tv_root)] {
        let Some(root) = root.as_deref().filter(|root| !is_absolute_root(root)) else {
            continue;
        };
        let problem = problems.iter().find(|problem| problem.key == key).map_or_else(
            || format!("{key} {root} is not an absolute path"),
            |problem| problem.problem.clone(),
        );
        return Err(Refused { code: 2, line: format!("{shown}: {key}: {problem}") });
    }
    Ok(())
}

/// decide's pure renderer (K5, R-B1). It reads no file and takes no Ctx or Tree. The reviews come from `inputs.audio`
/// and `inputs.subtitles`. The decision is the private `decision_section` when the plan is in `Results`, else
/// "no plan: <reason>". The menu section is `menu_section` of `inputs.menu`, None without a map, rendered last; the
/// decision reads the same map's confirmed roles (`title_menu`, design 5.4a). `passes` is `PassWords::of` the inputs.
/// Def: T19. Use: T19, T24, T25, T29.
pub fn decide_doc(inputs: &DecideInputs) -> DecideDoc {
    let mut doc = undecided(inputs);
    let decision = match &doc.plan {
        PlanEntry::Results(found) => match decision_section(inputs, found, &doc) {
            Ok(decided) => DecisionEntry::Results(decided),
            Err(why) => DecisionEntry::Skipped { skipped: why },
        },
        PlanEntry::Skipped { skipped } => DecisionEntry::Skipped { skipped: format!("{}{}", NO_PLAN, skipped) },
    };
    doc.decision = decision;
    doc.menu = inputs.menu.as_ref().map(|given| menu_section(given, inputs));
    doc.passes = PassWords::of(inputs);
    doc
}

/// The document of `inputs` before its title is decided: the decision reads the sections from it.
pub(crate) fn undecided(inputs: &DecideInputs) -> DecideDoc {
    let mut reviews: BTreeSet<&'static str> = BTreeSet::new();
    for entry in &inputs.audio {
        if let AudioEntry::Results(folder) = entry {
            reviews.extend(audio_reviews(folder));
        }
    }
    if let SubtitleEntry::Results(subs) = &inputs.subtitles {
        reviews.extend(subtitle_reviews(subs));
    }
    DecideDoc {
        slug: inputs.slug.clone(),
        label: inputs.label.clone(),
        reconcile: inputs.reconcile.clone(),
        audio: inputs.audio.clone(),
        subtitles: inputs.subtitles.clone(),
        reviews: reviews.into_iter().map(str::to_string).collect(),
        plan: inputs.plan.clone(),
        decision: DecisionEntry::Skipped { skipped: UNDECIDED.to_string() },
        menu: None,
        passes: None,
    }
}

/// The menu section of one rip label (menu maps design 5.3, 5.4, 5.4a): `title_menu`'s block with its roles, or
/// Skipped with `title_menu`'s reason.
fn menu_section(given: &MenuInput, inputs: &DecideInputs) -> MenuEntry {
    match title_menu(given, inputs) {
        Ok((mut block, roles)) => {
            block.roles = Some(roles);
            MenuEntry::Results(block)
        }
        Err(skipped) => MenuEntry::Skipped { skipped },
    }
}

/// The map's reading of the label's title (menu maps design 5.3, 5.4, 5.4a, M3-6): the one function both the menu
/// section and the decision read, so the block shown and the decision cannot disagree. Err with the refusal's line
/// (`<path>: <problem>`) when the recording's meta.json cannot be read; `the map is for another disc:
/// <Identity::text()>` when the map's `disc_id_sha1` differs from the recording's disc ID; `disc::disc`'s sentence
/// when the scan cannot be typed, or `the scan lists no title <n>` for `inputs.title`. Else `menu::title_block` of
/// the scan's title, with an identity that matches or was not checked, and its roles (`menu::audio_roles` over the
/// map's off-decisions and the recording's playlists, `RolesReport::block`): they act only when the identity matches
/// (MR-5) and the title's own playlist was read (MR-8). The block's `other_playlists` still counts a twin playlist's
/// choices, and `roles` holds them translated (MR-15).
fn title_menu(given: &MenuInput, inputs: &DecideInputs) -> Result<(MenuBlock, RolesBlock), String> {
    let disc_id = given.disc_id.as_ref().map_err(Clone::clone)?;
    let identity = menu::identity(&given.map, disc_id);
    if let Identity::Differs { .. } = identity {
        return Err(format!("the map is for another disc: {}", identity.text()));
    }
    let typed = disc::disc(&inputs.scan)?;
    let number = u32::try_from(inputs.title).map_err(|_| format!("{}{}", NO_SUCH_TITLE, inputs.title))?;
    let title = typed.title(number)?;
    let block = menu::title_block(&given.map, &typed, title, &identity);
    let roles = menu::audio_roles(&given.map, &given.off, title, &given.playlists).block(&identity);
    Ok((block, roles))
}

/// The playlists `run` reads for `--menu` (MR-8, MR-13): the label's title's own (its scan source file without
/// `.mpls`, when the scan can be typed and lists the title) and the playlist of Play's effect and of every audio
/// choice's effect, as the map spells them. Nothing else: `menu::audio_roles` reads the title's playlist and the
/// twins an audio choice names.
fn playlist_names(map: &MenuMap, inputs: &DecideInputs) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let typed = disc::disc(&inputs.scan).ok();
    let title = typed.as_ref().zip(u32::try_from(inputs.title).ok()).and_then(|(typed, n)| typed.title(n).ok());
    if let Some(file) = title.and_then(|title| title.source_file.as_deref()) {
        names.insert(menu::playlist_of(file));
    }
    let audio = map.choices.iter().filter(|choice| choice.kind == menu::Kind::Audio);
    let effects = map.play.effect.iter().chain(audio.filter_map(|choice| choice.effect.as_ref()));
    names.extend(effects.map(|effect| effect.playlist.clone()));
    names
}

/// The map `given` names and the off-decisions beside it (`read_map`, then `read_off`, MR-6): the refusal of either
/// as those give it (exit 2, one line per problem). Public so the other commands read the pair the same way.
pub fn read_menu_pair(ctx: &Ctx, given: &str) -> Result<(MenuMap, OffDecisions), Refused> {
    let (_, map) = read_map(ctx, given)?;
    Ok((map, read_off(ctx, given)?))
}

/// `--menu`'s input for the recording `run` read (design 5.4a): the map and its off-decisions, the recording's disc ID
/// (a meta.json `disc_id_of` cannot read is held back as its refusal's line, M3-6) and the playlists `playlist_names`
/// names, read from the recording's tree (`read_playlists`, which reads only five-digit names, MR-13). Public so
/// the other commands that read a menu map build the same input.
pub fn menu_input(rec: &Recording, map: MenuMap, off: OffDecisions, inputs: &DecideInputs) -> MenuInput {
    let playlists = read_playlists(rec, &playlist_names(&map, inputs));
    MenuInput { disc_id: disc_id_of(rec).map_err(|refused| refused.line), map, off, playlists }
}

/// `--folder FILE` (LF-R15): a job folder's folder.json, which the engine reads and hands on through the same function.
/// Refused as `<file>: <sentence>` when it cannot be read, is of another format or is no `WorkFolder`, and when it
/// names a folder that is never filed into (`folders::usable`), so no name in it leads out of the library.
pub fn read_work_folder(ctx: &Ctx, path: &Path) -> Result<WorkFolder, Refused> {
    let (shown, text) = option_text(ctx, path)?;
    let refused = |why: String| Refused { code: 2, line: format!("{shown}: {why}") };
    let folder: WorkFolder = serde_json::from_str(&text).map_err(|error| refused(error.to_string()))?;
    if folder.format != WORK_FOLDER_FORMAT {
        return Err(refused(format!("the format is \"{}\", not \"{WORK_FOLDER_FORMAT}\"", folder.format)));
    }
    folder.using.iter().chain(folder.seasons.values()).try_for_each(|name| usable(name)).map_err(refused)?;
    Ok(folder)
}

/// Every audio-levels-20ms-* folder of the label in PathKey order, as audio_dataset.measure reads them: a folder
/// without manifest.txt but with streams.json is skipped with the "level files are not here" line; any other goes
/// through `results` with the default rule and constants and no cache (Plain: every measure is computed), and its
/// refusal or read error is its skip reason. With `only`, the rule is given only what was asked for (`results_of`,
/// KP4-R6). Now pub for the engine's decision inputs (design part 5.7 step 11.3). Def: T19, T5-17. Use: T19, T5-17,
/// `passes::read_sections`.
pub fn audio_section(rec: &Recording, label: &str, only: Option<&Only>) -> Vec<AudioEntry> {
    audio_section_by(rec, label, only, &mut Plain { consts: &Constants::default() })
}

/// `audio_section` with `analyse_fn` in place of `Plain`, for the proof of the skipped passes, which asks for the same
/// measures many times.
pub(crate) fn audio_section_by(
    rec: &Recording,
    label: &str,
    only: Option<&Only>,
    analyse_fn: &mut dyn AnalyseFn,
) -> Vec<AudioEntry> {
    let tree: &dyn Tree = &rec.tree;
    let rule = AudioRule::default();
    let consts = Constants::default();
    let mut out = Vec::new();
    for folder in level_folders(rec, label) {
        let name = folder.name().to_string();
        if !tree.is_file(&folder.join("manifest.txt")) && tree.is_file(&folder.join("streams.json")) {
            let skipped = format!("{}/{}/{}: {}", rec.slug, label, name, LEVELS_NOT_HERE);
            out.push(AudioEntry::Skipped { folder: name, skipped });
            continue;
        }
        match results_of(tree, &folder, &rule, &consts, analyse_fn, only) {
            Ok(res) => out.push(AudioEntry::Results(folder_json(&res, &name, &rule))),
            Err(why) => out.push(AudioEntry::Skipped { folder: name, skipped: why }),
        }
    }
    out
}

/// The level folders of the label in PathKey order.
pub(crate) fn level_folders(rec: &Recording, label: &str) -> Vec<PathKey> {
    let tree: &dyn Tree = &rec.tree;
    tree.glob(&rec.dir.join(label), LEVEL_FOLDERS).into_iter().filter(|folder| tree.is_dir(folder)).collect()
}

/// Where the OCR text of <slug>/<label> is, and the reading's name: <text>/<slug>/<label>/subs-ocr/ when it is a
/// folder (the goldens' layout), else <text> itself when it is one (subtitle_text.py's --text, the folder holding
/// sub-<n>.ocr.jsonl), named by its last component. None when neither is a folder.
fn reading_folder(text: &Path, slug: &str, label: &str) -> Option<(PathBuf, String)> {
    let nested = text.join(slug).join(label).join(READING);
    if nested.is_dir() {
        return Some((nested, READING.to_string()));
    }
    if text.is_dir() {
        let name = text.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        return Some((text.to_path_buf(), name));
    }
    None
}

/// The title's subtitle outcome: subs_run over the label folder with the OCR text reading_folder finds, as SubsJson
/// when it exits 0; otherwise skipped with subtitle_text.py's stderr lines joined by "; " (no subs/index.json, no
/// sub-<n>.ocr.jsonl for any stream, or an English or no-language bitmap stream without one). Skipped too without
/// `text`, or when no folder holds the text. The streams `<label>/subs-ocr/summary.json` marks unread are passed to
/// `subs_run`, which then refuses the title with one line per stream (design part 10.8, T5-R51); a summary.json that
/// does not parse skips the section with its error. `clear_max` is the event threshold (T5-R59): `read_decide_inputs`
/// passes the `sub_clear_max_bytes` of decide's settings (64 without `--settings` or when the plan section is skipped;
/// the job's own in the relayed `decide --job --title`), the engine the job's `sub_clear_max_bytes`, the value its
/// worker and `check_events` took. (now pub, with clear_max) Def: T19, T5-15. Use: T19, T5-15.
pub fn subtitle_section(rec: &Recording, label: &str, text: Option<&Path>, clear_max: i64) -> SubtitleEntry {
    let text = match text {
        Some(text) => text,
        None => return no_text_entry(),
    };
    let (dir, reading) = match reading_folder(text, &rec.slug, label) {
        Some(found) => found,
        None => return SubtitleEntry::Skipped { skipped: format!("no OCR text: {} {}", text.display(), TEXT_HINT) },
    };
    let shown = dir.display().to_string();
    let text_tree = match DiskTree::open(&dir, &shown) {
        Ok(tree) => tree,
        Err(error) => return SubtitleEntry::Skipped { skipped: format!("{}: {}", shown, error) },
    };
    let unread = match read_unread(&rec.tree, &rec.dir.join(label)) {
        Ok(unread) => unread,
        Err(error) => return SubtitleEntry::Skipped { skipped: error },
    };
    let rule = TextRule::default();
    let root = PathKey::root();
    let outcome = subs_run(&rec.tree, &rec.dir.join(label), &text_tree, &root, None, clear_max, &rule, &unread);
    if outcome.exit_code == 0 {
        SubtitleEntry::Results(subs_json(&outcome, &reading, &text_tree, &root))
    } else {
        SubtitleEntry::Skipped { skipped: outcome.stderr.join("; ") }
    }
}

/// The subtitles section of a run with no OCR text: Skipped "no OCR text {TEXT_HINT}". The engine uses it in PR 2
/// (design part 5.7, S33). Def: T19. Use: T19, T24.
pub fn no_text_entry() -> SubtitleEntry {
    SubtitleEntry::Skipped { skipped: format!("no OCR text {}", TEXT_HINT) }
}

/// `--rec DIR`: the rip label folder, as subtitle_text.py's --rec. Its parent is the recording, named as a path (so
/// no evidence check, spec 3.4), and its last component the label, both as pathlib splits the path as given
/// (`pathlib_split`); a DIR whose name is empty, "." or ".." is resolved first. Err (exit 2) when DIR is not a folder.
/// Now pub for the engine (design part 7.1). Def: T19. Use: T24, T25.
pub fn rec_folder(ctx: &Ctx, dir: &str) -> Result<(Recording, String), Refused> {
    if !ctx.abs(dir).is_dir() {
        return Err(Refused { code: 2, line: format!("--rec {}: no such folder", dir) });
    }
    let (_, head, name) = pathlib_split(dir);
    let (parent, label) = if name.is_empty() || name == "." || name == ".." {
        let canonical = std::fs::canonicalize(ctx.abs(dir))
            .map_err(|error| Refused { code: 2, line: format!("--rec {}: {}", dir, error) })?;
        let label = canonical.file_name().map(|name| name.to_string_lossy().into_owned());
        let parent = canonical.parent().map(|path| path.display().to_string());
        match (parent, label) {
            (Some(parent), Some(label)) => (parent, label),
            _ => return Err(Refused { code: 2, line: format!("--rec {}: not a rip label folder", dir) }),
        }
    } else {
        (head, name)
    };
    let rec = resolve_recording(ctx, None, &parent)?;
    Ok((rec, label))
}

/// `lazymkv-dev decide`: the arguments, the recording, the document on stdout, the exit code.
pub fn run(ctx: &Ctx, args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        let _ = writeln!(out, "usage: lazymkv-dev {}", USAGE);
        let _ = write!(out, "{}", HELP);
        return 0;
    }
    let mut parsed = Args::new(args, &FLAGS);
    let rec_dir = match parsed.flag("--rec") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let text = match parsed.flag("--text") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let selection = match parsed.flag("--selection") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let settings = match parsed.flag("--settings") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let tmdb_search = match parsed.flag("--tmdb-search") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let tmdb_record = match parsed.flag("--tmdb-record") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let remembered = match parsed.flag("--remembered") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let overrides = match parsed.flag("--overrides") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let again = match parsed.flag("--again") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let evidence = match parsed.flag("--evidence") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let menu_map = match parsed.flag("--menu") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let sessions = match parsed.flag("--sessions") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let planned = match parsed.flag("--planned") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let folder = match parsed.flag("--folder") {
        Ok(value) => value,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let selection = match selection.as_deref() {
        None => None,
        Some(given) => match Selection::parse(given) {
            Some(selection) => Some(selection),
            None => {
                let message =
                    format!("argument --selection: invalid choice: {} (choose from 'all', 'eng')", py_repr_str(given));
                return usage_error(err, NAME, USAGE, &message);
            }
        },
    };
    let (rec, label) = match (rec_dir, words.as_slice()) {
        (Some(_), [_, ..]) => return usage_error(err, NAME, USAGE, "argument --rec: not allowed with argument slug"),
        (Some(dir), []) => match rec_folder(ctx, &dir) {
            Ok(found) => found,
            Err(refused) => {
                let _ = writeln!(err, "lazymkv-dev {}: error: {}", NAME, refused.line);
                return refused.code;
            }
        },
        (None, []) => return usage_error(err, NAME, USAGE, "the following arguments are required: slug, label"),
        (None, [_]) => return usage_error(err, NAME, USAGE, "the following arguments are required: label"),
        (None, [slug, label]) => match resolve_recording(ctx, evidence.as_deref(), slug) {
            Ok(rec) => (rec, label.clone()),
            Err(refused) => {
                let _ = writeln!(err, "{}", refused.line);
                return refused.code;
            }
        },
        (None, [_, _, rest @ ..]) => {
            return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", rest.join(" ")))
        }
    };
    if let Err(code) = crate::stale::gate_recording(ctx, &rec, NAME, err) {
        return code;
    }
    // `--menu`: the map and the off-decisions beside it (MR-6), a refusal of either printed one line per problem
    // (exit 2). The disc ID and the playlists are read with the recording's inputs below; a meta.json that cannot be
    // read only skips the menu key: plan reports it as it does without a map.
    let menu_given = match menu_map {
        None => None,
        Some(given) => match read_menu_pair(ctx, &given) {
            Ok(found) => Some(found),
            Err(refused) => {
                for line in refused.line.split('\n') {
                    let _ = writeln!(err, "lazymkv-dev {}: error: {}", NAME, line);
                }
                return refused.code;
            }
        },
    };
    let folder = match folder.map(|path| read_work_folder(ctx, Path::new(&path))).transpose() {
        Ok(folder) => folder,
        Err(refused) => {
            let _ = writeln!(err, "lazymkv-dev {}: error: {}", NAME, refused.line);
            return refused.code;
        }
    };
    let text = ocr_text_dir(ctx, text.as_deref());
    let options = PlanOptions {
        settings: settings.map(PathBuf::from),
        tmdb_search: tmdb_search.map(PathBuf::from),
        tmdb_record: tmdb_record.map(PathBuf::from),
        remembered: remembered.map(PathBuf::from),
        overrides: overrides.map(PathBuf::from),
        again: again.map(PathBuf::from),
        sessions: sessions.map(PathBuf::from),
        planned: planned.map(PathBuf::from),
    };
    let mut inputs = match read_decide_inputs(ctx, &rec, &label, text.as_deref(), selection, &options) {
        Ok(inputs) => inputs,
        Err(refused) => {
            let _ = writeln!(err, "lazymkv-dev {}: error: {}", NAME, refused.line);
            return refused.code;
        }
    };
    inputs.menu = menu_given.map(|(map, off)| menu_input(&rec, map, off, &inputs));
    inputs.folder = folder;
    let doc = decide_doc(&inputs);
    let value = match serde_json::to_value(&doc) {
        Ok(value) => value,
        Err(error) => {
            let _ = writeln!(err, "lazymkv-dev {}: error: {}", NAME, error);
            return 2;
        }
    };
    let _ = writeln!(out, "{}", dumps(&value, Style::INDENT1_ASCII));
    if doc.reconcile.exit_code == 0 {
        0
    } else {
        1
    }
}

/// The content rule's verdicts as the decision takes them (spec 8.6 "Content", RP7): per scan stream, the stream they
/// were measured against, and whether D21's veto held for it.
#[derive(Clone, Debug, Default, PartialEq)]
struct ContentVerdicts {
    by_stream: BTreeMap<u32, Verdict>,
    reference: Option<u32>,
    veto_holds: bool,
}

/// The file phase of one rip label (RP14, spec 6.4 step 11), as phase 2's engine runs it after a Direct rip, rendered
/// from the read inputs (K5): it reads no file. The label's title (`doc.reconcile.title`, with the selection decide
/// used) must be one of `plan`'s titles (Err "the plan does not include title <n> (planned: <titles>)"). The scan
/// (`inputs.scan`) is typed (`disc::disc`) and the rip's mkvmerge.json (`inputs.ident`) is verified against the scan's
/// title with the rip log (`verify::verify_rip`, spec 6.2 step 7), whose pairs map every file track onto its scan
/// stream. The title is narrowed to the selected streams (`verify::rip_title`, the one copy `retune --subtitles`
/// shares), so a rip with the eng selection is decided over the streams it holds. The facts of `inputs.file`, each
/// read error surfaced here in this order: the level folders' packet MD5s (6.4 step 10a, D13, `md5_by_stream`), the
/// audio profiles of ffprobe-streams.json (6.4 step 9, `profiles_by_stream`), and the event start times of subs/ at
/// `plan.settings.sub_clear_max_bytes` (`verify::subtitle_events_of`, 8.7; none without subs/index.json). Then decide's
/// reconcile section gives the streams MakeMKV removed (its `dropped` rows, `MSG:4047`), decide's audio section the
/// content rule's verdicts against their `main=` stream (RP7), decide's subtitles section the text rule's decisions
/// (8.7 "Text", passed through unchanged: `decide_subtitles` uses them only where 6.4 step 10 runs), and the lookup
/// answers as the plan section parsed them (`inputs.answers`, `cmd::plan::recorded_answers`) TheDiscDB's matched title
/// (`lookup::discdb::match_titles`) and the TMDb record that names the file when it is the plan's identity (8.9); the
/// rip's read errors and `verify::failure_reviews(&report, !report.ok)` are carried in (the recorded rip is the last
/// attempt there will be, so a rip that fails verification raises verify_failed, as 6.2 step 7's second failure does).
/// The settings are the plan's, and the library facts and overrides the inputs' (the readers give `LibraryFacts`'
/// defaults and none: phase 2 reads the library, RP18). The remembered decision of the inputs (`inputs.remembered`,
/// `--remembered`'s or the job's remembered.json), as the plan's answers read it (`Remembered::under`: under other
/// answers than the file's the user's own entries alone), gives the audio and subtitle facts the track overrides of the
/// remembered title matched to the label's title, re-keyed to the narrowed title (`remembered_overrides`; spec 5, F10,
/// the PR #6 review's V14); without one, or with no matched title, the facts carry none, as before; a matched title
/// remembered for another list of streams gives none either and sets `DecisionInputs.remembered_differs`, which holds
/// the title (the remembered-stream-list design). `SubtitleFacts.settled` says whether the file settles the title's
/// subtitles (`Remembered::settles_subtitles`). `decision::decide` then gives the FileDecision, and
/// `decision::same_path_reviews` runs over the job's decisions as phase 2's engine runs it (decide holds one title, so
/// it adds nothing here). With `--menu`, the roles of the menu section's block
/// (`title_menu`) that the block confirms when it acts give `AudioFacts.menu` and `FactsSummary.menu_streams` (design
/// 5.4a, MR-5, MR-8); without a map, or where the block does not act or is skipped, both are empty and the decision
/// is the one without a map. Err with the sentence of an input that could not be read, or decide's.
fn decision_section(inputs: &DecideInputs, plan: &PlanDoc, doc: &DecideDoc) -> Result<DecisionDoc, String> {
    let found = gathered(inputs, plan, doc)?;
    let report = &found.report;
    let (rip_reviews, read_errors) = (failure_reviews(report, !report.ok), report.read_errors.clone());
    let facts = FactsSummary {
        md5_streams: found.md5.keys().copied().collect(),
        profile_streams: found.profiles.keys().copied().collect(),
        event_streams: found.events.keys().copied().collect(),
        verdict_streams: found.verdicts.by_stream.keys().copied().collect(),
        verdict_reference: found.verdicts.reference,
        text_streams: if step10_runs(&found.title, &found.removed) && found.unread.is_empty() {
            found.text.keys().copied().collect()
        } else {
            Vec::new()
        },
        removed: found.removed.iter().copied().collect(),
        menu_streams: found.menu.keys().copied().collect(),
    };
    let decision_inputs = DecisionInputs {
        plan: &plan.plan,
        disc: &found.typed,
        planned: found.planned,
        title: &found.title,
        // `decide` takes the words of the review from `overrides`.
        audio: AudioFacts { reviewed: None, ..found.audio() },
        subtitles: SubtitleFacts { reviewed: None, ..found.subtitles() },
        record: found.record.as_ref(),
        library: &inputs.library,
        rip_reviews,
        read_errors,
        overrides: inputs.overrides.as_ref(),
        remembered_differs: found.remembered_differs,
        missing: missing(inputs, &found),
        folder: inputs.folder.as_ref(),
        settings: &plan.settings,
    };
    // The job-level step after every title is decided (spec 7, 8.9): decide holds one title, so it never raises here.
    let mut decisions = [file_decision(&decision_inputs)?];
    same_path_reviews(&mut decisions);
    let [decision] = decisions;
    Ok(DecisionDoc { title_key: found.planned.key.clone(), verify: found.report, facts, decision })
}

/// What is known of the label's title, all by scan stream: the half of `decision_section` that reads the inputs, which
/// `passes::title_passes` and the proof of the skipped passes read too (the what-to-keep design, part 10).
pub(crate) struct Gathered<'a> {
    pub planned: &'a PlannedTitle,
    pub typed: Disc,
    /// The title narrowed to the selected streams (`verify::rip_title`).
    pub title: Title,
    pub report: VerifyReport,
    pub answers: Answers,
    /// The languages of the work that the title is filed under (`decision::wanted_of`).
    pub wanted: Wanted,
    /// The film or show that names the file; None when it is not the plan's identity's.
    pub record: Option<TmdbRecord>,
    pub discdb: Option<&'a DiscDbTitle>,
    remembered_audio: Option<Vec<remembered::AudioOverrideEntry>>,
    remembered_subtitles: Option<Vec<remembered::SubtitleOverrideEntry>>,
    remembered_differs: bool,
    settled: bool,
    reviewed_audio: Option<BTreeMap<u32, AudioOverride>>,
    reviewed_subtitles: Option<BTreeMap<u32, SubtitleOverride>>,
    pub removed: BTreeSet<u32>,
    pub md5: BTreeMap<u32, String>,
    pub profiles: BTreeMap<u32, String>,
    pub events: BTreeMap<u32, Vec<f64>>,
    /// `SubtitleFacts.counts` of every subtitle track in the file; empty in the rules from before the choices.
    pub counts: BTreeMap<u32, Option<usize>>,
    /// Every sound track of the file, for the table of the passes.
    pub file: FileTracks,
    verdicts: ContentVerdicts,
    text: BTreeMap<u32, TextDecision>,
    unread: BTreeMap<u32, String>,
    menu: BTreeMap<u32, MenuConfirmation>,
    menu_play: Option<u32>,
}

impl Gathered<'_> {
    pub fn audio(&self) -> AudioFacts<'_> {
        AudioFacts {
            md5: self.md5.clone(),
            ffprobe_profile: self.profiles.clone(),
            discdb: self.discdb,
            verdicts: self.verdicts.by_stream.clone(),
            veto_holds: self.verdicts.veto_holds,
            verdict_reference: self.verdicts.reference,
            remembered: self.remembered_audio.as_deref(),
            reviewed: self.reviewed_audio.as_ref(),
            menu: self.menu.clone(),
            menu_play: self.menu_play,
        }
    }

    pub fn subtitles(&self) -> SubtitleFacts<'_> {
        SubtitleFacts {
            events: self.events.clone(),
            counts: self.counts.clone(),
            removed: self.removed.clone(),
            discdb: self.discdb,
            text: (!self.text.is_empty()).then_some(&self.text),
            remembered: self.remembered_subtitles.as_deref(),
            settled: self.settled,
            reviewed: self.reviewed_subtitles.as_ref(),
            unread: self.unread.clone(),
        }
    }

    /// The sound tracks that the disc's menu calls a commentary or a track for blind viewers, each with what it is.
    pub fn named_by_the_menu(&self) -> BTreeMap<u32, AudioRole> {
        self.menu.iter().map(|(&stream, confirmation)| (stream, confirmation.role)).collect()
    }

    /// What the table of the passes reads of the title.
    pub fn table(&self) -> TitleFacts {
        TitleFacts::read(&self.title, &self.wanted, &self.audio(), &self.removed, &self.file, &self.answers)
    }
}

/// Reads the facts of the label's title from the inputs, as `decision_section` says. The measured ones are those that
/// the decision reads (`passes::read_facts`): with answers on what to keep, only the results of the due passes.
pub(crate) fn gathered<'a>(
    inputs: &'a DecideInputs,
    plan: &'a PlanDoc,
    doc: &DecideDoc,
) -> Result<Gathered<'a>, String> {
    let number = doc.reconcile.title;
    let planned = planned_title(&plan.plan, number)?;
    let typed = disc::disc(&inputs.scan)?;
    let scanned = typed.title(number)?;
    let selection = selected_streams(&inputs.scan, number, doc.reconcile.selection)?;
    let rip_text = inputs.rip_log.as_ref().map(|log| log.text.as_str());
    let report = verify_rip(scanned, &inputs.ident, &selection, rip_text, typed.is_dvd);
    let title = rip_title(scanned, &selection);
    let settings = &plan.settings;
    let answers = settings.answers()?;
    let remembered = inputs.remembered.as_ref().map(|found| found.under(&answers, &typed, &plan.plan.wanted));
    let (remembered_audio, remembered_subtitles, remembered_differs) =
        remembered_overrides(remembered.as_deref(), &typed, scanned, &title);
    let settled = remembered.as_deref().is_some_and(|found| found.settles_subtitles(&answers, &typed, number));
    // MSG:4047's removals as decide's own reconcile section counted them (6.2 step 7): not computed a second time.
    let removed: BTreeSet<u32> = doc.reconcile.dropped.iter().map(|row| row.stream).collect();
    let FileFacts { level_md5, probes, subs_index, packets, unread } = read_facts(inputs);
    let md5 = md5_by_stream(&level_md5?, &report);
    let profiles = profiles_by_stream(probes?.as_ref(), &report);
    let events = match &subs_index {
        Err(error) => return Err(error.clone()),
        Ok(None) => BTreeMap::new(),
        Ok(Some(index)) => subtitle_events_of(index, &packets, &report, settings.sub_clear_max_bytes)?,
    };
    let verdicts = content_verdicts(&doc.audio, &report);
    let text = text_decisions(&doc.subtitles, &subs_index, &report, settings)?;
    let unread = unread_streams(&unread, &subs_index, &report)?;
    // The lookup answers exactly as the plan section parsed them (a non-200 answer is left unparsed there).
    let lookups = inputs.answers.as_ref().map_err(Clone::clone)?;
    let record = record_for_naming(plan.plan.identity.tmdb, lookups.recorded.clone());
    // TheDiscDB's record as plan_doc chose it: the fingerprint's, else the first disc-ID record with titles.
    let discdb = lookups
        .by_fingerprint
        .as_ref()
        .or_else(|| lookups.by_disc_id.iter().find(|record| !record.titles.is_empty()))
        .and_then(|record| discdb_title(record, &typed, number));
    // Design 5.4a: the roles the menu section shows (`title_menu`, read against the scan's title, not the narrowed
    // one); a block that does not act (MR-5, MR-8) and a skipped one confirm nothing, so the decision is the one
    // without a map.
    let given = inputs.menu.as_ref();
    let roles = given.and_then(|given| title_menu(given, inputs).ok()).map(|(_, roles)| roles);
    let menu_play = roles.as_ref().filter(|roles| roles.acts).and_then(|roles| roles.play);
    let menu: BTreeMap<u32, MenuConfirmation> = given
        .zip(roles.as_ref())
        .filter(|(_, roles)| roles.acts)
        .into_iter()
        .flat_map(|(given, roles)| roles.audio.iter().map(move |row| (given, row)))
        .filter_map(|(given, row)| {
            let role = row.confirms()?;
            // The labels as shown: the map's choice of each id; an id the map lacks (it cannot occur) is left out.
            let labels = row
                .choices
                .iter()
                .filter_map(|id| given.map.choices.iter().find(|choice| &choice.id == id))
                .map(menu::Choice::shown_label)
                .collect();
            Some((row.stream, MenuConfirmation { role, choices: row.choices.clone(), labels }))
        })
        .collect();
    let (file, counts) = if answers.before_choices {
        (FileTracks::new(), BTreeMap::new())
    } else {
        counts_by_stream(&inputs.ident, &title, &report)
    };
    let words = inputs.overrides.as_ref();
    Ok(Gathered {
        wanted: wanted_of(&plan.plan, record.as_ref()),
        reviewed_audio: words.and_then(|words| words.audio_of(number)),
        reviewed_subtitles: words.and_then(|words| words.subtitles_of(number)),
        planned,
        typed,
        title,
        report,
        answers,
        record,
        discdb,
        remembered_audio,
        remembered_subtitles,
        remembered_differs,
        settled,
        removed,
        md5,
        profiles,
        events,
        counts,
        file,
        verdicts,
        text,
        unread,
        menu,
        menu_play,
    })
}

/// What the file's own statistics say of its tracks, by scan stream: the format and the counts of the sound tracks, and
/// how many events each subtitle track has (the what-to-keep design, part 10.2).
fn counts_by_stream(
    ident: &MkvmergeIdent,
    title: &Title,
    report: &VerifyReport,
) -> (FileTracks, BTreeMap<u32, Option<usize>>) {
    let (mut sound, mut events) = (FileTracks::new(), BTreeMap::new());
    for track in &ident.tracks {
        let number = stream_of_track(report, track.id);
        let Some(stream) = title.streams.iter().find(|stream| Some(stream.number) == number) else {
            continue;
        };
        match stream.kind {
            StreamKind::Audio => {
                sound.insert(stream.number, (track.codec.clone(), track.counts()));
            }
            StreamKind::Subtitles => {
                events.insert(stream.number, counted_events(&stream.file_codec, track.counts()));
            }
            _ => {}
        }
    }
    (sound, events)
}

/// The track overrides of the remembered title matched to the scan title `scanned` (spec 5, 6.1 step 2, 11
/// "Remember"; phase 1's F10; the PR #6 review's V14, RR1-14), re-keyed to `title`, the rip's title the decision is
/// made over (`verify::rip_title`). The remembered title is the one `remembered::matched_titles` matches to `scanned`
/// over the whole typed disc `typed`, as the plan matches it, and its entries are applied to `scanned`'s streams
/// (`apply_audio`, `apply_subtitles`), since Remember counts a signature's position over the scan title; each stream
/// so overridden that `title` holds then gets an entry with its signature over `title`'s streams, in stream order, and
/// with the mark that says who made it (`remembered::By`; `remembered::audio_marks`, `remembered::subtitle_marks`). The
/// eng selection narrows a title by flags a signature does not hold (reconcile's 256 and 1|2|4 on audio), so a
/// position counted over the scan title can name another stream of the narrowed one; `Selection::All` drops only 3D
/// video, so there the entries apply to the streams the matched title's own entries name. The overrides apply per
/// matched title, whether or not the plan took the remembered title roles (RR1-14(b)). Both None without a remembered
/// decision or a remembered title matched to `scanned`. The third value is `DecisionInputs.remembered_differs`: the
/// matched title was remembered for another list of streams than `scanned` lists (`remembered::track_answers`, compared
/// over the scan title, never the narrowed one), so both lists are None and `decide` holds the title with
/// remembered_streams_differ (spec 5; the owner's ruling of 2026-12-01, the remembered-stream-list design).
fn remembered_overrides(
    remembered: Option<&remembered::Remembered>,
    typed: &Disc,
    scanned: &Title,
    title: &Title,
) -> (Option<Vec<remembered::AudioOverrideEntry>>, Option<Vec<remembered::SubtitleOverrideEntry>>, bool) {
    let answers = remembered.map_or(remembered::TrackAnswers::Unmatched, |found| {
        remembered::track_answers(found, typed, scanned.number)
    });
    let found = match answers {
        remembered::TrackAnswers::Unmatched => return (None, None, false),
        remembered::TrackAnswers::Differ => return (None, None, true),
        remembered::TrackAnswers::Given(found) => found,
    };
    let audio = remembered::apply_audio(&found.audio, &scanned.streams);
    let subtitles = remembered::apply_subtitles(&found.subtitles, &scanned.streams);
    let audio_marks = remembered::audio_marks(&found.audio, &scanned.streams);
    let subtitle_marks = remembered::subtitle_marks(&found.subtitles, &scanned.streams);
    let mut audio_entries = Vec::new();
    let mut subtitle_entries = Vec::new();
    for (at, stream) in title.streams.iter().enumerate() {
        if let Some(action) = audio.get(&stream.number) {
            let signature = remembered::signature(&title.streams, at);
            let by = audio_marks.get(&stream.number).copied();
            audio_entries.push(remembered::AudioOverrideEntry { signature, action: (*action).clone(), by });
        }
        if let Some(action) = subtitles.get(&stream.number) {
            let signature = remembered::signature(&title.streams, at);
            let by = subtitle_marks.get(&stream.number).copied();
            subtitle_entries.push(remembered::SubtitleOverrideEntry { signature, action: (*action).clone(), by });
        }
    }
    (Some(audio_entries), Some(subtitle_entries), false)
}

/// Spec 8.9 "Title and year always come from the same TMDb record as the ID": the record names the file only when it
/// is the record of the plan's identity; a record of another identity, or one without an identity in hand, names
/// nothing, so the decision is made without a path (`decision::decide` refuses a record of another identity).
pub fn record_for_naming(identity: Option<TmdbIdentity>, record: Option<TmdbRecord>) -> Option<TmdbRecord> {
    record.filter(|found| identity == Some(found.identity))
}

/// The text rule's decisions of decide's subtitles section (8.7 "Text"), keyed by scan stream: each stream's `decide`
/// by its subs/index.json `n`, mapped through the index's track ids and the verify report's pairs
/// (`verify::subs_streams`, `verify::by_scan_stream`); a stream without a decision is left out. Empty when the section
/// was skipped (no OCR text), and when `settings.text_rule()` is not `text::Rule::default()`, the rule the section ran
/// with, since its decisions answer other thresholds (spec 14's subtitle settings, RP15). `index` is the readers'
/// subs/index.json (`FileFacts.subs_index`), the one reading the subtitle events share, so an index that gave the
/// events never turns the text into an Err that skips the decision. Empty when the label has no subs/index.json (S48);
/// Err with the read error when it could not be read or did not parse.
fn text_decisions(
    subtitles: &SubtitleEntry,
    index: &Result<Option<Vec<SubsIndexEntry>>, String>,
    report: &VerifyReport,
    settings: &Settings,
) -> Result<BTreeMap<u32, TextDecision>, String> {
    let SubtitleEntry::Results(subs) = subtitles else {
        return Ok(BTreeMap::new());
    };
    if settings.text_rule() != TextRule::default() {
        return Ok(BTreeMap::new());
    }
    let index = match index {
        Ok(Some(index)) => index,
        Ok(None) => return Ok(BTreeMap::new()),
        Err(error) => return Err(error.clone()),
    };
    let by_n: BTreeMap<i64, TextDecision> =
        subs.streams.iter().filter_map(|stream| stream.decide.clone().map(|decided| (stream.n, decided))).collect();
    Ok(by_scan_stream(&by_n, &subs_streams(index, report)))
}

/// The content rule's verdicts of decide's audio section, as 8.6 "Content" takes them (RP7): each measured level
/// folder's `main=` stream and candidates (file track numbers, which ffprobe and mkvmerge share) mapped onto scan
/// streams through the verify report's pairs. The first folder whose main stream maps gives the reference; a folder
/// measured against another stream is left out, with its verdicts and its veto, since they answer another reference;
/// within the reference's folders the first verdict of a stream wins, and D21's veto holds when one of them says it
/// holds. A skipped folder, and a folder with no mapped candidate, gives nothing (it does not fix the reference). When
/// no verdict was taken (only main-only folders), there is no reference and no veto: AudioFacts.verdict_reference is
/// None when there are no verdicts, so nothing measured is not judged.
fn content_verdicts(audio: &[AudioEntry], report: &VerifyReport) -> ContentVerdicts {
    let mut found = ContentVerdicts::default();
    for entry in audio {
        let AudioEntry::Results(folder) = entry else {
            continue;
        };
        let Some(main) = folder.main.get("main").and_then(|text| track_stream(text, report)) else {
            continue;
        };
        let mapped: Vec<(u32, Verdict)> = folder
            .candidates
            .iter()
            .filter_map(|candidate| track_stream(&candidate.stream, report).map(|stream| (stream, candidate.verdict)))
            .collect();
        if mapped.is_empty() {
            continue;
        }
        if *found.reference.get_or_insert(main) != main {
            continue;
        }
        found.veto_holds |= folder.veto.holds == Some(true);
        for (stream, verdict) in mapped {
            found.by_stream.entry(stream).or_insert(verdict);
        }
    }
    if found.by_stream.is_empty() {
        found.reference = None;
        found.veto_holds = false;
    }
    found
}

/// The plan's title `number` (Plan.titles, spec 6.1 step 5); Err "the plan does not include title <n> (planned: <the
/// planned titles in plan order, or none>)" for a title the plan left out (a Direct-mode job holds only its planned
/// titles, 8.8).
fn planned_title(plan: &Plan, number: u32) -> Result<&PlannedTitle, String> {
    plan.titles.iter().find(|planned| planned.title == number).ok_or_else(|| {
        let planned: Vec<String> = plan.titles.iter().map(|planned| planned.title.to_string()).collect();
        let list = if planned.is_empty() { "none".to_string() } else { planned.join(", ") };
        format!("the plan does not include title {number} (planned: {list})")
    })
}

/// The rip's MakeMKV log and its path: the first of RIP_LOG_NAMES beside the header, read as compare_tracks.main
/// reads it (UTF-8, invalid bytes replaced, newlines as text mode gives them); None when the label has neither.
fn read_rip_log(tree: &dyn Tree, label_dir: &PathKey) -> Result<Option<(PathKey, String)>, String> {
    match RIP_LOG_NAMES.iter().map(|name| label_dir.join(name)).find(|path| tree.exists(path)) {
        Some(path) => {
            let text = text_mode(&read_text(tree, &path, Encoding::Utf8, Errors::Replace)?);
            Ok(Some((path, text)))
        }
        None => Ok(None),
    }
}

/// A file track number as text ("1", the spelling of manifest.txt and of the audio section) to its scan stream through
/// the verify report's pairs (an ffprobe index of an MKV equals its mkvmerge track id).
fn track_stream(text: &str, report: &VerifyReport) -> Option<u32> {
    text.trim().parse::<i64>().ok().and_then(|track| stream_of_track(report, track))
}

/// The (file track, trimmed digest) pairs of the label's level folders, the reading half of the packet MD5s (6.4 step
/// 10a, D13): over every audio-levels-20ms-* folder in PathKey order, first the `main` or `cand` value and the `md5=`
/// of each manifest.txt line with `main=` or `cand=`, then the `source_stream` and `source.md5` of each
/// audio-proxy.json track (both ffprobe stream numbers of the file). The manifests are git-ignored side files, like the
/// level series, but audio-proxy.json is tracked and holds the same MD5s for every audio stream of the file, so a clone
/// without the level files keeps them. Err when a manifest cannot be read or an audio-proxy.json cannot be read or
/// does not parse. A level folder without `audio-proxy.json` (a setting-on job's, before its dataset copy, design part
/// 7.5) also gives its own `streamhash.txt`'s pairs after its manifest's, so every audio stream keeps its MD5. When no
/// level folder gave a pair and `<label>/streamhash.txt` is a file, the bare file of a job run with
/// `keep_tuning_evidence` off gives them (design part 5.10): in both, the k-th line is the k-th audio stream of
/// `<label>/ffprobe-streams.json` in file order. Err as before, and also
/// `<shown>: no ffprobe-streams.json beside it names its audio streams` or `<shown>: <parse_streamhash's sentence>`.
/// Now pub for the engine. Def: T19, T5-17. Use: T19, T5-17.
pub fn read_level_md5(tree: &dyn Tree, label_dir: &PathKey) -> Result<Vec<(Option<i64>, Option<String>)>, String> {
    let mut read = Vec::new();
    for folder in tree.glob(label_dir, LEVEL_FOLDERS) {
        if !tree.is_dir(&folder) {
            continue;
        }
        let manifest = read_manifest(tree, &folder)?;
        let main = manifest.main.iter().map(|fields| (fields, "main"));
        let lines = main.chain(manifest.cands.iter().map(|fields| (fields, "cand")));
        for (fields, key) in lines {
            read.push((
                fields.get(key).and_then(|text| text.trim().parse::<i64>().ok()),
                fields.get("md5").map(|text| text.trim().to_string()),
            ));
        }
        let proxy_path = folder.join("audio-proxy.json");
        if tree.is_file(&proxy_path) {
            let text = read_text(tree, &proxy_path, Encoding::Utf8Sig, Errors::Strict)?;
            let proxy = parse_proxy(&text).map_err(|error| format!("{}: {}", tree.display(&proxy_path), error))?;
            for track in &proxy.tracks {
                let digest = track.source.as_ref().and_then(|source| source.get("md5")).and_then(|value| value.as_str());
                read.push((track.source_stream.as_i64(), digest.map(|text| text.trim().to_string())));
            }
        } else {
            // The job folder's level folder of a setting-on job before its dataset copy (T5-R13): its own
            // streamhash.txt names every audio stream, main and candidates or not (spec 6.4 step 10a, D13). A label
            // without ffprobe-streams.json, or a file that does not parse, adds nothing here.
            let hashes = folder.join(STREAMHASH);
            if tree.is_file(&hashes) {
                if let Some(probes) = read_probes(tree, label_dir)? {
                    let text = read_text(tree, &hashes, Encoding::Utf8Sig, Errors::Strict)?;
                    let audio = pass_streams(&probes.streams);
                    if let Ok(pairs) = parse_streamhash(&text, audio.len()) {
                        read.extend(pairs.into_iter().map(|(k, md5)| (Some(audio[k as usize].index), Some(md5))));
                    }
                }
            }
        }
    }
    let bare = label_dir.join(STREAMHASH);
    if read.is_empty() && tree.is_file(&bare) {
        // A job run with keep_tuning_evidence off: the bare streamhash.txt (design part 5.10).
        let shown = tree.display(&bare);
        let text = read_text(tree, &bare, Encoding::Utf8Sig, Errors::Strict)?;
        let Some(probes) = read_probes(tree, label_dir)? else {
            return Err(format!("{shown}: no ffprobe-streams.json beside it names its audio streams"));
        };
        let audio = pass_streams(&probes.streams);
        let pairs = parse_streamhash(&text, audio.len()).map_err(|why| format!("{shown}: {why}"))?;
        read.extend(pairs.into_iter().map(|(k, md5)| (Some(audio[k as usize].index), Some(md5))));
    }
    Ok(read)
}

/// The packet MD5 file's name, in a level folder and bare in a label folder (design part 7.1).
const STREAMHASH: &str = "streamhash.txt";

/// The packet MD5 of every audio stream the label's level folders hold (6.4 step 10a, D13), keyed by scan stream, the
/// rendering half of `read_level_md5`: each pair's file track mapped through the verify pairs (`stream_of_track`), in
/// the pairs' order; the first MD5 of a stream wins; `-` or empty is no MD5.
fn md5_by_stream(level_md5: &[(Option<i64>, Option<String>)], report: &VerifyReport) -> BTreeMap<u32, String> {
    let mut md5 = BTreeMap::new();
    for (track, digest) in level_md5 {
        let stream = track.and_then(|track| stream_of_track(report, track));
        first_md5(&mut md5, stream, digest.as_deref());
    }
    md5
}

/// Records `digest` as the MD5 of `stream` unless the stream already has one; a missing stream, a missing digest, an
/// empty one or `-` records nothing.
fn first_md5(md5: &mut BTreeMap<u32, String>, stream: Option<u32>, digest: Option<&str>) {
    let digest = digest.filter(|text| !text.is_empty() && *text != "-");
    if let (Some(stream), Some(digest)) = (stream, digest) {
        md5.entry(stream).or_insert_with(|| digest.to_string());
    }
}

/// <label>/ffprobe-streams.json, the reading half of the audio profiles (6.4 step 9): None when the file is absent;
/// Err "<path>: <serde's message>" when it does not parse.
fn read_probes(tree: &dyn Tree, label_dir: &PathKey) -> Result<Option<FfprobeStreams>, String> {
    let path = label_dir.join("ffprobe-streams.json");
    if !tree.is_file(&path) {
        return Ok(None);
    }
    read_json(tree, &path).map(Some).map_err(|error| format!("{}: {}", tree.display(&path), error))
}

/// <label>/subs-ocr/summary.json's unread streams (`OcrSummary::unread`, design part 10.8, T5-R51) as (`n`, `why`):
/// Ok(empty) when the file is absent; Err "<path>: <serde's message>" when it does not parse. The engine fills
/// `FileFacts` with it (K5). (now pub, T5-15) Def: T5-2. Use: T5-2, T5-15.
pub fn read_unread(tree: &dyn Tree, label_dir: &PathKey) -> Result<Vec<(i64, String)>, String> {
    let path = label_dir.join(&format!("{READING}/summary.json"));
    if !tree.is_file(&path) {
        return Ok(Vec::new());
    }
    read_json::<OcrSummary>(tree, &path)
        .map(|summary| summary.unread())
        .map_err(|error| format!("{}: {}", tree.display(&path), error))
}

/// ffprobe's profile of every audio stream of the file (6.4 step 9: "DTS-HD MA", "DTS"), keyed by scan stream, the
/// rendering half of `read_probes`; streams without a profile are left out. Empty without ffprobe-streams.json.
fn profiles_by_stream(probes: Option<&FfprobeStreams>, report: &VerifyReport) -> BTreeMap<u32, String> {
    probes
        .into_iter()
        .flat_map(|probe| &probe.streams)
        .filter(|stream| stream.codec_type.as_deref() == Some("audio"))
        .filter_map(|stream| {
            let profile = stream.profile.as_deref().filter(|profile| !profile.is_empty())?;
            Some((stream_of_track(report, stream.index)?, profile.to_string()))
        })
        .collect()
}

/// The label's subs/ folder, the reading half of the event start times (6.4 step 10, 8.7 "Events"): subs/index.json
/// through `verify::subs_index` (Ok(None) when it is not a file: 6.4 step 10 skipped, or a title without subtitles),
/// and on Ok `verify::read_packets_file` for every index entry, mapped or not, each error held in its entry
/// (`verify::subtitle_events_of` reads the mapped ones only). The engine fills `FileFacts` with it (K5). (now pub)
/// Def: T19, T5-15. Use: T19, T5-15.
pub fn read_subs(
    tree: &dyn Tree,
    label_dir: &PathKey,
) -> (Result<Option<Vec<SubsIndexEntry>>, String>, BTreeMap<i64, PacketsFile>) {
    let subs = label_dir.join("subs");
    if !tree.is_file(&subs.join("index.json")) {
        return (Ok(None), BTreeMap::new());
    }
    match subs_index(tree, &subs) {
        Ok(index) => {
            let packets = index.iter().map(|entry| (entry.n, read_packets_file(tree, &subs, entry.n))).collect();
            (Ok(Some(index)), packets)
        }
        Err(error) => (Err(error), BTreeMap::new()),
    }
}

/// The unread streams of `FileFacts.unread` keyed by scan stream, each with its reason (design part 10.8): mapped by
/// `n` through `verify::subs_streams` and `verify::by_scan_stream`, so a stream in no index entry is left out (as
/// `text_decisions` maps the text). Empty when the label has no subs/index.json; Err with the summary's error, then
/// the index's.
fn unread_streams(
    unread: &Result<Vec<(i64, String)>, String>,
    index: &Result<Option<Vec<SubsIndexEntry>>, String>,
    report: &VerifyReport,
) -> Result<BTreeMap<u32, String>, String> {
    let unread = unread.as_ref().map_err(Clone::clone)?;
    let index = match index {
        Ok(Some(index)) => index,
        Ok(None) => return Ok(BTreeMap::new()),
        Err(error) => return Err(error.clone()),
    };
    let by_n: BTreeMap<i64, String> = unread.iter().cloned().collect();
    Ok(by_scan_stream(&by_n, &subs_streams(index, report)))
}

/// The database title matched to scan title `number` (spec 8.3 "Database titles are matched to scan titles",
/// `lookup::discdb::match_titles`), whose track descriptions 8.6 step 1 and 8.7 use; None when none matches.
fn discdb_title<'r>(record: &'r DiscDbRecord, disc: &Disc, number: u32) -> Option<&'r DiscDbTitle> {
    let index = match_titles(record, disc).into_iter().find(|(_, scan)| *scan == number).map(|(index, _)| index)?;
    record.titles.iter().find(|title| title.index == index)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use lazymkv_core::audio::report::CandidateJson;
    use lazymkv_core::audio::rule::{Dialogue, Veto, RULE_VERSION};
    use lazymkv_core::decision::{remember, Confidences, Disposition, Made};
    use lazymkv_core::disc::Stream;
    use lazymkv_core::keep::{todays_answers, Key};
    use lazymkv_core::lookup::tmdb::{parse_recorded, TmdbIdentity, TmdbKind};
    use lazymkv_core::lookup::{DescriptionKind, IdentityStep, Kind};
    use lazymkv_core::menu;
    use lazymkv_core::naming::NamedPath;
    use lazymkv_core::plan::{DiscDbMatch, Mode};
    use lazymkv_core::recording::Ordered;
    use lazymkv_core::reconcile::Verdicts;
    use lazymkv_core::remembered::{
        AudioOverride, AudioOverrideEntry, Remembered, RememberedTitle, SubtitleOverride, SubtitleOverrideEntry,
        TitleRole,
    };
    use lazymkv_core::review::{Note, ReviewReason};
    use lazymkv_core::review_doc::{REVIEW_FILE, REVIEW_FORMAT};
    use lazymkv_core::robot::parse;
    use lazymkv_core::settings::Settings;
    use lazymkv_core::subtitle::text::{Class, Decision, Role, SubsStreamJson};
    use lazymkv_core::testsupport::{header_json, 
        commentary, level_file_text, programme, raw_file_text, scan_text, search_json, tmdb_movie_json,
    };
    use lazymkv_core::tracks::audio::{Alignment, AudioDrop};
    use lazymkv_core::tracks::subtitle::SubtitleDrop;
    use lazymkv_core::tracks::SubtitleRole;
    use lazymkv_core::verify::ReadError;
    use crate::testutil::{sha1_hex, write, Scratch};
    use serde_json::{json, Value};

    /// Title 0 of a made-up Blu-ray scan: video, English 6-channel and stereo audio, Spanish stereo audio, English
    /// PGS subtitles. An eng-only rip keeps streams 0, 1, 2 and 4; the all selection expects stream 3 too.
    const SCAN: &str = r#"TINFO:0,8,0,"2"
TINFO:0,9,0,"0:10:00"
SINFO:0,0,1,6201,"Video"
SINFO:0,0,6,0,"Mpeg4"
SINFO:0,1,1,6202,"Audio"
SINFO:0,1,3,0,"eng"
SINFO:0,1,6,0,"DTS-HD MA"
SINFO:0,1,14,0,"6"
SINFO:0,2,1,6202,"Audio"
SINFO:0,2,3,0,"eng"
SINFO:0,2,6,0,"DD"
SINFO:0,2,14,0,"2"
SINFO:0,3,1,6202,"Audio"
SINFO:0,3,3,0,"spa"
SINFO:0,3,6,0,"DD"
SINFO:0,3,14,0,"2"
SINFO:0,4,1,6203,"Subtitles"
SINFO:0,4,3,0,"eng"
SINFO:0,4,6,0,"PGS"
"#;

    /// MakeMKV's log of the rip: one made-up message, no MSG:4047 removal.
    const RIP: &str = "MSG:5011,0,0,\"made-up line\",\"made-up line\"\n";

    /// The manifest of test_audio_similarity.py's Report tests (MANIFEST with fc=yes, main=aa, cand=bb): main stream
    /// 1 with a centre channel, candidate 3, different packets.
    const MANIFEST: &str = "# lazymkv audio-levels v2 (experiment 13)\n\
        file=x.mkv bytes=1 seconds=1 frame_ms=20 band_hz=300-3400\n\
        main=1 codec=dts profile=DTS-HD_MA channels=6 layout=5.1(side) language=eng fc=yes frames=1 md5=aa\n\
        cand=3 codec=ac3 profile=- channels=2 layout=stereo language=eng frames=1 md5=bb\n";

    /// Made-up English lines for the OCR fixture (no line of any real subtitle).
    const LINES: [&str; 6] = [
        "The cat and the dog went to the shop.",
        "You know that is not what I said.",
        "We have to go back to the house now.",
        "It was the best day of the year.",
        "He said that you would be there.",
        "What do you want me to do with this.",
    ];
    /// A made-up sound cue, put before every third line of stream 1.
    const CUE: &str = "[DOOR CLOSES]";

    /// mkvmerge -J of the eng-only rip of SCAN: video, the two English audio tracks, the English subtitles; two
    /// chapters, 600 s.
    fn ident_json() -> Value {
        json!({
            "tracks": [
                {"id": 0, "type": "video", "codec": "AVC", "properties": {"language": "und"}},
                {"id": 1, "type": "audio", "codec": "DTS-HD MA", "properties": {"language": "eng", "audio_channels": 6}},
                {"id": 2, "type": "audio", "codec": "AC-3", "properties": {"language": "eng", "audio_channels": 2}},
                {"id": 3, "type": "subtitles", "codec": "HDMV PGS", "properties": {"language": "eng"}}
            ],
            "chapters": [{"num_entries": 2}],
            "container": {"properties": {"duration": 600_000_000_000_i64}}
        })
    }

    /// recs/disc-a: scan.txt, and the rip label eng-only (an ok rip-summary.json naming title 0 and a Windows path to
    /// the eng-only profile, mkvmerge.json, rip.txt). Returns the label folder.
    fn recording(root: &Path) -> PathBuf {
        let rec = root.join("recs/disc-a");
        write(&rec.join("scan.txt"), SCAN);
        let label = rec.join("eng-only");
        let summary = json!({"ok": true, "title": 0, "profile": "C:\\made-up\\eng-only.mmcp.xml"});
        write(&label.join("rip-summary.json"), summary.to_string());
        write(&label.join("mkvmerge.json"), ident_json().to_string());
        write(&label.join("rip.txt"), RIP);
        label
    }

    /// The reconcile report decide must give for the recording: reconcile() itself over the same inputs.
    fn expected_reconcile(rip_shown: &str, selection: Selection) -> Report {
        let ident: MkvmergeIdent = serde_json::from_value(ident_json()).unwrap();
        let rip = RipLog { shown: rip_shown.to_string(), text: RIP };
        reconcile(&parse(SCAN), 0, &ident, selection, Some(rip)).unwrap()
    }

    /// Three folders: audio-levels-20ms-1-3 as audio-levels.ps1 writes it (programme(420, 1) as main-mix.txt and
    /// main-fc.txt, commentary(mix, 7) as ffmpeg's raw output for stream 3), audio-levels-20ms-1-3-4 as git keeps
    /// it (streams.json only), and a first-form folder audio-levels-1-3, which is not a level folder of decide.
    fn level_folders(label: &Path) {
        let (mix, centre) = programme(420, 1);
        let full = label.join("audio-levels-20ms-1-3");
        write(&full.join("manifest.txt"), MANIFEST);
        write(&full.join("main-mix.txt"), level_file_text(&mix));
        write(&full.join("main-fc.txt"), level_file_text(&centre));
        write(&full.join("cand-3.txt"), raw_file_text(&commentary(&mix, 7), 0.02));
        write(&label.join("audio-levels-20ms-1-3-4/streams.json"), "{\"streams\": []}\n");
        write(&label.join("audio-levels-1-3/main-mix.txt"), "-20.0\n");
    }

    /// Two English PGS streams of 40 events 3 s apart (a 3000-byte packet, then a 30-byte clear packet) carrying
    /// LINES in turn, stream 1 with CUE before every third line; their OCR text goes to `text` when given, except
    /// for the streams in `missing`. Returns (file name, bytes) of every sub-<n>.ocr.jsonl written.
    fn subtitles(label: &Path, text: Option<&Path>, missing: &[i64]) -> Vec<(String, Vec<u8>)> {
        let index: Vec<Value> = (0..2_i64)
            .map(|n| {
                json!({"n": n, "track_id": 3 + n, "language": "eng", "codec": "HDMV PGS", "track_name": null,
                       "forced": false, "default": n == 0})
            })
            .collect();
        write(&label.join("subs/index.json"), Value::Array(index).to_string());
        let mut written = Vec::new();
        for n in 0..2_i64 {
            let mut packets = Vec::new();
            let mut jsonl = String::new();
            for k in 0..40_i64 {
                let t = 10.0 + 3.0 * k as f64;
                packets.push(json!({"pts_time": format!("{:.6}", t), "duration_time": "2.000000", "size": "3000"}));
                packets.push(json!({"pts_time": format!("{:.6}", t + 2.0), "duration_time": "N/A", "size": "30"}));
                let mut lines = vec![LINES[(k % 6) as usize]];
                if n == 1 && k % 3 == 0 {
                    lines.insert(0, CUE);
                }
                jsonl.push_str(&json!({"frame": k, "t": t, "pts": t, "lines": lines}).to_string());
                jsonl.push('\n');
            }
            write(&label.join(format!("subs/sub-{}.packets.json", n)), json!({"packets": packets}).to_string());
            if let Some(text) = text {
                if !missing.contains(&n) {
                    let name = format!("sub-{}.ocr.jsonl", n);
                    write(&text.join(&name), &jsonl);
                    written.push((name, jsonl.into_bytes()));
                }
            }
        }
        written
    }

    /// decide_doc over the inputs read from recs/disc-a (named by its path, so printed as recs/disc-a/...) with cwd
    /// `root` and no settings file.
    fn doc_of(root: &Path, label: &str, text: Option<&str>, selection: Option<Selection>) -> Result<DecideDoc, Refused> {
        let ctx = Ctx::for_test(root);
        let rec = resolve_recording(&ctx, None, "recs/disc-a").unwrap();
        read_decide_inputs(&ctx, &rec, label, text.map(Path::new), selection, &PlanOptions::default())
            .map(|inputs| decide_doc(&inputs))
    }

    /// The command with cwd `root` and no environment: (exit code, stdout, stderr).
    fn run_in(root: &Path, args: &[&str]) -> (i32, String, String) {
        let ctx = Ctx::for_test(root);
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let (mut out, mut err): (Vec<u8>, Vec<u8>) = (Vec::new(), Vec::new());
        let code = run(&ctx, &args, &mut out, &mut err);
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    fn candidate(stream: &str, verdict: Verdict) -> CandidateJson {
        CandidateJson {
            stream: stream.to_string(),
            duplicate_of: None,
            verdict,
            not_judged: String::new(),
            cross_language: String::new(),
            before_veto: None,
            measures: None,
            reverse: None,
            swapped: None,
            swapped_verdict: None,
            peer: None,
        }
    }

    /// A level folder's document whose candidates 2, 3, ... have these verdicts.
    fn folder(verdicts: &[Verdict]) -> FolderJson {
        FolderJson {
            folder: "audio-levels-20ms-1-2".to_string(),
            main: Ordered::new(),
            frames: 0,
            dialogue: Dialogue::Mix,
            veto: Veto { holds: Some(false), why: "made-up".to_string() },
            veto_line: String::new(),
            candidates: verdicts.iter().enumerate().map(|(k, v)| candidate(&(k + 2).to_string(), *v)).collect(),
        }
    }

    fn stream(n: i64, decide: Option<Decision>, before_yes: Option<&str>) -> SubsStreamJson {
        SubsStreamJson {
            n,
            tag: "eng".to_string(),
            codec: Some("HDMV PGS".to_string()),
            forced: false,
            events: 40,
            status: "read".to_string(),
            pairing: None,
            m: None,
            decide,
            spec87: None,
            before_yes: before_yes.map(str::to_string),
        }
    }

    fn subs(streams: Vec<SubsStreamJson>) -> SubsJson {
        SubsJson {
            reading: "subs-ocr".to_string(),
            exit_code: 0,
            orig_lang: None,
            streams,
            pairs: Vec::new(),
            text_sha1: Ordered::new(),
        }
    }

    fn decision(role: Role, review: Option<&str>) -> Decision {
        Decision { role, review: review.map(str::to_string), note: None }
    }

    #[test]
    fn audio_reviews_name_reference_unclear_and_commentary_only() {
        assert_eq!(audio_reviews(&folder(&Verdict::ALL)), vec!["audio_reference_unclear", "commentary_detected"]);
        assert_eq!(audio_reviews(&folder(&[Verdict::Commentary])), vec!["commentary_detected"]);
        assert_eq!(audio_reviews(&folder(&[Verdict::CommentaryCrossLanguage])), vec!["commentary_detected"]);
        assert_eq!(
            audio_reviews(&folder(&[Verdict::ReferenceUnclear, Verdict::ReferenceUnclear])),
            vec!["audio_reference_unclear"]
        );
        let notes = [
            Verdict::Duplicate,
            Verdict::AdPattern,
            Verdict::NoteCommentary,
            Verdict::NoteAd,
            Verdict::Keep,
            Verdict::NotJudged,
        ];
        assert!(audio_reviews(&folder(&notes)).is_empty());
        assert!(audio_reviews(&folder(&[])).is_empty());
    }

    #[test]
    fn subtitle_reviews_come_from_a_decision_review_or_a_before_yes_review() {
        assert!(subtitle_reviews(&subs(vec![])).is_empty());
        assert!(subtitle_reviews(&subs(vec![stream(0, None, None)])).is_empty());
        let plain = stream(0, Some(decision(Role::Regular, None)), Some("regular"));
        assert!(subtitle_reviews(&subs(vec![plain.clone()])).is_empty());
        let reviewed = stream(1, Some(decision(Role::Keep, Some("subtitle_ambiguous"))), Some("sdh"));
        assert_eq!(subtitle_reviews(&subs(vec![plain, reviewed])), vec!["subtitle_ambiguous"]);
        let today = stream(0, Some(decision(Role::Keep, None)), Some("keep (review)"));
        assert_eq!(subtitle_reviews(&subs(vec![today])), vec!["subtitle_ambiguous"]);
        let disagrees = stream(0, Some(decision(Role::Sdh, None)), Some("regular (review: subtitle_text_disagrees)"));
        assert_eq!(subtitle_reviews(&subs(vec![disagrees])), vec!["subtitle_ambiguous"]);
    }

    #[test]
    fn the_text_folder_is_the_reading_under_slug_and_label_first_then_the_folder_itself() {
        let tmp = Scratch::new("reading");
        let root = tmp.0.clone();
        fs::create_dir_all(root.join("text/disc-a/eng-only/subs-ocr")).unwrap();
        fs::create_dir_all(root.join("ocr-copy")).unwrap();
        assert_eq!(
            reading_folder(&root.join("text"), "disc-a", "eng-only"),
            Some((root.join("text/disc-a/eng-only/subs-ocr"), "subs-ocr".to_string()))
        );
        assert_eq!(
            reading_folder(&root.join("text"), "disc-a", "all-tracks"),
            Some((root.join("text"), "text".to_string()))
        );
        assert_eq!(
            reading_folder(&root.join("ocr-copy"), "disc-a", "eng-only"),
            Some((root.join("ocr-copy"), "ocr-copy".to_string()))
        );
        assert_eq!(reading_folder(&root.join("absent"), "disc-a", "eng-only"), None);
    }

    #[test]
    fn a_rip_label_gives_reconcile_audio_subtitles_and_reviews_in_one_document() {
        let tmp = Scratch::new("full");
        let root = tmp.0.clone();
        let label = recording(&root);
        level_folders(&label);
        let written = subtitles(&label, Some(&root.join("text/disc-a/eng-only/subs-ocr")), &[]);
        let doc = doc_of(&root, "eng-only", Some("text"), None).unwrap();
        assert_eq!((doc.slug.as_str(), doc.label.as_str()), ("disc-a", "eng-only"));
        // Title 0 and the eng selection come from the summary; rip.txt is the log beside mkvmerge.json.
        assert_eq!(doc.reconcile, expected_reconcile("recs/disc-a/eng-only/rip.txt", Selection::Eng));
        assert_eq!(
            doc.reconcile.verdicts,
            Verdicts { count: true, order: true, video: true, chapters: true, duration: true }
        );
        assert_eq!(doc.reconcile.exit_code, 0);
        // The two audio-levels-20ms-* folders in PathKey order; the first-form folder is not one.
        assert_eq!(doc.audio.len(), 2);
        match &doc.audio[0] {
            AudioEntry::Results(folder) => {
                assert_eq!(folder.folder, "audio-levels-20ms-1-3");
                assert_eq!(folder.frames, 21000);
                assert_eq!(folder.dialogue, Dialogue::Fc);
                assert_eq!(
                    folder.veto,
                    Veto { holds: None, why: "not checked: the folder has no streams.json".to_string() }
                );
                let verdicts: Vec<(&str, Verdict)> =
                    folder.candidates.iter().map(|c| (c.stream.as_str(), c.verdict)).collect();
                assert_eq!(verdicts, [("3", Verdict::Commentary)]);
            }
            other => panic!("audio-levels-20ms-1-3 was not analysed: {:?}", other),
        }
        assert_eq!(
            doc.audio[1],
            AudioEntry::Skipped {
                folder: "audio-levels-20ms-1-3-4".to_string(),
                skipped: "disc-a/eng-only/audio-levels-20ms-1-3-4: its level files are not here (git keeps only \
                          streams.json): pull the recording or copy the folder from the dataset share"
                    .to_string(),
            }
        );
        // The subtitles, read from <text>/disc-a/eng-only/subs-ocr/.
        let subs = match &doc.subtitles {
            SubtitleEntry::Results(subs) => subs,
            other => panic!("the subtitles were not read: {:?}", other),
        };
        assert_eq!((subs.reading.as_str(), subs.exit_code, subs.orig_lang.as_deref()), ("subs-ocr", 0, None));
        let both = Decision {
            role: Role::Keep,
            review: Some("subtitle_ambiguous".to_string()),
            note: Some("some SDH markers (14 events, 0 sound-only, 14 naming a sound)".to_string()),
        };
        let pairing = Some("text by order, 40 frames with text, 0 unmatched");
        let rows: Vec<_> = subs
            .streams
            .iter()
            .map(|s| {
                (
                    s.n,
                    s.status.as_str(),
                    s.pairing.as_deref(),
                    s.m.as_ref().map(|m| m.class),
                    s.decide.clone(),
                    s.spec87.as_deref(),
                    s.before_yes.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            vec![
                (0, "read", pairing, Some(Class::Regular), Some(both.clone()), Some("sdh"),
                 Some("sdh (review: subtitle_text_disagrees)")),
                (1, "read", pairing, Some(Class::Unclear), Some(both), Some("regular"),
                 Some("regular (review: subtitle_text_disagrees)")),
            ]
        );
        assert_eq!(subs.pairs.len(), 1);
        let hashes: Vec<(String, String)> = subs.text_sha1.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
        let expected: Vec<(String, String)> =
            written.iter().map(|(name, bytes)| (name.clone(), sha1_hex(bytes))).collect();
        assert_eq!(hashes, expected);
        // commentary from the audio, subtitle_ambiguous from the subtitles.
        assert_eq!(doc.reviews, ["commentary_detected", "subtitle_ambiguous"]);
    }

    #[test]
    fn the_document_is_printed_as_json_with_indent_1_and_the_key_order_of_decide_doc() {
        let tmp = Scratch::new("printed");
        let root = tmp.0.clone();
        let label = recording(&root);
        write(&label.join("audio-levels-20ms-1-3-4/streams.json"), "{\"streams\": []}\n");
        let (code, out, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(
            out.starts_with(concat!(
                "{\n",
                " \"slug\": \"disc-a\",\n",
                " \"label\": \"eng-only\",\n",
                " \"reconcile\": {\n",
                "  \"title\": 0,\n",
                "  \"selection\": \"eng\",\n",
                "  \"rip_log\": \"recs/disc-a/eng-only/rip.txt\",\n",
                "  \"want\": [\n",
                "   {\n",
                "    \"stream\": 0,\n",
                "    \"type\": \"video\",\n"
            )),
            "{}",
            out
        );
        // decide's own sections are printed as they always were; the plan and decision sections follow (RP14).
        assert!(
            out.contains(concat!(
                " \"audio\": [\n",
                "  {\n",
                "   \"folder\": \"audio-levels-20ms-1-3-4\",\n",
                "   \"skipped\": \"disc-a/eng-only/audio-levels-20ms-1-3-4: its level files are not here (git keeps ",
                "only streams.json): pull the recording or copy the folder from the dataset share\"\n",
                "  }\n",
                " ],\n",
                " \"subtitles\": {\n",
                "  \"skipped\": \"no OCR text (give --text DIR or LAZYMKV_OCR_TEXT)\"\n",
                " },\n",
                " \"reviews\": [],\n",
                " \"plan\": {\n"
            )),
            "{}",
            out
        );
        assert!(out.ends_with("\n }\n}\n"), "{}", out);
        let value: Value = serde_json::from_str(&out).unwrap();
        let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys, ["slug", "label", "reconcile", "audio", "subtitles", "reviews", "plan", "decision"]);
        let expected = expected_reconcile("recs/disc-a/eng-only/rip.txt", Selection::Eng);
        assert_eq!(value["reconcile"], serde_json::to_value(&expected).unwrap());
        let back: DecideDoc = serde_json::from_str(&out).unwrap();
        assert_eq!(back.reconcile, expected);
        assert_eq!(back.subtitles, SubtitleEntry::Skipped { skipped: "no OCR text (give --text DIR or LAZYMKV_OCR_TEXT)".to_string() });
    }

    #[test]
    fn a_level_folder_without_its_series_or_with_a_wrong_manifest_is_skipped_with_the_reason() {
        let tmp = Scratch::new("audio-skips");
        let root = tmp.0.clone();
        let label = recording(&root);
        write(&label.join("audio-levels-20ms-1-2/manifest.txt"), "# made-up first line\nframe_ms=20\n");
        write(&label.join("audio-levels-20ms-1-2-3/streams.json"), "{\"streams\": []}\n");
        write(&label.join("audio-levels-20ms-1-2-3-4/command.txt"), "made-up\n");
        let doc = doc_of(&root, "eng-only", None, None).unwrap();
        let again = "this folder cannot be analysed: measure the title again with the new audio-levels.ps1, which \
                     writes audio-levels-20ms-<main>-<candidates>";
        assert_eq!(
            doc.audio,
            vec![
                AudioEntry::Skipped {
                    folder: "audio-levels-20ms-1-2".to_string(),
                    skipped: format!(
                        "recs/disc-a/eng-only/audio-levels-20ms-1-2: manifest.txt does not begin with \
                         '# lazymkv audio-levels v2'; {}",
                        again
                    ),
                },
                AudioEntry::Skipped {
                    folder: "audio-levels-20ms-1-2-3".to_string(),
                    skipped: "disc-a/eng-only/audio-levels-20ms-1-2-3: its level files are not here (git keeps \
                              only streams.json): pull the recording or copy the folder from the dataset share"
                        .to_string(),
                },
                AudioEntry::Skipped {
                    folder: "audio-levels-20ms-1-2-3-4".to_string(),
                    skipped: format!(
                        "recs/disc-a/eng-only/audio-levels-20ms-1-2-3-4: no manifest.txt, so it was not written by \
                         the new audio-levels.ps1 (the first measurement's folders, audio-levels-<main>-<cand>, \
                         hold 100 ms full-band levels); {}",
                        again
                    ),
                },
            ]
        );
        assert!(doc.reviews.is_empty());
        assert_eq!(doc.reconcile.exit_code, 0);
    }

    #[test]
    fn without_ocr_text_for_the_title_the_subtitles_are_skipped_with_the_reason() {
        let tmp = Scratch::new("subtitle-skips");
        let root = tmp.0.clone();
        let label = recording(&root);
        // No --text and no LAZYMKV_OCR_TEXT.
        let doc = doc_of(&root, "eng-only", None, None).unwrap();
        assert_eq!(
            doc.subtitles,
            SubtitleEntry::Skipped { skipped: "no OCR text (give --text DIR or LAZYMKV_OCR_TEXT)".to_string() }
        );
        // --text names no folder.
        let doc = doc_of(&root, "eng-only", Some("absent"), None).unwrap();
        let skipped = format!("no OCR text: {} (give --text DIR or LAZYMKV_OCR_TEXT)", root.join("absent").display());
        assert_eq!(doc.subtitles, SubtitleEntry::Skipped { skipped });
        // A text folder, but the label has no subs/index.json: subtitle_text.py's "cannot read the input".
        fs::create_dir_all(root.join("ocr-copy")).unwrap();
        let doc = doc_of(&root, "eng-only", Some("ocr-copy"), None).unwrap();
        assert_eq!(
            doc.subtitles,
            SubtitleEntry::Skipped {
                skipped: "cannot read the input: [Errno 2] No such file or directory: \
                          'recs/disc-a/eng-only/subs/index.json'"
                    .to_string(),
            }
        );
        // The streams are probed, but the text folder holds no sub-<n>.ocr.jsonl of them.
        subtitles(&label, Some(&root.join("elsewhere")), &[]);
        let doc = doc_of(&root, "eng-only", Some("ocr-copy"), None).unwrap();
        let skipped = format!(
            "no sub-<n>.ocr.jsonl in {} for the streams of recs/disc-a/eng-only/subs/index.json",
            root.join("ocr-copy").display()
        );
        assert_eq!(doc.subtitles, SubtitleEntry::Skipped { skipped });
        // An English bitmap stream without its text: subtitle_text.py's input error, one line per stream.
        subtitles(&label, Some(&root.join("ocr-copy")), &[1]);
        let doc = doc_of(&root, "eng-only", Some("ocr-copy"), None).unwrap();
        let skipped = format!(
            "stream s1 eng: no OCR text (no sub-1.ocr.jsonl in {}); read it with ocr-subs.ps1",
            root.join("ocr-copy").display()
        );
        assert_eq!(doc.subtitles, SubtitleEntry::Skipped { skipped });
        assert!(doc.reviews.is_empty());
        assert_eq!(doc.reconcile.exit_code, 0);
    }

    #[test]
    fn a_reconcile_verdict_no_exits_1_and_the_document_is_still_printed() {
        let tmp = Scratch::new("verdict-no");
        let root = tmp.0.clone();
        recording(&root);
        // --selection all overrides the eng-only profile: the scan's Spanish stream is then expected.
        let (code, out, err) = run_in(&root, &["recs/disc-a", "eng-only", "--selection", "all"]);
        assert_eq!((code, err.as_str()), (1, ""));
        let doc: DecideDoc = serde_json::from_str(&out).unwrap();
        assert_eq!(doc.reconcile, expected_reconcile("recs/disc-a/eng-only/rip.txt", Selection::All));
        assert_eq!(
            doc.reconcile.verdicts,
            Verdicts { count: false, order: false, video: true, chapters: true, duration: true }
        );
        assert_eq!(doc.reconcile.exit_code, 1);
    }

    #[test]
    fn a_folder_that_is_not_a_rip_label_exits_2_with_its_reason() {
        let tmp = Scratch::new("not-a-rip-label");
        let root = tmp.0.clone();
        let label = recording(&root);
        // A folder named golden holding what a rip label holds is still not one (Review Focus 2).
        for name in ["rip-summary.json", "mkvmerge.json", "rip.txt"] {
            write(&root.join("recs/disc-a/golden").join(name), fs::read(label.join(name)).unwrap());
        }
        write(&root.join("recs/disc-a/no-file/rip-summary.json"), "{\"ok\": true, \"title\": 0}");
        write(&root.join("recs/disc-a/failed/rip-summary.json"), "{\"ok\": false, \"title\": 0}");
        write(&root.join("recs/disc-a/failed/mkvmerge.json"), ident_json().to_string());
        let cases = [
            ("golden", "golden: the folder name golden is reserved for goldens; it is not a rip label"),
            ("no-file", "no-file: no header.json or mkvmerge.json"),
            ("failed", "failed: no rip-summary.json or extract-summary.json saying ok"),
            ("nowhere", "nowhere: no rip-summary.json or extract-summary.json saying ok"),
        ];
        for (name, why) in cases {
            let (code, out, err) = run_in(&root, &["recs/disc-a", name]);
            assert_eq!(
                (code, out.as_str(), err),
                (2, "", format!("lazymkv-dev decide: error: {}\n", why)),
                "{}",
                name
            );
        }
    }

    #[test]
    fn a_rip_with_ffprobes_header_is_decided_as_one_with_mkvmerges() {
        let tmp = Scratch::new("new-header");
        let root = tmp.0.clone();
        let label = recording(&root);
        let old = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!((old.0, old.2.as_str()), (0, ""));
        write(&label.join("header.json"), header_json(&ident_json().to_string()));
        fs::remove_file(label.join("mkvmerge.json")).unwrap();
        assert_eq!(run_in(&root, &["recs/disc-a", "eng-only"]), old);
        // A new header that cannot be read is said to be so; an old one beside it does not stand in.
        write(&label.join("header.json"), "{}");
        write(&label.join("mkvmerge.json"), ident_json().to_string());
        let (code, _, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        let why = "lazymkv-dev decide: error: recs/disc-a/eng-only/header.json: the header holds no chapter list\n";
        assert_eq!((code, err.as_str()), (2, why));
    }

    #[test]
    fn an_unreadable_scan_or_mkvmerge_json_or_a_title_the_scan_lacks_exits_2() {
        let tmp = Scratch::new("unreadable");
        let root = tmp.0.clone();
        let label = recording(&root);
        write(&label.join("mkvmerge.json"), "{");
        let (code, out, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (
                2,
                "",
                "lazymkv-dev decide: error: recs/disc-a/eng-only/mkvmerge.json: EOF while parsing an object at line 1 \
                 column 1\n"
            )
        );
        write(&label.join("mkvmerge.json"), ident_json().to_string());
        write(&label.join("rip-summary.json"), "{\"ok\": true, \"title\": 7}");
        let (code, _, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!((code, err.as_str()), (2, "lazymkv-dev decide: error: the scan lists no title 7\n"));
        write(&label.join("rip-summary.json"), "{\"ok\": true, \"title\": -1}");
        let (code, _, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!((code, err.as_str()), (2, "lazymkv-dev decide: error: the scan lists no title -1\n"));
        write(&label.join("rip-summary.json"), "{\"ok\": true, \"title\": 0}");
        fs::remove_file(root.join("recs/disc-a/scan.txt")).unwrap();
        let (code, _, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!(
            (code, err.as_str()),
            (2, "lazymkv-dev decide: error: [Errno 2] No such file or directory: 'recs/disc-a/scan.txt'\n")
        );
    }

    #[test]
    fn rec_names_the_rip_label_folder_and_gives_the_same_document() {
        let tmp = Scratch::new("rec");
        let root = tmp.0.clone();
        recording(&root);
        let (code, by_slug, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!((code, err.as_str()), (0, ""));
        for rec in ["recs/disc-a/eng-only", "recs/disc-a/eng-only/", "./recs//disc-a/eng-only"] {
            let (code, out, err) = run_in(&root, &["--rec", rec]);
            assert_eq!((code, out.as_str(), err.as_str()), (0, by_slug.as_str(), ""), "{}", rec);
        }
        let (code, out, err) = run_in(&root, &["--rec", "recs/disc-a/nope"]);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (2, "", "lazymkv-dev decide: error: --rec recs/disc-a/nope: no such folder\n")
        );
    }

    #[test]
    fn argument_errors_are_reported_as_argparse_reports_them() {
        let tmp = Scratch::new("arguments");
        let root = tmp.0.clone();
        let usage = "usage: lazymkv-dev decide (<slug> <label> | --rec DIR) [--text DIR] [--selection all|eng] \
                     [--settings FILE] [--tmdb-search FILE] [--tmdb-record FILE] [--remembered FILE] \
                     [--overrides FILE] [--again FILE] [--menu MAP] [--evidence DIR] [--sessions FILE] \
                     [--planned FILE] [--folder FILE]\n";
        let cases: [(&[&str], &str); 9] = [
            (&[], "the following arguments are required: slug, label"),
            (&["recs/disc-a"], "the following arguments are required: label"),
            (&["recs/disc-a", "eng-only", "extra"], "unrecognized arguments: extra"),
            (&["recs/disc-a", "eng-only", "--bogus"], "unrecognized arguments: --bogus"),
            (&["--rec", "recs/disc-a/eng-only", "recs/disc-a"], "argument --rec: not allowed with argument slug"),
            (
                &["recs/disc-a", "eng-only", "--selection", "both"],
                "argument --selection: invalid choice: 'both' (choose from 'all', 'eng')",
            ),
            (&["recs/disc-a", "eng-only", "--text"], "argument --text: expected one argument"),
            (&["recs/disc-a", "eng-only", "--settings"], "argument --settings: expected one argument"),
            (&["recs/disc-a", "eng-only", "--tmdb-record"], "argument --tmdb-record: expected one argument"),
        ];
        for (args, message) in cases {
            let (code, out, err) = run_in(&root, args);
            assert_eq!(
                (code, out.as_str(), err),
                (2, "", format!("{}lazymkv-dev decide: error: {}\n", usage, message)),
                "{:?}",
                args
            );
        }
        let (code, out, err) = run_in(&root, &["-h"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.starts_with(usage), "{}", out);
        assert!(out.contains("  --rec DIR "), "{}", out);
        assert!(out.contains("  --remembered FILE "), "{}", out);
        assert!(out.contains("  --overrides FILE "), "{}", out);
        assert!(out.contains("  --menu MAP "), "{}", out);
    }

    #[test]
    fn a_slug_is_read_under_the_evidence_clone_or_exits_3_without_it() {
        let tmp = Scratch::new("slug");
        let root = tmp.0.clone();
        write(&root.join("Cargo.toml"), "[workspace]\nmembers = []\n");
        let (code, out, err) = run_in(&root, &["disc-a", "eng-only"]);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (
                3,
                "",
                "corpus/owner: no such folder; the evidence repository lazymkv-evidence is not cloned there \
                 (git clone https://github.com/krcm0209/lazymkv-evidence corpus/owner)\n"
            )
        );
        let (code, _, err) = run_in(&root, &["disc-a", "eng-only", "--evidence", "elsewhere"]);
        assert_eq!(
            (code, err.as_str()),
            (
                3,
                "elsewhere: no such folder; the evidence repository lazymkv-evidence is not cloned there \
                 (git clone https://github.com/krcm0209/lazymkv-evidence elsewhere)\n"
            )
        );
        // With the clone, a slug is a folder under it and every path prints under corpus/owner.
        recording(&root);
        fs::create_dir_all(root.join("corpus/owner")).unwrap();
        fs::rename(root.join("recs/disc-a"), root.join("corpus/owner/disc-a")).unwrap();
        let (code, out, err) = run_in(&root, &["disc-a", "eng-only"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let doc: DecideDoc = serde_json::from_str(&out).unwrap();
        assert_eq!(doc.reconcile.rip_log.as_deref(), Some("corpus/owner/disc-a/eng-only/rip.txt"));
        let (code, _, err) = run_in(&root, &["disc-z", "eng-only"]);
        assert_eq!(
            (code, err.as_str()),
            (2, "corpus/owner/disc-z: no such recording (neither a recording folder nor a slug under corpus/owner)\n")
        );
    }

    /// recs/disc-b's streams as (attribute, value) pairs (spec 9.4: 1 the kind, 2 the name, 3 the language, 5 to 7 the
    /// codec, 13 the bit rate, 14 the channels, 17 and 18 the sample rate and size, 19 the video size, 22 the flags, 30
    /// the tree text, 40 the layout), with the values of the Office's title 1 in
    /// corpus/owner/the-office-2005-s3d3-bluray/scan.txt.
    const B_VIDEO: &[(u32, &str)] =
        &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (6, "Mpeg4"), (7, "Mpeg4 AVC High@L4.1"), (19, "1920x1080"), (22, "0")];
    const B_HD_MA: &[(u32, &str)] = &[
        (1, "Audio"),
        (2, "Surround 5.1"),
        (3, "eng"),
        (5, "A_DTS"),
        (6, "DTS-HD MA"),
        (7, "DTS-HD Master Audio"),
        (14, "6"),
        (17, "48000"),
        (18, "24"),
        (22, "1024"),
        (40, "5.1(side)"),
    ];
    const B_CORE: &[(u32, &str)] = &[
        (1, "Audio"),
        (2, "Surround 5.1"),
        (3, "eng"),
        (5, "A_DTS"),
        (6, "DTS"),
        (7, "DTS"),
        (13, "1.5 Mb/s"),
        (14, "6"),
        (17, "48000"),
        (22, "2304"),
        (40, "5.1(side)"),
    ];
    const B_PGS: &[(u32, &str)] =
        &[(1, "Subtitles"), (3, "eng"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles"), (22, "0")];
    const B_FORCED_ONLY: &[(u32, &str)] = &[
        (1, "Subtitles"),
        (3, "eng"),
        (5, "S_HDMV/PGS"),
        (6, "PGS"),
        (7, "HDMV PGS Subtitles"),
        (22, "6144"),
        (30, "PGS English  (forced only)"),
    ];
    const B_STEREO: &[(u32, &str)] = &[
        (1, "Audio"),
        (2, "Stereo"),
        (3, "eng"),
        (5, "A_AC3"),
        (6, "DD"),
        (7, "Dolby Digital"),
        (13, "192 Kb/s"),
        (14, "2"),
        (17, "48000"),
        (22, "0"),
        (40, "stereo"),
    ];
    /// Title 0: 00800.mpls, 50 minutes, 5 chapters, one segment; title 1: 00801.mpls, 3 minutes, 1 chapter.
    const B_TITLE_0: &[(u32, &str)] =
        &[(2, "Made Up Film"), (8, "5"), (9, "0:50:00"), (11, "6000000000"), (16, "00800.mpls"), (25, "1"), (26, "1")];
    const B_TITLE_1: &[(u32, &str)] =
        &[(8, "1"), (9, "0:03:00"), (11, "300000000"), (16, "00801.mpls"), (25, "1"), (26, "2")];
    const B_STREAMS_0: &[(u32, &[(u32, &str)])] = &[
        (0, B_VIDEO),
        (1, B_HD_MA),
        (2, B_CORE),
        (3, B_HD_MA),
        (4, B_CORE),
        (5, B_PGS),
        (6, B_FORCED_ONLY),
    ];
    const B_STREAMS_1: &[(u32, &[(u32, &str)])] = &[(0, B_VIDEO), (1, B_STEREO)];
    /// Two made-up packet MD5s (ruling RP21): TWIN_A for the twin tracks 1 and 3, TWIN_B for their cores 2 and 4.
    const TWIN_A: &str = "0123456789abcdef0123456789abcdef";
    const TWIN_B: &str = "fedcba9876543210fedcba9876543210";

    /// recs/disc-b's scan.txt: CINFO 1 (a Blu-ray), 2 and 32 (the name and the volume label), then the two titles.
    fn disc_b_scan() -> String {
        scan_text(
            &[(1, "Blu-ray disc"), (2, "Made Up Film"), (32, "MADE_UP_FILM")],
            &[(0, B_TITLE_0, B_STREAMS_0), (1, B_TITLE_1, B_STREAMS_1)],
        )
    }

    /// mkvmerge -J of a rip of recs/disc-b: `tracks` as (type, codec, audio channels) with ids 0, 1, 2 and on, every
    /// track English but the video ("und"); one chapter edition of `chapters` entries; the container's duration.
    fn ident_b(tracks: &[(&str, &str, Option<i64>)], chapters: i64, duration_ns: i64) -> String {
        let tracks: Vec<Value> = tracks
            .iter()
            .enumerate()
            .map(|(id, (kind, codec, channels))| {
                let mut properties = json!({"language": if *kind == "video" { "und" } else { "eng" }});
                if let Some(channels) = channels {
                    properties["audio_channels"] = json!(channels);
                }
                json!({"id": id, "type": kind, "codec": codec, "properties": properties})
            })
            .collect();
        json!({
            "tracks": tracks,
            "chapters": [{"num_entries": chapters}],
            "container": {"properties": {"duration": duration_ns}}
        })
        .to_string()
    }

    /// ffprobe-streams.json of a rip of recs/disc-b: the video (index 0), one DTS stream per profile, then `subtitles`
    /// PGS streams, indexed in file order.
    fn ffprobe_b(profiles: &[&str], subtitles: usize) -> String {
        let mut streams = vec![json!({"index": 0, "codec_type": "video", "codec_name": "h264", "profile": "High"})];
        for (k, profile) in profiles.iter().enumerate() {
            streams.push(
                json!({"index": k + 1, "codec_type": "audio", "codec_name": "dts", "profile": profile, "channels": 6}),
            );
        }
        for k in 0..subtitles {
            let index = profiles.len() + 1 + k;
            streams.push(json!({"index": index, "codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle"}));
        }
        json!({"streams": streams}).to_string()
    }

    /// A level folder's manifest.txt as audio-levels.ps1 writes it: the format line, the file line, then one line per
    /// (role "main" or "cand", ffprobe stream, packet MD5).
    fn manifest_b(lines: &[(&str, u32, &str)]) -> String {
        let mut text = String::from(
            "# lazymkv audio-levels v2 (experiment 13)\nfile=title_t00.mkv bytes=1 seconds=1 frame_ms=20 band_hz=300-3400\n",
        );
        for (role, stream, md5) in lines {
            text.push_str(&format!(
                "{role}={stream} codec=dts channels=6 layout=5.1(side) language=eng frames=1 md5={md5}\n"
            ));
        }
        text
    }

    /// MakeMKV's line for an empty forced-only track it removed, at output index `index` (spec 6.2 step 7, 9.4).
    fn removal(index: u32) -> String {
        format!(
            "MSG:4047,16,3,\"AV sync issue in stream {index} at 0:00:00 : Forced subtitles track #{index} turned out to \
             be empty and was removed from output file\",\"AV sync issue in stream %1 at %2 : %3\",\"{index}\",\
             \"0:00:00\",\"Forced subtitles track #{index} turned out to be empty and was removed from output file\"\n"
        )
    }

    /// The label's subs/: index.json with one English PGS stream per file track of `track_ids`, n 0, 1 and on in that
    /// order, and each stream's 40 events 3 s apart, each a 3000-byte packet followed by a 30-byte clear packet.
    fn subs_b(label: &Path, track_ids: &[i64]) {
        let index: Vec<Value> = track_ids
            .iter()
            .enumerate()
            .map(|(n, track_id)| {
                json!({"n": n, "track_id": track_id, "language": "eng", "codec": "HDMV PGS", "track_name": null,
                       "forced": false, "default": false})
            })
            .collect();
        write(&label.join("subs/index.json"), Value::Array(index).to_string());
        let mut packets = Vec::new();
        for k in 0..40_i64 {
            let t = 10.0 + 3.0 * k as f64;
            packets.push(json!({"pts_time": format!("{:.6}", t), "duration_time": "2.000000", "size": "3000"}));
            packets.push(json!({"pts_time": format!("{:.6}", t + 2.0), "duration_time": "N/A", "size": "30"}));
        }
        for n in 0..track_ids.len() {
            write(&label.join(format!("subs/sub-{n}.packets.json")), json!({"packets": packets}).to_string());
        }
    }

    /// recs/disc-b under `root`: scan.txt and the rip labels all-tracks (title 0, every stream), eng-only (title 0, the
    /// eng profile) and extra (title 1).
    fn disc_b(root: &Path) {
        let rec = root.join("recs/disc-b");
        write(&rec.join("scan.txt"), disc_b_scan());
        let summary = |title: i64, profile: &str| {
            json!({"ok": true, "title": title, "profile": format!("C:\\made-up\\{profile}")}).to_string()
        };
        let video = ("video", "AVC/H.264/MPEG-4p10", None);
        let hd_ma = ("audio", "DTS-HD Master Audio", Some(6));
        let core = ("audio", "DTS", Some(6));
        let pgs = ("subtitles", "HDMV PGS", None);

        let all = rec.join("all-tracks");
        write(&all.join("rip-summary.json"), summary(0, "all-tracks.mmcp.xml"));
        write(&all.join("mkvmerge.json"), ident_b(&[video, hd_ma, core, hd_ma, core, pgs], 5, 3_000_500_000_000));
        write(&all.join("rip.txt"), removal(6));
        write(&all.join("ffprobe-streams.json"), ffprobe_b(&["DTS-HD MA", "DTS", "DTS-HD MA", "DTS"], 1));
        write(
            &all.join("audio-levels-20ms-1-2-3-4/manifest.txt"),
            manifest_b(&[("main", 1, TWIN_A), ("cand", 2, TWIN_B), ("cand", 3, TWIN_A), ("cand", 4, TWIN_B)]),
        );
        subs_b(&all, &[5]);

        let eng = rec.join("eng-only");
        write(&eng.join("rip-summary.json"), summary(0, "eng-only.mmcp.xml"));
        write(&eng.join("mkvmerge.json"), ident_b(&[video, hd_ma, hd_ma, pgs], 5, 3_000_500_000_000));
        write(&eng.join("rip.txt"), removal(4));
        write(&eng.join("ffprobe-streams.json"), ffprobe_b(&["DTS-HD MA", "DTS-HD MA"], 1));
        write(&eng.join("audio-levels-20ms-1-2/manifest.txt"), manifest_b(&[("main", 1, TWIN_A), ("cand", 2, TWIN_A)]));
        subs_b(&eng, &[3]);

        let extra = rec.join("extra");
        write(&extra.join("rip-summary.json"), summary(1, "all-tracks.mmcp.xml"));
        write(&extra.join("mkvmerge.json"), ident_b(&[video, ("audio", "AC-3", Some(2))], 1, 180_200_000_000));
        write(&extra.join("rip.txt"), RIP);
    }

    /// recs/disc-b's rip label forced-kept under `root` (title 0, every stream): MakeMKV kept the derived forced-only
    /// stream 6, so the file holds two English subtitle streams (file tracks 5 and 6, both with events) and 6.4 step 10
    /// runs (`step10_runs`).
    fn forced_kept(root: &Path) {
        let label = root.join("recs/disc-b/forced-kept");
        let summary = json!({"ok": true, "title": 0, "profile": "C:\\made-up\\all-tracks.mmcp.xml"}).to_string();
        write(&label.join("rip-summary.json"), summary);
        let tracks = [
            ("video", "AVC/H.264/MPEG-4p10", None),
            ("audio", "DTS-HD Master Audio", Some(6)),
            ("audio", "DTS", Some(6)),
            ("audio", "DTS-HD Master Audio", Some(6)),
            ("audio", "DTS", Some(6)),
            ("subtitles", "HDMV PGS", None),
            ("subtitles", "HDMV PGS", None),
        ];
        write(&label.join("mkvmerge.json"), ident_b(&tracks, 5, 3_000_500_000_000));
        write(&label.join("rip.txt"), RIP);
        write(&label.join("ffprobe-streams.json"), ffprobe_b(&["DTS-HD MA", "DTS", "DTS-HD MA", "DTS"], 2));
        write(
            &label.join("audio-levels-20ms-1-2-3-4/manifest.txt"),
            manifest_b(&[("main", 1, TWIN_A), ("cand", 2, TWIN_B), ("cand", 3, TWIN_A), ("cand", 4, TWIN_B)]),
        );
        subs_b(&label, &[5, 6]);
    }

    /// decide_doc over the inputs read from recs/disc-b (named by its path) with cwd `root`, no OCR text, the
    /// profile's selection and no settings file (spec 14's defaults).
    fn doc_b(root: &Path, label: &str) -> DecideDoc {
        let ctx = Ctx::for_test(root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        decide_doc(&read_decide_inputs(&ctx, &rec, label, None, None, &PlanOptions::default()).unwrap())
    }

    /// The decision section's document; panics with the reason when it was skipped.
    fn results_of(entry: &DecisionEntry) -> &DecisionDoc {
        match entry {
            DecisionEntry::Results(found) => found,
            DecisionEntry::Skipped { skipped } => panic!("the decision was skipped: {skipped}"),
        }
    }

    /// The kept subtitle tracks as (scan stream, role, events).
    fn kept_subtitles(decision: &FileDecision) -> Vec<(u32, SubtitleRole, Option<usize>)> {
        decision.subtitles.kept.iter().map(|track| (track.stream, track.role, track.events)).collect()
    }

    /// The scan streams of the final file's tracks, in order (8.10).
    fn layout_streams(decision: &FileDecision) -> Vec<u32> {
        decision.layout.tracks.iter().map(|track| track.stream).collect()
    }

    #[test]
    fn the_plan_section_is_lazymkv_dev_plans_document_for_the_recording() {
        let tmp = Scratch::new("plan-section");
        let root = tmp.0.clone();
        disc_b(&root);
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let inputs = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &PlanOptions::default()).unwrap();
        let doc = decide_doc(&inputs);
        let expected = plan_doc(&ctx, &PlanSource::Recording(&rec), &PlanOptions::default()).unwrap();
        assert_eq!(doc.plan, PlanEntry::Results(expected.clone()));
        // decide plans with spec 14's defaults.
        assert_eq!(expected.settings, Settings::default());
        // Spec 8.1 step 6 (no lookup recorded), 8.2 (a movie by default), 8.3 rule 3.5 (one rival at 0.85), 6.1 step 5's
        // mode at 0.85, spec 5's title key.
        let plan = &expected.plan;
        assert_eq!((plan.identity.step, plan.identity_confidence, plan.identity.tmdb), (IdentityStep::Nothing, 0.0, None));
        assert_eq!(plan.kind, Kind::Movie);
        let titles: Vec<(u32, &str)> = plan.titles.iter().map(|planned| (planned.title, planned.key.as_str())).collect();
        assert_eq!(titles, [(0, "t00-00800")]);
        assert_eq!((plan.title_confidence, plan.mode), (0.85, Mode::Direct));
        assert_eq!(plan.reviews, [ReviewReason::IdentityUnknown]);
    }

    #[test]
    fn the_decision_maps_the_rips_files_onto_the_scan_streams() {
        let tmp = Scratch::new("decision-facts");
        let root = tmp.0.clone();
        disc_b(&root);
        let doc = doc_b(&root, "all-tracks");
        let all = results_of(&doc.decision);
        assert_eq!(all.title_key, "t00-00800");
        assert!(all.verify.ok, "{:?}", all.verify.mismatches);
        // Every selected stream but the removed forced-only one is in the file, track id = position.
        let pairs: Vec<(u32, Option<i64>)> = (0..6).map(|stream| (stream, Some(i64::from(stream)))).collect();
        assert_eq!(all.verify.pairs, pairs);
        assert_eq!(
            all.facts,
            FactsSummary {
                md5_streams: vec![1, 2, 3, 4],
                profile_streams: vec![1, 2, 3, 4],
                event_streams: vec![5],
                verdict_streams: Vec::new(),
                verdict_reference: None,
                text_streams: Vec::new(),
                removed: vec![6],
                menu_streams: Vec::new(),
            }
        );
        // The eng profile left the cores out: file tracks 1, 2 and 3 are scan streams 1, 3 and 5, and MSG:4047's index
        // 4 counts the selection [0, 1, 3, 5, 6], so it is stream 6.
        let doc = doc_b(&root, "eng-only");
        let eng = results_of(&doc.decision);
        assert!(eng.verify.ok, "{:?}", eng.verify.mismatches);
        assert_eq!(eng.verify.pairs, vec![(0, Some(0)), (1, Some(1)), (3, Some(2)), (5, Some(3))]);
        assert_eq!(
            eng.facts,
            FactsSummary {
                md5_streams: vec![1, 3],
                profile_streams: vec![1, 3],
                event_streams: vec![5],
                verdict_streams: Vec::new(),
                verdict_reference: None,
                text_streams: Vec::new(),
                removed: vec![6],
                menu_streams: Vec::new(),
            }
        );
    }

    #[test]
    fn the_twin_tracks_of_a_rip_are_dropped_as_duplicates_by_their_md5() {
        let tmp = Scratch::new("decision-twins");
        let root = tmp.0.clone();
        disc_b(&root);
        let doc = doc_b(&root, "all-tracks");
        let decided = results_of(&doc.decision);
        let decision = &decided.decision;
        assert_eq!(decision.title_key, "t00-00800");
        // 8.6 step 1: the cores are derived (2048); stream 3's packets equal stream 1's (D13): one copy is kept.
        let kept: Vec<(u32, &str)> = decision.audio.kept.iter().map(|track| (track.stream, track.name.as_str())).collect();
        assert_eq!(kept, [(1, "DTS-HD MA 5.1")]);
        assert_eq!(
            decision.audio.dropped,
            vec![(2, AudioDrop::Derived), (3, AudioDrop::Duplicate { of: 1 }), (4, AudioDrop::Derived)]
        );
        assert_eq!(decision.audio.confidence, 0.95);
        // 8.7: the forced-only stream is set aside and MakeMKV removed it as empty; the one full track is "English".
        assert_eq!(kept_subtitles(decision), [(5, SubtitleRole::Regular, Some(40))]);
        assert_eq!(decision.subtitles.dropped, vec![(6, SubtitleDrop::DerivedForcedOnlyEmpty)]);
        assert_eq!(decision.subtitles.confidence, 0.90);
        // 8.8: identity and title from the plan, track the lower of 0.95 and 0.90; no TMDb record, so no path.
        assert_eq!(decision.confidences, Confidences { identity: 0.0, title: 0.85, track: 0.90 });
        assert_eq!(decision.reviews, [ReviewReason::IdentityUnknown]);
        assert_eq!(decision.path, None);
        assert_eq!(decision.disposition, Disposition::NeedsReview);
        assert_eq!(layout_streams(decision), [0, 1, 5]);
    }

    #[test]
    fn a_rip_with_the_eng_selection_is_decided_over_its_selected_streams_only() {
        let tmp = Scratch::new("decision-eng");
        let root = tmp.0.clone();
        disc_b(&root);
        let doc = doc_b(&root, "eng-only");
        let decision = &results_of(&doc.decision).decision;
        // The cores (2, 4) are not in this rip: they are neither kept nor dropped; the twin is dropped by its MD5.
        let kept: Vec<u32> = decision.audio.kept.iter().map(|track| track.stream).collect();
        assert_eq!(kept, [1]);
        assert_eq!(decision.audio.dropped, vec![(3, AudioDrop::Duplicate { of: 1 })]);
        assert_eq!(kept_subtitles(decision), [(5, SubtitleRole::Regular, Some(40))]);
        assert_eq!(decision.subtitles.dropped, vec![(6, SubtitleDrop::DerivedForcedOnlyEmpty)]);
        assert_eq!(layout_streams(decision), [0, 1, 5]);
        // The all-tracks rip of the same title makes the same final file.
        let doc = doc_b(&root, "all-tracks");
        assert_eq!(layout_streams(&results_of(&doc.decision).decision), [0, 1, 5]);
    }

    #[test]
    fn a_title_the_plan_does_not_include_is_skipped_with_the_planned_titles() {
        let tmp = Scratch::new("decision-unplanned");
        let root = tmp.0.clone();
        disc_b(&root);
        let doc = doc_b(&root, "extra");
        assert_eq!(doc.reconcile.title, 1);
        assert!(matches!(doc.plan, PlanEntry::Results(_)), "{:?}", doc.plan);
        assert_eq!(
            doc.decision,
            DecisionEntry::Skipped { skipped: "the plan does not include title 1 (planned: 0)".to_string() }
        );
        assert_eq!(
            serde_json::to_value(&doc.decision).unwrap(),
            json!({"skipped": "the plan does not include title 1 (planned: 0)"})
        );
    }

    #[test]
    fn a_refused_plan_skips_both_new_sections_and_leaves_decides_exit_code() {
        let tmp = Scratch::new("plan-refused");
        let root = tmp.0.clone();
        disc_b(&root);
        // A lookup file that exists and does not parse is the one input plan_doc refuses for a recording (Task 15).
        write(&root.join("recs/disc-b/thediscdb-hash.json"), "{");
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let refused = plan_doc(&ctx, &PlanSource::Recording(&rec), &PlanOptions::default()).unwrap_err();
        assert_eq!(refused.code, 2);
        let inputs = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &PlanOptions::default()).unwrap();
        let doc = decide_doc(&inputs);
        assert_eq!(doc.plan, PlanEntry::Skipped { skipped: refused.line.clone() });
        assert_eq!(doc.decision, DecisionEntry::Skipped { skipped: format!("no plan: {}", refused.line) });
        // decide still prints its document and exits with the reconciler's code.
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["plan"], json!({"skipped": refused.line}));
        assert_eq!(value["decision"], json!({"skipped": format!("no plan: {}", refused.line)}));
        assert_eq!(value["reviews"], json!([]));
    }

    #[test]
    fn an_unreadable_input_of_the_file_phase_skips_the_decision_with_its_error() {
        let tmp = Scratch::new("decision-unreadable");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("recs/disc-b/all-tracks/ffprobe-streams.json"), "{");
        let doc = doc_b(&root, "all-tracks");
        assert!(matches!(doc.plan, PlanEntry::Results(_)), "{:?}", doc.plan);
        assert_eq!(
            doc.decision,
            DecisionEntry::Skipped {
                skipped: "recs/disc-b/all-tracks/ffprobe-streams.json: EOF while parsing an object at line 1 column 1"
                    .to_string(),
            }
        );
        assert_eq!(doc.reconcile.exit_code, 0);
    }

    #[test]
    fn an_answer_the_plan_leaves_unread_is_left_unread_by_the_decision() {
        let tmp = Scratch::new("decision-unread-answers");
        let root = tmp.0.clone();
        disc_b(&root);
        // The recorder keeps the body of every status (spec 8.1): TMDb's error body of a 404, and the server's page of a
        // failed TheDiscDB lookup. plan_doc parses an answer only when its status line is 200 or absent (Task 15), and
        // the decision takes the answers plan_doc parsed, so neither section parses these bodies.
        write(&root.join("recs/disc-b/lookup-status.txt"), "dischash 500\ntmdb movie/4242 404\n");
        write(&root.join("recs/disc-b/thediscdb-hash.json"), "<html>Internal Server Error</html>");
        write(
            &root.join("recs/disc-b/tmdb.json"),
            json!({"success": false, "status_code": 34,
                   "status_message": "The resource you requested could not be found."})
            .to_string(),
        );
        let doc = doc_b(&root, "all-tracks");
        let PlanEntry::Results(plan) = &doc.plan else {
            panic!("the plan was skipped: {:?}", doc.plan);
        };
        let answers = (plan.inputs.discdb_hash.answer.as_str(), plan.inputs.tmdb.answer.as_str());
        assert_eq!(answers, ("failed", "miss"));
        // No record names the file: the decision is made without a path, and held (8.8).
        let decided = results_of(&doc.decision);
        assert_eq!(decided.decision.path, None);
        assert_eq!(decided.decision.disposition, Disposition::NeedsReview);
    }

    /// A level folder's audio-proxy.json as the recorder writes it, reduced to what decide reads: per (ffprobe stream,
    /// packet MD5) one track whose `source_stream` and `source.md5` they are.
    fn proxy_b(tracks: &[(u32, &str)]) -> String {
        let tracks: Vec<Value> = tracks
            .iter()
            .enumerate()
            .map(|(k, (stream, md5))| {
                json!({"track": k, "source_stream": stream, "series": format!("track-{k}.txt"),
                       "source": {"codec": "dts", "channels": 6, "md5": md5}})
            })
            .collect();
        let count = tracks.len();
        json!({"format": "lazymkv audio proxy v1", "source": {"file": "title_t00.mkv", "audio_streams": count},
               "tracks": tracks})
        .to_string()
    }

    #[test]
    fn without_a_manifest_the_md5s_come_from_audio_proxy_json() {
        let tmp = Scratch::new("decision-proxy-md5");
        let root = tmp.0.clone();
        disc_b(&root);
        // A clone without the git-ignored level files still holds each level folder's audio-proxy.json, with the same
        // packet MD5s (6.4 step 10a, D13): the twin is still dropped as a duplicate.
        let folder = root.join("recs/disc-b/all-tracks/audio-levels-20ms-1-2-3-4");
        fs::remove_file(folder.join("manifest.txt")).unwrap();
        write(&folder.join("audio-proxy.json"), proxy_b(&[(1, TWIN_A), (2, TWIN_B), (3, TWIN_A), (4, TWIN_B)]));
        let doc = doc_b(&root, "all-tracks");
        let decided = results_of(&doc.decision);
        assert_eq!(decided.facts.md5_streams, vec![1, 2, 3, 4]);
        assert_eq!(
            decided.decision.audio.dropped,
            vec![(2, AudioDrop::Derived), (3, AudioDrop::Duplicate { of: 1 }), (4, AudioDrop::Derived)]
        );
        // With a manifest that names stream 1 only, the proxy still gives the other streams' MD5s.
        write(&folder.join("manifest.txt"), manifest_b(&[("main", 1, TWIN_A)]));
        let doc = doc_b(&root, "all-tracks");
        assert_eq!(results_of(&doc.decision).facts.md5_streams, vec![1, 2, 3, 4]);
    }

    /// decision_section over the inputs read from recs/disc-b's `label` after `change` edited the plan decide made and
    /// decide's document (its audio and subtitles sections), as the engine decides with other settings or other
    /// evidence.
    fn decided_with(
        root: &Path,
        label: &str,
        change: impl FnOnce(&mut PlanDoc, &mut DecideDoc),
    ) -> Result<DecisionDoc, String> {
        let ctx = Ctx::for_test(root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let inputs = read_decide_inputs(&ctx, &rec, label, None, None, &PlanOptions::default()).unwrap();
        let mut doc = decide_doc(&inputs);
        let mut plan = match &doc.plan {
            PlanEntry::Results(found) => found.clone(),
            PlanEntry::Skipped { skipped } => panic!("the plan was skipped: {skipped}"),
        };
        change(&mut plan, &mut doc);
        decision_section(&inputs, &plan, &doc)
    }

    /// A level folder's results as decide's audio section holds them: measured against file track `main`, with these
    /// (candidate track, verdict) pairs and D21's veto answer.
    fn measured(main: &str, verdicts: &[(&str, Verdict)], holds: Option<bool>) -> FolderJson {
        let mut fields = Ordered::new();
        fields.insert("main".to_string(), main.to_string());
        FolderJson {
            folder: format!("audio-levels-20ms-{main}"),
            main: fields,
            frames: 0,
            dialogue: Dialogue::Mix,
            veto: Veto { holds, why: "made-up".to_string() },
            veto_line: String::new(),
            candidates: verdicts.iter().map(|(stream, verdict)| candidate(stream, *verdict)).collect(),
        }
    }

    #[test]
    fn the_verdicts_come_from_the_audio_section_measured_against_its_main_stream() {
        let tmp = Scratch::new("decision-verdicts");
        let root = tmp.0.clone();
        disc_b(&root);
        // Without the MD5s nothing says stream 3 is a copy of stream 1.
        fs::remove_file(root.join("recs/disc-b/all-tracks/audio-levels-20ms-1-2-3-4/manifest.txt")).unwrap();
        let decided = decided_with(&root, "all-tracks", |_, doc| {
            let verdicts = [("2", Verdict::Keep), ("3", Verdict::Commentary), ("4", Verdict::Keep)];
            doc.audio = vec![AudioEntry::Results(measured("1", &verdicts, Some(false)))];
        })
        .unwrap();
        assert_eq!((decided.facts.verdict_streams.clone(), decided.facts.verdict_reference), (vec![2, 3, 4], Some(1)));
        assert_eq!(decided.facts.md5_streams, Vec::<u32>::new());
        let audio = &decided.decision.audio;
        let kept: Vec<u32> = audio.kept.iter().map(|track| track.stream).collect();
        // D15: the commentary verdict drops nothing; it holds the job.
        assert_eq!(kept, [1, 3]);
        assert_eq!(audio.dropped, vec![(2, AudioDrop::Derived), (4, AudioDrop::Derived)]);
        assert_eq!((audio.reference, audio.verdict_reference), (Some(1), Some(1)));
        assert_eq!(audio.reviews, [ReviewReason::CommentaryDetected]);
        assert_eq!(decided.decision.reviews, [ReviewReason::IdentityUnknown, ReviewReason::CommentaryDetected]);
        // A folder measured against a stream but holding no candidate gives no verdict, and so no reference and no veto
        // (AudioFacts.verdict_reference is None when there are no verdicts): measured against stream 3 while the
        // decision's reference is stream 1, it raises nothing.
        let empty = decided_with(&root, "all-tracks", |_, doc| {
            doc.audio = vec![AudioEntry::Results(measured("3", &[], Some(false)))];
        })
        .unwrap();
        assert_eq!((empty.facts.verdict_streams.clone(), empty.facts.verdict_reference), (Vec::new(), None));
        assert_eq!(empty.decision.audio.reviews, Vec::<ReviewReason>::new());
    }

    #[test]
    fn verdicts_measured_against_another_stream_or_under_the_veto_raise_audio_reference_unclear() {
        let tmp = Scratch::new("decision-reference");
        let root = tmp.0.clone();
        disc_b(&root);
        // Measured against stream 3, but the decision's reference is stream 1.
        let other = decided_with(&root, "all-tracks", |_, doc| {
            doc.audio = vec![AudioEntry::Results(measured("3", &[("1", Verdict::Keep)], Some(false)))];
        })
        .unwrap();
        assert_eq!((other.facts.verdict_streams.clone(), other.facts.verdict_reference), (vec![1], Some(3)));
        assert_eq!(other.decision.audio.reviews, [ReviewReason::AudioReferenceUnclear]);
        assert_eq!(other.decision.reviews, [ReviewReason::IdentityUnknown, ReviewReason::AudioReferenceUnclear]);
        // D21's veto held.
        let vetoed = decided_with(&root, "all-tracks", |_, doc| {
            doc.audio = vec![AudioEntry::Results(measured("1", &[("2", Verdict::Keep)], Some(true)))];
        })
        .unwrap();
        assert_eq!(vetoed.facts.verdict_reference, Some(1));
        assert_eq!(vetoed.decision.audio.reviews, [ReviewReason::AudioReferenceUnclear]);
        // A second folder measured against another stream is left out, with its veto and its verdicts.
        let two = decided_with(&root, "all-tracks", |_, doc| {
            doc.audio = vec![
                AudioEntry::Results(measured("1", &[("2", Verdict::Keep)], Some(false))),
                AudioEntry::Results(measured("3", &[("4", Verdict::Commentary)], Some(true))),
            ];
        })
        .unwrap();
        assert_eq!((two.facts.verdict_streams.clone(), two.facts.verdict_reference), (vec![2], Some(1)));
        assert_eq!(two.decision.audio.reviews, Vec::<ReviewReason>::new());
        // A main-only folder gives nothing: it does not fix the reference for the folders after it.
        let lead = decided_with(&root, "all-tracks", |_, doc| {
            doc.audio = vec![
                AudioEntry::Results(measured("3", &[], Some(false))),
                AudioEntry::Results(measured("1", &[("2", Verdict::Commentary)], Some(false))),
            ];
        })
        .unwrap();
        assert_eq!((lead.facts.verdict_streams.clone(), lead.facts.verdict_reference), (vec![2], Some(1)));
        // A skipped folder gives nothing.
        let skipped = decided_with(&root, "all-tracks", |_, doc| {
            doc.audio = vec![AudioEntry::Skipped { folder: "audio-levels-20ms-1-2".to_string(), skipped: "made-up".to_string() }];
        })
        .unwrap();
        assert_eq!((skipped.facts.verdict_streams.clone(), skipped.facts.verdict_reference), (Vec::new(), None));
        assert_eq!(skipped.decision.audio.reviews, Vec::<ReviewReason>::new());
    }

    /// Puts the subtitles section of a run with OCR text in `doc`: one stream per (subs/index.json `n`, the text rule's
    /// role, None for a stream the rule did not decide).
    fn with_text(doc: &mut DecideDoc, roles: &[(i64, Option<Role>)]) {
        let streams = roles.iter().map(|(n, role)| stream(*n, role.map(|role| decision(role, None)), None)).collect();
        doc.subtitles = SubtitleEntry::Results(subs(streams));
    }

    /// The (note, stream) pairs of the subtitle decision's notes.
    fn subtitle_notes(decided: &DecisionDoc) -> Vec<(Note, Option<u32>)> {
        decided.decision.subtitles.notes.iter().map(|noted| (noted.note, noted.stream)).collect()
    }

    /// The kept subtitle tracks of forced-kept: the derived forced-only stream 6 forced (its parent 5 is the regular
    /// track), then stream 5 as "English", each with `events` events.
    fn forced_kept_tracks(events: usize) -> [(u32, SubtitleRole, Option<usize>); 2] {
        [(6, SubtitleRole::Forced, Some(events)), (5, SubtitleRole::Regular, Some(events))]
    }

    #[test]
    fn the_text_decisions_come_from_the_subtitles_section_through_subs_index_json() {
        let tmp = Scratch::new("decision-text");
        let root = tmp.0.clone();
        disc_b(&root);
        forced_kept(&root);
        // n 0 is file track 5, scan stream 5; n 1 is file track 6, scan stream 6; n 2 is in no index entry and is left
        // out. The file holds two English subtitle streams, so 6.4 step 10 runs and the text is read.
        let disagree = decided_with(&root, "forced-kept", |_, doc| {
            with_text(doc, &[(0, Some(Role::Sdh)), (1, Some(Role::Forced)), (2, Some(Role::Regular))]);
        })
        .unwrap();
        assert_eq!(disagree.facts.text_streams, vec![5, 6]);
        // The text never changes a track: the counts keep stream 5 as "English".
        assert_eq!(kept_subtitles(&disagree.decision), forced_kept_tracks(40));
        assert_eq!(disagree.decision.subtitles.reviews, [ReviewReason::SubtitleAmbiguous]);
        assert_eq!(subtitle_notes(&disagree), [(Note::SubtitleTextDisagrees, Some(5))]);
        assert_eq!(disagree.decision.reviews, [ReviewReason::IdentityUnknown, ReviewReason::SubtitleAmbiguous]);
        assert_eq!(disagree.decision.confidences.track, 0.60);
        // A text verdict that agrees adds nothing.
        let agree = decided_with(&root, "forced-kept", |_, doc| with_text(doc, &[(0, Some(Role::Regular))])).unwrap();
        assert_eq!(agree.facts.text_streams, vec![5]);
        assert_eq!(agree.decision.subtitles.reviews, Vec::<ReviewReason>::new());
        assert_eq!(subtitle_notes(&agree), Vec::<(Note, Option<u32>)>::new());
        assert_eq!(agree.decision.confidences.track, 0.90);
        // A stream the text rule did not decide gives no text decision.
        let undecided = decided_with(&root, "forced-kept", |_, doc| with_text(doc, &[(0, None)])).unwrap();
        assert_eq!(undecided.facts.text_streams, Vec::<u32>::new());
    }

    #[test]
    fn a_title_with_one_english_stream_in_the_file_keeps_it_as_english_whatever_the_text_reads() {
        // all-tracks holds one English PGS stream: MakeMKV removed its derived forced-only stream 6 (MSG:4047). 6.4 step
        // 10 does not run (8.7 "Text": the text is read only with two or more English subtitle streams), so a text verdict
        // reading stream 5 as SDH adds no review and no note, and the decision is the one retune --subtitles' 8.7 column
        // gives (section 17 row 14 (b)'s fallback).
        let tmp = Scratch::new("decision-one-english");
        let root = tmp.0.clone();
        disc_b(&root);
        let decided = decided_with(&root, "all-tracks", |_, doc| with_text(doc, &[(0, Some(Role::Sdh))])).unwrap();
        assert_eq!(decided.facts.removed, vec![6]);
        assert_eq!(decided.facts.text_streams, Vec::<u32>::new());
        assert_eq!(kept_subtitles(&decided.decision), [(5, SubtitleRole::Regular, Some(40))]);
        assert_eq!(decided.decision.subtitles.reviews, Vec::<ReviewReason>::new());
        assert_eq!(subtitle_notes(&decided), Vec::<(Note, Option<u32>)>::new());
        assert_eq!(decided.decision.reviews, [ReviewReason::IdentityUnknown]);
        assert_eq!(decided.decision.confidences.track, 0.90);
    }

    #[test]
    fn sub_clear_max_bytes_counts_the_events_and_another_text_rule_leaves_the_text_out() {
        let tmp = Scratch::new("decision-subtitle-settings");
        let root = tmp.0.clone();
        disc_b(&root);
        forced_kept(&root);
        assert_eq!(Settings::default().text_rule(), TextRule::default());
        // Defaults: 64-byte clear packets are not events; the text rule is the section's.
        let default = decided_with(&root, "forced-kept", |_, doc| with_text(doc, &[(0, Some(Role::Sdh))])).unwrap();
        assert_eq!(kept_subtitles(&default.decision), forced_kept_tracks(40));
        assert_eq!(default.facts.text_streams, vec![5]);
        assert_eq!(default.decision.subtitles.reviews, [ReviewReason::SubtitleAmbiguous]);
        // sub_clear_max_bytes 0: every packet is an event, and the text rule differs from the section's.
        let zero = decided_with(&root, "forced-kept", |plan, doc| {
            plan.settings.sub_clear_max_bytes = 0;
            with_text(doc, &[(0, Some(Role::Sdh))]);
        })
        .unwrap();
        assert_eq!(kept_subtitles(&zero.decision), forced_kept_tracks(80));
        assert_eq!(zero.facts.text_streams, Vec::<u32>::new());
        assert_eq!(zero.decision.subtitles.reviews, Vec::<ReviewReason>::new());
        // subs_same_min 0.8: the events are the default's, the text is left out.
        let stricter = decided_with(&root, "forced-kept", |plan, doc| {
            plan.settings.subs_same_min = 0.8;
            with_text(doc, &[(0, Some(Role::Sdh))]);
        })
        .unwrap();
        assert_eq!(kept_subtitles(&stricter.decision), forced_kept_tracks(40));
        assert_eq!(stricter.facts.text_streams, Vec::<u32>::new());
        assert_eq!(stricter.decision.confidences.track, 0.90);
    }

    /// T5-R59 as amended at the review of pull request 16: the subtitles section counts events at the settings file's
    /// sub_clear_max_bytes, so the relayed `decide --job --title` pairs the worker's records as the engine did (R-B1).
    #[test]
    fn a_settings_files_sub_clear_max_bytes_is_the_subtitles_sections_event_threshold() {
        let tmp = Scratch::new("decide-settings-clear-max");
        let root = tmp.0.clone();
        disc_a_with_text(&root);
        write(&root.join("settings.json"), json!({"sub_clear_max_bytes": 20}).to_string());
        let streams = |args: &[&str]| {
            let (code, out, err) = run_in(&root, args);
            assert_eq!((code, err.as_str()), (0, ""));
            let value: Value = serde_json::from_str(&out).unwrap();
            let counted: Vec<(Value, Value)> = (0..2)
                .map(|i| &value["subtitles"]["streams"][i])
                .map(|stream| (stream["events"].clone(), stream["pairing"].clone()))
                .collect();
            (value, counted)
        };
        // At 20 the 30-byte clear packets are events too: 80 of them, and the 40 records pair by time.
        let (value, counted) = streams(&["recs/disc-a", "eng-only", "--text", "text", "--settings", "settings.json"]);
        assert_eq!(counted, vec![(json!(80), json!("text by time, 40 frames with text, 0 unmatched")); 2]);
        assert_eq!(value["decision"]["facts"]["text_streams"], json!([]));
        // Without --settings, spec 14's 64: the characterisation's 40 events, paired by order.
        let (_, counted) = streams(&["recs/disc-a", "eng-only", "--text", "text"]);
        assert_eq!(counted, vec![(json!(40), json!("text by order, 40 frames with text, 0 unmatched")); 2]);
        // A settings file plan_doc refuses skips the plan and the decision, and the section keeps 64.
        write(&root.join("bad.json"), r#"{"sub_clear_max_bytes": "x"}"#);
        let (value, counted) = streams(&["recs/disc-a", "eng-only", "--text", "text", "--settings", "bad.json"]);
        assert!(value["plan"]["skipped"].is_string(), "{}", value["plan"]);
        assert_eq!(counted, vec![(json!(40), json!("text by order, 40 frames with text, 0 unmatched")); 2]);
    }

    /// A cap reason as step 10 writes it into summary.json (design part 10.8); the numbers are made up.
    const UNREAD_REASON: &str = "time cap of 60.0 s reached after 12 of 20 events";

    /// `<label>/subs-ocr/summary.json` as Task 6's `summary_json` writes it: n 0 read, n 1 unread with UNREAD_REASON.
    fn unread_summary(label: &Path) {
        let summary = json!({"streams": [
            {"n": 0, "codec": "S_HDMV/PGS", "read": true},
            {"n": 1, "codec": "S_HDMV/PGS", "read": false, "why": UNREAD_REASON}
        ]});
        write(&label.join("subs-ocr/summary.json"), format!("{summary}\n"));
    }

    #[test]
    fn decide_reads_unread_streams_from_the_recordings_summary() {
        let tmp = Scratch::new("decision-unread");
        let root = tmp.0.clone();
        disc_b(&root);
        forced_kept(&root);
        let label = root.join("recs/disc-b/forced-kept");
        unread_summary(&label);
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let inputs = read_decide_inputs(&ctx, &rec, "forced-kept", None, None, &PlanOptions::default()).unwrap();
        assert_eq!(inputs.file.unread, Ok(vec![(1, UNREAD_REASON.to_string())]));
        // n 1 is file track 6, scan stream 6. Stream 5's text alone would raise subtitle_ambiguous
        // (sub_clear_max_bytes_counts_the_events_and_another_text_rule_leaves_the_text_out); with an unread stream the
        // title's text is not used.
        let decided = decided_with(&root, "forced-kept", |_, doc| with_text(doc, &[(0, Some(Role::Sdh))])).unwrap();
        assert_eq!(subtitle_notes(&decided), [(Note::SubtitleTextUnread, Some(6))]);
        let noted = &decided.decision.subtitles.notes[0];
        assert_eq!(noted.detail, "stream 6 was not read: time cap of 60.0 s reached after 12 of 20 events");
        assert!(decided.decision.notes.contains(noted), "{:?}", decided.decision.notes);
        assert_eq!(decided.facts.text_streams, Vec::<u32>::new());
        assert_eq!(kept_subtitles(&decided.decision), forced_kept_tracks(40));
        assert_eq!(decided.decision.subtitles.reviews, Vec::<ReviewReason>::new());
        assert_eq!(decided.decision.reviews, [ReviewReason::IdentityUnknown]);
        assert_eq!(decided.decision.confidences.track, 0.90);
        // A summary.json that does not parse skips the decision with its path and serde's message.
        write(&label.join("subs-ocr/summary.json"), "not json");
        let error = decided_with(&root, "forced-kept", |_, _| {}).unwrap_err();
        assert!(error.starts_with("recs/disc-b/forced-kept/subs-ocr/summary.json: "), "{error}");
    }

    #[test]
    fn decide_gives_an_unread_streams_title_the_unread_line_as_its_subtitles_section() {
        let tmp = Scratch::new("subtitles-unread");
        let root = tmp.0.clone();
        let label = recording(&root);
        // s1 has no text because step 10 did not read it, and summary.json says why.
        subtitles(&label, Some(&root.join("ocr-copy")), &[1]);
        unread_summary(&label);
        let doc = doc_of(&root, "eng-only", Some("ocr-copy"), None).unwrap();
        let skipped = format!("stream s1 eng: not read by the engine: {UNREAD_REASON}");
        assert_eq!(doc.subtitles, SubtitleEntry::Skipped { skipped });
        assert!(doc.reviews.is_empty());
        assert_eq!(doc.reconcile.exit_code, 0);
        // Without OCR text the section is decide's no-text line, as before.
        let doc = doc_of(&root, "eng-only", None, None).unwrap();
        assert_eq!(doc.subtitles, no_text_entry());
        // A summary.json that does not parse skips the section with its path and serde's message.
        write(&label.join("subs-ocr/summary.json"), "not json");
        let doc = doc_of(&root, "eng-only", Some("ocr-copy"), None).unwrap();
        match doc.subtitles {
            SubtitleEntry::Skipped { skipped } => {
                assert!(skipped.starts_with("recs/disc-a/eng-only/subs-ocr/summary.json: "), "{skipped}")
            }
            other => panic!("the subtitles section was not skipped: {other:?}"),
        }
    }

    #[test]
    fn a_phase_0_summary_without_read_keys_gives_no_unread_stream() {
        let tmp = Scratch::new("decision-phase-0-summary");
        let root = tmp.0.clone();
        disc_b(&root);
        forced_kept(&root);
        let text = |_: &mut PlanDoc, doc: &mut DecideDoc| with_text(doc, &[(0, Some(Role::Sdh))]);
        let before = decided_with(&root, "forced-kept", text).unwrap();
        // ocr-subs.ps1's summary.json, which Windows PowerShell 5.1 writes as UTF-8 with a byte order mark: no read key.
        let stream = |n: i64| {
            json!({"n": n, "language": "eng", "codec": "hdmv_pgs_subtitle", "canvas": "1920x1080", "frames": 80,
                   "text_frames": 40, "lines": 52,
                   "markers": {"bracket": 0, "note": 0, "hash": 0, "speaker": 0, "upper": 0},
                   "pts_offset": 0, "ffmpeg_s": 1.2, "tesseract_s": 3.4})
        };
        let summary = json!({"slug": "disc-b", "label": "forced-kept", "render": "native", "skipped": [],
                             "streams": [stream(0), stream(1)]});
        write(&root.join("recs/disc-b/forced-kept/subs-ocr/summary.json"), format!("\u{feff}{summary}\n"));
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let inputs = read_decide_inputs(&ctx, &rec, "forced-kept", None, None, &PlanOptions::default()).unwrap();
        assert_eq!(inputs.file.unread, Ok(Vec::new()));
        assert_eq!(decided_with(&root, "forced-kept", text).unwrap(), before);
        assert_eq!(before.decision.subtitles.reviews, [ReviewReason::SubtitleAmbiguous]);
    }

    /// A made-up MSG:2003 read error (spec 9.4): the error text, the drive (made up) and the offset.
    const READ_ERROR_LINE: &str = "MSG:2003,0,3,\"Error 'Made-up read error' occurred while reading 'MADE-UP DRIVE' at \
                                   offset '4096'\",\"Error '%1' occurred while reading '%2' at offset '%3'\",\"Made-up \
                                   read error\",\"MADE-UP DRIVE\",\"4096\"\n";

    /// A TheDiscDB dischash answer of the API's shape for recs/disc-b: a movie whose TMDb ID is 4242, and one MainMovie
    /// title with title 0's source file, segment map, duration and size, and title 0's tracks in scan order with
    /// TheDiscDB's fields (`name` is attribute 7; an audio track's `audio_type` gives its channels), the second DTS-HD MA
    /// track described as commentary.
    fn discdb_answer() -> String {
        let audio = |index: u32, name: &str, description: Option<&str>| {
            json!({"index": index, "type": "Audio", "name": name, "audio_type": "Surround 5.1", "language_code": "eng",
                   "language": "English", "description": description})
        };
        let subtitles = |index: u32| {
            json!({"index": index, "type": "Subtitles", "name": "HDMV PGS Subtitles", "language_code": "eng",
                   "language": "English"})
        };
        let tracks = vec![
            json!({"index": 0, "type": "Video", "name": "Mpeg4 AVC High@L4.1", "resolution": "1920x1080"}),
            audio(1, "DTS-HD Master Audio", None),
            audio(2, "DTS", None),
            audio(3, "DTS-HD Master Audio", Some("Commentary")),
            audio(4, "DTS", None),
            subtitles(5),
            subtitles(6),
        ];
        json!({
            "content_hash": "00000000000000000000000000000000",
            "format": "Blu-ray",
            "media": {"title": "Made Up Film", "full_title": "Made Up Film (2001)", "year": 2001, "type": "Movie",
                      "external_ids": {"tmdb": "4242", "imdb": "tt0004242"}},
            "release": {"title": "Made Up Film", "year": 2001, "slug": "2001-blu-ray", "locale": "en-us"},
            "disc": {"index": 1, "name": "Disc 1", "slug": "disc-1"},
            "titles": [{"index": 0, "source_file": "00800.mpls", "segment_map": "1", "duration": "0:50:00",
                        "size": 6_000_000_000_u64, "tracks": tracks,
                        "item": {"title": "Made Up Film", "type": "MainMovie"}}]
        })
        .to_string()
    }

    /// The recording's slim tmdb.json (the recorder's shape) for the made-up film, with TMDb ID `id`.
    fn tmdb_answer(id: i64) -> String {
        json!({"id": id, "title": "Made Up Film", "original_title": "Made Up Film", "release_date": "2001-05-04",
               "original_language": "en", "external_ids": {"imdb_id": "tt0004242"}, "fetched_at": "2026-10-16"})
        .to_string()
    }

    #[test]
    fn read_errors_of_the_rip_reach_the_decision_but_not_decides_own_reviews() {
        let tmp = Scratch::new("decision-read-errors");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("recs/disc-b/all-tracks/rip.txt"), format!("{}{}", removal(6), READ_ERROR_LINE));
        let doc = doc_b(&root, "all-tracks");
        let decided = results_of(&doc.decision);
        let error = ReadError { offset: "4096".to_string(), count: 1, message: "Made-up read error".to_string() };
        assert_eq!(decided.verify.read_errors, vec![error.clone()]);
        // The rip saved: it verifies, and is kept with read_errors (6.2 step 7); a rip that verifies raises no
        // verify_failed.
        assert!(decided.verify.ok, "{:?}", decided.verify.mismatches);
        assert_eq!(decided.decision.read_errors, vec![error]);
        assert_eq!(decided.decision.reviews, [ReviewReason::IdentityUnknown, ReviewReason::ReadErrors]);
        assert_eq!(decided.decision.disposition, Disposition::NeedsReview);
        // decide's own reviews are the audio and subtitle sections', unchanged.
        assert_eq!(doc.reviews, Vec::<String>::new());
        let printed = serde_json::to_string(&doc.decision).unwrap();
        assert!(!printed.contains("MADE-UP DRIVE"), "{}", printed);
    }

    #[test]
    fn the_recorded_tmdb_record_names_the_file_only_when_it_is_the_plans_identity() {
        let tmp = Scratch::new("decision-naming");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("recs/disc-b/thediscdb-hash.json"), discdb_answer());
        write(&root.join("recs/disc-b/tmdb.json"), tmdb_answer(4242));
        let movie = |id: i64| TmdbIdentity { kind: TmdbKind::Movie, id };
        let decided = decided_with(&root, "all-tracks", |plan, _| {
            assert_eq!(plan.plan.identity.tmdb, Some(movie(4242)));
            plan.settings.movies_root = Some("/srv/media/Movies".to_string());
        })
        .unwrap();
        let decision = &decided.decision;
        // TheDiscDB's matched title reaches the facts: its track list aligns with every stream of the title (8.6 step 1).
        assert_eq!(decision.audio.description_alignment, Some(Alignment::Full));
        assert_eq!(decision.confidences, Confidences { identity: 0.95, title: 0.98, track: 0.90 });
        assert_eq!(
            decision.path,
            Some(NamedPath {
                root: "/srv/media/Movies".to_string(),
                components: vec![
                    "Made Up Film (2001) {tmdb-4242}".to_string(),
                    "Made Up Film (2001) {tmdb-4242} - 1080p.mkv".to_string(),
                ],
                path: "/srv/media/Movies/Made Up Film (2001) {tmdb-4242}/Made Up Film (2001) {tmdb-4242} - 1080p.mkv"
                    .to_string(),
            })
        );
        assert_eq!(decision.reviews, Vec::<ReviewReason>::new());
        assert_eq!(decision.disposition, Disposition::AutoFile);
        // decide's own document plans with spec 14's defaults, which set no library root: no path, held (Task 13).
        let doc = doc_b(&root, "all-tracks");
        let own = &results_of(&doc.decision).decision;
        assert_eq!((own.path.clone(), own.disposition), (None, Disposition::NeedsReview));
        // The record names the file only when it is the plan's identity's.
        let record = parse_recorded(&tmdb_answer(4242), "tmdb.json").unwrap();
        assert_eq!(record_for_naming(Some(movie(4242)), Some(record.clone())), Some(record.clone()));
        assert_eq!(record_for_naming(Some(movie(9999)), Some(record.clone())), None);
        assert_eq!(record_for_naming(Some(TmdbIdentity { kind: TmdbKind::Tv, id: 4242 }), Some(record.clone())), None);
        assert_eq!(record_for_naming(None, Some(record)), None);
        assert_eq!(record_for_naming(Some(movie(4242)), None), None);
        // The same record answered by disc ID (an array) gives the same title, the plan's own choice; without the
        // MD5s, the second DTS-HD MA track, described as commentary, is dropped as described (8.6 step 1, R6).
        fs::remove_file(root.join("recs/disc-b/thediscdb-hash.json")).unwrap();
        fs::remove_file(root.join("recs/disc-b/all-tracks/audio-levels-20ms-1-2-3-4/manifest.txt")).unwrap();
        let record: Value = serde_json::from_str(&discdb_answer()).unwrap();
        write(&root.join("recs/disc-b/thediscdb-discid.json"), json!([record]).to_string());
        let doc = doc_b(&root, "all-tracks");
        let audio = &results_of(&doc.decision).decision.audio;
        assert_eq!(audio.description_alignment, Some(Alignment::Full));
        assert_eq!(
            audio.dropped,
            vec![
                (2, AudioDrop::Derived),
                (3, AudioDrop::Described { kind: DescriptionKind::Commentary }),
                (4, AudioDrop::Derived),
            ]
        );
    }

    #[test]
    fn a_rip_that_fails_verification_raises_verify_failed_and_is_held() {
        let tmp = Scratch::new("decision-verify-failed");
        let root = tmp.0.clone();
        disc_b(&root);
        // The file lacks the PGS track the selection expects (6.2 step 7: the ordered match fails).
        let video = ("video", "AVC/H.264/MPEG-4p10", None);
        let hd_ma = ("audio", "DTS-HD Master Audio", Some(6));
        let core = ("audio", "DTS", Some(6));
        let ident = ident_b(&[video, hd_ma, core, hd_ma, core], 5, 3_000_500_000_000);
        write(&root.join("recs/disc-b/all-tracks/mkvmerge.json"), ident);
        let doc = doc_b(&root, "all-tracks");
        let decided = results_of(&doc.decision);
        assert!(!decided.verify.ok);
        // The recorded rip is the last attempt there will be: verify_failed holds the job, as a second failure does.
        let reviews = &decided.decision.reviews;
        assert!(reviews.contains(&ReviewReason::VerifyFailed), "{:?}", reviews);
        assert_eq!(decided.decision.disposition, Disposition::NeedsReview);
    }

    #[test]
    fn a_settings_file_gives_decides_own_decision_its_final_path() {
        let tmp = Scratch::new("decision-settings");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("recs/disc-b/thediscdb-hash.json"), discdb_answer());
        write(&root.join("recs/disc-b/tmdb.json"), tmdb_answer(4242));
        write(&root.join("settings.json"), json!({"movies_root": "/srv/media/Movies"}).to_string());
        let path = "/srv/media/Movies/Made Up Film (2001) {tmdb-4242}/Made Up Film (2001) {tmdb-4242} - 1080p.mkv";
        // decide_doc with the settings file (spec 14): the plan carries the root, and decide's own decision files.
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let options = PlanOptions { settings: Some(PathBuf::from("settings.json")), ..PlanOptions::default() };
        let doc = decide_doc(&read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap());
        let PlanEntry::Results(plan) = &doc.plan else {
            panic!("the plan was skipped: {:?}", doc.plan);
        };
        assert_eq!(plan.settings.movies_root.as_deref(), Some("/srv/media/Movies"));
        let decision = &results_of(&doc.decision).decision;
        assert_eq!(decision.path.as_ref().map(|named| named.path.as_str()), Some(path));
        assert_eq!(decision.disposition, Disposition::AutoFile);
        // The command takes it as --settings FILE.
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--settings", "settings.json"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["decision"]["decision"]["path"]["path"], json!(path));
        assert_eq!(value["decision"]["decision"]["disposition"], json!("auto_file"));
        // A settings file plan_doc refuses (an unknown key, Task 15) skips the plan with its line, and the decision.
        write(&root.join("bad-settings.json"), r#"{"bogus": 1}"#);
        let options = PlanOptions { settings: Some(PathBuf::from("bad-settings.json")), ..PlanOptions::default() };
        let doc = decide_doc(&read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap());
        let PlanEntry::Skipped { skipped } = &doc.plan else {
            panic!("the plan was not skipped: {:?}", doc.plan);
        };
        assert!(skipped.starts_with("bad-settings.json: bogus: "), "{}", skipped);
        assert_eq!(doc.decision, DecisionEntry::Skipped { skipped: format!("no plan: {skipped}") });
        let (code, _, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--settings", "bad-settings.json"]);
        assert_eq!((code, err.as_str()), (0, ""));
    }

    #[test]
    fn decide_reads_tmdb_search_tmdb_record_and_remembered_like_plan() {
        let tmp = Scratch::new("replay-flags");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("recs/disc-b/thediscdb-hash.json"), discdb_answer());
        write(&root.join("recs/disc-b/tmdb.json"), tmdb_answer(4242));
        write(&root.join("settings.json"), json!({"movies_root": "/srv/media/Movies"}).to_string());
        write(&root.join("search.json"), search_json(&[("movie", 4242, "Made Up Film", "Made Up Film", "2001-05-04")]));
        // The plan's identity with another title and year than tmdb.json's: the decision must name the file from it (S49).
        write(
            &root.join("record.json"),
            tmdb_movie_json(4242, "Another Made Up Film", "Another Made Up Film", "2003-02-01", "en", Some(50)),
        );
        let remembered = Remembered {
            fingerprint: "0123456789ABCDEF0123456789ABCDEF".to_string(),
            tmdb: TmdbIdentity { kind: TmdbKind::Movie, id: 4242 },
            titles: vec![RememberedTitle {
                source_file: Some("00800.mpls".to_string()),
                dvd_title: None,
                segment_map: "1".to_string(),
                seconds: 3000,
                role: TitleRole::Feature,
                streams: None,
                audio: Vec::new(),
                subtitles: Vec::new(),
            }],
            by: None,
            keep: None,
        };
        write(&root.join("remembered.json"), serde_json::to_string(&remembered).unwrap());
        let args = [
            "recs/disc-b", "all-tracks", "--settings", "settings.json", "--tmdb-search", "search.json",
            "--tmdb-record", "record.json", "--remembered", "remembered.json",
        ];
        let (code, out, err) = run_in(&root, &args);
        assert_eq!((code, err.as_str()), (0, ""));
        let value: Value = serde_json::from_str(&out).unwrap();
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let options = PlanOptions {
            settings: Some("settings.json".into()),
            tmdb_search: Some("search.json".into()),
            tmdb_record: Some("record.json".into()),
            remembered: Some("remembered.json".into()),
            overrides: None,
            again: None,
            sessions: None,
            planned: None,
        };
        let planned = plan_doc(&ctx, &PlanSource::Recording(&rec), &options).unwrap();
        assert_eq!(value["plan"], serde_json::to_value(&planned).unwrap());
        let answers = replay_answers(&ctx, &rec, &options).unwrap();
        assert_eq!(answers.recorded.map(|record| record.title), Some("Another Made Up Film".to_string()));
        let plain = replay_answers(&ctx, &rec, &PlanOptions::default()).unwrap();
        assert_eq!(plain, recorded_answers(&rec).unwrap());
        let given = (
            planned.inputs.tmdb_search.as_deref(),
            planned.inputs.tmdb_record.as_deref(),
            planned.inputs.remembered.as_deref(),
        );
        assert_eq!(given, (Some("search.json"), Some("record.json"), Some("remembered.json")));
        assert_eq!(planned.plan.identity.tmdb, Some(TmdbIdentity { kind: TmdbKind::Movie, id: 4242 }));
        let path = "/srv/media/Movies/Another Made Up Film (2003) {tmdb-4242}/Another Made Up Film (2003) {tmdb-4242} - 1080p.mkv";
        assert_eq!(value["decision"]["decision"]["path"]["path"], json!(path));
    }

    /// Scan title `number` of `scan` as `disc::disc` types it: the streams Remember counts signature positions over.
    fn scan_title(scan: &str, number: u32) -> Title {
        disc::disc(&parse(scan)).unwrap().title(number).unwrap().clone()
    }

    /// A remembered decision whose one title is the 50-minute feature 00800.mpls (segment map "1") of recs/disc-b and
    /// recs/disc-c, with these audio and subtitle overrides by scan stream, each keyed by its signature over `streams`,
    /// the scan title's, as Remember keys them (core decision.rs's `remember`). The fingerprint is made up: the made-up
    /// recordings have no meta.json, so none is compared.
    fn remembered_for(
        streams: &[Stream],
        audio: &[(u32, AudioOverride)],
        subtitles: &[(u32, SubtitleOverride)],
    ) -> Remembered {
        let at = |number: u32| streams.iter().position(|stream| stream.number == number).unwrap();
        Remembered {
            fingerprint: "0123456789ABCDEF0123456789ABCDEF".to_string(),
            tmdb: TmdbIdentity { kind: TmdbKind::Movie, id: 4242 },
            titles: vec![RememberedTitle {
                source_file: Some("00800.mpls".to_string()),
                dvd_title: None,
                segment_map: "1".to_string(),
                seconds: 3000,
                role: TitleRole::Feature,
                streams: None,
                audio: audio
                    .iter()
                    .map(|(number, action)| AudioOverrideEntry {
                        signature: remembered::signature(streams, at(*number)),
                        action: action.clone(),
                        by: None,
                    })
                    .collect(),
                subtitles: subtitles
                    .iter()
                    .map(|(number, action)| SubtitleOverrideEntry {
                        signature: remembered::signature(streams, at(*number)),
                        action: action.clone(),
                        by: None,
                    })
                    .collect(),
            }],
            by: None,
            keep: None,
        }
    }

    /// The kept audio tracks as (scan stream, default).
    fn kept_audio(decision: &FileDecision) -> Vec<(u32, bool)> {
        decision.audio.kept.iter().map(|track| (track.stream, track.default)).collect()
    }

    /// The PR #6 review's V14 (spec 5, F10, RR1-14): `--remembered`'s track overrides reach the decision. The rules
    /// keep stream 1 and drop its twin 3 by MD5 (`the_twin_tracks_of_a_rip_are_dropped_as_duplicates_by_their_md5`);
    /// the remembered decision drops 1, keeps 3 first and as the default, drops the cores 2 and 4, and keeps the one
    /// English subtitle stream 5 as SDH, so both parts are covered and their confidences are 1.00.
    #[test]
    fn decide_applies_a_remembered_decisions_track_overrides() {
        let tmp = Scratch::new("remembered-overrides");
        let root = tmp.0.clone();
        disc_b(&root);
        let title = scan_title(&disc_b_scan(), 0);
        let audio = [
            (1, AudioOverride::Drop),
            (2, AudioOverride::Drop),
            (3, AudioOverride::Keep { order: Some(0), default: true }),
            (4, AudioOverride::Drop),
        ];
        let subtitles = [(5, SubtitleOverride::Keep { role: SubtitleRole::Sdh })];
        let remembered = remembered_for(&title.streams, &audio, &subtitles);
        write(&root.join("remembered.json"), serde_json::to_string(&remembered).unwrap());
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let options = PlanOptions { remembered: Some("remembered.json".into()), ..PlanOptions::default() };
        let inputs = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap();
        assert_eq!(inputs.remembered.as_ref(), Some(&remembered));
        let doc = decide_doc(&inputs);
        let decision = &results_of(&doc.decision).decision;
        // A remembered Drop drops a stream the rules keep; a Keep keeps the twin the rules drop, as the default; a Drop
        // of a stream the rules drop leaves the rule's reason.
        assert_eq!(kept_audio(decision), [(3, true)]);
        assert_eq!(
            decision.audio.dropped,
            vec![(1, AudioDrop::Remembered), (2, AudioDrop::Derived), (4, AudioDrop::Derived)]
        );
        assert_eq!(decision.audio.confidence, 1.0);
        assert_eq!(kept_subtitles(decision), [(5, SubtitleRole::Sdh, Some(40))]);
        assert_eq!(decision.subtitles.kept[0].decided_by, "remembered");
        assert_eq!(decision.subtitles.confidence, 1.0);
        assert_eq!(decision.confidences.track, 1.0);
        assert_eq!(layout_streams(decision), [0, 3, 5]);
        // The command prints the rendering of the same inputs.
        let printed = dumps(&serde_json::to_value(&doc).unwrap(), Style::INDENT1_ASCII);
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--remembered", "remembered.json"]);
        assert_eq!((code, out, err.as_str()), (0, format!("{printed}\n"), ""));
        // Control: without --remembered the rules' decision stands, stream 1 kept at 0.95.
        let plain = doc_b(&root, "all-tracks");
        let plain = &results_of(&plain.decision).decision;
        assert_eq!(kept_audio(plain), [(1, true)]);
        assert_eq!((plain.audio.confidence, plain.subtitles.confidence), (0.95, 0.90));
    }

    /// T42-R20: `--sessions FILE` reaches the plan section as plan's does, but a file that is not a sessions file
    /// leaves the plan section skipped, naming the file (plan exits 2), and a sessions file with no session leaves the
    /// document as it was.
    #[test]
    fn decide_skips_its_plan_section_for_a_bad_sessions_file() {
        let tmp = Scratch::new("decide-sessions");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("empty.json"), r#"{"format": "lazymkv sessions v1", "sessions": []}"#);
        write(&root.join("other.json"), r#"{"format": "lazymkv sessions v2", "sessions": []}"#);
        let plain = doc_b(&root, "all-tracks");
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--sessions", "empty.json"]);
        let printed = dumps(&serde_json::to_value(&plain).unwrap(), Style::INDENT1_ASCII);
        assert_eq!((code, out, err.as_str()), (0, format!("{printed}\n"), ""));
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let options = PlanOptions { sessions: Some("other.json".into()), ..PlanOptions::default() };
        let inputs = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap();
        match decide_doc(&inputs).plan {
            PlanEntry::Skipped { skipped } => assert!(skipped.starts_with("other.json: the format is "), "{skipped}"),
            PlanEntry::Results(_) => panic!("the plan section was made from a sessions file of another format"),
        }
    }

    /// T44-R15: `--planned FILE` reaches the plan section as plan's does: a state.json with no plan leaves the document
    /// as it was, and one that does not read leaves the plan section skipped, naming the file.
    #[test]
    fn decide_reads_planned_for_its_plan_section() {
        let tmp = Scratch::new("decide-planned");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("state.json"), "{\"plan\": null}");
        write(&root.join("broken.json"), "not json");
        let plain = doc_b(&root, "all-tracks");
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--planned", "state.json"]);
        let printed = dumps(&serde_json::to_value(&plain).unwrap(), Style::INDENT1_ASCII);
        assert_eq!((code, out, err.as_str()), (0, format!("{printed}\n"), ""));
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let options = PlanOptions { planned: Some("broken.json".into()), ..PlanOptions::default() };
        let inputs = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap();
        match decide_doc(&inputs).plan {
            PlanEntry::Skipped { skipped } => assert!(skipped.starts_with("broken.json: "), "{skipped}"),
            PlanEntry::Results(_) => panic!("the plan section was made from a planned file that does not parse"),
        }
    }

    /// Phase 3 design, part 6.4 (T32-R9): `--overrides FILE` reads a review.json's `overrides` and hands them to the
    /// decision. The owner's answer drops the one English subtitle stream 5 the rules keep, so the decision keeps one
    /// subtitle track fewer, and drops 5 as `reviewed`; a file the flag names that is not there exits 2 naming it.
    #[test]
    fn overrides_from_a_review_file_reach_the_decision() {
        let tmp = Scratch::new("review-overrides");
        let root = tmp.0.clone();
        disc_b(&root);
        let answers = remembered::Overrides {
            subtitles: vec![remembered::SubtitleTrackOverride { title: 0, stream: 5, action: SubtitleOverride::Drop }],
            ..remembered::Overrides::default()
        };
        let review = json!({"format": REVIEW_FORMAT, "overrides": answers, "reviews": []});
        write(&root.join(REVIEW_FILE), review.to_string());
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let options = PlanOptions { overrides: Some(REVIEW_FILE.into()), ..PlanOptions::default() };
        let inputs = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap();
        assert_eq!(inputs.overrides.as_ref(), Some(&answers));
        let doc = decide_doc(&inputs);
        let decision = &results_of(&doc.decision).decision;
        let plain = doc_b(&root, "all-tracks");
        let plain = &results_of(&plain.decision).decision;
        assert!(kept_subtitles(plain).iter().any(|(stream, _, _)| *stream == 5), "{:?}", kept_subtitles(plain));
        assert_eq!(decision.subtitles.kept.len() + 1, plain.subtitles.kept.len());
        assert!(decision.subtitles.dropped.contains(&(5, SubtitleDrop::Reviewed)), "{:?}", decision.subtitles.dropped);
        // The command prints the rendering of the same inputs.
        let printed = dumps(&serde_json::to_value(&doc).unwrap(), Style::INDENT1_ASCII);
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--overrides", REVIEW_FILE]);
        assert_eq!((code, out, err.as_str()), (0, format!("{printed}\n"), ""));
        // A file the flag names that is not there is an argument error naming it.
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--overrides", "missing.json"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("missing.json"), "{err}");
    }

    /// Stream 1 of recs/disc-c's title 0: English stereo AC-3 flagged visually impaired (flag 4), so the eng selection
    /// leaves it out of the rip (reconcile's 1|2|4 rule) and the all selection's rules drop it as flagged.
    const C_STEREO_FLAGGED: &[(u32, &str)] = &[
        (1, "Audio"),
        (2, "Stereo"),
        (3, "eng"),
        (5, "A_AC3"),
        (6, "DD"),
        (7, "Dolby Digital"),
        (13, "192 Kb/s"),
        (14, "2"),
        (17, "48000"),
        (22, "4"),
        (40, "stereo"),
    ];
    /// recs/disc-c's title 0: video, the flagged stereo stream 1, then the identical unflagged stereo stream 2.
    const C_STREAMS_0: &[(u32, &[(u32, &str)])] = &[(0, B_VIDEO), (1, C_STEREO_FLAGGED), (2, B_STEREO)];

    /// recs/disc-c's scan.txt: recs/disc-b's disc lines and title 0, with the streams of `C_STREAMS_0`.
    fn disc_c_scan() -> String {
        scan_text(&[(1, "Blu-ray disc"), (2, "Made Up Film"), (32, "MADE_UP_FILM")], &[(0, B_TITLE_0, C_STREAMS_0)])
    }

    /// recs/disc-c under `root`: scan.txt and the rip labels eng-only (the eng profile: video and stream 2) and
    /// all-tracks (every stream).
    fn disc_c(root: &Path) {
        let rec = root.join("recs/disc-c");
        write(&rec.join("scan.txt"), disc_c_scan());
        let summary = |profile: &str| {
            json!({"ok": true, "title": 0, "profile": format!("C:\\made-up\\{profile}")}).to_string()
        };
        let video = ("video", "AVC/H.264/MPEG-4p10", None);
        let stereo = ("audio", "AC-3", Some(2));
        let eng = rec.join("eng-only");
        write(&eng.join("rip-summary.json"), summary("eng-only.mmcp.xml"));
        write(&eng.join("mkvmerge.json"), ident_b(&[video, stereo], 5, 3_000_500_000_000));
        write(&eng.join("rip.txt"), RIP);
        let all = rec.join("all-tracks");
        write(&all.join("rip-summary.json"), summary("all-tracks.mmcp.xml"));
        write(&all.join("mkvmerge.json"), ident_b(&[video, stereo, stereo], 5, 3_000_500_000_000));
        write(&all.join("rip.txt"), RIP);
    }

    /// The PR #6 review's V14: Remember counts signature positions over the scan title, and the eng selection narrows
    /// the title by a flag the signature does not hold. The remembered decision drops the flagged stream 1 (position 0
    /// over the scan title) and keeps the unflagged stream 2 (position 1); in the eng rip stream 2 is the first of its
    /// signature, so applied over the narrowed title unchanged the Drop would land on it. Re-keyed, each override stays
    /// on its own stream, and both rips keep stream 2.
    #[test]
    fn a_remembered_override_follows_its_stream_under_the_eng_selection() {
        let tmp = Scratch::new("remembered-eng");
        let root = tmp.0.clone();
        disc_c(&root);
        let title = scan_title(&disc_c_scan(), 0);
        let audio = [(1, AudioOverride::Drop), (2, AudioOverride::Keep { order: Some(0), default: true })];
        let remembered = remembered_for(&title.streams, &audio, &[]);
        write(&root.join("remembered.json"), serde_json::to_string(&remembered).unwrap());
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-c").unwrap();
        let options = PlanOptions { remembered: Some("remembered.json".into()), ..PlanOptions::default() };
        let decided = |label: &str| {
            let doc = decide_doc(&read_decide_inputs(&ctx, &rec, label, None, None, &options).unwrap());
            assert_eq!(doc.reconcile.selection, if label == "eng-only" { Selection::Eng } else { Selection::All });
            results_of(&doc.decision).decision.clone()
        };
        let eng = decided("eng-only");
        assert_eq!(kept_audio(&eng), [(2, true)]);
        assert_eq!(eng.audio.dropped, Vec::new());
        assert_eq!(eng.audio.confidence, 1.0);
        assert_eq!(layout_streams(&eng), [0, 2]);
        let all = decided("all-tracks");
        assert_eq!(kept_audio(&all), [(2, true)]);
        assert_eq!(all.audio.dropped, vec![(1, AudioDrop::Flagged { flags: 4 })]);
        assert_eq!(all.audio.confidence, 1.0);
        assert_eq!(layout_streams(&all), [0, 2]);
    }

    /// The remembered answers of `decide_applies_a_remembered_decisions_track_overrides` for recs/disc-b's title 0,
    /// without a list of streams (a file written before the list existed).
    fn disc_b_remembered() -> Remembered {
        let title = scan_title(&disc_b_scan(), 0);
        let audio = [
            (1, AudioOverride::Drop),
            (2, AudioOverride::Drop),
            (3, AudioOverride::Keep { order: Some(0), default: true }),
            (4, AudioOverride::Drop),
        ];
        let subtitles = [(5, SubtitleOverride::Keep { role: SubtitleRole::Sdh })];
        remembered_for(&title.streams, &audio, &subtitles)
    }

    /// recs/disc-b's `label` decided with `remembered` given as `--remembered`.
    fn decided_b_with(root: &Path, label: &str, remembered: &Remembered) -> FileDecision {
        write(&root.join("remembered.json"), serde_json::to_string(remembered).unwrap());
        let ctx = Ctx::for_test(root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let options = PlanOptions { remembered: Some("remembered.json".into()), ..PlanOptions::default() };
        let doc = decide_doc(&read_decide_inputs(&ctx, &rec, label, None, None, &options).unwrap());
        results_of(&doc.decision).decision.clone()
    }

    /// recs/german under `root`: the feature of recs/disc-b with English and German sound and subtitles, and a rip of
    /// every stream of it.
    fn disc_german(root: &Path) {
        const SOUND: [(u32, &str); 5] = [(1, "Audio"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "6")];
        const PGS: [(u32, &str); 4] = [(1, "Subtitles"), (5, "S_HDMV/PGS"), (6, "PGS"), (7, "HDMV PGS Subtitles")];
        let of = |stream: &[(u32, &'static str)], language: &'static str| [stream, &[(3, language)]].concat();
        let (eng, deu) = (of(&SOUND, "eng"), of(&SOUND, "deu"));
        let (eng_pgs, deu_pgs) = (of(&PGS, "eng"), of(&PGS, "deu"));
        let streams = [(0, B_VIDEO), (1, &eng[..]), (2, &deu[..]), (3, &eng_pgs[..]), (4, &deu_pgs[..])];
        let rec = root.join("recs/german");
        write(&rec.join("scan.txt"), scan_text(&[(1, "Blu-ray disc")], &[(0, B_TITLE_0, &streams)]));
        write(&rec.join("tmdb.json"), tmdb_answer(4242));
        let all = rec.join("all-tracks");
        let summary = json!({"ok": true, "title": 0, "profile": "C:\\made-up\\all-tracks.mmcp.xml"});
        write(&all.join("rip-summary.json"), summary.to_string());
        let (sound, pgs) = (("audio", "AC-3", Some(6)), ("subtitles", "HDMV PGS", None));
        let tracks = [("video", "AVC/H.264/MPEG-4p10", None), sound, sound, pgs, pgs];
        let mut ident: Value = serde_json::from_str(&ident_b(&tracks, 5, 3_000_500_000_000)).unwrap();
        for german in [2, 4] {
            ident["tracks"][german]["properties"]["language"] = json!("ger");
        }
        write(&all.join("mkvmerge.json"), ident.to_string());
        write(&all.join("rip.txt"), RIP);
    }

    /// Part 9.1 of the what-to-keep design (plan 3, Review Focus 3): the "drop" that the rules from before the choices
    /// wrote for every German track does not keep out a language chosen since.
    #[test]
    fn an_old_file_keeps_no_new_language_out() {
        let tmp = Scratch::new("remembered-new-language");
        let root = tmp.0.clone();
        disc_german(&root);
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/german").unwrap();
        let decided = |options: &PlanOptions| {
            let inputs = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, options).unwrap();
            let doc = decide_doc(&inputs);
            let PlanEntry::Results(plan) = &doc.plan else {
                panic!("the plan was skipped: {:?}", doc.plan);
            };
            (plan.plan.clone(), results_of(&doc.decision).decision.clone())
        };
        let streams = |decision: &FileDecision| {
            let sound: Vec<u32> = decision.audio.kept.iter().map(|track| track.stream).collect();
            (sound, decision.subtitles.kept.iter().map(|track| track.stream).collect::<Vec<u32>>())
        };
        // The file of a job from before the choices, as it was written then.
        let (plan, before) = decided(&PlanOptions::default());
        assert_eq!(streams(&before), (vec![1], vec![3]));
        let answers = remembered::Overrides {
            identity: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 4242 }),
            ..remembered::Overrides::default()
        };
        let typed = disc::disc(&parse(&fs::read_to_string(root.join("recs/german/scan.txt")).unwrap())).unwrap();
        let fingerprint = "0123456789ABCDEF0123456789ABCDEF";
        let file = remember(fingerprint, &typed, &plan, &[before], &answers, &Made::default()).unwrap();
        let text = serde_json::to_string(&file).unwrap();
        assert!(!text.contains(r#""by""#) && !text.contains(r#""keep":"#), "{text}");
        assert_eq!(text.matches(r#""action":"drop""#).count(), 2, "{text}");
        write(&root.join("remembered.json"), text);

        let old = PlanOptions { remembered: Some("remembered.json".into()), ..PlanOptions::default() };
        assert_eq!(streams(&decided(&old).1), (vec![1], vec![3]));
        let mut keep = todays_answers();
        keep.set(Key::SoundLanguages, Some("own,deu")).unwrap();
        keep.set(Key::SubtitleLanguages, Some("deu")).unwrap();
        write(&root.join("settings.json"), json!({"keep": keep}).to_string());
        let changed = PlanOptions { settings: Some("settings.json".into()), ..old };
        assert_eq!(streams(&decided(&changed).1), (vec![1, 2], vec![4]));
    }

    /// Part 9.1 of the what-to-keep design: the mark of a remembered entry is in the decision, so that the review can
    /// tell the user's "drop" from one that only the rules wrote.
    #[test]
    fn a_remembered_mark_goes_on_to_the_decision() {
        let tmp = Scratch::new("remembered-marks");
        let root = tmp.0.clone();
        disc_german(&root);
        let keep = todays_answers();
        write(&root.join("settings.json"), json!({"keep": keep}).to_string());
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/german").unwrap();
        let options = PlanOptions { settings: Some("settings.json".into()), ..PlanOptions::default() };
        let doc = decide_doc(&read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap());
        let PlanEntry::Results(plan) = &doc.plan else {
            panic!("the plan was skipped: {:?}", doc.plan);
        };
        let answers = remembered::Overrides {
            identity: Some(TmdbIdentity { kind: TmdbKind::Movie, id: 4242 }),
            audio: vec![remembered::AudioTrackOverride { title: 0, stream: 2, action: AudioOverride::Drop }],
            ..remembered::Overrides::default()
        };
        let typed = disc::disc(&parse(&fs::read_to_string(root.join("recs/german/scan.txt")).unwrap())).unwrap();
        let first = results_of(&doc.decision).decision.clone();
        let made = Made { keep: Some(&keep), ..Made::default() };
        let file = remember("0123456789ABCDEF0123456789ABCDEF", &typed, &plan.plan, &[first], &answers, &made).unwrap();
        write(&root.join("remembered.json"), serde_json::to_string(&file).unwrap());

        let options = PlanOptions { remembered: Some("remembered.json".into()), ..options };
        let doc = decide_doc(&read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap());
        let next = serde_json::to_value(&results_of(&doc.decision).decision).unwrap();
        assert_eq!(next["audio"]["remembered_by"], json!([[1, "rules"], [2, "user"]]));
        assert_eq!(next["subtitles"]["remembered_by"], json!([[3, "rules"], [4, "rules"]]));
    }

    /// KP3-E23: a file made under the job's own answers settles the subtitles of its title, also a track that has no
    /// entry in it. Under other answers it does not.
    #[test]
    fn a_file_read_whole_settles_the_subtitles_of_its_title() {
        let tmp = Scratch::new("remembered-whole");
        let root = tmp.0.clone();
        disc_german(&root);
        let typed = disc::disc(&parse(&fs::read_to_string(root.join("recs/german/scan.txt")).unwrap())).unwrap();
        let sound = [(1, AudioOverride::Keep { order: Some(0), default: false })];
        let mut file = remembered_for(&typed.title(0).unwrap().streams, &sound, &[]);
        file.keep = Some(todays_answers());
        write(&root.join("remembered.json"), serde_json::to_string(&file).unwrap());
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/german").unwrap();
        let options = PlanOptions {
            settings: Some("settings.json".into()),
            remembered: Some("remembered.json".into()),
            ..PlanOptions::default()
        };
        for (commentaries, confidence) in [("leave_out", 1.0), ("keep", 0.9)] {
            let mut keep = todays_answers();
            keep.set(Key::Commentaries, Some(commentaries)).unwrap();
            write(&root.join("settings.json"), json!({"keep": keep}).to_string());
            let doc = decide_doc(&read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap());
            let subtitles = &results_of(&doc.decision).decision.subtitles;
            assert_eq!(subtitles.kept.iter().map(|track| track.stream).collect::<Vec<u32>>(), [3], "{commentaries}");
            assert_eq!(subtitles.confidence, confidence, "{commentaries}");
        }
    }

    /// Whether any track of `decision` was decided by a remembered answer.
    fn uses_remembered(decision: &FileDecision) -> bool {
        decision.audio.dropped.iter().any(|(_, why)| *why == AudioDrop::Remembered)
            || decision.subtitles.dropped.iter().any(|(_, why)| *why == SubtitleDrop::Remembered)
            || decision.subtitles.kept.iter().any(|track| track.decided_by == "remembered")
            || decision.audio.confidence == 1.0
    }

    /// The remembered-stream-list design: a remembered decision that keeps the scan title's own list decides exactly
    /// as one without a list, under both selections. The list is compared over the scan title, so the eng selection,
    /// which rips fewer streams, does not make it differ.
    #[test]
    fn a_remembered_decision_with_the_scans_own_list_decides_the_same() {
        let tmp = Scratch::new("remembered-list-same");
        let root = tmp.0.clone();
        disc_b(&root);
        let without = disc_b_remembered();
        let mut with = without.clone();
        with.titles[0].streams = Some(remembered::stream_list(&scan_title(&disc_b_scan(), 0).streams));
        for label in ["all-tracks", "eng-only"] {
            let before = decided_b_with(&root, label, &without);
            let after = decided_b_with(&root, label, &with);
            assert_eq!(after, before, "{label}");
            assert!(uses_remembered(&after), "{label}: {after:?}");
            assert!(!after.reviews.contains(&ReviewReason::RememberedStreamsDiffer), "{label}: {:?}", after.reviews);
        }
    }

    /// The owner's ruling of 2026-12-01 (the remembered-stream-list design): a remembered decision given for another
    /// list of streams (one stream fewer, or one more of an existing signature) is not applied. The tracks are decided
    /// as without `--remembered`, and the title is held with remembered_streams_differ.
    #[test]
    fn a_remembered_decision_for_another_list_is_held_and_not_applied() {
        let tmp = Scratch::new("remembered-list-differs");
        let root = tmp.0.clone();
        disc_b(&root);
        let own = remembered::stream_list(&scan_title(&disc_b_scan(), 0).streams);
        let fewer = own[..own.len() - 1].to_vec();
        let mut more = own.clone();
        more.push(remembered::StreamSignature { position: own[0].position + 7, ..own[0].clone() });
        for (name, list) in [("one stream fewer", fewer), ("one stream more", more)] {
            let mut remembered = disc_b_remembered();
            remembered.titles[0].streams = Some(list);
            for label in ["all-tracks", "eng-only"] {
                let decision = decided_b_with(&root, label, &remembered);
                assert!(decision.reviews.contains(&ReviewReason::RememberedStreamsDiffer), "{name}, {label}: {:?}", decision.reviews);
                assert_eq!(decision.disposition, Disposition::NeedsReview, "{name}, {label}");
                assert!(!uses_remembered(&decision), "{name}, {label}: {decision:?}");
                let plain = doc_b(&root, label);
                let plain = &results_of(&plain.decision).decision;
                assert_eq!(decision.audio, plain.audio, "{name}, {label}");
                assert_eq!(decision.subtitles, plain.subtitles, "{name}, {label}");
            }
        }
        // The command prints the reason with the decision.
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--remembered", "remembered.json"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(out.contains("\"remembered_streams_differ\""), "{out}");
    }

    /// `replay_remembered` (the PR #6 review's V14): None without the flag and for a file `plan_doc` refuses, missing
    /// or unparsable, whose plan and decision are then skipped as before; the parsed decision for a file it reads.
    #[test]
    fn replay_remembered_is_none_without_the_flag_and_for_a_file_plan_refuses() {
        let tmp = Scratch::new("replay-remembered");
        let root = tmp.0.clone();
        disc_b(&root);
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        assert_eq!(replay_remembered(&ctx, &PlanOptions::default()), None);
        let given = |name: &str| PlanOptions { remembered: Some(name.into()), ..PlanOptions::default() };
        write(&root.join("unparsable.json"), "{");
        for name in ["missing.json", "unparsable.json"] {
            assert_eq!(replay_remembered(&ctx, &given(name)), None, "{name}");
            let doc = decide_doc(&read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &given(name)).unwrap());
            let PlanEntry::Skipped { skipped } = &doc.plan else { panic!("{name}: the plan was not skipped") };
            assert!(skipped.contains(name), "{skipped}");
            assert_eq!(doc.decision, DecisionEntry::Skipped { skipped: format!("no plan: {skipped}") });
        }
        let remembered = remembered_for(&scan_title(&disc_b_scan(), 0).streams, &[(1, AudioOverride::Drop)], &[]);
        write(&root.join("remembered.json"), serde_json::to_string(&remembered).unwrap());
        assert_eq!(replay_remembered(&ctx, &given("remembered.json")), Some(remembered));
    }

    #[test]
    fn decide_refuses_a_relative_library_root_with_exit_2_naming_the_key() {
        let tmp = Scratch::new("relative-root");
        let root = tmp.0.clone();
        disc_b(&root);
        let not_absolute = |key: &str, value: &str| {
            format!(
                "settings.json: {key}: {key} {value} is not an absolute path: a library root must be a UNC path, a \
                 drive-letter path or a path from / (spec 7, 14)"
            )
        };
        let cases = [
            (json!({"movies_root": "Movies"}), not_absolute("movies_root", "Movies")),
            (json!({"tv_root": "D:Shows"}), not_absolute("tv_root", "D:Shows")),
            (
                json!({"movies_root": "  "}),
                "settings.json: movies_root: movies_root is blank: a library root must be an absolute path (spec 7, 14)"
                    .to_string(),
            ),
            (json!({"movies_root": "Movies", "tv_root": "Shows"}), not_absolute("movies_root", "Movies")),
        ];
        for (settings, line) in cases {
            write(&root.join("settings.json"), settings.to_string());
            let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--settings", "settings.json"]);
            assert_eq!((code, out.as_str(), err), (2, "", format!("lazymkv-dev decide: error: {line}\n")), "{settings}");
        }
        // The reader refuses it the same way, so lazymkvctl and the engine's replay meet the same rule (OR13).
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let options = PlanOptions { settings: Some(PathBuf::from("settings.json")), ..PlanOptions::default() };
        let refused = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &options).unwrap_err();
        assert_eq!(refused, Refused { code: 2, line: not_absolute("movies_root", "Movies") });
    }

    #[test]
    fn an_absolute_posix_root_is_accepted() {
        let tmp = Scratch::new("absolute-root");
        let root = tmp.0.clone();
        disc_b(&root);
        for library in ["/srv/media/Movies", r"\\nas\media\Movies", r"D:\Movies"] {
            write(&root.join("settings.json"), json!({"movies_root": library}).to_string());
            let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--settings", "settings.json"]);
            assert_eq!((code, err.as_str()), (0, ""), "{library}");
            let value: Value = serde_json::from_str(&out).unwrap();
            assert_eq!(value["plan"]["settings"]["movies_root"], json!(library));
        }
    }

    /// LF-R15: `--folder` gives the path and the reason that the engine's look at the library gave, and a file that is
    /// no folder.json exits 2, naming it.
    #[test]
    fn a_folder_file_gives_the_folder_and_the_question() {
        let tmp = Scratch::new("decision-folder");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("recs/disc-b/thediscdb-hash.json"), discdb_answer());
        write(&root.join("recs/disc-b/tmdb.json"), tmdb_answer(4242));
        write(&root.join("settings.json"), json!({"movies_root": "/srv/media/Movies"}).to_string());
        let words = ["recs/disc-b", "all-tracks", "--settings", "settings.json"];
        let with = |folder: Value| {
            write(&root.join("folder.json"), folder.to_string());
            run_in(&root, &[&words[..], &["--folder", "folder.json"]].concat())
        };
        let decided = |(code, out, err): (i32, String, String)| {
            assert_eq!((code, err.as_str()), (0, ""));
            let doc: Value = serde_json::from_str(&out).unwrap();
            let decision = &doc["decision"]["decision"];
            (decision["path"]["components"][0].clone(), decision["reviews"].clone())
        };
        let namers = json!("Made Up Film (2001) {tmdb-4242}");
        assert_eq!(decided(run_in(&root, &words)), (namers.clone(), json!([])));
        let file = |using: Value, open: bool| {
            json!({"format": "lazymkv folder v1", "identity": {"kind": "movie", "id": 4242}, "using": using,
                   "found": [{"name": "Made Up Film (2001)"}], "open": open})
        };
        let by_hand = json!("Made Up Film (2001)");
        assert_eq!(decided(with(file(by_hand.clone(), false))), (by_hand.clone(), json!([])));
        assert_eq!(decided(with(file(Value::Null, true))), (namers.clone(), json!(["folder_found"])));
        let mut another = file(by_hand, false);
        another["identity"]["id"] = json!(9999);
        assert_eq!(decided(with(another)), (namers, json!([])), "another film's file says nothing");

        let refused = |folder: Value| {
            let (code, out, err) = with(folder);
            assert_eq!((code, out.as_str()), (2, ""));
            err.strip_prefix("lazymkv-dev decide: error: folder.json: ").unwrap_or_else(|| panic!("{err}")).to_string()
        };
        let mut newer = file(Value::Null, true);
        newer["format"] = json!("lazymkv folder v2");
        assert_eq!(refused(newer), "the format is \"lazymkv folder v2\", not \"lazymkv folder v1\"\n");
        assert_eq!(refused(file(json!("../out"), false)), "folder: \"../out\" is not the name of a folder\n");
        let mut season = file(json!("Made Up Film (2001)"), false);
        season["seasons"] = json!({"1": ".."});
        assert_eq!(refused(season), "folder: \"..\" is not the name of a folder\n");
        assert!(refused(json!({"format": "lazymkv folder v1"})).starts_with("missing field"));
    }

    #[test]
    fn a_printed_document_reads_back_whole() {
        let tmp = Scratch::new("decision-read-back");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join("recs/disc-b/thediscdb-hash.json"), discdb_answer());
        write(&root.join("recs/disc-b/tmdb.json"), tmdb_answer(4242));
        let doc = doc_b(&root, "all-tracks");
        // TheDiscDB's matches are a list of entries sorted by database index (the interfaces' "Keyed collections").
        let PlanEntry::Results(plan) = &doc.plan else {
            panic!("the plan was skipped: {:?}", doc.plan);
        };
        assert_eq!(plan.plan.evidence.discdb_matches, vec![DiscDbMatch { discdb_index: 0, title: 0 }]);
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks"]);
        assert_eq!((code, err.as_str()), (0, ""));
        let read: DecideDoc = serde_json::from_str(&out).unwrap();
        assert_eq!(read, doc);
        // A skipped section reads back as skipped.
        let skipped: DecisionEntry = serde_json::from_value(json!({"skipped": "made-up"})).unwrap();
        assert_eq!(skipped, DecisionEntry::Skipped { skipped: "made-up".to_string() });
    }

    #[test]
    fn the_command_is_registered_with_its_synopsis() {
        let row = crate::COMMANDS.iter().find(|(name, _, _)| *name == "decide");
        assert_eq!(
            row.map(|(_, _, synopsis)| *synopsis),
            Some(
                "(<slug> <label> | --rec DIR) [--text DIR] [--selection all|eng] [--settings FILE] [--tmdb-search FILE] \
                 [--tmdb-record FILE] [--remembered FILE] [--overrides FILE] [--again FILE] [--menu MAP] \
                 [--sessions FILE] [--planned FILE] [--folder FILE]"
            )
        );
    }

    /// recs/disc-a with its eng-only rip label (`recording`).
    fn disc_a(root: &Path) {
        recording(root);
    }

    /// recs/disc-a with its level folders and both subtitle streams' OCR text under text/disc-a/eng-only/subs-ocr, as
    /// `a_rip_label_gives_reconcile_audio_subtitles_and_reviews_in_one_document` lays it out.
    fn disc_a_with_text(root: &Path) {
        let label = recording(root);
        level_folders(&label);
        subtitles(&label, Some(&root.join("text/disc-a/eng-only/subs-ocr")), &[]);
    }

    /// recs/disc-b with its forced-kept rip label.
    fn disc_b_forced_kept(root: &Path) {
        disc_b(root);
        forced_kept(root);
    }

    /// recs/disc-b with TheDiscDB's and TMDb's answers and settings.json naming /srv/media/Movies, as
    /// `a_settings_file_gives_decides_own_decision_its_final_path` lays it out.
    fn disc_b_with_settings(root: &Path) {
        disc_b(root);
        write(&root.join("recs/disc-b/thediscdb-hash.json"), discdb_answer());
        write(&root.join("recs/disc-b/tmdb.json"), tmdb_answer(4242));
        write(&root.join("settings.json"), json!({"movies_root": "/srv/media/Movies"}).to_string());
    }

    /// The folder of decide's characterised documents (Task 17, K5).
    fn characterisation_dir() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cmd/decide/characterisation")
    }

    /// `out` with the scratch root written as `<root>`, in its JSON-escaped and its plain spelling, and then each
    /// JSON-escaped Windows separator (`\\` in the printed text) written as `/`, so the files compare equal on every OS.
    /// The stored files were written in this masked form, so no comparison sees how decide spells a path's separators.
    fn masked(out: &str, root: &Path) -> String {
        let plain = root.display().to_string();
        let escaped = plain.replace('\\', "\\\\");
        out.replace(&escaped, "<root>").replace(&plain, "<root>").replace("\\\\", "/")
    }

    /// Where `printed` first differs from `stored`, as `<JSON path> (<stored> vs <printed>)` with `at` the path so far,
    /// or None when they are equal (R29.c1, R29.c1a). Object keys and their order, arrays, strings, bools and nulls
    /// compare exactly; an integer and a float always differ; two integers compare exactly; and two floats are equal
    /// when `|a - b| <= 1e-12 * max(|a|, |b|, 1.0)`.
    fn first_difference(stored: &Value, printed: &Value, at: &str) -> Option<String> {
        match (stored, printed) {
            (Value::Object(a), Value::Object(b)) => {
                let (keys_a, keys_b): (Vec<&String>, Vec<&String>) = (a.keys().collect(), b.keys().collect());
                if keys_a != keys_b {
                    return Some(format!("{at} (keys {keys_a:?} vs {keys_b:?})"));
                }
                a.iter().zip(b.values()).find_map(|((key, x), y)| first_difference(x, y, &format!("{at}.{key}")))
            }
            (Value::Array(a), Value::Array(b)) if a.len() != b.len() => {
                Some(format!("{at} (length {} vs {})", a.len(), b.len()))
            }
            (Value::Array(a), Value::Array(b)) => {
                a.iter().zip(b).enumerate().find_map(|(i, (x, y))| first_difference(x, y, &format!("{at}[{i}]")))
            }
            (Value::Number(a), Value::Number(b)) => {
                let same = if a.is_f64() != b.is_f64() {
                    false
                } else if !a.is_f64() {
                    a == b
                } else {
                    let (x, y) = (a.as_f64().unwrap(), b.as_f64().unwrap());
                    (x - y).abs() <= 1e-12 * x.abs().max(y.abs()).max(1.0)
                };
                (!same).then(|| format!("{at} ({stored} vs {printed})"))
            }
            _ => (stored != printed).then(|| format!("{at} ({stored} vs {printed})")),
        }
    }

    #[test]
    fn the_characterisation_comparison_allows_a_last_digit_float_difference_and_names_any_other_difference() {
        // One unit in the last place apart, as the Windows runtime, glibc and Apple's libm can be (R29.c1).
        let stored: f64 = 0.1 + 0.2;
        let printed = f64::from_bits(stored.to_bits() + 1);
        assert_eq!(first_difference(&json!({"a": [stored]}), &json!({"a": [printed]}), "$"), None);
        assert_eq!(
            first_difference(&json!({"a": [1.0, 2.0]}), &json!({"a": [1.0, 2.000001]}), "$").as_deref(),
            Some("$.a[1] (2.0 vs 2.000001)")
        );
        // A number's type is part of the document: an integer and a float of the same value differ.
        assert_eq!(first_difference(&json!(1.0), &json!(1), "$").as_deref(), Some("$ (1.0 vs 1)"));
        // Integers compare exactly, even where the float tolerance would let them pass.
        assert_eq!(
            first_difference(&json!(1_000_000_000_000_000_i64), &json!(1_000_000_000_000_001_i64), "$").as_deref(),
            Some("$ (1000000000000000 vs 1000000000000001)")
        );
        assert_eq!(
            first_difference(&json!({"a": 1, "b": 2}), &json!({"b": 2, "a": 1}), "$").as_deref(),
            Some(r#"$ (keys ["a", "b"] vs ["b", "a"])"#)
        );
        let strings = first_difference(&json!({"s": "x"}), &json!({"s": "y"}), "$");
        assert_eq!(strings.as_deref(), Some(r#"$.s ("x" vs "y")"#));
        assert_eq!(first_difference(&json!([1, 2]), &json!([1]), "$").as_deref(), Some("$ (length 2 vs 1)"));
        assert_eq!(first_difference(&json!([null]), &json!([false]), "$").as_deref(), Some("$[0] (null vs false)"));
        assert_eq!(first_difference(&json!([true, null, "x"]), &json!([true, null, "x"]), "$"), None);
    }

    /// decide's output on each made-up fixture is its characterised document (Task 17, K5), with the matching exit
    /// code. On every OS the two compare structurally through `first_difference` (R29.c1): some numbers come from
    /// audio measures computed through the C library's pow, cos, sin and hypot, whose last digit differs between the
    /// Windows runtime, glibc and Apple's libm, so two floats may differ by 1e-12 of their size and everything else,
    /// a number's type included, must match. On Windows, where the files were written, the output must also equal its
    /// file byte for byte after `masked` (R29.c1a); nothing else pins these fixtures' bytes, so the Windows leg of this
    /// test does, except the path separators, which `masked` writes as `/` on every OS. The files are K5's evidence,
    /// written once on the code before the split (Task 17), and are never regenerated (R29.c1).
    #[test]
    fn decide_prints_the_characterised_document_for_each_made_up_fixture() {
        let cases: [(&str, fn(&Path), &[&str]); 8] = [
            ("disc-a-eng-only.json", disc_a, &["recs/disc-a", "eng-only"]),
            ("disc-a-eng-only-all.json", disc_a, &["recs/disc-a", "eng-only", "--selection", "all"]),
            ("disc-a-eng-only-text.json", disc_a_with_text, &["recs/disc-a", "eng-only", "--text", "text"]),
            ("disc-b-all-tracks.json", disc_b, &["recs/disc-b", "all-tracks"]),
            ("disc-b-eng-only.json", disc_b, &["recs/disc-b", "eng-only"]),
            ("disc-b-extra.json", disc_b, &["recs/disc-b", "extra"]),
            ("disc-b-forced-kept.json", disc_b_forced_kept, &["recs/disc-b", "forced-kept"]),
            (
                "disc-b-all-tracks-settings.json",
                disc_b_with_settings,
                &["recs/disc-b", "all-tracks", "--settings", "settings.json"],
            ),
        ];
        let folder = characterisation_dir();
        let mut differing = Vec::new();
        for (name, setup, args) in cases {
            let tmp = Scratch::new("characterised");
            let root = tmp.0.clone();
            setup(&root);
            let (code, out, err) = run_in(&root, args);
            assert_eq!(err, "", "{name}");
            let printed = masked(&out, &root);
            let path = folder.join(name);
            let stored = fs::read_to_string(&path)
                .unwrap_or_else(|error| {
                    panic!(
                        "{}: {error}: the characterised documents are K5's evidence, written once on the code before \
                         the split (Task 17); restore the file from git, never regenerate it (R29.c1)",
                        path.display()
                    )
                })
                .replace("\r\n", "\n");
            let value: Value = serde_json::from_str(&stored).unwrap();
            let want = if value["reconcile"]["exit_code"] == json!(0) { 0 } else { 1 };
            if code != want {
                differing.push(format!("{name}: exit code ({want} vs {code})"));
                continue;
            }
            let structural = match serde_json::from_str::<Value>(&printed) {
                Ok(output) => first_difference(&value, &output, "$"),
                Err(error) => Some(format!("decide's output is not JSON ({error})")),
            };
            // R29.c1a: on Windows, where the files were written, the bytes are pinned too.
            let bytes = || {
                let mut lines = stored.lines().zip(printed.lines()).enumerate();
                match lines.find(|(_, (a, b))| a != b) {
                    Some((i, (a, b))) => format!("line {} differs on Windows ({a} vs {b})", i + 1),
                    None => format!("the bytes differ on Windows ({} vs {} bytes)", stored.len(), printed.len()),
                }
            };
            let difference = structural.or_else(|| (cfg!(windows) && printed != stored).then(bytes));
            differing.extend(difference.map(|at| format!("{name}: {at}")));
        }
        assert!(differing.is_empty(), "characterisation files that differ from decide's output: {differing:?}");
    }

    #[test]
    fn run_prints_the_rendering_of_the_read_inputs() {
        let tmp = Scratch::new("read-then-render");
        let root = tmp.0.clone();
        let label = recording(&root);
        level_folders(&label);
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-a").unwrap();
        let inputs = read_decide_inputs(&ctx, &rec, "eng-only", None, None, &PlanOptions::default()).unwrap();
        let printed = dumps(&serde_json::to_value(decide_doc(&inputs)).unwrap(), Style::INDENT1_ASCII);
        let (code, out, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!((code, out, err.as_str()), (0, format!("{printed}\n"), ""));
    }

    #[test]
    fn the_renderer_reads_no_file() {
        let tmp = Scratch::new("render-no-file");
        let root = tmp.0.clone();
        disc_b(&root);
        forced_kept(&root);
        write(&root.join("recs/disc-b/thediscdb-hash.json"), discdb_answer());
        write(&root.join("recs/disc-b/tmdb.json"), tmdb_answer(4242));
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let inputs = read_decide_inputs(&ctx, &rec, "forced-kept", None, None, &PlanOptions::default()).unwrap();
        let before = decide_doc(&inputs);
        // The file facts reached the inputs: MD5s, profiles and subtitle events.
        let facts = &results_of(&before.decision).facts;
        assert!(
            !facts.md5_streams.is_empty() && !facts.profile_streams.is_empty() && !facts.event_streams.is_empty(),
            "{facts:?}"
        );
        fs::remove_dir_all(root.join("recs")).unwrap();
        assert_eq!(decide_doc(&inputs), before);
    }

    #[test]
    fn a_title_the_scan_lacks_is_refused_by_the_reader_with_code_2() {
        let tmp = Scratch::new("reader-refuses");
        let root = tmp.0.clone();
        let label = recording(&root);
        write(&label.join("rip-summary.json"), "{\"ok\": true, \"title\": 7}");
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-a").unwrap();
        let refused = read_decide_inputs(&ctx, &rec, "eng-only", None, None, &PlanOptions::default()).unwrap_err();
        assert_eq!(refused, Refused { code: 2, line: "the scan lists no title 7".to_string() });
    }

    #[test]
    fn the_engine_document_appends_the_rule_and_lazymkv_versions() {
        let tmp = Scratch::new("engine-doc");
        let root = tmp.0.clone();
        recording(&root);
        let doc = doc_of(&root, "eng-only", None, None).unwrap();
        let engine = EngineDecideDoc {
            doc: doc.clone(),
            audio_rule_version: RULE_VERSION,
            lazymkv_version: lazymkv_core::VERSION.to_string(),
        };
        let value = serde_json::to_value(&engine).unwrap();
        let keys: Vec<&str> = value.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(
            keys,
            ["slug", "label", "reconcile", "audio", "subtitles", "reviews", "plan", "decision", "audio_rule_version",
             "lazymkv_version"]
        );
        assert_eq!((value["audio_rule_version"].clone(), value["lazymkv_version"].clone()), (json!(1), json!("0.0.0")));
        let mut without = value.clone();
        let map = without.as_object_mut().unwrap();
        map.remove("audio_rule_version");
        map.remove("lazymkv_version");
        assert_eq!(without, serde_json::to_value(&doc).unwrap());
    }

    #[test]
    fn the_engines_subtitles_entry_is_the_no_ocr_text_skip() {
        let expected =
            SubtitleEntry::Skipped { skipped: "no OCR text (give --text DIR or LAZYMKV_OCR_TEXT)".to_string() };
        assert_eq!(no_text_entry(), expected);
        let tmp = Scratch::new("no-text-entry");
        let root = tmp.0.clone();
        recording(&root);
        assert_eq!(doc_of(&root, "eng-only", None, None).unwrap().subtitles, expected);
    }

    /// The made-up map's `disc.disc_id_sha1` (`menu::FIXTURE`).
    const MAP_ID: &str = "0123456789ABCDEF0123456789ABCDEF01234567";
    /// The made-up map's folder under the scratch root, as `--menu` is given it.
    const MAP_DIR: &str = "maps/made-up-1";

    /// recs/disc-b (`disc_b`; its title 0 is 00800.mpls, the made-up map's playlist), the made-up map in MAP_DIR, and a
    /// meta.json naming `disc_id`, written into this scratch copy only: plan reads meta.json's disc ID, so `disc_b`
    /// itself never writes one and the characterised documents stay as they are.
    fn disc_b_with_map(root: &Path, disc_id: &str) {
        disc_b(root);
        write(&root.join("recs/disc-b/meta.json"), json!({"disc_id": disc_id}).to_string());
        write(&root.join(MAP_DIR).join(menu::FILE_NAME), menu::FIXTURE);
    }

    /// The made-up map with the disc ID it names, no off-decision and no playlist read.
    fn fixture_input() -> MenuInput {
        MenuInput {
            map: menu::read(menu::FIXTURE).unwrap(),
            disc_id: Ok(DiscId::Known(MAP_ID.into())),
            off: menu::OffDecisions::default(),
            playlists: BTreeMap::new(),
        }
    }

    /// 00800.mpls of recs/disc-b's title 0, made up: one play item whose audio table has one DTS-HD MA (0x86) English
    /// entry per audio stream of the title without the core flag (streams 1 and 3), so no tie is a conflict (MR-9).
    fn playlist_b() -> Vec<u8> {
        menu::made_up_playlist(&[menu::MadeUpItem {
            clip: "00055",
            in_time: 0,
            out_time: 135_000_000,
            audio: vec![(0x1100, 0x86, "eng"), (0x1101, 0x86, "eng")],
            subtitles: vec![(0x1200, "eng")],
        }])
    }

    /// Writes `playlist_b` as recs/disc-b's nav/BDMV/PLAYLIST/00800.mpls.
    fn with_playlist_b(root: &Path) {
        write(&root.join("recs/disc-b/nav/BDMV/PLAYLIST/00800.mpls"), playlist_b());
    }

    /// The made-up map with c002 (audio 2 of 00800, stream 3 of disc_b, level replayed, its audio unlike Play's, so
    /// its tie is `replay`) labelled `label`, built here so the shared fixture stays as it is.
    fn map_labelling_c002(label: &str) -> String {
        let mut map: Value = serde_json::from_str(menu::FIXTURE).unwrap();
        map["choices"][1]["label"] = json!(label);
        assert!(menu::read(&map.to_string()).is_ok());
        map.to_string()
    }

    /// recs/disc-b with the map of `map_labelling_c002(label)` in MAP_DIR, a meta.json naming `disc_id` when given, and
    /// 00800.mpls when `playlist`. Without the MD5s of all-tracks' manifest nothing says stream 3 is a copy of stream
    /// 1, so the content rule keeps it (as the verdict tests set it up).
    fn role_world(root: &Path, disc_id: Option<&str>, playlist: bool, label: &str) {
        disc_b(root);
        if let Some(disc_id) = disc_id {
            write(&root.join("recs/disc-b/meta.json"), json!({"disc_id": disc_id}).to_string());
        }
        write(&root.join(MAP_DIR).join(menu::FILE_NAME), map_labelling_c002(label));
        if playlist {
            with_playlist_b(root);
        }
        fs::remove_file(root.join("recs/disc-b/all-tracks/audio-levels-20ms-1-2-3-4/manifest.txt")).unwrap();
    }

    /// The renderer's inputs of recs/disc-b's all-tracks with the audio section measured against stream 1 and a keep
    /// verdict on stream 3, as the verdict tests set them up, and the same inputs with MAP_DIR's map, read as `run`
    /// reads it: (without the map, with it).
    fn keep_inputs(root: &Path) -> (DecideInputs, DecideInputs) {
        let ctx = Ctx::for_test(root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let mut plain = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &PlanOptions::default()).unwrap();
        plain.audio = vec![AudioEntry::Results(measured("1", &[("3", Verdict::Keep)], Some(false)))];
        let (_, map) = read_map(&ctx, MAP_DIR).unwrap();
        let off = read_off(&ctx, MAP_DIR).unwrap();
        let mut mapped = plain.clone();
        mapped.menu = Some(menu_input(&rec, map, off, &plain));
        (plain, mapped)
    }

    /// The rendered document as decide prints it, as a JSON value.
    fn printed_value(inputs: &DecideInputs) -> Value {
        serde_json::to_value(decide_doc(inputs)).unwrap()
    }

    #[test]
    fn a_menu_drop_prints_its_note_and_plays_stream() {
        let tmp = Scratch::new("menu-note");
        let root = tmp.0.clone();
        role_world(&root, Some(MAP_ID), true, "Commentary");
        let (plain, mapped) = keep_inputs(&root);
        let (without, with) = (printed_value(&plain), printed_value(&mapped));
        let notes = with["decision"]["decision"]["notes"].as_array().unwrap();
        let dropped: Vec<&Value> = notes.iter().filter(|note| note["note"] == json!("menu_dropped")).collect();
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0]["stream"], json!(3));
        assert_eq!(
            dropped[0]["detail"],
            json!("the disc's menu calls stream 3 a commentary (\"SETUP > AUDIO: Commentary\"); dropped on the menu's word")
        );
        assert_eq!(with["menu"]["roles"]["play"], json!(1));
        assert_eq!(with["menu"]["roles"]["off_stale"], json!([]));
        assert!(without["decision"]["decision"]["notes"].as_array().unwrap().iter().all(|n| n["note"] != json!("menu_dropped")));
    }

    #[test]
    fn a_stale_off_line_is_listed_and_decides_nothing() {
        // c002 reads "AUDIO: Commentary Off": the net catches it. A line written for other wording does not apply.
        let tmp = Scratch::new("menu-off-stale");
        let root = tmp.0.clone();
        role_world(&root, Some(MAP_ID), true, "Commentary Off");
        write(&root.join(MAP_DIR).join(menu::OFF_FILE_NAME), "role\tc002\tAUDIO: Commentary None\n");
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!((code, err.as_str()), (0, ""));
        let ran: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(ran["menu"]["roles"]["off_stale"], json!(["c002"]));
        assert!(ran["decision"]["decision"]["audio"].get("menu").is_none());
        // The line as it should be: the choice is read as a role, and the stream is dropped.
        write(&root.join(MAP_DIR).join(menu::OFF_FILE_NAME), "role\tc002\tAUDIO: Commentary Off\n");
        let (_, out, _) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        let ran: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(ran["decision"]["decision"]["audio"]["menu"][0]["outcome"], json!("dropped"));
    }

    #[test]
    fn a_two_field_off_file_is_refused_with_exit_2() {
        let tmp = Scratch::new("menu-off-two-fields");
        let root = tmp.0.clone();
        role_world(&root, Some(MAP_ID), true, "Commentary Off");
        write(&root.join(MAP_DIR).join(menu::OFF_FILE_NAME), "off\tc002\n");
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains("menu-off.tsv: line 1: expected \"off<TAB><choice id><TAB><the choice's text>\""), "{err}");
    }

    #[test]
    fn a_confirmed_role_drops_the_stream_and_changes_only_the_decision_and_menu_keys() {
        let tmp = Scratch::new("menu-role-drops");
        let root = tmp.0.clone();
        role_world(&root, Some(MAP_ID), true, "Commentary");
        let (plain, mapped) = keep_inputs(&root);
        let (without, with) = (printed_value(&plain), printed_value(&mapped));
        for key in ["slug", "label", "reconcile", "audio", "subtitles", "reviews", "plan"] {
            let shown = |value: &Value| dumps(&value[key], Style::INDENT1_ASCII);
            assert_eq!(shown(&with), shown(&without), "{key}");
        }
        assert!(without.get("menu").is_none());
        let decided = &with["decision"];
        let audio = &decided["decision"]["audio"];
        assert!(
            audio["dropped"].as_array().unwrap().contains(&json!([3, {"why": "menu", "role": "commentary"}])),
            "{}",
            audio["dropped"]
        );
        assert_eq!(audio["menu"][0]["stream"], json!(3));
        assert_eq!(audio["menu"][0]["choices"], json!(["c002"]));
        assert_eq!(audio["menu"][0]["outcome"], json!("dropped"));
        assert_eq!(decided["facts"]["menu_streams"], json!([3]));
        // Without the map, stream 3 is kept and nothing lists the menu.
        let plain_audio = &without["decision"]["decision"]["audio"];
        assert!(plain_audio["kept"].as_array().unwrap().iter().any(|track| track["stream"] == json!(3)));
        assert!(plain_audio.get("menu").is_none() && without["decision"]["facts"].get("menu_streams").is_none());
        let roles = &with["menu"]["roles"];
        assert_eq!((&roles["acts"], &roles["why"]), (&json!(true), &json!("")));
        let row = roles["audio"].as_array().unwrap().iter().find(|row| row["stream"] == json!(3)).unwrap();
        assert_eq!(
            row,
            &json!({"stream": 3, "role": "commentary", "tie": "replay", "choices": ["c002"], "play": false, "why": ""})
        );
        // `run` reads the same map, off-decisions and playlists: its menu key is the renderer's, and on the recording
        // as read (its audio section gives no verdict on stream 3) the menu's word alone drops the stream (MA-1).
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!((code, err.as_str()), (0, ""));
        let ran: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(ran["menu"], with["menu"]);
        let ran_audio = &ran["decision"]["decision"]["audio"];
        assert!(
            ran_audio["dropped"].as_array().unwrap().contains(&json!([3, {"why": "menu", "role": "commentary"}])),
            "{}",
            ran_audio["dropped"]
        );
        assert!(ran_audio["kept"].as_array().unwrap().iter().all(|track| track["stream"] != json!(3)));
        assert_eq!(ran_audio["menu"][0]["outcome"], json!("dropped"));
        assert_eq!(ran["decision"]["facts"]["menu_streams"], json!([3]));
    }

    #[test]
    fn a_map_whose_roles_confirm_nothing_changes_only_the_menu_key() {
        let tmp = Scratch::new("menu-only-key");
        let root = tmp.0.clone();
        disc_b_with_map(&root, MAP_ID);
        with_playlist_b(&root);
        let without = run_in(&root, &["recs/disc-b", "all-tracks"]);
        let with = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!((with.0, with.2.as_str(), without.2.as_str()), (without.0, "", ""));
        let value: Value = serde_json::from_str(&with.1).unwrap();
        assert!(value["menu"]["playlist"].is_string(), "the map gave no block: {}", value["menu"]);
        // The roles may act, and none confirms anything: the fixture's choices on streams 1 and 3 carry no role word.
        let roles = &value["menu"]["roles"];
        assert_eq!(roles["acts"], json!(true), "{roles}");
        let rows: Vec<(&Value, &Value)> =
            roles["audio"].as_array().unwrap().iter().map(|row| (&row["stream"], &row["why"])).collect();
        assert_eq!(rows, [(&json!(1), &json!("no role word")), (&json!(3), &json!("no role word"))]);
        // Every other key, its value and the key order: the printed text is the document without the map.
        assert_eq!(without_the_menu_key(&with.1), without.1);
        // The renderer: the same inputs with the map give the same document but for `menu`.
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let plain = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &PlanOptions::default()).unwrap();
        assert!(plain.menu.is_none());
        let mut mapped = plain.clone();
        mapped.menu = Some(fixture_input());
        let mut doc = decide_doc(&mapped);
        assert!(matches!(doc.menu, Some(MenuEntry::Results(_))), "{:?}", doc.menu);
        doc.menu = None;
        assert_eq!(doc, decide_doc(&plain));
    }

    #[test]
    fn an_identity_that_is_not_checked_confirms_nothing() {
        let tmp = Scratch::new("menu-role-not-checked");
        let root = tmp.0.clone();
        role_world(&root, None, true, "Commentary");
        let (plain, mapped) = keep_inputs(&root);
        let (without, with) = (printed_value(&plain), printed_value(&mapped));
        let roles = &with["menu"]["roles"];
        assert_eq!(roles["acts"], json!(false));
        assert_eq!(roles["why"], json!("the map's identity is not checked: the recording has no meta.json"));
        // The role is shown, with its strong tie, and confirms nothing (MR-5).
        assert_eq!(roles["audio"][1]["role"], json!("commentary"));
        assert_eq!(roles["audio"][1]["tie"], json!("replay"));
        assert_eq!(with["decision"], without["decision"]);
    }

    #[test]
    fn a_map_for_another_disc_is_skipped_and_drops_nothing() {
        let tmp = Scratch::new("menu-role-other-disc");
        let root = tmp.0.clone();
        role_world(&root, Some("FFFF"), true, "Commentary");
        let (plain, mapped) = keep_inputs(&root);
        let (without, with) = (printed_value(&plain), printed_value(&mapped));
        let skipped =
            format!("the map is for another disc: disc_id differs: the map's is {MAP_ID}, the disc's is FFFF");
        assert_eq!(with["menu"], json!({"skipped": skipped}));
        assert_eq!(with["decision"], without["decision"]);
    }

    #[test]
    fn without_the_recordings_playlist_nothing_is_confirmed() {
        let tmp = Scratch::new("menu-role-no-playlist");
        let root = tmp.0.clone();
        role_world(&root, Some(MAP_ID), false, "Commentary");
        let (plain, mapped) = keep_inputs(&root);
        let (without, with) = (printed_value(&plain), printed_value(&mapped));
        let roles = &with["menu"]["roles"];
        assert_eq!(roles["acts"], json!(false));
        assert_eq!(roles["why"], json!("playlist 00800: no such file"));
        assert_eq!(roles["audio"], json!([]));
        assert_eq!(with["decision"], without["decision"]);
    }

    #[test]
    fn a_role_on_plays_own_stream_confirms_nothing() {
        let tmp = Scratch::new("menu-role-plays-own");
        let root = tmp.0.clone();
        role_world(&root, Some(MAP_ID), true, "Commentary");
        // Play on the twin 00801, whose audio 1 is 00800's audio 2 by PID: c002's stream 3 is the stream plain Play
        // selects, so its commentary confirms nothing although its tie is `replay` (MR-17).
        let mut map: Value = serde_json::from_str(&map_labelling_c002("Commentary")).unwrap();
        map["play"]["effect"]["playlist"] = json!("00801");
        // Every choice's differs_from_play follows the effects again, as the format requires.
        let play = map["play"]["effect"].clone();
        for choice in map["choices"].as_array_mut().unwrap() {
            if choice["effect"].is_object() {
                choice["differs_from_play"] = json!(choice["effect"] != play);
            }
        }
        assert!(menu::read(&map.to_string()).is_ok());
        write(&root.join(MAP_DIR).join(menu::FILE_NAME), map.to_string());
        let twin = menu::made_up_playlist(&[menu::MadeUpItem {
            clip: "00055",
            in_time: 0,
            out_time: 135_000_000,
            audio: vec![(0x1101, 0x86, "eng")],
            subtitles: vec![],
        }]);
        write(&root.join("recs/disc-b/nav/BDMV/PLAYLIST/00801.mpls"), twin);
        let (plain, mapped) = keep_inputs(&root);
        let (without, with) = (printed_value(&plain), printed_value(&mapped));
        let roles = &with["menu"]["roles"];
        assert_eq!(roles["acts"], json!(true), "{roles}");
        let row = roles["audio"].as_array().unwrap().iter().find(|row| row["stream"] == json!(3)).unwrap();
        let shown = json!({"stream": 3, "role": "commentary", "tie": "replay", "choices": ["c002"], "play": true,
                           "why": "the stream plain Play selects"});
        assert_eq!(row, &shown);
        assert_eq!(with["decision"], without["decision"]);
    }

    #[test]
    fn a_malformed_off_file_exits_2_with_its_lines() {
        let tmp = Scratch::new("menu-role-bad-off");
        let root = tmp.0.clone();
        disc_b_with_map(&root, MAP_ID);
        let bad = "of\tc003\tA\noff\tx1\tA\n";
        write(&root.join(MAP_DIR).join(menu::OFF_FILE_NAME), bad);
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!((code, out.as_str()), (2, ""));
        let at = format!("{MAP_DIR}/{}", menu::OFF_FILE_NAME);
        let expected: Vec<String> = menu::parse_off(bad)
            .unwrap_err()
            .iter()
            .map(|problem| format!("lazymkv-dev decide: error: {at}: {problem}"))
            .collect();
        assert_eq!(expected.len(), 2);
        assert_eq!(err.lines().collect::<Vec<_>>(), expected);
        assert!(err.starts_with(&format!("lazymkv-dev decide: error: {at}: line 1: ")), "{err}");
    }

    #[test]
    fn an_off_decision_reaches_the_roles() {
        let tmp = Scratch::new("menu-role-off");
        let root = tmp.0.clone();
        // The net catches "Off" beside a role word: without a decision the stream has no role (MR-6).
        role_world(&root, Some(MAP_ID), true, "Commentary Off");
        let row_of = |root: &Path| -> (Value, Value) {
            let (code, out, err) = run_in(root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
            assert_eq!((code, err.as_str()), (0, ""));
            let value: Value = serde_json::from_str(&out).unwrap();
            let row = value["menu"]["roles"]["audio"].as_array().unwrap().iter().find(|row| row["stream"] == json!(3));
            (row.unwrap().clone(), value["decision"]["facts"]["menu_streams"].clone())
        };
        let (row, streams) = row_of(&root);
        let undecided = json!("undecided: c002 (menu-off.tsv)");
        assert_eq!((&row["role"], &row["why"], &streams), (&Value::Null, &undecided, &Value::Null));
        // Decided `role`: its words are read, and the decision has the confirmation.
        write(&root.join(MAP_DIR).join(menu::OFF_FILE_NAME), "role\tc002\tAUDIO: Commentary Off\n");
        let (row, streams) = row_of(&root);
        assert_eq!((&row["role"], &row["why"], &streams), (&json!("commentary"), &json!(""), &json!([3])));
        // Decided `off`: its words are not read.
        write(&root.join(MAP_DIR).join(menu::OFF_FILE_NAME), "off\tc002\tAUDIO: Commentary Off\n");
        let (row, streams) = row_of(&root);
        assert_eq!((&row["role"], &row["why"], &streams), (&Value::Null, &json!("no role word"), &Value::Null));
    }

    /// The with-map document `out` without its last key, which must be `menu`, printed as decide prints a document.
    fn without_the_menu_key(out: &str) -> String {
        let mut value: Value = serde_json::from_str(out).unwrap();
        let object = value.as_object_mut().unwrap();
        assert_eq!(object.keys().last().map(String::as_str), Some("menu"), "{out}");
        object.shift_remove("menu");
        format!("{}\n", dumps(&value, Style::INDENT1_ASCII))
    }

    #[test]
    fn without_a_map_there_is_no_menu_key() {
        let tmp = Scratch::new("menu-no-key");
        let root = tmp.0.clone();
        disc_a(&root);
        let (code, out, err) = run_in(&root, &["recs/disc-a", "eng-only"]);
        assert_eq!((code, err.as_str()), (0, ""));
        assert!(!out.contains("\"menu\""), "{out}");
        assert_eq!(doc_of(&root, "eng-only", None, None).unwrap().menu, None);
    }

    #[test]
    fn the_menu_key_is_the_title_block_of_the_inputs() {
        let tmp = Scratch::new("menu-title-block");
        let root = tmp.0.clone();
        disc_b_with_map(&root, MAP_ID);
        let (_, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!(err, "");
        let doc: Value = serde_json::from_str(&out).unwrap();
        let map = menu::read(menu::FIXTURE).unwrap();
        let typed = disc::disc(&parse(&disc_b_scan())).unwrap();
        let identity = menu::identity(&map, &DiscId::Known(MAP_ID.to_string()));
        let mut block = menu::title_block(&map, &typed, typed.title(0).unwrap(), &identity);
        // decide adds the title's roles (`menu::audio_roles`; disc_b has no nav folder, so no stream is tied, MR-8) and
        // takes nothing from the block.
        let playlists = BTreeMap::from([("00800".to_string(), Err("no such file".to_string()))]);
        let roles = menu::audio_roles(&map, &menu::OffDecisions::default(), typed.title(0).unwrap(), &playlists);
        block.roles = Some(roles.block(&identity));
        assert_eq!(doc["menu"], serde_json::to_value(&block).unwrap());
        assert_eq!(doc["menu"]["playlist"], json!("00800"));
        assert_eq!(doc["menu"]["identity"], json!(format!("disc_id matches ({MAP_ID})")));
        // By hand from disc_b's title 0: audio streams 1 and 3 count (2 and 4 are cores, flag 256), subtitle stream 5
        // counts (6 is derived, flag 2048). So map audio 1 and 2 are streams 1 and 3, audio 3 names none, and only
        // map subtitle 1 names a stream: c004 (2) and c006 (3) name none.
        let rows: Vec<(u64, Vec<&str>)> = doc["menu"]["audio"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                let ids = row["labels"].as_array().unwrap().iter().map(|label| label["id"].as_str().unwrap()).collect();
                (row["stream"].as_u64().unwrap(), ids)
            })
            .collect();
        assert_eq!(rows, [(1, vec!["c001"]), (3, vec!["c002"])]);
        assert_eq!(doc["menu"]["subtitles"], json!([]));
        assert_eq!(doc["menu"]["out_of_range"], json!(["c003", "c004", "c006"]));
        // c007's 01001 is no title of disc_b; c008's 00801 is its title 1.
        assert_eq!(
            doc["menu"]["other_playlists"],
            json!([
                {"playlist": "01001", "entries": 1, "in_scan": false},
                {"playlist": "00801", "entries": 1, "in_scan": true}
            ])
        );
        // The printed document reads back with the block.
        let read: DecideDoc = serde_json::from_str(&out).unwrap();
        assert_eq!(read.menu, Some(MenuEntry::Results(block)));
    }

    #[test]
    fn a_map_of_another_disc_gives_a_skipped_menu_key_and_the_same_decision() {
        let tmp = Scratch::new("menu-other-disc");
        let root = tmp.0.clone();
        disc_b_with_map(&root, "FFFF");
        let without = run_in(&root, &["recs/disc-b", "all-tracks"]);
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!((code, err.as_str()), (without.0, ""));
        let skipped = format!("the map is for another disc: disc_id differs: the map's is {MAP_ID}, the disc's is FFFF");
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["menu"], json!({"skipped": skipped}));
        assert_eq!(without_the_menu_key(&out), without.1);
        let read: DecideDoc = serde_json::from_str(&out).unwrap();
        assert_eq!(read.menu, Some(MenuEntry::Skipped { skipped }));
    }

    #[test]
    fn a_title_the_typed_scan_lacks_gives_a_skipped_menu_key() {
        let tmp = Scratch::new("menu-no-title");
        let root = tmp.0.clone();
        disc_b_with_map(&root, MAP_ID);
        let ctx = Ctx::for_test(&root);
        let rec = resolve_recording(&ctx, None, "recs/disc-b").unwrap();
        let mut inputs = read_decide_inputs(&ctx, &rec, "all-tracks", None, None, &PlanOptions::default()).unwrap();
        inputs.menu = Some(fixture_input());
        let mut lacking = inputs.clone();
        lacking.title = 7;
        assert_eq!(decide_doc(&lacking).menu, Some(MenuEntry::Skipped { skipped: "the scan lists no title 7".into() }));
        // A scan `disc::disc` refuses (an audio stream whose flags are not a number) gives its sentence.
        let broken = parse(&scan_text(&[], &[(0, &[(16, "00800.mpls")], &[(1, &[(1, "Audio"), (22, "x")])])]));
        let sentence = disc::disc(&broken).unwrap_err();
        let mut untyped = inputs.clone();
        untyped.scan = broken;
        assert_eq!(decide_doc(&untyped).menu, Some(MenuEntry::Skipped { skipped: sentence }));
    }

    #[test]
    fn an_invalid_map_is_refused_with_code_2() {
        let tmp = Scratch::new("menu-invalid");
        let root = tmp.0.clone();
        disc_b_with_map(&root, MAP_ID);
        let mut map: Value = serde_json::from_str(menu::FIXTURE).unwrap();
        map["format"] = Value::Null;
        map["choices"][0]["kind"] = json!("video");
        map["choices"][0]["script"] = json!("../x");
        write(&root.join("bad").join(menu::FILE_NAME), map.to_string());
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", "bad"]);
        let at = format!("bad/{}", menu::FILE_NAME);
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(
            err.lines().collect::<Vec<_>>(),
            [
                format!("lazymkv-dev decide: error: {at}: format is None, not 'lazymkv menu map v1'"),
                format!(
                    "lazymkv-dev decide: error: {at}: choices[0] (c001): kind 'video' is not one of audio, subtitle, \
                     version, bonus, other"
                ),
                format!("lazymkv-dev decide: error: {at}: choices[0] (c001): script has a \"..\" part"),
            ]
        );
        // A map that is not there exits 2 under decide's name too (the rest of the line is the operating system's).
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", "nowhere.json"]);
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.starts_with("lazymkv-dev decide: error: nowhere.json: "), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
    }

    #[test]
    fn a_meta_json_that_cannot_be_read_skips_the_menu_key_and_changes_nothing_else() {
        let tmp = Scratch::new("menu-bad-meta");
        let root = tmp.0.clone();
        disc_b_with_map(&root, MAP_ID);
        write(&root.join("recs/disc-b/meta.json"), "{\"disc_id\": ");
        let without = run_in(&root, &["recs/disc-b", "all-tracks"]);
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!((code, err.as_str()), (without.0, without.2.as_str()));
        assert_eq!(without_the_menu_key(&out), without.1);
        // The key is skipped with the line `disc_id_of` refuses with (the JSON library's message, not the system's).
        let skipped = "recs/disc-b/meta.json: EOF while parsing a value at line 1 column 12";
        let ctx = Ctx::for_test(&root);
        let refusal = disc_id_of(&resolve_recording(&ctx, None, "recs/disc-b").unwrap()).unwrap_err();
        assert_eq!(refusal.line, skipped);
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["menu"], json!({ "skipped": skipped }));
    }

    #[test]
    fn a_recording_without_meta_json_gives_the_block_with_identity_not_checked() {
        let tmp = Scratch::new("menu-no-meta");
        let root = tmp.0.clone();
        disc_b(&root);
        write(&root.join(MAP_DIR).join(menu::FILE_NAME), menu::FIXTURE);
        let without = run_in(&root, &["recs/disc-b", "all-tracks"]);
        let (code, out, err) = run_in(&root, &["recs/disc-b", "all-tracks", "--menu", MAP_DIR]);
        assert_eq!((code, err.as_str(), without.2.as_str()), (without.0, "", ""));
        let value: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(value["menu"]["identity"], json!("not checked: the recording has no meta.json"));
        assert_eq!(value["menu"]["starts"][0]["label"], json!("PLAY"));
        assert_eq!(value["menu"]["audio"][0]["labels"][0]["label"], json!("SETUP > AUDIO: Language A 5.1"));
        assert_eq!(without_the_menu_key(&out), without.1);
    }
}
