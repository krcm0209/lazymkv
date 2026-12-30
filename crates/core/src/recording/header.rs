//! A file's header from `ffprobe`'s answer, as the type that `mkvmerge -J` gave before (FM-R1): so the rules that read
//! a header read either. The answer is that of `ffprobe -v error -show_entries
//! stream:stream_tags:stream_disposition:format:chapter -of json <file>`.

use super::files::{MkvChapters, MkvContainer, MkvContainerProperties, MkvTrack, MkvmergeIdent};
use super::{decode_text, py_repr_str, Encoding, Errors, Ordered, PathKey, Tree};
use crate::lang::bibliographic;
use serde::de::IgnoredAny;
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The name of the file that holds a rip's header in its title's folder, as `ffprobe` wrote it (FM-R4). Def: FM-2.
/// Use: FM-2, FM-9, FM-11.
pub const HEADER: &str = "header.json";

/// The same as `mkvmerge -J` wrote it, in older jobs and recordings. Def: FM-2. Use: FM-2, FM-9.
pub const OLD_HEADER: &str = "mkvmerge.json";

/// What `file_header` reads of `ffprobe`'s answer.
#[derive(serde::Deserialize)]
struct Answer {
    #[serde(default)]
    streams: Vec<Stream>,
    /// None when `ffprobe` was not asked for the chapters, or could not read the file: it then writes `{}`.
    chapters: Option<Vec<IgnoredAny>>,
    #[serde(default)]
    format: Format,
}

/// One stream of the answer. An absent text reads as an empty one.
#[derive(serde::Deserialize)]
struct Stream {
    index: i64,
    #[serde(default)]
    codec_type: String,
    #[serde(default)]
    codec_name: String,
    #[serde(default)]
    profile: String,
    channels: Option<i64>,
    /// Each mark of the stream, 0 or 1.
    #[serde(default)]
    disposition: BTreeMap<String, i64>,
    #[serde(default)]
    tags: Ordered<String>,
}

/// The answer's `format`: the file's length in seconds, as text.
#[derive(Default, serde::Deserialize)]
struct Format {
    duration: Option<String>,
}

/// The header in `ffprobe`'s answer, as `mkvmerge -J` gave it: the tracks (`track`), one chapter edition with the
/// number of chapters, or none for a file without them, and the length in nanoseconds, 0 when the answer gives none.
/// Err when the answer is not JSON of this form, when its length is no number, and for an answer without `chapters`
/// ("the header holds no chapter list"). Def: FM-2. Use: FM-2, FM-3, FM-9, FM-10.
pub fn file_header(header: &[u8]) -> Result<MkvmergeIdent, String> {
    let answer: Answer = serde_json::from_slice(header).map_err(|error| error.to_string())?;
    let num_entries = answer.chapters.ok_or("the header holds no chapter list")?.len() as i64;
    let duration = match answer.format.duration {
        Some(seconds) => nanoseconds(&seconds)?,
        None => 0,
    };
    Ok(MkvmergeIdent {
        tracks: answer.streams.iter().filter_map(track).collect(),
        chapters: if num_entries > 0 { vec![MkvChapters { num_entries }] } else { Vec::new() },
        container: MkvContainer { properties: MkvContainerProperties { duration } },
    })
}

/// The rip's header in a title's folder: `HEADER` when it is there, else `OLD_HEADER` (FM-R4), with the name of the
/// file that was taken; None when neither is there. `read` gives a file of that folder by its name, None when it is not
/// there; its error, for a file that is there and cannot be read, holds the file's path and comes back as it is. The
/// error of a file that cannot be understood begins with the file as `shown` names it. A byte-order mark is allowed, as
/// in `read_json`. Def: FM-2. Use: FM-2, FM-9.
pub fn header_in(
    read: &dyn Fn(&str) -> Option<Result<Vec<u8>, String>>,
    shown: &dyn Fn(&str) -> String,
) -> Option<(&'static str, Result<MkvmergeIdent, String>)> {
    let (name, bytes) = match read(HEADER) {
        Some(bytes) => (HEADER, bytes),
        None => (OLD_HEADER, read(OLD_HEADER)?),
    };
    let header = bytes.and_then(|bytes| {
        let header = decode_text(&bytes, Encoding::Utf8Sig, Errors::Strict).and_then(|text| match name {
            HEADER => file_header(text.as_bytes()),
            _ => serde_json::from_str(&text).map_err(|error| error.to_string()),
        });
        header.map_err(|error| format!("{}: {error}", shown(name)))
    });
    Some((name, header))
}

