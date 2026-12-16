#!/usr/bin/env python3
"""convert.py: send one file conversion to the right local engine (Windows build).

Based on converting-files by Oskar Austegard (MIT License, (c) 2025 Oskar Austegard),
https://github.com/oaustegard/claude-skills/tree/main/converting-files
Windows changes: engines are found by name or install path (`magick`, not Windows'
own `convert.exe`; `soffice`, not `libreoffice`), LibreOffice runs with its own
profile so it works while the owner has LibreOffice open, and markup -> PDF goes
through LibreOffice when no LaTeX engine is installed.

Usage:
    python convert.py INPUT OUTPUT [--engine ENGINE] [extra engine args...]
    python convert.py --plan INPUT OUTPUT    # show the engine and command, run nothing
    python convert.py --check                # list which engines are installed

Exit codes: 0 ok, 2 no route, 3 engine failed, 4 bad args, 5 engine not installed.
"""
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

DOC_TEXT = {
    "md", "markdown", "rst", "html", "htm", "tex", "latex", "org",
    "rtf", "epub", "textile", "asciidoc", "adoc", "docbook", "man",
    "ipynb", "opml", "mediawiki", "typ", "typst", "csv", "tsv", "txt",
}
DOC_OFFICE = {"docx", "pptx", "xlsx", "odt", "ods", "odp", "doc", "ppt", "xls"}
IMAGE = {"png", "jpg", "jpeg", "gif", "webp", "bmp", "tiff", "tif", "ico",
         "heic", "avif", "ppm", "pgm", "svg"}
AUDIO = {"mp3", "wav", "flac", "ogg", "oga", "aac", "m4a", "opus", "wma"}
VIDEO = {"mp4", "mkv", "webm", "mov", "avi", "gif", "flv", "m4v"}
# pandoc reads these; others in DOC_TEXT (txt, csv, tsv as targets) go elsewhere.
PANDOC_OUT = DOC_TEXT - {"txt", "csv", "tsv"}
PANDOC_OFFICE_OUT = {"docx", "odt", "pptx"}
STANDALONE = {"html", "htm", "rtf", "tex", "latex", "docbook", "man", "opml", "typ", "typst"}
SINGLE_IMAGE = {"png", "jpg", "jpeg", "bmp", "ico", "ppm", "pgm", "avif", "svg"}
MULTI_FRAME = {"gif", "tif", "tiff", "webp", "ico"}
READ_ONLY_IMAGE = {"heic"}  # this ImageMagick build reads HEIC but cannot write it

# No console window per engine when the caller (Mimi) has no console.
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)

PF = os.environ.get("ProgramFiles", r"C:\Program Files")
CANDIDATES = {
    "pandoc": ["pandoc", os.path.join(os.environ.get("LOCALAPPDATA", ""), "Pandoc", "pandoc.exe"),
               os.path.join(PF, "Pandoc", "pandoc.exe")],
    "libreoffice": ["soffice", os.path.join(PF, "LibreOffice", "program", "soffice.exe")],
    "imagemagick": ["magick"],  # never bare `convert`: on Windows that is a disk tool
    "ffmpeg": ["ffmpeg"],
}


def find(engine):
    """Full path of the engine, or None."""
    for c in CANDIDATES[engine]:
        p = shutil.which(c) if not os.path.isabs(c) else (c if os.path.isfile(c) else None)
        if p:
            return p
    if engine == "imagemagick":  # winget does not always update PATH for this session
        for d in sorted(os.listdir(PF), reverse=True) if os.path.isdir(PF) else []:
            exe = os.path.join(PF, d, "magick.exe")
            if d.lower().startswith("imagemagick") and os.path.isfile(exe):
                return exe
    return None


def has_latex():
    return any(shutil.which(x) for x in ("xelatex", "pdflatex", "lualatex", "tectonic"))


def ext(path):
    return os.path.splitext(path)[1].lstrip(".").lower()


def family(e):
    for name, group in (("office", DOC_OFFICE), ("text", DOC_TEXT), ("image", IMAGE),
                        ("audio", AUDIO), ("video", VIDEO)):
        if e in group:
            return name
    return None


