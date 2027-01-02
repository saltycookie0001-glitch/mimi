# Mimi 1.2.0 (Tauri) against Mimi native (Rust): comparison from code, 2026-12-31

Sources: O = the Tauri app 1.2.0 (branch `main` of this repository, paths from its root; `O src/...` and `O index.html`). N, S, D = three states of the port's `crates/` folder at the time of the comparison: N = the port's main line, S = the strips work, D = the data-safety work. All three are merged in this branch.
No build and no run. A line number is an anchor, not the full code. "-" or no number means the file or symbol only.

**This is a snapshot. Later commits of this branch changed these rows** (see the commit log; runtime behaviour not verified):
- Closed: the wheel over closed Mimi turns the volume. The alarm, focus, volume and music strips are present.
- Home: it is now the More page, with flat items in place of tiles. It has no focus key; Focus is in the section row.
- Settings: `--autostart` is accepted. Controls that cannot work are hidden.
- Data: shelf pictures use the local folder.
- Logs: there is a small run log.
- Names: the data folder is now `com.mimi.island.rust-trial` and the credential names start with `mimi-trial.`.

Counts (42 rows): PARTLY 12, MISSING 21, UNEXPLAINED 6, INTENTIONAL 3.

## Differences

| Area | Difference | Mark | 1.2.0 | Rust | User effect | Size |
|---|---|---|---|---|---|---|
| Closed | Mouse wheel changes Windows volume over closed Mimi and most panels | PARTLY | O src/music.ts:202 | N app/src/island/strip.rs (closed); app/ui/panels/spotify.slint and volume.slint | Wheel works over closed Mimi, the music panel and the volume panel, not over the other panels | M |
| Closed | Music strip (title, time, prev/play/next, cover, lyric line) | PARTLY | O src/strip-util.ts:7; src/strip.ts:31 | S app/STRIPS.md; S app/src/strip.rs | Cover, title and level bars only: no time, keys or lyric line; a click opens Music | L |
| Closed | Happy eyes, bob and surprised look while music plays | MISSING | O src/main.ts:119,148 | N app/src/pet/mod.rs:106 (only a pat) | Mimi does not react to music | M |
| Closed | Stroke to pet (4 left-right turns) | MISSING | O src/main.ts:237 | N no caller | Petting by movement is gone; face click still works | S |
| Closed | Update pill and dot on closed Mimi | MISSING | O src/strip.ts:15 | S app/STRIPS.md:24 | Closed Mimi does not show an update | S |
| Closed | Volume strip trigger: any outside volume change (1.2: only the wheel over Mimi) | UNEXPLAINED | O src/strip.ts:15 | S shell/src/volume.rs:94; S app/STRIPS.md:24 | Strip appears on keyboard volume keys | S |
| Closed | Long strip title slides once; Rust cuts with ... | UNEXPLAINED | O src/strip.ts:31 | S app/STRIPS.md:24 | Long alarm label is cut | S |
| Closed | No digits or eye jobs in eyes | INTENTIONAL | O src/eyes.ts:33 | S app/STRIPS.md (owner 2026-12-30, ghost eyes) | Eyes stay normal | S |
| Closed | PC moods (tired, worried, offline look) | MISSING | O src/pcmood.ts:12 | N app/ui/panels/settings.slint:208 (hidden) | No mood changes | M |
| Closed | Wake-up yawn | MISSING | O src/yawn.ts:28 | N app/ui/panels/settings.slint:211 (hidden) | No yawn | S |
| Closed | Weather effects (rain, snow, confetti) | MISSING | O src/fx.ts:89 | N app/ui/panels/settings.slint:212 (hidden) | No effects | M |
| Closed | Seasonal looks | MISSING | O src/seasons.ts:37 | N app/ui/panels/settings.slint:214 (hidden) | No hats or shades by season | M |
| Closed | Birthday setting, party hat, New Year confetti | MISSING | O src/seasons-settings.ts:22 | N shell/src/prefs.rs:21 read, no use; app/ui/panels/settings.slint:215 (hidden) | Birthday is ignored | M |
| Closed | Small sounds (open, close, pet, notice) | MISSING | O src/sounds.ts:10 | N app/ui/panels/settings.slint:210 (hidden) | Silent UI and silent notices | M |
| Home | Focus key starts a round at once; X stops it on Home | PARTLY | O src/focus.ts:23; index.html:47 | N app/ui/panels/home.slint (no focus key) | Open Focus from the section row to start or stop | S |
| Home | Wi-Fi/cable/offline chip | MISSING | O src/status.ts:89; index.html:46 | N core/src/status.rs:63 spawn has no caller | No network chip | M |
| Home | Headphone battery chip (Home and music card) | MISSING | O src/status.ts:98 | N core/src/status.rs:63 spawn has no caller | No battery level | M |
| Notices | Offline / back online, headphones connected, low battery | MISSING | O src/status.ts:89,98; src-tauri/src/lib.rs:440 | N core/src/status.rs:63 spawn has no caller | No warnings | M |
| Notices | Daily hello and evening music recap | MISSING | O src/daily.ts:31 | N app/src/panels/spotify.rs:160 counts only | No hello, no recap | M |
| Notices | A click on Music with nothing playing says today's numbers | MISSING | O src/daily.ts:24; src/main.ts:289 | N app/ui/shared/sections.slint:62 (the Music icon) opens the card | Card opens instead of recap | S |
| Notices | Greeting voice at Windows start | MISSING | O src/voice.ts:23; src-tauri/src/greeting.rs:9 | N app/src/island/host.rs:76,256 (greyed) | No voice | M |
| Notices | First-start tour and Show again | MISSING | O src/tour.ts:37 | N app/ui/panels/settings-accounts.slint:77 (hidden) | New users get no tips | M |
| Notices | What's new after update (only when UPDATES is set) | PARTLY | O src/whatsnew.ts:6 | N app/src/panels/update.rs:151 | Off in trial; not verified in a real update | S |
| Settings | Eye colour (6 swatches) | MISSING | O src/eyecolor.ts:22 | N shell/src/prefs.rs:24 read, no setting | Chosen eye colour is lost | S |
| Settings | Mimi colour, 7 themes of 1.2.0 plus Night (the new default) | INTENTIONAL | O none | N app/ui/panels/settings.slint:241 (owner: colour setting) | New | S |
| Settings | Weather: Use my location | MISSING | O src/weather-settings.ts:68 | N app/ui/panels/settings-accounts.slint:48 | Must type the city | S |
| Settings | Weather unit: F for US, LR, MM; Rust always C | PARTLY | O src/weather-util.ts:51 | N app/src/panels/settings.rs:208 | Wrong unit for US users; saved unit not imported (not verified) | S |
| Settings | Weather search messages (searching, none found, error) | PARTLY | O src/weather-settings.ts:37 | N app/src/panels/settings.rs:191-201 sends only the list | Empty list gives no reason (slint text not verified) | S |
| Settings | Screenshot shelf default: 1.2 on, Rust off without a file | UNEXPLAINED | O index.html:259 (data-def="1") | N app/src/backend.rs:120 | Snips are not kept until switched on | S |
| Settings | Break reminder default: 1.2 on, Rust off (dev choice to avoid doubles) | UNEXPLAINED | O index.html:271 (data-def="1") | N app/src/backend.rs:133 | No break reminder for new or non-imported users | S |
| Settings | Start with Windows: on by default at first install, self-repair of Run value | MISSING | O src-tauri/src/lib.rs:124 | N shell/src/autostart.rs:86 at_start has no caller | No default on; no repair after update | S |
| Settings | Run value uses --autostart; Rust rejects unknown switches and exits 1 | UNEXPLAINED | O src-tauri/src/greeting.rs:9 | N app/src/args.rs:55; shell/src/autostart.rs:1 | RELEASE BLOCKER: Mimi does not start at sign-in | S |
| Keys/Tray | Tray Check for updates / Greeting voice greyed | PARTLY | O src-tauri/src/lib.rs:161 | N shell/src/tray.rs:47,87 | Two dead items | S |
| Updater | Updates off (UPDATES = None, version 0.1.0) | PARTLY | O src-tauri/src/updater.rs:187 | N app/src/backend.rs:27 | Never updates; release must set version above 1.2.0 | S |
| Updater | No installer, exe icon or version resource (build.rs shows none; MIGRATION.md) | MISSING | O src-tauri/tauri.conf.json:5 | N app/build.rs:45; shell/MIGRATION.md B | Cannot ship | L |
| Data | page-prefs.json import reads only the dev folder; no import of eye colour, sounds, yawn, fx, seasons, moods, daily, birthday, calendar choices | PARTLY | O src-tauri/src/pageprefs.rs:84 | N app/src/import.rs:13,37; app/src/backend.rs:21 | Trial starts empty; release loses these choices | M |
| Data | Shelf pictures folder: 1.2 uses LOCALAPPDATA, Rust passes roaming data folder twice | UNEXPLAINED | O src-tauri/src/shelf.rs:73 | N app/src/panels/shelf.rs:99-100 | RELEASE BLOCKER: old shelf pictures not found | S |
| Logs | No log unless --log-input, and that switch also makes tray and hotkeys fake | PARTLY | O stderr only | N app/src/log.rs:10; app/src/host.rs:80 | A trial fault leaves no log | S |
| Ask | Ask Mimi | INTENTIONAL | O index.html:59 | N app/ui/shared/act.slint:3 (owner skipped 2026-12-30) | No Ask | L |
| Music | Music card pops for 2.6 s on a new song | MISSING | O src/music.ts:61; src/menu-rule.ts:11 | N app/src/panels/spotify.rs:267, spotify_load.rs:117 show only for setup and login wait | No song peek | M |
| Settings | Disconnect Spotify key in Settings (tray still has it) | PARTLY | O src/settings.ts:85 | N app/ui/panels/settings-accounts.slint (row has only Open); app/src/island/host.rs:249 | Sign out only from the tray | S |
| Converter | Progress island and result ticket on closed Mimi; Rust shows a 20 s card with Open and Folder, no Close key | PARTLY | O index.html:459; src/convert.ts:245-250 | N app/src/panels/convert.rs:313,556 | Different feedback; progress on closed Mimi not verified | S |

