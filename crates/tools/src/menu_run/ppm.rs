//! A session's pictures (agent mode step 4, pull request 2, Task 3): the driver writes each screenshot as a binary
//! PPM, and this turns the folder's PPMs into PNGs, in full size and half size, and removes the PPMs. The driver runs
//! a disc's own program, so the folder is not trusted: every entry is taken by its name from a listing, read only
//! through `read_plain` and never followed out of the folder. Nothing here fails and nothing prints a name.

use std::fs;
use std::io;
use std::path::Path;

use lazymkv_platform::{read_plain, PLAIN_MORE_THAN_ONE_LINK, PLAIN_TOO_LARGE};

use super::PICTURES_MAX;
use crate::menu_build::picture::{write_png_new, Picture};

/// A PPM's largest width or height.
const SIDE_MAX: u64 = 4096;
/// The most bytes of one PPM that are read: the largest picture and room for its header.
const PPM_MAX_BYTES: u64 = 4096 * 4096 * 3 + 64;

/// The picture a binary PPM holds: `P6`, white space, the width, white space, the height, white space, `255`, one
/// white space byte, then exactly `width * height * 3` bytes; a side is 1 to 4,096. Err is a fixed word.
pub fn read_ppm(bytes: &[u8]) -> Result<Picture, &'static str> {
    let rest = bytes.strip_prefix(b"P6").ok_or("not a P6 picture")?;
    let (width, rest) = header_field(rest).ok_or("not a P6 header")?;
    let (height, rest) = header_field(rest).ok_or("not a P6 header")?;
    let (depth, rest) = header_field(rest).ok_or("not a P6 header")?;
    if depth != 255 {
        return Err("the depth is not 255");
    }
    // Exactly one white space byte ends the header.
    let body = match rest.split_first() {
        Some((byte, body)) if is_white_space(*byte) => body,
        _ => return Err("not a P6 header"),
    };
    if !(1..=SIDE_MAX).contains(&width) || !(1..=SIDE_MAX).contains(&height) {
        return Err("a side is out of range");
    }
    if body.len() as u64 != width * height * 3 {
        return Err("the pixel bytes do not fit the size");
    }
    Ok(Picture { width: width as u32, height: height as u32, rgb: body.to_vec() })
}

/// The white space of a PPM header.
fn is_white_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

/// One header number after at least one white space byte: one to eight digits. Gives the number and what follows it.
fn header_field(bytes: &[u8]) -> Option<(u64, &[u8])> {
    let digits_at = bytes.iter().take_while(|byte| is_white_space(**byte)).count();
    if digits_at == 0 {
        return None;
    }
    let after = &bytes[digits_at..];
    let digits = after.iter().take_while(|byte| byte.is_ascii_digit()).count();
    if !(1..=8).contains(&digits) {
        return None;
    }
    let number = std::str::from_utf8(&after[..digits]).ok()?.parse().ok()?;
    Some((number, &after[digits..]))
}

/// The reason for a folder, or a listing, that could not be read.
const CANNOT_LIST: &str = "cannot list the folder";

/// Every second pixel of every second row, from the first: the size is `((w + 1) / 2, (h + 1) / 2)`. A picture whose
/// `rgb` is not `width * height * 3` bytes (one that `read_ppm` never gives) has no pixels to take, and the result is
/// an empty picture of size 0 x 0.
pub fn half(picture: &Picture) -> Picture {
    let (width, height) = (picture.width as usize, picture.height as usize);
    if width.checked_mul(height).and_then(|pixels| pixels.checked_mul(3)) != Some(picture.rgb.len()) {
        return Picture { width: 0, height: 0, rgb: Vec::new() };
    }
    let (half_width, half_height) = (width.div_ceil(2), height.div_ceil(2));
    let mut rgb = Vec::with_capacity(half_width * half_height * 3);
    for row in (0..height).step_by(2) {
        for column in (0..width).step_by(2) {
            let at = (row * width + column) * 3;
            rgb.extend_from_slice(&picture.rgb[at..at + 3]);
        }
    }
    Picture { width: half_width as u32, height: half_height as u32, rgb }
}

