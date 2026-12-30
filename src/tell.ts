// One way for features to show a notice: queued, and never over a ringing alarm.
// (status.ts has its own older copy of this rule; this one also queues and supports a chip.)
import { showNotice, view, type NoticeExtra, type NoticeStage } from "./alarm";
import * as sounds from "./sounds";

type Entry = { text: string; stage: NoticeStage; ms: number; extra?: NoticeExtra; priority: boolean; since: number; shown?: () => void };
const queue: Entry[] = [];
let quiet = () => false;
let busyUntil = 0, busyPriority = false, timer = 0;

export function init(isQuiet: () => boolean) { quiet = isQuiet; }

/** priority: time-critical (a meeting Join). It replaces a status notice and also shows while Mimi is tucked. */
/** shown: called when the notice really appears (a notice that waits too long is dropped without it). */
export function tell(text: string, stage: NoticeStage, ms = 8000, extra?: NoticeExtra, priority = false, shown?: () => void) {
  const e: Entry = { text, stage, ms, extra, priority, since: Date.now(), shown };
  // A priority notice goes before the ones that wait; other notices keep their order.
  const at = priority ? queue.findIndex((q) => !q.priority) : -1;
  queue.splice(at < 0 ? queue.length : at, 0, e);
  pump();
}

function pump() {
  clearTimeout(timer);
  const e = queue[0];
  if (!e) return;
  if (Date.now() - e.since > 60000) { queue.shift(); return pump(); } // too late to matter
  const v = view(), left = busyUntil - Date.now();
  // A ring always wins. Another notice (ours or not) is waited for, unless this one is time-critical.
  const retry = v === "ring" || (quiet() && !e.priority) ? 3000 : v === "notice" && !e.priority ? (left > 0 ? left + 50 : 3000)
    : e.priority && busyPriority && left > 0 ? left + 50 : 0; // two Joins in one minute: the second waits
  if (retry) { timer = window.setTimeout(pump, retry); return; }
  queue.shift();
  showNotice(e.text, e.stage, e.ms, e.extra);
  if (!e.extra?.silent) sounds.play("notice"); // a task time notice of Today is silent (SPEC: no sound, no siren)
  e.shown?.();
  busyUntil = Date.now() + e.ms;
  busyPriority = e.priority;
  if (queue.length) timer = window.setTimeout(pump, e.ms + 100);
}
