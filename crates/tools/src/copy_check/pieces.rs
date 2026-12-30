//! Three pieces of a minute, at the film's start, in its middle and at its end, read from the rip and from the finished
//! file with `ffprobe` and compared packet by packet (FM-R18, FM-R19). A jump lands a little differently in the two
//! files, so a piece is read wider than it is compared. All times are the stored ones, which count milliseconds in the
//! files of MakeMKV and FFmpeg.

use std::collections::BTreeMap;
use std::io;
use std::ops::Range;
use std::path::Path;

use lazymkv_core::disc::StreamKind;
use lazymkv_core::ipc::CANCELLED;
use lazymkv_core::recording::files::MkvmergeIdent;
use lazymkv_core::robot::duration_seconds;

use super::{CopyCounts, Side, TrackPair};
use crate::record::{Keep, ToolCtx};
use crate::run::{code_text, not_read_to_its_end, run_while_moving, Moving};

/// A film shorter than this, in seconds, is compared whole.
const SHORT_FILM: u64 = 240;

/// How far inside the edges of the compared part, in milliseconds, a packet that the finished file alone has is a
/// difference. FFmpeg gives a time to a packet that has none in the rip, and at an edge that time may lie on its other
/// side.
const EDGE: i64 = 500;

/// A piece of a film. Def: FM-5. Use: FM-5, FM-6, FM-13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    /// The whole of a short film, and of a title without pictures.
    Whole,
    /// The first minute, compared up to its 50th second. It is counted from the film's first packet.
    Start,
    /// The minute around the middle, compared but for 10 seconds at each edge.
    Middle,
    /// The last minute of the pictures and all that comes after them, compared but for its first 10 seconds.
    End,
}

/// The length of the rip's pictures in whole seconds, by its header: MakeMKV's own number for the video track, and the
/// length of the file only where that is missing, since sound or subtitles may make the file longer. Def: FM-7. Use:
/// FM-7, FM-13.
pub fn picture_seconds(rip: &MkvmergeIdent) -> u64 {
    let pictures = rip.tracks.iter().find(|track| track.r#type == "video");
    let length = pictures.and_then(|track| track.properties.get("tag_duration")?.as_str()?.split('.').next());
    match length.and_then(duration_seconds) {
        Some(seconds) => seconds.into(),
        None => u64::try_from(rip.container.properties.duration / 1_000_000_000).unwrap_or(0),
    }
}

/// The pieces that are compared of a film of `seconds` whose tracks are `pairs`. Here and in the functions below
/// `seconds` is `picture_seconds` of the rip, for the finished file too. Each piece has to hold pictures, so the
/// pictures say where the last one lies. Sound and subtitles that run on after the last picture are still read and
/// compared, since `End` has no end. A title without pictures, as an extra of sound alone, is compared whole: nothing
/// would show that a piece of it was read to its end (FM-R33). Def: FM-5. Use: FM-5, FM-6, FM-13.
pub fn pieces(seconds: u64, pairs: &[TrackPair]) -> &'static [Piece] {
    let has_pictures = pairs.iter().any(|pair| pair.kind == StreamKind::Video);
    if has_pictures && seconds >= SHORT_FILM { &[Piece::Start, Piece::Middle, Piece::End] } else { &[Piece::Whole] }
}

impl Piece {
    /// What `ffprobe` is told to read of a film of `seconds`. It jumps to a picture to start from at or before the
    /// place asked for, which may be long before it. So the end of `Middle` is a fixed one: `%+60` would count it from
    /// where the jump landed, and the read could end within the part that is compared.
    ///
    /// `End` has an end too, a day later. Without one (`7141%`) `ffprobe` 9.0.2 now and then lists nothing and still
    /// ends with 0: it does not clear the memory it keeps the interval in, and then reads the end it was not given.
    fn interval(self, seconds: u64) -> Option<String> {
        match self {
            Piece::Whole => None,
            Piece::Start => Some("%+60".to_string()),
            Piece::Middle => {
                let middle = seconds / 2;
                Some(format!("{}%{}", middle.saturating_sub(30), middle.saturating_add(30)))
            }
            Piece::End => Some(format!("{}%+86400", seconds.saturating_sub(60))),
        }
    }

    /// The part of the piece that is compared. `first` is the time of the first packet that `ffprobe` listed: it counts
    /// the minute of `Start` from there.
    fn part(self, seconds: u64, first: Option<i64>) -> Part {
        let ms = |seconds: u64| Some(i64::try_from(seconds.saturating_mul(1000)).unwrap_or(i64::MAX));
        let middle = seconds / 2;
        let (from, to) = match self {
            Piece::Whole => (None, None),
            Piece::Start => (None, Some(first.unwrap_or(0).saturating_add(50_000))),
            Piece::Middle => (ms(middle.saturating_sub(20)), ms(middle.saturating_add(20))),
            Piece::End => (ms(seconds.saturating_sub(50)), None),
        };
        Part { from, to }
    }

    /// Where the piece lies, in the sentences about a listing.
    fn place(self) -> &'static str {
        match self {
            Piece::Whole => "",
            Piece::Start => " at its start",
            Piece::Middle => " in its middle",
            Piece::End => " at its end",
        }
    }
}

/// The part of a piece that is compared: the times from `from` to `to`, both with it. None is the film's own first or
/// last packet.
#[derive(Clone, Copy)]
struct Part {
    from: Option<i64>,
    to: Option<i64>,
}

impl Part {
    fn holds(self, time: Option<i64>) -> bool {
        time.is_some_and(|time| self.from.is_none_or(|from| from <= time) && self.to.is_none_or(|to| time <= to))
    }

    /// Where the part lies in the rip's list of a track: from the first packet with a time in it to the last with one,
    /// and to the list's own first or last packet where the part begins or ends with the film. Empty when no packet
    /// has a time in it; a whole film's list needs none.
    fn of(self, rip: &[Packet]) -> Range<usize> {
        let first = match self.from {
            None => Some(0),
            Some(_) => rip.iter().position(|packet| self.holds(packet.time)),
        };
        let last = match self.to {
            None => rip.len().checked_sub(1),
            Some(_) => rip.iter().rposition(|packet| self.holds(packet.time)),
        };
        match (first, last) {
            (Some(first), Some(last)) => first..last + 1,
            _ => 0..0,
        }
    }

    /// Whether a packet of about this time lies in the part, `EDGE` inside its edges. A packet before the first time of
    /// all stands at the start of its list.
    fn holds_well(self, time: Option<i64>) -> bool {
        self.from.is_none_or(|from| time.is_some_and(|time| from.saturating_add(EDGE) <= time))
            && self.to.is_none_or(|to| time.is_none_or(|time| time <= to.saturating_sub(EDGE)))
    }
}

/// The arguments of a piece's listing: `-v error -fflags +noparse [-read_intervals <interval>] -show_entries
/// packet=stream_index,pts,dts,duration,size,flags,data_hash -show_data_hash murmur3 -of csv=p=0 -- <file>`. `seconds`
/// is the same for both files, see `pieces`, so that both are read at one place. Def: FM-5. Use: FM-5, FM-10.
pub fn piece_args(file: &Path, piece: Piece, seconds: u64) -> Vec<String> {
    let mut args: Vec<String> = ["-v", "error", "-fflags", "+noparse"].into_iter().map(String::from).collect();
    if let Some(interval) = piece.interval(seconds) {
        args.extend(["-read_intervals".to_string(), interval]);
    }
    let rest = [
        "-show_entries", "packet=stream_index,pts,dts,duration,size,flags,data_hash", "-show_data_hash", "murmur3",
        "-of", "csv=p=0", "--",
    ];
    args.extend(rest.into_iter().map(String::from));
    args.push(file.display().to_string());
    args
}

