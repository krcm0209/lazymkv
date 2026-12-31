//! What FFmpeg says at its end of the packets and bytes it read and wrote, against what MakeMKV wrote into the rip's
//! header (FM-R16).

use std::collections::BTreeMap;

use lazymkv_core::disc::StreamKind;
use lazymkv_core::recording::files::{FileHeader, MkvTrack};
use lazymkv_core::subtitle::align::is_text;

use super::{Side, TrackPair};
use crate::run::mark_and_text;

/// How much of a track FFmpeg read or wrote. Def: FM-5. Use: FM-5, FM-12, FM-13.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrackCount {
    pub packets: u64,
    pub bytes: u64,
}

/// FFmpeg's report of a copy: what it read from the rip and what it wrote, each by the track's number in its own file.
/// Def: FM-5. Use: FM-5, FM-12, FM-13.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CopyCounts {
    pub read: BTreeMap<u32, TrackCount>,
    pub written: BTreeMap<u32, TrackCount>,
}

/// The report in the text of a copy's `<out>.stderr`, in lines such as
/// `[in#0/matroska,webm @ 0x77] [verbose]   Input stream #0:1 (audio): 17227 packets read (7200182 bytes); ` and
/// `  Output stream #0:2 (audio): 17227 packets muxed (7200182 bytes); `. Only lines marked `[verbose]` or not marked
/// are read: a track's name stands in a line marked `[info]`. A track that is named twice, or whose numbers do not
/// read, is left out, as one that is not named (`count_differences`). Def: FM-5. Use: FM-5, FM-6, FM-12, FM-13.
pub fn copy_counts(stderr: &str) -> CopyCounts {
    // None for a track whose numbers cannot be trusted.
    let (mut read, mut written) = (BTreeMap::new(), BTreeMap::new());
    for line in stderr.lines() {
        let (mark, text) = mark_and_text(line);
        if !matches!(mark, None | Some("verbose")) {
            continue;
        }
        let text = text.trim_start();
        let (counts, track, done) = if let Some(track) = text.strip_prefix("Input stream #0:") {
            (&mut read, track, " packets read (")
        } else if let Some(track) = text.strip_prefix("Output stream #0:") {
            (&mut written, track, " packets muxed (")
        } else {
            continue;
        };
        let digits = track.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(track.len());
        let (number, rest) = track.split_at(digits);
        if let Ok(number) = number.parse::<u32>() {
            counts.entry(number).and_modify(|count| *count = None).or_insert_with(|| track_count(rest, done));
        }
    }
    let named = |counts: BTreeMap<u32, Option<TrackCount>>| {
        counts.into_iter().filter_map(|(track, count)| Some((track, count?))).collect()
    };
    CopyCounts { read: named(read), written: named(written) }
}

/// The two numbers behind a track's number: ` (audio): 17227 packets read (7200182 bytes);`. `done` is what stands
/// between them.
fn track_count(rest: &str, done: &str) -> Option<TrackCount> {
    let (packets, rest) = rest.split_once("): ")?.1.split_once(done)?;
    let (bytes, _) = rest.split_once(" bytes);")?;
    Some(TrackCount { packets: whole_number(packets)?, bytes: whole_number(bytes)? })
}

/// A number written with digits alone; `parse` would take a sign too.
fn whole_number(text: &str) -> Option<u64> {
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// What MakeMKV wrote of a track into the rip's header (FM-R16), None for a number that is missing or does not read.
/// Def: FM-7. Use: FM-5, FM-7.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MakeMkvCount {
    pub packets: Option<u64>,
    pub bytes: Option<u64>,
    /// The codec is one of text subtitles, for which the bytes are too high and are not to be compared.
    pub text: bool,
}

