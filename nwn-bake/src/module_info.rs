// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! A module opened, as the app's screen 1 shows it (`serve`'s `module_info`): its haks in load order with those not found, its talk table, and its areas with their size,
//! tileset, kind and the transitions that lead out of them.
//!
//! `area-iso`'s manifest has no doors, so they are read from each area's `.git` here, as `area-3d` reads its doors (the `Door
//! List`'s `X`, `Y`, `Z`, `Tag` and `LinkedTo`), with the area transitions of the `Trigger List` too (a trigger's position plus
//! the middle of its `Geometry`). A transition's `LinkedTo` names a door or a waypoint by tag; [`join`] finds the one it leads to.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::game::Game;
use crate::module::{AreaFiles, ModuleSource};
use anyhow::Context;
use mg_gff::Struct;
use serde::{Deserialize, Deserializer, Serialize};

/// One of a few fixed words. (An alias, so serde doesn't take the fields for text borrowed from what it reads.)
pub type Word = &'static str;

/// A hak of the module's list.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Hak {
    /// Its name, as the module lists it.
    pub name: String,
    /// Whether the game found it.
    pub found: bool,
}

/// A door or a waypoint: what a transition can lead to.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct End {
    /// `door` or `waypoint`.
    #[serde(deserialize_with = "word")]
    pub kind: Word,
    /// Its place in the `.git`'s list of its kind, from 0.
    pub n: usize,
    /// Its `Tag`.
    pub tag: String,
    /// Where it is, in game metres.
    pub at: [f32; 3],
}

/// Where a transition leads.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Landing {
    /// The area.
    pub area: String,
    /// `door` or `waypoint`.
    #[serde(deserialize_with = "word")]
    pub kind: Word,
    /// Its `Tag`, which can differ from the link's `linked_to` in capitals.
    pub tag: String,
    /// Where it is, in game metres.
    pub at: [f32; 3],
}

/// A transition out of an area: a door or a trigger with a `LinkedTo`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Link {
    /// `door` or `trigger`.
    #[serde(deserialize_with = "word")]
    pub kind: Word,
    /// Its place in the `.git`'s list of its kind, from 0.
    pub n: usize,
    /// Its `Tag`.
    pub tag: String,
    /// Its name in the game, when the talk table has it.
    pub name: Option<String>,
    /// Where it is, in game metres.
    pub at: [f32; 3],
    /// The tag of the door or waypoint it leads to.
    pub linked_to: String,
    /// What it says that is: `door` or `waypoint`, from `LinkedToFlags`; None when it says neither. The game goes by the tag.
    #[serde(default, deserialize_with = "maybe_word")]
    pub to_kind: Option<Word>,
    /// The area it leads to; None when no door or waypoint has the tag.
    pub to_area: Option<String>,
    /// Where it leads to there; None as `to_area`.
    pub lands: Option<Landing>,
    /// The other areas with a door or waypoint of that tag, in order: the tag doesn't say which is meant.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<String>,
}

/// An area of the module.
#[derive(Clone, Debug, Deserialize, Serialize)]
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
    #[serde(deserialize_with = "word")]
    pub kind: Word,
    /// Its transitions.
    pub links: Vec<Link>,
    /// Its doors and waypoints, for [`join`]. Not in the JSON.
    #[serde(skip)]
    pub ends: Vec<End>,
    /// Why the area did not read; None when it did.
    pub error: Option<String>,
}

/// What screen 1 shows of a module.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Info {
    /// The path it was opened from.
    pub path: String,
    /// The module's haks, first highest.
    pub haks: Vec<Hak>,
    /// The talk table the module names (`Mod_CustomTlk`).
    pub tlk: Option<String>,
    /// The talk table file read, when one was.
    pub tlk_path: Option<String>,
    /// The area the module starts in, whether or not it has files.
    pub start: Option<String>,
    /// The areas the module's own list names, in its order, whether or not they have files. The game loads only these at the start.
    pub listed: Vec<String>,
    /// The areas, in the module's order.
    pub areas: Vec<Area>,
    /// What was odd about the module.
    pub warnings: Vec<String>,
}

/// The words the `kind`s are.
const WORDS: [&str; 6] = ["door", "waypoint", "trigger", "surface", "interior", "underground"];

/// Reads a `kind` back, for a caller that kept an [`Info`] as JSON.
fn word<'de, D: Deserializer<'de>>(d: D) -> Result<Word, D::Error> {
    let s = String::deserialize(d)?;
    WORDS.into_iter().find(|w| *w == s).ok_or_else(|| serde::de::Error::unknown_variant(&s, &WORDS))
}

