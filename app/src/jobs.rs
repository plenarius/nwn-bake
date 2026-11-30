// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! The job queue: area pictures drawn by the library's batch ([`nwn_bake::iso::batch::run_with`]) on a thread of their own, one
//! progress event per area from the batch's callback and one per stage (the scene, each view, the files), and the `nwn-bake`
//! command that would do the same.
//!
//! A job's request has the fields of `serve`'s `area_iso` request (`docs/serve.md`), so the page asks the desktop and the
//! browser for the same thing. Cancelling sets the library's flag ([`Cancel`]): the batch stops at its next check (before an
//! area, after its scene, before each view, before its files), and the areas it stopped end as cancelled.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
pub use nwn_bake::control::Cancel;
use nwn_bake::control::{Control, Event};
use nwn_bake::game::Game;
use nwn_bake::iso::batch::{self, Action, AreaRequest, AreaResult, FileDigests};
use nwn_bake::module::ModuleSource;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// What a job is for: the atlas (screen 2), one area's views (screen 3) or a site (screen 9).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// One view of every area, small.
    Atlas,
    /// Every view of one area, with depth pictures for the game point under the pointer.
    Area,
    /// The batch layout and the pages, in a folder the person chose.
    Publish,
    /// Areas in 3D (screen 5, [`crate::area3d`]).
    Area3d,
    /// Two versions compared, or a changed area's pictures on both sides (screen 4, [`crate::changes`]).
    Compare,
}

/// What the page asks for.
#[derive(Clone, Debug, serde::Deserialize)]
pub struct Spec {
    /// What the job is for.
    pub kind: Kind,
    /// The areas; None for every area of the module.
    pub areas: Option<Vec<String>>,
    /// `serve`'s `area_iso` fields, without `module`, `area`, `out` and `cache`, which the app fills in.
    #[serde(default)]
    pub request: serde_json::Map<String, Value>,
    /// The folder to publish to (`publish` only).
    pub dest: Option<PathBuf>,
}

/// A job as the page shows it.
#[derive(Clone, Debug, Serialize)]
pub struct State {
    /// Its number in this run of the app.
    pub id: u64,
    /// What it is for.
    pub kind: Kind,
    /// The areas, in order.
    pub areas: Vec<String>,
    /// The `nwn-bake` command that would do the same.
    pub command: String,
    /// The folder the pictures are written to.
    pub out: PathBuf,
    /// Areas done, failed ones included.
    pub done: usize,
    /// `running`, `done`, `failed` (the job itself) or `cancelled`.
    pub state: &'static str,
    /// The areas that failed: (resref, error).
    pub failed: Vec<(String, String)>,
    /// What stopped the whole job, when something did.
    pub error: Option<String>,
    /// Seconds since it started, when it ended.
    pub seconds: Option<f64>,
    /// The request, as given (for retry).
    pub request: serde_json::Map<String, Value>,
}

/// One area done, for the page: its line as `area-iso` prints it and its manifest.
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
    /// `current`, `cached`, `rendered` or `failed`.
    pub action: Action,
    /// Why it failed.
    pub error: Option<String>,
    /// The manifest, with the files named relative to `out`.
    pub manifest: Option<Value>,
    /// Seconds: check, scene, render, write.
    pub seconds: batch::Seconds,
}

/// What the page shows for an area the batch stopped.
pub const CANCELLED: &str = "cancelled";

/// A stage of one area done (`job-stage`): the scene built, a view drawn, the files written.
#[derive(Clone, Debug, Serialize)]
pub struct StageDone {
    /// The job.
    pub id: u64,
    /// The area's resref.
    pub area: String,
    /// The stage, as the library names it (`{"stage": "view", "view": "sw"}`).
    pub stage: nwn_bake::control::Stage,
    /// Its time in seconds.
    pub seconds: f64,
}

