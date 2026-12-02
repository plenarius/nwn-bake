// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! An animation bound to a model's nodes as the game client binds it, where that differs from the composition's (Moonglow binds a worn
//! model's nodes by name and passes over nodes numbered −1).
//!
//! Read from the client (`nwmain-linux`, NWN:EE 8193.37):
//! - Every node carries a part number. A compiled model has it in its file. A model read from text is numbered when its geometry is
//!   read: each node takes the number of the node of the same name (any case) among the children of its parent's match in the
//!   supermodel, and a node with no match takes −1. An animation read from text is numbered the same way against its own model.
//! - A creature's robe, cloak and other worn models are models of their own, which play the creature's animation by name through their
//!   own chain of supermodels, at the scale of that chain (the product of the `setanimationscale` of each model before the one whose
//!   animation it is).
//! - Playing walks the model's nodes and the animation's together from their roots. A child of a node is paired with the first child
//!   of the animation's matching node that has the same part number, looking from the same index on and round. So a node numbered −1
//!   is paired with an animation node numbered −1 under the same parent: a backpack's `Pack` under `torso_g` takes the keys of a
//!   skeleton's `Cloak_g`, which is −1 in the stock rider animations, and rises with it.
//! - A node keeps the transform the last animation that keyed it gave it: another animation that doesn't key it leaves it there.
//!   Pictures here are of one animation at one moment, so they show what that animation keys; after a walk, the client keeps showing it.
//!
//! Children of a node with no match keep the number the parser gave them, which no supermodel node has (inferred, not read): they match
//! nothing here.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use glam::Mat4;
use mg_mdl::{Animation, Model};
use mg_render::Instance;
use mg_render::anim::{Local, sample, time_in};

use crate::sync::Recover;

/// A node's part number: a number, −1 for none of the supermodel's, or `None` for a number no other node has.
type Number = Option<i32>;

/// The animations a creature's models stand in when the one asked for is missing (as the composition does).
const STANDING: [&str; 2] = ["pause1", "cpause1"];

/// One of a composition's models that plays an animation: the base or a worn part.
struct Played {
    model: Arc<Model>,
    /// Its animations and its supermodels', with the scale each plays at ([`mg_mdl::animations_scaled`]).
    chain: Vec<(String, Arc<Model>, f32)>,
    numbers: Vec<Number>,
    /// Worn by the base: the composition binds its nodes by name. Else (the base) by number where it has them.
    worn: bool,
}

/// The nodes of one model that the client moves with an animation and the composition doesn't: (model node, the animation and its
/// node, the scale its positions play at).
type Moves = Vec<(usize, Arc<Model>, usize, usize, f32)>;

/// What a composition's instances need to be posed as the client poses them ([`Rebinding::apply`]).
pub(crate) struct Rebinding<'a> {
    played: Vec<Played>,
    load: &'a dyn Fn(&str) -> Option<Arc<Model>>,
    /// By model and animation asked.
    moves: Mutex<HashMap<(usize, String), Arc<Moves>>>,
}

