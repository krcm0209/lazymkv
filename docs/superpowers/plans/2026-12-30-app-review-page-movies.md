# The Review Page for a Movie — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Status:** written on 2026-12-30 against main `7c2b8125`; checked once by a fresh reader, whose 25 points are worked in; approved by the owner on 2026-12-30 (all four points as recommended, built by subagents).

**Goal:** When lazymkv is not sure about a movie, the user answers its questions on a page of the app, with a look at the videos, and puts the movie in the library from there.

**Architecture:** The questions, the answers and most sentences are in `core` already (`review_flow`, `review_words`). `crates/app-model` gets a folder `review/`: one machine that holds the conversations and takes presses and the engine's answers, and one plain value for the page. Every question has the same shape there, a few named groups of answers. So `crates/ui` needs one drawing for all questions and one for the last page.

**Tech Stack:** Rust 1.100.1, GPUI Kit `=1.1.0`, the crates of today's two lock files. No new crate, no new feature of `windows-sys`.

**Spec:** `docs/superpowers/specs/2026-12-29-app-review-page-design.md` ("the design"), parts 5, 6.1, 6.3 to 6.9, 7, 8.1, 8.2, 10, 11, with its pictures; its part 12, item 2, is this pull request. What the groundwork left for it: `docs/phase5/review-answers.md`, "What the page's own pull requests have to know". The sentences: `docs/phase5/review-words.md`.

## What the owner is asked

The plan goes ahead on the recommended answers. Approving the plan is a yes to 1 to 4.

1. **Two pull requests in place of one.** The first half (Tasks 2 to 10) is what lies under the page: nobody sees a change. The second half (Tasks 11 to 15) is the page in the window, with Play.
   - **Recommended: yes.** The first half needs neither the set-up's page nor the trial of Play, so it can go on now. The second half shares parts with it.
   - *The other answer:* one pull request, twice as long to review.
2. **How the page asks a second time.** Before it deletes a copy or replaces a file, the page asks once more. The design says "a dialog".
   - **Recommended: the question takes the page's own place,** with its two buttons and "Keep it" chosen for the keyboard. It has room for all it says in a small window and at large text, and nothing lies over anything.
   - *The other answer:* Windows' own box, as on the status page. Its buttons can only say "Yes" and "No".
3. **Small differences from the approved design.** Each is here because the app could not say or know it otherwise.
   - *A click on a Windows message* opens the questions if that disc has an open one at that moment, whatever the message said. Else it opens the status page, as today.
   - *"Left out" on the last page* gives numbers only: "1 sound track and 4 subtitle tracks". The picture also groups them by language.
   - *The thanks* stays on the status page as a line, with the button for the next disc, until you press something or leave. The design only has it read out. "This disc was answered already." and "lazymkv found the answer itself." stand there too, as one sentence: "{title} needs no answer any more." The app can't tell which of the two happened.
   - *Where lazymkv has not judged a video's tracks yet* (you picked another movie, or keep a video it wanted to leave out), the last page can't list them. It says: "lazymkv chooses the sound and the subtitles by itself, and asks if it is not sure."
   - *If you leave out the sound track that played first and choose no other,* the last page says "lazymkv chooses which sound track plays first." The design wants the track named there.
   - *Under Play* stands "Did the video not open? The file is here:" in place of "Nothing opened?", since Windows may open something else.
4. **GitHub.** One draft pull request for each half, and pushes to its branch as the tasks need CI.

Three things are asked again by name when it is time, and this approval is no yes to them:

- **The trial of the Play button on the mini PC** (Task 1), before the page in the window is built. It takes about ten minutes of yours. If a player can't open the files, you hear it first. The page then has no Play button, only the path and "Show it in its folder", as you decided in RV-1.
- **One real disc on the mini PC,** answered by you on the page, with Narrator (Task 16).
- **Each merge.** You read the new sentences as one list before it (TO-6).

## Global Constraints

