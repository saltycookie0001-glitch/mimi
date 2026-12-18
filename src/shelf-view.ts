// Builds one shelf item (DOM only; file names come from disk, so only textContent is used).
import { t } from "./i18n";
import { chipsFor, fileExt, isThumb, type Chip } from "./shelf-util";

export type Item = { id: string; kind: string; name: string; file: string; pinned: boolean; thumb: string; text?: string };
export type Actions = { chip(id: string, c: Chip): void; pin(id: string, on: boolean): void; del(id: string): void; open(id: string): void; phone(id: string): void; press(id: string, e: PointerEvent): void };

const label = (c: Chip) => t(`shelf.chip_${c}` as const);
const PIN = '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M9 3h6l-1 6 3 3v2h-4v7l-1 1-1-1v-7H7v-2l3-3z"/></svg>';
const X = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>';

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, text = ""): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  e.className = cls;
  if (text) e.textContent = text;
  return e;
}

export type NoteActions = { copy(text: string): void; del(id: string): void };

/** One note row (text only: a note can contain < or &, so never innerHTML). */
export function noteEl(it: Item & { text?: string }, a: NoteActions): HTMLElement {
  const root = el("div", "sh-note");
  root.dataset.id = it.id;
  const txt = el("span", "sh-nt grow", it.text ?? it.name);
  txt.title = it.text ?? it.name;
  const copy = el("button", "chip", t("shelf.copy"));
  copy.addEventListener("click", () => a.copy(it.text ?? it.name));
  const del = el("button", "chip sh-nx", "×");
  del.setAttribute("aria-label", t("shelf.delete_note"));
  del.addEventListener("click", () => a.del(it.id));
  root.append(txt, copy, del);
  return root;
}

export function itemEl(it: Item, a: Actions, busy: boolean): HTMLElement {
  const root = el("div", "sh-item");
  root.dataset.id = it.id;
  const thumb = el("div", "sh-thumb");
  thumb.title = it.name;
  if (isThumb(it.thumb)) {
    const img = el("img", "");
    img.alt = "";
    img.draggable = false;
    img.src = it.thumb;
    thumb.append(img);
  }
  const ext = fileExt(it.file);
  if (ext === "pdf" || (it.kind === "file" && ext)) thumb.append(el("span", "sh-badge", ext.toUpperCase()));
  const pin = el("button", "sh-pin" + (it.pinned ? " on" : ""));
  pin.innerHTML = PIN; // constant icon
  pin.title = it.pinned ? t("shelf.unpin") : t("shelf.pin");
  pin.setAttribute("aria-label", pin.title);
  pin.addEventListener("click", () => a.pin(it.id, !it.pinned));
  const del = el("button", "sh-x");
  del.innerHTML = X;
  del.title = t("shelf.remove");
  del.setAttribute("aria-label", del.title);
  del.addEventListener("click", () => a.del(it.id));
  thumb.append(pin, del);
  if (it.file) {
    const ph = el("button", "chip sh-phone", t("beam.to_phone"));
    ph.addEventListener("click", () => a.phone(it.id));
    thumb.append(ph);
  }
  thumb.addEventListener("pointerdown", (e) => { if (e.button === 0 && !(e.target as Element).closest("button")) a.press(it.id, e); });
  thumb.addEventListener("dblclick", () => a.open(it.id));
  const chips = el("div", "sh-chips");
  for (const c of chipsFor(it.file)) {
    const b = el("button", "chip", busy ? "…" : label(c));
    b.disabled = busy;
    b.addEventListener("click", () => a.chip(it.id, c));
    chips.append(b);
  }
  root.append(thumb, chips);
  return root;
}
