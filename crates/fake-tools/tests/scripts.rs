//! The repository's PowerShell scripts and release files. A test parses a script or calls functions of it, on Windows
//! alone, or reads a file as text; no script is run as a whole.
//! Of `scripts/phase0`: `platform-ignored.ps1`, the desktop-session run of the platform's ignored tests (design part
//! 12.4; Task T3-25), is read and parsed on Windows. Read on every system and parsed on Windows are
//! `engine-ocr-trial.ps1`, the OCR trial's desktop-session steps (design part 10.9; pull request 5's Task 10);
//! `ocr-goldens.ps1`; pull request 6's sitting scripts `ffmpeg-check.ps1` and `worker-check.ps1` with the helper
//! functions they share, `check-common.ps1` (the review of pull request #21 (X13)); and `audio-levels.ps1`, for its two
//! roots (Task 5).
//! `packaging/release/archive.ps1` is parsed on Windows, and its download function is called there with made-up files.
//! `packaging/release/tree.ps1`, what a release tree holds, is read as text on every system; on Windows it is parsed
//! and its functions are called. The runtime file's text it writes, `packaging/release/fixtures/runtime.json`, is read
//! on every system. On Windows, the text it writes for the archive of the library sources is held to
//! `packaging/mkvmerge/fixtures/SOURCES.txt`.
//! `packaging/release/earlier.ps1`, which holds `packaging/release/retired.txt` against the earlier releases, is
//! parsed on Windows, and the two functions it judges with, which `tree.ps1` has, are called there. That both files are
//! there is checked on every system.
//! `packaging/installer/lazymkv.iss`, the script of the Setup file, is read as text on every system, and two words of
//! its code are held against `lazymkvctl setup` in `crates/ctl/src/setup/mod.rs`; on Windows its folders are held
//! against `tree.ps1`'s list. `packaging/installer/build.ps1`, which builds the Setup file, is parsed on Windows, and
//! so is `packaging/installer/install-test.ps1`, which tries the Setup file in the release's run; the parts that it
//! knows, and how it presses buttons and keys, are read on every system.
//! `packaging/release/assemble.ps1`, `packaging/release/smoke.ps1`, `.github/workflows/release.yml` and
//! `.github/workflows/mkvmerge-libraries.yml` are read as text on every system, and so is
//! `packaging/ffmpeg/build.sh`'s configure line. On Windows, the parts of the smoke run that look for a running
//! `lazymkv.exe` are called beside stand-ins for it. No test reads a file that CI deletes before it builds them
//! (`.github/scripts/scope.sh prune`).

use std::collections::BTreeSet;
use std::fs;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::atomic::{AtomicUsize, Ordering};

use lazymkv_core::check_text::CHECK_ROWS;
use lazymkv_tools::menu_run::runtime::{parse_runtime_file, Layout};

/// The errors Windows PowerShell 5.1's parser finds in the script at `path`, one per line; empty when it parses
/// (Ruling PF3-S25-26-6). PowerShell prints each error and exits with their count.
#[cfg(windows)]
fn parse_errors(path: &Path) -> String {
    let check = format!(
        "$t = $null; $e = $null; [void][System.Management.Automation.Language.Parser]::ParseFile('{}', [ref]$t, [ref]$e); \
         $e | ForEach-Object {{ $_.ToString() }}; exit $e.Count",
        path.display()
    );
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &check])
        .output()
        .expect("powershell starts");
    let errors = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if output.status.success() || !errors.is_empty() {
        return errors;
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    format!("powershell {} and printed no parse error: {}", output.status, stderr.trim())
}

/// `stem` followed by a suffix no other call of this test binary gives, for a temporary file or folder.
#[cfg(windows)]
fn unique(stem: &str) -> String {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |time| time.as_nanos());
    format!("{stem}-{}-{nanos}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// `text` with the temp folder's path written `<temp>` and each account SID (`S-1-5-21-` and its digits and hyphens)
/// written `<sid>`, for a failure's print, since the temp folder's path holds the account name (RP21; the round's final
/// review (W14)). The path is matched without its trailing separator, so a text holding it with one keeps that
/// separator after `<temp>`, and ignoring ASCII case, as Windows compares paths.
#[cfg(windows)]
fn redacted(text: &str) -> String {
    let temp = std::env::temp_dir().display().to_string();
    let temp = temp.trim_end_matches(['\\', '/']).to_ascii_lowercase();
    let mut without_temp = String::with_capacity(text.len());
    let mut last = 0;
    if !temp.is_empty() {
        // ASCII lowercasing keeps every byte offset, so the matches' offsets index `text` too.
        for (at, _) in text.to_ascii_lowercase().match_indices(&temp) {
            without_temp.push_str(&text[last..at]);
            without_temp.push_str("<temp>");
            last = at + temp.len();
        }
    }
    without_temp.push_str(&text[last..]);
    let prefix = "S-1-5-21-";
    let mut result = String::with_capacity(without_temp.len());
    let mut rest = without_temp.as_str();
    while let Some(at) = rest.find(prefix) {
        result.push_str(&rest[..at]);
        result.push_str("<sid>");
        let tail = &rest[at + prefix.len()..];
        rest = &tail[tail.find(|c: char| !c.is_ascii_digit() && c != '-').unwrap_or(tail.len())..];
    }
    result.push_str(rest);
    result
}

/// What `call` prints, trimmed, after the functions named `functions` of the script at `path` are dot-sourced alone
/// from its syntax tree (review round 1 of pull request 3, V13): nothing else in the script runs (Owner decision 3).
/// The snippet goes to a temporary .ps1 that Windows PowerShell 5.1 runs with `-File`; a call that fails panics with
/// what PowerShell printed, `redacted`.
#[cfg(windows)]
fn define_and_call(path: &Path, functions: &[&str], call: &str) -> String {
    let names = functions.iter().map(|name| format!("'{}'", name.replace('\'', "''"))).collect::<Vec<_>>().join(", ");
    // Windows PowerShell's own modules first: GitHub's windows-latest sets PSModulePath for PowerShell 7, whose
    // editions of the modules Windows PowerShell 5.1 then finds first and may not load
    // (CouldNotAutoloadMatchingModule). `Get-FileHash`, which archive.ps1's Get-Sha256 calls, comes from a module too.
    let snippet = format!(
        "$ErrorActionPreference = 'Stop'\r\n\
         $env:PSModulePath = \"$PSHOME\\Modules;$env:PSModulePath\"\r\n\
         $tokens = $null; $errors = $null\r\n\
         $ast = [System.Management.Automation.Language.Parser]::ParseFile('{script}', [ref]$tokens, [ref]$errors)\r\n\
         if ($errors.Count -gt 0) {{ throw \"the script does not parse: $($errors -join '; ')\" }}\r\n\
         $functionNames = @({functions})\r\n\
         $texts = @()\r\n\
         $isFunction = {{ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $functionNames -contains $node.Name }}\r\n\
         foreach ($definition in $ast.FindAll($isFunction, $true)) {{ $texts += $definition.Extent.Text }}\r\n\
         if ($texts.Count -ne $functionNames.Count) {{\r\n\
             throw \"the script holds $($texts.Count) of the $($functionNames.Count) definitions asked for\"\r\n\
         }}\r\n\
         . ([scriptblock]::Create($texts -join \"`r`n\"))\r\n\
         {call}\r\n",
        script = path.display().to_string().replace('\'', "''"),
        functions = names,
    );
    let file = std::env::temp_dir().join(format!("{}.ps1", unique("lazymkv-scripts")));
    // A byte order mark, so Windows PowerShell 5.1 reads the snippet as UTF-8 rather than in the system code page.
    fs::write(&file, format!("\u{feff}{snippet}")).expect("the snippet is written");
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(&file)
        .output()
        .expect("powershell starts");
    let _ = fs::remove_file(&file);
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    assert!(
        output.status.success(),
        "{}",
        redacted(&format!("powershell {}: {stdout}\n{}", output.status, String::from_utf8_lossy(&output.stderr).trim()))
    );
    stdout
}

/// Notes calls 8 and 13 (pull request 6's Task 4): the release job's assembly script and the zip's smoke script, which
/// the mini PC also runs under Windows PowerShell 5.1, `archive.ps1` and `tree.ps1`, files of functions that are
/// dot-sourced, the release job's `earlier.ps1`, and the installer's two scripts parse there without errors; none runs
/// here.
#[cfg(windows)]
#[test]
fn the_release_scripts_parse_without_errors() {
    let release = ["assemble.ps1", "smoke.ps1", "archive.ps1", "tree.ps1", "earlier.ps1"].map(release_file);
    let installer = ["build.ps1", "install-test.ps1"].map(installer_file);
    for path in release.into_iter().chain(installer) {
        let name = path.display();
        let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        assert!(text.is_ascii(), "{name}: PowerShell 5.1 reads a file with no byte order mark in the system code page");
        let errors = parse_errors(&path);
        assert!(errors.is_empty(), "{name}: {errors}");
    }
}

/// `archive.ps1`'s `Get-Pinned` takes a kept copy with the right bytes without asking the address, which nothing
/// answers here; it passes over a copy with other bytes; and it refuses a download with other bytes, copies or not.
#[cfg(windows)]
#[test]
fn a_pinned_file_comes_from_a_good_kept_copy_or_from_its_address() {
    let folder = std::env::temp_dir().join(unique("lazymkv-pinned"));
    let kept = folder.join("kept");
    fs::create_dir_all(&kept).expect("the folders are made");
    fs::write(folder.join("good"), "the pinned file").expect("the pinned file is written");
    fs::write(folder.join("other"), "another file").expect("the other file is written");
    let call = format!(
        "$folder = '{folder}'\r\n\
         $env:LAZYMKV_DOWNLOADS = \"$folder\\kept\"\r\n\
         $address = ([Uri]\"$folder\\good\").AbsoluteUri\r\n\
         $other = ([Uri]\"$folder\\other\").AbsoluteUri\r\n\
         $sha256 = Get-Sha256 \"$folder\\good\"\r\n\
         function Show($name) {{ \"$name=$([IO.File]::ReadAllText(\"$folder\\$name\"))\" }}\r\n\
         Copy-Item \"$folder\\good\" \"$folder\\kept\\$sha256\"\r\n\
         Get-Pinned 'http://127.0.0.1:9/good' $sha256 \"$folder\\copied\" 6> $null; Show 'copied'\r\n\
         Copy-Item \"$folder\\other\" \"$folder\\kept\\$sha256\" -Force\r\n\
         Get-Pinned $address $sha256 \"$folder\\fetched\" 6> $null; Show 'fetched'\r\n\
         try {{ Get-Pinned $other $sha256 \"$folder\\refused\" 6> $null; 'accepted' }}\r\n\
         catch {{ \"refused=$($_.Exception.Message -like '*not the pinned*')\" }}",
        folder = quoted(&folder),
    );
    let printed = define_and_call(&release_file("archive.ps1"), &["Get-Sha256", "Get-Pinned"], &call);
    let _ = fs::remove_dir_all(&folder);
    assert_eq!(
        printed.lines().map(str::trim).collect::<Vec<_>>(),
        ["copied=the pinned file", "fetched=the pinned file", "refused=True"]
    );
}

/// Design part 12.4, Task T3-25: the script that runs one module's platform tests, its ignored ones included, in the
/// owner's desktop session through `job.sh`. A parse error there would show only after a wait and a disc cue (Ruling
/// T3-25-h).
#[cfg(windows)]
#[test]
fn the_platform_ignored_script_parses_and_runs_one_session_of_platform_tests() {
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\scripts\phase0\platform-ignored.ps1");
    let text = fs::read_to_string(&script).unwrap_or_else(|error| panic!("{}: {error}", script.display()));
    assert!(text.is_ascii(), "Windows PowerShell 5.1 reads a file without a byte order mark in the system code page");
    let errors = parse_errors(&script);
    assert!(errors.is_empty(), "{errors}");
    for line in [
        "[Parameter(Mandatory)][string]$Filter",
        r#"$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path""#,
        r"$env:CARGO_TARGET_DIR = 'C:\lazymkv\target'",
        "$env:LAZYMKV_TEST_DRIVE = $Drive",
        "$env:LAZYMKV_TEST_SHARE_ROOT = $ShareRoot",
        // Review round 1 of pull request 3 (R3): win::creds itself, as Owner decision 8's job passes it, sets the vault.
        "$env:LAZYMKV_TEST_VAULT = if ($Filter -match '^win::creds(::|$)') { '1' } else { '' }",
        "\"platform-ignored: filter $Filter, drive '$Drive', share root '$ShareRoot', vault '$env:LAZYMKV_TEST_VAULT'\"",
        r"Set-Location 'C:\lazymkv\src'",
        r#"cmd /c "cargo test -p lazymkv-platform --locked -- --include-ignored --test-threads=1 --nocapture $Filter 2>&1""#,
    ] {
        assert!(text.contains(line), "platform-ignored.ps1 lacks: {line}");
    }
    assert!(!text.contains("ScheduledTask"), "the script registers nothing; run-interactive.ps1 does");
}

/// Design part 10.9 (Rulings T5-R45, T5-R62): the OCR trial's desktop-session script reads the rows from
/// trial-tracks.txt, lets a slug or a label reach only a path or a check, sets RTEN_NUM_THREADS=3 for arm R' alone and
/// runs no build. It is read here, and parsed on Windows; it never runs in a test.
#[test]
fn the_engine_ocr_trial_script_parses_sets_rten_num_threads_for_rows_and_prints_numbers_only() {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("scripts").join("phase0").join("engine-ocr-trial.ps1");
    let text = fs::read_to_string(&script).unwrap_or_else(|error| panic!("{}: {error}", script.display()));
    for needle in [
        "[Parameter(Mandatory)][ValidateSet('inventory', 'read', 'rows', 'compare', 'f3')][string]$Step",
        r#"$Tracks = "$P0\trial-tracks.txt""#,
        "$ClearMax = 64",
        "$env:RTEN_NUM_THREADS = '3'",
        "Remove-Item Env:RTEN_NUM_THREADS",
        "'--clear-max', [string]$ClearMax",
        "subs-ocr-engine",
        "Assert-Quiet",
        "'RESULT ok'",
    ] {
        assert!(text.contains(needle), "engine-ocr-trial.ps1 lacks: {needle}");
    }
    let code: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.starts_with('#')).collect();
    for absent in ["cargo build", "cargo test", "cargo run", "write-host", "ocrs-trial.exe", "makemkvcon64.exe"] {
        assert!(!code.iter().any(|line| line.to_ascii_lowercase().contains(absent)), "engine-ocr-trial.ps1 runs or prints {absent}");
    }
    let allowed = [
        "[string]$Slug = ''", "[string]$Label = ''", "if ($Slug -and ", "if ($Label -and ", "$rows += [pscustomobject]@{",
        "$rec = ", "$text = ", "$engineOut = ", "$title = @(", "$f3Dir = ",
    ];
    for line in code.iter().filter(|line| {
        let lower = line.to_ascii_lowercase();
        lower.contains("slug") || lower.contains("label")
    }) {
        assert!(allowed.iter().any(|start| line.starts_with(start)), "a slug or a label reaches more than a path or a check: {line}");
    }
    #[cfg(windows)]
    {
        assert!(text.is_ascii(), "Windows PowerShell 5.1 reads a file without a byte order mark in the system code page");
        let errors = parse_errors(&script);
        assert!(errors.is_empty(), "{errors}");
    }
}

/// A scratch folder below the temp folder, removed on drop.
#[cfg(windows)]
struct Scratch(PathBuf);

#[cfg(windows)]
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// `path` as a single-quoted PowerShell string's content.
#[cfg(windows)]
fn quoted(path: &Path) -> String {
    path.display().to_string().replace('\'', "''")
}

/// A program that runs as `lazymkv.exe` in `folder`: a copy of Windows' command prompt, which waits for its input. A
/// drop ends it and waits for its end, so that the folder can be removed.
#[cfg(windows)]
struct StandInApp(std::process::Child);

