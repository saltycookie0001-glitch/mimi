// Tray "Settings...": which panels sit on top of Settings in layout.ts wantedMode and must close first. Pure rule; main.ts does the closing.
// The same idea for the update panel and for Ctrl+Alt+N (a note): another section the owner asks for closes the update panel (the download goes on).
export type Cover = "alarms" | "spsetup" | "gcal" | "convert" | "update";
export type Open = { ringing: boolean; alarms: boolean; spsetup: boolean; gcal: boolean; convert: boolean; update?: boolean };

/** A ringing alarm is never closed (its Stop and Snooze keys stay). */
export function coversToClose(o: Open): Cover[] {
  const out: Cover[] = [];
  if (o.alarms && !o.ringing) out.push("alarms");
  if (o.spsetup) out.push("spsetup");
  if (o.gcal) out.push("gcal");
  if (o.convert) out.push("convert");
  if (o.update) out.push("update");
  return out;
}

/** Ctrl+Alt+N: the note field is on the shelf; Settings and the update panel would hide it (layout.ts puts them first), so they close. */
export const coversForNote = (o: { settings: boolean; update: boolean }): ("settings" | "update")[] => [...(o.settings ? (["settings"] as const) : []), ...(o.update ? (["update"] as const) : [])];
