//! The keys of the panel: transport, seek, volume, sleep, like, the list and the connect buttons.

use super::load::{go, load_extras, load_lyrics, load_tab, poll};
use super::state::{self, REPEAT, Target, View};
use super::{Extras, Say, State, io, now_position, say, with};
use io::Tag;
use mimi_core::events::Emit;
use mimi_core::spotify;
use std::time::{Duration, Instant};

/// -1 previous, 0 play or pause, 1 next.
pub(super) fn transport(key: i32) {
    with(|s| {
        if s.view != View::Player {
            return io::media_key(["prev", "toggle", "next"][(key.clamp(-1, 1) + 1) as usize].into());
        }
        s.hold = Some(Instant::now() + Duration::from_millis(800));
        s.now_seq += 1;
        if key == 0 {
            let (at, _, playing) = now_position(s);
            if let Some(r) = &mut s.remote {
                (r.position, r.playing) = (at, !playing);
                s.remote_at = Some(Instant::now());
            }
            io::api(Tag::Control, "PUT", format!("/me/player/{}", if playing { "pause" } else { "play" }), None);
        } else {
            io::api(Tag::Control, "POST", format!("/me/player/{}", if key > 0 { "next" } else { "previous" }), None);
        }
    });
}

pub(super) fn seek_remote(secs: f64) {
    io::api(Tag::Control, "PUT", format!("/me/player/seek?position_ms={}", (secs * 1000.0).round() as u64), None);
}

/// The arrow keys on the bar.
pub(super) fn seek_by(secs: f64) {
    let (at, duration, _) = with(|s| now_position(s));
    if duration > 0.0 {
        seek((at + secs) / duration);
    }
}

/// `to`: the part of the song, 0..1.
pub(super) fn seek(to: f64) {
    with(|s| {
        let (_, duration, _) = now_position(s);
        if duration <= 0.0 || !to.is_finite() {
            return;
        }
        let secs = to.clamp(0.0, 1.0) * duration;
        if s.view == View::Player {
            s.hold = Some(Instant::now() + Duration::from_millis(800));
            s.now_seq += 1;
            if let Some(r) = &mut s.remote {
                r.position = secs;
                s.remote_at = Some(Instant::now());
            }
            seek_remote(secs);
        } else if let Some(m) = &mut s.media {
            m.position = secs;
            s.media_at = Some(Instant::now());
            io::media_key(format!("seek:{secs:.2}"));
        }
    });
}

pub(super) fn volume_step(s: &mut State, step: i32) {
    // A touchpad sends many small events.
    if s.wheel.is_some_and(|t| t.elapsed() < Duration::from_millis(60)) {
        return;
    }
    s.wheel = Some(Instant::now());
    io::volume(Some(if step > 0 { 0.04 } else { -0.04 }));
}

pub(super) fn sleep_click(emit: &Emit) {
    with(|s| {
        let left = state::minutes_left(s.sleep_ends, chrono::Utc::now().timestamp_millis());
        let next = state::sleep_next(s.sleep_picked, left);
        if let Some(ends) = io::sleep_set(emit, next) {
            (s.sleep_ends, s.sleep_picked) = (ends, next);
        }
    });
}

/// Shows the new value at once, sends it, and puts the old value back only if this was the last click.
pub(super) fn set_extra(s: &mut State, next: Extras, method: &'static str, path: String) {
    s.click_seq += 1;
    s.undo = Some(std::mem::replace(&mut s.extras, next));
    io::api(Tag::Set(s.click_seq), method, path, None);
}

pub(super) fn like(s: &mut State) {
    if s.extras.uri.is_empty() {
        return say(s, Say::NoLike);
    }
    let on = !s.extras.liked;
    let path = format!("/me/library?uris={}", spotify::enc(&s.extras.uri));
    let next = Extras { liked: on, ..s.extras.clone() };
    set_extra(s, next, if on { "PUT" } else { "DELETE" }, path);
    say(s, Say::Liked(on));
}

pub(super) fn shuffle(s: &mut State) {
    let on = !s.extras.shuffle;
    let next = Extras { shuffle: on, ..s.extras.clone() };
    set_extra(s, next, "PUT", format!("/me/player/shuffle?state={on}"));
}

pub(super) fn repeat(s: &mut State) {
    let state = (s.extras.repeat + 1) % REPEAT.len();
    let next = Extras { repeat: state, ..s.extras.clone() };
    set_extra(s, next, "PUT", format!("/me/player/repeat?state={}", REPEAT[state]));
}

pub(super) fn toggle_list(s: &mut State) {
    s.list_open = !s.list_open;
    if s.list_open {
        load_tab(s);
    }
}

pub(super) fn pick_tab(s: &mut State, tab: usize) {
    // The key of a list opens it.
    s.list_open = true;
    s.tab = tab;
    load_tab(s);
}

pub(super) fn pick_row(s: &mut State, row: usize) {
    let Some(item) = s.items.get(row) else { return };
    let (name, target) = (item.title.clone(), item.target.clone());
    let (path, body, playlist) = match target {
        Some(Target::Playlist(uri)) => ("/me/player/play", serde_json::json!({ "context_uri": uri }), true),
        Some(Target::Device(id)) => ("/me/player", serde_json::json!({ "device_ids": [id], "play": true }), false),
        None => return,
    };
    io::api(Tag::Pick(playlist, name), "PUT", path.into(), Some(body));
}

/// "Open player" of the nap card and the Spotify source chip: the player with a key login, else the choice.
pub(super) fn open_player(s: &mut State) {
    if s.connected {
        go(s, View::Player);
    } else if s.view == View::Choice {
        go(s, View::Card);
    } else {
        s.from_choice = false;
        go(s, View::Choice);
    }
}

pub(super) fn web(s: &mut State) {
    // A double click opens the browser once.
    if s.opened.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) {
        return;
    }
    s.opened = Some(Instant::now());
    // The waiting page shows at once; a browser that does not open brings the old page back (Reply::Web).
    if s.view != View::Wait {
        s.base = s.media.clone();
        s.web_from = s.view;
        go(s, View::Wait);
    }
    io::web_open();
}

pub(super) fn connect(s: &mut State, id: &str) {
    if s.busy {
        return;
    }
    s.busy = true;
    say(s, Say::Agree);
    io::connect(id.to_owned());
}

/// The page asks: the time moved, a message may end, the player page asks Spotify every 2 s.
pub(super) fn tick(s: &mut State) {
    let now = Instant::now();
    if s.due_lyrics.take_if(|t| now >= *t).is_some() {
        load_lyrics(s);
    }
    if s.due_extras.take_if(|t| now >= *t).is_some() {
        load_extras(s);
    }
    if s.say.as_ref().is_some_and(|(_, until)| until.is_some_and(|t| Instant::now() >= t)) {
        s.say = None;
    }
    if s.view == View::Player && s.polled.is_none_or(|t| t.elapsed() >= Duration::from_millis(1900)) && s.hold.is_none_or(|t| Instant::now() >= t) {
        poll(s);
    }
}
