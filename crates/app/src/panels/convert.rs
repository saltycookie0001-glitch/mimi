//! The converter panel (mimi-1.2: convert.ts). The work is mimi-core's (convert, convert_setup); this module keeps the
//! state, so that a conversion goes on while the panel is closed, and puts it into the panel. Slow work runs on a
//! thread of its own and comes back as an event (conv-*). A ticket that nobody saw comes as a card.

use super::{Ctx, Def, job};
use crate::backend::Backend;
use crate::events::{self, Ev};
use crate::log::note;
use crate::notice;
use crate::{ConvTile, ConvertData, PanelWindow};
use mimi_core::convert;
use mimi_core::convert_setup::{self, find, fresh_path};
use mimi_core::events::{Emit, send};
use serde_json::{Value, json};
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[path = "convert_rules.rs"]
mod rules;

pub const DEF: Def = Def { start, wire, fill, event, closed, card, answer, height, ..Def::NONE };

/// The body heights: the drop row, the wide Install key, the working line and the ticket.
const H_EMPTY: f32 = 136.0;
const H_TOOLS: f32 = 172.0;
const H_BUSY: f32 = 164.0;
const H_DONE: f32 = 178.0;

/// The body with this many format keys, three in a row.
fn h_pick(tiles: usize) -> f32 {
    // A type with no route has the file card only.
    120.0 + tiles.div_ceil(3) as f32 * 48.0
}

fn height() -> Option<f32> {
    Some(with(|s| if s.height > 0.0 { s.height } else { H_EMPTY }))
}

