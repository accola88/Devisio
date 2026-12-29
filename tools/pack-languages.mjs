#!/usr/bin/env node
// Rebuilds the texts of the game in every language from a checkout of Kalandra, whose data comes from the game's own files:
//   node tools/pack-languages.mjs <Kalandra>/app/renderer/public/data
// English and German stay readable in data/en and data/de. The other languages differ from English only in their names,
// modifier texts and fixed strings, so data/more has one compressed file for each with only those.
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL, fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const MORE = ["ru", "pt", "ko", "ja", "fr", "es", "cmn-Hant"];
// The line of a weapon with chaos damage, which Kalandra lacks. English and German come from the game, the others follow
// the wording of its modifiers.
const CHAOS_DAMAGE = {
  en: "Chaos Damage: ", de: "Chaosschaden: ", ru: "Урон хаосом: ", pt: "Dano de Caos: ", ko: "카오스 피해: ", ja: "混沌ダメージ: ",
  fr: "Dégâts de chaos: ", es: "Daño de caos: ", "cmn-Hant": "混沌傷害: ",
};
const source = process.argv[2];
if (!source) {
  console.error("Usage: node tools/pack-languages.mjs <Kalandra>/app/renderer/public/data");
  process.exit(2);
}
const target = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "data");

async function strings(lang) {
  const { default: all } = await import(pathToFileURL(path.resolve(source, lang, "client_strings.js")));
  const plain = Object.entries(all).map(([key, value]) => [key, value instanceof RegExp ? { re: value.source } : value]);
  const place = plain.findIndex(([key]) => key === "COLD_DAMAGE") + 1;
  plain.splice(place, 0, ["CHAOS_DAMAGE", CHAOS_DAMAGE[lang]]);
  return Object.fromEntries(plain);
}
const read = (lang, file) => fs.readFileSync(path.join(source, lang, file), "utf8");
const items = (lang) => read(lang, "items.ndjson").split("\n").filter(Boolean).map((line) => JSON.parse(line));

for (const lang of ["en", "de"]) {
  for (const file of ["items.ndjson", "stats.ndjson"]) fs.copyFileSync(path.join(source, lang, file), path.join(target, lang, file));
  fs.writeFileSync(path.join(target, lang, "strings.json"), JSON.stringify(await strings(lang), null, 1) + "\n");
}
const drops = JSON.parse(fs.readFileSync(path.join(source, "item-drop.json"), "utf8"));
fs.writeFileSync(path.join(target, "related.json"), JSON.stringify(drops.map(({ query, items }) => [query, items]), null, 0) + "\n");
const english = items("en");
for (const lang of MORE) {
  const own = items(lang);
  const fits = own.length === english.length && own.every((item, i) => item.refName === english[i].refName && item.namespace === english[i].namespace);
  if (!fits) throw new Error(`the items of ${lang} are not in the order of the English ones`);
  const pack = { strings: await strings(lang), names: own.map((item) => item.name), stats: read(lang, "stats.ndjson") };
  const data = gzipSync(JSON.stringify(pack), { level: 9 });
  fs.writeFileSync(path.join(target, "more", `${lang}.json.gz`), data);
  console.log(`${lang}: ${Math.round(data.length / 1024)} KB`);
}
