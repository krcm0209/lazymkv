use super::*;
use lazymkv_core::testsupport::{scan_text, Scratch, ScratchExt};
use lazymkv_dev::evidence::Ctx;
use serde_json::json;

fn words(text: &[&str]) -> Vec<String> { text.iter().map(|w| w.to_string()).collect() }

/// lazymkvctl over `ctx` with no connector: (exit code, stdout, stderr).
fn ctl(ctx: &Ctx, argv: &[&str]) -> (i32, Vec<u8>, Vec<u8>) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut stdin: &[u8] = b"";
    let code = run(&words(argv), Env { ctx, connector: None, stdin: &mut stdin, out: &mut out, err: &mut err, interactive: false });
    (code, out, err)
}

/// lazymkv-dev's dispatcher over the same context.
fn dev(ctx: &Ctx, argv: &[&str]) -> (i32, Vec<u8>, Vec<u8>) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lazymkv_dev::dispatch(ctx, &words(argv), &mut out, &mut err);
    (code, out, err)
}

/// A made-up recording recs/disc-a with the rip label eng-only, as dev's decide tests build it (`recording` in crates/dev/src/cmd/decide.rs).
fn recording(s: &Scratch) {
    s.write("recs/disc-a/scan.txt", concat!(
        "TINFO:0,8,0,\"2\"\nTINFO:0,9,0,\"0:10:00\"\n",
        "SINFO:0,0,1,6201,\"Video\"\nSINFO:0,0,6,0,\"Mpeg4\"\n",
        "SINFO:0,1,1,6202,\"Audio\"\nSINFO:0,1,3,0,\"eng\"\nSINFO:0,1,6,0,\"DTS-HD MA\"\nSINFO:0,1,14,0,\"6\"\n",
        "SINFO:0,2,1,6202,\"Audio\"\nSINFO:0,2,3,0,\"eng\"\nSINFO:0,2,6,0,\"DD\"\nSINFO:0,2,14,0,\"2\"\n",
        "SINFO:0,3,1,6202,\"Audio\"\nSINFO:0,3,3,0,\"spa\"\nSINFO:0,3,6,0,\"DD\"\nSINFO:0,3,14,0,\"2\"\n",
        "SINFO:0,4,1,6203,\"Subtitles\"\nSINFO:0,4,3,0,\"eng\"\nSINFO:0,4,6,0,\"PGS\"\n"));
    s.write("recs/disc-a/eng-only/rip-summary.json",
            json!({"ok": true, "title": 0, "profile": "C:\\made-up\\eng-only.mmcp.xml"}).to_string());
    s.write("recs/disc-a/eng-only/mkvmerge.json", json!({
        "tracks": [
            {"id": 0, "type": "video", "codec": "AVC", "properties": {"language": "und"}},
            {"id": 1, "type": "audio", "codec": "DTS-HD MA", "properties": {"language": "eng", "audio_channels": 6}},
            {"id": 2, "type": "audio", "codec": "AC-3", "properties": {"language": "eng", "audio_channels": 2}},
            {"id": 3, "type": "subtitles", "codec": "HDMV PGS", "properties": {"language": "eng"}}
        ],
        "chapters": [{"num_entries": 2}],
        "container": {"properties": {"duration": 600_000_000_000_i64}}
    }).to_string());
    s.write("recs/disc-a/eng-only/rip.txt", "MSG:5011,0,0,\"made-up line\",\"made-up line\"\n");
}

#[test]
fn local_plan_prints_what_lazymkv_dev_plan_prints() {
    let s = Scratch::new("ctl-plan");
    let scan = scan_text(
        &[(2, "SYNTHETIC_MOVIE")],
        &[(0, &[(9, "1:59:10"), (8, "12"), (16, "00800.mpls")][..],
           &[(0, &[(1, "Video")][..]), (1, &[(1, "Audio"), (3, "eng")][..])][..])],
    );
    s.write("scan.txt", scan);
    let ctx = Ctx::for_test(&s.0);
    let local = ctl(&ctx, &["plan", "scan.txt"]);
    assert!(!local.1.is_empty());
    assert_eq!(local, dev(&ctx, &["plan", "scan.txt"]));
}

#[test]
fn local_decide_and_retune_match_lazymkv_dev() {
    let s = Scratch::new("ctl-decide");
    recording(&s);
    let ctx = Ctx::for_test(&s.0);
    let decide = ctl(&ctx, &["decide", "--rec", "recs/disc-a/eng-only"]);
    assert_eq!(decide.0, 0);
    assert!(decide.1.starts_with(b"{"));
    assert_eq!(decide, dev(&ctx, &["decide", "--rec", "recs/disc-a/eng-only"]));
    std::fs::create_dir_all(s.0.join("empty")).unwrap();
    for argv in [&["retune", "--evidence", "empty"][..], &["retune", "--subtitles", "--evidence", "empty"][..]] {
        assert_eq!(ctl(&ctx, argv), dev(&ctx, argv), "{argv:?}");
    }
}

#[test]
fn another_dev_command_name_is_refused_with_exit_2() {
    let s = Scratch::new("ctl-other");
    let ctx = Ctx::for_test(&s.0);
    let (code, out, err) = ctl(&ctx, &["scan", "x"]);
    assert_eq!((code, out), (2, vec![]));
    assert_eq!(String::from_utf8(err).unwrap(), "lazymkvctl: scan is a lazymkv-dev command, not a lazymkvctl command\n");
    let (code, _, err) = ctl(&ctx, &["nonsense"]);
    assert_eq!(code, 2);
    assert!(String::from_utf8(err).unwrap().starts_with("lazymkvctl: unknown command nonsense\nusage: lazymkvctl"));
}

#[test]
fn compare_job_is_a_lazymkv_dev_command_only() {
    let s = Scratch::new("ctl-compare-job");
    let ctx = Ctx::for_test(&s.0);
    let (code, out, err) = ctl(&ctx, &["compare-job", "x"]);
    assert_eq!((code, out), (2, vec![]));
    assert_eq!(
        String::from_utf8(err).unwrap(),
        "lazymkvctl: compare-job is a lazymkv-dev command, not a lazymkvctl command\n"
    );
}

#[test]
fn title_without_job_is_an_argument_error() {
    let s = Scratch::new("ctl-title");
    recording(&s);
    let ctx = Ctx::for_test(&s.0);
    for (argv, message) in [
        (&["decide", "--rec", "recs/disc-a/eng-only", "--title", "t00"][..], "argument --title: only with --job"),
        (&["decide", "--job", "abc-1"][..], "argument --title: required with decide --job"),
        (&["plan", "--job", "abc-1", "--title", "t00"][..], "argument --title: not allowed with plan"),
        (&["retune", "--job", "abc-1"][..], "argument --job: not allowed with retune; use --jobs"),
        (&["plan", "--jobs"][..], "argument --jobs: only with retune"),
        (&["retune", "--jobs"][..], "the following arguments are required: --spec"),
    ] {
        let (code, out, err) = ctl(&ctx, argv);
        assert_eq!((code, out), (2, vec![]), "{argv:?}");
        let name = argv[0];
        assert_eq!(String::from_utf8(err).unwrap(), format!("lazymkvctl {name}: error: {message}\n"), "{argv:?}");
    }
}

#[test]
fn an_ambiguous_prefix_jo_is_refused() {
    let s = Scratch::new("ctl-jo");
    let ctx = Ctx::for_test(&s.0);
    let (code, _, err) = ctl(&ctx, &["plan", "--jo", "abc-1"]);
    assert_eq!(code, 2);
    assert_eq!(String::from_utf8(err).unwrap(), "lazymkvctl plan: error: ambiguous option: --jo could match --job, --jobs\n");
}

