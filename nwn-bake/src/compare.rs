// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Two versions of a module, compared area by area: which areas were added, removed, changed or left as they were, and for a
//! changed one, the rectangles of the ground that differ (game metres, ready for `area-iso --region` and `--mark`).
//!
//! Areas are paired by resref. An area is changed when its scene ([`crate::area::scene()`]) differs, by [`Scene::digest`]: a new
//! script or a renamed tag leaves the pictures as they were, so it is not a change here. Before any scene is built, a quick check:
//! when the `.are` and `.git` are the same GFF (fields in any order) and both games read the same files (the same haks, by
//! content, and the same install), the scenes are the same too, and the area costs no scene build.
//!
//! Where a changed area differs:
//!
//! - **Tiles:** each tile's triangles (the faces its model draws, with their textures' names and pixels, and its water) are hashed
//!   on both sides; a tile whose hash differs is changed. This covers a tile swapped or turned in the `.are` and a tile model or
//!   texture changed in a hak.
//! - **Placeables and doors:** the `.git`'s objects are paired by kind, template resref, tag and appearance. A pair at another place
//!   or bearing has moved (both places are given); a pair whose drawn triangles differ has changed (a new model in a hak); an
//!   object on one side only was added or removed. An object that draws nothing on both sides is left out.
//! - **The whole area:** when its size, tileset, flags or light differ, or the digests differ and nothing above does.
//!
//! Each change's rectangle is the ground its triangles cover (on both sides), clamped to the area. [`AreaChange::regions`] joins
//! the rectangles that overlap, a margin around each, into the close-ups to draw.
//!
//! **Rounding noise:** an object whose place and every drawn corner moved by less than [`Options::tolerance_m`] (1 mm by default)
//! is not a change; a toolset that saves a position again can move it by a hundredth of a millimetre. It is counted in
//! [`AreaChange::ignored`], and an area whose only differences are such moves is unchanged.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use anyhow::{Context, Result};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::area::floor::TILE;
use crate::area::{Part, Scene, SceneOptions, scene};
use crate::control::Cancel;
use crate::game::Game;
use crate::iso::batch::FileDigests;
use crate::iso::region::Region;
use crate::module::{AreaFiles, ModuleSource};
use crate::sync::Recover;

/// The margin, in metres, [`AreaChange::regions`] leaves around each change before joining them.
pub const MARGIN: f32 = 4.0;

/// [`Options::tolerance_m`]'s default: an object moved by less than a millimetre has not moved.
pub const TOLERANCE_M: f32 = 0.001;

/// One side of a comparison: a module and the game opened with its haks.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    /// Where its areas are read from.
    pub source: &'a ModuleSource,
    /// The game its scenes are built in.
    pub game: &'a Game,
}

/// How to compare.
#[derive(Clone, Debug)]
pub struct Options {
    /// The `.git`'s placeables and doors are part of the scene, as [`SceneOptions::objects`].
    pub objects: bool,
    /// How many areas are compared at once (at least 1).
    pub jobs: usize,
    /// An object whose place and every drawn corner moved by less than this, in metres, has not moved (rounding noise); 0 counts
    /// every move.
    pub tolerance_m: f32,
    /// When set, no area is started after it is: the areas not started are left out of the results.
    pub cancel: Option<Cancel>,
}

impl Default for Options {
    fn default() -> Self {
        Options { objects: true, jobs: 4, tolerance_m: TOLERANCE_M, cancel: None }
    }
}

/// What became of an area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// In B only.
    Added,
    /// In A only.
    Removed,
    /// In both, the same scene.
    Unchanged,
    /// In both, another scene.
    Changed,
    /// It could not be read or its scene could not be built on a side ([`AreaChange::error`] says why).
    Failed,
}

/// How an unchanged or changed area was found to be so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// Its files were the same GFF and the games read the same files: no scene was built.
    Files,
    /// Both scenes were built and their digests compared.
    Scene,
}

