// Home or the music card? Pure rules for the menu key on the music card (card.ts keys, layout.ts wantedMode, gesture.ts close).
export type MenuState = { open: boolean; showCard: boolean; menu: boolean };

/** The menu key on the card: Home opens and stays, also when the song or the position changes. */
export function pressMenuKey(s: MenuState) { s.open = true; s.showCard = false; s.menu = true; }
/** The Music tile on Home: the card comes back. */
export function pressMusicTile(s: MenuState) { s.showCard = true; s.menu = false; }
/** Mimi closes or tucks: the next click behaves as before (the card while music plays). */
export function closeAll(s: MenuState) { s.open = false; s.showCard = false; s.menu = false; }

/** "card" or "home" for an open or popping card, null when neither applies. popping: a new song pops the card for a few seconds (only while the island is closed). */
export function cardOrHome(s: MenuState, popping: boolean): "card" | "home" | null {
  if (s.open && s.menu) return "home"; // the menu key wins over a pop and over showCard
  if (s.open && s.showCard) return "card";
  if (s.open) return "home"; // an open Home (also one opened from idle) wins over a song-change pop
  return popping ? "card" : null;
}
