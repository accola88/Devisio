//! Compares prices of Devisio with what items really sold for.
//!
//! `sold watch FILE [rare|unique]` writes the newest offers of rare and unique items. `sold price FILE MINUTES COUNT` looks after so many
//! minutes which of them are gone, and prices up to COUNT of those from their text, the way a price check does. Files with
//! searches of other programs, one `{"id", "body"}` a line, show what those find. `sold texts FILE` gives the texts for them.
//! `sold goods` tells how close the price of goods comes to the trades of later hours, and `sold prices` lists the prices of now,
//! both without the trade site. `LEAGUE` names the league and `EXCHANGE` the file with the trades of the exchange.
//!
//! Only offers that can be bought at once count, so what is gone was bought, except for the few that were withdrawn.

use devisio_core::{exchange::Exchange, filters::stat_filters, listing_text::item_text, lists::TradeLists, parser::parse, pricing::find, trade::*};
use serde_json::{json, Value};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const HOUR: u64 = 3600;
/// Longer than a block of the site, which it can wait out.
const BLOCK: u64 = 700;
/// The category, the rarity, and the least price in Exalted Orbs.
const SEARCHES: &[(&str, &str, u32)] = &[
    ("accessory.ring", "rare", 40),
    ("accessory.amulet", "rare", 370),
    ("accessory.belt", "rare", 40),
    ("armour.helmet", "rare", 40),
    ("armour.chest", "rare", 370),
    ("armour.gloves", "rare", 40),
    ("armour.boots", "rare", 370),
    ("weapon", "rare", 40),
    ("jewel", "rare", 40),
    ("armour.focus", "rare", 40),
    ("accessory.ring", "unique", 40),
    ("accessory.amulet", "unique", 40),
    ("accessory.belt", "unique", 40),
    ("armour.helmet", "unique", 40),
    ("armour.chest", "unique", 370),
    ("armour.gloves", "unique", 40),
    ("armour.boots", "unique", 40),
    ("weapon", "unique", 40),
    ("jewel", "unique", 40),
    ("accessory", "unique", 1500),
];

/// `find` only tells the log when the wider search had no room, and then its answer is incomplete.
static CUT_SHORT: AtomicBool = AtomicBool::new(false);
struct Notice;
impl log::Log for Notice {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }
    fn log(&self, record: &log::Record) {
        if record.level() <= log::Level::Warn && record.target().starts_with("devisio") {
            CUT_SHORT.store(true, Ordering::Relaxed);
            eprintln!("  {}", record.args());
        }
    }
    fn flush(&self) {}
}

fn game_runs() -> bool {
    std::process::Command::new("pgrep").args(["-f", "PathOfExileSteam"]).output().is_ok_and(|o| o.status.success())
}

