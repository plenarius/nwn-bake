// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Game points and pixels through a view's `matrix` (docs/area-iso.md, "Game coordinates and pixels"): 2 by 4, from a game
// point (x, y, z, 1) to a pixel position from the picture's top-left corner.

/** The pixel position of game point `p` ([x, y, z]). */
export function toPixel(m, [x, y, z]) {
    return [m[0][0] * x + m[0][1] * y + m[0][2] * z + m[0][3], m[1][0] * x + m[1][1] * y + m[1][2] * z + m[1][3]];
}

/** The game point at pixel position (px, py) and height `z`: the 2 by 2 system of the matrix's first two columns. Null when
 *  the matrix has no inverse there. */
export function toGame(m, px, py, z) {
    const a = m[0][0];
    const b = m[0][1];
    const c = m[1][0];
    const d = m[1][1];
    const det = a * d - b * c;
    if (Math.abs(det) < 1e-9) return null;
    const u = px - m[0][2] * z - m[0][3];
    const v = py - m[1][2] * z - m[1][3];
    return [(d * u - b * v) / det, (a * v - c * u) / det, z];
}

/** A game point as a script or a waypoint takes it: "X, Y, Z" to two places. */
export function shown([x, y, z]) {
    return `${x.toFixed(2)}, ${y.toFixed(2)}, ${z.toFixed(2)}`;
}
