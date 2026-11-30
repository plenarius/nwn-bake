// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Screen 6, characters (desktop only: it needs wgpu). A character is held as one creature file: a `.bic` or `.utc` opened, a
//! module's creature blueprint, or one described as `scene`'s `character` object ([`nwn_bake::scene::Character`]). Its equipped
//! items are read once, when it opens, and put in the file whole, as a `.bic` holds them: an edit is then a field of the creature
//! or of its armour and cloak, and every later step needs no item lookup.
//!
//! After an edit the page is given the look again ([`nwn_bake::look::ensure`]): a part's file is named for its meshes, so only a
//! part that changed is made, and a recolour makes nothing (the page colours the PLT itself). Portraits and turntables are drawn
//! by `scene` from the same file. A turntable is drawn on a transparent background and cut to the box round the character's
//! pixels in every frame, so a slim figure does not sit in the wide frame that fits it from every side.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use mg_core::{ResRef, ResType};
use mg_gff::{Gff, Struct, Value};
use mg_resman::ResKey;
use mg_rules::GameData;
use mg_rules::models::BODY_PARTS;
use nwn_bake::creature::Gpu;
use nwn_bake::game::{Game, GameOptions, Haks, Tlk};
use nwn_bake::items::{Items, MissingItem, slot_name};
use nwn_bake::look::Look;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use tauri::Manager;

use crate::{App, lock};

/// The equipment slots an edit reaches (`Equip_ItemList` struct ids).
const CHEST: u32 = 0x2;
const CLOAK: u32 = 0x40;

/// The body's colour fields, by layer.
const BODY_COLOURS: [(&str, &str); 4] =
    [("skin", "Color_Skin"), ("hair", "Color_Hair"), ("tattoo1", "Color_Tattoo1"), ("tattoo2", "Color_Tattoo2")];

/// An armour's and a cloak's colour fields, by layer.
const ITEM_COLOURS: [(&str, &str); 6] = [
    ("metal1", "Metal1Color"),
    ("metal2", "Metal2Color"),
    ("cloth1", "Cloth1Color"),
    ("cloth2", "Cloth2Color"),
    ("leather1", "Leather1Color"),
    ("leather2", "Leather2Color"),
];

/// The screen's state, kept by the app beside its own.
#[derive(Default)]
pub struct Characters {
    gpu: Mutex<Option<Arc<Gpu>>>,
    /// The game for characters when no module is open: the install, no haks.
    bare: Mutex<Option<Arc<Game>>>,
    current: Mutex<Option<Current>>,
}

/// The character on the screen.
struct Current {
    gff: Gff,
    /// What it is, for the page and the file names.
    label: String,
    anim: String,
    t: f32,
    missing_items: Vec<MissingItem>,
    looked_in: Vec<String>,
}

/// Where a character comes from.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "lowercase", tag = "from")]
pub enum Source {
    /// A `.bic`, a `.utc` or nwn_gff's `.utc.json`.
    File { path: PathBuf },
    /// A creature blueprint of the open module.
    Blueprint { resref: String },
    /// `scene`'s `character` object.
    Describe { character: Json },
}

/// An edit: a part number or a colour.
#[derive(Clone, Debug, Deserialize)]
pub struct Edit {
    /// `head`, `body` (a body part), `armour` (an armour part), `robe`, `cloak` or `colour`.
    pub kind: String,
    /// The part (`chest`, `shinl`...) or the colour layer (`skin`, `metal1`...); not used for `head`, `robe` and `cloak`.
    #[serde(default)]
    pub part: String,
    /// The number.
    pub value: u16,
}

