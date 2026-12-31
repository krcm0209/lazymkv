//! Track metadata in the final file (design spec 8.10): the file's tracks in order (video as the scan lists it,
//! audio in 8.6's order, subtitles by language and each language's forced, regular, SDH: the what-to-keep design, part
//! 9.2), each with its language tag and name and the flags `ffmpeg` sets (default, forced, hearing-impaired,
//! original, and on a sound track commentary and visual-impaired: the same design, part 9.4), every default flag
//! explicit, the default-subtitle rule, and chapters kept. Pure (RP19): it reads the scan's title and the decisions of
//! Tasks 8 (audio) and 10 (subtitles). Written from the spec (RP20). Task 12's `verify_final` checks a partial file
//! against the layout, Task 13 puts it in the `FileDecision`, Task 16 prints it.

use crate::disc::{Flags, StreamKind, Title};
use crate::keep::repeats::Copies;
use crate::keep::{Answers, FirstSubtitles, Languages};
use crate::lang::Wanted;
use crate::tracks::audio::AudioDecision;
use crate::tracks::subtitle::{language_of, place_of, SubtitleDecision};
use crate::tracks::{SoundKind, SubtitleRole};
use crate::verify::VerifyReport;

/// One track of the final file (spec 8.10), with the values that the remux writes for it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OutputTrack {
    /// The scan stream (0-based, within the title) the track comes from.
    pub stream: u32,
    /// Video, audio or subtitles.
    pub kind: StreamKind,
    /// The language tag (8.10): attribute 3 of the scan stream (for audio, the decision's copy of it); no tag for a stream
    /// with no code, an empty code or "und" (8.6 "Languages"; "-" counts as no code). "zxx", "mul" and "mis" keep their tag.
    pub language: Option<String>,
    /// The track name: None for video, the audio decision's name ("TrueHD Atmos 7.1"), the subtitle decision's name
    /// ("English (Forced)", "English", "English (SDH)").
    pub name: Option<String>,
    /// The default flag, always written: the first video track, the audio decision's default track, and
    /// `default_subtitle`'s track.
    pub default: bool,
    /// The forced flag: the forced subtitle track only.
    pub forced: bool,
    /// The hearing-impaired flag: the SDH subtitle track only.
    pub hearing_impaired: bool,
    /// The original flag: the audio tracks 8.6 step 5 marks original.
    pub original: bool,
    /// The commentary flag: a kept sound track of kind `Commentary` (the what-to-keep design, part 9.4). Written only
    /// when true, so that a layout without it stays as it was.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub commentary: bool,
    /// The visual-impaired flag: a kept sound track of kind `AudioDescription` (the what-to-keep design, part 9.4).
    /// Written only when true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub visual_impaired: bool,
}

/// The final file's tracks and chapters (spec 8.10).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Layout {
    /// Video, then audio, then subtitles.
    pub tracks: Vec<OutputTrack>,
    /// 8.10 "Chapters are kept": always true.
    pub chapters_kept: bool,
}

/// Spec 8.10: the video streams as the scan lists them (a Dolby Vision enhancement layer kept as MakeMKV outputs it;
/// 3D video, attribute 6 containing "MVC", left out as the job profile leaves it out), the first with the default
/// flag; the audio tracks in the decision's order with its names, its default and original flags and, from its kind,
/// the commentary and visual-impaired flags (the what-to-keep design, part 9.4); the subtitle
/// tracks in the order of the user's languages, each language's forced, regular, SDH, the special and the further ones
/// last (a stable sort by `tracks::subtitle::place_of`; the what-to-keep design, parts 9.2 and 9.4), each tagged with
/// attribute 3 of its scan stream (no tag for a stream with no language, though 8.7 counted it as English: 8.10 "except
/// streams with no language"), with their names, forced and hearing-impaired flags, and the default flag on
/// `default_subtitle`'s track. The default audio is the kept track flagged default, else the first kept track. Every
/// flag is explicit (8.10: MakeMKV sets its own); chapters are kept.
pub fn layout(
    title: &Title,
    work: &Wanted,
    audio: &AudioDecision,
    subtitles: &SubtitleDecision,
    answers: &Answers,
) -> Layout {
    let mut tracks = Vec::new();
    let video = title.streams_of(StreamKind::Video).into_iter().filter(|stream| !stream.codec_short.contains("MVC"));
    for (position, stream) in video.enumerate() {
        tracks.push(OutputTrack {
            stream: stream.number,
            kind: StreamKind::Video,
            language: language_tag(stream.language.as_deref()),
            name: None,
            default: position == 0,
            forced: false,
            hearing_impaired: false,
            original: false,
            commentary: false,
            visual_impaired: false,
        });
    }
    for track in &audio.kept {
        tracks.push(OutputTrack {
            stream: track.stream,
            kind: StreamKind::Audio,
            language: language_tag(track.language.as_deref()),
            name: Some(track.name.clone()),
            default: track.default,
            forced: false,
            hearing_impaired: false,
            original: track.original,
            commentary: track.kind == Some(SoundKind::Commentary),
            visual_impaired: track.kind == Some(SoundKind::AudioDescription),
        });
    }
    let default = default_subtitle(title, work, default_sound(audio), subtitles, answers);
    let mut kept: Vec<_> = subtitles.kept.iter().collect();
    let languages = Languages::of_subtitles(answers, work);
    kept.sort_by_key(|track| place_of(title, &languages, track));
    for track in kept {
        tracks.push(OutputTrack {
            stream: track.stream,
            kind: StreamKind::Subtitles,
            language: language_tag(
                title.streams.iter().find(|stream| stream.number == track.stream).and_then(|stream| stream.language.as_deref()),
            ),
            name: Some(track.name.clone()),
            default: default == Some(track.stream),
            forced: track.forced,
            hearing_impaired: track.hearing_impaired,
            original: false,
            commentary: false,
            visual_impaired: false,
        });
    }
    Layout { tracks, chapters_kept: true }
}

