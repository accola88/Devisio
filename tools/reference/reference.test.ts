// Runs inside Kalandra (app/renderer/specs) and writes what its own code makes of many items, prices and levels.
// `cargo run --release -p devisio-core --example reference -- FILE` compares Devisio with it. See docs/ARCHITECTURE.md.
import { it } from "vitest";
import fs from "fs";
import path from "path";
import { gunzipSync } from "zlib";
import { parseClipboard } from "@/parser";
import { setupTests } from "@specs/vitest.setup";
import { init } from "@/assets/data";
import { initUiModFilters } from "@/web/price-check/filters/create-stat-filters";
import { suggestPrice } from "@/web/price-check/trade/suggested-price";
import { getExpPenalty } from "@/web/leveling/xp-formula";
import { listingItemText } from "@/web/stash-prices/item-text";
import * as saved from "./Parser/items";

const out = fs.createWriteStream(process.env.REFERENCE!);
const write = (line: unknown) => out.write(JSON.stringify(line) + "\n");

// Always the same numbers, so that two runs can be compared
let seed = 7;
const random = () => ((seed = (seed * 48271) % 2147483647) - 1) / 2147483646;
const below = (n: number) => Math.floor(random() * n);
const pick = <T>(list: T[]): T => list[below(list.length)];

function read(text: string) {
  const parsed = parseClipboard(text);
  if (!parsed.isOk()) return { error: String(parsed.error) };
  const p: any = parsed.value;
  let filters: any;
  try {
    const options: any = { searchStatRange: 10, defaultAllSelected: false, valuableSelected: false };
    filters = initUiModFilters(p, options).map((f: any) => ({
      ref: f.statRef, ids: f.tradeId, min: f.roll?.min, max: f.roll?.max, value: f.roll?.value, disabled: !!f.disabled, hidden: f.hidden,
    }));
  } catch (e) {
    filters = null;
  }
  return {
    item: {
      rarity: p.rarity, category: p.category, ref: p.info.refName, ilvl: p.itemLevel, quality: p.quality, gemLevel: p.gemLevel,
      stack: p.stackSize?.value, corrupted: !!p.isCorrupted, unid: !!p.isUnidentified, mirrored: !!p.isMirrored,
      ar: p.armourAR, ev: p.armourEV, es: p.armourES, block: p.armourBLOCK, pdmg: p.weaponPHYSICAL, edmg: p.weaponELEMENTAL, aps: p.weaponAS,
      crit: p.weaponCRIT, spirit: p.weaponSPIRIT, mapTier: p.mapTier,
      mods: p.newMods.filter((m: any) => m.info.type !== "added-rune").map((m: any) => ({
        type: m.info.type, gen: m.info.generation, name: m.info.name, tier: m.info.tier,
        stats: m.stats.map((s: any) => ({ ref: s.stat.ref, value: s.roll?.value, min: s.roll?.min, max: s.roll?.max })),
      })),
      unknown: p.unknownModifiers.map((u: any) => u.text),
    },
    // Kalandra fills empty sockets with saved runes, which changes its totals
    filters: p.newMods.some((m: any) => m.info.type === "added-rune") ? null : filters,
  };
}

const lines = (file: string) => fs.readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l));

/** The words of each language, as the data of Devisio has them. */
const WORDS: any = {};
const LANGUAGES = (process.env.LANGUAGES ?? "en,de").split(",");
const PLAIN = (lang: string) => path.join(process.env.DEVISIO!, "data", lang, "strings.json");
const packed = (lang: string) => JSON.parse(gunzipSync(fs.readFileSync(path.join(process.env.DEVISIO!, "data/more", lang + ".json.gz"))).toString());
for (const lang of LANGUAGES) WORDS[lang] = fs.existsSync(PLAIN(lang)) ? JSON.parse(fs.readFileSync(PLAIN(lang), "utf8")) : packed(lang).strings;

const BASES = ["Prismatic Ring", "Sacrificial Regalia", "Obliterator Bow", "Ruby", "Waystone (Tier 15)", "Rattling Sceptre", "Tower Shield", "Mortar Cannon", "Time-Lost Diamond"];

