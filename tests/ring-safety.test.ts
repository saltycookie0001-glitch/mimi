import { expect, test } from "bun:test";
import { readFileSync } from "node:fs";
const src = (f: string) => readFileSync(new URL("../" + f, import.meta.url), "utf8");

test("6: MIMI_TEST_MUTE gives the siren, the beeps, the small sounds and the voice gain 0; Rust skips the boost", () => {
  expect(src("src/test-mute.ts")).toContain('invoke<boolean>("test_mute")');
  const s = src("src/alarm-sound.ts");
  expect(s).toContain("gain(0.2)");
  expect(s).toContain("gain(0.25)");
  expect(src("src/sounds.ts")).toContain("gain(MASTER)");
  expect(src("src/voice.ts")).toContain("gain(0.85)");
  const a = src("src-tauri/src/audio.rs");
  expect(a).toContain('hook!("MIMI_TEST_MUTE")');
  expect(a).toMatch(/if !mute_test \{\s*ctl\.request_boost\(\);[^\n]*\n\s*with_vol\(&dev, &dir, \|v: &mut Vol\| ctl\.tick\(v\)\)/);
  expect(src("src-tauri/src/lib.rs")).toContain("audio::test_mute");
});

test("6: the hook is the hook! macro, which is None in a release build (no env name is compiled in)", () => {
  const lib = src("src-tauri/src/lib.rs");
  expect(lib).toMatch(/#\[cfg\(not\(any\(debug_assertions, feature = "testhooks"\)\)\)\]\s*macro_rules! hook \{ \(\$n:literal\) => \{ None::<String> \}; \}/);
  expect(src("src-tauri/src/audio.rs")).not.toMatch(/std::env::var\("MIMI_TEST/);
});

test("3: the tray has Stop alarm in 3 languages, enabled only while an alarm rings", () => {
  const l = src("src-tauri/src/lib.rs");
  expect(l).toContain('"Stop alarm", "Остановить будильник", "Zəngli saatı dayandır"');
  expect(l).toContain('"stop_alarm" => alarms::stop_all()');
  expect(l).toMatch(/item\.set_enabled\(alarms::RINGING\.load/);
  expect(l).toMatch(/MenuItem::with_id\(app, "stop_alarm", stop_label\(\), alarms::RINGING/);
});

test("5: the boost is written to disk before the volume changes, and put back only if the owner did not change it", () => {
  const a = src("src-tauri/src/audio.rs");
  // The disk actions run before the device write inside with_vol; the decisions are tested as pure code in boost.rs.
  expect(a.indexOf("boost::save(d, b)")).toBeLessThan(a.indexOf("SetMasterVolumeLevelScalar(now.level"));
  expect(a.indexOf("SetMasterVolumeLevelScalar(now.level")).toBeLessThan(a.indexOf("boost::clear(d)"));
  expect(src("src-tauri/src/boost.rs")).toContain("should_restore(b, v.mute, v.level)");
  expect(a).toContain("boost::load");
});
