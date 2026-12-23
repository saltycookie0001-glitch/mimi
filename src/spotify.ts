// Spotify Web API extras for the music card: like, shuffle, repeat, and a panel with
// Up next / Playlists / Devices. Basic play/pause/skip stays on the Windows media session.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, te, tp, type Key } from "./i18n";

type Status = { configured: boolean; connected: boolean };
type Img = { url: string }[] | undefined;
type Tab = "queue" | "playlists" | "devices";

const ICON = {
  heart: '<svg viewBox="0 0 24 24"><path d="M12 20s-7-4.4-7-10a4 4 0 0 1 7-2.6A4 4 0 0 1 19 10c0 5.6-7 10-7 10z"/></svg>',
  shuffle: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 7h3l10 10h3M4 17h3l3-3M14 10l3-3h3M18 5l2 2-2 2M18 15l2 2-2 2"/></svg>',
  repeat: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M5 11V9a2 2 0 0 1 2-2h11l-3-3M19 13v2a2 2 0 0 1-2 2H6l3 3"/></svg>',
  list: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 6h16M4 12h16M4 18h10"/></svg>',
};

const $ = <T extends HTMLElement>(s: string) => document.querySelector(s) as T;
const row = $("#sp-row"), panel = $("#sp-panel"), list = $("#sp-list"), msg = $("#sp-msg");
const like = $("#sp-like"), shuffle = $("#sp-shuffle"), repeat = $("#sp-repeat"), more = $("#sp-more"), connectBtn = $("#sp-connect");

let status: Status = { configured: false, connected: false };
let queueN = 0; // length of the last loaded Up next list (0 = not loaded or empty)
/** Songs in the last loaded queue, for the info line of the card. */
export const queueCount = () => (status.connected ? queueN : 0);
let isSpotify = false, trackKey = "", open = false, tab: Tab = "queue";
let media: { title: string; app: string } | null = null, webMatch = false;
// The Spotify mod (spotify-mode.ts) shows the row in its own panel: no media match needed then.
let forced = false;
// Where the row and the list live on the music card (the key pad grid and the card itself).
const homeRow = { parent: row.parentElement!, next: row.nextSibling }, homePanel = { parent: panel.parentElement!, next: panel.nextSibling };
const cardEl = document.querySelector("#card");
const fromApp = () => !!media && media.app.toLowerCase().includes("spotify");
let player = { uri: "", liked: false, shuffle: false, repeat: "off" };
let onLayout = () => {};
let refreshTimer = 0, msgTimer = 0;
// Each click and each list load gets a number; a reply that is older than the newest one is dropped.
let clickSeq = 0, loadSeq = 0;

const api = <T = any>(method: string, path: string, body?: unknown) => invoke<T>("spotify_api", { method, path, body });
const enc = encodeURIComponent;

function say(text: string) {
  msg.textContent = text;
  clearTimeout(msgTimer);
  msgTimer = window.setTimeout(() => (msg.textContent = ""), 3500);
}
const fail = (e: unknown) => say(te(e).slice(0, 80));
// Spotify names its device types in English; these are the common ones.
const DEVICE: Record<string, Key> = { Computer: "sp.dev_computer", Smartphone: "sp.dev_phone", Speaker: "sp.dev_speaker", Tablet: "sp.dev_tablet", TV: "sp.dev_tv" };

/** The Up next panel: 6 gap, 28 tabs, 2 whole rows of 36, 8 bottom padding (music.css, spot.css; the list snaps to whole rows). */
export const PANEL_H = 6 + 28 + 72 + 8;

/** Extra card height the Spotify parts need, for the size code (layout.ts). */
export function extraHeight() {
  if (!isSpotify) return 0;
  return (forced ? 34 : 0) + (open && status.connected ? PANEL_H : 0); // 34: the key row of the Spotify mod; the card keeps its keys in its own rows
}

function paint() {
  for (const b of document.querySelectorAll<HTMLElement>("#home .spot-open, #card .spot-open")) b.style.display = status.connected ? "" : "none";
  row.style.display = isSpotify ? "flex" : "none";
  row.dataset.on = isSpotify ? "1" : ""; // music.css: on the card the row is part of the key pad grid
  cardEl?.classList.toggle("k6", !forced && isSpotify && status.connected); // two rows of keys
  cardEl?.classList.toggle("kc", !forced && isSpotify && !status.connected); // the Connect key sits in the top bar in place of the source chip
  for (const el of [like, shuffle, repeat, more]) el.style.display = status.connected ? "" : "none";
  connectBtn.style.display = status.connected ? "none" : "";
  like.classList.toggle("on", player.liked);
  shuffle.classList.toggle("on", player.shuffle);
  repeat.classList.toggle("on", player.repeat !== "off");
  repeat.dataset.one = player.repeat === "track" ? "1" : "";
  more.classList.toggle("on", open);
  panel.style.display = open && status.connected && isSpotify ? "block" : "none";
  for (const b of panel.querySelectorAll<HTMLButtonElement>("[data-tab]")) b.classList.toggle("on", b.dataset.tab === tab);
  onLayout();
}

