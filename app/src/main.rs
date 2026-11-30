// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! NWN Bake as an app (docs/DESIGN-app.md): the `nwn_bake` library on worker threads inside a window. The window shows the
//! app's own page (`ui/`), which asks for everything through its engine object (`ui/js/engine.js`); on the desktop that is
//! these commands:
//!
//! - `status`: the game's folder and how it was found, the settings, the cache folder.
//! - `pick`: a file or folder picker. `set_game`, `set_settings`: kept in the settings file ([`mod@settings`]).
//! - `open_module`: screen 1 (`nwn_bake::module_info`, as `serve`'s `module_info` answers it); the game is opened with the module's haks and kept for its jobs.
//! - `start_job`, `cancel_job`, `jobs`: the job queue ([`mod@jobs`]); each area done is a `job-area` event, each stage of one a
//!   `job-stage` event, and a job ended a `job` event.
//! - `publish`: a job that writes the static site (`nwn_bake::site`, as `serve`'s `site` writes it).
//! - A job of kind `area3d` bakes areas in 3D for screen 5 ([`mod@area3d`]).
//! - `update`, `install_update`: a newer release, offered in the bar and installed on the person's yes ([`mod@update`]).
//! - `character_*`: screen 6 ([`mod@characters`]).
//! - `assets_*`: screen 8 ([`mod@objects`]); `scene_*`: screen 7 ([`mod@scene`]).
//! - `git_refs`, `start_compare`, `comparison`, `compare_pictures`, `save_png`: screen 4, changes ([`mod@changes`]).
//!
//! `nwn-bake-app <module>` opens that module at the start. The page reads the pictures from the app's cache folder through
//! Tauri's asset protocol.

// A window program on Windows: no console beside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod area3d;
mod changes;
mod characters;
#[cfg(debug_assertions)]
mod dev_ui;
mod jobs;
mod objects;
mod scene;
mod settings;
mod update;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use nwn_bake::game::{CacheBudget, CacheLimits, Game, GameOptions, Haks, Tlk};
use nwn_bake::iso::batch::FileDigests;
use nwn_bake::module::ModuleSource;
use serde_json::{Value, json};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

use crate::settings::Settings;

/// A module open in the app, with the game opened for it.
struct Opened {
    path: PathBuf,
    source: Arc<ModuleSource>,
    game: Arc<Game>,
    info: Arc<nwn_bake::module_info::Info>,
}

struct App {
    settings: Mutex<Settings>,
    settings_file: PathBuf,
    cache_dir: PathBuf,
    budget: CacheBudget,
    digests: Arc<FileDigests>,
    module: Mutex<Option<Arc<Opened>>>,
    jobs: Mutex<Vec<jobs::State>>,
    cancels: Mutex<HashMap<u64, jobs::Cancel>>,
    next: AtomicU64,
    handle: tauri::AppHandle,
    /// The module named on the command line (`nwn-bake-app <module>`), opened by the page when it starts.
    start_module: Option<PathBuf>,
}

type Shared = Arc<App>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn limits(mib: u64) -> CacheLimits {
    CacheLimits::total_mib(mib).unwrap_or_default()
}

/// Where the app is: the game, the settings, the cache folder, the version.
#[tauri::command]
fn status(app: tauri::State<'_, Shared>) -> Value {
    let s = lock(&app.settings).clone();
    let found = settings::find_game(&s);
    let module = lock(&app.module).as_ref().map(|m| m.info.clone());
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "game": found,
        "settings": s,
        "cache_dir": app.cache_dir,
        "cores": std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
        "module": module,
        "start_module": app.start_module,
        // (NWN_BAKE_APP_COMPARE starts a comparison at once, its spec as JSON: for the smoke test's pictures.)
        "start_compare": std::env::var("NWN_BAKE_APP_COMPARE").ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()),
    })
}

/// A file or folder picker: `what` is `module` (a `.mod`), `area` (an `.are`), `character` (a `.bic` or `.utc`), `folder`
/// or `save` (a folder to publish to). None when the person cancels.
#[tauri::command]
async fn pick(handle: tauri::AppHandle, what: String, title: String) -> Option<String> {
    let d = handle.dialog().file().set_title(title);
    let picked = match what.as_str() {
        "module" => d.add_filter("Module", &["mod", "nwm", "erf"]).blocking_pick_file(),
        "area" => d.add_filter("Area", &["are", "json"]).blocking_pick_file(),
        "character" => d.add_filter("Character", &["bic", "utc", "json"]).blocking_pick_file(),
        _ => d.blocking_pick_folder(),
    };
    picked.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string())
}

