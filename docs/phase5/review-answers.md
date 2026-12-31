# Phase 5a: the review's answers in one place

These are the notes of the first pull request for the desktop app's review page. The
[design](../superpowers/specs/2026-12-29-app-review-page-design.md) is "the design", the
[plan](../superpowers/plans/2026-12-29-review-answers-in-one-place.md) is "the plan". The owner approved the plan on
2026-12-30. It has two halves, each with its own pull request:

- **1a, the document and the engine**: krcm0209/lazymkv#154.
- **1b, the conversation and the words**: krcm0209/lazymkv#162. The questions are one piece in `core`
  (`core::review_flow`) that the page and `lazymkvctl` both use, and the page's sentences are written
  (`core::review_words`, [all of them](review-words.md)).

No page is built in either half. What a user of `lazymkvctl` sees changes in the things listed below.

## What changed for a user of lazymkvctl

With the first half:

- An answer to a sheet that is no longer the disc's is refused, and nothing is saved. The refusal says whether the disc
  was answered already or whether it changed.
- A sheet for another movie or show than the one lazymkv had in mind no longer shows the old one's paths, nor the file
  in the way of the old one.
- A named season moves the episodes that the sheet only suggests. An episode whose number stands keeps its season, its
  path and its question.
- A library that can't be seen for a moment, or that stops answering, no longer makes the sheet say that the file in the
  way is gone, and no longer holds the sheet for good.
- After a whole-disc copy, a second answer that asked TMDb is refused when the first one has its place for the drive
  meanwhile. Before, it was reported as taken and then partly ignored.
- When the file with the disc's earlier answers can't be read, the sheet is refused with the reason. Before, only the
  approval was.

With the second half:

- If the disc was decided again while the user answered, `lazymkvctl review` says so, sends nothing, and starts again
  with the present sheet. Answers given in one line are refused with the advice to run the command again. If somebody
  else answered the disc meanwhile, it says so and ends.
- It no longer asks about a file in the way that a new movie, folder, version, season or episode has moved away from.
- For a disc that was copied whole, a movie is sent with the answer too, as a show was before. The engine takes the
  job's own movie without asking TMDb again, so a TMDb that does not answer stops no approval.
- It says "movie" where it said "film". The sentences are at the end of these notes.

## The stamp

Each review document has a `stamp`. The answers and a discard bring it back, and the engine compares it with the one the
disc would get now. It is `answers-decision`, two short hashes:

- **answers**: the bytes of the job's `review.json`, and whether an answer waits for its turn.
- **decision**: the job's state, plan, titles, files in the way and notes. The time of the last write is not in it, nor
  the note that recordings wait to be copied, since the sheet never shows either.

If the first half differs, the refusal is "answered already"; if only the second differs, "the disc changed". A disc
that was decided again with the same result keeps its stamp, also over a restart of the engine. An approval that asks
TMDb is compared a second time when TMDb has answered. Nothing is compared for a program that sends no stamp.

`answered` in a job's line of the status is true from the moment an answer is taken until the disc goes on, or until the
answer turns out not to be savable. It is also true of a disc that nobody answered, once the folder that a user named
for another disc of the same movie or show set it free. A held disc that waits for its turn can still be corrected in
that time: the sheet is asked for anew and answered again. After a whole-disc copy that ends when the disc has its place
and waits only for the drive.

## Refusals

A refusal of an answer keeps its text. Beside it stand `code`, what is wrong in one word, and `about`, the question or
the video it is about. The page puts the sentence at that place. A word that a program does not know reads as `other`.
These have a text alone: an error of a program, such as a key that does not exist; a file that cannot be read or
written; an answer about a video of a whole-disc copy that was not taken out of the copy; and the refusals of `retry`
and `cancel`, but for a disc that lazymkv does not know.

| Kind | Codes |
|---|---|
| The disc went on, or can't be answered now | `answered_already`, `out_of_date`, `busy`, `no_job`, `not_waiting`, `step_running`, `not_saved`, `nothing_changed`, `copy_gone`, `folder_silent`, `library_folder` |
| Which movie or show | `tmdb_silent`, `tmdb_unknown`, `needs_a_name`, `nothing_to_remember`, `not_an_identity`, `other_kind` |
| An answer that does not fit the sheet | `not_on_sheet`, `not_a_choice`, `twice`, `folder_not_in_list`, `version_needs_name`, `same_name`, `needs_an_answer`, `not_copied` |
| What would be left | `nothing_kept`, `no_sound`, `two_first`, `no_movie_yet`, `tracks_later` |
| Episodes | `not_an_episode`, `not_a_season`, `not_a_first`, `needs_an_episode`, `needs_a_season`, `same_episode`, `other_season` |

