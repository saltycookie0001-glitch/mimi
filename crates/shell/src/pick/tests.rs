use super::screen::{button, meant};
use super::*;
use std::collections::VecDeque;
use std::sync::{Mutex, mpsc};
use w62::Win32::Foundation::COLORREF;
use w62::Win32::Graphics::Gdi::{CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject, SetPixel, SetViewportOrgEx};
use w62::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP};

#[derive(Default)]
struct Held {
    taken: Option<Key>,
    held: Mutex<Vec<Key>>,
}
impl Keys for Held {
    fn register(&self, key: Key) -> bool {
        if self.taken == Some(key) {
            return false;
        }
        self.held.lock().unwrap().push(key);
        true
    }
    fn unregister(&self, key: Key) {
        self.held.lock().unwrap().retain(|k| *k != key);
    }
}

/// One step of a made-up desktop: what happens at this look.
#[derive(Clone, Copy)]
enum Act {
    Nothing,
    Click(Click),
    Enter,
    Esc,
    Front(usize),
    Gone,
    Panic,
    Press((i32, i32)),
    /// Something (the magnifier) lies over the screen from here on.
    Cover,
}

struct Fake {
    acts: VecDeque<Act>,
    now: Act,
    front: usize,
    at: (i32, i32),
    gone: Arc<AtomicBool>,
    /// The time passes for real: the settle time of the focus rule.
    slow: bool,
    covered: bool,
    /// A key is down while steps are left.
    key_held: bool,
    /// A click that nothing has taken yet.
    undrained: Arc<AtomicBool>,
}

impl Screen for Fake {
    fn cursor(&mut self) -> Option<(i32, i32)> {
        (!matches!(self.now, Act::Gone)).then_some(self.at)
    }
    fn cells(&mut self, at: (i32, i32)) -> Option<Vec<u32>> {
        let mut c = vec![0; CELLS * CELLS];
        if !self.covered {
            c[CELLS * CELLS / 2] = (at.0 as u32 & 0xFF) << 16 | (at.1 as u32 & 0xFF);
        }
        Some(c)
    }
    fn foreground(&mut self) -> usize {
        self.front
    }
    fn press(&mut self) -> Option<(i32, i32)> {
        match self.now {
            Act::Press(at) => Some(at),
            _ => None,
        }
    }
    fn click(&mut self) -> Option<Click> {
        self.undrained.store(false, SeqCst);
        match self.now {
            Act::Click(c) => Some(c),
            _ => None,
        }
    }
    fn ending(&mut self) {}
    fn held(&mut self) -> bool {
        self.key_held && !self.acts.is_empty()
    }
    fn wait(&mut self, _: Duration) {
        std::thread::sleep(if self.slow { SETTLE + Duration::from_millis(20) } else { Duration::from_millis(1) });
        self.now = self.acts.pop_front().unwrap_or(Act::Nothing);
        match self.now {
            Act::Enter => pressed(true),
            Act::Esc => pressed(false),
            Act::Front(w) => self.front = w,
            Act::Panic => panic!("a made-up fault in the pick thread"),
            Act::Cover => self.covered = true,
            Act::Click(_) => self.undrained.store(true, SeqCst),
            _ => {}
        }
    }
}
impl Drop for Fake {
    fn drop(&mut self) {
        self.gone.store(true, SeqCst);
    }
}

/// Runs one made-up pick: what came out, and whether the desktop (the hook) and the keys are free again.
fn pick(acts: &[Act], max: Duration, slow: bool) -> (Vec<Pick>, bool) {
    let keys = Arc::new(Held::default());
    let gone = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let fake = Fake { acts: acts.iter().copied().collect(), now: Act::Nothing, front: 7, at: (-1919, -3), gone: gone.clone(), slow, covered: false, key_held: false, undrained: Arc::default() };
    start_with(
        keys.clone(),
        move || Some(fake),
        max,
        move |p| {
            let _ = tx.send(p);
        },
    )
    .unwrap();
    let mut got = Vec::new();
    loop {
        got.push(rx.recv_timeout(Duration::from_secs(5)).expect("the pick ends"));
        if matches!(got.last(), Some(Pick::Done(_))) {
            break;
        }
    }
    let free = keys.held.lock().unwrap().is_empty() && gone.load(SeqCst) && !busy();
    (got, free)
}

