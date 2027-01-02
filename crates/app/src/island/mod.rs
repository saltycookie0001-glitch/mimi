//! The one controller. It owns the pet window, its surface, the size move and the panel. Everything that happens is an
//! `Ev`; `step` takes the events, then draws what changed. No frame is drawn when nothing changed.

mod content;
mod esc;
mod frame;
mod host;
mod hover;
mod panels;
mod shots;
mod strip;
mod tuck;
mod wall;

use crate::backend::{self, Backend, Glance};
use crate::clock::Clock;
use crate::events::{self, Ev};
use crate::host::Sig;
use crate::log::note;
use crate::motion::{self, CLOSED, CLOSED_CANVAS, Motion, Perch, Shape, Slide};
use crate::notice;
use crate::panel::{self, Panel};
use crate::panels::{self as table, PANELS};
use crate::pet::{Pet, Pose, layered::Surface};
use crate::rules::{self, Press};
use crate::theme::THEMES;
use crate::win::{self, Layout, Windows};
use crate::{Nav, PanelWindow};
use content::Content;
use frame::Frames;
use slint::ComponentHandle;
use slint::Timer;
use std::cell::RefCell;
use std::path::PathBuf;
use std::time::Instant;
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::{D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1CreateFactory, ID2D1Factory};
use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GA_ROOTOWNER, GetAncestor, WindowFromPoint};

/// Start the move even when the panel window has not drawn by then.
const DRAW_WAIT_SECS: f64 = 0.4;

/// The body of the panel in this row of panels.list, with the height its data asks for.
fn shape_of(page: usize) -> Shape {
    // A card may need more than the page.
    motion::panel(PANELS[page].w, table::page_height(page).max(notice::height()))
}

/// A panel that cannot be left (a ring) wants to be seen.
fn alarm_on() -> bool {
    PANELS.iter().any(|p| (p.def.pinned)())
}

fn nav(ui: &PanelWindow) -> Nav<'_> {
    ui.global::<Nav>()
}

pub struct Options {
    /// Body centre, logical px right of the screen centre.
    pub offset: f32,
    /// Raw mouse input (off for a rest measurement that the owner's mouse must not wake).
    pub input: bool,
    pub follow_loop: Option<f64>,
    pub no_sleep: bool,
    /// 0 auto, 1 EN, 2 RU, 3 AZ.
    pub lang: i32,
    /// A row of theme::THEMES.
    pub theme: usize,
    /// Where the test pictures go.
    pub dump_png: Option<PathBuf>,
    /// Reduced motion even when Windows has animations on (a test).
    pub reduced_motion: bool,
}

struct Island {
    windows: Windows,
    factory: ID2D1Factory,
    surface: Surface,
    layout: Layout,
    offset: f32,
    pet: Pet,
    motion: Motion,
    /// The way of her face to the seat of a section row.
    slide: Slide,
    content: Content,
    /// Reduced motion.
    calm: bool,
    forced_calm: bool,
    start: Instant,
    /// An alarm rang at the last fill.
    rang: bool,
    /// The open panel's row in panels.list, None when closed.
    page: Option<usize>,
    panel: Option<Panel>,
    /// The panel window was asked for at this time and has not drawn yet.
    waiting: Option<f64>,
    drawn: Option<Pose>,
    cursor: Option<(i32, i32)>,
    /// A test gave the cursor position: the real one is not read over it.
    faked: bool,
    clock: Clock,
    /// The clock runs: frames are drawn on its ticks only.
    running: bool,
    ticked: bool,
    timer: Timer,
    frames: Option<Frames>,
    lang: i32,
    backend: Backend,
    glance: Glance,
    /// A row of theme::THEMES.
    theme: usize,
    shots: shots::Shots,
    /// The last press on a control, for the click-to-close rule.
    button: Option<Press<Option<usize>>>,
    /// Full screen, hotkeys and the glance (host.rs).
    host: host::HostState,
    /// A page that holds, set aside by a ring: its component stays alive, unseen, and comes back after it.
    parked: Option<usize>,
    tuck: tuck::Tuck,
    hover: hover::Hover,
    strip: strip::Strips,
    tones: wall::Tones,
}

