# The Installer, Pull Request 3: The Version Notice — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** approved by the owner on 2026-12-29 ("Yes, build it"), with the draft pull request. Built in one session, with one review of the whole branch at the end.

**Goal:** Once a day the engine asks GitHub for the number of the newest release, and says once for each new version that it is out. It can be switched off, and nothing is ever installed by it.

**Architecture:** All decisions are pure functions in `core::new_version`: which number an answer names, whether it is newer, whether a day has passed, whether it was told. The one request is a function in `clients` over today's transport. The engine looks on a timer whether a request is due, makes it on a thread of its own, and gets the answer back as a message to the owner thread.

**Tech Stack:** Rust 1.100.1, the crates of today's `Cargo.lock`. No new crate.

**Spec:** `docs/superpowers/specs/2026-12-29-installer-design.md` ("the design"), part 6.6, and parts 8, 9.3, 13 and 15 (IC-20, IC-21) where they speak of it. The line numbers are those of main at `8a57488b`.

## What the owner is asked

**GitHub.** One draft pull request from this branch with this plan and the code, and pushes to it as the tasks need CI.

- **Recommended: yes.** Merging stays your word.
- *The other answer:* everything stays on the Mac until it is finished, and Windows is tried only at the end.

## Global Constraints

- No other part of the design is built here. The line and the switch on the app's page Help come with that page (the design, part 10).
- The request is a GET of `https://api.github.com/repos/krcm0209/lazymkv/releases/latest` with the header `User-Agent: lazymkv/<version>` and no other header of ours.
- Of the answer only the version number is read. No other text of it reaches a log, a file, a message or a client.
- The message, letter for letter: "lazymkv 0.2.0 is out. You have 0.1.0. You can download it from the lazymkv page on GitHub. Nothing is installed by itself."
- Names: the setting `version_check`, on by default; the event `new_version`; the file `version-check.json`.
- Numbers: the first look 5 minutes after a start, then every 60 minutes; a request at most once in 24 hours.
- Off means that no request is made. So does a set-up that is not finished, and a build whose number is 0.0.0.
- `v` stays 1. A client that does not know the new fields loses nothing.
- Lines at most 120 columns, doc comments as each crate has them (`Def:`, `Use:`).
- Tests first: each is seen to fail for the stated cause. No test asks a website. The Mac's command prefix, `CARGO` below, is always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- As few builds on the Mac as possible (the owner, 2026-12-27). A task builds the crates it changes, and of `fake-tools` only the test files it names. Never `--workspace`, no release build, no target folder shared with another worktree, none below 15 GB of free disk. The whole suite runs in CI. A reviewer builds nothing. The target folder is deleted after the merge.
- Commits: signed, the owner's identity, no agent lines, and none in the pull request's text. Nothing private in the repository: made-up folders and names only.
- Subagents, if any, get a model by name: Sonnet for Tasks 1 and 2, Opus for Task 3 and for every review.

## Review Focus

1. The user switches the notice off: no request goes out, not even one that was due, and an answer that is still on its way says nothing. (Task 3)
2. `settings.json` is damaged, so the engine runs with its defaults, where the notice is on: nothing is asked, since the file may say "off". (Task 3)
3. A PC that is started ten times a day, or an engine that crashes and comes back: still one request a day and one message for each version. (Tasks 1 and 3)
4. A faulty release is taken back, so the newest number falls from 0.3.0 to 0.2.1: no second message, and the line no longer names a version that nobody can download. (Task 1)
5. The app is closed for weeks while two versions come out: when it opens it tells of the newest one only. (Task 3)

## This plan's rulings (VN-R1 to VN-R16)

Rulings made while building are VN-E1 onwards, in the notes.

**When it asks**

- **VN-R1.** A look costs nothing: the engine reads its settings and compares two times. It comes 5 minutes after a start and then every hour, so that a PC that sleeps at night, a set-up that was just finished and a switch that was just turned on are all noticed within the hour. A request goes out only when a look finds the last one a day old.
- **VN-R2.** The time is written to `version-check.json` before the request goes out, and it counts whatever comes back. So no fault of ours can ask GitHub over and over. If the PC has no internet at that moment, the next try is a day later.
- **VN-R3.** If the file can't be written, nothing is asked, a line in the log says why, and the next try is a day later.
- **VN-R4.** A last time that lies in the future counts as "a day ago". It means that the clock was set back, and the notice would otherwise be silent until then.
- **VN-R5.** A file that does not read is dropped with a line in the log, and begun anew. The cost is one request and perhaps one message a second time.
- **VN-R6.** With a `settings.json` that does not read, nothing is asked.

