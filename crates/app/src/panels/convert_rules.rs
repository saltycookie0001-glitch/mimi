//! What a file can become and what that needs (mimi-1.2: convert.ts), sizes and names for the panel, and the core's
//! English errors in Russian and Azerbaijani (mimi-1.2: i18n/errors.ts). Pure. Keep PIC_IN and PIC_OUT in step with
//! mimi-core's convert/pics.rs.

/// How many formats show before "More".
pub const SHOWN: usize = 5;

/// The second line of a tile: a row of ConvertData.whys.
pub const WHY: &[&str] = &[
    "to share",
    "plain text",
    "notes",
    "web page",
    "rich text",
    "e-book",
    "plain table",
    "sharp",
    "small photo",
    "web, tiny",
    "document",
    "smallest",
    "icon",
    "old web",
    "raw",
    "print",
    "video",
    "plays anywhere",
    "no loss, big",
    "no loss",
    "open",
    "tiny voice",
    "animation",
    "just the sound",
    "web",
    "keep all",
    "one picture",
];

type Target = (&'static str, &'static str);
struct Group {
    from: &'static [&'static str],
    to: &'static [Target],
    /// The tools this group needs (pictures: per target).
    need: &'static [&'static str],
}

const DOC: &[Target] = &[("pdf", "to share"), ("docx", "Word"), ("odt", "LibreOffice"), ("txt", "plain text"), ("md", "notes"), ("html", "web page"), ("rtf", "rich text"), ("epub", "e-book")];
const PICS: usize = 4;
const GROUPS: &[Group] = &[
    Group { from: &["docx", "doc", "odt", "rtf", "md", "markdown", "html", "htm", "txt", "rst", "epub", "tex"], to: DOC, need: &["pandoc", "libreoffice"] },
    Group {
        from: &["xlsx", "xls", "ods"],
        to: &[("pdf", "to share"), ("csv", "plain table"), ("xlsx", "Excel"), ("ods", "LibreOffice"), ("md", "notes"), ("html", "web page")],
        need: &["libreoffice", "pandoc"],
    },
    Group { from: &["csv", "tsv"], to: &[("xlsx", "Excel"), ("ods", "LibreOffice"), ("pdf", "to share")], need: &["libreoffice"] },
    Group { from: &["pptx", "ppt", "odp"], to: &[("pdf", "to share"), ("pptx", "PowerPoint"), ("odp", "LibreOffice")], need: &["libreoffice"] },
    Group {
        from: &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "avif", "heic", "ico"],
        to: &[
            ("png", "sharp"),
            ("jpg", "small photo"),
            ("webp", "web, tiny"),
            ("pdf", "document"),
            ("avif", "smallest"),
            ("ico", "icon"),
            ("gif", "old web"),
            ("bmp", "raw"),
            ("tiff", "print"),
            ("mp4", "video"),
        ],
        need: &[],
    },
    Group {
        from: &["mp3", "wav", "flac", "ogg", "oga", "m4a", "aac", "opus", "wma"],
        to: &[("mp3", "plays anywhere"), ("wav", "no loss, big"), ("flac", "no loss"), ("m4a", "Apple"), ("ogg", "open"), ("opus", "tiny voice")],
        need: &["ffmpeg"],
    },
    Group {
        from: &["mp4", "mkv", "webm", "mov", "avi", "flv", "m4v"],
        to: &[("mp4", "plays anywhere"), ("gif", "animation"), ("mp3", "just the sound"), ("webm", "web"), ("mkv", "keep all"), ("mov", "Apple"), ("png", "one picture")],
        need: &["ffmpeg"],
    },
];
const PIC_IN: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "gif", "tif", "tiff", "ico"];
const PIC_OUT: &[&str] = &["png", "jpg", "bmp", "gif", "tiff", "ico", "avif", "pdf"];
pub const TOOLS: &[&str] = &["pandoc", "libreoffice", "imagemagick", "ffmpeg"];

pub fn label(tool: &str) -> &str {
    match tool {
        "pandoc" => "Pandoc",
        "libreoffice" => "LibreOffice",
        "imagemagick" => "ImageMagick",
        "ffmpeg" => "FFmpeg",
        other => other,
    }
}

pub fn name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().filter(|n| !n.is_empty()).unwrap_or(path)
}

pub fn ext(path: &str) -> String {
    let n = name(path);
    n.rsplit_once('.').map_or_else(String::new, |(_, e)| e.to_lowercase())
}

