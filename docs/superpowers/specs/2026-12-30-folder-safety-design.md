# lazymkv's own folders: refuse what ordinary programs can change

Date: 2026-12-30.
Status: approved by the owner on 2026-12-30, with all four recommended answers. A fresh reviewer had checked it against the code. The designer's own calls are FS-1 to FS-7. The plan is `docs/superpowers/plans/2026-12-30-folder-safety.md`.

**This document is published in the same pull request as the fix.**

"The folders" are the engine's data folder (`C:\ProgramData\lazymkv`, or the one `--data` names) and the app's `C:\ProgramData\lazymkv-app`. An "ordinary program" is one without administrator rights.

## 1. Purpose

The engine and the app run with administrator rights and trust what is in the folders, so no ordinary program may be able to change it. At each start `protect_folder` (`crates/platform/src/win/folder.rs`) checks who **owns** the folder and all that is in it. Then it sets a safe access list, which replaces only inherited rights. It does not check who may **write**. This design adds that.

## 2. The rule

For the folder and everything below it, at any depth, after the checks of today (no link, owned by Administrators or SYSTEM):

> No account but Administrators and SYSTEM may have a right beyond reading and running.

- **Rights.** Others may have `READ_EXECUTE` (`crates/platform/src/lib.rs`) and Windows' general rights to read and to run. Every other right counts as changing.
- **All entries of the list count:** inherited ones, the file's own ones, and those that only say what new files get.
- **All other accounts count,** also stand-ins such as CREATOR OWNER. When several have too much, the first in the list is named.
- **A plain entry that forbids** is passed over. Every type but plain allowing and plain forbidding is refused, since it can't be judged. **No list at all** lets everybody do everything, and is refused.

**FS-1. The list is read, not tried out.** `descriptor_writable` with `filtered_token` asks what the user's ordinary programs may do. It answers for one user only, and not for what new files get. The rule covers both, and misses nothing that `descriptor_writable` would find here. So `hold_folder`, which `setup undo` uses, takes the rule and its sentence too, and `folder_changeable` goes away. `descriptor_writable` stays for tools, programs and Task Scheduler.

**FS-2. The order.** A folder is judged before what is in it is listed, as the walk does today. Once it has passed, no ordinary program can newly open anything in it for a change. Each entry is opened once, without following a link, and that one open file says whether it is a link, who owns it and what its list is, so that what was judged is what is there. (Amended while it was built: the design first had two reads by the path, and one of them would have followed a link.) The reasons keep their order: a link, then the owner, then the list.

## 3. When it is checked

| When | What happens |
|---|---|
| The folder is not there | It is made with the safe list, as today, and then checked like any other |
| It is there, at the first start or a later one | The same check, before anything is changed |
| The watcher gave up and wants to leave its reason | The same check. A refused folder gets no file, as today |
| `setup check` (install, update) | The same rule, through `look_at_data_folder`. Setup has changed nothing by then, so after a refused update the old version runs on. It leaves the app's folder to the app, as today |
| `setup undo` | The same rule, through `hold_folder` and the look after it. A refused folder stays whole and is named |

**FS-3. Refuse, never repair.** A safe list closes a folder for the future. It does not show whether something in it was changed before, and nothing can. So there is no repair, also not at the first start. This changes one thing: today lazymkv takes over a folder that an administrator made by hand, also one for `--data`. It will refuse it if others may write there, which is so for every folder made by hand in `C:\ProgramData`.

## 4. What the user reads

`win/folder.rs` gives the reason in the form of today's sentences, with accounts by number:

> C:\ProgramData\lazymkv\settings.json can be changed by S-1-5-32-545, which is neither Administrators nor SYSTEM; the engine will not use the data folder C:\ProgramData\lazymkv (design part 3.5)

For the folder itself it ends "the engine will not use it", and for the app's folder it says "the app". The two other cases begin "... has no access list, so every program can change it" and "... has an access list that can't be judged".

What to do stands behind it in two places, for every reason to refuse the data folder, since the engine starts with none of them:

- **Setup:** "lazymkv can't use its data folder. *Reason*. Stop lazymkv if it runs, rename the folder C:\ProgramData\lazymkv, then run Setup again. lazymkv makes a new folder, without your settings and your list of discs."
- **The app's page, after a start that failed:** "*Reason*. Rename the folder C:\ProgramData\lazymkv, then start lazymkv again. It makes a new folder, without your settings and your list of discs."

When the app's own folder is refused, the app says so and goes on without a log, as today.

**FS-4. The app has to learn the reason.** Today an engine that refuses its data folder says why only on its error output, which nobody sees when a task started it. It can't leave `start-refused.json` in a folder it does not trust. So the app looks for itself: a new function in `win/client.rs`, `why_no_engine`, first calls `look_at_data_folder`. A refusal is the reason, with the time of the look and the app's own version, and the file is not read. Otherwise it gives what `last_refusal` gives. The app asks once after a failed start or a lost engine. When it opens and finds no engine, the reason comes after "Start". `lazymkvctl` stays as it is: its Setup commands ask every half second, and `lazymkvctl setup check` gives the reason to whoever wants it.

To keep the contents of a folder made by hand, an administrator renames it, starts lazymkv once, stops it and **copies** the files in. A copy gets the new folder's rights, a moved file keeps its old ones. The notes say so, and to do it only with files one knows.