/// Every stream of `title` that has a track in `staged.pairs` (KP6-R13) and is no copy, and the title's chapters: an
/// extra's layout. MakeMKV leaves out a subtitle stream for forced parts that turns out to be empty, and `final_args`
/// refuses a stream without a track. The tracks keep the scan's order and their language tags and get no names. The
/// first picture and the first sound play, a sound that is a copy by the track that stays for it; `forced` is set on a
/// subtitle track the disc marks as forced only. The streams of `copies` are left out (`keep::repeats::copies`). Def:
/// what-to-keep plan 6, T4.
pub fn keep_all(title: &Title, staged: &VerifyReport, copies: &Copies) -> Layout {
    let has_track = |number: u32| staged.pairs.iter().any(|&(stream, track)| stream == number && track.is_some());
    let first = |kind: StreamKind| {
        let stream = title.streams.iter().find(|stream| stream.kind == kind && has_track(stream.number))?.number;
        Some(copies.get(&stream).copied().unwrap_or(stream))
    };
    let play = [first(StreamKind::Video), first(StreamKind::Audio)];
    let tracks = title
        .streams
        .iter()
        .filter(|stream| has_track(stream.number) && !copies.contains_key(&stream.number))
        .map(|stream| OutputTrack {
            stream: stream.number,
            kind: stream.kind,
            language: language_tag(stream.language.as_deref()),
            name: None,
            default: play.contains(&Some(stream.number)),
            forced: stream.kind == StreamKind::Subtitles && stream.flags.has(Flags::FORCED),
            hearing_impaired: false,
            original: false,
            commentary: false,
            visual_impaired: false,
        })
        .collect();
    Layout { tracks, chapters_kept: true }
}

/// Spec 8.10's default subtitle for the language of `Answers.first_subtitles` (the what-to-keep design, part 9.2):
/// the forced track of that language when the default audio, whose language is `default_sound`, is in it; when it is
/// not, its regular track, or the SDH track when no regular track is kept (the forced track is then not default). 8.10
/// names the SDH fallback since ruling OR3 (2026-10-17); it serves the title whose only dialogue track is SDH. A track
/// without a language counts as English where 8.7 judges it so. A title without audio, or whose default audio has no
/// language, has its sound in no language. None when the track the rule names does not exist, when no subtitles are to
/// show by themselves, and for the film's own language while nobody knows it.
pub fn default_subtitle(
    title: &Title,
    work: &Wanted,
    default_sound: Option<&str>,
    subtitles: &SubtitleDecision,
    answers: &Answers,
) -> Option<u32> {
    let FirstSubtitles::Language(language) = &answers.first_subtitles else {
        return None;
    };
    let judged = Languages::of_subtitles(answers, work).contains("eng");
    let first = |role: SubtitleRole| {
        let shows = |stream: u32| match language_of(title, stream) {
            Some(code) => language.covers(code, work),
            None => judged && language.covers("eng", work),
        };
        subtitles.kept.iter().find(|track| track.role == role && shows(track.stream)).map(|track| track.stream)
    };
    if default_sound.is_some_and(|code| language.covers(code, work)) {
        first(SubtitleRole::Forced)
    } else {
        first(SubtitleRole::Regular).or_else(|| first(SubtitleRole::Sdh))
    }
}

/// A stream's language tag: None for a stream with no language as 8.6 "Languages" defines it ("A stream with no code or
/// `und`"; an empty code or "-" counts as no code), else its code. Independent of Task 8's grouping by
/// `lang::is_no_language`: "zxx", "mul" and "mis" are ISO 639-2 codes that a Matroska file can hold, and they keep
/// their tag.
pub(crate) fn language_tag(code: Option<&str>) -> Option<String> {
    match code {
        None => None,
        Some(code) if code.is_empty() || code == "-" || code.eq_ignore_ascii_case("und") => None,
        Some(code) => Some(code.to_string()),
    }
}

