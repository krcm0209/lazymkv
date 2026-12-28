//! Pictures of what the app draws, for a person to look at.

use std::fs;
use std::path::{Path, PathBuf};

/// The folder the pictures go into, made when it is not there. None unless `LAZYMKV_PICTURES` names one.
pub fn folder() -> Option<PathBuf> {
    let folder = PathBuf::from(std::env::var_os("LAZYMKV_PICTURES")?);
    fs::create_dir_all(&folder).expect("the folder for the pictures");
    Some(folder)
}

/// Writes a picture as a BMP file of 24 bits a pixel. The pixels are red, green and blue, line by line from the top.
pub fn write(path: &Path, width: usize, pixels: &[[u8; 3]]) {
    let line_bytes = (width * 3).next_multiple_of(4);
    let height = pixels.len() / width;
    let bytes = line_bytes * height;
    let mut file = Vec::with_capacity(54 + bytes);
    file.extend(b"BM");
    // The file's size, nothing, where the pixels begin; then the second header with its own size, width and height.
    for field in [54 + bytes, 0, 54, 40, width, height] {
        file.extend((field as u32).to_le_bytes());
    }
    file.extend(1_u16.to_le_bytes()); // planes
    file.extend(24_u16.to_le_bytes()); // bits a pixel
    // Not compressed, the pixels' size, 72 dots an inch both ways, no table of colors.
    for field in [0, bytes, 2835, 2835, 0, 0] {
        file.extend((field as u32).to_le_bytes());
    }
    // From the last line to the first, blue before green before red, each line filled up to four bytes.
    for line in pixels.chunks_exact(width).rev() {
        let start = file.len();
        for [red, green, blue] in line {
            file.extend([*blue, *green, *red]);
        }
        file.resize(start + line_bytes, 0);
    }
    fs::write(path, file).expect("the picture is written");
}
