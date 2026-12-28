//! One role of the agent (agent mode step 5, Task 6): `run_role` binds a role on a made-up runtime whose launcher is
//! the stand-in, starts a copy of the stand-in agent `fake-agent` with a made-up plan, and gives the role's accepted
//! answer or why it is void. The bound program is `fake-menu-command`, the real `lazymkv-menu` built under another
//! name. Every plan, script, label and answer here is made up.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use common::menu::{profile, runtime, MenuRoot, MENU_SCRIPT};
use lazymkv_core::menu::answer::ANSWER_FORM;
use lazymkv_platform::native_guard;
use lazymkv_tools::menu_agent::role::{run_role, Bound, RoleEnd, RolePlan, RoleReport};
use lazymkv_tools::menu_build::CheckEntry;
use lazymkv_tools::menu_run::briefs::BriefRole;
use lazymkv_tools::menu_run::command::{read_state, Binding, STATE_FILE};
use lazymkv_tools::menu_run::launch::Stopped;
use serde_json::{json, Value};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

/// A made-up runtime, a copy of `fake-agent` in its scratch folder, and the role's folder `scratch/NAME`, made.
struct Setup {
    m: MenuRoot,
    agent: PathBuf,
    dir: PathBuf,
}

fn setup(tag: &str, dir_name: &str) -> Setup {
    let m = runtime(tag, "last-line");
    let agent = m.scratch.0.join(format!("fake-agent{EXE}"));
    common::copy_settled(env!("CARGO_BIN_EXE_fake-agent"), &agent);
    let dir = m.scratch.0.join(dir_name);
    fs::create_dir_all(&dir).unwrap();
    Setup { m, agent, dir }
}

impl Setup {
    /// The command `fake-agent PLAN {brief} {work}`, with `plan` written beside the agent.
    fn command(&self, plan: &Value) -> Vec<String> {
        let plan_file = self.m.scratch.0.join("plan.json");
        fs::write(&plan_file, plan.to_string()).unwrap();
        let path = |path: &Path| path.to_str().unwrap().to_string();
        vec![path(&self.agent), path(&plan_file), "{brief}".to_string(), "{work}".to_string()]
    }

    /// A binding of the role's folder `folder` of the job `job`, with sessions of 60 s.
    fn binding(&self, folder: &str) -> Binding {
        Binding {
            runtime: self.m.runtime_file.clone(),
            disc: "d01".to_string(),
            job: "job".to_string(),
            folder: folder.to_string(),
            work: self.dir.join("work"),
            profile: profile(),
            maxsec: 60,
            places: None,
        }
    }

    /// The bind of an explorer of `limit` sessions, as `explorer-1`.
    fn explorer(&self, limit: u32) -> Bound<'static> {
        let program: &'static Path = Path::new(env!("CARGO_BIN_EXE_fake-menu-command"));
        Bound { program, binding: self.binding("explorer-1"), limit, map: None, entries: &[] }
    }

    /// Runs the role with `plan` and a time stop of `cap`.
    fn run(&self, role: BriefRole, plan: &Value, cap: Duration, bound: Option<Bound>) -> RoleReport {
        self.run_with(role, plan, cap, bound, &[])
    }

    /// `run` with the variables `env` handed on.
    fn run_with(
        &self,
        role: BriefRole,
        plan: &Value,
        cap: Duration,
        bound: Option<Bound>,
        env: &[(String, String)],
    ) -> RoleReport {
        let command = self.command(plan);
        let plan = RolePlan { role, dir: &self.dir, command: &command, cap, bound, env };
        run_role(&self.m.rt, &*native_guard(), &|| false, &plan).unwrap()
    }

    /// Runs an explorer of `limit` sessions with `plan` and a time stop of 60 s.
    fn run_explorer(&self, plan: &Value, limit: u32) -> RoleReport {
        self.run(BriefRole::Explorer, plan, Duration::from_secs(60), Some(self.explorer(limit)))
    }

    fn output(&self) -> String {
        fs::read_to_string(self.dir.join("output.txt")).unwrap()
    }

    /// `one_session` with the file `job/PATH` under the sessions written as well, before the session. The bind
    /// refuses a role's session folder that exists already, so the agent's plan makes it, by its full path.
    fn one_session_and(&self, path: &str, content: &str) -> Value {
        let mut plan = one_session();
        let full = self.m.session_dir(&format!("job/{path}"));
        plan["files"][full.to_str().unwrap()] = json!(content);
        plan
    }
}

