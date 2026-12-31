# The Desktop App, Pull Request 4: The Guided Set-up — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** written on 2026-12-30 against main `deb4cfe0` and krcm0209/lazymkv#157 at `5e3e98c8`; checked twice by a fresh reviewer; approved by the owner on 2026-12-30 (all seven points as recommended, built by subagents).

**Goal:** Somebody who has never seen lazymkv opens the window after the installation, goes through six steps, and lazymkv is ready for the first disc.

**Architecture:** As on the status page, all decisions and words are in `crates/app-model` without a window: a folder `set_up/` with one machine that takes presses and answers and gives one page as a plain value. `crates/ui` draws that value and carries out commands. The engine already tries and saves every value; it only learns to tell MakeMKV's key from MakeMKV itself. `lazymkvctl` gets one helper that stores a password with ordinary rights.

**Tech Stack:** Rust 1.100.1, GPUI Kit `=1.1.0` (its unstyled layer), the crates of today's two lock files. No new crate. One more feature of `windows-sys` 0.101.0: `Win32_Security_Cryptography`, for a random name.

**Spec:** `docs/superpowers/specs/2026-12-27-tray-app-design.md` ("the design"), part 9 with the pictures `setup-1` to `setup-6`, and parts 5, 7.3, 11, 13, 17 and 19. What earlier pull requests left for this one: `docs/phase5/app-status.md`, "What the next pull requests take", and `docs/phase5/app-engine.md`.

## What the owner is asked

The plan goes ahead on the recommended answers. Approving the plan is a yes to 1 to 7. The two sittings (Tasks 6 and 17) are asked again by name when it is time.

1. **Two pull requests in place of one.** 4a is what lies under the page (Tasks 1 to 6), 4b is the page (Tasks 7 to 17).
   - **Recommended: yes.** 4a has no window. It can be written now, beside krcm0209/lazymkv#157, and merged as soon as #157 is. 4b is merged after krcm0209/lazymkv#163 (Administrator protection).
   - *The other answer:* one pull request, twice as long to review, that begins only after #157.
2. **May somebody finish the set-up while MakeMKV has no key?** lazymkv sees whether a key is stored. It can't see whether the free trial runs or whether the key is still good: MakeMKV says that only when it opens a Blu-ray.
   - **Recommended: yes, with a clear note in step 1 and in the last check.** DVDs work without a key, and so do Blu-rays in the free trial. A Blu-ray that then needs a key waits, and "Try again" goes on with it (Task 1).
   - *The other answer:* "Finish" waits for a key. Nobody could then use the free trial.
3. **MakeMKV's window opens with ordinary rights.** The design said: with the app's raised rights (TC-30).
   - **Recommended: ordinary rights.** On a PC with Windows' new Administrator protection the raised window belongs to a hidden account, so a key typed there would not be the user's.
   - *The other answer:* as designed. On such a PC the key is then lost.
4. **"Where to get a key" opens a page of our own documents,** not MakeMKV's shop. It names both ways: buy a key, or use the free one that MakeMKV's maker posts in its forum.
   - **Recommended: yes.** People reported for much of 2026 that the shop sold nothing. Our page can be corrected without a new version of lazymkv.
   - *The other answer:* the button opens the shop.
5. **TMDb's logo.** TMDb's terms ask for its logo beside the sentence that the design has.
   - **Recommended: yes, small, in step 3 and under Help.** It means one download, of the logo's file from TMDb's page for logos. Approving this is your yes to that download.
   - *The other answer:* the sentence alone, as designed. That does not meet the terms.
6. **The free trial counts as fine.** Today lazymkv takes MakeMKV's message "the trial runs" (5050) for a refused key. If MakeMKV 2.1.0 still sends it, no disc would be copied during the trial.
   - **Recommended: change it (Task 1), and look at the real messages in Task 6 before 4a is merged.**
   - *The other answer:* leave it, and find out with the first tester.
7. **GitHub.** One draft pull request for each half, and pushes to its branch as the tasks need CI. Merging stays your word each time.

You read all new sentences before each half is merged (TO-6). They are in this plan already, in the part "The words".

## Global Constraints

- The app never writes `settings.json`, never talks to TMDb or a share, never reads a disc (the design, part 11). lazymkv never types a key into MakeMKV.
- No disc is copied before "Finish" was pressed once. No answer on what to keep is chosen beforehand.
- A folder, a key, an address and a login are tried before they are saved. One that fails is not saved, and the old one stays. One press is one try: a login is never tried again by itself.
- A secret value is never on a command line, in a file, in a log, in an error, in a `Debug` text or in a test's output.
- The window's thread never waits. Everything that can take time has a thread of its own and always gives an answer (`threads::Answer::unless`).
- `v` stays 1. A field or a word may be added; none is renamed, moved or taken away.
- The word is "movie". Every sentence of the app is in `crates/app-model/src/words.rs` or `words/set_up.rs`, letter for letter as in "The words". What a check says comes from `core::check_text`, a question on what to keep from `core::keep`.
- No title, path, name, address or user goes into the app's log. Tests, samples and pictures use made-up ones (`homeserver`, `D:\Movies`).
- For every control (WCAG 2.2 AA; the design, 5.2): a role and a name, a look under the mouse and one while pressed, a face of at least 44 px, the cream ring (3 px wide, 3 px away), nothing by color alone, nothing cut off from 1280 down to 320 px and at 200% text, and in a contrast theme only Windows' own colors.
- Every Win32 call sits in `platform::win`, each `unsafe` with a `// SAFETY:` line. Lines at most 120 columns, doc comments as each crate has them.
- Tests first: each is seen to fail for the stated cause before the code is written. Mac commands start with `CARGO`, always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`.
- Windows' half is type-checked on the Mac with `CARGO check -p lazymkv-platform --tests --features fakes --target x86_64-pc-windows-msvc --locked --offline`, and runs in CI only. `ui` is built only in CI.
- As few builds on the Mac as possible: only the crates a task changes, never `--workspace`, no target folder shared with another worktree, none below 15 GB of free disk. A reviewer builds nothing. The target folder is deleted after the merge.
- A push cancels the CI run before it, so `ci.yml` finishes on Windows before the next push. A macOS job that GitHub cancels for want of a runner is not run again.
- Commits: signed, the owner's identity, no agent lines, none in the pull requests' texts. `CHANGELOG.md` is not touched.
- Subagents get a model by name: Sonnet for Tasks 2 and 5, Opus for the others and for every review.

## Review Focus

1. **A key is pasted with a space, a line break or the word "Bearer" around it.** It is tidied before it is tried, and TMDb's short key still gets its own sentence. (Task 10)
2. **The text changes while its check still runs.** The answer belongs to the old text: it saves nothing and marks nothing. (Task 8)
3. **The engine goes away in the middle of a check.** Buttons are free again, what was typed is still there, and nothing is sent again by itself. (Tasks 8, 13, 15)
4. **Somebody types in a field with space, the arrows, Home or End.** The page does not scroll, and no key press reaches the log. (Task 14)
5. **A folder is typed, and "Next" is pressed without "Check".** It is tried and saved, or the step stays and says why. (Task 9)

## What was looked up (2026-12-30)

**MakeMKV.** From forum posts, bug reports and our own trial of 2.1.0. The texts are not from a list by its maker.

| Message | What it means | When it comes |
|---|---|---|
| 5021 "This application version is too old ..." | this build has passed its time limit, about 60 days after its release, and has no good key | already when the drives are listed |
| 5050 "Evaluation version, 30 day(s) out of 30 remaining" | the free trial runs | seen only in a log of version 1.9.7 |
| 5052 "Evaluation period has expired ..." | the trial is over | when a Blu-ray is opened |
| 5053 "This functionality is shareware. You may evaluate it for 30 days ..." | no key, and the trial has not begun | when a Blu-ray is opened, followed by 5010; seen with 2.1.0 |
| 5055 "Evaluation period has expired, shareware functionality unavailable." | as 5052 | right before 5052 |

- A key is entered under "Help", then "Register". MakeMKV's own page says so. It is stored for the user, in `app_Key` of the registry. The engine reads that place already (`Host::makemkv_app_key`); under Administrator protection only once krcm0209/lazymkv#163 brings the key to its account.
- The trial lasts 30 days, begins once, and MakeMKV asks before it begins. Nothing was found that starts it from the command line.
- **Seen with 2.1.0 on 2026-12-30** (a trial for krcm0209/lazymkv#163; no key, and the free trial never begun): the drive listing prints 1005, 5074 and 5010 and nothing about a key. The Blu-ray prints 5053, then 5010 and `TCOUNT:0`. With a key it lists its titles and says nothing about the key. The exit code is 0 each time.
- So the drive listing does not say that a key is missing, and it may never say that a trial or a key has run out. The first Blu-ray says it then: its scan fails with 5052, 5053 or 5055, and the disc waits for MakeMKV.
- **Stays unknown until Task 6:** 5095 and 5020; what 2.1.0 prints while the trial runs and after it, at the listing and at a disc, and so whether 5050 still comes; what it prints for a key that has run out; what the window says after a key was pasted.

**TMDb.** The pages behind the sign-in were not seen. The names are from guides and TMDb's forum.

- The way: make an account at `https://www.themoviedb.org/signup`, confirm the e-mail, then `https://www.themoviedb.org/settings/api`. Both keys stand there: "API Key" (short) and "API Read Access Token" (long, begins with `eyJ`).
- There is a form. It asks what the key is for (type of use, name, web address, a summary) and for a name, an address and a phone number. An empty web address and a very short summary were refused. The key comes at once.
- **Stays unknown until Task 17:** which fields may stay empty, and the exact words of the personal fields.

