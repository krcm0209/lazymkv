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
written with "no", since that word says it is the film's own sound. Before, MakeMKV's own flag stayed. Since
2026-12-30 FFmpeg writes the two flags the same way.

What the rule can do with other answers:

- **Kinds.** Commentaries, sound for blind viewers, music alone, picture in picture, simpler copies and a second copy of
  the same track are each kept or left out. A track of two kinds is left out when one of them is.
- **Languages.** The film's own language, any list of languages, or every language, and which one comes first.
- **One track for each language**, or all of them. The one that stays is the one that plays first.
- **What a kept track is called.** "Commentary (Dolby Digital 2.0)", "Audio description (…)", "Music only (…)", "Music
  and effects (…)", "Picture in picture (…)". Such a track stands after the film's own sound, is never the default, and
  a commentary and a description carry the file's own flag for it.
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
- `crates/fake-tools` (layer 2: the real `mkvmerge` and the two new flags) runs only in CI. Since 2026-12-30 layer 2
  runs FFmpeg's copy in its place.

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
  already is not stored, although it can matter once the other kind comes back (KP2-E16). (It is stored since
  krcm0209/lazymkv#174, and counts then: RP-E82 of [the review page's notes](app-review.md).)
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
engine ran again. CI on the branch's last head ran 7165 tests on Windows and 6967 on Ubuntu, and none failed. The macOS
job got no runner.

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

- Pull request 4 (done, below): `Answers` say which passes are needed, and the menu player gets the user's languages for
  sound and subtitles (the design, 9.2).
- Pull request 6: the questions on extras and the first question with `since`. `keep ask` counts what is shown, and one
  test counts how many questions follow the first one. The README's picture still says "coming soon" and promises
  extras; both words go with that pull request.
- The desktop app reads `keep_open`, `discs_waiting` and `problems`, and sends `settings_set` with the changed keys.

## Pull request 4: skipped passes

Branch `claude/keep-choices-4-passes`; the plan is `docs/superpowers/plans/2026-12-27-keep-4-skipped-passes.md`. The
owner approved it on 2026-12-27 with both recommended answers: a trial over the compact sound copies of three more
movies, which were deleted afterwards, and one run of the proof over all recordings on the Mac.

*Levels* are how loud a track is, every 20 ms; they tell a commentary from the movie's sound. The *main track* is the
one the others are measured against. *Checksums* are equal for two tracks with the same data. The *evidence* is what
`keep_tuning_evidence` keeps, the compact sound copy among it.

### What it changes

- **A pass runs only when what it finds can change what is kept or asked.** In doubt it runs. `keep::passes` in
  `lazymkv-core` holds the table and gives a reason for each pass; the engine only asks it. The header check, the remux
  and the final check always run.

| Pass | Due | Not due |
|---|---|---|
| Sound levels | Commentaries are left out, or one track is kept for each language, and beside the main track there is another one to judge: an unmarked one in a chosen language, or one that the user said "keep" to, in a chosen language, in English or in the movie's own. Also when the main track is in a language that is left out, whatever the other answers are. | Every kind of sound is kept. Or there is no main track, or nothing beside it but simpler copies, tracks without a language and tracks that are left out anyway. |
| Sound checksums | Second copies are left out, and two tracks that would be kept have the same format, bytes and frames. Or the levels are due and two of the measured tracks are alike, the main one counted. Or the menu map is due and a track without the user's word is like the main one. | No two such tracks are alike. A missing count reads as alike. |
| Subtitle timing and reading | English is chosen, a kind of subtitles is left out, and two or more tracks are in English or name no language. With every kind kept: the answers name languages, and one of these tracks names none, since its text can say that it is not English. | English is not chosen, there is one such track, or nothing the text says could leave a track out. |
| Menu map (agent mode) | There are two or more sound tracks, simpler copies aside, and the menu could name one that would then be left out. Or it could say that a kept track is not the movie's sound. | Agent mode is off, or neither can happen. |

- **`passes.json` stands in the title's folder of the job**, `<job>/<key>/passes.json`. It is written for every wanted
  title before the first pass of any title runs. Its keys: `form`; `evidence`, there when the evidence was wanted too;
  and `levels`, `checksums`, `subtitles` and `menu_map`, each with `due` and `why`. `levels` also has `main` and
  `candidates`, the file's own track numbers, and `checksums` has `only_for_menu`. `job.log` has one line for each
  pass: `<key>: sound levels: skipped: <why>`.
- **A restart follows the file and not the settings**: which passes run, which files must be there for them to count as
  done, and which tools the job waits for. When the table has changed and asks for something that was not measured, the
  old results are deleted and the title is measured again. A title that is not wanted has no file.
- **With the evidence off nothing is decoded for it.** Levels alone read the main track and the tracks in question, and
  write only the level series and their manifest into the job folder. Checksums alone write only `streamhash.txt`. No
  compact copy is made and `tuning_root` is not needed. Where nothing is due, the title's folder holds `passes.json` and
  what Probe left.
- **With the evidence on, all of it is measured as before**, in one decode that also covers the tracks the answers ask
  about. Decide reads only what was due, so the evidence never changes what is kept or asked.
- **The file's own counts stand in for a skipped subtitle pass.** They say which track is full, short or empty, and give
  names and flags. In other languages than English they only name and flag; no track is left out by them.
- **Decide makes the table again** for the plan it decides with. `decide.json` says under `passes` what became of the
  levels, the checksums and the subtitles, so that a missing measure never reads as an empty track.
- **A due pass without a result is asked about**, unless the user's own words settle its tracks. The job is held with
  `audio_reference_unclear` for the sound and `subtitle_ambiguous` for the subtitles. The note `pass_missing` says which
  measure is missing, the sheet shows its sentence, and the tracks it was due for are marked as in doubt. A menu map
  that was not made holds no job.
- **Agent mode makes a menu map only where the menu can change something.** Else the job has the note
  `menu_map_not_needed`. The menu player gets the first language of sound and of subtitles; its menus stay in English.
  No agent starts while the movie's name is still owed.
- **Jobs from before the questions run as before.** They have no `passes.json`, the setting says what runs, and every
  result is read.

### The trial: is a dub taken for a commentary?

The second reason for the levels, a main track in a language that is left out, compares a dub with the movie's own
sound or with another dub. Nobody had measured that. On 2026-12-28 the content rule ran over the compact copies of one
UHD movie of 99 minutes and of three more movies, one of them Spanish.

| Compared | Pairs | What the rule said |
|---|---|---|
| A dub with the movie's own track | 10, from three movies: Spanish 4, French 3, German, Italian and Portuguese 1 each | `keep`, all of them |
| A dub with another dub | 8 | `keep`, all of them |
| A commentary with the movie's own track | 6 | `commentary` 3, `commentary-cross-language` 1, only a note 2 |
| A commentary with a dub | 5 | `commentary-cross-language` 1, only a note 4 |

So the levels do not take a dub for a commentary, and the second reason stays. But against a dub they are certain of
only one commentary in five.

### Rulings

The owner approved KP4-R1 to R13 with the plan. KP4-E1 to E28 were made while it was built, and the owner has not ruled
on them one by one.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| KP4-R1 | The levels are due for a main track in a language left out only when that is the movie's own language, as the choice of the main track has it. | A lone German commentary is kept without a question where the disc lacks the movie's own Japanese. |
| KP4-R2 | While nobody knows the movie's own language, every language counts as chosen, and the disc's first unmarked track in a language not named stands in as the main one. The decision about sound uses the same stand-in, else the measures would not count. | Such a job is held, or a lone commentary is filed without a question. |
| KP4-R3 | The file's counts become events: half the frames, rounded up, for a Blu-ray's subtitles, and the frames for every other kind. Jobs from before the questions do not get them. | A track is named or flagged wrongly. |
| KP4-R4 | Full English tracks without measured times are one group: the fewest events are the ordinary track, the most the one for the deaf, the others stand last. | A commentary shows by itself. |
| KP4-R5 | In other languages the counts name and flag only, and every track stays. An unmarked track under 150 events is a short one, and the longer of exactly two full ones is for the deaf. E12 and E13 say more. | A wrong name. See "Known limits", two kinds of Spanish. |
| KP4-R6 | One decode serves the evidence and the answers. The main track that the answers ask for names the level folder, and today's tracks are measured beside it. | A tuning folder has another main track than it had before. |
| KP4-R7 | The table is made again each time the step runs, and in every Decide: a late name or an answer in review can change it. The step then measures again. Decide cannot, so it asks. | A job is asked about once too often. |
| KP4-R8 | A tool is asked for only when a pass needs it. A file that does not match the disc's listing measures nothing, since its job is held for that. | A job waits for a tool later than it could have. |
| KP4-R9 | A menu map that is not made holds no job. It leaves a line in `job.log` and a note. | A reason to look is missed. |
| KP4-R10 | The self-test passes an unset `tuning_root` while the evidence is off. Pull request 3 built it (KP3-E10). | One row. |
| KP4-R12 | A menu map checks both kinds of choice, as before, also when only one is left out. A menu that calls the main track a commentary drops nothing, so a narrower check could drop more. | A replay or two more. |
| KP4-R13 | The menu can matter although every kind of sound is kept: when the main track is in a language left out, or is not the movie's own and a track without a language stands beside it. Never for a single sound track. | See "Known limits", a commentary that only the menu names. |
| KP4-E2 | The trial's answer is yes, by the conditions that were set before it ran. | A commentary passes for the movie's sound with only a note. |
| KP4-E4, E8, E9 | A track the user said "keep" to is measured like an open one, marked or not: its measure can still raise a question about the main track. A kept track without a language is not. The decision gets only the verdicts on the tracks that were asked for, also when the evidence measured more. | One decode more, or a note less. |
| KP4-E5 | The checksums are also due when the menu's word on one track would count for its twin, and when two measured tracks are alike: a copy must not be measured against itself. | One checksum pass more. |
| KP4-E10 | The subtitle pass is due with every kind kept when the answers name languages and a track names none. | One reading more on a rare disc. |
| KP4-E11 | A track whose pictures are all empty stays when it was only counted. | An empty track is filed. |
| KP4-E12 | In another language a short track is "(Forced)", with the flag, only when the parts in other languages are kept. Else it is "(Other)" and never the default. | A name. |
| KP4-E13 | A track that was timed goes by its times in every language. A measure is better than a count. | A name and a flag in a job begun under pull request 3. |
| KP4-E14, E15 | In a group without times a track that TheDiscDB calls the dialogue is the ordinary one. A track without a language never goes before one that says English, and one without a count never before one with 150 lines or more. | Another track shows by itself: one of 140 lines in place of the full one. |
| KP4-E16 | A second copy has the verdict of its twin, and `keep` when the twin is the main track. | A copy is asked about beside its twin. |
| KP4-E17 | Missing levels are asked about also while only the main track has no word of the user, unless its language is left out. | A job is asked about once too often. |
| KP4-E18 | When only a missing pass raised a question, the sheet shows the pass's sentence in place of the reason's own. | A sentence. |
| KP4-E19 | Only the user's own word settles a sound track. What the rules decided at an earlier rip does not. Subtitles stay as KP3-E23 has them. | A second rip is asked about once more. |
| KP4-E20, E22 | The sheet says that a track "sounds most like the film" only when the levels said so. When the menu alone raised the doubt, it says what the menu calls the track. | A sentence. |
| KP4-E21 | Checksums that were due only for the menu are asked about only when a map gives two alike tracks different words, or a word to one of them alone. | A question is not asked. |
| KP4-E23 | A sound track that MakeMKV removed from the file and that the answers keep still fails the job at the remux. The rule for sound was not widened for a case nobody has seen. | Such a job stays failed until it is built. |
| KP4-E24 | No agent run starts while the movie's name is owed, since the name can change which passes are due. | A job in agent mode waits longer for its map. |
| KP4-E25 | In other languages than English a name or a flag may differ from what a full measure would give, since only the file's counts name these tracks (KP4-R5). | A short track shows by itself, or does not. See "Known limits". |
| KP4-E26 | With every kind of subtitles kept, another English track may be the default than after a full measure (KO-5). | Another English track plays first. |
| KP4-E27 | The phone message has a sentence of its own when a question was raised only because a pass is missing. | A sentence. |
| KP4-E28 | A simpler copy that MakeMKV marks as made by itself, but not as the simpler one, gets no menu map. Nobody has seen such a track. | A simpler copy that the menu calls a commentary is kept. |

KP4-R11 said what to do if the trial's answer was no, and falls away. KP4-E1, E3 and E7 were about the work (which
copies the trial used, a folder's name, one field for a reason's wording). KP4-E6 was withdrawn.

