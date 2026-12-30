// Today: the list and its rules (pure, no DOM: tested with bun). The page keeps this working copy; Rust (todo.rs) checks it, rolls the day over and keeps the file.
// A change is final at once (the animations only show it), and every change takes a snapshot first, so Undo is exact.
import { MAX_TITLE, addDays, hhmm, minutesOf, ymd } from "./task-parse";
import type { Parsed } from "./task-parse";

export type Task = { id: string; text: string; date: string; time: string | null; ord: number; carried: boolean; done: string | null };
/** The task a focus session was started for: "run" while it counts down, "ask" when it ended and "Is it done?" waits for an answer. */
export type Bind = { id: string; state: "run" | "ask" };
export type Doc = { v: number; seq: number; day: string; one: string | null; bind: Bind | null; tasks: Task[] };

export const MAX_OPEN = 100; // open tasks; the message says so
export const MAX_DONE = 100; // finished tasks kept for the day
export const UNDO_MAX = 40;
export const DUE_WINDOW = 20; // minutes a task counts as "due now" after its time
export const SNOOZE_MIN = 10; // "10 min later" (alarms keep their own 5)

const p2 = (n: number) => String(n).padStart(2, "0");
export const stamp = (d: Date) => `${ymd(d)}T${hhmm(d)}:${p2(d.getSeconds())}`;
export const emptyDoc = (now = new Date()): Doc => ({ v: 1, seq: 0, day: ymd(now), one: null, bind: null, tasks: [] });

/** What Rust sends, made safe for the page (Rust checks too). Anything unreadable becomes an empty list: the caller shows the message. */
export function cleanDoc(raw: unknown, now = new Date()): Doc {
  const r = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  const d = emptyDoc(now);
  d.seq = Number.isFinite(r.seq) ? Math.max(0, Math.floor(r.seq as number)) : 0;
  d.day = typeof r.day === "string" && /^\d{4}-\d\d-\d\d$/.test(r.day) ? r.day : d.day;
  for (const x of Array.isArray(r.tasks) ? (r.tasks as Record<string, unknown>[]) : []) {
    if (!x || typeof x.id !== "string" || typeof x.text !== "string" || typeof x.date !== "string" || !x.text.trim()) continue;
    d.tasks.push({ id: x.id, text: x.text.slice(0, MAX_TITLE), date: x.date, time: typeof x.time === "string" && /^\d\d:\d\d$/.test(x.time) ? x.time : null,
      ord: Number.isFinite(x.ord) ? (x.ord as number) : 0, carried: x.carried === true, done: typeof x.done === "string" ? x.done : null });
  }
  const open = (id: unknown) => d.tasks.some((t) => t.id === id && !t.done);
  d.one = open(r.one) ? (r.one as string) : null;
  const b = r.bind as Partial<Bind> | null | undefined;
  d.bind = b && open(b.id) && (b.state === "run" || b.state === "ask") ? { id: b.id as string, state: b.state } : null;
  d.seq = Math.max(d.seq, ...d.tasks.map((t) => (Number.isFinite(t.ord) ? t.ord : 0)));
  return d;
}

export const isOpen = (t: Task) => !t.done;
export const find = (d: Doc, id: string | null | undefined) => d.tasks.find((t) => t.id === id);
export const openCount = (d: Doc) => d.tasks.filter(isOpen).length;
const nowMin = (now: Date) => now.getHours() * 60 + now.getMinutes();

/** The time has come (up to DUE_WINDOW minutes ago). After that the task is a normal task again: no "overdue" state exists. */
export function isDue(t: Task, now: Date): boolean {
  if (t.done || !t.time || t.date !== ymd(now)) return false;
  const late = nowMin(now) - minutesOf(t.time);
  return late >= 0 && late <= DUE_WINDOW;
}

/** Today's open tasks in the order of the day: due now, then timed ones by time, then the rest by order (carried tasks are the oldest). A task of an earlier day that Rust has not moved yet counts as today. */
export function queue(d: Doc, now: Date): Task[] {
  const today = ymd(now), rank = (t: Task) => (isDue(t, now) ? 0 : t.time ? 1 : 2);
  return d.tasks.filter((t) => isOpen(t) && t.date <= today)
    .sort((a, b) => rank(a) - rank(b) || (a.time && b.time ? minutesOf(a.time) - minutesOf(b.time) : 0) || a.ord - b.ord);
}
/** Open tasks of later days: by day, time, order. */
export const laterList = (d: Doc, now: Date) => d.tasks.filter((t) => isOpen(t) && t.date > ymd(now)).sort((a, b) => a.date.localeCompare(b.date) || (a.time ?? "99").localeCompare(b.time ?? "99") || a.ord - b.ord);
export const doneList = (d: Doc) => d.tasks.filter((t) => t.done).sort((a, b) => (a.done! < b.done! ? 1 : -1));

