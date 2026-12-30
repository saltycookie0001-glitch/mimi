//! Ask Mimi: reads the answer stream (server-sent events, or a plain JSON body from a server that ignores "stream").
//! Pure: no network, no clock. Lines are cut at the byte 0x0A and only whole lines are decoded, so a multi-byte letter
//! that arrives in two network chunks is never broken. Limits: a line at most LINE_MAX bytes, the stream at most STREAM_MAX
//! bytes (a JSON body at most BODY_MAX, as before).
//! ponytail: every "data:" line is one event (OpenAI style). A field that spans several data lines is not joined. Upgrade: join until the blank line.

use super::net::{ANSWER_MAX, BODY_MAX, clean_answer, parse_reply};
use serde::Deserialize;

/// A legal 800-letter answer is about 200 tokens of 200 to 250 bytes of framing each: 64 KB was too tight for a stream.
pub const STREAM_MAX: usize = 256 * 1024;
const LINE_MAX: usize = 64 * 1024;

#[derive(Debug, PartialEq)]
pub enum Ev {
    Text(String),
    Done,
    /// An error object in the stream, a body that is too big, or a body that cannot be read.
    Fail,
}

#[derive(PartialEq)]
enum Mode {
    Unknown,
    Sse,
    Json,
    Dead,
}

pub struct Decoder {
    buf: Vec<u8>,
    mode: Mode,
    total: usize,
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    error: Option<serde_json::Value>,
}
#[derive(Deserialize)]
struct Choice {
    delta: Option<Part>,
    message: Option<Part>,
}
#[derive(Deserialize)]
struct Part {
    content: Option<String>,
}

impl Decoder {
    pub fn new() -> Self {
        Decoder { buf: Vec::new(), mode: Mode::Unknown, total: 0 }
    }

    pub fn push(&mut self, bytes: &[u8]) -> Vec<Ev> {
        if self.mode == Mode::Dead {
            return vec![];
        }
        self.total += bytes.len();
        self.buf.extend_from_slice(bytes);
        if self.mode == Mode::Unknown {
            match self.buf.iter().find(|b| !b.is_ascii_whitespace()) {
                None => return vec![],
                Some(b'{') => self.mode = Mode::Json,
                Some(_) => self.mode = Mode::Sse,
            }
        }
        let max = if self.mode == Mode::Json { BODY_MAX as usize } else { STREAM_MAX };
        if self.total > max {
            return self.die();
        }
        if self.mode == Mode::Json {
            return vec![]; // one body: read at the end
        }
        let mut out = Vec::new();
        while let Some(pos) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=pos).collect();
            out.extend(line_event(&line));
        }
        if self.buf.len() > LINE_MAX {
            return self.die();
        }
        out
    }

    /// The stream ended. A last line without a newline still counts; a JSON body is read now.
    pub fn finish(&mut self) -> Vec<Ev> {
        let rest = std::mem::take(&mut self.buf);
        match self.mode {
            Mode::Json => match parse_reply(&rest) {
                Ok(t) => vec![Ev::Text(t)],
                Err(_) => vec![Ev::Fail],
            },
            Mode::Sse => line_event(&rest).into_iter().collect(),
            _ => vec![],
        }
    }

    fn die(&mut self) -> Vec<Ev> {
        self.mode = Mode::Dead;
        self.buf.clear();
        vec![Ev::Fail]
    }
}

fn line_event(raw: &[u8]) -> Option<Ev> {
    let line = raw.strip_suffix(b"\n").unwrap_or(raw);
    let line = line.strip_suffix(b"\r").unwrap_or(line);
    let colon = line.iter().position(|b| *b == b':')?; // no colon, or a ":" comment (keep-alive): nothing (an empty name is a comment)
    if &line[..colon] != b"data" {
        return None;
    }
    let v = &line[colon + 1..];
    let v = v.strip_prefix(b" ").unwrap_or(v);
    let v = String::from_utf8_lossy(v);
    if v.trim() == "[DONE]" {
        return Some(Ev::Done);
    }
    let c: Chunk = serde_json::from_str(&v).ok()?;
    if c.error.is_some() {
        return Some(Ev::Fail);
    }
    let first = c.choices.into_iter().next()?;
    let text = first.delta.and_then(|d| d.content).or(first.message.and_then(|m| m.content))?;
    (!text.is_empty()).then_some(Ev::Text(text))
}

