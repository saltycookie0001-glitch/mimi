//! What the panel asks for when a page shows, and what it does with the answers and the media events.

use super::state::{self, Fault, Media, View};
use super::{Extras, Say, State, io, report, say};
use crate::events::{self, Ev};
use io::{Reply, Tag};
use mimi_core::{spotify, system};
use serde_json::Value;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::collections::hash_map::Entry;
use std::time::{Duration, Instant};

/// The panel shows now: pick the page and ask for what it needs.
pub(super) fn show(s: &mut State) {
    s.shown = true;
    s.waiting_closed = None;
    s.rows_done = u32::MAX;
    let view = s.next_view.take().unwrap_or_else(|| state::tile_target(s.connected));
    s.from_choice = io::fake().is_some() && view == View::Steps;
    io::volume(None);
    go(s, view);
}

/// Changes the page and loads its data.
pub(super) fn go(s: &mut State, view: View) {
    if s.view != view {
        s.say = s.say.take().filter(|(m, _)| *m == Say::Fault(Fault::Expired));
    }
    s.view = view;
    match view {
        View::Card => {
            s.web_match = false;
            let key = state::track_key(s.media.as_ref());
            if s.media.is_some() {
                io::position(key);
            }
            load_art(s);
            load_lyrics(s);
            load_extras(s);
        }
        // Only a song that starts or changes from here on takes the panel off the choice.
        View::Choice => s.base = s.media.clone(),
        View::Player => {
            load_art(s);
            poll(s);
            load_extras(s);
        }
        _ => {}
    }
    if s.list_open && s.connected && matches!(view, View::Card | View::Player) {
        load_tab(s);
    }
}

pub(super) fn on_status(s: &mut State, connected: bool) {
    let was = std::mem::replace(&mut s.connected, connected);
    if connected {
        s.waiting_closed = None;
        return;
    }
    if was {
        (s.remote, s.extras, s.web_match, s.list_open) = (None, Extras::default(), false, false);
        s.queued = 0;
        if s.shown && s.view == View::Player {
            go(s, View::Card);
        }
    }
}

pub(super) fn on_media(s: &mut State, media: Option<Media>) {
    let changed = state::track_key(s.media.as_ref()) != state::track_key(media.as_ref());
    if s.media.as_ref().map(|m| &m.app) != media.as_ref().map(|m| &m.app) {
        s.web_match = false;
    }
    s.media = media;
    s.media_at = Some(Instant::now());
    if !s.shown {
        closed_wait(s);
        return;
    }
    if changed {
        s.lyrics = Vec::new();
        s.lyrics_for = String::new();
        s.line = None;
        s.queued = 0;
    }
    match s.view {
        View::Card => {
            load_art(s);
            // The event carries the position that the player stored, which can be old.
            if s.media.is_some() {
                s.hold_row = Some(Instant::now() + Duration::from_secs(3));
                io::position(state::track_key(s.media.as_ref()));
            }
            if changed {
                s.extras = Extras::default();
                s.due_lyrics = Some(Instant::now() + Duration::from_millis(400));
                s.due_extras = Some(Instant::now() + Duration::from_millis(900));
                if s.list_open && s.connected {
                    load_tab(s);
                }
            }
        }
        // With a key login the choice stays. The key setup is never left: text may be typed there.
        View::Choice | View::Wait if (s.view == View::Wait || !s.connected) && state::wait_step(&mut s.base, s.media.as_ref()) => go(s, View::Card),
        _ => {}
    }
}

/// Closed in the middle of the wait: a player that starts opens the card, but not over a full-screen app.
pub(super) fn closed_wait(s: &mut State) {
    let Some(until) = s.waiting_closed else { return };
    if Instant::now() > until {
        s.waiting_closed = None;
    } else if s.media.as_ref().is_some_and(|m| state::bg_source(&m.app)) && state::wait_step(&mut s.base, s.media.as_ref()) {
        s.waiting_closed = None;
        if !system::fullscreen_now() {
            // Not the rule of the tile: a browser is not called Spotify, but it is what the owner waited for.
            s.next_view = Some(View::Card);
            events::push(Ev::Show("spotify"));
        }
    } else if s.media.as_ref().is_none_or(|m| !m.playing) {
        s.base = s.media.clone();
    }
}

