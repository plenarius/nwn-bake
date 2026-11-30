// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 7, the scene composer: placeables, models, creatures, items and described characters on a ground plane, seen from
// above, moved by dragging, turned with the wheel (Shift: scaled); the camera, the picture's size, lines and axis markers. The
// page edits the spec `nwn-bake scene` reads (docs/scene.schema.json) and the app draws it with the same library, so a saved spec
// draws the same picture from a script. Templates lay the objects out (a lineup, two side by side, an item sheet, a chess
// board); a batch draws the spec once for each file of a folder or row of a CSV. Desktop only: the pictures need the GPU.

import { copy, fill, h, toast } from './dom.js';

const KINDS = ['placeable', 'model', 'creature', 'character', 'item'];
const VIEWS = ['', 'front', 'back', 'left', 'right'];
const RACES = ['human', 'elf', 'dwarf', 'halfling', 'gnome', 'halfelf', 'halforc'];

/** A new spec: the picture's defaults written out, so the fields show them. */
function blank() {
    return { width: 1024, height: 768, objects: [], camera: { yaw: -90, pitch: 30 }, background: '#1a1c24' };
}

const kindOf = o => KINDS.find(k => o[k] != null);
const round = v => Math.round(v * 1000) / 1000;

/** Sets `o[key]`, or leaves it out of the spec when `v` is undefined. */
function put(o, key, v) {
    if (v === undefined) delete o[key];
    else o[key] = v;
}

