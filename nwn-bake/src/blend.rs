// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! Ground the Landscaper's shaders draw: up to eight textures repeating in metres over the area, blended by score maps
//! (`ls_bl_fs`, `ls_bl8_fs` and their edge scenery kin), or one texture (`ls_tp_fs`). The material's `texture0` alone is only the
//! texture most of the tile shows, so drawn by it each tile is one flat square. The numbers here are the shaders' own.

use std::sync::Arc;

use mg_image::mtr::Mtr;

use crate::texture::Mipped;

/// The material slot of each blended texture, and of the two score maps (four textures each, in RGBA).
const PAINT_SLOTS: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 10];
const MAP_SLOTS: [usize; 2] = [8, 9];
/// A tile's side, metres.
const TILE: f32 = 10.0;
/// A score this far under the best one is not drawn.
const REACH: f32 = 0.6;
/// The brightness difference at which light and dark move an edge fully.
const CONTRAST: f32 = 0.25;

/// Whether a material is a Landscaper mist sheet: a nearly clear layer over the ground, which drawn solid hides what is under it.
pub fn is_mist(m: &Mtr) -> bool {
    m.shader_fs.as_deref().is_some_and(|s| s.starts_with("ls_mist"))
}

/// Whether [`crate::area::scene()`] treats `m` in a way of its own: blended ground or mist.
pub fn is_landscaper(m: &Mtr) -> bool {
    is_mist(m) || images(m).is_some()
}

/// The images `m` blends (names, in the order [`Blend::new`] takes them); None when it is no such
/// ground.
pub fn images(m: &Mtr) -> Option<Vec<String>> {
    let slots = slots(m)?;
    slots.iter().map(|&s| m.textures[s].clone()).collect()
}

/// The slots `m` draws from, `texture0` first, then the paints and the score maps.
fn slots(m: &Mtr) -> Option<Vec<usize>> {
    match m.shader_fs.as_deref()? {
        "ls_tp_fs" => Some(vec![0]),
        "ls_bl_fs" | "ls_bl8_fs" | "ls_blf_fs" | "ls_blf8_fs" => {
            let n = float(m, "lsCount", 0.0) as usize;
            (1..=8).contains(&n).then(|| PAINT_SLOTS[..n].iter().chain(&MAP_SLOTS[..n.div_ceil(4)]).copied().collect())
        }
        _ => None,
    }
}

fn float(m: &Mtr, name: &str, default: f32) -> f32 {
    m.float(name).and_then(|v| v.first().copied()).unwrap_or(default)
}

#[derive(Clone, Debug)]
struct Paint {
    image: Arc<Mipped>,
    /// Metres one repeat covers.
    metres: f32,
    /// Hex cells a repeat, each shifted its own way so the repeat does not show (0: a plain repeat).
    vary: f32,
    /// Its mean brightness.
    mean: f32,
}

/// One material's blended ground, ready to sample.
#[derive(Clone, Debug)]
pub struct Blend {
    paints: Vec<Paint>,
    maps: Vec<Arc<Mipped>>,
    /// The tile's south-west corner, metres.
    tile: [f32; 2],
    /// Texels along a score map's side.
    map_n: f32,
    soft: bool,
    tau: f32,
    lum: f32,
}

impl Blend {
    /// `images`: what [`images`] named, decoded, in its order.
    pub fn new(m: &Mtr, images: Vec<Arc<Mipped>>) -> Option<Blend> {
        if m.shader_fs.as_deref() == Some("ls_tp_fs") {
            let paint = Paint {
                image: images.into_iter().next()?,
                metres: float(m, "lsMetres", 4.0).max(0.01),
                vary: float(m, "lsVary", 0.0),
                mean: 0.0,
            };
            return Some(Blend { paints: vec![paint], maps: Vec::new(), tile: [0.0; 2], map_n: 1.0, soft: false, tau: 1.0, lum: 0.0 });
        }
        let n = float(m, "lsCount", 0.0) as usize;
        if n == 0 || images.len() != n + n.div_ceil(4) {
            return None;
        }
        let mut images = images.into_iter();
        let paints = images
            .by_ref()
            .take(n)
            .enumerate()
            .map(|(k, image)| Paint {
                image,
                metres: float(m, &format!("lsM{k}"), 4.0).max(0.01),
                vary: float(m, &format!("lsV{k}"), 0.0),
                mean: float(m, &format!("lsL{k}"), 0.0),
            })
            .collect();
        Some(Blend {
            paints,
            maps: images.collect(),
            tile: [float(m, "lsTileX", 0.0), float(m, "lsTileY", 0.0)],
            map_n: float(m, "lsMapN", 64.0).max(1.0),
            soft: float(m, "lsSoft", 0.0) > 0.5,
            tau: float(m, "lsTau", 0.04).max(1e-3),
            lum: float(m, "lsLum", 0.0),
        })
    }

    /// Whether it blends several textures, not one alone.
    pub fn mixes(&self) -> bool {
        !self.maps.is_empty()
    }

