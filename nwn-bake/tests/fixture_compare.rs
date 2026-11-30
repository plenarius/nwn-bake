// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Two versions of the fixture compared (`nwn_bake::compare`): written twice, the copy with a placeable moved, a tile swapped,
//! an area left out and one added. The areas left alone cost no scene build, and each change is found where it is.

#[path = "support/fixture.rs"]
mod fixture;

use mg_core::{ResRef, ResType};
use mg_gff::Value;
use nwn_bake::compare::{self, By, Side, Status, Subject, What};
use nwn_bake::game::{self, Game, GameOptions, Haks, Tlk};
use nwn_bake::module::ModuleSource;

fn open(f: &fixture::Fixture) -> Game {
    game::open(&GameOptions {
        root: Some(f.root.clone()),
        user: Some(f.user.clone()),
        haks: Haks::List(fixture::HAKS.iter().map(ToString::to_string).collect()),
        tlk: Tlk::None,
    })
    .unwrap()
}

/// The copy's module: fx_main's box moved 5 m east and its tile 4 swapped for tile 2's model, fx_flat left out, fx_new added.
fn changed_module(f: &fixture::Fixture) -> std::path::PathBuf {
    let mut erf = mg_erf::ErfWriter::new(*b"MOD ");
    for (name, t, mut g) in fixture::module_files() {
        if name == "fx_flat" {
            continue;
        }
        if name == "fx_main" && t == ResType::GIT {
            let Some(Value::List(list)) = g.root.get_mut("Placeable List") else { panic!("no placeables") };
            list[0].set("X", Value::Float(17.0));
        }
        if name == "fx_main" && t == ResType::ARE {
            let Some(Value::List(tiles)) = g.root.get_mut("Tile_List") else { panic!("no tiles") };
            tiles[4].set("Tile_ID", Value::Int(2));
        }
        erf.add(ResRef::from_str(&name).unwrap(), t, g.to_bytes().unwrap()).unwrap();
    }
    erf.add(ResRef::from_str("fx_new").unwrap(), ResType::ARE, fixture::are("fx_step").to_bytes().unwrap()).unwrap();
    let path = f.base.join("changed.mod");
    std::fs::write(&path, erf.to_bytes().unwrap()).unwrap();
    path
}

#[test]
fn a_moved_placeable_and_a_swapped_tile_are_found_where_they_are() {
    let (fa, fb) = (fixture::write(&fixture::dir("compare-a")), fixture::write(&fixture::dir("compare-b")));
    let (ga, gb) = (open(&fa), open(&fb));
    let a = ModuleSource::open(&fa.module_mod()).unwrap();
    let b = ModuleSource::open(&changed_module(&fb)).unwrap();
    let seen = std::sync::Mutex::new(Vec::new());
    let o = compare::Options { objects: true, jobs: 3, ..Default::default() };
    let done = |r: &compare::AreaChange| seen.lock().unwrap().push(r.area.clone());
    let results = compare::compare(Side { source: &a, game: &ga }, Side { source: &b, game: &gb }, &o, &done).unwrap();
    assert_eq!(seen.lock().unwrap().len(), results.len(), "called once per area");
    let status: Vec<(&str, Status)> = results.iter().map(|r| (r.area.as_str(), r.status)).collect();
    assert_eq!(
        status,
        [
            ("fx_main", Status::Changed),
            ("fx_mark", Status::Unchanged),
            ("fx_flat", Status::Removed),
            ("fx_cave", Status::Unchanged),
            ("fx_step", Status::Unchanged),
            ("fx_chasm", Status::Unchanged),
            ("fx_new", Status::Added),
        ]
    );
    // (The haks are copies in another folder: the same by content, so the same files: no scene built.)
    for r in results.iter().filter(|r| r.status == Status::Unchanged) {
        assert_eq!((r.by, &r.digest_a), (Some(By::Files), &None), "{}", r.area);
    }
    let main = &results[0];
    assert_eq!(main.by, Some(By::Scene));
    assert_ne!(main.digest_a, main.digest_b);
    assert_eq!(main.size_m, Some([30.0, 20.0]));
    let what: Vec<(Subject, What)> = main.changes.iter().map(|c| (c.subject, c.what)).collect();
    assert_eq!(what, [(Subject::Tile, What::Changed), (Subject::Placeable, What::Moved)], "{:#?}", main.changes);
    let (tile, plc) = (&main.changes[0], &main.changes[1]);
    // Tile 4 is column 1 of row 1: x 10 to 20, y 10 to 20.
    assert_eq!(tile.index_a, Some(4));
    assert!(tile.rect[0] <= 10.0 && tile.rect[1] <= 10.0 && tile.rect[2] >= 20.0 && tile.rect[3] >= 20.0, "{:?}", tile.rect);
    assert!(tile.rect[0] >= 9.0 && tile.rect[2] <= 21.0, "{:?}", tile.rect);
    assert_eq!((plc.a.unwrap().at, plc.b.unwrap().at), ([12.0, 3.0, 0.0], [17.0, 3.0, 0.0]));
    assert_eq!(plc.tag.as_deref(), Some("fx_plc"));
    // The rectangle holds the box at both places (turned a quarter, it covers the metre west of its place).
    assert!(plc.rect[0] <= 11.0 && plc.rect[2] >= 17.0 && plc.rect[1] <= 3.0 && plc.rect[3] >= 4.0, "{:?}", plc.rect);
    // Every change is inside a region; every region is in the area.
    for c in &main.changes {
        assert!(main.regions.iter().any(|r| r[0] <= c.rect[0] && r[1] <= c.rect[1] && r[2] >= c.rect[2] && r[3] >= c.rect[3]), "{c:?}");
    }
    for r in &main.regions {
        assert!(r[0] >= 0.0 && r[1] >= 0.0 && r[2] <= 30.0 && r[3] <= 20.0 && r[0] < r[2] && r[1] < r[3], "{r:?}");
    }
    // Each line the command writes is valid by docs/compare.schema.json.
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/compare.schema.json")).unwrap();
    let schema = jsonschema::validator_for(&serde_json::from_str(&text).unwrap()).unwrap();
    for r in &results {
        let line = serde_json::to_value(r).unwrap();
        let errors: Vec<String> = schema.iter_errors(&line).map(|e| format!("{e} at {}", e.instance_path())).collect();
        assert!(errors.is_empty(), "{errors:#?}\n{line:#}");
    }
    let _ = std::fs::remove_dir_all(&fa.base);
    let _ = std::fs::remove_dir_all(&fb.base);
}

