//! For the checks of phase 4b (spec 16.1, PU-1 and PU-2), which hold a disc in place of filing it: how two names
//! are compared, and when a film runs far too short.

use crate::lookup::name::fold_name;

/// A name's letters and digits only, lower-case: spec 8.1's folding (`fold_name`) with the spaces out too, so that
/// `Spider-Man` and `Spider Man` are one name. Empty when the name has neither.
pub fn letters_and_digits(text: &str) -> String {
    fold_name(text).replace(' ', "")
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
}
