//! Compares Devisio with what `tools/reference/reference.test.ts` wrote about Kalandra. See docs/ARCHITECTURE.md.

use devisio_core::estimate::{estimate, Ask, Reliability};
use devisio_core::filters::stat_filters;
use devisio_core::item::{ModType, Rarity};
use devisio_core::listing_text::item_text;
use devisio_core::lists::TradeLists;
use devisio_core::parser::parse;
use devisio_core::session::experience;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::BufRead;

type Counts = BTreeMap<String, (usize, Vec<String>)>;

fn same(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a - b).abs() <= 1e-6 * b.abs().max(1.0),
        (a, b) => a.is_none() && b.is_none(),
    }
}

fn item(case: &Value, lists: &TradeLists) -> Vec<(String, String)> {
    let text = case["text"].as_str().unwrap();
    let mut out = Vec::new();
    let got = match (parse(text, lists), case.get("error")) {
        (Ok(item), None) => item,
        (Err(_), Some(_)) => return out,
        (Ok(_), Some(e)) => return vec![("only Devisio reads it".into(), e.to_string())],
        (Err(e), None) => return vec![("only Kalandra reads it".into(), e.to_string())],
    };
    let want = &case["item"];
    let mut add = |what: &str, got: String, want: String| {
        if got != want {
            out.push((what.to_owned(), format!("got {got}, want {want}")));
        }
    };
    let word = |v: &Value| v.as_str().unwrap_or("none").to_owned();
    add("base", got.info.ref_name.clone(), word(&want["ref"]));
    add("rarity", got.rarity.map_or("none", Rarity::as_str).into(), word(&want["rarity"]));
    add("category", got.category.clone().unwrap_or_else(|| "none".into()), word(&want["category"]));
    for (key, own) in [("corrupted", got.corrupted), ("unid", got.unidentified), ("mirrored", got.mirrored)] {
        add(key, own.to_string(), want[key].to_string());
    }
    let numbers = [
        ("ilvl", got.item_level.map(f64::from)),
        ("quality", got.quality.map(f64::from)),
        ("gemLevel", got.gem_level.map(f64::from)),
        ("mapTier", got.map_tier.map(f64::from)),
        ("stack", got.stack.map(|s| f64::from(s.0))),
        ("ar", got.armour),
        ("ev", got.evasion),
        ("es", got.energy_shield),
        ("block", got.block),
        ("pdmg", got.physical),
        ("edmg", got.elemental),
        ("aps", got.attack_speed),
        ("crit", got.crit),
        ("spirit", got.spirit),
    ];
    for (key, own) in numbers {
        if !same(own, want[key].as_f64()) {
            add(key, format!("{own:?}"), want[key].to_string());
        }
    }
    let show = |v: Option<(f64, f64, f64)>| v.map_or("-".into(), |(a, b, c)| format!("{a:.3} {b:.3} {c:.3}"));
    let own: Vec<String> = got.mods.iter().map(|m| {
        let stats: Vec<String> = m.stats.iter().map(|s| format!("{} [{}]", s.stat.refs, show(s.roll.map(|r| (r.value, r.min, r.max))))).collect();
        let kind = if m.info.kind == ModType::Augment { "augment" } else { m.info.kind.as_str() };
        format!("{kind} {} {} {:?} {}", m.info.generation.map_or("-", |g| g.as_str()), m.info.name.as_deref().unwrap_or("-"), m.info.tier, stats.join("; "))
    }).collect();
    let wanted: Vec<String> = want["mods"].as_array().unwrap().iter().map(|m| {
        let stats: Vec<String> = m["stats"].as_array().unwrap().iter().map(|s| {
            let roll = s["value"].as_f64().map(|v| (v, s["min"].as_f64().unwrap_or(f64::NAN), s["max"].as_f64().unwrap_or(f64::NAN)));
            format!("{} [{}]", s["ref"].as_str().unwrap(), show(roll))
        }).collect();
        let kind = m["type"].as_str().unwrap();
        let kind = if kind == "rune" { "augment" } else { kind };
        format!("{kind} {} {} {:?} {}", m["gen"].as_str().unwrap_or("-"), m["name"].as_str().unwrap_or("-"), m["tier"].as_u64().map(|t| t as u32), stats.join("; "))
    }).collect();
    for i in 0..own.len().max(wanted.len()) {
        let at = |list: &[String]| list.get(i).cloned().unwrap_or_else(|| "nothing".into());
        add("modifier", at(&own), at(&wanted));
    }
    add("not recognised", format!("{:?}", got.unknown), format!("{:?}", want["unknown"].as_array().unwrap().iter().filter_map(Value::as_str).collect::<Vec<_>>()));

    if let Some(all) = case["filters"].as_array() {
        // Crafted and fractured lines come twice there, once for crafters. The rarity and the empty places have other forms here
        let is_other = |f: &&Value| {
            let name = f["ref"].as_str().unwrap_or_default();
            f["hidden"] != "filters.hide_for_crafting" && name != "Rarity: Magic" && !name.starts_with("# Empty")
        };
        let ends = |a: Option<f64>, b: Option<f64>, c: Option<f64>| {
            let one = |v: Option<f64>| v.map_or("-".into(), |v| format!("{v:.2}"));
            format!("{}..{} at {}", one(a), one(b), one(c))
        };
        let mut wanted: Vec<String> = all.iter().filter(is_other).map(|f| {
            format!("{} {} {}", f["ref"].as_str().unwrap_or_default(), ends(f["min"].as_f64(), f["max"].as_f64(), f["value"].as_f64()), f["disabled"] == false)
        }).collect();
        let mut own: Vec<String> = stat_filters(&got, 10.0, false).iter().filter(|f| !f.refs.starts_with("# Empty")).map(|f| {
            let r = f.range.as_ref();
            format!("{} {} {}", f.refs, ends(r.and_then(|r| r.min), r.and_then(|r| r.max), r.map(|r| r.value)), f.enabled)
        }).collect();
        wanted.sort();
        own.sort();
        let (missing, extra): (Vec<_>, Vec<_>) = (wanted.iter().filter(|w| !own.contains(w)).collect(), own.iter().filter(|o| !wanted.contains(o)).collect());
        if !missing.is_empty() || !extra.is_empty() {
            out.push(("filter".into(), format!("got {extra:?}, want {missing:?}")));
        }
    }
    out
}

