import type { Key } from "./i18n";
// Eye colours (pure, tested with bun). Mint is the default: the eyes follow Mimi's mood as they always did
// (mint at rest, orange with music...). The others stay the same in every mood, except while an alarm rings.
export type EyeColor = { id: string; name: Key; hex: string };

export const EYE_COLORS: EyeColor[] = [
  { id: "mint", name: "eye.mint", hex: "#7CE8C3" },
  { id: "sky", name: "eye.sky", hex: "#8FB8FF" },
  { id: "rose", name: "eye.rose", hex: "#FF9EC4" },
  { id: "amber", name: "eye.amber", hex: "#FFC861" },
  { id: "lilac", name: "eye.lilac", hex: "#C4A8FF" },
  { id: "white", name: "eye.white", hex: "#F4F1F8" },
];
export const DEFAULT_EYE = "mint";

/** The saved id if it is known, else the default. */
export const eyeId = (v: string) => (EYE_COLORS.some((c) => c.id === v) ? v : DEFAULT_EYE);

/** The colour to force on the eyes, or null for the default (follow the mood). */
export const forced = (id: string): string | null => (eyeId(id) === DEFAULT_EYE ? null : EYE_COLORS.find((c) => c.id === id)!.hex);

/** WCAG contrast ratio of two #rrggbb colours. */
export function contrast(a: string, b: string): number {
  const lum = (h: string) => {
    const [r, g, bl] = [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255).map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [x, y] = [lum(a), lum(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}
