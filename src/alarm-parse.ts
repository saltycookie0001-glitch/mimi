// Turns typed text into an alarm. Examples:
//   "12:00 Meeting", "9:30pm call mom", "in 25 min Tea", "tomorrow 8:00 Gym",
//   "every weekday 9:30 Standup", "every mon, wed 18:00 Football", "daily 7:00 Pills"
// Russian forms work too: "через 25 мин Чай", "в 7:30 Зарядка", "завтра в 8:00", "каждый день 7:00",
// "по будням 9:30", "по пн, ср 18:00", "в 9 вечера".
// Azerbaijani forms work too: "25 dəq sonra Çay", "saat 7:30 Gimnastika", "sabah 8:00", "hər gün 7:00",
// "iş günləri 9:30", "hər b.e., cümə 18:00", "axşam 9".
import { lang, locale, t as tr } from "./i18n";

export type NewAlarm = { label: string; at: number; days: number[] };

const DAY = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const RU_DAY = ["воскр\\p{L}*|вс", "понед\\p{L}*|пн", "втор\\p{L}*|вт", "сред\\p{L}*|ср", "четв\\p{L}*|чт", "пятн\\p{L}*|пт", "субб\\p{L}*|сб"];
const RU_DAYS = RU_DAY.join("|");
// Azerbaijani weekdays, Sunday first. Full names, then the short forms (Baz, B.e, Ç.a, Çər, C.a, Cüm, Şən).
// An upper-case İ is not "i" and I is not "ı" in a regex, so every az pattern spells i as [iİ] and ı as [ıI] (azi).
const azi = (s: string) => s.replace(/i/g, "[iİ]").replace(/ı/g, "[ıI]");
const AZ_DAY = ["baz(?:ar)?(?!\\p{L})(?!\\s+ertəsi)", "bazar\\s+ertəsi|b\\.?\\s?e(?!\\p{L})", "çərşənbə\\s+axşamı|ç\\.?\\s?a(?!\\p{L})", "çərşənbə(?!\\p{L})(?!\\s+axşamı)|çər(?!\\p{L})", "cümə\\s+axşamı|c\\.?\\s?a(?!\\p{L})", "cümə(?!\\p{L})(?!\\s+axşamı)|cüm(?!\\p{L})", "şənbə|şən(?!\\p{L})"].map(azi);
const AZ_WD = ["Baz", "B.e", "Ç.a", "Çər", "C.a", "Cüm", "Şən"];
const clean = (s: string) => s.replace(/\s+/g, " ").replace(/^(at|for|to|saat|в|на|к)\s+/i, "").trim() || tr("alarm.default_label");

/** Short weekday name (0 = Sunday) in the language in use. Azerbaijani uses the usual short forms: Intl gives "B.E." and "Ç.A.", which share first letters. */
export const weekday = (i: number) => (lang() === "az" ? AZ_WD[i] : new Intl.DateTimeFormat(locale(), { weekday: "short" }).format(new Date(2024, 0, 7 + i)));
const EN_FULL = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
// Russian day names for tasks: the real case forms only (a stem like "втор\p{L}*" also ate "вторая", "вторжение", "пятно", "среднее"). ambiguous: forms that are also ordinary nouns ("в среде" is an environment),
// accepted only right after the preposition that makes them a day ("к среде", "до среды"). abbreviations: only with a preposition or "on" (short).
const RU_FORMS: { f: string[]; ambiguous?: Record<string, RegExp>; abbr: string[] }[] = [
  { f: ["воскресенье", "воскресенья", "воскресенью", "воскресеньем"], abbr: ["вс", "вск"] },
  { f: ["понедельник", "понедельника", "понедельнику", "понедельником", "понедельнике"], abbr: ["пн", "пнд"] },
  { f: ["вторник", "вторника", "вторнику", "вторником", "вторнике"], abbr: ["вт", "втр"] },
  { f: ["среда", "среду"], ambiguous: { среде: /^к$/u, среды: /^до$/u }, abbr: ["ср", "срд"] },
  { f: ["четверг", "четверга", "четвергу", "четвергом", "четверге"], abbr: ["чт", "чтв"] },
  { f: ["пятница", "пятницы", "пятнице", "пятницу", "пятницей"], abbr: ["пт", "птн"] },
  { f: ["суббота", "субботы", "субботе", "субботу", "субботой"], abbr: ["сб", "сбт"] },
];
const ruWeekday = (w: string, short: boolean, prev: string) => RU_FORMS.findIndex((d) => d.f.includes(w) || d.ambiguous?.[w]?.test(prev) === true || (short && d.abbr.includes(w)));
/** The weekday (0 = Sunday) that a whole word or phrase names, in any of the three languages, else -1. Full names always ("friday", "пятницу", "cümə axşamı"); the short forms
 * ("fri", "пт", "b.e.") only with short = true, because "sat", "mon" and "wed" are also ordinary words (the to-do parser asks for them after "on", or after a Russian preposition). prev: the word before. */
