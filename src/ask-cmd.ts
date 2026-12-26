// Ask Mimi: commands that need no AI (alarm, timer, music) in English, Russian and Azerbaijani. Pure and DOM-free, so bun tests it.
// Strict on purpose: the WHOLE text must be a command ("wake me at 7", "25 minute timer", "pause"). Anything else, and any text with "?", is a normal question.
// ask-route.ts finds text that LOOKS like a command but cannot be set exactly (a repeat, a reminder text, an unclear time): the page shows a local card.
// A command never goes to the AI, and AI output never reaches this parser.
import { dayLabel } from "./alarm-parse";
import { clock, seconds, type Clock } from "./ask-time";

export type MusicAction = "pause" | "play" | "next" | "prev";
export type Cmd =
  | { kind: "alarm"; h: number; min: number; tomorrow: boolean; today?: boolean } // tomorrow/today: the text said so ("7" alone means the next 07:00)
  | { kind: "timer"; minutes: number; secs?: number } // a one-time alarm that rings after minutes + secs; "wake me in 20 minutes" is the same
  | { kind: "music"; action: MusicAction };
/** Why a text that looks like a command was not set. The card says "Nothing was set" and shows what to try. */
export type Local = "unparsed" | "repeat" | "text" | "past" | "change" | "stop" | "gone";

export const TIMER_MAX = 24 * 60;
export const timerSecs = (c: { minutes: number; secs?: number }) => c.minutes * 60 + (c.secs ?? 0);

const timer = (total: number | null): Cmd | null => (total ? { kind: "timer", minutes: Math.floor(total / 60), ...(total % 60 ? { secs: total % 60 } : {}) } : null);
const alarm = (c: Clock | null): Cmd | null => (c ? { kind: "alarm", h: c.h, min: c.min, tomorrow: c.tomorrow, ...(c.today ? { today: true } : {}) } : null);

const ALARM_EN = "(?:wake me(?: up)?|remind me|(?:set|make|create|add)(?: me)?(?: an?| the| my)? (?:alarm|reminder)|alarm|reminder)";
function inEn(t: string): Cmd | null {
  let m = new RegExp(`^${ALARM_EN} in (.+)$`).exec(t);
  if (m) return timer(seconds(m[1], "en")); // "wake me in 20 minutes": a one-time alarm after 20 minutes
  m = new RegExp(`^${ALARM_EN} (.+)$`).exec(t);
  if (m) return alarm(clock(m[1], "en"));
  const h = t.replace(/(\d)-(\p{L})/gu, "$1 $2");
  m = /^(?:(?:set|start|make|create)(?: me)?(?: an?| the| my)? )?timer(?: for| of)? (.+)$/.exec(h) ?? /^(?:(?:set|start|make|create)(?: me)?(?: an?| the)? )?(?:an? )?(.+?) timer$/.exec(h);
  return m ? timer(seconds(m[1], "en")) : null;
}
const ALARM_RU = "(?:разбуди(?: меня)?|напомни(?: мне)?|(?:поставь|заведи|установи|включи|сделай|создай)(?: мне)? (?:будильник|напоминание)|будильник|напоминание)";
function inRu(t: string): Cmd | null {
  let m = new RegExp(`^${ALARM_RU} через (.+)$`, "u").exec(t);
  if (m) return timer(seconds(m[1], "ru"));
  m = new RegExp(`^${ALARM_RU} (.+)$`, "u").exec(t);
  if (m) return alarm(clock(m[1], "ru"));
  m = /^(?:(?:поставь|заведи|запусти|установи|включи|сделай)(?: мне)? )?таймер(?: на)? (.+)$/u.exec(t);
  return m ? timer(seconds(m[1], "ru")) : null;
}
function inAz(t: string): Cmd | null {
  let m = /^(?:məni )?(.+?) sonra(?: məni)? oyat$/u.exec(t);
  if (m) return timer(seconds(m[1], "az")); // "20 dəqiqə sonra oyat", "məni 20 dəqiqədən sonra oyat"
  m = /^(?:məni )?(.+?)(?: məni)? oyat$/u.exec(t) ?? /^(?:zəngli saatı?|həyəcan saatı?|oyadıcı) (.+?) (?:qur|quraşdır|qoy)$/u.exec(t) ?? /^(?:zəngli saatı?|həyəcan saatı?|oyadıcı) (?:qur|quraşdır|qoy) (.+)$/u.exec(t) ?? /^(?:mənə )?(.+?) zəng (?:qoy|qur)$/u.exec(t);
  if (m) return alarm(clock(m[1], "az")) ?? (/^\d+ (?:dəq|saat|san)\p{L}*(?: \d+ dəq\p{L}*)?$/u.test(m[1]) ? timer(seconds(m[1], "az")) : null); // "20 dəqiqəyə məni oyat"
  const h = t.replace(/(\d)-(\p{L})/gu, "$1 $2");
  if (/(?<![\p{L}])taymer\p{L}*/u.test(h)) {
    const rest = h.replace(/(?<![\p{L}])taymer\p{L}*/u, " ").replace(/(?<![\p{L}])(?:qur|quraşdır|başlat|qoy)(?![\p{L}])/gu, " ").replace(/\s+/g, " ").trim();
    return timer(seconds(rest, "az"));
  }
  return null;
}

