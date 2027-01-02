//! The panels. One line in panels.list adds one: build.rs makes from it the module list and the table below, and the
//! page switch of the window. A panel is ui/panels/<name>.slint, ui/panels/<name>.txt and this folder's <name>.rs.
//! See PANELS.md.

use crate::backend::{Backend, Glance};
use crate::events::{self, Ev};
use crate::{PanelWindow, notice};
use serde_json::Value;

/// A row of panels.list.
pub struct Entry {
    pub name: &'static str,
    /// Size of the body, logical px.
    pub w: f32,
    pub h: f32,
    /// The panel that Back returns to; None: Back closes.
    pub parent: Option<&'static str>,
    pub def: &'static Def,
}

/// What the hooks and jobs of a panel may use, on the UI thread.
pub struct Ctx<'a> {
    pub backend: &'a Backend,
    pub glance: Glance,
    /// The language choice: 0 auto, 1 EN, 2 RU, 3 AZ.
    pub lang: i32,
    /// The chosen colour, a row of `theme::THEMES`.
    pub theme: usize,
}

/// The hooks of one panel; take the ones it does not need from `Def::NONE`.
pub struct Def {
    /// Once when the app starts: start the core service that the panel needs.
    pub start: fn(&Backend),
    /// Connects the callbacks of the panel's global. Runs once for each new window.
    pub wire: fn(&PanelWindow),
    /// Puts the data into the panel's global: when the panel shows and after each change.
    pub fill: fn(&PanelWindow, &Ctx),
    /// Every event of the core, while a panel is open or not.
    pub event: fn(&str, &Value),
    /// A height that follows the data, logical px (at most the tallest row of panels.list); None: that of the row.
    pub height: fn() -> Option<f32>,
    /// While true, this panel cannot be closed or left (a ring).
    pub pinned: fn() -> bool,
    /// While true, a click outside leaves the panel open (something typed or awaited would be lost). Esc and Back work.
    pub hold: fn() -> bool,
    /// Back or Esc inside the panel; true: done here, the panel stays.
    pub back: fn() -> bool,
    /// The panel goes away (closed, or another one takes its place).
    pub closed: fn(),
    /// The card of this id that this panel posted (notice.rs), with its words; None: nothing to say any more.
    pub card: fn(&PanelWindow, &Ctx, &str) -> Option<notice::Card>,
    /// The owner's answer to that card: the key, or None when it was closed or its time ran out.
    pub answer: fn(&str, Option<usize>),
}

impl Def {
    pub const NONE: Self = Self {
        start: |_| {},
        wire: |_| {},
        fill: |_, _| {},
        event: |_, _| {},
        height: || None,
        pinned: || false,
        hold: || false,
        back: || false,
        closed: || {},
        card: |_, _, _| None,
        answer: |_, _| {},
    };
}

/// Work that a panel's callback asks for. It runs on the UI thread, then the open panel is filled again.
pub struct Job(Box<dyn FnOnce(&Ctx)>);

impl Job {
    pub fn run(self, ctx: &Ctx) {
        (self.0)(ctx);
    }
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("..")
    }
}

impl PartialEq for Job {
    fn eq(&self, _: &Self) -> bool {
        false
    }
}

/// For a callback: queue `work` for the UI thread.
pub fn job(work: impl FnOnce(&Ctx) + 'static) {
    events::push(Ev::Job(Job(Box::new(work))));
}

include!(concat!(env!("OUT_DIR"), "/pages.rs"));

/// The body height of the page in this row: what its data asks for, at most the tallest row, which the window takes.
pub fn page_height(page: usize) -> f32 {
    let p = &PANELS[page];
    (p.def.height)().unwrap_or(p.h).min(PANELS.iter().fold(0.0, |m, p| p.h.max(m)))
}

/// The row of this name.
pub fn index(name: &str) -> Option<usize> {
    PANELS.iter().position(|p| p.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_first_and_every_parent_is_a_panel() {
        assert_eq!(index("home"), Some(0));
        assert!(PANELS.iter().all(|p| p.parent.is_none_or(|name| index(name).is_some())));
    }
}