#[cfg(windows)]
impl StandInApp {
    fn start(folder: &Path) -> StandInApp {
        fs::create_dir_all(folder).expect("the stand-in's folder is made");
        let program = folder.join("lazymkv.exe");
        let windows = std::env::var_os("SystemRoot").expect("Windows names its folder");
        fs::copy(Path::new(&windows).join(r"System32\cmd.exe"), &program).expect("the stand-in is copied");
        let child = std::process::Command::new(&program)
            .args(["/d", "/q", "/k"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("the stand-in starts");
        StandInApp(child)
    }

    fn runs(&mut self) -> bool {
        self.0.try_wait().expect("the stand-in can be asked").is_none()
    }
}

#[cfg(windows)]
impl Drop for StandInApp {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A fresh scratch folder and its path in the long form, without the `\\?\` of `canonicalize`: the temp folder's own
/// path can be a short one, which a running program's path would not have to match.
#[cfg(windows)]
fn long_scratch(stem: &str) -> (Scratch, PathBuf) {
    let scratch = Scratch(std::env::temp_dir().join(unique(stem)));
    fs::create_dir(&scratch.0).expect("the scratch folder is made");
    let long = fs::canonicalize(&scratch.0).expect("the folder has a long path").display().to_string();
    let long = PathBuf::from(long.strip_prefix(r"\\?\").unwrap_or(&long));
    (scratch, long)
}

/// Pull request 5's Task 11 (design part 10.4; notes calls 7 and 24; T5-R45): the desktop-session run of the decoder
/// goldens sets the four variables crates/ocr/tests/goldens.rs reads and starts only the test program it is given,
/// never cargo, since each scripts/box.sh call replaces C:\lazymkv\src under a running job. Read on every system and
/// parsed on Windows; never run.
#[test]
fn the_ocr_goldens_script_parses_sets_its_four_variables_and_runs_no_cargo() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("scripts").join("phase0").join("ocr-goldens.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(text.is_ascii(), "Windows PowerShell 5.1 reads a file without a byte order mark in the system code page");
    for line in [
        "[Parameter(Mandatory)][string]$Exe",
        r". C:\lazymkv\src\scripts\phase0\env.ps1",
        r"$Tracks = 'C:\lazymkv\phase0\trial-tracks.txt'",
        r"if ($Exe -notlike 'C:\lazymkv\target\release\deps\goldens-*.exe')",
        "$env:LAZYMKV_EVIDENCE = $Recordings",
        "$env:LAZYMKV_OCR_TEXT = $TuningData",
        "$env:LAZYMKV_OCR_TRACKS = $Tracks",
        "$env:LAZYMKV_OCR_STAGING = $Staging",
        r#"cmd /c "$Exe --test-threads=1 --nocapture 2>&1""#,
        "'RESULT ok'",
    ] {
        assert!(text.contains(line), "ocr-goldens.ps1 lacks: {line}");
    }
    for line in text.lines().filter(|line| !line.trim_start().starts_with('#')) {
        assert!(!line.contains("cargo"), "ocr-goldens.ps1 runs cargo: {line}");
    }
    assert!(!text.contains("ScheduledTask"), "the script registers nothing; run-interactive.ps1 does");
    #[cfg(windows)]
    {
        let errors = parse_errors(&path);
        assert!(errors.is_empty(), "{errors}");
    }
}

/// A script of scripts/phase0 and its text.
fn phase0_script(name: &str) -> (PathBuf, String) {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let path = root.join("scripts").join("phase0").join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    (path, text)
}

/// The lines of a PowerShell or shell script that are code: trimmed, neither empty nor a `#` comment.
fn code_lines(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect()
}

/// Notes call 12 (a), Rulings T6-R12 and T6-R13 (pull request 6's Task 5): the FFmpeg check prints its eight kinds of
/// line in the brief's order, and no name. The film's folder name is held in `$film`, and the rule is textual: every
/// `$film` in the code is either its one assignment (`$film = $found[0].folder`), the `-Slug $film` argument of the
/// call of audio-levels.ps1, or comes right after a backslash, that is a path segment inside a path string such as
/// `"$Recordings\$film\$Label"`; and no line holding `$film` throws, fails a part or writes. So `"levels: $film"`,
/// `"$($film)"`, `$name = $film` and `Stop-Part "...\$film"` all fail here. The one call of audio-levels.ps1 passes
/// `-RecordingsRoot` and `-TuningRoot` under `-Work` and no `-Force`. Read on every system, parsed on Windows; never
/// run.
#[test]
fn the_ffmpeg_check_script_parses_and_prints_no_name() {
    let (path, text) = phase0_script("ffmpeg-check.ps1");
    assert!(text.is_ascii(), "Windows PowerShell 5.1 reads a file without a byte order mark in the system code page");
    let stems = [
        "'hashes: not checked (the installed build)'",
        "\"hashes: $(Get-Same $same)\"",
        "\"levels: $($names.Count) series files, $equal equal, $different different; streamhash $(Get-Same $hash); \"",
        "\"proxy: $tracks tracks, packet hashes $(Get-Same $same)\"",
        "\"listing: $audio audio streams, $audioKeys differing keys; other streams: $otherKeys differing keys$named\"",
        "\"packets row ${r}: $(Get-Same $same)\"",
        "\"corpus copy: $($files.Count) files, $bytes bytes\"",
        "@{ key = 'golden'; line = 'golden check'; exits = @(0) }",
        "@{ key = 'retune'; line = 'retune'; exits = @(0, 1, 3) }",
        "\"$($part.line): $word; exit $($exits[$before]) then $($exits[$after])\"",
        "'RESULT ok'",
        "\"RESULT FAILED: $($failures -join '; ')\"",
    ];
    let mut last = 0;
    for stem in stems {
        let found = text[last..].find(stem);
        last += found.unwrap_or_else(|| panic!("ffmpeg-check.ps1 lacks, after the lines before it in order: {stem}"));
    }
    for line in ["'hashes: not run'", "'levels: not run'", "'proxy: not run'", "'listing: not run'",
        "\"packets row ${r}: not run\"", "'corpus copy: not run'", "\"$($part.line): not run\""] {
        assert!(text.contains(line), "ffmpeg-check.ps1 lacks: {line}");
    }

    let code = code_lines(&text);
    let mut uses = 0;
    for line in code.iter().filter(|line| line.contains("$film")) {
        for writer in ["Stop-Part", "Add-Failure", "throw", "Write-", "Out-File", "Set-Content"] {
            assert!(!line.contains(writer), "a line holding the film's folder name calls {writer}: {line}");
        }
        for (at, _) in line.match_indices("$film") {
            uses += 1;
            let before = &line[..at];
            let ok = before.ends_with('\\')
                || before.ends_with("-Slug ")
                || (at == 0 && *line == "$film = $found[0].folder");
            assert!(ok, "the film's folder name reaches more than a path: {line}");
        }
    }
    assert!(uses >= 8, "ffmpeg-check.ps1 uses $film {uses} times; the rule above checked nothing");
    assert_eq!(code.iter().filter(|line| line.contains("$found[0].folder")).count(), 1, "the film's name is read once");

    let calls: Vec<usize> =
        code.iter().enumerate().filter(|(_, line)| line.contains("& $LevelsScript")).map(|(i, _)| i).collect();
    assert_eq!(calls.len(), 1, "ffmpeg-check.ps1 calls audio-levels.ps1 {} times, not once", calls.len());
    let mut call = String::new();
    for line in &code[calls[0]..] {
        call.push_str(line.trim_end_matches('`'));
        call.push(' ');
        if !line.ends_with('`') {
            break;
        }
    }
    for part in ["-Slug $film -Label $Label -Main $main -Cand $cands", r#"-RecordingsRoot "$Work\recordings""#,
        r#"-TuningRoot "$Work\dataset""#] {
        assert!(call.contains(part), "the call of audio-levels.ps1 lacks {part}: {call}");
    }
    assert!(!call.contains("-Force"), "the call of audio-levels.ps1 passes -Force: {call}");
    let named: Vec<&&str> = code.iter().filter(|line| line.contains("audio-levels.ps1")).collect();
    assert_eq!(named, [&r"$LevelsScript = 'C:\lazymkv\src\scripts\phase0\audio-levels.ps1'"], "one path to it");
    #[cfg(windows)]
    {
        let errors = parse_errors(&path);
        assert!(errors.is_empty(), "{errors}");
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// Notes call 11, Ruling T6-R15 (pull request 6's Task 5): the worker check's output lines name the row only, and it
/// never writes into the trial's kept output. Output is textual here: a code line that starts with a quote and does not
/// continue the line before it (which ends with a comma, an opening bracket, a plus, a pipe or a backtick) is a bare
/// string, so printed, and must start `'RESULT ok'` or `"RESULT FAILED: `; a line that is one variable alone is printed
/// too and must be one of the four line variables, which are assigned only strings starting `"row ${Row}: `. The one
/// exception is named: the sampler job's `$peak`; the values of the helpers it shares with the FFmpeg check are
/// check-common.ps1's, tested below (the review of pull request #21 (X13)). The kept output: `subs-ocr-engine` is named
/// in `$engineOut` only, `$engineOut` reaches only `$kept`, `$kept` is only tested and read, and no line that copies,
/// moves or writes names any of the three. Read on every system, parsed on Windows; never run.
#[test]
fn the_worker_check_script_parses_names_rows_only_and_never_writes_the_trials_kept_output() {
    let (path, text) = phase0_script("worker-check.ps1");
    assert!(text.is_ascii(), "Windows PowerShell 5.1 reads a file without a byte order mark in the system code page");
    let code = code_lines(&text);
    let lines = ["$shaLine", "$runLine", "$peakLine", "$recordsLine"];
    let returns = ["$peak"];
    let mut printed = Vec::new();
    for (i, line) in code.iter().enumerate() {
        let continues = i > 0 && ['+', ',', '(', '|', '`'].iter().any(|end| code[i - 1].ends_with(*end));
        if (line.starts_with('"') || line.starts_with('\'')) && !continues {
            assert!(line.starts_with("'RESULT ok'") || line.starts_with("\"RESULT FAILED: "), "an output line: {line}");
            printed.push(*line);
        }
        let alone = line.len() > 1 && line.starts_with('$') && line[1..].chars().all(|c| c.is_ascii_alphanumeric());
        if alone && !returns.contains(line) {
            assert!(lines.contains(line), "an output line that is not one of the four: {line}");
            printed.push(*line);
        }
        for name in lines {
            if let Some(value) = line.strip_prefix(&format!("{name} = ")) {
                assert!(value.starts_with("\"row ${Row}: "), "{name} gets a line that does not name the row: {line}");
            }
        }
    }
    let mut expected: Vec<&str> = lines.to_vec();
    expected.extend(["'RESULT ok'", "\"RESULT FAILED: $($failures -join '; ')\""]);
    assert_eq!(printed, expected, "worker-check.ps1 prints the four row lines, then its RESULT line");
    for absent in ["Write-Host", "Write-Output"] {
        assert!(!code.iter().any(|line| line.contains(absent)), "worker-check.ps1 calls {absent}");
    }

    let kept = ["subs-ocr-engine", "$engineOut", "$kept"];
    let writers =
        ["Copy-Item", "Copy-Checked", "Set-Content", "Out-File", "WriteAll", "Move-Item", "New-Item", "Add-Content"];
    for line in &code {
        if writers.iter().any(|writer| line.contains(writer)) {
            assert!(!kept.iter().any(|name| line.contains(name)), "a line writes into the kept output: {line}");
        }
    }
    let users = |name: &str| code.iter().copied().filter(|line| line.contains(name)).collect::<Vec<&str>>();
    let named = r#"$engineOut = "$TuningData\$($track.slug)\$($track.label)\subs-ocr-engine""#;
    assert_eq!(users("subs-ocr-engine"), [named]);
    assert_eq!(users("$engineOut"), [
        named,
        r#"$kept = "$engineOut\sub-$n.ocr.jsonl""#,
    ]);
    assert_eq!(users("$kept"), [
        r#"$kept = "$engineOut\sub-$n.ocr.jsonl""#,
        "if (-not (Test-Path -LiteralPath $kept -PathType Leaf)) {",
        "$two = @(Get-RecordLines $kept)",
    ]);
    for needle in [r#"-replace ',"ms":\{[^{}]*\}\}$', '}'"#, "PeakPagedMemorySize64", "Start-Sleep -Milliseconds 500",
        "Assert-Quiet", "Get-FileHash -LiteralPath $worker -Algorithm SHA256"] {
        assert!(text.contains(needle), "worker-check.ps1 lacks: {needle}");
    }
    #[cfg(windows)]
    {
        let errors = parse_errors(&path);
        assert!(errors.is_empty(), "{errors}");
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// The review of pull request #21 (X13): the five helpers the FFmpeg check and the worker check share are one copy, in
/// check-common.ps1. The rules are textual, as above: its unindented code lines only open or close the five
/// functions' definitions, each defined once; its only bare output lines are the functions' values, Get-Reason's text,
/// Invoke-Recorded's `$LASTEXITCODE` and Get-TrialRows' `$rows`; and it calls nothing that prints, copies, moves or
/// writes. Each of the two scripts dot-sources it exactly once, by its absolute path, on the code line right after
/// `$ErrorActionPreference = 'Stop'` and so before its first call of any of the five, still creates the `$failures`
/// list Add-Failure fills, and defines none of the five itself. Read on every system, parsed on Windows; never run.
#[test]
fn the_check_helpers_are_one_copy_both_checks_dot_source_and_print_and_write_nothing() {
    let (path, text) = phase0_script("check-common.ps1");
    assert!(text.is_ascii(), "Windows PowerShell 5.1 reads a file without a byte order mark in the system code page");
    let functions = ["Add-Failure", "Stop-Part", "Get-Reason", "Invoke-Recorded", "Get-TrialRows"];
    let mut defined = Vec::new();
    for line in text.lines().filter(|line| !line.is_empty() && !line.starts_with([' ', '\t', '#'])) {
        match line.strip_prefix("function ") {
            Some(rest) => defined.push(rest.split(['(', ' ']).next().unwrap_or(rest)),
            None => assert_eq!(line, "}", "check-common.ps1 runs more than its functions' definitions: {line}"),
        }
    }
    assert_eq!(defined, functions, "check-common.ps1 defines the five helpers, each once");
    let code = code_lines(&text);
    let mut printed = Vec::new();
    for (i, line) in code.iter().enumerate() {
        let continues = i > 0 && ['+', ',', '(', '|', '`'].iter().any(|end| code[i - 1].ends_with(*end));
        let quoted = (line.starts_with('"') || line.starts_with('\'')) && !continues;
        let alone = line.len() > 1 && line.starts_with('$') && line[1..].chars().all(|c| c.is_ascii_alphanumeric());
        if quoted || alone {
            printed.push(*line);
        }
    }
    assert_eq!(printed.len(), 3, "check-common.ps1's bare output lines are its three functions' values: {printed:?}");
    assert!(printed[0].starts_with("\"an error of type "), "Get-Reason's text is not the first: {}", printed[0]);
    assert_eq!(printed[1..], ["$LASTEXITCODE", "$rows"], "Invoke-Recorded's and Get-TrialRows' values");
    for command in
        ["Write-Host", "Write-Output", "Out-File", "Set-Content", "Copy-Item", "Move-Item", "New-Item", "Remove-Item"]
    {
        let lower = command.to_ascii_lowercase();
        let calls = code.iter().any(|line| line.to_ascii_lowercase().contains(&lower));
        assert!(!calls, "check-common.ps1 calls {command}");
    }

    let source = r". C:\lazymkv\src\scripts\phase0\check-common.ps1";
    for name in ["ffmpeg-check.ps1", "worker-check.ps1"] {
        let (_, script) = phase0_script(name);
        let code = code_lines(&script);
        let named: Vec<usize> =
            code.iter().enumerate().filter(|(_, line)| line.contains("check-common.ps1")).map(|(i, _)| i).collect();
        assert_eq!(named.len(), 1, "{name} names check-common.ps1 on {} code lines, not one", named.len());
        let at = named[0];
        assert_eq!(code[at], source, "{name} does not dot-source check-common.ps1 by its absolute path");
        let preference = code
            .iter()
            .position(|line| *line == "$ErrorActionPreference = 'Stop'")
            .unwrap_or_else(|| panic!("{name} sets no error preference"));
        assert_eq!(at, preference + 1, "{name} dot-sources check-common.ps1 elsewhere than right after its preference");
        assert!(
            code.contains(&"$failures = New-Object System.Collections.ArrayList"),
            "{name} does not create the list Add-Failure fills"
        );
        for function in functions {
            let definition = format!("function {}", function.to_ascii_lowercase());
            assert!(
                !code.iter().any(|line| line.to_ascii_lowercase().contains(&definition)),
                "{name} still defines {function}"
            );
            let first = code
                .iter()
                .position(|line| line.contains(function))
                .unwrap_or_else(|| panic!("{name} never calls {function}"));
            assert!(first > at, "{name} calls {function} before it dot-sources check-common.ps1");
        }
    }
    #[cfg(windows)]
    {
        let errors = parse_errors(&path);
        assert!(errors.is_empty(), "{errors}");
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// Ruling T6-R12 (pull request 6's Task 5): audio-levels.ps1's two optional roots are declared empty in its param
/// block and, on the two lines right after the dot-source of env.ps1 (which sets $Recordings and $TuningData), each
/// replaces its variable only when given; nothing else assigns either variable or reads either root, so without them
/// the script behaves as before. Read on every system, parsed on Windows; never run.
#[test]
fn audio_levels_takes_its_two_roots_only_when_given() {
    let (path, text) = phase0_script("audio-levels.ps1");
    assert!(text.is_ascii(), "Windows PowerShell 5.1 reads a file without a byte order mark in the system code page");
    assert!(text.contains("T6-R12"), "the header names the ruling");
    let code = code_lines(&text);
    let start = code.iter().position(|line| *line == "param(").expect("a param block");
    let end = start + code[start..].iter().position(|line| *line == ")").expect("the param block ends");
    for declared in ["[string]$RecordingsRoot = ''", "[string]$TuningRoot = ''"] {
        assert!(code[start..end].iter().any(|line| line.trim_end_matches(',') == declared), "param lacks {declared}");
    }
    let source = code.iter().position(|line| *line == r". C:\lazymkv\src\scripts\phase0\env.ps1").expect("env.ps1");
    assert!(source > end, "env.ps1 is dot-sourced after the param block");
    let replaces =
        ["if ($RecordingsRoot) { $Recordings = $RecordingsRoot }", "if ($TuningRoot) { $TuningData = $TuningRoot }"];
    assert_eq!(code[source + 1..source + 3], replaces, "the two roots replace their variables right after env.ps1");
    for line in &code {
        if replaces.contains(line) {
            continue;
        }
        for name in ["$Recordings =", "$TuningData =", "$RecordingsRoot", "$TuningRoot"] {
            assert!(!line.contains(name) || line.starts_with("[string]$"), "audio-levels.ps1 also uses {name}: {line}");
        }
    }
    #[cfg(windows)]
    {
        let errors = parse_errors(&path);
        assert!(errors.is_empty(), "{errors}");
    }
    #[cfg(not(windows))]
    let _ = path;
}

/// A file under `packaging/release`.
fn release_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("packaging").join("release").join(name)
}

/// A file under `packaging/installer`.
fn installer_file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("packaging").join("installer").join(name)
}

/// The release's smoke test asks for rows of the self-test by name. A name the engine no longer gives would fail the
/// release's dry run, on Windows, and no test of ours runs that script. Read on every system, as text.
#[test]
fn every_row_the_smoke_test_looks_for_is_one_of_the_self_tests() {
    let text = fs::read_to_string(release_file("smoke.ps1")).expect("smoke.ps1");
    let rows: Vec<&str> = code_lines(&text)
        .into_iter()
        .filter_map(|line| line.split_once("[pscustomobject]@{ Name = '"))
        .filter_map(|(_, rest)| rest.split_once('\'').map(|(name, _)| name))
        .collect();
    assert!(rows.contains(&"ffprobe") && rows.contains(&"menu_java"), "{rows:?}");
    for row in rows {
        assert!(CHECK_ROWS.contains(&row), "the self-test has no row {row}");
    }
}

/// MR4-R7: the runtime file's text for made-up values, which the writer's test below compares byte for byte: line
/// feeds alone, no byte order mark, one line feed at the end, and the design's keys and names, the two archives named
/// for `packaging/tools.json`'s libbluray.
#[test]
fn the_runtime_files_text_is_the_designs() {
    let read = |path: PathBuf| fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let bytes = read(release_file("fixtures/runtime.json"));
    assert!(!bytes.contains(&b'\r'), "a carriage return");
    assert!(!bytes.starts_with(&[0xef, 0xbb, 0xbf]), "a byte order mark");
    assert!(bytes.ends_with(b"}\n"), "not one line feed at the end");

    let manifest = read(release_file("../tools.json"));
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).expect("tools.json is JSON");
    let version = manifest["menu_runtime"]["libbluray"]["version"].as_str().expect("libbluray's version");
    let expected = serde_json::json!({
        "form": "lazymkv menu runtime v2",
        "result": "last-line",
        "driver": "menu-drive.exe",
        "libbluray": version,
        "files": {
            "menu-drive.exe": "1".repeat(64),
            format!("java/libbluray-j2se-{version}.jar"): "2".repeat(64),
            format!("java/libbluray-awt-j2se-{version}.jar"): "3".repeat(64),
        },
    });
    let text: serde_json::Value = serde_json::from_slice(&bytes).expect("the fixture is JSON");
    assert_eq!(text, expected);
}

/// MR4-R7, from the reader's side: the menu tool's reader takes the text that the release's writer is held to, and
/// finds in it the driver, libbluray's version and the three files with their values.
#[test]
fn the_menu_tool_reads_the_runtime_file_a_release_writes() {
    let path = release_file("fixtures/runtime.json");
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let file = parse_runtime_file(&bytes, &path).expect("the reader takes the fixture");
    assert_eq!(file.layout, Layout::V2);
    assert_eq!(file.driver, "menu-drive.exe");
    assert_eq!(file.libbluray.as_deref(), Some("1.5.0"));
    let files: Vec<(&str, &str)> = file.files.iter().map(|(name, hash)| (name.as_str(), hash.as_str())).collect();
    let (driver, player, windows) = ("1".repeat(64), "2".repeat(64), "3".repeat(64));
    assert_eq!(files, [
        ("java/libbluray-awt-j2se-1.5.0.jar", windows.as_str()),
        ("java/libbluray-j2se-1.5.0.jar", player.as_str()),
        ("menu-drive.exe", driver.as_str()),
    ]);
}

/// MR4-R7: what `Get-RuntimeText` writes is the fixture, byte for byte. PowerShell compares the bytes itself, since
/// `define_and_call` trims what is printed, which would hide the last line feed.
#[cfg(windows)]
#[test]
fn the_assembly_writes_the_runtime_file_byte_for_byte() {
    let call = format!(
        "$text = Get-RuntimeText '1.5.0' @(('1' * 64), ('2' * 64), ('3' * 64))\r\n\
         $have = [Convert]::ToBase64String((New-Object System.Text.UTF8Encoding -ArgumentList $false).GetBytes($text))\r\n\
         $want = [Convert]::ToBase64String([IO.File]::ReadAllBytes('{fixture}'))\r\n\
         if ($have -ceq $want) {{ 'equal' }} else {{ 'differ: ' + $have }}",
        fixture = quoted(&release_file("fixtures/runtime.json")),
    );
    let output = define_and_call(&release_file("tree.ps1"), &["Get-RuntimeText", "Get-RuntimeNames"], &call);
    assert_eq!(output, "equal");
}

/// `Get-RuntimeText` refuses a count of hashes other than three, a value that is not 64 lower-case hex digits, and a
/// version that is not digits and dots or is longer than 16 characters.
#[cfg(windows)]
#[test]
fn the_runtime_files_writer_refuses_a_wrong_value() {
    let call = "$a = '1' * 64; $b = '2' * 64; $c = '3' * 64; $upper = 'A' * 64\r\n\
                try { Get-RuntimeText '1.5.0' @($a, $b) | Out-Null; 'two: returned' } catch { 'two: ' + $_.Exception.Message }\r\n\
                try { Get-RuntimeText '1.5.0' @($a, $upper, $c) | Out-Null; 'upper: returned' } catch { 'upper: ' + $_.Exception.Message }\r\n\
                try { Get-RuntimeText '1.5.0-rc1' @($a, $b, $c) | Out-Null; 'version: returned' } catch { 'version: ' + $_.Exception.Message }\r\n\
                try { Get-RuntimeText '1.1.1.1.1.1.1.1.1' @($a, $b, $c) | Out-Null; 'long: returned' } catch { 'long: ' + $_.Exception.Message }";
    let output = define_and_call(&release_file("tree.ps1"), &["Get-RuntimeText", "Get-RuntimeNames"], call);
    assert_eq!(
        output.lines().map(str::trim).collect::<Vec<_>>(),
        [
            "two: the runtime file takes three SHA-256 values, not 2".to_owned(),
            format!("upper: '{}' is not a SHA-256 in lower-case hex", "A".repeat(64)),
            "version: '1.5.0-rc1' is not a libbluray version".to_owned(),
            "long: '1.1.1.1.1.1.1.1.1' is not a libbluray version".to_owned(),
        ]
    );
}

/// MR4-R8: a release tree's 37 files, in ordinal order: 7 in `bin\`, 3 in `resources\`, 4 in `menu-runtime\`, 23 in
/// `licenses\`, none of them a test program.
#[cfg(windows)]
#[test]
fn the_release_list_holds_thirty_seven_files() {
    let output = define_and_call(
        &release_file("tree.ps1"),
        &["Get-ReleaseFiles", "Get-RuntimeNames"],
        "Get-ReleaseFiles '1.5.0'",
    );
    let files = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(files.len(), 37, "{output}");
    for (folder, count) in [(r"bin\", 7), (r"resources\", 3), (r"menu-runtime\", 4), (r"licenses\", 23)] {
        assert_eq!(files.iter().filter(|file| file.starts_with(folder)).count(), count, "{folder}: {output}");
    }
    let mut ordered = files.clone();
    ordered.sort_unstable();
    ordered.dedup();
    assert_eq!(files, ordered, "not in ordinal order, each path once");
    assert!(files.contains(&r"licenses\mkvmerge-libraries.txt"), "{output}");
    assert!(files.iter().all(|file| !file.to_ascii_lowercase().contains("test")), "{output}");
    let app = [
        r"bin\lazymkv.exe",
        r"licenses\Anton-OFL.txt",
        r"licenses\Barlow-OFL.txt",
        r"licenses\Jersey10-OFL.txt",
        r"licenses\app-crate-notices.txt",
    ];
    for file in app {
        assert!(files.contains(&file), "no {file}: {output}");
    }
}

/// The desktop app is in the release with the licences of its three fonts and the notices of its crates: the list of
/// the tree names them, and the assembly copies the program from `-App` and the four texts from the repository as they
/// are there, checks the program like the others for the Visual C++ runtime, and holds `lazymkvctl licenses` to
/// printing each text. Textual, on every system.
#[test]
fn the_release_holds_the_app_and_its_texts() {
    let read = |name: &str| {
        let path = release_file(name);
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    };
    let tree = read("tree.ps1");
    let assembly = read("assemble.ps1");
    let code = code_lines(&assembly);
    let names =
        ["'lazymkv.exe'", "'Anton-OFL.txt'", "'Barlow-OFL.txt'", "'Jersey10-OFL.txt'", "'app-crate-notices.txt'"];
    for name in names {
        assert!(code_lines(&tree).iter().any(|line| line.contains(name)), "tree.ps1 lacks {name}");
    }
    for line in [
        "[Parameter(Mandatory = $true)][string]$App,",
        "$appProgram = Join-Path $App 'lazymkv.exe'",
        "Copy-Bytes $appProgram (Join-Path $treeBin 'lazymkv.exe')",
        "foreach ($program in ($programs + @($launcherName, 'lazymkv.exe'))) {",
        "foreach ($font in @('Anton', 'Barlow', 'Jersey10')) {",
        r#"Copy-Bytes (Join-Path $repo "crates\ui\assets\fonts\$font-OFL.txt") (Join-Path $licenses "$font-OFL.txt")"#,
        r"Copy-Bytes (Join-Path $repo 'crates\ui\crate-notices.txt') (Join-Path $licenses 'app-crate-notices.txt')",
        "$appTexts = @('Anton-OFL.txt', 'Barlow-OFL.txt', 'Jersey10-OFL.txt', 'app-crate-notices.txt')",
    ] {
        assert!(code.contains(&line), "assemble.ps1 lacks the line {line}");
    }
    assert!(code.iter().any(|line| line.ends_with("$runtimeLicences + $appTexts")), "the texts are not bundled ones");
    assert!(assembly.contains("not the twenty-three files"), "the message does not count the texts");
    for font in ["Anton", "Barlow", "Jersey10"] {
        let text = release_file(&format!("../../crates/ui/assets/fonts/{font}-OFL.txt"));
        assert!(text.is_file(), "{font}");
    }
}

/// MR4-R8: `Get-ReleaseProblem` passes a tree with every listed file and nothing else. Otherwise it names the first
/// file missing, in the list's order (one whose name differs in its letter case is missing), or else the first thing no
/// release ships, in ordinal order: a file (a hidden one too), an empty folder, or a junction, which it does not walk
/// through.
/// The trees are made inside the PowerShell call in a fresh temp folder; each junction is removed alone with `rmdir`.
#[cfg(windows)]
#[test]
fn the_tree_check_finds_a_missing_and_an_extra_file() {
    let folder = std::env::temp_dir().join(unique("lazymkv-release-tree"));
    let call = format!(
        "$root = '{folder}'\r\n\
         $tree = Join-Path $root 'tree'\r\n\
         $outside = Join-Path $root 'outside'\r\n\
         $linked = Join-Path $tree 'menu-runtime\\linked'\r\n\
         $java = Join-Path $tree 'menu-runtime\\java'\r\n\
         function Say([string]$label) {{ $label + ': ' + (Get-ReleaseProblem $tree '1.5.0') }}\r\n\
         function Put([string]$file) {{ Set-Content -LiteralPath (Join-Path $tree $file) -Value '' }}\r\n\
         function Drop([string]$file) {{ Remove-Item -LiteralPath (Join-Path $tree $file) -Recurse -Force }}\r\n\
         function Link([string]$at) {{\r\n\
             cmd /c mklink /J $at $outside | Out-Null\r\n\
             if ($LASTEXITCODE -ne 0) {{ throw \"mklink /J exited $LASTEXITCODE\" }}\r\n\
         }}\r\n\
         New-Item -ItemType Directory -Path $outside -Force | Out-Null\r\n\
         try {{\r\n\
             Say 'no tree'\r\n\
             foreach ($file in (Get-ReleaseFiles '1.5.0')) {{\r\n\
                 New-Item -ItemType Directory -Path (Split-Path (Join-Path $tree $file)) -Force | Out-Null\r\n\
                 Put $file\r\n\
             }}\r\n\
             Say 'full'\r\n\
             Put 'bin\\a-stray.txt'\r\n\
             Put 'bin\\Z-stray.txt'\r\n\
             Say 'two extra'\r\n\
             Drop 'bin\\a-stray.txt'\r\n\
             Drop 'bin\\Z-stray.txt'\r\n\
             Drop 'licenses\\asm-LICENSE.txt'\r\n\
             Say 'no asm'\r\n\
             Put 'bin\\a-stray.txt'\r\n\
             Say 'missing first'\r\n\
             Put 'licenses\\ASM-LICENSE.txt'\r\n\
             Say 'other case'\r\n\
             Drop 'bin\\a-stray.txt'\r\n\
             Drop 'licenses\\ASM-LICENSE.txt'\r\n\
             Put 'licenses\\asm-LICENSE.txt'\r\n\
             New-Item -ItemType Directory -Path (Join-Path $tree 'menu-runtime\\test') | Out-Null\r\n\
             Put 'menu-runtime\\test\\menu-jprobe.jar'\r\n\
             Say 'test program'\r\n\
             Drop 'menu-runtime\\test'\r\n\
             Put 'resources\\hidden.txt'\r\n\
             (Get-Item -LiteralPath (Join-Path $tree 'resources\\hidden.txt')).Attributes = 'Hidden'\r\n\
             Say 'hidden'\r\n\
             Drop 'resources\\hidden.txt'\r\n\
             New-Item -ItemType Directory -Path (Join-Path $tree 'resources\\empty') | Out-Null\r\n\
             Say 'empty folder'\r\n\
             Drop 'resources\\empty'\r\n\
             Set-Content -LiteralPath (Join-Path $outside 'inside.txt') -Value ''\r\n\
             Link $linked\r\n\
             Say 'junction'\r\n\
             cmd /c rmdir $linked\r\n\
             Move-Item -Path (Join-Path $java '*') -Destination $outside\r\n\
             Remove-Item -LiteralPath $java\r\n\
             Link $java\r\n\
             Say 'java is a junction'\r\n\
         }} finally {{\r\n\
             foreach ($link in $linked, $java) {{\r\n\
                 $item = Get-Item -LiteralPath $link -Force -ErrorAction SilentlyContinue\r\n\
                 if ($item -and ($item.Attributes -band [IO.FileAttributes]::ReparsePoint)) {{ cmd /c rmdir $link }}\r\n\
             }}\r\n\
             Remove-Item -LiteralPath $root -Recurse -Force\r\n\
         }}",
        folder = quoted(&folder),
    );
    let output = define_and_call(
        &release_file("tree.ps1"),
        &["Get-ReleaseProblem", "Get-ReleaseFiles", "Get-RuntimeNames"],
        &call,
    );
    let shipped = ", which no release ships";
    assert_eq!(
        output.lines().map(str::trim).collect::<Vec<_>>(),
        [
            r"no tree: the release tree lacks bin\lazymkv-engine.exe".to_owned(),
            "full:".to_owned(),
            format!(r"two extra: the release tree holds bin\Z-stray.txt{shipped}"),
            r"no asm: the release tree lacks licenses\asm-LICENSE.txt".to_owned(),
            r"missing first: the release tree lacks licenses\asm-LICENSE.txt".to_owned(),
            r"other case: the release tree lacks licenses\asm-LICENSE.txt".to_owned(),
            format!(r"test program: the release tree holds menu-runtime\test\menu-jprobe.jar{shipped}"),
            format!(r"hidden: the release tree holds resources\hidden.txt{shipped}"),
            format!(r"empty folder: the release tree holds resources\empty{shipped}"),
            format!(r"junction: the release tree holds menu-runtime\linked{shipped}"),
            format!(r"java is a junction: the release tree holds menu-runtime\java{shipped}"),
        ],
        "{}",
        redacted(&output)
    );
    assert!(!folder.exists(), "the call left {}", redacted(&folder.display().to_string()));
}

/// `Get-RetiredProblem` names the first line of `retired.txt` that today's release ships, or else the first file of an
/// earlier release that is neither in today's nor in `retired.txt`. Letter case is ignored, as Windows ignores it.
#[cfg(windows)]
#[test]
fn a_file_that_a_release_no_longer_has_must_be_named() {
    // $Retired, $Today, $Earlier and what is printed.
    let cases = [
        ("@()", r"@('bin\a.exe')", r"@('bin\a.exe')", ""),
        (
            "@()",
            r"@('bin\a.exe')",
            r"@('bin\a.exe', 'bin\b.exe')",
            r"an earlier release had bin\b.exe, which is neither in this one nor in retired.txt",
        ),
        (r"@('bin\b.exe')", r"@('bin\a.exe')", r"@('bin\a.exe', 'bin\b.exe')", ""),
        (r"@('bin\b.exe')", r"@('bin\a.exe')", r"@('bin\B.exe')", ""),
        (r"@('bin\A.exe')", r"@('bin\a.exe')", "@()", r"retired.txt names bin\A.exe, which this release ships"),
        ("@()", r"@('bin\a.exe')", r"@('bin\A.exe')", ""),
        (
            r"@('bin\a.exe')",
            r"@('bin\a.exe')",
            r"@('bin\c.exe')",
            r"retired.txt names bin\a.exe, which this release ships",
        ),
    ];
    // Numbered, since an answer may be empty and `define_and_call` trims what is printed.
    let call = cases
        .iter()
        .enumerate()
        .map(|(n, (retired, today, earlier, _))| {
            format!("'{n}:' + (Get-RetiredProblem {retired} {today} {earlier})")
        })
        .collect::<Vec<_>>()
        .join("\r\n");
    let output = define_and_call(&release_file("tree.ps1"), &["Get-RetiredProblem"], &call);
    let expected: Vec<String> = cases.iter().enumerate().map(|(n, case)| format!("{n}:{}", case.3)).collect();
    assert_eq!(output.lines().map(str::trim).collect::<Vec<_>>(), expected);
}

/// `Get-Retired` gives the lines of a good file, empty ones left out, and refuses a line that is not a plain path
/// below one of the release's four folders, or one that stands there twice. Every file of today's release passes as a
/// line, so that one with a name the list can't hold shows before it is ever retired.
#[cfg(windows)]
#[test]
fn a_line_that_is_no_plain_path_is_refused() {
    let refused = [
        r"bin\*.dll",
        r"bin\a?.exe",
        "bin/a.exe",
        r"..\a.exe",
        r"bin\..\..\a.exe",
        r"C:\a.exe",
        r"bin\a.exe:stream",
        "bin\\\"a.exe\"",
        "a.exe",
        r"other\a.exe",
        "bin\\a.exe ",
        " bin\\a.exe",
        r"{app}\a.exe",
        r"bin\{app}.exe",
        r"bin\",
        r"bin\\a.exe",
        r"bin\.\a.exe",
        r"bin\<",
        r"bin\>.exe",
        r"bin\a.exe.",
        r"bin\A~1.EXE",
        "bin\\a.exe\t",
        "bin\\a.exe\r\nbin\\a.exe",
        "bin\\a.exe\r\nbin\\A.exe",
    ];
    let folder = std::env::temp_dir().join(unique("lazymkv-retired"));
    fs::create_dir_all(&folder).expect("the folder is made");
    for (n, line) in refused.iter().enumerate() {
        fs::write(folder.join(n.to_string()), format!("{line}\r\n")).expect("the list is written");
    }
    fs::write(folder.join("good"), "bin\\old.exe\r\n\r\nlicenses\\Old Font-OFL.txt\r\n").expect("the list is written");
    fs::write(folder.join("none"), "").expect("the list is written");
    let call = format!(
        "$folder = '{folder}'\r\n\
         'good:' + (@(Get-Retired \"$folder\\good\") -join '|')\r\n\
         'none:' + @(Get-Retired \"$folder\\none\").Count\r\n\
         $today = @(Get-ReleaseFiles '1.5.0')\r\n\
         Set-Content -LiteralPath \"$folder\\today\" -Value $today\r\n\
         'today:' + (@(Get-Retired \"$folder\\today\").Count -eq $today.Count)\r\n\
         foreach ($n in 0..{last}) {{\r\n\
             try {{ Get-Retired \"$folder\\$n\" | Out-Null; \"${{n}}:accepted\" }}\r\n\
             catch {{ \"${{n}}:\" + ($_.Exception.Message -like 'retired.txt*') }}\r\n\
         }}",
        folder = quoted(&folder),
        last = refused.len() - 1,
    );
    let printed = define_and_call(
        &release_file("tree.ps1"),
        &["Get-Retired", "Get-ReleaseFiles", "Get-RuntimeNames"],
        &call,
    );
    let _ = fs::remove_dir_all(&folder);
    let good = r"good:bin\old.exe|licenses\Old Font-OFL.txt";
    let mut expected = vec![good.to_owned(), "none:0".to_owned(), "today:True".to_owned()];
    expected.extend((0..refused.len()).map(|n| format!("{n}:True")));
    assert_eq!(printed.lines().map(str::trim).collect::<Vec<_>>(), expected, "{refused:?}");
}

/// The release's package job holds `retired.txt` against the earlier releases before it assembles this one, so that
/// no file a release had is left on a PC by an update. Textual, on every system.
#[test]
fn the_release_job_looks_at_the_earlier_releases() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    let release = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let package = job(&release, "package");
    let at = |part: &str| -> usize {
        package.iter().position(|line| line.contains(part)).unwrap_or_else(|| panic!("the job has no {part}"))
    };
    assert!(at(r"run: .\packaging\release\earlier.ps1") < at("& $script -Bin "), "it runs after the assembly");
    for name in ["earlier.ps1", "retired.txt"] {
        assert!(release_file(name).is_file(), "{name}");
    }
}

/// Whether `line` holds the variable `name` (written with its `$`), not followed by a further letter, digit or
/// underscore. Letter case is ignored, as PowerShell ignores it.
fn names_variable(line: &str, name: &str) -> bool {
    let line = line.to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
    line.match_indices(&name).any(|(at, _)| {
        line[at + name.len()..].chars().next().map_or(true, |next| !(next.is_ascii_alphanumeric() || next == '_'))
    })
}

/// MR4-R4, MR4-R7 and MR4-R8: the assembly takes the launcher from `-MenuLaunch` alone, never from `-Bin`, which may
/// hold a file of the same name from another build. It writes `runtime.json` only after the copies passed the
/// manifest's hashes, and holds the whole tree to the release's list once, after the last file is in it and before the
/// zip. Textual, on every system.
#[test]
fn the_assembly_takes_the_launcher_from_its_own_build_alone() {
    let path = release_file("assemble.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    // The place of the one code line that `matches`.
    let at = |what: &str, matches: &dyn Fn(&str) -> bool| -> usize {
        let found: Vec<usize> = code.iter().enumerate().filter(|(_, line)| matches(line)).map(|(at, _)| at).collect();
        assert_eq!(found.len(), 1, "{what}: {:?}", found.iter().map(|at| code[*at]).collect::<Vec<_>>());
        found[0]
    };

    let programs = at("the programs from -Bin", &|line| {
        names_variable(line, "$programs") && (line.contains("$programs =") || line.contains("$programs +="))
    });
    assert_eq!(
        code[programs],
        "$programs = @('lazymkv-engine.exe', 'lazymkv-ocr.exe', 'lazymkvctl.exe', 'lazymkv-menu.exe', \
         'lazymkv-menu-run.exe')"
    );
    // Every use of -Bin: none of them can reach the launcher, which is not one of $programs.
    let from_bin: Vec<&str> = code.iter().copied().filter(|line| names_variable(line, "$Bin")).collect();
    assert_eq!(
        from_bin,
        [
            "[Parameter(Mandatory = $true)][string]$Bin,",
            "$Bin = Get-FullPath $Bin",
            "if (-not (Test-Path -LiteralPath (Join-Path $Bin $program) -PathType Leaf)) \
             { throw \"$Bin holds no $program\" }",
            "Copy-Bytes (Join-Path $Bin $program) (Join-Path $treeBin $program)",
            "Write-NativeOutput (Join-Path $Bin 'lazymkvctl.exe') 'licenses --models' $modelsText",
        ]
    );
    for (i, line) in code.iter().enumerate().filter(|(_, line)| line.contains("(Join-Path $Bin $program)")) {
        assert_eq!(code[i - 1], "foreach ($program in $programs) {", "the loop of: {line}");
    }
    at("the launcher's name", &|line| line.contains("'lazymkv-menu-launch.exe'"));
    at("the launcher's source", &|line| line == "$launcher = Join-Path $MenuLaunch $launcherName");
    at("the launcher's copy", &|line| line == "Copy-Bytes $launcher (Join-Path $treeBin $launcherName)");

    let held = at("the manifest's hashes", &|line| {
        line.starts_with("if ($got -cne $want) { throw \"menu-runtime\\$path has SHA-256")
    });
    let written = at("runtime.json", &|line| line == "[IO.File]::WriteAllBytes($runtimeFile, $runtimeBytes)");
    assert!(held < written, "runtime.json is written before the copies are held to the manifest");

    let checked = at("the tree's check", &|line| line.contains("Get-ReleaseProblem"));
    assert_eq!(code[checked], "$problem = Get-ReleaseProblem $tree $libblurayVersion");
    assert_eq!(code[checked + 1], "if ($problem -ne '') { throw $problem }");
    // Whatever copies or writes a file, step 5's output included, but not the assets put into -Out.
    let last_into_tree = code
        .iter()
        .enumerate()
        .filter(|(_, line)| {
            let writes = ["Copy-Bytes ", "[IO.File]::WriteAllBytes(", "Write-NativeOutput "];
            writes.iter().any(|call| line.starts_with(call)) && !names_variable(line, "$Out")
        })
        .map(|(at, _)| at)
        .last()
        .expect("the assembly copies files");
    assert!(last_into_tree < checked, "the tree is checked before: {}", code[last_into_tree]);
    let zipped = at("the zip", &|line| line.starts_with("& 7z a -tzip "));
    assert!(checked < zipped, "the zip is made before the tree is checked");
}

/// The lines of `packaging/installer/lazymkv.iss` that are no comment, trimmed: a comment line starts with `;`, or with
/// `//` in the script's code.
fn setup_script() -> Vec<String> {
    let path = installer_file("lazymkv.iss");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(text.is_ascii(), "the script is plain ASCII, as the release's PowerShell files are held to");
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with(';') && !line.starts_with("//"))
        .map(str::to_owned)
        .collect()
}

/// The lines of one section of the Setup script, wherever the section is opened.
fn setup_section<'a>(script: &'a [String], name: &str) -> Vec<&'a str> {
    let mut inside = false;
    let mut lines = Vec::new();
    for line in script {
        if line.starts_with('[') && line.ends_with(']') {
            inside = line.eq_ignore_ascii_case(&format!("[{name}]"));
        } else if inside {
            lines.push(line.as_str());
        }
    }
    assert!(!lines.is_empty(), "the script has no section [{name}]");
    lines
}

/// The lines of one procedure or function of the Setup script's `code`, without its first line `head`.
fn setup_procedure<'a>(code: &[&'a str], head: &str) -> Vec<&'a str> {
    let from = code.iter().position(|line| *line == head).unwrap_or_else(|| panic!("the script has no {head}"));
    code[from + 1..]
        .iter()
        .copied()
        .take_while(|line| !line.starts_with("procedure ") && !line.starts_with("function "))
        .collect()
}

/// Inno Setup takes each line that begins with `[` for the head of a section, in the code too, and compiles nothing
/// when it is not one. So a list in the code must not begin a line. Textual, on every system.
#[test]
fn only_the_head_of_a_section_begins_with_a_bracket() {
    let script = setup_script();
    let heads: Vec<&str> = script.iter().map(String::as_str).filter(|line| line.starts_with('[')).collect();
    assert_eq!(heads, ["[Setup]", "[Messages]", "[Dirs]", "[Files]", "[Icons]", "[InstallDelete]", "[Code]"]);
}

/// Setup and the removal delete only files they name: no section and no word of Inno Setup's that takes a whole folder,
/// and no wildcard where something is deleted. The release's files are taken by one wildcard alone, since `tree.ps1`
/// has their list. Textual, on every system.
#[test]
fn the_setup_script_deletes_nothing_by_a_wildcard() {
    let script = setup_script();
    let wild = |line: &&str| line.contains('*') || line.contains('?');
    for line in &script {
        let lower = line.to_lowercase();
        for word in ["[uninstalldelete]", "[run]", "[uninstallrun]", "filesandordirs", "dirifempty", "deltree",
                     "restartreplace"] {
            assert!(!lower.contains(word), "{word}: {line}");
        }
        if lower.contains("deletefile") || lower.contains("removedir") {
            assert!(!wild(&line.as_str()), "{line}");
        }
    }
    let deleted: Vec<&str> = setup_section(&script, "InstallDelete").into_iter().filter(wild).collect();
    assert!(deleted.is_empty(), "{deleted:?}");
    let taken: Vec<&str> = setup_section(&script, "Files").into_iter().filter(wild).collect();
    assert_eq!(taken.len(), 1, "{taken:?}");
}

/// Setup takes in the whole tree and replaces every file, whatever its version says: by Inno Setup's own rule an
/// installed file with the same version number stays, `lazymkv.exe` among them, and nothing would say so. The program
/// that Setup unpacks early stands first. Textual, on every system.
#[test]
fn the_setup_script_replaces_every_file_of_the_release() {
    assert_eq!(setup_section(&setup_script(), "Files"), [
        r#"Source: "{#Tree}\bin\lazymkvctl.exe"; Flags: dontcopy"#,
        r#"Source: "{#Tree}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs"#,
    ]);
}

/// Setup runs raised, and with Windows' "Administrator protection" its account may be a hidden one. So the script names
/// no folder and no part of the registry that belongs to one account, none that Inno Setup chooses by the account's
/// rights, and no environment variable, which may lead to such a folder. Textual, on every system.
#[test]
fn the_setup_script_uses_no_place_of_one_account() {
    for line in setup_script() {
        // {username} is a name and no folder.
        let lower = line.to_lowercase().replace("{username}", "");
        for place in ["{user", "{localappdata", "{auto", "{%", "getenv", "hkcu", "hka", "hkey_current_user",
                      "hkey_auto"] {
            assert!(!lower.contains(place), "{place}: {line}");
        }
    }
}

/// IN-R27: a folder that Setup makes is removed again even if it was there before, so `[Dirs]` names each folder of the
/// release and no other.
#[cfg(windows)]
#[test]
fn the_setup_script_names_each_folder_of_the_release() {
    let script = setup_script();
    let named: Vec<&str> = setup_section(&script, "Dirs")
        .into_iter()
        .map(|line| {
            line.strip_prefix("Name: \"")
                .and_then(|rest| rest.strip_suffix("\"; Flags: uninsalwaysuninstall"))
                .unwrap_or_else(|| panic!("not a folder that the removal takes: {line}"))
        })
        .collect();
    let output = define_and_call(
        &release_file("tree.ps1"),
        &["Get-ReleaseFiles", "Get-RuntimeNames"],
        "Get-ReleaseFiles '1.5.0'",
    );
    let mut wanted = std::collections::BTreeSet::from(["{app}".to_owned()]);
    for file in output.lines().map(str::trim) {
        for (at, _) in file.match_indices('\\') {
            wanted.insert(format!(r"{{app}}\{}", &file[..at]));
        }
    }
    assert!(wanted.contains(r"{app}\menu-runtime\java"), "{wanted:?}");
    assert_eq!(named.iter().map(|name| (*name).to_owned()).collect::<std::collections::BTreeSet<_>>(), wanted);
    assert_eq!(named.len(), wanted.len(), "a folder is named twice: {named:?}");
}

/// The settings and the sentences of Setup that the plan fixes, each there once: who may install, on what, where to,
/// which pages show, and that Setup never closes a program or asks for a restart by itself. Textual, on every system.
#[test]
fn the_setup_script_has_the_settings_that_the_plan_fixes() {
    let settings = [
        "AppId=lazymkv",
        "AppName=lazymkv",
        "AppVersion={#Version}",
        "AppVerName=lazymkv {#Version}",
        "AppPublisher=lazymkv",
        "AppPublisherURL=https://github.com/krcm0209/lazymkv",
        "VersionInfoVersion={#Copy(Version, 1, Pos(\"-\", Version + \"-\") - 1)}",
        "OutputBaseFilename=lazymkv-{#Version}-setup",
        r"SetupIconFile=..\..\crates\ui\assets\icons\app.ico",
        "UninstallDisplayName=lazymkv",
        r"UninstallDisplayIcon={app}\bin\lazymkv.exe",
        "SetupArchitecture=x64",
        "ArchitecturesAllowed=x64os",
        "ArchitecturesInstallIn64BitMode=x64os",
        "MinVersion=10.0.22000",
        "PrivilegesRequired=admin",
        r"DefaultDirName={commonpf64}\lazymkv",
        "UsePreviousAppDir=no",
        "DisableWelcomePage=yes",
        "DisableDirPage=yes",
        "DisableProgramGroupPage=yes",
        "DisableReadyPage=no",
        "DisableReadyMemo=yes",
        "DisableFinishedPage=no",
        "AllowCancelDuringInstall=no",
        "CloseApplications=no",
        "RestartApplications=no",
        "RestartIfNeededByRun=no",
        r"SetupMutex=lazymkv-setup,Global\lazymkv-setup",
        "SetupLogging=yes",
        "UninstallLogging=yes",
        "SolidCompression=yes",
        "WizardStyle=modern dynamic",
    ];
    let messages = [
        "WizardReady=Install lazymkv",
        "FinishedHeadingLabel=lazymkv",
        "ClickFinish=",
        "ConfirmUninstall=Remove lazymkv from this PC?",
        "WindowsVersionNotSupported=lazymkv needs Windows 11 on a PC with a 64-bit Intel or AMD processor.",
        "SetupAppRunningError=lazymkv's Setup or its removal is open already. Finish that first, then click OK.",
        "UninstallAppRunningError=lazymkv's Setup or its removal is open already. Finish that first.",
        "ExitSetupMessage=Nothing has been changed. You can run Setup again at any time.%n%nExit Setup?",
    ];
    let script = setup_script();
    for (section, wanted) in [("Setup", &settings[..]), ("Messages", &messages[..])] {
        let lines = setup_section(&script, section);
        for line in wanted {
            let (name, _) = line.split_once('=').expect("a name and a value");
            let have: Vec<&str> = lines
                .iter()
                .copied()
                .filter(|have| have.split_once('=').is_some_and(|(key, _)| key.trim().eq_ignore_ascii_case(name)))
                .collect();
            assert_eq!(have, [*line], "[{section}]");
        }
    }
    let icon = installer_file("../../crates/ui/assets/icons/app.ico");
    assert!(icon.is_file(), "{} is not there", icon.display());
}

/// The title of the box that asks what to do about a disc in work, as it stands in the script.
const BOX_TITLE: &str = "'lazymkv is working on a disc'";

/// What Setup and the uninstaller say themselves is in their script once, in the plan's words, and what `lazymkvctl
/// setup` and `lazymkv.exe` say is not: their sentences are shown as they come. The exceptions are some words of `setup
/// start`, by which the script knows an engine that is still starting and one of another version. Every stop names the
/// program to watch, or a Setup that was closed would leave a stop behind. Textual, on every system.
#[test]
fn the_setup_script_says_what_the_plan_fixes_and_nothing_of_our_programs() {
    let script = setup_script();
    // A sentence can be written in parts, over several lines.
    let code = setup_section(&script, "Code").join(" ").replace("' + '", "");
    for sentence in [
        "lazymkv will be installed for ",
        " on this PC. It starts by itself when you sign in. It also needs MakeMKV, a program of another maker. lazymkv \
         shows you how to get it.",
        "'Looking at this PC'",
        "'Stopping lazymkv'",
        "'Setting up the start at sign-in'",
        "'lazymkv can only be installed in '",
        "'The update did not finish. Run this file again.'",
        "'The installation did not finish. Run this file again.'",
        "'lazymkv is installed. You''ll find it in the Start menu and as an icon beside the clock.'",
        "'Run this file again.'",
        "'A part of lazymkv, '",
        "', could not run. Windows or a virus scanner may have blocked it.'",
        "'A part of lazymkv is missing, so it can''t be removed. Run its Setup again, then remove it.'",
        "'Also delete your settings, lazymkv''s list of discs, and the stored passwords?'",
        "'Your movies and shows stay where they are in any case, and so do unfinished rips.'",
        BOX_TITLE,
        "'Stop now'#10'lazymkv gives up the disc it is working on. You can put it in again later.'",
        "'lazymkv is finishing its current step. Then the update goes on by itself. You can use this PC meanwhile.'",
        "'lazymkv is finishing its current step. Then the removal goes on by itself. You can use this PC meanwhile.'",
        "'lazymkv gives up the disc and stops. This can take some minutes.'",
        "'Nothing was changed, and lazymkv goes on with the disc. Run this file again at any time.'",
        "'Nothing was removed, and lazymkv goes on with the disc.'",
        "'lazymkv did not say whether it stopped.'",
    ] {
        assert_eq!(code.matches(sentence).count(), 1, "{sentence}");
    }
    assert!(code.contains("'Starting lazymkv'"));
    // The title of the box has words of a sentence that `setup stop` says.
    let code = code.replace(BOX_TITLE, "");
    for theirs in ["has stopped", "working on a disc", "lazymkv runs", "did not start.", "was here before",
                   "data folder of its own", "set itself up", "can be removed", "is installed for", "to be deleted"] {
        assert!(!code.contains(theirs), "a sentence of our programs: {theirs}");
    }

    let still = "still starting";
    assert_eq!(code.matches(still).count(), 1, "{still}");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ctl/src/setup/mod.rs");
    let ctl = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(ctl.contains(&format!("(0, \"lazymkv is {still}.\"")), "setup start says it in other words");
    let other = "Another version of lazymkv answers";
    assert_eq!(code.matches(other).count(), 1, "{other}");
    let path = path.with_file_name("start.rs");
    let ctl = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(ctl.contains(&format!("\"{other}, {{version}}.\"")), "setup start says it in other words");

    let stops = code.matches("setup stop").count();
    assert!(stops > 0 && stops == code.matches("setup stop --watch ").count(), "a stop without --watch");
}

/// The box about a disc in work has the sentence of `setup stop` and its own buttons, and only a removal can stop at
/// once. Every other way out of it is "Not now": Esc, X, and 0 for a box that could not be shown. Textual, on every
/// system.
#[test]
fn a_disc_in_work_is_given_up_only_by_the_button_that_says_so() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let body = setup_procedure(&code, "function AskAboutDisc(const Removal: Boolean; const Said: String): String;");
    let body = body.join(" ");
    for part in [
        "Result := ''; if Removal then Button := TaskDialogMsgBox(DiscInWork, Said, mbConfirmation, MB_YESNOCANCEL, \
         ['Wait', 'Stop now'#10'lazymkv gives up the disc it is working on. You can put it in again later.', \
         'Not now'], 0) else \
         Button := TaskDialogMsgBox(DiscInWork, Said, mbConfirmation, MB_OKCANCEL, ['Wait', 'Not now'], 0);",
        "if (Button = IDOK) or (Button = IDYES) then Result := '--wait' else if Button = IDNO then Result := \
         '--force'; end;",
    ] {
        assert_eq!(body.matches(part).count(), 1, "{part}: {body}");
    }
    assert_eq!(body.matches("Result := ").count(), 3, "{body}");
    let whole = code.join(" ");
    assert_eq!(whole.matches("TaskDialogMsgBox(").count(), 2, "a box of its own elsewhere");
    assert!(whole.contains(&format!("DiscInWork = {BOX_TITLE};")), "the title");
}

