//! The trial program's own parts: the feature `demo`, never in a release. The names it goes by in place of the
//! release's (`release.rs`, which is not built into it), the file it writes down what happened in, and a card with
//! buttons for what the wiring can do and no page asks for yet, and for the made-up states of the status page and of
//! the page about a disc.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::base::Button;
use gpui_kit::{App, Context, Div, Global, ParentElement as _, Stateful, Task, WeakEntity, Window};
use lazymkv_app_model::link::LinkEvent;
use lazymkv_app_model::pages::Page;
use lazymkv_app_model::pipe::PipeEvent;
use lazymkv_app_model::review::samples::states;
use lazymkv_app_model::samples::{NOW, SampleClock, copying_at, samples};
use lazymkv_app_model::session::{Command, Event, Session};
use lazymkv_app_model::status::Status;
use lazymkv_app_model::words::trial;
use lazymkv_platform::security::AppNames;
use lazymkv_platform::{TaskKind, TaskSet, TrayIcon, TrayView};

use crate::MainPage;
use crate::parts::{ButtonKind, button, button_row, card, paragraph};
use crate::skin::Skin;

/// The names that let one trial program run at a time.
pub fn names() -> AppNames {
    AppNames {
        mutex: r"Local\lazymkv-trial".into(),
        show_event: r"Local\lazymkv-trial-show".into(),
        close_event: r"Global\lazymkv-trial-close".into(),
    }
}

/// The trial's one task. The engine's is not touched.
pub fn tasks() -> TaskSet {
    TaskSet { folder: "lazymkv-trial".into(), kinds: vec![TaskKind::App], earlier: None }
}

/// The folder `data` beside the one that holds `program`.
pub fn data_folder(program: &Path) -> Option<PathBuf> {
    Some(program.parent()?.parent()?.join("data"))
}

/// What the task starts the program with, as the text of a command line. The folder's name can hold a space.
pub fn app_arguments(data: Option<&Path>) -> String {
    match data {
        Some(data) => format!("--elevated --probe \"{}\"", data.join("probe.txt").display()),
        None => "--elevated".into(),
    }
}

/// Takes `--probe FILE` out of the arguments, where the file is one directly in `data`: this program has raised rights,
/// and must not write wherever an ordinary program tells it to. Any other `--probe` stays there, and is then refused
/// like every argument that the program does not know.
pub fn take_probe(mut arguments: Vec<String>, data: Option<&Path>) -> (Probe, Vec<String>) {
    let place = arguments.iter().position(|argument| argument == "--probe");
    let place = place.filter(|place| arguments.get(place + 1).is_some_and(|file| directly_in(Path::new(file), data)));
    let file = place.map(|place| {
        arguments.remove(place);
        PathBuf::from(arguments.remove(place))
    });
    (Probe(file), arguments)
}

/// Whether `file` names something directly in the folder `data`. Windows does not tell capitals in a name apart.
fn directly_in(file: &Path, data: Option<&Path>) -> bool {
    let (Some(_), Some(folder), Some(data)) = (file.file_name(), file.parent(), data) else {
        return false;
    };
    let lower = |path: &Path| PathBuf::from(path.as_os_str().to_ascii_lowercase());
    lower(folder) == lower(data)
}

/// The file of `--probe`, which gets a line for each thing that happened. Without one nothing is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe(Option<PathBuf>);

impl Probe {
    /// Adds `happened` as a line. A failure is swallowed: whoever reads the file misses the line.
    pub fn line(&self, happened: &str) {
        let Some(file) = &self.0 else {
            return;
        };
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(file) {
            let _ = file.write_all(format!("{happened}\n").as_bytes());
        }
    }
}

/// The icon's state after `icon`. "Next icon" goes round through all four.
pub fn icon_after(icon: TrayIcon) -> TrayIcon {
    match icon {
        TrayIcon::Ready => TrayIcon::Working,
        TrayIcon::Working => TrayIcon::NeedsYou,
        TrayIcon::NeedsYou => TrayIcon::CannotWork,
        TrayIcon::CannotWork => TrayIcon::Ready,
    }
}

/// What a button of the card asks of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Show a message from the icon.
    Message,
    /// Give the icon its next state.
    NextIcon,
    /// Open lazymkv's page in the browser.
    WebPage,
    /// End the app without a question.
    End,
}

/// Who hears of a wish, a global of GPUI's. Without one the buttons do nothing.
pub struct Wishes(pub Box<dyn Fn(Wish)>);

impl Global for Wishes {}

/// Stands where the release has its connection to the engine. The trial has none (SP-E62): it looks for no pipe and no
/// task, it never ticks, and only its card changes the page.
pub struct Connection;

