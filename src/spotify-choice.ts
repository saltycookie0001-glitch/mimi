// Spotify without a key: the rules of the choice screen. Pure (no DOM, no Tauri), so bun tests them.
// Two ways: "Open in browser" (no setup; Mimi's normal player controls the web player through the Windows media session) and "Use a developer key" (the 3-step setup).
export type Media = { title: string; artist: string; app: string; playing: boolean } | null;
export type View = "choice" | "wait" | "steps";

/** Only the desktop app names itself. A browser session reports the browser, so it is never called Spotify. */
export const isSpotifyApp = (m: Media) => !!m && m.app.toLowerCase().includes("spotify");

/** What the Spotify tile does. connected: the owner's own key connection (nothing changes: the Spotify player).
 * Not connected: straight to the music card when Spotify itself is playing, else the choice screen. */
export function tileTarget(connected: boolean, media: Media): "player" | "card" | "choice" {
  if (connected) return "player";
  return media?.playing && isSpotifyApp(media) ? "card" : "choice";
}

/** The choice screen shows a way to the music card while something plays (it may be any app: no "Spotify" claim). */
export const showPlayerKey = (media: Media) => !!media?.playing;

/** While waiting: did a media session start playing since the tap? A new song or app also counts (the browser session may have been playing before). */
export function arrived(base: Media, now: Media): boolean {
  if (!now?.playing) return false;
  return !base?.playing || base.title !== now.title || base.artist !== now.artist || base.app !== now.app;
}

/** The back key: from the key steps (opened from the choice) and from waiting it returns to the choice; from the choice, or the steps opened directly (tray, Settings, card), it closes. */
export const backOf = (view: View, fromChoice: boolean): "choice" | "close" => (view === "choice" || (view === "steps" && !fromChoice) ? "close" : "choice");

/** How long the wait goes on after Mimi was closed in the middle of it (the player may need a minute to start). Short on purpose: the media session names its app (SourceAppUserModelId), but not
 * every browser names itself the same way, so the source check below can miss one and 3 minutes limits a wrong pop-up. */
export const BG_WAIT_MS = 3 * 60 * 1000;
/** A session that may end the background wait: the Spotify app or a known browser (the web player). Other players (a video, a podcast app) never open Mimi from the background. */
export const bgSource = (m: Media) => !!m && /spotify|chrome|msedge|edge|firefox|brave|opera|vivaldi|yandex|browser|\barc\b|thebrowser|308046B0AF4A39CB/i.test(m.app);
/** Mimi may open itself on the player only when it is closed, not tucked, no alarm rings and no full-screen app is up. */
export const bgMayOpen = (c: { open: boolean; tucked: boolean; ring: boolean; fullscreen: boolean }) => !c.open && !c.tucked && !c.ring && !c.fullscreen;
export type Bg = { base: Media; until: number };
/** One media update while Mimi is closed but still waiting: the wait ends by time, or by a session that starts playing. */
export function bgStep(bg: Bg | null, m: Media, now: number): { bg: Bg | null; go: boolean } {
  if (!bg || now > bg.until) return { bg: null, go: false };
  const r = waitStep(bg.base, m);
  if (r.go && !bgSource(m)) return { bg: { base: bg.base, until: bg.until }, go: false };
  return r.go ? { bg: null, go: true } : { bg: { base: r.base, until: bg.until }, go: false };
}

/** One media update while waiting. A session that does not play becomes the new baseline (so resuming the same song counts as "started"); a playing one ends the wait when it is new. */
export function waitStep(base: Media, m: Media): { base: Media; go: boolean } {
  if (!m?.playing) return { base: m ? { ...m } : null, go: false };
  return { base, go: arrived(base, m) };
}
