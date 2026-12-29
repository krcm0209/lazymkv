//! The job's review answers in its job folder, `review.json` (phase 3 design, part 6.4): the merged `Overrides` of every
//! review and, for each review, its time, its action and the reasons shown. The file is under the engine's local data
//! folder, never a share. Its format and its `overrides` are read by `lazymkv_dev::cmd::plan::review_overrides`, the
//! one reading `--overrides FILE` also uses, so the engine's Decide and the relayed `plan --job` and `decide --job` take
//! the same answers from it. The labels the owner's answers give, `review-labels.json`, are kept beside it (part 6.6).
//! Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use lazymkv_core::remembered::{CollisionAnswer, Overrides};
use lazymkv_core::review::ReviewReason;
use lazymkv_core::review_doc::{LabelKind, ReviewDoc, ReviewLabel, REVIEW_FILE, REVIEW_FORMAT};
use lazymkv_dev::cmd::plan::review_overrides;
use lazymkv_platform::write_atomic;
use serde_json::Value;

/// One review of the job (phase 3 design, part 6.4): when it was given (seconds since the Unix epoch), its action
/// (`approve`, ...) and the review reasons the document showed; then what it asked and what the user named (the
/// what-to-keep design, plan 3, KP3-R9), each left out when empty, as in every review of a job from before the
/// questions on what to keep. Field order is the file's key order. Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Reviewed {
    pub time_unix: u64,
    pub action: String,
    pub reasons: Vec<ReviewReason>,
    /// The IDs of the items that the reasons were about (`review_doc::asked_items`), sorted; empty for a re-filing, and
    /// for a question that names no item (`ask_about_tracks`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub asked: Vec<String>,
    /// Every item ID that the user gave a word for, with the word, also when the word is what stands
    /// (`review_doc::Answers.named`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub named: BTreeMap<String, String>,
}

/// Whether one of these reasons is a question about a title's tracks. An approval answers it also when it names no
/// track, so that `asked` is empty: for a job whose own settings have the answers on what to keep, that review is
/// recorded and remembered like one with an item in doubt (the what-to-keep design, plan 3, KP3-R9).
pub(crate) fn ask_about_tracks(reasons: &[ReviewReason]) -> bool {
    let about_tracks = [ReviewReason::SubtitleAmbiguous, ReviewReason::CommentaryDetected];
    reasons.iter().any(|reason| about_tracks.contains(reason))
}

/// `review.json` (phase 3 design, part 6.4): `REVIEW_FORMAT`, the merged answers of every review, and the reviews in
/// the order they were given. Field order is the file's key order. Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) struct ReviewFile {
    pub format: String,
    pub overrides: Overrides,
    pub reviews: Vec<Reviewed>,
}

/// `<job_dir>/review.json` read back (phase 3 design, parts 6.4, 6.5): Ok(None) when there is none; else its bytes (a
/// leading byte-order mark skipped, as `--overrides`' reader skips it) as JSON, its format and answers through
/// `review_overrides` (another format, or an answer key the strict reader does not know, is refused) and its `reviews`.
/// Every Err is `<path>: <reason>`. Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
pub(crate) fn read(job_dir: &Path) -> Result<Option<ReviewFile>, String> {
    let path = job_dir.join(REVIEW_FILE);
    let shown = path.display().to_string();
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("{shown}: {error}")),
    };
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let value: Value = serde_json::from_slice(text).map_err(|error| format!("{shown}: {error}"))?;
    let overrides = review_overrides(&value, &shown)?;
    let reviews = value.get("reviews").cloned().unwrap_or(Value::Null);
    let reviews = serde_json::from_value(reviews).map_err(|error| format!("{shown}: reviews: {error}"))?;
    Ok(Some(ReviewFile { format: REVIEW_FORMAT.to_string(), overrides, reviews }))
}

/// The merged answers `<job_dir>/review.json` holds, none when there is no file: what `record` merges the next answers
/// onto (`Overrides::merged`). Err is `read`'s. Def: phase 4b, Task 5.
pub(crate) fn saved(job_dir: &Path) -> Result<Overrides, String> {
    Ok(read(job_dir)?.map(|file| file.overrides).unwrap_or_default())
}

