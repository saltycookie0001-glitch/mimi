//! The Shelf (mimi-1.2: shelf.ts, shelf-view.ts, beam.ts): pictures and files, quick notes and the phone link.
//! The list and the files are mimi-core's; shelf_work.rs calls it, so the UI thread does not wait for it.

use super::{Ctx, Def, alarm, convert, job};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::host::Sig;
use crate::log::note;
use crate::{PanelWindow, ShelfData, ShelfNote, ShelfPic, notice};
use serde_json::Value;
use slint::{ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "shelf_beam.rs"]
mod link;
#[path = "shelf_text.rs"]
mod text;
#[path = "shelf_work.rs"]
mod work;

use link::Beam;
use mimi_core::shelf::SaveState;
use text::{Word, Words};
use work::{Cmd, Msg, Pic, Reply};

pub const DEF: Def = Def { start, wire, fill, event, height, back, closed, ..Def::NONE };

/// How long a shelf that opened by itself stays without a touch.
const POP: Duration = Duration::from_secs(7);

struct State {
    pics: Vec<Pic>,
    save: SaveState,
    loaded: bool,
    toast: Option<Msg>,
    busy: HashSet<String>,
    drop_on: bool,
    /// The drag that is on came over the shelf while it was open: only such a drop goes to the phone.
    entered: bool,
    draft: String,
    beam: Option<Beam>,
    turn: u32,
    open: bool,
    /// Opened by itself and not touched yet.
    popped: bool,
    /// The window that has the drop target.
    hwnd: isize,
}

impl Default for State {
    fn default() -> Self {
        Self {
            pics: Vec::new(),
            save: SaveState::Saved,
            loaded: false,
            toast: None,
            busy: HashSet::new(),
            drop_on: false,
            entered: false,
            draft: String::new(),
            beam: None,
            turn: 0,
            open: false,
            popped: false,
            hwnd: 0,
        }
    }
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    /// Our own drag runs. Not in STATE: the drop target reads it from inside the drag.
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
    /// Files of another program are over Mimi: the last word of the drop target.
    static OVER: Cell<Option<Instant>> = const { Cell::new(None) };
    static FREE: Timer = Timer::default();
    static PICS: Rc<VecModel<ShelfPic>> = Rc::default();
    static NOTES: Rc<VecModel<ShelfNote>> = Rc::default();
    static PICK: Rc<VecModel<SharedString>> = Rc::default();
    /// One image for each thumbnail: the same one keeps a card as it is.
    static IMAGES: RefCell<HashMap<String, Image>> = RefCell::default();
    static TOAST_END: Timer = Timer::default();
    static TICK: Timer = Timer::default();
    static DROP_END: Timer = Timer::default();
    static POP_END: Timer = Timer::default();
}

fn with<R>(work: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(work)
}

// ---- start, exit and events ----

fn start(backend: &Backend) {
    let env = std::env::var("MIMI_SHELF_WATCH").is_ok_and(|v| v == "1");
    let watch = wanted(work::testing(), backend.saved_shelf_watch(), env);
    // The pictures are bulky: the local app folder, as 1.2 had them.
    work::start(backend.dir.clone(), backend.local.clone(), backend.emit.clone(), watch);
}

/// Whether the watchers run. Never in a test run. Off until the owner switches it on: the installed Mimi adopts snips
/// already. MIMI_SHELF_WATCH=1 switches it on for one run.
// ponytail: 1.2 had it on by default. Upgrade: default on when this build replaces the installed Mimi.
fn wanted(testing: bool, saved: bool, env: bool) -> bool {
    !testing && (saved || env)
}

/// A test run: Settings leaves the owner's volume and counters alone too.
pub fn testing() -> bool {
    work::testing()
}

/// The Settings switch "Screenshot shelf". A test run keeps the watchers off and the switch shows it.
pub fn set_watch(backend: &Backend, on: bool) {
    if work::testing() || on == mimi_core::shelf::shelf_watching() {
        return;
    }
    work::watch(on);
    backend.save_shelf_watch(on);
}

/// At exit: a list that is not on disk yet is written once more. `limit` is for both steps together. false: it is
/// still not on disk. Nothing is stopped.
pub fn stop(limit: Duration) -> bool {
    let until = std::time::Instant::now() + limit;
    // A note or a pin that is still on its way to the worker comes first.
    let drained = work::drain(limit);
    let left = until.saturating_duration_since(std::time::Instant::now()).max(Duration::from_millis(100));
    let ok = mimi_core::within(left, move || mimi_core::shelf::flush_pending(left)) && drained;
    if !ok {
        note!("shelf list not written");
    }
    ok
}

