//! The log of one menu session and the effect it shows (agent mode map builder, task 1). `parse` reads the driver's
//! log text into the few kinds of line the builder needs; `effect_of` turns it into an `Effect` or into the reason
//! there is none; `default_shot` and `area_before` name the picture that shows what a choice's label looked like.
//! The rules and the reason words are the trial's own, so a map built here equals a map built by the trial. No I/O:
//! `parse` takes bytes.

use std::sync::LazyLock;

use regex::Regex;

use super::Effect;

/// The audio number that means no audio stream (the player's register value).
pub const AUDIO_NONE: i64 = 255;

/// The subtitle number that means no subtitle stream (the player's register value).
pub const SUBTITLE_NONE: i64 = 4095;

/// A final state whose media clock (seconds) is below this has not played the film.
pub const CLOCK_RUNNING: f64 = 1.0;

pub(super) const NO_WAITED_PLAYLIST: &str = "the awaited playlist did not start and no other did";

#[derive(Clone, Debug, PartialEq)]
struct State {
    kind: String,
    t: f64,
    playlist: String,
    audio: i64,
    pg: i64,
    /// `None` when the driver wrote a value other than 0 or 1 (it writes -1 for unknown).
    pg_on: Option<bool>,
    tell_time: f64,
    broken_units: i64,
}

#[derive(Clone, Debug, PartialEq)]
struct Reg {
    /// The stream number; `None` for "none".
    stream: Option<i64>,
    /// For the subtitle register: whether the display is on. `None` for the audio register.
    shown: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
struct Wait {
    t: f64,
    what: String,
    value: Option<i64>,
    hit: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Pic {
    t: f64,
    label: String,
    area: Option<(i64, i64, i64, i64)>,
}

/// What the builder needs of one session's log: the state lines, the last line of each of the two registers, the
/// playlist events, the key presses, the waits, the shots and the picture checks, each in the order of the log.
/// Made by `parse`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionLog {
    states: Vec<State>,
    audio_reg: Option<Reg>,
    subtitle_reg: Option<Reg>,
    playlists: Vec<(f64, String)>,
    shots: Vec<(f64, String)>,
    pics: Vec<Pic>,
    keys: Vec<(f64, String)>,
    waits: Vec<Wait>,
}

const TS: &str = r"^\[\s*(\d+(?:\.\d+)?)\]\s+";

fn line_pattern(rest: &str) -> Regex {
    Regex::new(&format!("{TS}{rest}")).expect("a fixed pattern")
}

static STATE: LazyLock<Regex> = LazyLock::new(|| {
    line_pattern(
        concat!(
            r"STATE\((\w+)\) title=(-?\d+) playlist=(-?\d+) playitem=-?\d+ chapter=-?\d+ ",
            r"audio=(-?\d+) pg=(-?\d+) pg_on=(-?\d+) .*?tell_time=(-?[\d.]+)s .*?",
            r"read_errors=(-?\d+) broken_units=(-?\d+)"
        ),
    )
});
static REG1: LazyLock<Regex> = LazyLock::new(|| {
    line_pattern(r"REG PSR1 audio stream (none|\d+)(?:\(\d+\))? \(raw 0x[0-9a-fA-F]+\) by=(\S+) (CHANGED|same)\b")
});
static REG2: LazyLock<Regex> = LazyLock::new(|| {
    line_pattern(
        concat!(
            r"REG PSR2 subtitle stream (none|\d+)(?:\(\d+\))? display (on|off) ",
            r"\(raw 0x[0-9a-fA-F]+\) by=(\S+) (CHANGED|same)\b"
        ),
    )
});
static PLAYLIST: LazyLock<Regex> = LazyLock::new(|| line_pattern(r"EVENT PLAYLIST (\d+)\b"));
static SHOT: LazyLock<Regex> = LazyLock::new(|| line_pattern(r"SHOT (\S+)"));
static PIC: LazyLock<Regex> = LazyLock::new(|| line_pattern(r"PIC (.*?): (FIRST|SAME|CHANGED)\b(.*)$"));
static AREA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"changed_area=(\d+),(\d+)-(\d+),(\d+)").expect("a fixed pattern"));
static KEY: LazyLock<Regex> = LazyLock::new(|| line_pattern(r"KEY (\S+) -> "));
static WAIT: LazyLock<Regex> =
    LazyLock::new(|| line_pattern(r"until (\w+)(?: (-?\d+))?: (HIT|TIMEOUT)\b"));

