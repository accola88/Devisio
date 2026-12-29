//! The settings, stored as JSON. A missing field gets its default, so a file from an older version keeps working.

use serde::{Deserialize, Serialize};
use crate::danger::Rating;
use crate::grid::{Correction, Layout};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// Where the price window opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Placement {
    /// Over the game, on the side away from the cursor.
    #[default]
    Game,
    /// On a chosen monitor.
    Monitor,
}

/// Who answers when the user asks for a closer estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    #[default]
    Off,
    /// The installed program with its own sign-in.
    ClaudeCode,
    Claude,
    Chatgpt,
    /// A program on this computer, or any other with the same interface.
    Local,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub provider: Provider,
    /// Empty for the usual one of the provider.
    pub model: String,
    /// The address for `Provider::Local`, empty for `LOCAL`.
    pub url: String,
}

impl AiConfig {
    /// Where Ollama answers.
    pub const LOCAL: &str = "http://127.0.0.1:11434/v1";
}

/// The prices on the items in the stash.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StashConfig {
    /// The account whose public tabs count, such as `Name#1234`. Empty until the user enters it.
    pub account: String,
    pub key: String,
    /// Items below this many Exalted Orbs are marked as not worth selling.
    pub least: f64,
    /// Search the prices by itself after reading the tabs.
    pub prices: bool,
    /// The tab and its layout where the game cannot be photographed.
    pub tab: String,
    pub layout: Layout,
    pub correction: Correction,
    /// Leave a small mark with the price after each price check.
    pub marks: bool,
    /// Where on an item its price lies: `bottom` in the middle, or `corner` at the top right.
    pub spot: String,
    /// The size of the prices on the items, compared with the usual one.
    pub size: f64,
    /// A price below this many Exalted Orbs gets no mark on its item after a price check.
    pub from: f64,
    /// Prices from this many Divine Orbs on stand out. None for no price.
    pub stand_out: Option<f64>,
    /// Change the tab with Ctrl and the wheel, also beside the stash.
    pub wheel: bool,
}

impl Default for StashConfig {
    fn default() -> Self {
        Self {
            account: String::new(),
            key: "F6".into(),
            least: 1.0,
            prices: true,
            tab: String::new(),
            layout: Layout::default(),
            correction: Correction::default(),
            marks: true,
            spot: "bottom".into(),
            size: 1.0,
            from: 0.0,
            stand_out: Some(1.0),
            wheel: true,
        }
    }
}

/// The user's own pictures over the game, such as cheat sheets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PictureConfig {
    /// Empty for none, so that the game keeps all keys.
    pub key: String,
    /// `left`, `center` or `right`.
    pub side: String,
    /// The most it covers of the height of the game, in percent.
    pub size: f64,
    pub opacity: f64,
}

impl Default for PictureConfig {
    fn default() -> Self {
        Self { key: String::new(), side: "right".into(), size: 60.0, opacity: 0.9 }
    }
}

/// The small display over the game with the experience and the stopwatch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudConfig {
    /// `left`, `center` or `right`.
    pub side: String,
    pub experience: bool,
    pub stopwatch: bool,
    /// Starts and stops the stopwatch. Empty for none, as is the next one.
    pub stopwatch_key: String,
    pub reset_key: String,
    /// The character whose experience it shows, or empty to find it in the log.
    pub character: String,
}

impl Default for HudConfig {
    fn default() -> Self {
        Self { side: "center".into(), experience: true, stopwatch: true, stopwatch_key: String::new(), reset_key: String::new(), character: String::new() }
    }
}

/// A small window over the game that stays open while the user plays, such as the notes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetConfig {
    /// The user has it. Its key can still hide it.
    pub shown: bool,
    pub hidden: bool,
    /// Shows and hides it. Empty for none.
    pub key: String,
    /// Where it lies: 0 at the left or upper edge of the game, 1 at the other one. So it stays in its corner at any size.
    pub x: f64,
    pub y: f64,
    /// Before the scale of the interface.
    pub width: f64,
    pub height: f64,
    pub opacity: f64,
    /// It cannot be moved, and the mouse goes through it.
    pub locked: bool,
    /// The picture it shows, for the one with pictures.
    pub file: String,
}

impl WidgetConfig {
    fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { shown: false, hidden: false, key: String::new(), x, y, width, height, opacity: 0.9, locked: false, file: String::new() }
    }
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self::new(0.0, 0.4, 260.0, 180.0)
    }
}

