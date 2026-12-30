//! The colour picker (mimi-1.2 picker.ts and picker-util.ts): the Home key and Ctrl+Alt+C start a pick (mimi-shell
//! pick), the magnifier follows the cursor (loupe.rs), the colour goes to the clipboard as hex, a card shows it, and
//! the last 8 stay for the label of the Home key. UI thread only, but for the made-up desktop of a test run.

use crate::host::{self, Sig};
use crate::log::note;
use crate::loupe::Loupe;
use crate::theme::Theme;
use crate::{CardHostData, PanelWindow, notice};
use mimi_shell::pick::{self, CELLS, Click, Look, Pick, Refused, Screen, WinScreen};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
use std::time::Duration;

const FILE: &str = "picks";
/// picker-util.ts HISTORY.
const HISTORY: usize = 8;

/// A word in EN, RU, AZ (mimi-1.2 i18n). "{}" is the colour.
type Word = [&'static str; 3];
pub const HINT: Word = ["Enter picks · Esc cancels", "Enter выбирает · Esc отменяет", "Enter seçir · Esc ləğv edir"];
const TIP: Word = ["Pick a colour (Ctrl+Alt+C)", "Выбрать цвет (Ctrl+Alt+C)", "Rəng seç (Ctrl+Alt+C)"];
const LAST: Word = [". Last: {}", ". Последние: {}", ". Sonuncular: {}"];
const COPIED: Word = ["{} copied", "{} скопирован", "{} kopyalandı"];
const NOT_COPIED: Word = ["{} (not copied)", "{} (не скопирован)", "{} (kopyalanmadı)"];
const CLOSED: Word = ["Colour picker closed", "Выбор цвета закрыт", "Rəng seçici bağlandı"];
const NO_HOTKEYS: Word = ["Hotkeys are not available on this PC.", "Горячие клавиши недоступны на этом ПК.", "Qısayol düymələri bu kompüterdə əlçatan deyil."];
const KEY_TAKEN: Word = ["Another program uses the Enter or Esc key right now.", "Другая программа сейчас занимает Enter или Esc.", "Başqa proqram hazırda Enter və ya Esc düyməsindən istifadə edir."];
const NO_START: Word = ["Could not start the picker.", "Не удалось запустить выбор цвета.", "Rəng seçicini başlatmaq mümkün olmadı."];
const ERRORS: [Word; 3] = [NO_HOTKEYS, KEY_TAKEN, NO_START];

#[derive(Default)]
struct State {
    file: PathBuf,
    history: Vec<String>,
    /// A pick runs, from the start to its "done".
    on: bool,
    loupe: Option<Loupe>,
    /// The magnifier failed in this pick: it is not made again for every look.
    broken: bool,
    /// Mimi ended the pick (a ring, a full-screen program): no "closed" card for later.
    yielded: bool,
    theme: Option<&'static Theme>,
    words: usize,
    /// Each card is a new one, so that its time starts again.
    serial: u32,
    card: String,
}

thread_local!(static STATE: RefCell<State> = RefCell::default());

/// The newest look that the UI thread has not drawn yet: one post waits at a time, however fast the mouse is.
static NEWEST: Mutex<Option<Look>> = Mutex::new(None);

fn newest() -> std::sync::MutexGuard<'static, Option<Look>> {
    NEWEST.lock().unwrap_or_else(|e| e.into_inner())
}