function itemText(lang: string, base: any, sections: string[][], rarity = "RARITY_RARE", ilvl = 82) {
  const w = WORDS[lang];
  const head = [w.ITEM_CLASS + "X", w.RARITY + w[rarity], ...(rarity === "RARITY_RARE" ? ["Doom Knot"] : []), base.name];
  return [head, ...sections.slice(0, 1), [w.ITEM_LEVEL + ilvl], ...sections.slice(1)].filter((s) => s.length).map((s) => s.join("\n")).join("\n--------\n") + "\n";
}

/** Puts numbers with their ranges in place of the signs. */
function rolled(text: string, value?: number) {
  return text.replace(/([+-]?)#/g, (_, sign) => {
    if (value !== undefined) return sign + value;
    const min = 1 + below(40), max = min + below(30), roll = min + below(max - min + 1);
    return min === max ? sign + roll : `${sign}${roll}(${min}-${max})`;
  });
}

function modLines(lang: string, kind: string, text: string): string[] | null {
  const w = WORDS[lang];
  const side = pick(["PREFIX_MODIFIER", "SUFFIX_MODIFIER"]);
  const named = (label: string) => [`{ ${label} "Doom" (${w.TIER}: ${1 + below(9)}) }`, ...text.split("\n")];
  switch (kind) {
    case "explicit": return named(w[side]);
    case "implicit": return [`{ ${w.IMPLICIT_MODIFIER} }`, ...text.split("\n")];
    case "fractured": return [`{ ${w.FRACTURED_MODIFIER} ${w[side]} "Doom" }`, ...text.split("\n")];
    case "desecrated": return [`{ ${w.DESECRATED_MODIFIER} ${w[side]} "Doom" }`, ...text.split("\n")];
    case "enchant": return text.split("\n").map((l) => l + " (enchant)");
    case "rune": return text.split("\n").map((l) => l + " (rune)");
    default: return null;
  }
}

