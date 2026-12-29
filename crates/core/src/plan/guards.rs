//! For the checks of phase 4b (spec 16.1, PU-1 and PU-2), which hold a disc in place of filing it: how two names
//! are compared, whose name a title has among TMDb's episodes, when a film runs far too short, and when an episode's
//! length is far off.

use crate::lookup::name::fold_name;
use crate::lookup::tmdb::TmdbEpisode;

/// A name's letters and digits only, lower-case: spec 8.1's folding (`fold_name`) with the spaces out too, so that
/// `Spider-Man` and `Spider Man` are one name. Empty when the name has neither.
pub fn letters_and_digits(text: &str) -> String {
    fold_name(text).replace(' ', "")
}

/// Whose name TheDiscDB gives a title, among TMDb's episodes of its season.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameVerdict {
    /// The name of the episode it is numbered as.
    Own,
    /// The name of these other episodes, one for each number.
    Another(Vec<u32>),
    /// No episode's name, or one that several others share.
    Nobody,
    /// TheDiscDB gives no name.
    Unknown,
}

/// The verdict on `name` for a title numbered `numbers`. Names are compared by their letters and digits
/// (`letters_and_digits`). A title of several episodes is read name by name when a slash parts it into as many names,
/// as TheDiscDB writes them; else its one name is any of its episodes' own, or nobody's.
pub fn name_verdict(name: Option<&str>, numbers: &[u32], listed: &[TmdbEpisode]) -> NameVerdict {
    let Some(name) = name.filter(|name| !letters_and_digits(name).is_empty()) else {
        return NameVerdict::Unknown;
    };
    let numbers_named = |name: &str| -> Vec<u32> {
        let wanted = letters_and_digits(name);
        let same = |episode: &&TmdbEpisode| {
            episode.name.as_deref().is_some_and(|name| letters_and_digits(name) == wanted)
        };
        listed.iter().filter(same).map(|episode| episode.episode_number).collect()
    };
    let whole = numbers_named(name);
    if whole.iter().any(|number| numbers.contains(number)) {
        return NameVerdict::Own;
    }
    let parts: Vec<&str> = if numbers.len() == 1 { vec![name] } else { name.split('/').collect() };
    if parts.len() != numbers.len() {
        return NameVerdict::Nobody;
    }
    let named: Vec<Vec<u32>> = parts.iter().map(|part| numbers_named(part)).collect();
    if named.iter().zip(numbers).all(|(named, number)| named.contains(number)) {
        return NameVerdict::Own;
    }
    let others: Option<Vec<u32>> = named
        .iter()
        .map(|named| match named.as_slice() {
            [one] if !numbers.contains(one) => Some(*one),
            _ => None,
        })
        .collect();
    others.map_or(NameVerdict::Nobody, NameVerdict::Another)
}

/// PU-1: a film every planned title of which runs under this share of TMDb's running time is held.
pub const FILM_SHARE_FLOOR_PERCENT: u32 = 75;

/// What holds a film for `film_too_short`: its longest title, or the longest version of it that an answer leaves out
/// (KP3-E35), and TMDb's running time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ShortFilm {
    pub seconds: u32,
    pub runtime_min: u32,
}

/// The longest of a film's `planned` titles when it runs under `floor` percent of TMDb's running time. None when it is
/// at the floor or over it, when a title has no length, when there is no title, or when TMDb gives no running time (0
/// counts as none).
pub fn short_film(planned: &[Option<u32>], runtime_min: Option<u32>, floor: u32) -> Option<ShortFilm> {
    let runtime_min = runtime_min.filter(|&minutes| minutes > 0)?;
    let seconds = planned.iter().copied().collect::<Option<Vec<u32>>>()?.into_iter().max()?;
    let under = u64::from(seconds) * 100 < u64::from(runtime_min) * 60 * u64::from(floor);
    under.then_some(ShortFilm { seconds, runtime_min })
}

/// PU-2: a listed episode whose length is further than this from TMDb's is held.
pub const EPISODE_LENGTH_BAND_PERCENT: u32 = 50;

