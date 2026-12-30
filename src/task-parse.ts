// Today: typed text becomes a task (title, day, time). It reuses the Ask and alarm words: ask-time.ts (clock: "3pm", "15:00", "tomorrow 3pm", "в 7 вечера", "saat 7"; seconds: "in 25 min")
// and alarm-parse.ts (weekdayOf, dayLabel). It is strict: a time must be plainly a time ("at 5", "5pm", "15:00", "через 25 мин"); a bare number stays in the title ("Buy 3 apples").
// The result is exactly what is saved: the live preview and the Enter key use the same object. Pure (no DOM).
import { clock, seconds, type Lang } from "./ask-time";
import { dayLabel, weekdayOf } from "./alarm-parse";
import { lang, locale } from "./i18n";

export const MAX_TITLE = 140;
/** The text as it is read: composed letters (NFC), the Azerbaijani schwa written as U+01DD or U+018E becomes ə / Ə, no zero-width or soft-hyphen marks, no-break space is a space.
 * The marks of a parse index this text, so the highlight must use it too. */
export const normText = (s: string) => s.normalize("NFC").replace(/\u01DD/g, "ə").replace(/\u018E/g, "Ə").replace(/[\u200B\u200C\u200E\u200F\u00AD\u2060\uFEFF]/g, "") /* U+200D stays: it joins emoji */.replace(/\u00A0/g, " ").normalize("NFC");
/** Lower case that keeps Azerbaijani İ as plain i (the default turns it into i + U+0307). */
const low = (s: string) => s.replace(/İ/g, "i").toLowerCase().replace(/\u0307/g, "");
/** A word without the brackets, quotes and marks around it: "(cümə", "günü:", "günü)." */
const bare = (s: string) => s.replace(/^[("'«\[{]+/, "").replace(/[)"'»\]}.,;:!?]+$/, "");
const AZ_FULL: [string, number][] = [["bazar", 0], ["bazar ertəsi", 1], ["çərşənbə axşamı", 2], ["çərşənbə", 3], ["cümə axşamı", 4], ["cümə", 5], ["şənbə", 6]];
const fold = (w: string) => low(w).replace(/ə/g, "e").replace(/ü/g, "u").replace(/ö/g, "o").replace(/ı/g, "i").replace(/ş/g, "s").replace(/ç/g, "c").replace(/ğ/g, "g");
/** The weekday of an Azerbaijani phrase: "cümə günü", "cümə gün", and the same without the special letters ("cume gunu"). A one-word name without the letters ("cume", "senbe") needs the "gunu" or "gun" after it, so ordinary words stay in the title. */
function azWeekday(p: string, on: boolean, prev = ""): number {
  const m = /^(.*?)(\s+(?:günü|gün|gunu|gun))?$/u.exec(p)!, core = m[1], suffix = !!m[2];
  const direct = weekdayOf(core, on, prev);
  if (direct >= 0) return direct;
  const f = fold(core);
  for (const [name, d] of AZ_FULL) if (fold(name) === f && (name.includes(" ") || suffix)) return d;
  return -1;
}
/** date: "2026-12-25"; time: "15:00" or none. hasDay: the text named the day (or a length of time like "in 25 min"). hasTime: it named a time.
 * rolled: no day was named and the time had passed, so the task is for tomorrow (the preview says "Tomorrow"). past: a day was named, it is today, and the time has passed. marks: the words that were read, for the highlight. */
export type Parsed = { text: string; date: string; time: string | null; hasDay: boolean; hasTime: boolean; rolled: boolean; past: boolean; marks: [number, number][]; norm: string };
type Tok = { s: string; a: number; b: number };
type Cand = { i: number; j: number; score: number; h: number; min: number; off: number | null; relMs: number; amb?: boolean; bare?: boolean; pm?: boolean };

const p2 = (n: number) => String(n).padStart(2, "0");
export const ymd = (d: Date) => `${d.getFullYear()}-${p2(d.getMonth() + 1)}-${p2(d.getDate())}`;
export const hhmm = (d: Date) => `${p2(d.getHours())}:${p2(d.getMinutes())}`;
/** The same clock time `n` calendar days later (daylight saving does not move the day). */
export const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n, d.getHours(), d.getMinutes(), d.getSeconds());
/** Whole days from `from` to `to` ("2026-12-25" style). */
export const daysBetween = (from: string, to: string) => Math.round((Date.UTC(+to.slice(0, 4), +to.slice(5, 7) - 1, +to.slice(8)) - Date.UTC(+from.slice(0, 4), +from.slice(5, 7) - 1, +from.slice(8))) / 864e5);
export const minutesOf = (hm: string) => Number(hm.slice(0, 2)) * 60 + Number(hm.slice(3));
const dateOf = (s: string) => new Date(+s.slice(0, 4), +s.slice(5, 7) - 1, +s.slice(8));

const LEAD = /^(?:at|on|by|until|before|next|this|в|во|на|к|до|около|saat|bu|следующ\p{L}+|ближайш\p{L}+|növbəti)$/u;
const NEXT = /^(?:next|следующ\p{L}+|ближайш\p{L}+|növbəti)$/iu; // "next friday" is never today
const MARKET = /^(?:alış|alver|ticarət|ərzaq|meyvə|tərəvəz|qiymət)/u;
const EVERY = /^(?:по|каждый|каждую|каждое|every|each|hər)$/iu; // "по вторникам", "every monday": a habit, not a day (no repeat feature: the words stay in the title)
const MINUTES = /^(?:min|mins|minute|minutes|мин\p{L}*|dəq\p{L}*)$/u; // "at 5 min" is a length of time, not 17:00
const DAY_OFF: [RegExp, number][] = [[/^(?:today|сегодня|bu gün)$/u, 0], [/^(?:tomorrow|завтра|sabah)$/u, 1], [/^(?:day after tomorrow|послезавтра|birisi gün|biri gün)$/u, 2]];
const NOON = /^(?:(?:at|в|saat) )?(?:noon|midnight|полдень|полночь|günorta|gecə yarısı)$/u;
const MARK = {
  clock: /\d{1,2}:\d{2}/, ampm: /\d\s?(?:a\.?m\.?|p\.?m\.?)(?![\p{L}])/u,
  prep: [/(?:^|\s)(?:at|by|around|about)\s+\d/, /(?:^|\s)(?:в|во|к|около)\s+\d/u, /(?:^|\s)saat\s+\d/u],
  part: /\d.*(?:утра|утром|дня|днём|днем|вечера|вечером|ночи|ночью|səhər|gündüz|axşam|gecə|morning|afternoon|evening|night)|(?:səhər|gündüz|axşam|gecə)\s+(?:saat\s+)?\d/u,
};
const order = (l: Lang): Lang[] => [l, ...(["en", "ru", "az"] as Lang[]).filter((x) => x !== l)];

/** How plainly the phrase is a time (0 = it is not, or not plain enough) and its parts. */
function timeOf(p: string, lgs: Lang[]): Omit<Cand, "i" | "j"> | null {
  for (const lg of lgs) {
    const secs = lg === "en" ? /^in (.+)$/.exec(p) : lg === "ru" ? /^через (.+)$/u.exec(p) : /^(.+) sonra$/u.exec(p);
    const s = secs && !/^\d+$/.test(secs[1].trim()) ? seconds(secs[1], lg) : null; // "in 2" alone stays in the title: a length of time needs its unit
    if (s) return { score: 2.5, h: 0, min: 0, off: null, relMs: s * 1000 };
    p = p.replace(/((?:^|\s)(?:at|by|around|about|в|во|к|около|saat)\s+\d{1,2})\.(\d{2})$/u, "$1:$2"); // "at 9.30" is "at 9:30" (only after a preposition: "costs 9.30" is a price)
    const minutes = /\d{1,2}[:.]\d{2}/.test(p);
    if (!minutes && !MARK.ampm.test(p) && /\d{3,}/.test(p)) continue; // "at 930", "в 112", "в 2026 году": without a colon or am/pm a time has at most two digits
    const c = clock(p, lg);
    if (!c) continue;
    const plain = MARK.clock.test(p) ? 3 : MARK.ampm.test(p) ? 3 : MARK.prep.some((r) => r.test(p)) ? 2.5 : MARK.part.test(p) ? 2 : NOON.test(p.replace(/(?:tomorrow|today|завтра|сегодня|sabah|bu gün) ?/u, "").trim()) ? 2 : 0;
    // "at 5" (a bare hour after a preposition, no am/pm, no part of the day) may mean the evening: parseTask picks 17:00 when 05:00 has passed and 17:00 has not
    const amb = plain === 2.5 && !MARK.clock.test(p) && !MARK.ampm.test(p) && !MARK.part.test(p) && c.h >= 1 && c.h <= 11;
    // a bare H:MM with no preposition, am/pm or day ("version 2:30 release") counts only at the end of the text or after a lead word (parseTask checks the place)
    const bare = plain === 3 && !MARK.ampm.test(p) && !c.tomorrow && !c.today && !/\s/.test(p);
    // az: "saat 3" is 15:00 (small hours are the afternoon in daily speech); "saat 03:00", "səhər saat 3" and "saat 3 gecə" keep their own reading
    const pm = lg === "az" && amb && c.h <= 6;
    if (plain) return { score: plain, h: c.h, min: c.min, off: c.tomorrow ? 1 : c.today ? 0 : null, relMs: 0, amb, bare, pm };
  }
  return null;
}

export function parseTask(input: string, now = new Date()): Parsed {
  input = normText(input);
  const toks: Tok[] = [...input.matchAll(/\S+/g)].map((m) => ({ s: m[0], a: m.index!, b: m.index! + m[0].length }));
  const lgs = order(lang());
  const phrase = (i: number, j: number) => toks.slice(i, j + 1).map((t) => low(bare(t.s))).join(" ");
  const isDay = (p: string) => DAY_OFF.some(([r]) => r.test(p)) || weekdayOf(p, true) >= 0;
  let best: Cand | null = null;
  for (let i = 0; i < toks.length; i++) {
    for (let j = Math.min(toks.length - 1, i + 4); j >= i; j--) {
      const c = timeOf(phrase(i, j), lgs);
      if (c && !c.relMs && MINUTES.test(low(bare(toks[j + 1]?.s ?? "")))) continue;
      if (c?.bare && j < toks.length - 1 && !(i > 0 && LEAD.test(low(bare(toks[i - 1].s)))) && !isDay(phrase(j + 1, j + 1))) continue;
      if (c && (!best || c.score + (j - i) * 0.3 + i * 0.001 > best.score)) best = { ...c, i, j, score: c.score + (j - i) * 0.3 + i * 0.001 };
    }
  }
  // a separate day word ("friday", "завтра"), the nearest one to the time; the time words may carry their own day ("tomorrow 3pm")
  let day: { i: number; j: number; off: number; wd: number; next: boolean } | null = null;
  if (!best || best.off === null) {
    for (let i = 0; i < toks.length; i++) {
      for (let j = Math.min(toks.length - 1, i + 2); j >= i; j--) {
        if (best && i <= best.j && j >= best.i) continue;
        const p = phrase(i, j), prev = i > 0 ? low(bare(toks[i - 1].s)) : "", on = prev === "on" || /^(?:в|во|к|до|на|по)$/u.test(prev);
        const off = DAY_OFF.find(([r]) => r.test(p))?.[1] ?? -1, wd = off < 0 ? azWeekday(p, on, prev) : -1; // az: "cümə günü" is Friday
        if (off < 0 && wd < 0) continue;
        if (wd === 0 && p === "bazar" && MARKET.test(low(bare(toks[j + 1]?.s ?? "")))) continue; // "Bazar alış-verişi": a market, not Sunday (a plain "bazar həkim" is Sunday)
        if (i > 0 && EVERY.test(toks[i - 1].s)) continue;
        const near = (x: typeof day) => (x ? Math.abs(x.i - (best ? best.i : toks.length)) : 1e9);
        if (!day || Math.abs(i - (best ? best.i : toks.length)) <= near(day)) day = { i, j, off, wd, next: i > 0 && NEXT.test(toks[i - 1].s) };
        break;
      }
    }
  }
  // the date and the time
  let time: string | null = null, off: number | null = best?.off ?? (day && day.off >= 0 ? day.off : null), date: string, rolled = false, past = false, hasDay = off !== null;
  const nowMin = now.getHours() * 60 + now.getMinutes();
  if (best && best.relMs) {
    const at = new Date(Math.ceil((now.getTime() + best.relMs) / 60000) * 60000);
    time = hhmm(at);
    date = ymd(at);
    hasDay = true;
  } else {
    if (best) time = `${p2(best.h + (best.pm ? 12 : 0))}:${p2(best.min)}`;
    if (day && day.wd >= 0) { off = (day.wd - now.getDay() + 7) % 7; hasDay = true; }
    // "at 5" when the day is today: the evening if 05:00 has passed and 17:00 has not (the same for "friday at 5" said on a Friday)
    if (best?.amb && (off ?? 0) === 0 && best.h * 60 + best.min < nowMin && (best.h + 12) * 60 + best.min >= nowMin) time = `${p2(best.h + 12)}:${p2(best.min)}`;
    if (day && day.wd >= 0 && off === 0 && ((time && minutesOf(time) < nowMin) || day.next)) off = 7; // "friday" said on a Friday after that time, or "next friday": a week on
    if (off === null) {
      off = 0;
      if (time && minutesOf(time) < nowMin) { off = 1; rolled = true; } // the time has passed and no day was named: tomorrow, said out loud in the preview
    } else if (off === 0 && time && minutesOf(time) < nowMin) past = true;
    date = ymd(addDays(now, off));
  }
  // the words that were read leave the title (also a lead word right before them: "at", "on", "в")
  const drop = new Set<number>(), spans: [number, number][] = [];
  for (const x of [best, day]) {
    if (!x) continue;
    let lead = x.i > 0 && LEAD.test(low(bare(toks[x.i - 1].s))) && !drop.has(x.i - 1) ? x.i - 1 : x.i;
    while (lead < x.i && lead > 0 && NEXT.test(toks[lead].s) && LEAD.test(low(bare(toks[lead - 1].s))) && !drop.has(lead - 1)) lead--; // "в следующий понедельник": the "в" goes too
    for (let k = lead; k <= x.j; k++) drop.add(k);
    spans.push([lead, x.j]);
  }
  const marks: [number, number][] = [];
  for (const [a, b] of spans.sort((p, q) => p[0] - q[0])) {
    const last = marks[marks.length - 1];
    if (last && toks[a].a - last[1] <= 1) last[1] = toks[b].b; else marks.push([toks[a].a, toks[b].b]);
  }
  const text = toks.filter((_, k) => !drop.has(k)).map((t) => t.s).join(" ").replace(/^[\s,;:\-–—]+|[\s,;:\-–—]+$/g, "");
  return { norm: input, text: text.charAt(0).toLocaleUpperCase(locale()) + text.slice(1), date, time, hasDay, hasTime: time !== null, rolled, past, marks };
}

/** "Today", "Tomorrow" or "Tue 17" for a saved date (alarm words). */
export function dayName(date: string, now = new Date()): string {
  return dayLabel(dateOf(date), daysBetween(ymd(now), date));
}
