//! lazymkv, the desktop app (its design, part 6). So far it opens one window and ends when that is closed.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use std::cell::Cell;
    use std::process::ExitCode;
    use std::rc::Rc;

    use gpui_kit::{GraphicalEnvironment, QuitMode, WindowingRequest};

    lazymkv_platform::win::prepare_process();
    let code = Rc::new(Cell::new(ExitCode::SUCCESS));
    let ends_with = code.clone();
    gpui_kit::application()
        .with_quit_mode(QuitMode::Explicit)
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx| {
            gpui_kit::init(cx);
            if lazymkv_ui::register(cx).is_err() {
                ends_with.set(ExitCode::FAILURE);
                cx.quit();
                return;
            }
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            // Asked for only now: GPUI ends a program that starts with graphics and does not get them, and here a
            // refusal is an error that can be handled (Ruling SH-R8).
            let graphics = cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()));
            cx.spawn(async move |cx| {
                let opened = match graphics.await {
                    Ok(()) => cx.update(lazymkv_ui::open_window).await.map(drop),
                    Err(error) => Err(error),
                };
                if opened.is_err() {
                    ends_with.set(ExitCode::FAILURE);
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    code.get()
}

#[cfg(not(windows))]
fn main() {
    println!("{}", lazymkv_app_model::words::ONLY_WINDOWS);
}
