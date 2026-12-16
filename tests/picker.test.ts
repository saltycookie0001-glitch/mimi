import { expect, test } from "bun:test";
import { HISTORY, normalizeHex, parseHistory, remember } from "../src/picker-util";

test("normalizeHex accepts hex and rgb forms", () => {
  expect(normalizeHex("#ff8a65")).toBe("#FF8A65");
  expect(normalizeHex(" #F80 ")).toBe("#FF8800");
  expect(normalizeHex("rgb(255, 138, 101)")).toBe("#FF8A65");
  expect(normalizeHex("rgba(0,0,0,0.5)")).toBe("#000000");
  expect(normalizeHex("rgb(0 128 255 / 50%)")).toBe("#0080FF");
});
test("normalizeHex refuses everything else", () => {
  for (const bad of ["", "red", "#12", "#12345", "#GGGGGG", "rgb(256,0,0)", "rgb(1,2)", "#ff8a65; drop", "url(x)"]) expect(normalizeHex(bad)).toBeNull();
});
test("history keeps the newest 8 without duplicates", () => {
  let l: string[] = [];
  for (let i = 0; i < 12; i++) l = remember(l, "#00000" + (i % 10));
  expect(l.length).toBe(HISTORY);
  expect(remember(["#111111", "#222222"], "#222222")).toEqual(["#222222", "#111111"]);
});
test("a stored history is checked when read", () => {
  expect(parseHistory('["#AABBCC","<b>","#abc",5]')).toEqual(["#AABBCC"]);
  expect(parseHistory("nope")).toEqual([]);
  expect(parseHistory('{"a":1}')).toEqual([]);
  expect(parseHistory("")).toEqual([]);
});