**GPUI Kit 1.1.0** (read in its source). The unstyled layer has a text field that can hide its text, radio buttons, check boxes, a switch, and a dialog. GPUI opens Windows' own folder dialog on a thread of its own (`prompt_for_paths`). It has no list that filters while one types. Letters typed into a field, also a hidden one, still reach the window's key observers.

## This plan's rulings (SU-R1 to SU-R30)

Rulings made while building are SU-E1 onwards, in the ledger and the notes.

**MakeMKV and its key**

- **SU-R1. A row of its own, `makemkv_key`, right after `makemkvcon`.** The row for MakeMKV then says only whether it is there, runs and is new enough. This is what EP-R14 left open. *Cost if wrong:* one row.
- **SU-R2. What the key's row can say** is what the drive listing prints and whether a key is stored: a key, the trial, no key, the trial is over, a refused key. The last two show only if MakeMKV says so at the listing. So the row says "MakeMKV has a key.", not the design's "MakeMKV accepts its key.", which nobody can know before a Blu-ray is opened. The sentence for no key is true before, during and after the trial.
- **SU-R3. 5050 alone fails nothing, and 5053 counts as a message about the key.** If a scan fails without such a message, it fails for its own reason. The list is then 5021, 5052, 5053, 5055 and 5095.
- **SU-R4. A new or changed key, or a trial that began, wakes the discs that wait for MakeMKV,** and so does a person's "Try again" when MakeMKV and its key pass. Today only a changed listing does, and "Try again" alone does nothing. The engine's own hourly look stays as it is: it wakes a disc only for a change, or a Blu-ray without a key would be scanned again every hour. The engine keeps a hash of the key in memory only. While MakeMKV's window is open the key's row repeats its last answer; the next check sees the change.

**Values and passwords**

- **SU-R5. Text stays in the window's fields until a press.** The press carries it. A secret is held as `core::ipc::Tried`, whose `Debug` prints "…", up to the pipe's edge, and is dropped once it is stored or refused.
- **SU-R6. Every value goes one way** (`set_up/saving.rs`): try it, save it, let the engine check the row again. For a secret, saving means `secret_set`. If that fails for any reason, or if the look afterwards says that nothing is stored, the helper stores it; then `secret_stored`. No error text is searched for a number. *Cost:* one request more than needed on most PCs.
- **SU-R7. All folders of one press are held against each other first,** with `Settings::validate` over the settings as they would be after the save. Only a new problem of `staging_root` or `tuning_root` counts there (one folder inside another); the rest is the engine's to say. Then each is tried, and all are saved in one `settings_set`. The engine compares a tried folder only with the saved ones. So `overlaps` from it, where the first look found nothing, is about a folder that the same press replaces: that folder is saved with the others, and its row says afterwards whether lazymkv can save there. *Cost:* in this one case a folder is saved before it was tried.
- **SU-R8. The helper checks nothing about who called it.** Any program of the user can already write into the user's own store. The app checks the helper: it must be the process that it started. The helper reads the value back before it says yes; without that, Administrator protection loses it (8 of 8 tries). Only the user's own account may open the pipe, as the design says, and the whole exchange has 30 seconds.
- **SU-R9. If the helper fails too, the page shows one command to type,** with the full path of `lazymkvctl.exe` in quotes, since it is not on the search path, and "Copy" beside it. The command asks for the value and shows nothing of a password.

**The page**

- **SU-R10. One value, `SetUpPage`,** `PartialEq`, as `Status` is. While the app has no connection, the page shows what the status page shows then, with its button.
- **SU-R11. The steps can be done in any order.** "Next" goes on when nothing typed is left untried or failed. The list at the left always goes.
- **SU-R12. "Now" is where you are; "Done" is what the checks say.** A step is done when its values are there and no check of it says a problem; it stays done until one does (9.1). After a start the engine has looked only at MakeMKV and the folders. So the app asks once, when the set-up is shown, for the rows that were not checked, and "not checked" alone never opens a step again. A step with a problem is "Open". Messages is always "You can skip this".
- **SU-R13. A folder's drive letter:** if the engine does not find the drive, the app looks for the letter among the user's network drives in the registry. It then writes the full name into the field and tries that. A drive that was connected only for this session is not listed there; then the page asks for the full name.
- **SU-R14. "Make a folder for shows next to the movies" makes `Shows`** beside the movies' folder. The button is missing when the movies' folder has none above it (a drive or a share itself).
- **SU-R15. A login is asked once for each share,** under the first folder that needs it.
- **SU-R16. A channel without an address shows as off** (TC-17), although its setting is on by default. Switching it on opens the field; it counts as on once an address was tried and stored.
- **SU-R17. The answers on what to keep are a draft in the app until "Save these answers".** Closing the window keeps the draft, ending the app loses it. Text in a field that was not tried goes with the window. The answers are said back before they are saved, as the design has it.
- **SU-R18. Languages are found by typing:** at most eight that fit stand below the field as check boxes. No list that pops up, so there is less for a keyboard and a screen reader to go wrong with. All 188 names are English, and a language's own code works too.
- **SU-R19. "Finish" is not greyed out.** While something would stop the first disc, the button in its place says "Go to {step}" and leads there, or "Check again" where only this step can say what to do (a missing part of lazymkv, a setting without a step, a check that did not run). In the way are: MakeMKV, a refused key or a trial that is over (if the listing says so), no drive, a part of lazymkv missing, one of the three folders, TMDb's key, an open question, a setting that is wrong. Not among them: Java, messages, the start at sign-in, little room, no key yet, agent mode.
- **SU-R20. The app opens its window by itself once for each start, when the engine says that the set-up is not finished** (TC-5). A window that the user closed stays closed until the next start.
- **SU-R21. "Copy" buttons** for the texts of TMDb's form and for the command of SU-R9. The text goes to the clipboard only on the press. A key never does.
- **SU-R29. Who came from another page gets back to it.** A step that was opened from the status page or the review page has a button "Back to {page}" as long as that way is open. The page it came from keeps what was entered there. A press on the bar ends it.
- **SU-R30. What is told to a screen reader:** a new step's title; after a check the field's name and its sentence; after an answer in step 4 the line "Your answer". "Next" that finds a problem puts the focus into that field (5.2).

**Order and files**

- **SU-R22. The page's words get a file and a list of their own:** `words/set_up.rs` and `docs/phase5/app-set-up-words.md`, held together by the same test as today's.
- **SU-R23. The parts of the page know nothing of the set-up:** a field, answers, a switch, a list of steps. The review page and the later settings use them.
- **SU-R24. Nothing of this plan is merged before krcm0209/lazymkv#157, and 4b not before krcm0209/lazymkv#163.** Under Administrator protection the engine sees MakeMKV's key, and helper and window start as the user, only with #163. What can be written earlier is in "Order".
- **SU-R25. Three short pages for users in `docs/help/`** (a key for MakeMKV, Java, a key for TMDb). The buttons open them on GitHub's main branch, since an address with `?` or `#` can't be opened from the app (SH-E13).
- **SU-R26. The installer's last page says again "Its window opens by itself."** (its plan's IN-R12) once SU-R20 is built. The change is part of Task 16 if the installer is on main by then, else that session makes it.
- **SU-R27. The page asks nothing about the folder for tuning evidence, agent mode or the notice about new versions.** They are off or have a default that stops nothing.
- **SU-R28. The Windows test message uses the engine's sentence for a test,** so that all three channels say the same.

## The words

D: from the design or its pictures. C: lazymkv says it already. N: new. `{…}` is filled in. The sign's lines are drawn in capitals.

**The frame**

| Where | Text |
|---|---|
| the bar | Set-up (D) |
| the small line | Step {n} of 6 (D) |
| the list, name for a screen reader | Steps of the set-up (N) |
| the list | MakeMKV; Folders; Movie names; What to keep; Messages; Last check (D) |
| below a step | Done (D); Now (D); Open (N); {count} questions open (D); 1 question open (N); You can skip this (D) |
| buttons | Next; Back; Check; Check again; Browse; Finish (D); Back to {page} (N) |
| the mark of a line | OK; Not needed; Problem; Not checked yet (C); Note; Checking (N) |
| a disc waits in the drive | Your disc waits. lazymkv starts with it when the set-up is done. (D) |
| a value was saved | Saved. (N) |
| a value failed, and an old one stands | Not saved. lazymkv still uses {old}. (N) |
| the same for a key or a login | Not saved. The one from before stays. (N) |
| the engine went away while a value was tried | lazymkv stopped answering, so nothing was saved. Try it again. (N) |
| it went away later | lazymkv stopped answering. Choose Check again to see whether this was saved. (N) |
| the engine refused to save | lazymkv could not save this: {reason} (N) |

**Step 1: First, MakeMKV (D)**

