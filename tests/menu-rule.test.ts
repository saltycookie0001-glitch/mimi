import { expect, test } from "bun:test";
import { cardOrHome, closeAll, pressMenuKey, pressMusicTile, type MenuState } from "../src/menu-rule";

const fresh = (): MenuState => ({ open: true, showCard: true, menu: false });

test("the card shows while the owner is on it, and a new song pops it", () => {
  expect(cardOrHome(fresh(), false)).toBe("card");
  expect(cardOrHome({ open: false, showCard: false, menu: false }, true)).toBe("card");
  expect(cardOrHome({ open: false, showCard: false, menu: false }, false)).toBeNull();
});
test("after the menu key Home wins over the card, also when a new song pops the card", () => {
  const s = fresh();
  pressMenuKey(s);
  expect(cardOrHome(s, false)).toBe("home");
  expect(cardOrHome(s, true)).toBe("home");
});
test("an open Home (opened from idle, no menu key) also wins over a song-change pop", () => {
  const s: MenuState = { open: true, showCard: false, menu: false };
  expect(cardOrHome(s, true)).toBe("home");
  expect(cardOrHome({ open: false, showCard: false, menu: false }, true)).toBe("card");
});
test("the Music tile brings the card back", () => {
  const s = fresh();
  pressMenuKey(s);
  pressMusicTile(s);
  expect(cardOrHome(s, false)).toBe("card");
});
test("a pop while the island is closed, after a menu key used before, is a card again once closed", () => {
  const s = fresh();
  pressMenuKey(s);
  closeAll(s);
  expect(s).toEqual({ open: false, showCard: false, menu: false });
  expect(cardOrHome(s, true)).toBe("card");
});
test("the menu key from a popped card (island not open yet) opens Home", () => {
  const s: MenuState = { open: false, showCard: false, menu: false };
  pressMenuKey(s);
  expect(cardOrHome(s, true)).toBe("home");
});
