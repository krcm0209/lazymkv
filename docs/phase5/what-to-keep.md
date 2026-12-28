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

- Pull request 3 gives the answers. Until then nothing but tests uses other answers than today's.
- `would_leave_none` can now happen: the menu names the only track in a chosen language. The job is held with
  `no_wanted_audio`, without a note, and the sheet's sentence for that reason does not fit a track that is listed as
  kept. Pull request 3 writes the sentences that depend on an answer.
- Pull request 3 also makes the place in the user's "keep" optional. One case then needs a look: the only clear track in
  front has a place further back, and a suspected track moves up in front of another clear one. Today every "keep" has a
  place, and the sheet cannot make this case.
- A simpler copy of a commentary has the kind `commentary` in the decision, so the document no longer says that it is a
  copy.
- Pull request 4 measures by `tracks::audio::reference`, which gives the same track before and after the measuring.