/// One more review recorded (phase 3 design, part 6.4, Z5): the file as `read` gives it (none yet is an empty one; a
/// file `read` refuses is refused and left as it is), its answers merged with `answers` (`Overrides::merged`: a later
/// answer for the same title, stream or path replaces the earlier one, the rest stay), `review` appended, and the whole
/// written with `write_atomic`, pretty-printed with a final newline as the engine writes state.json. Gives what it wrote.
/// Every Err is `<path>: <reason>`. Def: P3-T7. Use: P3-T8, P3-T12, P3-T16.
pub(crate) fn record(job_dir: &Path, answers: &Overrides, review: Reviewed) -> Result<ReviewFile, String> {
    let path = job_dir.join(REVIEW_FILE);
    let earlier = read(job_dir)?;
    let mut file = earlier.unwrap_or_else(|| ReviewFile {
        format: REVIEW_FORMAT.to_string(),
        overrides: Overrides::default(),
        reviews: Vec::new(),
    });
    file.overrides = file.overrides.merged(answers);
    file.reviews.push(review);
    write(&path, &file)?;
    Ok(file)
}

/// T33-R7 (a replace answer is used once): `<job_dir>/review.json` written again without the collision answers `keep`
/// refuses, every other answer and the `reviews` list as they were, with `write_atomic` as `record` writes it. Ok(true)
/// when an answer was forgotten; Ok(false) when none was, or there is no file, and then nothing is written. A file
/// `read` refuses is refused and left as it is. Every Err is `<path>: <reason>`. Def: T33-R7.
pub(crate) fn forget_collisions(job_dir: &Path, keep: &dyn Fn(&CollisionAnswer) -> bool) -> Result<bool, String> {
    let Some(mut file) = read(job_dir)? else {
        return Ok(false);
    };
    let before = file.overrides.collision.len();
    file.overrides.collision.retain(|answer| keep(answer));
    if file.overrides.collision.len() == before {
        return Ok(false);
    }
    write(&job_dir.join(REVIEW_FILE), &file)?;
    Ok(true)
}

/// `file` written at `path` with `write_atomic`, pretty-printed with a final newline as the engine writes state.json.
fn write(path: &Path, file: &ReviewFile) -> Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(file).map_err(|error| format!("{}: {error}", path.display()))?;
    bytes.push(b'\n');
    write_atomic(path, &bytes).map_err(|error| format!("{}: {error}", path.display()))
}

/// The job folder's file of review labels (phase 3 design, part 6.6). Def: P3-T8. Use: P3-T12, P3-T14, P3-T16.
pub(crate) const LABELS_FILE: &str = "review-labels.json";

/// `review-labels.json`'s `format` (phase 3 design, part 6.6). Def: P3-T8. Use: P3-T12, P3-T14, P3-T16.
pub(crate) const LABELS_FORMAT: &str = "lazymkv review labels v1";

/// One label an answer gave (phase 3 design, part 6.6): when (the review's `time_unix`), the title's key, the stream, the
/// kind, the label word and the verdict the sheet showed for the track (its item's `stands`), which is the label it
/// replaced. Field order is the file's key order. Def: P3-T8. Use: P3-T12, P3-T14, P3-T16.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct LabelEntry {
    pub time_unix: u64,
    pub title_key: String,
    pub stream: u32,
    pub kind: LabelKind,
    pub label: String,
    pub verdict: String,
}

/// `review-labels.json` (phase 3 design, part 6.6): `LABELS_FORMAT` and every label in the order given.
#[derive(serde::Serialize)]
struct LabelsFile<'a> {
    format: &'a str,
    labels: &'a [LabelEntry],
}

/// The words a label of `kind` may be (phase 3 design, part 6.6): `commentary` for audio; a subtitle role or
/// `commentary` for a subtitle. "Keep" and "drop" say what the owner wants, not what the track is.
fn label_words(kind: LabelKind) -> &'static [&'static str] {
    match kind {
        LabelKind::Audio => &["commentary"],
        LabelKind::Subtitle => &["regular", "sdh", "forced", "commentary"],
    }
}

