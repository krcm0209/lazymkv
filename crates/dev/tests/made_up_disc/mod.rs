//! A made-up disc of episodes and extras as TheDiscDB's data gives one: a scan log and its record. Shared by the tests
//! of `episode-order` and `episode-replay`.

use lazymkv_core::testsupport::scan_text;
use lazymkv_dev::cmd::episode_replay::Inserted;

const VIDEO: &[(u32, &str)] = &[(1, "Video"), (5, "V_MPEG4/ISO/AVC"), (19, "1920x1080")];
const DVD_VIDEO: &[(u32, &str)] = &[(1, "Video"), (5, "V_MPEG2"), (19, "720x480")];
const AUDIO: &[(u32, &str)] = &[(1, "Audio"), (3, "eng"), (5, "A_AC3"), (6, "DD"), (7, "Dolby Digital"), (14, "2")];

/// One made-up title: its length in minutes and, for an episode, its season and TheDiscDB's episode text.
pub type Row<'a> = (u32, Option<(u32, &'a str)>);

/// A made-up disc whose titles lie in the order given, title 1 first: its scan log and its record.
pub fn made_up(dvd: bool, label: &str, rows: &[Row<'_>]) -> Inserted {
    let attrs: Vec<Vec<(u32, String)>> = rows
        .iter()
        .zip(1u32..)
        .map(|((minutes, _), number)| {
            let mut attrs = vec![(8, "8".to_string()), (9, format!("0:{minutes:02}:00"))];
            if !dvd {
                attrs.push((16, format!("{:05}.mpls", 800 + number)));
            }
            if dvd {
                attrs.push((24, format!("{number:02}")));
            }
            attrs.push((26, if dvd { "1-8".to_string() } else { number.to_string() }));
            attrs
        })
        .collect();
    let borrowed: Vec<Vec<(u32, &str)>> =
        attrs.iter().map(|row| row.iter().map(|(id, text)| (*id, text.as_str())).collect()).collect();
    let streams: [(u32, &[(u32, &str)]); 2] = [(0, if dvd { DVD_VIDEO } else { VIDEO }), (1, AUDIO)];
    let titles: Vec<(u32, &[(u32, &str)], &[(u32, &[(u32, &str)])])> =
        borrowed.iter().zip(1u32..).map(|(row, number)| (number, row.as_slice(), streams.as_slice())).collect();
    let log = scan_text(&[(1, if dvd { "DVD disc" } else { "Blu-ray disc" }), (32, label)], &titles);
    let record: Vec<String> = rows
        .iter()
        .zip(1u32..)
        .map(|((minutes, episode), number)| {
            let item = match episode {
                Some((season, text)) => format!(
                    r#""Item": {{"Title": "Made Up", "Type": "Episode", "Season": "{season}", "Episode": "{text}"}},"#
                ),
                None => r#""Item": {"Title": "Made Up", "Type": "Extra"},"#.to_string(),
            };
            let (source, map) = match dvd {
                true => (format!("{number:02}"), "1-8".to_string()),
                false => (format!("{:05}.mpls", 800 + number), number.to_string()),
            };
            format!(
                "{{\"Index\": {number}, \"SourceFile\": \"{source}\", \"SegmentMap\": \"{map}\", \
                 \"Duration\": \"0:{minutes:02}:00\", {item} \"Tracks\": []}}"
            )
        })
        .collect();
    let format = if dvd { "DVD" } else { "Blu-ray" };
    let record = format!(r#"{{"Format": "{format}", "Titles": [{}]}}"#, record.join(", "));
    Inserted { log: Some(log), record: Some(record) }
}
