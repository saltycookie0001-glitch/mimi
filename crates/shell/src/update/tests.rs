//! Loopback server, a throwaway key and a recording launcher: nothing leaves this PC and nothing is installed.

mod fixed;
mod rig;

use super::*;
use rig::*;
use std::sync::Arc;
use std::time::Duration;

#[test]
fn a_signed_higher_version_downloads_and_starts_with_the_tauri_arguments() {
    let rig = Rig::new();
    assert_eq!(rig.updater.check().unwrap().as_deref(), Some("1.3.0"));
    assert_eq!(rig.launches(), 0, "a check never installs");
    assert_eq!(rig.updater.download_page(), "https://github.com/saltycookie0001-glitch/mimi/releases/tag/v1.3.0");
    let (r, progress) = rig.install();
    r.unwrap();
    assert_eq!(progress.last(), Some(&Progress::Installing));
    assert!(progress.contains(&Progress::Percent(100)), "{progress:?}");
    let launched = rig.launched.lock().unwrap();
    let (path, params, bytes) = &launched[0];
    assert!(rig.updater.installing());
    assert_eq!(rig.updater.install(|_| {}), Err(Error::Busy), "no second installer while the host quits");
    assert_eq!((launched.len(), params.as_str(), bytes.as_slice()), (1, "/P /UPDATE /R /ARGS --autostart", INSTALLER));
    assert!(path.ends_with("Mimi-1.3.0-installer.exe"));
    assert_eq!(rig.updater.status().phase, Phase::Installing);
    cleanup(path);
}

#[test]
fn an_equal_or_lower_version_is_refused() {
    let rig = Rig::new();
    for v in ["1.2.0", "1.1.9", "0.3.2", "v1.2.0"] {
        rig.publish(v, &rig.key.sign(INSTALLER, SIGNED));
        assert_eq!(rig.updater.check().unwrap(), None, "{v}");
        assert_eq!(rig.install().0, Err(Error::UpToDate), "{v}");
        assert_eq!(rig.updater.status(), Status::default());
    }
    rig.publish("1.3", "x");
    assert!(matches!(rig.updater.check(), Err(Error::Other(_))), "not x.y.z");
    assert_eq!(rig.launches(), 0);
}

#[test]
fn an_address_outside_the_allowed_hosts_is_refused() {
    let rig = Rig::new();
    let signature = rig.key.sign(INSTALLER, SIGNED);
    let elsewhere = rig.server.base.replace("127.0.0.1", "localhost");
    for url in [format!("{elsewhere}/releases/download/v1.3.0/setup.exe"), format!("{}/releases/download/../../evil.exe", rig.server.base), "https://evil.example/setup.exe".into()] {
        rig.server.set("/latest.json", Reply::Ok(rig.manifest("1.3.0", &url, &signature)));
        assert!(matches!(rig.updater.check(), Err(Error::Host(_))), "{url}");
    }
    // the installer and latest.json redirect away
    rig.publish("1.3.0", &signature);
    rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Redirect(format!("{elsewhere}/x")));
    assert!(matches!(rig.install().0, Err(Error::Host(_))));
    rig.server.set("/latest.json", Reply::Redirect(format!("{elsewhere}/latest.json")));
    assert!(matches!(rig.updater.check(), Err(Error::Host(_))));
    assert_eq!(rig.launches(), 0);
}

#[test]
fn a_redirect_inside_the_allowed_hosts_is_followed() {
    let rig = Rig::new();
    rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Redirect(format!("{}/blob", rig.server.base)));
    rig.server.set("/blob", Reply::Ok(INSTALLER.to_vec()));
    rig.install().0.unwrap();
    cleanup(&rig.launched.lock().unwrap()[0].0);
}

#[test]
fn a_bad_signature_never_runs() {
    let rig = Rig::new();
    let other = Key::new();
    let cases = [
        ("another key", other.sign(INSTALLER, SIGNED)),
        ("other bytes", rig.key.sign(b"MZ an older installer", SIGNED)),
        ("signed for an older version", rig.key.sign(INSTALLER, "timestamp:1\tversion:1.1.0")),
        ("no version", rig.key.sign(INSTALLER, "timestamp:1\tfile:x")),
        ("garbage", b64(b"nonsense")),
    ];
    for (name, signature) in cases {
        rig.publish("1.3.0", &signature);
        rig.updater.check().unwrap();
        let e = rig.install().0.unwrap_err();
        assert_eq!(e.kind(), "signature", "{name}: {e}");
        assert_eq!((rig.updater.status().phase, rig.updater.status().kind), (Phase::Failed, "signature"));
    }
    assert_eq!(rig.launches(), 0);
    // "Try again" checks latest.json again, so a fixed release works without a restart
    rig.publish("1.3.0", &rig.key.sign(INSTALLER, SIGNED));
    rig.install().0.unwrap();
    cleanup(&rig.launched.lock().unwrap()[0].0);
}

#[test]
fn a_signed_file_that_is_not_an_installer_is_refused() {
    let rig = Rig::new();
    rig.publish("1.3.0", &rig.key.sign(b"PK zip", SIGNED));
    rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Ok(b"PK zip".to_vec()));
    assert_eq!(rig.install().0.unwrap_err().kind(), "installer");
    assert_eq!(rig.launches(), 0);
}

#[test]
fn size_limits_hold_with_and_without_a_length() {
    let rig = Rig::new();
    let big = vec![b'M'; 2000];
    for reply in [Reply::Ok(big.clone()), Reply::Unsized(big.clone())] {
        rig.server.set("/releases/download/v1.3.0/setup.exe", reply);
        assert_eq!(rig.install().0, Err(Error::TooLarge));
    }
    rig.server.set("/latest.json", Reply::Unsized(vec![b' '; 5000]));
    assert_eq!(rig.updater.check(), Err(Error::TooLarge));
    assert_eq!(rig.launches(), 0);
}