/// A mapped episode title whose running time is far from its episodes' minutes at TMDb.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OffLength {
    pub season: u32,
    /// The title's numbers, ascending.
    pub episodes: Vec<u32>,
    pub seconds: u32,
    /// The sum of the episodes' minutes at TMDb.
    pub listed_min: u32,
}

/// None when the length is within `band` percent of the sum of the episodes' minutes (exactly on it counts as within),
/// or when the title's length or the minutes of any of its episodes are not known (0 counts as not known).
pub fn off_length(
    season: u32,
    episodes: &[u32],
    seconds: Option<u32>,
    listed: &[TmdbEpisode],
    band: u32,
) -> Option<OffLength> {
    let seconds = seconds.filter(|&seconds| seconds > 0)?;
    let minutes = |number: &u32| {
        let listed = listed.iter().find(|one| one.episode_number == *number)?;
        listed.runtime.filter(|&minutes| minutes > 0)
    };
    let listed_min = episodes.iter().map(minutes).sum::<Option<u32>>().filter(|&sum| sum > 0)?;
    let whole = u64::from(listed_min) * 60;
    if u64::from(seconds).abs_diff(whole) * 100 <= whole * u64::from(band) {
        return None;
    }
    let mut episodes = episodes.to_vec();
    episodes.sort_unstable();
    Some(OffLength { season, episodes, seconds, listed_min })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_digits_leave_out_spaces_and_punctuation() {
        assert_eq!(letters_and_digits("Spider-Man"), letters_and_digits("Spider Man"));
        assert_eq!(letters_and_digits("WALL\u{b7}E"), "walle");
        assert_eq!(letters_and_digits("???"), "");
    }

    #[test]
    fn a_film_is_short_only_under_the_floor() {
        let half = ShortFilm { seconds: 6360, runtime_min: 179 };
        assert_eq!(short_film(&[Some(6360)], Some(179), 75), Some(half));
        assert_eq!(short_film(&[Some(5400)], Some(120), 75), None, "exactly 75% is not under it");
        assert_eq!(short_film(&[Some(5399)], Some(120), 75), Some(ShortFilm { seconds: 5399, runtime_min: 120 }));
        assert_eq!(short_film(&[Some(2000), Some(7100)], Some(120), 75), None, "one title is long enough");
    }

    #[test]
    fn nothing_is_short_without_both_lengths() {
        assert_eq!(short_film(&[Some(60)], None, 75), None);
        assert_eq!(short_film(&[Some(60)], Some(0), 75), None);
        assert_eq!(short_film(&[Some(60), None], Some(120), 75), None);
        assert_eq!(short_film(&[], Some(120), 75), None);
    }

    /// Episodes 1, 2 and so on, each of the given minutes.
    fn lasting(minutes: &[Option<u32>]) -> Vec<TmdbEpisode> {
        minutes
            .iter()
            .zip(1..)
            .map(|(&runtime, episode_number)| TmdbEpisode { episode_number, name: None, runtime })
            .collect()
    }

    #[test]
    fn a_length_is_off_only_past_the_band() {
        let listed = lasting(&[Some(47), Some(47)]);
        let measured = |episodes: &[u32], minutes: u32| off_length(1, episodes, Some(minutes * 60), &listed, 50);
        let short = OffLength { season: 1, episodes: vec![1], seconds: 720, listed_min: 47 };
        assert_eq!(measured(&[1], 12), Some(short));
        assert_eq!(measured(&[1], 70), None, "149% is within");
        assert!(measured(&[1], 71).is_some(), "151% is off");
        // Two episodes are measured against the sum of their minutes, and their numbers are given ascending.
        assert_eq!(measured(&[1, 2], 94), None);
        assert_eq!(measured(&[1, 2], 47), None, "exactly half is within");
        let pair = OffLength { season: 1, episodes: vec![1, 2], seconds: 2760, listed_min: 94 };
        assert_eq!(measured(&[2, 1], 46), Some(pair));
        assert_eq!(off_length(1, &[1], Some(3600), &lasting(&[Some(40)]), 50), None, "exactly 150% is within");
    }

    #[test]
    fn a_length_that_is_not_known_is_never_off() {
        let listed = lasting(&[Some(47), None]);
        assert_eq!(off_length(1, &[1], None, &listed, 50), None);
        assert_eq!(off_length(1, &[1], Some(0), &listed, 50), None);
        assert_eq!(off_length(1, &[1, 2], Some(720), &listed, 50), None, "one of two has no minutes");
        assert_eq!(off_length(1, &[3], Some(720), &listed, 50), None, "not listed");
        assert_eq!(off_length(1, &[1], Some(720), &lasting(&[Some(0)]), 50), None);
        assert_eq!(off_length(1, &[], Some(720), &listed, 50), None);
    }

    /// A season as TMDb lists it, from (number, name).
    fn season(names: &[(u32, &str)]) -> Vec<TmdbEpisode> {
        names
            .iter()
            .map(|&(episode_number, name)| {
                TmdbEpisode { episode_number, name: Some(name.to_string()), runtime: Some(45) }
            })
            .collect()
    }

    #[test]
    fn a_name_is_the_listed_episodes_own_anothers_or_nobodys() {
        let listed = season(&[(1, "The Train Job"), (2, "Bushwhacked"), (3, "Our Mrs. Reynolds"), (11, "Serenity")]);
        assert_eq!(name_verdict(Some("The Train Job"), &[1], &listed), NameVerdict::Own);
        // Case, spaces and punctuation do not matter.
        assert_eq!(name_verdict(Some("OUR MRS REYNOLDS"), &[3], &listed), NameVerdict::Own);
        assert_eq!(name_verdict(Some("Serenity"), &[1], &listed), NameVerdict::Another(vec![11]));
        assert_eq!(name_verdict(Some("The Message"), &[2], &listed), NameVerdict::Nobody);
        assert_eq!(name_verdict(None, &[1], &listed), NameVerdict::Unknown);
        assert_eq!(name_verdict(Some("  "), &[1], &listed), NameVerdict::Unknown);
        // A number the season does not list is `episode_unlisted`'s, but the name can still be another's.
        assert_eq!(name_verdict(Some("Serenity"), &[14], &listed), NameVerdict::Another(vec![11]));
    }

    #[test]
    fn a_name_that_two_other_episodes_share_names_neither() {
        let listed = season(&[(1, "Pilot"), (2, "Twins"), (3, "Twins")]);
        assert_eq!(name_verdict(Some("Twins"), &[1], &listed), NameVerdict::Nobody);
        assert_eq!(name_verdict(Some("Twins"), &[2], &listed), NameVerdict::Own);
    }

    #[test]
    fn a_title_with_two_episodes_is_read_name_by_name() {
        let listed = season(&[(1, "One"), (2, "Two"), (3, "Three"), (4, "Four")]);
        assert_eq!(name_verdict(Some("One / Two"), &[1, 2], &listed), NameVerdict::Own);
        assert_eq!(name_verdict(Some("Three/Four"), &[1, 2], &listed), NameVerdict::Another(vec![3, 4]));
        // One name for the pair, and it is the first one's: the pair is not doubted.
        assert_eq!(name_verdict(Some("One"), &[1, 2], &listed), NameVerdict::Own);
        assert_eq!(name_verdict(Some("One / Four"), &[1, 2], &listed), NameVerdict::Nobody);
    }

    #[test]
    fn a_name_of_signs_alone_is_no_name_and_letters_of_any_script_are_compared() {
        let listed = season(&[(1, "一"), (2, "二"), (3, "???")]);
        assert_eq!(name_verdict(Some("!!!"), &[1], &listed), NameVerdict::Unknown);
        assert_eq!(name_verdict(Some("二"), &[1], &listed), NameVerdict::Another(vec![2]));
        assert_eq!(name_verdict(Some("一"), &[1], &listed), NameVerdict::Own);
    }
}