fn norm(e: &str) -> &str {
    match e {
        "jpeg" => "jpg",
        "htm" => "html",
        "markdown" => "md",
        "tif" => "tiff",
        other => other,
    }
}

fn group(src: &str) -> Option<usize> {
    GROUPS.iter().position(|g| g.from.contains(&src))
}

/// The formats this type can become, with the line under each; the one picked last for the type comes first.
pub fn targets(src: &str, last: Option<&str>) -> Vec<Target> {
    let Some(g) = group(src) else { return Vec::new() };
    // LibreOffice has no Markdown export, and Pandoc cannot read ods or xls (tested in 1.2).
    let mut list: Vec<Target> =
        GROUPS[g].to.iter().copied().filter(|(t, _)| *t != norm(src) && !(*t == "mp4" && g == PICS && src != "gif") && !(*t == "md" && (src == "ods" || src == "xls"))).collect();
    if let Some(i) = list.iter().position(|(t, _)| Some(*t) == last) {
        list[..=i].rotate_right(1);
    }
    list
}

fn lacking(names: &[&'static str], have: Option<&[String]>) -> Vec<&'static str> {
    // Nothing is missing until the check is back.
    have.map_or_else(Vec::new, |have| names.iter().copied().filter(|n| !have.iter().any(|h| h == n)).collect())
}

/// Tools that every target of this type needs and the PC does not have.
pub fn missing(src: &str, have: Option<&[String]>) -> Vec<&'static str> {
    match group(src) {
        None => Vec::new(),
        Some(PICS) if PIC_IN.contains(&src) => Vec::new(),
        Some(PICS) => lacking(&["imagemagick"], have),
        Some(g) => lacking(GROUPS[g].need, have),
    }
}

/// Tools that one target needs (a picture to jpg needs none; to webp needs ImageMagick).
pub fn missing_for(src: &str, target: &str, have: Option<&[String]>) -> Vec<&'static str> {
    if group(src) != Some(PICS) {
        return Vec::new();
    }
    if target == "mp4" {
        lacking(&["ffmpeg"], have)
    } else if PIC_IN.contains(&src) && PIC_OUT.contains(&target) {
        Vec::new()
    } else {
        lacking(&["imagemagick"], have)
    }
}

/// A long name with its middle cut out, so that the start and the extension stay readable.
pub fn short(name: &str, most: usize) -> String {
    let n = name.chars().count();
    if n <= most {
        return name.to_owned();
    }
    let tail = (most / 3).max(6);
    let head: String = name.chars().take(most - tail - 1).collect();
    let end: String = name.chars().skip(n - tail).collect();
    format!("{}…{}", head.trim_end(), end.trim_start())
}

/// Which of the three size words, and the number in it.
pub fn size(bytes: u64) -> (usize, String) {
    if bytes < 1024 {
        (0, bytes.to_string())
    } else if bytes < 1 << 20 {
        (1, ((bytes as f64 / 1024.0).round() as u64).to_string())
    } else {
        (2, format!("{:.1}", bytes as f64 / 1048576.0))
    }
}

/// 0 one, 1 few, 2 many: the Russian forms of "n other types" (English uses one and many).
pub fn plural(n: usize, words: i32) -> usize {
    match (words, n % 10, n % 100) {
        (1, 1, h) if h != 11 => 0,
        (1, 2..=4, h) if !(12..=14).contains(&h) => 1,
        (1, ..) => 2,
        _ if n == 1 => 0,
        _ => 2,
    }
}

