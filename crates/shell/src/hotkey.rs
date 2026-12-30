//! Global hotkeys (RegisterHotKey). One thread owns them, because Windows ties a hotkey to the thread that made it.
//! Ctrl+Alt+M tuck, Ctrl+Alt+N quick note, Ctrl+Alt+C colour picker, Ctrl+Alt+T Today.
//! Enter and Esc are taken only while the colour picker runs (pick.rs).

use std::sync::mpsc;
use w62::Win32::Foundation::{LPARAM, WPARAM};
use w62::Win32::System::Threading::GetCurrentThreadId;
use w62::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_ESCAPE, VK_RETURN};
use w62::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_APP, WM_HOTKEY, WM_QUIT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Tuck,
    Note,
    Color,
    Today,
    PickEnter,
    PickEsc,
}

/// The four keys that are held all the time.
pub const MAIN: [Key; 4] = [Key::Tuck, Key::Note, Key::Color, Key::Today];
const ALL: [Key; 6] = [Key::Tuck, Key::Note, Key::Color, Key::Today, Key::PickEnter, Key::PickEsc];

impl Key {
    fn id(self) -> i32 {
        ALL.iter().position(|k| *k == self).unwrap_or(0) as i32 + 1
    }
    fn from_id(id: usize) -> Option<Key> {
        id.checked_sub(1).and_then(|i| ALL.get(i)).copied()
    }
    /// Modifiers and virtual key.
    fn combo(self) -> (HOT_KEY_MODIFIERS, u32) {
        let ctrl_alt = MOD_CONTROL | MOD_ALT;
        let (mods, vk) = match self {
            Key::Tuck => (ctrl_alt, u32::from(b'M')),
            Key::Note => (ctrl_alt, u32::from(b'N')),
            Key::Color => (ctrl_alt, u32::from(b'C')),
            Key::Today => (ctrl_alt, u32::from(b'T')),
            Key::PickEnter => (HOT_KEY_MODIFIERS(0), u32::from(VK_RETURN.0)),
            Key::PickEsc => (HOT_KEY_MODIFIERS(0), u32::from(VK_ESCAPE.0)),
        };
        (mods | MOD_NOREPEAT, vk)
    }
}

/// May this key act now? A full-screen app hides Mimi: leave the owner's game or video alone (a ringing alarm still shows).
/// Tuck always acts, and so do Enter and Esc of a running pick.
pub fn gate(key: Key, fullscreen: bool, ringing: bool) -> bool {
    !matches!(key, Key::Note | Key::Today | Key::Color) || !fullscreen || ringing
}

/// What pick.rs needs.
pub trait Keys: Send + Sync {
    /// False when another program owns the key.
    fn register(&self, key: Key) -> bool;
    fn unregister(&self, key: Key);
}

/// The two Win32 calls, so that tests never take a real key.
pub trait Api: Send + 'static {
    fn register(&self, id: i32, mods: HOT_KEY_MODIFIERS, vk: u32) -> bool;
    fn unregister(&self, id: i32);
}

struct Win;
impl Api for Win {
    fn register(&self, id: i32, mods: HOT_KEY_MODIFIERS, vk: u32) -> bool {
        // SAFETY: no window: the message comes to this thread's queue.
        unsafe { RegisterHotKey(None, id, mods, vk) }.is_ok()
    }
    fn unregister(&self, id: i32) {
        // SAFETY: plain call; a failure means the key was not held.
        let _ = unsafe { UnregisterHotKey(None, id) };
    }
}

/// Keys that are never taken from Windows: for a test run, so that nothing is registered on the owner's desktop.
/// `log` gets "+id" and "-id" for each call; a key in `taken` is refused, as if another program had it.
#[derive(Default)]
pub struct Fake {
    pub taken: Vec<Key>,
    pub log: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl Fake {
    fn note(&self, line: String) {
        self.log.lock().unwrap_or_else(|e| e.into_inner()).push(line);
    }
}

impl Api for Fake {
    fn register(&self, id: i32, _: HOT_KEY_MODIFIERS, _: u32) -> bool {
        let ok = !self.taken.iter().any(|k| k.id() == id);
        self.note(format!("+{:?} {}", Key::from_id(id as usize), if ok { "ok" } else { "refused" }));
        ok
    }
    fn unregister(&self, id: i32) {
        self.note(format!("-{:?}", Key::from_id(id as usize)));
    }
}

struct Request {
    key: Key,
    on: bool,
    reply: mpsc::Sender<bool>,
}

/// The hotkey thread. Dropping it releases every key.
pub struct Hotkeys {
    thread_id: u32,
    tx: mpsc::Sender<Request>,
    thread: Option<std::thread::JoinHandle<()>>,
}

const WM_REQUEST: u32 = WM_APP + 1;

impl Hotkeys {
    /// `on` runs on the hotkey thread for each press. It must only queue: a call back into this handle from it would block.
    pub fn start(on: impl Fn(Key) + Send + 'static) -> Option<Hotkeys> {
        Self::start_with(Win, on)
    }

