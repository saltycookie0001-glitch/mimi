//! The pure parts of the Shelf (mimi-1.2: shelf-util.ts, beam-util.ts): words with numbers, the height that follows
//! the data, which keys a file gets, and the QR picture.

/// The order of ShelfData.words (shelf-data.slint). Plural words come as one, few, many, other.
/// The few, many and other forms are reached by their place after the first one (Words::count), not by name.
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Word {
    Empty,
    Things,
    ThingsFew,
    ThingsMany,
    ThingsOther,
    OcrNone,
    Ocr,
    OcrFew,
    OcrMany,
    OcrOther,
    Saved,
    Copied,
    CopyFailed,
    DragHint,
    PdfReady,
    JpgReady,
    NoLanguage,
    LinkCopied,
    NoWifi,
    Waiting,
    Connected,
    Sent,
    Closed,
    Received,
    ReceivedFew,
    ReceivedMany,
    ReceivedOther,
    Sending,
    Receiving,
    ClosesIn,
    DeskNote,
    DeskSaved,
    DeskFail,
    SaveFailed,
    Held,
    ErrItemGone,
    ErrFileGone,
    ErrNotFile,
    ErrOpen,
    ErrSend,
    ErrPicture,
    ErrTypeFirst,
    ErrLong,
    ErrMany,
    ErrClip,
    ErrDropFirst,
    ErrOther,
}

pub const NOTE_MAX: usize = 300;
/// After this long with no phone at the link, the Windows Firewall is the likely cause.
pub const FIREWALL_SECS: u64 = 20;

/// The words of the panel, in the order of Word.
pub struct Words<'a, S: AsRef<str>>(pub &'a [S]);

impl<S: AsRef<str>> Words<'_, S> {
    pub fn get(&self, w: Word) -> &str {
        self.0.get(w as usize).map_or("", S::as_ref)
    }

    /// A plural word with its number: `first` is the form for one; few, many and other follow it.
    pub fn count(&self, first: Word, n: usize, lang: i32) -> String {
        let form = plural(lang, n);
        self.0.get(first as usize + form).map_or("", S::as_ref).replace("{n}", &n.to_string())
    }
}

/// 0 one, 1 few, 2 many, 3 other. `lang`: 0 EN, 1 RU, 2 AZ.
pub fn plural(lang: i32, n: usize) -> usize {
    if lang != 1 {
        return if n == 1 { 0 } else { 3 };
    }
    match (n % 10, n % 100) {
        (_, 11..=14) => 2,
        (1, _) => 0,
        (2..=4, _) => 1,
        _ => 2,
    }
}

/// The word for an error text of the core.
pub fn error_word(e: &str) -> Word {
    match e {
        "That item is gone." => Word::ErrItemGone,
        "That file is gone." => Word::ErrFileGone,
        "That is not a file." => Word::ErrNotFile,
        "Nothing to open." | "Mimi does not open this kind of file." => Word::ErrOpen,
        "Nothing to send." | "Nothing to drag." => Word::ErrSend,
        "Not a picture." => Word::ErrPicture,
        "Type something first." => Word::ErrTypeFirst,
        "That note is too long (300 characters at most)." => Word::ErrLong,
        "Too many notes. Delete one first." => Word::ErrMany,
        "The clipboard is busy." => Word::ErrClip,
        "Drop the file on Mimi first." => Word::ErrDropFirst,
        _ => Word::ErrOther,
    }
}

