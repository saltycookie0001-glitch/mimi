import { expect, test } from "bun:test";
import { BEAM_H, adapterLabel, dropPath, ended, firewallHint, isQr, mmss, statusText, type Status } from "../src/beam-util";
import { setPref } from "../src/i18n";

const st = (state: Status["state"], n = 0, seen = false): Status => ({ state, n, seen, desk: "none" });

test("mmss counts down and never goes below zero", () => {
  expect([300, 61, 59.2, 0, -4].map(mmss)).toEqual(["5:00", "1:01", "1:00", "0:00", "0:00"]);
});
test("isQr takes only an svg data url", () => {
  expect(isQr("data:image/svg+xml;base64,AAAA")).toBe(true);
  for (const bad of ["", "https://x/y.svg", "data:text/html;base64,AAAA", "javascript:alert(1)"]) expect(isQr(bad)).toBe(false);
});
test("ended: sent, closed or out of time", () => {
  expect(ended(st("waiting"), 10)).toBe(false);
  expect(ended(st("received", 2), 10)).toBe(false);
  expect(ended(st("sent"), 10)).toBe(true);
  expect(ended(st("closed"), 10)).toBe(true);
  expect(ended(st("received", 2), 0)).toBe(true);
});
test("statusText in English and Russian", () => {
  expect(statusText(st("waiting"), 5)).toBe("Waiting for your phone");
  expect(statusText(st("waiting", 0, true), 5)).toBe("Phone connected");
  expect(statusText(st("sent"), 5)).toBe("Sent");
  expect(statusText(st("closed"), 5)).toBe("Link closed");
  expect(statusText(st("waiting"), 0)).toBe("Link closed");
  expect([1, 3].map((n) => statusText(st("received", n), 5))).toEqual(["1 file received", "3 files received"]);
  setPref("ru");
  try {
    expect(statusText(st("waiting"), 5)).toBe("Жду твой телефон");
    expect([1, 3, 5].map((n) => statusText(st("received", n), 5))).toEqual(["Получен 1 файл", "Получено 3 файла", "Получено 5 файлов"]);
  } finally {
    setPref("en");
  }
});
test("firewall hint only after 20 s with no phone", () => {
  expect(firewallHint(st("waiting"), 19_999)).toBe(false);
  expect(firewallHint(st("waiting"), 20_000)).toBe(true);
  expect(firewallHint(st("waiting", 0, true), 60_000)).toBe(false);
  expect(firewallHint(st("sent"), 60_000)).toBe(false);
});
test("small helpers", () => {
  expect(adapterLabel({ ip: "192.168.1.5", name: "Wi-Fi" })).toBe("Wi-Fi (192.168.1.5)");
  expect(dropPath(["", "C:/a.png", "C:/b.png"])).toBe("C:/a.png");
  expect(dropPath([])).toBe("");
  expect(BEAM_H).toBeLessThanOrEqual(372);
});