| Where | Text |
|---|---|
| below the title | MakeMKV is the program that reads your discs. It comes from another maker, so you install it yourself. lazymkv then runs it for you. (D) |
| the lines | MakeMKV; MakeMKV's key; Disc drive; Java (D) |
| a key is stored | MakeMKV has a key. (N) |
| the trial runs | MakeMKV is in its free trial. It needs a key when that ends. (D) |
| no key | MakeMKV has no key yet. DVDs work without one. A Blu-ray needs a key or MakeMKV's free trial. The trial lasts 30 days. MakeMKV offers it once, when you open a Blu-ray in its window. (N) |
| the trial is over | MakeMKV's free trial is over. Get a key. Then open MakeMKV, choose Help, then Register, and paste it. Then close MakeMKV. (N) |
| a key that is not accepted | MakeMKV does not accept its key. Open MakeMKV, choose Help, then Register, and paste a new key. Then close MakeMKV. (C) |
| 5021 | This version of MakeMKV has stopped working. Install the newest one over it, then choose Check again. (N) |
| buttons | Get MakeMKV (N); Open MakeMKV; Where to get a key; How to get it (D) |
| a disc waits for MakeMKV already | A disc waits for MakeMKV. Choose Try again on the status page when MakeMKV is ready. (N) |
| after "Open MakeMKV" | Close MakeMKV when you are done, then choose Check again. (N) |
| it did not open | MakeMKV did not open. Open it from the Start menu. (N) |

**Step 2: Where should your movies go? (D)**

| Where | Text |
|---|---|
| the fields | Movies: Finished movies go here. This is the folder your movie player already looks in. / TV shows: Finished episodes go here. / Work in progress: lazymkv keeps a movie here until it is finished. Allow about 100 GB. (D) |
| buttons | Make this folder; Make a folder for shows next to the movies (D); Not now (N) |
| the button in Windows' dialog | Use this folder (N) |
| a login's fields | Name on {host}; Password (N); Show (D); Hide (N) |
| a network drive | {letter}: is {name}. lazymkv uses that name. (D) |
| an unknown drive | lazymkv can't see the drive {letter}:. If it is a network folder, type its full name, such as \\homeserver\media\Movies. (N) |

**Step 3: Where do the names come from? (D)**

| Where | Text |
|---|---|
| below the title | lazymkv looks up titles, years and episodes on TMDb, a free movie database. It needs a key of your own. The key costs nothing. (D) |
| 1 | Make a free account on TMDb. (D) TMDb sends you an e-mail. Open the link in it. (N) |
| 2 | There, open your settings, then API, and ask for a key. (D) |
| 3 | Copy the long text called "API Read Access Token" and paste it here. (D) |
| the form | TMDb asks in a form what the key is for. It is for your own use, and you can write this: (N) |
| to copy | Name: lazymkv / Web address: https://github.com/krcm0209/lazymkv / Summary: lazymkv runs on my own PC and copies the discs that I own. It looks up titles, years and episodes on TMDb to name the files. Only I use this key. (N) |
| below it | The form also asks for your name and address. They go to TMDb and never to lazymkv. (N) |
| buttons | Open TMDb; Show (D); Hide; Open the page with the key; Copy; Copied; Help with the form (N) |
| the field | Your TMDb key (D) |
| with the logo | This product uses the TMDB API but is not endorsed or certified by TMDB. (D) |

**Step 4: What should lazymkv keep? (D)** Questions, answers and what is said back are `core::keep`'s (C).

| Where | Text |
|---|---|
| your answer | Your answer: nothing chosen yet. lazymkv copies no disc until you choose. (D) / Your answer: {count} questions open. lazymkv copies no disc until you choose. / Your answer: 1 question open. lazymkv copies no disc until you choose. (N) |
| buttons | Skip (D); Save these answers; Change an answer (N) |
| before saving | This is what you chose: (N) |
| changed elsewhere | The answers were changed from somewhere else in the meantime, so nothing was saved. (C) These are the ones that stand now. (N) |
| no longer possible | Your earlier answer, {answer}, is no longer possible, so this is asked again. (C) |
| languages | Find a language; {count} languages fit; 1 language fits; No language fits. Type its English name. (N) |

**Step 5: How should lazymkv reach you? (D)**

| Where | Text |
|---|---|
| below the title | lazymkv writes to you when a disc can come out, when it has a question and when something is wrong. (D) |
| the switches | Windows messages: In the corner of this PC's screen. / Home Assistant: On your phone, if you use Home Assistant at home. / Another program: For your own set-up: lazymkv sends each message to a web address. (D) On; Off (D) |
| the fields | Address of the webhook in Home Assistant (D); Web address (N); Show (D); Hide (N) |
| button | Send a test message (D) |
| the message | This is a test message from lazymkv. If you can read it, messages reach you here. (C) |
| results | Home Assistant: sent. / Another program: sent. / {channel}: not sent. {reason} / Windows messages: look at the corner of this PC's screen. / Everything is off, so there is nothing to test. (N) |
| below Windows' result | You see nothing? Look in Windows' Settings under System, then Notifications. (N) |

**Step 6: Ready for the first disc (D)**

