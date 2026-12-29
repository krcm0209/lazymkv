//! What a job does about the titles of its disc that cannot be read (spec 10.1 and 10.2): which title is ripped next,
//! which titles are unread, and what the message says is missing (PU5-R3 to R7, PU5-R10, PU5-R11). Pure: the engine
//! rips, counts and sends.

use crate::job::{FailureClass, State};
use crate::plan::season::episode_numbers_text;
use crate::plan::{PlannedRole, PlannedTitle};
use crate::record::{JobRecord, TitleRecord};
use crate::review::ReviewReason;

/// Whether a title is done with the disc phase: verified, kept after its second failed verification (design part 5.6
/// step 7), or an extra that is left out (the what-to-keep design, part 9.5). What is not done is what is missing
/// (PU5-R7). Def: the engine's steps, moved here by PU5-T2 (PU5-E1). Use: this module, the engine's steps.
pub fn is_done(title: &TitleRecord) -> bool {
    title.verified || title.rip_reviews.contains(&ReviewReason::VerifyFailed) || title.left_out.is_some()
}

/// Whether `title` is an extra of the job's plan. A title that the plan does not hold counts as a main one.
fn is_extra(record: &JobRecord, title: &TitleRecord) -> bool {
    record.plan.as_ref().is_some_and(|plan| plan.is_extra(&title.key))
}

/// How many times a title may fail on read errors while the disc is in (PU5-R4): twice when at least one other title
/// was read and checked in that time, else once. Once too after a copy that failed on a read error, which has read the
/// disc already. An unread title is not done, so `titles_read` only ever counts other titles.
fn tries(record: &JobRecord) -> u32 {
    if record.titles_read > 0 && record.copy_read_failures == 0 {
        2
    } else {
        1
    }
}

/// The position in `record.titles` of the title RipTitle and VerifyFile work on (PU5-R3): of the titles not done and
/// with tries left, the one with the fewest read failures, then the first in the plan's order. So all titles are tried
/// once before an unread one is tried again. When every main title is done, and only then, it is the first extra that
/// is not (the what-to-keep design, part 9.5): no extra is read before the movie, or in place of a part of it that
/// could not be read. None when no title is left to try. Def: PU5-T2. Use: PU5-T5.
pub fn next_title(record: &JobRecord) -> Option<usize> {
    let tries = tries(record);
    let open = record.titles.iter().enumerate().filter(|(_, title)| !is_done(title));
    let (extras, main): (Vec<_>, Vec<_>) = open.partition(|(_, title)| is_extra(record, title));
    if main.is_empty() {
        return extras.first().map(|(at, _)| *at);
    }
    let left = main.into_iter().filter(|(_, title)| title.read_failures < tries);
    left.min_by_key(|(at, title)| (title.read_failures, *at)).map(|(at, _)| at)
}

/// Whether `title` is given up for as long as the disc is in: it is not done, and no try of it can come any more. While
/// `next_title` still has a title, that one can be read and so bring the others a second try. After a copy that failed
/// on a read error nothing brings one. An extra is never given up: it is left out, and no job fails for one (KP6-E24).
/// Use: the engine's expected times.
pub fn is_given_up(record: &JobRecord, title: &TitleRecord) -> bool {
    let another_can_come = record.copy_read_failures == 0 && next_title(record).is_some();
    let tries = if another_can_come { 2 } else { tries(record) };
    !is_extra(record, title) && !is_done(title) && title.read_failures >= tries
}

/// The positions in `record.titles` of the unread titles, in the plan's order: those not done whose rip ended on read
/// errors since the disc last went in (PU5-R7). An extra is none: it is left out (the what-to-keep design, part 9.5).
/// Def: PU5-T2. Use: `unread_text`, PU5-T5.
pub fn unread_titles(record: &JobRecord) -> Vec<usize> {
    record
        .titles
        .iter()
        .enumerate()
        .filter(|(_, title)| !is_done(title) && title.read_failures > 0 && !is_extra(record, title))
        .map(|(at, _)| at)
        .collect()
}