/// Waits as long as the site asks for, and while the user plays. Ends the program at a block.
fn patient<T>(mut ask: impl FnMut() -> Result<T, TradeError>) -> Option<T> {
    let mut tries = 0;
    loop {
        while game_runs() {
            std::thread::sleep(Duration::from_secs(30));
        }
        CUT_SHORT.store(false, Ordering::Relaxed);
        match ask() {
            Ok(_) if CUT_SHORT.load(Ordering::Relaxed) && tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_secs(60));
            }
            // Something other than the limit is wrong, so the answer stays incomplete
            Ok(_) if CUT_SHORT.load(Ordering::Relaxed) => return None,
            Ok(answer) => return Some(answer),
            Err(TradeError::Limited(seconds)) if seconds > BLOCK => {
                eprintln!("blocked for {seconds} s, so it ends here");
                std::process::exit(1);
            }
            Err(TradeError::Limited(seconds)) => std::thread::sleep(Duration::from_secs(seconds + 1)),
            Err(e) => {
                eprintln!("  {e}");
                return None;
            }
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn write(file: &str, line: &Value) {
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(file).expect("a file");
    writeln!(out, "{line}").expect("a writable file");
}

fn exchange() -> Exchange {
    let path = std::env::var("EXCHANGE").expect("EXCHANGE is the file with the cached exchange");
    serde_json::from_str(&std::fs::read_to_string(path).expect("a readable file")).expect("the cache of the exchange")
}

/// The lists of the trade site that the program keeps, since it knows newer modifiers only from them.
fn lists() -> TradeLists {
    let file = std::env::var("LISTS").ok().and_then(|path| std::fs::read_to_string(path).ok());
    file.map_or_else(TradeLists::default, |text| serde_json::from_str(&text).expect("the lists"))
}

fn client(league: &str) -> TradeClient {
    let client = TradeClient::of_user().background();
    client.set_traded(league, exchange().rates());
    client
}

/// With modifiers of the trade site, separated by commas, only rare items of the category that have one of them.
fn watch(file: &str, only: &str, with: Option<(&str, &str)>) {
    let league = std::env::var("LEAGUE").expect("LEAGUE");
    let client = client(&league);
    let wanted = with.map(|(category, _)| (category, "rare", 40));
    let usual = SEARCHES.iter().copied().filter(|(_, rarity, _)| only.is_empty() || *rarity == only);
    let searches: Vec<_> = if wanted.is_some() { wanted.into_iter().collect() } else { usual.collect() };
    let stats = with.map_or_else(
        || json!([{ "type": "and", "filters": [] }]),
        |(_, ids)| json!([{ "type": "count", "value": { "min": 1 }, "filters": ids.split(',').map(|id| json!({ "id": id })).collect::<Vec<_>>() }]),
    );
    let (count, listed) = if with.is_some() { (40, "1day") } else { (20, "1hour") };
    for (category, rarity, least) in searches {
        let query = json!({
            "query": {
                "status": { "option": "securable" },
                "stats": stats,
                "filters": {
                    "type_filters": { "filters": { "category": { "option": category }, "rarity": { "option": rarity } } },
                    // Without the age the site answers with offers that no one wanted for two days
                    "trade_filters": { "filters": { "price": { "min": least }, "indexed": { "option": listed } } },
                },
            },
            "sort": { "indexed": "desc" },
        });
        let Some((search, ids, total)) = patient(|| client.account_search(&league, &query)) else { continue };
        for part in ids[..ids.len().min(count)].chunks(10) {
            let Some(listings) = patient(|| client.account_fetch(&search, part)) else { continue };
            write(file, &json!({ "kind": format!("{rarity} {category}"), "time": now(), "search": search, "ids": part, "listings": listings }));
        }
        eprintln!("{rarity} {category}: {total}");
    }
}

/// The texts of the watched offers, from which other programs can build their own searches.
fn texts(file: &str) {
    for line in lines(file) {
        for was in line["listings"].as_array().into_iter().flatten() {
            if let Some(text) = item_text(&was["item"]) {
                println!("{}", json!({ "id": was["id"], "text": text }));
            }
        }
    }
}

/// Which modifiers are searched for each text of a file that `texts` wrote. Needs no network.
fn chosen(file: &str) {
    let lists = lists();
    for line in lines(file) {
        let item = parse(line["text"].as_str().unwrap_or_default(), &lists);
        let filters: Vec<_> = item.iter().flat_map(|i| stat_filters(i, 10.0, true)).filter(|f| !f.hidden).collect();
        let part = |on: bool| filters.iter().filter(|f| f.enabled == on).map(|f| format!("{} {:?} {}", f.tag, f.tier, f.refs)).collect::<Vec<_>>();
        println!("{}", json!({ "id": line["id"], "chosen": part(true), "others": part(false) }));
    }
}

fn lines(file: &str) -> Vec<Value> {
    std::fs::read_to_string(file).expect("a file").lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// What the searches of other programs find for the same item: a name and a file with the search for each id.
fn rivals(client: &TradeClient, league: &str, files: &[String], id: &Value) -> Value {
    let mut out = serde_json::Map::new();
    for file in files {
        let Some(body) = lines(file).into_iter().find(|l| l["id"] == *id).map(|l| l["body"].clone()).filter(Value::is_object) else { continue };
        let Some(found) = patient(|| client.search(league, &body, 20)) else { continue };
        let asks: Vec<_> = found.listings.iter().map(|l| (l.exalted, l.age as u64, &l.seller, l.instant)).collect();
        out.insert(file.clone(), json!({ "total": found.total, "asks": asks }));
    }
    Value::Object(out)
}

fn price(file: &str, minutes: u64, count: usize, others: &[String]) {
    let league = std::env::var("LEAGUE").expect("LEAGUE");
    let client = client(&league);
    let lines = lines(file);
    let mut gone: Vec<Value> = Vec::new();
    for line in lines.iter().filter(|l| l["ids"].is_array()) {
        let due = line["time"].as_u64().unwrap_or(0) + minutes * 60;
        std::thread::sleep(Duration::from_secs(due.saturating_sub(now())));
        let ids: Vec<String> = line["ids"].as_array().into_iter().flatten().filter_map(|id| id.as_str().map(str::to_owned)).collect();
        let Some(later) = patient(|| client.account_fetch(line["search"].as_str().unwrap_or_default(), &ids)) else { continue };
        for was in line["listings"].as_array().into_iter().flatten() {
            let is = later.iter().find(|l| l["id"] == was["id"]);
            let left = is.is_none_or(|l| l["gone"] == true || l["listing"]["price"].is_null());
            write(file, &json!({ "after": minutes, "id": was["id"], "gone": left, "price": is.map(|l| &l["listing"]["price"]) }));
            if left {
                gone.push(json!({ "kind": line["kind"], "was": was }));
            }
        }
    }
    eprintln!("{} gone", gone.len());
    // From each kind in turn, so that none fills the whole count
    let mut order: Vec<(usize, usize)> = Vec::new();
    for (i, item) in gone.iter().enumerate() {
        order.push((gone[..i].iter().filter(|g| g["kind"] == item["kind"]).count(), i));
    }
    order.sort_unstable();
    // A run that was cut short goes on with the same file
    let known: Vec<&Value> = lines.iter().filter(|l| l["sold"].is_number()).map(|l| &l["id"]).collect();
    order.retain(|(_, i)| !known.contains(&&gone[*i]["was"]["id"]));
    let mut done = 0;
    for (_, i) in order {
        if done == count {
            break;
        }
        // They count for an hour, and a run takes longer
        client.set_traded(&league, exchange().rates());
        let (kind, was) = (&gone[i]["kind"], &gone[i]["was"]);
        let asked = &was["listing"]["price"];
        let (Some(amount), Some(currency)) = (asked["amount"].as_f64(), asked["currency"].as_str()) else { continue };
        let Some(rate) = client.rate(&league, currency) else { continue };
        let Some(text) = item_text(&was["item"]) else { continue };
        let item = match parse(&text, &lists()) {
            Ok(item) => item,
            Err(e) => {
                write(file, &json!({ "unread": e.to_string(), "text": text }));
                continue;
            }
        };
        let filters = stat_filters(&item, 10.0, true);
        let search = Search::for_item(&item);
        let Some(found) = patient(|| find(&client, &league, &item, &search, &filters, true)) else { continue };
        let rivals = rivals(&client, &league, others, &was["id"]);
        done += 1;
        let chosen: Vec<&str> = filters.iter().filter(|f| f.enabled).map(|f| f.text.as_str()).collect();
        let show = |p: &Option<devisio_core::pricing::Price>| p.map(|p| p.exalted);
        eprintln!("{done} {kind} {}: sold for {:.0}, quick {:?} fair {:?} high {:?} {}", item.info.ref_name, amount * rate, show(&found.quick), show(&found.fair), show(&found.high), found.reliability);
        write(file, &json!({
            "id": was["id"], "rivals": rivals, "kind": kind, "name": item.info.ref_name, "base": was["item"]["baseType"], "corrupted": item.corrupted, "sold": amount * rate,
            "quick": show(&found.quick), "fair": show(&found.fair), "high": show(&found.high), "reliability": found.reliability,
            "similar": found.similar, "total": found.total, "sellers": found.sellers, "left_out": found.left_out, "chosen": chosen,
            "asks": found.listings.iter().map(|l| (l.price.map(|p| p.exalted), l.age as u64, &l.seller)).collect::<Vec<_>>(), "text": text,
        }));
    }
}

/// The price as it was known at an hour, against the trades two hours later, when a user would see it.
fn goods() {
    let all = exchange();
    let hours: Value = serde_json::to_value(&all).expect("an exchange");
    let hours = hours["hours"].as_object().expect("hours").clone();
    let times: Vec<u64> = hours.keys().filter_map(|k| k.parse().ok()).collect();
    for later in &times {
        let Some(known) = times.iter().find(|t| **t + 2 * HOUR == *later) else { continue };
        let until = |time: u64| -> Exchange {
            let part: serde_json::Map<String, Value> = hours.iter().filter(|(k, _)| k.parse::<u64>().is_ok_and(|k| k <= time)).map(|(k, v)| (k.clone(), v.clone())).collect();
            serde_json::from_value(json!({ "hours": part })).expect("an exchange")
        };
        let before = until(*known);
        let after: Exchange = serde_json::from_value(json!({ "hours": { later.to_string(): hours[&later.to_string()] } })).expect("an exchange");
        for name in after.names() {
            if let (Some(own), Some(real)) = (before.price(&name), after.price(&name)) {
                println!("{}", json!({ "known": known, "name": name, "own": own.price, "real": real.price, "per_hour": real.per_hour, "reliability": format!("{:?}", own.reliability), "same_market": before.paid_with(&name) == after.paid_with(&name) }));
            }
        }
    }
}

/// What Devisio says now about everything on the exchange, to compare it with other sites.
fn prices() {
    let all = exchange();
    for name in all.names() {
        if let Some(own) = all.price(&name) {
            println!("{}", json!({ "name": name, "own": own.price, "reliability": format!("{:?}", own.reliability) }));
        }
    }
}

fn main() {
    log::set_logger(&Notice).expect("the only logger");
    log::set_max_level(log::LevelFilter::Warn);
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["watch", file] => watch(file, "", None),
        ["watch", file, only] => watch(file, only, None),
        ["watch", file, category, ids] => watch(file, "rare", Some((category, ids))),
        ["price", file, minutes, count] => price(file, minutes.parse().expect("minutes"), count.parse().expect("a number"), &[]),
        ["price", file, minutes, count, ..] => price(file, minutes.parse().expect("minutes"), count.parse().expect("a number"), &args[4..]),
        ["texts", file] => texts(file),
        ["chosen", file] => chosen(file),
        ["goods"] => goods(),
        ["prices"] => prices(),
        _ => eprintln!("sold watch FILE [rare|unique] | sold watch FILE CATEGORY MODIFIERS | sold texts FILE | sold chosen FILE | sold price FILE MINUTES COUNT [SEARCHES...] | sold goods | sold prices"),
    }
}
