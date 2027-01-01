//! Searches on the official trade site.

use crate::estimate::{exchange_rate, Ask};
use crate::filters::StatFilter;
use crate::learned::{number, Learned};
use crate::item::*;
use crate::lists::TradeLists;
use crate::ratelimit::RateLimiter;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

const SITE: &str = "https://www.pathofexile.com";
const USER_AGENT: &str = concat!("Devisio/", env!("CARGO_PKG_VERSION"));
/// Names the searches that Devisio makes by itself, so that the site can refuse them without the price checks.
const BACKGROUND_AGENT: &str = concat!("Devisio-background/", env!("CARGO_PKG_VERSION"));
/// The site returns at most this many listings per request.
pub const PER_FETCH: usize = 10;
const ENOUGH_TO_AGREE: usize = 8;
/// How much more than the cheapest the others ask at most.
const AGREEMENT: f64 = 1.1;
/// The same while few requests are left.
const ROUGH_AGREEMENT: f64 = 1.3;
/// What the user waits at most for a search that only makes the price better.
const SHORT_WAIT: Duration = Duration::from_secs(3);
/// A longer wait is shown to the user instead.
const LONGEST_WAIT: Duration = Duration::from_secs(12);
/// Nobody looks at a request in the background.
const LONGEST_BACKGROUND_WAIT: Duration = Duration::from_secs(90);
const RATE_AGE: Duration = Duration::from_secs(3600);
const CACHE_AGE: Duration = Duration::from_secs(300);
/// After this the site is asked again for a rate that it did not have.
const NO_RATE_AGE: Duration = Duration::from_secs(60);

/// The lock stays usable after a panic, since all that it protects is plain data.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Unlike `Instant`, this also counts the time the computer sleeps. A clock that was set back makes everything old.
fn is_younger(at: SystemTime, age: Duration) -> bool {
    at.elapsed().is_ok_and(|passed| passed < age)
}

#[derive(Debug, thiserror::Error)]
pub enum TradeError {
    #[error("the trade site allows the next request in {0} s")]
    Limited(u64),
    #[error("the trade site answered: {0}")]
    Site(String),
    /// The site cannot do this search, and will not later either.
    #[error("the trade site refused this: {0}")]
    Refused(String),
    #[error("cannot reach the trade site: {0}")]
    Network(String),
}

impl TradeError {
    /// The search has more filters than the site allows without an account.
    pub fn is_too_complex(&self) -> bool {
        matches!(self, Self::Refused(why) if why.contains("too complex"))
    }
}

type Result<T> = std::result::Result<T, TradeError>;

/// Which sellers a search includes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sellers {
    /// Instant buyout.
    Instant,
    Online,
    Any,
}

/// What the user can change about a search besides the stats.
#[derive(Debug, Clone)]
pub struct Search {
    pub sellers: Sellers,
    /// Search the category instead of the exact base type.
    pub any_base: bool,
    /// Whether items may be corrupted: one of `CORRUPTED`, or empty as it fits the item.
    pub corrupted: String,
    /// Only items of this rarity: one of `RARITIES`, or empty for those that fit the item.
    pub rarity: String,
    pub min_item_level: Option<u32>,
    pub min_quality: Option<i32>,
    pub min_gem_level: Option<u32>,
    pub min_sockets: Option<u32>,
    /// In Exalted Orbs. The trade site converts the other currencies.
    pub max_price: Option<f64>,
    /// Only what was listed in this time: one of `LISTED`, or empty for any.
    pub listed: String,
    /// Only what sellers ask this for: one of `PAID_WITH`, or empty for any.
    pub paid_with: String,
}

/// Unidentified items from this tier on are worth more than others.
const GOOD_TIER: u32 = 5;
/// Up to this tier a modifier of an offer tells what a buyer pays for it.
const GOOD_TIER_OF_MODIFIER: u32 = 3;
/// No modifier of equipment needs a higher item level.
const HIGHEST_NEED: u32 = 82;

/// The names of the trade site for how long ago something was listed.
pub const LISTED: &[&str] = &["1day", "3days", "1week", "2weeks", "1month", "2months"];
pub const CORRUPTED: &[&str] = &["any", "no", "yes"];
/// The last one stands for all three before it.
pub const RARITIES: &[&str] = &["normal", "magic", "rare", "nonunique"];
pub const PAID_WITH: &[&str] = &["exalted", "chaos", "divine", "exalted_divine"];

impl Search {
    pub fn for_item(item: &Item) -> Self {
        let is_gem = item.in_category(GEM);
        let is_equipment = item.rarity.is_some_and(|r| r != Rarity::Unique);
        let has_category = item.category.as_deref().and_then(trade_category).is_some();
        let sockets = item.sockets.unwrap_or(0);
        // Nothing but the base and the level tells what an unidentified item can become
        let is_open = item.unidentified && is_equipment && !item.has_category("Map");
        Self {
            sellers: Sellers::Instant,
            // A charm, a tablet and a white item are worth what their base does
            any_base: is_equipment && has_category && !item.in_category(&["Charm", "TowerAugment"]) && item.rarity != Some(Rarity::Normal) && !is_open,
            corrupted: usual_corruption(item).into(),
            rarity: String::new(),
            min_item_level: item.item_level.filter(|l| (item.rarity == Some(Rarity::Normal) || is_open) && *l >= 75).map(|l| if is_open { l.min(HIGHEST_NEED) } else { l }),
            min_quality: item.quality.filter(|q| if is_gem { *q >= 16 } else if item.has_category("Charm") { *q >= 10 } else { *q > 20 && item.rarity != Some(Rarity::Rare) }),
            min_gem_level: item.gem_level.filter(|l| *l >= 19),
            min_sockets: if is_gem {
                Some(sockets).filter(|s| *s >= 3)
            } else {
                Some(sockets).filter(|s| *s > crate::filters::max_sockets(item))
            },
            max_price: None,
            listed: String::new(),
            paid_with: String::new(),
        }
    }
}

/// A buyer of a corrupted item also takes one that is not, but not the other way round.
fn usual_corruption(item: &Item) -> &'static str {
    let is_gear = item.rarity.is_some() || item.in_category(GEM);
    if is_gear && !item.unmodifiable && !item.has_category("Map") && !item.corrupted { "no" } else { "any" }
}

