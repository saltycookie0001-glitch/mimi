// Today: draws the list (the one thing, Next, See all) into #td-body. Every text goes in through textContent; icons are built from path data (no markup strings), so a task title can never become markup.
// Clicks are handled by today.ts (data-act, data-id). Pure drawing: no state of its own.
import { t, tp } from "./i18n";
import { led } from "./led";
import { dayName } from "./task-parse";
import { doneList, groups, hero, isDue, isOpen, queue, type Doc, type Task } from "./today-store";
import { fmtCd, leftText, titleSize } from "./today-util";

export type Run = { left: number; len: number };
export type Ctx = { doc: Doc; now: Date; view: "main" | "all"; editId: string | null; newId: string | null; showDone: boolean; run: Run | null; heroIn: boolean; stars: number };
export const VISIBLE = 2; // rows under the one thing: whole rows only; the rest is behind "+N more"

const NS = "http://www.w3.org/2000/svg";
const PATH: Record<string, string> = {
  check: "M5 12.5l4.5 4.5L19 7", plus: "M12 5v14M5 12h14", play: "M7 4v16l13-8z", stop: "M6 6h12v12H6z", pen: "M4 20l1-4L16 5l3 3L8 19z", bin: "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13",
  carry: "M5 12h13M13 7l5 5-5 5", clock: "M12 7v5l3 2M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18z", flame: "M12 3c1 4 5 5 5 10a5 5 0 0 1-10 0c0-2 1-3 2-4 0 2 1 3 2 3 0-3-1-5 1-9z",
  star: "M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 17l-5.4 2.9 1-6.1L3.2 9.5l6.1-.9z", target: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z",
  x: "M6 6l12 12M18 6L6 18", chev: "M9 6l6 6-6 6", list: "M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01",
};
const FILLED = new Set(["play", "stop"]);
export function ico(name: string): SVGElement {
  const s = document.createElementNS(NS, "svg"), p = document.createElementNS(NS, "path");
  s.setAttribute("viewBox", "0 0 24 24");
  s.setAttribute("class", "ico");
  s.setAttribute("aria-hidden", "true");
  if (FILLED.has(name)) s.setAttribute("fill", "currentColor"); else { s.setAttribute("fill", "none"); s.setAttribute("stroke", "currentColor"); s.setAttribute("stroke-width", "2.2"); s.setAttribute("stroke-linecap", "round"); s.setAttribute("stroke-linejoin", "round"); }
  p.setAttribute("d", PATH[name] ?? "");
  s.append(p);
  return s;
}

type Kid = Node | string | null | false | undefined;
export function h(tag: string, cls = "", ...kids: Kid[]): HTMLElement {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  for (const k of kids) if (k) e.append(k);
  return e;
}
const attr = (e: HTMLElement, o: Record<string, string>) => { for (const [k, v] of Object.entries(o)) e.setAttribute(k, v); return e; };
function btn(cls: string, act: string, id: string | null, label: string, ...kids: Kid[]): HTMLElement {
  const b = attr(h("button", cls, ...kids), { type: "button", "data-act": act });
  if (id) b.dataset.id = id;
  if (label) b.setAttribute("aria-label", label);
  return b;
}
const key = (act: string, id: string | null, icon: string | null, label: string, am = false) => btn("k32" + (am ? " am" : ""), act, id, "", icon ? ico(icon) : null, label);
const ib = (act: string, id: string, icon: string, label: string, cls = "") => btn("ib" + (cls ? " " + cls : ""), act, id, label, ico(icon));
const dt = (time: string, f: number) => { const e = h("span", "dt f" + f); led(e, time); return e; };

let cv: CanvasRenderingContext2D | null = null;
const measure = (font: string, s: string) => { cv ??= document.createElement("canvas").getContext("2d"); if (!cv) return 0; cv.font = font; return cv.measureText(s).width; };

function empty(c: Ctx): HTMLElement {
  const dn = doneList(c.doc).length;
  if (dn) {
    const tags = h("span", "tgs");
    for (let i = 0; i < Math.min(dn, 8); i++) tags.append(h("i"));
    return h("div", "hero emp fin", h("h3", "hd", t("today.all_done")), h("p", "t12", t("today.all_done2")), h("div", "wm", tags, h("span", "t12", t("today.with_mimi", { n: dn }))));
  }
  const ex = h("div", "exs");
  for (const n of ["1", "2", "3"]) ex.append(btn("hint", "ex", n, "", ico("plus"), h("b", "", t(("today.ex" + n) as "today.ex1"))));
  return h("div", "hero emp", h("h3", "hd", t("today.empty")), h("p", "t12", t("today.empty2")), ex);
}

