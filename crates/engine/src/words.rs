//! The words of the owner's messages (spec 12): what happened, title first, and what to do. `notify` delivers them.

use std::path::Path;

use lazymkv_clients::{reason_text, PendingReason};
use lazymkv_core::check_text::{check_text, CheckCode};
use lazymkv_core::decision::only_unmeasured;
use lazymkv_core::ipc::{job_summary, SelfTestCheck, CANCELLED};
use lazymkv_core::job::{wait_reason, waiting_return, FailureClass, Held, NotifyEvent, State, WaitReason};
use lazymkv_core::keep::News;
use lazymkv_core::lookup::name::disc_name;
use lazymkv_core::plan::season::episodes_text;
use lazymkv_core::plan::Kind;
use lazymkv_core::record::{JobRecord, TitleRecord};
use lazymkv_core::review::{sorted_unique, ReviewReason};
use lazymkv_platform::shares::share_of;
use lazymkv_tools::makemkv::WRONG_REGION;

use crate::arrival::{ArrivalFailure, ArrivalFailureKind};

/// What a message is about.
#[derive(Default)]
pub(crate) struct About<'a> {
    /// The job's record; None for a disc with no job.
    pub record: Option<&'a JobRecord>,
    /// The disc's own name as it carries it, for a job whose plan gives no sure title (`sure_title`).
    pub disc_name: Option<&'a str>,
    /// The drive's ID.
    pub drive: Option<&'a str>,
    /// For a hold with `film_too_short`: the sheet's line on the film's length (`review_cuts::held_short_line`); None
    /// when it could not be made.
    pub short_film: Option<&'a str>,
    /// For a hold with `folder_found`: the job's folder.json says that a library folder that was picked is gone.
    pub folder_gone: bool,
    /// The job's disc is in no drive.
    pub disc_out: bool,
    /// The library folder a job held at the disposition gate has none of; None for a job that has it.
    pub no_folder: Option<NoFolder>,
    /// For `folders_closed`: the self-test's rows of the folders that lazymkv can't use, in the order of the message.
    /// Def: the desktop app's engine part, task 13. Use: the same.
    pub folders: &'a [SelfTestCheck],
    /// For `new_question`: what is told. Def: what-to-keep plan 6, Task 8.
    pub news: Option<News>,
}

/// The library folder a job's own settings do not have.
#[derive(Clone, Copy)]
pub(crate) struct NoFolder {
    pub kind: Kind,
    /// Whether the engine's settings have it by now, so that an approval takes it (spec 4.5).
    pub set_now: bool,
}

/// The title of the plan's identity; None with no plan, with no title, and while the identity is in doubt
/// (identity_unknown or identity_ambiguous).
pub(crate) fn sure_title(record: &JobRecord) -> Option<&str> {
    let plan = record.plan.as_ref()?;
    let doubt = |reason: &ReviewReason| {
        matches!(reason, ReviewReason::IdentityUnknown | ReviewReason::IdentityAmbiguous)
    };
    plan.identity.title.as_deref().filter(|_| !plan.reviews.iter().any(doubt))
}

/// The event of the message that tells of `state`, the state of `record`'s job, when the job waits, is held or failed;
/// None for every other state. A hold's reasons are those of the record as it is now. Def: the desktop app's engine
/// part, task 14. Use: the sentence in a job's summary.
pub(crate) fn event_of(state: &State, record: &JobRecord) -> Option<NotifyEvent> {
    match state {
        State::Failed { class, .. } => Some(NotifyEvent::Failed { class: *class }),
        State::NeedsReview { held } => {
            let reasons = match held {
                Held::AfterCopy => reasons_after_copy(record),
                Held::DispositionGate => reasons_at_the_gate(record),
            };
            Some(NotifyEvent::NeedsReview { reasons })
        }
        _ => wait_reason(state).map(|reason| NotifyEvent::Waiting { reason }),
    }
}

/// The reasons of the hold after a copy (T36-R24): the job summary's review reasons, or `title_ambiguous` when it has
/// none, since a copy job always goes to review.
pub(crate) fn reasons_after_copy(record: &JobRecord) -> Vec<ReviewReason> {
    let mut reasons = job_summary(record).review_reasons;
    if reasons.is_empty() {
        reasons.push(ReviewReason::TitleAmbiguous);
    }
    reasons
}

/// The reasons of a hold at the disposition gate: those of the titles' decisions, as `job::decision_done` joins them.
/// A collision found at filing is in its title's decision too.
fn reasons_at_the_gate(record: &JobRecord) -> Vec<ReviewReason> {
    let decisions = record.titles.iter().filter_map(|title| title.decision.as_ref());
    sorted_unique(decisions.flat_map(|decision| decision.reviews.iter().copied()).collect())
}

/// The message of `lazymkvctl test-message`, which is about no job and no drive.
pub(crate) const TEST: &str = "This is a test message from lazymkv. If you can read it, messages reach you here.";

/// The message after a crash (WR-R10), which is about no job and no drive. Def: the installer's watcher, task 3. Use:
/// the same.
pub(crate) const RESTARTED: &str = "lazymkv stopped by itself and was started again. A disc in work repeats the step \
it was at. If this happens often, please report it.";

/// The message about the release `version`, for a program that is version `own`; it is about no job and no drive. Def:
/// the notice about new versions, task 3. Use: the same.
pub(crate) fn new_version(version: &str, own: &str) -> String {
    format!(
        "lazymkv {version} is out. You have {own}. You can download it from the lazymkv page on GitHub. Nothing is \
         installed by itself."
    )
}

/// The message of `event` (spec 12's `message`): the first words, a colon, then what happened and what to do. The
/// record's message, the technical sentence, follows `Details:` where it helps. A test message is `TEST` alone, the one
/// after a crash `RESTARTED` alone, one about closed folders `closed_text` alone and one about a new version
/// `new_version` alone, since none is about a disc.
pub(crate) fn message(event: &NotifyEvent, about: &About<'_>) -> String {
    let record = about.record;
    // Every event that names the job's number has a job.
    let id = record.map_or("", |record| record.id.as_str());
    let said = match event {
        NotifyEvent::DiscDone => "the disc is out. You can put in the next one.".to_string(),
        NotifyEvent::AlreadyRipped => format!(
            "this disc was ripped before, so it comes out again. To rip it once more: lazymkvctl rip-again {id}"
        ),
        NotifyEvent::Filed => filed(record),
        NotifyEvent::NeedsReview { reasons } => needs_review(reasons, about, id),
        NotifyEvent::Waiting { reason: WaitReason::Answers } => ANSWERS.to_string(),
        NotifyEvent::Waiting { reason: WaitReason::Lookup } if wants_a_token(record) => with_details(TOKEN, record),
        NotifyEvent::Waiting { reason } => with_details(&wait_words(*reason, id), record),
        NotifyEvent::Resumed if about.disc_out && record.is_some_and(|record| record.state.is_disc_phase()) => {
            "I can go on. Put the disc in again.".to_string()
        }
        NotifyEvent::Resumed => "I am going on again.".to_string(),
        NotifyEvent::Failed { class } => failed(*class, record, id),
        // A disc that could not be read comes out too, and it is not done.
        NotifyEvent::EjectFailed if record.is_some_and(|record| matches!(record.state, State::Failed { .. })) => {
            "the drive did not let the disc go. Take it out by hand.".to_string()
        }
        NotifyEvent::EjectFailed => {
            "I am done with the disc, but the drive did not let it go. Take it out by hand.".to_string()
        }
        NotifyEvent::FoldersClosed { .. } => return closed_text(about.folders),
        NotifyEvent::Test => return TEST.to_string(),
        NotifyEvent::NewQuestion => return about.news.map_or_else(String::new, |news| news.text().to_string()),
        NotifyEvent::EngineRestarted => return RESTARTED.to_string(),
        NotifyEvent::NewVersion { version } => return new_version(version, lazymkv_core::VERSION),
    };
    format!("{}: {said}", first_words(Some(event), about))
}

/// The message of `folders_closed`: which of the three folders lazymkv can't use, then the reason of each of `rows`,
/// the same text only once. A login has words of its own here, since the message can be read far from the ripping PC
/// and the form's sentences speak of "this folder" and "here"; the commands that take it come last, one for each share.
/// Any other reason is what the self-test says of the row, and Windows' own text for a check that failed follows
/// `Details:`. Def: the desktop app's engine part, task 13. Use: the same.
fn closed_text(rows: &[SelfTestCheck]) -> String {
    let names: Vec<&str> = rows.iter().map(|row| folder_name(&row.name)).collect();
    let first = match names.split_last() {
        Some((last, first)) if !first.is_empty() => {
            format!("lazymkv can't use the folders for {} and {last}.", first.join(", "))
        }
        _ => format!("lazymkv can't use the folder for {}.", names.concat()),
    };
    let (failed, others): (Vec<_>, Vec<_>) = rows.iter().partition(|row| row.code == CheckCode::Failed);
    let mut said = vec![first];
    for row in others.into_iter().chain(failed) {
        let reason = closed_reason(row);
        if !said.contains(&reason) {
            said.push(reason);
        }
    }
    let commands = login_commands(rows);
    if !commands.is_empty() {
        said.push(format!(
            "Enter them on the ripping PC, in a Command Prompt that is not opened as administrator: {}",
            commands.join(" and ")
        ));
    }
    said.join(" ")
}

