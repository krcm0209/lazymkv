# What to keep: the user's choices, and the passes they make needless

Date: 2026-12-27.
Status: the owner accepted all eight recommendations of part 15 on 2026-12-27. Pull requests 1 to 4 are merged and pull request 6 is built (`docs/phase5/what-to-keep.md`; where pull request 4 differs from part 10, see 10.5). A fresh reviewer has checked it against the code in two rounds; the findings are worked in, and no reason for leaving something out is missing from part 5. The answered points are in part 15 (KO-1 to KO-8), the designer's own calls in part 16 (KC-1 to KC-28), not ruled on one by one. The six plans were written the same day (`docs/superpowers/plans/2026-12-27-keep-1-..` to `-6-..`); where they found this document wrong or unclear, the text here is corrected.

"The spec" is `docs/superpowers/specs/2026-10-04-lazymkv-design.md`. This document works out its D24 and section 13.1 (the choices) and PU-8 of its section 16.1 (skipped passes, expected times). "The agent mode design" is `docs/superpowers/specs/2026-12-04-menu-agent-mode-design.md`.

## 1. Purpose

lazymkv decides today what is kept by the owner's own taste, fixed in code. The owner ruled on 2026-12-27 that each such rule becomes an option, asked in plain words before the first rip, with one set of answers for regular and agent mode (D24, AM-6). Release 0.1 goes to people whose taste nobody knows.

The answers also say which work is needless. A track that is kept whatever it turns out to be does not have to be measured. That is the first half of PU-8, so both are designed here.

## 2. Goals, non-goals and anti-goals

Goals:

- Every reason lazymkv has for leaving something out names the choice that governs it, or says why it is no matter of taste. A new reason cannot be added without doing the same.
- A person who knows nothing about codecs can answer every question, and can stop after the first one.
- No disc is ripped before the answers are there, and lazymkv says what it waits for.
- The question texts are written once, in `core`. The tray app and `lazymkvctl` show the same ones.
- The film is in the library sooner where the answers allow it, and status says when.

Non-goals:

- The screens. The app's design (another session) lays them out; this document gives it the texts and the order.
- Reading subtitles in other languages (spec section 16, later feature 10).
- Titles, folder names and messages in another language than English.
- Ripping less by language (later feature 1). The rip still holds every track of the titles it takes, the 3D picture aside; the choices act on the final file.
- Taste per film, per show or per folder. One disc's exception is given in review.

Anti-goals, which would make this a failure even if it worked:

- A question that leans: an answer marked, chosen beforehand, listed as usual, or worded more warmly than its neighbour.
- A user who skipped a question and gets the owner's taste without being told.
- A film filed without sound, or with nothing but a commentary as its sound.
- A pass skipped that would have changed what is kept.

## 3. What exists today

- The rules read `core::settings::Settings`. Only two of its keys are taste: `prefer_most_channels` and `original_language_first`. The rest of the taste is in the code of `core::tracks::audio`, `core::tracks::subtitle`, `core::plan` and `core::profile`.
- Wanted languages are English and the original language (`core::lang::Wanted`), for sound. Subtitles are English only, in the rules, the names (`SubtitleRole`) and the text reading.
- A job copies the settings into its folder when it is made and keeps them (ENG-19).
- The engine already refuses to start a job while `staging_root` is unset, leaves the disc in the drive, and starts it when `settings_set` succeeds (`present_discs_arrive`). The snapshot names the unset key. That a disc is waiting for it stands only in `engine.log`, and nobody is notified.
- `settings_set` merges an object key one level deep, so one key of a group can be changed alone.
- With `keep_tuning_evidence` off, the content rule gets no measures at all: the engine then runs only the checksum pass, and no commentary is ever asked about. Measuring and keeping are one switch.
- Steps 10 and 10a send no progress.

## 4. Approaches considered

**Where the answers live.**

- *A, one group `keep` in the engine's settings, each answer empty until given* (proposed). A job's copy carries the answers with it, `settings_set` changes them, the snapshot shows them, and the app needs no new request. Cost: the rules must stop reading `Settings` for taste and take a resolved type instead.
- *B, a file of its own.* Cleaner to look at, but a job, the snapshot, the backup before an upgrade (PU-10) and the replay would each have to learn a second file.
- *C, ready-made sets* ("collector", "simple", "space saver"). One click for the user. Dropped: a set is a recommendation under another name, and D24 forbids it.

**How the rules take them.** The rules take `keep::Answers`, a type with no empty field, made by `Keep::answers()`, which fails while a question is open. A rule can therefore never run on a missing answer, and no rule can fall back to a default without the compiler showing it. The other way, `Option` fields read inside each rule, puts a hidden default at every place that reads one.

**How a disc waits.** *Before a job exists* (proposed): the gate that `staging_root` uses. *As a job in a new waiting state*: the job would hold a copy of settings without answers, which would then have to be replaced, against ENG-19, and the reducer would gain a state. Dropped.

## 5. Every reason for leaving something out

This is the full list at main `4b199eef`. "Choice" is the key of part 6.

A track stays only if every choice that applies to it lets it stay. A commentary in a language that was not chosen is left out although commentaries are kept. A track that two marks or a description name as two kinds is left out when one of the two kinds is.

These words are used throughout:

- **Marked**: the disc's flags, TheDiscDB, the disc's menu or the user says that a track is something other than the film's own sound or dialogue.
- **Suspected**: the content rule's verdict is `Commentary` or `CommentaryCrossLanguage`, the two that ask today.
- **Noted**: its verdict is `AdPattern`, `NoteAd` or `NoteCommentary`, which only leave a note today.
- **Programme sound**: a track that is neither marked nor suspected, and any track the user said "keep" to for this disc. A simpler copy counts with its track, never as one of its own.

### 5.1 Sound (`AudioDrop`)

| Reason | What it is | Choice |
|---|---|---|
| `Derived` | the simpler copy MakeMKV takes out of a better track | `simpler_copy`; it is never kept without its track |
| `Flagged`, bits 1 and 2 | the DVD marks it as director's comments | `commentaries` |
| `Flagged`, bit 4 | the DVD marks it as made for the visually impaired | `sound_for_blind` |
| `Secondary` | sound of the picture-in-picture window | `picture_in_picture` |
| `Duplicate` | the same packets as an earlier track that is kept, in any language; the film's own sound only beside a track that is the film's own sound too (KP1-E10), and never the track that others are measured against (KP1-E22) | `same_track_twice` |
| `Described`, `commentary` | TheDiscDB says so | `commentaries` |
| `Described`, `audio_description` | TheDiscDB says so | `sound_for_blind` |
| `Described`, `isolated_score` and `music_and_effects` | TheDiscDB says so | `music_only` |
| `UnwantedLanguage` | a language nobody asked for | `sound_languages` |
| `Menu`, `commentary` | the disc's menu says so | `commentaries` |
| `Menu`, `audio_description` | the disc's menu says so | `sound_for_blind` |
| `Remembered`, `Reviewed`, the user said "drop" | the user's answer for this very disc | none: it is the user's word already (part 9.1) |
| `Remembered`, `Reviewed`, the user said "commentary" | the user's word on what the track is, not on whether it stays (D23) | `commentaries`, with a reason of its own |
| `NotFirst` (new) | not the first programme track of its language | `sound_tracks` |

A track with no language code passes the language choice whatever it says. That is doubt, not taste: lazymkv cannot tell what it is.

