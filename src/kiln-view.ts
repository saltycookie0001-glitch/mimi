// The Kiln panel: one function per view. They return HTML strings (no inline styles: the CSP blocks them; positions come from data-i / data-n, set as CSS variables by kiln.ts).
// Views: the kiln (idle, firing, reward, quiet day, all earned), Pieces, Mirror. The words come from t() and tp(): no user text goes in here.
import { t, tp, type PluralKey } from "./i18n";
import { pieceSVG } from "./grow-art";
import { DOOR_SVG, KILN_SVG } from "./kiln-art";
import { earned, find, firesText, isWorn, kindName, need, nextPiece, PIECES, pieceName, pips, type Grow, type Piece } from "./grow-util";

export type View = "kiln" | "pieces" | "mirror";
export type Phase = "idle" | "fire" | "reward" | "quiet" | "all";
export type Ctx = {
  g: Grow; phase: Phase; sel: number; pick: string | null; fresh: ReadonlySet<string>; reward: Piece | null; go: boolean;
  startMin: number; streak: number; stars: number;
  hold?: boolean; // the scene is built and paused at its first frame while the island opens (kiln.ts)
};
export type Out = { title: string; right: string; html: string };

const IC = {
  skip: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M5 5.5l8 6.5-8 6.5zM13 5.5l8 6.5-8 6.5z"/></svg>',
  again: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 12a7.5 7.5 0 1 0 2.4-5.5M4.5 4.5v4.2h4.2"/></svg>',
  flame: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M12 2.5c.6 3.4 4.6 5.4 4.6 10a4.6 4.6 0 0 1-9.2 0c0-2 1-3.2 1.9-4.2.3 1.2.9 2 1.6 2.4C10.5 7.6 11 5 12 2.5z"/></svg>',
  star: '<svg viewBox="0 0 24 24" fill="currentColor" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"><path d="M12 3.4l2.5 5.3 5.8.8-4.2 4.1 1 5.8-5.1-2.8-5.1 2.8 1-5.8-4.2-4.1 5.8-.8z"/></svg>',
};
const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);
const chip = (ic: string, text: string, label: string) => `<span class="chip-s ic" role="img" aria-label="${esc(label)}">${ic}${esc(text)}</span>`;
const countChip = (g: Grow) => { const v = { n: earned(g.sessions).length, m: PIECES.length }; return chip(IC.flame, t("grow.count", v), t("grow.count_aria", v)); };
const face = '<div class="kmm"><div class="face-wrap"><div class="face"><div class="eye"></div><div class="eye"></div></div><span class="mouth"></span></div></div><div class="msh"></div>';
const kiln = (cls: string, piece = "") => `<div class="kiln ${cls}">${KILN_SVG}${piece}<i class="lspill"></i>${DOOR_SVG}</div>`;

/** The piece that rises in the kiln: raw clay, and (both) the glazed copy that fades in over it. */
function kp(both: boolean, id: string) {
  const glaze = both ? `<span class="pg">${pieceSVG(id, false)}</span><i class="gt"></i><i class="sp sp1"></i><i class="sp sp2"></i><i class="sp sp3"></i><i class="sp sp4"></i>` : "";
  return `<div class="kp"><div class="kx"><div class="ky"><div class="ks"><span class="pr">${pieceSVG(id, true)}</span>${glaze}</div></div></div></div>`;
}

/** The shelf strip: one slot per piece (the table decides how many), the session number under each. */
function rack(c: Ctx, newId = "") {
  const n = c.g.sessions;
  let h = `<div class="rack${nextPiece(n) ? "" : " earned"}" data-n="${PIECES.length}"><i class="pk"></i>`;
  PIECES.forEach((p, i) => {
    const own = p.at <= n, isNew = p.id === newId, wr = own && isWorn(c.g.worn, p);
    const label = own ? `${pieceName(p.id)}, ${kindName(p.kind)}, ${wr ? t("grow.worn") : t("grow.owned")}` : `${pieceName(p.id)}. ${firesText(need(p, n))}`;
    h += `<button class="rs${wr ? " worn" : ""}${isNew ? " new" : ""}" type="button" data-act="shelf:${i}" data-i="${i}" aria-label="${esc(label)}">`
      + (isNew ? `<span class="g0">${pieceSVG(p.id, true)}</span><span class="g1">${pieceSVG(p.id, false)}</span><i class="ring"></i>` : pieceSVG(p.id, !own))
      + `<span class="no">${p.at}</span></button>`;
  });
  return h + "</div>";
}

