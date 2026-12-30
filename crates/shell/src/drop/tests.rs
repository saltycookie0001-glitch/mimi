//! The drop target gets the shell's data object of a real temp file, called directly: no mouse, no clipboard.

use super::*;
use std::sync::mpsc;
use w62::Win32::System::Ole::{DROPEFFECT_LINK, DROPEFFECT_MOVE};
use w62::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_CHILD, WS_POPUP};
use w62::core::w;

#[test]
fn a_drop_copies_never_moves_and_is_remembered() {
    // SAFETY: COM for this test thread.
    unsafe { OleInitialize(None).unwrap() };
    let dir = std::env::temp_dir().join(format!("mimi-shell-drop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("a file ü.txt");
    std::fs::write(&file, "x").unwrap();
    let path = file.to_string_lossy().into_owned();
    let data = crate::dragout::data_object(&file).unwrap();

    let (tx, rx) = mpsc::channel();
    let target: IDropTarget = Target {
        on: Arc::new(move |d| {
            let _ = tx.send(d);
        }),
        files: Cell::new(false),
        last_over: Cell::new(None),
    }
    .into();
    let pt = POINTL::default();
    // SAFETY: valid data object and out-pointers.
    unsafe {
        let mut effect = DROPEFFECT_COPY | DROPEFFECT_MOVE;
        target.DragEnter(&data, MODIFIERKEYS_FLAGS(0), pt, &mut effect).unwrap();
        assert_eq!(effect, DROPEFFECT_COPY);
        assert!(!was_dropped(&path), "only a drop counts");
        let mut effect = DROPEFFECT_MOVE;
        target.DragOver(MODIFIERKEYS_FLAGS(0), pt, &mut effect).unwrap();
        assert_eq!(effect, DROPEFFECT_NONE, "a source that only moves is refused");
        let mut effect = DROPEFFECT_COPY | DROPEFFECT_LINK;
        target.Drop(&data, MODIFIERKEYS_FLAGS(0), pt, &mut effect).unwrap();
        assert_eq!(effect, DROPEFFECT_COPY);
        target.DragLeave().unwrap();
    }
    let got: Vec<Drag> = rx.try_iter().collect();
    assert_eq!(got, [Drag::Enter(vec![path.clone()]), Drag::Over, Drag::Drop(vec![path.clone()])]);
    assert!(was_dropped(&path) && !was_dropped("C:\\Windows\\win.ini"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn attach_takes_the_window_and_its_children() {
    // SAFETY: two hidden test windows of the system class "STATIC", never shown.
    unsafe {
        OleInitialize(None).unwrap();
        let top = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
        let child = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_CHILD, 0, 0, 5, 5, Some(top), None, None, None).unwrap();
        assert_eq!(attach(top.0 as isize, Arc::new(|_| {})), 2);
        assert_eq!(attach(top.0 as isize, Arc::new(|_| {})), 2, "again is safe");
        let _ = RevokeDragDrop(child);
        let _ = RevokeDragDrop(top);
        let _ = DestroyWindow(top);
    }
}
