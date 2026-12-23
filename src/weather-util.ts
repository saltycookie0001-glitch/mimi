// Weather glance: pure helpers (icons, labels, the rain-notice rule). DOM-free so bun can test it.
import { t } from "./i18n";
export type Wx = { temp: number; feels: number; code: number; is_day: boolean; rain_in_min: number | null; unit: string; name: string };
export type Kind = "clear" | "partly" | "cloud" | "fog" | "rain" | "snow" | "thunder";

/** The page trusts typed data, but an empty or half-filled object (an old build, a stub) must hide the chip, not show "undefined°". */
export const validWx = (w: unknown): w is Wx => !!w && typeof w === "object" && Number.isFinite((w as Wx).temp) && Number.isFinite((w as Wx).feels) && Number.isFinite((w as Wx).code);

/** WMO weather code to a simple kind. */
export function kindOf(code: number): Kind {
  if (code === 0) return "clear";
  if (code <= 2) return "partly";
  if (code === 3) return "cloud";
  if (code === 45 || code === 48) return "fog";
  if (code >= 95) return "thunder";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "snow";
  return code >= 51 ? "rain" : "cloud";
}

const label = (k: Kind) => t(`wx.${k}` as const);

const CLOUD = "M7 15a4 4 0 0 1 .6-7.95A5.5 5.5 0 0 1 18 9a3.3 3.3 0 0 1-.4 6z";
const SUN = '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4"/>';
const PARTS: Record<Kind, string> = {
  clear: SUN,
  partly: '<circle cx="8" cy="8" r="2.6"/><path d="M8 2.6v1M2.6 8h1M4.2 4.2l.7.7M11.8 4.2l-.7.7"/><path d="M9 20.5a3.5 3.5 0 0 1 .5-6.9 4.8 4.8 0 0 1 9 1.4 3 3 0 0 1-.5 5.5z"/>',
  cloud: '<path d="M7 19a4 4 0 0 1 .6-7.95A5.5 5.5 0 0 1 18 13a3.3 3.3 0 0 1-.4 6z"/>',
  fog: '<path d="M4 9h16M6 13h14M4 17h12"/>',
  rain: '<path d="' + CLOUD + '"/><path d="M8 18.5l-1 2.5M12.5 18.5l-1 2.5M17 18.5l-1 2.5"/>',
  snow: '<path d="' + CLOUD + '"/><path d="M8 19h.01M12 20.5h.01M16 19h.01"/>',
  thunder: '<path d="' + CLOUD + '"/><path d="M12.5 15.5l-2 3h3l-1.5 3"/>',
};
const MOON = '<path d="M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z"/>';

/** Small inline icon (constant markup: it never contains text from the network). */
export function icon(kind: Kind, isDay: boolean): string {
  const body = kind === "clear" && !isDay ? MOON : PARTS[kind];
  return '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">' + body + "</svg>";
}

export const rainText = (min: number) => (min < 5 ? t("wx.rain_soon") : t("wx.rain_in", { n: min }));
export const umbrella = (min: number) => t("wx.umbrella", { text: rainText(min) });

/** The chip's tooltip: plain text only. */
export function tip(w: Wx): string {
  const u = w.unit === "f" ? "F" : "C";
  return t("wx.tip", { label: label(kindOf(w.code)), temp: w.temp, u, feels: w.feels, name: w.name }) + (w.rain_in_min === null ? "" : ". " + rainText(w.rain_in_min));
}

/** Fahrenheit in the US, Liberia and Myanmar; Celsius elsewhere. */
export function unitFor(lang: string): "c" | "f" {
  const m = /[-_]([A-Za-z]{2})\b/.exec(lang);
  return m && ["US", "LR", "MM"].includes(m[1].toUpperCase()) ? "f" : "c";
}

/** One rain notice per rain episode, and at most one every 3 hours. */
export type Episode = { inRain: boolean; lastAt: number };
export const COOLDOWN_MS = 3 * 3600 * 1000;
export function rainEpisode(s: Episode, min: number | null, now: number): { notify: boolean; next: Episode } {
  if (min === null) return { notify: false, next: { ...s, inRain: false } };
  if (s.inRain) return { notify: false, next: s };
  const notify = now - s.lastAt >= COOLDOWN_MS;
  return { notify, next: { inRain: true, lastAt: notify ? now : s.lastAt } };
}
