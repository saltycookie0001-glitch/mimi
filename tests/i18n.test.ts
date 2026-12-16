import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { en } from "../src/i18n/en";
import { ru } from "../src/i18n/ru";
import { RU_ERRORS } from "../src/i18n/errors";
import { setPref, t, te, tp, getPref, type PluralKey } from "../src/i18n";

const E = en as Record<string, string>, R = ru as Record<string, string>;
const CAT = /\.(zero|one|two|few|many|other)$/;
const base = (k: string) => k.replace(CAT, "");
const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(",");

test("every English key exists in Russian and the other way round", () => {
  const eb = new Set(Object.keys(E).map(base)), rb = new Set(Object.keys(R).map(base));
  expect([...eb].filter((k) => !rb.has(k))).toEqual([]);
  expect([...rb].filter((k) => !eb.has(k))).toEqual([]);
  for (const k of Object.keys(E).filter((k) => !CAT.test(k))) expect(k in R).toBe(true); // plain keys: exact
  for (const k of Object.keys(R).filter((k) => !CAT.test(k))) expect(k in E).toBe(true);
});

test("plural words: English has .other, Russian has one+few+many+other", () => {
  const plural = new Set(Object.keys(E).filter((k) => CAT.test(k)).map(base));
  for (const b of plural) {
    expect(`${b}.other` in E).toBe(true); // English "one" may be missing: the other form then serves every number
    for (const c of ["one", "few", "many", "other"]) expect(`${b}.${c}` in R).toBe(true);
  }
  for (const b of new Set(Object.keys(R).filter((k) => CAT.test(k)).map(base))) expect(plural.has(b)).toBe(true);
});

test("both languages use the same {placeholders}", () => {
  for (const [k, v] of Object.entries(R)) {
    const e = E[k] ?? E[base(k) + ".other"] ?? E[base(k) + ".one"];
    // "one" forms may drop {n} in a language ("one song"), so compare with the full form only for the rest.
    if (/\.one$/.test(k)) continue;
    expect([k, vars(v)]).toEqual([k, vars(e)]);
  }
});

test("no empty words; Russian is not left in English", () => {
  for (const [k, v] of Object.entries({ ...E, ...R })) expect([k, v.trim().length > 0]).toEqual([k, true]);
  const same = Object.keys(R).filter((k) => R[k] === E[k] && /[A-Za-z]{4}/.test(R[k]));
  // Brand and format names may stay the same.
  expect(same.filter((k) => !/^(home\.spotify|ssu\.redirect_uri|shelf\.chip_|conv\.)/.test(k))).toEqual([]);
});

test("every word index.html asks for exists", () => {
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const keys = [...html.matchAll(/data-i18n(?:-ph|-aria)?="([\w.]+)"/g)].map((m) => m[1]);
  expect(keys.length).toBeGreaterThan(100);
  expect(keys.filter((k) => !(k in E))).toEqual([]);
});

test("t, tp, te", () => {
  expect(t("common.back")).toBe("Back");
  expect(t("home.what_shall_we_do")).toBe("What shall we do?");
  setPref("ru");
  try {
    expect(t("common.back")).toBe("Назад");
    expect(tp("sp.songs" as PluralKey, 1)).toBe("1 песня");
    expect(tp("sp.songs" as PluralKey, 3)).toBe("3 песни");
    expect(tp("sp.songs" as PluralKey, 5)).toBe("5 песен");
    expect(tp("sp.songs" as PluralKey, 11)).toBe("11 песен");
    expect(tp("sp.songs" as PluralKey, 21)).toBe("21 песня");
    expect(te("Spotify is not connected.")).toBe("Spotify не подключён.");
    expect(te("no route .abc -> .xyz")).toContain(".abc");
    expect(te("some new error")).toBe("some new error");
  } finally { setPref("en"); }
  expect(tp("sp.songs" as PluralKey, 2)).toBe("2 songs");
  expect(te("Spotify is not connected.")).toBe("Spotify is not connected.");
  expect(getPref()).toBe("en");
  setPref("auto");
});

test("Rust errors in Russian have Cyrillic text", () => {
  for (const [k, v] of Object.entries(RU_ERRORS)) expect([k, /[А-Яа-я]/.test(v)]).toEqual([k, true]);
});