// The web player (open.spotify.com) reports the browser as the media app, so for other apps
// Mimi asks Spotify what plays now and compares the track name with the media title.
const norm = (s: unknown) => String(s ?? "").toLowerCase().trim();
const sameTrack = (a: unknown, b: unknown) => { const x = norm(a), y = norm(b); return !!x && !!y && (x === y || (Math.min(x.length, y.length) >= 8 && (x.startsWith(y) || y.startsWith(x)))); };

async function refresh() {
  if (!status.connected || (!media && !forced)) return;
  const seq = clickSeq;
  try {
    const p = await api("GET", "/me/player");
    if (!fromApp() && !forced) {
      // Only this PC's web player: the same song playing on a phone must not get the buttons.
      const here = !!p?.device?.is_active && p?.device?.type === "Computer";
      const match = here && sameTrack(p?.item?.name, media?.title);
      if (match !== webMatch) { webMatch = match; isSpotify = forced || fromApp() || webMatch; paint(); }
      if (!webMatch) return;
    }
    const uri = p?.item?.type === "track" ? String(p.item.uri) : "";
    const liked = uri ? !!(await api<boolean[]>("GET", `/me/library/contains?uris=${enc(uri)}`))?.[0] : false;
    if (seq !== clickSeq) return; // the owner clicked while this was loading: keep the click
    player = { uri, liked, shuffle: !!p?.shuffle_state, repeat: p?.repeat_state ?? "off" };
    paint();
  } catch (e) { fail(e); }
}
const refreshSoon = (ms = 900) => { clearTimeout(refreshTimer); refreshTimer = window.setTimeout(refresh, ms); };

/** Called by main.ts on every media update. */
export function setMedia(m: { title: string; artist: string; app: string } | null) {
  const was = isSpotify;
  if (!m || m.app !== media?.app) webMatch = false;
  media = m;
  // ponytail: a web-player match is kept over a song change and checked again within 0.9 s, so
  // the row does not blink on every song; a switch to another site in the same browser can show
  // it for that 0.9 s. Upgrade: compare the media session's playback source more closely.
  isSpotify = forced || fromApp() || webMatch;
  const key = m ? m.title + "\u001f" + m.artist : "";
  if (key !== trackKey) { trackKey = key; queueN = 0; window.dispatchEvent(new Event("mimi-queue")); refreshSoon(); if (open) loadTab(); }
  if (was !== isSpotify) paint();
}

/** Called by main.ts when the card opens or closes. */
export function cardShown(on: boolean) {
  if (on) refreshSoon(0);
  else if (open && !forced) { open = false; paint(); } // the Spotify mod keeps its list open
}

// ---- list panel ----
function thumb(images: Img) {
  const url = images?.length ? images[images.length - 1].url : "";
  const el = document.createElement("span");
  el.className = "th";
  if (url.startsWith("https://")) { const i = document.createElement("img"); i.src = url; i.alt = ""; el.append(i); }
  return el;
}
function item(title: string, sub: string, images: Img, onClick?: () => void, active = false) {
  const el = document.createElement(onClick ? "button" : "div");
  el.className = "li" + (active ? " on" : "");
  const txt = document.createElement("span");
  txt.className = "grow";
  const a = document.createElement("b"), b = document.createElement("small");
  a.textContent = title; b.textContent = sub;
  txt.append(a, b);
  el.append(thumb(images), txt);
  if (onClick) el.addEventListener("click", onClick);
  return el;
}
const artists = (t: any) => ((t?.artists ?? (t?.show ? [t.show] : [])) as any[]).map((x) => x?.name).filter(Boolean).join(", ");

