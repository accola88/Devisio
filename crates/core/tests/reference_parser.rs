//! Compares the parser with the results of Kalandra's parser for the same item texts.

use devisio_core::data::for_item_text;
use devisio_core::lists::TradeLists;
use devisio_core::parser::parse;
use serde_json::Value;

fn close(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() < 1e-6,
        (a, b) => a.is_none() && b.is_none(),
    }
}

#[test]
fn matches_the_reference() {
    let lists = TradeLists::read(include_str!("fixtures/trade-items.json"), include_str!("fixtures/trade-stats.json")).unwrap();
    let cases: Vec<Value> = serde_json::from_str(include_str!("fixtures/reference-items.json")).unwrap();
    let (mut problems, mut checked) = (Vec::new(), 0);
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        let text = case["text"].as_str().unwrap();
        if case.get("error").is_some() {
            // The reference reads one language at a time; German works here
            if for_item_text(text).is_some_and(|d| d.lang == "en") && parse(text, &lists).is_ok() {
                problems.push(format!("{name}: expected an error"));
            }
            continue;
        }
        checked += 1;
        let want = &case["item"];
        let got = match parse(text, &lists) {
            Ok(item) => item,
            Err(e) => {
                problems.push(format!("{name}: {e}"));
                continue;
            }
        };
        let mut check = |what: &str, ok: bool, got: String, want: &Value| {
            if !ok {
                problems.push(format!("{name}: {what}: got {got}, want {want}"));
            }
        };
        check("base", got.info.ref_name == want["ref"], got.info.ref_name.clone(), &want["ref"]);
        check("rarity", got.rarity.map(|r| r.as_str()) == want["rarity"].as_str(), format!("{:?}", got.rarity), &want["rarity"]);
        check("category", got.category.as_deref() == want["category"].as_str(), format!("{:?}", got.category), &want["category"]);
        let numbers = [
            ("ilvl", got.item_level.map(f64::from)),
            ("quality", got.quality.map(f64::from)),
            ("gemLevel", got.gem_level.map(f64::from)),
            ("mapTier", got.map_tier.map(f64::from)),
            ("ar", got.armour),
            ("ev", got.evasion),
            ("es", got.energy_shield),
            ("pdmg", got.physical),
            ("edmg", got.elemental),
            ("aps", got.attack_speed),
            ("crit", got.crit),
        ];
        for (key, value) in numbers {
            check(key, close(value, want[key].as_f64()), format!("{value:?}"), &want[key]);
        }
        for (key, value) in [("corrupted", got.corrupted), ("unid", got.unidentified), ("mirrored", got.mirrored)] {
            check(key, Some(value) == want[key].as_bool(), value.to_string(), &want[key]);
        }
        let mods: Vec<String> = got.mods.iter().map(|m| {
            let stats: Vec<_> = m.stats.iter().map(|s| format!("{} {:?}", s.stat.refs, s.roll.map(|r| (r.value, r.min, r.max)))).collect();
            format!("{} {:?} {:?} {:?} {}", m.info.kind.as_str(), m.info.generation.map(|g| g.as_str()), m.info.name, m.info.tier, stats.join("; "))
        }).collect();
        // The reference also adds the runes saved for a category, which is an editing feature
        let want_mods: Vec<String> = want["mods"].as_array().unwrap().iter().filter(|m| m["type"] != "added-rune").map(|m| {
            let stats: Vec<_> = m["stats"].as_array().unwrap().iter().map(|s| {
                let roll = s["value"].as_f64().map(|v| (v, s["min"].as_f64().unwrap(), s["max"].as_f64().unwrap()));
                format!("{} {:?}", s["ref"].as_str().unwrap(), roll)
            }).collect();
            format!("{} {:?} {:?} {:?} {}", m["type"].as_str().unwrap(), m["gen"].as_str(), m["name"].as_str().map(str::to_owned), m["tier"].as_u64().map(|t| t as u32), stats.join("; "))
        }).collect();
        for i in 0..mods.len().max(want_mods.len()) {
            if mods.get(i) != want_mods.get(i) {
                problems.push(format!("{name}: mod {i}:\n     got {:?}\n    want {:?}", mods.get(i), want_mods.get(i)));
            }
        }
        let unknown: Vec<&str> = want["unknown"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        if got.unknown != unknown {
            problems.push(format!("{name}: unknown: got {:?}, want {unknown:?}", got.unknown));
        }
    }
    assert!(checked >= 60, "only {checked} items checked");
    assert!(problems.is_empty(), "{} problems in {checked} items:\n{}", problems.len(), problems.join("\n"));
}