**`sound_tracks: "first"` in full.** It picks one track among the programme tracks of each chosen language, the first in the order of 8.6. Outside it, and so not touched by it: marked tracks that their own answer keeps, and tracks without a language code. A suspected or noted track is never the one picked while another programme track of its language is there. It is then kept beside that one when its kind's answer is `keep`, and left out when it is not. A track that is programme sound only because the user said "keep" to it is added and takes no other one's place: it is never the one picked (KP1-E14). The track that would be picked also stands first in its language when all tracks are kept (KP1-E11). A suspected track, or one the user only added, does not play first in the file while another one is there (KP1-E20).

### 5.2 Subtitles (`SubtitleDrop`)

Everything here is per language.

| Reason | What it is | Choice |
|---|---|---|
| `OtherLanguage` | a language nobody asked for | `subtitle_languages` |
| `DirectorsComments` | the DVD marks it as comments | `special_subtitles` |
| `OutsideDialogueGroup` | a full track that is not the dialogue: commentary or trivia, by timing or by TheDiscDB's description | `special_subtitles` |
| `ExtraDialogueTrack` | a third track of the same dialogue | `further_subtitles` |
| `Partial` | 150 events or more, but not a full track | `further_subtitles` |
| `ExtraForced` | a second track for the parts in another language | `further_subtitles` |
| `DerivedForcedOnlyUnused` | such a track that MakeMKV took out of another one, and that is not the one picked | `further_subtitles` |
| `ClosedCaptionsUnused` | a DVD's captions beside subtitles for the deaf that are kept already | `further_subtitles` |
| `DerivedForcedOnlyEmpty`, `NoEvents` | nothing is in it, in any language | none: an empty track |
| `Remembered`, `Reviewed`, the user said "drop" | the user's answer for this very disc | none, as above |
| the same, the user said "commentary" | what the track is. Today the word is stored as a drop; it gets a mark of its own | `special_subtitles` |
| `NotThatKind` (new) | an ordinary track or one for the deaf, when the language has both and one kind was chosen | `subtitles_for_deaf` |
| `PartsOnly` (new) | the track for the parts in another language, when it is not wanted | `foreign_parts` |

`NoEvents` has a second meaning today: step 10 measured nothing for the stream. Part 10 separates the two, so that a stream nobody measured is never called empty.

A subtitle track with no language code is judged with the English ones when English is chosen, as today. When it is not, the track is kept, since lazymkv cannot tell what it is. With "No subtitles" it is left out like every other.

### 5.3 Titles (spec 8.2 to 8.5) and picture

| Where | What is left out | Choice |
|---|---|---|
| MakeMKV, `minlength_s` | a title under two minutes; MakeMKV does not even list it | none: a technical setting. The questions say that such clips are not seen |
| MakeMKV, `MSG:3309` | a title equal to one it lists already | none: a repeat |
| MakeMKV, `MSG:4047` | a track that turned out empty | none: an empty track |
| 8.2 filter, `is_menu_loop` | a title without sound, with chapters closer than two minutes on average, or with one clip repeated | none: a menu loop. For extras part 9.5 narrows it |
| 8.2 filter, no duration | a title MakeMKV gives no length | none: it cannot be judged or checked |
| 8.3 rule 1, `by_database` | every item on a film's disc that is not `MainMovie`, and every title without an item | `extras` |
| 8.3 rule 2, `by_labels` | every title without a label, once one title has one | `extras` |
| 8.3 rule 2, `by_labels` | the `_Narrative` variant of a cut | `sound_for_blind` |
| 8.3 rule 2, `coverage` | a cut's variants made for other languages | `sound_languages` |
| 8.3 rule 3.1, 8.5 | a title that only plays other titles in a row | none: it repeats them |
| 8.3 rule 3.2, `feature_min_minutes` | a title too short to be the film | `extras` |
| 8.3 rule 3.3, `RIVAL_BAND` | a title over 45 minutes but more than 10% shorter than the longest | `cuts` when it is another version by the clips it shares with the film, else `extras`; on a DVD always `extras` (part 9.6) |
| 8.3 rule 3.3, `PartOfTheFilm` | a title over 45 minutes that is one clip, which the longest title plays too | none: a part of the film |
| 8.3 rule 3.4, `siblings`; 8.5, a group's further titles | a second playlist of the same segments | none: the same picture again |
| 8.4 | nothing: every cut that is found is kept today | `cuts` |
| 8.5, `LeftOut::Picture`, `Rate`, `Lengths` | a TV title suggested as not wanted | `extras` |
| 8.5, `by_discdb` | titles whose item is no episode, and titles without an item | `extras` |
| 8.5, `unmapped` | titles outside 15 to 120 minutes | `extras`. The job is held in any case, and its sheet names them, since a short one may be an episode |
| `PlannedRole::NotWanted`, `TitleRole::Ignored`, a remembered or assigned list of titles | the user's answer for this very disc | none, as above |
| 8.8, `fallen_back` | titles after the first `direct_candidates_max`, when a whole-disc copy of an unsure disc failed | none: an emergency limit. The job is held, and a note names the titles that were not ripped |
| 9.3, `ALL_TRACKS_SELECTION` and `FALLBACK_SELECTION`; 8.10, `layout`; `reconcile` and `verify`, which do not expect it | 3D picture | `picture_3d` |

Extras come after the film's titles in the plan and never count towards `direct_candidates_max` or the choice between direct and copy.

Not every title of these rows is an extra (KP6-R1, 2026-12-29): one that only repeats what is filed or another extra is
none, since some discs list hundreds of titles made of the film's own parts. The rule is in part 9.5.

**The test.** `AudioDrop`, `SubtitleDrop` and `LeftOut` each get `choice()`, a `match` without a wildcard that returns `Governs::Choice(..)` or `Governs::Fact("why")`. A new variant does not compile until it names its choice (D24, D23). The title rules have no such type, so their rows are a table in `core::keep` that a test runs on made-up discs, one for each row.

## 6. The settings

One new key, `keep`, an object. Every value is `null` until the user answers. `null` means "not answered" and never "today's rule". An open question is no settings problem, so other settings can still be changed.

