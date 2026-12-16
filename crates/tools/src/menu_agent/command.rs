//! The agent's command line (agent mode step 5, Task 4): the user's command for each role, a list of the program and
//! its arguments with the placeholders `{brief}` and `{work}`, read from JSON, checked, and filled in with a role's
//! two paths. The program must be a full path, which lazymkv hands to the system as it is without looking it up, and
//! must not be a batch file, which the system would run through `cmd.exe` (SA-6, R8, R9).

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::menu_run::briefs::BriefRole;

/// The placeholder replaced by the full path of the role's brief (SA-6).
pub const BRIEF_MARK: &str = "{brief}";
/// The placeholder replaced by the full path of the role's work folder (SA-6).
pub const WORK_MARK: &str = "{work}";

/// A command with no item.
const EMPTY: &str = "the agent command is empty";
/// A command whose first item is empty.
const PROGRAM_EMPTY: &str = "the agent command's program is empty";
/// A command whose first item holds `{brief}` or `{work}`.
const PROGRAM_PLACEHOLDER: &str = "the agent command's program names a placeholder";
/// A command whose first item is not a full path (R8).
const PROGRAM_RELATIVE: &str = "the agent command's program is not a full path";
/// A command whose first item names a batch file, which the system would run through `cmd.exe` (R9).
const PROGRAM_BATCH: &str = "the agent command's program is a batch file";
/// A command none of whose arguments holds `{brief}`.
const NO_BRIEF: &str = "the agent command never names {brief}";
/// A path that is not UTF-8.
const NOT_TEXT: &str = "a path is not plain text";
/// JSON that is neither a list of strings nor an object of the three roles' lists.
const NOT_FORM: &str = "the agent command is not of its form";

/// The keys an object of commands may have.
const ROLE_KEYS: [&str; 3] = ["explorer", "checker", "reader"];

/// The user's agent command for each role: the explorer's always, the checker's and the reader's when given; a role
/// without its own takes the explorer's (SA-6, AD-4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentCommands {
    /// The explorer's command: the program, then its arguments.
    pub explorer: Vec<String>,
    /// The checker's own command, when given.
    pub checker: Option<Vec<String>>,
    /// The reader's own command, when given.
    pub reader: Option<Vec<String>>,
}

impl AgentCommands {
    /// A JSON list (one command for every role) or an object with `explorer` and, when wanted, `checker`, `reader`.
    /// Anything else, an unknown key or a value that is not a list of strings, is `the agent command is not of its
    /// form`. The commands themselves are checked by `check` (SA-6).
    pub fn from_json(bytes: &[u8]) -> Result<AgentCommands, String> {
        let value: Value = serde_json::from_slice(bytes).map_err(|_| NOT_FORM.to_string())?;
        match &value {
            Value::Array(_) => Ok(AgentCommands { explorer: strings(&value)?, checker: None, reader: None }),
            Value::Object(map) => {
                if map.keys().any(|key| !ROLE_KEYS.contains(&key.as_str())) {
                    return Err(NOT_FORM.to_string());
                }
                let explorer = strings(map.get("explorer").ok_or_else(|| NOT_FORM.to_string())?)?;
                let checker = map.get("checker").map(strings).transpose()?;
                let reader = map.get("reader").map(strings).transpose()?;
                Ok(AgentCommands { explorer, checker, reader })
            }
            _ => Err(NOT_FORM.to_string()),
        }
    }

    /// The command `role` is started with: its own, or the explorer's when it has none (SA-6).
    pub fn of(&self, role: BriefRole) -> &[String] {
        let own = match role {
            BriefRole::Explorer => None,
            BriefRole::Checker => self.checker.as_deref(),
            BriefRole::Reader => self.reader.as_deref(),
        };
        own.unwrap_or(&self.explorer)
    }

    /// `fill`'s refusals, for every role's command, before anything is made (SA-6).
    pub fn check(&self) -> Result<(), String> {
        let work = Path::new("work");
        let brief = work.join("BRIEF.md");
        for role in [BriefRole::Explorer, BriefRole::Checker, BriefRole::Reader] {
            fill(self.of(role), &brief, work)?;
        }
        Ok(())
    }
}

