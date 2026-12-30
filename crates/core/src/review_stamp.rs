//! The stamp of a review document: a short word made of what its reader was shown. The answers bring it back, so that
//! an answer to a sheet that is no longer the job's is refused before anything is saved (RF-R1 to RF-R3).

use sha1::{Digest as _, Sha1};

use crate::job::State;
use crate::plan::Plan;
use crate::record::{sorted_notes, sorted_titles, JobRecord, TitleRecord};
use crate::refusal::{Refusal, RefusalCode};
use crate::review::{Note, Noted};

/// How many characters of a SHA-1 a half of the stamp is. That is enough: a stamp is only compared with the one of its
/// own job.
const HALF: usize = 16;

/// What a user is shown of a job's record. `updated_unix` is left out: the record is also written when nothing that is
/// shown changed. So is the note that the job's recordings wait to be copied (RF-E10): the engine can add it while the
/// job is held, and the sheet never says it. The titles and the notes are in the order of the file, so that a restart
/// changes nothing (RF-R2).
#[derive(serde::Serialize)]
struct Shown<'a> {
    state: &'a State,
    plan: Option<&'a Plan>,
    #[serde(serialize_with = "sorted_titles")]
    titles: &'a [TitleRecord],
    collisions: &'a [String],
    #[serde(serialize_with = "sorted_notes")]
    notes: Vec<Noted>,
}

/// The stamp of the sheet that the job would show now: `answers-decision` (RF-R1). The first half covers what a user
/// answered, the second what the engine decided. `review`: the bytes of the job folder's review.json, empty without
/// one. `waits`: an answer waits for its turn. Def: the review page's answers, task 2. Use: the engine's `stamp_of`.
pub fn stamp(record: &JobRecord, review: &[u8], waits: bool) -> String {
    let is_shown = |noted: &&Noted| noted.note != Note::TuningEvidencePending;
    let shown = Shown {
        state: &record.state,
        plan: record.plan.as_ref(),
        titles: &record.titles,
        collisions: &record.collisions,
        notes: record.notes.iter().filter(is_shown).cloned().collect(),
    };
    let shown = serde_json::to_vec(&shown).expect("a job's record is written as JSON at every step");
    format!("{}-{}", half(&[&[u8::from(waits)], review]), half(&[&shown]))
}

/// The refusal of an answer that brings back the stamp `given`, when the job's stamp is `now`: the job was answered
/// already when the first half is another one, and it was decided again when only the second is (RF-R3). None: go on;
/// so it is without a stamp, for a program from before there was one. Def: the review page's answers, task 2. Use:
/// the engine's approval and discard.
pub fn refused(job: &str, given: Option<&str>, now: &str) -> Option<Refusal> {
    let given = given.filter(|given| *given != now)?;
    let answers = answers_half(given);
    Some(if answers.is_some() && answers != answers_half(now) {
        Refusal::new(RefusalCode::AnsweredAlready, format!("job {job} was answered already"))
    } else {
        // A stamp that cannot be read is among these: nobody can say that the job was answered.
        let text = format!("job {job} changed since this sheet was made; ask for it again");
        Refusal::new(RefusalCode::OutOfDate, text)
    })
}

/// The first half of a stamp, or None when the word is no stamp.
fn answers_half(stamp: &str) -> Option<&str> {
    let is_half = |half: &str| half.len() == HALF && half.bytes().all(|byte| byte.is_ascii_hexdigit());
    let (answers, decision) = stamp.split_once('-')?;
    (is_half(answers) && is_half(decision)).then_some(answers)
}