def choose(se, de):
    """Return (engine, reason) or (None, reason). 'pandoc+lo' = pandoc to docx, then LibreOffice."""
    sf, df = family(se), family(de)
    if de == "pdf":
        if sf == "office":
            return "libreoffice", "Office to PDF: LibreOffice keeps the layout"
        if sf == "text":
            if has_latex():
                return "pandoc", "markup to PDF: pandoc with LaTeX"
            return "pandoc+lo", "markup to PDF: pandoc to .docx, then LibreOffice (no LaTeX here)"
        if sf == "image":
            return "imagemagick", "image to PDF: ImageMagick"
        return None, f"no PDF route from .{se}"
    if se == "pdf":
        # ponytail: PDF input is not routed (pdf -> docx/png need Ghostscript or a PDF tool).
        # Upgrade: install Ghostscript for pdf -> png via ImageMagick.
        return None, "PDF input is not supported: use the pdf skill or a PDF tool"
    if sf == "office" or df == "office":
        # pandoc writes only docx/odt/pptx and reads only docx/odt/pptx/xlsx; LibreOffice does the rest.
        if sf == "text" and de in PANDOC_OFFICE_OUT and se not in ("csv", "tsv", "txt"):
            return "pandoc", f"markup .{se} to Office .{de}: pandoc"
        if sf == "office" and de in PANDOC_OUT and se in ("docx", "odt", "pptx", "xlsx"):
            return "pandoc", f"Office .{se} to markup: pandoc"
        return "libreoffice", f"Office conversion .{se} -> .{de}: LibreOffice"
    if sf == "text" and df == "text":
        if de in PANDOC_OUT or de == "txt":
            return "pandoc", "markup to markup: pandoc"
        return None, f"no route .{se} -> .{de}"
    if sf == "video" and de in ("gif", "webp"):
        return "ffmpeg", f"video to animated .{de}: ffmpeg"
    if sf == "video" and df == "image":
        return "ffmpeg", f"video frame to .{de}: ffmpeg (first frame unless -ss is given)"
    if sf == "image" and df == "image":
        if de in READ_ONLY_IMAGE:
            return None, f"ImageMagick here cannot write .{de} (read only)"
        return "imagemagick", "image to image: ImageMagick"
    if sf in ("audio", "video", "image") and df in ("audio", "video"):
        return "ffmpeg", f"audio/video .{se} -> .{de}: ffmpeg"
    return None, f"no route .{se} -> .{de}"


def lo_cmd(exe, inp, outdir, target, profile_dir):
    # A private profile per run: it works while the owner has LibreOffice open, and runs in parallel.
    profile = pathlib.Path(profile_dir).as_uri()
    return [exe, f"-env:UserInstallation={profile}", "--headless", "--convert-to", target,
            "--outdir", outdir, inp]


def build_cmd(engine, exe, inp, out, extra):
    de = ext(out)
    if engine == "pandoc":
        # --sandbox: pandoc reads only the input file. An untrusted document cannot pull local
        # files or web addresses (for example ![](C:/secret.txt)) into the output.
        if de == "txt":
            return [exe, "--sandbox", inp, "-t", "plain", "-o", out] + extra
        # Standalone: a full HTML page with charset, a valid RTF/TeX file, not a fragment.
        return [exe, "--sandbox", inp] + (["-s"] if de in STANDALONE else []) + ["-o", out] + extra
    if engine == "imagemagick":
        # A one-image format from an animated GIF / multi-page TIFF: take the first frame only.
        src = inp + "[0]" if de in SINGLE_IMAGE and ext(inp) in MULTI_FRAME else inp
        size = ["-resize", "256x256>"] if de == "ico" and "-resize" not in extra else []
        return [exe, src] + size + extra + [out]
    if engine == "ffmpeg":
        if family(ext(inp)) == "video" and family(de) == "image" and de not in ("gif", "webp") \
                and "-frames:v" not in extra:
            extra = extra + ["-frames:v", "1"]  # one still image, not an image sequence
        if de in ("mp4", "mov", "m4v") and "-pix_fmt" not in extra and "-vf" not in extra:
            # Plays everywhere (browsers, Windows Photos); even size is required by yuv420p.
            extra = ["-pix_fmt", "yuv420p", "-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2"] + extra
        return [exe, "-y", "-hide_banner", "-loglevel", "error", "-i", inp] + extra + [out]
    raise ValueError(engine)


