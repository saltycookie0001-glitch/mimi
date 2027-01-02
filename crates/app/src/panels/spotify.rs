//! The music panel, "spotify": the music card (Windows media session), the Spotify player, the
//! choice and the key setup (mimi-1.2: #card, #spot, #sp-setup). State lives here; spotify_fill.rs puts it into the
//! window; spotify_io.rs is the only door to the outside; spotify_state.rs has the rules.

use super::{Def, job};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::log;
use crate::{PanelWindow, SpotifyData};
use mimi_core::{spotify, stats};
use serde_json::Value;
use slint::{ComponentHandle, Image};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[path = "spotify_act.rs"]
mod act;
#[path = "spotify_fake.rs"]
mod fake;
#[path = "spotify_fill.rs"]
mod fill;
#[path = "spotify_io.rs"]
mod io;
#[path = "spotify_load.rs"]
mod load;
#[path = "spotify_state.rs"]
mod state;

use act::*;
use load::{go, has_extras, on_media, on_reply, on_status, show};
use state::{Fault, Item, Media, Remote, View};

pub const DEF: Def = Def { start, wire, fill: fill::fill, event, height: fill::height, hold, back, closed, ..Def::NONE };

/// A click outside keeps the key set-up open: the owner copies the Client ID from the browser, and the field keeps it.
fn hold() -> bool {
    with(|s| s.view == View::Steps)
}

/// The key setup is on screen.
pub fn in_setup() -> bool {
    with(|s| s.shown) && hold()
}

/// How long the wait for a player goes on after Mimi was closed.
const BG_WAIT: Duration = Duration::from_secs(180);
/// How long a short message stays.
const SAY: Duration = Duration::from_millis(3500);

/// A line under the keys.
#[derive(Clone, Debug, PartialEq)]
enum Say {
    Fault(Fault),
    Agree,
    Copied,
    NoLike,
    Liked(bool),
    /// The playlist that started.
    Playing(String),
    /// The device that took the music.
    Moved(String),
}

#[derive(Default, Clone, Debug, PartialEq)]
struct Extras {
    uri: String,
    liked: bool,
    shuffle: bool,
    repeat: usize,
}

#[derive(Default)]
struct State {
    shown: bool,
    view: View,
    /// The page that the next opening shows instead of the rule of the tile.
    next_view: Option<View>,
    from_choice: bool,
    connected: bool,
    media: Option<Media>,
    media_at: Option<Instant>,
    /// The media session that the choice or the wait started from.
    base: Option<Media>,
    /// Mimi was closed while waiting: until when a player may still open it.
    waiting_closed: Option<Instant>,
    remote: Option<Remote>,
    remote_at: Option<Instant>,
    polled: Option<Instant>,
    /// Spotify reports the old state for a moment after a click.
    hold: Option<Instant>,
    web_match: bool,
    /// The page that "Open in browser" was pressed on.
    web_from: View,
    extras: Extras,
    list_open: bool,
    /// Esc closed the list: the next fill drops the focus.
    unfocus: bool,
    tab: usize,
    items: Vec<Item>,
    loading: bool,
    list_fault: Option<Fault>,
    /// The number of the rows shown; the model is made anew only when it changes.
    rows_at: u32,
    rows_done: u32,
    queued: usize,
    /// Numbers that drop late answers.
    now_seq: u32,
    click_seq: u32,
    load_seq: u32,
    undo: Option<Extras>,
    /// The picture that is wanted: its source and number.
    art: String,
    art_number: u32,
    cover: Option<Image>,
    thumbs: HashMap<String, Option<Image>>,
    lyrics: Vec<(f64, String)>,
    lyrics_for: String,
    /// The lyric line that shows.
    line: Option<String>,
    /// Until the real position is here (at most 3 s).
    hold_row: Option<Instant>,
    /// Players often send the title first and the artist a moment later; Spotify is also late with its player.
    due_lyrics: Option<Instant>,
    due_extras: Option<Instant>,
    volume: Option<f32>,
    wheel: Option<Instant>,
    sleep_ends: i64,
    sleep_picked: u32,
    say: Option<(Say, Option<Instant>)>,
    busy: bool,
    opened: Option<Instant>,
}

thread_local! {
    /// The tray asked for a connect: a setup page that it needs opens over any panel.
    static TRAY_ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static STATE: RefCell<State> = RefCell::new(State::default());
}

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    STATE.with_borrow_mut(f)
}

