// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Which model each of a creature's parts names, and what is drawn for it: the model itself, another one the game falls back to, or
//! nothing. Moonglow's composition (`mg_preview::creature`) takes the fallbacks without a word, so a part that the game lacks for
//! the creature's race, gender or phenotype looked the same in a picture as one that is there. The rules here are that
//! composition's, read the same way: a part is looked for on the creature's own phenotype's skeleton, then on its `DefaultPhenoType`'s
//! (phenotype.2da); a helmet whose model is nowhere is its base item's `DefaultModel`; any other part whose model is nowhere is
//! left off.

use anyhow::Result;
use mg_core::ResRef;
use mg_gff::{Gff, Struct};
use mg_rules::GameData;
use mg_rules::models::{self, BODY_PARTS};
use serde::{Deserialize, Serialize};

use crate::items::Items;

/// A 2da cell that says something: trimmed, not empty and not `****`. (A macro: the table's type is Moonglow's `mg_2da::TwoDa`,
/// which nwn-bake does not depend on by name.)
macro_rules! cell {
    ($t:expr, $row:expr, $column:expr) => {
        $t.get($row, $column).map(str::trim).filter(|v| !v.is_empty() && *v != "****")
    };
}

/// A model one of a creature's parts names, and what is drawn in its place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PartModel {
    /// The part: `skeleton`, `head`, `helmet`, `robe`, `cloak`, `wings`, `tail`, or a body part by its name in the models (capart.2da
    /// `MDLNAME`: `chest`, `shinl`, `bicepr`, ...).
    pub slot: String,
    /// The field its number was read from: the creature's (`BodyPart_Torso`, `Wings_New`, the legacy `Wings`), the armour's
    /// (`ArmorPart_Torso`), the cloak's or helmet's (`ModelPart1`), or `Appearance_Type` for the skeleton.
    pub field: String,
    /// The number in that field: a part number, or a row of the 2da the part is looked up in.
    pub number: i64,
    /// The model asked for, on the creature's own skeleton. None when the 2da row names no model (an empty or missing row).
    pub model: Option<String>,
    /// The model drawn: the one asked for, a fallback, or None for nothing.
    pub drawn: Option<String>,
    /// Where the drawn model comes from: a hak (`name.hak`), `override`, or `game` for the base game's own files.
    pub from: Option<String>,
    /// Why another model or none is drawn, in words; None when the model asked for is drawn.
    pub note: Option<String>,
    /// The model drawn is the default phenotype's (phenotype.2da `DefaultPhenoType`): how the game draws a mounted or large body's
    /// parts that only phenotype 0 has, so not a part missing.
    pub default_phenotype: bool,
}

impl PartModel {
    /// Whether the part is not drawn as the game means it to be: nothing drawn, or a stand-in that is not the default phenotype's
    /// (a helmet's base item model).
    pub fn missing(&self) -> bool {
        self.model.is_none() || (self.drawn != self.model && !self.default_phenotype)
    }
}

impl std::fmt::Display for PartModel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let asked = self.model.as_deref().unwrap_or("no model");
        write!(f, "{} ({} {}): {asked}", self.slot, self.field, self.number)?;
        match (&self.drawn, &self.note) {
            (Some(d), _) if Some(d) == self.model.as_ref() => Ok(()),
            (Some(d), Some(n)) => write!(f, ", drawn as {d}: {n}"),
            (Some(d), None) => write!(f, ", drawn as {d}"),
            (None, Some(n)) => write!(f, ", nothing drawn: {n}"),
            (None, None) => write!(f, ", nothing drawn"),
        }
    }
}

/// Equipment slots (`Equip_ItemList` struct ids), as `mg_preview` reads them.
const HEAD: u32 = 0x1;
const CHEST: u32 = 0x2;
const CLOAK: u32 = 0x40;

/// Every model the creature in `gff_bytes` (a .utc or .bic) names for its body, what is drawn for each and where it comes from: the
/// skeleton (or a single-model creature's model), each body part, the robe, the cloak, the head or helmet, the wings and the tail. A
/// blueprint's equipped items are read from `items`; one not found, or that the game takes off the creature, is not worn here
/// either. Weapons and shields are not listed: `item-thumb` reports an item's models.
pub fn part_models(game: &GameData, gff_bytes: &[u8], items: &Items) -> Result<Vec<PartModel>> {
    of_gff(game, &Gff::read(gff_bytes)?, items)
}

/// [`part_models`] of a creature read already.
pub(crate) fn of_gff(game: &GameData, gff: &Gff, items: &Items) -> Result<Vec<PartModel>> {
    let found = crate::items::equipped(game, &gff.root, &items.clone().strict(false))?;
    Ok(models_of(game, &gff.root, &|r| found.get(r)))
}

/// [`part_models`] of a creature read already, those not drawn as asked.
pub(crate) fn missing_parts(game: &GameData, gff: &Gff, items: &Items) -> Result<Vec<PartModel>> {
    Ok(of_gff(game, gff, items)?.into_iter().filter(PartModel::missing).collect())
}