    pub fn start_with(api: impl Api, on: impl Fn(Key) + Send + 'static) -> Option<Hotkeys> {
        let (tx, rx) = mpsc::channel::<Request>();
        let (ready, started) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("mimi-hotkeys".into())
            .spawn(move || {
                let mut msg = MSG::default();
                // SAFETY: `msg` is a valid out-structure. The first Peek makes this thread's queue, so posts can reach it.
                unsafe {
                    let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                    let _ = ready.send(GetCurrentThreadId());
                }
                let mut held = Vec::new();
                // SAFETY: the usual message loop; it ends with WM_QUIT (0) or an error (-1).
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.0 > 0 {
                    if msg.message == WM_HOTKEY {
                        if let Some(key) = Key::from_id(msg.wParam.0) {
                            on(key);
                        }
                    } else if msg.message == WM_REQUEST {
                        for r in rx.try_iter() {
                            let id = r.key.id();
                            let ok = if r.on {
                                let (mods, vk) = r.key.combo();
                                held.contains(&id)
                                    || api.register(id, mods, vk) && {
                                        held.push(id);
                                        true
                                    }
                            } else {
                                api.unregister(id);
                                held.retain(|h| *h != id);
                                true
                            };
                            let _ = r.reply.send(ok);
                        }
                    }
                }
                for id in held {
                    api.unregister(id);
                }
            })
            .ok()?;
        Some(Hotkeys { thread_id: started.recv().ok()?, tx, thread: Some(thread) })
    }

    fn request(&self, key: Key, on: bool) -> bool {
        let (reply, answer) = mpsc::channel();
        if self.tx.send(Request { key, on, reply }).is_err() {
            return false;
        }
        // SAFETY: a plain post to our own thread.
        if unsafe { PostThreadMessageW(self.thread_id, WM_REQUEST, WPARAM(0), LPARAM(0)) }.is_err() {
            return false;
        }
        answer.recv_timeout(std::time::Duration::from_secs(5)).unwrap_or(false)
    }

    /// Takes the four main keys. Returns those another program owns: Mimi runs without them.
    pub fn register_main(&self) -> Vec<Key> {
        MAIN.into_iter().filter(|k| !self.register(*k)).collect()
    }
}

impl Keys for Hotkeys {
    fn register(&self, key: Key) -> bool {
        self.request(key, true)
    }
    fn unregister(&self, key: Key) {
        self.request(key, false);
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        // SAFETY: a plain post to our own thread.
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[derive(Clone, Default)]
    struct Fake {
        taken: Vec<i32>,
        log: Arc<Mutex<Vec<String>>>,
    }
    impl Api for Fake {
        fn register(&self, id: i32, mods: HOT_KEY_MODIFIERS, vk: u32) -> bool {
            self.log.lock().unwrap().push(format!("+{id}:{}:{vk}", mods.0));
            !self.taken.contains(&id)
        }
        fn unregister(&self, id: i32) {
            self.log.lock().unwrap().push(format!("-{id}"));
        }
    }

    #[test]
    fn one_taken_key_does_not_stop_the_others_and_drop_releases_the_held_ones() {
        let fake = Fake { taken: vec![Key::Note.id()], ..Default::default() };
        let log = fake.log.clone();
        let (tx, rx) = mpsc::channel();
        let keys = Hotkeys::start_with(fake, move |k| {
            let _ = tx.send(k);
        })
        .unwrap();
        assert_eq!(keys.register_main(), [Key::Note]);
        // Ctrl (2) + Alt (1) + no repeat (0x4000)
        assert_eq!(log.lock().unwrap()[0], format!("+1:{}:{}", 0x4003, b'M'));
        // the message RegisterHotKey would post, sent to our own thread (no input is faked)
        // SAFETY: a plain post to the thread under test.
        unsafe { PostThreadMessageW(keys.thread_id, WM_HOTKEY, WPARAM(Key::Today.id() as usize), LPARAM(0)).unwrap() };
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), Key::Today);
        assert!(keys.register(Key::PickEnter));
        keys.unregister(Key::PickEnter);
        drop(keys);
        let log = log.lock().unwrap();
        assert!(log.contains(&"+5:16384:13".to_string()), "{log:?}");
        assert_eq!(log[log.len() - 3..], ["-1", "-3", "-4"], "{log:?}");
    }

    #[test]
    fn full_screen_blocks_the_keys_that_take_the_keyboard() {
        for k in [Key::Note, Key::Today, Key::Color] {
            assert!(!gate(k, true, false));
            assert!(gate(k, true, true), "a ringing alarm is up anyway");
            assert!(gate(k, false, false));
        }
        for k in [Key::Tuck, Key::PickEnter, Key::PickEsc] {
            assert!(gate(k, true, false));
        }
    }
}
