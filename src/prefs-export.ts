// The choices kept in localStorage, sent to Rust (pageprefs.rs writes page-prefs.json for the native Mimi): at start and after each change.
import { invoke } from "@tauri-apps/api/core";
import * as prefs from "./prefs";

const KEYS = ["shelf", "pcmoods", "daily", "sounds", "yawn", "wfx", "glance", "seasons", "breaks", "gcal_meet", "gcal_alarm",
  "lang", "eye", "focuslen", "birthday", "picks", "kiln_n", "bdayshown", "nyshown"].map((k) => "mimi.pref." + k);
type Store = { length: number; key(i: number): string | null; getItem(k: string): string | null };

/** The listed choices as stored; null when the storage cannot be read (then nothing is written). */
export function collect(s: Store | undefined): Record<string, string> | null {
  if (!s) return null;
  try {
    const names = [...KEYS];
    for (let i = 0; i < s.length; i++) {
      const k = s.key(i);
      if (k?.startsWith("mimi.conv.")) names.push(k);
    }
    const out: Record<string, string> = {};
    for (const k of names) {
      const v = s.getItem(k);
      if (v !== null) out[k] = v;
    }
    return out;
  } catch { return null; }
}

let busy = false, again = false;
// One write at a time, always of the newest state: two saves can never finish in the wrong order.
async function save() {
  if (busy) { again = true; return; }
  busy = true;
  do {
    again = false;
    try {
      const all = collect((globalThis as { localStorage?: Store }).localStorage);
      if (all) await invoke("page_prefs_save", { prefs: all });
    } catch { /* the app goes on; the next change tries again */ }
  } while (again);
  busy = false;
}

export function init() {
  prefs.onWrite(() => void save());
  void save();
}