### The proof

Each case is decided twice: with all that the passes can find, and with only what the due ones find. The kept tracks,
their order, names, kinds and flags, and the questions must be the same. Notes and the reasons for leaving a track out
are not compared. A case where both sides read the same facts shows nothing and is counted apart.

- **Made-up titles, in CI** (`keep/passes/proof.rs`): 292,628 cases whose two sides read different facts, and none
  differs. Another 28,994 have a menu map that was made for another title. Of these only the set of kept tracks and the
  questions are compared, and none differs. With one pass at a time called needless, some of these titles come out
  otherwise for each pass. Twelve faults were also put into the table and a rule by hand, one at a time, and all were
  found.
- **The owner's recordings, on the Mac** (`cmd/passes/recorded.rs` in `lazymkv-dev`, 2026-12-29): 53 titles, which are
  33 different files: 11 movies, 17 episodes and 5 titles that the plan leaves out. Some rips were recorded twice or
  more.

| | The two sides read different facts | Differ | The same facts on both sides | Left out: due, but not recorded in full |
|---|---|---|---|---|
| Sound | 4,415 | 0 | 105 | 621 |
| Subtitles | 674, of 12 titles | 0 | 4,467 | 0 |

Different facts need not matter: in 998 of the 4,415 at most, what was left away told tracks apart, such as a verdict
other than `keep`. How strong the proof is shows when one pass is never run at all:

| Never run | Cases where it is due | Come out otherwise | Recorded titles among them |
|---|---|---|---|
| Sound levels | 1,478 | 199 | 8 |
| Sound checksums | 1,034 | 273 | 13 |
| Subtitle timing | 490 | 271 | 4 |

"Otherwise" is another set of tracks, a question, a name, a flag or an order. That a table which is wrong only in part
would be caught by the recordings does not follow; the made-up titles are for that.

What they cannot show:

- No recording has the text read from its subtitles, and only 12 titles have their times. That the reading can be left
  out rests on made-up titles.
- One has a menu map, and no case leaves out a word of it. That a map can be left out rests on made-up titles too.
- For 37 titles only the measures in `decide.json` are recorded. The verdicts are made again from these, and the
  measures are taken as right. Tracks that were never measured, such as most dubs, say nothing.
- 9 recordings have no scan of the disc beside them and cannot be decided. The test names what it leaves out.

By today's rules as answers the subtitle reading is due for 7 of the 13 recorded movies and for none of the 35 episodes,
the levels for 9 and 18, and the checksums for 2 and 13. The design counted 3 movies for the checksums; the third is one
of the nine without a scan.

These differences are allowed, each by its ruling, only with the answers it is about, and counted:

| Ruling | What may differ | Recorded cases |
|---|---|---|
| KP4-R13 | The menu names a track while no map is due. Only the set of kept tracks and the questions are compared. Where it names a title's only sound track, the question about the main track may differ too: without a map such a title is filed without being asked about. | 0 |
| KP4-R4, E26 | Two or more English subtitle tracks while every kind is kept. Only the set of kept tracks and the questions are compared, so another one can come first and be the default. | 21 |
| KO-5 | The levels say something against an open or kept track that they were not due for. The order of the kept tracks may differ, and so which one plays first. | 136 |
| KP4-E10 | A subtitle track without a language beside others while every language is kept. The question about its language is not asked. | 0 |
| KP4-R5, E25 | The names, kinds and flags of kept subtitle tracks in another language than English. A default that moves is a failure all the same. | 0 |
| KP4-E23 | MakeMKV removed the main sound track and the menu names it. The question about the main track may differ. | 0 |

### Known limits

- Against a dub only one commentary in five was certain by its levels (KP4-E2). A lone commentary beside dubs is mostly
  filed with a note and not asked about.
- With every kind of sound kept, a commentary that only the menu names keeps an ordinary name and place, and can play
  first (KP4-R13, KO-5).
- Two regional versions of one language, such as two kinds of Spanish, become "Spanish" and "Spanish (SDH)", and the
  shorter one can be the default (KP4-R5). Both stay.
- **A short subtitle track in another language than English gets its name and its flags from the file's counts alone**
  (KP4-R5, KP4-E25). Players show a track with the forced flag by themselves, so both matter. Before this pull request
  such a track was always plain "German" without a flag, unless the disc marked it.
  - A Blu-ray's track without clear packets gets half its lines by count. One of 150 to 298 lines beside a full one can
    then be "(Forced)" with the flag, and show by itself, though it is an ordinary short track.
  - A file without counts leaves every such track plain and without a flag, as before. The short one can then be taken
    for the full one, or be the default when its language comes first.
  - Neither happens in the recordings: all 440 subtitle tracks have a count, and none in another language lies in the
    range where half a count matters. The 50 that were also measured have the same name and flags by both.
- A sound track that MakeMKV removed and that the answers keep fails the job at the remux, as before (KP4-E23). Where
  the removed one is not the main track, the table can take another main track of the same language than the decision,
  and lazymkv then asks without need. Nobody has seen a removed sound track.
- On a file that does not match the disc's listing, the sheet can say "two full tracks that do not match" beside
  `verify_failed`, though nobody compared them. It did so before.
- A job that waits for a tool goes on only when `ffprobe` and `ffmpeg` are both found, also when its passes need one
  of them.
- A job begun under pull request 3's build is measured twice. No such build was installed.
- When the step runs again, making the table reads more of the job folder than it needs.
- Two dubs with a constant bit rate have equal sizes. They make the checksum pass run although they are no copies.
- An answer in review can make a pass due that did not run, for a title that was not wanted or a movie with another
  language. Its measures are asked about and not made up for. The menu map is the same: the job's note
  `menu_map_not_used` says that it is made only right after the rip.
- `passes.json` can hold the word on the menu map from before a name that came late. The menu's step goes by the new
  table.
- A replay without the agent setting is made as with agent mode off when the name came late or an answer in review
  changed the table. A problem report leaves that setting out.
- A job's own `settings.json` changed by hand can disagree with its `passes.json`.
- A sound pass that fails each time stops the job with an error, now also with the evidence off, since the levels need
  the sound decoded. Asking about the tracks instead, as for a pass that did not run, is later work.
- When the movie's record from TMDb goes stale during a job and the new one has another original language, what is due
  then is asked about and not measured.
- Levels that a later name made needless are called "ran for the tuning evidence only, not read", also with the evidence
  off.
- When a title is measured again, an older `subs` folder stays in the job folder. A decision reads it only when the pass
  is due, and then it is new.

### What the next pull requests take from this one

- Pull request 5 asks `engine::passes::runs` which passes are to come. Until a title has its `passes.json` it fills the
  same table from the scan.
- A real disc with the evidence off is still owed. The owner's own installation keeps the evidence, so its discs do not
  show it.
- Pull request 6: no pass reads an extra, so an extra gets no `passes.json`. The README picture's two small tickets, its
  text for screen readers and the line "Extras and 3D are not copied yet" go with it.
- The match by sound (PU-18) needs the levels of a held `tv_unmapped` job, whatever the answers are. That row is not in
  the table yet.

## Pull request 5: expected times

Branch `claude/expected-times-7b5922`; the plan is `docs/superpowers/plans/2026-12-27-keep-5-expected-times.md`. The
owner approved it on 2026-12-27 with both recommended answers: the sentence is a key in each job's data, and the first
movie shows the time of its own rip.

A *piece* is one run of one program for one title (a disc copy: for the disc). The *file phase* is the work after the
disc is out. A *place* is one of the `file_phase_concurrency` jobs that can be in the file phase at a time.

### What it changes

- **Two times for each job:** when its disc is expected out, and when its movie is expected in the library. They are in
  the summary of a job in `lazymkvctl status` and `watch`, and so in every message a client gets of a job that is not
  over.
- **lazymkv measures itself.** Nine kinds of work are timed: the rip, the disc copy, a title taken out of a copy, the
  subtitle tracks taken out, the reading of picture subtitles, the sound levels, the sound checksums, the menu map and
  the final file. Only a piece that ended well counts. The newest ten of each kind are kept in `pace.json`; for the rip
  and the disc copy it is ten for each drive and kind of disc. An extra's rip and extraction are kinds of their own
  ("The expected times with extras").
