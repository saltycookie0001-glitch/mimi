//! "Also add to Google Calendar": the page asks after every Save (and the delete paths call `forget_event`).
//! The HTTP and the event body are in gcal/sync.rs. A failed try never undoes the local alarm: `gcal` (the wish)
//! stays set, `gcal_id` stays empty, and the next Save tries again.

use super::{changed, store, Alarm, APP};
use crate::gcal::sync::{self, AlarmEvent};
#[cfg(any(debug_assertions, feature = "testhooks"))]
use serde_json::Value; // only the test hook alarm_gprobe needs it
use std::sync::LazyLock;
use tauri::AppHandle;

/// One sync at a time, so two quick Saves cannot make two events.
static ONE: LazyLock<tauri::async_runtime::Mutex<()>> = LazyLock::new(Default::default);

fn snapshot(id: &str) -> Result<Alarm, String> {
    store().alarms.iter().find(|a| a.id == id).cloned().ok_or_else(|| "That alarm is gone.".to_string())
}

/// Stores the wish and the event id; false when the alarm is gone.
fn set_link(id: &str, wish: bool, gid: Option<String>) -> bool {
    let mut s = store();
    let Some(a) = s.alarms.iter_mut().find(|a| a.id == id) else { return false };
    if (a.gcal, &a.gcal_id) != (wish, &gid) {
        a.gcal = wish;
        a.gcal_id = gid;
        changed(&mut s);
    }
    true
}

/// Puts the alarm in Google Calendar (`on`), updates its event, or removes the event (off). `tz` is the page's IANA zone.
#[tauri::command]
pub async fn alarm_gsync(app: AppHandle, id: String, on: bool, tz: Option<String>) -> Result<(), String> {
    let _one = ONE.lock().await;
    let a = snapshot(&id)?;
    if a.source == "calendar" {
        return Err("This alarm cannot be changed.".into());
    }
    set_link(&id, on, a.gcal_id.clone());
    if !on {
        // An earlier create may have worked while its answer got lost: the event is then there without a stored id.
        let gid = a.gcal_id.clone().or_else(|| a.gcal.then(|| sync::event_id(&id, 0)));
        if let Some(g) = gid {
            sync::delete(&app, &id, &g).await?;
            set_link(&id, false, None);
        }
        return Ok(());
    }
    put(&app, &a, tz.unwrap_or_default()).await
}

/// Creates or updates the event of `a` and stores its id.
async fn put(app: &AppHandle, a: &Alarm, tz: String) -> Result<(), String> {
    let ev = AlarmEvent { alarm_id: a.id.clone(), title: a.label.clone(), start_ms: a.planned.unwrap_or(a.at), days: a.days.clone(), tz };
    let gid = sync::upsert(app, &ev, a.gcal_id.as_deref()).await?;
    if !set_link(&a.id, true, Some(gid.clone())) {
        let _ = sync::delete(app, &a.id, &gid).await; // the alarm was deleted while the call ran
    }
    crate::calendar::refresh(); // the calendar reader looks again now: it must skip this event (a stale copy would go)
    Ok(())
}

/// The list switch of a linked alarm changed: off removes the Google event (the choice stays), on makes it again.
/// Runs in the background and never blocks the page. ponytail: a failure is silent; the next Save of the alarm retries.
pub fn follow_switch(id: String, tz: Option<String>) {
    let Some(app) = APP.get().cloned() else { return };
    tauri::async_runtime::spawn(async move {
        let _one = ONE.lock().await;
        let Ok(a) = snapshot(&id) else { return };
        if a.source == "calendar" || !a.gcal {
            return;
        }
        if a.off {
            if let Some(g) = &a.gcal_id
                && sync::delete(&app, &id, g).await.is_ok()
            {
                set_link(&id, true, None);
            }
        } else {
            let _ = put(&app, &a, tz.unwrap_or_default()).await;
        }
    });
}

/// The alarm is gone: remove its event in the background. ponytail: a failure (offline, expired login) leaves the event
/// in Google Calendar; it is marked mimiAlarm, so Mimi never shows it as a second alarm. Upgrade: a retry list in alarms.json.
pub fn forget_event(alarm_id: String, gid: String) {
    if let Some(app) = APP.get().cloned() {
        tauri::async_runtime::spawn(async move {
            let _one = ONE.lock().await;
            let _ = sync::delete(&app, &alarm_id, &gid).await;
        });
    }
}

/// Test hook (compiled only in debug builds and with --features testhooks, like testemits): the events that carry this alarm id (title, start, rule).
#[cfg(any(debug_assertions, feature = "testhooks"))]
#[tauri::command]
pub async fn alarm_gprobe(app: AppHandle, id: String) -> Result<Vec<Value>, String> {
    sync::find(&app, &id).await
}
