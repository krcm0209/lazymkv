# The Desktop App, Pull Request 1: The Shell — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `lazymkv.exe` exists: an icon beside the clock, one window in the approved look, a start without Windows' question, and proof on the mini PC that each risky part works.

**Architecture:** All logic and wording sits in a new crate `app-model`, which has no GPUI and is tested on three systems. The Windows calls (icon, messages, tasks, one app at a time, contrast theme, text size, links) go into `platform`, behind traits or small functions. `crates/ui` only draws and wires the two together. It is a workspace of its own with its own lock file, so GPUI never enters today's builds.

**Tech Stack:** Rust 1.100.1, `windows-sys` 0.101.0 (already there), GPUI Kit 1.1.0 without its styled layer, `async-channel` 2.5.0, GitHub Actions on `windows-latest`.

**Spec:** `docs/superpowers/specs/2026-12-27-tray-app-design.md` ("the design"), parts 4 to 7, 10, 13, 15 and 17.

## What the owner is asked

The plan goes ahead on the recommended answers. Approving the plan is a yes to 1 to 6. Number 7, the mini PC, is asked again when the program is ready.

1. **The new crates.** About 325 for Windows, all in the app's own lock file `crates/ui/Cargo.lock`. Today's `Cargo.lock` gets one entry, `lazymkv-app-model`, and nothing else moves.
   - **Recommended: yes, without the kit's styled layer.** Found for this plan: the kit has an unstyled layer with buttons, fields, choices and dialogs, made for apps with a look of their own. Leaving the styled one out saves about 64 crates and five licence questions.
2. **One more licence.** `arrayref` (reached through the picture drawing) is under BSD-2-Clause, which `about.toml` does not list. It asks for the same as BSD-3-Clause, which is listed, minus one condition.
   - **Recommended: accept it, for the app's list only.**
3. **The 14-day rule.** GPUI Kit 1.1.0 came out on 2026-12-21.
   - **Recommended: Tasks 6 to 11 start on 2027-01-04.** Tasks 1 to 5 use no new crate and start at once.
   - **Changed by the owner on 2026-12-28: an exception for this one.** Tasks 6 to 11 start as soon as CI is green for Tasks 1 to 5. The exception is for GPUI Kit 1.1.0 and the crates it pins exactly. Any other crate younger than 14 days is taken in an older version that the ranges allow, or goes to the owner.
4. **Fonts to download**, from `github.com/google/fonts` at commit `d50d12f162efc7bde4ce60f64b03949c56c9f317`, all under the SIL Open Font License: Anton Regular, Jersey 10 Regular, Barlow Regular, Medium, SemiBold and Bold (0.67 MB, shipped with the app), and Tilt Neon (0.58 MB, only to make the picture of the name, neither shipped nor committed).
5. **The first lock file is made on the Mac.** Three small downloads: the kit's own lock file from its GitHub page, lists of versions by `cargo update`, and each crate's release date from crates.io. Nothing is compiled.
   - *The other answer:* a CI job makes it. That needs two more pushes.
6. **GitHub.** Two pull requests: one with only the design and this plan, now; one draft for the build, with pushes to its branch as the tasks need CI. CI is the only place where the Windows code and the app are compiled. Merging stays the owner's word each time.
7. **The mini PC** (Task 10): about 15 minutes at its screen, one word per answer, and 20 minutes in which it is left alone. No disc, no change to the engine or its task.

## Global Constraints

- The owner's build rule: no Rust build on the Mac that can be avoided. There, only `cargo test --locked --offline -p lazymkv-app-model` and `-p lazymkv-platform --lib --features fakes`, in this worktree's one `target` folder, deleted at the end. Never `crates/ui`, never on the mini PC.
- `gpui-kit = "=1.1.0"` with `default-features = false, features = ["gpui-pre"]`; `gpui` 0.3.0 comes through its exact pin. `windows-sys` stays `=0.101.0`.
- Every Win32 call sits in `platform::win`, each `unsafe` with a `// SAFETY:` line. Rules that need no Windows call sit outside it and are tested on every system. Lines at most 120 columns, doc comments as the crate has them.
- The app's own sentences are in `crates/app-model/src/words.rs` and nowhere else. What `platform` returns in an error is a technical detail, shown after such a sentence and never written to the log. The word is "movie". No sentence needs looking up.
- Contrast: 4.5 for text, 3 for edges and frames. Controls at least 44 px high at 100%. Focus ring 3 px, cream, 3 px away from the control. Nothing blinks, scrolls or flickers.
- Limits on the mini PC: at most 120 MB of memory; at most 0.5% of the processor with the window closed, 5% with it open and changing once a second.
- The build feature `demo` is never in a release. It alone holds the trial's buttons, names and `--probe`.
- Commits: signed, the owner's identity, no agent lines. Nothing private in the repository: no title, host, path or user name of the owner.
- Subagents get a model by name: Sonnet for Tasks 1, 2 and 7, Opus for the others and for every review.

## Review Focus

1. Two quick clicks on the icon, or a second start while the first window still opens: one window, in front. (Tasks 2, 4, 9; "in front" only in Task 10)
2. The taskbar is not there yet at sign-in, or Explorer restarts: the icon appears by itself. (Task 3)
3. A user or folder name with a space, `&` or a letter such as `é`: the tasks are registered and start. (Task 5 registers, Task 10 starts)
4. No usable graphics, as in some remote sessions: a plain sentence, never a silent end; the icon stays. (Tasks 2, 9)
5. Text at 200% in a narrow window: nothing is cut off sideways, and the control with the focus is in view. (Task 8)

## This plan's rulings (SH-R1 to SH-R13)

Rulings made while building are SH-E1 onwards, in the ledger and the notes. SH-E37 is here as well, since it adds a task.