export function weekdayOf(s: string, short = false, prev = ""): number {
  const w = s.trim().replace(/\s+/g, " ").toLocaleLowerCase(lang() === "az" ? "az" : undefined);
  const en = EN_FULL.findIndex((n) => w === n || (short && w.length >= 3 && n.startsWith(w)));
  if (en >= 0) return en;
  const ru = ruWeekday(w, short, prev.toLocaleLowerCase());
  if (ru >= 0) return ru;
  const pick = (list: string[]) => list.findIndex((d) => new RegExp(`^(?:${short ? d : d.split("|")[0]})$`, "iu").test(w));
  return pick(AZ_DAY);
}
/** "Today", "Tomorrow", else "Tue 17". `ahead` = whole days from today. */
export const dayLabel = (date: Date, ahead: number) =>
  ahead === 0 ? tr("alarm.today") : ahead === 1 ? tr("alarm.tomorrow") : `${weekday(date.getDay())} ${date.getDate()}`;

/** Returns the alarm, or an error message for the owner. */
export function parseAlarm(input: string, now = new Date()): NewAlarm | string {
  let t = ` ${input.trim()} `;
  let m = t.match(/\bin\s+(\d+(?:\.\d+)?)\s*(m|mins?|minutes?|h|hrs?|hours?)\b/i)
    ?? t.match(/(?<!\p{L})через\s+(\d+(?:[.,]\d+)?)\s*(мин\p{L}*|м|час\p{L}*|ч)(?!\p{L})/iu)
    ?? t.match(/(?<![\p{L}\d])(\d+(?:[.,]\d+)?)\s*(dəq\p{L}*|saat)\s+sonra(?!\p{L})/iu);
  if (m) {
    const min = parseFloat(m[1].replace(",", ".")) * (/^(h|ч|saat)/i.test(m[2]) ? 60 : 1);
    if (!(min >= 1 && min <= 24 * 60)) return tr("alarm.err_range");
    return { label: clean(t.replace(m[0], " ")), at: now.getTime() + Math.round(min * 60000), days: [] };
  }
  let days: number[] = [];
  if ((m = t.match(/\b(every\s*day|daily)\b/i))) days = [0, 1, 2, 3, 4, 5, 6];
  else if ((m = t.match(/(?<!\p{L})(каждый\s+день|ежедневно|hər\s*gün|gündəl[iİ]k)(?!\p{L})/iu))) days = [0, 1, 2, 3, 4, 5, 6];
  else if ((m = t.match(/\b(every\s+weekdays?|weekdays)\b/i)) || (m = t.match(/(?<!\p{L})(по\s+будн\p{L}*|будни|каждый\s+будний\s+день|hər\s+[iİ]ş\s+günü|[iİ]ş\s+günlər[iİ]|[iİ]ş\s+günü)(?!\p{L})/iu))) days = [1, 2, 3, 4, 5];
  else if ((m = t.match(/\bevery\s+((?:(?:sun|mon|tue|wed|thu|fri|sat)[a-z]*\s*(?:,|and|&)?\s*)+)/i))) {
    const names = m[1].toLowerCase();
    days = DAY.flatMap((d, i) => (new RegExp(`\\b${d}`).test(names) ? [i] : []));
  } else if ((m = t.match(new RegExp(`(?<!\\p{L})(?:кажд\\p{L}*|по)\\s+((?:(?:${RU_DAYS})(?!\\p{L})\\.?\\s*(?:,|и|&)?\\s*)+)`, "iu")))) {
    const names = m[1].toLowerCase();
    days = RU_DAY.flatMap((d, i) => (new RegExp(`(?<!\\p{L})(?:${d})`, "u").test(names) ? [i] : []));
  } else if ((m = t.match(new RegExp(`(?<!\\p{L})hər\\s+((?:(?:${AZ_DAY.join("|")})\\.?\\s*(?:,|və|&)?\\s*)+)`, "iu")))) {
    const names = m[1].toLocaleLowerCase("az"); // "ERTƏSİ" -> "ertəsi", "AXŞAMI" -> "axşamı"
    days = AZ_DAY.flatMap((d, i) => (new RegExp(`(?<!\\p{L})(?:${d})`, "u").test(names) ? [i] : []));
  }
  if (m) t = t.replace(m[0], " ");
  let addDays = 0;
  if ((m = t.match(/\btomorrow\b/i)) || (m = t.match(/(?<!\p{L})(?:завтра|sabah)(?!\p{L})/iu))) { addDays = 1; t = t.replace(m[0], " "); }
  else if ((m = t.match(/(?<!\p{L})(?:послезавтра|b[iİ]r[iİ]s[iİ]\s*gün|b[iİ]r[iİ]\s*gün)(?!\p{L})/iu))) { addDays = 2; t = t.replace(m[0], " "); }

  // Azerbaijani names the part of the day first: "axşam 9" becomes "9 axşam" (pm), "səhər saat 7" "7 səhər".
  const part = t.match(/(?<!\p{L})(səhər|gündüz|axşam|gecə)\s+(?:saat\s+)?(\d{1,2})([:.]\d{2})?(?=\s)/iu);
  // "axşam 21:00" is already 24 h (the word is dropped); with another clock time typed ("səhər 5 km qaç 7:30") nothing changes.
  if (part && !/\d{1,2}:\d{2}/.test(t.replace(part[0], " "))) t = t.replace(part[0], part[3] && Number(part[2]) > 12 ? ` ${part[2]}${part[3]} ` : ` ${part[2]}${part[3] ?? ""} ${part[1]} `);
  // Pick the most time-like number: "at 9pm" beats "15:00" beats "10.50" ("Call 2 clients at 15:00").
  const score = (x: RegExpMatchArray) => (x[1] || x[4] ? 3 : 0) + (x[3]?.includes(":") ? 2 : x[3] ? 1 : 0);
  const tm = [...t.matchAll(/\s((?:at|saat|в)\s+)?(\d{1,2})([:.]\d{2})?\s*(am|pm|утра|дня|вечера|ночи|səhər|gündüz|axşam|gecə)?(?=\s)/giu)]
    .filter((x) => x[3] || x[4])
    .sort((a, b) => score(b) - score(a))[0];
  if (!tm) return tr("alarm.err_no_time");
  let h = Number(tm[2]);
  const min = Number(tm[3]?.slice(1) ?? 0), ap = tm[4]?.toLowerCase();
  if ((ap === "pm" || ap === "дня" || ap === "вечера" || ap === "gündüz" || ap === "axşam") && h < 12) h += 12;
  if ((ap === "am" || ap === "утра" || ap === "səhər") && h === 12) h = 0;
  if (ap === "ночи" || ap === "gecə") h = h === 12 ? 0 : h >= 6 ? h + 12 : h; // "в 11 ночи" = 23:00, "в 3 ночи" = 03:00
  if (h > 23 || min > 59 || (ap && Number(tm[2]) > 12)) return tr("alarm.err_bad_time");

  const d = new Date(now);
  d.setHours(h, min, 0, 0);
  d.setDate(d.getDate() + addDays);
  if (days.length) {
    for (let i = 0; i < 8 && (!days.includes(d.getDay()) || d <= now); i++) d.setDate(d.getDate() + 1);
  } else if (d <= now) d.setDate(d.getDate() + 1); // 12:00 when it is already 13:00 means tomorrow
  return { label: clean(t.replace(tm[0], " ")), at: d.getTime(), days };
}