function heroCard(c: Ctx, x: Task, solo: boolean): HTMLElement {
  const bind = c.doc.bind?.id === x.id ? c.doc.bind.state : "", ph = bind === "run" && c.run ? "run" : bind === "ask" ? "ask" : "";
  const due = isDue(x, c.now) && !ph, ed = c.editId === x.id, sz = ph === "run" ? "s2" : titleSize(x.text, !!x.time, solo, measure);
  const root = attr(h("div", "hero" + (solo ? " solo" : "") + (due ? " due" : "") + (ph ? " " + ph : "") + (c.heroIn ? " in" : "")), { tabindex: "0", role: "group", "aria-label": t("today.hero"), "data-task": "", "data-id": x.id });
  const small = sz !== "s1" && !ph && !!x.time && !ed, left = leftText(x, c.now);
  let lab: HTMLElement, side: Kid;
  if (ph === "run") { lab = h("span", "lab am", ico("flame"), t("today.focus")); side = h("span", "t12", t("today.f_kiln", { n: Math.round((c.run?.len ?? 0) / 60) })); }
  else if (ph === "ask") { lab = h("span", "lab", t("today.f_up")); side = h("span", "star", ico("star"), t("today.f_star")); }
  else { lab = h("span", "lab", due ? h("i", "dd") : null, t(due ? "today.due" : "today.hero")); side = x.carried ? h("span", "mv", ico("carry"), t("today.moved")) : null; }
  const hl = h("div", "hl", lab, side);
  if (small) hl.append(h("span", "tm2", dt(x.time!, 18), left && h("span", "sub", left)));
  const title = ed ? attr(h("input", "ed"), { type: "text", value: x.text, maxlength: "140", "aria-label": t("today.edit"), "data-id": x.id })
    : ph === "ask" ? h("div", "", h("span", "ask-q", t("today.f_ask")), h("span", "ask-t", x.text)) : h("p", "ttl " + sz, x.text);
  const hm = h("div", "hm", h("div", "tw", title));
  if (ph === "run" && c.run) hm.append(h("span", "tbk", attr(dt(fmtCd(c.run.left), 34), { id: "td-cd" })));
  else if (!ed && !ph && !small && x.time) hm.append(h("span", "tbk", dt(x.time, solo ? 40 : 30), left && h("span", "sub", left)));
  const hb = h("div", "hb");
  if (ed) hb.append(key("save", x.id, "check", t("today.save"), true), key("cancel", x.id, null, t("today.cancel")));
  else {
    hb.append(key("done", x.id, "check", t("today.done"), true));
    if (ph === "run") hb.append(key("stop", null, "stop", t("today.stop")));
    else if (ph === "ask") hb.append(key("notyet", x.id, null, t("today.notyet")));
    else hb.append(key("focus", x.id, "play", t("today.focus")), due ? key("snooze", x.id, "clock", t("today.later10")) : key("later", x.id, "carry", t("today.later")), h("span", "sp"), ib("edit", x.id, "pen", t("today.edit")), ib("del", x.id, "bin", t("today.del"), "del"));
  }
  root.append(h("div", "hc", hl, hm, hb));
  if (ph === "run" && c.run) { const p = h("i", "prog"); p.id = "td-prog"; p.style.setProperty("--p", (1 - c.run.left / Math.max(1, c.run.len)).toFixed(3)); root.append(p); }
  return root;
}

