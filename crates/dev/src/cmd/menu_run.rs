//! `lazymkv-dev menu tree JOB --out DIR` (agent mode step 4, pull request 2; ST-4): makes the playable disc tree of
//! a job's kept files with `lazymkv_tools::menu_run::tree::make_tree`. It prints `tree copied=N stand_ins=K` and
//! `TREE ok` (exit 0), or `TREE failed: REASON` (exit 1); an argument fault is a usage error (exit 2). The reason is
//! one fixed sentence; nothing from the job's files is printed.

use super::menu::{NAME, USAGE};
use crate::evidence::Ctx;
use crate::{usage_error, Args};
use lazymkv_tools::menu_run::tree::make_tree;
use std::io::Write;

/// argparse's usage line of the verb, under the command's name (ST-4).
pub(super) const TREE_USAGE: &str = "menu tree [-h] JOB --out DIR";

/// What `tree -h` prints after the usage line (ST-4).
pub(super) const TREE_HELP: &str = "
Makes the playable disc tree DIR from a rip job's folder JOB: the files under JOB/nav and JOB/menu-files are copied to
the same paths in DIR, and every clip that JOB/files.json lists under BDMV/STREAM gets an empty sparse file of its
listed size, so the tree takes no space for the streams. DIR is made whole or not at all. Prints
`tree copied=N stand_ins=K` and `TREE ok`, or `TREE failed: REASON`; no file name of the job is printed.

positional arguments:
  JOB         the job folder (files.json, nav and menu-files)

optional arguments:
  -h, --help  show this help message and exit
  --out DIR   the tree to make, which must not exist, in a folder that does; DIR with `.lazymkv-new` appended must
              not exist either

exit status: 0 when the tree is made; 1 when it is refused (`TREE failed: REASON`); 2 for an argument error.
";

/// `menu tree JOB --out DIR`: see the module's comment. `rest` is what follows the word `tree`.
pub(super) fn run_tree(ctx: &Ctx, rest: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut parsed = Args::new(rest, &["--out"]);
    let dir = match parsed.flag("--out") {
        Ok(dir) => dir,
        Err(message) => return usage_error(err, "menu tree", TREE_USAGE, &message),
    };
    let words = match parsed.positionals() {
        Ok(words) => words,
        Err(message) => return usage_error(err, NAME, USAGE, &message),
    };
    let mut missing = Vec::new();
    if words.is_empty() {
        missing.push("JOB");
    }
    if dir.is_none() {
        missing.push("--out");
    }
    if !missing.is_empty() {
        let message = format!("the following arguments are required: {}", missing.join(", "));
        return usage_error(err, "menu tree", TREE_USAGE, &message);
    }
    if words.len() > 1 {
        return usage_error(err, NAME, USAGE, &format!("unrecognized arguments: {}", words[1..].join(" ")));
    }
    let job = ctx.abs(&words[0]);
    let tree = ctx.abs(&dir.unwrap_or_default());
    match make_tree(&job, &tree) {
        Ok(report) => {
            let _ = writeln!(out, "tree copied={} stand_ins={}", report.copied, report.stand_ins);
            let _ = writeln!(out, "TREE ok");
            0
        }
        Err(reason) => {
            let _ = writeln!(out, "TREE failed: {reason}");
            1
        }
    }
}
