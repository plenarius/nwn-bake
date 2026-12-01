// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The 3D walk's floor rules (app/ui/js/floor.js). Run: node --test tests/ui
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { move, standable } from '../../app/ui/js/floor.js';

/** A 20 by 20 floor every 0.625 m, all walkable, with the samples `blocked(i, j)` says blocked by a placeable. */
function floor(blocked) {
    const nx = 20;
    const ny = 20;
    const flags = new Uint8Array(nx * ny);
    for (let j = 0; j < ny; j++) for (let i = 0; i < nx; i++) flags[j * nx + i] = 1 | (blocked(i, j) ? 2 : 0);
    return { nx, ny, spacing: 0.625, heights: new Float32Array(nx * ny), flags };
}

test('a long step does not jump a placeable one sample thick', () => {
    // (A fence along row 9, y 5.3125 to 5.9375: one step of 1.6 m north from y 4.5 lands past it, at 6.1.)
    const f = floor((_, j) => j === 9);
    const [, y] = move(f, [6, 4.5], 0, 1.6, 0.4);
    assert.ok(y > 4.7 && y < 5.3125 - 0.4, `stopped at y ${y}: short of the fence, less 0.4 m`);
    assert.ok(standable(f, 6, y));
});

test('a blocked step slides along the wall', () => {
    const f = floor((_, j) => j === 9);
    const [x, y] = move(f, [6, 4.5], 1, 1, 0.4);
    assert.ok(Math.abs(x - 7) < 1e-9, `slid east to x ${x}`);
    assert.ok(y < 5.3125 && standable(f, x, y), `y ${y}`);
});

test('open floor is crossed in full', () => {
    const f = floor(() => false);
    assert.deepEqual(move(f, [3, 3], 1.2, -0.5, 0.4).map(v => Math.round(v * 1e6) / 1e6), [4.2, 2.5]);
});

test('a diagonal step does not slip between two blocked samples meeting at a corner', () => {
    // (A fence at 45 degrees: samples (i, i) blocked. Walking north-east along it from the south-east side must not cross it.)
    const f = floor((i, j) => i === j);
    for (let k = 0; k < 40; k++) {
        const [x, y] = move(f, [5 + k * 0.01, 4.4], -1.2, 1.2, 0);
        assert.ok(Math.round(x / 0.625) > Math.round(y / 0.625), `crossed to (${x}, ${y})`);
    }
});
