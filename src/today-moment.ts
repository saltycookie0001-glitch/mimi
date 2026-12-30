// Today: the Done moment. The data is already saved when this runs: the animation only shows it. A clay tag with the task flies to her face (about 340 ms), she squashes and smiles.
// Web Animations on translate, scale, rotate and opacity only. With reduced motion there is no tag: today.ts only sets the happy eyes for 600 ms.
import { h } from "./today-view";
import { led } from "./led";

export const FLY_MS = 340;
const reduced = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
const layer = () => document.querySelector<HTMLElement>("#td-fly")!;
const faceRect = () => document.querySelector<HTMLElement>("#mimi > .face-wrap")?.getBoundingClientRect();

function makeTag(text: string, time: string | null, small: boolean): HTMLElement {
  const tag = h("div", "ftag" + (small ? " small" : ""), h("i", "hole"), h("span", "tt", text));
  if (time) { const d = h("span", "dt"); led(d, time); tag.append(d); }
  return tag;
}

/** The tag flies from a task (its rectangle) to her face, or back (undo). Returns when it has landed. */
export function fly(from: DOMRect | null | undefined, text: string, time: string | null, small: boolean, back = false): Promise<void> {
  const face = faceRect(), lay = layer();
  if (reduced() || !from || !face || !lay) return Promise.resolve();
  const org = lay.getBoundingClientRect(), tag = makeTag(text, time, small);
  lay.append(tag);
  const w = tag.offsetWidth, hh = tag.offsetHeight;
  const a = { x: from.left - org.left, y: from.top - org.top + (from.height - hh) / 2 }, b = { x: face.left - org.left + face.width / 2 - w / 2, y: face.top - org.top + face.height / 2 - hh / 2 };
  const [s, e] = back ? [b, a] : [a, b];
  // full cream until it lands; clear size until about 75 % of the flight (a little smaller), then it shrinks into her face and goes
  const at = (k: number) => (s.x + (e.x - s.x) * k).toFixed(1) + "px " + (s.y + (e.y - s.y) * k).toFixed(1) + "px";
  const frames: Keyframe[] = back
    ? [{ translate: at(0), scale: "0.3", opacity: 0, offset: 0 }, { translate: at(0.25), scale: "0.9", opacity: 1, offset: 0.25 }, { translate: at(1), scale: "1", opacity: 1, offset: 1 }]
    : [{ translate: at(0), scale: "1", rotate: "0deg", opacity: 1, offset: 0 }, { translate: at(0.75), scale: "0.95", rotate: "-4deg", opacity: 1, offset: 0.75 }, { translate: at(0.94), scale: "0.6", rotate: "-7deg", opacity: 1, offset: 0.94 }, { translate: at(1), scale: "0.3", rotate: "-9deg", opacity: 0, offset: 1 }];
  const anim = tag.animate(frames, { duration: FLY_MS, easing: "cubic-bezier(.4,0,.2,1)", fill: "forwards" });
  return anim.finished.then(() => undefined, () => undefined).finally(() => tag.remove());
}

/** The face squashes (kiln-reward.css .sq) for a moment. */
export function squash() {
  const f = document.querySelector<HTMLElement>("#mimi > .face-wrap");
  if (!f || reduced()) return;
  f.classList.remove("sq");
  void f.offsetWidth;
  f.classList.add("sq");
  setTimeout(() => f.classList.remove("sq"), 600);
}
