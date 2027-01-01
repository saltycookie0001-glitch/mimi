//! Opening, changing and closing a panel, and what is put into it.

use super::{Island, alarm_on, frame::Frames, nav, shape_of};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::log::note;
use crate::motion::{self, Perch, Seat, Shape};
use crate::notice;
use crate::panel::{self, Panel};
use crate::panels::{Ctx, PANELS};
use crate::probe;
use crate::rules::{self, Leave, Press};
use crate::theme::THEMES;
use crate::win;
use slint::ComponentHandle;

impl Island {
    /// Opens a panel over the closed pet; one that is on its way out turns back. `at`: where the click was, in the
    /// panel's px.
    pub(super) fn open(&mut self, page: usize, at: (f64, f64)) {
        let now = self.now();
        let layout = match win::place(self.offset, crate::motion::canvas(shape_of(page))) {
            Ok(l) => l,
            Err(e) => return note!("open failed: {e}"),
        };
        self.hover_ends();
        self.wall_check();
        // The second click of a double click on the pet lands on the panel at the same spot: it must not close it.
        self.button = Some(Press { at: now, pos: at, view: Some(page) });
        self.pet.keep_awake(now);
        if self.panel.is_some() {
            self.page = Some(page);
            self.dwell_page(page);
            let Some(p) = &self.panel else { return };
            p.ui.set_closing(false);
            p.ui.set_page(page as i32);
            p.region(shape_of(page));
            self.content.reopen(now);
            self.windows.hide_hit();
            self.fill();
            self.aim(shape_of(page), now);
            return note!("open {} again", PANELS[page].name);
        }
        let width = (panel::WIDTH * layout.scale).round() as i32;
        let made = Panel::new((layout.x + (layout.w - width) / 2, layout.y), &THEMES[self.theme]).and_then(|p| {
            p.set_calm(self.calm);
            p.ui.set_page(page as i32);
            p.clip(self.motion.at(now));
            p.ui.show()?;
            Ok(p)
        });
        match made {
            Ok(p) => {
                self.page = Some(page);
                self.panel = Some(p);
                self.waiting = Some(now);
                self.dwell_page(page);
                self.apply_lang();
                self.fill();
                note!("open {}", PANELS[page].name);
            }
            Err(e) => note!("open failed: {e}"),
        }
    }

    /// The panel window has its first frame on screen: the body grows now.
    pub(super) fn panel_ready(&mut self) {
        let now = self.now();
        let Some(page) = self.page else { return };
        // Also for a first frame that comes after the wait has ended: only now has the window a handle.
        if let Some(p) = &self.panel {
            p.region(shape_of(page));
        }
        self.quick_ready();
        let Some(asked) = self.waiting.take() else { return };
        note!("panel ready after ms={:.1}", (now - asked) * 1000.0);
        // Not before the panel window is there, or a second click would reach the app below.
        self.windows.hide_hit();
        // A full-screen app came while the window was on its way.
        if self.host.covered {
            self.hide_all();
        }
        self.content.restart(now);
        if self.calm {
            self.motion.jump(shape_of(page), now, 0.0);
        } else {
            self.motion.open(shape_of(page), now);
        }
        self.record(now);
    }

    pub(super) fn goto(&mut self, page: usize) {
        let now = self.now();
        let Some(old) = self.page.filter(|old| *old != page) else { return };
        self.release_keys(Some(page));
        let cards = crate::panels::index(notice::HOST) == Some(page);
        match rules::leave((PANELS[old].def.hold)(), page, (PANELS[page].def.pinned)(), cards, self.parked) {
            Leave::Park => self.parked = Some(old),
            Leave::Close => (PANELS[old].def.closed)(),
            Leave::CloseBoth => {
                (PANELS[old].def.closed)();
                if let Some(parked) = self.parked.take() {
                    (PANELS[parked].def.closed)();
                }
            }
        }
        self.parked = self.parked.filter(|parked| *parked != page);
        self.page = Some(page);
        self.dwell_page(page);
        if let Some(p) = &self.panel {
            let (from, to) = (self.motion.at(now), shape_of(page));
            // Room for both sizes while the body moves; the exact region follows at the end.
            p.region(Shape { w: from.w.max(to.w), h: from.h.max(to.h), ..to });
            // `kept` goes on before the page changes and off after it: the component is never made anew.
            if let Some(parked) = self.parked {
                p.ui.set_kept(parked as i32);
            }
            p.ui.set_page(page as i32);
            if self.parked.is_none() {
                p.ui.set_kept(-1);
            }
        }
        self.content.restart(now);
        self.fill();
        self.aim(shape_of(page), now);
        note!("page {}", PANELS[page].name);
    }