#[test]
fn an_unknown_size_says_so_once() {
    let rig = Rig::new();
    rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Unsized(INSTALLER.to_vec()));
    let (r, progress) = rig.install();
    r.unwrap();
    assert_eq!(progress, [Progress::Percent(-1), Progress::Installing]);
    cleanup(&rig.launched.lock().unwrap()[0].0);
}

#[test]
fn a_missing_file_and_a_stalled_line_fail_and_try_again_works() {
    let rig = Rig::new();
    rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Status(404));
    assert_eq!(rig.install().0.unwrap_err().kind(), "unavailable");
    rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Stall);
    let t = std::time::Instant::now();
    assert_eq!(rig.install().0.unwrap_err().kind(), "network");
    assert!(t.elapsed() < Duration::from_millis(2500), "ends by the read limit, not by the server");
    rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Ok(INSTALLER.to_vec()));
    rig.install().0.unwrap();
    cleanup(&rig.launched.lock().unwrap()[0].0);
}

#[test]
fn one_install_at_a_time_and_a_panic_frees_the_flag() {
    let rig = Rig::new();
    let inner = std::cell::RefCell::new(None);
    let r = rig.updater.install(|p| {
        if p == Progress::Installing {
            *inner.borrow_mut() = Some(rig.updater.install(|_| {}));
            panic!("the host callback panics");
        }
    });
    assert_eq!(inner.into_inner(), Some(Err(Error::Busy)));
    assert_eq!(r.unwrap_err().kind(), "other");
    assert!(!rig.updater.installing());
    assert_eq!(rig.updater.status().phase, Phase::Failed);
}

#[test]
fn a_failed_launch_leaves_no_installer_behind_and_try_again_works() {
    let (server, key) = (Server::new(), Key::new());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let s = seen.clone();
    let launch: Launch = Box::new(move |path, _| {
        s.lock().unwrap().push(path.to_path_buf());
        Err("blocked".into())
    });
    let updater = Updater::with(rules(&server, &key), "1.2.0", Vec::new(), launch).unwrap();
    let rig = Rig { server, key, updater: Arc::new(updater), launched: Launched::default() };
    rig.publish("1.3.0", &rig.key.sign(INSTALLER, SIGNED));
    rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Ok(INSTALLER.to_vec()));
    for _ in 0..2 {
        assert_eq!(rig.install().0.unwrap_err().kind(), "installer");
    }
    for path in seen.lock().unwrap().iter() {
        assert!(!path.exists() && !path.parent().unwrap().exists(), "{path:?}");
    }
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[test]
fn a_file_changed_between_check_and_run_never_starts() {
    let rig = Rig::new();
    let rules = rules(&rig.server, &rig.key);
    let release = Release { version: "1.3.0".into(), url: rules.endpoint.clone(), signature: rig.key.sign(INSTALLER, SIGNED) };
    let path = install::save(&rules.temp, "1.3.0", INSTALLER).unwrap();
    std::fs::write(&path, b"MZ swapped by someone else").unwrap();
    let never: Launch = Box::new(|_, _| panic!("must not start"));
    let e = install::run_checked(&rules, &release, &path, OsString::new().as_os_str(), &never).unwrap_err();
    assert_eq!(e.kind(), "signature");
    // someone who keeps it open for writing also stops the launch
    std::fs::write(&path, INSTALLER).unwrap();
    let writer = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
    assert_eq!(install::run_checked(&rules, &release, &path, OsString::new().as_os_str(), &never).unwrap_err().kind(), "installer");
    drop(writer);
    cleanup(&path);
}

/// The launch happens while the file is held: Windows must still be able to start it. A copy of this test program
/// stands for the installer (no window).
#[test]
fn a_held_file_can_still_be_started() {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let exe = std::fs::read(std::env::current_exe().unwrap()).unwrap();
    let key = Key::new();
    let server = Server::new();
    let mut rules = rules(&server, &key);
    rules.max_installer = exe.len() + 1;
    let release = Release { version: "1.3.0".into(), url: rules.endpoint.clone(), signature: key.sign(&exe, SIGNED) };
    let path = install::save(&rules.temp, "1.3.0", &exe).unwrap();
    let launch: Launch = Box::new(|path, _| {
        let out = std::process::Command::new(path).args(["--list", "--quiet"]).creation_flags(CREATE_NO_WINDOW).output().map_err(|e| e.to_string())?;
        out.status.success().then_some(()).ok_or_else(|| "it did not run".to_string())
    });
    install::run_checked(&rules, &release, &path, OsString::new().as_os_str(), &launch).unwrap();
    cleanup(&path);
}

#[test]
fn the_background_check_tells_each_version_once_and_never_installs() {
    use mimi_core::update_sched::{FIRST, Sched};
    use schedule::Notice;
    let rig = Rig::new();
    let seen = Mutex::new(Vec::new());
    let on = |n: Notice| seen.lock().unwrap().push(n);
    let mut sched = Sched::new(0);
    schedule::turn(&mut sched, &rig.updater, &on, || 30);
    assert_eq!(rig.updater.pending(), None, "not due");
    schedule::turn(&mut sched, &rig.updater, &on, || FIRST);
    assert_eq!(rig.updater.pending().as_deref(), Some("1.3.0"));
    assert_eq!(rig.updater.background().unwrap(), None, "told already");
    rig.publish("1.2.0", "x");
    assert_eq!(rig.updater.background().unwrap(), Some(Notice::None));
    assert_eq!(*seen.lock().unwrap(), [Notice::Ready("1.3.0".into())]);
    assert_eq!(rig.launches(), 0);
}