/// The first characters of the SHA-1 of the parts, one after the other.
fn half(parts: &[&[u8]]) -> String {
    let mut hash = Sha1::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().as_slice().iter().take(HALF / 2).map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision::{Confidences, Disposition, FileDecision};
    use crate::job::Held;
    use crate::plan::season::tests::named;
    use crate::record::{TuningCopy, JOB_FORMAT};
    use crate::review::ReviewReason;
    use crate::tracks::audio::AudioDecision;
    use crate::tracks::layout::Layout;
    use crate::tracks::subtitle::{SubtitleCase, SubtitleDecision};

    /// The bytes of a review.json with one approval; the stamp does not read them.
    const REVIEW: &[u8] = b"{\"format\": \"lazymkv review v1\"}\n";

    /// A decision that keeps no track, held for the reason that the file is there already.
    fn decision(key: &str) -> FileDecision {
        FileDecision {
            title_key: key.to_string(),
            audio: AudioDecision {
                kept: vec![],
                dropped: vec![],
                reference: None,
                verdict_reference: None,
                notes: vec![],
                reviews: vec![],
                confidence: 0.95,
                description_alignment: None,
                menu: vec![],
                in_doubt: vec![],
                remembered_by: vec![],
                doubted_by_menu: false,
            },
            subtitles: SubtitleDecision {
                kept: vec![],
                dropped: vec![],
                set_aside: vec![],
                full: vec![],
                groups: vec![],
                dialogue_group: None,
                dialogue_pick: None,
                pairs: vec![],
                case: SubtitleCase::Ambiguous,
                confidence: 0.6,
                notes: vec![],
                reviews: vec![],
                in_doubt: vec![],
                remembered_by: vec![],
                called_commentary: vec![],
            },
            layout: Layout { tracks: vec![], chapters_kept: true },
            resolution: None,
            edition: None,
            path: None,
            copy: None,
            unlisted: None,
            misnumbered: None,
            off_length: None,
            short: None,
            missing: vec![],
            confidences: Confidences { identity: 0.9, title: 0.98, track: 0.6 },
            reviews: vec![ReviewReason::PathCollision],
            notes: vec![],
            read_errors: vec![],
            disposition: Disposition::NeedsReview,
        }
    }

    fn title(key: &str) -> TitleRecord {
        TitleRecord {
            key: key.to_string(),
            scan_title: 0,
            rip_index: Some(0),
            attempts: 1,
            verified: true,
            verify_failures: 0,
            read_errors: vec![],
            rip_reviews: vec![],
            decision: Some(decision(key)),
            filed: None,
            in_library: None,
            rip_started_ms: None,
            copy_index: None,
            read_failures: 0,
            left_out: None,
        }
    }

    fn note(detail: &str) -> Noted {
        Noted { note: Note::PossibleCommentary, stream: Some(8), detail: detail.to_string() }
    }

    /// A job held at the gate with two decided titles, a file in the way and two notes.
    fn held() -> JobRecord {
        JobRecord {
            format: JOB_FORMAT.to_string(),
            id: "abc-1".to_string(),
            fingerprint: "ABC".to_string(),
            disc_id: None,
            drive: "tok0".to_string(),
            created_unix: 1_800_000_000,
            updated_unix: 1_800_000_900,
            state: State::NeedsReview { held: Held::DispositionGate },
            message: None,
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan: Some(named(Some("Marmalade Station"), Some(2011), &[(1, &[1]), (1, &[2])])),
            titles: vec![title("t00-00800"), title("t01-00801")],
            filed_unix: None,
            collisions: vec!["M:/Shows/one.mkv".to_string()],
            notes: vec![note("track 8 may be a commentary"), note("track 9 may be a commentary")],
            tuning_copy: None,
            rip_deleted_unix: None,
            copy_read_failures: 0,
            titles_read: 0,
            unread: false,
        }
    }

    /// `held` with `change` made.
    fn held_with(change: impl FnOnce(&mut JobRecord)) -> JobRecord {
        let mut record = held();
        change(&mut record);
        record
    }

    /// The two halves of a stamp.
    fn halves(stamp: &str) -> (&str, &str) {
        let halves = stamp.split_once('-').unwrap();
        for half in [halves.0, halves.1] {
            assert!(half.len() == 16 && half.bytes().all(|byte| byte.is_ascii_hexdigit()), "{stamp}");
        }
        halves
    }

    /// RF-R1, RF-R2: what no user sees is not in the stamp. The record is also written when the job's recordings are
    /// copied, or their copy has to wait, which is noted on a job that is held already (RF-E10); and a program that
    /// starts again reads the titles and the notes in the order of the file.
    #[test]
    fn the_stamp_is_the_same_for_the_same_content() {
        let first = stamp(&held(), REVIEW, false);
        halves(&first);
        let same: [fn(&mut JobRecord); 5] = [
            |_| {},
            |record| record.updated_unix += 60,
            |record| record.tuning_copy = Some(TuningCopy::Done),
            |record| {
                let note = Note::TuningEvidencePending;
                record.notes.push(Noted { note, stream: None, detail: String::new() });
            },
            |record| {
                record.titles.reverse();
                record.notes.reverse();
            },
        ];
        for change in same {
            assert_eq!(stamp(&held_with(change), REVIEW, false), first);
        }
        let text = serde_json::to_string_pretty(&held()).unwrap();
        assert_eq!(stamp(&serde_json::from_str(&text).unwrap(), REVIEW, false), first);
    }

    #[test]
    fn each_thing_a_user_was_shown_changes_the_stamp() {
        let first = stamp(&held(), REVIEW, false);
        let (answers, decision) = halves(&first);
        let shown: [fn(&mut JobRecord); 5] = [
            |record| record.state = State::NeedsReview { held: Held::AfterCopy },
            |record| record.titles[1].decision.as_mut().unwrap().reviews.clear(),
            |record| record.collisions.push("M:/Shows/two.mkv".to_string()),
            |record| record.notes.truncate(1),
            |record| record.plan.as_mut().unwrap().identity.year = Some(2012),
        ];
        let mut seen = vec![decision.to_string()];
        for change in shown {
            let changed = stamp(&held_with(change), REVIEW, false);
            let (same, other) = halves(&changed);
            assert_eq!(same, answers);
            assert!(!seen.contains(&other.to_string()), "{changed}");
            seen.push(other.to_string());
        }
        let mut seen = vec![answers.to_string()];
        for (review, waits) in [(&b""[..], false), (&b""[..], true), (REVIEW, true), (&b"{}\n"[..], false)] {
            let changed = stamp(&held(), review, waits);
            let (other, same) = halves(&changed);
            assert_eq!(same, decision);
            assert!(!seen.contains(&other.to_string()), "{changed}");
            seen.push(other.to_string());
        }
    }

    /// RF-R3.
    #[test]
    fn the_two_halves_tell_the_refusals_apart() {
        let sheet = stamp(&held(), b"", false);
        let decided_again = held_with(|record| record.collisions.clear());
        let answered = Refusal::new(RefusalCode::AnsweredAlready, "job abc-1 was answered already");
        let text = "job abc-1 changed since this sheet was made; ask for it again";
        let out_of_date = Refusal::new(RefusalCode::OutOfDate, text);
        let rows = [
            (stamp(&held(), b"", false), None),
            (stamp(&held(), b"", true), Some(&answered)),
            (stamp(&held(), REVIEW, false), Some(&answered)),
            // Both halves differ once the answered job went on.
            (stamp(&decided_again, REVIEW, false), Some(&answered)),
            (stamp(&decided_again, b"", false), Some(&out_of_date)),
        ];
        for (now, expected) in rows {
            assert_eq!(refused("abc-1", Some(&sheet), &now).as_ref(), expected, "{sheet} {now}");
            // A program that brings no stamp is treated as before there was one.
            assert_eq!(refused("abc-1", None, &now), None);
        }
    }

    /// It cannot say that somebody answered, so the user gets the sheet again.
    #[test]
    fn a_stamp_that_cannot_be_read_is_out_of_date() {
        let now = stamp(&held(), REVIEW, false);
        let (answers, decision) = halves(&now);
        let (one_word, short) = (format!("{answers}{decision}"), format!("{}-{decision}", &answers[..15]));
        let (longer, no_number) = (format!("{now}-1"), format!("zzzzzzzzzzzzzzzz-{decision}"));
        for given in ["", "-", "a word", &one_word, &short, &longer, &no_number] {
            let refusal = refused("abc-1", Some(given), &now);
            assert_eq!(refusal.and_then(|refusal| refusal.code), Some(RefusalCode::OutOfDate), "{given:?}");
        }
    }
}
