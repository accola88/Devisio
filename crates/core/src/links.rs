//! Pages on the web that tell more about an item. Devisio opens them in the browser when the user asks for one.

use crate::item::{Item, Rarity};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub site: &'static str,
    pub url: String,
}

/// The language of PoE2DB for one of the game.
fn poe2db_language(lang: &str) -> &'static str {
    match lang {
        "ru" => "ru",
        "cmn-Hant" => "tw",
        "ko" => "kr",
        "ja" => "jp",
        "de" => "de",
        "es" => "sp",
        "pt" => "pt",
        "fr" => "fr",
        _ => "us",
    }
}

/// The page of PoE2DB with all modifiers that items of this category can have.
fn modifiers_page(category: &str) -> Option<&'static str> {
    Some(match category {
        "Claw" => "Claws",
        "Dagger" => "Daggers",
        "Wand" => "Wands",
        "One Hand Sword" => "One_Hand_Swords",
        "One Hand Axe" => "One_Hand_Axes",
        "One Hand Mace" => "One_Hand_Maces",
        "Sceptre" => "Sceptres",
        "Spear" => "Spears",
        "Flail" => "Flails",
        "Bow" => "Bows",
        "Staff" => "Staves",
        "Two Hand Sword" => "Two_Hand_Swords",
        "Two Hand Axe" => "Two_Hand_Axes",
        "Two Hand Mace" => "Two_Hand_Maces",
        "Warstaff" => "Quarterstaves",
        "Crossbow" => "Crossbows",
        "Talisman" => "Talismans",
        "TrapTool" => "Traps",
        "Amulet" => "Amulets",
        "Ring" => "Rings",
        "Belt" => "Belts",
        "Body Armour" => "Body_Armours",
        "Helmet" => "Helmets",
        "Gloves" => "Gloves",
        "Boots" => "Boots",
        "Quiver" => "Quivers",
        "Shield" => "Tower_Shields",
        "Targe" => "Targes",
        "CrestShield" => "Crest_Shields",
        "Focus" => "Foci",
        "Buckler" => "Bucklers",
        "Charm" => "Charms",
        _ => return None,
    })
}

fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn page_of(name: &str) -> String {
    encoded(&name.replace(' ', "_").replace('\'', ""))
}

/// The page about a passive, by its English name.
pub fn passive_page(name: &str, lang: &str) -> String {
    format!("https://poe2db.tw/{}/{}", poe2db_language(lang), page_of(name))
}

fn poe2db(item: &Item) -> String {
    let name = &item.info.ref_name;
    let own = || page_of(name);
    let page = match item.category.as_deref() {
        _ if item.rarity == Some(Rarity::Unique) => own(),
        Some("Flask") if name.ends_with(" Life Flask") => "Life_Flasks#ModifiersCalc".into(),
        Some("Flask") if name.ends_with(" Mana Flask") => "Mana_Flasks#ModifiersCalc".into(),
        // Those have their modifiers on the page of the base
        Some("Jewel" | "TowerAugment" | "Relic") => own() + "#ModifiersCalc",
        Some(category) => modifiers_page(category).map_or_else(own, |page| {
            let mut page = page.to_owned();
            if ["Body Armour", "Helmet", "Gloves", "Boots"].contains(&category) {
                let parts = [(item.armour, "_str"), (item.evasion, "_dex"), (item.energy_shield, "_int")];
                page.extend(parts.iter().filter(|(value, _)| value.is_some_and(|v| v > 0.0)).map(|(_, part)| *part));
            }
            page + "#ModifiersCalc"
        }),
        None => own(),
    };
    format!("https://poe2db.tw/{}/{page}", poe2db_language(item.lang))
}

/// The pages about an item. Craft of Exile gets its text, and only knows English ones.
pub fn links(item: &Item) -> Vec<Link> {
    let mut all = vec![
        Link { site: "PoE2DB", url: poe2db(item) },
        Link { site: "Wiki", url: format!("https://www.poe2wiki.net/wiki/{}", encoded(&item.info.ref_name.replace(' ', "_"))) },
    ];
    let is_gear = item.category.as_deref().is_some_and(|c| c == "Jewel" || modifiers_page(c).is_some());
    if is_gear && item.lang == "en" && item.is_modifiable() && item.rarity != Some(Rarity::Unique) && !item.raw_text.is_empty() {
        all.push(Link { site: "Craft of Exile", url: format!("https://craftofexile.com/?game=poe2&eimport={}", encoded(&item.raw_text)) });
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::TradeLists;
    use crate::parser::parse;

    fn sites(text: &str) -> Vec<String> {
        links(&parse(text, &TradeLists::default()).unwrap()).into_iter().map(|l| l.url).collect()
    }

    #[test]
    fn finds_the_pages() {
        let bow = sites("Item Class: Bows\nRarity: Rare\nOblivion Branch\nObliterator Bow\n--------\nItem Level: 80\n--------\n{ Suffix Modifier \"of the Lynx\" (Tier: 3) — Attribute }\n+30(28-30) to Dexterity");
        assert_eq!(bow[0], "https://poe2db.tw/us/Bows#ModifiersCalc");
        assert_eq!(bow[1], "https://www.poe2wiki.net/wiki/Obliterator_Bow");
        assert!(bow[2].starts_with("https://craftofexile.com/?game=poe2&eimport=Item%20Class%3A%20Bows%0ARarity"), "{}", bow[2]);

        let orb = sites("Item Class: Stackable Currency\nRarity: Currency\nDivine Orb\n--------\nStack Size: 4/10\n--------\nRandomises the numeric values of modifiers on an item");
        assert_eq!(orb, ["https://poe2db.tw/us/Divine_Orb", "https://www.poe2wiki.net/wiki/Divine_Orb"]);
    }

    #[test]
    fn an_address_has_only_safe_signs() {
        assert_eq!(encoded("Atziri's Größe & 5%"), "Atziri%27s%20Gr%C3%B6%C3%9Fe%20%26%205%25");
    }
}
