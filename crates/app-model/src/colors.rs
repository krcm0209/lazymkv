//! The app's colors, their contrast, and what a contrast theme of Windows puts in their place (design parts 5.1, 5.2).

use lazymkv_platform::look::SystemColors;

/// A color as red, green and blue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

/// The contrast of two colors by WCAG 2.2, from 1.0 to 21.0, in either order.
pub fn contrast(a: Rgb, b: Rgb) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The relative luminance of WCAG 2.2.
fn luminance(Rgb(red, green, blue): Rgb) -> f64 {
    let linear = |channel: u8| {
        let value = f64::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue)
}

/// The colors the app draws with, by name (design part 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    /// The window's ground.
    pub black: Rgb,
    /// The ground of a card.
    pub card: Rgb,
    /// The ground around the sign.
    pub sign_black: Rgb,
    /// Popcorn white: text.
    pub text: Rgb,
    /// Side notes.
    pub dusk: Rgb,
    /// The teal tube: what works, links, the second button.
    pub teal: Rgb,
    /// Bulb gold: progress and digits.
    pub gold: Rgb,
    /// The pink tube: the frame of what needs the user.
    pub pink: Rgb,
    /// Exit coral: problems.
    pub coral: Rgb,
    /// A tube that is off: the edges of fields and cards.
    pub tube_off: Rgb,
    /// The ring around the control that has the focus: every focus ring is drawn with it.
    pub ring: Rgb,
    /// The lit sign.
    pub cream: Rgb,
    /// The letters on the sign.
    pub ink: Rgb,
    /// The small line on the lit sign.
    pub red: Rgb,
    /// The sign that is not lit.
    pub unlit: Rgb,
    /// The main button.
    pub button: Rgb,
    /// The letters on the main button.
    pub button_ink: Rgb,
    /// The main button's ground and edge under the mouse.
    pub button_hover: Rgb,
    /// The main button's ground and edge while it is pressed.
    pub button_pressed: Rgb,
    /// The ground of every other button under the mouse.
    pub hover: Rgb,
    /// The ground of every other button while it is pressed.
    pub pressed: Rgb,
    /// The ground of the button that closes the window under the mouse.
    pub close_hover: Rgb,
    /// The ground of that button while it is pressed.
    pub close_pressed: Rgb,
    /// The letters of a button that cannot be pressed. It has no ground of its own.
    pub disabled: Rgb,
    /// The edge of that button.
    pub disabled_edge: Rgb,
}

/// The app's own colors.
pub const NEON: Palette = Palette {
    black: Rgb(0x0E, 0x0B, 0x12),
    card: Rgb(0x1A, 0x15, 0x22),
    sign_black: Rgb(0x08, 0x06, 0x0B),
    text: Rgb(0xF7, 0xF1, 0xE6),
    dusk: Rgb(0xC9, 0xBF, 0xD6),
    teal: Rgb(0x3B, 0xE3, 0xD0),
    gold: Rgb(0xFF, 0xC5, 0x3D),
    pink: Rgb(0xFF, 0x5A, 0x78),
    coral: Rgb(0xFF, 0x9C, 0x8F),
    tube_off: Rgb(0x8A, 0x7F, 0x9C),
    ring: Rgb(0xFF, 0xF3, 0xD6),
    cream: Rgb(0xFF, 0xF3, 0xD6),
    ink: Rgb(0x15, 0x10, 0x1C),
    red: Rgb(0xB3, 0x12, 0x2E),
    unlit: Rgb(0xCF, 0xC8, 0xBC),
    button: Rgb(0xFF, 0xC5, 0x3D),
    button_ink: Rgb(0x15, 0x10, 0x1C),
    button_hover: Rgb(0xFF, 0xD7, 0x72),
    button_pressed: Rgb(0xE0, 0xA5, 0x21),
    hover: Rgb(0x34, 0x2B, 0x4F),
    pressed: Rgb(0x24, 0x1E, 0x36),
    close_hover: Rgb(0xB3, 0x12, 0x2E),
    close_pressed: Rgb(0x8A, 0x0E, 0x24),
    disabled: Rgb(0xC9, 0xBF, 0xD6),
    disabled_edge: Rgb(0x8A, 0x7F, 0x9C),
};

