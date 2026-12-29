//! Which parts of the status page can have the focus, and which one has it after the page has changed. A part goes by
//! what it is about and never by where it stands, so the focus stays with a job when an entry above it goes.

use crate::status::{Body, PageButton, Press, Status};

/// A part of the status page that can have the focus. The Tab key stops at buttons only. The others have it when the
/// page gives it to them: when it leads the user there, or when what had it is gone.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    /// The sign.
    Sign,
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
    for card in &status.cards {
        add(&mut places, Place::Card(card.id), card.body.button());
        match &card.body {
            Body::Entries { entries, .. } => {
                for entry in entries {
                    add(&mut places, Place::Item(card.id, entry.key.clone()), &entry.buttons);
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

/// Adds a part of the page and the buttons that are directly in it.
fn add<'a>(places: &mut Vec<Place>, part: Place, buttons: impl IntoIterator<Item = &'a PageButton>) {
    let buttons = buttons.into_iter().map(|button| Place::Button(Box::new(part.clone()), button.press.clone()));
    let buttons: Vec<Place> = buttons.collect();
    places.push(part);
    places.extend(buttons);
}

/// The entry or the ticket with this key. What waits for the user comes before what was filed.
pub fn item(status: &Status, key: &str) -> Option<Place> {
    places(status).into_iter().find(|place| matches!(place, Place::Item(_, other) if other == key))
}

/// Which part has the focus after `had` had it and the page `before` became `now`: the same one, or else what it was
/// in, so that the Tab key goes on from there and not from the top of the window. In the place of a card that is gone
/// it is the one that stands there now.
pub fn place_after(had: &Place, before: &Status, now: &Status) -> Place {
    let there = places(now);
    let mut place = had.clone();
    while !there.contains(&place) {
        place = match place {
            Place::Button(around, _) => *around,
            Place::Item(card, _) => Place::Card(card),
            Place::Card(id) => {
                let at = before.cards.iter().position(|card| card.id == id);
                let card = at.and_then(|at| now.cards.get(at)).or(now.cards.last());
                card.map_or(Place::Sign, |card| Place::Card(card.id))
            }
            Place::Sign => return Place::Sign, // every page has it
        };
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::samples::samples;
    use crate::status::{Entry, Ticket};

    fn sample(name: &str) -> Status {
        samples().into_iter().find(|(other, _)| *other == name).expect("the sample").1
    }

    /// An entry with this key and a button for each of these presses.
    fn entry(key: &str, presses: &[Press]) -> Entry {
        let button = |press: &Press| PageButton { label: "", press: press.clone(), main: false, waits: false };
        let buttons = presses.iter().map(button).collect();
        Entry { key: key.into(), title: String::new(), said: String::new(), details: None, buttons }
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
    fn what_a_part_was_in_has_the_focus_after_it() {
        let before = with_entries(vec![entry("a", &[try_again("a"), Press::AnswerKeep]), entry("b", &[])]);
        let had = button(of_waiting("a"), try_again("a"));
        // The button is gone, then its entry too.
        let now = with_entries(vec![entry("a", &[Press::AnswerKeep]), entry("b", &[])]);
        assert_eq!(place_after(&had, &before, &now), of_waiting("a"));
        let now = with_entries(vec![entry("b", &[])]);
        assert_eq!(place_after(&had, &before, &now), Place::Card("waiting"));
        assert_eq!(place_after(&of_waiting("a"), &before, &now), Place::Card("waiting"));
        // Nothing waits any more, and the card says so.
        let now = sample("no_disc");
        assert_eq!(place_after(&had, &before, &now), Place::Card("waiting"));
        // The copy is over, and its button with it.
        let (before, now) = (sample("copying"), sample("disc_out"));
        let stop = button(Place::Card("disc"), Press::Stop("lighthouse".into()));
        assert!(places(&before).contains(&stop));
        assert_eq!(place_after(&stop, &before, &now), Place::Card("disc"));
    }

    #[test]
    fn the_card_in_the_place_of_one_that_is_gone_has_the_focus() {
        let live = sample("copying");
        let away = sample("not_running");
        let ids = |status: &Status| status.cards.iter().map(|card| card.id).collect::<Vec<_>>();
        assert_eq!(ids(&live), ["disc", "waiting", "done"]);
        assert_eq!(ids(&away), ["start", "in-drive", "stops-again"]);
        for (had, expected) in [("disc", "start"), ("waiting", "in-drive"), ("done", "stops-again")] {
            assert_eq!(place_after(&Place::Card(had), &live, &away), Place::Card(expected), "{had}");
        }
        // There are fewer now: the last one.
        let two = sample("not_running_with_a_reason");
        assert_eq!(ids(&two).len(), 2);
        assert_eq!(place_after(&Place::Card("done"), &live, &two), Place::Card(ids(&two)[1]));
        // There is none.
        assert_eq!(place_after(&Place::Card("done"), &live, &sample("looking")), Place::Sign);
    }
}