/// A quick note is typed and not kept yet.
pub fn typed() -> bool {
    with(|s| !s.draft.trim().is_empty())
}

/// A typed quick note, for the tests of island/hover.rs.
#[cfg(test)]
pub fn test_draft(line: &str) {
    with(|s| s.draft = line.into());
}

/// The phone link is on: a restart would cut a transfer.
pub fn linked() -> bool {
    with(|s| s.beam.is_some())
}

fn event(name: &str, value: &Value) {
    match name {
        "shelf" => work::send(Cmd::Refresh),
        "shelf-new" => pop(),
        "beam" => link::status(value),
        "shelf-reply" => work::replies().into_iter().for_each(reply),
        _ => {}
    }
}

/// Shows itself for a moment, over a closed Mimi or Home.
fn pop() {
    if with(|s| s.open) {
        return;
    }
    events::push(Ev::Show("shelf"));
    // Behind "Show" in the queue: then it is known whether the shelf opened. A refused "Show" leaves no mark.
    job(|_| popped());
}

fn popped() {
    let open = with(|s| {
        s.popped = s.open;
        s.open
    });
    if !open {
        return;
    }
    POP_END.with(|t| {
        t.start(TimerMode::SingleShot, POP, || {
            if with(|s| s.popped && s.open) {
                events::push(Ev::Dismiss);
            }
        });
    });
}

fn touched() {
    with(|s| s.popped = false);
}

fn reply(r: Reply) {
    match r {
        Reply::List(mut pics, save) => with(|s| {
            // A list that was on its way while the panel closed: its pictures are not kept.
            if !s.open {
                pics.iter_mut().for_each(|p| p.thumb = None);
            }
            (s.pics, s.save, s.loaded) = (pics, save, true);
        }),
        Reply::Msg(m) => say(m),
        Reply::Done(id, m) => {
            with(|s| s.busy.remove(&id));
            say(m);
        }
        Reply::NoteSaved => {
            with(|s| s.draft.clear());
            say(Msg::Saved);
            events::push(Ev::Host(Sig::NoteDone(true)));
        }
        Reply::Adapters(list) => link::adapters(list),
        Reply::Beam(turn, result) => link::started(turn, result),
        Reply::Drag(d) => dragged(d),
    }
}

fn say(m: Msg) {
    let secs = match m {
        Msg::Saved => 1500,
        Msg::NoLanguage => 8000,
        Msg::NoWifi => 5000,
        _ => 4000,
    };
    with(|s| s.toast = Some(m));
    TOAST_END.with(|t| {
        t.start(TimerMode::SingleShot, Duration::from_millis(secs), || {
            job(|_| with(|s| s.toast = None));
        });
    });
}

// ---- drag in and out ----

/// Puts Mimi's drop target on the panel window, once for each window.
fn attach() {
    let Some(hwnd) = crate::panel::hwnd() else { return };
    let hwnd = hwnd.0 as isize;
    if with(|s| std::mem::replace(&mut s.hwnd, hwnd)) != hwnd {
        drop_target(hwnd);
    }
}

/// Esc on a quick note throws the typed line away.
pub fn drop_draft() {
    with(|s| s.draft.clear());
}

/// A file is dragged out of the shelf or over Mimi.
pub fn dragging() -> bool {
    // "Over" repeats; a drag that ends with no "leave" wears off, as the drop box does.
    DRAGGING.get() || OVER.get().is_some_and(|at| at.elapsed() < Duration::from_secs(3))
}

/// Mimi's drop target: the click window of the closed pet, the Shelf and the converter share it.
pub fn drop_target(hwnd: isize) {
    // The callback runs inside the drag, on this thread: it only queues.
    // Our own drag is refused here, while it still runs: released over Mimi it is not a file to send.
    let on = |d| {
        use mimi_shell::drop::Drag;
        OVER.set(matches!(d, Drag::Enter(_) | Drag::Over).then(Instant::now));
        if !DRAGGING.get() {
            work::post(Reply::Drag(d));
        }
    };
    let taken = mimi_shell::drop::attach(hwnd, Arc::new(on));
    note!("shelf drop target on {taken} windows");
}