The engine still names the first problem only. The list with a comment for each is `crates/core/src/refusal.rs`.

## The new fields of the document

`v` of the pipe stays 1. Every field is optional and left out when it is empty, so an older program reads the document
as before. The sentences, items, reasons and their order changed only where the first part of these notes says so.

| Field | What it holds |
|---|---|
| `built_for`, `disc_name` | for which movie or show, season and first episode the sheet was made; the disc's own name |
| `facts` of a point | what each sentence says, as values, so that the app can say it in its own words (`review_facts.rs`) |
| `tracks` of a title | every sound and subtitle track, what became of it and why, its place in the finished file (`order`) and in the copied file (`place`). `role` of subtitles that are left out for their kind alone says which kind they are |
| `not_changeable` | why nothing of a filed disc can be changed any more |
| `second_path`, `file` of a file in the way | the name a second file would get; the size and date of the file that is there |
| `aside_until_unix` | until when a file that is replaced is kept. Left out when such files are kept for 0 days. The answer to `discard_preview` has it too; for 0 days that one gives the present time |

- A fact or a track's word that a program does not know reads as `other`; the rest of the document stays readable. An
  unknown review *reason* still makes the document unreadable, as before.
- An empty `tracks` means that the video was not judged, not that it has no tracks.
- `place` is there only when every track of the finished copy matched the scan, also when the copy failed its check for
  its length or its chapters. A disc that was copied whole never has it.
- Once the library has answered, all looks at the files in the way of one sheet share one time limit, 30 seconds. What
  was read before stays, the rest is left out, and the sheet comes.
- Names in facts and `disc_name` are raw, as TMDb, the library or the disc have them. Whoever shows one cleans it.

The largest sheet of the tests, 50 titles with 40 tracks each, is 1,491,170 bytes. The limit of a line is 4,194,304.
Without the facts and the tracks it is 1,157,520.

## Rulings made while building

The plan's own rulings are RF-R1 to RF-R20.

| Ruling | What it says |
|---|---|
| RF-E1 | The order of the new fields has no meaning |
| RF-E2 | Facts and tracks are read piece by piece, and what is unknown reads as `other` |
| RF-E3 | The plan's table of codes counts, not its list of files |
| RF-E4 | The draft pull request opens after Task 2, and each later task is pushed when it is built |
| RF-E5 | An extra that was left out and is named has the code `not_copied`; a label that does not exist has none |
| RF-E6 | A `review.json` that cannot be read refuses the sheet, a stamped answer and a stamped discard |
| RF-E7 | A correction is refused while an approval waits for the drive after a whole copy, and so is a second change of a filed disc |
| RF-E8 | A disc that another disc's folder answer set free counts as answered |
| RF-E9, RF-E10 | The notes are in the stamp, but for the one that recordings wait to be copied |
| RF-E11 | Another season moves a title only when its number is a suggestion |
| RF-E12, RF-E14 | On a sheet for another movie or show no fact speaks of the old one. `lazymkvctl` still prints what TMDb lists for the old show |
| RF-E13 | Every reason is a fact too, beside the more exact one. The page says only one of them |
| RF-E15 | A longer video that was not copied is named by its number on the disc, since it is not on the sheet |
| RF-E16 | A track has its place in the finished file, and a kept subtitle track says whether the rules chose it |
| RF-E17 | An unknown review reason stays an error, since the app and the engine come in one installer |
| RF-E18 | One time limit for all looks at the files in the way of one sheet. Finding the folder of another movie or show has its own |
| RF-E19 | No `place` for a disc that was copied whole, also not for a title that is extracted later |
| RF-E20 | A disc that keeps both files already is offered the next free number |
| RF-E21 | `place` asks that the tracks matched, not that the whole check passed |
| RF-E22 | A correction that asked TMDb is refused when the first answer has its place for the drive meanwhile |
| RF-E23 | A silent TMDb is known by its code only, no longer by its text |
| RF-E24 | An answer about a file in the way whose video goes elsewhere is taken and not sent, without a refusal |
| RF-E25, RF-E29 | Numbers that the user typed stay when another show is picked: the season, the first episode and the videos' numbers. The question about the episodes then counts as new, so that the user looks at them again |
| RF-E26, RF-E30 | `lazymkvctl` offers what it did before, also where the page will do more: `r` only where videos stayed on the disc, no favourite after a whole copy, and no two tracks that play first |
| RF-E31 | Words about a title that the same command leaves out are not sent any more: its tracks and its group's label. Nor is a season beside a movie. Nothing filed changes by it |
| RF-E27 | "Delete this copy and remember" stands only where the disc was copied as the other kind and videos stayed on it. Elsewhere lazymkv would copy the same videos again. This corrects the design's part 6.1 |
| RF-E28 | After a whole copy a video starts as the movie only where lazymkv has a favourite: its own proposal, else the only candidate, else the only one with TMDb's length. Otherwise all start as left out, and the page asks |
| RF-E32 | A folder or season typed as `01` is named as `1` |
| RF-E33 | The page with all sentences is made by the tests, so no made-up disc is in the released program |
| RF-E34 | Days are written out; two episodes are "1 and 2"; where lazymkv proposes numbers, it "is not sure" and does not say that it "does not know" |
| RF-E35 | An approved sentence that can be untrue gives way to a true one, and the owner is shown both. One that is only a matter of taste stays |
| RF-E36, RF-E37 | `says` gives all sentences of a question, each once and with the video it stands at. `notes` gives those of the last page that belong to no question |
| RF-E40 | The plan's own movie is not fetched from TMDb again when it stands in an answer and the job has its record. This amends T43-E32 |
| RF-E41 | An answer that has to be chosen and is not is in `missing`, so that no page approves a damaged copy that nobody said yes to |

