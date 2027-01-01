//! Turns an item into the filters of a trade search.

use crate::data::{self, Matcher, Stat, StatTrade};
use crate::item::*;
use std::sync::Arc;

#[derive(Debug, Clone, PartialEq)]
pub struct Range {
    pub value: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// The ends the user gets back to when they clear and set the filter again.
    pub default: (f64, f64),
    pub bounds: Option<(f64, f64)>,
    pub dp: bool,
    /// The roll with the sign it has in the data. The text of a negative one says `reduced` or `less` instead.
    pub signed: f64,
    pub lower_is_better: bool,
    /// The trade site stores the stat with the other sign.
    pub inverted: bool,
}

#[derive(Debug, Clone)]
pub struct StatFilter {
    pub ids: Vec<String>,
    pub refs: String,
    pub text: String,
    /// `property`, `pseudo` or the modifier type.
    pub tag: &'static str,
    pub range: Option<Range>,
    pub option: Option<f64>,
    pub enabled: bool,
    /// Shown only on request, since it rarely changes the price.
    pub hidden: bool,
    /// Listings must not have the stat.
    pub not: bool,
    pub tier: Option<u32>,
    pub generation: Option<Generation>,
    /// The roll within its tier, from 0 to 1.
    pub quality: Option<f64>,
    /// How much of the value comes from runes, if any does.
    pub from_runes: Option<f64>,
}

/// Writes the sign before the number where the game does, as in `+# to Dexterity`. The data leaves it out.
pub fn with_sign(refs: &str, text: &str, value: f64) -> String {
    let is_added = refs.starts_with("# to ") || refs.starts_with("#% to ");
    if !is_added || text.matches('#').count() != 1 || text.contains("+#") || text.contains("-#") {
        return text.to_owned();
    }
    text.replace('#', if value < 0.0 { "-#" } else { "+#" })
}

/// A wider search for an item that has nearly no equals: first with lower rolls, then also without its weakest modifier.
/// What it finds is a bit worse than the item, so its price is a lower limit. None if there is nothing left to widen.
pub fn widen(stats: &[StatFilter], step: usize) -> Option<Vec<StatFilter>> {
    let mut wider = stats.to_vec();
    let mut is_wider = false;
    for range in wider.iter_mut().filter(|s| s.enabled && !s.not).filter_map(|s| s.range.as_mut()) {
        // Where less is better there is only a highest value, and the lowest one can be below zero
        if let Some(min) = range.min.filter(|min| *min != 0.0) {
            let lower = min - min.abs() * 0.2;
            range.min = Some(if range.dp { lower } else { lower.floor() });
            is_wider = true;
        } else if let Some(max) = range.max.filter(|max| *max != 0.0 && range.min.is_none()) {
            let higher = max + max.abs() * 0.2;
            range.max = Some(if range.dp { higher } else { higher.ceil() });
            is_wider = true;
        }
    }
    if step > 0 {
        let is_modifier = |s: &&mut StatFilter| s.enabled && !s.not && s.tag != "property";
        let all = wider.iter_mut().filter(is_modifier).count();
        // A total alone says little about an item, a single modifier of its own says more
        let least = if wider.iter().any(|s| s.enabled && s.tag == "pseudo") { 3 } else { 2 };
        if all < least {
            return None;
        }
        // The worst tier, and of the same tier the worst roll. A total without a tier says more than one modifier
        let worth = |s: &StatFilter| (std::cmp::Reverse(s.tier.unwrap_or(0)), s.quality.unwrap_or(1.0));
        let weakest = wider.iter_mut().filter(is_modifier).min_by(|a, b| {
            let (a, b) = (worth(a), worth(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        weakest?.enabled = false;
        is_wider = true;
    }
    is_wider.then_some(wider)
}

/// The place in its range from which the roll of a unique is high, where 1 is the best.
const HIGH_ROLL: f64 = 0.9;
/// The share of the rolls that must be high, since of many rolls one is often high by chance.
const HIGH_SHARE: f64 = 0.4;

/// Whether the roll of a unique can be better or worse than that of another copy.
fn differs(filter: &StatFilter) -> bool {
    let is_one_sided = |r: &Range| r.bounds.is_some() && r.min.is_some() != r.max.is_some();
    !filter.hidden && filter.quality.is_some() && filter.range.as_ref().is_some_and(is_one_sided)
}

fn is_high(filter: &StatFilter) -> bool {
    differs(filter) && filter.quality.is_some_and(|q| q >= HIGH_ROLL - 1e-6)
}

/// Turns on the high rolls of a unique when it has enough of them. The cheapest copies have low rolls, so their price
/// would be too low for it. After `stash-prices/high-rolls.ts` of Kalandra. Returns whether it has enough.
fn enable_high_rolls(filters: &mut [StatFilter]) -> bool {
    let all = filters.iter().filter(|f| differs(f)).count();
    let high = filters.iter().filter(|f| is_high(f)).count();
    let has_enough = high as f64 >= all as f64 * HIGH_SHARE;
    if has_enough {
        filters.iter_mut().filter(|f| is_high(f)).for_each(|f| f.enabled = true);
    }
    has_enough
}

/// Whether other copies of the unique lack this modifier.
fn is_extra(filter: &StatFilter) -> bool {
    matches!(filter.tag, "variant" | "mutated" | "corrupted")
}

/// Accepts every roll of the modifier.
fn accept_any_roll(filter: &mut StatFilter) {
    if let Some(range) = filter.range.as_mut() {
        (range.min, range.max) = (None, None);
    }
}

/// A wider search for a unique without equals: first with any rolls, then with only the best of the modifiers that other
/// copies lack, and at last without it. None if there is nothing left to widen.
pub fn widen_unique(filters: &[StatFilter], step: usize) -> Option<Vec<StatFilter>> {
    let mut wider = filters.to_vec();
    let mut is_wider = false;
    for filter in wider.iter_mut().filter(|f| f.enabled && differs(f)) {
        if is_extra(filter) {
            accept_any_roll(filter);
        } else {
            filter.enabled = false;
        }
        is_wider = true;
    }
    if step > 0 {
        let mut extra: Vec<&mut StatFilter> = wider.iter_mut().filter(|f| f.enabled && is_extra(f)).collect();
        extra.sort_by(|a, b| b.quality.unwrap_or(1.0).total_cmp(&a.quality.unwrap_or(1.0)));
        let kept = usize::from(step == 1 && extra.len() > 1);
        is_wider = extra.len() > kept;
        extra.into_iter().skip(kept).for_each(|f| f.enabled = false);
    }
    is_wider.then_some(wider)
}

#[derive(Debug, Clone)]
struct Source {
    refs: String,
    kind: ModType,
    generation: Option<Generation>,
    tier: Option<u32>,
    roll: Option<Roll>,
    dp: bool,
}

/// A stat with all modifiers of the item that add to it.
#[derive(Debug, Clone)]
struct Total {
    stat: Arc<Stat>,
    kind: ModType,
    text: String,
    sources: Vec<Source>,
}

impl Total {
    fn from_runes(&self) -> Option<f64> {
        let mut runes = self.sources.iter().filter(|s| s.kind == ModType::Augment).peekable();
        runes.peek()?;
        Some(runes.map(|s| s.roll.map_or(1.0, |r| r.value)).sum())
    }

    /// The liquids that put this passive on an amulet.
    fn oils(&self) -> Option<&[String]> {
        let matcher = self.stat.matchers.iter().find(|m| m.string == self.text)?;
        (!matcher.oils.is_empty()).then_some(matcher.oils.as_slice())
    }

    fn roll(&self) -> Option<Roll> {
        match self.sources.as_slice() {
            [one] => one.roll,
            many => {
                let mut sum = Roll::default();
                for roll in many.iter().map(|s| s.roll.unwrap_or(Roll { value: 1.0, min: 1.0, max: 1.0, ..Roll::default() })) {
                    sum.value += roll.value;
                    sum.min += roll.min;
                    sum.max += roll.max;
                    sum.option = roll.option;
                }
                Some(sum)
            }
        }
    }
}

/// The roll with what a catalyst adds. The game writes the roll of the modifier without it.
pub(crate) fn with_increase(info: &ModInfo, roll: Roll) -> Roll {
    let Some(percent) = info.roll_incr.filter(|p| *p != 0.0 && !roll.unscalable) else { return roll };
    let rounding = if roll.dp { 100.0 } else { 1.0 };
    let scale = |v: f64| ((v + v * percent / 100.0 + f64::EPSILON) * rounding).trunc() / rounding;
    Roll { value: scale(roll.value), min: scale(roll.min), max: scale(roll.max), ..roll }
}

fn totals(item: &Item) -> Vec<Total> {
    let mut out: Vec<Total> = Vec::new();
    for m in &item.mods {
        for s in &m.stats {
            let source = Source {
                refs: s.stat.refs.clone(),
                kind: m.info.kind,
                generation: m.info.generation,
                tier: m.info.tier,
                roll: s.roll.map(|r| with_increase(&m.info, r)),
                dp: s.stat.dp.is_some() || s.roll.is_some_and(|r| r.dp),
            };
            let is_choice = matches!(s.stat.refs.as_str(), "Allocates #" | "Legacy of #");
            let same = out.iter_mut().find(|t| {
                let grouped = t.kind == m.info.kind || (t.kind.is_explicit() && m.info.kind.is_explicit());
                grouped && t.stat.refs == s.stat.refs && (!is_choice || t.text == s.matcher.string)
            });
            match same {
                Some(total) => {
                    if m.info.kind == ModType::Fractured {
                        total.kind = ModType::Fractured;
                    }
                    total.sources.push(source);
                }
                None => out.push(Total {
                    stat: s.stat.clone(),
                    kind: m.info.kind,
                    text: s.matcher.string.clone(),
                    sources: vec![source],
                }),
            }
        }
    }
    out
}

fn decimals(value: f64, dp: Option<i32>) -> i32 {
    match dp {
        Some(-1) => match value.abs() {
            v if v >= 10.0 => 0,
            v if v < 2.3 => 2,
            _ => 1,
        },
        Some(places) => places,
        None => 0,
    }
}

fn percent_of(value: f64, delta: f64, percent: f64, up: bool, dp: Option<i32>) -> f64 {
    let result = value + delta * percent / 100.0;
    // Without the small part, a whole number that is not exact would go one step too far
    match decimals(value, dp) {
        0 if up => (result - 1e-9).ceil() + 0.0,
        0 => (result + 1e-9).floor(),
        // A time such as 0.6 is rounded, so one step more keeps the item itself within its bounds
        places => {
            let rounding = 10f64.powi(places);
            let result = (result + f64::EPSILON) * rounding;
            (if up { result.ceil() } else { result.floor() }) / rounding
        }
    }
}

fn round_roll(value: f64, dp: Option<i32>) -> f64 {
    let rounding = 10f64.powi(decimals(value, dp));
    let scaled = value * rounding;
    (scaled + scaled.signum() * 1e-9).trunc() / rounding
}

pub(crate) fn matcher_for<'s>(stat: &'s Stat, roll: Option<&Roll>) -> Option<&'s Matcher> {
    let plain = || stat.matchers.iter().find(|m| m.value.is_none());
    let Some(roll) = roll else { return plain().or(stat.matchers.first()) };
    let exact = stat.matchers.iter().find(|m| m.value.is_some() && m.value == Some(roll.option.unwrap_or(roll.value)));
    let same_sign = (roll.min > 0.0) == (roll.max > 0.0) && (roll.min < 0.0) == (roll.max < 0.0);
    let negate = same_sign && roll.value < 0.0;
    exact.or_else(|| stat.matchers.iter().find(|m| m.value.is_none() && m.negate == negate)).or_else(plain)
}

fn to_filter(total: &Total, percent: f64, item: &Item) -> StatFilter {
    let stat = &total.stat;
    let roll = total.roll();
    let is_unique = item.rarity == Some(Rarity::Unique);
    let matcher = matcher_for(stat, roll.as_ref());
    let option = if stat.trade.option { total.sources[0].roll.and_then(|r| r.option) } else { None };
    let tier = total.sources.iter().filter(|s| s.kind.is_explicit()).find_map(|s| s.tier);
    // The tier of one part says nothing about a total
    let tier = tier.filter(|_| total.kind != ModType::Pseudo || total.sources.len() == 1);
    let mut filter = StatFilter {
        ids: stat.ids(total.kind.as_str()).cloned().unwrap_or_default(),
        refs: stat.refs.clone(),
        text: if option.is_some() { total.text.clone() } else { matcher.map_or(stat.refs.clone(), |m| m.string.clone()) },
        tag: total.kind.as_str(),
        range: None,
        option,
        enabled: stat.trade.option,
        hidden: false,
        not: false,
        tier,
        generation: total.sources.first().and_then(|s| s.generation),
        quality: None,
        from_runes: total.from_runes(),
    };
    if stat.trade.option {
        filter.tag = if total.kind == ModType::Enchant { "enchant" } else { "variant" };
    } else if total.kind == ModType::Explicit {
        let fixed = item.info.unique.as_ref().and_then(|u| u.fixed_stats.as_ref());
        if fixed.is_some_and(|fixed| !fixed.contains(&stat.refs)) {
            filter.tag = "variant";
        } else if is_unique && total.sources.iter().any(|s| s.generation == Some(Generation::Mutated)) {
            filter.tag = "mutated";
        }
    } else if total.kind == ModType::Enchant && total.sources.iter().any(|s| s.generation == Some(Generation::Corrupted)) {
        filter.tag = "corrupted";
    }

    // The value of a mere choice is its number on the trade site. Two of the same must not add up to that of another one
    let is_choice = option.is_some() && total.sources[0].roll.is_some_and(|r| r.option == Some(r.value));
    if let Some(roll) = roll.filter(|_| !is_choice) {
        filter.range = Some(range(total, &roll, percent, item, matcher.is_some_and(|m| m.negate)));
        let spread = roll.max - roll.min;
        if spread.abs() > f64::EPSILON {
            let share = ((roll.value - roll.min) / spread).clamp(0.0, 1.0);
            filter.quality = Some(if stat.better < 0 { 1.0 - share } else { share });
        }
    }
    let is_plain = matches!(filter.tag, "implicit" | "explicit")
        || (filter.tag == "pseudo" && !total.sources.iter().any(|s| s.kind == ModType::Enchant));
    let is_jewel_implicit = filter.tag == "implicit" && item.has_category("Jewel");
    if is_unique && is_plain && !is_jewel_implicit && filter.refs != "# uses remaining" {
        // Every copy of the unique has the same roll, so searching for it changes nothing
        match &mut filter.range {
            None => filter.hidden = true,
            Some(range) if range.bounds.is_none() => {
                range.min = None;
                range.max = None;
                filter.hidden = true;
            }
            Some(_) => {}
        }
    }
    filter
}

fn range(total: &Total, roll: &Roll, percent: f64, item: &Item, negate: bool) -> Range {
    let stat = &total.stat;
    let is_unique = item.rarity == Some(Rarity::Unique);
    let is_magic = item.rarity == Some(Rarity::Magic);
    let is_perfect = (stat.better > 0 && roll.value >= roll.max) || (stat.better < 0 && roll.value <= roll.min);
    let buys_perfect = is_unique
        || (is_magic && item.in_category(&["Jewel", "TowerAugment"]))
        || total.sources.iter().any(|s| s.tier == Some(1) && s.kind == ModType::Fractured);
    let is_fixed = (is_magic && !item.is_modifiable()) || stat.refs == "Has # Charm Slot";
    let percent = if is_fixed || (buys_perfect && is_perfect) { 0.0 } else { percent };

    let dp = stat.dp.is_some() || total.sources.iter().any(|s| s.refs == stat.refs && s.dp);
    let is_crit = stat.ids("pseudo").is_some_and(|ids| ids[0] == "item.crit");
    let places = if is_crit { Some(2) } else { stat.dp.or(dp.then_some(-1)) };

    let bounds = (percent_of(roll.min, 0.0, 0.0, false, places), percent_of(roll.max, 0.0, 0.0, true, places));
    let default = if stat.better == 0 {
        (roll.value, roll.value)
    } else {
        // A unique's rolls differ within its range, those of other items with their size
        let delta = if is_unique { roll.max - roll.min } else { roll.value.abs() };
        (percent_of(roll.value, delta, -percent, false, places), percent_of(roll.value, delta, percent, true, places))
    };
    let default = (default.0.max(bounds.0), default.1.min(bounds.1));
    let shows_bounds = is_unique && roll.min != roll.max && stat.better != 0;
    let is_reload = stat.ids("pseudo").is_some_and(|ids| ids[0] == "item.reload_time");
    let better = if is_reload { -1 } else { stat.better };

    let mut range = Range {
        value: round_roll(roll.value, places),
        min: (better >= 0).then_some(default.0),
        max: (better <= 0).then_some(default.1),
        default,
        bounds: shows_bounds.then_some(bounds),
        dp,
        signed: round_roll(roll.value, places),
        lower_is_better: better < 0,
        inverted: stat.trade.inverted,
    };
    if negate {
        let flip = |(a, b): (f64, f64)| (-b, -a);
        range = Range {
            value: -range.value,
            min: range.max.map(|v| -v),
            max: range.min.map(|v| -v),
            default: flip(range.default),
            bounds: range.bounds.map(flip),
            dp,
            signed: range.signed,
            lower_is_better: range.lower_is_better,
            inverted: !range.inverted,
        };
    }
    range
}

// ---- Weapon and armour properties ----

struct Parts {
    flat: &'static [&'static str],
    increased: &'static [&'static str],
}