/// What a change is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Subject {
    /// The whole area: its size, tileset, flags or light, or a difference no tile or object explains.
    Area,
    /// One tile.
    Tile,
    /// A placeable of the `.git`.
    Placeable,
    /// A door of the `.git`.
    Door,
}

/// What happened to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    /// In B only.
    Added,
    /// In A only.
    Removed,
    /// At another place or bearing (and perhaps drawn differently too).
    Moved,
    /// In the same place, drawn differently.
    Changed,
}

/// Where an object of the `.git` is: its place in game metres and its bearing in radians.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Placed {
    /// X, Y and Z, in game metres.
    pub at: [f32; 3],
    /// Its bearing, radians counter-clockwise from east.
    pub bearing: f32,
}

/// One thing that differs in a changed area.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    /// What it is about.
    pub subject: Subject,
    /// What happened to it.
    pub what: What,
    /// A tile's index in the `.are`'s `Tile_List` (row by row from the south-west), or an object's index in A's `.git` list.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index_a: Option<usize>,
    /// The same in B.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index_b: Option<usize>,
    /// An object's template resref (lower case; empty when it has none).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resref: Option<String>,
    /// An object's tag.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// An object's place in A.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub a: Option<Placed>,
    /// An object's place in B.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub b: Option<Placed>,
    /// The ground it covers on either side, game metres: `[x0, y0, x1, y1]`, south-west corner first.
    pub rect: [f32; 4],
}

/// An area, compared.
#[derive(Clone, Debug, Serialize)]
pub struct AreaChange {
    /// The area's resref, lower case.
    pub area: String,
    /// What became of it.
    pub status: Status,
    /// How an unchanged or changed area was found to be so; None for the others.
    pub by: Option<By>,
    /// A's scene digest, when A's scene was built.
    pub digest_a: Option<String>,
    /// B's scene digest, when B's scene was built.
    pub digest_b: Option<String>,
    /// Its size in metres (B's; A's when it was removed or B's could not be read).
    pub size_m: Option<[f32; 2]>,
    /// What differs, for a changed area: the whole area first if it is that, then tiles in `Tile_List` order, then placeables
    /// and doors.
    pub changes: Vec<Change>,
    /// The close-ups to draw for a changed area: the changes' rectangles, [`MARGIN`] larger on every side, those that overlap
    /// joined, clamped to the area; `[x0, y0, x1, y1]` each, south-west corner first. Ordered by their south-west corner.
    pub regions: Vec<[f32; 4]>,
    /// Why a failed area failed.
    pub error: Option<String>,
    /// How many objects moved by less than [`Options::tolerance_m`] and are not counted as changes. An unchanged area with
    /// some has digests that differ only by them.
    pub ignored: usize,
    /// How long it took, in seconds.
    pub seconds: f64,
}

