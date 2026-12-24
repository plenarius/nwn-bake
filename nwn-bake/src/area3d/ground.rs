// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! The Landscaper's blended ground as one image a mesh, for viewers without its shaders: the ground is cut into pieces that face
//! one way, each laid flat in the image, and every texel gets the colour [`Blend::colour`] gives the spot it covers.

use std::collections::HashMap;

use super::gltf::Corners;
use crate::blend::Blend;
use crate::texture::Mipped;

/// Metres one texel covers, unless the image would be too large: a 10 m tile is 256 texels.
const TEXEL: f32 = 10.0 / 256.0;
/// Texels painted past a piece's edge, so a smaller mip level doesn't mix in its neighbour.
const PAD: usize = 4;
/// A face this level (its normal's vertical part) is laid out from above.
const LEVEL: f32 = 0.5;

/// Triangles facing one way that share corners: laid out by the two axes across the way they face.
struct Piece {
    faces: Vec<usize>,
    axes: [usize; 2],
    low: [f32; 2],
    size: [f32; 2],
    /// Its corner in the image, texels.
    at: [usize; 2],
}

impl Piece {
    /// Its width or height in the image at `texel` metres a texel.
    fn texels(&self, k: usize, texel: f32) -> usize {
        (self.size[k] / texel).ceil() as usize + 1 + 2 * PAD
    }

    /// Where `p` is in the image, texels.
    fn spot(&self, p: [f32; 3], texel: f32) -> [f32; 2] {
        [0, 1].map(|k| (p[self.axes[k]] - self.low[k]) / texel + (self.at[k] + PAD) as f32 + 0.5)
    }
}

