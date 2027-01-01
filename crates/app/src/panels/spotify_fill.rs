//! Puts the state of the music panel into SpotifyData, and gives its height.

use super::state::{self, Fault, Source, Sub, View};
use super::{Say, State, has_extras, now_position, show, with};
use crate::panels::Ctx;
use crate::{MusicRow, PanelWindow, SpotifyData};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::time::Instant;

/// The order of SpotifyData.say.
#[derive(Clone, Copy)]
// The table is the whole of SpotifyData.say, so a word that only Slint shows stands here too.
#[allow(dead_code)]
enum W {
    Music,
    Spotify,
    Browser,
    Media,
    QueueN,
    NothingOn,
    PickDevice,
    NoLike,
    LikedAdd,
    LikedDel,
    Playing,
    Moved,
    Playlist,
    PlayingHere,
    DevComputer,
    DevPhone,
    DevSpeaker,
    DevTablet,
    DevTv,
    SongOne,
    SongsFew,
    SongsMany,
    Agree,
    Copied,
    ESetup,
    ETimeout,
    EClientId,
    ELoginOpen,
    ENotConnected,
    EExpired,
    ELoginFailed,
    EBrowser,
    Offline,
    SleepOff,
    SleepIn,
    EDenied,
    EPort,
    EFile,
}

struct Words(ModelRc<SharedString>);

impl Words {
    fn get(&self, w: W) -> SharedString {
        self.0.row_data(w as usize).unwrap_or_default()
    }

    fn with(&self, w: W, mark: &str, value: &str) -> SharedString {
        self.get(w).replace(mark, value).into()
    }

    fn fault(&self, f: &Fault) -> SharedString {
        let w = match f {
            Fault::Offline => W::Offline,
            Fault::Setup => W::ESetup,
            Fault::Timeout => W::ETimeout,
            Fault::ClientId => W::EClientId,
            Fault::LoginOpen => W::ELoginOpen,
            Fault::NotConnected => W::ENotConnected,
            Fault::Expired => W::EExpired,
            Fault::LoginFailed => W::ELoginFailed,
            Fault::Browser => W::EBrowser,
            Fault::PortBusy => W::EPort,
            Fault::FileHeld => W::EFile,
            Fault::Denied(code) => return self.with(W::EDenied, "{x}", code),
            Fault::Other(text) => return text.into(),
        };
        self.get(w)
    }

    fn say(&self, s: &Say) -> SharedString {
        match s {
            Say::Fault(f) => self.fault(f),
            Say::Agree => self.get(W::Agree),
            Say::Copied => self.get(W::Copied),
            Say::NoLike => self.get(W::NoLike),
            Say::Liked(on) => self.get(if *on { W::LikedAdd } else { W::LikedDel }),
            Say::Playing(name) => self.with(W::Playing, "{name}", name),
            Say::Moved(name) => self.with(W::Moved, "{name}", name),
        }
    }

    fn sub(&self, sub: &Sub, lang: i32) -> SharedString {
        match sub {
            Sub::Text(t) => t.into(),
            Sub::Songs(n) => self.with([W::SongOne, W::SongsFew, W::SongsMany][state::plural(lang, *n)], "{n}", &n.to_string()),
            Sub::Playlist => self.get(W::Playlist),
            Sub::PlayingHere => self.get(W::PlayingHere),
            // Spotify names its device types in English.
            Sub::Device(kind) => match kind.as_str() {
                "Computer" => self.get(W::DevComputer),
                "Smartphone" => self.get(W::DevPhone),
                "Speaker" => self.get(W::DevSpeaker),
                "Tablet" => self.get(W::DevTablet),
                "TV" => self.get(W::DevTv),
                other => other.into(),
            },
        }
    }
}

/// The lyric line at the position now, and the time of the next one. While the real position is on its way, an old
/// one must not hide the line that shows (mimi-1.2 lyric-rule.ts).
fn lyric(s: &State, pos: f64) -> (Option<&str>, Option<f64>) {
    let at = state::lyric_at(&s.lyrics, pos);
    let held = s.hold_row.is_some_and(|t| Instant::now() < t) && !s.lyrics.is_empty();
    let line = at.map(|i| s.lyrics[i].1.as_str()).or(if held { s.line.as_deref() } else { None });
    let next = s.lyrics.get(at.map_or(0, |i| i + 1)).map(|l| l.0);
    (line, next)
}

// The section row over Card and Player (spotify.slint).
const ROW: f32 = 36.0;
const NAP: f32 = 100.0;
// The host cuts 10 px off the bottom of a panel (rounded corners): every page keeps that much room under its last row.
const CARD: f32 = 228.0;
const LYRIC: f32 = 32.0;
const PLAYER: f32 = 200.0;
const LIST: f32 = 114.0;
const STEPS: f32 = 272.0;

fn tall(s: &State) -> f32 {
    let list = if s.list_open && has_extras(s) { LIST } else { 0.0 };
    match s.view {
        View::Card if s.media.is_none() => ROW + NAP,
        View::Card => ROW + CARD + list + if lyric(s, now_position(s).0).0.is_some() { LYRIC } else { 0.0 },
        View::Player => ROW + PLAYER + list,
        // Two or three ways, and a line under them.
        View::Choice => (if s.media.is_some() { 240.0 } else { 180.0 }) + (if s.say.is_some() { 36.0 } else { 0.0 }),
        View::Wait => 124.0 + if s.say.is_some() { 36.0 } else { 0.0 },
        View::Steps => STEPS,
    }
}

pub fn height() -> Option<f32> {
    Some(with(|s| tall(s)))
}

