//! What the measuring step runs for one title (the what-to-keep design, part 10; KP4-R6 to KP4-R8). `passes.json` in
//! the title's folder says which passes the title needed when it was measured, and whether the tuning evidence was
//! wanted too. `runs` makes of it what steps 10 and 10a do. A job from before the choices has no such file and is
//! measured as it was then.

use lazymkv_core::job::Tool;
use lazymkv_core::keep::{Pass, PassesFile};
use lazymkv_core::pace::PaceKind;

use crate::staged::{FOUND_BEFORE, SKIPPED_COMPLETE};

/// What step 10a does for one title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum AudioRun {
    /// No pass over the sound is due.
    Nothing,
    /// The file has no sound track: an empty streamhash.txt, the marker of a job that stages one (T5-R66).
    NoAudio,
    /// The whole pass of the tuning evidence: levels, checksums and the compact copy, in the job folder and the staged
    /// folder. With `asked`, the main track and the candidates of `passes.json`, one decode serves both (KP4-R6).
    Evidence { asked: Option<(i64, Vec<i64>)> },
    /// The levels of these tracks, with the checksums of every sound track if `hashes`, in the job folder only.
    Levels { main: i64, cands: Vec<i64>, hashes: bool },
    /// The checksums of every sound track; `staged`: into the staged folder too.
    Hashes { staged: bool },
}

impl AudioRun {
    /// The kind of work this run is timed as. None where no program reads the sound.
    pub(crate) fn pace_kind(&self) -> Option<PaceKind> {
        match self {
            AudioRun::Nothing | AudioRun::NoAudio => None,
            AudioRun::Evidence { .. } | AudioRun::Levels { .. } => Some(PaceKind::Levels),
            AudioRun::Hashes { .. } => Some(PaceKind::Checksums),
        }
    }
}

/// What the measuring step does for one title.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Runs {
    /// Whether step 10 extracts the subtitles and reads them.
    pub step10: bool,
    pub audio: AudioRun,
}

/// `passes`: the title's passes.json; None in a job from before the choices. `evidence`: its own word on the tuning
/// evidence, or the setting `keep_tuning_evidence` where there is none.
/// `today`: whether step 10 runs by `needs_step10`. `audio`: whether the title has a sound track.
pub(crate) fn runs(passes: Option<&PassesFile>, evidence: bool, audio: bool, today: bool) -> Runs {
    let asked = passes.filter(|passes| passes.levels.due).and_then(|passes| {
        let main = passes.levels.main?;
        Some((main, passes.levels.candidates.clone()))
    });
    let audio = match (passes, evidence) {
        (None, _) | (_, true) if !audio => AudioRun::NoAudio,
        (_, true) => AudioRun::Evidence { asked },
        (None, false) => AudioRun::Hashes { staged: true },
        (Some(_), false) if !audio => AudioRun::Nothing,
        (Some(passes), false) => match (asked, passes.due(Pass::Checksums)) {
            (Some((main, cands)), hashes) => AudioRun::Levels { main, cands, hashes },
            (None, true) => AudioRun::Hashes { staged: false },
            (None, false) => AudioRun::Nothing,
        },
    };
    let step10 = match passes {
        Some(passes) if !evidence => passes.due(Pass::Subtitles),
        _ => today,
    };
    Runs { step10, audio }
}

impl Runs {
    /// Whether these runs start `tool` (KP4-R8). `ffmpeg` copies the subtitles out for step 10, so it is needed where
    /// no pass over the sound is due too (FM-12). Step 10 also needs the reader, which is no `Tool`.
    pub(crate) fn need(&self, tool: Tool) -> bool {
        match tool {
            Tool::Ffmpeg => {
                self.step10
                    || matches!(
                        self.audio,
                        AudioRun::Evidence { .. } | AudioRun::Levels { .. } | AudioRun::Hashes { .. }
                    )
            }
            Tool::Ffprobe => self.step10 || matches!(self.audio, AudioRun::Evidence { .. }),
            _ => false,
        }
    }

    /// Whether the last file of one of these runs is in the staged folder.
    pub(crate) fn staged(&self) -> bool {
        let audio = matches!(
            self.audio,
            AudioRun::Evidence { .. } | AudioRun::NoAudio | AudioRun::Hashes { staged: true }
        );
        self.step10 || audio
    }

    /// The job.log sentence of a title whose files are all there, so none of these runs is started again. None where
    /// there is no run, of which the lines on the passes say enough.
    pub(crate) fn skipped_line(&self) -> Option<&'static str> {
        if self.staged() {
            Some(SKIPPED_COMPLETE)
        } else {
            (self.audio != AudioRun::Nothing).then_some(FOUND_BEFORE)
        }
    }
}