impl Parts {
    /// What the modifiers add, and by how many percent they increase it.
    fn sums(&self, stats: &[Total]) -> (Roll, Roll) {
        let sum = |refs: &[&str]| {
            let mut sum = Roll::default();
            for roll in stats.iter().filter(|t| refs.contains(&t.stat.refs.as_str())).filter_map(Total::roll) {
                sum.value += roll.value;
                sum.min += roll.min;
                sum.max += roll.max;
            }
            sum
        };
        (sum(self.flat), sum(self.increased))
    }
}

fn more(percent: f64) -> f64 {
    1.0 + percent / 100.0
}

const ARMOUR_PARTS: Parts = Parts {
    flat: &["# to Armour"],
    increased: &[
        "#% increased Armour", "#% increased Armour and Energy Shield", "#% increased Armour and Evasion",
        "#% increased Armour, Evasion and Energy Shield",
    ],
};
const EVASION_PARTS: Parts = Parts {
    flat: &["# to Evasion Rating"],
    increased: &[
        "#% increased Evasion Rating", "#% increased Armour and Evasion", "#% increased Evasion and Energy Shield",
        "#% increased Armour, Evasion and Energy Shield",
    ],
};
const SHIELD_PARTS: Parts = Parts {
    flat: &["# to maximum Energy Shield"],
    increased: &[
        "#% increased Energy Shield", "#% increased Armour and Energy Shield", "#% increased Evasion and Energy Shield",
        "#% increased Armour, Evasion and Energy Shield",
    ],
};
const WARD_PARTS: Parts = Parts { flat: &["# to maximum Runic Ward"], increased: &["#% increased Runic Ward"] };
const BLOCK_PARTS: Parts = Parts { flat: &[], increased: &["#% increased Block chance"] };
const PHYSICAL_PARTS: Parts =
    Parts { flat: &["Adds # to # Physical Damage"], increased: &["#% increased Physical Damage"] };
const ELEMENTAL_PARTS: Parts = Parts {
    flat: &["Adds # to # Lightning Damage", "Adds # to # Cold Damage", "Adds # to # Fire Damage"],
    increased: &[],
};
const CHAOS_PARTS: Parts = Parts { flat: &["Adds # to # Chaos damage"], increased: &[] };
const SPEED_PARTS: Parts = Parts { flat: &[], increased: &["#% increased Attack Speed"] };
const CRIT_PARTS: Parts =
    Parts { flat: &["#% to Critical Hit Chance"], increased: &["#% increased Critical Hit Chance"] };
const RELOAD_PARTS: Parts =
    Parts { flat: &[], increased: &["#% increased Attack Speed", "#% increased Reload speed"] };
