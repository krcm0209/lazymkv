//! The pictures of a menu map: reading a session's screenshot, cutting a label out of it and writing the cut as a
//! small PNG (MB-4). A screenshot's name comes from a log that a disc's program can influence, so a name is used only
//! when it is a plain file name, and every read goes through `lazymkv_platform::read_plain`. No outside program runs.

use std::fs;
use std::io::{self, Cursor, Write};
use std::path::Path;

use lazymkv_core::menu::log::{area_before, default_shot, SessionLog};
use lazymkv_platform::read_plain;

/// The largest PNG file that is read: 64 MiB.
pub const PICTURE_MAX_BYTES: u64 = 64 * 1024 * 1024;
/// The largest width or height of a PNG that is read.
pub const PICTURE_MAX_SIDE: u32 = 4096;
/// What a label's cut is widened by on each side.
const PAD: i64 = 40;
/// A channel value from here up counts as lit.
const LIT: u8 = 32;
/// A picture with a smaller share of lit pixels is taken as black.
const MIN_LIT: f64 = 0.005;
/// The decoder's own allocation limit (the caller allocates the output buffer, which the dimension check bounds): a
/// 4096 x 4096 picture of four bytes a pixel and its filter bytes, twice over.
const DECODER_LIMIT: usize = 2 * (PICTURE_MAX_SIDE as usize) * (PICTURE_MAX_SIDE as usize * 4 + 1);

/// A picture of 8-bit red, green and blue, three bytes a pixel, row after row. Def: MB-4.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// The width in pixels.
    pub width: u32,
    /// The height in pixels.
    pub height: u32,
    /// `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