#[test]
fn an_engine_form_without_a_connector_exits_4_with_no_transport() {
    let s = Scratch::new("ctl-engine-form");
    let ctx = Ctx::for_test(&s.0);
    for argv in [&["plan", "--job", "abc-1"][..], &["decide", "--job", "abc-1", "--title", "t00-00800"][..],
                 &["retune", "--jobs", "--spec", "spec.md"][..]] {
        let (code, out, err) = ctl(&ctx, argv);
        assert_eq!((code, out), (4, vec![]), "{argv:?}");
        assert_eq!(String::from_utf8(err).unwrap(), format!("{NO_TRANSPORT}\n"));
    }
}

#[test]
fn no_arguments_print_the_usage_and_exit_2_and_help_exits_0() {
    let s = Scratch::new("ctl-usage");
    let ctx = Ctx::for_test(&s.0);
    let (code, out, err) = ctl(&ctx, &[]);
    assert_eq!((code, out), (2, vec![]));
    assert!(String::from_utf8(err).unwrap().starts_with("usage: lazymkvctl <command> [arguments]\n"));
    let (code, out, _) = ctl(&ctx, &["--help"]);
    assert_eq!(code, 0);
    assert!(String::from_utf8(out).unwrap().contains("decide --job ID --title KEY"));
}

#[test]
fn the_local_commands_are_the_three_of_design_part_9_5() {
    assert_eq!(LOCAL_COMMANDS, ["plan", "decide", "retune"]);
    for name in LOCAL_COMMANDS {
        assert!(lazymkv_dev::COMMANDS.iter().any(|(command, _, _)| *command == name), "{name}");
    }
}

/// V10's drift guard: the relay reads a relayed plan's and decide's words with the flag lists the children declare,
/// so a flag added to dev fails here until `relayed_paths` classes it as a path or not.
#[test]
fn the_relay_reads_plans_and_decides_own_flag_lists() {
    assert_eq!(
        lazymkv_dev::cmd::plan::FLAGS,
        ["--evidence", "--settings", "--tmdb-search", "--tmdb-record", "--remembered", "--overrides", "--again",
         "--sessions", "--planned"]
    );
    assert_eq!(
        lazymkv_dev::cmd::decide::FLAGS,
        ["--rec", "--text", "--selection", "--settings", "--tmdb-search", "--tmdb-record", "--remembered", "--overrides",
         "--again", "--evidence", "--menu", "--sessions", "--planned", "--folder"]
    );
}

/// V10's drift guard for retune (call 13; R5-code-72): `RETUNE_RELAY_FLAGS` is retune's own list plus `--jobs`, so a
/// flag added to retune fails here until `relayed_paths` classes it as a path or not.
#[test]
fn the_relay_reads_retunes_own_flag_list() {
    assert_eq!(
        lazymkv_dev::cmd::retune::FLAGS,
        ["--evidence", "--set", "--snapshot", "--compare", "--spec", "--allow-unmeasured", "--subtitles", "--text"]
    );
    let mut expected = lazymkv_dev::cmd::retune::FLAGS.to_vec();
    expected.push("--jobs");
    assert_eq!(RETUNE_RELAY_FLAGS.to_vec(), expected);
    assert_eq!(RETUNE_PATH_FLAGS, ["--snapshot", "--compare", "--text"]);
}

