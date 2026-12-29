# What the desktop app says

This page has every text of the app, so that you can read them all once. The first column is the text, letter for
letter. The second one says where or when it shows.

A word in braces, such as `{title}`, stands for something that changes. The titles in the examples are made up. The
sign draws its three lines in capital letters.

Two kinds of text are not here. What lazymkv says about a disc that waits or failed is written by the engine, the
program that does the work. What it says about a failed check is the same in every part of lazymkv.

## The status page

### The sign, small line at the top

| Text | When |
|---|---|
| Next show | no disc is in the drive |
| Now showing | a disc is read or copied |
| All copied | a disc is copied and can come out |
| No show | a disc was not copied |
| Intermission | something waits |
| Seen before | the disc was copied before |
| Stopped | you stopped the copy |
| Before the first show | the set-up is not finished |
| Closed | lazymkv does not run, or the app can't reach it |
| One moment | the app waits for lazymkv |

### The sign, title

Most of the time the title of the movie or show stands here. While a disc is read, the disc's own name stands here.
These stand in its place:

| Text | When |
|---|---|
| Put a disc in | no disc is in the drive |
| Take the disc out | the disc is copied |
| Finish the set-up first | the set-up is not finished |
| lazymkv is not running | the engine is not there |
| lazymkv did not start | you asked for a start, and nothing came |
| lazymkv is starting | it was asked to start |
| lazymkv can't be reached | it is there, and does not let the app in |
| lazymkv is being updated | a new version is being installed |
| lazymkv was updated | the app and the engine are not of one version |
| lazymkv | the app has just opened and looks for the engine |
| Your disc | lazymkv is not sure of the title, and the disc has no name or is no longer in the drive |
| This disc | the same, for a disc that lazymkv does not copy |

### The sign, line below the title

| Text | When |
|---|---|
| lazymkv does the rest | no disc is in the drive; also after an update, once you asked for the restart and a disc is still in work |
| Reading the disc | the disc is read |
| Copying from the disc | the disc is copied |
| You can put the next one in | the disc is copied, and the work on the copy goes on |
| The drive did not let it go | the disc is copied, and the drive did not open |
| Take it out by hand | the disc was not copied, and the drive did not open |
| Waiting for {what} | a disc waits; the next table has the words for `{what}` |
| Put the disc in again | the disc was taken out before its copy was done |
| You already have this one. The disc comes out. | the disc was copied before, and is in your library |
| This one was copied before. The disc comes out. | the disc was copied before, and is not in your library yet: its copy waits, is worked on, or could not be put there |
| Could not be copied | the copy of the disc failed |
| You stopped this copy | you stopped it |
| lazymkv does not copy this disc | the disc can't be read, or is no movie or show |
| Nothing happens with this disc right now | the disc is in the drive, and lazymkv does nothing with it |
| No disc starts before that | the set-up is not finished |
| A disc you put in now is not copied | lazymkv is not running, or did not start |
| This takes up to half a minute | lazymkv is starting |
| Checking what your discs are doing | the app has just opened |
| Another Windows user may be running it | lazymkv can't be reached |
| This takes about a minute | lazymkv is being updated |
| Start it again to finish | lazymkv was updated |
| Restart the PC to finish the update. | the same, when nothing else helps |

What a disc waits for:

| Text | Example |
|---|---|
| free space | Waiting for free space |
| the network folder | Waiting for the network folder |
| MakeMKV | Waiting for MakeMKV (it needs a new key or a new version) |
| the internet | Waiting for the internet |
| its name | Waiting for its name (the movie databases do not answer) |
| a missing program | Waiting for a missing program |
| your answers | Waiting for your answers |
| a setting | Waiting for a setting |

### Beside the sign

The large letters:

| Text | When |
|---|---|
| {percent}% | a disc is copied; for example 62% |
| {minutes} min | a disc is read; for example 12 min |
| Ready | no disc is in the drive |
| Out | the disc can come out, or was copied before and is not in your library yet |
| Waits | something waits |
| Done | the disc was copied before, and is in your library |
| Stopped | the disc was not copied |
| Set-up | the set-up is not finished |
| Off | lazymkv does not run, or can't be reached |
| Soon | the app waits for lazymkv |

The rows below them:

| Text | What stands beside it |
|---|---|
| Disc out | the time at which the disc comes out |
| In your library | the time at which the movie or show is in your library |
| no estimate yet | in the place of these times, while nobody knows them |
| Drive | one of the next two |
| Empty | |
| Disc | |
| Free space | the free space of the fullest folder |
| Started | when the reading of the disc began |
| Since | since when a disc waits |
| Stopped | when lazymkv stopped |

Sizes:

| Text | Example |
|---|---|
| {size} GB | 850 GB |
| {size} TB | 3.1 TB |
| less than 1 GB | |

### Below the row of lights

