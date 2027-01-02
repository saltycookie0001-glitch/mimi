//! The keys of the Shelf in a real window tree with no screen: a held key, and the controls under a notice card.

use crate::{Act, CardHostData, Nav, PanelWindow, ShelfData, ShelfNote, ShelfPic};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Key, Platform, PointerEventButton, WindowAdapter, WindowEvent, update_timers_and_animations};
use slint::{ComponentHandle, LogicalPosition, Model, ModelRc, PhysicalSize, PlatformError, SharedString, VecModel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Slint keeps its platform per thread, so each test has its own.
struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

struct Rig {
    ui: PanelWindow,
    /// "action id", as ShelfData.act says it.
    acts: Rc<RefCell<Vec<String>>>,
    escapes: Rc<Cell<u32>>,
}

impl Rig {
    /// The Shelf with one note and, with `pics`, two pictures.
    fn new(pics: bool) -> Self {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Headless(window))).unwrap();
        let ui = PanelWindow::new().unwrap();
        ui.window().set_size(PhysicalSize::new(470, 400));
        ui.set_page(crate::panels::index("shelf").unwrap() as i32);
        // The default cut is the closed Mimi: what is outside it counts as hidden.
        ui.set_clip_w(470.0);
        ui.set_clip_h(400.0);
        ui.set_growing(false);
        let data = ui.global::<ShelfData>();
        data.set_body(372.0);
        data.set_notes(ModelRc::new(VecModel::from(vec![ShelfNote { id: "n1".into(), text: "note".into() }])));
        if pics {
            let pic = |id: &str| ShelfPic { id: id.into(), name: id.into(), ..ShelfPic::default() };
            data.set_pics(ModelRc::new(VecModel::from(vec![pic("p1"), pic("p2")])));
        }
        let acts: Rc<RefCell<Vec<String>>> = Rc::default();
        let got = acts.clone();
        data.on_act(move |action, id| got.borrow_mut().push(format!("{action} {id}")));
        let escapes: Rc<Cell<u32>> = Rc::default();
        let got = escapes.clone();
        ui.global::<Act>().on_esc(move || got.set(got.get() + 1));
        ui.show().unwrap();
        update_timers_and_animations();
        Self { ui, acts, escapes }
    }

    fn down(&self, key: Key) {
        self.ui.window().dispatch_event(WindowEvent::KeyPressed { text: SharedString::from(key) });
        update_timers_and_animations();
    }

    /// The same key, still held.
    fn held(&self, key: Key) {
        self.ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: SharedString::from(key) });
        update_timers_and_animations();
    }

    /// Tab goes on until `key` does `want`: the focus is then on that control.
    fn tab_to(&self, key: Key, want: &str) {
        for _ in 0..40 {
            self.down(Key::Tab);
            self.down(key);
            if self.take().iter().any(|a| a == want) {
                return;
            }
        }
        panic!("no control did {want}");
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.acts.borrow_mut())
    }

    fn click(&self, x: f32, y: f32) {
        let position = LogicalPosition::new(x, y);
        let button = PointerEventButton::Left;
        self.ui.window().dispatch_event(WindowEvent::PointerMoved { position });
        self.ui.window().dispatch_event(WindowEvent::PointerPressed { position, button });
        self.ui.window().dispatch_event(WindowEvent::PointerReleased { position, button });
        update_timers_and_animations();
    }

    fn card(&self) {
        let keys = self.ui.global::<CardHostData>().get_keys().row_count() > 0;
        self.ui.global::<CardHostData>().set_top(crate::panels::shelf::card_top(keys).unwrap());
        self.ui.global::<CardHostData>().set_over(true);
        self.ui.global::<CardHostData>().set_shown(true);
        update_timers_and_animations();
    }

    /// Every control that Tab reaches gets Return and Delete.
    fn try_all(&self) -> Vec<String> {
        for _ in 0..40 {
            self.down(Key::Tab);
            self.down(Key::Return);
            self.down(Key::Delete);
        }
        self.take()
    }
}