fn explorer_answer() -> Value {
    json!({
        "form": ANSWER_FORM, "role": "explorer",
        "start": {"session": "e001", "passed": [], "seconds_to_menu": null},
        "play": null, "choices": [], "not_mapped": [], "quirks": [], "blocker": ""
    })
}

fn checker_answer() -> Value {
    json!({
        "form": ANSWER_FORM, "role": "checker",
        "checks": [{"id": "c001", "highlights": "one", "printed": "text", "heading": "AUDIO", "reading": "Commentary"}]
    })
}

fn reader_answer() -> Value {
    json!({
        "form": ANSWER_FORM, "role": "reader",
        "readings": [{"id": "c001", "printed": "text", "heading": "AUDIO", "reading": "Commentary"}]
    })
}

/// A plan that writes one script and plays it, then answers as the explorer.
fn one_session() -> Value {
    let script = String::from_utf8(MENU_SCRIPT.to_vec()).unwrap();
    json!({
        "files": {"scripts/s01.txt": script},
        "commands": [["lazymkv-menu", "play", "scripts/s01.txt"]],
        "answer": explorer_answer(),
    })
}

/// The value of the agent's `PATH0` line.
fn path0(output: &str) -> String {
    output.lines().find_map(|line| line.strip_prefix("PATH0 ")).unwrap().to_string()
}

#[test]
fn an_explorer_that_plays_two_scripts_and_answers_is_accepted() {
    let s = setup("role-explorer", "explorer-1");
    let script = String::from_utf8(MENU_SCRIPT.to_vec()).unwrap();
    let plan = json!({
        "files": {"scripts/s01.txt": script, "scripts/s02.txt": script},
        "commands": [["lazymkv-menu", "play", "scripts/s01.txt"], ["lazymkv-menu", "play", "scripts/s02.txt"]],
        "answer": explorer_answer(),
    });
    let report = s.run_explorer(&plan, 3);
    let dir = &s.dir;
    assert_eq!((report.sessions, report.used, report.stopped), (2, Some(2), Stopped::No), "{report:?}");
    let RoleEnd::Answer(copy) = &report.end else { panic!("{report:?}") };
    assert_eq!(copy, &dir.join("answer.json"));
    assert_eq!(fs::read(copy).unwrap(), fs::read(dir.join("work/answer.json")).unwrap());
    assert!(read_state(&dir.join("cmd").join(STATE_FILE)).unwrap().closed);
    let output = s.output();
    assert!(output.contains("CMD 1 exit=0") && output.contains("CMD 2 exit=0"), "{output}");
    assert!(output.contains(&format!("agent work={}", dir.join("work").display())), "{output}");
    assert!(dir.join("work/scripts/s01.txt").is_file());
    assert_eq!(report.exit, Some(0));
    assert!(report.checks.is_empty() && !report.cut);
    assert!(report.waited < 30.0, "{report:?}");
}