/// With `keep`, turns the folder's `STEM.ppm` entries (a shot name: one or two lower-case letters and one to three
/// digits) into `STEM.png` and `STEM_half.png` and removes each PPM; any other `.ppm` is not touched and not reported.
/// With `keep` false (ST-11, a replay keeps no pictures) it only removes, and takes every entry whose name ends in
/// `.ppm` (exactly those four lower-case bytes), whatever its stem, the empty one included. At most `PICTURES_MAX`
/// entries are taken, in name order; the rest are skipped as `too many pictures`.
/// Returns the stems done (converted, or removed without `keep`) and, for every entry left as it was, its file name
/// and a fixed reason: `not a plain file`, `more than one link`, `too large`, `not a picture`, `output exists`,
/// `cannot write` or `too many pictures`. Every error of `read_plain` other than the size limit and the second link (a
/// missing file, no permission, a failed open) is reported as `not a plain file`. A folder that cannot be listed gives
/// the one entry `.` with `cannot list the folder`, and so does a listing in which any entry failed to read (once,
/// however many failed). It never fails and never follows a link out of the folder.
pub fn convert_pictures(folder: &Path, keep: bool) -> (Vec<String>, Vec<(String, &'static str)>) {
    let Ok(listing) = fs::read_dir(folder) else {
        return (Vec::new(), vec![(".".to_string(), CANNOT_LIST)]);
    };
    let mut names = Vec::new();
    let mut unreadable = false;
    for entry in listing {
        match entry {
            Ok(entry) => names.extend(entry.file_name().into_string().ok()),
            Err(_) => unreadable = true,
        }
    }
    names.retain(|name| name.strip_suffix(".ppm").is_some_and(|stem| !keep || shot_name(stem)));
    names.sort();
    let (mut done, mut skipped) = (Vec::new(), Vec::new());
    if unreadable {
        skipped.push((".".to_string(), CANNOT_LIST));
    }
    for (index, name) in names.into_iter().enumerate() {
        if index >= PICTURES_MAX {
            skipped.push((name, "too many pictures"));
            continue;
        }
        let stem = name.strip_suffix(".ppm").unwrap_or(&name).to_string();
        match convert_one(folder, &stem, keep) {
            Ok(()) => done.push(stem),
            Err(reason) => skipped.push((name, reason)),
        }
    }
    (done, skipped)
}

/// True for a shot name: one or two lower-case letters and one to three digits.
fn shot_name(stem: &str) -> bool {
    let letters = stem.bytes().take_while(u8::is_ascii_lowercase).count();
    let digits = stem.len() - letters;
    let digits_only = stem[letters..].bytes().all(|byte| byte.is_ascii_digit());
    (1..=2).contains(&letters) && (1..=3).contains(&digits) && digits_only
}

/// The fixed reason for a refused read of a PPM.
fn read_reason(error: &io::Error) -> &'static str {
    match error.to_string().as_str() {
        PLAIN_MORE_THAN_ONE_LINK => "more than one link",
        PLAIN_TOO_LARGE => "too large",
        _ => "not a plain file",
    }
}

