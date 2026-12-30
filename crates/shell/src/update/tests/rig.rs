//! The loopback server, the throwaway signing key and the recording launcher of the update tests.

use super::super::*;
use base64::Engine;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;
use url::Url;

pub(super) fn b64(s: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(s)
}

pub(super) struct Key(pub(super) minisign::KeyPair);

impl Key {
    pub(super) fn new() -> Key {
        Key(minisign::KeyPair::generate_unencrypted_keypair().unwrap())
    }
    /// As tauri.conf.json holds it: base64 of the .pub file.
    pub(super) fn public(&self) -> String {
        b64(self.0.pk.to_box().unwrap().into_string().as_bytes())
    }
    /// As latest.json holds it: base64 of the .sig file.
    pub(super) fn sign(&self, data: &[u8], comment: &str) -> String {
        let sig = minisign::sign(Some(&self.0.pk), &self.0.sk, std::io::Cursor::new(data), Some(comment), None).unwrap();
        b64(sig.into_string().as_bytes())
    }
}

#[derive(Clone)]
pub(super) enum Reply {
    Ok(Vec<u8>),
    /// No Content-Length: the body ends with the connection.
    Unsized(Vec<u8>),
    Status(u16),
    Redirect(String),
    /// Announces more than it sends, then waits.
    Stall,
    /// Sends one byte at a time, too often for the read limit and too slowly to end.
    Trickle,
    /// The whole answer, after 8 s (for a test of the whole app).
    Slow(Vec<u8>),
}

pub(super) type Routes = Arc<Mutex<HashMap<String, Reply>>>;

pub(super) struct Server {
    pub(super) base: String,
    pub(super) routes: Routes,
}

impl Server {
    pub(super) fn new() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let routes: Routes = Arc::default();
        let served = routes.clone();
        std::thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                let served = served.clone();
                std::thread::spawn(move || {
                    let mut request = [0u8; 4096];
                    let n = s.read(&mut request).unwrap_or(0);
                    let path = String::from_utf8_lossy(&request[..n]).split_whitespace().nth(1).unwrap_or("").to_string();
                    let reply = served.lock().unwrap().get(&path).cloned().unwrap_or(Reply::Status(404));
                    let head = |status: &str, extra: String| format!("HTTP/1.1 {status}\r\nConnection: close\r\n{extra}\r\n");
                    let _ = match reply {
                        Reply::Ok(b) => s.write_all(head("200 OK", format!("Content-Length: {}\r\n", b.len())).as_bytes()).and_then(|()| s.write_all(&b)),
                        Reply::Slow(b) => {
                            std::thread::sleep(Duration::from_secs(8));
                            s.write_all(head("200 OK", format!("Content-Length: {}\r\n", b.len())).as_bytes()).and_then(|()| s.write_all(&b))
                        }
                        Reply::Unsized(b) => s.write_all(head("200 OK", String::new()).as_bytes()).and_then(|()| s.write_all(&b)),
                        Reply::Status(c) => s.write_all(head(&format!("{c} No"), "Content-Length: 0\r\n".into()).as_bytes()),
                        Reply::Redirect(to) => s.write_all(head("302 Found", format!("Location: {to}\r\nContent-Length: 0\r\n")).as_bytes()),
                        Reply::Trickle => {
                            let mut r = s.write_all(head("200 OK", "Content-Length: 1000\r\n".into()).as_bytes());
                            for _ in 0..100 {
                                std::thread::sleep(Duration::from_millis(50));
                                r = r.and_then(|()| s.write_all(b"M"));
                            }
                            r
                        }
                        Reply::Stall => {
                            let r = s.write_all(head("200 OK", "Content-Length: 1000\r\n".into()).as_bytes()).and_then(|()| s.write_all(b"MZ"));
                            std::thread::sleep(Duration::from_secs(3));
                            r
                        }
                    };
                });
            }
        });
        Server { base, routes }
    }
    pub(super) fn set(&self, path: &str, reply: Reply) {
        self.routes.lock().unwrap().insert(path.into(), reply);
    }
}

pub(super) const INSTALLER: &[u8] = b"MZ this is the new installer";
pub(super) const SIGNED: &str = "timestamp:1\tfile:Mimi_1.3.0_x64-setup.exe\tversion:1.3.0";

pub(super) type Launched = Arc<Mutex<Vec<(PathBuf, String, Vec<u8>)>>>;

pub(super) struct Rig {
    pub(super) server: Server,
    pub(super) key: Key,
    pub(super) updater: Arc<Updater>,
    pub(super) launched: Launched,
}

pub(super) fn loopback(url: &Url) -> bool {
    url.host_str() == Some("127.0.0.1")
}

pub(super) fn rules(server: &Server, key: &Key) -> Rules {
    Rules {
        endpoint: Url::parse(&format!("{}/latest.json", server.base)).unwrap(),
        pubkey: key.public(),
        download_prefix: format!("{}/releases/download/", server.base),
        redirect: loopback,
        proxy: false,
        connect: Duration::from_secs(5),
        read: Duration::from_millis(500),
        check_limit: Duration::from_secs(10),
        installer_limit: Duration::from_secs(10),
        max_manifest: 4096,
        max_installer: 1024,
        temp: std::env::temp_dir(),
    }
}

impl Rig {
    pub(super) fn new() -> Rig {
        let (server, key, launched) = (Server::new(), Key::new(), Launched::default());
        let seen = launched.clone();
        let launch: Launch = Box::new(move |path, params| {
            // while the launcher runs, nobody can change the file under its feet
            assert!(std::fs::write(path, b"MZ evil").is_err(), "the file is held");
            assert!(std::fs::remove_file(path).is_err());
            seen.lock().unwrap().push((path.to_path_buf(), params.to_string_lossy().into_owned(), std::fs::read(path).unwrap()));
            Ok(())
        });
        let updater = Arc::new(Updater::with(rules(&server, &key), "1.2.0", vec!["--autostart".into()], launch).unwrap());
        let rig = Rig { server, key, updater, launched };
        rig.publish("1.3.0", &rig.key.sign(INSTALLER, SIGNED));
        rig.server.set("/releases/download/v1.3.0/setup.exe", Reply::Ok(INSTALLER.to_vec()));
        rig
    }

    pub(super) fn manifest(&self, version: &str, url: &str, signature: &str) -> Vec<u8> {
        serde_json::json!({ "version": version, "platforms": { "windows-x86_64": { "url": url, "signature": signature } } }).to_string().into_bytes()
    }

    pub(super) fn publish(&self, version: &str, signature: &str) {
        let url = format!("{}/releases/download/v1.3.0/setup.exe", self.server.base);
        self.server.set("/latest.json", Reply::Ok(self.manifest(version, &url, signature)));
    }

    pub(super) fn install(&self) -> (Result<(), Error>, Vec<Progress>) {
        let mut seen = Vec::new();
        let r = self.updater.install(|p| seen.push(p));
        (r, seen)
    }

    pub(super) fn launches(&self) -> usize {
        self.launched.lock().unwrap().len()
    }
}

pub(super) fn cleanup(path: &Path) {
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
