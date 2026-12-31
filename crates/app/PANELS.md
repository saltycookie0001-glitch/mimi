# How to add a panel

One panel = its own files plus one line. Below, `timer` is the example name (for two words use `focus-timer`).

1. `panels.list`: add `timer 470 224 home` = name, width, height (logical px), panel that Back returns to (optional).
   The first line stays `home`. Width up to 470, height up to 380. The window takes the tallest height.
   Home already opens these names (no change in `home.slint`): `focus colour spotify convert alarm meeting today shelf kiln system`.
2. `ui/panels/timer.slint`: `export component Timer inherits Rectangle` with its own `width` and `height` (the same numbers),
   and `export global TimerData` (data in, callbacks out). Both names are needed, even when the global is empty.
3. `ui/panels/timer.txt`: one word per line (format at the top of `gen-words.ts`). Run `bun gen-words.ts timer`.
   It writes `timer.words.slint` (global `TimerWords`, EN, RU, AZ). Do not edit that file. Do not write text in the .slint file.
4. `src/panels/timer.rs`: `pub const DEF: Def = Def { start, wire, fill, event, ..Def::NONE };` (name only what you use).
   For `focus-timer`: component `FocusTimer`, module `focus_timer`.

## Events to the UI thread

- `start(backend)` runs once when the app starts: start the core service here (`backend.dir`, `backend.emit`).
  Do not start alarms, audio or Google sync without the owner: the installed Mimi runs them already.
- `wire(ui)` runs once per new window: connect the callbacks of `TimerData` here.
- A callback never does work itself. It calls `job(move |ctx| ...)` (runs on the UI thread, then `fill` runs) or `events::push`.
- `fill(ui, ctx)` puts data into the global. `ctx`: `backend`, `glance`, `lang`, `theme`.
- `event(name, value)` gets every core event, with the panel open or not. Keep state in a `thread_local!`.
- Slow work (network, disk scan) goes on its own thread. It answers with `slint::invoke_from_event_loop` and `Ev::Core`.

## Open and close

- From Slint: `Act.open("timer")`, `Act.back()`. Esc and a click on an empty part need no code.
- The window and its globals exist only while a panel shows. Do not keep state in Slint. Put it back in `fill`.
- The window lives for a moment after a close (fade). A turn back uses the same window, so `wire` does not run again.

## Other hooks of `Def`

- `height()`: a body height that follows the data, at most the tallest row. `pinned()`: true while the panel cannot be left (a ring).
- `back()`: Back or Esc was handled inside the panel. `closed()`: the panel goes away.
- `card(ui, ctx, id)` and `answer(id, key)`: the card this panel posted (next section). The old `shown` hook is gone.

## Cards that open by themselves (`src/notice.rs`)

- `notice::post("timer", id)` queues a card ("timer" = the name in `panels.list`); `notice::retract` takes it back.
- `card` returns `notice::Card { text, keys, secs }` (0 to 2 keys; `secs: None` = until answered) or `None` to drop it.
- `answer` gets the key number, or `None` for the card's own close key, Esc or the end of `secs`.
- The card lies over the open panel, which keeps its state, or on the blank page `card-host` over a closed Mimi.
  A click outside does not close that page. Cards show one at a time, oldest first, and wait during a ring.

## Events that open a panel

- `Ev::Open(name)` shows that panel. `Ev::Show(name)` opens it only over a closed Mimi or Home.
- `Ev::Shut` is gone. For something the owner must see, post a card.

## Shared parts (`ui/shared`)

- `header.slint` (Header, Notice), `rows.slint` (Row, Toggle, Small, Step, Line), `controls.slint` (Chip, RoundKey, Switch,
  Slider, Swatch, Field, FocusBox), `tile.slint`, `list.slint` (scroll), `icons.slint`, `words.txt` (words of all panels, `Tr`).
- Change a shared file only with a new property that has a default. Another panel uses it too.
- Colours: only `K` tokens (`base.slint`), or black and white with alpha. A test fails on any other colour literal.
- Depth: `Depth { radius: 16px; }` (`skin.slint`) as the first child of a face. kind 0 raised, 1 sunk, 2 amber key, 3 lamp.
- Motion: give each block `opacity: Reveal.at(n)` (`reveal.slint`), n = 0..5 in reading order. A new animation uses
  `Reveal.calm ? 0ms : ...` as its duration. No animation that never stops.
- Content stays 10 px or more from the body edge (the cut at open and close is a straight rectangle).

## Tests and pictures

- Logic in Rust has a `#[cfg(test)]` test in its own module.
- Gate (in `mimi-native`): `cargo fmt -p mimi-app --check`, `rustfmt --check --edition 2024 crates/app/src/panels/*.rs`
  (rustfmt does not find these by itself), `cargo clippy -p mimi-app --all-targets -- -D warnings`,
  `cargo test -p mimi-app`, `cargo build -p mimi-app --release`.
- Picture of the app's own pixels: `mimi-native --open timer --theme mint --lang 2 --no-input --log-input <file>
  --dump-png <dir>` (the log switches the test messages on; `<dir>` must exist), then post `WM_TEST_DUMP`
  (0x8004, wparam N) to the window class `MimiNativeDevBody`; `dN.png` appears in `<dir>`.
  Only one instance runs at a time (a second one exits with code 2).
- The owner works on this PC. Run tests on a hidden desktop or with `--off-screen`. No `SendInput`, no `SetCursorPos`, no clipboard.
- Data folder of this build: `%APPDATA%\com.mimi.island.rust-trial`. Never open `com.mimi.island`.