struct Work {
    id: u64,
    name: String,
    target: String,
    started: Instant,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

#[derive(Clone)]
struct Done {
    /// The new file's name; Err: the core's error.
    made: Result<(String, u64), String>,
    target: String,
}

#[derive(Default)]
struct State {
    emit: Option<Emit>,
    /// Where the last choices are kept.
    saved: Option<PathBuf>,
    last: serde_json::Map<String, Value>,
    /// The panel shows.
    open: bool,
    file: Option<String>,
    more: bool,
    /// The tools this PC has; None until the check is back.
    have: Option<Vec<String>>,
    work: Option<Work>,
    jobs: u64,
    done: Option<Done>,
    carded: bool,
    /// The step of a running install ("" = starting); None: no install.
    installing: Option<(String, u64, u64)>,
    install_error: String,
    /// What the Install key installs, and the format to make afterwards.
    wanted: (Vec<&'static str>, Option<String>),
    browsing: bool,
    hot: bool,
    /// What the last fill needs.
    height: f32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
    static HOT_END: Timer = Timer::default();
    static ATTACHED: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

fn with<R>(work: impl FnOnce(&mut State) -> R) -> R {
    STATE.with_borrow_mut(work)
}

/// A scratch run: no dialog, no install, no other program's window.
fn testing() -> bool {
    std::env::var_os("MIMI_SCRATCH").is_some() || std::env::args().any(|a| a == "--no-input" || a == "--off-screen")
}

fn test_var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|_| testing())
}

fn start(backend: &Backend) {
    let saved = backend.dir.join("convert.json");
    let last = std::fs::read(&saved).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    with(|s| {
        s.emit = Some(backend.emit.clone());
        s.saved = Some(saved);
        s.last = last;
    });
}

fn emit() -> Option<Emit> {
    with(|s| s.emit.clone())
}

/// A conversion or a tool install runs: a restart would end it.
pub fn running() -> bool {
    with(|s| s.work.is_some() || s.installing.is_some())
}

/// At exit: a running engine is ended and its temporary files go, within `limit`.
pub fn stop(limit: Duration) {
    let Some(mut work) = with(|s| s.work.take()) else { return };
    work.stop.store(true, Ordering::SeqCst);
    let until = Instant::now() + limit;
    if let Some(thread) = work.thread.take() {
        while !thread.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn check_tools() {
    let Some(emit) = emit() else { return };
    let fake = test_var("MIMI_CONVERT_HAVE");
    std::thread::spawn(move || {
        let have: Vec<String> = match fake {
            Some(list) => list.split(',').map(str::to_owned).collect(),
            None => {
                let path = fresh_path();
                rules::TOOLS.iter().filter(|t| find(t, &path).is_some()).map(|t| (*t).to_owned()).collect()
            }
        };
        send(&emit, "conv-tools", &json!({ "have": have }));
    });
}

fn choose(path: String) {
    with(|s| {
        if s.work.is_some() {
            return;
        }
        (s.file, s.more, s.done, s.hot) = (Some(path), false, None, false);
        s.install_error.clear();
        // The format was picked for the file before: a running install must not convert this one (1.2 compares the file).
        s.wanted.1 = None;
        uncard(s);
    });
    check_tools();
}

/// The card of an unseen ticket is not needed any more.
fn uncard(s: &mut State) {
    if std::mem::take(&mut s.carded) {
        notice::retract("convert", "done");
    }
}

fn browse() {
    if with(|s| std::mem::replace(&mut s.browsing, true)) {
        return;
    }
    let Some(emit) = emit() else { return };
    // The dialog is owned by the panel window: it stays above it, and a click in it is a click on Mimi.
    let owner = crate::panel::hwnd().map(|h| h.0 as isize);
    // A test run opens no dialog. MIMI_CONVERT_DIALOG (ring-all.ps1) shows the real one for "Another file", and only on
    // a desktop that nobody sees.
    let real = test_var("MIMI_CONVERT_DIALOG").is_some() && with(|s| s.file.is_some()) && crate::host::desktop() != "Default";
    let fake = (testing() && !real).then(|| std::env::var("MIMI_CONVERT_PICK").ok());
    std::thread::spawn(move || {
        let path = match fake {
            Some(path) => path,
            None => convert::convert_browse(|title| mimi_shell::dialog::pick_file(title, owner)),
        };
        send(&emit, "conv-picked", &json!({ "path": path }));
    });
}

fn go(target: String) {
    let Some(emit) = emit() else { return };
    with(|s| {
        let (Some(file), None) = (s.file.clone(), &s.work) else { return };
        s.last.insert(rules::ext(&file), Value::from(target.clone()));
        if let (Some(at), Ok(bytes)) = (&s.saved, serde_json::to_vec(&s.last)) {
            // Only the order of the tiles: a failed write costs nothing else.
            if std::fs::write(at, bytes).is_err() {
                note!("convert: last choice not saved");
            }
        }
        s.jobs += 1;
        let (id, stop) = (s.jobs, Arc::new(AtomicBool::new(false)));
        let name = rules::name(&file).to_owned();
        let (cancel, to) = (stop.clone(), target.clone());
        let thread = std::thread::spawn(move || {
            let made = mimi_core::async_runtime::block_on(convert::convert_file_job(file, to, cancel));
            let payload = match made {
                Ok((path, bytes)) => json!({ "id": id, "path": path, "bytes": bytes }),
                Err(error) => json!({ "id": id, "error": error }),
            };
            send(&emit, "conv-done", &payload);
        });
        s.work = Some(Work { id, name, target, started: Instant::now(), stop, thread: Some(thread) });
    });
}

fn install() {
    let Some(emit) = emit() else { return };
    let tools: Vec<String> = with(|s| {
        if s.installing.is_some() {
            return Vec::new();
        }
        s.install_error.clear();
        s.installing = Some((String::new(), 0, 0));
        s.wanted.0.iter().map(|t| (*t).to_owned()).collect()
    });
    if tools.is_empty() {
        return;
    }
    // A test run shows the step and installs nothing.
    if testing() {
        note!("test: would install {tools:?} with winget");
        send(&emit, "conv-setup", &json!({ "name": rules::label(&tools[0]), "n": 1, "total": tools.len() }));
        return;
    }
    std::thread::spawn(move || {
        let result = mimi_core::async_runtime::block_on(convert_setup::convert_install(emit.clone(), tools));
        let payload = match result.map(|t| serde_json::to_value(t).unwrap_or_default()) {
            Ok(tools) => json!({ "have": tools["have"] }),
            Err(error) => json!({ "error": error }),
        };
        send(&emit, "conv-installed", &payload);
    });
}

fn strings(v: &Value) -> Option<Vec<String>> {
    Some(v.as_array()?.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
}

fn event(name: &str, value: &Value) {
    match name {
        "conv-tools" => with(|s| s.have = strings(&value["have"])),
        "conv-picked" => {
            with(|s| s.browsing = false);
            if let Some(path) = value["path"].as_str() {
                choose(path.to_owned());
                // The panel went away under the dialog: the picked file still shows.
                if !with(|s| s.open) {
                    events::push(Ev::Show("convert"));
                }
            }
        }
        "conv-setup" => with(|s| {
            // A late step must not undo the end.
            if s.installing.is_some() {
                s.installing = Some((value["name"].as_str().unwrap_or_default().to_owned(), value["n"].as_u64().unwrap_or(1), value["total"].as_u64().unwrap_or(1)));
            }
        }),
        "conv-installed" => {
            let next = with(|s| {
                s.installing = None;
                match strings(&value["have"]) {
                    Some(have) => {
                        let complete = s.wanted.0.iter().all(|t| have.iter().any(|h| h == t));
                        s.have = Some(have);
                        s.wanted.1.take().filter(|_| complete)
                    }
                    None => {
                        s.install_error = value["error"].as_str().unwrap_or_default().to_owned();
                        None
                    }
                }
            });
            if let Some(target) = next {
                go(target);
            }
        }
        "conv-done" => done(value),
        _ => {}
    }
}

fn done(value: &Value) {
    let card = with(|s| {
        let work = s.work.take_if(|w| Some(w.id) == value["id"].as_u64())?;
        // An engine's message names the whole path: the folder goes, the file's name stays readable.
        let folder = s.file.as_deref().and_then(|f| f.rfind(['\\', '/']).map(|i| f[..=i].to_owned()));
        let error = value["error"].as_str().map(|e| folder.map_or_else(|| e.to_owned(), |f| e.replace(&f, "")));
        let error = error.as_deref();
        // Stopped by the user: back to the formats.
        if error == Some("Cancelled.") {
            return None;
        }
        let made = match error {
            Some(e) => Err(e.to_owned()),
            None => Ok((rules::name(value["path"].as_str().unwrap_or_default()).to_owned(), value["bytes"].as_u64().unwrap_or(0))),
        };
        (s.done, s.file) = (Some(Done { made, target: work.target }), None);
        s.carded = !s.open;
        Some(s.carded)
    });
    if card == Some(true) {
        notice::post("convert", "done");
    }
}

fn open_result(folder: bool) {
    if testing() {
        return note!("test: open the converted file, folder={folder}");
    }
    std::thread::spawn(move || {
        if convert::convert_open(&mimi_shell::opener::opener(), folder).is_err() {
            note!("convert: the result could not be opened");
        }
    });
}

fn act(action: &str, id: &str) {
    match action {
        "browse" => browse(),
        "more" => with(|s| s.more = true),
        "pick" => {
            let missing = with(|s| {
                let src = rules::ext(s.file.as_deref().unwrap_or_default());
                let missing = rules::missing_for(&src, id, s.have.as_deref());
                if !missing.is_empty() {
                    s.wanted = (missing.clone(), Some(id.to_owned()));
                }
                missing
            });
            if missing.is_empty() { go(id.to_owned()) } else { install() }
        }
        "install" => install(),
        "cancel" => with(|s| {
            if let Some(w) = &s.work {
                w.stop.store(true, Ordering::SeqCst);
            }
        }),
        "open" | "folder" => {
            open_result(action == "folder");
            with(|s| s.done = None);
        }
        "close" => with(|s| s.done = None),
        _ => {}
    }
}

/// Files over Mimi (the shelf's drop target hands them on). False: the shelf is open and takes them itself (1.2).
pub fn drag(d: &mimi_shell::drop::Drag, shelf_open: bool) -> bool {
    use mimi_shell::drop::Drag;
    if shelf_open {
        return false;
    }
    let (show, picked) = with(|s| {
        // One job at a time: a file that comes now is left alone.
        if s.work.is_some() {
            s.hot = false;
            return (false, None);
        }
        match d {
            Drag::Enter(_) | Drag::Over => {
                s.hot = true;
                (matches!(d, Drag::Enter(_)) && !s.open, None)
            }
            Drag::Leave => {
                s.hot = false;
                (false, None)
            }
            // ponytail: one file at a time, the first one (as 1.2).
            Drag::Drop(paths) => {
                s.hot = false;
                let first = paths.iter().find(|p| !p.is_empty()).cloned();
                (first.is_some() && !s.open, first)
            }
        }
    });
    if let Some(path) = picked {
        choose(path);
    }
    if show {
        events::push(Ev::Open("convert".into()));
    }
    // "Over" repeats; a drag that ends with no "leave" must not leave the box lit.
    HOT_END.with(|t| t.start(TimerMode::SingleShot, Duration::from_secs(3), || job(|_| with(|s| s.hot = false))));
    true
}

fn wire(ui: &PanelWindow) {
    let data = ui.global::<ConvertData>();
    data.on_act(|action, id| job(move |_| act(&action, &id)));
    data.on_shown(|| {
        job(|_| {
            let Some(hwnd) = crate::panel::hwnd() else { return };
            let hwnd = hwnd.0 as isize;
            if ATTACHED.replace(hwnd) != hwnd {
                super::shelf::drop_target(hwnd);
            }
        });
    });
    data.on_tick(|| job(|_| {}));
}

fn closed() {
    with(|s| leave(s, super::alarm::ringing()));
}

/// The page goes away.
fn leave(s: &mut State, ringing: bool) {
    s.open = false;
    s.hot = false;
    // mimi-1.2 leftPick: a half-done pick is dropped. A job goes on, and its ticket comes as a card. A ring takes the
    // page without the owner's word: the chosen file stays.
    s.done = None;
    if s.work.is_none() && !s.browsing && !ringing {
        (s.file, s.more) = (None, false);
        s.install_error.clear();
    }
}

/// The words with a name or a number in them, in the order of ConvertData.words.
#[derive(Clone, Copy)]
enum Word {
    Needs,
    FreeOnce,
    SetupStep,
    Chewing,
    NextTo,
    Bytes,
    Kilobytes,
    Megabytes,
    MoreOne,
    MoreFew,
    MoreMany,
    Starting,
}

fn word(ui: &PanelWindow, w: Word) -> String {
    use slint::Model;
    ui.global::<ConvertData>().get_words().row_data(w as usize).map(Into::into).unwrap_or_default()
}

fn size(ui: &PanelWindow, bytes: u64) -> String {
    let (unit, n) = rules::size(bytes);
    word(ui, [Word::Bytes, Word::Kilobytes, Word::Megabytes][unit]).replace("{n}", &n)
}

/// The line under the name on the ticket.
fn under(ui: &PanelWindow, made: &Result<(String, u64), String>, words: i32) -> String {
    match made {
        Ok((_, bytes)) => word(ui, Word::NextTo).replace("{size}", &size(ui, *bytes)),
        // An engine's line without its "No route: " start is one of the listed ones.
        Err(e) => rules::te(e.strip_prefix("No route: ").unwrap_or(e), words),
    }
}

fn tile(key: &str, big: &str, why: &str, small: String) -> ConvTile {
    let why = rules::WHY.iter().position(|w| *w == why);
    let brand = why.is_none() && small.is_empty();
    ConvTile { key: key.into(), big: big.into(), why: why.map_or(-1, |w| w as i32), small: if brand { SharedString::new() } else { small.into() }, more: false }
}

fn fill(ui: &PanelWindow, ctx: &Ctx) {
    let d = ui.global::<ConvertData>();
    let words = Backend::words(ctx.lang);
    with(|s| {
        s.open = true;
        uncard(s);
        d.set_hot(s.hot);
        if let Some(w) = &s.work {
            s.height = H_BUSY;
            let secs = w.started.elapsed().as_secs();
            d.set_phase(3);
            d.set_file(rules::short(&w.name, 40).into());
            d.set_file_ext(w.target.to_uppercase().into());
            d.set_busy(word(ui, Word::Chewing).replace("{name}", &rules::short(&w.name, 30)).into());
            d.set_elapsed(format!("{}:{:02}", secs / 60, secs % 60).into());
            d.set_stopping(w.stop.load(Ordering::SeqCst));
            return;
        }
        if let Some(done) = &s.done {
            s.height = H_DONE;
            d.set_phase(4);
            d.set_ok(done.made.is_ok());
            d.set_result_name(done.made.as_ref().map(|m| rules::short(&m.0, 36)).unwrap_or_default().into());
            d.set_result_ext(done.target.to_uppercase().into());
            d.set_result_sub(under(ui, &done.made, words).into());
            return;
        }
        let Some(file) = &s.file else {
            s.height = H_EMPTY;
            d.set_phase(0);
            return;
        };
        let src = rules::ext(file);
        let list = rules::targets(&src, s.last.get(&src).and_then(Value::as_str));
        let missing = if list.is_empty() { Vec::new() } else { rules::missing(&src, s.have.as_deref()) };
        d.set_file(rules::short(rules::name(file), 40).into());
        d.set_file_ext(src.chars().take(5).collect::<String>().to_uppercase().into());
        d.set_ask(if list.is_empty() {
            1
        } else if missing.is_empty() {
            0
        } else {
            2
        });
        if !missing.is_empty() {
            s.wanted = (missing, None);
        }
        let needs_tools = !list.is_empty() && !rules::missing(&src, s.have.as_deref()).is_empty();
        if needs_tools || s.installing.is_some() || !s.install_error.is_empty() {
            s.height = H_TOOLS;
            d.set_phase(2);
            d.set_ask(2);
            d.set_installing(s.installing.is_some());
            let names = s.wanted.0.iter().map(|t| rules::label(t)).collect::<Vec<_>>().join(", ");
            let note = match &s.installing {
                Some((name, _, _)) if name.is_empty() => word(ui, Word::Starting),
                Some((name, n, total)) => word(ui, Word::SetupStep).replace("{name}", name).replace("{n}", &n.to_string()).replace("{total}", &total.to_string()),
                None if !s.install_error.is_empty() => rules::te(&s.install_error, words).chars().take(80).collect(),
                None => word(ui, Word::FreeOnce).replace("{what}", &names),
            };
            d.set_install_note(note.into());
            return;
        }
        d.set_phase(1);
        let shown = if s.more || list.len() <= rules::SHOWN + 1 { list.len() } else { rules::SHOWN };
        let mut tiles: Vec<ConvTile> = list[..shown]
            .iter()
            .map(|(ext, why)| {
                let lack = rules::missing_for(&src, ext, s.have.as_deref());
                if lack.is_empty() {
                    let brand = if rules::WHY.contains(why) { String::new() } else { (*why).to_owned() };
                    tile(ext, &ext.to_uppercase(), why, brand)
                } else {
                    let names = lack.iter().map(|t| rules::label(t)).collect::<Vec<_>>().join(", ");
                    tile(ext, &ext.to_uppercase(), "", word(ui, Word::Needs).replace("{what}", &names))
                }
            })
            .collect();
        if shown < list.len() {
            let n = list.len() - rules::SHOWN;
            let form = [Word::MoreOne, Word::MoreFew, Word::MoreMany][rules::plural(n, words)];
            tiles.push(ConvTile { more: true, ..tile("more", "", "", word(ui, form).replace("{n}", &n.to_string())) });
        }
        s.height = h_pick(tiles.len());
        d.set_tiles(ModelRc::new(VecModel::from(tiles)));
    });
}

fn card(ui: &PanelWindow, ctx: &Ctx, _: &str) -> Option<notice::Card> {
    let done = with(|s| s.done.clone())?;
    let words = Backend::words(ctx.lang);
    let w = ui.global::<ConvertData>();
    let line = under(ui, &done.made, words);
    let (text, keys) = match &done.made {
        Ok((name, _)) => (format!("{} · {line}", rules::short(name, 30)), vec![w.get_open_word().into(), w.get_folder_word().into()]),
        Err(_) => (format!("{}: {line}", w.get_failed_word()), Vec::new()),
    };
    Some(notice::Card { text, keys, secs: Some(20) })
}

fn answer(_: &str, key: Option<usize>) {
    if let Some(key) = key {
        open_result(key == 1);
    }
    with(|s| (s.done, s.carded) = (None, false));
}

#[cfg(test)]
mod tests {
    use super::*;
    use mimi_shell::drop::Drag;

    fn file() -> Option<String> {
        with(|s| s.file.clone())
    }

    #[test]
    fn a_ring_keeps_the_chosen_file() {
        let mut s = State { open: true, file: Some("a.png".into()), ..State::default() };
        leave(&mut s, true);
        assert_eq!(s.file.as_deref(), Some("a.png"));
        leave(&mut s, false);
        assert_eq!(s.file, None, "left by the owner, a half-done pick is dropped");
    }

    #[test]
    fn a_dropped_file_is_picked_unless_the_shelf_is_open_or_a_job_runs() {
        let paths = vec![String::new(), r"C:\a\Şəkil.png".to_owned()];
        assert!(!drag(&Drag::Drop(paths.clone()), true), "the shelf keeps it");
        assert_eq!(file(), None);
        assert!(drag(&Drag::Enter(paths.clone()), false));
        assert!(with(|s| s.hot));
        assert!(drag(&Drag::Leave, false));
        assert!(!with(|s| s.hot));
        assert!(drag(&Drag::Drop(paths), false));
        assert_eq!(file().as_deref(), Some(r"C:\a\Şəkil.png"));
        // Leaving the panel drops a half-done pick.
        closed();
        assert_eq!(file(), None);
        with(|s| s.work = Some(Work { id: 1, name: "a.mp4".into(), target: "gif".into(), started: Instant::now(), stop: Arc::default(), thread: None }));
        assert!(drag(&Drag::Drop(vec![r"C:\a\b.png".into()]), false));
        assert_eq!(file(), None, "one job at a time");
        closed();
        assert!(with(|s| s.work.is_some()), "the job goes on");
    }

    #[test]
    fn a_new_file_drops_the_format_picked_for_the_old_one() {
        with(|s| (s.file, s.wanted) = (Some("a.mp4".into()), (vec!["ffmpeg"], Some("mp3".into()))));
        choose("b.png".into());
        assert_eq!(with(|s| s.wanted.1.clone()), None);
    }

    #[test]
    fn a_stopped_job_keeps_the_file_and_a_finished_one_makes_a_ticket() {
        let work = |id| Work { id, name: "a.png".into(), target: "jpg".into(), started: Instant::now(), stop: Arc::default(), thread: None };
        with(|s| (s.open, s.file, s.work) = (true, Some("a.png".into()), Some(work(2))));
        done(&json!({ "id": 2, "error": "Cancelled." }));
        assert!(with(|s| s.work.is_none() && s.done.is_none() && s.file.is_some()));
        with(|s| s.work = Some(work(3)));
        done(&json!({ "id": 9, "error": "late" }));
        assert!(with(|s| s.work.is_some()), "an old answer is not this job's");
        done(&json!({ "id": 3, "path": r"C:\x\a (2).jpg", "bytes": 5 }));
        with(|s| {
            assert!(s.file.is_none() && !s.carded);
            assert_eq!(s.done.as_ref().unwrap().made, Ok(("a (2).jpg".into(), 5)));
        });
    }

    #[test]
    fn the_body_has_room_for_its_keys() {
        assert_eq!([h_pick(0), h_pick(1), h_pick(6), h_pick(9)], [120.0, 168.0, 216.0, 264.0]);
    }
}