/// After code 3 nothing was stopped, and a silent run ends there. "Not now" in the box leaves lazymkv alone. From the
/// moment a stop is on its way, lazymkv has to be started again whatever comes back, "Not now" in the waiting window
/// too, since the engine can end in that very second (Review Focus 1). Textual, on every system.
#[test]
fn lazymkv_is_started_again_after_every_stop_that_was_on_its_way() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let body = setup_procedure(&code, "function StopIt(const Removal: Boolean): String;");
    let at = |start: &str| -> usize {
        let found: Vec<usize> = (0..body.len()).filter(|at| body[*at].starts_with(start)).collect();
        assert_eq!(found.len(), 1, "{start}: {body:?}");
        found[0]
    };
    let places = [
        "MustStart := True;",
        "RunOurs(Ctl, 'setup stop --watch ' + IntToStr(GetCurrentProcessId) + Remove, Code, Said);",
        "if Code = 3 then begin",
        "MustStart := False;",
        "if not Quiet then begin",
        "Way := AskAboutDisc(Removal, Said);",
        "MustStart := Way <> '';",
        "GoesOn := WaitForStop('--force' + Remove,",
        "GoesOn := WaitForStop('--wait' + Remove,",
        "if not GoesOn then begin",
        "if Code <> 0 then",
    ]
    .map(at);
    assert!(places.is_sorted(), "{places:?} of {body:?}");
    assert_eq!(body.iter().filter(|line| line.contains("MustStart")).count(), 3, "{body:?}");
    let whole = body.join(" ");
    for part in [
        "GoesOn := False; if Way = '--force' then",
        "'lazymkv gives up the disc and stops. This can take some minutes.', False, Code, Said) else if Way <> '' then",
        "GoesOn := WaitForStop('--wait' + Remove, Text, True, Code, Said);",
        "if not GoesOn then begin Code := 3; Said := StartAgain; if Said = '' then begin Said := 'Nothing was changed,",
    ] {
        assert_eq!(whole.matches(part).count(), 1, "{part}: {whole}");
    }
}