/// "#RRGGBB", upper case.
fn is_hex(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

/// The stored list; anything that is not a colour is dropped.
fn parse(raw: &str) -> Vec<String> {
    let list: Vec<serde_json::Value> = serde_json::from_str(raw).unwrap_or_default();
    list.iter().filter_map(serde_json::Value::as_str).filter(|c| is_hex(c)).take(HISTORY).map(str::to_owned).collect()
}

/// The newest colour first, no duplicates, at most 8.
fn remember(list: &[String], hex: &str) -> Vec<String> {
    std::iter::once(hex.to_owned()).chain(list.iter().filter(|c| *c != hex).cloned()).take(HISTORY).collect()
}

/// Once when the app starts.
pub fn load(dir: &Path) {
    let file = dir.join(FILE);
    let history = parse(&std::fs::read_to_string(&file).unwrap_or_default());
    STATE.with_borrow_mut(|s| (s.history, s.file) = (history, file));
}

/// The name of the Home key: the tip and the last colours.
pub fn label(words: usize) -> String {
    STATE.with_borrow(|s| match s.history.is_empty() {
        true => TIP[words].to_owned(),
        false => TIP[words].to_owned() + &LAST[words].replace("{}", &s.history.join(", ")),
    })
}

fn post_card(id: String) {
    let old = STATE.with_borrow_mut(|s| std::mem::replace(&mut s.card, id.clone()));
    notice::retract(notice::HOST, &old);
    notice::post_first(notice::HOST, &id);
}

fn next() -> u32 {
    STATE.with_borrow_mut(|s| {
        s.serial += 1;
        s.serial
    })
}

fn failed(words: usize, error: usize) {
    STATE.with_borrow_mut(|s| s.words = words);
    post_card(format!("failed:{}:{error}", next()));
}

/// Starts a pick; one that runs already stays as it is.
pub fn start(theme: &'static Theme, words: usize) {
    if STATE.with_borrow(|s| s.on) || pick::busy() {
        return;
    }
    let Some(keys) = host::keys() else { return failed(words, 0) };
    STATE.with_borrow_mut(|s| {
        (s.theme, s.words) = (Some(theme), words);
        (s.broken, s.yielded) = (false, false);
    });
    newest().take();
    let on = |p| match p {
        // Not through the queue of the island: up to 60 a second, and no screen content in the log.
        Pick::Live(look) => {
            if newest().replace(look).is_none() {
                let _ = slint::invoke_from_event_loop(|| {
                    let look = newest().take();
                    if let Some(look) = look {
                        live(&look);
                    }
                });
            }
        }
        Pick::Done(hex) => host::post(Sig::Picked(hex)),
    };
    let started = if host::fake() {
        TEST.store(0, SeqCst);
        pick::start(keys, || Some(Fake::new()), on)
    } else {
        pick::start(keys, WinScreen::new, on)
    };
    match started {
        Ok(()) => {
            note!("pick started");
            STATE.with_borrow_mut(|s| s.on = true);
        }
        Err(Refused::Busy) => {}
        Err(Refused::KeyTaken) => failed(words, 1),
        Err(Refused::Failed) => failed(words, 2),
    }
}

fn live(look: &Look) {
    STATE.with_borrow_mut(|s| {
        let (true, false, Some(theme)) = (s.on, s.broken, s.theme) else { return };
        if s.loupe.is_none() {
            s.loupe = Loupe::new().inspect_err(|e| note!("no magnifier: {e}")).ok();
            s.broken = s.loupe.is_none();
        }
        if let Some(l) = &mut s.loupe
            && let Err(e) = l.show(look, theme, HINT[s.words])
        {
            note!("magnifier failed: {e}");
            (s.loupe, s.broken) = (None, true);
        }
    });
}

/// A ring or a full-screen program: Mimi ends the pick herself.
pub fn give_way() {
    STATE.with_borrow_mut(|s| s.yielded = true);
    pick::cancel();
}

/// At exit.
pub fn shut() {
    // try_with and try_borrow: it may run while Windows ends the session.
    let _ = STATE.try_with(|s| s.try_borrow_mut().map(|mut s| (s.on, s.loupe) = (false, None)));
}

/// The pick is over: the magnifier goes, the colour goes to the clipboard.
pub fn done(hex: Option<String>) {
    let yielded = STATE.with_borrow_mut(|s| {
        (s.on, s.loupe) = (false, None);
        s.yielded
    });
    note!("pick done picked={}", hex.is_some());
    let Some(hex) = hex.filter(|h| is_hex(h)) else {
        if !yielded {
            post_card(format!("closed:{}", next()));
        }
        return;
    };
    if host::fake() {
        note!("test: clipboard {hex}");
        return copied(hex, std::env::var_os("MIMI_TEST_CLIP_FAIL").is_none());
    }
    // Off the UI thread: another program may hold the clipboard.
    std::thread::spawn(move || {
        let ok = mimi_core::shelf::clip::clipboard_write(hex.clone()).is_ok();
        host::post(Sig::Copied(hex, ok));
    });
}

pub fn copied(hex: String, ok: bool) {
    let (file, json) = STATE.with_borrow_mut(|s| {
        s.history = remember(&s.history, &hex);
        (s.file.clone(), serde_json::to_string(&s.history).unwrap_or_default())
    });
    // ponytail: a failed write loses only the history of the label; the next pick writes all of it again.
    if let Err(e) = std::fs::write(&file, json) {
        note!("colour history not saved: {e}");
    }
    post_card(format!("picked:{}:{}:{hex}", next(), u8::from(ok)));
}

/// The words of a card of the picker, its seconds and its swatch.
fn parts(id: &str, words: usize) -> Option<(String, u32, Option<u32>)> {
    let mut f = id.split(':');
    match f.next()? {
        "picked" => {
            let (_, ok, hex) = (f.next()?, f.next()?, f.next().filter(|h| is_hex(h))?);
            let text = if ok == "1" { COPIED } else { NOT_COPIED }[words].replace("{}", hex);
            Some((text, 6, u32::from_str_radix(&hex[1..], 16).ok()))
        }
        // 1.5 s in mimi-1.2; a card counts whole seconds.
        "closed" => Some((CLOSED[words].to_owned(), 2, None)),
        "failed" => Some((ERRORS.get(f.nth(1)?.parse::<usize>().ok()?)?[words].to_owned(), 4, None)),
        _ => None,
    }
}

/// The card hook of "card-host" (notice.rs).
pub fn card(ui: &PanelWindow, words: usize, id: &str) -> Option<notice::Card> {
    let (text, secs, swatch) = parts(id, words)?;
    if let Some(rgb) = swatch {
        let data = ui.global::<CardHostData>();
        data.set_swatched(true);
        data.set_swatch(crate::theme::color(0xFF00_0000 | rgb));
    }
    Some(notice::Card { text, keys: Vec::new(), secs: Some(secs) })
}

// ---- the made-up desktop of a test run: no hook, no screen, no clipboard ----

/// A click that a test message asked for: 1 left, 2 right.
static TEST: AtomicU8 = AtomicU8::new(0);

/// WM_TEST_HOST: 1 Enter, 2 Esc, 3 left click, 4 right click.
pub fn test(what: u8) {
    match what {
        1 => pick::pressed(true),
        2 => pick::pressed(false),
        3 | 4 => TEST.store(what - 2, SeqCst),
        _ => {}
    }
}

struct Fake {
    at: (i32, i32),
    /// MIMI_TEST_PICK_MOVE: the cursor walks, so that a measurement has a magnifier that redraws.
    walk: Option<i32>,
}

impl Fake {
    /// MIMI_TEST_PICK_AT="x,y": where the made-up cursor rests.
    fn new() -> Self {
        let at = std::env::var("MIMI_TEST_PICK_AT").ok().and_then(|v| v.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))));
        Self { at: at.unwrap_or((400, 400)), walk: std::env::var_os("MIMI_TEST_PICK_MOVE").map(|_| 0) }
    }
}

