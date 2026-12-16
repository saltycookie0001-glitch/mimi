//! Quick notes on the shelf (kind "note"): one line of text, no file. They never expire.

use super::{Item, commit, items, new_id};
use chrono::Local;
use tauri::AppHandle;

const MAX_NOTES: usize = 100;
const MAX_CHARS: usize = 300;

/// Control characters (tabs, line breaks, escapes) become spaces; the ends are trimmed.
fn clean(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

/// Adds a note at the top of the list.
fn add(list: &mut Vec<Item>, text: &str, id: String, now: i64) -> Result<Item, String> {
    let t = clean(text);
    if t.is_empty() {
        return Err("Type something first.".into());
    }
    if t.chars().count() > MAX_CHARS {
        return Err("That note is too long (300 characters at most).".into());
    }
    if list.iter().filter(|i| i.kind == "note").count() >= MAX_NOTES {
        return Err("Too many notes. Delete one first.".into());
    }
    let item = Item { id, kind: "note".into(), name: t.chars().take(40).collect(), file: String::new(), w: 0, h: 0, bytes: 0, at: now, text: t, pinned: false };
    list.insert(0, item.clone());
    Ok(item)
}

#[tauri::command(async)]
pub fn shelf_add_note(app: AppHandle, text: String) -> Result<Item, String> {
    let mut list = items(&app);
    let item = add(&mut list, &text, new_id(), Local::now().timestamp_millis())?;
    commit(&app, &mut list);
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shelf::trim;

    #[test]
    fn notes_are_clean_limited_and_kept() {
        let mut list = Vec::new();
        let a = add(&mut list, "  buy milk\t\r\nand eggs\u{7} ", "a-1".into(), 5).unwrap();
        assert_eq!(a.text, "buy milk   and eggs", "controls become spaces, ends trimmed");
        assert_eq!(list[0].kind, "note");
        assert!(add(&mut list, "  \n ", "a-2".into(), 6).is_err(), "empty");
        assert!(add(&mut list, &"x".repeat(301), "a-3".into(), 6).is_err(), "too long");
        assert!(add(&mut list, &"é".repeat(300), "a-4".into(), 7).is_ok(), "300 characters, not bytes");
        assert_eq!(list[0].name.chars().count(), 40);
        for n in list.len()..MAX_NOTES {
            add(&mut list, "n", format!("n-{n}"), 8).unwrap();
        }
        assert_eq!(add(&mut list, "one more", "z".into(), 9).unwrap_err(), "Too many notes. Delete one first.");
        // Very old notes survive the age and size cleanup.
        let before = list.len();
        assert!(trim(&mut list, 5 + 365 * 24 * 3600 * 1000).is_empty());
        assert_eq!(list.len(), before);
    }
}