#[test]
fn a_held_delete_removes_one_picture() {
    let rig = Rig::new(true);
    rig.tab_to(Key::Delete, "del p1");
    rig.held(Key::Delete);
    rig.held(Key::Delete);
    assert_eq!(rig.take(), Vec::<String>::new());
}

#[test]
fn a_held_enter_deletes_one_note() {
    let rig = Rig::new(false);
    rig.tab_to(Key::Return, "del n1");
    rig.held(Key::Return);
    assert_eq!(rig.take(), Vec::<String>::new());
}

#[test]
fn a_note_under_a_card_takes_no_key_and_esc_still_works() {
    let rig = Rig::new(false);
    rig.tab_to(Key::Return, "del n1"); // the focus stays on its key
    rig.card();
    rig.down(Key::Escape);
    assert_eq!(rig.escapes.get(), 1, "the focus did not go away with the hidden note");
    rig.down(Key::Return);
    assert_eq!(rig.take(), Vec::<String>::new());
    let did = rig.try_all();
    assert!(!did.iter().any(|a| a.ends_with(" n1")), "{did:?}");
}

#[test]
fn rows_below_a_card_still_work_and_those_under_it_do_not() {
    let rig = Rig::new(false);
    let note = |i: i32| ShelfNote { id: format!("n{i}").into(), text: "note".into() };
    rig.ui.global::<ShelfData>().set_notes(ModelRc::new(VecModel::from((1..=9).map(note).collect::<Vec<_>>())));
    update_timers_and_animations();
    rig.card();
    let did = rig.try_all();
    // The card is 114..162 px, the rows start at 100, 134, 168: only the first two are under it.
    assert!(!did.iter().any(|a| a.ends_with(" n1") || a.ends_with(" n2")), "{did:?}");
    assert!(did.iter().any(|a| a == "del n3"), "{did:?}");
}

#[test]
fn a_card_with_keys_is_taller_and_hides_one_more_row() {
    let rig = Rig::new(false);
    let note = |i: i32| ShelfNote { id: format!("n{i}").into(), text: "note".into() };
    rig.ui.global::<ShelfData>().set_notes(ModelRc::new(VecModel::from((1..=9).map(note).collect::<Vec<_>>())));
    rig.ui.global::<CardHostData>().set_keys(ModelRc::new(VecModel::from(vec![SharedString::from("ok")])));
    update_timers_and_animations();
    rig.card();
    // The card is 114..198 px, the fourth row starts at 202.
    let did = rig.try_all();
    assert!(!did.iter().any(|a| a.ends_with(" n3")), "{did:?}");
    assert!(did.iter().any(|a| a == "del n4"), "{did:?}");
}

#[test]
fn a_row_at_the_card_takes_a_click_at_its_top_and_a_near_miss_does_nothing() {
    // (keys, wheel, the first row below the card, its top)
    for (keys, wheel, id, top) in [(false, 0.0, "n3", 168.0), (false, -34.0, "n4", 168.0), (true, 0.0, "n4", 202.0), (true, -34.0, "n5", 202.0)] {
        // The rig sets the Slint platform, and that is per thread.
        std::thread::spawn(move || {
            let rig = Rig::new(false);
            let note = |i: i32| ShelfNote { id: format!("n{i}").into(), text: "note".into() };
            rig.ui.global::<ShelfData>().set_notes(ModelRc::new(VecModel::from((1..=12).map(note).collect::<Vec<_>>())));
            if keys {
                rig.ui.global::<CardHostData>().set_keys(ModelRc::new(VecModel::from(vec![SharedString::from("ok")])));
            }
            let empty: Rc<Cell<u32>> = Rc::default();
            let got = empty.clone();
            rig.ui.global::<Act>().on_empty_click(move || got.set(got.get() + 1));
            update_timers_and_animations();
            rig.card();
            let position = LogicalPosition::new(200.0, 300.0);
            rig.ui.window().dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: wheel });
            update_timers_and_animations();
            // Between the card and the row, and beside the card.
            rig.click(200.0, top - 1.0);
            rig.click(8.0, top - 20.0);
            assert_eq!((rig.take(), empty.get()), (Vec::<String>::new(), 0), "near miss, keys {keys}, wheel {wheel}");
            // The Copy key starts 3 px under the top of its row.
            rig.click(398.0, top + 4.0);
            assert_eq!(rig.take(), vec![format!("copy {id}")], "keys {keys}, wheel {wheel}");
        })
        .join()
        .unwrap();
    }
}