/// Why lazymkv can't use the folder of `row`, as `closed_text` says it. The engine's own text has no full stop and gets
/// one here.
fn closed_reason(row: &SelfTestCheck) -> String {
    let mut reason = match (row.code, &row.host) {
        (CheckCode::AsksLogin, Some(host)) => format!("{host} asks for a name and a password."),
        (CheckCode::LoginRefused, Some(host)) => {
            format!("{host} did not accept the name and password that lazymkv has.")
        }
        (CheckCode::OtherLogin, Some(host)) => {
            format!("Windows is already connected to {host} under another name. Restart the ripping PC.")
        }
        (CheckCode::LoginBlocked, Some(host)) => format!(
            "{host} knows the name that lazymkv has, but its account can't be used now. It may be locked, switched \
             off, or in need of a new password. Look at it on that computer."
        ),
        (CheckCode::NoAccess, Some(host)) => format!(
            "{host} knows the name that lazymkv has, but does not let it open this folder. On that computer, let the \
             account in."
        ),
        (CheckCode::Failed, _) => format!("lazymkv could not check this folder. Details: {}", row.detail),
        _ => check_text(row),
    };
    if !reason.ends_with(['.', '?', '!']) {
        reason.push('.');
    }
    reason
}

/// The `lazymkvctl share-login` of each share whose computer wants a login that lazymkv does not have, once for each
/// share, however its name is spelled. A share's name with a space, a `&` or a `^` stands in quotation marks, since a
/// Command Prompt would end the command there or lose the sign.
fn login_commands(rows: &[SelfTestCheck]) -> Vec<String> {
    let wanted = rows.iter().filter(|row| matches!(row.code, CheckCode::AsksLogin | CheckCode::LoginRefused));
    let mut shares: Vec<String> = Vec::new();
    for share in wanted.filter(|row| row.host.is_some()).filter_map(|row| share_of(row.path.as_deref()?)) {
        if !shares.iter().any(|known| known.eq_ignore_ascii_case(&share)) {
            shares.push(share);
        }
    }
    let command = |share: String| match share.contains([' ', '&', '^']) {
        true => format!("lazymkvctl share-login \"{share}\""),
        false => format!("lazymkvctl share-login {share}"),
    };
    shares.into_iter().map(command).collect()
}

/// What a message calls the folder of the setting `row`.
fn folder_name(row: &str) -> &str {
    match row {
        "movies_root" => "movies",
        "tv_root" => "TV shows",
        "staging_root" => "work in progress",
        other => other,
    }
}

/// The message of the `waiting` notification with the reason `answers`, for the new disc in `drive`, which has no job
/// (the what-to-keep design, part 8).
pub(crate) fn answers_wait(drive: &str) -> String {
    let event = NotifyEvent::Waiting { reason: WaitReason::Answers };
    message(&event, &About { drive: Some(drive), ..About::default() })
}

/// The message of the `failed` notification for the disc in `drive` for which no job could start.
pub(crate) fn arrival_message(drive: &str, failure: &ArrivalFailure) -> String {
    let sentence = &failure.sentence;
    let said = match failure.kind {
        ArrivalFailureKind::NoFiles => format!(
            "the drive shows no files on it. Take it out, clean it and put it in again. Details: {sentence}"
        ),
        ArrivalFailureKind::Unreadable => format!(
            "I could not read its list of files. Take it out, clean it and put it in again. Details: {sentence}"
        ),
        ArrivalFailureKind::NotAFilmDisc => "this is no Blu-ray or DVD film disc, so I leave it alone.".to_string(),
    };
    let about = About { drive: Some(drive), ..About::default() };
    format!("{}: {said}", first_words(None, &about))
}

/// The sure title; else the disc's own name, when it is not a generic one; else the drive, without its colon. A filed
/// job is named by its plan's title, also while the plan holds a doubt the owner approved. Past the disc phase
/// (`past_disc_phase`) the drive is the one the disc was in, except for `eject_failed` and `already_ripped`, which are
/// sent while the disc is in it. `event` is None for a disc with no job.
fn first_words(event: Option<&NotifyEvent>, about: &About<'_>) -> String {
    let title = about.record.and_then(|record| match event {
        Some(NotifyEvent::Filed) => record.plan.as_ref()?.identity.title.as_deref(),
        _ => sure_title(record),
    });
    if let Some(title) = title {
        return title.to_string();
    }
    if let Some(name) = about.disc_name.and_then(|raw| disc_name(Some(raw), None)).filter(|name| !name.generic) {
        return format!("The disc \"{}\"", name.cleaned);
    }
    let still_in = matches!(event, Some(NotifyEvent::EjectFailed | NotifyEvent::AlreadyRipped));
    let past = !still_in && about.record.is_some_and(|record| past_disc_phase(&record.state));
    let disc = if past { "The disc that was" } else { "The disc" };
    match about.drive {
        Some(drive) => format!("{disc} in drive {}", drive.strip_suffix(':').unwrap_or(drive)),
        None => "The disc".to_string(),
    }
}

/// Whether a job in `state` no longer works from its disc: in the file phase, held, filed, or waiting or failed in the
/// file phase.
fn past_disc_phase(state: &State) -> bool {
    match state {
        State::NeedsReview { .. } | State::Filed => true,
        State::Failed { from, .. } => from.is_file_phase(),
        _ => state.is_file_phase() || waiting_return(state).is_some_and(State::is_file_phase),
    }
}

/// `said`, then `Details:` and the record's message when it has one.
fn with_details(said: &str, record: Option<&JobRecord>) -> String {
    match record.and_then(|record| record.message.as_deref()) {
        Some(message) => format!("{said} Details: {message}"),
        None => said.to_string(),
    }
}

/// What a disc that waits for the answers on what to keep needs; it has no details.
const ANSWERS: &str = "before I rip it, I need to know what to keep. Answer with: lazymkvctl keep ask";

/// What a lookup needs that waits because TMDb has no token it takes.
const TOKEN: &str = "I need a working TMDb token. On the ripping PC: lazymkvctl secret set tmdb_token. I go on by \
                     myself within an hour after that.";

/// Whether the record's message says that a lookup waits for want of such a token.
fn wants_a_token(record: Option<&JobRecord>) -> bool {
    let reasons = [PendingReason::NoToken, PendingReason::TokenRefused];
    let message = record.and_then(|record| record.message.as_deref());
    message.is_some_and(|message| reasons.iter().any(|reason| message.contains(&reason_text(reason))))
}

/// What the job `id` waits for, and what happens next.
fn wait_words(reason: WaitReason, id: &str) -> String {
    let said = match reason {
        WaitReason::Share => {
            "I cannot reach the network share or write to it. Check that the storage is on. I try again by myself."
        }
        WaitReason::Space => "there is not enough free space. Free some, and I go on by myself.",
        WaitReason::Makemkv => {
            return format!(
                "MakeMKV has no key yet, its key or free trial has run out, or it is too old. On the ripping PC, open \
                 MakeMKV. Choose Help, then Register, and paste a key, or start the free trial by opening a Blu-ray \
                 there. If MakeMKV is too old, install the newest one. Then close MakeMKV and choose Try again on the \
                 status page, or run lazymkvctl retry {id}."
            );
        }
        WaitReason::Network => {
            "MakeMKV needs the internet for this disc and cannot reach it. Check the connection. I try again by myself."
        }
        WaitReason::Lookup => "TheDiscDB or TMDb gave no usable answer. I try again by myself.",
        WaitReason::Tool => {
            "a program I need is missing or too old. To see which one: lazymkvctl selftest --plain. I go on by myself \
             once it is there."
        }
        WaitReason::Answers => ANSWERS,
    };
    said.to_string()
}

/// A film names its file, or with more than one file their number and the first one's folder; a show its episodes, the
/// number of files and the show's folder (T42-R18). A title not wanted (a play-all title) is never filed, so the file is
/// that of the first title that has one. The extras that are filed are counted apart (the what-to-keep design, part
/// 9.5).
fn filed(record: Option<&JobRecord>) -> String {
    let plan = record.and_then(|record| record.plan.as_ref());
    let filed_titles = |extras: bool| {
        let titles = record.into_iter().flat_map(|record| record.titles.iter());
        let is_extra = move |title: &TitleRecord| plan.is_some_and(|plan| plan.is_extra(&title.key));
        titles.filter(move |title| is_extra(title) == extras).filter_map(|title| title.filed.as_ref())
    };
    let files = || filed_titles(false);
    let Some(first) = files().next() else {
        return "it is in the library.".to_string();
    };
    let extras = match filed_titles(true).count() {
        0 => String::new(),
        1 => ", with 1 extra".to_string(),
        count => format!(", with {count} extras"),
    };
    let episodes = plan.and_then(episodes_text);
    let show = Path::new(&first.path).parent().and_then(Path::parent);
    let (Some(episodes), Some(show)) = (&episodes, show) else {
        let count = files().count();
        return match Path::new(&first.path).parent() {
            Some(folder) if count > 1 && episodes.is_none() => {
                format!("it is in the library, {count} files under {}{extras}", folder.display())
            }
            _ => format!("it is in the library{extras}. The file is {}", first.path),
        };
    };
    // `episodes 1 to 4`, or two seasons joined by `; `, are more than one.
    let are = if episodes.contains("episodes ") || episodes.contains("; ") { "are" } else { "is" };
    let count = match files().count() {
        1 => "1 file".to_string(),
        count => format!("{count} files"),
    };
    format!("{episodes} {are} in the library, {count} under {}{extras}", show.display())
}