**What it reads**

- **VN-R7.** The number is taken from `tag_name`, which the release workflow makes as `v` and three numbers. With or without the `v`, anything but three numbers is no answer. The number is written anew from what was read (`v00.2.0` gives `0.2.0`), so no text from outside gets further.
- **VN-R8.** No redirect is followed, as for every request today. If the repository were renamed, a new version of lazymkv would have to bring the new address.
- **VN-R9.** "No answer" is one line a day in `engine.log`, with a reason in fixed words. Before the first full release that is `HTTP 404`, which in practice only a trial version with an ending such as `-rc.1` meets.

**What it says**

- **VN-R10.** A version is told when it is newer than the program's own and newer than the last one that was told. The newest version seen is always what the last answer said, so a release that was taken back is gone from the line a day later.
- **VN-R11.** `version-check.json` has the version as told before the message goes out. If the engine ends just then, the message is lost, and the line stays.
- **VN-R12.** The event has the field `version` beside the message, as `folders_closed` has `folders`, so that Home Assistant can use the number.
- **VN-R13.** While the app is connected, the message goes to every client as other notices do. Otherwise it is kept for the app, as `engine_restarted` is, and a newer one takes the place of an older one. It is kept in memory only.
- **VN-R14.** The overview gets the field `new_version`: the number, or `null` when there is none, when it is not newer, or when the notice is off. `lazymkvctl status` prints the overview, so it needs no change. The address is not in it: the app has its own (IC-21).

**Around it**

- **VN-R15.** `version-check.json` does not go into the backup. When somebody goes back to an older version, it stays where it is and still knows what was told. Pull request 4 puts it on the uninstaller's list. As with every new setting, an older engine does not read a `settings.json` that has `version_check`; the backup is for that.
- **VN-R16.** No command asks at once. `lazymkvctl` can switch the notice off and on, and a request by hand is one click on GitHub.

## Files

| File | What |
|---|---|
| `crates/core/src/new_version.rs` (new), `lib.rs` | the numbers, the day, what was told |
| `crates/clients/src/releases.rs` (new), `lib.rs`, `lookups.rs` | the one request |
| `crates/core/src/settings.rs`, `report/tables.rs` | the setting |
| `crates/dev/src/cmd/plan.rs`, `crates/dev/src/cmd/decide/characterisation/*.json`, `crates/fake-tools/tests/report.rs` | the places that list every setting |
| `crates/core/src/{job,ipc}.rs`, `job/tests.rs` | the event, the overview's field |
| `crates/ctl/src/keep_cmd/tests.rs`, `crates/ctl/examples/keep_ask.rs` | they build an overview |
| `crates/engine/src/{lib,native,owner,store,words,app_run,testkit}.rs` | the looks, the file, the message |
| `crates/fake-tools/tests/engine_app.rs` | tests with the whole engine |
| `docs/privacy.md`, `SECURITY.md`, `docs/phase5/version-notice.md` (new), six older documents | Task 4 |

---

### Task 1: The numbers and the request

**Files:**
- Create: `crates/core/src/new_version.rs`, `crates/clients/src/releases.rs`
- Modify: `crates/core/src/lib.rs`, `crates/clients/src/lib.rs`, `crates/clients/src/lookups.rs:120` (`fetch` becomes `pub(crate)`)

**Interfaces:**
- Consumes: `settings::version_triple`, `record::check_format`; `lookups::fetch`, `PendingReason`, `user_agent`.
- Produces, in `lazymkv_core::new_version`:
  - `pub const VERSION_CHECK_FORMAT: &str = "lazymkv version check v1"`
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct OwnVersion`, `pub fn read(text: &str) -> Option<OwnVersion>`, `pub fn text(&self) -> &str`
  - `pub fn released(answer: &[u8]) -> Option<String>`
  - `#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)] pub struct VersionCheck { pub format: String, pub asked_unix: u64, pub newest: Option<String>, pub told: Option<String> }` with `Default` (never asked: 0)
  - `pub fn read(document: &[u8]) -> Result<VersionCheck, String>`
  - `pub fn due(&self, now_unix: u64) -> bool`
  - `pub fn answered(&mut self, released: &str, own: &OwnVersion) -> bool`: notes the answer; true when it is to be told, and then it counts as told
  - `pub fn out(&self, own: &OwnVersion) -> Option<&str>`: the newest version seen, when it is newer than `own`