/// What the page shows of a character.
#[derive(Clone, Debug, Serialize)]
pub struct State {
    /// What it is.
    pub label: String,
    /// The look: its parts, each with its file in `dir` and its colours.
    pub look: Look,
    /// The parts folder (`chunk/`, `tex/`, `plt/`, `palette/`).
    pub dir: PathBuf,
    /// The numbers an edit changes: `head`, `body` and `armour` by part, `robe`, `cloak` and `colours` by layer. `armour`, `robe`
    /// and `cloak` are None when it wears none.
    pub fields: Json,
    /// The animations its skeleton has (its supermodels' too), each with its length in seconds.
    pub anims: Vec<(String, f32)>,
    /// Equipped items not found, by slot.
    pub missing_items: Vec<MissingItem>,
    /// Where they were looked for, in order.
    pub looked_in: Vec<String>,
    /// Seconds to make the look.
    pub seconds: f64,
    /// Parts whose files were made for this answer (the others were there).
    pub made: usize,
    /// The `nwn-bake` command that makes the same look, from the character's file as the app keeps it.
    pub command: String,
}

impl Characters {
    fn gpu(&self) -> Result<Arc<Gpu>> {
        let mut g = lock(&self.gpu);
        if g.is_none() {
            *g = Some(Arc::new(nwn_bake::creature::gpu().context("no GPU and no software adapter (Mesa lavapipe) either")?));
        }
        Ok(g.clone().expect("set above"))
    }
}

/// The game characters are drawn with: the open module's, else the install's alone.
fn game(app: &App, ch: &Characters) -> Result<Arc<Game>> {
    if let Some(m) = lock(&app.module).as_ref() {
        return Ok(m.game.clone());
    }
    let mut bare = lock(&ch.bare);
    if let Some(g) = bare.as_ref() {
        return Ok(g.clone());
    }
    let s = lock(&app.settings).clone();
    let found = crate::settings::find_game(&s);
    let Some(root) = found.root else { bail!("{}", found.problem.unwrap_or_else(|| "the game's folder isn't known".into())) };
    let g = Arc::new(nwn_bake::game::open_in(
        &GameOptions { root: Some(root), user: s.user.clone(), haks: Haks::List(Vec::new()), tlk: Tlk::given_or_module(None, None) },
        &app.budget,
    )?);
    *bare = Some(g.clone());
    Ok(g)
}

fn dir(app: &App) -> PathBuf {
    app.cache_dir.join("characters")
}

