//! Phase 4 design part 7.3 (T42-R4, T42-R6): the season sessions a TV plan puts in force. `sessions_in_force` is
//! every stored session with the disc released from it (`tv::release`) and the plan's wanted episodes assigned to
//! the sessions of their seasons; `plan_seasons` is the seasons those episodes name. Pure: the engine reads and
//! writes the files.

use crate::lookup::tmdb::{TmdbKind, TmdbRecord};
use crate::plan::tv::{self, SeasonSession};
use crate::plan::{Kind, Plan, PlannedRole};

/// The season sessions after `plan` is in force for the disc `fingerprint`: `release(stored, fingerprint)`, then, for a
/// TV plan whose identity is a show, each wanted title that is not suggested and whose role is an episode with a
/// season and at least one number is assigned (`tv::assign`) to the session of that show and season (T42-E20). A
/// session no stored one matches is made with `SeasonSession::new`; a session made, or stored with no count, takes
/// TMDb's episode count for its season when `record` is that show's (T42-R6). A film plan, or a TV plan with no show,
/// only releases. Sorted by show and season. Def: phase 4 pull request 2. Use: the engine.
pub fn sessions_in_force(
    plan: &Plan,
    fingerprint: &str,
    stored: &[SeasonSession],
    record: Option<&TmdbRecord>,
) -> Vec<SeasonSession> {
    let mut sessions = tv::release(stored, fingerprint);
    let show = plan.identity.tmdb.filter(|tmdb| tmdb.kind == TmdbKind::Tv);
    let Some(show) = show.filter(|_| plan.kind == Kind::Tv) else {
        return sessions;
    };
    let record = record.filter(|record| record.identity == show);
    for season in plan_seasons(plan) {
        let pairs = season_pairs(plan, season);
        if pairs.is_empty() {
            continue;
        }
        let count = record.and_then(|record| record.season(season)).and_then(|listed| listed.episode_count);
        let at = match sessions.iter().position(|session| session.show_id == show.id && session.season == season) {
            Some(at) => at,
            None => {
                sessions.push(SeasonSession::new(show.id, season, count));
                sessions.len() - 1
            }
        };
        let session = &mut sessions[at];
        if session.episode_count.is_none() {
            session.episode_count = count;
        }
        tv::assign(session, fingerprint, &pairs);
    }
    sessions.sort_by_key(|session| (session.show_id, session.season));
    sessions
}

/// The seasons of the plan's wanted episode titles, sorted and unique; empty for a film plan. Def: phase 4 pull
/// request 2. Use: the engine.
pub fn plan_seasons(plan: &Plan) -> Vec<u32> {
    if plan.kind != Kind::Tv {
        return Vec::new();
    }
    let mut seasons: Vec<u32> = plan
        .wanted_titles()
        .filter_map(|title| match &title.role {
            PlannedRole::Episode(episode) => episode.season,
            PlannedRole::Feature { .. } | PlannedRole::NotWanted | PlannedRole::Extra { .. } => None,
        })
        .collect();
    seasons.sort_unstable();
    seasons.dedup();
    seasons
}

/// Phase 4 design Z4-24 (T42-R18, sentence 3): the show and the episodes the plan's wanted titles name, as the
/// `episodes` key of `status` and `history` words them: `Stand-in Show (2011), season 1, episodes 1 to 4`. The episodes
/// are `episodes_text`'s; without a year the brackets go, and without the show's title the sentence starts at the
/// season. None where `episodes_text` is. Pure. Def: phase 4 pull request 2, Task 10. Use: `job_summary`.
pub fn episodes_sentence(plan: &Plan) -> Option<String> {
    let seasons = episodes_text(plan)?;
    Some(match (&plan.identity.title, plan.identity.year) {
        (Some(title), Some(year)) => format!("{title} ({year}), {seasons}"),
        (Some(title), None) => format!("{title}, {seasons}"),
        (None, _) => seasons,
    })
}

/// The episodes of `episodes_sentence`, without the show: `season 1, episodes 1 to 4`. Seasons are in order and joined
/// by `; `; season 0 reads `specials`. None for a film plan or when no wanted episode title that is not suggested has
/// both a season and a number (T42-E20). Pure. Def: phase 4b, Task 10. Use: `episodes_sentence`, the engine's `filed`
/// message.
pub fn episodes_text(plan: &Plan) -> Option<String> {
    let seasons: Vec<String> = plan_seasons(plan)
        .into_iter()
        .filter_map(|season| {
            let numbers: Vec<u32> = season_pairs(plan, season).into_iter().map(|(number, _)| number).collect();
            if numbers.is_empty() {
                return None;
            }
            let numbers = episode_numbers_text(&numbers);
            Some(if season == 0 { format!("specials, {numbers}") } else { format!("season {season}, {numbers}") })
        })
        .collect();
    (!seasons.is_empty()).then(|| seasons.join("; "))
}