/// The game's folders the person chose: checked, then kept in the settings file.
#[tauri::command]
fn set_game(app: tauri::State<'_, Shared>, root: String, user: Option<String>) -> Result<Value, String> {
    let root = PathBuf::from(root.trim());
    if let Some(why) = settings::why_not_game(&root) {
        return Err(format!("That isn't the game's folder: {why}."));
    }
    let user = user.map(|u| PathBuf::from(u.trim())).filter(|u| !u.as_os_str().is_empty());
    if let Some(u) = &user
        && !u.is_dir()
    {
        return Err(format!("{} isn't a folder.", u.display()));
    }
    let mut s = lock(&app.settings);
    s.root = Some(root);
    s.user = user;
    s.save(&app.settings_file).map_err(|e| format!("{e:#}"))?;
    println!("game folders saved in {}", app.settings_file.display());
    Ok(json!(*s))
}

/// Threads and memory for the jobs (`--jobs`, `--cache-mb`).
#[tauri::command]
fn set_settings(app: tauri::State<'_, Shared>, jobs: usize, cache_mb: u64) -> Result<Value, String> {
    let mut s = lock(&app.settings);
    s.jobs = jobs.max(1);
    s.cache_mb = cache_mb;
    app.budget.set_limits(limits(cache_mb));
    s.save(&app.settings_file).map_err(|e| format!("{e:#}"))?;
    Ok(json!(*s))
}

/// Opens a module (a `.mod`, a folder, a nasher project or one area file) and the game with its haks: screen 1's data.
#[tauri::command]
async fn open_module(app: tauri::State<'_, Shared>, path: String) -> Result<Value, String> {
    let app = app.inner().clone();
    tauri::async_runtime::spawn_blocking(move || open(&app, Path::new(path.trim())).map_err(|e| format!("{e:#}")))
        .await
        .map_err(|e| e.to_string())?
}

fn open(app: &App, path: &Path) -> anyhow::Result<Value> {
    let started = Instant::now();
    let s = lock(&app.settings).clone();
    let found = settings::find_game(&s);
    let Some(root) = found.root else {
        anyhow::bail!("{}", found.problem.unwrap_or_else(|| "the game's folder isn't known: choose it first".into()));
    };
    let source = ModuleSource::open(path).map_err(|e| anyhow::anyhow!("opening {}: {e:#}", path.display()))?;
    let tlk = Tlk::given_or_module(None, source.tlk().map(str::to_string));
    let game = nwn_bake::game::open_in(
        &GameOptions { root: Some(root), user: s.user.clone(), haks: Haks::List(source.haks().to_vec()), tlk },
        &app.budget,
    )?;
    let info = nwn_bake::module_info::info(path, &source, &game);
    println!("opened {} in {:.2} s: {} areas", path.display(), started.elapsed().as_secs_f64(), info.areas.len());
    let opened = Arc::new(Opened { path: path.to_path_buf(), source: Arc::new(source), game: Arc::new(game), info: Arc::new(info) });
    {
        let mut s = lock(&app.settings);
        s.opened(path);
        let _ = s.save(&app.settings_file);
    }
    let value = json!(*opened.info);
    *lock(&app.module) = Some(opened);
    Ok(value)
}

/// Starts a job on the open module; answers its state (with the command line). Each area done is a `job` event.
#[tauri::command]
fn start_job(app: tauri::State<'_, Shared>, spec: jobs::Spec) -> Result<jobs::State, String> {
    start(app.inner(), spec).map_err(|e| format!("{e:#}"))
}