- Produces, in `lazymkv_clients`: `pub const LATEST_RELEASE_URL: &str`, `pub fn latest_release(t: &dyn HttpTransport) -> Result<String, PendingReason>`

- [ ] **Step 1: Write the failing tests** in `new_version.rs`:

```rust
fn own(text: &str) -> OwnVersion {
    OwnVersion::read(text).unwrap_or_else(|| panic!("{text}"))
}

#[test]
fn a_build_that_is_no_release_has_no_version_to_compare() {
    for text in ["0.0.0", "0.0.0-rc.1", "", "0.1", "v0.1.0", "0.1.0.0", "unknown"] {
        assert_eq!(OwnVersion::read(text), None, "{text}");
    }
}

#[test]
fn a_version_with_an_ending_is_older_than_the_same_number_without_one() {
    for (have, seen, newer) in [
        ("0.1.0", "0.2.0", true),
        ("0.9.0", "0.10.0", true),
        ("0.1.0", "0.1.0", false),
        ("0.2.0", "0.1.9", false),
        ("0.1.0-rc.1", "0.1.0", true),
        ("0.1.0-rc.1", "0.0.9", false),
        ("0.1.0+build.7", "0.1.0", false),
    ] {
        let check = VersionCheck { newest: Some(seen.to_string()), ..VersionCheck::default() };
        assert_eq!(check.out(&own(have)), newer.then_some(seen), "{have} {seen}");
    }
}

#[test]
fn only_the_number_of_an_answer_is_read() {
    let of = |tag: &str| released(json!({"tag_name": tag, "html_url": "https://example.org/x"}).to_string().as_bytes());
    assert_eq!(of("v0.2.0").as_deref(), Some("0.2.0"));
    assert_eq!(of("0.2.0").as_deref(), Some("0.2.0"));
    assert_eq!(of("v00.2.0").as_deref(), Some("0.2.0"));
    for tag in ["", "v", "vv0.2.0", "V0.2.0", "v0.2", "v0.2.0.1", "v0.2.0-rc.1", "v0.2.0 ", "v0.2.0\nx", "v٠.2.0",
        "v99999999999.0.0"] {
        assert_eq!(of(tag), None, "{tag:?}");
    }
    for answer in ["", "[]", "null", "{}", r#"{"tag_name":2}"#, r#"{"name":"v0.2.0"}"#, "<html>v0.2.0</html>"] {
        assert_eq!(released(answer.as_bytes()), None, "{answer}");
    }
}

#[test]
fn a_day_passes_between_two_requests() {
    let asked = VersionCheck { asked_unix: 1_000_000, ..VersionCheck::default() };
    assert!(VersionCheck::default().due(1_000_000));
    assert!(!asked.due(1_000_000));
    assert!(!asked.due(1_000_000 + 86_399));
    assert!(asked.due(1_000_000 + 86_400));
    assert!(asked.due(999_999), "the clock was set back");
}

#[test]
fn each_new_version_is_told_once_and_none_that_was_taken_back() {
    let (mut check, own) = (VersionCheck::default(), own("0.1.0"));
    for (answer, told, out) in [
        ("0.1.0", false, None),
        ("0.2.0", true, Some("0.2.0")),
        ("0.2.0", false, Some("0.2.0")),
        ("0.3.0", true, Some("0.3.0")),
        ("0.2.1", false, Some("0.2.1")),
        ("0.3.0", false, Some("0.3.0")),
        ("0.3.1", true, Some("0.3.1")),
        ("0.0.9", false, None),
    ] {
        assert_eq!(check.answered(answer, &own), told, "{answer}");
        assert_eq!(check.out(&own), out, "{answer}");
    }
    assert_eq!(check.told.as_deref(), Some("0.3.1"));
}

#[test]
fn a_file_that_does_not_fit_is_refused() {
    let written = json!({"format": VERSION_CHECK_FORMAT, "asked_unix": 5, "newest": "0.2.0", "told": null});
    let read = |value: &Value| VersionCheck::read(value.to_string().as_bytes());
    let check = read(&written).unwrap();
    assert_eq!((check.asked_unix, check.newest.as_deref(), check.told), (5, Some("0.2.0"), None));
    for (key, value) in [("format", json!("lazymkv version check v2")), ("asked_unix", json!(-1)),
        ("newest", json!("soon")), ("told", json!("v0.2.0"))] {
        let mut other = written.clone();
        other[key] = value;
        assert!(read(&other).is_err(), "{key}");
    }
    assert!(VersionCheck::read(b"").is_err());
}
```

