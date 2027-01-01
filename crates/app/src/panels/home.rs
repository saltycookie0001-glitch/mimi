//! More (the page "home"): the next alarm, what has no icon in the section row, and a foot line.

use super::{Ctx, Def, alarm, job, spotify, update};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::host::Sig;
use crate::{HomeData, PanelWindow, picker};
use slint::ComponentHandle;
use std::cell::Cell;

pub const DEF: Def = Def { wire, fill, height: || Some(tall(WEATHER.get() || spotify::listened_secs() >= 60)), ..Def::NONE };

thread_local! {
    /// The last fill had weather: `height` sees no `Ctx`.
    static WEATHER: Cell<bool> = const { Cell::new(false) };
}

/// The section row and two lines of items; the foot line adds 28.
fn tall(foot: bool) -> f32 {
    if foot { 184.0 } else { 156.0 }
}

fn wire(ui: &PanelWindow) {
    // The alarm's countdown moves while the page shows.
    ui.global::<HomeData>().on_tick(|| job(|_| {}));
    ui.global::<HomeData>().on_pick(|| events::push(Ev::Host(Sig::PickHome)));
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let (temp, sky) = ctx.glance.weather.unwrap_or_default();
    let data = ui.global::<HomeData>();
    let (mark, name) = update::mark(ui);
    data.set_update_mark(mark);
    data.set_update_name(name);
    data.set_pick_label(picker::label(Backend::words(ctx.lang) as usize).into());
    WEATHER.set(ctx.glance.weather.is_some());
    data.set_has_weather(ctx.glance.weather.is_some());
    data.set_temp(temp);
    data.set_sky(sky);
    let card = alarm::home_card(ui, ctx.lang);
    data.set_has_next(card.is_some());
    let (name, when, day, led) = card.unwrap_or_default();
    data.set_next_name(name.into());
    data.set_next_when(when.into());
    data.set_next_day(day.into());
    data.set_next_led(led.into());
    data.set_listened((spotify::listened_secs() / 60) as i32);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_foot_line_adds_to_the_height() {
        assert_eq!([tall(false), tall(true)], [156.0, 184.0]);
    }
}
