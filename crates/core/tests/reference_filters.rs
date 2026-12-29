//! Compares the search filters with those of Kalandra for the same item texts.

use devisio_core::filters::stat_filters;
use devisio_core::lists::TradeLists;
use devisio_core::parser::parse;
use serde_json::Value;

#[test]
fn matches_the_reference() {
    let lists = TradeLists::read(include_str!("fixtures/trade-items.json"), include_str!("fixtures/trade-stats.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/reference-items.json")).unwrap();
    let (mut problems, mut checked) = (Vec::new(), 0);
    for case in cases.iter().filter(|c| c["filters"].is_array()) {
        let name = case["name"].as_str().unwrap();
        let item = parse(case["text"].as_str().unwrap(), &lists).unwrap();
        // The reference fills empty sockets with saved runes, which changes its totals
        if case["item"]["mods"].as_array().unwrap().iter().any(|m| m["type"] == "added-rune") {
            continue;
        }
        checked += 1;
        let show = |min: Option<f64>, max: Option<f64>, value: Option<f64>| format!("{min:?}..{max:?} at {value:?}");
        let got: Vec<(String, String, bool)> = stat_filters(&item, 10.0, false).iter().map(|f| {
            let r = f.range.as_ref();
            (f.refs.clone(), show(r.and_then(|r| r.min), r.and_then(|r| r.max), r.map(|r| r.value)), f.enabled)
        }).collect();
        let want: Vec<(String, String, bool)> = case["filters"].as_array().unwrap().iter().filter(|f| {
            // Crafted, desecrated and fractured lines come twice there, once for crafters. Here the slots have other names
            f["hidden"] != "filters.hide_for_crafting" && f["ref"] != "# Empty Modifier"
                // The rarity is part of the query here, not a stat filter
                && f["ref"] != "Rarity: Magic"
        }).map(|f| (f["ref"].as_str().unwrap().to_owned(), show(f["min"].as_f64(), f["max"].as_f64(), f["value"].as_f64()), f["disabled"] == false)).collect();
        for w in &want {
            match got.iter().find(|g| g.0 == w.0 && g.1 == w.1).or(got.iter().find(|g| g.0 == w.0)) {
                None => problems.push(format!("{name}: missing {w:?}")),
                Some(g) if g != w => problems.push(format!("{name}: got {g:?}\n    want {w:?}")),
                Some(_) => {}
            }
        }
        for g in got.iter().filter(|g| !g.0.starts_with("# Empty")) {
            if !want.iter().any(|w| w.0 == g.0) {
                problems.push(format!("{name}: extra {g:?}"));
            }
        }
    }
    assert!(problems.is_empty(), "{} problems in {checked} items:\n{}", problems.len(), problems.join("\n"));
    assert!(checked >= 40, "only {checked} items checked");
}
