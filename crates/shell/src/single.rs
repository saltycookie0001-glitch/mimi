//! One Mimi per user session. A second start wakes the first and then must quit.
//! New in the native app: the Tauri app had no such guard, so this cannot see a running Tauri Mimi.

use w62::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
use w62::Win32::System::Threading::{CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForMultipleObjects};
use w62::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use w62::core::PCWSTR;

/// The name for the real app.
pub const NAME: &str = "com.mimi.island.native";

pub enum Claim {
    /// This is the only Mimi. Keep the guard until the app quits.
    Primary(Instance),
    /// Another Mimi runs and was told to wake. Quit now.
    Secondary,
}

pub struct Instance {
    lock: usize,
    stop: usize,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn handle(h: usize) -> HANDLE {
    HANDLE(h as *mut _)
}

/// Claims `name`. `on_wake` runs on a thread of this crate each time a second start happens.
pub fn claim(name: &str, on_wake: impl Fn() + Send + 'static) -> Result<Claim, String> {
    let (lock_name, wake_name) = (crate::wide(format!("Local\\{name}.lock")), crate::wide(format!("Local\\{name}.wake")));
    let err = |e: w62::core::Error| format!("single instance: {e}");
    // The event comes first: a second start that sees the lock can then always signal it.
    // SAFETY: the names are NUL-ended and live through the calls; every handle is closed once.
    unsafe {
        let wake = match CreateEventW(None, false, false, PCWSTR(wake_name.as_ptr())) {
            Ok(w) => w,
            // A Mimi that runs as administrator owns the name: it runs, and this one cannot wake it.
            Err(e) if e.code() == E_ACCESSDENIED => return Ok(Claim::Secondary),
            Err(e) => return Err(err(e)),
        };
        let lock = CreateMutexW(None, false, PCWSTR(lock_name.as_ptr()));
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        let lock = match lock {
            Ok(l) => l,
            Err(e) => {
                let _ = CloseHandle(wake);
                return Err(err(e));
            }
        };
        if taken {
            let _ = AllowSetForegroundWindow(ASFW_ANY); // the first Mimi may then come to the front
            let _ = SetEvent(wake);
            let _ = CloseHandle(lock);
            let _ = CloseHandle(wake);
            return Ok(Claim::Secondary);
        }
        let stop = CreateEventW(None, true, false, None).map_err(err)?;
        let (w, s) = (wake.0 as usize, stop.0 as usize);
        let thread = std::thread::Builder::new()
            .name("mimi-single".into())
            .spawn(move || {
                // Index 0 = a second start; anything else (stop, or a failed wait) ends the thread.
                while WaitForMultipleObjects(&[handle(w), handle(s)], false, INFINITE) == WAIT_OBJECT_0 {
                    on_wake();
                }
                let _ = CloseHandle(handle(w));
            })
            .map_err(|e| format!("single instance: {e}"))?;
        Ok(Claim::Primary(Instance { lock: lock.0 as usize, stop: stop.0 as usize, thread: Some(thread) }))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: handles made in `claim`; the thread ends on `stop` before it is closed.
        unsafe {
            let _ = SetEvent(handle(self.stop));
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
            let _ = CloseHandle(handle(self.stop));
            let _ = CloseHandle(handle(self.lock));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn a_second_claim_wakes_the_first_and_a_drop_frees_the_name() {
        let name = format!("mimi-shell-test-{}", std::process::id());
        let (tx, rx) = mpsc::channel();
        let first = claim(&name, move || {
            let _ = tx.send(());
        })
        .unwrap();
        assert!(matches!(first, Claim::Primary(_)));
        for _ in 0..2 {
            assert!(matches!(claim(&name, || {}).unwrap(), Claim::Secondary));
            rx.recv_timeout(Duration::from_secs(5)).expect("the first Mimi is woken");
        }
        drop(first);
        assert!(matches!(claim(&name, || {}).unwrap(), Claim::Primary(_)), "after the first quit, the next start is the primary");
    }
}
