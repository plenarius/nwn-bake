// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! A module opened, as the app's screen 1 shows it (`serve`'s `module_info`): its haks in load order with those not found, its talk table, and its areas with their size,
//! tileset, kind and the transitions that lead out of them.
//!
//! `area-iso`'s manifest has no doors, so they are read from each area's `.git` here, as `area-3d` reads its doors (the `Door
//! List`'s `X`, `Y`, `Z`, `Tag` and `LinkedTo`), with the area transitions of the `Trigger List` too (a trigger's position plus
//! the middle of its `Geometry`). A transition's `LinkedTo` names a door or a waypoint by tag; the area that has an object with
//! that tag is where it leads.

use std::collections::BTreeMap;
use std::path::Path;

use crate::game::Game;
use crate::module::{AreaFiles, ModuleSource};
use anyhow::Context;
use mg_gff::Struct;
use serde::Serialize;

/// A hak of the module's list.
#[derive(Clone, Debug, Serialize)]
pub struct Hak {
    /// Its name, as the module lists it.
    pub name: String,
    /// Whether the game found it.
    pub found: bool,
}

/// A transition out of an area: a door or a trigger with a `LinkedTo`.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Link {
    /// `door` or `trigger`.
    pub kind: &'static str,
    /// Its `Tag`.
    pub tag: String,
    /// Its name in the game, when the talk table has it.
    pub name: Option<String>,
    /// Where it is, in game metres.
    pub at: [f32; 3],
    /// The tag of the door or waypoint it leads to.
    pub linked_to: String,
    /// The area that has an object with that tag; None when none has.
    pub to_area: Option<String>,
}

/// An area of the module.
#[derive(Clone, Debug, Serialize)]
pub struct Area {
    /// Its resref, lower case.
    pub resref: String,
    /// Its name in the game.
    pub name: Option<String>,
    /// Its tileset's resref.
    pub tileset: String,
    /// Width and height in tiles.
    pub tiles: [i64; 2],
    /// `surface`, `interior` or `underground`, from the `.are`'s flags (the tileset's own interior flag is in the manifest).
    pub kind: &'static str,
    /// Its transitions.
    pub links: Vec<Link>,
    /// Why the area did not read; None when it did.
    pub error: Option<String>,
}

/// What screen 1 shows of a module.
#[derive(Clone, Debug, Serialize)]
pub struct Info {
    /// The path it was opened from.
    pub path: String,
    /// The module's haks, first highest.
    pub haks: Vec<Hak>,
    /// The talk table the module names (`Mod_CustomTlk`).
    pub tlk: Option<String>,
    /// The talk table file read, when one was.
    pub tlk_path: Option<String>,
    /// The areas, in the module's order.
    pub areas: Vec<Area>,
    /// What was odd about the module.
    pub warnings: Vec<String>,
}

fn text(s: &Struct, label: &str) -> String {
    s.string(label).map_or_default(|b| String::from_utf8_lossy(b).trim().to_string())
}

fn float(s: &Struct, label: &str) -> f32 {
    s.float(label).unwrap_or(0.0)
}

/// An area's `kind` from its `.are`'s `Flags` (bit 0 interior, bit 1 underground).
fn kind_of(flags: i64) -> &'static str {
    match flags {
        f if f & 1 != 0 => "interior",
        f if f & 2 != 0 => "underground",
        _ => "surface",
    }
}

/// Every tag in an area's `.git` an object can be linked to: doors and waypoints (and triggers, which a script can jump to).
fn tags(area: &AreaFiles) -> Vec<String> {
    let Some(git) = &area.git else { return Vec::new() };
    ["Door List", "WaypointList", "TriggerList"]
        .iter()
        .flat_map(|l| git.root.list(l).unwrap_or(&[]))
        .map(|s| text(s, "Tag").to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect()
}

/// An area's transitions, not yet resolved to areas.
fn links(game: &Game, area: &AreaFiles) -> Vec<Link> {
    let Some(git) = &area.git else { return Vec::new() };
    let name = |s: &Struct| s.locstring("LocName").and_then(|n| game.locstring(n)).map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    let mut out = Vec::new();
    for s in git.root.list("Door List").unwrap_or(&[]) {
        let linked_to = text(s, "LinkedTo");
        if !linked_to.is_empty() {
            let at = [float(s, "X"), float(s, "Y"), float(s, "Z")];
            out.push(Link { kind: "door", tag: text(s, "Tag"), name: name(s), at, linked_to, to_area: None });
        }
    }
    for s in git.root.list("TriggerList").unwrap_or(&[]) {
        let linked_to = text(s, "LinkedTo");
        if linked_to.is_empty() {
            continue;
        }
        let points = s.list("Geometry").unwrap_or(&[]);
        let n = points.len().max(1) as f32;
        let (dx, dy) = points.iter().fold((0.0, 0.0), |(x, y), p| (x + float(p, "PointX"), y + float(p, "PointY")));
        let at = [float(s, "XPosition") + dx / n, float(s, "YPosition") + dy / n, float(s, "ZPosition")];
        out.push(Link { kind: "trigger", tag: text(s, "Tag"), name: name(s), at, linked_to, to_area: None });
    }
    out
}

/// `serve`'s `module_info` request: the module (any form [`ModuleSource::open`] takes), with its own haks and talk table unless
/// these are given.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// The module.
    pub module: std::path::PathBuf,
    /// The haks, first highest; by default the module's.
    pub haks: Option<Vec<String>>,
    /// The custom talk table, a name or a path; by default the module's.
    pub tlk: Option<String>,
}

/// Reads what screen 1 shows of `source`, opened with `game`.
pub fn info(path: &Path, source: &ModuleSource, game: &Game) -> Info {
    let missing = game.missing_haks();
    let haks = source.haks().iter().map(|h| Hak { name: h.clone(), found: !missing.iter().any(|m| m.eq_ignore_ascii_case(h)) }).collect();
    let mut areas = Vec::new();
    let mut owner: BTreeMap<String, String> = BTreeMap::new();
    for resref in source.areas() {
        match source.area(&resref).with_context(|| format!("area {resref}")) {
            Ok(a) => {
                let r = &a.are.root;
                for t in tags(&a) {
                    owner.entry(t).or_insert_with(|| a.resref.clone());
                }
                areas.push(Area {
                    resref: a.resref.clone(),
                    name: r.locstring("Name").and_then(|n| game.locstring(n)).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()),
                    tileset: r.resref("Tileset").map_or_default(|t| t.to_string().to_ascii_lowercase()),
                    tiles: [r.integer("Width").unwrap_or(0), r.integer("Height").unwrap_or(0)],
                    kind: kind_of(r.integer("Flags").unwrap_or(0)),
                    links: links(game, &a),
                    error: None,
                });
            }
            Err(e) => areas.push(Area {
                resref,
                name: None,
                tileset: String::new(),
                tiles: [0, 0],
                kind: "surface",
                links: Vec::new(),
                error: Some(format!("{e:#}")),
            }),
        }
    }
    for a in &mut areas {
        for l in &mut a.links {
            l.to_area = owner.get(&l.linked_to.to_ascii_lowercase()).cloned();
        }
    }
    Info {
        path: path.display().to_string(),
        haks,
        tlk: source.tlk().map(str::to_string),
        tlk_path: game.tlk_path().map(|p| p.display().to_string()),
        areas,
        warnings: source.warnings().to_vec(),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_flags_give_the_kind() {
        assert_eq!(super::kind_of(0), "surface");
        assert_eq!(super::kind_of(1), "interior");
        assert_eq!(super::kind_of(2), "underground");
        assert_eq!(super::kind_of(3), "interior");
    }
}
