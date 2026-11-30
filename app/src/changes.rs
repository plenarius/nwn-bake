// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Screen 4, changes: two versions of a module compared by the library ([`nwn_bake::compare`]) as a job in the queue, then, for the
//! area the person opens, its pictures on each side drawn on that side's own game and haks: the whole area from the top and a
//! close-up of each changed region with the moved objects ringed (`--region`, `--mark`).
//!
//! The two versions are two modules (files, folders or nasher projects), two commits of a git repository (each written into the
//! app's cache folder with `git archive`, the repository itself left alone), or one module with two hak folders (before and after
//! a hak rebuild).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use nwn_bake::compare::{self, AreaChange, Status, Subject, What};
use nwn_bake::control::{Cancel, Control};
use nwn_bake::game::{Game, GameOptions, Haks, Tlk};
use nwn_bake::iso::batch::{self, FileDigests};
use nwn_bake::module::ModuleSource;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::jobs::{self, short_id};

/// The ring over an object's old place, and over its new one.
pub const OLD: &str = "#ff8000";
/// See [`OLD`].
pub const NEW: &str = "#1e90ff";

/// At most this many close-ups an area; the rest are listed, not drawn.
pub const MAX_CLOSE_UPS: usize = 24;

/// What the page asks to compare.
#[derive(Clone, Debug, Deserialize)]
pub struct Spec {
    /// `modules`, `commits` or `haks`.
    pub kind: String,
    /// `modules`: the two modules. `haks`: the module, in `a`.
    pub a: Option<PathBuf>,
    /// See `a`.
    pub b: Option<PathBuf>,
    /// `commits`: the repository (or a folder in it: the module is that folder at each commit).
    pub repo: Option<PathBuf>,
    /// `commits`: the two refs (a branch, a tag or a commit).
    pub ref_a: Option<String>,
    /// See `ref_a`.
    pub ref_b: Option<String>,
    /// `haks`: the folder of each side's `.hak` files (a user folder's `hak/`, or the user folder itself).
    pub haks_a: Option<PathBuf>,
    /// See `haks_a`.
    pub haks_b: Option<PathBuf>,
    /// Moves under this many metres are rounding noise (the library's default when None).
    pub tolerance_m: Option<f32>,
}

/// One side, opened.
pub struct Opened {
    /// What the page calls it: a path, or a ref and its commit.
    pub label: String,
    /// The module's path (for a commit, its copy in the cache).
    pub path: PathBuf,
    /// Its areas.
    pub source: ModuleSource,
    /// The game with its haks.
    pub game: Arc<Game>,
    /// The user folder its haks are read from.
    pub user: Option<PathBuf>,
}

/// A comparison: both sides, kept for the pictures, and the results once there.
pub struct Comparison {
    /// A and B.
    pub sides: [Opened; 2],
    /// The library's lines, in its order.
    pub results: Mutex<Vec<AreaChange>>,
    /// Where its pictures go.
    pub out: PathBuf,
}

/// What the game needs from the app's settings.
pub struct GameBase<'a> {
    /// The install.
    pub root: PathBuf,
    /// The user folder chosen in the settings.
    pub user: Option<PathBuf>,
    /// The app's memory budget.
    pub budget: &'a nwn_bake::game::CacheBudget,
}

/// The user folder whose `hak/` is `folder`: its parent when it is called `hak`, else itself when it has a `hak/`.
pub fn user_of_hak_folder(folder: &Path) -> Result<PathBuf> {
    if folder.file_name().is_some_and(|n| n.eq_ignore_ascii_case("hak")) && folder.is_dir() {
        return Ok(folder.parent().unwrap_or(folder).to_path_buf());
    }
    if folder.join("hak").is_dir() {
        return Ok(folder.to_path_buf());
    }
    bail!("{} is not a hak folder: choose the folder the .hak files are in (a user folder's hak/)", folder.display())
}