- **SH-R1. No styled layer** (question 1). Two things are then ours: a small element that announces a changed line to a screen reader (about 60 lines, after the kit's own), and all control styles, which the look asks for anyway. It also leaves the size of all text to us; the styled layer resets it on each draw.
- **SH-R2. The lock starts from the kit's own** at tag `v1.1.0`, so the app is built from the versions its makers tested, none newer than 2026-12-21. The crates that `core` and `platform` name directly are then set to the versions of today's lock.
- **SH-R3. Who starts the app is told by one argument.** The task runs `lazymkv.exe --elevated`: the user asked, so the window opens. The engine (pull request 2) adds `--quiet`: only the icon, and a quiet start beside a running app ends without a sign.
- **SH-R4. The app's task allows a second instance** (`Parallel`). With `IgnoreNew` a click in the first second after sign-in would be lost. The second instance signals the first and ends.
- **SH-R5. The app's task has priority 5** (normal). Task Scheduler's usual 7 is below normal. The engine's stays 7.
- **SH-R6. A standard account and a missing task are handled before any window exists**, by Windows' own message box and Windows' own question. The page of the design's 7.3 comes with pull request 3.
- **SH-R7. Text size.** GPUI 0.3.0 does *not* read Windows' text size setting; the design said it did. The app reads it itself and multiplies it with its own zoom, at most 225% together.
- **SH-R8. No graphics while the window is closed.** The app starts with `with_windowing(WindowingRequest::Headless)` and asks for graphics when a window opens (`request_windowing`). A comment in GPUI says this works only on Linux and macOS, its Windows code does it. A start *with* graphics is no way out: GPUI then ends the program when they fail. The other way, should letting go fail: ask once, at the first window, and keep them. The mini PC decides (Task 10). CI's runner has a desktop, and there the order start without graphics, window, second start works.
- **SH-R9. A small log of the app**, `app.log`, new at each start, the last one kept as `app.previous.log`: starts, refusals, crashes. No title and no path in it. Without it a crash of a program without a console leaves no trace. Its folder is the app's own, `lazymkv-app` beside the engine's `win::program_data()` (SH-E32), never an environment variable. Only the one running app writes there, after `protect_app_folder` accepted the folder; if it refuses, nothing is written.
- **SH-R10. "lazymkv keeps working" is said once per PC**, remembered by an empty file `app-closed-once` beside the log. That is in the app's own folder, `lazymkv-app` (SH-E32).
- **SH-R11. The release zip does not carry the app yet.** An empty page is of no use to anyone. `release.yml` and `assemble.ps1` change with pull request 3. The crate notices are made now, since the licences are a question of now.
- **SH-R12. What the kit's test window can prove.** It counts every letter as 0.6 of the font size. The shipped fonts are narrower on average, so a page that fits in a test fits in Latin letters. Real letters are looked at in Task 10, and in Task 9 if CI can draw a window.
- **SH-R13. The tasks are only made for programs that no ordinary program can change.** Otherwise a program could put its own `lazymkv.exe` there and start it with highest rights, without a question. `install` asks `Host::user_writable` for both programs and each folder above them up to, not including, the drive's root, and refuses if one says yes.
- **SH-E37. The app draws the window's top bar itself** (the owner, 2026-12-28: "Yes, build the top bar as in the picture", as long as snapping, keyboard, screen reader and contrast themes stay as good as with Windows' own). Task 10b, after the first sitting. `appears_transparent` takes Windows' bar away, and GPUI's `window_control_area` tells Windows what each part of ours is, so moving, snapping and the mouse's presses on the three buttons stay Windows' work. Three things GPUI 0.3.0 leaves to us: a screen reader's press on the buttons, the way back from the full screen for it (`platform::win::restore_window`), and the window's menu at a right-click (`open_window_menu`). Four more it does in its own way, and a subclass of the window puts them right (`platform::win::complete_top_bar`, set once for each window when it opens): what is under the mouse is said for the place where the mouse is now, and not for the one before (SH-E43); the strip at the window's top edge belongs to the buttons where they are, and changes the window's size only beside them; a mouse that goes from the page to the bar or back has not left the window; and after a change of the screen's scale a window that fills the screen gets the place that Windows gives it, so Close is not cut off. The first window is 1120 by 900. `app-start.ps1` tries all of it, the colors under the mouse too, but what only a person can show: the places that Windows offers on Maximize, Narrator's words, a real change of scale (the script only sends the message, with the scale that the screen has) and the feel. The second sitting looked at these. The conditions hold there, but for the places on Maximize after a quick move from the window's edge, which SH-E43 puts right. The way back is Windows' own bar in the page's black.

## Files

| File | Holds |
|---|---|
| `crates/app-model/src/{lib,start,colors,scale,pages,words,shell,log}.rs` | arguments and the start's decision; palette and contrast; zoom; the list of pages; every sentence; what happens on each event; the log |
| `crates/app-model/tests/locks.rs` | the two lock files agree |
| `crates/platform/src/{tray,look,links,tasks}.rs` | the parts of icon, look, links and tasks that need no Windows call |
| `crates/platform/src/win/{tray,instance,look,dialogs,links,tasks}.rs` | their Windows calls |
| `crates/ui/{Cargo.toml,Cargo.lock,about.toml,crate-notices.txt,build.rs}` | the app's own workspace |
| `crates/ui/src/{main,lib,app,skin,page,demo}.rs`, `src/parts/{sign,button,card,carpet,live}.rs` | wiring, colors and fonts for GPUI, the page, the trial's card, the parts |
| `crates/ui/assets/` | fonts with their licences, icons, name, carpet |
| `.github/workflows/app.yml`, `ci.yml` | the app's job; the second notices run |
| `docs/phase5/app-shell.md` | what was measured and found |

---

### Task 1: `app-model`: start, colors, size, pages, words

**Files:** Create `crates/app-model/Cargo.toml`, `src/{lib,start,colors,scale,pages,words}.rs`. Modify `Cargo.toml` (member), `Cargo.lock` (one entry).

**Interfaces:**
- Consumes: `lazymkv_platform::security::{TokenFacts, ElevationType}`.
- Produces:

```rust
// start.rs
pub struct Args { pub elevated: bool, pub quiet: bool, pub tasks: Option<TaskWish> }
pub enum TaskWish { Install, Remove }
pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Args, String>;
pub enum Decision { RunApp { quiet: bool }, HandOver, NeedsRights, NotAdministrator, Tasks(TaskWish) }
pub fn decide(args: &Args, token: &TokenFacts) -> Decision;
// colors.rs
pub struct Rgb(pub u8, pub u8, pub u8);
pub fn contrast(a: Rgb, b: Rgb) -> f64;
pub struct Palette { /* black, card, sign_black, text, dusk, teal, gold, pink, coral, tube_off, cream, ink, red, unlit, button, button_ink, button_hover, button_pressed, hover, pressed: Rgb */ }
pub const NEON: Palette;
pub struct Look { pub palette: Palette, pub decorated: bool }
impl Look { pub fn on_hover(&self, usual: Rgb) -> Rgb; }       // letters and edges of a button that the mouse is on
pub fn look(contrast_theme: Option<&SystemColors>) -> Look;   // SystemColors: Task 4; until then its own struct here
pub fn pairs(look: &Look) -> Vec<Pair>;                       // Pair { name: &'static str, front: Rgb, back: Rgb, limit: f64 }
// scale.rs
pub struct Zoom(u16);                                          // 100, 110, 125, 150, 175, 200
impl Zoom { pub fn larger(self) -> Zoom; pub fn smaller(self) -> Zoom; }
pub fn factor(text_percent: u32, zoom: Zoom) -> f32;           // 1.0 to 2.25
// pages.rs
pub enum Page { Status, Help }  impl Page { pub const ALL: [Page; 2]; pub fn title(self) -> &'static str; }
```

`Cargo.toml` depends on `lazymkv-core` and `lazymkv-platform`. `core` is first used in pull request 3; it is named now so that the frozen lock moves once.