/// MakeMKV's numbers in the tags of a track of the rip's header. Def: FM-7. Use: FM-5, FM-7.
pub fn makemkv_count(track: &MkvTrack) -> MakeMkvCount {
    let number = |tag: &str| whole_number(track.properties.get(tag)?.as_str()?);
    MakeMkvCount {
        packets: number("tag_number_of_frames"),
        bytes: number("tag_number_of_bytes"),
        text: is_text(Some(&track.codec)),
    }
}

/// What the counts of a copy say, at most one sentence for each track. Def: FM-R35. Use: FM-6, FM-13.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CountDifferences {
    /// Against the finished file: `track 3 (audio): 1200 packets in the rip, 1199 in the file` where FFmpeg wrote
    /// another number than it read, or the same with bytes, and `ffmpeg's report does not name track 3 (audio)`.
    pub file: Vec<String>,
    /// Against the rip alone: FFmpeg wrote what it read, and MakeMKV's number is another one. `the rip lacks a part of
    /// track 3 (audio): MakeMKV wrote 1200 packets, ffmpeg could read 1199`, or `track 3 (audio) of the rip: MakeMKV
    /// says 1200 packets, ffmpeg read 1201`, or the same with bytes.
    pub rip: Vec<String>,
}

impl CountDifferences {
    /// All the sentences, those about the finished file first. Def: FM-R35. Use: FM-6, FM-13.
    pub fn all(self) -> Vec<String> {
        [self.file, self.rip].concat()
    }
}

/// What the counts say against the finished file and against the rip (FM-R16, FM-R35). `header` is the rip's. What
/// FFmpeg wrote must equal what it read, and both must equal MakeMKV's numbers in the track's tags. A number that is
/// missing there or does not read is no failure: then FFmpeg's two are compared alone. MakeMKV's bytes are not compared
/// for text subtitles, for which they are too high. Def: FM-5. Use: FM-5, FM-6, FM-13.
pub fn count_differences(pairs: &[TrackPair], header: &FileHeader, counts: &CopyCounts) -> CountDifferences {
    let mut found = CountDifferences::default();
    for pair in pairs {
        match count_difference(pair, header, counts) {
            Some((Side::Finished, said)) => found.file.push(said),
            Some((Side::Rip, said)) => found.rip.push(said),
            None => {}
        }
    }
    found
}

/// Whether the rip's header has any of MakeMKV's numbers that `count_differences` compares for the track of `pair`.
/// Without one FFmpeg's two are compared alone, which agree also when it passed over a hole in the rip. Def: FM-13.
/// Use: FM-13.
pub fn has_makemkv_numbers(pair: &TrackPair, header: &FileHeader) -> bool {
    makemkv_numbers(pair, header) != (None, None)
}

/// MakeMKV's packets and bytes of the pair's track in the rip, as far as they are there and count: its bytes do not for
/// text subtitles.
fn makemkv_numbers(pair: &TrackPair, header: &FileHeader) -> (Option<u64>, Option<u64>) {
    let track = header.tracks.iter().find(|track| track.id == i64::from(pair.rip));
    let count = track.map(makemkv_count).unwrap_or_default();
    let text = pair.kind == StreamKind::Subtitles && count.text;
    (count.packets, count.bytes.filter(|_| !text))
}

