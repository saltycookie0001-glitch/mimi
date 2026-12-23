// Which panel Mimi shows (wantedMode) and how big the island is for it (sizeOf). main.ts calls both on every render.
import { S } from "./state";
import { SIZE, type Mode } from "./consts";
import * as alarm from "./alarm";
import * as music from "./music";
import * as strip from "./strip";
import * as spotify from "./spotify";
import * as spotmod from "./spotify-mode";
import * as spsetup from "./spotify-setup";
import * as gcal from "./gcal";
import * as settings from "./settings";
import * as sysmon from "./sysmon";
import * as convert from "./convert";
import * as shelf from "./shelf";
import * as tour from "./tour";
import * as ask from "./ask";
import * as homeNext from "./home-next";

export const NO_LYRICS = 28; // the card has no lyric bar (36) but keeps 8 px of bottom padding

export function wantedMode(): Mode {
  const a = alarm.view();
  if (a === "ring") return "ring";
  if (alarm.panelOpen()) return "alarms"; // stays until the owner closes it
  if (a === "notice") return "notice";
  if (S.tucked) return "tucked";
  if (tour.active()) return "tour"; // the first-start tips (a ring, the alarm panel and notices come first)
  const cm = convert.mode();
  if (cm === "gulp" || (cm === "convert" && S.open)) return cm;
  if (cm === "chew" || cm === "ticket") return cm; // before the card: the ticket must fit in the window
  if (S.open && spsetup.active()) return "spsetup";
  if (S.open && gcal.active()) return "gcal";
  if (S.open && settings.active()) return "settings";
  if (S.open && ask.active()) return "ask";
  if (S.open && sysmon.active()) return "sysmon";
  if ((S.open && shelf.active()) || (shelf.popping() && !S.open)) return "shelf"; // a snip pops it open for a few seconds
  if (S.open && spotmod.active()) return "spotify";
  if (S.open && S.showCard) return "card"; // no media: the card shows the 470 x 96 nap state (mediacard.ts, music.css)
  if (music.popping() && S.media) return "card";
  if (S.open) return "home";
  if (strip.kind()) return "mini"; // the live strip: alarm soon, timer, volume, music
  return S.asleep ? "sleep" : "idle";
}

/** Width and height of the island for a mode. menuRows: the tile rows on the main menu. */
export function sizeOf(next: Mode, menuRows: number): { w: number; h: number } {
  const s = SIZE[next];
  if (next === "tucked" && S.hovered) return { w: 96, h: 10 };
  const h = next === "home" ? homeNext.height(menuRows)
    : next === "convert" ? convert.height()
    : next === "settings" ? settings.height()
    : next === "spsetup" ? spsetup.height()
    : next === "shelf" ? shelf.height()
    : next === "ask" ? ask.height()
    : next === "gcal" ? gcal.height()
    : next === "card" && !S.media ? 96
    : next === "card" ? s.h - (music.hasLyrics() ? 0 : NO_LYRICS) + spotify.extraHeight()
    : next === "spotify" ? s.h + spotify.extraHeight()
    : next === "alarms" ? alarm.panelHeight()
    : s.h;
  return { w: s.w, h };
}
