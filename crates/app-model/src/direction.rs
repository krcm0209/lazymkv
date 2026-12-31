//! Lines that are read from the right to the left, as Hebrew and Arabic are. The app's toolkit begins every text at the
//! left, and it breaks one that is too long where its letters stand and not where they are read, so the end of such a
//! line would come above its beginning. The page puts the pieces of such a line one after the other from the right.

/// What stands between these two signs is read from the right as a whole: its full stop stands at the left of it, and a
/// name from left to right in it stays as it is. Neither is seen.
const FROM_THE_RIGHT: [char; 2] = ['\u{202B}', '\u{202C}'];

/// The pieces of `line` in the order that they are read, if its first letter is one that is read from the right; None
/// for any other line. A piece is a word. Words that are read from the left stay together, with the numbers after them.
pub fn pieces_from_the_right(line: &str) -> Option<Vec<String>> {
    line.chars().find_map(is_from_the_right).filter(|is| *is)?;
    let mut pieces: Vec<String> = Vec::new();
    // Where the piece is that a word from the left goes on with: the last one that ends with such a word.
    let mut open: Option<usize> = None;
    for word in line.split_whitespace() {
        let (first, last) = (word.chars().find_map(is_from_the_right), word.chars().rev().find_map(is_from_the_right));
        let goes_on = first.map_or_else(|| word.contains(|one: char| one.is_ascii_digit()), |is| !is);
        match open.filter(|_| goes_on) {
            Some(at) => {
                // With the signs that stand between the two.
                let before = pieces.split_off(at).join(" ");
                pieces.push(format!("{before} {word}"));
            }
            None => pieces.push(word.to_string()),
        }
        match last {
            Some(true) => open = None,
            Some(false) => open = Some(pieces.len() - 1),
            None => {}
        }
    }
    let [begins, ends] = FROM_THE_RIGHT;
    Some(pieces.into_iter().map(|piece| format!("{begins}{piece}{ends}")).collect())
}

/// Whether this letter is read from the right: a Hebrew, Arabic, Syriac, Thaana or N'Ko one. None for what is no
/// letter, such as a number or a full stop.
fn is_from_the_right(one: char) -> Option<bool> {
    let is = matches!(one, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}');
    one.is_alphabetic().then_some(is)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pieces without the two signs, which each of them has.
    fn pieces(line: &str) -> Option<Vec<String>> {
        let [begins, ends] = FROM_THE_RIGHT;
        let bare = |piece: String| {
            let bare = piece.strip_prefix(begins).and_then(|piece| piece.strip_suffix(ends));
            bare.expect("a piece has a direction").to_string()
        };
        Some(pieces_from_the_right(line)?.into_iter().map(bare).collect())
    }

    fn assert_pieces(line: &str, expected: &[&str]) {
        assert_eq!(pieces(line).unwrap_or_default(), expected, "{line}");
        assert_eq!(expected.join(" "), line, "nothing is lost");
    }

    #[test]
    fn a_line_from_the_right_goes_word_by_word() {
        assert_pieces("إلى أين أنت ذاهب", &["إلى", "أين", "أنت", "ذاهب"]);
        // What stands at a word stays there.
        assert_pieces("ولم يسألها أحد، عن السبب.", &["ولم", "يسألها", "أحد،", "عن", "السبب."]);
        assert_pieces("\"לאן אתה הולך?\"", &["\"לאן", "אתה", "הולך?\""]);
        // Neither a number nor a sign says how a line is read.
        assert_pieces("- 12 דקות - ו 5 שניות.", &["-", "12", "דקות", "-", "ו", "5", "שניות."]);
        assert_eq!(pieces_from_the_right("לא."), Some(vec!["\u{202B}לא.\u{202C}".to_string()]));
    }

    #[test]
    fn words_from_the_left_stay_together() {
        assert_pieces("קראתי את Seven Quiet Kettles פעמיים.", &["קראתי", "את", "Seven Quiet Kettles", "פעמיים."]);
        assert_pieces("ראית את \"Kettles - Part 2\"? לא!", &["ראית", "את", "\"Kettles - Part 2\"?", "לא!"]);
        // Also after one that begins in the other direction, and not a sign that comes after the last one.
        assert_pieces("זה ה-Kettle Club - סגור", &["זה", "ה-Kettle Club", "-", "סגור"]);
    }

    #[test]
    fn any_other_line_has_no_pieces() {
        for line in ["Put the kettle on.", "They call it שלום here.", "2 Kettles, שלום", "どこへ行くの？", "12 - 5", ""] {
            assert_eq!(pieces(line), None, "{line}");
        }
    }
}
