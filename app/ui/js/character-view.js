// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// A character in 3D from `look`'s parts folder (nwn_bake::look, docs/serve.md): each part's meshes from `chunk/<id>`, plain
// textures from `tex/`, and PLT textures from `plt/` coloured here from `palette/`, so a recolour costs no file. The game's axes
// are kept (z up), lit as the portraits are. A part's particle emitters run in particles.js, every frame while there are any.

import * as THREE from 'three';
import { OrbitControls } from 'three/addons/controls/OrbitControls.js';
import { ParticleField } from './particles.js';

/** The palette each PLT layer is coloured from, in layer order (mg_image::plt::PALETTES). */
const PALETTES = [
    'pal_skin01',
    'pal_hair01',
    'pal_armor01',
    'pal_armor01',
    'pal_cloth01',
    'pal_cloth01',
    'pal_leath01',
    'pal_leath01',
    'pal_tattoo01',
    'pal_tattoo01',
];

// The portraits' light (mg_render's AreaLight::default, which `nwn_bake::creature` draws them in): a grey ambient and a sun
// towards (4000, 4500, 7000), in linear colour, with the renderer's softened falloff (shader.wgsl, the area light), so the 3D view
// is lit as the portraits and turntables are. The sun stays in the world's axes while the model is turned to face south, as
// `scene` turns it: it lights the character from behind, on its left.
const AMBIENT = 0.35 ** 2.2;
const SUN = 0.85 ** 2.2;
const SUN_TOWARD = new THREE.Vector3(4000, 4500, 7000).normalize();

const VERTEX = `
varying vec2 vUv;
varying vec3 vNormal;
void main() {
    vUv = uv;
    vNormal = normalize(mat3(modelMatrix) * normal);
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
}`;

const FRAGMENT = `
uniform sampler2D map;
uniform bool hasMap;
uniform vec3 color;
uniform vec3 diffuse;
uniform float opacity;
uniform float cutoff;
uniform vec3 sun;
varying vec2 vUv;
varying vec3 vNormal;
void main() {
    vec4 t = hasMap ? texture2D(map, vUv) : vec4(color, 1.0);
    if (t.a < cutoff) discard;
    vec3 n = normalize(vNormal) * (gl_FrontFacing ? 1.0 : -1.0);
    float ndl = dot(n, sun);
    // (Light reaches a little past the terminator, as the renderer's does.)
    float a = ndl > -0.25 ? 2.0 * smoothstep(0.0, 2.0, ndl * 0.8 + 0.2) : 0.0;
    gl_FragColor = vec4(t.rgb * diffuse * (${AMBIENT.toFixed(6)} + ${SUN.toFixed(6)} * a), t.a * opacity);
    #include <colorspace_fragment>
}`;

/** A part's file: its JSON and the numbers it points at. */
export function readChunk(buf) {
    const view = new DataView(buf);
    const magic = String.fromCharCode(...new Uint8Array(buf, 0, 4));
    if (magic !== 'NWPC') throw new Error('not a part file');
    const len = view.getUint32(8, true);
    const head = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 12, len)));
    return { head, bin: buf.slice(12 + len) };
}

/** A picture at `url` on a canvas: read through fetch, so the canvas may be read back and sent to WebGL (an image loaded
 *  straight from the app's asset protocol is another origin's). */