/** The one thing: a task with a focus session, then a due task, then the pinned task, then the first of the day. */
export function hero(d: Doc, now: Date): Task | null {
  const q = queue(d, now), bound = d.bind ? find(d, d.bind.id) : undefined;
  return (bound && isOpen(bound) ? bound : null) ?? q.find((t) => isDue(t, now)) ?? q.find((t) => t.id === d.one) ?? q[0] ?? null;
}

// ---- changes: each returns whether something changed; the caller takes the snapshot first ----
export function addTask(d: Doc, p: Pick<Parsed, "text" | "date" | "time">): Task | null {
  if (openCount(d) >= MAX_OPEN) return null;
  d.seq += 1;
  const t: Task = { id: `t${d.seq}`, text: p.text.slice(0, MAX_TITLE), date: p.date, time: p.time, ord: d.seq, carried: false, done: null };
  d.tasks.push(t);
  return t;
}
function release(d: Doc, id: string) {
  if (d.one === id) d.one = null;
  if (d.bind?.id === id) d.bind = null;
}
export function finish(d: Doc, id: string, now: Date): boolean {
  const t = find(d, id);
  if (!t || t.done) return false;
  t.done = stamp(now);
  release(d, id);
  const done = doneList(d);
  for (const old of done.slice(MAX_DONE)) d.tasks = d.tasks.filter((x) => x !== old); // the oldest finished tasks go
  return true;
}
export function unfinish(d: Doc, id: string, now: Date): boolean {
  const t = find(d, id);
  if (!t || !t.done) return false;
  t.done = null;
  if (t.date < ymd(now)) { t.date = ymd(now); t.carried = true; } // finished after midnight for an earlier day: it comes back into today
  return true;
}
/** Later: to the end of today, its time cleared. The only open task of today goes to tomorrow (the end of today would change nothing). */
export function later(d: Doc, id: string, now: Date): "end" | "tomorrow" | null {
  const t = find(d, id);
  if (!t || t.done) return null;
  const only = queue(d, now).length <= 1;
  release(d, id);
  t.time = null;
  if (only) { t.date = ymd(addDays(now, 1)); t.carried = false; return "tomorrow"; }
  t.ord = ++d.seq;
  return "end";
}
export function toTomorrow(d: Doc, id: string, now: Date): boolean {
  const t = find(d, id);
  if (!t || t.done) return false;
  release(d, id);
  t.date = ymd(addDays(now, 1));
  t.time = null;
  t.carried = false;
  return true;
}
/** "10 min later": the time moves on from now. Returns the new time. */
export function snooze(d: Doc, id: string, now: Date, min = SNOOZE_MIN): string | null {
  const t = find(d, id);
  if (!t || t.done || !t.time) return null;
  const at = new Date(now.getTime() + min * 60000);
  t.time = hhmm(at);
  t.date = ymd(at);
  return t.time;
}
export function pin(d: Doc, id: string, now: Date): boolean {
  const t = find(d, id);
  if (!t || t.done || t.date > ymd(now) || d.one === id) return false;
  d.one = id;
  return true;
}
export function remove(d: Doc, id: string): boolean {
  const n = d.tasks.length;
  d.tasks = d.tasks.filter((t) => t.id !== id);
  release(d, id);
  return d.tasks.length !== n;
}
/** Edit: the words may carry a new time or day ("call 5pm"). A time that has passed and no day named rolls to tomorrow, as Add does (the same preview shows it). */
export function edit(d: Doc, id: string, p: Parsed): boolean {
  const t = find(d, id);
  if (!t || (!p.text && !p.hasTime && !p.hasDay)) return false;
  if (p.text) t.text = p.text.slice(0, MAX_TITLE);
  if (p.hasTime) t.time = p.time;
  if (p.hasDay || p.rolled) { t.date = p.date; t.carried = false; } // a past time without a day rolls to tomorrow, as Add does
  return true;
}

// ---- undo ----
export type Snap = { tasks: Task[]; one: string | null; day: string };
export const snapshot = (d: Doc): Snap => ({ tasks: d.tasks.map((t) => ({ ...t })), one: d.one, day: d.day });
export function push(stack: Snap[], s: Snap) { stack.push(s); if (stack.length > UNDO_MAX) stack.shift(); }
/** Puts the last snapshot back (the focus link stays as it is now, unless its task is no longer open). */
export function pop(stack: Snap[], d: Doc): boolean {
  const s = stack.pop();
  if (!s) return false;
  d.tasks = s.tasks;
  d.one = s.one;
  d.day = s.day; // an Undo after midnight brings the old day back too, so Rust rolls the list over again (it is idempotent)
  const b = d.bind && find(d, d.bind.id);
  if (d.bind && (!b || b.done)) d.bind = null;
  return true;
}

/** The See all lists: today (not carried), from yesterday, tomorrow and later, done today. */
export function groups(d: Doc, now: Date) {
  const q = queue(d, now);
  return { today: q.filter((t) => !t.carried), moved: q.filter((t) => t.carried), later: laterList(d, now), done: doneList(d) };
}