pub fn fill(ui: &PanelWindow, ctx: &Ctx) {
    with(|s| {
        if !s.shown {
            show(s);
        }
        put(ui, ctx, s);
    });
}

fn put(ui: &PanelWindow, ctx: &Ctx, s: &mut State) {
    let d = ui.global::<SpotifyData>();
    let w = Words(d.get_say());
    let lang = crate::backend::Backend::words(ctx.lang);
    let media = s.media.as_ref();
    let player = s.view == View::Player;
    let (pos, duration, playing) = now_position(s);
    let extras = has_extras(s);
    d.set_view(s.view as i32);
    d.set_tall(tall(s));
    d.set_nap(media.is_none());
    d.set_has_media(media.is_some());
    d.set_media_playing(media.is_some_and(|m| m.playing));

    let (title, sub) = if player {
        match &s.remote {
            Some(r) => (SharedString::from(&r.title), SharedString::from(&r.sub)),
            None => (w.get(W::NothingOn), w.get(W::PickDevice)),
        }
    } else {
        let name: Option<SharedString> = media.map(|m| match state::source(&m.app) {
            Source::Spotify => "Spotify".into(),
            Source::Browser => w.get(W::Browser),
            Source::Other(name) => name.into(),
            Source::Unknown => w.get(W::Media),
        });
        let artist = media.map(|m| SharedString::from(&m.artist)).unwrap_or_default();
        let sub = if artist.is_empty() { name.clone().unwrap_or_default() } else { artist };
        let spotify = state::is_spotify_app(media);
        // "12 up next" on the card's list key, only with real data: the chip beside the face has no room for it.
        let count = (spotify && s.connected && s.queued > 0).then(|| w.with(W::QueueN, "{n}", &s.queued.to_string()));
        d.set_queue_count(count.unwrap_or_default());
        d.set_source(name.unwrap_or_else(|| w.get(W::Music)));
        d.set_source_spotify(spotify);
        (media.map(|m| SharedString::from(&m.title)).unwrap_or_default(), sub)
    };
    d.set_title(title);
    // On the player a short message takes the place of the artist (mimi-1.2 #s-sub).
    let said = s.say.as_ref().map(|(m, _)| w.say(m)).unwrap_or_default();
    d.set_sub(sub);
    d.set_message(said);

    d.set_has_cover(s.cover.is_some());
    d.set_cover(s.cover.clone().unwrap_or_default());
    d.set_playing(playing);
    d.set_progress(if duration > 0.0 { (pos / duration).clamp(0.0, 1.0) as f32 } else { 0.0 });
    d.set_duration(duration as f32);
    d.set_pos_text(state::fmt_time(pos).into());
    // The card shows the time left, the player the length.
    let end = if duration <= 0.0 {
        "--:--".to_owned()
    } else if player {
        state::fmt_time(duration)
    } else {
        format!("-{}", state::fmt_time(duration - pos))
    };
    d.set_end_text(end.into());
    let key = state::track_key(media);
    d.set_track(key.bytes().fold(0i32, |h, b| h.wrapping_mul(31).wrapping_add(i32::from(b))));
    let (line, next_line) = lyric(s, pos);
    let line = line.map(str::to_owned);
    d.set_has_lyric(line.is_some());
    d.set_lyric(line.as_deref().map_or_else(SharedString::default, |l| if l.is_empty() { "♪".into() } else { l.into() }));
    s.line = line;

    d.set_volume(s.volume.map_or(-1, |v| (v * 100.0).round() as i32));
    let left = state::minutes_left(s.sleep_ends, chrono::Utc::now().timestamp_millis());
    d.set_sleep_left(left as i32);
    d.set_sleep_label(if left > 0 { w.with(W::SleepIn, "{n}", &left.to_string()) } else { w.get(W::SleepOff) });

    d.set_extras(extras);
    d.set_liked(s.extras.liked);
    d.set_shuffle(s.extras.shuffle);
    d.set_repeat(s.extras.repeat as i32);
    d.set_list_open(s.list_open && extras);
    d.set_tab(s.tab as i32);
    d.set_loading(s.loading);
    d.set_list_error(s.list_fault.as_ref().map(|f| w.fault(f)).unwrap_or_default());
    if s.rows_done != s.rows_at {
        s.rows_done = s.rows_at;
        let rows: Vec<MusicRow> = s
            .items
            .iter()
            .map(|i| {
                let thumb = s.thumbs.get(&i.thumb).cloned().flatten();
                MusicRow { title: (&i.title).into(), sub: w.sub(&i.sub, lang), has_thumb: thumb.is_some(), thumb: thumb.unwrap_or_default(), active: i.active, can: i.target.is_some() }
            })
            .collect();
        d.set_rows(ModelRc::new(VecModel::from(rows)));
    }

    // When the card must draw again; 0: nothing moves.
    let mut tick = match s.view {
        View::Card if playing => state::next_tick_ms(pos, next_line),
        View::Player if playing => state::next_tick_ms(pos, None),
        View::Player if s.connected => 2000,
        _ => 0,
    };
    let sooner = |a: i32, b: i32| if a == 0 { b } else { a.min(b) };
    if s.say.as_ref().is_some_and(|m| m.1.is_some()) {
        tick = sooner(tick, 500);
    }
    if left > 0 && s.view == View::Card {
        tick = sooner(tick, 5000);
    }
    // A song change: the extras and the lyrics are read a moment later.
    for due in [s.due_extras, s.due_lyrics].into_iter().flatten() {
        tick = sooner(tick, (due.saturating_duration_since(Instant::now()).as_millis() as i32).max(100));
    }
    d.set_tick_ms(tick);
    d.set_busy(s.busy);
    d.set_fake(super::io::fake().is_some());
}