thread_local!(static ISLAND: RefCell<Option<Island>> = const { RefCell::new(None) });

pub fn init(windows: Windows, o: Options, backend: Backend) -> Result<(), Box<dyn std::error::Error>> {
    // SAFETY: a factory used by this thread only.
    let factory: ID2D1Factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
    let layout = win::place(o.offset, CLOSED_CANVAS)?;
    let surface = Surface::new(&factory, windows.visual, layout, &THEMES[o.theme])?;
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
    let mut pet = Pet::new(0.0, seed);
    (pet.follow_loop, pet.no_sleep) = (o.follow_loop, o.no_sleep);
    if o.input {
        windows.listen()?;
    }
    let mut island = Island {
        windows,
        factory,
        surface,
        layout,
        offset: o.offset,
        pet,
        motion: Motion::rest(CLOSED),
        slide: Slide::default(),
        content: Content::new(),
        calm: false,
        forced_calm: o.reduced_motion,
        start: Instant::now(),
        rang: false,
        page: None,
        panel: None,
        waiting: None,
        drawn: None,
        cursor: None,
        faked: false,
        clock: Clock::new(windows.visual, win::WM_TICK),
        running: false,
        ticked: false,
        timer: Timer::default(),
        frames: None,
        lang: o.lang,
        glance: backend.glance(),
        backend,
        theme: o.theme,
        shots: shots::Shots::new(o.dump_png),
        button: None,
        host: Default::default(),
        parked: None,
        tuck: Default::default(),
        hover: Default::default(),
        strip: Default::default(),
        tones: Default::default(),
    };
    PANELS.iter().for_each(|p| (p.def.start)(&island.backend));
    island.dress(false);
    island.set_calm();
    island.read_alarms();
    island.read_music();
    island.wall_check();
    island.strip_turn();
    island.frame();
    windows.show_visual();
    // Known before the hit window comes under a resting pointer: its first message is no movement.
    island.cursor = win::cursor_pos();
    island.show_rest_hit();
    // Read only: it tells of changes of the system volume.
    let emit = island.backend.emit.clone();
    mimi_shell::volume::spawn(move |level| mimi_core::events::send(&emit, "volume", &level));
    table::shelf::drop_target(windows.hit.0 as isize);
    note!("pet shown x={} y={} w={} h={} scale={}", layout.x, layout.y, layout.w, layout.h, layout.scale);
    // Last: nothing of the tray or the hooks may reach an island that is not there.
    crate::host::start(windows.visual.0 as usize, island.backend.saved_glance(), island.tray_model());
    ISLAND.set(Some(island));
    Ok(())
}

/// Called at the end of every turn of the event loop.
pub fn step() {
    ISLAND.with(|cell| {
        // A turn inside a turn (a Win32 call that pumps messages) is left to the outer one.
        let Ok(mut cell) = cell.try_borrow_mut() else { return };
        let Some(island) = cell.as_mut() else { return };
        // A handler may queue more (a ring opens its panel): take those in this turn too.
        for _ in 0..4 {
            let queued = events::take();
            if queued.is_empty() {
                break;
            }
            for ev in queued {
                island.handle(ev);
            }
        }
        island.yield_pick();
        island.tuck_turn();
        island.strip_turn();
        island.seat_turn();
        island.frame();
        island.take_shot();
    });
}

/// Drops the windows of the island, then hands the last events of the core over (at exit).
pub fn shutdown() {
    if let Some(island) = ISLAND.take() {
        let Island { backend, panel, windows, .. } = island;
        note!("mouse wake registered on the pet={}", windows.listening());
        drop(panel);
        backend.stop();
    }
}