fn set(filters: &mut Map<String, Value>, group: &str, name: &str, value: Value) {
    let group = filters.entry(group).or_insert_with(|| json!({ "filters": {} }));
    let entry = &mut group["filters"][name];
    match (entry.as_object_mut(), value) {
        (Some(old), Value::Object(new)) => old.extend(new),
        (_, value) => *entry = value,
    }
}

/// The filter group and name of a property such as `item.armour`.
fn property_name(id: &str) -> Option<(&'static str, String)> {
    if let Some(map) = id.strip_prefix("map.") {
        return Some(("map_filters", map.to_owned()));
    }
    let name = match id.strip_prefix("item.")? {
        "armour" => "ar",
        "evasion_rating" => "ev",
        "energy_shield" => "es",
        "runic_ward" => "ward",
        "block" => "block",
        "total_dps" => "dps",
        "physical_dps" => "pdps",
        "elemental_dps" => "edps",
        "crit" => "crit",
        "aps" => "aps",
        "spirit" => "spirit",
        "reload_time" => "reload_time",
        _ => return None,
    };
    Some(("equipment_filters", name.to_owned()))
}

fn ends(filter: &StatFilter) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(range) = &filter.range {
        let (min, max) = if range.inverted {
            (range.max.map(|v| -v), range.min.map(|v| -v))
        } else {
            (range.min, range.max)
        };
        for (key, value) in [("min", min), ("max", max)] {
            if let Some(value) = value {
                out.insert(key.into(), json!(value));
            }
        }
    }
    out
}

/// Magic items that nobody crafts into rare ones to wear.
const NO_BASE: &[&str] = &["Map", "TowerAugment", "Flask", "Charm"];

/// The body of a search request.
pub fn query(item: &Item, search: &Search, stats: &[StatFilter]) -> Value {
    let mut filters = Map::new();
    let mut query = Map::new();
    let status = match search.sellers {
        Sellers::Instant => "securable",
        Sellers::Online => "online",
        Sellers::Any => "any",
    };
    query.insert("status".into(), json!({ "option": status }));

    let is_unique = item.rarity == Some(Rarity::Unique);
    let category = item.category.as_deref().and_then(trade_category);
    match (&item.info.unique, category) {
        (Some(unique), _) => {
            query.insert("name".into(), json!(item.info.ref_name));
            query.insert("type".into(), json!(unique.base));
        }
        (None, Some(category)) if search.any_base => {
            set(&mut filters, "type_filters", "category", json!({ "option": category }));
        }
        _ => {
            query.insert("type".into(), json!(item.info.ref_name));
        }
    }
    // A rare jewel or tablet has more modifiers. Rare items with the same modifier can be cheap, but only a magic one can still be crafted on
    let is_magic_base = || !item.corrupted && !item.in_category(NO_BASE) && crate::filters::has_top_modifier(stats);
    let is_magic_only = item.rarity == Some(Rarity::Magic) && (item.in_category(&["Jewel", "TowerAugment"]) || is_magic_base());
    if item.foil {
        set(&mut filters, "type_filters", "rarity", json!({ "option": "uniquefoil" }));
    } else if is_unique && item.info.unique.is_none() {
        // Not identified, so only its base has a name
        set(&mut filters, "type_filters", "rarity", json!({ "option": "unique" }));
    } else if is_magic_only || (item.rarity == Some(Rarity::Normal) && !search.any_base) {
        let rarity = if is_magic_only { "magic" } else { "normal" };
        set(&mut filters, "type_filters", "rarity", json!({ "option": rarity }));
    } else if item.rarity.is_some() && !is_unique {
        set(&mut filters, "type_filters", "rarity", json!({ "option": "nonunique" }));
    }
    if RARITIES.contains(&search.rarity.as_str()) && item.rarity.is_some() && !is_unique {
        set(&mut filters, "type_filters", "rarity", json!({ "option": search.rarity }));
    }

    let minimums = [
        ("type_filters", "ilvl", search.min_item_level.map(i64::from)),
        ("type_filters", "quality", search.min_quality.map(i64::from)),
        ("misc_filters", "gem_level", search.min_gem_level.map(i64::from)),
        if item.in_category(GEM) {
            ("misc_filters", "gem_sockets", search.min_sockets.map(i64::from))
        } else {
            ("equipment_filters", "rune_sockets", search.min_sockets.map(i64::from))
        },
    ];
    for (group, name, min) in minimums {
        if let Some(min) = min {
            set(&mut filters, group, name, json!({ "min": min }));
        }
    }
    if let Some(max) = search.max_price {
        set(&mut filters, "trade_filters", "price", json!({ "max": max.ceil() }));
    } else if PAID_WITH.contains(&search.paid_with.as_str()) {
        // Together with a highest price it would change what that price means
        set(&mut filters, "trade_filters", "price", json!({ "option": search.paid_with }));
    }
    if LISTED.contains(&search.listed.as_str()) {
        set(&mut filters, "trade_filters", "indexed", json!({ "option": search.listed }));
    }
    if let Some(tier) = item.map_tier {
        set(&mut filters, "map_filters", "map_tier", json!({ "min": tier, "max": tier }));
    }
    if let Some(level) = item.area_level {
        set(&mut filters, "misc_filters", "area_level", json!({ "min": level }));
    }
    if item.unidentified {
        set(&mut filters, "misc_filters", "identified", json!({ "option": "false" }));
        if let Some(tier) = item.unidentified_tier.filter(|tier| *tier >= GOOD_TIER) {
            set(&mut filters, "misc_filters", "unidentified_tier", json!({ "min": tier }));
        }
    }
    match Some(search.corrupted.as_str()).filter(|c| CORRUPTED.contains(c)).unwrap_or_else(|| usual_corruption(item)) {
        "no" => set(&mut filters, "misc_filters", "corrupted", json!({ "option": "false" })),
        "yes" => set(&mut filters, "misc_filters", "corrupted", json!({ "option": "true" })),
        _ => {}
    }
    let is_gear = item.rarity.is_some() || item.in_category(GEM);
    if is_gear && !item.unmodifiable && !item.has_category("Map") {
        if !item.mirrored {
            set(&mut filters, "misc_filters", "mirrored", json!({ "option": "false" }));
        }
        if !item.sanctified && !item.corrupted {
            set(&mut filters, "misc_filters", "sanctified", json!({ "option": "false" }));
        }
    }

    let (mut all, mut none, mut groups) = (Vec::new(), Vec::new(), Vec::new());
    for stat in stats.iter().filter(|s| s.enabled) {
        if let Some((group, name)) = property_name(&stat.ids[0]) {
            set(&mut filters, group, &name, Value::Object(ends(stat)));
            continue;
        }
        let entry = |id: &String| {
            let id = stat.option.map_or(id.clone(), |option| format!("{id}|{option}"));
            json!({ "id": id, "value": ends(stat) })
        };
        if stat.not {
            none.extend(stat.ids.iter().map(entry));
        } else if let [id] = stat.ids.as_slice() {
            all.push(entry(id));
        } else {
            let any: Vec<Value> = stat.ids.iter().map(entry).collect();
            groups.push(json!({ "type": "count", "value": { "min": 1 }, "filters": any }));
        }
    }
    let mut stats = vec![json!({ "type": "and", "filters": all })];
    if !none.is_empty() {
        stats.push(json!({ "type": "not", "filters": none }));
    }
    stats.append(&mut groups);
    query.insert("stats".into(), json!(stats));
    query.insert("filters".into(), Value::Object(filters));
    json!({ "query": query, "sort": { "price": "asc" } })
}

