//! `scripts/engine-task.ps1`, the desktop task's script (P5; design parts 3.1, 3.5; Task T3-24), read and parsed here;
//! on Windows its functions are called alone from its syntax tree; the script itself never runs, since running it
//! registers a task, which needs the owner's yes (Owner decision 3). On Windows,
//! `scripts/phase0/platform-ignored.ps1`, the desktop-session run of the platform's ignored tests (design part 12.4;
//! Task T3-25), and `scripts/phase0/engine-ocr-trial.ps1`, the OCR trial's desktop-session steps (design part 10.9;
//! pull request 5's Task 10), are read and parsed here too, never run.
//! Pull request 6's sitting scripts, `scripts/phase0/ffmpeg-check.ps1` and `scripts/phase0/worker-check.ps1`, the
//! helper functions they share, `scripts/phase0/check-common.ps1` (the review of pull request #21 (X13)), and
//! `audio-levels.ps1`'s two roots (Task 5) are read on every system and parsed on Windows, never run.
//! `packaging/release/archive.ps1` is parsed on Windows, and its download function is called there with made-up files.
//! `packaging/release/tree.ps1`, what a release tree holds, is parsed on Windows, and its functions are called there;
//! the runtime file's text it writes, `packaging/release/fixtures/runtime.json`, is read on every system. On Windows,
//! the text it writes for the archive of the library sources is held to `packaging/mkvmerge/fixtures/SOURCES.txt`, and
//! `engine-task.ps1`'s list of a tree's files is held against its list.
//! `packaging/release/assemble.ps1`, `packaging/release/smoke.ps1`, `.github/workflows/release.yml` and
//! `.github/workflows/mkvmerge-libraries.yml` are read as text on every system, and so is
//! `packaging/ffmpeg/build.sh`'s configure line. On Windows, the parts of the task's script and of the smoke run that
//! look for a running `lazymkv.exe` are called beside stand-ins for it. No test reads a file that CI deletes before it
//! builds them (`.github/scripts/scope.sh prune`).

use std::collections::BTreeSet;
use std::fs;
#[cfg(windows)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::atomic::{AtomicUsize, Ordering};

use lazymkv_core::check_text::CHECK_ROWS;
use lazymkv_platform::security::{folder_sddl, run_folder_sddl};
use lazymkv_tools::menu_run::runtime::{parse_runtime_file, Layout};

fn script() -> (PathBuf, String) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..").join("scripts").join("engine-task.ps1");
    let text = fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    (path, text)
}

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

