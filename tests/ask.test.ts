import { setPref } from "../src/i18n";
import { expect, test } from "bun:test";
import { PANEL_H, PANEL_W, PROMPT_MAX, clampPrompt, hostOf, isLocalAddress, stateText, tileVisible } from "../src/ask-util";
import { SIZE } from "../src/consts";

test("the tile shows only when ready", () => {
  expect(tileVisible("ready")).toBe(true);
  expect(tileVisible("needs-key")).toBe(false);
  expect(tileVisible("off")).toBe(false);
});
test("prompts lose control characters and stop at 600", () => {
  expect(clampPrompt("  hi\nthere\u0007 ")).toBe("hi there");
  expect(clampPrompt("a".repeat(900)).length).toBe(PROMPT_MAX);
  expect(clampPrompt("\n\t ")).toBe("");
});
test("state text for Settings", () => {
  expect(stateText({ state: "ready", host: "localhost" })).toBe("Ready: localhost");
  expect(stateText({ state: "needs-key", host: "api.x.com" })).toBe("Needs a key");
  expect(stateText({ state: "off", host: "" })).toBe("Not available");
});
test("local address and host detection", () => {
  for (const a of ["http://localhost:20128/v1", "https://LOCALHOST/v1", "http://127.0.0.1:8080", "http://[::1]:1/v1"]) expect(isLocalAddress(a)).toBe(true);
  for (const a of ["https://api.openai.com/v1", "http://localhost.evil.com/v1", "http://127.0.0.1.evil.com", "", "localhost"]) expect(isLocalAddress(a)).toBe(false);
  expect(hostOf(" https://API.openai.com/v1")).toBe("api.openai.com");
  expect(hostOf("nope")).toBe("");
});
test("the panel is one fixed card, the same size in every state", () => {
  expect([PANEL_W, PANEL_H]).toEqual([470, 330]); // the mockup panel; the window is 480 x 380
  expect([SIZE.ask.w, SIZE.ask.h]).toEqual([PANEL_W, PANEL_H]);
});

test("state text in Russian", () => {
  setPref("ru");
  try { expect(stateText({ state: "needs-key", host: "" })).toBe("Нужен ключ"); } finally { setPref("en"); }
});
