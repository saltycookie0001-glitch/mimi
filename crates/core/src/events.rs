//! The one seam to the window: the app's `emit` becomes a callback. It replaces AppHandle wherever a module only emits.
//! One thread calls the callback, in send order, with no core lock held: the callback may call the core.

use serde::Serialize;
use serde_json::Value;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock};
use std::thread::ThreadId;
use std::time::Duration;

pub type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

enum Msg {
    Event(Emit, String, Value),
    Flush(Sender<()>),
}

static QUEUE: LazyLock<(Sender<Msg>, ThreadId)> = LazyLock::new(|| {
    let (tx, rx) = channel();
    let dispatcher = std::thread::spawn(move || dispatch(rx));
    (tx, dispatcher.thread().id())
});

fn dispatch(queue: Receiver<Msg>) {
    for msg in queue {
        match msg {
            // A panic in the host's code must not stop the events that follow.
            Msg::Event(emit, name, v) => {
                if catch_unwind(AssertUnwindSafe(|| emit(&name, v))).is_err() {
                    eprintln!("mimi: the callback panicked on the event \"{name}\"");
                }
            }
            Msg::Flush(done) => {
                let _ = done.send(());
            }
        }
    }
}

/// Serializes as the app's emit did (at once, so the payload is the state of this moment) and queues the event.
/// Through the text, not `to_value`: that keeps the field order and the text of f32 numbers.
pub fn send<T: Serialize + ?Sized>(emit: &Emit, name: &str, payload: &T) {
    if let Some(v) = serde_json::to_string(payload).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        let _ = QUEUE.0.send(Msg::Event(emit.clone(), name.to_string(), v));
    }
}

/// Waits until the callback has had every event sent before this call. Call it last at exit, or queued events are lost.
/// false: the time ran out, or the call came from inside the callback (it cannot wait for itself).
pub fn flush(timeout: Duration) -> bool {
    if std::thread::current().id() == QUEUE.1 {
        return false;
    }
    let (tx, done) = channel();
    QUEUE.0.send(Msg::Flush(tx)).is_ok() && done.recv_timeout(timeout).is_ok()
}

/// Test recorder: every event as "name json".
#[cfg(test)]
pub fn recorder() -> (Emit, impl Fn() -> Vec<String>) {
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let w = log.clone();
    let emit: Emit = Arc::new(move |name, v| w.lock().unwrap().push(format!("{name} {v}")));
    (emit, move || {
        assert!(flush(Duration::from_secs(10)), "the events arrived");
        log.lock().unwrap().clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_keep_their_order_and_flush_waits_for_them() {
        let (emit, seen) = recorder();
        let slow = emit.clone();
        let wrapped: Emit = Arc::new(move |name, v| {
            std::thread::sleep(Duration::from_millis(50));
            slow(name, v);
        });
        send(&wrapped, "a", &1);
        send(&emit, "b", &2);
        assert_eq!(seen(), ["a 1", "b 2"]);
    }

    #[test]
    fn flush_inside_the_callback_does_not_wait_for_itself() {
        let (tx, got) = channel();
        let emit: Emit = Arc::new(move |_, _| tx.send(flush(Duration::from_secs(60))).unwrap());
        send(&emit, "x", &());
        assert_eq!(got.recv_timeout(Duration::from_secs(5)), Ok(false));
    }
}
