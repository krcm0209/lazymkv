//! What becomes of a file that is in the way, and of a copy that may be damaged (the review page's design, parts 6.7
//! and 6.8). Either answer can cost a file, so nothing is chosen before the user chooses it.

use lazymkv_core::review_doc::{shown_text, DocTitle, FileThere, Item, ReviewDoc};
use lazymkv_core::review_flow::{Does, Question};
use lazymkv_core::review_words::{self, Said};

use super::{does, group, play, problem, under_the_sign, video_with_length, your_answer, Asked, Group, View};
use crate::checks::room;
use crate::times::kept_together;
use crate::words::{filled, review as text};

/// The question about the file that has the name already.
pub(super) fn in_the_way(view: &View, question: &Question) -> Asked {
    let said = under_the_sign(&review_words::says(view.flow, question), &[]);
    let open = question.fields.iter().map(|field| {
        let item = item(view.flow.doc(), &field.id);
        let group = group(view, question, field);
        let name = item.and_then(|item| item.path.as_deref()).map(|path| shown_text(review_words::file_name(path)));
        let name = name.filter(|name| !name.is_empty());
        Group {
            head: name.clone(),
            name: name.unwrap_or(group.name),
            about: item.and_then(|item| item.file).map(|file| size_and_date(view, file)).into_iter().collect(),
            ..group
        }
    });
    asked(view, question, said, open.collect())
}

fn item<'a>(doc: &'a ReviewDoc, id: &str) -> Option<&'a Item> {
    doc.titles.iter().flat_map(|title| &title.items).find(|item| item.id == id)
}

/// How large `file` is and when it was last changed. The engine sends 0 for a time that the share does not tell.
fn size_and_date(view: &View, file: FileThere) -> String {
    let size = room(file.bytes);
    let date = Some(file.modified_unix).filter(|unix| *unix > 0).map(|unix| view.clock.date(unix));
    match date.filter(|date| !date.is_empty()) {
        Some(date) => filled(text::FILE_FROM, &[("size", &size), ("date", &kept_together(&date))]),
        None => size,
    }
}

/// The question about a damaged copy. It has one answer for all videos, and each of them can be played before: a
/// single one from beside the answers, several from a row for each.
pub(super) fn damaged(view: &View, question: &Question) -> Asked {
    let titles = question.titles.iter();
    let videos: Vec<&DocTitle> =
        titles.filter_map(|key| view.flow.doc().titles.iter().find(|title| title.key == *key)).collect();
    let rows = if videos.len() > 1 { videos.as_slice() } else { &[] };

    let said = review_words::says(view.flow, question);
    let keys: Vec<&str> = rows.iter().map(|title| title.key.as_str()).collect();
    let mut open: Vec<Group> = rows.iter().map(|title| damaged_video(view, title, &said)).collect();
    open.extend(question.fields.iter().map(|field| {
        let play = if let [only] = videos.as_slice() { play(view, only, &field.id) } else { None };
        Group { play, ..group(view, question, field) }
    }));
    asked(view, question, under_the_sign(&said, &keys), open)
}

/// One of several damaged videos, with what is wrong with it.
fn damaged_video(view: &View, title: &DocTitle, said: &[Said]) -> Group {
    let head = video_with_length(view, title);
    let of_this_one = said.iter().filter(|said| said.title.as_ref() == Some(&title.key));
    Group {
        field: title.key.clone(),
        head: Some(head.clone()),
        name: head,
        about: of_this_one.map(|said| said.text.clone()).collect(),
        room: None,
        lines: Vec::new(),
        play: play(view, title, &title.key),
        answers: Vec::new(),
        text: None,
        // Its answer stands under the last one, but its file can fail to open.
        problem: problem(view, &title.key),
    }
}

fn asked(view: &View, question: &Question, said: Vec<String>, open: Vec<Group>) -> Asked {
    let says = question.fields.iter().filter_map(|field| match does(view, field)? {
        Does::Both => Some(text::BOTH_ARE_KEPT),
        Does::TheNewOne => Some(text::NEW_ONE_IS_KEPT),
        Does::TheOldOne => Some(text::OLD_ONE_IS_KEPT),
        Does::UseAnyway => Some(text::COPY_IS_USED),
        Does::DeleteCopy => Some(text::COPY_IS_DELETED),
        _ => None,
    });
    let your_answer = your_answer(says.map(str::to_string).collect());
    Asked { said, open, folded: None, search: None, foot: Vec::new(), your_answer }
}
