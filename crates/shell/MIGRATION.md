# From the Tauri Mimi to the native Mimi

Facts come from tauri-plugin-updater 2.14.1 and the NSIS and WiX files of the 1.1.0 build (read 2026-12-29).
No installer was built or published.

## A. Preferences (WebView2 localStorage)
Keys: `mimi.pref.{shelf,pcmoods,daily,sounds,yawn,wfx,glance,seasons,breaks,gcal_meet,gcal_alarm,lang,os_lang,
eye,focuslen,birthday,picks,kiln_n,bdayshown,nyshown}` and `mimi.conv.<source extension>`.
`os_lang` is a cache: do not move it. The Rust `lang` file also holds the language. It wins over `mimi.pref.lang`.

| Way | Good | Bad |
|---|---|---|
| 1. A last Tauri release writes a file | Exact values. Plain JSON. No new dependency. | A user who skips that release gets defaults. |
| 2. Native reads the WebView2 LevelDB | Also works for a user who skips. | Private Chromium format (log, Snappy tables, key prefixes). New dependency. The database can be locked. No test profile exists here. |

**Use way 1.** A killed or updated Mimi already lost its last localStorage write (`src/state.ts` line 21).
A file written through Rust at once does not have that delay. The reader is `src/prefs.rs`.

Bridge release (Tauri, for example 1.3.0):
1. At page start and after each change, send all `mimi.pref.*` and `mimi.conv.*` strings to a command.
2. The command writes `%APPDATA%\com.mimi.island\page-prefs.json` through a temporary file and a rename:
   `{"version":1,"prefs":{"mimi.pref.shelf":"0"}}`
3. Do not write only at exit: the updater ends the process.
4. Publish the bridge as **Latest**, not as a pre-release. Keep it for some weeks. Then publish the native release.

Limit: the old updater jumps straight to Latest, so a late user skips the bridge and gets defaults.
This is likely for some: only 2 users took the 0.3.2 bridge, and 0.3.2 is still Latest on 2026-12-29 (HANDOFF).

Never delete `%LOCALAPPDATA%\com.mimi.island\EBWebView`. Way 2 then stays possible later.

## B. Update through the present updater
The old updater downloads `platforms.windows-x86_64.url`, checks the v2 signature, and runs it with
`/P /UPDATE /R /ARGS <arguments>`. Then it ends itself. An `.exe` is run as NSIS; an `.msi` through msiexec.

Build the native installer from the same Tauri NSIS script. Remove only the WebView2 section. Keep:
- `mimi.exe` (not `mimi-native.exe`), product `Mimi`, publisher `mimi`, identifier `com.mimi.island`.
- Folder `%LOCALAPPDATA%\Mimi`, the HKCU `Uninstall\Mimi` key, and the meaning of `/P /UPDATE /R /ARGS`.
- With these, the Run value, shortcuts, firewall rule and data folder stay correct.

The release:
- Version higher than the bridge (for example 2.0.0). Pass it to `Updater::new`. The crate version is not it.
- Sign with the v2 key. The signature must name the version. `tauri signer sign` needs `--app-version <v>`.
  Without it, the native updater refuses every later update.
- Asset address: `https://github.com/saltycookie0001-glitch/mimi/releases/download/v<v>/...`.

Running process: NSIS closes `%LOCALAPPDATA%\Mimi\mimi.exe` through Restart Manager (no question in passive mode).

MSI installs: `latest.json` has only the NSIS entry, so an MSI user gets the NSIS setup. It finds the MSI entry
(name Mimi, publisher mimi), runs `msiexec /X` (a UAC window), and installs to `%LOCALAPPDATA%\Mimi`.
`autostart::at_start` then moves the Run value. To serve MSI users apart, add `windows-x86_64-msi`.

Rollback:
- The old installer leaves no copy of the old exe.
- By update: publish a Tauri build with a **higher** version. The native updater refuses lower ones.
- By hand: run an older `setup.exe`. The script allows a downgrade. localStorage is as the bridge left it.

## Host duties at the switch
1. Use `single::claim` and remove the `MimiNativeDevMutex`. It cannot see a running Tauri Mimi.
2. Call `tour::spawn` and `whatsnew::spawn`, then `Autostart::at_start`, then make the tray.
3. After `Updater::install` returns Ok, do the exit duties and quit.
4. Call `dragout::drag_out`, `drop::attach`, `quicknote::grab` on the window's thread.
5. In the hotkey callback only queue. Then check `hotkey::gate(key, fullscreen_now(), RINGING)`.
   Send PickEnter and PickEsc to `pick::pressed`. Never call `pick::start` on the hotkey thread.

## Open risks and the test that proves each
Run all tests in Windows Sandbox or a second PC, never on the owner's installed Mimi.

| Risk | Test |
|---|---|
| A skipper of the bridge loses the choices. | Install 1.1.0, set choices, update straight to native. Expect defaults and no error. |
| The bridge file is missing or partial. | Bridge: change each switch, kill Mimi at once, compare the file with the page. |
| The native installer fails under `/P /UPDATE /R`. | Sandbox: run the 1.1.0 updater against a test feed and test key. Check one process, version, Run value, data. |
| The MSI user cancels UAC and then has two Mimis. | Install the MSI, update, press "No". List `Program Files\Mimi` and `%LOCALAPPDATA%\Mimi`. |
| A release signature has no version. | Before publish: verify the asset with `release::verify` (the ignored test shows how). |
| The current version is too low, so Tauri 1.1.0 replaces native. | Start native against the real feed. Expect "up to date". |
| "Start with Windows" changes. | With each state (on, off, off in Task Manager), update and read Run and StartupApproved. |
| An unsigned exe gets a SmartScreen or antivirus stop. | Download and install on a clean PC. |
| Users on 0.3.1 or older reject the v2 key. They need a manual `setup.exe`. | Verify the release `.sig` with the old public key. Expect a failure. |
