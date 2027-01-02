//! panels.list makes the page switch (pages.slint) and the Rust panel table (pages.rs), both in OUT_DIR.

use std::fmt::Write;
use std::path::{Path, PathBuf};

fn main() {
    let dir = |name| PathBuf::from(std::env::var_os(name).expect(name));
    let (root, out) = (dir("CARGO_MANIFEST_DIR"), dir("OUT_DIR"));
    let list = std::fs::read_to_string(root.join("panels.list")).expect("panels.list");
    println!("cargo:rerun-if-changed=panels.list");

    let (mut imports, mut exports, mut cases, mut mods, mut table) = (String::new(), Vec::new(), String::new(), String::new(), String::new());
    // The names by row: app.slint finds the section row of the page that shows.
    let mut names = String::new();
    let mut tallest = 0.0f32;
    let lines = list.lines().map(|l| l.split('#').next().unwrap_or_default().split_whitespace().collect::<Vec<_>>());
    for (i, line) in lines.filter(|f| !f.is_empty()).enumerate() {
        let (name, w, h, parent) = match line[..] {
            [name, w, h] => (name, w, h, "None".to_owned()),
            [name, w, h, parent] => (name, w, h, format!("Some({parent:?})")),
            _ => panic!("panels.list: name width height [parent], not {line:?}"),
        };
        let size = |v: &str| v.parse::<f32>().expect("panels.list: a size in px");
        let (w, h) = (size(w), size(h));
        tallest = tallest.max(h);
        let _ = write!(names, "{name:?}, ");
        // "focus-timer" is the component FocusTimer and the module focus_timer.
        let component: String = name.split('-').map(|p| p[..1].to_uppercase() + &p[1..]).collect();
        let module = name.replace('-', "_");
        let source = root.join("src/panels").join(format!("{module}.rs"));
        let _ = writeln!(imports, "import {{ {component}, {component}Data }} from \"panels/{name}.slint\";");
        exports.push(format!("{component}Data"));
        // `kept`: a page that a ring set aside stays alive, unseen, with what was typed into it.
        let _ = writeln!(cases, "    if root.page == {i} || root.kept == {i}: {component} {{ x: {}px; y: 0px; visible: root.page == {i}; }}", (470.0 - w) / 2.0);
        let _ = writeln!(mods, "#[path = {:?}]\npub mod {module};", source.display().to_string());
        let _ = writeln!(table, "    Entry {{ name: {name:?}, w: {w:?}, h: {h:?}, parent: {parent}, def: &{module}::DEF }},");
    }
    let head = "// Made by build.rs from panels.list.";
    let pages = format!(
        "{head}\n{imports}export global PanelSizes {{\n    out property <length> tallest: {tallest}px;\n    out property <[string]> names: [{names}];\n}}\nexport component Pages inherits Rectangle {{\n    in property <int> page;\n    in property <int> kept: -1;\n{cases}}}\n"
    );
    put(&out.join("pages.slint"), &pages);
    // Apart from pages.slint, so that the app can re-export the globals without the components.
    put(&out.join("data.slint"), &format!("{head}\n{imports}export {{ {} }}\n", exports.join(", ")));
    put(&out.join("pages.rs"), &format!("{mods}\npub static PANELS: &[Entry] = &[\n{table}];\n"));

    // Fonts go into the exe: nothing is read from disk at run time.
    let config = slint_build::CompilerConfiguration::new().embed_resources(slint_build::EmbedResourcesKind::EmbedFiles).with_include_paths(vec![out, root.join("ui")]);
    slint_build::compile_with_config("ui/app.slint", config).expect("ui/app.slint");
}

/// Writes only a change, so that an unchanged file does not start a new build.
fn put(path: &Path, text: &str) {
    if std::fs::read_to_string(path).ok().as_deref() != Some(text) {
        std::fs::write(path, text).expect("OUT_DIR");
    }
}