export class SceneScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.spec = blank();
        this.selected = -1;
        this.desktop = page.engine.side === 'desktop';
        page.engine.on('scene-batch', d => this.batchDone(d));
    }

    /** `#scene/<template>` starts from that template. */
    show(args = []) {
        if (!this.built) this.build();
        if (args[0] && TEMPLATES[args[0]] && this.template !== args[0]) this.apply(args[0]);
        this.paint();
    }

    /** Puts `object` (a spec object) on the ground beside what is there; `row` is its placeables index row, when one. */
    add(object, row) {
        if (!this.built) this.build();
        const right = this.spec.objects.reduce((x, o, i) => Math.max(x, o.position[0] + this.extent(o, i).w / 2), -Infinity);
        const w = row?.size?.[0] ?? 1;
        const at = Number.isFinite(right) ? round(right + 0.5 + w / 2) : 0;
        this.spec.objects.push({ ...object, position: [at, 0, 0], facing: 270 });
        this.selected = this.spec.objects.length - 1;
        this.changed();
        this.page.go('#scene');
        toast(`Added ${this.label(this.spec.objects.at(-1))} to the scene`);
    }

    /** The row of placeables.2da the assets screen listed, if it has. */
    row(n) {
        return this.page.screens.assets?.rows?.find(p => p.row === n) ?? null;
    }

    label(o) {
        const k = kindOf(o);
        if (k === 'placeable') return this.row(o.placeable)?.name ?? `Placeable ${o.placeable}`;
        if (k === 'character') return `Character (${o.character.race ?? 'human'}, ${o.character.gender ?? 'male'})`;
        if (k === 'creature' || k === 'item') return String(o[k]).split(/[\\/]/).pop();
        return `Model ${o.model}`;
    }

    /** An object's ground footprint for the plan, in metres: its row's box for a placeable, else a person's or an item's. */
    extent(o) {
        const s = o.scale ?? 1;
        const k = kindOf(o);
        const b = k === 'placeable' ? this.row(o.placeable)?.bounds : null;
        if (b) return { x0: b[0][0] * s, y0: b[0][1] * s, x1: b[1][0] * s, y1: b[1][1] * s, w: (b[1][0] - b[0][0]) * s };
        const r = (k === 'item' ? 0.3 : 0.4) * s;
        return { x0: -r, y0: -r, x1: r, y1: r, w: 2 * r, round: k !== 'model' };
    }

    build() {
        this.built = true;
        const templates = h(
            'select',
            {
                'aria-label': 'Template',
                onchange: () => {
                    if (templates.value) this.apply(templates.value);
                    templates.value = '';
                },
            },
            h('option', { value: '' }, 'Lay out as…'),
            Object.entries(TEMPLATES).map(([k, t]) => h('option', { value: k }, t.name)),
        );
        this.drawButton = h('button', { type: 'button', class: 'primary', onclick: () => this.draw() }, 'Draw');
        this.status = h('span', { class: 'muted', role: 'status' });
        const tools = h(
            'div',
            { class: 'toolbar' },
            h('h2', {}, 'Scene'),
            templates,
            h('button', { type: 'button', onclick: () => this.open() }, 'Open spec…'),
            h('button', { type: 'button', onclick: () => this.save() }, 'Save spec…'),
            h('button', { type: 'button', onclick: () => this.clear() }, 'Clear'),
            this.drawButton,
            this.status,
        );
        this.list = h('ol', { class: 'objects' });
        this.props = h('div', { class: 'props' });
        this.cameraForm = h('div', { class: 'props' });
        this.json = h('textarea', { class: 'spec-json', spellcheck: 'false', 'aria-label': 'The spec as JSON', rows: 12 });
        this.batchPanel = this.buildBatch();
        const left = h(
            'div',
            { class: 'scene-left' },
            h('h4', {}, 'Objects'),
            this.list,
            this.adders(),
            this.props,
            h('h4', {}, 'Camera and picture'),
            this.cameraForm,
            h(
                'details',
                {},
                h('summary', {}, 'The spec as JSON'),
                this.json,
                h('div', { class: 'buttons' }, h('button', { type: 'button', onclick: () => this.fromJson() }, 'Use this JSON')),
            ),
            h('details', {}, h('summary', {}, 'Batch: a picture a file or a row'), this.batchPanel),
        );
        this.canvas = h('canvas', { class: 'plan', 'aria-label': 'The ground seen from above: drag an object to move it' });
        this.picture = h('div', { class: 'scene-picture' }, h('p', { class: 'muted' }, 'Draw to see the picture.'));
        this.command = h('p', { class: 'command-line' });
        const body = h(
            'div',
            { class: 'scene-body' },
            left,
            h(
                'div',
                { class: 'scene-plan' },
                this.canvas,
                h('small', { class: 'muted' }, 'Drag to move; wheel to turn 15°; Shift and wheel to scale. 1 m squares, x east, y north.'),
            ),
            h('div', { class: 'scene-out' }, this.picture, this.command),
        );
        const note = this.desktop
            ? null
            : h(
                  'p',
                  { class: 'note' },
                  'Scenes are drawn on the GPU: the desktop app draws them. Here the spec can be edited and saved as JSON.',
              );
        fill(this.el, tools, note, body);
        this.plan();
        new ResizeObserver(() => this.paint()).observe(this.canvas);
        this.changed();
    }

    adders() {
        const row = h('input', { type: 'number', min: 0, value: 0, 'aria-label': 'placeables.2da row' });
        const model = h('input', { type: 'text', placeholder: 'resref', size: 10, 'aria-label': 'Model resref' });
        const race = h(
            'select',
            { 'aria-label': 'Race' },
            RACES.map(r => h('option', { value: r }, r)),
        );
        const gender = h(
            'select',
            { 'aria-label': 'Gender' },
            ['male', 'female'].map(g => h('option', { value: g }, g)),
        );
        const file = async kind => {
            const p = await this.page.engine.objects('scene_pick', {
                what: 'blueprint',
                title: kind === 'item' ? 'An item blueprint' : 'A creature or character',
            });
            if (p) this.add({ [kind]: p });
        };
        return h(
            'div',
            { class: 'adders' },
            h(
                'label',
                {},
                'Placeable row ',
                row,
                h(
                    'button',
                    { type: 'button', onclick: () => this.add({ placeable: Number(row.value) }, this.row(Number(row.value))) },
                    'Add',
                ),
            ),
            h(
                'label',
                {},
                'Model ',
                model,
                h(
                    'button',
                    { type: 'button', onclick: () => model.value.trim() && this.add({ model: model.value.trim().toLowerCase() }) },
                    'Add',
                ),
            ),
            h(
                'label',
                {},
                'Character ',
                race,
                gender,
                h('button', { type: 'button', onclick: () => this.add({ character: { race: race.value, gender: gender.value } }) }, 'Add'),
            ),
            h(
                'div',
                { class: 'buttons' },
                h('button', { type: 'button', onclick: () => file('creature') }, 'Creature file…'),
                h('button', { type: 'button', onclick: () => file('item') }, 'Item file…'),
            ),
        );
    }

    /** The field that says what an object is: a row, a resref or a file. A batch's word (`{row}`, `{file}`) may stand there. */
    what(o) {
        const k = kindOf(o);
        if (k === 'character') return null;
        const label = { placeable: 'Row ', model: 'Resref ', creature: 'File ', item: 'File ' }[k];
        return h(
            'label',
            {},
            label,
            h('input', {
                type: 'text',
                size: k === 'placeable' || k === 'model' ? 10 : 28,
                value: o[k],
                'aria-label': label.trim(),
                onchange: e => {
                    const v = e.target.value.trim();
                    o[k] = k === 'placeable' && /^\d+$/.test(v) ? Number(v) : v;
                    this.changed();
                },
            }),
        );
    }

    /** Fields for the selected object and for the camera, from the spec. */
    forms() {
        const o = this.spec.objects[this.selected];
        const num = (get, set, attrs = {}) =>
            h('input', {
                type: 'number',
                step: attrs.step ?? 0.1,
                value: get(),
                ...attrs,
                onchange: e => {
                    const v = e.target.value === '' ? null : Number(e.target.value);
                    set(v);
                    this.changed();
                },
            });
        if (!o)
            fill(
                this.props,
                h(
                    'p',
                    { class: 'muted' },
                    this.spec.objects.length ? 'Choose an object to change it.' : 'Add an object, or lay out a template.',
                ),
            );
        else {
            const pos = i =>
                num(
                    () => o.position[i],
                    v => (o.position[i] = v ?? 0),
                    { 'aria-label': 'xyz'[i] },
                );
            fill(
                this.props,
                h('h4', {}, this.label(o)),
                this.what(o),
                h('label', {}, 'Position (m), x y z', h('span', { class: 'xyz' }, pos(0), pos(1), pos(2))),
                h(
                    'label',
                    {},
                    'Facing (°) ',
                    num(
                        () => o.facing ?? 270,
                        v => (o.facing = v ?? 270),
                        { step: 15 },
                    ),
                ),
                h(
                    'label',
                    {},
                    'Scale ',
                    num(
                        () => o.scale ?? 1,
                        v => put(o, 'scale', v == null || v === 1 ? undefined : v),
                        { step: 0.1, min: 0.01 },
                    ),
                ),
                h(
                    'label',
                    {},
                    'Animation ',
                    h('input', {
                        type: 'text',
                        size: 10,
                        value: o.anim ?? '',
                        placeholder: 'idle',
                        onchange: e => {
                            if (e.target.value.trim()) o.anim = e.target.value.trim();
                            else delete o.anim;
                            this.changed();
                        },
                    }),
                ),
                h('div', { class: 'buttons' }, h('button', { type: 'button', onclick: () => this.remove(this.selected) }, 'Remove')),
            );
        }
        const c = this.spec.camera;
        const view = h(
            'select',
            {
                'aria-label': 'Side',
                onchange: () => {
                    if (view.value) c.view = view.value;
                    else delete c.view;
                    this.changed();
                },
            },
            VIEWS.map(v => h('option', { value: v, selected: (c.view ?? '') === v }, v ? `At the first object's ${v}` : 'Free (by yaw)')),
        );
        const opt = (key, step) =>
            num(
                () => c[key] ?? '',
                v => put(c, key, v ?? undefined),
                { step, placeholder: 'auto' },
            );
        const check = (label, get, set) =>
            h(
                'label',
                {},
                h('input', {
                    type: 'checkbox',
                    checked: get(),
                    onchange: e => {
                        set(e.target.checked);
                        this.changed();
                    },
                }),
                ` ${label}`,
            );
        fill(
            this.cameraForm,
            h('label', {}, 'Side ', view),
            h(
                'label',
                {},
                'Yaw ',
                num(
                    () => c.yaw ?? -90,
                    v => (c.yaw = v ?? -90),
                    { step: 15, disabled: !!c.view },
                ),
                ' pitch ',
                num(
                    () => c.pitch ?? 30,
                    v => (c.pitch = v ?? 30),
                    { step: 5, min: -89.9, max: 89.9 },
                ),
            ),
            h('label', {}, 'Distance ', opt('distance', 0.5), c.orthographic ? [' px/m ', opt('scale', 1)] : [' fov ', opt('fov', 5)]),
            check(
                'Orthographic',
                () => !!c.orthographic,
                v => put(c, 'orthographic', v || undefined),
            ),
            h(
                'label',
                {},
                'Picture ',
                num(
                    () => this.spec.width,
                    v => (this.spec.width = v ?? 1024),
                    { step: 16, min: 16, max: 8192 },
                ),
                ' × ',
                num(
                    () => this.spec.height,
                    v => (this.spec.height = v ?? 768),
                    { step: 16, min: 16, max: 8192 },
                ),
            ),
            h(
                'label',
                {},
                'Background ',
                h('input', {
                    type: 'text',
                    size: 11,
                    value: this.spec.background ?? '',
                    placeholder: '#1a1c24',
                    onchange: e => {
                        if (e.target.value.trim()) this.spec.background = e.target.value.trim();
                        else delete this.spec.background;
                        this.changed();
                    },
                }),
            ),
            check(
                'Shadows',
                () => !!this.spec.shadows,
                v => put(this.spec, 'shadows', v || undefined),
            ),
            check(
                'Axis marker at the origin',
                () => !!this.spec.axes?.length,
                v => put(this.spec, 'axes', v ? [{ at: [0, 0, 0], length: 1 }] : undefined),
            ),
            check(
                'Lines (one under the objects when ticked)',
                () => !!this.spec.lines?.length,
                v => {
                    if (!v) return delete this.spec.lines;
                    const xs = this.spec.objects.map(o => o.position[0]);
                    const [a, b] = xs.length ? [Math.min(...xs) - 1, Math.max(...xs) + 1] : [-2, 2];
                    this.spec.lines = [{ from: [a, -0.6, 0], to: [b, -0.6, 0], colour: '#ffcc00' }];
                },
            ),
            check(
                'Turntable (36 frames, an animated WebP)',
                () => !!this.spec.turntable,
                v => put(this.spec, 'turntable', v ? { frames: 36, delay: 80 } : undefined),
            ),
        );
    }

    changed() {
        this.json.value = JSON.stringify(this.spec, null, 2);
        fill(
            this.list,
            this.spec.objects.map((o, i) =>
                h(
                    'li',
                    {},
                    h(
                        'button',
                        {
                            type: 'button',
                            class: `link${i === this.selected ? ' on' : ''}`,
                            onclick: () => {
                                this.selected = i;
                                this.changed();
                            },
                        },
                        this.label(o),
                    ),
                ),
            ),
        );
        this.forms();
        this.paint();
    }

    remove(i) {
        this.spec.objects.splice(i, 1);
        this.selected = -1;
        this.changed();
    }

    clear() {
        this.spec = blank();
        this.selected = -1;
        this.template = null;
        this.changed();
    }

    fromJson() {
        try {
            const s = JSON.parse(this.json.value);
            if (!Array.isArray(s.objects)) throw new Error('a spec has a list of objects');
            for (const o of s.objects) o.position ??= [0, 0, 0];
            s.camera ??= {};
            this.spec = s;
            this.selected = -1;
            this.changed();
        } catch (err) {
            toast(`Not a spec: ${err.message}`);
        }
    }

    /** Lays the objects out as template `k`: the ones there, or its own when there are none. */
    async apply(k) {
        this.template = k;
        if (!this.page.screens.assets?.rows && this.desktop) await this.page.screens.assets?.load?.();
        TEMPLATES[k].lay(this);
        this.selected = -1;
        this.changed();
    }

    /** The first `n` placeables the game has a model of, larger than a hand: a template's own objects. */
    some(n) {
        const rows = (this.page.screens.assets?.rows ?? []).filter(p => !p.missing && p.size && p.size[2] > 0.5 && p.size[0] < 3);
        return rows.length >= n
            ? rows.slice(0, n).map(p => ({ placeable: p.row }))
            : Array.from({ length: n }, (_, i) => ({ placeable: i }));
    }

    text() {
        return JSON.stringify(this.spec, null, 2);
    }

    async draw() {
        if (!this.desktop) return toast('Scenes are drawn in the desktop app.');
        this.drawButton.disabled = true;
        fill(this.status, 'Drawing…');
        try {
            const r = await this.page.engine.objects('scene_draw', { text: this.text() });
            const img = h('img', { alt: 'The scene as drawn', src: await this.page.engine.url('', r.file) });
            const missing = r.drawn.objects.flatMap((o, i) => o.missing_models.map(m => `object ${i}: ${m}`));
            fill(this.picture, img, missing.length ? h('p', { class: 'error' }, `Missing: ${missing.join('; ')}`) : null);
            fill(
                this.status,
                `${r.drawn.width} × ${r.drawn.height}, ${r.drawn.objects.length} objects, drawn in ${r.seconds.toFixed(2)} s`,
            );
            this.last = r;
            fill(
                this.command,
                h('code', {}, r.command),
                ' ',
                h('button', { type: 'button', class: 'link', onclick: () => copy(r.command).then(() => toast('Copied')) }, 'Copy'),
            );
        } catch (err) {
            fill(this.status, h('span', { class: 'error' }, String(err?.message ?? err)));
        } finally {
            this.drawButton.disabled = false;
        }
    }

    async save() {
        const text = this.text();
        if (!this.desktop) {
            const a = h('a', { href: URL.createObjectURL(new Blob([text], { type: 'application/json' })), download: 'scene.json' });
            a.click();
            return;
        }
        const path = await this.page.engine.objects('scene_pick', { what: 'save', title: 'Save the scene spec' });
        if (!path) return;
        try {
            await this.page.engine.objects('scene_save', { path, text });
            toast(`Saved ${path}`);
        } catch (err) {
            toast(String(err?.message ?? err));
        }
    }

    async open() {
        try {
            const path = await this.page.engine.objects('scene_pick', { what: 'spec', title: 'Open a scene spec' });
            if (!path) return;
            this.json.value = await this.page.engine.objects('scene_load', { path });
            this.fromJson();
        } catch (err) {
            toast(String(err?.message ?? err));
        }
    }

    buildBatch() {
        const from = h('input', { type: 'text', class: 'path', placeholder: 'A folder or a .csv', 'aria-label': 'Batch source' });
        const out = h('input', { type: 'text', class: 'path', placeholder: 'The folder to write to', 'aria-label': 'Batch output folder' });
        const pick = (input, what, title) =>
            h(
                'button',
                {
                    type: 'button',
                    onclick: async () => {
                        const p = await this.page.engine.objects('scene_pick', { what, title });
                        if (p) input.value = p;
                    },
                },
                what === 'csv' ? 'CSV…' : 'Folder…',
            );
        this.batchProgress = h('progress', { max: 1, value: 0, hidden: true });
        this.batchList = h('ol', { class: 'batch' });
        this.batchStatus = h('p', { class: 'muted' });
        this.batchButton = h(
            'button',
            {
                type: 'button',
                onclick: async () => {
                    if (this.batchRun) {
                        await this.page.engine.objects('scene_batch_cancel');
                        this.batchRun = null;
                        this.batchButton.textContent = 'Start';
                        return;
                    }
                    try {
                        const r = await this.page.engine.objects('scene_batch', { text: this.text(), from: from.value, out: out.value });
                        this.batchRun = r.run;
                        this.batchButton.textContent = 'Stop';
                        this.batchProgress.hidden = false;
                        this.batchProgress.max = r.total;
                        this.batchProgress.value = 0;
                        fill(this.batchList);
                        fill(this.batchStatus, h('code', {}, r.command), ` for each of ${r.total}`);
                    } catch (err) {
                        fill(this.batchStatus, h('span', { class: 'error' }, String(err?.message ?? err)));
                    }
                },
            },
            'Start',
        );
        return h(
            'div',
            { class: 'props' },
            h(
                'p',
                { class: 'muted' },
                'The spec drawn once for each: {name} and {file} for a folder’s files, {column} for a CSV’s columns, in an object’s Row or File field or in the JSON ("placeable": "{row}").',
            ),
            h('label', {}, 'From ', from, pick(from, 'folder', 'A folder of files'), pick(from, 'csv', 'A table')),
            h('label', {}, 'To ', out, pick(out, 'folder', 'The folder to write to')),
            h('div', { class: 'buttons' }, this.batchButton, this.batchProgress),
            this.batchStatus,
            this.batchList,
        );
    }

    batchDone(d) {
        if (d.run !== this.batchRun) return;
        this.batchProgress.value = d.done;
        this.batchList.append(
            h('li', { class: d.error ? 'error' : '' }, d.error ? `${d.name}: ${d.error}` : `${d.name} (${d.seconds.toFixed(2)} s)`),
        );
        if (d.preview) {
            this.page.engine
                .url('', d.preview)
                .then(u =>
                    fill(
                        this.picture,
                        h('img', { alt: d.name, src: u }),
                        h('p', { class: 'muted' }, `Batch: ${d.name}, ${d.done} of ${d.total}`),
                    ),
                );
        }
        if (d.done === d.total) {
            this.batchRun = null;
            this.batchButton.textContent = 'Start';
            toast(`Batch done: ${d.total} pictures`);
        }
    }

    // The plan: the ground from above, a metre a square, the camera's side shown by an arrow.

    plan() {
        let drag = null;
        const at = e => {
            const r = this.canvas.getBoundingClientRect();
            const { cx, cy, k } = this.view;
            return [(e.clientX - r.left - cx) / k, -(e.clientY - r.top - cy) / k];
        };
        this.canvas.addEventListener('pointerdown', e => {
            const [x, y] = at(e);
            const i = this.hit(x, y);
            this.selected = i;
            if (i >= 0) {
                drag = { i, dx: this.spec.objects[i].position[0] - x, dy: this.spec.objects[i].position[1] - y };
                this.canvas.setPointerCapture(e.pointerId);
            }
            this.changed();
        });
        this.canvas.addEventListener('pointermove', e => {
            if (!drag) return;
            const [x, y] = at(e);
            const snap = v => (e.altKey ? round(v) : Math.round(v * 4) / 4);
            const o = this.spec.objects[drag.i];
            o.position[0] = snap(x + drag.dx);
            o.position[1] = snap(y + drag.dy);
            this.paint(true);
        });
        this.canvas.addEventListener('pointerup', () => {
            if (drag) this.changed();
            drag = null;
        });
        this.canvas.addEventListener(
            'wheel',
            e => {
                const o = this.spec.objects[this.selected];
                if (!o) return;
                e.preventDefault();
                const d = Math.sign(e.deltaY);
                if (e.shiftKey) o.scale = round(Math.max(0.05, (o.scale ?? 1) * (d > 0 ? 1 / 1.1 : 1.1)));
                else o.facing = ((((o.facing ?? 270) - 15 * d) % 360) + 360) % 360;
                this.changed();
            },
            { passive: false },
        );
    }

    hit(x, y) {
        for (let i = this.spec.objects.length - 1; i >= 0; i--) {
            const o = this.spec.objects[i];
            const e = this.extent(o);
            const r = Math.max(0.3, Math.hypot(e.x1 - e.x0, e.y1 - e.y0) / 2);
            if (Math.hypot(x - o.position[0], y - o.position[1]) <= r) return i;
        }
        return -1;
    }

    paint(moving = false) {
        const c = this.canvas;
        if (!c?.isConnected || c.clientWidth === 0) return;
        const dpr = window.devicePixelRatio || 1;
        c.width = Math.round(c.clientWidth * dpr);
        c.height = Math.round(c.clientHeight * dpr);
        const g = c.getContext('2d');
        g.setTransform(dpr, 0, 0, dpr, 0, 0);
        const W = c.clientWidth;
        const H = c.clientHeight;
        const css = getComputedStyle(this.el);
        const col = n => css.getPropertyValue(n).trim();
        // (The view keeps still while dragging, so the object stays under the pointer.)
        if (!moving || !this.view) {
            let [x0, y0, x1, y1] = [-3, -3, 3, 3];
            for (const o of this.spec.objects) {
                const e = this.extent(o);
                const r = Math.hypot(e.x1 - e.x0, e.y1 - e.y0) / 2 + 1;
                x0 = Math.min(x0, o.position[0] - r);
                x1 = Math.max(x1, o.position[0] + r);
                y0 = Math.min(y0, o.position[1] - r);
                y1 = Math.max(y1, o.position[1] + r);
            }
            for (const l of this.spec.lines ?? []) {
                x0 = Math.min(x0, l.from[0], l.to[0]);
                x1 = Math.max(x1, l.from[0], l.to[0]);
                y0 = Math.min(y0, l.from[1], l.to[1]);
                y1 = Math.max(y1, l.from[1], l.to[1]);
            }
            const k = Math.min((W - 60) / (x1 - x0), (H - 60) / (y1 - y0));
            this.view = { k, cx: W / 2 - ((x0 + x1) / 2) * k, cy: H / 2 + ((y0 + y1) / 2) * k };
        }
        const { k, cx, cy } = this.view;
        const px = (x, y) => [cx + x * k, cy - y * k];
        g.fillStyle = col('--panel');
        g.fillRect(0, 0, W, H);
        g.strokeStyle = col('--line');
        g.lineWidth = 1;
        g.beginPath();
        for (let x = Math.floor(-cx / k); x <= (W - cx) / k; x++) {
            g.moveTo(cx + x * k + 0.5, 0);
            g.lineTo(cx + x * k + 0.5, H);
        }
        for (let y = Math.floor((cy - H) / k); y <= cy / k; y++) {
            g.moveTo(0, cy - y * k + 0.5);
            g.lineTo(W, cy - y * k + 0.5);
        }
        g.stroke();
        // The origin's axes, east red and north green, as the picture's markers.
        g.lineWidth = 2;
        for (const [dx, dy, s] of [
            [1, 0, '#d33'],
            [0, 1, '#3a3'],
        ]) {
            g.strokeStyle = s;
            g.beginPath();
            g.moveTo(...px(0, 0));
            g.lineTo(...px(dx, dy));
            g.stroke();
        }
        for (const l of this.spec.lines ?? []) {
            g.strokeStyle = (l.colour ?? '#ffffff').slice(0, 7);
            g.beginPath();
            g.moveTo(...px(l.from[0], l.from[1]));
            g.lineTo(...px(l.to[0], l.to[1]));
            g.stroke();
        }
        g.font = '12px system-ui, sans-serif';
        this.spec.objects.forEach((o, i) => {
            const e = this.extent(o);
            const turn = (((o.facing ?? 270) - 90) * Math.PI) / 180;
            const [ox, oy] = px(o.position[0], o.position[1]);
            g.save();
            g.translate(ox, oy);
            g.rotate(-turn);
            g.fillStyle = i === this.selected ? col('--accent') : col('--muted');
            g.globalAlpha = 0.35;
            g.strokeStyle = i === this.selected ? col('--accent') : col('--text');
            g.beginPath();
            if (e.round) g.arc(0, 0, ((e.x1 - e.x0) / 2) * k, 0, 2 * Math.PI);
            else g.rect(e.x0 * k, -e.y1 * k, (e.x1 - e.x0) * k, (e.y1 - e.y0) * k);
            g.fill();
            g.globalAlpha = 1;
            g.stroke();
            // Its front: the game's models face north unturned.
            g.beginPath();
            g.moveTo(0, 0);
            g.lineTo(0, -Math.max(12, e.y1 * k + 6));
            g.stroke();
            g.restore();
            g.fillStyle = col('--text');
            g.fillText(`${i + 1}`, ox + 4, oy + 14);
        });
        // The camera: an arrow from its side toward the middle.
        const cam = this.spec.camera ?? {};
        let yaw = cam.yaw ?? -90;
        const first = this.spec.objects[0];
        if (cam.view && first) yaw = (first.facing ?? 270) + { front: 0, back: 180, left: 90, right: -90, side: -90 }[cam.view];
        const a = (yaw * Math.PI) / 180;
        const r = Math.min(W, H) / 2 - 18;
        const [mx, my] = [W / 2 + Math.cos(a) * r, H / 2 - Math.sin(a) * r];
        g.strokeStyle = col('--mark');
        g.fillStyle = col('--mark');
        g.lineWidth = 3;
        g.beginPath();
        g.moveTo(mx, my);
        g.lineTo(mx - Math.cos(a) * 30, my + Math.sin(a) * 30);
        g.stroke();
        g.beginPath();
        g.arc(mx, my, 6, 0, 2 * Math.PI);
        g.fill();
        g.fillStyle = col('--muted');
        g.fillText(`camera${cam.orthographic ? ', orthographic' : ''}, pitch ${cam.pitch ?? 30}°`, 8, H - 8);
    }
}

