//! The reader's work folder (agent mode step 5, Task 7): what the reader agent is started in. It holds the reader's
//! brief, the ids of the frames in their order, and two pictures an id, each decoded and written new, never copied as
//! bytes. No error text holds a path, a label or anything an agent wrote.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

use crate::menu_build::picture::{read_png, write_png_new};
use crate::menu_build::Frame;
use crate::menu_run::briefs::READER;
use crate::menu_run::ppm::half;

/// The brief's name in the work folder.
const BRIEF_FILE: &str = "BRIEF.md";
/// The list of ids, one a line, in the work folder.
const IDS_FILE: &str = "ids.txt";
/// The pictures' folder in the work folder.
const SHOTS_DIR: &str = "shots";

/// Whether `id` can be a file name's stem: not empty, not `.` or `..`, holding no path separator, colon or NUL, and
/// not a Windows device name.
fn id_is_a_name(id: &str) -> bool {
    !(id.is_empty() || id == "." || id == ".." || id.contains(['/', '\\', ':', '\0']) || device_name(id))
}

/// Whether Windows takes a file named `id` (with any extension) for a device: its name up to the first dot, without
/// the dots and spaces Windows drops at its end, is `CON`, `PRN`, `AUX`, `NUL`, `COM0` to `COM9` or `LPT0` to `LPT9`,
/// letters folded. Refused on every system, so that a run behaves the same everywhere.
fn device_name(id: &str) -> bool {
    let stem = id.split('.').next().unwrap_or_default().trim_end_matches([' ', '.']).to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|digit| digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit())
    };
    ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT")
}

fn refused(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, reason)
}

/// Makes `work` new: `BRIEF.md`, `ids.txt` (one id a line, in the frames' order) and, for each frame,
/// `shots/<id>.png` and `shots/<id>_half.png`. Each picture is decoded and written new, the half with `half`. An id
/// that is empty, is `.` or `..`, holds a path separator, a colon or a NUL, or is a Windows device name, and a second
/// frame with an id already seen, are `InvalidInput` before anything is made. An existing `work` is an error and is
/// left alone; a frame that no longer reads is an error, and on any failure after `work` was made `work` is removed
/// whole (SA-8).
pub fn prepare_reader(work: &Path, frames: &[Frame]) -> io::Result<()> {
    let mut seen = BTreeSet::new();
    for frame in frames {
        if !id_is_a_name(&frame.id) {
            return Err(refused("a frame id is not a file name"));
        }
        if !seen.insert(frame.id.as_str()) {
            return Err(refused("two frames have the same id"));
        }
    }
    fs::create_dir(work)?;
    let made = fill(work, frames);
    if made.is_err() {
        let _ = fs::remove_dir_all(work);
    }
    made
}

