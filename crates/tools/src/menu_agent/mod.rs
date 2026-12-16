//! This module starts a user's own agent program for agent mode (design step 5): the agent's command line with its
//! two placeholders (`command.rs`), one role, from its bind to its accepted answer (`role.rs`), the reader's work
//! folder (`reader.rs`), the guard's frames read by the worker (`guard.rs`), and one disc's run, the roles and the
//! map builder's stages in their order (`run.rs`), and the runner's one job, from its plan file to its end record
//! (`job.rs`). The role's process itself is started by `menu_run::launch::launch_recorded`. No error text holds a
//! path, a label or anything an agent printed.

pub mod command;
pub mod guard;
pub mod job;
pub mod reader;
pub mod role;
pub mod run;

/// The most bytes of each of a role's two output streams that are written to its files: 64 MiB. What comes after is
/// read and dropped, and the record says so (SA-7).
pub const ROLE_OUTPUT_MAX: u64 = 64 * 1024 * 1024;
