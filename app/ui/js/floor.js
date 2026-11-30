// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// An area's `.floor` file (docs/area-3d.md, "The floor file"): where its floor can be walked and how high it is, every 0.625 m.
// The 3D screen's walk keeps the camera on it.

const MAGIC = 'NBFL';

/** The floor file `bytes` (a Uint8Array) read: its grid, heights in metres and flags. Throws on a file that isn't one. */
export function readFloor(bytes) {
    const v = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    if (bytes.byteLength < 16 || String.fromCharCode(...bytes.subarray(0, 4)) !== MAGIC) throw new Error('not a floor file');
    const version = v.getUint16(4, true);
    if (version !== 1) throw new Error(`floor file version ${version}: this page reads version 1`);
    const per = v.getUint16(6, true);
    const nx = v.getUint16(8, true);
    const ny = v.getUint16(10, true);
    const n = nx * ny;
    if (bytes.byteLength !== 16 + 3 * n) throw new Error(`floor file of ${bytes.byteLength} bytes for ${nx} by ${ny} samples`);
    const heights = new Float32Array(n);
    for (let k = 0; k < n; k++) heights[k] = v.getInt16(16 + 2 * k, true) / 100;
    const flags = bytes.slice(16 + 2 * n, 16 + 3 * n);
    return { nx, ny, spacing: 10 / per, heights, flags };
}

/** The sample nearest game point (x, y) in metres: its grid place, whether it is walkable and blocked, and its height. */
export function sampleAt(f, x, y) {
    const i = Math.min(f.nx - 1, Math.max(0, Math.round(x / f.spacing)));
    const j = Math.min(f.ny - 1, Math.max(0, Math.round(y / f.spacing)));
    const k = j * f.nx + i;
    return { i, j, walkable: (f.flags[k] & 1) !== 0, blocked: (f.flags[k] & 2) !== 0, z: f.heights[k] };
}

/** Whether a person can stand at (x, y): walkable floor that no placeable blocks. */
export function standable(f, x, y) {
    const s = sampleAt(f, x, y);
    return s.walkable && !s.blocked;
}

/** The standable sample nearest (x, y), as a game point [x, y, z]; null when the area has none. */
export function nearestStandable(f, x, y) {
    const c = sampleAt(f, x, y);
    const most = Math.max(f.nx, f.ny);
    for (let r = 0; r < most; r++) {
        let best = null;
        for (let j = c.j - r; j <= c.j + r; j++) {
            for (let i = c.i - r; i <= c.i + r; i++) {
                // (Only the ring at distance r: the inside was looked at already.)
                if (Math.max(Math.abs(i - c.i), Math.abs(j - c.j)) !== r || i < 0 || j < 0 || i >= f.nx || j >= f.ny) continue;
                const k = j * f.nx + i;
                if ((f.flags[k] & 3) !== 1) continue;
                const d = (i - c.i) ** 2 + (j - c.j) ** 2;
                if (!best || d < best.d) best = { d, p: [i * f.spacing, j * f.spacing, f.heights[k]] };
            }
        }
        if (best) return best.p;
    }
    return null;
}