impl Screen for Fake {
    fn cursor(&mut self) -> Option<(i32, i32)> {
        let step = self.walk.as_mut().map_or(0, |n| {
            *n = (*n + 1) % 240;
            *n
        });
        Some((self.at.0 + step, self.at.1))
    }
    fn cells(&mut self, _: (i32, i32)) -> Option<Vec<u32>> {
        Some(test_cells())
    }
    fn foreground(&mut self) -> usize {
        1
    }
    fn click(&mut self) -> Option<Click> {
        match TEST.swap(0, SeqCst) {
            1 => Some(Click::Left(self.at)),
            2 => Some(Click::Right),
            _ => None,
        }
    }
    fn press(&mut self) -> Option<(i32, i32)> {
        None
    }
    fn ending(&mut self) {}
    fn held(&mut self) -> bool {
        false
    }
    fn wait(&mut self, limit: Duration) {
        std::thread::sleep(limit);
    }
}

/// A made-up picture under the cursor: two soft ramps and a light edge; the middle pixel is #FF8A65.
pub fn test_cells() -> Vec<u32> {
    let n = CELLS as u32;
    (0..n * n)
        .map(|i| {
            let (x, y) = (i % n, i / n);
            match (x, y) {
                _ if i == n * n / 2 => 0x00FF_8A65,
                _ if x > y + 3 => 0x00F4_E9DC,
                _ => (0x40 + 16 * x) << 16 | (0x60 + 10 * y) << 8 | (0xA0 - 6 * x),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // picker.test.ts of mimi-1.2.
    #[test]
    fn history_keeps_the_newest_8_without_duplicates() {
        let mut l = Vec::new();
        for i in 0..12 {
            l = remember(&l, &format!("#00000{}", i % 10));
        }
        assert_eq!(l.len(), HISTORY);
        let two = ["#111111".to_owned(), "#222222".to_owned()];
        assert_eq!(remember(&two, "#222222"), ["#222222", "#111111"]);
    }

    #[test]
    fn a_stored_history_is_checked_when_read() {
        assert_eq!(parse(r##"["#AABBCC","<b>","#abc",5,"#aabbcc"]"##), ["#AABBCC"]);
        assert!(parse("nope").is_empty() && parse(r#"{"a":1}"#).is_empty() && parse("").is_empty());
    }

    #[test]
    fn each_card_says_its_words_in_three_languages() {
        assert_eq!(parts("picked:3:1:#FF8A65", 0), Some(("#FF8A65 copied".into(), 6, Some(0x00FF_8A65))));
        assert_eq!(parts("picked:3:0:#FF8A65", 2).map(|p| p.0), Some("#FF8A65 (kopyalanmadı)".into()));
        assert_eq!(parts("closed:4", 1), Some(("Выбор цвета закрыт".into(), 2, None)));
        for (i, word) in ERRORS.iter().enumerate() {
            assert_eq!(parts(&format!("failed:5:{i}"), 0).map(|p| p.0), Some(word[0].to_owned()));
        }
        assert_eq!(parts("picked:3:1:red", 0), None);
        assert_eq!(parts("failed:5:9", 0), None);
        assert_eq!(parts("other", 0), None);
    }
}
