// Phone transfer panel (inside the shelf): QR code to send a file to a phone or receive files from it. Rust: shelf/beam.rs.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { $ } from "./state";
import { t, te } from "./i18n";
import { adapterLabel, deskText, ended, firewallHint, isQr, mmss, statusText, type Adapter, type Info, type Status } from "./beam-util";

type Src = { id?: string; path?: string };
let hooks = { say: (_t: string, _ms?: number) => {}, layout: () => {}, pop: () => {} };
let view = false, picking: Adapter[] = [], src: Src = {}, info: Info | null = null, status: Status | null = null, endsAt = 0, startedAt = 0, timer = 0;
const root = $("#shelf"), box = $("#sh-beam"), pickEl = $("#bm-pick"), main = $("#bm-main"), qr = $<HTMLImageElement>("#bm-qr");
const url = $("#bm-url"), what = $("#bm-what"), state = $("#bm-state"), time = $("#bm-time"), desk = $("#bm-desk"), fw = $("#bm-fw"), stopBtn = $("#bm-stop");

export const active = () => view;

const left = () => Math.max(0, (endsAt - Date.now()) / 1000);

export function paint() {
  root.classList.toggle("beam", view);
  box.hidden = !view;
  if (!view) return;
  pickEl.hidden = !picking.length;
  main.hidden = !info || !!picking.length;
  if (picking.length) pickEl.replaceChildren(Object.assign(document.createElement("div"), { className: "t2", textContent: t("beam.pick") }), ...picking.map((a) => {
    const b = document.createElement("button");
    b.className = "chip wide";
    b.textContent = adapterLabel(a);
    b.addEventListener("click", () => void go(a.ip));
    return b;
  }));
  if (!info || !status) return;
  const l = left(), over = ended(status, l);
  if (isQr(info.qr) && qr.src !== info.qr) qr.src = info.qr;
  qr.classList.toggle("off", over);
  what.textContent = info.name ? t("beam.sending", { name: info.name }) : t("beam.receiving");
  state.textContent = statusText(status, l);
  desk.hidden = !!info.name;
  desk.textContent = deskText(status);
  url.textContent = over ? "" : info.url;
  time.textContent = over ? "" : t("beam.closes_in", { time: mmss(l) });
  fw.hidden = over || !firewallHint(status, Date.now() - startedAt);
  stopBtn.textContent = over ? t("beam.close") : t("beam.stop");
}

function show(on: boolean) {
  if (view === on) return paint();
  view = on;
  clearInterval(timer);
  if (on) timer = window.setInterval(paint, 1000);
  paint();
  hooks.layout();
}

async function go(ip: string) {
  try {
    const i = await invoke<Info>("beam_start", { ip, id: src.id ?? null, path: src.path ?? null });
    info = i;
    status = i.status;
    picking = [];
    startedAt = Date.now();
    endsAt = startedAt + i.secs * 1000;
    paint();
  } catch (e) {
    show(false);
    hooks.say(String(e) === "no-wifi" ? t("beam.no_wifi") : te(e).slice(0, 60), 5000);
  }
}

/** Starts a session: send the shelf item or dropped file in `s`, or receive files when `s` is empty. */
export async function begin(s: Src = {}) {
  let list: Adapter[] = [];
  try { list = await invoke<Adapter[]>("beam_adapters"); } catch { /* none */ }
  if (!list.length) return hooks.say(t("beam.no_wifi"), 5000);
  src = s;
  info = status = null;
  show(true);
  if (list.length === 1) return go(list[0].ip);
  picking = list; // several networks: the owner picks the one the phone uses
  paint();
}

/** Stop (or Close): ends the session and goes back to the shelf. */
export function stop() {
  info = status = null;
  picking = [];
  void invoke("beam_stop").catch(() => {});
  show(false);
}

export function init(h: typeof hooks) {
  hooks = h;
  stopBtn.addEventListener("click", stop);
  $("#bm-copy").addEventListener("click", () => info && invoke("clipboard_write", { text: info.url }).then(() => hooks.say(t("beam.link_copied")), () => {}));
  void listen<Status>("beam", ({ payload: p }) => {
    const was = status;
    status = p;
    if (view && (!was || was.state !== p.state || was.n !== p.n)) hooks.pop(); // a finished transfer shows itself even when Mimi is folded
    paint();
  });
  window.addEventListener("mimi-lang", paint);
}