/// The strings of a JSON list; anything else is `the agent command is not of its form`.
fn strings(value: &Value) -> Result<Vec<String>, String> {
    let items = value.as_array().ok_or_else(|| NOT_FORM.to_string())?;
    items.iter().map(|item| item.as_str().map(str::to_string).ok_or_else(|| NOT_FORM.to_string())).collect()
}

/// The program and the arguments of `template` for a role whose brief is `brief` and whose work folder is `work`: the
/// first item is the program, a full path returned as it is (lazymkv does not look it up: the system is handed the
/// full path); in every other item each `{brief}` and `{work}` is replaced, in one pass, by the path as it is spelled,
/// and any other text in braces is left alone. Refused, with a fixed sentence: an empty command, an empty program, a
/// program that holds a placeholder, a program that is not a full path (R8), a program whose name ends in `.bat` or
/// `.cmd`, letters folded (R9), a command that never names `{brief}` (`{work}` may be left out) and a path that is not
/// UTF-8 (SA-6).
pub fn fill(template: &[String], brief: &Path, work: &Path) -> Result<(PathBuf, Vec<String>), String> {
    let (program, rest) = template.split_first().ok_or_else(|| EMPTY.to_string())?;
    if program.is_empty() {
        return Err(PROGRAM_EMPTY.to_string());
    }
    if program.contains(BRIEF_MARK) || program.contains(WORK_MARK) {
        return Err(PROGRAM_PLACEHOLDER.to_string());
    }
    if !Path::new(program).is_absolute() {
        return Err(PROGRAM_RELATIVE.to_string());
    }
    if batch_file(program) {
        return Err(PROGRAM_BATCH.to_string());
    }
    if !rest.iter().any(|item| item.contains(BRIEF_MARK)) {
        return Err(NO_BRIEF.to_string());
    }
    let brief = brief.to_str().ok_or_else(|| NOT_TEXT.to_string())?;
    let work = work.to_str().ok_or_else(|| NOT_TEXT.to_string())?;
    let args = rest.iter().map(|item| put(item, brief, work)).collect();
    Ok((PathBuf::from(program), args))
}

/// True when `program`'s name ends in `.bat` or `.cmd`, letters folded, also with dots or spaces after it, which
/// Windows drops from a name (R9).
fn batch_file(program: &str) -> bool {
    let name = program.trim_end_matches(['.', ' ']).to_ascii_lowercase();
    name.ends_with(".bat") || name.ends_with(".cmd")
}