/// One test: the picker state is global.
#[test]
fn every_way_to_end_gives_the_hook_and_the_keys_back() {
    // The pixels of a press are read at once, before anything can lie over them.
    let (got, _) = pick(&[Act::Press((2, 5)), Act::Cover, Act::Click(Click::Left((2, 5)))], MAX, false);
    assert_eq!(got.last(), Some(&Pick::Done(Some("#020005".into()))), "{got:?}");
    // A click while Enter is still held is taken, so the wait for the key does not spin.
    let undrained = Arc::new(AtomicBool::new(false));
    let fake = Fake {
        acts: [Act::Enter, Act::Click(Click::Right), Act::Nothing].into(),
        now: Act::Nothing,
        front: 7,
        at: (1, 1),
        gone: Arc::default(),
        slow: false,
        covered: false,
        key_held: true,
        undrained: undrained.clone(),
    };
    let (tx, rx) = mpsc::channel();
    start_with(
        Arc::new(Held::default()),
        move || Some(fake),
        MAX,
        move |p| {
            let _ = tx.send(p);
        },
    )
    .unwrap();
    while !matches!(rx.recv_timeout(Duration::from_secs(5)).expect("the pick ends"), Pick::Done(_)) {}
    assert!(!undrained.load(SeqCst));
    let done = |acts: &[Act]| {
        let (got, free) = pick(acts, MAX, false);
        assert!(free);
        got.last().cloned().unwrap()
    };
    // x = -1919 and y = -3 left of and above the primary monitor: the low bytes are 0x81 and 0xFD.
    assert_eq!(done(&[Act::Nothing, Act::Enter]), Pick::Done(Some("#8100FD".into())));
    assert_eq!(done(&[Act::Click(Click::Left((2, 5)))]), Pick::Done(Some("#020005".into())), "where the button went down");
    assert_eq!(done(&[Act::Click(Click::Right)]), Pick::Done(None));
    assert_eq!(done(&[Act::Nothing, Act::Esc]), Pick::Done(None));
    assert_eq!(done(&[Act::Nothing, Act::Gone]), Pick::Done(None), "the secure desktop");
    assert_eq!(pick(&[], Duration::ZERO, false), (vec![Pick::Done(None)], true), "the time limit");
    // Focus loss after the settle time; a change within it is the closing panel.
    let (got, free) = pick(&[Act::Nothing, Act::Front(9)], Duration::from_secs(5), true);
    assert!(free && got.last() == Some(&Pick::Done(None)) && got.len() == 2, "{got:?}");
    let (got, _) = pick(&[Act::Front(9), Act::Nothing, Act::Front(0), Act::Enter], Duration::from_secs(5), false);
    assert!(matches!(got.last(), Some(Pick::Done(Some(_)))), "{got:?}");
    // A still cursor over a still screen says it once.
    let (got, _) = pick(&[Act::Nothing; 80], Duration::from_millis(200), false);
    assert_eq!(got.len(), 2, "{got:?}");
    // A panic in the loop: the hook (the desktop) and the keys are free, and the host still hears "done".
    let (got, free) = pick(&[Act::Nothing, Act::Panic], MAX, false);
    assert!(free);
    assert_eq!(got.last(), Some(&Pick::Done(None)));

    // What does not start gives back what it took.
    let taken = Arc::new(Held { taken: Some(Key::PickEsc), ..Default::default() });
    let no_screen = || None::<Fake>;
    assert_eq!(start(taken.clone(), no_screen, |_| panic!("no event")), Err(Refused::KeyTaken));
    assert!(taken.held.lock().unwrap().is_empty() && !busy());
    let keys = Arc::new(Held::default());
    assert_eq!(start(keys.clone(), no_screen, |_| panic!("no event")), Err(Refused::Failed));
    assert!(keys.held.lock().unwrap().is_empty() && !busy());
    assert!(stop_and_wait(Duration::from_secs(1)));
}

#[test]
fn only_a_press_that_was_taken_has_its_release_taken() {
    assert!(!button(WM_LBUTTONUP, (0, 0)), "it was down before the pick");
    assert!(!button(WM_MOUSEMOVE, (0, 0)));
    assert!(button(WM_LBUTTONDOWN, (-5, 6)) && button(WM_RBUTTONDOWN, (0, 0)));
    assert!(button(WM_RBUTTONUP, (0, 0)) && button(WM_LBUTTONUP, (0, 0)));
    assert!(!button(WM_RBUTTONUP, (0, 0)));
    assert_eq!((meant(WM_RBUTTONDOWN, true), meant(WM_LBUTTONUP, true), meant(WM_LBUTTONDOWN, false)), (WM_LBUTTONDOWN, WM_RBUTTONUP, WM_LBUTTONDOWN));
}

#[test]
fn the_reader_takes_the_square_around_a_point_of_any_picture() {
    // SAFETY: a memory picture of our own; the screen DC only gives its format and is released.
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, 40, 40);
        ReleaseDC(None, screen);
        let old = SelectObject(dc, bitmap.into());
        // The point (-20, -20) of the picture is its top left corner: a monitor left of and above the primary one.
        let _ = SetViewportOrgEx(dc, 20, 20, None);
        // COLORREF is 0x00BBGGRR.
        SetPixel(dc, -10, -7, COLORREF(0x0065_8AFF));
        SetPixel(dc, -15, -12, COLORREF(0x0000_00FF));
        let cells = read_cells(dc, (-10, -7)).unwrap();
        assert_eq!(cells.len(), CELLS * CELLS);
        assert_eq!(Look { at: (0, 0), cells: cells.clone() }.hex(), "#FF8A65");
        assert_eq!(cells[0], 0x00FF_0000, "five left and five up");
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
    }
}

#[test]
fn a_look_without_pixels_has_no_colour() {
    assert_eq!(Look { at: (0, 0), cells: Vec::new() }.hex(), "");
}
