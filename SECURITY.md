# Security

lazymkv runs as administrator, reads discs that others made and holds a few of your passwords. If you find a way to
misuse that, please report it in private first.

## Report a problem

**Use the [private report form](https://github.com/krcm0209/lazymkv/security/advisories/new).** You can also get there
from the repository's page: "Security and quality", then "Report a vulnerability". You need a GitHub account. Only you
and the maintainer can read the report, and you can go on talking there.

Please do not open a public issue, a discussion or a pull request for it.

Helpful to know:

- what somebody could do, and what they need for it: an account on the PC, a prepared disc, a place on the network;
- the steps, or a small example. If you have none, write that you have none;
- the version of lazymkv or the commit, and the version of Windows.

**Leave out what is private:** TMDb tokens, MakeMKV keys, webhook addresses, passwords, and the names of your own
servers, folders and accounts. Never attach anything ripped from a disc. The maintainer does not need them.

## What happens then

One person looks after lazymkv in their free time. So there is no promised date for an answer or for a fix, and no
reward. What the maintainer means to do:

- They read the report and tell you whether they see it as a security problem.
- A fix goes into the next version. It is not brought to older ones.
- When a version with the fix is out, the problem is described in a
  [security advisory](https://github.com/krcm0209/lazymkv/security/advisories), with your name if you wish.

If you want to publish what you found, please say when, so that a fix can come first.

## Which versions

There is no release yet. Until there is one, reports about the newest state of `main` count. After that, only the
newest release gets fixes.

lazymkv never updates itself. It asks GitHub once a day whether a new version is out, unless you
[turn that off](docs/privacy.md#github). The desktop app shows one message about each version, and a webhook gets one if
you use it. Without either, look at `new_version` in `lazymkvctl status`, or choose "Watch", "Custom" and "Releases" on
the repository's page.

## Setup

Setup and the uninstaller run with administrator rights. Before Setup changes anything it refuses when an ordinary
program can change the program's folder or the data folder, when lazymkv's tasks belong to another account, and when
another account gave the password than the one that is signed in. It installs into `C:\Program Files\lazymkv` only.

## What counts

Above all:

- a program without administrator rights, or another person's account on the PC, gets the engine to do something, or
  changes a file that lazymkv then runs;
- a prepared disc, or an answer from a website, makes lazymkv run something, or write or delete outside its folders;
- a token, a webhook's address, a password or a MakeMKV key gets into a log, a message, a
  [problem report](docs/privacy.md#a-problem-report) or a request to the wrong place;
- something is sent that [What leaves your PC](docs/privacy.md) does not name;
- a file in a release is not what this repository builds;
- Setup or the uninstaller changes or deletes a file that lazymkv did not make, or does for an ordinary program what it
  could not do itself.

These are known, and no report is needed:

- **Somebody who is already administrator on the PC can do everything.** lazymkv does not protect against them.
- **Releases will not be signed at first,** so Windows cannot tell you who made them. Get lazymkv only from
  [its releases page](https://github.com/krcm0209/lazymkv/releases). The file `SHA256SUMS` there shows that a download
  is whole. It does not show that it can be trusted.
- **Another program that runs under your own account** can take the desktop app's name before the app starts, which
  keeps the app from starting. It gains no rights by that. Such a program can probably also read the tokens and
  passwords that lazymkv keeps in Windows' Credential Manager, since Windows guards them per account and not per
  program.
- **Agent mode starts a program of your own with your own rights.** Read
  [Before you turn it on](docs/menu-agent/agent-harness.md#before-you-turn-it-on).

A problem in [MakeMKV](https://www.makemkv.com/) belongs to its maker. A problem in a program that ships inside
lazymkv, such as FFmpeg, belongs to its own project. Tell us too if it can be used through lazymkv, since the bundled
copy has to be replaced here.