/// The open module's creature blueprints: resref, name and tag, by resref.
pub fn blueprints(app: &App) -> Result<Vec<Json>> {
    let opened = lock(&app.module).clone().context("open a module first")?;
    let Some(m) = opened.source.module() else { return Ok(Vec::new()) };
    let mut out: Vec<Json> = m
        .keys_of(ResType::UTC)
        .filter_map(|k| {
            let gff = m.gff(k)?.ok()?;
            let name = ["FirstName", "LastName"]
                .iter()
                .filter_map(|f| gff.root.locstring(f).and_then(|n| opened.game.locstring(n)))
                .map(|n| n.trim().to_string())
                .filter(|n| !n.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            Some(json!({ "resref": k.resref.to_string().to_ascii_lowercase(), "name": name, "tag": text(&gff.root, "Tag") }))
        })
        .collect();
    out.sort_by(|a, b| a["resref"].as_str().cmp(&b["resref"].as_str()));
    Ok(out)
}

fn text(s: &Struct, label: &str) -> String {
    s.string(label).map_or_default(|b| String::from_utf8_lossy(b).into_owned())
}

/// Opens a character, its items put in it whole; answers what the page shows.
pub fn open(app: &App, ch: &Characters, source: Source) -> Result<State> {
    let game = game(app, ch)?;
    let module = lock(&app.module).clone();
    let (mut gff, label) = match &source {
        Source::File { path } => {
            let gff = nwn_bake::module::read_gff(path).or_else(|_| {
                Gff::read(&std::fs::read(path).with_context(|| format!("reading {}", path.display()))?).map_err(anyhow::Error::from)
            })?;
            let name = path.file_name().map_or_default(|n| n.to_string_lossy().into_owned());
            (gff, name)
        }
        Source::Blueprint { resref } => {
            let m = module.as_ref().and_then(|m| m.source.module().map(|_| m.clone())).context("open a module first")?;
            let key = ResKey::new(ResRef::from_str(resref).map_err(|_| anyhow::anyhow!("{resref}: not a resref"))?, ResType::UTC);
            let gff = m.source.module().and_then(|md| md.gff(&key)).with_context(|| format!("the module has no {resref}.utc"))??;
            (gff, format!("{resref}.utc"))
        }
        Source::Describe { character } => {
            let c: nwn_bake::scene::Character = serde_json::from_value(character.clone()).context("the description")?;
            let mut gff = Gff::new(*b"UTC ");
            gff.root = c.to_utc(&game)?;
            (gff, c.describe())
        }
    };
    let module_items = module.as_ref().and_then(|m| m.source.module().map(|_| m.clone()));
    let mut looked_in = Vec::new();
    if let Some(m) = &module_items {
        looked_in.push(format!("the module ({})", m.path.display()));
    }
    let haks = module.as_ref().map_or_default(|m| m.source.haks().to_vec());
    if !haks.is_empty() {
        looked_in.push(format!("its haks: {}", haks.join(", ")));
    }
    looked_in.push("the game's override and install".into());
    let mut missing = Vec::new();
    let items = Items::game();
    // Looked up first, then put in: whether the creature may wear an item is read from the creature as it is.
    let mut found_items: Vec<(usize, Gff)> = Vec::new();
    for (i, slot) in gff.root.list("Equip_ItemList").unwrap_or(&[]).iter().enumerate() {
        let Some(resref) = slot.resref("EquippedRes").filter(|r| !r.is_empty()) else { continue };
        let name = resref.to_string().to_ascii_lowercase();
        let from_module = module_items
            .as_ref()
            .and_then(|m| m.source.module()?.gff(&ResKey::new(resref, ResType::UTI)))
            .map(|r| r.map_err(anyhow::Error::from));
        let found = match from_module {
            Some(r) => r.map(Some),
            None => items.find(&game, &name),
        };
        match found {
            // (The game takes off what the creature may not wear as it loads it, so it is drawn without it.)
            Ok(Some(item)) => match game.wear_problem(&gff.root, &item.root) {
                Some(p) => missing.push(MissingItem {
                    slot: slot_name(slot.id),
                    resref: name,
                    error: None,
                    taken_off: Some(game.wear_problem_text(&p)),
                }),
                None => found_items.push((i, item)),
            },
            Ok(None) => missing.push(MissingItem { slot: slot_name(slot.id), resref: name, error: None, taken_off: None }),
            Err(e) => missing.push(MissingItem { slot: slot_name(slot.id), resref: name, error: Some(format!("{e:#}")), taken_off: None }),
        }
    }
    if let Some(list) = gff.root.list_mut("Equip_ItemList") {
        for (i, item) in found_items {
            let id = list[i].id;
            list[i] = item.root;
            list[i].id = id;
        }
        // (An item left out is dropped, as the engine draws the creature without it.)
        list.retain(|s| s.resref("EquippedRes").is_none_or(|r| r.is_empty()));
    }
    let cur = Current { gff, label, anim: "pause1".into(), t: 0.0, missing_items: missing, looked_in };
    let state = look_of(app, ch, &game, &cur)?;
    *lock(&ch.current) = Some(cur);
    Ok(state)
}

/// Applies `edits` and a pose to the character on the screen; answers what the page shows.
pub fn edit(app: &App, ch: &Characters, edits: &[Edit], anim: Option<String>, t: Option<f32>) -> Result<State> {
    let game = game(app, ch)?;
    let mut cur = lock(&ch.current);
    let cur = cur.as_mut().context("no character is open")?;
    for e in edits {
        apply(&mut cur.gff.root, e)?;
    }
    if let Some(a) = anim {
        cur.anim = a;
    }
    if let Some(t) = t {
        cur.t = t.max(0.0);
    }
    look_of(app, ch, &game, cur)
}

/// A part number field, its EE twin (`x<label>`, a WORD) first.
fn number(s: &Struct, label: &str) -> Option<u16> {
    let wide = mg_rules::items::wide_label(label);
    s.integer(&wide).or_else(|| s.integer(label)).and_then(|n| u16::try_from(n).ok())
}

fn set_number(s: &mut Struct, label: &str, n: u16) {
    s.set(label, Value::Byte(n.min(255) as u8));
    let wide = mg_rules::items::wide_label(label);
    if n > 255 || s.contains(&wide) {
        s.set(&wide, Value::Word(n));
    }
}

fn slot_mut(root: &mut Struct, id: u32) -> Option<&mut Struct> {
    root.list_mut("Equip_ItemList")?.iter_mut().find(|s| s.id == id)
}

fn slot(root: &Struct, id: u32) -> Option<&Struct> {
    root.list("Equip_ItemList")?.iter().find(|s| s.id == id)
}

/// `BODY_PARTS`' row for `part`, by its name in the models (`chest`, `shinl`).
fn body_part(part: &str) -> Result<(&'static str, &'static str, &'static str)> {
    BODY_PARTS.iter().find(|(m, _, _)| *m == part).copied().with_context(|| format!("{part}: not a body part"))
}

fn apply(root: &mut Struct, e: &Edit) -> Result<()> {
    match e.kind.as_str() {
        "head" => set_number(root, "Appearance_Head", e.value),
        "body" => set_number(root, body_part(&e.part)?.1, e.value),
        "armour" => set_number(slot_mut(root, CHEST).context("it wears no armour")?, body_part(&e.part)?.2, e.value),
        "robe" => set_number(slot_mut(root, CHEST).context("it wears no armour")?, "ArmorPart_Robe", e.value),
        "cloak" => set_number(slot_mut(root, CLOAK).context("it wears no cloak")?, "ModelPart1", e.value),
        "colour" => {
            let c = Value::Byte(u8::try_from(e.value).context("a colour is 0 to 175")?);
            if let Some((_, f)) = BODY_COLOURS.iter().find(|(n, _)| *n == e.part) {
                root.set(f, c);
            } else if let Some((_, f)) = ITEM_COLOURS.iter().find(|(n, _)| *n == e.part) {
                for id in [CHEST, CLOAK] {
                    if let Some(s) = slot_mut(root, id) {
                        s.set(f, c.clone());
                    }
                }
            } else {
                bail!("{}: not a colour layer", e.part);
            }
        }
        k => bail!("{k}: not an edit"),
    }
    Ok(())
}

/// The numbers an edit changes, as the page shows them.
fn fields(root: &Struct) -> Json {
    let body: BTreeMap<&str, u16> = BODY_PARTS.iter().map(|(m, f, _)| (*m, number(root, f).unwrap_or(0))).collect();
    let chest = slot(root, CHEST);
    let cloak = slot(root, CLOAK);
    let armour = chest.map(|a| BODY_PARTS.iter().map(|(m, _, f)| (*m, number(a, f).unwrap_or(0))).collect::<BTreeMap<_, _>>());
    let mut colours = BTreeMap::new();
    for (n, f) in BODY_COLOURS {
        colours.insert(n, root.integer(f).unwrap_or(0));
    }
    if let Some(item) = chest.or(cloak) {
        for (n, f) in ITEM_COLOURS {
            colours.insert(n, item.integer(f).unwrap_or(0));
        }
    }
    json!({
        "head": number(root, "Appearance_Head").unwrap_or(0),
        "body": body,
        "armour": armour,
        "robe": chest.map(|a| number(a, "ArmorPart_Robe").unwrap_or(0)),
        "cloak": cloak.map(|c| number(c, "ModelPart1").unwrap_or(0)),
        "colours": colours,
    })
}

/// The animations of `model` and its supermodels, each once (the nearest's), by name.
fn animations(game: &GameData, model: &str) -> Vec<(String, f32)> {
    let mut out: BTreeMap<String, f32> = BTreeMap::new();
    let mut next = Some(model.to_ascii_lowercase());
    let mut seen = Vec::new();
    while let Some(name) = next.take() {
        if name.is_empty() || name == "null" || seen.contains(&name) || seen.len() > 16 {
            break;
        }
        seen.push(name.clone());
        let Ok(bytes) = game.resman.get_named(&name, ResType::MDL) else { break };
        let Ok(m) = mg_mdl::Model::read(&bytes) else { break };
        for a in &m.animations {
            out.entry(a.name.to_ascii_lowercase()).or_insert(a.length);
        }
        next = m.supermodel.map(|s| s.to_ascii_lowercase());
    }
    out.into_iter().collect()
}

/// The file the character is kept in for `scene`: written for each picture.
fn write_current(app: &App, cur: &Current) -> Result<PathBuf> {
    let path = dir(app).join("current.utc");
    std::fs::create_dir_all(dir(app))?;
    std::fs::write(&path, cur.gff.to_bytes()?).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

fn look_of(app: &App, ch: &Characters, game: &Game, cur: &Current) -> Result<State> {
    let started = Instant::now();
    let parts = dir(app).join("parts");
    let gpu = ch.gpu()?;
    let bytes = cur.gff.to_bytes()?;
    let file = write_current(app, cur)?;
    let before = std::fs::read_dir(parts.join("chunk")).map_or(0, Iterator::count);
    let look = nwn_bake::look::ensure(game, &gpu, &bytes, &Items::game(), &parts, &cur.anim, cur.t)?;
    let made = std::fs::read_dir(parts.join("chunk")).map_or(0, Iterator::count).saturating_sub(before);
    let anims = animations(game, &look.base.spec.model);
    let seconds = started.elapsed().as_secs_f64();
    println!("character {}: {} parts ({made} made) in {seconds:.2} s", cur.label, look.parts.len() + 1);
    Ok(State {
        label: cur.label.clone(),
        look,
        dir: parts.clone(),
        fields: fields(&cur.gff.root),
        anims,
        missing_items: cur.missing_items.clone(),
        looked_in: cur.looked_in.clone(),
        seconds,
        made,
        command: command(app, &file, &parts, cur),
    })
}

fn command(app: &App, file: &Path, parts: &Path, cur: &Current) -> String {
    let word = |p: &Path| crate::jobs::word(&p.display().to_string());
    let mut c = format!("nwn-bake look {} {} --anim {} --t {}", word(file), word(parts), crate::jobs::word(&cur.anim), cur.t);
    if let Some(m) = lock(&app.module).as_ref() {
        c.push_str(&format!(" --module {}", word(&m.path)));
    }
    c
}

/// A portrait or a turntable, as the page asks for it.
#[derive(Clone, Debug, Deserialize)]
pub struct Picture {
    /// `head`, `bust` or `full`.
    pub framing: String,
    /// `transparent` or `#rrggbb`.
    pub background: String,
    /// `day`, `warm`, `cool` or `dusk`.
    pub light: String,
    /// The character's box, `[[x, y, z], [x, y, z]]` in game metres, as the page's 3D view has it.
    pub bounds: [[f32; 3]; 2],
    /// Width and height in pixels.
    pub width: u32,
    pub height: u32,
    /// The camera's turn from the front, degrees.
    #[serde(default)]
    pub turn: f32,
    /// A turntable: frames (none for a still picture).
    pub frames: Option<u32>,
}

/// The camera for a framing, `turn` degrees round from the front: `full` fits the whole character; `head` and `bust` look at the
/// top of its box, near enough that a fifth (a head) or two fifths (head and shoulders) of its height fill the picture.
pub fn camera(framing: &str, bounds: [[f32; 3]; 2], turn: f32) -> Result<Json> {
    let (lo, hi) = (bounds[0], bounds[1]);
    let height = (hi[2] - lo[2]).max(0.1);
    let (share, pitch) = match framing {
        "full" => return Ok(json!({ "yaw": -90.0 + turn, "pitch": 10.0 })),
        "bust" => (0.4, 5.0),
        "head" => (0.2, 3.0),
        f => bail!("{f}: the framing is head, bust or full"),
    };
    let span = height * share;
    let fov: f32 = 30.0;
    let distance = span * 0.5 / (fov.to_radians() * 0.5).tan() * 1.15;
    // (Above the creature's origin, where it stands: the box is the page's, before the creature is turned to face the camera.)
    let target = [0.0, 0.0, hi[2] - span * 0.5];
    Ok(json!({ "yaw": -90.0 + turn, "pitch": pitch, "fov": fov, "distance": distance, "target": target }))
}

fn light(name: &str) -> Result<Json> {
    Ok(match name {
        "day" => json!("day"),
        "warm" => json!({ "ambient": "#4a3a30", "diffuse": "#ffd8a8", "toward": [-0.5, -1.0, 0.8] }),
        "cool" => json!({ "ambient": "#303848", "diffuse": "#c8d8ff", "toward": [0.6, -1.0, 0.9] }),
        "dusk" => json!({ "ambient": "#302838", "diffuse": "#ff9a70", "toward": [-1.0, -0.4, 0.25] }),
        l => bail!("{l}: the light is day, warm, cool or dusk"),
    })
}

/// The scene spec for `p` of the creature at `utc`.
fn spec(cur: &Current, utc: &Path, p: &Picture) -> Result<Json> {
    let camera = camera(&p.framing, p.bounds, p.turn)?;
    let mut spec = json!({
        "width": p.width,
        "height": p.height,
        // (Facing south, as the page's 3D view shows it: the camera's turn is the page's.)
        "objects": [{ "creature": utc, "anim": cur.anim, "t": cur.t, "facing": 270.0 }],
        "camera": camera,
        "light": light(&p.light)?,
        "background": if p.frames.is_some() { "transparent" } else { p.background.as_str() },
    });
    if let Some(frames) = p.frames {
        spec["turntable"] = json!({ "frames": frames, "delay": 80, "animate": false });
    }
    Ok(spec)
}

/// A file name of the character's label, letters, digits and `-` only.
fn stem(label: &str) -> String {
    let s: String = label.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let s = s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if s.is_empty() { "character".into() } else { s.chars().take(48).collect() }
}

/// Draws a portrait (PNG) or a turntable (animated WebP) of the character on the screen through `scene`; answers the file, the
/// spec beside it and the command that draws the same.
pub fn picture(app: &App, ch: &Characters, p: &Picture) -> Result<Json> {
    let game = game(app, ch)?;
    let gpu = ch.gpu()?;
    let cur = lock(&ch.current);
    let cur = cur.as_ref().context("no character is open")?;
    let started = Instant::now();
    let utc = write_current(app, cur)?;
    let value = spec(cur, &utc, p)?;
    let spec: nwn_bake::scene::Spec = serde_json::from_value(value.clone()).context("the scene")?;
    let out_dir = dir(app).join("pictures");
    std::fs::create_dir_all(&out_dir)?;
    let ext = if p.frames.is_some() { "webp" } else { "png" };
    let name = format!("{}-{}{}", stem(&cur.label), p.framing, if p.frames.is_some() { "-turntable" } else { "" });
    let out = out_dir.join(format!("{name}.{ext}"));
    let spec_path = out_dir.join(format!("{name}.json"));
    std::fs::write(&spec_path, serde_json::to_vec_pretty(&value)?)?;
    let (width, height) = match &spec.turntable {
        None => {
            let drawn = nwn_bake::scene::render(&game, &gpu, &spec, &Items::game(), &out, None)?;
            (drawn.width, drawn.height)
        }
        Some(t) => {
            let (drawn, frames) = nwn_bake::scene::draw(&game, &gpu, &spec, &Items::game())?;
            let (frames, w, h) = tight(&frames, drawn.width, drawn.height, background(&p.background)?);
            std::fs::write(&out, nwn_bake::scene::animated_webp(&frames, w, h, t)?)?;
            (w, h)
        }
    };
    let seconds = started.elapsed().as_secs_f64();
    println!("character picture {} ({width} x {height}) in {seconds:.2} s", out.display());
    let command =
        format!("nwn-bake scene {} {}", crate::jobs::word(&spec_path.display().to_string()), crate::jobs::word(&out.display().to_string()));
    Ok(json!({ "out": out, "spec": spec_path, "width": width, "height": height, "seconds": seconds, "command": command }))
}

/// `#rrggbb` as RGB; None for transparent.
fn background(s: &str) -> Result<Option<[u8; 3]>> {
    if s == "transparent" {
        return Ok(None);
    }
    let hex = s.strip_prefix('#').filter(|h| h.len() == 6).with_context(|| format!("{s}: a background is #rrggbb or transparent"))?;
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).with_context(|| format!("{s}: not a colour"));
    Ok(Some([byte(0)?, byte(2)?, byte(4)?]))
}

/// Frames (RGBA, transparent behind the character) cut to the box round every frame's drawn pixels, with a margin of a twentieth
/// of the character's height, and laid on `bg` when given. The height is kept when the margin allows, so a turntable stays as tall
/// as it was asked for.
pub fn tight(frames: &[Vec<u8>], width: u32, height: u32, bg: Option<[u8; 3]>) -> (Vec<Vec<u8>>, u32, u32) {
    let (w, h) = (width as usize, height as usize);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for f in frames {
        for y in 0..h {
            for x in 0..w {
                if f[(y * w + x) * 4 + 3] > 8 {
                    x0 = x0.min(x);
                    x1 = x1.max(x + 1);
                    y0 = y0.min(y);
                    y1 = y1.max(y + 1);
                }
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        (x0, y0, x1, y1) = (0, 0, w, h);
    }
    let margin = ((y1 - y0) / 20).max(2);
    let (x0, x1) = (x0.saturating_sub(margin), (x1 + margin).min(w));
    let (y0, y1) = (y0.saturating_sub(margin), (y1 + margin).min(h));
    // (Even sides: a WebP's frames are stored at even offsets, and players draw an odd side blurred.)
    let x1 = if (x1 - x0) % 2 == 1 && x1 < w { x1 + 1 } else { x1 };
    let y1 = if (y1 - y0) % 2 == 1 && y1 < h { y1 + 1 } else { y1 };
    let (cw, ch) = (x1 - x0, y1 - y0);
    let out = frames
        .iter()
        .map(|f| {
            let mut o = Vec::with_capacity(cw * ch * 4);
            for y in y0..y1 {
                for px in f[(y * w + x0) * 4..(y * w + x1) * 4].as_chunks::<4>().0 {
                    match bg {
                        None => o.extend_from_slice(px),
                        Some(c) => {
                            let a = u16::from(px[3]);
                            for i in 0..3 {
                                o.push(((u16::from(px[i]) * a + u16::from(c[i]) * (255 - a) + 127) / 255) as u8);
                            }
                            o.push(255);
                        }
                    }
                }
            }
            o
        })
        .collect();
    (out, cw as u32, ch as u32)
}

/// Copies a picture to the folder the person chose; answers the new path.
pub fn save(file: &Path, folder: &Path) -> Result<PathBuf> {
    let to = folder.join(file.file_name().context("no file name")?);
    std::fs::copy(file, &to).with_context(|| format!("copying to {}", to.display()))?;
    Ok(to)
}

/// The screen's state, beside the app's.
pub fn setup(app: &tauri::App) {
    app.manage(Chars::default());
}

type Chars = Arc<Characters>;

/// Runs `f` on a blocking thread: the character commands draw.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> std::result::Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || f().map_err(|e| format!("{e:#}"))).await.map_err(|e| e.to_string())?
}

/// The open module's creature blueprints.
#[tauri::command]
pub fn character_blueprints(app: tauri::State<'_, crate::Shared>) -> std::result::Result<Vec<Json>, String> {
    blueprints(app.inner()).map_err(|e| format!("{e:#}"))
}

/// Opens a character (a file, a blueprint of the open module, or a description) and makes its look.
#[tauri::command]
pub async fn character_open(
    app: tauri::State<'_, crate::Shared>,
    ch: tauri::State<'_, Chars>,
    source: Source,
) -> std::result::Result<State, String> {
    let (app, ch) = (app.inner().clone(), ch.inner().clone());
    blocking(move || open(&app, &ch, source)).await
}

/// Edits the character on the screen (part numbers, colours) and its pose; makes the parts that changed.
#[tauri::command]
pub async fn character_edit(
    app: tauri::State<'_, crate::Shared>,
    ch: tauri::State<'_, Chars>,
    edits: Vec<Edit>,
    anim: Option<String>,
    t: Option<f32>,
) -> std::result::Result<State, String> {
    let (app, ch) = (app.inner().clone(), ch.inner().clone());
    blocking(move || edit(&app, &ch, &edits, anim, t)).await
}

/// A portrait (PNG) or turntable (animated WebP) of the character on the screen.
#[tauri::command]
pub async fn character_picture(
    app: tauri::State<'_, crate::Shared>,
    ch: tauri::State<'_, Chars>,
    picture: Picture,
) -> std::result::Result<Json, String> {
    let (app, ch) = (app.inner().clone(), ch.inner().clone());
    blocking(move || self::picture(&app, &ch, &picture)).await
}

/// Copies a picture into a folder the person chose.
#[tauri::command]
pub fn character_save(file: String, folder: String) -> std::result::Result<String, String> {
    save(Path::new(&file), Path::new(&folder)).map(|p| p.display().to_string()).map_err(|e| format!("{e:#}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turntable_is_cut_to_the_pixels_of_every_frame() {
        // Two frames of 100 x 50: one pixel drawn at (40, 10), one at (59, 39).
        let mut a = vec![0u8; 100 * 50 * 4];
        let mut b = a.clone();
        a[(10 * 100 + 40) * 4 + 3] = 255;
        b[(39 * 100 + 59) * 4 + 3] = 255;
        let (out, w, h) = tight(&[a, b], 100, 50, None);
        // Pixels 40..60 by 10..40, two pixels round them.
        assert_eq!((w, h), (24, 34));
        assert_eq!(out[0].len(), 24 * 34 * 4);
        assert_eq!(out[0][(2 * 24 + 2) * 4 + 3], 255);
    }

    #[test]
    fn a_background_colour_is_laid_under_the_cut() {
        let mut a = vec![0u8; 4 * 4 * 4];
        a[3] = 255;
        let (out, _, _) = tight(&[a], 4, 4, Some([10, 20, 30]));
        assert!(out[0].as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        assert_eq!(&out[0][4..8], &[10, 20, 30, 255]);
    }

    #[test]
    fn a_head_is_framed_nearer_than_a_bust() {
        let b = [[-0.4, -0.2, 0.0], [0.4, 0.2, 1.8]];
        let d = |f| camera(f, b, 0.0).unwrap()["distance"].as_f64().unwrap();
        assert!(d("head") < d("bust"));
        assert!(camera("full", b, 0.0).unwrap().get("distance").is_none());
        assert!(camera("knees", b, 0.0).is_err());
    }

    #[test]
    fn edits_set_the_body_the_armour_and_both_items_colours() {
        let mut root = Struct::new(0xFFFF_FFFF);
        let mut chest = Struct::new(CHEST);
        chest.set("ArmorPart_Torso", Value::Byte(3));
        let cloak = Struct::new(CLOAK);
        root.set("Equip_ItemList", Value::List(vec![chest, cloak]));
        let e = |kind: &str, part: &str, value| Edit { kind: kind.into(), part: part.into(), value };
        apply(&mut root, &e("body", "shinl", 4)).unwrap();
        apply(&mut root, &e("armour", "chest", 300)).unwrap();
        apply(&mut root, &e("colour", "metal1", 12)).unwrap();
        apply(&mut root, &e("colour", "skin", 5)).unwrap();
        let f = fields(&root);
        assert_eq!(f["body"]["shinl"], 4);
        assert_eq!(f["armour"]["chest"], 300);
        assert_eq!(f["colours"]["skin"], 5);
        assert_eq!(slot(&root, CLOAK).unwrap().integer("Metal1Color"), Some(12));
        assert!(apply(&mut root, &e("colour", "plaid", 1)).is_err());
    }
}