impl<'a> Rebinding<'a> {
    /// For `preview`'s base and its animated parts, their models loaded by `load` (the composition's loader, so the same files).
    pub(crate) fn new(preview: &mg_preview::Preview, load: &'a dyn Fn(&str) -> Option<Arc<Model>>) -> Rebinding<'a> {
        let mut played = Vec::new();
        let parts = std::iter::once((&preview.base, false)).chain(preview.parts.iter().filter(|p| p.animated).map(|p| (p, true)));
        for (part, worn) in parts {
            let Some(model) = load(&part.model) else { continue };
            let chain = mg_mdl::animations_scaled(&model, load);
            let numbers = numbers(&model, load);
            played.push(Played { model, chain, numbers, worn });
        }
        Rebinding { played, load, moves: Mutex::new(HashMap::new()) }
    }

    /// `instances` (of [`mg_preview::compose::Composed::instances`] for `animation` at `t`) with the nodes the client moves and the
    /// composition doesn't moved as the client moves them, and what hangs from them with them.
    pub(crate) fn apply(&self, instances: &mut [Instance], animation: &str, t: f32) {
        for inst in instances.iter_mut() {
            let Some(pose) = inst.pose.as_ref() else { continue };
            let name = &inst.model.model.name;
            let Some(i) = self.played.iter().position(|p| p.model.name.eq_ignore_ascii_case(name)) else { continue };
            if let Some(posed) = self.rebound(i, animation, pose, t) {
                inst.pose = Some(Arc::new(posed));
            }
        }
    }

    /// Model `i`'s `pose` (model-space, as composed) for `animation` at `t`, as the client poses it; `None` where they agree.
    fn rebound(&self, i: usize, animation: &str, pose: &[Mat4], t: f32) -> Option<Vec<Mat4>> {
        let model = &self.played[i].model;
        let moves = self.moves_of(i, animation);
        if moves.is_empty() || pose.len() != model.nodes.len() {
            return None;
        }
        let mut locals: HashMap<usize, Local> = HashMap::new();
        for (node, owner, anim, k, scale) in moves.iter() {
            let a = &owner.animations[*anim];
            let n = &model.nodes[*node];
            let (mut pos, mut orient, mut size) = (n.position, n.orientation, n.scale);
            for c in &a.nodes[*k].controllers {
                let v = sample(c, time_in(a, t));
                match (c.name.as_str(), v.len()) {
                    ("position", 3) => pos = [v[0] * scale, v[1] * scale, v[2] * scale],
                    ("orientation", 4) => orient = [v[0], v[1], v[2], v[3]],
                    ("scale", 1) => size = v[0],
                    _ => {}
                }
            }
            locals.insert(*node, Local::new(pos, orient, size));
        }
        Some(moved(model, pose, &locals))
    }

    fn moves_of(&self, i: usize, animation: &str) -> Arc<Moves> {
        let key = (i, animation.to_ascii_lowercase());
        if let Some(m) = self.moves.locked().get(&key) {
            return m.clone();
        }
        let m = Arc::new(self.find_moves(&self.played[i], animation));
        self.moves.locked().insert(key, m.clone());
        m
    }

    fn find_moves(&self, p: &Played, animation: &str) -> Moves {
        let find = |name: &str| p.chain.iter().find(|(n, ..)| n.eq_ignore_ascii_case(name));
        let found = find(animation).or_else(|| {
            let standing = STANDING.iter().any(|s| s.eq_ignore_ascii_case(animation));
            if standing { STANDING.iter().find_map(|s| find(s)) } else { None }
        });
        let Some((name, owner, scale)) = found else { return Vec::new() };
        let Some(index) = owner.animations.iter().position(|a| a.name.eq_ignore_ascii_case(name)) else { return Vec::new() };
        let anim = &owner.animations[index];
        let anim_numbers = animation_numbers(anim, owner, self.load);
        let mut out = Vec::new();
        for (node, k) in pairs(&p.model, &p.numbers, anim, &anim_numbers) {
            let a = &anim.nodes[k];
            if a.controllers.is_empty() || composition_binds(p, node, a) {
                continue;
            }
            // (Its own animation plays as keyed; the client counts no scale for the model whose animation it is.)
            out.push((node, owner.clone(), index, k, *scale));
        }
        out
    }
}

/// `composed`'s instances (of `preview`, its models loaded by `load`) for `animation` at `t`, placed by `transform`, posed as the client
/// poses them ([`Rebinding::apply`]).
pub(crate) fn instances(
    composed: &mg_preview::compose::Composed,
    preview: &mg_preview::Preview,
    load: &dyn Fn(&str) -> Option<Arc<Model>>,
    animation: &str,
    t: f32,
    transform: Mat4,
) -> Vec<Instance> {
    let mut out = composed.instances(Some(animation), t, transform);
    Rebinding::new(preview, load).apply(&mut out, animation, t);
    out
}

/// Whether the composition moves the model's node `node` with the animation node `a` (Moonglow's rule: a worn model's nodes by name, the
/// base's by number where every node has one, else by name).
fn composition_binds(p: &Played, node: usize, a: &mg_mdl::AnimNode) -> bool {
    let n = &p.model.nodes[node];
    let numbered = !p.worn && p.model.nodes.iter().all(|n| n.part.is_some());
    match a.part.filter(|_| numbered) {
        Some(part) => part >= 0 && n.part == Some(part),
        None => n.name.eq_ignore_ascii_case(&a.name),
    }
}

/// Each node's children, in order, of nodes given in pre-order with their parents.
fn children(parents: impl Iterator<Item = Option<usize>>) -> Vec<Vec<usize>> {
    let parents: Vec<Option<usize>> = parents.collect();
    let mut out = vec![Vec::new(); parents.len()];
    for (i, p) in parents.iter().enumerate() {
        if let Some(p) = p.filter(|&p| p < i) {
            out[p].push(i);
        }
    }
    out
}

/// `model`'s part numbers, as the client has them: a compiled model's own; a text model's matched against its supermodel's
/// (`load`), parent by parent.
pub(crate) fn numbers(model: &Model, load: &dyn Fn(&str) -> Option<Arc<Model>>) -> Vec<Number> {
    numbers_in(model, load, 0)
}

/// [`numbers`], `depth` supermodels down (a chain that loops stops).
fn numbers_in(model: &Model, load: &dyn Fn(&str) -> Option<Arc<Model>>, depth: usize) -> Vec<Number> {
    if model.nodes.iter().all(|n| n.part.is_some()) {
        return model.nodes.iter().map(|n| n.part).collect();
    }
    let sup = model.supermodel.as_deref().filter(|_| depth < 32).and_then(load);
    let Some(sup) = sup else {
        // (No supermodel: numbered in the order read, which matches its own animations' by name.)
        return (0..model.nodes.len()).map(|i| i32::try_from(i).ok()).collect();
    };
    let sup_numbers = numbers_in(&sup, load, depth + 1);
    let mine = children(model.nodes.iter().map(|n| n.parent));
    let theirs = children(sup.nodes.iter().map(|n| n.parent));
    let mut out = vec![None; model.nodes.len()];
    let roots = |m: &Model| (0..m.nodes.len()).find(|&i| m.nodes[i].parent.is_none());
    if let (Some(r), Some(s)) = (roots(model), roots(&sup)) {
        let names: Vec<&str> = model.nodes.iter().map(|n| n.name.as_str()).collect();
        let others: Vec<&str> = sup.nodes.iter().map(|n| n.name.as_str()).collect();
        synchronize(r, s, &names, &others, &mine, &theirs, &sup_numbers, &mut out);
    }
    out
}

/// The client's numbering by name: node `i` takes the number of `j`, and each of its children that of the child of `j` of the same name
/// (any case), else −1 (its own children then keep none).
fn synchronize(
    i: usize,
    j: usize,
    name: &[&str],
    other: &[&str],
    mine: &[Vec<usize>],
    theirs: &[Vec<usize>],
    their_numbers: &[Number],
    out: &mut [Number],
) {
    out[i] = their_numbers[j];
    for &c in &mine[i] {
        match theirs[j].iter().find(|&&d| name[c].eq_ignore_ascii_case(other[d])) {
            Some(&d) => synchronize(c, d, name, other, mine, theirs, their_numbers, out),
            None => out[c] = Some(-1),
        }
    }
}

/// `anim`'s node numbers: its own where it was compiled, else matched by name against `owner`, the model whose animation it is.
fn animation_numbers(anim: &Animation, owner: &Model, load: &dyn Fn(&str) -> Option<Arc<Model>>) -> Vec<Number> {
    if anim.nodes.iter().all(|n| n.part.is_some()) {
        return anim.nodes.iter().map(|n| n.part).collect();
    }
    let owner_numbers = numbers(owner, load);
    let mine = children(anim.nodes.iter().map(|n| n.parent));
    let theirs = children(owner.nodes.iter().map(|n| n.parent));
    let mut out = vec![None; anim.nodes.len()];
    let anim_root = anim.nodes.iter().position(|n| n.parent.is_none());
    let owner_root = owner.nodes.iter().position(|n| n.parent.is_none());
    if let (Some(r), Some(s)) = (anim_root, owner_root) {
        let names: Vec<&str> = anim.nodes.iter().map(|n| n.name.as_str()).collect();
        let others: Vec<&str> = owner.nodes.iter().map(|n| n.name.as_str()).collect();
        synchronize(r, s, &names, &others, &mine, &theirs, &owner_numbers, &mut out);
    }
    out
}

/// The client's pairing of `model`'s nodes with `anim`'s, from the roots down: (model node, animation node).
fn pairs(model: &Model, numbers: &[Number], anim: &Animation, anim_numbers: &[Number]) -> Vec<(usize, usize)> {
    let mine = children(model.nodes.iter().map(|n| n.parent));
    let theirs = children(anim.nodes.iter().map(|n| n.parent));
    let mut out = Vec::new();
    let (Some(r), Some(s)) = (model.nodes.iter().position(|n| n.parent.is_none()), anim.nodes.iter().position(|n| n.parent.is_none()))
    else {
        return out;
    };
    let mut stack = vec![(r, s)];
    while let Some((i, j)) = stack.pop() {
        out.push((i, j));
        let options = &theirs[j];
        if options.is_empty() {
            continue;
        }
        for (c, &child) in mine[i].iter().enumerate() {
            let Some(number) = numbers[child] else { continue };
            let found = (0..options.len()).map(|o| options[(c + o) % options.len()]).find(|&d| anim_numbers[d] == Some(number));
            if let Some(d) = found {
                stack.push((child, d));
            }
        }
    }
    out
}

/// `pose` (model-space) with the nodes in `locals` at those transforms relative to their parents, and every node under one of them
/// carried along (its transform relative to its parent kept).
fn moved(model: &Model, pose: &[Mat4], locals: &HashMap<usize, Local>) -> Vec<Mat4> {
    let mut out: Vec<Mat4> = pose.to_vec();
    let mut changed = vec![false; pose.len()];
    for (i, n) in model.nodes.iter().enumerate() {
        let parent = n.parent.filter(|&p| p < i);
        let above = |m: &[Mat4]| parent.map_or(Mat4::IDENTITY, |p| m[p]);
        if let Some(l) = locals.get(&i) {
            out[i] = above(&out) * l.matrix();
            changed[i] = true;
        } else if let Some(p) = parent.filter(|&p| changed[p]) {
            out[i] = out[p] * (pose[p].inverse() * pose[i]);
            changed[i] = true;
        }
    }
    out
}

#[cfg(test)]
mod tests;