#[test]
fn ctl_plan_over_a_folder_with_a_stale_copy_and_no_token_exits_3() {
    let s = Scratch::new("ctl-stale");
    recording(&s);
    s.write("recs/disc-a/lookup-status.txt", "tmdb movie/6537 200\n");
    s.write("recs/disc-a/tmdb-record.json",
            r#"{"id": 6537, "title": "Made Up Film", "kind": "movie", "fetched_at": "2026-01-01"}"#);
    let ctx = Ctx::for_test(&s.0);
    let local = ctl(&ctx, &["plan", "recs/disc-a"]);
    assert_eq!(local.0, 3);
    assert_eq!(String::from_utf8(local.2.clone()).unwrap(),
               "lazymkv-dev plan: error: recs/disc-a/tmdb-record.json: the TMDb copy is more than six months old \
                (fetched_at 2026-01-01) and TMDB_TOKEN is not set to fetch it again\n");
    assert_eq!(local, dev(&ctx, &["plan", "recs/disc-a"]));
}

use super::licenses::{licenses_text, models_text, CRATE_NOTICES, MIT_TEXT, TMDB_ADDRESS, TMDB_NOTICE};
use super::models::export_models;
use lazymkv_ocr_models::{
    ATTRIBUTION, DETECTION, DETECTION_LEN, DETECTION_NAME, DETECTION_SHA256, LICENCE_TEXT, RECOGNITION,
    RECOGNITION_LEN, RECOGNITION_NAME, RECOGNITION_SHA256,
};
use sha2::{Digest, Sha256};

/// `text` with a final newline, added when it has none (as licenses_text ends each part).
fn ended(text: &str) -> String {
    if text.ends_with('\n') { text.to_string() } else { format!("{text}\n") }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The four parts every `licenses` prints, in order; licenses_text joins its parts with "\n".
fn four_parts() -> Vec<String> {
    vec![
        format!("lazymkv: the MIT License\n\n{}", ended(MIT_TEXT)),
        format!("The ocrs models: CC-BY-SA-4.0\n\n{ATTRIBUTION}\n{}", ended(LICENCE_TEXT)),
        format!("The Movie Database (TMDB)\n\n{TMDB_NOTICE}\n{TMDB_ADDRESS}\n"),
        ended(CRATE_NOTICES),
    ]
}

#[test]
fn licenses_prints_its_five_parts_in_order() {
    let s = Scratch::new("ctl-licenses-five");
    s.write("release/licenses/zlib.txt", "made-up zlib licence\n");
    s.write("release/licenses/GPL-2.0.txt", "made-up GPL licence");
    s.write("release/licenses/nested/inner.txt", "made-up nested file\n");
    let exe = s.0.join("release").join("bin").join("lazymkvctl.exe");
    let mut parts = four_parts();
    parts.push("Bundled tool licence: GPL-2.0.txt\n\nmade-up GPL licence\n".to_string());
    parts.push("Bundled tool licence: zlib.txt\n\nmade-up zlib licence\n".to_string());
    assert_eq!(licenses_text(Some(&exe)).unwrap(), parts.join("\n"));
}

#[test]
fn the_bundled_tools_licences_print_only_with_a_licenses_folder_beside_bin() {
    let s = Scratch::new("ctl-licenses-beside");
    s.write("release/licenses/GPL-2.0.txt", "made-up GPL licence\n");
    let four = four_parts().join("\n");
    assert_eq!(licenses_text(None).unwrap(), four);
    assert_eq!(licenses_text(Some(&s.0.join("other").join("bin").join("lazymkvctl.exe"))).unwrap(), four);
    assert_eq!(licenses_text(Some(&s.0.join("release").join("tools").join("lazymkvctl.exe"))).unwrap(), four);
    assert_eq!(
        licenses_text(Some(&s.0.join("release").join("bin").join("lazymkvctl.exe"))).unwrap(),
        format!("{four}\nBundled tool licence: GPL-2.0.txt\n\nmade-up GPL licence\n")
    );
}

/// T6-R9 (call 8): a release tree's `licenses\` holds lazymkv's MIT text, the models' part and the crate notices as
/// files beside the bundled tools' licences; each of those three equals a text licenses already printed from its own
/// bytes, so only the bundled tool's licence is printed after the four parts.
#[test]
fn a_release_tree_prints_each_text_once() {
    let s = Scratch::new("ctl-licenses-release-tree");
    s.write("release/licenses/lazymkv-LICENSE.txt", MIT_TEXT);
    s.write("release/licenses/crate-notices.txt", CRATE_NOTICES);
    // The models' part's body byte for byte, as release step 4 writes it with licenses --models (the review of
    // pull request #21 (X9)).
    s.write("release/licenses/ocrs-models.txt", ended(&format!("{ATTRIBUTION}\n{LICENCE_TEXT}")));
    s.write("release/licenses/zlib-LICENSE.txt", "made-up zlib licence\n");
    let exe = s.0.join("release").join("bin").join("lazymkvctl.exe");
    let mut parts = four_parts();
    parts.push("Bundled tool licence: zlib-LICENSE.txt\n\nmade-up zlib licence\n".to_string());
    assert_eq!(licenses_text(Some(&exe)).unwrap(), parts.join("\n"));
}

/// T6-R9: only a file whose text equals a printed one is left out; one letter changed is a different text, printed.
#[test]
fn a_licence_file_that_differs_from_the_embedded_text_by_one_byte_is_still_printed() {
    let s = Scratch::new("ctl-licenses-one-byte");
    let changed = MIT_TEXT.replacen("Permission", "Permissiom", 1);
    assert_ne!(changed, MIT_TEXT, "the MIT text holds the word Permission");
    assert_eq!(changed.len(), MIT_TEXT.len());
    s.write("release/licenses/lazymkv-LICENSE.txt", &changed);
    let exe = s.0.join("release").join("bin").join("lazymkvctl.exe");
    let mut parts = four_parts();
    parts.push(format!("Bundled tool licence: lazymkv-LICENSE.txt\n\n{}", ended(&changed)));
    assert_eq!(licenses_text(Some(&exe)).unwrap(), parts.join("\n"));
}

/// The review of pull request #21 (X9): `licenses --models` prints the body of the models' part, attribution then
/// text, and nothing else, from the carried texts alone (no `licenses\` folder is read).
#[test]
fn licenses_models_prints_the_models_part_body_and_nothing_else() {
    let s = Scratch::new("ctl-licenses-models");
    let ctx = Ctx::for_test(&s.0);
    let (code, out, err) = ctl(&ctx, &["licenses", "--models"]);
    assert_eq!((code, err), (0, vec![]));
    assert_eq!(String::from_utf8(out).unwrap(), ended(&format!("{ATTRIBUTION}\n{LICENCE_TEXT}")));
    assert_eq!(models_text(), ended(&format!("{ATTRIBUTION}\n{LICENCE_TEXT}")));
    let part = format!("The ocrs models: CC-BY-SA-4.0\n\n{}", models_text());
    assert_eq!(four_parts()[1], part);
}

/// The review of pull request #21 (X9): a release tree whose `licenses\ocrs-models.txt` holds exactly what
/// `licenses --models` prints has that file left out of the bundled tools' licences.
#[test]
fn a_models_file_written_from_licenses_models_is_not_printed_again() {
    let s = Scratch::new("ctl-licenses-models-file");
    let ctx = Ctx::for_test(&s.0);
    let (code, out, _) = ctl(&ctx, &["licenses", "--models"]);
    assert_eq!(code, 0);
    s.write("release/licenses/ocrs-models.txt", String::from_utf8(out).unwrap());
    s.write("release/licenses/zlib-LICENSE.txt", "made-up zlib licence\n");
    let exe = s.0.join("release").join("bin").join("lazymkvctl.exe");
    let mut parts = four_parts();
    parts.push("Bundled tool licence: zlib-LICENSE.txt\n\nmade-up zlib licence\n".to_string());
    assert_eq!(licenses_text(Some(&exe)).unwrap(), parts.join("\n"));
}

#[test]
fn licenses_prints_tmdbs_sentence_verbatim_with_its_address() {
    assert_eq!(TMDB_NOTICE, "This product uses the TMDB API but is not endorsed or certified by TMDB.");
    assert_eq!(TMDB_ADDRESS, "https://www.themoviedb.org");
    let text = licenses_text(None).unwrap();
    let lines = "\nThis product uses the TMDB API but is not endorsed or certified by TMDB.\nhttps://www.themoviedb.org\n";
    assert_eq!(text.matches(lines).count(), 1);
}

#[test]
fn the_embedded_notices_are_cargo_abouts_file_without_the_workspaces_own_packages() {
    let lines: Vec<&str> = CRATE_NOTICES.lines().collect();
    assert_eq!(lines[0], "Notices of the Rust crates compiled into lazymkv, generated by cargo-about from Cargo.lock.");
    assert!(lines.contains(&"Used by:"));
    for name in ["  ocrs", "  rten", "  serde_json"] {
        assert!(lines.contains(&name), "{name}");
    }
    assert!(!lines.iter().any(|line| line.starts_with("  lazymkv")), "the workspace's own packages are left out");
}

#[test]
fn export_models_writes_both_files_with_the_pinned_sha256() {
    let s = Scratch::new("ctl-export");
    let ctx = Ctx::for_test(&s.0);
    let (code, out, err) = ctl(&ctx, &["export-models", "models"]);
    let detection = s.0.join("models").join(DETECTION_NAME);
    let recognition = s.0.join("models").join(RECOGNITION_NAME);
    assert_eq!((code, String::from_utf8(err).unwrap()), (0, String::new()));
    assert_eq!(
        String::from_utf8(out).unwrap(),
        format!("wrote {}\nwrote {}\n", detection.display(), recognition.display())
    );
    let (d, r) = (std::fs::read(&detection).unwrap(), std::fs::read(&recognition).unwrap());
    assert_eq!((d.len(), r.len(), d.len() + r.len()), (DETECTION_LEN, RECOGNITION_LEN, 12_212_656));
    assert_eq!(sha256_hex(&d), DETECTION_SHA256);
    assert_eq!(sha256_hex(&r), RECOGNITION_SHA256);
    assert!(d == DETECTION && r == RECOGNITION, "byte-identical to the embedded models");
}

#[test]
fn export_models_refuses_an_existing_file_and_writes_neither() {
    for existing in [DETECTION_NAME, RECOGNITION_NAME] {
        let s = Scratch::new("ctl-export-refuse");
        s.write(&format!("models/{existing}"), "made-up model");
        let target = s.0.join("models").join(existing);
        let message = format!("{} exists; export-models writes neither file over an existing one", target.display());
        let ctx = Ctx::for_test(&s.0);
        let (code, out, err) = ctl(&ctx, &["export-models", "models"]);
        assert_eq!((code, out), (2, vec![]), "{existing}");
        assert_eq!(String::from_utf8(err).unwrap(), format!("lazymkvctl export-models: error: {message}\n"));
        assert_eq!(export_models(&s.0.join("models")), Err(message));
        assert_eq!(std::fs::read(&target).unwrap(), b"made-up model");
        let names: Vec<std::ffi::OsString> =
            std::fs::read_dir(s.0.join("models")).unwrap().map(|entry| entry.unwrap().file_name()).collect();
        assert_eq!(names, [std::ffi::OsString::from(existing)], "neither model was written");
    }
}

#[test]
fn licenses_and_export_models_take_exactly_their_arguments() {
    let s = Scratch::new("ctl-own-args");
    let ctx = Ctx::for_test(&s.0);
    for (argv, message) in [
        (&["licenses", "extra"][..], "lazymkvctl licenses: error: unrecognized arguments: extra"),
        (&["licenses", "--models", "extra"][..], "lazymkvctl licenses: error: unrecognized arguments: --models extra"),
        (&["licenses", "--model"][..], "lazymkvctl licenses: error: unrecognized arguments: --model"),
        (&["export-models"][..], "lazymkvctl export-models: error: the following arguments are required: DIR"),
        (&["export-models", "a", "b", "c"][..], "lazymkvctl export-models: error: unrecognized arguments: b c"),
        (&["export-models", "--help"][..], "lazymkvctl export-models: error: unrecognized arguments: --help"),
        (&["export-models", "-h"][..], "lazymkvctl export-models: error: unrecognized arguments: -h"),
    ] {
        let (code, out, err) = ctl(&ctx, argv);
        assert_eq!((code, out), (2, vec![]), "{argv:?}");
        assert_eq!(String::from_utf8(err).unwrap(), format!("{message}\n"), "{argv:?}");
    }
    assert!(!s.0.join("a").exists(), "an argument error writes nothing");
    assert!(!s.0.join("--help").exists() && !s.0.join("-h").exists(), "a flag is not taken as DIR");
}

#[test]
fn help_lists_licenses_and_export_models_among_the_commands_run_here() {
    let s = Scratch::new("ctl-own-help");
    let ctx = Ctx::for_test(&s.0);
    let (code, out, _) = ctl(&ctx, &["--help"]);
    let help = String::from_utf8(out).unwrap();
    assert_eq!(code, 0);
    assert!(help.contains("\ncommands run here (design parts 9.5, 9.6):\n  plan "), "{help}");
    assert!(help.contains("\n  licenses [--models]\n  export-models DIR\n  share-login SHARE\n  menu-remove [--runs]  remove agent mode's set-up, or with --runs its runs' folders (run without administrator rights)\n  report JOB [--small] [--to FILE] [--data DIR]      write a file about one job, to attach to a bug report\n  setup check|who|stop|start|undo|forget  for the installer\n\ncommands sent to the engine (design part 9.6):\n"), "{help}");
}

#[test]
fn licenses_and_export_models_need_no_engine() {
    let s = Scratch::new("ctl-own-local");
    let ctx = Ctx::for_test(&s.0);
    let exe = std::env::current_exe().unwrap();
    let (code, out, err) = ctl(&ctx, &["licenses"]);
    assert_eq!((code, String::from_utf8(err).unwrap()), (0, String::new()));
    assert_eq!(String::from_utf8(out).unwrap(), licenses_text(Some(&exe)).unwrap());
    assert_eq!(ctl(&ctx, &["export-models", "out"]).0, 0, "no connector, and still not exit 4");
    assert_eq!(OWN_COMMANDS, ["licenses", "export-models", "share-login", "menu-remove", "report", "setup"]);
    for name in OWN_COMMANDS {
        assert!(!LOCAL_COMMANDS.contains(&name), "{name}");
        assert!(!engine_cmds::ENGINE_COMMANDS.iter().any(|(command, _)| *command == name), "{name}");
        // lazymkv-dev's `report` opens and replays the file that lazymkvctl's `report` writes (PU-11).
        let also_dev = lazymkv_dev::COMMANDS.iter().any(|(command, _, _)| *command == name);
        assert_eq!(also_dev, name == "report", "{name}");
    }
}

/// E1 and call 26: once the notices are committed, the CI job fails on a difference and still uploads the
/// regenerated file first, so the refresh is one commit of that artifact.
#[test]
fn the_ci_notices_job_fails_when_the_committed_notices_differ() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.github/workflows/ci.yml");
    let ci = std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path}: {error}"));
    let job = &ci[ci.find("  notices:").expect("the notices job")..];
    let upload = job.find("- name: Upload the generated notices").expect("the upload step");
    let compare = job.find("- name: Compare with the committed notices").expect("the comparison step");
    assert!(upload < compare, "the artifact is uploaded before the comparison can fail");
    assert!(job[compare..].contains("if ! diff -u crates/ctl/crate-notices.txt crate-notices.txt; then"));
    assert!(job[compare..].contains("exit 1"));
    let lower = ci.to_lowercase();
    assert!(!lower.contains("report only") && !lower.contains("is not committed yet"));
}