fn seconds(text: &str) -> Option<f64> {
    text.parse().ok()
}

fn number(text: &str) -> Option<i64> {
    text.parse().ok()
}

/// A register's stream word: `Some(None)` for "none", `None` when the number does not read.
fn stream(word: &str) -> Option<Option<i64>> {
    if word == "none" {
        Some(None)
    } else {
        number(word).map(Some)
    }
}

/// One line of a known kind.
enum Line {
    State(State),
    Audio(Reg),
    Subtitle(Reg),
    Playlist(f64, String),
    Shot(f64, String),
    Pic(Pic),
    Key(f64, String),
    Wait(Wait),
}

/// The line as one of the known kinds, tried in the trial's order; `None` for any other line, or when a number in
/// it does not read.
fn read_line(line: &str) -> Option<Line> {
    if let Some(m) = STATE.captures(line) {
        let pg_on = match &m[7] {
            "1" => Some(true),
            "0" => Some(false),
            _ => None,
        };
        return Some(Line::State(State {
            kind: m[2].to_string(),
            t: seconds(&m[1])?,
            playlist: m[4].to_string(),
            audio: number(&m[5])?,
            pg: number(&m[6])?,
            pg_on,
            tell_time: seconds(&m[8])?,
            broken_units: number(&m[10])?,
        }));
    }
    if let Some(m) = REG1.captures(line) {
        return Some(Line::Audio(Reg { stream: stream(&m[2])?, shown: None }));
    }
    if let Some(m) = REG2.captures(line) {
        return Some(Line::Subtitle(Reg { stream: stream(&m[2])?, shown: Some(&m[3] == "on") }));
    }
    if let Some(m) = PLAYLIST.captures(line) {
        return Some(Line::Playlist(seconds(&m[1])?, format!("{:05}", number(&m[2])?)));
    }
    if let Some(m) = SHOT.captures(line) {
        return Some(Line::Shot(seconds(&m[1])?, m[2].to_string()));
    }
    if let Some(m) = PIC.captures(line) {
        let mut area = None;
        if &m[3] == "CHANGED" {
            if let Some(a) = AREA.captures(&m[4]) {
                area = Some((number(&a[1])?, number(&a[2])?, number(&a[3])?, number(&a[4])?));
            }
        }
        return Some(Line::Pic(Pic { t: seconds(&m[1])?, label: m[2].to_string(), area }));
    }
    if let Some(m) = KEY.captures(line) {
        return Some(Line::Key(seconds(&m[1])?, m[2].to_string()));
    }
    if let Some(m) = WAIT.captures(line) {
        let what = m[2].strip_prefix("BD_EVENT_").unwrap_or(&m[2]).to_string();
        let value = match m.get(3) {
            Some(v) => Some(number(v.as_str())?),
            None => None,
        };
        return Some(Line::Wait(Wait { t: seconds(&m[1])?, what, value, hit: &m[4] == "HIT" }));
    }
    None
}

/// Reads a session's log text. Never fails: a line that is not one of the known kinds (or whose numbers do not read)
/// is skipped, a line may end in a carriage return, and bytes that are not UTF-8 are read lossily.
pub fn parse(bytes: &[u8]) -> SessionLog {
    let text = String::from_utf8_lossy(bytes);
    let mut log = SessionLog::default();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r');
        if !line.starts_with('[') {
            continue;
        }
        match read_line(line) {
            Some(Line::State(s)) => log.states.push(s),
            Some(Line::Audio(r)) => log.audio_reg = Some(r),
            Some(Line::Subtitle(r)) => log.subtitle_reg = Some(r),
            Some(Line::Playlist(t, p)) => log.playlists.push((t, p)),
            Some(Line::Shot(t, name)) => log.shots.push((t, name)),
            Some(Line::Pic(pic)) => log.pics.push(pic),
            Some(Line::Key(t, key)) => log.keys.push((t, key)),
            Some(Line::Wait(w)) => log.waits.push(w),
            None => {}
        }
    }
    log
}

