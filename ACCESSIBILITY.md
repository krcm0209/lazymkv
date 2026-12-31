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
and `store-secret` need a window that does not.

- It prints plain lines of text. It uses no colors, redraws nothing and has no moving signs, so nothing depends on
  seeing them. The size, the font and the colors are those of your console window.
- Its questions are answered by typing a letter, a number or a word, and Enter. Nothing needs a mouse.
- It ends with an exit code: 0 when the command did its work, another number when not. `selftest` ends with 0 also
  when one of its checks failed, so read its lines. Errors are written in words.
- `keep`, `score`, `check-value` and `review` speak in sentences, and with `--json` they give JSON, a form for
  programs. `selftest` speaks in sentences with `--plain`, and gives JSON without it.
- **Not tried:** any screen reader, neither Windows' Narrator nor NVDA or JAWS.

### The desktop app

The app is being built and is in no release. So far it is a window with a status page and a Help page that holds one
sentence, an icon beside the clock, and Windows messages. The table and the list below are about the window; only the
table's row on the keyboard and the last point of the list also speak of the icon. Later pages have to meet the same
aims. The tests of the status page use made-up states of it.

| | Tested by CI | Tried by hand | Not tried |
|---|---|---|---|
| **Keyboard** | In every state Tab reaches every button that can be pressed, in reading order, also in the smallest window at 200%, and Enter and Space press it. The focus has a ring and is not lost when the page changes or the app's zoom does. The keys scroll | Moving and snapping the window with Windows' own keys | Going through the pages by keyboard. The icon beside the clock |
| **Screen reader** | In every state each part has a role and a name and comes in reading order, buttons with the same word are told apart by the disc's title, and decoration is left out. A new state of the sign is said once, and so are anything new that comes to wait for you and the end of a check you asked for. The percentage is never said by itself | Narrator named the buttons of the window's top bar rightly. The PC had no speaker, so its words were read on the screen | The status page with Narrator. NVDA and JAWS at all |
| **Text size** | In every state no text leaves its card or the window and no two buttons overlap, at 100% in widths from 639 to 1280 pixels and at 200% in one of 640. One state is tested up to 225%. All is measured with stand-in letters | Windows' text size at 150% and back, without a restart, in an earlier build | The status page. The Help page at large sizes |
| **Contrast** | Every pair of colors reaches 4.5 to 1 for text, and 3 to 1 for frames and the focus ring | One of Windows' contrast themes and back, in an earlier build; everything could be read | The status page. The other themes |

- The earlier build had neither the status page nor the top bar that the app now draws itself.
- The app follows Windows' text size. Ctrl and plus, or Ctrl and minus, make everything larger or smaller, from 100%
  to 200%, and the app remembers this. Both together go up to 225%.
- A page longer than the window has a scrollbar, 24 pixels wide to press on.
- Each step of a disc and each line of the last check says its state in a word, beside its mark.
- In a contrast theme it uses the theme's colors, without glow and decoration.
- Nothing in it moves or blinks.
- The questions before a copy is stopped or deleted are Windows' own message boxes.
- The icon's tooltip says in words what lazymkv is doing, and whether something needs you. **Not tried** on a real PC or
  with a screen reader.

The app is built with [GPUI](https://gpui.rs/) 0.3.0. It passes the names and roles on to screen readers through
Windows' interface for them. We found nothing from its makers on which screen readers they have tested.

### Notifications

- Each message is plain text in whole sentences. One about a disc begins with the title or the disc's name. If neither
  is known, it begins with the drive, as in "The disc in drive D".
- Messages go to a [webhook](docs/privacy.md#your-webhook), such as Home Assistant's. How they are shown or read
  out is up to the app on your phone.
- The desktop app also shows them as Windows messages. One was seen on a real PC. **Not tried** with a screen reader.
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
  ear, and `watch` prints a new line at each change. The desktop app's status page says much of this in words, but the
  app is in no release yet. Until then the [notifications](#notifications) are the easiest way to follow a disc.
- **Some commands say nothing when they worked,** such as `settings set`, `secret set`, `retry`, `cancel` and `stop`.
  Only the exit code tells you. `share-login` and `store-secret` show no sign for the letters of a password, a key or
  an address while you type it.
- **The number of a job is long.** It has to be typed or pasted into `review`, `retry` and others.
- **An engine that you start by hand has a window that has to stay open.** Closing it stops the engine at once. Setup
  starts the engine in the background. On a PC where Windows Terminal opens console windows, a minimised window may
  still be there; do not close it.
- **Setup and the uninstaller have not been tried with a screen reader.** A test on GitHub's Windows read their windows
  through Windows' UI Automation and pressed their buttons with Tab, Enter, Esc and Alt+N. Nobody has looked at them
  with 200% scaling or in a contrast theme. They are made with Inno Setup. By its source Setup's pages and the window
  that waits grow with the display's scaling, but not with Windows' text size.
- **The review sheet at the command line is wide.** It sets subtitle lines beside each other, so with large text its
  lines break. `lazymkvctl review JOB --json` gives the same in a fixed form.
- **The set-up is long.** It needs an administrator's window, a settings file written by hand and a token from TMDb.
  A set-up page in the app is planned to replace it.
- **The app's own look is dark only.** If you read dark letters on a light ground better, choose a light contrast
  theme in Windows. The app follows it.
- **"Answer" in the app opens a console window.** The questions there are those of the command line.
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
