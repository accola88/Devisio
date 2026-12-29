//! Checks the price of an item text from a file: `cargo run -p devisio-core --example check -- item.txt`.

use devisio_core::{estimate::{estimate, estimate_goods}, filters::stat_filters, lists::TradeLists, parser::parse, trade::*};

fn main() {
    let path = std::env::args().nth(1).expect("the path of a file with an item text");
    let text = std::fs::read_to_string(path).expect("a readable file");
    let item = parse(&text, &TradeLists::default()).expect("an item text");
    let client = TradeClient::default();
    let league = client.leagues().expect("the trade site answers")[0].clone();
    let stats = stat_filters(&item, 10.0, true);
    for s in stats.iter().filter(|s| !s.hidden) {
        println!("[{}] {:<45} {:?}", if s.enabled { 'x' } else { ' ' }, s.text, s.range.as_ref().map(|r| (r.min, r.max)));
    }
    let found = match item.info.trade_tag.as_ref().filter(|_| item.is_goods()) {
        Some(tag) => client.exchange(&league, tag, 1),
        None => client.search(&league, &query(&item, &Search::for_item(&item), &stats), 20),
    };
    let found = found.expect("the trade site answers");
    let asks: Vec<_> = found.listings.iter().filter_map(Listing::ask).collect();
    let worth = if found.is_exchange { estimate_goods(&asks) } else { estimate(&asks, found.total) };
    println!("{} in {league}: {} found, {} read\n{:?}", item.info.ref_name, found.total, asks.len(), worth);
    // The same search again takes no request
    println!("in the stash: {:?}", devisio_core::stash::worth(&client, &league, &item, Sellers::Instant, 10.0));
}