impl Connection {
    /// Nobody tells it anything.
    pub fn new(_tell: impl Fn(PipeEvent) + Send + Clone + 'static) -> Connection {
        Connection
    }

    /// Only the wish to end the app has an effect: there is no engine that has to know of it.
    pub fn on(&mut self, event: Event) -> Vec<Command> {
        if event == Event::Close { vec![Command::End] } else { Vec::new() }
    }

    /// What the window shows first: the first of the made-up states.
    pub fn status(&self) -> Status {
        let (_, status) = samples().remove(0);
        status
    }

    /// What a session says before anything happened. "Next icon" changes its picture.
    pub fn tray(&self) -> TrayView {
        Session::new().tray(&SampleClock, NOW)
    }

    /// No message of the trial's is about a job.
    pub fn key_of(&self, _job: &str) -> Option<String> {
        None
    }

    /// Leaves `page` as the card has it.
    pub fn show(&self, _page: &WeakEntity<MainPage>, _cx: &mut App) {}
}

/// No engine writes one for the trial.
pub fn read_refusal() -> LinkEvent {
    LinkEvent::Refusal(None)
}

/// What the card's buttons know of the pages.
pub(crate) struct Trial {
    page: WeakEntity<MainPage>,
    /// Which made-up state "Next state" shows: those of the status page, and after them those of the page about a disc.
    next: usize,
    /// Whether the page about a disc shows one of them. The card is on that page then.
    pub(crate) asks: bool,
    /// How much of the made-up disc is copied, in percent.
    percent: u8,
    /// Counts that up once a second for as long as it is kept.
    counting: Option<Task<()>>,
}

impl Trial {
    pub(crate) fn new(page: WeakEntity<MainPage>) -> Trial {
        Trial { page, next: 1, asks: false, percent: 0, counting: None }
    }

    /// The card: the made-up title and the six buttons.
    pub(crate) fn card(&self, skin: &Skin) -> Stateful<Div> {
        let on_page = |change: fn(&mut MainPage, &mut Window, &mut Context<MainPage>)| {
            let page = self.page.clone();
            move |window: &mut Window, cx: &mut App| {
                // An error means that the page is gone, and its button with it.
                let _ = page.update(cx, |page, cx| change(page, window, cx));
            }
        };
        let buttons = vec![
            wish_button("trial-message", trial::SEND_MESSAGE, Wish::Message, skin),
            wish_button("trial-icon", trial::NEXT_ICON, Wish::NextIcon, skin),
            button("trial-state", ButtonKind::Second, trial::NEXT_STATE, skin, on_page(show_next)),
            button("trial-change", ButtonKind::Second, trial::CHANGE, skin, on_page(count)),
            wish_button("trial-page", trial::OPEN_PAGE, Wish::WebPage, skin),
            wish_button("trial-end", trial::END, Wish::End, skin),
        ];
        card("trial", 2, trial::HEADING, false, skin)
            .child(paragraph("paragraph", trial::TITLE))
            .child(button_row(buttons))
    }
}

/// Shows the next made-up state, and after the last one the first. A disc that is counted up stops there. The page
/// about a disc is a picture here: nobody hears of what is pressed on it.
fn show_next(page: &mut MainPage, window: &mut Window, cx: &mut Context<MainPage>) {
    let (mut samples, mut discs) = (samples(), states());
    let at = page.trial.next % (samples.len() + discs.len());
    page.trial.next = at + 1;
    page.trial.counting = None;
    page.trial.asks = at >= samples.len();
    if page.trial.asks {
        let (_, disc) = discs.swap_remove(at - samples.len());
        page.show_review(Some(disc), cx);
        page.show_page(Page::Review, window, cx);
    } else {
        let (_, status) = samples.swap_remove(at);
        page.show_status(status, cx);
        page.show_page(Page::Status, window, cx);
    }
}

/// Shows a disc whose copy goes on by a percent every second, and begins again after the last one. Another press
/// stops it. It is on the status page.
fn count(page: &mut MainPage, window: &mut Window, cx: &mut Context<MainPage>) {
    page.show_page(Page::Status, window, cx);
    page.trial.counting = match page.trial.counting.take() {
        Some(_) => None,
        None => Some(cx.spawn(async move |page, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let counted = page.update(cx, |page, cx| {
                    page.show_status(copying_at(page.trial.percent), cx);
                    page.trial.percent = (page.trial.percent + 1) % 101;
                });
                if counted.is_err() {
                    return; // the page is gone
                }
            }
        })),
    };
}