function pipsHTML(n: number) {
  const p = pips(n);
  if (!p) return "";
  let h = `<div class="pips" role="img" aria-label="${esc(t("grow.pips_aria", { f: p.done, n: p.total }))}">`;
  for (let i = 0; i < p.total; i++) h += `<i${i < p.done ? ' class="on"' : ""}></i>`;
  return h + "</div>";
}

const key = (act: string, text: string, cls = "k32 k36 am") => `<button class="${cls}" type="button" data-act="${act}">${esc(text)}</button>`;
const streakChip = (c: Ctx) => (c.streak > 0 ? chip(IC.flame, tp("grow.days" as PluralKey, c.streak), tp("focus.streak" as PluralKey, c.streak)) : "");
const startKey = (c: Ctx, cls = "k32 k36 am") => key("start", t("grow.start", { n: c.startMin }), cls);

function rewardView(c: Ctx, p: Piece): Out {
  const go = c.go;
  const skip = `<span class="skw${go ? "" : " done"}"><button class="k32 a1" type="button" data-act="skip" aria-label="${esc(t("grow.skip_aria"))}">${IC.skip}${esc(t("tour.skip"))}</button><button class="k32 a2" type="button" data-act="again" aria-label="${esc(t("grow.again_aria"))}">${IC.again}${esc(t("grow.again"))}</button></span>`;
  const html = `<div class="ar${go ? " go" : ""}${c.hold ? " hold" : ""}">${kiln(go ? "" : "open warm", go ? kp(true, p.id) : "")}${face}`
    + `<div class="rt1"><div class="hd s">${esc(t("grow.break"))}</div><div class="t12 ic">${IC.star}${esc(tp("grow.stars" as PluralKey, c.stars))}</div></div>`
    + `<div class="rt2 rw"><div class="tx"><div class="t12">${esc(t("grow.newpiece"))}</div><div class="hd s">${esc(pieceName(p.id))}</div></div>${key("tryon:" + p.id, t("grow.tryon"))}</div>${rack(c, p.id)}</div>`;
  return { title: t("grow.title"), right: skip, html };
}

function kilnView(c: Ctx): Out {
  if (c.phase === "reward" && c.reward) return rewardView(c, c.reward);
  const n = c.g.sessions, nx = nextPiece(n);
  let top = "", bottom = "", glow = "open warm";
  if (c.phase === "idle" && nx) {
    glow = "warm";
    top = `<div class="rt1"><div class="nx" role="group" aria-label="${esc(pieceName(nx.id))}"><span class="na">${pieceSVG(nx.id, true)}</span>${pipsHTML(n)}</div></div>`;
    bottom = `<div class="rt2">${startKey(c)}${streakChip(c)}</div>`;
  } else if (c.phase === "fire") {
    glow = "hot";
    top = '<div class="rt1"><div class="lwp"><span class="lw" id="kl-led"></span></div></div><div class="bar2" aria-hidden="true"><i></i></div>';
    bottom = `<button class="k32 fin" type="button" data-act="stop">${esc(t("grow.stop"))}</button>`;
  } else {
    const all = c.phase === "all";
    top = `<div class="rt1"><div class="hd">${esc(all ? t("grow.all", { n: PIECES.length }) : t("grow.quiet"))}</div></div>`;
    bottom = `<div class="rt2 q"><div class="tx"><div class="t13">${esc(all ? t("grow.warm") : tp("grow.quiet_sub" as PluralKey, earned(n).length))}</div></div></div>${startKey(c, "k32 k36 am fin q")}`;
  }
  const piece = nx && (c.phase === "idle" || c.phase === "fire") ? kp(false, nx.id) : "";
  return { title: t("grow.title"), right: countChip(c.g), html: `<div class="ar${c.phase === "fire" ? " fire" : ""}">${kiln(glow, piece)}${face}${top}${bottom}${rack(c)}</div>` };
}

