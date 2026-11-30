// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Screen 7, the scene composer (docs/DESIGN-app.md): the page edits a scene spec (`docs/scene.schema.json`) and these commands
//! draw it with the library's `scene`, as `nwn-bake scene` does, so a spec saved here draws the same picture from a script.
//!
//! - `scene_draw`: one spec, to the app's cache folder (named by the spec, so the same spec is not drawn twice).
//! - `scene_pick`, `scene_save`, `scene_load`: a spec as a file, and the blueprints, folders and tables a scene names.
//! - `scene_batch`, `scene_batch_cancel`: one picture for each file of a folder or each row of a CSV, the spec's `"{name}"`,
//!   `"{file}"` and `"{column}"` words filled in for each; one `scene-batch` event a picture.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use nwn_bake::control::Cancel;
use nwn_bake::items::Items;
use nwn_bake::scene::Spec;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::Emitter;
use tauri_plugin_dialog::DialogExt;

use crate::objects::{self, Objects};
use crate::{Shared, lock};

/// The batch going, to stop.
static BATCH: Mutex<Option<Cancel>> = Mutex::new(None);

/// `text` as a spec, checked as `nwn-bake scene` checks it before it opens the game.
fn spec_of(text: &str) -> Result<Spec> {
    let spec: Spec = serde_json::from_str(text).context("not a scene spec (docs/scene.md)")?;
    spec.check()?;
    Ok(spec)
}

/// The picture's file extension: a turntable is an animated WebP, else a PNG.
fn extension(spec: &Spec) -> &'static str {
    if spec.turntable.is_some() { "webp" } else { "png" }
}

/// Draws `spec` to `out` with `spec_file` beside it; what `scene` answers.
fn draw_to(app: &Shared, objects: &Objects, text: &str, spec: &Spec, out: &Path) -> Result<(nwn_bake::scene::Drawn, bool)> {
    let (game, module) = objects::game(app, objects)?;
    let gpu = objects::gpu(objects)?;
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).with_context(|| format!("making {}", d.display()))?;
    }
    std::fs::write(out.with_extension("json"), text).with_context(|| format!("writing {}", out.with_extension("json").display()))?;
    let drawn = nwn_bake::scene::render(&game, &gpu, spec, &Items::game(), out, None)?;
    Ok((drawn, module))
}

/// The `nwn-bake scene` command that draws `spec_file` to `out`.
fn command(app: &Shared, module: bool, spec_file: &str, out: &str) -> String {
    let mut w = vec!["nwn-bake".to_string(), "scene".into(), crate::jobs::word(spec_file), crate::jobs::word(out)];
    w.extend(objects::game_words(app, module));
    w.join(" ")
}

/// Draws the spec `text`: the picture's file (in the cache, beside the spec as `.json`), what `scene` answers, the seconds and
/// the command line.
#[tauri::command]
pub async fn scene_draw(app: tauri::State<'_, Shared>, objects: objects::State<'_>, text: String) -> Result<Value, String> {
    let (app, objects) = (app.inner().clone(), objects.inner().clone());
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let spec = spec_of(&text)?;
        let name = crate::jobs::short_id(text.as_bytes());
        let out = app.cache_dir.join("scenes").join(format!("{name}.{}", extension(&spec)));
        let (drawn, module) = draw_to(&app, &objects, &text, &spec, &out)?;
        let seconds = started.elapsed().as_secs_f64();
        println!("scene {name}: {} objects in {seconds:.2} s", spec.objects.len());
        let cmd = command(&app, module, &out.with_extension("json").display().to_string(), &out.display().to_string());
        Ok::<_, anyhow::Error>(json!({ "file": out, "drawn": drawn, "seconds": seconds, "command": cmd }))
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| format!("{e:#}"))
}

/// A picker: `spec` (a spec to open), `save` (where to save one), `blueprint` (a `.utc`, `.bic` or `.uti`), `folder` or `csv`.
/// None when the person cancels.
#[tauri::command]
pub async fn scene_pick(handle: tauri::AppHandle, what: String, title: String) -> Option<String> {
    let d = handle.dialog().file().set_title(title);
    let picked = match what.as_str() {
        "spec" => d.add_filter("Scene", &["json"]).blocking_pick_file(),
        "save" => d.add_filter("Scene", &["json"]).set_file_name("scene.json").blocking_save_file(),
        "blueprint" => d.add_filter("Blueprint", &["utc", "bic", "uti", "json"]).blocking_pick_file(),
        "csv" => d.add_filter("Table", &["csv"]).blocking_pick_file(),
        _ => d.blocking_pick_folder(),
    };
    picked.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string())
}

