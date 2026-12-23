// What Esc does on a panel with a Back key (Settings, Spotify setup, Spotify list). Pure rule; gesture.ts does the DOM.
export type EscStep = "blur" | "back" | "none";

/** In a text field the first Esc only leaves the field; the next Esc is the Back key. */
export const escStep = (inField: boolean, hasBack: boolean): EscStep => (!hasBack ? "none" : inField ? "blur" : "back");
