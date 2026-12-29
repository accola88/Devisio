//! Follows single listings of the trade site to see which prices sell.
//!
//! `track start FILE item.txt… "Name|Base"…` writes the listings of each item. `track follow FILE MINUTES,MINUTES…` adds what
//! became of them so long after the start. `track judge FILE…` compares that with the suggested prices, without any request.
//!
//! All listings can be bought at once, so most that vanish were sold. Some were withdrawn: compare with the share that
//! vanishes far above the price.

use devisio_core::{estimate::*, filters::stat_filters, listing_text::item_text, lists::TradeLists, parser::parse, trade::*};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use time::{format_description::well_known::Rfc3339, OffsetDateTime};

/// Devisio itself reads the 20 cheapest.
const CHEAPEST: usize = 20;
/// Longer than a block of the site, which it can wait out.
const BLOCK: u64 = 700;

fn game_runs() -> bool {
    std::process::Command::new("pgrep").args(["-f", "PathOfExileSteam"]).output().is_ok_and(|o| o.status.success())
}

/// Waits as long as the site asks for, and while the user plays. Ends the program at a block.
fn patient<T>(mut ask: impl FnMut() -> Result<T, TradeError>) -> Option<T> {
    loop {
        while game_runs() {
            std::thread::sleep(Duration::from_secs(30));
        }
        match ask() {
            Ok(answer) => return Some(answer),
            Err(TradeError::Limited(seconds)) if seconds > BLOCK => {
                eprintln!("blocked for {seconds} s, so it ends here");
                std::process::exit(1);
            }
            Err(TradeError::Limited(seconds)) => std::thread::sleep(Duration::from_secs(seconds + 1)),
            Err(e) => {
                eprintln!("{e}");
                return None;
            }
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn read_query(arg: &str) -> (String, Value) {
    if let Some((name, base)) = arg.split_once('|') {
        let query = json!({ "name": name, "type": base, "status": { "option": "securable" } });
        return (name.to_owned(), json!({ "query": query, "sort": { "price": "asc" } }));
    }
    let text = std::fs::read_to_string(arg).expect("a readable file");
    let item = parse(&text, &TradeLists::default()).expect("an item text");
    let name = arg.rsplit('/').next().unwrap_or_default().to_owned();
    (name, query(&item, &Search::for_item(&item), &stat_filters(&item, 10.0, true)))
}

/// All of them or none, since a page that failed would look like sold items.
fn fetch(client: &TradeClient, search: &str, ids: &[String]) -> Option<Vec<Value>> {
    let pages: Option<Vec<Vec<Value>>> = ids.chunks(10).map(|part| patient(|| client.account_fetch(search, part))).collect();
    pages.map(|pages| pages.concat())
}

fn write(file: &str, line: Value) {
    let mut out = std::fs::OpenOptions::new().create(true).append(true).open(file).expect("a file");
    writeln!(out, "{line}").expect("a writable file");
}

fn start(file: &str, items: &[String]) {
    let client = TradeClient::of_user().background();
    let league = patient(|| client.leagues()).expect("the trade site answers")[0].clone();
    for (name, query) in items.iter().map(|arg| read_query(arg)) {
        let Some((search, ids, total)) = patient(|| client.account_search(&league, &query)) else { continue };
        // The cheapest, and some of the more expensive ones to compare with
        let ids: Vec<String> = ids.iter().enumerate().filter(|(i, _)| *i < CHEAPEST || i % 4 == 0).map(|(_, id)| id.clone()).collect();
        let Some(listings) = fetch(&client, &search, &ids) else { continue };
        let currencies: Vec<&str> = listings.iter().filter_map(|l| l["listing"]["price"]["currency"].as_str()).collect();
        let rates: HashMap<&str, f64> = currencies.iter().filter_map(|c| Some((*c, client.rate(&league, c)?))).collect();
        let line = json!({ "item": name, "minute": 0, "time": now(), "league": league, "query": query, "search": search, "total": total, "ids": ids, "rates": rates, "listings": listings });
        write(file, line);
        eprintln!("{name}: {total} found, {} read", listings.len());
    }
}

fn read_lines(file: &str) -> Vec<Value> {
    std::fs::read_to_string(file).expect("a file").lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

fn follow(file: &str, minutes: &str) {
    let client = TradeClient::of_user().background();
    let first: Vec<Value> = read_lines(file).into_iter().filter(|l| l["minute"] == 0).collect();
    for minute in minutes.split(',').map(|m| m.parse::<u64>().expect("minutes")) {
        for line in &first {
            let due = line["time"].as_u64().unwrap_or(0) + minute * 60;
            std::thread::sleep(Duration::from_secs(due.saturating_sub(now())));
            let ids: Vec<String> = line["ids"].as_array().into_iter().flatten().filter_map(|id| id.as_str().map(str::to_owned)).collect();
            let Some(listings) = fetch(&client, line["search"].as_str().unwrap_or_default(), &ids) else { continue };
            write(file, json!({ "item": line["item"], "minute": minute, "time": now(), "listings": listings }));
        }
        eprintln!("minute {minute} done");
    }
    // Whoever changes a price or moves an item may get a new listing
    for line in &first {
        let Some((search, ids, total)) = patient(|| client.account_search(line["league"].as_str().unwrap_or_default(), &line["query"])) else { continue };
        let Some(listings) = fetch(&client, &search, &ids[..ids.len().min(CHEAPEST)]) else { continue };
        write(file, json!({ "item": line["item"], "again": true, "time": now(), "total": total, "listings": listings }));
    }
}

struct Seen {
    price: f64,
    seller: String,
    mods: String,
    age: f64,
    instant: bool,
}

fn read(listing: &Value, time: u64, rates: &Value) -> Option<Seen> {
    let (about, item) = (&listing["listing"], &listing["item"]);
    let currency = about["price"]["currency"].as_str()?;
    let rate = if currency == "exalted" { 1.0 } else { rates[currency].as_f64()? };
    let indexed = OffsetDateTime::parse(about["indexed"].as_str()?, &Rfc3339).ok()?.unix_timestamp();
    Some(Seen {
        price: about["price"]["amount"].as_f64()? * rate,
        seller: about["account"]["name"].as_str()?.to_owned(),
        mods: format!("{}{}{}", item["explicitMods"], item["ilvl"], item["corrupted"]),
        age: (time as f64 - indexed as f64).max(0.0),
        instant: !about["fee"].is_null(),
    })
}

fn is_gone(listing: Option<&&Value>) -> bool {
    listing.is_none_or(|l| l["gone"] == true || l["listing"]["price"].is_null())
}

const BANDS: [&str; 7] = ["to quick", "to fair", "to high", "to 1.25 high", "to 1.5 high", "to 2 high", "above"];

fn judge(file: &str) {
    let lines = read_lines(file);
    let mut all: HashMap<u64, [(usize, usize); 7]> = HashMap::new();
    for first in lines.iter().filter(|l| l["minute"] == 0) {
        let (name, time) = (&first["item"], first["time"].as_u64().unwrap_or(0));
        let listings = first["listings"].as_array().expect("listings");
        let seen: Vec<(&str, Seen)> = listings.iter().filter_map(|l| Some((l["id"].as_str()?, read(l, time, &first["rates"])?))).collect();
        let cheapest = &first["ids"].as_array().expect("ids")[..first["ids"].as_array().map_or(0, |i| i.len().min(CHEAPEST))];
        let asks: Vec<Ask> = seen
            .iter()
            .filter(|(id, _)| cheapest.iter().any(|c| c == id))
            .map(|(_, s)| Ask { seller: s.seller.clone(), price: s.price, age: s.age, instant: s.instant })
            .collect();
        let Some(worth) = estimate(&asks, first["total"].as_u64().unwrap_or(0) as usize) else {
            println!("\n{name}: {} found, no price", first["total"]);
            continue;
        };
        println!("\n{name}: {} found, quick {:.1} fair {:.1} high {:.1} {:?}", first["total"], worth.quick, worth.fair, worth.high, worth.reliability);
        let limits = [worth.quick, worth.fair, worth.high, worth.high * 1.25, worth.high * 1.5, worth.high * 2.0];
        let again: Vec<Seen> = lines
            .iter()
            .filter(|l| l["again"] == true && l["item"] == *name)
            .flat_map(|l| l["listings"].as_array().into_iter().flatten().filter_map(|x| read(x, time, &first["rates"])))
            .collect();
        for round in lines.iter().filter(|l| l["item"] == *name && l["minute"].as_u64().is_some_and(|m| m > 0)) {
            let minute = round["minute"].as_u64().unwrap_or(0);
            let later: HashMap<&str, &Value> = round["listings"].as_array().into_iter().flatten().filter_map(|l| Some((l["id"].as_str()?, l))).collect();
            let (mut bands, mut changed, mut moved, mut prices) = ([(0, 0); 7], 0, 0, Vec::new());
            for (id, was) in &seen {
                let mut gone = is_gone(later.get(id));
                if gone && again.iter().any(|a| a.seller == was.seller && a.mods == was.mods) {
                    (gone, moved) = (false, moved + 1);
                }
                let price = later.get(id).and_then(|l| read(l, time, &first["rates"])).map(|s| s.price);
                changed += usize::from(!gone && price.is_some_and(|p| (p / was.price - 1.0).abs() > 0.01));
                let band = limits.iter().position(|limit| was.price <= limit * 1.001).unwrap_or(6);
                bands[band].1 += 1;
                bands[band].0 += usize::from(gone);
                if gone {
                    prices.push(was.price);
                }
            }
            for (sum, band) in all.entry(minute).or_default().iter_mut().zip(&bands) {
                *sum = (sum.0 + band.0, sum.1 + band.1);
            }
            prices.sort_by(f64::total_cmp);
            let show: Vec<String> = bands.iter().map(|(gone, of)| format!("{gone}/{of}")).collect();
            let sold: Vec<String> = prices.iter().map(|p| format!("{p:.0}")).collect();
            println!("  {minute:>3} min  {}  repriced {changed}, listed anew {moved}, gone at {}", show.join("  "), sold.join(" "));
        }
    }
    println!("\nall, gone of listed ({})", BANDS.join(", "));
    let mut minutes: Vec<_> = all.into_iter().collect();
    minutes.sort();
    for (minute, bands) in minutes {
        let show: Vec<String> = bands.iter().map(|(gone, of)| format!("{gone}/{of} {:.0}%", 100.0 * *gone as f64 / (*of).max(1) as f64)).collect();
        println!("  {minute:>3} min  {}", show.join("  "));
    }
}

/// Writes the copy with the best rolls of each item as an item text, to measure what such rolls are worth.
fn rolls(file: &str, folder: &str) {
    for line in read_lines(file).iter().filter(|l| l["minute"] == 0) {
        let copies = line["listings"].as_array().into_iter().flatten().filter_map(|listing| {
            let text = item_text(&listing["item"])?;
            let filters = stat_filters(&parse(&text, &TradeLists::default()).ok()?, 10.0, true);
            let searched: Vec<(String, f64)> = filters.iter().filter(|f| f.enabled).filter_map(|f| Some((f.text.clone(), f.quality?))).collect();
            let mean = searched.iter().map(|(_, quality)| quality).sum::<f64>() / searched.len().max(1) as f64;
            Some((mean, searched, &listing["listing"]["price"], text))
        });
        let Some((mean, searched, price, text)) = copies.max_by(|a, b| a.0.total_cmp(&b.0)).filter(|c| c.0 > 0.0) else { continue };
        println!("{}: {mean:.2} for {} {} {searched:.2?}", line["item"], price["amount"], price["currency"]);
        std::fs::write(format!("{folder}/{} rolled", line["item"].as_str().unwrap_or("item")), text).expect("a writable folder");
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["start", file, _, ..] => start(file, &args[2..]),
        ["follow", file, minutes] => follow(file, minutes),
        ["rolls", file, folder] => rolls(file, folder),
        ["judge", _, ..] => args[1..].iter().for_each(|file| judge(file)),
        _ => eprintln!("track start FILE ITEM… | track follow FILE MINUTES,… | track judge FILE… | track rolls FILE FOLDER"),
    }
}
