# The app's review page (phase 5a)

Status: approved by the owner on 2026-12-29, with the recommended answer to each of the four points in part 13 (RV-1 to RV-4). Reviewed once by a fresh reader, whose findings are worked in. Nothing is built before a plan is approved. The answers in one place (part 12, item 1) and the page for a movie (item 2) are built. Where they went another way in something larger, this document says so at that place. [The page's notes](../../phase5/app-review.md) have every difference, as rulings that begin with RP.

This is the page on which a user answers what lazymkv could not decide. It belongs to the desktop app (`2026-12-27-tray-app-design.md`, "the app's design" below) and shows the review document of the phase 3 and phase 4 designs, which `lazymkvctl review` prints today. "The spec" is `2026-10-04-lazymkv-design.md`.

All names in the pictures are made up. The pictures show the look, not the last word on sizes.

## 1. Purpose

lazymkv holds a disc when it is not sure. Today the answer is given in a console window, with letters, and with words such as "title t00-00801" and "commentary (dropped)". A stranger's first unsure disc would end there. The page asks the same questions in plain words, one at a time, and says with every answer what happens to the disc.

## 2. What the owner decided

| Decision | When |
|---|---|
| Each answer says what it does (F8 of phase 4's acceptance) | 2026-12-25 |
| The look: a 90s movie theater that meets WCAG 2.2, level AA | 2026-12-27 |
| "Movie", not "film", in everything a user reads (TO-4) | 2026-12-27 |
| The review page is part of release 0.1 (the spec's D26) | 2026-12-29 |
| One question at a time | 2026-12-29 |
| The Play button is part of 0.1, after a trial (RV-1) | 2026-12-29 |
| "Delete this copy" on the review page and the status page (RV-2) | 2026-12-29 |
| What stands under "Done today" can be changed in 0.1 (RV-3) | 2026-12-29 |
| The test with a stranger has a question in it (RV-4) | 2026-12-29 |

## 3. Goals, non-goals and anti-goals

Goals:

- A person who has never heard of a codec answers every question lazymkv can ask, and knows before the last click what will be in the library.
- Everything of the spec's section 11 can be done on the page or from the status page: the movie or show, the videos, the tracks, the folder, a file in the way, playing a video, putting it in the library, deleting, trying again, copying again, and changing a finished one.
- The page and `lazymkvctl review` send the same answer for the same choice, since both use the same code (part 4).
- No answer is lost or used for something the user did not see.

Non-goals:

- A player inside the app; covers and pictures from the internet; answers from the phone (PU-12); correcting a finished movie whose copy is gone (PU-13); the list of older movies (the history page, 5b).
- The order of the sound tracks beyond "play this one first". Today's sheet does not offer it either.
- Several discs on one page.

Anti-goals:

- A question that can be answered only by somebody who knows how lazymkv works.
- An answer that sounds like keeping and drops something.
- A click on Next that decides something the user has not been shown.
- Rules in the app. What a question is, which answers it has and when they fit together is `core`'s.

## 4. Approaches considered

**The layout.**

- *A, one question at a time* (the owner's choice). A list at the left shows all questions, the sign carries the present one, and the last page shows what goes to the library. Same as the set-up. Cost: one more click for a disc with two questions.
- *B, all questions on one page.* Everything at a glance. A disc with many episodes becomes a very long page, and there is little room for explanations.

**Where the rules of the conversation live.** The review document says what is open. The conversation around it is in `lazymkvctl` alone today: the order of the questions, when the document has to be asked for again, that a video left out needs no answers about its tracks, that a new folder makes a file in the way unimportant, how one answer goes for a group of episodes, and who decided (the user, or lazymkv's proposal).

- *A, move it into `core` as one piece without input or output, and let both programs use it* (my call, RC-1). One set of rules. `lazymkvctl`'s own tests hold every line it prints, so they show what the move changed: nothing but the two faults named in part 9. The shared piece holds the questions, their choices, what each does, what is open and what is sent. How they are laid out (one page for a show's episodes, a question about damage, a second confirmation) stays with each program: the piece marks a choice as "has to be confirmed", the page asks, and `lazymkvctl` prints what it prints today. Cost: a pull request that nobody sees.
- *B, write it again in `app-model`.* Quicker to start. But then two programs decide what an answer means, and each later change of the questions has to be made twice. The what-to-keep work alone changed them three times in a week.
- *C, let the engine ask one question after the other.* The engine would hold half-given answers and have to know which client is where. Nothing of that is needed with A.

**The words.**

- *A, the document gets facts beside its sentences, and the page's words are made from the facts in `core`* (my call, RC-2). Today a sentence such as "t00-00801: this title runs 12 min, and TMDb gives 47 min for season 1, episode 1." is one text. The page needs the numbers.
- *B, show today's sentences.* They name title keys, streams and commands to type.
- *C, cut the sentences apart in the app.* Breaks with the first changed word.

**Playing a video** (the owner chose A: part 13, RV-1).

- *A, a button that opens the file in the user's own player.*
- *B, only show where the file is*, as today's sheet does.
- *C, a player in the app.* A large part of its own, with licences for the picture and sound formats of its own.

## 5. The page

![One question, with two subtitle tracks](2026-12-29-app-review-page/review-subtitles.svg)

### 5.1 How it is opened

- "Answer" on the status page, for one disc. This is the one function of the app's design (its part 14). It takes the job.
- A click on a Windows message, if its disc asks something at that moment. *Changed 2026-12-30, with the plan:* what the message said does not count, since a disc can have a question by the time of the click, or none any more. Where it asks nothing, the status page opens at what it has of that disc (RP-E60).
- "Change something" at a movie or show under "Done today" (part 8.4, RV-3).

The page is about one disc, so it is not in the bar at the top. The bar keeps "Status" lit, and "Back to the status" stands above the list at the left (RC-3).

### 5.2 Its parts

- **The list at the left** names every question in the order of part 6, with "Answered", "Now" or "Next", and ends with "Look it over". A question that was answered can be opened again. One that was not reached yet can't. In a narrow window the list stands above the question, as in the set-up. A new question then begins at its sign, at the top of what is seen, so that nobody has to scroll past the list each time. The list is above it (RP-E64).
- **The sign** has the movie's or show's name with "question 2 of 3" in the small line, and the question in the large one. While the name is not known, the small line has the disc's own name, as the drive gave it.
- **One or two sentences** say what lazymkv found and why it asks.
- **The answers.** Each starts with what happens: "Keep it", "Leave it out", "Use this folder". The reason or the meaning comes after that.
- **"Your answer"** says the choice in one sentence before Next is pressed.
- **Back, Answer later, Next.** On the first question "Delete this copy" (8.1) stands in the place of Back, so that a disc that nobody can name has a way out.

### 5.3 What is chosen already

Where lazymkv has a proposal or something stands, it is chosen already and carries "lazymkv's guess". Where it has none, nothing is chosen, and Next says at the question what is missing. A question that asks for a yes to something that may be bad (a damaged copy, a movie that is too short, a file that is replaced) never has a choice made already (RC-4).

lazymkv records who decided, since a later rip of the disc treats a user's word and a proposal differently (KP3-E1). Next on an untouched question counts as the proposal, as Enter does today. A click on the choice counts as the user's word, also when it was the chosen one. One exception: "Keep it as it is" (6.5) sends nothing.

The page asks for the plain document, which has the open questions only. "Change something else" (8.4) asks for the full one (`all`).

### 5.4 Leaving and coming back

- Nothing is sent before the last page. "Answer later" and closing the window keep the answers in the app's memory until the app ends. They are not written to a file, since they can hold the names of movies and are quickly given again (RC-5).
- If the job changed meanwhile, the page asks for the document again. Answers stay where the question, its choices and what is proposed are the same. The page says: "Something changed on this disc. 1 question is new."
- A disc can also go on without an answer: when another disc of the same movie or show is put in the library, lazymkv may know the folder now. The page then says "lazymkv found the answer itself." and leads back to the status. *Since 2026-12-30 the status page says it, with another sentence (part 7).*
- The page asks for a document when it is opened, after an answer that needs a new one, and when the job changed; never while somebody types. While it waits it says "One moment". The engine works on at most eight such requests at a time; if it refuses for that reason, the page asks once more after a few seconds by itself.
- If somebody answered the disc in another place, the page says "This disc was answered already." and leads back to the status. *Here too the status page says it (part 7).*
- While lazymkv is not running, the page stays, its buttons are off, and the sentence of the app's design (its part 7.3) stands above.

## 6. The questions

*Added 2026-12-30:* every sentence of the page as it is now is in [the page's words](../../phase5/review-words.md), which is made from the program, and in [the app's words around the questions](../../phase5/app-review-words.md), which a test compares with the program. A sentence there that differs from one here takes its place; the pull request that changed it showed the owner both.

The order is the document's: which movie or show, which folder, which episodes or versions, sound, subtitles, a file in the way, a damaged copy. A disc gets only the questions that are open. A disc can wait without any: lazymkv is then only less sure than it wants to be. The page opens "Look it over" at once and says "lazymkv was not sure enough to do this by itself. Please look it over." "Video" is the page's word for what the disc and today's sheet call a title, since a title is a name to most people. The videos are numbered from 1 in the document's order, and the length stands with each (RC-6).

### 6.1 Which movie or show is this?

![Which movie is this?](2026-12-29-app-review-page/review-which-movie.svg)

When: `identity_unknown`, `identity_ambiguous`.

- The list of what TMDb gave: name, year, "Movie" or "TV show". Notes where they hold: "You added a disc of this show last", "Found by the disc's label". "Look it up" opens its page on TMDb in the browser. A screen reader says "Look it up: Seven Quiet Kettles, 1994, in your browser" for it. The words that are seen are in that name, or nobody could press the button by saying them (WCAG 2.5.3, RP-E69).
- **Search** with a field and a button. The field takes a name, or the address of a page on themoviedb.org. Up to ten results take the list's place. If TMDb does not answer, the page says so at the field and keeps the list.
- "None of these" has no choice of its own. Under the list stands: "lazymkv takes names from TMDb. If it is not there, answer later. Anyone can add it on themoviedb.org."

After Next the page asks the engine for the document again, built for this movie or show, which may take a few seconds. The questions after it can change, and the list says so. Today the new document still carries the old movie's name, paths and "already there" question; part 9 changes that. Two things are then said on the same page before it goes on:

- The disc is too short for the movie: "This disc holds 1 h 46 min of a movie that runs 2 h 59 min. It may be one of two discs."
- The disc was copied as the other kind, and videos of the right length were not copied: "lazymkv took this disc for a movie and did not copy 5 videos that could be episodes." The answers: **Go on with what was copied.** / **Delete this copy and remember the show.** "Put the disc in again, and lazymkv copies the episodes." The second is today's `r`. A movie has the same two answers where the disc was copied as a show and videos stayed on it that could be the movie. *Corrected 2026-12-30 (RF-E27):* where a longer video was not copied for any other reason, there is no such answer, since lazymkv would copy the same videos again. The page then only says so at the video (6.4): "Another video on this disc is long enough to be the movie, but lazymkv did not copy it."

On a disc that was copied whole, the movie or show is always sent with the answer, also when it is lazymkv's guess that the user left as it is. Without it the engine asks the same question again after it took the videos. `lazymkvctl` does that for shows only today.

### 6.2 Which episodes are these?

![Which episodes are these?](2026-12-29-app-review-page/review-episodes.svg)

When: `tv_unmapped`, `episode_unlisted`, `episode_misnumbered`, `episode_length_off`, or a show chosen in 6.1.

One page, not three questions, since a user looks at the videos to answer all of it (RC-7):

- **Season**, with where it came from ("from the disc's name"). 0 stands for the specials.
- **First episode on this disc.** It has the number lazymkv would start with, and a change numbers the rows anew. Where lazymkv does not know it (a disc 2 or later whose earlier discs it has not seen), the field is empty, the rows have no numbers, and a line says "Look at the list on the box, or play video 1." It can stay empty, and then each number is typed. The field is there only while the numbers are proposals.
- **A row for each video**: Play, its length, the number, TMDb's name for that number, and what does not fit. "Leave it out" is a choice in the row, and "An extra" where extras are kept.

A change of the season or the first episode asks the engine again and fills the rows. Numbers the user typed stay.

A number can also be `12-13` for two episodes in one video and `s2e5` for another season. A hint under the rows says so. Two videos with the same episode are a problem at both rows. A number that TMDb does not list is taken, with "TMDb has no episode 14 in this season, so the file gets no episode name."

What the four reasons add:

| Reason | At the row |
|---|---|
| `tv_unmapped` | nothing; the numbers are proposals |
| `episode_misnumbered` | "The disc list calls this episode 1, but its name, "The Long Way Home", belongs to episode 11." The fitting number is proposed |
| `episode_length_off` | "This video runs 12 min. Episode 1 should run 47 min." The number stands but has to be confirmed (5.3) |
| `episode_unlisted` | "TMDb has no episode 14 in this season." The number stands but has to be confirmed |

Videos that lazymkv proposes to leave out are named above the rows: "2 videos look like extras, and 1 plays several episodes in a row. lazymkv would leave them out."

### 6.3 Which folder should it go in?

When: `folder_found`.

- "Your library already has a folder that looks like this one." An answer for each folder: **Use "Seven Quiet Kettles (1994)".** With a note where lazymkv uses it for something else.
- **Make a new folder,** with its name.
- A picked folder that is gone: "The folder "…" is not in your library any more. Does it have its old name back?" **Look again.** / **Make a new folder.** / a folder of the list. "Look again" is today's approval without an answer, and counts as an answer here.
- If the list can't be shown at all, there is no question. "Look it over" says "lazymkv looks for the folder in your library again.", and its button works.
- Under the answers: "lazymkv remembers this for the movie" (or "for the show").

The only folder of a list is proposed, unless it is used for something else or a picked one is gone. That is today's rule for Enter.

### 6.4 Which version do you want?

When: `title_ambiguous`, `multiple_features`, `unnamed_cut`, `film_too_short`, two videos with one name, or a disc that was copied whole and has to be told what to take.

A card for each video: length, chapters, how far it is from TMDb's length ("fits", "14 min longer"), Play, and

- **This is the movie.**
- **This is another version of it, called** and a field with the usual names to pick from (Extended Cut, Director's Cut, Theatrical Cut).
- **Leave it out.**

Several videos can be kept, each version with a name of its own. Two with the same name, or none at all, is a problem at the cards. A choice of "Leave it out" takes the questions about that video's tracks off the list.

A video can stand in the list without choices: one that is not in the copy, or was never taken from it. Its card says so.

**A disc that was copied whole** can offer many videos. There every video starts as "Leave it out", but for the one lazymkv would take, if it has one. That is what the engine does with a video nobody named. If nothing is kept, Next says "Choose the video that is the movie."

`film_too_short` with another video on the disc that is long enough to be the movie is the question above, with the sentence "Video 1 runs 1 h 46 min, and the movie runs 2 h 59 min. Video 3 is long enough." Without one, it is another question on the sign: "Is this the whole movie?", with the two lengths, and the answers **Yes, use it as it is.** / **It is another movie,** which opens 6.1. Today's sheet needs a second command for that.

Two versions can't both be "the movie", and at least one video has to be kept.

Where videos of the disc are kept as extras, one line says so: "3 extras go beside the movie. They need no answer."

### 6.5 Which sound track is the movie's?

When: `original_language_missing`, `no_wanted_audio`, `audio_reference_unclear`, `commentary_detected`, `remembered_streams_differ`.

A card for each track. Where the document marks tracks as in doubt (a possible commentary), only these stand open, and the others stand below, folded, as "The other 4 sound tracks", each with what becomes of it. They can be changed too. The other reasons mark no track, since they are about the choice as a whole. There all tracks of the question stand open. A card has the language, for how many speakers it is, what lazymkv thinks of it, Play, and

| The user reads | The word that is sent |
|---|---|
| **Keep it.** It is the movie's sound. | `keep` |
| **Keep it as it is.** It is a commentary, music only, or a voice for blind viewers, not the movie's own sound. *Only for a track that is kept as one of these, and then chosen already* | nothing |
| **Keep it and play it first.** | `default` |
| **Keep it as a commentary.** People talk about the movie. *Only where the user keeps commentaries* | `commentary` |
| **Leave it out.** It is a commentary: people talk about the movie. *Only where they are left out* | `commentary` |
| **Leave it out.** For any other reason. *The line only beside the one above* | `drop` |

"Keep it as it is" is a line of its own because `keep`, when a user picks it for such a track, turns the track into the movie's own sound.

The document says for each track which of the two `commentary` means (`commentary_stays`). This settles F8's first point, and its second in part: with the choices on what to keep, the word can now keep a track and name it.

A video that would be left without a sound track of its own is refused at the question, in the words "Keep at least one sound track with the movie's own sound." Only one track can play first; choosing another moves the mark.

Where lazymkv could not finish a check, the page says that and not that something is wrong with the disc: "lazymkv did not compare the sound tracks, so one of them could be there twice."

### 6.6 Which subtitles are the movie's?

When: `subtitle_ambiguous`, `remembered_streams_differ`.

As 6.5, with three lines from each track, taken at the same moments of the movie, and the number of its lines. If a track could not be read, the card says so in place of the lines.

| The user reads | The word that is sent |
|---|---|
| **Keep it** as the usual subtitles. | `regular` |
| **Keep it** as subtitles for the deaf and hard of hearing. | `sdh` |
| **Keep it** only for the parts where people speak another language. | `forced` |
| **Keep it** as further subtitles. *Only for a track that stands as such* | `special`, `further` |
| **Keep it as a commentary.** / **Leave it out.** It is a commentary. *One of the two, as for sound* | `commentary` |
| **Leave it out.** For any other reason. *As for sound* | `drop` |

**A group of episodes** with the same tracks is asked once, for sound and for subtitles: "These 6 episodes have the same tracks. Your answer goes for all of them." A button "Answer for each episode" makes a question of each.

### 6.7 There is already a file with this name

When: `path_collision`.

The card has the file that is there: its name, its size and its date. "Which one do you want?"

- **Both.** "The new one gets a 2 in its name: Seven Quiet Kettles (1994) - 2160p 2."
- **The new one.** "The old file is moved aside and kept until 5 January, then deleted." Next asks once more: "Replace the file that is there?" with "Replace it" and "Go back". The engine itself does not ask, so the page must.
- **The old one.** For a disc with one video this is "Delete this copy" (8.1). Where a disc has several, only this video is left out, and the others go to the library.

"The new one" is not offered where the name already carries such a number; that is today's rule. If nothing is at the place any more, there is no question, and "Look it over" says "lazymkv tries again to put it there."

An answer that moves the file leads to another place: another movie, folder, version, season or episode. This question then leaves the list. The engine looks at the new place when it puts the file there, and asks again if that is taken too. `lazymkvctl` drops the question for a new folder only; that is the second fault of part 9.

### 6.8 The copy may be damaged

When: `copy_hash_errors`, `verify_failed`, `read_errors`.

For a disc that was copied whole and whose videos are not chosen yet, this is a sentence on 6.4 and no question: accepting it there would have no effect, and lazymkv asks once it has taken the videos. In every other case today's sheet shows it, and any approval accepts it. The page makes it a question (RC-8): what happened in one sentence, Play, and

- **Use it anyway.** "It may skip or stop in places."
- **Delete this copy.** "Clean the disc and put it in again, and lazymkv copies it once more." This opens 8.1.

### 6.9 There is no folder for movies yet

When the job has no library folder of its kind and none is set. The page says so on "Look it over" with a button to the folder step of the set-up. After that, "Put it in my library" works. An approval takes the folder that is set by then, as today. *Added 2026-12-31 (RP-E78):* until the set-up has that step, the sentence stands there without the button.

## 7. Look it over

![The last page](2026-12-29-app-review-page/review-look-it-over.svg)

The last page says what will happen, one block for each video that is kept:

- the name and the year, the version or the episode, and the folder;
- the sound tracks and subtitles that are in it, in the order a player lists them, and which plays first;
- what is left out, in one line. It has numbers only, "1 sound track and 4 subtitle tracks", where the picture also groups them by language (2026-12-30, with the plan);
- a file that is replaced, with a mark.

Two cases have a sentence in place of the tracks (2026-12-30, with the plan). Where lazymkv has not judged a video's tracks yet, since the user picked another movie or keeps a video that it wanted to leave out: "lazymkv chooses the sound and the subtitles by itself, and asks if it is not sure." And where the user left out the sound track that played first and chose no other: "lazymkv chooses which sound track plays first."

"Change" at each line opens its question. Then **Put it in my library**, "Answer later" and "Delete this copy".

- For a disc that was copied whole, the button says "Go on", with "lazymkv takes these videos from the copy now. It may ask about their sound or subtitles after that."
- lazymkv remembers the answers for this disc. One line says so.
- The button is off while something is still open that would only make lazymkv hold the disc again: no movie or show, no folder of the list, two videos with one name, a file in the way, no library folder. The line names what is missing and leads there. `lazymkvctl` says this today; the engine alone would take such an answer and hold the disc once more.
- While the engine works on the answer (it may have to ask TMDb), the button is off and says "One moment".
- Then the status page opens, with "Thank you. lazymkv goes on with Seven Quiet Kettles." at its top, which a screen reader is told once. *Changed 2026-12-31 (RP-E56):* the line stays until another page is shown, the window is closed, the word about another disc takes its place, or this disc asks again. It does not promise more, since a new question can come up (a new movie can already be in the library, for example). If the disc comes back, the page says "One more question about Seven Quiet Kettles". If another disc waits, a button beside the line offers "Answer the next one: Marmalade Station". The same line says "The copy of Seven Quiet Kettles is deleted." after a deletion. It says "Seven Quiet Kettles needs no answer any more." where the disc was answered in another place or lazymkv went on by itself, in place of the two sentences in 5.4. The app can't tell which of the two happened.

The exact name of the file is shown only where the document has it. After a new movie, folder or version was chosen it is not known in the app, and the page then shows the parts it knows and no path (RC-9).

## 8. The other actions

### 8.1 Delete this copy

*Changed 2026-12-30, with the plan:* the second question is no dialog. It takes the page's own place, with its two buttons, and "Keep it" has the focus. So it has room for all it says in a small window and with large text, and nothing lies over anything. The question before a file is replaced (6.7) is made the same way, with "Go back" in the place of "Keep it". Where this part and RC-10 say "dialog", that is meant.

`discard`. A dialog says: "Delete the copy of Seven Quiet Kettles? This frees 61.2 GB. To have the movie, you need to put the disc in again and copy it once more." The size comes from `discard_preview`. If it is not known, the sentence leaves it out. If files were moved aside for this disc and are still kept, it says how many: "2 older files that lazymkv moved aside stay until 5 January." The buttons are "Delete" and "Keep it", and the focus is on "Keep it". Today's typed word is not needed: the button names what it does, and the dialog is a second step (RC-10).

With a movie or show to remember (6.1) the dialog adds: "lazymkv remembers that this disc is the show Marmalade Station."

The status page uses the same words (RV-2). Its design said "Set aside" before (TC-12), which sounds like keeping.

### 8.2 Play

"Play video 1" opens the file of the staging folder in the program Windows uses for such files.

- It is started with the user's ordinary rights, as links are (`platform::open_link`), never with the app's raised ones.
- The path comes only from the engine's document. It is opened only if it is a whole path that ends in `.mkv` (a finished copy) or `.m2ts` (a video of a disc that was copied whole). Anything else is refused.
- *Added 2026-12-31 (RP-E49):* before the app starts Explorer, it looks whether the file is there. For a file that is gone Explorer opens some other folder and says nothing. Only the answer "not found" stops it, and the page then says "lazymkv could not open the file." With any other error Explorer still tries, since the user can have a login to the share that the app lacks. The same goes for "Show it in its folder".
- A DVD that was copied whole has no Play button while its videos are not chosen, since that copy is one image file. The page says "These videos can be played once lazymkv has taken them from the copy." It does not name the DVD, since the document does not say that the disc is one. Until then the lengths have to do.
- The app cannot see whether the player opened. So under the button stands from the first click on: "If Windows asks which app to use, choose your video player." (RP-E51), and below it "Did the video not open? The file is here:", with the path, "Copy" and "Show it in its folder". It does not say "Nothing opened?", since Windows may open something else. Another player can be used that way too. *Added 2026-12-31 (RP-E80):* where the app could not open the file, only the path stands there, with the two buttons.
- Where it is sure, the card of a track says how to find it: "In your player this is sound track 2."

Tried on a real PC on 2026-12-31, before the app could start the player itself. A movie of 84 GB on a share played, and so did a `.mkv` with special signs in its path and a `.m2ts` as in a copy of a whole disc. No program was set for these files there, so Windows asked which one to use. "Show it in its folder" opened the right folder each time, but Explorer does not mark the file in a folder that it shows for the first time (RP-E52). [The notes](../../phase5/app-review.md#the-trial-of-play) have all of it.

Still not verified: whether a player with ordinary rights reaches the share when only lazymkv was given its login, and any other player than Windows Media Player Legacy.

### 8.3 Try again, copy it again

Both are on the status page already (the app's design, 8.1). The review page has them only where they are the way out: "Copy it again" where a finished movie cannot be changed any more.

### 8.4 Change something

`refinalise`, for a movie or show that is in the library while its copy is still kept. It is the same page. In place of the open questions, the list at the left names everything that can be changed, all marked "As it is": the movie, the folder, the versions or episodes, the sound, the subtitles. The user opens what is wrong, and "Look it over" shows only what changes. Its button says "Change it".

- A line says what it costs: "lazymkv writes all 6 episodes again. This takes a while." (F9)
- If nothing was changed, the button is off, with "You have not changed anything."
- If the copy is gone, the page says so, with the day where lazymkv knows it, and offers "Copy it again". If the folder for unfinished copies does not answer, it says that instead, with "Try again".

The same list is behind "Change something else" on a disc that waits, for a wrong choice that lazymkv did not ask about (`--all` today).

## 9. What `core` and the engine have to learn

All of these are additions. `v` stays 1, the document's format stays, and an old `lazymkvctl` can still read it.

| What | Why |
|---|---|
| `core::review_flow`: takes a document; gives the questions in their order, each with its choices, what each does, and what is chosen already; takes an answer or refuses it with a named problem; says when the document has to be asked for again and with what; takes the new one and says which answers stayed; lists what would hold the disc again; and gives the request's payload with who decided. The movie or show of a disc that was copied whole is always part of the payload (6.1) | part 4 |
| `lazymkvctl review` uses it. What it prints changes in two places, each a fault of today: it no longer asks about a file in the way of the movie that was just replaced by another, nor about one that a new episode, season or version has moved away from. *Built with three more:* it starts again when the job was decided again meanwhile, it sends the movie of a disc that was copied whole, and it says "movie" where it said "film" | one set of rules |
| the document says for which movie or show, season and first episode it was built. For another movie than the job's it leaves out the old one's paths and files in the way | the old movie's paths are shown for the new one today, until a folder is answered |
| facts beside each sentence of a point: which reason, which video, and its numbers and names. The same for a track (language, speakers, number of lines, what lazymkv made of it and why) and for why a finished job can't be changed | the page's words |
| `core::review_words`: the page's sentences from the facts. Every reason, every answer and every problem has one, held by a test that goes through all of them | one place for words, readable as one list (TO-6) |
| a `stamp` in the document: a short text that changes whenever the job is decided again, its state changes, or an answer to it is taken. `review_action` and `discard` take it as an optional field. If it is not the job's present one, the engine refuses and saves nothing | 9.1 |
| beside the text of a refusal a `code` and the place it is about (the question or the video), for `review`, `review_action`, `identity_search`, `discard` and `rip_again` | the texts name commands and title keys. The page has its own sentence for each code and shows it at the place; it shows the text only for a code it does not know |
| `answered` in the job's line of the status, from the moment an answer is taken until the job goes on | an answered disc can wait for its turn, and still reads as held. The status page then says "Answered. It goes on in a moment." in place of "Answer" |
| for each video a plain list of all its tracks and what becomes of each and why, also of those that no question is about (subtitles in other languages are in no document today) | "Left out" in part 7, the folded list in 6.5 |
| the disc's own name; the name a second file would get; the day until which files that were moved aside are kept | 5.2, 6.7, 8.1 |
| a track's place in the staged file, if it can be known for sure | "In your player this is sound track 2" |

### 9.1 The stamp

Today a sheet is answered within minutes in one window. The page may stay open for hours, and the disc can be answered elsewhere, decided again and held again for another reason. An approval accepts every reason the job has at that moment (T34-E14 and the phase 3 design's part 6.4), also one the user never saw. The engine already refuses answers that do not fit the job's present document, but answers that still fit go through. Two more cases end the same way: an answer that equals what lazymkv had decided is not sent at all, so it is lost if lazymkv has decided otherwise since; and two programs can answer the same disc one after the other, where the later one wins. With the stamp the engine refuses all of these. For an answer that came second, the refusal has a code of its own, and the page says "This disc was answered already." In every other case it asks for the document again (5.4). `lazymkvctl` sends the stamp as well; who asks for the sheet anew there can still correct an answer while the disc waits for its turn, as today. A program that sends none is treated as today. The phase 3 design says that an approval covers "those the sheet showed"; with the stamp this becomes true.

### 9.2 Changes to the questions that are on their way

The design covers the questions as they are after these:

| Change | State on 2026-12-29 | What the page takes from it |
|---|---|---|
| krcm0209/lazymkv#135, the library folder | in main | 6.3 |
| krcm0209/lazymkv#132, skipped passes | in main | more sentences for 6.5 and 6.6: what the disc's menu says of the main track, and what nobody measured. Tracks of such a pass are in doubt |
| krcm0209/lazymkv#134, a DVD's play-all | open | the second half of the line above the rows in 6.2 |
| the extras (`claude/keep-choices-6-extras`) | being built | "An extra" in 6.2, the line in 6.4, and a video of the disc that was not copied and can't take a number |

So the work on `core` starts after they are in main. If one of them comes later, its new fact has no sentence yet, and the test of `review_words` fails until it has one.

## 10. Using it without a mouse, and without seeing it

The app's design (its part 5.2) holds here. In addition:

- When a question opens, the focus goes to the sign, which reads "Question 2 of 3. Which subtitles are the movie's?".
- The answers of one track are one group with the track's name, so a screen reader says the track with its answers. *Built:* it says "Second track, English", as it is seen, since a number could be taken for the player's (RP-E33).
- Choosing an answer changes nothing else on the page but "Your answer". That line is not announced by itself; it is read on the way to Next.
- The rows of 6.2 are a table with headings. Each field has a name of its own, such as "Episode number for video 3, 47 minutes".
- A problem stands at its field, and Next leads to the first one (3.3.1, 3.3.3).
- There is no time limit. If the disc changed meanwhile, the answers that still fit stay (2.2.1).
- Everything can be looked over and changed before it is sent, and deleting asks once more (3.3.4).
- Subtitle lines can be in any script, also from right to left, and Windows' fonts stand in for letters ours lack.

**Private things.** The lines of subtitles and the names of movies are never written to a log, a message or a report by the app. The pictures of a build for trying out hold made-up ones only.

## 11. Testing

| Layer | Where it runs | What it proves |
|---|---|---|
| `core::review_flow` | CI on three systems | the order; what each answer opens and closes; who decided; groups; a new document in the middle; every request passes `core`'s own check |
| `lazymkvctl review`'s tests, changed only for the two faults of part 9 | CI on three systems | the move into `core` changed no other line and no other request |
| `core::review_words` | CI on three systems | a sentence for every reason, answer and problem; no title key, stream number, command or "film" in any of them |
| the engine's tests | CI on three systems | an old stamp is refused and nothing is saved; the page's requests are taken by a real engine with fake shares |
| `app-model` | CI on three systems | each question's page from made-up documents; leaving and coming back; the disc answered elsewhere; the engine gone |
| `ui` | CI on Windows | each question at 1280, 640 and 320 px and at double scale; everything by keyboard; role and name of each control |

By hand: with Narrator, one movie and one show from "Answer" to "Put it in my library".

On the mini PC, asked for by name: the Play button (8.2), and one real disc that waits, answered on the page by the owner.

The test with a stranger (the app's design, 13.5) comes after this page (RV-4).

## 12. The pull requests

Each has its own plan, and none starts before this design and its plan are approved. In the app's design this is number 5 of the list.

1. **The answers in one place.** Part 9, without the app. After krcm0209/lazymkv#132, krcm0209/lazymkv#134 and the extras are in main, since all of them change the same files. It can run beside the app's status page and set-up.
2. **The page for a movie.** 6.1 and 6.3 to 6.9, 7, 8.1, and 8.2 with its trial on the mini PC first. After 1 and after the status page. A disc with a show still opens today's sheet, and so does a show that is chosen in 6.1; it is then chosen once more there. No release lies between 2 and 3.
3. **The page for a show, and changes to finished ones.** 6.2, groups, 8.4. After 2. From here on nothing in the app opens a console window for a question about a disc.

## 13. The owner's points

The owner answered all four on 2026-12-29 as recommended ("Approve as recommended").

- **RV-1. The Play button.** Should it be part of 0.1? *Recommended: yes. "Which of these is episode 3?" often can't be answered without watching. If the trial shows that players can't open the files on a usual PC, the page keeps the path and "Show it in its folder", and you hear about it before the page is built.*
- **RV-2. "Delete this copy" in place of "Set aside".** The status page's design says "Set aside" for the same action, which deletes the copy. *Recommended: "Delete this copy" on both pages.*
- **RV-3. Changing a finished movie, already in 0.1.** Only for what the status page shows under "Done today": everything since midnight, and at least the last two. Older ones come with the history page in 5b; until then `lazymkvctl review` does it. *Recommended: yes. A wrong episode is mostly noticed the same evening, and the page is nearly the same.*
- **RV-4. The test with a stranger has a question in it.** *Recommended: yes. The disc for the test is chosen so that lazymkv has to ask at least once. Otherwise this page is never tried by a stranger before the release.*

As with the set-up and the status page, you read all the page's texts as one list before its pull requests are merged (TO-6).

## 14. The designer's calls, for the owner to check

- **RC-1.** The rules of the conversation move from `lazymkvctl` into `core`, and both programs use them.
- **RC-2.** The document gets facts beside its sentences, and the page has words of its own, made in `core`. The terminal's sheet keeps its sentences.
- **RC-3.** The page is not in the bar at the top.
- **RC-4.** A proposal is chosen already and marked as lazymkv's guess. What may be bad is never chosen already.
- **RC-5.** Answers that are not sent yet live in the app's memory only.
- **RC-6.** "Video 1" and its length for a title of the disc.
- **RC-7.** Season, first episode and numbers are one question.
- **RC-8.** A damaged copy is a question of its own.
- **RC-9.** No path is shown that the app would have to guess.
- **RC-10.** Deleting takes a dialog with two buttons, not a typed word.
- **RC-11.** The engine refuses an answer to a document that is out of date.
- **RC-12.** "The old one" leaves out only the video in question where the disc has others.
- **RC-13.** The thanks promises no more than that lazymkv goes on.
- **RC-14.** An answered disc that still waits for its turn is shown as answered on the status page.
- **RC-15.** On a disc that was copied whole, a video nobody touched is left out.

## 15. What this changes in other documents

| Document | Change |
|---|---|
| The spec, section 11 | "Preview" (the Play button). *Done with the page for a movie.* The stamp; who decided is `core::review_flow`'s. *Done with the first pull request* |
| The spec, section 13 | the preview that opens a player goes from 5b to 5a (RV-1). *Done with this design* |
| The spec, 4.5 | `stamp`, `code`. *Done with the first pull request* |
| The app's design, 8.1 and TC-12 | "Delete this copy" (RV-2) and "Change something" under "Done today" (RV-3). *Done with this design* |
| The app's design, 10 | a message about a disc that asks something opens this page. *Done with the page for a movie* |
| The app's design, 8.1 | "Answered. It goes on in a moment." (RC-14). *Built with the status page, said there with the page for a movie* |
| The app's design, 13.5 and 15 | a question in the test (RV-4); the three pull requests. *Done with this design* |
| The app's design, 14 | the page is not in the bar. *Done with the page for a movie* |
| The phase 3 design, 6 | the document's facts and stamp. *Done with the first pull request* |

What is not marked as done changes with the pull request that builds it, not before.

## 16. What is verified, and what is not yet

Read in the code of main `f14484e7`: the questions, their order and their answers (`core::review_doc`, `core::review_tv`, `ctl::review_cmd`); that an approval has no protection against an outdated sheet, and that a second answer is merged with the first while the disc waits for its turn; that `review` takes a first episode at any time; that the engine answers a review on a thread of its own and refuses when too many run; that a link is opened with ordinary rights.

What of 8.2 was tried on a real PC stands there.

Not verified: the rest of 8.2; the page with a real disc and with a screen reader (the list is in [the notes](../../phase5/app-review.md#for-the-real-disc)); whether a track's place in the staged file is known for sure; how long the document takes when the share is slow, and how large it gets for a disc with very many tracks (about 1 MB at most by estimate).
