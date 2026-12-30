//! How far the whole disc is, beside the running step's own fraction: the desktop app shows one bar for a disc. Pure
//! (no I/O).

use crate::record::JobRecord;

/// The part of the whole disc that is copied while `step` of `record`'s job is `fraction` done, from 0.0 to 1.0.
/// A `CopyDisc` is the disc itself. A `RipTitle` counts the bytes of the plan's wanted titles: those already ripped,
/// and the share of `title`, which counts once also when it is ripped again. An extra that is left out is no part of
/// the disc, and one without a size counts nothing. None for every other step, for a title the plan does not want, and
/// when the size of any other wanted title is unknown.
/// Def: the desktop app's engine part, task 1. Use: the desktop app's engine part, task 3.
pub fn overall(record: &JobRecord, step: &str, title: Option<&str>, fraction: f64) -> Option<f64> {
    match step {
        "CopyDisc" => Some(fraction),
        "RipTitle" => {
            let ripped = |key: &str| record.titles.iter().any(|t| t.key == key && t.rip_index.is_some());
            let left_out = |key: &str| record.titles.iter().any(|t| t.key == key && t.left_out.is_some());
            let (mut total, mut done, mut current) = (0, 0, None);
            for planned in record.plan.as_ref()?.wanted_titles().filter(|planned| !left_out(&planned.key)) {
                let size = if planned.role.is_extra() { planned.size.unwrap_or(0) } else { planned.size? };
                total += size;
                if Some(planned.key.as_str()) == title {
                    current = Some(size);
                } else if ripped(&planned.key) {
                    done += size;
                }
            }
            let current = current?;
            (total > 0).then(|| (done as f64 + fraction * current as f64) / total as f64)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::State;
    use crate::plan::season::tests::named;
    use crate::plan::extras::ExtraKind;
    use crate::plan::PlannedRole;
    use crate::record::{JobRecord, TitleRecord, JOB_FORMAT};

    /// A job whose plan wants `t00`, `t01` and `t02` of 60, 30 and 10 bytes and not `t03` of 500, with the titles of
    /// `ripped` ripped.
    fn job(ripped: &[&str]) -> JobRecord {
        let mut plan = named(Some("Stand-in Show"), Some(2011), &[(1, &[1]), (1, &[2]), (1, &[3]), (1, &[4])]);
        for (at, (title, size)) in plan.titles.iter_mut().zip([60, 30, 10, 500]).enumerate() {
            title.key = format!("t{at:02}");
            title.size = Some(size);
        }
        plan.titles[3].role = PlannedRole::NotWanted;
        let titles = plan
            .wanted_titles()
            .map(|title| TitleRecord {
                key: title.key.clone(),
                scan_title: title.title,
                rip_index: ripped.contains(&title.key.as_str()).then_some(0),
                attempts: 1,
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
            created_unix: 1_800_000_000,
            updated_unix: 1_800_000_060,
            state: State::Ripping,
            message: None,
            rip_again: false,
            profile: "job.mmcp.xml".to_string(),
            plan: Some(plan),
            titles,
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

    fn none_ripped() -> JobRecord {
        job(&[])
    }

    fn first_ripped() -> JobRecord {
        job(&["t00"])
    }

    fn all_ripped() -> JobRecord {
        job(&["t00", "t01", "t02"])
    }

    fn one_size_unknown() -> JobRecord {
        let mut record = none_ripped();
        record.plan.as_mut().unwrap().titles[1].size = None;
        record
    }

    /// Nothing ripped yet, and `t01` is an extra that the scan gives no size for.
    fn an_extra_without_a_size() -> JobRecord {
        let mut record = one_size_unknown();
        record.plan.as_mut().unwrap().titles[1].role = PlannedRole::Extra { kind: ExtraKind::Other, name: None };
        record
    }

    fn no_plan() -> JobRecord {
        JobRecord { plan: None, ..none_ripped() }
    }

    #[test]
    fn the_whole_disc_counts_bytes_of_the_wanted_titles() {
        assert_eq!(overall(&none_ripped(), "RipTitle", Some("t00"), 0.5), Some(0.30));
        assert_eq!(overall(&first_ripped(), "RipTitle", Some("t01"), 0.5), Some(0.75));
        assert_eq!(overall(&all_ripped(), "RipTitle", Some("t02"), 1.0), Some(1.0));
    }

    #[test]
    fn a_title_ripped_again_counts_once() {
        assert_eq!(overall(&all_ripped(), "RipTitle", Some("t00"), 0.0), Some(0.40));
    }

    /// The what-to-keep design, part 9.5: an extra never takes anything from the movie, so one without a size does not
    /// take the bar away. It counts nothing, and while it is ripped the bar stays where it is.
    #[test]
    fn an_extra_without_a_size_counts_nothing() {
        assert_eq!(overall(&an_extra_without_a_size(), "RipTitle", Some("t00"), 0.5), Some(30.0 / 70.0));
        assert_eq!(overall(&an_extra_without_a_size(), "RipTitle", Some("t02"), 0.0), Some(0.0));
        assert_eq!(overall(&an_extra_without_a_size(), "RipTitle", Some("t01"), 0.5), Some(0.0));
    }

    /// The what-to-keep design, part 9.5: a title that is left out is neither ripped nor still to come, so the disc is
    /// whole without it.
    #[test]
    fn a_title_left_out_is_no_part_of_the_disc() {
        let mut record = first_ripped();
        record.titles[1].left_out = Some("it could not be read".to_string());
        assert_eq!(overall(&record, "RipTitle", Some("t02"), 0.0), Some(60.0 / 70.0));
        assert_eq!(overall(&record, "RipTitle", Some("t02"), 1.0), Some(1.0));
    }

    #[test]
    fn a_copy_is_its_own_share_and_other_steps_have_none() {
        assert_eq!(overall(&none_ripped(), "CopyDisc", None, 0.25), Some(0.25));
        assert_eq!(overall(&first_ripped(), "Remux", Some("t00"), 0.5), None);
        assert_eq!(overall(&one_size_unknown(), "RipTitle", Some("t00"), 0.5), None);
        assert_eq!(overall(&no_plan(), "RipTitle", Some("t00"), 0.5), None);
        // Not a wanted title.
        assert_eq!(overall(&none_ripped(), "RipTitle", Some("t99"), 0.5), None);
    }
}
