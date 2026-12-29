# Agent mode: a user's own agent reads a disc's menu: design

Date: 2026-12-04.
Status: the menu crawler's trial did not pass and the owner stopped the crawler on 2026-12-04 (part 2). In the design
conversation that followed the owner gave five answers (AM-0 to AM-4, part 4). The rest is the designer's, listed in
part 15. On 2026-12-05, asked "Do you approve the agent-mode design?" with the calls of part 15 put before them, the
owner answered "Approve it". Nothing is built. Only step 1, a trial on the Mac, is to be planned from this document;
every later step has its own plan and waits for the owner at the stop before it.

"The spec" is `docs/superpowers/specs/2026-10-04-lazymkv-design.md`; "the menu maps design" is
`docs/superpowers/specs/2026-11-17-menu-maps-design.md`; "the engine design" is
`docs/superpowers/specs/2026-11-24-engine-menu-maps-design.md`; "the crawler design" is
`docs/superpowers/specs/2026-11-24-menu-crawler-design.md`; "the format" is `docs/menu-maps/format.md`. "The spike" is
the menu work's own tooling, which is not on `main`: the tools are under `experiments/menu-spike/menu/` on a local
branch (their `README.md` describes them as built), and the captures, maps and session folders are private data
outside the repository. AM-0 to AM-4 are the owner's answers and AD-1 to AD-26 the designer's calls, both recorded
here.

## 1. Intent

The menu work exists so that a person who puts any disc into lazymkv gets what the disc's own menu says about its
tracks (the crawler design, part 1, has the owner's words). A map made ahead of time serves only discs somebody mapped
before, so the map has to be made during the job.

Two ways of making it have been tried. AI agents made the maps of 13 discs and read every one of them. Plain code, the
crawler, was tried next so that no user would need an agent, and it did not carry over to discs it had not seen (part
2). The owner's decision of 2026-12-04:

> "Stop here, but let's plan to add an agent-mode for menu interpretation for users who want to supply their own
> agent"

So the map at rip time becomes an option. A user who wants the menu's word sets the command that starts an agent
program they already use; lazymkv starts it during the job and builds the map from what the agent finds. A user who
sets nothing gets exactly what lazymkv does today, with no model, no network and no cost.

## 2. What the crawler's trial found

The trial of the crawler design's step 1 ran on the Mac from 2026-11-25 to 2026-12-04, with the code frozen before the
final score.

| Condition (the crawler design, 8.2) | Needed | Got |
|---|---|---|
| No wrong confirmation on any of the 13 discs | 0 | 0 |
| Right on the discs that have a commentary or an audio description | 7 of 11 | 6 of 11 |
| Right on the held-back discs | 2 of 5 | 1 of 5 |

- The crawler never gave a track a role it does not have. It gave 14 of the key's 27 confirmations.
- On the discs it was developed on it was right on 5 of 6. On the discs it had never seen it was right on 1 of 5:
  each fix answered a cause one development disc showed, and the unseen discs brought other causes (a list before
  the main menu, a menu larger than the session cap, another playlist taken for plain Play, a label that is only
  "ON").
- It is slow where it works. A menu keeps state, so every step of the walk starts the disc's menu again: 143 to 300
  sessions and 1.5 to 4 hours for a disc on the Mac, at 43 seconds a session on average.
- What held: the rules that keep a map from being wrong (no wrong confirmation on 13 discs), and the effect of a
  choice read from the log without reading any text.
- lazymkv's text recognition, tried on the label pictures of eight discs, found the role word in 26 of the 26 labels
  that hold one, and the whole label in about 40 % of all labels.

The owner chose to stop (AM-0). No profile for a menu family and no later step of the crawler design is built. The
crawler's code stays on its local branch and is not part of lazymkv.

## 3. What exists today

The crawler design's part 2 describes the driver, the log reader, the replayer, the macOS sandbox and what the engine
has and lacks; all of it still holds. What matters here beyond that:

**How the 13 maps were made** (the spike; its tools are Python and run on the Mac only)

- Three agents worked on each disc, each from a written brief: an explorer (run on the model `sonnet`), a checker
  and a second reader who sees the label pictures and none of the earlier readings (both on `opus`).
- An agent has one tool: a command that plays a script of key presses in the sandbox, writes pictures and prints the
  driver's log lines. The script language has keys, waits for the picture to settle or for an event, named shots and
  a state line.
- An agent never writes a map. Its answer is a structured list of claims: for each choice the section, the label as
  read, the script that reaches it and the session that ran it.
- Plain code builds the map from those answers. The effect of a choice is taken from the named session's log, never
  from the answer's words. A choice becomes `checked` only when the checker's own session ran the same script byte
  for byte, its log gives the same effect, the highlight was on the item and the label was read back the same. It
  becomes `replayed` only after three agreeing replays that no agent takes part in.
- It took about 0.55 million tokens for each disc. The explorers needed 18 to 31 sessions for a disc; the checks and
  the replays of every choice (327 choices in the 13 maps) came on top. Nobody measured the wall time for one disc.

**What lazymkv has and lacks**

- The reader, the tie and the rule are in `core::menu` and work on any v1 map. Only the developer tool uses them
  (`lazymkv-dev decide --menu`); the engine's file phase passes no map.
- A job does not keep the files a Java menu needs, and nothing on Windows runs a disc's menu.
- lazymkv has no notion of a program the user supplies. `Settings` holds overrides for the paths of fixed tools
  (`ToolPaths`, the Java runtime among them) and refuses unknown keys. There is no plug-in, no tool server and no
  scripting hook.
- Every helper process runs in a Windows Job Object with a time cap. None has a restricted token or a file-system
  limit.

## 4. The owner's answers of 2026-12-04 (AM-0 to AM-4)

- **AM-0.** Given the trial's report and asked "What should happen with the menu crawler: stop here, build profiles,
  or another approach?", with stopping recommended, the owner answered: "Stop here, but let's plan to add an
  agent-mode for menu interpretation for users who want to supply their own agent".
- **AM-1.** Asked "What does a user supply: their own agent program, or only a model key?", the owner answered "Their
  own agent program". The choice was put as: the user's agent program drives lazymkv's menu tool, and lazymkv ships
  the tool and the briefs and never holds a key; or the user brings only a key, and lazymkv contains the agent and
  talks to a provider.
- **AM-2.** Asked "Does lazymkv start the user's agent itself during a job: yes, in the job, or the agent hands the
  map in?", the owner answered "Yes, in the job". Put with it: a setting holds the command; for each disc with a Java
  menu the job starts it, waits up to a time limit and decides with the map, and with no map in time decides as
  today; the menu must then run on the ripping machine, so the Windows sandbox has to be proven first.
- **AM-3.** Asked "May a map from a user's agent drop a track on its own: yes, as today's maps, or hold for a yes?",
  the owner answered "Yes, as today's maps". Put with it as the designer's addition: lazymkv's own text recognition
  must also find the role word in the label's picture (AD-8). Amended 2026-12-28 (AM-6): a role drops its track only
  when the user's answers leave that kind out. Else the track stays, with the name and the place of its kind.
- **AM-4.** Asked "How should the user's agent reach lazymkv's menu tool: a command and briefs, or a tool server
  (MCP)?", the owner answered "A command and briefs". The cost named with it: the agent needs permission to run
  commands while it reads pictures from a disc nobody vouches for; lazymkv can say so in the brief and tell the user
  to allow only its one command, and cannot enforce that.

AM-1 to AM-4 reverse the crawler design's CO-1 ("Plain code only") for the users who switch the mode on, and for
nobody else.

Amended 2026-12-27, after steps 1 to 5 were built:

- **AM-5.** Told that the mode reads Java menus only, the owner wrote: "ensure our plans include building out agent mode
  for Java-less Blu-ray and 4K discs, as well as DVDs." So both are planned steps of this document and no longer things
  left for later: step 6 and step 7 (part 12).
- **AM-6.** Every rule on what is kept becomes an option of the user's, asked before the first rip (the spec, D24 and
  13.1), and the owner wants that configuration "seamless/shared between regular and agent mode". So agent mode gets no
  choices of its own about what to keep. A map says what a track is, and the user's one set of answers says whether it
  is kept. Part 10's "a confirmed role drops the track" (AM-3) is then the answer of a user who does not want
  commentaries; for one who does, the track is kept and the map says what it is. Built in phase 5; until then AM-3
  holds as written. (Built, 2026-12-28; `docs/phase5/what-to-keep.md`. A job from before the questions keeps AM-3 as
  written.)

