//! The report as text (PU-11). The first line is `lazymkv report v1 (full)` or `lazymkv report v1 (small)`, the
//! introduction follows, each `===== NAME =====` line starts a section, and the last line is `===== end =====`. A
//! content line that could be taken for one of these gets a `\` in front.

use super::{Form, Report, Section};

/// The first line of a report in the full form.
const FULL: &str = "lazymkv report v1 (full)";
/// The first line of a report in the small form.
const SMALL: &str = "lazymkv report v1 (small)";
/// The last line of a report.
const END: &str = "===== end =====";
/// How a line that starts a section, or ends the report, begins.
const OPEN: &str = "===== ";
/// How a line that starts a section, or ends the report, ends.
const CLOSE: &str = " =====";

/// The report as the text of its file, with `\n` line ends (PU-11). A text or introduction that does not end in `\n`
/// gets one, so it reads back with it. A carriage return just before a line end is not kept by `read`. The section
/// names are not checked here: `read` refuses a name that is not as `Section::name` says.
pub fn write(report: &Report) -> String {
    let mut out = String::new();
    out.push_str(match report.form {
        Form::Full => FULL,
        Form::Small => SMALL,
    });
    out.push('\n');
    push_content(&mut out, &report.intro);
    for section in &report.sections {
        out.push_str(OPEN);
        out.push_str(&section.name);
        out.push_str(CLOSE);
        out.push('\n');
        push_content(&mut out, &section.text);
    }
    out.push_str(END);
    out.push('\n');
    out
}

/// The report that a file's text holds (PU-11). `\r\n` line ends, a byte order mark and empty lines after the last
/// line are accepted. The error is a short sentence for a person.
pub fn read(text: &str) -> Result<Report, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines: Vec<&str> = text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line)).collect();
    let form = match lines[0] {
        FULL => Form::Full,
        SMALL => Form::Small,
        first if first.starts_with("lazymkv report ") => {
            return Err("This report has a version or form that this lazymkv cannot read.".to_string());
        }
        _ => return Err("This file is not a lazymkv report.".to_string()),
    };
    while lines.last() == Some(&"") {
        lines.pop();
    }
    if lines.last() != Some(&END) {
        return Err(format!("The report is cut short: its last line is not `{END}`."));
    }

    let mut intro = String::new();
    let mut sections: Vec<Section> = Vec::new();
    for line in &lines[1..lines.len() - 1] {
        if line.starts_with("=====") {
            let name = line.strip_prefix(OPEN).and_then(|rest| rest.strip_suffix(CLOSE));
            let Some(name) = name.filter(|name| plain_name(name)) else {
                return Err(format!("The report has a section line that cannot be read: `{line}`."));
            };
            if sections.iter().any(|section| section.name == name) {
                return Err(format!("The report has the section `{name}` twice."));
            }
            sections.push(Section { name: name.to_string(), text: String::new() });
        } else {
            let content = sections.last_mut().map_or(&mut intro, |section| &mut section.text);
            let escaped = line.starts_with('\\') && needs_escape(line);
            content.push_str(if escaped { &line[1..] } else { line });
            content.push('\n');
        }
    }
    Ok(Report { form, intro, sections })
}

/// Whether `name` can name a section: one or more parts of `A-Z a-z 0-9 . _ -` joined by `/`, no part `.` or `..`,
/// and not `end`, which the last line of a report uses (PU-11).
pub(crate) fn plain_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    name != "end" && name.split('/').all(|part| !matches!(part, "" | "." | "..") && part.chars().all(plain))
}

/// Whether a line gets a `\` in front when written: it starts with `=====`, or with one or more `\` and then `=`. The
/// same lines, once escaped, are the ones that lose a `\` when read, so every line reads back as it was.
fn needs_escape(line: &str) -> bool {
    let bare = line.trim_start_matches('\\');
    line.starts_with("=====") || (bare.len() < line.len() && bare.starts_with('='))
}

