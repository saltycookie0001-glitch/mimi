// Pure helpers of the screenshot shelf (tested with bun).
import { t, tp } from "./i18n";

export const formatCount = (n: number) => (n <= 0 ? t("shelf.empty") : tp("shelf.things", n));

/** Only a JPEG data: URL made by Rust may be shown as a thumbnail. */
export const isThumb = (s: string) => s.startsWith("data:image/jpeg;base64,");

export const NOTE_MAX = 300;
/** A note is one line: control characters become spaces, the ends are trimmed, at most 300 characters. */
export const cleanNote = (s: string) => Array.from(s.replace(/[\u0000-\u001f\u007f]/g, " ").trim()).slice(0, NOTE_MAX).join("");

/** Panel height for the shelf: the 380 px window is the limit, so the notes list scrolls after 6 rows (fewer with pictures). */
export function shelfLayout(shots: number, notes: number) {
  const top = 34 + 38 + 40; // padding, header row, note field
  const mid = shots ? 94 : notes ? 0 : 56; // pictures, nothing (notes only), or the empty hint
  const rows = Math.min(notes, 6);
  const height = Math.min(372, top + mid + (rows ? rows * 30 + 4 : 0));
  return { height, notesMax: Math.max(0, height - top - mid - 4) };
}

export const fileExt = (file: string) => file.split(".").pop()?.toLowerCase() ?? "";

export function ocrMessage(chars: number) {
  return chars <= 0 ? t("shelf.ocr_none") : tp("shelf.ocr_chars", chars);
}

export type Chip = "text" | "jpg" | "pdf" | "open";
/** Which buttons an item gets: pictures can be read and converted, other files only opened. */
export function chipsFor(file: string): Chip[] {
  const e = fileExt(file);
  if (e === "png") return ["text", "jpg", "pdf"];
  if (e === "jpg" || e === "jpeg") return ["text", "pdf"];
  return ["open"];
}