/// `setup start` that fails after "Not now" leaves lazymkv stopped, so its sentence is shown there in place of ours,
/// which says that lazymkv goes on. An engine of another version is no failure: in an update that is broken off the
/// one of before runs, as it should. Every other start says what it has to say in the log alone. Textual, on every
/// system.
#[test]
fn only_after_not_now_the_user_reads_that_lazymkv_did_not_start_again() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let body = setup_procedure(&code, "function StartAgain: String;").join(" ");
    for part in [
        "begin Result := ''; if not MustStart then Exit; MustStart := False;",
        "RunOurs(Ctl, 'setup start', Code, Said); if (Code <> 0) and (Pos('Another version of lazymkv answers', \
         Said) = 0) then Result := Said; end;",
    ] {
        assert_eq!(body.matches(part).count(), 1, "{part}: {body}");
    }
    let used: Vec<&str> = code.iter().copied().filter(|line| line.contains(":= StartAgain")).collect();
    assert_eq!(used, ["Said := StartAgain;"], "who else shows what the start says");
}

/// IN-R9: `lazymkvctl` is not waited for. A timer looks at its answer file while the waiting window is open, and ends
/// with the window. The file has a name of its own each time and lies in the run's own folder. A program that did not
/// start, or gave no answer, has failed. Textual, on every system.
#[test]
fn the_waiting_window_looks_for_the_answer_and_ends_its_timer() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let head = "function WaitForStop(const Words, Text: String; const MayEnd: Boolean; var Code: Integer; var Said: \
                String): Boolean;";
    let body = setup_procedure(&code, head);
    let whole = body.join(" ");
    for part in [
        "AnswerFiles := AnswerFiles + 1; AnswerFile := ExpandConstant('{tmp}\\stop-') + IntToStr(AnswerFiles) + \
         '.txt';",
        "' ' + Words + ' --answer \"' + AnswerFile + '\"';",
        "if not Exec(Ctl, All, '', SW_HIDE, ewNoWait, Code) then begin",
        "Code := 1; Said := CouldNotRun(Ctl); Exit; end;",
        "Timer := SetTimer(0, 0, 500, CreateCallback(@LookForAnswer)); if Timer = 0 then RaiseException(",
        "try WaitForm.ShowModal; finally KillTimer(0, Timer); end;",
        "finally WaitForm.Free; WaitForm := nil; WaitButton := nil; end; except Log(",
        "Code := StrToIntDef(Answer[0], 1);",
        "end else begin Code := 1; EndTheStop; end;",
        "if (Code <> 0) and (Said = '') and not NotNow then Said := 'lazymkv did not say whether it stopped.';",
        "Result := not NotNow;",
    ] {
        assert_eq!(whole.matches(part).count(), 1, "{part}: {whole}");
    }
    let code = code.join(" ");
    for once in ["SetTimer(0", "KillTimer(0", "ShowModal", "'.end', '', False)", "--answer"] {
        assert_eq!(code.matches(once).count(), 1, "{once}");
    }
}