/// The picture of an 8-bit RGB or RGBA, non-interlaced PNG file of at most 4096 x 4096 pixels (alpha dropped), read
/// as a plain file with one link of at most 64 MiB. `None` for anything else, including a file that cannot be read or
/// a damaged one. The whole file is read to its end: a bad checksum in any chunk (an ancillary one too), a missing end
/// chunk or a broken tail makes it `None`. The spike's reader also refuses image data that inflates to more than the
/// picture needs; the decoder gives no way to see that, so such a file is accepted here. Def: MB-4.
pub fn read_png(path: &Path) -> Option<Picture> {
    let bytes = read_plain(path, PICTURE_MAX_BYTES).ok()?;
    let limits = png::Limits { bytes: DECODER_LIMIT };
    let mut options = png::DecodeOptions::default();
    options.set_skip_ancillary_crc_failures(false);
    let mut decoder = png::Decoder::new_with_options(Cursor::new(bytes), options);
    decoder.set_limits(limits);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    let channels = match (info.color_type, info.bit_depth) {
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        _ => return None,
    };
    let size_ok = (1..=PICTURE_MAX_SIDE).contains(&width) && (1..=PICTURE_MAX_SIDE).contains(&height);
    if info.interlaced || !size_ok {
        return None;
    }
    let mut data = vec![0u8; reader.output_buffer_size()?];
    let frame = reader.next_frame(&mut data).ok()?;
    let want = width as usize * height as usize * channels;
    reader.finish().ok()?;
    if (frame.width, frame.height) != (width, height) || frame.buffer_size() != want || data.len() < want {
        return None;
    }
    let rgb = if channels == 3 {
        data.truncate(want);
        data
    } else {
        data[..want].chunks_exact(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect()
    };
    Some(Picture { width, height, rgb })
}

/// Writes `picture` as an 8-bit RGB PNG to a new file at `path`. An existing file, link or dangling link there is an
/// error and is left as it was; a write that fails after the file was made removes it again. Def: MB-4.
pub fn write_png_new(path: &Path, picture: &Picture) -> io::Result<()> {
    let wrong = || io::Error::new(io::ErrorKind::InvalidInput, "the pixels do not make the picture");
    if picture.width < 1 || picture.height < 1 || Some(picture.rgb.len()) != pixel_bytes(picture) {
        return Err(wrong());
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, picture.width, picture.height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(io::Error::other)?;
        writer.write_image_data(&picture.rgb).map_err(io::Error::other)?;
        writer.finish().map_err(io::Error::other)?;
    }
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(error) = file.write_all(&bytes).and_then(|()| file.flush()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

/// `width * height * 3` of `picture`, `None` when it does not fit.
fn pixel_bytes(picture: &Picture) -> Option<usize> {
    (picture.width as usize).checked_mul(picture.height as usize)?.checked_mul(3)
}

/// The part of `picture` inside `x0,y0` to `x1,y1`, both ends inclusive, clamped to the frame; `None` when nothing is
/// left, or when `picture` is not consistent (its bytes are not `width * height * 3`).
fn crop(picture: &Picture, (x0, y0, x1, y1): (i64, i64, i64, i64)) -> Option<Picture> {
    if Some(picture.rgb.len()) != pixel_bytes(picture) {
        return None;
    }
    let (x0, y0) = (x0.max(0), y0.max(0));
    let (x1, y1) = (x1.min(i64::from(picture.width) - 1), y1.min(i64::from(picture.height) - 1));
    if x0 > x1 || y0 > y1 {
        return None;
    }
    let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
    let stride = picture.width as usize * 3;
    let mut rgb = Vec::with_capacity((x1 - x0 + 1) * (y1 - y0 + 1) * 3);
    for y in y0..=y1 {
        rgb.extend_from_slice(&picture.rgb[y * stride + x0 * 3..y * stride + (x1 + 1) * 3]);
    }
    Some(Picture { width: (x1 - x0 + 1) as u32, height: (y1 - y0 + 1) as u32, rgb })
}

/// Whether less than half a percent of the pixels of `picture` have a lit channel; with `unlit_only`, whether no
/// pixel has one.
fn is_black(picture: &Picture, unlit_only: bool) -> bool {
    let pixels = picture.rgb.chunks_exact(3);
    let total = pixels.len();
    if total == 0 {
        return true;
    }
    let lit = pixels.filter(|pixel| pixel.iter().any(|&channel| channel >= LIT)).count();
    if unlit_only {
        lit == 0
    } else {
        (lit as f64) < total as f64 * MIN_LIT
    }
}

/// Whether `name` is a plain file name: a letter or a digit, then letters, digits, `_`, `.` and `-`, with no `..`.
fn plain_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
        && !name.contains("..")
}

/// The two values `label_image` takes from a session's log: the shot (the given one, or the log's default) and, unless
/// the whole frame is wanted, the changed area before it. Kept instead of the parsed log, so that a stage holds one
/// parsed log at a time (FR-4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelPlace {
    /// The shot's name without its extension; `None` when no shot was given and the log has no default.
    pub shot: Option<String>,
    /// The last changed area before the shot; `None` with `whole` or when there is none.
    pub area: Option<(i64, i64, i64, i64)>,
}

/// What `label_image` reads of `log` for `shot` and `whole`. Def: MB-4, FR-4.
pub fn label_place(log: &SessionLog, shot: Option<&str>, whole: bool) -> LabelPlace {
    let shot = match shot {
        Some(name) => Some(name.to_string()),
        None => default_shot(log),
    };
    let area = match (&shot, whole) {
        (Some(name), false) => area_before(log, name),
        _ => None,
    };
    LabelPlace { shot, area }
}

/// The label's picture, written to a new file at `out` (its folder is made when it is missing); `Ok(false)` when there
/// is none, and nothing is written then. `shot` is a screenshot name without its extension; `None` takes the log's
/// default. The picture is the full-size `<shot>.png` of `session` cut to the last changed area before the shot,
/// widened by 40 pixels and kept inside the frame; with no such area, no readable full-size file or a cut with under
/// half a percent of its pixels lit, it is the whole `<shot>_half.png`, and that is refused when under half a percent
/// is lit. With `whole` the cut is skipped and the half-size file is refused only when no pixel is lit: a menu of a
/// few thin icons lights under half a percent of a frame. An existing file at `out` is an error, as `write_png_new`
/// has it. Def: MB-4.
pub fn label_image(session: &Path, log: &SessionLog, out: &Path, shot: Option<&str>, whole: bool) -> io::Result<bool> {
    label_image_at(session, &label_place(log, shot, whole), out, whole)
}

/// `label_image` with what it reads of the log already taken out by `label_place`. Def: MB-4, FR-4.
pub fn label_image_at(session: &Path, place: &LabelPlace, out: &Path, whole: bool) -> io::Result<bool> {
    let Some(shot) = place.shot.as_deref() else {
        return Ok(false);
    };
    if !plain_name(shot) {
        return Ok(false);
    }
    let area = if whole { None } else { place.area };
    let cut = area.and_then(|(x0, y0, x1, y1)| {
        let full = read_png(&session.join(format!("{shot}.png")))?;
        let (lo, hi) = (|v: i64| v.saturating_sub(PAD), |v: i64| v.saturating_add(PAD));
        crop(&full, (lo(x0), lo(y0), hi(x1), hi(y1)))
    });
    let cut = cut.filter(|picture| !is_black(picture, false));
    let picture = match cut {
        Some(picture) => picture,
        None => match read_png(&session.join(format!("{shot}_half.png"))) {
            Some(half) if !is_black(&half, whole) => half,
            _ => return Ok(false),
        },
    };
    if let Some(folder) = out.parent().filter(|folder| !folder.as_os_str().is_empty()) {
        fs::create_dir_all(folder)?;
    }
    write_png_new(out, &picture)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::temp_dir;
    use lazymkv_core::menu::log::parse;

    fn plain(width: u32, height: u32, rgb: [u8; 3]) -> Picture {
        Picture { width, height, rgb: rgb.repeat((width * height) as usize) }
    }

    /// A picture of `width` x `height` that is black but for the lit rectangle `x0,y0` to `x1,y1` (inclusive).
    fn lit_in(width: u32, height: u32, (x0, y0, x1, y1): (u32, u32, u32, u32)) -> Picture {
        let mut picture = plain(width, height, [0, 0, 0]);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let at = ((y * width + x) * 3) as usize;
                picture.rgb[at..at + 3].copy_from_slice(&[200, 150, 100]);
            }
        }
        picture
    }

    /// A PNG file of any colour type and depth, made with the png crate; `data` is the raw image bytes.
    fn raw_png(path: &Path, size: (u32, u32), color: png::ColorType, depth: png::BitDepth, data: &[u8]) {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, size.0, size.1);
            encoder.set_color(color);
            encoder.set_depth(depth);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(data).unwrap();
            writer.finish().unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    /// A session log whose last change before shot `a1` is the area 100,50-119,59, with the Enter press after it.
    fn log_with_area() -> SessionLog {
        parse(
            b"[ 1.000] PIC line 2 key DOWN -> shot a0: CHANGED hash=1 changed_area=100,50-119,59 (1x1)\n\
              [ 2.000] SHOT a1.png 200x120 nonblack=1\n\
              [ 3.000] KEY ENTER -> 0\n",
        )
    }

    #[test]
    fn the_label_is_cut_to_the_changed_area_with_its_margin() {
        let (session, out) = (temp_dir("pic-cut"), temp_dir("pic-cut-out").join("label.png"));
        write_png_new(&session.join("a1.png"), &lit_in(200, 120, (100, 50, 119, 59))).unwrap();
        let made = label_image(&session, &log_with_area(), &out, Some("a1"), false).unwrap();
        let cut = read_png(&out).unwrap();
        assert!(made);
        assert_eq!((cut.width, cut.height), (100, 90)); // columns 60 to 159, rows 10 to 99: the area's ends count
        let at = |x: usize, y: usize| cut.rgb[(y * 100 + x) * 3];
        assert_eq!((at(40, 40), at(39, 40), at(40, 39)), (200, 0, 0)); // the lit corner sits at 100-60, 50-10
    }

    #[test]
    fn an_area_near_the_largest_number_is_clamped_and_does_not_panic() {
        let (session, out) = (temp_dir("pic-huge"), temp_dir("pic-huge-out").join("label.png"));
        write_png_new(&session.join("a1.png"), &lit_in(200, 120, (0, 0, 199, 9))).unwrap();
        let log = parse(
            b"[ 1.000] PIC line 2 key DOWN -> shot a0: CHANGED hash=1 changed_area=0,0-9223372036854775807,9 (1x1)\n\
              [ 2.000] SHOT a1.png 200x120 nonblack=1\n",
        );
        assert!(label_image(&session, &log, &out, Some("a1"), false).unwrap());
        let cut = read_png(&out).unwrap();
        assert_eq!((cut.width, cut.height), (200, 50)); // columns 0 to 199, rows 0 to 49
    }

    #[test]
    fn a_png_without_its_end_chunk_is_none() {
        let dir = temp_dir("pic-noiend");
        write_png_new(&dir.join("whole.png"), &lit_in(6, 6, (1, 1, 3, 3))).unwrap();
        let bytes = fs::read(dir.join("whole.png")).unwrap();
        fs::write(dir.join("short.png"), &bytes[..bytes.len() - 12]).unwrap(); // IEND is 12 bytes
        assert!(read_png(&dir.join("short.png")).is_none());
    }

    /// The PNG `whole` with a tEXt chunk put before its IEND; `crc_ok` false spoils the chunk's checksum.
    fn with_text_chunk(whole: &[u8], crc_ok: bool) -> Vec<u8> {
        let (body, end) = whole.split_at(whole.len() - 12);
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&7u32.to_be_bytes());
        chunk.extend_from_slice(b"tEXtk\0value");
        let mut crc = png_crc(&chunk[4..]);
        if !crc_ok {
            crc ^= 1;
        }
        chunk.extend_from_slice(&crc.to_be_bytes());
        [body, &chunk, end].concat()
    }

    /// The PNG checksum (CRC-32) of `data`.
    fn png_crc(data: &[u8]) -> u32 {
        let mut crc = !0u32;
        for &byte in data {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    #[test]
    fn a_text_chunk_with_a_wrong_checksum_is_none_and_a_good_one_reads() {
        let dir = temp_dir("pic-text");
        write_png_new(&dir.join("whole.png"), &lit_in(6, 6, (1, 1, 3, 3))).unwrap();
        let bytes = fs::read(dir.join("whole.png")).unwrap();
        fs::write(dir.join("good.png"), with_text_chunk(&bytes, true)).unwrap();
        fs::write(dir.join("bad.png"), with_text_chunk(&bytes, false)).unwrap();
        assert!(read_png(&dir.join("good.png")).is_some());
        assert!(read_png(&dir.join("bad.png")).is_none());
    }

    /// A chunk of `kind` holding `data`, with its length and a right checksum.
    fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = png_crc(&out[4..]);
        out.extend_from_slice(&crc.to_be_bytes());
        out
    }

    #[test]
    fn an_interlaced_png_is_none() {
        // A 1 x 1 picture's scan line is the same with and without Adam7, so only the IHDR's interlace byte differs.
        let dir = temp_dir("pic-interlaced");
        write_png_new(&dir.join("plain.png"), &lit_in(1, 1, (0, 0, 0, 0))).unwrap();
        let mut bytes = fs::read(dir.join("plain.png")).unwrap();
        assert_eq!(&bytes[12..16], b"IHDR");
        assert_eq!(bytes[28], 0, "not interlaced as written");
        bytes[28] = 1;
        let crc = png_crc(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&crc.to_be_bytes());
        fs::write(dir.join("interlaced.png"), &bytes).unwrap();
        assert!(read_png(&dir.join("plain.png")).is_some());
        assert!(read_png(&dir.join("interlaced.png")).is_none());
    }

    #[test]
    fn a_palette_png_is_none() {
        let dir = temp_dir("pic-palette");
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 2, 1);
            encoder.set_color(png::ColorType::Indexed);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_palette(vec![200u8, 150, 100, 10, 20, 30]);
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[0, 1]).unwrap();
            writer.finish().unwrap();
        }
        fs::write(dir.join("palette.png"), bytes).unwrap();
        assert!(read_png(&dir.join("palette.png")).is_none());
    }

    #[test]
    fn a_bad_checksum_of_the_end_chunk_is_none() {
        let dir = temp_dir("pic-iend-crc");
        write_png_new(&dir.join("whole.png"), &lit_in(6, 6, (1, 1, 3, 3))).unwrap();
        let mut bytes = fs::read(dir.join("whole.png")).unwrap();
        let at = bytes.len() - 1;
        bytes[at] ^= 1;
        fs::write(dir.join("bad.png"), &bytes).unwrap();
        assert!(read_png(&dir.join("bad.png")).is_none());
    }

    #[test]
    fn an_unknown_critical_chunk_after_the_image_data_is_none() {
        let dir = temp_dir("pic-critical");
        write_png_new(&dir.join("whole.png"), &lit_in(6, 6, (1, 1, 3, 3))).unwrap();
        let bytes = fs::read(dir.join("whole.png")).unwrap();
        let (body, end) = bytes.split_at(bytes.len() - 12);
        fs::write(dir.join("critical.png"), [body, &chunk(b"QUUX", b"made-up"), end].concat()).unwrap();
        fs::write(dir.join("ancillary.png"), [body, &chunk(b"quUX", b"made-up"), end].concat()).unwrap();
        assert!(read_png(&dir.join("ancillary.png")).is_some(), "an unknown ancillary chunk is passed over");
        assert!(read_png(&dir.join("critical.png")).is_none());
    }

    #[test]
    fn an_inconsistent_picture_is_not_cut_and_not_written() {
        let broken = Picture { width: 4, height: 4, rgb: vec![0; 5] };
        assert!(crop(&broken, (0, 0, 3, 3)).is_none());
        assert!(write_png_new(&temp_dir("pic-broken").join("x.png"), &broken).is_err());
    }

    #[test]
    fn the_default_shot_is_the_last_before_the_last_enter() {
        let (session, out) = (temp_dir("pic-default"), temp_dir("pic-default-out").join("label.png"));
        write_png_new(&session.join("a1.png"), &lit_in(200, 120, (100, 50, 119, 59))).unwrap();
        assert!(label_image(&session, &log_with_area(), &out, None, false).unwrap());
        assert_eq!(read_png(&out).unwrap().width, 100);
    }

    #[test]
    fn a_cut_is_clamped_to_the_frame() {
        let (session, out) = (temp_dir("pic-clamp"), temp_dir("pic-clamp-out").join("label.png"));
        write_png_new(&session.join("a1.png"), &lit_in(200, 120, (0, 0, 9, 9))).unwrap();
        let log = parse(
            b"[ 1.000] PIC line 2 key DOWN -> shot a0: CHANGED hash=1 changed_area=0,0-9,9 (1x1)\n\
              [ 2.000] SHOT a1.png 200x120 nonblack=1\n",
        );
        assert!(label_image(&session, &log, &out, Some("a1"), false).unwrap());
        let cut = read_png(&out).unwrap();
        assert_eq!((cut.width, cut.height), (50, 50)); // 0 to 49 in both ways
    }

    #[test]
    fn a_black_cut_falls_back_to_the_half_frame() {
        let (session, out) = (temp_dir("pic-black"), temp_dir("pic-black-out").join("label.png"));
        // lit only far outside the cut (columns 60 to 159, rows 10 to 99), so the cut is black
        write_png_new(&session.join("a1.png"), &lit_in(200, 120, (0, 110, 199, 119))).unwrap();
        write_png_new(&session.join("a1_half.png"), &lit_in(100, 60, (10, 10, 60, 40))).unwrap();
        assert!(label_image(&session, &log_with_area(), &out, Some("a1"), false).unwrap());
        let got = read_png(&out).unwrap();
        assert_eq!((got.width, got.height), (100, 60));
    }

    #[test]
    fn no_half_frame_after_a_black_cut_gives_no_picture() {
        let (session, out) = (temp_dir("pic-nohalf"), temp_dir("pic-nohalf-out").join("label.png"));
        write_png_new(&session.join("a1.png"), &plain(200, 120, [0, 0, 0])).unwrap();
        assert!(!label_image(&session, &log_with_area(), &out, Some("a1"), false).unwrap());
        assert!(!out.exists());
    }

    #[test]
    fn a_cut_of_exactly_half_a_percent_lit_is_kept() {
        let (session, out) = (temp_dir("pic-edge"), temp_dir("pic-edge-out").join("label.png"));
        let log = parse(b"[ 1.000] SHOT a1.png 200x120 nonblack=1\n");
        // 200 pixels, one lit: 1 is not under 0.5 percent of 200, so a half frame of that shape is kept
        write_png_new(&session.join("a1_half.png"), &lit_in(20, 10, (0, 0, 0, 0))).unwrap();
        assert!(label_image(&session, &log, &out, Some("a1"), false).unwrap());
    }

    #[test]
    fn whole_takes_the_half_frame_and_refuses_only_an_unlit_one() {
        let (session, out) = (temp_dir("pic-whole"), temp_dir("pic-whole-out"));
        // a full-size file that would give a cut is ignored with `whole`; the half has one lit pixel of 6000
        write_png_new(&session.join("a1.png"), &lit_in(200, 120, (100, 50, 119, 59))).unwrap();
        write_png_new(&session.join("a1_half.png"), &lit_in(100, 60, (3, 3, 3, 3))).unwrap();
        let log = log_with_area();
        assert!(label_image(&session, &log, &out.join("one.png"), Some("a1"), false).unwrap());
        assert_eq!(read_png(&out.join("one.png")).unwrap().height, 90); // without `whole` the cut is taken
        assert!(label_image(&session, &log, &out.join("two.png"), Some("a1"), true).unwrap());
        let got = read_png(&out.join("two.png")).unwrap();
        assert_eq!((got.width, got.height), (100, 60));
        fs::remove_file(session.join("a1_half.png")).unwrap();
        write_png_new(&session.join("a1_half.png"), &plain(100, 60, [31, 31, 31])).unwrap();
        assert!(!label_image(&session, &log, &out.join("three.png"), Some("a1"), true).unwrap());
        // the same half frame is refused without `whole` once the cut has gone: one lit pixel of 6000 is too few
        fs::remove_file(session.join("a1.png")).unwrap();
        fs::remove_file(session.join("a1_half.png")).unwrap();
        write_png_new(&session.join("a1_half.png"), &lit_in(100, 60, (3, 3, 3, 3))).unwrap();
        assert!(!label_image(&session, &log, &out.join("four.png"), Some("a1"), false).unwrap());
    }

    #[test]
    fn a_shot_name_with_two_dots_gives_no_picture() {
        let (session, out) = (temp_dir("pic-dots"), temp_dir("pic-dots-out"));
        write_png_new(&session.join("a..1_half.png"), &plain(10, 10, [200, 200, 200])).unwrap();
        let log = log_with_area();
        for name in ["a..1", "../a1", "", "-a1", ".a1", "a/b", "a b"] {
            assert!(!label_image(&session, &log, &out.join("x.png"), Some(name), true).unwrap(), "{name:?}");
        }
        assert!(!out.join("x.png").exists());
    }

    #[test]
    fn a_picture_wider_than_4096_is_none() {
        let dir = temp_dir("pic-wide");
        raw_png(&dir.join("wide.png"), (4097, 1), png::ColorType::Rgb, png::BitDepth::Eight, &vec![0u8; 4097 * 3]);
        assert!(read_png(&dir.join("wide.png")).is_none());
        raw_png(&dir.join("edge.png"), (4096, 1), png::ColorType::Rgb, png::BitDepth::Eight, &vec![0u8; 4096 * 3]);
        assert_eq!(read_png(&dir.join("edge.png")).map(|p| p.width), Some(4096));
    }

    #[test]
    fn a_png_of_16_bits_is_none() {
        let dir = temp_dir("pic-16");
        raw_png(&dir.join("deep.png"), (2, 2), png::ColorType::Rgb, png::BitDepth::Sixteen, &[0u8; 2 * 2 * 6]);
        assert!(read_png(&dir.join("deep.png")).is_none());
    }

    #[test]
    fn a_grey_png_is_none() {
        let dir = temp_dir("pic-grey");
        raw_png(&dir.join("grey.png"), (2, 2), png::ColorType::Grayscale, png::BitDepth::Eight, &[9u8; 4]);
        assert!(read_png(&dir.join("grey.png")).is_none());
    }

    #[test]
    fn an_rgba_picture_loses_its_alpha() {
        let dir = temp_dir("pic-rgba");
        let data = [1u8, 2, 3, 255, 4, 5, 6, 0, 7, 8, 9, 10, 11, 12, 13, 14];
        raw_png(&dir.join("a.png"), (2, 2), png::ColorType::Rgba, png::BitDepth::Eight, &data);
        let got = read_png(&dir.join("a.png")).unwrap();
        assert_eq!((got.width, got.height), (2, 2));
        assert_eq!(got.rgb, [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13]);
    }

    #[test]
    fn a_file_that_is_not_a_png_is_none() {
        let dir = temp_dir("pic-junk");
        fs::write(dir.join("junk.png"), b"not a picture at all").unwrap();
        fs::write(dir.join("empty.png"), b"").unwrap();
        assert!(read_png(&dir.join("junk.png")).is_none());
        assert!(read_png(&dir.join("empty.png")).is_none());
        assert!(read_png(&dir.join("missing.png")).is_none());
    }

    #[test]
    fn a_truncated_png_is_none() {
        let dir = temp_dir("pic-cut-short");
        write_png_new(&dir.join("whole.png"), &lit_in(20, 20, (1, 1, 5, 5))).unwrap();
        let bytes = fs::read(dir.join("whole.png")).unwrap();
        fs::write(dir.join("short.png"), &bytes[..bytes.len() / 2]).unwrap();
        assert!(read_png(&dir.join("short.png")).is_none());
    }

    #[test]
    fn an_existing_picture_is_not_replaced() {
        let dir = temp_dir("pic-exists");
        let path = dir.join("label.png");
        fs::write(&path, b"first").unwrap();
        assert!(write_png_new(&path, &plain(2, 2, [1, 2, 3])).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"first");
    }

    #[test]
    fn pixels_that_do_not_make_the_picture_are_not_written() {
        let dir = temp_dir("pic-wrong");
        let picture = Picture { width: 2, height: 2, rgb: vec![0; 11] };
        assert!(write_png_new(&dir.join("x.png"), &picture).is_err());
        assert!(!dir.join("x.png").exists());
    }

    #[test]
    fn a_written_picture_reads_back_pixel_for_pixel() {
        let dir = temp_dir("pic-roundtrip");
        let rgb: Vec<u8> = (0..7 * 5 * 3).map(|i| (i * 7 % 256) as u8).collect();
        let picture = Picture { width: 7, height: 5, rgb };
        write_png_new(&dir.join("p.png"), &picture).unwrap();
        assert_eq!(read_png(&dir.join("p.png")).unwrap(), picture);
    }
}