/// `item` with each `{brief}` replaced by `brief` and each `{work}` by `work`, in one pass from the start, so that a
/// placeholder inside a path is not replaced again.
fn put(item: &str, brief: &str, work: &str) -> String {
    let mut filled = String::with_capacity(item.len());
    let mut rest = item;
    while let Some(at) = rest.find('{') {
        filled.push_str(&rest[..at]);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix(BRIEF_MARK) {
            filled.push_str(brief);
            rest = after;
        } else if let Some(after) = rest.strip_prefix(WORK_MARK) {
            filled.push_str(work);
            rest = after;
        } else {
            filled.push('{');
            rest = &rest[1..];
        }
    }
    filled.push_str(rest);
    filled
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    /// A made-up program `name` as a full path on this system.
    fn full(name: &str) -> String {
        if cfg!(windows) {
            format!("C:\\agents\\{name}")
        } else {
            format!("/agents/{name}")
        }
    }

    /// `items` with the first a full path made by `full`.
    fn command(items: &[&str]) -> Vec<String> {
        let mut command = list(items);
        command[0] = full(items[0]);
        command
    }

    /// The JSON text of `value`.
    fn text(value: serde_json::Value) -> Vec<u8> {
        value.to_string().into_bytes()
    }

    #[test]
    fn fill_puts_the_two_paths_wherever_they_stand() {
        let template = command(&["agent", "-p", "Read {brief} first. Folder: {work}.", "--dir={work}", "{other}"]);
        let (program, args) = fill(&template, Path::new("/r u n/work/BRIEF.md"), Path::new("/r u n/work")).unwrap();
        assert_eq!(program, Path::new(&full("agent")));
        assert_eq!(
            args,
            ["-p", "Read /r u n/work/BRIEF.md first. Folder: /r u n/work.", "--dir=/r u n/work", "{other}"]
        );
        // One pass: a placeholder spelled inside a path is not replaced again, and braces around a mark stay.
        let template = command(&["a", "{{brief}}", "{work}{brief}"]);
        let (_, args) = fill(&template, Path::new("/x/{work}"), Path::new("/w")).unwrap();
        assert_eq!(args, ["{/x/{work}}", "/w/x/{work}"]);
    }

    #[test]
    fn a_command_without_the_brief_is_refused() {
        let template = command(&["agent", "-p", "{work}", "{Brief}", "{ brief}"]);
        let refused = fill(&template, Path::new("/b"), Path::new("/w"));
        assert_eq!(refused, Err("the agent command never names {brief}".to_string()));
        assert_eq!(fill(&command(&["agent"]), Path::new("/b"), Path::new("/w")).unwrap_err(), NO_BRIEF);
    }

    #[test]
    fn an_empty_command_and_an_empty_program_are_refused() {
        let (brief, work) = (Path::new("/b"), Path::new("/w"));
        assert_eq!(fill(&[], brief, work), Err("the agent command is empty".to_string()));
        assert_eq!(fill(&list(&["", "{brief}"]), brief, work), Err("the agent command's program is empty".to_string()));
    }

    #[test]
    fn a_placeholder_in_the_program_is_refused() {
        let (brief, work) = (Path::new("/b"), Path::new("/w"));
        for program in ["{brief}", "{work}/agent", "agent-{work}"] {
            let refused = fill(&list(&[program, "{brief}"]), brief, work);
            assert_eq!(refused, Err("the agent command's program names a placeholder".to_string()), "{program}");
        }
        // Other text in braces in the program is the program's own.
        let (program, _) = fill(&command(&["{x}-agent", "{brief}"]), brief, work).unwrap();
        assert_eq!(program, Path::new(&full("{x}-agent")));
    }

    #[test]
    fn a_program_that_is_not_a_full_path_is_refused() {
        let (brief, work) = (Path::new("/b"), Path::new("/w"));
        let other_system = if cfg!(windows) { "/agents/agent" } else { "C:\\agents\\agent" };
        for program in ["agent", "bin/agent", "./agent", "../agent", other_system] {
            let refused = fill(&list(&[program, "{brief}"]), brief, work);
            assert_eq!(refused, Err("the agent command's program is not a full path".to_string()), "{program}");
        }
        // It comes after the placeholder's refusal and before the brief's.
        assert_eq!(fill(&list(&["{work}/agent", "{brief}"]), brief, work), Err(PROGRAM_PLACEHOLDER.to_string()));
        assert_eq!(fill(&list(&["agent"]), brief, work), Err(PROGRAM_RELATIVE.to_string()));
        // `check` refuses it too.
        let commands = AgentCommands::from_json(&text(serde_json::json!(["agent", "{brief}"]))).unwrap();
        assert_eq!(commands.check(), Err(PROGRAM_RELATIVE.to_string()));
    }

    #[test]
    fn a_batch_file_is_refused_on_every_system() {
        let (brief, work) = (Path::new("/b"), Path::new("/w"));
        for name in ["agent.bat", "agent.cmd", "AGENT.BAT", "agent.Cmd", "agent.bat.", "agent.cmd ", "a.x.bat"] {
            let refused = fill(&command(&[name, "{brief}"]), brief, work);
            assert_eq!(refused, Err("the agent command's program is a batch file".to_string()), "{name}");
        }
        for name in ["agent.exe", "agent.bat.exe", "agent-cmd", "agentbat", "agent.sh"] {
            assert!(fill(&command(&[name, "{brief}"]), brief, work).is_ok(), "{name}");
        }
        // It comes before the brief's refusal.
        assert_eq!(fill(&command(&["agent.cmd"]), brief, work), Err(PROGRAM_BATCH.to_string()));
    }

    #[test]
    fn the_work_folder_may_be_left_out() {
        let template = command(&["agent", "--brief", "{brief}"]);
        let (program, args) = fill(&template, Path::new("/w/B.md"), Path::new("/w")).unwrap();
        assert_eq!((program, args), (PathBuf::from(full("agent")), list(&["--brief", "/w/B.md"])));
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_is_refused() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let odd = Path::new(OsStr::from_bytes(b"/w/\xff"));
        let template = command(&["agent", "{brief}"]);
        assert_eq!(fill(&template, odd, Path::new("/w")), Err("a path is not plain text".to_string()));
        assert_eq!(fill(&template, Path::new("/w/B.md"), odd), Err("a path is not plain text".to_string()));
    }

    #[test]
    fn one_list_serves_every_role_and_an_object_names_them() {
        let agent = command(&["agent", "-p", "{brief}"]);
        let one = AgentCommands::from_json(&text(serde_json::json!(agent))).unwrap();
        assert_eq!(one, AgentCommands { explorer: agent.clone(), checker: None, reader: None });
        for role in [BriefRole::Explorer, BriefRole::Checker, BriefRole::Reader] {
            assert_eq!(one.of(role), agent);
        }
        assert_eq!(one.check(), Ok(()));

        let (e, c, r) = (command(&["e", "{brief}"]), command(&["c", "{brief}"]), command(&["r", "{brief}", "{work}"]));
        let named =
            AgentCommands::from_json(&text(serde_json::json!({"explorer": e, "checker": c, "reader": r}))).unwrap();
        assert_eq!(named.of(BriefRole::Explorer), e);
        assert_eq!(named.of(BriefRole::Checker), c);
        assert_eq!(named.of(BriefRole::Reader), r);
        assert_eq!(named.check(), Ok(()));

        // Not of the form: no explorer, an unknown key, a value that is not a list of strings, not JSON, not a list.
        for text in [
            r#"{"checker": ["c", "{brief}"]}"#,
            r#"{"explorer": ["e", "{brief}"], "writer": ["w", "{brief}"]}"#,
            r#"{"explorer": ["e", "{brief}"], "reader": null}"#,
            r#"{"explorer": "e {brief}"}"#,
            r#"["e", 1]"#,
            r#"[["e"]]"#,
            r#""e {brief}""#,
            "not json",
            "",
        ] {
            let refused = AgentCommands::from_json(text.as_bytes());
            assert_eq!(refused, Err("the agent command is not of its form".to_string()), "{text}");
        }

        // The form is kept apart from the check: an empty list is of the form, and `check` refuses it.
        let empty = AgentCommands::from_json(b"[]").unwrap();
        assert_eq!(empty.check(), Err(EMPTY.to_string()));
        // `check` looks at every role's own command.
        let bad_reader = text(serde_json::json!({"explorer": e, "reader": command(&["r"])}));
        assert_eq!(AgentCommands::from_json(&bad_reader).unwrap().check(), Err(NO_BRIEF.to_string()));
        let bad_checker = text(serde_json::json!({"explorer": e, "checker": ["{work}", "{brief}"]}));
        assert_eq!(AgentCommands::from_json(&bad_checker).unwrap().check(), Err(PROGRAM_PLACEHOLDER.to_string()));
    }

    #[test]
    fn a_role_without_its_own_command_takes_the_explorers() {
        let (e, r) = (command(&["e", "{brief}"]), command(&["r", "{brief}"]));
        let commands = AgentCommands::from_json(&text(serde_json::json!({"explorer": e, "reader": r}))).unwrap();
        assert_eq!(commands.checker, None);
        assert_eq!(commands.of(BriefRole::Checker), e);
        assert_eq!(commands.of(BriefRole::Reader), r);
        let only = AgentCommands::from_json(&text(serde_json::json!({"explorer": e}))).unwrap();
        assert_eq!((only.checker.as_ref(), only.reader.as_ref()), (None, None));
        assert_eq!(only.of(BriefRole::Reader), only.of(BriefRole::Explorer));
    }
}