/// Cleans the text as it streams: control characters become spaces, blank lines are limited to one, the start is trimmed,
/// and the 800-letter cap counts over the whole answer. No trimming at a chunk edge, or the space between two words would go.
/// The stored answer is the whole text through clean_answer (text()).
#[derive(Default)]
pub struct Cleaner {
    out: String,
    chars: usize,
    nl: usize,
}

impl Cleaner {
    /// Takes a piece, returns what was kept of it.
    pub fn push(&mut self, s: &str) -> String {
        let mut kept = String::new();
        for c in s.chars() {
            if self.full() {
                break;
            }
            let c = if c == '\n' {
                c
            } else if c.is_control() {
                ' '
            } else {
                c
            };
            if self.out.is_empty() && kept.is_empty() && c.is_whitespace() {
                continue;
            }
            if c == '\n' {
                if self.nl >= 2 {
                    continue;
                }
                self.nl += 1;
            } else {
                self.nl = 0;
            }
            kept.push(c);
            self.chars += 1;
        }
        self.out.push_str(&kept);
        kept
    }
    pub fn full(&self) -> bool {
        self.chars >= ANSWER_MAX
    }
    pub fn text(&self) -> String {
        clean_answer(&self.out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(t: &str) -> String {
        format!("data: {}\n\n", serde_json::json!({"choices":[{"delta":{"content":t}}]}))
    }
    fn run(d: &mut Decoder, parts: &[&[u8]]) -> Vec<Ev> {
        let mut out: Vec<Ev> = parts.iter().flat_map(|p| d.push(p)).collect();
        out.extend(d.finish());
        out
    }
    fn texts(ev: &[Ev]) -> String {
        ev.iter().filter_map(|e| if let Ev::Text(t) = e { Some(t.as_str()) } else { None }).collect()
    }

    #[test]
    fn a_stream_split_anywhere_gives_the_same_text() {
        let body = format!("{}{}{}data: [DONE]\n\n", data("Hel"), data("lo "), data("wörld, это тест ✓ \u{1F600}"));
        let want = "Hello wörld, это тест ✓ \u{1F600}";
        let whole = run(&mut Decoder::new(), &[body.as_bytes()]);
        assert_eq!(texts(&whole), want);
        assert_eq!(whole.last(), Some(&Ev::Done));
        // one byte at a time: every multi-byte letter is cut in the middle
        let bytes = body.as_bytes();
        let mut d = Decoder::new();
        let mut ev = Vec::new();
        for b in bytes {
            ev.extend(d.push(std::slice::from_ref(b)));
        }
        ev.extend(d.finish());
        assert_eq!(texts(&ev), want);
        for cut in 1..bytes.len() {
            let ev = run(&mut Decoder::new(), &[&bytes[..cut], &bytes[cut..]]);
            assert_eq!(texts(&ev), want, "cut at {cut}");
        }
    }

    #[test]
    fn line_endings_comments_and_odd_fields() {
        let body = ": keep-alive\r\nevent: message\r\nid: 7\r\ndata:{\"choices\":[{\"delta\":{\"content\":\"A\"}}]}\r\n\r\n\r\n: ping\r\ndata: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":null}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"B\"},\"finish_reason\":null}]}\ndata: not json\ndata: [DONE]\n";
        let ev = run(&mut Decoder::new(), &[body.as_bytes()]);
        assert_eq!(texts(&ev), "AB");
        assert_eq!(ev.last(), Some(&Ev::Done));
    }

    #[test]
    fn the_last_line_may_have_no_newline() {
        let ev = run(&mut Decoder::new(), &[b"data: {\"choices\":[{\"delta\":{\"content\":\"end\"}}]}"]);
        assert_eq!(texts(&ev), "end");
    }

    #[test]
    fn an_error_in_mid_stream_fails() {
        let body = format!("{}data: {{\"error\":{{\"message\":\"boom\"}}}}\n\n{}", data("Hi"), data("never"));
        let ev = run(&mut Decoder::new(), &[body.as_bytes()]);
        assert_eq!(ev[0], Ev::Text("Hi".into()));
        assert_eq!(ev[1], Ev::Fail);
        let ev = run(&mut Decoder::new(), &[br#"data: {"error":null,"choices":[{"delta":{"content":"x"}}]}"#, b"\n"]);
        assert_eq!(texts(&ev), "x", "a null error is no error");
    }

    #[test]
    fn a_server_that_ignores_streaming_sends_one_json_body() {
        let body = br#"{"id":"x","choices":[{"message":{"role":"assistant","content":"Plain answer."},"finish_reason":"stop"}]}"#;
        let mut d = Decoder::new();
        let ev = run(&mut d, &[b"  \n", &body[..30], &body[30..]]);
        assert_eq!(ev, vec![Ev::Text("Plain answer.".into())]);
        for bad in [&br#"{"error":{"message":"no"}}"#[..], b"{\"choices\":[]}", b"{not json"] {
            assert_eq!(run(&mut Decoder::new(), &[bad]), vec![Ev::Fail]);
        }
    }

    #[test]
    fn limits() {
        // a line with no end
        let mut d = Decoder::new();
        let ev: Vec<Ev> = (0..20).flat_map(|_| d.push(&[b'x'; 8192])).collect();
        assert_eq!(ev, vec![Ev::Fail]);
        assert!(d.push(b"data: [DONE]\n").is_empty(), "nothing after a failure");
        // a JSON body over 64 KB
        let big = format!("{{\"a\":\"{}\"}}", "x".repeat(70_000));
        assert_eq!(run(&mut Decoder::new(), &[big.as_bytes()]), vec![Ev::Fail]);
        // a long stream of small events is fine up to STREAM_MAX, and not beyond
        let one = data("w");
        let mut d = Decoder::new();
        let mut n = 0;
        while d.push(one.as_bytes()) != vec![Ev::Fail] {
            n += 1;
            assert!(n < 100_000);
        }
        assert!(n * one.len() <= STREAM_MAX + one.len() && n * one.len() > STREAM_MAX - one.len());
        // an answer with the usual framing (about 250 bytes an event) of 800 letters fits
        let frame = |t: &str| {
            format!(
                "data: {{\"id\":\"chatcmpl-0123456789abcdef\",\"object\":\"chat.completion.chunk\",\"created\":1700000000,\"model\":\"some/long-model-name-8b-instruct\",\"system_fingerprint\":\"fp_0123456789\",\"choices\":[{{\"index\":0,\"delta\":{{\"content\":\"{t}\"}},\"logprobs\":null,\"finish_reason\":null}}]}}\n\n"
            )
        };
        let total: usize = (0..400).map(|_| frame("ab").len()).sum();
        assert!(total < STREAM_MAX, "{total}");
    }

    #[test]
    fn cleaning_keeps_the_spaces_between_chunks() {
        let mut c = Cleaner::default();
        let got: String = ["  Hello", " wor", "ld", ", \u{7}ok\n", "\n\n\nNext"].iter().map(|p| c.push(p)).collect();
        assert_eq!(got, "Hello world,  ok\n\nNext");
        assert_eq!(c.text(), "Hello world,  ok\n\nNext");
        let mut c = Cleaner::default();
        assert_eq!(c.push(" \n "), "", "the start is trimmed");
        assert_eq!(c.push("a"), "a");
    }

    #[test]
    fn the_800_letter_cap_counts_over_the_whole_answer() {
        let mut c = Cleaner::default();
        let mut got = String::new();
        for _ in 0..10 {
            got += &c.push(&"é".repeat(100));
        }
        assert_eq!(got.chars().count(), ANSWER_MAX);
        assert!(c.full());
        assert_eq!(c.push("more"), "");
        assert_eq!(c.text().chars().count(), ANSWER_MAX);
    }
}