const ERRORS: &[[&str; 3]] = &[
    ["PDF input is not supported", "PDF как исходный файл не поддерживается.", "PDF mənbə fayl kimi dəstəklənmir."],
    ["Bad temp folder.", "Плохая временная папка.", "Müvəqqəti qovluq düzgün deyil."],
    ["The conversion made no file.", "Конвертация не создала файл.", "Çevirmə fayl yaratmadı."],
    ["Too many files with that name.", "Слишком много файлов с таким именем.", "Bu adda çox fayl var."],
    ["Unknown file type.", "Неизвестный тип файла.", "Naməlum fayl növü."],
    ["That file is gone.", "Файл пропал.", "Fayl yoxa çıxıb."],
    ["Unknown tool.", "Неизвестный инструмент.", "Naməlum alət."],
    [
        "winget is missing: install \"App Installer\" from the Microsoft Store.",
        "Нет winget: установи «Установщик приложений» из Microsoft Store.",
        "winget yoxdur: Microsoft Store mağazasından «App Installer» tətbiqini quraşdırın.",
    ],
    ["No converted file yet.", "Пока нет готового файла.", "Hələ çevrilmiş fayl yoxdur."],
    [
        "That picture is too big (over 16384 px a side or 512 MB).",
        "Картинка слишком большая (больше 16384 px по стороне или 512 МБ).",
        "Şəkil çox böyükdür (hər tərəfi ən çox 16384 piksel, həcmi ən çox 512 MB ola bilər).",
    ],
    ["Mimi's picture reader failed on this file.", "Mimi не смогла прочитать эту картинку.", "Miminin şəkil oxuyucusu bu faylı aça bilmədi."],
    [
        "Too large for built-in AVIF: install ImageMagick, then try again.",
        "Слишком большая для встроенного AVIF: установи ImageMagick и повтори.",
        "Daxili AVIF üçün çox böyükdür: ImageMagick quraşdırın və yenidən cəhd edin.",
    ],
    [
        "LibreOffice made no file (no export filter for this pair?).",
        "LibreOffice не создал файл (нет фильтра для такой пары?).",
        "LibreOffice fayl yaratmadı (bu formatlar üçün ixrac filtri yoxdur?).",
    ],
    ["Pandoc failed.", "Pandoc выдал ошибку.", "Pandoc xəta verdi."],
    ["The conversion failed.", "Конвертация не удалась.", "Çevirmə alınmadı."],
];
/// Errors with a part that changes: what comes before it, what comes after, and the RU and AZ sentences with {}.
const PATTERNS: &[[&str; 4]] = &[
    ["Engine timed out after ", " s.", "Программа не ответила за {} с.", "Proqram {} saniyə ərzində cavab vermədi."],
    ["Cannot save next to the original: ", "", "Нельзя сохранить рядом с оригиналом: {}", "Orijinalın yanında saxlamaq mümkün olmadı: {}"],
    ["Cannot open the file: ", "", "Нельзя открыть файл: {}", "Faylı açmaq mümkün olmadı: {}"],
    ["", " is missing: open the converter and click Install.", "Нет {}: открой конвертер и нажми «Установить».", "{} yoxdur: çeviricini açıb «Quraşdır» düyməsini basın."],
    ["Cannot read this picture: ", "", "Не удалось прочитать картинку: {}", "Şəkli oxumaq mümkün olmadı: {}"],
    ["No route: ", "", "Нет пути конвертации: {}", "Çevirmə yolu yoxdur: {}"],
];