- [ ] **Step 1: Write the failing tests** (in each file's `mod tests`)

```rust
fn token(elevated: bool, kind: ElevationType) -> TokenFacts { /* user "S-1-5-21-1-2-3-1001", linked = kind != Default */ }

#[test]
fn the_token_decides_and_the_argument_stops_a_loop() {
    let plain = parse_args([]).unwrap();
    let raised = parse_args(["--elevated".into()]).unwrap();
    let quiet = parse_args(["--elevated".into(), "--quiet".into()]).unwrap();
    use ElevationType::*;
    assert_eq!(decide(&plain, &token(false, Limited)), Decision::HandOver);
    assert_eq!(decide(&plain, &token(false, Default)), Decision::NotAdministrator);
    assert_eq!(decide(&plain, &token(true, Default)), Decision::RunApp { quiet: false });   // UAC switched off
    assert_eq!(decide(&quiet, &token(true, Full)), Decision::RunApp { quiet: true });
    // Asked for rights and still without them: say so, never ask again.
    assert_eq!(decide(&raised, &token(false, Limited)), Decision::NeedsRights);
}

#[test]
fn an_unknown_argument_is_refused() {
    assert_eq!(parse_args(["--data".into()]).unwrap_err(), words::unknown_argument("--data"));
    assert_eq!(words::unknown_argument("--data"), "lazymkv does not know \"--data\".");
}

#[test]
fn every_pair_meets_its_limit() {
    for pair in pairs(&look(None)) {
        let found = contrast(pair.front, pair.back);
        assert!(found >= pair.limit, "{}: {found:.2} is below {}", pair.name, pair.limit);
    }
    assert!((contrast(NEON.text, NEON.card) - 15.91).abs() < 0.01);
    assert!((contrast(NEON.pink, NEON.card) - 5.95).abs() < 0.01);
}

#[test]
fn a_contrast_theme_brings_its_own_colors_and_no_decoration() {
    let theme = SystemColors { window: (0, 0, 0), window_text: (255, 255, 255), hot_light: (255, 255, 0), /* … */ };
    let look = look(Some(&theme));
    assert!(!look.decorated);
    assert_eq!((look.palette.black, look.palette.card), (Rgb(0, 0, 0), Rgb(0, 0, 0)));
    assert_eq!((look.palette.text, look.palette.teal), (Rgb(255, 255, 255), Rgb(255, 255, 0)));
    assert_eq!(look.palette.red, look.palette.ink);
    for pair in pairs(&look) { assert!(contrast(pair.front, pair.back) >= pair.limit, "{}", pair.name); }
}

/// Windows' own contrast themes, read from its folder `Resources\Ease of Access Themes`; elsewhere it prints "skipped".
#[test]
fn every_contrast_theme_of_windows_is_readable() { /* the same loop over pairs for each .theme file's [Control Panel\Colors] */ }

#[test]
fn text_size_and_zoom_multiply_within_bounds() {
    let normal = Zoom::default();
    assert_eq!(factor(100, normal), 1.0);
    assert_eq!(factor(150, normal.larger().larger()), 1.875);       // 150% times 125%
    assert_eq!(factor(225, Zoom::MAX), 2.25);
    assert_eq!(factor(0, normal), 1.0);                             // a value Windows never writes
    assert_eq!((normal.smaller(), Zoom::MAX.larger()), (normal, Zoom::MAX));
}
```

- [ ] **Step 2: Run them to see them fail.** `cargo test --locked --offline -p lazymkv-app-model`. Expected: does not compile, `parse_args` not found. (The first run without `--locked` writes the one lock entry; `git diff --stat Cargo.lock` shows 7 or 8 added lines and none removed.)
- [ ] **Step 3: Implement.** Colors are the design's table in 5.1, plus the unlit sign `#CFC8BC`. `pairs` lists each text color on black, card and sign black (4.5); pink and tube-off on the same (3); ink on cream and unlit (4.5); button ink on button (4.5); red on cream (4.5). `button` is the gold and `button_ink` the ink, named apart because a contrast theme needs them apart. Red on the unlit sign reaches only 4.15, so the small line of an unlit sign is ink; `pairs` says so by leaving red out there. `look` maps window to black, card and sign black; window text to text, dusk, coral, pink and tube-off; hot light to teal and gold; highlight to cream and unlit; highlight text to ink and red; button face and button text to the button. In a contrast theme no other text stands on teal or gold.
- [ ] **Step 4: Write `words.rs`**, constants with exactly these texts:

| Name | Text |
|---|---|
| `NAME` | lazymkv |
| `MENU_OPEN`, `MENU_CLOSE` | Open lazymkv; Close this icon (discs still work) |
| `CLOSE_QUESTION` | Discs still work. Windows messages stop until you open lazymkv again or sign in again. Close the icon? |
| `KEEPS_WORKING` | lazymkv keeps working. You find it beside the clock. |
| `NOT_ADMINISTRATOR` | lazymkv needs a Windows account that is an administrator. This one is not. |
| `NEEDS_RIGHTS` | lazymkv could not start with the rights it needs. Start it again and choose Yes when Windows asks. |
| `NO_WINDOW` | lazymkv can't open its window. The icon still works. Restarting the PC often helps. |
| `NAME_TAKEN` | Another program uses lazymkv's name. Restart the PC and start lazymkv again. |
| `SIGN_SMALL`, `SIGN_TITLE` | Coming soon; What your discs are doing |
| `CARD_HEADING`, `CARD_TEXT` | What works today; The icon beside the clock. The rest comes with the next version. |
| `HELP_TEXT` | Help comes with a later version. |
| `TASKS_NOT_MADE` | lazymkv could not set itself up to start with Windows. |
| `unknown_argument(a)` | lazymkv does not know "a". |

- [ ] **Step 5: Run the tests.** Expected: all pass.
- [ ] **Step 6: Commit** `feat: the desktop app's model: start, colors, size and words`.

### Task 2: `app-model`: what happens on each event

**Files:** Create `crates/app-model/src/{shell,log}.rs`.

**Interfaces:**
- Consumes: `words`.
- Produces:

```rust
pub enum Event { Open, WindowOpened, OpenFailed, WindowClosed, CloseAsked, CloseAnswered(bool) }
pub enum Command { OpenWindow, FrontWindow, AskClose, Quit, Tell(&'static str), Message(&'static str), RememberClosed }
pub struct Shell;  // the window: Closed, Opening, Open
impl Shell {
    pub fn new(closed_once: bool) -> Shell;
    pub fn begin(&mut self, quiet: bool) -> Vec<Command>;
    pub fn on(&mut self, event: Event) -> Vec<Command>;
}
pub struct AppLog;  // log.rs
impl AppLog { pub fn start(folder: &Path, now: &str) -> AppLog; pub fn line(&self, now: &str, text: &str); }
```

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn two_quick_clicks_open_one_window() {
    let mut shell = Shell::new(true);
    assert_eq!(shell.begin(true), []);
    assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
    assert_eq!(shell.on(Event::Open), []);                     // it is still opening
    assert_eq!(shell.on(Event::WindowOpened), [Command::FrontWindow]);
    assert_eq!(shell.on(Event::Open), [Command::FrontWindow]);
    assert_eq!(shell.on(Event::WindowClosed), []);
    assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
}

#[test]
fn the_first_close_says_once_that_lazymkv_keeps_working() {
    let mut shell = Shell::new(false);
    assert_eq!(shell.begin(false), [Command::OpenWindow]);
    shell.on(Event::WindowOpened);
    assert_eq!(shell.on(Event::WindowClosed), [Command::Message(words::KEEPS_WORKING), Command::RememberClosed]);
    shell.on(Event::Open);
    shell.on(Event::WindowOpened);
    assert_eq!(shell.on(Event::WindowClosed), []);
}

#[test]
fn a_window_that_cannot_open_is_said_and_can_be_tried_again() {
    let mut shell = Shell::new(true);
    shell.on(Event::Open);
    assert_eq!(shell.on(Event::OpenFailed), [Command::Tell(words::NO_WINDOW)]);
    assert_eq!(shell.on(Event::Open), [Command::OpenWindow]);
}

#[test]
fn closing_the_icon_asks_once_and_only_yes_ends_the_app() {
    let mut shell = Shell::new(true);
    assert_eq!(shell.on(Event::CloseAsked), [Command::AskClose]);
    assert_eq!(shell.on(Event::CloseAsked), []);               // the question is still open
    assert_eq!(shell.on(Event::CloseAnswered(false)), []);
    assert_eq!(shell.on(Event::CloseAsked), [Command::AskClose]);
    assert_eq!(shell.on(Event::CloseAnswered(true)), [Command::Quit]);
}

#[test]
fn a_new_log_keeps_the_last_one() {
    // start, line "a", start again, line "b": app.log ends with "b" and does not hold "a";
    // app.previous.log holds "a". A folder that does not exist: start and line do nothing and do not panic.
}
```

- [ ] **Step 2: Run, see them fail** (`Shell` not found). **Step 3: Implement.** **Step 4: Run, all pass.**
- [ ] **Step 5: Commit** `feat: the desktop app's behaviour on each event`.

### Task 3: `platform`: the icon beside the clock

**Files:** Create `crates/platform/src/tray.rs`, `src/win/tray.rs`. Modify `src/lib.rs`, `src/win/mod.rs`, `src/fakes.rs`, `Cargo.toml` (feature `Win32_UI_Shell`).

**Interfaces:**
- Consumes: the hidden-window pattern of `src/win/drives.rs`.
- Produces:

```rust
pub enum TrayIcon { Ready, Working, NeedsYou, CannotWork }
pub struct TrayView { pub icon: TrayIcon, pub tooltip: String, pub lines: Vec<String> }   // lines: plain text in the menu
pub struct TrayMessage { pub title: String, pub text: String, pub tag: String }           // tag comes back on a click
pub enum TrayEvent { Open, MessageClicked(String), CloseAsked, LookChanged }
pub trait Tray: Send { fn show(&self, view: &TrayView); fn message(&self, message: &TrayMessage); }
pub struct TrayWords { pub open: String, pub close: String }
pub struct TrayIcons { pub ready: &'static [u8], pub working: &'static [u8], pub needs_you: &'static [u8], pub cannot_work: &'static [u8] }  // .ico files
pub fn fit_units(text: &str, units: usize) -> String;
pub fn pick_icon(ico: &[u8], size: u32) -> Option<&[u8]>;
pub enum TrayClick { Open, Menu, Message, Nothing }
pub fn tray_click(code: u32) -> TrayClick;
// win
impl WinTray { pub fn new(words: TrayWords, icons: TrayIcons, view: TrayView, events: Box<dyn Fn(TrayEvent) + Send>) -> io::Result<WinTray>; }
// fakes
pub struct FakeTray { /* views and messages, readable */ }
```

- [ ] **Step 1: Write the failing tests of the pure half** (`src/tray.rs`)

```rust
#[test]
fn a_long_text_is_cut_at_a_whole_letter() {
    assert_eq!(fit_units("short", 127), "short");
    assert_eq!(fit_units("abcdef", 4), "abc…");
    assert_eq!(fit_units("ab🎬cd", 4), "ab…");                 // the film clapper takes two units and is never split
    assert_eq!(fit_units(&"x".repeat(300), 127).encode_utf16().count(), 127);
}

#[test]
fn the_smallest_picture_that_is_large_enough_is_taken() {
    let ico = ico(&[(16, b"a"), (32, b"b"), (0, b"c")]);       // a test helper; 0 stands for 256 in the format
    assert_eq!(pick_icon(&ico, 16), Some(&b"a"[..]));
    assert_eq!(pick_icon(&ico, 20), Some(&b"b"[..]));
    assert_eq!(pick_icon(&ico, 48), Some(&b"c"[..]));
    assert_eq!(pick_icon(&ico[..10], 16), None);               // cut short
}

#[test]
fn each_code_of_the_taskbar_has_its_meaning() {
    assert_eq!(tray_click(0x400), TrayClick::Open);            // NIN_SELECT
    assert_eq!(tray_click(0x401), TrayClick::Open);            // NIN_KEYSELECT
    assert_eq!(tray_click(0x07B), TrayClick::Menu);            // WM_CONTEXTMENU
    assert_eq!(tray_click(0x405), TrayClick::Message);         // NIN_BALLOONUSERCLICK
    assert_eq!(tray_click(0x200), TrayClick::Nothing);         // the mouse only moved
}
```

- [ ] **Step 2: Run them.** `cargo test --locked --offline -p lazymkv-platform --lib --features fakes tray`. Expected: FAIL, not found. **Step 3: Implement the pure half. Step 4: Run, pass.**
- [ ] **Step 5: Implement `WinTray`**, its own thread and hidden top-level window as `WinDrives` has. What the pattern does not settle:
  - `Shell_NotifyIconW` with `NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP`, then `NIM_SETVERSION` with `NOTIFYICON_VERSION_4`; identified by window and number, never by GUID (a GUID is tied to the program's path).
  - `NIM_ADD` that fails (no taskbar yet) is tried again every 2 seconds by a timer, for as long as the app lives. Each try sends `NIM_DELETE` first, since a busy taskbar can add the icon and still report a failure. The version is set after each add that worked.
  - The registered message `TaskbarCreated` adds the icon again. Explorer runs with ordinary rights and the app does not, so Windows may drop this message, the clicks and the three settings messages below: `ChangeWindowMessageFilterEx` with `MSGFLT_ALLOW` for these five, on this window only.
  - The menu: `TrackPopupMenuEx` after `SetForegroundWindow`, then a posted `WM_NULL`. The plain lines are greyed, then a separator, "Open lazymkv" (default, bold), "Close this icon (discs still work)".
  - Messages: `NIF_INFO`, title fitted to 63 units, text to 255, `NIIF_RESPECT_QUIET_TIME`. The tag kept is that of the last message shown.
  - `WM_SETTINGCHANGE`, `WM_SYSCOLORCHANGE` and `WM_THEMECHANGED` send `LookChanged`, at most once per 200 ms.
  - Dropping it removes the icon (`NIM_DELETE`) and joins the thread. `WM_CLOSE` from outside is ignored, as in `WinDrives`.
- [ ] **Step 6: Write its Windows tests** (`src/win/tray.rs`; they run in CI, which has no taskbar): `new` returns although no icon can be added; the timer's retry count rises (a counter behind `#[cfg(test)]`); a posted click code gives `Open`; a posted `TaskbarCreated` calls the add again; two settings messages within 200 ms give one `LookChanged`; drop ends the thread within 5 seconds.
- [ ] **Step 7: Commit** `feat: the icon beside the clock, its menu and its messages`.

### Task 4: `platform`: one app, look, message boxes, links

**Files:** Create `src/{look,links}.rs`, `src/win/{instance,look,dialogs,links}.rs`. Modify `src/security.rs`, `src/win/user_start.rs`, `src/win/mod.rs`, `Cargo.toml` (feature `Win32_UI_Accessibility`), `crates/app-model/src/colors.rs` (uses `platform::look::SystemColors`).

**Interfaces:**
- Consumes: `EngineMutex::take`, `Descriptor`, `open_shell`, `create`, `registry_text`'s pattern.
- Produces:

```rust
// security.rs
pub struct AppNames { pub mutex: String, pub show_event: String }
impl AppNames { pub fn release() -> AppNames; }                        // Local\lazymkv-app and Local\lazymkv-app-show
pub fn show_event_sddl(owner_sid: &str) -> String;
pub fn names_to_drop(names: impl IntoIterator<Item = OsString>) -> Vec<OsString>;    // not in CHILD_ENV_NAMES
// look.rs
pub struct SystemColors { pub window, pub window_text, pub hot_light, pub highlight, pub highlight_text, pub gray_text, pub button_face, pub button_text: (u8, u8, u8) }
pub struct SystemLook { pub text_percent: u32, pub contrast: Option<SystemColors> }
pub fn from_colorref(value: u32) -> (u8, u8, u8);
// links.rs
pub fn link_allowed(url: &str) -> bool;
// win
pub enum InstanceRefusal { Running, NameTaken, Os(io::Error) }
impl AppInstance { pub fn take(names: &AppNames, on_show: Box<dyn Fn() + Send>) -> Result<AppInstance, InstanceRefusal>; }
pub fn signal_app(names: &AppNames, wait: Duration) -> bool;
pub fn system_look() -> SystemLook;
impl TextSizeWatch { pub fn new(on_change: Box<dyn Fn() + Send>) -> io::Result<TextSizeWatch>; }
pub fn tell(title: &str, text: &str);  pub fn ask(title: &str, text: &str) -> bool;  // block; call from a thread of their own
pub fn open_link(url: &str) -> Result<(), UserStartError>;
pub fn prepare_process();                                             // environment, library search, critical-error box
pub enum Raise { Started, Declined, Failed(io::Error) }
pub fn raise_self(arguments: &str) -> Raise;                          // Windows' own question
```

- [ ] **Step 1: Write the failing tests of the pure half**

```rust
#[test]
fn an_ordinary_program_of_the_user_may_only_signal() {
    assert_eq!(show_event_sddl("S-1-5-21-1"),
        "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x120002;;;S-1-5-21-1)S:(ML;;NW;;;ME)");
}
#[test]
fn only_windows_own_variables_stay() {
    let names = ["Path", "GPUI_DISABLE_DIRECT_COMPOSITION", "SystemRoot", "RUST_LOG"].map(OsString::from);
    assert_eq!(names_to_drop(names), ["GPUI_DISABLE_DIRECT_COMPOSITION", "RUST_LOG"].map(OsString::from));
}
#[test]
fn a_color_of_windows_is_read_backwards() { assert_eq!(from_colorref(0x00_11_22_33), (0x33, 0x22, 0x11)); }
#[test]
fn only_a_plain_web_address_is_opened() {
    assert!(link_allowed("https://www.themoviedb.org/settings/api"));
    for bad in ["http://a.b", "https://", "file:///C:/x", "https://a.b/ c", "https://a.b/\"x", "https://ä.b", "-https://a.b"] {
        assert!(!link_allowed(bad), "{bad}");
    }
}
```

> **As built:** the right in the show event's descriptor is `0x20002` and not `0x120002`. A program that may also wait for the event could swallow every signal (SH-E11). Addresses with `?`, `=`, `&` or `#` are refused as well (SH-E13).

- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass** (`-p lazymkv-platform --lib --features fakes`, then `-p lazymkv-app-model`).
- [ ] **Step 5: Implement the Windows half.**
  - `AppInstance`: the mutex through `EngineMutex::take` (its `Squatter` becomes `NameTaken`), then the event, then a thread that waits on the event and on a private stop event. An event that is already there is used if Administrators own it, else `NameTaken`. `signal_app` opens the event with `0x120002`, goes on only if Administrators own it, calls `AllowSetForegroundWindow(ASFW_ANY)`, then sets it. It looks again every 50 ms until `wait` is over, so a second start in the first's first moments still finds it.
    - **As built:** it opens the event with `0x20002` (SH-E11).
  - `system_look`: `SPI_GETHIGHCONTRAST` with `HCF_HIGHCONTRASTON`, `GetSysColor`; the text size is the number `TextScaleFactor` under `HKCU\Software\Microsoft\Accessibility`, 100 when it is missing. `TextSizeWatch` waits on that key with `RegNotifyChangeKeyValue`, on a thread of its own, since nothing Microsoft writes promises a window message for the text size.
  - `open_link`: refuses what `link_allowed` refuses, then starts `explorer.exe` of the Windows folder with the address through `user_start`'s `open_shell` and `create`, checks its token as `DesktopStarter` does, resumes it and lets the handles go. It is put in no Job Object, so nothing ends the browser with the app. `DesktopStarter::start` keeps its behaviour; the shared part moves into one function both call.
  - `prepare_process` runs first in `main`, before any thread: removes what `names_to_drop` gives, `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_APPLICATION_DIR)`, `fail_critical_errors`.
- [ ] **Step 6: Write its Windows tests** with `test_name` names: a second `take` of the same names is `Running`; `signal_app` reaches the first's handler; `signal_app` without an app gives `false` after its wait; a signal sent 300 ms before `take` with a wait of 2 s arrives; an event made by the test without the owner Administrators is not signalled (owner set to the test's own account by its descriptor); `system_look` gives 100 to 225; a watch on a scratch key of the test reports a changed value once.
- [ ] **Step 7: Commit** `feat: one app at a time, Windows' look and text size, links with ordinary rights`.

### Task 5: `platform`: the two tasks

**Files:** Create `crates/platform/src/tasks.rs`, `src/win/tasks.rs`. Modify `src/lib.rs` (`Autostart`), `src/fakes.rs`.

**Interfaces:**
- Produces:

```rust
pub enum TaskKind { Engine, App }
pub enum RunError { Missing, Failed(String) }
pub trait Autostart {
    fn install(&self) -> Result<(), String>;
    fn remove(&self) -> Result<(), String>;
    fn run(&self, kind: TaskKind) -> Result<(), RunError>;
}
pub struct TaskSet { pub folder: String, pub kinds: Vec<TaskKind>, pub earlier: Option<String> }
impl TaskSet { pub fn release() -> TaskSet; }                          // "lazymkv", both, earlier "lazymkv-engine"
pub struct TaskSpec { pub kind: TaskKind, pub program: PathBuf, pub arguments: String, pub user_sid: String }
pub fn task_xml(spec: &TaskSpec) -> String;
pub fn utf16_file(text: &str) -> Vec<u8>;                              // little-endian with its mark, as schtasks reads it
// win
pub struct SchTasks { pub set: TaskSet, pub programs: PathBuf, pub data: PathBuf, pub app_arguments: String, pub host: Arc<dyn Host> }  // impl Autostart
```

> **As built:** there is no `utf16_file` and no field `data`, since no file is written (SH-E18). The tasks are made in `src/win/task_service.rs`, through Task Scheduler's own programming interface.

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn the_engine_starts_at_sign_in_and_the_app_only_when_asked() {
    let engine = task_xml(&spec(TaskKind::Engine, r"C:\Program Files\lazymkv\bin\lazymkv-engine.exe", "--no-window"));
    for part in ["<LogonTrigger><Enabled>true</Enabled><UserId>S-1-5-21-1</UserId><Delay>PT30S</Delay></LogonTrigger>",
        "<LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel>",
        "<MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>", "<Priority>7</Priority>",
        "<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>", "<StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>",
        "<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>",
        "<WorkingDirectory>C:\\Program Files\\lazymkv\\bin</WorkingDirectory>"] {
        assert!(engine.contains(part), "{part}");
    }
    let app = task_xml(&spec(TaskKind::App, r"C:\Program Files\lazymkv\bin\lazymkv.exe", "--elevated"));
    assert!(!app.contains("LogonTrigger"));
    assert!(app.contains("<MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy>") && app.contains("<Priority>5</Priority>"));
}

#[test]
fn a_task_can_be_started_but_not_changed_by_an_ordinary_program() {
    assert!(task_xml(&any()).contains("<SecurityDescriptor>D:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;S-1-5-21-1)</SecurityDescriptor>"));
}

#[test]
fn a_folder_with_special_letters_is_written_safely() {
    let xml = task_xml(&spec(TaskKind::App, r"C:\Zoé & <Söhne>\lazymkv.exe", "--elevated"));
    assert!(xml.contains(r"<Command>C:\Zoé &amp; &lt;Söhne&gt;\lazymkv.exe</Command>"));
    assert_eq!(utf16_file("é")[..], [0xFF, 0xFE, 0xE9, 0x00]);
}
```

> **As built:** the descriptor names Administrators as the owner (SH-E15), and the two tasks have different ones (SH-E16). The app's is `O:BAD:P(A;;FA;;;SY)(A;;FA;;;BA)(A;;GRGX;;;S-1-5-21-1)`. The engine's has `GR` in place of `GRGX`: an ordinary program may read it, and neither start nor end it. The check of `utf16_file` is gone with the function.

- [ ] **Step 2: Run, fail. Step 3: Implement the pure half.** The working folder is the program's path cut at its last backslash, not `Path::parent`, which knows no backslash on Linux and macOS. **Step 4: Run, pass.**
- [ ] **Step 5: Implement `SchTasks`.** `install`: each program of the set must be there, else the error names the missing one; the check of SH-R13, whose error names the folder or file; `protect_data_folder(data)`; write each XML into `data` (`task-engine.xml`, `task-app.xml`), `/Create /TN <folder>\<name> /XML <file> /F`, delete the file; last, `/Query` and `/Delete /F` of `earlier`, so there is always one engine task, never none. `run`: `/Query` first, `Missing` when it fails, then `/Run`. `schtasks.exe` by its full path below `GetSystemWindowsDirectoryW`, no window, no input, ended after 30 seconds; only the exit code is read; its output goes into the error text.
  - **As built:** `/Create … /XML … /F` is gone, and with it the XML files and `protect_data_folder(data)`. It left the old owner and the old rights on a task that was there (SH-E18), and so does Task Scheduler's own interface when it registers over a task. So each task is removed first and then made with "create only"; a name that is taken again in between is an error (SH-E23). The app's task comes first, the engine's second, `earlier` last. When making a task fails, that task is missing, and the error says so. `/Query`, `/Run` and `/Delete` stay with `schtasks.exe`.
- [ ] **Step 6: Write its Windows tests** (CI's account is an administrator): with a task folder named by `test_name`, stand-in programs in `C:\<test_name> Zoé & Co\bin`, whose outer folder the test protects with `protect_data_folder` before it makes `bin`, and an earlier task of its own: `install` returns Ok; `/Query /XML` of both holds the security descriptor and the program's file name (only plain letters are compared, since the console's letters are not UTF-8); the earlier task is gone; no XML file is left; `run(App)` returns Ok; `remove` returns Ok and `run(App)` is then `Missing`. A second test, `programs_an_ordinary_program_can_change_are_refused`: the same in a scratch folder below the temporary folder gives an error that names it, and `/Query` finds no task. A drop guard removes the tests' tasks and folders when an assertion fails.
- [ ] **Step 7: Commit** `feat: the two tasks in Task Scheduler`.
- [ ] **Step 8: Push the branch, open the draft pull request, read CI.** Expected: `test` green on three systems with the new Windows tests in its count. Fix and push until it is.

### Task 6: the app's workspace and its CI job

**Files:** Create `crates/ui/{Cargo.toml,Cargo.lock,about.toml,crate-notices.txt,build.rs}`, `src/{main,lib}.rs`, `.github/workflows/app.yml`, `crates/app-model/tests/locks.rs`. Modify `.gitignore` (`/crates/ui/target`), `.github/workflows/ci.yml` (notices).

**Interfaces:**
- Produces: package `lazymkv-ui`, library `lazymkv_ui`, program `lazymkv`; feature `demo`; the artifacts `lazymkv-app` and `lazymkv-app-trial`.

- [ ] **Step 1: `Cargo.toml`.** Edition 2024 (the kit's own), an empty `[workspace]`, `version = "0.0.0"`, `publish = false`. Dependencies: the two path crates, `gpui-kit` as in Global Constraints, `async-channel = "=2.5.0"`. Dev: `gpui-kit` with `test-support` added. Build: `embed-resource = "=3.0.11"`, the version GPUI itself uses. No profile of its own.
- [ ] **Step 2: Write the failing test** `crates/app-model/tests/locks.rs`

```rust
/// Our own crates get the same version of each crate they name in both lock files (design part 4).
#[test]
fn our_crates_use_the_same_versions_in_both_locks() {
    let (root, app) = (lock("../../Cargo.lock"), lock("../ui/Cargo.lock"));
    let mut compared = 0;
    for own in ["lazymkv-core", "lazymkv-platform", "lazymkv-app-model"] {
        for (name, version) in root.dependencies_of(own) {
            assert_eq!(app.version_for(own, &name), Some(version.as_str()), "{own} uses {name}; run: \
                cargo update --manifest-path crates/ui/Cargo.toml -p {name} --precise {version}");
            compared += 1;
        }
    }
    assert!(compared >= 9, "only {compared} compared, so the reading of the lock files is broken");
}
```

A dependency line in a lock file is `"name"`, or `"name 1.2.3"` when the file holds several versions; `lock` is about 40 lines of plain text reading in the test file, no new crate. From now on a Dependabot pull request that moves one of these about 12 crates is red until that command was run on its branch; the head comment of `dependabot.yml` says so.

- [ ] **Step 3: Make the lock** (question 5; SH-R2). Fetch the kit's `Cargo.lock` at `v1.1.0` (commit `69b14e8f8481e4e675b179c38dfff33e29b304f5`) as `crates/ui/Cargo.lock`. `cargo update --manifest-path crates/ui/Cargo.toml --workspace`, then `--precise` for each crate the test names, `serde` 1.0.229 first, with the crates that belong to it (`serde_core`, `serde_derive`) in the same version. Check with crates.io's API that no crate in it is withdrawn, that none comes from git, and that none is younger than 14 days except the kit and what it pins exactly (question 3). Record the count in the notes.
  - **As built:** `serde`, `serde_core` and `serde_derive` are 1.0.230 in both lock files. 1.0.229 was withdrawn on crates.io, and the owner said yes on 2026-12-28 to moving the root's lock. The owner's exception also covers `gpui-base` 1.1.0. 15 more crates of 2026-12-21 are only named in the lock, and no build for Windows uses them; the notes list them.
- [ ] **Step 4: Run the test.** `cargo test --locked --offline -p lazymkv-app-model --test locks`. Expected: PASS.
- [ ] **Step 5: `build.rs` and a `main.rs`** that calls `prepare_process`, `gpui_kit::application().with_quit_mode(QuitMode::Explicit).with_windowing(WindowingRequest::Headless)`, `gpui_kit::init`, asks for graphics (SH-R8), opens one window with the text "lazymkv" and ends when it closes. `#![windows_subsystem = "windows"]`. `build.rs` embeds the program's icon as resource 1 (GPUI takes the window's icon from there) and links with `/STACK:8000000`, as the kit's own programs do. No manifest of ours: GPUI embeds one (`asInvoker`, sharp on every screen), and two would clash. Elsewhere than on Windows `main` prints one line and ends, so the crate still compiles.
- [ ] **Step 6: `app.yml`.** On pull requests and pushes to main that change `crates/ui/**`, `crates/app-model/**`, `crates/core/**`, `crates/platform/**` (one line each; GitHub knows no braces here), the root `Cargo.toml`, `rust-toolchain.toml`, `.cargo/**` or the file itself, and by hand. One job, `windows-latest`, 90 minutes, `contents: read`, the actions `ci.yml` uses. Steps: the pinned toolchain; a cache of cargo's downloads and `crates/ui/target`, keyed by both lock files and the toolchain; `cargo test --locked` with `RUST_MIN_STACK=8388608`, once plain and once with `--features demo`; `cargo build --release --locked`, kept as `lazymkv-app`; the same with `--features demo`, kept as `lazymkv-app-trial`; a check that neither program holds the names `VCRUNTIME140` or `MSVCP140`, as `assemble.ps1` does it. Each step's time goes into the job's summary.
- [ ] **Step 7: Notices.** `crates/ui/about.toml` is the root's with `BSD-2-Clause` at the end of `accepted` and `targets = ["x86_64-pc-windows-msvc"]`. The `notices` job makes a second file from it, uploads it as `app-crate-notices` and compares it with `crates/ui/crate-notices.txt`. The first run fails and its artifact is committed. Any other licence that turns up goes to the owner.
- [ ] **Step 8: Commit, push, read CI.** Expected: `app` green, the program kept. Write the times and the cache's size into the notes. If the job takes more than 45 minutes, say so to the owner before Task 8.

### Task 7: fonts and pictures

**Files:** Create `crates/ui/assets/fonts/` (six `.ttf`, `Anton-OFL.txt`, `Jersey10-OFL.txt`, `Barlow-OFL.txt`), `assets/icons/{ready,working,needs-you,cannot-work,app}.{svg,ico}`, `assets/{name,carpet}.svg`, `assets/README.md`.

- [ ] **Step 1: Download the fonts** (question 4) and check each file's git blob hash against the one GitHub lists at that commit (`git hash-object`). The README names source, commit and hash of each.
- [ ] **Step 2: Draw.** The four icons after the design's `tray.svg`, on their own dark ground so that they show on a light and a dark taskbar; sizes 16, 20, 24, 32, 48, 256 as PNG inside each `.ico`. The name: the outlines of the seven letters from Tilt Neon as paths, with a glow, so the program needs no font for it. The carpet from the mock-up. Tools: what the Mac has (Python, Node, a browser). Nothing is installed.
- [ ] **Step 3: Look at every picture yourself**, the icons at 16 px on white, grey and black. At 16 px all four must differ without color: check them in greyscale.
- [ ] **Step 4: Write a test** in `crates/platform/src/tray.rs`' tests that reads each `.ico` of `crates/ui/assets/icons` and asserts that `pick_icon` finds sizes 16 to 256. Run: PASS.
- [ ] **Step 5: Commit** `feat: the desktop app's fonts, icons and pictures`.

### Task 8: the page

**Files:** Create `crates/ui/src/{skin,page}.rs`, `src/parts/{mod,sign,button,card,carpet,live}.rs`, `tests/page.rs`.

**Interfaces:**
- Consumes: `Look`, `Rgb`, `factor`, `Page`, `words`; from the kit `base::Button`, `base::Root`, `gpui_kit::accesskit`.
- Produces:

```rust
pub struct Skin { pub look: Look, pub factor: f32 }            // a GPUI global; a change redraws the window
pub fn register(cx: &mut App) -> anyhow::Result<()>;            // fonts, keys, assets
pub struct MainPage;  impl MainPage { pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self; }
pub enum ButtonKind { Main, Second, Nav { current: bool } }
pub fn button(id: &'static str, kind: ButtonKind, label: &str, skin: &Skin, on_click: impl Fn(&mut Window, &mut App) + 'static) -> impl IntoElement;
pub fn sign(small: &str, title: &str, lit: bool, skin: &Skin) -> impl IntoElement;
pub struct Live;  impl Live { pub fn new(id: &'static str, text: impl Into<SharedString>) -> Live; }
```

- [ ] **Step 1: Write the tests** (`#[gpui_kit::test]`, window through `cx.open_window`, page inside `base::Root`)

```rust
#[gpui_kit::test]
fn nothing_is_cut_off_at_any_width(cx: &mut TestAppContext) {
    for (width, factor) in [(1280., 1.), (980., 1.), (640., 1.), (640., 2.), (640., 2.25)] {     // 640 at 200% is 320
        let window = open(cx, width, 700., factor, &NEON_LOOK);
        for text in texts(&window) { assert!(text.left >= 0. && text.right <= width, "{} at {width}, {factor}", text.text); }
        let controls = controls(&window);                                     // every element with the role Button
        for control in &controls {
            assert!(!control.label.is_empty() && control.height >= 44. && control.right <= width);
        }
        assert!(!any_two_overlap(&controls));
    }
}

#[gpui_kit::test]
fn the_keyboard_reaches_everything_in_reading_order(cx: &mut TestAppContext) {
    let window = open(cx, 640., 480., 2., &NEON_LOOK);
    assert_eq!(tab_through(&window), expected());                             // "Status", "Help", with `demo` the five
                                                                              // trial buttons after them; then "Status" again
    for label in ["Status", "Help"] { assert!(focused_is_in_view(&window, label)); }
    press(&window, "enter");                                                  // on Help
    assert!(shown_text(&window).contains(words::HELP_TEXT));
}

#[gpui_kit::test]
fn a_screen_reader_gets_names_and_no_decoration(cx: &mut TestAppContext) {
    let tree = accessibility_tree(cx, &open(cx, 1280., 700., 1., &NEON_LOOK));  // simulate_accessibility_activation, debug_a11y_tree_json
    assert_eq!(labels(&tree, Role::Image), [words::NAME]);                    // only the name; the carpet is not there
    assert_eq!(labels(&tree, Role::Button)[..2], ["Status", "Help"]);
    assert!(labels(&tree, Role::Heading).contains(&words::SIGN_TITLE.to_string()));
}

#[gpui_kit::test]
fn ctrl_plus_and_minus_change_the_size(cx: &mut TestAppContext) { /* "ctrl-=" twice: factor 1.25; "ctrl-0": 1.0 */ }

#[gpui_kit::test]
fn a_contrast_theme_has_no_glow_and_no_carpet(cx: &mut TestAppContext) { /* element "carpet" is absent, "sign" has no shadow */ }
```

`Live` gets a unit test of its own: its node has the role `Status`, `live` is `Polite`, name and value are the text, and empty text sets neither.

- [ ] **Step 2: Implement.** What the design leaves open:
  - All sizes in `rems`; the page calls `window.set_rem_size(px(16. * factor))` before it lays out. "Narrow" is `width / factor < 980`: then one column. The top bar, which came later, has a limit of its own, 640 (SH-E44).
  - The focus ring: the button itself is the outer box, transparent, with 3 px of padding and a 3 px edge that turns cream with `focus_visible`; the painted face is its child. So nothing moves when the ring appears.
  - The page scrolls downwards only. When the focus moves, the control is scrolled into view.
  - Plain text uses `text!`, since a bare string is not in the accessibility tree. The sign's title has the role `Heading`. The name's picture has the role `Image` and `NAME` as its label. The carpet gets neither role nor id for readers.
  - Unlit sign: ground `unlit`, both lines in ink (Task 1).
- [ ] **Step 3: Commit, push, read CI.** Expected: `app` green, the page's tests in its count.

### Task 9: wiring, and a real start in CI

**Files:** Create `crates/ui/src/{app,demo}.rs`, `.github/scripts/app-start.ps1`. Modify `crates/ui/src/main.rs`, `app.yml`.

**Interfaces:**
- Consumes: everything above.
- Produces: `lazymkv.exe [--elevated] [--quiet] [--install-tasks | --remove-tasks]`; with `demo` also `--probe FILE`.

- [ ] **Step 1: `main`**, in this order: `prepare_process`; `parse_args`; `own_token`; `decide`. Then:

| Decision | Does |
|---|---|
| an unknown argument | `tell`, exit code 2 |
| `HandOver` | `signal_app(…, 0 s)`; if none, `run(App)`, then `signal_app(…, 15 s)`, since Task Scheduler only says that it was asked; if either fails, `raise_self("--elevated")`. A "No" to Windows' question ends silently |
| `NotAdministrator`, `NeedsRights` | `tell` with the sentence of `words`, exit code 1 |
| `Tasks(wish)` | needs rights, else exit code 1; `install` or `remove`; an error goes through `tell`, as `TASKS_NOT_MADE` and the detail; exit code 0 or 1, for the installer. No log |
| `RunApp` | `AppInstance::take`. `Running`: `signal_app(…, 2 s)` unless quiet, exit code 0. `NameTaken`: `tell`, exit code 1. Else the data folder and the log (SH-R9), then the app |

- [ ] **Step 2: `app.rs`.** One `async-channel` carries `TrayEvent`s, the show signal and the answers of message boxes into one task on GPUI's thread, which gives them to `Shell` and carries out its commands. `tell` and `ask` run on a thread of their own, since a message box inside GPUI's thread would call back into it. `OpenWindow`: `request_windowing(Windowed)` (SH-R8), then `gpui_kit::open_window`, 1120 by 900 (SH-E37), centered, at least 640 by 480; an error of either is `OpenFailed`, with its text in the log. `WindowClosed` comes from `cx.on_window_closed`. After both, graphics are let go again (`request_windowing(Headless)`), and graphics that are already there are no error, so a second try starts clean. `LookChanged` from the tray and `TextSizeWatch` both read `system_look` and set `Skin`. `Quit` drops the tray, then `cx.quit()`. A panic hook writes to the log.
- [ ] **Step 3: `demo.rs`** (feature `demo`): the names `lazymkv-trial` for task folder, mutex and event, only the app's task, with `--elevated --probe "<data folder>\probe.txt"` as its arguments (quoted, since the folder has a space), and the data folder `..\data` beside the program's. A card "Trial" with the buttons "Send a test message", "Next icon", "Open a web page" (lazymkv's page on GitHub), "Change every second", "End this app", and one line with a made-up title in Cyrillic and Japanese letters. In a build with `demo` the release's names are never used. `--probe FILE` appends a line for each of: `started`, `icon added`, `window open`, `window failed`, `window closed`, `message clicked`, `ended`.
- [ ] **Step 4: Extend `tests/page.rs`** for `--features demo`: the five buttons by keyboard, in order; no overlap at 640 and 200%.
- [ ] **Step 5: `app-start.ps1`**, run by `app.yml` with the trial program: start it with `--elevated --probe`; wait 60 seconds at most for `started`; start it a second time and require exit code 0 within 5 seconds and at most one `window open`; take a picture of the screen and keep it as an artifact; leave it alone for 30 seconds and print memory and processor time; end it. Required: `started`, the second start's code, and either `window open` or `window failed` followed by a program that still runs. Printed only: icon, picture, numbers, since the runner has no desktop session.
- [ ] **Step 6: Commit, push, read CI.** Expected: green, with the start's lines in the summary. If `window open` came, look at the picture: the fonts must be the shipped ones. `window failed` with "not interactive" is the runner's missing desktop and says nothing about SH-R8.

### Task 10: the trial on the mini PC (asked for by name)

**Files:** Create `docs/phase5/app-shell.md` (the results).

Ask first: "May I put the trial program on the mini PC, register the one task `lazymkv-trial\app`, and take both away again? It needs about 15 minutes of you at its screen, and 20 more in which it is left alone." Before it: no disc in work, no other session there, one line to the session that runs the ntfy trial. The engine, its task and its data folder are not touched.

- [ ] **Step 1: Prepare over SSH.** The trial program of the last green run, checked by its hash, in `C:\lazymkv-trial Zoé & Co\bin`, writable by Administrators only, readable and startable for the owner's account (the usual trial folder can be changed by ordinary programs, so SH-R13 refuses it; the name is Review Focus 3). Register the task with `--install-tasks`. Look: `lazymkv-engine`'s task is unchanged.
- [ ] **Step 2: The owner's part**, one line at a time, each answered with one word:

| # | Do | Question |
|---|---|---|
| 1 | Double-click `lazymkv` in the folder that is open | Did Windows ask for permission? |
| 2 | Look at the window | Does it look like the drawing? Are all letters there in the line with the foreign title? |
| 3 | "Send a test message", then put another window on top | Did a message appear? Click it: did the window come to the front? |
| 4 | "Open a web page", then "End this app" | Is the browser still open? |
| 5 | Double-click it again, close the window | Is the icon still there? Did a message say so? |
| 6 | Task Manager: restart Windows Explorer | Did the icon come back? |
| 7 | Settings, text size 150%, then back | Did the text grow, without a restart? |
| 8 | A contrast theme, then back | Is everything readable? |
| 9 | "Change every second", then leave the PC alone for 10 minutes | |
| 10 | Close the window, leave it alone for 10 minutes more | |

- [ ] **Step 3: Measure** over SSH during rows 9 and 10: memory and processor time, and in row 10 whether memory falls when the graphics are let go. Compare with the limits in Global Constraints.
- [ ] **Step 4: Fetch the log and the probe file, then remove** the task, the folder and nothing else. Check that both are gone.
- [ ] **Step 5: Write the results.** A "no" where the design hoped for "yes" has its answer there: no message from the icon: try GPUI's own messages, then the owner decides; Windows asks: that question stays; the browser ends: the owner decides; above a limit: fewer redraws, then measure again; a second window that does not open: SH-R8's other way; no icon after Explorer's restart, or no change of text size or theme: a fault to fix before the merge, tried again in a second, shorter sitting.

### Task 11: documents, review, ready

- [ ] **Step 1: Notes** `docs/phase5/app-shell.md`: what was built, the rulings SH-R and SH-E, the times and sizes of CI, Task 10's table, what pull requests 2 to 5 take from it (the list below).
- [ ] **Step 2: The spec** (`2026-10-04-lazymkv-design.md`): 4.2 gets the rows `app-model` and `ui`; 4.3 `Tray` and `Autostart`; 4.6 the pins, with `gpui-pre` and `gpui-tray` gone. The phase 2 design's 14.1: `schtasks.exe` is chosen. The design's part 19: what is now verified. `ci.yml`'s head comment names `app.yml`.
- [ ] **Step 3: A review of the whole branch** by a fresh Opus reviewer with the plan and the design. Fix what is real.
- [ ] **Step 4: Delete** this worktree's `target`. Commit, push, CI green, then ask the owner to mark the pull request ready and to merge.

## Left to later pull requests

- 2: the engine starts the app (`--quiet`), `hello`, `ui_quit`, one version constant in `core`, the engine's reason for not starting.
- 3: the pipe, the status page, the bulbs, titles that shrink, the tooltip's real text, a click on a message leading to its job, the page for "not running"; `release.yml` and `assemble.ps1` with fonts' licences and the app's notices.
- 4: all optical drives, mapped drive letters, the helper with ordinary rights for keys, Windows' folder dialog.
- 5: Help and the checks by hand.
- With the installer: the program's folder, `--install-tasks` for real, and `scripts/engine-task.ps1`, which still registers `lazymkv-engine` and must stop doing so then.
- Open: whether the zoom is remembered between starts, and where.
