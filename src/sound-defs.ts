// Small sounds, as data (pure, tested with bun): a few soft notes each, 60 to 300 ms. WebAudio plays them (sounds.ts).
export type Name = "open" | "close" | "pet" | "done" | "error" | "capture" | "note" | "notice" | "yawn";
/** t: start (s), f: Hz, f2: end Hz (glide), d: length (s), g: loudness 0..1 before the master volume. */
export type Note = { t: number; f: number; f2?: number; d: number; type: "sine" | "triangle"; g: number };

export const MASTER = 0.15;
export const MAX_MS = 400;

const n = (t: number, f: number, d: number, g = 0.6, f2?: number, type: Note["type"] = "sine"): Note => ({ t, f, f2, d, type, g });

export const SOUNDS: Record<Name, Note[]> = {
  open: [n(0, 520, 0.12, 0.5, 780)],
  close: [n(0, 700, 0.12, 0.45, 450)],
  pet: [n(0, 880, 0.08, 0.5, 1180, "triangle"), n(0.1, 1040, 0.09, 0.5, 1400, "triangle")],
  done: [n(0, 523, 0.1), n(0.09, 659, 0.1), n(0.18, 784, 0.14)],
  error: [n(0, 240, 0.1, 0.6, undefined, "triangle"), n(0.13, 200, 0.14, 0.6, undefined, "triangle")],
  capture: [n(0, 1800, 0.04, 0.4, 700, "triangle"), n(0.05, 900, 0.06, 0.3)],
  note: [n(0, 1200, 0.06, 0.4)],
  notice: [n(0, 880, 0.24, 0.35), n(0, 1320, 0.2, 0.2)],
  yawn: [n(0, 420, 0.34, 0.35, 240, "triangle")],
};

export const plan = (name: Name): Note[] => SOUNDS[name];