/// The address that shows the same search in a browser.
pub fn browser_url(league: &str, id: &str, is_exchange: bool) -> String {
    let kind = if is_exchange { "exchange" } else { "search" };
    format!("{SITE}/trade2/{kind}/poe2/{}/{id}", encode(league))
}

fn encode(text: &str) -> String {
    let byte = |b: u8| match b {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => char::from(b).to_string(),
        _ => format!("%{b:02X}"),
    };
    text.bytes().map(byte).collect()
}

/// A modifier of an offer.
#[derive(Debug, Clone, PartialEq)]
pub struct Trait {
    pub stat: u64,
    /// One of the better tiers.
    pub is_good: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    pub id: String,
    pub traits: Vec<Trait>,
    pub amount: f64,
    pub currency: String,
    /// In Exalted Orbs, when the rate of the currency is known.
    pub exalted: Option<f64>,
    pub seller: String,
    /// The user sells it, so it tells nothing about what others ask.
    pub mine: bool,
    pub online: bool,
    pub instant: bool,
    /// Seconds since it was listed.
    pub age: f64,
    pub item_level: Option<u64>,
    pub quality: Option<String>,
    pub corrupted: bool,
    /// How many the seller has, for goods of the currency exchange.
    pub stock: Option<u64>,
    pub mods: Vec<String>,
}

impl Listing {
    pub fn ask(&self) -> Option<Ask> {
        Some(Ask { seller: self.seller.clone(), price: self.exalted?, age: self.age, instant: self.instant })
    }
}

/// Whether so many sellers ask nearly the same that the price is clear.
fn do_agree(listings: &[Listing], limit: f64) -> bool {
    let Some(first) = listings.first() else { return false };
    let sellers: HashSet<&str> = listings.iter().map(|l| l.seller.as_str()).collect();
    let is_near = |l: &Listing| l.instant && l.currency == first.currency && l.amount <= first.amount * limit;
    sellers.len() >= ENOUGH_TO_AGREE && listings.iter().all(is_near)
}

#[derive(Debug, Clone)]
pub struct Listings {
    pub id: String,
    pub total: usize,
    pub is_exchange: bool,
    /// Some of the cheapest ones could not be loaded.
    pub is_partial: bool,
    pub listings: Vec<Listing>,
}

/// The game writes `[Resistances|Cold Resistance]` for text with an explanation.
pub fn without_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let Some(len) = rest[start..].find(']') else { break };
        out.push_str(&rest[..start]);
        let link = &rest[start + 1..start + len];
        out.push_str(link.split_once('|').map_or(link, |(_, shown)| shown));
        rest = &rest[start + len + 1..];
    }
    out + rest
}

fn age(indexed: &Value, now: OffsetDateTime) -> f64 {
    let at = indexed.as_str().and_then(|t| OffsetDateTime::parse(t, &Rfc3339).ok());
    at.map_or(0.0, |at| (now - at).as_seconds_f64().max(0.0))
}

fn read_listing(result: &Value, now: OffsetDateTime) -> Option<Listing> {
    let (listing, item) = (&result["listing"], &result["item"]);
    let price = &listing["price"];
    let lines = |key: &str| {
        let mods = item[key].as_array().into_iter().flatten();
        mods.filter_map(|m| m.as_str().or(m["description"].as_str())).map(without_links).collect::<Vec<_>>()
    };
    let own = ["explicitMods", "fracturedMods", "craftedMods", "desecratedMods"].iter().flat_map(|key| item[*key].as_array().into_iter().flatten());
    let one = |modifier: &Value| {
        // Several modifiers can make one line. A tier reads like `P3`, and a jewel has none
        let tiers = modifier["mods"].as_array().into_iter().flatten().filter_map(|m| m["tier"].as_str()?.trim_start_matches(char::is_alphabetic).parse::<u32>().ok());
        Some(Trait { stat: number(modifier["hash"].as_str()?)?, is_good: tiers.min().is_none_or(|tier| tier <= GOOD_TIER_OF_MODIFIER) })
    };
    let kinds = ["enchantMods", "runeMods", "implicitMods", "fracturedMods", "explicitMods", "craftedMods", "desecratedMods"];
    let quality = item["properties"].as_array().into_iter().flatten().find(|p| p["type"] == 6);
    Some(Listing {
        amount: price["amount"].as_f64()?,
        currency: price["currency"].as_str()?.to_owned(),
        exalted: None,
        seller: listing["account"]["name"].as_str().unwrap_or("?").to_owned(),
        mine: false,
        online: !listing["account"]["online"].is_null(),
        instant: !listing["fee"].is_null(),
        age: age(&listing["indexed"], now),
        item_level: item["ilvl"].as_u64().filter(|l| *l > 0),
        quality: quality.and_then(|q| q["values"][0][0].as_str()).map(str::to_owned),
        corrupted: item["corrupted"].as_bool().unwrap_or(false),
        stock: None,
        mods: kinds.iter().flat_map(|k| lines(k)).collect(),
        id: result["id"].as_str().unwrap_or_default().to_owned(),
        traits: own.filter_map(one).collect(),
    })
}

