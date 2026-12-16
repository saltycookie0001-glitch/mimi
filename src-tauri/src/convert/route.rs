//! Routing for the file converter: which engine converts a file, and with which arguments.
//!
//! Ported from converting-files/convert.py by Oskar Austegard (MIT License, (c) 2025 Oskar
//! Austegard), https://github.com/oaustegard/claude-skills/tree/main/converting-files
//! (see src-tauri/converter/LICENSE). Windows changes: engines are found by name or install
//! path (`magick`, not Windows' own `convert.exe`; `soffice`), LibreOffice runs with its own
//! profile, and markup -> PDF goes through LibreOffice when no LaTeX engine is installed.
//! Mimi has no Python: this file replaces convert.py's choose() and build_cmd().

use std::ffi::OsString;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Pandoc,
    /// Pandoc to a temporary .docx, then LibreOffice to the target.
    PandocLo,
    Libreoffice,
    Imagemagick,
    Ffmpeg,
}

impl Engine {
    /// The names (as in convert_setup::PKG) of the tools this route needs.
    pub fn tools(self) -> &'static [&'static str] {
        match self {
            Engine::Pandoc => &["pandoc"],
            Engine::PandocLo => &["pandoc", "libreoffice"],
            Engine::Libreoffice => &["libreoffice"],
            Engine::Imagemagick => &["imagemagick"],
            Engine::Ffmpeg => &["ffmpeg"],
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Family {
    Office,
    Text,
    Image,
    Audio,
    Video,
}

const DOC_TEXT: &[&str] = &[
    "md", "markdown", "rst", "html", "htm", "tex", "latex", "org", "rtf", "epub", "textile", "asciidoc", "adoc", "docbook", "man",
    "ipynb", "opml", "mediawiki", "typ", "typst", "csv", "tsv", "txt",
];
const DOC_OFFICE: &[&str] = &["docx", "pptx", "xlsx", "odt", "ods", "odp", "doc", "ppt", "xls"];
const IMAGE: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "tiff", "tif", "ico", "heic", "avif", "ppm", "pgm", "svg"];
const AUDIO: &[&str] = &["mp3", "wav", "flac", "ogg", "oga", "aac", "m4a", "opus", "wma"];
const VIDEO: &[&str] = &["mp4", "mkv", "webm", "mov", "avi", "gif", "flv", "m4v"];
const PANDOC_OFFICE_OUT: &[&str] = &["docx", "odt", "pptx"];
const STANDALONE: &[&str] = &["html", "htm", "rtf", "tex", "latex", "docbook", "man", "opml", "typ", "typst"];
const SINGLE_IMAGE: &[&str] = &["png", "jpg", "jpeg", "bmp", "ico", "ppm", "pgm", "avif", "svg"];
const MULTI_FRAME: &[&str] = &["gif", "tif", "tiff", "webp", "ico"];
/// This ImageMagick build reads HEIC but cannot write it.
const READ_ONLY_IMAGE: &[&str] = &["heic"];

/// Pandoc reads these; txt, csv and tsv as targets go elsewhere.
fn pandoc_out(e: &str) -> bool {
    DOC_TEXT.contains(&e) && !matches!(e, "txt" | "csv" | "tsv")
}

/// Lower-case extension without the dot ("" when none).
pub fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn family(e: &str) -> Option<Family> {
    // Same order as convert.py: "gif" is an image, never a video.
    [(DOC_OFFICE, Family::Office), (DOC_TEXT, Family::Text), (IMAGE, Family::Image), (AUDIO, Family::Audio), (VIDEO, Family::Video)]
        .into_iter()
        .find(|(set, _)| set.contains(&e))
        .map(|(_, f)| f)
}

/// The engine for source extension `se` to target extension `de`, or why there is no route.
/// `latex`: a LaTeX engine is installed (markup -> PDF then goes through Pandoc alone).
pub fn choose(se: &str, de: &str, latex: bool) -> Result<Engine, String> {
    use Family::{Audio, Image, Office, Text, Video};
    let (sf, df) = (family(se), family(de));
    if de == "pdf" {
        return match sf {
            Some(Office) => Ok(Engine::Libreoffice), // keeps the layout
            Some(Text) => Ok(if latex { Engine::Pandoc } else { Engine::PandocLo }),
            Some(Image) => Ok(Engine::Imagemagick),
            _ => Err(format!("no PDF route from .{se}")),
        };
    }
    if se == "pdf" {
        // ponytail: PDF input is not routed (pdf -> docx/png need Ghostscript or a PDF tool).
        return Err("PDF input is not supported".into());
    }
    if sf == Some(Office) || df == Some(Office) {
        // Pandoc writes only docx/odt/pptx and reads only docx/odt/pptx/xlsx; LibreOffice does the rest.
        if sf == Some(Text) && PANDOC_OFFICE_OUT.contains(&de) && !matches!(se, "csv" | "tsv" | "txt") {
            return Ok(Engine::Pandoc);
        }
        if sf == Some(Office) && pandoc_out(de) && matches!(se, "docx" | "odt" | "pptx" | "xlsx") {
            return Ok(Engine::Pandoc);
        }
        return Ok(Engine::Libreoffice);
    }
    if sf == Some(Text) && df == Some(Text) {
        return if pandoc_out(de) || de == "txt" { Ok(Engine::Pandoc) } else { Err(format!("no route .{se} -> .{de}")) };
    }
    if sf == Some(Video) && (matches!(de, "gif" | "webp") || df == Some(Image)) {
        return Ok(Engine::Ffmpeg);
    }
    if sf == Some(Image) && df == Some(Image) {
        return if READ_ONLY_IMAGE.contains(&de) { Err(format!("cannot write .{de} (read only)")) } else { Ok(Engine::Imagemagick) };
    }
    if matches!(sf, Some(Audio | Video | Image)) && matches!(df, Some(Audio | Video)) {
        return Ok(Engine::Ffmpeg);
    }
    Err(format!("no route .{se} -> .{de}"))
}

fn os(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

/// ImageMagick's coder name for a picture extension (None: let ImageMagick decide, as before).
fn coder(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "png" => "png",
        "jpg" | "jpeg" => "jpeg",
        "gif" => "gif",
        "webp" => "webp",
        "tif" | "tiff" => "tiff",
        "bmp" => "bmp",
        "ico" => "ico",
        "heic" => "heic",
        "avif" => "avif",
        "svg" => "svg",
        "ppm" => "ppm",
        "pgm" => "pgm",
        "psd" => "psd",
        _ => return None,
    })
}

