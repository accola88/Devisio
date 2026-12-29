//! Tells the plugins what happens, and shows what they say.

use super::{Engine, Event, Message};
use crate::plugins::{self, Answer, Said};
use devisio_core::item::{Item, Rarity};
use devisio_core::pricing::Results;
use devisio_core::store::private_folder;
use serde_json::{json, Value};

impl Engine {
    /// Starts and ends plugins as the settings say, and finds new ones.
    pub(super) fn update_plugins(&mut self) {
        if !self.is_on("plugins") {
            return self.plugins.stop_all();
        }
        let folder = plugins::folder();
        if let Err(e) = private_folder(&folder) {
            log::warn!("cannot make the folder for plugins: {e}");
        }
        let hello = json!({ "event": "hello", "version": plugins::VERSION, "language": self.config.language, "league": self.league() });
        let messages = self.messages.clone();
        let on_said = move |id, start, said| drop(messages.send(Message::Plugin { id, start, said }));
        self.plugins.update(&folder, &self.config.plugins, &self.approved, &hello, on_said);
        self.show_plugins();
    }

    pub(super) fn show_plugins(&self) {
        if self.is_on("plugins") {
            (self.emit)(Event::Plugins { folder: plugins::folder().display().to_string(), plugins: self.plugins.view(&self.config.plugins) });
        }
    }

    pub(super) fn plugin_said(&mut self, id: &str, start: u64, said: Said) {
        match self.plugins.said(id, start, said) {
            None => self.show_plugins(),
            Some((name, Answer::Notice { text })) => (self.emit)(Event::Notice { notice: "plugin", detail: format!("{name}: {text}") }),
            Some((name, Answer::Item { number, rows })) if number == self.items && self.current.is_some() => {
                (self.emit)(Event::PluginRows { id: id.to_owned(), name, rows });
            }
            Some(_) => {}
        }
    }

    pub(super) fn tell_item(&self, item: &Item) {
        if self.plugins.wants("item") {
            self.plugins.tell("item", json!({
                "number": self.items,
                "league": self.league(),
                "name": item.name,
                "english": item.info.ref_name,
                "base": item.base_type,
                "category": item.category,
                "rarity": item.rarity.map(Rarity::as_str),
                "text": item.raw_text,
            }));
        }
        if let Some(worth) = self.worth.filter(|_| self.is_paid) {
            self.tell_prices(json!({ "source": "trades", "fair": worth }));
        }
    }

    pub(super) fn tell_results(&self, results: &Results) {
        let price = |price: Option<devisio_core::pricing::Price>| price.map(|p| p.exalted);
        self.tell_prices(json!({
            "source": "listings",
            "quick": price(results.quick),
            "fair": price(results.fair),
            "high": price(results.high),
            "sellers": results.sellers,
            "reliability": results.reliability,
        }));
    }

    fn tell_prices(&self, mut prices: Value) {
        if self.plugins.wants("prices") {
            prices["number"] = self.items.into();
            self.plugins.tell("prices", prices);
        }
    }
}