/// [`word`], or none.
fn maybe_word<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Word>, D::Error> {
    #[derive(Deserialize)]
    struct One(#[serde(deserialize_with = "word")] Word);
    Ok(Option::<One>::deserialize(d)?.map(|w| w.0))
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

/// An area's doors and waypoints.
fn ends(area: &AreaFiles) -> Vec<End> {
    let Some(git) = &area.git else { return Vec::new() };
    let list = |l: &str| git.root.list(l).unwrap_or(&[]).iter().enumerate();
    let doors =
        list("Door List").map(|(n, s)| End { kind: "door", n, tag: text(s, "Tag"), at: [float(s, "X"), float(s, "Y"), float(s, "Z")] });
    let waypoints = list("WaypointList").map(|(n, s)| End {
        kind: "waypoint",
        n,
        tag: text(s, "Tag"),
        at: [float(s, "XPosition"), float(s, "YPosition"), float(s, "ZPosition")],
    });
    doors.chain(waypoints).collect()
}

/// What `LinkedToFlags` says a transition leads to.
fn to_kind(s: &Struct) -> Option<&'static str> {
    match s.integer("LinkedToFlags") {
        Some(1) => Some("door"),
        Some(2) => Some("waypoint"),
        _ => None,
    }
}

/// Finds where every transition of `areas` leads: the door or waypoint with the tag of its `LinkedTo`. One with the same capitals
/// comes before one without, then one of the kind the transition says, then the first in the areas' order. For a caller that has
/// put areas of its own in place of the module's, it can run again: what it found before is replaced.
pub fn join(areas: &mut [Area]) {
    let mut by_tag: BTreeMap<String, Vec<Landing>> = BTreeMap::new();
    for a in areas.iter() {
        for e in a.ends.iter().filter(|e| !e.tag.is_empty()) {
            let to = Landing { area: a.resref.clone(), kind: e.kind, tag: e.tag.clone(), at: e.at };
            by_tag.entry(e.tag.to_ascii_lowercase()).or_default().push(to);
        }
    }
    for l in areas.iter_mut().flat_map(|a| &mut a.links) {
        let all = by_tag.get(&l.linked_to.to_ascii_lowercase()).map_or(&[][..], Vec::as_slice);
        let exact: Vec<&Landing> = all.iter().filter(|e| e.tag == l.linked_to).collect();
        let found = if exact.is_empty() { all.iter().collect() } else { exact };
        let to = found.iter().find(|e| Some(e.kind) == l.to_kind).or(found.first()).copied();
        let mut seen: BTreeSet<&str> = to.iter().map(|e| e.area.as_str()).collect();
        l.also = found.iter().filter(|e| seen.insert(&e.area)).map(|e| e.area.clone()).collect();
        l.to_area = to.map(|e| e.area.clone());
        l.lands = to.cloned();
    }
}

/// An area's transitions, not yet resolved to areas.
fn links(game: &Game, area: &AreaFiles) -> Vec<Link> {
    let Some(git) = &area.git else { return Vec::new() };
    let name = |s: &Struct| s.locstring("LocName").and_then(|n| game.locstring(n)).map(|n| n.trim().to_string()).filter(|n| !n.is_empty());
    let mut out = Vec::new();
    let link = |kind, n, s: &Struct, at, linked_to| Link {
        kind,
        n,
        tag: text(s, "Tag"),
        name: name(s),
        at,
        linked_to,
        to_kind: to_kind(s),
        to_area: None,
        lands: None,
        also: Vec::new(),
    };
    for (n, s) in git.root.list("Door List").unwrap_or(&[]).iter().enumerate() {
        let linked_to = text(s, "LinkedTo");
        if !linked_to.is_empty() {
            let at = [float(s, "X"), float(s, "Y"), float(s, "Z")];
            out.push(link("door", n, s, at, linked_to));
        }
    }
    for (i, s) in git.root.list("TriggerList").unwrap_or(&[]).iter().enumerate() {
        let linked_to = text(s, "LinkedTo");
        if linked_to.is_empty() {
            continue;
        }
        let points = s.list("Geometry").unwrap_or(&[]);
        let n = points.len().max(1) as f32;
        let (dx, dy) = points.iter().fold((0.0, 0.0), |(x, y), p| (x + float(p, "PointX"), y + float(p, "PointY")));
        let at = [float(s, "XPosition") + dx / n, float(s, "YPosition") + dy / n, float(s, "ZPosition")];
        out.push(link("trigger", i, s, at, linked_to));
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
    for resref in source.areas() {
        match source.area(&resref).with_context(|| format!("area {resref}")) {
            Ok(a) => {
                let r = &a.are.root;
                areas.push(Area {
                    resref: a.resref.clone(),
                    name: r.locstring("Name").and_then(|n| game.locstring(n)).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()),
                    tileset: r.resref("Tileset").map_or_default(|t| t.to_string().to_ascii_lowercase()),
                    tiles: [r.integer("Width").unwrap_or(0), r.integer("Height").unwrap_or(0)],
                    kind: kind_of(r.integer("Flags").unwrap_or(0)),
                    links: links(game, &a),
                    ends: ends(&a),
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
                ends: Vec::new(),
                error: Some(format!("{e:#}")),
            }),
        }
    }
    join(&mut areas);
    Info {
        path: path.display().to_string(),
        haks,
        tlk: source.tlk().map(str::to_string),
        tlk_path: game.tlk_path().map(|p| p.display().to_string()),
        start: source.start().map(str::to_string),
        listed: source.listed().to_vec(),
        areas,
        warnings: source.warnings().to_vec(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Area, End, Link, join};

    #[test]
    fn the_flags_give_the_kind() {
        assert_eq!(super::kind_of(0), "surface");
        assert_eq!(super::kind_of(1), "interior");
        assert_eq!(super::kind_of(2), "underground");
        assert_eq!(super::kind_of(3), "interior");
    }

    fn area(resref: &str, ends: &[(&'static str, &str, f32)], links: &[(&str, Option<&'static str>)]) -> Area {
        let end = |(n, &(kind, tag, x)): (usize, &(&'static str, &str, f32))| End { kind, n, tag: tag.into(), at: [x, 0.0, 0.0] };
        let link = |(n, &(to, to_kind)): (usize, &(&str, Option<&'static str>))| Link {
            kind: "trigger",
            n,
            tag: String::new(),
            name: None,
            at: [0.0; 3],
            linked_to: to.into(),
            to_kind,
            to_area: None,
            lands: None,
            also: Vec::new(),
        };
        Area {
            resref: resref.into(),
            name: None,
            tileset: String::new(),
            tiles: [1, 1],
            kind: "surface",
            links: links.iter().enumerate().map(link).collect(),
            ends: ends.iter().enumerate().map(end).collect(),
            error: None,
        }
    }

    #[test]
    fn a_link_lands_at_the_door_or_waypoint_of_its_tag() {
        let mut areas = [
            area(
                "a",
                &[],
                &[("gate", Some("waypoint")), ("GATE", None), ("nowhere", None), ("both", Some("waypoint")), ("only", Some("door"))],
            ),
            area("b", &[("door", "gate", 1.0), ("waypoint", "gate", 2.0), ("door", "both", 3.0), ("waypoint", "only", 4.0)], &[]),
            area("c", &[("waypoint", "both", 5.0), ("waypoint", "Gate", 6.0), ("door", "", 7.0)], &[]),
        ];
        join(&mut areas);
        let got = |areas: &[Area]| -> Vec<(Option<String>, Option<f32>, Vec<String>)> {
            areas[0].links.iter().map(|l| (l.to_area.clone(), l.lands.as_ref().map(|e| e.at[0]), l.also.clone())).collect()
        };
        let (b, c) = (Some("b".to_string()), Some("c".to_string()));
        let want = vec![
            // Of two with the tag, the kind it says; the one in other capitals is no rival.
            (b.clone(), Some(2.0), vec![]),
            // Only there in other capitals.
            (b.clone(), Some(1.0), vec!["c".to_string()]),
            (None, None, vec![]),
            // In two areas: the one of the kind it says, and the other is named.
            (c, Some(5.0), vec!["b".to_string()]),
            // It says a door and it is a waypoint: the game goes there all the same.
            (b, Some(4.0), vec![]),
        ];
        assert_eq!(got(&areas), want);
        // Run again, with an area changed: nothing is left of the first time.
        areas[2].ends.clear();
        join(&mut areas);
        assert_eq!(got(&areas)[3], (Some("b".to_string()), Some(3.0), vec![]));
    }

    #[test]
    fn an_info_reads_back_from_its_json() {
        let mut areas = vec![area("a", &[], &[("gate", Some("door")), ("nowhere", None)]), area("b", &[("door", "gate", 1.0)], &[])];
        join(&mut areas);
        let json = serde_json::to_value(&areas).unwrap();
        let back: Vec<Area> = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(back[0].links, areas[0].links);
        assert_eq!(serde_json::to_value(&back).unwrap(), json);
        let mut odd = json;
        odd[0]["kind"] = "cellar".into();
        assert!(serde_json::from_value::<Vec<Area>>(odd).is_err());
    }
}
