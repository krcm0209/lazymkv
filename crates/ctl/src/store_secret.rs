//! `lazymkvctl store-secret NAME [PIPE]` (the desktop app's design, part 9.9; SU-R8, SU-R9): keeps a key, an address or
//! a share's login in Credential Manager with the user's ordinary rights, where Windows stores nothing for the app's
//! and the engine's raised ones. The app starts it with PIPE and gives it the value there. Without PIPE a person has
//! typed the command, and it asks for the value.

use lazymkv_core::ipc::{is_secret_name, share_credential, SECRET_NAMES};
use lazymkv_platform::SecretStore;

use crate::share_login::{ask_hidden, ask_login, NO_LOGON_SESSION};
use crate::{argument_error, Env, Vault};

/// The message of exit 4 when this build has no Credential Manager, as on Linux and macOS.
const NO_VAULT: &str = "lazymkvctl store-secret: no Credential Manager exists in this build";
/// The argument error of a word too many. It does not say the word, which can be the value.
const NO_VALUE_WORD: &str = "it takes one NAME, and never the value as a word";
/// Why an empty value is not stored, wherever it comes from.
const NO_VALUE: &str = "no value was given";
/// Why a value counts as not stored when the store took it and has it no more.
const NOT_KEPT: &str = "Credential Manager took the entry but does not give it back";
/// What helps a person when Windows stores nothing for a window with raised rights, whether it says so or not. The app
/// shows a text of its own.
const ELSEWHERE: &str = "Windows stores nothing from this window. Open the Start menu, type cmd and press Enter. In \
                         that window, go to the folder of lazymkvctl.exe and type the same command.";

/// `store-secret` (`argv[0]`); returns the exit code, as `share-login` does: 0 stored, 1 not stored, 2 an argument
/// error, 4 no vault. Nothing that it writes holds the value. Def: the app's set-up, task 3. Use: `run_with`.
pub(crate) fn run(argv: &[String], mut env: Env, vault: Option<Vault>) -> i32 {
    let command = argv[0].as_str();
    let (name, pipe) = match &argv[1..] {
        [] => return argument_error(env.err, command, "the following arguments are required: NAME"),
        [name] => (name, None),
        [name, pipe] => (name, Some(pipe)),
        _ => return argument_error(env.err, command, NO_VALUE_WORD),
    };
    if !is_secret_name(name) {
        // The word is not said again, since it can be the value.
        let names = format!(r"NAME is one of {} and share:\\server\share", SECRET_NAMES.join(", "));
        return argument_error(env.err, command, &names);
    }
    let Some(vault) = vault else {
        let _ = writeln!(env.err, "{NO_VAULT}");
        return 4;
    };
    let stored = match pipe {
        Some(pipe) => (vault.take_over)(pipe, &mut |value| keep(vault.secrets, name, value)),
        None => ask(name, &mut env, vault.echo).and_then(|value| keep(vault.secrets, name, &value)),
    };
    if let Err(reason) = stored {
        let _ = writeln!(env.err, "This could not be stored: {reason}");
        if pipe.is_none() && (reason == NOT_KEPT || reason.contains(NO_LOGON_SESSION)) {
            let _ = writeln!(env.err, "{ELSEWHERE}");
        }
        return 1;
    }
    if pipe.is_none() {
        let _ = writeln!(env.out, "Stored. Go back to lazymkv and choose Check again.");
    }
    0
}

/// The share whose login the secret `name` is, or None for any other secret.
fn share_in(name: &str) -> Option<&str> {
    name.strip_prefix("share:")
}

/// Asks for the value of the secret `name`: a share's as `share-login` asks for it, any other in one hidden line, under
/// the name that its field has in the app. The spaces and tabs around that one go, since pasting often brings some
/// along; when nothing else was typed, `keep` refuses the rest.
fn ask(name: &str, env: &mut Env, echo: &dyn Fn(bool)) -> Result<String, String> {
    if let Some(share) = share_in(name) {
        return ask_login(share, env, echo);
    }
    let what = match name {
        "tmdb_token" => "Your TMDb key",
        "ha_webhook_url" => "Address of the webhook in Home Assistant",
        "webhook_url" => "Web address",
        _ => name,
    };
    Ok(ask_hidden(what, NO_VALUE, env, echo)?.trim_matches([' ', '\t']).to_string())
}