use lazymkv_ocr_models::{DETECTION_URL, RECOGNITION_URL};

/// Notes call 1: packaging/tools.json names the same two model files, by URL and SHA-256, as the embedded pins.
#[test]
fn the_manifests_model_pins_are_the_embedded_models_pins() {
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../packaging/tools.json")).unwrap();
    for (name, url, sha256) in [(DETECTION_NAME, DETECTION_URL, DETECTION_SHA256),
                                (RECOGNITION_NAME, RECOGNITION_URL, RECOGNITION_SHA256)] {
        assert_eq!(manifest["models"][name], json!({ "url": url, "sha256": sha256 }), "{name}");
    }
}

/// Walks `value`, counting in `seen` every key that is `sha256` or ends `_sha256`, and fails on one whose value is
/// not 64 lower-case hex digits, or null outside `ffmpeg.built`.
fn check_sha256_keys(value: &serde_json::Value, path: &mut Vec<String>, seen: &mut usize) {
    match value {
        serde_json::Value::Object(map) => {
            for (key, inner) in map {
                path.push(key.clone());
                if key == "sha256" || key.ends_with("_sha256") {
                    *seen += 1;
                    let at = path.join(".");
                    let under_built = path.len() > 2 && path[0] == "ffmpeg" && path[1] == "built";
                    match inner {
                        serde_json::Value::String(text) => assert!(
                            text.len() == 64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                            "{at} is {text:?}, not 64 lower-case hex digits"),
                        serde_json::Value::Null => assert!(under_built, "{at} is null outside ffmpeg.built"),
                        other => panic!("{at} is {other}, neither a string nor null"),
                    }
                }
                check_sha256_keys(inner, path, seen);
                path.pop();
            }
        }
        serde_json::Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                path.push(index.to_string());
                check_sha256_keys(item, path, seen);
                path.pop();
            }
        }
        _ => {}
    }
}

/// Notes calls 1 and 4: every SHA-256 the manifest holds is well formed; only the built programs' values and their
/// `verified` record may be null, before the first build is recorded.
#[test]
fn every_sha256_of_the_manifest_is_64_lower_case_hex_digits_or_null() {
    let manifest: serde_json::Value = serde_json::from_str(include_str!("../../../packaging/tools.json")).unwrap();
    let mut seen = 0;
    check_sha256_keys(&manifest, &mut Vec::new(), &mut seen);
    // The FFmpeg, zlib, libbluray and FreeType sources, Inno Setup, the two built programs and the two models.
    assert!(seen >= 9, "only {seen} SHA-256 keys were found in packaging/tools.json");
}

// ---------------------------------------------------------------------- report (PU-11)

const JOB: &str = "1f0c22aa9b3e4c5d8e7f6a5b4c3d2e1f-1";

/// The sentence for a job that is not there.
const NO_JOB: &str = "There is no job 1f0c22aa9b3e4c5d8e7f6a5b4c3d2e1f-1 here. lazymkvctl status lists the jobs, and \
                      lazymkvctl history the older ones. A disc that lazymkv could not read at all gets no job, and so \
                      no report.\n";

