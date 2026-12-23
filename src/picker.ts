// Colour picker: a chip on the main menu and Ctrl+Alt+C. The chip uses the browser eyedropper (a magnifier
// on any screen); the hotkey, and any place where the eyedropper cannot start, use the native pick in Rust
// (pick.rs: Enter picks, Esc cancels). The colour goes to the clipboard as hex, with a swatch notice.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { showNotice, view } from "./alarm";
import * as prefs from "./prefs";
import { normalizeHex, parseHistory, remember } from "./picker-util";
import { t, te } from "./i18n";
import { tell } from "./tell";

type Dropper = { open(o?: { signal?: AbortSignal }): Promise<{ sRGBHex: string }> };
const EyeDropper = (window as unknown as { EyeDropper?: new () => Dropper }).EyeDropper;

const chip = document.querySelector<HTMLElement>("#home-pick")!;
let eye = false, native = false;
let hooks = { checkHover: () => {}, close: () => {} };

/** True while the browser eyedropper runs: the window must keep catching the mouse (main.ts). */
export const busy = () => eye;

const history = () => parseHistory(prefs.getStr("picks", "[]"));
function tip() {
  const h = history();
  chip.setAttribute("aria-label", h.length ? t("picker.tip_last", { list: h.join(", ") }) : t("picker.tip")); // not a title: a tooltip at the right edge is cut by the window
}

async function done(hex: string) {
  const ok = await invoke("clipboard_write", { text: hex }).then(() => true, () => false);
  prefs.setStr("picks", JSON.stringify(remember(history(), hex)));
  tip();
  // Priority: the owner asked for it, so it also shows while Mimi is tucked.
  tell(t(ok ? "picker.copied" : "picker.not_copied", { hex }), "go", 6000, { swatch: hex }, true);
}

function startNative() {
  native = true;
  showNotice(t("picker.keys"), "go", 62000, { swatch: "#8a8494" });
  invoke("pick_start").catch((e) => {
    native = false;
    showNotice(te(e).slice(0, 44), "soon", 4000);
  });
}

/** fromHotkey: no mouse click, so the browser eyedropper (it needs one) is skipped. */
export async function start(fromHotkey = false) {
  if (eye || native || view() === "ring") return;
  if (!fromHotkey && EyeDropper) {
    eye = true;
    hooks.close(); // the open menu would cover colours near the top of the screen
    hooks.checkHover();
    try {
      const hex = normalizeHex((await new EyeDropper().open()).sRGBHex);
      eye = false; hooks.checkHover();
      if (hex) void done(hex);
      return;
    } catch (e) {
      eye = false; hooks.checkHover();
      if ((e as { name?: string }).name === "AbortError") return; // Esc
    }
  }
  startNative(); // the eyedropper cannot start here: use the native pick
}

export function init(h: typeof hooks) {
  hooks = h;
  tip();
  window.addEventListener("mimi-lang", tip);
  chip.addEventListener("click", () => void start());
  void listen("hotkey-pick", () => void start(true));
  void listen<string>("pick-live", ({ payload }) => {
    const hex = native ? normalizeHex(payload) : null;
    if (hex) showNotice(t("picker.keys_hex", { hex }), "go", 62000, { swatch: hex });
  });
  void listen<string | null>("pick-done", ({ payload }) => {
    native = false;
    const hex = payload ? normalizeHex(payload) : null;
    if (hex) void done(hex);
    else showNotice(t("picker.closed"), "go", 1500);
  });
}
