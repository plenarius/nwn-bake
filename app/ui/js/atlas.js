// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 2, the atlas: every area's picture in a grid, drawn in the background into the app's cache (one job, the batch's
// callback filling each card as its area is done). The grid is a virtual list: only the rows on screen have elements, so a
// module of 1,338 areas makes about 30 cards, not 1,338. Sort and filter by name, tileset, size or kind; an area that failed
// shows its error in its card.

import { fill, h } from './dom.js';

/** The atlas's pictures: one view, small. A request as `serve`'s `area_iso` takes it. */
export const ATLAS_REQUEST = { views: ['sw'], scale: 2 };

const CARD_W = 232;
const CARD_H = 210;
const GAP = 12;

export class AtlasScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.results = new Map();
        this.job = null;
        this.sort = 'module';
        this.query = '';
        this.kind = '';
        this.list = [];
        // (A module opened starts its atlas at once, whichever screen is showing: the pictures are ready when it is opened.)
        page.onModule(info => {
            this.results.clear();
            this.job = null;
            this.started = false;
            if (!info) return;
            if (!this.grid) this.build();
            this.filter();
            this.start();
        });
        page.jobs.onArea((p, job) => this.progress(p, job));
    }

    show() {
        if (!this.page.module) {
            fill(this.el, h('p', { class: 'muted' }, 'Open a module first.'));
            return;
        }
        if (!this.grid) this.build();
        this.filter();
        if (!this.started) this.start();
    }

    async start() {
        this.started = true;
        try {
            this.job = await this.page.jobs.start({ kind: 'atlas', areas: null, request: ATLAS_REQUEST });
            this.out = this.job.out;
        } catch (err) {
            this.started = false;
            this.status.textContent = String(err?.message ?? err);
        }
    }

    /** Draws the failed areas again. */
    retry(areas) {
        for (const a of areas) this.results.delete(a);
        this.page.jobs.start({ kind: 'atlas', areas, request: ATLAS_REQUEST }).then(j => {
            this.out = j.out;
            this.draw();
        });
    }

    build() {
        const search = h('input', {
            type: 'search',
            placeholder: 'Filter by name, resref or tileset',
            'aria-label': 'Filter',
            oninput: () => {
                this.query = search.value;
                this.filter();
            },
        });
        const sort = h(
            'select',
            {
                'aria-label': 'Sort',
                onchange: () => {
                    this.sort = sort.value;
                    this.filter();
                },
            },
            [
                ['module', 'Module order'],
                ['name', 'Name'],
                ['tileset', 'Tileset'],
                ['size', 'Size'],
                ['kind', 'Kind'],
            ].map(([v, t]) => h('option', { value: v }, t)),
        );
        const kind = h(
            'select',
            {
                'aria-label': 'Kind',
                onchange: () => {
                    this.kind = kind.value;
                    this.filter();
                },
            },
            [
                ['', 'Every kind'],
                ['surface', 'Surface'],
                ['interior', 'Interior'],
                ['underground', 'Underground'],
                ['failed', 'Failed'],
            ].map(([v, t]) => h('option', { value: v }, t)),
        );
        this.status = h('span', { class: 'muted', role: 'status' });
        this.spacer = h('div', { class: 'spacer' });
        this.grid = h('div', { class: 'atlas', onscroll: () => this.draw() }, this.spacer);
        new ResizeObserver(() => this.draw()).observe(this.grid);
        fill(this.el, h('div', { class: 'toolbar' }, h('h2', {}, 'Atlas'), search, sort, kind, this.status), this.grid);
    }

    kindOf(a) {
        return this.results.get(a.resref)?.manifest?.area?.kind ?? a.kind;
    }

    filter() {
        const q = this.query.trim().toLowerCase();
        const areas = this.page.module.areas.map((a, i) => ({ ...a, order: i }));
        this.list = areas.filter(a => {
            if (q && !`${a.name ?? ''} ${a.resref} ${a.tileset}`.toLowerCase().includes(q)) return false;
            if (this.kind === 'failed') return this.results.get(a.resref)?.action === 'failed' || !!a.error;
            return !this.kind || this.kindOf(a) === this.kind;
        });
        const by = {
            module: (a, b) => a.order - b.order,
            name: (a, b) => (a.name ?? a.resref).localeCompare(b.name ?? b.resref),
            tileset: (a, b) => a.tileset.localeCompare(b.tileset) || a.order - b.order,
            size: (a, b) => b.tiles[0] * b.tiles[1] - a.tiles[0] * a.tiles[1] || a.order - b.order,
            kind: (a, b) => this.kindOf(a).localeCompare(this.kindOf(b)) || a.order - b.order,
        };
        this.list.sort(by[this.sort]);
        this.grid.scrollTop = 0;
        this.draw(true);
    }

    /** The cards on screen, and a spacer as tall as every row. */
    draw(all = false) {
        if (!this.grid || this.el.hidden) return;
        const width = this.grid.clientWidth - GAP;
        const cols = Math.max(1, Math.floor(width / (CARD_W + GAP)));
        const rows = Math.ceil(this.list.length / cols);
        this.spacer.style.height = `${rows * (CARD_H + GAP) + GAP}px`;
        const first = Math.max(0, Math.floor(this.grid.scrollTop / (CARD_H + GAP)) - 1);
        const last = Math.min(rows, Math.ceil((this.grid.scrollTop + this.grid.clientHeight) / (CARD_H + GAP)) + 1);
        const want = new Set();
        for (let r = first; r < last; r++) for (let c = 0; c < cols; c++) if (r * cols + c < this.list.length) want.add(r * cols + c);
        this.cards ??= new Map();
        for (const [i, card] of this.cards) {
            if (!want.has(i) || all || card.dataset.cols !== String(cols)) {
                card.remove();
                this.cards.delete(i);
            }
        }
        for (const i of want) {
            if (this.cards.has(i)) continue;
            const card = this.card(this.list[i]);
            card.dataset.cols = String(cols);
            card.style.transform = `translate(${GAP + (i % cols) * (CARD_W + GAP)}px, ${GAP + Math.floor(i / cols) * (CARD_H + GAP)}px)`;
            this.grid.append(card);
            this.cards.set(i, card);
        }
        const done = this.results.size;
        const failed = [...this.results.values()].filter(r => r.action === 'failed').length;
        const total = this.page.module.areas.length;
        fill(
            this.status,
            `${this.list.length} of ${total} shown; ${done} drawn${failed ? `, ${failed} failed ` : ''}`,
            failed
                ? h(
                      'button',
                      {
                          type: 'button',
                          onclick: () => this.retry([...this.results].filter(([, r]) => r.action === 'failed').map(([k]) => k)),
                      },
                      'Retry the failed areas',
                  )
                : null,
        );
    }

    card(a) {
        const r = this.results.get(a.resref);
        const picture = h('div', { class: 'thumb' });
        if (r?.manifest) {
            const v = r.manifest.views[0];
            const img = h('img', { alt: '', loading: 'lazy', width: v.width, height: v.height });
            this.page.engine.url(r.out, v.file).then(u => {
                img.src = u;
            });
            picture.append(img);
        } else if (r?.error || a.error) picture.append(h('p', { class: 'error' }, r?.error ?? a.error));
        else picture.append(h('p', { class: 'muted' }, 'Waiting…'));
        return h(
            'a',
            { class: `card${r?.action === 'failed' ? ' failed' : ''}`, href: `#area/${encodeURIComponent(a.resref)}`, title: a.resref },
            picture,
            h('span', { class: 'name' }, a.name ?? a.resref),
            h('small', {}, `${a.resref} · ${a.tileset} · ${a.tiles[0]}x${a.tiles[1]} · ${this.kindOf(a)}`),
        );
    }

    progress(p, job) {
        // (An area cancelled before it started isn't a failure: it is drawn when the atlas is opened again.)
        if (job.kind !== 'atlas' || p.error === 'cancelled') return;
        this.results.set(p.area, { ...p, out: job.out });
        // (Only the card of that area is made again, when it is on screen.)
        for (const [i, card] of this.cards ?? []) {
            if (this.list[i]?.resref === p.area) {
                const fresh = this.card(this.list[i]);
                fresh.dataset.cols = card.dataset.cols;
                fresh.style.transform = card.style.transform;
                card.replaceWith(fresh);
                this.cards.set(i, fresh);
            }
        }
        clearTimeout(this.tick);
        this.tick = setTimeout(() => this.draw(), 100);
    }
}

/** Screen 2 in the page's bar (screens.js). */
export const screen = { id: 'atlas', title: 'Atlas', order: 20, create: (page, el) => new AtlasScreen(page, el) };