/// The command line for Pandoc, ImageMagick or FFmpeg (the engines that write OUTPUT themselves).
/// Paths go in as separate arguments: never through a shell string. None for the LibreOffice routes.
pub fn build_cmd(engine: Engine, exe: &Path, inp: &Path, out: &Path) -> Option<Vec<OsString>> {
    let (se, de) = (ext(inp), ext(out));
    let mut c = vec![exe.as_os_str().to_owned()];
    match engine {
        Engine::Pandoc => {
            // --sandbox: Pandoc reads only the input file. An untrusted document cannot pull local
            // files or web addresses (for example ![](C:/secret.txt)) into the output.
            c.extend(os(&["--sandbox"]));
            c.push(inp.into());
            if de == "txt" {
                c.extend(os(&["-t", "plain"]));
            } else if STANDALONE.contains(&de.as_str()) {
                c.extend(os(&["-s"])); // a full HTML page / valid RTF or TeX file, not a fragment
            }
            c.extend(os(&["-o"]));
            c.push(out.into());
        }
        Engine::Imagemagick => {
            // An explicit coder from the extension (for example "png:in.png"): ImageMagick must not sniff the
            // content and switch to a script format (MVG, MSL) for a file with a picture name.
            let mut src = OsString::from(coder(&se).map_or(String::new(), |c| format!("{c}:")));
            src.push(inp);
            // A one-image format from an animated GIF / multi-page TIFF: the first frame only.
            if SINGLE_IMAGE.contains(&de.as_str()) && MULTI_FRAME.contains(&se.as_str()) {
                src.push("[0]");
            }
            c.push(src);
            if de == "ico" {
                c.extend(os(&["-resize", "256x256>"]));
            }
            c.push(out.into());
        }
        Engine::Ffmpeg => {
            c.extend(os(&["-y", "-hide_banner", "-loglevel", "error", "-i"]));
            c.push(inp.into());
            if family(&se) == Some(Family::Video) && family(&de) == Some(Family::Image) && !matches!(de.as_str(), "gif" | "webp") {
                c.extend(os(&["-frames:v", "1"])); // one still image, not an image sequence
            }
            if matches!(de.as_str(), "mp4" | "mov" | "m4v") {
                // Plays everywhere (browsers, Windows Photos); an even size is required by yuv420p.
                c.extend(os(&["-pix_fmt", "yuv420p", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2"]));
            }
            c.push(out.into());
        }
        Engine::Libreoffice | Engine::PandocLo => return None,
    }
    Some(c)
}

/// LibreOffice headless. A private profile per run: it works while the user has LibreOffice open.
pub fn lo_cmd(exe: &Path, inp: &Path, outdir: &Path, target: &str, profile_uri: &str) -> Vec<OsString> {
    let mut c = vec![exe.as_os_str().to_owned(), format!("-env:UserInstallation={profile_uri}").into()];
    c.extend(os(&["--headless", "--convert-to", target, "--outdir"]));
    c.push(outdir.into());
    c.push(inp.into());
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: Option<Vec<OsString>>) -> Vec<String> {
        v.unwrap().iter().map(|a| a.to_string_lossy().into_owned()).collect()
    }
    fn p(s: &str) -> &Path {
        Path::new(s)
    }

    #[test]
    fn routes_one_pair_per_engine() {
        assert_eq!(choose("md", "docx", false), Ok(Engine::Pandoc));
        assert_eq!(choose("docx", "pdf", false), Ok(Engine::Libreoffice));
        assert_eq!(choose("png", "ico", false), Ok(Engine::Imagemagick));
        assert_eq!(choose("mov", "mp4", false), Ok(Engine::Ffmpeg));
    }

    #[test]
    fn routes_follow_convert_py() {
        assert_eq!(choose("md", "pdf", false), Ok(Engine::PandocLo));
        assert_eq!(choose("md", "pdf", true), Ok(Engine::Pandoc));
        assert_eq!(choose("png", "pdf", false), Ok(Engine::Imagemagick));
        assert_eq!(choose("xlsx", "md", false), Ok(Engine::Pandoc));
        assert_eq!(choose("ods", "csv", false), Ok(Engine::Libreoffice));
        assert_eq!(choose("csv", "xlsx", false), Ok(Engine::Libreoffice));
        assert_eq!(choose("docx", "txt", false), Ok(Engine::Libreoffice));
        assert_eq!(choose("html", "txt", false), Ok(Engine::Pandoc));
        assert_eq!(choose("mp4", "gif", false), Ok(Engine::Ffmpeg));
        assert_eq!(choose("mp4", "png", false), Ok(Engine::Ffmpeg));
        assert_eq!(choose("gif", "png", false), Ok(Engine::Imagemagick)); // gif is an image first
        assert_eq!(choose("gif", "mp4", false), Ok(Engine::Ffmpeg));
        assert_eq!(choose("wav", "mp3", false), Ok(Engine::Ffmpeg));
        assert_eq!(choose("png", "mp4", false), Ok(Engine::Ffmpeg));
    }

    #[test]
    fn no_route() {
        assert!(choose("pdf", "docx", false).is_err());
        assert!(choose("pdf", "pdf", false).is_err());
        assert!(choose("mp3", "pdf", false).is_err());
        assert!(choose("png", "heic", false).is_err());
        assert!(choose("csv", "tsv", false).is_err());
        assert!(choose("mp3", "png", false).is_err());
        assert!(choose("exe", "png", false).is_err());
    }

    #[test]
    fn pandoc_md_to_docx() {
        let c = args(build_cmd(Engine::Pandoc, p("pandoc.exe"), p(r"C:\a b\n.md"), p(r"C:\a b\n.docx")));
        assert_eq!(c, ["pandoc.exe", "--sandbox", r"C:\a b\n.md", "-o", r"C:\a b\n.docx"]);
        let c = args(build_cmd(Engine::Pandoc, p("pandoc.exe"), p("n.md"), p("n.html")));
        assert_eq!(c, ["pandoc.exe", "--sandbox", "n.md", "-s", "-o", "n.html"]);
        let c = args(build_cmd(Engine::Pandoc, p("pandoc.exe"), p("n.html"), p("n.txt")));
        assert_eq!(c, ["pandoc.exe", "--sandbox", "n.html", "-t", "plain", "-o", "n.txt"]);
    }

    #[test]
    fn libreoffice_docx_to_pdf() {
        assert!(build_cmd(Engine::Libreoffice, p("soffice.exe"), p("n.docx"), p("n.pdf")).is_none());
        let c = args(Some(lo_cmd(p("soffice.exe"), p("n.docx"), p("out"), "pdf", "file:///C:/t/profile")));
        assert_eq!(c, ["soffice.exe", "-env:UserInstallation=file:///C:/t/profile", "--headless", "--convert-to", "pdf", "--outdir", "out", "n.docx"]);
    }

    #[test]
    fn imagemagick_png_to_ico() {
        let c = args(build_cmd(Engine::Imagemagick, p("magick.exe"), p("n.png"), p("n.ico")));
        assert_eq!(c, ["magick.exe", "png:n.png", "-resize", "256x256>", "n.ico"]);
        let c = args(build_cmd(Engine::Imagemagick, p("magick.exe"), p("n.gif"), p("n.png")));
        assert_eq!(c, ["magick.exe", "gif:n.gif[0]", "n.png"]); // first frame only
        let c = args(build_cmd(Engine::Imagemagick, p("magick.exe"), p("n.gif"), p("n.webp")));
        assert_eq!(c, ["magick.exe", "gif:n.gif", "n.webp"]); // animation kept
        let c = args(build_cmd(Engine::Imagemagick, p("magick.exe"), p("n.jpg"), p("n.png")));
        assert_eq!(c, ["magick.exe", "jpeg:n.jpg", "n.png"]); // the name decides the coder, not the content
        let c = args(build_cmd(Engine::Imagemagick, p("magick.exe"), p("n.heic"), p("n.jpg")));
        assert_eq!(c, ["magick.exe", "heic:n.heic", "n.jpg"]);
    }

    #[test]
    fn ffmpeg_mov_to_mp4() {
        let c = args(build_cmd(Engine::Ffmpeg, p("ffmpeg.exe"), p("n.mov"), p("n.mp4")));
        assert_eq!(
            c,
            ["ffmpeg.exe", "-y", "-hide_banner", "-loglevel", "error", "-i", "n.mov", "-pix_fmt", "yuv420p", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2", "n.mp4"]
        );
        let c = args(build_cmd(Engine::Ffmpeg, p("ffmpeg.exe"), p("n.mp4"), p("n.png")));
        assert_eq!(c, ["ffmpeg.exe", "-y", "-hide_banner", "-loglevel", "error", "-i", "n.mp4", "-frames:v", "1", "n.png"]);
        let c = args(build_cmd(Engine::Ffmpeg, p("ffmpeg.exe"), p("n.mp4"), p("n.gif")));
        assert_eq!(c, ["ffmpeg.exe", "-y", "-hide_banner", "-loglevel", "error", "-i", "n.mp4", "n.gif"]);
    }
}