/// What a drag does.
#[derive(Debug, PartialEq)]
enum Take {
    Nothing,
    /// The drop box of the open shelf shows or goes.
    Box(bool),
    /// The file goes to the phone.
    Link,
    /// The shelf is not open: the file is the converter's (mimi-1.2).
    Convert,
}

/// As 1.2: an open shelf keeps a drag, else the converter has it. Nothing is taken while an alarm rings. The phone
/// link starts only for a drag that came over the shelf while it was open.
fn takes(s: &mut State, ringing: bool, d: &mimi_shell::drop::Drag) -> Take {
    use mimi_shell::drop::Drag;
    if ringing {
        s.entered = false;
        return Take::Box(false);
    }
    if !s.open {
        s.entered = false;
        return Take::Convert;
    }
    let free = s.beam.is_none();
    match d {
        Drag::Enter(_) => {
            s.entered = free;
            if free { Take::Box(true) } else { Take::Nothing }
        }
        Drag::Over if s.entered && free => Take::Box(true),
        Drag::Over => Take::Nothing,
        Drag::Leave => {
            s.entered = false;
            Take::Box(false)
        }
        Drag::Drop(_) => {
            if std::mem::take(&mut s.entered) && free {
                Take::Link
            } else {
                Take::Nothing
            }
        }
    }
}

fn dragged(d: mimi_shell::drop::Drag) {
    let ringing = alarm::ringing();
    if ringing {
        // The converter's box goes dark too.
        convert::drag(&mimi_shell::drop::Drag::Leave, false);
    }
    // A tucked Mimi takes no file either (mimi-1.2 canEat).
    let over = match with(|s| takes(s, ringing || crate::win::tucked(), &d)) {
        Take::Nothing => return,
        Take::Box(on) => on,
        Take::Link => {
            if let mimi_shell::drop::Drag::Drop(paths) = d
                && let Some(path) = paths.into_iter().find(|p| !p.is_empty())
            {
                link::begin(None, Some(path));
            }
            false
        }
        Take::Convert => {
            crate::panels::convert::drag(&d, false);
            return;
        }
    };
    with(|s| {
        s.drop_on = over;
        s.popped = false;
    });
    // "Over" repeats; a drag that ends with no "leave" must not leave the box.
    DROP_END.with(|t| t.start(TimerMode::SingleShot, Duration::from_secs(3), || job(|_| with(|s| s.drop_on = false))));
}

/// Where a card goes on this page: under the note field and its line. The phone link has no field there.
pub fn card_top(keys: bool) -> f32 {
    with(|s| match () {
        _ if s.beam.is_some() => notice::TOP,
        // No pictures: under the note field, the notes go on below it.
        _ if counts(s).0 == 0 => 118.0,
        // The picture row is hidden whole: the card stands in the middle of its room, above the notes.
        _ if keys => 128.0,
        _ => 154.0,
    })
}

/// Runs outside the island's turn: the drag has its own message loop and returns when it ends.
fn drag_out(ui: &slint::Weak<PanelWindow>, id: &str) {
    touched();
    match mimi_core::shelf::drag_path(id.to_owned()) {
        Ok(path) if work::testing() => note!("test: drag out {}", path.is_file()),
        Ok(path) => {
            DRAGGING.set(true);
            let result = mimi_shell::dragout::drag_out(&path);
            DRAGGING.set(false);
            if let Err(e) = result {
                say(Msg::Error(e));
            }
        }
        Err(e) => say(Msg::Error(e)),
    }
    // The drag loop took the release of the button: the press on the card is over.
    if let Some(ui) = ui.upgrade() {
        ui.window().dispatch_event(slint::platform::WindowEvent::PointerExited);
    }
    work::send(Cmd::Refresh);
    job(|_| {});
}

/// The line under the Shelf tile of Home, "" for an empty shelf.
pub fn home_sub(ui: &PanelWindow, lang: i32) -> String {
    let n = with(|s| s.pics.len());
    if n == 0 {
        return String::new();
    }
    let list: Vec<SharedString> = ui.global::<ShelfData>().get_words().iter().collect();
    Words(&list).count(Word::Things, n, lang)
}

// ---- the window ----

