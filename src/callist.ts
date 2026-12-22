// The connected calendars in Settings: name, service, masked link, last read, Remove. Built with textContent only
// (a calendar's own name comes from the feed). Rust (calendar/watch.rs) deletes the saved link on Remove.
import { invoke } from "@tauri-apps/api/core";
import { t, tp } from "./i18n";
import { PROVIDERS, ago, type CalInfo, type ProviderKey } from "./callink-util";

const brand = (k: string) => { const p = PROVIDERS.find((x) => x.key === k); return p ? (p.label ?? t(p.labelKey!)) : t("cl.p_other"); };

function readText(c: CalInfo): string {
  if (!c.ok) return t("cl.failed");
  const a = ago(c.last_sync, Date.now());
  return a.unit === "never" ? t("cl.never") : a.unit === "now" ? t("cl.now") : tp(a.unit === "min" ? "cl.min" : "cl.hour", a.n);
}

export function renderList(host: HTMLElement, list: CalInfo[], onError: (e: unknown) => void) {
  host.replaceChildren(...list.map((c) => {
    const row = document.createElement("div");
    row.className = "st-row";
    const box = document.createElement("span"), name = document.createElement("span"), sub = document.createElement("small"), rm = document.createElement("button");
    box.className = "grow";
    name.textContent = c.name;
    sub.textContent = `${brand(c.provider as ProviderKey)} · ${c.masked} · ${readText(c)}`;
    rm.className = "chip wide"; rm.textContent = t("cl.remove");
    rm.addEventListener("click", () => { rm.disabled = true; invoke("calink_remove", { id: c.id }).catch((e) => { rm.disabled = false; onError(e); }); });
    box.append(name, sub);
    row.append(box, rm);
    return row;
  }));
}
