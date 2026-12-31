# The agent program's harness

Agent mode lets a user's own agent program find out what a disc's menu calls its choices. lazymkv starts that program
for up to three roles (the explorer, the checker and the reader) and builds the map from the answers it accepts. This
document says what the program is started with, what lazymkv does and checks whatever the program is, what the user's
own set-up of the program must hold, and what lazymkv cannot hold. It describes the code of
`lazymkv-tools::menu_agent` as built; the verb that runs it is described in `docs/menu-agent/menu-command.md`
("The verb `menu run`") and the notes of the pull requests are `docs/menu-agent/step-5-start-agent.md`,
`docs/menu-agent/step-5-engine-step.md` and, for the menu runtime, `docs/menu-agent/runtime-step-3-engine.md`. Every
example below is made up.

> **Read this before you switch agent mode on.** The agent program is given a brief, a work folder and the menu tool,
> and through the tool it sees pictures and text from the disc's menus. Whatever that program sends to its maker's
> service leaves this machine, and lazymkv neither sees nor limits it. The program runs with your own rights and can do
> what you can do on this machine. Agent mode is off until you name a command in `menu_agent_command`.

## Before you turn it on

Read these ten points first. Each is true of the code as built.

1. **It can cost money, and how much depends on how your agent program is signed in.** A disc's run starts your agent
   program for up to three roles (the explorer, the checker and the reader), and the service behind the program counts
   the work of each. lazymkv does not sign in for the program and never sees how it pays: the program uses the sign-in
   it already has.
   - **A subscription plan.** An agent program that is signed in with a plan of its maker's can be used as it is. A
     run is then counted against the plan's allowance and is not charged by itself. For someone who rips many discs
     this is generally much cheaper than paying by use; what a plan allows is its maker's to say. Such a sign-in needs
     no setting here: the program runs as you, in your session, and is handed the variables that name your own
     folders, so it can find the sign-in it keeps for your account.
   - **A key that is billed by use.** Each role is charged at the service's prices. By the agent program's own count
     at such prices, the one run recorded in `docs/menu-agent/step-5-start-agent.md` came to 3.45 USD for one disc. A
     key that the program takes from a variable reaches it on Windows only when the variable's name is in
     `menu_agent_env` (see "The variables" below).

   Either way lazymkv makes one try for each job: it never starts a second run for the same job, not after a failure
   and not after a restart of the engine. It makes none where nothing in the disc's menu can change what you keep under
   your own answers (`lazymkvctl keep`). That is so, for example, when you keep every kind of sound and the movie's own
   language is on the disc and among yours. It also waits until the movie's name is known, since the name can change
   that.