## 5. Goals, non-goals and anti-goals

Goals
1. A user who has set an agent command gets a menu map made during the job, for a disc with a Java menu, with no
   person at rip time.
2. A user who has set none gets exactly today's behaviour. The mode is off by default, and lazymkv starts no agent
   and uses no network for it unless the user set the command.
3. lazymkv holds no model key and speaks to no model provider. Whatever the agent sends to its model is sent by the
   user's own program under the user's own account.
4. An agent's word alone confirms nothing. The stream a choice selects comes from the driver's log and from replays.
   The label counts only under the checks of part 8.5.
5. The map is format v1 as it is, so the reader, the rule and `decide --menu` work on it unchanged.
6. A disc whose menu the agent cannot read, and an agent that fails or runs out of time, decide exactly as today, and
   the job says why in one line.
7. Each step ends with numbers and a stop at which the owner decides.

Non-goals (each has a later home in part 16)
- A model built into lazymkv, and a setting for a model key (AM-1).
- A tool server for agents that cannot run a command (AM-4).
- Limiting what the user's agent program may do on the machine. lazymkv starts it; it does not contain it (part 11).
- Blu-ray discs without a Java menu, and DVDs. Amended 2026-12-27 (AM-5): not in steps 1 to 5; planned as steps 6
  and 7.
- Any change to the rule, and any new role.
- Sharing maps between users, and a map made ahead of time as a routine step.

Anti-goals (these would make it a failure even if it works)
- A wrong role in a map.
- A disc's Java running outside a sandbox, anywhere, ever.
- A claim of the agent reaching a decision without the plain-code checks of part 8.5.
- A job that fails, is held, or runs past its time cap because of the agent.
- lazymkv starting an agent, or sending a picture anywhere, for a user who did not ask for it.
- The owner typing, photographing or checking anything by hand as a routine step.
- A disc title, a person's name or a map's text in the public repository. Every example in this document is made up.

## 6. Constraints

- The engine runs on Windows. The spike's tools and the sandbox run on the Mac.
- Nothing is built on, written to or changed on the mini PC without the owner's explicit yes.
- No new crate without the owner's yes. lazymkv ships no Java runtime (ARCH-7).
- One renderer: a job must be replayable from its own folder, so the map a job decided with is kept in that folder.
- The owner's captures, maps and recordings are private data, read only, and never copied into the repository.
- The spike's branch cannot be merged or pushed as it is (it was never meant to be, and one of its files names
  recordings by title). Whatever lazymkv takes from the spike is written anew for lazymkv: the tool in Rust, the
  briefs as new text files checked for titles.

## 7. Approaches considered

Who explores:

| Approach | What it is | Trade-off |
|---|---|---|
| Plain code | The crawler | No cost for a disc and no network. Tried: right on 1 of 5 unseen discs, hours for a disc (part 2). Stopped (AM-0). |
| A model built into lazymkv | The user gives a key; lazymkv runs the agent | One setting for the user. lazymkv holds a secret, speaks to providers and must follow their changes. Not chosen (AM-1). |
| **The user's own agent program (chosen, AM-1)** | lazymkv starts a program the user already uses | lazymkv holds no key and knows no provider. The user sets the program up and pays for its use. |

When the agent works (AM-2):

| Approach | What it is | Trade-off |
|---|---|---|
| **In the job (chosen)** | The job starts the agent and waits under a time cap | Set once; no person at rip time. Needs the menu to run on the ripping machine, so the Windows sandbox comes first, and the job is longer by the agent's time. |
| The agent hands the map in | The job decides as today; the user runs the agent when they choose | Works with the Mac's sandbox today. Somebody starts the agent for each disc, and a map that comes late means making the file again. |

How the agent reaches the menu (AM-4):

| Approach | What it is | Trade-off |
|---|---|---|
| **A command and briefs (chosen)** | The agent runs one lazymkv command and writes its answer to a file | How the 13 maps were made. Works with any agent program that can run a command and read a picture. The agent needs permission to run commands. |
| A tool server (MCP) | lazymkv offers the same actions as tools | The agent needs no permission to run commands. More to build, the briefs proven again, each agent program set up differently. Later (part 16). |
| The agent writes the map | The agent hands in a finished map | The agent's word would confirm a role. Dropped. |

## 8. The mode

### 8.1 The boundary

One contract, the menu maps design's: given a disc's menu files, return a map or say plainly that it could not. The
rest of lazymkv sees only maps. Behind the contract a user's agent steers the sessions, and plain code decides what
its claims are worth.

### 8.2 The parts

1. **The menu runtime:** the driver and the Java it runs, inside a containment (step 2 for Windows).
2. **The menu tool:** one command of lazymkv's that plays a key script in the runtime, writes the pictures into the
   session's folder and prints the driver's log lines. It is the agent's only way to touch a menu.
3. **The briefs:** three text files that ship with lazymkv, one for each role (explorer, checker, second reader).
4. **The map builder and the replayer:** plain code that turns the agents' answers and the sessions' logs into a v1
   map and climbs the ladder.
5. **The engine's step:** starts the agent for each role, runs the builder and the replayer, puts the map into the
   job folder, and hands it to Decide.

