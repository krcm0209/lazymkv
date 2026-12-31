# Phase 5a: the app's review page for a movie

These are the notes of the first half of the review page, the page on which the user answers lazymkv's questions about a
movie. This half is the page without a window: what it shows, what a press does, and what is asked of the engine. The
[design](../superpowers/specs/2026-12-29-app-review-page-design.md) is "the design", the
[plan](../superpowers/plans/2026-12-30-app-review-page-movies.md) is "the plan". The owner approved the plan on
2026-12-30. The questions themselves and their sentences came before; [their notes](review-answers.md) are the ones to
read first. What the page starts, as Play does, came with the second half, and is here too.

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
| What the window does for the page | `crates/ui/src/app.rs`, `threads.rs` |
| The made-up documents | `crates/app-model/src/review/samples/`, written by `core`'s tests |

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
up". The status page has the line of thanks above its cards, with the button for the next disc. The button "Choose a
folder for movies" does nothing yet: the set-up has no page to open.

**The way to the page.** "Answer" on the status page, "Answer the next one" beside the line of thanks, and a click on a
message about a disc all lead the same way, that of `Event::OpenReview`. The page opens for a movie that asks something
at that moment. A show keeps the text window (`lazymkvctl review`), and a disc that asks nothing leads to the status
page. For a message the window comes first, and only then the page.

**What a user sees already.** One sentence of the status page: before a copy is deleted it says "1 older file that
lazymkv moved aside is deleted too." where replaced files are kept for 0 days. Before, it said that the file stays for
now. The engine's and `lazymkvctl`'s own code is not changed.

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
   that something changed until a press on that very page. RP-E19 is the one exception.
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
8. **`v` of the pipe stays 1.** This half adds no field and no request.
9. **What may be bad is never chosen already, and no press takes it along.** That is a damaged copy, a movie that is too
   short, and a file that is replaced.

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
  question leads to it.
- **RP-E47.** A yes to "Replace it" is for the file that the page showed. Neither the job's line nor the document's
  stamp tells when another file has its place: two discs can hold the same movie. So a page with a file in the way is
  opened with a new document, and a press that sends such answers asks for one more. If that one is the same, the
  answers go out. Any other one sends nothing. With another file the yes is gone and the question opens again, else the
  last page says that something changed. Where that document does not come, "Try again" goes on with sending, until the
  user does something else.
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
- **RP-E51.** Under a pressed Play the page always says "If Windows asks which app to use, choose your video player."
  Windows asks where no program is set for `.mkv`, and the app does not look whether one is.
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
  its page, so a late one never lands on another page.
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
  question, what was typed, the focus and the place all stay.
- **RP-E60.** What counts for a message is whether its disc asks something at the moment of the click, whatever the
  message said. A disc that asks nothing leads to what the status page has of it, as before this page was there.
- **RP-E61.** The two seconds of SP-E70 hold for what opens a text window, and count from the moment in which it opens.
  The page about a movie can be opened again at once.
- **RP-E62.** A text window opens only as the answer to a press that waits for it: "Answer", also the one for the next
  disc, a message, "Try again", Next and the other ways forward on the page. The app also asks for a document by itself:
  after the job changed, after a new connection, or when an answer was refused because the disc had changed. If that
  document is a show's, the status page opens, where "Answer" stands, and no text window. That can be hours after the
  last press. The page does not say why it went, since there is no sentence for it. A show that is only picked in the
  list is an answer like any other on that page. It stays picked when the document comes again, and is asked for once
  Next is pressed. A movie that is picked still goes along with a document that the app asks for by itself: nothing
  opens for it.

### Sentences that differ from the plan

Where a sentence of the plan is not true in some case, the page has a true one. The plan still has the old ones, and the
design (8.2) the one about a DVD.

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

**Not checked.** No page was drawn, and no screen reader has read one. No real disc was answered this way. Only the
command lines of Play and "Show it in its folder" were tried on a Windows PC.

### The trial of Play

It ran on a real PC on 2026-12-31, with ordinary rights and with the same command lines, before the app could start
them. The owner watched and answered.

| What was tried | What happened |
|---|---|
| A movie of 84 GB on a share, by the server's name | it played |
| The same by the server's number | it played |
| A `.mkv` on the PC's own disk, with a comma, "&", an accent and `%TEMP%` in its path | it played, so Explorer does not replace a `%NAME%` |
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
  app reads it back, and the toolkit tries only once. Then "Copied" is not said, though the path is there (RP-E57).
- The Arabic and Japanese lines in the sample `tracks` are there for the pictures. Today's engine does not send such
  lines.
- Between the document that is asked for last and the moment in which the engine moves the file that is replaced,
  another file can still take its place (RP-E47). The engine compares only the path. That file is moved aside and kept
  as any other one.
- `filed_is_what_the_decision_makes_of_the_answers`, which holds `filed` against the engine's decision, has no two
  tracks for equally many speakers.
- `has_a_row` in `last.rs` repeats a rule of `core`'s `extras_without_a_row`.
- Where the app does not know the document that came, it still asks for it again at news of the job, at most three times
  without a press. The page says the same after each of them.

## What the second half takes over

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
`Last.missing`, "Choose a folder for movies" is `Press::ToFolders`.

**What is to be done**

- The page, the last page, the second question and the line at the top of the status page are drawn. The sample
  `thanks_for_the_answers` has that line with a next disc.
- A button of this page takes only the first click of a series and no held key, as SP-E70 has it for "Answer". The page
  can be drawn anew between two clicks, and then the second one has the new page's number.
- The focus and the scrolling follow RP-R14 and RP-R15. For both the window compares the place, not the page's number:
  the number is a new one also where only a sentence of the page is new.
- `review::samples` is there for tests of `app-model` only. The pictures need it too.
- A field, a list of answers and a list of steps are shared with the set-up. Whichever comes first builds them.
- The button "Choose a folder for movies" leads to the set-up's folder step once that page is there.
- One real disc is answered with Narrator on. It is asked for by name. With it comes a look at whether Explorer's
  processes stay after "Play" and "Show it in its folder".
- A show keeps the text window until the page for shows is built.