const SPIRIT_PARTS: Parts = Parts { flat: &[], increased: &["#% increased Spirit"] };
const NO_PARTS: Parts = Parts { flat: &[], increased: &[] };

/// The property with each modifier at its roll and at the ends of its range.
/// `quality` is the quality now and the one to calculate for.
fn property(total: f64, parts: &Parts, stats: &[Total], quality: (f64, f64)) -> Roll {
    let (flat, incr) = parts.sums(stats);
    if more(incr.value) == 0.0 {
        // "No Physical Damage" leaves nothing to calculate back from
        return Roll { value: total, min: total, max: total, ..Roll::default() };
    }
    let base = total / more(quality.0) / more(incr.value) - flat.value;
    let at = |flat: f64, incr: f64| (base + flat) * more(incr) * more(quality.1);
    Roll { value: at(flat.value, incr.value), min: at(flat.min, incr.min), max: at(flat.max, incr.max), ..Roll::default() }
}

/// Calculates the properties of an item again after its modifiers or its quality changed. `old` is the item before.
pub fn rebuild(old: &Item, new: &mut Item) {
    let (before, after) = (totals(old), totals(new));
    let quality = |item: &Item, counts: bool| if counts { f64::from(item.quality.unwrap_or(0)) } else { 0.0 };
    let (was, is) = (old.clone(), new.clone());
    let again = |value: Option<f64>, parts: &Parts, by_quality: bool, digits: i32| {
        let ((flat, incr), (new_flat, new_incr)) = (parts.sums(&before), parts.sums(&after));
        // Without a change the rounded number of the game stays
        let is_same = (flat.value, incr.value) == (new_flat.value, new_incr.value) && (!by_quality || was.quality == is.quality);
        if is_same || more(incr.value) == 0.0 {
            return value;
        }
        let base = value.unwrap_or(0.0) / more(quality(&was, by_quality)) / more(incr.value) - flat.value;
        let result = (base + new_flat.value) * more(new_incr.value) * more(quality(&is, by_quality));
        let places = 10f64.powi(digits);
        Some((result * places).round() / places).filter(|v| *v != 0.0)
    };
    if new.in_category(ARMOUR) {
        new.armour = new.armour.and_then(|v| again(Some(v), &ARMOUR_PARTS, true, 0));
        new.evasion = new.evasion.and_then(|v| again(Some(v), &EVASION_PARTS, true, 0));
        new.energy_shield = new.energy_shield.and_then(|v| again(Some(v), &SHIELD_PARTS, true, 0));
        new.ward = again(new.ward, &WARD_PARTS, false, 0);
        new.block = new.block.and_then(|v| again(Some(v), &BLOCK_PARTS, false, 0));
    } else if new.category.as_deref().is_some_and(is_weapon) {
        new.physical = again(new.physical, &PHYSICAL_PARTS, true, 1);
        new.elemental = again(new.elemental, &ELEMENTAL_PARTS, false, 1);
        new.chaos = again(new.chaos, &CHAOS_PARTS, false, 1);
        new.attack_speed = again(new.attack_speed, &SPEED_PARTS, false, 2);
        new.crit = again(new.crit, &CRIT_PARTS, false, 2);
        new.spirit = again(new.spirit, &SPIRIT_PARTS, false, 0);
        // More reload speed means less reload time
        new.reload = again(new.reload.map(|time| 1.0 / time), &RELOAD_PARTS, false, 6).map(|rate| (100.0 / rate).round() / 100.0);
    }
}

fn times(a: Roll, b: Roll) -> Roll {
    Roll { value: a.value * b.value, min: a.min * b.min, max: a.max * b.max, ..a }
}

fn plus(a: Roll, b: Roll) -> Roll {
    Roll { value: a.value + b.value, min: a.min + b.min, max: a.max + b.max, ..a }
}

fn property_filter(text: &str, id: &str, roll: Roll, dp: bool, percent: f64, item: &Item) -> StatFilter {
    let matcher = Matcher { string: text.to_owned(), advanced: None, negate: false, value: None, oils: Vec::new() };
    let ids = [("pseudo".to_owned(), vec![id.to_owned()])].into_iter().collect();
    let trade = StatTrade { ids: Some(ids), ..StatTrade::default() };
    let stat = Arc::new(Stat { refs: text.to_owned(), dp: None, better: 1, matchers: vec![matcher], trade });
    let source = Source { refs: text.to_owned(), kind: ModType::Pseudo, generation: None, tier: None, roll: Some(roll), dp };
    let total = Total { stat, kind: ModType::Pseudo, text: text.to_owned(), sources: vec![source] };
    StatFilter { tag: "property", quality: None, ..to_filter(&total, percent, item) }
}

fn property_filters(item: &Item, stats: &mut Vec<Total>, percent: f64) -> Vec<StatFilter> {
    let mut out = Vec::new();
    let now = f64::from(item.quality.unwrap_or(0));
    let q20 = (now, if item.is_modifiable() { now.max(20.0) } else { now });
    let plain = (0.0, 0.0);
    let mut add = |text: &str, id: &str, roll: Roll, dp: bool, enabled: bool, hidden: bool| {
        out.push(StatFilter { enabled, hidden, ..property_filter(text, id, roll, dp, percent, item) });
    };
    let category = item.category.as_deref().unwrap_or("");
    let mut used: Vec<&Parts> = Vec::new();

    if ARMOUR.contains(&category) {
        let rows: [(Option<f64>, &str, &str, &Parts, (f64, f64), bool); 5] = [
            (item.armour, "Armour: #", "item.armour", &ARMOUR_PARTS, q20, true),
            (item.evasion, "Evasion Rating: #", "item.evasion_rating", &EVASION_PARTS, q20, true),
            (item.energy_shield, "Energy Shield: #", "item.energy_shield", &SHIELD_PARTS, q20, true),
            (item.block, "Block: #%", "item.block", &BLOCK_PARTS, plain, false),
            (item.ward, "Runic Ward: #", "item.runic_ward", &WARD_PARTS, plain, false),
        ];
        let mut shows_any = false;
        for (value, text, id, parts, quality, enabled) in rows {
            if let Some(value) = value.filter(|v| *v != 0.0) {
                add(text, id, property(value, parts, stats, quality), false, enabled, false);
                shows_any = true;
            }
        }
        if shows_any {
            used = vec![&ARMOUR_PARTS, &EVASION_PARTS, &SHIELD_PARTS, &BLOCK_PARTS, &WARD_PARTS];
        }
    }
    if is_weapon(category) {
        let speed = property(item.attack_speed.unwrap_or(0.0), &SPEED_PARTS, stats, plain);
        let physical = times(property(item.physical.unwrap_or(0.0), &PHYSICAL_PARTS, stats, q20), speed);
        let elemental = times(property(item.elemental.unwrap_or(0.0), &ELEMENTAL_PARTS, stats, plain), speed);
        let chaos = times(property(item.chaos.unwrap_or(0.0), &CHAOS_PARTS, stats, plain), speed);
        let dps = plus(plus(physical, elemental), chaos);
        if item.elemental.or(item.chaos).is_some_and(|v| v != 0.0) {
            add("Total DPS: #", "item.total_dps", dps, false, true, false);
        }
        if item.elemental.is_some_and(|v| v != 0.0) {
            let is_small = elemental.value / dps.value < 0.15;
            add("Elemental DPS: #", "item.elemental_dps", elemental, false, !is_small, is_small);
        }
        if item.physical.is_some_and(|v| v != 0.0) {
            let is_small = physical.value / dps.value < 0.67;
            let enabled = MARTIAL_WEAPON.contains(&category) && !is_small;
            add("Physical DPS: #", "item.physical_dps", physical, false, enabled, is_small);
        }
        if item.attack_speed.is_some() {
            add("Attacks per Second: #", "item.aps", speed, true, false, false);
        }
        if let Some(crit) = item.crit {
            add("Critical Hit Chance: #%", "item.crit", property(crit, &CRIT_PARTS, stats, plain), true, false, false);
        }
        if let Some(reload) = item.reload {
            // More reload speed means less reload time
            let rate = property(1.0 / reload, &RELOAD_PARTS, stats, plain);
            let time = Roll { value: 1.0 / rate.value, min: 1.0 / rate.min, max: 1.0 / rate.max, ..rate };
            add("Reload Time: #", "item.reload_time", time, true, false, false);
        }
        if let Some(spirit) = item.spirit {
            add("Spirit: #%", "item.spirit", property(spirit, &SPIRIT_PARTS, stats, plain), false, true, false);
        }
        let shows_any = [item.attack_speed, item.crit, item.elemental, item.chaos, item.physical, item.spirit].iter().any(Option::is_some);
        if shows_any {
            used = vec![&PHYSICAL_PARTS, &ELEMENTAL_PARTS, &CHAOS_PARTS, &SPEED_PARTS, &SPIRIT_PARTS];
            stats.retain(|t| t.stat.refs != "#% to Critical Hit Chance");
        }
    }
    for prop in &item.map_props {
        let roll = property(prop.value, &NO_PARTS, stats, plain);
        add(prop.text, &format!("map.{}", prop.id), roll, false, false, prop.id == "map_revives");
    }
    stats.retain(|t| !used.iter().any(|p| p.flat.iter().chain(p.increased).any(|r| *r == t.stat.refs)));
    out
}

// ---- Totals over several modifiers ----

