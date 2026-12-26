// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! A placeable's picture with a texture given as bytes (`nwn_bake::creature::Supplied`): an emblem not in any hak yet, as a DDS
//! (DXT1, rows bottom first) and a one-line `.mtr` naming it, swapped on as the game swaps it. On the fixture with a hak of two
//! flags made here: one whose bitmap has a material of its own name (as stock `plc_flag01`), one whose bitmap has none.

#![cfg(feature = "creature")]

#[path = "support/fixture.rs"]
mod fixture;

use mg_core::ResType;
use nwn_bake::creature::Supplied;
use nwn_bake::game::{self, Game, GameOptions, Haks, Tlk};

/// The test picture's quarters as it is seen, top left, top right, bottom left, bottom right.
const QUARTERS: [[u8; 3]; 4] = [[255, 0, 0], [255, 255, 0], [0, 0, 255], [0, 255, 0]];

/// An 8 by 8 DDS (DXT1, one level), each 4 by 4 block one of [`QUARTERS`], rows stored bottom first as the game wants them.
fn quarters_dds() -> Vec<u8> {
    let rgb565 = |c: [u8; 3]| (u16::from(c[0] >> 3) << 11) | (u16::from(c[1] >> 2) << 5) | u16::from(c[2] >> 3);
    let mut out = b"DDS ".to_vec();
    let dword = |out: &mut Vec<u8>, v: u32| out.extend_from_slice(&v.to_le_bytes());
    // (Caps, height, width, pixel format, linear size; the size of the top level; one level.)
    for v in [124, 0x1 | 0x2 | 0x4 | 0x1000 | 0x80000, 8, 8, 32, 0, 1] {
        dword(&mut out, v);
    }
    out.extend_from_slice(&[0; 44]);
    for v in [32, 0x4] {
        dword(&mut out, v);
    }
    out.extend_from_slice(b"DXT1");
    out.extend_from_slice(&[0; 20]);
    dword(&mut out, 0x1000);
    out.extend_from_slice(&[0; 16]);
    assert_eq!(out.len(), 128);
    // The bottom row of blocks first.
    for q in [2, 3, 0, 1] {
        // Colour 0 the quarter's, colour 1 black (lower, so four-colour blocks), every texel colour 0.
        out.extend_from_slice(&rgb565(QUARTERS[q]).to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    }
    out
}

/// A two-sided upright 2 by 2 m flag at 1 to 3 m, in the XZ plane, its texture's bottom left at its west end's foot.
fn flag_model(name: &str, bitmap: &str) -> Vec<u8> {
    let mesh = format!(
        "node trimesh {name}_m\n  parent {name}\n  bitmap {bitmap}\n  verts 4\n    -1 0 1\n    1 0 1\n    1 0 3\n    -1 0 3\n  tverts 4\n    0 0 0\n    1 0 0\n    1 1 0\n    0 1 0\n  faces 4\n    0 1 2 1 0 1 2 1\n    0 2 3 1 0 2 3 1\n    0 2 1 1 0 2 1 1\n    0 3 2 1 0 3 2 1\nendnode\n"
    );
    fixture::model(name, "CHARACTER", &[mesh])
}

/// The fixture with `fx_flags.hak` over it: placeables.2da rows 2 (`fx_flagm`, bitmap `fx_cloth` with `fx_cloth.mtr`) and 3
/// (`fx_flagp`, bitmap `fx_plain`, no material), both grey.
fn game(tag: &str) -> (fixture::Fixture, Game) {
    let f = fixture::write(&fixture::dir(tag));
    let file = |n: &str, t: ResType, d: Vec<u8>| (n.to_string(), t, d);
    fixture::write_hak(&f.user.join("hak/fx_flags.hak"), &[
        file(
            "placeables",
            ResType::TWODA,
            b"2DA V2.0\n\n   Label ModelName StrRef\n0  Box fx_box ****\n1  Marker fx_marker ****\n2  FlagM fx_flagm ****\n3  FlagP fx_flagp ****\n"
                .to_vec(),
        ),
        file("fx_flagm", ResType::MDL, flag_model("fx_flagm", "fx_cloth")),
        file("fx_flagp", ResType::MDL, flag_model("fx_flagp", "fx_plain")),
        file("fx_cloth", ResType::TGA, fixture::plain([128, 128, 128])),
        file("fx_cloth", ResType::MTR, b"texture0 fx_cloth\n".to_vec()),
        file("fx_plain", ResType::TGA, fixture::plain([128, 128, 128])),
    ]);
    let game = game::open(&GameOptions {
        root: Some(f.root.clone()),
        user: Some(f.user.clone()),
        haks: Haks::List(vec!["fx_flags".into(), "fx_tiles".into()]),
        tlk: Tlk::None,
    })
    .unwrap();
    (f, game)
}

fn emblem() -> Supplied {
    Supplied::new([("EM_Test.dds".to_string(), quarters_dds()), ("em_testm.mtr".to_string(), b"texture0 em_test\n".to_vec())]).unwrap()
}

/// Which of [`QUARTERS`] a lit pixel is nearest in hue, or None for grey.
fn quarter(p: &[u8]) -> Option<usize> {
    let (r, g, b) = (i32::from(p[0]), i32::from(p[1]), i32::from(p[2]));
    let max = r.max(g).max(b);
    if max - r.min(g).min(b) < max / 3 {
        return None;
    }
    let on = |c: i32| c * 2 > max;
    match (on(r), on(g), on(b)) {
        (true, false, false) => Some(0),
        (true, true, false) => Some(1),
        (false, false, true) => Some(2),
        (false, true, false) => Some(3),
        _ => None,
    }
}

/// The quarter seen at the middle of each quarter of what is drawn (the flag fills the picture's drawn box), top left first.
fn seen(png: &std::path::Path) -> [Option<usize>; 4] {
    let d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(png).unwrap()));
    let mut r = d.read_info().unwrap();
    let mut buf = vec![0; r.output_buffer_size()];
    let info = r.next_frame(&mut buf).unwrap();
    let (w, h) = (info.width as usize, info.height as usize);
    let bg = &buf[..4].to_vec();
    let drawn = |x: usize, y: usize| buf[(y * w + x) * 4..][..3] != bg[..3];
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if drawn(x, y) {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    assert!(x1 > x0 && y1 > y0, "{} shows nothing", png.display());
    let at = |fx: f32, fy: f32| {
        let (x, y) = (x0 + ((x1 - x0) as f32 * fx) as usize, y0 + ((y1 - y0) as f32 * fy) as usize);
        quarter(&buf[(y * w + x) * 4..][..4])
    };
    [at(0.25, 0.25), at(0.75, 0.25), at(0.25, 0.75), at(0.75, 0.75)]
}

