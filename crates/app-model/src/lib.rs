//! lazymkv-app-model: what the desktop app decides and says, with no GPUI and no Windows call, so that every system
//! compiles and tests it: how the app starts, what it does on each event, its connection to the engine and what follows
//! from it, its log, its colors, its size, the buttons of its window, its pages, all that the status page shows and
//! what its buttons do, the page on which the questions about a disc are answered, what the icon beside the clock says,
//! which messages Windows shows, its words, which lines are read from the right, how the status page uses its room,
//! which part of it has the focus and what the app keeps for its next run (design parts 5, 6, 7, 8, 10; the review page
//! has a design of its own).

pub mod asks;
pub mod checks;
pub mod colors;
pub mod direction;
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
pub mod review;
#[cfg(any(test, feature = "samples"))]
pub mod samples;
pub mod scale;
pub mod session;
pub mod shell;
pub mod start;
mod starts;
pub mod status;
pub mod steps;
pub mod times;
pub mod window_buttons;
pub mod words;