## Better in Rust (not counted)
Branch D (safety): Spotify token kept, shelf changes kept over exit, save notices, damaged stats file set aside (D core/src/spotify/store.rs:24; D core/src/shelf/save.rs; D app/src/panels/alarm_actions.rs:273). Not run here.

## Panel controls matched (1.2.0 handler against Rust action, names only)
- Today and all tasks: add, done, untick, focus, stop, not yet, later, tomorrow, snooze, edit, save, cancel, delete, pin, show done, undo, example: matched.
- Kiln: pieces, select, shelf, try on, wear, start, stop, skip, again: matched.
- Shelf: note, copy, delete, pin, open, drag, convert chips, text (OCR), fix, from phone, adapter, copy link, stop, wheel scroll: matched.
- Converter: browse, format tiles, more, install, cancel, open, folder, back: matched. Ticket Close: see table.
- Alarm list, editor and ring: new, edit, on/off, fold, connect calendar, time and day steps, wheel, repeat, quick minutes, save, cancel, delete, Google check, join, stop, snooze: matched.
- Meeting and calendar link: Google setup and login, form, length, Meet link, create, open, copy, list, join, provider, open, paste, connect, reject, look again, remove, logout: matched.
- Music and Spotify: previous, play, next, seek, volume wheel, sleep, like, shuffle, repeat, queue, playlists, devices, web, developer key, dashboard, copy, connect: matched.
- System: tiles only; no controls. Home (the More page): gear, picker and next-alarm card matched; flat items replace the tiles, and there are no focus keys (table).
Runtime behaviour of these controls: not verified.

