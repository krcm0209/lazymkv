# The agent program's harness

Agent mode lets a user's own agent program find out what a disc's menu calls its choices. lazymkv starts that program
for up to three roles (the explorer, the checker and the reader) and builds the map from the answers it accepts. This
document says what the program is started with, what lazymkv does and checks whatever the program is, what the user's
own set-up of the program must hold, and what lazymkv cannot hold. It describes the code of
`lazymkv-tools::menu_agent` as built; the verb that runs it is described in `docs/menu-agent/menu-command.md`
("The verb `menu run`") and the notes of the pull requests are `docs/menu-agent/step-5-start-agent.md` and
`docs/menu-agent/step-5-engine-step.md`. Every example below is made up.

> **Read this before you switch agent mode on.** The agent program is given a brief, a work folder and the menu tool,
> and through the tool it sees pictures and text from the disc's menus. Whatever that program sends to its maker's
> service leaves this machine, and lazymkv neither sees nor limits it. The program runs with your own rights and can do
> what you can do on this machine. Agent mode is off until you name a command in `menu_agent_command`.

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
  120 more: a state that something holds longer cannot be read. If the state then still marks a session, or cannot be
  read, it waits the rest of the session's seconds and 120 more before anything else happens. A build stage never starts
  while a contained process of any session may still run.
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
  "menu_agent_env": ["MY_AGENT_KEY"],
  "tool_paths": { "menu_runtime": "C:\\Tools\\menu-runtime\\runtime.json" }
}
```

- The program is a full path, not a batch file, and `{brief}` is named. `{work}` is put in where the program wants its
  folder; the program is started in that folder in any case.
- `MY_AGENT_KEY` is a name only. Set the variable where the engine runs, so that it is in the engine's own environment
  when a disc arrives; on Windows an agent program gets nothing else of the user's variables.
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
| The wait after a role that was ended in the middle of a session | the session's seconds and 120 more, once |

The time stop ends the agent program and, on Windows, its tree. It never cuts the wait after the role short: a role
ended at its stop can cost up to seven minutes more before the next stage starts, which may run past the disc's stop by
as much. A role that ends without a good answer, for any reason, fails the run; nothing is started a second time, and a
run that was interrupted is not taken up again but started anew.