/// What `call` prints, trimmed, after the functions named `functions` and the top-level assignments to the variables
/// named `variables` of the script at `path` are dot-sourced alone from its syntax tree (review round 1 of pull request
/// 3, V13): nothing else in the script runs (Owner decision 3). The snippet goes to a temporary .ps1 that Windows
/// PowerShell 5.1 runs with `-File`; a call that fails panics with what PowerShell printed, `redacted`.
#[cfg(windows)]
fn define_and_call(path: &Path, functions: &[&str], variables: &[&str], call: &str) -> String {
    let quote = |items: &[&str]| {
        items.iter().map(|item| format!("'{}'", item.replace('\'', "''"))).collect::<Vec<_>>().join(", ")
    };
    // Windows PowerShell's own modules first: GitHub's windows-latest sets PSModulePath for PowerShell 7, whose edition of
    // Microsoft.PowerShell.Security Windows PowerShell 5.1 then finds first and cannot load, so Get-Acl fails with
    // CouldNotAutoloadMatchingModule (the CI run of the round's head; a planted module reproduced it on the mini PC).
    let snippet = format!(
        "$ErrorActionPreference = 'Stop'\r\n\
         $env:PSModulePath = \"$PSHOME\\Modules;$env:PSModulePath\"\r\n\
         $tokens = $null; $errors = $null\r\n\
         $ast = [System.Management.Automation.Language.Parser]::ParseFile('{script}', [ref]$tokens, [ref]$errors)\r\n\
         if ($errors.Count -gt 0) {{ throw \"the script does not parse: $($errors -join '; ')\" }}\r\n\
         $functionNames = @({functions})\r\n\
         $variableNames = @({variables})\r\n\
         $texts = @()\r\n\
         foreach ($statement in $ast.EndBlock.Statements) {{\r\n\
             $left = $statement.Left\r\n\
             if ($statement -is [System.Management.Automation.Language.AssignmentStatementAst] -and \
                 $left -is [System.Management.Automation.Language.VariableExpressionAst] -and \
                 $variableNames -contains $left.VariablePath.UserPath) {{ $texts += $statement.Extent.Text }}\r\n\
         }}\r\n\
         $isFunction = {{ param($node) $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $functionNames -contains $node.Name }}\r\n\
         foreach ($definition in $ast.FindAll($isFunction, $true)) {{ $texts += $definition.Extent.Text }}\r\n\
         if ($texts.Count -ne $functionNames.Count + $variableNames.Count) {{\r\n\
             throw \"the script holds $($texts.Count) of the $($functionNames.Count + $variableNames.Count) definitions asked for\"\r\n\
         }}\r\n\
         . ([scriptblock]::Create($texts -join \"`r`n\"))\r\n\
         {call}\r\n",
        script = path.display().to_string().replace('\'', "''"),
        functions = quote(functions),
        variables = quote(variables),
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

#[test]
fn the_task_script_names_the_task_the_run_folder_and_the_sign_in_trigger() {
    let (_, text) = script();
    for needle in [
        "$name = 'lazymkv-engine'",
        r"$run = 'C:\lazymkv\run'",
        r"$release = 'C:\lazymkv\target\release'",
        "-LogonType Interactive -RunLevel Highest",
        "-ExecutionTimeLimit ([TimeSpan]::Zero)",
        // Pull request 7's notes, call 10: the run folder without -Zip, the tree's bin with it.
        "-WorkingDirectory $bin",
        "$bin = $run",
        r"$bin = Join-Path $tree 'bin'",
        "ENGINE-TASK-DONE status=",
        // Review round 1 of pull request 3 (G1): Owner decision 13's check meets the release folder and each program
        // (without -Zip, call 10).
        "$checked = @($trees) + @($release) + $programs",
        "foreach ($path in $checked)",
        // OR-4: the task starts the engine at the owner's own sign-in, 30 s after it.
        "$trigger = New-ScheduledTaskTrigger -AtLogOn -User $user",
        "$trigger.Delay = 'PT30S'",
        "-Trigger $trigger",
        "-UserId $user -LogonType Interactive",
        // OR-10: the engine hides its console window first.
        "-Argument \"--no-window --data $Data\"",
        "-Argument '--no-window'",
    ] {
        assert!(text.contains(needle), "the script lacks {needle}");
    }
    // Ruling T3-24-c: the run folder's parent is checked with the build trees, since whoever can write it can rename
    // the run folder away and put its own in its place.
    assert!(text.contains("$trees = (Split-Path $run), "), "the script does not check the run folder's parent");
}

/// Design part 3.5, amended by the owner's ruling on review C1 (OR-3): the run folder gets the data folder's protected
/// list with read and execute for the owner, one string with `run_folder_sddl`'s, so that `lazymkvctl share-login`
/// starts from a prompt that is not elevated.
#[test]
fn the_run_folders_list_is_the_data_folders_with_execute_for_the_owner() {
    let (_, text) = script();
    assert!(text.contains(&run_folder_sddl("$sid")), "the script's list is not run_folder_sddl's");
    assert!(!text.contains(&folder_sddl("$sid")), "the script still sets the data folder's list");
}

/// libbluray's version, from `packaging/tools.json`: the two Java archives' names hold it.
fn libbluray_version() -> String {
    let path = release_file("../tools.json");
    let manifest = fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    let manifest: serde_json::Value = serde_json::from_slice(&manifest).expect("tools.json is JSON");
    manifest["menu_runtime"]["libbluray"]["version"].as_str().expect("libbluray's version").to_owned()
}

/// Call 18, T5-R35: the OCR worker is copied into the run folder with the other programs, and a release tree without
/// it refuses the deploy; SC-7 and SC-22: so are agent mode's runner and menu tool, which the engine's step needs
/// beside the engine; MR4-R13: so is the menu launcher, and a tree holds the menu runtime too. The archives' names are
/// held to `packaging/tools.json`'s libbluray, so a new libbluray fails here until the script follows.
#[test]
fn the_task_script_requires_lazymkv_ocr() {
    let (_, text) = script();
    let required = "$required = 'lazymkv-engine.exe', 'lazymkvctl.exe', 'lazymkv-ocr.exe', 'lazymkv-menu-run.exe', \
                    'lazymkv-menu.exe', 'lazymkv-menu-launch.exe'";
    assert!(code_lines(&text).contains(&required), "the six programs");
    let version = libbluray_version();
    let tree = format!(
        "$treeFiles = 'bin\\lazymkv-engine.exe', 'bin\\lazymkvctl.exe', 'bin\\lazymkv-ocr.exe', \
         'bin\\lazymkv-menu-run.exe', 'bin\\lazymkv-menu.exe', 'bin\\lazymkv-menu-launch.exe', 'bin\\lazymkv.exe', \
         'resources\\mkvmerge.exe', 'resources\\ffprobe.exe', 'resources\\ffmpeg.exe', \
         'menu-runtime\\runtime.json', 'menu-runtime\\menu-drive.exe', \
         'menu-runtime\\java\\libbluray-j2se-{version}.jar', 'menu-runtime\\java\\libbluray-awt-j2se-{version}.jar'"
    );
    assert!(code_lines(&text).contains(&tree.as_str()), "the release tree's fourteen files: {tree}");
    for stale in ["three programs", "five programs", "eight files"] {
        assert!(!text.contains(stale), "a comment still counts {stale}");
    }
    assert!(!text.contains("$optional"), "the script still lists an optional program");
}

/// MR4-R13: after an extraction the writers check meets the menu runtime's two folders too, since a writer of either
/// could put its own runtime in place. Textual, on every system.
#[test]
fn the_task_script_checks_the_runtimes_folders_for_writers() {
    let (_, text) = script();
    let installed = "$installed = @($into, $tree, $bin, (Join-Path $tree 'resources'), (Join-Path $tree 'menu-runtime'), \
                     (Join-Path $tree 'menu-runtime\\java')) + @($treeFiles | ForEach-Object { Join-Path $tree $_ })";
    assert!(code_lines(&text).contains(&installed), "the installed folders and files: {installed}");
}

/// MR4-R13: on the machine that deploys, the script has no `packaging` folder, so it holds its own list of a tree's
/// files. It is `Get-ReleaseFiles`' list without the licence files, letter case included, both sorted ordinally.
#[cfg(windows)]
#[test]
fn the_task_scripts_tree_is_the_releases_without_its_licences() {
    let (path, _) = script();
    let call = format!(
        ". '{list}'\r\n\
         [string[]]$have = $treeFiles\r\n\
         [string[]]$want = @(Get-ReleaseFiles '{version}' | Where-Object {{ -not $_.StartsWith('licenses\\', [StringComparison]::Ordinal) }})\r\n\
         [Array]::Sort($have, [StringComparer]::Ordinal)\r\n\
         [Array]::Sort($want, [StringComparer]::Ordinal)\r\n\
         $have\r\n\
         '--'\r\n\
         $want",
        list = quoted(&release_file("tree.ps1")),
        version = libbluray_version(),
    );
    let output = define_and_call(&path, &[], &["treeFiles"], &call);
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    let divider = lines.iter().position(|line| *line == "--").unwrap_or_else(|| panic!("no divider: {output}"));
    let (have, want) = (&lines[..divider], &lines[divider + 1..]);
    assert_eq!(want.len(), 14, "{output}");
    assert_eq!(have, want);
}

/// Pull request 7's notes, call 10 (T7-R4): `-Zip` and `-Sha256` are declared empty and refused one without the other,
/// and the zip is hashed only as its copy in the run folder: `Get-FileHash` appears only in `Get-ZipProblem`'s body,
/// whose one call is on `$copy`, the run folder's `release.zip`, and the line that names `-Zip`'s own file copies it
/// there or checks that it is one, never hashes or extracts it. Textual, on every system.
#[test]
fn the_task_script_takes_a_zip_only_with_its_hash() {
    let (_, text) = script();
    let code = code_lines(&text);
    let start = code.iter().position(|line| *line == "param(").expect("a param block");
    let end = start + code[start..].iter().position(|line| *line == ")").expect("the param block ends");
    for declared in ["[string]$Zip = ''", "[string]$Sha256 = ''"] {
        assert!(code[start..end].iter().any(|line| line.trim_end_matches(',') == declared), "param lacks {declared}");
    }
    let refusal = "-Zip and -Sha256 go together: the hash is the zip's line in the release workflow's SHA256SUMS";
    assert!(text.contains(refusal), "the script lacks the refusal: {refusal}");

    let lines: Vec<&str> = text.lines().collect();
    let definition = lines
        .iter()
        .position(|line| line.starts_with("function Get-ZipProblem("))
        .expect("the script defines Get-ZipProblem");
    let close = definition + lines[definition..].iter().position(|line| *line == "}").expect("its definition ends");
    let hashing: Vec<usize> = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| !line.trim_start().starts_with('#') && line.contains("Get-FileHash"))
        .map(|(at, _)| at)
        .collect();
    assert!(!hashing.is_empty(), "the script hashes nothing");
    for at in hashing {
        assert!(at > definition && at < close, "Get-FileHash outside Get-ZipProblem: {}", lines[at]);
    }
    let calls: Vec<&str> =
        code.iter().copied().filter(|line| line.contains("Get-ZipProblem") && !line.starts_with("function ")).collect();
    assert_eq!(calls, ["$problem = Get-ZipProblem $copy $Sha256"], "Get-ZipProblem is asked about the copy alone");
    assert!(code.contains(&r"$copy = Join-Path $run 'release.zip'"), "the copy is not the run folder's release.zip");
    assert!(text.contains("Copy-Item -LiteralPath $Zip -Destination $copy -Force"), "the zip is not copied to $copy");
    // The final review of pull request 7 (IS-3): PowerShell's variable names ignore case, so `$zip`, `$ZIP` and
    // `${Zip}` at script scope are `-Zip` too; inside a function, `$zip` is that function's own parameter.
    let zip_lines: Vec<&str> = script_scope_lines(&text).into_iter().filter(|line| names_zip(line)).collect();
    assert!(zip_lines.contains(&"try { Copy-Item -LiteralPath $Zip -Destination $copy -Force }"), "{zip_lines:?}");
    for line in zip_lines {
        for reader in ["Get-FileHash", "Get-ZipProblem", "Expand-ReleaseTree", "Expand-Archive"] {
            assert!(!line.to_ascii_lowercase().contains(&reader.to_ascii_lowercase()), "-Zip's own file reaches {reader}: {line}");
        }
    }
    let extractions: Vec<&str> =
        code.iter().copied().filter(|line| line.contains("Expand-ReleaseTree") && !line.starts_with("function ")).collect();
    assert_eq!(extractions, ["try { $tree = Expand-ReleaseTree $copy $into }"], "Expand-ReleaseTree is called on the copy alone");
}

/// The code lines of a PowerShell script outside its functions' bodies (a function begins with `function ` and ends
/// with `}`, both at the start of a line, as the scripts here write them): trimmed, neither empty nor a comment.
fn script_scope_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if line.starts_with("function ") {
            inside = true;
        } else if inside {
            inside = line != "}";
        } else {
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') {
                lines.push(line);
            }
        }
    }
    lines
}