/// A button that asks the app for `wish`.
fn wish_button(id: &'static str, label: &'static str, wish: Wish, skin: &Skin) -> Button {
    button(id, ButtonKind::Second, label, skin, move |_, cx| {
        if let Some(Wishes(hear)) = cx.try_global::<Wishes>() {
            hear(wish);
        }
    })
}

#[cfg(test)]
mod tests {
    use lazymkv_app_model::start::parse_args;
    use lazymkv_app_model::status::Press;
    use lazymkv_app_model::words;

    use super::*;

    /// The arguments split by a program whose data folder is `trial`'s `data`.
    fn split(arguments: &[&str]) -> (Probe, Vec<String>) {
        let arguments = arguments.iter().map(|argument| argument.to_string()).collect();
        take_probe(arguments, Some(&Path::new("trial").join("data")))
    }

    #[test]
    fn the_trial_never_goes_by_the_releases_names() {
        let (names, tasks) = (names(), tasks());
        assert_ne!(names, AppNames::release());
        assert_ne!(names.mutex, names.show_event); // Windows keeps both kinds of names in one place
        assert_ne!(names.close_event, AppNames::release().close_event);
        assert_ne!(tasks.folder, TaskSet::release().folder);
        assert_eq!((tasks.kinds, tasks.earlier), (vec![TaskKind::App], None));
    }

    #[test]
    fn the_task_writes_into_the_folder_beside_the_program() {
        let trial = Path::new("a trial");
        let data = data_folder(&trial.join("bin").join("lazymkv.exe"));
        assert_eq!(data, Some(trial.join("data")));
        let probe = trial.join("data").join("probe.txt");
        assert_eq!(app_arguments(data.as_deref()), format!("--elevated --probe \"{}\"", probe.display()));
        assert_eq!(data_folder(Path::new("lazymkv.exe")), None);
        assert_eq!(app_arguments(None), "--elevated");
    }

    #[test]
    fn the_probe_leaves_the_other_arguments() {
        for file in ["trial/data/probe.txt", "Trial/Data/probe.txt"] {
            let others = vec!["--elevated".to_string(), "--quiet".to_string()];
            assert_eq!(split(&["--elevated", "--probe", file, "--quiet"]), (Probe(Some(file.into())), others));
        }
        assert_eq!(split(&["--quiet"]), (Probe(None), vec!["--quiet".to_string()]));
    }

    #[test]
    fn a_probe_outside_the_data_folder_is_refused_like_an_unknown_argument() {
        let outside = ["trial/probe.txt", "trial/data/below/probe.txt", "trial/data/..", "trial/data/../probe.txt"];
        for file in outside.into_iter().chain(["trial/data", "probe.txt", ""]) {
            let (probe, left) = split(&["--elevated", "--probe", file]);
            assert_eq!(probe, Probe(None), "{file}");
            assert_eq!(parse_args(left), Err(words::unknown_argument("--probe")), "{file}");
        }
        let (probe, left) = split(&["--probe"]);
        assert_eq!((probe, parse_args(left)), (Probe(None), Err(words::unknown_argument("--probe"))));
        let asked = vec!["--probe".to_string(), "trial/data/probe.txt".to_string()];
        assert_eq!(take_probe(asked.clone(), None), (Probe(None), asked));
    }

    #[test]
    fn the_probe_gets_a_line_for_each_thing() {
        let file = std::env::temp_dir().join(format!("lazymkv-probe-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let probe = Probe(Some(file.clone()));
        probe.line("started");
        probe.line("window open");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "started\nwindow open\n");
        std::fs::remove_file(&file).unwrap();
        Probe(None).line("nothing");
    }

    /// SP-E62: a tick that is never asked for never comes.
    #[test]
    fn the_trial_only_ever_ends() {
        let mut connection = Connection::new(|_| ());
        for event in [Event::Tick, Event::Window(true), Event::Pressed(Press::CheckAgain(None)), Event::TimeUp] {
            assert_eq!(connection.on(event), []);
        }
        assert_eq!(connection.on(Event::Close), [Command::End]);
    }

    #[test]
    fn the_trials_icon_is_ready_at_first() {
        let first = Connection::new(|_| ()).tray();
        assert_eq!((first.icon, first.lines), (TrayIcon::Ready, Vec::new()));
    }

    #[test]
    fn next_icon_goes_round_through_all_four() {
        let mut icon = TrayIcon::Ready;
        let mut seen = Vec::new();
        for _ in 0..4 {
            icon = icon_after(icon);
            seen.push(icon);
        }
        assert_eq!(seen, [TrayIcon::Working, TrayIcon::NeedsYou, TrayIcon::CannotWork, TrayIcon::Ready]);
    }
}
