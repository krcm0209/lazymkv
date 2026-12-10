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
    t: f64,
    playlist: String,
    audio: i64,
    pg: i64,
    /// `None` when the driver wrote a value other than 0 or 1 (it writes -1 for unknown).
    pg_on: Option<bool>,
    tell_time: f64,
    broken_units: i64,
}

/// A `STATE(script)` line: `Err(())` when the line has the form but a number in it does not read (FR-5).
type ScriptState = Result<State, ()>;

#[derive(Clone, Debug, PartialEq)]
struct Reg {
    /// The stream number; `None` for "none".
    stream: Option<i64>,
    /// For the subtitle register: whether the display is on. `None` for the audio register.
    shown: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
struct Wait {
    /// `None` when the time does not read.
    t: Option<f64>,
    what: String,
    /// `Some(None)` when the line names a value that does not read.
    value: Option<Option<i64>>,
    hit: bool,
}

impl Wait {
    /// True when every number the line has reads.
    fn readable(&self) -> bool {
        self.t.is_some() && self.value != Some(None)
    }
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
    /// The `STATE(script)` lines; a state line of another kind is not kept (only the last script state is used).
    states: Vec<ScriptState>,
    /// The last audio register line; `Err(())` when its number does not read (FR-5).
    audio_reg: Option<Result<Reg, ()>>,
    /// The last subtitle register line; `Err(())` when its number does not read (FR-5).
    subtitle_reg: Option<Result<Reg, ()>>,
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
    /// A `STATE(script)` line (a state line of another kind is `Other`).
    State(ScriptState),
    Audio(Result<Reg, ()>),
    Subtitle(Result<Reg, ()>),
    Playlist(f64, String),
    Shot(f64, String),
    Pic(Pic),
    Key(f64, String),
    Wait(Wait),
    /// A line of a known form that the builder does not use, or whose numbers do not read where that is harmless.
    Other,
}

/// The numbers of a state line that has the form.
fn read_state(m: &regex::Captures) -> Option<State> {
    let pg_on = match &m[7] {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    };
    Some(State {
        t: seconds(&m[1])?,
        playlist: m[4].to_string(),
        audio: number(&m[5])?,
        pg: number(&m[6])?,
        pg_on,
        tell_time: seconds(&m[8])?,
        broken_units: number(&m[10])?,
    })
}

/// The line as one of the known kinds, tried in the trial's order; `None` for any other line, or when a number in
/// it does not read. A `STATE(script)` line, a register line and a wait line whose numbers do not read are kept as
/// unreadable (FR-5), since the last of each decides an effect.
fn read_line(line: &str) -> Option<Line> {
    if let Some(m) = STATE.captures(line) {
        if &m[2] != "script" {
            return Some(Line::Other);
        }
        return Some(Line::State(read_state(&m).ok_or(())));
    }
    if let Some(m) = REG1.captures(line) {
        return Some(Line::Audio(stream(&m[2]).map(|stream| Reg { stream, shown: None }).ok_or(())));
    }
    if let Some(m) = REG2.captures(line) {
        let reg = stream(&m[2]).map(|stream| Reg { stream, shown: Some(&m[3] == "on") });
        return Some(Line::Subtitle(reg.ok_or(())));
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
        let value = m.get(3).map(|v| number(v.as_str()));
        return Some(Line::Wait(Wait { t: seconds(&m[1]), what, value, hit: &m[4] == "HIT" }));
    }
    None
}

/// Reads a session's log text. Never fails: a line that is not one of the known kinds (or, for the other kinds, whose
/// numbers do not read) is skipped, a line may end in a carriage return, and bytes that are not UTF-8 are read
/// lossily. A number does not read when it holds a digit that is not ASCII or does not fit 64 bits.
///
/// FR-5: three kinds of line decide an effect by their last occurrence, and for them a line whose numbers do not read
/// is kept as unreadable rather than skipped, so that an earlier line never takes its place: a `STATE(script)` line
/// (the final state is then unknown, until a later readable one), a register line (that register's state is then
/// unknown, until a later readable line of it), and a wait line (see `effect_of`).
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
            Some(Line::Other) | None => {}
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
///
/// FR-5: when the last `STATE(script)` line's numbers do not read there is no final state; when the last line of a
/// register does not read, that register's state is unknown (`audio state unknown`, `subtitle state unknown`); a
/// timed-out `until PLAYLIST` line whose numbers do not read, and that is not known to come after the final state, is
/// taken as the awaited playlist not starting, while such a line that was a hit is passed over. Each of these can
/// only take an effect away.
pub fn effect_of(log: &SessionLog) -> Result<Effect, &'static str> {
    let s = log.states.last().ok_or("no final state")?.as_ref().map_err(|()| "no final state")?;
    if s.playlist == "-0001" {
        return Err("playlist not started");
    }
    if s.broken_units > 0 {
        return Err("clips not virtual");
    }
    if s.tell_time < CLOCK_RUNNING {
        return Err("media clock not running");
    }
    let waited = log.waits.iter().rev().find(|w| {
        w.what == "PLAYLIST" && w.value.is_some() && w.t.is_none_or(|t| t <= s.t) && (w.readable() || !w.hit)
    });
    if let Some(w) = waited {
        let (Some(wt), Some(Some(value))) = (w.t, w.value) else { return Err(NO_WAITED_PLAYLIST) };
        let awaited = format!("{value:05}");
        if !w.hit && awaited != s.playlist {
            let key_at = log.keys.iter().map(|(t, _)| *t).filter(|t| *t <= wt).fold(0.0, f64::max);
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
    let audio_reg = log.audio_reg.as_ref().map(|r| r.as_ref().map_err(|()| "audio state unknown")).transpose()?;
    let subtitle_reg =
        log.subtitle_reg.as_ref().map(|r| r.as_ref().map_err(|()| "subtitle state unknown")).transpose()?;
    if let Some(r) = audio_reg {
        if r.stream.unwrap_or(AUDIO_NONE) != s.audio {
            return Err("registers disagree");
        }
    }
    if let Some(r) = subtitle_reg {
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
    fn bad_bytes_in_the_free_part_of_a_read_line_are_read_lossily() {
        let mut bytes = b"[ 1.000] SHOT a1.ppm 1x1 nonblack=1 \xff\xfe\n".to_vec();
        bytes.extend_from_slice(b"[ 2.000] PIC line 2 key DOWN \xff -> shot b0: CHANGED changed_area=1,2-3,4 \xfe\n");
        bytes.extend_from_slice(b"[ 3.000] SHOT b1.ppm 1x1 nonblack=1\n[ 4.000] KEY ENTER -> \xc0\xaf\n");
        let line = state("00800", 2, 3, 0, "4.250", 0);
        let (head, tail) = line.split_once("cur_title=1").expect("the made-up state has the part");
        bytes.extend_from_slice(head.as_bytes());
        bytes.extend_from_slice(b"cur_title=\xff\xfe");
        bytes.extend_from_slice(tail.as_bytes());
        let parsed = parse(&bytes);
        assert_eq!(default_shot(&parsed), Some("b1".to_string()));
        assert_eq!(area_before(&parsed, "b1"), Some((1, 2, 3, 4)));
        assert_eq!(parsed.pics[0].label, "line 2 key DOWN \u{fffd} -> shot b0");
        assert_eq!(effect_of(&parsed).map(|e| e.playlist), Ok("00800".to_string()));
    }

    #[test]
    fn a_script_state_whose_numbers_do_not_read_leaves_no_final_state() {
        let good = state("00800", 2, 3, 0, "4.250", 0);
        for bad in [
            state("00900", 2, 3, 0, "4.250", 0).replace("audio=2", "audio=\u{663}"),
            state("00900", 2, 3, 0, "4.250", 0).replace("audio=2", "audio=9999999999999999999"),
            state("00900", 2, 3, 0, "4.250", 0).replace("broken_units=0", "broken_units=99999999999999999999"),
        ] {
            assert_eq!(reason(&format!("{good}{bad}")), "no final state", "{bad}");
            let later = state("00700", 1, 4, 0, "5.000", 0);
            let effect = effect_of(&parse(format!("{good}{bad}{later}").as_bytes())).map(|e| e.playlist);
            assert_eq!(effect, Ok("00700".to_string()), "a later readable state is final again");
        }
    }

    #[test]
    fn an_unreadable_state_of_another_kind_changes_nothing() {
        let good = state("00800", 2, 3, 0, "4.250", 0);
        let other = state("00900", 2, 3, 0, "4.250", 0).replace("STATE(script)", "STATE(end)");
        let other = other.replace("pg=3", "pg=\u{663}");
        assert_eq!(effect_of(&parse(format!("{good}{other}").as_bytes())).map(|e| e.playlist), Ok("00800".into()));
    }

    #[test]
    fn a_last_register_line_whose_number_does_not_read_makes_its_state_unknown() {
        let good = state("00800", 2, 3, 1, "4.250", 0);
        let psr1 = |n: &str| format!("[ 9.000] REG PSR1 audio stream {n} (raw 0x00000002) by=disc-java CHANGED\n");
        let psr2 = |n: &str| format!("[ 9.100] REG PSR2 subtitle stream {n} display on (raw 0x3) by=disc-java same\n");
        let fine = format!("{}{}{good}", psr1("2"), psr2("3"));
        assert!(effect_of(&parse(fine.as_bytes())).is_ok());
        let audio = format!("{}{}{}{good}", psr1("2"), psr2("3"), psr1("99999999999999999999"));
        assert_eq!(reason(&audio), "audio state unknown");
        let subtitle = format!("{}{}{}{good}", psr1("2"), psr2("3"), psr2("\u{663}"));
        assert_eq!(reason(&subtitle), "subtitle state unknown");
        let read_again = format!("{}{}{}{good}", psr1("\u{663}"), psr1("2"), psr2("3"));
        assert!(effect_of(&parse(read_again.as_bytes())).is_ok(), "a later readable register line is the last again");
    }

    #[test]
    fn a_timed_out_playlist_wait_whose_numbers_do_not_read_is_not_met() {
        let hit = "[ 1.000] KEY ENTER -> 0\n[ 2.000] until PLAYLIST 1: HIT after 0.10s\n";
        let good = state("00001", 2, 3, 0, "4.250", 0);
        assert!(effect_of(&parse(format!("{hit}{good}").as_bytes())).is_ok());
        for bad in [
            "[ 3.000] until PLAYLIST 99999999999999999999: TIMEOUT after 8.00s\n",
            "[ \u{663}.000] until PLAYLIST 800: TIMEOUT after 8.00s\n",
        ] {
            assert_eq!(reason(&format!("{hit}{bad}{good}")), "the awaited playlist did not start and no other did");
        }
        let later_hit = "[ 3.500] until PLAYLIST 1: HIT after 0.10s\n";
        let bad = "[ 3.000] until PLAYLIST 99999999999999999999: TIMEOUT after 8.00s\n";
        assert!(effect_of(&parse(format!("{hit}{bad}{later_hit}{good}").as_bytes())).is_ok());
        let after_the_state = "[ 30.000] until PLAYLIST 99999999999999999999: TIMEOUT after 8.00s\n";
        assert!(effect_of(&parse(format!("{hit}{good}{after_the_state}").as_bytes())).is_ok());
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
