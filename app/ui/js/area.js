// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 3, an area: its picture from the four corners and the top, zoomable; the look's settings; the game point under the
// pointer, read through the view's `matrix` and the height from its depth picture (a click copies "X, Y, Z"); and the area's
// transitions as links to the areas they lead to.

import { decode, heightAt } from './depth.js';
import { copy, fill, h, toast } from './dom.js';
import { shown, toGame, toPixel } from './point.js';

const VIEWS = ['sw', 'se', 'ne', 'nw', 'top'];

/** The look's settings as the form starts them: `area-iso`'s defaults. */
export const DEFAULT_LOOK = {
    scale: 8,
    light: 'day',
    shadows: true,
    roof: 'auto',
    roofMetres: 2,
    exposure: 'auto',
    sun: '',
    shadowLength: 1,
};

/** The request (`serve`'s `area_iso` fields) for look `l`. */
export function areaRequest(l) {
    const roof = l.roof === 'metres' ? Number(l.roofMetres) : l.roof === 'ground' ? `ground:${Number(l.roofMetres)}` : l.roof;
    const look = {};
    if (l.sun) look.sun = l.sun === 'game' ? 'game' : l.sun.split(',').map(Number);
    if (Number(l.shadowLength) !== 1) look.shadow_length = Number(l.shadowLength);
    const r = { views: VIEWS, depth: true, scale: Number(l.scale), light: l.light, shadows: !!l.shadows, roof, exposure: l.exposure };
    if (Object.keys(look).length) r.look = look;
    return r;
}

