// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! A character described in a scene's spec instead of a blueprint file: a race, a gender and a phenotype, with a cloak, a robe,
//! armour parts, a tail (a horse is one) and wings. A picture of an armour, a cloak or a mount needs a body to wear it, and one
//! built by hand as a `.utc` is easy to get wrong (a head left at 0 draws no head). Every body part the spec leaves out is the
//! race's first, the head included, as [`mg_preview::CreatureLook`] dresses a bare body.

use std::collections::BTreeMap;

use anyhow::{Context, Result, ensure};
use mg_gff::{Struct, Value};
use mg_rules::GameData;
use mg_rules::models::BODY_PARTS;
use serde::Deserialize;

/// A row of a 2da by number, or by its label.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Row {
    /// The row's number.
    Number(u32),
    /// Its label (any case; spaces, `-` and `_` ignored).
    Label(String),
}

/// A character's looks. Numbers are rows of the game's 2da files and part numbers, as the toolset shows them.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Character {
    /// A racialtypes.2da row, by number or label (`"human"`, `"halfelf"`); its `Appearance` is the body. Human when left out.
    pub race: Option<Row>,
    /// An appearance.2da row, for a body other than the race's own.
    pub appearance: Option<u16>,
    /// `"male"` or `"female"` (or a gender.2da row); male when left out.
    pub gender: Option<Row>,
    /// A phenotype.2da row: 0 normal, 2 large, 3 and 5 mounted (0 when left out).
    #[serde(default)]
    pub phenotype: u8,
    /// The head's number (1 when left out).
    #[serde(default = "first")]
    pub head: u16,
    /// Body parts other than the first, by part: `{"torso": 2}`. Every part left out is 1, but the belt and the shoulders, which a
    /// bare body has none of (0).
    #[serde(default)]
    pub body: BTreeMap<String, u16>,
    /// An armour's parts, by part, `robe` among them: `{"torso": 5, "lshoul": 3}`. A part of 0 or 1 shows the body's.
    #[serde(default)]
    pub armour: BTreeMap<String, u16>,
    /// A parts_robe.2da row worn over the armour (the same as `armour`'s `robe`).
    pub robe: Option<u16>,
    /// A cloakmodel.2da row.
    pub cloak: Option<u16>,
    /// A tailmodel.2da row: a tail, or a horse under a rider of a mounted phenotype.
    pub tail: Option<u32>,
    /// A wingmodel.2da row.
    pub wings: Option<u32>,
    /// PLT colours by layer: `skin`, `hair`, `tattoo1`, `tattoo2` on the body; `cloth1`, `cloth2`, `leather1`, `leather2`,
    /// `metal1`, `metal2` on the armour and the cloak.
    #[serde(default)]
    pub colours: BTreeMap<String, u8>,
}

fn first() -> u16 {
    1
}

/// The body's colour fields, by their names in [`Character::colours`].
const BODY_COLOURS: [(&str, &str); 4] =
    [("skin", "Color_Skin"), ("hair", "Color_Hair"), ("tattoo1", "Color_Tattoo1"), ("tattoo2", "Color_Tattoo2")];

/// An item's colour fields, by their names in [`Character::colours`].
const ITEM_COLOURS: [(&str, &str); 6] = [
    ("cloth1", "Cloth1Color"),
    ("cloth2", "Cloth2Color"),
    ("leather1", "Leather1Color"),
    ("leather2", "Leather2Color"),
    ("metal1", "Metal1Color"),
    ("metal2", "Metal2Color"),
];

/// Equipment slots (`Equip_ItemList` struct ids) and base items.
const CHEST: u32 = 0x2;
const CLOAK: u32 = 0x40;
const BASE_ARMOUR: i32 = 16;
const BASE_CLOAK: i32 = 80;

