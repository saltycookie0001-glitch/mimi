# Host duties

The host is the program that uses `mimi-core`. Do these tasks.

## Start
1. Make one `events::Emit` callback and one `host::Opener` callback. The opener gets `Open::Url`, `Path` or `Reveal`.
2. Call `lang::load` before you make the tray menu. Call `system::set_window` with the HWND of Mimi.
3. Call `audio::spawn` before `alarms::spawn`. Call `spotify::init` before any Spotify function.
4. Call `tour::spawn` and `whatsnew::spawn` before you write `autostart-default-done` or the greeting marker.
5. Make one channel. Give the receiver to `media::spawn` and a clone of the sender to `sleep::spawn`.
6. Call `shelf::spawn` with the config folder and the LOCAL app data folder. It reads the clipboard. (`open_shelf` does the same without the watchers.)
7. Call the other `spawn` functions: activity (`spawn_return`), ask, breaks, calendar, focus, pcstate, stats, status, todo, weather.

## While Mimi runs
- Clipboard history: call `clipboard::start` once at start, but never in a test run (it reads the user's clipboard). Without it
  `set_on` does nothing. On the event `clipboard` read `items` and `is_on` again. Call `clipboard::copy` off the UI thread.
- One thread calls the event callback, in send order. Return fast. A panic there is logged and that event is lost.
- While `alarms::RINGING` is true, show Mimi, also over full-screen apps.
- When a full-screen app hides Mimi, call `calendar::watch::pause`.
- `calink-found` can arrive after `calink_stop` returned. Ignore it when the dialog is closed.
- Call `sysmon::sysmon_start` and `sysmon_stop` with the System panel. Media actions go into the channel.
- `beam_start` needs `dropped`: true only for a path that the user dropped on Mimi. Never trust a path from the page.
- Call shelf, ask, beam, clipboard, `convert_browse` and `shelf_ocr_fix` functions off the UI thread. `convert_browse` needs your file dialog.
- Run each async core function on `async_runtime` (`block_on` or `spawn`). They need its tokio runtime.
- When your own Spotify connect fails (tray), send `spotify-error` to the page.
- After a held `focus.json` is free again, no event is sent. Call `focus_status` when you show the panel.
- Do not log an opened URL or a returned error. A login URL has a one-time state. A Spotify token error has the server text.

## Exit
1. Call `shelf::beam::cmd::shutdown`.
2. Call `audio::restore_blocking` (300 ms). Call `spotify::flush_pending` (1.5 s): false means a new login is needed.
3. Call `events::flush` last, and check the result. Do not hold a thread that the callback needs.

## Build
- Keep `panic = "unwind"`. The callback guard and the picture converter need it.

## Not ported (the host must supply it)
- Window: position, click-through, cursor watch, full-screen watch, file drop, copy-only drag-out (`shelf::drag_path` gives the file).
- Tray menu, hotkeys, autostart, updater, settings panel, opener and file dialog.
- Modules `pick`, `quicknote`, `winwatch`, `testemits`.
