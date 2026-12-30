//! The blank page under a card that opened over a closed Mimi, and the card's answers (notice.rs).

use super::{Def, job};
use crate::backend::Backend;
use crate::{CardHostData, PanelWindow, notice, picker};
use slint::ComponentHandle;

pub const DEF: Def = Def {
    start: |backend| picker::load(&backend.dir),
    wire,
    height: || Some(notice::height().max(116.0)),
    // The colour picker's cards are this page's own.
    card: |ui, ctx, id| picker::card(ui, Backend::words(ctx.lang) as usize, id),
    ..Def::NONE
};

fn wire(ui: &PanelWindow) {
    ui.global::<CardHostData>().on_answer(|id, key| {
        let id = id.to_string();
        job(move |_| notice::answer(&id, usize::try_from(key).ok()));
    });
}