| Where | Text |
|---|---|
| all is well | lazymkv tried everything once. All of it works. (D) |
| nothing in the way, but a line has a note or a message channel fails | lazymkv tried everything once. It is ready. Look at the lines that are not OK. (N) |
| something is left, the title | Not ready yet (N) |
| something is left | lazymkv tried everything once. This is still in the way: (N) |
| it runs | lazymkv tries everything once. This can take a minute. (N) |
| the lines | the names of the steps, and Start (D) |
| MakeMKV | Version {version}. {the key's sentence} One disc drive. / {count} disc drives. (N, after D) |
| Folders | lazymkv can save in all three. {room} free. (D) |
| Movie names | TMDb accepts this key. (C) |
| What to keep | what `core::keep` says back (C) |
| Messages | the channels that are on: Windows messages. / Windows messages and Home Assistant. (D) / Windows messages and another program. / Windows messages, Home Assistant and another program. / Home Assistant. / Home Assistant and another program. / Another program. / No messages. (N) |
| a part of lazymkv | A part of lazymkv is missing. Install lazymkv again. Your settings stay. (C) |
| a setting without a step | A setting (C): the engine's reason beside it |
| the button | Finish / Check again (D) / Go to {step} (N) |
| after "Finish", on the status page | The icon beside the clock shows what lazymkv does. Windows 11 hides new icons behind the small arrow there. (N, after D) |

**When Windows stores nothing**

| Where | Text |
|---|---|
| below the field | Windows did not let lazymkv store this. Open the Start menu, type cmd and press Enter. Copy the line below into the black window and press Enter. Then choose Check again. (N) |
| the helper, asking | {name} (not shown): (N) |
| the helper, done | Stored. Go back to lazymkv and choose Check again. (N) |
| the helper, refused | This could not be stored: {reason} (N) |

**The status page**

| Where | Text |
|---|---|
| the card, in place of "The set-up comes with the next version of this app." | The next step is: {step}. (N) |
| its button | Go on with the set-up (N) |
| beside a failed check, a wrong setting and an open question | Go to {step} (N) |

## Files

**4a**

| File | What it is for |
|---|---|
| `crates/core/src/robot/lines.rs` | 5050 is the running trial and no failure; 5053 is one about the key |
| `crates/core/src/check_text.rs` | the row `makemkv_key`, four words, their sentences |
| `crates/engine/src/{selftest,steps}.rs` | the row; a changed key and "Try again" wake waiting discs |
| `crates/app-model/src/checks.rs` | the row's group |
| `crates/core/src/keep/asking.rs` (new) | what a question offers, moved out of `ctl` |
| `crates/platform/src/hand_over.rs`, `src/win/hand_over.rs` (new) | a secret goes to the helper |
| `crates/ctl/src/store_secret.rs` (new) | the helper, and the command to type |
| `crates/platform/src/makemkv_window.rs`, `src/win/makemkv_window.rs`, `src/win/network_drives.rs` (new) | MakeMKV's window; what a network drive is called |
| `docs/help/{makemkv-key,java,tmdb-key}.md` (new) | the three pages behind the buttons |

**4b**

| File | What it is for |
|---|---|
| `crates/app-model/src/set_up/mod.rs` (new) | the steps, the page as a value, the machine |
| `…/set_up/saving.rs` (new) | the one way of a value |
| `…/set_up/{makemkv,folders,names,keep,messages,last}.rs` (new) | one file for each step |
| `…/words/set_up.rs`, `docs/phase5/app-set-up-words.md` (new) | the words and the owner's list |
| `…/{pages,session,shell,asks,icon,incoming,samples}.rs`, `status/{cards,waiting}.rs` | added lines only: the page, its events, the ways that lead to it |
| `crates/ui/src/parts/{field,answers,switch,step_list}.rs` (new) | parts that know no page |
| `crates/ui/src/set_up.rs` (new) | draws the page |
| `crates/ui/src/{page,app,threads,demo}.rs` | the page in the bar, the commands |
| `crates/ui/assets/tmdb.svg` (new) | TMDb's logo |
| `crates/ui/tests/set_up.rs` (new) | the page at every size, and the whole set-up by keyboard |

## Order

| When | Tasks |
|---|---|
| **Now, beside krcm0209/lazymkv#157** | 2, 3, 4, 5. They touch no file of #157 but `ctl/src/keep_cmd.rs`, where it changes two lines |
| Now, on top of #157's branch | 1 (#157 changes other lines of `robot/lines.rs`, `makemkv.rs`, `app-engine.md` and four of its test files), 7 to 12 (new files, and a line or two in `lib.rs`, `words.rs`, `samples.rs`, `incoming.rs` and `scope.sh`) |
| After #157 is merged | 6, then 4a is merged; 13 to 15 |
| After #163 is merged too | 16, then 4b is merged; 17 |

Task 1 meets Task 5 of the plan for Administrator protection (krcm0209/lazymkv#163), which adds 5053 to the same list and expects 5050 there still. Whichever is merged later takes the other in, with SU-R3's five numbers. Tasks 3 and 4 use its `win::real_user_sid()`. Until it is on main they use the process's own SID, and one line changes then.

---

# 4a: what lies under the page

### Task 1: MakeMKV's key has a row of its own

**Files:** Modify `crates/core/src/robot/lines.rs:86-97`, `crates/core/src/check_text.rs`, `crates/engine/src/selftest.rs` (123-170 the memory, `busy`, `first_selftest`, `rows_list_drives`, `folder_closed`, `makemkv_and_drives` at 1193, `recheck` at 1520), `crates/engine/src/steps.rs` (`observe` after the listing), `crates/app-model/src/checks.rs`, `docs/phase5/app-engine.md` (its two tables), and one line each in the two older documents that list the codes (`2026-10-04-lazymkv-design.md`, `2026-10-21-phase-2-engine-design.md`). Test: the same files, `crates/tools/src/makemkv.rs`, `crates/fake-tools/tests/{engine_checks,engine_failures,engine_ipc,engine_unread,engine_file_phase,makemkv_driver}.rs` (`engine_ipc.rs` holds the list of the rows). Fixtures and scenarios that use 5050 for a refused key get 5052 (`git grep 5050`).

**Interfaces:** Produces:

```rust
// core::robot::lines
pub const TRIAL_RUNNING: u32 = 5050;                 // no longer in LICENCE_CODES and MESSAGE_CLASSES; 5053 is new there
pub struct RunSummary { /* … */ pub trial: bool }
// core::check_text: CHECK_ROWS gets "makemkv_key" as its second row (19 rows), CheckCode::ALL has 39 words
CheckCode::{NoKey, Trial, TrialOver, Outdated}       // "no_key", "trial", "trial_over", "outdated"
// engine::selftest
fn key_code(licence: Option<u32>, trial: bool, stored: bool) -> CheckCode;
pub(crate) fn observe(&self, version: Option<String>, licence: Option<u32>, trial: bool, key: Option<&str>);
// recheck of AwaitingMakeMkv for CheckWork::Recheck (a person's `retry`): Some(Event::MakeMkvChanged) when both rows
// pass, else None; for CheckWork::Timed always None, as today
```

`ok`, `trial` and `no_key` pass. The key itself is in no detail and no log.

- [ ] **Step 1: Write the failing tests.**

| Test | What it holds |
|---|---|
| `the_running_trial_is_no_licence_message` (`lines.rs`) | a scan with `MSG:5050`: `summary.licence` and `classed` are `None`, `trial` is true |
| `a_blu_ray_without_a_key_is_a_licence_problem` (`lines.rs`) | `MSG:5053`, then `MSG:5010`: `summary.licence` has the code 5053 |
| `a_scan_in_the_trial_is_a_whole_scan` (`makemkv.rs`) | `MSG:5050`, two titles, `MSG:5011` and a `TCOUNT` line: `ScanOutcome::Done`; with `MSG:5055` before them: `Failed` with `Licence` |
| `what_the_keys_row_says` (`selftest.rs`) | the table below, each row |
| `the_program_and_its_key_have_a_row_each` | a listing with 5052 and a stored key: `makemkvcon` is `Ok`, `makemkv_key` is `LicenceRefused` and not ok; a listing with 5021: `makemkvcon` is `Outdated` |
| `without_makemkv_nothing_is_said_of_its_key` | `makemkvcon` is `NotFound`, `NotRun` or `MakemkvOpen` with no earlier check: `makemkv_key` is `NotChecked` |
| `a_new_key_wakes_waiting_discs` | two equal listings, first without, then with a stored key: `take_changed` is true once; the same key again: false; the first look after a start: false; `trial` from false to true: true |
| `try_again_wakes_a_disc_that_waits_for_makemkv` (`engine_checks.rs`) | a job in `AwaitingMakeMkv`, nothing changed since: `retry` with both rows passing sends it back to its scan, once; with 5052 at the listing it stays; a change at the same moment: it goes back once, not twice |
| `the_hourly_look_wakes_nothing_without_a_change` (`engine_failures.rs`) | a job in `AwaitingMakeMkv`, nothing changed, both rows pass, the hourly timer fires: the job stays, and no message is sent |
| `the_keys_row_while_makemkv_is_open` | after an earlier check the row repeats its answer with `busy`; `makemkvcon` is `MakemkvOpen` |
| `no_key_is_ever_in_a_row` | a stored key `T-made-up`: no row's `Debug` or JSON holds it |
| `every_word_has_its_sentence` (`check_text.rs`, extended) | the five sentences for the key and the one for 5021, letter for letter |
| `every_row_of_the_self_test_has_a_group` (`checks.rs`, extended) | `makemkv_key` belongs to `Group::MakeMkv`; `no_key` and `trial` are no problem |

| Message | A key is stored | No key is stored |
|---|---|---|
| none | `Ok` | `NoKey` |
| 5050 | `Trial` | `Trial` |
| 5021 | `NotChecked` | `NotChecked` |
| 5052, 5055 | `LicenceRefused` | `TrialOver` |
| 5053 | `LicenceRefused` | `NoKey` |
| 5095 | `LicenceRefused` | `LicenceRefused` |

- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-core --locked --offline robot`, then `check_text`; `CARGO test -p lazymkv-engine --locked --offline selftest`. Expected: `trial`, `key_code` and the four words are missing.
- [ ] **Step 3: Implement.** The row is made from the same listing as `makemkvcon`, so no second `makemkvcon` runs, and asking for one of the two rows runs both. The busy memory (`set_last`) holds both rows. `stored` is `host.makemkv_app_key()` with a text that is not empty. It is read after the listing, since #163 brings the key right before it. The hash is `std::hash::DefaultHasher`'s, held in `MakeMkvState`, never written. `makemkv-check.json` keeps version and licence only: after a start trial and key are unknown, and from unknown to known is no change. In `folder_closed` the four new words stand with the ones that no folder has.
- [ ] **Step 4:** All pass; also `CARGO test -p fake-tools --locked --offline --test engine_checks --test engine_ipc --test engine_failures` and `CARGO test -p lazymkv-app-model --locked --offline checks`.
- [ ] **Step 5: Commit** `feat: MakeMKV's key has a check of its own, and the free trial is no problem`.

### Task 2: The rules of asking, for both programs

**Files:** Create `crates/core/src/keep/asking.rs`. Modify `crates/core/src/keep/mod.rs` (also: `Key` derives `PartialOrd, Ord`, for Task 7), `crates/ctl/src/keep_cmd.rs:137-154,335-368,446-476`.

**Interfaces:** Produces, moved from `ctl` with their comments and tests:

```rust
pub enum Choice { Answer { value: String, label: String, gives: &'static str }, AnyLanguage }
pub fn choices(question: &Question, keep: &Keep) -> Vec<Choice>;
pub fn faults(key: Key, value: &str) -> Vec<String>;
pub fn label<'a>(question: &Question, value: &'a str) -> &'a str;
pub fn answer_so_far(question: &Question, keep: &Keep) -> Option<String>;
pub fn still_possible(keep: &Keep, key: Key) -> bool;
pub fn stored(keep: &Keep, keys: &[Key]) -> serde_json::Map<String, Value>;
pub fn changed_elsewhere(before: &Keep, now: &Keep) -> bool;        // `asked` does not count
// new: `value` with `one` put in or taken out, for a question with several answers
pub fn with_choice(question: &Question, value: Option<&str>, one: &str, on: bool) -> Option<String>;
```

- [ ] **Step 1: Write the failing test** `one_choice_more_or_less`: for `sound_languages`: nothing and "eng" on gives "eng"; "eng" and "deu" on gives "eng,deu"; then "every" on gives "every" alone; then "deu" on gives "deu"; "deu" off gives `None`. For a question with one answer: "keep", then "leave_out" on gives "leave_out".
- [ ] **Step 2: Run it.** `CARGO test -p lazymkv-core --locked --offline keep`. Expected: `asking` is missing.
- [ ] **Step 3: Implement.** Move, do not rewrite. An answer that stands alone is "every" or "none".
- [ ] **Step 4:** It passes, and `CARGO test -p lazymkv-ctl --locked --offline keep` passes without a change to its tests.
- [ ] **Step 5: Commit** `refactor: the rules of asking what to keep are in core`.

### Task 3: A password goes to a helper with ordinary rights

**Files:** Create `crates/platform/src/hand_over.rs`, `crates/platform/src/win/hand_over.rs`, `crates/ctl/src/store_secret.rs`. Modify `crates/platform/{Cargo.toml,src/lib.rs,src/win/mod.rs}`, `crates/ctl/src/{lib,share_login}.rs`.

**Interfaces:** Consumes `start_lowered`, `pipe_stream`, `Descriptor::from_sddl`, `CredentialStore`, `share_login::{Vault, read_line}`, `ipc::{Tried, is_secret_name}`. Produces:

```rust
// platform::hand_over, on every system
pub const MOST: usize = 2560;                                        // bytes, as Credential Manager takes them
pub fn pipe_name(random: [u8; 16]) -> String;                        // \\.\pipe\lazymkv-secret-<32 hex digits>
pub fn is_pipe_name(name: &str) -> bool;
pub fn give(stream: &mut IpcStream, value: &str) -> Result<(), String>;    // Err: the helper's reason
pub fn take(stream: &mut IpcStream, store: impl FnOnce(&str) -> Result<(), String>) -> Result<(), String>;
// platform::win
pub const LONGEST: Duration = Duration::from_secs(30);               // from the start of the helper to its answer
pub enum NotHandedOver { NotStarted(UserStartError), NoAnswer, AnotherProgram, Refused(String) }
pub fn hand_over(helper: &Path, name: &str, value: &str) -> Result<(), NotHandedOver>;
pub fn take_over(pipe: &str, store: impl FnOnce(&str) -> Result<(), String>) -> Result<(), String>;
// lazymkvctl store-secret NAME [PIPE]      without PIPE it asks for the value in the console
```

On the pipe: the value's length as four bytes, the value in UTF-8; back come `ok` or the reason on one line of at most 500 bytes.

- [ ] **Step 1: Write the failing tests.**

| Test | What it holds |
|---|---|
| `a_value_goes_over_whole` | a made-up value with a line break, quotes and `ü` arrives as it was; the answer `Ok` comes back |
| `the_helpers_reason_comes_back` | `store` gives `Err("Windows' error 5")`: `give` gives the same text |
| `a_value_that_is_too_long_is_not_sent`, `half_a_value_is_not_stored` | 2561 bytes; an end after half of it: `store` is never called |
| `only_its_own_pipes_have_the_name` | the made name passes; `\\.\pipe\lazymkv`, one with 31 digits and one with a backslash behind it do not |
| `store_secret_stores_what_it_is_given` (ctl, `MemorySecrets`) | value and name; exit 0; neither output nor error text holds the value |
| `store_secret_reads_back` | a store that forgets: exit 1, "This could not be stored: Credential Manager took the entry but does not give it back; try once more" |
| `store_secret_asks_in_the_console` | without PIPE: the prompt, no echo, "Stored. Go back to lazymkv and choose Check again."; for a share it asks as `share-login` does |
| `store_secret_takes_no_other_name` | `staging_root`: exit 2 |
| `a_value_reaches_the_program_that_was_started` (Windows CI) | the test's own program as the helper: the value is there, once |
| `another_program_gets_nothing` (Windows CI) | a second process connects first: `AnotherProgram`, and it read 0 bytes |
| `a_helper_that_never_comes`, `a_helper_that_comes_and_says_nothing` (Windows CI) | with a short limit in the test: `NoAnswer` within it, and the process is ended |
| `only_the_user_may_open_the_pipe` (Windows CI) | the pipe's descriptor, read back, names the user's SID and nobody else |

- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-platform --features fakes --locked --offline hand_over`; `CARGO test -p lazymkv-ctl --locked --offline store_secret`. Expected: the modules are missing.
- [ ] **Step 3: Implement.** The pipe has one instance, `FILE_FLAG_FIRST_PIPE_INSTANCE` and `PIPE_REJECT_REMOTE_CLIENTS`. Its descriptor lets in the user's SID alone, at medium level; the server needs no entry, since it holds the handle. The name is from `BCryptGenRandom`. The client counts only if `GetNamedPipeClientProcessId` is the process that `start_lowered` gave. The value is written once, after that look. At the limit the helper's process is ended, which breaks the pipe and so ends a read that waits. `store-secret` stores with `CredentialStore::set` and reads back.
- [ ] **Step 4:** They pass, and the Windows type check. Windows' tests pass in CI.
- [ ] **Step 5: Commit** `feat: lazymkvctl store-secret keeps a password as the user`.

### Task 4: MakeMKV's window, and what a network drive is called

**Files:** Create `crates/platform/src/makemkv_window.rs`, `crates/platform/src/win/{makemkv_window,network_drives}.rs`. Modify `crates/platform/src/{lib,win/mod}.rs`.

**Interfaces:** Consumes `start_lowered`, `pass_front_on`. Produces:

```rust
pub fn window_beside(console: &str) -> Option<PathBuf>;       // …\makemkvcon64.exe or makemkvcon.exe -> …\makemkv.exe
pub fn drive_letter(path: &str) -> Option<char>;              // "z:\Movies" -> 'Z'; None for a share and for "Z"
pub fn on_share(path: &str, share: &str) -> String;           // ("Z:\Movies", "\\homeserver\media") -> "\\homeserver\media\Movies"
// platform::win
pub fn open_makemkv(program: &Path) -> Result<(), UserStartError>;     // in no Job Object
pub fn network_drive(letter: char) -> Option<String>;                  // RemotePath below Network\<letter> of the user
```

- [ ] **Step 1: Write the failing tests:** `the_window_is_beside_the_program` (both names, any case; another file name and a bare name give `None`), `a_drive_letter_is_read_from_a_path`, `a_path_on_a_drive_becomes_one_on_its_share` (with and without a folder below, with `/`), and in Windows CI `an_unknown_letter_has_no_name` and `a_network_drive_is_read_from_the_registry` (over a key of the test's own, removed at the end).
- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-platform --features fakes --locked --offline makemkv_window`. Expected: missing.
- [ ] **Step 3: Implement.** `open_makemkv` refuses a file that is not there. It passes the front on first, as `open_link` does.
- [ ] **Step 4:** They pass, and the Windows type check.
- [ ] **Step 5: Commit** `feat: open MakeMKV's window as the user, and name a network drive`.

### Task 5: The three pages for users

**Files:** Create `docs/help/makemkv-key.md`, `docs/help/java.md`, `docs/help/tmdb-key.md`.

Each is at most a screen long, in the words of the app, without a picture.

- **makemkv-key:** what works without a key; the free trial and how it starts; buying a key (`https://www.makemkv.com/buy/`); the free key that MakeMKV's maker posts in its forum and that runs out every month or two; "Help", then "Register", without a space at the end; close MakeMKV, then "Check again".
- **java:** what it is for, that lazymkv works without it, Eclipse Temurin 8 for 64-bit Windows as an MSI file (point 9 of `docs/menu-agent/agent-harness.md`).
- **tmdb-key:** the three steps, the texts for the form, that the form asks for a real name and address and why we can't answer for the reader, which of the two keys is the right one, that the form may look different and since when this page was not checked.

- [ ] **Step 1:** Write them. Each address was opened on the day of writing.
- [ ] **Step 2:** A reviewer who has not seen this plan follows each page and names every place where they had to guess.
- [ ] **Step 3: Commit** `docs: help with MakeMKV's key, Java and TMDb's key`.

### Task 6: 4a's end, and what MakeMKV really prints

- [ ] **Step 1:** Notes in `docs/phase5/app-set-up.md`: what was built, the rulings, what is not verified.
- [ ] **Step 2:** One reviewer over the whole branch (Opus) with this plan, the design's 9.3 and 9.9, and Review Focus.
- [ ] **Step 3: The sitting, asked for by name.** On the spare PC with MakeMKV 2.1.0, a Blu-ray drive and one Blu-ray. The trial can begin only once on a PC, so each step is written down before the next. `makemkvcon64 -r --cache=1 info disc:9999`, and the same with `disc:0`: after the trial was accepted in the window, and after a key was entered. The two calls without a key were seen already. Only the codes and texts of the messages go into the notes.
- [ ] **Step 4:** If the listing says nothing about a trial or a key that has run out, the notes say so, and the waiting disc's own entry stays the only place that tells it. Where a message says something else than the table above, Task 1's table and sentences follow the message, with the test first.
- [ ] **Step 5:** The owner reads 4a's sentences and gives the word to merge.

---

# 4b: the page

### Task 7: The steps and the page as one value

**Files:** Create `crates/app-model/src/set_up/mod.rs`, `src/words/set_up.rs`, `docs/phase5/app-set-up-words.md`. Modify `src/{lib,words,samples}.rs`, `.github/scripts/scope.sh` (the new list joins `text_documents`, with one case in its self-test).

**Interfaces:** Consumes `Overview`, `checks::{Verdict, room}`. Produces:

```rust
pub enum Step { MakeMkv, Folders, MovieNames, Keep, Messages, LastCheck }     // ALL, name(), next(), back()
pub enum How { Done, Open, Questions(usize), Skippable }          // SU-R12
pub fn how(step: Step, overview: &Overview) -> How;
pub fn not_checked(overview: &Overview) -> Vec<&'static str>;   // rows to ask for once: `not_checked` or `cancelled`, value there
pub fn first_open(overview: &Overview) -> Step;                 // MakeMkv while no value of the set-up is saved (9.2); then the first
                                                                // that is not done; Messages never; else LastCheck
pub fn is_open(overview: &Overview) -> bool;                    // `setup_done` is not true
pub fn step_of_row(row: &str) -> Option<Step>;                  // all 19 rows; the parts and the start: LastCheck
pub fn step_of_setting(name: &str) -> Option<Step>;
pub enum Stop { GoTo(Step), Here(String) }                      // Here: the sentence, and the button is "Check again"
pub fn stops_the_first_disc(overview: &Overview) -> Option<Stop>;      // SU-R19, in the order of the steps

pub enum Folder { Movies, Shows, Work }                         // setting(): "movies_root", "tv_root", "staging_root"
pub enum Channel { Windows, HomeAssistant, Other }
pub enum Field { Folder(Folder), LoginName(Folder), LoginPassword(Folder), TmdbKey, Address(Channel), Language(Key) }
pub type Typed = BTreeMap<Field, Tried>;
pub enum Mark { Ok, Note, NotNeeded, Problem, NotChecked, Checking }

pub struct SetUpPage {
    pub step: Step, pub list: Vec<StepLine>, pub small: String, pub title: &'static str, pub why: Vec<String>,
    pub notice: Option<String>, pub parts: Vec<Part>, pub back: Option<StepButton>, pub on: StepButton, pub said: String,
}
pub struct StepLine { pub step: Step, pub name: &'static str, pub under: String, pub now: bool, pub done: bool }
pub struct StepButton { pub label: String, pub name: Option<String>, pub press: Press, pub main: bool, pub waits: bool }
pub struct Line { pub mark: Mark, pub text: String }
pub enum Part {
    Check { row: &'static str, name: &'static str, line: Line, buttons: Vec<StepButton> },
    Field { field: Field, label: String, about: Option<&'static str>, hidden: bool, lines: Vec<Line>, buttons: Vec<StepButton> },
    Answers { key: Key, text: &'static str, detail: Option<&'static str>, several: bool, answers: Vec<Answer>, note: Option<String> },
    Languages { key: Key, label: &'static str, found: Vec<Answer>, line: Option<String> },
    Switch { channel: Channel, name: &'static str, about: &'static str, on: bool, waits: bool },
    Way(Vec<(String, Option<StepButton>)>),                     // the numbered lines of step 3
    Copy { label: Option<&'static str>, text: String, press: Press },   // a text or a command with "Copy"
    Text(String), Logo,
}
pub struct Answer { pub value: String, pub label: String, pub gives: &'static str, pub chosen: bool }

pub enum Site { MakeMkv, MakeMkvKey, Java, TmdbSignUp, TmdbKey, TmdbHelp }     // address(), Task 10
pub enum CopyText { FormName, FormAddress, FormSummary, Command(String) }
pub enum Press {
    Go(Step), Back, Next, Check(Field), CheckAgain, Browse(Folder), MakeFolder(Folder), ShowsBesideMovies, NotNow(Folder),
    OpenMakeMkv, OpenPage(Site), Copy(CopyText), Choose { key: Key, value: String, on: bool }, Skip(Key), SaveAnswers,
    ChangeAnswers, Switch(Channel, bool), SendTest, Finish, Return,
    Show(Field, bool),                                           // the four fields that hide their text
}
pub enum Did {
    Press(Press, Typed), Typing(Field, Tried),                   // Typing: a field's text has changed
    Picked(Folder, Option<String>),
    HandedOver { id: u64, result: Result<(), String> }, DriveNamed { id: u64, name: Option<String> }, MakeMkvOpened(bool),
}
pub enum Wants {
    Send { id: u64, kind: &'static str, payload: Value },        // never a secret
    SendValue { id: u64, kind: &'static str, name: String, value: Tried },     // check_value, secret_set
    HandOver { id: u64, name: String, value: Tried }, NameDrive { id: u64, letter: char },
    PickFolder(Folder), OpenMakeMkv(PathBuf), OpenPage(Site), CopyText(String),
    Fill(Field, String), Empty(Field), Focus(Field), TestWindows, ShowPage(Page),
}
```

`Press` and `Step` are the set-up's own. Where `status::Press` or `steps::Step` is needed too, ours is imported as `SetUpPress` and `SetUpStep`. A step is done when its values are there and none of its rows says a problem (a row that was not checked says none): **MakeMkv** `makemkvcon` was found, with `makemkv_key` and `drive`; **Folders** three values; **MovieNames** a stored `tmdb_token`; **Keep** `keep_open` empty; **LastCheck** `setup_done`.

- [ ] **Step 1: Write the failing tests:** `a_fresh_pc_begins_with_makemkv` (only the settings of a new installation: `first_open` is `MakeMkv`, "{count} questions open" with the number of `keep_open`), `a_step_is_judged_by_its_checks` (a table: one row fails, only its step is `Open`), `a_done_step_stays_done_after_a_restart` (all values there, the engine's first self-test: no step is `Open`; `not_checked` names the rows to ask for; `tmdb_token` then `key_refused`: `Open`), `it_begins_at_step_1` (MakeMKV found, nothing saved: `first_open` is `MakeMkv`), `messages_can_always_be_skipped`, `java_and_little_room_stop_nothing`, `a_key_that_is_missing_stops_nothing`, `what_stops_the_first_disc` (each point of SU-R19 in both directions; a missing part, a wrong `minlength_s`, and `not_checked` or `cancelled` for a row in the way: `Here`, each with its sentence), `every_row_has_a_step` (over `CHECK_ROWS`), `every_setting_of_the_set_up_has_a_step`, `the_list_says_what_is_done_and_where_you_are`, `a_disc_that_waits_is_named` (`discs_waiting` not empty: the notice, on every step), `every_sentence_of_the_set_up_is_on_the_owners_page`.
- [ ] **Step 2: Run them.** `CARGO test -p lazymkv-app-model --locked --offline set_up`. Expected: the module is missing.
- [ ] **Step 3: Implement.** `words.rs` gets `pub mod set_up;` and nothing else. The samples get one overview for each step.
- [ ] **Step 4:** They pass.
- [ ] **Step 5: Commit** `feat: the steps of the set-up as plain values`.

### Task 8: The one way of a value

**Files:** Create `crates/app-model/src/set_up/saving.rs`. Modify `src/set_up/mod.rs`, `src/incoming.rs` (an error with `problems` gives the first problem's text in place of "settings_set refused: 1 problems").

**Interfaces:** Consumes Task 7's `Press`, `Did` and `Wants`, `Ids`, `Tried`, `check_text`. Produces:

```rust
impl Wants { pub fn at_pipe(self, pipe: &Pipe) -> Option<Wants> }      // as `Command::at_pipe`: gives back what is not for the pipe
pub struct SetUp { /* step, draft, savings, tests */ }
impl SetUp {
    pub fn open(&mut self, step: Step, from: Option<Page>);      // SU-R29; None from the bar
    pub fn on(&mut self, did: Did, overview: &Overview, ids: &mut Ids) -> Vec<Wants>;
    pub fn answered(&mut self, id: u64, result: &Result<Value, String>, overview: &Overview, ids: &mut Ids) -> Option<Vec<Wants>>;
    pub fn page(&self, overview: &Overview, waits_for_makemkv: bool) -> SetUpPage;      // the session looks at its jobs
    pub fn lost(&mut self);
}
```

The way of one value, each arrow one answer: `check_value` → not ok: its sentence, end. → ok, a setting: `settings_set` → `run_selftest` with that row. → ok, a secret: `secret_set` → ok: `run_selftest`; refused, or the row says `not_set`: `HandOver` → ok: `secret_stored` → `run_selftest`; not: the command to type. For the key and the two addresses "the row says `not_set`" is the sign that Windows lost the value. A share's login has no row, and its folder may not be saved yet. So after `secret_set` the typed folder is tried again (`check_value`): `session_login` or `asks_login` there is the sign, and any other word is the folder's own.

- [ ] **Step 1: Write the failing tests.**

| Test | What it holds |
|---|---|
| `a_value_is_tried_before_it_is_saved` | the first request is `check_value`; `settings_set` or `secret_set` comes only after a row with `ok` |
| `a_value_that_fails_is_not_saved` | a row that is not ok: no further request; its sentence, and "Not saved. lazymkv still uses D:\Movies." when one stands |
| `what_windows_refuses_goes_to_the_helper` | `secret_set` gives `Err`: `HandOver`; then `secret_stored`; then the row is checked again |
| `what_windows_loses_goes_to_the_helper_once` | `secret_set` is ok and the row says `not_set`: `HandOver`; `not_set` once more after that: the command |
| `a_login_that_stays_needs_no_helper` | nothing saved, a share, a login that is fine: `secret_set`, then `check_value` of the folder with `ok`: no `HandOver`; with `session_login`: `HandOver` once |
| `a_refused_save_says_why` | `settings_set` gives `Err`: "lazymkv could not save this: …" with the engine's text, and the old value stands |
| `if_the_helper_fails_there_is_a_command` | `HandedOver` with `Err`: `Part::Copy` with `"C:\Program Files\lazymkv\lazymkvctl.exe" store-secret "tmdb_token"`, and with `"share:\\homeserver\my media"`; "Copy" gives `CopyText` with that line; "Check again" sends `secret_stored` and no value |
| `an_answer_for_an_old_text_counts_for_nothing` (Review Focus 2) | `Typing` while the check runs, then its ok: nothing is saved, no line, the button is free |
| `one_press_is_one_try` | a second press on the same button while it runs: nothing |
| `after_a_loss_nothing_goes_on_by_itself` (Review Focus 3) | `lost` in each of the stages: every button is free. While `check_value` ran: "… so nothing was saved. Try it again."; from `settings_set` or `secret_set` on: "… Choose Check again to see whether this was saved." An answer with the old number: `None` |
| `what_is_told` (SU-R30) | `said` after a check that failed, one that passed, and a new step |
| `no_secret_is_in_a_debug_text` | `{:?}` of `Did`, `Wants`, `SetUp` and `SetUpPage` at each stage never holds the made-up key |
| `a_value_becomes_json_only_at_the_pipe` | `Wants::at_pipe` sends `{"name": …, "value": …}`, and gives nothing back |

- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: a value is tried, saved and checked in one way`.

### Task 9: Step 1 and step 2

**Files:** Create `crates/app-model/src/set_up/{makemkv,folders}.rs`.

**Interfaces:** Consumes Tasks 4, 7 and 8; `platform::shares::{share_of, share_secret_name, host_of}`. Produces the parts of both steps, and `fn beside(movies: &str) -> Option<String>`.

- [ ] **Step 1: Write the failing tests.**

| Test | What it holds |
|---|---|
| `makemkv_step_in_every_state` | for each word of the four rows: mark, sentence and buttons. "Get MakeMKV" for `not_found`, `below_minimum` and `outdated`; "Open MakeMKV" and "Where to get a key" for `no_key`, `trial`, `trial_over` and `licence_refused`; "How to get it" for Java's `not_found`; a job that waits for MakeMKV: "A disc waits for MakeMKV. …" |
| `makemkv_opens_beside_the_checked_program` | `OpenMakeMkv` with `makemkv.exe` beside the row's `path`; `MakeMkvOpened(false)`: its sentence |
| `check_again_checks_this_step` | `run_selftest` with the step's rows: the four of step 1, the three folders of step 2. On steps 3 and 5 the button stands only after a loss, with that step's rows |
| `next_tries_what_was_typed` (Review Focus 5) | three folders typed, "Next": three `check_value`, then **one** `settings_set` with the three keys, then step 3; one of them fails: nothing is saved, step 2 stays, the two others say that they are fine, and `Focus` goes to the one that failed |
| `three_new_folders_are_held_against_each_other` (SU-R7) | nothing saved, `D:\Movies` and work in `D:\Movies\work`: the `overlaps` sentence of `core` at the work folder, and no request |
| `two_folders_that_change_places` | saved movies `D:\A` and work `D:\B`, typed the other way round; the engine says `overlaps` for both: one `settings_set` with both, then their rows |
| `a_mistyped_folder_is_the_engines_to_judge` | movies `Movies`: no sentence of the first look, one `check_value`, and the engine's sentence at the field |
| `next_leaves_an_empty_step` | nothing typed: step 3 at once |
| `a_missing_folder_can_be_made` | `missing`: "Make this folder"; pressed: `make_folder`, then `check_value` |
| `shows_beside_movies` | `D:\Movies` gives `D:\Shows`, `\\homeserver\media\Movies` gives `\\homeserver\media\Shows`; no button for `D:\` and `\\homeserver\Movies` |
| `a_share_that_asks_gets_two_fields` | `asks_login`: name and password below that folder; the check goes to `share:\\homeserver\media` with both on two lines; its ok stores it, and then the folder is tried again and saved (Task 8) |
| `a_login_is_asked_once_for_a_share` | two folders on it: the fields stand below the first only |
| `a_refused_login_is_not_tried_again` | `login_refused`: its sentence below the fields, no request until the next press |
| `a_login_that_is_offered_can_wait` | `session_login`: the folder is saved, the fields have "Not now", and the step is done either way |
| `a_network_drive_gets_its_full_name` | `Z:\Movies` with `no_answer`: `NameDrive('Z')`; a name: `Fill`, "Z: is \\homeserver\media. lazymkv uses that name.", and a new check; no name: "lazymkv can't see the drive Z:. …" |
| `a_picked_folder_is_tried_at_once` | `Picked` with a folder: `Fill` and `check_value`; without one: nothing |

- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the set-up's first two steps`.

### Task 10: Step 3 and step 5

**Files:** Create `crates/app-model/src/set_up/{names,messages}.rs`.

**Interfaces:** Consumes Tasks 7 and 8. Produces both steps' parts, `Site::address()`, and `fn tidied(key: &str) -> String`.

- [ ] **Step 1: Write the failing tests:** `every_page_can_be_opened` (each `Site::address()` passes `link_allowed`), `a_pasted_key_is_tidied` (Review Focus 1: spaces and line breaks around and inside, a leading `Bearer `; the short key's 32 digits stay as they are), `the_short_key_has_its_own_sentence`, `hidden_until_asked` (the key, a login's password and both addresses are `hidden`; `Show(field, true)` shows it and the button says "Hide"; a new step or a stored value hides it again; the page value never holds the text), `the_form_has_texts_to_copy` (three; a press gives `CopyText` with that text), `the_logo_is_beside_the_sentence`, `a_channel_without_an_address_is_off` (`messages` as the engine sets it for a new installation), `switching_on_opens_the_field` (no request yet; an address that is fine: `secret_set`, then `settings_set {"messages": {"home_assistant": true}}` when it was off), `switching_off_keeps_the_address` (`settings_set` with false, no `secret_unset`), `a_test_goes_to_each_channel_that_is_on` (`TestWindows` and `test_message`; the results, a reason is shown; for Windows only where to look, since nobody hears back from it; all off: its sentence), `this_step_is_never_in_the_way`.
- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the set-up's steps for names and messages`.

### Task 11: Step 4

**Files:** Create `crates/app-model/src/set_up/keep.rs`.

**Interfaces:** Consumes Task 2, `keep::{questions, Page, say_back, INTRO}`, `lang::{LANGUAGE_NAMES, find}`. Produces the step's parts, `fn found(typed: &str) -> Vec<(&'static str, &'static str)>` (at most eight).

One page of `core` at a time, under its title. "Next" goes to the page's successor among those that have a shown question, and after the last one to what is said back.

- [ ] **Step 1: Write the failing tests:** `nothing_is_chosen_beforehand` (a new installation: no `Answer` is `chosen`, on any page), `all_answers_look_the_same` (the parts differ in nothing but text), `everything_asks_few_and_i_choose_asks_many` (3 more and 18 more after the first answer), `skip_leaves_a_question_open` (the same place on every question; the list counts it), `your_answer_counts_and_then_says_back` (and `said` has that line after each answer), `saved_only_after_it_was_said_back` (one `settings_set` with the changed keys only), `changed_elsewhere_saves_nothing` (another `keep` in the overview than at the start: the sentence, and the draft becomes the one that stands), `a_first_language_that_went_is_asked_again`, `languages_are_found_by_name_and_code` ("ger" and "Germ" give German; "deu" gives German; "x" gives at most eight; nonsense gives the sentence), `a_chosen_language_stays_in_view_whatever_is_typed`, `the_draft_outlives_the_window` (`page` after `Go` and back is the same), `after_the_set_up_a_new_question_comes_first` (`Keep::unasked`: the step begins on its page).
- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the set-up asks what to keep`.

### Task 12: The last check and "Finish"

**Files:** Create `crates/app-model/src/set_up/last.rs`.

**Interfaces:** Consumes `stops_the_first_disc`. Produces the step's parts.

- [ ] **Step 1: Write the failing tests:** `the_last_check_runs_when_the_step_opens` (`run_selftest` with no names, once; "Check again" runs it again), `its_six_lines` (a table of overviews and the lines' sentences, the eight sets of channels among them), `all_of_it_works_only_when_all_of_it_does` (no key yet, little room, an address that does not answer: the other sentence), `finish_only_when_nothing_is_in_the_way` (each point of SU-R19: `GoTo` gives "Go to {step}", which leads there; `Here` gives "Check again", never "Go to Last check"), `parts_of_lazymkv_show_only_when_one_is_missing`, `finish_saves_and_leads_to_the_status_page` (`settings_set {"setup_done": true}`, then `ShowPage(Status)`; a refusal stays on the step with its reason), `after_the_set_up_there_is_no_finish` (`setup_done`: the button leads to the status page and saves nothing).
- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the set-up's last check`.

### Task 13: The ways that lead there

**Files:** Modify `crates/app-model/src/{pages,session,shell,asks,icon}.rs`, `src/status/{mod,cards,waiting}.rs`, `src/words.rs`, `docs/phase5/app-status-words.md`.

**Interfaces:** Produces:

```rust
pub enum Page { Status, SetUp, Help }                          // ALL has 3
session::Event::SetUp(set_up::Did)
session::Command::{SetUp(set_up::Wants), ShowPage(Page), OpenByItself}      // `at_pipe` passes SetUp on to Wants::at_pipe
status::Press::ShowStep(Step)                                  // in place of AnswerKeep
impl Session { pub fn set_up(&self) -> Option<SetUpPage> }     // None without a connection (SU-R10); it knows whether a
                                                               // job is in AwaitingMakeMkv
shell::Event::SetUpIsOpen
```

- [ ] **Step 1: Write the failing tests:** `the_window_opens_by_itself_once` (a quiet start and a first snapshot with an open set-up: `OpenByItself` once; closed by the user: not again; `setup_done`: never), `a_disc_that_waits_for_answers_leads_to_the_step`, `a_failed_check_leads_to_its_step` (and still has "Check again"), `a_wrong_setting_leads_to_its_step` (a setting without a step: no button), `the_card_names_the_next_step`, `the_way_leads_there_and_back` (`ShowStep` opens the page at that step from every other page; "Back to Status" gives `ShowPage(Status)`; after a press on the bar the button is gone), `the_icon_on_a_fresh_pc` (the tooltip is "Cannot work: open to see why" and not "Needs you: A setting"), `the_set_up_asks_for_what_was_not_checked` (shown for the first time on a connection: one `run_selftest` with `not_checked`; shown again: none; a new connection: once more), `an_answer_reaches_the_one_who_asked` (`Asks` and `SetUp` share `Ids`), `a_loss_reaches_the_set_up` (Review Focus 3), `the_icons_place_is_said_once_after_finish`.
- [ ] **Step 2: Run, fail. Step 3: Implement.** `session.rs` only passes on; what follows from a press is in `set_up`. `keep ask` in a console goes away in the app and stays in `lazymkvctl`. **Step 4: Run, pass. Step 5: Commit** `feat: the status page leads to the set-up`.

### Task 14: The new parts of the window

**Files:** Create `crates/ui/src/parts/{field,answers,switch,step_list}.rs`. Modify `src/parts/mod.rs`, `src/page.rs:98-103`. Test: `crates/ui/tests/parts.rs`.

**Interfaces:** Consumes `gpui_kit::base::input::{Input, InputState, InputEvent, InputAccessibility}`, `RadioGroup`, `Radio`, `Checkbox`, `Switch`. Produces, all with plain values:

```rust
pub fn field(state: &Entity<InputState>, label: &str, about: Option<&str>, lines: Vec<AnyElement>, beside: Vec<AnyElement>,
    skin: &Skin) -> Stateful<Div>;                               // lines: a problem at the field; beside: its buttons
pub fn new_field(label: &str, hidden: bool, window: &mut Window, cx: &mut App) -> Entity<InputState>;
pub fn answers(id: impl Into<ElementId>, question: &str, several: bool, answers: &[Shown], skin: &Skin,
    on_choose: impl Fn(&str, bool, &mut Window, &mut App) + 'static) -> Stateful<Div>;
pub struct Shown { pub value: SharedString, pub head: SharedString, pub below: Option<SharedString>, pub mark: Option<SharedString>,
    pub chosen: bool }
pub fn switch(id: impl Into<ElementId>, name: &str, about: &str, on: bool, skin: &Skin, on_turn: …) -> Stateful<Div>;
pub fn step_list(name: &str, steps: &[ListedStep], skin: &Skin, on_go: …) -> Stateful<Div>;
pub struct ListedStep { pub name: SharedString, pub under: SharedString, pub now: bool, pub done: bool, pub can_go: bool }
```

- [ ] **Step 1: Write the failing tests** (CI, Windows): `a_field_has_a_role_and_a_name` (a text field; a hidden one is a password field and gives no value), `typing_does_not_scroll_the_page` (Review Focus 4: space, the arrows, Home, End, Page Up and Page Down in a field that has the focus; the same keys scroll once it has not), `nothing_is_chosen_until_somebody_chooses` (Tab reaches the group and chooses nothing; the arrows and Space choose), `the_chosen_answer_pressed_again_is_told` (the callback runs once more), `two_lists_on_one_page_are_two_named_groups`, `several_answers_are_check_boxes`, `a_step_that_cannot_be_opened_is_no_button`, `long_names_wrap`, `a_switch_says_on_and_off`, `each_part_keeps_the_rules` (44 px, the ring inside its room, a look under the mouse and while pressed, a contrast theme, 320 px and 200%).
- [ ] **Step 2: Push, see them fail in CI. Step 3: Implement.** The kit's bare field has neither role nor name: set both. In a radio group the arrows also choose; the first arrow press in a group without a choice chooses the first answer, and that is what Windows does too. The page's key observer returns at once while a field has the focus. **Step 4: They pass in CI. Step 5: Commit** `feat: a field, answers, a switch and a list of steps`.

### Task 15: The page in the window

**Files:** Create `crates/ui/src/set_up.rs`, `crates/ui/assets/tmdb.svg`, `crates/ui/tests/set_up.rs`. Modify `src/{lib,page,app,threads,demo}.rs`, `crates/app-model/src/layout.rs`, `.github/workflows/app.yml` if its pictures name the states.

**Interfaces:** Consumes Tasks 3, 4, 7 to 14. `page.rs` gets one line for the page in `main()`, one for its focus, and the bar's third name.

- [ ] **Step 1: The logo's file** comes from TMDb's page for logos (the owner's answer 5). It is smaller than lazymkv's name, and in a contrast theme it stands on white.
- [ ] **Step 2: Write the failing tests:** `every_step_fits_at_every_size` (all samples at 1280, 960, 640 and 320 px and at 200%: nothing overlaps, nothing is cut off, no sideways scrolling; the list stands above the sign below 980 px), `the_whole_set_up_by_keyboard_alone` (a stand-in for the engine answers as in the samples; from the first Tab to "Finish" with Tab, Shift+Tab, Enter, Space, arrows and typing only), `the_focus_goes_to_the_new_steps_title`, `the_focus_stays_when_an_answer_comes` (after "Check"), `next_leads_to_the_problem` (after "Next" the field with the problem has it), `what_is_said_is_told_once` (a new step, a check, an answer), `the_text_of_a_field_outlives_a_step_and_a_lost_engine` (Review Focus 3: typed, the connection goes and comes back, the text is there), `a_hidden_text_goes_when_it_is_stored`, `help_names_tmdb_too` (the sentence and the logo, 9.5), `the_bar_has_room_for_three_pages` (`PAGES_IN_BAR` grows as far as the letters need, at most 960, SH-E44), `a_screen_reader_gets_every_part` (role and name of each).
- [ ] **Step 3: Push, see them fail. Step 4: Implement.** `Wants` goes to: the pipe (`Send`, `SendValue`); a thread each (`HandOver`, `NameDrive`, `OpenMakeMkv`, `OpenPage`); `cx.prompt_for_paths` with "Use this folder" (`PickFolder`); the clipboard; the icon (`TestWindows`); the fields (`Fill`, `Empty`, `Focus`). Each thread answers in every case. The helper is `lazymkvctl.exe` beside the app's own program.
- [ ] **Step 5: They pass. Step 6: Look at the pictures** of all samples that CI keeps, beside `setup-1` to `setup-6`. **Step 7: Commit** `feat: the guided set-up`.

### Task 16: 4b's end

- [ ] **Step 1:** Notes: `docs/phase5/app-set-up.md`. The design's parts 9.3, 17 (TC-30) and 19, `app-engine.md`, `app-status.md` and `ACCESSIBILITY.md` follow what was built. The README says how the set-up begins. The installer's sentence (SU-R26).
- [ ] **Step 2:** One reviewer over the whole branch (Opus) with this plan, the design's part 9 and Review Focus; a second one for the way of a secret from the field to Windows' store.
- [ ] **Step 3:** `docs/phase5/app-set-up-words.md` goes to the owner, as one list, with the pictures.
- [ ] **Step 4:** The owner gives the word to merge.

### Task 17: The first real set-up, asked for by name

On the spare PC as if lazymkv had never been there, after 4b is merged and the installer exists; if the installer is late, with the release package. With Administrator protection off, and again with it on. About 45 minutes.

- [ ] The window opens by itself. The six steps, from start to end, by the owner, with nobody helping. Every stop and every question is written down.
- [ ] A key for TMDb is stored and is still there after a restart. A share asks for a login, a wrong password is refused, the right one stays after a restart.
- [ ] Windows' folder dialog shows the network, and what it gives for a network drive.
- [ ] MakeMKV's window opens in front, takes a key, and "Check again" sees it. With Administrator protection on too, and there also with the trial in place of a key.
- [ ] TMDb's form, seen by the owner with their own account: the names of its fields. Then `docs/help/tmdb-key.md` and step 3 are corrected.
- [ ] Narrator reads the set-up from start to end; text at 200%; a contrast theme (13.3).
- [ ] The first disc starts after "Finish" and not before.

## What overlaps with other open work

| Work | Where it meets this plan | What was agreed or decided |
|---|---|---|
| krcm0209/lazymkv#157, the status page's second half | `robot/lines.rs`, `status/waiting.rs`, `session.rs`, `shell.rs`, `icon.rs`, `page.rs`, `app.rs` | It is merged first. SU-R24 |
| The review page (krcm0209/lazymkv#162, then its page) | `crates/ui`; its design (5.2, 5.3, 10) needs a field, answers and a list of steps too, and a way to the folders' step | Agreed with its session on 2026-12-30: this plan builds the parts of Task 14 so that they fit both; `page.rs` gets one line for each page; `Press::ShowStep(Step::Folders)` is its way here, and SU-R29 its way back; "Answer" on a waiting disc stays its part |
| Administrator protection (krcm0209/lazymkv#163 and its second half) | the list in `robot/lines.rs` (SU-R3); `selftest.rs`; `real_user_sid`; its Task 4 reads a stored password back | It says itself that the helper (9.9) is ours. Once its read-back is in `CredentialStore::set`, ours in `store-secret` goes |
| FFmpeg in place of mkvmerge (krcm0209/lazymkv#156) | the row `mkvmerge` | The set-up asks for "a part of lazymkv" by group, not by name, so a row that goes changes one list |
| The installer, part 5 | the window after Setup | SU-R20 and SU-R26 |
| The keep choices | `core::keep` | Only Task 2's move; no text and no rule changes |

## What this plan leaves to others

- The settings pages of 5b. They use the same parts and the same way of a value.
- The other texts of Help, and the checks of 13.3 for the whole app (the app's pull request 6). Help gets only TMDb's sentence and logo here.
- A check that TheDiscDB answers (PU-6).
- The test with a stranger (13.5). It needs this, the review page and the installer.