#[test]
fn a_program_that_does_not_exist_is_not_started_and_its_state_is_closed() {
    let s = setup("role-no-program", "explorer-1");
    let missing = s.m.scratch.0.join(format!("no-such-agent{EXE}"));
    let command = [missing.to_str().unwrap().to_string(), "{brief}".to_string()];
    let cap = Duration::from_secs(60);
    let bound = Some(s.explorer(3));
    let plan = RolePlan { role: BriefRole::Explorer, dir: &s.dir, command: &command, cap, bound, env: &[] };
    let report = run_role(&s.m.rt, &*native_guard(), &|| false, &plan).unwrap();
    assert_eq!(report.end, RoleEnd::Void("not started"));
    assert_eq!((report.exit, report.seconds, report.sessions), (None, 0.0, 0));
    // The wait after the role was kept: the state was closed, and it marked no session, so nothing more was waited.
    let state = read_state(&s.dir.join("cmd").join(STATE_FILE)).unwrap();
    assert!(state.closed && !state.running);
    assert!(report.waited < 30.0, "{report:?}");
    assert!(!s.dir.join("answer.json").exists());
}

#[test]
fn the_bare_name_means_the_bound_copy() {
    let s = setup("role-bare-name", "explorer-1");
    let plan = json!({"fault": "env", "commands": [["lazymkv-menu", "status"]], "answer": explorer_answer()});
    let report = s.run_explorer(&plan, 3);
    assert!(matches!(report.end, RoleEnd::Answer(_)), "{report:?}");
    let output = s.output();
    assert_eq!(PathBuf::from(path0(&output)), s.dir.join("cmd"));
    assert!(output.contains("sessions used 0 of 3\n"), "{output}");
    assert!(output.contains("CMD 1 exit=0"), "{output}");
}

#[test]
fn a_role_in_a_folder_with_a_space_gets_its_two_paths_whole() {
    let s = setup("role-space", "a role folder");
    let report = s.run_explorer(&json!({"answer": explorer_answer()}), 3);
    assert!(matches!(report.end, RoleEnd::Answer(_)), "{report:?}");
    let output = s.output();
    assert!(!output.contains("brief missing"), "{output}");
    assert!(output.contains(&format!("agent work={}\n", s.dir.join("work").display())), "{output}");
}

#[test]
fn a_role_ended_at_its_time_stop_is_void_and_its_answer_is_not_read() {
    let s = setup("role-time-stop", "explorer-1");
    let plan = json!({"fault": "late-answer", "late_seconds": 30, "answer": explorer_answer()});
    let report = s.run(BriefRole::Explorer, &plan, Duration::from_secs(1), Some(s.explorer(3)));
    assert_eq!(report.stopped, Stopped::Time);
    assert_eq!(report.end, RoleEnd::Void("ended at the time stop"));
    assert!(s.dir.join("work/answer.json").is_file(), "the agent had answered");
    assert!(!s.dir.join("answer.json").exists());
    assert!(report.seconds < 20.0, "{report:?}");
}

#[test]
fn an_agent_that_answers_with_another_roles_form_is_a_bad_answer() {
    let s = setup("role-other-form", "explorer-1");
    let report = s.run_explorer(&json!({"answer": checker_answer()}), 3);
    assert_eq!(report.end, RoleEnd::Void("bad answer"));
    assert!(!s.dir.join("answer.json").exists());
}

#[test]
fn an_answer_of_one_byte_too_many_is_a_bad_answer() {
    let padded = |len: usize| {
        let mut text = explorer_answer().to_string();
        text.push_str(&" ".repeat(len - text.len()));
        text
    };
    let s = setup("role-too-large", "explorer-1");
    let report = s.run_explorer(&json!({"answer_text": padded(1_048_577)}), 3);
    assert_eq!(report.end, RoleEnd::Void("bad answer"));
    // At the limit it is accepted.
    let s = setup("role-at-limit", "explorer-1");
    let report = s.run_explorer(&json!({"answer_text": padded(1_048_576)}), 3);
    assert!(matches!(report.end, RoleEnd::Answer(_)), "{report:?}");
}

