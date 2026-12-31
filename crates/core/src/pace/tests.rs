use super::*;
use crate::job::{FailureClass, Held};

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
        Sample { kind: PaceKind::RipExtra, ..rip("tok0", DiscFormat::BluRay, 512, 70_000) },
        sample(PaceKind::ExtractExtra, Some(512), 9_000),
    ]);
    let text = concat!(
        r#"{"format":"lazymkv pace v1","samples":["#,
        r#"{"kind":"rip","drive":"tok0","disc":"blu_ray","size":4096,"ms":3600000},"#,
        r#"{"kind":"menu_map","ms":840000},"#,
        r#"{"kind":"rip_extra","drive":"tok0","disc":"blu_ray","size":512,"ms":70000},"#,
        r#"{"kind":"extract_extra","size":512,"ms":9000}]}"#);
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
        file(PACE_FORMAT, r#"{"kind":"rip_extra","size":1,"ms":1}"#),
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

/// A pace in which a rip and a remux take one second for each byte, so a size is a time in seconds.
fn a_byte_a_second() -> Pace {
    kept([rip("tok0", DiscFormat::BluRay, 1, 1000), sample(PaceKind::Remux, Some(1), 1000)])
}

fn runs(kind: PaceKind, size: Option<u64>, fraction: Option<f64>, from: f64, seconds: u64) -> Running {
    Running { work: work(kind, size), fraction, from, elapsed_ms: seconds * 1000 }
}

/// A job whose disc is still in, with a rip of each size of `rips` to come.
fn on_disc(id: &str, running: Option<Running>, rips: &[u64], library: Option<Vec<Work>>) -> JobLine {
    let disc = rips.iter().map(|size| work(PaceKind::Rip, Some(*size))).collect();
    JobLine {
        id: id.to_string(),
        origin: Some(origin("tok0", DiscFormat::BluRay)),
        stage: Stage::Disc,
        running,
        to_come: Some(ToCome { disc: Some(disc), library }),
        opening_ms: 0,
    }
}

/// A job of the file phase, with a remux of each size of `remuxes` to come.
fn in_file(id: &str, running: Option<Running>, remuxes: &[u64]) -> JobLine {
    let library = remuxes.iter().map(|size| work(PaceKind::Remux, Some(*size))).collect();
    JobLine {
        id: id.to_string(),
        origin: None,
        stage: Stage::File,
        running,
        to_come: Some(ToCome { disc: None, library: Some(library) }),
        opening_ms: 0,
    }
}

fn remuxed(size: u64) -> Option<Vec<Work>> {
    Some(vec![work(PaceKind::Remux, Some(size))])
}

fn places(count: usize, holders: &[&str], queue: &[&str]) -> Places {
    let ids = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    Places { count, holders: ids(holders), queue: ids(queue) }
}

fn times(disc: Option<When>, library: Option<When>) -> Expected {
    Expected::Times { disc, library }
}

/// What is expected of the one job that runs `running` in the only place and has nothing else to come.
fn alone(pace: &Pace, running: Running) -> Expected {
    estimate(0, pace, &[in_file("a", Some(running), &[])], &places(1, &["a"], &[]))["a"]
}

#[test]
fn a_running_piece_uses_its_own_speed_after_a_twentieth() {
    let none = Pace::default();
    let an_hour = kept([sample(PaceKind::Remux, Some(1), 3_600_000)]);
    for (pace, fraction, from, seconds, library) in [
        (&none, 0.5, 0.0, 600, When::At(600)),
        (&an_hour, 0.5, 0.0, 600, When::At(600)),
        (&an_hour, 0.049, 0.0, 600, When::At(3423)),
        (&none, 0.049, 0.0, 600, When::NotYet),
        (&none, 0.05, 0.0, 100, When::At(1900)),
        (&none, 0.5, 0.3, 600, When::At(1500)),
        (&an_hour, 0.5, 0.48, 600, When::At(1800)),
        (&an_hour, 0.5, 0.0, 0, When::At(1800)),
        // A twentieth that floats write as a little less than 0.05.
        (&none, 0.5, 0.45, 100, When::At(1000)),
        (&none, 0.15, 0.1, 100, When::At(1700)),
        (&none, 1.0, 0.0, 600, When::At(0)),
    ] {
        let running = runs(PaceKind::Remux, Some(1), Some(fraction), from, seconds);
        assert_eq!(alone(pace, running), times(None, Some(library)), "{fraction} from {from} after {seconds} s");
    }
}

#[test]
fn a_piece_without_a_fraction_counts_down_and_stops_at_nothing() {
    let pace = kept([sample(PaceKind::MenuMap, None, 840_000)]);
    for (seconds, left) in [(300, 540), (900, 0)] {
        let running = runs(PaceKind::MenuMap, None, None, 0.0, seconds);
        assert_eq!(alone(&pace, running), times(None, Some(When::At(left))), "after {seconds} s");
    }
}

#[test]
fn the_first_film_never_shows_a_guess() {
    let first = |fraction: Option<f64>| {
        let running = runs(PaceKind::Rip, Some(100), fraction, 0.0, 600);
        estimate(0, &Pace::default(), &[on_disc("a", Some(running), &[], remuxed(100))], &places(1, &[], &[]))["a"]
    };
    assert_eq!(first(None), times(Some(When::NotYet), Some(When::NotYet)));
    assert_eq!(first(Some(0.5)), times(Some(When::At(600)), Some(When::NotYet)));
}

#[test]
fn the_running_rip_says_nothing_of_the_rips_after_it() {
    let disc = |pace: &Pace, running: Running, rips: &[u64]| {
        estimate(0, pace, &[on_disc("a", Some(running), rips, None)], &places(1, &[], &[]))["a"]
    };
    let first = runs(PaceKind::Rip, Some(100), Some(0.5), 0.0, 600);
    assert_eq!(disc(&Pace::default(), first, &[100, 200]), times(Some(When::NotYet), None));
    let one = kept([rip("tok0", DiscFormat::BluRay, 100, 1_200_000)]);
    let second = runs(PaceKind::Rip, Some(100), None, 0.0, 0);
    assert_eq!(disc(&one, second, &[200]), times(Some(When::At(3600)), None));
}

/// KP6-E26: MakeMKV opens the disc again for each extra. Here a movie rips 100 bytes in 100 s, an extra needs 200 s for
/// as much, and the disc opens in 30 s.
#[test]
fn each_extra_counts_the_opening_of_the_disc_and_its_own_speed() {
    use PaceKind::{Rip, RipExtra};
    let blu_ray = |kind: PaceKind, ms: u64| Sample { kind, ..rip("tok0", DiscFormat::BluRay, 100, ms) };
    let disc = |pace: &Pace, running: Option<Running>, pieces: &[(PaceKind, u64)]| {
        let rips = pieces.iter().map(|(kind, size)| work(*kind, Some(*size))).collect();
        let to_come = Some(ToCome { disc: Some(rips), library: None });
        let job = JobLine { to_come, opening_ms: 30_000, ..on_disc("a", running, &[], None) };
        match estimate(0, pace, &[job], &places(1, &[], &[]))["a"] {
            Expected::Times { disc: Some(when), .. } => when,
            other => panic!("{other:?}"),
        }
    };
    let film_and_two = [(Rip, 100), (RipExtra, 10), (RipExtra, 20)];
    let known = kept([blu_ray(Rip, 100_000), blu_ray(RipExtra, 200_000)]);
    assert_eq!(disc(&known, None, &film_and_two), When::At(100 + (30 + 20) + (30 + 40)));
    // Before the first extra was ripped in this drive, the movies' speed stands in for its own.
    let films_only = kept([blu_ray(Rip, 100_000)]);
    assert_eq!(disc(&films_only, None, &film_and_two), When::At(100 + (30 + 10) + (30 + 20)));
    assert_eq!(disc(&Pace::default(), None, &[(RipExtra, 10)]), When::NotYet);
    // The extras' speed says nothing of a movie.
    assert_eq!(disc(&kept([blu_ray(RipExtra, 200_000)]), None, &[(Rip, 100)]), When::NotYet);

    // One that runs counts its opening down too.
    let runs_for = |seconds: u64| Some(runs(RipExtra, Some(10), None, 0.0, seconds));
    assert_eq!(disc(&known, runs_for(10), &[(RipExtra, 20)]), When::At(40 + 70));
    // At its own speed it is past the opening: 100 s for a half.
    let half = Some(runs(RipExtra, Some(10), Some(0.5), 0.0, 100));
    assert_eq!(disc(&known, half, &[]), When::At(100));
}

/// Of a disc that was copied whole the copy is opened again for each extra.
#[test]
fn each_extra_counts_the_opening_of_the_copy() {
    use PaceKind::{Extract, ExtractExtra};
    let library = |pace: &Pace| {
        let pieces = [(Extract, 100), (ExtractExtra, 10), (ExtractExtra, 20)];
        let pieces = pieces.map(|(kind, size)| work(kind, Some(size))).to_vec();
        let to_come = Some(ToCome { disc: None, library: Some(pieces) });
        let job = JobLine { to_come, opening_ms: 5_000, ..in_file("a", None, &[]) };
        estimate(0, pace, &[job], &places(1, &["a"], &[]))["a"]
    };
    let extracts = |kind: PaceKind, ms: u64| sample(kind, Some(100), ms);
    let known = kept([extracts(Extract, 100_000), extracts(ExtractExtra, 300_000)]);
    assert_eq!(library(&known), times(None, Some(When::At(100 + (5 + 30) + (5 + 60)))));
    let films_only = kept([extracts(Extract, 100_000)]);
    assert_eq!(library(&films_only), times(None, Some(When::At(100 + (5 + 10) + (5 + 20)))));
}

#[test]
fn sums_saturate() {
    let longest = kept([sample(PaceKind::Remux, Some(1), u64::MAX)]);
    let two = estimate(0, &longest, &[in_file("a", None, &[1, 1])], &places(1, &["a"], &[]));
    assert_eq!(two["a"], times(None, Some(When::At(u64::MAX / 1000))));

    let jobs = [in_file("a", None, &[1000]), in_file("b", None, &[500])];
    let with = |count: usize| estimate(0, &a_byte_a_second(), &jobs, &places(count, &["a"], &["b"]));
    assert_eq!(with(0), with(1));
    assert_eq!(with(0)["b"], times(None, Some(When::At(1500))));
}

/// The work of a job with a film and a title that is not wanted, both `out` or both not.
fn two_titles(mode: Mode, out: bool, menu: bool) -> JobWork {
    use PaceKind::{Checksums, Levels, Reading, Subtitles};
    let title = |key: &str, size: u64, wanted: bool, passes: Vec<PaceKind>| TitleWork {
        key: key.to_string(),
        size: Some(size),
        out,
        wanted,
        extra: false,
        passes,
    };
    let film = title("film", 900, true, vec![Subtitles, Reading, Levels]);
    let extra = title("extra", 100, false, vec![Checksums]);
    JobWork { mode, disc_bytes: Some(5000), titles: vec![film, extra], menu }
}

/// A movie with its subtitle tracks, then an extra that is kept and one that is not.
fn movie_and_extras(out: bool) -> Vec<TitleWork> {
    let title = |key: &str, size: u64, wanted: bool, extra: bool, passes: Vec<PaceKind>| TitleWork {
        key: key.to_string(),
        size: Some(size),
        out,
        wanted,
        extra,
        passes,
    };
    vec![
        title("movie", 900, true, false, vec![PaceKind::Subtitles]),
        title("kept", 100, true, true, Vec::new()),
        title("dropped", 50, false, true, Vec::new()),
    ]
}

#[test]
fn the_final_files_of_the_extras_are_to_come_while_the_movie_is_filed() {
    let library = |titles: Vec<TitleWork>| {
        let work = JobWork { mode: Mode::Direct, disc_bytes: None, titles, menu: true };
        to_come(&State::Verified, &work).unwrap().library
    };
    let kept = Work { kind: PaceKind::Remux, title: Some("kept".to_string()), size: Some(100) };
    assert_eq!(library(movie_and_extras(true)), Some(vec![kept]));
    assert_eq!(library(movie_and_extras(true)[..1].to_vec()), Some(Vec::new()));
}

#[test]
fn an_extra_has_a_rip_and_a_final_file_and_no_pass() {
    use PaceKind::{Extract, ExtractExtra, MenuMap, Remux, Rip, RipExtra, Subtitles};
    let movie = |kind: PaceKind| Work { kind, title: Some("movie".to_string()), size: Some(900) };
    let kept = |kind: PaceKind| Work { kind, title: Some("kept".to_string()), size: Some(100) };
    let mut titles = movie_and_extras(false);
    titles.pop();
    let work = JobWork { mode: Mode::Direct, disc_bytes: None, titles, menu: true };
    let file = vec![movie(Subtitles), work_of_the_disc(MenuMap), movie(Remux), kept(Remux)];
    let ripping = ToCome { disc: Some(vec![movie(Rip), kept(RipExtra)]), library: Some(file.clone()) };
    assert_eq!(to_come(&State::Ripping, &work), Some(ripping));
    let extracted = [movie(Extract), kept(ExtractExtra)].into_iter().chain(file).collect();
    let extracting = ToCome { disc: None, library: Some(extracted) };
    assert_eq!(to_come(&State::Extracting, &JobWork { mode: Mode::Copy, ..work }), Some(extracting));
}

/// Work on the whole disc, which has no size of its own.
fn work_of_the_disc(kind: PaceKind) -> Work {
    work(kind, None)
}

#[test]
fn what_is_to_come_in_every_state() {
    use PaceKind::{Checksums, Copy, Extract, Levels, MenuMap, Reading, Remux, Rip, Subtitles};
    let film = |kind: PaceKind| Work { kind, title: Some("film".to_string()), size: Some(900) };
    let extra = |kind: PaceKind| Work { kind, title: Some("extra".to_string()), size: Some(100) };
    let reading = Work { size: None, ..film(Reading) };
    for mode in Mode::ALL {
        let mut file = vec![film(Subtitles), reading.clone(), film(Levels)];
        if mode == Mode::Direct {
            file.push(extra(Checksums));
        }
        file.extend([work(MenuMap, None), film(Remux)]);
        let extracted: Vec<Work> = [film(Extract)].into_iter().chain(file.clone()).collect();
        let rips = vec![film(Rip), extra(Rip)];
        let copy = vec![work(Copy, Some(5000))];
        let remux = vec![film(Remux)];
        for (state, at, disc, library) in [
            (State::Planned { mode: Mode::Direct }, Stage::Disc, Some(&rips), Some(&file)),
            (State::Ripping, Stage::Disc, Some(&rips), Some(&file)),
            (State::RipVerified { after_copy: false }, Stage::Disc, Some(&rips), Some(&file)),
            (State::Planned { mode: Mode::Copy }, Stage::Disc, Some(&copy), None),
            (State::Copying, Stage::Disc, Some(&copy), None),
            (State::RipVerified { after_copy: true }, Stage::Disc, None, None),
            (State::Ejected { after_copy: true }, Stage::Disc, None, None),
            (State::Ejected { after_copy: false }, Stage::File, None, Some(&file)),
            (State::Inspecting, Stage::File, None, Some(&file)),
            (State::Extracting, Stage::File, None, Some(&extracted)),
            (State::Decided { approved: None }, Stage::File, None, Some(&remux)),
            (State::Decided { approved: Some(Vec::new()) }, Stage::File, None, Some(&remux)),
            (State::Remuxing, Stage::File, None, Some(&remux)),
            (State::Verified, Stage::File, None, Some(&Vec::new())),
        ] {
            assert_eq!(stage(&state), Some(at), "{state:?}");
            let expected = ToCome { disc: disc.cloned(), library: library.cloned() };
            assert_eq!(to_come(&state, &two_titles(mode, false, true)), Some(expected), "{mode:?} {state:?}");
        }

        // Titles that are out are neither ripped nor extracted, and without a menu there is no map to come.
        file.retain(|piece| piece.kind != MenuMap);
        let done = two_titles(mode, true, false);
        let ripped = ToCome { disc: Some(Vec::new()), library: Some(file.clone()) };
        assert_eq!(to_come(&State::Ripping, &done), Some(ripped), "{mode:?}");
        let extracted = ToCome { disc: None, library: Some(file) };
        assert_eq!(to_come(&State::Extracting, &done), Some(extracted), "{mode:?}");

        // Of two titles only the one that is not out is still ripped; the passes run over both.
        let mut one = two_titles(mode, false, true);
        one.titles[0].out = true;
        let rest = to_come(&State::Ripping, &one).unwrap();
        assert_eq!(rest.disc, Some(vec![extra(Rip)]), "{mode:?}");
        assert_eq!(rest.library, to_come(&State::Inspecting, &one).unwrap().library, "{mode:?}");

        let back = || Box::new(State::Inspecting);
        for (state, at) in [
            (State::Detected, Some(Stage::Planning)),
            (State::Fingerprinted, Some(Stage::Planning)),
            (State::Scanned, Some(Stage::Planning)),
            (State::NeedsReview { held: Held::AfterCopy }, Some(Stage::Waits(Wait::Answers))),
            (State::NeedsReview { held: Held::DispositionGate }, Some(Stage::Waits(Wait::Answers))),
            (State::AwaitingShare { return_to: back() }, Some(Stage::Waits(Wait::Share))),
            (State::AwaitingSpace { return_to: back() }, Some(Stage::Waits(Wait::Space))),
            (State::AwaitingMakeMkv { return_to: back() }, Some(Stage::Waits(Wait::Makemkv))),
            (State::AwaitingNetwork { return_to: back() }, Some(Stage::Waits(Wait::Network))),
            (State::AwaitingLookup { return_to: back() }, Some(Stage::Waits(Wait::Lookup))),
            (State::AwaitingTool { return_to: back() }, Some(Stage::Waits(Wait::Tool))),
            (State::Filed, None),
            (State::Failed { class: FailureClass::Unknown, from: back() }, None),
            (State::Discarded, None),
        ] {
            assert_eq!(stage(&state), at, "{state:?}");
            assert_eq!(to_come(&state, &two_titles(mode, false, true)), None, "{mode:?} {state:?}");
        }
    }
}

/// A has 1000 s left, B needs 500 s, and C's disc is out in 200 s and needs 300 s more.
fn three_jobs() -> [JobLine; 3] {
    [in_file("a", None, &[1000]), in_file("b", None, &[500]), on_disc("c", None, &[200], remuxed(300))]
}

#[test]
fn one_place_first_come_first_served() {
    let all = estimate(0, &a_byte_a_second(), &three_jobs(), &places(1, &["a"], &["b"]));
    assert_eq!(all.len(), 3);
    assert_eq!(all["a"], times(None, Some(When::At(1000))));
    assert_eq!(all["b"], times(None, Some(When::At(1500))));
    assert_eq!(all["c"], times(Some(When::At(200)), Some(When::At(1800))));
}

#[test]
fn two_places_and_more_holders_than_places() {
    let all = estimate(0, &a_byte_a_second(), &three_jobs(), &places(2, &["a"], &["b"]));
    assert_eq!(all["a"], times(None, Some(When::At(1000))));
    assert_eq!(all["b"], times(None, Some(When::At(500))));
    assert_eq!(all["c"], times(Some(When::At(200)), Some(When::At(800))));

    let jobs = [in_file("a", None, &[1000]), in_file("b", None, &[400]), in_file("c", None, &[100])];
    let all = estimate(0, &a_byte_a_second(), &jobs, &places(1, &["a", "b"], &["c"]));
    assert_eq!(all["c"], times(None, Some(When::At(1100))));
}

#[test]
fn a_waiting_job_in_a_place_leaves_those_behind_without_a_time() {
    let [a, b, c] = three_jobs();
    let waits = JobLine { stage: Stage::Waits(Wait::Share), to_come: None, ..a.clone() };
    let jobs = [waits, b.clone(), c.clone()];
    let all = estimate(0, &a_byte_a_second(), &jobs, &places(1, &["a"], &["b"]));
    assert_eq!(all["a"], Expected::Waits(Wait::Share));
    assert_eq!(all["b"], times(None, Some(When::Behind)));
    assert_eq!(all["c"], times(Some(When::At(200)), Some(When::Behind)));

    let all = estimate(0, &a_byte_a_second(), &jobs, &places(2, &["a"], &["b"]));
    assert_eq!(all["b"], times(None, Some(When::At(500))));
    assert_eq!(all["c"], times(Some(When::At(200)), Some(When::At(800))));

    let unknown = JobLine { running: Some(runs(PaceKind::Levels, Some(1), None, 0.0, 10)), ..a };
    let all = estimate(0, &a_byte_a_second(), &[unknown, b, c], &places(1, &["a"], &["b"]));
    assert_eq!(all["a"], times(None, Some(When::NotYet)));
    assert_eq!(all["b"], times(None, Some(When::NotYet)));
    assert_eq!(all["c"], times(Some(When::At(200)), Some(When::NotYet)));
}

#[test]
fn a_copy_job_has_its_disc_time_and_moves_nobody() {
    let [a, b, c] = three_jobs();
    let line = places(1, &["a"], &["b"]);
    let without = estimate(0, &a_byte_a_second(), &[a.clone(), b.clone(), c.clone()], &line);
    let copy = on_disc("copy", None, &[100], None);
    let mut with = estimate(0, &a_byte_a_second(), &[a, b, copy, c], &line);
    assert_eq!(with.remove("copy"), Some(times(Some(When::At(100)), None)));
    assert_eq!(with["b"], times(None, Some(When::At(1500))));
    assert_eq!(with, without);
}

#[test]
fn what_cannot_be_placed_has_no_estimate() {
    let bare = |id: &str, stage: Stage| JobLine { stage, to_come: None, ..in_file(id, None, &[]) };
    let jobs = [
        bare("plans", Stage::Planning),
        bare("rips", Stage::Disc),
        bare("holds", Stage::File),
        bare("queued", Stage::File),
        in_file("lost", None, &[10]),
    ];
    let all = estimate(0, &a_byte_a_second(), &jobs, &places(1, &["holds"], &["queued"]));
    let not_yet = Some(When::NotYet);
    assert_eq!(all["plans"], times(not_yet, not_yet));
    assert_eq!(all["rips"], times(not_yet, not_yet));
    for id in ["holds", "queued", "lost"] {
        assert_eq!(all[id], times(None, not_yet), "{id}");
    }

    // Also behind a job that waits: nothing is known of this one, so it is not only the job ahead.
    let ahead = bare("holds", Stage::Waits(Wait::Space));
    let jobs = [ahead, bare("queued", Stage::File), bare("rips", Stage::Disc)];
    let all = estimate(0, &a_byte_a_second(), &jobs, &places(1, &["holds"], &["queued"]));
    assert_eq!(all["queued"], times(None, not_yet));
    assert_eq!(all["rips"], times(not_yet, not_yet));
}

/// A job whose disc is out already is ready for the file phase now, though its stage still says `Disc`.
#[test]
fn a_disc_that_is_out_ends_now() {
    let out = on_disc("out", None, &[], remuxed(300));
    let out = JobLine { to_come: Some(ToCome { disc: None, library: remuxed(300) }), ..out };
    let all = estimate(5_000, &a_byte_a_second(), &[out], &places(1, &[], &[]));
    assert_eq!(all["out"], times(None, Some(When::At(305))));
}

#[test]
fn the_estimate_counts_from_now_and_rounds_down_to_the_second() {
    let all = estimate(5_999, &a_byte_a_second(), &three_jobs(), &places(1, &["a"], &["b"]));
    assert_eq!(all["a"], times(None, Some(When::At(1005))));
    assert_eq!(all["c"], times(Some(When::At(205)), Some(When::At(1805))));
}

#[test]
fn moved_from_five_minutes_on() {
    let at = |unix: u64| Some(When::At(unix));
    for (unix, far) in [(1000, false), (1299, false), (701, false), (1300, true), (700, true)] {
        assert_eq!(moved(&times(at(1000), None), &times(at(unix), None)), far, "the disc to {unix}");
        assert_eq!(moved(&times(None, at(1000)), &times(None, at(unix))), far, "the library to {unix}");
    }
    let whens = [None, at(1000), Some(When::NotYet), Some(When::Behind)];
    let mut each: Vec<Expected> = whens.iter().flat_map(|disc| whens.map(|library| times(*disc, library))).collect();
    each.extend([Expected::Waits(Wait::Share), Expected::Waits(Wait::Disc), Expected::Waits(Wait::OwnDisc)]);
    for sent in &each {
        for now in &each {
            assert_eq!(moved(sent, now), sent != now, "{sent:?} to {now:?}");
        }
    }
}

#[test]
fn the_sentences() {
    assert_eq!([149, 150, 449].map(five_minutes), [0, 300, 300]);

    let local = |unix: u64| {
        let (day, hour, minute) = (23 + unix / 86_400, unix / 3600 % 24, unix / 60 % 60);
        format!("2026-10-{day:02} {hour:02}:{minute:02}")
    };
    // 21:42:29 and 22:47:30, which are 21:40 and 22:50 to the nearest five minutes.
    let (disc, library) = (Some(When::At(78_149)), Some(When::At(82_050)));
    let (not_yet, behind) = (Some(When::NotYet), Some(When::Behind));
    for (expected, text) in [
        (
            times(disc, library),
            "Disc out at about 21:40. In the library at about 22:50, if nothing has to be asked.",
        ),
        (times(disc, not_yet), "Disc out at about 21:40. No estimate yet for the library."),
        (
            times(disc, behind),
            "Disc out at about 21:40. No time yet for the library: a job ahead of this one waits.",
        ),
        (times(disc, None), "Disc out at about 21:40. Then lazymkv needs your answers."),
        (times(None, library), "In the library at about 22:50, if nothing has to be asked."),
        (times(None, behind), "No time yet: a job ahead of this one waits."),
        (times(None, None), "lazymkv needs your answers next."),
        (times(None, not_yet), "No estimate yet."),
        (times(not_yet, not_yet), "No estimate yet."),
        (times(not_yet, behind), "No estimate yet."),
        (times(not_yet, None), "No estimate yet."),
        (Expected::Waits(Wait::Share), "No time while it waits for a share that does not answer."),
        (Expected::Waits(Wait::Space), "No time while it waits for free space."),
        (Expected::Waits(Wait::Makemkv), "No time while it waits for MakeMKV: its licence or its version."),
        (Expected::Waits(Wait::Network), "No time while it waits for the internet: the disc needs a key."),
        (Expected::Waits(Wait::Lookup), "No time while it waits for an answer about its title."),
        (Expected::Waits(Wait::Tool), "No time while it waits for a program that is missing or still busy."),
        (Expected::Waits(Wait::Answers), "No time while it waits for your answers."),
        (Expected::Waits(Wait::Disc), "No time while it waits for the disc in the drive."),
        (Expected::Waits(Wait::OwnDisc), "No time while it waits for its disc: put it in again."),
    ] {
        assert_eq!(sentence(&expected, 70_000, &local), text, "{expected:?}");
    }

    let tomorrow = times(Some(When::At(78_000 + 86_399)), Some(When::At(78_000 + 86_400)));
    assert_eq!(
        sentence(&tomorrow, 78_000, &local),
        "Disc out at about 21:40. In the library at about 21:40 on 2026-10-24, if nothing has to be asked."
    );
}