impl Island {
    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn handle(&mut self, ev: Ev) {
        let now = self.now();
        match &ev {
            Ev::Mouse | Ev::TestCursor(..) | Ev::Tick | Ev::Level | Ev::HoverAway => {}
            // Payloads, typed text and picked colours stay out of the log.
            Ev::Host(Sig::Picked(_) | Sig::Copied(..)) => note!("event pick"),
            Ev::Core(name, _) => note!("event core {name}"),
            _ => note!("event {ev:?}"),
        }
        if self.held_back(&ev) {
            return;
        }
        match ev {
            Ev::Host(sig) => self.host(&sig, now),
            Ev::Mouse => {
                if let Some(at) = hover::news(win::cursor_pos(), self.cursor) {
                    self.faked = false;
                    self.look(at, now);
                }
            }
            Ev::TestCursor(x, y) => {
                self.faked = true;
                self.look((x, y), now);
            }
            // A click of a running pick is the picker's.
            Ev::ButtonDown(..) if mimi_shell::pick::busy() => {}
            Ev::ButtonDown(x, y) => {
                // A card that opened by itself waits for its answer: a click in another app does not take it away.
                // The shelf stays while the owner picks a file in Explorer or on the desktop, to drag it over.
                let picking = self.page == table::index("shelf") && win::file_view_at((x, y));
                let host = self.page == table::index(notice::HOST);
                if self.page.is_some_and(|p| crate::rules::outside_click_closes(host, picking, (PANELS[p].def.hold)(), self.is_ours((x, y)))) {
                    self.close("click outside");
                }
            }
            Ev::PetClick(x, y) => {
                if self.page.is_none() && !self.tuck.on {
                    // The hit window is as wide as the body, at the middle of the panel.
                    let scale = f64::from(self.layout.scale);
                    let left = f64::from(panel::WIDTH - self.rest_shape().w) / 2.0;
                    self.click_open((f64::from(x) / scale + left, f64::from(y) / scale), now);
                }
            }
            Ev::Wheel(up) => {
                if self.page.is_none() {
                    self.wheel(up);
                }
            }
            Ev::Open(name) => match table::index(&name) {
                // While an alarm rings only its own page opens, also before that page is up.
                Some(page) if alarm_on() && !(PANELS[page].def.pinned)() => {}
                // A card page with nothing to say does not open.
                Some(_) if name == notice::HOST && !notice::waiting() => {}
                // Nothing takes the place of a pinned panel.
                Some(page) if self.pinned() && self.page != Some(page) => {}
                Some(page) if self.page.is_some() => self.goto(page),
                Some(page) => self.open(page, self.pointer()),
                None => note!("no panel {name}"),
            },
            // A new snip or a player is news of that moment: a tucked Mimi lets it pass (mimi-1.2).
            Ev::Show(_) if self.tuck.on => self.fill(),
            // It opens over a closed Mimi or takes Home's place; other panels are left alone.
            Ev::Show(name) => match table::index(name) {
                Some(page) if alarm_on() && !(PANELS[page].def.pinned)() => self.fill(),
                Some(page) if self.page.is_none() => self.open(page, self.pointer()),
                Some(page) if self.page == Some(0) => self.goto(page),
                _ => self.fill(),
            },
            Ev::TuckDrag => self.tuck(),
            Ev::Untuck => self.untuck(true),
            Ev::Hover(over) => self.hover(over),
            Ev::HoverRest => self.dwell_over(),
            Ev::HoverAway => self.away_over(),
            Ev::PanelDragUp(press_y) => self.panel_drag_up(press_y, now),
            Ev::Cards => {
                // The ring is over and nothing is left to say: the page that was set aside comes back.
                if let Some(page) = self.parked.filter(|_| !alarm_on() && !notice::waiting()) {
                    self.goto(page);
                } else if let Some(host) = table::index(notice::HOST) {
                    match notice::step(notice::waiting(), alarm_on(), self.page, host) {
                        notice::Step::Open => self.open(host, self.pointer()),
                        notice::Step::Close => self.close("cards done"),
                        notice::Step::Fill => self.fill(),
                    }
                }
            }
            Ev::Back => {
                if self.page.is_some_and(|p| (PANELS[p].def.back)()) {
                    self.fill();
                } else if !self.pinned() {
                    match self.parent() {
                        Some(page) => self.goto(page),
                        None => self.close("back"),
                    }
                }
            }
            // Esc closes the card first.
            Ev::Esc(_) if notice::shown().is_some() => {
                if let Some(key) = notice::shown() {
                    notice::answer(&key, None);
                }
            }
            Ev::Esc(in_field) if self.esc_note(in_field) => {}
            Ev::Esc(in_field) => match rules::esc(in_field, self.parent().is_some()) {
                rules::Esc::Blur => {
                    if let Some(p) = &self.panel {
                        p.ui.invoke_blur();
                    }
                }
                rules::Esc::Back => {
                    if self.page.is_some_and(|p| (PANELS[p].def.back)()) {
                        self.fill();
                    } else if !self.pinned() {
                        let own_icon = self.panel.as_ref().zip(self.page).is_some_and(|(p, page)| esc::has_icon(&p.ui, page));
                        match esc::esc_up(self.page, self.parked, own_icon) {
                            Some(page) => self.goto(page),
                            None => self.close("esc"),
                        }
                    }
                }
                rules::Esc::Close => self.close("esc"),
            },
            Ev::ControlPress => self.button = Some(Press { at: now, pos: self.pointer(), view: self.page }),
            // A click on a panel on its way out turns it back.
            Ev::EmptyClick | Ev::FaceClick if self.page.is_none() => {
                if self.panel.is_some() && !self.tuck.on {
                    self.click_open(self.pointer(), now);
                }
            }
            // Its own close key only.
            Ev::EmptyClick if self.page == table::index(notice::HOST) => {}
            Ev::EmptyClick => {
                let held = crate::probe::held_secs();
                let click = Press { at: now - held.min(10.0), pos: self.pointer(), view: self.page };
                if held < rules::CLOSE_MAX_SECS && !rules::hold_close(self.button.as_ref(), &click) {
                    self.close("empty click");
                    // The second click of a double click must not open it again.
                    self.button = Some(Press { at: now, pos: click.pos, view: None });
                }
            }
            Ev::FaceClick => self.pet.pat(now),
            Ev::SystemChanged => self.set_calm(),
            Ev::Lang(choice) => {
                self.lang = choice;
                self.backend.save_lang(choice);
                self.apply_lang();
                self.fill();
            }
            Ev::Core(name, value) => {
                // Only the event's own name and the stage: nothing of the alarm.
                if name == "alarm" {
                    crate::log::keep!("alarm stage {}", value["stage"].as_u64().unwrap_or(0));
                }
                if name.ends_with("-save") && value["ok"] == false {
                    crate::log::keep!("save failed: {name}");
                }
                backend::apply(&mut self.glance, &name, &value);
                PANELS.iter().for_each(|p| (p.def.event)(&name, &value));
                // After the panels: a ring is on its way before any strip code runs.
                self.strip_event(&name, &value);
                // Only over a closed Mimi, as in mimi-1.2: the core asks again in a minute.
                if name == "break-start" && self.page.is_none() && !self.tuck.on {
                    crate::panels::settings::break_due();
                }
                if name.starts_with("alarm") || name == "spotify-status" || (name.starts_with("update-") && name != "update-percent") {
                    self.refresh_tray();
                }
                if name.starts_with("grow") || name.starts_with("focus") {
                    self.dress(true);
                }
                self.fill();
            }
            Ev::Job(job) => {
                job.run(&self.ctx());
                // A piece may have been put on, or a focus round started.
                self.dress(true);
                self.fill();
            }
            Ev::Tick => self.ticked = true,
            Ev::Level => self.bars_step(),
            Ev::PanelDrawn => self.panel_ready(),
            Ev::Theme(theme) if theme < THEMES.len() => {
                self.set_theme(theme);
                self.backend.save_theme(THEMES[theme].id);
                self.fill();
            }
            Ev::Theme(_) => {}
            Ev::Dump(n) => self.shots.ask(n),
            Ev::DumpMove(n) => self.shots.ask_move(n),
            // The panel and the click window sit at screen places that may be gone: close, then place again.
            Ev::Relayout => {
                self.drawn = None;
                self.close("display changed");
                self.panel = None;
                self.show_rest_hit();
                // A ring goes on: its panel comes back. So do cards that were not answered.
                match PANELS.iter().find(|p| (p.def.pinned)()) {
                    Some(p) => events::push(Ev::Open(p.name.into())),
                    None => events::push(Ev::Cards),
                }
            }
            Ev::Dismiss => match notice::shown().filter(|_| self.page == table::index(notice::HOST)) {
                Some(key) => notice::answer(&key, None),
                None => self.close("window close"),
            },
            Ev::Quit => {
                let _ = slint::quit_event_loop();
            }
        }
    }

