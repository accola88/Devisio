//! Reads the newest hour of the currency exchange, and with a path the log of the game: `sources LEAGUE [Client.txt]`.
//! Prints prices and counts only.

use devisio_core::exchange::{read_hour, url, Exchange};
use devisio_core::session::{read_line, LogEvent, Tracker};
use devisio_core::trade::TradeClient;

fn main() {
    let league = std::env::args().nth(1).expect("a league");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_secs();
    let mut exchange = Exchange::default();
    let hour = exchange.missing(now)[0];
    let client = TradeClient::of_user();
    let answer = client.public(&url(hour)).expect("the site answers");
    exchange.add(hour, read_hour(&answer, hour, &league).expect("the hour is there"));
    println!("{} goods traded", exchange.names().len());
    for name in ["Divine Orb", "Chaos Orb", "Orb of Annulment", "Orb of Alchemy", "Mirror of Kalandra"] {
        println!("{name}: {:?}", exchange.price(name));
    }

    // The course of the last week, oldest first
    for hour in exchange.missing(now) {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let Some(trades) = client.public(&url(hour)).ok().and_then(|a| read_hour(&a, hour, &league)) else { continue };
        exchange.add(hour, trades);
    }
    for name in ["Divine Orb", "Chaos Orb", "Orb of Annulment", "Mirror of Kalandra"] {
        let course: Vec<String> = exchange.history(name).iter().map(|(_, price)| format!("{price:.4}")).collect();
        println!("{name}: {} | {:?}", course.join(" "), exchange.trend(name));
    }
    let movers = exchange.movers();
    let show = |m: &(String, devisio_core::exchange::Traded, f64)| format!("{} {:+.0} %", m.0, m.2);
    println!("up: {:?}", movers.iter().take(4).map(show).collect::<Vec<_>>());
    println!("down: {:?}", movers.iter().rev().take(4).map(show).collect::<Vec<_>>());

    let Some(path) = std::env::args().nth(2) else { return };
    let bytes = std::fs::read(path).expect("the log is readable");
    let mut tracker = Tracker::default();
    let (mut lines, mut events, mut deaths) = (0, 0, 0);
    let mut runs = Vec::new();
    for line in String::from_utf8_lossy(&bytes).lines() {
        lines += 1;
        let Some((time, event)) = read_line(line) else { continue };
        events += 1;
        deaths += usize::from(matches!(event, LogEvent::Death { .. }));
        runs.extend(tracker.take(time, event));
    }
    let named = runs.iter().filter(|r| !r.name.is_empty()).count();
    let own: u32 = runs.iter().map(|r| r.deaths).sum();
    let mut minutes: Vec<u64> = runs.iter().map(|r| r.seconds / 60).collect();
    minutes.sort_unstable();
    println!("{lines} lines, {events} used, {} maps, {named} with a name, {deaths} deaths, {own} own in maps", runs.len());
    println!("character known: {}, minutes in a map: median {:?}, longest {:?}", tracker.character().is_some(), minutes.get(minutes.len() / 2), minutes.last());
}
