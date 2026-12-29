//! lazymkv-app-model: what the desktop app decides and says, with no GPUI and no Windows call, so that every system
//! compiles and tests it: how the app starts, what it does on each event, its connection to the engine, its log, its
//! colors, its size, the buttons of its window, its pages, its words and what it keeps for its next run (design parts
//! 5, 6, 7).

pub mod checks;
pub mod colors;
pub mod incoming;
pub mod kept;
pub mod link;
pub mod log;
pub mod pages;
pub mod picture;
pub mod pipe;
pub mod scale;
pub mod shell;
pub mod start;
pub mod steps;
pub mod times;
pub mod window_buttons;
pub mod words;
