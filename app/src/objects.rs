// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Screen 8, Assets (docs/DESIGN-app.md): every `placeables.2da` row with its size, footprint, light and particles, its textures
//! and PLT palettes, the game's item icons, and a picture of each row drawn in the background. What screen 7 ([`mod@crate::scene`])
//! shares with it: the game the objects come from and the GPU they are drawn on.
//!
//! The game is the open module's (its haks), or with no module open the game alone, opened once. The pictures go in the app's
//! cache folder, named by the row's art fingerprint ([`nwn_bake::PlaceableInfo::art`]), so a row is drawn again only when its
//! files change.
//!
//! - `assets_index`: the rows ([`nwn_bake::placeables_index`]) and the command that writes the same list.
//! - `assets_textures`: a row's textures ([`nwn_bake::model_textures`]); `assets_texture`: one as a PNG (a PLT as its layers).
//! - `assets_palettes`: the PLT palettes as PNGs; `assets_icons`: the item icons the game has (`resources`).
//! - `assets_thumbs`, `assets_thumbs_cancel`: pictures of rows, one `asset-thumb` event each.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result};
use nwn_bake::control::Cancel;
use nwn_bake::creature::Gpu;
use nwn_bake::game::{Game, GameOptions, Haks, Tlk};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::Emitter;

use crate::{Shared, lock, settings};

/// What screens 7 and 8 keep between commands.
#[derive(Default)]
pub struct Objects {
    /// The game alone, for when no module is open.
    plain: Mutex<Option<Arc<Game>>>,
    /// The rows of the game last listed, by that game.
    index: Mutex<Option<(usize, Arc<Vec<nwn_bake::PlaceableInfo>>)>>,
    gpu: Mutex<Option<Arc<Gpu>>>,
    /// The picture run going, to stop.
    thumbs: Mutex<Option<Cancel>>,
}

pub type State<'a> = tauri::State<'a, Arc<Objects>>;

/// The state of screens 7 and 8, beside the app's.
pub fn setup(app: &tauri::App) {
    tauri::Manager::manage(app, Arc::new(Objects::default()));
}

/// The game objects come from: the open module's, else the game alone. True when it is the module's.
pub fn game(app: &Shared, objects: &Objects) -> Result<(Arc<Game>, bool)> {
    if let Some(m) = lock(&app.module).as_ref() {
        return Ok((m.game.clone(), true));
    }
    let mut plain = lock(&objects.plain);
    if let Some(g) = plain.as_ref() {
        return Ok((g.clone(), false));
    }
    let s = lock(&app.settings).clone();
    let found = settings::find_game(&s);
    let Some(root) = found.root else {
        anyhow::bail!("{}", found.problem.unwrap_or_else(|| "the game's folder isn't known: choose it first".into()));
    };
    let started = Instant::now();
    let g = Arc::new(nwn_bake::game::open_in(
        &GameOptions { root: Some(root), user: s.user.clone(), haks: Haks::List(Vec::new()), tlk: Tlk::given_or_module(None, None) },
        &app.budget,
    )?);
    println!("opened the game for objects in {:.2} s", started.elapsed().as_secs_f64());
    *plain = Some(g.clone());
    Ok((g, false))
}

/// The GPU, or Mesa's software adapter, made once.
pub fn gpu(objects: &Objects) -> Result<Arc<Gpu>> {
    let mut g = lock(&objects.gpu);
    if let Some(g) = g.as_ref() {
        return Ok(g.clone());
    }
    let made = Arc::new(nwn_bake::creature::gpu().context("no GPU, and no software adapter (Mesa lavapipe) either")?);
    *g = Some(made.clone());
    Ok(made)
}

/// `--root` and `--user` as a command line gives them, and `--module` when the game is the module's.
pub fn game_words(app: &Shared, module: bool) -> Vec<String> {
    let s = lock(&app.settings).clone();
    let found = settings::find_game(&s);
    let mut w = Vec::new();
    if module && let Some(m) = lock(&app.module).as_ref() {
        w.extend(["--module".into(), crate::jobs::word(&m.path.display().to_string())]);
    }
    if found.by != Some("search")
        && let Some(r) = &found.root
    {
        w.extend(["--root".into(), crate::jobs::word(&r.display().to_string())]);
    }
    if let Some(u) = &s.user {
        w.extend(["--user".into(), crate::jobs::word(&u.display().to_string())]);
    }
    w
}