    /// A click on the closed pet at this panel point opens the section that hover would open, unless the alarm
    /// countdown or a new piece of the Kiln ranks above it; on a panel on its way out it turns that one back.
    fn click_open(&mut self, at: (f64, f64), now: f64) {
        if !rules::double(self.button.as_ref(), &Press { at: now, pos: at, view: None }) {
            self.open(self.click_target(), at);
        }
    }

    /// A drag from an empty part of the panel's top bar up to the screen edge tucks (gesture.ts). Only there: a drag
    /// further down may belong to a wheel, a list or a slider.
    fn panel_drag_up(&mut self, press_y: f64, now: f64) {
        let on_control = self.button.as_ref().is_some_and(|b| now - b.at <= crate::probe::held_secs() + 0.05);
        if self.page.is_none() || press_y > 56.0 || on_control {
            return;
        }
        // The release is a click of the panel too: it must neither close it nor turn it back.
        self.button = Some(Press { at: now, pos: self.pointer(), view: None });
        self.tuck();
    }

    fn pinned(&self) -> bool {
        self.page.is_some_and(|p| (PANELS[p].def.pinned)())
    }

    /// The panel that Back goes to from the open one.
    fn parent(&self) -> Option<usize> {
        // Back from the card or the list that a ring left: to the page that it set aside.
        self.parked.or_else(|| self.page.and_then(|page| PANELS[page].parent).and_then(table::index))
    }

