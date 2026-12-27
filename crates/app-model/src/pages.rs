//! The pages of the window.

use crate::words;

/// A page of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// What lazymkv is doing.
    Status,
    /// Help.
    Help,
}

impl Page {
    /// Every page, in the order it is offered.
    pub const ALL: [Page; 2] = [Page::Status, Page::Help];

    /// The page's title.
    pub fn title(self) -> &'static str {
        match self {
            Page::Status => words::PAGE_STATUS,
            Page::Help => words::PAGE_HELP,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words;

    #[test]
    fn the_status_page_comes_before_help() {
        assert_eq!(Page::ALL.map(Page::title), [words::PAGE_STATUS, words::PAGE_HELP]);
        assert_eq!((words::PAGE_STATUS, words::PAGE_HELP), ("Status", "Help"));
    }
}
