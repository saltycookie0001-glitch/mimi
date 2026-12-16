// Daily hello and music recap, on the notice line (Rust: stats.rs keeps the numbers, only on this PC).
// Rust marks the hello or recap as given only when the notice really showed (stats_ack), so a blocked one comes again.
import { invoke } from "@tauri-apps/api/core";
import * as prefs from "./prefs";
import { tell } from "./tell";
import { t } from "./i18n";
import { greetingLine, recapLine, tileLine, type Top } from "./daily-text";

type Brief = { greet: boolean; yesterday: Top | null; today_total: number };
type Recap = { total: number; top: Top | null };

let total = 0, layout = () => {}, recapAskedAt = -1e9;
const on = () => prefs.getBool("daily", true);
const ack = (what: string) => () => { void invoke("stats_ack", { what }).catch(() => {}); };

/** Small text for the Music tile ("today 1 h 12 min"), or "" when there is little to say. */
export const tile = () => tileLine(total);

export function refresh() {
  invoke<number>("stats_today").then((n) => { if (n !== total) { total = n; layout(); } }, () => {});
}

/** A click on the Music tile while nothing plays: say today's numbers. */
export function showToday() {
  invoke<Recap | null>("stats_recap", { force: true }).then(
    (r) => tell(r ? recapLine(r.total, r.top) : t("daily.none"), "soon", r ? 9000 : 3000),
    () => {},
  );
}

export function init(render: () => void) {
  layout = render;
  refresh();
  setInterval(refresh, 60_000);
  window.addEventListener("mimi-lang", () => layout()); // the tile text is built by layout
  // 5 s after the start: the island has settled (and the voice greeting has begun).
  setTimeout(() => {
    if (!on()) return;
    invoke<Brief>("stats_brief").then((b) => { if (b.greet) tell(greetingLine(new Date().getHours(), b.yesterday), "go", 8000, undefined, false, ack("greet")); }, () => {});
  }, 5000);
  // The day's recap, once, from 21:00 on (Rust answers after 10 minutes of music, until the notice has really shown).
  setInterval(() => {
    if (!on() || new Date().getHours() < 21 || Date.now() - recapAskedAt < 90_000) return; // 90 s: a notice waits at most 60 s
    invoke<Recap | null>("stats_recap", { force: false }).then((r) => {
      if (!r) return;
      recapAskedAt = Date.now();
      tell(recapLine(r.total, r.top), "go", 10000, undefined, false, ack("recap"));
    }, () => {});
  }, 60_000);
}