/// Whether the title's folder `dir` holds a header, of either name. Def: FM-9. Use: FM-9.
pub fn holds_header(tree: &dyn Tree, dir: &PathKey) -> bool {
    [HEADER, OLD_HEADER].iter().any(|name| tree.is_file(&dir.join(name)))
}

/// `header_in` over the title's folder `dir` of a recording, its files shown as the tree shows them. Def: FM-9.
/// Use: FM-9.
pub fn header_of(tree: &dyn Tree, dir: &PathKey) -> Option<(&'static str, Result<MkvmergeIdent, String>)> {
    header_in(
        &|name| {
            let path = dir.join(name);
            tree.exists(&path).then(|| {
                tree.read(&path).map(|bytes| bytes.to_vec()).map_err(|error| error.to_string())
            })
        },
        &|name| tree.display(&dir.join(name)),
    )
}

/// `header_of` where a folder without a header is an error: the one of a missing file, with both names. Def: FM-9.
/// Use: FM-9.
pub fn read_header(tree: &dyn Tree, dir: &PathKey) -> Result<MkvmergeIdent, String> {
    header_of(tree, dir).map(|(_, header)| header).unwrap_or_else(|| {
        let [new, old] = [HEADER, OLD_HEADER].map(|name| py_repr_str(&tree.display(&dir.join(name))));
        Err(format!("[Errno 2] No such file or directory: {new} or {old}"))
    })
}

/// A length in seconds as whole nanoseconds.
fn nanoseconds(seconds: &str) -> Result<i64, String> {
    let seconds: f64 = seconds.parse().map_err(|_| format!("the header's length is no number: {seconds}"))?;
    Ok((seconds * 1e9).round() as i64)
}

/// The stream as a track of `mkvmerge -J`, with the properties that lazymkv reads; None for what is no track there: an
/// attachment, a data stream, and a picture that is attached to the file.
fn track(stream: &Stream) -> Option<MkvTrack> {
    let mark = |name: &str| stream.disposition.get(name).is_some_and(|set| *set != 0);
    if matches!(stream.codec_type.as_str(), "attachment" | "data") || mark("attached_pic") {
        return None;
    }
    let mut properties = Map::new();
    let language = stream.tags.get("language").map_or_else(|| "und".to_string(), |code| bibliographic(code));
    properties.insert("language".to_string(), Value::from(language));
    if let Some(title) = stream.tags.get("title").filter(|title| !title.is_empty()) {
        properties.insert("track_name".to_string(), Value::from(title.as_str()));
    }
    for (property, name) in [
        ("default_track", "default"),
        ("forced_track", "forced"),
        ("flag_hearing_impaired", "hearing_impaired"),
        ("flag_original", "original"),
        ("flag_commentary", "comment"),
        ("flag_visual_impaired", "visual_impaired"),
    ] {
        properties.insert(property.to_string(), Value::from(mark(name)));
    }
    if let Some(channels) = stream.channels.filter(|_| stream.codec_type == "audio") {
        properties.insert("audio_channels".to_string(), Value::from(channels));
    }
    for (name, value) in stream.tags.iter().filter(|(name, _)| !matches!(*name, "language" | "title")) {
        // `ffprobe` puts a tag's language behind its name, and MakeMKV writes its statistics tags as English. Where a
        // track has both `NAME` and `NAME-eng`, MakeMKV's own wins, in either order: its numbers are read (FM-5).
        let name = name.to_lowercase();
        let english = name.strip_suffix("-eng");
        let property = format!("tag_{}", english.unwrap_or(&name));
        if english.is_some() || !properties.contains_key(&property) {
            properties.insert(property, Value::from(value.as_str()));
        }
    }
    Some(MkvTrack {
        id: stream.index,
        r#type: if stream.codec_type == "subtitle" { "subtitles".to_string() } else { stream.codec_type.clone() },
        codec: codec_name(&stream.codec_name, &stream.profile).to_string(),
        properties,
    })
}