/// Whether `line` names the variable Zip in any ASCII case: `$zip`, `${zip}` or `$script:zip`, not followed by a
/// further letter, digit or underscore (so `$zipped` is another variable).
fn names_zip(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    if lower.contains("${zip}") || lower.contains("${script:zip}") {
        return true;
    }
    ["$zip", "$script:zip"].iter().any(|name| {
        lower.match_indices(name).any(|(at, _)| {
            lower[at + name.len()..].chars().next().map_or(true, |next| !(next.is_ascii_alphanumeric() || next == '_'))
        })
    })
}

/// The final review of pull request 7 (IS-4): the order of the script's safety steps, read from its code lines. The
/// planted-file check comes before any removal; with -Zip, the zip's check, the removal of the earlier tree, the
/// extraction, the owner change, the tree's check, the writers check over the installed files, the task's
/// registration, the removal of the loose programs and the task's start come in that order; and the writers check over
/// the installed files never consults -AcceptWritableBuild. Textual, on every system.
#[test]
fn the_task_script_takes_its_safety_steps_in_order() {
    let (_, text) = script();
    let code = code_lines(&text);
    let main = code.iter().position(|line| *line == "$status = 'error'").expect("the script's main flow");
    let flow = &code[main..];
    // The one line of the main flow that `matches`.
    let at = |what: &str, matches: &dyn Fn(&str) -> bool| -> usize {
        let found: Vec<usize> = flow.iter().enumerate().filter(|(_, line)| matches(line)).map(|(at, _)| at).collect();
        assert_eq!(found.len(), 1, "{what}: {:?}", found.iter().map(|at| flow[*at]).collect::<Vec<_>>());
        found[0]
    };
    let planted = at("the planted-file check", &|line| line == "$problem = Get-PlantedProblem $run $loose");
    let first_removal = flow
        .iter()
        .position(|line| line.contains("Remove-Earlier") || line.contains("Remove-Item"))
        .expect("the main flow removes something");
    assert!(planted < first_removal, "a removal comes before the planted-file check: {}", flow[first_removal]);
    let steps = [
        ("the zip's check", at("the zip's check", &|line| line == "$problem = Get-ZipProblem $copy $Sha256")),
        ("the earlier tree's removal", at("the earlier tree's removal", &|line| line == "Remove-Earlier $into")),
        ("the extraction", at("the extraction", &|line| line == "try { $tree = Expand-ReleaseTree $copy $into }")),
        ("the owner change", at("the owner change", &|line| line.starts_with("& icacls.exe $into /setowner "))),
        ("the tree's check", at("the tree's check", &|line| line == "$problem = Get-TreeProblem $tree")),
        ("the installed files' writers", at("the installed files' writers", &|line| line == "foreach ($path in $installed) {")),
        ("the registration", at("the registration", &|line| line.starts_with("Register-ScheduledTask "))),
        (
            "the loose programs' removal",
            at("the loose programs' removal", &|line| {
                line == "foreach ($program in $loose) { Remove-Earlier (Join-Path $run $program) }"
            }),
        ),
        ("the start", at("the start", &|line| line.starts_with("Start-ScheduledTask "))),
    ];
    for pair in steps.windows(2) {
        assert!(pair[0].1 < pair[1].1, "{} does not come before {}", pair[0].0, pair[1].0);
    }
    // The installed files' loop, to the brace that closes it.
    let start = steps[5].1;
    let mut depth = 0i32;
    let mut end = start;
    for (offset, line) in flow[start..].iter().enumerate() {
        depth += line.matches('{').count() as i32 - line.matches('}').count() as i32;
        if depth <= 0 {
            end = start + offset;
            break;
        }
    }
    assert!(end > start, "the installed files' loop does not close");
    for line in &flow[start..=end] {
        assert!(!line.to_ascii_lowercase().contains("acceptwritablebuild"), "the installed files' check consults it: {line}");
    }
}

#[cfg(windows)]
#[test]
fn the_task_script_parses_without_errors() {
    let (path, text) = script();
    assert!(text.is_ascii(), "Windows PowerShell 5.1 reads a file without a byte order mark in the system code page");
    let errors = parse_errors(&path);
    assert!(errors.is_empty(), "{errors}");
}