/// Episode numbers in sentence 3's words: `episode 4`, `episodes 1 to 4`, `episodes 1 to 3 and 5`, `episodes 1, 3
/// and 5 to 6`. Sorted and unique first; numbers that follow each other read `<a> to <b>`. Pure. Def: phase 4 pull
/// request 2, Task 8, moved here by Task 10. Use: `episodes_sentence`, the review sheet's sentence 2, the engine's
/// sentence 13.
pub fn episode_numbers_text(numbers: &[u32]) -> String {
    let mut sorted = numbers.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for number in sorted {
        match runs.last_mut() {
            Some((_, last)) if last.checked_add(1) == Some(number) => *last = number,
            _ => runs.push((number, number)),
        }
    }
    let words: Vec<String> = runs
        .iter()
        .map(|&(first, last)| if first == last { first.to_string() } else { format!("{first} to {last}") })
        .collect();
    let joined = match words.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    match runs.as_slice() {
        [(first, last)] if first == last => format!("episode {joined}"),
        _ => format!("episodes {joined}"),
    }
}

/// The (episode number, scan title) pairs the plan's wanted titles give `season`, titles with no number left out.
/// A suggested title is left out too (T42-E20): its episode is a guess, so it is neither named nor assigned.
fn season_pairs(plan: &Plan, season: u32) -> Vec<(u32, u32)> {
    plan.wanted_titles()
        .filter(|title| !title.suggested)
        .filter_map(|title| match &title.role {
            PlannedRole::Episode(episode) if episode.season == Some(season) => Some((title.title, episode)),
            _ => None,
        })
        .flat_map(|(title, episode)| episode.episodes.iter().map(move |&number| (number, title)))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    use crate::lang::wanted_languages;
    use crate::lookup::tmdb::{TmdbIdentity, TmdbSeason};
    use crate::lookup::{Identity, IdentityStep, RuntimeFacts};
    use crate::plan::kind::KindSource;
    use crate::plan::tv::Episode;
    use crate::plan::{Mode, PlanEvidence, PlannedTitle};

    const SHOW: i64 = 900201;

    /// A plan of this kind and show with these (title, role) pairs in order, nothing else filled in.
    fn plan_of(kind: Kind, tmdb: Option<TmdbIdentity>, roles: Vec<(u32, PlannedRole)>) -> Plan {
        let titles = roles
            .into_iter()
            .enumerate()
            .map(|(order, (title, role))| PlannedTitle {
                key: format!("title-{order:02}"),
                title,
                role,
                seconds: None,
                size: None,
                source_file: None,
                suggested: false,
                remembered: false,
            })
            .collect();
        Plan {
            identity: Identity {
                step: IdentityStep::DiscdbOne,
                confidence: 0.95,
                tmdb,
                title: None,
                year: None,
                original_language: Some("en".to_string()),
                review: None,
                plausible: Vec::new(),
                runtime_check: None,
                lookup_pending: false,
                evidence: Vec::new(),
            },
            kind,
            kind_source: KindSource::Discdb,
            titles,
            mode: Mode::Direct,
            identity_confidence: 0.95,
            title_confidence: 0.98,
            reviews: Vec::new(),
            notes: Vec::new(),
            versions_left_out: Vec::new(),
            disc_number: None,
            wanted: wanted_languages(Some("en")),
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

    fn show() -> Option<TmdbIdentity> {
        Some(TmdbIdentity { kind: TmdbKind::Tv, id: SHOW })
    }

    fn episode(season: Option<u32>, numbers: &[u32]) -> PlannedRole {
        PlannedRole::Episode(Episode { season, episodes: numbers.to_vec(), name: None })
    }

    /// A TV plan of the show with these (title, season, episode numbers).
    fn tv_plan(titles: &[(u32, u32, &[u32])]) -> Plan {
        let roles = titles.iter().map(|&(title, season, numbers)| (title, episode(Some(season), numbers))).collect();
        plan_of(Kind::Tv, show(), roles)
    }

    /// The show's record, whose season 1 lists eight episodes.
    fn record() -> TmdbRecord {
        TmdbRecord {
            identity: TmdbIdentity { kind: TmdbKind::Tv, id: SHOW },
            title: "Example Show".to_string(),
            original_title: "Example Show".to_string(),
            year: Some(2001),
            original_language: Some("en".to_string()),
            runtime: None,
            imdb_id: None,
            tvdb_id: None,
            seasons: vec![
                TmdbSeason { season_number: 1, episode_count: Some(8), episodes: Vec::new() },
                TmdbSeason { season_number: 2, episode_count: Some(10), episodes: Vec::new() },
            ],
        }
    }

    fn first_disc() -> Plan {
        tv_plan(&[(1, 1, &[1]), (2, 1, &[2, 3]), (3, 1, &[4])])
    }

    fn numbers(session: &SeasonSession) -> Vec<u32> {
        session.assigned.iter().map(|entry| entry.episode).collect()
    }

    #[test]
    fn a_mapped_plans_episodes_are_assigned_to_the_session_of_their_season() {
        let sessions = sessions_in_force(&first_disc(), "disc-one", &[], Some(&record()));
        assert_eq!(sessions.len(), 1);
        let session = &sessions[0];
        assert_eq!(session.file_name(), "900201-s01.json");
        assert_eq!(session.discs, vec!["disc-one".to_string()]);
        assert_eq!(numbers(session), vec![1, 2, 3, 4]);
        let titles: Vec<u32> = session.assigned.iter().map(|entry| entry.title).collect();
        assert_eq!(titles, vec![1, 2, 2, 3]);
        assert_eq!(session.episode_count, Some(8));
        assert!(!session.closed);
    }

    #[test]
    fn a_second_disc_joins_the_stored_session_and_the_last_disc_closes_it() {
        let stored = sessions_in_force(&first_disc(), "disc-one", &[], Some(&record()));
        let second = tv_plan(&[(1, 1, &[5, 6]), (2, 1, &[7]), (3, 1, &[8])]);
        let sessions = sessions_in_force(&second, "disc-two", &stored, Some(&record()));
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].discs, vec!["disc-one".to_string(), "disc-two".to_string()]);
        assert_eq!(numbers(&sessions[0]), (1..=8).collect::<Vec<u32>>());
        assert!(sessions[0].closed);
    }

    #[test]
    fn a_plan_with_two_seasons_gives_two_sessions() {
        let plan = tv_plan(&[(1, 2, &[1]), (2, 1, &[8]), (3, 2, &[2])]);
        let sessions = sessions_in_force(&plan, "disc-one", &[], Some(&record()));
        let found: Vec<(u32, Vec<u32>, Option<u32>)> =
            sessions.iter().map(|session| (session.season, numbers(session), session.episode_count)).collect();
        assert_eq!(found, vec![(1, vec![8], Some(8)), (2, vec![1, 2], Some(10))]);
    }

    #[test]
    fn a_disc_planned_again_with_other_episodes_leaves_nothing_behind() {
        let earlier = tv_plan(&[(1, 1, &[1, 2]), (2, 1, &[3, 4])]);
        let stored = sessions_in_force(&earlier, "disc-one", &[], Some(&record()));
        assert_eq!(numbers(&stored[0]), vec![1, 2, 3, 4]);
        let again = tv_plan(&[(1, 1, &[1]), (2, 1, &[2]), (3, 1, &[3])]);
        let sessions = sessions_in_force(&again, "disc-one", &stored, Some(&record()));
        assert_eq!(sessions.len(), 1);
        assert_eq!(numbers(&sessions[0]), vec![1, 2, 3]);
        assert_eq!(sessions[0].discs, vec!["disc-one".to_string()]);
    }

    #[test]
    fn a_disc_moved_to_another_show_leaves_the_old_shows_session() {
        let stored = sessions_in_force(&first_disc(), "disc-one", &[], Some(&record()));
        let mut moved = first_disc();
        moved.identity.tmdb = Some(TmdbIdentity { kind: TmdbKind::Tv, id: 900202 });
        let sessions = sessions_in_force(&moved, "disc-one", &stored, None);
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].show_id, 900202);
        assert!(sessions.iter().all(|session| session.show_id != SHOW));
    }

    #[test]
    fn a_film_plan_only_releases() {
        let stored = sessions_in_force(&first_disc(), "disc-one", &[], Some(&record()));
        let film = plan_of(
            Kind::Movie,
            Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900301 }),
            vec![(1, PlannedRole::Feature { edition: None, theatrical: true })],
        );
        assert_eq!(sessions_in_force(&film, "disc-one", &stored, None), Vec::<SeasonSession>::new());
        let other = sessions_in_force(&film, "disc-two", &stored, None);
        assert_eq!(other, stored);
    }

    #[test]
    fn a_tv_plan_with_no_show_only_releases() {
        let stored = sessions_in_force(&first_disc(), "disc-one", &[], Some(&record()));
        let mut plan = first_disc();
        plan.identity.tmdb = None;
        assert_eq!(sessions_in_force(&plan, "disc-one", &stored, None), Vec::<SeasonSession>::new());
        assert_eq!(sessions_in_force(&plan, "disc-two", &stored, None), stored);
    }

    #[test]
    fn a_title_with_no_season_or_no_number_and_a_title_not_wanted_are_left_out() {
        let plan = plan_of(
            Kind::Tv,
            show(),
            vec![
                (1, episode(None, &[1])),
                (2, episode(Some(1), &[])),
                (3, PlannedRole::NotWanted),
                (4, PlannedRole::Feature { edition: None, theatrical: true }),
                (5, episode(Some(1), &[6])),
            ],
        );
        let sessions = sessions_in_force(&plan, "disc-one", &[], None);
        assert_eq!(sessions.len(), 1);
        assert_eq!(numbers(&sessions[0]), vec![6]);
        assert_eq!(sessions[0].assigned[0].title, 5);
    }

    #[test]
    fn a_new_session_has_no_count_without_the_shows_record() {
        assert_eq!(sessions_in_force(&first_disc(), "disc-one", &[], None)[0].episode_count, None);
        let mut other = record();
        other.identity.id = 900202;
        assert_eq!(sessions_in_force(&first_disc(), "disc-one", &[], Some(&other))[0].episode_count, None);
    }

    #[test]
    fn a_stored_session_with_no_count_takes_the_records_count() {
        let stored = sessions_in_force(&first_disc(), "disc-one", &[], None);
        assert_eq!(stored[0].episode_count, None);
        let second = tv_plan(&[(1, 1, &[5])]);
        let sessions = sessions_in_force(&second, "disc-two", &stored, Some(&record()));
        assert_eq!(sessions[0].episode_count, Some(8));
    }

    #[test]
    fn a_stored_count_is_kept() {
        let stored = sessions_in_force(&first_disc(), "disc-one", &[], Some(&record()));
        assert_eq!(stored[0].episode_count, Some(8));
        let mut changed = record();
        changed.seasons[0].episode_count = Some(12);
        let second = tv_plan(&[(1, 1, &[5])]);
        let sessions = sessions_in_force(&second, "disc-two", &stored, Some(&changed));
        assert_eq!(sessions[0].episode_count, Some(8));
    }

    #[test]
    fn plan_seasons_are_the_wanted_episodes_seasons_once_each() {
        let mut plan = tv_plan(&[(1, 3, &[1]), (2, 1, &[1]), (3, 3, &[2])]);
        plan.titles.push(PlannedTitle { role: PlannedRole::NotWanted, ..plan.titles[0].clone() });
        plan.titles.push(PlannedTitle { role: episode(None, &[9]), ..plan.titles[0].clone() });
        assert_eq!(plan_seasons(&plan), vec![1, 3]);
        let film = plan_of(Kind::Movie, None, vec![(1, PlannedRole::Feature { edition: None, theatrical: true })]);
        assert_eq!(plan_seasons(&film), Vec::<u32>::new());
    }

    /// A TV plan of the show, titled and dated as given, with these (season, numbers) per title.
    pub(crate) fn named(title: Option<&str>, year: Option<i32>, titles: &[(u32, &[u32])]) -> Plan {
        let numbered: Vec<(u32, u32, &[u32])> =
            titles.iter().enumerate().map(|(at, &(season, numbers))| (at as u32 + 1, season, numbers)).collect();
        let mut plan = tv_plan(&numbered);
        plan.identity.title = title.map(str::to_string);
        plan.identity.year = year;
        plan
    }

    fn sentence(titles: &[(u32, &[u32])]) -> Option<String> {
        episodes_sentence(&named(Some("Stand-in Show"), Some(2011), titles))
    }

    #[test]
    fn one_episode() {
        assert_eq!(sentence(&[(1, &[3])]).as_deref(), Some("Stand-in Show (2011), season 1, episode 3"));
    }

    #[test]
    fn a_run_of_episodes() {
        let found = sentence(&[(1, &[1]), (1, &[2, 3]), (1, &[4])]);
        assert_eq!(found.as_deref(), Some("Stand-in Show (2011), season 1, episodes 1 to 4"));
    }

    #[test]
    fn a_run_and_a_single_number() {
        let found = sentence(&[(1, &[1, 2, 3]), (1, &[5])]);
        assert_eq!(found.as_deref(), Some("Stand-in Show (2011), season 1, episodes 1 to 3 and 5"));
    }

    #[test]
    fn two_runs_and_a_single_number() {
        let found = sentence(&[(1, &[1]), (1, &[3]), (1, &[5, 6])]);
        assert_eq!(found.as_deref(), Some("Stand-in Show (2011), season 1, episodes 1, 3 and 5 to 6"));
    }

    #[test]
    fn a_two_episode_title_counts_both_numbers() {
        let found = sentence(&[(1, &[1, 2])]);
        assert_eq!(found.as_deref(), Some("Stand-in Show (2011), season 1, episodes 1 to 2"));
    }

    #[test]
    fn two_seasons_in_order() {
        let found = sentence(&[(2, &[1]), (1, &[21]), (1, &[22])]);
        assert_eq!(found.as_deref(), Some("Stand-in Show (2011), season 1, episodes 21 to 22; season 2, episode 1"));
        let plan = named(Some("Stand-in Show"), Some(2011), &[(2, &[1]), (1, &[21]), (1, &[22])]);
        assert_eq!(episodes_text(&plan).as_deref(), Some("season 1, episodes 21 to 22; season 2, episode 1"));
    }

    #[test]
    fn season_0_reads_specials() {
        assert_eq!(sentence(&[(0, &[2])]).as_deref(), Some("Stand-in Show (2011), specials, episode 2"));
    }

    #[test]
    fn no_year_and_no_title() {
        let titles: &[(u32, &[u32])] = &[(1, &[1, 2])];
        assert_eq!(
            episodes_sentence(&named(Some("Stand-in Show"), None, titles)).as_deref(),
            Some("Stand-in Show, season 1, episodes 1 to 2")
        );
        assert_eq!(
            episodes_sentence(&named(None, Some(2011), titles)).as_deref(),
            Some("season 1, episodes 1 to 2")
        );
        assert_eq!(episodes_sentence(&named(None, None, titles)).as_deref(), Some("season 1, episodes 1 to 2"));
    }

    #[test]
    fn a_film_plan_has_none() {
        let film = plan_of(
            Kind::Movie,
            Some(TmdbIdentity { kind: TmdbKind::Movie, id: 900301 }),
            vec![(1, PlannedRole::Feature { edition: None, theatrical: true })],
        );
        assert_eq!(episodes_sentence(&film), None);
        let no_numbers = plan_of(Kind::Tv, show(), vec![(1, episode(Some(1), &[])), (2, episode(None, &[4]))]);
        assert_eq!(episodes_sentence(&no_numbers), None);
    }

    /// The plan with its titles at these positions marked as suggested (T42-E20).
    fn with_suggested(mut plan: Plan, at: &[usize]) -> Plan {
        for &at in at {
            plan.titles[at].suggested = true;
        }
        plan
    }

    #[test]
    fn a_plan_whose_only_episodes_are_suggested_has_no_sentence_and_no_session() {
        let plan = with_suggested(named(Some("Stand-in Show"), Some(2011), &[(1, &[1]), (1, &[2])]), &[0, 1]);
        assert_eq!(episodes_sentence(&plan), None);
        assert_eq!(sessions_in_force(&plan, "disc-one", &[], Some(&record())), Vec::<SeasonSession>::new());
        assert_eq!(plan_seasons(&plan), vec![1]);
    }

    #[test]
    fn a_mapped_title_and_a_suggested_one_name_only_the_mapped_one() {
        let plan = with_suggested(named(Some("Stand-in Show"), Some(2011), &[(1, &[3]), (1, &[4])]), &[1]);
        assert_eq!(episodes_sentence(&plan).as_deref(), Some("Stand-in Show (2011), season 1, episode 3"));
        let sessions = sessions_in_force(&plan, "disc-one", &[], Some(&record()));
        assert_eq!(sessions.len(), 1);
        assert_eq!(numbers(&sessions[0]), vec![3]);
        assert_eq!(sessions[0].assigned[0].title, 1);
    }

    #[test]
    fn a_gap_in_numbers_is_worded_by_the_shared_function() {
        assert_eq!(episode_numbers_text(&[5, 1, 3, 1]), "episodes 1, 3 and 5");
        assert_eq!(episode_numbers_text(&[4]), "episode 4");
    }
}