/// Compares every area of `a` with the area of `b` with the same resref, `o.jobs` areas at a time. The results come in A's area
/// order, then the areas only B has, in B's order; `done` is called once per area as it finishes, from the thread that compared
/// it. Fails only when the games' files can't be compared; an area that fails is [`Status::Failed`].
pub fn compare(a: Side<'_>, b: Side<'_>, o: &Options, done: &(dyn Fn(&AreaChange) + Sync)) -> Result<Vec<AreaChange>> {
    let same_game = same_files(a.game, b.game);
    let (in_a, in_b) = (a.source.areas(), b.source.areas());
    let lower_a: Vec<String> = in_a.iter().map(|r| r.to_ascii_lowercase()).collect();
    let lower_b: Vec<String> = in_b.iter().map(|r| r.to_ascii_lowercase()).collect();
    let mut work: Vec<(String, bool, bool)> = lower_a.iter().map(|r| (r.clone(), true, lower_b.contains(r))).collect();
    work.extend(lower_b.iter().filter(|r| !lower_a.contains(r)).map(|r| (r.clone(), false, true)));
    let results: Mutex<Vec<Option<AreaChange>>> = Mutex::new(vec![None; work.len()]);
    let next = AtomicUsize::new(0);
    // (Each area's textures are decoded on a few threads; several areas at once share the cores.)
    let threads = (std::thread::available_parallelism().map_or(4, std::num::NonZero::get) / o.jobs.max(1)).clamp(1, 8);
    let scene_o = SceneOptions { objects: o.objects, threads };
    std::thread::scope(|s| {
        for _ in 0..o.jobs.max(1) {
            s.spawn(|| {
                loop {
                    if o.cancel.as_ref().is_some_and(Cancel::is_cancelled) {
                        break;
                    }
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((resref, has_a, has_b)) = work.get(i) else { break };
                    let started = Instant::now();
                    let r = crate::sync::caught(|| one(a, b, resref, *has_a, *has_b, same_game, &scene_o, o.tolerance_m))
                        .and_then(|r| r)
                        .unwrap_or_else(|e| failed(resref, format!("{e:#}")));
                    let mut r = r;
                    r.seconds = started.elapsed().as_secs_f64();
                    done(&r);
                    results.locked()[i] = Some(r);
                }
            });
        }
    });
    Ok(results.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner).into_iter().flatten().collect())
}

fn failed(resref: &str, error: String) -> AreaChange {
    AreaChange {
        area: resref.to_string(),
        status: Status::Failed,
        by: None,
        digest_a: None,
        digest_b: None,
        size_m: None,
        changes: Vec::new(),
        regions: Vec::new(),
        error: Some(error),
        ignored: 0,
        seconds: 0.0,
    }
}

/// Whether the two games read the same files: the same layers, and each layer's file or folder the same by content (a hak's
/// SHA-256; a folder's names, sizes and times; the install's key file and the talk table). Layers at the same paths are taken as
/// the same without reading them.
fn same_files(a: &Game, b: &Game) -> bool {
    let layers = |g: &Game| -> Vec<(String, String, Option<std::path::PathBuf>)> {
        let mut v: Vec<_> = g
            .data
            .resman
            .layers()
            .iter()
            .map(|l| {
                let path = l.container.watched().map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()));
                (l.label.clone(), format!("{:?}", l.class), path)
            })
            .collect();
        v.push((String::new(), "root".into(), std::fs::canonicalize(&g.install().root).ok()));
        v.push((String::new(), "tlk".into(), g.tlk_path().map(std::path::Path::to_path_buf)));
        v
    };
    if layers(a) == layers(b) {
        return true;
    }
    let files = FileDigests::at(None);
    let threads = std::thread::available_parallelism().map_or(4, std::num::NonZero::get).min(8);
    crate::iso::batch::game_files(a, &files, threads) == crate::iso::batch::game_files(b, &files, threads)
}