impl Progress {
    /// The progress of `r`, the `done`th area of `total` in job `id`.
    pub fn of(id: u64, done: usize, total: usize, r: &AreaResult) -> Progress {
        Progress {
            id,
            done,
            total,
            area: r.resref.clone(),
            action: r.action,
            // (A cancelled area has no error of its own; the page lists it with the failed ones, to draw again.)
            error: if r.action == Action::Cancelled { Some(CANCELLED.into()) } else { r.error.clone() },
            manifest: r.manifest.clone(),
            seconds: r.seconds,
        }
    }
}

/// The request in full: the page's fields, the module, the output folder and the cache. `"sun": "game"` in the look is the
/// game's own sun, as `--sun game` takes it.
pub fn request(spec: &serde_json::Map<String, Value>, module: &Path, out: &Path, cache: &Path) -> Result<AreaRequest> {
    let mut r = spec.clone();
    if let Some(look) = r.get_mut("look").and_then(Value::as_object_mut)
        && let Some(Value::String(s)) = look.get("sun")
    {
        let sun = nwn_bake::iso::parse_sun(s)?;
        look.insert("sun".into(), json!(sun));
    }
    for (k, v) in [("module", json!(module)), ("out", json!(out)), ("cache", json!(cache))] {
        r.insert(k.into(), v);
    }
    // (`area` is checked, then the job is per area: the request is the options.)
    r.insert("area".into(), json!("-"));
    serde_json::from_value(Value::Object(r)).context("the job's request")
}

/// A short name for `v`: the first 12 hex digits of its SHA-256.
pub fn short_id(v: &[u8]) -> String {
    Sha256::digest(v).iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// The folder a job's pictures go in: one per module and options, in the app's cache folder, so the same options find their
/// pictures again.
pub fn out_dir(cache_dir: &Path, module: &Path, kind: Kind, request: &serde_json::Map<String, Value>) -> PathBuf {
    let options = serde_json::to_vec(request).unwrap_or_default();
    let kind = match kind {
        Kind::Atlas => "atlas",
        Kind::Area | Kind::Publish | Kind::Compare => "area",
        Kind::Area3d => "3d",
    };
    cache_dir.join("out").join(short_id(module.as_os_str().as_encoded_bytes())).join(format!("{kind}-{}", short_id(&options)))
}

/// A shell word: as it is when it needs no quotes, else in single quotes.
pub fn word(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_./:,=@+#".contains(c)) {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// What the command line needs besides the request.
pub struct Command<'a> {
    /// The module.
    pub module: &'a Path,
    /// The areas; None for `--all`.
    pub areas: Option<&'a [String]>,
    /// The output folder.
    pub out: &'a Path,
    /// The cache folder.
    pub cache: &'a Path,
    /// `--jobs`.
    pub jobs: usize,
    /// `--cache-mb`.
    pub cache_mb: u64,
    /// `--root`, when the game was not found by the command's own search.
    pub root: Option<&'a Path>,
    /// `--user`.
    pub user: Option<&'a Path>,
}

/// The `nwn-bake area-iso` command that draws the same pictures as `request` (the page's fields).
pub fn command_line(c: &Command<'_>, request: &serde_json::Map<String, Value>) -> String {
    let mut w: Vec<String> = vec!["nwn-bake".into(), "area-iso".into(), word(&c.module.display().to_string())];
    match c.areas {
        Some(a) => w.extend(a.iter().map(|a| word(a))),
        None => w.push("--all".into()),
    }
    let mut opt = |name: &str, v: String| {
        w.push(format!("--{name}"));
        w.push(word(&v));
    };
    opt("out", c.out.display().to_string());
    opt("cache", c.cache.display().to_string());
    let s = |v: &Value| match v {
        Value::String(s) => s.clone(),
        Value::Bool(true) => "on".into(),
        Value::Bool(false) => "off".into(),
        Value::Array(a) => a.iter().map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_string)).collect::<Vec<_>>().join(","),
        other => other.to_string(),
    };
    for (key, flag) in [
        ("views", "view"),
        ("scale", "scale"),
        ("quality", "supersample"),
        ("light", "light"),
        ("shadows", "shadows"),
        ("roof", "roof"),
        ("exposure", "exposure"),
        ("objects", "objects"),
        ("background", "background"),
        ("format", "format"),
        ("layout", "layout"),
    ] {
        if let Some(v) = request.get(key).filter(|v| !v.is_null()) {
            opt(flag, s(v));
        }
    }
    if let Some(look) = request.get("look").and_then(Value::as_object) {
        if let Some(sun) = look.get("sun").filter(|v| !v.is_null()) {
            opt("sun", s(sun));
        }
        if let Some(k) = look.get("shadow_length").filter(|v| !v.is_null()) {
            opt("shadow-length", s(k));
        }
    }
    opt("jobs", c.jobs.to_string());
    opt("cache-mb", c.cache_mb.to_string());
    if let Some(r) = c.root {
        opt("root", r.display().to_string());
    }
    if let Some(u) = c.user {
        opt("user", u.display().to_string());
    }
    if request.get("depth").and_then(Value::as_bool) == Some(true) {
        w.push("--depth".into());
    }
    w.join(" ")
}

