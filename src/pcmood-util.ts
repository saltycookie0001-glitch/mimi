// PC moods, DOM-free (bun test): which face Mimi wears for a busy PC, a full RAM or the small hours.
import { t } from "./i18n";
export type Pc = { cpu: number; ram: number; strained: boolean; tired: boolean } | null;

/** Only while Mimi is calm: panels, alarms and the converter keep their own faces. */
export const CALM = ["idle", "sleep", "home", "mini"];

/** 00:00 to 04:59 local time. */
export const lateNight = (d: Date) => d.getHours() < 5;

/** The mood class for a PC state, or "" for none. Busy beats full RAM beats the late hour. */
export function pcMood(mode: string, pc: Pc, d: Date): string {
  if (!CALM.includes(mode)) return "";
  if (pc?.strained) return "m-strained";
  if (pc?.tired) return "m-tired";
  return lateNight(d) ? "m-sleepy" : "";
}

/** The hover text that explains the face. */
export function pcTip(mood: string, pc: Pc): string {
  if (mood === "m-strained") return t("pcmood.busy", { n: pc?.cpu ?? 0 });
  if (mood === "m-tired") return t("pcmood.ram", { n: pc?.ram ?? 0 });
  if (mood === "m-sleepy") return t("pcmood.late");
  return "";
}