fn index(app: &Shared, objects: &Objects) -> Result<(Arc<Game>, bool, Arc<Vec<nwn_bake::PlaceableInfo>>)> {
    let (game, module) = game(app, objects)?;
    let key = Arc::as_ptr(&game) as usize;
    if let Some((k, rows)) = lock(&objects.index).as_ref()
        && *k == key
    {
        return Ok((game, module, rows.clone()));
    }
    let started = Instant::now();
    let rows = Arc::new(nwn_bake::placeables_index(&game)?);
    println!("placeables: {} rows in {:.2} s", rows.len(), started.elapsed().as_secs_f64());
    *lock(&objects.index) = Some((key, rows.clone()));
    Ok((game, module, rows))
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f().map_err(|e| format!("{e:#}"))).await.map_err(|e| e.to_string())?
}

/// Every `placeables.2da` row with a model, described; whether the game is the module's; the command that writes the same list.
#[tauri::command]
pub async fn assets_index(app: tauri::State<'_, Shared>, objects: State<'_>) -> Result<Value, String> {
    let (app, objects) = (app.inner().clone(), objects.inner().clone());
    blocking(move || {
        let (_, module, rows) = index(&app, &objects)?;
        let mut w = vec!["nwn-bake".to_string(), "placeables".into(), "placeables.json".into()];
        w.extend(game_words(&app, module));
        Ok(json!({ "module": module, "placeables": *rows, "command": w.join(" ") }))
    })
    .await
}

/// The textures row `row`'s model draws with, most used first.
#[tauri::command]
pub async fn assets_textures(app: tauri::State<'_, Shared>, objects: State<'_>, row: usize) -> Result<Value, String> {
    let (app, objects) = (app.inner().clone(), objects.inner().clone());
    blocking(move || {
        let (game, module) = game(&app, &objects)?;
        let model = nwn_bake::placeable_model(&game, row)?;
        let mut w = vec!["nwn-bake".to_string(), "textures".into(), row.to_string()];
        w.extend(game_words(&app, module));
        Ok(json!({ "model": model, "textures": nwn_bake::model_textures(&game, &model)?, "command": w.join(" ") }))
    })
    .await
}

/// A file name for `name`: letters, digits, `_` and `-` only.
fn safe(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '_' }).collect()
}

/// Where screen 8 keeps what it draws, for the game in use (the module's own haks make its own folder).
fn folder(app: &Shared, module: bool, what: &str) -> PathBuf {
    let of = if module { lock(&app.module).as_ref().map(|m| crate::jobs::short_id(m.path.as_os_str().as_encoded_bytes())) } else { None };
    app.cache_dir.join("assets").join(of.unwrap_or_else(|| "game".into())).join(what)
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).with_context(|| format!("making {}", d.display()))?;
    }
    std::fs::write(path, bytes).with_context(|| format!("writing {}", path.display()))
}

/// Texture `name` as a PNG in the cache: `plt` (its layers as colours, `nwn-bake plt`) or `plain` (`nwn-bake plain`). The file
/// and the command.
#[tauri::command]
pub async fn assets_texture(app: tauri::State<'_, Shared>, objects: State<'_>, name: String, kind: String) -> Result<Value, String> {
    let (app, objects) = (app.inner().clone(), objects.inner().clone());
    blocking(move || {
        let (game, module) = game(&app, &objects)?;
        let plt = kind == "plt";
        let file = folder(&app, module, "textures").join(format!("{}.{}.png", safe(&name), if plt { "plt" } else { "plain" }));
        if !file.is_file() {
            let bytes = if plt { nwn_bake::look::plt_png(&game, &name)? } else { nwn_bake::look::plain_png(&game, &name)? };
            write(&file, &bytes)?;
        }
        let mut w = vec!["nwn-bake".to_string(), if plt { "plt" } else { "plain" }.into(), crate::jobs::word(&name), format!("{name}.png")];
        w.extend(game_words(&app, module));
        Ok(json!({ "file": file, "command": w.join(" ") }))
    })
    .await
}

/// The PLT palettes as PNGs (`nwn-bake palettes`): each one's name and file.
#[tauri::command]
pub async fn assets_palettes(app: tauri::State<'_, Shared>, objects: State<'_>) -> Result<Value, String> {
    let (app, objects) = (app.inner().clone(), objects.inner().clone());
    blocking(move || {
        let (game, module) = game(&app, &objects)?;
        let dir = folder(&app, module, "palettes");
        let mut list = Vec::new();
        for (name, bytes) in nwn_bake::look::palette_pngs(&game)? {
            let file = dir.join(format!("{}.png", safe(&name)));
            write(&file, &bytes)?;
            list.push(json!({ "name": name, "file": file }));
        }
        let mut w = vec!["nwn-bake".to_string(), "palettes".into(), "palettes".into()];
        w.extend(game_words(&app, module));
        Ok(json!({ "palettes": list, "command": w.join(" ") }))
    })
    .await
}

