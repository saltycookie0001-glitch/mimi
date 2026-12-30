// Every section of Mimi and its back key (the shared round "rk" key at the far left of the top bar). Pure data; tests/back-rule.test.ts checks index.html and the click handlers against it.
// home: Back goes to Home for good (also the update panel, opened from the Settings card or the pill: the download goes on, the pill shows when Mimi closes, and a keyboard Back puts the focus on the gear: main.ts opener) (main.ts sets the menu pin, as the card's back key does): also when the section was opened from the music card or a strip while music plays.
// parent: the section can sit on top of Settings; then Back returns to Settings and not to Home.
// esc: "back-key" = gesture.ts clicks the key on Esc (the first Esc in a text field only leaves the field); "own" = the panel's own Esc handler, which clicks the same key;
// "closes-mimi" = the music card keeps closing Mimi on Esc.
export type Section = { panel: string; key: string; mode?: string; esc: "back-key" | "own" | "closes-mimi"; target: string; home?: boolean; parent?: boolean };

export const SECTIONS: Section[] = [
  { panel: "card", key: "#card .cd-top .c-back", esc: "closes-mimi", target: "home", home: true },
  { panel: "card", key: "#card-empty .c-back", esc: "closes-mimi", target: "home", home: true },
  { panel: "alarms", key: "#al-back", esc: "own", target: "home", home: true },
  { panel: "alarms", key: "#al-eback", esc: "own", target: "alarm list" },
  { panel: "sp-setup", key: "#ss-back", mode: "spsetup", esc: "back-key", target: "home or Settings", home: true, parent: true },
  { panel: "spot", key: "#sp-back", mode: "spotify", esc: "back-key", target: "home", home: true },
  { panel: "conv", key: "#cv-back", mode: "convert", esc: "back-key", target: "home", home: true },
  { panel: "shelf", key: "#sh-back", mode: "shelf", esc: "back-key", target: "home", home: true },
  { panel: "settings", key: "#st-back", mode: "settings", esc: "back-key", target: "home", home: true },
  { panel: "ask", key: "#ak-back", esc: "own", target: "home", home: true },
  { panel: "upd", key: "#upd-back", mode: "update", esc: "back-key", target: "home", home: true },
  { panel: "sysmon", key: "#sm-back", esc: "own", target: "home", home: true },
  { panel: "kiln", key: "#kl-back", mode: "kiln", esc: "back-key", target: "home", home: true }, // Pieces and Mirror are views inside the Kiln: Back leaves for the menu
  { panel: "today", key: "#td-back", esc: "own", target: "home", home: true }, // Esc is the panel's own: the first Esc in the input clears the draft, then Back
  { panel: "today", key: "#td-sback", esc: "own", target: "today" }, // See all returns to Today
  { panel: "gcal", key: "#gc-sback", esc: "own", target: "form, Settings or home", home: true, parent: true },
  { panel: "gcal", key: "#gc-fback", esc: "own", target: "home", home: true },
  { panel: "gcal", key: "#gc-lback", esc: "own", target: "form" },
  { panel: "gcal", key: "#cl-back", esc: "own", target: "Settings, Alarms or home" },
];

/** Panels that have no back key on purpose: the strip, Home itself, short notices, the ringing alarm (Stop and Snooze), the first-start tips (Skip) and the eating animation. */
export const NO_BACK = ["mini", "home", "notice", "ring", "tour", "chew"];

/** Mode -> back key that Esc presses (gesture.ts). */
export const ESC_BACK: Record<string, string> = Object.fromEntries(SECTIONS.filter((s) => s.esc === "back-key").map((s) => [s.mode!, s.key]));
/** Back keys that go Home for good (main.ts); parent: not while Settings is open underneath. */
export const HOME_BACKS = SECTIONS.filter((s) => s.home).map((s) => ({ key: s.key, parent: !!s.parent }));
