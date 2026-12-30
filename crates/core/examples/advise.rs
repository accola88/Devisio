//! Compares the usual price check with the one an AI helps with, for the tests of the estimate.
//!
//! `advise question LEAGUE item.txt [FAIR SELLERS]` prints the instructions, the question and the schema as JSON.
//! `advise rates LEAGUE` prints what each currency is worth.
//! `advise price LEAGUE LIMITS item.txt [answer.json]` prints the price, with an answer as the AI would have it.

use devisio_core::{advice, exchange::*, filters::stat_filters, parser::parse, pricing::*, trade::*};
use serde_json::json;
use std::fs::read_to_string;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "rates" {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("a clock").as_secs();
        let (client, mut goods) = (TradeClient::of_user(), Exchange::default());
        for hour in goods.missing(now).into_iter().take(4) {
            if let Some(trades) = client.public(&url(hour)).ok().and_then(|answer| read_hour(&answer, hour, &args[1])) {
                goods.add(hour, trades);
            }
        }
        return println!("{}", json!(goods.rates()));
    }
    let (league, path) = (&args[1], if args[0] == "question" { &args[2] } else { &args[3] });
    let lists = std::env::var("LISTS").ok().and_then(|p| serde_json::from_str(&read_to_string(p).ok()?).ok());
    let item = parse(&read_to_string(path).expect("a readable file"), &lists.unwrap_or_default()).expect("an item");
    let filters = stat_filters(&item, 10.0, true);
    if args[0] == "question" {
        let number = |n: usize| args.get(n).and_then(|a| a.parse::<f64>().ok());
        let normal = number(3).map(|fair| (fair, number(4).unwrap_or(0.0) as usize));
        let known = advice::Known { league: league.clone(), language: "en".into(), divine: None, normal };
        let question = advice::question(&item, &filters, &known);
        println!("{}", json!({ "instructions": advice::INSTRUCTIONS, "question": question, "schema": advice::schema() }));
        return;
    }
    let client = TradeClient::sharing((&args[2]).into());
    let search = Search::for_item(&item);
    let advice = args.get(4).map(|path| advice::read(&read_to_string(path).expect("a readable file"), &filters).expect("an answer"));
    if let Ok(path) = std::env::var("RATES") {
        client.set_traded(league, serde_json::from_str(&read_to_string(path).expect("the rates")).expect("rates"));
    }
    let results = loop {
        let found = match &advice {
            Some(advice) => find_advised(&client, league, &item, &search, &filters, advice).0,
            None => find(&client, league, &item, &search, &filters, Fit::Both),
        };
        match found {
            Err(TradeError::Limited(seconds)) => std::thread::sleep(std::time::Duration::from_secs(seconds + 1)),
            found => break found.expect("the trade site answers"),
        }
    };
    let price = |p: Option<Price>| p.map(|p| p.exalted);
    println!("{}", json!({ "quick": price(results.quick), "fair": price(results.fair), "high": price(results.high),
        "sellers": results.sellers, "total": results.total, "reliability": results.reliability, "similar": results.similar }));
}
