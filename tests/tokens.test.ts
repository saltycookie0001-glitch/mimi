// Design tokens (src/styles/tokens.css, Kiln Soft): text and accents must be AA on the cocoa body and on clay; the page must work under the strict CSP.
import { expect, test } from "bun:test";
import { existsSync, readFileSync } from "node:fs";
import { SIZE } from "../src/consts";
import { FAMILY } from "../src/eyes-util";

const css = readFileSync(new URL("../src/styles/tokens.css", import.meta.url), "utf8");
const tok = (name: string) => {
  const m = new RegExp("--" + name + ":\\s*(#[0-9A-Fa-f]{6})").exec(css);
  if (!m) throw new Error("token missing: " + name);
  return m[1];
};
const lum = (hex: string) => {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((x) => (x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4));
  return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
};
const ratio = (a: string, b: string) => { const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p); return (x + 0.05) / (y + 0.05); };

test("text and accent tokens are AA on the cocoa body", () => {
  const ink = tok("ink");
  for (const n of ["txt", "dim", "key", "am", "amber", "red", "coral", "bad"]) expect(ratio(tok(n), ink)).toBeGreaterThanOrEqual(4.5);
});

test("cream, dim, key, amber, coral and the error colour are AA on clay cards and raised keys carry cream and dim", () => {
  const clay = tok("clay");
  for (const n of ["txt", "dim", "key", "am", "coral", "bad"]) expect(ratio(tok(n), clay)).toBeGreaterThanOrEqual(4.5);
  for (const n of ["txt", "dim"]) expect(ratio(tok(n), tok("raised"))).toBeGreaterThanOrEqual(4.5);
  expect(ratio(tok("red"), clay)).toBeLessThan(4.5); // red is for LED dots, the alarm panel body and big shapes, not for small text on clay
});

test("every mode accent is AA on the ink body", () => {
  for (const [mode, s] of Object.entries(SIZE)) expect([mode, ratio(s.accent, tok("ink")) >= 4.5]).toEqual([mode, true]);
});

test("amber is the one accent: red for a ringing alarm, brand green only for the Spotify setup", () => {
  const amber = tok("am").toLowerCase();
  for (const [mode, s] of Object.entries(SIZE)) {
    const want = mode === "ring" ? tok("red") : amber;
    expect([mode, s.accent.toLowerCase()]).toEqual([mode, want.toLowerCase()]);
  }
});

test("the style queries that recolour snapAccent output name the real family colours", () => {
  const styles = readFileSync(new URL("../src/styles.css", import.meta.url), "utf8");
  expect(styles).toContain(`style(--accent: ${FAMILY.mint})`);
  expect(styles).toContain(`style(--accent: ${FAMILY.amber})`);
  expect(FAMILY.coral.toLowerCase()).toBe(tok("coral").toLowerCase()); // coral keeps its colour
  // the production minifier lowercases hex colours: a registered colour makes the query compare colours, not text
  expect(css).toMatch(/@property --accent\s*\{\s*syntax:\s*"<color>";\s*inherits:\s*true/);
});

test("the files of the face, strip and music card keep the hard rules: no blur, no backdrop filter, no corner-shape", () => {
  for (const f of ["styles.css", "styles/eyejobs.css", "styles/strip.css", "styles/music.css", "styles/tokens.css", "styles/panels.css", "styles/home.css", "styles/settings.css", "styles/spot.css", "styles/alarm-list.css", "styles/alarm-edit.css", "styles/alarm-ring.css", "styles/volume.css", "styles/seasons.css", "styles/look.css", "styles/kiln.css", "styles/kiln-reward.css"]) {
    const src = readFileSync(new URL("../src/" + f, import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
    expect([f, /blur\(|backdrop-filter|corner-shape/.test(src)]).toEqual([f, false]);
  }
});

test("Fraunces, Figtree and Doto ship with their licence and are declared in tokens.css", () => {
  for (const [file, family] of [["fraunces", "Fraunces"], ["figtree", "Figtree"], ["doto", "Doto"]]) {
    expect(existsSync(new URL(`../src/assets/fonts/${file}-latin-var.woff2`, import.meta.url))).toBe(true);
    expect(css).toContain(`font-family: "${family}"`);
    expect(css).toContain(`${file}-latin-var.woff2`);
    // Azerbaijani letters (ə ğ ı ş ç ö ü İ) need the latin-ext file, or one word would mix two fonts
    expect(existsSync(new URL(`../src/assets/fonts/${file}-latin-ext-var.woff2`, import.meta.url))).toBe(true);
    expect(css).toContain(`${file}-latin-ext-var.woff2`);
  }
  const ofl = readFileSync(new URL("../public/OFL.txt", import.meta.url), "utf8");
  for (const n of ["Fraunces", "Figtree", "Doto", "Nunito"]) expect(ofl).toContain(n);
  expect(css).toMatch(/--sans:\s*Figtree, Nunito/);
  // Russian: the whole locale uses Nunito, never glyph-by-glyph fallback
  expect(css).toMatch(/:lang\(ru\)\s*\{[^}]*--sans:\s*Nunito[^}]*--serif:\s*Nunito/);
  expect(ofl).toContain("latin-ext");
  expect(ofl).toMatch(/cdn\.jsdelivr\.net\/npm\/@fontsource-variable\/fraunces/);
});

test("the font licence ships in the app (public/OFL.txt goes to dist), the bundled fonts load with font-display: block, and index.html has no inline style (CSP style-src 'self')", () => {
  expect(existsSync(new URL("../src/assets/fonts/jetbrains-mono-latin-var.woff2", import.meta.url))).toBe(false); // the unused mono font is gone
  const faces = readFileSync(new URL("../src/styles/tokens.css", import.meta.url), "utf8");
  expect(faces).not.toContain("--mono");
  expect(faces).not.toContain("JetBrains");
  for (const m of faces.matchAll(/@font-face\s*\{[^}]*\}/g)) expect(m[0]).toContain("font-display: block");
  expect(readFileSync(new URL("../public/OFL.txt", import.meta.url), "utf8")).toContain("SIL OPEN FONT LICENSE");
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  expect(html).not.toMatch(/\sstyle="/);
  expect(html).not.toContain("<style");
});
