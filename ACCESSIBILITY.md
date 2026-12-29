# Accessibility

lazymkv should be usable by everybody who has discs to copy, also with a screen reader, by keyboard alone, with large
text or with strong contrast. This page says what holds today, what nobody has tried, and how to tell us about a
barrier.

lazymkv is a small project before its first release. **As far as we know, nobody who depends on a screen reader has
tried it yet.** If you do, what you find is worth a great deal here.

- [What we aim for](#what-we-aim-for)
- [Where things stand](#where-things-stand)
- [Known barriers](#known-barriers)
- [Report a barrier](#report-a-barrier)
- [If you change something](#if-you-change-something)

## What we aim for

The desktop app is designed after the
[Web Content Accessibility Guidelines (WCAG) 2.2](https://www.w3.org/TR/WCAG22/), level AA. **That is an aim and not a
claim.** Nobody has checked the whole app against them.

- Everything works by keyboard alone, in the order in which one reads, and the focus can always be seen.
- Every control has a name and a role for a screen reader, and a change of state is announced.
- Text can grow to 200% without anything being cut off.
- Nothing is told by color alone. Nothing blinks or moves by itself.
- lazymkv does its work without you at the PC and asks its questions later. A disc that waits for your answer waits as
  long as you need.

## Where things stand

lazymkv runs on Windows only. Two words are used below. **Tested by CI** means that a program checks it at each change
of the app. **Tried by hand** means that a person did it once, on one PC with Windows 11, on 28 December 2026.

### The command line, `lazymkvctl`

Today everything is done here, in a PowerShell or Command Prompt window that runs as administrator. Only `share-login`
needs a window that does not.

- It prints plain lines of text. It uses no colors, redraws nothing and has no moving signs, so nothing depends on
  seeing them. The size, the font and the colors are those of your console window.
- Its questions are answered by typing a letter, a number or a word, and Enter. Nothing needs a mouse.
- It ends with an exit code: 0 when the command did its work, another number when not. `selftest` ends with 0 also
  when one of its checks failed, so read its lines. Errors are written in words.
- `keep`, `score`, `check-value` and `review` speak in sentences, and with `--json` they give JSON, a form for
  programs. `selftest` speaks in sentences with `--plain`, and gives JSON without it.
- **Not tried:** any screen reader, neither Windows' Narrator nor NVDA or JAWS.

### The desktop app

The app is being built and is in no release. So far it is a window with two short pages, Status and Help, and an icon
beside the clock. What is said here is about that window. Later pages have to meet the same aims.

| | Tested by CI | Tried by hand | Not tried |
|---|---|---|---|
| **Keyboard** | Tab reaches both pages' buttons in reading order, Enter and Space press them, the focus has a ring, and keys scroll the page | Moving and snapping the window with Windows' own keys | Going through the pages by keyboard. The icon beside the clock |
| **Screen reader** | Each part has a role and a name, and decoration is left out | Narrator named the buttons of the window's top bar rightly. The PC had no speaker, so its words were read on the screen | The rest of the window with Narrator. NVDA and JAWS at all |
| **Text size** | No line of the Status page is cut off at the side, up to 225% and in windows from 640 pixels of width, measured with stand-in letters | Windows' text size at 150% and back, without a restart, in an earlier build | The newest build. The Help page at large sizes |
| **Contrast** | Every pair of colors reaches 4.5 to 1 for text, and 3 to 1 for frames and the focus ring | One of Windows' contrast themes and back, in an earlier build; everything could be read | The newest build. The other themes |

- The earlier build did not yet have the top bar that the app now draws itself.
- The app follows Windows' text size. Ctrl and plus, or Ctrl and minus, make everything larger or smaller, from 100%
  to 200%. Both together go up to 225%.
- In a contrast theme it uses the theme's colors, without glow and decoration.
- Nothing in it moves or blinks.

The app is built with [GPUI](https://gpui.rs/) 0.3.0. It passes the names and roles on to screen readers through
Windows' interface for them. We found nothing from its makers on which screen readers they have tested.

### Notifications

- Each message is plain text in whole sentences. One about a disc begins with the title or the disc's name. If neither
  is known, it begins with the drive, as in "The disc in drive D".
- Today messages go to a [webhook](docs/privacy.md#your-webhook), such as Home Assistant's. How they are shown or read
  out is up to the app on your phone.
- The desktop app will also show them as Windows messages. **Not tried** with a screen reader.
- The drive opens when the disc can come out.

### Movies and shows

lazymkv asks what you want to keep, and two of the questions are about access:

- **Audio description,** the track on which a voice describes the picture for blind viewers;
- **subtitles for the deaf and hard of hearing,** which also say who speaks and which sounds are heard.

You can keep both, in the languages you chose. If you choose to leave one out, lazymkv does so only when something
confirms what the track is. Otherwise it keeps the track or asks you. `lazymkvctl keep` says what is kept now.

### The documents

The README's pictures have a description, and what they show is also said in the text around them. They hold their own
dark ground and stay the same in GitHub's light and dark themes. No page has been read through with a screen reader.

## Known barriers

- **`status`, `watch`, `history`, `sessions` and `settings get` print JSON only.** That is long and hard to follow by
  ear, and `watch` prints a new line at each change. The desktop app's status page is meant to say in words what the
  first two hold. Until then the [notifications](#notifications) are the easiest way to follow a disc.
- **`review` can lose its connection.** This happens when you take some minutes for your answers while another disc is
  being copied. The disc still waits, and only the last step is lost: after its last question, `review` prints your
  answers as one command, which you can then run. We found this by reading the code.
- **Some commands say nothing when they worked,** such as `settings set`, `secret set`, `retry`, `cancel` and `stop`.
  Only the exit code tells you. `share-login` shows no sign for the letters of a password while you type it.
- **The number of a job is long.** It has to be typed or pasted into `review`, `retry` and others.
- **The engine's window has to stay open,** if you start it as the README says. Closing it stops the engine at once.
- **The review sheet at the command line is wide.** It sets subtitle lines beside each other, so with large text its
  lines break. `lazymkvctl review JOB --json` gives the same in a fixed form.
- **The set-up is long.** It needs an administrator's window, a settings file written by hand and a token from TMDb.
  The app's set-up and an installer are planned to replace it.
- **The app's own look is dark only.** If you read dark letters on a light ground better, choose a light contrast
  theme in Windows. The app follows it.
- **The app forgets its own zoom** when it ends. Windows' text size is kept.
- **The app shows no scrollbar yet.** The mouse wheel, touch and the keys scroll.
- **After a zoom the focused button can be out of view** until you press Tab again.
- **The large sign on the app's status page is written in capitals.** A screen reader gets the usual spelling.
- **MakeMKV is a program of another maker.** You install and register it yourself. We have not tried its window with a
  screen reader and cannot change it.
- **lazymkv speaks English only.**

## Report a barrier

**Open an [accessibility issue](https://github.com/krcm0209/lazymkv/issues/new?template=3-accessibility.yml).** Say
what you wanted to do and what stopped you. If you know them, add your screen reader or other aid and its version. You
need not say anything about yourself or a disability.

If the form itself is in your way, open a [blank issue](https://github.com/krcm0209/lazymkv/issues/new) and write in
your own words. Both need a GitHub account.

One person looks after lazymkv in their free time, so there is no promised date. They take your report as it is, try
to put barriers that stop somebody from using lazymkv before other wishes, and try to name a way around. When
something is fixed, you may be asked whether it now works for you.

## If you change something

- **The app:** try your change by keyboard alone. Give each control a role and a name. Put each new pair of colors
  into the list in `crates/app-model/src/colors.rs`, so that its contrast is tested. If you can, listen to it once
  with Narrator or NVDA, and say in the pull request what you tried.
- **The command line:** whole sentences, no meaning in color or position alone, an exit code other than 0 on failure,
  and `--json` beside the words.
- **The documents:** headings in their order, links that say where they lead, and a description for each picture. What
  a picture shows is also in the text.

This page is kept by the maintainer. A pull request that changes what is said here changes this page too.