fn wire(ui: &PanelWindow) {
    let data = ui.global::<ShelfData>();
    data.set_pics(ModelRc::from(PICS.with(Clone::clone)));
    data.set_notes(ModelRc::from(NOTES.with(Clone::clone)));
    data.set_pick(ModelRc::from(PICK.with(Clone::clone)));
    data.on_act(|action, id| job(move |_| act(&action, &id)));
    data.on_add_note(|line| {
        job(move |_| {
            touched();
            // Enter on an empty field ends a quick note.
            if line.trim().is_empty() {
                events::push(Ev::Host(Sig::NoteDone(false)));
            }
            work::send(Cmd::Note(line.to_string()));
        });
    });
    data.on_typed(|line| {
        job(move |_| {
            touched();
            with(|s| s.draft = line.chars().take(text::NOTE_MAX).collect());
        });
    });
    data.on_shown(|| job(|_| attach()));
    data.on_hovered(|| job(|_| touched()));
    let weak = ui.as_weak();
    data.on_drag(move |id| {
        let weak = weak.clone();
        Timer::single_shot(Duration::ZERO, move || drag_out(&weak, &id));
    });
}

fn act(action: &str, id: &str) {
    touched();
    match action {
        "pin" => {
            if let Some(on) = with(|s| s.pics.iter().find(|p| p.item.id == id).map(|p| !p.item.pinned)) {
                work::send(Cmd::Pin(id.to_owned(), on));
            }
        }
        "del" => work::send(Cmd::Delete(id.to_owned())),
        "open" => work::send(Cmd::Open(id.to_owned())),
        "text" | "jpg" | "pdf" => {
            if with(|s| s.busy.insert(id.to_owned())) {
                work::make(
                    id.to_owned(),
                    match action {
                        "text" => "text",
                        "jpg" => "jpg",
                        _ => "pdf",
                    },
                );
            }
        }
        "copy" => {
            if let Some(line) = with(|s| s.pics.iter().find(|p| p.item.id == id).map(|p| p.item.text.clone())) {
                work::send(Cmd::Copy(line, Msg::Copied));
            }
        }
        "phone" => link::begin(Some(id.to_owned()), None),
        "from-phone" => link::begin(None, None),
        "adapter" => link::choose(id),
        "beam-stop" => link::stop(),
        "beam-copy" => link::copy(),
        "fix" => {
            with(|s| s.toast = None);
            if !work::testing()
                && let Err(e) = mimi_core::shelf::ocr::shelf_ocr_fix()
            {
                say(Msg::Error(e));
            }
        }
        _ => {}
    }
}

/// Only rows that differ change, so a card keeps its focus and a press that is on.
fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (i, row) in rows.into_iter().enumerate() {
        match model.row_data(i) {
            Some(old) if old == row => {}
            Some(_) => model.set_row_data(i, row),
            None => model.push(row),
        }
    }
}

fn row(p: &Pic, busy: bool) -> ShelfPic {
    let thumb = p.thumb.as_ref().map(|buffer| IMAGES.with_borrow_mut(|m| m.entry(p.item.id.clone()).or_insert_with(|| Image::from_rgba8(buffer.clone())).clone()));
    ShelfPic {
        id: p.item.id.as_str().into(),
        name: p.item.name.as_str().into(),
        has_thumb: thumb.is_some(),
        thumb: thumb.unwrap_or_default(),
        badge: text::badge(&p.item.kind, &p.item.file).into(),
        pinned: p.item.pinned,
        chips: text::chips(&p.item.file),
        busy,
        missing: p.missing,
    }
}

fn message(words: &Words<SharedString>, m: &Msg, lang: i32) -> String {
    let w = |w| words.get(w).to_owned();
    match m {
        Msg::Saved => w(Word::Saved),
        Msg::Copied => w(Word::Copied),
        Msg::CopyFailed => w(Word::CopyFailed),
        Msg::LinkCopied => w(Word::LinkCopied),
        Msg::PdfReady => w(Word::PdfReady),
        Msg::JpgReady => w(Word::JpgReady),
        Msg::NoLanguage => w(Word::NoLanguage),
        Msg::NoWifi => w(Word::NoWifi),
        Msg::Ocr(0) => w(Word::OcrNone),
        Msg::Ocr(n) => words.count(Word::Ocr, *n, lang),
        Msg::Error(e) => w(text::error_word(e)),
    }
}

