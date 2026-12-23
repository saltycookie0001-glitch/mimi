// Numbers are always set in the mono face. The text goes through textContent only; digit runs get a span.n (tokens.css).
// The parts always join back to the text, spaces included. The box that holds them must stay a block or inline box:
// in a flex or grid box every part becomes an item and the spaces at the part edges vanish ("in 17 min" turns into "in17min").
export const monoParts = (text: string) => text.split(/(\d+)/).filter(Boolean);

export function mono(el: HTMLElement, text: string) {
  el.replaceChildren(...monoParts(text).map((p) => {
    if (!/^\d+$/.test(p)) return document.createTextNode(p);
    const s = document.createElement("span");
    s.className = "n"; s.textContent = p;
    return s;
  }));
}