/// Notes calls 8 and 13 (pull request 6's Task 4): the release job's assembly script and the zip's smoke script, which
/// the mini PC also runs under Windows PowerShell 5.1, and `archive.ps1` and `tree.ps1`, files of functions that are
/// dot-sourced, parse there without errors; none runs here.
#[cfg(windows)]
#[test]
fn the_release_scripts_parse_without_errors() {
    for name in ["assemble.ps1", "smoke.ps1", "archive.ps1", "tree.ps1"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(r"..\..\packaging\release").join(name);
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
    let printed = define_and_call(&release_file("archive.ps1"), &["Get-Sha256", "Get-Pinned"], &[], &call);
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

/// Review round 1 of pull request 3 (V13): the task's argument line is not quoted, Task Scheduler may expand a percent
/// sign in it, and the engine reads a relative folder against the run folder, protects whatever folder it is given and
/// creates only the last component, so `Get-DataProblem` refuses every `-Data` but a full local folder path below a
/// drive's root, outside the run folder, whose parent exists. It refuses too a folder that holds the run folder or a
/// build tree, or lies in a build tree, which scripts/box.sh or cargo clean recreates, or elsewhere under their parent,
/// which a non-elevated process may write (the round's final review (W12)); the trees are the script's own. C: paths
/// only, since the runner may have no D:.
#[cfg(windows)]
#[test]
fn the_task_scripts_data_check_refuses_what_the_task_line_would_split_or_misplace() {
    let (path, _) = script();
    let missing = format!(r"'C:\{}\data'", unique("no-such-parent"));
    let run = r"'C:\lazymkv\run'";
    let accepted = [
        (r"'C:\lazymkv-data'", run),
        (r"'C:\lazymkv-data\'", run),
        (r"'C:\lazymkv-running'", r"'C:\lazymkv-run'"),
    ];
    let refused = [
        r"'C:\lazymkv data'",
        r"('C:\a' + [char]34 + 'b')",
        r"'C:\a%TEMP%'",
        "'data'",
        r"'\data'",
        "'C:data'",
        r"'C:\'",
        r"'C:\x\..'",
        r"'C:\lazymkv\run'",
        r"'C:\LAZYMKV\RUN\data'",
        r"'C:\lazymkv\run\..\run\data'",
        missing.as_str(),
        r"'C:\lazymkv'",
        r"'C:\lazymkv\'",
        r"'C:\lazymkv\other'",
        r"'C:\lazymkv\src\data'",
        r"'C:\LAZYMKV\TARGET\x'",
        r"('C:\lazymkv-data' + [char]10)",
    ];
    // What the last six refusals say: the folder the value holds or lies in, or the first check's text.
    let texts = [
        r"holds C:\lazymkv\run",
        r"holds C:\lazymkv\run",
        r"is in C:\lazymkv, the run folder's parent",
        r"is in C:\lazymkv\src,",
        r"is in C:\lazymkv\target,",
        "is not a full local folder path",
    ];
    let cases = accepted.iter().copied().chain(refused.iter().map(|data| (*data, run))).collect::<Vec<_>>();
    // A refusal's text is printed on one line, since a value with a newline puts one in it.
    let call = cases
        .iter()
        .map(|(data, run)| {
            format!(
                "$problem = Get-DataProblem {data} {run} $trees; \
                 if ($problem) {{ \"refused: $($problem -replace '\\r?\\n', '<newline>')\" }} else {{ 'accepted' }}"
            )
        })
        .collect::<Vec<_>>()
        .join("\r\n");
    let output = define_and_call(&path, &["Get-DataProblem"], &["run", "trees"], &call);
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(lines.len(), cases.len(), "{output}");
    for ((data, run), line) in cases.iter().zip(&lines).take(accepted.len()) {
        assert_eq!(*line, "accepted", "-Data {data} with the run folder {run}");
    }
    for ((data, _), line) in cases.iter().zip(&lines).skip(accepted.len()) {
        assert!(line.starts_with("refused: -Data "), "-Data {data}: {line}");
    }
    for ((data, line), text) in refused.iter().zip(&lines[accepted.len()..]).skip(refused.len() - texts.len()).zip(texts) {
        assert!(line.contains(text), "-Data {data}: {line} lacks {text}");
    }
}

/// Review round 1 of pull request 3 (V15): when lazymkvctl status never answered, the text follows the task's state
/// and last result: a running engine sends the reader to engine.log, an exit with 1 or 2 to `start-refused.json`, which
/// holds a start-up refusal once the data folder was checked, and to the printed command, since an earlier refusal
/// reaches only the task's console window, Task Scheduler's own codes (0x0004xxxx, 0x8004xxxx, 0x8007xxxx) to the
/// owner's logon, and any other result, the engine's own exit code, to engine.log and the printed command (the round's
/// final review (W11)). The results are given in decimal, since PowerShell reads 0xC0000005 as a negative Int32 and
/// Task Scheduler's LastTaskResult is unsigned.
#[cfg(windows)]
#[test]
fn the_task_scripts_no_answer_text_follows_the_tasks_state_and_result() {
    let (path, _) = script();
    let command = r"C:\lazymkv\run\lazymkv-engine.exe --data C:\x";
    // 0x41301 running, 1, 0x41303 not yet run, 0, 0xC0000005, 0x80070002.
    let results = [
        ("Running", 267_009_u64),
        ("Ready", 1),
        ("Ready", 267_011),
        ("Ready", 0),
        ("Ready", 3_221_225_477),
        ("Ready", 2_147_942_402),
    ];
    let call = results
        .iter()
        .map(|(state, result)| format!("Get-NoAnswerText '{state}' {result} 'C:\\x' '{command}'"))
        .collect::<Vec<_>>()
        .join("\r\n");
    let output = define_and_call(&path, &["Get-NoAnswerText"], &[], &call);
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(lines.len(), results.len(), "{output}");
    let reason = r"C:\x\start-refused.json";
    let exited = |code: &'static str| vec![code, r"C:\x\engine.log", reason, command, "hidden console window"];
    for (line, needles) in lines.iter().zip([
        vec![r"C:\x\engine.log", r"C:\x"],
        vec![reason, command, "hidden console window"],
        vec!["0x00041303", "logged on"],
        exited("exited with 0x00000000"),
        exited("exited with 0xC0000005"),
        vec!["0x80070002", "logged on"],
    ]) {
        for needle in needles {
            assert!(line.contains(needle), "{line} lacks {needle}");
        }
    }
}

/// Review round 1 of pull request 3 (V15): with no -Data, the script names the data folder the engine's
/// `win::program_data` reads from the registry (whole-branch review F2), never `$env:ProgramData`.
#[cfg(windows)]
#[test]
fn the_task_scripts_data_folder_is_the_engines() {
    let (path, text) = script();
    assert!(!text.contains("$env:ProgramData"), "the script reads ProgramData from the environment");
    let output = define_and_call(&path, &["Get-DataFolder"], &[], "Get-DataFolder ''\r\nGet-DataFolder 'C:\\x'");
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(lines.len(), 2, "{output}");
    let engines = lazymkv_platform::win::program_data().expect("the registry names ProgramData");
    assert!(lines[0].eq_ignore_ascii_case(&engines.to_string_lossy()), "{} is not {}", lines[0], engines.display());
    assert_eq!(lines[1], r"C:\x");
}

/// Review round 1 of pull request 3 (R4): the run folder's read-back compares with the access list as Windows writes it
/// back, where the built-in Administrator's SID becomes LA. The SIDs are built at run time from the current account's
/// domain, and PowerShell compares them, so none is written here or printed (RP21).
#[cfg(windows)]
#[test]
fn the_task_scripts_read_back_expects_aliases_as_windows_writes_them() {
    let (path, _) = script();
    let reader = folder_sddl("$d-1999");
    let administrator = folder_sddl("$d-500");
    let call = format!(
        "$d = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.AccountDomainSid.Value\r\n\
         $written = Get-WrittenAces \"{reader}\"\r\n\
         if ($written -ceq \"{aces}\") {{ 'same' }} else {{ 'differs' }}\r\n\
         $written = Get-WrittenAces \"{administrator}\"\r\n\
         if ($written.EndsWith('(A;OICI;FR;;;LA)')) {{ 'LA' }} elseif ($written.EndsWith(\"(A;OICI;FR;;;$d-500)\")) {{ 'literal' }} else {{ 'other' }}",
        aces = &reader[5..],
    );
    let output = define_and_call(&path, &["Get-WrittenAces"], &[], &call);
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(lines, ["same", "LA"], "{output}");
}

/// OR-3, the owner's ruling on review C1: Windows reads the run folder's `FRFX` and writes it back as one mask,
/// FILE_GENERIC_READ with FILE_GENERIC_EXECUTE (0x1200a9), which the script's read-back then compares like with like.
#[cfg(windows)]
#[test]
fn the_run_folders_list_reads_back_as_read_and_execute() {
    let (path, _) = script();
    let call = format!(
        "$d = [System.Security.Principal.WindowsIdentity]::GetCurrent().User.AccountDomainSid.Value\r\n\
         $written = Get-WrittenAces \"{run}\"\r\n\
         if ($written -like \"*(A;OICI;0x1200a9;;;$d-1999)\") {{ 'read and execute' }} else {{ 'other' }}",
        run = run_folder_sddl("$d-1999"),
    );
    let output = define_and_call(&path, &["Get-WrittenAces"], &[], &call);
    assert_eq!(output.lines().map(str::trim).collect::<Vec<_>>(), ["read and execute"], "{output}");
}

/// Runs icacls with `args` and panics when it fails, with what icacls printed, `redacted`.
#[cfg(windows)]
fn icacls(args: &[&std::ffi::OsStr]) {
    let output = std::process::Command::new("icacls").args(args).output().expect("icacls starts");
    assert!(
        output.status.success(),
        "{}",
        redacted(&format!("icacls {}: {}", output.status, String::from_utf8_lossy(&output.stdout).trim()))
    );
}

/// A scratch folder below the temp folder, its access list reset and the folder removed on drop.
#[cfg(windows)]
struct Scratch(PathBuf);

#[cfg(windows)]
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::process::Command::new("icacls").arg(&self.0).args(["/reset", "/T", "/Q"]).output();
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Review round 1 of pull request 3 (G1): an entry set on a program file alone never shows in its folder's list, so
/// `Get-Writers` reads the file's own list, which is why the script checks each program copied from the release folder.
#[cfg(windows)]
#[test]
fn the_writers_check_sees_an_entry_a_program_file_alone_carries() {
    let (path, _) = script();
    let scratch = Scratch(std::env::temp_dir().join(unique("lazymkv-writers")));
    fs::create_dir(&scratch.0).expect("the scratch folder is made");
    let folder = scratch.0.as_os_str();
    let grants = ["/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F"];
    icacls(&[&[folder][..], &grants.map(std::ffi::OsStr::new)[..]].concat());
    let program = scratch.0.join("lazymkv-engine.exe");
    fs::write(&program, b"").expect("the program file is made");
    icacls(&[program.as_os_str(), "/grant".as_ref(), "*S-1-5-11:(W)".as_ref()]);
    let call = format!(
        "'folder: ' + ((Get-Writers '{}') -join ',')\r\n'program: ' + ((Get-Writers '{}') -join ',')",
        scratch.0.display(),
        program.display()
    );
    let output = define_and_call(&path, &["Get-Writers"], &["trusted", "writeMask"], &call);
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(lines.len(), 2, "{output}");
    let authenticated = "S-1-5-11";
    let folder = lines[0].strip_prefix("folder:").expect("the folder's line");
    let program = lines[1].strip_prefix("program:").expect("the program's line");
    assert!(!folder.trim().split(',').any(|sid| sid == authenticated), "the folder's writers hold {authenticated}");
    assert!(program.trim().split(',').any(|sid| sid == authenticated), "the program's writers lack {authenticated}");
}

/// `path` as a single-quoted PowerShell string's content.
#[cfg(windows)]
fn quoted(path: &Path) -> String {
    path.display().to_string().replace('\'', "''")
}

/// Pull request 7's notes, call 10: `Get-ZipProblem` refuses a file that is not there, a hash that is not 64 hex
/// digits (short, long, not hex, empty, or ending in a newline) and one that is not the file's, and passes the file's
/// own in either case. The zip is made inside the PowerShell call by `Compress-Archive` in a fresh temp folder that is
/// removed afterwards; a refusal's text is printed on one line.
#[cfg(windows)]
#[test]
fn the_zip_check_refuses_a_missing_file_a_malformed_hash_and_a_wrong_hash_and_passes_the_right_one() {
    let (path, _) = script();
    let folder = std::env::temp_dir().join(unique("lazymkv-zip-check"));
    let call = format!(
        "$ProgressPreference = 'SilentlyContinue'\r\n\
         $folder = '{folder}'\r\n\
         New-Item -ItemType Directory -Path $folder | Out-Null\r\n\
         try {{\r\n\
             $file = Join-Path $folder 'a.txt'\r\n\
             Set-Content -LiteralPath $file -Value 'a'\r\n\
             $zip = Join-Path $folder 'a.zip'\r\n\
             Compress-Archive -LiteralPath $file -DestinationPath $zip\r\n\
             $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash\r\n\
             $cases = @(\r\n\
                 @('missing', (Join-Path $folder 'none.zip'), $hash),\r\n\
                 @('short', $zip, ($hash.Substring(1))),\r\n\
                 @('long', $zip, ($hash + '0')),\r\n\
                 @('not hex', $zip, ('g' * 64)),\r\n\
                 @('empty', $zip, ''),\r\n\
                 @('newline', $zip, ($hash + [char]10)),\r\n\
                 @('wrong', $zip, ('0' * 64)),\r\n\
                 @('upper', $zip, ($hash.ToUpperInvariant())),\r\n\
                 @('lower', $zip, ($hash.ToLowerInvariant()))\r\n\
             )\r\n\
             foreach ($case in $cases) {{\r\n\
                 $case[0] + ': ' + ((Get-ZipProblem $case[1] $case[2]) -replace '\\r?\\n', '<newline>')\r\n\
             }}\r\n\
         }} finally {{\r\n\
             Remove-Item -LiteralPath $folder -Recurse -Force\r\n\
         }}",
        folder = quoted(&folder),
    );
    let output = define_and_call(&path, &["Get-ZipProblem"], &[], &call);
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(lines.len(), 9, "{}", redacted(&output));
    let malformed = "is not 64 hexadecimal digits; the hash is the zip's line in the release workflow's SHA256SUMS";
    let expected = [
        ("missing: ", Some(r"\none.zip is not a file")),
        ("short: ", Some(malformed)),
        ("long: ", Some(malformed)),
        ("not hex: ", Some(malformed)),
        ("empty: ", Some(malformed)),
        ("newline: ", Some(malformed)),
        ("wrong: ", Some("'s SHA-256 is ")),
        ("upper:", None),
        ("lower:", None),
    ];
    for (line, (label, needle)) in lines.iter().zip(expected) {
        match needle {
            Some(needle) => {
                let refusal = line.strip_prefix(label).unwrap_or_else(|| panic!("{} is not {label}", redacted(line)));
                assert!(refusal.contains(needle), "{label}{} lacks {needle}", redacted(refusal));
            }
            None => assert_eq!(*line, label, "{}", redacted(line)),
        }
    }
    assert!(lines[6].contains(&format!("not -Sha256's {}", "0".repeat(64))), "{}", redacted(lines[6]));
    assert!(!folder.exists(), "the call left {}", redacted(&folder.display().to_string()));
}

/// Pull request 7's notes, call 10: `Expand-ReleaseTree` removes an earlier `$into`, extracts the zip there and returns
/// its one top-level folder named `lazymkv-*`; a zip with two top-level entries, with one folder of another name, or
/// with one file named `lazymkv-*`, throws. The zips are made inside the PowerShell call by `Compress-Archive` in a
/// fresh temp folder that is removed afterwards.
#[cfg(windows)]
#[test]
fn the_extraction_returns_the_one_lazymkv_folder_and_replaces_an_earlier_tree() {
    let (path, _) = script();
    let folder = std::env::temp_dir().join(unique("lazymkv-zip-tree"));
    let call = format!(
        "$ProgressPreference = 'SilentlyContinue'\r\n\
         $folder = '{folder}'\r\n\
         New-Item -ItemType Directory -Path $folder | Out-Null\r\n\
         try {{\r\n\
             $src = Join-Path $folder 'src'\r\n\
             $good = Join-Path $src 'lazymkv-1.2.3-windows-x64'\r\n\
             New-Item -ItemType Directory -Path (Join-Path $good 'bin') | Out-Null\r\n\
             Set-Content -LiteralPath (Join-Path $good 'bin\\a.txt') -Value 'a'\r\n\
             $other = Join-Path $src 'other-1.2.3'\r\n\
             New-Item -ItemType Directory -Path $other | Out-Null\r\n\
             Set-Content -LiteralPath (Join-Path $other 'a.txt') -Value 'a'\r\n\
             $loose = Join-Path $src 'lazymkv-loose.txt'\r\n\
             Set-Content -LiteralPath $loose -Value 'a'\r\n\
             Compress-Archive -LiteralPath $good -DestinationPath (Join-Path $folder 'good.zip')\r\n\
             Compress-Archive -LiteralPath $good, $loose -DestinationPath (Join-Path $folder 'two.zip')\r\n\
             Compress-Archive -LiteralPath $other -DestinationPath (Join-Path $folder 'other.zip')\r\n\
             Compress-Archive -LiteralPath $loose -DestinationPath (Join-Path $folder 'file.zip')\r\n\
             $into = Join-Path $folder 'into'\r\n\
             New-Item -ItemType Directory -Path $into | Out-Null\r\n\
             Set-Content -LiteralPath (Join-Path $into 'stray.txt') -Value 'a'\r\n\
             $tree = Expand-ReleaseTree (Join-Path $folder 'good.zip') $into\r\n\
             'tree: ' + (Split-Path $tree -Leaf)\r\n\
             'file: ' + (Test-Path -LiteralPath (Join-Path $tree 'bin\\a.txt') -PathType Leaf)\r\n\
             'stray: ' + (Test-Path -LiteralPath (Join-Path $into 'stray.txt'))\r\n\
             'entries: ' + @(Get-ChildItem -LiteralPath $into -Force).Count\r\n\
             foreach ($bad in 'two', 'other', 'file') {{\r\n\
                 try {{ Expand-ReleaseTree (Join-Path $folder ($bad + '.zip')) $into | Out-Null; $bad + ': returned' }}\r\n\
                 catch {{ $bad + ': threw ' + $_.Exception.Message }}\r\n\
             }}\r\n\
         }} finally {{\r\n\
             Remove-Item -LiteralPath $folder -Recurse -Force\r\n\
         }}",
        folder = quoted(&folder),
    );
    let output = define_and_call(&path, &["Expand-ReleaseTree", "Remove-Earlier", "Get-LinkBelow"], &[], &call);
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    let refusal = "top-level entries, not one folder lazymkv-<version>";
    assert_eq!(
        lines,
        [
            "tree: lazymkv-1.2.3-windows-x64".to_owned(),
            "file: True".to_owned(),
            "stray: False".to_owned(),
            "entries: 1".to_owned(),
            format!("two: threw the zip holds 2 {refusal}"),
            format!("other: threw the zip holds 1 {refusal}"),
            format!("file: threw the zip holds 1 {refusal}"),
        ],
        "{}",
        redacted(&output)
    );
    assert!(!folder.exists(), "the call left {}", redacted(&folder.display().to_string()));
}

/// Pull request 7's notes, call 10: `Get-TreeProblem` passes a tree with the fourteen files of `$treeFiles` and
/// otherwise names the first one missing, in their order; a folder in a file's place, or no tree at all, lacks it too.
/// The tree is made inside the PowerShell call in a fresh temp folder that is removed afterwards.
#[cfg(windows)]
#[test]
fn the_tree_check_names_the_first_file_a_tree_lacks() {
    let (path, _) = script();
    let folder = std::env::temp_dir().join(unique("lazymkv-tree-check"));
    let call = format!(
        "$tree = '{folder}'\r\n\
         foreach ($sub in 'bin', 'resources', 'menu-runtime\\java') {{ New-Item -ItemType Directory -Path (Join-Path $tree $sub) -Force | Out-Null }}\r\n\
         try {{\r\n\
             foreach ($file in $treeFiles) {{ Set-Content -LiteralPath (Join-Path $tree $file) -Value '' }}\r\n\
             'full: ' + (Get-TreeProblem $tree)\r\n\
             Remove-Item -LiteralPath (Join-Path $tree 'menu-runtime\\runtime.json')\r\n\
             'no runtime file: ' + (Get-TreeProblem $tree)\r\n\
             Remove-Item -LiteralPath (Join-Path $tree 'resources\\ffprobe.exe')\r\n\
             'no ffprobe: ' + (Get-TreeProblem $tree)\r\n\
             Remove-Item -LiteralPath (Join-Path $tree 'bin\\lazymkvctl.exe')\r\n\
             'no ctl: ' + (Get-TreeProblem $tree)\r\n\
             Remove-Item -LiteralPath (Join-Path $tree 'bin\\lazymkv-engine.exe')\r\n\
             New-Item -ItemType Directory -Path (Join-Path $tree 'bin\\lazymkv-engine.exe') | Out-Null\r\n\
             'engine folder: ' + (Get-TreeProblem $tree)\r\n\
             'no tree: ' + (Get-TreeProblem (Join-Path $tree 'none'))\r\n\
         }} finally {{\r\n\
             Remove-Item -LiteralPath $tree -Recurse -Force\r\n\
         }}",
        folder = quoted(&folder),
    );
    let output = define_and_call(&path, &["Get-TreeProblem"], &["treeFiles"], &call);
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(
        lines,
        [
            "full:",
            r"no runtime file: the release tree lacks menu-runtime\runtime.json",
            r"no ffprobe: the release tree lacks resources\ffprobe.exe",
            r"no ctl: the release tree lacks bin\lazymkvctl.exe",
            r"engine folder: the release tree lacks bin\lazymkv-engine.exe",
            r"no tree: the release tree lacks bin\lazymkv-engine.exe",
        ],
        "{}",
        redacted(&output)
    );
    assert!(!folder.exists(), "the call left {}", redacted(&folder.display().to_string()));
}

/// The review of Task 4 of pull request 7 (finding 1): `Get-PlantedProblem` passes a run folder holding the six
/// programs, a real `release` folder and a `release.zip` file, and refuses one whose `release` is a junction, one with
/// an unknown name, a `release` that is a file and a `release.zip` that is a folder; and `Remove-Earlier` refuses a
/// junction, or a folder holding one, and removes a real folder. The junctions' target keeps its file throughout. The
/// stand-ins and junctions (`cmd /c mklink /J`) are made inside the PowerShell call in a fresh temp folder; the
/// junctions are removed alone with `rmdir` before the folder is.
#[cfg(windows)]
#[test]
fn the_planted_check_and_the_removal_refuse_a_link_and_leave_its_target_whole() {
    let (path, _) = script();
    let folder = std::env::temp_dir().join(unique("lazymkv-planted"));
    let call = format!(
        "$root = '{folder}'\r\n\
         New-Item -ItemType Directory -Path $root | Out-Null\r\n\
         $junction = Join-Path $root 'junction\\release'\r\n\
         $inner = Join-Path $root 'nested\\release\\inner'\r\n\
         try {{\r\n\
             $target = Join-Path $root 'target'\r\n\
             New-Item -ItemType Directory -Path $target | Out-Null\r\n\
             $kept = Join-Path $target 'kept.txt'\r\n\
             Set-Content -LiteralPath $kept -Value 'a'\r\n\
             foreach ($name in 'good', 'junction', 'unknown', 'file', 'folder', 'nested') {{\r\n\
                 $run = Join-Path $root $name\r\n\
                 New-Item -ItemType Directory -Path $run | Out-Null\r\n\
                 foreach ($program in $required) {{ Set-Content -LiteralPath (Join-Path $run $program) -Value '' }}\r\n\
             }}\r\n\
             New-Item -ItemType Directory -Path (Join-Path $root 'good\\release') | Out-Null\r\n\
             Set-Content -LiteralPath (Join-Path $root 'good\\release\\a.txt') -Value 'a'\r\n\
             Set-Content -LiteralPath (Join-Path $root 'good\\release.zip') -Value ''\r\n\
             cmd /c mklink /J $junction $target | Out-Null\r\n\
             if ($LASTEXITCODE -ne 0) {{ throw \"mklink /J exited $LASTEXITCODE\" }}\r\n\
             Set-Content -LiteralPath (Join-Path $root 'unknown\\other.txt') -Value ''\r\n\
             Set-Content -LiteralPath (Join-Path $root 'file\\release') -Value ''\r\n\
             New-Item -ItemType Directory -Path (Join-Path $root 'folder\\release.zip') | Out-Null\r\n\
             New-Item -ItemType Directory -Path (Join-Path $root 'nested\\release') | Out-Null\r\n\
             cmd /c mklink /J $inner $target | Out-Null\r\n\
             if ($LASTEXITCODE -ne 0) {{ throw \"mklink /J exited $LASTEXITCODE\" }}\r\n\
             foreach ($name in 'good', 'junction', 'unknown', 'file', 'folder', 'nested') {{\r\n\
                 $name + ': ' + (Get-PlantedProblem (Join-Path $root $name) $required)\r\n\
             }}\r\n\
             foreach ($earlier in $junction, (Join-Path $root 'nested\\release')) {{\r\n\
                 try {{ Remove-Earlier $earlier; 'remove: returned' }} catch {{ 'remove: threw ' + $_.Exception.Message }}\r\n\
             }}\r\n\
             'kept: ' + (Test-Path -LiteralPath $kept -PathType Leaf)\r\n\
             'inner: ' + (Test-Path -LiteralPath $inner)\r\n\
             Remove-Earlier (Join-Path $root 'good\\release')\r\n\
             'good release: ' + (Test-Path -LiteralPath (Join-Path $root 'good\\release'))\r\n\
         }} finally {{\r\n\
             foreach ($link in $junction, $inner) {{ if (Test-Path -LiteralPath $link) {{ cmd /c rmdir $link }} }}\r\n\
             Remove-Item -LiteralPath $root -Recurse -Force\r\n\
         }}",
        folder = quoted(&folder),
    );
    let output = define_and_call(
        &path,
        &["Get-PlantedProblem", "Get-LinkBelow", "Remove-Earlier"],
        &["required"],
        &call,
    );
    let lines = output.lines().map(str::trim).collect::<Vec<_>>();
    assert_eq!(lines.len(), 11, "{}", redacted(&output));
    let expected = [
        ("good:", None),
        ("junction: ", Some(r"\junction holds the link release, which this script never makes")),
        ("unknown: ", Some(r"\unknown holds other.txt, which this script did not put there")),
        ("file: ", Some(r"\file\release is a file, not the folder")),
        ("folder: ", Some(r"\folder\release.zip is a folder, not the zip's copy")),
        // The planted check reads the run folder's own entries; a link deeper down is Remove-Earlier's to refuse.
        ("nested:", None),
        ("remove: threw ", Some(r"\junction\release is a link, which this script never makes")),
        ("remove: threw ", Some(r"\nested\release\inner is a link, which this script never makes")),
        ("kept: True", None),
        ("inner: True", None),
        ("good release: False", None),
    ];
    for (line, (label, needle)) in lines.iter().zip(expected) {
        match needle {
            Some(needle) => {
                let text = line.strip_prefix(label).unwrap_or_else(|| panic!("{} is not {label}", redacted(line)));
                assert!(text.contains(needle), "{label}{} lacks {needle}", redacted(text));
            }
            None => assert_eq!(*line, label, "{}", redacted(line)),
        }
    }
    assert!(!folder.exists(), "the call left {}", redacted(&folder.display().to_string()));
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

/// `lazymkvctl stop` leaves the desktop app running, and a running program's file cannot be removed: the script refuses
/// while a `lazymkv.exe` runs from the run folder, and asks before it removes anything. An app that runs from
/// elsewhere, also from a folder whose name only begins like the run folder's, does not stop it.
#[test]
fn a_running_app_stops_the_install_before_anything_is_removed() {
    let (_, text) = script();
    let code = code_lines(&text);
    let main = code.iter().position(|line| *line == "$status = 'error'").expect("the script's main flow");
    let flow = &code[main..];
    let call = "$problem = Get-RunningAppProblem $run";
    let asked = flow.iter().position(|line| *line == call).expect("the app is asked for");
    assert_eq!(flow[asked + 1], "if ($problem) { throw $problem }");
    let changes =
        ["Remove-Earlier", "Remove-Item", "Copy-Item", "New-Item", "SetAccessControl", "Register-ScheduledTask"];
    let changed = |line: &&str| changes.iter().any(|change| line.contains(change));
    let first = flow.iter().position(changed).expect("a change");
    assert!(asked < first, "something is changed before the app is asked for: {}", flow[first]);

    #[cfg(windows)]
    {
        let (path, _) = script();
        let (_scratch, root) = long_scratch("lazymkv-running-app");
        let run = root.join("run");
        let elsewhere = root.join("run-other");
        fs::create_dir(&run).expect("the run folder is made");
        let ask = format!("'run: ' + (Get-RunningAppProblem '{}')", quoted(&run));
        let call = || define_and_call(&path, &["Get-RunningAppProblem"], &[], &ask);
        let _other = StandInApp::start(&elsewhere);
        assert_eq!(call(), "run:", "an app that runs from another folder");
        let refusal = "run: the lazymkv icon is open; choose Close this icon in its menu, then run the script again";
        for folder in [run.clone(), run.join(r"release\lazymkv-1.2.3\bin")] {
            let _app = StandInApp::start(&folder);
            assert_eq!(call(), refusal, "{}", redacted(&folder.display().to_string()));
        }
    }
}

/// SP-E105: the engine starts no app that an ordinary program could change (SH-R13), and on a developer's machine it
/// often can: `C:\lazymkv` is made by hand. The script says so when it has installed an app, in both forms, and
/// `-AcceptWritableBuild`, which is about the build, does not silence it. Textual, on every system; on Windows the
/// function is called on folders with lists of their own.
#[test]
fn the_task_script_says_when_the_engine_will_not_start_the_app() {
    let (_, text) = script();
    let code = code_lines(&text);
    let said =
        "\"the engine will not start the desktop app from here: an ordinary program could change $changeable\"";
    let line = code.iter().position(|line| *line == said).unwrap_or_else(|| panic!("the script lacks {said}"));
    let before = [
        "if (Test-Path -LiteralPath (Join-Path $bin $desktop) -PathType Leaf) {",
        "$changeable = Get-ChangeableAbove $run",
        "if ($changeable) {",
    ];
    assert_eq!(code[line - 3..line], before);
    // `$bin` is set at the end of the form without -Zip, so this comes after both forms.
    let bin = code.iter().position(|line| *line == "$bin = $run").expect("the form without -Zip sets $bin");
    let start = code.iter().position(|line| line.starts_with("Start-ScheduledTask ")).expect("the task is started");
    assert!(bin < line - 3 && line < start, "the sentence is not between the install and the start");
    // It stands in no other condition: only the try is open around it.
    let main = code.iter().position(|line| *line == "$status = 'error'").expect("the script's main flow");
    let braces = |sign: char| code[main..line - 3].iter().map(|line| line.matches(sign).count()).sum::<usize>();
    assert_eq!(braces('{') - braces('}'), 1, "the sentence depends on something else");

    #[cfg(windows)]
    {
        let (path, _) = script();
        let (_scratch, root) = long_scratch("lazymkv-changeable");
        let open = root.join("open");
        let shut = open.join("shut");
        fs::create_dir_all(shut.join("run")).expect("the folders are made");
        let grants = ["/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F"];
        for folder in [&open, &shut] {
            let own = [folder.as_os_str(), "/setowner".as_ref(), "*S-1-5-32-544".as_ref()];
            icacls(&own);
            icacls(&[&[folder.as_os_str()][..], &grants.map(std::ffi::OsStr::new)[..]].concat());
        }
        icacls(&[open.as_os_str(), "/grant".as_ref(), "*S-1-5-11:(M)".as_ref()]);
        // Of a folder directly below a drive's root nothing is above it but the root, which is left out.
        let call = format!(
            "'above: ' + (Get-ChangeableAbove '{}')\r\n'root: ' + (Get-ChangeableAbove 'C:\\lazymkv-run')",
            quoted(&shut.join("run"))
        );
        let output = define_and_call(&path, &["Get-Writers", "Get-ChangeableAbove"], &["trusted", "writeMask"], &call);
        let lines: Vec<&str> = output.lines().map(str::trim).collect();
        assert_eq!(lines, [format!("above: {}", open.display()).as_str(), "root:"], "{}", redacted(&output));
    }
}

/// The desktop app is one of the programs that the script puts into the run folder and removes from it, so that it is
/// not taken for a planted file, its own access list is checked like the others', and none of an earlier deploy stays.
#[test]
fn a_copied_app_is_not_planted() {
    let (_, text) = script();
    let code = code_lines(&text);
    for line in [
        "$desktop = 'lazymkv.exe'",
        "$loose = @($required) + $desktop",
        "$programs = @($loose | ForEach-Object { Join-Path $release $_ } \
         | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf })",
        "$problem = Get-PlantedProblem $run $loose",
        "foreach ($program in $loose) {",
        "foreach ($program in $loose) { Remove-Earlier (Join-Path $run $program) }",
        // The build's app can be an old one, so its file's time is told.
        "$built = (Get-Item -LiteralPath $from).LastWriteTime.ToString('s')",
        "\"copied $from, built $built\"",
    ] {
        assert!(code.contains(&line), "the script lacks the line {line}");
    }

    #[cfg(windows)]
    {
        let (path, _) = script();
        let (_scratch, run) = long_scratch("lazymkv-copied-app");
        let call = format!(
            "$run = '{}'\r\n\
             foreach ($program in $loose) {{ Set-Content -LiteralPath (Join-Path $run $program) -Value '' }}\r\n\
             'files: ' + @(Get-ChildItem -LiteralPath $run).Count\r\n\
             'planted: ' + (Get-PlantedProblem $run $loose)",
            quoted(&run)
        );
        let output = define_and_call(&path, &["Get-PlantedProblem"], &["required", "desktop", "loose"], &call);
        let lines: Vec<&str> = output.lines().map(str::trim).collect();
        assert_eq!(lines, ["files: 7", "planted:"], "{}", redacted(&output));
    }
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
    let output = define_and_call(&release_file("tree.ps1"), &["Get-RuntimeText", "Get-RuntimeNames"], &[], &call);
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
    let output = define_and_call(&release_file("tree.ps1"), &["Get-RuntimeText", "Get-RuntimeNames"], &[], call);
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
        &[],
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
        &[],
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
    line_at("[string[]]$wanted = @($zipName, $libraryArchiveName) + @($sources | ForEach-Object { $_.Name }) +");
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

    // The app's job, before the package job, uploads a file of its own.
    let package = code.iter().position(|line| *line == "package:").expect("release.yml has no package job");
    let upload = "uses: actions/upload-artifact@v4";
    let uploads: Vec<usize> = (package..code.len()).filter(|&i| code[i] == upload).collect();
    assert_eq!(uploads.len(), 2, "{uploads:?}");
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
            "publish:",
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
    assert!(job(&release, "publish").contains(&"needs: [package, gate-selftest, app]"));
    assert!(!code_lines(&release).iter().any(|line| line.contains("!crates/")), "a part of the crates is left out");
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
        let output = define_and_call(&path, &["Get-Apps", "Wait-App"], &[], &call);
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
        define_and_call(&path, &["Get-Apps", "Stop-Apps", "Write-Line", "Hide-Names"], &[], &call);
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