/// A ref of a repository, for the page's lists.
#[derive(Clone, Debug, Serialize)]
pub struct Ref {
    /// Its name (a branch, a tag) or short commit.
    pub name: String,
    /// `branch`, `tag` or `commit`.
    pub kind: &'static str,
    /// The commit's short name.
    pub commit: String,
    /// The commit's date.
    pub date: String,
    /// The commit's first line.
    pub subject: String,
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git").arg("-C").arg(dir).args(args).output().context("running git (is it installed?)")?;
    if !out.status.success() {
        bail!("git {}: {}", args.join(" "), String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The branches, tags and last 40 commits of the repository `dir` is in, newest first.
pub fn refs(dir: &Path) -> Result<Vec<Ref>> {
    let mut out = Vec::new();
    let format = "%(refname)%09%(objectname:short)%09%(committerdate:short)%09%(subject)";
    for line in git(dir, &["for-each-ref", "--sort=-committerdate", &format!("--format={format}"), "refs/heads", "refs/tags"])?.lines() {
        let f: Vec<&str> = line.splitn(4, '\t').collect();
        let [full, commit, date, subject] = f[..] else { continue };
        let (kind, name) = match (full.strip_prefix("refs/heads/"), full.strip_prefix("refs/tags/")) {
            (Some(n), _) => ("branch", n),
            (_, Some(n)) => ("tag", n),
            _ => continue,
        };
        out.push(Ref { name: name.into(), kind, commit: commit.into(), date: date.into(), subject: subject.into() });
    }
    for line in git(dir, &["log", "-n", "40", "--format=%h%x09%cs%x09%s"])?.lines() {
        let f: Vec<&str> = line.splitn(3, '\t').collect();
        let [commit, date, subject] = f[..] else { continue };
        out.push(Ref { name: commit.into(), kind: "commit", commit: commit.into(), date: date.into(), subject: subject.into() });
    }
    Ok(out)
}

/// The module folder `dir` (in a git repository) as it is at `rref`: the commit written into `cache` once with `git archive`,
/// then found there again. The repository itself is not touched.
pub fn checkout(dir: &Path, rref: &str, cache: &Path) -> Result<(PathBuf, String)> {
    let top = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"])?.trim());
    let prefix = git(dir, &["rev-parse", "--show-prefix"])?.trim().to_string();
    let commit = git(dir, &["rev-parse", "--verify", "--end-of-options", &format!("{rref}^{{commit}}")])?.trim().to_string();
    let at = cache.join("git").join(short_id(top.as_os_str().as_encoded_bytes())).join(&commit);
    if !at.join(".nwn-bake-done").is_file() {
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at)?;
        let tar = at.with_extension("tar");
        git(&top, &["archive", "--format=tar", "-o", &tar.display().to_string(), &commit])?;
        let st = Command::new("tar").arg("-xf").arg(&tar).arg("-C").arg(&at).status().context("running tar")?;
        let _ = std::fs::remove_file(&tar);
        if !st.success() {
            bail!("tar could not unpack commit {commit}");
        }
        std::fs::write(at.join(".nwn-bake-done"), &commit)?;
    }
    Ok((at.join(prefix), commit))
}

/// Opens a side: the module and the game with its haks (from `user`, else the settings' user folder). No talk table: the
/// pictures have no names in them. `same` is the other side, whose game is shared when it would read the same haks.
fn open_side(label: String, path: &Path, user: Option<PathBuf>, base: &GameBase<'_>, same: Option<&Opened>) -> Result<Opened> {
    let source = ModuleSource::open(path).with_context(|| format!("opening {}", path.display()))?;
    let user = user.or_else(|| base.user.clone());
    let game = match same {
        Some(o) if o.user == user && o.source.haks() == source.haks() => o.game.clone(),
        _ => Arc::new(nwn_bake::game::open_in(
            &GameOptions { root: Some(base.root.clone()), user: user.clone(), haks: Haks::List(source.haks().to_vec()), tlk: Tlk::None },
            base.budget,
        )?),
    };
    Ok(Opened { label, path: path.to_path_buf(), source, game, user })
}

/// Opens both sides of `spec`.
pub fn open(spec: &Spec, base: &GameBase<'_>, cache: &Path) -> Result<[Opened; 2]> {
    let need = |p: &Option<PathBuf>, what: &str| p.clone().filter(|p| !p.as_os_str().is_empty()).with_context(|| format!("choose {what}"));
    let a = match spec.kind.as_str() {
        "modules" => {
            let (pa, pb) = (need(&spec.a, "the first module")?, need(&spec.b, "the second module")?);
            let a = open_side(pa.display().to_string(), &pa, None, base, None)?;
            let b = open_side(pb.display().to_string(), &pb, None, base, Some(&a))?;
            [a, b]
        }
        "commits" => {
            let repo = need(&spec.repo, "the repository")?;
            let r = |r: &Option<String>, what: &str| r.clone().filter(|r| !r.trim().is_empty()).with_context(|| format!("choose {what}"));
            let (ra, rb) = (r(&spec.ref_a, "the first commit")?, r(&spec.ref_b, "the second commit")?);
            let (pa, ca) = checkout(&repo, &ra, cache)?;
            let (pb, cb) = checkout(&repo, &rb, cache)?;
            let label = |r: &str, c: &str| {
                if c.starts_with(r) { c[..10.min(c.len())].to_string() } else { format!("{r} ({})", &c[..10.min(c.len())]) }
            };
            let a = open_side(label(&ra, &ca), &pa, None, base, None)?;
            let b = open_side(label(&rb, &cb), &pb, None, base, Some(&a))?;
            [a, b]
        }
        "haks" => {
            let m = need(&spec.a, "the module")?;
            let (ha, hb) = (need(&spec.haks_a, "the first hak folder")?, need(&spec.haks_b, "the second hak folder")?);
            let a = open_side(format!("haks from {}", ha.display()), &m, Some(user_of_hak_folder(&ha)?), base, None)?;
            let b = open_side(format!("haks from {}", hb.display()), &m, Some(user_of_hak_folder(&hb)?), base, Some(&a))?;
            [a, b]
        }
        k => bail!("no such comparison: {k}"),
    };
    Ok(a)
}

/// The shell word for a path.
fn word(p: &Path) -> String {
    jobs::word(&p.display().to_string())
}

/// The `nwn-bake compare` command that gives the same lines; two hak folders are `--user-a` and `--user-b`.
pub fn command_line(c: &Comparison, tolerance: Option<f32>, root: Option<&Path>) -> String {
    let [a, b] = &c.sides;
    let mut w = vec!["nwn-bake".to_string(), "compare".into(), word(&a.path), word(&b.path)];
    if let Some(t) = tolerance.filter(|t| (*t - compare::TOLERANCE_M).abs() > f32::EPSILON) {
        w.extend(["--tolerance".into(), t.to_string()]);
    }
    if let Some(r) = root {
        w.extend(["--root".into(), word(r)]);
    }
    if a.user != b.user {
        for (option, user) in [("--user-a", &a.user), ("--user-b", &b.user)] {
            if let Some(u) = user {
                w.extend([option.into(), word(u)]);
            }
        }
    } else if let Some(u) = &a.user {
        w.extend(["--user".into(), word(u)]);
    }
    w.join(" ")
}

/// A picture of one side of a changed area, as the page asks for it.
#[derive(Clone, Debug, Serialize)]
pub struct Picture {
    /// `a` or `b`.
    pub side: &'static str,
    /// None for the whole area, else the close-up's index in the area's `regions`.
    pub region: Option<usize>,
    /// The rectangle drawn (the whole area's for None).
    pub rect: [f32; 4],
    /// The folder its files are in.
    pub out: PathBuf,
    /// The picture file, relative to `out`.
    pub file: Option<String>,
    /// Width and height in pixels.
    pub size: Option<[u64; 2]>,
    /// The area's name in the game, when the game's talk table has it.
    pub name: Option<String>,
    /// Why it was not drawn.
    pub error: Option<String>,
}

/// The rings over a close-up: each moved, added or removed object in `rect`, at its old place and its new one.
pub fn marks(change: &AreaChange, rect: [f32; 4]) -> Vec<String> {
    let inside = |p: [f32; 3]| p[0] >= rect[0] && p[0] <= rect[2] && p[1] >= rect[1] && p[1] <= rect[3];
    let mut out = Vec::new();
    for c in change.changes.iter().filter(|c| matches!(c.subject, Subject::Placeable | Subject::Door)) {
        // (An object changed in place, a new model say, is ringed once.)
        let old = if c.what == What::Changed { None } else { c.a };
        for (placed, colour) in [(old, OLD), (c.b, NEW)] {
            if let Some(p) = placed.filter(|p| inside(p.at)) {
                out.push(format!("{:.2},{:.2},{colour}", p.at[0], p.at[1]));
            }
        }
    }
    out.dedup();
    out
}

/// A scale for `metres` across to come out about `pixels` wide, in half pixels a metre, within `lo` and `hi`.
fn scale_for(metres: f32, pixels: f32, lo: f32, hi: f32) -> f32 {
    (((pixels / metres.max(1.0)) * 2.0).floor() / 2.0).clamp(lo, hi)
}

/// Draws one changed area on both sides: the whole area from the top, then each close-up (at most [`MAX_CLOSE_UPS`]) with its
/// rings, `threads` pictures at a time. `told` is called once per picture. The area-iso cache is `cache`.
pub fn draw(
    c: &Comparison,
    change: &AreaChange,
    cache: &Path,
    digests: &FileDigests,
    threads: usize,
    cancel: &Cancel,
    told: &(dyn Fn(&Picture) + Sync),
) -> Vec<Picture> {
    let size = change.size_m.unwrap_or([10.0, 10.0]);
    let whole = scale_for(size[0].max(size[1]), 1400.0, 1.0, 24.0);
    let mut tasks: Vec<(usize, Option<usize>)> = Vec::new();
    for side in 0..2 {
        tasks.push((side, None));
        tasks.extend((0..change.regions.len().min(MAX_CLOSE_UPS)).map(|r| (side, Some(r))));
    }
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<Picture>>> = Mutex::new(vec![None; tasks.len()]);
    std::thread::scope(|s| {
        for _ in 0..threads.clamp(1, tasks.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&(side, region)) = tasks.get(i) else { break };
                    if cancel.is_cancelled() {
                        break;
                    }
                    let p = one_picture(c, change, side, region, whole, cache, digests, cancel);
                    told(&p);
                    crate::lock(&out)[i] = Some(p);
                }
            });
        }
    });
    out.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_iter().flatten().collect()
}