    /// What the real pet wears, and its focus round.
    fn dress(&mut self, moves: bool) {
        let now = self.now();
        self.pet.dress(table::kiln::worn(), now, moves);
        self.pet.set_round(table::focus::round());
    }

    /// The eyes follow a screen point.
    fn look(&mut self, at: (i32, i32), now: f64) {
        self.cursor = Some(at);
        self.dwell_move(at);
        // The eyes are on a new window: the cursor does not pull them back yet.
        if !self.glancing(now) {
            let (dx, dy) = self.face_offset(at, now);
            self.pet.cursor(dx, dy, now);
        }
    }

    /// A screen point as the eyes use it: from the face, in logical px.
    fn face_offset(&self, at: (i32, i32), now: f64) -> (f64, f64) {
        self.offset_from(at, self.motion.at(now), self.slide.at(now))
    }

    /// The same, from the face of this body and this seat.
    fn offset_from(&self, at: (i32, i32), shape: Shape, perch: Perch) -> (f64, f64) {
        let l = self.layout;
        let face_y = f64::from(crate::pet::place((shape.w, shape.h, shape.r), shape.face, perch).y);
        let dx = f64::from(at.0 - l.x) / f64::from(l.scale) - f64::from(l.canvas_w / 2.0) - f64::from(perch.seat.x);
        let dy = f64::from(at.1 - l.y) / f64::from(l.scale) - face_y;
        (dx, dy)
    }

    fn is_ours(&self, (x, y): (i32, i32)) -> bool {
        // SAFETY: queries of the window at a point; points outside a window region go to the window below.
        let top = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
        // A file dialog that the panel owns (Browse in the converter) is Mimi too.
        // SAFETY: the same query, up the chain of owners.
        let owner = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOTOWNER) };
        top == self.windows.hit || top == self.windows.visual || panel::hwnd() == Some(top) || owner == self.windows.visual
    }
}
