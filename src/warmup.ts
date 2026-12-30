// Warm-up: the first open of Mimi after the start stalled. A few seconds after the start, while Mimi sits closed, a copy of the menu, Settings, Today and the Kiln scene is drawn once at near-zero opacity.
// What it really warms: fonts and glyphs, the layout and style work of those panels' markup, and the shared classes (.tb, .chip, tiles, SVG icons). It does NOT carry the rules that are keyed to ids
// (#home, #settings, #kiln, #kl-fire gradient, kiln-reward rules): the copy has no ids on purpose, because a second element with the same id would break getElementById, labels and handlers.
// Measured: layout and style of the first open drop (first Settings open 11 to 2.7 ms layout); the GPU raster of id-styled parts is not warmed. Then the copy is removed: no timers, no frames, no idle cost.
// Hidden for screen readers and the keyboard (aria-hidden, inert), never under the mouse (pointer-events: none).
import { S } from "./state";
import "./styles/warm.css";

const DELAY_MS = 6000, LIVE_MS = 900, MAX_TRIES = 4;
let tries = 0;

const calm = () => !S.open && !S.tucked && !S.hovered && (S.mode === "idle" || S.mode === "sleep" || S.mode === "mini");

function run(kilnHtml: () => string) {
  if (!calm()) { if (++tries < MAX_TRIES) setTimeout(() => run(kilnHtml), DELAY_MS); return; } // Mimi is in use: try again later, a few times
  const w = document.createElement("div");
  w.id = "warm";
  w.className = "card";
  w.setAttribute("aria-hidden", "true");
  w.inert = true;
  const isl = document.createElement("div");
  isl.className = "w-isl";
  w.append(isl);
  for (const sel of ["#home", "#settings", "#today"]) { const c = document.querySelector(sel)?.cloneNode(true) as HTMLElement | undefined; if (c) w.append(c); }
  const k = document.createElement("div");
  k.className = "panel";
  k.innerHTML = kilnHtml();
  w.append(k);
  for (const el of w.querySelectorAll("[id]")) el.removeAttribute("id"); // no second element with the same id
  for (const el of w.querySelectorAll("[data-i]")) (el as HTMLElement).style.setProperty("--i", (el as HTMLElement).dataset.i!);
  document.body.append(w);
  setTimeout(() => w.remove(), LIVE_MS);
}

export function init(kilnHtml: () => string) { setTimeout(() => run(kilnHtml), DELAY_MS); }
