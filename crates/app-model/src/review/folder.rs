//! Which folder of the library the movie goes in (the review page's design, part 6.3).

use lazymkv_core::folders::FolderAnswer;
use lazymkv_core::review_doc::shown_text;
use lazymkv_core::review_flow::{By, Does, Field, Question};
use lazymkv_core::review_words;

use super::{chosen, group, under_the_sign, your_answer, Asked, View};
use crate::words::{filled, review as text};

pub(super) fn asked(view: &View, question: &Question) -> Asked {
    // A show has a window of its own until its questions are on this page.
    let foot = Some(text::FOLDER_REMEMBERED.to_string()).filter(|_| !view.flow.doc().tv);
    Asked {
        said: under_the_sign(&review_words::says(view.flow, question), &[]),
        open: question.fields.iter().map(|field| group(view, question, field)).collect(),
        folded: None,
        search: None,
        foot: foot.into_iter().collect(),
        your_answer: your_answer(question.fields.iter().filter_map(|field| says(view, field)).collect()),
    }
}

/// The folder that is chosen, in a sentence.
fn says(view: &View, field: &Field) -> Option<String> {
    let chosen = chosen(view, field)?;
    match chosen.choice?.does {
        Does::NewFolder => Some(text::GOES_IN_NEW_FOLDER.to_string()),
        Does::LookAgain => Some(text::LOOKS_AGAIN.to_string()),
        _ => {
            // Which folder the word means is the flow's to say, also of one that is only proposed.
            let mut after = view.flow.clone();
            after.answer(&field.id, &chosen.word, By::User).ok()?;
            let Some(FolderAnswer::Use(name)) = after.folder() else { return None };
            Some(filled(text::GOES_IN_FOLDER, &[("folder", &shown_text(&name))]))
        }
    }
}