async function loadTab() {
  const want = ++loadSeq;
  list.replaceChildren(Object.assign(document.createElement("div"), { className: "empty", textContent: t("sp.loading") }));
  try {
    const rows: HTMLElement[] = [];
    if (tab === "queue") {
      const q = await api("GET", "/me/player/queue");
      const items: any[] = q?.queue ?? [];
      queueN = items.length;
      window.dispatchEvent(new Event("mimi-queue")); // the card's info line shows the count
      for (const t of items.slice(0, 12)) rows.push(item(t.name, artists(t), t.album?.images ?? t.images));
    } else if (tab === "playlists") {
      const r = await api("GET", "/me/playlists?limit=30");
      for (const p of r?.items ?? []) {
        if (!p?.uri) continue;
        const n = p.items?.total ?? p.tracks?.total;
        rows.push(item(p.name, n != null ? tp("sp.songs", n) : t("sp.playlist"), p.images, () =>
          api("PUT", "/me/player/play", { context_uri: p.uri }).then(() => say(t("sp.playing", { name: p.name })), fail)));
      }
    } else {
      const r = await api("GET", "/me/player/devices");
      for (const d of r?.devices ?? []) {
        if (!d?.id) continue;
        rows.push(item(d.name, d.is_active ? t("sp.playing_here") : d.type in DEVICE ? t(DEVICE[d.type]) : d.type, undefined, () =>
          api("PUT", "/me/player", { device_ids: [d.id], play: true }).then(() => { say(t("sp.moved", { name: d.name })); loadTab(); }, fail), d.is_active));
      }
    }
    if (want !== loadSeq) return;
    list.replaceChildren(...(rows.length ? rows : [Object.assign(document.createElement("div"), { className: "empty", textContent: t("sp.nothing") })]));
  } catch (e) {
    if (want === loadSeq) list.replaceChildren(Object.assign(document.createElement("div"), { className: "empty", textContent: te(e).slice(0, 80) }));
  }
}

// ---- buttons ----
like.innerHTML = ICON.heart; shuffle.innerHTML = ICON.shuffle; repeat.innerHTML = ICON.repeat;
const paintMore = () => { more.innerHTML = ICON.list + "<span></span>"; more.querySelector("span")!.textContent = t("card.up_next"); };
paintMore();
window.addEventListener("mimi-lang", () => { paintMore(); if (open && status.connected) void loadTab(); });

/** Shows the new value at once, sends it, and puts the old value back only if this was the last click. */
function optimistic<K extends "liked" | "shuffle" | "repeat">(key: K, value: (typeof player)[K], send: () => Promise<unknown>, ok?: string) {
  const prev = player[key], seq = ++clickSeq;
  player[key] = value; paint();
  send().then(() => ok && say(ok), (e) => { if (seq === clickSeq) { player[key] = prev; paint(); } fail(e); });
}
like.addEventListener("click", () => {
  if (!player.uri) return say(t("sp.no_like"));
  const on = !player.liked;
  optimistic("liked", on, () => api(on ? "PUT" : "DELETE", `/me/library?uris=${enc(player.uri)}`), on ? t("sp.liked_add") : t("sp.liked_del"));
});
shuffle.addEventListener("click", () => {
  const on = !player.shuffle;
  optimistic("shuffle", on, () => api("PUT", `/me/player/shuffle?state=${on}`));
});
repeat.addEventListener("click", () => {
  const order = ["off", "context", "track"];
  const next = order[(order.indexOf(player.repeat) + 1) % 3];
  optimistic("repeat", next, () => api("PUT", `/me/player/repeat?state=${next}`));
});
more.addEventListener("click", () => { open = !open; paint(); if (open) loadTab(); });
for (const b of panel.querySelectorAll<HTMLButtonElement>("[data-tab]")) {
  b.addEventListener("click", () => { tab = b.dataset.tab as Tab; paint(); loadTab(); });
}
connectBtn.addEventListener("click", () => {
  say(t("sp.finish_login"));
  invoke("spotify_login").then(() => say(t("sp.connected")), fail);
});

listen<Status>("spotify-status", ({ payload }) => { status = payload; paint(); refreshSoon(0); });
listen<string>("spotify-error", ({ payload }) => fail(payload));
invoke<Status>("spotify_status").then((s) => { status = s; paint(); refreshSoon(0); });

/** Seek fallback for a Spotify player that refuses the Windows seek (the web player can). */
export function seek(ms: number) {
  if (status.connected && isSpotify) api("PUT", `/me/player/seek?position_ms=${Math.round(ms)}`).catch(fail);
}

export const connected = () => status.connected;
/** Reloads like / shuffle / repeat (the Spotify mod calls this after a song change). */
export const sync = () => refreshSoon(300);
/** Moves the row and the list panel into `parent` (the Spotify mod), or back to the card (null). */
export function mount(parent: HTMLElement | null) {
  forced = !!parent;
  if (parent) { parent.insertBefore(row, null); parent.insertBefore(panel, null); }
  else { homeRow.parent.insertBefore(row, homeRow.next); homePanel.parent.insertBefore(panel, homePanel.next); }
  isSpotify = forced || fromApp() || webMatch;
  if (forced) refreshSoon(0);
  else open = false;
  paint();
}

export function init(layout: () => void) {
  onLayout = layout;
  paint();
}