async function canvasOf(url) {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${url}: ${res.status}`);
    const img = await createImageBitmap(await res.blob());
    const c = document.createElement('canvas');
    c.width = img.width;
    c.height = img.height;
    c.getContext('2d', { willReadFrequently: true }).drawImage(img, 0, 0);
    img.close();
    return c;
}

/** RGBA pixels of a picture at `url`. */
async function pixels(url) {
    const c = await canvasOf(url);
    return c.getContext('2d', { willReadFrequently: true }).getImageData(0, 0, c.width, c.height);
}

/** A PLT (grey in red, layer in green) coloured with `colors` (one a layer) from `palettes` (decoded, by name). */
export function colourPlt(plt, colors, palettes) {
    const out = new ImageData(plt.width, plt.height);
    const src = plt.data;
    const dst = out.data;
    for (let i = 0; i < src.length; i += 4) {
        const grey = src[i];
        const layer = Math.min(src[i + 1], 9);
        const pal = palettes[PALETTES[layer]];
        if (!pal) {
            dst[i] = dst[i + 1] = dst[i + 2] = grey;
        } else {
            // (A palette's rows are as the game stores them, bottom first: colour n is row height - 1 - n.)
            const row = Math.max(0, pal.height - 1 - (colors?.[layer] ?? 0));
            const col = Math.min(pal.width - 1, Math.floor((grey * pal.width) / 256));
            const j = (row * pal.width + col) * 4;
            dst[i] = pal.data[j];
            dst[i + 1] = pal.data[j + 1];
            dst[i + 2] = pal.data[j + 2];
        }
        dst[i + 3] = 255;
    }
    return out;
}

export class CharacterView {
    /** `url(dir, file)` is the engine's address of a file in the parts folder. */
    constructor(el, url) {
        this.el = el;
        this.url = url;
        this.files = new Map(); // chunk id -> its read file
        this.plain = new Map(); // texture name -> THREE.Texture
        this.plts = new Map(); // texture name -> ImageData
        this.coloured = new Map(); // name + colours -> THREE.Texture
        this.palettes = null;
        this.parts = new Map(); // part id -> THREE.Group
        const canvas = document.createElement('canvas');
        el.append(canvas);
        try {
            this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, preserveDrawingBuffer: true });
        } catch (err) {
            this.error = `This window has no WebGL, so the 3D view can't be drawn (${err?.message ?? err}). Portraits still work.`;
            return;
        }
        this.renderer.setPixelRatio(window.devicePixelRatio || 1);
        this.renderer.outputColorSpace = THREE.SRGBColorSpace;
        this.scene = new THREE.Scene();
        this.camera = new THREE.PerspectiveCamera(35, 1, 0.05, 200);
        this.camera.up.set(0, 0, 1);
        this.camera.position.set(0, -4.2, 1.6);
        this.controls = new OrbitControls(this.camera, canvas);
        this.controls.target.set(0, 0, 0.95);
        this.controls.update();
        this.controls.addEventListener('change', () => this.draw());
        this.renderer.setClearColor(0x2a2d36);
        this.root = new THREE.Group();
        // (A model faces north; turned to face south, towards the camera, as `scene` draws a creature by default.)
        this.root.rotation.z = Math.PI;
        this.scene.add(this.root);
        new ResizeObserver(() => this.resize()).observe(el);
        this.resize();
    }

    resize() {
        if (!this.renderer) return;
        const w = Math.max(1, this.el.clientWidth);
        const hgt = Math.max(1, this.el.clientHeight);
        this.renderer.setSize(w, hgt, false);
        this.camera.aspect = w / hgt;
        this.camera.updateProjectionMatrix();
        this.draw();
    }

    draw() {
        if (this.renderer) this.renderer.render(this.scene, this.camera);
    }

    /** The parts' particle fields. */
    fields() {
        return [...this.parts.values()].map(g => g.userData.particles).filter(f => f?.size);
    }

    /** Runs the particles, a frame at a time, while any part has some (a frame drawn only when the window shows it). */
    run() {
        if (this.running || !this.renderer) return;
        this.running = true;
        let last = performance.now();
        const tick = now => {
            const fields = this.fields();
            if (!fields.length || !this.el.isConnected) {
                this.running = false;
                return;
            }
            const dt = (now - last) / 1000;
            last = now;
            for (const f of fields) f.tick(dt, this.camera, this.root);
            this.draw();
            requestAnimationFrame(tick);
        };
        requestAnimationFrame(tick);
    }

    async file(name) {
        const res = await fetch(await this.url(this.dir, name));
        if (!res.ok) throw new Error(`${name}: ${res.status}`);
        return res.arrayBuffer();
    }

    async loadPalettes() {
        if (this.palettes) return;
        const p = {};
        for (const name of new Set(PALETTES)) {
            try {
                p[name] = await pixels(await this.url(this.dir, `palette/${name}.png`));
            } catch {
                // (A palette the game hasn't: that layer is drawn grey.)
            }
        }
        this.palettes = p;
    }

    async plainTexture(name) {
        if (!this.plain.has(name)) {
            const t = new THREE.CanvasTexture(await canvasOf(await this.url(this.dir, `tex/${name}.png`)));
            t.colorSpace = THREE.SRGBColorSpace;
            t.wrapS = t.wrapT = THREE.RepeatWrapping;
            this.plain.set(name, t);
        }
        return this.plain.get(name);
    }

    async pltTexture(name, colors) {
        const key = `${name}#${(colors ?? []).join(',')}`;
        if (!this.coloured.has(key)) {
            if (!this.plts.has(name)) this.plts.set(name, await pixels(await this.url(this.dir, `plt/${name}.png`)));
            const t = new THREE.Texture(colourPlt(this.plts.get(name), colors, this.palettes));
            t.colorSpace = THREE.SRGBColorSpace;
            t.wrapS = t.wrapT = THREE.RepeatWrapping;
            t.needsUpdate = true;
            this.coloured.set(key, t);
        }
        return this.coloured.get(key);
    }

    async material(mesh, colors) {
        const u = {
            map: { value: null },
            hasMap: { value: false },
            // (No texture: the diffuse alone gives the colour; a texture missing: grey.)
            color: { value: mesh.texture ? new THREE.Color(0.6, 0.6, 0.6) : new THREE.Color(1, 1, 1) },
            // (The material's diffuse scales the light, as the renderer's does; its gamma colour made linear.)
            diffuse: { value: new THREE.Color().setRGB(...(mesh.diffuse ?? [1, 1, 1]).map(c => c ** 2.2)) },
            opacity: { value: 1 },
            cutoff: { value: mesh.alpha ? 0.4 : 0 },
            sun: { value: SUN_TOWARD },
        };
        if (mesh.texture) {
            try {
                u.map.value = mesh.plt ? await this.pltTexture(mesh.texture, colors) : await this.plainTexture(mesh.texture);
                u.hasMap.value = true;
            } catch {
                // (A texture missing: grey.)
            }
        }
        const m = new THREE.ShaderMaterial({ uniforms: u, vertexShader: VERTEX, fragmentShader: FRAGMENT, side: THREE.DoubleSide });
        if (mesh.materialAlpha != null && mesh.materialAlpha < 1) {
            m.transparent = true;
            u.opacity.value = mesh.materialAlpha;
            m.depthWrite = false;
        }
        return m;
    }

    async partGroup(part) {
        if (!this.files.has(part.id)) this.files.set(part.id, readChunk(await this.file(`chunk/${part.id}`)));
        const { head, bin } = this.files.get(part.id);
        const group = new THREE.Group();
        group.name = part.model;
        for (const mesh of head.meshes) {
            if (!mesh.vertices || !mesh.indices) continue;
            const g = new THREE.BufferGeometry();
            g.setAttribute('position', new THREE.BufferAttribute(new Float32Array(bin, mesh.pos, mesh.vertices * 3), 3));
            g.setAttribute('normal', new THREE.BufferAttribute(new Float32Array(bin, mesh.nor, mesh.vertices * 3), 3));
            g.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(bin, mesh.uv, mesh.vertices * 2), 2));
            g.setIndex(new THREE.BufferAttribute(new Uint32Array(bin, mesh.idx, mesh.indices), 1));
            const m = new THREE.Mesh(g, await this.material(mesh, part.colors));
            m.userData.mesh = mesh;
            group.add(m);
        }
        group.userData = { id: part.id, colours: (part.colors ?? []).join(',') };
        if (head.emitters?.length) {
            const field = new ParticleField({ url: e => this.url(this.dir, `tex/${e.file}.png`), topRowFirst: true });
            await field.add(head.emitters);
            group.add(field.group);
            group.userData.particles = field;
        }
        return group;
    }

    /** Shows `look` from parts folder `dir`: parts already shown with the same file and colours are kept as they are. */
    async show(look, dir) {
        if (!this.renderer) return;
        this.dir = dir;
        await this.loadPalettes();
        const all = [look.base, ...look.parts];
        const wanted = new Set(all.map(p => `${p.id}|${(p.colors ?? []).join(',')}`));
        for (const [key, g] of this.parts) {
            if (!wanted.has(key)) {
                this.root.remove(g);
                g.userData.particles?.dispose();
                this.parts.delete(key);
            }
        }
        for (const p of all) {
            const key = `${p.id}|${(p.colors ?? []).join(',')}`;
            if (this.parts.has(key)) continue;
            const g = await this.partGroup(p);
            this.parts.set(key, g);
            this.root.add(g);
        }
        this.draw();
        this.run();
    }

    /** Recolours every coloured part at once: layer `layer` (0 to 9) takes colour `n`. */
    async recolour(look, layer, n) {
        for (const p of [look.base, ...look.parts]) if (p.colors) p.colors[layer] = n;
        await this.show(look, this.dir);
    }

    /** Frames the whole character. */
    frame() {
        if (!this.renderer) return;
        const box = this.bounds();
        if (!box) return;
        const [lo, hi] = box;
        const mid = new THREE.Vector3((lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, (lo[2] + hi[2]) / 2);
        const size = Math.max(hi[2] - lo[2], hi[0] - lo[0], 0.5);
        this.controls.target.copy(mid);
        this.camera.position.set(mid.x, mid.y - size * 1.7, mid.z + size * 0.25);
        this.controls.update();
        this.draw();
    }

    /** The box round what is shown, `[[x, y, z], [x, y, z]]` in game metres; null when nothing is. */
    bounds() {
        if (!this.root?.children.length) return null;
        // (The meshes only: the particles' buffers change every frame.)
        const b = new THREE.Box3();
        this.root.updateMatrixWorld();
        this.root.traverse(o => {
            if (o.userData.mesh) b.expandByObject(o);
        });
        if (b.isEmpty()) return null;
        return [b.min.toArray(), b.max.toArray()];
    }

    /** The camera's turn from the front, degrees counter-clockwise seen from above. */
    turn() {
        if (!this.camera) return 0;
        const d = this.camera.position.clone().sub(this.controls.target);
        return ((Math.atan2(d.y, d.x) * 180) / Math.PI + 90 + 360) % 360;
    }
}