export class AreaScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.look = { ...DEFAULT_LOOK };
        this.view = 'sw';
        this.zoom = 1;
        this.pan = [0, 0];
        this.depths = new Map();
        page.jobs.onArea(p => this.progress(p));
        // (Each stage of the area as the library reports it: the scene, then each view, then the files.)
        page.engine.on('job-stage', e => {
            if (e.id !== this.jobId || this.manifest) return;
            const what =
                e.stage.stage === 'view' ? `view ${e.stage.view} drawn` : e.stage.stage === 'scene' ? 'scene built' : 'files written';
            this.say(`Drawing… ${what} (${e.seconds.toFixed(1)} s)`);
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
        if (a.resref !== this.resref || !this.built) {
            this.resref = a.resref;
            this.build(a);
            this.draw();
        }
    }

    say(text, error = false) {
        this.note.textContent = text;
        this.note.className = error ? 'error' : 'muted';
    }

    /** Draws the area with the look's settings: a job of one area, every view, with depth pictures. */
    async draw() {
        this.manifest = null;
        this.depths.clear();
        this.say('Drawing…');
        try {
            const job = await this.page.jobs.start({ kind: 'area', areas: [this.resref], request: areaRequest(this.look) });
            this.jobId = job.id;
            this.out = job.out;
            this.command.textContent = job.command;
        } catch (err) {
            this.say(String(err?.message ?? err), true);
        }
    }

    progress(p) {
        if (p.id !== this.jobId) return;
        if (p.error) {
            this.say(p.error, true);
            return;
        }
        this.manifest = p.manifest;
        const s = p.seconds;
        this.say(`${p.action}: scene ${s.scene.toFixed(1)} s, drawing ${s.render.toFixed(1)} s (all views added up)`);
        this.showView();
    }

    build(a) {
        this.built = true;
        this.view = 'sw';
        const l = this.look;
        const field = (label, input) => h('label', {}, label, ' ', input);
        const num = (key, attrs) =>
            h('input', {
                type: 'number',
                value: l[key],
                ...attrs,
                onchange: e => {
                    l[key] = e.target.value;
                },
            });
        const select = (key, options) =>
            h(
                'select',
                {
                    onchange: e => {
                        l[key] = e.target.value;
                    },
                },
                options.map(([v, t]) => h('option', { value: v, selected: String(l[key]) === v }, t)),
            );
        const shadows = h('input', {
            type: 'checkbox',
            checked: l.shadows,
            onchange: e => {
                l.shadows = e.target.checked;
            },
        });
        const sun = h('input', {
            type: 'text',
            size: 12,
            value: l.sun,
            placeholder: 'game or X,Y,Z',
            onchange: e => {
                l.sun = e.target.value.trim();
            },
        });
        const form = h(
            'form',
            {
                class: 'look',
                onsubmit: e => {
                    e.preventDefault();
                    this.draw();
                },
            },
            field('Scale (pixels a metre)', num('scale', { min: 0.5, max: 32, step: 0.5 })),
            field(
                'Light',
                select('light', [
                    ['day', 'Day'],
                    ['area', "The area's own"],
                ]),
            ),
            field('Shadows', shadows),
            field(
                'Roof',
                select('roof', [
                    ['auto', 'Auto'],
                    ['keep', 'Keep'],
                    ['metres', 'Metres over the floor'],
                    ['ground', 'Metres over the ground'],
                ]),
            ),
            field('Metres', num('roofMetres', { min: 0, max: 50, step: 0.5 })),
            field(
                'Exposure',
                select('exposure', [
                    ['auto', 'Auto'],
                    ['off', 'Off'],
                ]),
            ),
            field('Sun', sun),
            field('Shadow length', num('shadowLength', { min: 0, max: 4, step: 0.1 })),
            h('button', { type: 'submit' }, 'Draw'),
        );
        this.tabs = h(
            'div',
            { class: 'tabs', role: 'tablist' },
            VIEWS.map(v =>
                h(
                    'button',
                    {
                        type: 'button',
                        role: 'tab',
                        'data-view': v,
                        onclick: () => {
                            this.view = v;
                            this.showView();
                        },
                    },
                    v,
                ),
            ),
        );
        this.point = h('code', { class: 'point' }, '');
        this.note = h('p', { class: 'muted', role: 'status' });
        this.command = h('code', { class: 'command' });
        this.inner = h('div', { class: 'inner' });
        this.viewport = h('div', { class: 'viewport' }, this.inner);
        this.wire(this.viewport);
        const links = a.links.length
            ? h(
                  'ul',
                  { class: 'links' },
                  a.links.map(k => {
                      const label = `${k.kind} ${k.name ?? k.tag} → ${k.linked_to}`;
                      return h(
                          'li',
                          {},
                          k.to_area
                              ? h(
                                    'a',
                                    { href: `#area/${encodeURIComponent(k.to_area)}` },
                                    label,
                                    ` (${this.page.area(k.to_area)?.name ?? k.to_area})`,
                                )
                              : h('span', { class: 'muted' }, `${label} (no area has that tag)`),
                      );
                  }),
              )
            : h('p', { class: 'muted' }, 'No transitions.');
        fill(
            this.el,
            h(
                'div',
                { class: 'toolbar' },
                h('h2', {}, a.name ?? a.resref),
                h('small', { class: 'muted' }, `${a.resref} · ${a.tileset} · ${a.tiles[0]}x${a.tiles[1]} · ${a.kind}`),
                h('a', { class: 'button', href: `#area3d/${encodeURIComponent(a.resref)}` }, '3D'),
            ),
            form,
            h('div', { class: 'toolbar' }, this.tabs, h('span', {}, 'Under the pointer: ', this.point), this.note),
            h('div', { class: 'area-body' }, this.viewport, h('div', { class: 'side' }, h('h4', {}, 'Transitions'), links)),
            h(
                'p',
                {},
                'The same from the command line: ',
                this.command,
                ' ',
                h('button', { type: 'button', onclick: () => copy(this.command.textContent).then(() => toast('Copied')) }, 'Copy'),
            ),
        );
    }

    current() {
        return this.manifest?.views.find(v => v.view === this.view) ?? null;
    }

    async showView() {
        for (const b of this.tabs.children) b.setAttribute('aria-selected', String(b.dataset.view === this.view));
        const v = this.current();
        if (!v) return;
        const img = h('img', { alt: `${this.resref} from ${this.view}`, width: v.width, height: v.height, draggable: 'false' });
        img.src = await this.page.engine.url(this.out, v.file);
        const area = this.page.area(this.resref);
        const marks = (area?.links ?? []).map(k => {
            const [x, y] = toPixel(v.matrix, k.at);
            const title = `${k.kind} ${k.name ?? k.tag} → ${k.to_area ? (this.page.area(k.to_area)?.name ?? k.to_area) : `${k.linked_to} (not found)`}`;
            const attrs = { class: `mark${k.to_area ? '' : ' dead'}`, title, 'aria-label': title };
            const m = k.to_area ? h('a', { ...attrs, href: `#area/${encodeURIComponent(k.to_area)}` }) : h('span', attrs);
            // (Through the style object: the page's CSP refuses style attributes.)
            m.style.left = `${x}px`;
            m.style.top = `${y}px`;
            return m;
        });
        fill(this.inner, img, marks);
        this.inner.style.width = `${v.width}px`;
        this.inner.style.height = `${v.height}px`;
        this.fit(v);
        if (v.depth && !this.depths.has(v.view)) {
            const want = v.view;
            this.depths.set(
                want,
                this.page.engine
                    .bytes(this.out, v.depth)
                    .then(decode)
                    .catch(err => {
                        console.warn(`depth ${want}: ${err}`);
                        return null;
                    }),
            );
        }
    }

    /** The whole picture in the viewport. */
    fit(v) {
        const r = this.viewport.getBoundingClientRect();
        this.zoom = Math.min(r.width / v.width, r.height / v.height, 4) || 1;
        this.pan = [(r.width - v.width * this.zoom) / 2, (r.height - v.height * this.zoom) / 2];
        this.place();
    }

    place() {
        this.inner.style.transform = `translate(${this.pan[0]}px, ${this.pan[1]}px) scale(${this.zoom})`;
    }

    /** The picture's pixel under client position (cx, cy). */
    pixel(cx, cy) {
        const r = this.viewport.getBoundingClientRect();
        return [(cx - r.left - this.pan[0]) / this.zoom, (cy - r.top - this.pan[1]) / this.zoom];
    }

    /** The game point under client position (cx, cy), or null off the picture or where nothing is drawn. */
    async gamePoint(cx, cy) {
        const v = this.current();
        if (!v) return null;
        const [px, py] = this.pixel(cx, cy);
        if (px < 0 || py < 0 || px >= v.width || py >= v.height) return null;
        const depth = await this.depths.get(v.view);
        const z = depth && v.depth_range ? heightAt(depth, v.depth_range, px, py) : null;
        if (z == null && v.view !== 'top') return null;
        return toGame(v.matrix, px, py, z ?? 0);
    }

    wire(vp) {
        let drag = null;
        vp.addEventListener('wheel', e => {
            e.preventDefault();
            const r = vp.getBoundingClientRect();
            const [mx, my] = [e.clientX - r.left, e.clientY - r.top];
            const k = Math.exp(-e.deltaY * 0.0015);
            const zoom = Math.min(16, Math.max(0.05, this.zoom * k));
            this.pan = [mx - ((mx - this.pan[0]) * zoom) / this.zoom, my - ((my - this.pan[1]) * zoom) / this.zoom];
            this.zoom = zoom;
            this.place();
        });
        vp.addEventListener('pointerdown', e => {
            if (e.target.closest('.mark')) return;
            drag = { x: e.clientX, y: e.clientY, pan: [...this.pan], moved: false };
            vp.setPointerCapture(e.pointerId);
        });
        vp.addEventListener('pointermove', async e => {
            if (drag) {
                const [dx, dy] = [e.clientX - drag.x, e.clientY - drag.y];
                if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
                this.pan = [drag.pan[0] + dx, drag.pan[1] + dy];
                this.place();
            }
            const p = await this.gamePoint(e.clientX, e.clientY);
            this.point.textContent = p ? shown(p) : '';
        });
        vp.addEventListener('pointerup', async e => {
            const moved = drag?.moved;
            drag = null;
            if (moved) return;
            const p = await this.gamePoint(e.clientX, e.clientY);
            if (p) copy(shown(p)).then(() => toast(`Copied ${shown(p)}`));
        });
        vp.addEventListener('dblclick', () => {
            const v = this.current();
            if (v) this.fit(v);
        });
    }
}

/** Screen 3 in the page's bar (screens.js). */
export const screen = { id: 'area', title: 'Area', order: 30, create: (page, el) => new AreaScreen(page, el) };