/// mimi-1.2 te(): what is not listed stays as the core (or the engine) wrote it.
pub fn te(error: &str, words: i32) -> String {
    // ffmpeg's line for a file it cannot read says nothing to the user: English gets a sentence of its own too.
    if error.contains("Invalid data found when processing input") {
        let said = ["The file is damaged or not supported.", "Файл повреждён или не поддерживается.", "Fayl zədələnib və ya dəstəklənmir."];
        return said[words.clamp(0, 2) as usize].to_owned();
    }
    if words == 0 {
        return error.to_owned();
    }
    let col = if words == 1 { 1 } else { 2 };
    if let Some(row) = ERRORS.iter().find(|r| r[0] == error) {
        return row[col].to_owned();
    }
    PATTERNS
        .iter()
        .find_map(|p| Some(p[col + 1].replace("{}", error.strip_prefix(p[0])?.strip_suffix(p[1])?)))
        // "X did not install.Y" (winget's own words follow).
        .or_else(|| error.split_once(" did not install.").map(|(a, b)| format!("{a} {}{b}", if words == 1 { "не установился." } else { "quraşdırılmadı." })))
        .unwrap_or_else(|| error.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_ffmpeg_cannot_read_is_said_in_every_language() {
        let line = "Error opening input files: Invalid data found when processing input";
        assert_eq!(te(line, 0), "The file is damaged or not supported.");
        assert_eq!(te(line, 1), "Файл повреждён или не поддерживается.");
        assert_eq!(te(line, 2), "Fayl zədələnib və ya dəstəklənmir.");
        let other = "Error opening output files: Permission denied";
        assert_eq!([te(other, 0), te(other, 1), te(other, 2)], [other; 3]);
    }

    fn exts(src: &str, last: Option<&str>) -> Vec<&'static str> {
        targets(src, last).iter().map(|t| t.0).collect()
    }

    #[test]
    fn every_type_of_1_2_has_its_targets() {
        assert_eq!(exts("md", None), ["pdf", "docx", "odt", "txt", "html", "rtf", "epub"]);
        assert_eq!(exts("htm", None), ["pdf", "docx", "odt", "txt", "md", "rtf", "epub"]);
        assert_eq!(exts("ods", None), ["pdf", "csv", "xlsx", "html"]);
        assert_eq!(exts("xlsx", None), ["pdf", "csv", "ods", "md", "html"]);
        assert_eq!(exts("csv", None), ["xlsx", "ods", "pdf"]);
        assert_eq!(exts("odp", None), ["pdf", "pptx"]);
        assert_eq!(exts("jpeg", None), ["png", "webp", "pdf", "avif", "ico", "gif", "bmp", "tiff"]);
        assert_eq!(exts("gif", None), ["png", "jpg", "webp", "pdf", "avif", "ico", "bmp", "tiff", "mp4"]);
        assert_eq!(exts("wav", None), ["mp3", "flac", "m4a", "ogg", "opus"]);
        assert_eq!(exts("mp4", None), ["gif", "mp3", "webm", "mkv", "mov", "png"]);
        assert!(exts("pdf", None).is_empty() && exts("exe", None).is_empty() && exts("", None).is_empty());
    }

    #[test]
    fn the_last_choice_comes_first() {
        assert_eq!(exts("png", Some("ico")), ["ico", "jpg", "webp", "pdf", "avif", "gif", "bmp", "tiff"]);
        assert_eq!(exts("png", Some("nothing")), exts("png", None));
    }

    #[test]
    fn every_line_under_a_tile_is_a_word_or_a_brand() {
        for g in GROUPS {
            assert!(g.to.iter().all(|(_, why)| WHY.contains(why) || ["Word", "LibreOffice", "Excel", "PowerPoint", "Apple"].contains(why)));
        }
    }

    #[test]
    fn missing_tools_follow_1_2() {
        let none: &[String] = &[];
        assert_eq!(missing("md", Some(none)), ["pandoc", "libreoffice"]);
        assert_eq!(missing("md", Some(&["pandoc".into()])), ["libreoffice"]);
        assert_eq!(missing("mp4", Some(none)), ["ffmpeg"]);
        assert!(missing("png", Some(none)).is_empty() && missing("md", None).is_empty());
        assert_eq!(missing("heic", Some(none)), ["imagemagick"]);
        assert!(missing_for("png", "jpg", Some(none)).is_empty());
        assert_eq!(missing_for("png", "webp", Some(none)), ["imagemagick"]);
        assert_eq!(missing_for("gif", "mp4", Some(none)), ["ffmpeg"]);
        assert!(missing_for("mp4", "gif", Some(none)).is_empty());
    }

    #[test]
    fn names_sizes_and_plurals() {
        assert_eq!(name(r"C:\a b\Отчёт.DOCX"), "Отчёт.DOCX");
        assert_eq!((ext(r"C:\x.y\Отчёт.DOCX"), ext(r"C:\x.y\noext")), ("docx".into(), String::new()));
        let long = format!("{}.tiff", "ə".repeat(90));
        let cut = short(&long, 40);
        assert!(cut.chars().count() <= 40 && cut.ends_with(".tiff") && cut.contains('…'), "{cut}");
        assert_eq!(short("a.png", 40), "a.png");
        assert_eq!([size(12), size(2048), size(3 << 19)], [(0, "12".into()), (1, "2".into()), (2, "1.5".into())]);
        assert_eq!([plural(1, 1), plural(3, 1), plural(5, 1), plural(11, 1), plural(1, 0), plural(4, 0)], [0, 1, 2, 2, 0, 2]);
    }

    #[test]
    fn core_errors_are_translated() {
        assert_eq!(te("That file is gone.", 1), "Файл пропал.");
        assert_eq!(te("Engine timed out after 9 s.", 2), "Proqram 9 saniyə ərzində cavab vermədi.");
        assert_eq!(te("FFmpeg is missing: open the converter and click Install.", 1), "Нет FFmpeg: открой конвертер и нажми «Установить».");
        assert_eq!(te("Pandoc did not install. winget code 5.", 1), "Pandoc не установился. winget code 5.");
        assert_eq!(te("moov atom not found", 1), "moov atom not found");
        assert_eq!(te("That file is gone.", 0), "That file is gone.");
    }
}
