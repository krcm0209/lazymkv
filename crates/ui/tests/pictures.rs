//! Pictures of the real page, with the real fonts and graphics, for a person to look at. The other tests draw into
//! GPUI's test window, which has neither. With `LAZYMKV_PICTURES` set to a folder, this test writes them there;
//! without it, it does nothing. A machine may have no graphics for a window. That is no failure: the test says why
//! there are no pictures, and passes. What goes wrong once a window is there is one.
//!
//! GPUI takes over the thread it runs on and may end the whole process, so the test starts its own program again and
//! has that draw.
#![cfg(windows)]

use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    App, AppContext as _, AsyncApp, Bounds, Context, GraphicalEnvironment, IntoElement, ParentElement as _, QuitMode,
    Render, ScrollHandle, Styled as _, Window, WindowBounds, WindowOptions, WindowingRequest, div, point, px, relative,
    rems, rgb, size,
};
use lazymkv_app_model::colors::{Rgb, look};
use lazymkv_app_model::pages::Page;
use lazymkv_app_model::review::samples::states;
use lazymkv_app_model::review::{AnswerLine, Group, Press, ReviewPage};
use lazymkv_app_model::samples::samples;
use lazymkv_app_model::status::Status;
use lazymkv_app_model::words;
use lazymkv_ui::parts::{Around, ButtonKind, button, group};
use lazymkv_ui::{InView, MainPage, Skin, register};

#[path = "support/bmp.rs"]
mod bmp;
#[path = "support/theme.rs"]
mod theme;

/// How long the drawing may take before it is given up. Each picture takes a third of a second and the time to draw it.
const LIMIT: Duration = Duration::from_secs(240);

/// Set in the started program, so that `draws_the_pictures` does something only there.
const DRAWS: &str = "LAZYMKV_DRAWS_PICTURES";

/// The started program's exit code when it was refused a window or graphics. Its last line then says why.
const REFUSED: i32 = 77;

/// What the started program says once it has a window with graphics, before the page is made and drawn for the first
/// time. What goes wrong after it is a failure of the test.
const OPENED: &str = "a window is there";

/// What it says when the fonts are refused, which is the app's fault and not the machine's.
const NO_FONTS: &str = "GPUI does not take the app's fonts";

