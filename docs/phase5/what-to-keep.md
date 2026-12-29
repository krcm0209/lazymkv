# What to keep: the user's choices

These are the notes of the choices of what is kept (spec D24 and 13.1), for the owner and for whoever builds the next
pull request of the set. The design is `docs/superpowers/specs/2026-12-27-what-to-keep-design.md` ("the design"); each
pull request has its own plan in `docs/superpowers/plans/`. "Ruling" means a decision with its reason and its cost if it
is wrong.

## Pull request 1: the sound rules

Branch `claude/keep-choices-plan-8a430d`; the plan is `docs/superpowers/plans/2026-12-27-keep-1-sound-rules.md`. The
owner approved it on 2026-12-27 with all recommended answers.

### What it changes

Nothing that is kept or asked changes for anyone yet. The sound rule of spec 8.6 now reads a set of answers,
`keep::Answers`. Today's rules are one such set, `Answers::before_choices`, and it is the only one the app uses until
pull request 3 asks the questions. With it every recorded title is decided as before (see "The proof").

One thing in the file does change today (KP1-R9). `mkvmerge` now writes the commentary flag and the flag for blind
viewers on every sound track, yes or no. A track that the disc marks as a commentary and that the user kept by hand is
written with "no", since that word says it is the film's own sound. Before, MakeMKV's own flag stayed.

What the rule can do with other answers:

- **Kinds.** Commentaries, sound for blind viewers, music alone, picture in picture, simpler copies and a second copy of
  the same track are each kept or left out. A track of two kinds is left out when one of them is.
- **Languages.** The film's own language, any list of languages, or every language, and which one comes first.
- **One track for each language**, or all of them. The one that stays is the one that plays first.
- **What a kept track is called.** "Commentary (Dolby Digital 2.0)", "Audio description (…)", "Music only (…)", "Music
  and effects (…)", "Picture in picture (…)". Such a track stands after the film's own sound, is never the default, and
  a commentary and a description carry `mkvmerge`'s flag for it.
- **What is asked.** Only what can change the file. Someone who keeps every kind is not asked whether a track is a
  commentary; the note stays on the sheet.
- **The disc's menu** says what a track is; the answer says whether it stays (`marked` is the new outcome).

Every reason for leaving a sound track out now names the choice behind it, or says why it is no matter of taste
(`AudioDrop::choice`).

### Rulings

The plan's own rulings KP1-R1 to KP1-R10 stand in the plan, with their cost. The owner approved the plan with them.
These were made while it was built. The owner has not ruled on them yet.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| KP1-E4 | The order in which languages stand on the disc counts the left-out tracks too, so leaving out one track cannot reorder languages. | A language whose first track is left out stands earlier than its first kept track would put it. |
| KP1-E5 | Reasons that the rule never writes count as facts, not as choices. | Nothing: they cannot occur. |
| KP1-E7 | The user's word "commentary" on a simpler copy makes it a commentary, no longer a copy. | Such a copy stays when copies are left out and commentaries kept. |
| KP1-E8 | A simpler copy that is itself marked stands behind its track and is named by the mark. | One odd name. |
| KP1-E9 | The note that no English sound is kept is written only when English is a chosen language. A kept commentary is no English sound. | A note is missing that nobody asked about. |
| KP1-E10 | The film's own sound is never "the same track twice" beside a kept commentary or the like. Else the film's sound could be left out as a copy of a track marked as something else. | One track more stays. |
| KP1-E11 | The track that "one for each language" would keep stands first in its language also when all tracks are kept. Else a suspected commentary could be what plays first. The user's own order still wins. | Two tracks change places. |
| KP1-E12 | "The same track twice" holds across languages, as the design says. With "one for each language", a track that stands under two languages can then go under both names, when a better one stands in the first of them. KP1-E22 takes the film's main sound out of this. | A dub is missing on such a disc, without a question. |
| KP1-E13 | A track that is the film's sound only by the user's "keep" is not what others are measured against while there is another. Else an added commentary could swap a real dub for a suspected one. | A marked track that is in truth the film's sound is measured against its neighbour. |
| KP1-E14 | "Keep" adds a track and takes no other one's place. Leaving a track out without a word is worse than asking once more. | One track more stays, or one question more. |
| KP1-E15 | The two notes about a better lossless track do not name a track that is doubted or only added. | A note is missing. |
| KP1-E16 | The menu's word on a track with the same packets as the main sound counts as its word on the main sound, and is asked about. Else the menu alone could cost the film its best sound without a question. | Such a disc is held once more. |
| KP1-E17 | The menu's doubt about the main sound is asked about also when a kind the menu names is left out. | One question more on a disc whose menu calls the film's own sound a description for blind viewers. |
| KP1-E18 | Any word of the user on a track with the main sound's packets settles what the menu says of it. Else a second rip of such a disc would ask again. | One question fewer after the user has answered. |
| KP1-E20 | A track that is suspected, or that the user only added, does not play first in the file while a clear one is there. The film would else start with people talking over it, on an ordinary disc: a foreign film whose only English track is a commentary. The user's own order still wins. | Someone who wants English first hears the film's own language first where a real English dub is wrongly suspected. |
| KP1-E21 | With every language kept, the film's own language comes right after the first one, then the disc's order. The design had the disc's order alone, so a dub could play before the film's own sound only because of its place. | Two languages change places. |
| KP1-E22 | The track that others are measured against is never left out as the same track twice. | One track more stays. |
| KP1-E23 | A simpler copy of a commentary is called and flagged as a commentary too, however lazymkv knows it. | One name says more than it should. |
| KP1-E24 | "One for each language" cannot tell two dubs of one language apart. It is a known limit (below), not built round. | Such a dub is left out without a word. |