- [ ] **Step 2: Run them.** `CARGO test --locked --offline -p lazymkv-core --lib new_version::`. Expected: does not compile, the module is empty.
- [ ] **Step 3: Implement.** The own number ends at the first `-` or `+`; only a `-` makes it older. `released` reads one field with `serde`, takes one leading `v` off, reads the rest with `version_triple` and writes the three numbers anew. `VersionCheck::read` refuses a `newest` or `told` that `version_triple` does not read.
- [ ] **Step 4: Run Step 2's command.** Expected: PASS.
- [ ] **Step 5: Write the failing tests** in `releases.rs`, over `RecordedTransport`:

```rust
#[test]
fn github_is_told_the_programs_name_and_version_and_nothing_else() {
    let t = RecordedTransport::new();
    t.answer(LATEST_RELEASE_URL, 200, br#"{"tag_name":"v0.2.0"}"#);
    assert_eq!(latest_release(&t), Ok("0.2.0".to_string()));
    let sent = vec![("User-Agent".to_string(), user_agent())];
    assert_eq!(t.requests(), [("https://api.github.com/repos/krcm0209/lazymkv/releases/latest".to_string(), sent)]);
}

#[test]
fn an_answer_without_a_version_says_why_in_fixed_words() {
    for (status, body, reason) in [
        (404, r#"{"message":"Not Found"}"#, "HTTP 404"),
        (301, "", "HTTP 301"),
        (403, r#"{"message":"rate limit exceeded for 192.0.2.1"}"#, "HTTP 403"),
        (200, r#"{"tag_name":"soon"}"#, "the answer names no version"),
    ] {
        let t = RecordedTransport::new();
        t.answer(LATEST_RELEASE_URL, status, body.as_bytes());
        assert_eq!(latest_release(&t).map_err(|why| reason_text(&why)), Err(reason.to_string()));
    }
    let t = RecordedTransport::new();
    t.fail(LATEST_RELEASE_URL, TransportError::Timeout);
    assert_eq!(latest_release(&t), Err(PendingReason::Timeout));
}
```

- [ ] **Step 6: Run** `CARGO test --locked --offline -p lazymkv-clients --lib releases::`. Expected: does not compile. **Implement** `latest_release` with `fetch`: 200 goes through `released`, every other status is `PendingReason::Status`. Run it again. Expected: PASS.
- [ ] **Step 7: Commit** `feat: the number of the newest release can be asked for`.

### Task 2: The setting

**Files:**
- Modify: `crates/core/src/settings.rs:301` (after `messages`), `crates/core/src/report/tables.rs:600`
- Modify, each a list of every setting: `crates/core/src/settings.rs:1022`, `crates/dev/src/cmd/plan.rs:2291`, the eight files in `crates/dev/src/cmd/decide/characterisation/`, `crates/fake-tools/tests/report.rs:1332`

**Interfaces:**
- Produces: `pub version_check: bool` in `Settings`, default `true`, the last key before `setup_done`.

- [ ] **Step 1: Change the tests that list the settings.** In `the_defaults_serialise_as_spec_14s_keys_in_its_order` the text ends with `"messages":{…},"version_check":true}`. In `plan.rs` the last key is `version_check`. In the eight files `"version_check": true` follows `messages`. In `report.rs` the string for `settings.json` gets `/version_check` after `/messages/webhook`. And a new test beside `every_channel_is_on_until_it_is_switched_off`:

```rust
#[test]
fn the_version_check_is_on_until_it_is_switched_off() {
    let read = |value: serde_json::Value| serde_json::from_value::<Settings>(value).unwrap().version_check;
    assert!(read(serde_json::json!({"minlength_s": 120})), "a file from before the setting");
    assert!(!read(serde_json::json!({"version_check": false})));
}
```

