// The song card: static DOM, text, progress bar.
import { invoke } from "@tauri-apps/api/core";
import { ICON } from "./consts";
import { $, S } from "./state";
import * as seek from "./seek";
import { t } from "./i18n";

export const wave = $("#wave");
const cover = $(".cover"), coverImg = document.createElement("img");
const BARS = 38;

// ---- static DOM (icons are constants; media text only goes through textContent) ----
for (const b of document.querySelectorAll<HTMLButtonElement>(".btn[data-act]")) {
  const act = b.dataset.act!;
  b.innerHTML = act === "toggle" ? ICON.pause : ICON[act as "prev" | "next"];
  b.addEventListener("click", () => invoke("media_control", { action: act }));
}
coverImg.alt = "";
cover.innerHTML = ICON.disc;
cover.append(coverImg);
for (let i = 0; i < BARS; i++) {
  const bar = document.createElement("i");
  bar.style.height = Math.min(18, 4 + Math.round(Math.abs(Math.sin(i * 0.7) * 9 + Math.sin(i * 1.9) * 5))) + "px";
  wave.appendChild(bar);
}

const fmt = (t: number) => `${Math.floor(t / 60)}:${String(Math.floor(t % 60)).padStart(2, "0")}`;
export function renderMedia() {
  const media = S.media;
  if (!media) return;
  $("#c-title").textContent = media.title;
  $("#c-sub").textContent = media.artist || appName(media.app);
  // Only accept the data: URL the Rust side builds; it never comes from the network.
  const art = media.art.startsWith("data:image/") ? media.art : "";
  if (coverImg.getAttribute("src") !== art) art ? coverImg.setAttribute("src", art) : coverImg.removeAttribute("src");
  cover.classList.toggle("has-art", !!art);
  $('.btn[data-act="toggle"]').innerHTML = media.playing ? ICON.pause : ICON.play;
  tick();
}
/** Players report the position only now and then; this moves it forward between reports. */
export function currentPos() {
  const media = S.media;
  if (!media) return 0;
  return Math.min(media.duration || Infinity, media.position + (media.playing ? (performance.now() - S.mediaAt) / 1000 : 0));
}
export function tick() {
  const media = S.media;
  if (!media) return;
  const pos = seek.preview() ?? currentPos();
  $("#c-pos").textContent = fmt(pos);
  $("#c-dur").textContent = media.duration ? fmt(media.duration) : "--:--";
  const p = media.duration ? pos / media.duration : 0;
  wave.querySelectorAll("i").forEach((b, i) => b.classList.toggle("on", i / BARS < p));
}
setInterval(tick, 500);
window.addEventListener("mimi-lang", renderMedia); // the app name ("Browser") is in the language in use

function appName(id: string) {
  const s = id.toLowerCase();
  if (s.includes("spotify")) return "Spotify";
  if (s.includes("chrome") || s.includes("msedge") || s.includes("firefox") || s.includes("opera")) return t("media.browser");
  return id.replace(/\.exe$/i, "").split(/[!._]/)[0] || t("media.media");
}
