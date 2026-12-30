//! Home: the greeting, the weather glance, the Next alarm card and the tiles.

use super::{Ctx, Def, alarm, focus, job, kiln, shelf, spotify, update};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::host::Sig;
use crate::{HomeData, PanelWindow, picker};
use slint::ComponentHandle;

pub const DEF: Def = Def { wire, fill, height: || Some(tall(alarm::has_next(), music_tile(spotify::glance().0, spotify::listened_secs()))), ..Def::NONE };

/// mimi-1.2 menu.ts and daily-text.ts: the tile is there while a player is, or after a minute of music today.
fn music_tile(media: bool, listened: u64) -> bool {
    media || listened >= 60
}

/// mimi-1.2 home-next.ts: top bar 56, the Next alarm card 96, the tile rows, 8 below. With music there are three
/// rows of smaller tiles.
fn tall(card: bool, music: bool) -> f32 {
    56.0 + if card { 96.0 } else { 0.0 } + if music { 3.0 * 72.0 } else { 2.0 * 80.0 } + 8.0
}

fn wire(ui: &PanelWindow) {
    // The card's countdown moves while Home shows.
    ui.global::<HomeData>().on_tick(|| job(|_| {}));
    ui.global::<HomeData>().on_focus_start(|| {
        job(|_| {
            focus::start_round();
        });
    });
    ui.global::<HomeData>().on_focus_stop(|| job(|_| focus::stop_round()));
    ui.global::<HomeData>().on_pick(|| events::push(Ev::Host(Sig::PickHome)));
    // It only notes which page the music panel shows next; the tile opens it right after.
    ui.global::<HomeData>().on_music(spotify::want_card);
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let (temp, sky) = ctx.glance.weather.unwrap_or_default();
    let data = ui.global::<HomeData>();
    let (mark, name) = update::mark(ui);
    data.set_update_mark(mark);
    data.set_update_name(name);
    data.set_pick_label(picker::label(Backend::words(ctx.lang) as usize).into());
    data.set_has_weather(ctx.glance.weather.is_some());
    data.set_temp(temp);
    data.set_sky(sky);
    data.set_open_tasks(ctx.glance.open);
    data.set_done_tasks(ctx.glance.done);
    data.set_shelf_sub(shelf::home_sub(ui, Backend::words(ctx.lang)).into());
    let (kiln_sub, round) = kiln::home_sub(ui);
    data.set_kiln_sub(kiln_sub.into());
    data.set_round(round);
    data.set_focus_secs(focus::round().map_or(0, |(end, _)| ((end - focus::now_ms() + 999) / 1000) as i32));
    let card = alarm::home_card(ui, ctx.lang);
    data.set_has_next(card.is_some());
    let (name, when, led, days) = card.unwrap_or_default();
    data.set_next_name(name.into());
    data.set_next_when(when.into());
    data.set_next_led(led.into());
    data.set_next_days(days);
    let (music, playing, connected) = spotify::glance();
    let listened = spotify::listened_secs();
    data.set_has_music(music_tile(music, listened));
    data.set_has_media(music);
    data.set_listened((listened / 60) as i32);
    data.set_music_playing(playing);
    data.set_spotify_connected(connected);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_music_tile_needs_a_player_or_a_minute_of_music() {
        assert_eq!([music_tile(true, 0), music_tile(false, 59), music_tile(false, 60)], [true, false, true]);
    }

    #[test]
    fn the_height_follows_the_card_and_the_music_tile() {
        assert_eq!([tall(false, false), tall(true, false), tall(false, true), tall(true, true)], [224.0, 320.0, 280.0, 376.0]);
    }
}
