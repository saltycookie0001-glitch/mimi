import { setPref } from "../src/i18n";
import { expect, test } from "bun:test";
import { chipsFor, cleanNote, formatCount, isThumb, ocrMessage, shelfLayout } from "../src/shelf-util";
import { joinText } from "../src/join-text";
import { getBool, getStr, setBool, setStr } from "../src/prefs";

test("formatCount", () => {
  expect([0, 1, 3].map(formatCount)).toEqual(["empty", "1 thing", "3 things"]);
});
test("isThumb accepts only jpeg data urls", () => {
  expect(isThumb("data:image/jpeg;base64,AAAA")).toBe(true);
  expect(isThumb("data:image/svg+xml;base64,AAAA")).toBe(false);
  expect(isThumb("https://x/y.jpg")).toBe(false);
  expect(isThumb("")).toBe(false);
});
test("ocrMessage", () => {
  expect(ocrMessage(0)).toBe("No text found");
  expect(ocrMessage(1)).toBe("Copied 1 character");
  expect(ocrMessage(128)).toBe("Copied 128 characters");
});
test("chipsFor", () => {
  expect(chipsFor("a.png")).toEqual(["text", "jpg", "pdf"]);
  expect(chipsFor("a.JPG")).toEqual(["text", "pdf"]);
  expect(chipsFor("a.pdf")).toEqual(["open"]);
});
test("prefs use localStorage and keep defaults", () => {
  const m = new Map<string, string>();
  (globalThis as any).localStorage = { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v) };
  expect(getBool("shelf", true)).toBe(true);
  setBool("shelf", false);
  expect(getBool("shelf", true)).toBe(false);
  expect(m.get("mimi.pref.shelf")).toBe("0");
  setStr("x", "hello");
  expect(getStr("x", "d")).toBe("hello");
  expect(getStr("none", "d")).toBe("d");
  delete (globalThis as any).localStorage;
  expect(getBool("shelf", true)).toBe(true);
});

test("joinText shortens long names and keeps short ones", () => {
  expect(joinText("Team sync")).toBe("📹 Team sync in 1 min");
  expect(joinText("  ")).toBe("📹 Meeting in 1 min");
  const long = joinText("A very long meeting title that goes on and on forever");
  expect(long).toContain("…");
  expect(long.length).toBeLessThan(45);
  expect(joinText("a\n  b")).toBe("📹 a b in 1 min");
});

test("cleanNote makes one clean line of at most 300 characters", () => {
  expect(cleanNote("  a\tb\nc  ")).toBe("a b c");
  expect(cleanNote("<b>x</b> & \"q\"")).toBe("<b>x</b> & \"q\"");
  expect(cleanNote("é".repeat(400)).length).toBe(300);
  expect(Array.from(cleanNote("😀".repeat(400))).length).toBe(300);
  expect(cleanNote(" \n ")).toBe("");
});
test("shelfLayout never passes the 380 px window and the notes list scrolls after 6 rows", () => {
  for (const shots of [0, 1, 4]) for (const notes of [0, 1, 3, 6, 7, 100]) {
    const l = shelfLayout(shots, notes);
    expect(l.height).toBeLessThanOrEqual(372);
    expect(l.height).toBeGreaterThan(100);
    if (notes) expect(l.notesMax).toBeGreaterThanOrEqual(Math.min(notes, 5) * 30 - 30);
  }
  expect(shelfLayout(0, 0).height).toBe(168);
  expect(shelfLayout(0, 7).height).toBe(shelfLayout(0, 6).height);
  expect(shelfLayout(2, 6).height).toBe(372);
});

test("Russian plurals and chips", () => {
  setPref("ru");
  try {
    expect([0, 1, 2, 5, 21].map(formatCount)).toEqual(["пусто", "1 элемент", "2 элемента", "5 элементов", "21 элемент"]);
    expect([1, 3, 11].map(ocrMessage)).toEqual(["Скопирован 1 символ", "Скопировано 3 символа", "Скопировано 11 символов"]);
  } finally { setPref("en"); }
  expect(formatCount(2)).toBe("2 things");
});
