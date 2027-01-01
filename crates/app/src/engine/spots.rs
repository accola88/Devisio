//! Prices on the items of a Ritual and beside the rewards of an Expedition.

use super::{guarded, known_league, problem_of, read_sellers, Cursor, Engine, Event, Message};
use crate::ocr::{self, Line, OcrError};
use crate::quotes::Thing;
use devisio_core::exchange::Exchange;
use devisio_core::grid::{Cells, Grid, Picture};
use devisio_core::lookup::Subject;
use devisio_core::panel;
use devisio_core::parser::parse;
use devisio_core::ritual;
use devisio_core::stash::{self as tabs, Worth};
use devisio_core::trade::TradeError;
use serde::Serialize;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Ritual,
    Expedition,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum State {
    /// The user has to copy the item, since no picture tells what it is.
    Ask,
    Reading,
    /// It has a price, or gets one.
    Known,
    /// The text names nothing with a price, or cannot be read.
    Unknown,
}

/// A place in the game, in parts of its height.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Spot {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    state: State,
    /// The id of its price.
    id: Option<String>,
    name: String,
    /// How many of it. `None` when the game shows a number that cannot be read.
    quantity: Option<u32>,
}

#[derive(Debug)]
pub struct Spots {
    kind: Kind,
    aspect: f64,
    spots: Vec<Spot>,
    /// Which reading of a panel this belongs to.
    number: u64,
}

#[derive(Debug, Serialize)]
pub struct SpotsView<'a> {
    /// `None` when nothing is marked any more.
    mode: Option<Kind>,
    aspect: f64,
    spots: &'a [Spot],
    note: Option<&'static str>,
    detail: &'static str,
}

impl Spots {
    pub fn is_ritual(&self) -> bool {
        self.kind == Kind::Ritual
    }

    /// The things whose prices it asked for.
    pub fn ids(&self) -> Vec<String> {
        self.spots.iter().filter_map(|s| s.id.clone()).collect()
    }

    fn at(&mut self, cursor: Cursor) -> Option<&mut Spot> {
        let (x, y) = (cursor.x * cursor.aspect, cursor.y);
        self.spots.iter_mut().find(|s| (s.x..s.x + s.w).contains(&x) && (s.y..s.y + s.h).contains(&y))
    }
}

fn spot((x, y, w, h): (f64, f64, f64, f64), height: f64, state: State) -> Spot {
    Spot { x: x / height, y: y / height, w: w / height, h: h / height, state, id: None, name: String::new(), quantity: Some(1) }
}

fn ritual_spots(grid: Grid, items: &[Cells], height: f64) -> Vec<Spot> {
    let of = |c: &Cells| {
        let [x, y, w, h] = [c.x, c.y, c.w, c.h].map(|n| f64::from(n) * grid.cell);
        spot((grid.left + x, grid.top + y, w, h), height, State::Ask)
    };
    items.iter().map(of).collect()
}

/// The languages the game can have, the most likely one first.
fn game_languages(ui: &str) -> Vec<String> {
    let own = devisio_platform::system().game.and_then(|game| game.language).map(|text| {
        let text = text.to_ascii_lowercase();
        match text.as_str() {
            "ge" => "de".into(),
            t if t.starts_with("zh") || t.starts_with("ch") || t.starts_with("tc") => "cmn-Hant".into(),
            t => t.chars().take(2).collect::<String>(),
        }
    });
    let mut all: Vec<String> = Vec::new();
    for lang in own.into_iter().chain([ui.to_owned()]).chain(["en", "de", "fr", "es", "pt"].map(String::from)) {
        if !all.contains(&lang) {
            all.push(lang);
        }
    }
    all
}

