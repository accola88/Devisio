//! The complete search of each reference item, one line each, against a file that was checked by hand. After a wanted
//! change `UPDATE=1 cargo test --test queries` writes the file again, and its difference shows what changed.

use devisio_core::filters::stat_filters;
use devisio_core::lists::TradeLists;
use devisio_core::parser::parse;
use devisio_core::trade::{query, Search};
use serde_json::Value;

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/queries.txt");

fn short(value: &Value) -> String {
    let parts = value.as_object().unwrap().iter().map(|(key, value)| match value {
        Value::String(text) => text.clone(),
        value => format!("{key} {value}"),
    });
    parts.collect::<Vec<_>>().join(" ")
}

#[test]
fn searches_stay_the_same() {
    let lists = TradeLists::read(include_str!("fixtures/trade-items.json"), include_str!("fixtures/trade-stats.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/reference-items.json")).unwrap();
    let mut lines = String::new();
    for case in &cases {
        let Ok(item) = parse(case["text"].as_str().unwrap(), &lists) else { continue };
        if item.is_goods() {
            continue;
        }
        let filters = stat_filters(&item, 10.0, true);
        let body = &query(&item, &Search::for_item(&item), &filters)["query"];
        let mut parts: Vec<String> = ["name", "type"].iter().filter_map(|key| Some(format!("{key} {}", body[key].as_str()?))).collect();
        for (group, entry) in body["filters"].as_object().unwrap() {
            for (name, value) in entry["filters"].as_object().unwrap() {
                parts.push(format!("{}.{name} {}", group.trim_end_matches("_filters"), short(value)));
            }
        }
        for group in body["stats"].as_array().unwrap() {
            for stat in group["filters"].as_array().unwrap() {
                let id = stat["id"].as_str().unwrap();
                let id_only = id.split('|').next().unwrap().to_owned();
                let text = filters.iter().find(|f| f.ids.contains(&id_only)).map_or("?", |f| f.text.as_str()).replace('\n', " ");
                parts.push(format!("{}: {text} [{}]", group["type"].as_str().unwrap(), short(&stat["value"])));
            }
        }
        lines += &format!("{}\n    {}\n", case["name"].as_str().unwrap(), parts.join("\n    "));
    }
    if std::env::var_os("UPDATE").is_some() {
        std::fs::write(FILE, &lines).unwrap();
    }
    let known = std::fs::read_to_string(FILE).unwrap_or_default();
    for (now, before) in lines.lines().zip(known.lines()) {
        assert_eq!(now, before);
    }
    assert_eq!(lines.lines().count(), known.lines().count());
}