## The tests

GitHub's runs of 2026-12-30 passed. The first half's, for afbfd1d1, had 8,771 tests on Ubuntu and 9,012 on Windows. The
second half's, for 8d540fb0, had 9,065 and 9,348. The commits after it change two wordings and add one test. A pull
request's run has no macOS job ([docs/ci.md](../ci.md)). On a Mac the tests of the changed crates ran
while this was built. Nothing here was tried on the mini PC or with a real disc.

## What the page's own pull requests have to know

- A question that stays open for hours must not cost the page its connection to the engine. That gets a test from the
  start.
- `missing` comes before `approval`, which refuses less. `missing` is empty for a copy that the answers delete.
- "The old one" deletes the copy where no other video is kept, also when a later answer leaves the last other one out.
  Its `confirm` is false, so before it sends anything the page asks by `deletes()`.
- `deletes()` comes before `wants()`. The sheet that `wants()` asks for can drop the click on "Delete this copy and
  remember".
- To be built with the page: `missing` counts an answer that was only passed with Next. For a movie that is too short
  and for a doubtful number that is not enough, so there `By::Proposal` counts as no answer.
- To be built with the page: "Delete this copy and remember" goes when the movie or show that its words name changes
  (`shown_identity`), not only when the answer does (`identity`). Today, after a new sheet or a step back, the words can
  name the list's one while `remembers()` and `discard()` have the job's own. The dialog names what `remembers()` has.
- After a copy of the whole disc the movie or show has to be in the answers, also where the sheet does not ask for it.
  The page then calls `accept("identity")` itself.
- `Renewed.new` can name a question that has an answer: something new is said there.
- `refusal` takes the place that a refusal is about, since "needs an answer" has other words at each.
- A sentence of `says` with a video stands at that video's row, and under the sign where the question has no such row.
- `track` says what the job decided. On a sheet for another movie or show, and after an answer about the track, that is
  not what will be filed, and the page must not show it as such.
- `about` can name something that the sheet does not show. The sentence then stands without a place.
- `built_for.first` can name an episode that no video uses.
- To list the tracks as a player does, take the kept ones and sort them by `order`. A left-out sound track that the user
  keeps goes before the commentary with the same number. The order of two of them is the rules', and no number says it.
- A subtitle track that was left out has no number of lines.
- `discard_preview` gives the present time for files that are kept for 0 days. The dialog about deleting a copy would
  say that they stay until today.
- These sentences of the sheet have no fact, since the page does not need them: the proposal from TMDb's running time,
  how many videos could be episodes, and how many discs have the numbers that are taken.
- These words are not written yet: the buttons, the hints beside the fields, the lines about the search and about the
  season, "lazymkv remembers this for the movie", most of "Look it over", and the dialogs of the design's part 8.
- Parts that the set-up uses too (a text field, a list of answers, a switch, a list of steps) are built by whichever
  of the two comes first.

## Later work

- `lazymkvctl` prints on a sheet for another show what TMDb lists for the old one (RF-E12).
- "Play this one first" on a kept sound track can move it behind another one, although it plays first. It needs three
  sound tracks of the movie's own and simpler copies kept. Older than this work.
