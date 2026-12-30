//! Phone transfer (no app on the phone): Mimi opens a short-lived web page on this PC's Wi-Fi address and shows a QR code.
//! Send: the phone downloads one file. Receive: the phone uploads files; they land on the shelf, pinned.
//! http.rs parses requests, recv.rs names and writes files, net.rs picks the address, qr.rs draws the code, cmd.rs is the Tauri side.
//! One session at a time. The server binds the chosen LAN address only (never 0.0.0.0) and ends after 5 minutes.
pub mod cmd;
pub mod desk;
mod http;
pub mod net;
pub mod qr;
pub mod recv;
#[cfg(test)]
mod tests;

use http::{Bad, Head, Timed, bare, content_disposition, eq_ct, escape_html, head, host_ok, origin_ok, pct_decode, reply};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

const SEND_HTML: &str = include_str!("../../beam-web/send.html");
const RECV_HTML: &str = include_str!("../../beam-web/recv.html");
const JS: &str = include_str!("../../beam-web/a.js");
const CSS: &str = include_str!("../../beam-web/a.css");
const MAX_CONNS: usize = 8;
const MAX_MISSES: u32 = 20;
/// Open connections one phone (or one attacker) may hold.
const MAX_PER_IP: u32 = 3;

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Waiting,
    Sent,
    Closed,
    Received,
}

/// The Desktop copy of the last received file.
#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Desk {
    None,
    Ok,
    Fail,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    pub state: State,
    /// Files received so far.
    pub n: u32,
    /// A request with the right link arrived (the PC firewall let the phone in).
    pub seen: bool,
    pub desk: Desk,
}

pub struct Cfg {
    pub ip: Ipv4Addr,
    /// Send mode: the file (already canonical), its name and size. None: receive mode.
    pub send: Option<(PathBuf, String, u64)>,
    pub dest: PathBuf,
    /// Receive mode: also copy each file here (the Desktop). None: no copy.
    pub desk: Option<PathBuf>,
    pub ttl: Duration,
    pub file_max: u64,
    pub session_max: u64,
    pub head_wait: Duration,
    pub idle: Duration,
}

impl Cfg {
    pub fn new(ip: Ipv4Addr, send: Option<(PathBuf, String, u64)>, dest: PathBuf) -> Self {
        Cfg { ip, send, dest, desk: None, ttl: Duration::from_secs(300), file_max: recv::MAX_FILE, session_max: recv::MAX_SESSION, head_wait: Duration::from_secs(3), idle: Duration::from_secs(30) }
    }
}

type OnFile = Box<dyn Fn(&Path, &str, u64) + Send + Sync>;

pub struct Shared {
    token: String,
    addr: String,
    send: Option<(PathBuf, String, u64)>,
    dest: PathBuf,
    desk: Option<PathBuf>,
    head_wait: Duration,
    idle: Duration,
    quota: recv::Quota,
    stop: Arc<AtomicBool>,
    /// Per peer address: (open connections, wrong-link requests). A noisy address is cut off; the session goes on.
    peers: Mutex<HashMap<IpAddr, (u32, u32)>>,
    /// The first address that sent the right link: no other address gets in after it.
    pin: Mutex<Option<IpAddr>>,
    conns: AtomicUsize,
    status: Mutex<Status>,
    notify: Box<dyn Fn(&Status) + Send + Sync>,
    on_file: OnFile,
}

pub struct Handle {
    pub shared: Arc<Shared>,
    pub url: String,
    pub ends: Instant,
}