fn start(app: &Shared, spec: jobs::Spec) -> anyhow::Result<jobs::State> {
    anyhow::ensure!(spec.kind != jobs::Kind::Compare, "a comparison starts with start_compare");
    let opened = lock(&app.module).clone().ok_or_else(|| anyhow::anyhow!("no module is open"))?;
    if spec.kind == jobs::Kind::Area3d {
        return area3d::start(app, opened, &spec);
    }
    let s = lock(&app.settings).clone();
    let id = app.next.fetch_add(1, Ordering::SeqCst) + 1;
    let out = match (&spec.kind, &spec.dest) {
        (jobs::Kind::Publish, Some(d)) => d.clone(),
        (jobs::Kind::Publish, None) => anyhow::bail!("choose the folder to publish to"),
        (k, _) => jobs::out_dir(&app.cache_dir, &opened.path, *k, &spec.request),
    };
    let cache = app.cache_dir.join("area-iso");
    let mut fields = spec.request.clone();
    if spec.kind == jobs::Kind::Publish {
        fields.insert("layout".into(), json!("tree"));
    }
    let req = jobs::request(&fields, &opened.path, &out, &cache)?;
    let mut job = req.job(Tlk::given_or_module(None, opened.source.tlk().map(str::to_string)).recorded(&opened.game))?;
    let areas: Vec<String> = spec.areas.clone().unwrap_or_else(|| opened.source.areas());
    // (One area draws its views each on a thread; a batch draws `jobs` areas at a time.)
    job.jobs = if areas.len() == 1 { job.iso.views.len().clamp(1, s.jobs.max(1)) } else { s.jobs.max(1) };
    job.index = spec.areas.is_none();
    let found = settings::find_game(&s);
    let command = jobs::command_line(
        &jobs::Command {
            module: &opened.path,
            areas: spec.areas.as_deref(),
            out: &out,
            cache: &cache,
            jobs: job.jobs,
            cache_mb: s.cache_mb,
            root: if found.by == Some("search") { None } else { found.root.as_deref() },
            user: s.user.as_deref(),
        },
        &fields,
    );
    let state = jobs::State {
        id,
        kind: spec.kind,
        areas: areas.clone(),
        command,
        out: out.clone(),
        done: 0,
        state: "running",
        failed: Vec::new(),
        error: None,
        seconds: None,
        request: spec.request.clone(),
    };
    println!("job {id}: {}", state.command);
    lock(&app.jobs).push(state.clone());
    let cancel = jobs::Cancel::new();
    lock(&app.cancels).insert(id, cancel.clone());
    let app = app.clone();
    std::thread::Builder::new().name(format!("job {id}")).spawn(move || {
        let started = Instant::now();
        let report = |p: jobs::Progress| {
            if let Some(j) = lock(&app.jobs).iter_mut().find(|j| j.id == id) {
                j.done = p.done;
                if let Some(e) = &p.error {
                    j.failed.push((p.area.clone(), e.clone()));
                }
            }
            let _ = app.handle.emit("job-area", &p);
        };
        let stage = |s: jobs::StageDone| {
            let _ = app.handle.emit("job-stage", &s);
        };
        let result = jobs::run(&opened.game, &opened.source, &areas, &job, &app.digests, &cancel, &report, &stage, id);
        let site = match (&result, spec.kind) {
            (Ok(_), jobs::Kind::Publish) => Some(nwn_bake::site::write_site(&out, &nwn_bake::site::title_of(&opened.path), &opened.info)),
            _ => None,
        };
        let mut jobs = lock(&app.jobs);
        if let Some(j) = jobs.iter_mut().find(|j| j.id == id) {
            j.seconds = Some(started.elapsed().as_secs_f64());
            j.state = match (&result, &site) {
                (Err(_), _) | (_, Some(Err(_))) => "failed",
                _ if cancel.is_cancelled() => "cancelled",
                _ => "done",
            };
            j.error = result.as_ref().err().map(|e| format!("{e:#}")).or_else(|| site.and_then(Result::err).map(|e| format!("{e:#}")));
            println!("job {id}: {} in {:.1} s", j.state, started.elapsed().as_secs_f64());
            let _ = app.handle.emit("job", &*j);
        }
        lock(&app.cancels).remove(&id);
    })?;
    Ok(state)
}

/// Asks job `id` to stop: the batch stops at its next check, and the areas it stopped end as cancelled.
#[tauri::command]
fn cancel_job(app: tauri::State<'_, Shared>, id: u64) -> bool {
    lock(&app.cancels).get(&id).map(jobs::Cancel::cancel).is_some()
}

/// Every job of this run of the app.
#[tauri::command]
fn jobs(app: tauri::State<'_, Shared>) -> Vec<jobs::State> {
    lock(&app.jobs).clone()
}

/// Publishes the open module's areas to `dest`: a job of kind `publish`.
#[tauri::command]
fn publish(app: tauri::State<'_, Shared>, dest: String, request: serde_json::Map<String, Value>) -> Result<jobs::State, String> {
    let spec = jobs::Spec { kind: jobs::Kind::Publish, areas: None, request, dest: Some(PathBuf::from(dest)) };
    start(app.inner(), spec).map_err(|e| format!("{e:#}"))
}

type Chars = Arc<characters::Characters>;

/// Runs `f` on a blocking thread: the character commands draw.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> anyhow::Result<T> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f().map_err(|e| format!("{e:#}"))).await.map_err(|e| e.to_string())?
}

/// The open module's creature blueprints.
#[tauri::command]
fn character_blueprints(app: tauri::State<'_, Shared>) -> Result<Vec<Value>, String> {
    characters::blueprints(app.inner()).map_err(|e| format!("{e:#}"))
}

/// Opens a character (a file, a blueprint of the open module, or a description) and makes its look.
#[tauri::command]
async fn character_open(
    app: tauri::State<'_, Shared>,
    ch: tauri::State<'_, Chars>,
    source: characters::Source,
) -> Result<characters::State, String> {
    let (app, ch) = (app.inner().clone(), ch.inner().clone());
    blocking(move || characters::open(&app, &ch, source)).await
}