/// All of them, each where the game shows little.
fn widgets() -> BTreeMap<String, WidgetConfig> {
    let all = [
        ("notes", WidgetConfig::new(1.0, 0.3, 280.0, 220.0)),
        ("stopwatch", WidgetConfig::new(0.0, 0.2, 190.0, 66.0)),
        ("session", WidgetConfig::new(0.0, 0.36, 210.0, 146.0)),
        ("overview", WidgetConfig::new(1.0, 0.5, 460.0, 480.0)),
        ("wealth", WidgetConfig::new(0.0, 0.62, 210.0, 106.0)),
        ("texts", WidgetConfig::new(1.0, 0.78, 240.0, 160.0)),
        ("search", WidgetConfig::new(0.5, 0.0, 340.0, 230.0)),
        ("pictures", WidgetConfig::new(1.0, 0.0, 320.0, 240.0)),
    ];
    all.map(|(name, widget)| (name.to_owned(), widget)).into()
}

/// The settings of an older version do not know every widget.
fn all_widgets<'de, D: serde::Deserializer<'de>>(source: D) -> Result<BTreeMap<String, WidgetConfig>, D::Error> {
    let mut all = widgets();
    all.extend(BTreeMap::deserialize(source)?);
    Ok(all)
}

/// How Devisio looks at the gear of the user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GearConfig {
    /// What the campaign took from the elemental resistances, in percent. An imported build knows it by itself.
    pub penalty: f64,
    /// The most an upgrade may cost, in `budget_currency`. None for any price.
    pub budget: Option<f64>,
    /// `divine` or `exalted`.
    pub budget_currency: String,
}

impl Default for GearConfig {
    fn default() -> Self {
        Self { penalty: -60.0, budget: None, budget_currency: "divine".into() }
    }
}

/// The guide through the campaign.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GuideConfig {
    /// The file of an own guide, or one of Devisio: `bosses`, or empty for the campaign.
    pub name: String,
    /// Show steps that the campaign does not need.
    pub optional: bool,
    /// Show the next step over the game.
    pub over_game: bool,
    /// Ticks the step that is next. Empty for none.
    pub key: String,
}

impl Default for GuideConfig {
    fn default() -> Self {
        Self { name: String::new(), optional: true, over_game: true, key: String::new() }
    }
}

/// Where a text of the user goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextKind {
    /// Into the search field of the stash or a shop.
    #[default]
    Search,
    /// Into the chat, and off.
    Chat,
    /// Into the chat, where the user goes on writing.
    Draft,
}

/// A text that Devisio types into the game for the user.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchText {
    pub name: String,
    pub text: String,
    pub kind: TextKind,
    /// Types it without the list. Empty for none.
    pub key: String,
}

