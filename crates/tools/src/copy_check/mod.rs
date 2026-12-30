//! The quick check of a finished file against its rip, made before the film is filed: FFmpeg can end with exit code 0
//! and the file can still be wrong. `counts.rs` compares the packets and bytes of the whole copy, as FFmpeg reports
//! them and as MakeMKV wrote them into the rip's header (FM-R16). `pieces.rs` reads three pieces of a minute from both
//! files and compares them packet by packet (FM-R18, FM-R19). Neither decides what a difference means (FM-R20).

mod counts;
mod pieces;

use lazymkv_core::disc::StreamKind;

pub use counts::{
    copy_counts, count_differences, has_makemkv_numbers, makemkv_count, CopyCounts, CountDifferences, MakeMkvCount,
    TrackCount,
};
pub use pieces::{
    miscounted, picture_seconds, piece_args, piece_differences, pieces, read_piece, Piece, PieceListing,
};

/// A kept track in the rip and in the finished file. Def: FM-5. Use: FM-5, FM-6, FM-13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackPair {
    /// The track's number in the rip, the same as FFmpeg's stream number there (FM-R15).
    pub rip: u32,
    /// The same for the finished file.
    pub finished: u32,
    pub kind: StreamKind,
}

impl TrackPair {
    /// The track's number and kind in one of the two files, as `read_piece` asks for it. Def: FM-13. Use: FM-13.
    pub fn on(&self, side: Side) -> (u32, StreamKind) {
        match side {
            Side::Rip => (self.rip, self.kind),
            Side::Finished => (self.finished, self.kind),
        }
    }

    /// The track in the sentences of the check: `track 3 (audio)`, by its number in the finished file, counted from 1.
    fn name(&self) -> String {
        format!("track {} ({})", u64::from(self.finished) + 1, self.kind.as_str())
    }
}

/// One of the two files that are compared. Def: FM-13. Use: FM-13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Rip,
    Finished,
}

impl Side {
    /// The file in the sentences of the check, in place of its name: the rip's may hold the disc's. Def: FM-13. Use:
    /// FM-13.
    pub fn name(self) -> &'static str {
        match self {
            Side::Rip => "the rip",
            Side::Finished => "the finished file",
        }
    }
}
