// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The 3D viewer of screen 5: an area's `.glb` (docs/area-3d.md) in three.js, with orbit, a walk on the floor file's walkable
// floor at eye height, the placeables and doors on and off, a cut that hides what is above a height (an interior's ceilings), and
// a click that picks a placeable or a door. Loaded only when the 3D screen opens: three.js is 2 MB.
//
// Axes: a game point (x east, y north, z up) is the `.glb`'s (x, z, -y).

import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { nearestStandable, sampleAt, standable } from './floor.js';

/** Eye height over the floor in walk mode, metres. */
export const EYE = 1.7;
/** Walking speed, metres a second (with Shift, RUN times that). */
const WALK = 4;
const RUN = 3;
/** How far the walker keeps from the edge of the walkable floor, metres. */
const KEEP = 0.4;
/** Frames drawn one after another when an area opens, to measure the frame time. */
const BENCH_FRAMES = 90;

const toScene = ([x, y, z]) => new THREE.Vector3(x, z, -y);
const toGame = v => [v.x, -v.z, v.y];

/** The node `o` is part of that has a `part` (placeable, door, tiles, water), or null. */
function partOf(o) {
    for (let p = o; p; p = p.parent) if (p.userData?.part) return p;
    return null;
}

function shownAll(o) {
    for (let p = o; p; p = p.parent) if (!p.visible) return false;
    return true;
}

/** Median and 95th percentile of `xs`. */
function spread(xs) {
    const s = [...xs].sort((a, b) => a - b);
    const at = q => s[Math.min(s.length - 1, Math.floor(q * s.length))];
    return { median: at(0.5), p95: at(0.95) };
}

export class Viewer {
    /** A viewer in `el` (an empty element sized by the page). `onPick(node or null)` is called on a click; `onStats(stats)`
     *  when the frame time is measured; `onMode(mode)` when the mode changes. */
    constructor(el, { onPick, onStats, onMode } = {}) {
        this.el = el;
        this.onPick = onPick ?? (() => {});
        this.onStats = onStats ?? (() => {});
        this.onMode = onMode ?? (() => {});
        this.renderer = new THREE.WebGLRenderer({ antialias: true });
        this.renderer.setPixelRatio(Math.min(2, globalThis.devicePixelRatio || 1));
        this.renderer.info.autoReset = true;
        el.append(this.renderer.domElement);
        this.scene = new THREE.Scene();
        this.camera = new THREE.PerspectiveCamera(50, 1, 0.1, 3000);
        this.scene.add(new THREE.HemisphereLight(0xffffff, 0x5b5e66, 1.4));
        this.sun = new THREE.DirectionalLight(0xffffff, 1.8);
        this.sun.position.set(-0.5, 1, 0.6);
        this.scene.add(this.sun);
        this.controls = new OrbitControls(this.camera, this.renderer.domElement);
        this.controls.enableDamping = false;
        this.controls.screenSpacePanning = false;
        this.controls.maxPolarAngle = Math.PI * 0.49;
        this.controls.addEventListener('change', () => this.draw());
        this.cutPlane = new THREE.Plane(new THREE.Vector3(0, -1, 0), 0);
        this.cut = null;
        this.mode = 'orbit';
        this.keys = new Set();
        this.walk = { yaw: 0, pitch: 0, at: null };
        this.highlight = null;
        this.wire();
        this.resizer = new ResizeObserver(() => this.resize());
        this.resizer.observe(el);
        this.resize();
    }

    resize() {
        const w = Math.max(1, this.el.clientWidth);
        const hgt = Math.max(1, this.el.clientHeight);
        this.renderer.setSize(w, hgt, false);
        this.camera.aspect = w / hgt;
        this.camera.updateProjectionMatrix();
        this.draw();
    }

