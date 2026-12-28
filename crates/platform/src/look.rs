//! What the desktop app reads of Windows' look (its design, part 5.2): the colors of a contrast theme and the size of
//! text. `win::look` makes the Windows calls; what needs none is here, compiled and tested on every system.

/// The colors of Windows that a contrast theme sets, each as red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemColors {
    /// The ground of a window (`COLOR_WINDOW`).
    pub window: (u8, u8, u8),
    /// Text on that ground (`COLOR_WINDOWTEXT`).
    pub window_text: (u8, u8, u8),
    /// Links (`COLOR_HOTLIGHT`).
    pub hot_light: (u8, u8, u8),
    /// The ground of what is selected (`COLOR_HIGHLIGHT`).
    pub highlight: (u8, u8, u8),
    /// Text on what is selected (`COLOR_HIGHLIGHTTEXT`).
    pub highlight_text: (u8, u8, u8),
    /// What is switched off (`COLOR_GRAYTEXT`); the app does not use it yet.
    pub gray_text: (u8, u8, u8),
    /// The ground of a button (`COLOR_BTNFACE`).
    pub button_face: (u8, u8, u8),
    /// Text on a button (`COLOR_BTNTEXT`).
    pub button_text: (u8, u8, u8),
}

/// What Windows' settings say about the look. Def: the desktop app's shell, task 4. Use: the same, task 9.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemLook {
    /// The size of text in percent, from 100 to 225.
    pub text_percent: u32,
    /// The colors of the contrast theme; None when none is on.
    pub contrast: Option<SystemColors>,
}

/// Red, green and blue of a `COLORREF`, which holds red in its lowest byte. Def: the desktop app's shell, task 4.
pub fn from_colorref(value: u32) -> (u8, u8, u8) {
    let [red, green, blue, _] = value.to_le_bytes();
    (red, green, blue)
}

/// The size of text in percent from the number Windows keeps: 100 when there is none, and never outside the 100 to 225
/// that its settings offer, since any program of the user can write another.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn text_percent(found: Option<u32>) -> u32 {
    found.unwrap_or(100).clamp(100, 225)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_of_windows_is_read_backwards() {
        assert_eq!(from_colorref(0x00_11_22_33), (0x33, 0x22, 0x11));
    }

    /// Any program of the user can write the number.
    #[test]
    fn the_text_size_stays_within_what_windows_settings_offer() {
        assert_eq!(text_percent(None), 100);
        let found = [0, 99, 100, 150, 225, 226, u32::MAX].map(|number| text_percent(Some(number)));
        assert_eq!(found, [100, 100, 100, 150, 225, 225, 225]);
    }
}