KP1-E1, E2, E3, E6 and E19 were about how the work was done (folder names, a wider proof, a test that only CI can run,
tests added to a later task, two reviews at once) and leave nothing in the code.

### The proof

Every recorded title and plan of the owner's evidence was decided twice, by a build of `main` at 369d069e and by this
branch at 54dc4a2e (the commits after it change comments and documents only). The 307 results are the same, byte for
byte:

| What was decided | How many |
|---|---|
| A job's decision, with its settings, its film, its remembered file and the owner's answers | 52 |
| The same without what belongs to the job | 43 |
| With a menu map | 52 |
| With the text read from the subtitles | 11 |
| A disc's plan | 23 |
| With a made-up word of the user on the sound tracks: keep, commentary, drop | 126 |

Tests on the Mac: the whole of `lazymkv-core` (2582 + 1 + 6) and the `mkvmerge` tests of `lazymkv-tools`. No old
expected value of today's rules changed. All other tests run in CI.

### Known limits

- "One for each language" goes by the language code. Discs give the Spanish of Spain and of Latin America the same code,
  and Mandarin and Cantonese too. Of two such dubs the better ranked one stays.
- With all tracks and all commentaries kept, the sound is normally not measured (KO-5 of the design). Then nothing
  suspects a commentary that no mark names, and KP1-E20 cannot help: when it is the only track in the user's first
  language, it plays first.
- No recorded disc was decided with other answers. The tests of other answers use made-up titles.
- `crates/fake-tools` (layer 2: the real `mkvmerge` and the two new flags) runs only in CI.

### What the next pull requests take from this one

- Pull request 3 gives the answers (done, below). Until then nothing but tests used other answers than today's.
- `would_leave_none` can now happen: the menu names the only track in a chosen language. The job is held with
  `no_wanted_audio`, without a note, and the sheet's sentence for that reason does not fit a track that is listed as
  kept. Pull request 3 writes the sentences that depend on an answer.
- Pull request 3 also makes the place in the user's "keep" optional. One case then needs a look: the only clear track in
  front has a place further back, and a suspected track moves up in front of another clear one. Today every "keep" has a
  place, and the sheet cannot make this case.
- A simpler copy of a commentary has the kind `commentary` in the decision, so the document no longer says that it is a
  copy.
- Pull request 4 measures by `tracks::audio::reference`, which gives the same track before and after the measuring.

## Pull request 2: subtitles and titles