/// One area, compared.
#[expect(clippy::too_many_arguments, reason = "one call site, each argument a plain part of the work")]
fn one(
    a: Side<'_>,
    b: Side<'_>,
    resref: &str,
    has_a: bool,
    has_b: bool,
    same_game: bool,
    o: &SceneOptions,
    tolerance: f32,
) -> Result<AreaChange> {
    let read = |s: Side<'_>, has: bool| -> Result<Option<AreaFiles>> { has.then(|| s.source.area(resref)).transpose() };
    let (fa, fb) = (read(a, has_a).context("A")?, read(b, has_b).context("B")?);
    let size = |f: &Option<AreaFiles>| f.as_ref().and_then(|f| crate::area::size_of(f).ok());
    let mut r = AreaChange {
        area: resref.to_string(),
        status: Status::Unchanged,
        by: None,
        digest_a: None,
        digest_b: None,
        size_m: size(&fb).or_else(|| size(&fa)),
        changes: Vec::new(),
        regions: Vec::new(),
        error: None,
        ignored: 0,
        seconds: 0.0,
    };
    let (fa, fb) = match (fa, fb) {
        (Some(fa), Some(fb)) => (fa, fb),
        (None, _) => {
            r.status = Status::Added;
            return Ok(r);
        }
        (_, None) => {
            r.status = Status::Removed;
            return Ok(r);
        }
    };
    let git_same = match (&fa.git, &fb.git) {
        (Some(x), Some(y)) => same_gff(x, y),
        (None, None) => true,
        _ => false,
    };
    if same_game && git_same && same_gff(&fa.are, &fb.are) {
        r.by = Some(By::Files);
        return Ok(r);
    }
    let sa = scene(a.game, &fa, o).context("A's scene")?;
    let sb = scene(b.game, &fb, o).context("B's scene")?;
    r.by = Some(By::Scene);
    let (da, db) = (sa.digest(), sb.digest());
    let differ = da != db;
    r.digest_a = Some(da);
    r.digest_b = Some(db);
    if differ {
        let (changes, ignored) = changes(&fa, &fb, &sa, &sb, tolerance);
        r.ignored = ignored;
        if !changes.is_empty() {
            r.status = Status::Changed;
            r.regions = regions(&changes, sb.size());
            r.changes = changes;
        }
    }
    Ok(r)
}

/// Whether two GFFs hold the same, whatever the order of their fields (the game looks fields up by label; nasher's JSON keeps
/// them sorted, the toolset's binary does not).
fn same_gff(a: &mg_gff::Gff, b: &mg_gff::Gff) -> bool {
    a == b || sorted(a) == sorted(b)
}

fn sorted(g: &mg_gff::Gff) -> mg_gff::Gff {
    fn sort(s: &mut mg_gff::Struct) {
        s.fields.sort_by(|a, b| a.label.as_bytes().cmp(b.label.as_bytes()));
        for f in &mut s.fields {
            match &mut f.value {
                mg_gff::Value::Struct(c) => sort(c),
                mg_gff::Value::List(items) => items.iter_mut().for_each(sort),
                _ => {}
            }
        }
    }
    let mut g = g.clone();
    sort(&mut g.root);
    g
}

/// A rectangle being grown: x0, y0, x1, y1; empty until a point is added.
#[derive(Clone, Copy, Debug)]
struct Bounds([f32; 4]);

impl Bounds {
    const EMPTY: Bounds = Bounds([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY]);

