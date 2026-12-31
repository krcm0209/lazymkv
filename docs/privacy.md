# What leaves your PC

lazymkv has no account of its own, collects no statistics and sends no crash reports. It sends a few short requests to
two websites to find out which film or show a disc is, asks GitHub once a day whether a new version of lazymkv is out,
and sends a message to an address of your own if you set one. This page lists all of it: what is sent, to whom, why,
when, and how to turn it off where that is possible. It describes the code as it is today.

| To whom | What | When | How to turn it off |
|---|---|---|---|
| [TheDiscDB](#thediscdb) | Two codes worked out from the disc | A new job for a disc | There is no switch today |
| [TMDb](#tmdb) | Your TMDb token, the disc's name, what you type in a review | A new job, a review, a job that you file again, an answer that is missing or out of date, a self-test, a token that you try | Remove the token; new discs are then ripped but not filed |
| [GitHub](#github) | Nothing but lazymkv's name and version | Once a day, after the set-up is finished | Set `version_check` to `false` |
| [Your webhook](#your-webhook) | A short message about each job, with the film's title or the disc's name, and at times a file's full path; also one about a new version of lazymkv | Only if you set one; trying one makes a connection and sends no message | Switch it off or remove the webhook |
| [Your network share](#your-own-storage) | The films, the rips and what was read from their subtitles; more with tuning evidence on | Only if you choose a share; trying one sends a small file or your login | Choose a local folder |
| [MakeMKV's own servers](#makemkv) | What MakeMKV sends is not known to us | When MakeMKV runs | In MakeMKV's preferences |
| [Your AI agent's service](#agent-mode) | Pictures and text from the disc's menu | Only in agent mode, which is off | Leave it off |

Every request that lazymkv makes itself names the program and its version (`lazymkv/0.0.0`). Beyond that it holds only
what this page lists. As with any website, the other side also sees your internet address. TheDiscDB, TMDb and GitHub
are always asked over an encrypted connection (HTTPS). If any program on your PC crashes, Windows itself may report that
to Microsoft, as your Windows settings say.

## TheDiscDB

[TheDiscDB](https://thediscdb.com/) is a public database of discs. lazymkv asks it `thediscdb.com/api` two questions:

- **By fingerprint:** a code worked out from the sizes of the disc's video files.
- **By disc ID:** a code worked out from one small key file on the disc (Blu-ray and 4K only). The file itself is not
  sent.

**Why:** if the disc is listed, the answer says which film or show it is and what each title on it holds.

**When:** each time lazymkv starts a new job for a disc, while the disc is being scanned. If no answer comes, it asks
again when the disc is ripped, then every hour until it has one, and at once when you run `lazymkvctl retry`. A disc it
has already ripped is given back and nothing is asked, unless you told lazymkv to rip that disc again, discarded the
earlier job, or the earlier rip failed.

**Turning it off:** there is no setting for this today.

## TMDb

[TMDb](https://www.themoviedb.org/) is a public database of films and shows. lazymkv sends requests to
`api.themoviedb.org`, each with your own TMDb token, so TMDb can tell that they come from your account. They hold one of
these:

- **The disc's name,** as the disc itself gives it, tidied up for a search. A disc somebody made at home has a name too:
  if its label is "Anna's birthday", that is what is searched for. This is done even when TheDiscDB knows the disc, and
  sometimes in two forms. A name that says nothing, such as `DVD_VIDEO`, is not sent. When TheDiscDB knows the disc but
  not its TMDb number, the title from TheDiscDB is searched for as well.
- **The disc's volume label,** when you open a review, the disc's own name found nothing and the label says something
  else. It is searched for again each time you open that review.
- **The words you type** when you search for a film or a show in a review.
- **The number of a film or show, and season numbers,** to fetch its title, year, original language, running time
  and episodes.
- **Nothing but the token,** when the self-test checks that the token works, or when you try one with
  `lazymkvctl check-value`.

"Look it up" on the desktop app's review page opens TMDb's page of that film or show in your browser. Your browser makes
that visit, not lazymkv: the address holds the film's or show's number, and your token does not go with it.

**Why:** the title and year are what the file is named after, the running time shows whether lazymkv picked the right
title, and the original language decides which audio is kept.

**When:** for each new job, and again every hour while an answer is missing; when you search for, look at or choose a
film or a show in a review; when you approve a job or file it again; when you run the self-test or try a token; and when
a saved answer is more than six months old and is needed again.

**Turning it off:** run `lazymkvctl secret unset tmdb_token`. Without a stored token lazymkv asks TMDb nothing, unless
you try one with `lazymkvctl check-value`. It still rips a new disc and gives it back, but the job then waits, or is
held for you, and is not filed until you set a token again.

## GitHub

[GitHub](https://github.com/krcm0209/lazymkv) is where lazymkv is published. lazymkv asks
`api.github.com/repos/krcm0209/lazymkv/releases/latest` for the newest release. The request holds lazymkv's name and
version, since GitHub refuses one without a name, and nothing about you, your PC or your discs.

**Why:** lazymkv does not update itself, so without this you would not hear of a version that mends a fault. Of the
answer lazymkv reads only the version number. If that is newer than yours, you get one message about it: the desktop
app shows it as [a message of Windows](#what-stays-with-you), and [your webhook](#your-webhook) gets it too.
`lazymkvctl status` shows the number as `new_version`. Without the app and a webhook, look there. **Nothing is
downloaded and nothing is installed.** You get the new version yourself, from lazymkv's page on GitHub.

**When:** at most once a day, and not before the set-up is finished. The first time is about five minutes after a start.
When no answer comes, lazymkv says nothing and asks again a day later. The time of the last request, the newest version
and the one you were told of stay on your PC, in `version-check.json` in `C:\ProgramData\lazymkv`. A lazymkv with the
version 0.0.0, as all have until the first release, does not ask.

**Turning it off:** write `{"version_check": false}` into a file and run `lazymkvctl settings set FILE`. From then on
lazymkv does not ask.

## Your webhook

If you give lazymkv a webhook address, such as Home Assistant's, it sends a short message there when something happens
to a disc: ripped, already ripped, filed, held for you, waiting, going on again, failed, or not ejected. It also sends
one when it cannot use one of your folders after a start, when it stopped by itself and was started again, when a new
version of lazymkv is out, and when an update brought something new on what is kept. This is a complete example (the
film is made up):

```json
{
  "event": "filed",
  "job_id": "3f9a61c20b7d4e58a1c6d2e9f0b47a13-1",
  "fingerprint": "3F9A61C20B7D4E58A1C6D2E9F0B47A13",
  "title": "Film",
  "drive": "D:",
  "message": "Film: it is in the library. The file is \\\\nas\\media\\Movies\\Film (2019) {tmdb-12345}\\Film (2019) {tmdb-12345} - 2160p.mkv",
  "time": 1767225600,
  "plain": {
    "about": "Film",
    "said": "It is in the library."
  }
}
```

`plain` is the same message once more, cut into its parts, for a program that shows it with buttons: what it is about,
the sentence without a command to type and without a path, and, in some messages, `details`, the technical text that
also stands in `message`. It tells nothing that `message` or `title` does not.

As the example shows, **`message` can hold a full path,** with the name of your server and your folders. For a show
it names the show, the season, the episodes and the show's folder. When the title is not sure, a message begins with
the disc's own name where it has one. A message about a problem can hold a path too, or a line that a tool printed, or
the web address of a search with the disc's name in it. A message about folders that lazymkv cannot use can name the
computer that holds them and the share. The messages about a restart, a new version and what is kept name no disc and
no path. Some messages have one more field, with the reason, with the names of those settings, such as `movies_root`, or
with the number of the new version.

**Why:** so that you hear about a disc, about a folder that lazymkv cannot use, or about lazymkv itself without looking
at the PC.

**When:** at each such event, and when you run `lazymkvctl test-message`, whose message names no disc. A message that
does not arrive is tried three times. The self-test and `lazymkvctl check-value` only check that the address accepts
a connection; they send no message.

**Turning it off:** set no webhook, or remove it with `lazymkvctl secret unset ha_webhook_url` and
`lazymkvctl secret unset webhook_url`. You can also switch one off and keep its address: set `messages.home_assistant`
(Home Assistant) or `messages.webhook` (the other webhook) to `false` in the settings. If you use one, prefer an address
on your own network or one that starts with `https://`. What the other side does next, such as passing the message on to
your phone, is up to that service.

## Your own storage

lazymkv writes to the folders you name in its settings. If one of them is on a network share, the files go to that
machine, together with the user name and password you gave for the share when it asks for them. Nothing goes to a
storage service that you did not choose.

What goes there:

- **`staging_root`:** the rips and whole-disc copies in progress, with the subtitle tracks, pictures of the subtitles
  and the text read from them. They stay until the rip is deleted.
- **`movies_root` and `tv_root`:** the finished films and episodes, and a disc's extras if you keep them.
- **`tuning_root`,** with `keep_tuning_evidence` on: small copies of each audio track, the subtitle tracks, pictures of
  the subtitles, the text read from them, and a copy of nearly all that lazymkv keeps about the job, such as its logs,
  MakeMKV's logs, the disc's file list, the websites' answers and your review answers. The setting is off unless you
  turn it on. That folder is for you alone, and lazymkv sends it nowhere else.

The self-test also writes a small file in each of these folders and deletes it again. After each start lazymkv does the
same by itself in the folders for work in progress, movies and TV shows. `lazymkvctl check-value` does it in a folder
that you type, before it is one of your settings. If you try a share's user name and password with it,
they go to the computer with that share before they are saved. `lazymkvctl make-folder` makes one empty folder where you
say.

Apart from the tuning copy, the settings, logs and job records of lazymkv stay on this PC, in `C:\ProgramData\lazymkv`.
If the engine cannot start, it may leave `start-refused.json` there too: the time, lazymkv's version and the reason. The
next start that works removes it. The first start of a new version keeps a copy of the settings and records there, in
the folder `backups`; the newest three copies stay.

The desktop app keeps its own log in another folder, `C:\ProgramData\lazymkv-app`: when it lost the connection to the
engine, for example, or could not open its window. The log names no film, no show and no folder. The app also remembers
its zoom there, and that you have closed its window once. The uninstaller deletes it. If you remove lazymkv by hand,
delete that folder too.

## MakeMKV

[MakeMKV](https://www.makemkv.com/) is a separate program that you install yourself, and it uses the internet on its
own. In runs we recorded, it fetched files it needs to read discs, and it said when a new version was out. What it
sends when it does so is for its maker to say; lazymkv does not see it. lazymkv hands MakeMKV a drive or a folder, the
paths it should write to and a few options.

**Turning it off:** MakeMKV has its own setting. Its [forum](https://forum.makemkv.com/forum/viewtopic.php?p=159584)
names it as Preferences, General, "Enable Internet access". lazymkv does not change that setting. In our one test with
MakeMKV cut off from the internet, a 4K disc it had never seen was still scanned; another disc may need a key that
MakeMKV has to fetch.

## Agent mode

[Agent mode](../README.md#agent-mode-read-the-discs-own-menu) lets an AI agent program of your own look at a disc's
menu. It is off until you name a program in `menu_agent_command`.

When it is on, lazymkv itself still sends nothing for it. It starts your program and gives it:

- written instructions, which are the same for every disc;
- a work folder with a list of what to check and, at times, pictures of the menu; its path holds your Windows user name
  and the job's ID, which contains the disc's fingerprint;
- a command that plays the disc's menu and returns **pictures of the menu and lines from the menu player's log**;
- Windows' usual variables, such as your user name, your PC's name and the paths of your folders;
- the variables you listed by name in `menu_agent_env`, such as a key your program needs.

**Your program then sends what it likes to its maker's service.** lazymkv neither sees nor limits that. The program
also runs with your own rights, so it could read any file you can read; how you set it up is the only limit. It uses
the sign-in it already has. A subscription plan works, and is generally much cheaper than paying by use if you rip many
discs. Read [Before you turn it on](menu-agent/agent-harness.md#before-you-turn-it-on) first.

**Turning it off:** set `"menu_agent_command": []`.

## A problem report

When a disc went wrong, `lazymkvctl report JOB` writes one text file about that job. **lazymkv sends it to nobody.** The
file stays on your PC until you attach it to a bug report yourself. An issue on GitHub is public, so read the file
first: all of it is plain text, and you can delete whole parts.

There are two forms:

- **The full form** shows which disc it is, so that we can have lazymkv decide the job again. It holds:
  - every name that is on the disc, its fingerprint and its disc ID;
  - what MakeMKV said about the disc, and what TheDiscDB answered;
  - TMDb's number for the film or show, and nothing else of TMDb's;
  - how big each sound and subtitle track is, and which of lazymkv's measurements were needed and why;
  - what lazymkv decided and why, and your answers in a review;
  - how long after the start each step came;
  - for a TV show, which episodes of each season your other discs of that show gave, and which seasons are complete,
    without naming those discs;
  - your settings without the folders, the programs and the names in them, so also your answers on what to keep, such as
    the languages you chose.
- **The small form,** `lazymkvctl report JOB --small`, does not name the disc. It holds the versions of lazymkv and
  MakeMKV, and of ffprobe and ffmpeg when the job has them (and of mkvmerge, for a job that an earlier lazymkv worked
  on), the kind of disc, lazymkv's own words for what happened, rough counts, the numbers of MakeMKV's messages, the
  exit codes of programs that failed, which settings you changed (not to what), and whether agent mode is on. The
  numbers of the messages depend on the disc, so together they say a little about it.

**Neither form holds** a path of your PC or your network, a key, a line of the subtitles, a date or a time of the job,
or a title that only TMDb gave. The name of your Windows account and your PC's name are taken out as well, except in a
name on the disc itself, which the full form keeps. lazymkv takes all this out, then searches the finished text once
more, and leaves out each part in which it still finds something.

**What you should know:**

- **Your full name** is not known to lazymkv, only the name of your Windows account. If that name or your PC's name is
  an ordinary word, such as `Will`, or only one or two letters, look for it in the file yourself.
- **A disc made at home** can have a person's name in its title, perhaps yours. The command shows the first names of the
  disc on the screen, so that you can choose the small form.
- **The film's original language** can be worked out from the full form, because it says which sound tracks lazymkv kept
  and why. lazymkv has that language from TMDb.
- **A name that lazymkv does not know,** such as a friend's, can only be kept out by the lists of what may go in. A name
  that you typed for a version of a film is replaced by `Typed name 1`, unless it is a common one, such as `Theatrical`,
  or stands in TheDiscDB.

## What stays with you

- **Subtitle text.** lazymkv reads subtitles on your PC, with text recognition that is part of the program. The text is
  in no request, and lazymkv puts it in no message. It is kept with the rip in your `staging_root` folder until the rip
  is deleted, and in your `tuning_root` folder if you keep tuning evidence. If such a folder is on a network share, the
  text is on that share.
- **Video and audio.** They go only to the folders you named. Small working copies of the audio are made in lazymkv's
  own folder on this PC and then deleted.
- **Windows' messages.** While the desktop app runs, it shows the same news on this PC as messages of Windows. lazymkv
  sends nothing anywhere for that. Such a message has the title of the film or show, or the disc's name, and a sentence
  or two. It holds no path and no command. One about folders that lazymkv cannot use names the computer that holds them.
  Windows can keep messages in its list of notifications, where whoever uses your Windows account can read them. To turn
  them off, set `messages.windows` to `false` in the settings, or close the app's icon.
- **What is in your library.** No request and no message holds a list of your films. Before it files a film, lazymkv
  looks into that one film's folder. If a file is already there, the message to your webhook says that the path is
  taken. For a film or show that has no folder yet, lazymkv also reads the names of the folders in your Movies or
  Shows folder, to find one that you named yourself, and in a show's folder the names of its season folders. It does
  so too when you pick another film or show on a review sheet. The list of the ones that look alike stays on this PC;
  no problem report holds it. The name of the folder that is used or picked goes further: it is part of the file's
  path, which a message to your webhook can hold, and it is in the job's records, which are copied to your
  `tuning_root` folder if you keep tuning evidence.
- **File paths.** TheDiscDB, TMDb and GitHub are never sent one. Your webhook can be, as shown above.
- **Your MakeMKV key.** lazymkv reads it for two purposes: to remove it from the MakeMKV logs that it keeps, and to see
  whether there is a key and whether it changed. It stays on this PC, and lazymkv saves it nowhere.
- **Your token, webhook addresses and share passwords.** They are kept in Windows Credential Manager. The token goes
  only to TMDb, a webhook address is used only to reach that webhook, and a password goes only to its share. One that
  you only try goes to the same place and is not kept.

lazymkv downloads no program, no update and no model while it runs. It only
[asks whether there is a new version](#github). Everything it needs is in the release, apart from MakeMKV, Java,
and the agent program that agent mode uses.

Setup and the uninstaller send nothing and download nothing. Once Setup has started lazymkv, lazymkv does what this
page says. Setup writes a log in your temporary folder, and so does a removal that you start from Windows' list of apps.
The log stays on this PC. It can name your account and folders.

## If you build lazymkv yourself

Building is different from running. Rust's tools download the compiler and the libraries that lazymkv uses, and the
build downloads two text recognition models from their project's storage, unless you give it copies. The workflow that
makes the release runs on GitHub's machines and also downloads FFmpeg, zlib, libbluray, FreeType and Inno Setup
from their own sites. None of this knows anything about your discs. The tests ask no website anything, apart from a few
that are marked to be run by hand.

The developers' tool `lazymkv-dev`, and `lazymkvctl` when you point it at a recording folder, can ask TMDb again for an
answer that is older than six months. `lazymkv-dev report replay` asks TMDb for all that a report needs. They do so only
with a token that you put in the variable `TMDB_TOKEN`.
