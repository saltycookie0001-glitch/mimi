// "Add to Google Calendar" in the alarm edit form: the pure rules (no DOM, no Tauri; bun tests cover them).
import { getBool, setBool } from "./prefs";
import { t, type Key } from "./i18n";
import type { Gs } from "./gcal-util";
import type { Alarm } from "./alarm-util";

const PREF = "gcal_alarm";
/** The last choice of the switch, used for a new alarm. */
export const lastChoice = () => getBool(PREF, false);
export const rememberChoice = (on: boolean) => setBool(PREF, on);

export type GcView = { checked: boolean; disabled: boolean; hint: Key | "" };

/** What the switch shows. Without a Google login it is off and disabled, with a hint; an alarm keeps its own saved state. */
export function gcView(state: Gs, cur: Pick<Alarm, "gcal"> | null, last: boolean): GcView {
  const saved = cur ? !!cur.gcal : last;
  if (state === "on") return { checked: saved, disabled: false, hint: "" };
  return { checked: cur ? !!cur.gcal : false, disabled: true, hint: state === "expired" ? "alarm.gcal_expired" : "alarm.gcal_need" };
}

/** Ask Rust to touch Google after a Save: the switch is on, or the alarm is linked and must be updated or unlinked. */
export const needsSync = (v: GcView, checked: boolean, a: Pick<Alarm, "gcal" | "gcal_id">) => !v.disabled && (checked || !!a.gcal || !!a.gcal_id);

/** The line shown when the alarm saved but Google did not. */
export const failText = (why: string) => t("alarm.gcal_fail", { why });

/** The page's IANA zone (Google needs it for a repeating alarm). */
export const zone = () => { try { return Intl.DateTimeFormat().resolvedOptions().timeZone || ""; } catch { return ""; } };