    fn add(&mut self, x: f32, y: f32) {
        let b = &mut self.0;
        (b[0], b[1], b[2], b[3]) = (b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y));
    }

    fn join(self, o: Bounds) -> Bounds {
        let (a, b) = (self.0, o.0);
        Bounds([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
    }

    fn is_empty(self) -> bool {
        self.0[0] > self.0[2]
    }

    /// Clamped to an area of `size` metres; a rectangle with no area is given half a metre around its middle.
    fn clamped(self, size: [f32; 2]) -> [f32; 4] {
        let mut b = self.0;
        for k in 0..2 {
            if b[k + 2] - b[k] < 1.0 {
                let mid = (b[k] + b[k + 2]) / 2.0;
                (b[k], b[k + 2]) = (mid - 0.5, mid + 0.5);
            }
            b[k] = b[k].clamp(0.0, size[k]);
            b[k + 2] = b[k + 2].clamp(0.0, size[k]);
        }
        b
    }
}

/// What each part of a scene draws: a hash of its triangles (corners, texture coordinates, chasm flag, and its texture's name and
/// pixels) and the ground they cover. Water goes to the tile its middle is on.
struct Parts {
    tiles: Vec<(Sha256, Bounds)>,
    objects: BTreeMap<(bool, u32), Drawn>,
}

/// What an object draws: the hash of its triangles, the ground they cover, and for the rounding check its corners apart from the
/// rest (a hash of the texture coordinates, textures and chasm flags; the corners themselves).
#[derive(Clone, Default)]
struct Drawn {
    hash: Sha256,
    bounds: Bounds,
    rest: Sha256,
    corners: Vec<f32>,
}

impl Default for Bounds {
    fn default() -> Self {
        Bounds::EMPTY
    }
}

fn parts(s: &Scene) -> Parts {
    let textures: Vec<[u8; 32]> = s
        .textures
        .iter()
        .map(|t| {
            let mut h = Sha256::new();
            h.update(t.name.as_bytes());
            h.update([0]);
            if let Some(m) = &t.image {
                let base = &m.levels[0];
                h.update((base.width as u64).to_le_bytes());
                h.update((base.height as u64).to_le_bytes());
                h.update(&base.rgba);
            }
            h.finalize().into()
        })
        .collect();
    let [w, rows] = s.tiles.map(|n| n as usize);
    let mut p = Parts { tiles: vec![(Sha256::new(), Bounds::EMPTY); w * rows], objects: BTreeMap::new() };
    let floats = |h: &mut Sha256, v: &[f32]| v.iter().for_each(|x| h.update(x.to_bits().to_le_bytes()));
    for t in &s.triangles {
        let texture = textures.get(t.texture as usize).copied().unwrap_or_default();
        let object = match t.part {
            Part::Tile(i) => {
                let Some((h, b)) = p.tiles.get_mut(i as usize) else { continue };
                floats(h, t.p.as_flattened());
                floats(h, t.uv.as_flattened());
                h.update(texture);
                h.update([u8::from(t.chasm)]);
                t.p.iter().for_each(|v| b.add(v[0], v[1]));
                continue;
            }
            Part::Placeable(i) => (false, i),
            Part::Door(i) => (true, i),
        };
        let d = p.objects.entry(object).or_default();
        floats(&mut d.hash, t.p.as_flattened());
        floats(&mut d.hash, t.uv.as_flattened());
        d.hash.update(texture);
        d.hash.update([u8::from(t.chasm)]);
        t.p.iter().for_each(|v| d.bounds.add(v[0], v[1]));
        floats(&mut d.rest, t.uv.as_flattened());
        d.rest.update(texture);
        d.rest.update([u8::from(t.chasm)]);
        d.corners.extend_from_slice(t.p.as_flattened());
    }
    for t in &s.water {
        let (x, y) = ((t[0][0] + t[1][0] + t[2][0]) / 3.0, (t[0][1] + t[1][1] + t[2][1]) / 3.0);
        let (c, r) = ((x / TILE).floor(), (y / TILE).floor());
        if c < 0.0 || r < 0.0 || c as usize >= w || r as usize >= rows {
            continue;
        }
        let (h, b) = &mut p.tiles[r as usize * w + c as usize];
        h.update(b"water");
        floats(h, t.as_flattened());
        t.iter().for_each(|v| b.add(v[0], v[1]));
    }
    p
}

/// An object of a `.git`, as it is paired.
struct Object {
    door: bool,
    index: usize,
    resref: String,
    tag: String,
    appearance: u32,
    placed: Placed,
    /// What it draws (None when it draws nothing).
    drawn: Option<([u8; 32], Bounds)>,
    /// What it draws apart from its corners, and its corners (None when it draws nothing).
    shape: Option<([u8; 32], Vec<f32>)>,
}

impl Object {
    /// Whether `o` is this object moved by less than `tolerance` metres: its place and every corner it draws.
    fn near(&self, o: &Object, tolerance: f32) -> bool {
        let close = |a: &[f32], b: &[f32]| a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < tolerance);
        let same_shape = match (&self.shape, &o.shape) {
            (Some((ra, ca)), Some((rb, cb))) => ra == rb && close(ca, cb),
            (None, None) => true,
            _ => false,
        };
        tolerance > 0.0 && close(&self.placed.at, &o.placed.at) && same_shape
    }
}

