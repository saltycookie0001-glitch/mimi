// Pure helpers of the phone transfer (tested with bun).
import { t, tp } from "./i18n";

/** Panel height with the QR code (the 380 px window is the limit). */
export const BEAM_H = 262;
export const FIREWALL_MS = 20_000;

export type Status = { state: "waiting" | "sent" | "closed" | "received"; n: number; seen: boolean; desk: "none" | "ok" | "fail" };
export type Info = { url: string; qr: string; secs: number; name: string; status: Status };
export type Adapter = { ip: string; name: string };

/** Only an SVG data: URL made by Rust may be the QR picture. */
export const isQr = (s: string) => s.startsWith("data:image/svg+xml;base64,");

export function mmss(secs: number) {
  const s = Math.max(0, Math.ceil(secs));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** The session cannot take another phone: sent, closed, or out of time. */
export const ended = (s: Status, left: number) => s.state === "sent" || s.state === "closed" || left <= 0;

export function statusText(s: Status, left: number) {
  if (s.state === "sent") return t("beam.sent");
  if (s.state === "received") return tp("beam.received", s.n);
  if (s.state === "closed" || left <= 0) return t("beam.closed");
  return s.seen ? t("beam.connected") : t("beam.waiting");
}

/** The quiet Desktop line of the receive panel: the result of the last file, or the standing note. */
export const deskText = (s: Status) => (s.desk === "ok" ? t("beam.desk_saved") : s.desk === "fail" ? t("beam.desk_fail") : t("beam.desk_note"));

/** After 20 s with no phone at the link, the Windows Firewall is the likely cause. */
export const firewallHint = (s: Status, sinceMs: number) => s.state === "waiting" && !s.seen && sinceMs >= FIREWALL_MS;

export const adapterLabel = (a: Adapter) => `${a.name} (${a.ip})`;

/** A drop is a file to send only when it has a path. */
export const dropPath = (paths: string[]) => paths.find((p) => p.length > 0) ?? "";