#[expect(clippy::too_many_arguments, reason = "one call site, each argument a plain part of the work")]
fn one_picture(
    c: &Comparison,
    change: &AreaChange,
    side: usize,
    region: Option<usize>,
    whole: f32,
    cache: &Path,
    digests: &FileDigests,
    cancel: &Cancel,
) -> Picture {
    let s = &c.sides[side];
    let size = change.size_m.unwrap_or([10.0, 10.0]);
    let rect = region.map_or([0.0, 0.0, size[0], size[1]], |r| change.regions[r]);
    let name = region.map_or_else(|| "whole".to_string(), |r| format!("r{r}"));
    let out = c.out.join(&change.area).join(if side == 0 { "a" } else { "b" }).join(name);
    let mut fields = serde_json::Map::new();
    fields.insert("views".into(), json!(["top"]));
    if region.is_some() {
        fields.insert("scale".into(), json!(scale_for((rect[2] - rect[0]).max(rect[3] - rect[1]), 900.0, 4.0, 24.0)));
        fields.insert("region".into(), json!(rect));
        let m = marks(change, rect);
        if !m.is_empty() {
            fields.insert("marks".into(), json!(m));
        }
    } else {
        fields.insert("scale".into(), json!(whole));
    }
    let mut p = Picture {
        side: if side == 0 { "a" } else { "b" },
        region,
        rect,
        out: out.clone(),
        file: None,
        size: None,
        name: None,
        error: None,
    };
    let drawn = (|| -> Result<Option<Value>> {
        let req = jobs::request(&fields, &s.path, &out, cache)?;
        let mut job = req.job(None)?;
        job.jobs = 1;
        job.index = false;
        let control = Control { cancel: Some(cancel), stage: None };
        let r = batch::run_with(&s.game, &s.source, std::slice::from_ref(&change.area), &job, Some(digests), &|_| {}, &control)?;
        let r = r.into_iter().next().context("no result")?;
        if let Some(e) = r.error {
            bail!("{e}");
        }
        Ok(r.manifest)
    })();
    match drawn {
        Ok(Some(m)) => {
            let v = &m["views"][0];
            p.file = v["file"].as_str().map(str::to_string);
            p.size = Some([v["width"].as_u64().unwrap_or(0), v["height"].as_u64().unwrap_or(0)]);
            p.name = m["area"]["name"].as_str().map(str::to_string);
        }
        Ok(None) => p.error = Some("cancelled".into()),
        Err(e) => p.error = Some(format!("{e:#}")),
    }
    p
}