#[test]
fn a_hak_left_out_is_found_by_the_scene() {
    // The same module on both sides; B's game leaves out the hak that gives fx_mark's marker its red texture. No .are or .git
    // differs, so the quick check can't tell and every scene is built.
    let f = fixture::write(&fixture::dir("compare-hak"));
    let ga = open(&f);
    let gb = game::open(&GameOptions {
        root: Some(f.root.clone()),
        user: Some(f.user.clone()),
        haks: Haks::List(vec!["fx_tiles".to_string()]),
        tlk: Tlk::None,
    })
    .unwrap();
    let a = ModuleSource::open(&f.module_mod()).unwrap();
    let o = compare::Options { objects: true, jobs: 2, ..Default::default() };
    let results = compare::compare(Side { source: &a, game: &ga }, Side { source: &a, game: &gb }, &o, &|_| {}).unwrap();
    assert!(results.iter().all(|r| r.by == Some(By::Scene)), "the games differ: every scene is built");
    let changed: Vec<&str> = results.iter().filter(|r| r.status == Status::Changed).map(|r| r.area.as_str()).collect();
    assert_eq!(changed, ["fx_mark"]);
    let mark = results.iter().find(|r| r.area == "fx_mark").unwrap();
    let what: Vec<(Subject, What)> = mark.changes.iter().map(|c| (c.subject, c.what)).collect();
    assert_eq!(what, [(Subject::Placeable, What::Changed)], "{:#?}", mark.changes);
    let [x, y, _] = fixture::MARKER;
    let r = mark.changes[0].rect;
    assert!(r[0] <= x && x <= r[2] && r[1] <= y && y <= r[3], "the marker at {x},{y} is in {r:?}");
    assert_eq!(mark.regions.len(), 1);
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_move_under_the_tolerance_is_rounding_noise() {
    // fx_main's box moved a hundredth of a millimetre east, as a toolset saving it again can: unchanged, one move ignored. With
    // no tolerance it is a move.
    let f = fixture::write(&fixture::dir("compare-noise"));
    let g = open(&f);
    let mut erf = mg_erf::ErfWriter::new(*b"MOD ");
    for (name, t, mut gff) in fixture::module_files() {
        if name == "fx_main" && t == ResType::GIT {
            let Some(Value::List(list)) = gff.root.get_mut("Placeable List") else { panic!("no placeables") };
            list[0].set("X", Value::Float(12.000_01));
        }
        erf.add(ResRef::from_str(&name).unwrap(), t, gff.to_bytes().unwrap()).unwrap();
    }
    let path = f.base.join("noise.mod");
    std::fs::write(&path, erf.to_bytes().unwrap()).unwrap();
    let (a, b) = (ModuleSource::open(&f.module_mod()).unwrap(), ModuleSource::open(&path).unwrap());
    let run = |tolerance_m: f32| {
        let o = compare::Options { jobs: 2, tolerance_m, ..Default::default() };
        let results = compare::compare(Side { source: &a, game: &g }, Side { source: &b, game: &g }, &o, &|_| {}).unwrap();
        results.into_iter().find(|r| r.area == "fx_main").unwrap()
    };
    let main = run(compare::TOLERANCE_M);
    assert_eq!((main.status, main.by, main.ignored), (Status::Unchanged, Some(By::Scene), 1), "{main:#?}");
    assert!(main.changes.is_empty() && main.regions.is_empty());
    assert_ne!(main.digest_a, main.digest_b, "the scenes differ, by the noise only");
    let exact = run(0.0);
    assert_eq!((exact.status, exact.ignored), (Status::Changed, 0));
    assert_eq!(exact.changes.iter().map(|c| (c.subject, c.what)).collect::<Vec<_>>(), [(Subject::Placeable, What::Moved)]);
    // A cancelled comparison starts no area.
    let cancel = nwn_bake::control::Cancel::new();
    cancel.cancel();
    let o = compare::Options { cancel: Some(cancel), ..Default::default() };
    assert!(compare::compare(Side { source: &a, game: &g }, Side { source: &b, game: &g }, &o, &|_| {}).unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&f.base);
}
