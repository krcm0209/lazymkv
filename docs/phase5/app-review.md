# Phase 5a: the app's review page for a movie

These are the notes of the review page, the page on which the user answers lazymkv's questions about a movie. It was
built in two halves. The first, krcm0209/lazymkv#168, is the page without a window: what it shows, what a press does,
and what is asked of the engine. The second, krcm0209/lazymkv#169, draws it, starts what it starts, as Play does, and
leads to it from the status page and from a message.

The [design](../superpowers/specs/2026-12-29-app-review-page-design.md) is "the design", the
[plan](../superpowers/plans/2026-12-30-app-review-page-movies.md) is "the plan". The owner approved the plan on
2026-12-30, and it stays as it was approved. Where the page went another way, a ruling below says so. The questions
themselves and their sentences came before; [their notes](review-answers.md) are the ones to read first.

The sentences that the app puts around the questions are in [one list](app-review-words.md), what a question asks is in
[another](review-words.md).

## What is built

| Part | Where |
|---|---|
| What a kept video gets with the answers so far | `crates/core/src/review_words/filed.rs` |
| Two rules for answers | `crates/core/src/review_flow.rs`, `review_flow/request.rs` |
| The page and its questions | `crates/app-model/src/review/`: `mod`, `movie`, `folder`, `versions`, `tracks`, `file` |
| The last page and the second question | `crates/app-model/src/review/last.rs` |
| The conversation with the engine | `crates/app-model/src/review/talk.rs` and `talk/` |
| The app's own sentences | `crates/app-model/src/words/review.rs` |
| A refusal that keeps its code and its place | `crates/app-model/src/incoming.rs` |
| The session and the line of thanks | `crates/app-model/src/`: `session.rs`, `pages.rs`, `focus.rs`, `status/` |
| Which path may be played | `crates/platform/src/videos.rs` |
| The command lines for Play and "Show it in its folder" | `crates/platform/src/cmdline.rs` |
| What starts Explorer with them | `crates/platform/src/win/videos.rs` |
| Which press starts something again | `crates/app-model/src/starts.rs` |
| Where the focus goes, and which text a field takes | `crates/app-model/src/review/focus.rs` |
| What stands beside what, and how far the page scrolls | `crates/app-model/src/layout.rs` |
| Lines that are read from the right | `crates/app-model/src/direction.rs` |
| The page in the window | `crates/ui/src/review.rs`, `page.rs`, `in_view.rs` |
| Its parts | `crates/ui/src/parts/`: `around`, `group`, `play_line`, `blocks`, `step_list`, `answers`, `field` |
| What the window does for the page | `crates/ui/src/app.rs`, `threads.rs` |
| The made-up documents | `crates/app-model/src/review/samples/`, written by `core`'s tests |
| A made-up engine that plays a whole review | `crates/app-model/src/review/rehearsal.rs` |

