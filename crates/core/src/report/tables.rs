//! The tables of the problem report's JSON files: which value may pass where (PU-11). Every field that lazymkv's types
//! have is here, those that stay out too, so that a new field shows itself: `values::without_ruling` names it.
//!
//! A row lets a text pass only after a look at the code that writes it. Nothing that a person typed passes as it is,
//! no path, no line of a subtitle (PR-R8), and of TMDb only the kind and the number of a film or show. A switch (yes or
//! no) has the pass `Word`. A comment stands at each `Rule`, and where a type does not show why a value may pass or
//! must stay out.

use super::values::Pass::{
    Answer, Blank, Disc, Folder, LevelFolder, MadeAgain, Number, OtherDisc, Out, Rule, Segments, Sentence, Time, Typed,
    Unread, Word,
};
use super::values::{Pass, Table};

/// One row of a table.
type Row = (&'static str, Pass);

/// How many rows the parts of a table have together.
const fn count(parts: &[&[Row]]) -> usize {
    let (mut rows, mut part) = (0, 0);
    while part < parts.len() {
        rows += parts[part].len();
        part += 1;
    }
    rows
}

/// The parts of a table as one list of rows, in their order.
const fn joined<const ROWS: usize>(parts: &[&[Row]]) -> [Row; ROWS] {
    let mut rows = [("", Out); ROWS];
    let (mut at, mut part) = (0, 0);
    while part < parts.len() {
        let mut row = 0;
        while row < parts[part].len() {
            rows[at] = parts[part][row];
            at += 1;
            row += 1;
        }
        part += 1;
    }
    rows
}

/// Several lists of rows as one.
macro_rules! rows {
    ($($part:expr),+ $(,)?) => {{
        const PARTS: &[&[Row]] = &[$($part),+];
        const ROWS: [Row; count(PARTS)] = joined(PARTS);
        const ALL: &[Row] = &ROWS;
        ALL
    }};
}

/// Rows under one path.
macro_rules! under {
    ($at:expr; $($path:literal => $pass:expr),+ $(,)?) => { &[$((concat!($at, $path), $pass)),+] };
}

/// `review::Noted`, a list of notes.
macro_rules! notes {
    ($at:expr) => { under!($at; "/*/note" => Word, "/*/stream" => Number, "/*/detail" => Sentence) };
}

/// `verify::ReadError`, a list. The offset is MakeMKV's number as a text.
macro_rules! read_errors {
    ($at:expr) => { under!($at; "/*/offset" => Segments, "/*/count" => Number, "/*/message" => Sentence) };
}

/// `codec::Codec`. `display` is lazymkv's name of the codec, or MakeMKV's short one for a codec that lazymkv does not
/// know.
macro_rules! codec {
    ($at:expr) => {
        under!($at; "/family" => Word, "/display" => Word, "/object" => Word, "/lossless" => Word)
    };
}

/// `remembered::StreamSignature`.
macro_rules! signature {
    ($at:expr) => {
        under!($at;
            "/kind" => Word, "/language" => Word, "/codec" => Word, "/channels" => Number, "/position" => Number,
        )
    };
}

/// `plan::tv::SeasonSession` (PR-R11). The count of episodes is TMDb's, and a replay asks for it again.
macro_rules! session {
    ($at:expr) => {
        under!($at;
            "/show_id" => Number,
            "/season" => Number,
            "/discs/*" => OtherDisc,
            "/assigned/*/episode" => Number,
            "/assigned/*/fingerprint" => OtherDisc,
            "/assigned/*/title" => Number,
            "/episode_count" => Out,
            "/closed" => Word,
        )
    };
}

/// `remembered::Overrides`, the answers of a review. A collision's path is in the library, and so is the file that was
/// shown there, whose size and day stay out. So is the folder that the user picked: that answer stays out with all it
/// holds, also when it is `new` (LF-R22).
macro_rules! overrides {
    ($at:expr) => {
        under!($at;
            "/identity/kind" => Word,
            "/identity/id" => Number,
            "/season" => Number,
            "/titles/*/title" => Number,
            "/titles/*/role" => Word,
            "/titles/*/edition" => Typed,
            "/titles/*/season" => Number,
            "/titles/*/episodes/*" => Number,
            "/audio/*/title" => Number,
            "/audio/*/stream" => Number,
            "/audio/*/action" => Word,
            "/audio/*/order" => Number,
            "/audio/*/default" => Word,
            "/subtitles/*/title" => Number,
            "/subtitles/*/stream" => Number,
            "/subtitles/*/action" => Word,
            "/subtitles/*/role" => Word,
            "/collision/*/path" => Blank,
            "/collision/*/action" => Word,
            "/collision/*/file" => Out,
            "/folder" => Out,
            "/stays/audio/*/title" => Number,
            "/stays/audio/*/stream" => Number,
            "/stays/audio/*/action" => Word,
            "/stays/audio/*/order" => Number,
            "/stays/audio/*/default" => Word,
            "/stays/subtitles/*/title" => Number,
            "/stays/subtitles/*/stream" => Number,
            "/stays/subtitles/*/action" => Word,
            "/stays/subtitles/*/role" => Word,
        )
    };
}

/// `keep::Keep`, the answers on what to keep. Each is one of lazymkv's words, but a language is `own` or a code, which
/// is read as it was typed: no job starts with one that lazymkv does not know (`Keep::problems`).
macro_rules! keep {
    ($at:expr) => {
        under!($at;
            "/scope" => Word,
            "/sound_languages" => Word,
            "/sound_languages/*" => Word,
            "/sound_tracks" => Word,
            "/commentaries" => Word,
            "/sound_for_blind" => Word,
            "/music_only" => Word,
            "/picture_in_picture" => Word,
            "/simpler_copy" => Word,
            "/same_track_twice" => Word,
            "/first_language" => Word,
            "/first_track" => Word,
            "/first_subtitles" => Word,
            "/subtitle_languages" => Word,
            "/subtitle_languages/*" => Word,
            "/subtitles_for_deaf" => Word,
            "/foreign_parts" => Word,
            "/special_subtitles" => Word,
            "/further_subtitles" => Word,
            "/cuts" => Word,
            "/extras" => Word,
            "/picture_3d" => Word,
            "/asked" => Number,
        )
    };
}

/// The fields of `job::State`: names of lazymkv's own lists, and one yes or no.
macro_rules! state_fields {
    ($at:expr) => {
        under!($at;
            "/state" => Word,
            "/mode" => Word,
            "/after_copy" => Word,
            "/approved/*" => Word,
            "/held" => Word,
            "/class" => Word,
        )
    };
}

/// `job::State`. A failed or a waiting state holds the one before it, which was at work and so holds no third.
macro_rules! state {
    ($at:expr) => {
        rows!(
            state_fields!($at),
            state_fields!(concat!($at, "/from")),
            state_fields!(concat!($at, "/return_to")),
        )
    };
}

/// `decision::FileDecision`.
macro_rules! decision {
    ($at:expr) => {
        rows!(under!($at;
            "/title_key" => Word,
            "/audio/kept/*/stream" => Number,
            "/audio/kept/*/language" => Word,
            "/audio/kept/*/group" => Word,
            "/audio/kept/*/channels" => Number,
            "/audio/kept/*/tier" => Word,
            "/audio/kept/*/object" => Word,
            "/audio/kept/*/sample_size" => Number,
            "/audio/kept/*/sample_rate" => Number,
            "/audio/kept/*/bitrate_kbps" => Number,
            "/audio/kept/*/first_of_language" => Word,
            // The name that lazymkv gives the track, from its codec and channels (`tracks::audio::track_name`).
            "/audio/kept/*/name" => Word,
            "/audio/kept/*/default" => Word,
            "/audio/kept/*/original" => Word,
            // `tracks::SoundKind`, one of lazymkv's own words.
            "/audio/kept/*/kind" => Word,
            "/audio/dropped/*/0" => Number,
            "/audio/dropped/*/1/why" => Word,
            "/audio/dropped/*/1/flags" => Number,
            "/audio/dropped/*/1/of" => Number,
            "/audio/dropped/*/1/kind" => Word,
            "/audio/dropped/*/1/role" => Word,
            "/audio/reference" => Number,
            "/audio/verdict_reference" => Number,
            "/audio/reviews/*" => Word,
            "/audio/confidence" => Number,
            "/audio/description_alignment" => Word,
            "/audio/menu/*/stream" => Number,
            "/audio/menu/*/role" => Word,
            // Names from a menu map, which an agent program can have written.
            "/audio/menu/*/choices" => Blank,
            "/audio/menu/*/outcome" => Word,
            "/audio/in_doubt/*" => Number,
            "/audio/remembered_by/*/0" => Number,
            // `remembered::By`: `user` or `rules`.
            "/audio/remembered_by/*/1" => Word,
            "/audio/doubted_by_menu" => Word,
            "/subtitles/kept/*/stream" => Number,
            "/subtitles/kept/*/role" => Word,
            // `tracks::subtitle_name`: a language and a kind of track.
            "/subtitles/kept/*/name" => Word,
            "/subtitles/kept/*/forced" => Word,
            "/subtitles/kept/*/hearing_impaired" => Word,
            "/subtitles/kept/*/commentary" => Word,
            "/subtitles/kept/*/default" => Word,
            "/subtitles/kept/*/events" => Number,
            "/subtitles/kept/*/closed_captions" => Word,
            "/subtitles/kept/*/parent" => Number,
            "/subtitles/kept/*/decided_by" => Word,
            "/subtitles/dropped/*/0" => Number,
            "/subtitles/dropped/*/1/why" => Word,
            "/subtitles/set_aside/*/0" => Number,
            // `DIRECTORS_COMMENTS_LINE`, `CLOSED_CAPTIONS_LINE`, `DESCRIBED_COMMENTARY_LINE` and `forced_only_line` of
            // `tracks::subtitle`: fixed words and a stream's number.
            "/subtitles/set_aside/*/1" => Rule,
            "/subtitles/full/*" => Number,
            "/subtitles/groups/*/*" => Number,
            "/subtitles/dialogue_group" => Number,
            "/subtitles/dialogue_pick" => Word,
            "/subtitles/pairs/*/0" => Number,
            "/subtitles/pairs/*/1" => Number,
            "/subtitles/pairs/*/2" => Number,
            "/subtitles/pairs/*/3" => Word,
            "/subtitles/case" => Word,
            "/subtitles/confidence" => Number,
            "/subtitles/reviews/*" => Word,
            "/subtitles/in_doubt/*" => Number,
            "/subtitles/remembered_by/*/0" => Number,
            "/subtitles/remembered_by/*/1" => Word,
            "/subtitles/called_commentary/*" => Number,
            "/layout/tracks/*/stream" => Number,
            "/layout/tracks/*/kind" => Word,
            "/layout/tracks/*/language" => Word,
            // The names of the kept tracks above.
            "/layout/tracks/*/name" => Word,
            "/layout/tracks/*/default" => Word,
            "/layout/tracks/*/forced" => Word,
            "/layout/tracks/*/hearing_impaired" => Word,
            "/layout/tracks/*/original" => Word,
            "/layout/tracks/*/commentary" => Word,
            "/layout/tracks/*/visual_impaired" => Word,
            "/layout/chapters_kept" => Word,
            "/resolution" => Word,
            "/edition" => Typed,
            // The final path, with TMDb's title and year in it.
            "/path" => Out,
            "/copy" => Number,
            "/unlisted/season" => Number,
            "/unlisted/episodes/*" => Number,
            // TMDb's count of the season's episodes.
            "/unlisted/listed" => Out,
            // TMDb's running time is in it, and a `ShortFilm` does not read without that. A replay makes it again.
            "/short" => Out,
            // `keep::Pass`: `levels`, `checksums` or `subtitles`.
            "/missing/*/pass" => Word,
            "/missing/*/streams/*" => Number,
            "/missing/*/for_menu" => Word,
            "/missing/*/both_named" => Word,
            // The numbers TMDb gives a name, and TMDb's minutes, without which the two do not read (PU-2). A replay
            // makes them again.
            "/misnumbered" => Out,
            "/off_length" => Out,
            "/confidences/identity" => Number,
            "/confidences/title" => Number,
            "/confidences/track" => Number,
            "/reviews/*" => Word,
            "/disposition" => Word,
        ),
        codec!(concat!($at, "/audio/kept/*/codec")),
        codec!(concat!($at, "/audio/kept/*/file_codec")),
        notes!(concat!($at, "/audio/notes")),
        notes!(concat!($at, "/subtitles/notes")),
        notes!(concat!($at, "/notes")),
        read_errors!(concat!($at, "/read_errors")))
    };
}

/// `audio::measures::Measures`: numbers under lazymkv's own names. The two texts are fixed ones, such as `too short`
/// (`audio::measures::analyse`).
macro_rules! measures {
    ($at:expr) => { under!($at; "/*" => Number, "/error" => Rule, "/rev_error" => Rule) };
}

/// `reconcile::ExpectedRow`, a list: the scan's own words for a stream.
macro_rules! expected {
    ($at:expr) => {
        under!($at;
            "/*/stream" => Number, "/*/type" => Word, "/*/lang" => Word, "/*/lang_raw" => Word, "/*/codec" => Word,
            "/*/out" => Word, "/*/ch" => Word, "/*/flags" => Number,
        )
    };
}

/// `lookup::discdb::DiscDbRecord`: TheDiscDB's public record (PR-R3), as the site answers it. The types also read the
/// data repository's own files, with capital names such as `ContentHash`; the engine saves none, so these have no row.
macro_rules! discdb {
    ($at:expr) => {
        under!($at;
            "/content_hash" => Word,
            "/global_disc_id" => Word,
            "/format" => Word,
            "/media/title" => Disc,
            "/media/full_title" => Disc,
            "/media/year" => Number,
            "/media/type" => Word,
            "/media/external_ids/tmdb" => Word,
            "/media/external_ids/imdb" => Word,
            "/release/title" => Disc,
            "/release/year" => Number,
            "/release/slug" => Disc,
            "/release/locale" => Word,
            "/release/region_code" => Word,
            "/release/upc" => Word,
            "/disc/index" => Number,
            "/disc/name" => Disc,
            "/disc/slug" => Disc,
            "/titles/*/index" => Number,
            "/titles/*/source_file" => Word,
            "/titles/*/segment_map" => Segments,
            "/titles/*/duration" => Word,
            "/titles/*/size" => Number,
            "/titles/*/display_size" => Word,
            "/titles/*/resolution" => Word,
            "/titles/*/comment" => Disc,
            "/titles/*/chapters/*/index" => Number,
            "/titles/*/chapters/*/title" => Disc,
            "/titles/*/tracks/*/index" => Number,
            "/titles/*/tracks/*/type" => Word,
            "/titles/*/tracks/*/name" => Disc,
            "/titles/*/tracks/*/resolution" => Word,
            "/titles/*/tracks/*/aspect_ratio" => Word,
            "/titles/*/tracks/*/audio_type" => Disc,
            "/titles/*/tracks/*/language_code" => Word,
            "/titles/*/tracks/*/language" => Disc,
            "/titles/*/tracks/*/description" => Disc,
            "/titles/*/file_name" => Disc,
            "/titles/*/item/title" => Disc,
            "/titles/*/item/type" => Word,
            "/titles/*/item/season" => Word,
            "/titles/*/item/episode" => Word,
        )
    };
}

/// `record::JobRecord` but for its state, its plan and its titles' decisions.
const JOB: &[Row] = &[
    ("/format", Word),
    ("/id", Word),
    ("/fingerprint", Word),
    ("/disc_id", Word),
    // The drive's letter, such as `D:`.
    ("/drive", Blank),
    ("/created_unix", Time),
    ("/updated_unix", Time),
    ("/message", Sentence),
    ("/rip_again", Word),
    // The name of a file that lazymkv writes, no path.
    ("/profile", Word),
    ("/titles/*/key", Word),
    ("/titles/*/scan_title", Number),
    ("/titles/*/rip_index", Number),
    ("/titles/*/attempts", Number),
    ("/titles/*/verified", Word),
    ("/titles/*/verify_failures", Number),
    ("/titles/*/rip_reviews/*", Word),
    ("/titles/*/filed/path", Blank),
    ("/titles/*/filed/size", Number),
    ("/titles/*/filed/mtime_unix", Time),
    ("/titles/*/in_library/path", Blank),
    ("/titles/*/in_library/size", Number),
    ("/titles/*/in_library/mtime_unix", Time),
    ("/titles/*/rip_started_ms", Time),
    ("/titles/*/copy_index", Number),
    ("/titles/*/read_failures", Number),
    ("/titles/*/left_out", Sentence),
    ("/filed_unix", Time),
    // Paths in the library.
    ("/collisions", Blank),
    ("/tuning_copy", Word),
    ("/rip_deleted_unix", Time),
    ("/copy_read_failures", Number),
    ("/titles_read", Number),
    ("/unread", Word),
];

/// `plan::Plan` in `state.json`, but for its notes and its session.
const PLAN: &[Row] = &[
    ("/plan/identity/step", Word),
    ("/plan/identity/confidence", Number),
    ("/plan/identity/tmdb/kind", Word),
    ("/plan/identity/tmdb/id", Number),
    // TMDb's title, year and original language.
    ("/plan/identity/title", Out),
    ("/plan/identity/year", Out),
    ("/plan/identity/original_language", Out),
    ("/plan/identity/review", Word),
    ("/plan/identity/plausible/*/kind", Word),
    ("/plan/identity/plausible/*/id", Number),
    ("/plan/identity/runtime_check", Word),
    ("/plan/identity/lookup_pending", Word),
    // Sentences with TMDb's titles and years.
    ("/plan/identity/evidence", Blank),
    ("/plan/kind", Word),
    ("/plan/kind_source", Word),
    ("/plan/titles/*/key", Word),
    ("/plan/titles/*/title", Number),
    ("/plan/titles/*/role/role", Word),
    ("/plan/titles/*/role/edition", Typed),
    ("/plan/titles/*/role/theatrical", Word),
    ("/plan/titles/*/role/season", Number),
    ("/plan/titles/*/role/episodes/*", Number),
    // TMDb's name of the episode, or TheDiscDB's of the extra.
    ("/plan/titles/*/role/name", Out),
    ("/plan/titles/*/role/kind", Word),
    ("/plan/titles/*/seconds", Number),
    ("/plan/titles/*/size", Number),
    ("/plan/titles/*/source_file", Word),
    ("/plan/titles/*/suggested", Word),
    ("/plan/titles/*/remembered", Word),
    ("/plan/mode", Word),
    ("/plan/identity_confidence", Number),
    ("/plan/title_confidence", Number),
    ("/plan/reviews/*", Word),
    // A title's number and its seconds.
    ("/plan/versions_left_out/*/0", Number),
    ("/plan/versions_left_out/*/1", Number),
    ("/plan/disc_number", Number),
    // TMDb's original language. The reader needs the last two, so the second is empty and the last always `false`.
    ("/plan/wanted/original_two_letter", Out),
    ("/plan/wanted/original", Blank),
    ("/plan/wanted/original_is_english", Blank),
    ("/plan/wanted/english/*", Word),
    ("/plan/evidence/name/raw", Disc),
    ("/plan/evidence/name/source", Word),
    ("/plan/evidence/name/season", Number),
    ("/plan/evidence/name/disc", Number),
    ("/plan/evidence/name/cleaned", Disc),
    ("/plan/evidence/name/tagged", Disc),
    ("/plan/evidence/name/generic", Word),
    ("/plan/evidence/name/season_marker", Word),
    ("/plan/evidence/candidates/*", Number),
    ("/plan/evidence/groups/*/key", Segments),
    ("/plan/evidence/groups/*/segment_map", Segments),
    ("/plan/evidence/groups/*/segments/*", Number),
    ("/plan/evidence/groups/*/titles/*", Number),
    ("/plan/evidence/groups/*/seconds", Number),
    ("/plan/evidence/groups/*/truncated", Word),
    // Keys of the groups above.
    ("/plan/evidence/rivals/*", Segments),
    ("/plan/evidence/title_rule", Word),
    // A title's number, and what the disc calls that title.
    ("/plan/evidence/labels/*/0", Number),
    ("/plan/evidence/labels/*/1", Disc),
    ("/plan/evidence/discdb_matches/*/discdb_index", Number),
    ("/plan/evidence/discdb_matches/*/title", Number),
    ("/plan/evidence/runtime/feature_seconds/*", Number),
    ("/plan/evidence/runtime/longest_rival_seconds", Number),
    ("/plan/evidence/runtime/episode_group_seconds/*", Number),
    ("/plan/evidence/sentences/*", MadeAgain),
    ("/plan/evidence/kind_lookup_pending", Word),
    ("/plan/evidence/kind_match_fit", Word),
];

/// `record::Transition` but for its two states and the answers of a review.
const TRANSITION: &[Row] = &[
    ("/time_unix", Time),
    // `job::Event`.
    ("/event/event", Word),
    ("/event/failure/class", Word),
    ("/event/failure/output", Word),
    ("/event/mode", Word),
    ("/event/last", Word),
    ("/event/second", Word),
    ("/event/scan_listed_titles", Word),
    ("/event/hash_errors", Word),
    ("/event/reasons/*", Word),
    ("/event/disposition", Word),
    ("/event/has_path", Word),
    ("/event/tool", Word),
    ("/event/approved_reasons/*", Word),
    ("/event/disc_present", Word),
    // `job::Action`, with `job::NotifyEvent` in it.
    ("/actions/*/action", Word),
    ("/actions/*/minutes", Number),
    ("/actions/*/note", Word),
    ("/actions/*/event/event", Word),
    ("/actions/*/event/reasons/*", Word),
    ("/actions/*/event/reason", Word),
    ("/actions/*/event/class", Word),
];

/// `review.json` but for its answers (`engine::review_store::ReviewFile`).
const REVIEW: &[Row] = &[
    ("/format", Word),
    ("/reviews/*/time_unix", Time),
    ("/reviews/*/action", Word),
    ("/reviews/*/reasons/*", Word),
    // The IDs of the document's items, such as `t00-00800 audio 1`, and the user's word for an item: one that lazymkv
    // offers for it, or `cut` with a name that the user typed (`engine::owner::asked_and_named` checks both).
    ("/reviews/*/asked/*", Word),
    ("/reviews/*/named/*", Answer),
];

/// `remembered::Remembered` but for its streams.
const REMEMBERED: &[Row] = &[
    ("/format", Word),
    ("/fingerprint", OtherDisc),
    // `remembered::By`, here and at the tracks: `user` or `rules`.
    ("/by", Word),
    ("/tmdb/kind", Word),
    ("/tmdb/id", Number),
    ("/titles/*/source_file", Word),
    ("/titles/*/dvd_title", Word),
    ("/titles/*/segment_map", Segments),
    ("/titles/*/seconds", Number),
    ("/titles/*/role/role", Word),
    ("/titles/*/role/edition", Typed),
    ("/titles/*/role/season", Number),
    ("/titles/*/role/episodes/*", Number),
    ("/titles/*/audio/*/action", Word),
    ("/titles/*/audio/*/order", Number),
    ("/titles/*/audio/*/default", Word),
    ("/titles/*/audio/*/by", Word),
    ("/titles/*/subtitles/*/action", Word),
    ("/titles/*/subtitles/*/role", Word),
    ("/titles/*/subtitles/*/by", Word),
];

/// `settings::Settings` but for the answers on what to keep.
const SETTINGS: &[Row] = &[
    ("/staging_root", Folder("/report/staging")),
    ("/movies_root", Folder("/report/movies")),
    ("/tv_root", Folder("/report/shows")),
    ("/tuning_root", Folder("/report/tuning")),
    ("/minlength_s", Number),
    ("/cache_mb", Number),
    ("/auto_threshold", Number),
    ("/direct_candidates_max", Number),
    ("/feature_min_minutes", Number),
    ("/tmdb_only_autofile", Word),
    ("/prefer_most_channels", Word),
    ("/original_language_first", Word),
    ("/setup_done", Word),
    // A length, no time of day.
    ("/subs_tolerance_ms", Number),
    ("/subs_same_min", Number),
    ("/subs_diff_max", Number),
    ("/sub_clear_max_bytes", Number),
    ("/edition_style", Word),
    ("/jellyfin10_compat", Word),
    ("/retention_days", Number),
    ("/keep_tuning_evidence", Word),
    ("/file_phase_concurrency", Number),
    ("/drive_settle_s", Number),
    ("/drive_ready_timeout_s", Number),
    ("/scan_timeout_min", Number),
    ("/stall_timeout_s", Number),
    ("/read_error_rate", Number),
    ("/exit_wait_min", Number),
    ("/read_error_limit_min", Number),
    // Typed by a person, but a job starts only with a version of the form N.N.N (`Settings::validate`).
    ("/makemkv_min_version", Segments),
    ("/menu_agent_command", Out),
    ("/menu_agent_env", Out),
    ("/tool_paths", Out),
    // Which channels get messages, on or off. The addresses are secrets, which no file of a job holds.
    ("/messages/windows", Word),
    ("/messages/home_assistant", Word),
    ("/messages/webhook", Word),
    ("/version_check", Word),
];

/// `cmd::decide::EngineDecideDoc` of `lazymkv-dev`, but for its decision and the groups of rows above.
const DECIDE: &[Row] = &[
    // The job's ID and the title's key.
    ("/slug", Word),
    ("/label", Word),
    // `reconcile::Report`.
    ("/reconcile/title", Number),
    ("/reconcile/selection", Word),
    ("/reconcile/rip_log", Blank),
    ("/reconcile/unknown_removed/*", Number),
    ("/reconcile/got/*/id", Number),
    ("/reconcile/got/*/type", Word),
    ("/reconcile/got/*/lang", Word),
    ("/reconcile/got/*/lang_raw", Word),
    ("/reconcile/got/*/codec", Word),
    // The number of channels, or an empty text.
    ("/reconcile/got/*/ch", Number),
    // The names of the file's tags, which MakeMKV writes for its statistics; no tag's value is here.
    ("/reconcile/got/*/tags/*", Word),
    ("/reconcile/verdicts/count", Word),
    ("/reconcile/verdicts/order", Word),
    ("/reconcile/verdicts/video", Word),
    ("/reconcile/verdicts/chapters", Word),
    ("/reconcile/verdicts/duration", Word),
    ("/reconcile/numbers/scan_chapters", Number),
    ("/reconcile/numbers/file_chapters", Number),
    ("/reconcile/numbers/scan_seconds", Number),
    ("/reconcile/numbers/file_seconds", Number),
    ("/reconcile/video_tracks", Number),
    ("/reconcile/statistics_tags", Word),
    ("/reconcile/exit_code", Number),
    // `audio::report::FolderJson`, or why the folder was skipped.
    ("/audio/*/folder", LevelFolder),
    ("/audio/*/skipped", Sentence),
    // The words of the manifest's main line (`audio::pass::manifest_text`): what ffprobe calls the stream, and its sum.
    ("/audio/*/main/main", Word),
    ("/audio/*/main/codec", Word),
    ("/audio/*/main/profile", Word),
    ("/audio/*/main/channels", Word),
    ("/audio/*/main/layout", Word),
    ("/audio/*/main/layout_guessed", Word),
    ("/audio/*/main/language", Word),
    ("/audio/*/main/fc", Word),
    ("/audio/*/main/frames", Word),
    ("/audio/*/main/md5", Word),
    ("/audio/*/frames", Number),
    ("/audio/*/dialogue", Word),
    ("/audio/*/veto/holds", Word),
    // `audio::rule::position_veto`: fixed words, stream numbers, and ffprobe's codec, profile and language.
    ("/audio/*/veto/why", Rule),
    // `audio::report::veto_line`: the sentence above in fixed words.
    ("/audio/*/veto_line", Rule),
    ("/audio/*/candidates/*/stream", Word),
    ("/audio/*/candidates/*/duplicate_of", Word),
    ("/audio/*/candidates/*/verdict", Word),
    // `audio::rule::not_judged`: fixed sentences.
    ("/audio/*/candidates/*/not_judged", Rule),
    // `audio::rule::cross_language`: two language codes and `against`.
    ("/audio/*/candidates/*/cross_language", Word),
    ("/audio/*/candidates/*/before_veto", Word),
    ("/audio/*/candidates/*/swapped_verdict", Word),
    ("/audio/*/candidates/*/peer/stream", Word),
    ("/audio/*/candidates/*/peer/verdict", Word),
    // `subtitle::text::SubsJson`, or why the subtitles were skipped. It holds numbers and lazymkv's words, and no text
    // of a subtitle (PR-R8).
    ("/subtitles/skipped", Sentence),
    // The name of the folder that the engine reads the text from, `subs-ocr`.
    ("/subtitles/reading", Word),
    ("/subtitles/exit_code", Number),
    // TMDb's.
    ("/subtitles/orig_lang", Out),
    ("/subtitles/streams/*/n", Number),
    ("/subtitles/streams/*/tag", Word),
    ("/subtitles/streams/*/codec", Word),
    ("/subtitles/streams/*/forced", Word),
    ("/subtitles/streams/*/events", Number),
    ("/subtitles/streams/*/status", Word),
    // `subtitle::text::load_title`: the name of a method and two counts in fixed words.
    ("/subtitles/streams/*/pairing", Rule),
    ("/subtitles/streams/*/m/events", Number),
    ("/subtitles/streams/*/m/text_events", Number),
    ("/subtitles/streams/*/m/lines", Number),
    ("/subtitles/streams/*/m/words", Number),
    ("/subtitles/streams/*/m/note_only", Number),
    ("/subtitles/streams/*/m/letter_events", Number),
    ("/subtitles/streams/*/m/wordlike", Number),
    ("/subtitles/streams/*/m/readable", Word),
    ("/subtitles/streams/*/m/lang", Word),
    ("/subtitles/streams/*/m/shares/en", Number),
    ("/subtitles/streams/*/m/shares/es", Number),
    ("/subtitles/streams/*/m/shares/fr", Number),
    ("/subtitles/streams/*/m/shares/de", Number),
    ("/subtitles/streams/*/m/caps_share", Number),
    ("/subtitles/streams/*/m/caps_style", Word),
    ("/subtitles/streams/*/m/CUE", Number),
    ("/subtitles/streams/*/m/LABEL", Number),
    ("/subtitles/streams/*/m/CHEV", Number),
    ("/subtitles/streams/*/m/M", Number),
    ("/subtitles/streams/*/m/SO", Number),
    ("/subtitles/streams/*/m/CS", Number),
    ("/subtitles/streams/*/m/rate", Number),
    ("/subtitles/streams/*/m/CAPS_CUE", Number),
    ("/subtitles/streams/*/m/NOTE", Number),
    ("/subtitles/streams/*/m/NOTE_LOOSE", Number),
    ("/subtitles/streams/*/m/ODD", Number),
    // The counts of `subtitle::text::correct`, by the names of its corrections.
    ("/subtitles/streams/*/m/corrections/pipe_I", Number),
    ("/subtitles/streams/*/m/corrections/pipe_word_I", Number),
    ("/subtitles/streams/*/m/corrections/pipe_l", Number),
    ("/subtitles/streams/*/m/corrections/caps_I", Number),
    ("/subtitles/streams/*/m/corrections/caps_O", Number),
    ("/subtitles/streams/*/m/corrections/l1_pronoun", Number),
    ("/subtitles/streams/*/m/corrections/i_am", Number),
    ("/subtitles/streams/*/m/corrections/pipe_left", Number),
    ("/subtitles/streams/*/m/class", Word),
    // `subtitle::text::classify`: counts and shares in fixed words.
    ("/subtitles/streams/*/m/why", Rule),
    ("/subtitles/streams/*/decide/role", Word),
    ("/subtitles/streams/*/decide/review", Word),
    // One of its sentences ends in TMDb's original language (`subtitle::text::decide`).
    ("/subtitles/streams/*/decide/note", Out),
    // `subtitle::text::spec87` and `before_yes`: a role, and whether it has a review.
    ("/subtitles/streams/*/spec87", Word),
    ("/subtitles/streams/*/before_yes", Word),
    ("/subtitles/pairs/*/a", Number),
    ("/subtitles/pairs/*/b", Number),
    ("/subtitles/pairs/*/aligned/*", Number),
    ("/subtitles/pairs/*/cb/*", Number),
    ("/subtitles/pairs/*/uc/*", Number),
    ("/subtitles/pairs/*/timing", Word),
    ("/subtitles/pairs/*/content", Word),
    // `no`, or two stream numbers such as `s0 in s1`.
    ("/subtitles/pairs/*/subset", Word),
    // The sums of the subtitles' text.
    ("/subtitles/text_sha1", Blank),
    ("/reviews/*", Word),
    // Copies of the settings and of the plan.
    ("/plan", Out),
    // What the disc's menu map says. An empty one stays, so that a replay can say that the engine had a map.
    ("/menu", Blank),
    ("/decision/skipped", Sentence),
    ("/decision/title_key", Word),
    // `verify::VerifyReport`.
    ("/decision/verify/duration_ok", Word),
    ("/decision/verify/expected_seconds", Number),
    ("/decision/verify/file_seconds", Number),
    ("/decision/verify/chapters_ok", Word),
    ("/decision/verify/scan_chapters", Number),
    ("/decision/verify/file_chapters", Number),
    ("/decision/verify/tracks_ok", Word),
    ("/decision/verify/pairs/*/*", Number),
    ("/decision/verify/extra_tracks/*", Number),
    ("/decision/verify/unknown_removed/*", Number),
    ("/decision/verify/mismatches/*", Sentence),
    ("/decision/verify/unchecked/*", Sentence),
    ("/decision/verify/ok", Word),
    // `cmd::decide::FactsSummary`: the numbers of streams.
    ("/decision/facts/md5_streams/*", Number),
    ("/decision/facts/profile_streams/*", Number),
    ("/decision/facts/event_streams/*", Number),
    ("/decision/facts/verdict_streams/*", Number),
    ("/decision/facts/verdict_reference", Number),
    ("/decision/facts/text_streams/*", Number),
    ("/decision/facts/removed/*", Number),
    ("/decision/facts/menu_streams/*", Number),
    ("/audio_rule_version", Number),
    ("/lazymkv_version", Word),
    // `cmd::passes::PassWords`: one of its fixed sentences for each pass.
    ("/passes/levels", Rule),
    ("/passes/checksums", Rule),
    ("/passes/subtitles", Rule),
];

/// `recording::files::FileHeader`: only what lazymkv reads. Of MakeMKV's statistics tags it reads two values, how
/// many bytes and frames a track has (`MkvTrack::counts`). The others keep their names alone: one of them is the date
/// of the rip.
const MKVMERGE: &[Row] = &[
    // All else that mkvmerge says. The file's name and title are among it, and the date on which it was made. `UNREAD`
    // in `crates/fake-tools/tests/report.rs` lists those fields, so that a field that lazymkv reads is not among them.
    ("/**", Out),
    ("/tracks/*/id", Number),
    ("/tracks/*/type", Word),
    ("/tracks/*/codec", Word),
    ("/tracks/*/properties/language", Word),
    ("/tracks/*/properties/track_name", Disc),
    ("/tracks/*/properties/audio_channels", Number),
    ("/tracks/*/properties/default_track", Word),
    ("/tracks/*/properties/forced_track", Word),
    ("/tracks/*/properties/flag_hearing_impaired", Word),
    ("/tracks/*/properties/flag_original", Word),
    // `verify::verify_final` reads these of the remuxed file's sound tracks.
    ("/tracks/*/properties/flag_commentary", Word),
    ("/tracks/*/properties/flag_visual_impaired", Word),
    ("/tracks/*/properties/tag_bps", Blank),
    ("/tracks/*/properties/tag_duration", Blank),
    // mkvmerge writes both as strings of digits.
    ("/tracks/*/properties/tag_number_of_bytes", Word),
    ("/tracks/*/properties/tag_number_of_frames", Word),
    ("/tracks/*/properties/tag_source_id", Blank),
    ("/tracks/*/properties/tag__statistics_tags", Blank),
    ("/tracks/*/properties/tag__statistics_writing_app", Blank),
    ("/tracks/*/properties/tag__statistics_writing_date_utc", Blank),
    ("/chapters/*/num_entries", Number),
    ("/container/properties/duration", Number),
];

/// The rip's header by `ffprobe`: what `recording::header::file_header` reads, and what a replay needs so that it gives
/// the same header again. The table of `mkvmerge.json` rules what stands in both.
const HEADER: &[Row] = &[
    // All else that ffprobe says. The film's name is among it, in the file's name, in the file's own tags and in the
    // titles of the chapters, and so is the date on which the file was made. `UNREAD` in
    // `crates/fake-tools/tests/report.rs` lists those fields.
    ("/**", Out),
    ("/streams/*/index", Number),
    ("/streams/*/codec_type", Word),
    ("/streams/*/codec_name", Word),
    ("/streams/*/profile", Word),
    ("/streams/*/channels", Number),
    ("/streams/*/channel_layout", Word),
    // Each mark is 0 or 1. A picture that is attached to the file is no track.
    ("/streams/*/disposition/default", Number),
    ("/streams/*/disposition/forced", Number),
    ("/streams/*/disposition/hearing_impaired", Number),
    ("/streams/*/disposition/original", Number),
    ("/streams/*/disposition/comment", Number),
    ("/streams/*/disposition/visual_impaired", Number),
    ("/streams/*/disposition/attached_pic", Number),
    ("/streams/*/tags/title", Disc),
    ("/streams/*/tags/language", Word),
    // MakeMKV's statistics tags, with the language that ffprobe puts behind their names and without one: `decide.json`
    // holds the names, and a replay compares them. Two have a value that lazymkv reads, a text of digits.
    ("/streams/*/tags/BPS", Blank),
    ("/streams/*/tags/BPS-eng", Blank),
    ("/streams/*/tags/DURATION", Blank),
    ("/streams/*/tags/DURATION-eng", Blank),
    ("/streams/*/tags/NUMBER_OF_BYTES", Word),
    ("/streams/*/tags/NUMBER_OF_BYTES-eng", Word),
    ("/streams/*/tags/NUMBER_OF_FRAMES", Word),
    ("/streams/*/tags/NUMBER_OF_FRAMES-eng", Word),
    ("/streams/*/tags/SOURCE_ID", Blank),
    ("/streams/*/tags/SOURCE_ID-eng", Blank),
    ("/streams/*/tags/_STATISTICS_TAGS", Blank),
    ("/streams/*/tags/_STATISTICS_TAGS-eng", Blank),
    ("/streams/*/tags/_STATISTICS_WRITING_APP", Blank),
    ("/streams/*/tags/_STATISTICS_WRITING_APP-eng", Blank),
    ("/streams/*/tags/_STATISTICS_WRITING_DATE_UTC", Blank),
    ("/streams/*/tags/_STATISTICS_WRITING_DATE_UTC-eng", Blank),
    // Only the number of chapters is read, so each goes in empty. The number `ffprobe` gives a chapter is its UID,
    // which tells one disc's file from another's, as in `mkvmerge.json`'s table.
    ("/chapters/*/id", Out),
    // The length in seconds, which ffprobe writes as a text.
    ("/format/duration", Segments),
];

/// The tables of all JSON files that a report holds (PU-11).
pub const TABLES: &[Table] = &[
    Table {
        file: "state.json",
        rows: rows!(
            JOB,
            state!("/state"),
            notes!("/notes"),
            read_errors!("/titles/*/read_errors"),
            decision!("/titles/*/decision"),
            PLAN,
            notes!("/plan/notes"),
            session!("/plan/session"),
        ),
    },
    Table {
        file: "transitions.jsonl",
        rows: rows!(TRANSITION, state!("/old"), state!("/new"), overrides!("/event/overrides")),
    },
    Table { file: "review.json", rows: rows!(REVIEW, overrides!("/overrides")) },
    Table {
        file: "remembered.json",
        rows: rows!(
            REMEMBERED,
            keep!("/keep"),
            signature!("/titles/*/streams/*"),
            signature!("/titles/*/audio/*/signature"),
            signature!("/titles/*/subtitles/*/signature"),
        ),
    },
    Table { file: "sessions.json", rows: rows!(&[("/format", Word)], session!("/sessions/*")) },
    Table { file: "settings.json", rows: rows!(SETTINGS, keep!("/keep")) },
    // `recording::files::Meta`.
    Table {
        file: "meta.json",
        rows: &[
            ("/volume_label", Disc),
            ("/format", Word),
            ("/fingerprint", Word),
            ("/disc_id", Word),
            ("/file_count", Number),
            ("/total_bytes", Number),
            ("/captured_unix", Time),
        ],
    },
    // How a tool ended. `elapsed_ms` is a length, no time of day.
    Table { file: "*.exit.json", rows: &[("/exit_code", Number), ("/elapsed_ms", Number), ("/lines", Number)] },
    // The names of the disc that were searched for: its own (`lookup::name`), or TheDiscDB's.
    Table { file: "tmdb-search.json", rows: &[("/queries/*", Disc), ("/results", Out), ("/fetched_at", Out)] },
    // The answer for a disc's hash is one record, the answer for a disc ID a list of them.
    Table { file: "thediscdb-hash.json", rows: discdb!("") },
    Table { file: "thediscdb-discid.json", rows: discdb!("/*") },
    // `write_rip_summary` of the engine's steps.
    Table {
        file: "rip-summary.json",
        rows: &[
            ("/ok", Word),
            ("/result", Word),
            ("/slug", Word),
            ("/label", Word),
            ("/title", Number),
            ("/profile", Word),
            ("/bytes", Number),
            ("/started", Out),
            ("/elapsed_s", Number),
            ("/exit_code", Number),
            ("/files", Out),
            ("/dest", Out),
            ("/cache_mb", Number),
            ("/rip_index", Number),
        ],
    },
    // Also for `partial-header.json`.
    Table { file: "header.json", rows: HEADER },
    // Also for `partial-mkvmerge.json`.
    Table { file: "mkvmerge.json", rows: MKVMERGE },
    // `keep_check` of the engine's steps. The differences are the sentences of `copy_check` in the tools crate, which
    // hold numbers and times alone.
    Table {
        file: "copy-check.json",
        rows: &[
            ("/tracks/*/rip", Number),
            ("/tracks/*/file", Number),
            ("/tracks/*/packets", Number),
            ("/tracks/*/bytes", Number),
            ("/pieces", Number),
            ("/differences/*", Rule),
        ],
    },
    // `recording::files::FfprobeStreams`: only what lazymkv reads.
    Table {
        file: "ffprobe-streams.json",
        rows: &[
            ("/streams/*/index", Number),
            ("/streams/*/codec_type", Word),
            ("/streams/*/codec_name", Word),
            ("/streams/*/profile", Word),
            ("/streams/*/channels", Number),
            ("/streams/*/channel_layout", Word),
            ("/streams/*/tags/title", Disc),
            ("/streams/*/tags/language", Word),
            // All else that ffprobe says. The file's name is among it, and tags with the date of the rip. `UNREAD`
            // lists these fields too.
            ("/**", Out),
        ],
    },
    // `keep::PassesFile`. Each `why` is one of the fixed sentences of `keep::passes`.
    Table {
        file: "passes.json",
        rows: &[
            ("/form", Word),
            ("/evidence", Word),
            ("/levels/due", Word),
            ("/levels/why", Rule),
            ("/levels/main", Number),
            ("/levels/candidates/*", Number),
            ("/checksums/due", Word),
            ("/checksums/why", Rule),
            ("/checksums/only_for_menu", Word),
            ("/subtitles/due", Word),
            ("/subtitles/why", Rule),
            ("/menu_map/due", Word),
            ("/menu_map/why", Rule),
        ],
    },
    Table {
        file: "decide.json",
        rows: rows!(
            DECIDE,
            expected!("/reconcile/want"),
            expected!("/reconcile/dropped"),
            measures!("/audio/*/candidates/*/measures"),
            measures!("/audio/*/candidates/*/reverse"),
            measures!("/audio/*/candidates/*/swapped"),
            measures!("/audio/*/candidates/*/peer/measures"),
            read_errors!("/decision/verify/read_errors"),
            decision!("/decision/decision"),
        ),
    },
    // `recording::files::SubsIndexEntry`, a list.
    Table {
        file: "subs/index.json",
        rows: &[
            ("/*/n", Number),
            ("/*/track_id", Number),
            ("/*/language", Word),
            ("/*/codec", Word),
            ("/*/track_name", Disc),
            ("/*/forced", Word),
            ("/*/default", Word),
        ],
    },
    // `recording::files::OcrSummary`: only the streams that were not read (PR-R8).
    Table {
        file: "subs-ocr/summary.json",
        rows: &[
            ("/streams/*", Unread),
            ("/streams/*/n", Number),
            ("/streams/*/codec", Word),
            ("/streams/*/read", Word),
            ("/streams/*/why", Sentence),
            ("/streams/*/exit", Number),
            ("/streams/*/wall_ms", Number),
        ],
    },
];
