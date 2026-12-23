// The update flow as a small state machine (pure; update-flow.ts does the DOM and the events from Rust, updater.rs).
// idle -> down (download) -> inst (download finished: signature check and installer) -> the app restarts.
// A failure comes from down or inst. "done" is the look after the restart (shown once, whatsnew.ts).
export type UpdState = "idle" | "down" | "inst" | "done" | "fail";
export type FailKind = "network" | "unavailable" | "signature" | "installer" | "other";
export const KINDS: readonly FailKind[] = ["network", "unavailable", "signature", "installer", "other"];

export type Upd = {
  state: UpdState;
  pct: number; // 0..100 (a whole percent)
  unknown: boolean; // the download has no known size
  version: string;
  kind: FailKind;
  detail: string; // the raw error text (Settings only)
  panel: boolean; // the panel is open
  pillHold: boolean; // after a failure or Done, the pill stays for a while (then "expire")
};
export type Ev =
  | { t: "start"; version: string }
  | { t: "progress"; pct: number } // -1: the size is unknown
  | { t: "installing" }
  | { t: "failed"; kind: string; detail: string }
  | { t: "done"; version: string; quiet?: boolean } // quiet: only the pill (Mimi was open)
  | { t: "resume"; state: "down" | "inst" | "fail"; version: string; pct: number; kind: string; detail: string } // a reloaded page joins a download that runs
  | { t: "clear" } // a new check found nothing: the update is gone
  | { t: "open" }
  | { t: "close" }
  | { t: "dismiss" }
  | { t: "expire" };

export const initial = (): Upd => ({ state: "idle", pct: 0, unknown: false, version: "", kind: "other", detail: "", panel: false, pillHold: false });

export const asKind = (k: unknown): FailKind => (KINDS.includes(k as FailKind) ? (k as FailKind) : "other");
const clamp = (n: number) => Math.min(100, Math.max(0, Math.round(n)));

export function step(s: Upd, e: Ev): Upd {
  switch (e.t) {
    case "start": // one download at a time; a failed or finished update can start again
      return s.state === "down" || s.state === "inst" ? { ...s, panel: true } : { ...initial(), state: "down", version: e.version, panel: true };
    case "progress":
      if (s.state !== "down" || !Number.isFinite(e.pct)) return s;
      return e.pct < 0 ? { ...s, unknown: true } : { ...s, unknown: false, pct: Math.max(s.pct, clamp(e.pct)) }; // never back within one attempt (a retry starts again at 0)
    case "installing":
      return s.state === "down" ? { ...s, state: "inst", pct: 100, unknown: false } : s;
    case "failed":
      return s.state === "down" || s.state === "inst" ? { ...s, state: "fail", kind: asKind(e.kind), detail: e.detail, pillHold: true } : s;
    case "done":
      return s.state === "idle" ? { ...initial(), state: "done", version: e.version, panel: !e.quiet, pillHold: !!e.quiet } : s;
    case "resume":
      if (s.state !== "idle") return s;
      return e.state === "fail"
        ? { ...initial(), state: "fail", version: e.version, pct: e.pct < 0 ? 0 : clamp(e.pct), kind: asKind(e.kind), detail: e.detail, pillHold: true }
        : { ...initial(), state: e.state, version: e.version, pct: e.pct < 0 ? 0 : clamp(e.pct), unknown: e.pct < 0 };
    case "clear":
      return s.state === "down" || s.state === "inst" || s.state === "fail" ? initial() : s;
    case "open":
      return s.state === "idle" ? s : { ...s, panel: true };
    case "close": // the download goes on behind the pill; Done keeps a pill for a moment
      return s.state === "idle" ? s : { ...s, panel: false, pillHold: s.state === "done" || s.state === "fail" };
    case "dismiss": // OK on Done
      return s.state === "done" ? initial() : s;
    case "expire": // the hold is over: a failed update keeps its menu dot, a Done look is gone for good
      return s.panel ? s : s.state === "done" ? initial() : s.state === "fail" ? { ...s, pillHold: false } : s;
  }
}

export const running = (s: Upd) => s.state === "down" || s.state === "inst";
/** open: Mimi is open (S.open). The panel shows only on an open island. */
export const panelShown = (s: Upd, open = true) => s.panel && open && s.state !== "idle";
/** The pill: while the update runs and the panel is not shown, and for a while after a failure or Done. */
export const pillShown = (s: Upd, open = true) => !panelShown(s, open) && (running(s) || ((s.state === "fail" || s.state === "done") && s.pillHold));
/** Downloading with no number: unknown size, or the first moment before the first percent. */
export const noNumber = (s: Upd) => s.state === "down" && (s.unknown || s.pct < 1);
/** The text key of a failure. */
export const failKey = (k: FailKind) => "upd.f_" + k;

/** What the Home gear and the Settings card show: the download runs (down), it failed (fail; until Try again or a check that finds nothing), or an update waits (avail). */
export type Gear = "" | "avail" | "down" | "fail";
export const gearState = (s: Upd, waiting: string | null): Gear => (running(s) ? "down" : s.state === "fail" ? "fail" : waiting ? "avail" : "");

/** Where the glaze stands (--v: 100 empty, 0 full). "Starting" is almost empty; half full is only for an unknown size. */
export function bowlLevel(s: Upd): number {
  if (s.state === "down") return s.unknown ? 55 : 100 - Math.max(s.pct, 3);
  return s.state === "fail" ? 30 : 0;
}
/** The Done look after a restart: the panel only on a closed island; an open Mimi (or a tucked one) gets just the pill when it closes. */
export const doneMode = (mimiOpen: boolean, tucked: boolean): "panel" | "pill" => (mimiOpen || tucked ? "pill" : "panel");