impl Engine {
    /// Marks an open Ritual window or Expedition panel. Returns whether there was one.
    pub(super) fn mark_spots(&mut self, picture: &Picture) -> bool {
        let height = picture.height as f64;
        let aspect = picture.width as f64 / height;
        self.panels += 1;
        let number = self.panels;
        if let Some((grid, items)) = self.is_on("ritual").then(|| ritual::find(picture)).flatten() {
            log::info!("a Ritual with {} items", items.len());
            self.spots = Some(Spots { kind: Kind::Ritual, aspect, spots: ritual_spots(grid, &items, height), number });
            self.show_spots(Some(if items.is_empty() { "ritual_empty" } else { "ritual_ask" }));
            return true;
        }
        let rows = if self.is_on("expedition") { panel::find_rows(picture) } else { Vec::new() };
        if rows.is_empty() {
            return false;
        }
        log::info!("an Expedition panel with {} rewards", rows.len());
        let spots = rows.iter().map(|r| spot((r.left, r.top, r.width, r.height), height, State::Reading)).collect();
        self.spots = Some(Spots { kind: Kind::Expedition, aspect, spots, number });
        self.show_spots(None);
        let texts: Vec<_> = rows.iter().map(|row| panel::text_of(picture, row)).collect();
        let (messages, ui) = (self.messages.clone(), self.config.language.clone());
        let work = move || {
            let languages = game_languages(&ui);
            let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
            let work = std::panic::AssertUnwindSafe(|| ocr::rewards(&texts, &languages));
            let answer = std::panic::catch_unwind(work).unwrap_or_else(|_| Err(OcrError::Failed("broken".into())));
            let _ = messages.send(Message::RewardsRead { number, answer });
        };
        std::thread::Builder::new().name("ocr".into()).spawn(work).expect("the system can start a thread");
        true
    }

    pub(super) fn rewards_read(&mut self, number: u64, answer: Result<Vec<Option<Line>>, OcrError>) {
        let lang = self.config.language.clone();
        let Some(shown) = self.spots.as_mut().filter(|s| s.number == number) else { return };
        let lines = match answer {
            Ok(lines) => lines,
            Err(e) => {
                log::warn!("cannot read the rewards: {e}");
                self.spots = None;
                let (note, detail) = match e {
                    OcrError::NoProgram => ("ocr_no_program", ""),
                    OcrError::NoLanguage(name) => ("ocr_no_language", name),
                    OcrError::Failed(_) => ("ocr_failed", ""),
                };
                return self.emit_spots(Some(note), detail);
            }
        };
        let mut things = Vec::new();
        for (spot, line) in shown.spots.iter_mut().zip(lines) {
            let Some(line) = line else {
                spot.state = State::Unknown;
                continue;
            };
            (spot.state, spot.name, spot.quantity) = (State::Known, line.subject.local_name(&lang), line.quantity);
            let thing = Thing::Named(line.subject);
            spot.id = Some(thing.id());
            things.push(thing);
        }
        log::info!("{} of {} rewards read", things.len(), shown.spots.len());
        self.quotes.ask(things);
        self.show_spots(None);
        self.show_quotes();
    }

    /// Prices an item of the marked Ritual without the price window. Returns whether the cursor was over one.
    pub(super) fn price_spot(&mut self, text: &str, cursor: Cursor) -> bool {
        let Some(spot) = self.spots.as_mut().filter(|s| s.is_ritual()).and_then(|s| s.at(cursor)) else { return false };
        let thing = match parse(text, &self.lists) {
            Ok(item) => {
                spot.name = item.name.clone();
                spot.quantity = Some(item.stack.map_or(1, |(count, _)| count.max(1)));
                if item.is_goods() { Thing::Named(Subject::of(&item.info)) } else { Thing::Copied(item.raw_text) }
            }
            Err(e) => {
                log::warn!("no price on the Ritual item: {e}");
                spot.state = State::Unknown;
                self.show_spots(None);
                return true;
            }
        };
        (spot.state, spot.id) = (State::Known, Some(thing.id()));
        self.quotes.ask([thing]);
        self.show_spots(None);
        self.show_quotes();
        true
    }

