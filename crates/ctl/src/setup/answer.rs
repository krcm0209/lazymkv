//! The file of `setup stop --answer`. Setup cannot wait for a program and keep a button alive, so it starts the stop,
//! looks at this file meanwhile, and asks for the end with a second file beside it. While this program runs, no other
//! one can read the file (Windows only). One that can be read and is empty means that it ended without an answer.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::Path;

/// The answer file, held open and empty until the answer is there.
pub(super) struct AnswerFile(File);

impl AnswerFile {
    /// Makes the file at `path` anew. Err is Windows' reason.
    pub(super) fn open(path: &Path) -> Result<AnswerFile, String> {
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        // Nobody else can open it until it is closed.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
        options.open(path).map(AnswerFile).map_err(|error| error.to_string())
    }

    /// Writes the exit code, a line feed and the sentence, and closes the file.
    pub(super) fn give(mut self, code: i32, sentence: &str) -> io::Result<()> {
        self.0.write_all(format!("{code}\n{sentence}").as_bytes())?;
        self.0.flush()
    }
}

/// Whether Setup asks for the end of the program that answers in `path`: the file `<path>.end` is there. Setup uses no
/// name twice, so one that is there at the start is not of an earlier run.
pub(super) fn end_asked(path: &Path) -> bool {
    let mut name = path.as_os_str().to_owned();
    name.push(".end");
    Path::new(&name).exists()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use lazymkv_core::testsupport::Scratch;

    use super::*;

    #[test]
    fn an_answer_is_the_code_and_the_sentence() {
        let scratch = Scratch::new("ctl-setup-answer");
        let file = scratch.0.join("J\u{fc}rgen und Anna.txt");
        fs::write(&file, "of an earlier run, and longer than the new one").unwrap();
        AnswerFile::open(&file).unwrap().give(3, "lazymkv is working on a disc.").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "3\nlazymkv is working on a disc.");
    }

    #[test]
    fn a_program_that_ends_without_an_answer_leaves_an_empty_file() {
        let scratch = Scratch::new("ctl-setup-answer");
        let file = scratch.0.join("answer.txt");
        fs::write(&file, "of an earlier run").unwrap();
        drop(AnswerFile::open(&file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "");
    }

    /// 32 is ERROR_SHARING_VIOLATION.
    #[cfg(windows)]
    #[test]
    fn nobody_reads_an_answer_that_is_not_there_yet() {
        let scratch = Scratch::new("ctl-setup-answer");
        let file = scratch.0.join("answer.txt");
        let answer = AnswerFile::open(&file).unwrap();
        assert_eq!(fs::read(&file).unwrap_err().raw_os_error(), Some(32));
        answer.give(0, "lazymkv has stopped.").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "0\nlazymkv has stopped.");
    }

    #[test]
    fn an_end_is_asked_for_by_a_file_beside_it() {
        let scratch = Scratch::new("ctl-setup-answer");
        let file = scratch.0.join("a b.txt");
        assert!(!end_asked(&file));
        fs::write(scratch.0.join("a b.end"), "").unwrap();
        assert!(!end_asked(&file), "the whole name stays");
        fs::write(scratch.0.join("a b.txt.end"), "").unwrap();
        assert!(end_asked(&file));
    }
}