/// Saves the spec `text` to `path`, checked first: a spec that would not draw is not saved.
#[tauri::command]
pub fn scene_save(path: String, text: String) -> Result<(), String> {
    spec_of(&text).map_err(|e| format!("{e:#}"))?;
    std::fs::write(path.trim(), text).map_err(|e| format!("writing {path}: {e}"))
}

/// The spec at `path`, checked.
#[tauri::command]
pub fn scene_load(path: String) -> Result<String, String> {
    let text = std::fs::read_to_string(path.trim()).map_err(|e| format!("reading {path}: {e}"))?;
    spec_of(&text).map_err(|e| format!("{path}: {e:#}"))?;
    Ok(text)
}

/// A picture of a batch drawn, or why not.
#[derive(Clone, Serialize)]
struct Done {
    run: u64,
    name: String,
    file: Option<PathBuf>,
    /// A copy of the picture in the cache, which the page may show (it reads only the cache folder).
    preview: Option<PathBuf>,
    error: Option<String>,
    done: usize,
    total: usize,
    seconds: Option<f64>,
}

/// The words to fill in, one set a picture: a folder's files (`{name}`, the file's name without its extension; `{file}`, its
/// path), or a CSV's rows (`{column}` for each column its first line names; `{name}` the first column's when no column is named
/// so). Each picture's name is its `{name}`.
fn rows(from: &Path) -> Result<Vec<Vec<(String, String)>>> {
    let mut out = Vec::new();
    if from.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(from)
            .with_context(|| format!("reading {}", from.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file())
            .collect();
        files.sort();
        for f in files {
            let name = f.file_name().and_then(|n| n.to_str()).map_or_else(String::new, |n| n.split('.').next().unwrap_or(n).to_string());
            out.push(vec![("name".into(), name), ("file".into(), f.display().to_string())]);
        }
        return Ok(out);
    }
    let text = std::fs::read_to_string(from).with_context(|| format!("reading {}", from.display()))?;
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let head: Vec<String> = lines.next().context("the table is empty")?.split(',').map(|c| c.trim().to_string()).collect();
    for line in lines {
        let cells: Vec<String> = line.split(',').map(|c| c.trim().trim_matches('"').to_string()).collect();
        let mut row: Vec<(String, String)> = head.iter().cloned().zip(cells.iter().cloned()).collect();
        if !head.iter().any(|h| h == "name") {
            row.push(("name".into(), cells.first().cloned().unwrap_or_default()));
        }
        out.push(row);
    }
    Ok(out)
}

/// `text` with each `{word}` of `row` filled in, the value written as in a JSON string (a path's backslashes kept). A word that
/// is a whole string and whose value is a number becomes that number, so the spec stays JSON while it is edited:
/// `"placeable": "{row}"` is `"placeable": 12`, `"creature": "{file}"` a path.
fn fill(text: &str, row: &[(String, String)]) -> String {
    let mut t = text.to_string();
    for (k, v) in row {
        let word = format!("{{{k}}}");
        if v.parse::<f64>().is_ok_and(f64::is_finite) {
            t = t.replace(&format!("\"{word}\""), v);
        }
        let quoted = serde_json::to_string(v).unwrap_or_default();
        t = t.replace(&word, &quoted[1..quoted.len() - 1]);
    }
    t
}

/// A file name for a picture: letters, digits, `_`, `-` and `.` only.
fn file_name(name: &str, i: usize) -> String {
    let n: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect();
    if n.trim_matches(['_', '.']).is_empty() { format!("{i:04}") } else { n }
}

