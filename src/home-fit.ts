// Home header: the title gives way first. It hides when the chips next to it need its room.
const top = document.querySelector<HTMLElement>(".home-top")!;
const title = top.querySelector<HTMLElement>("#home-title")!;
let want = 0;
/** A new language has a new title width. */
export const remeasure = () => { want = 0; fit(); };

/** Call after a chip appears, disappears or changes size (the render hook does). */
export function fit() {
  if (!top.clientWidth) return; // the menu is not shown now; the observer calls again
  const kids = [...top.children].filter((e) => e !== title && getComputedStyle(e).display !== "none");
  const used = kids.reduce((n, e) => n + e.getBoundingClientRect().width, 0) + 5 * kids.length;
  if (!want) { // the full title, measured once (a Range ignores the box the flex row gave it)
    const rg = document.createRange();
    rg.selectNodeContents(title);
    want = Math.ceil(rg.getBoundingClientRect().width);
  }
  top.classList.toggle("tight", top.clientWidth - used < want);
}

new ResizeObserver(fit).observe(top);
// A chip that appears, hides or changes its text also changes what fits.
new MutationObserver(fit).observe(top, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["hidden", "style"] });
