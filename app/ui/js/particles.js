// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Live particle emitters for the 3D views: a port of Moonglow's `mg_render::particles` (the toolset's renderer, whose rules were measured
// against the game client), run in the browser. The baker (nwn-bake's `emitters`) hands over each emitter of a model as data: where it is,
// its kind, its texture and its parameters; this simulates the particles and draws them as quads, every frame.
//
// What the game does, as Moonglow found it (its module comment has the details and the measurements):
// - Fountain emitters spawn `birthrate` particles a second (none under 1) from an `xsize` x `ysize` cm rectangle, along the emitter's +Z within
//   a cone of `spread` radians, at `velocity` plus up to `randvel` m/s. Single ones keep one particle. Particles live `lifeexp` seconds, fall
//   with `mass` x 9.8 m/s^2, spin `particlerot` radians a second, and go from the start colour, alpha and size to the end ones (the "mid"
//   values change nothing the client draws). Textures are `xgrid` x `ygrid` flip-books played from `framestart` to `frameend` at `fps`.
// - Point-to-point emitters go to their reference child: along a Bezier curve (`p2p_sel`), or pulled at `grav` with `drag`.
// - Lightning emitters strike a jagged bolt to their reference child every `lightningdelay` seconds.
// - Render modes: camera-facing (Normal), upright turned to the eye (Aligned_to_World_Z), flat (Billboard_to_World_Z), along the emitter's
//   axis (Billboard_to_Local_Z), along the particle's flight (Aligned_to_particle_dir), a streak (Motion_Blur), one ribbon through them (Linked).
// - Blending in gamma space, as the game does: "Lighten" adds colour x alpha, "Normal" blends by alpha, "Punch-Through" cuts out at 0.2.
//
// Not done (yet): soft particles (fading where they meet a surface), chunk emitters (models as particles), Explosion emitters (a frozen pose
// passes no detonate key), trail spawning (an emitter that does not move makes none), tinting by the scene's light, wind.
import * as THREE from 'three';
const MAX_PARTICLES = 2000;
const BOUNCE_KEEP = 0.8;
const BLUR_SECONDS = 0.76;
const TAU = Math.PI * 2;
const F = {
    P2P: 0x1,
    P2P_BEZIER: 0x2,
    TINTED: 0x8,
    BOUNCE: 0x10,
    RANDOM: 0x20,
    INHERIT: 0x40,
    INHERIT_LOCAL: 0x100,
};
const range = (a, b) => a + (b - a) * Math.random();
const clamp = (v, a, b) => Math.min(Math.max(v, a), b);
// The particle shader: the texture times the vertex colour, both as stored (gamma space), written as they are: three.js draws to the canvas in
// gamma space, so blending happens there, as in the game.
const VERTEX = `
attribute vec4 pcolor;
varying vec2 vUv;
varying vec4 vColor;
void main() {
  vUv = uv;
  vColor = pcolor;
  gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
}`;
const FRAGMENT = `
uniform sampler2D map;
uniform int mode;   // 0 alpha blend, 1 lighten (added), 2 punch-through
uniform bool hasMap;
varying vec2 vUv;
varying vec4 vColor;
void main() {
  vec4 t = hasMap ? texture2D(map, vUv) : vec4(1.0);
  vec4 c = t * vColor;
  if (mode == 1) { gl_FragColor = vec4(c.rgb * c.a, c.a); return; }
  if (mode == 2) { if (c.a <= 0.2) discard; gl_FragColor = vec4(c.rgb, 1.0); return; }
  gl_FragColor = c;
}`;
/** A flip-book frame's corners in the texture: the first frame is the picture's top left, along each row and down the rows (v is 0 at the bottom). */
function cell(frame, gx, gy) {
    const fx = frame % gx,
        fy = gy - 1 - (Math.floor(frame / gx) % gy);
    const u0 = fx / gx,
        v0 = fy / gy;
    return [u0, v0, u0 + 1 / gx, v0 + 1 / gy];
}
function bezier(p0, p1, p2, p3, u, out) {
    const v = 1 - u;
    return out
        .set(0, 0, 0)
        .addScaledVector(p0, v * v * v)
        .addScaledVector(p1, 3 * v * v * u)
        .addScaledVector(p2, 3 * v * u * u)
        .addScaledVector(p3, u * u * u);
}
/** How far along its cell a linked particle's piece is at the next particle (Moonglow's `reach`, fitted to the client). */
const reach = (gap, width) => (gap + width / 4 > 0 ? gap / (gap + width / 4) : 1);
class Quads {
    pos = [];
    uv = [];
    col = [];
    vert(p, u, v, c) {
        this.pos.push(p.x, p.y, p.z);
        this.uv.push(u, v);
        this.col.push(c[0], c[1], c[2], c[3]);
    }
    /** Two triangles: bl, br, tr and bl, tr, tl. */
    quad(bl, br, tr, tl, uv, cb, ct = cb) {
        const [u0, v0, u1, v1] = uv;
        this.vert(bl, u0, v0, cb);
        this.vert(br, u1, v0, cb);
        this.vert(tr, u1, v1, ct);
        this.vert(bl, u0, v0, cb);
        this.vert(tr, u1, v1, ct);
        this.vert(tl, u0, v1, ct);
    }
}
class EmitterSim {
    e;
    world = new THREE.Matrix4();
    inverse = new THREE.Matrix4();
    here = new THREE.Vector3();
    target;
    inherit;
    update;
    render;
    particles = [];
    owed = 0;
    bolt = [];
    boltAge = 0;
    mesh;
    geometry = new THREE.BufferGeometry();
    capacity = 0; // vertices the geometry's buffers hold
    constructor(e, material) {
        this.e = e;
        this.world.fromArray(e.world);
        this.inverse.copy(this.world).invert();
        this.here.setFromMatrixPosition(this.world);
        this.target = e.target ? new THREE.Vector3(...e.target) : null;
        this.inherit = (e.flags & (F.INHERIT | F.INHERIT_LOCAL)) !== 0;
        this.update = e.update.toLowerCase();
        this.render = e.render.toLowerCase();
        this.mesh = new THREE.Mesh(this.geometry, material);
        this.mesh.frustumCulled = false;
        this.mesh.renderOrder = 1000 + (e.renderOrder || 0);
    }
    /** A point of a particle in world space. */
    toWorld(p, out) {
        return this.inherit ? out.copy(p).applyMatrix4(this.world) : out.copy(p);
    }
    step(dt) {
        const p = this.e.params;
        dt = clamp(dt, 0, 0.25);
        if (this.update === 'lightning') return this.strike(dt);
        const life = p.lifeexp;
        const down = new THREE.Vector3(0, 0, -9.8 * p.mass);
        // (Down is the world's: particles kept in the emitter's own space fall its way, scaled as it is.)
        const gravity = this.inherit ? down.clone().applyMatrix3(new THREE.Matrix3().setFromMatrix4(this.inverse)) : down;
        const bounce = (this.e.flags & F.BOUNCE) !== 0 && !this.inherit ? p.bounce_co : null;
        const p2p = (this.e.flags & F.P2P) !== 0 && this.target !== null;
        const bezierPath = (this.e.flags & F.P2P_BEZIER) !== 0;
        const target = this.target ? (this.inherit ? this.target.clone().applyMatrix4(this.inverse) : this.target.clone()) : null;
        const zAxis = this.inherit ? new THREE.Vector3(0, 0, 1) : new THREE.Vector3(0, 0, 1).transformDirection(this.world);
        const travel = p.combinetime > 0 ? p.combinetime : life;
        const tmp = new THREE.Vector3();
        // Age and move.
        this.particles = this.particles.filter(q => {
            q.age += dt;
            if (target && p2p && bezierPath) {
                const u = clamp(q.age / Math.max(travel, 1e-3), 0, 1);
                bezier(
                    q.origin,
                    q.origin.clone().addScaledVector(zAxis, p.p2p_bezier2),
                    target.clone().addScaledVector(zAxis, p.p2p_bezier3),
                    target,
                    u,
                    q.pos,
                );
            } else if (target && p2p) {
                tmp.subVectors(target, q.pos);
                const dist = tmp.length();
                if (p.threshold > 0 && dist < p.threshold) return false;
                q.vel.multiplyScalar(clamp(p.drag, 0, 1) ** dt).addScaledVector(tmp.normalize(), p.grav * dt);
                q.pos.addScaledVector(q.vel, dt);
            } else {
                q.vel.addScaledVector(gravity, dt);
                q.pos.addScaledVector(q.vel, dt);
                if (bounce !== null && q.pos.z < 0 && q.vel.z < 0) {
                    q.pos.z = 0;
                    q.vel.set(q.vel.x, q.vel.y, -q.vel.z * bounce).multiplyScalar(BOUNCE_KEEP);
                }
            }
            return q.life < 0 || q.age < q.life;
        });
        // Spawn.
        let count = 0;
        if (this.update === 'single') count = this.particles.length === 0 ? 1 : 0;
        else if (this.update === 'fountain' && this.e.spawntype !== 1) {
            const rate = p.birthrate < 1 ? 0 : p.birthrate;
            this.owed += rate * dt;
            count = Math.floor(this.owed);
            this.owed -= count;
        }
        count = Math.min(count, MAX_PARTICLES - this.particles.length);
        const xs = p.xsize / 100,
            ys = p.ysize / 100;
        for (let i = 0; i < count; i++) {
            const local = new THREE.Vector3(range(-0.5, 0.5) * xs, range(-0.5, 0.5) * ys, 0);
            const theta = range(0, p.spread * 0.5),
                phi = range(0, TAU);
            const dir = new THREE.Vector3(Math.sin(theta) * Math.cos(phi), Math.sin(theta) * Math.sin(phi), Math.cos(theta));
            const speed = p.velocity + range(0, p.randvel);
            let pos, vel;
            if (this.inherit) {
                pos = local;
                vel = dir.multiplyScalar(speed);
            } else {
                pos = local.applyMatrix4(this.world);
                vel = dir.transformDirection(this.world).multiplyScalar(speed);
            }
            this.particles.push({
                pos,
                origin: pos.clone(),
                vel: this.update === 'single' ? new THREE.Vector3() : vel,
                age: 0,
                life: this.update === 'single' && this.e.looping ? -1 : life,
                rot: range(0, TAU),
                frame0: (this.e.flags & F.RANDOM) !== 0 ? range(0, 64) : 0,
            });
        }
    }
    /** Lightning: a new jagged bolt to the reference child every `lightningdelay` seconds. */
    strike(dt) {
        const p = this.e.params;
        this.boltAge += dt;
        if (!this.target || (this.bolt.length && this.boltAge < Math.max(p.lightningdelay, 0))) return;
        this.boltAge = 0;
        const r = Math.max(p.lightningradius, 0);
        const end = this.target.clone().add(new THREE.Vector3(range(-1, 1), range(-1, 1), range(-1, 1)).multiplyScalar(r));
        const subdiv = clamp(p.lightningsubdiv >= 0 ? p.lightningsubdiv : p.birthrate, 0, 9) | 0;
        const scale = Math.max(p.lightningscale, 0);
        let bolt = [this.here.clone(), end];
        for (let s = 0; s < Math.max(subdiv, 1); s++) {
            const next = [];
            for (let i = 0; i + 1 < bolt.length; i++) {
                const a = bolt[i],
                    b = bolt[i + 1];
                const jitter = new THREE.Vector3(range(-1, 1), range(-1, 1), range(-1, 1)).multiplyScalar(scale * a.distanceTo(b) * 0.2);
                next.push(a, a.clone().add(b).multiplyScalar(0.5).add(jitter));
            }
            next.push(bolt[bolt.length - 1]);
            bolt = next;
        }
        this.bolt = bolt;
    }
    /** Rebuilds the quads for a camera at `eye` with these right and up directions. */
    draw(eye, camRight, camUp) {
        const p = this.e.params;
        const out = new Quads();
        const [c0, c1] = [p.colorstart, p.colorend];
        if (this.bolt.length >= 2) {
            const width = p.sizestart > 0 ? p.sizestart : 0.1;
            const color = [c0[0], c0[1], c0[2], p.alphastart];
            strip(
                out,
                this.bolt.map(q => ({ pos: q, width, color })),
                null,
                eye,
            );
        } else if (this.particles.length) {
            const gx = Math.max(this.e.xgrid, 1),
                gy = Math.max(this.e.ygrid, 1);
            const frames = Math.max(p.frameend - p.framestart + 1, 1);
            const frameOf = q =>
                Math.min(p.framestart + (Math.floor(q.frame0 + q.age * p.fps) % frames), Math.max(p.frameend, p.framestart)) | 0;
            const at = q => (q.life > 0 ? clamp(q.age / q.life, 0, 1) : 0);
            const colorAt = (k, a) => [c0[0] + (c1[0] - c0[0]) * k, c0[1] + (c1[1] - c0[1]) * k, c0[2] + (c1[2] - c0[2]) * k, a];
            if (this.render === 'linked') {
                const order = [...this.particles].sort((a, b) => b.age - a.age);
                const points = order.map(q => {
                    const k = at(q);
                    // (A ribbon is twice its particles' size across.)
                    return {
                        pos: this.toWorld(q.pos, new THREE.Vector3()),
                        width: 2 * (p.sizestart + (p.sizeend - p.sizestart) * k),
                        color: colorAt(k, p.alphastart + (p.alphaend - p.alphastart) * k),
                    };
                });
                strip(
                    out,
                    points,
                    order.map(q => cell(frameOf(q), gx, gy)),
                    eye,
                );
            } else {
                const pos = new THREE.Vector3(),
                    right = new THREE.Vector3(),
                    up = new THREE.Vector3(),
                    toEye = new THREE.Vector3();
                const hx = new THREE.Vector3(),
                    hy = new THREE.Vector3();
                const corner = () => [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
                for (const q of this.particles) {
                    const k = at(q);
                    this.toWorld(q.pos, pos);
                    const alpha = p.alphastart + (p.alphaend - p.alphastart) * k;
                    const color = colorAt(k, alpha);
                    const sx = p.sizestart + (p.sizeend - p.sizestart) * k;
                    const sy = p.sizestart_y > 0 || p.sizeend_y > 0 ? p.sizestart_y + (p.sizeend_y - p.sizestart_y) * k : sx;
                    const uv = cell(frameOf(q), gx, gy);
                    if (this.render === 'motion_blur') {
                        this.motionBlur(out, q, pos, eye, sx, sy, p.blurlength, uv, color);
                        continue;
                    }
                    toEye.subVectors(eye, pos);
                    switch (this.render) {
                        case 'aligned_to_world_z': {
                            const flat = new THREE.Vector3(toEye.x, toEye.y, 0);
                            right.crossVectors(new THREE.Vector3(0, 0, 1), flat);
                            if (right.lengthSq() < 1e-12) right.set(1, 0, 0);
                            else right.normalize();
                            up.set(0, 0, 1);
                            break;
                        }
                        case 'billboard_to_local_z': {
                            up.set(0, 0, 1).transformDirection(this.world);
                            right.crossVectors(up, toEye);
                            if (right.lengthSq() < 1e-12) right.set(1, 0, 0);
                            else right.normalize();
                            break;
                        }
                        case 'billboard_to_world_z':
                            right.set(1, 0, 0);
                            up.set(0, 1, 0);
                            break;
                        case 'aligned_to_particle_dir': {
                            const v = this.inherit ? q.vel.clone().transformDirection(this.world) : q.vel.clone();
                            if (v.lengthSq() < 1e-12) v.set(0, 0, 1);
                            else v.normalize();
                            up.copy(v);
                            right.crossVectors(v, toEye);
                            if (right.lengthSq() < 1e-12) right.set(1, 0, 0);
                            else right.normalize();
                            break;
                        }
                        default: {
                            // Camera-facing, turning `particlerot` radians a second about the line of sight (upright where it does not spin).
                            const axis = toEye.lengthSq() > 1e-12 ? toEye.clone().normalize() : new THREE.Vector3(0, 0, 1);
                            const turn = new THREE.Quaternion().setFromAxisAngle(axis, p.particlerot * q.age);
                            right.copy(camRight).applyQuaternion(turn);
                            up.copy(camUp).applyQuaternion(turn);
                        }
                    }
                    hx.copy(right).multiplyScalar(sx * 0.5);
                    hy.copy(up).multiplyScalar(sy * 0.5);
                    const [bl, br, tr, tl] = corner();
                    bl.copy(pos).sub(hx).sub(hy);
                    br.copy(pos).add(hx).sub(hy);
                    tr.copy(pos).add(hx).add(hy);
                    tl.copy(pos).sub(hx).add(hy);
                    out.quad(bl, br, tr, tl, uv, color);
                }
            }
        }
        this.upload(out);
    }
    /** Writes the quads into the geometry's buffers, made larger (a new geometry, the old one freed) only when they no longer fit. */
    upload(out) {
        const n = out.pos.length / 3;
        // (Also on the first call, which often has no particles yet: the buffers must exist before they are written or drawn.)
        if (n > this.capacity || this.capacity === 0) {
            this.capacity = Math.max(64, 2 ** Math.ceil(Math.log2(n)));
            this.geometry.dispose();
            const g = new THREE.BufferGeometry();
            for (const [name, size] of [
                ['position', 3],
                ['uv', 2],
                ['pcolor', 4],
            ]) {
                const a = new THREE.BufferAttribute(new Float32Array(this.capacity * size), size);
                a.setUsage(THREE.DynamicDrawUsage);
                g.setAttribute(name, a);
            }
            this.geometry = g;
            this.mesh.geometry = g;
        }
        const g = this.geometry;
        for (const [name, data] of [
            ['position', out.pos],
            ['uv', out.uv],
            ['pcolor', out.col],
        ]) {
            const a = g.getAttribute(name);
            a.array.set(data);
            a.clearUpdateRanges();
            a.addUpdateRange(0, data.length);
            a.needsUpdate = true;
        }
        g.setDrawRange(0, n);
    }
    /** A Motion_Blur particle: twice its size across, from its head back to where its tail has got to, faded out there. */
    motionBlur(out, q, pos, eye, sx, sy, blur, uv, color) {
        if (blur <= 0) return;
        const vel = this.inherit ? q.vel.clone().applyMatrix3(new THREE.Matrix3().setFromMatrix4(this.world)) : q.vel.clone();
        const d = vel.lengthSq() > 1e-12 ? vel.clone().normalize() : new THREE.Vector3(0, 0, 1);
        const r = new THREE.Vector3().crossVectors(d, new THREE.Vector3().subVectors(eye, pos));
        if (r.lengthSq() < 1e-12) r.set(1, 0, 0);
        else r.normalize();
        r.multiplyScalar(sx);
        const tau = BLUR_SECONDS * blur;
        const trail = vel.length() * tau * (1 - Math.exp(-q.age / tau));
        const head = pos.clone().addScaledVector(d, sy),
            tail = pos.clone().addScaledVector(d, -(sy + trail));
        const faded = [color[0], color[1], color[2], 0];
        out.quad(tail.clone().sub(r), tail.clone().add(r), head.clone().add(r), head.clone().sub(r), uv, faded, color);
    }
    dispose() {
        this.geometry.dispose();
    }
}
/** Camera-facing quads joining points. Without cells the texture runs along the whole strip (a bolt); with them each piece shows its particle's frame. */
function strip(out, points, cells, eye) {
    const n = Math.max(points.length - 1, 1);
    const side = (a, b, at, width) => {
        const s = new THREE.Vector3().subVectors(b, a).cross(new THREE.Vector3().subVectors(eye, at));
        if (s.lengthSq() < 1e-12) s.set(1, 0, 0);
        else s.normalize();
        return s.multiplyScalar(width * 0.5);
    };
    for (let i = 0; i + 1 < points.length; i++) {
        const A = points[i],
            B = points[i + 1];
        const sa = side(A.pos, B.pos, A.pos, A.width),
            sb = side(A.pos, B.pos, B.pos, B.width);
        let uv;
        const c = cells?.[i];
        if (c) uv = [c[0], c[1], c[2], c[1] + (c[3] - c[1]) * reach(A.pos.distanceTo(B.pos), A.width)];
        else uv = [0, i / n, 1, (i + 1) / n];
        out.quad(A.pos.clone().sub(sa), A.pos.clone().add(sa), B.pos.clone().add(sb), B.pos.clone().sub(sb), uv, A.color, B.color);
    }
}
function materialFor(e, map) {
    const blend = e.blend.toLowerCase();
    const mode = blend === 'lighten' ? 1 : blend === 'punch-through' || blend === 'punchthrough' ? 2 : 0;
    const m = new THREE.ShaderMaterial({
        vertexShader: VERTEX,
        fragmentShader: FRAGMENT,
        uniforms: { map: { value: map }, hasMap: { value: !!map }, mode: { value: mode } },
        transparent: mode !== 2,
        depthWrite: mode === 2,
        depthTest: true,
        side: THREE.DoubleSide,
    });
    if (mode === 1) {
        m.blending = THREE.CustomBlending;
        m.blendEquation = THREE.AddEquation;
        m.blendSrc = THREE.OneFactor;
        m.blendDst = THREE.OneFactor;
        // Light added leaves the canvas's coverage as it was: the views draw on a see-through canvas, where a texture's black background would
        // otherwise show as a dark square (the game draws on an opaque screen, where adding black changes nothing).
        m.blendEquationAlpha = THREE.AddEquation;
        m.blendSrcAlpha = THREE.ZeroFactor;
        m.blendDstAlpha = THREE.OneFactor;
    }
    return m;
}
/** The emitters of a scene, simulated and drawn. Add `group` to the scene and call `tick` every frame. */
export class ParticleField {
    source;
    group = new THREE.Group();
    sims = [];
    textures = new Map();
    eye = new THREE.Vector3();
    right = new THREE.Vector3();
    up = new THREE.Vector3();
    disposed = false;
    constructor(source) {
        this.source = source;
    }
    /** An emitter's texture, once per file. `source.url` may answer a promise (the app reads its files through the engine). */
    texture(e) {
        if (!e.file) return Promise.resolve(null);
        if (!this.textures.has(e.file)) {
            this.textures.set(
                e.file,
                Promise.resolve(this.source.url(e))
                    .then(url => (url ? new THREE.TextureLoader().loadAsync(url) : null))
                    .then(
                        t => {
                            if (!t) return null;
                            // Read as stored (gamma space): the particle shader blends as the game does.
                            t.colorSpace = THREE.NoColorSpace;
                            t.flipY = this.source.topRowFirst;
                            t.wrapS = t.wrapT = THREE.ClampToEdgeWrapping;
                            t.needsUpdate = true;
                            return t;
                        },
                        () => null,
                    ),
            );
        }
        return this.textures.get(e.file);
    }
    /** Adds emitters (each with its texture, once loaded), runs them ahead `warm` seconds so they do not start empty; resolves to how many were added. */
    async add(all, warm = 2) {
        // (An Explosion emitter bursts only when the game fires it, e.g. every placeable's `fire!` when it is destroyed: never here. Left out, it
        // would only widen the framing by its particles' reach, which leaves some pieces small in the middle of the view.)
        const emitters = all.filter(e => e.update.toLowerCase() !== 'explosion');
        let n = 0;
        if (!this.disposed) for (const e of emitters) void this.texture(e); // all asked for at once (each kept by address); added below in order
        for (const e of emitters) {
            if (this.disposed) break;
            const map = await this.texture(e);
            if (this.disposed) {
                map?.dispose();
                break;
            }
            const sim = new EmitterSim(e, materialFor(e, map));
            for (let t = 0; t < warm; t += 1 / 30) sim.step(1 / 30);
            this.sims.push(sim);
            this.group.add(sim.mesh);
            n++;
        }
        return n;
    }
    /** The box round the particles' quads that show, for framing a view, as the baker frames its picture: drawn once seen from `from` (a direction
     *  from the emitters, so the quads face about the way the view will see them), those at least a quarter opaque (a flame's faint smoke, or a
     *  portal's wide soft flare, would leave the rest a speck), all of them where none is. An emitter with no quad yet adds where it is. */
    bounds(box, from = new THREE.Vector3(1, -1, 0.3)) {
        if (!this.sims.length) return box;
        const centre = new THREE.Vector3();
        for (const s of this.sims) centre.add(s.here);
        centre.divideScalar(this.sims.length);
        const eye = centre.clone().addScaledVector(from.clone().normalize(), 10);
        const forward = centre.clone().sub(eye).normalize();
        const right = new THREE.Vector3().crossVectors(forward, new THREE.Vector3(0, 0, 1));
        if (right.lengthSq() < 1e-12) right.set(1, 0, 0);
        else right.normalize();
        const up = new THREE.Vector3().crossVectors(right, forward).normalize();
        const shown = new THREE.Box3(),
            all = new THREE.Box3(),
            v = new THREE.Vector3();
        for (const s of this.sims) {
            s.draw(eye, right, up);
            const g = s.mesh.geometry;
            const pos = g.getAttribute('position');
            const col = g.getAttribute('pcolor');
            const n = pos && col ? Math.min(g.drawRange.count, pos.count) : 0;
            if (!n) all.expandByPoint(s.here);
            for (let i = 0; i < n; i++) {
                v.fromBufferAttribute(pos, i);
                all.expandByPoint(v);
                if (col.getW(i) >= 0.25) shown.expandByPoint(v);
            }
        }
        return box.union(shown.isEmpty() ? all : shown);
    }
    get size() {
        return this.sims.length;
    }
    /** Advances `dt` seconds and rebuilds the quads for `camera`. */
    /** Advances `dt` seconds and rebuilds the quads for `camera`. The emitters' places are in `space`'s axes (the group's parent,
     *  turned as the model is), so the eye is taken into them. */
    tick(dt, camera, space = null) {
        if (!this.sims.length) return;
        camera.updateMatrixWorld();
        this.eye.setFromMatrixPosition(camera.matrixWorld);
        this.right.setFromMatrixColumn(camera.matrixWorld, 0);
        this.up.setFromMatrixColumn(camera.matrixWorld, 1);
        if (space) {
            space.updateMatrixWorld();
            const inv = space.matrixWorld.clone().invert();
            this.eye.applyMatrix4(inv);
            this.right.transformDirection(inv);
            this.up.transformDirection(inv);
        }
        for (const s of this.sims) {
            s.step(dt);
            s.draw(this.eye, this.right, this.up);
        }
    }
    /** Removes everything (a part taken off the stage). */
    clear() {
        for (const s of this.sims) {
            this.group.remove(s.mesh);
            s.mesh.material.dispose();
            s.dispose();
        }
        this.sims = [];
    }
    dispose() {
        this.disposed = true;
        this.clear();
        for (const t of this.textures.values()) void t.then(x => x?.dispose());
        this.textures.clear();
    }
}