/// The language of the file's default audio track: the kept track flagged default, else the first kept track.
fn default_sound(audio: &AudioDecision) -> Option<&str> {
    let default = audio.kept.iter().find(|track| track.default).or_else(|| audio.kept.first());
    default.and_then(|track| track.language.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codec::codec;
    use crate::disc::Stream;
    use crate::keep::{FirstSubtitles, Language, SubtitleLanguages};
    use crate::lang::wanted_languages;
    use crate::settings::Settings;
    use crate::tracks::audio::{AudioTrack, LangGroup};
    use crate::tracks::subtitle::{SubtitleCase, SubtitleTrack};
    use crate::tracks::{subtitle_name, SoundKind};
    use serde_json::Value;

    /// MakeMKV's attributes 5, 6 and 7 for the fixtures' codecs.
    const HEVC: (&str, &str, &str) = ("V_MPEGH/ISO/HEVC", "MpegH", "MpegH HEVC Main10@L5.1");
    const HEVC_ENHANCEMENT: (&str, &str, &str) =
        ("V_MPEGH/ISO/HEVC", "MpegH", "MpegH HEVC Main10@L5.1 (dvhe.07.06 BL+FEL+RPU)");
    const AVC: (&str, &str, &str) = ("V_MPEG4/ISO/AVC", "Mpeg4", "Mpeg4 AVC High@L4.1");
    const MVC: (&str, &str, &str) = ("V_MPEG4/ISO/MVC", "Mpeg4 MVC", "Mpeg4 MVC High@L4.1");
    const TRUEHD_ATMOS: (&str, &str, &str) = ("A_TRUEHD", "TrueHD", "TrueHD Atmos");
    const DTS_HD_MA: (&str, &str, &str) = ("A_DTS", "DTS-HD MA", "DTS-HD Master Audio");
    const AC3: (&str, &str, &str) = ("A_AC3", "DD", "Dolby Digital");
    const PGS: (&str, &str, &str) = ("S_HDMV/PGS", "PGS", "HDMV PGS Subtitles");

    /// A scan stream with only the attributes the layout reads (kind, language, codec).
    fn stream(number: u32, kind: StreamKind, language: Option<&str>, (id, short, long): (&str, &str, &str)) -> Stream {
        Stream {
            number,
            kind,
            name: None,
            language: language.map(str::to_string),
            codec: codec(id, short, long),
            codec_id: id.to_string(),
            codec_short: short.to_string(),
            codec_long: long.to_string(),
            bitrate_text: None,
            bitrate_kbps: None,
            channels: None,
            sample_rate: None,
            sample_size: None,
            video_size: None,
            flags: Flags::default(),
            tree_info: None,
            layout_name: None,
            output_codec: None,
            conversion: None,
            file_codec: codec(id, short, long),
        }
    }

    /// Title 0 with `chapters` chapters and `streams`.
    fn title(chapters: u32, streams: Vec<Stream>) -> Title {
        Title {
            number: 0,
            name: None,
            chapters,
            seconds: Some(7140),
            size: None,
            source_file: Some("00800.mpls".to_string()),
            dvd_title: None,
            segment_count: None,
            segment_map: String::new(),
            segments: Vec::new(),
            truncated: false,
            output_name: None,
            comment: None,
            streams,
        }
    }

    /// A kept audio track named `name`: the layout copies the name the audio decision gives (Task 8 builds it as 8.10's
    /// "<display>[ <Atmos|DTS:X>] <layout>" and tests that rule), so the fixtures give it.
    #[allow(clippy::too_many_arguments)]
    fn audio_track(
        stream: u32,
        language: Option<&str>,
        group: LangGroup,
        (id, short, long): (&str, &str, &str),
        channels: u32,
        name: &str,
        default: bool,
        original: bool,
    ) -> AudioTrack {
        let codec = codec(id, short, long);
        let object = codec.object;
        AudioTrack {
            stream,
            language: language.map(str::to_string),
            group,
            file_codec: codec.clone(),
            codec,
            channels,
            tier: None,
            object,
            sample_size: None,
            sample_rate: None,
            bitrate_kbps: None,
            first_of_language: true,
            name: name.to_string(),
            default,
            original,
            kind: None,
        }
    }

    /// An audio decision keeping `kept` in that order.
    fn audio(kept: Vec<AudioTrack>) -> AudioDecision {
        let reference = kept.first().map(|track| track.stream);
        AudioDecision {
            kept,
            dropped: Vec::new(),
            reference,
            verdict_reference: None,
            notes: Vec::new(),
            reviews: Vec::new(),
            confidence: 0.95,
            description_alignment: None,
            menu: Vec::new(),
            in_doubt: Vec::new(),
            remembered_by: Vec::new(),
            doubted_by_menu: false,
        }
    }

    /// A kept subtitle track in `role`, flagged and named as 8.7 says.
    fn subtitle(stream: u32, role: SubtitleRole) -> SubtitleTrack {
        SubtitleTrack {
            stream,
            role,
            name: subtitle_name(Some("eng"), role, false),
            forced: role == SubtitleRole::Forced,
            hearing_impaired: role == SubtitleRole::Sdh,
            commentary: false,
            default: false,
            events: Some(if role == SubtitleRole::Forced { 40 } else { 1200 }),
            closed_captions: false,
            parent: None,
            decided_by: "count".to_string(),
        }
    }

    /// A subtitle decision keeping `kept` in that order.
    fn subtitles(kept: Vec<SubtitleTrack>) -> SubtitleDecision {
        SubtitleDecision {
            kept,
            dropped: Vec::new(),
            set_aside: Vec::new(),
            full: Vec::new(),
            groups: Vec::new(),
            dialogue_group: None,
            dialogue_pick: None,
            pairs: Vec::new(),
            case: SubtitleCase::Alignment,
            confidence: 0.85,
            notes: Vec::new(),
            reviews: Vec::new(),
            in_doubt: Vec::new(),
            remembered_by: Vec::new(),
            called_commentary: Vec::new(),
        }
    }

    /// A Spanish film: video, Spanish TrueHD Atmos, English DTS-HD MA and Dolby Digital, three English PGS streams.
    fn film_title() -> Title {
        title(
            16,
            vec![
                stream(0, StreamKind::Video, None, HEVC),
                stream(1, StreamKind::Audio, Some("spa"), TRUEHD_ATMOS),
                stream(2, StreamKind::Audio, Some("eng"), DTS_HD_MA),
                stream(3, StreamKind::Audio, Some("eng"), AC3),
                stream(4, StreamKind::Subtitles, Some("eng"), PGS),
                stream(5, StreamKind::Subtitles, Some("eng"), PGS),
                stream(6, StreamKind::Subtitles, Some("eng"), PGS),
            ],
        )
    }

    /// The film's audio as 8.6 step 5 orders it with original_language_first on: Spanish first (default, original),
    /// then English.
    fn film_audio() -> AudioDecision {
        audio(vec![
            audio_track(1, Some("spa"), LangGroup::Original, TRUEHD_ATMOS, 8, "TrueHD Atmos 7.1", true, true),
            audio_track(2, Some("eng"), LangGroup::English, DTS_HD_MA, 6, "DTS-HD MA 5.1", false, false),
            audio_track(3, Some("eng"), LangGroup::English, AC3, 2, "Dolby Digital 2.0", false, false),
        ])
    }

    /// The film's subtitles: stream 5 forced, 4 regular, 6 SDH.
    fn film_subtitles() -> SubtitleDecision {
        subtitles(vec![
            subtitle(5, SubtitleRole::Forced),
            subtitle(4, SubtitleRole::Regular),
            subtitle(6, SubtitleRole::Sdh),
        ])
    }

    /// One English audio track at `stream`, default and original (an English work).
    fn english_audio(stream: u32) -> AudioDecision {
        audio(vec![audio_track(stream, Some("eng"), LangGroup::English, DTS_HD_MA, 6, "DTS-HD MA 5.1", true, true)])
    }

    /// The layout under the rules from before the choices, for a work whose original language nobody knows.
    fn laid_out(title: &Title, audio: &AudioDecision, subtitles: &SubtitleDecision) -> Layout {
        layout(title, &wanted_languages(None), audio, subtitles, &Answers::before_choices(&Settings::default()))
    }

    /// The default subtitle of `film_title` under the rules from before the choices, for English or Spanish default
    /// sound.
    fn default_of(english_sound: bool, subtitles: &SubtitleDecision) -> Option<u32> {
        let sound = if english_sound { "eng" } else { "spa" };
        let answers = Answers::before_choices(&Settings::default());
        default_subtitle(&film_title(), &wanted_languages(None), Some(sound), subtitles, &answers)
    }

    /// (stream, default) of a layout's subtitle tracks, in file order.
    fn subtitle_defaults(layout: &Layout) -> Vec<(u32, bool)> {
        layout
            .tracks
            .iter()
            .filter(|track| track.kind == StreamKind::Subtitles)
            .map(|track| (track.stream, track.default))
            .collect()
    }

    #[test]
    fn with_english_default_audio_the_forced_track_is_the_default_subtitle() {
        assert_eq!(default_of(true, &film_subtitles()), Some(5));
    }

    #[test]
    fn with_other_default_audio_the_regular_track_is_the_default_subtitle() {
        assert_eq!(default_of(false, &film_subtitles()), Some(4));
    }

    #[test]
    fn with_english_audio_and_no_forced_track_no_subtitle_is_default() {
        let kept = subtitles(vec![subtitle(4, SubtitleRole::Regular), subtitle(6, SubtitleRole::Sdh)]);
        assert_eq!(default_of(true, &kept), None);
    }

    #[test]
    fn with_other_audio_and_no_regular_track_the_sdh_track_is_the_default_subtitle() {
        let kept = subtitles(vec![subtitle(5, SubtitleRole::Forced), subtitle(6, SubtitleRole::Sdh)]);
        assert_eq!(default_of(false, &kept), Some(6));
    }

    #[test]
    fn with_other_audio_and_only_a_forced_track_no_subtitle_is_default() {
        let kept = subtitles(vec![subtitle(5, SubtitleRole::Forced)]);
        assert_eq!(default_of(false, &kept), None);
    }

    #[test]
    fn without_a_kept_subtitle_track_there_is_no_default_subtitle() {
        assert_eq!(default_of(true, &subtitles(Vec::new())), None);
        assert_eq!(default_of(false, &subtitles(Vec::new())), None);
    }

    #[test]
    fn the_default_subtitle_follows_the_language_of_the_sound() {
        // English streams 1 to 3, German 4 to 7 and a track without a language, 8.
        let codes = ["eng", "eng", "eng", "deu", "deu", "deu", "deu", "und"];
        let streams = codes.iter().zip(1..).map(|(code, number)| {
            stream(number, StreamKind::Subtitles, Some(code), PGS)
        });
        let film = title(16, streams.collect());
        let kept = |tracks: &[(u32, SubtitleRole)]| {
            subtitles(tracks.iter().map(|(number, role)| subtitle(*number, *role)).collect())
        };
        use SubtitleRole::*;
        let english = [(1, Forced), (2, Regular), (3, Sdh)];
        let all = kept(&[&english[..], &[(4, Forced), (5, Regular), (6, Sdh)]].concat());
        let no_regular = kept(&[&english[..], &[(4, Forced), (6, Sdh)]].concat());
        let code = |code: &&str| Language::Code(code.to_string());
        let answers = |languages: &[&str], first| Answers {
            subtitle_languages: SubtitleLanguages::List(languages.iter().map(code).collect()),
            first_subtitles: first,
            before_choices: false,
            ..Answers::before_choices(&Settings::default())
        };
        let shown = |language: &str| FirstSubtitles::Language(code(&language));
        let german = answers(&["eng", "deu"], shown("deu"));
        let default = |sound, kept: &SubtitleDecision, answers: &Answers| {
            default_subtitle(&film, &wanted_languages(None), sound, kept, answers)
        };
        for sound in ["deu", "ger"] {
            assert_eq!(default(Some(sound), &all, &german), Some(4), "{sound}");
        }
        for sound in [Some("eng"), Some("und"), None] {
            assert_eq!(default(sound, &all, &german), Some(5), "{sound:?}");
            assert_eq!(default(sound, &no_regular, &german), Some(6), "{sound:?}");
        }
        // The film's own language stands for its codes; nobody knows it here but in the last case.
        let own = answers(&["eng", "deu"], FirstSubtitles::Language(Language::Own));
        for none in [&own, &answers(&["eng", "deu"], FirstSubtitles::None)] {
            assert_eq!(default(Some("eng"), &all, none), None);
            assert_eq!(default(Some("deu"), &all, none), None);
        }
        assert_eq!(default_subtitle(&film, &wanted_languages(Some("de")), Some("eng"), &all, &own), Some(5));
        // A special or a further track never shows by itself.
        for role in [Special, Further] {
            for sound in ["eng", "deu"] {
                assert_eq!(default(Some(sound), &kept(&[(2, Regular), (7, role)]), &german), None, "{role:?} {sound}");
            }
        }
        // A track without a language counts as English where it is judged with the English ones, and there alone.
        let nameless = kept(&[(8, Regular)]);
        assert_eq!(default(Some("deu"), &nameless, &answers(&["eng", "deu"], shown("eng"))), Some(8));
        assert_eq!(default(Some("eng"), &nameless, &german), None);
        assert_eq!(default(Some("deu"), &nameless, &answers(&["deu"], shown("eng"))), None);
    }

    #[test]
    fn the_file_holds_video_then_audio_then_subtitles_with_every_flag_set() {
        let eng = Some("eng".to_string());
        let expected = Layout {
            tracks: vec![
                OutputTrack {
                    stream: 0,
                    kind: StreamKind::Video,
                    language: None,
                    name: None,
                    default: true,
                    forced: false,
                    hearing_impaired: false,
                    original: false,
                    commentary: false,
                    visual_impaired: false,
                },
                OutputTrack {
                    stream: 1,
                    kind: StreamKind::Audio,
                    language: Some("spa".to_string()),
                    name: Some("TrueHD Atmos 7.1".to_string()),
                    default: true,
                    forced: false,
                    hearing_impaired: false,
                    original: true,
                    commentary: false,
                    visual_impaired: false,
                },
                OutputTrack {
                    stream: 2,
                    kind: StreamKind::Audio,
                    language: eng.clone(),
                    name: Some("DTS-HD MA 5.1".to_string()),
                    default: false,
                    forced: false,
                    hearing_impaired: false,
                    original: false,
                    commentary: false,
                    visual_impaired: false,
                },
                OutputTrack {
                    stream: 3,
                    kind: StreamKind::Audio,
                    language: eng.clone(),
                    name: Some("Dolby Digital 2.0".to_string()),
                    default: false,
                    forced: false,
                    hearing_impaired: false,
                    original: false,
                    commentary: false,
                    visual_impaired: false,
                },
                OutputTrack {
                    stream: 5,
                    kind: StreamKind::Subtitles,
                    language: eng.clone(),
                    name: Some("English (Forced)".to_string()),
                    default: false,
                    forced: true,
                    hearing_impaired: false,
                    original: false,
                    commentary: false,
                    visual_impaired: false,
                },
                OutputTrack {
                    stream: 4,
                    kind: StreamKind::Subtitles,
                    language: eng.clone(),
                    name: Some("English".to_string()),
                    default: true,
                    forced: false,
                    hearing_impaired: false,
                    original: false,
                    commentary: false,
                    visual_impaired: false,
                },
                OutputTrack {
                    stream: 6,
                    kind: StreamKind::Subtitles,
                    language: eng,
                    name: Some("English (SDH)".to_string()),
                    default: false,
                    forced: false,
                    hearing_impaired: true,
                    original: false,
                    commentary: false,
                    visual_impaired: false,
                },
            ],
            chapters_kept: true,
        };
        assert_eq!(laid_out(&film_title(), &film_audio(), &film_subtitles()), expected);
    }

    #[test]
    fn every_video_stream_is_kept_in_scan_order_and_only_the_first_is_default() {
        let two_layers = title(
            16,
            vec![
                stream(0, StreamKind::Video, None, HEVC),
                stream(1, StreamKind::Video, None, HEVC_ENHANCEMENT),
                stream(2, StreamKind::Audio, Some("eng"), DTS_HD_MA),
            ],
        );
        let got = laid_out(&two_layers, &english_audio(2), &subtitles(Vec::new()));
        let video: Vec<(u32, bool, Option<String>, Option<String>)> = got
            .tracks
            .iter()
            .filter(|track| track.kind == StreamKind::Video)
            .map(|track| (track.stream, track.default, track.language.clone(), track.name.clone()))
            .collect();
        assert_eq!(video, vec![(0, true, None, None), (1, false, None, None)]);
    }

    #[test]
    fn three_d_video_is_left_out() {
        let three_d = title(
            12,
            vec![
                stream(0, StreamKind::Video, None, AVC),
                stream(1, StreamKind::Video, None, MVC),
                stream(2, StreamKind::Audio, Some("eng"), AC3),
            ],
        );
        let kept = audio(vec![
            audio_track(2, Some("eng"), LangGroup::English, AC3, 6, "Dolby Digital 5.1", true, true),
        ]);
        let got = laid_out(&three_d, &kept, &subtitles(Vec::new()));
        let streams: Vec<(u32, StreamKind)> = got.tracks.iter().map(|track| (track.stream, track.kind)).collect();
        assert_eq!(streams, vec![(0, StreamKind::Video), (2, StreamKind::Audio)]);
    }

    #[test]
    fn audio_keeps_the_decisions_order_and_flags() {
        let kept = audio(vec![
            audio_track(2, Some("eng"), LangGroup::English, DTS_HD_MA, 6, "DTS-HD MA 5.1", true, true),
            audio_track(3, Some("eng"), LangGroup::English, AC3, 2, "Dolby Digital 2.0", false, true),
            audio_track(1, Some("und"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
        ]);
        let got = laid_out(&film_title(), &kept, &subtitles(Vec::new()));
        let flags: Vec<(u32, bool, bool, bool, bool)> = got
            .tracks
            .iter()
            .filter(|track| track.kind == StreamKind::Audio)
            .map(|track| (track.stream, track.default, track.original, track.forced, track.hearing_impaired))
            .collect();
        assert_eq!(flags, vec![(2, true, true, false, false), (3, false, true, false, false), (1, false, false, false, false)]);
    }

    #[test]
    fn a_kept_commentary_and_a_description_carry_their_flags() {
        // One track of no kind, then one of each kind. Only the first two kinds have a flag of their own.
        let kinds = std::iter::once(None).chain(SoundKind::ALL.into_iter().map(Some));
        let kept = audio(
            kinds
                .zip(1..)
                .map(|(kind, number)| AudioTrack {
                    kind,
                    ..audio_track(number, Some("eng"), LangGroup::English, AC3, 2, "Dolby Digital 2.0", false, false)
                })
                .collect(),
        );
        let got = laid_out(&film_title(), &kept, &film_subtitles());
        let flagged = |want: fn(&OutputTrack) -> bool| -> Vec<(StreamKind, u32)> {
            got.tracks.iter().filter(|track| want(track)).map(|track| (track.kind, track.stream)).collect()
        };
        assert_eq!(flagged(|track| track.commentary), vec![(StreamKind::Audio, 2)]);
        assert_eq!(flagged(|track| track.visual_impaired), vec![(StreamKind::Audio, 3)]);
        let value = serde_json::to_value(&got).unwrap();
        let keys = |key: &str| -> Vec<Value> {
            value["tracks"].as_array().unwrap().iter().filter_map(|track| track.get(key).cloned()).collect()
        };
        assert_eq!(keys("commentary"), vec![Value::Bool(true)]);
        assert_eq!(keys("visual_impaired"), vec![Value::Bool(true)]);
        assert_eq!(serde_json::from_value::<Layout>(value).unwrap(), got);
    }

    #[test]
    fn a_layout_written_before_the_two_flags_reads_them_as_false() {
        let text = r#"{"tracks":[{"stream":1,"kind":"audio","language":"eng","name":"Dolby Digital 2.0","default":true,"forced":false,"hearing_impaired":false,"original":true}],"chapters_kept":true}"#;
        let read = serde_json::from_str::<Layout>(text).unwrap();
        assert!(!read.tracks[0].commentary && !read.tracks[0].visual_impaired);
        assert_eq!(serde_json::to_string(&read).unwrap(), text);
    }

    #[test]
    fn audio_names_are_carried_unchanged_from_the_audio_decision() {
        let kept = audio(vec![
            audio_track(1, Some("spa"), LangGroup::Original, TRUEHD_ATMOS, 8, "Spanish Atmos Mix", true, true),
            audio_track(2, Some("eng"), LangGroup::English, DTS_HD_MA, 6, "Custom Name 2.0", false, false),
            audio_track(3, Some("eng"), LangGroup::English, AC3, 2, "TrueHD Atmos 7.1", false, false),
        ]);
        let names: Vec<(u32, Option<String>)> = laid_out(&film_title(), &kept, &subtitles(Vec::new()))
            .tracks
            .into_iter()
            .filter(|track| track.kind == StreamKind::Audio)
            .map(|track| (track.stream, track.name))
            .collect();
        assert_eq!(
            names,
            vec![
                (1, Some("Spanish Atmos Mix".to_string())),
                (2, Some("Custom Name 2.0".to_string())),
                (3, Some("TrueHD Atmos 7.1".to_string())),
            ]
        );
    }

    #[test]
    fn a_no_language_audio_track_has_no_language_tag() {
        let kept = audio(vec![
            audio_track(1, Some("spa"), LangGroup::Original, AC3, 6, "Dolby Digital 5.1", true, true),
            audio_track(2, Some("und"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            audio_track(3, None, LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            audio_track(4, Some("zxx"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            audio_track(5, Some("mul"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            audio_track(6, Some(""), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            // The tag drops only an empty code, "-" and "und" in any case; "mis" and "ZXX" keep theirs as written.
            audio_track(7, Some("-"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            audio_track(8, Some("UND"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            audio_track(9, Some("Und"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            audio_track(10, Some("mis"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
            audio_track(11, Some("ZXX"), LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", false, false),
        ]);
        let languages: Vec<Option<String>> = laid_out(&film_title(), &kept, &subtitles(Vec::new()))
            .tracks
            .into_iter()
            .filter(|track| track.kind == StreamKind::Audio)
            .map(|track| track.language)
            .collect();
        assert_eq!(
            languages,
            vec![
                Some("spa".to_string()),
                None,
                None,
                Some("zxx".to_string()),
                Some("mul".to_string()),
                None,
                None,
                None,
                None,
                Some("mis".to_string()),
                Some("ZXX".to_string()),
            ]
        );
    }

    #[test]
    fn subtitles_are_ordered_forced_regular_sdh_with_their_own_language_tag() {
        let mut undetermined = film_title();
        undetermined.streams[4].language = Some("und".to_string());
        let shuffled = subtitles(vec![
            subtitle(6, SubtitleRole::Sdh),
            subtitle(4, SubtitleRole::Regular),
            subtitle(5, SubtitleRole::Forced),
        ]);
        let got = laid_out(&undetermined, &english_audio(2), &shuffled);
        let eng = Some("eng".to_string());
        let subs: Vec<(u32, Option<String>, Option<String>, bool, bool)> = got
            .tracks
            .iter()
            .filter(|track| track.kind == StreamKind::Subtitles)
            .map(|track| (track.stream, track.language.clone(), track.name.clone(), track.forced, track.hearing_impaired))
            .collect();
        assert_eq!(
            subs,
            vec![
                (5, eng.clone(), Some("English (Forced)".to_string()), true, false),
                (4, None, Some("English".to_string()), false, false),
                (6, eng, Some("English (SDH)".to_string()), false, true),
            ]
        );
        assert!(got.tracks.iter().all(|track| !track.original || track.kind == StreamKind::Audio));
    }

    #[test]
    fn with_english_default_audio_the_forced_subtitle_is_flagged_default() {
        let got = laid_out(&film_title(), &english_audio(2), &film_subtitles());
        assert_eq!(subtitle_defaults(&got), vec![(5, true), (4, false), (6, false)]);
    }

    #[test]
    fn with_non_english_default_audio_the_regular_subtitle_is_flagged_default_and_the_forced_is_not() {
        let got = laid_out(&film_title(), &film_audio(), &film_subtitles());
        assert_eq!(subtitle_defaults(&got), vec![(5, false), (4, true), (6, false)]);
    }

    #[test]
    fn with_non_english_default_audio_and_no_regular_track_the_sdh_subtitle_is_flagged_default() {
        // OR3: the SDH track is default when it is the only English dialogue track kept.
        let kept = subtitles(vec![subtitle(5, SubtitleRole::Forced), subtitle(6, SubtitleRole::Sdh)]);
        let got = laid_out(&film_title(), &film_audio(), &kept);
        assert_eq!(subtitle_defaults(&got), vec![(5, false), (6, true)]);
    }

    #[test]
    fn a_no_language_default_audio_counts_as_not_english() {
        for language in [Some("und"), None] {
            let kept = audio(vec![
                audio_track(2, language, LangGroup::NoLanguage, AC3, 2, "Dolby Digital 2.0", true, false),
            ]);
            let got = laid_out(&film_title(), &kept, &film_subtitles());
            assert_eq!(subtitle_defaults(&got), vec![(5, false), (4, true), (6, false)], "{language:?}");
        }
    }

    #[test]
    fn without_audio_the_regular_subtitle_is_flagged_default() {
        let got = laid_out(&film_title(), &audio(Vec::new()), &film_subtitles());
        assert_eq!(subtitle_defaults(&got), vec![(5, false), (4, true), (6, false)]);
    }

    #[test]
    fn without_a_flagged_default_audio_the_first_audio_track_decides() {
        let english_first = audio(vec![
            audio_track(2, Some("eng"), LangGroup::English, DTS_HD_MA, 6, "DTS-HD MA 5.1", false, true),
            audio_track(1, Some("spa"), LangGroup::Original, TRUEHD_ATMOS, 8, "TrueHD Atmos 7.1", false, false),
        ]);
        let got = laid_out(&film_title(), &english_first, &film_subtitles());
        assert_eq!(subtitle_defaults(&got), vec![(5, true), (4, false), (6, false)]);
        let spanish_first = audio(vec![
            audio_track(1, Some("spa"), LangGroup::Original, TRUEHD_ATMOS, 8, "TrueHD Atmos 7.1", false, true),
            audio_track(2, Some("eng"), LangGroup::English, DTS_HD_MA, 6, "DTS-HD MA 5.1", false, false),
        ]);
        let got = laid_out(&film_title(), &spanish_first, &film_subtitles());
        assert_eq!(subtitle_defaults(&got), vec![(5, false), (4, true), (6, false)]);
    }

    #[test]
    fn the_default_audio_is_the_flagged_track_even_when_it_is_not_first() {
        let english_flagged = audio(vec![
            audio_track(1, Some("spa"), LangGroup::Original, TRUEHD_ATMOS, 8, "TrueHD Atmos 7.1", false, true),
            audio_track(2, Some("eng"), LangGroup::English, DTS_HD_MA, 6, "DTS-HD MA 5.1", true, false),
        ]);
        let got = laid_out(&film_title(), &english_flagged, &film_subtitles());
        assert_eq!(subtitle_defaults(&got), vec![(5, true), (4, false), (6, false)]);
        let spanish_flagged = audio(vec![
            audio_track(2, Some("eng"), LangGroup::English, DTS_HD_MA, 6, "DTS-HD MA 5.1", false, false),
            audio_track(1, Some("spa"), LangGroup::Original, TRUEHD_ATMOS, 8, "TrueHD Atmos 7.1", true, true),
        ]);
        let got = laid_out(&film_title(), &spanish_flagged, &film_subtitles());
        assert_eq!(subtitle_defaults(&got), vec![(5, false), (4, true), (6, false)]);
    }

    #[test]
    fn every_track_carries_an_explicit_default_flag() {
        let value = serde_json::to_value(laid_out(&film_title(), &film_audio(), &film_subtitles())).unwrap();
        let tracks = value["tracks"].as_array().unwrap();
        assert_eq!(tracks.len(), 7);
        for track in tracks {
            assert!(matches!(track["default"], Value::Bool(_)), "{track}");
        }
        let defaults = tracks.iter().filter(|track| track["default"] == Value::Bool(true)).count();
        assert_eq!(defaults, 3);
    }

    #[test]
    fn chapters_are_kept() {
        assert!(laid_out(&film_title(), &film_audio(), &film_subtitles()).chapters_kept);
        let unchaptered = title(0, vec![stream(0, StreamKind::Video, None, HEVC)]);
        assert!(laid_out(&unchaptered, &audio(Vec::new()), &subtitles(Vec::new())).chapters_kept);
    }

    #[test]
    fn the_layout_serialises_with_its_field_order_and_round_trips() {
        let one = Layout {
            tracks: vec![OutputTrack {
                stream: 4,
                kind: StreamKind::Subtitles,
                language: Some("eng".to_string()),
                name: Some("English (SDH)".to_string()),
                default: false,
                forced: false,
                hearing_impaired: true,
                original: false,
                commentary: false,
                visual_impaired: false,
            }],
            chapters_kept: true,
        };
        let text = serde_json::to_string(&one).unwrap();
        assert_eq!(
            text,
            r#"{"tracks":[{"stream":4,"kind":"subtitles","language":"eng","name":"English (SDH)","default":false,"forced":false,"hearing_impaired":true,"original":false}],"chapters_kept":true}"#
        );
        assert_eq!(serde_json::from_str::<Layout>(&text).unwrap(), one);
    }

    #[test]
    fn an_extra_keeps_every_track_the_rip_has() {
        let mut forced_only = stream(7, StreamKind::Subtitles, Some("eng"), PGS);
        forced_only.flags = Flags(6144);
        let title = title(
            5,
            vec![
                stream(0, StreamKind::Video, None, AVC),
                stream(1, StreamKind::Audio, Some("eng"), DTS_HD_MA),
                // The simpler copy of stream 1.
                stream(2, StreamKind::Audio, Some("eng"), AC3),
                stream(3, StreamKind::Audio, Some("fra"), AC3),
                stream(4, StreamKind::Subtitles, Some("eng"), PGS),
                stream(5, StreamKind::Subtitles, Some("und"), PGS),
                // Expected and missing from the file.
                stream(6, StreamKind::Subtitles, Some("fra"), PGS),
                forced_only,
                // MakeMKV removed it as empty, so the rip's report does not pair it.
                stream(8, StreamKind::Subtitles, Some("spa"), PGS),
                stream(9, StreamKind::Video, None, MVC),
                // A second picture that is in the file.
                stream(10, StreamKind::Video, None, AVC),
            ],
        );
        let staged = staged(&[0, 1, 2, 3, 4, 5, 7, 10], &[6]);
        let kept = keep_all(&title, &staged, &Copies::new());
        let track = |stream: u32, kind, language: Option<&str>, default, forced| OutputTrack {
            stream,
            kind,
            language: language.map(str::to_string),
            name: None,
            default,
            forced,
            hearing_impaired: false,
            original: false,
            commentary: false,
            visual_impaired: false,
        };
        assert_eq!(
            kept,
            Layout {
                tracks: vec![
                    track(0, StreamKind::Video, None, true, false),
                    track(1, StreamKind::Audio, Some("eng"), true, false),
                    track(2, StreamKind::Audio, Some("eng"), false, false),
                    track(3, StreamKind::Audio, Some("fra"), false, false),
                    track(4, StreamKind::Subtitles, Some("eng"), false, false),
                    track(5, StreamKind::Subtitles, None, false, false),
                    track(7, StreamKind::Subtitles, Some("eng"), false, true),
                    track(10, StreamKind::Video, None, false, false),
                ],
                chapters_kept: true,
            }
        );
        // Without the tracks that are copies of others. What stays for the first sound plays.
        let mut fewer = kept;
        fewer.tracks.retain(|track| ![1, 4].contains(&track.stream));
        fewer.tracks[1].default = true;
        assert_eq!(fewer.tracks[1].stream, 2);
        assert_eq!(keep_all(&title, &staged, &Copies::from([(1, 2), (4, 7)])), fewer);
        // Also when another sound, a commentary say, comes before it.
        fewer.tracks[1].default = false;
        fewer.tracks[2].default = true;
        assert_eq!((fewer.tracks[1].stream, fewer.tracks[2].stream), (2, 3));
        assert_eq!(keep_all(&title, &staged, &Copies::from([(1, 3), (4, 7)])), fewer);
    }

    /// A rip's report that pairs `found` with file tracks and lacks the expected `missing`.
    fn staged(found: &[u32], missing: &[u32]) -> VerifyReport {
        let paired = found.iter().map(|&stream| (stream, Some(i64::from(stream))));
        let mut pairs: Vec<(u32, Option<i64>)> = paired.collect();
        pairs.extend(missing.iter().map(|&stream| (stream, None)));
        VerifyReport {
            duration_ok: true,
            expected_seconds: 7140.0,
            file_seconds: 7140.0,
            chapters_ok: true,
            scan_chapters: 5,
            file_chapters: 5,
            tracks_ok: missing.is_empty(),
            pairs,
            extra_tracks: Vec::new(),
            unknown_removed: Vec::new(),
            mismatches: Vec::new(),
            unchecked: Vec::new(),
            read_errors: Vec::new(),
            ok: missing.is_empty(),
        }
    }
}
