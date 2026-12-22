// Connect-calendar dialog rules without the page (bun tests). Rust (calendar/link.rs) is the real gate for every address.
import type { Key } from "./i18n";

export type ProviderKey = "google" | "outlook" | "outlook_work" | "icloud" | "fastmail" | "proton" | "other";

/** Brand names are not translated; "Other" and "Outlook (work)" are (labelKey). */
export const PROVIDERS: { key: ProviderKey; label?: string; labelKey?: Key }[] = [
  { key: "google", label: "Google" },
  { key: "outlook", label: "Outlook" },
  { key: "outlook_work", labelKey: "cl.p_outlook_work" },
  { key: "icloud", label: "iCloud" },
  { key: "fastmail", label: "Fastmail" },
  { key: "proton", label: "Proton" },
  { key: "other", labelKey: "cl.p_other" },
];

const STEPS: Record<string, [Key, Key, Key]> = {
  google: ["cl.google_1", "cl.google_2", "cl.google_3"],
  outlook: ["cl.outlook_1", "cl.outlook_2", "cl.outlook_3"],
  icloud: ["cl.icloud_1", "cl.icloud_2", "cl.icloud_3"],
  fastmail: ["cl.fastmail_1", "cl.fastmail_2", "cl.fastmail_3"],
  proton: ["cl.proton_1", "cl.proton_2", "cl.proton_3"],
  other: ["cl.other_1", "cl.other_2", "cl.other_3"],
};

/** Outlook (work) has the same steps as Outlook. */
export const stepKeys = (p: ProviderKey): [Key, Key, Key] => STEPS[p === "outlook_work" ? "outlook" : p];

const NOTES: Partial<Record<ProviderKey, Key>> = { outlook: "cl.note_outlook", outlook_work: "cl.note_work", icloud: "cl.note_icloud", proton: "cl.note_proton" };
export const noteKey = (p: ProviderKey): Key | null => NOTES[p] ?? null;

/** "Other" has no settings page to open. */
export const canOpen = (p: ProviderKey) => p !== "other";

/** Dialog heights in px (the panel is at most 376 px high). Measured in English and Russian. */
export const PICK_H = 196;
export const STEPS_H = 292;

/** How long ago a calendar was read: a unit and a count, so the page picks the (plural) word. */
export function ago(at: number, now: number): { unit: "never" | "now" | "min" | "hour"; n: number } {
  if (!at) return { unit: "never", n: 0 };
  const m = Math.max(0, Math.floor((now - at) / 60000));
  if (m < 1) return { unit: "now", n: 0 };
  if (m < 60) return { unit: "min", n: m };
  const h = Math.floor(m / 60);
  return { unit: "hour", n: Math.min(h, 99) };
}

/** Whole local days from now to the time (0 = today). */
export function daysAhead(at: number, now: number): number {
  const a = new Date(at), b = new Date(now);
  return Math.round((new Date(a.getFullYear(), a.getMonth(), a.getDate()).getTime() - new Date(b.getFullYear(), b.getMonth(), b.getDate()).getTime()) / 86400000);
}

export type Linked = { name: string; provider: string; count: number; next_title: string | null; next_at: number | null; cleared: boolean };
export type CalInfo = { id: string; name: string; provider: string; masked: string; last_sync: number; ok: boolean };
