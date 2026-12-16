//! The worker's frame form over made-up pictures (agent mode, MB-8). Every picture is drawn here from flat colours and
//! bars; no test asserts recognised text and no font is used.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use lazymkv_ocr::frame::{luma, main_with, FRAMES_MAX, USAGE};
use serde_json::Value;

/// A fresh, empty folder under the system temporary folder for one test.
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lazymkv-ocr-frame-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A PNG of `width` x `height` in `color` and `depth`, every sample of a row a bar: dark left half, light right half.
fn picture(width: u32, height: u32, color: png::ColorType, depth: png::BitDepth) -> Vec<u8> {
    let channels = color.samples();
    let bytes_per_sample = if depth == png::BitDepth::Sixteen { 2 } else { 1 };
    let mut data = Vec::new();
    for _ in 0..height {
        for x in 0..width {
            let value = if x < width / 2 { 20u8 } else { 230u8 };
            for _ in 0..channels * bytes_per_sample {
                data.push(value);
            }
        }
    }
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        encoder.write_header().unwrap().write_image_data(&data).unwrap();
    }
    bytes
}

fn rgb(width: u32, height: u32) -> Vec<u8> {
    picture(width, height, png::ColorType::Rgb, png::BitDepth::Eight)
}

fn args(list: &Path, out: &Path) -> Vec<String> {
    ["--list", list.to_str().unwrap(), "--out", out.to_str().unwrap()].map(String::from).to_vec()
}

fn json_lines(path: &Path) -> Vec<Value> {
    fs::read_to_string(path).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn run(list: &[&Path], dir: &Path) -> (i32, String, PathBuf) {
    let list_file = dir.join("list.txt");
    let text: Vec<String> = list.iter().map(|p| p.to_str().unwrap().to_string()).collect();
    fs::write(&list_file, text.join("\n")).unwrap();
    let out = dir.join("lines.jsonl");
    let mut err = Vec::new();
    let code = main_with(&args(&list_file, &out), &mut err);
    (code, String::from_utf8(err).unwrap(), out)
}

#[test]
fn luma_is_the_trials_weighting() {
    assert_eq!([[255, 255, 255], [0, 0, 0], [255, 0, 0], [0, 255, 0], [0, 0, 255]].map(luma), [255, 0, 76, 150, 29]);
}

#[test]
fn the_frame_form_writes_one_line_a_listed_file_in_the_lists_order() {
    let dir = scratch("order");
    let (a, b, missing) = (dir.join("a.png"), dir.join("b.png"), dir.join("missing.png"));
    fs::write(&a, rgb(64, 32)).unwrap();
    fs::write(&b, picture(32, 32, png::ColorType::Rgba, png::BitDepth::Eight)).unwrap();
    let (code, err, out) = run(&[&a, &missing, &b], &dir);
    assert_eq!(code, 0);
    let lines = json_lines(&out);
    assert_eq!(lines.len(), 3);
    assert!(lines[0]["luma"].is_array() && lines[0]["inverted"].is_array() && lines[0].get("error").is_none());
    assert_eq!(lines[0]["file"], a.to_str().unwrap());
    assert_eq!(lines[1]["error"], "unreadable");
    assert!(lines[2]["luma"].is_array());
    assert!(err.is_empty());
}

#[test]
fn a_grey_png_is_an_error_line_and_not_a_failure() {
    let dir = scratch("grey");
    let grey = dir.join("grey.png");
    fs::write(&grey, picture(16, 16, png::ColorType::Grayscale, png::BitDepth::Eight)).unwrap();
    let sixteen = dir.join("sixteen.png");
    fs::write(&sixteen, picture(16, 16, png::ColorType::Rgb, png::BitDepth::Sixteen)).unwrap();
    let text = dir.join("text.png");
    fs::write(&text, b"this is not a picture").unwrap();
    let (code, err, out) = run(&[&grey, &sixteen, &text], &dir);
    assert_eq!(code, 0);
    let lines = json_lines(&out);
    assert_eq!(lines[0]["error"], "not an 8-bit colour picture");
    assert_eq!(lines[1]["error"], "not an 8-bit colour picture");
    assert_eq!(lines[2]["error"], "not a png");
    assert!(err.is_empty());
}

#[test]
fn an_indexed_png_is_not_an_8_bit_colour_picture() {
    let dir = scratch("indexed");
    let indexed = dir.join("indexed.png");
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 8, 4);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(vec![20, 20, 20, 230, 230, 230]);
        let data: Vec<u8> = (0..8 * 4).map(|at| u8::from(at % 8 >= 4)).collect();
        encoder.write_header().unwrap().write_image_data(&data).unwrap();
    }
    fs::write(&indexed, bytes).unwrap();
    let (code, err, out) = run(&[&indexed], &dir);
    assert_eq!(code, 0);
    assert_eq!(json_lines(&out)[0]["error"], "not an 8-bit colour picture");
    assert!(err.is_empty());
}