/// Runs a job's batch: `report` is called once per area and `stage` once per stage of each area, from the thread that did it.
pub fn run(
    game: &Game,
    module: &ModuleSource,
    areas: &[String],
    job: &batch::Job,
    files: &FileDigests,
    cancel: &Cancel,
    report: &(dyn Fn(Progress) + Sync),
    stage: &(dyn Fn(StageDone) + Sync),
    id: u64,
) -> Result<Vec<AreaResult>> {
    let count = AtomicUsize::new(0);
    let total = areas.len();
    let told = |e: &Event<'_>| stage(StageDone { id, area: e.area.to_string(), stage: e.stage, seconds: e.seconds });
    let control = Control { cancel: Some(cancel), stage: Some(&told) };
    batch::run_with(
        game,
        module,
        areas,
        job,
        Some(files),
        &|r| {
            let n = count.fetch_add(1, Ordering::Relaxed) + 1;
            report(Progress::of(id, n, total, r));
        },
        &control,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(v: Value) -> serde_json::Map<String, Value> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn the_command_line_says_what_the_request_says() {
        let r = map(json!({"views": ["sw", "top"], "scale": 4, "roof": "ground:2", "shadows": false, "depth": true,
                           "look": {"sun": "game", "shadow_length": 0.4}}));
        let areas = ["village".to_string()];
        let c = Command {
            module: Path::new("/m/my module.mod"),
            areas: Some(&areas),
            out: Path::new("/o"),
            cache: Path::new("/c"),
            jobs: 4,
            cache_mb: 1024,
            root: None,
            user: None,
        };
        assert_eq!(
            command_line(&c, &r),
            "nwn-bake area-iso '/m/my module.mod' village --out /o --cache /c --view sw,top --scale 4 --shadows off \
             --roof ground:2 --sun game --shadow-length 0.4 --jobs 4 --cache-mb 1024 --depth"
        );
        let all = Command { areas: None, ..c };
        assert!(command_line(&all, &map(json!({}))).contains(" --all --out "));
    }

    #[test]
    fn a_request_reads_as_serve_reads_it() {
        let r = map(json!({"views": "all,top", "roof": "ground:2", "depth": true, "look": {"sun": "game"}}));
        let req = request(&r, Path::new("/m.mod"), Path::new("/o"), Path::new("/c")).unwrap();
        let job = req.job(None).unwrap();
        assert_eq!(job.iso.views.len(), 5);
        assert!(job.iso.depth);
        assert!(job.iso.look.sun.is_some());
        assert_eq!(job.cache.as_deref(), Some(Path::new("/c")));
        let bad = map(json!({"no_such_field": 1}));
        assert!(request(&bad, Path::new("/m.mod"), Path::new("/o"), Path::new("/c")).is_err());
    }

    #[test]
    fn the_same_options_find_the_same_folder() {
        let (a, b) = (map(json!({"scale": 2})), map(json!({"scale": 3})));
        let dir = |r: &serde_json::Map<String, Value>| out_dir(Path::new("/cache"), Path::new("/m.mod"), Kind::Atlas, r);
        let again = a.clone();
        assert_eq!(dir(&a), dir(&again));
        assert_ne!(dir(&a), dir(&b));
    }
}