/// One packet of a listing.
#[derive(Clone, Debug)]
struct Packet {
    /// Its showing time. For a picture without one, as in VC-1, the stored decoding time (FM-R19).
    time: Option<i64>,
    /// How long it shows.
    length: Option<i64>,
    size: u64,
    /// Whether it is marked as a place to start from.
    starts: bool,
    /// Its checksum, as `ffprobe` wrote it.
    hash: Box<str>,
}

impl Packet {
    /// Whether the two are the same but for their times and lengths.
    fn same(&self, other: &Packet) -> bool {
        self.size == other.size && self.starts == other.starts && self.hash == other.hash
    }
}

/// What `ffprobe` listed of a piece: the packets of each track that was asked for, by its number, in the file's order.
/// Def: FM-5. Use: FM-5, FM-6, FM-13.
#[derive(Clone, Debug)]
pub struct PieceListing {
    tracks: BTreeMap<u32, Vec<Packet>>,
    /// The time of the first packet of all that has one, also of a track that was not asked for.
    first: Option<i64>,
}

impl PieceListing {
    /// How many packets of the track `stream` were listed; 0 for one that was not asked for. Def: FM-7. Use: FM-7,
    /// FM-13.
    pub fn packets(&self, stream: u32) -> usize {
        self.tracks.get(&stream).map_or(0, Vec::len)
    }
}

/// A listing while `ffprobe` prints it. Only the packets asked for are kept, never a line.
struct Reading {
    /// The file's name, for the sentences.
    file: String,
    video: Option<u32>,
    listing: PieceListing,
    /// The latest time of all packets, also of a track that was not asked for: how far the file was read.
    last: Option<i64>,
    lines: u64,
    /// The sentence about the first line that does not read.
    fault: Option<String>,
}

impl Reading {
    fn new(file: &Path, tracks: &[(u32, StreamKind)]) -> Reading {
        let video = tracks.iter().find(|(_, kind)| *kind == StreamKind::Video);
        Reading {
            file: file.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            video: video.map(|(stream, _)| *stream),
            listing: PieceListing {
                tracks: tracks.iter().map(|(stream, _)| (*stream, Vec::new())).collect(),
                first: None,
            },
            last: None,
            lines: 0,
            fault: None,
        }
    }

    /// Takes the next line, and says whether it is a packet's. One that does not read counts as such, and spoils the
    /// listing.
    fn line(&mut self, line: &str) -> bool {
        self.lines += 1;
        match self.packet(line) {
            Ok(Some((stream, packet))) => {
                self.listing.first = self.listing.first.or(packet.time);
                self.last = self.last.max(packet.time);
                if let Some(packets) = self.listing.tracks.get_mut(&stream) {
                    packets.push(packet);
                }
                true
            }
            Ok(None) => false,
            Err(what) => {
                let (at, file) = (self.lines, &self.file);
                self.fault.get_or_insert_with(|| format!("line {at} of what ffprobe printed for {file} {what}"));
                true
            }
        }
    }

    /// The packet of a line and its track's number. None for a line that does not begin with a number, which is side
    /// data; the same may stand behind the seven fields of a packet. The `Err` holds what is wrong with the line.
    fn packet(&self, line: &str) -> Result<Option<(u32, Packet)>, &'static str> {
        const ODD: &str = "does not read";
        let mut fields = line.split(',');
        let first = fields.next().unwrap_or_default();
        if first.is_empty() || !first.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(None);
        }
        let stream: u32 = first.parse().map_err(|_| ODD)?;
        let mut field = || fields.next().filter(|field| !field.is_empty()).ok_or(ODD);
        // `N/A` is a time or a length that is not there.
        let number = |field: &str| match field {
            "N/A" => Ok(None),
            digits => digits.parse::<i64>().map(Some).map_err(|_| ODD),
        };
        let (shown, decoded, length) = (number(field()?)?, number(field()?)?, number(field()?)?);
        let size = field()?.parse().map_err(|_| ODD)?;
        let starts = field()?.starts_with('K');
        let hash = field()?.into();
        let time = if self.video == Some(stream) {
            Some(shown.or(decoded).ok_or("is a picture without a time")?)
        } else {
            shown
        };
        Ok(Some((stream, Packet { time, length, size, starts, hash })))
    }

    /// The listing of a run that ended as if all were well. `Err` when a line does not read, when there is no picture
    /// at all or none before the part that is compared, since a jump can land too late, and when the read stopped
    /// before that part's end, or at the film's end before its start: `ffprobe` can stop in the middle of a file
    /// without a word (FM-R9). A packet of any track shows how far it read, since one picture may stand still for
    /// longer than the edge of a piece.
    ///
    /// A title without pictures, listed whole, has to hold a packet of a track that is kept, and none needs a time
    /// (FM-R33). Whether it holds all of them is for `miscounted` to say.
    fn end(self, piece: Piece, seconds: u64) -> Result<PieceListing, String> {
        if let Some(fault) = self.fault {
            return Err(fault);
        }
        let (part, place, file) = (piece.part(seconds, self.listing.first), piece.place(), self.file);
        if self.video.is_none() && piece == Piece::Whole {
            return match self.listing.tracks.values().all(Vec::is_empty) {
                true => Err(format!("{file} holds no packet of a track that is kept")),
                false => Ok(self.listing),
            };
        }
        let pictures = self.video.and_then(|video| self.listing.tracks.get(&video)).into_iter().flatten();
        let Some(first) = pictures.filter_map(|picture| picture.time).min() else {
            let none = if piece == Piece::Whole { "holds no picture" } else { "holds no picture in the piece" };
            return Err(format!("{file} {none}{place}"));
        };
        if part.to.or(part.from).is_some_and(|wanted| self.last < Some(wanted)) {
            Err(format!("{file} was not read to the end of the piece{place}"))
        } else if part.from.is_some_and(|from| from < first) {
            Err(format!("{file} holds no picture before the part to compare{place}"))
        } else {
            Ok(self.listing)
        }
    }
}

/// Lists `piece` of `file` with `ffprobe`, below normal priority and with no time limit; `seconds` as in `pieces`.
/// `tracks` are those that are kept, by their number in this file. Every one but the first video track may be empty;
/// without a video track, not all of them (FM-R33). Of the run only `<out>.stderr` and `<out>.exit.json` are stored
/// (FM-R20). `Err` holds, in this order: `CANCELLED`; `ffprobe printed no packet for stall_timeout_s and was killed`;
/// `ffprobe exited with code <c>`; the sentence of `not_read_to_its_end` (FM-R9); the number of the first line that
/// does not read, never its text, or that of a picture without any time (FM-R19); and that there is no picture, or no
/// packet at all of a title without pictures, that the read stopped before the end of the part that is compared, or
/// that it began after its start. Def: FM-5. Changed: FM-13. Use: FM-5, FM-6, FM-13.
pub fn read_piece(
    ctx: &ToolCtx,
    ffprobe: &Path,
    file: &Path,
    piece: Piece,
    seconds: u64,
    tracks: &[(u32, StreamKind)],
    out: &Path,
) -> io::Result<Result<PieceListing, String>> {
    let mut reading = Reading::new(file, tracks);
    let args = piece_args(file, piece, seconds);
    let ended = run_while_moving(ctx, ffprobe, &args, out, Keep::ErrorsOnly, &mut |line| reading.line(line))?;
    let run = match ended {
        Moving::Cancelled => return Ok(Err(CANCELLED.to_string())),
        Moving::Stalled => {
            return Ok(Err("ffprobe printed no packet for stall_timeout_s and was killed".to_string()));
        }
        Moving::Ended(run) => run,
    };
    Ok(if run.exit_code != Some(0) {
        Err(format!("ffprobe exited with code {}", code_text(run.exit_code)))
    } else if let Some(message) = not_read_to_its_end("ffprobe", file, out) {
        Err(message)
    } else {
        reading.end(piece, seconds)
    })
}