#[test]
fn an_answer_that_is_a_link_is_a_bad_answer() {
    if !cfg!(unix) {
        println!("skipped: no link can be made here");
        return;
    }
    let s = setup("role-link", "explorer-1");
    let outside = s.m.scratch.0.join("outside.json");
    fs::write(&outside, explorer_answer().to_string()).unwrap();
    let plan = json!({"commands": [["ln", "-s", outside.to_str().unwrap(), "answer.json"]]});
    let report = s.run_explorer(&plan, 3);
    assert!(fs::symlink_metadata(s.dir.join("work/answer.json")).unwrap().file_type().is_symlink());
    assert_eq!(report.end, RoleEnd::Void("bad answer"));
}

#[test]
fn the_accepted_copy_does_not_change_when_the_work_folders_file_does() {
    let s = setup("role-copy", "explorer-1");
    let report = s.run_explorer(&json!({"answer": explorer_answer()}), 3);
    let RoleEnd::Answer(copy) = &report.end else { panic!("{report:?}") };
    let accepted = fs::read(copy).unwrap();
    fs::write(s.dir.join("work/answer.json"), b"rewritten afterwards").unwrap();
    assert_eq!(fs::read(copy).unwrap(), accepted);
    assert_eq!(accepted, explorer_answer().to_string().into_bytes());
}

#[test]
fn one_session_folder_more_than_the_limit_makes_the_role_void() {
    let s = setup("role-over-limit", "explorer-1");
    let report = s.run_explorer(&s.one_session_and("explorer-1/e002/made-up.txt", "made up"), 1);
    assert_eq!((report.sessions, report.used), (2, Some(1)), "{report:?}");
    assert_eq!(report.end, RoleEnd::Void("more sessions than the limit"));
    // At the limit the same role is accepted.
    let s = setup("role-at-limit-sessions", "explorer-1");
    let report = s.run_explorer(&one_session(), 1);
    assert_eq!(report.sessions, 1);
    assert!(matches!(report.end, RoleEnd::Answer(_)), "{report:?}");
}

#[test]
fn a_folder_of_another_name_among_the_sessions_makes_the_role_void() {
    let s = setup("role-other-folder", "explorer-1");
    let report = s.run_explorer(&s.one_session_and("explorer-1/notes/made-up.txt", "made up"), 3);
    assert_eq!(report.end, RoleEnd::Void("the session folder holds something else"));
    // A file among them is something else too.
    let s = setup("role-other-file", "explorer-1");
    let report = s.run_explorer(&s.one_session_and("explorer-1/e009", "made up"), 3);
    assert_eq!(report.end, RoleEnd::Void("the session folder holds something else"));
}

#[test]
fn a_file_named_like_the_command_in_the_work_folder_makes_the_role_void() {
    let s = setup("role-planted", "explorer-1");
    let plan = json!({
        "fault": "plant", "plant_name": "LAZYMKV-MENU.cmd", "plant_text": "made up\n", "answer": explorer_answer()
    });
    let report = s.run_explorer(&plan, 3);
    assert_eq!(report.end, RoleEnd::Void("the work folder holds a program named as the command"));
    assert!(!s.dir.join("answer.json").exists());
}

#[test]
fn a_checker_gives_the_last_session_of_each_id() {
    let s = setup("role-checker", "checker-1");
    let map = s.m.scratch.0.join("map");
    fs::create_dir_all(&map).unwrap();
    let mut entries = Vec::new();
    for id in ["c001", "c002"] {
        let script = map.join(format!("{id}.txt"));
        fs::write(&script, MENU_SCRIPT).unwrap();
        entries.push(CheckEntry { id: id.to_string(), script, label_shot: Some("a1".to_string()) });
    }
    let program = Path::new(env!("CARGO_BIN_EXE_fake-menu-command"));
    let bound = Bound { program, binding: s.binding("checker-1"), limit: 2, map: Some(&map), entries: &entries };
    let plan = json!({
        "commands": [["lazymkv-menu", "check", "c001"], ["lazymkv-menu", "check", "c001"],
                     ["lazymkv-menu", "check", "c002"]],
        "answer": checker_answer(),
    });
    let report = s.run(BriefRole::Checker, &plan, Duration::from_secs(60), Some(bound));
    let output = s.output();
    assert!(output.contains("CMD 3 exit=0"), "{output}");
    let checks: Vec<(&str, &str)> = report.checks.iter().map(|(id, run)| (id.as_str(), run.as_str())).collect();
    assert_eq!(checks, [("c001", "checker-1/v-c001-2"), ("c002", "checker-1/v-c002-1")]);
    assert_eq!((report.sessions, report.used), (3, Some(3)));
    assert!(matches!(report.end, RoleEnd::Answer(_)), "{report:?}");
}

