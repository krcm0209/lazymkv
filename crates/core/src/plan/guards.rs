//! For the checks of phase 4b (spec 16.1, PU-1 and PU-2), which hold a disc in place of filing it: how two names
//! are compared.

use crate::lookup::name::fold_name;

/// A name's letters and digits only, lower-case: spec 8.1's folding (`fold_name`) with the spaces out too, so that
/// `Spider-Man` and `Spider Man` are one name. Empty when the name has neither.
pub fn letters_and_digits(text: &str) -> String {
    fold_name(text).replace(' ', "")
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
}