| Text | When |
|---|---|
| The copy has just started. | nothing is known of the copy yet |
| {percent}% copied. You can take the disc out {when}. | 62% copied. You can take the disc out in about 20 minutes. |
| in about {minutes} minutes | for `{when}` in the line above |
| in a few minutes | the same, when less than five minutes are left, or the time is just past |
| {percent}% copied. There is no estimate yet for the disc. | nobody knows yet how long it takes |
| The drive has trouble with this disc. lazymkv keeps trying. | the drive reads badly |

### Card: This disc

| Text | Where |
|---|---|
| This disc | the heading; while the sign shows something else, the title stands here |
| Read the disc | first step |
| Copy the movie | second step |
| Copy the episodes | second step of a show |
| Check the copy | third step |
| Put it in your library | fourth step |
| Put them in your library | fourth step of a show |
| Done | beside a step that is over |
| Now | beside the step that runs |
| Next | beside the one after it |
| Later | beside the others |
| About {time} | beside the last step, when the time is known; for example About 9:05 PM |
| Also in work: {title} | below the steps, for each other disc; for example Also in work: Seven Quiet Kettles |
| Next: {title} | below that, for a disc in another drive that waits for its turn; for example Next: QUIET_KETTLES |

### Card: Last check

This card stands first while no disc is in work.

| Text | Where |
|---|---|
| Last check, {time} | the heading; for example Last check, 6:00 PM |
| Last check | the heading, while there was no check |
| No check yet | in the card, while there was no check |
| MakeMKV | a line |
| Folders | a line |
| Movie names | a line |
| Messages | a line |
| Parts of lazymkv | a line that shows only when something is wrong with it |
| OK | beside a line |
| Problem | beside a line |
| Not checked yet | beside a line |
| Not needed | beside a line |

### Card: Waiting for you

| Text | When |
|---|---|
| Waiting for you | the heading |
| Nothing. If lazymkv is not sure about a disc, it asks you here. | nothing waits |
| Other discs go on while this one waits. | below a disc with a question |
| Put the disc in again. lazymkv goes on with it. | the disc was taken out before its copy was done |
| Put the disc in again. | after the reason why a copy failed or was stopped, when the disc is out |
| lazymkv tries this one again when the work before it is done. | after the reason why a copy failed, in place of the button: you chose "Try again", and the work on another disc comes first |
| Put the disc in again. lazymkv then copies it once more. | you chose "Copy it again" |
| A setting | the title, when a setting is wrong; the reason stands below it |
| Folder for movies | the title, when the check found a problem with this folder |
| Folder for TV shows | the same |
| Folder for work in progress | the same |

Any other problem that the check found has the name of its line as the title, or "Drive".

Two discs of one show would have the same title here. Then each is called by its season and episodes too, for example
"Marmalade Station, season 1, episodes 1 to 4". A question about such a disc calls it the same.

### Card: Done today

| Text | When |
|---|---|
| Done today | the heading |
| Nothing yet. What lazymkv puts in your library shows here. | nothing was added yet |
| {what}, added at {time} | Season 1, episodes 1 to 3, added at 6:31 PM |
| {what}, added on {date} | Movie, added on 12/24/2026 |
| Movie | for `{what}` in the lines above |
| TV show | the same for a show, when its episodes are not known |

### Card: Set-up

| Text | Where |
|---|---|
| Set-up | the heading; this card stands first until the set-up is finished |
| The set-up comes with the next version of this app. | the text |

### Cards when the app is not connected

| Text | Where |
|---|---|
| Start it again | a heading, when lazymkv is not running or did not start |
| Your library is safe. Nothing in it was changed. | its text |
| Windows no longer starts it by itself. | below it, when that is so |
| It gave this reason: {reason} | below it, when lazymkv said why |
| The disc in the drive | a heading, when a disc was being copied |
| {title} was being copied. Leave the disc in. lazymkv goes on with it after it starts. | its text |
| If it stops again | a heading |
| Restart the PC. If that does not help, choose Help at the top. It shows what went wrong. | its text |
| Try again | the heading, when lazymkv can't be reached |
| Perhaps another Windows user on this PC is running it. | its text |
| Finish the update | the heading, after an update |
| lazymkv was updated. Start it again to finish. | its text |
| It restarts by itself when the disc in work is done. | its text, once you asked for the restart |
| Restart the PC to finish the update. | its text, when nothing else helps |

### Buttons

| Text | What it does |
|---|---|
| Answer | opens the questions |
| Try again | goes on with a disc that waits or failed, or looks for lazymkv again |
| Delete this copy | deletes what was copied of a disc that failed |
| Stop this copy | stops the copy that runs |
| Copy it again | copies a disc once more |
| Check again | makes the check again |
| Start lazymkv | starts it |
| Repair | makes Windows start lazymkv by itself again, and starts it |
| Start again | starts it, after a start that failed |
| Restart lazymkv | after an update |
| Restart when lazymkv is idle | the same, while a disc is in work |
| Stopping… | you answered Yes after "Stop this copy" |
| Checking… | "Check again" was pressed |
| One moment… | any other button waits for its answer, "Try again" and "Restart lazymkv" among them. "Start lazymkv", "Repair" and "Start again" never show it: the page says at once that lazymkv is starting |