/// What speaks against the finished file in one piece, at most one sentence for each pair, about the first packet that
/// differs (FM-R18, FM-R19): `track 3 (audio): the packets at 0:59:12 differ` when its checksum, size or mark is
/// another, or when either file has a packet there that the other has not; `… the times differ from 0:59:12 on` when
/// only the time is another, or is missing in the finished file; and for subtitles `… the lengths differ from … on`.
/// `rip` and `finished` are the listings of `piece` in the two files, `seconds` is as in `pieces`. A track that one of
/// them was not asked for gives `… its packets were not read`. Def: FM-5. Use: FM-5, FM-6, FM-13.
pub fn piece_differences(
    pairs: &[TrackPair],
    piece: Piece,
    seconds: u64,
    rip: &PieceListing,
    finished: &PieceListing,
) -> Vec<String> {
    let part = piece.part(seconds, rip.first);
    let difference = |pair: &TrackPair| {
        let said = match (rip.tracks.get(&pair.rip), finished.tracks.get(&pair.finished)) {
            (Some(rip), Some(finished)) => track_difference(rip, finished, part, pair.kind == StreamKind::Subtitles)?,
            _ => "its packets were not read".to_string(),
        };
        Some(format!("{}: {said}", pair.name()))
    };
    pairs.iter().filter_map(difference).collect()
}

/// The difference in one track. The rip's list decides which packets are compared, `Part::of`. In the finished file
/// they begin with the packet that has the first one's time and checksum, and at the film's start with its first.
fn track_difference(rip: &[Packet], finished: &[Packet], part: Part, lengths: bool) -> Option<String> {
    let wanted = &rip[part.of(rip)];
    let first = match wanted.first() {
        Some(first) if part.from.is_some() => first,
        // Also for a track that has nothing in the part: then the finished file may have nothing there either.
        _ => return difference_from(0, wanted, finished, part, lengths),
    };
    // Two packets may fit, where FFmpeg gave a time to one that has none in the rip. Every packet is compared from
    // there on, so it does no harm to try both.
    let mut said = None;
    for (at, _) in finished.iter().enumerate().filter(|(_, own)| own.time == first.time && own.hash == first.hash) {
        let difference = difference_from(at, wanted, finished, part, lengths)?;
        said.get_or_insert(difference);
    }
    said.or_else(|| {
        let elsewhere = finished.iter().any(|own| own.same(first));
        Some(if elsewhere { times_differ(first.time) } else { packets_differ(first.time) })
    })
}

/// The first difference when the packets `wanted` of the rip are compared one by one with those of the finished file
/// from `at` on. None of the others there may lie within the part, and none at all after the film's end.
fn difference_from(at: usize, wanted: &[Packet], finished: &[Packet], part: Part, lengths: bool) -> Option<String> {
    // A packet without a time is named by the last one before it.
    let mut near = wanted.iter().find_map(|packet| packet.time);
    for (packet, place) in wanted.iter().zip(at..) {
        near = packet.time.or(near);
        let Some(own) = finished.get(place).filter(|own| own.same(packet)) else {
            return Some(packets_differ(near));
        };
        if packet.time.is_some() && own.time != packet.time {
            return Some(times_differ(near));
        }
        if lengths && own.length != packet.length {
            return Some(format!("the lengths differ from {} on", clock(near)));
        }
    }
    let compared = at..at + wanted.len();
    let mut near = None;
    for (place, own) in finished.iter().enumerate() {
        near = own.time.or(near);
        let after_the_end = part.to.is_none() && !compared.is_empty() && place >= compared.end;
        if !compared.contains(&place) && (after_the_end || part.holds_well(near)) {
            return Some(packets_differ(near));
        }
    }
    None
}

/// What speaks against `listing`, that of a whole file (`Piece::Whole`), when it does not hold as many packets of each
/// kept track as FFmpeg read of the rip or wrote into the finished file: `ffprobe listed 1199 packets of track 3
/// (audio) in the rip, and ffmpeg read 1200`. `ffprobe` can stop in the middle of a file without a word (FM-R9), and
/// the listing of a whole file has no end that shows it, as those of the first and the middle piece have. So this is a
/// failed read of that file and no difference (FM-R34). Def: FM-13. Use: FM-13.
pub fn miscounted(pairs: &[TrackPair], side: Side, listing: &PieceListing, counts: &CopyCounts) -> Option<String> {
    pairs.iter().find_map(|pair| {
        let (counts, done) = match side {
            Side::Rip => (&counts.read, "read"),
            Side::Finished => (&counts.written, "wrote"),
        };
        let (track, _) = pair.on(side);
        let listed = listing.packets(track) as u64;
        let counted = counts.get(&track).map_or(0, |count| count.packets);
        let sentence = || {
            let (track, file) = (pair.name(), side.name());
            format!("ffprobe listed {listed} packets of {track} in {file}, and ffmpeg {done} {counted}")
        };
        (listed != counted).then(sentence)
    })
}

fn packets_differ(time: Option<i64>) -> String {
    format!("the packets at {} differ", clock(time))
}

fn times_differ(time: Option<i64>) -> String {
    format!("the times differ from {} on", clock(time))
}

