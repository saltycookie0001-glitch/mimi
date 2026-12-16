// PC moods: Mimi looks strained when the CPU is busy, tired when the RAM is full, sleepy late at night.
// Rust (pcstate.rs) samples the PC only while the Settings switch is on; this file picks the face (main.ts render()).
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import * as prefs from "./prefs";
import { pcMood, pcTip, type Pc } from "./pcmood-util";

const mimi = document.querySelector("#mimi") as HTMLElement;
let on = prefs.getBool("pcmoods", true), pc: Pc = null, layout = () => {};

/** The mood class for this mode ("" for none); also sets the hover text. Music (a happy face) wins over a PC mood. */
export function mood(mode: string, musicPlaying: boolean): string {
  const m = on && !musicPlaying ? pcMood(mode, pc, new Date()) : "";
  const tip = pcTip(m, pc);
  if (mimi.title !== tip) mimi.title = tip;
  return m;
}

export function init(render: () => void) {
  layout = render;
  void invoke("pc_enable", { on });
  void listen<NonNullable<Pc>>("pc", ({ payload }) => { pc = payload; layout(); });
  invoke<Pc>("pc_now").then((p) => { pc = p; layout(); }, () => {});
  window.addEventListener("mimi-pref", ((e: CustomEvent<{ key: string; on: boolean }>) => {
    if (e.detail.key !== "pcmoods") return;
    on = e.detail.on;
    if (!on) pc = null;
    void invoke("pc_enable", { on });
    layout();
  }) as EventListener);
  window.addEventListener("mimi-lang", () => layout()); // the hover text is set by layout
  setInterval(layout, 5 * 60_000); // the late hour starts and ends by the clock
}