/// The unread titles in one sentence, by the scan's title numbers: `title 0 (season 1 episode 1, 44 min) could not be
/// read`, or `titles 0 (..), 1 (..) and 2 (..) could not be read`. None with no unread title. Def: PU5-T2. Use:
/// `unfinished_text`, PU5-T5.
pub fn unread_text(record: &JobRecord) -> Option<String> {
    let named: Vec<String> =
        unread_titles(record).into_iter().map(|at| title_text(record, &record.titles[at])).collect();
    match named.as_slice() {
        [] => None,
        [one] => Some(format!("title {one} could not be read")),
        [rest @ .., last] => Some(format!("titles {} and {last} could not be read", rest.join(", "))),
    }
}

/// `title`'s number in the scan, with its episode and its length in brackets as far as the plan knows them. The length
/// is the plan's seconds rounded to the nearest minute.
fn title_text(record: &JobRecord, title: &TitleRecord) -> String {
    let planned = record.plan.as_ref().and_then(|plan| plan.titles.iter().find(|planned| planned.key == title.key));
    let length = planned
        .and_then(|planned| planned.seconds)
        .map(|seconds| format!("{} min", (u64::from(seconds) + 30) / 60));
    let known: Vec<String> = planned.and_then(episode_text).into_iter().chain(length).collect();
    if known.is_empty() {
        title.scan_title.to_string()
    } else {
        format!("{} ({})", title.scan_title, known.join(", "))
    }
}

/// `season 1 episode 1`, or the episode alone when its season is not known. None for a film's title, for a suggested
/// episode, which is a guess, and for one with no number.
fn episode_text(planned: &PlannedTitle) -> Option<String> {
    let PlannedRole::Episode(episode) = &planned.role else {
        return None;
    };
    if planned.suggested || episode.episodes.is_empty() {
        return None;
    }
    let numbers = episode_numbers_text(&episode.episodes);
    Some(match episode.season {
        Some(season) => format!("season {season} {numbers}"),
        None => numbers,
    })
}

/// The message of a job whose disc came out with titles unread (PU5-R11): `unread_text`, how many of the disc's titles
/// are kept (left out for a disc of one title), and what to do with the disc. The extras are not counted. `ejected` is
/// false when the eject failed. None with no unread title. Def: PU5-T2. Use: the engine's Eject in Ripping, PU5-T5.
pub fn unfinished_text(record: &JobRecord, ejected: bool) -> Option<String> {
    let unread = unread_text(record)?;
    let disc = disc_text(ejected);
    let main: Vec<&TitleRecord> = record.titles.iter().filter(|title| !is_extra(record, title)).collect();
    let planned = main.len();
    if planned == 1 {
        return Some(format!("{unread}; {disc}"));
    }
    let kept = match main.iter().filter(|title| is_done(title)).count() {
        0 => "no title is kept".to_string(),
        1 => format!("1 of {planned} titles is kept"),
        kept => format!("{kept} of {planned} titles are kept"),
    };
    Some(format!("{unread}; {kept}; {disc}"))
}

/// The message of a job whose whole-disc copy failed on a read error and did not fall back to direct mode, after the
/// eject (PU5-R11). `ejected` is false when the eject failed. Def: PU5-T2. Use: the engine's Eject in Copying, PU5-T6.
pub fn uncopied_text(ejected: bool) -> String {
    format!("the disc could not be copied; {}", disc_text(ejected))
}

/// Where the disc is and what the owner does with it.
fn disc_text(ejected: bool) -> &'static str {
    if ejected {
        "the disc was ejected; clean it and put it in again"
    } else {
        "the disc could not be ejected; take it out by hand, clean it and put it in again"
    }
}

