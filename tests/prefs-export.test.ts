import { expect, test } from "bun:test";
import { collect } from "../src/prefs-export";
import { onWrite, setBool } from "../src/prefs";

const store = (m: Map<string, string>) => ({ get length() { return m.size; }, key: (i: number) => [...m.keys()][i] ?? null, getItem: (k: string) => m.get(k) ?? null });

test("only the listed choices are collected", () => {
  const m = new Map([["mimi.pref.shelf", "0"], ["mimi.pref.os_lang", "en"], ["mimi.conv.png", "jpg"], ["refresh_token", "x"], ["mimi.pref.other", "1"]]);
  expect(collect(store(m))).toEqual({ "mimi.pref.shelf": "0", "mimi.conv.png": "jpg" });
  expect(collect(undefined)).toBeNull();
  expect(collect({ length: 0, key: () => null, getItem: () => { throw new Error("blocked"); } })).toBeNull();
});

test("a write is heard", () => {
  let n = 0;
  onWrite(() => { n++; });
  setBool("shelf", false);
  expect(n).toBe(1);
  onWrite(() => {});
});