/// True when anything at all, even a broken link, is at `path`.
fn present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// One entry: `STEM.ppm` becomes `STEM.png` and `STEM_half.png` (with `keep`) and is removed. On Err the entry is left
/// as it was and no output made for it stays; the word is the reason.
fn convert_one(folder: &Path, stem: &str, keep: bool) -> Result<(), &'static str> {
    let ppm = folder.join(format!("{stem}.ppm"));
    if !keep {
        // The entry is looked at without following a link, and only a plain file is removed.
        let plain = fs::symlink_metadata(&ppm).is_ok_and(|meta| meta.file_type().is_file());
        return if plain && fs::remove_file(&ppm).is_ok() { Ok(()) } else { Err("not a plain file") };
    }
    let bytes = read_plain(&ppm, PPM_MAX_BYTES).map_err(|error| read_reason(&error))?;
    let picture = read_ppm(&bytes).map_err(|_| "not a picture")?;
    let outputs = [folder.join(format!("{stem}.png")), folder.join(format!("{stem}_half.png"))];
    if outputs.iter().any(|output| present(output)) {
        return Err("output exists");
    }
    let mut made = Vec::new();
    let mut written = Ok(());
    for (output, shown) in outputs.iter().zip([&picture, &half(&picture)]) {
        match write_png_new(output, shown) {
            Ok(()) => made.push(output),
            Err(error) => {
                let exists = error.kind() == io::ErrorKind::AlreadyExists;
                written = Err(if exists { "output exists" } else { "cannot write" });
                break;
            }
        }
    }
    if written.is_ok() && fs::remove_file(&ppm).is_err() {
        written = Err("cannot write");
    }
    if written.is_err() {
        for output in made {
            let _ = fs::remove_file(output);
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_run::PICTURES_MAX;
    use crate::testutil::link_file;
    use lazymkv_core::testsupport::{Scratch, ScratchExt};
    use std::fs;

    /// The PPM of a `width` x `height` picture whose bytes count up.
    fn ppm(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = format!("P6\n{width} {height}\n255\n").into_bytes();
        bytes.extend((0..width * height * 3).map(|n| (n % 251) as u8));
        bytes
    }

    #[test]
    fn a_picture_reads_and_halves() {
        let bytes = b"P6\n3 2\n255\n\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12";
        let p = read_ppm(bytes).unwrap();
        assert_eq!((p.width, p.height), (3, 2));
        let h = half(&p);
        assert_eq!((h.width, h.height, h.rgb), (2, 1, vec![1, 2, 3, 7, 8, 9]));
        let odd = read_ppm(&ppm(5, 3)).unwrap();
        let small = half(&odd);
        assert_eq!((small.width, small.height, small.rgb.len()), (3, 2, 18));
        // The second row of the half is the third row of the whole: row 2, columns 0, 2 and 4.
        let at = |x: usize, y: usize| odd.rgb[(y * 5 + x) * 3..(y * 5 + x) * 3 + 3].to_vec();
        assert_eq!(small.rgb[9..12], at(0, 2)[..]);
        assert_eq!(small.rgb[15..18], at(4, 2)[..]);
        let one = read_ppm(&ppm(1, 1)).unwrap();
        assert_eq!((half(&one).width, half(&one).height), (1, 1));
    }

    #[test]
    fn white_space_between_the_header_fields_may_vary() {
        let p = read_ppm(b"P6 \t1\r\n1 255 \x09\x08\x07").unwrap();
        assert_eq!((p.width, p.height, p.rgb), (1, 1, vec![9, 8, 7]));
    }

    #[test]
    fn a_header_of_5000_pixels_a_short_body_or_another_depth_is_refused() {
        assert!(read_ppm(b"P6\n5000 1\n255\n").is_err());
        assert!(read_ppm(b"P6\n1 5000\n255\n").is_err());
        assert!(read_ppm(b"P6\n0 1\n255\n").is_err());
        assert!(read_ppm(b"P6\n2 1\n255\n\x01\x02\x03\x04\x05").is_err());
        assert!(read_ppm(b"P6\n1 1\n255\n\x01\x02\x03\x04").is_err());
        assert!(read_ppm(b"P6\n1 1\n65535\n\x01\x02\x03\x04\x05\x06").is_err());
        assert!(read_ppm(b"P6\n1 1\n2550\n\x01\x02\x03").is_err());
        assert!(read_ppm(b"P5\n1 1\n255\n\x01").is_err());
        assert!(read_ppm(b"P6\n1 1\n255").is_err());
        assert!(read_ppm(b"P6\n-1 1\n255\n\x01\x02\x03").is_err());
        assert!(read_ppm(b"P6\n# a comment\n1 1\n255\n\x01\x02\x03").is_err());
        assert!(read_ppm(b"P6\n123456789 1\n255\n").is_err());
        assert!(read_ppm(b"").is_err());
        assert!(read_ppm(&ppm(4096, 1)).is_ok());
    }

    #[test]
    fn a_folder_is_converted_and_the_ppm_removed() {
        let scratch = Scratch::new("ppm-convert");
        scratch.write("s/a1.ppm", ppm(3, 2));
        scratch.write("s/bc12.ppm", ppm(2, 2));
        scratch.write("s/log.txt", "kept");
        let (done, skipped) = convert_pictures(&scratch.0.join("s"), true);
        assert_eq!(done, ["a1", "bc12"]);
        assert!(skipped.is_empty(), "{skipped:?}");
        let s = scratch.0.join("s");
        assert!(!s.join("a1.ppm").exists() && !s.join("bc12.ppm").exists());
        let full = crate::menu_build::picture::read_png(&s.join("a1.png")).unwrap();
        assert_eq!((full.width, full.height), (3, 2));
        assert_eq!(full.rgb, read_ppm(&ppm(3, 2)).unwrap().rgb);
        let small = crate::menu_build::picture::read_png(&s.join("a1_half.png")).unwrap();
        assert_eq!((small.width, small.height), (2, 1));
        assert!(s.join("bc12.png").exists() && s.join("bc12_half.png").exists());
        assert_eq!(fs::read_to_string(s.join("log.txt")).unwrap(), "kept");
    }

    #[test]
    fn without_keep_the_ppm_is_removed_and_nothing_written() {
        let scratch = Scratch::new("ppm-nokeep");
        scratch.write("s/a1.ppm", ppm(3, 2));
        scratch.write("s/b2.ppm", "not a picture at all");
        let (done, skipped) = convert_pictures(&scratch.0.join("s"), false);
        assert_eq!(done, ["a1", "b2"]);
        assert!(skipped.is_empty());
        let left: Vec<String> = fs::read_dir(scratch.0.join("s"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into())
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }

    #[test]
    fn a_picture_that_is_not_a_picture_is_left_with_its_reason() {
        let scratch = Scratch::new("ppm-bad");
        scratch.write("s/a1.ppm", "P6\n1 1\n255\n");
        scratch.write("s/a2.ppm", ppm(1, 1));
        let (done, skipped) = convert_pictures(&scratch.0.join("s"), true);
        assert_eq!(done, ["a2"]);
        assert_eq!(skipped, [("a1.ppm".to_string(), "not a picture")]);
        assert!(scratch.0.join("s/a1.ppm").exists() && !scratch.0.join("s/a1.png").exists());
    }

    #[test]
    fn a_picture_that_is_a_link_or_whose_output_exists_is_skipped_with_its_reason() {
        let scratch = Scratch::new("ppm-skips");
        scratch.write("outside/real.ppm", ppm(1, 1));
        scratch.write("s/b1.ppm", ppm(1, 1));
        scratch.write("s/b1.png", "already here");
        scratch.write("s/c1.ppm", ppm(1, 1));
        scratch.write("s/c1_half.png", "already here");
        scratch.write("s/d1.ppm", ppm(1, 1));
        fs::hard_link(scratch.0.join("s/d1.ppm"), scratch.0.join("outside/second")).unwrap();
        scratch.write("s/e1.ppm", vec![0u8; PPM_MAX_BYTES as usize + 1]);
        fs::create_dir_all(scratch.0.join("s/f1.ppm")).unwrap();
        let linked = link_file(&scratch.0.join("outside/real.ppm"), &scratch.0.join("s/a1.ppm"));
        let (done, skipped) = convert_pictures(&scratch.0.join("s"), true);
        assert!(done.is_empty(), "{done:?}");
        let reason = |name: &str| skipped.iter().find(|(n, _)| n == name).map(|(_, r)| *r);
        assert_eq!(reason("b1.ppm"), Some("output exists"));
        assert_eq!(reason("c1.ppm"), Some("output exists"));
        assert_eq!(reason("d1.ppm"), Some("more than one link"));
        assert_eq!(reason("e1.ppm"), Some("too large"));
        assert_eq!(reason("f1.ppm"), Some("not a plain file"));
        if linked {
            assert_eq!(reason("a1.ppm"), Some("not a plain file"));
            assert!(scratch.0.join("outside/real.ppm").exists());
            assert!(!scratch.0.join("s/a1.png").exists());
        }
        // Nothing was replaced, and nothing was written where an output was in the way.
        assert_eq!(fs::read_to_string(scratch.0.join("s/b1.png")).unwrap(), "already here");
        assert!(!scratch.0.join("s/c1.png").exists(), "a half-done conversion was left");
        assert!(scratch.0.join("s/b1.ppm").exists() && scratch.0.join("s/c1.ppm").exists());
    }

    #[test]
    fn a_name_that_is_no_shot_name_is_left_alone() {
        let scratch = Scratch::new("ppm-names");
        let names = ["frame.ppm", "A1.ppm", "abc1.ppm", "a1234.ppm", "1.ppm", "a.ppm", "b1.PPM", ".ppm", "a1.ppm.bak"];
        for name in names {
            scratch.write(&format!("s/{name}"), ppm(1, 1));
        }
        let (done, skipped) = convert_pictures(&scratch.0.join("s"), true);
        assert!(done.is_empty() && skipped.is_empty(), "{done:?} {skipped:?}");
        assert_eq!(fs::read_dir(scratch.0.join("s")).unwrap().count(), 9);
    }

    #[test]
    fn without_keep_a_picture_under_any_name_is_removed() {
        let scratch = Scratch::new("ppm-nokeep-names");
        let plain = ["A1.ppm", "abc1.ppm", "a1234.ppm", "1.ppm", "a.ppm", ".ppm"];
        for name in plain {
            scratch.write(&format!("s/{name}"), ppm(1, 1));
        }
        // One of them is no picture at all. (No `a1.ppm`: on a case-insensitive disk it would be `A1.ppm`.)
        scratch.write("s/frame.ppm", "not a picture at all");
        let others = ["b1.PPM", "a1.ppm.bak", "log.txt"];
        for name in others {
            scratch.write(&format!("s/{name}"), format!("kept {name}"));
        }
        fs::create_dir_all(scratch.0.join("s/g.ppm")).unwrap();
        scratch.write("outside/real.ppm", ppm(1, 1));
        let linked = link_file(&scratch.0.join("outside/real.ppm"), &scratch.0.join("s/link.ppm"));
        let s = scratch.0.join("s");
        let (done, skipped) = convert_pictures(&s, false);
        assert_eq!(done, ["", "1", "A1", "a", "a1234", "abc1", "frame"]);
        for name in plain.iter().chain(&["frame.ppm"]) {
            assert!(!s.join(name).exists(), "{name} was left");
        }
        for name in others {
            assert_eq!(fs::read_to_string(s.join(name)).unwrap(), format!("kept {name}"));
        }
        assert!(s.join("g.ppm").is_dir());
        let mut expected = vec![("g.ppm".to_string(), "not a plain file")];
        if linked {
            assert!(fs::symlink_metadata(s.join("link.ppm")).unwrap().file_type().is_symlink());
            assert!(scratch.0.join("outside/real.ppm").exists());
            expected.push(("link.ppm".to_string(), "not a plain file"));
        }
        assert_eq!(skipped, expected);
        let names: Vec<String> =
            fs::read_dir(&s).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into()).collect();
        assert!(!names.iter().any(|name| name.ends_with(".png")), "{names:?}");
    }

    #[test]
    fn the_501st_picture_is_skipped() {
        let scratch = Scratch::new("ppm-many");
        for n in 0..=PICTURES_MAX {
            scratch.write(&format!("s/a{:03}.ppm", n), ppm(1, 1));
        }
        let (done, skipped) = convert_pictures(&scratch.0.join("s"), false);
        assert_eq!(done.len(), PICTURES_MAX);
        assert_eq!(skipped, [(format!("a{PICTURES_MAX}.ppm"), "too many pictures")]);
        assert!(scratch.0.join(format!("s/a{PICTURES_MAX}.ppm")).exists());
    }

    #[test]
    fn a_folder_that_is_not_there_gives_one_skip_and_no_failure() {
        let scratch = Scratch::new("ppm-nofolder");
        let (done, skipped) = convert_pictures(&scratch.0.join("absent"), true);
        assert!(done.is_empty());
        assert_eq!(skipped, [(".".to_string(), "cannot list the folder")]);
        // A path that is a file is no folder either.
        scratch.write("afile", "x");
        let (done, skipped) = convert_pictures(&scratch.0.join("afile"), false);
        assert!(done.is_empty());
        assert_eq!(skipped, [(".".to_string(), "cannot list the folder")]);
    }

    #[test]
    fn a_picture_whose_pixels_do_not_fit_its_size_halves_to_nothing() {
        let short = Picture { width: 4, height: 4, rgb: vec![1; 10] };
        let none = half(&short);
        assert_eq!((none.width, none.height, none.rgb.len()), (0, 0, 0));
        let long = Picture { width: 1, height: 1, rgb: vec![1; 4] };
        assert_eq!(half(&long).width, 0);
        let huge = Picture { width: u32::MAX, height: u32::MAX, rgb: vec![1; 3] };
        assert_eq!(half(&huge).height, 0);
    }

    #[test]
    fn an_output_that_is_a_link_is_never_written_through() {
        let scratch = Scratch::new("ppm-outlinks");
        scratch.write("outside/target", "unchanged");
        scratch.write("s/g1.ppm", ppm(1, 1));
        scratch.write("s/h1.ppm", ppm(1, 1));
        let to_target = link_file(&scratch.0.join("outside/target"), &scratch.0.join("s/g1.png"));
        let to_absent = link_file(&scratch.0.join("outside/absent"), &scratch.0.join("s/h1_half.png"));
        if !to_target || !to_absent {
            return;
        }
        let (done, skipped) = convert_pictures(&scratch.0.join("s"), true);
        assert!(done.is_empty(), "{done:?}");
        assert_eq!(skipped, [("g1.ppm".to_string(), "output exists"), ("h1.ppm".to_string(), "output exists")]);
        assert_eq!(fs::read_to_string(scratch.0.join("outside/target")).unwrap(), "unchanged");
        assert!(fs::symlink_metadata(scratch.0.join("outside/absent")).is_err(), "written through a link");
        assert!(!scratch.0.join("s/g1_half.png").exists() && !scratch.0.join("s/h1.png").exists());
        assert!(scratch.0.join("s/g1.ppm").exists() && scratch.0.join("s/h1.ppm").exists());
    }
}