/// `mkvmerge`'s name of a codec from `ffprobe`'s `codec_name` and `profile`: the names of `codec::mkvmerge_names`, and
/// those of the other text subtitles, by which `align::is_text` tells text from pictures. A codec that is not in this
/// table keeps `ffprobe`'s name. Two names are not told apart: "AC-3 Dolby Surround EX" is "AC-3" here, and a "DTS-ES"
/// may be "DTS" (FM-R3).
fn codec_name<'a>(name: &'a str, profile: &str) -> &'a str {
    match name {
        "hevc" => "HEVC/H.265/MPEG-H",
        "h264" => "AVC/H.264/MPEG-4p10",
        "mpeg2video" | "mpeg1video" => "MPEG-1/2",
        "vc1" => "VC-1",
        "truehd" if profile.contains("Atmos") => "TrueHD Atmos",
        "truehd" => "TrueHD",
        // DTS:X follows the profile's name: "DTS-HD MA + DTS:X".
        "dts" if profile.starts_with("DTS-HD MA") => "DTS-HD Master Audio",
        "dts" if profile.starts_with("DTS-HD HRA") => "DTS-HD High Resolution Audio",
        "dts" if profile.starts_with("DTS Express") => "DTS Express",
        "dts" if profile.starts_with("DTS-ES") => "DTS-ES",
        "dts" if profile.starts_with("DTS 96/24") => "DTS 96/24",
        "dts" => "DTS",
        "ac3" => "AC-3",
        "eac3" => "E-AC-3",
        "flac" => "FLAC",
        "mp2" => "MP2",
        "aac" => "AAC",
        "hdmv_pgs_subtitle" => "HDMV PGS",
        "dvd_subtitle" => "VobSub",
        "subrip" => "SubRip/SRT",
        "hdmv_text_subtitle" => "HDMV TextST",
        "ass" | "ssa" => "SubStationAlpha",
        "webvtt" => "WebVTT",
        _ if name.starts_with("pcm_") => "PCM",
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::{mkvmerge_names, Codec, Family};
    use crate::recording::MemTree;
    use crate::subtitle::align::is_text;
    use serde_json::{json, Value};
    use std::sync::Arc;

    /// A made-up answer of `ffprobe` for a film with a picture, a sound track in French and a forced subtitle track,
    /// in the form the program writes it: some numbers are texts, and each mark is 0 or 1.
    const FILM: &str = r#"{
        "programs": [], "stream_groups": [],
        "streams": [
            {
                "index": 0, "codec_name": "hevc", "codec_long_name": "H.265 / HEVC", "profile": "Main 10",
                "codec_type": "video", "codec_tag": "0x0000", "width": 3840, "height": 2160, "start_time": "0.000000",
                "disposition": {
                    "default": 1, "dub": 0, "original": 0, "comment": 0, "forced": 0, "hearing_impaired": 0,
                    "visual_impaired": 0, "attached_pic": 0
                },
                "tags": {"language": "und", "BPS-eng": "61000000", "_STATISTICS_TAGS-eng": "BPS"}
            },
            {
                "index": 1, "codec_name": "dts", "profile": "DTS-HD MA + DTS:X", "codec_type": "audio",
                "sample_rate": "48000", "channels": 8, "channel_layout": "7.1", "bits_per_raw_sample": "24",
                "disposition": {
                    "default": 0, "dub": 0, "original": 1, "comment": 1, "forced": 0, "hearing_impaired": 0,
                    "visual_impaired": 1, "attached_pic": 0
                },
                "tags": {"language": "fra", "title": "Main", "DURATION": "01:30:00.250000000"}
            },
            {
                "index": 2, "codec_name": "hdmv_pgs_subtitle", "codec_type": "subtitle", "duration": "5400.250000",
                "disposition": {
                    "default": 0, "dub": 0, "original": 0, "comment": 0, "forced": 1, "hearing_impaired": 1,
                    "visual_impaired": 0, "attached_pic": 0
                },
                "tags": {"title": ""}
            }
        ],
        "chapters": [
            {"id": 1, "time_base": "1/1000000000", "start": 0, "end": 60000000000, "tags": {"title": "One"}},
            {"id": 2, "time_base": "1/1000000000", "start": 60000000000, "end": 5400250000000}
        ],
        "format": {
            "filename": "film.mkv", "nb_streams": 3, "format_name": "matroska,webm", "start_time": "0.000000",
            "duration": "5400.250001", "size": "41000000000", "tags": {"title": "Made Up"}
        }
    }"#;

    /// `ffprobe`'s answer for one stream, without a chapter.
    fn answer(stream: Value) -> Vec<u8> {
        json!({"streams": [stream], "chapters": [], "format": {"duration": "1.000000"}}).to_string().into_bytes()
    }

    /// The name that a stream of this codec and profile gets.
    fn converted(codec_name: &str, profile: Option<&str>) -> String {
        let mut stream = json!({"index": 0, "codec_type": "audio", "codec_name": codec_name});
        if let Some(profile) = profile {
            stream["profile"] = json!(profile);
        }
        file_header(&answer(stream)).unwrap().tracks[0].codec.clone()
    }

    #[test]
    fn a_header_reads_as_mkvmerge_wrote_it() {
        let mkvmerge: MkvmergeIdent = serde_json::from_value(json!({
            "tracks": [
                {
                    "id": 0, "type": "video", "codec": "HEVC/H.265/MPEG-H",
                    "properties": {
                        "language": "und", "default_track": true, "forced_track": false,
                        "flag_hearing_impaired": false, "flag_original": false, "flag_commentary": false,
                        "flag_visual_impaired": false, "tag_bps": "61000000", "tag__statistics_tags": "BPS"
                    }
                },
                {
                    "id": 1, "type": "audio", "codec": "DTS-HD Master Audio",
                    "properties": {
                        "language": "fre", "track_name": "Main", "default_track": false, "forced_track": false,
                        "flag_hearing_impaired": false, "flag_original": true, "flag_commentary": true,
                        "flag_visual_impaired": true, "audio_channels": 8, "tag_duration": "01:30:00.250000000"
                    }
                },
                {
                    "id": 2, "type": "subtitles", "codec": "HDMV PGS",
                    "properties": {
                        "language": "und", "default_track": false, "forced_track": true,
                        "flag_hearing_impaired": true, "flag_original": false, "flag_commentary": false,
                        "flag_visual_impaired": false
                    }
                }
            ],
            "chapters": [{"num_entries": 2}],
            "container": {"properties": {"duration": 5_400_250_001_000_i64}}
        }))
        .unwrap();
        assert_eq!(file_header(FILM.as_bytes()), Ok(mkvmerge));
    }

    #[test]
    fn every_codec_name_has_its_row() {
        for (codec_name, profile, family, name) in [
            ("hevc", Some("Main 10"), Family::Hevc, "HEVC/H.265/MPEG-H"),
            ("h264", Some("High"), Family::Avc, "AVC/H.264/MPEG-4p10"),
            ("mpeg2video", Some("Main"), Family::Mpeg2, "MPEG-1/2"),
            ("mpeg1video", None, Family::Mpeg2, "MPEG-1/2"),
            ("vc1", Some("Advanced"), Family::Vc1, "VC-1"),
            ("truehd", None, Family::TrueHd, "TrueHD"),
            ("truehd", Some("Dolby TrueHD + Dolby Atmos"), Family::TrueHd, "TrueHD Atmos"),
            ("dts", Some("DTS-HD MA"), Family::DtsHdMa, "DTS-HD Master Audio"),
            ("dts", Some("DTS-HD MA + DTS:X"), Family::DtsHdMa, "DTS-HD Master Audio"),
            ("dts", Some("DTS-HD MA + DTS:X IMAX"), Family::DtsHdMa, "DTS-HD Master Audio"),
            ("dts", Some("DTS-HD HRA"), Family::DtsHdHr, "DTS-HD High Resolution Audio"),
            ("dts", Some("DTS Express"), Family::DtsExpress, "DTS Express"),
            ("dts", Some("DTS-ES"), Family::Dts, "DTS-ES"),
            ("dts", Some("DTS 96/24"), Family::Dts, "DTS 96/24"),
            ("dts", Some("DTS"), Family::Dts, "DTS"),
            ("dts", None, Family::Dts, "DTS"),
            ("ac3", None, Family::Ac3, "AC-3"),
            ("eac3", Some("Dolby Digital Plus + Dolby Atmos"), Family::Eac3, "E-AC-3"),
            ("pcm_s16le", None, Family::Lpcm, "PCM"),
            ("pcm_s24le", None, Family::Lpcm, "PCM"),
            ("flac", None, Family::Flac, "FLAC"),
            ("mp2", None, Family::MpegAudio, "MP2"),
            ("aac", Some("LC"), Family::Aac, "AAC"),
            ("hdmv_pgs_subtitle", None, Family::Pgs, "HDMV PGS"),
            ("dvd_subtitle", None, Family::VobSub, "VobSub"),
            ("subrip", None, Family::ClosedCaptions, "SubRip/SRT"),
        ] {
            assert_eq!(converted(codec_name, profile), name, "{codec_name} {profile:?}");
            // The checks of a rip and of a finished file accept the name for its codec.
            let codec = Codec { family, display: String::new(), object: None, lossless: false };
            assert!(mkvmerge_names(&codec).contains(&name), "{codec_name} {profile:?}");
        }
        // The codec table has no family for these, so the checks do not compare them; `is_text` knows their names.
        for (codec_name, name) in [
            ("hdmv_text_subtitle", "HDMV TextST"),
            ("ass", "SubStationAlpha"),
            ("ssa", "SubStationAlpha"),
            ("webvtt", "WebVTT"),
        ] {
            assert_eq!(converted(codec_name, None), name, "{codec_name}");
        }
        assert_eq!(converted("made_up", Some("DTS-ES")), "made_up");
    }

    #[test]
    fn text_subtitles_are_text_and_pictures_are_not() {
        for codec_name in ["subrip", "hdmv_text_subtitle", "ass", "ssa", "webvtt"] {
            let name = converted(codec_name, None);
            assert!(is_text(Some(&name)), "{codec_name} is {name}");
        }
        for (codec_name, name) in [("hdmv_pgs_subtitle", "HDMV PGS"), ("dvd_subtitle", "VobSub")] {
            assert_eq!(converted(codec_name, None), name);
            assert!(!is_text(Some(name)), "{name}");
        }
    }

    #[test]
    fn makemkvs_own_tag_wins_over_one_of_the_same_name() {
        for tags in [
            r#"{"BPS": "1", "BPS-eng": "2", "DURATION": "3"}"#,
            r#"{"DURATION": "3", "BPS-eng": "2", "BPS": "1"}"#,
        ] {
            let tags: Value = serde_json::from_str(tags).unwrap();
            let header = file_header(&answer(json!({"index": 0, "codec_type": "video", "tags": tags}))).unwrap();
            let property = |name: &str| header.tracks[0].properties.get(name).and_then(Value::as_str);
            assert_eq!((property("tag_bps"), property("tag_duration")), (Some("2"), Some("3")), "{tags}");
        }
    }

    #[test]
    fn pictures_and_attachments_are_no_tracks() {
        let answer = json!({
            "streams": [
                {"index": 0, "codec_type": "video", "codec_name": "h264", "disposition": {"attached_pic": 0}},
                {"index": 1, "codec_type": "video", "codec_name": "mjpeg", "disposition": {"attached_pic": 1}},
                {"index": 2, "codec_type": "attachment", "tags": {"filename": "font.ttf"}},
                {"index": 3, "codec_type": "data", "codec_name": "bin_data"},
                {"index": 4, "codec_type": "subtitle", "codec_name": "subrip"}
            ],
            "chapters": [],
            "format": {"duration": "1.000000"}
        });
        let header = file_header(answer.to_string().as_bytes()).unwrap();
        let tracks: Vec<(i64, &str)> = header.tracks.iter().map(|track| (track.id, track.r#type.as_str())).collect();
        assert_eq!(tracks, [(0, "video"), (4, "subtitles")]);
        assert!(header.chapters.is_empty(), "a file without chapters has no edition");
    }

    #[test]
    fn an_answer_without_chapters_is_refused() {
        // What ffprobe writes for a file it cannot read, and Probe's answer, which was not asked for chapters.
        for answer in ["{\n\n}\n", r#"{"streams": [], "format": {"duration": "1.000000"}}"#] {
            assert_eq!(file_header(answer.as_bytes()), Err("the header holds no chapter list".to_string()), "{answer}");
        }
        for answer in ["", "not JSON", r#"{"streams": [], "chapters": ["#] {
            assert!(file_header(answer.as_bytes()).is_err(), "{answer}");
        }
        let odd = r#"{"streams": [], "chapters": [], "format": {"duration": "long"}}"#;
        assert_eq!(file_header(odd.as_bytes()), Err("the header's length is no number: long".to_string()));
    }

    #[test]
    fn the_reader_prefers_the_new_header() {
        let new = answer(json!({"index": 0, "codec_type": "video", "codec_name": "vc1"}));
        let old = br#"{"tracks": [{"id": 0, "type": "video", "codec": "MPEG-1/2"}], "chapters": []}"#.to_vec();
        let codec_in = |files: &[(&str, &[u8])]| {
            let read = |name: &str| files.iter().find(|(own, _)| *own == name).map(|(_, bytes)| Ok(bytes.to_vec()));
            header_in(&read, &str::to_string).map(|(_, header)| header.map(|header| header.tracks[0].codec.clone()))
        };
        assert_eq!(codec_in(&[(OLD_HEADER, &old), (HEADER, &new)]), Some(Ok("VC-1".to_string())));
        assert_eq!(codec_in(&[(HEADER, &new)]), Some(Ok("VC-1".to_string())));
        assert_eq!(codec_in(&[(OLD_HEADER, &old)]), Some(Ok("MPEG-1/2".to_string())));
        assert_eq!(codec_in(&[]), None);
        // A new header that cannot be read is said to be so; the old one does not stand in for it.
        assert_eq!(
            codec_in(&[(HEADER, b"{}"), (OLD_HEADER, &old)]),
            Some(Err("header.json: the header holds no chapter list".to_string()))
        );
        let cut = codec_in(&[(OLD_HEADER, b"{")]).unwrap().unwrap_err();
        assert!(cut.starts_with("mkvmerge.json: "), "{cut}");
    }

    #[test]
    fn a_folder_without_a_header_is_the_error_of_a_missing_file_with_both_names() {
        // A path that holds ": " is shown whole.
        let tree = MemTree::new("made up: recordings", "recordings");
        let dir = PathKey::new("disc-a/t00");
        assert_eq!(header_of(&tree, &dir), None);
        let why = "[Errno 2] No such file or directory: 'made up: recordings/disc-a/t00/header.json' or \
                   'made up: recordings/disc-a/t00/mkvmerge.json'";
        assert_eq!(read_header(&tree, &dir), Err(why.to_string()));
    }

    #[test]
    fn a_new_header_that_cannot_be_opened_is_the_error_alone() {
        let mut tree = MemTree::new("corpus/owner", "owner");
        // The reader's text holds the path, as the one of a folder on disk does.
        let denied = "[Errno 13] Permission denied: 'corpus/owner/disc-a/t00/header.json'";
        tree.insert_lazy("disc-a/t00/header.json", Arc::new(move || Err(denied.to_string())));
        tree.insert_file("disc-a/t00/mkvmerge.json", r#"{"tracks": []}"#);
        assert_eq!(read_header(&tree, &PathKey::new("disc-a/t00")), Err(denied.to_string()));
    }

    #[test]
    fn a_byte_order_mark_before_either_header_is_dropped() {
        let new = answer(json!({"index": 0, "codec_type": "video", "codec_name": "vc1"}));
        let old = br#"{"tracks": [{"id": 0, "type": "video", "codec": "MPEG-1/2"}]}"#.to_vec();
        for (file, bytes, codec) in [(HEADER, new, "VC-1"), (OLD_HEADER, old, "MPEG-1/2")] {
            let marked = [b"\xef\xbb\xbf".to_vec(), bytes].concat();
            let read = |name: &str| (name == file).then(|| Ok(marked.clone()));
            let (_, header) = header_in(&read, &str::to_string).unwrap();
            assert_eq!(header.map(|header| header.tracks[0].codec.clone()), Ok(codec.to_string()), "{file}");
        }
    }
}
