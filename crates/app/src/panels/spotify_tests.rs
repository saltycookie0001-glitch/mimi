use super::super::State;
use super::super::act::open_player;
use super::super::load::{go, on_media, on_status, show};
use super::*;
use serde_json::json;

fn m(app: &str, playing: bool, title: &str) -> Media {
    Media { title: title.into(), artist: "A".into(), app: app.into(), playing, ..Media::default() }
}

// The titles are empty in the tests that turn pages: a page with a titled song asks the network for its lyrics.
fn panel(view: View, connected: bool, media: Option<Media>) -> State {
    State { shown: true, view, connected, media, ..State::default() }
}

/// The page that an opening shows.
fn opened(connected: bool, media: Option<Media>) -> View {
    let mut s = panel(View::Choice, connected, media);
    show(&mut s);
    s.view
}

fn song(artist: &str, playing: bool) -> Option<Media> {
    Some(Media { artist: artist.into(), app: "msedge.exe".into(), playing, ..Media::default() })
}

#[test]
fn the_panel_opens_on_the_card_or_with_a_key_on_the_player() {
    for app in [None, Some("msedge.exe"), Some("spotifast.exe"), Some("Spotify.exe")] {
        for playing in [false, true] {
            let media = app.map(|app| m(app, playing, ""));
            assert_eq!(opened(false, media.clone()), View::Card, "{app:?} {playing}");
            assert_eq!(opened(true, media), View::Player, "{app:?} {playing}");
        }
    }
}

#[test]
fn a_song_that_starts_leaves_the_choice_and_the_wait() {
    for view in [View::Choice, View::Wait, View::Steps] {
        let after = if view == View::Steps { View::Steps } else { View::Card };
        for before in [None, song("a", false)] {
            let mut s = panel(View::Card, false, before);
            go(&mut s, view);
            s.base = s.media.clone();
            on_media(&mut s, song("a", true));
            assert_eq!(s.view, after, "{view:?}");
        }
    }
}

#[test]
fn the_choice_asked_for_over_a_playing_song_stays_until_another_song() {
    let mut s = panel(View::Card, false, song("a", true));
    open_player(&mut s);
    on_media(&mut s, song("a", true));
    assert_eq!(s.view, View::Choice);
    on_media(&mut s, song("b", true));
    assert_eq!(s.view, View::Card);

    // Paused and started again is a start.
    open_player(&mut s);
    on_media(&mut s, song("b", false));
    assert_eq!(s.view, View::Choice);
    on_media(&mut s, song("b", true));
    assert_eq!(s.view, View::Card);
}

#[test]
fn a_disconnect_leaves_the_player_for_the_card() {
    for media in [None, song("a", true)] {
        let mut s = panel(View::Player, true, media);
        on_status(&mut s, false);
        assert_eq!(s.view, View::Card);
    }
}

#[test]
fn waiting_ends_only_with_a_session_that_starts_to_play() {
    let mut base = None;
    assert!(!wait_step(&mut base, Some(&m("msedge.exe", false, "s"))));
    assert!(wait_step(&mut base, Some(&m("msedge.exe", true, "s"))));
    let mut base = Some(m("vlc.exe", true, "s"));
    assert!(!wait_step(&mut base, Some(&m("vlc.exe", true, "s"))), "the song that already played");
    assert!(wait_step(&mut base, Some(&m("msedge.exe", true, "other"))));
    assert!(!wait_step(&mut base, None));
    assert!(wait_step(&mut base, Some(&m("vlc.exe", true, "s"))), "none became the baseline");
}

#[test]
fn only_spotify_and_browsers_open_a_closed_mimi() {
    for app in ["Spotify.exe", "msedge.exe", "chrome", "308046B0AF4A39CB", "Arc.exe"] {
        assert!(bg_source(app), "{app}");
    }
    for app in ["vlc.exe", "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", "Search.exe"] {
        assert!(!bg_source(app), "{app}");
    }
}

#[test]
fn the_source_chip_names_the_player() {
    assert_eq!(source("Spotify.exe"), Source::Spotify);
    assert_eq!(source("MSEdge"), Source::Browser);
    assert_eq!(source("vlc.EXE"), Source::Other("vlc".into()));
    assert_eq!(source(""), Source::Unknown);
    for app in ["spotifast.exe", "SpotiFast"] {
        assert_eq!(source(app), Source::Other("Spotifast".into()));
    }
}