- [ ] **Step 2: Run** `CARGO test --locked --offline -p lazymkv-core --lib settings::`. Expected: does not compile, `Settings` has no `version_check`.
- [ ] **Step 3: Implement** the key and the row `("/version_check", Word)`. Its doc comment says what it switches and that no job reads it.
- [ ] **Step 4: Run** `CARGO test --locked --offline -p lazymkv-core --lib -- settings:: report::`, `CARGO test --locked --offline -p lazymkv-dev --lib -- plan:: decide::` and `CARGO test --locked --offline -p fake-tools --test report`. Expected: PASS. Another test that lists the settings and is not named here is changed in the same way and noted.
- [ ] **Step 5: Commit** `feat: a setting for the notice about new versions`.

### Task 3: The engine asks and tells

**Files:**
- Modify: `crates/core/src/job.rs:444`, `crates/core/src/job/tests.rs:345`, `crates/core/src/ipc.rs:848`
- Modify: `crates/engine/src/lib.rs` (`EngineConfig`, two constants), `native.rs:371`, `store.rs:37`, `words.rs`, `app_run.rs`, `owner.rs`, `testkit.rs`
- Modify: `crates/ctl/src/keep_cmd/tests.rs:57`, `crates/ctl/examples/keep_ask.rs:41` (`new_version: None`)
- Test: `crates/fake-tools/tests/engine_app.rs`, after "The message after a crash"

**Interfaces:**
- Consumes: all of Task 1, `Settings::version_check`.
- Produces:
  - `NotifyEvent::NewVersion { version: String }`, `as_str` `new_version`
  - `Overview::new_version: Option<String>`, the last field, `#[serde(default)]`
  - `words::new_version(version: &str, own: &str) -> String`
  - `lazymkv_engine::VERSION_FIRST_LOOK_MINUTES: u32 = 5`, `VERSION_LOOK_MINUTES: u32 = 60`
  - `EngineConfig::own_version: Option<String>`: the number that is compared; None, or one that `OwnVersion::read` does not take, asks nothing. `native.rs` passes `lazymkv_core::VERSION`
  - `Store::version_check(&self) -> Result<VersionCheck, String>`, `Store::write_version_check(&self, check: &VersionCheck) -> io::Result<()>`, as `pace` and `write_pace` are
  - `AppKeeper::has_app(&self) -> bool`
  - `Msg::VersionLook`, `Msg::VersionAnswer(Result<String, String>)`
  - `Harness::own_version(&self, version: &str)`: from the next `start` on; the harness has None until then

- [ ] **Step 1: Write the failing tests of the words and the types.** In `job/tests.rs` the row `NotifyEvent::NewVersion { version: "0.2.0" }`, `new_version`, `{"event":"new_version","version":"0.2.0"}`. In `ipc.rs` the list of the snapshot's keys ends with `drives`, `new_version`, and an older engine's snapshot without the key reads as None. In `words.rs`: `new_version("0.2.0", "0.1.0")` is the sentence of the Global Constraints.

- [ ] **Step 2: Write the failing tests of the engine** in `engine_app.rs`:

```rust
// ---- The notice about a new version (the installer's pull request 3) ----

const DAY: u64 = 86_400;
const IS_OUT: &str = "lazymkv 0.2.0 is out. You have 0.1.0. You can download it from the lazymkv page on GitHub. \
                      Nothing is installed by itself.";

/// GitHub's newest release is `version`, for every request from now on.
fn release(h: &Harness, version: &str) {
    h.http().answer(LATEST_RELEASE_URL, 200, json!({"tag_name": format!("v{version}")}).to_string().as_bytes());
}

/// Both webhooks, and an engine that takes itself for version 0.1.0.
fn first_release() -> (Harness, Client) {
    let (h, _) = with_webhooks();
    h.own_version("0.1.0");
    h.restart();
    let (c, _) = opened(&h);
    (h, c)
}

/// How often GitHub was asked.
fn asked(h: &Harness) -> usize {
    h.http().requests().iter().filter(|(url, _)| url == LATEST_RELEASE_URL).count()
}

/// The first look after a start, or a later one, `at` this many seconds after the harness's start. It has ended when
/// the engine has answered a request that was sent after it.
fn look(h: &Harness, c: &mut Client, minutes: u32, at: u64) {
    h.host().set_now_ms((common::START + at) * 1000);
    h.timers().fire_lasting(minutes);
    c.ok("history", json!({}));
}

fn kept(h: &Harness) -> Value {
    serde_json::from_slice(&fs::read(h.data().join("version-check.json")).unwrap()).unwrap()
}
```

  The engine decides on its owner thread and asks on another. So a test waits (`Harness::wait`) for a request that is due, and sees that none is due by `kept`, whose `asked_unix` changes before a request goes out.

  The tests, each with these assertions:

  - `a_new_version_is_told_once_and_stays_in_the_overview`: a client that said `hello` as the app; `release("0.2.0")`; the first look. Its `next_notice` has `event` `new_version`, `version` `0.2.0`, `message` `IS_OUT`, and `job_id`, `fingerprint`, `title`, `drive` null. Both webhooks get the same object. The next overview has `new_version` `"0.2.0"`. `kept` is `{"format": "lazymkv version check v1", "asked_unix": START, "newest": "0.2.0", "told": "0.2.0"}`. After `restart` a new client's snapshot has `new_version` `"0.2.0"` without a request, and a look a day later asks again and sends nothing.
  - `github_is_asked_once_a_day`: `release("0.1.0")`. The first look asks: 1. A look at `DAY - 1`: 1. After `restart`, the first look at `DAY - 1`: 1. A look at `DAY`: 2. No notice, and the snapshot's `new_version` is null.
  - `nothing_is_asked_before_it_may_be`: `release("0.2.0")`, and for each of these an engine whose first look and whose look a day later ask nothing and write no `version-check.json`: `{"version_check": false}`; `{"setup_done": false}`; a `settings.json` that holds `{"version_check": false, "x"`; `own_version("0.0.0")`; and an engine that was given no version, which has no timer of 5 minutes either.
  - `a_switch_that_is_turned_off_silences_an_answer_that_is_on_its_way`: the answer waits at `h.http().gate(LATEST_RELEASE_URL)`. After the look, `settings_set {"version_check": false}`, then the gate opens. No notice, no request to a webhook, `new_version` null, `kept` has `newest` null. Turned on again, a look a day later tells of it.
  - `without_the_app_the_message_is_kept_and_a_newer_one_takes_its_place`: no app. `release("0.2.0")`, a look; the webhooks have it. A day later `release("0.3.0")`, a look; the webhooks have both. Then a client says `hello` as the app: it gets one notice, of `0.3.0`, and a second app none.
  - `no_answer_is_one_line_in_the_log`: a 404. `engine.log` has one line that ends `GitHub gave no version number: HTTP 404`; a look an hour later adds none; no notice; `kept` has the time.
  - `a_file_that_cannot_be_written_keeps_github_unasked`: a folder of the name `version-check.json`. The first look asks nothing and writes one line that begins `version-check.json could not be written, so GitHub is not asked`; a look an hour later adds none.
  - `a_damaged_file_is_begun_anew`: `version-check.json` holds `{`. After the start `engine.log` has `version-check.json is dropped, so GitHub is asked anew: ` and the reason; the first look asks and tells.

- [ ] **Step 3: Run** `CARGO test --locked --offline -p lazymkv-core --lib -- job:: ipc::`. Expected: does not compile.
- [ ] **Step 4: Implement** in `owner.rs`:
  - `load` reads the file only when the own version is one to compare. `run` then starts the timer of 5 minutes before its first message.
  - `VersionLook` starts the timer of 60 minutes first. Then it goes on only if `settings_file()` reads, `version_check` is on, `setup_done` is `Some(true)` and the check is `due`. It sets `asked_unix` in memory, writes the file (VN-R3), and asks on a thread of its own, which sends `VersionAnswer`. A stop does not wait for that thread.
  - `VersionAnswer` is dropped when the notice is off by now. An `Err` is the line in the log. Otherwise: `answered`, the file, `mark_overview`, and the message if there is one to tell. A file that can't be written then is a line in the log, and the message goes out.
  - The message: with `has_app` through `send`. Without it, an older `NewVersion` in `for_app` goes and `send_and_keep` takes the new one. The doc comment of `send_and_keep` no longer promises this for later.
  - `overview` fills `new_version` from `out` while `version_check` is on. `quiet_message` drops both messages: a forced stop is no time for news, and the next request comes a day later.
- [ ] **Step 5: Run** Step 3's command, `CARGO test --locked --offline -p lazymkv-engine --lib -- words:: store:: app_run::`, `CARGO test --locked --offline -p lazymkv-ctl --lib keep_cmd` and `CARGO test --locked --offline -p fake-tools --test engine_app --test ctl_engine`. Expected: PASS.
- [ ] **Step 6: Commit** `feat: the engine says when a new version is out`.