fn start(backend: &Backend) {
    if let Some(scene) = io::fake() {
        let (media, connected, view) = fake::scene(scene);
        return with(|s| {
            (s.media, s.connected, s.next_view) = (media, connected, view);
            s.media_at = Some(Instant::now());
            s.list_open = fake::open_tab(scene).is_some();
            s.tab = fake::open_tab(scene).unwrap_or(0);
            if scene == "expired" {
                s.say = Some((Say::Fault(Fault::Expired), None));
            }
        });
    }
    spotify::init(&backend.dir, &backend.emit);
    with(|s| s.connected = connected_of(&serde_json::to_value(spotify::spotify_status()).unwrap_or_default()));
    io::start_media(&backend.emit);
    // The play time of songs (media.rs feeds it).
    stats::spawn(&backend.dir);
}

fn connected_of(status: &Value) -> bool {
    status["connected"].as_bool().unwrap_or(false)
}

fn wire(ui: &PanelWindow) {
    let d = ui.global::<SpotifyData>();
    d.on_transport(|key| job(move |_| transport(key)));
    d.on_seek(|to| job(move |_| seek(f64::from(to))));
    d.on_seek_step(|step| job(move |_| seek_by(f64::from(step) * 5.0)));
    d.on_volume_step(|step| job(move |_| with(|s| volume_step(s, step))));
    d.on_sleep(|| job(|ctx| sleep_click(&ctx.backend.emit)));
    d.on_like(|| job(|_| with(like)));
    d.on_shuffle_key(|| job(|_| with(shuffle)));
    d.on_repeat_key(|| job(|_| with(repeat)));
    d.on_more(|| job(|_| with(toggle_list)));
    d.on_pick_tab(|tab| job(move |_| with(|s| pick_tab(s, tab.clamp(0, 2) as usize))));
    d.on_pick_row(|row| job(move |_| with(|s| pick_row(s, row.max(0) as usize))));
    d.on_to_player(|| job(|_| with(open_player)));
    d.on_to_card(|| job(|_| with(|s| go(s, View::Card))));
    d.on_web(|| job(|_| with(web)));
    d.on_use_key(|| {
        job(|_| {
            with(|s| {
                s.from_choice = true;
                go(s, View::Steps);
            });
        })
    });
    d.on_dashboard(|| job(|_| io::dashboard()));
    d.on_connect(|id| job(move |_| with(|s| connect(s, id.trim()))));
    d.on_copied(|| job(|_| with(|s| say(s, Say::Copied))));
    d.on_tick(|| job(|_| with(tick)));
}

fn closed() {
    with(|s| {
        if s.view == View::Wait {
            s.waiting_closed = Some(Instant::now() + BG_WAIT);
        }
        s.shown = false;
        // Pictures and lists go with the window.
        (s.cover, s.art) = (None, String::new());
        s.thumbs = HashMap::new();
        s.items = Vec::new();
        s.lyrics = Vec::new();
        s.lyrics_for = String::new();
        (s.line, s.hold_row, s.due_lyrics, s.due_extras) = (None, None, None, None);
        s.list_open = io::fake().is_some() && s.list_open;
        s.say = None;
        s.art_number += 1;
        s.load_seq += 1;
        s.now_seq += 1;
    });
}

/// The tray's "Connect Spotify" / "Disconnect Spotify". A login that fails shows in the panel as any other.
pub fn tray_toggle() {
    // A test run never opens a browser or forgets a login.
    if io::fake().is_some() || crate::host::fake() {
        return log::line(format_args!("test: spotify tray toggle"));
    }
    TRAY_ASKED.set(true);
    // The saved login is read and written here: a held file must not stop the pet.
    std::thread::spawn(|| {
        if !spotify::is_connected() {
            // No new Client ID: the saved one is used.
            return io::connect(String::new());
        }
        if let Err(e) = spotify::logout() {
            let _ = slint::invoke_from_event_loop(move || events::push(Ev::Core("spotify-error".into(), e.into())));
        }
    });
}

fn back() -> bool {
    with(|s| {
        // An open list is closed first.
        if s.list_open && has_extras(s) {
            // The focus can be on one of its rows: the window takes the keys back, or no key arrives.
            (s.list_open, s.unfocus) = (false, true);
            return true;
        }
        let inner = s.view == View::Wait || (s.view == View::Steps && s.from_choice);
        if inner {
            go(s, View::Choice);
        }
        inner
    })
}