/// The comparisons of this run of the app, by the job that made them.
#[derive(Default)]
pub struct Store(Mutex<std::collections::HashMap<u64, Arc<Comparison>>>);

/// The screen's state, beside the app's.
pub fn setup(app: &tauri::App) {
    tauri::Manager::manage(app, Arc::new(Store::default()));
}

/// The branches, tags and recent commits of the repository `repo` is in.
#[tauri::command]
pub async fn git_refs(repo: String) -> Result<Vec<Ref>, String> {
    tauri::async_runtime::spawn_blocking(move || refs(Path::new(repo.trim())).map_err(|e| format!("{e:#}")))
        .await
        .map_err(|e| e.to_string())?
}

/// A job's progress for the page: one per area compared (`compare`), then one per picture (`pictures`).
fn event(id: u64, done: usize, total: usize, area: &str, action: &str, error: Option<String>, extra: Value) -> Value {
    let mut v = json!({"id": id, "done": done, "total": total, "area": area, "action": action, "error": error, "manifest": null});
    if let (Value::Object(m), Value::Object(e)) = (&mut v, extra) {
        m.extend(e);
    }
    v
}

/// Starts a job in the queue: `work` runs on a thread of its own with the cancel flag and a way to say each step done, and its
/// error, if any, ends the job as failed.
fn spawn(
    app: &crate::Shared,
    command: String,
    out: PathBuf,
    request: serde_json::Map<String, Value>,
    work: impl FnOnce(u64, &Cancel, &(dyn Fn(Value) + Sync)) -> Result<()> + Send + 'static,
) -> Result<jobs::State> {
    use tauri::Emitter;
    let id = app.next.fetch_add(1, Ordering::SeqCst) + 1;
    let state = jobs::State {
        id,
        kind: jobs::Kind::Compare,
        areas: Vec::new(),
        command,
        out,
        done: 0,
        state: "running",
        failed: Vec::new(),
        error: None,
        seconds: None,
        request,
    };
    println!("job {id}: {}", state.command);
    crate::lock(&app.jobs).push(state.clone());
    let cancel = Cancel::new();
    crate::lock(&app.cancels).insert(id, cancel.clone());
    let app = app.clone();
    std::thread::Builder::new().name(format!("job {id}")).spawn(move || {
        let started = Instant::now();
        let step = |v: Value| {
            if let Some(j) = crate::lock(&app.jobs).iter_mut().find(|j| j.id == id) {
                j.done = v["done"].as_u64().unwrap_or(0) as usize;
                if let (Some(e), Some(a)) = (v["error"].as_str(), v["area"].as_str()) {
                    j.failed.push((a.to_string(), e.to_string()));
                }
            }
            let _ = app.handle.emit("job-area", &v);
        };
        // (A panic in the library ends the job as failed, not the app.)
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(id, &cancel, &step)))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("the job stopped on an internal error (a panic); see the app's log")));
        let mut list = crate::lock(&app.jobs);
        if let Some(j) = list.iter_mut().find(|j| j.id == id) {
            j.seconds = Some(started.elapsed().as_secs_f64());
            j.state = match &result {
                Err(_) => "failed",
                _ if cancel.is_cancelled() => "cancelled",
                _ => "done",
            };
            j.error = result.err().map(|e| format!("{e:#}"));
            println!("job {id}: {} in {:.1} s", j.state, started.elapsed().as_secs_f64());
            let _ = app.handle.emit("job", &*j);
        }
        crate::lock(&app.cancels).remove(&id);
    })?;
    Ok(state)
}