- The number that a left-out sound track would get can be one too small when a commentary and its simpler copy are both
  kept.
- "Answered. It goes on in a moment." is the app's sentence for an answered disc (RC-14 of the design). It is not
  built yet. The wait can be long while another disc is worked on, so the words go to the owner with the second half's
  list.
- For a group of episodes, the sentence about the subtitle tracks in doubt counts those of the first episode only, since
  episodes with other tracks in doubt still form one group.
- A `lazymkvctl` of this version with an older engine ends when TMDb does not answer a search, where it would ask again.
  Both are installed together.

## Approved sentences of the page that changed

The owner had approved the sentences on the left, in the design or in this work's plan. While they were built, each
turned out to be untrue or unclear in some case (RF-E35). All sentences of the page are in
[review-words.md](review-words.md).

| Approved | Now | Why |
|---|---|---|
| lazymkv took this disc for a movie and copied 2 of 7 videos. | lazymkv took this disc for a movie and did not copy 5 videos that could be episodes. | lazymkv only knows how many it left on the disc |
| This disc has a longer video that was not copied. | Another video on this disc is long enough to be the movie, but lazymkv did not copy it. | The design had two sentences for this; this one is exact |
| Several videos look alike, or the likeliest one is much longer or shorter than the movie. | lazymkv can't tell which video is the movie. Several look alike, or the best match is much longer or shorter than the movie. | It did not say what the matter is |
| lazymkv does not know which episodes these videos are. | Where it proposes numbers: lazymkv is not sure which episodes these videos are. On a movie: lazymkv took this disc for a show, so it does not know which video is the movie. | Untrue in these two cases; elsewhere it is as approved |
| The disc has no sound in the movie's original language. | lazymkv found no sound in the movie's original language that is the movie's own. | A commentary in that language can be there |
| The disc's menu points to another sound track as the main one. | The disc's menu calls some sound tracks a commentary or a track for blind viewers. So lazymkv is not sure which one is the movie's own. | The menu names no main track |
| One track does not say its language. It is kept, since it may be the right one. | No sound track is marked with a language you want. One does not say its language. It is kept, since it may be the right one. | It did not say that no track has the language |
| It is a commentary, music only, or a voice for blind viewers, not the movie's own sound. | One of three: It is a commentary, not the movie's own sound. It has only the music, not the movie's own sound. It is a track for blind viewers, not the movie's own sound. | lazymkv knows which one it is |
| Two subtitle tracks do not say the same. lazymkv can't tell which one goes with the movie. | As approved where it compared two. Elsewhere: lazymkv can't tell what this subtitle track is for. (Or: one of these, some of these, each of these.) | Untrue where nothing was compared |
| lazymkv tries again to put it there. | The file that was in the way is gone. lazymkv tries again to put the movie there. The second sentence is left out where your answers can still change the folder or the name. | "It" stood for nothing |
| Kept until 5 January, then deleted. | As approved. Where you set lazymkv to keep nothing: deleted soon after. | There is no day to name |
| Two videos have the same name. Give each version its own. | As approved for two versions. Where two are the movie: Only one video can be the movie. Give each other version its own name. Where one is the movie: A version called "Theatrical Cut" gets the same file name as the movie. Give it another name. | It did not fit these two cases |
| Choose the video that is the movie. | As approved until one is chosen. Then: Say what each video is, or leave it out. | A movie was chosen already |
| TMDb has no episode 14 in this season, so the file gets no episode name. | As approved, but only for a number that you typed. | A number from the disc list can have a name |
| TMDb does not have that one. | TMDb has no movie or show with that address or number. | "That one" stood for nothing |

The owner changed two wordings themself (2026-12-30): "Leave it out." says "For any other reason." where another "Leave
it out." with "It is a commentary" stands beside it, and "for the parts in another language only" is now "only for the
parts where people speak another language". The design's drawing of the subtitles still has the old words, and so do
the set-up's questions about what to keep.

## The words of the terminal's sheet

The second half says "movie" where `lazymkvctl review` said "film". No other word changed. `…` stands for a part of a
sentence that did not change.

