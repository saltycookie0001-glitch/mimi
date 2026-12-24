// Ask Mimi: pure helpers (prompt clean-up, tile rule, panel height, Settings texts). DOM-free so bun can test it.
import { t } from "./i18n";
import { cut } from "./ask-chat";
export type AskState = "ready" | "needs-key" | "off";
export type AskStatus = { state: AskState; host: string };

export const PROMPT_MAX = 600;
/** The panel is one fixed card: 470 x 330 (the mockup, variation B). A long answer scrolls inside the card. consts.ts SIZE.ask holds the same numbers (tests/ask.test.ts checks it). */
export const PANEL_W = 470, PANEL_H = 330;

/** The tile shows only while an endpoint answers. */
export const tileVisible = (s: AskState) => s === "ready";

/** Control characters become spaces; at most 600 characters. */
const clean = (s: string) => s.replace(/[\u0000-\u001f\u007f-\u009f]+/g, " ").trim();
export const clampPrompt = (s: string) => cut(clean(s), PROMPT_MAX).trim();

export const stateText = (s: AskStatus) => (s.state === "ready" ? t("ask.ready", { host: s.host }) : s.state === "needs-key" ? t("ask.needs_key") : t("ask.unavailable"));

/** True for an address on this PC (the privacy box is not needed there). */
export const isLocalAddress = (a: string) => /^https?:\/\/(localhost|127(\.\d{1,3}){3}|\[::1\])(:\d+)?(\/|$)/i.test(a.trim());

/** The host part of a typed address, for the privacy line. */
export const hostOf = (a: string) => /^https?:\/\/([^/:?#\s]+)/i.exec(a.trim())?.[1].toLowerCase() ?? "";

/** Should the Ask panel close when the island changes from mode `cur` to `next`? A notice or a ring only covers it: the chat, the typed text and a running
 * answer stay, and Ask comes back after it (main.ts calls ask.resume()). */
export const askCloses = (cur: string, next: string, active: boolean) =>
  active && next !== "ask" && next !== "ring" && next !== "notice" && (cur === "ask" || cur === "ring" || cur === "notice");