/// Compares two versions (see [`Spec`]): a job in the queue, one `job-area` event per area with its line as `change`. The
/// comparison is then kept for [`comparison`] and [`compare_pictures`].
#[tauri::command]
pub fn start_compare(app: tauri::State<'_, crate::Shared>, store: tauri::State<'_, Arc<Store>>, spec: Spec) -> Result<jobs::State, String> {
    let app = app.inner().clone();
    let store = store.inner().clone();
    let s = crate::lock(&app.settings).clone();
    let found = crate::settings::find_game(&s);
    let root = found.root.clone().ok_or_else(|| found.problem.clone().unwrap_or_else(|| "the game's folder isn't known".into()))?;
    let request = spec_json(&spec).as_object().cloned().unwrap_or_default();
    let out = app.cache_dir.join("changes").join(short_id(&serde_json::to_vec(&request).unwrap_or_default()));
    let shown_root = if found.by == Some("search") { None } else { Some(root.clone()) };
    let cache_dir = app.cache_dir.clone();
    let app2 = app.clone();
    let what = match spec.kind.as_str() {
        "commits" => format!("comparing {} with {}", spec.ref_a.as_deref().unwrap_or("?"), spec.ref_b.as_deref().unwrap_or("?")),
        _ => "comparing two versions".to_string(),
    };
    spawn(&app, what, out.clone(), request, move |id, cancel, step| {
        let started = Instant::now();
        let base = GameBase { root, user: s.user.clone(), budget: &app2.budget };
        let sides = open(&spec, &base, &cache_dir.join("changes"))?;
        println!("job {id}: both sides opened in {:.2} s", started.elapsed().as_secs_f64());
        let c = Arc::new(Comparison { sides, results: Mutex::new(Vec::new()), out });
        let command = command_line(&c, spec.tolerance_m, shown_root.as_deref());
        if let Some(j) = crate::lock(&app2.jobs).iter_mut().find(|j| j.id == id) {
            j.command = command;
        }
        crate::lock(&store.0).insert(id, c.clone());
        let mut all: Vec<String> = c.sides[0].source.areas().iter().map(|a| a.to_ascii_lowercase()).collect();
        for b in c.sides[1].source.areas() {
            if !all.contains(&b.to_ascii_lowercase()) {
                all.push(b.to_ascii_lowercase());
            }
        }
        let total = all.len();
        let count = AtomicUsize::new(0);
        let o = compare::Options {
            objects: true,
            jobs: s.jobs.max(1),
            tolerance_m: spec.tolerance_m.unwrap_or(compare::TOLERANCE_M),
            cancel: Some(cancel.clone()),
        };
        let done = |r: &AreaChange| {
            let n = count.fetch_add(1, Ordering::Relaxed) + 1;
            let status = serde_json::to_value(r.status).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
            step(event(id, n, total, &r.area, &status, r.error.clone(), json!({"change": r})));
        };
        let a = compare::Side { source: &c.sides[0].source, game: &c.sides[0].game };
        let b = compare::Side { source: &c.sides[1].source, game: &c.sides[1].game };
        *crate::lock(&c.results) = compare::compare(a, b, &o, &done)?;
        Ok(())
    })
    .map_err(|e| format!("{e:#}"))
}

