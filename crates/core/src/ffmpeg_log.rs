//! The lines that FFmpeg's programs write to standard error: their parts and their level marks. The drivers judge a run
//! by them, and the problem report passes them by their form.

/// The level marks of FFmpeg's programs, all that `-loglevel` knows.
const LEVELS: [&str; 9] = ["quiet", "panic", "fatal", "error", "warning", "info", "verbose", "debug", "trace"];

/// A line that a program of FFmpeg's wrote to standard error, as its level mark and the text behind it:
/// `[in#0/matroska,webm @ 0x77] [error] Read error` is `error` and `Read error`. The parts that wrote the line come
/// first, each with its address, which has no `0x` on Windows. Only a mark right behind them is one, so a mark within
/// a track's name is text. A program run without `level+` marks no line: None, and the text behind the parts.
/// Def: FM-3. Use: FM-3, FM-4, FM-5, FM-7, FM-15.
pub fn mark_and_text(line: &str) -> (Option<&str>, &str) {
    let mut text = line;
    while let Some((bracket, rest)) = text.strip_prefix('[').and_then(|text| text.split_once("] ")) {
        if LEVELS.contains(&bracket) {
            return (Some(bracket), rest);
        }
        if !bracket.contains(" @ ") {
            break;
        }
        text = rest;
    }
    (None, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_split_into_its_mark_and_its_text() {
        for (line, mark, text) in [
            ("[info]   Metadata:", Some("info"), "  Metadata:"),
            ("[in#0/matroska,webm @ 0x7715014000] [error] Read error", Some("error"), "Read error"),
            ("[in#0/matroska,webm @ 0000020c3f0a5b40] [warning] odd", Some("warning"), "odd"),
            ("[vist#0:0/h264 @ 0x7715014000] [dec:h264 @ 0x7715014a00] [fatal] odd", Some("fatal"), "odd"),
            ("[info]     title           : [error] odd", Some("info"), "    title           : [error] odd"),
            ("[verbose] [error] odd", Some("verbose"), "[error] odd"),
            // Without `level+` no line has a mark; what stands in the text is not one.
            ("[matroska,webm @ 0x77c3038000] Read error", None, "Read error"),
            ("Read error", None, "Read error"),
            ("odd [error] odd", None, "odd [error] odd"),
            ("[made up] [error] odd", None, "[made up] [error] odd"),
            ("[verbose] ", Some("verbose"), ""),
            ("[", None, "["),
            ("", None, ""),
        ] {
            assert_eq!(mark_and_text(line), (mark, text), "{line}");
        }
    }
}