    /** Shows an area: `glb` its bytes (Uint8Array), `textures` a Map from each texture's URI in the `.glb` to an address the page
     *  can load, `floor` the floor file read (floor.js) or null, `manifest` its manifest. */
    async load({ glb, textures, floor, manifest }) {
        this.clear();
        const manager = new THREE.LoadingManager();
        manager.setURLModifier(url => textures.get(url) ?? url);
        const loader = new GLTFLoader(manager);
        const started = performance.now();
        const buffer = glb.buffer.slice(glb.byteOffset, glb.byteOffset + glb.byteLength);
        const gltf = await new Promise((resolve, reject) => loader.parse(buffer, '', resolve, reject));
        this.parseSeconds = (performance.now() - started) / 1000;
        this.root = gltf.scene;
        this.scene.add(this.root);
        this.floor = floor;
        this.manifest = manifest;
        const kind = manifest.area?.kind ?? 'surface';
        this.scene.background = new THREE.Color(kind === 'surface' ? 0x9fb7cf : 0x1b1d22);
        const [w, hgt] = manifest.area?.size_m ?? [10, 10];
        const [[, , z0], [, , z1]] = manifest.bounds ?? [
            [0, 0, 0],
            [0, 0, 10],
        ];
        this.size = Math.max(w, hgt);
        this.home = { target: toScene([w / 2, hgt / 2, Math.max(z0, 0)]), z1 };
        this.camera.far = this.size * 8 + 200;
        this.camera.updateProjectionMatrix();
        this.setMode('orbit');
        this.frameAll();
        return this.bench();
    }

    clear() {
        this.select(null);
        if (this.root) {
            this.scene.remove(this.root);
            this.root.traverse(o => {
                o.geometry?.dispose();
                for (const m of [o.material].flat()) {
                    if (!m) continue;
                    m.map?.dispose();
                    m.dispose();
                }
            });
        }
        this.root = null;
    }

    /** The orbit camera over the whole area, from the south-west. */
    frameAll() {
        const t = this.home.target;
        const d = this.size * 1.05 + 12;
        this.controls.target.copy(t);
        this.camera.position.set(t.x - d * 0.45, t.y + d * 0.75, t.z + d * 0.65);
        this.controls.update();
        this.draw();
    }

    /** Placeables (`placeable`) or doors (`door`) on or off. */
    setPart(part, on) {
        this.root?.traverse(o => {
            if (o.userData?.part === part) o.visible = on;
        });
        if (this.highlight && !shownAll(this.highlight.node)) this.select(null);
        this.draw();
    }

    /** Hides everything above `metres` over the game's zero (null for nothing hidden): an interior's ceilings. */
    setCut(metres) {
        this.cut = metres;
        this.applyCut();
    }

    applyCut() {
        const on = this.cut != null && this.mode === 'orbit';
        this.cutPlane.constant = this.cut ?? 0;
        this.renderer.clippingPlanes = on ? [this.cutPlane] : [];
        this.draw();
    }

    /** `orbit` or `walk`. Walking starts on the standable floor nearest the orbit's centre. */
    setMode(mode) {
        if (mode === 'walk' && !this.floor) mode = 'orbit';
        this.mode = mode;
        this.controls.enabled = mode === 'orbit';
        if (mode === 'walk') {
            const [gx, gy] = toGame(this.controls.target);
            const at = nearestStandable(this.floor, gx, gy);
            if (!at) {
                this.mode = 'orbit';
                this.controls.enabled = true;
            } else {
                this.walk.at = [at[0], at[1]];
                const dir = new THREE.Vector3().subVectors(this.controls.target, this.camera.position);
                this.walk.yaw = Math.atan2(-dir.x, -dir.z);
                this.walk.pitch = 0;
                this.placeWalker();
                // (The keys go to the view, not the button that started the walk.)
                this.renderer.domElement.focus();
                this.loop();
            }
        } else if (this.walk.at) {
            // (Back to orbit around where the walk ended.)
            const p = toScene([...this.walk.at, sampleAt(this.floor, ...this.walk.at).z]);
            const back = new THREE.Vector3(Math.sin(this.walk.yaw), 0, Math.cos(this.walk.yaw)).multiplyScalar(30);
            this.controls.target.copy(p);
            this.camera.position
                .copy(p)
                .add(back)
                .add(new THREE.Vector3(0, 25, 0));
            this.walk.at = null;
            this.controls.update();
        }
        this.applyCut();
        this.onMode(this.mode);
    }

    placeWalker() {
        const [x, y] = this.walk.at;
        const z = sampleAt(this.floor, x, y).z;
        this.camera.position.copy(toScene([x, y, z + EYE]));
        this.camera.rotation.set(this.walk.pitch, this.walk.yaw, 0, 'YXZ');
        this.camera.updateMatrixWorld();
    }

