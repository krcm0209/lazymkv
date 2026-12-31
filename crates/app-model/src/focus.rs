//! Which parts of the status page can have the focus, and which one has it after the page has changed. A part goes by
//! what it is about and never by where it stands, so the focus stays with a job when an entry above it goes.

use crate::review::{Banner, NextDisc};
use crate::status::{Body, Card, PageButton, Press, Status};

/// A part of the status page that can have the focus. The Tab key stops at buttons only. The others have it when the
/// page gives it to them: when it leads the user there, or when what had it is gone.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// The sign.
    Sign,
    /// The line above the cards that says what happened to a disc ([`Status::banner`]).
    Banner,
    /// The card with this id.
    Card(&'static str),
    /// An entry or a ticket: the id of its card, and its key.
    Item(&'static str, String),
    /// The button for a press, and the card or the item it is in. The press alone would not do: several discs can ask
    /// the same.
    Button(Box<Place>, Press),
}

/// Every part of the page that can have the focus, in the order it is read in.
pub fn places(status: &Status) -> Vec<Place> {
    let mut places = vec![Place::Sign];
    if let Some(Banner { next, .. }) = &status.banner {
        add(&mut places, Place::Banner, next.iter().map(NextDisc::press));
    }
    for card in &status.cards {
        add(&mut places, Place::Card(card.id), presses(card.body.button()));
        match &card.body {
            Body::Entries { entries, .. } => {
                for entry in entries {
                    add(&mut places, Place::Item(card.id, entry.key.clone()), presses(&entry.buttons));
                }
            }
            Body::Tickets(tickets) => {
                places.extend(tickets.iter().map(|ticket| Place::Item(card.id, ticket.key.clone())));
            }
            Body::Text { .. } | Body::Steps { .. } | Body::Checks { .. } => {}
        }
    }
    places
}

/// Adds a part of the page and the buttons for `presses`, which are directly in it.
fn add(places: &mut Vec<Place>, part: Place, presses: impl IntoIterator<Item = Press>) {
    places.push(part.clone());
    places.extend(presses.into_iter().map(|press| Place::Button(Box::new(part.clone()), press)));
}

fn presses<'a>(buttons: impl IntoIterator<Item = &'a PageButton>) -> Vec<Press> {
    buttons.into_iter().map(|button| button.press.clone()).collect()
}

/// The entry or the ticket with this key. What waits for the user comes before what was filed.
pub fn item(status: &Status, key: &str) -> Option<Place> {
    places(status).into_iter().find(|place| matches!(place, Place::Item(_, other) if other == key))
}

/// Which part has the focus after `had` had it and the page `before` became `now`: the same one, or else one near it,
/// so that the Tab key goes on from there and not from the top of the window. A button that is gone gives the focus to
/// what it was in, and an entry or a ticket to the one that now stands in its place (SP-E50).
pub fn place_after(had: &Place, before: &Status, now: &Status) -> Place {
    if places(now).contains(had) {
        return had.clone();
    }
    match had {
        Place::Button(around, _) => place_after(around, before, now),
        Place::Item(card, _) => {
            let (then, left) = (items(before, card), items(now, card));
            let above = then.iter().take_while(|item| *item != had);
            // Others can have gone with it, so its place is the one after the nearest that is still there.
            let nearest = above.filter_map(|item| left.iter().position(|other| other == item)).last();
            let next = left.get(nearest.map_or(0, |nearest| nearest + 1)).or(left.last());
            next.cloned().unwrap_or_else(|| place_after(&Place::Card(card), before, now))
        }
        Place::Card(id) => {
            let is_left = |card: &Card| now.cards.iter().any(|other| other.id == card.id);
            // With none of its cards left the page is about something else, and the sign says what (SP-E51).
            if !before.cards.iter().any(is_left) {
                return Place::Sign;
            }
            let at = before.cards.iter().position(|card| card.id == *id);
            let card = at.and_then(|at| now.cards.get(at)).or(now.cards.last());
            card.map_or(Place::Sign, |card| Place::Card(card.id))
        }
        // Every page has the sign.
        Place::Sign | Place::Banner => Place::Sign,
    }
}