fn read_offer(result: &Value, now: OffsetDateTime) -> Option<Listing> {
    let listing = &result["listing"];
    let offer = &listing["offers"][0];
    let per_item = offer["exchange"]["amount"].as_f64()? / offer["item"]["amount"].as_f64().filter(|a| *a > 0.0)?;
    Some(Listing {
        amount: per_item,
        currency: offer["exchange"]["currency"].as_str()?.to_owned(),
        exalted: None,
        seller: listing["account"]["name"].as_str().unwrap_or("?").to_owned(),
        mine: false,
        online: !listing["account"]["online"].is_null(),
        instant: false,
        age: age(&listing["indexed"], now),
        item_level: None,
        quality: None,
        corrupted: false,
        stock: offer["item"]["stock"].as_u64(),
        mods: Vec::new(),
        ..Listing::default()
    })
}

#[derive(Serialize, Deserialize)]
struct Limits {
    search: RateLimiter,
    fetch: RateLimiter,
    exchange: RateLimiter,
    #[serde(default = "RateLimiter::generous")]
    data: RateLimiter,
    /// Counts each request, whatever it asks for.
    #[serde(default = "RateLimiter::whole")]
    whole: RateLimiter,
}

impl Default for Limits {
    fn default() -> Self {
        let one = RateLimiter::default;
        Self { search: one(), fetch: one(), exchange: one(), data: RateLimiter::generous(), whole: RateLimiter::whole() }
    }
}

#[derive(Clone, Copy)]
enum Policy {
    Search,
    Fetch,
    Exchange,
    /// The lists of leagues, items and stats.
    Data,
}

impl Limits {
    fn is_sane(&self) -> bool {
        [&self.search, &self.fetch, &self.exchange, &self.data, &self.whole].iter().all(|limiter| limiter.is_sane())
    }

    /// How long the next request must wait. One that need not wait counts as sent.
    fn take(&mut self, policy: Policy, is_background: bool, now: u64) -> Duration {
        self.whole.follow_clock(now);
        self.of(policy).follow_clock(now);
        let wait = |limiter: &RateLimiter| if is_background { limiter.background_wait(now) } else { limiter.wait(now) };
        let wait = wait(&self.whole).max(wait(self.of(policy)));
        if wait.is_zero() {
            self.whole.sent(now);
            self.of(policy).sent(now);
        }
        wait
    }

    fn have_room(&self, now: u64) -> bool {
        !self.whole.is_scarce(now) && self.whole.wait(now).max(self.search.wait(now)) <= SHORT_WAIT
    }

    fn of(&mut self, policy: Policy) -> &mut RateLimiter {
        match policy {
            Policy::Search => &mut self.search,
            Policy::Fetch => &mut self.fetch,
            Policy::Exchange => &mut self.exchange,
            Policy::Data => &mut self.data,
        }
    }
}

/// The limits of one program, or of all that use the same file.
#[derive(Default)]
struct SharedLimits {
    own: Mutex<Limits>,
    file: Option<PathBuf>,
}

impl SharedLimits {
    /// Runs `change` while no other program can use the limits. Without a usable file they only hold for this program.
    fn with<T>(&self, change: impl FnOnce(&mut Limits, u64) -> T) -> T {
        let mut limits = lock(&self.own);
        let open = |path: &PathBuf| {
            crate::store::private_folder(path.parent()?).ok()?;
            let file = File::options().read(true).write(true).create(true).truncate(false).open(path).ok()?;
            file.lock().ok()?;
            Some(file)
        };
        let mut file = self.file.as_ref().and_then(open);
        if let Some(file) = &mut file {
            let mut text = String::new();
            if let Some(shared) = file.read_to_string(&mut text).ok().and_then(|_| serde_json::from_str::<Limits>(&text).ok()).filter(Limits::is_sane) {
                *limits = shared;
                limits.whole.keep_rules(RateLimiter::whole());
            }
        }
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
        let result = change(&mut limits, now);
        if let Some(file) = &mut file {
            let text = serde_json::to_string(&*limits).expect("the limits are plain data");
            let write = file.rewind().and_then(|()| file.set_len(0)).and_then(|()| file.write_all(text.as_bytes()));
            if let Err(e) = write {
                log::warn!("cannot share the limits of the trade site: {e}");
            }
        }
        result
    }
}

struct TradedRates {
    league: String,
    /// When they were set.
    at: SystemTime,
    rates: HashMap<String, f64>,
}

/// Talks to the trade site. Calls block, so the app makes them on its own thread.
#[derive(Clone)]
pub struct TradeClient {
    shared: Arc<Shared>,
    is_background: bool,
}

/// The site sends 100, far more than anyone asks for.
const MOST_IDS: usize = 40;

/// The answer to a search: the ids of the cheapest offers, and how many there are.
#[derive(Clone)]
struct Found {
    id: String,
    total: usize,
    ids: Vec<String>,
}

pub struct Shared {
    site: String,
    agent: ureq::Agent,
    limits: SharedLimits,
    cache: Mutex<HashMap<String, (SystemTime, Listings)>>,
    /// What searches found, before anyone asks for the offers.
    found: Mutex<HashMap<String, (SystemTime, Found)>>,
    rates: Mutex<HashMap<(String, String), (SystemTime, Option<f64>)>>,
    /// The rates of one league from the trades of the exchange, by the trade id of the currency.
    traded: Mutex<Option<TradedRates>>,
    /// The account of the user, or nothing while it is unknown.
    account: Mutex<String>,
    /// What the offers so far told about the modifiers, or nothing while the user does not want that.
    learned: Mutex<Option<Learned>>,
}

impl Deref for TradeClient {
    type Target = Shared;

    fn deref(&self) -> &Shared {
        &self.shared
    }
}

impl Default for TradeClient {
    fn default() -> Self {
        Self::with(SharedLimits::default())
    }
}