fn objects(f: &AreaFiles, p: &Parts) -> Vec<Object> {
    let Some(git) = &f.git else { return Vec::new() };
    let mut out = Vec::new();
    for (list, door) in [("Placeable List", false), ("Door List", true)] {
        for (index, s) in git.root.list(list).unwrap_or(&[]).iter().enumerate() {
            let fl = |l: &str| s.float(l).unwrap_or(0.0);
            let d = p.objects.get(&(door, index as u32));
            let drawn = d.map(|d| (d.hash.clone().finalize().into(), d.bounds));
            let shape = d.map(|d| (d.rest.clone().finalize().into(), d.corners.clone()));
            out.push(Object {
                door,
                index,
                resref: s.resref("TemplateResRef").map_or_default(|r| r.to_string().to_ascii_lowercase()),
                tag: s.string("Tag").map_or_default(|b| String::from_utf8_lossy(b).trim().to_string()),
                appearance: s.integer("Appearance").and_then(|a| u32::try_from(a).ok()).unwrap_or(u32::MAX),
                placed: Placed { at: [fl("X"), fl("Y"), fl("Z")], bearing: fl("Bearing") },
                drawn,
                shape,
            });
        }
    }
    out
}

/// What differs between two scenes of an area (whose digests differ), and how many objects moved by less than `tolerance`. When
/// such moves are all there is, no change.
fn changes(fa: &AreaFiles, fb: &AreaFiles, sa: &Scene, sb: &Scene, tolerance: f32) -> (Vec<Change>, usize) {
    let size = [sa.size()[0].max(sb.size()[0]), sa.size()[1].max(sb.size()[1])];
    let whole = |out: &mut Vec<Change>| {
        out.push(Change {
            subject: Subject::Area,
            what: What::Changed,
            index_a: None,
            index_b: None,
            resref: None,
            tag: None,
            a: None,
            b: None,
            rect: [0.0, 0.0, size[0], size[1]],
        });
    };
    let mut out = Vec::new();
    let (pa, pb) = (parts(sa), parts(sb));
    let same_ground = sa.tiles == sb.tiles && sa.tileset == sb.tileset;
    if !same_ground || sa.flags != sb.flags || sa.light != sb.light || sa.tileset_interior != sb.tileset_interior {
        whole(&mut out);
    }
    if same_ground {
        for (i, ((ha, ba), (hb, bb))) in pa.tiles.iter().zip(&pb.tiles).enumerate() {
            if ha.clone().finalize() == hb.clone().finalize() {
                continue;
            }
            let w = sa.tiles[0] as usize;
            let (c, r) = ((i % w) as f32, (i / w) as f32);
            let square = Bounds([c * TILE, r * TILE, (c + 1.0) * TILE, (r + 1.0) * TILE]);
            out.push(Change {
                subject: Subject::Tile,
                what: What::Changed,
                index_a: Some(i),
                index_b: Some(i),
                resref: None,
                tag: None,
                a: None,
                b: None,
                rect: square.join(*ba).join(*bb).clamped(size),
            });
        }
    }
    let (objects, ignored) = object_changes(objects(fa, &pa), objects(fb, &pb), size, tolerance);
    out.extend(objects);
    if out.is_empty() && ignored == 0 {
        whole(&mut out);
    }
    (out, ignored)
}

