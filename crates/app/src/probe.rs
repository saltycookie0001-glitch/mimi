//! What runs around each turn of the winit loop: the island's step, the panel's first draw, and the lines of
//! --log-input (raw events of the panel, draw times, UI-thread gaps).

use crate::events::{Ev, push};
use crate::log::{self, note};
use slint::winit_030::winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use slint::winit_030::winit::event_loop::ActiveEventLoop;
use slint::winit_030::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::winit_030::winit::window::{Window, WindowId};
use slint::winit_030::{CustomApplicationHandler, EventResult};
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

const GAP: Duration = Duration::from_millis(30);

thread_local! {
    /// The last pointer place in the panel (logical px) and when the left button went down.
    static POINTER: Cell<(f64, f64)> = const { Cell::new((0.0, 0.0)) };
    static PRESSED: Cell<Option<Instant>> = const { Cell::new(None) };
    static PRESSED_Y: Cell<f64> = const { Cell::new(0.0) };
}

pub fn pointer() -> (f64, f64) {
    POINTER.get()
}

/// How long ago the left button went down in the panel.
pub fn held_secs() -> f64 {
    PRESSED.get().map_or(f64::INFINITY, |at| at.elapsed().as_secs_f64())
}

/// winit calls these before Slint, so a draw ends at the next call.
#[derive(Default)]
pub struct Probe {
    busy: Option<Instant>,
    drawing: Option<Instant>,
    /// The window that has drawn already.
    drawn: Option<WindowId>,
    first: bool,
}

impl Probe {
    fn end_draw(&mut self) {
        if let Some(from) = self.drawing.take() {
            note!("panel drawn ms={:.1}", from.elapsed().as_secs_f64() * 1000.0);
            if std::mem::take(&mut self.first) {
                push(Ev::PanelDrawn);
            }
        }
    }
}

impl CustomApplicationHandler for Probe {
    fn new_events(&mut self, _: &ActiveEventLoop, _: StartCause) -> EventResult {
        self.end_draw();
        self.busy = Some(Instant::now());
        EventResult::Propagate
    }

    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, window: Option<&Window>, _: Option<&slint::Window>, event: &WindowEvent) -> EventResult {
        self.end_draw();
        let scale = window.map_or(1.0, Window::scale_factor);
        match event {
            WindowEvent::CursorMoved { position: p, .. } => {
                POINTER.set((p.x / scale, p.y / scale));
                note!("raw moved {:.0} {:.0}", p.x, p.y);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if *state == ElementState::Pressed {
                    PRESSED.set(Some(Instant::now()));
                    PRESSED_Y.set(POINTER.get().1);
                } else if *button == MouseButton::Left && crate::rules::tucks(PRESSED_Y.get(), POINTER.get().1, held_secs()) {
                    push(Ev::PanelDragUp(PRESSED_Y.get()));
                }
                note!("raw {state:?} {button:?}");
            }
            WindowEvent::MouseWheel { delta, .. } => note!("raw wheel {delta:?}"),
            WindowEvent::Focused(on) => note!("raw focus {on}"),
            WindowEvent::RedrawRequested => {
                if let Some(RawWindowHandle::Win32(h)) = window.and_then(|w| w.window_handle().ok()).map(|h| h.as_raw()) {
                    crate::panel::drawing(HWND(h.hwnd.get() as *mut _));
                }
                self.first = self.drawn.replace(id) != Some(id);
                self.drawing = Some(Instant::now());
            }
            _ => {}
        }
        EventResult::Propagate
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) -> EventResult {
        self.end_draw();
        crate::island::step();
        if log::on()
            && let Some(from) = self.busy.take()
            && from.elapsed() > GAP
        {
            note!("GAP ui thread busy ms={:.1}", from.elapsed().as_secs_f64() * 1000.0);
        }
        EventResult::Propagate
    }
}