function row(c: Ctx, x: Task, all: boolean): HTMLElement {
  const ed = c.editId === x.id, one = c.doc.one === x.id, fo = c.doc.bind?.state === "run" && c.doc.bind.id === x.id;
  const r = attr(h("div", (all ? "arow" : "crow") + (x.done ? " done" : "") + (one && all ? " one" : "") + (c.newId === x.id ? " new" : "") + (ed ? " edit" : "")), { "data-task": "", "data-id": x.id, tabindex: "0", role: "listitem" });
  const cb = btn("cb", x.done ? "untick" : "done", x.id, x.done ? t("today.untick") : t("today.done"), h("i", "", ico("check")));
  const main = h("div", "main");
  if (ed) main.append(attr(h("input", "ed"), { type: "text", value: x.text, maxlength: "140", "aria-label": t("today.edit"), "data-id": x.id }));
  else { main.append(h("span", "tx", x.text)); if (x.carried && !x.done && !all) main.append(h("span", "mv", ico("carry"), t("today.moved"))); }
  const rt = h("span", "rt", fo ? h("span", "fl", ico("flame")) : null, all && !x.done && x.date > c.doc.day ? h("span", "dn2", dayName(x.date, c.now)) : null, x.time ? dt(x.time, 12) : null);
  const acts = h("span", "rowact");
  if (ed) acts.append(ib("save", x.id, "check", t("today.save")), ib("cancel", x.id, "x", t("today.cancel")));
  else {
    if (!x.done) { acts.append(ib("pin", x.id, "target", t("today.pin"))); if (all) acts.append(ib("focus", x.id, "play", t("today.focus_on"))); acts.append(ib("later", x.id, "carry", t("today.later"))); }
    acts.append(ib("edit", x.id, "pen", t("today.edit")), ib("del", x.id, "bin", t("today.del"), "del"));
  }
  r.append(cb, main, rt, acts);
  return r;
}

function main(c: Ctx): HTMLElement[] {
  const q = queue(c.doc, c.now), one = hero(c.doc, c.now), rest = q.filter((x) => x !== one);
  const out: HTMLElement[] = [one ? heroCard(c, one, !rest.length) : empty(c)];
  if (one && !rest.length) return out;
  if (!one) return out;
  const head = h("div", "nxh", h("span", "t12", t("today.next", { n: rest.length })));
  if (rest.length > VISIBLE) head.append(btn("more", "all", null, "", t("today.more", { n: rest.length - VISIBLE })));
  const list = attr(h("div", "list"), { role: "list" });
  for (const x of rest.slice(0, VISIBLE)) list.append(row(c, x, false));
  out.push(head, list);
  return out;
}

function section(cls: string, title: string, n: number, rows: HTMLElement[], fold?: { open: boolean }): HTMLElement {
  const mk = h("i", "mk " + cls), cnt = h("span", "cnt dt"), st = h("span", "st", title);
  led(cnt, String(n));
  const hd = fold ? attr(h("button", "sec fold", mk, st, cnt, ico("chev")), { type: "button", "data-act": "showdone", "aria-expanded": String(fold.open) }) : h("div", "sec", mk, st, cnt);
  return h("section", "", hd, rows.length ? attr(h("div", "", ...rows), { role: "list" }) : null);
}

function all(c: Ctx): HTMLElement[] {
  const g = groups(c.doc, c.now), rw = (a: Task[]) => a.map((x) => row(c, x, true)), box = h("div", "all");
  if (g.today.length) box.append(section("oat", t("today.g_today"), g.today.length, rw(g.today)));
  if (g.moved.length) box.append(section("sage", t("today.g_moved"), g.moved.length, rw(g.moved)));
  if (g.later.length) box.append(section("blush", t("today.g_later"), g.later.length, rw(g.later)));
  if (g.done.length) box.append(section("dim", t("today.g_done"), g.done.length, c.showDone ? rw(g.done) : [], { open: c.showDone }));
  if (!box.firstChild) box.append(h("div", "emp2 t12", t("today.empty")));
  return [box];
}

/** Draws the body. Returns nothing; the caller restores the focus. */
export function draw(body: HTMLElement, c: Ctx) { body.replaceChildren(...(c.view === "all" ? all(c) : main(c))); }
/** The top bar: the title and the See all / N left chip. */
export function bar(c: Ctx, title: HTMLElement, chip: HTMLButtonElement) {
  const open = c.doc.tasks.filter(isOpen).length, dn = c.doc.tasks.length - open;
  title.textContent = t(c.view === "all" ? "today.all_title" : "today.title");
  chip.replaceChildren();
  chip.hidden = c.view === "main" ? !(open || dn) : !open;
  chip.disabled = c.view === "all";
  if (c.view === "main") chip.append(ico("list"), t(open ? "today.see_n" : "today.see", { n: open }));
  else chip.append(t("today.left", { n: open }));
  chip.setAttribute("aria-label", c.view === "main" ? t("today.see") : tp("today.open_n", open));
}