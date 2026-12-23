/** "17:47" or "05:47 PM" to ["17:47", ""] or ["05:47", "PM"]: the LED shows the time, the day part sits beside it. */
export const splitClock = (text: string): [string, string] => { const m = /^(\d{1,2}[:.]\d{2})\s*(\S.*)?$/.exec(text); return m ? [m[1], m[2] ?? ""] : [text, ""]; };

// LED window text (panels.css .lw). The Doto ":" is a cross, so a colon becomes two round dots. Writes only when the text changed.
export function led(el: HTMLElement, text: string) {
  if (el.dataset.v === text) return;
  el.dataset.v = text;
  el.setAttribute("role", "img"); // the dots are not text for a screen reader: the label says the value (a button around it sets its own label)
  el.setAttribute("aria-label", text);
  if (!text.includes(":")) { el.textContent = text; return; }
  const [a, b] = text.split(":"), cl = document.createElement("i");
  cl.className = "cl";
  cl.append(document.createElement("b"), document.createElement("b"));
  el.replaceChildren(a, cl, b);
}