/// The first two reasons in the order of the review reasons, how many more there are, and how to answer. While no
/// library folder for the job's kind is set, no answer files it, so the message says to set one first, unless the title
/// is in doubt (`sure_title`): the kind is then a guess. With no reason, the missing folder is why the job is held, also
/// when one is set by now: approving the review then files it.
fn needs_review(reasons: &[ReviewReason], about: &About<'_>, id: &str) -> String {
    let reasons = sorted_unique(reasons.to_vec());
    let folder = |missing: NoFolder| match missing.kind {
        Kind::Movie => "films",
        Kind::Tv => "shows",
    };
    if let (true, Some(missing)) = (reasons.is_empty(), about.no_folder) {
        let folder = folder(missing);
        return match missing.set_now {
            false => format!(
                "no folder for {folder} is set, so I could not file it. Set one, then: lazymkvctl review {id}"
            ),
            true => format!(
                "no folder for {folder} was set when this disc came in. One is set now, so this files it: lazymkvctl \
                 review {id}"
            ),
        };
    }
    let words = |reason: &ReviewReason| {
        let not_compared = not_compared_words(*reason, about.record);
        not_compared.unwrap_or_else(|| reason_words(*reason, about)).to_string()
    };
    let mut said: Vec<String> = reasons.iter().take(2).map(words).collect();
    if reasons.is_empty() {
        said.push("I am not sure enough to file this by myself.".to_string());
    }
    match reasons.len().saturating_sub(2) {
        0 => {}
        1 => said.push("There is 1 more question.".to_string()),
        more => said.push(format!("There are {more} more questions.")),
    }
    let sure = about.record.and_then(sure_title).is_some();
    if let Some(missing) = about.no_folder.filter(|missing| sure && !missing.set_now) {
        said.push(format!("No folder for {} is set either, so set one first.", folder(missing)));
    }
    said.push(format!("Answer with: lazymkvctl review {id}"));
    said.join(" ")
}

/// The sentence of a question about the tracks that is there only because they were not compared (KP4-E27): that of
/// `reason_words` would say what nobody found. None when a title of the job has the reason for something that was
/// found, and for every other reason.
fn not_compared_words(reason: ReviewReason, record: Option<&JobRecord>) -> Option<&'static str> {
    let words = match reason {
        ReviewReason::AudioReferenceUnclear => {
            "The sound tracks were not compared, so I am not sure which ones to keep."
        }
        ReviewReason::SubtitleAmbiguous => {
            "The English subtitle tracks were not compared, so I could not tell which one is right."
        }
        _ => return None,
    };
    let decisions = record?.titles.iter().filter_map(|title| title.decision.as_ref());
    let mut asked = decisions.filter(|decision| decision.reviews.contains(&reason)).peekable();
    (asked.peek().is_some() && asked.all(|decision| only_unmeasured(reason, decision))).then_some(words)
}

/// The sentence of a review reason, with what `about` has for it (`short_film`, `folder_gone`).
fn reason_words<'a>(reason: ReviewReason, about: &About<'a>) -> &'a str {
    match reason {
        ReviewReason::IdentityUnknown => "I could not tell which film or show this is.",
        ReviewReason::IdentityAmbiguous => "I am not sure which film or show this is.",
        ReviewReason::FolderFound if about.folder_gone => {
            "The folder this belongs in is not in your library any more."
        }
        ReviewReason::FolderFound => "Your library already has a folder that looks like this one.",
        ReviewReason::TitleAmbiguous => "I could not tell which title on the disc is the film.",
        ReviewReason::FilmTooShort => about.short_film.unwrap_or("The disc holds far less of the film than it should."),
        ReviewReason::MultipleFeatures => "More than one title on the disc could be the film.",
        ReviewReason::UnnamedCut => "The disc holds another cut of the film, and I need its name.",
        ReviewReason::TvUnmapped => "I need to know which season and episodes these are.",
        ReviewReason::EpisodeUnlisted => "TMDb does not list one of the episode numbers.",
        ReviewReason::EpisodeMisnumbered => "An episode's name does not fit its number.",
        ReviewReason::EpisodeLengthOff => "An episode is much shorter or longer than TMDb says.",
        ReviewReason::OriginalLanguageMissing => "No sound track is in the original language.",
        ReviewReason::NoWantedAudio => "No sound track is in a language you want.",
        ReviewReason::AudioReferenceUnclear => "I could not tell which sound track is the main one.",
        ReviewReason::CommentaryDetected => "One sound track may be a commentary.",
        ReviewReason::SubtitleAmbiguous => {
            "Two English subtitle tracks differ, and I could not tell which one is right."
        }
        ReviewReason::RememberedStreamsDiffer => "The tracks are not the ones you answered for last time.",
        ReviewReason::PathCollision => "The place where a file would go is already taken.",
        ReviewReason::CopyHashErrors => "Parts of the disc's copy are damaged.",
        ReviewReason::VerifyFailed => "The ripped file failed its checks twice.",
        ReviewReason::ReadErrors => "The drive could not read parts of the disc.",
    }
}

