// Mode sizes and shared icons (constants only). Kiln Soft: amber is the one accent (red for a ringing alarm, Spotify green); panel radius 32, pill 22.
export type Mode = "idle" | "sleep" | "mini" | "card" | "home" | "alarms" | "notice" | "ring" | "tucked" | "spotify" | "spsetup" | "settings" | "gulp" | "convert" | "chew" | "ticket" | "shelf" | "tour" | "ask" | "gcal" | "sysmon" | "update" | "kiln" | "today";

export const SIZE: Record<Mode, { w: number; h: number; r: number; accent: string }> = {
  idle: { w: 132, h: 40, r: 20, accent: "#FFB020" },
  sleep: { w: 132, h: 40, r: 20, accent: "#FFB020" },
  mini: { w: 324, h: 44, r: 22, accent: "#FFB020" }, // the live strip (strip.ts)
  card: { w: 470, h: 248, r: 32, accent: "#FFB020" }, // music card (music.css): top bar 56, cover and keys 112, seek 40, lyric/tools bar 36 (nothing plays: 96, main.ts)
  home: { w: 470, h: 128, r: 32, accent: "#FFB020" }, // the main menu (home-next.ts sets the real height)
  alarms: { w: 470, h: 200, r: 32, accent: "#FFB020" }, // amber: the alarm accent (alarm-list.ts sets the real height)
  notice: { w: 400, h: 44, r: 22, accent: "#FFB020" },
  ring: { w: 470, h: 232, r: 32, accent: "#FF4B2E" }, // top bar 56, red LED card 96, keys 48 (alarm-ring.css)
  tucked: { w: 72, h: 7, r: 4, accent: "#FFB020" },
  spotify: { w: 470, h: 160, r: 32, accent: "#FFB020" }, // Spotify mod (panels.css top bar 56, cover row 64, bar); amber like the rest, Spotify green is only the logo
  settings: { w: 470, h: 280, r: 32, accent: "#FFB020" }, // settings.ts sets the real height
  shelf: { w: 470, h: 168, r: 32, accent: "#FFB020" }, // shelf.ts
  tour: { w: 400, h: 96, r: 32, accent: "#FFB020" }, // first-start tour (tour.ts)
  ask: { w: 470, h: 330, r: 32, accent: "#FFB020" }, // Ask Mimi: one card, a fixed 470 x 330 (ask.ts height())
  gcal: { w: 450, h: 176, r: 32, accent: "#FFB020" }, // Google account setup and Meeting form (gcal.ts sets the real height)
  sysmon: { w: 450, h: 236, r: 32, accent: "#FFB020" }, // System monitor (sysmon.ts)
  update: { w: 470, h: 250, r: 32, accent: "#FFB020" }, // the update panel (update-flow.ts, update.css)
  kiln: { w: 470, h: 330, r: 32, accent: "#FFB020" }, // the Kiln: top bar 56, scene 260, bottom 14 (kiln.ts, styles/kiln.css)
  today: { w: 470, h: 330, r: 32, accent: "#FFB020" }, // Today: top bar 56, content 260, bottom 14 (today.ts, styles/today.css)
  spsetup: { w: 450, h: 188, r: 32, accent: "#FFB020" }, // Spotify choice, waiting and key setup (spotify-setup.ts); amber like the rest, green only in the logo
  // file converter (convert.ts): mouth open, pick panel (height from convert.ts), chewing, ticket
  gulp: { w: 150, h: 64, r: 32, accent: "#FFB020" },
  convert: { w: 380, h: 172, r: 32, accent: "#FFB020" },
  chew: { w: 250, h: 40, r: 20, accent: "#FFB020" },
  ticket: { w: 150, h: 44, r: 22, accent: "#FFB020" },
};
export const ICON = {
  prev: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 5h2v14H6zM20 5v14L9 12z"/></svg>',
  next: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M16 5h2v14h-2zM4 5v14l11-7z"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z"/></svg>',
  pause: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 4h4v16H6zM14 4h4v16h-4z"/></svg>',
  // A green circle with three sound arcs: the Spotify mod button.
  spotify: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#1ED760"/><path d="M7 9.6c3.4-1 7-.7 10 1M7.6 12.8c2.9-.8 5.7-.5 8.2.9M8.2 15.8c2.3-.6 4.5-.4 6.4.7" stroke="#2A1D19" stroke-width="1.7" fill="none" stroke-linecap="round"/></svg>',
  disc: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/></svg>',
};
