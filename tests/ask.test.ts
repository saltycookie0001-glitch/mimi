import { setPref } from "../src/i18n";
import { expect, test } from "bun:test";
import { MAX_H, MIN_H, WAIT_H, PROMPT_MAX, clampPrompt, hostOf, isLocalAddress, lineCount, panelHeight, stateText, tileVisible } from "../src/ask-util";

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
test("panel height grows with the answer and stops at the window limit", () => {
  expect(panelHeight("", false, "")).toBe(MIN_H);
  expect(panelHeight("", true, "")).toBe(WAIT_H);
  expect(panelHeight("Hello there.", false, "")).toBe(110 + 17);
  expect(panelHeight("x".repeat(800), false, "")).toBe(MAX_H);
  expect(panelHeight("", false, "Ask Mimi is not available right now.")).toBe(78 + 17); // no Copy bar
  expect(lineCount("a\n\nb")).toBe(3);
});

test("state text in Russian", () => {
  setPref("ru");
  try { expect(stateText({ state: "needs-key", host: "" })).toBe("Нужен ключ"); } finally { setPref("en"); }
});