impl Handle {
    pub fn stop(&self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.close();
    }
    pub fn status(&self) -> Status {
        self.shared.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn stopped(&self) -> bool {
        self.shared.stop.load(Ordering::SeqCst)
    }
}

impl Shared {
    fn update(&self, f: impl FnOnce(&mut Status)) {
        let mut s = self.status.lock().unwrap_or_else(|e| e.into_inner());
        let before = s.clone();
        f(&mut s);
        if *s != before {
            (self.notify)(&s);
        }
    }
    /// The session is over: "Waiting" becomes "Closed"; "Sent" and "Received" stay.
    fn close(&self) {
        self.update(|s| {
            if s.state == State::Waiting {
                s.state = State::Closed;
            }
        });
    }
    fn peers(&self) -> std::sync::MutexGuard<'_, HashMap<IpAddr, (u32, u32)>> {
        self.peers.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn miss(&self, ip: IpAddr) {
        self.peers().entry(ip).or_default().1 += 1;
    }
    /// Takes a connection slot for this address, unless it holds too many or has missed too often.
    fn slot(&self, ip: IpAddr) -> bool {
        let mut p = self.peers();
        let e = p.entry(ip).or_default();
        let ok = e.0 < MAX_PER_IP && e.1 < MAX_MISSES;
        if ok {
            e.0 += 1;
        }
        ok
    }
    /// The first address with the right link keeps the session; any other address is refused.
    fn admit(&self, ip: IpAddr) -> bool {
        *self.pin.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert(ip) == ip
    }
}

/// Starts listening on cfg.ip (port chosen by Windows) and returns at once.
pub fn start(cfg: Cfg, notify: impl Fn(&Status) + Send + Sync + 'static, on_file: impl Fn(&Path, &str, u64) + Send + Sync + 'static) -> std::io::Result<Handle> {
    let listener = TcpListener::bind((cfg.ip, 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let mut raw = [0u8; 16];
    getrandom::fill(&mut raw).map_err(|e| std::io::Error::other(e.to_string()))?;
    let token: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let addr = format!("{}:{port}", cfg.ip);
    let url = format!("http://{addr}/{token}");
    let ends = Instant::now() + cfg.ttl;
    let sh = Arc::new(Shared {
        token,
        addr,
        send: cfg.send,
        dest: cfg.dest,
        desk: cfg.desk,
        head_wait: cfg.head_wait,
        idle: cfg.idle,
        quota: recv::Quota::new(cfg.file_max, cfg.session_max),
        stop: Arc::new(AtomicBool::new(false)),
        peers: Mutex::new(HashMap::new()),
        pin: Mutex::new(None),
        conns: AtomicUsize::new(0),
        status: Mutex::new(Status { state: State::Waiting, n: 0, seen: false, desk: Desk::None }),
        notify: Box::new(notify),
        on_file: Box::new(on_file),
    });
    let me = sh.clone();
    thread::spawn(move || {
        while !me.stop.load(Ordering::SeqCst) && Instant::now() < ends {
            match listener.accept() {
                Ok((s, peer)) if me.conns.load(Ordering::SeqCst) < MAX_CONNS && me.slot(peer.ip()) => {
                    me.conns.fetch_add(1, Ordering::SeqCst);
                    let c = me.clone();
                    let slot = Slot(c.clone(), peer.ip()); // freed even if serve panics, or if the thread cannot start (the closure drops it)
                    let _ = thread::Builder::new().spawn(move || {
                        let _slot = slot;
                        let _ = s.set_nonblocking(false);
                        serve(&c, s, peer.ip());
                    });
                }
                Ok(_) => {} // too many at once, or too many from one address: the new one is dropped (closed)
                Err(_) => thread::sleep(Duration::from_millis(200)),
            }
        }
        me.stop.store(true, Ordering::SeqCst);
        me.close();
    });
    Ok(Handle { shared: sh, url, ends })
}

struct Slot(Arc<Shared>, IpAddr);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.conns.fetch_sub(1, Ordering::SeqCst);
        if let Some(e) = self.0.peers().get_mut(&self.1) {
            e.0 = e.0.saturating_sub(1);
        }
    }
}

fn human(n: u64) -> String {
    match n {
        0..=1023 => format!("{n} B"),
        1024..=1048575 => format!("{:.0} KB", n as f64 / 1024.0),
        _ => format!("{:.1} MB", n as f64 / 1048576.0),
    }
}

fn serve(sh: &Shared, mut w: TcpStream, peer: IpAddr) {
    let _ = w.set_write_timeout(Some(sh.idle));
    let Ok(r) = w.try_clone() else { return };
    let now = Instant::now();
    let mut rd = BufReader::new(Timed { s: r, deadline: Some(now + sh.head_wait), idle: sh.idle, last: now, halt: sh.stop.clone() });
    let h = match http::read_head(&mut rd) {
        Ok(h) => h,
        Err(Bad::TooBig) => return bare(&mut w, 431),
        Err(Bad::Syntax) => return bare(&mut w, 400),
        Err(Bad::Io) => return,
    };
    rd.get_mut().deadline = None; // the body has no deadline, only the idle gap
    if !host_ok(&h, &sh.addr) {
        return bare(&mut w, 421);
    }
    if !origin_ok(&h, &sh.addr) {
        return bare(&mut w, 403);
    }
    let path = h.path.split('?').next().unwrap_or("");
    let (tok, tail) = path[1..].split_once('/').unwrap_or((&path[1..], ""));
    if !eq_ct(tok.as_bytes(), sh.token.as_bytes()) {
        if path != "/favicon.ico" {
            sh.miss(peer); // browsers ask for the icon on their own: not a guess
        }
        return bare(&mut w, 404);
    }
    if !sh.admit(peer) {
        sh.miss(peer);
        return bare(&mut w, 404); // another phone already holds this session
    }
    sh.update(|s| s.seen = true);
    let send = sh.send.is_some();
    match (h.method.as_str(), tail) {
        ("GET", "") => {
            let page = match &sh.send {
                Some((_, name, len)) => SEND_HTML.replace("{NAME}", &escape_html(name)).replace("{SIZE}", &human(*len)),
                None => RECV_HTML.to_string(),
            };
            reply(&mut w, 200, "text/html; charset=utf-8", page.replace("{T}", &sh.token).as_bytes(), "");
        }
        ("GET", "a.js") => reply(&mut w, 200, "text/javascript; charset=utf-8", JS.as_bytes(), ""),
        ("GET", "a.css") => reply(&mut w, 200, "text/css; charset=utf-8", CSS.as_bytes(), ""),
        ("GET", "f") if send => download(sh, &mut w),
        ("PUT", "up") if !send => upload(sh, &h, &mut rd, &mut w),
        _ => bare(&mut w, 404),
    }
}

fn download(sh: &Shared, w: &mut TcpStream) {
    let Some((path, name, len)) = &sh.send else { return };
    let Ok(mut f) = File::open(path) else { return bare(w, 404) };
    if f.metadata().ok().map(|m| m.len()) != Some(*len) {
        return bare(w, 404); // the file changed since the session began
    }
    let extra = format!("Content-Disposition: {}\r\n", content_disposition(name));
    if w.write_all(head(200, *len, "application/octet-stream", &extra).as_bytes()).is_err() {
        return;
    }
    let (mut buf, mut sent) = (vec![0u8; 64 * 1024], 0u64);
    while sent < *len {
        if sh.stop.load(Ordering::SeqCst) {
            return;
        }
        let Ok(n) = f.read(&mut buf) else { return };
        if n == 0 || w.write_all(&buf[..n]).is_err() {
            return;
        }
        sent += n as u64;
    }
    let _ = w.flush();
    // One full download ends the session.
    sh.update(|s| s.state = State::Sent);
    sh.stop.store(true, Ordering::SeqCst);
}

fn upload(sh: &Shared, h: &Head, rd: &mut impl Read, w: &mut TcpStream) {
    if h.get("transfer-encoding").is_some() {
        return bare(w, 501); // ponytail: no chunked uploads; the page sends a known length
    }
    let Some(len) = h.get("content-length").and_then(|v| v.parse::<u64>().ok()) else { return bare(w, 411) };
    let name = h.get("x-name").and_then(pct_decode).and_then(|n| recv::sanitise(&n));
    let Some(name) = name.filter(|_| len > 0) else { return bare(w, 400) };
    if let Err(e) = sh.quota.take(len, recv::free_bytes(&sh.dest)) {
        return bare(w, if e == recv::Refuse::TooBig { 413 } else { 507 });
    }
    match recv::store(&sh.dest, &name, len, rd) {
        Ok(p) => {
            let shown = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(name);
            (sh.on_file)(&p, &shown, len);
            let desk = match &sh.desk {
                None => Desk::None,
                Some(d) => match desk::copy_to(d, &p, &shown) {
                    Ok(_) => Desk::Ok,
                    Err(e) => {
                        eprintln!("beam: Desktop copy failed ({:?})", e.kind()); // no path in the log
                        Desk::Fail
                    }
                },
            };
            sh.update(|s| {
                s.n += 1;
                s.state = State::Received;
                s.desk = desk;
            });
            reply(w, 201, "text/plain", b"ok", "");
        }
        Err(_) => {
            sh.quota.give_back(len);
            bare(w, 400);
        }
    }
}

/// Where the addresses and the port can be seen in tests.
#[cfg(test)]
pub(crate) fn local(h: &Handle) -> std::net::SocketAddr {
    h.shared.addr.parse().unwrap()
}
