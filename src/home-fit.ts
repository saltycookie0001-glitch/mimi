// Home header: the greeting chip and the weather give way when the chips next to them need the room (the face sits in the middle, 84 px wide).
// Left half: title chip, status pill. Right half: weather, focus, colour and Settings keys. The title goes first, then the weather.
const top = document.querySelector<HTMLElement>(".home-top")!;
const title = top.querySelector<HTMLElement>("#home-title")!, wx = top.querySelector<HTMLElement>("#home-wx")!, right = top.querySelector<HTMLElement>(".tb-r")!;
const GAP = 8, RGAP = 6;
let want = 0, wxW = 64; // the full title chip and the weather chip, measured when they show
/** A new language has a new title width. */
export const remeasure = () => { want = 0; fit(); };

const shown = (e: Element) => getComputedStyle(e).display !== "none";

/** Call after a chip appears, disappears or changes size (the render hook does). */
export function fit() {
  if (!top.clientWidth) return; // the menu is not shown now; the observer calls again
  const room = top.clientWidth / 2 - 42 - 8;
  const kids = [...top.children].filter((e) => e !== title && e !== right && shown(e));
  const used = kids.reduce((n, e) => n + e.getBoundingClientRect().width + GAP, 0);
  if (!want) { // the full title chip: the text (a Range ignores the box the flex row gave it) plus the moon icon, gap and padding
    const rg = document.createRange();
    rg.selectNodeContents(title.lastElementChild ?? title);
    want = Math.ceil(rg.getBoundingClientRect().width) + 34;
  }
  top.classList.toggle("tight", room - used < want);
  // the right half: keys first; the weather chip stays only when it also fits
  const keys = [...right.children].filter((e) => e !== wx && shown(e));
  const keysW = keys.reduce((n, e) => n + e.getBoundingClientRect().width + RGAP, 0);
  if (!wx.hidden && shown(wx)) wxW = Math.ceil(wx.getBoundingClientRect().width) + RGAP;
  top.classList.toggle("nowx", keysW + wxW > room);
}

new ResizeObserver(fit).observe(top);
// A chip that appears, hides or changes its text also changes what fits.
new MutationObserver(fit).observe(top, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["hidden", "style"] });