impl TradeClient {
    /// `DEVISIO_TRADE_SITE` replaces the address, so that tests of the interface do not use up the limits of the site.
    fn with(limits: SharedLimits) -> Self {
        let site = std::env::var("DEVISIO_TRADE_SITE").unwrap_or_else(|_| SITE.to_owned());
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(15)))
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .https_only(site == SITE)
            .build();
        let shared = Shared {
            site,
            agent: config.into(),
            limits,
            cache: Mutex::default(),
            found: Mutex::default(),
            rates: Mutex::default(),
            traded: Mutex::default(),
            account: Mutex::default(),
            learned: Mutex::default(),
        };
        Self { shared: Arc::new(shared), is_background: false }
    }

    /// The same client for searches that no one waits for. They leave room for those of the user.
    pub fn background(&self) -> Self {
        Self { is_background: true, ..self.clone() }
    }

    /// All programs of Devisio share the limits of the trade site, since it counts them together.
    pub fn of_user() -> Self {
        match directories::ProjectDirs::from("", "", "devisio") {
            Some(dirs) => Self::sharing(dirs.cache_dir().join("limits.json")),
            None => Self::default(),
        }
    }

    /// Shares the limits with all other programs that use the file.
    pub fn sharing(file: PathBuf) -> Self {
        Self::with(SharedLimits { file: Some(file), ..SharedLimits::default() })
    }

    fn request(&self, policy: Policy, path: &str, body: Option<&Value>) -> Result<Value> {
        // Another program can take the free place each time
        let deadline = Instant::now() + if self.is_background { LONGEST_BACKGROUND_WAIT } else { LONGEST_WAIT };
        loop {
            let wait = self.limits.with(|limits, now| limits.take(policy, self.is_background, now));
            if wait.is_zero() {
                break;
            }
            if Instant::now() + wait > deadline {
                return Err(TradeError::Limited(wait.as_secs() + 1));
            }
            std::thread::sleep(wait);
        }
        let url = format!("{}/api/trade2/{path}", self.site);
        let name = if self.is_background { BACKGROUND_AGENT } else { USER_AGENT };
        let answer = match body {
            Some(body) => self.agent.post(&url).header("User-Agent", name).header("Accept", "application/json").send_json(body),
            None => self.agent.get(&url).header("User-Agent", name).header("Accept", "application/json").call(),
        };
        let mut answer = answer.map_err(|e| TradeError::Network(e.to_string()))?;
        let status = answer.status();
        let headers = answer.headers();
        let read = |name: &str| headers.get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
        // A refusal without rules comes from the whole site, whatever one asks for
        let is_for_all = status.as_u16() == 429 && read("x-rate-limit-rules").is_none();
        let all = [Policy::Search, Policy::Fetch, Policy::Exchange, Policy::Data];
        let answered = if is_for_all { &all[..] } else { &[policy] };
        self.limits.with(|limits, now| answered.iter().for_each(|p| limits.of(*p).answered(now, read)));
        if status.as_u16() == 429 {
            let wait = self.limits.with(|limits, now| {
                answered.iter().for_each(|p| limits.of(*p).refused(now, !is_for_all));
                if is_for_all {
                    log::warn!("the trade site blocked all requests after {}", limits.whole.counts(now));
                }
                limits.of(policy).wait(now)
            });
            return Err(TradeError::Limited(wait.as_secs() + 1));
        }
        let body = answer.body_mut().with_config().limit(32 << 20).read_json::<Value>();
        if let Ok(Some(message)) = body.as_ref().map(|b| b["error"]["message"].as_str()) {
            let is_final = status.as_u16() == 400;
            return Err(if is_final { TradeError::Refused(message.to_owned()) } else { TradeError::Site(message.to_owned()) });
        }
        if !status.is_success() {
            return Err(TradeError::Site(format!("HTTP {status}")));
        }
        body.map_err(|e| TradeError::Site(e.to_string()))
    }

    fn cached(&self, key: &str, load: impl FnOnce() -> Result<Listings>) -> Result<Listings> {
        let hit = lock(&self.cache).get(key).cloned();
        if let Some((_, listings)) = hit.filter(|(at, _)| is_younger(*at, CACHE_AGE)) {
            return Ok(listings);
        }
        let fresh = load()?;
        let mut cache = lock(&self.cache);
        cache.retain(|_, (at, _)| is_younger(*at, CACHE_AGE));
        if !fresh.is_partial {
            cache.insert(key.to_owned(), (SystemTime::now(), fresh.clone()));
        }
        Ok(fresh)
    }

    /// The leagues of the trade site, the current one first.
    pub fn leagues(&self) -> Result<Vec<String>> {
        let answer = self.request(Policy::Data, "data/leagues", None)?;
        let leagues = answer["result"].as_array().into_iter().flatten();
        let leagues: Vec<String> = leagues.filter(|l| l["realm"] == "poe2").filter_map(|l| l["id"].as_str().map(str::to_owned)).collect();
        // It happens during maintenance, and must not take the place of a good list
        if leagues.is_empty() { Err(TradeError::Site("no leagues".into())) } else { Ok(leagues) }
    }

    pub fn lists(&self) -> Result<TradeLists> {
        let items = self.request(Policy::Data, "data/items", None)?.to_string();
        let stats = self.request(Policy::Data, "data/stats", None)?.to_string();
        TradeLists::read(&items, &stats).map_err(|e| TradeError::Site(e.to_string()))
    }

    fn look(&self, league: &str, query: &Value) -> Result<Found> {
        let key = format!("{league}{query}");
        let hit = lock(&self.found).get(&key).cloned();
        if let Some((_, found)) = hit.filter(|(at, _)| is_younger(*at, CACHE_AGE)) {
            return Ok(found);
        }
        let answer = self.request(Policy::Search, &format!("search/poe2/{}", encode(league)), Some(query))?;
        let ids: Vec<String> = answer["result"].as_array().into_iter().flatten().filter_map(|id| id.as_str().map(str::to_owned)).collect();
        let total = answer["total"].as_u64().unwrap_or(ids.len() as u64) as usize;
        let ids = ids.into_iter().take(MOST_IDS).collect();
        let found = Found { id: answer["id"].as_str().unwrap_or_default().to_owned(), total, ids };
        let mut kept = lock(&self.found);
        kept.retain(|_, (at, _)| is_younger(*at, CACHE_AGE));
        kept.insert(key, (SystemTime::now(), found.clone()));
        Ok(found)
    }

    /// How many items a search finds. A `search` for the same right after it needs only the requests for the offers.
    pub fn count(&self, league: &str, query: &Value) -> Result<usize> {
        self.look(league, query).map(|found| found.total)
    }

    /// Whether one more search is worth it: the user does not wait long for it, and enough is left for the next items.
    pub fn has_room(&self) -> bool {
        self.is_background || self.limits.with(|limits, now| limits.have_room(now))
    }

    /// Finds the cheapest listings, at most `count`.
    pub fn search(&self, league: &str, query: &Value, count: usize) -> Result<Listings> {
        let mut found = self.cached(&format!("{league}{count}{query}"), || {
            let Found { id, total, mut ids } = self.look(league, query)?;
            ids.truncate(count);
            let (mut listings, mut is_partial) = (Vec::new(), false);
            for part in ids.chunks(PER_FETCH) {
                let page = self.request(Policy::Fetch, &format!("fetch/{}?query={id}&realm=poe2", part.join(",")), None);
                match page {
                    Ok(page) => {
                        let now = OffsetDateTime::now_utc();
                        listings.extend(page["result"].as_array().into_iter().flatten().filter_map(|r| read_listing(r, now)));
                        // The next ones cost a request and would hardly move the price
                        let limit = if self.limits.with(|limits, now| limits.whole.is_scarce(now)) { ROUGH_AGREEMENT } else { AGREEMENT };
                        if do_agree(&listings, limit) {
                            break;
                        }
                    }
                    // Some listings are better than none
                    Err(e) if !listings.is_empty() => {
                        log::warn!("only {} listings: {e}", listings.len());
                        is_partial = true;
                        break;
                    }
                    Err(e) => return Err(e),
                }
            }
            Ok(Listings { id, total, is_exchange: false, is_partial, listings })
        })?;
        self.convert(league, &mut found.listings);
        Ok(found)
    }

    /// The listings of one account by its own query: the id of the search, the ids of the listings and how many there are.
    pub fn account_search(&self, league: &str, query: &Value) -> Result<(String, Vec<String>, usize)> {
        let answer = self.request(Policy::Search, &format!("search/poe2/{}", encode(league)), Some(query))?;
        let ids: Vec<String> = answer["result"].as_array().into_iter().flatten().filter_map(|id| id.as_str().map(str::to_owned)).collect();
        let total = answer["total"].as_u64().unwrap_or(ids.len() as u64) as usize;
        Ok((answer["id"].as_str().unwrap_or_default().to_owned(), ids, total))
    }

    /// At most `PER_FETCH` listings of a search as the site sends them.
    pub fn account_fetch(&self, search: &str, ids: &[String]) -> Result<Vec<Value>> {
        let page = self.request(Policy::Fetch, &format!("fetch/{}?query={search}&realm=poe2", ids.join(",")), None)?;
        Ok(page["result"].as_array().cloned().unwrap_or_default())
    }

    /// Finds the cheapest offers for goods such as currency.
    pub fn exchange(&self, league: &str, want: &str, minimum: u32) -> Result<Listings> {
        let have: Vec<&str> = ["exalted", "divine", "chaos"].into_iter().filter(|h| *h != want).collect();
        let mut found = self.offers(league, want, &have, minimum)?;
        self.convert(league, &mut found.listings);
        found.listings.sort_by(|a, b| a.exalted.unwrap_or(f64::MAX).total_cmp(&b.exalted.unwrap_or(f64::MAX)));
        Ok(found)
    }

    fn offers(&self, league: &str, want: &str, have: &[&str], minimum: u32) -> Result<Listings> {
        let body = json!({
            "engine": "new",
            "query": { "have": have, "want": [want], "status": { "option": "online" }, "minimum": minimum.max(1) },
            "sort": { "have": "asc" },
        });
        self.cached(&format!("{league}{body}"), || {
            let answer = self.request(Policy::Exchange, &format!("exchange/poe2/{}", encode(league)), Some(&body))?;
            let now = OffsetDateTime::now_utc();
            let results = answer["result"].as_object().into_iter().flat_map(|r| r.values());
            Ok(Listings {
                id: answer["id"].as_str().unwrap_or_default().to_owned(),
                total: answer["total"].as_u64().unwrap_or(0) as usize,
                is_exchange: true,
                is_partial: false,
                listings: results.filter_map(|r| read_offer(r, now)).collect(),
            })
        })
    }

    fn convert(&self, league: &str, listings: &mut [Listing]) {
        let mut rates: HashMap<String, Option<f64>> = HashMap::new();
        let account = lock(&self.account).clone();
        for listing in listings {
            listing.mine = !account.is_empty() && listing.seller.eq_ignore_ascii_case(&account);
            let rate = *rates.entry(listing.currency.clone()).or_insert_with(|| self.rate(league, &listing.currency));
            listing.exalted = rate.map(|rate| rate * listing.amount);
        }
    }

    /// Starts with what was learned before, or stops learning.
    pub fn set_learned(&self, learned: Option<Learned>) {
        *lock(&self.learned) = learned;
    }

    /// What was learned, when that is more than at the last time this was asked.
    pub fn newly_learned(&self) -> Option<Learned> {
        let mut learned = lock(&self.learned);
        let learned = learned.as_mut().filter(|learned| learned.is_new)?;
        learned.is_new = false;
        Some(learned.clone())
    }

    /// Looks at what was learned, without a copy of it.
    pub fn with_learned<T>(&self, look: impl FnOnce(Option<&Learned>) -> T) -> T {
        look(lock(&self.learned).as_ref())
    }

    /// Lets it learn from the offers of a search.
    pub fn learn(&self, league: &str, category: &str, offers: &[Listing]) {
        if let Some(learned) = lock(&self.learned).as_mut() {
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
            learned.learn(league, category, offers, now);
        }
    }

    /// Whose listings are those of the user.
    pub fn set_account(&self, account: &str) {
        account.trim().clone_into(&mut lock(&self.account));
    }

    /// Rates that need no request to the trade site. They count for an hour.
    pub fn set_traded(&self, league: &str, rates: HashMap<String, f64>) {
        *lock(&self.traded) = Some(TradedRates { league: league.to_owned(), at: SystemTime::now(), rates });
    }

    /// Gets a public file of Grinding Gear Games that has nothing to do with the trade site and its limits.
    pub fn public(&self, url: &str) -> Result<Value> {
        let url = match self.site == SITE {
            true => url.to_owned(),
            // The tests have their own copy
            false => format!("{}/public/{}", self.site, url.rsplit('/').next().unwrap_or_default()),
        };
        let mut answer = self.agent.get(&url).call().map_err(|e| TradeError::Network(e.to_string()))?;
        if !answer.status().is_success() {
            return Err(TradeError::Site(format!("HTTP {}", answer.status())));
        }
        answer.body_mut().with_config().limit(32 << 20).read_json().map_err(|e| TradeError::Site(e.to_string()))
    }

    /// The value of one unit of the currency in Exalted Orbs, at most an hour old.
    pub fn rate(&self, league: &str, currency: &str) -> Option<f64> {
        if currency == "exalted" {
            return Some(1.0);
        }
        let traded = |known: &TradedRates| {
            let counts = known.league == league && is_younger(known.at, RATE_AGE);
            known.rates.get(currency).copied().filter(|_| counts)
        };
        if let Some(rate) = lock(&self.traded).as_ref().and_then(traded) {
            return Some(rate);
        }
        let key = (league.to_owned(), currency.to_owned());
        let known = lock(&self.rates).get(&key).copied();
        if let Some((_, rate)) = known.filter(|(at, rate)| is_younger(*at, if rate.is_some() { RATE_AGE } else { NO_RATE_AGE })) {
            return rate;
        }
        let rate = match self.offers(league, currency, &["exalted"], 1) {
            Ok(found) => exchange_rate(found.listings.iter().map(|l| l.amount).collect()),
            Err(e) => {
                log::warn!("no rate for {currency}: {e}");
                // Not stored, so that the next price check asks again
                return known.filter(|(at, _)| is_younger(*at, 3 * RATE_AGE)).and_then(|(_, rate)| rate);
            }
        };
        lock(&self.rates).insert(key, (SystemTime::now(), rate));
        rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filters::stat_filters;
    use crate::parser::parse;

    const RING: &str = "Item Class: Rings\nRarity: Rare\nRune Loop\nPrismatic Ring\n--------\nRequires: Level 45\n--------\nItem Level: 79\n--------\n{ Implicit Modifier — Elemental, Fire, Cold, Lightning, Resistance }\n+8(7-10)% to all Elemental Resistances\n--------\n{ Suffix Modifier \"of the Penguin\" (Tier: 7) — Elemental, Cold, Resistance }\n+15(11-15)% to Cold Resistance\n";

    #[test]
    fn limits_the_age_and_the_currency_of_the_offers() {
        let item = parse(RING, &TradeLists::default()).unwrap();
        let filters = |search: Search| query(&item, &search, &[])["query"]["filters"]["trade_filters"]["filters"].clone();
        let all = Search::for_item(&item);
        assert!(filters(all.clone()).is_null());
        let some = Search { listed: "3days".into(), paid_with: "divine".into(), ..all.clone() };
        assert_eq!(filters(some.clone()), json!({ "indexed": { "option": "3days" }, "price": { "option": "divine" } }));
        assert_eq!(filters(Search { max_price: Some(9.2), ..some })["price"], json!({ "max": 10.0 }));
        assert!(filters(Search { listed: "ever".into(), paid_with: "mirror".into(), ..all }).is_null());
    }

    #[test]
    fn searches_a_rare_by_category_and_totals() {
        let item = parse(RING, &TradeLists::default()).unwrap();
        let body = query(&item, &Search::for_item(&item), &stat_filters(&item, 10.0, true));
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["category"]["option"], "accessory.ring");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"], "false");
        assert!(body["query"].get("type").is_none());
        let stat = &body["query"]["stats"][0]["filters"][0];
        assert_eq!(stat["id"], "pseudo.pseudo_total_elemental_resistance");
        assert_eq!(stat["value"]["min"], 35.0);
    }

    #[test]
    fn searches_the_rarity_that_the_user_chose() {
        let item = parse(RING, &TradeLists::default()).unwrap();
        let asked = |rarity: &str| {
            let search = Search { rarity: rarity.into(), ..Search::for_item(&item) };
            query(&item, &search, &[])["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"].clone()
        };
        assert_eq!((asked(""), asked("rare"), asked("odd")), (json!("nonunique"), json!("rare"), json!("nonunique")));
    }

    #[test]
    fn searches_corrupted_items_as_the_user_chose() {
        let item = parse(RING, &TradeLists::default()).unwrap();
        let asked = |corrupted: &str| {
            let search = Search { corrupted: corrupted.into(), ..Search::for_item(&item) };
            query(&item, &search, &[])["query"]["filters"]["misc_filters"]["filters"]["corrupted"]["option"].clone()
        };
        // An empty one comes from a search that was saved before there was a choice
        assert_eq!((asked("no"), asked("yes"), asked("any"), asked("")), (json!("false"), json!("true"), Value::Null, json!("false")));
        assert_eq!(Search::for_item(&item).corrupted, "no");
    }

    #[test]
    fn compares_a_magic_tablet_only_with_magic_ones() {
        let rarity = |rarity: &str| {
            let text = format!("Item Class: Tablet\nRarity: {rarity}\nBreach Tablet\n--------\nItem Level: 80\n--------\n{{ Implicit Modifier }}\n10 uses remaining\n");
            let item = parse(&text, &TradeLists::default()).unwrap();
            query(&item, &Search::for_item(&item), &[])["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"].clone()
        };
        assert_eq!((rarity("Magic"), rarity("Normal")), (json!("magic"), json!("normal")));
    }

    #[test]
    fn searches_an_unidentified_unique_as_a_unique() {
        let text = "Item Class: Belts\nRarity: Unique\nHeavy Belt\n--------\nItem Level: 79\n--------\nUnidentified\n";
        let item = parse(text, &TradeLists::default()).unwrap();
        let body = query(&item, &Search::for_item(&item), &stat_filters(&item, 10.0, true));
        assert_eq!(body["query"]["type"], "Heavy Belt");
        assert_eq!(body["query"]["filters"]["type_filters"]["filters"]["rarity"]["option"], "unique");
        assert_eq!(body["query"]["filters"]["misc_filters"]["filters"]["identified"]["option"], "false");
    }

    #[test]
    fn searches_an_unidentified_rare_by_its_base_level_and_tier() {
        let search = |state: &str| {
            let text = format!("Item Class: Rings\nRarity: Rare\nBreach Ring\n--------\nItem Level: 84\n--------\n{state}\n");
            let item = parse(&text, &TradeLists::default()).unwrap();
            query(&item, &Search::for_item(&item), &stat_filters(&item, 10.0, true))["query"].clone()
        };
        let good = search("Unidentified (Tier 5)");
        assert_eq!((&good["type"], &good["filters"]["type_filters"]["filters"]["ilvl"]["min"]), (&json!("Breach Ring"), &json!(82)));
        assert_eq!(good["filters"]["misc_filters"]["filters"]["unidentified_tier"]["min"], 5);
        assert!(search("Unidentified (Tier 2)")["filters"]["misc_filters"]["filters"]["unidentified_tier"].is_null());
        assert_eq!(search("Unidentified")["filters"]["misc_filters"]["filters"]["identified"]["option"], "false");
    }

    #[test]
    fn a_changed_clock_empties_no_limit() {
        let start = 1_800_000_000_000;
        let mut limits = Limits { search: RateLimiter::generous(), ..Limits::default() };
        while limits.take(Policy::Search, false, start).is_zero() {}
        let before = limits.take(Policy::Search, false, start);
        // An hour back: the wait goes on from here, and ends
        let after = limits.take(Policy::Search, false, start - 3_600_000);
        assert!(after >= before && after <= Duration::from_secs(700), "{after:?}");
        assert!(limits.take(Policy::Search, false, start - 3_600_000 + 700_000).is_zero());
    }

    #[test]
    fn counts_all_requests_together() {
        let start = 1_800_000_000_000;
        let mut limits = Limits { search: RateLimiter::generous(), fetch: RateLimiter::generous(), ..Limits::default() };
        let policies = [Policy::Search, Policy::Fetch, Policy::Data];
        let mut sent = |is_background: bool, from: u64| (0..60).filter(|n| limits.take(policies[n % 3], is_background, from + *n as u64 * 500).is_zero()).count();
        // The background leaves room for the user
        assert_eq!((sent(true, start), sent(false, start + 30_000)), (12, 5));
        assert_eq!((sent(false, start + 100_000), sent(false, start + 170_000)), (17, 17));
        // Now the five minutes are nearly used up, and then the ten
        assert_eq!((sent(true, start + 240_000), sent(false, start + 240_000)), (0, 4));
        assert_eq!((sent(false, start + 480_000), sent(false, start + 550_000)), (17, 3));
        assert_eq!(sent(true, start + 1_300_000), 12);
    }

    #[test]
    fn a_search_more_is_only_sent_when_there_is_room() {
        let mut limits = Limits::default();
        let now = 1_800_000_000_000;
        let header = |name: &str| match name {
            "x-rate-limit-rules" => Some("Ip".to_owned()),
            "x-rate-limit-ip" => Some("5:10:60".to_owned()),
            "x-rate-limit-ip-state" => Some("1:10:0".to_owned()),
            _ => None,
        };
        limits.search.answered(now, header);
        assert!(limits.have_room(now));
        while limits.take(Policy::Search, false, now).is_zero() {}
        assert!(!limits.have_room(now), "the user would wait for seconds");
        assert!(limits.have_room(now + 9_500));
        // The site also counts all requests together
        for second in 0..9 {
            limits.whole.sent(now + 10_000 + second * 1000);
        }
        assert!(!limits.have_room(now + 25_000));
    }

    #[test]
    fn programs_share_the_limits() {
        let folder = std::env::temp_dir().join(format!("devisio-limits-{}", std::process::id()));
        let file = folder.join("limits.json");
        let client = || TradeClient::sharing(file.clone());
        let (one, other) = (client(), client());
        let take = |client: &TradeClient| client.limits.with(|limits, now| {
            let wait = limits.search.wait(now);
            limits.search.sent(now);
            wait.is_zero()
        });
        assert!(take(&one));
        assert!(!take(&other));
        std::fs::write(&file, "{cut").unwrap();
        // The program still knows what it sent itself
        assert!(!take(&one));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn knows_when_the_first_sellers_agree() {
        let ask = |n: usize, amount: f64, currency: &str| Listing {
            amount, currency: currency.into(), exalted: None, seller: format!("s{n}"), mine: false, online: false, instant: true,
            age: 60.0, item_level: None, quality: None, corrupted: false, stock: None, ..Listing::default()
        };
        let mut near: Vec<Listing> = (0..10).map(|n| ask(n, 20.0 + (n / 5) as f64, "exalted")).collect();
        assert!(do_agree(&near, AGREEMENT));
        assert!(!do_agree(&near[..5], AGREEMENT) && !do_agree(&[], AGREEMENT), "too few");
        near[9].amount = 23.0;
        assert!(!do_agree(&near, AGREEMENT), "too far apart");
        assert!(do_agree(&near, ROUGH_AGREEMENT));
        near[9] = ask(9, 20.0, "divine");
        assert!(!do_agree(&near, AGREEMENT), "another currency");
        near[9] = Listing { instant: false, ..ask(9, 20.0, "exalted") };
        assert!(!do_agree(&near, AGREEMENT), "only asked for");
        assert!(!do_agree(&vec![ask(1, 20.0, "exalted"); 10], AGREEMENT), "all from one seller");
    }

    #[test]
    fn widens_a_search_without_answers() {
        let item = parse(RING, &TradeLists::default()).unwrap();
        let stats = stat_filters(&item, 10.0, true);
        let enabled = |s: &[crate::filters::StatFilter]| s.iter().filter(|s| s.enabled).count();
        let first = crate::filters::widen(&stats, 0).unwrap();
        assert_eq!(enabled(&first), enabled(&stats));
        let min = |s: &[crate::filters::StatFilter]| s.iter().find(|s| s.enabled).unwrap().range.as_ref().unwrap().min.unwrap();
        assert_eq!(min(&first), (min(&stats) * 0.8).floor());
        match crate::filters::widen(&stats, 1) {
            Some(second) => assert_eq!(enabled(&second) + 1, enabled(&stats)),
            None => assert!(enabled(&stats) < 3),
        }
    }

    #[test]
    fn reads_links_in_modifier_texts() {
        assert_eq!(without_links("+29% to [Resistances|Cold Resistance]"), "+29% to Cold Resistance");
        assert_eq!(without_links("[Spirit] and [a"), "Spirit and [a");
    }

    #[test]
    fn writes_league_names_in_addresses() {
        assert_eq!(browser_url("HC Abc", "x1", false), "https://www.pathofexile.com/trade2/search/poe2/HC%20Abc/x1");
    }

    #[test]
    fn reads_a_listing() {
        let result = json!({
            "listing": { "indexed": "2026-12-27T04:57:23Z", "fee": 957, "price": { "amount": 1, "currency": "regal" }, "account": { "name": "a", "online": null } },
            "item": { "ilvl": 38, "implicitMods": [{ "description": "+29% to [Resistances|Cold Resistance]" }] }
        });
        let now = OffsetDateTime::parse("2026-12-27T05:57:23Z", &Rfc3339).unwrap();
        let listing = read_listing(&result, now).unwrap();
        assert!(listing.instant && !listing.online);
        assert_eq!((listing.age, listing.item_level), (3600.0, Some(38)));
        assert_eq!(listing.mods, ["+29% to Cold Resistance"]);
    }
}