- **The estimate** is the rest of the running piece at its own speed, then each piece to come at the median of its kind,
  scaled to the title's size, then the jobs ahead in the file phase. A pass that will not run is not counted (pull
  request 4's table says which).
- **The long steps say how far they are.** Before, the hour after the eject showed nothing. The step that measures
  subtitles and sound now sends `progress` for each of its pieces, and the menu step says that it runs and its time
  limit.
- **Nothing that is ripped, kept, asked or filed changes.**

The keys of a summary, after `sentence`. Each is left out where it does not apply:

| Key | What it holds |
|---|---|
| `expected_disc_out_unix` | When the disc is out, in Unix seconds, to the second. Left out when it is out already or not known |
| `expected_in_library_unix` | When the movie is in the library. Left out when a question comes first or it is not known |
| `expected` | Both in words, the times to the nearest five minutes, or why there is no time. Left out for a job that is over, and so in `history` |

`progress` has two more keys, also left out where they do not apply. `part` names the piece of the measuring step
(`subtitles`, `reading`, `levels` or `checksums`), and `fraction` is then that piece's. `limit_s` is the menu step's
time limit, 14400 seconds, beside a `fraction` of 0.

### What a user reads

| When | `expected` |
|---|---|
| Both times are known | "Disc out at about 21:40. In the library at about 22:50, if nothing has to be asked." |
| Only the disc's | "Disc out at about 21:40. No estimate yet for the library." |
| A job ahead waits | "Disc out at about 21:40. No time yet for the library: a job ahead of this one waits." |
| The whole disc is copied | "Disc out at about 21:40. Then lazymkv needs your answers." |
| The disc is out | "In the library at about 22:50, if nothing has to be asked." |
| The disc is out and a job ahead waits | "No time yet: a job ahead of this one waits." |
| The disc was copied and is out | "lazymkv needs your answers next." |
| Nothing is known yet | "No estimate yet." |
| The job waits | "No time while it waits for " and one of: "a share that does not answer.", "free space.", "MakeMKV: its licence or its version.", "the internet: the disc needs a key.", "an answer about its title.", "a program that is missing or still busy.", "your answers.", "the disc in the drive.", "its disc: put it in again." |

A time a day or more ahead has its date: "21:40 on 2026-10-24".

### `pace.json`

It lies in the data folder. It holds speeds only: no title, no job and no folder. A drive is named by the ID that
`drives.json` has for it. A made-up one, after the first movie:

```json
{
  "format": "lazymkv pace v1",
  "samples": [
    {
      "kind": "rip",
      "drive": "made-up-drive-1",
      "disc": "blu_ray",
      "size": 32212254720,
      "ms": 1810000
    },
    {
      "kind": "levels",
      "size": 32212254720,
      "ms": 640000
    },
    {
      "kind": "remux",
      "size": 32212254720,
      "ms": 420000
    }
  ]
}
```

`size` is the title's bytes as the disc's listing gives them, also for the passes over its file; the disc's bytes for a
copy, and the events for a reading (one is one subtitle on the screen). A menu map has none. The oldest sample goes
first. A file that does not read, also one of a newer version, is dropped with one line in `engine.log`
(`pace.json is dropped, so the expected times begin anew: ...`) and replaced after the next piece.

It is not in the backup before an update (`small-protections.md`) and not in a problem report, which reads one job's
folder. The three keys are in no file.

### Rulings

The owner approved KP5-R1 to R13 with the plan. KP5-E1 to E12 were made while it was built, and the owner has not ruled
on them.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| KP5-R1 | The engine writes the sentence. `lazymkvctl` has no clock, and the engine has one and the local time. | A client on another PC would read the engine's local time. There is none. |
| KP5-R2 | A waiting job's `expected` names the kind of wait. | Two sentences about one wait. |
| KP5-R3 | The nine kinds above are measured, by the program's own running time, and only when it ended well. Steps of seconds are not counted, and before the plan there is no estimate. | The times are some seconds early. |
| KP5-R4 | The size is the title's size on the disc for every kind that reads the title, since it is known from the plan to the end. | A movie with many tracks left out is in the library sooner than said. |
| KP5-R5 | The middle speed is the median. Until a reading's events are counted, the median of the plain times counts. | A time. |
| KP5-R6 | A fraction that falls starts the count anew, and a piece's own speed counts only after two minutes and a twentieth of its work. MakeMKV counts to the end several times while it opens a disc. Since 2026-12-30 that opening is not told on, and the count of what MakeMKV does begins at its first fraction. | With a MakeMKV that gives the opening other numbers, a disc that opens for longer shows a time that is far too early until the next fall. |
| KP5-R7 | First come, first served in the file phase, and a job keeps its place while it waits. A job whose disc is in joins the end of the line. | With more than one place, a second menu map's time is early by the rest of the first. |
| KP5-R8 | A job that copies the whole disc has a disc time only, since it always asks after the copy. A disc in a second drive has no job yet, and so no times. | A time is missing. |
| KP5-R9 | No timer. The times are worked out when something happens, and a client is told when one became known or unknown, or moved by five minutes or more. | A client that hears no news shows an old time. |
| KP5-R10 | `ffmpeg` writes its progress into a file, `progress.txt` in the pass's own work folder, because lazymkv's own `ffmpeg` can write to files only. | No progress in a release. See "Not tested". |
| KP5-R11 | The keys `part` and `limit_s`, as above. The menu step's one line goes out at any time. | A client shows no limit. |
| KP5-R12 | A `pace.json` that does not read is dropped and earned again. | The speeds of ten movies. |
| KP5-R13 | A clock set back starts the running piece's count anew. A jump forward counts as work. | That one piece's time is late. |
| KP5-E1 | The three keys of a summary go after `sentence`, the two of `progress` after `overall`. | None. |
| KP5-E2 | A waiting job keeps the short `expected` beside `sentence`, the exact text, which came to main after the plan. | Two sentences about one wait. |
| KP5-E3 | A job whose own disc was taken out has a wait of its own: "its disc: put it in again." The plan did not name it. | A sentence. |
| KP5-E4, E9 | A title that could not be read and will be tried again counts whole. One that was given up is not counted for the disc, the job shows no library time, and it takes no place in the line, since it fails once the disc is out. | A job behind it shows a time that is a little early. |
| KP5-E5 | A problem report gets no row for `pace.json`. | A wrong time has to be explained from the owner's words. |
| KP5-E6 | The passes to come are looked up again after each piece, since the measuring step writes `passes.json` just before its first run. | A few small reads. |
| KP5-E7, E8 | About the tests only: the tuning evidence is on where the plan counted the sound levels, and the whole job's list of files in the data folder has `pace.json`. | None. |
| KP5-E10 | Whether a menu map can be made is asked on the engine's main thread, once for each plan of a job. It looks for the menu runtime and Java, and starts nothing. | With a runtime on a share that hangs, the engine waits for the share. |
| KP5-E11 | `pace.json` is not in the backup before an update. It is no record, and it stays in the data folder anyway. | One line in `backup.rs`. |
| KP5-E12 | A job whose disc was put in again while another job uses the drives waits for "the disc in the drive." It is not told to put its disc in once more. | A sentence. |