#[test]
fn a_near_miss_under_a_card_with_no_row_below_it_does_nothing() {
    // (keys, notes, a point 8 px under the card)
    for (keys, notes, y) in [(false, 0, 170.0), (false, 1, 170.0), (true, 0, 206.0), (true, 1, 206.0)] {
        std::thread::spawn(move || {
            let rig = Rig::new(false);
            let note = |i: i32| ShelfNote { id: format!("n{i}").into(), text: "note".into() };
            rig.ui.global::<ShelfData>().set_notes(ModelRc::new(VecModel::from((0..notes).map(note).collect::<Vec<_>>())));
            if keys {
                rig.ui.global::<CardHostData>().set_keys(ModelRc::new(VecModel::from(vec![SharedString::from("ok")])));
            }
            let empty: Rc<Cell<u32>> = Rc::default();
            let got = empty.clone();
            rig.ui.global::<Act>().on_empty_click(move || got.set(got.get() + 1));
            update_timers_and_animations();
            rig.card();
            rig.click(200.0, y);
            assert_eq!(empty.get(), 0, "keys {keys}, notes {notes}");
        })
        .join()
        .unwrap();
    }
}

#[test]
fn tab_goes_through_all_rows_below_a_card() {
    let rig = Rig::new(false);
    let note = |i: i32| ShelfNote { id: format!("n{i}").into(), text: "note".into() };
    rig.ui.global::<ShelfData>().set_notes(ModelRc::new(VecModel::from((1..=12).map(note).collect::<Vec<_>>())));
    update_timers_and_animations();
    rig.card();
    // The list scrolls to each row, and rows without the focus go under the card on the way.
    let did = rig.try_all();
    assert!(did.iter().any(|a| a == "del n12"), "{did:?}");
}

#[test]
fn a_row_wheeled_under_a_card_does_not_take_esc_with_it() {
    let rig = Rig::new(false);
    let note = |i: i32| ShelfNote { id: format!("n{i}").into(), text: "note".into() };
    rig.ui.global::<ShelfData>().set_notes(ModelRc::new(VecModel::from((1..=12).map(note).collect::<Vec<_>>())));
    update_timers_and_animations();
    rig.card();
    rig.tab_to(Key::Return, "del n5");
    let position = LogicalPosition::new(200.0, 300.0);
    rig.ui.window().dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: -80.0 });
    update_timers_and_animations();
    rig.down(Key::Return);
    assert_eq!(rig.take(), Vec::<String>::new(), "n5 is under the card now");
    rig.down(Key::Escape);
    assert_eq!(rig.escapes.get(), 1);
}

#[test]
fn pictures_under_a_card_take_no_key_and_the_notes_below_still_do() {
    let rig = Rig::new(true);
    rig.tab_to(Key::Delete, "del p1");
    rig.card();
    rig.down(Key::Escape);
    assert_eq!(rig.escapes.get(), 1);
    let did = rig.try_all();
    assert!(!did.iter().any(|a| a.ends_with(" p1") || a.ends_with(" p2")), "{did:?}");
    assert!(did.iter().any(|a| a == "del n1"), "{did:?}");
}

#[test]
fn the_note_field_keeps_the_keys_when_a_card_comes() {
    let rig = Rig::new(true);
    for _ in 0..40 {
        if rig.ui.global::<Nav>().get_in_field() {
            break;
        }
        rig.down(Key::Tab);
    }
    rig.card();
    assert!(rig.ui.global::<Nav>().get_in_field());
}
