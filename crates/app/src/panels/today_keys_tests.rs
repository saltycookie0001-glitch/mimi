//! The keys of Today and See all in a real window tree with no screen.

use crate::{Nav, PanelWindow, TodayData};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Key, Platform, WindowAdapter, WindowEvent, update_timers_and_animations};
use slint::{ComponentHandle, PhysicalSize, PlatformError, SharedString};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// Slint keeps its platform per thread, so each test has its own.
struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

/// Longer than the 60 ms after which the page takes the keys back.
fn settle() {
    for _ in 0..2 {
        std::thread::sleep(Duration::from_millis(100));
        update_timers_and_animations();
    }
}

fn open(page: &str) -> PanelWindow {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window))).unwrap();
    let ui = PanelWindow::new().unwrap();
    ui.window().set_size(PhysicalSize::new(470, 400));
    ui.set_page(crate::panels::index(page).unwrap() as i32);
    ui.set_clip_w(470.0);
    ui.set_clip_h(400.0);
    ui.set_growing(false);
    ui.show().unwrap();
    settle();
    ui
}

fn down(ui: &PanelWindow, key: impl Into<SharedString>) {
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    settle();
}

fn tab_into_the_field(ui: &PanelWindow) {
    for _ in 0..40 {
        if ui.global::<Nav>().get_in_field() {
            return;
        }
        down(ui, Key::Tab);
    }
    panic!("Tab did not reach the field");
}

#[test]
fn tab_from_the_task_field_keeps_the_focus_on_the_next_control() {
    let ui = open("today");
    let nav = ui.global::<Nav>();
    tab_into_the_field(&ui);
    down(&ui, Key::Tab);
    let first = nav.get_focused();
    assert!(!nav.get_in_field());
    down(&ui, Key::Tab);
    assert_ne!(nav.get_focused(), first, "the page took the focus back");
}

// On See all the next control is the Add key, the last one: Return shows whether it still has the focus.
#[test]
fn tab_from_the_field_of_see_all_keeps_the_focus_on_the_add_key() {
    let ui = open("today-all");
    let added = Rc::new(Cell::new(0));
    let got = added.clone();
    ui.global::<TodayData>().on_submit(move || got.set(got.get() + 1));
    tab_into_the_field(&ui);
    down(&ui, Key::Tab);
    down(&ui, Key::Return);
    assert_eq!(added.get(), 1, "the page took the focus back");
}

#[test]
fn a_field_left_with_esc_gives_the_keys_to_the_page() {
    let ui = open("today");
    tab_into_the_field(&ui);
    ui.invoke_blur();
    settle();
    assert!(!ui.global::<Nav>().get_in_field());
    // "/" is a key of the page, not of the window.
    down(&ui, "/");
    assert!(ui.global::<Nav>().get_in_field());
}
