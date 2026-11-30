// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Screen 5's job: areas baked in 3D by the library's batch ([`nwn_bake::area3d::batch::run_with`]), in the same queue as the
//! pictures, with the same events (`job-area` per area, `job-stage` per stage, `job` at the end) and cancel.
//!
//! The request has the fields of `serve`'s `area_3d` request (`docs/serve.md`) less `module`, `areas`, `out`, `tex_dir` and
//! `cache`, which the app fills in: one output folder per module and options, and one texture folder for every module, since a
//! texture's file is named by its content.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Context, Result};
use nwn_bake::area3d::batch::{self, Action, AreaResult, Request, Seconds};
use nwn_bake::control::{Control, Event};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::Emitter;

use crate::jobs::{self, Kind, StageDone};
use crate::{Opened, Shared, lock, settings};

/// One area baked, for the page: its line as `area-3d` prints it, and its manifest with the files named relative to `out`.
#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    /// The job.
    pub id: u64,
    /// Areas done so far.
    pub done: usize,
    /// Areas in the job.
    pub total: usize,
    /// The area's resref.
    pub area: String,
    /// `current`, `cached`, `baked`, `failed` or `cancelled`.
    pub action: Action,
    /// Why it failed, or `cancelled`.
    pub error: Option<String>,
    /// The manifest (`docs/area-3d.md`).
    pub manifest: Option<Value>,
    /// Seconds: check, scene, placements, textures, glb, write, total.
    pub seconds: Seconds,
}

impl Progress {
    fn of(id: u64, done: usize, total: usize, r: &AreaResult) -> Progress {
        let manifest = r.manifest.as_deref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok());
        let error = match r.action {
            Action::Cancelled => Some(jobs::CANCELLED.into()),
            Action::Failed => Some(r.error.clone().unwrap_or_else(|| "failed".into())),
            _ if manifest.is_none() => Some("its manifest didn't read".into()),
            _ => None,
        };
        Progress { id, done, total, area: r.area.clone(), action: r.action, error, manifest, seconds: r.seconds }
    }
}

/// The folders a 3D job writes: the areas' files (one folder per module and options) and the textures (one for every module).
pub fn folders(cache_dir: &Path, module: &Path, request: &serde_json::Map<String, Value>) -> (PathBuf, PathBuf) {
    let options = serde_json::to_vec(request).unwrap_or_default();
    let out =
        cache_dir.join("out").join(jobs::short_id(module.as_os_str().as_encoded_bytes())).join(format!("3d-{}", jobs::short_id(&options)));
    (out, cache_dir.join("out").join("3d-tex"))
}

/// The library's request: the page's fields with the module, areas and folders filled in.
pub fn request(
    fields: &serde_json::Map<String, Value>,
    module: &Path,
    areas: &[String],
    out: &Path,
    tex: &Path,
    cache: &Path,
) -> Result<Request> {
    let mut r = fields.clone();
    for (k, v) in
        [("module", json!(module)), ("areas", json!(areas)), ("out", json!(out)), ("tex_dir", json!(tex)), ("cache", json!(cache))]
    {
        r.insert(k.into(), v);
    }
    serde_json::from_value(Value::Object(r)).context("the 3D job's request")
}

