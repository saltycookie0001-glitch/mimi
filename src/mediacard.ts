// The song card: static DOM, text, progress bar.
import { invoke } from "@tauri-apps/api/core";
import { ICON } from "./consts";
import { $, S } from "./state";
import * as seek from "./seek";
import { queueCount } from "./spotify";
import { t } from "./i18n";
import { fmtTrack } from "./time-util";

export const wave = $("#wave");
const cover = $(".cover"), coverImg = document.createElement("img");

// ---- static DOM (icons are constants; media text only goes through textContent) ----
for (const b of document.querySelectorAll<HTMLButtonElement>(".btn[data-act]")) {
  const act = b.dataset.act!;
  b.innerHTML = act === "toggle" ? ICON.pause : ICON[act as "prev" | "next"];
  b.addEventListener("click", () => invoke("media_control", { action: act }));
}
coverImg.alt = "";
cover.innerHTML = ICON.disc;
cover.append(coverImg);
// seek groove (music.css): the fill slides inside a clip, the knob rides a track; both only move with transform
wave.innerHTML = '<span class="gc"><i class="gf"></i></span><span class="gt"><b class="gk"></b></span>';
const card = $("#card");
$("#c-open").addEventListener("click", () => $("#m-spot").click()); // "Open player": the Spotify tile does the same (the player when connected, else the setup)

const fmt = fmtTrack;
export function renderMedia() {
  const media = S.media;
  card.classList.toggle("nap", !media); // nothing plays: the 470 x 96 nap state (music.css)
  if (!media) return;
  $("#c-title").textContent = media.title;
  $("#c-sub").textContent = media.artist || appName(media.app);
  paintInfo();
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
  $("#c-dur").textContent = media.duration ? "-" + fmt(Math.max(0, media.duration - pos)) : "--:--"; // time left
  wave.style.setProperty("--p", (media.duration ? Math.min(1, pos / media.duration) : 0).toFixed(4));
}
setInterval(tick, 500);
/** The source chip in the top bar: "Spotify · 12 up next" (the player, and the Up next count once Spotify has loaded it). A Spotify source makes it a key to the Spotify panel. Only real data. */
function paintInfo() {
  const el = $<HTMLButtonElement>("#c-info"), media = S.media;
  el.replaceChildren();
  el.disabled = true;
  if (!media) return;
  const app = appName(media.app);
  el.append(app);
  const q = queueCount();
  if (q > 0) {
    const [a, b] = t("card.queue_n", { n: "\u0000" }).split("\u0000"); // the count is mono, the words are not
    const n = document.createElement("span");
    n.className = "n"; n.textContent = String(q);
    el.append(" · ", a, n, b);
  }
  el.disabled = app !== "Spotify";
  el.title = el.disabled ? "" : t("home.spotify");
}
$("#c-info").addEventListener("click", () => $("#m-spot").click()); // the Spotify source opens the player (or its setup), like "Open player"
window.addEventListener("mimi-queue", paintInfo);
window.addEventListener("mimi-lang", renderMedia); // the app name ("Browser") is in the language in use

function appName(id: string) {
  const s = id.toLowerCase();
  if (s.includes("spotify")) return "Spotify";
  if (s.includes("chrome") || s.includes("msedge") || s.includes("firefox") || s.includes("opera")) return t("media.browser");
  return id.replace(/\.exe$/i, "").split(/[!._]/)[0] || t("media.media");
}
