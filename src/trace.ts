// ponytail: TEMPORARY diagnostics for the report "Mimi disappears on click" (2026-12-19). Remove this file, its calls and
// src-tauri/src/trace.rs once the cause is found and confirmed. Rust keeps the last 200 lines in
// %LOCALAPPDATA%\com.mimi.island\debug-transitions.log. A line holds modes, flags and pointer coordinates only: no titles, names or text.
import { invoke } from "@tauri-apps/api/core";
import { S } from "./state";

/** "button.mtile", "html", "div#mimi": a tag and one class or id, never text. */
export function describe(t: EventTarget | null): string {
  const el = t instanceof Element ? t : null;
  if (!el) return "-";
  return el.tagName.toLowerCase() + (el.id ? "#" + el.id : el.classList[0] ? "." + el.classList[0] : "");
}

export function trace(kind: string, extra = "") {
  const c = S.lastCur, d = S.drag;
  const line = `${kind} mode=${S.mode} tuck=${+S.tucked} open=${+S.open} hov=${+S.hovered} ign=${+S.ignoring} drag=${d ? d.x + "," + d.y : "-"} cur=${c ? c.x + "," + c.y : "-"} ${extra}`;
  void invoke("dbg_transition", { line }).catch(() => {});
}