/// Pairs the objects of two `.git`s and says what differs (see the module documentation).
fn object_changes(a: Vec<Object>, b: Vec<Object>, size: [f32; 2], tolerance: f32) -> (Vec<Change>, usize) {
    let key = |o: &Object| (o.door, o.resref.clone(), o.tag.clone(), o.appearance);
    let mut b: Vec<Option<Object>> = b.into_iter().map(Some).collect();
    let mut left_a = Vec::new();
    let mut ignored = 0;
    // (First the objects that are the same on both sides, so a moved one is not paired with its unmoved twin; then those moved
    // by rounding noise.)
    for oa in a {
        let same = b.iter().position(|ob| {
            ob.as_ref().is_some_and(|ob| key(ob) == key(&oa) && ob.placed == oa.placed && ob.drawn.map(|d| d.0) == oa.drawn.map(|d| d.0))
        });
        let near = || b.iter().position(|ob| ob.as_ref().is_some_and(|ob| key(ob) == key(&oa) && oa.near(ob, tolerance)));
        match (same, same.is_none().then(near).flatten()) {
            (Some(j), _) => b[j] = None,
            (None, Some(j)) => {
                b[j] = None;
                if oa.drawn.is_some() {
                    ignored += 1;
                }
            }
            (None, None) => left_a.push(oa),
        }
    }
    let mut out = Vec::new();
    let bounds = |o: &Object| o.drawn.map_or_else(|| Bounds([o.placed.at[0], o.placed.at[1], o.placed.at[0], o.placed.at[1]]), |d| d.1);
    let change = |what: What, oa: Option<&Object>, ob: Option<&Object>| {
        let o = oa.or(ob).expect("one side at least");
        let rect = oa.map_or(Bounds::EMPTY, bounds).join(ob.map_or(Bounds::EMPTY, bounds));
        Change {
            subject: if o.door { Subject::Door } else { Subject::Placeable },
            what,
            index_a: oa.map(|o| o.index),
            index_b: ob.map(|o| o.index),
            resref: Some(o.resref.clone()),
            tag: Some(o.tag.clone()),
            a: oa.map(|o| o.placed),
            b: ob.map(|o| o.placed),
            rect: if rect.is_empty() { [0.0; 4] } else { rect.clamped(size) },
        }
    };
    for oa in &left_a {
        // (The nearest of the same kind, resref, tag and appearance.)
        let d = |ob: &Object| (0..2).map(|k| (ob.placed.at[k] - oa.placed.at[k]).powi(2)).sum::<f32>();
        let near = b
            .iter()
            .enumerate()
            .filter_map(|(j, ob)| ob.as_ref().filter(|ob| key(ob) == key(oa)).map(|ob| (j, d(ob))))
            .min_by(|x, y| x.1.total_cmp(&y.1))
            .map(|(j, _)| j);
        match near.and_then(|j| b[j].take()) {
            Some(ob) => {
                if oa.drawn.is_none() && ob.drawn.is_none() {
                    continue;
                }
                let what = if ob.placed == oa.placed { What::Changed } else { What::Moved };
                out.push(change(what, Some(oa), Some(&ob)));
            }
            None if oa.drawn.is_some() => out.push(change(What::Removed, Some(oa), None)),
            None => {}
        }
    }
    for ob in b.iter().flatten().filter(|o| o.drawn.is_some()) {
        out.push(change(What::Added, None, Some(ob)));
    }
    out.sort_by_key(|c| (c.subject == Subject::Door, c.index_a.or(c.index_b)));
    (out, ignored)
}

/// The close-ups for `changes` in an area of `size` metres: see [`AreaChange::regions`].
pub fn regions(changes: &[Change], size: [f32; 2]) -> Vec<[f32; 4]> {
    let mut rects: Vec<[f32; 4]> =
        changes.iter().map(|c| [c.rect[0] - MARGIN, c.rect[1] - MARGIN, c.rect[2] + MARGIN, c.rect[3] + MARGIN]).collect();
    let overlap = |a: &[f32; 4], b: &[f32; 4]| a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3];
    loop {
        let mut joined = false;
        let mut i = 0;
        while i < rects.len() {
            let mut j = i + 1;
            while j < rects.len() {
                if overlap(&rects[i], &rects[j]) {
                    let o = rects.swap_remove(j);
                    let r = &mut rects[i];
                    *r = [r[0].min(o[0]), r[1].min(o[1]), r[2].max(o[2]), r[3].max(o[3])];
                    joined = true;
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
        if !joined {
            break;
        }
    }
    let mut out: Vec<[f32; 4]> =
        rects.into_iter().filter_map(|r| Region::new([r[0], r[1]], [r[2], r[3]]).ok()?.clamp(size)).map(Region::corners).collect();
    out.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    out
}
