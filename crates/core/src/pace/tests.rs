use super::*;

/// A sample of a kind that keeps neither drive nor kind of disc.
fn sample(kind: PaceKind, size: Option<u64>, ms: u64) -> Sample {
    Sample { kind, drive: None, disc: None, size, ms }
}

fn rip(drive: &str, disc: DiscFormat, size: u64, ms: u64) -> Sample {
    Sample { kind: PaceKind::Rip, drive: Some(drive.to_string()), disc: Some(disc), size: Some(size), ms }
}

fn work(kind: PaceKind, size: Option<u64>) -> Work {
    Work { kind, title: None, size }
}

fn origin(drive: &str, disc: DiscFormat) -> Origin {
    Origin { drive: drive.to_string(), disc }
}

fn kept(samples: impl IntoIterator<Item = Sample>) -> Pace {
    let mut pace = Pace::default();
    for sample in samples {
        assert!(pace.add(sample.clone()), "{sample:?}");
    }
    pace
}

#[test]
fn the_file_reads_back_as_written() {
    let pace = kept([
        rip("tok0", DiscFormat::BluRay, 4096, 3_600_000),
        sample(PaceKind::MenuMap, None, 840_000),
    ]);
    let text = concat!(
        r#"{"format":"lazymkv pace v1","samples":["#,
        r#"{"kind":"rip","drive":"tok0","disc":"blu_ray","size":4096,"ms":3600000},"#,
        r#"{"kind":"menu_map","ms":840000}]}"#);
    assert_eq!(serde_json::to_string(&pace).unwrap(), text);
    assert_eq!(Pace::read(text.as_bytes()), Ok(pace));
}

#[test]
fn what_does_not_read_is_an_error() {
    let file = |format: &str, sample: &str| format!(r#"{{"format":"{format}","samples":[{sample}]}}"#);
    let good = file(PACE_FORMAT, r#"{"kind":"remux","size":1,"ms":1}"#);
    assert!(Pace::read(good.as_bytes()).is_ok());
    let bad = [
        String::new(),
        "{".to_string(),
        file("lazymkv pace v2", ""),
        file(PACE_FORMAT, r#"{"kind":"dance","size":1,"ms":1}"#),
        file(PACE_FORMAT, r#"{"kind":"remux","size":0,"ms":1}"#),
        file(PACE_FORMAT, r#"{"kind":"remux","ms":1}"#),
        file(PACE_FORMAT, r#"{"kind":"rip","disc":"blu_ray","size":1,"ms":1}"#),
        file(PACE_FORMAT, r#"{"kind":"rip","drive":"tok0","size":1,"ms":1}"#),
    ];
    for document in &bad {
        assert!(Pace::read(document.as_bytes()).is_err(), "{document}");
    }
}

#[test]
fn ten_of_each_kind_stay_and_rips_are_kept_by_drive_and_disc() {
    let pace = kept(
        (0..11)
            .map(|ms| rip("tok0", DiscFormat::BluRay, 1, ms))
            .chain([rip("tok0", DiscFormat::Uhd, 1, 100), rip("tok1", DiscFormat::BluRay, 1, 101)])
            .chain((200..211).map(|ms| sample(PaceKind::Remux, Some(1), ms))),
    );
    let times = |kind: PaceKind, drive: Option<&str>, disc: Option<DiscFormat>| -> Vec<u64> {
        let of = |s: &&Sample| s.kind == kind && s.drive.as_deref() == drive && s.disc == disc;
        pace.samples.iter().filter(of).map(|s| s.ms).collect()
    };
    assert_eq!(times(PaceKind::Rip, Some("tok0"), Some(DiscFormat::BluRay)), (1..11).collect::<Vec<_>>());
    assert_eq!(times(PaceKind::Rip, Some("tok0"), Some(DiscFormat::Uhd)), [100]);
    assert_eq!(times(PaceKind::Rip, Some("tok1"), Some(DiscFormat::BluRay)), [101]);
    assert_eq!(times(PaceKind::Remux, None, None), (201..211).collect::<Vec<_>>());
    assert_eq!(pace.samples.len(), 22);
}

#[test]
fn a_sample_that_tells_nothing_is_not_kept() {
    let mut pace = Pace::default();
    let whole = rip("tok0", DiscFormat::BluRay, 1, 1);
    for nothing in [
        sample(PaceKind::Remux, None, 1),
        sample(PaceKind::Remux, Some(0), 1),
        Sample { drive: None, ..whole.clone() },
        Sample { disc: None, ..whole },
    ] {
        assert!(!pace.add(nothing.clone()), "{nothing:?}");
    }
    assert_eq!(pace.samples, []);
    assert!(pace.add(sample(PaceKind::MenuMap, None, 1)));
    assert_eq!(pace.samples.len(), 1);
}

#[test]
fn the_middle_is_scaled_and_one_odd_run_does_not_move_it() {
    let remux = |size, ms| sample(PaceKind::Remux, Some(size), ms);
    let mut pace = kept([remux(100, 1000), remux(200, 2000), remux(100, 90_000)]);
    let of_300 = work(PaceKind::Remux, Some(300));
    assert_eq!(pace.middle(&of_300, None), Some(3000));
    assert!(pace.add(remux(100, 2000)));
    assert_eq!(pace.middle(&of_300, None), Some(4500));

    let reading = |size, ms| sample(PaceKind::Reading, Some(size), ms);
    let readings = kept([reading(50, 1000), reading(900, 3000), reading(10, 2000)]);
    assert_eq!(readings.middle(&work(PaceKind::Reading, None), None), Some(2000));

    let longest = kept([remux(1, u64::MAX)]);
    assert_eq!(longest.middle(&work(PaceKind::Remux, Some(2)), None), Some(u64::MAX));
}

#[test]
fn a_rip_in_another_drive_tells_nothing() {
    let pace = kept([
        rip("tok0", DiscFormat::BluRay, 100, 1000),
        sample(PaceKind::Remux, Some(100), 500),
    ]);
    let ripped = work(PaceKind::Rip, Some(100));
    assert_eq!(pace.middle(&ripped, Some(&origin("tok0", DiscFormat::BluRay))), Some(1000));
    assert_eq!(pace.middle(&ripped, Some(&origin("tok1", DiscFormat::BluRay))), None);
    assert_eq!(pace.middle(&ripped, Some(&origin("tok0", DiscFormat::Dvd))), None);
    assert_eq!(pace.middle(&ripped, None), None);
    assert_eq!(pace.middle(&work(PaceKind::Remux, Some(100)), None), Some(500));
}