fn price(case: &Value) -> Option<(String, String)> {
    let asks: Vec<Ask> = case["listings"].as_array()?.iter().map(|l| Ask {
        seller: l[0].as_str().unwrap().into(),
        price: l[1].as_f64().unwrap(),
        age: l[2].as_f64().unwrap(),
        instant: l[3].as_bool().unwrap(),
    }).collect();
    let got = estimate(&asks, case["matched"].as_u64()? as usize);
    let want = &case["want"];
    let same = match &got {
        None => want.is_null(),
        Some(e) => {
            let name = match e.reliability {
                Reliability::High => "high",
                Reliability::Medium => "medium",
                Reliability::Low => "low",
            };
            same(Some(e.quick), want["low"].as_f64()) && same(Some(e.fair), want["price"].as_f64()) && same(Some(e.high), want["high"].as_f64())
                && want["reliability"] == name && want["sellers"] == e.sellers && want["leftOut"] == e.left_out
        }
    };
    if same {
        return None;
    }
    // Devisio also leaves out one seller who asks less than half of the next
    let mut prices: BTreeMap<&str, f64> = BTreeMap::new();
    asks.iter().for_each(|a| {
        let best = prices.entry(&a.seller).or_insert(a.price);
        *best = best.min(a.price);
    });
    let mut prices: Vec<f64> = prices.into_values().collect();
    prices.sort_by(f64::total_cmp);
    let left_one_more = got.as_ref().is_some_and(|e| want["leftOut"].as_u64().map(|n| n + 1) == Some(e.left_out as u64));
    let has_gap = left_one_more || prices.windows(2).any(|w| w[0] < w[1] * 0.5);
    Some((if has_gap { "price with one seller far below (wanted)" } else { "price" }.into(), format!("got {got:?}, want {want}")))
}

fn main() {
    let file = std::env::args().nth(1).expect("the file that reference.test.ts wrote");
    let lists = TradeLists::read(
        include_str!("../tests/fixtures/trade-items.json"),
        include_str!("../tests/fixtures/trade-stats.json"),
    ).unwrap();
    let (mut total, mut problems) = (BTreeMap::<String, usize>::new(), Counts::new());
    for line in std::io::BufReader::new(std::fs::File::open(file).unwrap()).lines() {
        let case: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let kind = format!("{} {}", case["k"].as_str().unwrap(), case["lang"].as_str().unwrap_or("")).trim().to_owned();
        *total.entry(kind.clone()).or_default() += 1;
        let found = match case["k"].as_str().unwrap() {
            "price" => price(&case).into_iter().collect(),
            "xp" => {
                let got = experience(case["level"].as_u64().unwrap() as u32, case["area"].as_u64().unwrap() as u32);
                if same(Some(got), case["want"].as_f64()) { Vec::new() } else { vec![("experience".into(), format!("{got} for {case}"))] }
            }
            "listing" => {
                let (got, want) = (item_text(&case["item"]), case["text"].as_str());
                // Kalandra's text has an older name of the damage and a short header, which the game accepts as well
                let same = |t: &str| t.replace("\nCold Damage:", "\nElemental Damage:").replace("{ Unique }", "{ Unique Modifier }");
                if got.as_deref().map(same) == want.map(same) { Vec::new() } else { vec![("text".into(), format!("\n{}\n-- want\n{}", got.unwrap_or_default(), want.unwrap_or_default()))] }
            }
            _ => item(&case, &lists),
        };
        for (what, detail) in found {
            let entry = problems.entry(format!("{kind}: {what}")).or_default();
            entry.0 += 1;
            let limit = std::env::var("SHOW").ok().and_then(|n| n.parse().ok()).unwrap_or(3);
            if entry.1.len() < limit {
                entry.1.push(format!("{detail}\n      {}", case["text"].as_str().unwrap_or("").replace('\n', "\n      ")));
            }
        }
    }
    println!("{total:?}");
    for (what, (count, examples)) in &problems {
        println!("\n== {what}: {count}");
        examples.iter().for_each(|e| println!("   {e}"));
    }
}