fn spec_json(s: &Spec) -> Value {
    json!({"kind": s.kind, "a": s.a, "b": s.b, "repo": s.repo, "ref_a": s.ref_a, "ref_b": s.ref_b, "haks_a": s.haks_a,
           "haks_b": s.haks_b, "tolerance_m": s.tolerance_m})
}

/// A comparison's two sides and its lines, once its job has ended.
#[tauri::command]
pub fn comparison(store: tauri::State<'_, Arc<Store>>, id: u64) -> Option<Value> {
    let c = crate::lock(&store.0).get(&id).cloned()?;
    let results = crate::lock(&c.results).clone();
    Some(json!({"id": id, "a": c.sides[0].label, "b": c.sides[1].label, "results": results, "old": OLD, "new": NEW}))
}

/// Draws changed area `area` of comparison `id` on both sides: a job, one `job-area` event per picture with it as `picture`.
#[tauri::command]
pub fn compare_pictures(
    app: tauri::State<'_, crate::Shared>,
    store: tauri::State<'_, Arc<Store>>,
    id: u64,
    area: String,
) -> Result<jobs::State, String> {
    let app = app.inner().clone();
    let c = crate::lock(&store.0).get(&id).cloned().ok_or("no such comparison")?;
    let change =
        crate::lock(&c.results).iter().find(|r| r.area == area && r.status == Status::Changed).cloned().ok_or("not a changed area")?;
    let cache = app.cache_dir.join("area-iso");
    let threads = crate::lock(&app.settings).jobs.max(1);
    let size = change.size_m.unwrap_or([10.0, 10.0]);
    let command = format!(
        "nwn-bake area-iso {} {} --view top --scale {} --cache {}   (and the same for A, and each close-up with --region and --mark)",
        word(&c.sides[1].path),
        jobs::word(&area),
        scale_for(size[0].max(size[1]), 1400.0, 1.0, 24.0),
        word(&cache)
    );
    let mut request = serde_json::Map::new();
    request.insert("comparison".into(), json!(id));
    request.insert("area".into(), json!(area));
    let digests = app.digests.clone();
    spawn(&app, command, c.out.join(&area), request, move |job, cancel, step| {
        let total = 2 * (1 + change.regions.len().min(MAX_CLOSE_UPS));
        let count = AtomicUsize::new(0);
        draw(&c, &change, &cache, &digests, threads, cancel, &|p| {
            let n = count.fetch_add(1, Ordering::Relaxed) + 1;
            step(event(job, n, total, &change.area, "rendered", p.error.clone(), json!({"picture": p})));
        });
        Ok(())
    })
    .map_err(|e| format!("{e:#}"))
}