### Known limits

- The first movie has a disc time after two minutes and a twentieth of the rip. It has no library time until its last
  piece, the final file, has a speed of its own, since nothing was measured yet. A first disc with several titles to rip
  has a disc time only when the first of them is ripped.
- After a restart of the engine in the file phase, and after a wait or a Retry there, passes that are done already count
  again until the step has gone past them. The time is too late for that long.
- A job whose whole disc was copied counts all its likely titles after the approval, until it begins to take the chosen
  ones out of the copy. Its library time, and that of the jobs behind it, can be too late for that long.
- A job whose disc was put in again still says "put it in again" until the disc is read. That takes some seconds, and at
  most about two minutes. It also says so while a problem in the settings keeps discs from starting.
- A stop of the engine can lose the speed of a piece that ended in the same moment.
- A job that is tried again and waits for the drive shows no time until it goes on.
- When a movie is known at the plan but its record from TMDb comes only after the disc is out, what is due is guessed
  without the movie's own language until the measuring step starts. The time can be too late for that long. What is
  measured does not change.

### Not tested

- Nothing ran on a real disc. The times of a first and a second movie on the owner's PC are still to be seen.
- lazymkv's own `ffmpeg` writes a right `progress.txt` on Windows, in CI (`ffmpeg.yml`, which the Release dry run calls).
  That was over a file of three seconds, and `progress.txt` was read after the run.
- The engine shows the progress of the levels and of the reading on Windows, in CI, but with stand-in programs. That it
  can read `progress.txt` while a real `ffmpeg` writes it is still to be seen there. If it cannot, no progress is shown,
  and the piece still leaves its speed.

### For the owner to check

- The sentences in "What a user reads": accepted on 2026-12-29.
- After the next two movies: whether the second one's times were right to about ten minutes. `lazymkvctl status` shows
  them as `expected`.

## Pull request 6: extras

Branch `claude/keep-choices-6-extras`; the plan is `docs/superpowers/plans/2026-12-27-keep-6-extras.md`. The owner
approved it on 2026-12-27 with both recommended answers: the same extra on a second disc is filed once, and in a show's
folder the season stands before the name. On 2026-12-29 the owner also approved a new text, with an example, for the
question on which of two sound tracks plays first.

### What it changes

- **A user can keep a disc's extras**, the question `extras` (`keep.extras`), each as a file of its own.
- **Which titles.** Every title of `minlength_s` (two minutes by default) or more that the plan did not pick for the
  movie or the episodes, and that does not only repeat what is picked (KP6-R1, E4 to E7, E16). Titles with one segment
  map are one extra. A plan without a movie or an episode has none, and a title that TheDiscDB or the disc's labels call
  the movie is never one. A title with no sound, or one clip repeated, is left out with a note. A title without a
  length, or a shorter one, drops without a word.
- **Where.** `Featurettes`, `Deleted Scenes` or `Trailers` when TheDiscDB says so, else `Other`. The folder stands in
  the folder the movie was filed in, or in the show's folder, not a season's.
- **Names.** TheDiscDB's name, on a show as `Season 01 - <name>`. Without a name `Extra 01 (12 min)`, on a show
  `Season 01 Disc 2 - Extra 01 (12 min)`; a disc without a number gets the first eight signs of its fingerprint there.
  A name that is taken gets a number: `(2)`. A record of TheDiscDB that arrives after the plan still names them, while
  nothing is filed yet. An entry without a TMDb ID counts for the names when its title is that of TMDb's record of the
  movie or show (KP6-E22).
- **Every track**, with its language tag and no track name. The first sound track plays. (Since 2026-12-30: every track
  that is not a copy of another one in the same extra. "What only repeats among the extras".)
- **After the movie.** The movie's titles are ripped or extracted first and the movie is filed first. Extras are not
  probed, get no passes and no decision, and are never a reason to hold the job.
- **Its own space check.** Before an extra is ripped, extracted or filed, room is asked for this one, with what the
  movie still needs there. As in every check, the kept rip of a filed job can be deleted to make it.
- **What leaves one out**: the disc taken out, a read error, a second failed check, no room, MakeMKV's licence or
  version, the network, a file that cannot be written, `cancel` once the movie is filed, and while filing also a missing
  `ffmpeg` or `ffprobe`, a missing movie folder and a name that is not free. The user hears of it from the note
  `extra_left_out` (`t05-00012: left out: there was no room for it`): it stands on the review sheet, in `job.log` and in
  the job's notes that the engine sends. No message is sent for it, `lazymkvctl status` does not print it, and the
  message `filed` counts only the extras that are there ("with 3 extras").
- **A second disc** with an extra that is there already files it once: the same name and the same length to 2 seconds,
  and without a name the same length to 0.1 seconds with the same tracks. The second one is left out, with the note
  (`... is already there and is the same`). Ripping the same disc again finds the extras by the rule again.
