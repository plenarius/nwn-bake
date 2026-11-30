// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri's build step. The app's commands are the functions marked `#[tauri::command]` in `src/`, found here, so a screen's
//! module adds its own with no list to edit: this writes the list `generate_handler!` takes (`commands.rs` in `OUT_DIR`, which
//! main.rs includes) and gives Tauri the names, which makes each one's permission. Only the app's own page has them, through a
//! file in `capabilities/` (`default.json`, or the screen's own); a command no file allows is an error here, not in the window.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Every `#[tauri::command]` in `dir` and its folders, as its path from the crate's root (`status`, `objects::assets_index`).
fn commands(dir: &Path, module: &[String], found: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).expect("app/src").map(|e| e.expect("app/src").path()).collect();
    entries.sort();
    for path in entries {
        let stem = path.file_stem().and_then(|s| s.to_str()).expect("a source file's name").to_string();
        if path.is_dir() {
            commands(&path, &[module, &[stem]].concat(), found);
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let at = if module.is_empty() && stem == "main" { Vec::new() } else { [module, &[stem]].concat() };
        let text = std::fs::read_to_string(&path).expect("a source file");
        let mut marked = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with("#[tauri::command") {
                marked = true;
            } else if marked && !line.starts_with('#') && !line.starts_with("//") {
                let name = line
                    .split_once("fn ")
                    .and_then(|(_, rest)| rest.split(|c: char| !c.is_alphanumeric() && c != '_').next())
                    .unwrap_or_else(|| panic!("{}: #[tauri::command] on something not a function: {line}", path.display()));
                found.push([at.as_slice(), &[name.to_string()]].concat().join("::"));
                marked = false;
            }
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=capabilities");
    let mut found = Vec::new();
    commands(Path::new("src"), &[], &mut found);
    // (Tauri keeps the names for the build: `'static`.)
    let names: Vec<&'static str> =
        found.iter().map(|c| &*Box::leak(c.rsplit("::").next().expect("a name").to_string().into_boxed_str())).collect();
    for (i, n) in names.iter().enumerate() {
        assert!(!names[..i].contains(n), "two commands are called {n}: Tauri names a command by its function's name alone");
    }

    // Each command allowed by a file in capabilities/.
    let mut allowed = String::new();
    for e in std::fs::read_dir("capabilities").expect("app/capabilities") {
        let path = e.expect("app/capabilities").path();
        if path.extension().is_some_and(|x| x == "json") {
            allowed += &std::fs::read_to_string(&path).expect("a capability file");
        }
    }
    let missing: Vec<&&str> = names.iter().filter(|n| !allowed.contains(&format!("\"allow-{}\"", n.replace('_', "-")))).collect();
    assert!(
        missing.is_empty(),
        "no file in app/capabilities/ allows {missing:?}: add \"allow-<name>\" (with - for _) to the screen's capability file"
    );

    let mut list = String::from("tauri::generate_handler![\n");
    for c in &found {
        writeln!(list, "    {c},").expect("a string");
    }
    list += "]\n";
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR")).join("commands.rs");
    std::fs::write(out, list).expect("OUT_DIR/commands.rs");

    let manifest = tauri_build::AppManifest::new().commands(Box::leak(names.into_boxed_slice()));
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest)).expect("tauri's build step");
}