/// The effect of the last `STATE(script)` line, or the reason there is none. The first of these ends it: no final
/// state; playlist not started (`-0001`); clips not virtual (broken units); media clock not running (under
/// `CLOCK_RUNNING`); the awaited playlist did not start and no other did (the last `until PLAYLIST n` at or before
/// the final state timed out, the state is on another playlist, and from the last key before that wait to the state
/// no playlist other than the one current at that key started); audio or subtitle state unknown; registers disagree
/// (the last register lines of the log, when there are any, must give the state's audio, and its subtitle display
/// and, when shown, stream). Audio 255 and subtitle 4095 are none. A log with no register lines is taken on the
/// state alone.
pub fn effect_of(log: &SessionLog) -> Result<Effect, &'static str> {
    let s = log.states.iter().rev().find(|s| s.kind == "script").ok_or("no final state")?;
    if s.playlist == "-0001" {
        return Err("playlist not started");
    }
    if s.broken_units > 0 {
        return Err("clips not virtual");
    }
    if s.tell_time < CLOCK_RUNNING {
        return Err("media clock not running");
    }
    let waited = log.waits.iter().rev().find(|w| w.what == "PLAYLIST" && w.value.is_some() && w.t <= s.t);
    if let Some(w) = waited {
        let awaited = format!("{:05}", w.value.unwrap_or_default());
        if !w.hit && awaited != s.playlist {
            let key_at = log.keys.iter().map(|(t, _)| *t).filter(|t| *t <= w.t).fold(0.0, f64::max);
            let current = log.playlists.iter().rev().find(|(t, _)| *t < key_at).map(|(_, p)| p);
            let another = log.playlists.iter().any(|(t, p)| key_at <= *t && *t <= s.t && Some(p) != current);
            if !another {
                return Err(NO_WAITED_PLAYLIST);
            }
        }
    }
    if s.audio < 0 {
        return Err("audio state unknown");
    }
    let shown = s.pg_on.ok_or("subtitle state unknown")?;
    if let Some(r) = &log.audio_reg {
        if r.stream.unwrap_or(AUDIO_NONE) != s.audio {
            return Err("registers disagree");
        }
    }
    if let Some(r) = &log.subtitle_reg {
        if r.shown != Some(shown) || (shown && r.stream.unwrap_or(SUBTITLE_NONE) != s.pg) {
            return Err("registers disagree");
        }
    }
    Ok(Effect {
        playlist: s.playlist.clone(),
        audio: (s.audio != AUDIO_NONE).then_some(s.audio),
        subtitle: (s.pg != SUBTITLE_NONE).then_some(s.pg),
        subtitle_shown: shown,
    })
}

/// A shot's name without its `.ppm` or `.png` extension.
fn stem(name: &str) -> &str {
    name.strip_suffix(".ppm").or_else(|| name.strip_suffix(".png")).unwrap_or(name)
}

/// The name (no extension) of the last shot taken before the log's last ENTER key press; `None` with no ENTER press
/// or no shot before it.
pub fn default_shot(log: &SessionLog) -> Option<String> {
    let enter = log.keys.iter().filter(|(_, key)| key == "ENTER").map(|(t, _)| *t).last()?;
    log.shots.iter().filter(|(t, _)| *t < enter).map(|(_, name)| stem(name).to_string()).last()
}

