// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// A depth picture (docs/area-iso.md, `views[].depth`): a 16-bit grey PNG, 0 where nothing is drawn, else the game height z =
// depth_range[0] + v / 65535 * (depth_range[1] - depth_range[0]). A canvas would round it to 8 bits, so it is decoded here:
// the PNG's IDAT chunks inflated with DecompressionStream, then unfiltered.

/** The depth picture `bytes` as { width, height, values } (Uint16Array, row by row from the top). */
export async function decode(bytes) {
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const sig = [137, 80, 78, 71, 13, 10, 26, 10];
    if (!sig.every((b, i) => bytes[i] === b)) throw new Error('not a PNG');
    let at = 8;
    let width = 0;
    let height = 0;
    const idat = [];
    while (at < bytes.length) {
        const len = view.getUint32(at);
        const type = String.fromCharCode(...bytes.subarray(at + 4, at + 8));
        const body = bytes.subarray(at + 8, at + 8 + len);
        if (type === 'IHDR') {
            width = view.getUint32(at + 8);
            height = view.getUint32(at + 12);
            const depth = body[8];
            const colour = body[9];
            const interlace = body[12];
            if (depth !== 16 || colour !== 0 || interlace !== 0) throw new Error('not a 16-bit grey PNG without interlacing');
        } else if (type === 'IDAT') idat.push(body);
        else if (type === 'IEND') break;
        at += 12 + len;
    }
    const raw = new Uint8Array(await new Response(new Blob(idat).stream().pipeThrough(new DecompressionStream('deflate'))).arrayBuffer());
    return { width, height, values: unfilter(raw, width, height) };
}

/** The scanlines of a 16-bit grey PNG (2 bytes a pixel), each after its filter byte, unfiltered into big-endian values. */
export function unfilter(raw, width, height) {
    const bpp = 2;
    const stride = width * bpp;
    const out = new Uint8Array(stride * height);
    for (let y = 0; y < height; y++) {
        const filter = raw[y * (stride + 1)];
        const src = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
        const row = out.subarray(y * stride, (y + 1) * stride);
        const up = y > 0 ? out.subarray((y - 1) * stride, y * stride) : null;
        for (let i = 0; i < stride; i++) {
            const a = i >= bpp ? row[i - bpp] : 0;
            const b = up ? up[i] : 0;
            const c = up && i >= bpp ? up[i - bpp] : 0;
            let v = src[i];
            if (filter === 1) v += a;
            else if (filter === 2) v += b;
            else if (filter === 3) v += (a + b) >> 1;
            else if (filter === 4) {
                const p = a + b - c;
                const pa = Math.abs(p - a);
                const pb = Math.abs(p - b);
                const pc = Math.abs(p - c);
                v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
            }
            row[i] = v & 255;
        }
    }
    const values = new Uint16Array(width * height);
    for (let i = 0; i < values.length; i++) values[i] = (out[2 * i] << 8) | out[2 * i + 1];
    return values;
}

/** The game height at pixel (x, y) of `depth`, with the manifest's `range`; null where nothing is drawn. */
export function heightAt(depth, range, x, y) {
    const i = Math.floor(y) * depth.width + Math.floor(x);
    if (x < 0 || y < 0 || x >= depth.width || y >= depth.height) return null;
    const v = depth.values[i];
    if (!v) return null;
    return range[0] + (v / 65535) * (range[1] - range[0]);
}