/// A time as `0:59:12`; the film's start when none is known.
fn clock(time: Option<i64>) -> String {
    let seconds = time.unwrap_or(0).max(0) / 1000;
    format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

#[cfg(test)]
mod tests {
    use super::super::TrackCount;
    use super::*;
    use serde_json::json;

    /// The made-up film: 300 seconds. So `Start` compares up to 50 s, `Middle` 130 s to 170 s, `End` from 250 s on.
    const SECONDS: u64 = 300;
    const FILM: [Piece; 3] = [Piece::Start, Piece::Middle, Piece::End];

    /// One packet of a made-up film.
    #[derive(Clone, Debug)]
    struct Made {
        stream: u32,
        pts: Option<i64>,
        dts: Option<i64>,
        length: Option<i64>,
        size: u64,
        key: bool,
        hash: String,
    }

    /// The rip: a picture every 100 ms, stored in the order 0, 300, 100, 200, of which the first is one to start from;
    /// two sound tracks, 1 and 2, with a packet every 100 ms; and subtitles, track 3, every 10 seconds from 5 s on.
    fn rip() -> Vec<Made> {
        let made = |stream: u32, time: i64, length: i64, key: bool| Made {
            stream, pts: Some(time), dts: None, length: Some(length), size: 1000 + u64::from(stream), key,
            hash: format!("murmur3:{stream}-{time}"),
        };
        let mut film = Vec::new();
        for start in (0..SECONDS as i64 * 1000).step_by(400) {
            for (at, order) in [0, 300, 100, 200].into_iter().enumerate() {
                let stored = start + at as i64 * 100;
                film.push(made(0, start + order, 41, at == 0));
                film.extend([made(1, stored, 100, true), made(2, stored, 100, true)]);
                if stored % 10_000 == 5000 {
                    film.push(made(3, stored, 2000, true));
                }
            }
        }
        film
    }

    /// A good copy of `rip`: the sound tracks changed places, and each run of four packets is stored in another order.
    fn copy(rip: &[Made]) -> Vec<Made> {
        let mut film = rip.to_vec();
        for packet in &mut film {
            packet.stream = [0, 2, 1, 3][packet.stream as usize];
        }
        for run in film.chunks_mut(4) {
            run.sort_by_key(|packet| std::cmp::Reverse(packet.stream));
        }
        film
    }

    const PAIRS: [TrackPair; 4] = [
        TrackPair { rip: 0, finished: 0, kind: StreamKind::Video },
        TrackPair { rip: 2, finished: 1, kind: StreamKind::Audio },
        TrackPair { rip: 1, finished: 2, kind: StreamKind::Audio },
        TrackPair { rip: 3, finished: 3, kind: StreamKind::Subtitles },
    ];

    /// What `ffprobe` prints of `film` for the interval of `piece`. A jump lands on the last picture to start from that
    /// is at least `early` ms before the place asked for. The read ends at the first packet of any track that is not
    /// before the interval's end, and `+` counts that end from the first packet that was read.
    fn printed(film: &[Made], piece: Piece, early: i64) -> String {
        let interval = piece.interval(SECONDS).unwrap_or_else(|| "%".to_string());
        let (start, end) = interval.split_once('%').unwrap();
        let ms = |seconds: &str| seconds.parse::<i64>().unwrap() * 1000;
        let lands = |packet: &Made| {
            packet.stream == 0 && packet.key && packet.pts.is_some_and(|pts| pts <= ms(start) - early)
        };
        let from = if start.is_empty() { 0 } else { film.iter().rposition(lands).unwrap() };
        let film = &film[from..];
        let first = film.iter().find_map(|packet| packet.pts).unwrap();
        let until = match end.strip_prefix('+') {
            Some(after) => first + ms(after),
            None if end.is_empty() => i64::MAX,
            None => ms(end),
        };
        let to = film.iter().position(|packet| packet.pts.is_some_and(|pts| pts >= until));
        lines(&film[..to.unwrap_or(film.len())])
    }

    fn lines(film: &[Made]) -> String {
        let number = |number: Option<i64>| number.map_or_else(|| "N/A".to_string(), |number| number.to_string());
        let line = |packet: &Made| {
            let (pts, dts, length) = (number(packet.pts), number(packet.dts), number(packet.length));
            let mark = if packet.key { "K__" } else { "___" };
            format!("{},{pts},{dts},{length},{},{mark},{}\n", packet.stream, packet.size, packet.hash)
        };
        film.iter().map(line).collect()
    }

    /// The listing that `read_piece` makes of `printed`, for all four tracks.
    fn listing(printed: &str, piece: Piece) -> Result<PieceListing, String> {
        let audio = StreamKind::Audio;
        listing_of(&[(0, StreamKind::Video), (1, audio), (2, audio), (3, StreamKind::Subtitles)], printed, piece)
    }

    fn listing_of(tracks: &[(u32, StreamKind)], printed: &str, piece: Piece) -> Result<PieceListing, String> {
        let mut reading = Reading::new(&Path::new("staging").join("film.mkv"), tracks);
        for line in printed.lines() {
            reading.line(line);
        }
        reading.end(piece, SECONDS)
    }

    /// The differences between a piece of `rip` and of `finished`, where the jump lands 0.4 s earlier.
    fn differences(rip: &[Made], finished: &[Made], piece: Piece) -> Vec<String> {
        let rip = listing(&printed(rip, piece, 0), piece).unwrap();
        let finished = listing(&printed(finished, piece, 400), piece).unwrap();
        piece_differences(&PAIRS, piece, SECONDS, &rip, &finished)
    }

    /// The same after `change` was made to a good copy.
    fn after(piece: Piece, change: impl FnOnce(&mut Vec<Made>)) -> Vec<String> {
        let rip = rip();
        let mut finished = copy(&rip);
        change(&mut finished);
        differences(&rip, &finished, piece)
    }

    /// The place of the packet of `stream` at `time`.
    fn place(film: &[Made], stream: u32, time: i64) -> usize {
        film.iter().position(|packet| packet.stream == stream && packet.pts == Some(time)).unwrap()
    }

    #[test]
    fn a_short_film_is_one_piece() {
        let whole = [Piece::Whole];
        for (seconds, expected) in [(0, &whole[..]), (239, &whole), (240, &FILM), (7200, &FILM)] {
            assert_eq!(pieces(seconds, &PAIRS), expected, "{seconds}");
        }
    }

    /// The pieces lie by MakeMKV's length of the pictures. Another track's does not count, and the file's stands in
    /// where MakeMKV's is missing or does not read.
    #[test]
    fn the_length_is_that_of_the_pictures() {
        let rip = |pictures: serde_json::Value| -> MkvmergeIdent {
            let sound = json!({"tag_duration": "09:00:00.000000000"});
            serde_json::from_value(json!({
                "tracks": [
                    {"id": 0, "type": "audio", "codec": "AC-3", "properties": sound},
                    {"id": 1, "type": "video", "codec": "VC-1", "properties": pictures},
                ],
                "chapters": [], "container": {"properties": {"duration": 7_201_900_000_000_i64}}
            }))
            .unwrap()
        };
        assert_eq!(picture_seconds(&rip(json!({}))), 7201);
        for (length, seconds) in [("01:30:00.250000000", 5400), ("0:01:40", 100), ("odd", 7201)] {
            assert_eq!(picture_seconds(&rip(json!({"tag_duration": length}))), seconds, "{length}");
        }
        assert_eq!(picture_seconds(&MkvmergeIdent::default()), 0);
    }

    #[test]
    fn the_arguments_of_each_piece() {
        let entries = "packet=stream_index,pts,dts,duration,size,flags,data_hash";
        for (piece, seconds, interval) in [
            (Piece::Whole, 7201, None),
            (Piece::Start, 7201, Some("%+60")),
            (Piece::Middle, 7201, Some("3570%3630")),
            (Piece::End, 7201, Some("7141%+86400")),
            (Piece::Middle, 240, Some("90%150")),
            // No film has these lengths with these pieces, and none makes a panic.
            (Piece::Middle, 0, Some("0%30")),
            (Piece::End, 0, Some("0%+86400")),
        ] {
            let mut expected = vec!["-v", "error", "-fflags", "+noparse"];
            expected.extend(interval.into_iter().flat_map(|interval| ["-read_intervals", interval]));
            expected.extend(["-show_entries", entries, "-show_data_hash", "murmur3", "-of", "csv=p=0", "--", "a.mkv"]);
            assert_eq!(piece_args(Path::new("a.mkv"), piece, seconds), expected, "{piece:?} {seconds}");
        }
    }

    /// FM-R18: the jump into the finished file lands 0.4 s earlier, so its list starts earlier, and it may end earlier.
    /// The sound tracks are stored in another place between the pictures.
    #[test]
    fn the_edges_of_a_piece_are_not_compared() {
        let (rip, finished) = (rip(), copy(&rip()));
        for piece in FILM {
            assert_eq!(differences(&rip, &finished, piece), Vec::<String>::new(), "{piece:?}");
        }
        let (of_rip, of_finished) =
            (printed(&rip, Piece::Middle, 0), printed(&finished, Piece::Middle, 400));
        assert!(of_rip.starts_with("0,120000,") && of_finished.contains("0,119600,"), "both start at one place");
        let earlier = &of_finished[..of_finished.find("\n0,179600,").unwrap() + 1];
        assert!(of_rip.contains("\n0,179900,") && !earlier.contains("\n0,179900,"), "both end at one place");
        let list = |printed: &str| listing(printed, Piece::Middle).unwrap();
        let said = piece_differences(&PAIRS, Piece::Middle, SECONDS, &list(&of_rip), &list(earlier));
        assert_eq!(said, Vec::<String>::new());
        // What differs out there is not seen, and the counts of the whole file are there for it.
        for (piece, time) in [(Piece::Start, 50_100), (Piece::Middle, 129_900), (Piece::Middle, 170_100),
            (Piece::End, 249_900)] {
            let change = |film: &mut Vec<Made>| {
                let at = place(film, 1, time);
                film[at].hash = "murmur3:other".to_string();
            };
            assert_eq!(after(piece, change), Vec::<String>::new(), "{piece:?} {time}");
        }
    }

    /// Where the places to start from are far apart, a jump lands long before the one asked for. The end of the piece
    /// is fixed, so the part that is compared is still read whole, in the rip as in the finished file.
    #[test]
    fn a_jump_that_lands_long_before_refuses_no_good_film() {
        let (rip, finished) = (rip(), copy(&rip()));
        for piece in [Piece::Middle, Piece::End] {
            for (of_rip, of_finished) in [(12_000, 0), (0, 12_000), (12_000, 30_000)] {
                let list = |film: &[Made], early: i64| listing(&printed(film, piece, early), piece).unwrap();
                let (rip, finished) = (list(&rip, of_rip), list(&finished, of_finished));
                let said = piece_differences(&PAIRS, piece, SECONDS, &rip, &finished);
                assert_eq!(said, Vec::<String>::new(), "{piece:?} {of_rip} {of_finished}");
            }
        }
    }

    /// One picture may stand still for longer than the edge of a piece, as in a film's credits. The sound beside it
    /// shows how far the file was read.
    #[test]
    fn a_long_still_refuses_no_good_film() {
        let stands_still = |time: i64| {
            (41_200..65_200).contains(&time) || (161_200..185_200).contains(&time) || time > 244_000
        };
        let mut rip = rip();
        let moving = rip.clone();
        rip.retain(|packet| packet.stream != 0 || !stands_still(packet.pts.unwrap()));
        for (piece, end, place, clock) in [
            (Piece::Start, 50_000, "at its start", "0:00:41"),
            (Piece::Middle, 170_000, "in its middle", "0:02:41"),
            (Piece::End, 250_000, "at its end", "0:04:10"),
        ] {
            assert_eq!(differences(&rip, &copy(&rip), piece), Vec::<String>::new(), "{piece:?}");
            // A read that stops before that is seen by the sound too.
            let mut short = rip.clone();
            short.retain(|packet| packet.pts < Some(end));
            let said = listing(&printed(&short, piece, 0), piece).unwrap_err();
            assert_eq!(said, format!("film.mkv was not read to the end of the piece {place}"));
            // Pictures that only one of the two files has there are a difference.
            let picture = [format!("track 1 (video): the packets at {clock} differ")];
            assert_eq!(differences(&moving, &copy(&rip), piece), picture, "{piece:?}: missing in the file");
            assert_eq!(differences(&rip, &copy(&moving), piece), picture, "{piece:?}: missing in the rip");
        }
    }

    /// The first piece begins with the film's first packet, whatever its time is: `%+60` counts from there too.
    #[test]
    fn a_film_that_begins_late_is_compared_from_its_first_packet() {
        let late = |by: i64| {
            let mut film = rip();
            film.iter_mut().for_each(|packet| packet.pts = packet.pts.map(|pts| pts + by));
            film
        };
        let rip = late(60_000);
        assert_eq!(differences(&rip, &copy(&rip), Piece::Start), Vec::<String>::new());
        for (time, seen) in [(60_000, Some("0:01:00")), (110_000, Some("0:01:50")), (110_100, None)] {
            let mut finished = copy(&rip);
            let at = place(&finished, 1, time);
            finished[at].hash = "murmur3:other".to_string();
            let said: Vec<String> =
                seen.iter().map(|clock| format!("track 2 (audio): the packets at {clock} differ")).collect();
            assert_eq!(differences(&rip, &finished, Piece::Start), said, "{time}");
        }
        let mut short = rip.clone();
        short.retain(|packet| packet.pts < Some(110_000));
        let said = listing(&printed(&short, Piece::Start, 0), Piece::Start).unwrap_err();
        assert_eq!(said, "film.mkv was not read to the end of the piece at its start");
        // A track of the rip that is not kept begins 20 seconds before the others, so the read of the rip ends 20
        // seconds before that of the finished file, and both reached far enough.
        let kept = late(20_000);
        let dropped = |time: i64| Made { stream: 4, pts: Some(time), ..kept[1].clone() };
        let rip: Vec<Made> = (0..20_000).step_by(100).map(dropped).chain(kept.iter().cloned()).collect();
        assert_eq!(differences(&rip, &copy(&kept), Piece::Start), Vec::<String>::new());
    }

    /// The length is that of the pictures. `End` has no end, so sound that runs on after them is read and compared.
    #[test]
    fn sound_after_the_last_picture_is_compared() {
        let mut rip = rip();
        for time in (SECONDS as i64 * 1000..330_000).step_by(100) {
            let at = place(&rip, 1, time - 100);
            rip.push(Made { pts: Some(time), hash: format!("murmur3:1-{time}"), ..rip[at].clone() });
        }
        let mut finished = copy(&rip);
        assert_eq!(differences(&rip, &finished, Piece::End), Vec::<String>::new());
        let at = place(&finished, 2, 320_000);
        finished[at].size += 1;
        assert_eq!(differences(&rip, &finished, Piece::End), ["track 3 (audio): the packets at 0:05:20 differ"]);
        finished.truncate(at);
        assert_eq!(differences(&rip, &finished, Piece::End), ["track 3 (audio): the packets at 0:05:20 differ"]);
    }

    /// Each track is compared by itself, so its packets may stand elsewhere between those of the others.
    #[test]
    fn packets_of_two_tracks_may_be_mixed_otherwise() {
        let rip = "0,0,N/A,41,9,K__,murmur3:a\n1,0,0,32,5,K__,murmur3:b\n2,0,0,32,5,K__,murmur3:c\n\
            0,42,N/A,41,9,___,murmur3:d\n1,32,32,32,5,K__,murmur3:e\n2,32,32,32,5,K__,murmur3:f\n";
        let finished = "2,0,0,32,5,K__,murmur3:b\n2,32,32,32,5,K__,murmur3:e\n0,0,N/A,41,9,K__,murmur3:a\n\
            0,42,N/A,41,9,___,murmur3:d\n1,0,0,32,5,K__,murmur3:c\n1,32,32,32,5,K__,murmur3:f\n";
        let list = |printed: &str| listing(printed, Piece::Whole).unwrap();
        let differences = |finished: &str| piece_differences(&PAIRS, Piece::Whole, 1, &list(rip), &list(finished));
        assert_eq!(differences(finished), Vec::<String>::new());
        // Within a track the order counts.
        let turned = finished.replacen("2,0,0,32,5,K__,murmur3:b\n2,32,32,32,5,K__,murmur3:e\n",
            "2,32,32,32,5,K__,murmur3:e\n2,0,0,32,5,K__,murmur3:b\n", 1);
        assert_eq!(differences(&turned), ["track 3 (audio): the packets at 0:00:00 differ"]);
    }

    #[test]
    fn the_packets_of_each_track_are_counted() {
        let list = listing("0,0,N/A,41,9,K__,murmur3:a\n1,0,0,32,5,K__,murmur3:b\n0,42,N/A,41,9,___,murmur3:d\n",
            Piece::Whole).unwrap();
        // Track 2 was asked for and has none, track 9 was not asked for.
        assert_eq!([0, 1, 2, 9].map(|stream| list.packets(stream)), [2, 1, 0, 0]);
    }

    /// The first sentence: another hash, size or mark, a packet that is not there, and one too many.
    /// FM-R34: in both files `ffprobe` may stop at one place without a word, and the lists are equal then.
    #[test]
    fn a_whole_file_is_held_against_ffmpegs_counts() {
        let rip = rip();
        let short: Vec<Made> = rip.iter().filter(|packet| packet.pts < Some(100_000)).cloned().collect();
        let list = |film: &[Made]| listing(&lines(film), Piece::Whole).unwrap();
        let (whole, copied) = (list(&rip), list(&copy(&rip)));
        let count = |packets: u64| TrackCount { packets, bytes: 1 };
        let all = |sound: u64, text: u64| {
            CopyCounts {
                read: [(0, count(3000)), (1, count(3000)), (2, count(sound)), (3, count(text))].into(),
                written: [(0, count(3000)), (1, count(sound)), (2, count(3000)), (3, count(text))].into(),
            }
        };
        let counts = all(3000, 30);
        assert_eq!(miscounted(&PAIRS, Side::Rip, &whole, &counts), None);
        assert_eq!(miscounted(&PAIRS, Side::Finished, &copied, &counts), None);
        assert_eq!(piece_differences(&PAIRS, Piece::Whole, SECONDS, &list(&short), &list(&copy(&short))), [""; 0]);
        for (side, listing) in [(Side::Rip, list(&short)), (Side::Finished, list(&copy(&short)))] {
            let done = if side == Side::Rip { "read" } else { "wrote" };
            let name = side.name();
            let said = format!("ffprobe listed 1000 packets of track 1 (video) in {name}, and ffmpeg {done} 3000");
            assert_eq!(miscounted(&PAIRS, side, &listing, &counts), Some(said));
        }
        // More than FFmpeg read is as wrong, and each track is looked at by its number in that file.
        assert_eq!(miscounted(&PAIRS, Side::Rip, &whole, &all(2999, 30)).unwrap(),
            "ffprobe listed 3000 packets of track 2 (audio) in the rip, and ffmpeg read 2999");
        assert_eq!(miscounted(&PAIRS, Side::Finished, &copied, &all(3000, 31)).unwrap(),
            "ffprobe listed 30 packets of track 4 (subtitles) in the finished file, and ffmpeg wrote 31");
        // The rip's other tracks do not matter.
        let mut more = counts;
        more.read.insert(4, count(7));
        assert_eq!(miscounted(&PAIRS, Side::Rip, &whole, &more), None);
    }

    #[test]
    fn packets_that_differ_are_named_by_their_time() {
        for (piece, time, clock) in [
            (Piece::Start, 0, "0:00:00"), (Piece::Start, 20_000, "0:00:20"), (Piece::Start, 50_000, "0:00:50"),
            (Piece::Middle, 130_000, "0:02:10"), (Piece::Middle, 150_000, "0:02:30"),
            (Piece::Middle, 170_000, "0:02:50"),
            (Piece::End, 250_000, "0:04:10"), (Piece::End, 290_000, "0:04:50"), (Piece::End, 299_900, "0:04:59"),
        ] {
            let changes: [(&str, fn(&mut Vec<Made>, usize)); 4] = [
                ("hash", |film, at| film[at].hash = "murmur3:other".to_string()),
                ("size", |film, at| film[at].size += 1),
                ("mark", |film, at| film[at].key = !film[at].key),
                ("gone", |film, at| drop(film.remove(at))),
            ];
            for (what, change) in changes {
                let said = after(piece, |film| {
                    let at = place(film, 1, time);
                    change(film, at);
                });
                assert_eq!(said, [format!("track 2 (audio): the packets at {clock} differ")], "{piece:?} {time} {what}");
            }
        }
        // The same for a picture and a subtitle, which has none beside it in the range's first seconds.
        let gone = |stream: u32, time: i64| after(Piece::Middle, |film| {
            let at = place(film, stream, time);
            film.remove(at);
        });
        assert_eq!(gone(0, 140_100), ["track 1 (video): the packets at 0:02:20 differ"]);
        assert_eq!(gone(3, 135_000), ["track 4 (subtitles): the packets at 0:02:15 differ"]);
        assert_eq!(gone(3, 165_000), ["track 4 (subtitles): the packets at 0:02:45 differ"]);
    }

    /// At the film's start and end, and in a short film, no packet may stand before or after the rip's; within a part
    /// that is compared none may be added either.
    #[test]
    fn a_packet_too_many_is_a_difference() {
        let more = |piece: Piece, before: bool, time: i64, own: Option<i64>| after(piece, |film| {
            let at = place(film, 1, time);
            let added = Made { pts: own, hash: "murmur3:other".to_string(), ..film[at].clone() };
            film.insert(if before { at } else { at + 1 }, added);
        });
        let differs = |clock: &str| [format!("track 2 (audio): the packets at {clock} differ")];
        assert_eq!(more(Piece::Start, true, 0, Some(0)), differs("0:00:00"));
        assert_eq!(more(Piece::End, false, 299_900, Some(299_950)), differs("0:04:59"));
        assert_eq!(more(Piece::End, false, 299_900, None), differs("0:04:59"), "it has no time");
        assert_eq!(more(Piece::Middle, false, 150_000, Some(150_050)), differs("0:02:30"));
        // The same right behind the film's last subtitle, which stands near the edge of the part.
        let last = "0,249000,N/A,41,9,K__,murmur3:a\n3,250100,250100,90,7,K__,murmur3:b\n0,299900,N/A,41,9,___,murmur3:c\n";
        let one_more = format!("{last}3,250300,250300,90,7,K__,murmur3:b\n");
        let list = |printed: &str| listing(printed, Piece::End).unwrap();
        let said = |finished: &str| piece_differences(&PAIRS, Piece::End, SECONDS, &list(last), &list(finished));
        assert_eq!(said(last), Vec::<String>::new());
        assert_eq!(said(&one_more), ["track 4 (subtitles): the packets at 0:04:10 differ"]);
        // Subtitles are few: this one comes before the first of the rip's in the range.
        let early = after(Piece::Middle, |film| {
            let at = place(film, 3, 135_000);
            film.insert(at, Made { pts: Some(132_000), hash: "murmur3:other".to_string(), ..film[at].clone() });
        });
        assert_eq!(early, ["track 4 (subtitles): the packets at 0:02:12 differ"]);
    }

    /// The second sentence: only the time is another.
    #[test]
    fn times_that_differ_are_named_from_the_first_on() {
        for (piece, from, clock) in [
            (Piece::Start, 20_000, "0:00:20"), (Piece::Middle, 150_000, "0:02:30"), (Piece::End, 299_900, "0:04:59"),
        ] {
            let said = after(piece, |film| {
                for packet in film.iter_mut().filter(|packet| packet.stream == 2) {
                    packet.pts = packet.pts.map(|pts| if pts >= from { pts + 1 } else { pts });
                }
            });
            assert_eq!(said, [format!("track 3 (audio): the times differ from {clock} on")], "{piece:?}");
        }
    }

    /// Every packet is there, 3 ms late: then no packet of the finished file has the time of the rip's first one.
    #[test]
    fn times_off_by_three_milliseconds_are_seen() {
        for (piece, clock) in [(Piece::Start, "0:00:00"), (Piece::Middle, "0:02:10"), (Piece::End, "0:04:10")] {
            for off in [3, -3] {
                let said = after(piece, |film| {
                    for packet in film.iter_mut() {
                        packet.pts = packet.pts.map(|pts| pts + off);
                    }
                });
                // The first subtitles of the two later pieces are at 2:15 and 4:15.
                let subtitles = clock.replace(":10", ":15").replace("0:00:00", "0:00:05");
                let expected = [("1 (video)", clock), ("2 (audio)", clock), ("3 (audio)", clock),
                    ("4 (subtitles)", subtitles.as_str())]
                    .map(|(track, clock)| format!("track {track}: the times differ from {clock} on"));
                assert_eq!(said, expected, "{piece:?} {off}");
            }
        }
    }

    /// The same where every time is there, with the next packet: the checksum tells which packet is the first.
    #[test]
    fn times_off_by_a_whole_packet_are_seen() {
        for (piece, clock) in [(Piece::Start, "0:00:00"), (Piece::Middle, "0:02:10"), (Piece::End, "0:04:10")] {
            let said = after(piece, |film| {
                for packet in film.iter_mut().filter(|packet| packet.stream == 1) {
                    packet.pts = packet.pts.map(|pts| pts + 100);
                }
            });
            assert_eq!(said, [format!("track 2 (audio): the times differ from {clock} on")], "{piece:?}");
        }
    }

    /// The third sentence, for subtitles alone.
    #[test]
    fn a_subtitle_that_shows_longer_is_a_difference() {
        for length in [Some(2500), None] {
            let said = after(Piece::Middle, |film| {
                let at = place(film, 3, 145_000);
                film[at].length = length;
            });
            assert_eq!(said, ["track 4 (subtitles): the lengths differ from 0:02:25 on"], "{length:?}");
        }
    }

    /// FM-R19: the header field that gives them is not written for most kinds of sound.
    #[test]
    fn sound_lengths_are_not_compared() {
        for piece in FILM {
            let said = after(piece, |film| {
                for packet in film.iter_mut().filter(|packet| packet.stream != 3) {
                    packet.length = None;
                }
            });
            assert_eq!(said, Vec::<String>::new(), "{piece:?}");
        }
    }

    /// FM-R19: about a sixth of the TrueHD packets have no time in the rip, and FFmpeg gives them one in the copy.
    #[test]
    fn a_sound_time_missing_in_the_rip_is_not_compared() {
        for without in [0, 1] {
            // Every second packet of track 2, the film's first one among them or not.
            let mut film = rip();
            let mut finished = copy(&film);
            for (at, packet) in film.iter_mut().filter(|packet| packet.stream == 2).enumerate() {
                if at % 2 == without {
                    packet.pts = None;
                }
            }
            for piece in FILM {
                assert_eq!(differences(&film, &finished, piece), Vec::<String>::new(), "{without} {piece:?}");
            }
            // The rest of such a packet is compared.
            let at = place(&finished, 1, 150_000 + 100 * without as i64);
            finished[at].size += 1;
            let said = differences(&film, &finished, Piece::Middle);
            // It is named by the last time before it, 0:02:29.9 for the one at 0:02:30.
            let clock = ["0:02:29", "0:02:30"][without];
            assert_eq!(said, [format!("track 2 (audio): the packets at {clock} differ")]);
        }
    }

    /// Silence: a packet without a time in the rip got the time of the next one in the copy, and both are equal. So
    /// two packets of the finished file have the time and the hash of the rip's first one in the range.
    #[test]
    fn two_places_to_begin_are_both_tried() {
        let mut film = rip();
        for packet in film.iter_mut().filter(|packet| packet.stream == 2) {
            packet.hash = "murmur3:silence".to_string();
        }
        let mut finished = copy(&film);
        let other = |finished: &[Made]| {
            let mut finished = finished.to_vec();
            let later = place(&finished, 1, 140_000);
            finished[later].hash = "murmur3:other".to_string();
            finished
        };
        assert_eq!(differences(&film, &other(&finished), Piece::Middle),
            ["track 2 (audio): the packets at 0:02:20 differ"], "equal packets everywhere do not confuse it");
        let before = place(&film, 2, 129_900);
        film[before].pts = None;
        let before = place(&finished, 1, 129_900);
        finished[before].pts = Some(130_000);
        assert_eq!(differences(&film, &finished, Piece::Middle), Vec::<String>::new());
        assert_eq!(differences(&film, &other(&finished), Piece::Middle).len(), 1);
    }

    #[test]
    fn a_time_missing_in_the_file_is_a_difference() {
        for (piece, time, clock) in [
            (Piece::Start, 0, "0:00:00"), (Piece::Middle, 130_000, "0:02:10"), (Piece::Middle, 150_000, "0:02:30"),
        ] {
            let said = after(piece, |film| {
                let at = place(film, 1, time);
                film[at].pts = None;
            });
            assert_eq!(said, [format!("track 2 (audio): the times differ from {clock} on")], "{piece:?} {time}");
        }
    }

    /// VC-1 has no showing times: `ffprobe` gives the stored ones as decoding times (FM-R12).
    #[test]
    fn a_picture_without_a_showing_time_uses_the_stored_one() {
        let whole = |second: i64| format!("0,N/A,0,41,9,K__,murmur3:a\n0,N/A,{second},41,9,___,murmur3:b\n");
        let list = |second: i64| listing(&whole(second), Piece::Whole).unwrap();
        let differences = |second: i64| piece_differences(&PAIRS, Piece::Whole, 1, &list(42), &list(second));
        assert_eq!(differences(42), Vec::<String>::new());
        assert_eq!(differences(45), ["track 1 (video): the times differ from 0:00:00 on"]);
        // The showing time counts where both are there, and sound has no other.
        let both = "0,0,7,41,9,K__,murmur3:a\n0,42,8,41,9,___,murmur3:b\n";
        let said = piece_differences(&PAIRS, Piece::Whole, 1, &list(42), &listing(both, Piece::Whole).unwrap());
        assert_eq!(said, Vec::<String>::new());
        let sound = |dts: i64| listing(&format!("0,0,0,41,9,K__,murmur3:a\n1,N/A,{dts},32,5,K__,murmur3:b\n"),
            Piece::Whole).unwrap();
        assert_eq!(piece_differences(&PAIRS, Piece::Whole, 1, &sound(1), &sound(2)).len(), 2, "another track each");
        let same = [TrackPair { rip: 1, finished: 1, kind: StreamKind::Audio }];
        assert_eq!(piece_differences(&same, Piece::Whole, 1, &sound(1), &sound(2)), Vec::<String>::new());
    }

    #[test]
    fn a_picture_without_any_time_is_an_error() {
        let printed = "0,0,0,41,9,K__,murmur3:a\n1,N/A,N/A,32,5,K__,murmur3:b\n0,N/A,N/A,41,9,___,murmur3:c\n";
        assert_eq!(listing(printed, Piece::Whole).unwrap_err(),
            "line 3 of what ffprobe printed for film.mkv is a picture without a time");
    }

    #[test]
    fn a_piece_without_pictures_is_an_error() {
        let sound = "1,0,0,32,5,K__,murmur3:b\n";
        for (piece, said) in [
            (Piece::Whole, "film.mkv holds no picture"),
            (Piece::Start, "film.mkv holds no picture in the piece at its start"),
            (Piece::Middle, "film.mkv holds no picture in the piece in its middle"),
            (Piece::End, "film.mkv holds no picture in the piece at its end"),
        ] {
            for printed in ["", sound] {
                assert_eq!(listing(printed, piece).unwrap_err(), said, "{printed}");
            }
        }
    }

    /// FM-R33: a title may be sound alone. It is compared whole, however long it is, and no packet of it needs a time.
    #[test]
    fn a_title_without_pictures_is_compared_whole() {
        let pairs = [TrackPair { rip: 1, finished: 0, kind: StreamKind::Audio },
            TrackPair { rip: 2, finished: 1, kind: StreamKind::Subtitles }];
        for seconds in [0, 30, 240, 7200] {
            assert_eq!(pieces(seconds, &pairs), [Piece::Whole], "{seconds}");
            assert_eq!(pieces(seconds, &pairs[..0]), [Piece::Whole], "{seconds}");
        }
        let list = |side: Side, printed: &str, piece: Piece| {
            let tracks: Vec<(u32, StreamKind)> = pairs.iter().map(|pair| pair.on(side)).collect();
            listing_of(&tracks, printed, piece)
        };
        let rip = "1,0,0,32,5,K__,murmur3:a\n1,N/A,N/A,32,6,K__,murmur3:b\n";
        let whole = list(Side::Rip, rip, Piece::Whole).unwrap();
        assert_eq!([1, 2].map(|track| whole.packets(track)), [2, 0], "one of the tracks may be empty");
        let untimed = list(Side::Rip, "1,N/A,N/A,N/A,5,K__,murmur3:a\n", Piece::Whole).unwrap();
        assert_eq!(untimed.packets(1), 1);

        // Nothing of a track that is kept: `ffprobe` can stop without a word (FM-R9), and this may hold for both files.
        for nothing in ["", "0,0,0,41,9,K__,murmur3:a\n5,0,0,32,5,K__,murmur3:b\n"] {
            let said = list(Side::Rip, nothing, Piece::Whole).unwrap_err();
            assert_eq!(said, "film.mkv holds no packet of a track that is kept", "{nothing}");
        }
        // A piece has to hold pictures, which say how far it was read.
        assert_eq!(list(Side::Rip, rip, Piece::Start).unwrap_err(),
            "film.mkv holds no picture in the piece at its start");

        let copy = "0,0,0,32,5,K__,murmur3:a\n0,32,32,32,6,K__,murmur3:b\n";
        let differences = |copy: &str| {
            piece_differences(&pairs, Piece::Whole, 7200, &whole, &list(Side::Finished, copy, Piece::Whole).unwrap())
        };
        assert_eq!(differences(copy), [""; 0]);
        let differs = "track 1 (audio): the packets at 0:00:00 differ";
        assert_eq!(differences(&copy.replace("murmur3:b", "murmur3:c")), [differs]);
    }

    /// `ffprobe` can stop in the middle of a file with exit code 0 and no word (FM-R9), and it may land too late.
    #[test]
    fn a_piece_that_stops_early_is_an_error() {
        let film = rip();
        let cut = |piece: Piece, from: i64, to: i64| {
            let whole = printed(&film, piece, 0);
            let within = |line: &&str| {
                let time: i64 = line.split(',').nth(1).unwrap().parse().unwrap();
                (from..=to).contains(&time)
            };
            listing(&whole.lines().filter(within).map(|line| format!("{line}\n")).collect::<String>(), piece)
                .map(|_| ())
        };
        let all = (0, i64::MAX);
        for (piece, (from, to), said) in [
            (Piece::Start, all, None),
            (Piece::Start, (0, 50_000), None),
            (Piece::Start, (0, 49_999), Some("was not read to the end of the piece at its start")),
            (Piece::Middle, all, None),
            (Piece::Middle, (130_000, 170_000), None),
            (Piece::Middle, (0, 169_999), Some("was not read to the end of the piece in its middle")),
            (Piece::Middle, (0, 125_000), Some("was not read to the end of the piece in its middle")),
            (Piece::Middle, (130_001, i64::MAX), Some("holds no picture before the part to compare in its middle")),
            (Piece::End, all, None),
            (Piece::End, (250_000, i64::MAX), None),
            (Piece::End, (250_001, i64::MAX), Some("holds no picture before the part to compare at its end")),
            (Piece::End, (0, 249_999), Some("was not read to the end of the piece at its end")),
        ] {
            let said = said.map_or(Ok(()), |said| Err(format!("film.mkv {said}")));
            assert_eq!(cut(piece, from, to), said, "{piece:?} {from} {to}");
        }
    }

    /// One list that stops early beside a whole one, where the list's own end does not tell.
    #[test]
    fn a_shorter_list_is_a_difference() {
        let (rip, finished) = (rip(), copy(&rip()));
        let short = |film: &[Made]| {
            let film: Vec<Made> = film.iter().filter(|packet| packet.pts < Some(280_000)).cloned().collect();
            listing(&printed(&film, Piece::End, 0), Piece::End).unwrap()
        };
        let whole = |film: &[Made]| listing(&printed(film, Piece::End, 0), Piece::End).unwrap();
        for (rip, finished) in [(short(&rip), whole(&finished)), (whole(&rip), short(&finished))] {
            let said = piece_differences(&PAIRS, Piece::End, SECONDS, &rip, &finished);
            assert_eq!(said, [("1 (video)", "0:04:40"), ("2 (audio)", "0:04:40"), ("3 (audio)", "0:04:40"),
                ("4 (subtitles)", "0:04:45")].map(|(track, at)| format!("track {track}: the packets at {at} differ")));
        }
    }

    /// Of a track that shows nothing in the range the finished file may hold nothing there either.
    #[test]
    fn an_empty_subtitle_track_is_fine() {
        let without = |film: &[Made], from: i64, to: i64| -> Vec<Made> {
            let there = |packet: &&Made| packet.stream != 3 || !(from..=to).contains(&packet.pts.unwrap());
            film.iter().filter(there).cloned().collect()
        };
        let (rip, finished) = (rip(), copy(&rip()));
        for piece in FILM {
            for (from, to) in [(0, 300_000), (0, 50_000), (130_000, 170_000), (250_000, 300_000)] {
                let (rip, finished) = (without(&rip, from, to), without(&finished, from, to));
                assert_eq!(differences(&rip, &finished, piece), Vec::<String>::new(), "{piece:?} {from} {to}");
            }
        }
        for (piece, clock) in [(Piece::Start, "0:00:05"), (Piece::Middle, "0:02:15"), (Piece::End, "0:04:15")] {
            assert_eq!(differences(&without(&rip, 0, 300_000), &finished, piece),
                [format!("track 4 (subtitles): the packets at {clock} differ")], "{piece:?}");
            assert_eq!(differences(&rip, &without(&finished, 0, 300_000), piece),
                [format!("track 4 (subtitles): the packets at {clock} differ")], "{piece:?}");
        }
        // Within half a second of the range's edges a packet that the finished file alone has is no difference.
        let alone = |time: i64| {
            let mut film = without(&finished, 0, 300_000);
            let at = place(&film, 1, time);
            film.insert(at, Made { stream: 3, ..film[at].clone() });
            differences(&without(&rip, 0, 300_000), &film, Piece::Middle)
        };
        assert_eq!((alone(130_400), alone(169_600)), (vec![], vec![]));
        assert_eq!(alone(130_500), ["track 4 (subtitles): the packets at 0:02:10 differ"]);
        assert_eq!(alone(169_500), ["track 4 (subtitles): the packets at 0:02:49 differ"]);
    }

    /// A track that was not asked for is not taken for an empty one.
    #[test]
    fn a_track_that_was_not_listed_is_a_difference() {
        let listing = listing("0,0,0,41,9,K__,murmur3:a\n", Piece::Whole).unwrap();
        let pair = |rip: u32, finished: u32| [TrackPair { rip, finished, kind: StreamKind::Audio }];
        for (rip, finished) in [(1, 9), (9, 1), (9, 9)] {
            let said = piece_differences(&pair(rip, finished), Piece::Whole, 1, &listing, &listing);
            assert_eq!(said, [format!("track {} (audio): its packets were not read", finished + 1)]);
        }
        assert_eq!(piece_differences(&pair(1, 1), Piece::Whole, 1, &listing, &listing), Vec::<String>::new());
    }

    #[test]
    fn a_line_that_does_not_read_is_an_error() {
        let good = "0,0,0,41,9,K__,murmur3:a\n";
        // Side data stands behind the fields or on lines of its own.
        for line in ["Skip Samples,0,312,0,0", "", "side_data,1,2,3,4,5,6", "0,42,0,41,9,___,murmur3:b,",
            "0,42,0,41,9,___,murmur3:b,Skip Samples,1", "7,N/A,N/A,N/A,9,___,murmur3:b"] {
            assert!(listing(&format!("{good}{line}\n{good}"), Piece::Whole).is_ok(), "{line}");
        }
        for line in ["0,42,0,41,9,___", "0,42,0", "0", "1,0:42,0,41,9,___,murmur3:b", "1,42,,41,9,___,murmur3:b",
            "1,42,0,long,9,___,murmur3:b", "1,42,0,41,N/A,___,murmur3:b", "1,42,0,41,-9,___,murmur3:b",
            "1,42,0,41,9,___,", "99999999999,42,0,41,9,___,murmur3:b", "7,42,0,41,none,___,murmur3:b"] {
            // The first such line is named, never its text.
            assert_eq!(listing(&format!("{good}side data\n{line}\n0\n{good}"), Piece::Whole).unwrap_err(),
                "line 3 of what ffprobe printed for film.mkv does not read", "{line}");
        }
    }

    /// Neither a length of 0 nor one that no film has makes a panic.
    #[test]
    fn odd_lengths_are_no_panic() {
        for seconds in [0, 1, u64::MAX] {
            for piece in [Piece::Whole, Piece::Start, Piece::Middle, Piece::End] {
                piece_args(Path::new("a.mkv"), piece, seconds);
                let list = || {
                    let mut reading = Reading::new(Path::new("a.mkv"), &[(0, StreamKind::Video)]);
                    reading.line("0,0,0,41,9,K__,murmur3:a");
                    reading.line("0,60000,0,41,9,K__,murmur3:b");
                    reading.end(piece, seconds)
                };
                if let (Ok(rip), Ok(finished)) = (list(), list()) {
                    let said = piece_differences(&PAIRS[..1], piece, seconds, &rip, &finished);
                    assert_eq!(said, Vec::<String>::new(), "{piece:?} {seconds}");
                }
            }
        }
    }
}