const ALL_RES: &[(&str, f64)] = &[
    ("#% to All Resistances", 3.0), ("#% to all Elemental Resistances", 3.0), ("#% to Fire Resistance", 1.0),
    ("#% to Cold Resistance", 1.0), ("#% to Lightning Resistance", 1.0), ("#% to Fire and Lightning Resistances", 2.0),
    ("#% to Fire and Cold Resistances", 2.0), ("#% to Cold and Lightning Resistances", 2.0),
    ("#% to Fire and Chaos Resistances", 1.0), ("#% to Cold and Chaos Resistances", 1.0),
    ("#% to Lightning and Chaos Resistances", 1.0),
];
const FIRE_RES: &[(&str, f64)] = &[
    ("#% to All Resistances", 1.0), ("#% to all Elemental Resistances", 1.0), ("#% to Fire Resistance", 1.0),
    ("#% to Fire and Lightning Resistances", 1.0), ("#% to Fire and Cold Resistances", 1.0),
    ("#% to Fire and Chaos Resistances", 1.0),
];
const COLD_RES: &[(&str, f64)] = &[
    ("#% to All Resistances", 1.0), ("#% to all Elemental Resistances", 1.0), ("#% to Cold Resistance", 1.0),
    ("#% to Fire and Cold Resistances", 1.0), ("#% to Cold and Lightning Resistances", 1.0),
    ("#% to Cold and Chaos Resistances", 1.0),
];
const LIGHTNING_RES: &[(&str, f64)] = &[
    ("#% to All Resistances", 1.0), ("#% to all Elemental Resistances", 1.0), ("#% to Lightning Resistance", 1.0),
    ("#% to Fire and Lightning Resistances", 1.0), ("#% to Cold and Lightning Resistances", 1.0),
    ("#% to Lightning and Chaos Resistances", 1.0),
];
const CHAOS_RES: &[(&str, f64)] = &[
    ("#% to All Resistances", 1.0), ("#% to Chaos Resistance", 1.0), ("#% to Fire and Chaos Resistances", 1.0),
    ("#% to Cold and Chaos Resistances", 1.0), ("#% to Lightning and Chaos Resistances", 1.0),
];
const ALL_ATTR: &[(&str, f64)] = &[("# to all Attributes", 1.0)];
const STR: &[(&str, f64)] = &[
    ("# to all Attributes", 1.0), ("# to Strength", 1.0), ("# to Strength and Intelligence", 1.0),
    ("# to Strength and Dexterity", 1.0),
];
const DEX: &[(&str, f64)] = &[
    ("# to all Attributes", 1.0), ("# to Dexterity", 1.0), ("# to Strength and Dexterity", 1.0),
    ("# to Dexterity and Intelligence", 1.0),
];
const INT: &[(&str, f64)] = &[
    ("# to all Attributes", 1.0), ("# to Intelligence", 1.0), ("# to Strength and Intelligence", 1.0),
    ("# to Dexterity and Intelligence", 1.0),
];
const LIFE: &[(&str, f64)] = &[
    ("# to maximum Life", 1.0), ("# to all Attributes", 2.0), ("# to Strength", 2.0),
    ("# to Strength and Intelligence", 2.0), ("# to Strength and Dexterity", 2.0),
];
const MANA: &[(&str, f64)] = &[
    ("# to maximum Mana", 1.0), ("# to all Attributes", 2.0), ("# to Intelligence", 2.0),
    ("# to Strength and Intelligence", 2.0), ("# to Dexterity and Intelligence", 2.0),
];
const USES: &[(&str, f64)] = &[
    ("Adds Irradiated to a Map \n# use remaining", 1.0), ("Adds Ritual Altars to a Map \n# use remaining", 1.0),
    ("Adds a Kalguuran Expedition to a Map \n# use remaining", 1.0),
    ("Adds a Mirror of Delirium to a Map \n# use remaining", 1.0),
    ("Adds an Otherworldy Breach to a Map \n# use remaining", 1.0),
    ("Empowers the Map Boss of a Map \n# use remaining", 1.0), ("Adds Abysses to a Map \n# use remaining", 1.0),
    ("Adds Vaal Beacons to a Map \n# use remaining", 1.0),
];

struct Rule {
    pseudo: &'static str,
    parts: &'static [(&'static str, f64)],
    /// Without a modifier of the first part there is no total.
    needs_first: bool,
    enabled: bool,
}

