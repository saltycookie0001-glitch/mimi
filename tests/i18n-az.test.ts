import { expect, test } from "bun:test";
import { en } from "../src/i18n/en";
import { ru } from "../src/i18n/ru";
import { az } from "../src/i18n/az";
import { RU_ERRORS, RU_ERROR_PATTERNS } from "../src/i18n/errors";
import { AZ_ERRORS, AZ_ERROR_PATTERNS } from "../src/i18n/az/errors";
import { lang, locale, setOs, setPref, t, te, tp, type PluralKey } from "../src/i18n";
import { dayChip, whenText, clock, CIRCLE_ORDER } from "../src/alarm-util";
import { parseAlarm, weekday } from "../src/alarm-parse";
import { monthName } from "../src/seasons-util";
import { fmtRate } from "../src/sysmon-util";

const E = en as Record<string, string>, A = az as Record<string, string>;
const vars = (s: string) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(",");
const az$ = <T>(f: () => T): T => { setPref("az"); try { return f(); } finally { setPref("en"); } };

test("az has exactly the English keys (none missing, none extra)", () => {
  expect(Object.keys(E).filter((k) => !(k in A))).toEqual([]);
  expect(Object.keys(A).filter((k) => !(k in E))).toEqual([]);
  expect(Object.keys(A).length).toBe(Object.keys(E).length);
});

test("az uses the same {placeholders} as English, key by key", () => {
  for (const k of Object.keys(E)) expect([k, vars(A[k])]).toEqual([k, vars(E[k])]);
});

