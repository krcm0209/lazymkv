//! The pages of the window.

/// A page of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Status,
    Help,
}

impl Page {
    /// Every page, in the order it is offered.
    pub const ALL: [Page; 2] = [Page::Status, Page::Help];

    /// The page's title.
    pub fn title(self) -> &'static str {
        match self {
            Page::Status => "Status",
            Page::Help => "Help",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_page_comes_before_help() {
        assert_eq!(Page::ALL.map(Page::title), ["Status", "Help"]);
    }
}