/// The changed area (x0, y0, x1, y1) of the last picture check that found one, at or before the time of the last
/// shot line of that name, leaving out the shot's own comparison (a label ending in " shot NAME", even when it
/// carries the same time). `None` when there is no such shot or no such area.
pub fn area_before(log: &SessionLog, shot: &str) -> Option<(i64, i64, i64, i64)> {
    let at = log.shots.iter().filter(|(_, name)| stem(name) == shot).map(|(t, _)| *t).last()?;
    let own = format!(" shot {shot}");
    log.pics.iter().filter(|p| p.t <= at && !p.label.ends_with(&own)).filter_map(|p| p.area).last()
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE_LINE: &str = "[   20.000] STATE(script) title=1 playlist=00800 playitem=0 chapter=1 audio=2 pg=3 \
        pg_on=0 ig=0 secaudio=0/0 menu=0 popup=0 still=0 uo=0x0 kit=0x0 tell_time=4.250s cur_title=1 eot=0 \
        read_errors=0 broken_units=0\n";

    /// A state line with the named parts changed.
    fn state(playlist: &str, audio: i64, pg: i64, pg_on: i64, tell: &str, broken: i64) -> String {
        format!(
            "[   20.000] STATE(script) title=1 playlist={playlist} playitem=0 chapter=1 audio={audio} pg={pg} \
             pg_on={pg_on} ig=0 secaudio=0/0 menu=0 popup=0 still=0 uo=0x0 kit=0x0 tell_time={tell}s cur_title=1 \
             eot=0 read_errors=0 broken_units={broken}\n"
        )
    }

    const MADE_UP: &str = "[   12.500] KEY ENTER -> 0\n\
        [   13.000] EVENT PLAYLIST 800 (0x320)\n\
        [   12.000] until PLAYLIST 800: HIT after 0.48s\n\
        [   12.000] until PLAYLIST 800: TIMEOUT after 8.00s\n\
        [   11.000] SHOT a1.ppm 1920x1080 nonblack=5120 bbox=10,20-300,90 (argb draws pg=0 ig=4 bg=0, yuv events=0)\n\
        [   11.000] PIC line 7 keyshot DOWN -> shot a1: CHANGED hash=00000000000000aa nonblack=5120 \
        changed_area=10,20-300,90 (291x71, 800 px) since [line 5 key DOWN 1/1 +400ms]\n\
        [    9.000] REG PSR1 audio stream 2 (raw 0x00000002) by=disc-java CHANGED; was audio stream 1\n\
        [    9.100] REG PSR2 subtitle stream 3 display off (raw 0x00000003) by=disc-java CHANGED; was unknown\n";

    fn made_up() -> String {
        format!("{MADE_UP}{STATE_LINE}")
    }

    fn reason(log: &str) -> &'static str {
        effect_of(&parse(log.as_bytes())).expect_err("a reason")
    }

    #[test]
    fn the_last_script_state_is_the_effect() {
        let log = parse(made_up().as_bytes());
        assert_eq!(
            effect_of(&log),
            Ok(Effect { playlist: "00800".into(), audio: Some(2), subtitle: Some(3), subtitle_shown: false })
        );
    }

    #[test]
    fn each_reason_has_its_log() {
        let awaited_timed_out = format!(
            "[ 1.000] KEY ENTER -> 0\n[ 2.000] until PLAYLIST 800: TIMEOUT after 8.00s\n{}",
            state("00001", 2, 3, 0, "4.250", 0)
        );
        let psr1_says_3 = format!(
            "[ 9.000] REG PSR1 audio stream 3 (raw 0x00000003) by=disc-java CHANGED\n{}",
            state("00800", 2, 3, 0, "4.250", 0)
        );
        for (log, reason_text) in [
            ("[ 1.000] KEY ENTER -> 0\n".to_string(), "no final state"),
            (state("-0001", 2, 3, 0, "4.250", 0), "playlist not started"),
            (state("00800", 2, 3, 0, "4.250", 2), "clips not virtual"),
            (state("00800", 2, 3, 0, "0.999", 0), "media clock not running"),
            (awaited_timed_out, "the awaited playlist did not start and no other did"),
            (state("00800", -1, 3, 0, "4.250", 0), "audio state unknown"),
            (state("00800", 2, 3, 2, "4.250", 0), "subtitle state unknown"),
            (psr1_says_3, "registers disagree"),
        ] {
            assert_eq!(reason(&log), reason_text, "{reason_text}");
        }
    }

    #[test]
    fn audio_255_and_subtitle_4095_are_none() {
        let log = parse(state("00800", 255, 4095, 1, "4.250", 0).as_bytes());
        assert_eq!(
            effect_of(&log),
            Ok(Effect { playlist: "00800".into(), audio: None, subtitle: None, subtitle_shown: true })
        );
    }

    #[test]
    fn a_clock_of_exactly_one_second_runs() {
        assert!(effect_of(&parse(state("00800", 2, 3, 0, "1.000", 0).as_bytes())).is_ok());
    }

    #[test]
    fn a_timed_out_wait_is_forgiven_when_another_playlist_started_after_the_key() {
        let log = format!(
            "[ 0.500] EVENT PLAYLIST 1 (0x1)\n[ 1.000] KEY ENTER -> 0\n[ 1.500] EVENT PLAYLIST 2 (0x2)\n\
             [ 2.000] until PLAYLIST 800: TIMEOUT after 8.00s\n{}",
            state("00001", 2, 3, 0, "4.250", 0)
        );
        assert!(effect_of(&parse(log.as_bytes())).is_ok());
        let same_again = log.replace("PLAYLIST 2 (0x2)", "PLAYLIST 1 (0x1)");
        assert_eq!(reason(&same_again), "the awaited playlist did not start and no other did");
    }

    #[test]
    fn a_hidden_subtitle_does_not_compare_its_stream_with_the_register() {
        let hidden = format!(
            "[ 9.100] REG PSR2 subtitle stream 7 display off (raw 0x00000007) by=disc-java CHANGED\n{}",
            state("00800", 2, 3, 0, "4.250", 0)
        );
        assert!(effect_of(&parse(hidden.as_bytes())).is_ok());
        let shown = hidden.replace("display off", "display on");
        assert_eq!(reason(&shown), "registers disagree");
    }

    #[test]
    fn a_state_of_another_kind_is_not_the_final_one() {
        let log = format!(
            "{}{}{}",
            state("00800", 2, 3, 0, "4.250", 0),
            state("00900", 1, 1, 0, "9.000", 0).replace("STATE(script)", "STATE(end)"),
            state("00900", 1, 1, 0, "9.000", 0).replace("STATE(script)", "STATE(PLAYLIST)")
        );
        assert_eq!(effect_of(&parse(log.as_bytes())).map(|e| e.playlist), Ok("00800".to_string()));
    }

    #[test]
    fn bytes_that_are_not_utf8_do_not_stop_the_parse() {
        let mut bytes = b"[ 1.000] LIB \xff\xfe junk\n".to_vec();
        bytes.extend_from_slice(made_up().as_bytes());
        assert!(effect_of(&parse(&bytes)).is_ok());
    }

    #[test]
    fn a_carriage_return_at_a_lines_end_is_dropped() {
        let crlf = made_up().replace('\n', "\r\n");
        assert_eq!(parse(crlf.as_bytes()), parse(made_up().as_bytes()));
        assert!(effect_of(&parse(crlf.as_bytes())).is_ok());
    }

    #[test]
    fn the_default_shot_is_the_last_before_the_last_enter() {
        let log = "[ 1.000] SHOT a1.ppm 1x1 nonblack=1\n[ 2.000] SHOT a2.png 1x1 nonblack=1\n\
                   [ 3.000] KEY ENTER -> 0\n[ 4.000] SHOT a3.ppm 1x1 nonblack=1\n[ 5.000] KEY DOWN -> 0\n";
        assert_eq!(default_shot(&parse(log.as_bytes())), Some("a2".to_string()));
        let two = format!("{log}[ 6.000] KEY ENTER -> 0\n");
        assert_eq!(default_shot(&parse(two.as_bytes())), Some("a3".to_string()));
    }

    #[test]
    fn no_enter_means_no_default_shot() {
        let log = "[ 1.000] SHOT a1.ppm 1x1 nonblack=1\n[ 2.000] KEY DOWN -> 0\n";
        assert_eq!(default_shot(&parse(log.as_bytes())), None);
    }

    #[test]
    fn the_shots_own_picture_check_is_not_before_it() {
        let log = "[ 1.000] PIC line 2 key DOWN -> shot b0: CHANGED hash=1 changed_area=1,2-3,4 (1x1)\n\
                   [ 2.000] SHOT b1.ppm 1x1 nonblack=1\n\
                   [ 2.000] PIC line 3 keyshot DOWN -> shot b1: CHANGED hash=2 changed_area=10,20-30,40 (1x1)\n";
        let parsed = parse(log.as_bytes());
        assert_eq!(area_before(&parsed, "b1"), Some((1, 2, 3, 4)));
        assert_eq!(area_before(&parsed, "nope"), None);
    }
}
