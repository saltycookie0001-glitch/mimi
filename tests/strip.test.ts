import { expect, test } from "bun:test";
import { fmtSoon, fmtClock, fmtRemain, pickStrip, soonAlarm, VOLUME_MS, type StripIn } from "../src/strip-util";

const base: StripIn = { alarmSoon: false, timer: false, volumeUntil: 0, musicPlaying: false, now: 1000 };
const pick = (o: Partial<StripIn>) => pickStrip({ ...base, ...o });

test("no strip when nothing happens", () => expect(pick({})).toBeNull());
test("music alone gives the music strip", () => expect(pick({ musicPlaying: true })).toBe("music"));
test("volume change beats music, only while it is fresh", () => {
  expect(pick({ musicPlaying: true, volumeUntil: 1000 + VOLUME_MS })).toBe("volume");
  expect(pick({ musicPlaying: true, volumeUntil: 1000 })).toBe("music"); // expired exactly now
  expect(pick({ volumeUntil: 2000 })).toBe("volume"); // also without music
});
test("timer beats volume and music", () => expect(pick({ timer: true, musicPlaying: true, volumeUntil: 5000 })).toBe("timer"));
test("alarm soon beats everything", () => expect(pick({ alarmSoon: true, timer: true, musicPlaying: true, volumeUntil: 5000 })).toBe("alarm"));

test("soonAlarm takes stage 1 and 2, skips off, ringing and quiet ones, earliest first", () => {
  const l = [{ stage: 0, at: 1 }, { stage: 3, at: 2 }, { stage: 2, at: 9 }, { stage: 1, at: 5 }, { stage: 1, at: 3, off: true }];
  expect(soonAlarm(l)).toEqual({ stage: 1, at: 5 });
  expect(soonAlarm([{ stage: 0, at: 1 }, { stage: 3, at: 2 }])).toBeUndefined();
});

test("clock and remaining time are mono-ready and padded", () => {
  expect(fmtClock(12 * 60_000 + 40_000)).toBe("12:40");
  expect(fmtClock(59_001)).toBe("01:00");
  expect(fmtClock(-5)).toBe("00:00");
  expect(fmtClock(125 * 60_000)).toBe("125:00");
  expect(fmtRemain(200, 84)).toBe("-01:56");
  expect(fmtRemain(0, 10)).toBe("--:--");
  expect(fmtRemain(100, 150)).toBe("-00:00");
});

test("alarm countdown rounds up and says <1m", () => {
  expect(fmtSoon(25 * 60_000)).toBe("25m");
  expect(fmtSoon(3 * 60_000 + 1)).toBe("4m");
  expect(fmtSoon(59_999)).toBe("<1m");
  expect(fmtSoon(-5)).toBe("<1m");
});