fn event(name: &str, value: &Value) {
    match name {
        "media" => with(|s| on_media(s, state::media_from(value))),
        "music" => io::take().into_iter().for_each(|r| with(|s| on_reply(s, r))),
        "sleep-timer" => with(|s| s.sleep_ends = value.as_i64().unwrap_or(0)),
        "spotify-error" => with(|s| say(s, Say::Fault(state::fault(value.as_str().unwrap_or_default())))),
        // The player refused the Windows seek (some web players do): try the Web API.
        "seek-failed" => with(|s| {
            if s.connected && has_extras(s) {
                seek_remote(value.as_f64().unwrap_or(0.0));
            }
        }),
        "spotify-setup" => {
            with(|s| {
                s.next_view = Some(View::Steps);
                if s.shown {
                    go(s, View::Steps);
                }
            });
            // Asked from the tray: the key setup opens over whatever is open (mimi-1.2 spotify-setup.ts).
            events::push(if TRAY_ASKED.replace(false) { Ev::Host(crate::host::Sig::Setup("spotify")) } else { Ev::Show("spotify") });
        }
        "spotify-status" if connected_of(value) => {
            TRAY_ASKED.set(false);
            with(|s| on_status(s, true));
        }
        "spotify-status" => with(|s| on_status(s, false)),
        _ => {}
    }
}

/// For Home: is there a media session, does it play, and is Spotify connected.
pub fn glance() -> (bool, bool, bool) {
    with(|s| (s.media.is_some(), s.media.as_ref().is_some_and(|m| m.playing), s.connected))
}

/// For the music strip of closed Mimi: title, playing, cover address.
pub fn media_now() -> Option<(String, bool, String)> {
    with(|s| s.media.as_ref().map(|m| (m.title.clone(), m.playing, m.art.clone())))
}

/// Seconds of music today, for the foot line of More.
pub fn listened_secs() -> u64 {
    match io::fake() {
        Some("listened") => 4320,
        Some(_) => 0,
        None => mimi_core::stats::stats_today(),
    }
}

/// For Settings "Developer key": the next opening shows the three steps of the key setup.
pub fn want_steps() {
    with(|s| s.next_view = Some(View::Steps));
}

fn say(s: &mut State, what: Say) {
    // A login that waits for the browser, and an expired login, stay until the next one.
    let stays = matches!(what, Say::Agree | Say::Fault(Fault::Expired)) || s.view == View::Steps || s.view == View::Choice;
    s.say = Some((what, (!stays).then(|| Instant::now() + SAY)));
}

fn report(s: &mut State, result: Result<(), String>) {
    if let Err(e) = result {
        say(s, Say::Fault(state::fault(&e)));
    }
}

fn now_position(s: &State) -> (f64, f64, bool) {
    let since = |at: Option<Instant>| at.map_or(0.0, |t| t.elapsed().as_secs_f64());
    if s.view == View::Player {
        s.remote.as_ref().map_or((0.0, 0.0, false), |r| (state::position(r.position, r.playing, since(s.remote_at), r.duration), r.duration, r.playing))
    } else {
        s.media.as_ref().map_or((0.0, 0.0, false), |m| (state::position(m.position, m.playing, since(s.media_at), m.duration), m.duration, m.playing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_key_setup_holds_off_an_outside_click() {
        for (view, held) in [(View::Steps, true), (View::Card, false), (View::Choice, false), (View::Wait, false)] {
            with(|s| s.view = view);
            assert_eq!((DEF.hold)(), held);
        }
    }

    #[test]
    fn back_closes_an_open_list_first() {
        let media = Some(Media { app: "Spotify.exe".into(), ..Media::default() });
        for view in [View::Card, View::Player] {
            with(|s| *s = State { view, connected: true, list_open: true, media: media.clone(), ..State::default() });
            assert!((DEF.back)(), "{view:?}");
            with(|s| assert!(!s.list_open && s.view == view, "{view:?}"));
            assert!(!(DEF.back)(), "{view:?}");
        }
    }

    #[test]
    fn a_browser_that_does_not_open_brings_the_old_page_back() {
        let mut s = State { view: View::Wait, web_from: View::Choice, ..State::default() };
        s.waiting_closed = Some(Instant::now());
        on_reply(&mut s, io::Reply::Web(Err("Could not open the browser.".into())));
        assert_eq!(s.view, View::Choice);
        assert!(s.waiting_closed.is_none());
        assert!(matches!(s.say, Some((Say::Fault(_), _))));
    }
}
