//! The name and the carpet as GPUI's own renderer draws them, which reads less of SVG than a browser. With
//! `LAZYMKV_PICTURES` set to a folder, each drawing is written there as well.

use std::sync::Arc;

use gpui_kit::{DevicePixels, SvgRenderer, SvgSize, size};
use lazymkv_app_model::colors::{NEON, Rgb, contrast};

#[path = "support/bmp.rs"]
mod bmp;

const NAME: &[u8] = include_bytes!("../assets/name.svg");
const NAME_OFF: &[u8] = include_bytes!("../assets/name-off.svg");
const CARPET: &[u8] = include_bytes!("../assets/carpet.svg");

/// A drawing at one size, and the size of its file in the file's own units.
struct Drawing {
    units: (f32, f32),
    width: usize,
    height: usize,
    /// Red, green, blue and alpha; the colors are not multiplied by alpha.
    pixels: Vec<[u8; 4]>,
}

fn draw(svg: &[u8], units: (f32, f32), width: usize, height: usize) -> Drawing {
    let renderer = SvgRenderer::new(Arc::new(()));
    let svg = renderer.parse_svg(svg).expect("GPUI reads the file");
    let wanted = size(DevicePixels(width as i32), DevicePixels(height as i32));
    let image = renderer.render_parsed(&svg, SvgSize::ExactSize(wanted)).expect("GPUI draws the file");
    assert_eq!(image.size(0), wanted);
    let bytes = image.as_bytes(0).expect("one picture");
    let pixels = bytes.chunks_exact(4).map(|bgra| [bgra[2], bgra[1], bgra[0], bgra[3]]).collect();
    Drawing { units, width, height, pixels }
}

impl Drawing {
    /// The pixel at this place, in the file's units.
    fn at(&self, x: f32, y: f32) -> [u8; 4] {
        let column = (x / self.units.0 * self.width as f32) as usize;
        let line = (y / self.units.1 * self.height as f32) as usize;
        self.pixels[line * self.width + column]
    }

    fn column(&self, column: usize) -> impl Iterator<Item = [u8; 4]> {
        self.pixels.iter().skip(column).step_by(self.width).copied()
    }

    /// Writes the drawing on the color the app puts under it.
    fn keep(&self, name: &str, ground: Rgb) {
        let Some(folder) = bmp::folder() else {
            return;
        };
        let ground = [ground.0, ground.1, ground.2];
        let mix = |[red, green, blue, alpha]: [u8; 4]| -> [u8; 3] {
            let alpha = f32::from(alpha) / 255.0;
            let front = [red, green, blue];
            std::array::from_fn(|part| {
                (f32::from(front[part]) * alpha + f32::from(ground[part]) * (1.0 - alpha)).round() as u8
            })
        };
        let pixels: Vec<[u8; 3]> = self.pixels.iter().copied().map(mix).collect();
        bmp::write(&folder.join(format!("{name}-{}x{}.bmp", self.width, self.height)), self.width, &pixels);
    }
}

/// Whether a pixel is this color and hides what is under it.
fn is(pixel: [u8; 4], Rgb(red, green, blue): Rgb) -> bool {
    pixel[3] == 255 && [red, green, blue].iter().zip(pixel).all(|(wanted, found)| wanted.abs_diff(found) <= 2)
}

#[test]
fn the_name_has_pink_letters_in_a_faint_glow() {
    // As on a screen at 100%, 200% and 450%.
    for (width, height) in [(169, 67), (337, 135), (759, 303)] {
        let name = draw(NAME, (444.0, 177.0), width, height);
        name.keep("name", NEON.black);
        let at = format!("{width} by {height}");
        let letter = name.at(53.5, 80.0); // in the middle of the "l"
        assert!(is(letter, NEON.pink), "{at}: {letter:?}");
        let glow = name.at(44.0, 80.0); // beside it
        let alpha = f32::from(glow[3]) / 255.0;
        assert!((0.1..=0.3).contains(&alpha) && glow[0] > glow[1] && glow[0] > glow[2], "{at}: {glow:?}");
        let (last_column, last_line) = (width - 1, (height - 1) * width);
        for corner in [0, last_column, last_line, last_line + last_column] {
            assert_eq!(name.pixels[corner][3], 0, "{at}, pixel {corner}");
        }
    }
}

#[test]
fn the_name_that_is_off_has_grey_letters_in_the_same_place() {
    let (width, height) = (337, 135);
    let [lit, off] = [NAME, NAME_OFF].map(|svg| draw(svg, (444.0, 177.0), width, height));
    off.keep("name-off", NEON.black);
    assert!(is(off.at(53.5, 80.0), NEON.tube_off), "{:?}", off.at(53.5, 80.0));
    assert!(contrast(NEON.tube_off, NEON.black) >= 4.5);
    assert_eq!(off.at(44.0, 80.0)[3], 0, "nothing glows beside a letter");
    // Where it is all grey or all empty, the lit one is all pink or not.
    for (at, (lit, off)) in lit.pixels.iter().zip(&off.pixels).enumerate() {
        let edge = !matches!(off[3], 0 | 255);
        assert!(edge || is(*lit, NEON.pink) == (off[3] == 255), "pixel {at}: {lit:?} and {off:?}");
    }
}

#[test]
fn the_carpet_has_its_colors_and_empty_edges() {
    let purple = Rgb(0x9A, 0x7B, 0xFF); // in this drawing only
    // As on a screen at 100%, 200% and 225%.
    for (width, height) in [(420, 112), (840, 224), (945, 252)] {
        let carpet = draw(CARPET, (420.0, 112.0), width, height);
        carpet.keep("carpet", NEON.black);
        let at = format!("{width} by {height}");
        for (x, y, color) in
            [(84.0, 82.0, purple), (232.0, 52.0, NEON.gold), (88.0, 52.0, NEON.pink), (146.0, 60.0, NEON.teal)]
        {
            let pixel = carpet.at(x, y);
            assert!(is(pixel, color), "{at}, at {x}, {y}: {pixel:?}");
            // It lies on the page's own ground.
            assert!(contrast(color, NEON.black) >= 3.0, "{color:?}");
        }
        assert_eq!(carpet.at(5.0, 5.0)[3], 0, "{at}: the drawing has no ground of its own");
        // So nothing is cut where one tile meets the next.
        for column in [0, width - 1] {
            assert!(carpet.column(column).all(|pixel| pixel[3] == 0), "{at}, column {column}");
        }
    }
}