/// The entries or the tickets of the card with this id, from the top.
fn items(status: &Status, card: &str) -> Vec<Place> {
    let of_card = |place: &Place| matches!(place, Place::Item(id, _) if *id == card);
    places(status).into_iter().filter(of_card).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::LinkPress;
    use crate::samples::samples;
    use crate::status::{Entry, Ticket};

    fn sample(name: &str) -> Status {
        samples().into_iter().find(|(other, _)| *other == name).expect("the sample").1
    }

    /// An entry with this key and a button for each of these presses.
    fn entry(key: &str, presses: &[Press]) -> Entry {
        let button = |press: &Press| PageButton { label: "", press: press.clone(), main: false, waits: false };
        let buttons = presses.iter().map(button).collect();
        Entry { key: key.into(), title: String::new(), said: String::new(), details: None, buttons, calls: true }
    }

    fn try_again(id: &str) -> Press {
        Press::TryAgain(id.into())
    }

    /// The page with these entries in its card "waiting", and with the other cards it has.
    fn with_entries(entries: Vec<Entry>) -> Status {
        let mut status = sample("waiting");
        let card = status.cards.iter_mut().find(|card| card.id == "waiting").expect("the card");
        card.body = Body::Entries { entries, below: None };
        status
    }

    fn of_waiting(key: &str) -> Place {
        Place::Item("waiting", key.into())
    }

    fn button(around: Place, press: Press) -> Place {
        Place::Button(Box::new(around), press)
    }

    #[test]
    fn the_places_are_in_reading_order() {
        let ticket = |key: &str| Ticket { key: key.into(), title: String::new(), line: String::new(), show: false };
        let mut status = with_entries(vec![entry("a", &[try_again("a"), Press::AnswerKeep]), entry("b", &[])]);
        status.cards[0] = sample("copying").cards.remove(0);
        status.cards[2].body = Body::Tickets(vec![ticket("filed")]);
        assert_eq!(status.cards.iter().map(|card| card.id).collect::<Vec<_>>(), ["disc", "waiting", "done"]);
        assert_eq!(
            places(&status),
            [
                Place::Sign,
                Place::Card("disc"),
                button(Place::Card("disc"), Press::Stop("lighthouse".into())),
                Place::Card("waiting"),
                of_waiting("a"),
                button(of_waiting("a"), try_again("a")),
                button(of_waiting("a"), Press::AnswerKeep),
                of_waiting("b"),
                Place::Card("done"),
                Place::Item("done", "filed".into()),
            ]
        );
    }

    /// The page keeps the focus by these, so two that are equal would share it.
    #[test]
    fn no_two_parts_of_a_sample_are_one_place() {
        for (name, status) in samples() {
            let mut places = places(&status);
            assert_eq!(places.first(), Some(&Place::Sign), "{name}");
            let count = places.len();
            places.sort();
            places.dedup();
            assert_eq!(places.len(), count, "{name}");
        }
    }

    #[test]
    fn a_job_is_found_among_what_waits_before_what_was_filed() {
        let status = with_entries(vec![entry("a", &[]), entry("harbour", &[])]);
        assert_eq!(item(&status, "harbour"), Some(of_waiting("harbour")));
        assert_eq!(item(&status, "station"), Some(Place::Item("done", "station".into())));
        assert_eq!(item(&status, "somebody else"), None);
        assert_eq!(item(&sample("looking"), "a"), None);
    }

    #[test]
    fn the_focus_stays_with_its_job() {
        let before = with_entries(vec![entry("a", &[try_again("a")]), entry("b", &[try_again("b")])]);
        let now = with_entries(vec![entry("b", &[try_again("b")])]);
        let had = button(of_waiting("b"), try_again("b"));
        assert_eq!(place_after(&had, &before, &now), had);
        assert_eq!(place_after(&had, &before, &before), had);
        assert_eq!(place_after(&Place::Sign, &before, &now), Place::Sign);
    }

    #[test]
    fn what_a_button_was_in_has_the_focus_after_it() {
        let before = with_entries(vec![entry("a", &[try_again("a"), Press::AnswerKeep]), entry("b", &[])]);
        let had = button(of_waiting("a"), try_again("a"));
        let now = with_entries(vec![entry("a", &[Press::AnswerKeep]), entry("b", &[])]);
        assert_eq!(place_after(&had, &before, &now), of_waiting("a"));
        // The copy is over, and its button with it.
        let (before, now) = (sample("copying"), sample("disc_out"));
        let stop = button(Place::Card("disc"), Press::Stop("lighthouse".into()));
        assert!(places(&before).contains(&stop));
        assert_eq!(place_after(&stop, &before, &now), Place::Card("disc"));
    }

    /// SP-E50: the user goes through the list, and what is done with leaves it.
    #[test]
    fn the_entry_in_the_place_of_one_that_is_gone_has_the_focus() {
        let page = |keys: &[&str]| with_entries(keys.iter().map(|key| entry(key, &[try_again(key)])).collect());
        let before = page(&["a", "b", "c", "d", "e"]);
        for (gone, left, expected) in [
            ("a", &["b", "c", "d", "e"][..], "b"),
            ("c", &["a", "b", "d", "e"], "d"),
            // The last one.
            ("e", &["a", "b", "c", "d"], "d"),
            // Several at once: the next one that is left, wherever it stands now.
            ("c", &["b", "d", "e"], "d"),
            ("c", &["a", "e"], "e"),
            ("c", &["a", "b"], "b"),
            ("c", &["d", "e"], "d"),
            // A new one came to the end meanwhile, then into its place.
            ("c", &["a", "b", "d", "e", "f"], "d"),
            ("e", &["a", "b", "c", "d", "f"], "f"),
            // Nothing is left of the list.
            ("c", &["f", "g"], "f"),
        ] {
            for had in [of_waiting(gone), button(of_waiting(gone), try_again(gone))] {
                assert_eq!(place_after(&had, &before, &page(left)), of_waiting(expected), "{had:?}, then {left:?}");
            }
        }
        // The only one: nothing waits any more, and the card says so.
        let (only, now) = (page(&["a"]), sample("no_disc"));
        for had in [of_waiting("a"), button(of_waiting("a"), try_again("a"))] {
            assert_eq!(place_after(&had, &only, &now), Place::Card("waiting"));
        }
    }

    #[test]
    fn a_ticket_that_is_gone_gives_the_focus_to_the_next_one() {
        let (before, mut now) = (sample("no_disc"), sample("no_disc"));
        let ticket = |key: &str| Place::Item("done", key.into());
        for card in &mut now.cards {
            if let Body::Tickets(tickets) = &mut card.body {
                tickets.remove(0);
            }
        }
        assert!(places(&before).contains(&ticket("harbour")) && !places(&now).contains(&ticket("harbour")));
        assert_eq!(place_after(&ticket("harbour"), &before, &now), ticket("station"));
    }

    #[test]
    fn the_card_in_the_place_of_one_that_is_gone_has_the_focus() {
        let (before, now) = (sample("copying"), sample("no_disc"));
        let ids = |status: &Status| status.cards.iter().map(|card| card.id).collect::<Vec<_>>();
        assert_eq!(ids(&before), ["disc", "waiting", "done"]);
        assert_eq!(ids(&now), ["check", "waiting", "done"]);
        assert_eq!(place_after(&Place::Card("disc"), &before, &now), Place::Card("check"));
        // There are fewer now: the last one.
        let mut fewer = now.clone();
        fewer.cards.truncate(2);
        assert_eq!(place_after(&Place::Card("done"), &before, &fewer), Place::Card("waiting"));
    }

    /// RP-R17: it comes when the page does, so it is read before the cards.
    #[test]
    fn the_banner_can_have_the_focus() {
        let next = || NextDisc { job: "kettles".into(), title: "Seven Quiet Kettles".into(), waits: false };
        let with = |next: Option<NextDisc>| {
            let banner = Some(Banner { text: "Thank you.".into(), next });
            Status { banner, ..sample("copying") }
        };
        let (alone, offers, without) = (with(None), with(Some(next())), sample("copying"));
        let answer = button(Place::Banner, Press::Answer("kettles".into()));
        assert_eq!(places(&offers)[..4], [Place::Sign, Place::Banner, answer.clone(), Place::Card("disc")]);
        assert_eq!(places(&alone)[..3], [Place::Sign, Place::Banner, Place::Card("disc")]);
        assert!(!places(&without).contains(&Place::Banner));
        // The button goes first when that disc needs no answer any more, and the whole line when it is gone.
        assert_eq!(place_after(&answer, &offers, &offers), answer);
        assert_eq!(place_after(&answer, &offers, &alone), Place::Banner);
        for had in [&answer, &Place::Banner] {
            assert_eq!(place_after(had, &offers, &without), Place::Sign);
        }
    }

    /// SP-E51: the page is about something else now, which the sign tells first.
    #[test]
    fn the_sign_has_the_focus_when_all_cards_are_gone() {
        let live = sample("copying");
        let stop = button(Place::Card("disc"), Press::Stop("lighthouse".into()));
        let entry = of_waiting("kettles");
        assert!(places(&live).contains(&stop) && places(&live).contains(&entry));
        for state in ["not_running", "not_running_with_a_reason", "looking", "starting"] {
            let away = sample(state);
            for had in [&stop, &entry, &Place::Card("waiting"), &Place::Item("done", "station".into())] {
                assert_eq!(place_after(had, &live, &away), Place::Sign, "{state}: {had:?}");
            }
        }
        let start = button(Place::Card("start"), Press::Link(LinkPress::Start));
        let away = sample("not_running");
        assert!(places(&away).contains(&start));
        assert_eq!(place_after(&start, &away, &sample("starting")), Place::Sign);
        assert_eq!(place_after(&start, &away, &live), Place::Sign);
    }
}