Branch `claude/keep-choices-2-subtitles`, built on pull request 1's branch; the plan is
`docs/superpowers/plans/2026-12-27-keep-2-subtitles-and-titles.md`. The owner approved it on 2026-12-27 with both
recommended answers: several unexplained tracks of one language all bear that language's name, and a long title that
does not look like a version is left out with a note.

### What it changes

Nothing that is kept or asked changes for anyone yet: the app still uses `Answers::before_choices` only. One word
changes in what is stored (KP2-R9). When the user calls a subtitle a commentary, the answer and the remembered file now
say `commentary`, where they said `drop`. The track is left out as before. An older build refuses such a file.

What the rules can do with other answers:

- **Subtitle languages.** None, any list, or every language. The first one leads, then the list's or the disc's order.
  English keeps all the rules of spec 8.7. In every other language only an empty track or a mark leaves a track out.
- **Kinds.** Ordinary subtitles, those for the deaf, those for the parts in another language, special ones (commentary,
  trivia) and further ones are each kept or left out. A language never loses its only dialogue by such an answer.
- **What a kept track is called.** "German", "German (SDH)", "German (Forced)", "English (Commentary)", "English
  (Other)". The last two stand at the end and are never the default.
- **What is asked.** `subtitle_ambiguous` holds a job only when the kinds in doubt are treated differently.
- **Variants of a cut.** The one with sound for blind viewers takes the plain one's place when that sound is kept and it
  has every track of the plain one. Of variants for other languages, the one with the most chosen languages is ripped.
- **Versions of the film.** Every version, the longest, or the cinema version. The answer settles only between versions
  that a label or TheDiscDB names; where only the structure speaks, lazymkv asks as before. On a Blu-ray it now finds
  versions that are more than 10% shorter too, by the clips they share with the longest title.

A new note, `title_left_out`, names what an answer leaves out: a version, a variant that has chosen sound the ripped one
lacks, a part of the film, and, with every version wanted, a long title that does not look like one.

Every reason for leaving out a subtitle or a title names the choice behind it (`SubtitleDrop::choice`,
`keep::titles::TitleRow`).

### Rulings

