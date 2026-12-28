# lazymkv

**Insert a disc, walk away, and find the film in your library.**

lazymkv turns a small always-on PC with a Blu-ray drive into a ripping appliance. It drives
[MakeMKV](https://www.makemkv.com/) for you: it works out which film the disc is, rips only the main feature, keeps the
audio and subtitle tracks you want, and files the result under Jellyfin and Plex naming. There is no window to click
through, and the disc comes out by itself when it is done.

<p align="center">
  <img src="docs/images/walk-away.svg" width="880"
       alt="You insert a disc and walk away. lazymkv identifies it, rips the main feature, ejects the disc, picks the tracks and files the film, and notifies you when the disc is out and when the film is filed.">
</p>

> [!NOTE]
> **lazymkv is pre-release software.** Films on UHD and Blu-ray discs work from start to finish today, driven from the
> command line on Windows. So do TV discs, with your answers where no database maps the disc. A desktop app and a
> ready-made download are still to come. See
> [What works today](#what-works-today).

## Why lazymkv

- **No clicking.** Put the disc in. It comes out when the rip is good, and a notification tells you when the film is
  filed.
- **Only the film.** The main feature is ripped. Featurettes, trailers and the other titles on the disc are not.
- **The tracks you want.** Every English audio track is kept, and the film's original language when that is not
  English, with the best track first. English subtitles are kept: regular, SDH and forced.
- **Nothing is re-encoded.** Video and audio are copied as they are on the disc. The file is written once, with its
  languages, default track and flags set.
- **Named for your media server.** Files land as `Title (Year) {tmdb-ID}`, which Jellyfin and Plex both read, with
  versions and editions side by side.
- **It asks when it is unsure.** A disc it cannot place is still ripped and ejected. The job is then held until you
  have answered a few plain questions, and the answers are remembered for that disc.
- **One bad spot does not stop a disc.** The other titles are ripped, the disc comes out, and the message says which
  title is missing. Clean the disc and put it in again: only that title is ripped. Nothing of a TV disc is filed until
  its missing title is read.
- **It looks after itself.** If the network share drops or the disk fills up, the job waits and carries on by itself.
  Old rips are cleaned up after a few days.
- **Nothing to hunt down.** mkvmerge, FFmpeg and the OCR engine ship inside lazymkv, and nothing is downloaded while it
  runs. MakeMKV is the one program you install yourself.

## What ends up in the file

A disc holds far more than the film: extras, a dozen audio tracks, subtitles in every language. lazymkv keeps the film
as you would want to watch it.

<p align="center">
  <img src="docs/images/what-is-kept.svg" width="880"
       alt="What ends up in the file will be your choice, coming soon: everything on the disc, which is every version of the film, every sound track, all subtitles and all extras; or what you choose by languages, sound tracks, commentary, subtitles, versions and extras. You answer once, for every disc.">
</p>

- **Audio.** Every track in a wanted language is kept: English always, and the film's original language when it is not
  English, which then goes first. The track with the most channels leads; between equals, the one closest to the
  master (Atmos or TrueHD, DTS:X or DTS-HD MA). Exact duplicates are dropped.
- **Commentary.** A commentary or audio-description track is dropped once something confirms what it is, such as a
  flag on the disc or a database entry. A track that only looks like a commentary is kept. With
  [tuning evidence](#good-to-know) on, lazymkv also compares each extra track with the film's main track by its sound,
  and asks you when one sounds like a commentary.
- **Subtitles.** English subtitles that carry the dialogue are kept, the SDH track beside the regular one when the disc
  has both, and forced subtitles are flagged as forced. Commentary subtitles are never kept.
- **Chapters** are kept.

Today these rules are the same for everyone. **They will be yours to choose:** when the desktop app arrives, lazymkv
will ask what you want to keep before your first rip, in plain words and without steering you to an answer. Every track
or only some, which languages, commentaries, extras: you decide once, it counts for every disc, with or without
[agent mode](#agent-mode-read-the-discs-own-menu), and you can change your mind at any time.

## When lazymkv is not sure

Most of the work is deciding, and sometimes a disc does not give enough to go on: two titles that could both be the
film, two English subtitle tracks that say different things, a disc no database knows. lazymkv does not guess. It still
rips the disc and gives it back, so you never wait at the drive, and it holds the job until you have looked.

<p align="center">
  <img src="docs/images/outcomes.svg" width="880"
       alt="Four ways a job can go: filed when lazymkv is sure; held for review when it is not; waiting when the share, the disk space or the network is in the way; failed when something went wrong. Each sends its own notification.">
</p>

A review is a short sheet at the command line. It shows what lazymkv found, with lines read from each subtitle track
so that you can tell a film from its commentary at a glance, and asks only what it could not decide:

```text
> lazymkvctl review 3f9a61c20b7d4e58a1c6d2e9f0b47a13-1

Held since 15 Jan. Identified by TMDb (0.90). One point needs your answer.

1. Subtitles: two full English tracks that do not match each other.
   lazymkv cannot tell which one carries the film's dialogue.

   track 9   English  1,224 lines   "Where are you going?" / "[door slams]"
   track 33  English  1,410 lines   "Hi, I'm the director." / "We shot this scene in March."
   To watch first: \\nas\media\lazymkv-staging\3f9a61c20b7d4e58a1c6d2e9f0b47a13-1\rip\t00-00801\title.mkv

   As it stands: track 9 regular, track 33 regular.
   track 9 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop     [Enter = r]
   track 33 is:  r regular   s SDH   f forced   c commentary (dropped)   d drop     [Enter = r]

Files as: \\nas\media\Movies\Film (2019) {tmdb-12345}\Film (2019) {tmdb-12345} - 2160p.mkv
File it now?  y yes   n not yet   x discard the job     [Enter = n]
```

The subtitle lines in this example are made up. You do not need the disc for a review, and you
can change your mind after a film is filed for as long as its rip is kept (seven days unless you change it).

## Agent mode: read the disc's own menu

The menu is often the only place on a disc that says which version of the film **Play** starts and what each audio and
subtitle track is for. But a menu is made for a person with a remote. Agent mode hands the remote to an AI agent you
already use. While you are away, it explores the menu and lazymkv builds a map from it: every choice it found, what the
menu calls it, and which track or version of the film it selects.

Today lazymkv acts on the map in one way: a track the menu names as a commentary or an audio description is dropped
without a question to you. Everything else in the map is kept with the job as evidence, for later decisions to build on.

- **Your agent, your plan.** You choose the agent program, and it uses the sign-in it already has. A subscription plan
  works, and if you rip many discs it is generally much cheaper than paying by use.
- **Checked, not trusted.** What a choice does is taken from the menu player's own log, never from the agent's word. A
  track is dropped only when two separate runs of the agent agree on its name and lazymkv's own text recognition finds
  the word too.
- **Entirely optional.** It is off until you name an agent. Without one, or when the agent comes back with nothing,
  lazymkv decides as it always does.

> [!NOTE]
> **Agent mode is built, but you cannot switch it on yet:** the part that plays a disc's menu is not in the release zip.
> On the one real disc it has been through from start to finish, it mapped **Play** and every audio and subtitle
> choice correctly, and settled a commentary that lazymkv would otherwise have asked about.

Once that part ships, you will need Java 8 (64-bit;
[Eclipse Temurin 8](https://adoptium.net/temurin/releases/?version=8) is free), an agent program that runs from the
command line and can look at pictures, and one setting that names it. The agent runs with your own rights on your PC,
and what it sees of a menu goes to its maker's service; the details are in
[Before you turn it on](docs/menu-agent/agent-harness.md#before-you-turn-it-on).

It starts with Blu-ray and 4K discs whose menus are built with Java, which most are. Discs with simpler menus, and DVDs,
are planned next; until then lazymkv handles them as it does without agent mode.

## Where everything runs

<p align="center">
  <img src="docs/images/setup.svg" width="880"
       alt="A Windows PC with a Blu-ray or UHD drive runs MakeMKV, the lazymkv engine and the lazymkvctl command line. The engine asks TheDiscDB and TMDb which film a disc is, writes to your storage, and sends notifications to Home Assistant or any webhook. Jellyfin or Plex reads the library.">
</p>

- **The engine** runs in the background on the ripping PC. It watches the drive, runs MakeMKV and the bundled tools,
  and keeps every job's state on disk, so a restart picks up where it stopped.
- **`lazymkvctl`** is how you talk to it: status, settings, reviews.
- **Storage** is any local or network path. Rips go to a staging folder, and a film is moved into its place in the
  library only once it is complete, so your media server never sees a half-written file.
- **Notifications** are a small JSON message posted to a [Home Assistant](https://www.home-assistant.io/) webhook, to
  any other webhook, or to both. From there you can send them to your phone.

### Where a film lands

```text
Movies\
└── Film (2019) {tmdb-12345}\
    ├── Film (2019) {tmdb-12345} - 2160p.mkv                 the UHD disc
    ├── Film (2019) {tmdb-12345} - 1080p.mkv                 the Blu-ray from the same box, as a second version
    └── Film (2019) {tmdb-12345} - 2160p Extended Cut.mkv    another cut from the same disc
```

Jellyfin shows these as one film with several versions. The setting `edition_style` chooses how cuts are named:
`jellyfin` (above, the default), `plex` or `combined`. The Plex layouts follow Plex's naming rules but have not been
tried on a Plex server yet. lazymkv never overwrites a file it did not write itself; a clash is put to you as a review.
When two titles of a disc both look like the film and nothing names either, the review sheet shows how far each is
from TMDb's running time and, when exactly one fits it, suggests that one as the film and the other as a cut whose
name you type; this is tested on stand-in discs only.

## What works today

| Area | Today |
|---|---|
| Films on UHD and Blu-ray | **Working.** Proven on real discs from insertion to a filed film, including a disc with two cuts, a disc TheDiscDB did not know and a network cable pulled mid-rip. |
| DVD films | **Built, less proven.** DVDs go through the same steps, but none has been through a full acceptance run yet. |
| TV discs | **Working, proven on four real discs.** A TV disc that TheDiscDB knows is filed episode by episode into `tv_root`; proven on one Blu-ray and one UHD. Any other TV disc is recognised and ripped, then held with a sheet that suggests an episode for each title, and a title that looks like a special feature as not wanted; you confirm the show, the season and the episodes with `lazymkvctl review`, and it is filed; proven on the two UHD discs of one season. Changing an episode's number after filing is proven on a real disc too. **Tested on stand-in discs only:** two discs of a season ripped before you review either, a DVD season, a disc with a play-all title and no single episodes, two shows on one disc, and a TV disc where lazymkv finds no title it can plan, which is copied whole instead and answered on the same kind of sheet, with only the titles you name extracted (a DVD is never copied). |
| Desktop app | **Not yet;** its first version is planned, with an installer. Everything is done with `lazymkvctl`. |
| Download | **Not yet.** No release has been published; the first test release is planned with the first version of the app. Until then you build the release zip yourself (below). |
| Start at sign-in | **Not yet**, except through `scripts/engine-task.ps1`, which is written for the maintainer's machine ([Scripts you can ignore](CONTRIBUTING.md#scripts-you-can-ignore)). You start the engine after signing in. |
| Agent mode | **Built, not usable yet.** Proven on one real disc; the part that plays a disc's menu is not in the release zip yet. See [Agent mode](#agent-mode-read-the-discs-own-menu). |
| Linux and macOS | **Later.** The engine runs on Windows only. |

## Getting started

You need:

- A Windows PC with a Blu-ray or UHD drive that MakeMKV can read, and an administrator account. It does not need to be
  fast: lazymkv was built on a four-core Celeron with 8 GB of memory.
- [MakeMKV](https://www.makemkv.com/) 2.0.0 or later, installed and registered.
- A free [TMDb](https://www.themoviedb.org/) account and its API read access token.
- A folder for rips in progress and a folder for your film library, on a local disk or a network share.

Then:

1. **Get the release zip.** Until the first release is published, make it yourself: fork this repository, run the
   **Release** workflow from the fork's Actions tab, and download its `lazymkv-release-dry-run` artifact, which holds
   `lazymkv-<version>-windows-x64.zip`. Or [build from source](CONTRIBUTING.md#building-and-running-from-source).

2. **Extract it** into a folder only administrators can write, such as `C:\Program Files\lazymkv`. lazymkv refuses to
   use bundled tools that another program could have replaced.

3. **Start the engine** from an elevated PowerShell (Run as administrator), and leave that window open:

   ```powershell
   cd 'C:\Program Files\lazymkv\lazymkv-<version>\bin'
   .\lazymkv-engine.exe
   ```

4. **Tell it where things go.** In a second elevated PowerShell, in the same `bin` folder, save this as
   `my-settings.json` with your own paths, and load it:

   ```json
   {
     "staging_root": "\\\\nas\\media\\lazymkv-staging",
     "movies_root": "\\\\nas\\media\\Movies",
     "tv_root": "\\\\nas\\media\\Shows",
     "keep_tuning_evidence": false
   }
   ```

   `tv_root` is where TV episodes go. Leave it out and a TV disc is held until it is set.

   ```powershell
   .\lazymkvctl.exe settings set my-settings.json
   ```

5. **Give it your TMDb token**, and a webhook if you want notifications. Each value is read from the prompt, never
   from the command line:

   ```powershell
   Read-Host 'TMDb token' | .\lazymkvctl.exe secret set tmdb_token
   Read-Host 'Webhook URL' | .\lazymkvctl.exe secret set ha_webhook_url
   ```

6. **Check the setup.** The self-test looks for MakeMKV and the bundled tools, tries each folder, and tests the token
   and the webhook:

   ```powershell
   .\lazymkvctl.exe selftest
   ```

7. **Insert a disc.** Follow along with `.\lazymkvctl.exe watch`, or walk away.

## Everyday commands

| Command | What it does |
|---|---|
| `lazymkvctl status` | Every job, the settings and the self-test, at this moment |
| `lazymkvctl watch` | The same, live |
| `lazymkvctl review JOB` | Show a held or filed job's sheet and answer its questions, a TV job's show, season and episodes included |
| `lazymkvctl approve JOB` | Accept a held job as it stands |
| `lazymkvctl retry JOB` | Try a failed job again, or check a waiting one now. A job whose disc came out because a title could not be read needs no command: put the disc in again |
| `lazymkvctl discard JOB` | Give up on a job and delete its rip; a filed film is never touched. Add `--remember "tv 12345"` to a held job and the disc is planned as that show (or `"movie 12345"`, as that film) when you put it in again |
| `lazymkvctl rip-again JOB` | Let a disc that was already ripped be ripped again |
| `lazymkvctl history` | Older finished jobs |
| `lazymkvctl report JOB` | Write a text file about one job for a bug report, without your account's name and your folders; it is sent nowhere. `--small` leaves out which disc it is |
| `lazymkvctl score` | How many discs were filed without a question, why the others asked, and how many were corrected later; the counts are sent nowhere |
| `lazymkvctl sessions` | The seasons started from TV discs, with the episodes each has so far |
| `lazymkvctl sessions close ID` | Mark a season as complete |
| `lazymkvctl sessions forget ID` | Delete a season's record; no job and no file of the library is touched |
| `lazymkvctl settings get` | Show the settings |
| `lazymkvctl stop` | Shut the engine down |

`lazymkvctl --help` lists the rest.

## Good to know

- **Network shares.** The engine runs as administrator, because MakeMKV needs that to reach the drive, and on current
  Windows an elevated program may not see the share login your account has saved, nor save one. If the self-test
  cannot reach a share, give lazymkv its own login for it once: open a Command Prompt that is **not** elevated, go to
  the `bin` folder, run `.\lazymkvctl.exe share-login \\server\share`, and type the share's user name and password at
  its prompts. The engine uses that login whenever the share refuses its own access. Do it again after the password
  changes. (Running `net use \\server\share` in an elevated prompt after each sign-in also works.)
- **The engine's window.** Closing it stops the engine at once, whatever it is doing. `lazymkvctl stop` is the safe
  way: it refuses while a step is running unless you add `--force`.
- **Whole-disc copies.** When lazymkv cannot narrow a film down to a few titles, or finds no title of a TV disc it can
  plan, it copies the whole disc and asks you afterwards; a DVD is not copied. Scanning such a copy needs MakeMKV 2.1.0
  or later.
- **Replacing a film.** After lazymkv replaces a file at the same path, refresh that film's metadata in Jellyfin.
  Jellyfin otherwise keeps the old file's list of tracks, and playing with one of them fails.
- **Languages.** The wanted languages are English and the film's original language, and only English subtitles are
  kept. These are not settings yet; [they will be](#what-ends-up-in-the-file).
- **Privacy.** [What leaves your PC](docs/privacy.md) lists all that lazymkv sends, to whom, why, and what you can
  turn off.
- **Tuning evidence.** The settings above turn `keep_tuning_evidence` off, which is the simple choice. With it on
  (the default), lazymkv also measures every audio track, which is what lets it ask about a likely commentary, and
  keeps what it measured so that its rules can be tuned later. That needs a `tuning_root` folder outside staging and
  the library, takes about 1.5 GB for a long film with six audio tracks, and is never cleaned up automatically.

## Contributing

Bug reports, problem reports about discs that lazymkv gets wrong, and code are all welcome.
[CONTRIBUTING.md](CONTRIBUTING.md) covers building from source, the tests, the layout of the code and where the design
is written down.

## Credits

This product uses the TMDB API but is not endorsed or certified by TMDB. Disc identification uses
[TheDiscDB](https://thediscdb.com/). Ripping is done by [MakeMKV](https://www.makemkv.com/), which is proprietary, is
not part of this repository and is never shipped with lazymkv.

## Licence

MIT; see [`LICENSE`](LICENSE). The release bundles mkvmerge and a minimal FFmpeg build under their own licences, and
the ocrs OCR models, which are CC-BY-SA-4.0. `lazymkvctl licenses` prints every notice, and
`lazymkvctl export-models` writes the model files out.
