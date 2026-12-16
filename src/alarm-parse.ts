// Turns typed text into an alarm. Examples:
//   "12:00 Meeting", "9:30pm call mom", "in 25 min Tea", "tomorrow 8:00 Gym",
//   "every weekday 9:30 Standup", "every mon, wed 18:00 Football", "daily 7:00 Pills"
export type NewAlarm = { label: string; at: number; days: number[] };

const DAY = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
const clean = (s: string) => s.replace(/\s+/g, " ").replace(/^(at|for|to)\s+/i, "").trim() || "Alarm";

/** Returns the alarm, or an error message for the owner. */
export function parseAlarm(input: string, now = new Date()): NewAlarm | string {
  let t = ` ${input.trim()} `;
  let m = t.match(/\bin\s+(\d+(?:\.\d+)?)\s*(m|mins?|minutes?|h|hrs?|hours?)\b/i);
  if (m) {
    const min = parseFloat(m[1]) * (/^h/i.test(m[2]) ? 60 : 1);
    if (!(min >= 1 && min <= 24 * 60)) return "Use 1 min to 24 h.";
    return { label: clean(t.replace(m[0], " ")), at: now.getTime() + Math.round(min * 60000), days: [] };
  }
  let days: number[] = [];
  if ((m = t.match(/\b(every\s*day|daily)\b/i))) days = [0, 1, 2, 3, 4, 5, 6];
  else if ((m = t.match(/\b(every\s+weekdays?|weekdays)\b/i))) days = [1, 2, 3, 4, 5];
  else if ((m = t.match(/\bevery\s+((?:(?:sun|mon|tue|wed|thu|fri|sat)[a-z]*\s*(?:,|and|&)?\s*)+)/i))) {
    const names = m[1].toLowerCase();
    days = DAY.flatMap((d, i) => (new RegExp(`\\b${d}`).test(names) ? [i] : []));
  }
  if (m) t = t.replace(m[0], " ");
  let addDays = 0;
  if ((m = t.match(/\btomorrow\b/i))) { addDays = 1; t = t.replace(m[0], " "); }

  // Pick the most time-like number: "at 9pm" beats "15:00" beats "10.50" ("Call 2 clients at 15:00").
  const score = (x: RegExpMatchArray) => (x[1] || x[4] ? 3 : 0) + (x[3]?.includes(":") ? 2 : x[3] ? 1 : 0);
  const tm = [...t.matchAll(/\s(at\s+)?(\d{1,2})([:.]\d{2})?\s*(am|pm)?(?=\s)/gi)]
    .filter((x) => x[3] || x[4])
    .sort((a, b) => score(b) - score(a))[0];
  if (!tm) return "Add a time, like 12:00 or 9pm.";
  let h = Number(tm[2]);
  const min = Number(tm[3]?.slice(1) ?? 0), ap = tm[4]?.toLowerCase();
  if (ap === "pm" && h < 12) h += 12;
  if (ap === "am" && h === 12) h = 0;
  if (h > 23 || min > 59 || (ap && Number(tm[2]) > 12)) return "That time does not exist.";

  const d = new Date(now);
  d.setHours(h, min, 0, 0);
  d.setDate(d.getDate() + addDays);
  if (days.length) {
    for (let i = 0; i < 8 && (!days.includes(d.getDay()) || d <= now); i++) d.setDate(d.getDate() + 1);
  } else if (d <= now) d.setDate(d.getDate() + 1); // 12:00 when it is already 13:00 means tomorrow
  return { label: clean(t.replace(tm[0], " ")), at: d.getTime(), days };
}