## Present in Rust code (matched by name and wiring, not by use)
Eyes follow, blink, sleep, window glance, tuck and pull, drag to tuck. Panels: Today and all tasks, focus, Kiln, alarms and ring, meeting and calendar link and Google, shelf (pin, delete, open, convert, copy, OCR fix, phone send and receive), converter and tool install, system, music and Spotify, settings, update. Alarm and countdown and timer strips (S). Picker. EN, RU, AZ. Full-screen hide.

## Not verified
Runtime behaviour of every control. Text of the 10 and 2 minute warnings. Month names (open item says not translated). Real hotkeys, tray, drag, DPI, second monitor, focus return, sound, logins, media.

## Rust controls that do nothing or are not available
Visible: tray "Greeting voice" (always grey); tray "Check for updates" (grey, UPDATES None); Settings "Updates" key (off: "only installed"); Settings "Start with Windows" (off in a trial copy, by design).
Hidden by Offer (app/ui/shared/act.slint:3,5), shown they would say "Not available yet": Greeting voice, PC moods, Daily hello, Small sounds, Wake-up yawn, Weather effects, Seasonal looks, Birthday, Tour, Ask Mimi.

## Test and development names to change before release
- Trial-only isolation, change for release: credential names mimi-dev.*, data folder native-dev, position -500 px.
- Second start exits without waking the first (single::claim not used).
- Exe and package: mimi-native (N app/Cargo.toml:3,8), version 0.1.0.
- FOLDER "com.mimi.island.native-dev" and CALENDAR_SPACE "mimi-dev." (N app/src/backend.rs:21,24). A test couples them.
- Mutex MimiNativeDevMutex; use single::claim (N app/src/main.rs:50).
- DEFAULT_X -500 (main.rs:38). UPDATES None (backend.rs:27). Shelf local folder (panels/shelf.rs:99-100).
- Messages "mimi-native runs already" and "mimi-native: ..."; usage text (args.rs).
- Test switches and MIMI_* variables are read by the release exe (host.rs:80, main.rs drivers, about 30 MIMI_* names). Remove or gate them. Not all were checked for debug-only gates.