    /** One step of the walk: `dt` seconds of the keys held. A step onto floor that can't be stood on is taken along one axis only, so
     *  the walker slides along a wall. */
    step(dt) {
        const k = this.keys;
        const ahead = (k.has('KeyW') || k.has('ArrowUp') ? 1 : 0) - (k.has('KeyS') || k.has('ArrowDown') ? 1 : 0);
        const side = (k.has('KeyD') ? 1 : 0) - (k.has('KeyA') ? 1 : 0);
        const turn = (k.has('ArrowLeft') ? 1 : 0) - (k.has('ArrowRight') ? 1 : 0);
        if (turn) this.walk.yaw += turn * 1.8 * dt;
        if (!ahead && !side && !turn) return false;
        const speed = WALK * (k.has('ShiftLeft') || k.has('ShiftRight') ? RUN : 1) * dt;
        // (The camera looks down its -z; in game axes ahead is (-sin yaw, cos yaw).)
        const [sy, cy] = [Math.sin(this.walk.yaw), Math.cos(this.walk.yaw)];
        const dx = (-sy * ahead + cy * side) * speed;
        const dy = (cy * ahead + sy * side) * speed;
        const [x, y] = this.walk.at;
        // (The floor KEEP metres further on must be standable too, so the eye stays off the walls.)
        const ok = (mx, my) => {
            const d = Math.hypot(mx, my) || 1;
            return standable(this.floor, x + mx, y + my) && standable(this.floor, x + mx + (mx / d) * KEEP, y + my + (my / d) * KEEP);
        };
        if (ok(dx, dy)) this.walk.at = [x + dx, y + dy];
        else if (ok(dx, 0)) this.walk.at = [x + dx, y];
        else if (ok(0, dy)) this.walk.at = [x, y + dy];
        this.placeWalker();
        return true;
    }

