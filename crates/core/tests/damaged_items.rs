//! Item texts that are cut, shuffled or mixed must never break anything that reads them.

use devisio_core::filters::{stat_filters, widen};
use devisio_core::lists::TradeLists;
use devisio_core::parser::parse;
use devisio_core::trade::{query, Search};
use devisio_core::{advice, compare::compare, craft::craft, danger::danger};
use serde_json::Value;

fn use_everything(text: &str, lists: &TradeLists) -> bool {
    let Ok(item) = parse(text, lists) else { return false };
    let filters = stat_filters(&item, 10.0, true);
    query(&item, &Search::for_item(&item), &filters);
    (0..2).filter_map(|step| widen(&filters, step)).for_each(|wider| drop(query(&item, &Search::for_item(&item), &wider)));
    craft(&item);
    danger(&item, &Default::default());
    compare(&item, &Default::default());
    let known = advice::Known { league: "L".into(), language: "de".into(), divine: None, normal: None };
    assert!(!advice::question(&item, &filters, &known).is_empty());
    for range in filters.iter().filter_map(|f| f.range.as_ref()) {
        assert!(range.value.is_finite() && range.min.is_none_or(f64::is_finite) && range.max.is_none_or(f64::is_finite), "{range:?} in\n{text}");
    }
    true
}

#[test]
fn nothing_breaks() {
    let lists = TradeLists::read(include_str!("fixtures/trade-items.json"), include_str!("fixtures/trade-stats.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/reference-items.json")).unwrap();
    let texts: Vec<&str> = cases.iter().map(|case| case["text"].as_str().unwrap()).collect();
    // The same numbers each time, so that a failure can be repeated
    let mut state = 7u64;
    let mut random = |below: usize| {
        state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (state >> 33) as usize % below.max(1)
    };
    let (mut read, mut tried) = (0, 0);
    let mut check = |text: String| {
        tried += 1;
        read += usize::from(use_everything(&text, &lists));
    };
    for text in &texts {
        let lines: Vec<&str> = text.lines().collect();
        for _ in 0..12 {
            let mut some = lines.clone();
            some.remove(random(some.len()));
            check(some.join("\n"));
            some.swap(random(lines.len() - 1), random(lines.len() - 1));
            check(some.join("\n"));
            let other: Vec<&str> = texts[random(texts.len())].lines().collect();
            some.insert(random(some.len()), other[random(other.len())]);
            check(some.join("\r\n"));
            let numbers = ["0", "-1", "99999999999999999999", "1e9", "0.0000001", "NaN", ""][random(7)];
            check(text.replace(["1", "5", "2"][random(3)], numbers));
            let end = (0..=random(text.len())).rev().find(|i| text.is_char_boundary(*i)).unwrap();
            check(text[..end].to_owned());
        }
    }
    assert!(read * 3 > tried, "only {read} of {tried} could be read, so this tests little");
}