    /// Tells the interface what is marked. A note goes away by itself.
    pub(super) fn show_spots(&self, note: Option<&'static str>) {
        self.emit_spots(note, "");
    }

    fn emit_spots(&self, note: Option<&'static str>, detail: &'static str) {
        let shown = self.spots.as_ref();
        (self.emit)(Event::Spots(SpotsView {
            mode: shown.map(|s| s.kind),
            aspect: shown.map_or(0.0, |s| s.aspect),
            spots: shown.map_or(&[], |s| &s.spots),
            note,
            detail,
        }));
    }

    pub(super) fn show_quotes(&self) {
        let exchange = self.current_exchange();
        let quotes = self.quotes.view(exchange, super::value_of(&self.exchange, "Divine Orb"));
        // Also none, after a change of the league
        (self.emit)(Event::Quotes { quotes });
    }

    /// Starts the search for the next price in a list when its time has come.
    pub(super) fn work_on_quotes(&mut self) {
        let league = self.league();
        if let Some(league) = &league {
            self.quotes.belong_to(league);
        }
        let exchange: Option<&Exchange> = Some(&self.exchange).filter(|e| e.is_current(crate::journal::now()));
        let Some(thing) = self.quotes.next(exchange, self.is_loading) else { return };
        self.stash.make_room();
        self.share_rates();
        let (client, messages, lists) = (self.client.background(), self.messages.clone(), self.lists.clone());
        let (sellers, tolerance) = (read_sellers(&self.config.sellers), self.config.tolerance);
        let work = move || {
            let id = thing.id();
            let item = match &thing {
                Thing::Named(subject) => subject.item("en"),
                Thing::Copied(text) => parse(text, &lists).ok(),
            };
            let worth = guarded(|| {
                let league = known_league(league, &client, &messages)?;
                item.map_or(Ok(None), |item| tabs::worth(&client, &league, &item, sellers, tolerance))
            });
            let _ = messages.send(Message::Quoted { id, worth });
        };
        std::thread::Builder::new().name("quote".into()).spawn(work).expect("the system can start a thread");
        self.show_quotes();
    }

    pub(super) fn quoted(&mut self, id: &str, worth: Result<Option<Worth>, TradeError>) {
        match worth {
            Ok(worth) => self.quotes.was_priced(id, worth),
            // Asking again changes nothing, and the others wait
            Err(TradeError::Refused(why)) => {
                log::warn!("no price for {id}: {why}");
                self.quotes.was_priced(id, None);
            }
            Err(e) => {
                log::warn!("the prices of the list wait: {e}");
                let pause = if let TradeError::Limited(seconds) = e { Some(Duration::from_secs(seconds + 1)) } else { None };
                self.quotes.failed(id, pause);
                let (problem, detail) = problem_of(&e);
                (self.emit)(Event::QuotesWait { problem, detail });
            }
        }
        self.show_quotes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_item_under_the_cursor() {
        let grid = Grid { left: 320.0, top: 280.0, cell: 50.0 };
        let items = [Cells { x: 0, y: 0, w: 2, h: 3 }, Cells { x: 2, y: 0, w: 1, h: 1 }];
        let mut spots = Spots { kind: Kind::Ritual, aspect: 1.6, spots: ritual_spots(grid, &items, 1000.0), number: 1 };
        let mut at = |x: f64, y: f64| spots.at(Cursor { x: x / 1600.0, y: y / 1000.0, aspect: 1.6, in_stash: false, round: 0 }).map(|s| (s.w * 1000.0).round());
        assert_eq!((at(330.0, 420.0), at(425.0, 290.0)), (Some(100.0), Some(50.0)));
        assert_eq!((at(425.0, 340.0), at(10.0, 10.0)), (None, None));
    }

    #[test]
    fn tries_the_likely_languages_first() {
        let all = game_languages("de");
        assert!(all.contains(&"en".to_owned()) && all.contains(&"de".to_owned()));
        assert_eq!(all.iter().filter(|l| *l == "de").count(), 1);
    }
}