pub(super) fn pixels(rgba: &[u8], side: u32) -> Option<Image> {
    (rgba.len() == (side * side * 4) as usize).then(|| Image::from_rgba8(SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(rgba, side, side)))
}

/// Asks for the cover of the page that shows, when it is another one.
pub(super) fn load_art(s: &mut State) {
    let wanted = match s.view {
        View::Player => s.remote.as_ref().map(|r| r.art.clone()),
        _ => s.media.as_ref().map(|m| m.art.clone()),
    };
    // The fake session has no picture of its own.
    let wanted = match io::fake() {
        Some(scene) if scene != "nocover" && s.media.is_some() => "https://fake.invalid/cover".to_owned(),
        _ => wanted.unwrap_or_default(),
    };
    if wanted == s.art {
        return;
    }
    s.art = wanted.clone();
    s.art_number += 1;
    s.cover = None;
    if wanted.starts_with("data:image/") {
        io::art(s.art_number, wanted);
    } else if wanted.starts_with("https://") {
        io::remote_art(s.art_number, wanted);
    }
}

pub(super) fn load_lyrics(s: &mut State) {
    let Some(m) = &s.media else { return };
    let key = state::track_key(Some(m));
    if m.title.is_empty() || s.lyrics_for == key {
        return;
    }
    s.lyrics_for = key.clone();
    io::lyrics(key, m.artist.clone(), m.title.clone(), m.duration);
}

/// Like, shuffle and repeat are shown for Spotify only.
pub(super) fn has_extras(s: &State) -> bool {
    s.connected && (s.view == View::Player || (s.view == View::Card && s.media.is_some() && (state::is_spotify_app(s.media.as_ref()) || s.web_match)))
}

pub(super) fn load_extras(s: &mut State) {
    if s.connected && (s.view == View::Player || (s.view == View::Card && s.media.is_some())) {
        io::api(Tag::Extras(s.click_seq), "GET", "/me/player".into(), None);
    }
}

pub(super) fn on_extras(s: &mut State, seq: u32, p: &Value) {
    if seq != s.click_seq {
        return; // the owner clicked while this was loading: keep the click
    }
    // The web player reports the browser as the app: only this PC's player with the same song gets the keys.
    if s.view == View::Card && !state::is_spotify_app(s.media.as_ref()) {
        let here = p["device"]["is_active"].as_bool() == Some(true) && p["device"]["type"] == "Computer";
        let title = s.media.as_ref().map_or("", |m| m.title.as_str());
        s.web_match = here && state::same_track(p["item"]["name"].as_str().unwrap_or_default(), title);
        if !s.web_match {
            return;
        }
    }
    let uri = if p["item"]["type"] == "track" { p["item"]["uri"].as_str().unwrap_or_default() } else { "" };
    s.extras = Extras { uri: uri.to_owned(), liked: false, shuffle: p["shuffle_state"].as_bool().unwrap_or(false), repeat: state::repeat_index(p["repeat_state"].as_str().unwrap_or_default()) };
    if !uri.is_empty() {
        io::api(Tag::Liked(seq, Value::from(uri)), "GET", format!("/me/library/contains?uris={}", spotify::enc(uri)), None);
    }
}

pub(super) fn poll(s: &mut State) {
    if !s.connected || s.view != View::Player {
        return;
    }
    s.polled = Some(Instant::now());
    s.now_seq += 1;
    io::api(Tag::Now(s.now_seq), "GET", "/me/player".into(), None);
}

pub(super) fn load_tab(s: &mut State) {
    s.load_seq += 1;
    (s.items, s.loading, s.list_fault) = (Vec::new(), true, None);
    s.rows_at += 1;
    let path = ["/me/player/queue", "/me/playlists?limit=30", "/me/player/devices"][s.tab];
    io::api(Tag::Tab(s.load_seq), "GET", path.into(), None);
}

