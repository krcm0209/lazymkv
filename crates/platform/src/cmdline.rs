//! The pieces of text a Windows process start is given besides its program: the command line that
//! `CommandLineToArgvW` splits back into the program and its arguments, the environment block of
//! `CREATE_UNICODE_ENVIRONMENT` (SC-2), and Explorer's command line, which Explorer splits by rules of its own
//! (RP-R20). Pure, so every system compiles and tests them; `win::user_start` and `win::app` use the first two.

/// The refusal of a NUL in the program or an argument: no command line can carry one.
const NUL_IN_LINE: &str = "a NUL in the program or an argument";
/// The refusal of a double quote in the program: its quotes are taken as they stand, with no escape.
const QUOTE_IN_PROGRAM: &str = "a double quote in the program";
/// The refusal of a double quote in the path Explorer is given: there is no escape for it there.
const QUOTE_IN_PATH: &str = "a double quote in the path";
/// The refusal of a slash in the path Explorer is given: its switches begin with one.
const SLASH_IN_PATH: &str = "a slash in the path";
/// The refusal of a line break in Explorer's command line.
const BREAK_IN_LINE: &str = "a line break in the program or the path";
/// The refusal of an empty variable name.
const EMPTY_NAME: &str = "an empty variable name";
/// The refusal of a variable name holding `=` or NUL.
const BAD_NAME: &str = "a variable name holding = or NUL";
/// The refusal of a variable value holding NUL.
const NUL_IN_VALUE: &str = "a variable value holding NUL";

/// The command line `CommandLineToArgvW` splits back into `program` and `args` (SC-2). The program is always quoted,
/// since the system takes the first item up to the next quote with no escape; an argument is quoted only when it is
/// empty or holds a space, a tab or a double quote. Inside quotes, a double quote is written as a backslash and the
/// quote, and the backslashes just before a double quote or the closing quote are doubled; every other backslash is
/// written as it stands. Err for a NUL anywhere, and for a double quote in the program. Def: the engine step's task 3.
/// Use: `win::user_start`, `win::app`.
pub fn windows_command_line(program: &str, args: &[String]) -> Result<String, &'static str> {
    if program.contains('\0') || args.iter().any(|arg| arg.contains('\0')) {
        return Err(NUL_IN_LINE);
    }
    if program.contains('"') {
        return Err(QUOTE_IN_PROGRAM);
    }
    let mut line = format!("\"{program}\"");
    for arg in args {
        line.push(' ');
        if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
            line.push_str(arg);
            continue;
        }
        line.push('"');
        let mut backslashes = 0;
        for c in arg.chars() {
            match c {
                '\\' => backslashes += 1,
                '"' => {
                    line.push_str(&"\\".repeat(backslashes * 2 + 1));
                    line.push('"');
                    backslashes = 0;
                }
                _ => {
                    line.push_str(&"\\".repeat(backslashes));
                    line.push(c);
                    backslashes = 0;
                }
            }
        }
        line.push_str(&"\\".repeat(backslashes * 2));
        line.push('"');
    }
    Ok(line)
}

/// How Explorer is to take a path (RP-R20).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InExplorer {
    /// Open the file in the program that opens its kind.
    Open,
    /// Show the file in its folder.
    ShowInFolder,
}

/// Explorer's whole command line for a path that `video_path` gave (RP-R20). Both are always quoted and taken as they
/// stand: in `/select,"<path>"` the quotes begin after the comma, which `windows_command_line` cannot write. Err for a
/// NUL, a line break or a double quote in either, and for a slash in the path, whatever was checked before.
pub fn explorer_line(explorer: &str, path: &str, how: InExplorer) -> Result<String, &'static str> {
    if explorer.contains('\0') || path.contains('\0') {
        return Err(NUL_IN_LINE);
    }
    if explorer.contains(['\r', '\n']) || path.contains(['\r', '\n']) {
        return Err(BREAK_IN_LINE);
    }
    if explorer.contains('"') {
        return Err(QUOTE_IN_PROGRAM);
    }
    if path.contains('"') {
        return Err(QUOTE_IN_PATH);
    }
    if path.contains('/') {
        return Err(SLASH_IN_PATH);
    }
    let before = match how {
        InExplorer::Open => "",
        InExplorer::ShowInFolder => "/select,",
    };
    Ok(format!("\"{explorer}\" {before}\"{path}\""))
}