/// The line under the note field, and true when it is a warning: a message, else a list that is not saved, else a
/// hint or the count.
fn line(words: &Words<SharedString>, s: &State, pics: usize, lang: i32) -> (String, bool) {
    if let Some(m) = &s.toast {
        let warn = matches!(m, Msg::Error(_) | Msg::CopyFailed | Msg::NoWifi | Msg::NoLanguage);
        return (message(words, m, lang), warn);
    }
    match s.save {
        SaveState::Failed => (words.get(Word::SaveFailed).into(), true),
        SaveState::Held => (words.get(Word::Held).into(), true),
        // The phone link has a standing note there: only a message or a fault takes its place.
        SaveState::Saved if s.beam.is_some() => (String::new(), false),
        SaveState::Saved if pics > 0 => (words.get(Word::DragHint).into(), false),
        SaveState::Saved if s.pics.is_empty() => (words.get(Word::Empty).into(), false),
        SaveState::Saved => (words.count(Word::Things, s.pics.len(), lang), false),
    }
}

fn counts(s: &State) -> (usize, usize) {
    let notes = s.pics.iter().filter(|p| p.item.kind == "note").count();
    (s.pics.len() - notes, notes)
}

fn height() -> Option<f32> {
    Some(with(|s| {
        let (pics, notes) = counts(s);
        text::height(pics, notes, s.beam.is_some())
    }))
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    if !with(|s| std::mem::replace(&mut s.open, true)) {
        work::send(Cmd::Show(true));
    }
    let lang = Backend::words(ctx.lang);
    let data = ui.global::<ShelfData>();
    let list: Vec<SharedString> = data.get_words().iter().collect();
    let words = Words(&list);
    with(|s| {
        let (pics, notes) = counts(s);
        IMAGES.with_borrow_mut(|m| m.retain(|id, _| s.pics.iter().any(|p| &p.item.id == id)));
        PICS.with(|m| sync(m, s.pics.iter().filter(|p| p.item.kind != "note").map(|p| row(p, s.busy.contains(&p.item.id))).collect()));
        NOTES.with(|m| sync(m, s.pics.iter().filter(|p| p.item.kind == "note").map(|p| ShelfNote { id: p.item.id.as_str().into(), text: p.item.text.as_str().into() }).collect()));
        PICK.with(|m| sync(m, s.beam.iter().flat_map(|b| &b.pick).map(|(ip, name)| format!("{name} ({ip})").into()).collect()));
        data.set_body(text::height(pics, notes, s.beam.is_some()));
        data.set_loading(!s.loaded);
        let (status, warn) = line(&words, s, pics, lang);
        data.set_status(status.into());
        data.set_warn(warn);
        data.set_fix(s.toast == Some(Msg::NoLanguage));
        data.set_drop(s.drop_on);
        if data.get_draft() != s.draft.as_str() {
            data.set_draft(s.draft.as_str().into());
        }
        link::fill(&data, s.beam.as_ref(), &words, lang);
    });
    // The countdown: once a second while a link shows.
    let live = with(|s| s.beam.as_ref().is_some_and(|b| b.link.is_some()));
    TICK.with(|t| {
        if !live {
            t.stop();
        } else if !t.running() {
            t.start(TimerMode::Repeated, Duration::from_secs(1), || job(|_| {}));
        }
    });
}

/// Back or Esc: the phone link ends and the list comes back.
fn back() -> bool {
    let linked = with(|s| s.beam.is_some());
    if linked {
        link::stop();
    }
    linked
}

/// The panel goes away: the thumbnails are freed. The list and a running phone link stay.
fn closed() {
    with(|s| (s.open, s.popped, s.drop_on, s.entered, s.hwnd, s.toast) = (false, false, false, false, 0, None));
    [&TICK, &TOAST_END, &DROP_END, &POP_END].into_iter().for_each(|t| t.with(Timer::stop));
    work::send(Cmd::Show(false));
    // The window still fades out: the pictures go after it, or the empty box would flash.
    FREE.with(|t| t.start(TimerMode::SingleShot, Duration::from_millis(500), free));
}

fn free() {
    if with(|s| s.open) {
        return;
    }
    with(|s| s.pics.iter_mut().for_each(|p| p.thumb = None));
    PICS.with(|m| m.set_vec(Vec::new()));
    IMAGES.with_borrow_mut(HashMap::clear);
}