#[test]
fn an_emblem_given_as_bytes_is_drawn_upright_as_the_game_swaps_it() {
    // (Drawn on the GPU, or Mesa lavapipe with NWN_BAKE_SOFTWARE=1; without either, there is nothing to draw with.)
    let Some(gpu) = nwn_bake::creature::gpu() else {
        eprintln!("no GPU and no software adapter: the emblem is not drawn");
        return;
    };
    let (f, mut game) = game("emblem");
    let draw = |game: &mut Game, row: u32, swap: &[(&str, &str)], name: &str| {
        let out = f.base.join(format!("{name}.png"));
        let swaps: Vec<(String, String)> = swap.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
        emblem()
            .over(&mut game.data, |g| {
                nwn_bake::creature::placeable_thumbnail(g, &gpu, row, &swaps, &out, 96, 96, -90.0, Default::default())
            })
            .unwrap();
        seen(&out)
    };
    let upright = [Some(0), Some(1), Some(2), Some(3)];
    let grey = [None; 4];
    // The flag whose bitmap has no material takes a material and a plain texture alike.
    assert_eq!(draw(&mut game, 3, &[("fx_plain", "em_testm")], "plain-to-material"), upright);
    assert_eq!(draw(&mut game, 3, &[("fx_plain", "em_test")], "plain-to-texture"), upright);
    // The one whose bitmap has a material of its name takes only a material; a plain texture changes nothing.
    assert_eq!(draw(&mut game, 2, &[("fx_cloth", "em_testm")], "material-to-material"), upright);
    assert_eq!(draw(&mut game, 2, &[("fx_cloth", "em_test")], "material-to-texture"), grey);
    assert_eq!(draw(&mut game, 2, &[], "no-swap"), grey);
    // The files were the request's only.
    let key = |n: &str, t: ResType| mg_resman::ResKey::new(mg_core::ResRef::from_str(n).unwrap(), t);
    assert!(!game.data.resman.contains(&key("em_test", ResType::DDS)) && !game.data.resman.contains(&key("em_testm", ResType::MTR)));
}

#[test]
fn a_light_from_the_cameras_side_lights_a_face_the_daylight_leaves_in_shade() {
    let Some(gpu) = nwn_bake::creature::gpu() else {
        eprintln!("no GPU and no software adapter: the flag is not drawn");
        return;
    };
    let (f, game) = game("thumb-light");
    let middle = |light: Option<serde_json::Value>, name: &str| {
        let out = f.base.join(format!("{name}.png"));
        let light = nwn_bake::scene::light(light.as_ref()).unwrap();
        nwn_bake::creature::placeable_thumbnail(&game.data, &gpu, 3, &[], &out, 96, 96, -90.0, light).unwrap();
        let mut r = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&out).unwrap())).read_info().unwrap();
        let mut buf = vec![0; r.output_buffer_size()];
        r.next_frame(&mut buf).unwrap();
        buf[(48 * 96 + 48) * 4]
    };
    let (day, lit) = (middle(None, "day"), middle(Some(serde_json::json!({"toward": [0, -1, 1]})), "lit"));
    assert!(u32::from(lit) * 2 > u32::from(day) * 3, "in shade {day}, lit {lit}");
}

#[test]
fn files_given_are_textures_or_materials_by_resource_name() {
    let e = |name: &str| Supplied::new([(name.to_string(), Vec::new())]).unwrap_err().to_string();
    assert!(e("em_test.png").contains("one of"), "{}", e("em_test.png"));
    assert!(e("em_seventeen_long.dds").contains("not a resource name"), "{}", e("em_seventeen_long.dds"));
    assert!(e("noextension").contains("one of"));
    assert!(Supplied::new([("a.TGA".to_string(), Vec::new()), ("a.txi".to_string(), Vec::new())]).is_ok());
}