#[test]
fn a_reader_is_started_without_a_command_folder() {
    let s = setup("role-reader", "reader-1");
    fs::create_dir_all(s.dir.join("work")).unwrap();
    fs::write(s.dir.join("work/BRIEF.md"), "a made-up brief\n").unwrap();
    let plan = json!({"fault": "env", "answer": reader_answer()});
    let report = s.run(BriefRole::Reader, &plan, Duration::from_secs(60), None);
    assert!(!s.dir.join("cmd").exists());
    let first = PathBuf::from(path0(&s.output()));
    assert!(!first.starts_with(&s.dir), "{}", first.display());
    assert_eq!((report.sessions, report.used, report.checks.is_empty()), (0, None, true));
    assert_eq!(report.end, RoleEnd::Answer(s.dir.join("answer.json")));
}

#[test]
fn a_role_gets_the_plans_variables_and_cannot_have_path_replaced() {
    let s = setup("role-env-named", "explorer-1");
    let env = [("AGENT_KEY".to_string(), "made-up".to_string()), ("Path".to_string(), "x".to_string())];
    let plan = json!({"fault": "env", "answer": explorer_answer()});
    s.run_with(BriefRole::Explorer, &plan, Duration::from_secs(60), Some(s.explorer(3)), &env);
    let output = s.output();
    assert!(output.lines().any(|line| line == "AGENT_KEY=made-up"), "{output}");
    // One search path variable, whatever its spelling: Windows spells its own `Path`, and its names have no case.
    let is_path = |line: &&str| line.strip_prefix("ENV ").is_some_and(|name| name.eq_ignore_ascii_case("PATH"));
    assert_eq!(output.lines().filter(is_path).count(), 1, "{output}");
    let first = PathBuf::from(path0(&output));
    assert_eq!(first, s.dir.join("cmd"), "{output}");
}

#[test]
fn the_agent_gets_no_variable_of_lazymkvs_own() {
    let s = setup("role-env", "explorer-1");
    s.run_explorer(&json!({"fault": "env", "answer": explorer_answer()}), 3);
    let output = s.output();
    let names = output.lines().filter_map(|line| line.strip_prefix("ENV "));
    let own: Vec<&str> = names.filter(|name| name.starts_with("LAZYMKV_")).collect();
    if cfg!(windows) {
        assert!(own.is_empty(), "{own:?}");
    }
    // On Unix the agent inherits this process's environment; lazymkv adds none of its own.
    for name in own {
        assert!(std::env::var_os(name).is_some(), "lazymkv added {name}");
    }
}

#[cfg(windows)]
#[test]
fn cmd_does_not_take_a_planted_file_for_the_command() {
    let s = setup("role-cmd-planted", "explorer-1");
    let plan = json!({
        "fault": "plant", "plant_name": "lazymkv-menu.cmd", "plant_text": "@echo planted> marker.txt\r\n",
        "commands": [["cmd.exe", "/c", "lazymkv-menu", "status"]],
        "answer": explorer_answer(),
    });
    let report = s.run_explorer(&plan, 3);
    assert!(!s.dir.join("work/marker.txt").exists());
    let output = s.output();
    assert!(output.contains("sessions used 0 of 3"), "{output}");
    assert_eq!(report.end, RoleEnd::Void("the work folder holds a program named as the command"));
}
