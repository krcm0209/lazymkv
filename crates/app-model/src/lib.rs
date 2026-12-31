//! lazymkv-app-model: what the desktop app decides and says, with no GPUI and no Windows call, so that every system
//! compiles and tests it: how the app starts, what it does on each event, its connection to the engine and what follows
//! from it, its log, its colors, its size, the buttons of its window, its pages, all that the status page shows and
//! what its buttons do, what the icon beside the clock says, which messages Windows shows, its words, how the status
//! page uses its room, which part of it has the focus and what the app keeps for its next run (design parts 5, 6, 7, 8,
//! 10).

pub mod asks;
pub mod checks;
pub mod colors;
pub mod focus;
pub mod icon;
pub mod incoming;
pub mod kept;
pub mod layout;
pub mod link;
pub mod log;
pub mod messages;
pub mod pages;
pub mod picture;
pub mod pipe;
#[cfg(any(test, feature = "samples"))]
pub mod samples;
pub mod scale;
pub mod session;
pub mod shell;
pub mod start;
pub mod status;
pub mod steps;
pub mod times;
pub mod window_buttons;
pub mod words;
