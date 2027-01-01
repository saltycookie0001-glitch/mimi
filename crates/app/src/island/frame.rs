//! One frame: the size of the body now, the pose of the pet, the clip of the panel, and when to wake next.

use super::{DRAW_WAIT_SECS, Island, shape_of};
use crate::log::{self, note};
use crate::pet::{Pose, layered::Surface};
use crate::theme::THEMES;
use crate::win;
use slint::TimerMode;
use std::time::{Duration, Instant};

/// The frames of one size move, for the log.
pub(super) struct Frames {
    pub start: f64,
    pub last: f64,
    pub count: u32,
    pub worst: f64,
}

impl Island {
    /// Draws what is due and sets the next wake.
    pub(super) fn frame(&mut self) {
        // While the clock runs, other wakes (input, a draw of the panel) add no frames of their own.
        if !std::mem::take(&mut self.ticked) && self.running {
            return;
        }
        let now = self.now();
        if self.waiting.is_some_and(|asked| now - asked > DRAW_WAIT_SECS) {
            note!("panel did not draw in time");
            self.panel_ready();
        }
        let shape = self.motion.at(now);
        let moving = self.motion.moving(now) || self.slide.moving(now);
        if self.page.is_some() {
            self.pet.keep_awake(now);
        }
        self.pet.scale = self.layout.scale;
        let mut pose = Pose { perch: self.slide.at(now), ..self.pet.pose(now, shape) };
        let theme = &THEMES[self.theme];
        let light = match theme.id {
            "night" => Some(false),
            "white" => Some(true),
            _ => None,
        };
        // Calm, covered or tucked: nothing to watch.
        self.tones.fade.aim(self.tones.wanted(), now, self.calm || self.host.covered || self.tuck.on || light.is_none());
        pose.tint = self.tones.fade.tint(now, light, theme.am);
        pose.tint.off = super::alarm_on() || mimi_core::alarms::RINGING.load(std::sync::atomic::Ordering::SeqCst);
        let layout = match win::place(self.offset, self.motion.canvas(now)) {
            Ok(l) => l,
            Err(_) => self.layout,
        };
        if layout != self.layout || self.drawn.is_none() && layout.scale != self.layout.scale {
            match Surface::new(&self.factory, self.windows.visual, layout, &THEMES[self.theme]) {
                Ok(s) => (self.surface, self.layout, self.drawn) = (s, layout, None),
                Err(e) => crate::log::keep!("surface failed: {:?}", e.code()),
            }
        }
        if self.drawn != Some(pose) {
            let drawing = Instant::now();
            if let Err(e) = self.surface.present(pose) {
                // A lost device (driver reset, remote session): build the surface again.
                crate::log::keep!("surface lost: {:?}", e.code());
                if let Ok(s) = Surface::new(&self.factory, self.windows.visual, self.layout, &THEMES[self.theme]) {
                    self.surface = s;
                    crate::pet::strip::lost(pose.strip, self.surface.present(pose));
                }
            }
            if log::on() {
                let blink = pose.lid > 0 && !pose.asleep && self.drawn.is_none_or(|d| d.lid == 0);
                if blink {
                    note!("blink");
                }
                let ms = drawing.elapsed().as_secs_f64() * 1000.0;
                note!("pet frame body={:.0}x{:.0} look={:?} lid={} asleep={} draw_ms={ms:.2}", shape.w, shape.h, pose.look, pose.lid, pose.asleep);
            }
            self.drawn = Some(pose);
        }
        let closing = self.page.is_none();
        if let Some(p) = &self.panel {
            if self.waiting.is_none() {
                let (t, fade) = self.content.step(now, shape, self.motion.target(), self.calm);
                p.reveal(t, fade);
            }
            p.clip(shape);
            p.face(pose.perch);
            p.ui.set_growing(!closing && (self.waiting.is_some() || self.motion.moving(now)));
            // On the way out it takes clicks on what is left of it only.
            if closing {
                p.region(shape);
            }
        }
        // The content still comes in.
        let revealing = self.panel.is_some() && self.waiting.is_none() && self.content.busy(now);
        let moving = moving || revealing;
        if moving {
            self.record_frame();
        }
        if closing && !self.motion.moving(now) {
            // A right click or a long press on the closing panel may have given it the focus again.
            if let Some(p) = self.panel.take() {
                p.give_focus_back();
            }
        }
        if let Some(f) = &mut self.frames {
            f.worst = f.worst.max(now - f.last);
            (f.last, f.count) = (now, f.count + 1);
            if !moving && self.waiting.is_none() {
                note!("move done frames={} total_ms={:.0} worst_ms={:.1}", f.count, (now - f.start) * 1000.0, f.worst * 1000.0);
                self.frames = None;
                self.shots.save_move();
                if let (Some(page), Some(p)) = (self.page, &self.panel) {
                    p.region(shape_of(page));
                }
            }
        }
        let animating = moving || self.pet.animating(now) || self.tones.fade.busy(now);
        self.running = animating;
        self.clock.run(animating);
        self.timer.stop();
        if !animating {
            let mut next = self.pet.next_change(now);
            for at in [self.waiting.map(|asked| asked + DRAW_WAIT_SECS), self.strip.due()].into_iter().flatten() {
                next = Some(next.map_or(at, |n| n.min(at)));
            }
            if let Some(at) = next {
                // The timer only wakes the loop: the step after it draws.
                let wait = Duration::from_secs_f64((at - self.now()).max(0.001) + 0.001);
                self.timer.start(TimerMode::SingleShot, wait, || {});
            }
        }
    }
}