2. **It takes time, and other discs wait.** A run can take up to three hours (the disc's time stop, 10,800 seconds); the
   engine lets the runner go on for up to four hours (14,400 seconds) before it ends it. While it runs, the job stays
   in its inspecting step, and with `file_phase_concurrency` at its default of 1 the file phase of every other job
   waits behind it. Rips of other discs go on. Only one agent run goes at a time, so a second job waits for the first
   one's run.
   The menu is played in English, because lazymkv looks for English words in it. The disc is told that you want your
   first language of sound and your first language of subtitles, as your answers name them.
3. **It runs as you, in your session.** lazymkv starts the agent program with the logged-on user's ordinary rights on
   purpose, so that the engine's raised rights never reach it. Your files, your logins and your network are open to it,
   and the rules under "What the user's set-up must hold" are the only limit on it.
4. **What it needs to start.**
   - **A menu runtime**: the programs that play a disc's menu, and a runtime file that lists them (described in
     `docs/menu-agent/menu-command.md`, "The runtime file"). lazymkv looks for `menu-runtime\runtime.json` beside the
     engine's `bin` folder. An installed tree that carries one there needs no setting. The release package that CI
     builds carries one since 2026-12-28, and the engine of such a package has made a map of a real disc's menu with it
     (`docs/menu-agent/runtime-step-5-acceptance.md`). No release has been published yet; the README says how to get a
     package until then. For a source build you name your own runtime file in `tool_paths.menu_runtime`. A file named
     there is always used in place of the one beside the engine. Without either no map is made.
   - **For a runtime file of the second form**, also lazymkv's launcher `lazymkv-menu-launch` beside the engine, and a
     Java 8 (point 9). When you name such a file yourself, its folder also needs one access entry, which you set by
     hand: without it the first session of every job fails, unless the folder is one that Windows opens to every
     container, as it does the folders under Program Files. The command is under
     ["What the mode leaves on your machine"](#what-the-mode-leaves-on-your-machine). Where the launcher, the driver and
     the two Java archives come from is told in
     [CONTRIBUTING.md](../../CONTRIBUTING.md#run-the-engine-from-a-source-build) ("Agent mode from a source build").
   - **A user signed in at the desktop**, and the engine running as that same account, in that same sign-in session.
   - **A desktop that does not itself run with raised rights.** Where the desktop's own program has them (the built-in
     Administrator account, or a machine with User Account Control turned off), the start is refused every time.
5. **How to turn it off.** Set `"menu_agent_command": []`. An object whose `explorer` is empty (`{"explorer": []}`) is
   off too, whatever its other roles hold.
6. **Changing one role.** `lazymkvctl settings set` merges one level deep, so an object you give is merged key by key
   with the object already set. If `menu_agent_command` already holds an `explorer` and a `checker`, giving only a new
   `explorer` leaves the old `checker` in place. To drop a role, give it as `null` (`"checker": null`), or give the
   whole setting in the list form, which replaces the object.
7. **Secrets go in a variable, never in the command line.** The command line is written into the job folder (the plan
   file `menu-agent-plan.json`) and into each title's `decide.json`, which keeps the settings the job started with and
   which the tuning copy puts on the share when tuning evidence is kept. A value named in `menu_agent_env` is handed to
   the agent program and written nowhere. The variable must be set in the engine's own environment when the engine
   starts, so after you set one, restart the engine.
8. **Where to see what happened.** The job's `job.log`, in the lines that begin `menu map:` (the table below). The
   job has a note when the step made no map, with the whole line in it. `menu_map_not_used` says that a map could have
   been of use, and `menu_map_not_needed` that none was. Neither holds the job. The run's own folder is
   `%LOCALAPPDATA%\lazymkv\menu-agent\<job>\run`: the agent program's output, the sessions' logs and pictures of the
   menus. It is kept for `retention_days` days after its newest file and removed by the next run. One thing no run
   removes: when a job was cut short while you used a runtime file of the first form, and lazymkv has used another
   runtime since, that job's disc tree and sessions stay under `disc` and `run` in the folder that the old runtime file
   names as `root`. Delete them yourself.
9. **Java 8, 64-bit, for a runtime file of the second form.** lazymkv ships no Java. Install a 64-bit Java 8 with its
   own installer and leave its folder as the installer proposes. The recommended one is Eclipse Temurin 8 (64-bit),
   free from [adoptium.net](https://adoptium.net/temurin/releases/?version=8), with the installer's own choices;
   Oracle's Java 8 works too. On a machine that has another Java, installing Temurin this way makes the plain word
   `java` and `.jar` files go to Temurin. Leave the installer's feature "JavaSoft (Oracle) registry keys" off: with it
   on, removing Temurin later can leave lazymkv without a Java 8 until Oracle's is reinstalled or `tool_paths.java`
   names the Java program in a Java 8's own `bin` folder. When `tool_paths.java` names a Java, that one is taken, and
   no other is looked for. Otherwise lazymkv looks at the Java 8 that the machine's registry names, and then at the
   folders of `PATH`; the highest update wins, and of two equal ones the one found first. A Java on `PATH` counts only
   when an ordinary user can change nothing that decides which Java runs: the Java program, Java's home folder with
   its `bin`, `bin\server` and `jvm.dll`, and the file `release` with the folder it is in. **Restart the engine after
   you install Java**: its `PATH` is the one it was started with. lazymkv reads only Java's files and does not start
   it to ask its version. A Java that the ripping program uses need not be the one the menus use.
10. **A disc's program can fill the drive for a short time.** The contained program may write files, and nothing stops a
    single large write. The launcher starts no session with less than 4 GiB free on that drive, looks again while the
    program runs, and ends it when less is left. The space comes back when the session's folder is deleted, right after
    the session. Until then another program's write can fail. The drive is the one that holds your `%LOCALAPPDATA%`.

### The `menu map:` lines

Every line the engine writes for this mode begins `menu map: `. `<n>` is a number and `<...>` a fixed part named in the
second column.

| Line | What it means | What you can do |
|---|---|---|
| `menu map: not made: nothing in the disc's menu can change what you keep` | Under your answers a map could change nothing for any title of the job, so no agent was started. The note is `menu_map_not_needed` | Nothing |
| `menu map: not made: the disc's menu can now change what you keep, but its map is made only right after the rip` | Written by Decide after an answer in review, for a job that had the line above. The note is now `menu_map_not_used`. When a later answer takes the use away again, the line above and its note come back | Look at the sound tracks yourself in the review |
| `menu map: not made: the job kept no menu files` | The job has no `menu-files` folder: the disc has no Java menu to play, or the mode was off when it arrived. No note | Nothing |
| `menu map: not made: the disc has no disc ID, so no map could act` | A map can act only on a disc that has an ID; a DVD, or a disc whose key file cannot be read, has none | Nothing |
| `menu map: not made: an earlier run for this job was cut short and is not started again` | A run for this job was started before and its end was not seen (the engine stopped, or the run was cut short), and no map was found | Nothing starts it again for this job; look at the lines before it |
| `menu map: not made: no menu runtime was found` | `tool_paths.menu_runtime` is empty, and no `menu-runtime\runtime.json` stands beside the engine's `bin` folder | Name your runtime file in `tool_paths.menu_runtime`, or install a tree that carries a runtime |
| `menu map: not made: the menu runtime beside the engine can be changed without administrator rights` | An ordinary user can write the `menu-runtime` folder beside the engine or something in it, or there is a link in it, or it cannot be read. A runtime that you name yourself is not held to this | Make the folder and all in it writable only by administrators, with no link in it |
| `menu map: not made: the menu runtime file cannot be read: <sentence>` | The runtime file, named or beside the engine, is not there, is not of its form or holds something that is refused; the sentence says what | Mend the file; the sentences are in `docs/menu-agent/menu-command.md` ("The sentences of a file that does not read") |
| `menu map: not made: <program> is not beside the engine`, with `lazymkv-menu-run`, `lazymkv-menu` or `lazymkv-ocr`, and with a runtime file of the second form also `lazymkv-menu-launch` | That program's file is not in the engine's folder | Put the programs of a release (or of a source build) in the engine's folder; the release package holds all six, no release has been published yet, and `CONTRIBUTING.md` says how to build them |
| `menu map: not made: <program> can be changed without administrator rights`, with the same names | An ordinary user can write the file or its folder, so a program started for you could be swapped | Make the engine's folder writable only by administrators; lazymkv's Setup installs it that way |
| `menu map: not made: no Java 8 was found: no Java was found` | `tool_paths.java` names a file that is not there: when it is set, no other Java is looked for. Or it is not set, and neither the registry nor a `PATH` folder names a Java; one on `PATH` that an ordinary user can change is passed over | When the setting is set, correct it or empty it. Else install a 64-bit Java 8 and restart the engine, or name one in `tool_paths.java` |
| `menu map: not made: no Java 8 was found: found Java <version>` | The Java that was looked at first is not a Java 8. When `tool_paths.java` is set, that is the Java it names, and no other is looked for | When the setting is set, name a Java 8 in it or empty it. Else install a 64-bit Java 8 and restart the engine |
| `menu map: not made: no Java 8 was found: the Java 8 found is not 64-bit` | It is a 32-bit Java 8 | When `tool_paths.java` names it, name a 64-bit one there or empty the setting. Else install the 64-bit one and restart the engine |
| `menu map: not made: no Java 8 was found: the Java found does not say its version` | Its folder has no `release` file that names a version, or the setting names a program that belongs to no Java folder | Name the Java program inside a Java 8's own `bin` folder, or empty `tool_paths.java` |
| `menu map: not made: the menu runtime's folder cannot be used: <problem>` | The launcher would refuse the folder's path, or could not reach it. `<problem>` is `its path has a letter outside ASCII`, `its path has a semicolon`, `its path is too long` (more than 200 characters) or `its path cannot be read` | Put the runtime in another folder |
| `menu map: not made: Java's folder cannot be used: <problem>` | The same for Java's folder, with the same bound | Name another Java 8 in `tool_paths.java` |
| `menu map: not made: the menu work folder cannot be used: <problem>` | The same for `%LOCALAPPDATA%\lazymkv\menu-work`, with at most 100 characters | Nothing: the path follows from the account's name. With a name that has a letter outside ASCII, or a very long one, no map is made |
| `menu map: not made: the agent command is refused: <sentence>` | `menu_agent_command` fails its check; the sentence says how | Mend the command; the sentences are in `docs/menu-agent/menu-command.md` ("Every fixed sentence a run can end with") |
| `menu map: not made: the user's own folder is not known (LOCALAPPDATA is not set where the engine runs)` | The engine has no usable `LOCALAPPDATA`, so it cannot place the run's folder | Run the engine as the signed-in user's own account |
| `menu map: not made: the user's folder already holds a run for this job` | `%LOCALAPPDATA%\lazymkv\menu-agent\<job>` is there without the engine's mark of it; nothing was started | Look at the folder and remove it by hand; the job's next try goes through the checks again |
| `menu map: not made: the menu runtime's folder could not be opened to the container (Windows error <n>)` | The one access entry on the `menu-runtime` folder beside the engine is not there, and the engine could not look at the folder's access list or add the entry. `<n>` is 0 when Windows gave no number | Start the engine from an elevated PowerShell, as the README says ("Getting started", step 3); check who may change the folder's access list |
| `menu map: not made: the job folder cannot be written` | The mark, the plan file or the map could not be written into the job's folder | Check the disk and the folder's access |
| `menu map: waiting for another job's agent run` | Another job's run is going; this job waits for it. Written once | Nothing |
| `menu map: variables not handed on: <names>` | Names of `menu_agent_env` that were left out, names only: empty, with `=` or a NUL, starting with `LAZYMKV_`, `PATH` or `NoDefaultCurrentDirectoryInExePath`, repeated, not set in the engine's environment, or past the 32nd | Set the variable where the engine runs and restart the engine, or mend the name |
| `menu map: not made: no desktop of the user was found` | No desktop shell is running, so no user is signed in at the desktop | Sign in at the machine |
| `menu map: not made: the desktop belongs to another user or session` | The desktop is another account's or another session's, or the engine may not open it | Run the engine as the signed-in account, in its session |
| `menu map: not made: the desktop's own program has raised rights` | The signed-in desktop itself runs with raised rights | Use an ordinary account; the mode cannot work on that desktop |
| `menu map: not made: the started program did not get the user's ordinary rights and was ended` | The runner was created but its own rights were another user's, another session's or raised; it was ended before it ran | The same as the three lines above |
| `menu map: not made: the start failed: <kind>` | A call of the system failed. The kind `invalid input parameter` means an input was refused: a variable of the engine that is not Unicode, or a double quote in the runner's path | Mend that input |
| `menu map: the agent run started (it can take up to 3 hours)` | The runner was started | Nothing |
| `menu map: the run could not be ended` | The engine asked the runner to stop and then ended it, but did not see it end within 10 seconds; it went on | Check that nothing of the run is still running |
| `menu map: not made: the run did not end in its time` | The run went past four hours and was ended | Look at the run's folder; the agent program may be too slow or stuck |
| `menu map: not made: runtime: the menu work folder cannot be made` | The runner could not make `%LOCALAPPDATA%\lazymkv\menu-work`, or a file or a link stands there | Look at what stands there |
| `menu map: not made: set-up: the container profile could not be made (call=<name> error=<n>)` | The launcher could not set up the container a menu is played in; it names the Windows call and its error | The names are in `docs/menu-agent/runtime-step-2-launcher.md` ("The words of `call=`") |
| `menu map: not made: set-up: the launcher was busy` | Another launch of the same user went on for 30 seconds | Nothing; a developer's own replay may be running |
| `menu map: not made: set-up: the launcher gave no answer` | The launcher did not start, was ended after 60 seconds, or answered something else | Check that `lazymkv-menu-launch` beside the engine is the release's own |
| `menu map: not made: first-session: the menu runtime did not play a first session (<cause>)` | The first session of the disc did not count, and no agent was started. `<cause>` is the launcher's own last words, such as `cause=setup rc=70 call=CreateProcessAsUserW error=267`, or `no line`, or a sentence. A runtime file of the first form gives the line without the parentheses | On a runtime folder that you named yourself, first check the access entry: a missing one is one cause ("What the mode leaves on your machine" below). See "The cause of a failed first session" in `docs/menu-agent/menu-command.md`. With `(a session's folder could not be removed)` see "Taking the mode's set-up away" below |
| `menu map: not made: <stage>: <reason>` | The runner or the run failed at that stage with that fixed sentence, for example `plan: another agent run is going`, `runtime: the runtime's files changed` or `explore: cancelled`. A refusal of the runner before it made a folder shows the same way | Look at the run's folder (`output.txt` and `output.err.txt` of each role) when the stage is a stage of the run; a `plan` or `rights` refusal made no folder, so mend what the sentence says. The sentences are in `docs/menu-agent/menu-command.md` |
| `menu map: not made: the run left no end record` | The runner ended without writing its end record, or the record cannot be read | Look at the run's folder and check that the runner's programs are intact |
| `menu map: not made: the run's map does not read: <problem>` | The run ended well but its map file is missing, too large or not a map; the problem is the first the reader found | Report it with the map; no map is used |
| `menu map: not made: the run's map names another disc` | The map reads but names another disc ID | Nothing; it is not used |
| `menu map: made in <n> s` | A map was put into the job folder and Decide will use it | Nothing |
| `menu map: made (found after the engine stopped)` | The engine had stopped during the run, and when it came back it found the finished map and put it in place | Nothing |
| `menu map: not used: <problem>`, once for each problem | Decide found a map in the job folder that does not read, and decides without it | The map file in the job folder was changed or damaged: remove it or put a good one there |
| `menu map: not used: the job's menu map is for another disc` | Decide read a map in the job folder that names another disc; it decides without the map. Written once for each Decide run | The map file was put there by hand: remove it |
| `menu map: not used: the job has no disc ID, so its menu map cannot act` | Decide read a map but the job has no disc ID; it decides without the map. Written once for each Decide run | Nothing |

**The checks' order.** The engine makes them in this order and writes the first that fails: whether a map could change
anything, the menu files, the disc ID, the runtime, the three programs, the launcher, Java and the three folders (these
last only for a runtime file of the second form), the agent command, the user's own folder, the job's own run folder
and, at the end, the access entry.

**One line in the engine's own log.** When the engine starts with the mode on and no runtime named, it adds the access
entry to the `menu-runtime` folder beside it, so that the first job does not wait for it. What stands in the way is
written once for each start as `agent mode: <reason>`, with the reasons of the table, also `no menu runtime was found`.
`agent mode: opening the menu runtime's folder to the container panicked: <words>` is a fault of lazymkv's; the engine
goes on, and each job tries again.

### The self-test's four rows

`lazymkvctl selftest` has four rows about the runtime, just before its last row. They only look: no program is started
and nothing is changed. With the mode off each of the four passes, and its detail begins `agent mode is off; `, followed
by what was found; with the mode on a row fails when what it looks at is not in order. The runner, `lazymkv-menu` and
`lazymkv-ocr` have no row here, although a job needs them. `lazymkvctl selftest menu_java` checks one of them again; the
four are made together, so it takes as long as all four.

| Row | Details when it passes | Details when it fails |
|---|---|---|
| `menu_runtime` | `found, files unchanged` | the reasons of the table above for the runtime file and its folder, and `the runtime's files changed`: a file is missing or has another hash |
| `menu_launcher` | `beside the engine` | `lazymkv-menu-launch is not beside the engine`, `lazymkv-menu-launch can be changed without administrator rights`, the reasons for the menu work folder, and the one for a user's own folder that is not known |
| `menu_access` | `the entry is there`, `not set by lazymkv for a runtime named in settings`, `not checked on this system` | `missing; with the mode on, the next job or the engine's start sets it`, `cannot be read (Windows error <n>)`, `the menu runtime's folder cannot be used: its path cannot be read` |
| `menu_java` | `Java <version>`, with Java's folder as the row's path | the four sentences of `no Java 8 was found` and those for Java's folder |

With a runtime file of the first form `menu_launcher` and `menu_java` pass with
`not needed by a runtime file of the first form`, and so does `menu_access` when no setting names the file. When no
runtime was found, or its file does not read, `menu_runtime` says why and the other three fail with
`no menu runtime was found`. When the self-test was stopped before it came to these rows, each fails with
`the self-test was cancelled before this check ran`.

## Who starts the agent program

When a rip job has the mode on, the engine does not start the agent program itself. On Windows the engine runs with
raised rights, and a program it started would have them too, so it starts one program of lazymkv's own, the runner
`lazymkv-menu-run`, with the logged-on user's ordinary rights, in the user's own session. The runner starts the agent
program for each role; the agent program runs the menu tool, and the menu tool starts the Java program of each session.
So all of them run with the user's own rights and none with raised ones. The runner refuses to work if its own rights
are raised. Where the engine is not raised (other systems) it starts the runner as a plain child. The runner is
described in `docs/menu-agent/menu-command.md` ("The runner `lazymkv-menu-run`"); this document is about the agent
program.

The short version: lazymkv keeps the agent to the one command it was given and checks every answer, but it does not
make the agent program refuse other commands or other folders. That is the user's set-up, and the rules for it are
under "What the user's set-up must hold".

## What the agent program is started with

**The command line.** The user gives a command for each role (or one for all): a list whose first item is the program
and whose other items are its arguments. For example, a list of three items, the full path of a program, `--task-file`
and `{brief}`.

- The program must be a full path, and it is started as it is written: lazymkv does not look it up, it hands the full
  path to the system. A bare name or a relative path is refused (`the agent command's program is not a full path`).
- The program must not be a batch file: a program whose name ends in `.bat` or `.cmd` (in any letters) is refused on
  every system (`the agent command's program is a batch file`), because Windows would run it through `cmd.exe`. A user
  whose agent is started by a script names the program that runs the script, with the script as an argument.
- `{brief}` is replaced, wherever it stands in an argument, by the full path of the role's brief, and `{work}` by the
  full path of the role's work folder. A path is put in as it is spelled, not turned into another form of it. A path
  that holds a space reaches the program whole, as part of one argument.
- A command that never names `{brief}`, whose program is empty, holds a placeholder, is not a full path or is a batch
  file, or that is empty, is refused before anything is made. `{work}` may be left out: the program is started in its
  work folder, and the brief lies in it.
- A role without a command of its own takes the explorer's.

**The current folder** is the role's work folder, `RUN/ROLE/work`. It holds the brief, `BRIEF.md`; the explorer's
empty folder `scripts` for the scripts it writes; the checker's `ids.txt`; the reader's `ids.txt` and its pictures.

**The search path.** The folder of the role's bound command comes first, so that the bare name `lazymkv-menu` means the
copy bound to this role; then every entry of lazymkv's own search path that is a full path. An entry that is not a full
path is left out, because it would be looked up from a folder the program writes. The reader has no command, so its
search path has no such folder. A run folder whose path cannot stand as one entry of a search path (it holds the
list's separator, or is not plain text) is refused.

**The variables.**

- On Windows the program gets the system's usual named variables (the ones lazymkv's process runner passes to every
  program it starts), `PATH` as above, `NoDefaultCurrentDirectoryInExePath` set to `1`, so that a bare name is not
  looked up in the current folder by the programs that honour it (`cmd.exe` and the system's own look-up), and the
  variables the user named in the setting `menu_agent_env`. What holds for every program is the check after the role: a
  work folder that holds an entry named like the command makes the role void.
- `menu_agent_env` is a list of names, empty by default; it never holds a value. A name that is set in the engine's own
  environment is handed to the runner when the engine starts it, and the runner hands it to the agent program of each
  role; the menu sessions themselves get none of it. No value is written into the settings, the plan file, a log or the
  job folder. A name is left out, and the job's log says which (names only), when it is empty, holds `=` or a NUL,
  starts with `LAZYMKV_`, is `PATH` or `NoDefaultCurrentDirectoryInExePath` (letters' case ignored), repeats an earlier
  name, is not set in the engine's environment, or comes after 32 names that were allowed and set. A named variable
  reaches the agent program's whole tree of processes: it is the user's own program and the user's own secret.
- On Unix the program inherits the environment of the program that runs lazymkv, with `PATH` as above. A key in that
  environment reaches the agent program, and so does every other variable of it.

**No input.** The program's standard input is empty and closed.

**Two output files.** What the program writes on standard output and on standard error goes into
`RUN/ROLE/output.txt` and `RUN/ROLE/output.err.txt` as it arrives, each up to 64 MiB. What comes after is read and
dropped, and the run's record says that the output was cut. Nothing reads these files back; they are for the user.

**The answer.** The program ends by writing `answer.json` in its work folder, in the form of its role
(`docs/menu-agent/answer-format.md`). Its exit code is recorded and decides nothing: only a good answer counts.

## What lazymkv does, whatever the program is

These hold for every agent program, and each is checked by code (SA-8 to SA-11).

- It starts the program in its work folder and puts the bound command's folder first on its search path.
- It hands the program no variable of its own beyond the search path, on Windows the one above, and the names the user
  listed in `menu_agent_env`.
- It gives the program one command only: `lazymkv-menu`, bound to one role of one job, which counts the role's
  sessions, refuses a session beyond its limit and plays the disc's menu inside the contained runtime.
- It ends the program at its time stop, and on Windows its whole tree of processes. When the program has ended, it
  closes the command's state, which waits for a command still running, but for no longer than the session's seconds and
  270 more (120 with a runtime file of the first form): a state that something holds longer cannot be read. If the state
  then still marks a session, or cannot be read, it waits the rest of that same time before anything else happens. A
  build stage never starts while a contained process of any session may still run.
- It counts the role's session folders itself, below the runtime's own folder: an explorer may have at most its limit
  of folders named `eNNN`; a checker at most its limit of folders named `v-ID-K` for each id it was given; anything
  else in that folder makes the role void. The command's own count is recorded beside it and decides nothing.
- It looks at the work folder after the role: an entry named like the command (`lazymkv-menu`, with any extension, in
  any letters) makes the role void, as does a work folder that is a link or cannot be listed.
- It makes the role void when the command's state says a session left a process running or cannot be read.
- It reads the answer as a plain file with one link, not a symbolic link, of at most 1 MiB, parses it as its role's
  form, and copies the bytes it parsed to a new file in the role's folder. Every later stage reads only that copy, never
  the file in the work folder, which the agent could change after.
- It plays Play's check itself and reads the guard's label pictures with its own text recognition, so that no claim of
  the agent is taken on its word alone (design part 10).
- It copies the sessions' logs into the run folder and compares the copies before it removes the session folders, and
  it removes what it made: the job's session folders and the two copies of the command (`menu-command.md`). The two
  copies of the command are removed in any case; the session folders are kept when a copy of a log failed, and when a
  session left a process running, since that process may still be writing its session's log.

## A worked example

Everything here is made up: `my-agent` is not a real program and `MY_AGENT_KEY` is not a real variable. Replace them
with your own program, its options and the variable your program reads its login from, if it reads one.

An agent program that suits the mode can run without a person (no prompt, no window), run one command, read a PNG
picture and write a file. Suppose `my-agent` is installed as `C:\Tools\my-agent\my-agent.exe`, takes the task from a
file with `--task-file`, works in the folder `--workdir` names, never asks anything with `--no-prompt`, and reads its
login from the variable `MY_AGENT_KEY`. The settings file, loaded with `lazymkvctl settings set`, then holds:

```json
{
  "menu_agent_command": [
    "C:\\Tools\\my-agent\\my-agent.exe", "--task-file", "{brief}", "--workdir", "{work}", "--no-prompt"
  ],
  "menu_agent_env": ["MY_AGENT_KEY"]
}
```

- The program is a full path, not a batch file, and `{brief}` is named. `{work}` is put in where the program wants its
  folder; the program is started in that folder in any case.
- `MY_AGENT_KEY` is a name only. Set the variable where the engine runs, so that it is in the engine's own environment
  when a disc arrives; on Windows an agent program gets nothing else of the user's variables.
- The menu runtime needs no line here when the installed tree carries one, as the release package's does. For a source
  build, name your own as `menu_runtime` in `tool_paths` (point 4).
- A different command for the checker (and for the reader, if wanted) is a command for that role. The same file then
  holds an object in place of the list, and a role without a command takes the explorer's:

```json
{
  "menu_agent_command": {
    "explorer": ["C:\\Tools\\my-agent\\my-agent.exe", "--task-file", "{brief}", "--no-prompt"],
    "checker": ["C:\\Tools\\my-agent\\my-agent.exe", "--task-file", "{brief}", "--no-prompt", "--model", "big"]
  }
}
```

- Set up the program itself by its own configuration, as the rules below say: allow it the one command `lazymkv-menu`
  and file tools inside its work folder, and nothing else.

## What the user's set-up must hold

lazymkv cannot do these; the user sets them up in the agent program's own configuration. Three plain rules:

1. **Allow exactly one command: `lazymkv-menu`.** The agent program must be able to run that command and no other
   program. A shell, a copy of `lazymkv-menu` with a state of its own beside it, a script interpreter, a network tool:
   none of these may be allowed.
2. **File tools only in the work folder.** The agent program may read and write files inside its work folder, which
   `{work}` names, and nowhere else. In particular it must not be able to write the command's folder, the run folder
   above the work folder, or the runtime.
3. **No variable set on the command.** The user's command must not set a variable for `lazymkv-menu` or pass an
   option that changes where it reads its state. The command takes no option and no variable, and the only way it
   finds its state is by where its own file stands.

A set-up that holds these keeps the agent program to reading the pictures and writing a script and an answer. Several
of the pictures are drawn by a disc's own menu program, so a picture can carry words that are aimed at the agent. The
brief tells the agent to read such words and never to act on them; the set-up above is what makes that safe.

## What lazymkv cannot hold

- **A program the agent started and left running.** On Unix, lazymkv ends only the direct child of its start: a program
  that the agent program started and left running is not ended by lazymkv. On Windows the whole tree of processes
  is in one Job Object and is ended with it. So on Unix a loose set-up can leave something running after the role.
- **An environment it did not set.** On Windows the agent gets only the system's named variables and the names in
  `menu_agent_env`, so an agent program that takes a key from another variable of the user's does not get it. On Unix
  the agent inherits the runner's environment, so a key there reaches it, and so does anything else in it.
- **Other commands and other folders.** lazymkv cannot make the agent program refuse a command other than
  `lazymkv-menu`, or a file outside its work folder; a misled agent with the user's own rights can do what those
  rights allow. This is the cost of using a command and not a tool server, and the user's set-up is all that bounds
  it (rules 1 and 2).
- **A session count that is not the agent's own.** An agent that can also delete folders below the runtime's own folder
  is not caught by lazymkv's count of them.
- **What the agent's model service does with the pictures.** The agent program sends what it reads to whatever service
  it uses. lazymkv does not know or limit that.
- **The agent's rights.** The agent program runs with the user's own rights, and so does everything it starts.
- **A copy of the command that is not the bound one.** The command is bound by where its file stands, so an agent that
  can write a file and run it (rules 1 and 2 forbid it) could bind a copy to a state of its own.

What a misled agent can do to a map is bounded by the checks lazymkv makes on every claim (design part 10): the
map is only as good as those checks, never better than the picture shown.

## The time stops

Each role has its own, and the disc has one for all of them. A role's stop is the smaller of its own and what is left
of the disc's.

| What | Stop |
|---|---|
| The explorer | 5,400 seconds, and at most 150 sessions of 300 seconds each |
| The checker | 3,600 seconds, and each id run at most twice |
| The reader | 900 seconds |
| The whole disc | 10,800 seconds |
| The worker that reads the guard's pictures | 600 seconds |
| The wait after a role that was ended in the middle of a session | the session's seconds and 270 more, once; 120 more with a runtime file of the first form |

The time stop ends the agent program and, on Windows, its tree. It never cuts the wait after the role short: a role
ended at its stop can cost up to nine and a half minutes more (seven with a runtime file of the first form) before the
next stage starts, which may run past the disc's stop by as much. A role that ends without a good answer, for any
reason, fails the run; nothing is started a second time, and a run that was interrupted is not taken up again but
started anew.

## What the mode leaves on your machine

With a runtime file of the second form the mode leaves these between jobs. All but the entry on the `menu-runtime`
folder are made with the signed-in user's ordinary rights.

| What | Where | Who makes it |
|---|---|---|
| The menu work folder. While a job runs it holds the disc tree and the sessions; between jobs two lock files, and what a job could not clear away (below) | `%LOCALAPPDATA%\lazymkv\menu-work` | the runner, at the first job |
| The container profile `lazymkv.menu`, one name for every release | Windows' own list of profiles for the user, with a folder and a registry key | the launcher, asked by the runner at each job |
| The launcher's lock file, empty | `%LOCALAPPDATA%\lazymkv-menu-launch.lock` | the launcher |
| The runs' folders (point 8) | `%LOCALAPPDATA%\lazymkv\menu-agent` | the runner |
| One access entry, read and run, for the container | the `menu-runtime` folder beside the engine | the engine, at its start and before a job |
| At most two access entries, one for the user and one for the container | a window station, the Windows object that holds a sign-in's desktops, when another program of yours had one open and the launcher joined it | the launcher; they go when that window station ends |

**What a job can leave in the menu work folder**, and until when:

- **A job's session folders**, under `run`: when not all of its logs could be kept, when a session left a process
  running, or when it could not be read whether one did. The same goes for a disc tree, under `disc`, that could not be
  removed. No later job clears these away, except a session that is in the list of the next point.
- **`uncleaned.txt`**, the list of the sessions whose folder may still hold what a disc's program made: the folder could
  not be copied or deleted, the session left a process running, or the runner was ended in the middle. The next session,
  of any job, first deletes those folders; while one of them cannot be deleted no session is played.
- **A copy of a session's logs and pictures**, under `kept`: when the session's own folder could not be deleted or
  replaced. The next job removes it.
- **The disc tree and the sessions of a job that was cut short**, because the runner was ended or the machine stopped.
  The next job removes them.

`lazymkvctl menu-remove` (below) takes the whole folder away.

The access entry is the one change that the engine, which has raised rights, makes for this mode outside lazymkv's own
data. Windows passes it on to every folder and file below, except where an access list is protected against that. It is
added only to the folder beside the engine, and only when that runtime is used. **On the folder of a runtime of the
second form that you name yourself you set it**, since lazymkv does not change a folder of your own. Without it the
first session fails, unless the folder is one that Windows opens to every container, as it does the Program Files
folders.

To set it, first ask the launcher for the container's identity, with `lazymkv-menu-launch --setup --work DIR`. `DIR`
must be a folder that is there already; give the menu work folder. In an ordinary Command Prompt of the user the mode
runs for, in the engine's folder (when the first line says that the folder exists, go on):

```text
mkdir "%LOCALAPPDATA%\lazymkv\menu-work"
lazymkv-menu-launch --setup --work "%LOCALAPPDATA%\lazymkv\menu-work"
```

This is the set-up that every job asks for too. The identity is the word after `sid=` in the line it prints. Then, in an
elevated prompt, with that identity and the folder that holds your runtime file:

```text
icacls "C:\Tools\my-runtime" /grant "*S-1-15-2-...:(OI)(CI)(RX)"
```

## Taking the mode's set-up away

If lazymkv's Setup installed lazymkv, removing lazymkv does this for you. The uninstaller runs `menu-remove` with your
ordinary rights, and also `menu-remove --runs` when you answer "Yes" to the question about your settings
([the installer's notes](../phase5/installer.md)). The commands below are for doing it by hand.

```text
lazymkvctl menu-remove
```

It removes the container profile, the launcher's lock file and the menu work folder. The engine need not run. Run it

- **on Windows, as the user the mode ran for, in an ordinary prompt**: with administrator rights it refuses, since it
  deletes a folder that the user can write;
- **while no job is running**: it sees a menu session that is being played, but not a job between two sessions, and that
  job would lose its map.

When it worked it prints two lines and ends with 0:

```text
removed: the container profile, the lock file and C:\Users\...\lazymkv\menu-work
left: the runs' folders in C:\Users\...\lazymkv\menu-agent, and the access entry on the menu-runtime folder, which goes with that folder
```

Run the command before you delete the lazymkv folder, since it needs the launcher that stands beside it. If you turn
the mode on again later, the next job sets up what it needs.

The runs' folders hold the logs and pictures of your discs. When you no longer want them:

```text
lazymkvctl menu-remove --runs
```

It deletes `%LOCALAPPDATA%\lazymkv\menu-agent` and nothing else, and removes a link in it without following it. It
deletes nothing when a link stands in its place or in that of the folder `lazymkv`. Run it as the command above, in an
ordinary prompt and while the engine is not working on a disc. It needs no launcher. When it worked, or when there was
nothing to delete, it prints one line and ends with 0:

```text
removed: C:\Users\...\lazymkv\menu-agent
```

Either command takes the folder `lazymkv` itself away when nothing is left in it.

A refusal is one line on standard error, after `lazymkvctl: `:

| Sentence | Exit | What you can do |
|---|---|---|
| `menu-remove works on Windows only` | 4 | Nothing: the other systems have no such set-up |
| `menu-remove must be run without administrator rights; it works on your own account's folders` | 4 | Use an ordinary prompt |
| `the user's own folder is not known (LOCALAPPDATA is not set)` | 10 | Run it in your own signed-in session |
| `lazymkv-menu-launch is not beside lazymkvctl` | 11 | Run the `lazymkvctl` of the installed tree |
| `lazymkv-menu-launch can be changed without administrator rights` | 12 | The same |
| `the folder <path> cannot be made`, `the folder <path> cannot be used: its path cannot be read, or it is on the network` | 13 | Look at what stands at that path. The launcher needs the folder for its removal, so it is made when it is gone |
| `a menu session is running; run this again when it has ended` | 14 | Wait |
| `the set-up could not be removed: <the launcher's last line>; delete the folder <path> as an administrator, then run this again` | 15 | See below the table. The part after the semicolon is there only when the launcher said that its removal failed and the menu work folder was there before the command; else the sentence ends with the launcher's line, or with `no answer` |
| `the set-up could not be removed: lazymkv-menu-launch could not be started (error <n>)` | 15 | `<n>` is Windows' error number. Check that the program beside `lazymkvctl` is the release's own |
| `the container profile is removed, but the folder <path> could not be deleted; delete it as an administrator` | 16 | See below the table |
| `the lock file <path> is still there` | 17 | Look at it. lazymkv's own is an empty file and can be deleted; another program's file of that name is not touched |
| `the folder <path> could not be deleted` (`--runs` only) | 18 | Look at what stands there. A link or a file in the place of that folder, or of the folder `lazymkv`, is left as it is |

Any other argument after `menu-remove` is an error of the command line, exit 2. Of the sentences above, `--runs` has the
first three and its own.

**When every job says `(a session's folder could not be removed)`.** A disc's program made something in its session's
folder that lazymkv cannot delete, or the list `uncleaned.txt` is damaged. lazymkv then plays no session for that user,
so that no later disc meets what was left; every job goes on without a map. Run `lazymkvctl menu-remove`.

**When `menu-remove` says that a folder must be deleted as an administrator:**

- **Which folder.** Exactly the one whose path the sentence prints. Do not write `%LOCALAPPDATA%` in its place: in a
  raised prompt of another account that name leads to that account's folder.
- **When.** While no job and no menu session is going.
- **How.** Open a Command Prompt as administrator and type this, with the printed path between the quotes:

  ```text
  rmdir /s /q "<the path the sentence prints>"
  ```

  It must be a Command Prompt. In PowerShell `rmdir` is another command, with other arguments.
- **Links.** A disc's program may have left links in the folder. This command was tried on a folder that holds
  junctions to a folder outside it: it removed the links and left every file outside as it was.
- **A folder that resists deletion.** A disc's program can give a folder an access list that keeps you out. lazymkv
  deletes such a folder by itself before the next session, since the folder is yours and an owner may change its list.
  One kind is left over: a folder that takes the owner's rights away too and holds anything. lazymkv cannot see what is
  in it, so it plays no session until the folder is gone. `menu-remove` does not open folders up, so it can stop at
  either kind. Both kinds were tried on 2026-12-28, and the `rmdir` command above took each of them away at the first
  try.
- **When it is refused** all the same, leave the folder where it is, turn the mode off (point 5) and open an issue on
  the project's page. lazymkv uses the folder for agent mode only.
- **Once the folder is gone**, run `lazymkvctl menu-remove` again, in an ordinary prompt. It takes away what is left.