// ponytail: the Pieces grid is 4 per row and the bar sits at the bottom, so about 8 pieces fit; more need a second page or a scroll. The Mirror tiles fit 8 too.
function piecesView(c: Ctx): Out {
  const n = c.g.sessions, sel = PIECES[c.sel], own = !!sel && sel.at <= n;
  let rows = "";
  for (let r = 0; r < PIECES.length; r += 4) {
    rows += '<div class="row4"><i class="pk"></i>';
    PIECES.slice(r, r + 4).forEach((p, j) => {
      const i = r + j, o = p.at <= n, wr = o && isWorn(c.g.worn, p);
      const sub = o ? (c.fresh.has(p.id) ? `<span class="nw">${esc(t("grow.new"))}</span>` : esc(wr ? t("grow.worn") : t("grow.owned"))) : esc(t("grow.session", { n: p.at }));
      const label = o ? `${pieceName(p.id)}, ${kindName(p.kind)}, ${wr ? t("grow.worn") : t("grow.owned")}` : `${pieceName(p.id)}, ${kindName(p.kind)}. ${firesText(need(p, n))}`;
      rows += `<button class="cell${o ? "" : " lock"}${i === c.sel ? " on" : ""}" type="button" data-act="sel:${i}" aria-label="${esc(label)}">${pieceSVG(p.id, !o)}<span class="nm t13">${esc(pieceName(p.id))}</span><span class="sb t12">${sub}</span></button>`;
    });
    rows += "</div>";
  }
  const text = sel ? `<span class="t13">${esc(pieceName(sel.id))}</span><span class="t12">${esc(kindName(sel.kind) + ". " + (own ? t("grow.fired", { n: sel.at }) : firesText(need(sel, n))))}</span>`
    : `<span class="t13">${esc(tp("grow.welcome" as PluralKey, earned(n).length))}</span>`; // sel -1: the one-time welcome line after the import
  return { title: t("grow.pieces"), right: countChip(c.g), html: `<div class="ar pcs">${rows}<div class="bar4"><div class="bt">${text}</div>${own ? key("tryon:" + sel.id, t("grow.tryon")) : ""}</div></div>` };
}

function mirrorView(c: Ctx): Out {
  const n = c.g.sessions;
  let tiles = "";
  for (const p of PIECES) {
    const o = p.at <= n, name = pieceName(p.id);
    const label = o ? `${name}, ${kindName(p.kind)}` : `${name}. ${firesText(need(p, n))}`;
    tiles += `<button class="tl${o ? "" : " lock"}${c.pick === p.id && !o ? " pk2" : ""}" type="button" data-act="wear:${p.id}" ${o ? `aria-pressed="${isWorn(c.g.worn, p)}" ` : ""}aria-label="${esc(label)}">${pieceSVG(p.id, !o)}<span class="t13">${esc(name)}</span></button>`;
  }
  const pc = find(c.pick);
  const hint = pc && pc.at > n ? `<span class="t13">${esc(pieceName(pc.id))}</span><span class="t12">${esc(firesText(need(pc, n)))}</span>` : `<span class="t12">${esc(t("grow.hint"))}</span>`;
  return { title: t("grow.mirror"), right: key("toshelf", t("grow.pieces"), "k32"), html: `<div class="ar"><div class="mirror"><i class="gls"></i><i class="gls gls2"></i>${face}</div><div class="tiles">${tiles}</div><div class="hint4">${hint}</div></div>` };
}

export function render(v: View, c: Ctx): Out {
  return v === "pieces" ? piecesView(c) : v === "mirror" ? mirrorView(c) : kilnView(c);
}