/// Stores `value` and reads it back: under Administrator protection Windows says yes and keeps nothing (SU-R8). An
/// empty value, and for a share one that is no login, is refused before that. No reason holds the value.
fn keep(secrets: &dyn SecretStore, name: &str, value: &str) -> Result<(), String> {
    if value.is_empty() {
        return Err(NO_VALUE.to_string());
    }
    if share_in(name).is_some() {
        share_credential(value)?;
    }
    secrets.set(name, value)?;
    match secrets.get(name) {
        Some(kept) if kept == value => Ok(()),
        _ => Err(NOT_KEPT.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use lazymkv_core::ipc::SHARE_VALUE_SHAPE;
    use lazymkv_core::testsupport::Scratch;
    use lazymkv_dev::evidence::Ctx;
    use lazymkv_platform::fakes::MemorySecrets;
    use lazymkv_platform::SecretStore;

    use crate::{run, run_with, Env, Parts, Vault};

    const VALUE: &str = "value sentinel ü";
    const PIPE: &str = r"\\.\pipe\lazymkv-secret-0123456789abcdef0123456789abcdef";
    const SHARE: &str = r"share:\\homeserver\my media";
    /// What a person who typed the command reads when Windows stores nothing.
    const ELSEWHERE: &str = "Windows stores nothing from this window. Open the Start menu, type cmd and press Enter. \
                             In that window, go to the folder of lazymkvctl.exe and type the same command.";

    /// What one run gave: its exit code, standard output, standard error, and the echo calls in order.
    struct Ran {
        code: i32,
        out: String,
        err: String,
        echo: Vec<bool>,
    }

    /// `lazymkvctl store-secret <words>` with `typed` as standard input. The app gives `VALUE` at `PIPE`.
    fn store(words: &[&str], typed: &str, secrets: &dyn SecretStore) -> Ran {
        store_given(words, typed, VALUE, secrets)
    }

    /// `store`, but the app gives `given`.
    fn store_given(words: &[&str], typed: &str, given: &str, secrets: &dyn SecretStore) -> Ran {
        let scratch = Scratch::new("ctl-store-secret");
        let ctx = Ctx::for_test(&scratch.0);
        let calls = RefCell::new(Vec::new());
        let echo = |on: bool| calls.borrow_mut().push(on);
        let take_over = |pipe: &str, store: &mut dyn FnMut(&str) -> Result<(), String>| match pipe {
            PIPE => store(given),
            _ => Err("no such pipe".to_string()),
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input = typed.as_bytes();
        let argv: Vec<String> = ["store-secret"].iter().chain(words).map(|word| word.to_string()).collect();
        let (out_to, err_to) = (&mut out, &mut err);
        let env = Env { ctx: &ctx, connector: None, stdin: &mut input, out: out_to, err: err_to, interactive: true };
        let vault = Some(Vault { secrets, echo: &echo, take_over: &take_over });
        let code = run_with(&argv, env, Parts { vault, ..Parts::default() });
        let text = |bytes| String::from_utf8(bytes).unwrap();
        let ran = Ran { code, out: text(out), err: text(err), echo: calls.take() };
        for text in [&ran.out, &ran.err] {
            assert!(!text.contains("sentinel"), "the value was printed");
        }
        ran
    }

    /// A store that says yes and keeps nothing, as Credential Manager does under Administrator protection.
    struct Forgetful;

    impl SecretStore for Forgetful {
        fn get(&self, _name: &str) -> Option<String> {
            None
        }

        fn set(&self, _name: &str, _value: &str) -> Result<(), String> {
            Ok(())
        }

        fn remove(&self, _name: &str) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn store_secret_stores_what_it_is_given() {
        for (name, value) in [("tmdb_token", VALUE), (SHARE, "user-sentinel\npass sentinel")] {
            let secrets = MemorySecrets::new();
            let ran = store_given(&[name, PIPE], "", value, &secrets);
            assert_eq!((ran.code, ran.out.as_str(), ran.err.as_str()), (0, "", ""));
            assert_eq!(secrets.get(name).as_deref(), Some(value));
            assert!(ran.echo.is_empty());
        }
    }

    #[test]
    fn store_secret_reads_back() {
        let why = "Credential Manager took the entry but does not give it back";
        let ran = store(&["tmdb_token"], "typed sentinel\n", &Forgetful);
        assert_eq!((ran.code, ran.out.as_str()), (1, ""));
        assert_eq!(ran.err, format!("Your TMDb key (not shown): \nThis could not be stored: {why}\n{ELSEWHERE}\n"));
        // The app shows a text of its own.
        let ran = store(&["tmdb_token", PIPE], "", &Forgetful);
        assert_eq!((ran.code, ran.out.as_str()), (1, ""));
        assert_eq!(ran.err, format!("This could not be stored: {why}\n"));
    }

    #[test]
    fn store_secret_says_why_nothing_was_stored() {
        let secrets = MemorySecrets::new();
        let ran = store(&["tmdb_token", r"\\.\pipe\lazymkv"], "", &secrets);
        assert_eq!((ran.code, ran.err.as_str()), (1, "This could not be stored: no such pipe\n"));
        secrets.refuse_sets("Windows' error 5");
        let ran = store(&["tmdb_token", PIPE], "", &secrets);
        assert_eq!((ran.code, ran.err.as_str()), (1, "This could not be stored: Windows' error 5\n"));
    }

    /// A window with raised rights; the app, which shows a text of its own, gets the reason alone.
    #[test]
    fn store_secret_says_where_to_run_it_when_the_store_refuses_with_1312() {
        let secrets = MemorySecrets::new();
        let why = "Credential Manager refused the entry: no logon session (os error 1312)";
        secrets.refuse_sets(why);
        for (name, typed, asked) in [
            ("tmdb_token", "typed sentinel\n", "Your TMDb key (not shown): "),
            (SHARE, "user-sentinel\npass sentinel\n", r"user name for \\homeserver\my media: password (not shown): "),
        ] {
            let ran = store(&[name], typed, &secrets);
            assert_eq!((ran.code, ran.out.as_str()), (1, ""));
            assert_eq!(ran.err, format!("{asked}\nThis could not be stored: {why}\n{ELSEWHERE}\n"));
        }
        let ran = store(&["tmdb_token", PIPE], "", &secrets);
        assert_eq!((ran.code, ran.out.as_str()), (1, ""));
        assert_eq!(ran.err, format!("This could not be stored: {why}\n"));
    }

    #[test]
    fn store_secret_refuses_an_empty_value_from_the_app() {
        for name in ["tmdb_token", SHARE] {
            let secrets = MemorySecrets::new();
            let ran = store_given(&[name, PIPE], "", "", &secrets);
            assert_eq!((ran.code, ran.err.as_str()), (1, "This could not be stored: no value was given\n"), "{name}");
            assert_eq!(secrets.get(name), None);
        }
    }

    /// A share's login has to be a user name and a password on two lines, as the engine reads it.
    #[test]
    fn store_secret_refuses_a_login_of_another_shape_from_the_app() {
        for value in ["user-sentinel", "user-sentinel\n", "\npass sentinel", "user-sentinel\npass\nsentinel"] {
            let secrets = MemorySecrets::new();
            let ran = store_given(&[SHARE, PIPE], "", value, &secrets);
            assert_eq!((ran.code, ran.err), (1, format!("This could not be stored: {SHARE_VALUE_SHAPE}\n")));
            assert_eq!(secrets.get(SHARE), None);
        }
    }

    /// Each value has the name that the app's own field has.
    #[test]
    fn store_secret_asks_in_the_apps_words() {
        for (name, words) in [
            ("tmdb_token", "Your TMDb key"),
            ("ha_webhook_url", "Address of the webhook in Home Assistant"),
            ("webhook_url", "Web address"),
        ] {
            let ran = store(&[name], "typed sentinel\n", &MemorySecrets::new());
            assert_eq!((ran.code, ran.err), (0, format!("{words} (not shown): \n")));
        }
    }

    /// Spaces and tabs around a key or an address come from pasting it. In a share's login they can be meant.
    #[test]
    fn store_secret_asks_in_the_console() {
        let secrets = MemorySecrets::new();
        let ran = store(&["tmdb_token"], " \ttyped sentinel\t \r\n", &secrets);
        assert_eq!((ran.code, ran.out.as_str()), (0, "Stored. Go back to lazymkv and choose Check again.\n"));
        assert_eq!(ran.err, "Your TMDb key (not shown): \n");
        assert_eq!(ran.echo, [false, true]);
        assert_eq!(secrets.get("tmdb_token").as_deref(), Some("typed sentinel"));

        let ran = store(&[SHARE], " user-sentinel\r\n\tpass sentinel \r\n", &secrets);
        assert_eq!((ran.code, ran.out.as_str()), (0, "Stored. Go back to lazymkv and choose Check again.\n"));
        assert_eq!(ran.err, "user name for \\\\homeserver\\my media: password (not shown): \n");
        assert_eq!(ran.echo, [false, true]);
        assert_eq!(secrets.get(SHARE).as_deref(), Some(" user-sentinel\n\tpass sentinel "));
    }

    #[test]
    fn store_secret_stores_nothing_when_nothing_is_typed() {
        let secrets = MemorySecrets::new();
        for (name, typed, reason) in [
            ("tmdb_token", "", "no value was given"),
            ("tmdb_token", "\r\n", "no value was given"),
            ("webhook_url", " \t\r\n", "no value was given"),
            (SHARE, "\n", "no user name was given"),
            (SHARE, "user-sentinel\n\n", "no password was given"),
        ] {
            let ran = store(&[name], typed, &secrets);
            assert_eq!((ran.code, ran.out.as_str()), (1, ""), "{name}");
            assert!(ran.err.ends_with(&format!("This could not be stored: {reason}\n")), "{name}: {}", ran.err);
            assert_eq!(secrets.get(name), None);
        }
    }

    /// A word that is not a name, and one word too many, can be the value itself, so neither is said again.
    #[test]
    fn store_secret_takes_no_other_name() {
        let no_name = r"NAME is one of tmdb_token, ha_webhook_url, webhook_url and share:\\server\share";
        for (words, message) in [
            (&["staging_root"][..], no_name),
            (&["staging_root", PIPE], no_name),
            (&["value-sentinel"], no_name),
            (&[r"share:\\homeserver"], no_name),
            (&[], "the following arguments are required: NAME"),
            (&["tmdb_token", PIPE, "value-sentinel"], "it takes one NAME, and never the value as a word"),
        ] {
            let ran = store(words, "typed sentinel\n", &Forgetful);
            assert_eq!((ran.code, ran.out.as_str()), (2, ""));
            assert_eq!(ran.err, format!("lazymkvctl store-secret: error: {message}\n"));
            assert!(ran.echo.is_empty());
        }
    }

    #[test]
    fn store_secret_without_a_vault_exits_4() {
        let scratch = Scratch::new("ctl-store-secret-none");
        let ctx = Ctx::for_test(&scratch.0);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input: &[u8] = b"typed sentinel\n";
        let argv = vec!["store-secret".to_string(), "tmdb_token".to_string()];
        let (out_to, err_to) = (&mut out, &mut err);
        let env = Env { ctx: &ctx, connector: None, stdin: &mut input, out: out_to, err: err_to, interactive: true };
        assert_eq!(run(&argv, env), 4);
        let err = String::from_utf8(err).unwrap();
        assert_eq!(err, "lazymkvctl store-secret: no Credential Manager exists in this build\n");
    }
}