    /// The content fades with the body as it shrinks; the window goes when the body is closed (frame).
    pub(super) fn close(&mut self, why: &str) {
        let now = self.now();
        // A pinned panel (a ring) stays; only a display change takes it down, and it is opened again.
        if self.pinned() && why != "display changed" {
            return;
        }
        if let Some(parked) = self.parked {
            // What a ring set aside comes back; only a display change takes the window and it with it.
            if why != "display changed" {
                return self.goto(parked);
            }
            self.parked = None;
            (PANELS[parked].def.closed)();
        }
        let Some(page) = self.page.take() else { return };
        // Before the focus rule below: the keyboard of a hotkey goes back to the app it came from.
        if why == "click outside" {
            self.forget_keys();
        } else {
            self.release_keys(None);
        }
        (PANELS[page].def.closed)();
        note!("close: {why}");
        if let Some(p) = &self.panel {
            // A click outside has chosen the next window already.
            if why != "click outside" {
                p.give_focus_back();
            }
            p.ui.set_closing(true);
        }
        // A window that never showed, or one at a screen place that may be gone, goes at once.
        if self.waiting.take().is_some() || why == "display changed" {
            self.panel = None;
        }
        self.content.close(now, self.motion.at(now).h);
        let rest = self.rest_shape();
        if self.calm {
            // The content fades first, then the body is closed.
            self.motion.jump(rest, now, 0.1);
            self.record(now);
        } else {
            self.aim(rest, now);
        }
        self.show_rest_hit();
        self.dwell_closed();
        // Cards that are not answered come back on their own page.
        if notice::waiting() && why != "display changed" {
            events::push(Ev::Cards);
        }
    }

    pub(super) fn aim(&mut self, to: Shape, now: f64) {
        if self.calm {
            self.motion.jump(to, now, 0.0);
        } else {
            self.motion.aim(to, now);
        }
        self.record(now);
    }

    /// Her face goes to the seat of the page that shows, or back to the middle. Called at every turn: the page, its
    /// view, the language or a ring may have changed (ui/shared/sections.slint says where the seat is).
    pub(super) fn seat_turn(&mut self) {
        let now = self.now();
        let seat = self.panel.as_ref().map(|p| p.ui.get_seat()).map_or_else(Seat::default, |s| Seat { x: s.x, y: s.y, left: s.left, top: s.top, w: s.w, h: s.h });
        let to = motion::seat_for(self.page.is_some() && self.waiting.is_none(), alarm_on(), seat);
        let changed = if self.calm {
            // On a close the content fades first, then the body and the face are in their places.
            self.slide.jump(to, now, if self.page.is_none() { 0.1 } else { 0.0 })
        } else {
            self.slide.aim(to, now)
        };
        if !changed {
            return;
        }
        if self.frames.is_none() {
            self.record(now);
        }
        // Her eyes look from where she will be.
        if let Some(at) = self.cursor.filter(|_| !self.glancing(now)) {
            let (dx, dy) = self.offset_from(at, self.motion.target(), Perch::rest(to));
            self.pet.glance(dx, dy, now);
        }
    }

    /// Counts the frames of the move that starts now, for the log.
    fn record(&mut self, now: f64) {
        self.frames = Some(Frames { start: now, last: now, count: 0, worst: 0.0 });
    }

    /// Reduced motion, as Windows has it now (or forced for a test).
    pub(super) fn set_calm(&mut self) {
        self.calm = self.forced_calm || !win::animations_on();
        self.pet.calm = self.calm;
        if let Some(p) = &self.panel {
            p.set_calm(self.calm);
        }
        note!("reduced motion={}", self.calm);
    }

    /// New colours for the pet (its kept body included) and the open panel.
    pub(super) fn set_theme(&mut self, theme: usize) {
        self.theme = theme;
        if let Err(e) = self.surface.set_theme(&THEMES[theme]) {
            note!("theme failed: {e}");
        }
        self.drawn = None;
        if let Some(p) = &self.panel {
            p.set_theme(&THEMES[theme]);
        }
        note!("theme {}", THEMES[theme].id);
    }

    pub(super) fn apply_lang(&self) {
        if let Some(p) = &self.panel {
            p.set_lang(Backend::words(self.lang));
        }
    }

    /// What the hooks and jobs of the panels may use.
    pub(super) fn ctx(&self) -> Ctx<'_> {
        Ctx { backend: &self.backend, glance: self.glance, lang: self.lang, theme: self.theme }
    }

    /// Puts the current data into the panel that shows; its height may follow the data.
    pub(super) fn fill(&mut self) {
        let Some(page) = self.page else { return };
        let Some(p) = &self.panel else { return };
        // Before the views change: was the owner typing when the ring began? (Its Stop key then takes no focus.)
        let ringing = alarm_on();
        if ringing && !std::mem::replace(&mut self.rang, ringing) {
            nav(&p.ui).set_was_typing(nav(&p.ui).get_in_field());
        }
        self.rang = ringing;
        (PANELS[page].def.fill)(&p.ui, &self.ctx());
        // Cards wait while an alarm rings, on whatever page.
        notice::fill(&p.ui, &self.ctx(), ringing);
        if Some(page) == crate::panels::index(notice::HOST) && !notice::waiting() && !ringing {
            events::push(Ev::Cards);
        }
        let (from, to) = (self.motion.target(), shape_of(page));
        if self.waiting.is_none() && from != to {
            // Room for both sizes while the body moves; the exact region follows at the end.
            p.region(Shape { w: from.w.max(to.w), h: from.h.max(to.h), ..to });
            let now = self.now();
            self.content.resize();
            self.aim(to, now);
        }
    }

    /// Where the pointer is in the panel, for the click rules.
    pub(super) fn pointer(&self) -> (f64, f64) {
        probe::pointer()
    }
}