- **A second review** that files the movie under another name takes the extras along (KP6-R9).
- **The sheets** take the word `extra` (or `x` in the questions of a show) while extras are kept. A show's sheet has a
  line for each (`an extra`, `an extra?` or `an extra, not copied`). A movie's sheet says how many there are
  (`2 extras go beside the movie. They need no answer.`, with `more` when another extra has a line). It lists only those
  the user named, those long enough to be the movie when the one picked is too short, or all of them when the disc was
  planned as a show. A show's sheet counts the extras that have no line on it (`2 extras are filed too. They need no
  answer.`).
- **After a whole-disc copy** a movie's first sheet says `A title you leave open is kept as an extra, unless it only
  repeats another title.` Its later sheets list each extra of `feature_min_minutes` or more with the word it has, so
  that it can be dropped or named a version (KP6-E21).
- **The question and the update.** `extras` is on the page "The rest of the disc". Who answered the earlier questions is
  not stopped: extras are left out until they answer, and under "Everything" they are kept from the update on. The
  engine sends one notification, `new_question`, the snapshot carries `keep_news`, and `lazymkvctl keep` says the same.
- **New on disk**: in a job folder `filing.json` (what this filing has put into the library) and
  `<t>/found-header.json` (`ffprobe`'s reading of a file that was in the library; until 2026-12-30
  `found-mkvmerge.json`, from `mkvmerge`); in `drives.json` the key
  `told_questions`.
- **The expected times** (pull request 5) count the extras: a disc that is ripped is out only when its extras are ripped
  too, and a job is in the library when `filed` is said, after its extras. No sentence changes. The speed of an extra
  is not mixed with the movies' (KP6-E24, E25). How it is worked out changed after the first real disc: "The expected
  times with extras".
- **A stop that waits** (`lazymkvctl stop --wait`, `stopping-and-coming-back.md`) holds the next extra's rip back. When
  the disc is taken out meanwhile, the extras still to be ripped are left out at once, and the next engine files the
  movie. Two tests in `engine_wait.rs` show it, one during an extra's rip and one before a rip that is held back.

### The trial on the owner's Jellyfin

`scripts/phase5/make-extras-library.ps1` makes clips of 8 seconds and copies them into two test libraries, in two parts
with a library scan after each. The movie is A Trip to the Moon (1902) in a 2160p and a 1080p version, with one extra in
each of the folders `Featurettes`, `Deleted Scenes`, `Trailers` and `Other`. Extras of The Lone Ranger (1949) stand in
the show's `Featurettes` and `Other`, and one of Dragnet (1951) in a season's `Other`, so that both places are tried for
a show. The owner is asked whether the movie still shows once with its two versions, whether its extras show and play,
and whether a show's page shows its extras without a further season or episode. Plex was not tried.

The owner looked on 2026-12-29 and answered each of the five questions with yes:

| Asked | So |
|---|---|
| Is the movie there once, with the two versions 2160p and 1080p and nothing else? | no extra shows as a movie or a version |
| Does its page show "Making the Movie", "The Long Walk" and "Extra 01 (12 min)"? | `Featurettes`, `Deleted Scenes` and `Other` stand |
| Can its trailer be played? | `Trailers` stands |
| Does one of the three extras play? | |
| Does The Lone Ranger's page show its two extras, and no further season or episode? | a show's extras stay in the show's folder |

So no folder and no name changes. The owner did not say what Dragnet shows; its place in a season's folder is not used.

### Rulings

The owner approved KP6-R1 to R14 with the plan. KP6-E1 to E25 were made while it was built, and the owner has not ruled
on them one by one. E18 and E21 narrow E17 and R12.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| KP6-R1 | What only repeats the movie is no extra: some discs list hundreds of titles made of its own parts. It holds for titles that TheDiscDB does not describe. | A scene cut unchanged out of the movie is missing. |
| KP6-R2 | No limit on their number. On 2,652 public movie discs the median is 4 and the most 46; each is a run of MakeMKV of its own. | One disc in 100 takes 3 times as long, and the runs' starts besides. |
| KP6-R3 | Extras are picked last, so they change neither the mode nor the movie. A version that the answers leave out does not come back as one. | Such a version is not filed in any form. |
| KP6-R4 | The movie is filed first; the same step then takes each extra. | Other movies wait for the last extra, `filed` comes later, and Plex shows extras only after "Refresh Metadata". |
| KP6-R5 | The movie never waits for the room of an extra. One that does not fit is left out, and a smaller one may still fit. | On a full disk a movie comes without some extras. |
| KP6-R6 | An extra never holds the disc phase: it is left out, without a second try. A lost share and a missing program wait as today. | A disc taken out for a moment loses its extras until it is ripped again. |
| KP6-R7 | While filing, a failed extra is left out of this filing only, and the next filing tries again. Once the movie is filed, `cancel` leaves out the rest. | A job ends filed with extras missing. |
| KP6-R8 | Extras stand in the folder the movie was filed in; with `edition_style` `plex`, in the first title's. When that folder is gone, no new one is made. | The folder of a second cut has no extras. |
| KP6-R9 | A movie filed again under another name takes its extras. Each is made again, and the job's own old file is deleted unless the user changed it. | The job's own old file of an extra is gone where the user wanted to keep it. |
| KP6-R10 | An extra has no decision, and the disc's remembered file holds none. | What the user called an extra is not remembered for the next rip. |
| KP6-R11 | No pass reads an extra. When the user calls one an episode, Decide runs what is due for it first. (Since 2026-12-30: once the movie is filed, FFmpeg reads the extras in which something may repeat. The owner approved the change.) | That review takes longer. |
| KP6-R12 | The answers gain `extra`, offered while extras are kept; a title suggested as not wanted is then suggested as an extra, but not one that only repeats others. | A movie's sheet mostly shows only a count, so a wrong extra is often not seen there (see E18, E21). |
| KP6-R13 | Extras keep language tags and get no track names; no subtitles show by themselves. No second 3D picture. | Subtitles of an extra are switched on by hand. |
| KP6-R14 | `filing.json` says what this filing has put into the library, since a stop of the engine loses what a step has not written yet. | One more file in the job folder. |
| KP6-E1 | The trial's clips may stand beside what a test library holds already; only its own three folders must be new. | Jellyfin shows other titles beside the clips. |
| KP6-E2 | The engine map's 22 rulings hold, among them: extras are ripped only when every title of the movie is done, and a missing mkvmerge leaves them out. Since 2026-12-30 it is a missing `ffmpeg` or `ffprobe`. | A job files its movie without extras that a wait would have brought. |
| KP6-E3 | The core map's rulings hold. After a copy, a title the user did not name is an extra only if a fresh plan says so, else not wanted. | A title the user forgot to name is filed as an extra. The sheet says so beforehand (E21). |
| KP6-E4 | A play-all that TheDiscDB describes stays an extra when none of its parts is described or filed. | A reel called "Play All" is one file in place of its parts. |
| KP6-E5 | On a movie's Blu-ray, a short undescribed title is also held against the versions that are not filed: a piece of one is no extra. | A scene that only another cut has is missing. |
| KP6-E6 | An undescribed Blu-ray title that plays every clip of a filed one is no extra (a play-all or an episode with a logo). | A reel with a whole filed title in it is missing. |
| KP6-E7 | On a DVD, a title that TheDiscDB describes is believed, also when it is as long as all episodes together. | All episodes once more in one file, as an extra. |
| KP6-E8 | For the plan's extras: the user's word `extra` also counts while extras are left out, and answers that leave only extras are refused. | An extra is filed although the settings say none. |
| KP6-E9 | A remembered file counts as made under the same answers whatever `extras` says. | None found. |
| KP6-E10 | With extras kept, the evidence for a shorter title says only that it is no version. | Words. |
| KP6-E11 | Answering episodes on a show's sheet leaves the other extras as extras. | None: a fault found before it shipped. |
| KP6-E12 | A cancel or a missing tool among the extras acts as today, and the room check may delete a filed job's kept rip for an extra. | That job's rip is gone for an extra's sake. |
| KP6-E13 | An extra's staging folder is emptied before its room is asked for. | None found. |
| KP6-E14 | When every name for an extra is taken, the file it had before stays where it is. | An old file stays under an old name. |
| KP6-E15 | A share that times out while a found file is read leaves the extra out, not filed under a second number. Since 2026-12-30 `ffprobe` reads the file, and the same holds for every read that did not come to its end (FM-R27). | An extra is missing after a slow share; a note says so. |
| KP6-E16 | On a DVD, an undescribed title that the play-all rule finds by its length is no extra. | One title less; the sheet says so. |
| KP6-E17 | A movie's extra cannot be dropped on its sheet; `lazymkvctl keep` is the place (narrowed by E18, E21). | One unwanted file, which the user deletes. |
| KP6-E18 | An extra the user named keeps its line on a movie's sheet, so the word can be taken back (narrows KP6-R12). | One more line on a sheet answered before. |
| KP6-E19 | In a job that keeps extras, Decide reads every title that was no movie title in the plan the job had. | A review takes longer. |
| KP6-E20 | A job from before the update under "Everything" counts as keeping extras. | Extras of one old job that nobody expected. |
| KP6-E21 | After a whole-disc copy a movie's sheet says that a title left open is kept as an extra, and later sheets list each long extra. Versions of many gigabytes could be filed as extras with no way back. | A few more lines on such a sheet. |
| KP6-E22 | An entry of TheDiscDB without a TMDb ID counts as the movie in hand when its title is the record's, for the names of extras only. A record that arrives late names them. | An extra has a name from an entry of another movie with the same title. |
| KP6-E23 | The small findings of the final review stay. Those a user can meet are under "Known limits". | As each line there says. |
| KP6-E24 | Extras count in both expected times, and no sentence is new. | The library time is later than the movie's own by the extras' final files. |
| KP6-E25 | The speed of an extra's piece is not kept in `pace.json`. Since KP6-E26 this holds for its final file only. | A disc with many extras comes out some minutes later than said. |

### The final review

Three reviews of the whole branch (the core, the review sheets with `lazymkvctl`, and the engine) found no critical
fault and seven important ones, all fixed in one more round that was read again:

- Extras lost their names, and were filed a second time, when TheDiscDB's entry had no TMDb ID.
- Extras planned before TheDiscDB had answered stayed without names.
- After a whole-disc copy a version left open was filed as an extra, with no way to take it back.
- The refusal "Give every title an episode number ..." did not name the word `extra`.
- Some sheets did not say how many extras are filed.
- An extra that matched the copy kept the movie from being ripped directly when the movie was not in the copy.
- Naming an extra whose rip was gone as the movie or an episode ended the job as failed.

### The proof

- **Extras left out change nothing.** 444 recorded decisions and plans were made by main (`d700e3ce`) and by this branch
  on the Mac, 212 of them with a made-up answer on one track. All 444 files are the same, byte for byte. 48 of them are
  refusals, worded the same.
- **Extras kept change nothing else.** 26 recorded scans, 18 of movies and 8 of shows, were planned with extras left out
  and with extras kept. The movies and episodes, the questions and the way of ripping are the same in all 26. 21 scans
  gain 113 extras, 38 of them with a name from TheDiscDB. The longest is 114 minutes and named as an extra there.
- **Tests, on the Mac**: 7,719 passed and none failed, with main `d700e3ce` merged in. The last fix came after that run;
  the engine's unit tests, `engine_pace` and `engine_extras` ran again after it, with none failed. Nothing ran on Windows
  or Linux before the pull request.

The first real disc with extras was ripped on 2026-12-30, a movie's Blu-ray with eight of them. All eight were read. It
showed that the expected times were too early: "The expected times with extras".

### Known limits

- On a disc whose movie is one clip, a clip that a longer title plays beside the movie counts as a piece of that
  version, so a documentary that a "movie and documentary" title also plays is lost when TheDiscDB does not describe it.
- Two titles with the same cut-off segment map count as one, and the second goes without a sentence. The same reel in
  another order is a second extra. When the user calls one of two equal titles an extra, the rule may pick the other
  too. (Since 2026-12-30 a second copy of a DVD extra is filed once.)
- A movie's sheet built for another movie does not list an extra long enough to be that movie, and does not say so.
- After a sheet was sent, the extras it listed (on a disc planned as a show, all of them) count as named by the user
  and keep a line each.
- A plan made again for another movie or show, without TheDiscDB's record of it, can lose an extra's kind and name.
- A restart with a drive that cannot be read counts the disc as out, and the extras still to rip are left out with the
  note that the disc was taken out. An extra whose rip ends at the moment the disc is pulled is left out too.
- An extra whose rip is gone stays in the old folder when the movie moves, with a note. So does the old file of a title
  that was the movie or an episode, is an extra now and is left out.
- A stop of the engine among the extras can lose the movie's note `old_file_kept` (`job.log` has it) or leave an empty
  `Trailers` folder.
- Where letter case counts (Linux), an extra whose name changed only in case is filed again and the old file stays.
- Under "Everything" `lazymkvctl keep` shows the news until a setting is saved; giving the same answers again saves
  nothing. A notification that cannot be delivered is not sent again.
- The note on a left-out extra does not say that it is an extra, and a movie's sheet has no line for it.
- An extra left out of a second filing, whose old file stays in the old folder, still counts in "with N extras".
- A staging share that answers slowly while an extra is made can make the job wait for the share again and again, with
  the movie already filed. The movie's own steps do the same.
- `cancel` while an extra is ripped, followed at once by taking the disc out, can answer `cancel_not_persisted`; the
  movie goes on.
- In a movie's questions `x` is "an extra" at a title and "discard the job" at the last question. One `x` too many
  changes nothing, and the answers have to be typed again.
- What `lazymkvctl keep` says is not copied leaves out the clips under two minutes, which the question names.
- A few sheets say "film" and "movie" side by side.
- While a job is filed a second time, extras that are in their place already count as still to come, so its library time
  is too late until they are passed over.
- Until a first extra was ripped in a drive, extras count at the movies' speed there, and they are slower. On the first
  disc with extras the disc is out some minutes later than said, until its first extra is ripped.
- The final file of an extra counts at the movies' speed, without the start of `ffmpeg`.

### What the next pull requests take from this one

- The desktop app shows `keep_news` from the snapshot.

## The expected times with extras

Branch `claude/extras-expected-time`, 2026-12-30, on the owner's word after the first real disc with extras: fix the
time, and by nothing that holds for one PC only.

### What was wrong

`lazymkvctl status` said that the disc would be out six minutes before it was. Two things were not counted:

- **MakeMKV starts anew for each title.** It lists the drives and opens the whole disc again before it copies anything.
  That took about 30 seconds for each extra, whatever its size.
- **An extra is copied more slowly than a movie**, on that disc at a little more than half the speed.

### What it does now

- **The opening is measured on the disc itself.** The job's own scan opens the disc in the same way and does nothing
  else. It took 23.0 seconds, and the opening before each of the six titles that were looked at 22.6 to 23.3. So the
  time of the job's first drive listing and of its scan counts before each extra. It is known before the first rip, on
  any PC, in any drive and for any disc, also one that takes minutes to open. No number is built in.
- **An extra has a speed of its own**, learned as the others are: `pace.json` has two more kinds, `rip_extra` and
  `extract_extra`, the newest ten of each, and for the rip ten for each drive and kind of disc. The time that is kept is
  without the opening. Until there is one, the movies' speed counts.
- **Of a disc that was copied whole** the same holds for each extra that is taken out of the copy, with the time of the
  copy's scan.

| For the eight extras of that disc | Seconds |
|---|---|
| What they took | 583 |
| What was said before | 189 |
| What is said now, before any extra was ripped in the drive | 415 |
| What is said now of such a disc, once the speed of such extras is learned | 579 |

The last three are worked out from the times that the rip recorded. No second disc was ripped with this change.

On the Mac the tests of the core, the engine, the app model, `engine_pace` and `engine_extras` passed, 4,750 in all.
Nothing ran on Windows or Linux before the pull request.

### Rulings

The owner has not ruled on them.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| KP6-E26 | What opens the disc is taken from the job's own first listing and scan and is not learned from earlier discs, since it depends on the disc. The rest of an extra's time is learned by itself. | A time. |
| KP6-E27 | An extra whose rip took no longer than the scan leaves no speed. | One sample less. |
| KP6-E28 | Episodes count as before, by the plain time of whole rips, since their own openings are in it. | On a show's disc right after movies, about half a minute for each episode. |
| KP6-E29 | While a rip's own speed is not known yet, the time since its start counts, also after MakeMKV began its count anew. Before, the opening of the disc was forgotten there and came on top once more. | The running title's time. |

An older lazymkv does not know the two kinds. It drops such a `pace.json` with its line in `engine.log` and learns the
speeds again.

## What only repeats among the extras

Branch `claude/heuristic-chaplygin-2c51c6`, 2026-12-30. The design is
`docs/superpowers/specs/2026-12-30-repeated-extras-design.md`, the plan
`docs/superpowers/plans/2026-12-30-repeated-extras.md`. The owner approved both on that day, and with the design the
change to KP6-R11: an extra may now be read once more, after the movie is filed.

### What was wrong

The first real disc with extras gave eight files, 3,011 MB as ripped:

- **One sound many times.** Each extra held one sound 5 to 11 times, once for each language of the disc's menu.
- **Whole extras twice.** Three of the eight had the picture and the sound of another one and differed only in their
  subtitles. Their clips are different ones, so their segment maps do not show it.

### What it does now

- **It compares checksums.** Once the movie is filed, the headers of the extras say where something may repeat: the same
  count of frames and bytes. Only those extras are read, by FFmpeg, which gives an MD5 of each track's packets. The
  counts alone do not decide: the deleted scenes with and without a commentary have the same ones.
- **A track that is a copy is left out**: of one sound the first in a language the user chose stays, else the first; of
  one kind of subtitles in one language the first. This follows the answers `same_track_twice` and `further_subtitles`.
  `job.log` says how many were left out.
- **An extra that repeats another is left out** when picture, sounds and length are the same and the other one has each
  of its subtitles in a language the user chose. When each lacks something, both stay. When only the one left out had a
  name from TheDiscDB, the one that stays takes that name and its folder.
- **The note says what is gone**: `t02-00902: left out: same picture and sound as Making the Movie; only its Japanese
  subtitles are missing there`. A repeat is left out only once the other one is in the library. When that one cannot be
  filed, the repeat is.
- **Filing a job again** that an earlier version had filed makes the extras that held copies anew in their place, and
  the job's own unchanged file of a repeat goes. A file that the user changed stays.
- **New on disk**: `<t>/extra-streamhash.txt` in a job folder, the checksums. A later filing does not read again.

| On that disc | Before | Now |
|---|---|---|
| Extras | 8 | 5 |
| Size | 3,011 MB | 1,341 MB |
| Extras left without a name, though TheDiscDB names their twin | 3 | 0 |

The figures of "Now" are worked out: the rules ran on the headers and the FFmpeg checksums of the eight real rips, read
from the share in 40 seconds. The three repeats lack only Japanese subtitles, and the deleted scenes stay with and
without the commentary. No disc was ripped or filed with this change.

On the Mac the tests of the core, the tools and the engine, `engine_extras`, `engine_pace` and `engine_refile` passed.
Nothing ran on Windows or Linux before the pull request.

### Rulings

The owner approved KP6-E30 to E35 with the plan. KP6-E36 to E41 were made while it was built, E39 to E41 after the
final review, and the owner accepted them all on 2026-12-30.

| Ruling | What was decided, and why | If it is wrong |
|---|---|---|
| KP6-E30 | The checksums have a file of their own, `extra-streamhash.txt`. `streamhash.txt` says that a title's sound was measured, and an extra can be named an episode later. A complete one is not made again. | A minute. |
| KP6-E31 | A count that a header lacks rules nothing out, as for the movie's sound. | An extra is read for nothing. |
| KP6-E32 | An extra that is in the library in this filing never becomes a repeat, so a filing that goes on after a stop does not take back what it has done. | Two files where one would do. |
| KP6-E33 | When the extra that stays cannot be filed, the choice is made again without it. | A repeat is filed that the next filing removes. |
| KP6-E34 | Two subtitle tracks are copies only when both or neither are marked as forced only. | One small track too many. |
| KP6-E35 | An FFmpeg that is missing, too old or fails costs a line in `job.log`, and the extra is filed whole. A share that does not answer makes the job wait. Since 2026-12-30 FFmpeg makes the extra's file too (FM-R25): without one that is there and new enough the extra is left out until the job is filed again. A checksum run that fails still costs a line, and the extra keeps all its tracks. | An extra with its copies. |
| KP6-E36 | `job.log` says which copies are left out right before the file is made, not for every extra. | One line fewer on a second filing. |
| KP6-E37 | The job's own earlier file is looked at only when copies are left out now. | An extra whose checksums are lost keeps its smaller file. |
| KP6-E38 | When an extra that is made anew cannot be made, its old file stays, with a line in `job.log` and no note. | The sheet does not say that a file still holds copies. |
| KP6-E39 | FFmpeg ends with 0 also when a read breaks off in the middle of a file, and its checksums are then those of a part. So its errors are searched, such a result is not used, now or later, and the extra is filed whole. Two tracks are the same only when the header's counts are the same too. | An extra with its copies, until the job is filed again. |
| KP6-E40 | An extra whose name comes from its repeat takes another file of that name for the same extra only when that file has the subtitles in the chosen languages, and never while the job has a file of its own for it. Else it gets `(2)`. | Two files where one would do. |
| KP6-E41 | When the first sound of an extra goes as a copy, the one that stays for it plays first, wherever it stands. Else a commentary between the two could play first. | Another sound plays first. |

These calls were made in the design: chapters do not count; the rule holds for DVDs and for the extras of a show; the
word `extra` on two titles does not stop it; and the number in `Extra 02 (12 min)` still counts the extras left out, so
there can be gaps.

### Known limits

- The expected time in the library does not count the reading, about a minute on that disc.
- An extra without a name that could not be compared is not recognized on a second disc when the library has it without
  its copies. It is then filed a second time.
- Two recordings of one scene that were compressed separately are two extras. So is a cut or longer version.
- When an extra that stays cannot be filed, one that repeats it is filed even if a third one, filed already, has the
  same picture, sound and chosen subtitles.
- When only the case of a letter such as `É` in an extra's name changed, the job's old file with its copies is not made
  anew, and the note says that every name for the extra was taken.
