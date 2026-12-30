//! `lazymkvctl setup` (the installer's design, part 5.6): what the Windows installer asks before it changes anything.
//! The decisions are here and not in its script, so that every system tests them. Each command prints one sentence on
//! standard output, which Setup shows, and gives an exit code. It is not a command for users, so the README does not
//! name it.

use std::sync::Arc;

use lazymkv_dev::Args;
use lazymkv_platform::setup::SetupPc;
use lazymkv_platform::IpcConnector;

use crate::{argument_error, Env};

mod check;

/// What the commands need from the machine; `main.rs` builds it on Windows, the tests build their own.
pub struct SetupNeeds<'a> {
    /// The PC.
    pub pc: &'a dyn SetupPc,
    /// The way to the engine, for questions that each run on a thread of their own.
    pub connector: Arc<dyn IpcConnector + Send + Sync>,
}

/// `setup check [--installed VERSION]` or `setup check --remove`: 0 when lazymkv can be installed or removed, and 1
/// when not, with the reason. Exit 2 for an argument error, and 4 off Windows. The version to install is this program's
/// own, since Setup runs the new lazymkvctl from its own temporary folder.
pub(crate) fn run(argv: &[String], env: Env, needs: Option<SetupNeeds>) -> i32 {
    let command = match argv.get(1).map(String::as_str) {
        Some("check") => read_check(&argv[2..]).map_err(|message| ("setup check", message)),
        Some(other) => Err(("setup", format!("unknown command {other}"))),
        None => Err(("setup", "the following arguments are required: check".to_string())),
    };
    let asked = match command {
        Ok(asked) => asked,
        Err((name, message)) => return argument_error(env.err, name, &message),
    };
    let Some(needs) = needs else {
        let _ = writeln!(env.err, "lazymkvctl: setup works on Windows only");
        return 4;
    };
    let (checked, passed) = match asked {
        Check::Removal => (check::check_removal(needs.pc), "lazymkv can be removed."),
        Check::Installation { installed } => {
            let checked = check::check(needs.pc, env!("CARGO_PKG_VERSION"), installed.as_deref());
            (checked, "lazymkv can be installed.")
        }
    };
    let (code, sentence) = match checked {
        Ok(()) => (0, passed.to_string()),
        Err(sentence) => (1, sentence),
    };
    let _ = writeln!(env.out, "{sentence}");
    code
}

/// What `setup check` is asked about.
enum Check {
    Installation {
        /// The version that Windows' list of apps names (TS-R18).
        installed: Option<String>,
    },
    Removal,
}

/// Reads the words after `setup check`. Err is the message of an argument error.
fn read_check(words: &[String]) -> Result<Check, String> {
    let mut args = Args::new(words, &["--installed", "--remove"]);
    let removal = args.switch("--remove");
    let installed = args.flag("--installed")?;
    let rest = args.positionals()?;
    if !rest.is_empty() {
        return Err(format!("unrecognized arguments: {}", rest.join(" ")));
    }
    match (removal, installed) {
        (true, Some(_)) => Err("argument --installed: not allowed with --remove".to_string()),
        (true, None) => Ok(Check::Removal),
        (false, installed) => Ok(Check::Installation { installed }),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use lazymkv_core::testsupport::Scratch;
    use lazymkv_dev::evidence::Ctx;
    use lazymkv_platform::fakes::{FakePc, MemoryConnector};
    use lazymkv_platform::ConnectError;

    use super::*;
    use crate::{run_with, Parts};

    /// `lazymkvctl <argv>` on `pc`, or on a system that is not Windows: its exit code, standard output and standard
    /// error.
    fn ctl(argv: &[&str], pc: Option<&FakePc>) -> (i32, String, String) {
        let scratch = Scratch::new("ctl-setup");
        let ctx = Ctx::for_test(&scratch.0);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input: &[u8] = b"";
        let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        let env =
            Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false };
        let connector = Arc::new(MemoryConnector::failing(ConnectError::NotRunning));
        let setup = pc.map(|pc| SetupNeeds { pc, connector });
        let code = run_with(&argv, env, Parts { setup, ..Parts::default() });
        (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
    }

    fn fresh() -> FakePc {
        FakePc::fresh(Path::new("no-such-folder"))
    }

    #[test]
    fn a_wrong_word_is_an_argument_error() {
        for (argv, error) in [
            (&["setup"][..], "setup: error: the following arguments are required: check"),
            (&["setup", "nonsense"], "setup: error: unknown command nonsense"),
            (&["setup", "check", "extra"], "setup check: error: unrecognized arguments: extra"),
            (&["setup", "check", "--installed"], "setup check: error: argument --installed: expected one argument"),
            (
                &["setup", "check", "--remove", "--installed", "1.0.0"],
                "setup check: error: argument --installed: not allowed with --remove",
            ),
        ] {
            for pc in [None, Some(&fresh())] {
                assert_eq!(ctl(argv, pc), (2, String::new(), format!("lazymkvctl {error}\n")), "{argv:?}");
            }
        }
    }

    #[test]
    fn setup_works_on_windows_only() {
        for argv in [&["setup", "check"][..], &["setup", "check", "--remove"]] {
            assert_eq!(ctl(argv, None), (4, String::new(), "lazymkvctl: setup works on Windows only\n".into()));
        }
    }

    #[test]
    fn the_answer_is_one_sentence_and_a_code() {
        let ordinary = FakePc { raised: false, ..fresh() };
        let refused = (1, "Setup needs administrator rights.\n".to_string(), String::new());
        for argv in [&["setup", "check"][..], &["setup", "check", "--remove"]] {
            assert_eq!(ctl(argv, Some(&ordinary)), refused);
        }
        let passed = |sentence: &str| (0, format!("{sentence}\n"), String::new());
        assert_eq!(ctl(&["setup", "check"], Some(&fresh())), passed("lazymkv can be installed."));
        let update = ["setup", "check", "--installed", env!("CARGO_PKG_VERSION")];
        assert_eq!(ctl(&update, Some(&fresh())), passed("lazymkv can be installed."));
        assert_eq!(ctl(&["setup", "check", "--remove"], Some(&fresh())), passed("lazymkv can be removed."));
    }

    /// `--remove` asks for less (TS-R16), so it must reach the other check.
    #[test]
    fn the_check_before_a_removal_is_another_one() {
        let pc = FakePc { data_look: Err("D is a link.".into()), ..fresh() };
        let refused = (1, "lazymkv can't use its data folder. D is a link.\n".to_string(), String::new());
        assert_eq!(ctl(&["setup", "check"], Some(&pc)), refused);
        assert_eq!(ctl(&["setup", "check", "--remove"], Some(&pc)).0, 0);
    }
}