const MUSIC: [MusicAction, RegExp][] = [
  ["pause", /^(?:pause|pause (?:the )?(?:music|song|track|playback|player)|stop (?:the )?(?:music|song|track|playback))$/],
  ["play", /^(?:play|resume|unpause|play (?:the )?(?:music|song|track)|resume (?:the )?(?:music|song|track|playback)|continue (?:the )?music)$/],
  ["next", /^(?:skip|skip (?:this |the |to the next )?(?:song|track)|(?:play )?(?:the )?next (?:song|track))$/],
  ["prev", /^(?:(?:play )?(?:the )?(?:previous|prev|last) (?:song|track)|go back (?:a |one )?(?:song|track))$/],
  ["pause", /^(?:пауза|пауза музыке|поставь (?:музыку )?на паузу|останови (?:музыку|трек|песню)|приостанови музыку|выключи музыку)$/u],
  ["play", /^(?:играй музыку|продолжи музыку|продолжай музыку|включи музыку|возобнови музыку|возобнови воспроизведение|запусти музыку)$/u],
  ["next", /^(?:(?:включи |переключи |пропусти )?следующ\p{L}+ (?:трек|песн\p{L}+|композици\p{L}+)|пропусти (?:трек|песню)|переключи (?:трек|песню))$/u],
  ["prev", /^(?:(?:включи |верни )?предыдущ\p{L}+ (?:трек|песн\p{L}+|композици\p{L}+))$/u],
  ["pause", /^(?:pauza|pauza et|musiqini pauza et|mahnını pauza et|musiqini dayandır|musiqi dayandır|mahnını dayandır|dayandır)$/u],
  ["play", /^(?:musiqini davam et|mahnını davam et|musiqini aç|musiqini başlat|musiqini oxut|mahnını oxut)$/u],
  ["next", /^(?:növbəti mahnı|növbəti trek|sonrakı mahnı|sonrakı trek|mahnını keç|növbəti mahnıya keç)$/u],
  ["prev", /^(?:əvvəlki mahnı|əvvəlki trek|öncəki mahnı|öncəki trek|əvvəlki mahnıya qayıt)$/u],
];

const LEAD = /^(?:(?:hey|hi|ok|okay) )?(?:(?:mimi|мими),? )?(?:(?:please|pls|пожалуйста|zəhmət olmasa),? )?/u;
const TAIL = /,? (?:please|pls|пожалуйста|zəhmət olmasa|mimi|мими)$/u;
const lead = (s: string) => { let t = s.replace(LEAD, ""); for (let i = 0; i < 2 && TAIL.test(t); i++) t = t.replace(TAIL, ""); return t.replace(/^(?:please|пожалуйста),? /u, "").trim(); };
const norm = (l: string) => lead(l.replace(/\u0307/g, "").replace(/[–—]/g, "-").replace(/\s+/g, " ").replace(/[.!,;:]+$/u, "").replace(/^(timer|alarm|будильник|таймер|taymer) ?[:-] ?/u, "$1 ").trim());
export const forms = (text: string): [string, string] | null => {
  const s = text.trim();
  if (!s || s.length > 90 || /[?？]/.test(s)) return null;
  return [norm(s.toLowerCase()), norm(s.toLocaleLowerCase("az"))];
};

/** The command in the text, or null. */
export function parseCommand(text: string): Cmd | null {
  const f = forms(text);
  if (!f) return null;
  const [a, z] = f;
  for (const [action, re] of MUSIC) if (re.test(a) || re.test(z)) return { kind: "music", action };
  return inEn(a) ?? inRu(a) ?? inAz(z);
}

