// The main menu tiles: which show, their words, and a full grid (tiles-util.ts). main.ts calls refresh() on every render.
import { S, $ } from "./state";
import { t } from "./i18n";
import * as daily from "./daily";
import * as spotify from "./spotify";
import { layoutTiles } from "./tiles-util";

const mMusic = $("#m-music"), mSpot = $("#m-spot");

/** Updates the tiles; returns the number of tile rows (the island height depends on it). */
export function refresh(): number {
  mMusic.style.display = S.media || daily.tile() ? "" : "none";
  $("#m-music-sub").textContent = S.media ? t(S.media.playing ? "home.now_playing" : "home.paused") : daily.tile();
  const shown = [...document.querySelectorAll<HTMLElement>(".menu .mtile")].filter((e) => !e.hidden && e.style.display !== "none");
  const lay = layoutTiles(shown.length);
  shown.forEach((e, i) => e.style.setProperty("grid-column", "span " + lay.spans[i])); // full rows: the last row's tiles grow
  mSpot.querySelector("small")!.textContent = spotify.connected() ? t("home.your_player") : t("home.connect");
  return lay.rows;
}