/// The environment block of `pairs` (SC-2): `NAME=value` items in UTF-16, sorted by name without regard to ASCII case
/// (the name upper-cased by ASCII rules; equal names keep the order given), each ended by one NUL, the block by one
/// more. An empty list gives two NULs, as an empty block must end. Err for an empty name, a name holding `=` or NUL,
/// and a value holding NUL. Def: the engine step's task 3. Use: `win::user_start`.
pub fn windows_env_block(pairs: &[(String, String)]) -> Result<Vec<u16>, &'static str> {
    for (name, value) in pairs {
        if name.is_empty() {
            return Err(EMPTY_NAME);
        }
        if name.contains(['=', '\0']) {
            return Err(BAD_NAME);
        }
        if value.contains('\0') {
            return Err(NUL_IN_VALUE);
        }
    }
    let mut sorted: Vec<&(String, String)> = pairs.iter().collect();
    sorted.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    let mut block = Vec::new();
    for (name, value) in sorted {
        block.extend(format!("{name}={value}").encode_utf16());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

/// The variables of an environment block, as (name, value) in its order: what `windows_env_block` writes, and what
/// Windows itself makes. The block ends at its first empty entry, or where `block` does. A name may begin with `=`, as
/// Windows' own entries such as `=C:` do. An entry that is not Unicode or has no `=` after its name is left out.
/// Def: Administrator protection, task 3. Use: `win::user_start`.
pub fn read_env_block(block: &[u16]) -> Vec<(String, String)> {
    let entries = block.split(|&unit| unit == 0).take_while(|entry| !entry.is_empty());
    let read = |entry: &[u16]| {
        let equals = 1 + entry.iter().skip(1).position(|&unit| unit == u16::from(b'='))?;
        Some((String::from_utf16(&entry[..equals]).ok()?, String::from_utf16(&entry[equals + 1..]).ok()?))
    };
    entries.filter_map(read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_line_quotes_as_the_system_splits() {
        let line = |p: &str, a: &[&str]| windows_command_line(p, &a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(line(r"C:\bin\a.exe", &["plain"]).unwrap(), r#""C:\bin\a.exe" plain"#);
        let two_words = r#""C:\Program Files\a\a.exe" "two words""#;
        assert_eq!(line(r"C:\Program Files\a\a.exe", &["two words"]).unwrap(), two_words);
        assert_eq!(line(r"C:\bin\a.exe", &[""]).unwrap(), r#""C:\bin\a.exe" """#);
        assert_eq!(line(r"C:\bin\a.exe", &[r#"say "hi""#]).unwrap(), r#""C:\bin\a.exe" "say \"hi\"""#);
        assert_eq!(line(r"C:\bin\a.exe", &[r"C:\dir with space\"]).unwrap(), r#""C:\bin\a.exe" "C:\dir with space\\""#);
        assert_eq!(line(r"C:\bin\a.exe", &[r#"a\\"b"#]).unwrap(), r#""C:\bin\a.exe" "a\\\\\"b""#);
        assert_eq!(line(r"C:\bin\a.exe", &[r"back\slash"]).unwrap(), r#""C:\bin\a.exe" back\slash"#);
        assert!(line("C:\\bin\\a.exe", &["nul\0inside"]).is_err());
    }

    #[test]
    fn an_environment_block_is_sorted_and_ended_twice() {
        let block = windows_env_block(&[("b".into(), "2".into()), ("A".into(), "1".into())]).unwrap();
        assert_eq!(String::from_utf16(&block).unwrap(), "A=1\0b=2\0\0");
        assert!(windows_env_block(&[("".into(), "x".into())]).is_err());
        assert!(windows_env_block(&[("A=B".into(), "x".into())]).is_err());
        assert!(windows_env_block(&[("A".into(), "x\0y".into())]).is_err());
    }

    #[test]
    fn equal_names_keep_their_order_and_an_empty_block_still_ends_twice() {
        let block = windows_env_block(&[("path".into(), "2".into()), ("Path".into(), "1".into())]).unwrap();
        assert_eq!(String::from_utf16(&block).unwrap(), "path=2\0Path=1\0\0");
        assert_eq!(windows_env_block(&[]).unwrap(), [0, 0]);
        assert!(windows_command_line("C:\\bin\\a\"b.exe", &[]).is_err());
        assert_eq!(windows_command_line(r"C:\bin\a.exe", &[]).unwrap(), r#""C:\bin\a.exe""#);
        let tab = windows_command_line(r"C:\bin\a.exe", &["tab\there".into()]).unwrap();
        assert_eq!(tab, "\"C:\\bin\\a.exe\" \"tab\there\"");
    }

    #[test]
    fn an_environment_block_is_read_back_as_it_was_written() {
        let pairs = [("Path", r"C:\a;C:\b"), ("USERPROFILE", r"C:\Users\Jürgen"), ("X", "a=b"), ("Z", "")]
            .map(|(name, value)| (name.to_string(), value.to_string()));
        assert_eq!(read_env_block(&windows_env_block(&pairs).unwrap()), pairs);
        assert_eq!(read_env_block(&windows_env_block(&[]).unwrap()), []);
    }

    /// Windows' own entries begin with `=`. What comes after the end is not read, and what is not Unicode is left out.
    #[test]
    fn an_environment_block_from_windows_is_read_to_its_end() {
        let mut block: Vec<u16> = "=C:=C:\\x\0A=1\0".encode_utf16().collect();
        block.extend([u16::from(b'B'), u16::from(b'='), 0xD800, 0, 0]);
        block.extend("C=2\0\0".encode_utf16());
        let expected = [("=C:", r"C:\x"), ("A", "1")].map(|(name, value)| (name.to_string(), value.to_string()));
        assert_eq!(read_env_block(&block), expected);
    }

    #[test]
    fn explorer_gets_the_path_in_quotation_marks() {
        let explorer = r"C:\Windows\explorer.exe";
        let line = |path: &str, how| explorer_line(explorer, path, how);
        let open = line(r"D:\a,b\c.mkv", InExplorer::Open).unwrap();
        assert_eq!(open, r#""C:\Windows\explorer.exe" "D:\a,b\c.mkv""#);
        let show = line(r"D:\a,b\c.mkv", InExplorer::ShowInFolder).unwrap();
        assert_eq!(show, r#""C:\Windows\explorer.exe" /select,"D:\a,b\c.mkv""#);
        for how in [InExplorer::Open, InExplorer::ShowInFolder] {
            // Explorer reads a slash as the start of a switch.
            assert_eq!(line("D:/a/b.mkv", how), Err(SLASH_IN_PATH));
            for bad in ["\"", "\0", "\r", "\n"] {
                assert!(line(&format!(r"D:\a{bad}b.mkv"), how).is_err(), "{bad:?} in the path");
                let program = format!(r"C:\a{bad}b.exe");
                assert!(explorer_line(&program, r"D:\c.mkv", how).is_err(), "{bad:?} in the program");
            }
        }
    }
}
