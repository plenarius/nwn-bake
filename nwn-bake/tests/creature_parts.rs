// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! The models a creature's parts name and what is drawn for each (`nwn_bake::creature::parts`), on the made-up body of parts
//! (`support/fixture.rs`, `rider_hak`; no game content): a part the game has no model of is listed with nothing drawn, a mounted
//! phenotype's part with the default phenotype's drawn instead, not missing, and a legacy wings field that the EE field overrides as not read. On
//! the CPU: no GPU needed.

#![cfg(feature = "creature")]

#[path = "support/fixture.rs"]
mod fixture;

use mg_gff::Value;
use nwn_bake::creature::PartModel;
use nwn_bake::game::{self, Game, GameOptions, Haks, Tlk};
use nwn_bake::items::Items;
use nwn_bake::scene::{Spec, parts};

fn riders(tag: &str) -> (fixture::Fixture, Game) {
    let f = fixture::write(&fixture::dir(tag));
    fixture::write_hak(&f.user.join("hak/fx_kit.hak"), &fixture::kit_hak());
    fixture::write_hak(&f.user.join("hak/fx_rider.hak"), &fixture::rider_hak());
    let game = game::open(&GameOptions {
        root: Some(f.root.clone()),
        user: Some(f.user.clone()),
        haks: Haks::List(vec!["fx_rider".into(), "fx_kit".into()]),
        tlk: Tlk::None,
    })
    .unwrap();
    (f, game)
}

fn found<'a>(list: &'a [PartModel], slot: &str) -> &'a PartModel {
    list.iter().find(|p| p.slot == slot).unwrap_or_else(|| panic!("no {slot} in {list:?}"))
}

#[test]
fn a_part_with_no_model_is_listed_with_nothing_drawn() {
    let (f, game) = riders("parts-missing");
    let spec: Spec = serde_json::from_value(serde_json::json!({"objects": [
        {"character": {"race": "fxfolk", "armour": {"torso": 75}, "wings": 1}},
        {"character": {"race": "fxfolk"}},
    ]}))
    .unwrap();
    let drawn = parts(&game, &spec, &Items::game()).unwrap();
    let missing = &drawn[0].missing_parts;
    let chest = found(missing, "chest");
    assert_eq!((chest.field.as_str(), chest.number), ("ArmorPart_Torso", 75));
    assert_eq!(chest.model.as_deref(), Some("pmx0_chest075"));
    assert_eq!(chest.drawn, None);
    assert!(!drawn[0].models.iter().any(|m| m.model.starts_with("pmx0_chest")), "no chest drawn");
    let wings = found(missing, "wings");
    assert_eq!((wings.model.as_deref(), wings.drawn.as_deref()), (Some("fx_wings"), None));
    assert_eq!(missing.len(), 2, "{missing:?}");
    assert!(chest.to_string().contains("pmx0_chest075, nothing drawn"), "{chest}");
    assert!(drawn[1].missing_parts.is_empty(), "a bare body has every part: {:?}", drawn[1].missing_parts);
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn a_mounted_part_drawn_as_the_default_phenotype_s_is_not_missing() {
    let (f, game) = riders("parts-mounted");
    let spec: Spec =
        serde_json::from_value(serde_json::json!({"objects": [{"character": {"race": 0, "phenotype": 3, "cloak": 1, "tail": 1}}]}))
            .unwrap();
    let drawn = parts(&game, &spec, &Items::game()).unwrap();
    assert!(drawn[0].missing_parts.is_empty(), "{:?}", drawn[0].missing_parts);
    let all = nwn_bake::creature::parts::part_models(
        &game,
        &fixture::rider(&[("Phenotype", Value::Int(3)), ("BodyPart_Torso", Value::Byte(1))]).to_bytes().unwrap(),
        &Items::game(),
    )
    .unwrap();
    let head = found(&all, "head");
    assert_eq!((head.model.as_deref(), head.drawn.as_deref()), (Some("pmx3_head001"), Some("pmx0_head001")));
    assert!(head.default_phenotype && !head.missing(), "{head:?}");
    assert_eq!(head.from.as_deref(), Some("fx_rider.hak"));
    assert!(head.note.as_deref().unwrap().contains("default phenotype"), "{head}");
    assert_eq!(found(&all, "chest").drawn.as_deref(), Some("pmx0_chest001"));
    let skeleton = found(&all, "skeleton");
    assert!(skeleton.drawn.as_deref() == Some("pmx3") && !skeleton.default_phenotype, "its own: {skeleton:?}");
    let _ = std::fs::remove_dir_all(&f.base);
}

#[test]
fn every_model_says_where_it_comes_from_and_a_legacy_wings_field_is_read_only_alone() {
    let (f, game) = riders("parts-legacy");
    let read = |fields: &[(&str, Value)]| {
        nwn_bake::creature::parts::part_models(&game, &fixture::rider(fields).to_bytes().unwrap(), &Items::game()).unwrap()
    };
    // Only the legacy field: it is the one read.
    let all = read(&[("Wings", Value::Byte(1))]);
    let wings = found(&all, "wings");
    assert_eq!((wings.field.as_str(), wings.model.as_deref(), wings.drawn.as_deref()), ("Wings", Some("fx_wings"), None));
    let head = found(&all, "head");
    assert!(!head.missing() && head.from.as_deref() == Some("fx_rider.hak"), "{head:?}");
    assert_eq!(found(&all, "skeleton").drawn.as_deref(), Some("pmx0"));

    // Both: the EE field is read, and the legacy one is listed as not.
    let all = read(&[("Wings", Value::Byte(1)), ("Wings_New", Value::Dword(0))]);
    let wings = found(&all, "wings");
    assert_eq!((wings.field.as_str(), wings.number, wings.drawn.as_deref()), ("Wings", 1, None));
    assert!(wings.note.as_deref().unwrap().contains("Wings_New (0)"), "{wings}");
    assert_eq!(all.iter().filter(|p| p.slot == "wings").count(), 1, "row 0 of the EE field is none");
    let _ = std::fs::remove_dir_all(&f.base);
}