/// A job the owner cancelled is known by its record's message, and a scan that failed on a disc of another region by
/// how that message starts, whatever the class. The general sentence says that the disc is not filed only while no
/// title has a filed path: a title has one from the check of its partial file on, and keeps it while its job is filed
/// again. A step of the disc phase runs again only with the disc in the drive, and a copy starts from its beginning.
fn failed(class: FailureClass, record: Option<&JobRecord>, id: &str) -> String {
    let message = record.and_then(|record| record.message.as_deref());
    // The state the failed step started from.
    let from = record.and_then(|record| match &record.state {
        State::Failed { from, .. } => Some(&**from),
        _ => None,
    });
    let disc = if from.is_some_and(State::is_disc_phase) { ", with the disc in the drive" } else { "" };
    if message == Some(CANCELLED) {
        return format!("stopped, as you asked. To start it again{disc}: lazymkvctl retry {id}");
    }
    if message.is_some_and(|message| message.starts_with(WRONG_REGION)) {
        return with_details(
            "the drive is set to another region than the disc. Use a drive of the disc's region, or change this \
             drive's region in Windows: Device Manager, the drive, Properties, DVD Region. Windows allows five changes \
             in all, and the last one stays. Then put the disc in again.",
            record,
        );
    }
    match class {
        FailureClass::MediaReadError => {
            let then = if from == Some(&State::Copying) { "I try again" } else { "I go on where I stopped" };
            let said = format!(
                "the drive could not read the whole disc. Clean the disc and put it in again, and {then}. If that does \
                 not help, try the other drive."
            );
            with_details(&said, record)
        }
        FailureClass::DriveIncapable => {
            with_details("this drive cannot read this kind of disc. Try the other drive.", record)
        }
        FailureClass::Licence
        | FailureClass::NeedsMakeMkvUpdate
        | FailureClass::NeedsNetwork
        | FailureClass::Output
        | FailureClass::LookupUnavailable
        | FailureClass::ToolMissing
        | FailureClass::Unknown => {
            let details = message.map_or_else(|| format!("class {}", class.as_str()), str::to_string);
            let none = record.is_none_or(|record| record.titles.iter().all(|title| title.filed.is_none()));
            let not_filed = if none { ", and this disc is not filed" } else { "" };
            format!("something went wrong{not_filed}. To try again{disc}: lazymkvctl retry {id}. Details: {details}")
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use lazymkv_clients::{reason_text, PendingReason};
    use lazymkv_core::check_text::{check_text, CheckCode};
    use lazymkv_core::disc::disc;
    use lazymkv_core::ipc::{SelfTestCheck, CANCELLED};
    use lazymkv_core::job::{FailureClass, Held, NotifyEvent, State, WaitReason};
    use lazymkv_core::keep::{News, Pass};
    use lazymkv_core::lookup::LookupInputs;
    use lazymkv_core::plan::extras::ExtraKind;
    use lazymkv_core::plan::movie::LibraryFacts;
    use lazymkv_core::plan::tv::Episode;
    use lazymkv_core::plan::{plan as make_plan, Kind, Mode, PlanInputs, PlannedRole};
    use lazymkv_core::record::{FiledFile, JobRecord, TitleRecord, JOB_FORMAT};
    use lazymkv_core::review::ReviewReason;
    use lazymkv_core::robot::parse;
    use lazymkv_core::settings::Settings;
    use lazymkv_core::unread::unfinished_text;
    use lazymkv_platform::fakes::FakeShares;
    use lazymkv_tools::makemkv::WRONG_REGION;
    use serde_json::{json, Value};

    use super::{answers_wait, arrival_message, event_of, message, new_version, About, NoFolder};
    use crate::arrival::{ArrivalFailure, ArrivalFailureKind};
    use crate::selftest::{check, folder_row};

    /// A job `abc-1` of the film "Casablanca", surely identified, made from movie-direct's plan, with no message.
    fn film_job() -> JobRecord {
        let scan = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/scenarios/movie-direct/scan.txt");
        let typed = disc(&parse(&fs::read_to_string(scan).unwrap())).unwrap();
        let settings =
            Settings { staging_root: Some("/s".into()), movies_root: Some("/m".into()), ..Settings::default() };
        let mut plan = make_plan(&PlanInputs {
            disc: &typed, fingerprint: Some("AAA"), disc_id: None, lookups: LookupInputs::default(), remembered: None,
            overrides: None, earlier: None, sessions: &[], library: &LibraryFacts::default(), settings: &settings,
        })
        .unwrap();
        plan.identity.title = Some("Casablanca".to_string());
        plan.identity.year = Some(1942);
        plan.identity.review = None;
        plan.reviews = vec![];
        JobRecord {
            format: JOB_FORMAT.to_string(), id: "abc-1".to_string(), fingerprint: "AAA".to_string(), disc_id: None,
            drive: "D:".to_string(), created_unix: 1, updated_unix: 1, state: State::Filed, message: None,
            rip_again: false, profile: "job.mmcp.xml".to_string(), plan: Some(plan), titles: vec![], filed_unix: None,
            collisions: vec![], notes: vec![], tuning_copy: None, rip_deleted_unix: None, copy_read_failures: 0,
            titles_read: 0, unread: false,
        }
    }

    fn title_record(at: usize, filed: Option<&str>) -> TitleRecord {
        TitleRecord {
            key: format!("t{at:02}-0080{at}"), scan_title: at as u32, rip_index: Some(0), attempts: 1, verified: true,
            verify_failures: 0, read_errors: vec![], rip_reviews: vec![], decision: None,
            filed: filed.map(|path| FiledFile { path: path.to_string(), size: 1, mtime_unix: 1 }), in_library: None,
            rip_started_ms: None, copy_index: None, read_failures: 0, left_out: None,
        }
    }

    /// `film_job` made a TV job of "The Office" (2005): one wanted title for each of `episodes`, its numbers in
    /// `season`; `filed` gives each title's filed path.
    fn show_job(season: u32, episodes: &[&[u32]], filed: &[&str]) -> JobRecord {
        let mut record = film_job();
        let plan = record.plan.as_mut().unwrap();
        plan.kind = Kind::Tv;
        plan.identity.title = Some("The Office".to_string());
        plan.identity.year = Some(2005);
        let template = plan.titles[0].clone();
        plan.titles = episodes
            .iter()
            .enumerate()
            .map(|(at, numbers)| {
                let mut title = template.clone();
                title.key = format!("t{at:02}-0080{at}");
                title.title = at as u32;
                let episode = Episode { season: Some(season), episodes: numbers.to_vec(), name: None };
                title.role = PlannedRole::Episode(episode);
                title
            })
            .collect();
        record.titles = filed.iter().enumerate().map(|(at, path)| title_record(at, Some(path))).collect();
        record
    }

    /// `record`'s job in drive D, with no disc name and no film's length, its disc not out and its folders set.
    fn in_d(record: &JobRecord) -> About<'_> {
        About { record: Some(record), drive: Some("D:"), ..About::default() }
    }

    /// The message of `event` for `record`'s job, told about as `in_d`.
    fn told(event: NotifyEvent, record: &JobRecord) -> String {
        message(&event, &in_d(record))
    }

    fn with_state(mut record: JobRecord, state: State) -> JobRecord {
        record.state = state;
        record
    }

    fn held(reasons: &[ReviewReason]) -> NotifyEvent {
        NotifyEvent::NeedsReview { reasons: reasons.to_vec() }
    }

    fn waiting(reason: WaitReason) -> NotifyEvent {
        NotifyEvent::Waiting { reason }
    }

    fn failed(class: FailureClass) -> NotifyEvent {
        NotifyEvent::Failed { class }
    }

    fn with_message(mut record: JobRecord, message: &str) -> JobRecord {
        record.message = Some(message.to_string());
        record
    }

    const SHOW_FOLDER: &str = "M:/Shows/The Office (2005) {tmdb-900201}";

    #[test]
    fn each_event_of_a_job_says_what_happened_and_what_to_do() {
        let film = film_job();
        for (event, text) in [
            (NotifyEvent::DiscDone, "Casablanca: the disc is out. You can put in the next one."),
            (
                NotifyEvent::AlreadyRipped,
                "Casablanca: this disc was ripped before, so it comes out again. To rip it once more: lazymkvctl \
                 rip-again abc-1",
            ),
            (NotifyEvent::Resumed, "Casablanca: I am going on again."),
            (
                NotifyEvent::EjectFailed,
                "Casablanca: I am done with the disc, but the drive did not let it go. Take it out by hand.",
            ),
        ] {
            assert_eq!(told(event.clone(), &film), text, "{event:?}");
        }
    }

    #[test]
    fn each_wait_says_what_is_missing_and_ends_with_its_details() {
        for (reason, text) in [
            (
                WaitReason::Share,
                "Casablanca: I cannot reach the network share or write to it. Check that the storage is on. I try \
                 again by myself.",
            ),
            (WaitReason::Space, "Casablanca: there is not enough free space. Free some, and I go on by myself."),
            (
                WaitReason::Makemkv,
                "Casablanca: MakeMKV has no key yet, its key or free trial has run out, or it is too old. On the \
                 ripping PC, open MakeMKV. Choose Help, then Register, and paste a key, or start the free trial by \
                 opening a Blu-ray there. If MakeMKV is too old, install the newest one. Then close MakeMKV and choose \
                 Try again on the status page, or run lazymkvctl retry abc-1.",
            ),
            (
                WaitReason::Network,
                "Casablanca: MakeMKV needs the internet for this disc and cannot reach it. Check the connection. I try \
                 again by myself.",
            ),
            (WaitReason::Lookup, "Casablanca: TheDiscDB or TMDb gave no usable answer. I try again by myself."),
            (
                WaitReason::Tool,
                "Casablanca: a program I need is missing or too old. To see which one: lazymkvctl selftest --plain. I \
                 go on by myself once it is there.",
            ),
        ] {
            assert_eq!(told(waiting(reason), &film_job()), text, "{reason:?}");
            let record = with_message(film_job(), "M:/Movies is unreachable: gone");
            let detailed = format!("{text} Details: M:/Movies is unreachable: gone");
            assert_eq!(told(waiting(reason), &record), detailed, "{reason:?}");
        }
    }

    #[test]
    fn a_disc_that_waits_for_the_answers_is_named_by_its_drive() {
        let text = "before I rip it, I need to know what to keep. Answer with: lazymkvctl keep ask";
        assert_eq!(answers_wait("D:"), format!("The disc in drive D: {text}"));
        assert_eq!(answers_wait("tok0"), format!("The disc in drive tok0: {text}"));
        // A job never waits for the answers; it has words all the same, and no details.
        let record = with_message(film_job(), "made-up sentence");
        assert_eq!(told(waiting(WaitReason::Answers), &record), format!("Casablanca: {text}"));
    }

    #[test]
    fn a_failure_says_what_went_wrong_and_how_to_go_on() {
        let why = "made-up sentence";
        for (class, text) in [
            (
                FailureClass::MediaReadError,
                "Casablanca: the drive could not read the whole disc. Clean the disc and put it in again, and I go on \
                 where I stopped. If that does not help, try the other drive.",
            ),
            (
                FailureClass::DriveIncapable,
                "Casablanca: this drive cannot read this kind of disc. Try the other drive.",
            ),
        ] {
            assert_eq!(told(failed(class), &film_job()), text);
            let record = with_message(film_job(), why);
            assert_eq!(told(failed(class), &record), format!("{text} Details: {why}"));
        }
        let other = "Casablanca: something went wrong, and this disc is not filed. To try again: lazymkvctl retry \
                     abc-1.";
        let record = with_message(film_job(), why);
        assert_eq!(told(failed(FailureClass::Unknown), &record), format!("{other} Details: {why}"));
        for class in [FailureClass::Unknown, FailureClass::Output] {
            let text = format!("{other} Details: class {}", class.as_str());
            assert_eq!(told(failed(class), &film_job()), text);
        }
        let cancelled = with_message(film_job(), CANCELLED);
        assert_eq!(
            told(failed(FailureClass::Unknown), &cancelled),
            "Casablanca: stopped, as you asked. To start it again: lazymkvctl retry abc-1"
        );
    }

    /// A failure whose message starts with `WRONG_REGION` says what to do about the region, whatever the class; a
    /// cancelled job stays first.
    #[test]
    fn a_wrong_region_says_how_to_change_it() {
        let why = format!("{WRONG_REGION}: made-up sentence");
        let record = with_message(film_job(), &why);
        let text = format!(
            "Casablanca: the drive is set to another region than the disc. Use a drive of the disc's region, or change \
             this drive's region in Windows: Device Manager, the drive, Properties, DVD Region. Windows allows five \
             changes in all, and the last one stays. Then put the disc in again. Details: {why}"
        );
        for class in FailureClass::ALL {
            assert_eq!(told(failed(class), &record), text, "{class:?}");
        }
        // The sentence elsewhere in a message is not this case.
        let record = with_message(film_job(), &format!("made-up sentence: {WRONG_REGION}"));
        let said = told(failed(FailureClass::Unknown), &record);
        assert!(said.starts_with("Casablanca: something went wrong"), "{said}");
    }

    #[test]
    fn a_filed_film_names_its_file() {
        let mut film = film_job();
        film.titles = vec![title_record(0, Some("M:/Movies/Casablanca (1942)/Casablanca (1942).mkv"))];
        assert_eq!(
            told(NotifyEvent::Filed, &film),
            "Casablanca: it is in the library. The file is M:/Movies/Casablanca (1942)/Casablanca (1942).mkv"
        );
        film.titles = vec![title_record(0, None)];
        assert_eq!(told(NotifyEvent::Filed, &film), "Casablanca: it is in the library.");
        // The file is that of the first title that is filed.
        let second = "M:/Movies/Casablanca (1942)/Casablanca (1942).mkv";
        film.titles = vec![title_record(0, None), title_record(1, Some(second))];
        assert_eq!(
            told(NotifyEvent::Filed, &film),
            format!("Casablanca: it is in the library. The file is {second}")
        );
    }

    /// The show, the episodes, the number of files and the show's folder (T42-R18).
    #[test]
    fn a_filed_show_names_its_episodes_and_the_folder() {
        let first = format!("{SHOW_FOLDER}/Season 02/The Office (2005) - S02E01 - First.mkv");
        let all = [first.as_str(), "x/Season 02/b.mkv", "x/Season 02/c.mkv", "x/Season 02/d.mkv"];
        let job = show_job(2, &[&[1], &[2], &[3], &[4]], &all);
        assert_eq!(
            told(NotifyEvent::Filed, &job),
            format!("The Office: season 2, episodes 1 to 4 are in the library, 4 files under {SHOW_FOLDER}")
        );
        let only = format!("{SHOW_FOLDER}/Season 02/The Office (2005) - S02E02 - Second.mkv");
        let job = show_job(2, &[&[2]], &[&only]);
        assert_eq!(
            told(NotifyEvent::Filed, &job),
            format!("The Office: season 2, episode 2 is in the library, 1 file under {SHOW_FOLDER}")
        );
        let job = show_job(2, &[&[2, 3]], &[&only]);
        assert_eq!(
            told(NotifyEvent::Filed, &job),
            format!("The Office: season 2, episodes 2 to 3 are in the library, 1 file under {SHOW_FOLDER}")
        );
        let job = show_job(0, &[&[2]], &[&only]);
        assert_eq!(
            told(NotifyEvent::Filed, &job),
            format!("The Office: specials, episode 2 is in the library, 1 file under {SHOW_FOLDER}")
        );
        // Two seasons with one episode each are more than one.
        let mut job = show_job(1, &[&[1], &[1]], &[&only, "x/Season 02/b.mkv"]);
        let second = Episode { season: Some(2), episodes: vec![1], name: None };
        job.plan.as_mut().unwrap().titles[1].role = PlannedRole::Episode(second);
        assert_eq!(
            told(NotifyEvent::Filed, &job),
            format!(
                "The Office: season 1, episode 1; season 2, episode 1 are in the library, 2 files under {SHOW_FOLDER}"
            )
        );
    }

    /// A TV disc whose first title is not wanted (a play-all title, never filed): the folder is that of the first
    /// title that has a filed path.
    #[test]
    fn a_filed_show_skips_a_first_title_not_filed() {
        let first = format!("{SHOW_FOLDER}/Season 01/The Office (2005) - S01E01 - First.mkv");
        let second = format!("{SHOW_FOLDER}/Season 01/The Office (2005) - S01E02 - Second.mkv");
        let mut job = show_job(1, &[&[9], &[1], &[2]], &["x/play-all.mkv", &first, &second]);
        job.plan.as_mut().unwrap().titles[0].role = PlannedRole::NotWanted;
        job.titles[0].filed = None;
        assert_eq!(
            told(NotifyEvent::Filed, &job),
            format!("The Office: season 1, episodes 1 to 2 are in the library, 2 files under {SHOW_FOLDER}")
        );
    }

    #[test]
    fn each_review_reason_has_its_sentence() {
        use ReviewReason as R;
        let rows = [
            (R::IdentityUnknown, "I could not tell which film or show this is."),
            (R::IdentityAmbiguous, "I am not sure which film or show this is."),
            (R::FolderFound, "Your library already has a folder that looks like this one."),
            (R::TitleAmbiguous, "I could not tell which title on the disc is the film."),
            (R::FilmTooShort, "The disc holds far less of the film than it should."),
            (R::MultipleFeatures, "More than one title on the disc could be the film."),
            (R::UnnamedCut, "The disc holds another cut of the film, and I need its name."),
            (R::TvUnmapped, "I need to know which season and episodes these are."),
            (R::EpisodeUnlisted, "TMDb does not list one of the episode numbers."),
            (R::EpisodeMisnumbered, "An episode's name does not fit its number."),
            (R::EpisodeLengthOff, "An episode is much shorter or longer than TMDb says."),
            (R::OriginalLanguageMissing, "No sound track is in the original language."),
            (R::NoWantedAudio, "No sound track is in a language you want."),
            (R::AudioReferenceUnclear, "I could not tell which sound track is the main one."),
            (R::CommentaryDetected, "One sound track may be a commentary."),
            (R::SubtitleAmbiguous, "Two English subtitle tracks differ, and I could not tell which one is right."),
            (R::RememberedStreamsDiffer, "The tracks are not the ones you answered for last time."),
            (R::PathCollision, "The place where a file would go is already taken."),
            (R::CopyHashErrors, "Parts of the disc's copy are damaged."),
            (R::VerifyFailed, "The ripped file failed its checks twice."),
            (R::ReadErrors, "The drive could not read parts of the disc."),
        ];
        assert_eq!(rows.map(|(reason, _)| reason), ReviewReason::ALL);
        for (reason, sentence) in rows {
            let text = format!("Casablanca: {sentence} Answer with: lazymkvctl review abc-1");
            assert_eq!(told(held(&[reason]), &film_job()), text, "{reason:?}");
        }
    }

    /// A decided title that is held for `reviews`. The passes `missing` were due and have no result, and `found` is
    /// what the rules doubt about its sound.
    fn held_title(reviews: &[ReviewReason], missing: &[Pass], found: &[ReviewReason]) -> TitleRecord {
        let missing: Vec<Value> = missing.iter().map(|pass| json!({"pass": pass, "streams": [1, 2]})).collect();
        let decision = json!({
            "title_key": "t00-00800",
            "audio": {"kept": [], "dropped": [], "notes": [], "reviews": found, "confidence": 1.0},
            "subtitles": {
                "kept": [], "dropped": [], "set_aside": [], "full": [], "groups": [], "pairs": [],
                "case": "ambiguous", "confidence": 1.0, "notes": [], "reviews": [],
            },
            "layout": {"tracks": [], "chapters_kept": true}, "missing": missing,
            "confidences": {"identity": 1.0, "title": 1.0, "track": 1.0},
            "reviews": reviews, "notes": [], "read_errors": [], "disposition": "needs_review",
        });
        TitleRecord { decision: Some(serde_json::from_value(decision).unwrap()), ..title_record(0, None) }
    }

    /// What the message says of `reason` for a job with these titles.
    fn said_of(reason: ReviewReason, titles: Vec<TitleRecord>) -> String {
        let text = told(held(&[reason]), &JobRecord { titles, ..film_job() });
        let said = text.strip_prefix("Casablanca: ").and_then(|text| text.split(" Answer with: ").next());
        said.unwrap().to_string()
    }

    /// KP4-E27: only a comparison can find that two tracks differ.
    #[test]
    fn subtitles_that_nobody_compared_have_a_sentence_of_their_own() {
        let reason = ReviewReason::SubtitleAmbiguous;
        let differ = "Two English subtitle tracks differ, and I could not tell which one is right.";
        let title = |missing: &[Pass]| held_title(&[reason], missing, &[]);
        let missing = || title(&[Pass::Subtitles]);
        let not_compared = "The English subtitle tracks were not compared, so I could not tell which one is right.";
        assert_eq!(said_of(reason, vec![missing()]), not_compared);
        // A title that is held for something else changes nothing.
        let other = held_title(&[ReviewReason::CommentaryDetected], &[], &[]);
        assert_eq!(said_of(reason, vec![other, missing()]), not_compared);
        // Where the subtitles of a title were compared, that is what the message is about.
        assert_eq!(said_of(reason, vec![title(&[])]), differ);
        assert_eq!(said_of(reason, vec![title(&[Pass::Levels])]), differ);
        assert_eq!(said_of(reason, vec![missing(), title(&[])]), differ);
    }

    /// KP4-E27: without the levels or the checksums nobody looked for the main track, or for one that is there twice.
    #[test]
    fn sound_tracks_that_nobody_compared_have_a_sentence_of_their_own() {
        let reason = ReviewReason::AudioReferenceUnclear;
        let unclear = "I could not tell which sound track is the main one.";
        let title = |missing: &[Pass], found: &[ReviewReason]| held_title(&[reason], missing, found);
        let not_compared = "The sound tracks were not compared, so I am not sure which ones to keep.";
        for missing in [&[Pass::Levels][..], &[Pass::Checksums], &[Pass::Levels, Pass::Checksums]] {
            assert_eq!(said_of(reason, vec![title(missing, &[])]), not_compared, "{missing:?}");
            // What was found, or what the menu says, comes first.
            assert_eq!(said_of(reason, vec![title(missing, &[reason])]), unclear, "{missing:?}");
            assert_eq!(said_of(reason, vec![title(missing, &[]), title(&[], &[reason])]), unclear, "{missing:?}");
        }
        assert_eq!(said_of(reason, vec![title(&[], &[reason])]), unclear);
    }

    #[test]
    fn a_film_too_short_says_how_much_of_it_the_disc_holds() {
        let line = "This disc holds 1 h 46 min of a film that runs 2 h 59 min. It may be one of two discs.";
        let record = film_job();
        let about = About { short_film: Some(line), ..in_d(&record) };
        assert_eq!(
            message(&held(&[ReviewReason::FilmTooShort]), &about),
            format!("Casablanca: {line} Answer with: lazymkvctl review abc-1")
        );
    }

    /// LF-R6: that the library already has a folder is not what holds a job whose own folder is gone, whether other
    /// folders look like the work or not.
    #[test]
    fn a_library_folder_that_is_gone_is_said_to_be_gone() {
        let record = film_job();
        let folder = |folder_gone| {
            message(&held(&[ReviewReason::FolderFound]), &About { folder_gone, ..in_d(&record) })
        };
        let answer = "Answer with: lazymkvctl review abc-1";
        let gone = "The folder this belongs in is not in your library any more.";
        assert_eq!(folder(true), format!("Casablanca: {gone} {answer}"));
        let there = "Your library already has a folder that looks like this one.";
        assert_eq!(folder(false), format!("Casablanca: {there} {answer}"));
    }

    #[test]
    fn three_reasons_say_two_and_count_the_rest() {
        use ReviewReason as R;
        // The first two in the order of the review reasons, whatever the order of the event's.
        assert_eq!(
            told(held(&[R::ReadErrors, R::TvUnmapped, R::IdentityAmbiguous]), &film_job()),
            "Casablanca: I am not sure which film or show this is. I need to know which season and episodes these are. \
             There is 1 more question. Answer with: lazymkvctl review abc-1"
        );
        assert_eq!(
            told(held(&[R::UnnamedCut, R::NoWantedAudio, R::VerifyFailed, R::ReadErrors]), &film_job()),
            "Casablanca: The disc holds another cut of the film, and I need its name. No sound track is in a language \
             you want. There are 2 more questions. Answer with: lazymkvctl review abc-1"
        );
    }

    #[test]
    fn a_hold_with_no_reason_says_so() {
        assert_eq!(
            told(held(&[]), &film_job()),
            "Casablanca: I am not sure enough to file this by myself. Answer with: lazymkvctl review abc-1"
        );
    }

    #[test]
    fn the_first_words_are_the_title_the_discs_name_or_the_drive() {
        let done = |record: Option<&JobRecord>, disc_name: Option<&str>, drive: &str| {
            let about = About { record, disc_name, drive: Some(drive), ..About::default() };
            message(&NotifyEvent::Resumed, &about)
        };
        // A sure identity: the title, whatever the disc is called.
        let sure = film_job();
        assert_eq!(done(Some(&sure), Some("PANS_LABYRINTH"), "D:"), "Casablanca: I am going on again.");
        // An identity in doubt: the disc's own name.
        for reason in [ReviewReason::IdentityUnknown, ReviewReason::IdentityAmbiguous] {
            let mut doubted = film_job();
            doubted.plan.as_mut().unwrap().reviews = vec![reason];
            assert_eq!(
                done(Some(&doubted), Some("PANS_LABYRINTH"), "D:"),
                "The disc \"PANS LABYRINTH\": I am going on again."
            );
        }
        // No plan yet.
        let mut unplanned = with_state(film_job(), State::Fingerprinted);
        unplanned.plan = None;
        assert_eq!(
            done(Some(&unplanned), Some("PANS_LABYRINTH"), "D:"),
            "The disc \"PANS LABYRINTH\": I am going on again."
        );
        // A generic name, or none: the drive, without its colon.
        for name in [Some("LOGICAL_VOLUME_ID"), None] {
            assert_eq!(done(Some(&unplanned), name, "D:"), "The disc in drive D: I am going on again.");
        }
        assert_eq!(done(None, None, "tok0"), "The disc in drive tok0: I am going on again.");
    }

    #[test]
    fn a_disc_with_no_job_says_why_none_started() {
        let failure = |kind, sentence: &str| ArrivalFailure { kind, sentence: sentence.to_string() };
        assert_eq!(
            arrival_message("D:", &failure(ArrivalFailureKind::NoFiles, "made-up sentence")),
            "The disc in drive D: the drive shows no files on it. Take it out, clean it and put it in again. Details: \
             made-up sentence"
        );
        assert_eq!(
            arrival_message("D:", &failure(ArrivalFailureKind::Unreadable, "made-up sentence")),
            "The disc in drive D: I could not read its list of files. Take it out, clean it and put it in again. \
             Details: made-up sentence"
        );
        assert_eq!(
            arrival_message("D:", &failure(ArrivalFailureKind::NotAFilmDisc, "made-up sentence")),
            "The disc in drive D: this is no Blu-ray or DVD film disc, so I leave it alone."
        );
    }

    /// R36: a filed job is named by its plan's title, also while the plan still holds a doubt the owner approved.
    #[test]
    fn a_filed_job_is_named_by_its_title_also_after_an_approved_doubt() {
        for reason in [ReviewReason::IdentityUnknown, ReviewReason::IdentityAmbiguous] {
            let mut film = film_job();
            film.plan.as_mut().unwrap().reviews = vec![reason];
            let about = About { disc_name: Some("PANS_LABYRINTH"), ..in_d(&film) };
            assert_eq!(message(&NotifyEvent::Filed, &about), "Casablanca: it is in the library.", "{reason:?}");
        }
    }

    /// R41: a job named by its drive says that its disc was in it once it is past the disc phase: in the file phase,
    /// held or filed, and in a wait or a failure of the file phase. The state decides this, not the event.
    #[test]
    fn a_disc_past_the_disc_phase_was_in_its_drive() {
        let mut untitled = film_job();
        untitled.plan.as_mut().unwrap().identity.title = None;
        // The six waits and a failure that started in `state`.
        let stopped = |state: State| {
            let at = || Box::new(state.clone());
            [
                State::AwaitingShare { return_to: at() },
                State::AwaitingSpace { return_to: at() },
                State::AwaitingMakeMkv { return_to: at() },
                State::AwaitingNetwork { return_to: at() },
                State::AwaitingLookup { return_to: at() },
                State::AwaitingTool { return_to: at() },
                State::Failed { class: FailureClass::Unknown, from: at() },
            ]
        };
        let mut was_in = vec![
            State::Ejected { after_copy: false },
            State::Extracting,
            State::Inspecting,
            State::Decided { approved: None },
            State::Remuxing,
            State::Verified,
            State::Filed,
            State::NeedsReview { held: Held::DispositionGate },
        ];
        was_in.extend(stopped(State::Inspecting));
        let mut is_in = vec![
            State::Detected,
            State::Fingerprinted,
            State::Scanned,
            State::Planned { mode: Mode::Direct },
            State::Ripping,
            State::Copying,
            State::RipVerified { after_copy: false },
        ];
        is_in.extend(stopped(State::Ripping));
        for (states, words) in [(was_in, "The disc that was in drive D: "), (is_in, "The disc in drive D: ")] {
            for state in states {
                untitled.state = state.clone();
                for event in [NotifyEvent::Resumed, held(&[ReviewReason::IdentityUnknown]), NotifyEvent::Filed] {
                    let text = told(event, &untitled);
                    assert!(text.starts_with(words), "{state:?}: {text}");
                }
                // These two are about a disc that is in the drive as they are sent, whatever the job's state.
                for event in [NotifyEvent::EjectFailed, NotifyEvent::AlreadyRipped] {
                    let text = told(event, &untitled);
                    assert!(text.starts_with("The disc in drive D: "), "{state:?}: {text}");
                }
            }
        }
        // The disc's own name stays as it is.
        untitled.state = State::Filed;
        let about = About { disc_name: Some("PANS_LABYRINTH"), ..in_d(&untitled) };
        assert_eq!(message(&NotifyEvent::Filed, &about), "The disc \"PANS LABYRINTH\": it is in the library.");
    }

    /// A job of the disc phase that may go on while its disc is out asks for the disc.
    #[test]
    fn a_job_that_may_go_on_without_its_disc_asks_for_it() {
        let said = |state: State, disc_out: bool| {
            let record = with_state(film_job(), state);
            message(&NotifyEvent::Resumed, &About { disc_out, ..in_d(&record) })
        };
        for state in [State::Fingerprinted, State::Ripping, State::Copying] {
            assert_eq!(said(state.clone(), true), "Casablanca: I can go on. Put the disc in again.", "{state:?}");
            assert_eq!(said(state.clone(), false), "Casablanca: I am going on again.", "{state:?}");
        }
        // The file phase needs no disc.
        assert_eq!(said(State::Inspecting, true), "Casablanca: I am going on again.");
    }

    /// A step of the disc phase runs again only with the disc in the drive, so a failed one says so.
    #[test]
    fn a_retry_of_a_disc_phase_step_says_that_it_needs_the_disc() {
        let class = FailureClass::Unknown;
        let failure = |from: State, why: &str| {
            let state = State::Failed { class, from: Box::new(from) };
            told(failed(class), &with_message(with_state(film_job(), state), why))
        };
        for from in [State::Fingerprinted, State::Ripping] {
            assert_eq!(
                failure(from.clone(), "made-up sentence"),
                "Casablanca: something went wrong, and this disc is not filed. To try again, with the disc in the \
                 drive: lazymkvctl retry abc-1. Details: made-up sentence",
                "{from:?}"
            );
            assert_eq!(
                failure(from.clone(), CANCELLED),
                "Casablanca: stopped, as you asked. To start it again, with the disc in the drive: lazymkvctl retry \
                 abc-1",
                "{from:?}"
            );
        }
        assert_eq!(
            failure(State::Inspecting, "made-up sentence"),
            "Casablanca: something went wrong, and this disc is not filed. To try again: lazymkvctl retry abc-1. \
             Details: made-up sentence"
        );
        assert_eq!(
            failure(State::Remuxing, CANCELLED),
            "Casablanca: stopped, as you asked. To start it again: lazymkvctl retry abc-1"
        );
    }

    /// A copy starts from its beginning, so a read error in it does not say that the job goes on where it stopped.
    #[test]
    fn a_read_error_in_a_copy_tries_again() {
        let class = FailureClass::MediaReadError;
        for (from, then) in [(State::Copying, "I try again"), (State::Ripping, "I go on where I stopped")] {
            let record = with_state(film_job(), State::Failed { class, from: Box::new(from) });
            assert_eq!(
                told(failed(class), &record),
                format!(
                    "Casablanca: the drive could not read the whole disc. Clean the disc and put it in again, and \
                     {then}. If that does not help, try the other drive."
                )
            );
        }
    }

    /// PU5-R11: a disc that came out with a title unread. The details are the record's message, which names the title
    /// and what is kept. When the drive did not let the disc go, `eject_failed` does not say that the disc is done.
    #[test]
    fn a_disc_with_an_unread_title_names_it_and_is_not_said_to_be_done() {
        let mut record = show_job(1, &[&[1], &[2, 3], &[4]], &["", "", ""]);
        record.titles[0].verified = false;
        record.titles[0].read_failures = 2;
        let class = FailureClass::MediaReadError;
        for ejected in [true, false] {
            let details = unfinished_text(&record, ejected).unwrap();
            assert!(details.starts_with("title 0 (season 1 episode 1, "), "{details}");
            assert!(details.contains(" could not be read; 2 of 3 titles are kept; the disc "), "{details}");
            let from = Box::new(State::Ripping);
            let job = with_state(with_message(record.clone(), &details), State::Failed { class, from });
            assert_eq!(
                told(failed(class), &job),
                format!(
                    "The Office: the drive could not read the whole disc. Clean the disc and put it in again, and I go \
                     on where I stopped. If that does not help, try the other drive. Details: {details}"
                )
            );
            assert_eq!(
                told(NotifyEvent::EjectFailed, &job),
                "The Office: the drive did not let the disc go. Take it out by hand."
            );
        }
    }

    /// A job held with no review reason because no library folder for its kind is set says so, and names the review
    /// that files it, whether the folder is set by now or not.
    #[test]
    fn a_hold_for_want_of_a_library_folder_says_which_is_not_set() {
        let record = film_job();
        for (kind, folder) in [(Kind::Tv, "shows"), (Kind::Movie, "films")] {
            let missing = |set_now: bool| About { no_folder: Some(NoFolder { kind, set_now }), ..in_d(&record) };
            assert_eq!(
                message(&held(&[]), &missing(false)),
                format!(
                    "Casablanca: no folder for {folder} is set, so I could not file it. Set one, then: lazymkvctl \
                     review abc-1"
                )
            );
            assert_eq!(
                message(&held(&[]), &missing(true)),
                format!(
                    "Casablanca: no folder for {folder} was set when this disc came in. One is set now, so this files \
                     it: lazymkvctl review abc-1"
                )
            );
        }
    }

    /// A hold with a reason says the reason first. It names the folder only while none is set, since an approval takes
    /// one that is, and not while the title is in doubt, since the answer may make the film a show.
    #[test]
    fn a_hold_with_a_reason_names_the_missing_library_folder_too() {
        let record = film_job();
        for (kind, folder) in [(Kind::Tv, "shows"), (Kind::Movie, "films")] {
            let missing = |set_now: bool| About { no_folder: Some(NoFolder { kind, set_now }), ..in_d(&record) };
            assert_eq!(
                message(&held(&[ReviewReason::CommentaryDetected]), &missing(false)),
                format!(
                    "Casablanca: One sound track may be a commentary. No folder for {folder} is set either, so set one \
                     first. Answer with: lazymkvctl review abc-1"
                )
            );
            assert_eq!(
                message(&held(&[ReviewReason::CommentaryDetected]), &missing(true)),
                "Casablanca: One sound track may be a commentary. Answer with: lazymkvctl review abc-1"
            );
            let mut doubtful = film_job();
            doubtful.plan.as_mut().unwrap().reviews = vec![ReviewReason::IdentityAmbiguous];
            let about = About { no_folder: Some(NoFolder { kind, set_now: false }), ..in_d(&doubtful) };
            let told = message(&held(&[ReviewReason::IdentityAmbiguous]), &about);
            assert!(!told.contains("folder"), "{told}");
        }
    }

    /// A lookup that waits because TMDb has no token it takes says how to set one.
    #[test]
    fn a_wait_for_want_of_a_working_token_says_how_to_set_one() {
        for reason in [PendingReason::NoToken, PendingReason::TokenRefused] {
            let why = format!("dischash: HTTP 500; search: {}", reason_text(&reason));
            let record = with_message(film_job(), &why);
            assert_eq!(
                told(waiting(WaitReason::Lookup), &record),
                format!(
                    "Casablanca: I need a working TMDb token. On the ripping PC: lazymkvctl secret set tmdb_token. I \
                     go on by myself within an hour after that. Details: {why}"
                )
            );
            // Another wait keeps its words whatever its details say.
            let other = told(waiting(WaitReason::Network), &record);
            assert!(other.starts_with("Casablanca: MakeMKV needs the internet"), "{other}");
        }
    }

    /// A film with more than one filed title names their number and the first one's folder.
    #[test]
    fn a_filed_film_of_two_files_names_the_folder() {
        let folder = "M:/Movies/Casablanca (1942)";
        let first = format!("{folder}/Casablanca (1942).mkv");
        let second = format!("{folder}/Casablanca (1942) - Second.mkv");
        let mut film = film_job();
        film.titles = vec![title_record(0, Some(&first)), title_record(1, Some(&second))];
        assert_eq!(
            told(NotifyEvent::Filed, &film),
            format!("Casablanca: it is in the library, 2 files under {folder}")
        );
    }

    /// The what-to-keep design, part 9.5: the extras are counted apart, and one that was left out is not counted. The
    /// file or the folder that the message names is the film's or the show's, also when an extra stands before it.
    #[test]
    fn filed_extras_are_counted_apart() {
        let with_extras = |mut job: JobRecord, extras: usize| {
            let plan = job.plan.as_mut().unwrap();
            for number in 0..3 {
                let filed = (number < extras).then_some("x/Trailers/a.mkv");
                let record = title_record(job.titles.len(), filed);
                let mut extra = plan.titles[0].clone();
                extra.key = record.key.clone();
                extra.role = PlannedRole::Extra { kind: ExtraKind::Trailer, name: None };
                plan.titles.push(extra);
                job.titles.push(record);
            }
            job.titles.rotate_right(3);
            told(NotifyEvent::Filed, &job)
        };
        let folder = "M:/Movies/Casablanca (1942)";
        let (first, second) = (format!("{folder}/Casablanca (1942).mkv"), format!("{folder}/Second.mkv"));
        let mut film = film_job();
        film.plan.as_mut().unwrap().titles.truncate(1);
        film.titles = vec![title_record(0, Some(&first))];
        film.plan.as_mut().unwrap().titles[0].key = film.titles[0].key.clone();
        for (extras, words) in [(0, ""), (1, ", with 1 extra"), (3, ", with 3 extras")] {
            let said = format!("Casablanca: it is in the library{words}. The file is {first}");
            assert_eq!(with_extras(film.clone(), extras), said);
        }
        let mut main = film.plan.as_ref().unwrap().titles[0].clone();
        main.key = title_record(1, None).key;
        film.plan.as_mut().unwrap().titles.push(main);
        film.titles.push(title_record(1, Some(&second)));
        let said = format!("Casablanca: it is in the library, 2 files under {folder}, with 3 extras");
        assert_eq!(with_extras(film, 3), said);
        let episode = format!("{SHOW_FOLDER}/Season 02/The Office (2005) - S02E01 - First.mkv");
        let show = show_job(2, &[&[1], &[2]], &[&episode, "x/Season 02/b.mkv"]);
        let said = "season 2, episodes 1 to 2 are in the library, 2 files under";
        assert_eq!(with_extras(show, 3), format!("The Office: {said} {SHOW_FOLDER}, with 3 extras"));
    }

    /// R38: a job with a filed title was filed before, so a failure does not say that its disc is not filed.
    #[test]
    fn a_failure_with_a_filed_title_does_not_say_that_the_disc_is_not_filed() {
        let mut film = film_job();
        let path = "M:/Movies/Casablanca (1942)/Casablanca (1942).mkv";
        film.titles = vec![title_record(0, None), title_record(1, Some(path))];
        let again = "Casablanca: something went wrong. To try again: lazymkvctl retry abc-1.";
        let class = FailureClass::Unknown.as_str();
        assert_eq!(told(failed(FailureClass::Unknown), &film), format!("{again} Details: class {class}"));
        let record = with_message(film.clone(), "made-up sentence");
        assert_eq!(told(failed(FailureClass::Unknown), &record), format!("{again} Details: made-up sentence"));
        // A title with no filed path is no filed disc.
        film.titles = vec![title_record(0, None)];
        assert_eq!(
            told(failed(FailureClass::Unknown), &film),
            format!(
                "Casablanca: something went wrong, and this disc is not filed. To try again: lazymkvctl retry abc-1. \
                 Details: class {class}"
            )
        );
    }

    #[test]
    fn a_job_that_works_or_is_done_has_no_event() {
        let working = [
            State::Detected, State::Fingerprinted, State::Scanned, State::Planned { mode: Mode::Direct },
            State::Ripping, State::Copying, State::RipVerified { after_copy: true },
            State::Ejected { after_copy: true }, State::Extracting, State::Inspecting,
            State::Decided { approved: None }, State::Remuxing, State::Verified, State::Filed, State::Discarded,
        ];
        for state in working {
            assert_eq!(event_of(&state, &film_job()), None, "{state:?}");
        }
    }

    /// A copy always goes to review, so its hold has a reason also when nothing gave one. At the gate only a title that
    /// has a decision counts, so not one that an answer left out.
    #[test]
    fn a_holds_reasons_depend_on_where_the_job_is_held() {
        let after_copy = State::NeedsReview { held: Held::AfterCopy };
        let gate = State::NeedsReview { held: Held::DispositionGate };
        let mut record = film_job();
        assert_eq!(event_of(&after_copy, &record), Some(held(&[ReviewReason::TitleAmbiguous])));
        assert_eq!(event_of(&gate, &record), Some(held(&[])));
        record.titles = vec![TitleRecord { rip_reviews: vec![ReviewReason::CopyHashErrors], ..title_record(0, None) }];
        assert_eq!(event_of(&after_copy, &record), Some(held(&[ReviewReason::CopyHashErrors])));
        assert_eq!(event_of(&gate, &record), Some(held(&[])));
    }

    /// The message of `lazymkvctl test-message` is about no job and no drive, so it has no first words.
    #[test]
    fn the_test_message_has_no_first_words() {
        assert_eq!(
            message(&NotifyEvent::Test, &About::default()),
            "This is a test message from lazymkv. If you can read it, messages reach you here."
        );
    }

    /// What a user is told after an update that added a question is about no disc, so it has no first words.
    #[test]
    fn the_message_about_a_new_question_has_no_first_words() {
        for (news, text) in [
            (
                News::Extras,
                "lazymkv can now keep the extras of a disc: making-of movies, trailers, deleted scenes. Until you say \
                 what you want, they are left out as before. Answer with lazymkvctl keep ask.",
            ),
            (
                News::ExtrasByEverything,
                "lazymkv can now keep the extras of a disc. You chose to keep everything, so it keeps them from now \
                 on, each as a file of its own. Copying a disc takes longer.",
            ),
        ] {
            let about = About { news: Some(news), ..About::default() };
            assert_eq!(message(&NotifyEvent::NewQuestion, &about), text);
        }
    }

    /// The message after a crash (the installer's watcher, task 3) is about no job and no drive, so it stands alone.
    #[test]
    fn the_message_after_a_crash_has_no_first_words() {
        assert_eq!(
            message(&NotifyEvent::EngineRestarted, &About::default()),
            "lazymkv stopped by itself and was started again. A disc in work repeats the step it was at. If this \
             happens often, please report it."
        );
    }

    #[test]
    fn the_message_about_a_new_version_names_both_and_no_disc() {
        assert_eq!(
            new_version("0.2.0", "0.1.0"),
            "lazymkv 0.2.0 is out. You have 0.1.0. You can download it from the lazymkv page on GitHub. Nothing is \
             installed by itself."
        );
        let event = NotifyEvent::NewVersion { version: "0.2.0".to_string() };
        assert_eq!(message(&event, &About::default()), new_version("0.2.0", lazymkv_core::VERSION));
    }

    /// The message about the folders of `rows`, which has no first words.
    fn closed(rows: &[SelfTestCheck]) -> String {
        let folders = rows.iter().map(|row| row.name.clone()).collect();
        message(&NotifyEvent::FoldersClosed { folders }, &About { folders: rows, ..About::default() })
    }

    const FOLDERS: [&str; 3] = ["movies_root", "tv_root", "staging_root"];

    #[test]
    fn a_message_about_closed_folders_names_each_folder() {
        let asks = "This folder asks for a name and a password.";
        for (rows, said) in [
            (&[0][..], "lazymkv can't use the folder for movies."),
            (&[1], "lazymkv can't use the folder for TV shows."),
            (&[2], "lazymkv can't use the folder for work in progress."),
            (&[0, 1], "lazymkv can't use the folders for movies and TV shows."),
            (&[0, 2], "lazymkv can't use the folders for movies and work in progress."),
            (&[1, 2], "lazymkv can't use the folders for TV shows and work in progress."),
            (&[0, 1, 2], "lazymkv can't use the folders for movies, TV shows and work in progress."),
        ] {
            let row = |at: &usize| check(FOLDERS[*at], CheckCode::AsksLogin, "the engine's own text".to_string());
            let rows: Vec<SelfTestCheck> = rows.iter().map(row).collect();
            assert_eq!(closed(&rows), format!("{said} {asks}"));
        }
    }

    /// Each reason comes once, in the order of the folders, also when two folders with one reason stand apart.
    #[test]
    fn a_message_about_folders_on_two_computers_names_both() {
        let row = |at: usize, host: &str| SelfTestCheck {
            host: Some(host.to_string()),
            ..check(FOLDERS[at], CheckCode::NoAnswer, "the engine's own text".to_string())
        };
        let computers = "The computer homeserver does not answer. Is it switched on? \
                         The computer attic does not answer. Is it switched on?";
        assert_eq!(
            closed(&[row(0, "homeserver"), row(1, "attic")]),
            format!("lazymkv can't use the folders for movies and TV shows. {computers}")
        );
        assert_eq!(
            closed(&[row(0, "homeserver"), row(1, "attic"), row(2, "homeserver")]),
            format!("lazymkv can't use the folders for movies, TV shows and work in progress. {computers}")
        );
    }

    /// The row of the folder `FOLDERS[at]`, as a check of `root` makes it.
    fn closed_row(at: usize, root: &str, code: CheckCode) -> SelfTestCheck {
        folder_row(&FakeShares::new(), FOLDERS[at], root, code, "the engine's own text".to_string())
    }

    const ENTER: &str = "Enter them on the ripping PC, in a Command Prompt that is not opened as administrator: \
                         lazymkvctl share-login";
    const ASKS: &str = "homeserver asks for a name and a password.";
    const REFUSED: &str = "did not accept the name and password that lazymkv has.";

    /// The message can be read far from the ripping PC, so it names the computer, and it says where the login goes.
    #[test]
    fn a_message_about_a_closed_folder_says_what_to_do_about_a_login() {
        let share = r"\\homeserver\media";
        for (code, said) in [
            (CheckCode::AsksLogin, format!("{ASKS} {ENTER} {share}")),
            (CheckCode::LoginRefused, format!("homeserver {REFUSED} {ENTER} {share}")),
            // No login helps here.
            (CheckCode::OtherLogin,
                "Windows is already connected to homeserver under another name. Restart the ripping PC.".to_string()),
            (CheckCode::LoginBlocked,
                "homeserver knows the name that lazymkv has, but its account can't be used now. It may be locked, \
                 switched off, or in need of a new password. Look at it on that computer.".to_string()),
            (CheckCode::NoAccess,
                "homeserver knows the name that lazymkv has, but does not let it open this folder. On that computer, \
                 let the account in.".to_string()),
        ] {
            let row = closed_row(0, r"\\homeserver\media\Movies", code);
            assert_eq!(closed(&[row.clone()]), format!("lazymkv can't use the folder for movies. {said}"));
            // Without the computer's name there is only what the self-test says.
            let unnamed = SelfTestCheck { host: None, ..row };
            let sentence = check_text(&unnamed);
            let full_stop = if sentence.ends_with('.') { "" } else { "." };
            let said = format!("lazymkv can't use the folder for movies. {sentence}{full_stop}");
            assert_eq!(closed(&[unnamed]), said, "{code:?}");
        }
    }

    /// One login opens every folder of its share, and a login's command is the last thing said.
    #[test]
    fn a_message_about_closed_folders_has_one_command_for_each_share() {
        let (asks, refused) = (CheckCode::AsksLogin, CheckCode::LoginRefused);
        let movies = closed_row(0, r"\\homeserver\media\Movies", asks);
        let (media, attic) = (r"\\homeserver\media", r"\\attic\shows");
        for (rows, said) in [
            (vec![movies.clone(), closed_row(1, "//homeserver/media/Shows", asks)], format!("{ASKS} {ENTER} {media}")),
            // Windows takes both names for one share.
            (vec![movies.clone(), closed_row(1, r"\\homeserver\Media\Shows", refused)],
                format!("{ASKS} homeserver {REFUSED} {ENTER} {media}")),
            (vec![movies.clone(), closed_row(1, attic, refused)],
                format!("{ASKS} attic {REFUSED} {ENTER} {media} and lazymkvctl share-login {attic}")),
            // Whatever else is wrong stands before the command, in whatever order the folders come.
            (vec![movies.clone(), closed_row(1, attic, CheckCode::NoAnswer)],
                format!("{ASKS} The computer attic does not answer. Is it switched on? {ENTER} {media}")),
            (vec![closed_row(0, attic, CheckCode::Failed), closed_row(1, r"\\homeserver\media\Shows", asks)],
                format!("{ASKS} lazymkv could not check this folder. Details: the engine's own text. {ENTER} {media}")),
        ] {
            assert_eq!(closed(&rows), format!("lazymkv can't use the folders for movies and TV shows. {said}"));
        }
        // A Command Prompt would end the command at a space or a `&`, and swallow a `^`.
        for share in [r"\\homeserver\my media", r"\\homeserver\Movies&TV", r"\\homeserver\a^b"] {
            let text = closed(&[closed_row(0, &format!(r"{share}\Movies"), asks)]);
            assert!(text.ends_with(&format!("lazymkvctl share-login \"{share}\"")), "{text}");
        }
    }

    /// Windows' own text for a folder that could not be checked, such as a full share, is told as details, after the
    /// sentences. It has no full stop and gets one.
    #[test]
    fn a_folder_that_could_not_be_checked_has_details() {
        let row = |at: usize, code: CheckCode, detail: &str| check(FOLDERS[at], code, detail.to_string());
        let full = r"\\homeserver\media\Movies: There is not enough space on the disk. (os error 112)";
        assert_eq!(
            closed(&[row(0, CheckCode::Failed, full)]),
            format!("lazymkv can't use the folder for movies. lazymkv could not check this folder. Details: {full}.")
        );
        let texts = [("it broke", "it broke."), ("It broke.", "It broke."), ("Why?", "Why?"), ("No!", "No!")];
        for (detail, said) in texts {
            assert_eq!(
                closed(&[row(0, CheckCode::Failed, detail), row(1, CheckCode::Missing, "the engine's own text")]),
                format!("lazymkv can't use the folders for movies and TV shows. This folder does not exist. Choose \
                         another one, or make it first. lazymkv could not check this folder. Details: {said}")
            );
        }
        // Any other row without a sentence shows the engine's own text as it is.
        assert_eq!(
            closed(&[row(0, CheckCode::LoginRefused, "it broke")]),
            "lazymkv can't use the folder for movies. it broke."
        );
        assert_eq!(
            closed(&[row(2, CheckCode::NoWrite, "the engine's own text")]),
            "lazymkv can't use the folder for work in progress. lazymkv can open this folder but can't save in it. On \
             the computer that holds the folder, let your account change files there. Then check again."
        );
    }

    /// No message shows a name from the code before its details.
    #[test]
    fn every_event_reason_class_and_wait_has_words() {
        let mut events = vec![
            NotifyEvent::DiscDone,
            NotifyEvent::AlreadyRipped,
            NotifyEvent::Filed,
            NotifyEvent::Resumed,
            NotifyEvent::EjectFailed,
            held(&[]),
        ];
        events.extend(ReviewReason::ALL.map(|reason| held(&[reason])));
        events.extend(FailureClass::ALL.map(failed));
        events.extend(WaitReason::ALL.map(waiting));
        let detailed = with_message(film_job(), "made-up sentence");
        for record in [film_job(), detailed] {
            for event in &events {
                let text = told(event.clone(), &record);
                let words = text.split(" Details: ").next().unwrap_or_default();
                let after = words.strip_prefix("Casablanca: ").unwrap_or_default();
                assert!(!after.is_empty() && !words.contains('_'), "{event:?}: {text}");
            }
        }
    }
}
