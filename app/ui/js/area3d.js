// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 5, an area in 3D (`#area3d/<resref>`): the area baked as `area-3d` bakes it (a job in the queue, with its stages and
// cancel), shown in the viewer (viewer3d.js): orbit, a walk on the walkable floor, the placeables and doors on and off, and a
// click on one that names its resref, tag and position. A door links to the area it leads to, as screen 3's door links do.

import { join } from './engine.js';
import { readFloor } from './floor.js';
import { copy, fill, h, toast } from './dom.js';

const STAGES = { scene: 'scene built', placements: 'objects placed', glb: 'textures and .glb made', written: 'files written' };

/** `rel` (a manifest's file name, `../` allowed) from folder `out`, as a folder and a file name with no `..` left. */
export function resolve(out, rel) {
    const parts = [];
    for (const p of join(out, rel).split(/[\\/]/)) {
        if (p === '..') parts.pop();
        else if (p !== '.') parts.push(p);
    }
    const file = parts.pop();
    return [parts.join('/') || '/', file];
}

/** A game point as the area screen shows one: metres to the centimetre. */
const point = (x, y, z) => [x, y, z].map(v => Number(v).toFixed(2)).join(', ');

export class Area3dScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.viewer = null;
        this.parts = { placeable: true, door: true };
        page.jobs.onArea(p => this.progress(p));
        page.engine.on('job-stage', e => {
            if (e.id !== this.jobId || this.manifest) return;
            this.say(`Baking… ${STAGES[e.stage.stage] ?? e.stage.stage} (${e.seconds.toFixed(1)} s)`);
        });
        page.jobs.onEnd(j => {
            if (j.id === this.jobId && j.state !== 'done' && !this.manifest) this.say(j.error ?? `the job ${j.state}`, true);
        });
    }

    show([resref]) {
        if (!this.page.module) {
            fill(this.el, h('p', { class: 'muted' }, 'Open a module first.'));
            return;
        }
        const a = this.page.area(resref) ?? this.page.area(this.resref) ?? this.page.module.areas[0];
        if (!a) {
            fill(this.el, h('p', { class: 'muted' }, 'The module has no areas.'));
            return;
        }
        if (a.resref !== this.resref || this.moduleShown !== this.page.module) {
            this.resref = a.resref;
            this.moduleShown = this.page.module;
            this.build(a);
            this.bake();
        }
    }

    say(text, error = false) {
        this.note.textContent = text;
        this.note.className = error ? 'error' : 'muted';
    }

    /** Bakes the area: a job of one area, as `nwn-bake area-3d` does it. */
    async bake() {
        this.manifest = null;
        this.say('Baking…');
        try {
            const job = await this.page.jobs.start({ kind: 'area3d', areas: [this.resref], request: {} });
            this.jobId = job.id;
            this.out = job.out;
            this.command.textContent = job.command;
        } catch (err) {
            this.say(String(err?.message ?? err), true);
        }
    }

    async progress(p) {
        if (p.id !== this.jobId) return;
        if (p.error) {
            this.say(p.error, true);
            return;
        }
        this.manifest = p.manifest;
        const baked = `${p.action} in ${p.seconds.total.toFixed(1)} s`;
        this.say(`${baked}; loading…`);
        try {
            await this.open(p.manifest);
            this.baked = baked;
            this.showStats();
        } catch (err) {
            this.say(`The 3D view didn't open: ${err?.message ?? err}`, true);
        }
    }

    /** Loads the baked area's files into the viewer. */
    async open(m) {
        const engine = this.page.engine;
        const at = async rel => engine.url(...resolve(this.out, rel));
        const textures = new Map();
        await Promise.all(m.textures.map(async t => textures.set(`${m.tex_uri}${t.file}`, await at(`${m.tex_uri}${t.file}`))));
        const [glb, floorBytes] = await Promise.all([
            engine.bytes(...resolve(this.out, m.glb.file)),
            m.floor ? engine.bytes(...resolve(this.out, m.floor.file)) : null,
        ]);
        const floor = floorBytes ? readFloor(floorBytes) : null;
        if (!this.viewer) {
            const { Viewer } = await import('./viewer3d.js');
            this.viewer = new Viewer(this.stage, {
                onPick: node => this.picked(node),
                onStats: () => this.showStats(),
                onMode: mode => {
                    for (const b of this.modes.children) b.setAttribute('aria-selected', String(b.dataset.mode === mode));
                    this.hint.textContent =
                        mode === 'walk'
                            ? 'Walk: W A S D or the arrows (Shift runs), drag to look. Click a placeable or a door.'
                            : 'Orbit: drag to turn, right-drag to pan, wheel to zoom. Click a placeable or a door.';
                },
            });
        }
        this.counts.textContent = `${m.counts.placeables} placeables, ${m.counts.doors} doors, ${m.counts.triangles_drawn.toLocaleString()} triangles`;
        this.doorList(m);
        await this.viewer.load({ glb, textures, floor, manifest: m });
        for (const [part, on] of Object.entries(this.parts)) this.viewer.setPart(part, on);
        this.cutChanged();
    }

    showStats() {
        const s = this.viewer?.stats;
        if (!s || !this.baked) return;
        // (Both: a draw's own time, and the time between frames, which the display's refresh caps at its rate.)
        this.say(
            `${this.baked}. Frames: ${s.draw.median.toFixed(1)} ms to draw (95 % under ${s.draw.p95.toFixed(1)}), ` +
                `${s.interval.median.toFixed(1)} ms apart, over ${s.frames}; ${s.calls} draw calls; the .glb parsed in ${s.parse.toFixed(2)} s`,
        );
    }

    /** The door of the module's info at the node's tag and position (within 1 m), with the area it leads to. */
    link(d) {
        const area = this.page.area(this.resref);
        return (area?.links ?? []).find(k => k.kind === 'door' && k.tag === d.tag && Math.hypot(k.at[0] - d.x, k.at[1] - d.y) < 1) ?? null;
    }

    /** Where door `d` (a manifest door or a node's extras) leads, as links: the area in 3D and its picture. */
    leadsTo(d) {
        const k = this.link(d);
        const to = k?.to_area ?? null;
        if (to === this.resref) return h('span', {}, 'Leads elsewhere in this area');
        if (to) {
            // Two areas can share a name (Chapter 1 has two "Beggar's Nest: Warehouse"): the resref tells them apart.
            const own = this.page.area(to)?.name;
            const name = own && own === this.page.area(this.resref)?.name ? `${own} (${to})` : (own ?? to);
            return h(
                'span',
                {},
                'Leads to ',
                h('a', { href: `#area3d/${encodeURIComponent(to)}` }, name),
                ' (',
                h('a', { href: `#area/${encodeURIComponent(to)}` }, 'picture'),
                ')',
            );
        }
        const tag = k?.linked_to ?? d.linked_to;
        return h('span', { class: 'muted' }, tag ? `Linked to ${tag}: no area has that tag` : 'Not a transition');
    }

    doorList(m) {
        fill(
            this.doors,
            m.doors.length
                ? h(
                      'ul',
                      { class: 'links' },
                      m.doors.map(d =>
                          h(
                              'li',
                              {},
                              d.node
                                  ? h(
                                        'button',
                                        { type: 'button', class: 'link', title: d.name, onclick: () => this.viewer?.selectNamed(d.node) },
                                        d.tag || '(no tag)',
                                    )
                                  : h('span', { title: d.name }, d.tag || '(no tag)'),
                              ' ',
                              this.leadsTo(d),
                          ),
                      ),
                  )
                : h('p', { class: 'muted' }, 'No doors.'),
        );
    }

    picked(node) {
        if (!node) {
            fill(this.info, h('p', { class: 'muted' }, 'Nothing selected: click a placeable or a door.'));
            return;
        }
        const u = node.userData;
        const door = u.part === 'door' ? this.manifest?.doors.find(d => d.node === node.name) : null;
        const at = point(u.x, u.y, u.z);
        const row = (k, v) => [h('dt', {}, k), h('dd', {}, v)];
        fill(
            this.info,
            h('h4', {}, door?.name ?? (u.part === 'door' ? 'Door' : 'Placeable')),
            h(
                'dl',
                { class: 'facts' },
                row('Resref', u.resref ? h('code', {}, u.resref) : h('span', { class: 'muted' }, '(none)')),
                row('Tag', u.tag ? h('code', {}, u.tag) : h('span', { class: 'muted' }, '(none)')),
                row('Model', h('code', {}, u.model ?? '')),
                row('Position', h('code', {}, at)),
                row('Bearing', `${((Number(u.bearing) * 180) / Math.PI).toFixed(1)}°`),
                u.part === 'door' ? row('Locked', u.locked ? 'yes' : 'no') : null,
            ),
            u.part === 'door' ? h('p', {}, this.leadsTo({ ...u, linked_to: door?.linked_to })) : null,
            h('button', { type: 'button', onclick: () => copy(at).then(() => toast(`Copied ${at}`)) }, 'Copy the position'),
        );
    }

    cutChanged() {
        if (!this.viewer) return;
        this.viewer.setCut(this.cutOn.checked ? Number(this.cutAt.value) : null);
    }

    build(a) {
        this.viewer?.dispose();
        this.viewer = null;
        this.baked = null;
        const toggle = (part, label) =>
            h(
                'label',
                {},
                h('input', {
                    type: 'checkbox',
                    checked: this.parts[part],
                    onchange: e => {
                        this.parts[part] = e.target.checked;
                        this.viewer?.setPart(part, e.target.checked);
                    },
                }),
                ` ${label}`,
            );
        const mode = (m, label) =>
            h(
                'button',
                {
                    type: 'button',
                    role: 'tab',
                    'data-mode': m,
                    'aria-selected': String(m === 'orbit'),
                    onclick: () => this.viewer?.setMode(m),
                },
                label,
            );
        this.modes = h('div', { class: 'tabs', role: 'tablist', 'aria-label': 'Camera' }, mode('orbit', 'Orbit'), mode('walk', 'Walk'));
        // (Interiors keep their ceilings in the .glb: the cut hides what is above it while orbiting.)
        const inside = a.kind !== 'surface';
        this.cutOn = h('input', { type: 'checkbox', checked: inside, onchange: () => this.cutChanged() });
        this.cutAt = h('input', {
            type: 'number',
            value: 2.5,
            min: -20,
            max: 60,
            step: 0.5,
            'aria-label': 'Cut height in metres',
            onchange: () => this.cutChanged(),
        });
        this.note = h('p', { class: 'muted', role: 'status' });
        this.hint = h('p', { class: 'muted hint' });
        this.counts = h('small', { class: 'muted' });
        this.command = h('code', { class: 'command' });
        this.stage = h('div', { class: 'viewport stage3d' });
        this.info = h('div', {});
        this.doors = h('div', {});
        this.picked(null);
        fill(
            this.el,
            h(
                'div',
                { class: 'toolbar' },
                h('h2', {}, a.name ?? a.resref),
                h('small', { class: 'muted' }, `${a.resref} · ${a.tileset} · ${a.tiles[0]}x${a.tiles[1]} · ${a.kind} · in 3D`),
                h('a', { class: 'button', href: `#area/${encodeURIComponent(a.resref)}` }, 'Picture'),
            ),
            h(
                'div',
                { class: 'toolbar controls3d' },
                this.modes,
                toggle('placeable', 'Placeables'),
                toggle('door', 'Doors'),
                h('label', {}, this.cutOn, ' Hide above ', this.cutAt, ' m'),
                h('button', { type: 'button', onclick: () => this.viewer?.setMode('orbit') || this.viewer?.frameAll() }, 'Whole area'),
                this.counts,
            ),
            h('div', { class: 'toolbar' }, this.note),
            h(
                'div',
                { class: 'area-body' },
                this.stage,
                h('div', { class: 'side' }, h('h4', {}, 'Selected'), this.info, h('h4', {}, 'Doors'), this.doors),
            ),
            this.hint,
            h(
                'p',
                {},
                'The same from the command line: ',
                this.command,
                ' ',
                h('button', { type: 'button', onclick: () => copy(this.command.textContent).then(() => toast('Copied')) }, 'Copy'),
            ),
        );
        this.hint.textContent = 'Orbit: drag to turn, right-drag to pan, wheel to zoom. Click a placeable or a door.';
    }
}

/** Screen 5 in the page's bar (screens.js). */
export const screen = { id: 'area3d', title: '3D', order: 50, create: (page, el) => new Area3dScreen(page, el) };