/// How the app looks now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// The colors to draw with.
    pub palette: Palette,
    /// Whether glow, carpet and colored fills are drawn.
    pub decorated: bool,
}

impl Look {
    /// The color of a button's letters or edge while the mouse is on the button or presses it, where `usual` is the
    /// one for the app's own colors. In a contrast theme the ground is then the theme's highlight, on which only that
    /// theme's own letters for it can be read.
    pub fn on_hover(&self, usual: Rgb) -> Rgb {
        if self.decorated { usual } else { self.palette.ink }
    }
}

/// The app's own look, or with a contrast theme that theme's colors and no decoration.
pub fn look(contrast_theme: Option<&SystemColors>) -> Look {
    let Some(theme) = contrast_theme else {
        return Look { palette: NEON, decorated: true };
    };
    let rgb = |(red, green, blue): (u8, u8, u8)| Rgb(red, green, blue);
    let window = rgb(theme.window);
    let window_text = rgb(theme.window_text);
    let hot_light = rgb(theme.hot_light);
    let highlight = rgb(theme.highlight);
    let highlight_text = rgb(theme.highlight_text);
    let gray_text = rgb(theme.gray_text);
    let palette = Palette {
        black: window,
        card: window,
        sign_black: window,
        text: window_text,
        dusk: window_text,
        teal: hot_light,
        gold: hot_light,
        pink: window_text,
        coral: window_text,
        tube_off: window_text,
        ring: window_text,
        cream: highlight,
        ink: highlight_text,
        red: highlight_text,
        unlit: highlight,
        button: rgb(theme.button_face),
        button_ink: rgb(theme.button_text),
        button_hover: highlight,
        button_pressed: highlight,
        hover: highlight,
        pressed: highlight,
        close_hover: highlight,
        close_pressed: highlight,
        disabled: gray_text,
        disabled_edge: gray_text,
    };
    Look { palette, decorated: false }
}

/// Two colors the app puts one on the other, and the lowest contrast they may have.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    /// The two palette fields, as "front on back".
    pub name: &'static str,
    /// The color on top: of text, a frame or a ring.
    pub front: Rgb,
    /// The ground under it.
    pub back: Rgb,
    /// The lowest contrast the two may have.
    pub limit: f64,
}