/// The entries `labels` give at `time_unix`, each checked against `doc` (phase 3 design, part 6.6): a label names a
/// track item of its kind on the sheet (its id as `review_doc::check` names one: `<title key> audio <stream>` or
/// `<title key> sub <stream>`, `title <n> ...` for a scan title the sheet does not show), else Err
/// `no item "<id>" on this sheet`; and its word is one `label_words` allows, else Err `"<word>" is not a label for <id>`.
/// Def: P3-T8. Use: P3-T12, P3-T14, P3-T16.
pub(crate) fn label_entries(doc: &ReviewDoc, labels: &[ReviewLabel], time_unix: u64) -> Result<Vec<LabelEntry>, String> {
    labels
        .iter()
        .map(|given| {
            let word = match given.kind {
                LabelKind::Audio => "audio",
                LabelKind::Subtitle => "sub",
            };
            let shown = doc.titles.iter().find(|title| title.scan_title == given.title);
            let id = match shown {
                Some(title) => format!("{} {word} {}", title.key, given.stream),
                None => format!("title {} {word} {}", given.title, given.stream),
            };
            let (title, item) = shown
                .and_then(|title| title.items.iter().find(|item| item.id == id).map(|item| (title, item)))
                .ok_or_else(|| format!("no item \"{id}\" on this sheet"))?;
            if !label_words(given.kind).contains(&given.label.as_str()) {
                return Err(format!("\"{}\" is not a label for {id}", given.label));
            }
            Ok(LabelEntry {
                time_unix,
                title_key: title.key.clone(),
                stream: given.stream,
                kind: given.kind,
                label: given.label.clone(),
                verdict: item.stands.clone(),
            })
        })
        .collect()
}

/// `<job_dir>/review-labels.json`'s labels (phase 3 design, part 6.6): none when there is no file; a file that is not
/// JSON, of another format or with labels that do not read is refused. Every Err is `<path>: <reason>`. Def: P3-T8.
/// Use: P3-T12, P3-T14, P3-T16.
pub(crate) fn read_labels(job_dir: &Path) -> Result<Vec<LabelEntry>, String> {
    let path = job_dir.join(LABELS_FILE);
    let shown = path.display().to_string();
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("{shown}: {error}")),
    };
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    let value: Value = serde_json::from_slice(text).map_err(|error| format!("{shown}: {error}"))?;
    let found = value.get("format").and_then(Value::as_str).unwrap_or_default();
    if found != LABELS_FORMAT {
        return Err(format!("{shown}: the format is \"{found}\", not \"{LABELS_FORMAT}\""));
    }
    let labels = value.get("labels").cloned().unwrap_or(Value::Null);
    serde_json::from_value(labels).map_err(|error| format!("{shown}: labels: {error}"))
}