/// Saves a PNG the page made (the body, raw bytes): where the person chooses, or in `NWN_BAKE_APP_SAVE_DIR` when it is set (for
/// the smoke test's pictures). The name the page suggests is in the `name` header. None when the person cancels.
#[tauri::command]
pub async fn save_png(handle: tauri::AppHandle, request: tauri::ipc::Request<'_>) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("the picture's bytes".into()) };
    let name = request.headers().get("name").and_then(|v| v.to_str().ok()).unwrap_or("comparison.png").replace(['/', '\\'], "_");
    let path = match std::env::var_os("NWN_BAKE_APP_SAVE_DIR") {
        Some(d) => Some(PathBuf::from(d).join(&name)),
        None => handle
            .dialog()
            .file()
            .set_title("Save the comparison")
            .set_file_name(&name)
            .add_filter("PNG picture", &["png"])
            .blocking_save_file()
            .and_then(|p| p.into_path().ok()),
    };
    let Some(path) = path else { return Ok(None) };
    std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    println!("saved {}", path.display());
    Ok(Some(path.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hak_folder_gives_its_user_folder() {
        let d = std::env::temp_dir().join(format!("nwn-bake-app-haks-{}", std::process::id()));
        std::fs::create_dir_all(d.join("hak")).unwrap();
        assert_eq!(user_of_hak_folder(&d.join("hak")).unwrap(), d);
        assert_eq!(user_of_hak_folder(&d).unwrap(), d);
        assert!(user_of_hak_folder(&d.join("nothing")).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_commit_is_written_into_the_cache_and_the_repository_left_alone() {
        let d = std::env::temp_dir().join(format!("nwn-bake-app-git-{}", std::process::id()));
        let (repo, cache) = (d.join("repo"), d.join("cache"));
        std::fs::create_dir_all(repo.join("module")).unwrap();
        let g = |args: &[&str]| git(&repo, &[&["-c", "user.name=t", "-c", "user.email=t@invalid"], args].concat()).unwrap();
        g(&["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("module/a.txt"), "one").unwrap();
        g(&["add", "-A"]);
        g(&["commit", "-qm", "one"]);
        std::fs::write(repo.join("module/a.txt"), "two").unwrap();
        g(&["commit", "-qam", "two"]);
        let listed = refs(&repo.join("module")).unwrap();
        assert_eq!(
            listed.iter().map(|r| (r.kind, r.subject.as_str())).collect::<Vec<_>>(),
            [("branch", "two"), ("commit", "two"), ("commit", "one")]
        );
        let (old, commit) = checkout(&repo.join("module"), "main~1", &cache).unwrap();
        assert_eq!(std::fs::read_to_string(old.join("a.txt")).unwrap(), "one");
        assert!(old.starts_with(cache.join("git")) && old.ends_with("module") && commit.len() == 40);
        let (new, _) = checkout(&repo.join("module"), "main", &cache).unwrap();
        assert_eq!(std::fs::read_to_string(new.join("a.txt")).unwrap(), "two");
        assert_eq!(std::fs::read_to_string(repo.join("module/a.txt")).unwrap(), "two", "the working tree is as it was");
        assert!(g(&["status", "--porcelain"]).is_empty());
        assert!(checkout(&repo, "no-such-ref", &cache).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_scales_are_in_half_pixels_and_bounded() {
        assert_eq!(scale_for(160.0, 1400.0, 1.0, 8.0), 8.0);
        assert_eq!(scale_for(320.0, 1400.0, 1.0, 8.0), 4.0);
        assert_eq!(scale_for(300.0, 1400.0, 1.0, 8.0), 4.5);
        assert_eq!(scale_for(20.0, 900.0, 4.0, 24.0), 24.0);
    }
}