#[cfg(test)]
#[path = "shelf_keys_tests.rs"]
mod keys_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_stands_in_the_picture_row_and_above_a_list_of_notes_only() {
        with(|s| s.pics = vec![pic("note", "")]);
        assert_eq!((card_top(false), card_top(true)), (118.0, 118.0), "a note is no picture");
        with(|s| s.pics = vec![pic("note", ""), pic("shot", "a.png")]);
        assert_eq!((card_top(false), card_top(true)), (154.0, 128.0));
    }

    fn pic(kind: &str, file: &str) -> Pic {
        let item = mimi_core::shelf::Item { id: file.into(), kind: kind.into(), name: file.into(), file: file.into(), w: 1, h: 1, bytes: 1, at: 0, text: String::new(), pinned: false };
        Pic { item, thumb: None, missing: false }
    }

    #[test]
    fn the_line_shows_a_message_then_a_save_fault_then_a_hint() {
        let list: Vec<SharedString> = (0..=Word::ErrOther as usize).map(|i| format!("w{i} {{n}}").into()).collect();
        let words = Words(&list);
        let at = |w: Word| format!("w{} {{n}}", w as usize);
        let mut s = State::default();
        assert_eq!(line(&words, &s, 0, 0), (at(Word::Empty), false));
        s.pics = vec![pic("note", ""), pic("shot", "a.png")];
        assert_eq!(counts(&s), (1, 1));
        assert_eq!(line(&words, &s, 1, 0), (at(Word::DragHint), false));
        s.save = SaveState::Failed;
        assert_eq!(line(&words, &s, 1, 0), (at(Word::SaveFailed), true));
        s.save = SaveState::Held;
        assert_eq!(line(&words, &s, 1, 0), (at(Word::Held), true));
        s.toast = Some(Msg::Saved);
        assert_eq!(line(&words, &s, 1, 0), (at(Word::Saved), false));
        s.toast = Some(Msg::Error("That file is gone.".into()));
        assert_eq!(line(&words, &s, 1, 0), (at(Word::ErrFileGone), true));
        // Under the phone link: nothing, so that the Wi-Fi note shows; a fault still does.
        (s.beam, s.toast, s.save) = (Some(Beam::default()), None, SaveState::Saved);
        assert_eq!(line(&words, &s, 1, 0), (String::new(), false));
        s.save = SaveState::Failed;
        assert_eq!(line(&words, &s, 1, 0), (at(Word::SaveFailed), true));
    }

    #[test]
    fn a_file_on_a_closed_shelf_is_the_converters_and_never_starts_the_phone_link() {
        use mimi_shell::drop::Drag;
        let (enter, drop) = (Drag::Enter(vec!["a".into()]), Drag::Drop(vec!["a".into()]));
        let mut s = State::default();
        assert_eq!(takes(&mut s, false, &enter), Take::Convert);
        assert_eq!(takes(&mut s, false, &drop), Take::Convert);
        // The shelf came up by itself during the drag: that drag did not come over the open shelf.
        takes(&mut s, false, &enter);
        s.open = true;
        assert_eq!(takes(&mut s, false, &drop), Take::Nothing);
        assert_eq!(takes(&mut s, false, &enter), Take::Box(true));
        assert_eq!(takes(&mut s, false, &Drag::Over), Take::Box(true));
        assert_eq!(takes(&mut s, false, &drop), Take::Link);
    }

    #[test]
    fn a_drop_during_a_ring_is_ignored() {
        let drop = mimi_shell::drop::Drag::Drop(vec!["a".into()]);
        for open in [true, false] {
            let mut s = State { open, entered: true, ..State::default() };
            assert_eq!(takes(&mut s, true, &drop), Take::Box(false));
        }
    }

    #[test]
    fn only_a_shelf_that_opened_by_itself_counts_as_popped() {
        events::take();
        pop();
        let queued = events::take();
        assert!(matches!(queued[..], [Ev::Show("shelf"), Ev::Job(_)]), "{queued:?}");
        assert!(!with(|s| s.popped));
        // The island refused the "Show" (another panel is open).
        popped();
        assert!(!with(|s| s.popped));
    }

    #[test]
    fn the_watchers_never_run_in_a_test_and_are_off_until_asked() {
        assert!(!wanted(true, true, true));
        assert!(!wanted(false, false, false));
        assert!(wanted(false, true, false) && wanted(false, false, true));
    }

    #[test]
    fn a_card_shows_what_the_file_allows() {
        let card = row(&pic("file", "a.pdf"), false);
        assert_eq!((card.badge.as_str(), card.chips, card.has_thumb), ("PDF", 2, false));
        assert_eq!(row(&pic("shot", "b.png"), true).chips, 0);
    }
}
