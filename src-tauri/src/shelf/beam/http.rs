//! The smallest HTTP/1.1 the phone page needs: one request per connection, no chunked, no Range, no TLS.
// ponytail: plain HTTP on the home network (a phone camera cannot trust a self-signed certificate). Upgrade: none cheap; the panel says the link is not encrypted.
use std::io::{self, BufRead, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const MAX_LINE: usize = 8 * 1024;
pub const MAX_HEADERS: usize = 32;

/// A stream whose reads stop at a deadline (the header phase), after an idle gap (the body phase) or when `halt` is set (Stop).
pub struct Timed {
    pub s: TcpStream,
    pub deadline: Option<Instant>,
    pub idle: Duration,
    pub last: Instant,
    pub halt: Arc<AtomicBool>,
}

impl Read for Timed {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.halt.load(Ordering::Relaxed) {
                return Err(io::ErrorKind::ConnectionAborted.into());
            }
            let now = Instant::now();
            let limit = self.deadline.map_or(self.last + self.idle, |d| d.min(self.last + self.idle));
            if now >= limit {
                return Err(io::ErrorKind::TimedOut.into());
            }
            // Short waits, so Stop is seen within half a second.
            self.s.set_read_timeout(Some((limit - now).min(Duration::from_millis(500))))?;
            match self.s.read(buf) {
                Ok(n) => {
                    self.last = Instant::now();
                    return Ok(n);
                }
                Err(e) if matches!(e.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock) => {}
                Err(e) => return Err(e),
            }
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Bad {
    /// 414 / 431: a line or the header count is over the limit.
    TooBig,
    /// 400: not HTTP.
    Syntax,
    /// The client stopped or was too slow.
    Io,
}

#[derive(Debug, Default, PartialEq)]
pub struct Head {
    pub method: String,
    pub path: String,
    pub headers: Vec<(String, String)>,
}

impl Head {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

/// One line without its CRLF, at most MAX_LINE bytes (read one byte past, so a longer line is seen).
fn line(r: &mut impl BufRead) -> Result<String, Bad> {
    let mut buf = Vec::new();
    let n = r.take(MAX_LINE as u64 + 1).read_until(b'\n', &mut buf).map_err(|_| Bad::Io)?;
    if n == 0 {
        return Err(Bad::Io);
    }
    if buf.last() != Some(&b'\n') {
        return Err(if buf.len() > MAX_LINE { Bad::TooBig } else { Bad::Io });
    }
    buf.pop();
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    String::from_utf8(buf).map_err(|_| Bad::Syntax)
}

pub fn read_head(r: &mut impl BufRead) -> Result<Head, Bad> {
    let first = line(r)?;
    let mut p = first.split(' ');
    let (Some(m), Some(path), Some(v), None) = (p.next(), p.next(), p.next(), p.next()) else { return Err(Bad::Syntax) };
    if !v.starts_with("HTTP/1.") || m.is_empty() || !path.starts_with('/') {
        return Err(Bad::Syntax);
    }
    let mut head = Head { method: m.to_string(), path: path.to_string(), headers: Vec::new() };
    loop {
        let l = line(r)?;
        if l.is_empty() {
            return Ok(head);
        }
        if head.headers.len() >= MAX_HEADERS {
            return Err(Bad::TooBig);
        }
        let (k, v) = l.split_once(':').ok_or(Bad::Syntax)?;
        head.headers.push((k.trim().to_ascii_lowercase(), v.trim().to_string()));
    }
}

/// Compares in the same time whatever the first difference is.
pub fn eq_ct(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// The page may be opened only through the address Mimi showed: a DNS-rebinding page has another Host.
pub fn host_ok(h: &Head, addr: &str) -> bool {
    h.get("host").is_some_and(|v| v.eq_ignore_ascii_case(addr))
}

/// A browser sends Origin on PUT (and on cross-site requests): it must be our own page.
pub fn origin_ok(h: &Head, addr: &str) -> bool {
    h.get("origin").is_none_or(|o| o.eq_ignore_ascii_case(&format!("http://{addr}")))
}

fn pct(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

/// Decodes %XX (UTF-8). None when it is broken.
pub fn pct_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' {
            let h = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(h, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// attachment with a safe ASCII name, and the real name for browsers that read filename*.
pub fn content_disposition(name: &str) -> String {
    let ascii: String = name.chars().map(|c| if c.is_ascii_graphic() || c == ' ' { if "\"\\;%/<>:|?*".contains(c) { '_' } else { c } } else { '_' }).collect();
    format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{}", pct(name))
}

const SECURITY: &str = "X-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nConnection: close\r\n";

/// Head of a response. `extra` is zero or more "Name: value\r\n" lines.
pub fn head(code: u16, len: u64, ctype: &str, extra: &str) -> String {
    let reason = match code {
        200 => "OK",
        201 => "Created",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        414 => "URI Too Long",
        415 => "Unsupported Media Type",
        421 => "Misdirected Request",
        431 => "Request Header Fields Too Large",
        501 => "Not Implemented",
        503 => "Service Unavailable",
        507 => "Insufficient Storage",
        _ => "Error",
    };
    format!("HTTP/1.1 {code} {reason}\r\nContent-Type: {ctype}\r\nContent-Length: {len}\r\n{SECURITY}{extra}\r\n")
}

/// A whole small response. Write errors are ignored: the phone may have gone.
pub fn reply(s: &mut TcpStream, code: u16, ctype: &str, body: &[u8], extra: &str) {
    let _ = s.write_all(head(code, body.len() as u64, ctype, extra).as_bytes());
    let _ = s.write_all(body);
    let _ = s.flush();
}

/// The same empty answer for every miss: it tells a scanner nothing.
pub fn bare(s: &mut TcpStream, code: u16) {
    reply(s, code, "text/plain", b"", "");
}

pub fn escape_html(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn parse(s: &str) -> Result<Head, Bad> {
        read_head(&mut Cursor::new(s.as_bytes().to_vec()))
    }

    #[test]
    fn parses_a_request() {
        let h = parse("PUT /abc/up HTTP/1.1\r\nHost: 1.2.3.4:5\r\nX-Name: a%20b\r\nContent-Length: 3\r\n\r\nxyz").unwrap();
        assert_eq!((h.method.as_str(), h.path.as_str()), ("PUT", "/abc/up"));
        assert_eq!(h.get("x-name"), Some("a%20b"));
        assert_eq!(h.get("content-length"), Some("3"));
    }

    #[test]
    fn parser_limits() {
        assert_eq!(parse(&format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(9000))), Err(Bad::TooBig));
        let many: String = (0..33).map(|i| format!("H{i}: v\r\n")).collect();
        assert_eq!(parse(&format!("GET / HTTP/1.1\r\n{many}\r\n")), Err(Bad::TooBig));
        let ok: String = (0..32).map(|i| format!("H{i}: v\r\n")).collect();
        assert!(parse(&format!("GET / HTTP/1.1\r\n{ok}\r\n")).is_ok());
        for bad in ["GET / HTTP/1.1 extra\r\n\r\n", "GET /\r\n\r\n", "GET x HTTP/1.1\r\n\r\n", "GET / SPDY/3\r\n\r\n", "GET / HTTP/1.1\r\nno colon\r\n\r\n"] {
            assert_eq!(parse(bad), Err(Bad::Syntax), "{bad:?}");
        }
        assert_eq!(parse(""), Err(Bad::Io));
        assert_eq!(parse("GET / HTTP/1.1\r\nHost: x"), Err(Bad::Io), "cut off");
    }

    #[test]
    fn host_and_origin() {
        let h = parse("GET / HTTP/1.1\r\nHost: 192.168.1.2:4000\r\nOrigin: http://192.168.1.2:4000\r\n\r\n").unwrap();
        assert!(host_ok(&h, "192.168.1.2:4000") && origin_ok(&h, "192.168.1.2:4000"));
        for bad in ["Host: evil.test:4000", "Host: 192.168.1.2", "Host: 192.168.1.2:4001"] {
            assert!(!host_ok(&parse(&format!("GET / HTTP/1.1\r\n{bad}\r\n\r\n")).unwrap(), "192.168.1.2:4000"), "{bad}");
        }
        assert!(!host_ok(&parse("GET / HTTP/1.1\r\n\r\n").unwrap(), "192.168.1.2:4000"), "no Host");
        assert!(!origin_ok(&parse("GET / HTTP/1.1\r\nOrigin: http://evil.test\r\n\r\n").unwrap(), "192.168.1.2:4000"));
        assert!(origin_ok(&parse("GET / HTTP/1.1\r\n\r\n").unwrap(), "192.168.1.2:4000"), "no Origin is fine");
    }

    #[test]
    fn constant_time_compare() {
        assert!(eq_ct(b"abcdef", b"abcdef"));
        assert!(!eq_ct(b"abcdef", b"abcdeg"));
        assert!(!eq_ct(b"abcdef", b"abcde"));
        assert!(!eq_ct(b"", b"a"));
        assert!(eq_ct(b"", b""));
    }

    #[test]
    fn disposition_is_ascii_safe() {
        assert_eq!(content_disposition("a.txt"), "attachment; filename=\"a.txt\"; filename*=UTF-8''a.txt");
        let d = content_disposition("Фото \"x\"\r\nSet-Cookie: a;b.jpg");
        assert!(d.is_ascii() && !d.contains('\r') && !d.contains('\n'), "{d}");
        assert!(d.contains("filename*=UTF-8''%D0%A4"));
        assert_eq!(d.matches('"').count(), 2, "{d}");
    }

    #[test]
    fn percent_decoding() {
        assert_eq!(pct_decode("a%20b%D0%A4.jpg").as_deref(), Some("a b\u{424}.jpg"));
        for bad in ["%", "%2", "%zz", "%FF"] {
            assert_eq!(pct_decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn every_response_has_the_safe_headers() {
        let h = head(404, 0, "text/plain", "");
        for w in ["nosniff", "no-store", "Referrer-Policy: no-referrer", "default-src 'none'", "script-src 'self'", "connect-src 'self'"] {
            assert!(h.contains(w), "{w}");
        }
        assert!(!h.contains("unsafe-inline"));
        assert_eq!(escape_html("<a href=\"x\">&'"), "&lt;a href=&quot;x&quot;&gt;&amp;&#39;");
    }
}
