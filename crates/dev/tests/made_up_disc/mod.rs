//! Made-up discs of episodes and extras as TheDiscDB's data gives them: a scan log and its record. Shared by the tests
//! of `episode-order` and `episode-replay`.

use lazymkv_core::testsupport::scan_text;
use lazymkv_dev::cmd::episode_replay::Inserted;

const AUDIO: &[(u32, &str)] = &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];

/// One made-up title: its length in minutes and, for an episode, its season and TheDiscDB's episode text.
pub type Row<'a> = (u32, Option<(u32, &'a str)>);

/// One made-up title with its place on the disc: its source file or DVD title number, its segment map and its picture.
struct Shaped<'a> {
    row: Row<'a>,
    source: String,
    segments: &'a str,
    picture: &'a str,
}

/// A made-up disc whose titles lie in the order given, title 1 first: its scan log and its record.
pub fn made_up(dvd: bool, label: &str, rows: &[Row<'_>]) -> Inserted {
    let numbers: Vec<String> = (1..=rows.len()).map(|number| number.to_string()).collect();
    let shaped: Vec<Shaped<'_>> = rows
        .iter()
        .zip(&numbers)
        .zip(1..)
        .map(|((row, number), at)| match dvd {
            true => Shaped { row: *row, source: format!("{at:02}"), segments: "1-8", picture: "720x480" },
            false => Shaped {
                row: *row,
                source: format!("{:05}.mpls", 800 + at),
                segments: number.as_str(),
                picture: "1920x1080",
            },
        })
        .collect();
    built(dvd, label, &shaped)
}

/// A Blu-ray of season 1 with episodes 1 to 3 on which nothing is simple: the playlists lie in another order than the
/// titles, title 4 is a play-all of the first two episodes by its segments, and title 5 is an extra of an episode's
/// length with a smaller picture.
pub fn untidy_blu_ray(label: &str) -> Inserted {
    let title = |minutes: u32, episode: Option<&'static str>, playlist: u32, segments, picture| Shaped {
        row: (minutes, episode.map(|text| (1, text))),
        source: format!("{playlist:05}.mpls"),
        segments,
        picture,
    };
    let titles = [
        title(43, Some("3"), 803, "13", "1920x1080"),
        title(43, Some("1"), 801, "11", "1920x1080"),
        title(43, Some("2"), 802, "12", "1920x1080"),
        title(86, None, 800, "11,12", "1920x1080"),
        title(43, None, 810, "20", "720x480"),
    ];
    built(false, label, &titles)
}

/// The scan log and the record of these titles.
fn built(dvd: bool, label: &str, titles: &[Shaped<'_>]) -> Inserted {
    let lengths: Vec<String> = titles.iter().map(|title| format!("0:{:02}:00", title.row.0)).collect();
    // A Blu-ray title's source is its attribute 16, a DVD title's its attribute 24.
    let attrs: Vec<Vec<(u32, &str)>> = titles
        .iter()
        .zip(&lengths)
        .map(|(title, length)| {
            let source = (if dvd { 24 } else { 16 }, title.source.as_str());
            vec![(8, "8"), (9, length.as_str()), source, (26, title.segments)]
        })
        .collect();
    let codec = if dvd { "V_MPEG2" } else { "V_MPEG4/ISO/AVC" };
    let video: Vec<Vec<(u32, &str)>> =
        titles.iter().map(|title| vec![(1, "Video"), (5, codec), (19, title.picture)]).collect();
    let streams: Vec<Vec<(u32, &[(u32, &str)])>> =
        video.iter().map(|video| vec![(0, video.as_slice()), (1, AUDIO)]).collect();
    let scanned: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> = attrs
        .iter()
        .zip(&streams)
        .zip(1u32..)
        .map(|((attrs, streams), number)| (number, attrs.as_slice(), streams.as_slice()))
        .collect();
    let log = scan_text(&[(1, if dvd { "DVD disc" } else { "Blu-ray disc" }), (32, label)], &scanned);
    let record: Vec<String> = titles
        .iter()
        .zip(&lengths)
        .zip(1u32..)
        .map(|((title, length), number)| {
            let item = match title.row.1 {
                Some((season, text)) => format!(
                    r#""Item": {{"Title": "Made Up", "Type": "Episode", "Season": "{season}", "Episode": "{text}"}},"#
                ),
                None => r#""Item": {"Title": "Made Up", "Type": "Extra"},"#.to_string(),
            };
            let (source, segments) = (&title.source, title.segments);
            format!(
                "{{\"Index\": {number}, \"SourceFile\": \"{source}\", \"SegmentMap\": \"{segments}\", \
                 \"Duration\": \"{length}\", {item} \"Tracks\": []}}"
            )
        })
        .collect();
    let format = if dvd { "DVD" } else { "Blu-ray" };
    let record = format!(r#"{{"Format": "{format}", "Titles": [{}]}}"#, record.join(", "));
    Inserted { log: Some(log), record: Some(record) }
}
