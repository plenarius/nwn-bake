// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

use glam::Vec3;
use mg_render::anim::pose_worn;

use super::*;

/// An ASCII model `name` on `sup` (`NULL`: none), its nodes under its root, and its animations.
fn model(name: &str, sup: &str, nodes: &str, anims: &str) -> Model {
    let s = format!(
        "newmodel {name}\nsetsupermodel {name} {sup}\nclassification character\nsetanimationscale 1\nbeginmodelgeom {name}\n\
         node dummy {name}\n  parent NULL\nendnode\n{nodes}endmodelgeom {name}\n{anims}donemodel {name}\n"
    );
    Model::read(s.as_bytes()).unwrap()
}

fn node(name: &str, parent: &str, z: f32) -> String {
    format!("node dummy {name}\n  parent {parent}\n  position 0 0 {z}\nendnode\n")
}

/// An animation of `m` keying each (node, parent, z) of `keys` to that height.
fn anim(name: &str, m: &str, keys: &[(&str, &str, f32)]) -> String {
    let mut s = format!("newanim {name} {m}\n  length 1\n  transtime 0\n  animroot {m}\nnode dummy {m}\n  parent NULL\nendnode\n");
    for (n, p, z) in keys {
        s += &format!("node dummy {n}\n  parent {p}\n  positionkey 1\n    0 0 0 {z}\nendnode\n");
    }
    s + &format!("doneanim {name} {m}\n")
}

/// `m` as a compiled model has it: each node and animation node numbered as `numbers` names it (−1 for any other).
fn compiled(mut m: Model, numbers: &[(&str, i32)]) -> Model {
    let of = |name: &str| numbers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map_or(-1, |(_, k)| *k);
    for n in &mut m.nodes {
        n.part = Some(of(&n.name));
    }
    for a in &mut m.animations {
        for n in &mut a.nodes {
            n.part = Some(of(&n.name));
        }
    }
    m
}

/// A rider's skeleton: `Cloak_g` under `torso_g` is numbered −1, and only its `walk` keys it (half a metre up).
fn skeleton() -> Arc<Model> {
    let nodes = node("rootdummy", "skel", 1.0) + &node("torso_g", "rootdummy", 0.0) + &node("Cloak_g", "torso_g", 0.1);
    let anims = anim("pause1", "skel", &[("rootdummy", "skel", 1.0)])
        + &anim("walk", "skel", &[("rootdummy", "skel", 1.0), ("torso_g", "rootdummy", 0.0), ("Cloak_g", "torso_g", 0.5)]);
    Arc::new(compiled(model("skel", "NULL", &nodes, &anims), &[("skel", 0), ("rootdummy", 1), ("torso_g", 2)]))
}

/// A backpack worn on it: its own `Pack` (with a strap) under `torso_g`, on the skeleton as its supermodel.
fn backpack() -> Arc<Model> {
    let nodes =
        node("rootdummy", "bag", 1.0) + &node("torso_g", "rootdummy", 0.0) + &node("Pack", "torso_g", 0.0) + &node("strap", "Pack", 0.2);
    Arc::new(compiled(model("bag", "skel", &nodes, ""), &[("bag", 0), ("rootdummy", 1), ("torso_g", 2), ("strap", 7)]))
}

fn rebinding<'a>(worn: &Arc<Model>, load: &'a dyn Fn(&str) -> Option<Arc<Model>>) -> Rebinding<'a> {
    let played = Played { model: worn.clone(), chain: mg_mdl::animations_scaled(worn, load), numbers: numbers(worn, load), worn: true };
    Rebinding { played: vec![played], load, moves: Mutex::new(HashMap::new()) }
}

fn height(pose: &[Mat4], m: &Model, name: &str) -> f32 {
    let i = m.nodes.iter().position(|n| n.name == name).unwrap();
    pose[i].transform_point3(Vec3::ZERO).z
}

#[test]
fn a_worn_node_numbered_minus_one_takes_the_keys_of_the_skeletons_minus_one_node() {
    let skel = skeleton();
    let pack = backpack();
    let load = |n: &str| n.eq_ignore_ascii_case("skel").then(|| skel.clone());
    let r = rebinding(&pack, &load);
    let walk = skel.animations.iter().find(|a| a.name == "walk").unwrap();
    // As composed: by name, so the pack stays on the torso, at 1 m.
    let composed = pose_worn(&pack, walk, 0.0, 1.0);
    assert!((height(&composed, &pack, "Pack") - 1.0).abs() < 1e-5);
    // As the client poses it: half a metre up, its strap with it.
    let client = r.rebound(0, "walk", &composed, 0.0).expect("the walk moves the pack");
    assert!((height(&client, &pack, "Pack") - 1.5).abs() < 1e-5);
    assert!((height(&client, &pack, "strap") - 1.7).abs() < 1e-5);
    // Standing keys no −1 node: as composed.
    let pause = skel.animations.iter().find(|a| a.name == "pause1").unwrap();
    assert!(r.rebound(0, "pause1", &pose_worn(&pack, pause, 0.0, 1.0), 0.0).is_none());
}

#[test]
fn a_text_models_nodes_are_numbered_by_name_parent_by_parent() {
    let skel = skeleton();
    let load = |n: &str| n.eq_ignore_ascii_case("skel").then(|| skel.clone());
    // `TORSO_G` matches in any case; `Pack` matches nothing (−1) and its child keeps no number; `rootdummy` under `torso_g` is not the
    // skeleton's (that one is under the root).
    let nodes = node("rootdummy", "bag", 1.0)
        + &node("TORSO_G", "rootdummy", 0.0)
        + &node("Pack", "TORSO_G", 0.0)
        + &node("strap", "Pack", 0.2)
        + &node("rootdummy", "TORSO_G", 0.0);
    let pack = model("bag", "skel", &nodes, "");
    assert_eq!(numbers(&pack, &load), [Some(0), Some(1), Some(2), Some(-1), None, Some(-1)]);
}

#[test]
fn a_node_is_paired_looking_from_its_own_index_round() {
    // Two −1 nodes under the skeleton's torso: the worn model's second child of the torso pairs with the second.
    let nodes =
        node("rootdummy", "skel", 1.0) + &node("torso_g", "rootdummy", 0.0) + &node("a", "torso_g", 0.0) + &node("b", "torso_g", 0.0);
    let keys = [("rootdummy", "skel", 1.0), ("torso_g", "rootdummy", 0.0), ("a", "torso_g", 0.3), ("b", "torso_g", 0.6)];
    let skel =
        Arc::new(compiled(model("skel", "NULL", &nodes, &anim("walk", "skel", &keys)), &[("skel", 0), ("rootdummy", 1), ("torso_g", 2)]));
    let load = |n: &str| n.eq_ignore_ascii_case("skel").then(|| skel.clone());
    let worn_nodes =
        node("rootdummy", "w", 1.0) + &node("torso_g", "rootdummy", 0.0) + &node("x", "torso_g", 0.0) + &node("y", "torso_g", 0.0);
    let worn = Arc::new(compiled(model("w", "skel", &worn_nodes, ""), &[("w", 0), ("rootdummy", 1), ("torso_g", 2)]));
    let r = rebinding(&worn, &load);
    let walk = &skel.animations[0];
    let client = r.rebound(0, "walk", &pose_worn(&worn, walk, 0.0, 1.0), 0.0).unwrap();
    assert!((height(&client, &worn, "x") - 1.3).abs() < 1e-5);
    assert!((height(&client, &worn, "y") - 1.6).abs() < 1e-5);
}
