// Mode sizes and shared icons (constants only).
export type Mode = "idle" | "sleep" | "mini" | "card" | "home" | "alarms" | "notice" | "ring" | "tucked" | "spotify" | "spsetup" | "settings" | "gulp" | "convert" | "chew" | "ticket" | "shelf" | "tour" | "ask" | "gcal" | "sysmon";

export const SIZE: Record<Mode, { w: number; h: number; r: number; accent: string }> = {
  idle: { w: 132, h: 40, r: 20, accent: "#7CE8C3" },
  sleep: { w: 132, h: 40, r: 20, accent: "#7CE8C3" },
  mini: { w: 230, h: 40, r: 20, accent: "#FF8A65" },
  card: { w: 450, h: 112, r: 32, accent: "#FF8A65" },
  home: { w: 440, h: 128, r: 30, accent: "#7CE8C3" }, // the main menu
  alarms: { w: 470, h: 200, r: 30, accent: "#7CE8C3" },
  notice: { w: 400, h: 44, r: 22, accent: "#FFC861" },
  ring: { w: 470, h: 124, r: 30, accent: "#7CE8C3" },
  tucked: { w: 72, h: 7, r: 4, accent: "#7CE8C3" },
  spotify: { w: 450, h: 112, r: 32, accent: "#1ED760" },
  settings: { w: 450, h: 280, r: 30, accent: "#7CE8C3" }, // settings.ts sets the real height
  shelf: { w: 470, h: 168, r: 30, accent: "#7CE8C3" }, // shelf.ts
  tour: { w: 400, h: 96, r: 28, accent: "#7CE8C3" }, // first-start tour (tour.ts)
  ask: { w: 450, h: 112, r: 30, accent: "#7CE8C3" }, // Ask Mimi (ask.ts sets the real height)
  gcal: { w: 450, h: 176, r: 30, accent: "#8FB8FF" }, // Google account setup and Meeting form (gcal.ts sets the real height)
  sysmon: { w: 450, h: 236, r: 30, accent: "#7CE8C3" }, // System monitor (sysmon.ts)
  spsetup: { w: 450, h: 188, r: 30, accent: "#1ED760" }, // Spotify setup (spotify-setup.ts)
  // file converter (convert.ts): mouth open, pick panel (height from convert.ts), chewing, ticket
  gulp: { w: 150, h: 64, r: 30, accent: "#8FB8FF" },
  convert: { w: 380, h: 172, r: 30, accent: "#8FB8FF" },
  chew: { w: 250, h: 40, r: 20, accent: "#8FB8FF" },
  ticket: { w: 150, h: 44, r: 22, accent: "#8FB8FF" },
};
export const ICON = {
  prev: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 5h2v14H6zM20 5v14L9 12z"/></svg>',
  next: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M16 5h2v14h-2zM4 5v14l11-7z"/></svg>',
  play: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M7 4v16l13-8z"/></svg>',
  pause: '<svg viewBox="0 0 24 24" fill="currentColor"><path d="M6 4h4v16H6zM14 4h4v16h-4z"/></svg>',
  // A green circle with three sound arcs: the Spotify mod button.
  spotify: '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" fill="#1ED760"/><path d="M7 9.6c3.4-1 7-.7 10 1M7.6 12.8c2.9-.8 5.7-.5 8.2.9M8.2 15.8c2.3-.6 4.5-.4 6.4.7" stroke="#0b0b0f" stroke-width="1.7" fill="none" stroke-linecap="round"/></svg>',
  disc: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="2.5"/></svg>',
};