const NOTHING_SENT: &str = "Nothing was sent. Open the file and read it before you give it to anyone.";

/// A made-up job in `data/jobs/JOB`: a disc called EXAMPLE_FILM, one path and one unknown value to take out, and one
/// file that stays out. `files` are written over these, or beside them.
fn report_job(s: &Scratch, files: &[(&str, &str)]) {
    let state = json!({
        "format": "lazymkv job v1", "id": JOB, "fingerprint": "1f0c22aa9b3e4c5d8e7f6a5b4c3d2e1f",
        "created_unix": 1_800_000_000, "updated_unix": 1_800_000_060,
        "state": { "state": "Failed", "class": "Unknown", "from": { "state": "Fingerprinted" } },
        "message": "the drive stopped", "titles": [], "drive": "tok0", "disc_id": null, "rip_again": false,
        "profile": "job.mmcp.xml", "plan": null, "filed_unix": null, "collisions": [], "notes": []
    })
    .to_string();
    let scan = "CINFO:32,0,\"EXAMPLE_FILM\"\nCINFO:49,0,\"C:\\\\Zq\\\\x\"\nCINFO:23,0,\"Zqdate\"\n";
    let mut all = vec![
        ("state.json", state.as_str()),
        ("meta.json", r#"{ "volume_label": "EXAMPLE_FILM" }"#),
        ("scan.txt", scan),
        ("job.log", "Zqlog"),
    ];
    all.extend_from_slice(files);
    // The last one of a name is written, so a test's own file wins.
    for (name, text) in all {
        s.write(&format!("data/jobs/{JOB}/{name}"), text);
    }
}

/// `lazymkvctl report` over `ctx`, its output as text: (exit code, stdout, stderr).
fn report(ctx: &Ctx, words: &[&str]) -> (i32, String, String) {
    let (code, out, err) = ctl(ctx, &[&["report"][..], words].concat());
    (code, String::from_utf8(out).unwrap(), String::from_utf8(err).unwrap())
}

/// `report JOB` over the made-up data folder, with more words.
fn report_of_job(ctx: &Ctx, more: &[&str]) -> (i32, String, String) {
    report(ctx, &[&[JOB, "--data", "data"][..], more].concat())
}

fn read_text(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn kilobytes(path: &Path) -> u64 {
    std::fs::metadata(path).unwrap().len().div_ceil(1024)
}

/// The names of the text files that lie in the working folder.
fn reports_in(s: &Scratch) -> Vec<String> {
    let entries = std::fs::read_dir(&s.0).unwrap().map(|entry| entry.unwrap().file_name());
    let mut names: Vec<String> = entries.map(|name| name.to_string_lossy().into_owned()).collect();
    names.retain(|name| name.ends_with(".txt"));
    names.sort();
    names
}

#[test]
fn report_writes_the_file_and_says_what_is_in_it() {
    let s = Scratch::new("ctl-report");
    report_job(&s, &[]);
    let ctx = Ctx::for_test(&s.0);
    let (code, out, err) = report_of_job(&ctx, &[]);
    assert_eq!((code, err.as_str()), (0, ""));
    let file = s.0.join("lazymkv-report-1f0c22aa-1.txt");
    let said = [
        format!("Wrote {} ({} KB).", file.display(), kilobytes(&file)),
        "It is about the disc \"EXAMPLE_FILM\". If that name says something you do not want to share, use --small."
            .to_string(),
        "Taken out: 1 path or address, 1 value that lazymkv does not know. Left out: 1 file.".to_string(),
        NOTHING_SENT.to_string(),
    ];
    assert_eq!(out, said.join("\n") + "\n");
    let text = read_text(&file);
    assert!(text.starts_with("lazymkv report v1 (full)\n"), "{text}");
    assert!(text.contains("===== scan.txt =====\n") && !text.contains("Zqlog"), "{text}");

    // What the command wrote is what lazymkv-dev opens.
    let (code, _, err) = dev(&ctx, &["report", "open", "lazymkv-report-1f0c22aa-1.txt", "--out", "opened"]);
    assert_eq!((code, String::from_utf8(err).unwrap().as_str()), (0, ""));
    assert!(s.0.join("opened").join(JOB).join("scan.txt").is_file());
}

#[test]
fn report_counts_what_was_taken_out_in_the_plural_and_says_when_nothing_was() {
    let s = Scratch::new("ctl-report-plural");
    let scan = "CINFO:2,0,\"C:\\\\Zq\"\nCINFO:49,0,\"C:\\\\Zq\"\nCINFO:23,0,\"a\"\nCINFO:23,0,\"b\"\n";
    report_job(&s, &[("scan.txt", scan)]);
    let ctx = Ctx::for_test(&s.0);
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    let line = "Taken out: 2 paths and addresses, 2 values that lazymkv does not know. Left out: 1 file.";
    assert!(out.contains(&format!("\n{line}\n")), "{out}");

    report_job(&s, &[("scan.txt", "CINFO:32,0,\"EXAMPLE_FILM\"\n")]);
    std::fs::remove_file(s.0.join("data/jobs").join(JOB).join("job.log")).unwrap();
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    assert!(out.contains("\nTaken out: nothing. Left out: no files.\n"), "{out}");
}

/// The count of names holds TMDb's titles too, and the count of paths holds addresses: the screen says so, in the
/// words of the file itself.
#[test]
fn report_names_what_it_counts_as_the_file_itself_does() {
    let s = Scratch::new("ctl-report-counts");
    let state = |message: &str| {
        json!({ "created_unix": 1_800_000_000, "state": { "state": "Detected" }, "message": message }).to_string()
    };
    let ctx = Ctx::for_test(&s.0);
    for (message, taken) in [
        (
            "no file for Zqtmdb Glass Night at http://zq.example/x",
            "1 path or address, 1 name of this PC or title from TMDb",
        ),
        (
            "no file for Zqtmdb Glass Night or Zqtmdb Paper Boat",
            "2 names of this PC and titles from TMDb",
        ),
    ] {
        let titles = r#"{ "title": "Zqtmdb Glass Night", "original_title": "Zqtmdb Paper Boat" }"#;
        let scan = "CINFO:32,0,\"EXAMPLE_FILM\"\n";
        report_job(&s, &[("state.json", &state(message)), ("tmdb.json", titles), ("scan.txt", scan)]);
        let (code, out, _) = report_of_job(&ctx, &["--to", &format!("{}.txt", taken.len())]);
        assert_eq!(code, 0);
        assert!(out.contains(&format!("\nTaken out: {taken}. Left out: 2 files.\n")), "{out}");
        let text = read_text(&s.0.join(format!("{}.txt", taken.len())));
        assert!(taken.split(", ").all(|count| text.contains(count)), "{text}");
    }
}

#[test]
fn the_small_report_names_no_disc_on_the_screen_or_in_its_file_name() {
    let s = Scratch::new("ctl-report-small");
    report_job(&s, &[]);
    let ctx = Ctx::for_test(&s.0);
    let (code, out, err) = report_of_job(&ctx, &["--small"]);
    assert_eq!((code, err.as_str()), (0, ""));
    let file = s.0.join("lazymkv-report-small.txt");
    let said = [
        format!("Wrote {} ({} KB).", file.display(), kilobytes(&file)),
        "It does not say which disc it is.".to_string(),
        NOTHING_SENT.to_string(),
    ];
    assert_eq!(out, said.join("\n") + "\n");
    let text = read_text(&file);
    assert!(text.starts_with("lazymkv report v1 (small)\n"), "{text}");
    for private in ["EXAMPLE_FILM", JOB, "1f0c22aa"] {
        assert!(!text.contains(private), "{private}: {text}");
    }
    assert_eq!(reports_in(&s), ["lazymkv-report-small.txt"]);
}

#[test]
fn the_small_report_says_when_a_part_could_not_be_read() {
    let s = Scratch::new("ctl-report-small-wrong");
    report_job(&s, &[("meta.json", "{ \"volume_label\": \"EXAM")]);
    let (code, out, _) = report_of_job(&Ctx::for_test(&s.0), &["--small"]);
    assert_eq!(code, 0);
    let file = s.0.join("lazymkv-report-small.txt");
    let said = [
        format!("Wrote {} ({} KB).", file.display(), kilobytes(&file)),
        "It does not say which disc it is.".to_string(),
        "The first part of the file names what was left out because something was wrong.".to_string(),
        NOTHING_SENT.to_string(),
    ];
    assert_eq!(out, said.join("\n") + "\n");
}

#[test]
fn report_never_writes_over_a_file() {
    let s = Scratch::new("ctl-report-taken");
    report_job(&s, &[]);
    let ctx = Ctx::for_test(&s.0);
    s.write("lazymkv-report-1f0c22aa-1.txt", "mine");
    for name in ["lazymkv-report-1f0c22aa-1 (2).txt", "lazymkv-report-1f0c22aa-1 (3).txt"] {
        let (code, out, _) = report_of_job(&ctx, &[]);
        assert_eq!(code, 0);
        assert!(out.starts_with(&format!("Wrote {} (", s.0.join(name).display())), "{out}");
        assert!(read_text(&s.0.join(name)).starts_with("lazymkv report v1"));
    }
    s.write("lazymkv-report-small.txt", "mine");
    let (code, out, _) = report_of_job(&ctx, &["--small"]);
    assert_eq!(code, 0);
    assert!(out.starts_with(&format!("Wrote {} (", s.0.join("lazymkv-report-small (2).txt").display())), "{out}");

    // `--to`, before the other words, names a file that must not be there yet.
    let words = ["--to", "asked.txt", "--small", "--data", "data", JOB];
    let (code, out, _) = report(&ctx, &words);
    assert_eq!(code, 0);
    assert!(out.starts_with(&format!("Wrote {} (", s.0.join("asked.txt").display())), "{out}");
    let before = read_text(&s.0.join("asked.txt"));
    let (code, out, err) = report_of_job(&ctx, &["--to", "asked.txt"]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(err, "lazymkvctl report: error: asked.txt is there already, and lazymkv writes over no file\n");
    assert_eq!(read_text(&s.0.join("asked.txt")), before);
    assert_eq!(read_text(&s.0.join("lazymkv-report-1f0c22aa-1.txt")), "mine");
}

/// The current folder of an ordinary PowerShell can be one that it cannot write to, such as lazymkv's own.
#[test]
fn a_default_file_that_cannot_be_made_says_to_name_another_place() {
    let s = Scratch::new("ctl-report-unmade");
    report_job(&s, &[]);
    let ctx = Ctx::for_test(&s.0.join("nowhere"));
    let data = s.0.join("data").display().to_string();
    for (more, name) in [
        (&[][..], "lazymkv-report-1f0c22aa-1.txt"),
        (&["--small"][..], "lazymkv-report-small.txt"),
    ] {
        let (code, out, err) = report(&ctx, &[&[JOB, "--data", &data][..], more].concat());
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        let start = format!("lazymkvctl report: error: could not write {}: ", s.0.join("nowhere").join(name).display());
        assert!(err.starts_with(&start) && err.ends_with(". Name another place with --to FILE.\n"), "{err}");
    }
    // The place that `--to` names is the person's own, so it gets no such advice.
    let (code, _, err) = report(&ctx, &[JOB, "--data", &data, "--to", "x.txt"]);
    assert_eq!(code, 1);
    assert!(err.starts_with("lazymkvctl report: error: could not write ") && !err.contains("--to FILE"), "{err}");
}

#[test]
fn finish_removes_the_file_when_it_is_told_that_the_writing_failed() {
    let s = Scratch::new("ctl-report-half");
    s.write("half.txt", "a piece");
    let file = s.0.join("half.txt");
    let message = crate::report::finish(&file, Err(std::io::Error::other("the disk is full"))).unwrap_err();
    let expected = format!("could not write {}: the disk is full. What was written of it is removed.", file.display());
    assert_eq!(message, expected);
    assert!(!file.exists());
}

/// The finished text is looked through once more; a hit there gives no report, and so no file.
#[test]
fn report_writes_no_file_when_the_finished_text_still_holds_something_private() {
    let s = Scratch::new("ctl-report-held");
    report_job(&s, &[]);
    let mut ctx = Ctx::for_test(&s.0);
    // The report's first line holds these two words, and no part of it is to blame.
    ctx.env.insert("USERNAME".to_string(), "lazymkv report".to_string());
    let (code, out, err) = report_of_job(&ctx, &[]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.starts_with("lazymkvctl report: error: No report was made: "), "{err}");
    assert_eq!(reports_in(&s), Vec::<String>::new());
}

/// A connection to the engine that no test may open.
struct NoEngine;

impl IpcConnector for NoEngine {
    fn connect(&self) -> Result<lazymkv_platform::IpcStream, lazymkv_platform::ConnectError> {
        panic!("report talks to no engine")
    }
}

#[test]
fn report_needs_no_engine() {
    let s = Scratch::new("ctl-report-alone");
    report_job(&s, &[]);
    let ctx = Ctx::for_test(&s.0);
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut stdin: &[u8] = b"";
    let env = Env {
        ctx: &ctx, connector: Some(&NoEngine), stdin: &mut stdin, out: &mut out, err: &mut err, interactive: true,
    };
    assert_eq!(run(&words(&["report", JOB, "--data", "data"]), env), 0);
    assert!(err.is_empty());
}

#[test]
fn a_job_that_is_not_there_and_a_word_that_is_no_job_id() {
    let s = Scratch::new("ctl-report-none");
    let ctx = Ctx::for_test(&s.0);
    s.write("data/settings.json", "{}");
    assert_eq!(report(&ctx, &[JOB, "--data", "data"]), (1, String::new(), NO_JOB.to_string()));
    for word in [r"..\x", "../x", "1f0c22aa", "1F0C22AA9B3E4C5D8E7F6A5B4C3D2E1F-1"] {
        let message = format!(
            "lazymkvctl report: error: argument JOB: {word} is not a job ID; lazymkvctl status lists the jobs, and \
             lazymkvctl history the older ones\n"
        );
        assert_eq!(report(&ctx, &[word, "--data", "data"]), (2, String::new(), message), "{word}");
    }
    // A folder that cannot be read is not the same as a job that is not there.
    let (code, _, err) = report(&ctx, &[JOB, "--data", "nowhere"]);
    assert_eq!(code, 1);
    let start = format!("lazymkvctl report: error: could not read the data folder {}: ", s.0.join("nowhere").display());
    assert!(err.starts_with(&start) && err.len() > start.len() + 1, "{err}");
    s.write(&format!("data/jobs/{JOB}"), "a file");
    let (code, _, err) = report(&ctx, &[JOB, "--data", "data"]);
    assert_eq!(code, 1);
    assert!(err.ends_with(" is not a plain folder, so lazymkv does not read it\n"), "{err}");
}

#[cfg(unix)]
#[test]
fn a_job_s_folder_that_cannot_be_read_is_said_in_the_system_s_words() {
    use std::os::unix::fs::PermissionsExt;

    let s = Scratch::new("ctl-report-denied");
    report_job(&s, &[]);
    let folder = s.0.join("data").join("jobs").join(JOB);
    let closed = |mode| std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(mode)).unwrap();
    closed(0o000);
    let ran = report_of_job(&Ctx::for_test(&s.0), &[]);
    let refused = std::fs::read_dir(&folder).err();
    closed(0o755);
    // A test that runs as root can read every folder.
    if let Some(error) = refused {
        let message = format!("lazymkvctl report: error: could not read {}: {error}\n", folder.display());
        assert_eq!(ran, (1, String::new(), message));
    }
}

#[test]
fn a_wrong_argument_of_report_exits_2_with_a_sentence() {
    let s = Scratch::new("ctl-report-words");
    let ctx = Ctx::for_test(&s.0);
    for (argv, message) in [
        (&[][..], "the following arguments are required: JOB"),
        (&["--small"][..], "the following arguments are required: JOB"),
        (&[JOB, "--full"][..], "unrecognized arguments: --full"),
        (&[JOB, "more"][..], "unrecognized arguments: more"),
        (&[JOB, "--to"][..], "argument --to: expected one argument"),
        (&[JOB, "--data", "--small"][..], "argument --data: expected one argument"),
    ] {
        let expected = format!("lazymkvctl report: error: {message}\n");
        assert_eq!(report(&ctx, argv), (2, String::new(), expected), "{argv:?}");
    }
    assert!(String::from_utf8(ctl(&ctx, &["--help"]).1).unwrap().contains("report JOB [--small]"));
}

#[cfg(not(windows))]
#[test]
fn only_windows_has_a_data_folder_of_its_own() {
    let s = Scratch::new("ctl-report-data");
    let ctx = Ctx::for_test(&s.0);
    let message = "lazymkvctl report: error: argument --data is needed: there is no default data folder here\n";
    assert_eq!(report(&ctx, &[JOB]), (2, String::new(), message.to_string()));
}

#[test]
fn every_file_of_the_job_is_read_by_its_name_with_forward_slashes() {
    let s = Scratch::new("ctl-report-names");
    report_job(&s, &[("t00-00800/rip.txt", "TCOUNT:1\n"), ("t00-00800/subs/index.json", "[]"), ("tmdb.json", "{}")]);
    let folder = s.0.join("data").join("jobs").join(JOB);
    let files = crate::report::job_files(&folder, &|path| std::fs::read(path), &|| ()).unwrap();
    let names: Vec<&str> = files.files.iter().map(|(name, _)| name.as_str()).collect();
    let expected = [
        "job.log", "meta.json", "scan.txt", "state.json", "t00-00800/rip.txt", "t00-00800/subs/index.json", "tmdb.json",
    ];
    assert_eq!(names, expected);
    assert_eq!(files.unreadable, Vec::<String>::new());
    let ctx = Ctx::for_test(&s.0);
    assert_eq!(report_of_job(&ctx, &[]).0, 0);
    assert!(read_text(&s.0.join("lazymkv-report-1f0c22aa-1.txt")).contains("===== t00-00800/rip.txt =====\n"));
}

#[test]
fn a_file_that_changes_or_disappears_while_it_is_read_is_named() {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::io::{Error, ErrorKind};

    let s = Scratch::new("ctl-report-changes");
    report_job(&s, &[("gone.txt", "x"), ("refused.txt", "x")]);
    let folder = s.0.join("data").join("jobs").join(JOB);
    let tries: RefCell<BTreeMap<String, u32>> = RefCell::default();
    let read = |path: &Path| {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let tried = {
            let mut tries = tries.borrow_mut();
            let tried = tries.entry(name.clone()).or_default();
            *tried += 1;
            *tried
        };
        match name.as_str() {
            "gone.txt" => Err(Error::from(ErrorKind::NotFound)),
            "refused.txt" => Err(Error::from(ErrorKind::InvalidInput)),
            // Held by the engine for a moment.
            "meta.json" if tried == 1 => Err(Error::from_raw_os_error(32)),
            _ => std::fs::read(path),
        }
    };
    let files = crate::report::job_files(&folder, &read, &|| ()).unwrap();
    assert_eq!(files.unreadable, ["gone.txt", "refused.txt"]);
    assert!(files.files.iter().any(|(name, _)| name == "meta.json"));
    let tries = tries.into_inner();
    assert_eq!((tries["meta.json"], tries["gone.txt"], tries["refused.txt"], tries["scan.txt"]), (2, 2, 1, 1));

    // A file that is half written is left out and named; so is one above 32 MB.
    report_job(&s, &[("meta.json", "{ \"volume_label\": \"EXAM")]);
    let large = std::fs::File::create(folder.join("backup.txt")).unwrap();
    large.set_len(32 * 1024 * 1024 + 1).unwrap();
    let ctx = Ctx::for_test(&s.0);
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    let wrong = "The first part of the file names what was left out because something was wrong.";
    assert!(out.contains(&format!(" Left out: 5 files.\n{wrong}\n{NOTHING_SENT}\n")), "{out}");
    let text = read_text(&s.0.join("lazymkv-report-1f0c22aa-1.txt"));
    assert!(text.contains("- meta.json was left out: it is not whole JSON.\n"), "{text}");
    assert!(text.contains("- backup.txt was left out: it could not be read.\n"), "{text}");
}

/// A job that is running can hold many files at once, so all of them wait for one pause and not each for its own.
#[test]
fn the_files_that_could_not_be_read_are_tried_again_after_one_pause() {
    use std::cell::RefCell;

    let s = Scratch::new("ctl-report-pause");
    report_job(&s, &[]);
    let folder = s.0.join("data").join("jobs").join(JOB);
    let done: RefCell<Vec<String>> = RefCell::default();
    let read = |path: &Path| {
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let held = !done.borrow().contains(&"pause".to_string()) && matches!(name.as_str(), "meta.json" | "scan.txt");
        done.borrow_mut().push(name);
        if held {
            return Err(std::io::Error::from_raw_os_error(32));
        }
        std::fs::read(path)
    };
    let files = crate::report::job_files(&folder, &read, &|| done.borrow_mut().push("pause".to_string())).unwrap();
    assert_eq!(files.unreadable, Vec::<String>::new());
    let names: Vec<&str> = files.files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["job.log", "meta.json", "scan.txt", "state.json"]);
    // Which file a folder gives first is the system's own choice.
    let mut done = done.into_inner();
    let pause = done.iter().position(|step| step == "pause").unwrap();
    let mut again = done.split_off(pause);
    again[1..].sort();
    assert_eq!((done.len(), again), (4, ["pause", "meta.json", "scan.txt"].map(str::to_string).to_vec()));
    // With nothing to try again there is no pause.
    let pauses = RefCell::new(0);
    crate::report::job_files(&folder, &|path| std::fs::read(path), &|| *pauses.borrow_mut() += 1).unwrap();
    assert_eq!(pauses.into_inner(), 0);
}

#[cfg(unix)]
#[test]
fn a_link_in_the_folder_is_not_followed() {
    use std::os::unix::fs::symlink;

    let s = Scratch::new("ctl-report-link");
    report_job(&s, &[]);
    s.write("outside/rip.txt", "CINFO:2,0,\"Zqoutside\"\n");
    let folder = s.0.join("data").join("jobs").join(JOB);
    symlink(s.0.join("outside"), folder.join("t00-00800")).unwrap();
    symlink(s.0.join("outside").join("rip.txt"), folder.join("backup.txt")).unwrap();
    let files = crate::report::job_files(&folder, &|path| std::fs::read(path), &|| ()).unwrap();
    assert_eq!(files.unreadable, ["backup.txt", "t00-00800"]);
    assert!(files.files.iter().all(|(_, bytes)| !String::from_utf8_lossy(bytes).contains("Zqoutside")));
    let ctx = Ctx::for_test(&s.0);
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    let wrong = "The first part of the file names what was left out because something was wrong.";
    assert!(out.contains(&format!(" Left out: 3 files.\n{wrong}\n")), "{out}");
    // The linked folder has a name that no row knows, so it is told without it; the linked file is told by its row.
    let unnamed = "- 1 file or folder with a name that lazymkv does not know could not be read.\n";
    let text = read_text(&s.0.join("lazymkv-report-1f0c22aa-1.txt"));
    assert!(!text.contains("Zqoutside") && !text.contains("t00-00800"), "{text}");
    assert!(text.contains(unnamed) && text.contains("- backup.txt was left out: it could not be read.\n"), "{text}");
    assert!(!text.contains("with a name that lazymkv does not know\n"), "{text}");
    let (code, out, _) = report_of_job(&ctx, &["--small"]);
    assert_eq!(code, 0);
    assert!(out.contains(&format!("\nIt does not say which disc it is.\n{wrong}\n{NOTHING_SENT}\n")), "{out}");
    // The small form says no number (PR-R12).
    let unnamed = "- A file or folder with a name that lazymkv does not know could not be read.\n";
    assert!(read_text(&s.0.join("lazymkv-report-small.txt")).contains(unnamed));

    // A job's folder that is itself a link is not entered either.
    std::fs::rename(&folder, s.0.join("elsewhere")).unwrap();
    symlink(s.0.join("elsewhere"), &folder).unwrap();
    let (code, out, err) = report_of_job(&ctx, &[]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.ends_with(" is not a plain folder, so lazymkv does not read it\n"), "{err}");
}

#[test]
fn the_private_names_come_from_the_environment() {
    let s = Scratch::new("ctl-report-env");
    let scan = "MSG:1005,0,1,\"Zqperson started\",\"%1 started\",\"Zqperson\"\n";
    report_job(&s, &[("scan.txt", scan)]);
    let mut ctx = Ctx::for_test(&s.0);
    assert_eq!(report_of_job(&ctx, &["--to", "without.txt"]).0, 0);
    assert!(read_text(&s.0.join("without.txt")).contains("Zqperson"));
    // Windows does not mind the case of a variable's name.
    ctx.env.insert("UserName".to_string(), "Zqperson".to_string());
    assert_eq!(report_of_job(&ctx, &["--to", "with.txt"]).0, 0);
    let text = read_text(&s.0.join("with.txt"));
    assert!(!text.contains("Zqperson"), "{text}");
    assert!(text.contains("- scan.txt was left out: "), "{text}");
}

#[test]
fn what_is_private_about_this_pc_is_what_the_environment_and_the_data_folder_say() {
    let env = [
        ("Username", "Zqperson"), ("USERDOMAIN", "ZQDOMAIN"), ("ComputerName", "ZQPC-7"), ("COMPUTERNAME", ""),
        ("UserProfile", r"C:\Users\Zqprofile\"), ("USER", "zqunix"), ("HOME", "/home/zqhome"), ("PATH", "/zqpath"),
    ];
    let env = env.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect();
    let data = Path::new("zqdata");
    let pc = crate::report::this_pc(&env, data, &["Zqhidden".to_string(), "Zqperson".to_string()]);
    assert_eq!(pc.user_names, ["Zqperson", "zqunix", "Zqprofile", "zqhome", "Zqhidden"]);
    assert_eq!(pc.computer_names, ["ZQPC-7", "ZQDOMAIN"]);
    assert_eq!(pc.folders, [r"C:\Users\Zqprofile\", "/home/zqhome", "zqdata"]);
    // A name that is there already in other letters' case is not added either.
    let shouted = crate::report::this_pc(&env, data, &["ZQPERSON".to_string()]);
    assert_eq!(shouted.user_names, ["Zqperson", "zqunix", "Zqprofile", "zqhome"]);
    let root = [("HOME".to_string(), "/".to_string())].into_iter().collect();
    assert_eq!(crate::report::this_pc(&root, data, &[]).user_names, Vec::<String>::new());
}

/// The screen is a terminal: what a disc says must not move its cursor, colour it or turn a line around.
#[test]
fn a_disc_s_name_cannot_write_to_the_terminal() {
    let s = Scratch::new("ctl-report-terminal");
    let scan = "CINFO:32,0,\"Zq\u{1b}[31mred\tFilm\u{202e}\u{61c}\"\n";
    report_job(&s, &[("scan.txt", scan), ("meta.json", "{}")]);
    let ctx = Ctx::for_test(&s.0);
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    assert!(out.contains("\nIt is about the disc \"Zq [31mred Film\". If that name says "), "{out:?}");
    assert!(out.chars().all(|c| c == '\n' || !(c.is_control() || c == '\u{202e}' || c == '\u{61c}')), "{out:?}");
}

#[test]
fn report_shows_five_names_of_the_disc_and_counts_the_rest() {
    let s = Scratch::new("ctl-report-many");
    let long = "Zqlong ".repeat(10);
    let mut scan = format!("CINFO:32,0,\"EXAMPLE_FILM\"\nTINFO:0,2,0,\"{long}\"\n");
    for (title, name) in ["Zqtwo", "Zqthree", "Zqfour", "Zqfive"].into_iter().enumerate() {
        scan.push_str(&format!("TINFO:{},2,0,\"{name}\"\n", title + 1));
    }
    report_job(&s, &[("scan.txt", &scan)]);
    let ctx = Ctx::for_test(&s.0);
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    let cut: String = long.chars().take(60).collect();
    let names = format!("\"EXAMPLE_FILM\", \"{cut}...\", \"Zqtwo\", \"Zqthree\", \"Zqfour\" and 1 more");
    let line = format!("It is about the disc {names}. If one of those names says something you do not want to share, ");
    assert!(out.contains(&format!("\n{line}use --small.\n")), "{out}");

    // With no name at all the line still says what the file shows.
    report_job(&s, &[("scan.txt", "TCOUNT:0\n"), ("meta.json", "{}")]);
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    let line = "The file shows which disc it is. If you do not want to share that, use --small.";
    assert!(out.contains(&format!("\n{line}\n")), "{out}");
}

#[test]
fn a_name_of_this_pc_among_the_disc_s_names_is_said_and_nothing_otherwise() {
    let s = Scratch::new("ctl-report-mine");
    report_job(&s, &[("meta.json", r#"{ "volume_label": "ZQPERSON_PARTY" }"#), ("scan.txt", "TCOUNT:0\n")]);
    let mut ctx = Ctx::for_test(&s.0);
    // A hint of a name is enough for the sentence, so it says no more than that.
    let advice = "One of the disc's names in the file may hold a name of this PC or its user. A report made with \
                  --small holds none of them.";
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    assert!(!out.contains("holds"), "{out}");
    ctx.env.insert("USERNAME".to_string(), "Zqperson".to_string());
    let (code, out, _) = report_of_job(&ctx, &[]);
    assert_eq!(code, 0);
    assert!(out.contains(&format!("use --small.\n{advice}\nTaken out: ")), "{out}");
}
