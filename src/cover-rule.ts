// Tray "Settings...": which panels sit on top of Settings in layout.ts wantedMode and must close first. Pure rule; main.ts does the closing.
export type Cover = "alarms" | "spsetup" | "gcal" | "convert";
export type Open = { ringing: boolean; alarms: boolean; spsetup: boolean; gcal: boolean; convert: boolean };

/** A ringing alarm is never closed (its Stop and Snooze keys stay). */
export function coversToClose(o: Open): Cover[] {
  const out: Cover[] = [];
  if (o.alarms && !o.ringing) out.push("alarms");
  if (o.spsetup) out.push("spsetup");
  if (o.gcal) out.push("gcal");
  if (o.convert) out.push("convert");
  return out;
}