### Task 4: documents, review, ready

- [ ] **Step 1: `docs/privacy.md`.** It says what the code does, so it is read whole and compared, not only changed at these places:
  - The first paragraph: a few short requests to two websites about the disc, one request a day to GitHub about a new version, and a message to an address of your own.
  - The table's row: `[GitHub](#github)` | Nothing but the program's name and version | Once a day, after the set-up is finished | Set `version_check` to `false`.
  - "The two websites are always asked over an encrypted connection": all three are.
  - A section "GitHub" after "TMDb", in the form of the others: what is asked and that the answer is public; that GitHub sees the internet address and the version, as every website does; why; when (not before the set-up is finished, at most once a day, some minutes after a start); that nothing is downloaded or installed; how to turn it off, with `lazymkvctl settings set FILE` and a file that holds `{"version_check": false}`; that a build of your own with the number 0.0.0 asks nothing.
  - The webhook's section: one more message, about a new version, which names no disc.
  - "Neither website is ever sent one" (a file path): none of the three is.
  - "lazymkv downloads no program … and it does not look for a new version of itself": the second half goes, the first stays.
  - The part "Planned" goes, since its one point is built.
- [ ] **Step 2: `SECURITY.md:40`.** lazymkv never updates itself. It says when a new version is out, unless that is switched off, and "Watch", "Custom", "Releases" stays as the other way.
- [ ] **Step 3: Notes** in `docs/phase5/version-notice.md`: what was built, the rulings VN-R and VN-E, what CI measured, what is not known (below), and what the others take:
  - Pull request 4: `version-check.json` for the list of what the engine writes.
  - The app's page Help: `overview.new_version` for the line, the setting for the switch, the fixed address `https://github.com/krcm0209/lazymkv/releases/latest` for the link, and `notice` with `new_version` for Windows' message. The app's `match` over the events needs an arm for it.
  - The first release: it has to be published as a full one, and with it the notice is seen for the first time (the design, 9.3).
- [ ] **Step 4: Older documents.**
  - `docs/superpowers/specs/2026-10-04-lazymkv-design.md`: 5 (the row `version-check.json` after `pace.json`), 12 (the event, the field `version`, that it goes to the app alone while the app is closed, no first words), 14 (`version_check`). Part 16.1 and the phase table are left to the app design session, which gets a line in the shared notes.
  - `docs/superpowers/specs/2026-10-21-phase-2-engine-design.md:552`: the file's row.
  - `docs/phase2/engine.md:394`: the event and its field. `docs/phase5/app-engine.md:21` and `:76`: `notice`, the event's row, and `new_version` in `snapshot` and `overview`.
  - `docs/phase5/small-protections.md:187`: the backup does not take the file (VN-R15).
  - `docs/superpowers/specs/2026-12-29-installer-design.md`: 6.6 gets VN-R1, VN-R2 and VN-R10, and part 15 points to VN-R1 to VN-R16.
- [ ] **Step 5: A review of the whole branch** by a fresh Opus reviewer with this plan and the design's part 6.6. It builds nothing. It also holds `docs/privacy.md` against the code, sentence by sentence. Fix what is real.
- [ ] **Step 6:** Commit, push, CI green on three systems. Then ask the owner to mark the pull request ready and to merge it.

## Overlaps with other pull requests

| Pull request | What meets |
|---|---|
| The app's status page (#143, draft) | It has a `match` over every `NotifyEvent` and builds `Overview` in four places. Whichever is merged second adds the arm and the field |
| A disc's extras (#151, draft) | `settings.rs`, `ipc.rs`, `job.rs`, `report/tables.rs`, `owner.rs`, `store.rs`, `words.rs`, the main design's part 14: other lines of the same lists |
| FFmpeg in place of mkvmerge (#130), the library sources (#116) | Only `docs/phase2/engine.md` in the second, on another line |
| Rust 1.101.0 (#113) | Nothing here depends on it |

## What cannot be checked before the first release

- GitHub's real answer to a release of lazymkv: today the address gives 404, since there is none. That lazymkv's transport reaches GitHub over an encrypted connection is the same code that asks TMDb.
- That an installed `0.1.0-rc.1` hears of `0.1.0`. It is part of the release's own test (the design, 9.3).
