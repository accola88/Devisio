//! Things the user does not have: a search by name, what an unidentified unique can be, what comes from the same
//! source, and the current item after a change. Also the settings of similar programs.

use super::{filter_view, view, Engine, Event, FilterView, Insight, ItemView, Opening, Options, Price};
use crate::quotes::Thing;
use devisio_core::anoint::anointments;
use devisio_core::filters::stat_filters;
use devisio_core::import::{self, merge, merge_notes};
use devisio_core::item::Item;
use devisio_core::lookup::{candidates, is_gem, related, search, Subject};
use devisio_core::pricing::read_sellers;
use devisio_core::rework::{self, Change, Choices};
use devisio_core::trade::Search;
use devisio_platform::Chord;
use serde::Serialize;
use std::path::Path;

const MOST_FOUND: usize = 40;
const MOST_ANOINTMENTS: usize = 60;
/// Their settings are far smaller, so anything else is another file.
const MOST_BYTES: u64 = 16 << 20;

#[derive(Debug, Serialize)]
pub struct ThingView {
    /// The id of its price.
    id: String,
    subject: Subject,
    name: String,
    base: String,
    /// `goods`, `unique`, `gem` or `item`.
    kind: &'static str,
}

/// A passive for an amulet with the liquids it needs, in their order.
#[derive(Debug, Serialize)]
pub struct AnointView {
    id: String,
    kind: &'static str,
    name: String,
    liquids: Vec<Cost>,
    /// All liquids together, when each price is known.
    sum: Option<Price>,
    url: String,
}

#[derive(Debug, Serialize)]
pub struct Related {
    sources: Vec<ThingView>,
    drops: Vec<ThingView>,
}

impl Related {
    pub fn all(&self) -> impl Iterator<Item = &ThingView> {
        self.sources.iter().chain(&self.drops)
    }
}

#[derive(Debug, Serialize)]
pub struct ReworkChoices {
    #[serde(flatten)]
    choices: Choices,
    /// The quality and the runes the item has.
    now: Option<i32>,
    /// What each rune or catalyst costs, by its id.
    prices: Vec<(String, Price)>,
}

/// The runes in an item.
#[derive(Debug, Serialize)]
pub struct FittedView {
    runes: Vec<RuneView>,
    /// Effects of runes nobody can name.
    unnamed: Vec<String>,
    free: Option<u32>,
}

#[derive(Debug, Serialize)]
struct RuneView {
    name: String,
    effect: String,
    count: u32,
    is_sure: bool,
    /// For all of them.
    price: Option<Price>,
}

#[derive(Debug, Serialize)]
pub struct ReworkedView {
    change: Change,
    item: ItemView,
    filters: Vec<FilterView>,
    options: Options,
    costs: Vec<Cost>,
    /// All costs together, when each one is known.
    sum: Option<Price>,
    /// The numbers of the item before and after.
    properties: Vec<Property>,
}

#[derive(Debug, Serialize)]
struct Cost {
    name: String,
    count: u32,
    /// For all of them.
    price: Option<Price>,
}

#[derive(Debug, Serialize)]
struct Property {
    key: &'static str,
    old: f64,
    new: f64,
}

fn compared(old: &Item, new: &Item) -> Vec<Property> {
    let (old, new) = (rework::properties(old), rework::properties(new));
    let find = |list: &[(&str, f64)], key: &str| list.iter().find(|(name, _)| *name == key).map_or(0.0, |(_, value)| *value);
    // Without a rune a value can be gone
    let gone = old.iter().filter(|(key, _)| !new.iter().any(|(name, _)| name == key));
    new.iter().chain(gone).map(|(key, _)| Property { key, old: find(&old, key), new: find(&new, key) }).collect()
}

impl Engine {
    fn thing(&self, subject: Subject) -> ThingView {
        let lang = &self.config.language;
        let kind = match subject.space.as_str() {
            "UNIQUE" => "unique",
            "GEM" if is_gem(&subject) => "gem",
            _ if subject.is_goods() => "goods",
            _ => "item",
        };
        ThingView {
            id: subject.id(),
            name: subject.local_name(lang),
            base: subject.local_base(lang).unwrap_or_default(),
            kind,
            subject,
        }
    }

    fn things(&self, subjects: Vec<Subject>) -> Vec<ThingView> {
        subjects.into_iter().map(|s| self.thing(s)).collect()
    }

    /// Adds what can be told about the item from its name.
    pub(super) fn add_things(&self, item: &Item, insight: &mut Insight) {
        if item.unidentified {
            insight.candidates = self.things(candidates(item));
        }
        if self.is_on("related") {
            insight.related = related(item).map(|group| Related { sources: self.things(group.sources), drops: self.things(group.drops) });
        }
        insight.fitted = rework::fitted(item).map(|fitted| {
            let rune = |r: rework::Rune| RuneView {
                name: self.local_name(&r.id),
                price: self.cost(&r.id).map(|p| self.price(&r.id, p.exalted * f64::from(r.count))),
                effect: r.effect,
                count: r.count,
                is_sure: r.is_sure,
            };
            FittedView { runes: fitted.runes.into_iter().map(rune).collect(), unnamed: fitted.unnamed, free: fitted.free }
        });
        if self.is_on("rework") {
            insight.rework = rework::choices(item).map(|mut choices| {
                choices.runes.iter_mut().chain(&mut choices.catalysts).for_each(|c| c.name = self.local_name(&c.id));
                let all = choices.runes.iter().chain(&choices.catalysts);
                let prices = all.filter_map(|c| Some((c.id.clone(), self.cost(&c.id)?))).collect();
                ReworkChoices { choices, now: item.quality, prices }
            });
        }
    }