/// Starts a batch: the spec `text` drawn once for each file of the folder or row of the CSV `from` into `out` (`<name>.png`,
/// with its filled-in spec as `<name>.json`). Stops the batch before it. Answers the run's number, the pictures it has and the
/// command for one.
#[tauri::command]
pub fn scene_batch(
    app: tauri::State<'_, Shared>,
    objects: objects::State<'_>,
    text: String,
    from: String,
    out: String,
) -> Result<Value, String> {
    let (app, objects) = (app.inner().clone(), objects.inner().clone());
    let (from, out) = (PathBuf::from(from.trim()), PathBuf::from(out.trim()));
    let rows = rows(&from).map_err(|e| format!("{e:#}"))?;
    ensure_words(&text, &rows).map_err(|e| format!("{e:#}"))?;
    let cancel = Cancel::new();
    if let Some(old) = lock(&BATCH).replace(cancel.clone()) {
        old.cancel();
    }
    let run = app.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let total = rows.len();
    let module = lock(&app.module).is_some();
    let cmd = command(&app, module, &out.join("<name>.json").display().to_string(), &out.join("<name>.png").display().to_string());
    let handle = std::thread::Builder::new().name(format!("scene batch {run}"));
    handle
        .spawn(move || {
            let started = Instant::now();
            let mut preview: Option<PathBuf> = None;
            for (i, row) in rows.iter().enumerate() {
                if cancel.is_cancelled() {
                    break;
                }
                let name = file_name(row.iter().find(|(k, _)| k == "name").map_or("", |(_, v)| v.as_str()), i + 1);
                let one = Instant::now();
                let filled = fill(&text, row);
                let result = spec_of(&filled).and_then(|spec| {
                    let file = out.join(format!("{name}.{}", extension(&spec)));
                    draw_to(&app, &objects, &filled, &spec, &file).map(|_| file)
                });
                let (file, error) = match result {
                    Ok(f) => (Some(f), None),
                    Err(e) => (None, Some(format!("{e:#}"))),
                };
                let seconds = Some(one.elapsed().as_secs_f64());
                if let Some(old) = preview.take() {
                    let _ = std::fs::remove_file(old);
                }
                preview = file.as_ref().and_then(|f| {
                    let p = app.cache_dir.join("scenes").join(format!("batch-{run}-{i}.{}", f.extension()?.to_str()?));
                    std::fs::copy(f, &p).ok().map(|_| p)
                });
                let _ =
                    app.handle.emit("scene-batch", Done { run, name, file, preview: preview.clone(), error, done: i + 1, total, seconds });
            }
            println!("scene batch {run}: {total} pictures in {:.1} s", started.elapsed().as_secs_f64());
        })
        .map_err(|e| e.to_string())?;
    Ok(json!({ "run": run, "total": total, "command": cmd }))
}

/// Every `{word}` of `text` that `rows` fills in: a batch of a table with no such column would draw the same picture each time.
fn ensure_words(text: &str, rows: &[Vec<(String, String)>]) -> Result<()> {
    ensure!(!rows.is_empty(), "nothing to draw: the folder has no files, or the table no rows");
    let words: Vec<&str> = rows[0].iter().map(|(k, _)| k.as_str()).collect();
    ensure!(
        words.iter().any(|w| text.contains(&format!("{{{w}}}"))),
        "the spec names none of {}",
        words.iter().map(|w| format!("{{{w}}}")).collect::<Vec<_>>().join(", ")
    );
    Ok(())
}

/// Stops the batch going after the picture being drawn.
#[tauri::command]
pub fn scene_batch_cancel() -> bool {
    lock(&BATCH).take().map(|c| c.cancel()).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_filled_in_as_json() {
        let row = vec![("name".to_string(), "a".to_string()), ("file".to_string(), r"C:\x\a.utc".to_string()), ("row".into(), "12".into())];
        assert_eq!(fill(r#"{"creature": "{file}", "placeable": "{row}"}"#, &row), r#"{"creature": "C:\\x\\a.utc", "placeable": 12}"#);
        assert_eq!(fill(r#"{"model": "plc_{name}"}"#, &row), r#"{"model": "plc_a"}"#);
    }

    #[test]
    fn a_table_names_its_pictures() {
        let dir = std::env::temp_dir().join(format!("nwn-bake-app-batch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("t.csv");
        std::fs::write(&csv, "row,colour\n12,#ff0000\n\n13,#00ff00\n").unwrap();
        let r = rows(&csv).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(r[1], vec![("row".into(), "13".into()), ("colour".into(), "#00ff00".into()), ("name".into(), "13".into())]);
        assert!(ensure_words("{\"placeable\": {row}}", &r).is_ok());
        assert!(ensure_words("{\"placeable\": 1}", &r).is_err());
        assert_eq!(file_name("a/b", 1), "a_b");
        assert_eq!(file_name("", 3), "0003");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
