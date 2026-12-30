use super::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

type Id = (Root, String);

#[derive(Default)]
struct Fake(RefCell<BTreeMap<Id, Vec<u8>>>);

fn id(root: Root, key: &str) -> Id {
    (root, if key == RUN { "run".into() } else { "approved".into() })
}

impl Registry for &Fake {
    fn string(&self, root: Root, key: &str, name: &str) -> Option<String> {
        assert_eq!(name, "Mimi");
        self.0.borrow().get(&id(root, key)).map(|b| String::from_utf8_lossy(b).into_owned())
    }
    fn bytes(&self, root: Root, key: &str, _: &str) -> Option<Vec<u8>> {
        self.0.borrow().get(&id(root, key)).cloned()
    }
    fn set_string(&self, root: Root, key: &str, _: &str, value: &str) -> Result<(), String> {
        self.0.borrow_mut().insert(id(root, key), value.as_bytes().to_vec());
        Ok(())
    }
    fn set_bytes_if_key(&self, root: Root, key: &str, _: &str, value: &[u8]) -> Result<(), String> {
        self.0.borrow_mut().insert(id(root, key), value.to_vec());
        Ok(())
    }
    fn delete(&self, root: Root, key: &str, _: &str) -> Result<(), String> {
        self.0.borrow_mut().remove(&id(root, key));
        Ok(())
    }
}

const EXE: &str = r"C:\Users\User\AppData\Local\Mimi\mimi.exe";
const COMMAND: &str = r#""C:\Users\User\AppData\Local\Mimi\mimi.exe" --autostart"#;

fn config(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("mimi-shell-autostart-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// installdir.rs writes it for an installed exe only, so a test writes it itself.
const INTENT: &str = "autostart-intent";

impl Fake {
    fn run(&self) -> Option<String> {
        self.0.borrow().get(&(Root::User, "run".to_string())).map(|b| String::from_utf8_lossy(b).into_owned())
    }
    fn set(&self, what: &str, value: &[u8]) {
        self.0.borrow_mut().insert((Root::User, what.to_string()), value.to_vec());
    }
}

/// Task Manager writes 3 and a time stamp when the user disables an entry.
const TASK_MANAGER_OFF: [u8; 12] = [3, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];

#[test]
fn enable_disable_and_the_task_manager_mark() {
    let reg = Fake::default();
    let a = Autostart::new(&reg, EXE.into(), true);
    assert!(!a.is_enabled());
    a.enable().unwrap();
    assert_eq!(reg.run().as_deref(), Some(COMMAND));
    assert!(a.is_enabled());
    reg.set("approved", &TASK_MANAGER_OFF);
    assert!(!a.is_enabled(), "disabled in Task Manager");
    a.enable().unwrap();
    assert!(a.is_enabled());
    a.disable().unwrap();
    assert_eq!(reg.run(), None);
}

#[test]
fn the_first_installed_start_turns_it_on_once() {
    let (reg, dir) = (Fake::default(), config("first"));
    let a = Autostart::new(&reg, EXE.into(), true);
    a.at_start(&dir, false);
    assert_eq!(reg.run(), None, "a portable or test copy writes nothing");
    a.at_start(&dir, true);
    assert_eq!(reg.run().as_deref(), Some(COMMAND));
    assert!(dir.join(MARK).exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_off_choice_of_an_existing_user_stays_off() {
    let (reg, dir) = (Fake::default(), config("off"));
    std::fs::write(dir.join(MARK), "").unwrap();
    std::fs::write(dir.join(INTENT), "off").unwrap();
    let a = Autostart::new(&reg, EXE.into(), true);
    a.at_start(&dir, true);
    assert_eq!(reg.run(), None);
    assert_eq!(installdir::intent_get(&dir), Some(false));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_repair_follows_a_moved_exe_but_keeps_the_task_manager_choice() {
    let (reg, dir) = (Fake::default(), config("repair"));
    std::fs::write(dir.join(MARK), "").unwrap();
    std::fs::write(dir.join(INTENT), "on").unwrap();
    reg.set("run", br#""C:\Program Files\Mimi\mimi.exe" --autostart"#);
    reg.set("approved", &TASK_MANAGER_OFF);
    let a = Autostart::new(&reg, EXE.into(), true);
    a.at_start(&dir, true);
    assert_eq!(reg.run().as_deref(), Some(COMMAND));
    assert!(!a.is_enabled(), "still disabled in Task Manager");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_dev_or_test_copy_never_touches_the_entry() {
    let (reg, dir) = (Fake::default(), config("dev"));
    let a = Autostart::new(&reg, EXE.into(), false);
    a.at_start(&dir, true);
    assert!(a.enable().is_err() && a.set(&dir, true).is_err());
    assert_eq!(reg.run(), None);
    reg.set("run", COMMAND.as_bytes()); // the installed Mimi's entry
    assert!(a.disable().is_err() && a.set(&dir, false).is_err());
    assert_eq!(reg.run().as_deref(), Some(COMMAND));
    let _ = std::fs::remove_dir_all(dir);
}