/// A shell word, as the pictures' command line quotes it.
fn word(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:,=@+#".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// The `nwn-bake area-3d` command that bakes the same files as `r`.
pub fn command_line(r: &Request, areas: Option<&[String]>, jobs: usize, root: Option<&Path>, user: Option<&Path>) -> String {
    let path = |p: &Path| word(&p.display().to_string());
    let mut w = vec!["nwn-bake".to_string(), "area-3d".into(), path(&r.module)];
    match areas {
        Some(a) => w.extend(a.iter().map(|a| word(a))),
        None => w.push("--all".into()),
    }
    w.extend(["--out".into(), path(&r.out)]);
    if let Some(t) = &r.tex_dir {
        w.extend(["--tex-dir".into(), path(t)]);
    }
    if let Some(c) = &r.cache {
        w.extend(["--cache".into(), path(c)]);
    }
    if let Some(t) = r.max_tex {
        w.extend(["--max-tex".into(), t.to_string()]);
    }
    if let Some(q) = r.quality {
        w.extend(["--quality".into(), q.to_string()]);
    }
    if r.objects == Some(false) {
        w.extend(["--objects".into(), "off".into()]);
    }
    w.extend(["--jobs".into(), jobs.to_string()]);
    if let Some(p) = root {
        w.extend(["--root".into(), path(p)]);
    }
    if let Some(p) = user {
        w.extend(["--user".into(), path(p)]);
    }
    w.join(" ")
}

/// Starts a 3D job on the open module (`spec.kind` is [`Kind::Area3d`]); answers its state.
pub fn start(app: &Shared, opened: Arc<Opened>, spec: &jobs::Spec) -> Result<jobs::State> {
    let s = lock(&app.settings).clone();
    let id = app.next.fetch_add(1, Ordering::SeqCst) + 1;
    let areas: Vec<String> = spec.areas.clone().unwrap_or_else(|| opened.source.areas());
    let (out, tex) = folders(&app.cache_dir, &opened.path, &spec.request);
    let req = request(&spec.request, &opened.path, &areas, &out, &tex, &app.cache_dir.join("area-3d"))?;
    let tlk = nwn_bake::game::Tlk::given_or_module(None, opened.source.tlk().map(str::to_string)).recorded(&opened.game);
    let job = req.job(tlk, s.jobs.max(1))?;
    let found = settings::find_game(&s);
    let root = if found.by == Some("search") { None } else { found.root.as_deref() };
    let command = command_line(&req, spec.areas.as_deref(), job.jobs, root, s.user.as_deref());
    let state = jobs::State {
        id,
        kind: Kind::Area3d,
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
        let count = AtomicUsize::new(0);
        let total = areas.len();
        let told = |e: &Event<'_>| {
            let _ = app.handle.emit("job-stage", &StageDone { id, area: e.area.to_string(), stage: e.stage, seconds: e.seconds });
        };
        let control = Control { cancel: Some(&cancel), stage: Some(&told) };
        let done = |r: &AreaResult| {
            let p = Progress::of(id, count.fetch_add(1, Ordering::Relaxed) + 1, total, r);
            if let Some(j) = lock(&app.jobs).iter_mut().find(|j| j.id == id) {
                j.done = p.done;
                if let Some(e) = &p.error {
                    j.failed.push((p.area.clone(), e.clone()));
                }
            }
            let _ = app.handle.emit("job-area", &p);
        };
        let (_, written) = batch::run_with(&opened.game, opened.source.as_ref(), &areas, &job, nwn_bake::area3d::webp, &done, &control);
        let mut jobs = lock(&app.jobs);
        if let Some(j) = jobs.iter_mut().find(|j| j.id == id) {
            j.seconds = Some(started.elapsed().as_secs_f64());
            j.state = if cancel.is_cancelled() { "cancelled" } else { "done" };
            println!("job {id}: {} in {:.1} s, {written} textures written", j.state, started.elapsed().as_secs_f64());
            let _ = app.handle.emit("job", &*j);
        }
        lock(&app.cancels).remove(&id);
    })?;
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(v: Value) -> serde_json::Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn the_command_line_says_what_the_request_says() {
        let areas = ["village".to_string()];
        let r = request(
            &map(json!({"objects": false, "max_tex": 256})),
            Path::new("/m/my module.mod"),
            &areas,
            Path::new("/o"),
            Path::new("/t"),
            Path::new("/c"),
        )
        .unwrap();
        assert_eq!(
            command_line(&r, Some(&areas), 4, Some(Path::new("/game")), None),
            "nwn-bake area-3d '/m/my module.mod' village --out /o --tex-dir /t --cache /c --max-tex 256 --objects off --jobs 4 --root /game"
        );
        assert!(command_line(&r, None, 1, None, None).contains(" --all --out "));
    }

    #[test]
    fn a_request_reads_as_serve_reads_it() {
        let areas = ["a".to_string()];
        let r =
            request(&map(json!({})), Path::new("/m.mod"), &areas, Path::new("/x/out/m/3d-1"), Path::new("/x/out/3d-tex"), Path::new("/c"))
                .unwrap();
        let job = r.job(None, 2).unwrap();
        // (The textures are one folder for every module: the `.glb` names them relative to its own folder.)
        assert_eq!(job.options.tex_uri, "../../3d-tex/");
        assert!(job.options.objects);
        assert!(
            request(&map(json!({"no_such_field": 1})), Path::new("/m.mod"), &areas, Path::new("/o"), Path::new("/t"), Path::new("/c"))
                .is_err()
        );
    }

    #[test]
    fn the_same_options_find_the_same_folder() {
        let dir = |r: Value| folders(Path::new("/cache"), Path::new("/m.mod"), &map(r));
        assert_eq!(dir(json!({"objects": true})), dir(json!({"objects": true})));
        assert_ne!(dir(json!({"objects": true})).0, dir(json!({"objects": false})).0);
        assert_eq!(dir(json!({"objects": true})).1, dir(json!({"objects": false})).1);
    }
}
