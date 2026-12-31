//! `lazymkvctl share-login SHARE` (OR-3): stores lazymkv's login for a share in Credential Manager itself, with no
//! engine and no pipe, so it works in a Command Prompt that is not elevated. On the mini PC's Windows build an elevated
//! program, the engine among them, cannot store a login after a restart or a sign-out, but reads one by name; the
//! engine's share connector then connects with it when the share refuses the engine's own access (design part 6.1, P7).

use std::io::{Read, Write};

use lazymkv_core::ipc::share_credential;
use lazymkv_platform::shares::{share_of, share_secret_name};
use lazymkv_platform::SecretStore;

use crate::{argument_error, Env};

/// Where `share-login` stores a share's login, and how it hides the password as the owner types it (OR-3): the store
/// is Credential Manager on Windows, and `echo(false)` turns the console's echo of typed input off, `echo(true)` on
/// again; `echo` does nothing when standard input is not a console. `runs_as_the_user` says whether this program has
/// the account of the user behind it, whose store is the one the engine reads. Def: OR-3. Use: OR-3.
pub struct Vault<'a> {
    /// Where the login is stored.
    pub secrets: &'a dyn SecretStore,
    /// Turns the echo of typed input on (true) or off (false).
    pub echo: &'a dyn Fn(bool),
    /// False for a raised program under Windows' Administrator protection, whose store is another account's, and when
    /// Windows does not say (`win::runs_as_the_user`). Def: Administrator protection, task 7.
    pub runs_as_the_user: bool,
}

/// The message of exit 4 when this build has no Credential Manager, as on Linux and macOS (OR-3). Def: OR-3.
/// Use: OR-3.
pub const NO_VAULT: &str = "lazymkvctl share-login: no Credential Manager exists in this build";

/// What `share-login` says, with exit 1, where a login it stored would not be the one the engine reads, or where
/// nothing can be stored: before its first prompt when this program does not run as the user (Administrator
/// protection), and after the store refused with `NO_LOGON_SESSION`.
const CANNOT_STORE: &str = "lazymkvctl share-login: this prompt cannot store a login; \
    run lazymkvctl share-login in a Command Prompt that is not elevated";

/// The store's refusal that means this logon cannot store a login: Windows' ERROR_NO_SUCH_LOGON_SESSION, which the
/// elevated half of the mini PC's logon gives after a restart or a sign-out (OR-3).
const NO_LOGON_SESSION: &str = "(os error 1312)";

/// `share-login` (`argv[0]`); returns the exit code: 0 stored, 1 refused, 2 an argument error, 4 no vault (OR-3).
/// SHARE is read with `share_of`, so a root below the share names it. When this program does not run as the user, it
/// refuses with `CANNOT_STORE` before it asks for anything. The user name is read after its prompt on
/// standard error, the password after its own with the echo off, and the echo is on again however that read ends. A
/// line ends at "\n", with one "\r" before it removed and nothing else trimmed; the last line may lack its "\n". The
/// value `user` "\n" `password` is stored under `share_secret_name(share)`, the entry the engine's share connector
/// reads. Neither the user name nor the password is printed.
pub(crate) fn run(argv: &[String], env: Env, vault: Option<Vault>) -> i32 {
    let name = argv[0].as_str();
    let share = match argv[1..] {
        [] => return argument_error(env.err, name, "the following arguments are required: SHARE"),
        [ref word] => match share_of(word) {
            Some(share) => share,
            None => return argument_error(env.err, name, &format!(r"{word} is not a network share such as \\server\share")),
        },
        [_, ref rest @ ..] => return argument_error(env.err, name, &format!("unrecognized arguments: {}", rest.join(" "))),
    };
    let Some(vault) = vault else {
        let _ = writeln!(env.err, "{NO_VAULT}");
        return 4;
    };
    if !vault.runs_as_the_user {
        let _ = writeln!(env.err, "{CANNOT_STORE}");
        return 1;
    }
    let _ = write!(env.err, "user name for {share}: ");
    let _ = env.err.flush();
    let user = match read_line(env.stdin) {
        Ok(Some(user)) if !user.is_empty() => user,
        Ok(_) => return refused(env.err, "no user name was given"),
        Err(message) => return refused(env.err, &message),
    };
    (vault.echo)(false);
    let _ = write!(env.err, "password (not shown): ");
    let _ = env.err.flush();
    let password = read_line(env.stdin);
    (vault.echo)(true);
    let _ = writeln!(env.err);
    let password = match password {
        Ok(Some(password)) if !password.is_empty() => password,
        Ok(_) => return refused(env.err, "no password was given"),
        Err(message) => return refused(env.err, &message),
    };
    let value = format!("{user}\n{password}");
    if let Err(shape) = share_credential(&value) {
        return refused(env.err, &shape);
    }
    if let Err(error) = vault.secrets.set(&share_secret_name(&share), &value) {
        refused(env.err, &error);
        if error.contains(NO_LOGON_SESSION) {
            let _ = writeln!(env.err, "{CANNOT_STORE}");
        }
        return 1;
    }
    let _ = writeln!(
        env.out,
        "stored lazymkv's login for {share}; the engine uses it when the share refuses the engine's own access"
    );
    0
}