/// Adds the lines of an introduction or a section's text, each escaped where needed and ended by `\n`.
fn push_content(out: &mut String, content: &str) {
    for line in content.split_inclusive('\n') {
        if needs_escape(line) {
            out.push('\\');
        }
        out.push_str(line);
    }
    if !content.is_empty() && !content.ends_with('\n') {
        out.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(name: &str, text: &str) -> Section {
        Section { name: name.to_string(), text: text.to_string() }
    }

    fn sample() -> Report {
        Report {
            form: Form::Full,
            intro: "Read this before you send it.\n\n===== not a section =====\n\\=y\n".to_string(),
            sections: vec![
                section("engine/state.json", ""),
                section("scan.txt", "===== scan.txt =====\n\\=x\n\n===== end =====\n"),
            ],
        }
    }

    fn file(body: &str) -> String {
        format!("{FULL}\n{body}{END}\n")
    }

    #[test]
    fn a_report_reads_back_as_written() {
        let report = sample();
        assert_eq!(read(&write(&report)), Ok(report));
        let small = Report { form: Form::Small, intro: String::new(), sections: Vec::new() };
        assert_eq!(write(&small), "lazymkv report v1 (small)\n===== end =====\n");
        assert_eq!(read(&write(&small)), Ok(small));
    }

    #[test]
    fn lines_that_look_like_the_format_or_like_an_escape_read_back_as_written() {
        let text = "=====\n\\=====\n\\\\=====\n=x\n\\=x\n\\\\=x\n\\\\\\=x\n\\x\n\\\n\n";
        let report = Report { form: Form::Full, intro: text.to_string(), sections: vec![section("a", text)] };
        assert_eq!(read(&write(&report)), Ok(report));
    }

    #[test]
    fn a_line_gets_one_backslash_only_when_it_needs_it() {
        let report = Report { form: Form::Full, intro: "===== a\n\\=b\n=c\n\\d\n".to_string(), sections: Vec::new() };
        assert_eq!(write(&report), file("\\===== a\n\\\\=b\n=c\n\\d\n"));
    }

    #[test]
    fn a_text_without_a_last_line_end_gets_one() {
        let report = Report { form: Form::Full, intro: "a".to_string(), sections: vec![section("b", "c\nd")] };
        let back = read(&write(&report)).unwrap();
        assert_eq!(back.intro, "a\n");
        assert_eq!(back.sections, vec![section("b", "c\nd\n")]);
    }

    #[test]
    fn windows_line_ends_and_a_byte_order_mark_change_nothing() {
        let report = sample();
        let windows = format!("\u{feff}{}", write(&report).replace('\n', "\r\n"));
        assert_eq!(read(&windows), Ok(report));
    }

    #[test]
    fn a_missing_last_line_end_or_added_empty_lines_change_nothing() {
        let report = sample();
        let written = write(&report);
        assert_eq!(read(written.trim_end()), Ok(report.clone()));
        assert_eq!(read(&format!("{written}\n\r\n")), Ok(report));
    }

    #[test]
    fn a_section_deleted_by_hand_leaves_a_readable_report() {
        let mut report = sample();
        let written = write(&report);
        let start = written.find("\n===== engine/state.json").unwrap();
        let end = written.find("\n===== scan.txt").unwrap();
        let cut = format!("{}{}", &written[..start], &written[end..]);
        report.sections.remove(0);
        assert_eq!(read(&cut), Ok(report));
    }

    #[test]
    fn a_missing_end_line_is_an_error_that_says_the_file_is_cut_short() {
        let written = write(&sample());
        let without_end = written.strip_suffix("===== end =====\n").unwrap();
        for cut in [without_end.to_string(), format!("{without_end}===== sca"), FULL.to_string()] {
            let error = read(&cut).unwrap_err();
            assert!(error.contains("cut short"), "{error}");
        }
    }

    #[test]
    fn another_version_or_another_file_is_refused() {
        let other = read("lazymkv report v2 (full)\n===== end =====\n").unwrap_err();
        assert!(other.contains("cannot read"), "{other}");
        for text in ["hello", "", "===== end =====\n"] {
            let error = read(text).unwrap_err();
            assert!(error.contains("not a lazymkv report"), "{error}");
        }
    }

    #[test]
    fn a_section_name_is_a_plain_relative_name() {
        for name in ["scan.txt", "engine/state.json", "0/subs/A-b_c.1", "..."] {
            assert!(plain_name(name), "{name}");
            assert!(read(&file(&format!("===== {name} =====\n"))).is_ok(), "{name}");
        }
        for name in ["../x", "a/../x", "./x", "/x", "x/", "C:x", "a\\b", "a//b", "a b", "é", "", "end"] {
            assert!(!plain_name(name), "{name}");
        }
        for name in ["../x", "/x", "C:x", "a\\b", "a//b", ""] {
            assert!(read(&file(&format!("===== {name} =====\n"))).is_err(), "{name}");
        }
    }

    #[test]
    fn a_name_given_twice_is_refused() {
        let error = read(&file("===== a =====\n===== b =====\n===== a =====\n")).unwrap_err();
        assert!(error.contains("twice"), "{error}");
    }

    #[test]
    fn an_unescaped_line_of_equals_signs_that_names_no_section_is_refused() {
        for line in ["=====", "===== a", "===== end =====", "===== ====="] {
            assert!(read(&file(&format!("{line}\n"))).is_err(), "{line}");
        }
    }
}