def call(cmd, timeout):
    """Runs an engine. Returns (returncode, stderr); a timeout kills the whole process tree."""
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                         encoding="utf-8", errors="replace", creationflags=NO_WINDOW)
    try:
        _, err = p.communicate(timeout=timeout)
        return p.returncode, err or ""
    except subprocess.TimeoutExpired:
        # soffice.exe starts soffice.bin: kill the tree, or it keeps the profile locked.
        subprocess.run(["taskkill", "/T", "/F", "/PID", str(p.pid)], capture_output=True, creationflags=NO_WINDOW)
        p.communicate()
        return -1, f"engine timed out after {timeout} s"


def run_lo(exe, inp, out):
    """LibreOffice writes <input stem>.<ext> and overwrites what is there: so it writes into a new
    temp folder, and only its own new file is moved to OUTPUT. The owner's files are never touched."""
    with tempfile.TemporaryDirectory(prefix="convert-py-") as tmp:
        outdir, profile = os.path.join(tmp, "out"), os.path.join(tmp, "profile")
        os.makedirs(outdir)
        rc, err = call(lo_cmd(exe, inp, outdir, ext(out), profile), 240)
        produced = os.path.join(outdir, os.path.splitext(os.path.basename(inp))[0] + "." + ext(out))
        if rc != 0 or not os.path.isfile(produced) or os.path.getsize(produced) == 0:
            sys.stderr.write((err or "LibreOffice made no file (no export filter for this pair?)")[-2000:] + "\n")
            return 3
        os.replace(produced, out)
    return 0


def run(engine, inp, out, extra):
    if engine == "pandoc+lo":
        pd, lo = find("pandoc"), find("libreoffice")
        if not pd or not lo:
            sys.stderr.write("needs pandoc and LibreOffice\n")
            return 5
        with tempfile.TemporaryDirectory(prefix="convert-py-") as tmp:
            mid = os.path.join(tmp, os.path.splitext(os.path.basename(out))[0] + ".docx")
            rc, err = call([pd, "--sandbox", inp, "-o", mid] + extra, 120)
            if rc != 0:
                sys.stderr.write(err[-2000:])
                return 3
            return run_lo(lo, mid, out)
    exe = find(engine)
    if not exe:
        sys.stderr.write(f"engine not installed: {engine}\n")
        return 5
    if engine == "libreoffice":
        return run_lo(exe, inp, out)
    started = time.time()
    rc, err = call(build_cmd(engine, exe, inp, out, extra), 600 if engine == "ffmpeg" else 120)
    if rc != 0:
        sys.stderr.write(err[-2000:])
        return 3
    # Only a file written by this run counts: an old file with the same name is not a success.
    fresh = os.path.isfile(out) and os.path.getmtime(out) >= started - 2 and os.path.getsize(out) > 0
    return 0 if fresh else 3


def main(argv):
    if argv == ["--check"]:
        for e in CANDIDATES:
            print(f"{e:12} {find(e) or 'NOT INSTALLED'}")
        print(f"{'latex':12} {'yes' if has_latex() else 'no (markup -> PDF uses LibreOffice)'}")
        return 0
    plan, forced, args, i = False, None, [], 0
    while i < len(argv):
        a = argv[i]
        if a == "--plan":
            plan = True
        elif a == "--engine" and i + 1 < len(argv):
            i += 1
            forced = argv[i]
        else:
            args.append(a)
        i += 1
    if len(args) < 2 or (forced and forced not in CANDIDATES):
        sys.stderr.write(__doc__)
        return 4
    inp, out, extra = args[0], args[1], args[2:]
    if not plan and not os.path.isfile(inp):
        sys.stderr.write(f"input not found: {inp}\n")
        return 4
    if os.path.normcase(os.path.abspath(inp)) == os.path.normcase(os.path.abspath(out)):
        sys.stderr.write("INPUT and OUTPUT are the same file\n")
        return 4
    engine, reason = (forced, "forced via --engine") if forced else choose(ext(inp), ext(out))
    if engine is None:
        sys.stderr.write(f"NO ROUTE: {reason}\n")
        return 2
    if plan:
        exe = find(engine.split("+")[0]) or engine
        print(f"engine: {engine}\nreason: {reason}")
        if engine in ("libreoffice", "pandoc+lo"):
            print("cmd:    LibreOffice headless into a temp folder, then moved to OUTPUT")
        else:
            print("cmd:    " + subprocess.list2cmdline(build_cmd(engine, exe, inp, out, extra)))
        return 0
    os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
    rc = run(engine, inp, out, extra)
    if rc == 0:
        print(f"ok: {out} ({os.path.getsize(out)} bytes) via {engine}")
    return rc


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
