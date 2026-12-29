//! The speeds the engine measured itself, from which it says when a disc is out and when its film is in the library.
//! The engine keeps them in `pace.json`. Pure: nothing here reads a file or a clock.

use serde::{Deserialize, Serialize};

use crate::plan::tv::DiscFormat;
use crate::record::check_format;

/// How many samples of each kind are kept. For a rip and a disc copy it is this many of each drive and kind of disc.
pub const PACE_KEPT: usize = 10;
/// The format of `pace.json`.
pub const PACE_FORMAT: &str = "lazymkv pace v1";

/// A kind of work that is timed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaceKind {
    Rip,
    Copy,
    Extract,
    Subtitles,
    Reading,
    Levels,
    Checksums,
    MenuMap,
    Remux,
}

impl PaceKind {
    /// Whether the speed depends on the drive and the kind of disc: the work reads the disc.
    fn reads_the_disc(self) -> bool {
        matches!(self, PaceKind::Rip | PaceKind::Copy)
    }
}

/// One piece of work that is to be timed or is to come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub kind: PaceKind,
    /// The title key, or None for work on the whole disc.
    pub title: Option<String>,
    /// How much there is to do, when it is known.
    pub size: Option<u64>,
}

/// Where a disc is read: the drive's ID and the kind of disc.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub drive: String,
    pub disc: DiscFormat,
}

/// How long one run took.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub kind: PaceKind,
    /// The drive's ID, for a rip and a disc copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drive: Option<String>,
    /// The kind of disc, for a rip and a disc copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc: Option<DiscFormat>,
    /// How much was done. Only a menu map has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// The run's time in milliseconds.
    pub ms: u64,
}

/// The samples that are kept, as `pace.json` holds them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pace {
    pub format: String,
    /// Oldest first.
    pub samples: Vec<Sample>,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace { format: PACE_FORMAT.to_string(), samples: Vec::new() }
    }
}

impl Pace {
    /// Reads `pace.json`. Err says why it does not read: another format, or a sample that `add` refuses.
    pub fn read(document: &[u8]) -> Result<Pace, String> {
        let value: serde_json::Value = serde_json::from_slice(document).map_err(|e| e.to_string())?;
        check_format(&value, PACE_FORMAT)?;
        let file: Pace = serde_json::from_value(value).map_err(|e| e.to_string())?;
        let mut pace = Pace::default();
        for sample in file.samples {
            let kind = sample.kind;
            if !pace.add(sample) {
                return Err(format!("a sample of {kind:?} has no size, drive or kind of disc"));
            }
        }
        Ok(pace)
    }

    /// Keeps `sample` and drops the oldest of its sort over `PACE_KEPT`. False when it tells nothing and was not kept:
    /// it has no size (a menu map needs none), or it read the disc and does not say in which drive or from what disc.
    pub fn add(&mut self, sample: Sample) -> bool {
        let kind = sample.kind;
        if kind != PaceKind::MenuMap && sample.size.unwrap_or(0) == 0 {
            return false;
        }
        if kind.reads_the_disc() && (sample.drive.is_none() || sample.disc.is_none()) {
            return false;
        }
        let (drive, disc) = (sample.drive.clone(), sample.disc);
        let alike = |kept: &Sample| {
            kept.kind == kind && (!kind.reads_the_disc() || (kept.drive == drive && kept.disc == disc))
        };
        self.samples.push(sample);
        while self.samples.iter().filter(|kept| alike(kept)).count() > PACE_KEPT {
            if let Some(oldest) = self.samples.iter().position(alike) {
                self.samples.remove(oldest);
            }
        }
        true
    }

    /// The median time in milliseconds that `work` takes by the samples of its kind, each scaled to the work's size.
    /// Without a size, the median of the plain times. A rip and a disc copy count only the samples of `origin`. None
    /// when no sample counts.
    pub fn middle(&self, work: &Work, origin: Option<&Origin>) -> Option<u64> {
        let counts = |sample: &&Sample| {
            sample.kind == work.kind
                && (!work.kind.reads_the_disc()
                    || origin.is_some_and(|origin| {
                        sample.drive.as_deref() == Some(origin.drive.as_str()) && sample.disc == Some(origin.disc)
                    }))
        };
        let scaled = |sample: &Sample| match (work.size, sample.size) {
            (Some(size), Some(of)) if of > 0 => {
                let ms = u128::from(sample.ms) * u128::from(size) / u128::from(of);
                u64::try_from(ms).unwrap_or(u64::MAX)
            }
            _ => sample.ms,
        };
        let mut times: Vec<u64> = self.samples.iter().filter(counts).map(scaled).collect();
        times.sort_unstable();
        let upper = *times.get(times.len() / 2)?;
        let lower = times[(times.len() - 1) / 2];
        Some(lower + (upper - lower) / 2)
    }
}

#[cfg(test)]
mod tests;