- The app never decides about a disc. What can be asked, what an answer does and what is sent is `core::review_flow`'s; what is said about it is `core::review_words`'. The app adds only what "The words" below lists.
- Nothing is sent before the last page, but for a copy that is deleted after the second question. Answers live in the app's memory only, until the app ends (RC-5).
- What may be bad is never chosen already (RC-4), and Next never takes it: it says what is missing. Nothing is deleted or replaced without a second question.
- A path that is opened comes only from the engine's document, is a whole one, and ends in `.mkv` or `.m2ts`. The player gets the user's ordinary rights. No path is shown that the app would have to guess (RC-9).
- The window's thread never waits. What can take time has a thread of its own and always gives an answer (`threads::Answer::unless`).
- `v` stays 1. The engine's program is not changed; it gets one test (Task 9).
- The word is "movie". Every sentence of the app stands in `crates/app-model/src/words.rs` or `words/review.rs`, letter for letter as below.
- No title, path, job ID, subtitle line or search text goes into the app's log. Tests, samples and pictures use made-up movies.
- For every control (WCAG 2.2 AA; the app's design, 5.2): a role and a name, a look under the mouse and one while pressed, a face of at least 44 px, the cream ring (3 px wide, 3 px away), nothing by color alone, nothing cut off from 1280 down to 320 px and at 200% text, and in a contrast theme only Windows' own colors. No time limit.
- Every Win32 call sits in `platform::win`, each `unsafe` with a `// SAFETY:` line. Lines at most 120 columns, doc comments as each crate has them.
- Tests first: each is seen to fail for the stated cause before the code is written. Mac commands start with `CARGO`, always typed in full: `env CI=1 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 RUSTUP_AUTO_INSTALL=0 PATH="$HOME/.cargo/bin:$PATH" LAZYMKV_OCRS_MODELS="$HOME/.cargo/lazymkv-ocrs-models" cargo`, and end with `--locked --offline`.
- Windows' half of `platform` is type-checked on the Mac with `CARGO check -p lazymkv-platform --tests --features fakes --target x86_64-pc-windows-msvc --locked --offline` and runs in CI only. `ctl`, `engine`, `fake-tools` and `ui` are built only in CI.
- As few builds on the Mac as possible: only the crate a task changes, never `--workspace`, no target folder shared with another worktree, none below 15 GB of free disk. A reviewer builds nothing. The target folder is deleted after the merge.
- `scope.sh` is never run with `prune` or `only` on the Mac: they delete files.
- A push cancels the CI run before it, so `ci.yml` finishes on Windows before the next push. A macOS job that GitHub cancels for want of a runner is not run again; one that ran and failed is a failure.
- Commits: signed, the owner's identity, no agent lines, none in the pull requests' texts. `CHANGELOG.md` is not touched.
- Subagents get a model by name: Sonnet for Tasks 3 and 4, Opus for the others and for every review.

## Review Focus

1. **The page stays open over night.** Hundreds of messages come through the pipe meanwhile. The connection holds, the answers are still there, and "Put it in my library" works in the morning. (Task 9)
2. **The disc changes while somebody types a name.** The page does not move under their hands. The new questions come at the next press, and no answer that still fits is lost. (Task 8)
3. **The search is pressed twice, or a slow answer comes after a newer one.** Only the newest answer fills the list, and what was picked stays picked. (Task 8)
4. **A file's path has a comma, a space, an accent or an "&", or the file is gone.** Play hands Windows exactly that path or nothing, and the line under it helps whoever sees no video. (Tasks 1, 3)
5. **A disc with thirty tracks, or a track whose lines are Arabic or Japanese.** Everything can be reached by keyboard, nothing is cut off, and the page answers at once. (Tasks 6, 12)

## This plan's rulings (RP-R1 to RP-R25)

Rulings made while building are RP-E1 onwards, in the ledger and the notes.

**The conversation**

- **RP-R1. One machine holds all conversations of the app's life,** by job, and one of them is shown. "Answer later", another page and a closed window all just hide it. It goes when its answers were taken, its copy was deleted, the job is finished, or a show went to the text window (RP-R9). Only that the app has answered a disc is remembered, for "One more question about …" when that disc asks again.
- **RP-R2. One gate stands before every way forward:** Next, a later line of the list, "Look it over", and the button that sends. It stops at the first of these that applies:
  1. *What was typed.* "Another version" that was pressed counts as chosen even while its name is empty: it is taken, or refused at its video. No proposal takes its place.
  2. *On Next only:* each field of this question that nobody answered is accepted (`accept`), but a `must_choose` field with choices gets `review_words::missing`'s sentence at its group. A field without choices is passed over.
  3. *What is missing or refused of this question,* at its group. What is missing of another question holds nobody here.
  4. *The second question:* if `deletes()`, about deleting; else for each `confirm` answer that has no yes yet. A yes belongs to that answer: another answer, or a new document that drops it, takes it away.
  5. *Another document,* if `wants()` one.

  Then Next opens the first question after this one that has no answer, else the first one before it, else the last page. The button that sends goes through the whole gate again and then through `missing()`.
- **RP-R3. After a new document the page stays at a question that says something new,** which is `Renewed.new`. That is how "It may be one of two discs" and "Delete this copy and remember …" are read before the page goes on. Without that it goes on.
- **RP-R4. The document is asked for again when the job's line of the status differs** from the one it was made with (state, reasons, title, `answered`), and after every new connection. While a field of the open question has a text that was not taken yet, this waits for the next press. The page never asks again and again by itself. While its own answers or its own deletion are on their way, the job's line changes nothing (RP-R5).
- **RP-R5. Who ended the hold.** The engine tells of the job before it answers the request. So while the page's own answers or deletion are on their way, only the reply decides: thanks, or "The copy of … is deleted." If the connection was lost meanwhile, the first line of the job decides: answered or no longer held means that they were taken; `Discarded` or gone means that the copy is deleted; still held without `answered` means that they were not, and the page is as before. Without a request of its own, `Discarded` gives "The copy of … is deleted.", and `answered`, the code `answered_already` or any other end of the hold gives "{title} needs no answer any more."
- **RP-R6. After the refusal `busy` the page asks once more after 3 seconds,** at the session's tick, which comes every second while the window is open. After that it says "lazymkv is busy at the moment." with "Try again".
- **RP-R7. Any refusal of the answers that is `out_of_date`** brings a new document, the sentence "Something changed on this disc. …", and the first new question, else the last page. `core`'s own sentence for that code is changed to begin the same way. Every other refusal is shown by `review_words::refusal` at its place, and by the engine's own text only for a code without a sentence.
- **RP-R8. After a copy of the whole disc the page accepts the movie itself** in the answers it sends (`accept("identity")`, RF-R16), on a copy of the `Flow`, so the list does not change under the button.
- **RP-R9. A show still goes to the text window.** The page asks for the document; if it is a show's, or if a show was picked and the document has no answer "Delete this copy and remember the show", it opens `lazymkvctl review` as today, forgets the conversation, and goes back to the status. So the next "Answer" starts anew, and another movie can be picked. No release lies between this and pull request 3.

**The page**

- **RP-R10. One value, `ReviewPage`,** `PartialEq`, as `Status` is. A question is a list of groups. A group is a movie list, a folder list, a video, a track, a file in the way, or the damaged copy: a name, what is known about it, its answers, sometimes a text field, a Play line and a problem.
- **RP-R11. Tracks are "First track" to "Tenth track", then "Track 11",** as in the design's picture, in the order of the question. "In your player this is sound track 2." stands only where the document has `place`, so the two numbers can't be mixed up.
- **RP-R12. What becomes of the tracks with the answers so far is `core`'s to say** (`review_words::filed`), beside the sentences for a track that it has already. It gives nothing for a video whose tracks were not judged: `tracks` is then empty, which does not mean that it has none. The page would otherwise repeat rules of `core`, such as which commentary stays.
- **RP-R13. If the track that played first is left out and none was chosen in its place,** the last page says "lazymkv chooses which sound track plays first."
- **RP-R14. The focus goes to the sign for a new question, the last page and the second question's end;** to "Keep it" or "Go back" for the second question; to the group with the first problem after Next. Otherwise it stays.
- **RP-R15. The page scrolls to its top with a new question.** The list at the left stands above the question below 980 px, as in the set-up.
- **RP-R16. "Back" goes to the question before in the list,** answered or not; the answers stay. The first question has "Delete this copy" there (5.2), and the last page has both.
- **RP-R17. What happened to the disc is one line at the top of the status page** (`Status.banner`): the thanks, the deletion, or that it needs no answer any more. It goes at the next press on that page, or when another page opens. The window tells the session each time another page is shown (`on_page`); without that nobody would know.
- **RP-R18. Search:** the engine takes a name, and the page turns an address on themoviedb.org into an answer by itself, `https://www.themoviedb.org/movie/900001-…` or `/tv/…`. Such an answer has no name in the list before the document comes back, so the page says "the movie with this address". A search result stays in the list until the next search; the one that is picked always stays in it.
- **RP-R19. "Look it up"** opens `https://www.themoviedb.org/movie/900001`, which `link_allowed` takes.

**Play**

- **RP-R20. `explorer.exe` opens the file, as it opens a link:** started with the user's ordinary rights and the front passed on. The whole command line is `"<explorer>" "<path>"`, and `"<explorer>" /select,"<path>"` for "Show it in its folder". The second can't be made from a list of arguments, since the quotation marks begin after the comma; so it is written by a function of its own. Task 1 tries both, letter by letter. *Cost if wrong:* a small helper with ordinary rights takes explorer's place.
- **RP-R21. A video that is not on a finished copy has no Play,** as the document says it (`staged_path` empty); neither has a DVD that was copied whole. Whether the file is still there is not looked at first: the app's rights differ from the player's.

**Order and files**

- **RP-R22. The shared parts of the window** (a field, answers, a list of steps) are built by Task 14 of the set-up's plan. If they are not on main when Task 11 begins, Task 11 builds them with the signatures and tests written there, and the set-up takes them over. Its session is told before.
- **RP-R23. The button to the set-up's folder step** ("Choose a folder for movies") exists once the set-up's page is on main. The later of the two pull requests adds the line that leads there.
- **RP-R24. The app's made-up documents are files that a test of `core` writes,** from the sheets of `review_words/page.rs`, which have the design's movies and are written as the engine writes them. They have what only the engine fills in: the stamp, a track's place, the file that is there, the second name, the day. A test holds files and sheets together, and one checks that no sample has a field that no real document has.
- **RP-R25. A disc is called what the status page calls it** (`status::disc_of`) until the document or an answer names a movie: "The disc "PAPER LIGHTHOUSE"", or "The disc in drive E".

## The words

New sentences, all mine unless marked D (the design or its pictures). `{…}` is filled in. What `review_words` has is not repeated here.

**Around the question**

| Where | Text |
|---|---|
| above the list | Back to the status (D) |
| the list's name | The questions |
| in the list: identity / folder / versions / the short movie / sound / subtitles / file / damage / end | Which movie? (D) / Which folder? / Which version? (D) / The whole movie? / Sound / Subtitles (D) / A file in the way / A damaged copy / Look it over (D) |
| the same for one of several videos | Sound, video 2 / Subtitles, video 2 / A file in the way, video 2 |
| under it | Answered / Now / Next (D); at the end: Then lazymkv goes on (D) |
| sign, small line | {movie, else what the status page calls the disc} · question {n} of {all} (D) |
| the sign, for a screen reader | Question {n} of {all}. {question} (D) |
| at a proposal | lazymkv's guess (D) |
| the line of the answer | Your answer: {answer} (D); nothing chosen: Your answer: nothing is chosen yet. |
| buttons | Next / Back / Answer later / Delete this copy (D) |
| a field without a choice | what `review_words::missing` says, such as: Choose one of the answers. |
| while it waits | One moment (D) |
| after a change | Something changed on this disc. 1 question is new. (D) / … {n} questions are new. / Something changed on this disc. Your answers still fit. |
| too many requests | lazymkv is busy at the moment. — button: Try again |
| no connection | {the status page's title and line for it} Your answers are kept. |
| the document can't be read | This disc has a question that this app does not know. Restart lazymkv. |

**"Your answer"**

| Question | Text |
|---|---|
| movie | this is the movie {title} from {year}. (D) / this is the movie {title}. / this is the movie with this address. / … the show … |
| copied as the other kind | go on with what was copied. / this copy is deleted. |
| folder | it goes in "{folder}". / it goes in a new folder. / lazymkv looks for the folder again. |
| versions | {video 1} is the movie, {video 2} is the {name}, {video 3} is left out. More than three left out: {n} videos are left out. / {n} videos are extras. |
| the short movie | this is the whole movie. / it is another movie. |
| tracks, up to three | the first track is kept, the second is left out. (D) |
| tracks, more | {n} tracks are kept, {n} are left out. and, where one was chosen: The {second} plays first. |
| file | both files are kept. / the new file takes the place of the old one. / the old file stays. |
| damage | the copy is used as it is. / this copy is deleted. |

**The movie, the versions, the tracks**

| Where | Text |
|---|---|
| beside a movie | Look it up (D); for a screen reader: Look up {title}, {year}, in your browser |
| search: heading, field, button | Not in the list? Search by name (D) / A name, or an address on themoviedb.org (D) / Search (D) |
| search: nothing typed / nothing found / TMDb silent | `core`'s sentence / TMDb found nothing for "{text}". / `core`'s sentence |
| search: a wrong address | This is not the address of a movie or a show on themoviedb.org. |
| under the list | lazymkv takes names from TMDb. If it is not there, answer later. Anyone can add it on themoviedb.org. (D) |
| under the folders | lazymkv remembers this for the movie. (D) |
| a video | Video 1, 2 h 12 min; 24 chapters. It fits the movie's length. / It is 14 min longer than the movie. / It is 14 min shorter than the movie. |
| the version's name | Name of this version; usual names: Extended Cut, Director's Cut, Theatrical Cut (D) |
| a video without choices | This video is not in the copy. / lazymkv did not copy this video. |
| tracks | First track … Tenth track / Track 11; for a screen reader: Sound track 2, English / Subtitle track 2, English |
| the folded ones | The other {n} sound tracks (D) / The other sound track / The other {n} subtitle tracks / The other subtitle track |
| lines of subtitles | These lines are from the same moments of the movie. / lazymkv could not read these subtitles. |
| the file that is there | {name} / {size}, from {date} |

**Play**

| Where | Text |
|---|---|
| the button | Play video 1 (D); with one video: Play the movie |
| after the first press | Did the video not open? The file is here: {path} — buttons: Copy / Show it in its folder (D); after Copy: Copied |
| at a track | In your player this is sound track 2. / … subtitle track 2. (D) |
| a DVD copied whole | The videos of a DVD can be played once lazymkv has taken them from the copy. (D) |
| Windows starts nothing | lazymkv could not open the file. |

**The second question**

| Where | Text |
|---|---|
| delete | Delete the copy of {title}? This frees {size}. To have the movie, you need to put the disc in again and copy it once more. (D) If a file of the movie is in the library already: The movie in your library stays. (the status page's) With a show to remember: To have the episodes, … (the status page's) — buttons: Delete / Keep it (D) |
| files moved aside | {n} older files that lazymkv moved aside stay until {day}. (D) / 1 older file that lazymkv moved aside stays until {day}. Kept for 0 days: the status page's "… stay for now." |
| with a movie or show to remember | lazymkv remembers that this disc is the movie {title}. / … the show {title}. (D) |
| replace | Replace the file that is there? The old file is moved aside and kept until {day}, then deleted. — buttons: Replace it / Go back (D) |

**Look it over**

| Where | Text |
|---|---|
| under the sign | This goes to your library. Nothing is sent before you press the button. (D) |
| rows | Movie / Folder / Version / Sound / Subtitles / Left out (D) / File |
| the version | The movie. (D) / The {name}. / A video of {length} is left out. / {n} videos are left out. |
| a folder that is not known | In your folder for movies. |
| left out | {n} sound tracks and {n} subtitle tracks. (each also in the singular, or alone) |
| the file | The file that is there is replaced. / Both files are kept: {name}. |
| the tracks were not judged yet | lazymkv chooses the sound and the subtitles by itself, and asks if it is not sure. |
| the first track was left out | lazymkv chooses which sound track plays first. |
| at a line | Change (D); for a screen reader: Change the {folder} |
| the memory | lazymkv remembers your answers for this disc. (D) |
| buttons | Put it in my library / Go on (D) |
| a whole copy | lazymkv takes these videos from the copy now. It may ask about their sound or subtitles after that. (D) |
| something is missing | Before that: {what `review_words::missing` says} — button: Go to the question |

**On the status page**

| When | Text |
|---|---|
| answers taken | Thank you. lazymkv goes on with {title}. (D) |
| the copy is deleted | The copy of {title} is deleted. |
| answered elsewhere, or solved | {title} needs no answer any more. |
| another disc waits | button: Answer the next one: {title} (D) |
| on the review page, when a disc that was answered in this app asks again | One more question about {title}. (D) |

*Changed 2026-12-31, after the review of the first half:* [the app's words](../../phase5/app-review-words.md) has every sentence as it is now, and takes the place of these tables. A question about one of several videos names the video in the sign's small line and for a screen reader, and so does the small line of each part of "Look it over". After "It is another movie." the question about the movie says why it is asked. Where the list of movies is empty, the search is called "Search by name", and what is missing is "Search for the movie or show." A simpler copy of a track that was left out has a sentence of its own. "Look it over" has a line "Copy" for a copy that may be damaged. On a disc with one video, the sentence about videos that can't be played yet speaks of one. The sentence about the same moments ends with "where a track has lines there". "Theatrical Cut" is offered only while no other video is chosen as the movie. "Before that:" does not stand before the sentence about a missing folder for movies. `review_words` no longer says "Choose one of the answers." for a damaged copy and for a movie that is too short. [The notes](../../phase5/app-review.md) have the reasons (RP-E38 to RP-E46), and the sentences that were changed while the half was built.

## Files

**The first half**

| File | What it is for |
|---|---|
| `crates/core/src/review_flow.rs`, `review_flow/{request,renew}.rs` | the two points that wait for the page (RF-E42) |
| `crates/core/src/review_words/filed.rs` (new) | what a kept video gets with the answers so far |
| `crates/core/src/review_words/{page,samples}.rs` (the second new; tests only) | writes and holds the app's made-up documents |
| `crates/platform/src/videos.rs` (new), `src/cmdline.rs` | which path may be opened, and explorer's command line |
| `crates/app-model/src/incoming.rs` | an engine's refusal keeps its code and its place |
| `crates/app-model/src/review/mod.rs` (new) | the page as a value |
| `…/review/{movie,folder,versions,tracks,file,last}.rs` (new) | one file for each kind of question (`tracks` for sound and subtitles, `file` for the file in the way and the damage), and the last page |
| `…/review/talk.rs` (new) | the machine: `Reviews` |
| `…/review/samples/*.json`, `…/review/samples.rs` (new) | the made-up documents, and a page for each state |
| `…/words/review.rs`, `docs/phase5/app-review-words.md` (new) | the words above and the owner's list |
| `…/{session,pages,focus,status/mod}.rs` | the page's events and commands; the banner and its place |
| `.github/scripts/scope.sh`, `.gitattributes` | the new list stays in the tests' tree; the samples keep their line ends |
| `docs/phase5/app-review.md` (new) | the notes |

**The second half**

| File | What it is for |
|---|---|
| `crates/ui/src/parts/{field,answers,step_list}.rs` | only if the set-up has not built them yet (RP-R22) |
| `crates/ui/src/parts/{group,play_line,blocks}.rs` (new) | a group of answers, folded or open; the Play line; the last page's blocks |
| `crates/ui/src/review.rs` (new) | draws the page |
| `crates/platform/src/win/{videos,user_start}.rs` (the first new) | opens a video, shows it in its folder |
| `crates/ui/src/{page,app,threads,demo}.rs`, `parts/card.rs` | the page in the window, the commands, the banner |
| `crates/ui/tests/review.rs` (new), `tests/pictures.rs` | the page at every size, by keyboard; its pictures |

## Order and overlaps

- Task 1 is asked by name as soon as the plan is approved. The first half does not wait for it; the second half does. Without Play, `PlayLine` loses its button and shows the path from the start.
- The first half meets krcm0209/lazymkv#165 (the set-up's groundwork) in no file but `docs/`. The set-up's second half changes `incoming.rs`, `session.rs`, `pages.rs` and `scope.sh` too, by lines beside ours. Whoever comes second takes the other in. `Command::ShowPage(Page)` is in both plans with one signature. The set-up needs to hear of a page that is shown too (its SU-R29), and takes our `Event::PageShown(Page)` if it comes second.
- krcm0209/lazymkv#163 (Administrator protection) changes how a program is started with ordinary rights. `win::videos` goes through the same function as `win::links`, so it follows. Whoever comes second in `win/user_start.rs` takes the other in.
- The second half starts when the first one is merged. It can go before or after the set-up's page.

---

### Task 1: Can a player open the files? (asked for by name)

**Files:** none in the repository but the results in the notes. The script stays in the plan's ledger folder.

A one-off task on the mini PC, at the desktop, with ordinary rights, as the listing of the share was made. It writes nothing on the share and does not run while a disc is copied (the engine is asked, never the drive). Its log is fetched before its folder is deleted.

- [ ] **Step 1: Write the script and have it read by a fresh reviewer.** It takes one file's path from the owner's screen, never from the repository. It prepares a local folder named `a, b & é` with a 30-second `.mkv` and `.m2ts`, made with the installed FFmpeg by `-c copy` from that file. It starts Explorer with exactly the two command lines of RP-R20.
- [ ] **Step 2: Ask the owner by name,** with what they will see and how long it takes.
- [ ] **Step 3: Run the starts,** and ask the owner after each for one word: what opened, and whether there is picture and sound.

| Start | What it answers |
|---|---|
| the 4K file on the share, by the name lazymkv uses | the usual case |
| the same file by the server's number (its IP address), for which Windows has no login | what happens where only lazymkv has the login: a sign-in box, an error, or nothing |
| the local `.mkv` with the comma, the "&" and the accent | the first command line |
| the local `.m2ts` | which program opens a file of a whole copy |
| a path in that folder where nothing is | what a user sees when the file is gone |
| `/select,` with the local and the shared file | "Show it in its folder" |

- [ ] **Step 4: Write down** which program opened each, whether its subtitles and sound tracks can be switched, and what a missing login shows. No title, path or address goes into the notes. The owner hears the result in three sentences. If the files can't be opened, the page has no Play button and shows the path from the start.

# The first half: under the page

### Task 2: `core` learns the last things, and writes the app's samples

**Files:** Modify `crates/core/src/review_flow.rs` (`forget_what_was_of_another`, `answer`, `take_back`), `review_flow/request.rs` (`choices_missing`, `remembers`), `review_flow/renew.rs`, `review_words.rs` (`day` becomes `pub`), `review_words/{choices,problems,page}.rs`, `docs/phase5/review-words.md`, `.gitattributes` (`crates/app-model/src/review/samples/*.json text eol=lf`). Create `review_words/filed.rs`, `review_words/samples.rs` (tests only), `crates/app-model/src/review/samples/*.json`. Test: `review_flow/tests.rs`, `review_words/tests.rs`.

**Interfaces:** Produces:

```rust
/// What one kept video gets with the answers so far, for "Look it over" (RP-R12).
pub struct Filed { pub sound: Vec<FiledTrack>, pub subtitles: Vec<FiledTrack>, pub left_out_sound: usize, pub left_out_subtitles: usize }
pub struct FiledTrack { pub name: String, pub plays_first: bool, pub what: Option<String> }   // "It is kept as a commentary."; None for the movie's own
/// None where no track was judged for these answers: a whole copy, another movie than the job's, an empty `tracks`.
pub fn filed(flow: &Flow, title: &str) -> Option<Filed>;
pub fn found(movie: &IdentityCandidate) -> ChoiceText;         // a movie or show in words, also one that a search found
pub fn day(unix_secs: u64) -> String;                          // "5 January"
```

The samples, each with a `stamp`:

| File | What it is |
|---|---|
| `kettles` | the movie and the folder are known; two subtitle tracks are in doubt, three lines each, with their places; one video that can be played |
| `unknown`, `no-name` | no movie, four in the list, the disc's own name; the same without a list and without a name |
| `guessed` | lazymkv is not sure of the movie and has a guess |
| `too-long`, `copied-as-a-show` | built for another movie: it is too long for the disc; the disc was copied as a show |
| `a-show` | a show's |
| `one-folder`, `folders`, `folder-gone` | one is proposed; two, one of them used for another movie, none proposed; the picked one is gone |
| `versions` | three videos of about the same length and one that was not copied |
| `too-short`, `too-short-beside` | alone; beside one that is long enough |
| `whole-copy`, `dvd-copy` | five videos of a whole copy with a favourite, `.m2ts`, one damaged; the same of a DVD, without files |
| `tracks` | six sound tracks, two in doubt, one commentary that would stay and one that would not, one with music only; 24 subtitle tracks, one of them Arabic, one Japanese, one not read |
| `file-there`, `damaged` | with the file, the second name and the day; both answers must be chosen |
| `everything` | two folders, two versions with sound and subtitles in doubt, a file in the way of one, a damaged copy |
| `nothing-asked`, `no-library-folder`, `unjudged` | held without a question; no folder for movies; a second video without judged tracks |

- [ ] **Step 1: Write the failing tests.**

| Test | What it holds |
|---|---|
| `what_was_only_passed_does_not_count_where_it_may_be_bad` | "too short beside another" and "an unlisted episode" of `documents()`: after `accept` of the doubtful field `missing()` still has `Missing::Choice(id)`; after `answer(…, By::User)` with the same word it has not |
| `what_has_to_be_chosen_is_missing` (there already) | changes: after `next(&mut flow)` on the unlisted episode it expects `[choice(&row)]` and no longer nothing |
| `the_copy_is_remembered_as_what_the_words_name` | "a movie of a show's plan, which was not copied": for the list's proposal, the job's own and an answer, `remembers()` is the identity whose name `choice()` uses for `DeleteAndRemember` |
| `delete_and_remember_goes_with_the_movie_it_named` | it is answered, then another movie is answered, taken back, or comes with `renew`: `given("copied")` is `None` each time the shown movie changed, and stays when it did not |
| `filed_lists_the_tracks_as_a_player_does` | `tracks`: kept ones by `order`; a left-out sound track that the user keeps stands before the commentary with the same number |
| `filed_follows_the_answers` | drop, keep, commentary (with `commentary_stays` true and false), play first: the track moves between kept and left out, the first place moves, and the counts add up to all tracks |
| `no_track_is_said_to_play_first_when_nobody_knows` | the one that played first is dropped: no `plays_first` |
| `filed_says_nothing_where_nothing_was_judged` | `unjudged` (its second video only), `whole-copy`, another movie answered: `None` |
| `a_found_movie_has_the_same_words_as_one_of_the_list` | `found` for a candidate and `choice` for the same one in the document |
| `every_sample_has_its_file` | each sheet equals its file, whatever its line ends; the ignored test `write_the_samples` writes them |
| `a_sample_is_what_an_engine_could_send` | each is read as a `ReviewDoc` and written back unchanged; with one click for each field that has to be chosen, `approval()` is `Ok`; every key in it is one that `documents()`, filled in as `review_build` does, has too |

- [ ] **Step 2: Run, fail:** `CARGO test -p lazymkv-core review_ --locked --offline`. **Step 3: Implement.** `choices_missing` counts a field as answered only for `By::User`; "changed" means `shown_identity()` before and after. The sentence for `RefusalCode::OutOfDate` becomes "Something changed on this disc." **Step 4: Run, pass; then all of `lazymkv-core`.** `lazymkvctl` reads other values of `Missing` only; its tests run in CI and may not change.
- [ ] **Step 5: Commit** `feat: core says what a video gets with the answers so far`.

### Task 3: Which path may be opened, and how it is written

**Files:** Create `crates/platform/src/videos.rs`. Modify `src/lib.rs`, `src/cmdline.rs`.

**Interfaces:** Produces:

```rust
pub fn video_path(path: &str) -> Option<String>;               // as Windows writes it; None for one that is not opened
pub enum InExplorer { Open, ShowInFolder }
/// Explorer's whole command line for a path that `video_path` gave (RP-R20).
pub fn explorer_line(explorer: &str, path: &str, how: InExplorer) -> Result<String, &'static str>;
```

- [ ] **Step 1: Write the failing tests:** `only_a_whole_path_of_a_video_is_opened` (taken: `D:\a\b.mkv`, `\\homeserver\media\x, y & é.MKV`, `//homeserver/media/a/00003.m2ts`, which becomes backslashes; refused: `b.mkv`, `\a\b.mkv`, `D:b.mkv`, `D:\a\..\b.mkv`, `D:\a\b.exe`, `D:\a\b.mkv.exe`, `D:\a\b.mkv:x`, `\\?\D:\a.mkv`, `\\.\C:\a.mkv`, `https://a.b/c.mkv`, one with a quotation mark, a line break or NUL, one that ends in a space or a dot), `explorer_gets_the_path_in_quotation_marks` (letter for letter: `"C:\Windows\explorer.exe" "D:\a,b\c.mkv"` and `"C:\Windows\explorer.exe" /select,"D:\a,b\c.mkv"`; a path with a quotation mark or NUL is refused).
- [ ] **Step 2: Run, fail:** `CARGO test -p lazymkv-platform --locked --offline -- videos cmdline`. **Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: which video may be opened, and how`.

### Task 4: A refusal keeps its code

**Files:** Modify `crates/app-model/src/incoming.rs:55`, `session.rs`, `asks.rs`, and the tests that make an `Incoming::Answer`.

**Interfaces:** Produces:

```rust
pub struct Refused { pub message: String, pub code: Option<RefusalCode>, pub about: Option<String> }
Incoming::Answer { id: u64, result: Result<Value, Refused> }
```

`Asks` and the link keep reading the text alone. If the set-up's change of the same line is on main, its text for `problems` becomes `message`.

- [ ] **Step 1: Write the failing test** `a_refusal_keeps_its_code_and_its_place` (a line of the engine with `code` and `about`; one with neither; one with a code this app does not know gives `Other`; an answer of another protocol keeps its text). **Step 2: Run, fail:** `CARGO test -p lazymkv-app-model incoming --locked --offline`. **Step 3: Implement. Step 4: Run all of `lazymkv-app-model`, pass. Step 5: Commit** `feat: the app reads what is wrong and where`.

### Task 5: The page as one value: the movie, the folder, the versions

**Files:** Create `crates/app-model/src/review/{mod,movie,folder,versions,samples}.rs`, `words/review.rs`, `docs/phase5/app-review-words.md`. Modify `src/lib.rs`, `words.rs` (`pub mod review;`), `.github/scripts/scope.sh` (`text_documents`).

**Interfaces:** Consumes `Flow`, `review_words`, `review_words::found`, `status::{SignText, disc_of, PressedDisc}`, Task 2's samples. Produces:

```rust
pub enum Step { Question(QuestionId), LookItOver }
pub struct ReviewPage { pub job: String, pub list: Vec<ListLine>, pub sign: SignText, pub reads: String, pub notice: Option<Notice>,
    pub body: Body, pub buttons: Vec<ReviewButton> }
pub struct ListLine { pub step: Step, pub name: String, pub under: &'static str, pub now: bool, pub done: bool, pub can_go: bool }
pub struct Notice { pub text: String, pub again: bool }                         // again: with "Try again"
pub enum Body { Wait, Question(Asked), Last(Last), Sure(Sure) }
pub struct Asked { pub said: Vec<String>, pub open: Vec<Group>, pub folded: Option<Folded>, pub search: Option<Search>,
    pub foot: Vec<String>, pub your_answer: String }
pub struct Group { pub field: String, pub head: Option<String>, pub name: String, pub about: Vec<String>, pub lines: Vec<String>,
    pub play: Option<PlayLine>, pub answers: Vec<AnswerLine>, pub text: Option<TextLine>, pub problem: Option<String> }
pub struct AnswerLine { pub word: String, pub head: String, pub more: Option<String>, pub guess: bool, pub chosen: bool,
    pub look_up: Option<String> }                                               // the address
pub struct TextLine { pub label: &'static str, pub text: String, pub usual: &'static [&'static str] }
pub struct Search { pub text: String, pub said: Option<String>, pub waits: bool }
pub struct Folded { pub name: String, pub is_open: bool, pub groups: Vec<Group> }
pub struct PlayLine { pub video: String, pub label: String, pub place: Option<String>, pub path: Option<String> }  // path: after the first press
pub struct ReviewButton { pub label: &'static str, pub press: Press, pub main: bool, pub waits: bool, pub is_off: bool }
pub enum Press { ToStatus, Open(Step), Choose { field: String, word: String }, Fold, Search, LookUp(String), Back, Next, Later, Delete,
    Sure(bool), Send, Play(String), CopyPath(String), ShowFolder(String), ToFolders, Again }
pub(crate) struct View<'a> { flow: &'a Flow, disc: &'a PressedDisc, at: &'a Step, found: Option<&'a [IdentityCandidate]>, typed: &'a BTreeMap<String, String>,
    problems: &'a [(String, String)], played: &'a BTreeSet<String>, unfolded: bool, reached: &'a [QuestionId], waits: bool, clock: &'a dyn Clock }
pub(crate) fn question(view: &View, question: &Question) -> Asked;
```

`played` and `Play` name a video by its key, never a path. The sample pages are made from Task 2's files through the real functions. An entry in `typed`, also an empty one, means that "another version" is chosen there; it goes when another answer of that video is pressed.

- [ ] **Step 1: Write the failing tests.**

| Test | What it holds |
|---|---|
| `the_list_names_every_question_and_the_end` | `everything`: the order of `questions()`, one "Now", "Answered" before it with `can_go`, "Next" after it without, then "Look it over" |
| `the_sign_has_the_disc_until_the_movie_is_known` | `unknown`: "The disc "…""; `no-name`: "The disc in drive E"; after an answer the movie's name |
| `a_guess_is_chosen_and_says_so` | `guessed`, `one-folder`: the proposal is chosen with `guess`; another choice takes `chosen` and leaves the mark |
| `what_may_be_bad_is_not_chosen` | `too-short`, `damaged`, `file-there`: no answer is chosen; "Your answer: nothing is chosen yet." |
| `each_movie_says_what_it_is` | name, year and kind, the two notes, and the address to look up; the same for one that the search found |
| `an_address_is_an_answer` | `https://www.themoviedb.org/movie/900001-seven-quiet-kettles?language=de`, without `https://`, with `/tv/`: the word for `Flow`; `https://themoviedb.org.example/movie/1`, `…/person/1`, `…/movie/0`: "This is not the address …" |
| `each_video_has_its_length_and_how_well_it_fits` | `versions`: one that fits, one longer, one shorter |
| `a_version_has_a_name_field_and_the_usual_names` | word `cut Extended Cut`; the field shows only where "another version" is chosen, also with no name yet: then that answer is the chosen one, and no proposal |
| `a_whole_copy_starts_with_the_favourite_alone` | `whole-copy`: one is the movie, the others are left out; `dvd-copy` says why there is no Play; a damaged one says so in a sentence, and there is no question about it |
| `a_video_without_choices_says_why` | not in the copy; never copied |
| `your_answer_says_it_in_one_sentence` | one row for each line of the table above that these three questions have |
| `the_list_of_words_is_the_programs` | `app-review-words.md` has every constant of `words/review.rs` and nothing else |
| `no_word_of_the_program_is_shown` | over all samples: no title key, stream number, "film", "job", "lazymkvctl" |

- [ ] **Step 2: Run, fail:** `CARGO test -p lazymkv-app-model review --locked --offline`. **Step 3: Implement. Step 4: Run, pass; `bash .github/scripts/scope.sh selftest`. Step 5: Commit** `feat: the review page's first questions as one value`.

### Task 6: The tracks, the file in the way, the damaged copy

**Files:** Create `crates/app-model/src/review/{tracks,file}.rs`. Modify `review/{mod,samples}.rs`.

**Interfaces:** Consumes Task 5's types, `Item.{in_doubt,evidence,commentary_stays,special}` (evidence of the kinds `lines` and `unread`), `DocTrack.{place,lines}`, `FileThere`. Produces the groups for `QuestionId::{Sound, Subtitles, Collision, Damage}`.

- [ ] **Step 1: Write the failing tests:** `only_the_tracks_in_doubt_stand_open` (`tracks`: two open, the others folded as "The other 4 sound tracks", each with what becomes of it and its own answers), `without_a_doubt_all_stand_open`, `keep_it_as_it_is_is_chosen_for_a_special_track` (`tracks`, the one with music only; pressed or left, it sends nothing), `choosing_what_plays_first_takes_it_from_the_other`, `the_two_ways_to_leave_a_commentary` (`tracks`: with `commentary_stays` true and false), `three_lines_and_how_many` (`kettles`: the lines letter for letter, the number of lines; a track without evidence of that kind has none), `subtitles_that_were_not_read_say_so`, `where_a_player_lists_the_track` (only with `place`), `the_file_that_is_there_has_its_name_size_and_date` (`file-there`), `a_damaged_copy_has_two_answers_and_none_is_chosen`, `every_track_has_a_name_of_its_own` (Review Focus 5: the 30 of `tracks`), `your_answer_for_tracks` (two, three, four; one that plays first).
- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: sound, subtitles, a file in the way and a damaged copy`.

### Task 7: Look it over, and the second question

**Files:** Create `crates/app-model/src/review/last.rs`. Modify `review/{mod,samples}.rs`.

**Interfaces:** Consumes Task 2's `filed` and `day`, `Flow::{missing, folder, moves_folder, leaves_its_paths, deletes, remembers}`, `review_words::{missing, notes}`. Produces:

```rust
pub struct Last { pub said: Vec<String>, pub blocks: Vec<Block>, pub foot: Vec<String>, pub missing: Option<Lacks> }
pub struct Block { pub title: String, pub under: String, pub rows: Vec<Row> }
pub struct Row { pub name: &'static str, pub text: Vec<String>, pub change: Option<Step>, pub replaces: bool }
pub struct Lacks { pub text: String, pub at: Option<Step>, pub folders: bool }              // folders: the set-up's step (RP-R23)
pub struct Sure { pub question: String, pub said: Vec<String>, pub yes: &'static str, pub no: &'static str, pub waits: bool }
pub(crate) fn step_of(flow: &Flow, missing: &Missing) -> Option<Step>;
pub(crate) fn before_deleting(flow: &Flow, disc: &PressedDisc, found: Option<&Value>, now_unix: u64) -> Sure;   // `discard_preview`'s answer
```

- [ ] **Step 1: Write the failing tests.**

| Test | What it holds |
|---|---|
| `a_block_for_each_kept_video` | `everything`: two blocks, each with its version, its tracks and "Change" at each line that has a question |
| `a_line_without_a_question_has_no_change` | `kettles`: the folder and the version stand without the button |
| `no_path_that_is_not_known` | another movie, folder or version was chosen: no file name anywhere; else the document's |
| `a_replaced_file_is_marked` | `replaces`, and the sentence |
| `tracks_that_were_not_judged_are_not_listed` | another movie answered; `unjudged`, whose first block still lists its own: "lazymkv chooses the sound and the subtitles by itself, …", and no "0 sound tracks" |
| `who_plays_first_is_said_or_left_to_lazymkv` | the first track kept, another chosen, the first left out: the mark, and RP-R13's sentence |
| `the_button_waits_for_what_is_missing` | one row for each `Missing`: the sentence, and the step it leads to; `NoLibraryFolder` has none and says `folders` |
| `a_disc_without_a_question_opens_here` | "lazymkv was not sure enough to do this by itself. Please look it over." |
| `a_whole_copy_goes_on` | the button "Go on" and its sentence |
| `the_question_before_deleting` | with and without a size; no files, one, several; kept for 0 days (the preview's day is today): "for now"; a file of the movie in the library (`file-there` with "The old one", and `PressedDisc.in_library`): "The movie in your library stays."; a show to remember: "To have the episodes, …"; another movie that is remembered than the job's |
| `the_question_before_replacing` | its day, and 0 days |

- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the last page says what will happen`.

### Task 8: The conversation

**Files:** Create `crates/app-model/src/review/talk.rs`, tests in `review/talk/tests.rs`. Modify `review/mod.rs`.

**Interfaces:** Consumes Tasks 4 to 7, `pipe::Ids`, `ipc::JobSummary`, `picture::asks`, `videos::video_path`. Produces:

```rust
pub enum Did { Pressed(Press), Typed { field: String, text: String }, Opened { video: String, went: bool } }
pub enum Wants { Send { id: u64, kind: &'static str, payload: Value }, OpenSheet(String), OpenVideo { video: String, path: String },
    ShowInFolder(String), CopyText(String), LookUp(String), ToFolders, Leave(Option<Banner>) }
pub struct Banner { pub text: String, pub next: Option<NextDisc> }
pub struct NextDisc { pub job: String, pub title: String }
pub struct Reviews { /* the conversations by job, the shown one */ }
impl Reviews {
    pub fn open(&mut self, job: &JobSummary, disc: PressedDisc, ids: &mut Ids) -> Vec<Wants>;
    pub fn on(&mut self, did: Did, jobs: &[&JobSummary], now_unix: u64, ids: &mut Ids) -> Vec<Wants>;
    pub fn answered(&mut self, id: u64, result: &Result<Value, Refused>, jobs: &[&JobSummary], now_unix: u64, ids: &mut Ids) -> Option<Vec<Wants>>;
    pub fn told(&mut self, job: &JobSummary, ids: &mut Ids) -> Vec<Wants>;                  // the engine's news of a job
    pub fn connected(&mut self, jobs: &[&JobSummary], ids: &mut Ids) -> Vec<Wants>;
    pub fn tick(&mut self, now_unix: u64, ids: &mut Ids) -> Vec<Wants>;
    pub fn lost(&mut self);
    pub fn hide(&mut self);
    pub fn page(&self, link: &Link, clock: &dyn Clock) -> Option<ReviewPage>;
}
```

`answered` gives `None` for a number that is not its own. "One moment" and buttons that are off come from what is pending; without `Link::Live` all buttons but "Back to the status", the list and "Answer later" are off.

- [ ] **Step 1: Write the failing tests.** Each drives `Reviews` with the samples as the engine's answers and checks each request with `core::ipc::parse_request`.

| Test | What it holds |
|---|---|
| `a_movie_from_answer_to_the_library` | `everything`: open; a click on a folder, on "Both" for the file and on "Use it anyway"; Next alone on the other questions; the last page; "Put it in my library": one `review`, one `review_action` whose payload is `Flow::approval`'s with the stamp; what was clicked is not in `by_enter`, the rest is |
| `nothing_is_sent_before_the_last_page` | every press on every question of every sample: only `review`, `identity_search` and `discard_preview` |
| `next_does_not_take_what_may_be_bad` | each `must_choose` field: the problem stands at its group, and the step stays |
| `a_name_for_a_version_is_taken_on_next` | typed; too long, twice the same: `review_words`' sentence at the group |
| `another_version_without_a_name_is_not_the_movie` | "another version" pressed and nothing typed, on a video with a proposal and on one with an earlier click: the sentence at the group, and the step stays, by Next, by the list and on sending |
| `no_way_goes_around_the_second_question` | "The new one" or "Delete this copy" pressed, then: Next; a later line of the list; Back and then "Look it over"; "Change" and back; the button that sends. Each asks before anything is sent. Yes, then another answer, then the same again: it asks again. A new document that drops the answer takes the yes with it |
| `no_way_goes_around_another_document` | another movie pressed, then "Look it over" from the list: the document is asked for first |
| `next_never_holds_somebody_for_another_question` | after "It is another movie" Next opens the question about the movie, which stands before; a question whose fields offer no answer lets Next through |
| `another_movie_gets_its_own_document` | one `review` with `with.identity`; the page waits; `too-long` keeps the question with its sentence; the next Next goes on |
| `an_engine_that_makes_another_document_ends_the_asking` | it answers without `built_for`: asked once, never in a loop |
| `an_old_search_changes_nothing` | (Review Focus 3) two searches, the first answer last: the second's list stands; the picked movie stays in it |
| `a_silent_tmdb_keeps_the_list` | the sentence at the field, the list and the choice stay |
| `it_is_another_movie_leads_to_the_list` | `too-short`: the question about the movie opens |
| `deleting_asks_first_and_sends_the_stamp` | from the first question, from "Delete this copy and remember", from the damage, and from "The old one" where nothing else is kept; the size comes later; "Keep it" sends nothing and takes back the answer that was changed last, also where that is a video left out after "The old one"; "Delete" sends `discard` with `remember` and `stamp` |
| `replacing_asks_first` | "Go back" takes the answer back; "Replace it" is not asked again |
| `the_page_does_not_move_while_somebody_types` | (Review Focus 2) `Typed`, then the job changes: no request; the next press asks, and the text is still there |
| `a_changed_disc_keeps_what_fits` | "1 question is new.", "Your answers still fit."; the new question opens |
| `an_out_of_date_answer_starts_from_the_new_document` | `out_of_date`: a new `review`, the sentence, nothing sent twice |
| `its_own_answers_are_told_by_the_reply` | sent, then the job's line with `answered`, or no longer held, before the `ok`: the thanks and nothing else; the same for `Discarded` before the `ok` of a deletion; the lines after the `ok` change nothing |
| `an_end_that_was_not_its_own` | `answered`, `answered_already`, no longer held: "… needs no answer any more."; `Discarded`: "The copy of … is deleted." |
| `busy_is_asked_once_more` | `busy`: again after 3 s, once; then "Try again" |
| `a_lost_engine_costs_no_answer` | (Review Focus 1) `lost` in each state: buttons off, answers stay; `connected`: the document is asked for again |
| `a_loss_while_it_sends` | the approval or the deletion is on its way, `lost`, `connected` with the job answered, gone on, `Discarded`, missing, or still held: RP-R5's five ends, and nothing is sent again by itself |
| `later_and_back` | "Answer later", another disc, and back: step, answers, text and the open fold are as before |
| `a_show_goes_to_the_text_window` | `a-show`; a show picked from the list; "Go on with what was copied" for one. "Delete this copy and remember the show" stays on the page. The disc opened again: the list of movies, with nothing picked |
| `after_a_whole_copy_the_movie_is_always_sent` | `whole-copy`: it is in the payload as passed, and the list at the left has no new line while it is sent |
| `the_same_disc_asks_again` | its page opened again after its answers were taken: "One more question about …", once |
| `the_next_disc_is_offered` | the one that has waited longest; none for the only one |
| `play_names_a_video_and_gets_its_path` | the path is the document's; a path that `video_path` refuses has no Play; the line stays after the first press |
| `no_private_word_in_a_debug_text` | `{:?}` of `Did`, `Wants` and `Reviews` has no title, path or typed text |

- [ ] **Step 2: Run, fail. Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the review page's conversation`.

### Task 9: The app's session knows the page

**Files:** Modify `crates/app-model/src/{session,pages,focus}.rs`, `status/{mod,news}.rs`, `samples.rs`. Test: `session.rs`, `tests/pipe.rs`, `focus.rs`, `crates/fake-tools/tests/engine_ipc.rs`.

**Interfaces:** Produces `Page::Review` (not in `Page::ALL`; `Page::in_bar(self) -> Page` gives `Status` for it), `Event::{Review(Did), OpenReview(String), PageShown(Page)}`, `Command::{Review(Wants), ShowPage(Page)}`, `Session::review(&self, clock, now_unix) -> Option<ReviewPage>`, `Status.banner: Option<Banner>`, whose button is `status::Press::Answer(job)`, so `Status::offers` knows it, and `focus::Place::Banner` before the first card, with that button in it. `Wants::Send` leaves as `Command::Do(Do::Send)`. Nothing calls `OpenReview` yet, so "Answer" still opens the text window until Task 14.

- [ ] **Step 1: Write the failing tests:** `the_page_opens_with_its_document` (`OpenReview`: `ShowPage(Review)` and a `review`), `a_disc_without_a_question_opens_the_status` (`OpenReview` for a job that asks nothing), `an_answer_goes_to_who_asked` (a number of the page, of a button, of the restart), `the_status_thanks_once` (`Leave` with a banner: `ShowPage(Status)`, `news` has it once, the next press takes it away; "Answer the next one" opens that disc), `another_page_hides_it` (`PageShown(Help)`: the banner goes, and a conversation that ends then changes no page), `the_banner_can_have_the_focus` (`places` has it and its button; when it goes, the sign gets the focus), `news_of_a_job_reaches_its_conversation`, `the_page_outlives_the_engine` (`Lost`, `Connected`, a snapshot), and in `tests/pipe.rs` `a_page_open_over_night_keeps_its_connection` (Review Focus 1: a document, then 5,000 pushes that nobody takes until the end, then `review_action` and its answer; no `Lost`). In `engine_ipc.rs` `a_client_that_only_listens_stays` (a client reads and sends nothing while the engine pushes 300 lines, more than its queue of 256 holds; its next request is answered).
- [ ] **Step 2: Run, fail** (`app-model` on the Mac, `fake-tools` in CI). **Step 3: Implement. Step 4: Run, pass. Step 5: Commit** `feat: the app's session holds the reviews`.

### Task 10: The first half's end

- [ ] **Step 1: Write the notes** `docs/phase5/app-review.md`: what is built, the trial's results if they are there (without a title, path or address), the rulings, what the second half takes. Correct in `review-answers.md` the two points that are built now.
- [ ] **Step 2: A review of the whole half** by a fresh reviewer (Opus), one wave of fixes.
- [ ] **Step 3: Push, open the draft pull request, CI on three systems.**
- [ ] **Step 4: Give the owner** `app-review-words.md` beside `review-words.md`. The merge is asked by name.

---

# The second half: the page in the window

### Task 11: The parts

**Files:** Create `crates/ui/src/parts/{group,play_line,blocks}.rs`. Modify `parts/mod.rs`. Test: `crates/ui/tests/parts.rs`. If they are not on main: also `parts/{field,answers,step_list}.rs` with the tests and the page's key rule, as Task 14 of `2026-12-30-tray-app-set-up.md` has them (RP-R22).

**Interfaces:** Consumes `field`, `new_field`, `answers`, `Shown`, `step_list`, `ListedStep`. Produces:

```rust
pub fn group(group: &Group, text: Option<&Entity<InputState>>, skin: &Skin, on_press: impl Fn(Press, &mut Window, &mut App) + Clone + 'static) -> Stateful<Div>;
pub fn folded(folded: &Folded, skin: &Skin, on_press: …) -> Stateful<Div>;
pub fn play_line(play: &PlayLine, skin: &Skin, on_press: …) -> Stateful<Div>;
pub fn blocks(last: &Last, skin: &Skin, on_press: …) -> Div;
```

- [ ] **Step 1: Write the failing tests** (CI, Windows): `a_group_is_named_and_its_answers_are_in_it` ("Subtitle track 2, English" and in it "Keep it as the usual subtitles."), `a_link_beside_an_answer_is_no_answer` ("Look it up" is a button of its own; pressing it chooses nothing), `a_folded_list_says_that_it_is_folded` (expanded or not; Enter and Space), `the_path_can_be_read_and_wraps` (a path of 250 letters at 320 px), `lines_from_right_to_left_stay_whole` (Arabic and Japanese lines in one card), `a_problem_stands_at_its_group` (the name of the group has it as its description), `each_part_keeps_the_rules` (as in the set-up's test of that name).
- [ ] **Step 2: Push, see them fail in CI. Step 3: Implement. Step 4: They pass in CI. Step 5: Commit** `feat: the review page's parts`.

### Task 12: The page in the window

**Files:** Create `crates/ui/src/review.rs`, `crates/ui/tests/review.rs`. Modify `src/{lib,page,demo}.rs`, `tests/pictures.rs`, `crates/app-model/src/layout.rs` (`list_beside(width)`, 980).

**Interfaces:** Produces `MainPage::show_review(Option<ReviewPage>, cx)`, `MainPage::show_page(Page, window, cx)`, and beside `on_press` two more: `on_review: Rc<dyn Fn(Did)>` and `on_page: Rc<dyn Fn(Page)>`, which is called each time another page is shown, by the bar or by the app. `page.rs` gets one line in `main()`, one for the focus, and lights `page.in_bar()` in the bar.

- [ ] **Step 1: Write the failing tests:** `every_state_fits_every_width` (all samples at 1280, 960, 640 and 320 px and at 200%: nothing overlaps, nothing is cut off, no sideways scrolling), `every_state_is_read_in_order` (role, name and description of each part), `a_whole_movie_by_keyboard_alone` (`Reviews` behind the page, the samples as the engine: from the sign to "Put it in my library" with Tab, Shift+Tab, arrows, Enter, Space and typing), `the_focus_goes_where_it_should` (RP-R14, one row for each case), `choosing_changes_only_your_answer` (no other text moves, nothing is said), `the_text_of_a_field_outlives_the_page` (typed, "Answer later", back: it is there), `the_list_stands_above_in_a_narrow_window`, `the_bar_keeps_status_lit`, `the_bar_tells_which_page_is_shown`, `a_disc_with_thirty_tracks_can_be_walked_through` (Review Focus 5), `nothing_is_drawn_for_an_equal_page`, `the_second_question_starts_at_the_safe_button`.
- [ ] **Step 2: Push, see them fail. Step 3: Implement. Step 4: They pass. Step 5: Look at the pictures** of all samples that CI keeps, beside the design's four. **Step 6: Commit** `feat: the review page`.

### Task 13: What the page starts

**Files:** Create `crates/platform/src/win/videos.rs`. Modify `src/win/{mod,user_start}.rs` there, `crates/ui/src/{app,threads,page}.rs`, `parts/card.rs` (the banner above the cards).

**Interfaces:** Consumes Task 3's functions, `win::{open_link, open_in_console, pass_front_on}`, `cx.write_to_clipboard`. Each command of `Wants` has one arm, and `on_page` becomes `Event::PageShown`. Produces:

```rust
pub fn open_video(path: &str) -> Result<(), UserStartError>;           // platform::win; a path that `video_path` refuses is `Os` of the kind InvalidInput
pub fn show_in_folder(path: &str) -> Result<(), UserStartError>;       // the same
pub(super) fn start_lowered_line<T>(spawn: &UserSpawn, line: &str, hold: …) -> Result<(OwnedHandle, T), UserStartError>;
```

`start_lowered` becomes the last one with the line of `windows_command_line`, so nothing else that starts a program changes, and `UserSpawn` stays as it is.

- [ ] **Step 1: Write the failing tests:** `a_refused_path_starts_nothing` (`platform`), `each_want_is_carried_out_or_answered` (a thread that can't begin still gives `Opened { went: false }`), `a_failed_play_says_so_at_its_line`, `copy_says_copied`, `the_banner_is_above_the_cards_and_is_said_once`, `its_button_opens_the_next_disc`, `help_opened_from_the_bar_takes_the_banner_away`.
- [ ] **Step 2: Type-check Windows' half on the Mac, push, fail. Step 3: Implement,** with what Task 1 found. **Step 4: Pass. Step 5: Commit** `feat: play a video, show its folder, and the thanks`.

### Task 14: "Answer" and the messages lead there

**Files:** Modify `crates/app-model/src/{session,asks}.rs`, `crates/ui/src/app.rs` (`Command::LeadTo`), `crates/app-model/src/samples.rs`.

- [ ] **Step 1: Write the failing tests:** `answer_opens_the_page` (`Press::Answer(job)`: `ShowPage(Review)`, no console), `a_message_of_a_disc_with_a_question_opens_it` (`LeadTo` for a job that asks, for one that does not, and for one that was answered between the message and the click), `the_keep_questions_still_open_their_window` (`AnswerKeep` is the set-up's), `the_text_window_opens_for_a_show_alone`. If the set-up's page is on main: `no_folder_for_movies_leads_to_its_step_and_back`.
- [ ] **Step 2: Run, fail. Step 3: Implement;** the two seconds in which the same "Answer" opens its console only once (`OPENS_ONCE_IN_S`) stay for a show alone. **Step 4: Run, pass; CI. Step 5: Commit** `feat: questions about a movie are answered in the app`.

### Task 15: The second half's end

- [ ] **Step 1: The other documents** (the design's part 15): the spec's section 11 ("Preview"); in the app's design 8.1 ("Answered. It goes on in a moment."), 10 (a click on a message, as in point 3 of what the owner is asked) and 14 (not in the bar); and what the status page's notes list as wrong there (SP-R9, SP-R12, SP-R17, SP-R26, SP-R32, SP-E113, SP-E115, the old sentence in `status-copying.svg`). In the page's own design: the differences of that point 3, the second question, and the words of `review-subtitles.svg` ("only for the parts where people speak another language"). Every changed picture is drawn and looked at.
- [ ] **Step 2: Notes** in `app-review.md`: the window's half, and what pull request 3 takes (the episodes, groups, "Change something", the text window's end).
- [ ] **Step 3: A review of the whole branch** (Opus), one wave of fixes; CI green on Windows and Ubuntu.
- [ ] **Step 4: Give the owner** the pictures and the new sentences. The merge is asked by name.

### Task 16: One real disc, asked for by name

After the merge, or before it with the trial build, as the owner likes. The mini PC gets the build that has the page, asked by name, with a look at the log's end first and one line to the session that owns the messages (ntfy).

- [ ] **Step 1: The owner opens a waiting movie** with "Answer" or by a click on the message, plays the video, answers, and puts it in the library. Narrator is on the whole way; the mini PC has no speaker, so its speech recap window is read.
- [ ] **Step 2: Write down** what was unclear, in the owner's words, without a title. What is wrong becomes a fix; what is a wish goes to pull request 3 or the later work.

## What this plan leaves to others

- Shows, groups of episodes, "Change something", "Change something else" and "Copy it again" (the design's 8.3): pull request 3 of the design. The last is the way out only for a finished movie.
- The way to the set-up's folder step, if its page is not on main yet (RP-R23).
- Questions on what to keep: the set-up.

## What is not verified

- Everything of the design's 8.2, until Task 1.
- That `explorer.exe` takes a quoted path with a comma, until Task 1.
- How long the document takes on a slow share. The page says "One moment" and lets the user leave.
- Whether GPUI's own text shaping joins Arabic letters; Task 11 looks at it in CI's pictures. If not, the lines stand as Windows gives them and the notes say so.
