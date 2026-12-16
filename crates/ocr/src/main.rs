//! The lazymkv-ocr worker binary (design part 10.7, K2): reads one PGS or VobSub stream of an evidence.mks into the
//! OCR evidence files under `--out`, printing nothing on standard output; or, after the word `frame`, the text lines of
//! whole menu frames.

fn main() {
    let mut args = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.into_string() {
            Ok(arg) => args.push(arg),
            Err(_) => {
                eprint!("an argument is not valid Unicode\n{}\n", lazymkv_ocr::stream::USAGE);
                std::process::exit(2);
            }
        }
    }
    // The frame form (agent mode, MB-8) is taken by its first word; every other command line is the subtitle form's.
    if args.first().map(String::as_str) == Some("frame") {
        std::process::exit(lazymkv_ocr::frame::main_with(&args[1..], &mut std::io::stderr()));
    }
    std::process::exit(lazymkv_ocr::stream::main_with(&args, &mut std::io::stderr()));
}
