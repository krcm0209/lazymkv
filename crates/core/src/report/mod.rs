//! The problem report: one job's files as one readable text file that a person can read and attach to a bug report
//! (PU-11). Pure: no I/O (input and output).

mod full;
pub mod lines;
mod look;
mod small;
mod tables;
mod text;
pub mod values;

pub use full::{file_of_part, full_report, ruling, Cleaner, JobFiles, Made, Ruling, ThisPc, RULINGS};
pub use look::{look, private_values, Found, Private};
pub use small::small_report;
pub use text::{read, write};

/// Which of the two forms of the report a file holds (PU-11); the first line of the file names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// The full form.
    Full,
    /// The small form.
    Small,
}

/// One named part of a report (PU-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    /// A plain relative name, such as `scan.txt` or `engine/state.json`: one or more parts of `A-Z a-z 0-9 . _ -`
    /// joined by `/`, no part `.` or `..`, and not `end`. No two sections of a report share a name.
    pub name: String,
    /// The part's text: empty, or lines that each end in `\n`.
    pub text: String,
}

/// A whole report: its form, the words for the person who opens it, and its sections in order (PU-11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// The form of the report.
    pub form: Form,
    /// The introduction, before the first section: empty, or lines that each end in `\n`.
    pub intro: String,
    /// The sections, in the order they stand in the file.
    pub sections: Vec<Section>,
}

/// What cleaning took out of a report's texts, for the words to the person who sends it (PU-11).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cuts {
    /// The paths and addresses.
    pub paths: u32,
    /// The names of this PC and TMDb's titles.
    pub names: u32,
    /// The values that lazymkv does not know: dropped lines, cut parameters of MakeMKV's messages, and the quoted
    /// pieces and dates of a sentence.
    pub unknown: u32,
}