/// The contents of a work folder that `prepare_reader` just made.
fn fill(work: &Path, frames: &[Frame]) -> io::Result<()> {
    fs::write(work.join(BRIEF_FILE), READER)?;
    let ids: String = frames.iter().map(|frame| format!("{}\n", frame.id)).collect();
    fs::write(work.join(IDS_FILE), ids)?;
    let shots = work.join(SHOTS_DIR);
    fs::create_dir(&shots)?;
    for frame in frames {
        let picture = read_png(&frame.png).ok_or_else(|| io::Error::other("a frame picture does not read"))?;
        write_png_new(&shots.join(format!("{}.png", frame.id)), &picture)?;
        write_png_new(&shots.join(format!("{}_half.png", frame.id)), &half(&picture))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu_build::picture::Picture;
    use lazymkv_core::testsupport::Scratch;

    fn picture(width: u32, height: u32) -> Picture {
        Picture { width, height, rgb: (0..width * height * 3).map(|i| (i % 251) as u8).collect() }
    }

    fn frame(scratch: &Scratch, id: &str, width: u32, height: u32) -> Frame {
        let png = scratch.0.join(format!("{id}-source.png"));
        write_png_new(&png, &picture(width, height)).unwrap();
        Frame { id: id.to_string(), png }
    }

    fn size_of(path: &Path) -> (u32, u32) {
        let picture = read_png(path).unwrap();
        (picture.width, picture.height)
    }

    #[test]
    fn the_readers_folder_holds_the_brief_the_ids_and_two_pictures_an_id() {
        let scratch = Scratch::new("reader-folder");
        let frames = vec![frame(&scratch, "c003", 4, 2), frame(&scratch, "c001", 3, 3)];
        let work = scratch.0.join("work");
        prepare_reader(&work, &frames).unwrap();
        assert_eq!(fs::read_to_string(work.join("ids.txt")).unwrap(), "c003\nc001\n");
        assert_eq!(size_of(&work.join("shots/c003.png")), (4, 2));
        assert_eq!(size_of(&work.join("shots/c003_half.png")), (2, 1));
        assert_eq!(size_of(&work.join("shots/c001_half.png")), (2, 2));
        assert_eq!(read_png(&work.join("shots/c003.png")).unwrap(), picture(4, 2));
        assert_eq!(fs::read_to_string(work.join("BRIEF.md")).unwrap(), READER);
    }

    #[test]
    fn an_existing_work_folder_is_refused_and_left_alone() {
        let scratch = Scratch::new("reader-exists");
        let frames = vec![frame(&scratch, "c001", 2, 2)];
        let work = scratch.0.join("work");
        fs::create_dir(&work).unwrap();
        fs::write(work.join("keep.txt"), "kept").unwrap();
        assert!(prepare_reader(&work, &frames).is_err());
        assert_eq!(fs::read_to_string(work.join("keep.txt")).unwrap(), "kept");
        assert_eq!(fs::read_dir(&work).unwrap().count(), 1);
    }

    #[test]
    fn a_frame_that_does_not_read_fails_and_leaves_no_folder() {
        let scratch = Scratch::new("reader-unreadable");
        let good = frame(&scratch, "c001", 2, 2);
        let bad = Frame { id: "c002".to_string(), png: scratch.0.join("missing.png") };
        let work = scratch.0.join("work");
        assert!(prepare_reader(&work, &[good, bad]).is_err());
        assert!(!work.exists());
    }

    #[test]
    fn an_id_that_is_a_windows_device_name_is_refused_on_every_system() {
        let scratch = Scratch::new("reader-device");
        let source = frame(&scratch, "c001", 2, 2);
        let names = ["CON", "prn", "Aux", "nul", "COM0", "com9", "LPT1", "lpt0", "NUL.png", "con.x.y", "AUX.", "nul "];
        for id in names.into_iter().chain(["PRN . "]) {
            let work = scratch.0.join("work");
            let odd = Frame { id: id.to_string(), png: source.png.clone() };
            let error = prepare_reader(&work, &[odd]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "{id}");
            assert!(!work.exists(), "{id}");
        }
        for id in ["CONX", "COM", "COM10", "LPTA", "xnul", "nul_x", "c001"] {
            let work = scratch.0.join(format!("work-{}", id.len()));
            let _ = fs::remove_dir_all(&work);
            let fine = Frame { id: id.to_string(), png: source.png.clone() };
            prepare_reader(&work, &[fine]).unwrap_or_else(|error| panic!("{id}: {error}"));
            fs::remove_dir_all(&work).unwrap();
        }
    }

    #[test]
    fn an_id_that_is_not_a_file_name_and_a_repeated_id_are_refused_before_anything_is_made() {
        let scratch = Scratch::new("reader-ids");
        let source = frame(&scratch, "c001", 2, 2);
        for id in ["", ".", "..", "a/b", "a\\b", "a:b", "a\0b"] {
            let work = scratch.0.join("work");
            let odd = Frame { id: id.to_string(), png: source.png.clone() };
            let error = prepare_reader(&work, &[odd]).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
            assert!(!work.exists());
        }
        let work = scratch.0.join("work");
        let error = prepare_reader(&work, &[source.clone(), source]).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(!work.exists());
    }
}
