//! This module starts a user's own agent program for agent mode (design step 5): the agent's command line with its
//! two placeholders (`command.rs`) and one role, from its bind to its accepted answer (`role.rs`). The role's
//! process itself is started by `menu_run::launch::launch_recorded`. No error text holds a path, a label or anything
//! an agent printed.

pub mod command;
pub mod guard;
pub mod reader;
pub mod role;

/// The most bytes of each of a role's two output streams that are written to its files: 64 MiB. What comes after is
/// read and dropped, and the record says so (SA-7).
pub const ROLE_OUTPUT_MAX: u64 = 64 * 1024 * 1024;