export const todayPassed = (c: { h: number; min: number }, now: number) => { const d = new Date(now); d.setHours(c.h, c.min, 0, 0); return d.getTime() <= now; };

/** The alarm time: today, or tomorrow when the text said so or the time has passed. */
export function alarmAt(c: { h: number; min: number; tomorrow: boolean }, now: number): number {
  const d = new Date(now);
  d.setHours(c.h, c.min, 0, 0);
  if (c.tomorrow) d.setDate(d.getDate() + 1);
  else if (d.getTime() <= now) d.setDate(d.getDate() + 1);
  return d.getTime();
}

/** "Today" / "Tomorrow" / "Tue 17" for an alarm time. */
export function dayOf(at: number, now: number): string {
  const d = new Date(at), n = new Date(now);
  const ahead = Math.round((new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() - new Date(n.getFullYear(), n.getMonth(), n.getDate()).getTime()) / 86_400_000);
  return dayLabel(d, ahead);
}

/** Change on the confirm card (alarms use stepAlarm). A timer: +-5 s under a minute or when it has seconds, +-1 min under 10, else +-5 min; 1 min goes down to 55 s. */
export function bump(c: Cmd, field: "h" | "min", dir: 1 | -1): Cmd {
  if (c.kind === "alarm") { // ponytail: the card uses stepAlarm (it keeps the date); this one only wraps inside the day
    if (field === "h") return { ...c, h: (c.h + dir + 24) % 24 };
    const m = dir > 0 ? (Math.floor(c.min / 5) + 1) * 5 : (Math.ceil(c.min / 5) - 1) * 5;
    return { ...c, min: (m + 60) % 60 };
  }
  if (c.kind === "timer") {
    const t = timerSecs(c);
    if (c.secs || c.minutes === 0 || (c.minutes === 1 && dir < 0)) { // seconds mode: 5 s steps from 5 s on; a whole minute leaves it again
      const n = Math.max(5, t + dir * 5);
      return timerOf(n);
    }
    const step = c.minutes < 10 || (c.minutes === 10 && dir < 0) ? 1 : 5;
    return { kind: "timer", minutes: Math.min(TIMER_MAX, Math.max(1, c.minutes + dir * step)) };
  }
  return c;
}
const timerOf = (n: number): Cmd => ({ kind: "timer", minutes: Math.floor(n / 60), ...(n % 60 ? { secs: n % 60 } : {}) });

/** A card alarm moves by ONE total offset (minutes) from its ORIGINAL time: shown = original + offset; only a time that is no longer ahead gets whole days added. So minus then plus
 * always returns to the original, a "tomorrow" card never falls back to today by itself, and midnight carries (23:00 + 1 h = 00:00 of the next day).
 * ponytail: a minute step snaps to a multiple of 5 (08:02 + 5 = 08:05, then - 5 = 08:00, not 08:02); upgrade: none needed. */
export type AlarmStep = { base: number; off: number };
const at = (s: AlarmStep, now: number) => { const d = new Date(s.base); d.setMinutes(d.getMinutes() + s.off); while (d.getTime() <= now) d.setDate(d.getDate() + 1); return d.getTime(); };
const dayStart = (t: number) => { const d = new Date(t); return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime(); };
export function alarmShown(s: AlarmStep, now: number): { cmd: Cmd; at: number } {
  const t = at(s, now), d = new Date(t);
  return { cmd: { kind: "alarm", h: d.getHours(), min: d.getMinutes(), tomorrow: Math.round((dayStart(t) - dayStart(now)) / 86_400_000) >= 1 }, at: t };
}
/** One step of Change: hour = 60 min, minutes = to the next (or previous) multiple of 5. Returns the new state with the command and the time to show. */
export function stepAlarm(s: AlarmStep, field: "h" | "min", dir: 1 | -1, now: number): AlarmStep & { cmd: Cmd; at: number } {
  const m = new Date(at(s, now)).getMinutes();
  const delta = field === "h" ? dir * 60 : (dir > 0 ? (Math.floor(m / 5) + 1) * 5 : (Math.ceil(m / 5) - 1) * 5) - m;
  const n = { base: s.base, off: s.off + delta };
  return { ...n, ...alarmShown(n, now) };
}
