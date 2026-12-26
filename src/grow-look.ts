// Her worn look: tint (plate colour), glaze layer, hat and worn mood on a face plate (.face-wrap). Used for the real face (the pill and the top bar) and for the faces inside the Kiln.
// Hat wins: while an earned hat is worn, #mimi gets .has-hat and the season hat (.deco) is hidden (styles/look.css).
import { hatSVG } from "./grow-art";
import { cleanWorn, find, NONE, type Worn } from "./grow-util";

let worn: Worn = { ...NONE };
export const current = () => worn;

const offTimer = new WeakMap<HTMLElement, number>(); // the 400 ms safety timer of a fading hat: a hat put on again must not be cut by it
const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
/** A hat that is taken off lifts and fades for .22 s, then goes (no animation with reduced motion). */
function fadeHat(hat: HTMLElement) {
  if (reducedMotion()) return hat.remove();
  if (hat.classList.contains("off")) return;
  hat.className = "hat off";
  const gone = () => { if (hat.classList.contains("off")) hat.remove(); }; // put on again meanwhile: it stays
  hat.addEventListener("animationend", gone, { once: true });
  offTimer.set(hat, window.setTimeout(gone, 400));
}
/** The Kiln builds its faces again after a change: a hat that was just taken off is drawn once more and fades there. */
export function ghostHat(plate: Element, id: string) {
  if (reducedMotion() || plate.querySelector(":scope > .hat")) return;
  const hat = document.createElement("i");
  hat.setAttribute("aria-hidden", "true");
  hat.innerHTML = hatSVG(id);
  plate.append(hat);
  fadeHat(hat);
}

/** Dresses one face plate. Idempotent: it only touches what changed. drop: the hat falls on (a hat that was just put on). */
export function paint(plate: Element, w: Worn, drop = false) {
  for (const c of [...plate.classList]) if (/^[tw]-/.test(c)) plate.classList.remove(c);
  if (w.tint) plate.classList.add("t-" + w.tint);
  if (w.mood) plate.classList.add("w-" + w.mood);
  let gl = plate.querySelector(":scope > .gl");
  if (!gl) { gl = document.createElement("i"); gl.setAttribute("aria-hidden", "true"); plate.prepend(gl); }
  gl.className = w.glaze ? "gl g-" + w.glaze : "gl";
  let hat = plate.querySelector<HTMLElement>(":scope > .hat");
  if (!w.hat) { if (hat) fadeHat(hat); return; }
  if (!hat) { hat = document.createElement("i"); hat.setAttribute("aria-hidden", "true"); plate.append(hat); }
  if (hat.dataset.h !== w.hat) { hat.dataset.h = w.hat; hat.innerHTML = hatSVG(w.hat); }
  clearTimeout(offTimer.get(hat)); hat.classList.remove("off");
  hat.className = drop ? "hat drop" : "hat";
}

/** The look of the real face and the has-hat mark. Call after every change of the worn pieces. */
export function apply(next: Worn, dropHat = false) {
  const was = worn.hat;
  worn = cleanWorn(next);
  const mimi = document.querySelector("#mimi");
  const plate = mimi?.querySelector(":scope > .face-wrap");
  mimi?.classList.toggle("has-hat", !!worn.hat);
  if (plate) paint(plate, worn, dropHat && !!worn.hat && worn.hat !== was);
}

/** Is this id a hat? (the mirror drops a hat on her, other pieces only squash her a little) */
export const isHat = (id: string) => find(id)?.kind === "hat";
