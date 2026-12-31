//! The pages of the window.

use crate::words;

/// A page of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// What lazymkv is doing.
    Status,
    /// The questions about one disc. The bar has no button for it, so it is not in [`Page::ALL`].
    Review,
    /// Help.
    Help,
}

impl Page {
    /// Every page that the bar has a button for, in the order it is offered.
    pub const ALL: [Page; 2] = [Page::Status, Page::Help];

    /// The page's title. The page about a disc has that of its button in the bar.
    pub fn title(self) -> &'static str {
        match self {
            Page::Status | Page::Review => words::PAGE_STATUS,
            Page::Help => words::PAGE_HELP,
        }
    }

    /// The page whose button in the bar is lit while this one is shown.
    pub fn in_bar(self) -> Page {
        match self {
            Page::Status | Page::Review => Page::Status,
            Page::Help => Page::Help,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_page_comes_before_help() {
        assert_eq!(Page::ALL.map(Page::title), [words::PAGE_STATUS, words::PAGE_HELP]);
        assert_eq!((words::PAGE_STATUS, words::PAGE_HELP), ("Status", "Help"));
    }

    /// The bar shows where the user is with one of its own buttons.
    #[test]
    fn the_page_about_a_disc_belongs_to_the_status() {
        assert!(!Page::ALL.contains(&Page::Review));
        assert_eq!(Page::Review.in_bar(), Page::Status);
        for page in Page::ALL {
            assert_eq!(page.in_bar(), page);
        }
    }
}
