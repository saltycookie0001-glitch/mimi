// Colour picker: pure helpers (hex clean-up, short history). DOM-free so bun can test it.

/** "#rgb", "#rrggbb", "rgb(r, g, b)" or "rgba(r, g, b, a)" to "#RRGGBB", or null. */
export function normalizeHex(s: string): string | null {
  const t = s.trim();
  const h = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(t);
  if (h) {
    const v = h[1].length === 3 ? [...h[1]].map((c) => c + c).join("") : h[1];
    return "#" + v.toUpperCase();
  }
  const m = /^rgba?\(\s*(\d{1,3})\s*[, ]\s*(\d{1,3})\s*[, ]\s*(\d{1,3})\s*(?:[,/]\s*[\d.]+%?\s*)?\)$/i.exec(t);
  if (!m) return null;
  const n = [m[1], m[2], m[3]].map(Number);
  return n.every((v) => v <= 255) ? "#" + n.map((v) => v.toString(16).padStart(2, "0")).join("").toUpperCase() : null;
}

export const HISTORY = 8;

/** The newest colour first, no duplicates, at most 8. */
export const remember = (list: string[], hex: string): string[] => [hex, ...list.filter((c) => c !== hex)].slice(0, HISTORY);

/** Reads the stored list; anything that is not a list of hex colours is dropped. */
export function parseHistory(raw: string): string[] {
  try {
    const v: unknown = JSON.parse(raw);
    return Array.isArray(v) ? v.filter((c): c is string => typeof c === "string" && normalizeHex(c) === c).slice(0, HISTORY) : [];
  } catch { return []; }
}