KP2-R1 to KP2-R10 stand in the plan, with their cost. KP2-E17 narrows KP2-R10. These were made while it was built. The
owner has not ruled on them yet.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| KP2-E2 | With subtitles in every language the first one is the user's first subtitle language, then the disc's order. KP1-E21 (the film's own language second) is about what plays first and does not hold here. | Two languages change places in a menu. |
| KP2-E4 | A name that the public list writes with a comma stands in its usual order: "South Ndebele", "North Ndebele", "Southern Sotho". | Three names. |
| KP2-E5 | A track in another language that TheDiscDB calls dialogue is ordinary "by description". | One word in the document. |
| KP2-E6 | A track without a language is kept with every answer but "no subtitles". | One track more in the file. |
| KP2-E7 | The text reading makes a track a "commentary" only by its verdict "commentary or trivia". What it calls partial or not English is "Other". | A name. |
| KP2-E8 | A track without a language that the text calls not English is asked about, unless no answer keeps it. | One question more. |
| KP2-E9 | A text verdict that is itself unsure is asked about when the kinds it leaves open are treated differently. | One question more. |
| KP2-E10 | An empty track never counts as "the other kind", so it cannot push out real subtitles. | An empty track beside the real one. |
| KP2-E11 | A variant that TheDiscDB lists as something other than the film may still take its cut's place, since its own label says what it is. | A variant is taken that TheDiscDB calls an extra. |
| KP2-E12 | A title taken in another one's place has none of TheDiscDB's track descriptions, which belong to the title it names. | A commentary known only from TheDiscDB is asked about or kept. |
| KP2-E13 | When every kind is kept, a track the disc tags English but whose text reads otherwise stays as "English", unasked. Nothing is lost. | A track with a wrong name. |
| KP2-E14 | The only dialogue of a language stays unasked when TheDiscDB calls it dialogue and the text a commentary, with "for the deaf only" and special subtitles left out. | A commentary stays as "English". |
| KP2-E15 | Where TheDiscDB lists only the variant for blind viewers and the disc has the plain one too, both are planned and lazymkv asks, as today. | One title too many in a question. |
| KP2-E16 | A track that the user drops, calls a commentary or keeps in another role is no longer "the other kind", so the one left out for its kind comes back. Else a correction could cost a film its only dialogue. | One track more. |
| KP2-E17 | An item title of TheDiscDB names a version only if the words right behind the film's title name an edition. A number or a Roman numeral among them, "Part", or words without an edition mean another film, and lazymkv asks. So do words before the film's title that name no edition. KP2-R10 alone would have left out "Red Door 2 (Extended Cut)" beside "Red Door". | One question more. |
| KP2-E18 | A record of TheDiscDB that lists two films stops the settling also when the labels named the titles. | One question more. |
| KP2-E19 | With "every version" or "the cinema version", a play-all of the film and short extras, beside the film itself, is asked about as another cut. The job is held either way. Both are ripped, but a film of one clip counts as a part of the play-all, as today. | A misleading word in a question. |
| KP2-E20 | A main movie of TheDiscDB without a name is left out only for one that TheDiscDB's own item title names. A label alone is not enough: lazymkv asks. | One question more. |
| KP2-E21 | A title counts as one of several in a row, and so as no version, only when the longest title itself is the play-all. A play-all of the extras says nothing about the film. | On a disc of episodes that someone calls a film, an episode is taken for a version. The job is held anyway. |
| KP2-E22 | The only dialogue track of a language is not asked about for being ordinary or for the deaf, since it stays either way (the design's 9.3). The note stays. | A track with a wrong name, unasked. |

KP2-E1 and E3 were about how the work was done and leave nothing in the code.

### The measurement behind the versions

Made on 2026-12-27 over TheDiscDB's records of 2,150 Blu-ray and Ultra HD discs. No shorter title has a share of common
clips between none and one third, and no extra shares several clips. So one quarter is the limit (KP2-R1). 44 titles
that are the film share no clip with the longest one, beside 330 extras: clips cannot tell those apart. The table is in
the plan. The effect of KP2-E17 on the records was not counted: it can only add questions.

### The proof

Every recorded title and plan of the owner's evidence was decided twice, by a build of pull request 1's branch with
`main` merged in (e3bd50ca) and by this branch at 08ab9f7d (the commits after it change documents only). The 381 results
are the same, byte for byte:

| What was decided | How many |
|---|---|
| A job's decision, with its settings, its film, its remembered file and the owner's answers | 52 |
| The same without what belongs to the job | 43 |
| With a menu map | 52 |
| With the text read from the subtitles | 11 |
| A disc's plan | 23 |
| With a made-up word of the user on every subtitle track but the first: commentary, drop, forced, regular | 200 |

Tests on the Mac: the whole of `lazymkv-core` (2679 + 1 + 6) and the `review_cmd` tests of `lazymkv-ctl` (133). No old
expected value of today's rules changed, but for the stored word "commentary". All other tests run in CI.

### Known limits

- In a language that is not English nothing but a mark tells a commentary from the dialogue. All its unmarked tracks are
  kept under one name. Beside a marked track for the deaf, an unmarked commentary counts as the ordinary one, so "for
  the deaf only" and "ordinary only" can choose wrongly there (KP2-R4).
- Shorter versions are looked for only where neither TheDiscDB nor a label names the film. On a disc where one of them
  does, a shorter version that it does not list is left out without a word, as today.
- A shorter version that shares no clip with the longest title is taken for an extra. On a DVD no shorter version is
  found at all.
- A real version is left out as a part of a play-all when the longest title consists wholly of other listed titles of 15
  to 120 minutes and the version is a stretch of it. lazymkv then asks, but not where TheDiscDB calls the disc a film:
  there only the note says so.
- "Red Door Returns Extended Cut" counts as a version of "Red Door", since nothing tells "Returns" from "Ultimate".
- Under TheDiscDB, the note on a version that is left out does not name chosen sound that only another variant of that
  version has.
- Two dialogue tracks of one language that are both empty both stay. A text verdict's note can say "the counts drop it"
  of a track that an answer keeps.
- No recorded disc was decided with other answers. The tests of other answers use made-up discs.

### What the next pull requests take from this one

- `title_left_out` is on no sheet and in no summary, as `unlisted_label_cut` today. The design promises the user a note,
  so pull request 3 shows both.
- A note "so title 1 is kept" can stand beside a plan whose titles a review or a remembered disc assigned. Pull request
  3 leaves it out there.
- Pull request 3 writes who decided an entry of a remembered file. These cases wait for it: a `drop` that only the rules
  wrote keeps a track out after a correction; a track in a language not chosen that is called a commentary leaves the
  sheet; and a commentary known by a mark reads later as if the user had said so.
- On the sheet, "commentary (dropped)" is wrong where the track may stay. An answer "drop" for a track that is left out
  already is not stored, although it can matter once the other kind comes back (KP2-E16).
- Pull request 4 tells a track that nobody measured from an empty one, and counts in other languages.
- Pull request 6 gives the TV rules the answers, and the extras.

## Pull request 3: the questions

Branch `claude/keep-choices-3-questions`; the plan is `docs/superpowers/plans/2026-12-27-keep-3-questions.md`. The owner
approved it on 2026-12-27 with both recommended answers: one proof over the owner's recordings, and what lazymkv
remembers of discs ripped before counts as lazymkv's own work. On 2026-12-28 the owner read every question on the
stand-in run of `lazymkvctl keep ask` and left the texts as they are (KO-8).

### What it changes

- **The settings have a group `keep`** with one answer for each of twenty keys. A fresh installation has none, and so
  has every installation that is updated: its questions are open. `prefer_most_channels` and `original_language_first`
  are gone. `keep_tuning_evidence` is off unless it is turned on. `setup_done` says that the set-up is finished.
- **No new disc starts while a question is open.** It is listed in the snapshot and the `overview` (`discs_waiting`,
  `keep_open`), one notification is sent for each insertion, and the last answer starts it. A job that is held, waits
  for its disc or is being filed goes on: it has its own `settings.json`.
- **`lazymkvctl keep`** says back what is kept, `keep ask` asks the questions page by page, `keep set` changes single
  answers. No answer is marked, recommended or filled in. A question that is skipped stays open.
- **A job with the group is decided by the answers** it was started with. A job from before keeps the rules from before,
  byte for byte.
- **A review records what was asked and what was named**, and a remembered disc says who decided each entry: the user or
  the rules. After a changed answer only the user's own entries stay.
- **The sheet** says what becomes of a commentary, shows both notes on titles that are left out, and lists the reason
  behind an answer. `review --all` also lists sound tracks in languages that were not chosen.
- **No title is filed without the movie's own sound** by an approval (KC-9). The refusal names the way out.

### Rulings

KP3-R1 to KP3-R16 stand in the plan, with their cost. KP3-R7 has changed since: what it sends as a second snapshot now
comes as `overview` (EP-E16 in [the desktop app's notes](app-engine.md)). The rulings below were made while it was
built. The owner has not ruled on them yet.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| KP3-E3 | "The movie's own language" is offered under "What plays first" only where it can be kept, as every other language is. | An answer is missing that would be refused anyway. |
| KP3-E4 | The list of what is left out ends with "Where lazymkv is not sure what a track is, the track stays in or lazymkv asks you." Outside English an unmarked track stays whatever the answer. | One sentence too many. |
| KP3-E5 | With one track for each language, "the other ordinary tracks in the same language" are left out, since kept commentaries are tracks in that language too. | A word. |
| KP3-E6 | Six more texts say what the rules do: both kinds of dialogue subtitles by language, music and effects, the copy that is deleted soon with `retention_days` 0, the small second picture's sound, the parts in another language. | Words. |
| KP3-E8 | A job whose own `settings.json` is missing is refused, not decided by rules nobody picked. | A job with a lost file has to be ripped again. |
| KP3-E9 | `{"setup_done": null}` leaves the earlier value. | Nothing: true and false still work. |
| KP3-E10 | The self-test passes an unset `tuning_root` while evidence is off. | One row. |
| KP3-E11 | Approving a question without a word is an answer too, and is remembered. | A bare approval is asked again at the next rip. |
| KP3-E12 | `named` says only who decided. A word in it that contradicts the answer is not refused. | One more check. |
| KP3-E13 | A list of titles from before that the plan took stays without a mark, so that a later answer on versions counts. | A list picked by hand before this change is planned again under a changed answer. |
| KP3-E14, E21 | A doubt about subtitles is settled when every kept track of it, or of its dialogue group, has an entry. The question names the kept track of the group when none of its own is kept. | A doubt whose left-out track was the right one is not asked again after one approval. |
| KP3-E15 | A `default` behind the first place in a file without marks is the user's word: the rules never wrote it there. | One track plays first where the new answers would choose another. |
| KP3-E16 | Sound that the rules left out as not first, or as a second copy, gets no entry. Else it could not come back. | A lower confidence there. |
| KP3-E17 | The word "default" of this job's review counts before the remembered file's. | The older one wins, as for jobs from before. |
| KP3-E18 | Two more sentences for a title without wanted sound: a track without a language, and several of them. | Words. |
| KP3-E19 | The refusal of KC-9 has a second form for a title with only a special track, and speaks of "not wanted" only where another title is left. | Words. |
| KP3-E22 | Two rare holds about subtitles name no track. An approval settles the next rip; a changed answer asks once more. | One approval more. |
| KP3-E23 | A disc that was approved is settled for its subtitles while the answers are the same, unless the new job answers about them. A bare approval is recorded also when the question named no track. | A doubt that only a newer rule sees is not asked for such a disc, as before. |
| KP3-E24 | KC-9 has no exception. The sound in other languages is on the sheet with `--all`, and the refusal says so. An earlier ruling (KP3-E20) let such an answer pass; it could file a movie with only commentaries. | The user runs the command once more. |
| KP3-E25 | A track that the sheet shows as kept, and that the user leaves so, counts as the movie's own sound. So it was before. | See "Known limits", the disc with two commentaries. |
| KP3-E27 | With a `settings.json` that does not read, `lazymkvctl keep` says so and asks nothing. | Nothing. |
| KP3-E28 | When the save after `keep ask` fails, the answers are printed as one `keep set` line. | One line too many. |
| KP3-E29 | `keep set` and `keep ask` say back what is saved also while other questions are open. | Some lines too many. |
| KP3-E30 | Three texts were untrue or unclear: how many questions follow, that no new disc starts before, and "every ordinary track of them". | Words. |
| KP3-E31 | Two orders of the chosen languages that decide the same for every movie count as the same answers when a remembered file is read. Else "English, own" in place of "own, English" would throw the user's earlier words away. | Nothing: the decision is the same. |
| KP3-E32 | Three texts say what the rules do: a very rough track does not play first for its speakers alone, "or lazymkv asks you" at two more kinds, and a player may show the subtitles for the parts in another language. | Words. |
| KP3-E33 | `lazymkvctl keep`, `keep ask` and `keep set` say that no disc starts while `setup_done` is not on, and how to set it. | One line too many. |
| KP3-E34 | A second approval of a job that waits for its turn is judged together with the first one. Two approvals could else file a movie without sound. | An approval is refused that would have been taken. |
| KP3-E35 | A version of the movie that the user's answer leaves out counts when lazymkv checks whether a movie is far too short (`film_too_short`, phase 4b). Else someone who wants the cinema version is asked about the longer one they left out. | A movie that is too short is filed where a longer version was left out on purpose. |
| KP3-E36 | The sheet says "Approving files it as it stands." only where the approval would be taken. A title without any sound is refused (KP3-E24). | A sentence is missing. |
| KP3-E37 | The full problem report (PU-11) holds the answers on what to keep, who made each remembered decision, and which tracks a question was about, so that a replay decides by the same answers. It also holds the user's word for each track or title they named in a review. A name typed for a version of a movie becomes `Typed name 1` there too. All else is one of lazymkv's own words, a language code or a number. The small form says only that the questions were answered. | A report shows the languages someone chose. |

KP3-E1, E2, E7 and E26 were about how the work was done (a function built one task earlier, the test harness, one task
checked by a script in place of a reviewer, one test value) and leave nothing to rule on. KP3-E20 was replaced by E24.

### The proof

Every recorded title and plan of the owner's evidence was decided twice by one build of this branch: once under the
rules from before the questions, once under the same rules given as answers. It was done at 62cb8cd0 and again at
ef32ad28, after `main` with #111 was merged in, with the same result.

| What was decided | How many |
|---|---|
| A job's decision, with its settings, its movie, its remembered file and the owner's answers | 53 |
| The same without what belongs to the job | 44 |
| With the text read from the subtitles | 11 |
| A disc's plan | 24 |

Titles and their roles, the kept tracks with order, names and flags, the file names and the reasons to hold are the
same in all of them. What differs is what the document says: the note `title_left_out` on one movie whose long second
title was left out without a word before (expected, the design's 9.6), `said_commentary` in place of `reviewed` for four
tracks, the tracks in doubt for the held jobs, the note `no_english_audio` on one movie, and the settings block.

Tests on the Mac, at ef32ad28: the whole of `lazymkv-core` (2834 + 1 + 6), `lazymkv-ctl` (270), `lazymkv-dev` (733) and
`fake-tools` (1234), and the library tests of `lazymkv-engine` (556) and `lazymkv-app-model` (39), the last before the
merge's last fixes. After the last change of code `lazymkv-core` (2835 + 1 + 6), `lazymkv-ctl` and three test files of the
engine ran again. Nothing has run on Windows or Linux yet; CI does that.

### Known limits

- **A disc with two commentaries** of which lazymkv takes both for normal sound: the user marks one, and the other still
  counts as the movie's own sound. The sheet shows it as kept, but not that the menu called it a commentary. The same
  holds for two copies of one commentary when copies are kept.
- With commentaries kept, a commentary in a language that was not chosen is listed by `--all` as "its language is not
  one you want" only.
- After "keep" on a track in another language the job can be held once more, because the movie's original language is
  missing.
- The refusal names `--all` also to someone who used it. `--answer` for a track that only `--all` lists needs `--all`.
- Approved reasons count for the whole job, as before. A title made wanted in the same review can be filed with its own
  doubt never shown.
- A track that was left out without an entry and that TheDiscDB later describes otherwise is not asked about while the
  answers are the same.
- A version that is left out this time loses the user's answers on its tracks in the remembered file, as before.
- Someone who wants the cinema version and gives it another name in review can be asked once about its length, when it
  runs under 75% of TMDb's time: titles named in review are measured by themselves.
- Approving a short movie marks its list of titles as the user's. After a change from "the cinema version" to "every
  version", the next rip of that disc still files the approved title alone.
- lazymkv's own copy of the disc does not hold a variant of a title that was not ripped.
- An older engine that rewrites `review.json` drops who was asked, so those tracks count as lazymkv's own. An older
  build reads a new remembered file without the marks, refuses one with a subtitle "commentary", and refuses the new
  `settings.json`.
- A job whose `settings.json` is damaged fails again on `retry` until the engine is started again.
- A remembered file from before does not say whether `prefer_most_channels` or `original_language_first` was off then.
  It is compared with the rules as they were by default.
- A job from before that is filed again after the same disc was ripped anew replaces the newer remembered file, and the
  marks go with it. The last one won before too.
- Some sentences are simpler than the rules, always towards keeping or asking: a track without a language stays, a
  description alone names a picture in picture, the main sound is never left out as a second copy.
- While the installation's `settings.json` does not read, `keep_open` names every question. A client shows `problems`
  first.
- The word "default" of a remembered file wins over the review's for jobs from before the questions, an older fault.

### What the next pull requests take from this one

- Pull request 4: `Answers` say which passes are needed. Until then every pass runs, whatever the answers.
  It also gives the menu player the user's languages for sound and subtitles (the design, 9.2); today it is English.
- Pull request 6: the questions on extras and the first question with `since`. `keep ask` counts what is shown, and one
  test counts how many questions follow the first one. The README's picture still says "coming soon" and promises
  extras; both words go with that pull request.
- The desktop app reads `keep_open`, `discs_waiting` and `problems`, and sends `settings_set` with the changed keys.
