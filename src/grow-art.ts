// The clay pieces and the hats as SVG strings (64 x 64 board for pieces, 36 x 20 for hats). Pure: no DOM, tested with bun.
// One entry per id of grow-pieces.json. A locked piece draws with the raw bisque palette (no gloss, no face colour).
const OUT = "rgba(42,29,25,.55)";
type Pal = { a: string; b: string; c: string; d: string; e: string };

const HATS: Record<string, { pal: Pal; draw: (P: Pal) => string }> = {
  beret: { pal: { a: "#D8624A", b: "#A93F2B", c: "#8E3220", d: "#7A4B2E", e: "#F1A58F" }, draw: (P) => `<path d="M3 15.5C2.5 8 10 3.6 19.5 4c9 .4 14 5 12 11.2C25 17.6 10 18.2 3 15.5z" fill="${P.a}" stroke="${OUT}" stroke-width=".8"/><path d="M5 14.2c3 2.8 19 2.8 25 .4-3.5 2.2-21 2.8-25-.4z" fill="${P.b}" opacity=".6"/><ellipse cx="13" cy="8" rx="5.5" ry="2.1" fill="${P.e}" opacity=".55" transform="rotate(-18 13 8)"/><rect x="17.8" y="1.2" width="3.4" height="3.4" rx="1.6" fill="${P.c}" stroke="${OUT}" stroke-width=".7"/>` },
  sprout: { pal: { a: "#A5C45E", b: "#7DA043", c: "#5F7F3A", d: "#7A4B2E", e: "#E4F0B8" }, draw: (P) => `<ellipse cx="18" cy="18.2" rx="7.5" ry="2.2" fill="${P.d}" stroke="${OUT}" stroke-width=".7"/><path d="M18 18c0-4-.6-6.5 0-9.4" stroke="${P.c}" stroke-width="1.7" fill="none" stroke-linecap="round"/><path d="M18 9.4C11.5 9.6 7 6 6.4 1.4 12.6 1.2 17 4.4 18 9.4z" fill="${P.a}" stroke="${OUT}" stroke-width=".7"/><path d="M18 9.2c5.6-1.4 9.6-5.2 11.4-8.4 1.8 5.8-4.2 10-11.4 8.4z" fill="${P.b}" stroke="${OUT}" stroke-width=".7"/><path d="M17 8.2C13 6.4 10.5 4.8 8.4 2.8" stroke="${P.e}" stroke-width=".8" opacity=".75" fill="none"/>` },
  teapot: { pal: { a: "#3F8B96", b: "#2D6670", c: "#E3A13C", d: "#2D6670", e: "#F6E6CF" }, draw: (P) => `<path d="M4 16.2C4.2 8 10.5 4.4 18 4.4s13.8 3.6 14 11.8z" fill="${P.a}" stroke="${OUT}" stroke-width=".8"/><path d="M7 14c.6-4.4 4-7 8-7.8" stroke="${P.e}" stroke-width="1.5" stroke-linecap="round" opacity=".55" fill="none"/><rect x="1.8" y="15.2" width="32.4" height="3.8" rx="1.9" fill="${P.e}" stroke="${OUT}" stroke-width=".8"/><circle cx="18" cy="3.2" r="2.7" fill="${P.c}" stroke="${OUT}" stroke-width=".7"/><circle cx="17.2" cy="2.4" r=".8" fill="#fff" opacity=".75"/>` },
};
const BIS: Pal = { a: "#D9BFA2", b: "#BE9F81", c: "#CDB294", d: "#A98B6D", e: "#EBD9C3" };
const RAW = { a: "#D9BFA2", b: "#BE9F81", c: "#EBD9C3", d: "#A98B6D" };

/** The hat that sits on her plate (the .hat element holds this). */
export const hatSVG = (id: string) => (HATS[id] ? `<svg viewBox="0 0 36 20" aria-hidden="true">${HATS[id].draw(HATS[id].pal)}</svg>` : "");

const HAT_AT: Record<string, string> = { beret: "translate(5 28.5) scale(1.5)", teapot: "translate(5 26.5) scale(1.5)", sprout: "translate(5 26) scale(1.5)" };
const spark = (cx: number, cy: number, r: number) => `<path d="M${cx} ${cy - r}L${cx + r * 0.24} ${cy - r * 0.24}L${cx + r} ${cy}L${cx + r * 0.24} ${cy + r * 0.24}L${cx} ${cy + r}L${cx - r * 0.24} ${cy + r * 0.24}L${cx - r} ${cy}L${cx - r * 0.24} ${cy - r * 0.24}Z" fill="#fff"/>`;
const STAR = "M32 3L40.2 19.7L58.6 22.3L45.3 35.3L48.5 53.7L32 45L15.5 53.7L18.7 35.3L5.4 22.3L23.8 19.7Z";

