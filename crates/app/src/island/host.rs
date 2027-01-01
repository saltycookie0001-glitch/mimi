//! What the tray, the hotkeys, the full-screen watch and the window glance ask of the island.

use super::{Island, alarm_on};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::host::{self, Sig};
use crate::log::note;
use crate::panel;
use crate::panels::{self as table, PANELS};
use crate::picker;
use crate::theme::THEMES;
use crate::win;
use crate::{ShelfData, TodayData};
use mimi_shell::autostart::Autostart;
use mimi_shell::fullscreen::Cover;
use mimi_shell::hotkey::{self, Key};
use mimi_shell::pick;
use mimi_shell::quicknote;
use mimi_shell::tray::{Cmd, Model};
use slint::{ComponentHandle, Timer, TimerMode};
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

/// How long the eyes rest on a new window (mimi-1.2 glance.ts).
const LOOK: Duration = Duration::from_millis(1200);
/// The field gets the keyboard this long after the key, when the panel is up (mimi-1.2: 250 ms).
const GRAB_AFTER: Duration = Duration::from_millis(250);

#[derive(Default)]
pub(super) struct HostState {
    /// A full-screen app is in front: every window is hidden.
    pub covered: bool,
    /// What asked to open while covered; it is pushed again on uncover.
    held: Option<Ev>,
    /// A hotkey opened this panel and took the keyboard for it.
    quick: Option<Key>,
    /// A hotkey or the tray brought a held panel to the front: its close gives the keyboard back.
    took: bool,
    /// The eyes are on a new window until then.
    glance_until: f64,
    /// Counts the grabs, so that the panel sees a change.
    grabs: i32,
    /// Closes the shelf of a saved quick note.
    note_end: Timer,
}

fn ringing() -> bool {
    mimi_core::alarms::RINGING.load(SeqCst)
}

fn page_of(key: Key) -> &'static str {
    if key == Key::Note { "shelf" } else { "today" }
}

fn focus_later() {
    Timer::single_shot(GRAB_AFTER, || events::push(Ev::Host(Sig::Focus)));
}

/// Is the quick panel of this key still the one that shows?
fn still_on(key: Key, page: Option<usize>) -> bool {
    let name = page.map(|p| PANELS[p].name);
    name == Some(page_of(key)) || key == Key::Today && name == Some("today-all")
}

impl Island {
    /// What the tray menu shows now.
    pub(super) fn tray_model(&self) -> Model {
        let autostart = Autostart::system().ok();
        let (update_off, update) = table::update::tray();
        Model {
            ringing: ringing(),
            autostart: autostart.as_ref().is_some_and(Autostart::is_enabled),
            autostart_off: !autostart.is_some_and(|a| a.may_change()),
            voice: mimi_core::greeting::enabled(&self.backend.dir),
            // No greeting is played yet (Settings says "Not available yet"); the saved choice stays.
            voice_off: true,
            spotify: table::spotify::glance().2,
            update_off,
            update,
        }
    }

    pub(super) fn refresh_tray(&self) {
        host::set_model(self.tray_model());
    }

    /// While covered nothing opens and the mouse is not watched. True: the event is dealt with.
    pub(super) fn held_back(&mut self, ev: &Ev) -> bool {
        if !self.host.covered {
            return false;
        }
        // A ring must be seen: do not wait for the next look of the watch.
        if ringing() || alarm_on() {
            self.uncover();
            return false;
        }
        match ev {
            Ev::Open(name) => self.host.held = Some(Ev::Open(name.clone())),
            // A new snip or a player is news of that moment (mimi-1.2: it passes while she is hidden). A file that
            // the owner picked in a dialog waits.
            Ev::Show("shelf" | "spotify") => {}
            Ev::Show(name) => {
                if !matches!(self.host.held, Some(Ev::Open(_))) {
                    self.host.held = Some(Ev::Show(name));
                }
            }
            Ev::Mouse | Ev::ButtonDown(..) | Ev::Cards => {}
            _ => return false,
        }
        true
    }

    /// Hides every window that is up (again).
    pub(super) fn hide_all(&self) {
        win::set_covered(true);
        self.windows.hide_visual();
        self.windows.hide_hit();
        if let Some(p) = panel::hwnd() {
            win::set_visible(p, false);
        }
    }

    fn uncover(&mut self) {
        self.host.covered = false;
        win::set_covered(false);
        self.windows.show_visual();
        self.drawn = None;
        if self.page.is_none() {
            self.show_rest_hit();
        }
        if let Some(p) = panel::hwnd() {
            win::set_visible(p, true);
        }
        if let Some(ev) = self.host.held.take() {
            events::push(ev);
        }
        events::push(Ev::Cards);
        note!("full screen gone");
    }