/// `lazymkvctl share-login: <message>` on `err`, exit 1.
fn refused(err: &mut dyn Write, message: &str) -> i32 {
    let _ = writeln!(err, "lazymkvctl share-login: {message}");
    1
}

/// One line of `stdin`, read a byte at a time so nothing after it is consumed: the bytes up to "\n", with one "\r"
/// before it removed. None when the input ends before any byte; the bytes read when it ends before "\n". Err names
/// a read error or text that is not UTF-8, never the text itself.
fn read_line(stdin: &mut dyn Read) -> Result<Option<String>, String> {
    let mut bytes = Vec::new();
    let mut byte = [0u8; 1];
    let ended = loop {
        match stdin.read(&mut byte) {
            Ok(0) => break true,
            Ok(_) if byte[0] == b'\n' => break false,
            Ok(_) => bytes.push(byte[0]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => return Err(format!("standard input could not be read: {error}")),
        }
    };
    if ended && bytes.is_empty() {
        return Ok(None);
    }
    if !ended && bytes.last() == Some(&b'\r') {
        bytes.pop();
    }
    String::from_utf8(bytes).map(Some).map_err(|_| "standard input is not UTF-8 text".to_string())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use lazymkv_core::testsupport::Scratch;
    use lazymkv_dev::evidence::Ctx;
    use lazymkv_platform::fakes::MemorySecrets;
    use lazymkv_platform::SecretStore;

    use crate::{run, run_with, Env, Parts, Vault, NO_VAULT};

    const STORED: &str =
        r"stored lazymkv's login for \\server\share; the engine uses it when the share refuses the engine's own access";

    /// What one `share-login` run gave: its exit code, standard output, standard error and the echo calls in order.
    struct Ran {
        code: i32,
        out: String,
        err: String,
        echo: Vec<bool>,
        /// The bytes of standard input that were not read.
        unread: usize,
    }

    /// `lazymkvctl <argv>` with `stdin` as standard input and `secrets` as the vault, run as the user.
    fn login(argv: &[&str], stdin: &[u8], secrets: &MemorySecrets) -> Ran {
        login_as(true, argv, stdin, secrets)
    }

    /// `login`, with `runs_as_the_user` as the vault says it.
    fn login_as(runs_as_the_user: bool, argv: &[&str], stdin: &[u8], secrets: &MemorySecrets) -> Ran {
        let scratch = Scratch::new("ctl-share-login");
        let ctx = Ctx::for_test(&scratch.0);
        let calls = RefCell::new(Vec::new());
        let echo = |on: bool| calls.borrow_mut().push(on);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input = stdin;
        let argv: Vec<String> = argv.iter().map(|word| word.to_string()).collect();
        let env = Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: true };
        let vault = Some(Vault { secrets, echo: &echo, runs_as_the_user });
        let code = run_with(&argv, env, Parts { vault, ..Parts::default() });
        let (out, err) = (String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap());
        Ran { code, out, err, echo: calls.into_inner(), unread: input.len() }
    }

    /// Asserts that `ran` printed neither sentinel.
    fn printed_no_secret(ran: &Ran) {
        for sentinel in ["user-sentinel", "pass sentinel"] {
            assert!(!ran.out.contains(sentinel) && !ran.err.contains(sentinel), "{sentinel} printed: {} {}", ran.out, ran.err);
        }
    }

    /// OR-3; Review Focus 2: the two lines are stored as typed, only a console's `\r\n` removed, under
    /// `share:\\server\share`; the password's prompt comes with the echo off, and the echo is on again after it.
    #[test]
    fn share_login_stores_the_two_lines_under_the_shares_name() {
        let secrets = MemorySecrets::new();
        let ran = login(&["share-login", r"\\server\share"], " user-sentinel\r\n pass sentinel é \r\n".as_bytes(), &secrets);
        assert_eq!((ran.code, ran.out.as_str()), (0, format!("{STORED}\n").as_str()), "{}", ran.err);
        assert_eq!(secrets.get(r"share:\\server\share").as_deref(), Some(" user-sentinel\n pass sentinel é "));
        assert_eq!(ran.echo, [false, true]);
        assert_eq!(ran.err, "user name for \\\\server\\share: password (not shown): \n");
        printed_no_secret(&ran);
    }

    /// Review Focus 1: standard input that is not a terminal, two lines with no `\r`, the last one without its newline.
    #[test]
    fn share_login_reads_piped_lines_without_a_last_newline() {
        let secrets = MemorySecrets::new();
        let ran = login(&["share-login", r"\\server\share"], b"user-sentinel\npass sentinel", &secrets);
        assert_eq!(ran.code, 0, "{}", ran.err);
        assert_eq!(secrets.get(r"share:\\server\share").as_deref(), Some("user-sentinel\npass sentinel"));
    }

    /// Review Focus 3: a root below the share, written with forward slashes, is stored under its share.
    #[test]
    fn share_login_reads_a_root_below_the_share_and_forward_slashes() {
        let secrets = MemorySecrets::new();
        let ran = login(&["share-login", "//server/share/Movies"], b"user-sentinel\npass sentinel\n", &secrets);
        assert_eq!((ran.code, ran.out.as_str()), (0, format!("{STORED}\n").as_str()), "{}", ran.err);
        assert_eq!(secrets.get(r"share:\\server\share").as_deref(), Some("user-sentinel\npass sentinel"));
    }

    #[test]
    fn share_login_refuses_a_local_path_and_extra_words() {
        let secrets = MemorySecrets::new();
        let ran = login(&["share-login", r"C:\x"], b"user-sentinel\npass sentinel\n", &secrets);
        assert_eq!(ran.code, 2);
        assert_eq!(ran.err, "lazymkvctl share-login: error: C:\\x is not a network share such as \\\\server\\share\n");
        let ran = login(&["share-login", r"\\server\share", "more"], b"", &secrets);
        assert_eq!((ran.code, ran.err.as_str()), (2, "lazymkvctl share-login: error: unrecognized arguments: more\n"));
        let ran = login(&["share-login"], b"", &secrets);
        assert_eq!((ran.code, ran.err.as_str()), (2, "lazymkvctl share-login: error: the following arguments are required: SHARE\n"));
        assert_eq!(secrets.get(r"share:\\server\share"), None);
        assert!(ran.echo.is_empty());
    }

    /// Review Focus 4: an empty line or standard input that ends stores nothing, and the echo is on again whenever it
    /// was turned off.
    #[test]
    fn share_login_refuses_an_empty_user_or_password_and_a_missing_line() {
        for (stdin, refusal, echo) in [
            (&b""[..], "no user name was given", &[][..]),
            (&b"\n"[..], "no user name was given", &[][..]),
            (&b"\r\n"[..], "no user name was given", &[][..]),
            (&b"user-sentinel\n"[..], "no password was given", &[false, true][..]),
            (&b"user-sentinel\n\n"[..], "no password was given", &[false, true][..]),
            (&b"user-sentinel\n\r\n"[..], "no password was given", &[false, true][..]),
        ] {
            let secrets = MemorySecrets::new();
            let ran = login(&["share-login", r"\\server\share"], stdin, &secrets);
            assert_eq!(ran.code, 1, "{stdin:?}");
            assert!(ran.err.ends_with(&format!("lazymkvctl share-login: {refusal}\n")), "{stdin:?}: {}", ran.err);
            assert_eq!(ran.echo, echo, "{stdin:?}");
            assert_eq!(secrets.get(r"share:\\server\share"), None, "{stdin:?}");
            printed_no_secret(&ran);
        }
    }

    /// OR-3: a store that refuses with 1312, as an elevated prompt's on the mini PC's build, says where to run it.
    #[test]
    fn share_login_says_where_to_run_it_when_the_store_refuses_with_1312() {
        let secrets = MemorySecrets::new();
        secrets.refuse_sets("Credential Manager refused the entry: no logon session (os error 1312)");
        let ran = login(&["share-login", r"\\server\share"], b"user-sentinel\npass sentinel\n", &secrets);
        assert_eq!(ran.code, 1);
        assert!(ran.err.ends_with(concat!(
            "lazymkvctl share-login: Credential Manager refused the entry: no logon session (os error 1312)\n",
            "lazymkvctl share-login: this prompt cannot store a login; run lazymkvctl share-login in a Command Prompt that is not elevated\n",
        )), "{}", ran.err);
        printed_no_secret(&ran);
        secrets.refuse_sets("Credential Manager refused the entry: other (os error 5)");
        let ran = login(&["share-login", r"\\server\share"], b"user-sentinel\npass sentinel\n", &secrets);
        assert!(ran.err.ends_with("lazymkvctl share-login: Credential Manager refused the entry: other (os error 5)\n"), "{}", ran.err);
    }

    /// Administrator protection: a raised window has a store of its own, which the engine does not read. So nothing is
    /// asked for and nothing is stored.
    #[test]
    fn share_login_refuses_before_it_asks_when_it_does_not_run_as_the_user() {
        let secrets = MemorySecrets::new();
        let stdin = b"user-sentinel\npass sentinel\n";
        let ran = login_as(false, &["share-login", r"\\server\share"], stdin, &secrets);
        assert_eq!((ran.code, ran.out.as_str()), (1, ""));
        assert_eq!(ran.err, concat!(
            "lazymkvctl share-login: this prompt cannot store a login; ",
            "run lazymkvctl share-login in a Command Prompt that is not elevated\n",
        ));
        assert_eq!(secrets.get(r"share:\\server\share"), None);
        assert!(ran.echo.is_empty());
        assert_eq!(ran.unread, stdin.len());
    }

    /// OR-3: Linux and macOS, and `run` without a vault, have no Credential Manager.
    #[test]
    fn share_login_without_a_vault_exits_4() {
        let scratch = Scratch::new("ctl-share-login-none");
        let ctx = Ctx::for_test(&scratch.0);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input: &[u8] = b"user-sentinel\npass sentinel\n";
        let argv = vec!["share-login".to_string(), r"\\server\share".to_string()];
        let code = run(&argv, Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false });
        assert_eq!((code, String::from_utf8(err).unwrap()), (4, format!("{NO_VAULT}\n")));
    }

    /// The command is listed among those lazymkvctl runs itself.
    #[test]
    fn share_login_is_in_the_usage() {
        let scratch = Scratch::new("ctl-share-login-usage");
        let ctx = Ctx::for_test(&scratch.0);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut input: &[u8] = b"";
        let argv = vec!["--help".to_string()];
        assert_eq!(run(&argv, Env { ctx: &ctx, connector: None, stdin: &mut input, out: &mut out, err: &mut err, interactive: false }), 0);
        assert!(String::from_utf8(out).unwrap().contains("\n  share-login SHARE\n"));
    }
}