    fn cost(&self, name: &str) -> Option<Price> {
        let exchange = self.current_exchange()?;
        super::value_of(exchange, name).map(|exalted| self.price(name, exalted))
    }

    /// Goods have a price without a search, so those of a list show theirs at once.
    pub(super) fn ask_for_goods<'t>(&mut self, things: impl Iterator<Item = &'t ThingView>) {
        let Some(exchange) = self.current_exchange() else { return };
        let is_known = |t: &&ThingView| t.kind == "goods" && super::value_of(exchange, &t.subject.name).is_some();
        let known: Vec<Thing> = things.filter(is_known).map(|t| Thing::Named(t.subject.clone())).collect();
        self.quotes.ask(known);
    }

    pub(super) fn find_things(&mut self, text: String) {
        let things = self.things(search(&text, &[&self.config.language], MOST_FOUND));
        self.ask_for_goods(things.iter());
        self.show_quotes();
        let anoints = self.anointments(&text);
        (self.emit)(Event::Found { text, things, anoints });
    }

    /// Those that fit best, and the cheaper ones first among equal ones.
    fn anointments(&self, text: &str) -> Vec<AnointView> {
        let mut found: Vec<(u8, f64, AnointView)> = anointments(text, &self.config.language)
            .into_iter()
            .map(|a| {
                let liquids: Vec<Cost> =
                    a.liquids.iter().map(|name| Cost { name: self.local_name(name), count: 1, price: self.cost(name) }).collect();
                let sum = liquids.iter().map(|l| l.price.map(|p| p.exalted)).sum::<Option<f64>>();
                let view = AnointView { id: format!("anoint::{}", a.id), kind: "anoint", name: a.name, liquids, sum: sum.map(|s| self.price("", s)), url: a.url };
                (a.rank, sum.unwrap_or(f64::INFINITY), view)
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then_with(|| a.2.name.cmp(&b.2.name)));
        found.into_iter().map(|(.., view)| view).take(MOST_ANOINTMENTS).collect()
    }

    pub(super) fn check_thing(&mut self, subject: &Subject) {
        if let Some(item) = subject.item(&self.config.language) {
            self.open(item, None, Opening::with(self.config.tolerance));
            self.subject = Some(subject.clone());
        }
    }

    pub(super) fn quote(&mut self, subjects: Vec<Subject>) {
        self.quotes.ask(subjects.into_iter().filter(Subject::exists).map(Thing::Named));
        self.show_quotes();
    }

    /// Shows the item after the change, and searches nothing yet.
    pub(super) fn rework(&mut self, change: &Change) {
        let Some(original) = self.original.clone() else { return };
        let item = if *change == Change::default() { original.clone() } else { rework::apply(&original, change) };
        let filters = stat_filters(&item, self.config.tolerance, self.config.select_valuable);
        let costs: Vec<Cost> = rework::costs(&original, change)
            .into_iter()
            .map(|(name, count)| Cost {
                price: self.cost(&name).map(|p| self.price(&name, p.exalted * f64::from(count))),
                name: self.local_name(&name),
                count,
            })
            .collect();
        let sum: Option<f64> = costs.iter().map(|c| c.price.map(|p| p.exalted)).sum();
        let search = Search { sellers: read_sellers(&self.config.sellers), ..Search::for_item(&item) };
        (self.emit)(Event::Reworked(Box::new(ReworkedView {
            change: change.clone(),
            item: view(&item),
            filters: filters.iter().map(filter_view).collect(),
            options: self.options(&search),
            sum: sum.filter(|_| !costs.is_empty()).map(|sum| self.price("", sum)),
            costs,
            properties: compared(&original, &item),
        })));
        // The price of the item before says nothing about this one
        self.next_number();
        (self.worth, self.is_paid, self.found) = (None, false, None);
        self.current = Some((item, filters));
    }

    pub(super) fn find_settings(&self) {
        let folder = devisio_core::config::folder();
        let sources = folder.parent().map(import::sources).unwrap_or_default();
        (self.emit)(Event::ImportSources { sources });
    }

    pub(super) fn import_settings(&mut self, path: &Path) {
        let is_small = path.metadata().is_ok_and(|m| m.is_file() && m.len() <= MOST_BYTES);
        let contents = if is_small { std::fs::read_to_string(path).ok() } else { None };
        let failed = |problem| Event::Imported { report: Vec::new(), problem: Some(problem) };
        let Some(contents) = contents else { return (self.emit)(failed("import_no_file")) };
        let Some(mut found) = import::read(&contents) else { return (self.emit)(failed("import_other_file")) };
        // Without a choice Devisio follows to the next league, and an old one has no market any more
        found.league = found.league.filter(|l| self.leagues.iter().skip(1).any(|known| known == l));
        let mut config = self.config.clone();
        let mut report = merge(&found, &mut config, |key| key.parse::<Chord>().is_ok());
        // One that the user has on any sheet is not new
        let known = |note: &&String| !self.journal.notes.iter().any(|n| n.text.contains(note.as_str()));
        let new: Vec<String> = found.notes.iter().filter(known).cloned().collect();
        let first = self.journal.notes[0].clone();
        if let Some(text) = merge_notes(&first.text, &new) {
            self.journal.set_note(first.id, None, Some(text));
            report.push(("notes", 1));
        }
        log::info!("took over from {}: {report:?}", path.display());
        self.save(config.clone());
        self.show_journal();
        (self.emit)(Event::Config { config, first_start: false });
        (self.emit)(Event::Imported { report, problem: None });
    }
}