/// Starts the count of tries again (PU5-R5): `read_failures` of every title and `titles_read` go to 0. Before that the
/// record gets the mark `unread`, which is never cleared (PU5-R10), when a title has a read failure or the job failed
/// on a read error in Ripping, as an older version's job did without a count. Called while `record` still holds the
/// state before the transition. Def: PU5-T2. Use: the engine's write of a transition, PU5-T5.
pub fn start_count_again(record: &mut JobRecord) {
    let failed_ripping = matches!(
        &record.state,
        State::Failed { class: FailureClass::MediaReadError, from } if **from == State::Ripping
    );
    if failed_ripping || record.titles.iter().any(|title| title.read_failures > 0) {
        record.unread = true;
    }
    record.titles_read = 0;
    for title in &mut record.titles {
        title.read_failures = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::wanted_languages;
    use crate::lookup::{Identity, IdentityStep, RuntimeFacts};
    use crate::plan::extras::ExtraKind;
    use crate::plan::tv::Episode;
    use crate::plan::{Kind, KindSource, Mode, Plan, PlanEvidence};
    use crate::record::JOB_FORMAT;

    /// A TV plan of these titles, each keyed by its place.
    fn plan_of(titles: Vec<PlannedTitle>) -> Plan {
        Plan {
            identity: Identity {
                step: IdentityStep::DiscdbOne,
                confidence: 0.95,
                tmdb: None,
                title: None,
                year: None,
                original_language: None,
                review: None,
                plausible: Vec::new(),
                runtime_check: None,
                lookup_pending: false,
                evidence: Vec::new(),
            },
            kind: Kind::Tv,
            kind_source: KindSource::Discdb,
            titles,
            mode: Mode::Direct,
            identity_confidence: 0.95,
            title_confidence: 0.98,
            reviews: Vec::new(),
            notes: Vec::new(),
            versions_left_out: Vec::new(),
            disc_number: None,
            wanted: wanted_languages(None),
            session: None,
            evidence: PlanEvidence {
                name: None,
                candidates: Vec::new(),
                groups: Vec::new(),
                rivals: Vec::new(),
                title_rule: None,
                labels: Vec::new(),
                discdb_matches: Vec::new(),
                runtime: RuntimeFacts::default(),
                sentences: Vec::new(),
                kind_lookup_pending: false,
                kind_match_fit: false,
            },
        }
    }

    fn planned(at: u32, seconds: u32, role: PlannedRole) -> PlannedTitle {
        PlannedTitle {
            key: format!("t{at:02}-0080{at}"),
            title: at,
            role,
            seconds: Some(seconds),
            size: None,
            source_file: None,
            suggested: false,
            remembered: false,
        }
    }

    fn episode(season: Option<u32>, numbers: &[u32]) -> PlannedRole {
        PlannedRole::Episode(Episode { season, episodes: numbers.to_vec(), name: None })
    }

    /// A job in Ripping with these planned titles, of which nothing was ripped yet.
    fn record_of(titles: Vec<PlannedTitle>) -> JobRecord {
        let records = titles
            .iter()
            .map(|planned| TitleRecord {
                key: planned.key.clone(),
                scan_title: planned.title,
                rip_index: None,
                attempts: 0,
                verified: false,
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
        JobRecord {
            format: JOB_FORMAT.to_string(),
            id: "abc-1".to_string(),
            fingerprint: "ABC".to_string(),
            disc_id: None,
            drive: "tok0".to_string(),
            created_unix: 1,
            updated_unix: 2,
            state: State::Ripping,
            message: None,
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan: Some(plan_of(titles)),
            titles: records,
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

    /// The disc of three titles: season 1, episodes 1, 2 and 3, 4. Their lengths are 43:45, 88:15 and 44:00, which
    /// round to 44, 88 and 44 minutes.
    fn three() -> JobRecord {
        record_of(vec![
            planned(0, 2_625, episode(Some(1), &[1])),
            planned(1, 5_295, episode(Some(1), &[2, 3])),
            planned(2, 2_640, episode(Some(1), &[4])),
        ])
    }

    /// A film's disc of one title, 133 minutes long.
    fn film() -> JobRecord {
        record_of(vec![planned(0, 7_980, PlannedRole::Feature { edition: None, theatrical: true })])
    }

    /// `record` with these read failures, title by title, and with the titles at `verified` verified.
    fn with(mut record: JobRecord, failures: &[u32], verified: &[usize]) -> JobRecord {
        assert_eq!(record.titles.len(), failures.len());
        for (title, count) in record.titles.iter_mut().zip(failures) {
            title.read_failures = *count;
        }
        for &at in verified {
            record.titles[at].verified = true;
        }
        record
    }

    /// PU5-R3, PU5-R4: all titles are tried once, then the unread one once more, and no third time.
    #[test]
    fn every_title_is_tried_once_before_a_second_try() {
        let mut record = with(three(), &[1, 0, 0], &[1]);
        record.titles_read = 1;
        assert_eq!(next_title(&record), Some(2));
        record.titles[2].verified = true;
        record.titles_read = 2;
        assert_eq!(next_title(&record), Some(0));
        record.titles[0].read_failures = 2;
        assert_eq!(next_title(&record), None);
    }

    /// The title VerifyFile checks is the one RipTitle ripped: a second try whose rip succeeded and whose check then
    /// failed is still the next title, since a failed check changes neither its read failures nor `titles_read`.
    #[test]
    fn a_failed_check_of_a_second_try_keeps_the_title_next() {
        let mut record = with(three(), &[1, 1, 0], &[2]);
        record.titles_read = 1;
        assert_eq!(next_title(&record), Some(0));
        record.titles[0].verify_failures = 1;
        assert_eq!(next_title(&record), Some(0));
    }

    #[test]
    fn two_unread_titles_are_tried_again_in_plan_order() {
        let mut record = with(three(), &[1, 0, 1], &[1]);
        record.titles_read = 1;
        assert_eq!(next_title(&record), Some(0));
        record.titles[0].read_failures = 2;
        assert_eq!(next_title(&record), Some(2));
    }

    /// A title is given up only once no try of it can come any more. While another title can still be read, that would
    /// bring a second try.
    #[test]
    fn a_title_is_given_up_when_no_try_can_come() {
        let given_up = |record: &JobRecord| -> Vec<bool> {
            record.titles.iter().map(|title| is_given_up(record, title)).collect()
        };
        for (failures, verified, titles_read, copy_read_failures, expected) in [
            ([0, 0, 0], &[][..], 0, 0, [false, false, false]),
            // The third title is still to be read.
            ([1, 1, 0], &[], 0, 0, [false, false, false]),
            ([1, 1, 1], &[], 0, 0, [true, true, true]),
            ([1, 0, 1], &[1], 1, 0, [false, false, false]),
            ([2, 0, 1], &[1], 1, 0, [true, false, false]),
            ([2, 0, 0], &[1, 2], 2, 0, [true, false, false]),
            // After a copy that failed on a read error there is one try, whatever else is read.
            ([1, 0, 0], &[], 0, 1, [true, false, false]),
        ] {
            let record = JobRecord { titles_read, copy_read_failures, ..with(three(), &failures, verified) };
            assert_eq!(given_up(&record), expected, "{failures:?} {verified:?}");
        }
        // One that was kept after its second failed check is done.
        let mut kept = with(three(), &[1, 1, 1], &[]);
        kept.titles[0].rip_reviews = vec![ReviewReason::VerifyFailed];
        assert_eq!(given_up(&kept), [false, true, true]);
    }

    /// PU5-R4: with no other title read, nothing is tried twice.
    #[test]
    fn a_disc_of_which_nothing_was_read_gets_one_pass() {
        assert_eq!(next_title(&with(three(), &[1, 1, 0], &[])), Some(2));
        assert_eq!(next_title(&with(three(), &[1, 1, 1], &[])), None);
    }

    #[test]
    fn a_single_title_gets_one_try() {
        assert_eq!(next_title(&film()), Some(0));
        assert_eq!(next_title(&with(film(), &[1], &[])), None);
    }

    /// PU5-R4: the copy has read the disc twice already.
    #[test]
    fn a_job_fallen_back_from_a_copy_gets_one_pass() {
        let two = record_of(vec![
            planned(0, 2_640, episode(Some(1), &[1])),
            planned(1, 2_640, episode(Some(1), &[2])),
        ]);
        let mut record = with(two, &[1, 0], &[1]);
        record.titles_read = 1;
        assert_eq!(next_title(&record), Some(0));
        record.copy_read_failures = 2;
        assert_eq!(next_title(&record), None);
    }

    /// PU5-R4: a rip whose verification failed is not another title that was read.
    #[test]
    fn a_title_ripped_well_whose_check_failed_gives_itself_no_second_try() {
        let mut record = with(film(), &[1], &[]);
        record.titles[0].verify_failures = 1;
        assert_eq!(next_title(&record), None);
    }

    /// PU5-R5, PU5-R10: the counts go, the mark stays, and a job that an older version failed gets the mark too.
    #[test]
    fn starting_the_count_again_keeps_the_mark() {
        let mut record = with(three(), &[2, 0, 0], &[1, 2]);
        record.titles_read = 2;
        for _ in 0..2 {
            start_count_again(&mut record);
            assert!(record.titles.iter().all(|title| title.read_failures == 0), "{:?}", record.titles);
            assert_eq!(record.titles_read, 0);
            assert!(record.unread);
            assert_eq!(next_title(&record), Some(0));
        }
        let failed = |from: State| {
            let mut record = three();
            record.state = State::Failed { class: FailureClass::MediaReadError, from: Box::new(from) };
            start_count_again(&mut record);
            assert_eq!(next_title(&record), Some(0));
            record.unread
        };
        assert!(failed(State::Ripping));
        assert!(!failed(State::Copying));
        let mut fresh = three();
        start_count_again(&mut fresh);
        assert_eq!(fresh, three());
    }

    /// Design part 5.6 step 7: a title kept with verify_failed is neither tried again nor missing.
    #[test]
    fn a_title_kept_after_its_second_failed_check_is_done() {
        let mut record = with(three(), &[1, 0, 0], &[1, 2]);
        record.titles_read = 2;
        assert!(!is_done(&record.titles[0]));
        assert_eq!(unread_titles(&record), vec![0]);
        record.titles[0].verify_failures = 2;
        record.titles[0].rip_reviews = vec![ReviewReason::VerifyFailed];
        assert!(is_done(&record.titles[0]));
        assert_eq!(next_title(&record), None);
        assert_eq!(unread_titles(&record), Vec::<usize>::new());
        assert_eq!(unread_text(&record), None);
        assert_eq!(unfinished_text(&record, true), None);
    }

    #[test]
    fn the_sentence_names_the_missing_title_and_what_is_kept() {
        let record = with(three(), &[2, 0, 0], &[1, 2]);
        assert_eq!(unread_text(&record).as_deref(), Some("title 0 (season 1 episode 1, 44 min) could not be read"));
        assert_eq!(
            unfinished_text(&record, true).as_deref(),
            Some(
                "title 0 (season 1 episode 1, 44 min) could not be read; 2 of 3 titles are kept; the disc was ejected; \
                 clean it and put it in again"
            )
        );
    }

    #[test]
    fn two_missing_titles_are_named_in_one_sentence() {
        let record = with(three(), &[2, 0, 2], &[1]);
        assert_eq!(
            unfinished_text(&record, true).as_deref(),
            Some(
                "titles 0 (season 1 episode 1, 44 min) and 2 (season 1 episode 4, 44 min) could not be read; \
                 1 of 3 titles is kept; the disc was ejected; clean it and put it in again"
            )
        );
    }

    /// Three missing titles have commas before the last. With nothing kept the sentence says that.
    #[test]
    fn nothing_kept_says_so() {
        let record = with(three(), &[1, 1, 1], &[]);
        assert_eq!(
            unfinished_text(&record, true).as_deref(),
            Some(
                "titles 0 (season 1 episode 1, 44 min), 1 (season 1 episodes 2 to 3, 88 min) and \
                 2 (season 1 episode 4, 44 min) could not be read; no title is kept; the disc was ejected; \
                 clean it and put it in again"
            )
        );
    }

    #[test]
    fn a_suggested_episode_is_not_named() {
        let mut record = with(three(), &[1, 0, 0], &[1, 2]);
        record.plan.as_mut().unwrap().titles[0].suggested = true;
        assert_eq!(unread_text(&record).as_deref(), Some("title 0 (44 min) could not be read"));
    }

    /// An episode whose season the plan does not know has its number alone, and one with no number is not named.
    #[test]
    fn an_episode_is_named_with_what_the_plan_knows_of_it() {
        let text = |role: PlannedRole| unread_text(&with(record_of(vec![planned(0, 2_640, role)]), &[1], &[]));
        assert_eq!(text(episode(None, &[4])).as_deref(), Some("title 0 (episode 4, 44 min) could not be read"));
        assert_eq!(text(episode(Some(1), &[])).as_deref(), Some("title 0 (44 min) could not be read"));
    }

    #[test]
    fn a_films_title_has_its_length_alone() {
        assert_eq!(
            unfinished_text(&with(film(), &[1], &[]), true).as_deref(),
            Some("title 0 (133 min) could not be read; the disc was ejected; clean it and put it in again")
        );
    }

    #[test]
    fn a_title_of_no_known_length_has_no_empty_bracket() {
        let text = |mut record: JobRecord| {
            record.plan.as_mut().unwrap().titles[0].seconds = None;
            unread_text(&record)
        };
        assert_eq!(text(with(film(), &[1], &[])).as_deref(), Some("title 0 could not be read"));
        assert_eq!(
            text(with(three(), &[1, 0, 0], &[])).as_deref(),
            Some("title 0 (season 1 episode 1) could not be read")
        );
    }

    #[test]
    fn a_failed_eject_says_to_take_the_disc_out_by_hand() {
        assert_eq!(
            unfinished_text(&with(three(), &[2, 0, 0], &[1, 2]), false).as_deref(),
            Some(
                "title 0 (season 1 episode 1, 44 min) could not be read; 2 of 3 titles are kept; the disc could not be \
                 ejected; take it out by hand, clean it and put it in again"
            )
        );
    }

    /// The disc of `film` with two extras of 5 and 3 minutes.
    fn film_with_extras() -> JobRecord {
        let extra = || PlannedRole::Extra { kind: ExtraKind::Other, name: None };
        record_of(vec![
            planned(0, 7_980, PlannedRole::Feature { edition: None, theatrical: true }),
            planned(1, 300, extra()),
            planned(2, 180, extra()),
        ])
    }

    /// The what-to-keep design, part 9.5: an extra is ripped only when every main title is done, so a movie that could
    /// not be read ends the disc phase and no extra is read before it.
    #[test]
    fn an_extra_is_next_only_when_every_main_title_is_done() {
        assert_eq!(next_title(&film_with_extras()), Some(0));
        assert_eq!(next_title(&with(film_with_extras(), &[1, 0, 0], &[])), None);
        let mut record = with(film_with_extras(), &[0, 0, 0], &[0]);
        assert_eq!(next_title(&record), Some(1));
        record.titles[1].left_out = Some("it could not be read".to_string());
        assert!(is_done(&record.titles[1]));
        assert_eq!(next_title(&record), Some(2));
        record.titles[2].verified = true;
        assert_eq!(next_title(&record), None);
    }

    /// KP6-E24: an extra that cannot be read is left out, so no job fails for one and none is ever given up.
    #[test]
    fn an_extra_is_never_given_up() {
        let given_up = |record: &JobRecord| -> Vec<bool> {
            record.titles.iter().map(|title| is_given_up(record, title)).collect()
        };
        // Each extra has had all its tries, and the movie is still to be read.
        let mut record = with(film_with_extras(), &[0, 2, 2], &[]);
        assert_eq!(given_up(&record), [false; 3]);
        // After a copy that failed on a read error nothing brings a try to any title.
        record.copy_read_failures = 1;
        record.titles[0].read_failures = 1;
        assert_eq!(given_up(&record), [true, false, false]);
    }

    /// An extra is never named as missing, and the titles that are kept are the main ones.
    #[test]
    fn the_sentence_names_and_counts_no_extra() {
        assert_eq!(
            unfinished_text(&with(film_with_extras(), &[1, 0, 0], &[]), true).as_deref(),
            Some("title 0 (133 min) could not be read; the disc was ejected; clean it and put it in again")
        );
        let record = with(film_with_extras(), &[0, 1, 0], &[0]);
        assert_eq!(unread_titles(&record), Vec::<usize>::new());
        assert_eq!(unfinished_text(&record, true), None);
    }

    #[test]
    fn the_sentence_for_a_copy() {
        assert_eq!(
            uncopied_text(true),
            "the disc could not be copied; the disc was ejected; clean it and put it in again"
        );
        assert_eq!(
            uncopied_text(false),
            "the disc could not be copied; the disc could not be ejected; take it out by hand, clean it and put it in \
             again"
        );
    }
}