    fn cover(&mut self, cover: Cover) {
        match cover {
            Cover::Hide if ringing() || alarm_on() => {}
            Cover::Hide => {
                if !std::mem::replace(&mut self.host.covered, true) {
                    note!("full screen: hidden");
                }
                // No magnifier over a game or a video.
                picker::give_way();
                self.hide_all();
            }
            Cover::Show if self.host.covered => self.uncover(),
            // A show that Windows lost (lock screen, sleep).
            Cover::Show => {
                self.windows.show_visual();
                if self.page.is_none() {
                    self.show_rest_hit();
                }
            }
        }
    }

    pub(super) fn host(&mut self, sig: &Sig, now: f64) {
        match *sig {
            Sig::Tray(cmd) => self.tray(cmd),
            Sig::Key(key) => self.hotkey(key),
            Sig::Cover(cover) => self.cover(cover),
            Sig::TestCover(full) => {
                host::pause_watch();
                self.cover(if full { Cover::Hide } else { Cover::Show });
            }
            Sig::Glance(x, y) => self.glance_at((x, y), now),
            // Back to the cursor, which again does not count as the owner being there.
            Sig::GlanceEnd => {
                if now >= self.host.glance_until
                    && let Some(at) = win::cursor_pos()
                {
                    let (dx, dy) = self.face_offset(at, now);
                    self.pet.glance(dx, dy, now);
                }
            }
            Sig::Unhover => self.unhover(),
            Sig::TestVolume(percent) => self.strip_event("volume", &(f64::from(percent) / 100.0).into()),
            Sig::TestPick(what) => picker::test(what),
            Sig::Picked(ref hex) => picker::done(hex.clone()),
            Sig::Copied(ref hex, ok) => picker::copied(hex.clone(), ok),
            // The Home key of the picker: the menu would cover colours near the top of the screen.
            Sig::PickHome => {
                if !alarm_on() {
                    self.close("colour picker");
                    self.pick_colour();
                }
            }
            Sig::Setup(name) => {
                if !self.keeps_held() {
                    self.untuck(false);
                    events::push(Ev::Open(name.into()));
                }
            }
            Sig::Grab => self.grab(),
            Sig::Focus => self.focus_field(),
            Sig::Refresh => self.refresh_tray(),
            Sig::CloseNote => {
                // Still the quick shelf: the owner may have moved on.
                if self.host.quick == Some(Key::Note) && still_on(Key::Note, self.page) {
                    self.close("note done");
                }
            }
            Sig::NoteDone(saved) => {
                if self.host.quick == Some(Key::Note) {
                    // A moment to read "Saved".
                    let wait = Duration::from_millis(if saved { 700 } else { 0 });
                    self.host.note_end.start(TimerMode::SingleShot, wait, || events::push(Ev::Host(Sig::CloseNote)));
                }
            }
        }
    }

    /// A panel that holds (or one that a ring set aside) is not replaced: it comes to the front instead.
    pub(super) fn keeps_held(&mut self) -> bool {
        // Every ask of a key or the tray comes through here: the panel is no longer a passing one.
        self.hover_ends();
        let holds = self.page.is_some_and(|p| (PANELS[p].def.hold)());
        if !crate::rules::keeps_held(holds, self.parked.is_some()) {
            return false;
        }
        // Not over a ring (its keys must not take typed ones) or a full-screen app.
        if !alarm_on()
            && !self.host.covered
            && let Some(window) = panel::hwnd()
        {
            if host::fake() {
                note!("test: held panel to the front");
            } else {
                quicknote::grab(window.0 as isize);
            }
            self.host.took = true;
        }
        note!("held panel kept");
        true
    }