/// What the counts say of one track, and whose fault it is: the finished file's when FFmpeg wrote another number of
/// packets or bytes than it read, the rip's when only MakeMKV's is another one (FM-R35).
fn count_difference(pair: &TrackPair, header: &FileHeader, counts: &CopyCounts) -> Option<(Side, String)> {
    let name = pair.name();
    let (Some(read), Some(written)) = (counts.read.get(&pair.rip), counts.written.get(&pair.finished)) else {
        return Some((Side::Finished, format!("ffmpeg's report does not name {name}")));
    };
    let (packets, bytes) = makemkv_numbers(pair, header);
    let numbers = [
        ("packets", packets, read.packets, written.packets),
        ("bytes", bytes, read.bytes, written.bytes),
    ];
    for (what, makemkvs, read, written) in numbers {
        if read != written {
            // MakeMKV's number stands for the rip; FFmpeg's own only when that one is missing or equals the file's.
            let rip = makemkvs.filter(|rip| *rip != written).unwrap_or(read);
            return Some((Side::Finished, format!("{name}: {rip} {what} in the rip, {written} in the file")));
        }
    }
    numbers.into_iter().find_map(|(what, makemkvs, read, _)| {
        let wrote = makemkvs.filter(|wrote| *wrote != read)?;
        let said = if read < wrote {
            format!("the rip lacks a part of {name}: MakeMKV wrote {wrote} {what}, ffmpeg could read {read}")
        } else {
            format!("{name} of the rip: MakeMKV says {wrote} {what}, ffmpeg read {read}")
        };
        Some((Side::Rip, said))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lazymkv_core::disc::StreamKind;
    use lazymkv_core::recording::files::MkvTrack;
    use serde_json::json;

    /// What FFmpeg 8.1.2 wrote at `level+verbose` for a made-up film with the arguments of `final_args`, shortened. One
    /// track of the film is named like a line of the report.
    const REPORT: &str = "\
[info] Input #0, matroska,webm, from 'raw.mkv':
[info]   Stream #0:1(eng): Audio: ac3, 48000 Hz, mono, fltp, delay 256, 192 kb/s (default)
[info]     Metadata:
[info]       title           : Input stream #0:1 (audio): 5 packets read (3 bytes);
[aost#0:1/copy @ 0x79bac54300] [verbose] Created audio stream from input stream 0:2
[info]   Stream #0:2 -> #0:1 (copy)
[in#0/matroska,webm @ 0x79bb038140] [verbose] EOF while reading input
[AVIOContext @ 0x79bb038500] [verbose] Statistics: 12389593 bytes written, 2 seeks, 49 writeouts
[out#0/matroska @ 0x79bac20600] [verbose] Output file #0 (good.partial):
[out#0/matroska @ 0x79bac20600] [verbose]   Output stream #0:0 (video): 7193 packets muxed (1270851 bytes); 
[out#0/matroska @ 0x79bac20600] [verbose]   Output stream #0:1 (audio): 3125 packets muxed (3777824 bytes); 
[out#0/matroska @ 0x79bac20600] [verbose]   Output stream #0:2 (audio): 9375 packets muxed (7200000 bytes); 
[out#0/matroska @ 0x79bac20600] [verbose]   Output stream #0:3 (subtitle): 6 packets muxed (22 bytes); 
[out#0/matroska @ 0x79bac20600] [verbose]   Total: 19699 packets (12248697 bytes) muxed
[out#0/matroska @ 0x79bac20600] [info] video:1241KiB audio:10721KiB subtitle:0KiB muxing overhead: 1.141174%
[in#0/matroska,webm @ 0x79bb038140] [verbose] Input file #0 (raw.mkv):
[in#0/matroska,webm @ 0x79bb038140] [verbose]   Input stream #0:0 (video): 7193 packets read (1270851 bytes); 
[in#0/matroska,webm @ 0x79bb038140] [verbose]   Input stream #0:1 (audio): 9375 packets read (7200000 bytes); 
[in#0/matroska,webm @ 0x79bb038140] [verbose]   Input stream #0:2 (audio): 3125 packets read (3777824 bytes); 
[in#0/matroska,webm @ 0x79bb038140] [verbose]   Input stream #0:3 (subtitle): 6 packets read (22 bytes); 
[in#0/matroska,webm @ 0x79bb038140] [verbose]   Total: 19699 packets (12248697 bytes) demuxed
[verbose] 
[verbose] Exiting with exit code 0
";

    /// MakeMKV's own numbers, and that the bytes of text are not to be compared.
    #[test]
    fn makemkvs_numbers_are_read_from_the_tags() {
        let track = |kind: &str, codec: &str, tags: serde_json::Value| makemkv_count(&serde_json::from_value(
            json!({"id": 1, "type": kind, "codec": codec, "properties": tags})).unwrap());
        let count = |packets, bytes, text| MakeMkvCount { packets, bytes, text };
        let both = json!({"tag_number_of_frames": "12", "tag_number_of_bytes": "345"});
        assert_eq!(track("audio", "AC-3", both.clone()), count(Some(12), Some(345), false));
        assert_eq!(track("subtitles", "SubRip/SRT", both.clone()), count(Some(12), Some(345), true));
        assert_eq!(track("subtitles", "HDMV PGS", both), count(Some(12), Some(345), false));
        let odd = json!({"tag_number_of_frames": "+12", "tag_number_of_bytes": 345});
        assert_eq!(track("video", "VC-1", odd), count(None, None, false));
        assert_eq!(track("video", "VC-1", json!({})), count(None, None, false));
    }

    /// Tracks by their number: packets and bytes.
    fn tracks(counts: &[(u32, u64, u64)]) -> BTreeMap<u32, TrackCount> {
        counts.iter().map(|(track, packets, bytes)| (*track, TrackCount { packets: *packets, bytes: *bytes })).collect()
    }

    /// The film of these tests: a picture, a sound track that the copy moved from 2 to 1, and a subtitle track that it
    /// moved from 4 to 2.
    const PAIRS: [TrackPair; 3] = [
        TrackPair { rip: 0, finished: 0, kind: StreamKind::Video },
        TrackPair { rip: 2, finished: 1, kind: StreamKind::Audio },
        TrackPair { rip: 4, finished: 2, kind: StreamKind::Subtitles },
    ];

    fn counts() -> CopyCounts {
        CopyCounts {
            read: tracks(&[(0, 5000, 900_000), (2, 1200, 98_000), (4, 60, 7000)]),
            written: tracks(&[(0, 5000, 900_000), (1, 1200, 98_000), (2, 60, 7000)]),
        }
    }

    /// The rip's header: each track's number, codec and MakeMKV's two numbers as they stand in its tags.
    fn header(tracks: &[(i64, &str, &str, &str)]) -> FileHeader {
        let track = |(id, codec, packets, bytes): &(i64, &str, &str, &str)| {
            let numbers = json!({"tag_number_of_frames": packets, "tag_number_of_bytes": bytes});
            let serde_json::Value::Object(properties) = numbers else { unreachable!() };
            MkvTrack { id: *id, r#type: String::new(), codec: codec.to_string(), properties }
        };
        FileHeader { tracks: tracks.iter().map(track).collect(), ..FileHeader::default() }
    }

    fn rip() -> FileHeader {
        header(&[(0, "MPEG-1/2", "5000", "900000"), (2, "AC-3", "1200", "98000"), (4, "VobSub", "60", "7000")])
    }

    /// `rip()` with other numbers for the sound track.
    fn rip_with_sound(packets: &str, bytes: &str) -> FileHeader {
        header(&[(0, "MPEG-1/2", "5000", "900000"), (2, "AC-3", packets, bytes), (4, "VobSub", "60", "7000")])
    }

    /// Differences of the finished file alone.
    fn in_file(said: &[&str]) -> CountDifferences {
        CountDifferences { file: said.iter().map(|said| said.to_string()).collect(), rip: Vec::new() }
    }

    /// Differences of the rip alone.
    fn in_rip(said: &[&str]) -> CountDifferences {
        CountDifferences { file: Vec::new(), rip: said.iter().map(|said| said.to_string()).collect() }
    }

    const NONE: CountDifferences = CountDifferences { file: Vec::new(), rip: Vec::new() };

    #[test]
    fn the_report_is_read() {
        let film = CopyCounts {
            read: tracks(&[(0, 7193, 1_270_851), (1, 9375, 7_200_000), (2, 3125, 3_777_824), (3, 6, 22)]),
            written: tracks(&[(0, 7193, 1_270_851), (1, 3125, 3_777_824), (2, 9375, 7_200_000), (3, 6, 22)]),
        };
        assert_eq!(copy_counts(REPORT), film);
        // Windows ends its lines otherwise, and without `level+` no line has a mark.
        assert_eq!(copy_counts(&REPORT.replace('\n', "\r\n")), film);
        let unmarked: String =
            REPORT.lines().filter_map(|line| Some(format!("{}\n", line.split_once("[verbose] ")?.1))).collect();
        assert_eq!(copy_counts(&unmarked), film);
        assert_eq!(copy_counts(""), CopyCounts::default());
    }

    /// Only the report's own lines count. A track's name is printed at `[info]`.
    #[test]
    fn a_name_that_reads_like_the_report_is_none() {
        for line in [
            "[info]       title           : Input stream #0:1 (audio): 5 packets read (3 bytes);",
            "[info] Input stream #0:1 (audio): 5 packets read (3 bytes);",
            "[verbose] title: Input stream #0:1 (audio): 5 packets read (3 bytes);",
            "[verbose]   Input stream #1:1 (audio): 5 packets read (3 bytes);",
        ] {
            assert_eq!(copy_counts(line), CopyCounts::default(), "{line}");
        }
    }

    /// Such a track is as good as not named.
    #[test]
    fn a_track_named_twice_or_with_odd_numbers_is_not_named() {
        let good = "[verbose]   Input stream #0:1 (audio): 5 packets read (3 bytes); \n";
        assert_eq!(copy_counts(good).read, tracks(&[(1, 5, 3)]));
        assert_eq!(copy_counts(&good.repeat(2)), CopyCounts::default(), "twice the same");
        assert_eq!(copy_counts(&good.repeat(3)), CopyCounts::default(), "three times");
        for odd in [
            "[verbose]   Input stream #0:1 (audio): many packets read (3 bytes); \n",
            "[verbose]   Input stream #0:1 (audio): +5 packets read (3 bytes); \n",
            "[verbose]   Input stream #0:1 (audio): 5 packets read (-3 bytes); \n",
            "[verbose]   Input stream #0:1 (audio): 99999999999999999999 packets read (3 bytes); \n",
            "[verbose]   Input stream #0:1 (audio): 5 packets read (3 by\n",
            "[verbose]   Input stream #0:1 (audio): 5 packets muxed (3 bytes); \n",
            "[verbose]   Input stream #0:1 (audio): \n",
            "[verbose]   Input stream #0:1\n",
        ] {
            assert_eq!(copy_counts(odd), CopyCounts::default(), "{odd}");
            assert_eq!(copy_counts(&format!("{odd}{good}")), CopyCounts::default(), "{odd}");
            assert_eq!(copy_counts(&format!("{good}{odd}")), CopyCounts::default(), "{odd}");
        }
        // An encoder in the way is no copy.
        let encoded = "[verbose]   Output stream #0:0 (video): 9 frames encoded; 9 packets muxed (3 bytes); \n";
        assert_eq!(copy_counts(encoded), CopyCounts::default());
    }

    #[test]
    fn equal_counts_have_no_difference() {
        assert_eq!(count_differences(&PAIRS, &rip(), &counts()), NONE);
        // The rip's other tracks do not matter.
        let mut more = counts();
        more.read.insert(3, TrackCount { packets: 1, bytes: 1 });
        assert_eq!(count_differences(&PAIRS, &rip(), &more), NONE);
    }

    /// FM-R35: FFmpeg wrote what it could read, so another number of MakeMKV's is the rip's fault. The bytes are looked
    /// at where the packets agree.
    #[test]
    fn a_rip_that_is_not_as_makemkv_says_is_the_rips_fault() {
        for (packets, bytes, said) in [
            ("1201", "98000", "the rip lacks a part of track 2 (audio): MakeMKV wrote 1201 packets, ffmpeg could read \
                1200"),
            ("1201", "99000", "the rip lacks a part of track 2 (audio): MakeMKV wrote 1201 packets, ffmpeg could read \
                1200"),
            ("1200", "99000", "the rip lacks a part of track 2 (audio): MakeMKV wrote 99000 bytes, ffmpeg could read \
                98000"),
            // More than MakeMKV wrote is as wrong, but then nothing is known to be lacking.
            ("1199", "98000", "track 2 (audio) of the rip: MakeMKV says 1199 packets, ffmpeg read 1200"),
            ("1200", "0", "track 2 (audio) of the rip: MakeMKV says 0 bytes, ffmpeg read 98000"),
        ] {
            assert_eq!(count_differences(&PAIRS, &rip_with_sound(packets, bytes), &counts()), in_rip(&[said]));
        }
    }

    /// What FFmpeg wrote is compared with what it read too, so MakeMKV's number alone does not make it right.
    #[test]
    fn a_file_with_less_than_was_read_is_a_difference() {
        let differences = |read: (u64, u64), written: (u64, u64)| {
            let mut counts = counts();
            counts.read.insert(2, TrackCount { packets: read.0, bytes: read.1 });
            counts.written.insert(1, TrackCount { packets: written.0, bytes: written.1 });
            count_differences(&PAIRS, &rip(), &counts)
        };
        assert_eq!(differences((1200, 98_000), (1199, 97_000)),
            in_file(&["track 2 (audio): 1200 packets in the rip, 1199 in the file"]));
        assert_eq!(differences((1200, 98_000), (1200, 97_000)),
            in_file(&["track 2 (audio): 98000 bytes in the rip, 97000 in the file"]));
        assert_eq!(differences((1199, 98_000), (1200, 98_000)),
            in_file(&["track 2 (audio): 1199 packets in the rip, 1200 in the file"]));
        assert_eq!(differences((1200, 97_000), (1200, 98_000)),
            in_file(&["track 2 (audio): 97000 bytes in the rip, 98000 in the file"]));
        // The rip lacks a packet too, but the file has not even what was read. Neither has it the bytes that were read
        // where the packets are only the rip's fault.
        assert_eq!(differences((1199, 97_000), (1198, 96_000)),
            in_file(&["track 2 (audio): 1200 packets in the rip, 1198 in the file"]));
        assert_eq!(differences((1199, 97_000), (1199, 96_000)),
            in_file(&["track 2 (audio): 98000 bytes in the rip, 96000 in the file"]));
    }

    /// FM-R35: one track is the finished file's fault and two are the rip's. All are told, the file's first.
    #[test]
    fn faults_of_the_file_and_of_the_rip_are_kept_apart() {
        let mut both = counts();
        both.read.insert(0, TrackCount { packets: 4000, bytes: 700_000 });
        both.written.insert(0, TrackCount { packets: 4000, bytes: 700_000 });
        both.written.insert(1, TrackCount { packets: 1199, bytes: 97_000 });
        both.read.insert(4, TrackCount { packets: 60, bytes: 6900 });
        both.written.insert(2, TrackCount { packets: 60, bytes: 6900 });
        let found = count_differences(&PAIRS, &rip(), &both);
        let of_file = "track 2 (audio): 1200 packets in the rip, 1199 in the file";
        let of_rip = [
            "the rip lacks a part of track 1 (video): MakeMKV wrote 5000 packets, ffmpeg could read 4000",
            "the rip lacks a part of track 3 (subtitles): MakeMKV wrote 7000 bytes, ffmpeg could read 6900",
        ];
        assert_eq!(found, CountDifferences { file: in_file(&[of_file]).file, rip: in_rip(&of_rip).rip });
        assert_eq!(found.all(), [of_file, of_rip[0], of_rip[1]]);
    }

    /// FM-R16: MakeMKV's bytes are too high for text. Its packets are right, and FFmpeg's own two numbers still agree.
    #[test]
    fn text_subtitles_are_not_counted_in_bytes() {
        let with = |codec: &str, packets: &str| {
            header(&[(0, "MPEG-1/2", "5000", "900000"), (2, "AC-3", "1200", "98000"), (4, codec, packets, "7100")])
        };
        for codec in ["SubRip/SRT", "HDMV TextST", "SubStationAlpha", "WebVTT"] {
            assert_eq!(count_differences(&PAIRS, &with(codec, "60"), &counts()), NONE, "{codec}");
            let lacks = "the rip lacks a part of track 3 (subtitles): MakeMKV wrote 61 packets, ffmpeg could read 60";
            assert_eq!(count_differences(&PAIRS, &with(codec, "61"), &counts()), in_rip(&[lacks]), "{codec}");
            let mut fewer = counts();
            fewer.written.insert(2, TrackCount { packets: 60, bytes: 6900 });
            assert_eq!(count_differences(&PAIRS, &with(codec, "60"), &fewer),
                in_file(&["track 3 (subtitles): 7000 bytes in the rip, 6900 in the file"]), "{codec}");
        }
        for codec in ["VobSub", "HDMV PGS"] {
            let lacks = "the rip lacks a part of track 3 (subtitles): MakeMKV wrote 7100 bytes, ffmpeg could read 7000";
            assert_eq!(count_differences(&PAIRS, &with(codec, "60"), &counts()), in_rip(&[lacks]), "{codec}");
        }
    }

    /// FM-R16: a header without MakeMKV's numbers is no failure, and neither is one with numbers that do not read.
    #[test]
    fn a_header_without_numbers_compares_read_and_written() {
        let mut bare = rip();
        for track in &mut bare.tracks {
            track.properties.clear();
        }
        let mut fewer = counts();
        fewer.written.insert(1, TrackCount { packets: 1199, bytes: 98_000 });
        for header in [bare, header(&[]), rip_with_sound("", "N/A"), rip_with_sound("+1201", "-5")] {
            assert_eq!(count_differences(&PAIRS, &header, &counts()), NONE);
            assert_eq!(count_differences(&PAIRS, &header, &fewer),
                in_file(&["track 2 (audio): 1200 packets in the rip, 1199 in the file"]));
        }
    }

    /// One of the two numbers is enough, but not the bytes of text alone.
    #[test]
    fn a_track_has_makemkvs_numbers_when_one_of_them_counts() {
        let [_, sound, subtitles] = PAIRS;
        for (codec, packets, bytes, has) in [
            ("VobSub", "60", "7000", true), ("VobSub", "", "7000", true), ("VobSub", "60", "", true),
            ("VobSub", "", "", false), ("VobSub", "+60", "N/A", false),
            ("SubRip/SRT", "60", "7000", true), ("SubRip/SRT", "", "7000", false),
        ] {
            let header = header(&[(4, codec, packets, bytes)]);
            assert_eq!(has_makemkv_numbers(&subtitles, &header), has, "{codec} {packets} {bytes}");
            assert!(!has_makemkv_numbers(&sound, &header), "the header does not name track 2");
        }
    }

    #[test]
    fn a_report_that_is_missing_is_a_difference() {
        let missing = |track: &str| format!("ffmpeg's report does not name {track}");
        let (picture, sound) = (missing("track 1 (video)"), missing("track 2 (audio)"));
        let all = in_file(&[&picture, &sound, &missing("track 3 (subtitles)")]);
        assert_eq!(count_differences(&PAIRS, &rip(), &CopyCounts::default()), all);
        assert_eq!(count_differences(&PAIRS, &header(&[]), &CopyCounts::default()), all);
        let mut half = counts();
        half.read.remove(&2);
        assert_eq!(count_differences(&PAIRS, &rip(), &half), in_file(&[&sound]));
        let mut half = counts();
        half.written.remove(&1);
        assert_eq!(count_differences(&PAIRS, &rip(), &half), in_file(&[&sound]));
    }
}
