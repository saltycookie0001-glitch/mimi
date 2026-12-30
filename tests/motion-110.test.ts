import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";

const src = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");

test("1: a panel switch is a quick cross: 40 ms, a .12 s fade, one timer that a new switch clears", () => {
  const m = src("src/main.ts");
  expect(m).toMatch(/panelShow\.cancel\(\);[\s\S]{0,120}for \(const \[m, el, display\] of PANELS\)/);
  expect(m).toContain('panelShow.show(el, m === "ring")');
  expect(src("src/panel-show.ts")).toContain("FADE_AFTER_MS = 40");
  expect(src("src/styles.css")).toMatch(/\.panel \{[^}]*transition: opacity \.12s;/);
});

test("2: the warm-up draws once, hidden, and removes itself", () => {
  const w = src("src/warmup.ts");
  expect(w).toContain('aria-hidden');
  expect(w).toContain("w.inert = true");
  expect(w).toMatch(/setTimeout\(\(\) => w\.remove\(\), LIVE_MS\)/);
  expect(src("src/styles/warm.css")).toMatch(/#warm \{[^}]*opacity: \.008;[^}]*pointer-events: none;/);
  expect(src("src/main.ts")).toContain("warmup.init(kiln.warmHtml)");
});

test("3: a hat that is taken off fades; with reduced motion it goes at once", () => {
  const g = src("src/grow-look.ts");
  expect(g).toMatch(/if \(!w\.hat\) \{ if \(hat\) fadeHat\(hat\); return; \}/);
  expect(g).toMatch(/if \(reducedMotion\(\)\) return hat\.remove\(\)/);
  expect(src("src/styles/look.css")).toContain("@keyframes hoff");
  expect(src("src/kiln.ts")).toContain("look.ghostHat(f, hadHat)");
});

test("4: a side that shrinks uses the no-overshoot curve", () => {
  expect(src("src/styles/tokens.css")).toContain("--settle: cubic-bezier(.22, .8, .3, 1)");
  const m = src("src/main.ts");
  expect(m).toMatch(/--ew", size\.w < parseFloat\(mimi\.style\.width\) \? "var\(--settle\)" : "var\(--spring\)"/);
  expect(m).toMatch(/--eh", size\.h < parseFloat\(mimi\.style\.height\) \? "var\(--settle\)" : "var\(--spring\)"/);
  expect(src("src/styles.css")).toMatch(/transition: width \.55s var\(--ew, var\(--spring\)\), height \.55s var\(--eh, var\(--spring\)\)/);
});

test("5: reduced motion stops the island spring, the face loops, the squish, the lyric fade, the pulse, the chew bar and the ticket", () => {
  const css = src("src/styles.css");
  expect(css).toMatch(/prefers-reduced-motion: reduce\) \{ #mimi \{ transition: none; \} \.panel \{ transition: none; \} \}/);
  expect(css).toMatch(/prefers-reduced-motion: reduce\) \{ \.bob, \.m-sleepy \.zz \{ animation: none; \} \}/);
  expect(css).toContain("#mimi.near, #mimi.near::after { animation: none; }");
  expect(css).toMatch(/#ticket\.on \{ animation: none; \}/);
  expect(css).toMatch(/#mimi\.chewing #chew-bar \{ animation: none;/);
  expect(src("src/pet.ts")).toMatch(/if \(!matchMedia\("\(prefers-reduced-motion: reduce\)"\)\.matches\) mimi\.animate/);
  expect(src("src/music.ts")).toMatch(/if \(!matchMedia\("\(prefers-reduced-motion: reduce\)"\)\.matches\) lyricEl\.animate/);
});

test("6: the always-on loops step instead of drawing every refresh", () => {
  expect(src("src/styles.css")).toContain("animation: pulse .6s steps(12) infinite alternate");
  expect(src("src/styles.css")).toContain("animation: bat-shine 1.4s steps(10) infinite");
  expect(src("src/styles/kiln-reward.css")).toContain("animation: flk 3.6s steps(6) infinite");
  expect(src("src/styles/moods.css")).toContain("animation: shiver 1.2s steps(2) infinite");
});

test("7: no size read per frame in fx.ts; chew moves by transform; the yawn mouth scales", () => {
  const f = src("src/fx.ts");
  expect(f).toContain("new ResizeObserver");
  expect(f).not.toContain("contentRect"); // contentRect leaves out the padding: the bitmap was 96 px for a 132 px box (probe: fxProbe in the headless run)
  expect(f).toMatch(/new ResizeObserver\(\(\) => \{ W = mimi\.clientWidth; H = mimi\.clientHeight; \}\)/);
  expect(f.slice(f.indexOf("function fit()"), f.indexOf("function frame")) ).not.toMatch(/clientWidth|clientHeight/);
  expect(src("src/styles.css")).toMatch(/@keyframes chew \{ from \{ transform: translateX\(-100%\) \} to \{ transform: translateX\(263%\) \} \}/);
  expect(src("src/styles/yawn.css")).toMatch(/@keyframes yawn-mouth[^\n]*scaleY\(1\)/);
  expect(src("src/styles/yawn.css").replace(/\/\*.*?\*\//g, "")).not.toMatch(/@keyframes yawn-mouth[^\n]*height:/);
});

test("3b/4/5: yawn reduced keeps the transform; the fade waits for a frame; a hat put on again keeps its safety timer", () => {
  expect(src("src/styles/yawn.css")).toMatch(/\.m-yawn \.mouth \{ animation: none; opacity: 1; transform: translateX\(-50%\) scaleY\(1\); \}/);
  const m = src("src/main.ts");
  expect(m).toContain("panelShow.cancel();");
  expect(src("src/panel-show.ts")).toMatch(/r = s\.raf\(\(\) => \{ t = s\.set\(add, FADE_AFTER_MS\); \}\)/);
  const g = src("src/grow-look.ts");
  expect(g).toContain("offTimer.set(hat, window.setTimeout(gone, 400))");
  expect(g).toContain("clearTimeout(offTimer.get(hat))");
});

test("8: the focus bar moves 1 s linear on a 1 s tick", () => {
  expect(src("src/styles/focus.css")).toContain("transition: transform 1s linear;");
});

test("Today uses the same panel rules as 1.1: in the PANELS list (rAF + 40 ms fade, settle curve) and in the hidden warm-up (ids removed, inert)", () => {
  const m = src("src/main.ts"), w = src("src/warmup.ts");
  expect(m).toMatch(/\["today", \$\("#today"\), "[a-z]+"\]/);
  expect(w).toContain('"#today"');
  expect(w).toContain('removeAttribute("id")');
  expect(w).toContain("w.inert = true");
  expect(src("src/styles.css")).toMatch(/\.panel \{ transition: none; \}/);
});