    loop() {
        if (this.looping) return;
        this.looping = true;
        let last = performance.now();
        const tick = now => {
            if (this.mode !== 'walk') {
                this.looping = false;
                return;
            }
            const dt = Math.min(0.1, (now - last) / 1000);
            last = now;
            if (this.step(dt)) this.draw();
            requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
    }

    /** Draws once at the next frame. */
    draw() {
        if (this.queued) return;
        this.queued = true;
        requestAnimationFrame(() => {
            this.queued = false;
            this.renderer.render(this.scene, this.camera);
        });
    }

    /** Draws BENCH_FRAMES frames one after another, the camera turning a little each frame, and reports the time between them. */
    bench() {
        return new Promise(resolve => {
            const times = [];
            const draws = [];
            const gl = this.renderer.getContext();
            let last = null;
            let n = 0;
            const start = this.camera.position.clone();
            const t = this.controls.target;
            const tick = now => {
                if (last != null) times.push(now - last);
                last = now;
                if (this.mode === 'orbit') {
                    const a = (n / BENCH_FRAMES) * 0.6;
                    const off = start
                        .clone()
                        .sub(t)
                        .applyAxisAngle(new THREE.Vector3(0, 1, 0), a);
                    this.camera.position.copy(t).add(off);
                    this.camera.lookAt(t);
                }
                // (A frame's own time: the draw and the wait for it to finish, which the display's refresh doesn't cap.)
                const t0 = performance.now();
                this.renderer.render(this.scene, this.camera);
                gl.finish();
                draws.push(performance.now() - t0);
                if (++n <= BENCH_FRAMES) {
                    requestAnimationFrame(tick);
                    return;
                }
                if (this.mode === 'orbit') {
                    this.camera.position.copy(start);
                    this.controls.update();
                }
                const info = this.renderer.info.render;
                this.stats = {
                    interval: spread(times),
                    draw: spread(draws),
                    frames: times.length,
                    calls: info.calls,
                    triangles: info.triangles,
                    parse: this.parseSeconds,
                    renderer: this.rendererName(),
                };
                this.draw();
                this.onStats(this.stats);
                resolve(this.stats);
            };
            requestAnimationFrame(tick);
        });
    }

    /** What draws the frames: the GPU's name, as the browser tells it. */
    rendererName() {
        const gl = this.renderer.getContext();
        const ext = gl.getExtension('WEBGL_debug_renderer_info');
        return ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
    }

    /** Selects node `node` (a placeable or a door; null for none) and tells onPick. */
    select(node) {
        if (this.highlight) {
            this.scene.remove(this.highlight.box);
            this.highlight.box.dispose();
            this.highlight = null;
        }
        if (node) {
            const box = new THREE.BoxHelper(node, 0xffb000);
            box.material.depthTest = false;
            box.renderOrder = 10;
            this.scene.add(box);
            this.highlight = { node, box };
        }
        this.draw();
        this.onPick(node);
    }

    /** Selects the node named `name` and turns the orbit to it. */
    selectNamed(name) {
        const node = this.root?.getObjectByName(name);
        if (!node) return;
        if (this.mode === 'orbit') {
            const p = new THREE.Box3().setFromObject(node).getCenter(new THREE.Vector3());
            const f = node.userData.front_deg;
            let off = this.camera.position.clone().sub(this.controls.target).setLength(18);
            if (f != null) {
                // (A door from its street side and a little above it, no further than the first wall that way: the eaves over a
                // door hide it from high up, and a narrow street has a house behind the camera.)
                const dir = new THREE.Vector3(Math.cos((f * Math.PI) / 180), 0.3, -Math.sin((f * Math.PI) / 180)).normalize();
                const ray = new THREE.Raycaster(p.clone().addScaledVector(dir, 0.6), dir, 0, 12);
                const wall = ray.intersectObject(this.root, true).find(hit => shownAll(hit.object));
                off = dir.multiplyScalar(Math.max(2, Math.min(10, (wall?.distance ?? 12) + 0.6 - 0.5)));
            }
            this.controls.target.copy(p);
            this.camera.position.copy(p).add(off);
            this.controls.update();
        }
        this.select(node);
    }

    /** The first thing drawn under client point (cx, cy): its placeable or door node, or null for anything else. */
    pick(cx, cy) {
        if (!this.root) return null;
        const r = this.renderer.domElement.getBoundingClientRect();
        const ndc = new THREE.Vector2(((cx - r.left) / r.width) * 2 - 1, -((cy - r.top) / r.height) * 2 + 1);
        const ray = new THREE.Raycaster();
        ray.setFromCamera(ndc, this.camera);
        const cut = this.renderer.clippingPlanes.length ? this.cut : null;
        // (A door sits in its wall's opening, often a little behind the wall's face: what is within half a metre of the first
        // thing hit counts as hit.)
        let first = null;
        for (const hit of ray.intersectObject(this.root, true)) {
            if (!shownAll(hit.object) || (cut != null && hit.point.y > cut)) continue;
            first ??= hit.distance;
            if (hit.distance > first + 0.5) break;
            const p = partOf(hit.object);
            if (p && (p.userData.part === 'placeable' || p.userData.part === 'door')) return p;
        }
        return null;
    }

    wire() {
        const c = this.renderer.domElement;
        c.tabIndex = 0;
        let down = null;
        c.addEventListener('pointerdown', e => {
            down = { x: e.clientX, y: e.clientY, yaw: this.walk.yaw, pitch: this.walk.pitch, moved: false };
            c.focus();
            if (this.mode === 'walk') c.setPointerCapture(e.pointerId);
        });
        c.addEventListener('pointermove', e => {
            if (!down) return;
            const [dx, dy] = [e.clientX - down.x, e.clientY - down.y];
            if (Math.abs(dx) + Math.abs(dy) > 4) down.moved = true;
            if (this.mode === 'walk' && down.moved) {
                this.walk.yaw = down.yaw - dx * 0.005;
                this.walk.pitch = Math.max(-1.3, Math.min(1.3, down.pitch - dy * 0.005));
                this.placeWalker();
                this.draw();
            }
        });
        c.addEventListener('pointerup', e => {
            const clicked = down && !down.moved;
            down = null;
            if (clicked) this.select(this.pick(e.clientX, e.clientY));
        });
        c.addEventListener('keydown', e => {
            if (this.mode !== 'walk') return;
            this.keys.add(e.code);
            if (e.code.startsWith('Arrow')) e.preventDefault();
        });
        c.addEventListener('keyup', e => this.keys.delete(e.code));
        c.addEventListener('blur', () => this.keys.clear());
    }

    dispose() {
        this.mode = 'orbit';
        this.resizer.disconnect();
        this.clear();
        this.controls.dispose();
        this.renderer.dispose();
        this.renderer.domElement.remove();
    }
}