| Key in `keep` | Values |
|---|---|
| `scope` | `"everything"`, `"choose"` |
| `sound_languages` | `"every"`, or a list of `"own"` (the film's own language) and language codes |
| `sound_tracks` | `"every"`, `"first"` |
| `commentaries` | `"keep"`, `"leave_out"` |
| `sound_for_blind` | `"keep"`, `"leave_out"` |
| `music_only` | `"keep"`, `"leave_out"` |
| `picture_in_picture` | `"keep"`, `"leave_out"` |
| `simpler_copy` | `"keep"`, `"leave_out"` |
| `same_track_twice` | `"keep"`, `"leave_out"` (of the second copy) |
| `first_language` | `"own"` or one language code |
| `first_track` | `"speakers"`, `"quality"` |
| `first_subtitles` | `"none"`, `"own"` or one language code |
| `subtitle_languages` | `"every"`, `"none"`, or a list of `"own"` and language codes |
| `subtitles_for_deaf` | `"both"`, `"ordinary"`, `"for_deaf"` |
| `foreign_parts` | `"keep"`, `"leave_out"` |
| `special_subtitles` | `"keep"`, `"leave_out"` |
| `further_subtitles` | `"keep"`, `"leave_out"` |
| `cuts` | `"every"`, `"longest"`, `"cinema"` |
| `extras` | `"keep"`, `"leave_out"` |
| `picture_3d` | `"keep"`, `"leave_out"` |

- `scope: "everything"` answers every key but three. `first_language`, `first_track` and `first_subtitles` say what plays first and not what is kept, so they are still asked. The other keys keep whatever they hold, for a user who goes back to `"choose"`.
- `first_subtitles` is not in 13.1's table (KC-2). Rule 8.10 shows English subtitles by itself when a film plays in another language. That is a taste of the same kind as the two keys on what plays first.
- `asked`, a number, is the version of the set of questions that was complete when the last one was answered (part 9.7).
- Language codes are ISO 639-2; the two-letter and the other three-letter form are read too (`core::lang`). `"own"` is the original language TMDb gives. While it is unknown it adds nothing, and the job asks as today when no track then fits.
- `prefer_most_channels` and `original_language_first` leave section 14. They are still read, so that an old settings file and an old job folder load, and `settings_set` refuses them with the name of the new key.
- `keep_tuning_evidence` gets the default off. This also lets a new user save the settings one step at a time: today the defaults have a problem of their own (no `tuning_root` while the evidence is on), and `settings_set` refuses every change while a problem is left. An installation whose `settings.json` names it keeps its value; `settings_set` writes the whole file, so any installation that was ever set up names it. The plan checks this on the owner's machine before the change is installed.
- What `Answers` holds where a question was not shown:

| Not shown because | Value |
|---|---|
| `scope` is `"everything"` | every language, every track, both kinds, every version, `keep` for the rest |
| `sound_tracks` is `"first"` | `simpler_copy` and `same_track_twice`: `leave_out` |
| only one language can be kept | `first_language`: that one |
| `subtitle_languages` is `"none"` | no subtitle track is kept, and none shows by itself |
| lazymkv cannot keep it yet (`picture_3d`) | `leave_out`, and the texts say so |

- Two types: `Keep`, the group as stored, with `Option` fields; and `Answers`, resolved, without. `Keep::open()` lists the open questions, `Keep::answers()` gives `Answers` or that list.
- `Answers::before_choices(settings)` is the fixed rules of today, with the two old keys. It serves the job folders written before this change, and the replays and golden files, whose plans and decisions must not change. It alone also sets a mark in `Answers` for two things no answer expresses: a shorter version is dropped silently (9.6), and every recorded result is read, due or not (10.1). It is never used for a new job.

**Old and new job folders.** A job folder whose `settings.json` has no `keep` key was made before this change and is decided by `before_choices`, also when it is filed again after a review.

## 7. The questions

They live in `core::keep::questions`: for each its key, its page, its text, a detail line, whether one answer or several can be given, its answers with what each gives and leaves out, and when it is shown. No other place holds a question's text. The app links `core`, so nothing goes over IPC but the answers.

The owner read the wording on 2026-12-28, on the stand-in run of `lazymkvctl keep ask`, and left it as it is (KO-8). Every text says "movie", not "film", as the owner decided for the app (its design, TO-4). Three lines stand above the first question: "lazymkv copies a movie from the disc into your library. These questions are about what goes into the file. lazymkv starts no new disc until every question is answered." (the third: KP3-E30) The pages on sound and subtitles each show this line once, with the value of `retention_days`: "What is left out can be had again only from the disc, or from lazymkv's own copy, which is deleted 7 days after the movie is filed, or earlier when room is needed." The page on the rest of the disc shows: "What is left out here is not copied at all. It can be had again only from the disc."

**First.**

| Question | Answers |
|---|---|
| `scope`: Should lazymkv keep everything that is on a disc, or do you want to choose? | **Everything.** You get every version of the movie that lazymkv finds, every sound track, all subtitles and all extras. Only clips under two minutes are left out. The 3D picture is not kept yet. / **I choose.** You get what you pick in the next questions, and the rest is left out. |

A detail line says what each costs: "Everything makes larger files and takes longer. With Everything up to 3 more questions follow, with I choose up to 18, a few at a time." (the numbers are those of today's questions, and a test counts them: KP3-E30) The three questions on what plays first come with either answer.

**Sound.** Several answers can be given to the first question.

| Question | Answers |
|---|---|
| `sound_languages`: In which languages do you want the sound? | **The movie's own language.** The one it was made in. / **(any language of the list).** / **Every language on the disc.** Detail: You get the tracks in the languages you pick. Tracks in other languages are left out. A movie that has none of your languages waits and asks you. |
| `sound_tracks`: A disc often has several sound tracks in one language, such as one for many speakers and one for two. Which do you want? | **Every one of them.** You get them all and can switch between them in your player. / **One for each language.** You get the one that would play first. The others are left out. |
| `commentaries`: Some discs have a track on which the makers talk over the movie. What should happen to it? | **Keep it.** You get it as a further sound track, if it is in one of your languages. / **Leave it out.** The file is without it. Where lazymkv is not sure what a track is, the track stays in or lazymkv asks you. |
| `sound_for_blind`: Some discs have a track on which a voice describes the picture for blind viewers. What should happen to it? | **Keep it.** You get it as a further sound track, if it is in one of your languages. / **Leave it out.** The file is without it. Where lazymkv is not sure what a track is, the track stays in or lazymkv asks you. |

**Rarer sound tracks.**

| Question | Answers |
|---|---|
| `music_only`: A few discs have a track with only the music, or only the music and the effects. What should happen to it? | the same two answers as for `sound_for_blind` |
| `picture_in_picture`: Some discs can show a small second picture over the movie, with its own sound. What should happen to that sound? | **Keep it.** You get the sound as a further track, without its small picture, if it is in one of your languages. / **Leave it out.** The file is without it. |
| `simpler_copy`: Some tracks carry a simpler copy of themselves for older equipment. What should happen to the copy? | **Keep it.** You get it as a further sound track, which older equipment can play. / **Leave it out.** You get only the full track. On older equipment the player has to convert it. |
| `same_track_twice`: Now and then a disc holds exactly the same track twice. What should happen to the second one? | **Keep it.** You get both. / **Leave it out.** You get one of them. |

**Subtitles.** Detail on the page: "lazymkv can read English subtitles and tell what they are. In other languages it goes by what the disc or an online list of discs says, and keeps a track when it is not sure."

| Question | Answers |
|---|---|
| `subtitle_languages`: In which languages do you want subtitles? | **The movie's own language.** / **(any language of the list).** / **Every language on the disc.** / **No subtitles.** Detail: You get the subtitles in the languages you pick. Subtitles in other languages are left out. |
| `subtitles_for_deaf`: Some subtitles are made for the deaf and hard of hearing. They also say who speaks and which sounds are heard. If a movie has these and ordinary ones, which do you want? | **Both.** You get both and can switch between them. / **The ordinary ones.** You get these, and the ones for the deaf and hard of hearing are left out. / **The ones for the deaf and hard of hearing.** You get these, and the ordinary ones are left out. Detail: If a language has only one of the two, that one is kept. |
| `foreign_parts`: Some subtitles appear only when somebody in the movie speaks another language. What should happen to them? | **Keep them.** You get one such track for each of your languages. / **Leave them out.** The file is without them. |
| `special_subtitles`: Some subtitles are no dialogue: a written commentary, facts about the movie, or song texts to sing along. What should happen to them? | **Keep them.** You get them as further subtitles. / **Leave them out.** The file is without them. Where lazymkv is not sure what a track is, the track stays in or lazymkv asks you. |
| `further_subtitles`: Some discs have the same subtitles more than once, or short ones that fit no kind above. What should happen to them? | **Keep them.** You get them as further subtitles. / **Leave them out.** The file is without them. |

**What plays first.** These come last of the track questions, because they offer the languages chosen before. The movie's own language is offered only where it can be kept, like every other (KP3-E3).

| Question | Answers |
|---|---|
| `first_language`: When a movie has more than one of your languages, which one should play first? | **The movie's own language.** / **(each language that can be kept).** Detail: It plays when you start the movie. The others are in the file too, and you can switch to them in your player. |
| `first_track`: One language can have two tracks: one for more speakers, and one that is less compressed. Which one should play first? | **The one for more speakers.** Unless it is very heavily compressed. / **The less compressed one.** Also when it is for fewer speakers. Detail: For example, an old movie can have its original stereo sound in full quality, and a newer surround version that is compressed. The one you choose plays when you start the movie. The other one is in the file too, or left out if you chose one track for each language. |
| `first_subtitles`: When a movie plays in another language, which subtitles should show by themselves? | **The movie's own language.** / **(each language that can be kept).** / **None.** Detail: This also goes for subtitles for the parts in another language, if you keep them. You can switch subtitles on and off in your player. |

**The rest of the disc.**

| Question | Answers |
|---|---|
| `cuts`: Some discs hold a movie in more than one version, such as the cinema version and a longer one. Which do you want? | **Every version.** You get each as a file of its own. / **The longest.** You get this one, and the others are left out. / **The cinema version.** You get this one, and the others are left out. Detail: If lazymkv cannot tell which is which, the disc waits and asks you. |
| `extras`: Many discs have extras: making-of movies, trailers, deleted scenes. What should happen to them? | **Keep them.** You get each as a file of its own beside the movie. Copying the disc takes longer. Clips under two minutes are left out. / **Leave them out.** You get the movie without them. Copying the disc is quicker. |
| `picture_3d`: Some discs hold the movie in 3D as well. What should happen to the 3D picture? | to be worded after a 3D disc was tried (KO-7) |

**When a question is not shown.** Such a question is not open either.

- With `scope: "everything"`: all but the three on what plays first.
- `first_language`: when only one language can be kept. `simpler_copy` and `same_track_twice`: with `sound_tracks: "first"`.
- The four subtitle questions after the first, and `first_subtitles`: with "No subtitles".
- `picture_3d`: until lazymkv can keep it (part 12, KO-7). Until then "Everything" says so itself: "The 3D picture is not kept yet." It never promises what is not built. `extras` is asked since 2026-12-29.

**How they are shown** (KC-6). Answers stand in the order above, in the same type, with no mark. Enter or "Skip" leaves a question open and moves on.

**The refusal.** `Keep::problems()` gives plain sentences and `settings_set` refuses the set, as it does today:

- `sound_languages` as an empty list: "With no language chosen, every movie would be without sound. Choose at least one language, or every language on the disc."
- `first_language` or `first_subtitles` in a language that is not kept: "German cannot play first, because sound in German is not kept."
- `subtitle_languages` as an empty list, `own` as the first language when it is not kept, and subtitles that show by themselves in a language that is not kept: a sentence of the same kind each (plan 3, Task 1).
- A code nobody knows: "\"xx\" is not a language lazymkv knows."

A list that lacks the film's own language is accepted: a German film collection may be German only. No single disc is filed silent either, nor with nothing but a commentary. When no programme sound would be kept, the job is held with `no_wanted_audio`, and the sheet offers the languages the disc has (KO-3). The review also refuses to drop every sound track of a title that has sound (KC-9).

**Saying it back.** `core::keep::say_back(&Answers, retention_days)` builds a few sentences from the answers, one each for sound, subtitles and versions, then one for everything left out. It is shown before the answers are saved, and any time later. The sentence on tracks lazymkv is not sure about stands there whenever a kind is left out that it can be unsure about (KP3-E4). With `retention_days` 0 the copy "is deleted soon after the movie is filed". An example:

> You get the sound in the movie's own language and in German, every ordinary track of them. German plays first. Of two tracks in one language, the one for more speakers plays first, unless it is very heavily compressed. Tracks on which the makers talk over the movie are kept.
> You get subtitles in German. They show by themselves when a movie plays in another language. If a language has ordinary ones and ones for the deaf and hard of hearing, you get both. Subtitles for the parts in another language are kept.
> You get every version of a movie that lazymkv finds.
> Left out of the file: sound in other languages, the voice that describes the picture for blind viewers, tracks with only music or only music and effects, the sound of a small second picture, simpler copies, second copies of a track, subtitles in other languages, subtitles that are no dialogue, and further subtitles. They can be had again only from the disc, or from lazymkv's own copy, which is deleted 7 days after the movie is filed, or earlier when room is needed. Where lazymkv is not sure what a track is, the track stays in or lazymkv asks you.
> Not copied at all: extras and the 3D picture. They can be had again only from the disc.

With extras kept, the sentences on versions go on with "You get the extras of a disc, each as a file of its own beside
the movie.", and the last line names only the 3D picture.

## 8. Before the answers are there

- The engine tests `Keep::open()` where a new job would be made: the `NewJob` arm of `route`. While a question is open no job is made and the disc stays in the drive. A disc that comes back for a job that exists, and one ripped already, go on as today.
- The snapshot gains `keep_open`, the keys still open, and `discs_waiting`, one entry for each drive whose disc waits at the gate, with the drive, the disc's label and the reason in a sentence. This also covers a disc that waits for `staging_root` or for a setting with a problem.
- One notification for each time a disc is put in, however often the settings change while it waits: `waiting` with the new reason `answers`: "The disc in drive D: waits. lazymkv has to know first what to keep. Answer its questions with lazymkvctl keep ask." ("in the app, or" comes with the app.)
- When the last answer is saved, `present_discs_arrive` starts the waiting disc, as it does for `staging_root`.
- Jobs that exist go on: each has its own answers.
- The same gate asks a second thing, for the app (its design, 9.2): while the setting `setup_done` is not on, no new job starts, and the snapshot says "the set-up is not finished yet." An installation with a `staging_root` from before the key counts as set up. It sends no notification.

**`lazymkvctl keep`:**

| Command | What it does |
|---|---|
| `keep` | says back what is kept, and names the questions still open |
| `keep ask` | asks the open questions, then says the answers back and asks whether to save them; nothing is saved without a `y`; when the save fails, the answers are printed as one `keep set` line (KP3-E28) |
| `keep ask --all` | asks every question again; Enter leaves the earlier answer as it is, and the earlier answer is shown |
| `keep set "KEY=VALUE" ...` | changes single answers, then says them back, also while other questions are open (KP3-E29); `"KEY="` opens a question again. All three say when the set-up is not finished yet, since no disc starts before (KP3-E33) |
| `keep --json` | the group as stored, the open questions and the said-back sentences |

```
Sound, 3 of 4

Some discs have a track on which the makers talk over the movie. What should happen to it?

  a  Keep it.       You get it as a further sound track, if it is in one of your languages.
  b  Leave it out.  The file is without it. Where lazymkv is not sure what a track is, the track
                    stays in or lazymkv asks you.

a or b, or Enter to leave this open:
```

## 9. The points 13.1 left open

### 9.1 Order of authority

1. An answer the user gave for this disc: in this job's review, else remembered from an earlier rip of it.
2. The general answers the job was made with.

What a track *is* stays a separate matter (D23): marks, databases, menus, measures and the user's word "commentary" say that, and no answer changes it. Where lazymkv does not know what a track is, it keeps it or asks.

A job keeps its answers, so a change counts from the next disc. Nothing filed is changed. While a film's raw copy is kept, its tracks can still be changed in review.

**Remembered decisions need a mark.** `decision::remember` stores the role of every title and the outcome of every track, also those that only the general rules decided. After the user changes a general answer, a second rip of that disc would follow the old one. So the file gets two things (KC-11):

- `by`, `"user"` or `"rules"`, for the list of titles and for each track. What the sheet asked about is the user's once the sheet is approved, also when the user left it as it stood: the tracks or titles that the question was about, not every line that stands beside them (plan 3, KP3-R13). So is each line the user named, also with the word that stood there already.
- The general answers it was made under.
- The user's word "commentary", beside keep or drop, for sound and subtitles. Else a commentary that was kept would come back as a plain "keep" after the user changed the general answer.

While these are still the user's general answers, the file applies whole, as today. Else only the user's own entries apply, with the film's identity, and the rest is decided anew. A file without the mark cannot say who decided. The owner decided on 2026-12-27 (plan 3, question 2, KP3-R11) that its entries then count as lazymkv's own: reading them all as the user's would leave every newly chosen language and every commentary out of a second rip. Only what the older rules cannot have written stays the user's.

**What is recorded at an approval** (KP3-R9, KP3-E11, KP3-E23). `review.json` holds `asked`, what the sheet asked about, and `named`, what the user said, also when nothing changes by it. An approval with either writes the remembered file. A "keep" of the user in a file that is not read whole counts without the place and the default that the rules wrote beside it (KP3-R14). While the general answers are the same, a disc that was approved is settled for its subtitles, unless the new job answers about them.

**No title without its own sound** (KC-9, KP3-R10, KP3-E19, KP3-E24). An approval or a re-filing that would leave a wanted title without the movie's own sound is refused. The refusal names the way out: "keep" on a special track, "not wanted" where another title is left, or `--all`, which lists the sound tracks in other languages too.

### 9.2 Other languages

- `keep::Languages`, made from the answers and `Wanted`, is the ordered list of languages. `Wanted` itself stays as it is written, since it stands in every plan document (KP1-R1). The language groups of 8.6 become one for each wanted language, in this order: `first_language`, then the list's order, or, where every language is kept, the film's own language and then the disc's order (KP1-E21), then no language. In existing documents `original`, `english` and `no_language` keep their spelling.
- The track that others are measured against is chosen before anything is measured, among the tracks that the disc's flags, TheDiscDB and the user do not mark: the first in the film's own language, whether that language is kept or not; else the first in a chosen language, in the order above. A track without a language is never it. A marked track the user said "keep" to is it only when its language has no other (KP1-E13). The menu's word and the measures do not move it, and the menu maps design's rules on a disputed reference (EO-3, EO-5, EO-11, MR-4) stay. For the owner's answers this is today's rule.
- The content rule compares sound levels and reads no words. It runs for any chosen language. It was measured mostly on English and original-language tracks, and it only ever asks.
- Subtitles in English keep all of 8.7. In every other language a track is left out only when it is empty, or on a mark of the disc or a description in TheDiscDB. Counts and timing drop nothing there, because they were measured on English tracks alone (KO-2). So all tracks of such a language that no mark explains are kept.
- What a track is called follows its language: "German", "German (SDH)", "German (Forced)". For a language that is not English those last two come from marks and from the counts of part 10.2, which only name and flag.
- The order of the subtitle languages is `first_subtitles`, then the list's order, or, where every language is kept, the disc's (KP2-E2). KP1-E21's rule for sound does not hold here: it is about what plays first.
- The default subtitle (8.10) for `first_subtitles: L`: when the sound that plays first is in L, the track in L for the parts in another language; when it is not, L's ordinary track, or the one for the deaf when that is the only one. For the owner's answers this is today's rule. With `"none"` no track is default.
- Review can act on subtitles in any chosen language. Today it ignores an answer for a track that is neither English nor without a language.
- The disc's menu is still played in English, since the role words are looked for in English. The player's sound and subtitle languages are `first_language` and `first_subtitles`, and English subtitles where that is `"none"` (the agent mode design, 8.8).

### 9.3 What is still asked in review

A point holds a job only if some answer to it could change what is kept.

| Reason | Raised when |
|---|---|
| `commentary_detected` | `commentaries` is `leave_out`; with `sound_tracks: "first"` only when the suspected track would otherwise be the one picked |
| `audio_reference_unclear` | `commentaries` is `leave_out`, or `sound_tracks` is `first`, or the levels ran because of the second row of 10.1 (the track to measure against is in a language left out: KP1-R10). The menu's doubt about that track also when a kind the menu names is left out (KP1-E17) |
| `subtitle_ambiguous` | the kinds in doubt are treated differently by the answers |
| `no_wanted_audio` | always, and now when no *programme* sound is kept: marked and suspected tracks do not count. A track without a language does not count either when programme sound was left out for its language |
| `original_language_missing` | the film's own language is among the chosen and no programme sound in it is kept. For an English film a track without a language is enough, as today. It stays a hold: it often means the wrong film or a wrong edition (KC-13) |
| `multiple_features`, `title_ambiguous` | as today, unless `cuts` settles it (part 9.6) |
| `unnamed_cut` | as today, but only for a cut that is kept |
| every other reason | as today: none is about taste |

Where a reason is not raised, its note is kept, so the sheet of a job held for something else still shows it.

### 9.4 Kept tracks that are not the film's own sound or dialogue

**Sound.** They get a name that says what they are, where lazymkv knows: "Commentary", "Audio description", "Music only", "Music and effects", "Picture in picture", each followed by the format as today. `mkvmerge`'s flags for commentary and for the visually impaired are set. They stand after all programme tracks and are never the default. A track lazymkv only suspects is named as today. A simpler copy stands right after its track, and one of a commentary is called and flagged as a commentary too (KP1-E23).

**Subtitles.** Two roles are added after forced, regular and SDH: `special` and `further`. They are named "English (Commentary)" where a mark or the reading says so, else "English (Other)", stand last, and are never the default.

**A cut's `_Narrative` variant** is ripped in place of the plain one when `sound_for_blind` is `keep` and it holds every track of the plain one; else the plain one is ripped, with a note. Of a cut's variants for other languages, the one with the most chosen languages is ripped, and a note names a chosen language that only another variant has.

### 9.5 Extras

- With `extras: "keep"` the plan adds each title of part 5.3's `extras` rows with the new role `Extra`. Titles that only repeat others and titles without a length stay out.
- **What only repeats** (KP6-R1). A title that TheDiscDB does not describe is left out when it repeats: on a Blu-ray,
  from 45 minutes on when part 9.6 would call it a version or a part of a filed title, a shorter one when all its clips
  are in one filed title, and one that lies whole in a longer extra; on a DVD, when it is as long as a filed title to 2
  seconds, or as all numbered episodes together to 5%. A title that TheDiscDB or the disc's labels call the film is
  never an extra. The rulings made while it was built, which add to this, are KP6-E4 to E7 and E16 in
  `docs/phase5/what-to-keep.md`.
- **Loops.** The chapter test of `is_menu_loop` also hits a reel of short scenes. For extras only two tests count: no sound, and one clip repeated. A note names the titles these leave out.
- **A play-all title on a DVD** is recognised by its length (PU-16; the main design, 8.3 rule 3.1). For extras, a DVD title about as long as all its episodes together is one, and stays out.
- **Where.** In the film's folder, or in the show's folder for a TV disc, under the folder names Jellyfin and Plex share: `Featurettes`, `Deleted Scenes`, `Trailers`, and `Other` for everything else, taken from TheDiscDB's type. A disc no database knows gets `Other` for all. These names come from the two servers' documentation as the designer knows it; the plan's first step tries them on the owner's Jellyfin, as experiment 9 did for cuts.
- **Name.** TheDiscDB's name for the title. Without one: `Extra 01 (12 min)`, numbered in the disc's order. For a show: `Season 01 Disc 2 - Extra 01 (12 min)`, and without a disc number the first eight signs of the disc's fingerprint stand in its place, so that two discs never use one name. A show's named extra has the season before its name: `Season 01 - Gag Reel`. An extra that is there already, by name and length, is not filed again (the plan's questions, 2026-12-27).
- **Tracks.** An extra keeps every track it has, but for copies of a track in the same extra, and an extra that only repeats another one is filed once (since 2026-12-30: `2026-12-30-repeated-extras-design.md`). FFmpeg reads the extras in which something may repeat, once the film is filed. No other pass runs over an extra, and nothing about it is asked.
- **It never holds the film.** An extra that cannot be read or filed is left out with a note, and the film is filed. If the job is held, its extras wait with it.
- **The order** (KP6-R4, R5). The film is filed first, and the same step then takes each extra. No check lets the film
  wait for the room of an extra: room is asked for one extra at a time, and one that does not fit is left out.
- **The disc** (KP6-R6). After the film's titles a read error, a drive fault, a second failed check or no room leaves
  one extra out. A disc taken out, the licence, too old a MakeMKV, the network and an unusable staging folder leave out
  it and all later ones. A lost share and a missing program wait, as for the film.
- **Filing** (KP6-R7). A failed extra is left out of this filing only, so the next filing tries again. A share that does
  not answer makes the job wait. `cancel` once the film is filed leaves out the extras that remain.
- A disc that holds only extras has no film to stand beside. It is held as today and is not part of this.

### 9.6 Several versions

- **Which are found.** Versions named by a label or by TheDiscDB are known as today. A title over 45 minutes that is more than 10% shorter than the longest is dropped silently today. On a Blu-ray, if it shares segments with the longest one, it is another version: it plays at least two different ones, and at least a quarter of them are in the longest title too. Plan 2 measured that limit on 2,150 public discs. A single segment that the longest title plays too is a part of the film. A version that shares nothing with the longest cannot be told from an extra; it is left out with a note when every version is wanted. More such titles than the disc could sensibly hold are decoys: none is ripped, and lazymkv asks, unless "The longest" is wanted (KP2-R2). With "Every version" it is kept and, as it has no name, asked about (`unnamed_cut`). With "The longest" it is left out with a note. On a DVD every title counts its segments from 1, so nothing can be read from them: such a title is an extra, and a shorter version may be missed there. Such versions are looked for only where neither a label nor TheDiscDB names the film (KP2-R1).
- **`longest` and `cinema` decide only where two or more versions were found.** A disc with one version is filed as today.
- **They settle a question only between versions that a label or a database names.** Where only the structure speaks, lazymkv asks as today, because the longest of several playlists may be a decoy. The planner's `theatrical` mark on a title found by structure does not count as a name. `longest` also asks when another version is within five seconds of the longest, or when a length is not known. `cinema` takes the only version named as it, or, where none is, the only one without a name when all others are named as something else; in every other case it asks. Beside a main movie of TheDiscDB without a name, a label alone does not name the cinema version (KP2-E20).
- **Two films on one disc are not two versions.** Where TheDiscDB lists several main movies, each item title must hold the film's title, with nothing or the name of an edition before and right behind it. Otherwise nothing is left out and lazymkv asks (KP2-R10, KP2-E17, KP2-E18).
- A version that is left out is not ripped.

### 9.7 Installations that have ripped before

They wait as a new one does (KO-1). The owner's is the only one, since there has been no release. The other way, today's rules until the user has looked, would let one installation run on a taste nobody was asked about.

**A question that a later version adds** (KO-4). Each question carries the number of the set it came with, and what lazymkv did before it existed. A user who had answered everything is not stopped. What the new question governs stays as it was before the update until it is answered, and lazymkv says so, once as a notification and always in status. Nothing changes behind the user's back. With `scope: "everything"` it is answered already, and lazymkv says what it now keeps in addition.

## 10. Passes that can change nothing are skipped (PU-8)

### 10.1 The table

A pass is skipped only when it is certain that nothing it finds changes what is kept or asked. In doubt it runs. An *open* track is one that is not marked, and is in a chosen language or without one. A simpler copy counts with its track. While nobody knows the film's own language, every language counts as chosen here. The cells below were corrected on 2026-12-27, when plan 4 was written and reviewed; its Task 2 holds every cell.

| Pass | Due when the answers are | And the title has |
|---|---|---|
| Sound levels (step 10a's decode) | `commentaries: leave_out`, or `sound_tracks: first` | the track to measure against (9.2) and another open track in a chosen language. A track that the user said "keep" to is measured like an open one, here and in the next row, marked or not. But not one without a language, nor one in a language that is neither chosen nor English nor the film's own: no result on these is read |
| the same | the film's own language is left out, or nobody knows it and the answers name other languages only | an open track in a chosen language, and an unmarked one in the film's own language to measure against (while that is unknown: the first one in a language not chosen). Else a lone commentary could be filed as the film's sound |
| Sound checksums (step 10a's MD5) | `same_track_twice: leave_out` | two tracks that would both be kept, of any kind and language, with the same format, byte count and frame count. Whatever that answer is, when the menu map is due and a track the user gave no word on is like the track to measure against in these three: the menu's word on the one counts for the other (KP1-E16). And when the levels are due and two of the tracks that are measured, the one to measure against among them, are alike in these three: a copy must not be measured against its twin |
| Subtitle timing and reading (step 10) | English is chosen, and not every kind of subtitles is kept, `both` for the deaf included: the text can put any kind in doubt | two or more tracks, English or without a language, that step 10 runs for today: beside a full one another full one, a short one, or the forced-only one made from it |
| the same | English is chosen, the answers name languages, and every kind of subtitles is kept | the same, and one of these tracks names no language: the text can say that it is not English, and it can then be left out |
| Menu map (agent mode) | `commentaries` or `sound_for_blind` is `leave_out`, or `sound_tracks: first` | two or more sound tracks, simpler copies aside, at least one of them one that would be kept |
| the same | any | the track to measure against is in a language that is not chosen, or it is in another chosen language than the film's own and a track without a language stands beside it. The same without a track to measure against, when the track beside it is one the user said "keep" to. The menu can say that the kept track is not the film's sound |
| Header check, remux, final check | always | |

With `scope: "everything"` nothing of this is due but the last row, for a film whose sound holds its own language. The film is remuxed and filed.

`sound_for_blind` alone does not make the levels due: the content rule only notes such a track and never asks about it, so its result changes nothing.

**The menu map's choices** (the agent mode design, 8.4). When a map is made, both kinds of choice with a role word are checked, as today. A menu that calls the main track a commentary drops nothing, so checking one kind alone could drop a track that the whole check keeps.

Two things make a pass run whatever the answers say: `keep_tuning_evidence` on, for the levels, the checksums, the timing and the reading as they run today; and later PU-18's sound match, for the levels of a held `tv_unmapped` job. **The decision reads only the passes that were due.** So the evidence setting never changes what is kept or asked. Only `before_choices` reads them all, as today.

In `core` this is `keep::passes(&Answers, &TitleFacts) -> Vec<(Pass, Due)>`, pure, with a reason for each pass in words. The engine only asks it.

### 10.2 The file's own counts

MakeMKV writes the number of frames and bytes of every track into the file, and `mkvmerge -J`, which Probe runs already, reads them in a second. Measured on the recordings on 2026-12-27, by a throwaway script:

- On all 69 subtitle tracks with a packet list, the count in the file equals the number of packets. A PGS track has about two packets for each event, a VobSub track one.
- Which tracks are full, and which are short, comes out the same from these counts as from the packet list on all 19 English tracks checked. The order by size is the same on all 7 titles with two or more.
- Of 13 different recorded files of film length, step 10 runs on 7 today, and the table calls it due for the same 7 under the owner's answers: 5 have two full tracks side by side, 2 have one and a DVD's closed captions. None has a short track that nothing marks.
- Two tracks with equal packets must have equal byte and frame counts. The one known second copy does. Among the English tracks of the 13 files, 3 files have such a pair, so the checksum pass would run on 3.

So the counts settle what 8.7 decides by counts, and only the comparison of start times and the reading need the extraction. Where step 10 is skipped, 8.7 uses these counts for full, short and forced, and to name and flag tracks. A missing count matters only for the checksums: such a pair counts as alike.

### 10.3 Measuring and keeping are two things

- Levels due, evidence off: `ffmpeg` decodes only the track to measure against and the tracks in question, and writes their level series into the job folder. No compact copy, no `tuning_root`. The series goes with the job's data.
- Evidence on: as today.
- Neither: no decode. The checksum pass runs alone if it is due.
- The passes a title gets are fixed before the first one runs and written to `<key>/passes.json` with their reasons. A restart follows that file. `staged_state` asks it which markers to expect, in place of the setting. A job folder without the file, from before the update, goes by the setting as today. The decision document says of each pass "ran", or "skipped: nothing it finds can change what is kept", so that a missing measure is never read as an empty track.
- Decide makes the table again for the plan it decides with, since an answer in review can change it, such as another film. If a pass is due then that was not run, or its results are missing, it asks, and a note says what was not measured.
- With the evidence on, a tuning folder can have another main track than today: the one the answers ask for.

What it saves, from the engine's own logs of nine recorded jobs with a full-length title: the level pass took 24 to 48 minutes, and the subtitle extraction 15 to 27 minutes in the four where it ran, the reading not counted. The rips took 46 to 110 minutes, and the remux, which always runs, 26 to 68. The owner's own films gain little, because the owner's evidence stays on. A user who wants only a dubbed language gains nothing on the levels: they are to tell a dub from a commentary. That is not proven yet: the spec's section 17, row 13, has no dub counted. Pull request 4's plan measures one first, and drops the second row of 10.1 if dubs come out as commentaries (KC-26). (Measured on 2026-12-28: they do not, 10.5.)

### 10.4 How it is proven

- A test walks every combination of the answers the table reads and checks each cell against a table written out in the test.
- A second test proves that a skip is safe. For every recorded title and every combination of answers, the decision is made with all recorded facts, and again with the facts of the passes that the table calls not due taken away. What is kept and what is asked must be the same.

### 10.5 Where the build differs

Each line changes the part it names. The rulings are in `docs/phase5/what-to-keep.md`, pull request 4.

- 2026-12-28, 10.1: an open track is one in a chosen language. A track without a language is a case of its own: it is never measured, but it can make the subtitle pass or the menu map due.
- 2026-12-28, 10.1: with agent mode off no menu map is due, and no checksums that only the menu could use.
- 2026-12-28, 10.1: no levels, checksums or subtitles are due for a title that is not wanted, nor for a file whose tracks do not match the disc's listing. The second is held for that already (KP4-R8).
- 2026-12-28, 10.2: names and flags follow the counts less often. In another language a short track is the forced one only when the parts in other languages are kept, else it is "(Other)" and never the default (KP4-E12). In English, TheDiscDB's word goes before a count, and a track without a language never goes before one that says English (KP4-E14, E15).
- 2026-12-28, 10.2: a missing count matters for subtitles too. Such a track is taken as full, and never goes before an English one with 150 lines or more.
- 2026-12-28, 10.3: when the levels and the checksums are both due, one decode gives both. The levels are of the asked tracks, the checksums of every sound track.
- 2026-12-28, 10.3: `passes.json` also says whether the evidence was wanted, and a restart follows that word and not the setting.
- 2026-12-28, 10.3: a job folder without the file goes by the setting only in a job from before the choices. A job with the answers gets a file, and its titles are measured again.
- 2026-12-28, 10.3: the measuring step makes the table again as well. When a late name asks for more than was measured, it deletes the old results and measures the title again (KP4-R7). Only Decide, which an answer in review starts alone, has to ask.
- 2026-12-28, 10.3: Decide asks only while a track that the pass was due for has no word of the user (KP4-E17, E19), and not about the subtitles of a disc that an earlier approval settled (KP3-E23). The checksums that only the menu needed are asked about only when the menu tells two alike tracks apart (KP4-E21).
- 2026-12-28, 10.3: the decision document has five words for a pass and not two: "ran", "skipped: nothing it finds can change what is kept", "due, but not measured: asked about instead", "due, but not measured: your answers settle it", and "ran for the tuning evidence only, not read".
- 2026-12-28, 10.3: a menu map is made only right after the rip, and not while the film's name is owed (KP4-E24). When an answer in review makes one due later, a note says that there is none.
- 2026-12-28, 10.3 and KC-26: the trial was made on the compact copies of four films. Ten dubs against the film's own track and eight pairs of dubs were all kept as they are, so the second row of 10.1 stays. Of five commentaries measured against a dub only one was certain, and the other four got a note (KP4-E2).
- 2026-12-28, 10.4: the second proof is made over made-up titles in CI, and over the recordings on the Mac, where they are. Six kinds of difference are allowed, each by its ruling and only with the answers it is about.

## 11. Saying when (PU-8)

- **Two times for each job:** when the disc is expected out, and when the film is expected in the library. Status and the snapshot carry both, as optional keys (`expected_disc_out_unix`, `expected_in_library_unix`).
- **How they are worked out.** Each finished step leaves its kind, its size (bytes, or events for the reading) and its seconds in `pace.json` in the data folder, ten of each kind; for the rip also the drive and the kind of disc. The estimate is the running step's rest at its own speed, plus each later due step at the middle speed of its kind, plus the jobs ahead in the file phase.
- **When it is not known.** The first job of an installation has no earlier speeds. Status then says "no estimate yet" for what it cannot know and never shows a built-in guess. A running step gives a speed after a twentieth of its work.
- **Shown** to five minutes: "Disc out at about 21:40. In the library at about 22:50, if nothing has to be asked." A held or waiting job has no time; status says what it waits for.
- **Progress.** Steps 10 and 10a report theirs: `mkvmerge`'s and `ffmpeg`'s own progress, and events read of events in all. The menu step reports that it runs, with its time limit.

This half needs no answers and can be built beside the rest.

## 12. The pull requests

Each gets its own plan. The order follows PU-9: languages first, the choices in `core` and the engine before the screens.

1. **The sound rules take the answers.** `core::keep` with `Answers` and `before_choices`; `Wanted` as a list; the sound choices of 5.1, the order, the names of 9.4; what is asked (9.3) for sound; the user's word "commentary" as a mark. Nothing a user can set yet: every caller passes `before_choices`, and every golden file stays as it is.
2. **The subtitle and title rules take the answers.** 5.2, versions (9.6), `_Narrative`, other languages for subtitles, in review too.
3. **The questions.** The `keep` settings, the texts, the refusals, the said-back sentences, the gate, `lazymkvctl keep`, the marks in remembered files. The app's `setup_done` stands at the same gate (part 8). The settings block that every plan and decision document carries changes here, and with it that block of the golden files, in a commit of its own. From here a user can answer, and the whole can be tried without the app.
4. **Skipped passes.** Part 10, the agent's part included.
5. **Expected times and progress.** Part 11. Independent of 1 to 4.
6. **Extras kept.** Part 9.5, and the question with it.

The 3D picture follows as a small one of its own once a 3D disc is there (KO-7).

1, 2, 3, 4 follow each other. 5 needs none of the others, but the menu runtime's step 3. 6 needs 3. Pull request 3 touches `owner.rs`, 4 and 5 `steps.rs`; PU-5, PU-6 and the menu runtime's step 3 touch both too, so each plan names what it waits for.

The app's design can start on parts 7 and 8 now. It should treat the texts as `core`'s and take the pages from `questions()`.

## 13. Testing and acceptance

- Whole test runs happen in GitHub's CI, on the three systems. On the Mac a task builds only the crate it changes, with one target folder for the whole build (the owner, 2026-12-27).
- Every recorded title decided with `before_choices` gives the same plan and the same decision as before, byte for byte. Only the settings block of these documents changes, in pull request 3.
- The owner's own answers, given as a user would give them, keep the same tracks as `before_choices` on every recorded title. Where they do not, the plan lists the title and why. One cause is expected: a shorter version that is dropped silently today (9.6).
- Texts: a test refuses the words "codec", "SDH", "forced", "PGS", "lossless", "bitrate", "channel", "default", "recommended", "usual" and "most people", and any format name, in a question or an answer. Another checks that every key has a question, every question says for each of its answers what is kept and what is left out, and every question can be left open.
- Refusals and the gate: engine tests with the stand-in tools. A disc put in before the answers waits; the last answer starts it; the job's folder holds the answers.
- Old folders: a job folder, a remembered file and a settings file from before load and decide as before.
- On real discs, each on the owner's word: a fresh data folder asks and waits; a film with a commentary that is kept, named and not asked about; a film with subtitles in a language that is not English; a film kept only in a dubbed language; an extra beside its film in Jellyfin. 3D cannot be tried: no 3D disc has been recorded (KO-7).
- Made-up titles for the cases no recording has: a lone commentary in the only chosen language, three languages of which the disc has the last, an untagged commentary, two equal marked commentaries.

## 14. What this changes in other documents

Applied by the pull request that builds each part.

| Document | Change |
|---|---|
| The spec, R1, R3 to R6, D2, D9, D12 to D14, D20 | marked: the owner's answers, no longer everybody's rule |
| The spec, D16, D19, P3 | evidence off for new users; the reading runs only where it is due |
| The spec, 6.4 steps 10 and 10a, 7 | the passes of part 10; measuring apart from keeping |
| The spec, 8.2 to 8.7, 8.10, 9.3 | the choices, the language list, programme sound, the names of kept tracks, versions, extras, 3D |
| The spec, 8.8, 11 | when a point holds; the order of authority; the mark in remembered files |
| The spec, 8.9 | the folders of extras |
| The spec, 12, 13, 14 | the reason `answers`; the two expected times; the `keep` group; the two keys that leave |
| The spec, 13.1 | points to this document; its table gains `first_subtitles` |
| The agent mode design, AM-3, 8.4, 8.8, 9 | a role drops a track only when the answer says so; no agent is started when its map can change nothing; the player's languages |

## 15. The owner's answers

The owner accepted all eight recommendations on 2026-12-27 ("Accept all eight"). Each point stands as it was put, and its recommendation is now the rule. Of KO-8, the owner read the texts on 2026-12-28: "Texts are good".

- **KO-1. Your own installation.** It waits until you have answered, as a new one does, or it goes on with today's rules until you have looked. *Recommended: it waits. You are the first to use the questions for real, and it takes one sitting.*
- **KO-2. Subtitles in other languages.** A track is left out only when the disc or TheDiscDB says what it is, so some users get a few too many; or 8.7's rules on counts and timing also drop there, unmeasured. *Recommended: only on the disc's or the database's word.*
- **KO-3. A disc with none of the chosen sound languages.** It waits and asks, or it takes the film's own language without asking. *Recommended: it waits and asks. It is rare, and either track may be wrong.*
- **KO-4. A question that a later version adds.** Section 13.1 says an open question is never filled in. So either the next disc waits until the new question is answered, or discs go on and everything stays as it was before the update until it is answered. *Recommended: everything stays as it was, and lazymkv says so. An update should not stop a disc at night.*
- **KO-5. A user who keeps commentaries.** PU-8 then skips the measuring, 24 to 48 minutes for each film. The price: a commentary that no mark names is not called one in the player, and could play first if it ranks first. The same holds for subtitles when every kind is kept: of two full tracks, the wrong one may show by itself. *Recommended: skip it. All tracks are in the file and can be switched to in the player.*
- **KO-6. Extras.** Built as the last of these pull requests, inside phase 5a, so that release 0.1 can go without them if they are late; or moved to 5b. Until they are built the question is not shown. *Recommended: last in 5a.*
- **KO-7. 3D.** Offered now although no 3D disc has ever been tried, or left out of the questions until one has. *Recommended: offer it only after one 3D disc was ripped and played; until then it is left out, and lazymkv says so.*
- **KO-8. The words of part 7.** *Recommended: a first reading now, since the app's design uses them, and a second before pull request 3 is merged, on a stand-in run of `lazymkvctl keep ask`.*

## 16. The designer's calls, for the owner to check

- **KC-1.** Up to 19 questions after the first one: one for each row of 13.1's table, and three on what plays first. None is merged with another.
- **KC-2.** `first_subtitles` is new, not in 13.1. "Everything" asks it too, with the other two on what plays first.
- **KC-3.** "One for each language" keeps the track that would play first, not one that lazymkv calls best.
- **KC-4.** A question on commentaries and one on sound for blind viewers stay two, though DVD marks and menus name them together.
- **KC-5.** With "Leave it out", sound for blind viewers that nothing names stays in the file without a question, as today. The question says so.
- **KC-6.** The order of the answers is fixed and the same everywhere: "Keep" before "Leave out".
- **KC-7.** The answers are one group in the settings, not a file of its own (part 4).
- **KC-8.** The disc waits at the gate, without a job.
- **KC-9.** The review refuses to drop every sound track of a title that has sound.
- **KC-10.** A list of sound languages without the film's own is accepted.
- **KC-11.** Remembered titles and tracks carry who decided them, and the file the answers it was made under. For files from before the mark see 9.1.
- **KC-12.** A change of the answers never touches a filed film or a running job.
- **KC-13.** `original_language_missing` still holds a job when the film's own language is wanted.
- **KC-14.** `longest` and `cinema` decide only between versions that a label or a database names.
- **KC-15.** Kept special tracks stand last, are named, and never play first.
- **KC-16.** An extra keeps all its tracks but copies (since 2026-12-30), is never asked about and never holds the film.
- **KC-17.** A sound track without a language code is kept whatever the languages are; a subtitle track too, unless no subtitles are wanted.
- **KC-18.** A kept kind must also be in a chosen language: a German-only user who keeps commentaries does not get an English one.
- **KC-19.** The menu map is not made when nothing it says can change what is kept, also for a user who set an agent command. Status says so.
- **KC-20.** No built-in speeds: the first job shows no estimate.
- **KC-21.** The menu is played in English whatever the languages are.
- **KC-22.** Whether a film is filed under its title in the user's language is another kind of taste. It is not asked here and noted for later (part 17).
- **KC-23.** The two old keys are read for old files and refused in `settings_set`.
- **KC-24.** Language codes are stored as ISO 639-2 and shown as names.
- **KC-25.** The user's word "commentary" in review says what a track is. Whether it stays follows the general answer.
- **KC-26.** For a user who does not want the film's own language, the levels are measured against a track in a language that is left out, so that no lone commentary is filed as the film's sound. This stands only if a trial on a dub shows that dubs are not taken for commentaries. (The trial of 2026-12-28 showed it, 10.5.)
- **KC-27.** A shorter version that is dropped silently today is asked about when every version is wanted.
- **KC-28.** A result that was measured only for the evidence never enters the decision.

## 17. Left to the builder, and left for later

To the builder: the names of types and functions, how the list of languages is shown in a terminal, the exact JSON of `passes.json` and `pace.json`, and how the page breaks fall in `lazymkvctl`.

For later: titles and folders in the user's language; reading other languages (later feature 10); ripping only what is kept (later feature 1); taste for one show or folder; a bonus disc filed beside its film.