    /// The images it draws from: the paints', then the score maps.
    pub fn images(&self) -> impl Iterator<Item = &Arc<Mipped>> {
        self.paints.iter().map(|p| &p.image).chain(&self.maps)
    }

    /// The numbers it draws by, for a digest.
    pub fn numbers(&self) -> Vec<f32> {
        let mut v = vec![self.tile[0], self.tile[1], self.map_n, f32::from(u8::from(self.soft)), self.tau, self.lum];
        v.extend(self.paints.iter().flat_map(|p| [p.metres, p.vary, p.mean]));
        v
    }

    /// The ground's colour (0..255 a channel) at area point `p` on a face with unit normal `n`, where a pixel is `pixel` metres.
    pub fn colour(&self, p: [f32; 3], n: [f32; 3], pixel: f32) -> [f32; 3] {
        let sides = sides(n);
        if self.maps.is_empty() {
            return self.paints[0].colour(p, sides, pixel, false).0;
        }
        let uv = [0, 1].map(|k| (p[k] - self.tile[k]) / TILE * ((self.map_n - 1.0) / self.map_n) + 0.5 / self.map_n);
        let mut score = [-10.0f32; 8];
        for (m, map) in self.maps.iter().enumerate() {
            // (A decoded map's first row is its south edge.)
            let s = map.sample(uv[0], uv[1], 0.0, true);
            for (k, v) in s.iter().enumerate().filter(|(k, _)| m * 4 + k < self.paints.len()) {
                score[m * 4 + k] = v / 255.0 * 1.5 - 0.25;
            }
        }
        // The heaviest texture and the runner-up: each edge is between a texture and the heaviest (the heaviest's, the runner-up).
        let (mut first, mut second) = (0, None);
        for k in 1..self.paints.len() {
            if score[k] > score[first] {
                (first, second) = (k, Some(first));
            } else if second.is_none_or(|s: usize| score[k] > score[s]) {
                second = Some(k);
            }
        }
        let drawn = |k: usize| if self.soft { score[k] > 0.0 } else { score[k] > score[first] - REACH };
        let near = (0..self.paints.len()).filter(|&k| drawn(k)).count();
        let mut parts: Vec<([f32; 3], f32)> = Vec::with_capacity(near);
        for (k, paint) in self.paints.iter().enumerate().filter(|&(k, _)| drawn(k)) {
            let (c, y) = paint.colour(p, sides, pixel, near > 1);
            let mut t = score[k];
            if !self.soft && self.lum > 0.0 && near > 1 {
                let other = if k == first { second.map_or(0.0, |s| self.paints[s].mean) } else { self.paints[first].mean };
                t += self.lum * (y - paint.mean) * ((other - paint.mean) / CONTRAST).clamp(-1.0, 1.0);
            }
            parts.push((c, t));
        }
        let top = parts.iter().map(|&(_, t)| t).fold(f32::MIN, f32::max);
        let (mut sum, mut total) = ([0.0; 3], 0.0);
        for (c, t) in parts {
            let w = if self.soft { t } else { ((t - top) / self.tau).exp() };
            total += w;
            for i in 0..3 {
                sum[i] += c[i] * w;
            }
        }
        // (Soft scores all under 0: the heaviest texture.)
        if total > 0.0 { sum.map(|c| c / total) } else { self.paints[first].colour(p, sides, pixel, false).0 }
    }
}

/// How much each side (seen along x, y and z) draws of a face with unit normal `n`.
fn sides(n: [f32; 3]) -> [f32; 3] {
    let unit = |w: [f32; 3]| {
        let s = (w[0] + w[1] + w[2]).max(1e-6);
        w.map(|c| c / s)
    };
    unit(unit(n.map(|c| c.abs().powi(4))).map(|c| (c - 0.02).max(0.0)))
}

fn brightness(c: [f32; 3]) -> f32 {
    (c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11) / 255.0
}

impl Paint {
    /// Its colour at `p`, and its brightness there two mip levels blurrier (0 unless `bright`).
    fn colour(&self, p: [f32; 3], sides: [f32; 3], pixel: f32, bright: bool) -> ([f32; 3], f32) {
        let base = &self.image.levels[0];
        let lod = (base.width.max(base.height) as f32 * pixel / self.metres).max(1e-6).log2().max(0.0);
        let q = p.map(|c| c / self.metres);
        let main = if sides[2] >= sides[0].max(sides[1]) { 2 } else { usize::from(sides[0] < sides[1]) };
        let (mut out, mut y) = ([0.0; 3], 0.0);
        for (k, uv) in [[q[1], q[2]], [q[0], q[2]], [q[0], q[1]]].into_iter().enumerate().filter(|&(k, _)| sides[k] > 0.0) {
            let c = self.varied(uv, lod);
            for i in 0..3 {
                out[i] += c[i] * sides[k];
            }
            if bright && k == main {
                y = brightness(self.varied(uv, lod + 2.0));
            }
        }
        if self.vary > 0.0 {
            let wave = 0.5 * (p[0] * 0.13 + p[1] * 0.07 + p[2] * 0.05).sin() + 0.5 * (p[0] * -0.06 + p[1] * 0.11 + p[2] * 0.09 + 2.1).sin();
            let shade = 1.0 + 0.07 * wave;
            return (out.map(|c| c * shade), y * shade);
        }
        (out, y)
    }