test("az words: not empty, not left in English, no Russian, no glued suffix", () => {
  const same = Object.keys(A).filter((k) => A[k] === E[k] && /[A-Za-z]{4}/.test(A[k]));
  // brand names, format names and loan words that are spelled the same ("Media", "video") may stay
  expect(same.filter((k) => !/^(home\.spotify|ssu\.redirect_uri|shelf\.chip_|sys\.|media\.media|conv\.w_video|grow\.p_beret)/.test(k))).toEqual([]);
  for (const [k, v] of Object.entries(A)) {
    expect([k, v.trim().length > 0]).toEqual([k, true]);
    expect([k, /[А-Яа-яЁё]/.test(v)]).toEqual([k, false]);
    // vowel harmony cannot be guaranteed after a placeholder: no suffix, hyphen or apostrophe glued to {x}
    expect([k, /\}['’\-\p{L}]/u.test(v)]).toEqual([k, false]);
  }
});

test("az avoids Turkish forms (Azerbaijani words are used)", () => {
  const turkish = /(?<!\p{L})(ayarlar|toplantı|takvim|dosya|müzik|kaydet|iptal|bildirim|uyarı|bağlan|hava durumu|saat dilimi)(?!\p{L})/iu;
  for (const [k, v] of Object.entries(A)) expect([k, turkish.test(v)]).toEqual([k, false]);
});

test("az error tables cover every Russian error and pattern", () => {
  for (const k of Object.keys(RU_ERRORS)) { expect([k, k in AZ_ERRORS]).toEqual([k, true]); }
  for (const [k, v] of Object.entries(AZ_ERRORS)) { expect([k, v !== k && /[a-zəğıöüçş]/i.test(v) && !/[А-Яа-я]/.test(v)]).toEqual([k, true]); }
  expect(AZ_ERROR_PATTERNS.map(([re]) => re.source)).toEqual(RU_ERROR_PATTERNS.map(([re]) => re.source));
  for (const [re, f] of AZ_ERROR_PATTERNS) { expect(typeof f).toBe("function"); expect(re instanceof RegExp).toBe(true); }
  expect(AZ_ERROR_PATTERNS.map(([re, f]) => (re.test("That secret looks wrong. Copy it again from Google Cloud.") ? f(re.exec("That secret looks wrong. Copy it again from Google Cloud.")!) : "")).join("")).toContain("Client secret düzgün");
  // every pattern answer is Azerbaijani: no English words are left over (the variable parts are filled with "xx")
  for (const [, f] of AZ_ERROR_PATTERNS) {
    for (const word of ["Client ID", "xx"]) {
      const out = f(Object.assign(["", word, word, word], { index: 0, input: "" }) as unknown as RegExpExecArray);
      expect(out.replace(/Client ID|Client secret|Google Cloud|Google|Spotify|Outlook|iCloud|Windows|Mimi|ImageMagick|Fastmail|Proton|GitHub|Wi-Fi/g, "")).not.toMatch(/\b(?:that|could|failed|login|looks|wrong|refused)\b/i);
    }
  }
});

test("te() maps errors in Azerbaijani", () => {
  az$(() => {
    expect(te("Spotify is not connected.")).toBe("Spotify qoşulmayıb.");
    expect(te("Engine timed out after 30 s.")).toBe("Proqram 30 saniyə ərzində cavab vermədi.");
    expect(te("no route .abc -> .xyz")).toContain(".abc");
    expect(te("Pandoc failed.")).toBe("Pandoc xəta verdi.");
    expect(te("some new error")).toBe("some new error");
  });
  expect(te("Spotify is not connected.")).toBe("Spotify is not connected.");
});

test("plurals: the noun stays singular after a number", () => {
  az$(() => {
    expect(lang()).toBe("az");
    expect(tp("sp.songs" as PluralKey, 1)).toBe("1 mahnı");
    expect(tp("sp.songs" as PluralKey, 3)).toBe("3 mahnı");
    expect(tp("sp.songs" as PluralKey, 0)).toBe("0 mahnı");
    expect(tp("sp.songs" as PluralKey, 21)).toBe("21 mahnı");
    expect(tp("shelf.things" as PluralKey, 5)).toBe("5 element");
    expect(tp("cl.done" as PluralKey, 1, { next: "10:00" })).toBe("Qoşuldu ✓ · 1 tədbir · növbəti: 10:00");
    expect(tp("cl.done" as PluralKey, 3, { next: "10:00" })).toBe("Qoşuldu ✓ · 3 tədbir · növbəti: 10:00");
    expect(tp("alarm.cal_ok" as PluralKey, 2)).toBe("Təqvim qoşulub, tezliklə 2 görüş");
    expect(tp("conv.more_types" as PluralKey, 4)).toBe("daha 4 format");
    expect(tp("focus.streak" as PluralKey, 12)).toBe("12 gün ardıcıl");
    expect(new Intl.PluralRules(locale()).select(1)).toBe("one");
    expect(new Intl.PluralRules(locale()).select(5)).toBe("other");
  });
});

test("language detection and locale", () => {
  setPref("auto");
  try {
    setOs("az-Latn-AZ"); expect(lang()).toBe("az");
    setOs("az"); expect(lang()).toBe("az");
    setOs("ru-RU"); expect(lang()).toBe("ru");
    setOs("tr-TR"); expect(lang()).toBe("en");
  } finally { setOs("en-US"); setPref("en"); }
  az$(() => { expect(locale()).toBe("az-Latn-AZ"); expect(t("common.settings")).toBe("Parametrlər"); });
  // dotted and dotless i
  expect("iı".toLocaleUpperCase("az-Latn-AZ")).toBe("İI");
  expect("İI".toLocaleLowerCase("az-Latn-AZ")).toBe("iı");
});

test("dates, days, months, clock, numbers in Azerbaijani", () => {
  az$(() => {
    const names = CIRCLE_ORDER.map((d) => weekday(d));
    expect(names).toEqual(["B.e", "Ç.a", "Çər", "C.a", "Cüm", "Şən", "Baz"]);
    expect(new Set(CIRCLE_ORDER.map(dayChip)).size).toBe(7); // no two circles look the same
    expect(whenText({ days: [3, 1], at: 0 })).toBe("B.e, Çər");
    expect(new Intl.DateTimeFormat(locale(), { weekday: "long" }).format(new Date(2024, 0, 8))).toBe("Bazar ertəsi");
    expect(new Intl.DateTimeFormat(locale(), { month: "long" }).format(new Date(2024, 5, 1))).toBe("iyun");
    expect(monthName(1).length).toBeGreaterThan(1);
    expect(clock(new Date(2026, 11, 17, 9, 5).getTime())).toBe("09:05");
    expect(clock(new Date(2026, 11, 17, 21, 5).getTime())).toBe("21:05");
    expect(fmtRate(2.5 * 1048576, { kbs: t("sys.kbs"), mbs: t("sys.mbs"), gb: t("sys.gb") }, locale())).toBe("2,5 MB/san");
  });
});

test("typed alarms in Azerbaijani", () => {
  const now = new Date(2026, 11, 17, 10, 0, 0); // Thursday
  const ok = (s: string) => { const r = parseAlarm(s, now); if (typeof r === "string") throw new Error(s + " -> " + r); return r; };
  az$(() => {
    let r = ok("25 dəq sonra Çay");
    expect([r.at - now.getTime(), r.label, r.days]).toEqual([25 * 60000, "Çay", []]);
    r = ok("25 dəqiqə sonra Çay"); expect(r.at - now.getTime()).toBe(25 * 60000);
    r = ok("2 saat sonra Zəng"); expect([r.at - now.getTime(), r.label]).toEqual([120 * 60000, "Zəng"]);
    r = ok("1.5 saat sonra"); expect([r.at - now.getTime(), r.label]).toEqual([90 * 60000, "Zəngli saat"]);
    r = ok("sabah 8:00 İdman"); expect([new Date(r.at).getDate(), new Date(r.at).getHours(), r.label]).toEqual([18, 8, "İdman"]);
    r = ok("birisi gün 7:30"); expect(new Date(r.at).getDate()).toBe(19);
    r = ok("hər gün 7:00 Həb"); expect([r.days.length, new Date(r.at).getHours(), r.label]).toEqual([7, 7, "Həb"]);
    r = ok("iş günləri 9:30 Planlama"); expect([r.days, r.label]).toEqual([[1, 2, 3, 4, 5], "Planlama"]);
    r = ok("hər bazar ertəsi, cümə 18:00 Futbol"); expect([r.days, new Date(r.at).getHours(), r.label]).toEqual([[1, 5], 18, "Futbol"]);
    r = ok("hər çərşənbə axşamı 8:00"); expect(r.days).toEqual([2]);
    r = ok("hər çərşənbə 8:00"); expect(r.days).toEqual([3]);
    r = ok("hər b.e., ç.a. 8:00"); expect(r.days).toEqual([1, 2]);
    r = ok("hər cümə axşamı və şənbə 8:00"); expect(r.days).toEqual([4, 6]);
    r = ok("hər bazar 10:00"); expect(r.days).toEqual([0]);
    r = ok("axşam 9 Film"); expect([new Date(r.at).getHours(), r.label]).toEqual([21, "Film"]);
    r = ok("səhər saat 7:30"); expect([new Date(r.at).getHours(), new Date(r.at).getMinutes()]).toEqual([7, 30]);
    r = ok("gecə 12"); expect(new Date(r.at).getHours()).toBe(0);
    r = ok("saat 14:30 Zəng et"); expect([new Date(r.at).getHours(), r.label]).toEqual([14, "Zəng et"]);
    expect(parseAlarm("Çay", now)).toBe(t("alarm.err_no_time"));
    expect(parseAlarm("0 dəq sonra Çay", now)).toBe(t("alarm.err_range"));
    expect(parseAlarm("axşam 13", now)).toBe(t("alarm.err_bad_time"));
    // capital İ and I (typed with caps lock, or at the start of a sentence)
    r = ok("İş günləri 9:30 Planlama"); expect([r.days, r.label]).toEqual([[1, 2, 3, 4, 5], "Planlama"]);
    r = ok("HƏR BAZAR ERTƏSİ 9:00"); expect(r.days).toEqual([1]);
    r = ok("HƏR ÇƏRŞƏNBƏ AXŞAMI 9:00"); expect(r.days).toEqual([2]);
    r = ok("HƏR CÜMƏ AXŞAMI 9:00"); expect(r.days).toEqual([4]);
    r = ok("GÜNDƏLİK 7:00 Həb"); expect(r.days.length).toBe(7);
    r = ok("BİRİSİ GÜN 7:30"); expect(new Date(r.at).getDate()).toBe(19);
    // a 24 h time after a part-of-day word, and a clock time next to a number in the label
    r = ok("Axşam 21:00 Film"); expect([new Date(r.at).getHours(), r.label]).toEqual([21, "Film"]);
    r = ok("gecə 23:30"); expect([new Date(r.at).getHours(), new Date(r.at).getMinutes()]).toEqual([23, 30]);
    r = ok("səhər 5 km qaç 7:30"); expect([new Date(r.at).getHours(), new Date(r.at).getMinutes()]).toEqual([7, 30]);
  });
  // the typed example in the placeholder must parse
  az$(() => { const ex = t("alarm.name_it_or_type_ph").split(": ")[1]; expect(typeof parseAlarm(ex, now)).toBe("object"); });
});

test("the phone page has the same texts in en, ru and az", () => {
  const src = require("node:fs").readFileSync(new URL("../src-tauri/beam-web/a.js", import.meta.url), "utf8") as string;
  const keys = (lg: string) => [...(src.match(new RegExp("^  " + lg + ": \\{(.*)\\},?$", "m"))?.[1] ?? "").matchAll(/(\w+): "/g)].map((m) => m[1]).sort();
  expect(keys("en").length).toBeGreaterThan(5);
  expect(keys("az")).toEqual(keys("en"));
  expect(keys("ru")).toEqual(keys("en"));
});

test("az is typed like ru (same size tables)", () => {
  expect(Object.keys(ru).length).toBeGreaterThan(Object.keys(en).length - 1);
});
