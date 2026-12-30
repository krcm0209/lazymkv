//! `lazymkvctl` against a stand-in for the engine, to read the questions on what to keep without one (the what-to-keep
//! design, plan 3, Task 9): `cargo run -p lazymkv-ctl --example keep_ask -- keep ask`. The stand-in is a fresh
//! installation that is set up, with every question open. It takes the answers as the engine does and forgets them when
//! the program ends. No file is read or written.

use std::collections::BTreeMap;
use std::io::{BufRead, IsTerminal, Write};
use std::thread;

use lazymkv_core::ipc::{
    error_line, parse_request, push_line, reply_error, reply_ok, EngineInfo, Overview, Push, Request, SelfTest,
    Snapshot,
};
use lazymkv_core::settings::{ChangeRefused, Settings};
use lazymkv_ctl::{run, Env};
use lazymkv_dev::evidence::Ctx;
use lazymkv_platform::fakes::MemoryIpc;
use lazymkv_platform::{IpcStream, IpcTransport};

fn main() {
    let argv: Vec<String> = std::env::args_os().skip(1).map(|word| word.to_string_lossy().into_owned()).collect();
    let (ipc, connector) = MemoryIpc::new();
    thread::spawn(move || engine(&ipc));
    let ctx = Ctx::from_process();
    let (stdin, stdout, stderr) = (std::io::stdin(), std::io::stdout(), std::io::stderr());
    let interactive = stdin.is_terminal();
    let env = Env {
        ctx: &ctx,
        connector: Some(&connector),
        stdin: &mut stdin.lock(),
        out: &mut stdout.lock(),
        err: &mut stderr.lock(),
        interactive,
    };
    std::process::exit(run(&argv, env));
}

/// Answers one connection after the other: the snapshot of the settings as they stand, then each `settings_set`.
fn engine(ipc: &MemoryIpc) {
    let mut settings = Settings { setup_done: Some(true), ..Settings::default().for_installation() };
    while let Ok(IpcStream { mut reader, mut writer }) = ipc.accept() {
        let overview = Overview {
            settings: settings.clone(),
            problems: Vec::new(),
            secrets: BTreeMap::new(),
            selftest: SelfTest::default(),
            keep_open: settings.keep.clone().unwrap_or_default().open(),
            // A fresh installation has no news.
            keep_news: None,
            discs_waiting: Vec::new(),
            engine: EngineInfo::default(),
            drives: Vec::new(),
            new_version: None,
        };
        let snapshot = Snapshot { jobs: Vec::new(), overview };
        // A write fails only when lazymkvctl has gone, and then the next read ends this connection.
        let _ = writeln!(writer, "{}", push_line(&Push::Snapshot(snapshot), None));
        let mut line = String::new();
        while reader.read_line(&mut line).is_ok_and(|read| read > 0) {
            let _ = writeln!(writer, "{}", answer(&mut settings, line.trim_end()));
            line.clear();
        }
    }
}

/// The reply to one request, as the engine's `settings_set` gives it.
fn answer(settings: &mut Settings, line: &str) -> String {
    let (id, changes) = match parse_request(line) {
        Ok((id, Request::SettingsSet { changes })) => (id, changes),
        Ok((id, _)) => return error_line(id, "this stand-in answers the questions on what to keep alone"),
        Err(message) => return error_line(None, &message),
    };
    match settings.changed(changes) {
        Ok(changed) => {
            *settings = changed;
            reply_ok(id, serde_json::to_value(&*settings).unwrap_or_default())
        }
        Err(ChangeRefused::Unreadable(message)) => error_line(id, &message),
        Err(ChangeRefused::Problems(problems)) => {
            let message = format!("settings_set refused: {} problems", problems.len());
            reply_error(id, &message.into(), &problems)
        }
    }
}
