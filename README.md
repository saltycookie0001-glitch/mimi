# Mimi native (Rust trial)

This branch is a rewrite of Mimi in native Rust: Direct2D for the closed pet, [Slint](https://slint.dev) for the panels, no WebView.

**It is a trial. It is not released.** There is no installer and no update channel. The public Mimi app (1.2.0, Tauri) is on the `main` branch and in the Releases page. `rust-native` shares no history with `main`. Do not merge one into the other.

## Current state

- Works from code and tests: eyes (follow, blink, sleep, window glance), tuck away, alarms and ring, Today and tasks, focus, Kiln, meeting and calendar link, shelf, file converter, system, music and Spotify, volume, settings, colour picker, strips on closed Mimi (alarm countdown, focus timer, volume, music), 8 colour themes (Night is the default), EN/RU/AZ.
- Closed Mimi is 70 x 32. She opens when the pointer rests on her, or on a click, and a panel that hover opened closes when the pointer leaves. A row of icons in the header picks the section (Music, Volume, Focus, Tasks, Files, More).
- Many real clicks, hotkeys, tray, drag, DPI, second monitor, sound, logins and media are **not verified** by hand.
- Ask Mimi is not connected to the UI. The core module is in `crates/core/src/ask`; the panel is not part of this branch.

## Build and run (Windows only)

Needed:

- Windows 11, x64.
- Rust stable with the MSVC toolchain. Tested with `rustc 1.100.1` (`x86_64-pc-windows-msvc`). The crates use edition 2024.
- Visual Studio Build Tools with "Desktop development with C++" (MSVC and a Windows SDK).
- Git. PowerShell 7 (`pwsh`) for the scripts.
- Bun, only if you change words. Tested with 1.4.5.

```powershell
git clone -b rust-native https://github.com/saltycookie0001-glitch/mimi.git mimi-native
cd mimi-native
cargo build -p mimi-app --release --locked
.\target\release\mimi-native.exe
```

The first build downloads the crates and takes a long time (release uses LTO).

- Mimi starts at the top of the screen, in the centre. Use `--x <px>` to move it and `--lang 1` (EN), `2` (RU) or `3` (AZ).
- Quit it from its tray icon. Only one copy runs at a time.
- Do not start your normal copy with test switches (`--open`, `--theme`, `--log-input` and so on) or with `MIMI_TEST_MUTE`: tray and hotkeys then become fake.
- Beside an installed Mimi 1.2.0: hotkeys go to the one that started first; both show a tray icon; do not log in to Spotify in both at the same time (same port); the same alarm or calendar in both rings twice.

## Tests and the gate

```powershell
cargo test --workspace --locked --no-fail-fast
```

The full gate (format, clippy with warnings as errors, tests three times, debug, release and testhooks builds) is one script. It runs at low priority with 2 jobs and stops below 15 GB free:

```powershell
pwsh -File tools\native-test\update-gate.ps1
```

Logs go to `target\gate-logs`. Ignored tests need a network, FFmpeg, Pandoc, a local AI endpoint or a registry write; run them only on purpose.

## Folder map

| Path | What is in it |
|---|---|
| `crates/core` | The logic without windows: alarms, calendar, todo, focus, shelf, converter, Spotify, weather and so on. `HOST-DUTIES.md` says what a host must call. |
| `crates/shell` | Windows parts: tray, hotkeys, drag and drop, dialogs, autostart, updater (not connected). `MIGRATION.md` is the plan to move users from the Tauri app. |
| `crates/app` | The app. `src/pet` closed Mimi, `src/island` the body, `src/panels` + `ui/panels` the panels, `ui/shared` shared parts. |
| `crates/app/PANELS.md` | How to add a panel. |
| `crates/app/STRIPS.md` | Rules of the strips on closed Mimi. |
| `crates/app/shots` | Reference pictures (they can be older than the code). |
| `tools/native-test` | Gate, hidden-desktop runner, pictures and measurements. |
| `docs/compare-1.2.0.md` | Differences between this port and Mimi 1.2.0, from the code. |
| `SOURCE-HASHES.txt` | Hashes of the Tauri source files that the core was ported from. |

## Scripts in `tools/native-test`

Run UI scripts only through `hidden.ps1`. It uses a hidden desktop, a temporary `%APPDATA%` and `%LOCALAPPDATA%` and fake music, and it refuses to start if a `mimi-native.exe` already runs.

```powershell
pwsh -File tools\native-test\hidden.ps1 -Script "$PWD\tools\native-test\measure.ps1" -Out "$PWD\target\measure.log" -Secs 600
```

- `hidden.ps1`, `measure-lib.ps1`: the runner and the window helpers that the others use.
- `measure.ps1`, `update-measure.ps1`, `update-cpu.ps1`, `strip-measure.ps1` (needs a second, older build): memory and CPU.
- `update-shots.ps1`, `strip-shots.ps1`: pictures of the app's own pixels. You write the plan file; the format is in the script header. Plan files are not included.
- `update-uichecks.ps1`, `update-e2e.ps1` (needs the `mimi-shell` test exe as the fake server), `trial-check.ps1`, `st-uia.ps1`: checks.

Picture, UI and testhooks runs need a debug or `--features mimi-core/testhooks` build. These scripts were written for the machine that built the port; only the gate steps were checked from a fresh clone.

## Rules

- **Data folder.** This build uses `com.mimi.island.rust-trial` under `%APPDATA%` and `%LOCALAPPDATA%`, and Windows credential names that start with `mimi-trial.`. Keep it so.
- **Never use the real `com.mimi.island` folder** (the installed app's data) in a test or a script. Tests must not touch Credential Manager either (the app tests use the `fake-creds` feature).
- **Updater off.** `UPDATES` in `crates/app/src/backend.rs` stays `None`.
- **Alarm safety.** An alarm must ring. No fault in drawing, strips or panels may stop it. In tests, set `MIMI_TEST_MUTE=1` and use a debug or testhooks build: a normal release build ignores the variable and a seeded ring would sound and raise the volume. Remove seeded alarms before you stop a test run by force. Change alarm, ring or volume code only with tests.
- **No digits in or behind the eyes.**
- **Theme tokens only.** In `.slint` use the `K` colours (or black and white with alpha). A test fails on other colour literals.
- **EN, RU, AZ** for every word. Put words in the `.txt` files and generate; do not write text in `.slint` files.
- **User files.** Only "not found" means empty. A locked or damaged file must never be saved over.

### Words

`ui/**/*.words.slint` come from the `.txt` files and the Tauri app's word tables. The generator reads them from a folder beside the repository:

```powershell
git worktree add ..\mimi-1.2 v1.2.0
cd crates\app
bun gen-words.ts
```

### Themes

`crates/app/src/themes.rs` is the source of the colour themes: edit it by hand. The first theme (Night) is the default for a user with no saved choice; a saved choice is kept by its `id`, so do not change or reuse an id. The tests in `theme.rs` check the text contrast.

Night and White take a tint from the song's cover or, without one, from the desktop wallpaper (read on this PC only; `src/island/wall.rs`, `src/pet/tone.rs`). The six colour themes keep their own.

## Known gaps

- The music strip has no time, previous/play/next or lyric line. No dance or happy eyes, no new-song pop.
- Not built: PC moods, wake-up yawn, weather effects, seasonal looks and birthday, small sounds, eye colour, daily hello and recap, greeting voice, first-start tour, row animations, "use my location" for weather.
- Network and headphone battery chips and notices: the core has them, the app does not call them.
- Start with Windows: no default-on at first install and no repair of the Run value.
- No installer, exe icon or version resource. The crate version is 0.1.0.
- Details and file anchors: `docs/compare-1.2.0.md`.

## Next steps

1. Add time and previous/play/next to the music strip. The rules of 1.2.0 are in `src/strip-util.ts` and `src/strip.ts` on `main`; the Rust side starts at `crates/app/src/strip.rs`.
2. Before a release: wake the first copy on a second start (`single::claim`), `Autostart::at_start`, release names (data folder, credential names, mutex, window position), installer, icon, version and `UPDATES`, import of the other old choices, defaults of screenshot shelf and break reminder, gate or remove the `MIMI_*` test switches, choose the Slint licence.

## Licences

- Fonts in `crates/app/assets` (Figtree, Nunito, Doto): SIL Open Font License, texts beside them.
- File converter: port of "converting-files" by Oskar Austegard, MIT, `crates/core/converter/LICENSE`.
- `tray.png` is the default Tauri icon (a placeholder, also in the public app). Replace it before a release.
- **Slint 1.19.1** is offered under GPL-3.0, the [Slint Royalty-free License 2.0](https://github.com/slint-ui/slint/blob/v1.19.1/LICENSES/LicenseRef-Slint-Royalty-free-2.0.md) or a paid licence. **No choice is made yet.** The royalty-free licence needs credit: the `AboutSlint` widget in an About screen, or the Slint badge on the public download page. Neither is in place. Do this before any binary is shared.
- The repository has no licence file of its own.

## How to work

1. Make your branch from `rust-native`.
2. Run the gate.
3. Open a pull request **to `rust-native`, not to `main`**. GitHub offers `main` as the base by default; change it.