/// `entries` appended to `<job_dir>/review-labels.json` (phase 3 design, part 6.6): the labels already there are kept
/// as they are and in their order (a file `read_labels` refuses is refused and left as it is), and the whole is written
/// with `write_atomic`, pretty-printed with a final newline. Every Err is `<path>: <reason>`. Def: P3-T8. Use: P3-T12,
/// P3-T14, P3-T16.
pub(crate) fn append_labels(job_dir: &Path, entries: &[LabelEntry]) -> Result<(), String> {
    let path = job_dir.join(LABELS_FILE);
    let mut labels = read_labels(job_dir)?;
    labels.extend(entries.iter().cloned());
    let file = LabelsFile { format: LABELS_FORMAT, labels: &labels };
    let mut bytes = serde_json::to_vec_pretty(&file).map_err(|error| format!("{}: {error}", path.display()))?;
    bytes.push(b'\n');
    write_atomic(&path, &bytes).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use lazymkv_core::remembered::{Collision, Overrides, SubtitleOverride, SubtitleTrackOverride};
    use lazymkv_core::review::ReviewReason;
    use lazymkv_core::review_doc::{LabelKind, REVIEW_FILE, REVIEW_FORMAT};
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use lazymkv_core::tracks::SubtitleRole;

    /// The owner's answer for scan title 0's subtitle `stream`.
    fn subtitle(stream: u32, action: SubtitleOverride) -> SubtitleTrackOverride {
        SubtitleTrackOverride { title: 0, stream, action }
    }

    /// An approval at `time_unix` of a document that showed `subtitle_ambiguous`.
    fn approval(time_unix: u64) -> Reviewed {
        let reasons = vec![ReviewReason::SubtitleAmbiguous];
        Reviewed { time_unix, action: "approve".to_string(), reasons, asked: vec![], named: BTreeMap::new() }
    }

    #[test]
    fn a_second_review_adds_to_the_first() {
        let s = Scratch::new("review-store-two");
        let first = Overrides { subtitles: vec![subtitle(5, SubtitleOverride::Drop)], ..Overrides::default() };
        let second = Overrides {
            subtitles: vec![
                subtitle(5, SubtitleOverride::Keep { role: SubtitleRole::Sdh }),
                subtitle(6, SubtitleOverride::Drop),
            ],
            ..Overrides::default()
        };
        let once = record(&s.0, &first, approval(100)).unwrap();
        assert_eq!(once.overrides, first);
        assert_eq!(once.reviews, vec![approval(100)]);
        let twice = record(&s.0, &second, approval(200)).unwrap();
        let expected = ReviewFile {
            format: REVIEW_FORMAT.to_string(),
            overrides: first.merged(&second),
            reviews: vec![approval(100), approval(200)],
        };
        assert_eq!(twice, expected);
        assert_eq!(read(&s.0), Ok(Some(expected)));
        // On disk: pretty-printed, the keys in the order format, overrides, reviews, and a review's own keys in order.
        let text = fs::read_to_string(s.0.join(REVIEW_FILE)).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"lazymkv review v1\",\n  \"overrides\": {"), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
        let at = |key: &str| text.find(key).unwrap();
        assert!(at("\"overrides\"") < at("\"reviews\""), "{text}");
        assert!(at("\"time_unix\"") < at("\"action\": \"approve\"") && at("\"action\": \"approve\"") < at("\"reasons\""));
        assert!(text.contains("\"subtitle_ambiguous\""), "{text}");
    }

    #[test]
    fn a_file_of_another_format_is_refused_naming_it() {
        let s = Scratch::new("review-store-format");
        let path = s.write_path(REVIEW_FILE, r#"{"format": "lazymkv review v9", "overrides": {}, "reviews": []}"#);
        let refusal = format!("{}: the format is \"lazymkv review v9\", not \"lazymkv review v1\"", path.display());
        assert_eq!(read(&s.0), Err(refusal.clone()));
        // A review is not recorded over it, and the file is left as it was.
        assert_eq!(record(&s.0, &Overrides::default(), approval(100)), Err(refusal));
        assert!(fs::read_to_string(&path).unwrap().contains("v9"));
        // Not JSON, and a misspelt answer key, are refused naming it too.
        s.write(REVIEW_FILE, "{");
        assert_eq!(read(&s.0), Err(format!("{}: EOF while parsing an object at line 1 column 1", path.display())));
        s.write(REVIEW_FILE, r#"{"format": "lazymkv review v1", "overrides": {"subtitle": []}, "reviews": []}"#);
        let unknown =
            "overrides: unknown key \"subtitle\" (identity, season, titles, audio, subtitles, collision, folder)";
        assert_eq!(read(&s.0), Err(format!("{}: {unknown}", path.display())));
    }

    /// A subtitle label given at `time_unix` for stream `stream` of title `t00-00800`.
    fn label(time_unix: u64, stream: u32) -> LabelEntry {
        LabelEntry {
            time_unix,
            title_key: "t00-00800".to_string(),
            stream,
            kind: LabelKind::Subtitle,
            label: "commentary".to_string(),
            verdict: "regular".to_string(),
        }
    }

    #[test]
    fn labels_are_appended_and_never_rewritten() {
        let s = Scratch::new("review-store-labels");
        assert_eq!(read_labels(&s.0), Ok(Vec::new()));
        append_labels(&s.0, &[label(100, 2)]).unwrap();
        append_labels(&s.0, &[label(200, 3)]).unwrap();
        assert_eq!(read_labels(&s.0), Ok(vec![label(100, 2), label(200, 3)]));
        let text = fs::read_to_string(s.0.join(LABELS_FILE)).unwrap();
        assert!(text.starts_with("{\n  \"format\": \"lazymkv review labels v1\",\n  \"labels\": ["), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
        let at = |key: &str| text.find(key).unwrap();
        let keys = ["\"time_unix\"", "\"title_key\"", "\"stream\"", "\"kind\": \"subtitle\"", "\"label\": ", "\"verdict\""];
        assert!(keys.windows(2).all(|pair| at(pair[0]) < at(pair[1])), "{text}");
    }

    #[test]
    fn a_labels_file_of_another_format_is_refused_and_left_as_it_is() {
        let s = Scratch::new("review-store-labels-format");
        let path = s.write_path(LABELS_FILE, r#"{"format": "lazymkv review labels v9", "labels": []}"#);
        let refusal =
            format!("{}: the format is \"lazymkv review labels v9\", not \"lazymkv review labels v1\"", path.display());
        assert_eq!(read_labels(&s.0), Err(refusal.clone()));
        assert_eq!(append_labels(&s.0, &[label(100, 2)]), Err(refusal));
        assert!(fs::read_to_string(&path).unwrap().contains("v9"));
        s.write(LABELS_FILE, "{");
        assert_eq!(read_labels(&s.0), Err(format!("{}: EOF while parsing an object at line 1 column 1", path.display())));
    }

    #[test]
    fn a_missing_file_is_no_review() {
        let s = Scratch::new("review-store-missing");
        assert_eq!(read(&s.0), Ok(None));
    }

    /// A collision answer for `path`.
    fn collision(path: &str, action: Collision) -> CollisionAnswer {
        CollisionAnswer { path: path.to_string(), action }
    }

    #[test]
    fn forgetting_a_collision_answer_keeps_every_other_answer_and_the_reviews() {
        let s = Scratch::new("review-store-forget");
        // No file: nothing to forget, and no file is made.
        assert_eq!(forget_collisions(&s.0, &|_| false), Ok(false));
        assert!(!s.0.join(REVIEW_FILE).exists());
        let answers = Overrides {
            subtitles: vec![subtitle(5, SubtitleOverride::Drop)],
            collision: vec![
                collision("/lib/A/A.mkv", Collision::Replace),
                collision("/lib/B/B.mkv", Collision::KeepBoth),
                collision("/lib/C/C.mkv", Collision::Replace),
            ],
            ..Overrides::default()
        };
        record(&s.0, &answers, approval(100)).unwrap();
        // Nothing refused: the file is left as it is.
        let before = fs::read(s.0.join(REVIEW_FILE)).unwrap();
        assert_eq!(forget_collisions(&s.0, &|_| true), Ok(false));
        assert_eq!(fs::read(s.0.join(REVIEW_FILE)).unwrap(), before);
        // The replace answers forgotten: the keep-both answer, the track answer and the review stay.
        assert_eq!(forget_collisions(&s.0, &|answer| answer.action != Collision::Replace), Ok(true));
        let expected = ReviewFile {
            format: REVIEW_FORMAT.to_string(),
            overrides: Overrides {
                collision: vec![collision("/lib/B/B.mkv", Collision::KeepBoth)],
                ..answers.clone()
            },
            reviews: vec![approval(100)],
        };
        assert_eq!(read(&s.0), Ok(Some(expected)));
        // A file `read` refuses is refused and left as it is.
        let path = s.write_path(REVIEW_FILE, r#"{"format": "lazymkv review v9", "overrides": {}, "reviews": []}"#);
        let refusal = format!("{}: the format is \"lazymkv review v9\", not \"lazymkv review v1\"", path.display());
        assert_eq!(forget_collisions(&s.0, &|_| false), Err(refusal));
        assert!(fs::read_to_string(&path).unwrap().contains("v9"));
    }
}