/** Places `objs` in a row along x, `gap` metres apart edge to edge, centred on the origin. */
function row(s, objs, gap) {
    let x = 0;
    const placed = objs.map(o => {
        const e = s.extent(o);
        const at = x - e.x0;
        x = at + e.x1 + gap;
        return { ...o, position: [at, 0, o.position?.[2] ?? 0], facing: o.facing ?? 270 };
    });
    const mid = (x - gap) / 2;
    for (const o of placed) o.position[0] = round(o.position[0] - mid);
    return placed;
}

const TEMPLATES = {
    lineup: {
        name: 'A lineup',
        lay(s) {
            const objs = s.spec.objects.length ? s.spec.objects : [...s.some(3), { character: { race: 'human', gender: 'female' } }];
            s.spec.objects = row(s, objs, 0.6);
            s.spec.camera = { yaw: -90, pitch: 15 };
            s.spec.width = 1200;
            s.spec.height = 600;
        },
    },
    pair: {
        name: 'Two side by side',
        lay(s) {
            const objs = s.spec.objects.length >= 2 ? s.spec.objects.slice(0, 2) : s.some(2);
            s.spec.objects = row(s, objs, 1);
            s.spec.camera = { yaw: -90, pitch: 20, orthographic: true };
            s.spec.width = 1024;
            s.spec.height = 640;
        },
    },
    sheet: {
        name: 'An item sheet',
        lay(s) {
            const objs = s.spec.objects.length ? s.spec.objects : s.some(6);
            const cols = Math.ceil(Math.sqrt(objs.length));
            const step = Math.max(1, ...objs.map(o => s.extent(o).w)) + 0.4;
            s.spec.objects = objs.map((o, i) => ({
                ...o,
                position: [
                    round(((i % cols) - (cols - 1) / 2) * step),
                    round(-(Math.floor(i / cols) - (Math.ceil(objs.length / cols) - 1) / 2) * step),
                    0,
                ],
                facing: 270,
            }));
            s.spec.camera = { yaw: -90, pitch: 89.9, orthographic: true };
            s.spec.width = 1024;
            s.spec.height = 1024;
        },
    },
    chess: {
        name: 'A chess board',
        lay(s) {
            const lines = [];
            for (let i = 0; i <= 8; i++) {
                lines.push({ from: [-4, i - 4, 0], to: [4, i - 4, 0], colour: '#d8c8a0' });
                lines.push({ from: [i - 4, -4, 0], to: [i - 4, 4, 0], colour: '#d8c8a0' });
            }
            const objs = s.spec.objects.length ? s.spec.objects : s.some(4);
            // (The pieces stand on the first rank from a1, then the second; a square is a metre.)
            // (A piece wider than 0.8 m is scaled down to fit its square.)
            s.spec.objects = objs.slice(0, 32).map((o, i) => {
                const fit = Math.min(1, 0.8 / Math.max(0.01, s.extent({ ...o, scale: 1 }).w));
                const piece = { ...o, position: [-3.5 + (i % 8), -3.5 + Math.floor(i / 8), 0], facing: 90 };
                if (fit < 1) piece.scale = round(fit);
                else delete piece.scale;
                return piece;
            });
            s.spec.lines = lines;
            s.spec.camera = { yaw: -90, pitch: 50 };
            s.spec.width = 1024;
            s.spec.height = 1024;
        },
    },
};

/** Screen 7 in the page's bar (screens.js). It calls the engine through the assets screen's `objects(what, args)`. */
export const screen = { id: 'scene', title: 'Scene', order: 70, styles: ['objects.css'], create: (page, el) => new SceneScreen(page, el) };