/// What a picture shows.
#[derive(Clone, Copy)]
enum Shows {
    /// The status page from its top.
    Status,
    /// The status page scrolled to its end.
    End,
    Help,
    /// Two buttons of one kind, the second one under the mouse.
    Buttons,
    /// The status page with the mouse on the button that closes the window.
    CloseButton,
    /// A track of the review page with subtitle lines in other scripts.
    Lines,
    /// The page about a disc in the made-up state with this name, after these keys.
    Review(&'static str, &'static [&'static str]),
    /// The trial's card, which is on the status page.
    #[cfg(feature = "demo")]
    Trial,
}

/// A picture to make.
struct Shot {
    /// Its file's name.
    file: String,
    /// The window's width and height.
    size: (f32, f32),
    /// Windows' text size in percent.
    text_percent: u32,
    /// Whether Windows has a contrast theme.
    contrast: bool,
    shows: Shows,
    /// The made-up state of the status page.
    state: Status,
}

/// The made-up state with this name.
fn sample(name: &str) -> Status {
    let found = samples().into_iter().find(|(other, _)| *other == name);
    found.unwrap_or_else(|| panic!("no state {name}")).1
}

/// The made-up state of the page about a disc with this name.
fn review_sample(name: &str) -> ReviewPage {
    let found = states().into_iter().find(|(other, _)| *other == name);
    found.unwrap_or_else(|| panic!("no state {name}")).1
}

/// The states of the page about a disc that have something the others do not: the movies with thin lines between them
/// and "Look it up", an answer that is missing, a track with its button to play, a path that was copied, a list that is
/// folded out, the end with a file that will be replaced, and the second question.
const REVIEW: [&str; 8] = [
    "which_movie",
    "which_folder_missing",
    "version_with_a_name",
    "which_subtitles",
    "path_copied",
    "which_sound_unfolded",
    "file_replaced",
    "delete",
];

/// Every picture. Those of the states have the state's name in theirs.
fn shots() -> Vec<Shot> {
    let shot = |file: &str, size, text_percent, contrast, shows, state: &Status| Shot {
        file: format!("{file}.bmp"),
        size,
        text_percent,
        contrast,
        shows,
        state: state.clone(),
    };
    let copying = sample("copying");
    let mut shots = vec![
        // The size the window opens with, and one half of a screen that is 1920 by 1080.
        shot("page-1120x900", (1120.0, 900.0), 100, false, Shows::Status, &copying),
        shot("page-960x1040", (960.0, 1040.0), 100, false, Shows::Status, &copying),
        shot("help-1120x900", (1120.0, 900.0), 100, false, Shows::Help, &copying),
        shot("buttons", (640.0, 200.0), 100, false, Shows::Buttons, &copying),
        // The only sight of the letters' color on a contrast theme's highlight: GPUI's test window has none.
        shot("buttons-contrast", (640.0, 200.0), 100, true, Shows::Buttons, &copying),
        // Too low for the whole page, to have the bar alone. Its other two signs are in the color of a window that is
        // not the active one, as in all of these pictures.
        shot("bar", (1120.0, 200.0), 100, false, Shows::CloseButton, &copying),
        shot("bar-contrast", (1120.0, 200.0), 100, true, Shows::CloseButton, &copying),
        shot("bar-text-200", (640.0, 300.0), 200, false, Shows::CloseButton, &copying),
        // Whether Arabic letters are joined, and whether the lines from right to left begin at the right place. In the
        // narrow window the long ones go on in a second line.
        shot("review-group-lines", (960.0, 640.0), 100, false, Shows::Lines, &copying),
        shot("review-group-lines-320", (320.0, 910.0), 100, false, Shows::Lines, &copying),
    ];
    // They show in which fonts Windows sets the letters that the app's own do not have. This state has no buttons, so
    // the keyboard comes to the trial's card at once.
    #[cfg(feature = "demo")]
    {
        let state = sample("set_up_open");
        shots.push(shot("trial-1120x900", (1120.0, 900.0), 100, false, Shows::Trial, &state));
        shots.push(shot("trial-640x700-text-200", (640.0, 700.0), 200, false, Shows::Trial, &state));
    }
    // The design's pictures have this size.
    let size = (1280.0, 910.0);
    for (name, state) in samples() {
        shots.push(shot(&format!("state-{name}"), size, 100, false, Shows::Status, &state));
    }
    for name in ["copying", "waiting", "not_running"] {
        let state = sample(name);
        shots.push(shot(&format!("state-{name}-contrast"), size, 100, true, Shows::Status, &state));
        // Here the page is longer than the window.
        for (shows, part) in [(Shows::Status, "top"), (Shows::End, "end")] {
            shots.push(shot(&format!("state-{name}-320-{part}"), (320.0, 910.0), 100, false, shows, &state));
            shots.push(shot(&format!("state-{name}-text-200-{part}"), size, 200, false, shows, &state));
        }
    }
    let mut review = |name: &'static str, part: &str, keys| {
        let shows = Shows::Review(name, keys);
        shots.push(shot(&format!("review-{name}-{part}"), size, 100, false, shows, &copying));
        shots.push(shot(&format!("review-{name}-320-{part}"), (320.0, 910.0), 100, false, shows, &copying));
    };
    for name in REVIEW {
        // What is seen when it opens: in the narrow window that is the sign, and the list stands above it.
        review(name, "top", &[]);
        review(name, "end", &["end"]);
    }
    // A disc that lazymkv knows no movie for: only the search stands there. After Next that has the focus, which is the
    // first stop after the sign, with the sentence that says what lacks.
    review("which_movie_alone", "top", &[]);
    review("which_movie_alone_missing", "search", &["tab"]);
    // From the sign past "Play" and the two buttons under it to the first answer, so all that belongs to "Play" is seen
    // above that.
    review("path_copied", "play", &["tab", "tab", "tab", "tab"]);
    let list = Shows::Review("which_movie", &["home"]);
    shots.push(shot("review-which_movie-320-list", (320.0, 910.0), 100, false, list, &copying));
    for name in ["which_movie", "path_copied", "which_folder_missing"] {
        let shows = Shows::Review(name, &[]);
        shots.push(shot(&format!("review-{name}-contrast"), size, 100, true, shows, &copying));
        shots.push(shot(&format!("review-{name}-text-200"), size, 200, false, shows, &copying));
    }
    shots
}

#[test]
fn the_real_page_in_pictures() {
    let Some(folder) = bmp::folder() else {
        return;
    };
    let files: Vec<_> = shots().into_iter().map(|shot| shot.file).collect();
    // None from an earlier run may pass for one of this run.
    for file in &files {
        let old = folder.join(file);
        if old.exists() {
            fs::remove_file(&old).expect("an old picture is deleted");
        }
    }
    let log_file = folder.join("pictures.txt");
    let log = File::create(&log_file).expect("the file for what the program says");
    let mut child = Command::new(std::env::current_exe().expect("this program's path"))
        .args(["--exact", "draws_the_pictures", "--ignored", "--nocapture"])
        .env(DRAWS, "1")
        // About the stack that build.rs gives the app.
        .env("RUST_MIN_STACK", "8388608")
        .stdin(Stdio::null())
        .stdout(log.try_clone().expect("the same file again"))
        .stderr(log)
        .spawn()
        .expect("this program starts once more");
    let ended = wait(&mut child);
    let said = String::from_utf8_lossy(&fs::read(&log_file).expect("what the program said")).into_owned();
    if ended.is_some_and(|status| status.success()) {
        for file in &files {
            assert!(folder.join(file).is_file(), "{file} is missing\n{said}");
        }
        return;
    }
    let reason = match ended {
        None => format!("not done after {} seconds", LIMIT.as_secs()),
        Some(status) if status.code() == Some(REFUSED) => {
            said.trim_end().lines().last().unwrap_or("no reason given").to_owned()
        }
        Some(status) => format!("the program ended with {status}"),
    };
    assert!(!said.contains(OPENED) && !said.contains(NO_FONTS), "no pictures: {reason}\n{said}");
    skipped(&reason);
}

/// Written past the test harness, which keeps to itself what a passing test prints.
fn skipped(reason: &str) {
    writeln!(std::io::stderr(), "skipped: {reason}").expect("standard error takes a line");
}

/// The status the program ended with, or none when it was ended here because its time was up.
fn wait(child: &mut Child) -> Option<ExitStatus> {
    let start = Instant::now();
    while start.elapsed() < LIMIT {
        if let Some(status) = child.try_wait().expect("the state of the program") {
            return Some(status);
        }
        thread::sleep(Duration::from_millis(100));
    }
    // An error here means that it ended by itself in this moment.
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// Not a test: what the started program does. It starts GPUI as the app's `main` does.
#[test]
#[ignore = "the_real_page_in_pictures starts it"]
fn draws_the_pictures() {
    if std::env::var_os(DRAWS).is_none() {
        return;
    }
    let folder = bmp::folder().expect("the folder's name comes with the program's environment");
    // The test ends this program when its time is up. This is for when the test itself was ended before that.
    thread::spawn(|| {
        thread::sleep(LIMIT + Duration::from_secs(30));
        std::process::exit(1);
    });
    gpui_kit::application()
        .with_quit_mode(QuitMode::Explicit)
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx| {
            gpui_kit::init(cx);
            register(cx).expect(NO_FONTS);
            let graphics = cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()));
            cx.spawn(async move |cx| {
                let drawn = match graphics.await {
                    Ok(()) => draw_all(&folder, cx).await,
                    Err(error) => Err(error),
                };
                if let Err(error) = drawn {
                    println!("\n{}", format!("{error:#}").replace('\n', " "));
                    std::process::exit(REFUSED);
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
}

async fn draw_all(folder: &Path, cx: &mut AsyncApp) -> gpui_kit::Result<()> {
    for shot in shots() {
        let file = folder.join(&shot.file);
        draw(shot, file, cx).await?;
    }
    Ok(())
}

async fn draw(shot: Shot, file: PathBuf, cx: &mut AsyncApp) -> gpui_kit::Result<()> {
    let Shot { file: name, size: (width, height), text_percent, contrast, shows, state } = shot;
    let look = if contrast { theme::contrast_look() } else { look(None) };
    let skin = Skin::new(look, text_percent);
    // The test moves GPUI's mouse. The machine's own may be anywhere.
    let under_the_mouse = match shows {
        Shows::Buttons => Some(UNDER_THE_MOUSE),
        Shows::CloseButton => Some("close"),
        _ => None,
    };
    let skin = if under_the_mouse.is_some() { skin.with_mouse() } else { skin };
    cx.update(|cx| cx.set_global(skin));
    let bounds = Bounds { origin: point(px(0.0), px(0.0)), size: size(px(width), px(height)) };
    // Shown, since a window that is not shown does not get its size, but without taking the focus.
    let options =
        WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), focus: false, ..Default::default() };
    // GPUI has the window when it calls these, and draws it once before `open_window` is done.
    let page = move |window: &mut Window, cx: &mut App| {
        println!("\n{OPENED}");
        let main = cx.new(|cx| MainPage::new(state, |_| (), |_| (), |_| (), window, cx));
        if let Shows::Review(name, _) = shows {
            main.update(cx, |main, cx| {
                main.show_review(Some(review_sample(name)), cx);
                main.show_page(Page::Review, window, cx);
            });
        }
        main
    };
    let buttons = |_: &mut Window, cx: &mut App| {
        println!("\n{OPENED}");
        cx.new(|_| Buttons)
    };
    let lines = |_: &mut Window, cx: &mut App| {
        println!("\n{OPENED}");
        cx.new(|_| Lines { in_view: InView::new(&ScrollHandle::new()) })
    };
    let window = match shows {
        Shows::Buttons => cx.update(|cx| gpui_kit::open_window(options, cx, buttons)).await?.0,
        Shows::Lines => cx.update(|cx| gpui_kit::open_window(options, cx, lines)).await?.0,
        _ => cx.update(|cx| gpui_kit::open_window(options, cx, page)).await?.0,
    };
    // Windows tells a new window its size and scale in messages, which come in between.
    cx.background_executor().timer(Duration::from_millis(300)).await;
    // By keyboard, so that the picture has the focus ring as well.
    let keys: &[&str] = match shows {
        Shows::Status | Shows::Buttons | Shows::CloseButton | Shows::Lines => &[],
        Shows::End => &["end"],
        Shows::Review(_, keys) => keys,
        Shows::Help => &["tab", "tab", "enter"],
        // To the card's first button, which brings the title above it into view too.
        #[cfg(feature = "demo")]
        Shows::Trial => &["tab", "tab", "tab"],
    };
    for key in keys {
        // Each in an update of its own, as in the app. The kit scrolls to what got the focus right after the update
        // that has the key, and only for the last key in it. So there is nothing to wait for.
        window.update(cx, |_, window, cx| window.press(key, cx))?;
    }
    window.update(cx, |_, window, cx| -> gpui_kit::Result<()> {
        window.render_frame(cx);
        if let Some(id) = under_the_mouse {
            window.hover(id, cx);
        }
        let image = window.render_to_image()?;
        window.remove_window();
        // Windows makes no window larger than the screen, so a picture can be smaller than was asked for.
        println!("{name}: {} by {} pixels", image.width(), image.height());
        let pixels: Vec<[u8; 3]> = image.as_raw().chunks_exact(4).map(|rgba| [rgba[0], rgba[1], rgba[2]]).collect();
        bmp::write(&file, image.width() as usize, &pixels);
        Ok(())
    })?
}

/// The id of the button that the mouse is on.
const UNDER_THE_MOUSE: &str = "under-the-mouse";

/// Two buttons beside each other.
struct Buttons;

impl Render for Buttons {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let skin = Skin::now(window, cx);
        window.set_rem_size(px(16.0 * skin.factor()));
        let Rgb(red, green, blue) = skin.look.palette.black;
        let second = |id, label| button(id, ButtonKind::Second, label, &skin, |_, _| ());
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap(rems(2.0))
            .font_family("Barlow")
            .bg(rgb(u32::from_be_bytes([0, red, green, blue])))
            .child(second("at-rest", words::PAGE_STATUS))
            .child(second(UNDER_THE_MOUSE, words::PAGE_HELP))
    }
}

/// Lines from right to left, one that has a name from left to right in it, and one in a script with neither spaces nor
/// letters that the app's own fonts have.
const LINES: [&str; 5] = [
    "إلى أين أنت ذاهب بهذه الغلاية؟",
    "لم تعد أبدا إلى البيت القديم بعد ذلك اليوم، ولم يسألها أحد عن السبب.",
    "קראתי את Seven Quiet Kettles פעמיים.",
    "そのやかんを持って、こんな夜中にどこへ行くの？",
    "Put the kettle on.",
];

/// A track of the review page alone.
struct Lines {
    in_view: InView,
}

impl Render for Lines {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let skin = Skin::now(window, cx);
        window.set_rem_size(px(16.0 * skin.factor()));
        let answer = |word: &str, head: &str, guess: bool| AnswerLine {
            word: word.to_owned(),
            head: head.to_owned(),
            more: None,
            guess,
            chosen: guess,
            look_up: None,
            look_up_reads: None,
        };
        let track = Group {
            field: "track".to_owned(),
            head: Some("Third track".to_owned()),
            name: "Subtitle track 3".to_owned(),
            about: vec!["1,410 lines".to_owned()],
            room: None,
            lines: LINES.map(str::to_owned).to_vec(),
            play: None,
            answers: vec![
                answer("usual", "Keep it as the usual subtitles.", true),
                answer("out", "Leave it out.", false),
            ],
            text: None,
            problem: None,
        };
        // Nothing gets the focus here, so nothing has to keep it.
        let focus = |_: &str, _: &Press| cx.focus_handle();
        let around = Around { in_view: &self.in_view, skin: &skin, focus: &focus };
        let Rgb(red, green, blue) = skin.look.palette.black;
        div()
            .size_full()
            .p(rems(1.0))
            .font_family("Barlow")
            .text_size(rems(18.0 / 16.0))
            .line_height(relative(1.45))
            .bg(rgb(u32::from_be_bytes([0, red, green, blue])))
            .child(group(&track, None, &around, |_, _, _| ()))
    }
}
