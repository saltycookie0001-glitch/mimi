// Ask Mimi: the words for a clock time ("at 7", "в половине восьмого", "saat 7-də") and for a length of time ("1 hour 30 minutes") in English,
// Russian and Azerbaijani. Pure and DOM-free. Strict: the WHOLE text must be a time, else null (ask-cmd.ts then shows a local card, never a guess).

export type Lang = "en" | "ru" | "az";
export type Part = "morning" | "afternoon" | "evening" | "tonight" | "night";
export type Clock = { h: number; min: number; tomorrow: boolean; today: boolean };

type Lg = { day: RegExp; today: RegExp; part: RegExp; pm: Record<string, Part>; prep: RegExp; ap: boolean; suffix: RegExp; noon: RegExp; midnight: RegExp };
const L: Record<Lang, Lg> = {
  en: { day: /(?<![\p{L}])tomorrow(?![\p{L}])/u, today: /(?<![\p{L}])today(?![\p{L}])/u, part: /(?:in the |this |at |for )?(?<![\p{L}])(morning|afternoon|evening|tonight|night)(?![\p{L}])/u,
    pm: { morning: "morning", afternoon: "afternoon", evening: "evening", tonight: "tonight", night: "night" }, prep: /^(?:at |for |by |around |about )/, ap: true, suffix: /^(?: ?o'?clock)?$/, noon: /^noon$/, midnight: /^midnight$/ },
  ru: { day: /(?<![\p{L}])завтра(?![\p{L}])/u, today: /(?<![\p{L}])сегодня(?![\p{L}])/u, part: /(?<![\p{L}])(утра|утром|дня|днём|днем|вечера|вечером|ночи|ночью)(?![\p{L}])/u,
    pm: { утра: "morning", утром: "morning", дня: "afternoon", днём: "afternoon", днем: "afternoon", вечера: "evening", вечером: "evening", ночи: "night", ночью: "night" }, prep: /^(?:в |на |к |около |ровно )/, ap: false, suffix: /^(?: ?час(?:а|ов)?)?$/, noon: /^полдень$/, midnight: /^полночь$/ },
  az: { day: /(?<![\p{L}])sabah(?![\p{L}])/u, today: /(?<![\p{L}])bu gün(?![\p{L}])/u, part: /(?:(?<![\p{L}])bu )?(?<![\p{L}])(səhər|gündüz|axşam|gecə)(?![\p{L}])(?! yarısı)/u,
    pm: { səhər: "morning", gündüz: "afternoon", axşam: "evening", gecə: "night" }, prep: /^saat /, ap: false, suffix: /^(?:-?(?:də|da|dən|dan|ə|a|yə|ya))?$/, noon: /^günorta$/, midnight: /^gecə yarısı$/ },
};

/** Clock hour from the typed number, "am"/"pm" and the part of the day. null when the words contradict each other or the number is not a time.
 * The hours of the night: "tonight at 12" and "12 in the evening" = 00:00 of the coming night, "tonight at 1..4" = 01:00..04:00, "6..8 at night" is refused. */
export function hourOf(h: number, min: number, ap: "am" | "pm" | "", part: Part | ""): { h: number; min: number } | null {
  if (!(min >= 0 && min <= 59) || h < 0 || h > 23) return null;
  if (ap) {
    if (h < 1 || h > 12 || (part && part !== "night" && part !== "tonight" && (part === "morning") !== (ap === "am"))) return null;
    if (part === "night" || part === "tonight") { if (ap === "am" ? !(h === 12 || h <= 5) : !(h >= 9 && h <= 11)) return null; } // "11 am at night" is a contradiction
    return { h: ap === "pm" ? (h % 12) + 12 : h % 12, min };
  }
  if (!part) return { h, min };
  if (h < 1 || h > 12) return null;
  const r = (x: number | null) => (x === null ? null : { h: x, min });
  switch (part) {
    case "morning": return r(h === 12 ? 0 : h);
    case "afternoon": return r(h === 12 ? 12 : h <= 6 ? h + 12 : null);
    case "evening": return r(h === 12 ? 0 : h >= 4 ? h + 12 : null);
    case "tonight": return r(h === 12 ? 0 : h <= 4 ? h : h + 12);
    default: return r(h === 12 ? 0 : h <= 5 ? h : h >= 9 ? h + 12 : null); // night
  }
}

const EN_W: Record<string, number> = { one: 1, two: 2, three: 3, four: 4, five: 5, six: 6, seven: 7, eight: 8, nine: 9, ten: 10, eleven: 11, twelve: 12 };
const RU_W: Record<string, number> = { час: 1, два: 2, три: 3, четыре: 4, пять: 5, шесть: 6, семь: 7, восемь: 8, девять: 9, десять: 10, одиннадцать: 11, двенадцать: 12 };
const RU_GEN: Record<string, number> = { второго: 2, третьего: 3, четвёртого: 4, четвертого: 4, пятого: 5, шестого: 6, седьмого: 7, восьмого: 8, девятого: 9, десятого: 10, одиннадцатого: 11, двенадцатого: 12 }; // "в половине восьмого" = 7:30
const AZ_W: Record<string, number> = { bir: 1, iki: 2, üç: 3, dörd: 4, beş: 5, altı: 6, yeddi: 7, səkkiz: 8, doqquz: 9, on: 10, "on bir": 11, "on iki": 12 };

/** "half past 7", "quarter to 8", "в половине восьмого", "в полвосьмого": the hour and minutes before the part of the day is applied. */
function halfEn(t: string): { h: number; min: number } | null {
  const m = /^(half past|quarter past|quarter to) (\d{1,2}|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)$/.exec(t);
  if (!m) return null;
  const n = /^\d/.test(m[2]) ? Number(m[2]) : EN_W[m[2]];
  if (m[1] === "quarter to") return n >= 2 && n <= 12 ? { h: n - 1, min: 45 } : null;
  return n >= 1 && n <= 12 ? { h: n, min: m[1] === "half past" ? 30 : 15 } : null;
}
function halfRu(t: string): { h: number; min: number } | null {
  const m = /^(?:половине|пол) ?(\p{L}+)$/u.exec(t);
  const n = m ? RU_GEN[m[1]] : undefined;
  return n ? { h: n - 1, min: 30 } : null; // "первого" (12:30) is left out: it is not clear
}

/** The text after the command words: the whole of it must be a time. */
export function clock(rest: string, lang: Lang): Clock | null {
  const l = L[lang];
  let t = " " + rest + " ";
  const tomorrow = l.day.test(t), today = l.today.test(t);
  if (tomorrow && today) return null;
  t = t.replace(l.day, " ").replace(l.today, " ");
  const pm = l.part.exec(t);
  t = pm ? t.replace(pm[0], " ") : t;
  t = t.replace(/\s+/g, " ").trim();
  const part = pm ? l.pm[pm[1]] : "";
  for (let i = 0; i < 2; i++) t = t.replace(l.prep, ""); // "for at 8" is what is left of "for tomorrow at 8"
  // "tomorrow night at 1" could mean 01:00 tomorrow or the night after tomorrow: not guessed
  const out = (r: { h: number; min: number } | null) => (r && !((tomorrow || today) && (part === "night" || part === "tonight" || part === "evening") && r.h < 6) ? { ...r, tomorrow, today } : null);
  if (l.noon.test(t)) return out({ h: 12, min: 0 });
  if (l.midnight.test(t)) return tomorrow ? null : out({ h: 0, min: 0 }); // "midnight tomorrow" could be tonight's or the next one: not guessed
  const half = lang === "en" ? halfEn(t) : lang === "ru" ? halfRu(t) : null;
  if (half) return out(hourOf(half.h, half.min, "", part)) ?? null;
  // number words for the hour, the small safe ones only
  if (lang === "en") t = t.replace(/^(one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve)(?= |$)/, (w) => String(EN_W[w]));
  if (lang === "ru") t = t.replace(/^(час|два|три|четыре|пять|шесть|семь|восемь|девять|десять|одиннадцать|двенадцать)(?= |$)/u, (w) => String(RU_W[w]));
  if (lang === "az") t = t.replace(/^(on bir|on iki|bir|iki|üç|dörd|beş|altı|yeddi|səkkiz|doqquz|on)(?=(?:də|da|dən|dan|ə|a|yə|ya)?$)/u, (w) => String(AZ_W[w]));
  const m = /^(\d{1,2})(\d{2})()()()$/.exec(t) ?? /^(\d{1,2})(?:[:.](\d{2})| (\d{2})(?!\d))?(?: ?(a\.?m\.?|p\.?m\.?))?(.*)$/u.exec(t); // "730" and "1930" first
  if (!m) return null;
  const min = m[2] ?? m[3];
  const ap = m[4] ? (m[4][0] === "a" ? "am" : "pm") : "";
  if (!l.suffix.test(m[5]) || (ap && !l.ap)) return null;
  return out(hourOf(Number(m[1]), Number(min ?? 0), ap, part));
}

// ---- lengths of time, in seconds ----
const UNIT: Record<Lang, RegExp[]> = {
  en: [/^(?:h|hrs?|hours?)$/, /^(?:m|mins?|minutes?)$/, /^(?:s|secs?|seconds?)$/],
  ru: [/^(?:ч|час\p{L}*)$/u, /^(?:м|мин\p{L}*)$/u, /^(?:с|сек\p{L}*)$/u],
  az: [/^saat\p{L}*$/u, /^dəq\p{L}*$/u, /^san\p{L}*$/u],
};
const NUM_EN: [RegExp, string][] = [[/\b(?:fifteen)\b/g, "15"], [/\bone\b/g, "1"], [/\btwo\b/g, "2"], [/\bthree\b/g, "3"], [/\bfour\b/g, "4"], [/\bfive\b/g, "5"], [/\bsix\b/g, "6"], [/\bseven\b/g, "7"], [/\beight\b/g, "8"], [/\bnine\b/g, "9"], [/\bten\b/g, "10"], [/\btwenty\b/g, "20"], [/\bthirty\b/g, "30"], [/\bforty five\b/g, "45"], [/\bforty\b/g, "40"], [/\bsixty\b/g, "60"]];
const NUM_RU: [RegExp, string][] = [[/(?<![\p{L}])сорок пять(?![\p{L}])/gu, "45"], [/(?<![\p{L}])(?:одну|один)(?![\p{L}])/gu, "1"], [/(?<![\p{L}])(?:две|два)(?![\p{L}])/gu, "2"], [/(?<![\p{L}])три(?![\p{L}])/gu, "3"], [/(?<![\p{L}])четыре(?![\p{L}])/gu, "4"], [/(?<![\p{L}])пять(?![\p{L}])/gu, "5"], [/(?<![\p{L}])десять(?![\p{L}])/gu, "10"], [/(?<![\p{L}])пятнадцать(?![\p{L}])/gu, "15"], [/(?<![\p{L}])двадцать(?![\p{L}])/gu, "20"], [/(?<![\p{L}])тридцать(?![\p{L}])/gu, "30"], [/(?<![\p{L}])сорок(?![\p{L}])/gu, "40"]];
const NUM_AZ: [RegExp, string][] = [[/(?<![\p{L}])qırx beş(?![\p{L}])/gu, "45"], [/(?<![\p{L}])on beş(?![\p{L}])/gu, "15"], [/(?<![\p{L}])bir(?![\p{L}])/gu, "1"], [/(?<![\p{L}])iki(?![\p{L}])/gu, "2"], [/(?<![\p{L}])üç(?![\p{L}])/gu, "3"], [/(?<![\p{L}])dörd(?![\p{L}])/gu, "4"], [/(?<![\p{L}])beş(?![\p{L}])/gu, "5"], [/(?<![\p{L}])on(?![\p{L}])/gu, "10"], [/(?<![\p{L}])iyirmi(?![\p{L}])/gu, "20"], [/(?<![\p{L}])otuz(?![\p{L}])/gu, "30"], [/(?<![\p{L}])qırx(?![\p{L}])/gu, "40"]];

function pre(s: string, lang: Lang): string {
  if (lang === "en") {
    s = s.replace(/^half (?:an? )?hour$/, "30 minutes").replace(/^(?:an?|one) hour and a half$/, "90 minutes").replace(/^(\d+) and a half hours?$/, (_, n) => `${Number(n) * 60 + 30} minutes`)
      .replace(/^an? (hour|minute|second)$/, "1 $1").replace(/^(\d+)h(\d+)$/, "$1 h $2 m");
    for (const [re, d] of NUM_EN) s = s.replace(re, d);
  } else if (lang === "ru") {
    s = s.replace(/^(?:полчаса|пол часа)$/u, "30 минут").replace(/^полтора часа$/u, "90 минут").replace(/^час$/u, "1 час").replace(/^минуту$/u, "1 минуту").replace(/^секунду$/u, "1 секунду");
    for (const [re, d] of NUM_RU) s = s.replace(re, d);
  } else {
    s = s.replace(/^yarım saat\p{L}*$/u, "30 dəqiqə").replace(/^bir saat yarım\p{L}*$/u, "90 dəqiqə");
    for (const [re, d] of NUM_AZ) s = s.replace(re, d);
  }
  return s.trim();
}

/** A length of time in seconds (1 second to 24 hours), or null. A bare number is minutes ("timer 10"; the confirm card shows it). */
export function seconds(text: string, lang: Lang): number | null {
  if (/\d,\d{3}(?!\d)/.test(text)) return null; // "1,000 seconds": a comma of thousands, not a decimal
  let rest = pre(text.trim(), lang);
  if (/^\d+$/.test(rest)) rest += lang === "ru" ? " мин" : lang === "az" ? " dəq" : " m";
  let total = 0, last = -1;
  while (rest) {
    const m = /^(\d+(?:[.,]\d+)?) ?(\p{L}+)(?:,? (?:and|и|\+) |,? )?/u.exec(rest);
    if (!m) return null;
    const idx = UNIT[lang].findIndex((r) => r.test(m[2]));
    if (idx < 0 || idx <= last) return null; // an unknown word, or the units out of order
    last = idx;
    total += parseFloat(m[1].replace(",", ".")) * [3600, 60, 1][idx];
    rest = rest.slice(m[0].length);
  }
  total = Math.round(total);
  return last >= 0 && total >= 1 && total <= 86_400 ? total : null;
}