| Before | After |
|---|---|
| lazymkv could not tell which film this disc holds. Neither the disc's name nor the film databases named it. | lazymkv could not tell which movie this disc holds. Neither the disc's name nor the movie databases named it. |
| lazymkv is not sure which film this disc holds. More than one film fits what it read, … | lazymkv is not sure which movie this disc holds. More than one movie fits what it read, … |
| lazymkv cannot tell which title on the disc is the film. … far from the film's length. | lazymkv cannot tell which title on the disc is the movie. … far from the movie's length. |
| this disc holds far less than the whole film. … | this disc holds far less than the whole movie. … |
| the disc holds more than one title that looks like the film, … | the disc holds more than one title that looks like the movie, … |
| one title looks like another cut of the film, … | one title looks like another cut of the movie, … |
| the film's original language is wanted, … | the movie's original language is wanted, … |
| the track that sounds most like the film … which one is the film's own soundtrack. | the track that sounds most like the movie … which one is the movie's own soundtrack. |
| one track sounds like people talking over the film, … | one track sounds like people talking over the movie, … |
| … which one carries the film's dialogue. | … which one carries the movie's dialogue. |
| nothing is open here, and the film can still be changed. | nothing is open here, and the movie can still be changed. |
| The disc was copied whole. Say which title is the film. … | The disc was copied whole. Say which title is the movie. … |
| Which film (the label on the sheet) | Which movie |
| Titles … would be filed as one file. Say which is the film, … | Titles … would be filed as one file. Say which is the movie, … |
| dropped: its timing does not follow the film's dialogue, … | dropped: its timing does not follow the movie's dialogue, … |
| dropped: it covers only part of the film | dropped: it covers only part of the movie |
| the answers leave no title to file: at least one title must be the film or a named cut | the answers leave no title to file: at least one title must be the movie or a named cut |
| job … has no title that is the film yet. … | job … has no title that is the movie yet. … |
| job …: the answers mix film roles and episodes. A disc is filed as a film or as a show. | job …: the answers mix movie roles and episodes. A disc is filed as a movie or as a show. |
| job …: a show's titles take episode numbers, not film roles. | job …: a show's titles take episode numbers, not movie roles. |
| job …: a film's titles take film roles, not episode numbers. | job …: a movie's titles take movie roles, not episode numbers. |
| f the film (a title's question) | f the movie |
| the film (a title's row, `As it stands:` and the answers) | the movie |
| the film? (a title's row) | the movie? |
| film (a row of the identity's list and `As it stands:`) | movie |
| Which film or show is this? … | Which movie or show is this? … |
| Found for this film: … | Found for this movie: … |
| Title … fits it and is suggested as the film; … | Title … fits it and is suggested as the movie; … |
| TMDb gives this film … min. … | TMDb gives this movie … min. … |
| If the film is a title that was not ripped, discard the job and remember the film: the disc is then planned as a film when you put it in again. | If the movie is a title that was not ripped, discard the job and remember the movie: the disc is then planned as a movie when you put it in again. |
| TMDb has … one film / … films called "…" | TMDb has … one movie / … movies called "…" |
| Which film or show (the label on the sheet) | Which movie or show |
| The scan lists … not ripped, because the disc was planned as a film. … | The scan lists … not ripped, because the disc was planned as a movie. … |
| … and files this film there. Type replace to go on, … | … and files this movie there. Type replace to go on, … |
| … r discard it and remember the film (the last question) | … r discard it and remember the movie |
| If this disc holds another film, press Ctrl+C and run: … | If this disc holds another movie, press Ctrl+C and run: … |
| … planned as a film. (after a discard) | … planned as a movie. |
| … can mean another film. It is now: … | … can mean another movie. It is now: … |
|   the film: … (in `Your answers:`) |   the movie: … |
| Not answered: which title is the film. Nothing is extracted until it is answered. | Not answered: which title is the movie. Nothing is extracted until it is answered. |
| which title is the film (named as not answered) | which title is the movie |
| which film this is (named as not answered) | which movie this is |
| "identity" for the film (in the help for `--answer`) | "identity" for the movie |

Two lines still say "film". The status page's branch changes them:

- "This disc holds … of a film that runs …. It may be one of two discs."
- "The title filed as the film runs …, and the film runs …. Another title on this disc is long enough to be the film."

### New in the terminal

| Sentence | When |
|---|---|
| This job changed while you were answering, so nothing was sent. Here are its questions as they are now. | The job was decided again after its sheet was made |
| This job changed while you were answering, so nothing was sent. | The same, when the new sheet can't be fetched |
| Run the same command again to answer the sheet as it is now. | The same, for answers given in one line |
| job … was answered already | New with the first half: somebody else answered the disc |
| job … changed since this sheet was made; ask for it again | New with the first half: the engine's refusal of an old sheet |
