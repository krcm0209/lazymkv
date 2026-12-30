/// The one version of the engine, lazymkvctl and the app. Def: the desktop app's engine part, task 1. Use: the
/// desktop app's engine part, tasks 1, 2, 4 and 5.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod audio;
pub mod check_text;
pub mod codec;
pub mod data_folder;
pub mod decision;
pub mod disc;
pub mod fingerprint;
pub mod folders;
pub mod ipc;
pub mod job;
pub mod keep;
pub mod lang;
pub mod lookup;
pub mod menu;
pub mod naming;
pub mod new_version;
pub mod pace;
pub mod plan;
pub mod profile;
pub mod progress;
pub mod record;
pub mod recording;
pub mod robot;
pub mod reconcile;
pub mod refusal;
pub mod remembered;
pub mod report;
pub mod review;
pub mod review_cuts;
pub mod review_doc;
pub mod review_facts;
pub mod review_flow;
pub mod review_stamp;
pub mod review_tv;
pub mod score;
pub mod settings;
pub mod snapshot;
pub mod subtitle;
pub mod toolver;
pub mod tracks;
pub mod unread;
pub mod ustar;
pub mod verify;
#[cfg(any(test, feature = "testsupport"))]
pub mod testsupport;