const fn rule(pseudo: &'static str, parts: &'static [(&'static str, f64)], needs_first: bool, enabled: bool) -> Rule {
    Rule { pseudo, parts, needs_first, enabled }
}

const FIRE: &str = "#% total to Fire Resistance";
const COLD: &str = "#% total to Cold Resistance";
const LIGHTNING: &str = "#% total to Lightning Resistance";
const EACH_ELEMENT: &str = "#% total to all Elemental Resistances";
const EACH_ATTRIBUTE: &str = "+# total to all Attributes";

const RULES: &[Rule] = &[
    rule(EACH_ELEMENT, ALL_RES, false, false),
    rule("#% total Elemental Resistance", ALL_RES, false, true),
    rule(FIRE, FIRE_RES, false, false),
    rule(COLD, COLD_RES, false, false),
    rule(LIGHTNING, LIGHTNING_RES, false, false),
    rule("#% total to Chaos Resistance", CHAOS_RES, false, true),
    rule(EACH_ATTRIBUTE, ALL_ATTR, false, false),
    rule("+# total to Strength", STR, false, false),
    rule("+# total to Dexterity", DEX, false, false),
    rule("+# total to Intelligence", INT, false, false),
    rule("+# total maximum Life", LIFE, true, true),
    rule("+# total maximum Mana", MANA, true, false),
    rule("#% total increased maximum Energy Shield", &[("#% increased maximum Energy Shield", 1.0)], false, false),
    rule("+# total maximum Energy Shield", &[("# to maximum Energy Shield", 1.0)], false, false),
    rule("#% increased Movement Speed", &[("#% increased Movement Speed", 1.0)], false, true),
    rule("# uses remaining", USES, false, true),
];

fn pseudo_filters(item: &Item, stats: &mut Vec<Total>, percent: f64) -> Vec<StatFilter> {
    let mut out: Vec<StatFilter> = Vec::new();
    for rule in RULES {
        let mut sources = Vec::new();
        for total in stats.iter() {
            let Some((_, factor)) = rule.parts.iter().find(|(refs, _)| *refs == total.stat.refs) else { continue };
            for source in &total.sources {
                let Some(roll) = source.roll else { continue };
                let scaled = Roll { value: roll.value * factor, min: roll.min * factor, max: roll.max * factor, option: None, ..roll };
                sources.push(Source { roll: Some(scaled), ..source.clone() });
            }
        }
        if rule.pseudo == EACH_ELEMENT {
            sources = lowest_element(sources);
        }
        if sources.is_empty() || (rule.needs_first && !sources.iter().any(|s| s.refs == rule.parts[0].0)) {
            continue;
        }
        let Some(stat) = data_of(item).stat_by_ref(rule.pseudo, Some("pseudo")) else { continue };
        let is_only = |kind: ModType| sources.len() == 1 && sources[0].kind == kind;
        let from_rune = sources.iter().all(|s| s.kind == ModType::Augment);
        let from_base = rule.pseudo == "#% increased Movement Speed" && is_only(ModType::Implicit);
        let total = Total { text: stat.matchers[0].string.clone(), stat, kind: ModType::Pseudo, sources };
        let mut filter = to_filter(&total, percent, item);
        filter.enabled = rule.enabled && !from_rune && !from_base;
        filter.hidden |= rule.pseudo == EACH_ELEMENT;
        out.push(filter);
    }
    stats.retain(|t| !RULES.iter().any(|r| r.parts.iter().any(|(refs, _)| *refs == t.stat.refs)));

    keep_best_element(&mut out);
    thin_attributes(&mut out);
    out
}

/// The sources of the resistance that all three elements have at least. Each roll comes in times its number of elements.
fn lowest_element(sources: Vec<Source>) -> Vec<Source> {
    let elements = |refs: &str| ["Fire", "Cold", "Lightning"].map(|e| refs.contains(e));
    let is_all = |refs: &str| refs.contains("All Resistances") || refs.contains("all Elemental");
    let mut sums = [0.0; 3];
    let mut out = Vec::new();
    let mut single = Vec::new();
    for source in sources {
        let Some(roll) = source.roll else { continue };
        if is_all(&source.refs) {
            let third = |v: f64| v / 3.0;
            let one = Roll { value: third(roll.value), min: third(roll.min), max: third(roll.max), ..roll };
            out.push(Source { roll: Some(one), ..source });
        } else {
            let hit = elements(&source.refs);
            let count = hit.iter().filter(|h| **h).count() as f64;
            let one = Roll { value: roll.value / count, min: roll.min / count, max: roll.max / count, ..roll };
            for (sum, _) in sums.iter_mut().zip(hit).filter(|(_, h)| *h) {
                *sum += one.value;
            }
            single.push((hit, Source { roll: Some(one), ..source }));
        }
    }
    let lowest = (0..3).fold(0, |best, i| if sums[i] < sums[best] { i } else { best });
    out.extend(single.into_iter().filter(|(hit, _)| hit[lowest]).map(|(_, s)| s));
    out
}

fn value_of(filter: &StatFilter) -> f64 {
    filter.range.as_ref().map_or(0.0, |r| r.value)
}

/// Keeps only the highest of the three single resistances, and none when two are equally high.
fn keep_best_element(filters: &mut Vec<StatFilter>) {
    let is_single = |f: &StatFilter| [FIRE, COLD, LIGHTNING].contains(&f.refs.as_str());
    let best = filters.iter().filter(|f| is_single(f)).map(value_of).fold(f64::MIN, f64::max);
    let is_shared = filters.iter().filter(|f| is_single(f) && value_of(f) == best).count() > 1;
    filters.retain(|f| !is_single(f) || (!is_shared && value_of(f) == best));
    filters.iter_mut().filter(|f| is_single(f)).for_each(|f| f.hidden = true);
}

fn thin_attributes(filters: &mut Vec<StatFilter>) {
    let names = ["+# total to Strength", "+# total to Dexterity", "+# total to Intelligence"];
    let is_one = |f: &StatFilter| names.contains(&f.refs.as_str());
    let mut values: Vec<f64> = filters.iter().filter(|f| is_one(f)).map(value_of).collect();
    if values.len() < 3 {
        return;
    }
    values.sort_by(|a, b| b.total_cmp(a));
    let has_all = filters.iter().any(|f| f.refs == EACH_ATTRIBUTE);
    if has_all && values[0] == values[2] {
        filters.retain(|f| !is_one(f));
        return;
    }
    filters.retain(|f| f.refs != EACH_ATTRIBUTE);
    if values[2] / values[0] < 0.3 {
        filters.iter_mut().filter(|f| is_one(f) && value_of(f) == values[2]).for_each(|f| f.hidden = true);
    }
}

fn data_of(item: &Item) -> &'static data::GameData {
    data::by_language(item.lang)
}

// ---- What sets the price ----

/// Stats that set most of the price of a rare or magic item at any tier.
fn is_valuable(refs: &str) -> bool {
    const EXACT: &[&str] = &[
        "#% increased Critical Damage Bonus", "#% to Critical Damage Bonus",
        "#% increased Critical Damage Bonus for Attack Damage", "#% increased Critical Spell Damage Bonus",
        "#% increased Critical Hit Chance", "#% to Critical Hit Chance", "#% increased Critical Hit Chance for Attacks",
        "#% increased Critical Hit Chance for Spells", "#% increased Spell Damage", "#% increased Elemental Damage",
        "#% increased Fire Damage", "#% increased Cold Damage", "#% increased Lightning Damage",
        "#% increased Chaos Damage", "#% increased Elemental Damage with Attacks", "#% increased Attack Speed",
        "#% increased Cast Speed", "# to Spirit", "#% of Armour also applies to Elemental Damage",
        "#% increased Rarity of Items found", "#% increased Cooldown Recovery Rate", "#% to Maximum Quality",
    ];
    EXACT.contains(&refs)
        || (refs.starts_with("# to Level of all ") && refs.ends_with(" Skills"))
        || (refs.starts_with("Gain #% of ") && refs.contains("Damage as Extra ") && refs.ends_with(" Damage"))
        || (refs.starts_with("Adds # to # ") && refs.to_lowercase().ends_with(" damage to attacks"))
}

/// The same for a jewel, whose modifiers all have the best tier. After `filters/jewel-stats.ts` of Kalandra.
fn is_valuable_on_jewel(refs: &str) -> bool {
    const EXACT: &[&str] = &[
        "#% increased Attack Damage", "#% increased Global Physical Damage", "#% increased Melee Damage",
        "#% increased Projectile Damage", "#% increased Hazard Damage", "#% increased Totem Damage", "#% increased Trap Damage",
        "#% increased Damage with Hits against Rare and Unique Enemies", "Companions deal #% increased Damage",
        "Empowered Attacks deal #% increased Damage", "Herald Skills deal #% increased Damage",
        "Minions deal #% increased Damage", "Triggered Spells deal #% increased Spell Damage",
        "Minions have #% increased Attack and Cast Speed", "#% increased Critical Damage Bonus with Spears",
        "Minions have #% increased Critical Damage Bonus", "Minions have #% increased Critical Hit Chance",
        "#% increased Ignite Magnitude", "Damage Penetrates #% Cold Resistance", "Damage Penetrates #% Fire Resistance",
        "Damage Penetrates #% Lightning Resistance", "# to Maximum Rage", "Gain # Rage on Melee Hit",
        "Recover #% of maximum Mana on Kill",
    ];
    const WEAPONS: &[&str] = &[
        "Bows", "Crossbows", "Daggers", "Maces", "Quarterstaves", "Spears", "Swords", "Unarmed Attacks", "Warcries",
    ];
    let of_weapon = refs.strip_prefix("#% increased Damage with ").or_else(|| refs.strip_prefix("#% increased Attack Speed with "));
    EXACT.contains(&refs)
        || of_weapon.is_some_and(|weapon| WEAPONS.contains(&weapon))
        || (refs.starts_with("#% increased Magnitude of ") && refs.contains(" you inflict"))
}

/// The same for what a corruption adds.
fn is_valuable_corruption(refs: &str) -> bool {
    let is_limit = refs.contains(" Maximum ") && ["Resistance", "Resistances", "Charges"].iter().any(|end| refs.ends_with(end));
    is_valuable(refs) || is_limit || matches!(refs, "Bow Attacks fire # additional Arrows" | "Loads an additional bolt")
}

fn is_explicit(filter: &StatFilter) -> bool {
    !filter.hidden && matches!(filter.tag, "explicit" | "fractured" | "desecrated")
}

/// Whether the modifier makes the item special at any tier, so that a search without it finds much worse items.
pub(crate) fn makes_special(filter: &StatFilter, item: &Item) -> bool {
    let is_unique = item.rarity == Some(Rarity::Unique);
    match filter.tag {
        _ if filter.hidden || filter.not => false,
        "corrupted" => is_valuable_corruption(&filter.refs),
        "variant" | "mutated" => is_unique,
        // A buyer of a magic jewel wants just its one or two modifiers, and so does one of a magic tablet
        _ if item.rarity == Some(Rarity::Magic) && item.in_category(SMALL) => is_explicit(filter),
        _ if is_unique || !is_explicit(filter) => false,
        _ => is_valuable(&filter.refs) || (item.has_category("Jewel") && is_valuable_on_jewel(&filter.refs)),
    }
}

/// Items with few modifiers, of which a total says next to nothing.
const SMALL: &[&str] = &["Jewel", "TowerAugment"];

fn has_best_tier(filter: &StatFilter) -> bool {
    !filter.hidden && !filter.not && filter.tier == Some(1)
}

/// Whether one of the modifiers that are searched for has the best tier.
pub fn has_top_modifier(filters: &[StatFilter]) -> bool {
    filters.iter().any(|f| f.enabled && f.tag != "pseudo" && has_best_tier(f))
}

/// Whether nothing that makes the item special is searched for, so that the price is one of worse items.
pub fn misses_special(filters: &[StatFilter], item: &Item) -> bool {
    let special: Vec<&StatFilter> = filters.iter().filter(|f| makes_special(f, item)).collect();
    if !special.is_empty() {
        return !special.iter().any(|f| f.enabled);
    }
    let is_enough = |f: &StatFilter| f.enabled && (f.tag == "property" || has_best_tier(f));
    filters.iter().any(has_best_tier) && !filters.iter().any(is_enough)
}

const RARITY_FOUND: &str = "#% increased Rarity of Items found";
const MINION_LEVELS: &str = "# to Level of all Minion Skills";

/// The type of the damage that a modifier adds to attacks.
fn added_to_attacks(refs: &str) -> Option<&str> {
    let (damage, rest) = refs.strip_prefix("Adds # to # ")?.split_once(' ')?;
    rest.eq_ignore_ascii_case("damage to attacks").then_some(damage)
}

/// Whether attacks have no use for the modifier, and if not, the only type of damage that has.
fn not_for_attacks(refs: &str) -> Option<Option<&str>> {
    match refs {
        "#% increased Spell Damage" | "#% increased Cast Speed" => Some(None),
        "#% increased Fire Damage" | "#% increased Cold Damage" | "#% increased Lightning Damage" | "#% increased Chaos Damage" => {
            Some(refs.split(' ').nth(2))
        }
        _ => None,
    }
}

/// Whether only the hits of the player use the modifier, not those of minions.
fn is_for_own_hits(refs: &str) -> bool {
    (refs.contains("Critical") && is_valuable(refs)) || refs == "#% increased Attack Speed" || added_to_attacks(refs).is_some() || not_for_attacks(refs).is_some()
}

/// Turns off one of two kinds of modifiers that builds do not use together: the one with the worse tier. Few items have
/// both, and they are listed far above what a buyer of either kind pays. After `filters/mismatched-stats.ts` of Kalandra.
fn leave_out_mismatched(filters: &mut [StatFilter], item: &Item) {
    let turn_off = |filters: &mut [StatFilter], is_out: &dyn Fn(&str) -> bool| {
        filters.iter_mut().filter(|f| is_explicit(f) && is_out(&f.refs)).for_each(|f| f.enabled = false);
    };
    // The best tier among the valuable modifiers of a kind, where one without a tier counts as the worst
    let best = |filters: &[StatFilter], is_kind: &dyn Fn(&str) -> bool| -> Option<u32> {
        let kind = filters.iter().filter(|f| f.enabled && makes_special(f, item) && is_kind(&f.refs));
        kind.map(|f| f.tier.unwrap_or(u32::MAX)).min()
    };
    let is_minion = |refs: &str| refs == MINION_LEVELS;
    if let (Some(minions), Some(hits)) = (best(filters, &is_minion), best(filters, &is_for_own_hits)) {
        turn_off(filters, if hits < minions { &is_minion } else { &is_for_own_hits });
    }
    let is_added = |refs: &str| added_to_attacks(refs).is_some();
    let is_other = |refs: &str| not_for_attacks(refs).is_some();
    if let (Some(added), Some(other)) = (best(filters, &is_added), best(filters, &is_other)) {
        let is_on = |f: &&StatFilter| f.enabled && is_explicit(f);
        let types: Vec<&str> = filters.iter().filter(is_on).filter_map(|f| added_to_attacks(&f.refs)).collect();
        let fits = filters.iter().filter(is_on).filter_map(|f| not_for_attacks(&f.refs).flatten()).any(|damage| types.contains(&damage));
        if !fits {
            turn_off(filters, if added < other { &is_other } else { &is_added });
        }
    }
}

/// Turns on totals that set the price of some rare items: an attribute of the best tier on a ring, Mana of the best tier
/// on armour with Energy Shield, and Energy Shield on a jewel. The first two after `filters/value-filters.ts` of Kalandra.
fn enable_best_totals(filters: &mut [StatFilter], item: &Item) {
    let has_best = |refs: &str| item.mods.iter().any(|m| m.info.tier == Some(1) && m.stats.iter().any(|s| s.stat.refs == refs));
    let mut turn_on = |total: &str| {
        filters.iter_mut().filter(|f| f.refs == total && !f.hidden).for_each(|f| f.enabled = true);
    };
    if item.in_category(&["Boots", "Gloves", "Body Armour"]) && item.energy_shield.is_some() && has_best("# to maximum Mana") {
        turn_on("+# total maximum Mana");
    }
    // Who buys a jewel for minions looks for little else
    let is_for_minions = item.mods.iter().flat_map(|m| &m.stats).any(|s| s.stat.refs.starts_with("Minions "));
    if item.has_category("Jewel") && !is_for_minions {
        turn_on("#% total increased maximum Energy Shield");
    }
    if item.has_category("Ring") {
        for attribute in ["Strength", "Dexterity", "Intelligence"] {
            // With a second modifier the total leaves too few items to compare with
            let adds = |refs: &str| refs.contains(attribute) || refs == "# to all Attributes";
            let sources = item.mods.iter().flat_map(|m| &m.stats).filter(|s| adds(&s.stat.refs)).count();
            if sources == 1 && has_best(&format!("# to {attribute}")) {
                turn_on(&format!("+# total to {attribute}"));
            }
        }
    }
}

/// From this tier on a modifier is weak.
const WEAK_TIER: u32 = 5;
/// Up to this one it is good, and so many good ones make the price of an item.
const GOOD_TIER: u32 = 3;
const ENOUGH_GOOD: usize = 2;

/// Turns off modifiers with bad tiers when the item has enough good ones, since those are what a buyer wants. Items that have
/// the weak ones too are few and dear: of five such items that were sold, four seemed worth too much, typically twice.
fn leave_out_weak(filters: &mut [StatFilter], item: &Item) {
    let best = |f: &StatFilter| match f.tag {
        "pseudo" => {
            let parts = crate::wants::parts_of_total(f.refs.trim_end(), item);
            // Three weak ones still make a high total
            parts.iter().filter_map(|m| m.info.tier).min().filter(|tier| *tier <= GOOD_TIER || parts.len() < 3)
        }
        _ if is_explicit(f) => f.tier,
        _ => None,
    };
    let tiers: Vec<Option<u32>> = filters.iter().map(|f| best(f).filter(|_| f.enabled && !f.not)).collect();
    if tiers.iter().flatten().filter(|tier| **tier <= GOOD_TIER).count() >= ENOUGH_GOOD {
        // Even a little Spirit is enough for one more skill
        let is_weak = |f: &StatFilter, tier: Option<u32>| tier.is_some_and(|tier| tier >= WEAK_TIER) && f.refs != "# to Spirit";
        filters.iter_mut().zip(tiers).filter(|(f, tier)| is_weak(f, *tier)).for_each(|(f, _)| f.enabled = false);
    }
}

fn enable_valuable(filters: &mut [StatFilter], item: &Item) {
    if item.veiled {
        return;
    }
    if item.rarity == Some(Rarity::Unique) {
        let has_high_rolls = enable_high_rolls(filters);
        for filter in filters.iter_mut().filter(|f| makes_special(f, item)) {
            filter.enabled = true;
            // Hardly two copies have the same modifiers and rolls, and that it has the modifier counts more than the roll
            if !(has_high_rolls && is_high(filter)) && differs(filter) && !is_valuable(&filter.refs) {
                accept_any_roll(filter);
            }
        }
        return;
    }
    let is_rare = item.rarity == Some(Rarity::Rare);
    for filter in filters.iter_mut() {
        let is_waystone_bonus = is_rare && filter.ids[0].starts_with("map.") && !filter.hidden;
        filter.enabled |= makes_special(filter, item) || is_waystone_bonus;
        if let Some(range) = filter.range.as_mut().filter(|_| filter.refs == "# to Spirit") {
            // Skills reserve fixed amounts of Spirit, so one point less is worth much less
            range.min = Some(range.value);
            range.default.0 = range.value;
        }
    }
    if is_rare {
        leave_out_mismatched(filters, item);
        leave_out_weak(filters, item);
        // A buyer pays for all of it, no matter whether the base or a modifier gives it
        if filters.iter().any(|f| f.enabled && is_explicit(f) && f.refs == RARITY_FOUND) {
            filters.iter_mut().filter(|f| f.tag == "implicit" && f.refs == RARITY_FOUND).for_each(|f| f.enabled = true);
        }
    }
    let says_little = |f: &StatFilter| f.tag == "skill" || (f.tag == "pseudo" && item.in_category(SMALL));
    if filters.iter().all(|f| !f.enabled || says_little(f)) {
        filters.iter_mut().filter(|f| has_best_tier(f)).for_each(|f| f.enabled = true);
    }
    if is_rare {
        enable_best_totals(filters, item);
    }
}

/// A filter for a count that the trade site keeps for each item.
fn count_filter(item: &Item, refs: &str, count: usize, enabled: bool) -> Option<StatFilter> {
    let stat = data_of(item).stat_by_ref(refs, Some("pseudo"))?;
    let count = count as f64;
    Some(StatFilter {
        ids: stat.ids("pseudo")?.clone(),
        refs: refs.to_owned(),
        text: stat.matchers[0].string.clone(),
        tag: "pseudo",
        range: Some(Range {
            value: count,
            min: Some(count),
            max: None,
            default: (count, count),
            bounds: None,
            dp: false,
            signed: count,
            lower_is_better: false,
            inverted: false,
        }),
        option: None,
        enabled,
        hidden: !enabled,
        not: false,
        tier: None,
        generation: None,
        quality: None,
        from_runes: None,
    })
}

fn empty_slots(item: &Item) -> Option<StatFilter> {
    let max = item.max_affixes_per_slot();
    let (prefixes, suffixes) = item.affixes();
    let total = prefixes + suffixes;
    if !item.is_modifiable() || max == 0 || total == 0 || total >= 2 * max || item.has_category("Map") {
        return None;
    }
    if suffixes >= max {
        count_filter(item, "# Empty Prefix Modifiers", max.saturating_sub(prefixes), false)
    } else if prefixes >= max {
        count_filter(item, "# Empty Suffix Modifiers", max.saturating_sub(suffixes), false)
    } else {
        count_filter(item, "# Empty Modifiers", 2 * max - total, false)
    }
}

/// Only a corrupted waystone has eight modifiers, and its price depends on that.
fn many_modifiers(item: &Item) -> Option<StatFilter> {
    let (prefixes, suffixes) = item.affixes();
    let total = prefixes + suffixes;
    (item.has_category("Map") && total >= 8).then(|| count_filter(item, "# Modifiers", total, true))?
}

/// The stat filters of an item. `percent` is how far below the roll a search still accepts listings.
pub fn stat_filters(item: &Item, percent: f64, select_valuable: bool) -> Vec<StatFilter> {
    let percent = if item.rarity == Some(Rarity::Normal) { 100.0 } else { percent };
    let is_unique = item.rarity == Some(Rarity::Unique);
    let mut stats = totals(item);
    for total in &mut stats {
        // Before the totals, since they count these like any other explicit modifier
        if total.kind.searched_as_explicit() && !item.is_modifiable() && total.stat.ids("explicit").is_some() {
            total.kind = ModType::Explicit;
        }
    }
    let mut out = property_filters(item, &mut stats, percent);
    mark_runes(&mut out, item, percent);
    // The trade site's totals also count the runes of a listed unique, and would hide which modifiers this copy has
    let is_varied = item.info.unique.as_ref().is_some_and(|u| u.fixed_stats.is_some());
    if !is_unique || (max_sockets(item) == 0 && !is_varied) {
        out.extend(pseudo_filters(item, &mut stats, percent));
    }
    for total in &stats {
        let explicit = total.kind.searched_as_explicit() && total.stat.ids("explicit").is_some();
        if explicit || total.stat.ids(total.kind.as_str()).is_some() {
            let total = if explicit { &Total { kind: ModType::Explicit, ..total.clone() } } else { total };
            out.push(to_filter(total, percent, item));
        }
    }
    for filter in &mut out {
        match filter.tag {
            "skill" => {
                if let Some(range) = &filter.range {
                    filter.enabled = range.value >= 19.0;
                    filter.hidden |= !filter.enabled;
                }
            }
            // Hardly any listing has the same runes, and a buyer can put in others
            "rune" => {
                filter.enabled = false;
                filter.hidden = false;
            }
            _ => {}
        }
        // An anointment costs little compared with the amulet, unless its liquids are rare or it cannot be replaced
        if filter.refs == "Allocates #" && item.is_modifiable() && item.in_category(&["Amulet", "Ring"]) {
            let oils = stats.iter().find(|t| t.kind == ModType::Enchant && t.text == filter.text).and_then(Total::oils);
            if oils.is_some_and(|oils| !oils.iter().any(|oil| COSTLY_LIQUIDS.contains(&oil.as_str()))) {
                filter.enabled = false;
                filter.hidden = true;
            }
        }
        if item.veiled || (item.has_category("Map") && !matches!(filter.tag, "property" | "desecrated")) {
            filter.enabled = false;
            filter.hidden |= !item.veiled;
        }
    }
    out.extend(empty_slots(item));
    out.extend(many_modifiers(item));
    if is_unique && out.iter().filter(|f| !f.hidden && f.tag != "rune").count() <= 3 {
        out.iter_mut().filter(|f| !f.hidden && f.tag != "rune").for_each(|f| f.enabled = true);
    }
    if select_valuable {
        enable_valuable(&mut out, item);
    }
    out.extend(not_cannon(item));
    out
}

/// Tells how much of the damage or the defences the runes make.
fn mark_runes(properties: &mut [StatFilter], item: &Item, percent: f64) {
    if !item.mods.iter().any(|m| m.info.kind == ModType::Augment) {
        return;
    }
    let mut bare = item.clone();
    bare.mods.retain(|m| m.info.kind != ModType::Augment);
    rebuild(item, &mut bare);
    let without = property_filters(&bare, &mut totals(&bare), percent);
    for filter in properties {
        let value = |f: &StatFilter| f.range.as_ref().map_or(0.0, |r| r.value);
        let own = without.iter().find(|f| f.ids == filter.ids).map_or(0.0, value);
        let added = value(filter) - own;
        // Less is only a rounded number
        filter.from_runes = Some(added).filter(|added| added.abs() > value(filter).abs() * 0.005);
    }
}

/// The trade site lists cannons as crossbows, but no one compares the two.
fn not_cannon(item: &Item) -> Option<StatFilter> {
    if !item.has_category("Crossbow") || item.rarity == Some(Rarity::Unique) || item.info.ref_name == "Trarthan Cannon" {
        return None;
    }
    let stat = data_of(item).stat_by_ref("Cannot load or fire Ammunition", Some("implicit"))?;
    Some(StatFilter {
        ids: stat.ids("implicit")?.clone(),
        refs: stat.refs.clone(),
        text: stat.matchers[0].string.clone(),
        tag: "implicit",
        range: None,
        option: None,
        enabled: true,
        hidden: true,
        not: true,
        tier: None,
        generation: None,
        quality: None,
        from_runes: None,
    })
}

const COSTLY_LIQUIDS: [&str; 3] = ["Concentrated Liquid Isolation", "Potent Liquid Ferocity", "Potent Liquid Contempt"];

/// How many runes the item can hold without corruption.
pub fn max_sockets(item: &Item) -> u32 {
    match item.info.ref_name.as_str() {
        "Atziri's Splendour" => return 6,
        "Runeseeker's Call" => return 5,
        "Greymake" | "Morior Invictus" | "The Bringer of Rain" => return 4,
        "Serle's Grit" => return 3,
        "Darkness Enthroned" | "Mahuxotl's Machination" => return 2,
        "Grasping Ring" | "Corona Amulet" | "Stalking Belt" => return 1,
        _ => {}
    }
    match item.category.as_deref().unwrap_or("") {
        "Body Armour" | "Two Hand Axe" | "Two Hand Mace" | "Two Hand Sword" | "Crossbow" | "Bow" | "Warstaff"
        | "Staff" | "Talisman" | "TrapTool" => 2,
        "Helmet" | "Gloves" | "Boots" | "Focus" => 1,
        c if SHIELD.contains(&c) || is_weapon(c) => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::TradeLists;
    use crate::parser::parse;

    /// A unique with the given rolls of 0 to 100, and which of its rolls a search takes.
    fn searched(rolls: [u32; 5]) -> [bool; 5] {
        let [damage, crit, speed, ward, guard] = rolls;
        let text = format!(
            "Item Class: Quarterstaves\nRarity: Unique\nDuality\nWarding Quarterstaff\n--------\nItem Level: 84\n--------\n\
            {{ Implicit Modifier }}\n+{}(0-100) to maximum Runic Ward\n--------\n\
            {{ Unique Modifier — Damage, Physical, Attack }}\n{}(0-100)% increased Physical Damage\n\
            {{ Unique Modifier — Damage, Attack, Critical }}\n+{}(0-100)% to Critical Damage Bonus\n\
            {{ Unique Modifier — Attack, Speed }}\n{}(0-100)% increased Attack Speed\n\
            {{ Unique Modifier }}\nGain {}(0-100) Guard for 0.5 seconds per Combo expended when using Skills\n",
            ward, damage, crit, speed, guard
        );
        let filters = stat_filters(&parse(&text, &TradeLists::default()).unwrap(), 10.0, true);
        ["increased Physical Damage", "to Critical Damage", "increased Attack Speed", "Runic Ward", "Guard for"]
            .map(|part| filters.iter().find(|f| f.refs.contains(part)).unwrap_or_else(|| panic!("no {part}")).enabled)
    }

    #[test]
    fn whole_bounds_stay_whole() {
        assert_eq!((percent_of(1.0, 1.0, 0.0, true, None), percent_of(-1.0, 1.0, 0.0, true, None)), (1.0, -1.0));
        assert_eq!((percent_of(1.0, 1.0, 0.0, false, None), percent_of(10.0, 10.0, -10.0, false, None)), (1.0, 9.0));
        assert_eq!((percent_of(57.0, 57.0, -10.0, false, None), percent_of(57.0, 57.0, 10.0, true, None)), (51.0, 63.0));
        assert_eq!(percent_of(1.15, 1.15, 0.0, false, Some(2)), 1.15);
    }

    #[test]
    fn searches_the_high_rolls_of_a_unique() {
        assert_eq!(searched([95, 92, 50, 5, 5]), [true, true, false, false, false]);
        // One high roll of many is chance, and usual rolls cost what the cheapest copies cost
        assert_eq!(searched([95, 89, 50, 5, 5]), [false; 5]);
        assert_eq!(searched([50; 5]), [false; 5]);
    }

    #[test]
    fn searches_a_unique_without_its_rolls_when_it_has_no_equals() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("../tests/fixtures/reference-items.json")).unwrap();
        let text = cases.iter().find(|c| c["name"] == "HighRollUnique").unwrap()["text"].as_str().unwrap();
        let item = parse(text, &TradeLists::default()).unwrap();
        let filters = stat_filters(&item, 10.0, true);
        let count = |filters: &[StatFilter]| filters.iter().filter(|f| f.enabled).count();
        assert!(count(&filters) > 0);
        let wider = widen_unique(&filters, 0).unwrap();
        assert_eq!(count(&wider), 0);
        assert!(widen_unique(&wider, 0).is_none() && widen_unique(&filters, 1).is_none());
    }

    /// The filters that a search takes from the modifiers of the item, with the least roll.
    fn chosen(filters: &[StatFilter]) -> Vec<(&str, Option<f64>)> {
        let min = |f: &StatFilter| f.range.as_ref().and_then(|r| r.min);
        filters.iter().filter(|f| f.enabled && f.tag != "property").map(|f| (f.refs.as_str(), min(f))).collect()
    }

    fn read(head: &str, modifiers: &str) -> Item {
        parse(&format!("{head}\n--------\nItem Level: 82\n--------\n{modifiers}\n"), &TradeLists::default()).unwrap()
    }

    #[test]
    fn searches_what_makes_a_magic_item_special() {
        let amulet = read(
            "Item Class: Amulets\nRarity: Magic\nSolar Amulet of the Sorcerer",
            "{ Suffix Modifier \"of the Sorcerer\" (Tier: 1) }\n+3 to Level of all Spell Skills",
        );
        let filters = stat_filters(&amulet, 10.0, true);
        assert_eq!(chosen(&filters), [("# to Level of all Spell Skills", Some(3.0))]);
        assert!(!misses_special(&filters, &amulet));
        assert!(misses_special(&stat_filters(&amulet, 10.0, false), &amulet), "the price of any amulet");
        // One of the best tier too, but not one of a bad tier
        let flask = |tier: u32| {
            let text = format!("{{ Prefix Modifier \"X\" (Tier: {tier}) — Mana }}\n60(55-65)% increased Mana Regeneration Rate");
            let item = read("Item Class: Rings\nRarity: Magic\nX Gold Ring", &text);
            chosen(&stat_filters(&item, 10.0, true)).len()
        };
        assert_eq!((flask(1), flask(5)), (1, 0));
    }

    #[test]
    fn searches_what_makes_a_jewel_special() {
        let damage = "{ Prefix Modifier \"X\" (Tier: 1) — Damage, Minion }\nMinions deal 14(8-15)% increased Damage\n";
        let rest = "{ Prefix Modifier \"Y\" (Tier: 1) — Energy Shield }\n20(10-20)% increased maximum Energy Shield\n\
            { Suffix Modifier \"of Z\" (Tier: 1) — Elemental, Cold, Resistance }\n+10(5-10)% to Cold Resistance";
        let head = "Item Class: Jewels\nRarity: Rare\nA B\nSapphire";
        let names = |text: &str| -> Vec<String> {
            let filters = stat_filters(&read(head, text), 10.0, true);
            chosen(&filters).into_iter().map(|(refs, _)| refs.to_owned()).collect()
        };
        assert_eq!(names(&format!("{damage}{rest}")), ["#% total Elemental Resistance", "Minions deal #% increased Damage"]);
        // Without such a modifier the ones of the best tier, since a total says little about a jewel
        let effect = "{ Prefix Modifier \"X\" (Tier: 1) }\n11(8-12)% increased Charm Effect Duration\n";
        assert!(names(&format!("{effect}{rest}")).contains(&"#% increased Charm Effect Duration".to_owned()));
    }

    const HEART: &str = "Item Class: Jewels\nRarity: Unique\nHeart of the Well\nDiamond";
    const HEART_MODIFIERS: &str = "{ Unique Modifier — Damage }\n12(5-15)% increased Attack Damage\n\
        { Unique Modifier — Attack, Speed }\n4(2-4)% increased Attack Speed\n\
        { Unique Modifier — Attribute }\n+7(5-10) to Strength";

    #[test]
    fn searches_the_modifiers_that_other_copies_of_a_unique_lack() {
        let heart = read(HEART, HEART_MODIFIERS);
        let filters = stat_filters(&heart, 10.0, true);
        let all = chosen(&filters);
        assert_eq!(all.len(), 3, "{all:?}");
        assert!(all.contains(&("# to Strength", None)), "a total would hide it: {all:?}");
        assert!(all.contains(&("#% increased Attack Damage", None)), "whether it has the modifier counts, not the roll: {all:?}");
        assert!(!misses_special(&filters, &heart));
        let name_only: Vec<StatFilter> = filters.iter().cloned().map(|f| StatFilter { enabled: false, ..f }).collect();
        assert!(misses_special(&name_only, &heart));

        // With too few sellers the best one is left, and nothing after that
        let wider = widen_unique(&filters, 1).unwrap();
        assert_eq!(chosen(&wider), [("#% increased Attack Speed", None)]);
        assert!(chosen(&widen_unique(&wider, 1).unwrap()).is_empty());
        assert!(chosen(&widen_unique(&filters, 2).unwrap()).is_empty());
        assert!(widen_unique(&name_only, 0).is_none() && widen_unique(&name_only, 1).is_none());
    }

    #[test]
    fn leaves_out_what_no_build_uses_together() {
        let names = |head: &str, modifiers: &[(&str, u32)]| -> Vec<String> {
            let text: Vec<String> = modifiers.iter().map(|(line, tier)| format!("{{ Suffix Modifier \"X\" (Tier: {tier}) }}\n{line}")).collect();
            let filters = stat_filters(&read(head, &text.join("\n")), 10.0, true);
            chosen(&filters).into_iter().map(|(refs, _)| refs.to_owned()).collect()
        };
        let ring = "Item Class: Rings\nRarity: Rare\nA B\nGold Ring";
        let (added, spells) = ("Adds 10 to 20 Cold damage to Attacks", "20% increased Cast Speed");
        assert_eq!(names(ring, &[(added, 1), (spells, 3)]), ["Adds # to # Cold damage to Attacks"]);
        assert_eq!(names(ring, &[(added, 3), (spells, 1)]), ["#% increased Cast Speed"]);
        assert_eq!(names(ring, &[(added, 1), ("30% increased Cold Damage", 3)]).len(), 2, "attacks use both");
        let amulet = "Item Class: Amulets\nRarity: Rare\nA B\nSolar Amulet";
        let (minions, crit) = ("+3 to Level of all Minion Skills", "30% increased Critical Hit Chance");
        assert_eq!(names(amulet, &[(minions, 1), (crit, 1)]), ["# to Level of all Minion Skills"]);
        assert_eq!(names(amulet, &[(minions, 2), (crit, 1)]), ["#% increased Critical Hit Chance"]);
        // An attribute counts on a ring when one modifier of the best tier gives it
        let dexterity = "+# total to Dexterity".to_owned();
        assert!(names(ring, &[(added, 1), ("+33 to Dexterity", 1)]).contains(&dexterity));
        assert!(!names(ring, &[(added, 1), ("+20 to Dexterity", 3)]).contains(&dexterity));
        assert!(!names(ring, &[(added, 1), ("+33 to Dexterity", 1), ("+10 to all Attributes", 5)]).contains(&dexterity));
    }

    #[test]
    fn leaves_out_weak_modifiers_beside_good_ones() {
        let amulet = |spirit: u32, levels: u32| {
            let item = read("Item Class: Amulets\nRarity: Rare\nA B\nCrimson Amulet", &format!(
                "{{ Prefix Modifier \"A\" (Tier: {spirit}) }}\n+47(47-50) to Spirit\n\
                {{ Suffix Modifier \"of B\" (Tier: {levels}) }}\n+2 to Level of all Melee Skills\n\
                {{ Suffix Modifier \"of C\" (Tier: 7) }}\n+14(11-15)% to Fire Resistance"
            ));
            stat_filters(&item, 10.0, true).iter().filter(|f| f.enabled).map(|f| f.refs.trim_end().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(amulet(1, 2), ["# to Spirit", "# to Level of all Melee Skills"]);
        assert_eq!(amulet(1, 4).len(), 3, "one good modifier alone does not make the price");
    }

    #[test]
    fn always_searches_maximum_quality() {
        let ring = read("Item Class: Rings\nRarity: Rare\nA B\nGold Ring", "\
            { Prefix Modifier \"A\" (Tier: 2) }\n+101(100-119) to maximum Life\n\
            { Suffix Modifier \"of B\" (Tier: 1) }\n+20% to Maximum Quality");
        assert!(stat_filters(&ring, 10.0, true).iter().any(|f| f.enabled && f.refs == "#% to Maximum Quality"));
    }

    #[test]
    fn searches_a_choice_that_a_unique_has_twice() {
        let belt = read(
            "Item Class: Belts\nRarity: Unique\nMageblood\nUtility Belt",
            "{ Unique Modifier }\nLegacy of Gold\nLegacy of Gold\nLegacy of Quicksilver\nLegacy of Quicksilver",
        );
        let filters = stat_filters(&belt, 10.0, true);
        let legacies: Vec<&StatFilter> = filters.iter().filter(|f| f.refs == "Legacy of #").collect();
        assert_eq!(legacies.len(), 2);
        assert!(legacies.iter().all(|f| f.enabled && f.range.is_none() && f.option.is_some()), "{legacies:?}");
    }

    /// Offers that were gone came closer to their price with these. An unrelated modifier stays off.
    #[test]
    fn searches_cooldowns_and_what_makes_a_sapphire_good() {
        let on = |item: &Item, refs: &str| stat_filters(item, 10.0, true).iter().any(|f| f.enabled && f.refs == refs);
        let focus = read(
            "Item Class: Foci\nRarity: Rare\nHate Ward\nRadiant Focus",
            "{ Suffix Modifier \"of Blood\" (Tier: 2) }\n18(15-19)% increased Cooldown Recovery Rate\n{ Suffix Modifier \"of Light\" (Tier: 3) }\n15% increased Light Radius",
        );
        assert!(on(&focus, "#% increased Cooldown Recovery Rate") && !on(&focus, "#% increased Light Radius"));
        let jewel = read(
            "Item Class: Jewels\nRarity: Rare\nHate Eye\nSapphire",
            "{ Prefix Modifier \"Shimmering\" (Tier: 1) }\n14(12-18)% increased maximum Energy Shield\n{ Suffix Modifier \"of Osmosis\" (Tier: 1) }\nRecover 2(1-2)% of maximum Mana on Kill\n\
             { Suffix Modifier \"of Z\" (Tier: 1) }\n11(8-12)% increased Charm Effect Duration",
        );
        assert!(on(&jewel, "#% total increased maximum Energy Shield") && on(&jewel, "Recover #% of maximum Mana on Kill"));
        assert!(!on(&jewel, "#% increased Charm Effect Duration"));
        // Auras and other skills that a modifier grants made the estimates worse
        let belt = read("Item Class: Belts\nRarity: Rare\nHate Clasp\nSinew Belt", "{ Suffix Modifier \"of Blood\" (Tier: 2) }\nGrants Skill: Purity of Lightning");
        assert!(!on(&belt, "Grants Skill: Purity of Lightning"));
    }

    #[test]
    fn searches_the_passives_of_a_unique_jewel() {
        for end in ["", "\n--------\nCorrupted"] {
            let jewel = read(
                "Item Class: Jewels\nRarity: Unique\nMegalomaniac\nDiamond",
                &format!("Allocates Off-Balancing Retort (enchant)\nAllocates Alchemical Oil (enchant)\nAllocates Perpetual Freeze (enchant){end}"),
            );
            let filters = stat_filters(&jewel, 10.0, true);
            let passives: Vec<_> = filters.iter().filter(|f| f.refs == "Allocates #").collect();
            assert!(passives.len() == 3 && passives.iter().all(|f| f.enabled && !f.hidden), "{end:?} {passives:?}");
        }
    }

    #[test]
    fn searches_a_corruption_only_when_it_is_worth_something() {
        let mask = |head: &str, line: &str| {
            let item = read("Item Class: Helmets\nRarity: Unique\nMask of the Sanguimancer\nFace Mask", &format!("{{ {head} }}\n{line}"));
            let filters = stat_filters(&item, 10.0, true);
            (chosen(&filters).len(), misses_special(&filters, &item))
        };
        assert_eq!(mask("Corruption Enhancement", "+2 to Level of all Minion Skills"), (1, false));
        assert_eq!(mask("Vaal Unique Modifier", "+2 to Level of all Minion Skills"), (1, false));
        let amulet = read(
            "Item Class: Amulets\nRarity: Rare\nA B\nSolar Amulet",
            "{ Corruption Enhancement }\n+1 to Level of all Skills\n--------\n\
            { Prefix Modifier \"Virile\" (Tier: 4) — Life }\n+60(60-69) to maximum Life\n--------\nCorrupted",
        );
        assert!(chosen(&stat_filters(&amulet, 10.0, true)).contains(&("# to Level of all Skills", Some(1.0))));
        assert!(is_valuable_corruption("#% to all Maximum Elemental Resistances") && is_valuable_corruption("# to Maximum Power Charges"));
        assert!(!is_valuable_corruption("#% increased Stun Threshold"));
    }

    #[test]
    fn a_wider_search_keeps_the_better_of_two_modifiers() {
        let one = |tier: u32, name: &str, line: &str| format!("{{ Prefix Modifier \"{name}\" (Tier: {tier}) }}\n{line}\n");
        let text = one(1, "A", "+5 to Level of all Spell Skills") + &one(4, "B", "80(75-89)% increased Spell Damage");
        let wand = read("Item Class: Wands\nRarity: Magic\nA Attuned Wand", &text);
        let filters = stat_filters(&wand, 10.0, true);
        assert_eq!(chosen(&filters).len(), 2);
        assert_eq!(chosen(&widen(&filters, 1).unwrap()), [("# to Level of all Spell Skills", Some(4.0))]);
    }

    #[test]
    fn runes_are_shown_but_not_searched_for() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("../tests/fixtures/reference-items.json")).unwrap();
        let texts: Vec<&str> = cases.iter().filter_map(|c| c["text"].as_str()).filter(|t| t.contains("(rune)")).collect();
        let filters = |part: &str| {
            let text = texts.iter().find(|t| t.contains(part)).unwrap();
            stat_filters(&crate::parser::parse(text, &TradeLists::default()).unwrap(), 10.0, true)
        };
        for text in &texts {
            let all = filters(text);
            assert!(all.iter().filter(|f| f.tag == "rune").all(|f| !f.enabled && !f.hidden), "{text}");
        }
        // The whole bonus of the unique is from its rune
        let mask = filters("Mask of the Sanguimancer");
        assert_eq!(mask.iter().find(|f| f.tag == "rune").unwrap().from_runes, Some(18.0));
        // A total with resistances of the item itself is still searched for, and one that only the rune gives is not
        let gloves = filters("Hypnotic Knuckle");
        let total = gloves.iter().find(|f| f.from_runes == Some(18.0)).unwrap();
        assert!(total.enabled && total.range.as_ref().unwrap().value == 58.0, "{total:?}");
        let boots = "Item Class: Boots\nRarity: Rare\nDoom Road\nRough Greaves\n--------\nSockets: S\n--------\nItem Level: 79\n--------\n+18% to Fire Resistance (rune)\n--------\n{ Prefix Modifier \"Runner's\" (Tier: 6) — Speed }\n10% increased Movement Speed";
        let boots = stat_filters(&crate::parser::parse(boots, &TradeLists::default()).unwrap(), 10.0, true);
        let fire: Vec<_> = boots.iter().filter(|f| f.from_runes == Some(18.0)).collect();
        assert!(!fire.is_empty() && fire.iter().all(|f| !f.enabled), "{fire:?}");
        assert!(fire.iter().any(|f| !f.hidden), "{fire:?}");
        // Damage tells which part of it is from runes, and the speed has none
        let bow = filters("38% increased Physical Damage (rune)");
        let part = |id: &str| bow.iter().find(|f| f.ids == [id]).unwrap().from_runes;
        assert!(part("item.physical_dps").is_some_and(|v| v > 50.0 && v < 200.0), "{:?}", part("item.physical_dps"));
        assert_eq!(part("item.aps"), None);
    }
}
