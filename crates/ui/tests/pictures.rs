//! Pictures of the real page, with the real fonts and graphics, for a person to look at. The other tests draw into
//! GPUI's test window, which has neither. With `LAZYMKV_PICTURES` set to a folder, this test writes them there;
//! without it, it does nothing. A machine may have no graphics for a window, as a hosted runner can. That is no
//! failure: the test says why there are no pictures, and passes.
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
    AppContext as _, AsyncApp, Bounds, Context, GraphicalEnvironment, IntoElement, ParentElement as _, QuitMode, Render,
    Styled as _, Window, WindowBounds, WindowOptions, WindowingRequest, div, point, px, rems, rgb, size,
};
use lazymkv_app_model::colors::{Rgb, look};
use lazymkv_app_model::words;
use lazymkv_ui::parts::sign;
use lazymkv_ui::{MainPage, Skin, register};

#[path = "support/bmp.rs"]
mod bmp;
#[path = "support/theme.rs"]
mod theme;

/// How long the drawing may take before it is given up.
const LIMIT: Duration = Duration::from_secs(60);

/// Set in the started program, so that `draws_the_pictures` does something only there.
const DRAWS: &str = "LAZYMKV_DRAWS_PICTURES";

/// The started program's exit code when it was refused a window or graphics. Its last line then says why.
const REFUSED: i32 = 77;

/// What the started program says once a window is open: what goes wrong after it is the page's fault.
const OPENED: &str = "a window is open";

/// What it says when the fonts are refused, which is the app's fault and not the machine's.
const NO_FONTS: &str = "GPUI does not take the app's fonts";

/// What a picture shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shows {
    Status,
    Help,
    UnlitSign,
}

/// A picture to make: its file's name, the window's size, Windows' text size, a contrast theme or not, and what it
/// shows.
struct Shot(&'static str, (f32, f32), u32, bool, Shows);

const SHOTS: [Shot; 5] = [
    Shot("page-1120x760.bmp", (1120.0, 760.0), 100, false, Shows::Status),
    Shot("page-640x700-text-200.bmp", (640.0, 700.0), 200, false, Shows::Status),
    Shot("page-1120x760-contrast.bmp", (1120.0, 760.0), 100, true, Shows::Status),
    Shot("help-1120x760.bmp", (1120.0, 760.0), 100, false, Shows::Help),
    Shot("unlit-sign.bmp", (1120.0, 320.0), 100, false, Shows::UnlitSign),
];

#[test]
fn the_real_page_in_pictures() {
    let Some(folder) = bmp::folder() else {
        return;
    };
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
    let Some(status) = ended else {
        return skipped(&format!("not done after {} seconds", LIMIT.as_secs()));
    };
    if status.success() {
        for Shot(name, ..) in &SHOTS {
            assert!(folder.join(name).is_file(), "{name} is missing\n{said}");
        }
    } else if status.code() == Some(REFUSED) {
        skipped(said.trim_end().lines().last().unwrap_or("no reason given"));
    } else {
        let our_fault = said.contains(OPENED) || said.contains(NO_FONTS);
        assert!(!our_fault, "the program ended with {status}\n{said}");
        skipped(&format!("GPUI did not start, {status}"));
    }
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
    for shot in &SHOTS {
        draw(shot, folder.join(shot.0), cx).await?;
    }
    Ok(())
}

async fn draw(shot: &Shot, file: PathBuf, cx: &mut AsyncApp) -> gpui_kit::Result<()> {
    let &Shot(name, (width, height), text_percent, contrast, shows) = shot;
    let look = if contrast { theme::contrast_look() } else { look(None) };
    cx.update(|cx| cx.set_global(Skin::new(look, text_percent)));
    let bounds = Bounds { origin: point(px(0.0), px(0.0)), size: size(px(width), px(height)) };
    // Shown, since a window that is not shown does not get its size, but without taking the focus.
    let options =
        WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), focus: false, ..Default::default() };
    let window = if shows == Shows::UnlitSign {
        cx.update(|cx| gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| UnlitSign))).await?.0
    } else {
        let page = |window: &mut Window, cx: &mut gpui_kit::App| cx.new(|cx| MainPage::new(window, cx));
        cx.update(|cx| gpui_kit::open_window(options, cx, page)).await?.0
    };
    println!("\n{OPENED}");
    // Windows tells a new window its size and scale in messages, which come in between.
    cx.background_executor().timer(Duration::from_millis(300)).await;
    window.update(cx, |_, window, cx| -> gpui_kit::Result<()> {
        if shows == Shows::Help {
            // By keyboard, so that the picture has the focus ring as well.
            for key in ["tab", "tab", "enter"] {
                window.press(key, cx);
            }
        }
        window.render_frame(cx);
        let image = window.render_to_image()?;
        window.remove_window();
        // Windows makes no window larger than the screen, so a picture can be smaller than was asked for.
        println!("{name}: {} by {} pixels", image.width(), image.height());
        let pixels: Vec<[u8; 3]> = image.as_raw().chunks_exact(4).map(|rgba| [rgba[0], rgba[1], rgba[2]]).collect();
        bmp::write(&file, image.width() as usize, &pixels);
        Ok(())
    })?
}

/// The sign with its lights off. The page's own sign is lit for now.
struct UnlitSign;

impl Render for UnlitSign {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let skin = *cx.global::<Skin>();
        window.set_rem_size(px(16.0 * skin.factor()));
        let Rgb(red, green, blue) = skin.look.palette.black;
        div()
            .size_full()
            .p(rems(1.5))
            .bg(rgb(u32::from_be_bytes([0, red, green, blue])))
            .child(sign(words::SIGN_SMALL, words::SIGN_TITLE, false, &skin))
    }
}