**The facts in `core`.** `filed` gives the sound tracks and subtitles that a video will have in the library, in the
order of a player's list, with the answers so far. It starts from what the engine decided and moves only what an answer
moves. Where an answer leaves something open it gives nothing, and the page says that lazymkv chooses. The two rules
for answers are in [the answers' notes](review-answers.md#what-the-pages-own-pull-requests-have-to-know): what counts as
chosen, and when "Delete this copy and remember" goes.

**The page as a value.** `ReviewPage` is one plain value, as the status page's `Status` is. Its body is a question, the
last page ("Look it over"), a second question ("Are you sure?"), or a wait. A question is a list of groups: a movie
list, a folder list, a video, a track, a file in the way, or the damaged copy.

**The conversation.** `Reviews` holds one conversation for each disc whose page was opened, and shows one of them. It
takes a press, a text, an answer of the engine or news of the job, and says what has to be done. The top of `talk.rs`
lists which event leads to which request, the top of `talk/gate.rs` what stands before each way forward.

**The session.** `Session` passes events to the conversation and its wishes on: requests go to the pipe, the text window
opens for a show, and the rest are commands for the window.

**Play and "Show it in its folder".** `video_path` says whether a path may be opened and writes it with backslashes.
`explorer_line` writes Explorer's whole command line for "open" and for "show in its folder". Both only make text.
`win::start_explorer` goes through both, looks whether the file is there, and starts Explorer with the user's ordinary
rights. The app itself has raised rights, and nothing that it starts here gets them. Each start has a thread of its own,
since a share that sleeps can take half a minute to answer, and each thread tells the page whether it went, also one
that never began.

**What the window does for the page.** It plays, shows a folder, copies the path, and opens the browser for "Look it
up". The status page has the line of thanks above its cards, with the button for the next disc. Where no folder is set
for movies, the last page says so and has no button for it, since the set-up has no page to open yet (RP-E78).

**The way to the page.** "Answer" on the status page, "Answer the next one" beside the line of thanks, and a click on a
message about a disc all lead the same way, that of `Event::OpenReview`. The page opens for a movie that asks something
at that moment. A show keeps the text window (`lazymkvctl review`), and a disc that asks nothing leads to the status
page. For a message the window comes first, and only then the page.

**What else a user sees.** One sentence of the status page: before a copy is deleted it says "1 older file that lazymkv
moved aside is deleted too." where replaced files are kept for 0 days. Before, it said that the file stays for now. The
engine's and `lazymkvctl`'s own code is not changed.

### How the window's half works

**One drawing for all questions.** `Review` in `ui` draws the `ReviewPage` that it was given last. A question is a list
of groups there, so a movie list, a track and a file in the way go through the same few parts. It decides nothing: which
sentence, which button and what is off all stand in the value.

**What it keeps from one drawing to the next.** The text fields of each disc, for as long as the window is there. A
focus handle for each control, by the part that the control stands in and what it does (`Places`). And what a screen
reader was told last (`Said`).

**A new page.** `show_review` takes each new value, and an equal one draws nothing. `Lead` in `app-model` compares it
with the one before and says where the focus goes. `FieldText` says whether a field takes the page's text. Before the
next drawing `settle` puts both into effect.

| What came | The focus | The scrolling |
|---|---|---|
| a new question, or the last page | the sign | the top; in a narrow window the sign (RP-E64) |
| a second question | "Keep it" or "Go back" | the top, then to that button if it is out of view |
| Next, and an answer is missing or not taken | an answer or the field of the first group with a problem | to that |
| a control that had the focus is gone | the sign | to the sign, if that control was seen |
| anything else | stays | only so far that what has the focus stays in view, if it was seen |

Without a movie to pick from, the search field stands for that group (RP-E79). A file that could not be opened is no
such problem (RP-E81). The sign is a new part for each question, so a screen reader reads it also when it had the focus
already.

**What a screen reader hears by itself** is one text outside of what scrolls: a new notice, a new problem at an answer,
or what the search has to say, as that nothing was found. It is said once. While it is said because the focus was led
there, the group itself, or the search field, does not have it as its description too.

**Wide and narrow.** The list of the questions stands at the left from 980 px on, and two tracks stand beside each other
from 1150 px on. Both are widths at 100%, so larger letters count as a narrower window.

**What the page wants done** goes through `fulfill` in `app.rs`. What it reaches of Windows is in `Outside`: Explorer,
the browser and the clipboard. A test has stand-ins there, which start nothing.

## Rules that a later change must keep

1. **What commits needs a press on the page that is shown.** Each page has a number, and a press carries the number of
   the page it was made on. Next, a later question of the list, an answer, "Delete this copy", the button that sends,
   and both buttons of a second question count only with the number of the page that is shown now.
2. **A yes is for one named file or one deletion.** It belongs to the answer that it was asked for, and goes with it.
   Another document closes the second question. What was agreed to for one file is never used for another.
3. **What is sent is what the last page showed.** Answers go out only by a press on the last page, or by the yes to the
   second question that this press opened. A document that such a press waited for sends nothing: the last page opens
   again, or a question that is new. If it opens the second question, the yes to that leads to the last page too, where
   the document is another one (RP-E48). There is one exception: answers that replace a file. The press asks for the
   document first, and they go out when it comes, if it is the same one that the last page was made with (RP-E47). Only
   the movie is added to what is sent, after a copy of the whole disc. A deletion goes out by the yes to its own
   question.
4. **An answer is never dropped without a word.** Where a new document takes an answer of the user away, the page says
   that something changed until a press on that very page. There are two exceptions: RP-E19, and the answers of a page
   that gives way, since the disc is a show now or the user went on with one (RP-E62). A show that is only picked never
   ends the page (RP-E77).
5. **The page ends only by what the engine says of the job, or by its own request.** That is the job's line, a list
   without the job after a new connection, or the answer to a request of the page. A page about a show gives way to the
   text window where a press waits for that, and else to the status page (RP-E62). "Answer later" and "Back to the
   status" only hide a page.
6. **Answers and the deletion are never sent again by themselves,** whatever the engine answered.
7. **Nothing with a title, a path, a job ID, a subtitle line or a typed text goes into a log.** `Did`, `Wants`,
   `Reviews`, `Refused` and the status page's `Do` have a `Debug` text by hand without them, and the session's `Event`
   names no job at `OpenReview`. `ReviewPage`, `Banner`, `NextDisc`, `Ended`, both kinds of `Press` and the session's
   `Command` have the usual one, which can name them. So these are never written to a log, and neither is an `Event`,
   which can hold a press.
8. **`v` of the pipe stays 1.** The page adds no field and no request.
9. **What may be bad is never chosen already, and no press takes it along.** That is a damaged copy, a movie that is too
   short, and a file that is replaced.
10. **The window passes on every page that it gets,** also one that is equal to the last and one that is never drawn.
    `FieldText` would else take a text that was typed and then taken away for one that never came, and `Lead` would miss
    that Next was pressed again and the same answer is still missing.
11. **What is new is told by the place, not by the page's number.** `is_same_place` compares the disc and the question.
    The number is a new one also where only a sentence changed, and the focus and the scrolling would jump then.
12. **What somebody types is never touched.** The app's text goes into a field only where the app changed it by itself.
13. **No answer moves under the mouse.** The page never goes back by itself to something that the user scrolled away
    from, and what goes from a track's head leaves its room (RP-E72).
14. **The focus is never lost.** Each control has its handle from the page (`Around`). One that stops being a button, as
    the step that is pressed, leaves the focus to the sign.
15. **Every button takes only the first click of a series, and a held key once** (RP-E67). The page can be drawn anew
    between two clicks, and the second one would then have the new page's number.

## Rulings made while building

The plan's own rulings are RP-R1 to RP-R25. These add to them or change them. They are not ruled on by the owner.

**What counts as a press**

- **RP-E1.** The number of a page is unique over all discs as long as the app runs. Without it a press that comes late
  could say yes to a question that came up in between and looks the same.
- **RP-E2.** An answer counts only with the number of the page that is shown, too, since the word for a folder is its
  place in the document's list. So does "Try again", which can send what the last page shows (RP-E47). A typed text,
  Play and the like count at the same place of the same disc, so a text survives a new document. "Answer later" and
  "Back to the status" count from any page of the disc, also while a second question is open.
- **RP-E3.** The session drops a press that the page of that moment does not have (`ReviewPage::offers`), as it does for
  the status page. A press can come late, for a button that is gone.

**Answers**

- **RP-E4.** Every way forward takes what the open question shows as chosen, not only Next, as the plan has it. The page
  would else ask for a choice that it shows as made.
- **RP-E5.** "This is another version" takes back the answer before it at once, while its name is still empty. What the
  answers delete or replace is asked of the answers as the page shows them.
- **RP-E6.** In the search, a text that begins as a web address does, or has "themoviedb.org" in it, is an address. All
  else is a name. An address is taken by Next, and a wrong one holds Next; a name that nobody searched for does not.
- **RP-E7.** A search without a result leaves the list as it was, and a movie that was picked keeps its name over later
  searches.
- **RP-E8.** The list says "Answered" only where the answers would be taken as they are.
- **RP-E9.** An answer that a newer engine offers and the page has no words for is not shown. If a question has no
  other, the page says "This disc has a question that this app does not know. Restart lazymkv."
- **RP-E10.** Before the answers are sent, the page opens each question that is new or was never open and has no answer.
  Nobody approves what they had no chance to see. A question that takes no answer opens once too, before the last page,
  so that "Change" and "Go to the question" there always lead to it. That is so where the copy lacks each video.

**Tracks**

- **RP-E11.** `filed` gives nothing as soon as an answer can bring back or take away a track that nobody answered. It
  does not decide again, since the engine's rules would then stand in two places. In these cases the last page lists no
  tracks.
- **RP-E12.** Where `filed` gives a list, all that the page says of the tracks comes from it, also "Your answer". So a
  simpler copy goes with the track that it is a copy of.
- **RP-E13.** Where it gives none and the user answered about a track, the last page says "lazymkv does what you
  answered, and chooses the other sound and subtitles by itself." "Your answer" names only the answered tracks and adds
  "lazymkv chooses the others by itself." The plan's sentence read as if the answers did not count.
- **RP-E14.** A problem at a folded track opens the folded list.

**Videos and Play**

- **RP-E15.** There is no Play where `video_path` refuses the path, at a video that is not in the copy, and at one that
  was not taken from it.
- **RP-E16.** The line with the path stands only at the group where Play was pressed, not at each group of that video.
- **RP-E17.** Where several videos are damaged, each has a row with Play, and the two answers stand once below.
- **RP-E18.** All extras that go to the library without a question are one number on the last page. A video that is not
  in the copy, or was not taken from it, is not counted as left out.

**News of the disc**

- **RP-E19.** A document that was asked for because the user picked another movie brings no notice, also where the
  answer about the folder went with it. That question opens again and says what it asks.
- **RP-E20.** A document that differs only in its stamp and in the day until which old files are kept brings no notice.
  The engine counts that day from the moment of the request, to the second, so it is never the same twice.
- **RP-E21.** News adds up until a press on the page that shows it. A second document does not hide what the first one
  took away.
- **RP-E22.** A conversation asks for its document at most three times without a press, and then waits for one. Where a
  press waits for the document, or the page has none yet, it says "lazymkv is busy at the moment." with "Try again".
- **RP-E23.** Only a document and a search are asked for once more after the refusal `busy`. If the answers or the
  deletion are refused for that reason, the user presses again.

**How a page ends**

- **RP-E24.** "The copy of … is deleted." is said only of a job with the state `Discarded`, or after the page's own
  deletion. A job that the engine does not list any more gives "… needs no answer any more.": the list can lack a job
  whose file could not be read. This changes RP-R5.
- **RP-E25.** The refusal `answered_already` ends the page only where the job's line agrees. Else the page asks for the
  document again. If that is refused the same way, it says "This disc was answered already." with "Try again", and the
  answers stay. A page that has no document yet says that lazymkv is busy. This changes RP-R5.
- **RP-E26.** The next disc is offered also where the engine's news ended the page. It is the one that waits longest. It
  is looked up each time the status page is made, so it still asks, the engine is connected, and its title is the one of
  that moment. It is never the disc that the line is about, and never one whose answers are on their way.
- **RP-E27.** A conversation that ends while its page is hidden says nothing.

**The second question**

- **RP-E28.** Both questions before a deletion, the status page's and this one's, take their sentences from one function
  (`asks::deleting`). A day at most one hour after the question counts as 0 days, since the engine then names the
  present time. Such files go with the copy, so "stay for now" was untrue.
- **RP-E29.** While the answers delete the copy, one button alone says "Delete this copy": the one that sends.
- **RP-E30.** "Keep it" and "Go back" take back the answer that led to the question, if two answers delete the copy each
  by itself, then both. Where the button "Delete this copy" led there, they only close it.

**The status page and the session**

- **RP-E31.** A window that closes hides the page about a disc and the line of thanks. (Up to RP-E56 any press on the
  status page took that line away.)
- **RP-E32.** The text window opens for a show by one function, whatever led there. Only what has the form of a job ID
  gets into a command line.

**The last page and the names**

- **RP-E33.** A screen reader hears "Second track, English", and not "Sound track 2, English" as in the plan. What is
  read is what is seen, and no number can be taken for the player's.
- **RP-E34.** With several videos a screen reader hears "Change the sound of video 2". "Change the folder" and "Change
  the movie" name no video, since both lead to one question for all.
- **RP-E35.** Where the old file stays, the last page has a line "File" that names the video, with "Change", so that
  this answer can be found again.
- **RP-E36.** "lazymkv remembers your answers for this disc." stands only where the disc itself was asked about: the
  movie, the videos, the sound or the subtitles.
- **RP-E37.** "It fits the movie's length." follows `core`'s rule for a movie found at TMDb, which allows 3 %. So the
  page and lazymkv judge a length in one way.

**After the review of this half**

- **RP-E38.** Where the disc has several videos, a question about one of them names it in the small line, and for a
  screen reader. Two questions about sound read the same without that. The question about the videos and the one about a
  damaged copy name none, since they are about all of them.
- **RP-E39.** A simpler copy that goes because the user left its track out says "It is left out too, since it is a
  simpler copy of a track that you left out." and which answer keeps it. The sentence before that stood beside "Keep it
  as it is." and seemed to say the opposite.
- **RP-E40.** After "It is another movie." the question about the movie says why it is asked: "You said that it is
  another movie. Search for it by name."
- **RP-E41.** Where the list of movies is empty, neither the search's heading nor the sentence about what is missing
  speaks of a list. That holds on the last page too.
- **RP-E42.** With several videos the small line of each part of the last page begins with the video, as in "Video 2,
  1994, 2 h 26 min". That is also so where only one of them goes to the library.
- **RP-E43.** Where the user chose to use a copy that may be damaged, the last page has a line "Copy" that says so, with
  "Change". It stands at the first video if the engine does not say which one may be damaged.
- **RP-E44.** On a disc with one video, the sentence about videos that can't be played yet speaks of one.
- **RP-E45.** "Theatrical Cut" is not among the usual names while another video is chosen as the movie. Such a version
  would get the movie's own file name.
- **RP-E46.** Where no folder is set for movies, the sentence about that stands without "Before that:", since no
  question leads to it. It has no button yet (RP-E78).
- **RP-E47.** A yes to "Replace it" is for the file that the page showed. Neither the job's line nor the document's
  stamp tells when another file has its place: two discs can hold the same movie. So a page with a file in the way is
  opened with a new document, and a press that sends such answers asks for one more. If that one is the same, the
  answers go out. Any other one sends nothing. With another file the yes is gone and the question opens again, else the
  last page says that something changed. Where that document does not come, "Try again" goes on with sending, until the
  user does something else. After that the engine looks once more (RP-E83).
- **RP-E48.** The last page can open before "The new one" has its yes: the user chose it and went back, and then a new
  document took away the question that was open. The button that sends asks for the yes then. If another document came
  after that press, the yes leads to the last page, and the answers go out with the next press. Without this rule they
  would go out though no page had shown them with that document.

**What the page starts**

- **RP-E49.** Before Explorer starts, the app looks whether the file is there. Without its file Explorer opens some
  other folder and says nothing. Only the answer "not found" stops it, and the page then says "lazymkv could not open
  the file." Any other error lets Explorer try, since the user can have a login to the share that the app lacks. This
  changes RP-R21, and it holds for the folder too. A server that is off counts as "not found".
- **RP-E50.** A second press of the same button starts nothing while the first is on its way, nor for at least two
  seconds after Windows took it. Else a slow share would bring two players. What did not go can be tried again at once,
  and Play at another track is another press. The line with the path stays through all of it. Windows can hold the look
  at a file on a share that is gone for minutes, so a start without an answer counts for 60 seconds only. Then a press
  starts it anew, and what becomes of the first one is not said any more. If the share comes back after that, both can
  still open. Each start has a number, which its answer brings back, so Play and the folder of one track never take each
  other's.
- **RP-E51.** Under a pressed Play the page says "If Windows asks which app to use, choose your video player." Windows
  asks where no program is set for `.mkv`, and the app does not look whether one is. So the sentence always stands
  there, but for a file that could not be opened (RP-E80).
- **RP-E52.** "Show it in its folder" stays as it is, though Explorer does not mark the file in a folder that it shows
  for the first time. The button promises the folder, and the right one opens. Each video has a folder of its own among
  the unfinished copies, so normally that one file is all there is in it, and a mark would add little. What was tried is
  below.
- **RP-E53.** While the engine is away, a disc's page that the app had opens as it was left. Any other disc leads to
  the status page. An engine that says that it stops is away too.
- **RP-E54.** The word that a page is shown counts only while the window still shows that page. Else the late word of
  the status page would close a page that a message has just opened. Where there is no window for the page about a disc,
  the session is told that the status page is shown.
- **RP-E55.** A refusal that comes while its page is hidden is said on that page when it opens again. Until then the
  disc stands under "Waiting for you" as before, and nothing else says it.
- **RP-E56.** The line of thanks stays until another page is shown, the window is closed, or the word about another disc
  takes its place. No press on the status page takes it away, or the cards would jump up by about 100 pixels under the
  mouse. Its own button leads to another page, and the line goes with that. This changes RP-R17 and RP-E31. Added on
  2026-12-31: the line also goes when its own disc asks again, as where the answers could not be saved. "lazymkv goes on
  with …" is not true then. It does not come back when that question is answered elsewhere. If the next disc is a show,
  its button opens the text window, and the line stays.
- **RP-E57.** "Copied" is said only after the app has read the same text back from the clipboard. Otherwise nothing is
  said, and there is no sentence for it. A second press takes the old "Copied" away first. The word has the number of
  its page, so a late one never lands on another page. The app reads back only if Windows' own count of the clipboard's
  changes (`GetClipboardSequenceNumber`) went up. Else the text there is another program's, and the app does not read
  it.
- **RP-E58.** A disc that looks like a show's is looked at first: the status page stays, its button says "One moment…",
  also the one beside the line of thanks, and the page or the text window opens once the document is there. What the
  engine tells of a job does not say for sure what the disc is, and only the document does. A disc looks like a show's
  when the engine names its episodes or could not map them. That can be wrong in both ways. A movie that was taken for a
  show gets its page a moment later. A show that does not look like one has the page with "One moment" until the text
  window opens. If the document does not come, the page opens and says why, with "Try again". Whoever goes on to another
  page or another disc meanwhile, or closes the window, gets nothing opened. After the connection was lost the look is
  over: the status page stays, and nothing opens with the next connection. A page that is open already asks for its
  document again then, and that opens no text window either (RP-E62).
- **RP-E59.** "Answer" or a message about the disc whose page is open changes nothing on it: the question, a second
  question, what was typed, the focus and the place all stay. If the app has asked for a document by itself at that
  moment, whoever clicked waits for it from then on (RP-E62).
- **RP-E60.** What counts for a message is whether its disc asks something at the moment of the click, whatever the
  message said. A disc that asks nothing leads to what the status page has of it, as before this page was there.
- **RP-E61.** The two seconds of SP-E70 hold for what opens a text window, and count from the moment in which it opens.
  The page about a movie can be opened again at once.
- **RP-E62.** A text window opens only as the answer to a press that waits for it: "Answer", also the one for the next
  disc, a click on a message, "Try again", Next and the other ways forward on the page. **A document belongs to the
  press that waits for it until the user does something else: then one for what is only picked is called off, and any
  other counts as one that the app asked for by itself.** Something else is an answer, a typed text, "Search", a way
  back, "Keep it" or "Go back", and leaving the page in any way: "Answer later", another page, another disc's page, or
  a closed window. Play, and folding a list out, are not. What becomes of a document that was called off is not said,
  and the next Next asks anew. The app asks for a document by itself after the job changed, after a new connection, or
  when an answer was refused because the disc had changed. If one that nobody waits for is a show's, the status page
  opens, where "Answer" stands, and no text window. That can be hours after the last press. The page does not say why
  it went, since there is no sentence for it.

**The page in the window**

- **RP-E63.** The page, and not its parts, owns the focus of each answer, step and button, and the parts get it with
  `Around`. Only so can the focus go to the group with the problem, stay with an answer when the text grows, and go to
  the sign when an answer is gone.
- **RP-E64.** In a narrow window, where the list stands above the question, a new question begins at its sign, at the
  top of what is seen. So does a notice that answers a press, since it stands below the sign. RP-R15 has the page's
  top there, and the user would see the list again each time and scroll past it.
- **RP-E65.** The step that is shown now is never a button, whatever the model says of it. A screen reader is told that
  it is the selected one, and that has to stand on the part that has the name. When a step is pressed it so stops being
  a button, and the focus goes to the sign with the new question.
- **RP-E66.** Space presses the button that has the focus and does not scroll the page. The other keys that scroll in a
  browser do.
- **RP-E67.** Every button of the app takes only the first click of a series, and a key that is held down once. SP-E70
  had that for "Answer" alone. Two quick presses of "Next" would else answer a question that nobody has seen.
- **RP-E68.** A problem with a text, such as a name that can't be used, is read out as the description of the group
  around the field. The toolkit's field takes no description of its own.
- **RP-E69.** A screen reader hears "Look it up: Seven Quiet Kettles, 1994, in your browser", and without the year
  where none is known. The plan's words did not have "Look it up" in them, and then nobody who presses buttons by voice
  can press this one with the words that they see (WCAG 2.5.3).
- **RP-E70.** "Copied" stands at the group where "Copy" was pressed. Two groups can have the same video, and both said
  it, though only one was pressed.
- **RP-E71.** While a search waits, one for the same text or for none does nothing. One for another text takes its
  place. An Enter that is held down searches once.
- **RP-E72.** What becomes of a track goes from its head once "Your answer" says it, but its room stays. Else the
  answers would jump up under the mouse with the first click on one.
- **RP-E73.** "Play" has the triangle of the approved pictures. The other small buttons have only their label.
- **RP-E74.** Thin lines stand only between answers that have something beside them, as the movies with "Look it up".
  The approved pictures have it so.
- **RP-E75.** A line that is read from the right, as Hebrew and Arabic are, is put on the page word by word from the
  right (`direction.rs`). The toolkit begins each text at the left and breaks a long one where its letters stand, so the
  end of the line came above its beginning. The plan would have left that with a note.
- **RP-E76.** In a contrast theme selected letters in a field stand on Windows' highlight at 40%, since the toolkit
  can't give them a color of their own. They stay readable. All other colors of the page are Windows' own there, as they
  are.

**After the last reviews**

- **RP-E77.** What is only picked in the list, a movie or a show, does not go to the engine before Next or another way
  forward is pressed. It stays picked when a document comes that the app asked for by itself. Before, this held for a
  show alone, and a picked movie went along with such a document, so the page could move on for a movie that was only
  clicked. The price is that after Next the engine is asked once more.
- **RP-E78.** "Choose a folder for movies" is not drawn before the set-up has the page that it opens (RP-R23). A button
  that does nothing is worse than none. The sentence "There is no folder for movies yet." stands.
- **RP-E79.** Where there is no movie to pick from, the list is left out, with its frame. What would be said there is
  said at the search, which is all that there is to answer with: Next leads to its field, and what the engine refuses
  about the movie stands there too.
- **RP-E80.** Where the app could not open the file, or its folder, only the path stands under Play, with "Copy" and
  "Show it in its folder". The sentence about Windows' question and "Did the video not open? The file is here:" are left
  out: Windows did not take the file, and it may not be there at all. That lasts until the next try. An answer takes
  "lazymkv could not open the file." away and does not bring the two back.
- **RP-E81.** Next leads the focus only to what lacks an answer. "lazymkv could not open the file." lacks none. "Keep
  it" and "Go back" lead to the sign, whatever stands at an answer.

**What an answer holds** (krcm0209/lazymkv#174, after the page was merged; the owner asked for both on 2026-12-31)

- **RP-E82.** "Keep it." for a track that stands as kept already holds, whatever else is answered. Before, the engine
  was not told of a word that says what stands, so another answer could still leave the track out. Such words are in
  `Overrides.stays` now, beside the answers and not among them. As an answer, a word does more than hold its track: it
  takes a place among the others, and it settles what the menu left open, so that other tracks go. So the decision is
  made without these words first, and one counts only where its track became something else. That is so for every word
  for a sound or subtitle track, "Leave it out." among them. A press of Next without a word holds nothing. Alone, such a
  word is no change: a filed job is not filed again for it, and for a job from before the questions on what to keep
  nothing is remembered. A later answer for the same track ends it. In `lazymkvctl` the line that gives the answers
  again has such a word where it was typed. A track that was passed with Enter is on it only where the answer for
  another episode of its group would else reach it, and there the line holds the track, though Enter did not. Where
  such a word would even change the track, no line is printed, as before.
- **RP-E83.** The answer "replace" carries the size and the time of the file that was shown (`CollisionAnswer.file`).
  The engine compares both right before it moves that file aside. With another file at the path nothing is moved: the
  job is held again, the answer is forgotten, and the sheet shows the file that is there now. An answer without them,
  from an older program or for a file that could not be read, is for any file at the path, as before.

### Sentences that differ from the plan

Where a sentence of the plan is not true in some case, the page has a true one. The plan still has the old ones. What a
screen reader hears for "Look it up" is in RP-E69, and the sentence about Windows' question in RP-E51.

- "lazymkv did not take this video from the copy." for "lazymkv did not copy this video." It shows only after a copy of
  the whole disc.
- "These videos can be played once lazymkv has taken them from the copy." for "The videos of a DVD can be played …". The
  document does not say that a disc is a DVD.
- "To have it in your library, you need to put the disc in again and copy it once more." where no movie is known, and
  "To have what is not there yet, …" where the library has only a part.
- "The movie in your library stays." is left out where another movie was picked than the one whose file is there.
- "lazymkv remembers which movie this disc is." where the page has no name for it.
- "The file is "Seven Quiet Kettles (1994) - 2160p"." after "Replace the file that is there?", where several files are
  in the way.
- "Nothing is sent before you press the button." alone, where nothing goes to the library.
- "lazymkv takes this video from the copy now. It may ask about its sound or subtitles after that." for one video.
- "lazymkv chooses which sound track plays first." is left out where only one is kept.

## What was checked

### The first half

**On a Mac.** The tests of the changed crates that a Mac can build ran while this was built, and all passed:

| Crate | Tests |
|---|---|
| `core` | 3,782 in the library, 7 beside it; 2 that only write files were left out |
| `app-model` | 547 in the library, 1 for the lock file, 15 for the pipe |
| `platform` | 252; 3 were left out. Its half for Windows was type-checked only |

- The 22 made-up documents are written by a test of `core`. One test holds the files and that code together, another
  checks that each is what an engine could send.
- `nothing_goes_wrong_by_chance` goes through random conversations: presses, texts, a slow, busy or newer engine, news,
  lost connections. It keeps a record of its own and compares what is sent with that. The code was broken in 25 ways to
  try it, and it failed each time. It prints the name and the seed of each conversation, so that one that fails can be
  gone through again. Once it went through 25 times as many conversations. Three checks of the test itself turned out
  to be too strict, and "Change" on the last page led nowhere in one case, which is fixed (RP-E10). The case of
  RP-E48 did not come by chance, so some conversations begin with it.
- `a_page_open_over_night_keeps_its_connection` puts 5,000 messages through the app's pipe while a page is open.
- `the_list_of_words_is_the_programs` holds [the list of words](app-review-words.md) and the program together.

**By CI only.** `ui`, `ctl`, `engine` and `fake-tools` are built and tested by GitHub alone, and so is the check for
warnings and form (clippy, rustfmt). So is `a_client_that_only_listens_stays` in `fake-tools`, in which an engine with
stand-in tools keeps a client that takes 300 messages and asks nothing. GitHub's run for 7d62a668 passed with 9,516
tests on Ubuntu, 9,809 on Windows and 199 of the app. A pull request has no macOS run.

**By reading only.** That `lazymkvctl` does what it did before with the two rules for answers. Its tests run in CI.

### The second half

**On a Mac.** `app-model` at eca12e75: 608 tests in the library, 1 for the lock file, 15 for the pipe. All passed. The
half of `platform` for Windows and all of `ui` were type-checked only, `ui` against stand-ins for its toolkit.
`nothing_goes_wrong_by_chance` now holds the text window as well (RP-E62, RP-E77): that one opens only for a press that
waits, that a document which was called off changes nothing, and that nothing is asked for that was only picked. It
failed before the change that made this so.

**By CI.** `ui` is built, tested and drawn on Windows. The tests of a change mostly went there before the change, to see
them fail.

| Commit | What passed |
|---|---|
| 21c8f622 | all checks of the pull request, with the tests of the trial program and the start of both programs |
| 5ec9f8f9, with Play and the way out | the same |
| 800bb051, with the tests of a change before it | in `ui` all but the one test that was to fail |
| 63fa3df3, with "Answer", the messages, and main as it was then | all checks of the pull request, as at 21c8f622 |
| 210a60a7, with the tests of the last fixes before the fixes | in `ui` all but the seven that were to fail |

The head's own run stands at krcm0209/lazymkv#169. It is not merged before all of its checks have passed.

At 210a60a7 `ui` had 60 tests in its library, 52 for the window's pages, 31 for the parts and 29 for this page.

**Of the pictures that CI draws** these were looked at: the questions about the movie, the subtitles, a file in the way,
a version and a missing folder, the question before a deletion, a wait, Play with its path and "Copied", the line of
thanks, the lines that are read from the right, and the carpet below a long page. Among them were some at 320 px and
some in a contrast theme. The other states were drawn and not looked at.

**What the tests of the window do.** One goes through a whole movie with the keyboard alone, from the sign to "Put it in
my library". Others hold the order in which a screen reader meets the parts with their names, and where the focus goes.
Others hold that nothing is cut off or lies over something else at each width and at 200%, and that a long page ends
with its content in a contrast theme.

**Not checked.** No screen reader has read a page, and no real disc was answered this way. Only the command lines of
Play and "Show it in its folder" were tried on a PC, before the app could start them.

### For the real disc

What only a real PC can show. It is asked for by name, with Narrator on.

- **Play and "Show it in its folder" from the app itself,** which has raised rights: do the player and the folder open,
  and do they come to the front?
- **"Look it up" from the app itself:** does the browser open with the user's ordinary rights, and does it come to the
  front?
- **Play where only lazymkv has the login to the share:** what does Windows ask or say, and what does the page say then?
- **Explorer's processes:** do they stay after the windows are closed? Task Manager shows them.
- **"Copy"** with Windows' clipboard history on, and over Remote Desktop: is "Copied" said, and is the path there?
- **A click on a message** about a disc that asks something, with the window closed, minimized, and behind others: does
  the page come to the front with its first question?
- **A show:** does its text window come to the front, from "Answer" and from a message?
- **Narrator:** what does it say at a new question, at a chosen answer, at a problem, at a notice, at the second
  question, and when the thanks come? Is something said twice, or not at all?

### The trial of Play

It ran on a real PC on 2026-12-31, with ordinary rights and with the same command lines, before the app could start
them. The owner watched and answered.

| What was tried | What happened |
|---|---|
| A movie of 84 GB on a share, by the server's name | it played |
| The same by the server's number | it played |
| A `.mkv` on the PC's own disk, with a comma, "&", an accent and `%TEMP%` in its path | it played: a `%NAME%` stays |
| A `.m2ts`, as in a copy of a whole disc | it played |
| The folder on the share | it opened, and the file was marked |
| The folder on the PC's own disk | it opened, and nothing was marked |
| A file that is gone | Explorer opened some folder and said nothing (RP-E49) |

No program was set for these files, so Windows asked which app to use (RP-E51). The owner chose Windows Media Player
Legacy, the only one there that fits. The folder on the share had as many entries after it was shown as before, so
Explorer left no `Thumbs.db` in it.

Not tried: any other player, and a PC where only lazymkv has the login to the share.

### Which files Explorer marks

The comma and the other signs in the path looked like the reason why the file on the PC's own disk was not marked. They
are not. Two runs on GitHub's Windows Server 2025 looked into it.

- **The name does not matter.** In a folder that was shown before, Explorer marked the file with each of 10 kinds of
  names, among them a comma, "&", an accent, `%TEMP%`, percent signs and 200 letters.
- **The first visit does.** In a folder that Explorer shows for the first time it marked nothing, whatever the names,
  though the second run waited up to 10 seconds. lazymkv makes a new folder for each disc, so this is the usual case.
- **What did not help, in three tries each:** a space after the comma, the long form of the path, its short name, `/n`,
  `/e`, `/root` (which also opened another folder), the shell's own call for it, and showing the folder above first.
  Text files were not marked either.
- **What helped each time:** the same line twice, which leaves two windows open. Showing the folder and closing it
  first. A `desktop.ini` in the folder that names its view, together with the System attribute on the folder, without
  which Windows does not read that file.

The last one points at the cause: it seems that Explorer chooses a view for a folder that it does not know, shows it
anew, and loses the mark. That is a reading of these results, not a proof. None of the three was taken (RP-E52). The
first two show a window that nobody asked for. For the third the engine would have to write a hidden file into the
folder of each video among the unfinished copies and set the attribute there, and nobody tried that on a share.

In the second run the number of Explorer's processes rose from 3 to 47, one for each start, though the windows were
closed. That runner works with raised rights. Whether an ordinary PC keeps them was not looked at; it is on the list for
the real disc.

## What is known and left as it is

- **`filed` can be wrong in a few cases,** which the top of `filed.rs` lists. Among them are two tracks that are the
  same and are not marked so, a copy to which the disc or its menu gives a kind of its own, and which of two tracks of
  one language comes first by the rules. The engine decides in all of them, and the last page can have named another
  track.
- A question that is gone together with the user's answer is not named. The page says only "Something changed on this
  disc."
- The path under Play is the one in the folder for unfinished copies, so a job ID can be read in it on the page.
- A folder for unfinished copies that is typed as `\\?\D:\x`, `D:\a\\x` or `D:\a\..\x` passes the settings' own check
  (`is_absolute_root`), and no video in it has Play then. The same is so for a part that Windows does not take as it
  stands, as in `D:\a.\x`, and for the name of a device, as in `D:\con\x`.
- The app can't see whether a player opened. It hears only whether the file was there and Windows started Explorer.
- Now and then a copy that worked is not confirmed: another program can hold the clipboard in the moment in which the
  app reads it back, and the toolkit tries only once. Then "Copied" is not said, though the path is there (RP-E57). If
  another program changes the clipboard just while the app's own copy fails, the app reads that program's text once, and
  forgets it.
- A search whose answer never comes, on a connection that stays, keeps the same text from being searched for again
  (RP-E71). Any other text can be.
- A search that found something is not said to a screen reader by itself. The movies stand above the field, and there is
  no sentence for it.
- A notice that answers a press may not come into view where another page came between the press and the notice. A
  screen reader says it all the same.
- The text fields of each disc are kept until the window is closed, also after the page of that disc has ended.
- Without a movie to pick from, Next can be pressed while a search is on its way. The focus then goes to what the search
  found when it comes, also where the user has gone on with Tab by then. Nothing is chosen or sent by it.
- Where a file could not be opened, a second try brings the two lines back at once, and they go again if that fails too.
- "Try again" after a text was typed asks for the disc's own document, and not for the movie whose document had failed.
  Next asks for that one.
- In a line that is read from the right, a word that is wider than the line is still broken by the toolkit.
- The Arabic and Japanese lines in the sample `tracks` are there for the pictures. Today's engine does not send such
  lines.
- "Keep it as it is.", which a track for blind viewers has for example, is still not told to the engine: the word says
  that the user gives no answer. Such a track can still go with the one that it belongs to.
- Between the engine's last look at the file that is replaced and the move itself, another file can still take its
  place (RP-E83). That is a moment and no longer the time that a copy waits. That file is moved aside and kept as any
  other one.
- Where a file that was moved aside is put back and the two folders are on different drives, the file gets a new time on
  systems other than Windows. The next try then asks about it again.
- `filed_is_what_the_decision_makes_of_the_answers`, which holds `filed` against the engine's decision, has no two
  tracks for equally many speakers.
- `has_a_row` in `last.rs` repeats a rule of `core`'s `extras_without_a_row`.
- Where the app does not know the document that came, it still asks for it again at news of the job, at most three times
  without a press. The page says the same after each of them.

## What a later pull request needs to know

**What the window calls and gets**

| Name | What it is |
|---|---|
| `Session::review(clock)` | the page as it is now; none while none is open |
| `Session::status(…).banner` | the line at the top of the status page, and the next disc |
| `NextDisc::label`, `NextDisc::press` | that button's text, and its press, which goes in as `Event::Pressed` |
| `Event::OpenReview(job)` | the one way to a disc's questions; the window has to be there before it (RP-E54) |
| `Event::Review(Did)` | a press or a text with the page's number, what became of a start, or that a copy is there |
| `Event::PageShown(Page)` | the window shows this page now; it may come twice |
| `Command::ShowPage(Page)` | show this page; it comes before the request that belongs to it |
| `Command::Review(Wants)` | play, show in the folder, copy a text, open an address, open the set-up's folders |
| `Page::Review`, `Page::in_bar` | the page, which is not in the bar; the button of the bar that is lit |
| `focus::Place::Banner` | the line's place, after the sign; when it goes, the focus goes to the sign |

`Command::Review` never holds a request, the text window or the way back to the status; the session has those already.
Two buttons of the last page are not among `buttons`. "Go to the question" is `Press::Open` with the place in
`Last.missing`, "Choose a folder for movies" is `Press::ToFolders`, and is not drawn yet (RP-E78).

**What pull request 3 takes**

- The questions about a show: its episodes, and groups of them. Until then a show keeps the text window, whose end comes
  with it.
- "Change something" at a movie or show under "Done today", and "Change something else" on a disc that waits.
- "Copy it again", the way out where the copy that an answer needs is gone.
- A sentence for the status page where a page went there by itself because its disc is a show now. Nothing says why
  today (RP-E62).

**What waits for the set-up's page.** "Choose a folder for movies" is not drawn until there is a folder step to lead to
(RP-R23, RP-E78). `Lacks.folders` says where it belongs, and `Press::ToFolders` and `Wants::ToFolders` are there. That
pull request draws the button in `missing` in `parts/blocks.rs`, opens the step in `fulfill` in `app.rs`, and changes
`change_leads_to_its_question` and `told_of_the_end` in the tests of `ui`. Until then somebody who goes through the page
with Tab and a screen reader does not come past the sentence "There is no folder for movies yet.", since "Put it in my
library" is off. The parts `answers`, `step_list` and `field` know nothing of a review, so that page can have them too.

**For the messages that stay in Windows' list.** A click on one goes through the shell as `Event::OpenAt(job)`, with the
job's ID and nothing else, and not straight into the session as `Event::OpenReview`. The shell opens the window or
brings it to the front first, and `Command::LeadTo` does the rest. An old message does no harm: if its disc was
answered, filed or is gone, the click leads to the status page. A click that starts the app comes before the engine is
connected. The app knows of no disc then, shows the status page, and does not go on to the questions once the connection
is there. If it is to do that, the job has to be kept until the first snapshot, and nothing keeps it today.
