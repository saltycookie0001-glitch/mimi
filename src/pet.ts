// Pet Mimi: a click on Mimi, or stroking it (moving the mouse left and right over it),
// makes it happy: smiling eyes, a little squish and floating hearts.
import * as sounds from "./sounds";

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const anchor = $("#anchor"), mimi = $("#mimi");

let petUntil = 0;
let onLayout = () => {};
let lastX = 0, dir = 0, turns: number[] = [];

export function init(layout: () => void) { onLayout = layout; }
export const petting = () => performance.now() < petUntil;

/** `hearts`: false when Mimi is still changing size (the hearts would land in the wrong place). */
export function pet(hearts = true) {
  const again = petting();
  if (hearts) sounds.play("pet");
  petUntil = performance.now() + 1800;
  if (!matchMedia("(prefers-reduced-motion: reduce)").matches) mimi.animate(
    [{ transform: "scale(1,1)" }, { transform: "scale(1.08,.86)" }, { transform: "scale(.96,1.06)" }, { transform: "scale(1,1)" }],
    { duration: 520, easing: "ease-out" },
  );
  if (hearts && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    for (let i = 0; i < (again ? 1 : 3); i++) {
      const h = document.createElement("span");
      h.className = "heart";
      h.textContent = "♥";
      h.style.left = `calc(50% + ${Math.round((Math.random() - 0.5) * 70)}px)`;
      h.style.top = mimi.offsetHeight - 4 + "px";
      h.style.animationDelay = i * 120 + "ms";
      anchor.append(h);
      setTimeout(() => h.remove(), 1500 + i * 120);
    }
  }
  onLayout();
  setTimeout(onLayout, 1850);
}

/** Feed the cursor x while it is over Mimi: 4 quick left-right turns count as a stroke. */
export function stroke(x: number) {
  const dx = x - lastX;
  if (Math.abs(dx) < 6) return;
  lastX = x;
  const d = Math.sign(dx);
  if (d === dir) return;
  dir = d;
  const now = performance.now();
  turns = turns.filter((t) => now - t < 1200);
  turns.push(now);
  if (turns.length >= 4) { turns = []; pet(); }
}