/// [`part_models`] of a creature's fields, its equipped items named by resref read with `item`.
pub(crate) fn models_of(game: &GameData, utc: &Struct, item: &dyn Fn(ResRef) -> Option<Gff>) -> Vec<PartModel> {
    let mut out = Vec::new();
    // (A table the game does not have is no part.)
    let Ok(appearance) = game.table("appearance") else { return out };
    let has = |m: &str| models::has_model(&game.resman, m);
    let from = |m: &str| origin(game, m);
    let row = number(utc, "Appearance_Type");
    let Ok(r) = usize::try_from(row) else { return out };
    let model_type = cell!(appearance, r, "MODELTYPE").unwrap_or("S").to_ascii_uppercase();
    let worn = |slot: u32| -> Option<Struct> {
        let s = utc.list("Equip_ItemList")?.iter().find(|s| s.id == slot)?;
        let it = match s.resref("EquippedRes") {
            Some(r) if !r.is_empty() => item(r)?.root,
            _ => s.clone(),
        };
        game.wear_problem(utc, &it).is_none().then_some(it)
    };
    let part = |slot: &str, field: &str, number: i64, model: Option<String>, drawn: Option<String>, note: Option<String>| PartModel {
        slot: slot.into(),
        field: field.into(),
        number,
        from: drawn.as_deref().and_then(from),
        note: if drawn.is_some() && drawn == model { None } else { note },
        model,
        drawn,
        default_phenotype: false,
    };

    if !model_type.starts_with('P') {
        if let Some(m) = cell!(appearance, r, "RACE").map(str::to_ascii_lowercase) {
            let drawn = has(&m).then(|| m.clone());
            out.push(part("skeleton", "Appearance_Type", row, Some(m), drawn, Some("not found".into())));
        }
        wings_and_tail(game, utc, [false, false], &part, &mut out);
        return out;
    }

    let genders = game.table("gender").ok();
    let phenotypes = game.table("phenotype").ok();
    let Some([skeleton, fallback]) = models::skeletons(utc, &appearance, genders.as_deref(), phenotypes.as_deref()) else { return out };
    let default_note = || format!("not found; drawn as the default phenotype's ({fallback})");
    // A part's model on the creature's own skeleton, and what is drawn: that, else the default phenotype's, else nothing.
    let find = |name: &str, n: i64| -> (String, Option<String>, String) {
        let on = |s: &str| match name {
            "cloak" => models::body_cloak_model(s, n),
            _ => models::body_part_model(s, name, n),
        };
        let asked = on(&skeleton);
        let drawn = [on(&skeleton), on(&fallback)].into_iter().find(|m| has(m));
        let note = match (&drawn, skeleton == fallback) {
            (Some(_), _) => default_note(),
            (None, true) => "not found".into(),
            (None, false) => format!("not found, nor on the default phenotype's skeleton ({fallback})"),
        };
        (asked, drawn, note)
    };
    let skel = if has(&skeleton) { Some(skeleton.clone()) } else { Some(fallback.clone()).filter(|f| has(f)) };
    out.push(part("skeleton", "Phenotype", number(utc, "Phenotype"), Some(skeleton.clone()), skel, Some(default_note())));

    let armor = worn(CHEST);
    let robe = armor.as_ref().map_or(0, |a| number(a, "ArmorPart_Robe"));
    let robes = game.table("parts_robe").ok();
    let hidden = |mdlname: &str| {
        robe > 0 && robes.as_ref().and_then(|t| cell!(t, robe as usize, &format!("HIDE{}", mdlname.to_ascii_uppercase()))) == Some("1")
    };
    if robe > 0 {
        let (asked, drawn, note) = find("robe", robe);
        out.push(part("robe", "ArmorPart_Robe", robe, Some(asked), drawn, Some(note)));
    }

    let mut hide = [false; 4]; // left shoulder, right shoulder, wings, tail
    if let Some(c) = worn(CLOAK) {
        let n = number(&c, "ModelPart1");
        if let Ok(cloaks) = game.table("cloakmodel") {
            let row = n.max(0) as usize;
            let flag = |col| cell!(cloaks, row, col) == Some("1");
            hide = [flag("HIDESHOL"), flag("HIDESHOR"), flag("HIDEWING"), flag("HIDETAIL")];
            match cell!(cloaks, row, "MODEL").and_then(|m| m.parse::<i64>().ok()) {
                Some(m) => {
                    let (asked, drawn, note) = find("cloak", m);
                    out.push(part("cloak", "ModelPart1", n, Some(asked), drawn, Some(note)));
                }
                None => out.push(part("cloak", "ModelPart1", n, None, None, Some(format!("cloakmodel.2da row {n} names no model")))),
            }
        }
    }

    if let Ok(capart) = game.table("capart") {
        for row in 0..capart.len() {
            let Some(mdlname) = cell!(capart, row, "MDLNAME").map(str::to_ascii_lowercase) else { continue };
            let Some(&(_, body_field, armor_field)) = BODY_PARTS.iter().find(|(n, _, _)| *n == mdlname) else { continue };
            if hidden(&mdlname) || (mdlname == "shol" && hide[0]) || (mdlname == "shor" && hide[1]) {
                continue;
            }
            // The armour's part covers the creature's own unless it is bare skin (1) or nothing, as `mg_preview` composes it.
            let on_armor = armor.as_ref().map_or(0, |a| number(a, armor_field));
            let (field, n) = if on_armor > 1 { (armor_field, on_armor) } else { (body_field, number(utc, body_field)) };
            if n <= 0 {
                continue;
            }
            let (asked, drawn, note) = find(&mdlname, n);
            out.push(part(&mdlname, field, n, Some(asked), drawn, Some(note)));
        }
    }

    match worn(HEAD) {
        Some(h) => {
            let n = number(&h, "ModelPart1");
            let asked = models::helmet_model(n);
            let default = || {
                let baseitems = game.table("baseitems").ok()?;
                let row = usize::try_from(number(&h, "BaseItem")).ok()?;
                cell!(baseitems, row, "DefaultModel").map(str::to_ascii_lowercase).filter(|m| has(m))
            };
            let drawn = Some(asked.clone()).filter(|m| has(m)).or_else(default);
            let note = if drawn.is_some() { "not found; drawn as its base item's DefaultModel" } else { "not found" };
            out.push(part("helmet", "ModelPart1", n, Some(asked), drawn, Some(note.into())));
        }
        None => {
            let n = number(utc, "Appearance_Head");
            if n > 0 {
                let (asked, drawn, note) = find("head", n);
                out.push(part("head", "Appearance_Head", n, Some(asked), drawn, Some(note)));
            }
        }
    }
    wings_and_tail(game, utc, [hide[2], hide[3]], &part, &mut out);
    if fallback != skeleton {
        let theirs = |d: &str| d == fallback || d.strip_prefix(fallback.as_str()).is_some_and(|rest| rest.starts_with('_'));
        for p in &mut out {
            p.default_phenotype = p.drawn != p.model && p.drawn.as_deref().is_some_and(theirs);
        }
    }
    out
}