#[test]
fn the_time_and_the_position() {
    assert_eq!((fmt_time(0.0), fmt_time(75.9), fmt_time(f64::NAN)), ("00:00".into(), "01:15".into(), "00:00".into()));
    assert_eq!(position(10.0, true, 5.0, 12.0), 12.0);
    assert_eq!(position(10.0, false, 5.0, 100.0), 10.0);
    assert_eq!(position(10.0, true, 5.0, 0.0), 15.0);
}

#[test]
fn lyrics_are_read_and_followed() {
    let lines = parse_lrc("[ar:x]\n[00:12.50] two\n[00:01.00][00:30] one\nplain\n[00:40]");
    assert_eq!(lines, [(1.0, "one".into()), (12.5, "two".into()), (30.0, "one".into()), (40.0, String::new())]);
    assert_eq!(lyric_at(&lines, 0.0), None);
    assert_eq!(lyric_at(&lines, 0.8), Some(0));
    assert_eq!(lyric_at(&lines, 500.0), Some(3));
}

#[test]
fn the_next_draw_is_the_next_second_or_line() {
    assert_eq!(next_tick_ms(3.0, None), 1010);
    assert_eq!(next_tick_ms(3.75, None), 260);
    assert_eq!(next_tick_ms(3.0, Some(3.75)), 510);
    assert_eq!(next_tick_ms(3.0, Some(3.0)), 100);
}

#[test]
fn sleep_steps_and_minutes() {
    assert_eq!(minutes_left(0, 5), 0);
    assert_eq!((minutes_left(60_001, 0), minutes_left(60_000, 0), minutes_left(10, 20)), (2, 1, 0));
    assert_eq!((sleep_next(0, 0), sleep_next(15, 15), sleep_next(30, 12), sleep_next(60, 59), sleep_next(0, 20)), (15, 30, 60, 0, 60));
}

#[test]
fn song_counts_take_the_form_of_the_language() {
    assert_eq!([1, 2, 5, 11, 21, 22].map(|n| plural(1, n)), [0, 1, 2, 2, 0, 1]);
    assert_eq!([plural(0, 1), plural(0, 2), plural(2, 21)], [0, 2, 2]);
}

#[test]
fn spotify_replies_become_rows() {
    let p = json!({"is_playing": true, "progress_ms": 1500, "item": {"name": "n", "duration_ms": 3000, "artists": [{"name": "a"}, {"name": "b"}],
        "album": {"images": [{"url": "https://i/big"}, {"url": "https://i/mid"}]}}});
    let r = remote_from(&p).unwrap();
    assert_eq!((r.sub.as_str(), r.art.as_str(), r.position, r.duration, r.playing), ("a, b", "https://i/mid", 1.5, 3.0, true));
    assert_eq!(remote_from(&serde_json::Value::Null), None);
    let lists = playlist_items(&json!({"items": [null, {"name": "x", "uri": "u", "tracks": {"total": 3}, "images": [{"url": "http://plain"}]}]}));
    assert_eq!((lists.len(), &lists[0].sub, lists[0].thumb.as_str()), (1, &Sub::Songs(3), ""));
    let devices = device_items(&json!({"devices": [{"id": "d", "name": "PC", "type": "Computer", "is_active": true}, {"name": "no id"}]}));
    assert_eq!((devices.len(), &devices[0].sub), (1, &Sub::PlayingHere));
    assert_eq!(queue_items(&json!({"queue": vec![json!({"name": "q"}); 20]})).len(), 12);
}

#[test]
fn errors_become_words_and_a_token_reply_stays_out() {
    assert_eq!(fault("error sending request for url (https://api.spotify.com/v1/me/player)"), Fault::Offline);
    assert_eq!(fault("token 400: {secret}"), Fault::LoginFailed);
    assert_eq!(fault("Spotify login was not allowed (access_denied)."), Fault::Denied("access_denied".into()));
    assert_eq!(fault("Port 43821 is busy: in use"), Fault::PortBusy);
    assert_eq!(fault("Player command failed: Premium required"), Fault::Other("Player command failed: Premium required".into()));
}

#[test]
fn the_same_song_and_the_repeat_order() {
    assert!(same_track(" Long Title ", "long title - remaster"));
    assert!(!same_track("ab", "abc"));
    assert!(!same_track("", ""));
    assert_eq!((repeat_index("track"), repeat_index("?")), (2, 0));
}
