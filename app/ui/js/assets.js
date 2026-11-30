// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 8, Assets: every placeables.2da row with its size, footprint, light and particles (`placeables`), a picture of each
// drawn in the background on the desktop (`placeable-thumb`; the browser shows the list without them), a row's textures and PLT
// layers, the PLT palettes and the item icons. "Add to scene" puts a row on screen 7's ground.

import { copy, fill, h, toast } from './dom.js';
import { VirtualGrid } from './grid.js';

/** The pictures' size in pixels: the cards show them at about 180. */
const THUMB = 192;

const metres = v => (Math.round(v * 100) / 100).toFixed(2).replace(/\.?0+$/, '') || '0';

export class AssetsScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.rows = null;
        this.pics = new Map();
        this.failed = new Map();
        this.tab = 'placeables';
        this.query = '';
        this.filterBy = '';
        this.run = null;
        this.all = false;
        this.desktop = page.engine.side === 'desktop';
        page.engine.on('asset-thumb', t => this.thumb(t));
        // (The module's haks change the rows: a module opened lists them again.)
        page.onModule(() => {
            this.rows = null;
            this.pics.clear();
            this.failed.clear();
            if (!this.el.hidden) this.show();
        });
    }

    async show() {
        if (!this.built) this.build();
        if (!this.rows && !this.loading) await this.load();
        this.grid.draw();
    }

    async load() {
        if (!this.built) this.build();
        this.loading = true;
        fill(this.status, 'Reading placeables.2da and every model it names…');
        const started = performance.now();
        try {
            const r = await this.page.engine.objects('assets_index');
            this.rows = r.placeables;
            this.command = r.command;
            this.origin = r.module ? 'the open module (with its haks)' : 'the game alone (no module open)';
            this.seconds = (performance.now() - started) / 1000;
        } catch (err) {
            this.rows = null;
            fill(this.status, h('span', { class: 'error' }, String(err?.message ?? err)));
            return;
        } finally {
            this.loading = false;
        }
        this.filter();
    }

    build() {
        this.built = true;
        const search = h('input', {
            type: 'search',
            placeholder: 'Filter by name, label, model or row',
            'aria-label': 'Filter',
            oninput: () => {
                this.query = search.value;
                this.filter();
            },
        });
        const by = h(
            'select',
            {
                'aria-label': 'Show',
                onchange: () => {
                    this.filterBy = by.value;
                    this.filter();
                },
            },
            [
                ['', 'Every row with a model'],
                ['light', 'With a light'],
                ['emitters', 'With particles'],
                ['walkmesh', 'Blocking walking'],
                ['missing', 'Model missing'],
                ['all', 'Every row'],
            ].map(([v, t]) => h('option', { value: v }, t)),
        );
        this.drawAll = h('button', { type: 'button', onclick: () => this.toggleAll() }, 'Draw every picture');
        this.progress = h('progress', { max: 1, value: 0, hidden: true });
        this.status = h('span', { class: 'muted', role: 'status' });
        this.tabs = h(
            'div',
            { class: 'tabs', role: 'tablist' },
            [
                ['placeables', 'Placeables'],
                ['icons', 'Item icons'],
                ['palettes', 'Palettes'],
            ].map(([k, t]) => h('button', { type: 'button', role: 'tab', 'data-tab': k, onclick: () => this.setTab(k) }, t)),
        );
        this.grid = new VirtualGrid({ w: 196, h: 250, card: p => this.card(p), shown: (a, b) => this.shown(a, b) });
        this.icons = new VirtualGrid({ w: 104, h: 124, card: i => this.iconCard(i), shown: (a, b) => this.iconsShown(a, b) });
        this.side = h('aside', { class: 'side asset-side' }, h('p', { class: 'muted' }, 'Choose a row to see its textures.'));
        this.palettes = h('div', { class: 'palettes' });
        this.iconSearch = h('input', {
            type: 'search',
            placeholder: 'Filter icons by name',
            'aria-label': 'Filter icons',
            oninput: () => this.icons.set((this.iconList ?? []).filter(i => i.name.includes(this.iconSearch.value.trim().toLowerCase()))),
        });
        this.tools = h('div', { class: 'toolbar' }, search, by, this.desktop ? [this.drawAll, this.progress] : null, this.status);
        this.body = h('div', { class: 'asset-body' }, this.grid.el, this.side);
        const note = this.desktop
            ? null
            : h(
                  'p',
                  { class: 'note' },
                  'Pictures of placeables need the GPU, which the browser has not got: the desktop app draws them. Here, the list.',
              );
        fill(this.el, h('div', { class: 'toolbar' }, h('h2', {}, 'Assets'), this.tabs), note, this.tools, this.body);
        this.setTab('placeables');
    }

    setTab(k) {
        this.tab = k;
        for (const b of this.tabs.children) b.setAttribute('aria-selected', String(b.dataset.tab === k));
        this.tools.style.display = k === 'placeables' ? '' : 'none';
        if (k === 'placeables') this.body.replaceChildren(this.grid.el, this.side);
        else if (k === 'icons') {
            this.body.replaceChildren(h('div', { class: 'icons' }, this.iconSearch, this.icons.el));
            this.loadIcons();
        } else {
            this.body.replaceChildren(this.palettes);
            this.loadPalettes();
        }
        this.grid.draw();
        this.icons.draw();
    }

    filter() {
        if (!this.rows) return;
        const q = this.query.trim().toLowerCase();
        const test = {
            '': p => !p.missing,
            all: () => true,
            light: p => p.light,
            emitters: p => p.emitters,
            walkmesh: p => p.walkmesh?.blocking_faces > 0,
            missing: p => p.missing,
        }[this.filterBy];
        this.list = this.rows.filter(p => test(p) && (!q || `${p.row} ${p.name} ${p.label} ${p.model}`.toLowerCase().includes(q)));
        this.grid.set(this.list);
        this.tell();
    }

    tell() {
        const drawn = this.pics.size;
        fill(
            this.status,
            `${this.list.length} of ${this.rows.length} rows, from ${this.origin}, listed in ${this.seconds.toFixed(1)} s`,
            this.desktop ? `; ${drawn} pictures` : '',
            this.failed.size ? `, ${this.failed.size} failed` : '',
            ' ',
            h(
                'button',
                { type: 'button', class: 'link', onclick: () => copy(this.command).then(() => toast('Copied')) },
                'Copy the command',
            ),
        );
    }

    card(p) {
        const pic = h('div', { class: 'thumb' });
        const file = this.pics.get(p.row);
        if (file) {
            const img = h('img', { alt: '', width: THUMB, height: THUMB });
            this.page.engine.url('', file).then(u => {
                img.src = u;
            });
            pic.append(img);
        } else if (p.missing) pic.append(h('p', { class: 'error' }, `No model ${p.model}`));
        else if (this.failed.has(p.row)) pic.append(h('p', { class: 'error' }, this.failed.get(p.row)));
        else pic.append(h('p', { class: 'muted' }, this.desktop ? 'Drawing…' : p.model));
        const tags = [p.light ? 'light' : null, p.emitters ? 'particles' : null, p.walkmesh?.blocking_faces ? 'blocks' : null].filter(
            Boolean,
        );
        return h(
            'button',
            {
                type: 'button',
                class: `card asset${this.selected === p.row ? ' on' : ''}${p.missing ? ' failed' : ''}`,
                title: `${p.label} (${p.model})`,
                onclick: () => this.select(p),
            },
            pic,
            h('span', { class: 'name' }, p.name),
            h('small', {}, `Row ${p.row} · ${p.model}`),
            h('small', {}, p.size ? `${p.size.map(metres).join(' × ')} m` : 'No mesh'),
            h('small', { class: 'tags' }, tags.join(' · ') || ' '),
        );
    }

    /** Asks for the pictures of the rows on screen (and the next screenful), unless every picture is being drawn. */
    shown(a, b) {
        if (!this.desktop || !this.list || this.all) return;
        clearTimeout(this.wait);
        this.wait = setTimeout(() => {
            const want = this.list.slice(a, b + (b - a)).filter(p => !p.missing && !this.pics.has(p.row) && !this.failed.has(p.row));
            if (want.length) this.start(want.map(p => p.row));
        }, 150);
    }

    async start(rows) {
        try {
            const r = await this.page.engine.objects('assets_thumbs', { rows, size: THUMB });
            this.run = r.run;
            this.runTotal = r.total;
            this.runDone = 0;
        } catch (err) {
            fill(this.status, h('span', { class: 'error' }, String(err?.message ?? err)));
        }
    }

    async toggleAll() {
        if (this.all) {
            await this.page.engine.objects('assets_thumbs_cancel');
            this.all = false;
            this.drawAll.textContent = 'Draw every picture';
            this.progress.hidden = true;
            return;
        }
        const rows = this.list.filter(p => !p.missing && !this.pics.has(p.row)).map(p => p.row);
        if (!rows.length) return toast('Every picture is drawn.');
        this.all = true;
        this.drawAll.textContent = 'Stop';
        this.progress.hidden = false;
        this.progress.max = rows.length;
        this.progress.value = 0;
        await this.start(rows);
    }

    thumb(t) {
        if (t.file) this.pics.set(t.row, t.file);
        else if (t.error) this.failed.set(t.row, t.error);
        if (t.run === this.run && this.all) {
            this.progress.value = t.done;
            if (t.done === t.total) {
                this.all = false;
                this.drawAll.textContent = 'Draw every picture';
                this.progress.hidden = true;
                toast(`${t.total} pictures drawn`);
            }
        }
        this.grid.refresh(p => p?.row === t.row);
        clearTimeout(this.tick);
        this.tick = setTimeout(() => this.tell(), 200);
    }

    async select(p) {
        this.selected = p.row;
        this.grid.refresh(() => true);
        const tex = h('div', { class: 'textures' }, h('p', { class: 'muted' }, 'Reading its textures…'));
        const facts = [
            ['Row', p.row],
            ['Label', p.label],
            ['Model', p.model],
            ['From', p.origin ?? 'missing'],
            ['Size', p.size ? `${p.size.map(metres).join(' × ')} m (w × d × h)` : 'no mesh'],
            [
                'Footprint',
                p.walkmesh?.footprint
                    ? `${p.walkmesh.footprint.map(c => `(${c.map(metres).join(', ')})`).join(' to ')}, ${p.walkmesh.blocking_faces} faces`
                    : p.walkmesh
                      ? 'walkmesh, nothing blocks'
                      : 'no walkmesh',
            ],
            ['Light', p.light ? 'yes' : 'no'],
            ['Particles', p.emitters ? 'yes' : 'no'],
        ];
        fill(
            this.side,
            h('h3', {}, p.name),
            this.pics.has(p.row) ? h('img', { class: 'big', alt: '', src: await this.page.engine.url('', this.pics.get(p.row)) }) : null,
            h(
                'dl',
                { class: 'facts' },
                facts.flatMap(([k, v]) => [h('dt', {}, k), h('dd', {}, String(v))]),
            ),
            h(
                'div',
                { class: 'buttons' },
                h(
                    'button',
                    {
                        type: 'button',
                        disabled: p.missing || !this.desktop,
                        onclick: () => this.page.screens.scene.add({ placeable: p.row }, p),
                    },
                    'Add to scene',
                ),
            ),
            h('h4', {}, 'Textures'),
            tex,
        );
        try {
            const r = await this.page.engine.objects('assets_textures', { row: p.row });
            if (this.selected !== p.row) return;
            fill(tex, r.textures.length ? r.textures.map(t => this.texture(t)) : h('p', { class: 'muted' }, 'None.'));
        } catch (err) {
            fill(tex, h('p', { class: 'error' }, String(err?.message ?? err)));
        }
    }

    texture(t) {
        const box = h(
            'div',
            { class: 'texture' },
            h('code', {}, t.name === t.image ? t.name : `${t.name} → ${t.image}`),
            h('small', { class: 'muted' }, ` ${t.kind}, ${t.triangles} triangles`),
        );
        if (t.kind !== 'missing' && this.desktop) {
            this.page.engine
                .objects('assets_texture', { name: t.image, kind: t.kind })
                .then(async r => {
                    box.append(
                        h('img', {
                            alt: `${t.image}${t.kind === 'plt' ? ', its PLT layers' : ''}`,
                            src: await this.page.engine.url('', r.file),
                        }),
                    );
                })
                .catch(err => box.append(h('p', { class: 'error' }, String(err?.message ?? err))));
        }
        return box;
    }

    async loadIcons() {
        if (this.iconList || !this.desktop) {
            if (!this.desktop) this.body.replaceChildren(h('p', { class: 'note' }, 'The item icons are drawn in the desktop app.'));
            return;
        }
        try {
            const r = await this.page.engine.objects('assets_icons');
            this.iconList = r.icons;
            this.iconFiles = new Map();
            this.icons.set(this.iconList);
        } catch (err) {
            this.body.replaceChildren(h('p', { class: 'error' }, String(err?.message ?? err)));
        }
    }

    iconCard(i) {
        const pic = h('div', { class: 'thumb' });
        const file = this.iconFiles.get(i.name);
        if (file) {
            const img = h('img', { alt: '' });
            this.page.engine.url('', file).then(u => {
                img.src = u;
            });
            pic.append(img);
        }
        return h('div', { class: 'card icon', title: `${i.name} (${i.kind})` }, pic, h('small', {}, i.name));
    }

    /** Each icon on screen as a PNG, once. */
    iconsShown(a, b) {
        for (const i of this.iconList?.slice(a, b) ?? []) {
            if (this.iconFiles.has(i.name)) continue;
            this.iconFiles.set(i.name, null);
            this.page.engine
                .objects('assets_texture', { name: i.name, kind: i.kind })
                .then(r => {
                    this.iconFiles.set(i.name, r.file);
                    this.icons.refresh(x => x?.name === i.name);
                })
                .catch(() => {});
        }
    }

    async loadPalettes() {
        if (!this.desktop) {
            fill(this.palettes, h('p', { class: 'note' }, 'The palettes are drawn in the desktop app.'));
            return;
        }
        if (this.palettesDone) return;
        this.palettesDone = true;
        try {
            const r = await this.page.engine.objects('assets_palettes');
            fill(
                this.palettes,
                r.palettes.map(p => {
                    const img = h('img', { alt: '' });
                    this.page.engine.url('', p.file).then(u => {
                        img.src = u;
                    });
                    return h('figure', {}, img, h('figcaption', {}, p.name));
                }),
            );
        } catch (err) {
            this.palettesDone = false;
            fill(this.palettes, h('p', { class: 'error' }, String(err?.message ?? err)));
        }
    }
}

/** Screen 8 in the page's bar (screens.js). Its engine method `objects(what, args)` is also the scene screen's: `what` is one
 *  of the commands of app/src/objects.rs and app/src/scene.rs. */
export const screen = {
    id: 'assets',
    title: 'Assets',
    order: 80,
    styles: ['objects.css'],
    create: (page, el) => new AssetsScreen(page, el),
    engine: {
        desktop: {
            /** A command, its arguments by name. */
            objects(what, args = {}) {
                return this.core.invoke(what, args);
            },
        },
        browser: {
            /** The lists of screen 8 through the worker; the rest needs the GPU, which the browser build has not got. */
            objects(what, args = {}) {
                if (what === 'assets_index' || what === 'assets_textures') return this.call(what, args);
                return Promise.reject(new Error('Pictures of objects and scenes need the GPU: they are drawn in the desktop app only.'));
            },
        },
    },
};