## 5. Installations that exist keep working

The list that lazymkv sets does not change, and everything the engine and its tools write in the folders inherits it. No code gives a file there rights of its own.

| Which | How it is shown before the merge |
|---|---|
| Folders that lazymkv made, and the test kit's | The test kit makes its folder with `protect_data_folder`. It looks at the data folder by the new rule after each test with the real Windows start (`Harness::new_native`), once the engine has stopped. So whole jobs are covered, with a stand-in for MakeMKV. The tests of a restart stay |
| The app's folder | A test writes the files of `APP_FILES` in it and starts again |
| The owner's mini PC, with files of the real tools | The engine made its folder and set the list at each start. A small PowerShell script that changes nothing reads owner and list of every entry in both folders (`Get-Acl`) and applies the rule. It prints how many there are and how many would be refused, without names. **It needs the owner's word (question 3).** If it finds one, nothing is merged until the owner has seen it |
| A backup put back by hand | A test unpacks one with Windows' own `tar` into a protected folder, and the look passes. The whole way back stays untried, as today |
| Administrator protection (pull request 163) | By that plan, files made by a raised program belong to Administrators and the user may only read. Its trial on the spare PC shows it |

One difference: a file that an administrator **moved** into the folder keeps the rights it inherited elsewhere until the next start, which puts them right silently today. It will be refused by name.

## 6. Cost at each start

The walk is there today, and opens each entry twice, to look at it and for its owner. Now one open gives both and the list too (FS-5). A test on Windows makes 5,000 small files and prints how long the look takes, and the notes compare it with the old code. It is no limit in CI, since runners differ. If it is more than a quarter slower, the owner is told before the merge.

## 7. Tests

**On every system.** The rule is a plain function (FS-6), so each line of part 2 gets its test there: every right alone, the user, another user and a group.

**In Windows CI:**

- An ordinary folder passes: just made, after a restart, and with files and folders in it.
- A folder that others can change is refused, and so is one with such a file or folder in it, also several levels down. The sentence is compared whole, and every owner and list stays as it was.
- Starting, looking and holding give the same answer, for the engine's folder and the app's.
- The app's new function gives the look's reason for a refused folder, and the file's for a good one.

Three tests of today expect that a changeable folder passes, and change with the rule: `an_existing_folder_owned_by_administrators_gets_the_list_again`, `the_look_makes_and_changes_nothing` and `a_folder_that_ordinary_rights_can_change_is_not_held`. Five others only begin with an open folder. They get a safe one, so that they still test what their names say. Two tests in `ctl/src/setup` get Setup's new sentence.

**Limits.** The check sees the rights of this moment, not those of earlier: a folder that an older version took over passes. With `--data`, which only developers use, the folders above are not checked.

## 8. Size, files and order

One pull request: about 150 lines of code, 250 of tests and 60 of documents.

| File | What |
|---|---|
| `crates/platform/src/security.rs` | The rule, right **after** `owner_allowed` |
| `crates/platform/src/win/token.rs`, `win/mod.rs` | The reader of a list, which only tests have today. It gives errors instead of a panic, and tells "no list" from an empty one |
| `crates/platform/src/win/folder.rs`, `win/host.rs` | Owner and list in one read, the refusals, `hold_folder`; `folder_changeable` goes |
| `crates/platform/src/win/client.rs`, `crates/ui/src/release.rs`, `crates/ctl/src/setup/check.rs` | FS-4 and the call to it; what to do in Setup's sentence |
| `crates/engine/src/testkit.rs`, `backup.rs` | The look after each native test, and the test of a backup |
| `docs/phase5/small-protections.md`, `docs/phase5/app-engine.md`, part 3.5 of the phase 2 design, `docs/phase2/engine.md:2276`, TS-E14 in `docs/phase5/tasks-and-setup.md`, this file | The notes and the changed rule |

| Overlap | What it means |
|---|---|
| Pull request 157 | One line in `ui/src/release.rs`. Its page shows the reason of FS-4 as it is |
| Pull request 163 | `security.rs`, `win/token.rs`, `win/mod.rs`, `win/host.rs` and `setup/check.rs`, in other places of each |
| The installer's part 5 | `security.rs:75-83`, just above the new rule. It does not change `check.rs` or `undo.rs` |

**FS-7. It waits for none of them.** It is the smallest, and it has to be in before the pre-release for the tester. Whichever is merged later takes main in.

The order is that of the table of files. All of it is written and reviewed on the PC first. Then come the draft pull request with Windows CI, the listing on the mini PC, and the merge.

## 9. Questions for the owner

1. **Shall lazymkv also refuse a folder that an administrator made by hand, if others may write there?** Recommended: yes. It can't know what was changed in it before. Such a person renames the folder once.
2. **Shall the app say why, and what to do (FS-4)?** Recommended: yes. Otherwise the tester only sees that lazymkv does not run.
3. **May the listing that changes nothing run on the mini PC before the merge?** Recommended: yes. It is the only proof with a folder that has been in use for months.
4. **Is an ordinary draft pull request fine, with this design in it?** Recommended: yes. Windows CI needs one, there is no release yet that anybody could be running, and `docs/phase2/engine.md` names this limit in public already. Its title and text say what is protected and no more.
