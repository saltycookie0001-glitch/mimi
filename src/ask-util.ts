// Ask Mimi: pure helpers (prompt clean-up, tile rule, panel height, Settings texts). DOM-free so bun can test it.
import { t } from "./i18n";
export type AskState = "ready" | "needs-key" | "off";
export type AskStatus = { state: AskState; host: string };

export const PROMPT_MAX = 600;
export const CHARS_PER_LINE = 52; // a guess for 12.5 px Nunito in the 360 px text column (measured: about 56)
export const MIN_H = 72, WAIT_H = 95, MAX_H = 330;

/** The tile shows only while an endpoint answers. */
export const tileVisible = (s: AskState) => s === "ready";

/** Control characters become spaces; at most 600 characters. */
export const clampPrompt = (s: string) => s.replace(/[\u0000-\u001f\u007f-\u009f]+/g, " ").trim().slice(0, PROMPT_MAX);

export const stateText = (s: AskStatus) => (s.state === "ready" ? t("ask.ready", { host: s.host }) : s.state === "needs-key" ? t("ask.needs_key") : t("ask.unavailable"));

/** True for an address on this PC (the privacy box is not needed there). */
export const isLocalAddress = (a: string) => /^https?:\/\/(localhost|127(\.\d{1,3}){3}|\[::1\])(:\d+)?(\/|$)/i.test(a.trim());

/** The host part of a typed address, for the privacy line. */
export const hostOf = (a: string) => /^https?:\/\/([^/:?#\s]+)/i.exec(a.trim())?.[1].toLowerCase() ?? "";

/** Lines the text takes, with explicit line breaks. */
export const lineCount = (t: string) => t.split("\n").reduce((n, l) => n + Math.max(1, Math.ceil(l.length / CHARS_PER_LINE)), 0);

/** Panel height: input row, the answer (when there is one), and the Copy bar. The answer area scrolls beyond the maximum. */
export function panelHeight(answer: string, waiting: boolean, error: string): number {
  if (waiting) return WAIT_H;
  const text = answer || error;
  if (!text) return MIN_H;
  return Math.min(MAX_H, (answer ? 110 : 78) + lineCount(text) * 17); // an error has no Copy bar
}