## Trial beside the installed 1.2.0
Separate: data folder, calendar and Google credential names, mutex, Spotify token file, Run key (a non-installed exe cannot change it), updater (off), shelf folder.
No code blocker to run both. Risks:
1. Hotkeys go to the program that starts first. Keep 1.2.0 running, and do not restart it during the trial.
2. Two tray icons with the same picture and the same tooltip "Mimi" (shell/src/tray/win.rs:20).
3. Spotify login uses port 43821 in both (core/src/spotify/login.rs:12). Do not log in on both at the same time. A new login in one app may affect the other (not verified).
4. The same calendar or alarm in both gives two rings and two volume changes. Both react to media keys and volume.
5. If Screenshot shelf is on, both keep each snip.
6. Do not start the trial with --open, --theme, --log-input or other test switches, or with MIMI_TEST_MUTE: tray and hotkeys become fake. --x and --lang are safe.
7. Phone transfer may cause a firewall question for the new exe (not verified).
8. Temp cleanup removes "mimi-conv-*" folders older than one day (core/src/convert/run.rs:24); low risk.

## Must fix before release
--autostart; Autostart::at_start and single::claim; shelf LOCAL folder; names above; installer, icon, version, UPDATES; import of the other choices; defaults for shelf and breaks; remove test switches.

## Real-click list
1. Start the trial with no switches. Leave the old Mimi on.
2. Click Mimi, then click an empty part to close.
3. Drag her up, then pull the line down.
4. Turn the wheel on closed Mimi and on the music panel.
5. Play a song. Open Music. Press play, next and seek.
6. Make an alarm in 2 minutes. Press Snooze, then Stop.
7. Add a task, mark it done, restart, check it.
8. Start and stop a focus round.
9. Turn on Screenshot shelf. Take a snip. Drag it into a folder.
10. Drop a picture on closed Mimi and convert it.
11. Send a file to your phone.
12. Connect one calendar and join a meeting.
13. Change colour and language, restart, check both.
14. Open a full-screen video. Mimi must hide.
15. Use the tray: Settings and Quit.