fn ext(file: &str) -> String {
    file.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// Which keys a file gets: 0 Text, JPG, PDF; 1 Text, PDF; 2 Open.
pub fn chips(file: &str) -> i32 {
    match ext(file).as_str() {
        "png" => 0,
        "jpg" | "jpeg" => 1,
        _ => 2,
    }
}

/// The type label on a thumbnail: PDFs, and other files that are not screenshots.
pub fn badge(kind: &str, file: &str) -> String {
    let e = ext(file);
    if e == "pdf" || (kind == "file" && !e.is_empty()) { e.chars().take(4).collect::<String>().to_uppercase() } else { String::new() }
}

/// The body height, logical px (at most 372, the row in panels.list). Positions are those of shelf.slint.
pub fn height(pics: usize, notes: usize, beam: bool) -> f32 {
    if beam {
        return 262.0;
    }
    let rows = |most: usize| 34.0 * notes.min(most) as f32;
    match (pics, notes) {
        // 26 px at the end is the status line.
        (0, 0) => 174.0,
        (0, _) => 100.0 + rows(7) + 26.0,
        (_, 0) => 252.0,
        _ => 228.0 + rows(3) + 26.0,
    }
}

/// "4:05"
pub fn mmss(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The session cannot take another phone: sent, closed, or out of time.
pub fn over(state: &str, left: u64) -> bool {
    state == "sent" || state == "closed" || left == 0
}

/// The big line of the phone link.
pub fn beam_state<S: AsRef<str>>(w: &Words<S>, state: &str, n: usize, seen: bool, left: u64, lang: i32) -> String {
    match state {
        "sent" => w.get(Word::Sent).into(),
        "received" => w.count(Word::Received, n, lang),
        "closed" => w.get(Word::Closed).into(),
        _ if left == 0 => w.get(Word::Closed).into(),
        _ if seen => w.get(Word::Connected).into(),
        _ => w.get(Word::Waiting).into(),
    }
}

pub fn firewall(state: &str, seen: bool, since_secs: u64) -> bool {
    state == "waiting" && !seen && since_secs >= FIREWALL_SECS
}

/// The QR picture as RGBA, black on white with a quiet border of 4 modules, 4 px for each module: its side and pixels.
pub fn qr_pixels(width: usize, dark: &[bool]) -> (u32, Vec<u8>) {
    const PX: usize = 4;
    const QUIET: usize = 4;
    let side = (width + 2 * QUIET) * PX;
    let mut out = vec![255u8; side * side * 4];
    for (i, _) in dark.iter().take(width * width).enumerate().filter(|(_, d)| **d) {
        let (x, y) = ((i % width + QUIET) * PX, (i / width + QUIET) * PX);
        for row in y..y + PX {
            for px in out[(row * side + x) * 4..(row * side + x + PX) * 4].chunks_mut(4) {
                px[..3].fill(0);
            }
        }
    }
    (side as u32, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words() -> Vec<String> {
        (0..=Word::ErrOther as usize).map(|i| format!("w{i} {{n}}")).collect()
    }

    #[test]
    fn plurals_follow_the_language() {
        let ru: Vec<usize> = [0, 1, 2, 5, 11, 14, 21, 22, 112].iter().map(|n| plural(1, *n)).collect();
        assert_eq!(ru, [2, 0, 1, 2, 2, 2, 0, 1, 2]);
        assert_eq!((plural(0, 1), plural(0, 0), plural(2, 7)), (0, 3, 3));
        let list = words();
        let w = Words(&list);
        assert_eq!(w.count(Word::Things, 1, 0), "w1 1");
        assert_eq!(w.count(Word::Things, 3, 1), "w2 3");
        assert_eq!(w.count(Word::Things, 3, 0), "w4 3");
        assert_eq!(w.count(Word::Received, 5, 1), "w25 5");
    }

    /// Word and the list in shelf-data.slint must have the same length and order.
    #[test]
    fn the_word_list_matches_the_enum() {
        let source = include_str!("../../ui/panels/shelf-data.slint");
        let list = source.split("words: [").nth(1).and_then(|s| s.split("];").next()).expect("words");
        let names: Vec<&str> = list.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
        assert_eq!(names.len(), Word::ErrOther as usize + 1);
        for (w, name) in [
            (Word::Empty, "W.shelf-empty"),
            (Word::Saved, "W.shelf-saved"),
            (Word::Waiting, "W.beam-waiting"),
            (Word::Sending, "W.beam-sending"),
            (Word::SaveFailed, "W.save-failed"),
            (Word::ErrOther, "W.err-other"),
        ] {
            assert_eq!(names[w as usize], name);
        }
    }

    #[test]
    fn files_get_their_keys_and_labels() {
        assert_eq!(["a.png", "a.JPG", "a.jpeg", "a.pdf", "noext"].map(chips), [0, 1, 1, 2, 2]);
        assert_eq!(badge("shot", "a.png"), "");
        assert_eq!(badge("file", "a.pdf"), "PDF");
        assert_eq!(badge("shot", "a.pdf"), "PDF");
        assert_eq!(badge("file", "a.webp"), "WEBP");
        assert_eq!(badge("file", "noext"), "");
    }

    #[test]
    fn height_never_passes_the_window() {
        for pics in [0, 1, 20] {
            for notes in [0, 1, 4, 7, 100] {
                let h = height(pics, notes, false);
                assert!((150.0..=372.0).contains(&h), "{pics} {notes} {h}");
            }
        }
        assert_eq!(height(2, 9, false), height(2, 4, false), "the notes scroll");
        assert_eq!(height(3, 3, true), 262.0);
    }

    #[test]
    fn the_link_states() {
        let list = words();
        let w = Words(&list);
        assert_eq!(["0:00", "1:01", "5:00"], [0, 61, 300].map(mmss));
        assert!(!over("waiting", 10) && !over("received", 10));
        assert!(over("sent", 10) && over("closed", 10) && over("received", 0));
        assert_eq!(beam_state(&w, "waiting", 0, false, 5, 0), "w19 {n}");
        assert_eq!(beam_state(&w, "waiting", 0, true, 5, 0), "w20 {n}");
        assert_eq!(beam_state(&w, "waiting", 0, false, 0, 0), "w22 {n}");
        assert_eq!(beam_state(&w, "received", 1, true, 0, 0), "w23 1");
        assert!(!firewall("waiting", false, 19) && firewall("waiting", false, 20));
        assert!(!firewall("waiting", true, 60) && !firewall("sent", false, 60));
    }

    #[test]
    fn errors_of_the_core_have_words() {
        assert_eq!(error_word("That item is gone."), Word::ErrItemGone);
        assert_eq!(error_word("os error 5"), Word::ErrOther);
    }

    #[test]
    fn qr_modules_become_black_squares_with_a_quiet_border() {
        let (side, px) = qr_pixels(2, &[true, false, false, true]);
        assert_eq!(side, 40);
        let at = |x: usize, y: usize| px[(y * 40 + x) * 4];
        assert_eq!((at(0, 0), at(15, 15), at(16, 16), at(19, 19), at(20, 16), at(20, 20), at(24, 24)), (255, 255, 0, 0, 255, 0, 255));
    }
}
