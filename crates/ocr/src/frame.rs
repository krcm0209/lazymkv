//! The worker's frame form `lazymkv-ocr frame --list FILE --out FILE` (agent mode, MB-8): reads the text lines of whole
//! menu frames, each in plain grey and in inverted grey, for the map builder's guard. Nothing is written to standard
//! output, and no recognised text to standard error. A listed file that cannot be read gives an `error` line with one
//! of the words `unreadable`, `not a png`, `not an 8-bit colour picture`, `too large` or `not recognised` (the
//! recogniser failed on it); the run goes on and exits 0.

use std::fs::OpenOptions;
use std::io::{BufWriter, Cursor, Read, Write};
use std::path::{Path, PathBuf};

use lazymkv_core::subtitle::bitmap::prepare::Grey;
use serde_json::json;

use crate::Ocr;

/// The frame form's command line. Def: MB-8.
pub const USAGE: &str = "usage: lazymkv-ocr frame --list FILE --out FILE";

/// The most files one list may name. Def: MB-8.
pub const FRAMES_MAX: usize = 1000;

/// The most bytes one listed file may hold. Def: MB-8.
pub const FRAME_MAX_BYTES: u64 = 64 * 1024 * 1024;

/// The most pixels a picture may have along a side.
const SIDE_MAX: u32 = 4096;

/// The grey of one RGB pixel, the trial's weighting `(299 r + 587 g + 114 b + 500) / 1000` in whole numbers.
/// Def: MB-8.
pub fn luma(rgb: [u8; 3]) -> u8 {
    ((299 * u32::from(rgb[0]) + 587 * u32::from(rgb[1]) + 114 * u32::from(rgb[2]) + 500) / 1000) as u8
}

/// Reads an 8-bit RGB or RGBA PNG as a grey picture by `luma`, an alpha channel dropped. The error is the word the
/// frame's line carries: `not a png`, `not an 8-bit colour picture` or `too large` (over 4,096 pixels a side).
/// Def: MB-8.
pub fn read_frame(bytes: &[u8]) -> Result<Grey, &'static str> {
    let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().map_err(|_| "not a png")?;
    let info = reader.info();
    let channels = match (info.color_type, info.bit_depth) {
        (png::ColorType::Rgb, png::BitDepth::Eight) => 3,
        (png::ColorType::Rgba, png::BitDepth::Eight) => 4,
        _ => return Err("not an 8-bit colour picture"),
    };
    if info.width > SIDE_MAX || info.height > SIDE_MAX {
        return Err("too large");
    }
    let size = reader.output_buffer_size().ok_or("too large")?;
    let mut data = vec![0u8; size];
    let frame = reader.next_frame(&mut data).map_err(|_| "not a png")?;
    if frame.color_type != reader.info().color_type || frame.bit_depth != png::BitDepth::Eight {
        return Err("not an 8-bit colour picture");
    }
    data.truncate(frame.buffer_size());
    let pixels = data.chunks_exact(channels).map(|p| luma([p[0], p[1], p[2]])).collect();
    Ok(Grey { width: frame.width, height: frame.height, pixels })
}

/// The frame form's two files, read from `--list` and `--out`.
struct FrameArgs {
    list: PathBuf,
    out: PathBuf,
}

/// Reads `--list FILE --out FILE` in either order, each once; anything else is a fault.
fn parse_args(args: &[String]) -> Option<FrameArgs> {
    let (mut list, mut out) = (None, None);
    let mut rest = args.iter();
    while let Some(flag) = rest.next() {
        let slot = match flag.as_str() {
            "--list" => &mut list,
            "--out" => &mut out,
            _ => return None,
        };
        if slot.is_some() {
            return None;
        }
        *slot = Some(PathBuf::from(rest.next()?));
    }
    Some(FrameArgs { list: list?, out: out? })
}

/// The bytes of a plain file of at most `FRAME_MAX_BYTES`, or None. A link is not followed: it is not a plain file.
fn read_listed(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > FRAME_MAX_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(FRAME_MAX_BYTES + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= FRAME_MAX_BYTES).then_some(bytes)
}

/// The two readings of one listed file, as its output line.
/// A frame the recogniser fails on is that frame's `not recognised` error line.
fn frame_line(ocr: &Ocr, file: &str) -> serde_json::Value {
    let grey = match read_listed(Path::new(file)) {
        None => return json!({ "file": file, "error": "unreadable" }),
        Some(bytes) => match read_frame(&bytes) {
            Ok(grey) => grey,
            Err(word) => return json!({ "file": file, "error": word }),
        },
    };
    let inverted = Grey { width: grey.width, height: grey.height, pixels: grey.pixels.iter().map(|p| 255 - p).collect() };
    match (ocr.detect(&grey), ocr.detect(&inverted)) {
        (Ok(plain), Ok(flipped)) => json!({ "file": file, "luma": plain.lines, "inverted": flipped.lines }),
        _ => json!({ "file": file, "error": "not recognised" }),
    }
}

/// The frame form's run (the arguments after the word `frame`): exit 0 when every listed file was tried, 2 with
/// `USAGE` on `err` for an argument fault, 3 with one fixed line for a refusal. Def: MB-8.
pub fn main_with(args: &[String], err: &mut dyn Write) -> i32 {
    let Some(args) = parse_args(args) else {
        let _ = writeln!(err, "{USAGE}");
        return 2;
    };
    let refuse = |err: &mut dyn Write, line: &str| {
        let _ = writeln!(err, "{line}");
        3
    };
    let Ok(text) = std::fs::read(&args.list).map_err(|_| ()).and_then(|b| String::from_utf8(b).map_err(|_| ())) else {
        return refuse(err, "the list cannot be read");
    };
    let files: Vec<&str> = text.lines().collect();
    if files.len() > FRAMES_MAX {
        return refuse(err, "the list holds more than 1000 files");
    }
    let out = match OpenOptions::new().write(true).create_new(true).open(&args.out) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return refuse(err, "the out file exists"),
        Err(_) => return refuse(err, "the out file cannot be written"),
    };
    let mut out = BufWriter::new(out);
    let Ok(ocr) = Ocr::load() else {
        return refuse(err, "the models did not load");
    };
    for file in files {
        let line = frame_line(&ocr, file);
        if writeln!(out, "{line}").is_err() {
            return refuse(err, "the out file cannot be written");
        }
    }
    match out.flush() {
        Ok(()) => 0,
        Err(_) => refuse(err, "the out file cannot be written"),
    }
}