/// The wings and the tail, from wingmodel.2da and tailmodel.2da: the EE field (`Wings_New`, `Tail_New`) where the creature has one,
/// else the legacy one (`Wings`, `Tail`), as the game reads them. A legacy field that the EE field overrides with another row is
/// listed too, as not drawn: a blueprint made before EE can carry both. `hide`: the cloak hides the wings, the tail.
fn wings_and_tail(
    game: &GameData,
    utc: &Struct,
    hide: [bool; 2],
    part: &dyn Fn(&str, &str, i64, Option<String>, Option<String>, Option<String>) -> PartModel,
    out: &mut Vec<PartModel>,
) {
    for ((slot, table, [new, legacy]), hidden) in
        [("wings", "wingmodel", ["Wings_New", "Wings"]), ("tail", "tailmodel", ["Tail_New", "Tail"])].into_iter().zip(hide)
    {
        let (read, n) = match (utc.integer(new), utc.integer(legacy)) {
            (Some(n), legacy_n) => {
                if let Some(l) = legacy_n.filter(|&l| l > 0 && l != n) {
                    let note = format!("the legacy field: the game reads {new} ({n}) instead");
                    out.push(part(slot, legacy, l, model_in(game, table, l), None, Some(note)));
                }
                (new, n)
            }
            (None, Some(n)) => (legacy, n),
            (None, None) => continue,
        };
        if n <= 0 || hidden {
            continue;
        }
        let asked = model_in(game, table, n);
        let drawn = asked.clone().filter(|m| models::has_model(&game.resman, m));
        let note = match &asked {
            Some(_) => "not found".to_string(),
            None => format!("{table}.2da row {n} names no model"),
        };
        out.push(part(slot, read, n, asked, drawn, Some(note)));
    }
}

/// The `MODEL` of row `n` of `table` (lower case); None for an empty row or one that isn't there.
fn model_in(game: &GameData, table: &str, n: i64) -> Option<String> {
    let t = game.table(table).ok()?;
    cell!(t, usize::try_from(n).ok()?, "MODEL").map(str::to_ascii_lowercase)
}

/// Where model `name` is read from: `name.hak`, `override`, or `game`.
fn origin(game: &GameData, name: &str) -> Option<String> {
    let key = mg_resman::ResKey::parse(name, mg_core::ResType::MDL)?;
    let label = game.resman.origin(&key)?;
    Some(match label.split_once(':') {
        Some(("hak", hak)) => format!("{hak}.hak"),
        Some(("key", _)) => "game".into(),
        _ => label.to_string(),
    })
}

/// A part number field, its EE twin where there is one (a head past 255).
fn number(s: &Struct, label: &str) -> i64 {
    mg_rules::items::part_number(s, label).unwrap_or(0)
}