pub(super) fn on_reply(s: &mut State, reply: Reply) {
    match reply {
        Reply::Art(number, data) if number == s.art_number => s.cover = data.and_then(|d| pixels(&d, io::SIDE)),
        Reply::Thumb(url, data) => {
            if let Some(slot) = s.thumbs.get_mut(&url) {
                *slot = data.and_then(|d| pixels(&d, io::THUMB));
                s.rows_at += 1;
            }
        }
        Reply::Lyrics(key, text) if key == s.lyrics_for => s.lyrics = text.as_deref().map(state::parse_lrc).unwrap_or_default(),
        Reply::Position(key, secs) if key == state::track_key(s.media.as_ref()) => {
            if let Some(m) = &mut s.media {
                m.position = secs;
                s.media_at = Some(Instant::now());
                s.hold_row = None;
            }
        }
        Reply::Volume(level) => s.volume = (level >= 0.0).then_some(level),
        Reply::Login(result) => {
            s.busy = false;
            match result {
                Ok(()) => {
                    s.connected = true;
                    s.say = None;
                    if s.shown {
                        go(s, View::Player);
                    }
                }
                Err(e) => say(s, Say::Fault(state::fault(&e))),
            }
        }
        Reply::Api(tag, result) => on_api(s, tag, result),
        Reply::Web(Ok(())) => {}
        Reply::Web(Err(e)) => {
            // No browser, so no player is on its way: a closed Mimi must not open for one.
            s.waiting_closed = None;
            if s.view == View::Wait {
                go(s, s.web_from);
            }
            say(s, Say::Fault(state::fault(&e)));
        }
        Reply::Dashboard(result) => report(s, result),
        _ => {}
    }
}

pub(super) fn on_api(s: &mut State, tag: Tag, result: Result<Value, String>) {
    let value = match result {
        Ok(v) => v,
        Err(e) => {
            let fault = state::fault(&e);
            match tag {
                Tag::Tab(seq) if seq == s.load_seq => {
                    (s.loading, s.list_fault) = (false, Some(fault));
                    return;
                }
                Tag::Tab(_) => return,
                Tag::Set(seq) if seq == s.click_seq => {
                    if let Some(old) = s.undo.take() {
                        s.extras = old;
                    }
                }
                _ => {}
            }
            if s.shown {
                say(s, Say::Fault(fault));
            }
            return;
        }
    };
    match tag {
        Tag::Now(seq) if seq == s.now_seq && s.hold.is_none_or(|t| Instant::now() >= t) => {
            let next = state::remote_from(&value);
            let new_song = next.as_ref().map(|r| &r.title) != s.remote.as_ref().map(|r| &r.title);
            s.remote = next;
            s.remote_at = Some(Instant::now());
            load_art(s);
            if new_song {
                s.extras = Extras::default();
                s.due_extras = Some(Instant::now() + Duration::from_millis(300));
                if s.list_open {
                    load_tab(s);
                }
            }
        }
        Tag::Extras(seq) => on_extras(s, seq, &value),
        Tag::Liked(seq, uri) if seq == s.click_seq && uri == s.extras.uri.as_str() => s.extras.liked = value[0].as_bool().unwrap_or(false),
        Tag::Tab(seq) if seq == s.load_seq => {
            s.items = match s.tab {
                0 => state::queue_items(&value),
                1 => state::playlist_items(&value),
                _ => state::device_items(&value),
            };
            s.loading = false;
            s.rows_at += 1;
            if s.tab == 0 {
                s.queued = value["queue"].as_array().map_or(0, Vec::len);
            }
            for url in s.items.iter().map(|i| i.thumb.clone()).filter(|u| !u.is_empty()).collect::<Vec<_>>() {
                if let Entry::Vacant(slot) = s.thumbs.entry(url.clone()) {
                    slot.insert(None);
                    io::thumb(url);
                }
            }
        }
        Tag::Pick(playlist, name) => {
            say(s, if playlist { Say::Playing(name) } else { Say::Moved(name) });
            if s.tab == 2 {
                load_tab(s);
            }
        }
        _ => {}
    }
}