/// Edits the character on the screen (part numbers, colours) and its pose; makes the parts that changed.
#[tauri::command]
async fn character_edit(
    app: tauri::State<'_, Shared>,
    ch: tauri::State<'_, Chars>,
    edits: Vec<characters::Edit>,
    anim: Option<String>,
    t: Option<f32>,
) -> Result<characters::State, String> {
    let (app, ch) = (app.inner().clone(), ch.inner().clone());
    blocking(move || characters::edit(&app, &ch, &edits, anim, t)).await
}

/// A portrait (PNG) or turntable (animated WebP) of the character on the screen.
#[tauri::command]
async fn character_picture(
    app: tauri::State<'_, Shared>,
    ch: tauri::State<'_, Chars>,
    picture: characters::Picture,
) -> Result<Value, String> {
    let (app, ch) = (app.inner().clone(), ch.inner().clone());
    blocking(move || characters::picture(&app, &ch, &picture)).await
}

/// Copies a picture into a folder the person chose.
#[tauri::command]
fn character_save(file: String, folder: String) -> Result<String, String> {
    characters::save(Path::new(&file), Path::new(&folder)).map(|p| p.display().to_string()).map_err(|e| format!("{e:#}"))
}

fn main() {
    #[allow(unused_mut, reason = "only a debug build swaps the page")]
    let mut context = tauri::generate_context!();
    #[cfg(debug_assertions)]
    dev_ui::use_folder(&mut context);
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            status,
            pick,
            set_game,
            set_settings,
            open_module,
            start_job,
            cancel_job,
            jobs,
            publish,
            update::update,
            update::install_update,
            character_blueprints,
            character_open,
            character_edit,
            character_picture,
            character_save,
            objects::assets_index,
            objects::assets_textures,
            objects::assets_texture,
            objects::assets_palettes,
            objects::assets_icons,
            objects::assets_thumbs,
            objects::assets_thumbs_cancel,
            scene::scene_draw,
            scene::scene_pick,
            scene::scene_save,
            scene::scene_load,
            scene::scene_batch,
            scene::scene_batch_cancel,
            changes::git_refs,
            changes::start_compare,
            changes::comparison,
            changes::compare_pictures,
            changes::save_png,
        ])
        .setup(|tauri_app| {
            let paths = tauri_app.path();
            let config = paths.app_config_dir()?;
            let cache_dir = paths.app_cache_dir()?;
            std::fs::create_dir_all(&config)?;
            std::fs::create_dir_all(&cache_dir)?;
            let settings_file = config.join("settings.json");
            let s = Settings::load(&settings_file);
            println!(
                "NWN Bake {} (the app); settings {}, cache {}",
                env!("CARGO_PKG_VERSION"),
                settings_file.display(),
                cache_dir.display()
            );
            let budget = CacheBudget::new(limits(s.cache_mb));
            let digests = Arc::new(FileDigests::at(Some(cache_dir.join("area-iso").join("v1").join("files.json"))));
            let app: Shared = Arc::new(App {
                settings: Mutex::new(s),
                settings_file,
                cache_dir,
                budget,
                digests,
                module: Mutex::new(None),
                jobs: Mutex::new(Vec::new()),
                cancels: Mutex::new(HashMap::new()),
                next: AtomicU64::new(0),
                handle: tauri_app.handle().clone(),
                start_module: std::env::args_os().nth(1).map(PathBuf::from),
            });
            tauri_app.manage(app);
            let updates = Arc::new(update::Updates::new());
            update::check(tauri_app.handle().clone(), updates.clone());
            tauri_app.manage(updates);
            tauri_app.manage(Arc::new(characters::Characters::default()));
            tauri_app.manage(Arc::new(objects::Objects::default()));
            tauri_app.manage(Arc::new(changes::Store::default()));
            // (NWN_BAKE_APP_SCREEN opens a screen at once, `atlas` or `area/<resref>`: for the smoke test's pictures.)
            let screen = std::env::var("NWN_BAKE_APP_SCREEN").map_or_default(|s| format!("#{s}"));
            WebviewWindowBuilder::new(tauri_app, "main", WebviewUrl::App(format!("index.html{screen}").into()))
                .title("NWN Bake")
                .inner_size(1280.0, 820.0)
                .min_inner_size(800.0, 560.0)
                .center()
                .on_page_load(|_, page| {
                    if matches!(page.event(), tauri::webview::PageLoadEvent::Finished) {
                        println!("window: {}", page.url());
                    }
                })
                .build()?;
            #[cfg(debug_assertions)]
            dev_ui::watch(tauri_app.handle());
            Ok(())
        })
        .run(context)
        .expect("the app's window");
}