/// The lines of job.log on the title `key`, one for each pass. They hold fixed words alone.
pub(crate) fn lines(key: &str, passes: &PassesFile) -> Vec<String> {
    let line = |pass: Pass| {
        let due = if passes.due(pass) { "due" } else { "skipped" };
        format!("{key}: {}: {due}: {}", pass.name(), passes.why(pass))
    };
    Pass::ALL.into_iter().map(line).collect()
}

#[cfg(test)]
mod tests {
    use lazymkv_core::keep::{ChecksumsEntry, Entry, LevelsEntry, PASSES_FORM};

    use super::*;

    /// A title's table with these passes due, the levels of 2 and 3 against 1.
    fn table(levels: bool, checksums: bool, subtitles: bool) -> PassesFile {
        let entry = |due| Entry { due, why: "made up".to_string() };
        let candidates = if levels { vec![2, 3] } else { Vec::new() };
        PassesFile {
            form: PASSES_FORM.to_string(),
            evidence: false,
            levels: LevelsEntry { due: levels, why: "made up".to_string(), main: levels.then_some(1), candidates },
            checksums: ChecksumsEntry { due: checksums, why: "made up".to_string(), only_for_menu: false },
            subtitles: entry(subtitles),
            menu_map: entry(true),
        }
    }

    #[test]
    fn a_run_is_timed_by_what_reads_the_sound() {
        let levels = AudioRun::Levels { main: 1, cands: vec![2], hashes: true };
        for (run, kind) in [
            (AudioRun::Nothing, None),
            (AudioRun::NoAudio, None),
            (AudioRun::Evidence { asked: None }, Some(PaceKind::Levels)),
            (levels, Some(PaceKind::Levels)),
            (AudioRun::Hashes { staged: true }, Some(PaceKind::Checksums)),
            (AudioRun::Hashes { staged: false }, Some(PaceKind::Checksums)),
        ] {
            assert_eq!(run.pace_kind(), kind, "{run:?}");
        }
    }

    #[test]
    fn what_runs_follows_the_table() {
        const TOOLS: [Tool; 2] = [Tool::Ffmpeg, Tool::Ffprobe];
        for today in [false, true] {
            // A job from before the choices: today's runs.
            for (evidence, audio, expected, tools) in [
                (true, true, AudioRun::Evidence { asked: None }, [true, true]),
                (false, true, AudioRun::Hashes { staged: true }, [true, today]),
                (true, false, AudioRun::NoAudio, [today, today]),
                (false, false, AudioRun::NoAudio, [today, today]),
            ] {
                let made = runs(None, evidence, audio, today);
                assert_eq!(made, Runs { step10: today, audio: expected }, "{evidence} {audio}");
                assert_eq!(TOOLS.map(|tool| made.need(tool)), tools, "{made:?}");
                assert!(made.staged(), "{made:?}");
            }
            for subtitles in [false, true] {
                for (levels, checksums) in [(false, false), (true, false), (false, true), (true, true)] {
                    let passes = table(levels, checksums, subtitles);
                    let case = format!("{levels} {checksums} {subtitles} {today}");
                    // With the evidence on, all of today's runs, and the asked tracks beside them.
                    let asked = levels.then(|| (1, vec![2, 3]));
                    let made = runs(Some(&passes), true, true, today);
                    assert_eq!(made, Runs { step10: today, audio: AudioRun::Evidence { asked } }, "{case}");
                    let made = runs(Some(&passes), true, false, today);
                    assert_eq!(made, Runs { step10: today, audio: AudioRun::NoAudio }, "{case}");
                    // With it off, what is due and nothing else.
                    let expected = match (levels, checksums) {
                        (true, hashes) => AudioRun::Levels { main: 1, cands: vec![2, 3], hashes },
                        (false, true) => AudioRun::Hashes { staged: false },
                        (false, false) => AudioRun::Nothing,
                    };
                    let made = runs(Some(&passes), false, true, today);
                    assert_eq!(made, Runs { step10: subtitles, audio: expected }, "{case}");
                    // FFmpeg copies the subtitles out, so it is needed where they are all that is due.
                    let tools = [levels || checksums || subtitles, subtitles];
                    assert_eq!(TOOLS.map(|tool| made.need(tool)), tools, "{case}");
                    assert_eq!(made.staged(), subtitles, "{case}");
                    let made = runs(Some(&passes), false, false, today);
                    assert_eq!(made, Runs { step10: subtitles, audio: AudioRun::Nothing }, "{case}");
                }
            }
        }
    }

    #[test]
    fn job_log_says_of_each_pass_whether_it_is_due() {
        assert_eq!(
            lines("t00-00800", &table(true, false, false)),
            [
                "t00-00800: sound levels: due: made up",
                "t00-00800: sound checksums: skipped: made up",
                "t00-00800: subtitle timing and reading: skipped: made up",
                "t00-00800: menu map: due: made up",
            ]
        );
    }
}