Amended 2026-12-27 (the menu runtime's step 3): on Windows part 1 is now four things. The driver and two Java archives,
built by lazymkv's CI; the containment, which is lazymkv's own launcher `lazymkv-menu-launch`; a runtime file that lists
the driver and the archives; and a Java 8 that the user installs. What they are is in
`docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md`, and how lazymkv finds and uses them in
`docs/menu-agent/runtime-step-3-engine.md`.

### 8.3 What happens for one disc

1. **Is there anything to do?** The step runs only when all of these hold: the user set an agent command; the disc
   has a Java menu and the job kept its files (step 3); a Java runtime is found; the containment is available. When
   one does not hold there is no map, and the job says which in one line.
2. **Explore.** lazymkv starts the agent command with the explorer's brief. The agent plays scripts through the menu
   tool, looks at the pictures, and writes its answer: where the menu starts, how plain Play is reached, and each
   audio and subtitle choice it found with its section, its label as read, and the script and session that show it.
   The builder takes each claim's effect from that session's log and enters the choice at level `read`. A claim whose
   session shows no effect, or another effect, gives no choice.
3. **Check.** lazymkv starts the agent again, as a new process with the checker's brief. For each choice to be
   confirmed (8.4) the checker runs the stored script itself, says where the highlight is and reads the highlighted
   item's label. It is not shown the explorer's reading (AD-7). The builder compares the two readings and promotes a
   choice to `checked` only when all the conditions of 8.5 hold.
4. **Second reading.** Where the two readings of a label differ, lazymkv starts the agent a third time with only the
   label pictures and none of the earlier readings. A third reading equal to one of the two settles the label;
   otherwise the choice stays at `read`.
5. **Replay.** The replayer runs the script of each checked choice three times with no agent. Three equal effects
   make the choice `replayed`.
6. **Hand over.** The map is written into the job folder and Decide reads it (part 9).

Every start of the agent is a new process that knows nothing of the others except what the brief and the files in
its working folder tell it. That is what makes the second reading blind.

Amended 2026-12-16 (agent mode's engine step; `docs/menu-agent/step-5-engine-step.md`): steps 2 to 5 are done by a
program of lazymkv's own, the runner `lazymkv-menu-run`, which the engine starts with the logged-on user's own rights;
the engine does steps 1 and 6. The conditions of step 1 are checked in this order, and the first that fails ends the
step with one line, `menu map: not made: <reason>`: the mode is on; the job has no mark of an earlier run; the job kept
its menu files; the job has a disc ID (a map can act only with one, so a DVD or an unreadable key file gets none); a
runtime file is named (`tool_paths.menu_runtime`); the runner, the menu tool and the text recognition worker stand
beside the engine and the user cannot write them; the command passes its check; the runner's work folder is known; and,
once the engine holds the one-run-at-a-time lock, the user's folder holds no folder of this job's name (the engine's own
mark of it was lost). "A
Java runtime is found; the containment is available" can be known only by trying, so before the agent is started the
runner plays one session of 60 seconds and starts no agent unless it ran and left no process. Step 6 is the engine's: it
reads back the runner's end record and the map as files of a folder the user can write, checks them, and writes
`menu-map.json` into the job folder only when the map reads and names the job's own disc.

Amended 2026-12-27 (the menu runtime's step 3; `docs/menu-agent/runtime-step-3-engine.md`): the order of step 1 has more
conditions. "A runtime file is named" is now "a runtime file is found and reads": the one `tool_paths.menu_runtime`
names, or the one beside the engine. After the three programs, and only for a runtime file of the second form, come: the
launcher stands beside the engine and the user cannot write it; a Java 8 is found; and the paths of the runtime's
folder, of Java's folder and of the menu work folder are ones the launcher takes. The last condition of all, after the
lock and the look at the user's folder, is that the container may read the runtime's folder; the engine adds the one
access entry when it is missing. The runner then has one more stage, `set-up`, before it plays the session of 60
seconds.

### 8.4 Only what can change a decision is confirmed (AD-9)

The 13 maps confirmed every choice, which is most of their sessions: one check and three replays for each of about 25
choices a disc. A job confirms less. After the explore step the builder knows which audio streams have a choice whose
label holds a role word (`core::menu::role`). The check and the replays are run for plain Play and for every choice
that selects one of those streams. Every other choice stays in the map at `read`, where the format gives it no role.

A stream's tie is as strong as its weakest choice, so a choice of such a stream that cannot be confirmed leaves the
stream without a role. That is a miss and never a wrong claim.

Amended 2026-12-27 (AM-6): what can change a decision will depend on the user's answers. Phase 5's design says which
choices are confirmed for which answers, and whether an agent is started at all for a user whose answers leave its map
nothing to change, since a run costs time and may cost money.

Amended 2026-12-28: a map that is made has both kinds of choice confirmed, commentary and audio description, whatever
the answers are (KP4-R12). A menu that calls the main sound track a commentary drops nothing, so a map that knew one
kind alone could drop a track that the whole map keeps. Whether an agent is started at all is in part 9.

### 8.5 Rules that keep it from being wrong

The spike's merge rules carry over as changed by AD-7, and the crawler design's part 7.3 carries over except for its
rule that a label's two readings must be of different pictures (AD-26). In short:

- **Effects come from logs.** The playlist and the streams of a choice are read from the driver's log of the session
  the claim names, in the last state logged while the film's clock runs, and never from the agent's words.
- **No effect is read from a stalled start:** not when the film's clock does not run, and not when a wait for a
  playlist timed out.
- **A check must be the same script.** The checker's session counts only when it ran the stored script byte for
  byte and its log gives the stored effect.
- **A label needs two readings that agree,** after normalising case, spacing and accents, from two agent processes
  of which neither saw the other's reading. The comparison is the builder's, not an agent's (AD-7). The two
  processes run the same stored script, so they read the same frame. The crawler design asked for two different
  pictures because its one reader was a program, which reads a frame the same way every time. Here the readers are
  two separate runs of an agent, and the role word has a third reader of another kind in the guard below (AD-26).
- **The text recognition guard (AD-8).** A choice whose label holds a role word is promoted past `read` only when
  lazymkv's own text recognition finds that role word in the label's picture. The guard reads one word and does not
  need the whole label.
- **No text, no role.** An icon, a tick box or a label drawn in the video gives a choice without a label.
- **An "off" wording needs a person's decision** before it gives a role (the format, "The off-decisions file"). A
  job has none, so such a choice gives no role.
- **The rule's own guards are untouched:** the programme reference is never dropped, the stream plain Play selects
  is never confirmed, and a Keep override wins.

### 8.6 The agent command and what the agent is given

The setting holds a program and its arguments, with two placeholders that lazymkv fills in: the path of the brief and
the path of a working folder. lazymkv starts the program directly, with no shell in between. One command serves all
three roles; the setting may name another command for a role, so that a user can give the checker and the second
reader a stronger model than the explorer, as the 13 maps had (AD-4).

What the agent program must be able to do: run without a person (no prompt, no window); run one command; read a PNG
picture; write a file. The settings page and the documentation say so, with a worked example for at least the agent
program the owner uses.

What lazymkv gives it:
- the brief, which names the one command, the script language, the answer's form and the rules;
- a working folder inside the job's menu folder, for its scripts and its answer;
- the menu tool on its path, bound to this job's sessions: the tool refuses a script or a folder outside them.

What lazymkv does not give it: the disc's title or any looked-up name, a path into the library or the staging share,
any key or token, or the disc's files themselves. The agent sees the menu only as pictures and log lines.

What bounds it:
- The process tree runs in a Job Object, below normal priority, with a time cap for each role and one for the disc.
  At the cap it is ended and the step fails as in 8.3.
- The menu tool counts sessions and refuses more than the disc's limit, so an agent that loops ends.
- The answer is a JSON file in the working folder, checked against a fixed form. A missing or malformed answer is a
  failed role.
- The program's output goes to a file in the job folder, for the user to read when a role fails.

Amended 2026-12-16 (agent mode's engine step): the working folder is not inside the job's folder, because the engine's
data folder can be written only with raised rights and the agent has the user's own. The work is in a folder of the
user's own, `%LOCALAPPDATA%\lazymkv\menu-agent\<job>\` on Windows (`<data folder>/menu-agent/<job>/` where the engine is
not raised), each role's work folder `run\<role>\work` in it. The program's output goes to a file in that run folder,
not the job's, and the run folder is kept `retention_days` after the run and then removed by the next runner; the job
folder gets only the map and three small files of the engine's own: the mark `menu-agent.json`, the plan file
`menu-agent-plan.json` and, for a run that was stopped, the stop file `menu-agent.stop`. The agent has the user's own
rights because the runner that starts it was started with them. The worked example is a made-up program and a made-up
variable, not a real agent program (`docs/menu-agent/agent-harness.md`), and a setting `menu_agent_env` names the
variables that reach the agent program, names only.

### 8.7 Time and timing

- Waits are for the picture to settle or for an event, with a longest wait, as the crawler design's 7.4 says.
- Sessions run one at a time. The key presses the spike lost were lost when sessions ran side by side.
- How long a disc takes is not known. The explorers needed 18 to 31 sessions of 30 to 45 seconds on the Mac, to which
  the agent's own thinking, the checks and the replays of 8.4 are added, and the mini PC is much slower. Step 1
  measures it on the Mac and step 2 on the mini PC. The caps' values are set from those numbers.

### 8.8 The player the menu sees

As the crawler design's 7.5: the menu language is the first of the user's wanted languages, region as the 13 maps
were made, and the profile is recorded in the map.

Amended 2026-12-16 (agent mode's engine step): the settings hold no list of wanted languages, region or country, and
lazymkv's wanted languages are known only after the lookup. The player's profile is fixed at region `A`, country `us`
and English for the menu, the audio and the subtitles, as the 13 maps were made, and it is recorded in the map. A
setting for it is a later step. Amended 2026-12-27 (AM-6): it is no setting of its own. The languages come from the
user's one set of answers, once phase 5 has built it.

Amended 2026-12-28: built. The player's sound is in the language that the user has first, and its subtitles in the
user's first language of subtitles. English stands in where the user wants no subtitles to show by themselves, and for
the film's own language while nobody knows it. The menu stays in English, because the role words are looked for in
English; region and country stay as they were. The player has one profile for a disc, so the first title that needs the
map gives the film's own language. A job from before the questions gets the English player.

## 9. How a job uses the map

The crawler design's part 11 carries over with the agent in the crawler's place:

- A new step in the file phase, before Decide. The disc is gone by then; the step works from the files step 3 kept.
- The map is written into the job folder. Decide reads it with the shared reader (`read_menu_pair`, `menu_input`),
  and `decide.json` gains the `menu` block.
- No map, a refused map, and an agent that failed or ran out of time all decide as today, with one line in `job.log`
  and one note on the job.
- A replay of the job reads the job's own map and starts no agent.
- The engine design's parts 10.3 to 15 carry over where they do not speak of a share. Its lookup of a map made ahead
  of time stays parked.

Amended 2026-12-16 (agent mode's engine step): the new step is the action `MakeMenuMap`, between
`ExtractSubtitleEvidence` and `Decide`. The map reaches Decide as the file `menu-map.json` in the job folder, which
Decide reads on both of its input builders, and the relay hands a replay's `decide` the same file as `--menu`. The one
line is `menu map: not made: <reason>` (every line of the step starts `menu map: `); the step adds a line when the
runner is started, because a run takes up to three hours, and a line for the variables left out. The one note is
`menu_map_not_used`, with the whole line as its detail; it is removed when a map is put into the job folder, and not set
for a job that kept no menu files. A job gets one start of the runner, ever: the engine's mark `menu-agent.json` is
written before the start, and a run is never started a second time, but what it made is kept: a map the runner finished
is put into the job folder even when the engine stopped before it read it back (the line is `menu map: made (found after
the engine stopped)`), and only a run that did not finish costs that job's map. A job that waits for its agent holds its
place in the file phase, so with `file_phase_concurrency` at its default every other job's file phase waits behind it,
up to the disc's time stop; rips of other discs go on.

Amended 2026-12-28 (KP4-R9, KP4-E24): no agent is started without a use for its map. The step reads each title's
`passes.json`, and when the menu can change what is kept of none of them it writes `menu map: not made: nothing in the
disc's menu can change what you keep` and sets the note `menu_map_not_needed`, which holds no job. No agent is started
either while the film's name is still owed, since the name can change what is kept and gives the player its languages:
the job waits for the lookup and comes back to the step. A map is made only right after the rip. When an answer in
review gives the menu a use later, Decide puts the note `menu_map_not_used` in place of the other one, and says so.

## 10. How far such a map is trusted (AM-3)

A confirmed role from a user's agent drops the track, as a confirmed role from the 13 maps does. The owner ruled so
knowing that a user's agent may run any model. Amended 2026-12-28 (AM-6): it drops the track when the user's answers
leave that kind out, and otherwise only says what the track is.

What makes that defensible is that the agent supplies only the label's wording. The stream comes from logs and
replays, the wording needs two readings that agree, and the role word must also be found by lazymkv's own text
recognition. A weak model costs coverage long before it costs a wrong role.

What a wrong claim could cost, under the guards that stay: one track that is neither the programme reference nor the
stream plain Play selects is left out of one job's file, and the job's note names it and the menu's words. Nobody
notices until the track is missed, and then the disc is ripped again.

The map records that an agent made it and with which briefs. No rule reads that (the engine design's EM-11): nobody
can verify it.

A disc's own code produces the log a map is made from. A disc that escaped the Java runtime inside the containment
could write a false log, so a map is evidence about a disc only as far as that disc is trusted.

## 11. What runs where, and what leaves the machine

Three programs take part, with different rights:

| Program | Rights | Network |
|---|---|---|
| The disc's Java, in the menu runtime | Contained: writes to one folder, reads the disc's kept files and the runtime, starts nothing | None |
| The user's agent program | The user's own rights; a time cap and a Job Object, nothing more | Whatever it needs to reach its model |
| lazymkv (the engine, the menu tool, the builder) | As today | None for this mode |

Amended 2026-12-16 (agent mode's engine step): the menu tool and the builder run inside the runner `lazymkv-menu-run`,
which the engine starts with the logged-on user's own rights, so they have the user's ordinary rights and not the
engine's raised ones. The engine itself is as today.

- **The agent reads pictures that a disc's code drew.** A menu can show any text, so a picture can carry words aimed
  at the agent. The brief says that text in a picture is something to read and never something to do. The
  documentation tells the user to allow their agent only lazymkv's one command. lazymkv cannot enforce either (AM-4).
- **What a misled agent can do to a map** is bounded by part 10: its claims pass the same checks.
- **What a misled agent can do to the machine** is not bounded by lazymkv. It is bounded by how the user set their
  agent program up. This is the cost AM-4 accepted, and the settings page says it in plain words.
- **What leaves the machine:** the menu's pictures and log lines, and the brief, go to whatever model the user's
  agent program uses. The settings page says so before the mode can be switched on.

## 12. The steps

Each step has its own plan and ends with numbers and a stop.

### Step 1: a trial on the Mac

The question: does an agent program that is started by a command, with nothing but a brief and one tool, make maps as
good as the 13, and what does a disc cost in time and tokens? It uses the spike's driver, session tool, replayer and
sandbox as they are. The spike's merges are changed where the mode's rules differ from the spike's: the checker is
blind (AD-7) and a third reading settles a label (8.3). It touches neither the engine nor the mini PC.

- **What is new:** the briefs reworked for an agent that is started by a command and answers in a file; the changed
  merges; a wrapper round the session tool that binds it to one disc's working folder and counts sessions (8.6); and
  a small runner that does what the engine's step will do (start the command for each role, check the answer's form,
  run the merges, confirm only what 8.4 names, apply the guard of 8.5, run the replays).
- **The agent program** is Claude Code, which the owner uses, started without a person by a command line of the kind
  a setting would hold. The explorer runs on the model `sonnet` and the checker and the second reader on `opus`, as
  for the 13 maps, through a command for each role (8.6). It runs in a clean profile: no memory of earlier work, no
  instructions other than the brief, and no tool beyond running the one command and reading and writing files in its
  working folder. The exact command line is the plan's. A second agent program is tried only with the owner's yes
  (AD-13).
- **The answer key stays out of reach (AD-23).** The 13 maps, their sessions and their label pictures are on the same
  Mac. A role's working folder holds only what that role needs; the wrapper refuses any path outside it; the agent
  program's own permission settings deny reads outside it; and the runner checks the agent program's record of what
  each role read and ran, and a role that touched anything outside its folder is void. Whoever reworks the briefs
  does not read the 13 maps, their sessions or their label pictures.
- **One disc first, then a freeze (AD-12, AD-24).** The first run is one of the 13 discs, and the briefs, the merges
  and the runner may be changed on it. Its numbers go to the owner before any other disc is run. Then the briefs, the
  merges and the runner are frozen, the commit is recorded, and all 13 discs are run once in that state. A change
  after the freeze means all 13 are run again. The first disc's result is also reported apart from the other
  twelve, since the briefs were changed on it.
- **The score** is the crawler trial's (the crawler design, 8.2): what `decide --menu` confirms with the trial's map
  against what it confirms with the existing agent-made map, without off-decisions. Wrong, missed and right mean
  what they mean there.
- **The trial passes** when no disc has a wrong confirmation and at least 9 of the 11 discs with something to find
  are right (AD-14). Time and tokens for a disc are reported and have no threshold: whether they are acceptable is
  the owner's judgement at the stop.
- **Caps and faults (AD-25).** Step 1 measures time, so its caps are safety stops only, set wide enough that no disc
  is expected to reach one, and every disc that finishes is scored and timed. A role that fails for a reason outside
  the menu work (the agent program crashes, or its service refuses or limits it) is started again, at most twice,
  and each such start is counted in the report. A role that fails by its answer is not started again.
- **The report gives,** for every disc: sessions and wall time for each role and for the replays; tokens as the agent
  program reports them; choices found, checked and replayed; confirmations lost to the guard of 8.5 and to 8.4's
  weakest-choice rule; every failed role with its reason; every role started again.
- **Discs the briefs have never met:** 18 captured discs with a Java menu have no map. One of them holds 2.1 GB of
  padding and is left out, as in the crawler's trial. Some of the other 17 are run after the 13, for counts, and
  every role they confirm is listed in the private report with its label picture. How many is the owner's call at
  that point, since each costs tokens (AD-15).

The stop: the owner gets the report whatever it says and decides whether the Windows work starts.

### Step 2: the runtime and the containment on Windows

The crawler design's part 9, unchanged in substance, and built on the mini PC only with the owner's yes:

- libbluray with its Java part and the driver, built for Windows.
- A containment equal to the Mac's for the disc's Java: no network, writes to one folder, reads of the disc's kept
  files and the runtime only, no child process, a time cap, a memory cap. This is new platform code.
- One disc's menu first; then the scripts of the 13 maps replayed on the mini PC, whose effects must equal the Mac's.
  Timing is measured on its processor.
- Which Java: the one the user installed for MakeMKV. The lowest version that is safe is decided here.
  Amended 2026-12-27 (the menu runtime's step 3): any 64-bit Java 8 that the user installed, whoever built it, and no
  other version. It need not be the one MakeMKV uses. See part 10 of
  `docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md` and `docs/menu-agent/runtime-step-3-engine.md`.

The stop: when no containment on Windows meets that list, nothing ships on Windows, and the owner is told what
failed.

### Step 3: the job keeps the menu's files

The crawler design's part 10 as it is: in the state `Detected` the job copies `BDMV\JAR`, `BDMV\BDJO`,
`BDMV\CLIPINF`, `BDMV\AUXDATA` and `CERTIFICATE` into a folder of its own beside `nav\`, under a size cap. It is
done only when the mode is on (AD-17).

### Step 4: the menu tool, the builder and the replayer in lazymkv

The spike's session tool, merges and replayer written anew in Rust, as a helper of lazymkv's, with the three briefs.
Their proof is the 13 maps: from the stored answers and sessions the builder must make the same maps, and the
replayer must give the same effects on the mini PC.

### Step 5: the engine's step and the setting

Part 8.3 and part 9 built into the file phase, the setting with its plain-words warning (part 11), and the
documentation with a worked example. The mode stays off by default. The owner accepts it on real discs in the drive
of the mini PC, with their own agent program.

### Steps 6 and 7: the other menus (added 2026-12-27, AM-5)

Steps 1 to 5 serve Blu-ray and 4K discs with a Java menu: 31 of the 40 discs captured for the menu work. The other nine
are 7 Blu-rays without Java and 2 DVDs. Both steps keep what is built: the user's one setting, the three roles and
their briefs as far as they fit, the menu tool, the builder's checks (8.5), the map and the rule. What changes is what
the job keeps and what plays the menu. Each has a design of its own, which the owner approves before anything is built,
and neither starts before the menu runtime is in a release
(`docs/superpowers/specs/2026-12-18-menu-runtime-release-design.md`, part 15).

**Step 6: Blu-ray and 4K menus without Java.** Such a menu is made of the disc's own simple commands and of buttons
whose pictures lie inside the menu's video clips.

- *What is there.* The library that plays the Java menus plays these too, and the driver already has the code that draws
  their buttons and logs a choice's effect. It has not been tried on such a disc. The disc has a disc ID, so a map can
  act. No Java is needed, so a user without Java 8 gets these maps.
- *What is missing.* The job has to keep the menu's clips, readable, while the disc is in the drive. A Java menu's files
  are copied from the disc as they are, and its clips are served blank; here the clips hold the buttons and are
  encrypted.
- *What its design has to answer.* How a job gets only the menu's clips decrypted through MakeMKV, or what a larger copy
  costs in time and space; how large such clips are; whether the containment holds as it is when no Java is started;
  and whether a 4K disc of this kind differs from a Blu-ray in any of it. Which of the 40 discs are 4K without Java is
  read first. Added 2026-12-27: how many of the TV discs' menus show the names of their episodes, with or without Java
  (the spec, 16, later feature 9).
- *The stop:* when a job cannot get the clips without copying the whole disc, the owner decides before anything more is
  built.

**Step 7: DVD menus.** A DVD's menu is another system: its own commands, and highlights drawn over a video picture that
often holds the labels.

- *What is there.* The map format already names `dvd` as a disc's format, and a DVD can flag a track as the director's
  comments, which lazymkv acts on without a menu (the spec, 8.6). So a DVD gains less than a Blu-ray, and most where
  the disc sets no flag.
- *What is missing.* A second driver, on a DVD navigation library, that draws the menu's picture and logs a choice's
  effect as the first one does; the menu's files, readable, in the job; and a disc ID, without which no map can act
  (the spec, 5; none is computed for a DVD today).
- *What its design has to answer.* The library and its licence: the usual one, libdvdnav with libdvdread, is under GPL 2
  (its `COPYING`, read 2026-12-27), so the driver would be a program of its own under that licence, as mkvmerge is; how
  an effect names a DVD's title, since the format speaks of playlists; how a DVD's audio and subtitle numbers are tied
  to the scan's streams; and how a job gets the menu's files, since MakeMKV 2.1.0 copies a DVD only as one image file
  (`docs/phase3/whole-disc-copy.md`).
- *The stop:* the library's licence and the new build job, for the owner's yes, before the driver is written.

Each ends as step 5 did: a map made in a job from a real disc in the drive, equal to a key map made beforehand, and the
owner's look at the result.

## 13. What stays and what is parked

- **The crawler is stopped.** Its design's steps 2 to 4 are replaced by this document's steps 2 to 5; its status
  line says so from this document's commit on.
- **Pull request #42 stays:** the reader, the off-decisions' binding, the rule's notes and `menu off` act on a map
  however it was made.
- **The engine design's lookup stays parked.**
- **The 13 agent-made maps** are the trial's answer key and are not published anywhere.

## 14. Risks

- **A picture that talks to the agent** (part 11). Bounded for the map, not for the machine.
- **A command-started agent may not hold to a brief** as the agents of the 13 maps did, which ran inside a harness
  that checked the form of every answer. Step 1 measures it.
- **Agent programs differ.** A brief proven with one may fail with another, and a weak model may find little. The
  checks turn that into misses.
- **Time.** A disc may take an hour or more on the mini PC even with 8.4. The job waits for it under a cap.
- **Cost to the user.** About half a million tokens a disc was measured when every choice was confirmed; what it is
  with 8.4 is not known.
- **The sandbox on Windows** is unproven, and a safe Java version is not chosen. Nothing ships without it.
- **Thirteen discs are one shelf.** The briefs were written on those discs. Step 1's run on unmapped discs gives
  counts and pictures, not a score.
- **A map is made on one machine.** Pictures differ between systems even where effects agree, so a map is replayed
  where it was made.

## 15. The designer's calls, for the owner to check

Each with what it costs if wrong.

- **AD-1.** The first version covers Java menus only. Cost: Blu-ray discs without Java and DVDs get no map. Amended
  2026-12-27 (AM-5): until steps 6 and 7.
- **AD-2.** The mode is switched on by setting the command; there is no second switch. Cost: a user cannot keep the
  command and pause the mode without clearing it.
- **AD-3.** lazymkv starts the program directly with two placeholders, not through a shell. Cost: a user whose agent
  needs a shell line wraps it in a script of their own.
- **AD-4.** The three roles of the 13 maps stay, each a new process. One command serves all three unless the setting
  names another for a role. Cost: three starts of the agent for a disc; one process doing all three would be cheaper
  and its second reading would not be blind. A command for a role is one more thing a user can set wrongly.
- **AD-5.** The agent answers in a JSON file of a fixed form; anything else is a failed role. Cost: an agent that
  found the right things and wrote them badly gives no map.
- **AD-6.** The agent is given no title and no looked-up name. Cost: none known; the pictures often show the title
  anyway.
- **AD-7.** The checker is never shown the explorer's reading; the builder compares the two. In the spike the
  checker was shown the claimed label, last in its task. Cost: a change to a brief that was proven as it was; step 1
  has to show the blind checker still finds the item and reads it alike.
- **AD-8.** The text recognition guard: no role without lazymkv's own reading of the role word. Cost: a role lost on
  a menu whose lettering the text recognition cannot read. On eight discs it read 26 of 26, though for some of those
  labels the picture was half the frame, so the word was found somewhere in it; how the label's picture is cut for
  the guard is step 1's to settle.
- **AD-9.** Only plain Play and the choices of streams with a role-word label are checked and replayed. Cost: the
  map is no full record of the menu; subtitle choices and plain language choices stay unconfirmed. Nothing reads
  them today.
- **AD-10.** A stream is left without a role when one of its choices cannot be confirmed. Cost: misses of the kind
  the crawler's trial showed once. Dropping such a choice from the map instead would be a change to what a map
  claims.
- **AD-11.** Step 1 comes before the Windows work although the owner chose "in the job". Cost: the Windows proof
  starts later by the trial's length; in return the owner knows a disc's time and token cost before the larger work
  is spent.
- **AD-12.** One disc first, with a stop for the owner. Cost: one more question to the owner.
- **AD-13.** One agent program in step 1, Claude Code, with the models the 13 maps had (`sonnet` explores, `opus`
  checks and reads again). Cost: "any agent program" is shown for one, and for one pair of models; what a weaker
  model finds is not measured.
- **AD-14.** The pass is no wrong confirmation and right on 9 of the 11. Cost: the agents that made the key were
  right on all 11 by definition, so 9 allows two discs lost to a command-started agent, to the guard or to 8.4; a
  stricter or looser number is the owner's to set.
- **AD-15.** The unmapped discs are run for counts and pictures, in a number the owner sets after the 13. Cost: no
  score on discs the briefs have never met.
- **AD-16.** A role that failed by its answer is never started again. Whether the first version starts a role again
  after a fault outside the menu work, as step 1 does (AD-25), is decided from step 1's counts. Cost: without it a
  passing fault of the agent program costs that disc's map.
- **AD-17.** The menu's files are kept only when the mode is on. Cost: a user who switches the mode on later has no
  menu files for earlier jobs.
- **AD-18.** The agent's time is spent in the file phase, after the eject, and the job waits for it. Cost: the job is
  longer by up to the cap.
- **AD-19.** The map records that an agent made it; no rule reads that. Cost: none known.
- **AD-20.** The tool is written anew in Rust and the briefs as new files. Cost: the method is written twice, as the
  crawler design's CM-7 accepted for the crawler.
- **AD-21.** lazymkv does not contain the agent program. Cost: part 11's unbounded case rests on the user's set-up.
- **AD-22.** The public record of the crawler's trial is part 2 of this document. Cost: the trial's own code and its
  private report are not in the repository.
- **AD-23.** In step 1 the answer key is kept out of the agent's reach by four things: a working folder that holds
  only what the role needs, a wrapper that refuses other paths, the agent program's own permission settings, and a
  check of its record of what it read and ran. Nobody who reworks the briefs reads the key. Cost: the last two rest
  on the agent program; a read it did not record would not be caught.
- **AD-24.** The briefs, the merges and the runner are frozen after the first disc, and the 13 are run once in that
  state. Cost: a fault found after the freeze costs a second run of all 13 in time and tokens. The first disc was
  seen while the briefs were changed, so the score is also given without it.
- **AD-25.** Step 1's caps are safety stops, and a role that failed for a reason outside the menu work is started
  again at most twice and counted. Cost: a role that runs away spends tokens up to the stop; the starts hide how
  often the agent program fails from anyone who reads only the score.
- **AD-26.** A label's two readings may be of the same frame. The crawler design asked for two different pictures.
  Cost: two runs of an agent can share a misreading of one frame. For the role word the text recognition guard is
  then the one check of another kind; for the rest of the label there is none.
- **AD-27** (2026-12-27). Menus without Java come before DVD menus, and both after the menu runtime is in a release.
  Cost: a DVD's owner waits longest. Step 6 needs no second driver, and its discs have no commentary flag to fall back
  on.

## 16. Left to the builder, and left for later

Left to the builder of step 1: the briefs' wording; the answer's exact form; the exact command line for each role and
the clean profile's settings; how the command line's placeholders are written; how tokens and the record of a role's
reads are taken from the agent program's output; the safety stops' values; which disc is first; the report's layout.

Left for later, each its own design:

- A tool server for agents that cannot run a command, on the same menu tool.
- A containment for the agent program itself.
- A map handed in from another machine, for a user whose ripping machine cannot run the menu.
- A model built into lazymkv.
- Asking the person in review for an "off" decision, so that such a choice can give a role in a job.
- Blu-ray menus without Java, and DVDs. Amended 2026-12-27 (AM-5): planned now, as steps 6 and 7 of part 12.
- Roles other than commentary and audio description, and subtitles, when the owner rules on them.
- Sharing a map between users.