it("writes the reference", { timeout: 3_600_000 }, async () => {
  setupTests();
  const data = path.join(process.env.DEVISIO!, "data");
  for (const lang of LANGUAGES) {
    await init(lang as any);
    // The packed languages are the same as here
    const folder = fs.existsSync(path.join(data, lang, "items.ndjson")) ? path.join(data, lang) : path.join("public/data", lang);
    const items = lines(path.join(folder, "items.ndjson"));
    const stats = lines(path.join(folder, "stats.ndjson"));
    const bases = BASES.map((ref) => items.find((i) => i.refName === ref && i.namespace === "ITEM")).filter(Boolean);
    const all: { stat: any; matcher: any }[] = [];
    for (const record of stats) for (const stat of record.stats ?? [record]) for (const matcher of stat.matchers) all.push({ stat, matcher });
    // Every text of every modifier
    for (const { stat, matcher } of all) {
      const kinds = Object.keys(stat.trade?.ids ?? {});
      for (const base of [bases[0], pick(bases.slice(1))]) {
        const kind = pick(kinds.length ? kinds : ["explicit"]);
        const mod = modLines(lang, kind, rolled(matcher.advanced ?? matcher.string));
        if (!mod) continue;
        // A second one, since an item without any header is no complete text
        const plain = modLines(lang, "implicit", "+7 to Nothing")!;
        const text = itemText(lang, base, kind === "enchant" || kind === "rune" ? [[], mod, plain] : [[], mod]);
        write({ k: "mod", lang, text, ...read(text) });
      }
    }
    // Every base type
    for (const base of items) {
      if (base.namespace === "ITEM") {
        const rarity = base.craftable ? "RARITY_NORMAL" : "RARITY_CURRENCY";
        const w = WORDS[lang];
        const text = [w.ITEM_CLASS + "X", w.RARITY + w[rarity], base.name].join("\n") + `\n--------\n${w.ITEM_LEVEL}70\n`;
        write({ k: "base", lang, text, ...read(text) });
      } else if (base.namespace === "UNIQUE" && base.unique) {
        const own = items.find((i) => i.namespace === "ITEM" && i.refName === base.unique.base);
        const w = WORDS[lang];
        const text = [w.ITEM_CLASS + "X", w.RARITY + w.RARITY_UNIQUE, base.name, own?.name ?? base.unique.base].join("\n") + `\n--------\n${w.ITEM_LEVEL}70\n--------\n${w.CORRUPTED}\n--------\n{ ${w.IMPLICIT_MODIFIER} }\n+7 to Nothing\n`;
        write({ k: "unique", lang, text, ...read(text) });
      }
    }
    // Whole items with their numbers
    const w = WORDS[lang];
    const pool = all.filter(({ stat }) => stat.trade?.ids?.explicit && /resistance|maximum life|damage|armour|evasion|energy shield|spirit|critical|attack speed|strength|dexterity|intelligence|attributes|mana|rarity|level of all/i.test(stat.ref) && !/minion|per |while|if |when|recently/i.test(stat.ref));
    const range = () => { const low = 5 + below(300); return `${low}-${low + below(200)}`; };
    for (let n = 0; n < 6000; n++) {
      const base = pick(bases.filter((b) => b.refName !== "Waystone (Tier 15)"));
      const props: string[] = [];
      const maybe = (line: string, share = 0.7) => { if (random() < share) props.push(line); };
      const category = base.craftable?.category;
      if (["Bow", "Crossbow"].includes(category)) {
        maybe(`${w.QUALITY}+${1 + below(30)}% (augmented)`, 0.5);
        maybe(w.PHYSICAL_DAMAGE + range());
        maybe(pick([w.FIRE_DAMAGE, w.COLD_DAMAGE, w.LIGHTNING_DAMAGE]) + range() + " (augmented)", 0.5);
        props.push(`${w.CRIT_CHANCE}${(3 + random() * 9).toFixed(2)}%`, w.ATTACK_SPEED + (0.8 + random()).toFixed(2));
      } else if (["Body Armour", "Shield"].includes(category)) {
        maybe(`${w.QUALITY}+${1 + below(30)}% (augmented)`, 0.5);
        if (category === "Shield") props.push(w.BLOCK_CHANCE + (20 + below(15)) + "%");
        props.push(w.ARMOUR + (100 + below(3000)));
        maybe(w.EVASION + (100 + below(3000)), 0.4);
        maybe(w.ENERGY_SHIELD + (100 + below(900)), 0.4);
      } else if (category === "Sceptre") {
        props.push(w.BASE_SPIRIT + (100 + below(100)));
      }
      const mods = Array.from({ length: 1 + below(6) }, () => pick(pool)).flatMap(({ stat, matcher }) => modLines(lang, stat.trade.ids.fractured && random() < 0.1 ? "fractured" : "explicit", rolled(matcher.advanced ?? matcher.string))!);
      const text = itemText(lang, base, [props, ...(random() < 0.3 ? [[w.SOCKETS + "S S"]] : []), mods, ...(random() < 0.2 ? [[w.CORRUPTED]] : [])], "RARITY_RARE", 60 + below(25));
      write({ k: "item", lang, text, ...read(text) });
    }
  }
  await init("en");
  for (const [name, own] of Object.entries(saved) as any) if (own?.rawText) write({ k: "saved", lang: "en", name, text: own.rawText, ...read(own.rawText) });
  for (const listing of JSON.parse(fs.readFileSync(path.join(process.env.DEVISIO!, "crates/core/tests/fixtures/listings.json"), "utf8"))) {
    const text = listingItemText(listing.item);
    write({ k: "listing", item: listing.item, text: text.isOk() ? text.value : null });
  }
  const now = 1_800_000_000_000;
  for (let n = 0; n < 20000; n++) {
    const middle = Math.exp(random() * 8 - 2), wide = random() * 2;
    const listings = Array.from({ length: 1 + below(22) }, () => ({
      priceDivines: Number((middle * Math.exp((random() - 0.4) * wide)).toFixed(3)), accountName: "s" + below(40), isMine: false,
      isInstantBuyout: random() < 0.6, listedAt: now - Math.round(Math.exp(random() * 14)) * 1000,
    }));
    const matched = pick([listings.length, 60, 5000]);
    write({ k: "price", matched, listings: listings.map((l) => [l.accountName, l.priceDivines, (now - l.listedAt) / 1000, l.isInstantBuyout]), want: suggestPrice(listings, matched, now) });
  }
  for (let level = 1; level <= 100; level++) for (let area = 1; area <= 90; area++) write({ k: "xp", level, area, want: getExpPenalty(level, area) });
  await new Promise((done) => out.end(done));
});