function inner(id: string, raw: boolean): string {
  const shadow = '<ellipse cx="32" cy="56.2" rx="21" ry="3.4" fill="#000" opacity=".26"/>', o = OUT, R = RAW;
  if (HATS[id]) return shadow + `<g transform="${HAT_AT[id]}">${HATS[id].draw(raw ? BIS : HATS[id].pal)}</g>`;
  if (id === "wink" || id === "starry") {
    const plate = raw ? R.a : "#FBEBDB", dark = raw ? R.d : "#2A1D19", wink = id === "wink";
    const cheeks = raw ? "" : `<ellipse cx="${wink ? 16 : 20}" cy="${wink ? 42 : 38}" rx="4" ry="2.4" fill="#FF7060" opacity=".5"/><ellipse cx="${wink ? 48 : 44}" cy="${wink ? 42 : 38}" rx="4" ry="2.4" fill="#FF7060" opacity=".5"/>`;
    if (wink) return shadow + `<rect x="21" y="50" width="22" height="6" rx="3" fill="${raw ? R.b : "#6A4A3C"}"/><circle cx="32" cy="30" r="22.5" fill="${plate}" stroke="${o}" stroke-width="1.2"/>${raw ? "" : '<ellipse cx="24" cy="19.5" rx="9" ry="4.2" fill="#fff" opacity=".65" transform="rotate(-24 24 19.5)"/>'}${cheeks}<path d="M16.5 33.5c1.2-7.5 10.3-7.5 11.5 0" stroke="${dark}" stroke-width="3.2" fill="none" stroke-linecap="round"/><ellipse cx="41" cy="32" rx="3.8" ry="5.2" fill="${dark}"/>${raw ? "" : '<circle cx="39.8" cy="30" r="1.3" fill="#fff"/>'}`;
    return shadow + `<path d="${STAR}" fill="${o}" stroke="${o}" stroke-width="7" stroke-linejoin="round"/><path d="${STAR}" fill="${plate}" stroke="${plate}" stroke-width="5" stroke-linejoin="round"/>${raw ? "" : '<ellipse cx="24" cy="19" rx="5" ry="2.2" fill="#fff" opacity=".6" transform="rotate(-30 24 19)"/>'}${cheeks}<ellipse cx="26" cy="33" rx="3.2" ry="4.4" fill="${dark}"/><ellipse cx="38" cy="33" rx="3.2" ry="4.4" fill="${dark}"/>${raw ? "" : spark(26, 32, 2.1) + spark(38, 32, 2.1)}`;
  }
  if (id === "celadon") {
    const g = raw ? R.a : "#A4C6B0", g2 = raw ? R.b : "#7FA892", rim = raw ? R.c : "#E9DFCB", crack = raw ? R.d : "#4E7F68";
    return shadow + `<ellipse cx="32" cy="55.5" rx="12" ry="2.8" fill="${raw ? R.b : "#5E8A74"}" stroke="${o}" stroke-width=".8"/><path d="M5.5 28.5H58.5C58.5 45.5 47.5 55 32 55S5.5 45.5 5.5 28.5z" fill="${g}" stroke="${o}" stroke-width="1.2"/><path d="M8 35c3 10 12 16 24 16" stroke="${g2}" stroke-width="3" fill="none" opacity=".7" stroke-linecap="round"/><ellipse cx="32" cy="28.5" rx="26.5" ry="7" fill="${rim}" stroke="${o}" stroke-width="1.2"/><ellipse cx="32" cy="29.5" rx="22" ry="4.8" fill="${g2}"/>${raw ? "" : `<path d="M12 36l5 4M17 40l-1 6M44 37l4 3M48 40l-2 5M31 45l3-3 3 3" stroke="${crack}" stroke-width=".9" fill="none" opacity=".75" stroke-linecap="round"/><ellipse cx="17" cy="35" rx="2.5" ry="6" fill="#fff" opacity=".5" transform="rotate(30 17 35)"/>`}`;
  }
  if (id === "blush") {
    const c1 = raw ? R.a : "#EDB3A7", c2 = raw ? R.b : "#C98376", c3 = raw ? R.c : "#F7CFC5", h = "M45 22c10-1 12 4 11 9s-6 9-13 10";
    return shadow + `<path d="${h}" stroke="${o}" stroke-width="7.5" fill="none" stroke-linecap="round"/><path d="${h}" stroke="${c1}" stroke-width="5" fill="none" stroke-linecap="round"/><path d="M18.5 10c-2.5 16-1.5 34 4 44.5h19c5.5-10.5 6.5-28.5 4-44.5z" fill="${c1}" stroke="${o}" stroke-width="1.2"/><path d="M38 14c2 12 2 28-2 39h6c5.5-10.5 6.5-28.5 4-39z" fill="${c2}" opacity=".4"/><ellipse cx="32" cy="10.5" rx="13.5" ry="4.4" fill="${c3}" stroke="${o}" stroke-width="1.2"/><ellipse cx="32" cy="10.8" rx="10" ry="2.8" fill="${c2}" opacity=".85"/>${raw ? "" : '<path d="M24 17c-1 10-.5 20 2 30" stroke="#fff" opacity=".55" stroke-width="2.2" stroke-linecap="round" fill="none"/>'}`;
  }
  if (id === "honey") {
    const h1 = raw ? R.a : "#EFA73A", h2 = raw ? R.b : "#C97A16", h3 = raw ? R.c : "#F0C77A";
    return shadow + `<path d="M13 27C7 36 9 52 19.5 55.5h25C55 52 57 36 51 27z" fill="${h1}" stroke="${o}" stroke-width="1.2"/><path d="M42 29c5 8 5 18-1 25.5h4C55 52 57 36 51 27z" fill="${h2}" opacity=".45"/><path d="M27 27v10c0 4.5 7 4.5 7 0V27z" fill="${h2}" stroke="${o}" stroke-width=".9"/><rect x="19" y="17" width="26" height="11" rx="4.5" fill="${h3}" stroke="${o}" stroke-width="1.2"/><circle cx="32" cy="14.5" r="3.6" fill="${h2}" stroke="${o}" stroke-width=".9"/>${raw ? "" : '<ellipse cx="18" cy="38" rx="2.5" ry="7" fill="#fff" opacity=".5" transform="rotate(12 18 38)"/>'}`;
  }
  return shadow;
}

/** One clay piece. raw: the bisque look of a piece that is not earned yet. */
export const pieceSVG = (id: string, raw: boolean) => `<svg viewBox="0 0 64 64" aria-hidden="true">${inner(id, raw)}</svg>`;