/// The user wants to know when goods reach a price on the currency exchange.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarm {
    /// The English name.
    pub name: String,
    /// Rings at this price or more, instead of at this price or less.
    pub above: bool,
    pub exalted: f64,
    /// Prices of another league say nothing. Empty in settings of an older version.
    pub league: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub language: String,
    /// Empty for the current league.
    pub league: String,
    pub price_check_key: String,
    pub toggle_key: String,
    /// Opens and closes the overview. Empty when nothing does.
    pub companion_key: String,
    pub placement: Placement,
    /// The monitor for `Placement::Monitor`, by its connector such as `DP-3`. Empty for one without the game.
    pub monitor: String,
    /// The size of the interface for each monitor. A missing one gets a size that fits.
    pub scales: BTreeMap<String, f64>,
    pub opacity: f64,
    /// The fields for the limits of a search stand beside the price window.
    pub limit_fields: bool,
    /// The side of the chosen monitor: `left`, `center` or `right`.
    pub side: String,
    /// How far below a roll, in percent, a search still accepts listings.
    pub tolerance: f64,
    pub sellers: String,
    pub select_valuable: bool,
    /// Stacks of currency in the stash count for the wealth when their price is checked.
    pub count_currency: bool,
    /// Close the window over the game when the user goes on playing, with a click or a key in the game.
    pub close_on_leave: bool,
    /// The look of the windows: `classic`, `epic` or `muted`.
    pub theme: String,
    /// The size of the text compared with the rest of the interface.
    pub text_size: f64,
    /// How far the user moved the price window, by its place, as parts of the height of the monitor.
    pub moved: BTreeMap<String, [f64; 2]>,
    /// The names of the modules that are switched off.
    pub off: BTreeSet<String>,
    /// Follow maps, deaths and levels in the log of the game. Off until the user agrees.
    pub read_log: bool,
    /// Start with the desktop.
    pub autostart: bool,
    /// Ask GitHub once a day whether there is a newer version.
    pub updates: bool,
    /// `auto`, `color`, `light` or `dark`.
    pub tray_icon: String,
    /// Which of the three profiles rates the waystones: 0, 1 or 2. Each is for another character or way to play.
    pub map_profile: usize,
    /// What the user thinks of a waystone modifier, by its English text. This is the first profile.
    pub map_ratings: BTreeMap<String, Rating>,
    pub map_ratings_2: BTreeMap<String, Rating>,
    pub map_ratings_3: BTreeMap<String, Rating>,
    pub stash: StashConfig,
    pub pictures: PictureConfig,
    pub hud: HudConfig,
    pub gear: GearConfig,
    pub guide: GuideConfig,
    /// The add-ons that may run, by their folder.
    pub plugins: BTreeSet<String>,
    pub texts: Vec<SearchText>,
    /// Each rings once and is gone then.
    pub alarms: Vec<Alarm>,
    /// Opens the list of texts over the game. Empty for none.
    pub texts_key: String,
    /// What can stay open over the game, by its name.
    #[serde(deserialize_with = "all_widgets")]
    pub widgets: BTreeMap<String, WidgetConfig>,
    /// Tells how dangerous a waystone is, without a price. Empty for none.
    pub maps_key: String,
    /// Arranges the widgets, and lets go of them again. Empty for none.
    pub widgets_key: String,
    pub ai: AiConfig,
    /// Let AI programs use Devisio through `devisio mcp`.
    pub mcp: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: system_language().into(),
            league: String::new(),
            // Free in both key layouts of the game, and in reach of a hand on WASD
            price_check_key: "F3".into(),
            toggle_key: "Shift+F2".into(),
            companion_key: "Shift+F3".into(),
            placement: Placement::Game,
            monitor: String::new(),
            scales: BTreeMap::new(),
            opacity: 0.96,
            limit_fields: true,
            side: "center".into(),
            tolerance: 10.0,
            sellers: "instant".into(),
            select_valuable: true,
            count_currency: true,
            close_on_leave: true,
            theme: "classic".into(),
            text_size: 1.0,
            moved: BTreeMap::new(),
            // One covers a part of the game all the time, the other is for programs from elsewhere
            off: BTreeSet::from(["hud".into(), "plugins".into()]),
            read_log: false,
            autostart: false,
            updates: true,
            tray_icon: "auto".into(),
            map_profile: 0,
            map_ratings: BTreeMap::new(),
            map_ratings_2: BTreeMap::new(),
            map_ratings_3: BTreeMap::new(),
            stash: StashConfig::default(),
            pictures: PictureConfig::default(),
            hud: HudConfig::default(),
            gear: GearConfig::default(),
            guide: GuideConfig::default(),
            plugins: BTreeSet::new(),
            texts: Vec::new(),
            alarms: Vec::new(),
            texts_key: String::new(),
            widgets: widgets(),
            maps_key: String::new(),
            widgets_key: String::new(),
            ai: AiConfig::default(),
            mcp: false,
        }
    }
}

fn system_language() -> &'static str {
    let set = |name: &&str| std::env::var(name).is_ok_and(|v| !v.is_empty());
    let name = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find(|n| set(n));
    name.and_then(|n| std::env::var(n).ok()).map_or("en", |set| language_of(&set))
}

/// The language of the interface for a language of the system, such as `pt_BR.UTF-8`.
fn language_of(set: &str) -> &'static str {
    // Whoever reads the simplified characters gets along better with the traditional ones than with English
    let wanted = if set.starts_with("zh") { "cmn-Hant" } else { set.split(['_', '.', '@']).next().unwrap_or_default() };
    crate::data::languages().find(|lang| *lang == wanted).unwrap_or("en")
}

#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("cannot use {0}: {1}")]
    File(PathBuf, std::io::Error),
    #[error("cannot read {0}: {1}")]
    Format(PathBuf, serde_json::Error),
}