/// Every pair the app draws: text at 4.5; the frames of pink and of a tube that is off, the edges of a button that the
/// mouse is on, and the focus ring, at 3. Red is not on the unlit sign, where it reaches only 4.15 in the app's own
/// colors: the small line of an unlit sign is ink. The letters on the tickets are ink on gold and on teal, but not in a
/// contrast theme, where a ticket has the colors of the theme's text and window. The signs of the window's own buttons
/// are text or dusk on black and text under the mouse, where 3 would do. A button that cannot be pressed is only on
/// cards, and is not here in a contrast theme: WCAG asks nothing of it, and the gray is the theme's own.
pub fn pairs(look: &Look) -> Vec<Pair> {
    let palette = &look.palette;
    macro_rules! pair {
        ($front:ident on $back:ident, $limit:expr) => {
            Pair {
                name: concat!(stringify!($front), " on ", stringify!($back)),
                front: palette.$front,
                back: palette.$back,
                limit: $limit,
            }
        };
    }
    macro_rules! on_grounds {
        ($front:ident, $limit:expr) => {
            [
                pair!($front on black, $limit),
                pair!($front on card, $limit),
                pair!($front on sign_black, $limit),
            ]
        };
    }
    macro_rules! on_button {
        ($front:ident on $hover:ident and $pressed:ident, $limit:expr) => {
            [pair!($front on $hover, $limit), pair!($front on $pressed, $limit)]
                .map(|pair| Pair { front: look.on_hover(pair.front), ..pair })
        };
    }
    let mut pairs = [
        on_grounds!(text, 4.5),
        on_grounds!(dusk, 4.5),
        on_grounds!(teal, 4.5),
        on_grounds!(gold, 4.5),
        on_grounds!(coral, 4.5),
        on_grounds!(pink, 3.0),
        on_grounds!(tube_off, 3.0),
        on_grounds!(ring, 3.0),
    ]
    .concat();
    pairs.extend([
        pair!(ink on cream, 4.5),
        pair!(ink on unlit, 4.5),
        pair!(button_ink on button, 4.5),
        pair!(red on cream, 4.5),
    ]);
    let on_buttons = [
        on_button!(button_ink on button_hover and button_pressed, 4.5),
        on_button!(text on hover and pressed, 4.5),
        on_button!(teal on hover and pressed, 3.0),
        on_button!(tube_off on hover and pressed, 3.0),
        on_button!(pink on hover and pressed, 3.0),
        on_button!(text on close_hover and close_pressed, 4.5),
    ];
    pairs.extend(on_buttons.into_iter().flatten());
    if look.decorated {
        pairs.extend([pair!(ink on gold, 4.5), pair!(ink on teal, 4.5)]);
        pairs.extend([pair!(disabled on card, 4.5), pair!(disabled_edge on card, 3.0)]);
    }
    pairs
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::Path;

    use super::*;

    fn assert_readable(look: &Look, theme: &str) {
        for pair in pairs(look) {
            let found = contrast(pair.front, pair.back);
            assert!(found >= pair.limit, "{theme}: {}: {found:.2} is below {}", pair.name, pair.limit);
        }
    }

    #[test]
    fn every_pair_meets_its_limit() {
        assert_readable(&look(None), "neon");
        assert!((contrast(NEON.text, NEON.card) - 15.91).abs() < 0.01);
        assert!((contrast(NEON.pink, NEON.card) - 5.95).abs() < 0.01);
        // The letters on the tickets.
        let ink: Vec<_> = pairs(&look(None)).into_iter().filter(|pair| pair.front == NEON.ink).collect();
        assert!(ink.iter().any(|pair| pair.back == NEON.gold && pair.limit == 4.5));
        assert!(ink.iter().any(|pair| pair.back == NEON.teal && pair.limit == 4.5));
    }

    #[test]
    fn a_button_has_another_ground_under_the_mouse_and_a_third_one_pressed() {
        assert_eq!((NEON.hover, NEON.pressed), (Rgb(0x34, 0x2B, 0x4F), Rgb(0x24, 0x1E, 0x36)));
        assert_eq!((NEON.button_hover, NEON.button_pressed), (Rgb(0xFF, 0xD7, 0x72), Rgb(0xE0, 0xA5, 0x21)));
        assert_eq!((NEON.close_hover, NEON.close_pressed), (Rgb(0xB3, 0x12, 0x2E), Rgb(0x8A, 0x0E, 0x24)));
        // The two that are nearest to their limits: the edge of a quiet button, and the current page's underline.
        assert!((contrast(NEON.tube_off, NEON.hover) - 3.49).abs() < 0.01);
        assert!((contrast(NEON.pink, NEON.hover) - 4.35).abs() < 0.01);
        assert_eq!(look(None).on_hover(NEON.teal), NEON.teal);
    }

    #[test]
    fn no_pair_is_lost() {
        // Seven text and edge colors and the ring on three grounds, four pairs on the sign and the button at rest, the
        // letters of both kinds of buttons and three edges on the two grounds of a button that the mouse is on, and the
        // cross on the two grounds of the button that closes the window. Last the letters on both kinds of tickets,
        // and the letters and the edge of a button that cannot be pressed on a card.
        let pairs = pairs(&look(None));
        assert_eq!(pairs.len(), 44);
        let rings: Vec<_> = pairs.iter().filter(|pair| pair.name.starts_with("ring on ")).collect();
        assert_eq!(rings.iter().map(|pair| pair.back).collect::<Vec<_>>(), [
            NEON.black,
            NEON.card,
            NEON.sign_black
        ]);
        assert!(rings.iter().all(|pair| pair.front == NEON.ring && pair.limit == 3.0));
        assert_eq!(NEON.ring, Rgb(0xFF, 0xF3, 0xD6));
    }

    /// SP-E53.
    #[test]
    fn a_button_that_cannot_be_pressed_has_quiet_colors() {
        assert_eq!((NEON.disabled, NEON.disabled_edge), (NEON.dusk, NEON.tube_off));
        let pairs = pairs(&look(None)).into_iter().filter(|pair| pair.name.starts_with("disabled"));
        let on_card: Vec<_> = pairs.map(|pair| (pair.front, pair.back, pair.limit)).collect();
        assert_eq!(on_card, [(NEON.dusk, NEON.card, 4.5), (NEON.tube_off, NEON.card, 3.0)]);
    }

    #[test]
    fn each_color_of_a_contrast_theme_goes_to_its_places() {
        // Eight made-up colors, all different, so that a swapped mapping shows.
        let theme = SystemColors {
            window: (1, 1, 1),
            window_text: (2, 2, 2),
            hot_light: (3, 3, 3),
            highlight: (4, 4, 4),
            highlight_text: (5, 5, 5),
            gray_text: (6, 6, 6),
            button_face: (7, 7, 7),
            button_text: (8, 8, 8),
        };
        let grey = |value| Rgb(value, value, value);
        let expected = Palette {
            black: grey(1),
            card: grey(1),
            sign_black: grey(1),
            text: grey(2),
            dusk: grey(2),
            teal: grey(3),
            gold: grey(3),
            pink: grey(2),
            coral: grey(2),
            tube_off: grey(2),
            ring: grey(2),
            cream: grey(4),
            ink: grey(5),
            red: grey(5),
            unlit: grey(4),
            button: grey(7),
            button_ink: grey(8),
            button_hover: grey(4),
            button_pressed: grey(4),
            hover: grey(4),
            pressed: grey(4),
            close_hover: grey(4),
            close_pressed: grey(4),
            disabled: grey(6),
            disabled_edge: grey(6),
        };
        let look = look(Some(&theme));
        assert_eq!(look, Look { palette: expected, decorated: false });
        assert_eq!(look.on_hover(look.palette.teal), grey(5));
    }

    #[test]
    fn without_a_contrast_theme_the_look_is_the_neon_one() {
        assert_eq!(look(None), Look { palette: NEON, decorated: true });
    }

    #[test]
    fn a_contrast_theme_brings_its_own_colors_and_no_decoration() {
        // The colors of a dark contrast theme of Windows.
        let theme = SystemColors {
            window: (0, 0, 0),
            window_text: (255, 255, 255),
            hot_light: (255, 255, 0),
            highlight: (26, 235, 255),
            highlight_text: (0, 0, 0),
            gray_text: (63, 242, 63),
            button_face: (0, 0, 0),
            button_text: (255, 255, 255),
        };
        let look = look(Some(&theme));
        assert!(!look.decorated);
        assert_eq!((look.palette.black, look.palette.card), (Rgb(0, 0, 0), Rgb(0, 0, 0)));
        assert_eq!((look.palette.text, look.palette.teal), (Rgb(255, 255, 255), Rgb(255, 255, 0)));
        assert_eq!(look.palette.red, look.palette.ink);
        assert_readable(&look, "dark");
    }

    /// The text of a `.theme` file, which is UTF-16 with a byte order mark or ANSI; the lines read here are ASCII.
    fn theme_text(bytes: &[u8]) -> String {
        match bytes.strip_prefix(&[0xFF, 0xFE]) {
            Some(rest) => {
                let units: Vec<u16> = rest.chunks_exact(2).map(|two| u16::from_le_bytes([two[0], two[1]])).collect();
                String::from_utf16_lossy(&units)
            }
            None => String::from_utf8_lossy(bytes).into_owned(),
        }
    }

    /// The colors of a theme's `[Control Panel\Colors]` section, whose lines read like `Window=0 0 0`.
    fn theme_colors(text: &str, theme: &str) -> SystemColors {
        let section: Vec<(&str, &str)> = text
            .lines()
            .map(str::trim)
            .skip_while(|line| !line.eq_ignore_ascii_case(r"[Control Panel\Colors]"))
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .filter_map(|line| line.split_once('='))
            .collect();
        let color = |name: &str| {
            let (_, value) = section
                .iter()
                .find(|(key, _)| key.trim().eq_ignore_ascii_case(name))
                .unwrap_or_else(|| panic!("{theme}: no color {name}"));
            let parts: Vec<u8> = value
                .split_whitespace()
                .map(|part| part.parse().unwrap_or_else(|_| panic!("{theme}: {name}={value}")))
                .collect();
            match parts[..] {
                [red, green, blue] => (red, green, blue),
                _ => panic!("{theme}: {name}={value}"),
            }
        };
        SystemColors {
            window: color("Window"),
            window_text: color("WindowText"),
            hot_light: color("HotTrackingColor"),
            highlight: color("Hilight"),
            highlight_text: color("HilightText"),
            gray_text: color("GrayText"),
            button_face: color("ButtonFace"),
            button_text: color("ButtonText"),
        }
    }

    #[test]
    fn a_theme_file_is_read_in_either_encoding() {
        let text = "[Theme]\r\nWindow=9 9 9\r\n[Control Panel\\Colors]\r\nWindow=0 0 1\r\nWindowText=0 0 2\r\n\
                    HotTrackingColor=0 0 3\r\nHilight=0 0 4\r\nHilightText=0 0 5\r\nGrayText=0 0 6\r\n\
                    ButtonFace=0 0 7\r\nButtonText=0 0 8\r\n[VisualStyles]\r\n";
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect();
        for bytes in [text.as_bytes(), &utf16] {
            let colors = theme_colors(&theme_text(bytes), "made up");
            assert_eq!((colors.window, colors.window_text, colors.hot_light), ((0, 0, 1), (0, 0, 2), (0, 0, 3)));
            assert_eq!((colors.highlight, colors.highlight_text, colors.gray_text), ((0, 0, 4), (0, 0, 5), (0, 0, 6)));
            assert_eq!((colors.button_face, colors.button_text), ((0, 0, 7), (0, 0, 8)));
        }
    }

    /// Windows' own contrast themes, read from its folder `Resources\Ease of Access Themes`. On Windows it fails when
    /// no theme was checked; elsewhere it says on standard error that it is skipped.
    #[test]
    fn every_contrast_theme_of_windows_is_readable() {
        if !cfg!(windows) {
            // Not `println!`, which the test harness captures.
            let _ = std::io::stderr().write_all(b"skipped: Windows' contrast themes are only on Windows\n");
            return;
        }
        let root = std::env::var_os("SystemRoot").expect("Windows sets SystemRoot");
        let folder = Path::new(&root).join("Resources").join("Ease of Access Themes");
        let entries = std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
        let mut checked = 0;
        for entry in entries {
            let path = entry.unwrap().path();
            if !path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("theme")) {
                continue;
            }
            let theme = path.file_name().unwrap().to_string_lossy().into_owned();
            let colors = theme_colors(&theme_text(&std::fs::read(&path).unwrap()), &theme);
            assert_readable(&look(Some(&colors)), &theme);
            checked += 1;
        }
        assert!(checked > 0, "no theme was checked in {}", folder.display());
    }
}