    /// The texture at `uv` with its repeat broken up: three hex cells round the point, each shifted its own way.
    fn varied(&self, uv: [f32; 2], lod: f32) -> [f32; 3] {
        let tap = |u: f32, v: f32| {
            let c = self.image.sample(u, v, lod, false);
            [c[0], c[1], c[2]]
        };
        if self.vary <= 0.0 {
            return tap(uv[0], uv[1]);
        }
        let s = uv.map(|c| c * self.vary);
        let k = [s[0] - 0.577_350_26 * s[1], 1.154_700_5 * s[1]];
        let b = k.map(f32::floor);
        let f = [k[0] - b[0], k[1] - b[1]];
        let z = 1.0 - f[0] - f[1];
        let (up, sign) = if z < 0.0 { (1.0, 1.0) } else { (0.0, -1.0) };
        let w = [-z * sign, up - f[1] * sign, up - f[0] * sign];
        let most = w[0].max(w[1]).max(w[2]).max(1e-6);
        let cells = [[b[0] + up, b[1] + up], [b[0] + up, b[1] + 1.0 - up], [b[0] + 1.0 - up, b[1] + up]];
        let (mut sum, mut total) = ([0.0; 3], 0.0);
        for (w, v) in w.into_iter().zip(cells) {
            let share = (w / most).max(0.0).powi(14);
            if share <= 0.002 {
                continue;
            }
            let c = tap(uv[0] + (v[0] * 1.7 + v[1] * 3.1).sin(), uv[1] + (v[0] * 2.3 - v[1] * 1.3 + 0.7).sin());
            let g = share * (0.25 + brightness(c));
            total += g;
            for i in 0..3 {
                sum[i] += c[i] * g;
            }
        }
        sum.map(|c| c / total.max(1e-6))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(name: &str, texels: &[[u8; 4]], width: u32) -> Arc<Mipped> {
        let image = mg_image::Rgba { width, height: texels.len() as u32 / width, data: texels.as_flattened().to_vec() };
        Arc::new(Mipped::new(name.into(), &image))
    }

    fn material(count: usize) -> Mtr {
        let mut s = format!(
            "customshaderfs ls_bl_fs\ntexture0 grass\ntexture1 dirt\ntexture7 shade\ntexture8 map\nparameter float lsTileX 20.0\n\
             parameter float lsTileY 30.0\nparameter float lsMapN 2.0\nparameter float lsCount {count}.0\nparameter float lsTau 0.04\n"
        );
        for k in 0..count {
            s += &format!("parameter float lsM{k} 4.0\nparameter float lsV{k} 1.5\n");
        }
        Mtr::parse(s.as_bytes())
    }

    const UP: [f32; 3] = [0.0, 0.0, 1.0];

    #[test]
    fn a_tile_shows_each_of_its_textures_where_its_map_puts_it() {
        let m = material(2);
        assert_eq!(images(&m).unwrap(), ["grass", "dirt", "map"], "not the baked shadows");
        // Dirt in the south-east quarter only: a decoded map's first row is south.
        let map = [[255, 0, 0, 0], [0, 255, 0, 0], [255, 0, 0, 0], [255, 0, 0, 0]];
        let b = Blend::new(&m, vec![flat("grass", &[[0, 200, 0, 255]], 1), flat("dirt", &[[200, 0, 0, 255]], 1), flat("map", &map, 2)])
            .unwrap();
        for (at, dirt) in [([20.5, 39.5], false), ([29.5, 39.5], false), ([20.5, 30.5], false), ([29.5, 30.5], true)] {
            let c = b.colour([at[0], at[1], 0.0], UP, 0.1);
            assert_eq!((c[0] > 180.0, c[1] > 180.0), (dirt, !dirt), "{at:?}: {c:?}");
        }
    }

    #[test]
    fn only_landscaper_ground_and_mist_are_special() {
        assert!(images(&Mtr::parse(b"texture0 a\ntexture1 b\n")).is_none());
        assert!(images(&Mtr::parse(b"customshaderfs ls_bl_fs\ntexture0 a\nparameter float lsCount 9\n")).is_none());
        assert!(images(&Mtr::parse(b"customshaderfs ls_bl_fs\ntexture0 a\nparameter float lsCount 1\n")).is_none(), "no map");
        assert_eq!(images(&Mtr::parse(b"customshaderfs ls_tp_fs\ntexture0 rock\n")).unwrap(), ["rock"]);
        assert!(is_mist(&Mtr::parse(b"customshaderfs ls_mistgate_fs\n")) && !is_mist(&Mtr::parse(b"customshaderfs ls_tp_fs\n")));
    }
}