    fn tray(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::StopAlarm => mimi_core::alarms::stop_all(),
            Cmd::Settings => {
                if !self.keeps_held() {
                    self.untuck(false);
                    events::push(Ev::Open("settings".into()));
                }
            }
            Cmd::Spotify => table::spotify::tray_toggle(),
            Cmd::Autostart => {
                let on = Autostart::system().is_ok_and(|a| a.is_enabled());
                table::settings::set_autostart(&self.backend, !on);
                self.fill();
            }
            // Greyed: it has no effect in this build.
            Cmd::Voice => {}
            Cmd::Update => {
                if table::update::tray_tap(&self.ctx()) && !self.keeps_held() {
                    self.untuck(false);
                    events::push(Ev::Open("update".into()));
                }
            }
            Cmd::Quit => events::push(Ev::Quit),
        }
        self.refresh_tray();
    }

    fn hotkey(&mut self, key: Key) {
        // A full-screen app is left alone by N, C and T unless an alarm rings.
        if !hotkey::gate(key, self.host.covered || mimi_core::system::fullscreen_now(), ringing()) {
            return;
        }
        // A ring stays on top.
        if alarm_on() {
            return;
        }
        match key {
            Key::Tuck => return self.toggle_tuck(),
            Key::Color => return self.pick_colour(),
            // Enter and Esc go to the pick thread directly (host.rs).
            Key::PickEnter | Key::PickEsc => return,
            Key::Note | Key::Today => {}
        }
        if self.keeps_held() {
            return;
        }
        self.untuck(false);
        self.host.quick = Some(key);
        // A note that was just saved must not close this one.
        self.host.note_end.stop();
        events::push(Ev::Open(page_of(key).into()));
        // The keyboard at once, or the first letters go to the app below; the field when the panel is up.
        events::push(Ev::Host(Sig::Grab));
        focus_later();
    }

    fn pick_colour(&self) {
        if !ringing() && !self.host.covered {
            picker::start(&THEMES[self.theme], Backend::words(self.lang) as usize);
        }
    }

    /// A ring needs the mouse, Enter and Esc: a running pick ends.
    pub(super) fn yield_pick(&self) {
        if pick::busy() && (ringing() || alarm_on()) {
            picker::give_way();
        }
    }

    /// Takes the keyboard for the panel of a hotkey. A window that has not drawn yet gets it in panel_ready.
    pub(super) fn grab(&mut self) {
        let Some(key) = self.host.quick else { return };
        if !still_on(key, self.page) {
            self.host.quick = None;
            return;
        }
        let Some(window) = panel::hwnd() else { return };
        if host::fake() {
            note!("test: keyboard taken for {key:?}");
        } else {
            quicknote::grab(window.0 as isize);
        }
    }

    /// The panel window has drawn: the keyboard and the field, if a hotkey still waits for them.
    pub(super) fn quick_ready(&mut self) {
        if self.host.quick.is_some() {
            self.grab();
            focus_later();
        }
    }

    fn focus_field(&mut self) {
        let (Some(key), Some(p)) = (self.host.quick, &self.panel) else { return };
        if !still_on(key, self.page) || self.waiting.is_some() {
            return;
        }
        self.host.grabs += 1;
        if key == Key::Note {
            p.ui.global::<ShelfData>().set_grab(self.host.grabs);
        } else {
            p.ui.global::<TodayData>().set_grab(self.host.grabs);
        }
    }

    /// Esc in the field of a quick note ends it at once (mimi-1.2 shelf.ts). True: done here.
    pub(super) fn esc_note(&mut self, in_field: bool) -> bool {
        if !in_field || self.host.quick != Some(Key::Note) || !still_on(Key::Note, self.page) {
            return false;
        }
        table::shelf::drop_draft();
        self.close("note cancelled");
        true
    }

    /// The panel changes to `page` (None: it closes): a quick panel that is left gives the keyboard back.
    pub(super) fn release_keys(&mut self, page: Option<usize>) {
        let done = self.host.quick.is_some_and(|key| !still_on(key, page));
        if done {
            self.host.quick = None;
        }
        // A held panel keeps the keyboard until it closes.
        let closed = page.is_none() && std::mem::take(&mut self.host.took);
        if (done || closed)
            && let Some(window) = panel::hwnd()
        {
            if host::fake() {
                note!("test: keyboard given back");
            } else {
                quicknote::release(window.0 as isize);
            }
        }
    }

    /// A click outside has chosen the next window: nothing is given back, or it would fight that click.
    pub(super) fn forget_keys(&mut self) {
        self.host.quick = None;
        self.host.took = false;
    }

    /// The eyes go to a new window, unless the owner is busy with Mimi (mimi-1.2 glance.ts).
    fn glance_at(&mut self, at: (f64, f64), now: f64) {
        let hovered = self.cursor.is_some_and(|c| self.is_ours(c));
        if self.tuck.on || !self.backend.saved_glance() || self.page.is_some() || self.host.covered || hovered {
            return;
        }
        let (dx, dy) = self.face_offset((at.0 as i32, at.1 as i32), now);
        if self.pet.glance(dx, dy, now) {
            self.host.glance_until = now + LOOK.as_secs_f64();
            note!("glance");
            Timer::single_shot(LOOK + Duration::from_millis(20), || events::push(Ev::Host(Sig::GlanceEnd)));
        }
    }

    pub(super) fn glancing(&self, now: f64) -> bool {
        now < self.host.glance_until
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hotkey_panel_is_left_when_another_page_takes_its_place() {
        let at = table::index;
        assert!(still_on(Key::Note, at("shelf")) && !still_on(Key::Note, at("today")) && !still_on(Key::Note, None));
        assert!(still_on(Key::Today, at("today")) && still_on(Key::Today, at("today-all")) && !still_on(Key::Today, at("home")));
    }
}