/// A key that somebody still holds from the box, or presses hours later, must not end the wait. The text has the focus,
/// not the button, so Enter and Space do nothing, and a screen reader reads the text. The button is no default one, and
/// the letter of its access key does nothing without Alt. Tab, Esc and Alt+N still reach it (WCAG 2.2, 2.1.1 and
/// 2.1.4). Textual, on every system.
#[test]
fn a_stray_key_does_not_end_the_wait() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let whole = code.join(" ");
    for once in
        ["WaitForm.ActiveControl := Shown;", "WaitButton.Caption := '&Not now';", "WaitButton.Cancel := True;"]
    {
        assert_eq!(whole.matches(once).count(), 1, "{once}");
    }
    for never in ["ActiveControl := WaitButton", "WaitButton.SetFocus", "WaitButton.Default", "WaitButton.TabStop"] {
        assert!(!whole.contains(never), "{never}");
    }
    let press = setup_procedure(&code, "procedure PressNotNow(Sender: TObject);").join(" ");
    let letter = "if IsDown($4E) and not IsDown($12) then begin";
    let (stray, pressed) = (press.find(letter), press.find("NotNow := True;"));
    assert!(stray.is_some() && stray < pressed, "{letter}: {press}");
    let down = setup_procedure(&code, "function IsDown(const Key: Integer): Boolean;").join(" ");
    assert!(down.contains("begin Result := (GetKeyState(Key) and $8000) <> 0; end;"), "{down}");
}

/// The waiting window closes only when the look for the answer says so. X and Esc are "Not now", which writes the file
/// that ends `lazymkvctl` and waits for its end, 15 seconds at most. Without the button nothing ends the wait. The
/// timer's procedure lets no exception out, does nothing without a window, and a file that never comes ends the wait
/// after 30 seconds. Textual, on every system.
#[test]
fn the_waiting_window_closes_only_with_an_answer_or_after_not_now() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let body = |head: &str| setup_procedure(&code, head).join(" ");
    let look = body("procedure LookForAnswer(Wnd: HWND; Msg: UINT; Id: UINT_PTR; Time: DWORD);");
    for part in [
        "begin if WaitForm = nil then Exit; try Looks := Looks + 1; if LoadStringsFromFile(AnswerFile, Answer) then \
         WaitOver := True else if NotNow then WaitOver := Looks >= 30 else WaitOver := (Looks >= 60) and not \
         FileExists(AnswerFile); except",
        "WaitOver := True; end; if WaitOver then WaitForm.Close; end;",
    ] {
        assert_eq!(look.matches(part).count(), 1, "{part}: {look}");
    }
    let close = body("procedure MayItClose(Sender: TObject; var CanClose: Boolean);");
    assert!(close.contains("begin CanClose := WaitOver; if not WaitOver then PressNotNow(Sender); end;"), "{close}");
    let press = body("procedure PressNotNow(Sender: TObject);");
    assert!(press.contains("begin if NotNow or (WaitButton = nil) then Exit;"), "{press}");
    for part in ["NotNow := True;", "Looks := 0;", "WaitButton.Enabled := False;", "EndTheStop;"] {
        assert_eq!(press.matches(part).count(), 1, "{part}: {press}");
    }
    let whole = code.join(" ");
    for once in ["WaitForm.Close;", "WaitForm.OnCloseQuery := @MayItClose;", "WaitButton.OnClick := @PressNotNow;",
                 "WaitButton.Cancel := True;", "if not MayEnd then WaitForm.BorderIcons := [];"] {
        assert_eq!(whole.matches(once).count(), 1, "{once}");
    }
}

/// "Not now" is what the person chose, so the uninstaller's box after it has the information sign, and Setup's page has
/// none (IN-E9, IN-E10). A refusal, a removal that could not go on and a lazymkv that did not start again have the
/// error sign. After "Not now" and "Back" Setup can look at the PC again and refuse before any stop, so the mark goes
/// before that look. No run sees which sign there is. Textual, on every system.
#[test]
fn only_after_not_now_there_is_no_error_sign() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let say = setup_procedure(&code, "procedure Say(const Text: String);").join(" ");
    let signs = "begin Log(Text); if Quiet then Exit; if PutOff then MsgBox(Text, mbInformation, MB_OK) else \
                 MsgBox(Text, mbError, MB_OK); end;";
    assert_eq!(say, signs);
    let stop = setup_procedure(&code, "function StopIt(const Removal: Boolean): String;").join(" ");
    for part in [
        "Said := StartAgain; if Said = '' then begin Said := 'Nothing was changed, and lazymkv goes on with the disc.",
        "Said := 'Nothing was removed, and lazymkv goes on with the disc.'; PutOff := True; end; end;",
    ] {
        assert_eq!(stop.matches(part).count(), 1, "{part}: {stop}");
    }
    let prepare = setup_procedure(&code, "function PrepareToInstall(var NeedsRestart: Boolean): String;").join(" ");
    assert!(prepare.starts_with("begin PutOff := False; try StepPage.Show; try Result := LookAtPC;"), "{prepare}");
    // Inno Setup shows the sign before the last of these events for the page.
    let page = setup_procedure(&code, "procedure CurPageChanged(CurPageID: Integer);").join(" ");
    let hides = "end else if CurPageID = wpPreparing then begin if PutOff then \
                 WizardForm.PreparingErrorBitmapImage.Visible := False; end else if ";
    assert_eq!(page.matches(hides).count(), 1, "{hides}: {page}");
    let whole = code.join(" ");
    for (part, times) in [
        ("PutOff := ", 2),
        (" MsgBox(", 2),
        ("mbInformation", 1),
        ("mbError", 1),
        ("PreparingErrorBitmapImage", 1),
    ] {
        assert_eq!(whole.matches(part).count(), times, "{part}");
    }
}

/// After an installation that was broken off, lazymkv is started before the box that says so, which waits for a click.
/// The install test sees the same order in the log of a silent run, which has the sentence without a box. Textual, on
/// every system.
#[test]
fn setup_starts_lazymkv_before_it_says_that_it_did_not_finish() {
    let script = setup_script();
    let body = setup_procedure(&setup_section(&script, "Code"), "procedure DeinitializeSetup;");
    let places = |start: &str| -> Vec<usize> { (0..body.len()).filter(|at| body[*at].starts_with(start)).collect() };
    let (starts, says) = (places("StartAgain;"), places("Say("));
    assert!(starts.len() == 1 && !says.is_empty(), "{body:?}");
    assert!(says.iter().all(|say| starts[0] < *say), "the box comes before the start: {body:?}");
}

/// Inno Setup holds `SetupMutex` for Setup alone, so the uninstaller itself looks for the same names and takes them
/// (IN-R15). Its box has only OK and ends it, so it does not say Setup's sentence, after which OK looks again (IN-E11).
/// With an `AppMutex` Inno Setup would show the uninstaller's sentence in a box of its own too, where OK looks again.
/// Textual, on every system.
#[test]
fn the_removal_and_setup_are_never_open_at_once() {
    let script = setup_script();
    let settings = setup_section(&script, "Setup");
    let names = settings.iter().find_map(|line| line.strip_prefix("SetupMutex=")).expect("Setup has its names");
    let code = setup_section(&script, "Code");
    let body = setup_procedure(&code, "function InitializeUninstall: Boolean;");
    let look = format!("Result := not CheckForMutexes('{names}');");
    let mut taken: Vec<&str> = body.iter().filter_map(|line| line.strip_prefix("CreateMutex('")).collect();
    taken.iter_mut().for_each(|name| *name = name.trim_end_matches("');"));
    assert!(body.contains(&look.as_str()), "{look}: {body:?}");
    assert_eq!(taken, names.split(',').collect::<Vec<_>>());
    assert!(body.contains(&"Say(SetupMessage(msgUninstallAppRunningError));"), "{body:?}");
    assert!(!settings.iter().any(|line| line.starts_with("AppMutex")), "{settings:?}");
    assert!(!code.join(" ").contains("open already"), "the sentence belongs to [Messages]");
}