pub fn folder() -> PathBuf {
    let dirs = directories::ProjectDirs::from("", "", "devisio");
    dirs.map_or_else(|| PathBuf::from("."), |d| d.config_dir().to_owned())
}

impl Config {
    pub fn all_ratings(&mut self) -> [&mut BTreeMap<String, Rating>; 3] {
        [&mut self.map_ratings, &mut self.map_ratings_2, &mut self.map_ratings_3]
    }

    /// The ratings of waystone modifiers in the chosen profile.
    pub fn ratings(&self) -> &BTreeMap<String, Rating> {
        match self.map_profile {
            1 => &self.map_ratings_2,
            2 => &self.map_ratings_3,
            _ => &self.map_ratings,
        }
    }

    /// The hotkeys besides those of the texts.
    pub fn own_keys(&self) -> Vec<&str> {
        let keys = [
            &self.price_check_key, &self.toggle_key, &self.stash.key, &self.pictures.key, &self.hud.stopwatch_key,
            &self.hud.reset_key, &self.texts_key, &self.guide.key, &self.companion_key, &self.widgets_key, &self.maps_key,
        ];
        keys.into_iter().chain(self.widgets.values().map(|w| &w.key)).map(String::as_str).collect()
    }

    pub fn load(folder: &std::path::Path) -> Result<Self, ConfigError> {
        let path = folder.join("config.json");
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| ConfigError::Format(path, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(ConfigError::File(path, e)),
        }
    }

    /// Writes a new file and then renames it, so a crash never leaves half a file.
    pub fn save(&self, folder: &std::path::Path) -> Result<(), ConfigError> {
        let path = folder.join("config.json");
        let part = folder.join("config.json.part");
        let text = serde_json::to_string_pretty(self).expect("the settings are plain data");
        let write = || {
            crate::store::private_folder(folder)?;
            std::fs::write(&part, text)?;
            std::fs::rename(&part, &path)
        };
        write().map_err(|e| ConfigError::File(path.clone(), e))
    }
}

/// The size of the interface that fits a monitor of this height. The height is the one after the desktop's own scaling,
/// so this only enlarges where a high resolution runs without one.
pub fn fitting_scale(height: f64) -> f64 {
    let wanted = height / 1440.0;
    (wanted.clamp(0.8, 2.0) * 20.0).round() / 20.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_settings_and_fills_in_new_ones() {
        let folder = std::env::temp_dir().join(format!("devisio-config-{}", std::process::id()));
        assert_eq!(Config::load(&folder).unwrap(), Config::default());
        let mut config = Config { monitor: "DP-3".into(), placement: Placement::Monitor, ..Config::default() };
        config.scales.insert("DP-3".into(), 1.25);
        config.save(&folder).unwrap();
        assert_eq!(Config::load(&folder).unwrap(), config);

        std::fs::write(folder.join("config.json"), r#"{"league":"Standard"}"#).unwrap();
        let old = Config::load(&folder).unwrap();
        assert_eq!((old.league.as_str(), old.price_check_key.as_str()), ("Standard", "F3"));

        // One that an older version did not have is there as well
        std::fs::write(folder.join("config.json"), r#"{"widgets":{"notes":{"shown":true,"x":0.5}}}"#).unwrap();
        let old = Config::load(&folder).unwrap();
        assert_eq!((old.widgets["notes"].shown, old.widgets["notes"].x), (true, 0.5));
        assert_eq!(old.widgets["wealth"], Config::default().widgets["wealth"]);

        std::fs::write(folder.join("config.json"), "{").unwrap();
        assert!(matches!(Config::load(&folder), Err(ConfigError::Format(..))));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn speaks_the_language_of_the_system() {
        for (set, wanted) in [("de_AT.UTF-8", "de"), ("pt_BR.UTF-8", "pt"), ("zh_CN.UTF-8", "cmn-Hant"), ("ja", "ja"), ("C.UTF-8", "en"), ("it_IT@euro", "en"), ("", "en")] {
            assert_eq!(language_of(set), wanted, "{set}");
        }
    }

    #[test]
    fn fits_the_monitor() {
        assert_eq!(fitting_scale(2160.0 / 1.5), 1.0);
        assert_eq!(fitting_scale(2880.0 / 2.0), 1.0);
        assert_eq!(fitting_scale(2160.0), 1.5);
        assert_eq!(fitting_scale(1080.0), 0.8);
    }
}