/// The image of the ground `faces` (their corners in the area) and each corner's place in it (v up), at most `max` texels a side.
pub(super) fn paint(blend: &Blend, faces: &[[[f32; 3]; 3]], max: usize) -> (Mipped, Vec<[[f32; 2]; 3]>) {
    let normals: Vec<[f32; 3]> = faces.iter().map(normal).collect();
    let mut pieces = pieces(faces, &normals);
    // The texel grows until the pieces fit (more pieces than have room at any size: a larger image).
    let (mut texel, mut max) = (TEXEL, max.max(2 * PAD + 2));
    let [w, h] = loop {
        match pack(&mut pieces, texel, max) {
            Some(size) => break size,
            None if texel < 1.0 => texel *= 1.2,
            None => max *= 2,
        }
    };

    // The face each texel belongs to: the one it is in, else the nearest within the padding.
    let mut owner: Vec<Option<(usize, usize)>> = vec![None; w * h];
    let mut inside = vec![f32::MIN; w * h];
    let mut uvs = vec![[[0.0; 2]; 3]; faces.len()];
    for (k, piece) in pieces.iter().enumerate() {
        let right = piece.at[0] + piece.texels(0, texel);
        let top = piece.at[1] + piece.texels(1, texel);
        for &f in &piece.faces {
            let q = faces[f].map(|p| piece.spot(p, texel));
            uvs[f] = q.map(|q| [q[0] / w as f32, q[1] / h as f32]);
            let area = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            if area.abs() < 1e-9 {
                continue;
            }
            let span = |c: usize, end: usize| {
                let (lo, hi) = (q[0][c].min(q[1][c]).min(q[2][c]), q[0][c].max(q[1][c]).max(q[2][c]));
                (lo as usize).saturating_sub(PAD).max(piece.at[c])..(hi as usize + PAD + 1).min(end)
            };
            for y in span(1, top) {
                for x in span(0, right) {
                    let at = [x as f32 + 0.5, y as f32 + 0.5];
                    // How far inside its nearest edge the texel is, in texels (negative: outside).
                    let depth = (0..3)
                        .map(|i| {
                            let (a, b) = (q[i], q[(i + 1) % 3]);
                            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                            (dx * (at[1] - a[1]) - dy * (at[0] - a[0])) * area.signum() / (dx * dx + dy * dy).sqrt().max(1e-6)
                        })
                        .fold(f32::MAX, f32::min);
                    let i = y * w + x;
                    if depth > -(PAD as f32) - 1.0 && depth > inside[i] {
                        (inside[i], owner[i]) = (depth, Some((k, f)));
                    }
                }
            }
        }
    }

    let mut data = vec![0u8; w * h * 4];
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for (i, &(k, f)) in owner.iter().enumerate().filter_map(|(i, o)| o.as_ref().map(|o| (i, o))) {
        let (piece, normal) = (&pieces[k], normals[f]);
        let mut p = [0.0; 3];
        for (c, at) in [i % w, i / w].into_iter().enumerate() {
            p[piece.axes[c]] = piece.low[c] + (at as f32 - (piece.at[c] + PAD) as f32) * texel;
        }
        // The third coordinate, on the face's plane.
        let [a, b] = piece.axes;
        let up = 3 - a - b;
        let from = faces[f][0];
        p[up] = from[up] - (normal[a] * (p[a] - from[a]) + normal[b] * (p[b] - from[b])) / normal[up];
        let c = blend.colour(p, normal, texel).map(|c| c.clamp(0.0, 255.0) as u8);
        data[i * 4..i * 4 + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
        for (s, c) in sum.iter_mut().zip(c) {
            *s += u64::from(c);
        }
        n += 1;
    }
    // The rest, never shown, in the mean colour: it is still in the smallest mip levels.
    let mean = sum.map(|s| (s / n.max(1)) as u8);
    for i in (0..w * h).filter(|&i| owner[i].is_none()) {
        data[i * 4..i * 4 + 4].copy_from_slice(&[mean[0], mean[1], mean[2], 255]);
    }
    (Mipped::new(String::new(), &mg_image::Rgba { width: w as u32, height: h as u32, data }), uvs)
}

/// `triangles` with the corners' places `uvs` gives (v up) in glTF's way (v down).
pub(super) fn laid(triangles: &[Corners], uvs: &[[[f32; 2]; 3]]) -> Vec<Corners> {
    triangles.iter().zip(uvs).map(|(t, uv)| (t.0, uv.map(|uv| [uv[0], 1.0 - uv[1]]))).collect()
}

fn normal(p: &[[f32; 3]; 3]) -> [f32; 3] {
    let (u, v) = ([0, 1, 2].map(|c| p[1][c] - p[0][c]), [0, 1, 2].map(|c| p[2][c] - p[0][c]));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len > 1e-12 { n.map(|c| c / len) } else { [0.0, 0.0, 1.0] }
}

/// The faces in pieces: those that share a corner and face the same of the six ways.
fn pieces(faces: &[[[f32; 3]; 3]], normals: &[[f32; 3]]) -> Vec<Piece> {
    fn root(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    let way = |n: [f32; 3]| {
        let axis = if n[2].abs() >= LEVEL { 2 } else { usize::from(n[1].abs() > n[0].abs()) };
        (axis, n[axis] < 0.0)
    };
    let mut of: Vec<usize> = (0..faces.len()).collect();
    let mut first = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        for p in f {
            let other = *first.entry((way(normals[i]), p.map(f32::to_bits))).or_insert(i);
            let (a, b) = (root(&mut of, i), root(&mut of, other));
            // (The lower one leads, so the pieces' order is the faces'.)
            of[a.max(b)] = a.min(b);
        }
    }
    let mut index = HashMap::new();
    let mut out: Vec<Piece> = Vec::new();
    for i in 0..faces.len() {
        let k = *index.entry(root(&mut of, i)).or_insert_with(|| {
            let axes = [[1, 2], [0, 2], [0, 1]][way(normals[i]).0];
            out.push(Piece { faces: Vec::new(), axes, low: [f32::MAX; 2], size: [f32::MIN; 2], at: [0; 2] });
            out.len() - 1
        });
        let piece = &mut out[k];
        piece.faces.push(i);
        for p in &faces[i] {
            for c in 0..2 {
                piece.low[c] = piece.low[c].min(p[piece.axes[c]]);
                // (The highest, until all are in.)
                piece.size[c] = piece.size[c].max(p[piece.axes[c]]);
            }
        }
    }
    for piece in &mut out {
        for c in 0..2 {
            piece.size[c] -= piece.low[c];
        }
    }
    out
}

/// Places the pieces in rows, the tallest first, and gives the image's size; None when it would be over `max` a side.
fn pack(pieces: &mut [Piece], texel: f32, max: usize) -> Option<[usize; 2]> {
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(pieces[i].texels(1, texel)));
    let total: usize = pieces.iter().map(|p| p.texels(0, texel) * p.texels(1, texel)).sum();
    let widest = pieces.iter().map(|p| p.texels(0, texel)).max().unwrap_or(1);
    let wide = widest.max((total as f64 * 1.1).sqrt().ceil() as usize).min(max);
    if widest > max {
        return None;
    }
    let (mut x, mut y, mut row, mut used) = (0, 0, 0, 1);
    for i in order {
        let (w, h) = (pieces[i].texels(0, texel), pieces[i].texels(1, texel));
        if x + w > wide {
            (x, y, row) = (0, y + row, 0);
        }
        pieces[i].at = [x, y];
        (x, row) = (x + w, row.max(h));
        used = used.max(x);
    }
    (y + row <= max).then_some([used, (y + row).max(1)])
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mg_image::mtr::Mtr;

    use super::*;

    fn flat(rgba: &[[u8; 4]], width: u32) -> Arc<Mipped> {
        let image = mg_image::Rgba { width, height: rgba.len() as u32 / width, data: rgba.as_flattened().to_vec() };
        Arc::new(Mipped::new(String::new(), &image))
    }

    /// Green west of x = 25, red east of it, on the tile at (20, 30).
    fn halves() -> Blend {
        let m = Mtr::parse(
            b"customshaderfs ls_bl_fs\ntexture0 a\ntexture1 b\ntexture8 map\nparameter float lsTileX 20.0\n\
              parameter float lsTileY 30.0\nparameter float lsMapN 2.0\nparameter float lsCount 2.0\nparameter float lsTau 0.04\n",
        );
        let map = [[255, 0, 0, 0], [0, 255, 0, 0], [255, 0, 0, 0], [0, 255, 0, 0]];
        Blend::new(&m, vec![flat(&[[0, 200, 0, 255]], 1), flat(&[[200, 0, 0, 255]], 1), flat(&map, 2)]).unwrap()
    }

    fn quad(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]) -> [[[f32; 3]; 3]; 2] {
        [[a, b, c], [a, c, d]]
    }

    /// The image's colour at each face's middle.
    fn middles(image: &Mipped, uvs: &[[[f32; 2]; 3]]) -> Vec<[f32; 4]> {
        uvs.iter()
            .map(|uv| image.sample((uv[0][0] + uv[1][0] + uv[2][0]) / 3.0, (uv[0][1] + uv[1][1] + uv[2][1]) / 3.0, 0.0, true))
            .collect()
    }

    #[test]
    fn each_face_shows_the_ground_it_covers() {
        // Level ground west and east, and a wall going up from the east edge.
        let mut faces = quad([20.0, 30.0, 0.0], [24.0, 30.0, 0.0], [24.0, 40.0, 0.0], [20.0, 40.0, 0.0]).to_vec();
        faces.extend(quad([26.0, 30.0, 0.0], [30.0, 30.0, 0.0], [30.0, 40.0, 0.0], [26.0, 40.0, 0.0]));
        faces.extend(quad([30.0, 30.0, 0.0], [30.0, 30.0, 6.0], [30.0, 40.0, 6.0], [30.0, 40.0, 0.0]));
        let (image, uvs) = paint(&halves(), &faces, 512);
        assert!(!image.cutout && image.levels[0].width <= 512 && image.levels[0].height <= 512);
        let red: Vec<bool> = middles(&image, &uvs).iter().map(|c| c[0] > c[1]).collect();
        assert_eq!(red, [false, false, true, true, true, true]);
    }

    #[test]
    fn a_large_mesh_still_fits_the_largest_image() {
        let faces = quad([0.0, 0.0, 0.0], [90.0, 0.0, 0.0], [90.0, 10.0, 0.0], [0.0, 10.0, 0.0]);
        let (image, uvs) = paint(&halves(), &faces, 128);
        assert!(image.levels[0].width <= 128 && image.levels[0].height <= 128);
        assert!(uvs.iter().flatten().flatten().all(|c| (0.0..=1.0).contains(c)));
    }
}