/// The engine works on a disc when the install test opens a second Setup and the uninstaller beside the first Setup,
/// and Setup beside the uninstaller, so each would fail without the names too. Only the code 1 with its sentence of
/// `[Messages]` in the log shows that one of the two was open already. Neither sentence is in the other, or the check
/// of one would take both. Textual, on every system.
#[test]
fn the_install_test_knows_the_refusal_of_a_second_setup_by_its_sentence() {
    let script = setup_script();
    let messages = setup_section(&script, "Messages");
    let sentence = |name: &str| messages.iter().find_map(|line| line.strip_prefix(name)).expect("it is ours");
    let (setups, removers) = (sentence("SetupAppRunningError="), sentence("UninstallAppRunningError="));
    assert!(!setups.contains(removers) && !removers.contains(setups), "{setups} {removers}");
    let path = installer_file("install-test.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let test = code_lines(&text);
    for line in [
        &format!("$alreadyOpen = \"{setups}\""),
        &format!("$removalRefused = \"{removers}\""),
        "Assert-Said (Invoke-Remove 1) $removalRefused",
    ] {
        assert_eq!(test.iter().filter(|other| *other == &line).count(), 1, "{line}");
    }
    let steps = install_test_function("function Test-Window {");
    let opened: Vec<&String> = steps
        .iter()
        .filter(|line| line.starts_with("$end = ") || *line == "Assert-Said (Invoke-Setup $Setup 1) $alreadyOpen")
        .collect();
    let beside = |open: &str| opened.windows(2).any(|two| two[0] == open && two[1].starts_with("Assert-Said "));
    assert!(beside("$end = Open-Waiting -ByKey"), "beside the first Setup: {opened:?}");
    assert!(beside("$end = Start-Waiting $removalWaits"), "beside the uninstaller: {opened:?}");
}

/// The install test knows a window by its sentence, so the script says each of these in one place, letter by letter.
/// The line under "Stop now" begins like the window that comes after it, and must not pass for that window. An
/// apostrophe is doubled in both languages. Textual, on every system.
#[test]
fn the_install_test_waits_for_the_words_of_the_script() {
    let script = setup_script();
    let code = setup_section(&script, "Code").join(" ").replace("' + '", "");
    let path = installer_file("install-test.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let test = code_lines(&text).join(" ").replace("' + '", "");
    for name in ["waiting", "nothing", "lastPage", "removalWaits", "givesUp", "nothingRemoved"] {
        let given = format!(" ${name} = '");
        assert_eq!(test.matches(&given).count(), 1, "{given}");
        let (_, rest) = test.split_once(&given).expect("it is there");
        let sentence = rest.split(" $").next().expect("the sentence").trim_end_matches('\'');
        assert!(sentence.ends_with('.'), "{name}: {sentence}");
        assert_eq!(code.matches(sentence).count(), 1, "{name}: {sentence}");
    }
}

/// The script takes an answer file that is not there after 60 looks for a program that never began. `lazymkvctl` holds
/// that file while it waits, for hours at a real disc, and only a wait that is longer than those looks shows that the
/// script tells the two apart. A shorter one would pass just the same. Textual, on every system.
#[test]
fn the_install_test_waits_longer_than_an_answer_file_may_take_to_come() {
    let script = setup_script();
    let code = setup_section(&script, "Code").join(" ");
    for part in ["SetTimer(0, 0, 500, ", "(Looks >= 60) and not FileExists(AnswerFile)"] {
        assert_eq!(code.matches(part).count(), 1, "{part}");
    }
    let steps = install_test_function("function Test-Window {");
    let at = steps.iter().position(|line| line.starts_with("Start-Sleep -Seconds ")).expect("a long wait");
    let seconds = steps[at].trim_start_matches("Start-Sleep -Seconds ").parse::<u32>().expect("whole seconds");
    assert!(seconds * 1000 > 60 * 500, "{seconds} s");
    assert_eq!(steps[at + 1], "Assert-Waits $removalWaits $end", "whether it still waits is asked right after");
}

/// A part of a window can go away between two looks at it, and only a look inside the wait is made again. So the
/// buttons are looked for there alone. The button that gives up the disc has a second line, so Setup's box is asked for
/// a name that begins like it. The look leaves out a button that is turned off, so where there must be none the texts
/// of the window are asked too. Textual, on every system.
#[test]
fn the_install_test_looks_for_buttons_only_while_it_waits() {
    let path = installer_file("install-test.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let test = code_lines(&text);
    let looks: Vec<&str> = test.iter().copied().filter(|line| line.contains("Get-Buttons")).collect();
    assert_eq!(looks, ["function Get-Buttons {", "$there = Get-Buttons"]);
    assert!(test.contains(&"if (@($buttons.Keys | Where-Object { $_ -like 'Stop now*' }).Count -ne 0) {"));
    let none = install_test_function("function Assert-NoButton([string]$Name) {").join(" ");
    assert!(none.contains("Read-Window | Where-Object { $_.Replace('&', '') -ceq $Name }"), "{none}");
    let steps = install_test_function("function Test-Window {");
    for button in ["Assert-NoButton 'Back'", "Assert-NoButton 'Not now'"] {
        assert_eq!(steps.iter().filter(|line| *line == button).count(), 1, "{button}: {steps:?}");
    }
}

/// The code lines of one function of `install-test.ps1`, without its first line `head`.
fn install_test_function(head: &str) -> Vec<String> {
    let path = installer_file("install-test.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    let from = code.iter().position(|line| *line == head).unwrap_or_else(|| panic!("the install test has no {head}"));
    code[from + 1..].iter().take_while(|line| !line.starts_with("function ")).map(|line| (*line).to_owned()).collect()
}

/// The first page is tried on a PC without lazymkv, and lazymkv is installed there by its buttons. After a silent
/// Setup these steps would pass just the same. Textual, on every system.
#[test]
fn the_install_test_opens_setup_first_on_a_pc_without_lazymkv() {
    let steps = install_test_function("function Test-Window {");
    let at = |start: &str| -> usize {
        steps.iter().position(|line| line.starts_with(start)).unwrap_or_else(|| panic!("no {start}: {steps:?}"))
    };
    let begins = at("Write-Step ");
    assert_eq!(steps[begins + 1..begins + 3], ["Start-Window $Setup", "Wait-Window $firstPage"]);
    assert!(!steps[..begins].iter().any(|line| line.contains("Invoke-Setup")), "{steps:?}");
    let by_hand =
        ["Push-Keys @('Enter') 'Install'", "[void](Wait-End 0)", "Assert-Installed", "Set-Setting", "Start-BusyJob"];
    let by_hand = by_hand.map(at);
    assert!(begins < by_hand[0] && by_hand.is_sorted(), "{by_hand:?} of {steps:?}");
}

/// "Cancel" on the first page asks in a box of Inno Setup with our words, and "No" goes back to that page. The box is
/// answered before anything is installed, and the focus is then on "Cancel", from which Tab leads to "Install" again.
/// Textual, on every system.
#[test]
fn the_install_test_asks_setup_to_end_on_its_first_page_and_stays() {
    let script = setup_script();
    let messages = setup_section(&script, "Messages");
    let words = messages.iter().find_map(|line| line.strip_prefix("ExitSetupMessage=")).expect("it is ours");
    let (words, _) = words.split_once("%n%n").expect("the question comes after it");
    let path = installer_file("install-test.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let given = format!("$exitSetup = '{words}'");
    assert_eq!(code_lines(&text).iter().filter(|line| **line == given).count(), 1, "{given}");
    let steps = install_test_function("function Test-Window {").join(" ");
    let part = "Push-Keys @('Tab') 'Install' Push-Button 'Cancel' Wait-Window $exitSetup Write-Page 'exit-setup' \
                Push-Button 'No' Wait-Window $firstPage Push-Keys @('Tab') 'Cancel' Write-Step ";
    assert_eq!(steps.matches(part).count(), 1, "{part}: {steps}");
}

/// A key goes to whatever window is in front. So the install test presses none before it has seen that its own window
/// is there and which part of it has the focus, and looks at the window once more in the last moment. When another one
/// came to the front there, nothing was pressed, and it begins again. Alt+F4 would close that other one, so there is no
/// such key, and the window alone is asked to close. A run in which nothing gets in between passes without all that
/// too. Textual, on every system.
#[test]
fn the_install_test_presses_keys_only_in_the_window_that_it_has_seen_in_front() {
    let path = installer_file("install-test.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    let lines = |part: &str| -> Vec<&str> { code.iter().copied().filter(|line| line.contains(part)).collect() };
    assert_eq!(lines("SendInput("), [
        "public static extern uint SendInput(uint count, Input[] inputs, int size);",
        "SendInput(1, new Input[1], Marshal.SizeOf(typeof(Input)));",
        "return (int)SendInput((uint)inputs.Length, inputs, Marshal.SizeOf(typeof(Input)));",
    ]);
    let last = code.iter().position(|line| line.starts_with("return (int)SendInput(")).expect("it is there");
    assert_eq!(code[last - 1], "if (GetForegroundWindow() != window) { return -1; }");
    assert_eq!(lines("::PressKeys(").len(), 1, "a key that is pressed elsewhere");
    let press = install_test_function("function Push-Keys([string[]]$Held, [string]$On) {");
    let at = press.iter().position(|line| line.starts_with("Wait-Until ")).unwrap_or_else(|| panic!("{press:?}"));
    assert_eq!(press[at + 1..at + 6], [
        "$window = Wait-Focus $On",
        "$sent.Taken = [InstallTest.User32]::PressKeys($window, $numbers)",
        "if ($sent.Taken -lt 0) { throw 'another window came to the front before the press' }",
        "$true",
        "}",
    ]);
    assert!(press[at + 6].starts_with("if ($sent.Taken -ne 2 * $numbers.Count) {"), "{press:?}");
    let keys = lines("$keyNumbers = @{");
    assert!(keys.len() == 1 && !keys[0].contains("F4"), "{keys:?}");
    let steps = install_test_function("function Test-Window {").join(" ");
    assert_eq!(steps.matches("::AskToClose((Wait-Focus $givesUp))").count(), 1, "{steps}");
}

/// WCAG 2.2, 2.1.1 and 2.1.4: a wait must end by Tab and Enter, by Alt+N and by Esc, and not by Enter, Space or N
/// alone. Setup's own box must be answered by a key once too. A click in place of one of them would pass a run just the
/// same. And one wait must end because its window is asked to close: the last step asks that of a window that has to
/// stay, which shows nothing when no such message arrives. Textual, on every system.
#[test]
fn the_install_test_ends_a_wait_by_each_of_its_keys() {
    let steps = install_test_function("function Test-Window {").join(" ");
    for part in [
        "foreach ($key in @('Enter', 'Space', 'N')) { Push-Keys @($key) $waiting }",
        "Push-Keys @('Tab') $waiting Push-Keys @('Enter') 'Not now'",
        "Push-Keys @('Esc') $waiting",
        "$end = Open-Waiting if (-not [InstallTest.User32]::AskToClose((Wait-Focus $waiting))) { throw 'the window was \
         gone' } Wait-TakenBack $end [void](Assert-PutOff $before)",
        "Push-Keys @('Alt', 'N') $removalWaits",
        "$end = Open-Waiting -ByKey",
    ] {
        assert_eq!(steps.matches(part).count(), 1, "{part}: {steps}");
    }
    let open = install_test_function("function Open-Waiting([switch]$ByKey) {");
    assert!(open.contains(&"return Start-Waiting $waiting -ByKey:$ByKey".to_owned()), "{open:?}");
    let start = install_test_function("function Start-Waiting([string]$Text, [switch]$ByKey) {");
    let press = "if ($ByKey) { Push-Keys @('Enter') 'Wait' } else { Push-Button 'Wait' }".to_owned();
    assert!(start.contains(&press), "{start:?}");
}

/// `Start-BusyJob` wants a stop that is taken at once, and the engine refuses that while the job of the step before
/// still ends. So the step that lets go of the job waits for that. A run on a fast PC passes without. Textual, on every
/// system.
#[test]
fn the_install_test_waits_for_the_end_of_a_job_that_it_cancelled() {
    let steps = install_test_function("function Test-Window {");
    let at = |start: &str| -> usize {
        steps.iter().position(|line| line.starts_with(start)).unwrap_or_else(|| panic!("no {start}: {steps:?}"))
    };
    let begins = at("Write-Step '\"Not now\" in the moment in which the step ends'");
    let next = at("Write-Step 'The uninstaller with its window while the engine works on a disc'");
    assert_eq!(steps[next + 1], "Start-BusyJob");
    let step = &steps[begins..next];
    let asks = "if ($now.StartsWith('Inspecting, ')) { throw \"the job is $now\" }".to_owned();
    assert!(step.contains(&asks), "{step:?}");
}

/// The log and the pictures of one run of Setup have the same number, also when another Setup and the uninstaller ran
/// while it was open. Textual, on every system.
#[test]
fn a_picture_of_the_install_test_has_the_number_of_the_program_that_is_open() {
    let start = install_test_function("function Start-Window([string]$Exe) {");
    let open = "$script:open = @{ Process = $process; Log = $script:log; Number = $script:runs }".to_owned();
    assert!(start.contains(&open), "{start:?}");
    let save = install_test_function("function Save-Picture([string]$Name) {").join(" ");
    let number = "$number = $script:runs if ($null -ne $script:open) { $number = $script:open.Number } \
                  $file = '{0:d2}-{1}.png' -f $number, $Name";
    assert!(save.contains(number), "{save}");
}

/// IN-R21: up to the tasks a removal can be broken off with nothing deleted, so lazymkv stops first, then the tasks go,
/// and only then what `setup undo` deletes. `--remove-tasks` that fails can have removed some of them, so they are made
/// again, and what that says does not replace the reason. A removal that is broken off starts lazymkv before the box,
/// which waits for a click, and `Abort` comes last, since nothing runs after it. Textual, on every system.
#[test]
fn a_removal_deletes_nothing_until_lazymkv_has_stopped_and_its_tasks_are_gone() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let in_order = |head: &str, steps: &[&str]| {
        let body = setup_procedure(&code, head);
        let places: Vec<usize> = steps
            .iter()
            .map(|step| {
                let found: Vec<usize> = (0..body.len()).filter(|at| body[*at].contains(step)).collect();
                assert_eq!(found.len(), 1, "{step}: {body:?}");
                found[0]
            })
            .collect();
        assert!(places.is_sorted(), "{steps:?} are at {places:?} of {body:?}");
    };
    let steps = ["StopIt(True)", "'--remove-tasks --quiet'", "'--install-tasks --quiet'", "'setup undo'"];
    in_order("function TakeAway: String;", &steps);
    let body = setup_procedure(&code, "function TakeAway: String;");
    let removed = body.iter().position(|line| line.contains(steps[1])).expect("it is there once");
    assert_eq!(body[removed + 1..removed + 6], [
        "if Code <> 0 then begin",
        "Result := Said;",
        "RunOurs(App, '--install-tasks --quiet', Code, Again);",
        "Exit;",
        "end;",
    ]);
    in_order(
        "procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);",
        &["StartAgain;", "Say(Refusal);", "Abort;"],
    );
    let whole = code.join(" ");
    for once in ["StopIt(True)", "--remove-tasks", "setup undo", "Abort;"] {
        assert_eq!(whole.matches(once).count(), 1, "{once}");
    }
}

/// The user's settings and passwords go only when somebody says so: "No" is chosen already in the question, and a run
/// that asks nothing takes the switch `/ALL` alone for "Yes". Textual, on every system.
#[test]
fn a_removal_keeps_the_users_data_unless_somebody_says_otherwise() {
    let script = setup_script();
    let code = setup_section(&script, "Code");
    let body = setup_procedure(&code, "function DataGoesToo: Boolean;").join(" ");
    for part in ["mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES", "CompareText(ParamStr(At), '/ALL') = 0"] {
        assert_eq!(body.matches(part).count(), 1, "{part}: {body}");
    }
    let whole = code.join(" ");
    assert_eq!(whole.matches("DataToo := ").count(), 1, "one place decides");
    assert!(whole.contains("if DataToo then Words := Words + ' --all';"), "{whole}");
}

/// Somebody who said "Yes" must not take the data for deleted when `setup undo` never ran and so could say nothing
/// itself. One that did run says what it left. Textual, on every system.
#[test]
fn a_removal_that_could_not_delete_the_users_data_says_so() {
    let script = setup_script();
    let code = setup_section(&script, "Code").join(" ");
    let wanted = "if not RunOurs(Ctl, Words, Code, Said) and DataToo then Said := Said + #13#10 + 'Your settings, \
                  lazymkv''s list of discs and the stored passwords are still there.'; if Code <> 0 then \
                  NotDeleted := Said;";
    assert_eq!(code.matches(wanted).count(), 1, "{wanted}");
}

/// The assembly builds the Setup file from the tree it has checked, after the signing step, since the programs in the
/// tree are signed before Setup takes them in; the file is one of the wanted assets and so in `SHA256SUMS`. Textual, on
/// every system.
#[test]
fn the_setup_file_is_an_asset_of_the_release() {
    let path = release_file("assemble.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    // The place of the one code line that `matches`.
    let at = |what: &str, matches: &dyn Fn(&str) -> bool| -> usize {
        let found: Vec<usize> = (0..code.len()).filter(|at| matches(code[*at])).collect();
        assert_eq!(found.len(), 1, "{what}: {found:?}");
        found[0]
    };
    let signing = at("the signing step", &|line| line.starts_with("Write-Host 'signing: "));
    let checked = at("the tree's check", &|line| line.contains("Get-ReleaseProblem $tree "));
    let built = at("the call of build.ps1", &|line| line.contains(r"'..\installer\build.ps1'"));
    let wanted = at("the wanted assets", &|line| line.starts_with("[string[]]$wanted = "));
    let sums = at("the sums", &|line| line.starts_with("[IO.File]::WriteAllBytes((Join-Path $Out 'SHA256SUMS')"));
    assert!(signing < checked && checked < built, "Setup is built before the tree is signed and checked");
    assert!(built < wanted && wanted < sums, "Setup is built after the look at the assets");
    assert!(code[wanted].contains("\"lazymkv-$version-setup.exe\""), "{}", code[wanted]);
}

/// The list of the libraries inside `mkvmerge.exe`, `mkvtoolnix.library_sources`: fifteen entries, each name and file
/// once and none of them in `not_inside` too, each with a licence, the texts of it, and a mark that the program holds or
/// a reason for having none. zlib's archive is the one that FFmpeg is built from. `packaging/mkvmerge/libraries.sh`
/// holds the list to the recipes and the program.
#[test]
fn the_manifest_lists_each_library_once() {
    let path = release_file("../tools.json");
    let manifest = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).expect("tools.json is JSON");
    let filled = |value: &serde_json::Value| value.as_str().is_some_and(|text| !text.is_empty());

    let listed = manifest["mkvtoolnix"]["library_sources"].as_array().expect("library_sources is a list");
    assert_eq!(listed.len(), 15, "the libraries inside mkvmerge.exe");
    let mut names = BTreeSet::new();
    let mut files = BTreeSet::new();
    for library in listed {
        let name = library["name"].as_str().expect("a library's name");
        assert!(names.insert(name), "{name} is listed twice");
        let file = library["file"].as_str().unwrap_or_else(|| panic!("{name} has no file"));
        assert!(files.insert(file), "two entries have the file {file}");
        assert!(filled(&library["licence"]), "{name} has no licence");
        let texts = library["texts"].as_array().unwrap_or_else(|| panic!("{name} has no list of texts"));
        assert!(!texts.is_empty() && texts.iter().all(filled), "{name} has no texts: {texts:?}");
        let marks = library["marks"].as_array().unwrap_or_else(|| panic!("{name} has no list of marks"));
        assert!(!marks.is_empty() || filled(&library["why"]), "{name} has neither a mark nor a why");
    }

    for other in manifest["mkvtoolnix"]["not_inside"].as_array().expect("not_inside is a list") {
        let name = other["name"].as_str().expect("a name in not_inside");
        assert!(!names.contains(name), "{name} is in library_sources and in not_inside");
    }

    let zlib = listed.iter().find(|library| library["name"] == "zlib").expect("zlib is listed");
    assert_eq!(zlib["url"], manifest["ffmpeg"]["zlib"]["url"]);
    assert_eq!(zlib["sha256"], manifest["ffmpeg"]["zlib"]["sha256"]);
}

/// LS-R7: the gate sees that the sources of the libraries inside `mkvmerge.exe` are listed, and the assembly attaches
/// what is listed. Right after it has read the manifest it refuses a list that is missing or empty, before the first
/// folder of the tree is made and before the first download. Before that folder too, it refuses a `-MkvmergeLibraries`
/// with more than its two files, with a link, or with an empty file of licence texts. Before the first download and
/// before anything is copied into `-Out`, it unpacks the archive, refuses anything beside its one folder, and throws
/// what `Get-LibrarySourcesProblem` finds wrong with that folder, given the text of `Get-LibrarySourcesText`
/// (`the_library_sources_check_names_the_first_problem` runs that function on Windows). The archive is one of the
/// assets, its line is in `licenses\SOURCES.txt`, and the file of the licence texts is in `licenses\`. Textual, on
/// every system.
#[test]
fn the_assembly_attaches_the_library_sources() {
    let path = release_file("assemble.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    assert!(!text.contains("does not attach them yet"), "the assembly still refuses a list");
    let code = code_lines(&text);
    // The place of the first code line that `matches`.
    let first = |what: &str, matches: &dyn Fn(&str) -> bool| -> usize {
        code.iter().position(|line| matches(line)).unwrap_or_else(|| panic!("no code line is {what}"))
    };
    // The place of the first code line that is `whole`.
    let line_at = |whole: &str| -> usize { first(whole, &|line| line == whole) };

    let read = first("the manifest's reading", &|line| line.starts_with("$manifest = "));
    assert_eq!(
        code[read + 1..read + 3],
        [
            "$librarySources = @($manifest.mkvtoolnix.library_sources | Where-Object { $null -ne $_ })",
            "if ($librarySources.Count -eq 0) {",
        ],
        "the check stands right after the manifest's reading"
    );
    assert!(code[read + 3].starts_with("throw "), "{}", code[read + 3]);
    // The thrown sentence is written as quoted pieces that PowerShell joins.
    let thrown = code[read + 3..].iter().take_while(|line| **line != "}").copied().collect::<Vec<_>>().join(" ");
    let sentence: String = thrown.split('\'').skip(1).step_by(2).collect();
    assert_eq!(
        sentence,
        "mkvtoolnix.library_sources lists nothing, and a release attaches the sources of the libraries inside \
         mkvmerge.exe"
    );
    let made = first("the first folder", &|line| line.starts_with("New-Folder "));
    let fetched = first("the first download", &|line| line.contains("Get-Mkvmerge ") || line.contains("Get-Pinned "));
    assert!(read + 3 < made, "a folder is made before the check: {}", code[made]);
    assert!(read + 3 < fetched, "something is fetched before the check: {}", code[fetched]);

    let exact = line_at("if ($libraryEntries.Count -ne 2 -or $libraryLinks.Count -ne 0) {");
    let empty = line_at(
        "if ((Get-Item -LiteralPath $libraryTexts -Force).Length -eq 0) { throw \"$libraryTexts is empty\" }",
    );
    assert!(exact < made && empty < made, "a folder is made before -MkvmergeLibraries is checked: {}", code[made]);

    let into_out = first("the first copy into -Out", &|line| {
        line.starts_with("Copy-Bytes ") && names_variable(line, "$Out")
    });
    let unpacked = line_at("& 7z x $libraryArchive \"-o$libraryUnpacked\" -y");
    let beside = line_at(
        "if ($entry.Name -cne $libraryName -or $entry.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {",
    );
    assert_eq!(
        code[beside + 1],
        "throw \"the archive of the library sources holds $($entry.Name), which the list does not name\""
    );
    let listed = line_at("$libraryList = Get-LibrarySourcesText $manifest");
    assert_eq!(
        code[listed + 1..listed + 3],
        [
            "$libraryProblem = Get-LibrarySourcesProblem $libraryFolder $libraryList",
            "if ($libraryProblem -ne '') { throw $libraryProblem }",
        ],
        "the folder is held to the list, and what is wrong with it ends the assembly"
    );
    assert!(unpacked < beside && beside < listed, "the steps' order: {unpacked}, {beside}, {listed}");
    assert!(listed + 2 < fetched, "something is fetched before the archive is checked: {}", code[fetched]);
    assert!(listed + 2 < into_out, "-Out gets a file before the archive is checked: {}", code[into_out]);

    line_at("$libraryName = \"mkvmerge-$mkvVersion-library-sources\"");
    line_at("$libraryArchiveName = \"$libraryName.tar\"");
    line_at("Copy-Bytes $libraryArchive (Join-Path $Out $libraryArchiveName)");
    line_at("[string[]]$wanted = @($zipName, \"lazymkv-$version-setup.exe\", $libraryArchiveName) +");
    let sixth = line_at("$sourceLines += \"$(Get-Sha256 $libraryArchive)  $libraryArchiveName`n\"");
    let written = first("the writing of licenses\\SOURCES.txt", &|line| {
        line.starts_with("[IO.File]::WriteAllBytes((Join-Path $licenses 'SOURCES.txt')")
    });
    assert!(sixth < written, "licenses\\SOURCES.txt is written without the archive's line");
    line_at("Copy-Bytes $libraryTexts (Join-Path $licenses 'mkvmerge-libraries.txt')");
}

/// LS-R7: what `Get-LibrarySourcesText` returns for the made-up manifest of `packaging/mkvmerge` is that folder's
/// `SOURCES.txt`, byte for byte, which `packaging/mkvmerge/selftest.sh` holds `libraries.sh list` to. PowerShell
/// compares the bytes itself, as above.
#[cfg(windows)]
#[test]
fn the_library_sources_text_is_the_scripts() {
    let call = format!(
        "$manifest = [IO.File]::ReadAllText('{manifest}') | ConvertFrom-Json\r\n\
         $text = Get-LibrarySourcesText $manifest\r\n\
         $have = [Convert]::ToBase64String((New-Object System.Text.UTF8Encoding -ArgumentList $false).GetBytes($text))\r\n\
         $want = [Convert]::ToBase64String([IO.File]::ReadAllBytes('{list}'))\r\n\
         if ($have -ceq $want) {{ 'equal' }} else {{ 'differ: ' + $have }}",
        manifest = quoted(&release_file("../mkvmerge/fixtures/tools.json")),
        list = quoted(&release_file("../mkvmerge/fixtures/SOURCES.txt")),
    );
    let output = define_and_call(&release_file("tree.ps1"), &["Get-LibrarySourcesText"], &[], &call);
    assert_eq!(output, "equal");
}

/// LS-R7: `Get-LibrarySourcesProblem` passes a folder with the two listed files, `README.txt` and a `SOURCES.txt` that
/// is the list, and otherwise names the first problem: `SOURCES.txt` missing or another list, a listed file or
/// `README.txt` missing, anything more (a folder, a name in another letter case and a hidden file too), or a file with
/// another SHA-256. The problems are made from the last kind to the first, and the earlier ones stay, so the answers
/// show the order too; only the extra things take each other's place. The three hashes are those of the texts `a`, `b`
/// and `c`. The folder is made inside the PowerShell call in the temp folder and removed afterwards.
#[cfg(windows)]
#[test]
fn the_library_sources_check_names_the_first_problem() {
    let folder = std::env::temp_dir().join(unique("lazymkv-library-sources"));
    let of_a = "ca978112ca1bbdcafac231b39a23dc4da786eff8147c4e72b9807785afee48bb";
    let of_b = "3e23e8160039594a33894f6564e1b1348bbd7a0088d42c4acb73eeaed59c009d";
    let of_c = "2e7d2c03a9507ae265ecf5b5356885a53393a2029d241394997265a1a25aefc6";
    let call = format!(
        "$root = '{folder}'\r\n\
         $list = \"{of_a}  made-a.tar`n{of_b}  made-b.tar`n\"\r\n\
         function Say([string]$label) {{ $label + ': ' + (Get-LibrarySourcesProblem $root $list) }}\r\n\
         function Put([string]$file, [string]$text) {{ [IO.File]::WriteAllText((Join-Path $root $file), $text) }}\r\n\
         function Drop([string]$file) {{ Remove-Item -LiteralPath (Join-Path $root $file) -Recurse -Force }}\r\n\
         New-Item -ItemType Directory -Path $root | Out-Null\r\n\
         try {{\r\n\
             Put 'SOURCES.txt' $list\r\n\
             Put 'README.txt' 'made up'\r\n\
             Put 'made-a.tar' 'a'\r\n\
             Put 'made-b.tar' 'b'\r\n\
             Say 'full'\r\n\
             Put 'made-b.tar' 'c'\r\n\
             Say 'second changed'\r\n\
             Put 'made-a.tar' 'c'\r\n\
             Say 'both changed'\r\n\
             Put 'extra.txt' ''\r\n\
             Say 'extra'\r\n\
             Drop 'extra.txt'\r\n\
             New-Item -ItemType Directory -Path (Join-Path $root 'folder') | Out-Null\r\n\
             Say 'folder instead'\r\n\
             Drop 'folder'\r\n\
             Drop 'made-b.tar'\r\n\
             Put 'MADE-b.tar' 'b'\r\n\
             Say 'other case instead'\r\n\
             Drop 'MADE-b.tar'\r\n\
             Put 'made-b.tar' 'c'\r\n\
             Put 'hidden.txt' ''\r\n\
             (Get-Item -LiteralPath (Join-Path $root 'hidden.txt')).Attributes = 'Hidden'\r\n\
             Say 'hidden instead'\r\n\
             Drop 'README.txt'\r\n\
             Say 'no readme'\r\n\
             Drop 'made-b.tar'\r\n\
             Say 'no made-b'\r\n\
             Put 'SOURCES.txt' ($list.Replace(\"`n\", \"`r`n\"))\r\n\
             Say 'other list'\r\n\
             Drop 'SOURCES.txt'\r\n\
             Say 'no list'\r\n\
         }} finally {{\r\n\
             Remove-Item -LiteralPath $root -Recurse -Force\r\n\
         }}",
        folder = quoted(&folder),
    );
    let output = define_and_call(&release_file("tree.ps1"), &["Get-LibrarySourcesProblem"], &[], &call);
    let archive = "the archive of the library sources";
    let unlisted = "which the list does not name";
    assert_eq!(
        output.lines().map(str::trim).collect::<Vec<_>>(),
        [
            "full:".to_owned(),
            format!("second changed: {archive} holds made-b.tar with SHA-256 {of_c}, not the manifest's {of_b}"),
            format!("both changed: {archive} holds made-a.tar with SHA-256 {of_c}, not the manifest's {of_a}"),
            format!("extra: {archive} holds extra.txt, {unlisted}"),
            format!("folder instead: {archive} holds folder, {unlisted}"),
            format!("other case instead: {archive} holds MADE-b.tar, {unlisted}"),
            format!("hidden instead: {archive} holds hidden.txt, {unlisted}"),
            format!("no readme: {archive} lacks README.txt"),
            format!("no made-b: {archive} lacks made-b.tar"),
            format!("other list: {archive} holds another list than packaging/tools.json"),
            format!("no list: {archive} lacks SOURCES.txt"),
        ],
        "{}",
        redacted(&output)
    );
    assert!(!folder.exists(), "the call left {}", redacted(&folder.display().to_string()));
}

/// MR4-R4 and MR4-R6: the release workflow builds the launcher by its own script before the five programs, so no
/// other package's build can change its bytes; it calls the menu runtime's workflow once and never the launcher's,
/// which calls the same one; the package job waits for the workflows it calls; a change to the runtime's workflow runs
/// it; and the runtime's three files are held to the manifest before the assembly. Textual, on every system.
#[test]
fn the_release_workflow_builds_the_launcher_first_and_alone() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    // The place of the first code line that holds `part`.
    let at = |part: &str| -> usize {
        code.iter().position(|line| line.contains(part)).unwrap_or_else(|| panic!("no code line holds {part}"))
    };

    let five = "cargo build --locked --release -p lazymkv-engine";
    let launcher = at("packaging/menu-launch/build.sh \"$RUNNER_TEMP/menu-launch\"");
    assert!(launcher < at(five), "the launcher is built after the five programs");
    // The desktop app's build is the other one: a job and a workspace of its own, below.
    let builds: Vec<&str> =
        code.iter().copied().filter(|line| line.contains("cargo build") && line.contains(" -p ")).collect();
    assert_eq!(builds.len(), 1, "{builds:?}");
    assert!(!builds[0].contains("lazymkv-menu-launch"), "{}", builds[0]);

    let called = "uses: ./.github/workflows/menu-runtime.yml";
    assert_eq!(code.iter().filter(|line| **line == called).count(), 1, "{called}");
    assert!(!code.iter().any(|line| line.starts_with("uses:") && line.contains("menu-launch.yml")));
    assert_eq!(code[at(called) - 2], "menu-runtime:", "the job that calls the runtime's workflow");
    at("needs: [ffmpeg, menu-runtime, mkvmerge-libraries, app]");

    let paths = &code[at("paths:")..at("workflow_dispatch:")];
    assert!(paths.iter().any(|line| line.contains("'.github/workflows/menu-runtime.yml'")), "{paths:?}");

    let held = at("bash packaging/release/gate.sh menu-runtime-hashes ");
    assert!(held < at("& $script -Bin "), "the runtime's files are held to the manifest after the assembly");
    at("-MenuLaunch (Join-Path $env:RUNNER_TEMP 'menu-launch')");
    at("-MenuRuntime (Join-Path $env:RUNNER_TEMP 'menu-runtime-windows-x64')");

    at("here=\"$(SOURCES='' bash packaging/menu-runtime/inputs-digest.sh)\"");
    at("if [ \"${#lines[@]}\" -ne 3 ]; then");
    at("parts=(ffmpeg menu-runtime menu-launch)");
}

/// LS-R8: the release workflow calls the workflow that builds the sources of the libraries inside `mkvmerge.exe`, runs
/// on a change to it, and gives what it built to the assembly. The assembly's files are uploaded as two artifacts, the
/// archive of those sources alone in the second. The publish job downloads both into one folder before it checks
/// `SHA256SUMS`, which names that archive, and checks them before the gate. No draft is made when the tag has a release
/// or a draft already. After the draft is made, the names of its files are held to the folder's. Textual, on every
/// system.
#[test]
fn the_release_workflow_attaches_the_library_sources() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    // The place of the first code line that holds `part`.
    let at = |part: &str| -> usize {
        code.iter().position(|line| line.contains(part)).unwrap_or_else(|| panic!("no code line holds {part}"))
    };

    let called = "uses: ./.github/workflows/mkvmerge-libraries.yml";
    assert_eq!(code.iter().filter(|line| **line == called).count(), 1, "{called}");
    assert_eq!(code[at(called) - 2], "mkvmerge-libraries:", "the job that calls the libraries' workflow");
    let paths = &code[at("paths:")..at("workflow_dispatch:")];
    assert!(paths.iter().any(|line| line.contains("'.github/workflows/mkvmerge-libraries.yml'")), "{paths:?}");

    // The assembly gets the folder that the two files were downloaded into.
    let fetched = at("name: mkvmerge-libraries");
    assert_eq!(code[fetched + 1], "path: ${{ runner.temp }}/mkvmerge-libraries");
    let assembled = at("-MkvmergeLibraries (Join-Path $env:RUNNER_TEMP 'mkvmerge-libraries')");
    assert!(fetched < assembled, "the assembly runs before the download");

    // The jobs before and after the package job upload files of their own, and so does its last upload, the second
    // Setup file.
    let package = code.iter().position(|line| *line == "package:").expect("release.yml has no package job");
    let install = code.iter().position(|line| *line == "install:").expect("release.yml has no install job");
    let upload = "uses: actions/upload-artifact@v4";
    let uploads: Vec<usize> = (package..install).filter(|&i| code[i] == upload).collect();
    assert_eq!(uploads.len(), 3, "{uploads:?}");
    // Each upload step whole, and the line that follows it.
    assert_eq!(
        code[uploads[0] + 1..uploads[0] + 9],
        [
            "with:",
            "name: lazymkv-release-dry-run",
            "path: |",
            "${{ runner.temp }}/release-dry-run",
            "!${{ runner.temp }}/release-dry-run/mkvmerge-*-library-sources.tar",
            "if-no-files-found: error",
            "retention-days: 14",
            "- name: Upload the library sources",
        ]
    );
    assert_eq!(
        code[uploads[1] + 1..uploads[1] + 8],
        [
            "with:",
            "name: lazymkv-release-library-sources",
            "path: ${{ runner.temp }}/release-dry-run/mkvmerge-*-library-sources.tar",
            "if-no-files-found: error",
            "compression-level: 0",
            "retention-days: 14",
            "- name: Upload the second Setup file",
        ]
    );

    let publish = &code[at("publish:")..];
    // The place of the publish job's first code line that is `whole`.
    let place = |whole: &str| -> usize {
        publish.iter().position(|line| *line == whole).unwrap_or_else(|| panic!("publish has no line {whole}"))
    };
    let summed = place(r#"(cd "$RUNNER_TEMP/release" && sha256sum --check --strict SHA256SUMS)"#);
    for name in ["name: lazymkv-release-dry-run", "name: lazymkv-release-library-sources"] {
        let download = place(name);
        assert_eq!(
            publish[download - 2..download + 2],
            ["uses: actions/download-artifact@v4", "with:", name, "path: ${{ runner.temp }}/release"]
        );
        assert!(download < summed, "{name} is downloaded after SHA256SUMS is checked");
    }
    let gate = place(r#"bash packaging/release/gate.sh publish "$GITHUB_REF" "$versions""#);
    assert!(summed < gate, "the gate publishes before SHA256SUMS is checked");

    // The look for an earlier release of the tag, the draft, and its names against the folder's, in the step's order.
    let steps = [
        place(r#"tags="$(gh release list --limit 100 --json tagName --jq '.[].tagName')""#),
        place(r#"if grep -qxF -- "$GITHUB_REF_NAME" <<< "$tags"; then"#),
        place(r#"gh release create "$GITHUB_REF_NAME" --draft --verify-tag --title "lazymkv $VERSION" \"#),
        place(r#"--notes-file "$RUNNER_TEMP/release-notes.md" "$RUNNER_TEMP"/release/* || created=$?"#),
        place(r#"if ! names="$(gh release view "$GITHUB_REF_NAME" --json assets --jq '.assets[].name')"; then"#),
        place(r#"folder="$RUNNER_TEMP/folder-names.txt""#),
        place(r#"draft="$RUNNER_TEMP/draft-names.txt""#),
        place(r#"printf '%s\n' "$names" | LC_ALL=C sort > "$draft""#),
        place(r#"(cd "$RUNNER_TEMP/release" && printf '%s\n' * | LC_ALL=C sort) > "$folder""#),
        place(r#"lacking="$(LC_ALL=C comm -23 "$folder" "$draft" | paste -sd ' ' -)""#),
        place(r#"extra="$(LC_ALL=C comm -13 "$folder" "$draft" | paste -sd ' ' -)""#),
        place(r#"if [ -n "$lacking$extra" ]; then"#),
        place(r#"if [ "$created" -ne 0 ]; then"#),
    ];
    assert!(steps.windows(2).all(|pair| pair[0] < pair[1]), "the steps' order: {steps:?}");
    // The four refusals: each ends the step, and says what to delete by hand and that the job deletes nothing.
    let [_, there, _, _, unread, .., differ, broke] = steps;
    for refusal in [there, unread, differ, broke] {
        assert!(publish[refusal + 1].starts_with("echo \"::error::"), "{}", publish[refusal + 1]);
        let said = publish[refusal + 2];
        assert!(said.contains("by hand") && said.ends_with("this job deletes nothing.\""), "{said}");
        assert_eq!(publish[refusal + 3..refusal + 5], ["exit 1", "fi"]);
    }
    assert!(publish[unread + 1].contains("ended with status $created."), "{}", publish[unread + 1]);
    assert!(!code.iter().any(|line| line.contains("gh release delete")), "the workflow deletes a release");
    assert!(!code.iter().any(|line| line.contains("continue-on-error")), "a failure that does not count");
}

/// LS-R9: the workflow that builds the two files runs the script's self-test, fetches, takes `mkvmerge.exe` out of the
/// portable archive, checks the list against it, and only then writes and uploads the files, each once. The step that
/// fetches prints git's version first, since the recipes' hash is of git's own output. Only a run on main saves the
/// downloads, a push starts it on main alone, and it may only read. Textual, on every system.
#[test]
fn the_libraries_workflow_checks_before_it_uploads() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/mkvmerge-libraries.yml");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    // The place of the one code line that holds `part`.
    let once = |part: &str| -> usize {
        let found: Vec<usize> = (0..code.len()).filter(|&i| code[i].contains(part)).collect();
        assert_eq!(found.len(), 1, "{part}: {found:?}");
        found[0]
    };

    let steps = [
        once("packaging/mkvmerge/selftest.sh"),
        once("libraries.sh fetch "),
        once("7z e "),
        once("sha256sum \"$RUNNER_TEMP/mkvmerge/mkvmerge.exe\""),
        once("libraries.sh check "),
        once("libraries.sh bundle "),
        once("uses: actions/upload-artifact@v4"),
    ];
    assert!(steps.windows(2).all(|pair| pair[0] < pair[1]), "the steps' order: {steps:?}");
    // The commands whole, so that nothing can be written behind one that would hide its failure.
    let [selftest, fetch, _, hashed, check, bundle, _] = steps;
    assert_eq!(code[selftest], "run: bash packaging/mkvmerge/selftest.sh");
    assert_eq!(
        code[fetch - 3..fetch + 1],
        [
            "run: |",
            "set -euo pipefail",
            "git --version",
            r#"bash packaging/mkvmerge/libraries.sh fetch "$RUNNER_TEMP/mkvmerge-downloads""#,
        ]
    );
    assert_eq!(code[hashed], r#"sha256sum "$RUNNER_TEMP/mkvmerge/mkvmerge.exe""#);
    assert_eq!(
        code[check..check + 2],
        [
            r#"bash packaging/mkvmerge/libraries.sh check "$RUNNER_TEMP/mkvmerge-downloads" \"#,
            r#""$RUNNER_TEMP/mkvmerge/mkvmerge.exe""#,
        ]
    );
    assert_eq!(
        code[bundle..bundle + 2],
        [
            r#"bash packaging/mkvmerge/libraries.sh bundle "$RUNNER_TEMP/mkvmerge-downloads" \"#,
            r#""$RUNNER_TEMP/mkvmerge-libraries""#,
        ]
    );

    let save = once("uses: actions/cache/save@v4");
    assert_eq!(code[save - 1], "if: steps.downloads.outputs.cache-hit != 'true' && github.ref == 'refs/heads/main'");
    // The action that restores and saves in one saves on every ref.
    assert!(!code.iter().any(|line| line.contains("uses: actions/cache@")), "a cache is saved on any ref");

    // The triggers and the permissions, whole: main is the only branch, and no job asks for more.
    let line_at = |whole: &str| -> usize {
        code.iter().position(|line| *line == whole).unwrap_or_else(|| panic!("no code line is {whole}"))
    };
    assert_eq!(
        code[line_at("on:")..line_at("jobs:")],
        [
            "on:",
            "push:",
            "branches: [main]",
            "paths: ['packaging/tools.json', 'packaging/mkvmerge/**', '.github/workflows/mkvmerge-libraries.yml']",
            "workflow_dispatch:",
            "workflow_call:",
            "permissions:",
            "contents: read",
        ]
    );
    once("permissions:");
    assert!(!code.iter().any(|line| line.contains("continue-on-error")), "a failure that does not count");
}

/// The lines of one job of a workflow, from its name to the next job's.
fn job<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let head = format!("  {name}:");
    let mut lines = text.lines().skip_while(|line| *line != head);
    assert!(lines.next().is_some(), "no job {name}");
    lines
        .take_while(|line| line.is_empty() || line.starts_with("    ") || line.trim_start().starts_with('#'))
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// The release builds `lazymkv.exe` in a job of its own, in the app's workspace with its own lock file and target
/// folder, restores the cache that `app.yml` saves (`scope.sh selftest` compares the two) and saves none, only on a
/// pull request, checks that the program needs no Visual C++ runtime, and hands it to the package job, which the
/// publish job waits for too. A change of the app alone runs the workflow. Textual, on every system.
#[test]
fn the_release_workflow_builds_the_app_in_a_job_of_its_own() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    let release = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let app = job(&release, "app");
    for line in [
        "working-directory: crates/ui",
        "run: cargo build --release --locked",
        "uses: actions/cache/restore@v4",
        "if: github.event_name == 'pull_request'",
        "~/.cargo/registry/index",
        "~/.cargo/registry/cache",
        "crates/ui/target",
        "foreach ($runtime in @('VCRUNTIME140', 'MSVCP140')) {",
        "name: lazymkv-app-windows-x64",
        "path: crates/ui/target/release/lazymkv.exe",
    ] {
        assert!(app.contains(&line), "the app's job lacks {line}: {app:?}");
    }
    assert!(!app.iter().any(|line| line.contains("cache/save") || line.contains("demo")), "{app:?}");
    assert!(!app.iter().any(|line| line.contains("kept-downloads")), "the app's job downloads no pinned file");

    let package = job(&release, "package");
    assert!(package.contains(&"needs: [ffmpeg, menu-runtime, mkvmerge-libraries, app]"), "{package:?}");
    assert!(package.contains(&"name: lazymkv-app-windows-x64"), "{package:?}");
    assert!(package.iter().any(|line| line.contains("-App (Join-Path $env:RUNNER_TEMP 'app')")), "{package:?}");
    let publish = job(&release, "publish");
    let needs = publish.iter().find_map(|line| line.strip_prefix("needs: [")?.strip_suffix(']'));
    let needs: Vec<&str> = needs.expect("the publish job waits for others").split(", ").collect();
    for other in ["package", "gate-selftest", "app"] {
        assert!(needs.contains(&other), "the publish job does not wait for {other}: {needs:?}");
    }
    assert!(!code_lines(&release).iter().any(|line| line.contains("!crates/")), "a part of the crates is left out");
}

/// The installer's plan, task 6: Setup is run on a Windows of its own for each part that `install-test.ps1` knows, a
/// failed part ends no other, and a draft release waits for all of them. The package job builds a second Setup file for
/// it, with a retired file of its own, and that one is not among the release's files. Textual, on every system.
#[test]
fn the_release_workflow_runs_each_part_of_the_install_test() {
    let path = installer_file("install-test.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let script = code_lines(&text);
    let set = "[Parameter(Mandatory = $true)][ValidateSet(";
    let known = script
        .iter()
        .find_map(|line| line.strip_prefix(set)?.strip_suffix(")][string]$Part,"))
        .expect("install-test.ps1 names its parts in the ValidateSet of -Part");
    let known: Vec<&str> = known.split(", ").map(|part| part.trim_matches('\'')).collect();
    for part in ["update", "refused", "window"] {
        assert!(known.contains(&part), "install-test.ps1 has no part {part}: {known:?}");
    }
    for part in &known {
        let runs = format!("'{part}' {{ Test-");
        assert!(script.iter().any(|line| line.starts_with(&runs)), "install-test.ps1 knows {part} and does not run it");
    }

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    let release = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let install = job(&release, "install");
    for line in [
        "needs: package",
        "runs-on: windows-latest",
        "fail-fast: false",
        &format!("part: [{}]", known.join(", ")),
        "name: lazymkv-release-dry-run",
        "name: lazymkv-update-setup",
        "if: always()",
        "name: lazymkv-install-${{ matrix.part }}",
    ] {
        assert!(install.contains(&line), "the install job lacks {line}: {install:?}");
    }
    assert!(install.iter().any(|line| line.contains(r"'packaging\installer\install-test.ps1'")), "{install:?}");

    let package = job(&release, "package");
    let at = |part: &str| -> usize {
        let found = package.iter().position(|line| line.contains(part));
        found.unwrap_or_else(|| panic!("the package job lacks {part}: {package:?}"))
    };
    assert!(at(r"'packaging\release\assemble.ps1'") < at(r"'packaging\installer\build.ps1'"));
    at(r"bin\retired-test.txt");
    at("-Out (Join-Path $env:RUNNER_TEMP 'update-setup')");
    at("name: lazymkv-update-setup");
    at("path: ${{ runner.temp }}/update-setup");
    let publish = job(&release, "publish");
    assert!(publish.contains(&"needs: [package, install, gate-selftest, app]"), "{publish:?}");
}

/// SP-E104: nothing else shows that a real engine starts the real app. Where no `lazymkv.exe` ran before, as on
/// GitHub's runner, a run in which the tree's app does not come fails, and what the engine wrote about it is printed
/// before that. The engine starts none from a folder that an ordinary program can change (SH-R13), so the workflow
/// unpacks the zip directly below `%ProgramFiles%`, in a folder of the run's own. Textual, on every system; on Windows
/// the wait is called beside a stand-in.
#[test]
fn the_smoke_run_sees_the_engine_start_the_desktop_app() {
    let path = release_file("smoke.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    let at = |part: &str| -> usize {
        let found = code.iter().position(|line| line.contains(part));
        found.unwrap_or_else(|| panic!("smoke.ps1 lacks {part}"))
    };
    let steps = [
        "$appBefore = @(Get-Process -Name 'lazymkv' -ErrorAction SilentlyContinue).Count -gt 0",
        "$watcher = Start-Process ",
        "an engine answered status again after",
        "$appSeconds = Wait-App $appExe 30",
        "Where-Object { $_.Contains('the desktop app') }",
        "foreach ($line in $appLines) { Write-Line \"  $line\" }",
        "} elseif ($appBefore) {",
        "throw \"the engine did not start the tree's desktop app within 30 s\"",
        "Write-Line 'the engine was started again, stopped, and the watcher exited 0'",
    ];
    for pair in steps.windows(2) {
        assert!(at(pair[0]) < at(pair[1]), "{} does not come before {}", pair[0], pair[1]);
    }

    let workflow = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    let release = fs::read_to_string(&workflow).unwrap_or_else(|error| panic!("{}: {error}", workflow.display()));
    let package = job(&release, "package");
    let root = "$root = Join-Path $env:ProgramFiles \"lazymkv-smoke-$env:GITHUB_RUN_ID\"";
    assert!(package.contains(&root), "{package:?}");
    assert!(package.iter().any(|line| line.contains("& $script -Zip $zips[0].FullName -Root $root")), "{package:?}");

    #[cfg(windows)]
    {
        let (_scratch, root) = long_scratch("lazymkv-smoke-wait");
        let _app = StandInApp::start(&root.join(r"tree\bin"));
        let call = format!(
            "'there: ' + (Wait-App '{}' 30)\r\n'not there: ' + (Wait-App '{}' 1)",
            quoted(&root.join(r"tree\bin\lazymkv.exe")),
            quoted(&root.join(r"other\bin\lazymkv.exe"))
        );
        let output = define_and_call(&path, &["Get-Apps", "Wait-App"], &call);
        let lines: Vec<&str> = output.lines().map(str::trim).collect();
        assert_eq!(lines.len(), 2, "{}", redacted(&output));
        let seconds = lines[0].strip_prefix("there: ").and_then(|seconds| seconds.parse::<u32>().ok());
        assert!(seconds.is_some_and(|seconds| seconds < 30), "{}", redacted(&output));
        assert_eq!(lines[1], "not there: -1");
    }
}

/// The smoke run's watched engine starts the tree's `lazymkv.exe`, which `lazymkvctl stop` leaves running. The script
/// ends it, also after a failure, only after the watcher and the engines, so that none starts it again, and by its full
/// path, so that no other `lazymkv.exe` is ended. It removes the app's folder only when it was not there before.
/// Textual, on every system; on Windows the two functions are called beside stand-ins.
#[test]
fn the_smoke_run_ends_the_desktop_app_of_its_tree() {
    let path = release_file("smoke.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    let at = |part: &str| -> usize {
        let found = code.iter().position(|line| line.contains(part));
        found.unwrap_or_else(|| panic!("smoke.ps1 lacks {part}"))
    };
    at("$appExe = Join-Path $tree 'bin\\lazymkv.exe'");
    at("foreach ($program in @($engineExe, $ctl, $launcher, $appExe)) {");
    at("if ($path -ine $Program -or $app.HasExited) { continue }");
    let finally = at("} finally {");
    let ended = at("Stop-Apps $appExe");
    assert!(ended > finally, "the app is not ended after a failure");
    for before in ["$watcher.Kill()", "$child.Kill()", "$engine.Kill()"] {
        assert!(at(before) < ended, "the app is ended before {before}");
    }
    assert!(at("$appDataMade = -not (Test-Path -LiteralPath $appData)") < at("$watcher = Start-Process "));
    assert!(ended < at("if ($appDataMade -and (Test-Path -LiteralPath $appData)) {"));
    for by_name in ["Stop-Process -Name", "taskkill"] {
        assert!(!text.contains(by_name), "smoke.ps1 ends programs by name: {by_name}");
    }

    #[cfg(windows)]
    {
        let (_scratch, root) = long_scratch("lazymkv-smoke-app");
        let mut own = StandInApp::start(&root.join(r"tree\bin"));
        let mut other = StandInApp::start(&root.join(r"other\bin"));
        let program = root.join(r"TREE\bin\lazymkv.exe");
        let call = format!("Stop-Apps '{}'", quoted(&program));
        define_and_call(&path, &["Get-Apps", "Stop-Apps", "Write-Line", "Hide-Names"], &call);
        assert!(!own.runs(), "the tree's app runs on");
        assert!(other.runs(), "another lazymkv.exe was ended");
    }
}

/// MR4-R11: the smoke run asks the shipped launcher one question, before it starts the engine: with no argument the
/// launcher must exit 64 with its usage line, and the line must not say that a protection was left out, as a test
/// build's does. Textual, on every system.
#[test]
fn the_smoke_run_asks_the_shipped_launcher() {
    let path = release_file("smoke.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    let started = code
        .iter()
        .position(|line| line.starts_with("$engine = Start-Process "))
        .expect("the smoke run starts the engine");
    let before = &code[..started];
    // The place of the first such line that holds `part`.
    let at = |part: &str| -> usize {
        let found = before.iter().position(|line| line.contains(part));
        found.unwrap_or_else(|| panic!("before the engine is started: {part}"))
    };
    assert!(at("owner O:BA on") < at("Invoke-Program $launcher"), "the launcher runs before the tree is read back");
    for part in [
        "'bin\\lazymkv-menu-launch.exe'",
        "Invoke-Program $launcher '' 30",
        "-ne 64",
        "$asked.Err -ne ''",
        "SBRUN rc=64 cause=refused reason=usage( |\\z)",
        "Contains('left_out=')",
    ] {
        at(part);
    }
}

/// An engine that a start refused leaves its reason in the machine's data folder, and the status before the start
/// then prints it as a second line. So only the first line is compared. Textual, on every system.
#[test]
fn the_smoke_run_takes_the_first_line_of_a_missing_engine() {
    let path = release_file("smoke.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let part = "($before.Err.Trim() -split '\\r?\\n')[0] -ne 'lazymkvctl: no engine is running'";
    assert!(code_lines(&text).join("\n").contains(part), "smoke.ps1 lacks {part}");
}

/// MR4-R12: the smoke run starts the engine on a fresh data folder, so agent mode is off and the menu rows pass either
/// way; it therefore holds two of them to what they found. Their details are the engine's words, which the engine joins
/// from the parts looked for here. Textual, on every system.
#[test]
fn the_smoke_run_reads_what_the_menu_rows_found() {
    let path = release_file("smoke.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text).join("\n");
    for part in [
        "Name = 'menu_runtime'",
        "Name = 'menu_launcher'",
        "Name = 'menu_access'",
        "Name = 'menu_java'",
        "'menu-runtime\\runtime.json'",
        "'agent mode is off; found, files unchanged'",
        "'agent mode is off; beside the engine'",
        "$check.detail -cne $want.Detail",
        "$check.found -cne 'resources' -or $path -ne $runtimeFile",
    ] {
        assert!(code.contains(part), "smoke.ps1 lacks {part}");
    }
    let engine = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("engine").join("src");
    let engine = engine.join("selftest_menu.rs");
    let source = fs::read_to_string(&engine).unwrap_or_else(|error| panic!("{}: {error}", engine.display()));
    for part in [
        r#"const MODE_OFF: &str = "agent mode is off; ";"#,
        r#"const FILES_UNCHANGED: &str = "found, files unchanged";"#,
        r#"const LAUNCHER_BESIDE: &str = "beside the engine";"#,
        r#"format!("{MODE_OFF}{}", row.detail)"#,
    ] {
        assert!(source.contains(part), "selftest_menu.rs lacks {part}");
    }
}

/// The installer's tasks, task 5: once no engine runs any more, the smoke run asks the shipped lazymkvctl whether
/// lazymkv can be installed. A hosted runner must be told yes. Elsewhere the code is only printed, and the sentence too
/// when the code is 0, since a refusal can name an account. Textual, on every system.
#[test]
fn the_smoke_run_asks_whether_lazymkv_can_be_installed() {
    let path = release_file("smoke.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    let mut from = 0;
    for part in [
        "'the engine was started again, stopped, and the watcher exited 0'",
        "$setup = Invoke-Program $ctl 'setup check' ",
        "$said = ''",
        "if ($env:GITHUB_ACTIONS -or $setup.Code -eq 0) { $said = \": $($setup.Out.Trim())",
        "Write-Line \"lazymkvctl setup check exited $($setup.Code)$said\"",
        "if ($env:GITHUB_ACTIONS -and $setup.Code -ne 0) { throw ",
        "$status = 'ok'",
    ] {
        let found = code[from..].iter().position(|line| line.contains(part));
        from += found.unwrap_or_else(|| panic!("smoke.ps1 lacks, in this order: {part}")) + 1;
    }
}

/// `lazymkv`'s own FFmpeg has the parts its copy of a rip needs: the `setts` bitstream filter and the `pipe` protocol,
/// beside the muxers and the demuxer it had. `configure` only warns about a part it does not know, so the script also
/// looks for the two parts' defines and stops without them. Textual, on every system: the lines of `build.sh`.
///
/// Def: FM-1. Use: FM-1.
#[test]
fn the_ffmpeg_build_has_the_parts_the_copy_needs() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("packaging");
    let path = path.join("ffmpeg").join("build.sh");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let code = code_lines(&text);
    let start = code.iter().position(|line| *line == "configure_args=(").expect("build.sh has no configure_args=(");
    let length = code[start..].iter().position(|line| *line == ")").expect("configure_args has no end");
    let block = &code[start + 1..start + length];
    for line in [
        "--enable-bsf=setts",
        "--enable-protocol=file,pipe",
        "--enable-muxer=matroska,null,streamhash",
        "--enable-demuxer=matroska",
    ] {
        assert!(block.contains(&line), "build.sh's configure block lacks the line {line}");
    }
    for line in [
        "for define in 'CONFIG_SETTS_BSF 1' 'CONFIG_PIPE_PROTOCOL 1'; do",
        r##"grep -qx "#define $define" config_components.h || fail "config_components.h lacks '#define $define'""##,
    ] {
        assert!(code.contains(&line), "build.sh lacks the line {line}");
    }
}