/// A 2da label as compared: lower case, letters and digits only.
fn plain(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The index in [`BODY_PARTS`] of the part `name`: its name in the part models (`chest`, `shinl`) or in the fields (`torso`,
/// `lshin`).
fn part(name: &str) -> Option<usize> {
    let name = plain(name);
    BODY_PARTS
        .iter()
        .position(|(mdl, _, field)| name == *mdl || Some(name.as_str()) == field.strip_prefix("ArmorPart_").map(plain).as_deref())
}

/// A part number field, with its EE twin (`x<label>`, a WORD) for a number past 255, as the game writes one.
fn set_number(s: &mut Struct, label: &str, n: u16) {
    s.set(label, Value::Byte(n.min(255) as u8));
    if n > 255 {
        s.set(&mg_rules::items::wide_label(label), Value::Word(n));
    }
}

impl Character {
    /// Checks it without the game: the part and colour names, the gender.
    pub fn check(&self) -> Result<()> {
        for name in self.body.keys() {
            ensure!(part(name).is_some(), "body part {name:?}: not a part ({})", part_names());
        }
        for name in self.armour.keys() {
            ensure!(plain(name) == "robe" || part(name).is_some(), "armour part {name:?}: not a part (robe, {})", part_names());
        }
        let known = BODY_COLOURS.iter().chain(&ITEM_COLOURS).map(|(n, _)| *n).collect::<Vec<_>>();
        for name in self.colours.keys() {
            ensure!(known.contains(&plain(name).as_str()), "colour {name:?}: not a layer ({})", known.join(", "));
        }
        if let Some(Row::Label(g)) = &self.gender {
            ensure!(matches!(plain(g).as_str(), "male" | "m" | "female" | "f"), "gender {g:?}: male or female");
        }
        if let Some(Row::Label(r)) = &self.race {
            ensure!(!plain(r).is_empty(), "race {r:?}: a racialtypes.2da label or row");
        }
        Ok(())
    }

    /// What names it, for messages: `human female, phenotype 3`.
    pub fn describe(&self) -> String {
        let row = |r: &Option<Row>, default: &str| match r {
            None => default.to_string(),
            Some(Row::Number(n)) => n.to_string(),
            Some(Row::Label(l)) => l.to_ascii_lowercase(),
        };
        format!("{} {}, phenotype {}", row(&self.race, "human"), row(&self.gender, "male"), self.phenotype)
    }

    /// Its appearance.2da row: [`Character::appearance`], else the race's.
    fn appearance_row(&self, game: &GameData) -> Result<u16> {
        if let Some(a) = self.appearance {
            return Ok(a);
        }
        let races = game.table("racialtypes")?;
        let row = self.race_row(game)?;
        let a = races.get_int(row as usize, "Appearance").with_context(|| format!("racialtypes.2da row {row} has no Appearance"))?;
        u16::try_from(a).with_context(|| format!("racialtypes.2da row {row}: Appearance {a}"))
    }

    /// Its racialtypes.2da row.
    fn race_row(&self, game: &GameData) -> Result<u32> {
        let races = game.table("racialtypes")?;
        match &self.race {
            None => Ok(6),
            Some(Row::Number(n)) => Ok(*n),
            Some(Row::Label(l)) => {
                let want = plain(l);
                (0..races.len())
                    .find(|&r| races.get(r, "Label").is_some_and(|v| plain(v) == want))
                    .map(|r| r as u32)
                    .with_context(|| format!("race {l:?}: no racialtypes.2da row has that label"))
            }
        }
    }

    /// The creature fields [`mg_preview::creature`] reads, its armour and cloak in its `Equip_ItemList` (so no item is looked up).
    pub fn to_utc(&self, game: &GameData) -> Result<Struct> {
        self.check()?;
        let appearance = self.appearance_row(game)?;
        let gender = match &self.gender {
            None => 0,
            Some(Row::Number(n)) => u8::try_from(*n).context("gender: a gender.2da row")?,
            Some(Row::Label(g)) => u8::from(plain(g).starts_with('f')),
        };
        let mut look = mg_preview::CreatureLook::new(appearance);
        look.gender = gender;
        look.phenotype = self.phenotype;
        look.wings = self.wings.unwrap_or(0);
        look.tail = self.tail.unwrap_or(0);
        let mut utc = look.to_utc();
        utc.set("Race", Value::Byte(u8::try_from(self.race_row(game)?).unwrap_or(u8::MAX)));
        set_number(&mut utc, "Appearance_Head", self.head);
        for (name, n) in &self.body {
            let (_, field, _) = BODY_PARTS[part(name).expect("checked")];
            set_number(&mut utc, field, *n);
        }
        let colour = |name: &str| self.colours.iter().find(|(k, _)| plain(k) == name).map(|(_, v)| *v);
        for (name, field) in BODY_COLOURS {
            if let Some(c) = colour(name) {
                utc.set(field, Value::Byte(c));
            }
        }
        let item = |slot: u32, base: i32| {
            let mut s = Struct::new(slot);
            s.set("BaseItem", Value::Int(base));
            for (name, field) in ITEM_COLOURS {
                s.set(field, Value::Byte(colour(name).unwrap_or(0)));
            }
            s
        };
        let mut worn = Vec::new();
        let robe = self.robe.or_else(|| self.armour.iter().find(|(k, _)| plain(k) == "robe").map(|(_, v)| *v));
        let coloured = ITEM_COLOURS.iter().any(|(n, _)| colour(n).is_some());
        if !self.armour.is_empty() || robe.is_some() || coloured {
            let mut armour = item(CHEST, BASE_ARMOUR);
            for (_, _, field) in BODY_PARTS {
                armour.set(field, Value::Byte(0));
            }
            for (name, n) in &self.armour {
                if let Some(i) = part(name) {
                    set_number(&mut armour, BODY_PARTS[i].2, *n);
                }
            }
            set_number(&mut armour, "ArmorPart_Robe", robe.unwrap_or(0));
            // (The game takes off an armour its wearer has no proficiency for: give the character what this one needs.)
            let feats = game.required_feats(&armour);
            if !feats.is_empty() {
                let list = feats
                    .into_iter()
                    .map(|f| {
                        let mut s = Struct::new(1);
                        s.set("Feat", Value::Word(f));
                        s
                    })
                    .collect();
                utc.set("FeatList", Value::List(list));
            }
            worn.push(armour);
        }
        if let Some(c) = self.cloak {
            let mut cloak = item(CLOAK, BASE_CLOAK);
            set_number(&mut cloak, "ModelPart1", c);
            worn.push(cloak);
        }
        if !worn.is_empty() {
            utc.set("Equip_ItemList", Value::List(worn));
        }
        Ok(utc)
    }
}

/// The part names [`part`] takes, for messages.
fn part_names() -> String {
    BODY_PARTS.iter().filter_map(|(_, _, f)| f.strip_prefix("ArmorPart_")).map(str::to_ascii_lowercase).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn character(json: &str) -> Character {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn parts_are_named_as_the_models_or_the_fields_name_them() {
        assert_eq!(part("chest"), part("Torso"));
        assert_eq!(part("shinl"), part("LShin"));
        assert_eq!(part("l_shin"), part("lshin"));
        assert!(part("tail").is_none());
    }

    #[test]
    fn a_character_is_checked_without_the_game() {
        assert!(character(r#"{"race": "elf", "gender": "female", "phenotype": 3, "cloak": 1, "tail": 16}"#).check().is_ok());
        assert!(character(r#"{"armour": {"robe": 4, "torso": 2}, "colours": {"cloth1": 12}}"#).check().is_ok());
        for bad in [r#"{"gender": "other"}"#, r#"{"body": {"tail": 2}}"#, r#"{"colours": {"cloth3": 1}}"#, r#"{"race": "  "}"#] {
            assert!(character(bad).check().is_err(), "{bad} passed");
        }
        assert!(serde_json::from_str::<Character>(r#"{"horse": 16}"#).is_err(), "an unknown field is an error");
    }

    #[test]
    fn a_character_says_what_it_is() {
        assert_eq!(character(r#"{"race": "Elf", "gender": "female", "phenotype": 3}"#).describe(), "elf female, phenotype 3");
        assert_eq!(character("{}").describe(), "human male, phenotype 0");
    }
}