/// The item icons the game has (`nwn-bake resources`): the TGA, PLT and DDS names that start with `i`, each with its kind.
#[tauri::command]
pub async fn assets_icons(app: tauri::State<'_, Shared>, objects: State<'_>) -> Result<Value, String> {
    use mg_core::ResType;
    let (app, objects) = (app.inner().clone(), objects.inner().clone());
    blocking(move || {
        let (game, module) = game(&app, &objects)?;
        let mut icons = std::collections::BTreeMap::new();
        for (t, kind) in [(ResType::DDS, "plain"), (ResType::TGA, "plain"), (ResType::PLT, "plt")] {
            for r in game.resman.list(t) {
                let n = r.to_string().to_lowercase();
                if n.starts_with('i') {
                    icons.entry(n).or_insert(kind);
                }
            }
        }
        let mut w = vec!["nwn-bake".to_string(), "resources".into(), "resources.json".into()];
        w.extend(game_words(&app, module));
        let list: Vec<Value> = icons.into_iter().map(|(name, kind)| json!({ "name": name, "kind": kind })).collect();
        Ok(json!({ "icons": list, "command": w.join(" ") }))
    })
    .await
}

/// A picture of a row drawn, or why not.
#[derive(Clone, Serialize)]
struct Thumb {
    run: u64,
    row: usize,
    file: Option<PathBuf>,
    error: Option<String>,
    /// Pictures done of this run, and how many it has.
    done: usize,
    total: usize,
}

/// Starts drawing pictures of `rows` (`placeable-thumb`, `size` pixels square, from the front-left), on the app's job threads;
/// one `asset-thumb` event each, a picture already in the cache at once. Stops the run before it. Answers the run's number and
/// the command for one row.
#[tauri::command]
pub fn assets_thumbs(app: tauri::State<'_, Shared>, objects: State<'_>, rows: Vec<usize>, size: u32) -> Result<Value, String> {
    let (app, objects) = (app.inner().clone(), objects.inner().clone());
    let size = size.clamp(32, 1024);
    let (game, module, index) = index(&app, &objects).map_err(|e| format!("{e:#}"))?;
    let cancel = Cancel::new();
    if let Some(old) = lock(&objects.thumbs).replace(cancel.clone()) {
        old.cancel();
    }
    let run = app.next.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let dir = folder(&app, module, "thumbs");
    let art: std::collections::HashMap<usize, String> = index.iter().map(|p| (p.row, p.art.clone())).collect();
    let work: Vec<(usize, PathBuf)> = rows
        .into_iter()
        .filter_map(|r| art.get(&r).filter(|a| !a.is_empty()).map(|a| (r, dir.join(format!("{r}-{a}-{size}.png")))))
        .collect();
    let total = work.len();
    let threads = lock(&app.settings).jobs.clamp(1, 16).min(total.max(1));
    let queue = Arc::new(Mutex::new(work.into_iter()));
    let done = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let started = Instant::now();
    for t in 0..threads {
        let (app, objects, game, cancel, queue, done) =
            (app.clone(), objects.clone(), game.clone(), cancel.clone(), queue.clone(), done.clone());
        let spawned = std::thread::Builder::new().name(format!("thumbs {run}.{t}")).spawn(move || {
            loop {
                if cancel.is_cancelled() {
                    return;
                }
                let Some((row, file)) = lock(&queue).next() else { break };
                let drawn = if file.is_file() {
                    Ok(())
                } else {
                    gpu(&objects).and_then(|g| {
                        let part = file.with_extension("part.png");
                        std::fs::create_dir_all(file.parent().unwrap_or(Path::new(".")))?;
                        let row32 = u32::try_from(row).context("row")?;
                        nwn_bake::creature::placeable_thumbnail(&game, &g, row32, &[], &part, size, size, 0.0, Default::default())?;
                        std::fs::rename(&part, &file).context("keeping the picture")
                    })
                };
                let n = done.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                if n == total {
                    println!("thumbs {run}: {total} in {:.1} s", started.elapsed().as_secs_f64());
                }
                let (file, error) = match drawn {
                    Ok(()) => (Some(file), None),
                    Err(e) => (None, Some(format!("{e:#}"))),
                };
                let _ = app.handle.emit("asset-thumb", Thumb { run, row, file, error, done: n, total });
            }
        });
        if let Err(e) = spawned {
            return Err(e.to_string());
        }
    }
    let mut w =
        vec!["nwn-bake".to_string(), "placeable-thumb".into(), "<row>".into(), "<row>.png".into(), "--width".into(), size.to_string()];
    w.extend(game_words(&app, module));
    Ok(json!({ "run": run, "total": total, "command": w.join(" ") }))
}

/// Stops the picture run going: the pictures being drawn finish, no more start.
#[tauri::command]
pub fn assets_thumbs_cancel(objects: State<'_>) -> bool {
    lock(&objects.thumbs).take().map(|c| c.cancel()).is_some()
}