#[cfg(unix)]
#[test]
fn a_listed_link_is_unreadable() {
    let dir = scratch("link");
    let (real, link) = (dir.join("real.png"), dir.join("link.png"));
    fs::write(&real, rgb(16, 8)).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let (code, _, out) = run(&[&link, &real], &dir);
    assert_eq!(code, 0);
    let lines = json_lines(&out);
    assert_eq!(lines[0]["error"], "unreadable");
    assert!(lines[1].get("error").is_none(), "the file itself reads");
}

#[test]
fn a_picture_of_4097_pixels_a_side_is_too_large() {
    let dir = scratch("large");
    let (wide, tall, fine) = (dir.join("wide.png"), dir.join("tall.png"), dir.join("fine.png"));
    fs::write(&wide, rgb(4097, 1)).unwrap();
    fs::write(&tall, rgb(1, 4097)).unwrap();
    fs::write(&fine, rgb(4096, 1)).unwrap();
    let (code, _, out) = run(&[&wide, &tall, &fine], &dir);
    assert_eq!(code, 0);
    let lines = json_lines(&out);
    assert_eq!(lines[0]["error"], "too large");
    assert_eq!(lines[1]["error"], "too large");
    assert!(lines[2].get("error").is_none(), "4096 a side is allowed");
}

#[test]
fn an_existing_out_file_is_refused_with_exit_3_and_left_alone() {
    let dir = scratch("exists");
    let a = dir.join("a.png");
    fs::write(&a, rgb(8, 8)).unwrap();
    let out = dir.join("lines.jsonl");
    fs::write(&out, "kept\n").unwrap();
    let (code, err, _) = run(&[&a], &dir);
    assert_eq!(code, 3);
    assert_eq!(err, "the out file exists\n");
    assert_eq!(fs::read_to_string(&out).unwrap(), "kept\n");
}

#[test]
fn a_list_of_1001_files_is_refused_with_exit_3() {
    let dir = scratch("many");
    let list = dir.join("list.txt");
    let text: String = (0..=FRAMES_MAX).map(|i| format!("f{i}.png\n")).collect();
    fs::write(&list, text).unwrap();
    let out = dir.join("lines.jsonl");
    let mut err = Vec::new();
    assert_eq!(main_with(&args(&list, &out), &mut err), 3);
    assert_eq!(String::from_utf8(err).unwrap(), "the list holds more than 1000 files\n");
    assert!(!out.exists());
}

#[test]
fn a_list_that_is_missing_is_refused_with_exit_3() {
    let dir = scratch("nolist");
    let mut err = Vec::new();
    assert_eq!(main_with(&args(&dir.join("none.txt"), &dir.join("o.jsonl")), &mut err), 3);
    assert_eq!(String::from_utf8(err).unwrap(), "the list cannot be read\n");
}

#[test]
fn a_missing_flag_is_exit_2_with_the_frame_usage() {
    for given in [vec![], vec!["--list", "a"], vec!["--out", "b"], vec!["--list", "a", "--out"], vec!["--list", "a", "--out", "b", "x"]] {
        let given: Vec<String> = given.into_iter().map(String::from).collect();
        let mut err = Vec::new();
        assert_eq!(main_with(&given, &mut err), 2, "{given:?}");
        assert_eq!(String::from_utf8(err).unwrap(), format!("{USAGE}\n"), "{given:?}");
    }
    assert_eq!(USAGE, "usage: lazymkv-ocr frame --list FILE --out FILE");
}

#[test]
fn every_other_command_line_goes_to_the_subtitle_form() {
    let output = Command::new(env!("CARGO_BIN_EXE_lazymkv-ocr")).arg("frames").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let err = String::from_utf8(output.stderr).unwrap();
    assert!(err.ends_with(&format!("{}\n", lazymkv_ocr::stream::USAGE)), "{err}");
    // The frame form through the built program: an argument fault gives the frame usage.
    let output = Command::new(env!("CARGO_BIN_EXE_lazymkv-ocr")).arg("frame").output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(String::from_utf8(output.stderr).unwrap(), format!("{USAGE}\n"));
}