### Questions after a press on a button

lazymkv asks before it stops a copy and before it deletes one. You answer with Yes or No.

| Text | When |
|---|---|
| Stop copying {title}? You can start it again later. | "Stop this copy" was pressed; for example Stop copying The Paper Lighthouse? You can start it again later. |
| Delete the copy of {title}? | "Delete this copy" was pressed; for example Delete the copy of The Paper Lighthouse? The next lines follow in the same question. |
| This frees {size}. | the size is known; for example This frees 48 GB. |
| To have the movie, you need to put the disc in again and copy it once more. | for a movie that is not in your library |
| To have the episodes, you need to put the disc in again and copy it once more. | the same, for a show |
| The movie in your library stays. | in their place, for a movie that is in your library already; for example when you copied its disc a second time |
| The episodes in your library stay. | the same, for a show |
| {count} older files that lazymkv moved aside stay for now. | you had lazymkv replace files in your library, and it still keeps the old ones; for example 2 older files that lazymkv moved aside stay for now. |
| 1 older file that lazymkv moved aside stays for now. | the same, for one file |
| your disc | for `{title}` in these questions, when lazymkv has no sure title for the disc; for example Stop copying your disc? |

A whole question reads: Delete the copy of The Paper Lighthouse? This frees 48 GB. To have the movie, you need to put
the disc in again and copy it once more.

When a button could not do its work:

| Text | When |
|---|---|
| lazymkv could not do that. | something has changed since you looked, or something went wrong; the reason stands below it |
| lazymkv could not open the questions. | "Answer" was pressed, and the window with the questions did not open |

### For a screen reader only

A screen reader says the first of these by itself, once each time: when the sign has a new title or line, when a disc or
a question comes to wait for you, and when a check that you asked for has ended. It never says the percentage by itself.

| Text | Example |
|---|---|
| {title}: {state} | The Paper Lighthouse: Copying from the disc; Seven Quiet Kettles: Waiting for you; Last check: OK; Last check: Problem |
| Copied | the name of the row of bulbs; its value is, for example, 62% |
| {step}, {state} | Copy the movie, Now |
| {button}, {title} | Try again, Seven Quiet Kettles |

## The window

| Text | Where |
|---|---|
| lazymkv | the name of the window and of the icon |
| Status | the button of the status page |
| Help | the button of the Help page |
| Help comes with a later version. | the Help page |
| Running | in the bar at the top |
| Not running | the same |
| Starting | the same |
| Not connected | the same |
| Current page | read aloud for the page that is open |
| Minimize | read aloud for the window's own button |
| Maximize | the same |
| Restore | the same |
| Close | the same |

## The icon beside the clock

| Text | Where |
|---|---|
| Open lazymkv | its menu |
| Close this icon (discs still work) | its menu |
| Discs still work. Windows messages stop until you open lazymkv again or sign in again. Close the icon? | a question before the icon goes |
| lazymkv keeps working. You find it beside the clock. | a message, when you close the window for the first time |

## When the app can't start or can't do something

| Text | When |
|---|---|
| lazymkv needs a Windows account that is an administrator. This one is not. | the account is not an administrator |
| lazymkv could not start with the rights it needs. Start it again and choose Yes when Windows asks. | the question of Windows was answered with No |
| lazymkv can't open its window. The icon still works. Restarting the PC often helps. | Windows does not give the app a window |
| lazymkv could not start. Restarting the PC often helps. | any other reason, which stands below it |
| lazymkv can't keep its log, which helps to find faults. Everything else works. | the log can't be written; the reason stands below it |
| Windows does not say where the log's folder belongs. | one of these reasons |
| Another program uses lazymkv's name. Restart the PC and start lazymkv again. | another program is in the way |
| lazymkv could not open your browser. This is the address: | a link was pressed; the address stands below it |
| lazymkv could not set itself up to start with Windows. | during the installation |
| lazymkv could not turn off its start with Windows. | when lazymkv is removed |
| The lazymkv app runs on Windows only. | it was built for another system |

## Only in the trial program

These are never in a release.

| Text | Where |
|---|---|
| Trial | the heading of its card |
| Синий чайник на Луне・月の青いやかん | a made-up title, to try letters of other languages |
| Send a test message | a button |
| Next icon | a button |
| Next state | a button |
| Open a web page | a button |
| Change every second | a button |
| End this app | a button |
| This is a test message. | the test message |
| https://github.com/krcm0209/lazymkv | the web page it opens |
