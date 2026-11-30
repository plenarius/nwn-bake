// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 4, changes: two versions of a module compared (two modules, two commits of a git repository, or one module with two hak
// folders) as a job in the queue. The areas added, removed, changed and unchanged; for a changed area a slider between its old
// and new picture from the top, and a close-up of each changed region on both sides with the moved objects ringed (old place
// orange, new place blue). "Save comparison" makes one PNG of the close-ups side by side with a caption.

import { fill, h, toast } from './dom.js';

const KINDS = [
    ['modules', 'Two modules'],
    ['commits', 'Two commits of a git repository'],
    ['haks', 'One module, two hak folders'],
];
const ORDER = { changed: 0, failed: 1, added: 2, removed: 3, unchanged: 4 };

/** "1 tile changed, 2 placeables moved": what `changes` (a line's `changes`) holds, in words. */
export function summary(changes) {
    const counts = new Map();
    for (const c of changes) {
        const subject = c.subject === 'area' ? 'the whole area' : c.subject;
        const key = `${subject}|${c.what}`;
        counts.set(key, (counts.get(key) ?? 0) + 1);
    }
    return [...counts]
        .map(([k, n]) => {
            const [subject, what] = k.split('|');
            if (subject === 'the whole area') return 'the whole area changed';
            return `${n} ${subject}${n === 1 ? '' : 's'} ${what}`;
        })
        .join(', ');
}

/** One change in words: "placeable plc_pyre moved 6.00 m". */
export function describe(c) {
    if (c.subject === 'area') return 'the whole area (its size, tileset, flags or light)';
    if (c.subject === 'tile') return `tile ${c.index_b ?? c.index_a} changed`;
    const name = c.tag || c.resref || '';
    let how = c.what;
    if (c.what === 'moved' && c.a && c.b) {
        const d = Math.hypot(c.b.at[0] - c.a.at[0], c.b.at[1] - c.a.at[1], c.b.at[2] - c.a.at[2]);
        const turn = Math.abs(c.b.bearing - c.a.bearing) * (180 / Math.PI);
        how = d >= 0.005 ? `moved ${d.toFixed(2)} m` : `turned ${turn.toFixed(0)}°`;
        if (d >= 0.005 && turn >= 0.5) how += `, turned ${turn.toFixed(0)}°`;
    }
    return `${c.subject} ${name} ${how}`;
}

/** The changes of `line` whose rectangle meets `rect`. */
function inRegion(line, rect) {
    return line.changes.filter(c => c.rect[0] <= rect[2] && rect[0] <= c.rect[2] && c.rect[1] <= rect[3] && rect[1] <= c.rect[3]);
}

export class ChangesScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.form = { kind: 'modules', a: '', b: '', repo: '', ref_a: '', ref_b: '', haks_a: '', haks_b: '', tolerance_mm: 1 };
        this.refs = [];
        this.lines = new Map();
        this.result = null;
        this.selected = null;
        this.pictures = new Map();
        page.jobs.onArea(p => this.progress(p));
        page.jobs.onEnd(j => this.ended(j));
    }

    show() {
        if (!this.built) this.build();
    }

    say(text, error = false) {
        this.note.textContent = text;
        this.note.className = error ? 'error' : 'muted';
    }

    build() {
        this.built = true;
        if (this.page.engine.side !== 'desktop') {
            fill(
                this.el,
                h('h2', {}, 'Changes'),
                h(
                    'p',
                    { class: 'muted' },
                    'Comparing two versions of a module needs the desktop app for now: the browser version has no git and opens one module at a time.',
                ),
            );
            return;
        }
        this.note = h('p', { class: 'muted', role: 'status' });
        this.formEl = h('form', {
            class: 'panel compare-form',
            onsubmit: e => {
                e.preventDefault();
                this.run();
            },
        });
        this.counts = h('p', { class: 'counts' });
        this.listEl = h('div', { class: 'change-list scroll' });
        this.detail = h('div', { class: 'change-detail scroll' });
        fill(
            this.el,
            h('h2', {}, 'Changes'),
            this.formEl,
            this.note,
            this.counts,
            h('div', { class: 'changes-body' }, this.listEl, this.detail),
        );
        this.renderForm();
    }

    /** A path field with a picker beside it. */
    path(key, label, what, title) {
        const f = this.form;
        const input = h('input', {
            type: 'text',
            size: 52,
            value: f[key],
            'aria-label': label,
            oninput: e => {
                f[key] = e.target.value;
            },
        });
        const choose = (w, text) =>
            h(
                'button',
                {
                    type: 'button',
                    onclick: async () => {
                        const p = await this.page.engine.pick(w, title);
                        if (p) {
                            f[key] = p;
                            input.value = p;
                            if (key === 'repo') this.listRefs();
                        }
                    },
                },
                text,
            );
        const pickers = what === 'module' ? [choose('module', 'File…'), ' ', choose('folder', 'Folder…')] : [choose('folder', 'Folder…')];
        return h('label', {}, h('span', { class: 'field-name' }, label), input, ' ', pickers);
    }

    /** A list of the repository's refs for side `key`. */
    refSelect(key, label) {
        const f = this.form;
        const groups = [
            ['branch', 'Branches'],
            ['tag', 'Tags'],
            ['commit', 'Recent commits'],
        ];
        const sel = h(
            'select',
            {
                'aria-label': label,
                onchange: e => {
                    f[key] = e.target.value;
                },
            },
            groups.map(([kind, name]) => {
                const refs = this.refs.filter(r => r.kind === kind);
                return refs.length
                    ? h(
                          'optgroup',
                          { label: name },
                          refs.map(r =>
                              h(
                                  'option',
                                  { value: r.name, selected: r.name === f[key] },
                                  kind === 'commit'
                                      ? `${r.name} ${r.date} ${r.subject.slice(0, 60)}`
                                      : `${r.name} (${r.commit}, ${r.date})`,
                              ),
                          ),
                      )
                    : null;
            }),
        );
        if (!f[key] && this.refs.length) f[key] = sel.value;
        return h('label', {}, h('span', { class: 'field-name' }, label), sel);
    }

    async listRefs() {
        try {
            this.refs = await this.page.engine.gitRefs(this.form.repo);
            const commits = this.refs.filter(r => r.kind === 'commit');
            // (Newest against the one before it, to start with.)
            if (!this.form.ref_a && commits[1]) this.form.ref_a = commits[1].name;
            if (!this.form.ref_b && commits[0]) this.form.ref_b = commits[0].name;
        } catch (err) {
            this.refs = [];
            this.say(String(err?.message ?? err), true);
        }
        this.renderForm();
    }

    renderForm() {
        const f = this.form;
        // (Once a comparison has started, the form folds to one line, so the pictures have the room.)
        if (this.folded) {
            const name = KINDS.find(([k]) => k === f.kind)?.[1] ?? f.kind;
            fill(
                this.formEl,
                h(
                    'div',
                    { class: 'buttons' },
                    h('span', {}, `${name}, moves under ${f.tolerance_mm} mm ignored`),
                    h(
                        'button',
                        {
                            type: 'button',
                            onclick: () => {
                                this.folded = false;
                                this.renderForm();
                            },
                        },
                        'Change…',
                    ),
                    h('button', { type: 'submit', disabled: !!this.running }, 'Compare again'),
                    this.running
                        ? h('button', { type: 'button', onclick: () => this.page.engine.cancelJob(this.compareId) }, 'Cancel')
                        : null,
                ),
            );
            return;
        }
        const kind = h(
            'div',
            { class: 'tabs', role: 'tablist' },
            KINDS.map(([k, label]) =>
                h(
                    'button',
                    {
                        type: 'button',
                        role: 'tab',
                        'aria-selected': String(f.kind === k),
                        onclick: () => {
                            f.kind = k;
                            this.renderForm();
                        },
                    },
                    label,
                ),
            ),
        );
        let fields;
        if (f.kind === 'modules') {
            fields = [this.path('a', 'Old (A)', 'module', 'The old version'), this.path('b', 'New (B)', 'module', 'The new version')];
        } else if (f.kind === 'commits') {
            fields = [
                h(
                    'div',
                    {},
                    this.path('repo', 'Repository', 'folder', 'The nasher project (a folder in a git repository)'),
                    ' ',
                    h('button', { type: 'button', onclick: () => this.listRefs() }, 'List commits'),
                ),
                ...(this.refs.length
                    ? [this.refSelect('ref_a', 'Old (A)'), this.refSelect('ref_b', 'New (B)')]
                    : [h('p', { class: 'muted' }, 'Choose the project folder, then pick two commits from its list.')]),
            ];
        } else {
            fields = [
                this.path('a', 'Module', 'module', 'The module'),
                this.path('haks_a', 'Old haks (A)', 'folder', 'The folder of the old .hak files'),
                this.path('haks_b', 'New haks (B)', 'folder', 'The folder of the new .hak files'),
            ];
        }
        const tol = h('input', {
            type: 'number',
            min: 0,
            step: 0.1,
            value: f.tolerance_mm,
            'aria-label': 'Tolerance in millimetres',
            oninput: e => {
                f.tolerance_mm = e.target.value;
            },
        });
        const cancel = this.running
            ? h('button', { type: 'button', onclick: () => this.page.engine.cancelJob(this.compareId) }, 'Cancel')
            : null;
        fill(
            this.formEl,
            kind,
            fields,
            h(
                'div',
                { class: 'buttons' },
                h('label', {}, 'Ignore moves under ', tol, ' mm (rounding noise)'),
                h('button', { type: 'submit', disabled: !!this.running }, 'Compare'),
                cancel,
            ),
        );
    }

    /** The spec the engine takes for the form. */
    spec() {
        const f = this.form;
        const s = { kind: f.kind, tolerance_m: Number(f.tolerance_mm) / 1000 };
        if (f.kind === 'modules') Object.assign(s, { a: f.a.trim(), b: f.b.trim() });
        else if (f.kind === 'commits') Object.assign(s, { repo: f.repo.trim(), ref_a: f.ref_a, ref_b: f.ref_b });
        else Object.assign(s, { a: f.a.trim(), haks_a: f.haks_a.trim(), haks_b: f.haks_b.trim() });
        return s;
    }

    /** Starts a comparison: `spec` as the engine takes it (the form's when none is given). */
    async run(spec = this.spec()) {
        if (!this.built) this.build();
        Object.assign(this.form, spec, spec.tolerance_m != null ? { tolerance_mm: spec.tolerance_m * 1000 } : {});
        this.lines.clear();
        this.result = null;
        this.selected = null;
        this.pictures.clear();
        fill(this.listEl);
        fill(this.detail);
        this.counts.textContent = '';
        try {
            const job = await this.page.engine.startCompare(spec);
            this.compareId = job.id;
            this.folded = true;
            if (spec.kind === 'commits' && !this.refs.length) this.listRefs();
            this.running = true;
            this.page.jobs.add(job);
            this.say('Opening both versions…');
        } catch (err) {
            this.say(String(err?.message ?? err), true);
        }
        this.renderForm();
    }

    progress(p) {
        if (p.id === this.compareId && p.change) {
            this.lines.set(p.area, p.change);
            this.say(`Comparing… ${p.done} of ${p.total} areas`);
            clearTimeout(this.tick);
            this.tick = setTimeout(() => this.renderCounts([...this.lines.values()]), 100);
        } else if (p.id === this.pictureId && p.picture) {
            const pic = p.picture;
            this.pictures.set(`${pic.side}:${pic.region ?? 'whole'}`, pic);
            this.renderDetail();
        }
    }

    async ended(j) {
        if (j.id === this.pictureId) {
            this.drawing = false;
            if (j.state !== 'done') this.say(j.error ?? `the pictures were ${j.state}`, j.state === 'failed');
            this.renderDetail();
        }
        if (j.id !== this.compareId) return;
        this.running = false;
        this.renderForm();
        if (j.state === 'failed') {
            this.say(j.error ?? 'the comparison failed', true);
            return;
        }
        this.result = await this.page.engine.comparison(j.id);
        if (!this.result) return;
        const lines = this.result.results;
        this.say(
            `A: ${this.result.a}. B: ${this.result.b}. ${lines.length} areas in ${j.seconds.toFixed(1)} s${j.state === 'cancelled' ? ' (cancelled)' : ''}.`,
        );
        this.renderCounts(lines);
        this.renderList(lines);
        // (The first changed area as the list shows them: by name.)
        const first = lines.filter(l => l.status === 'changed').sort((a, b) => a.area.localeCompare(b.area))[0];
        if (first) this.select(first.area);
        else fill(this.detail, h('p', { class: 'muted' }, 'No area changed.'));
    }

    renderCounts(lines) {
        const n = s => lines.filter(l => l.status === s).length;
        const noted = lines.filter(l => l.status === 'unchanged' && l.ignored > 0).length;
        const parts = [`${n('changed')} changed`, `${n('added')} added`, `${n('removed')} removed`, `${n('unchanged')} unchanged`];
        if (noted) parts[3] += ` (${noted} with a note)`;
        if (n('failed')) parts.push(`${n('failed')} failed`);
        this.counts.textContent = parts.join(' · ');
    }

    renderList(lines) {
        const sorted = [...lines].sort((a, b) => {
            const k = l => (l.status === 'unchanged' && l.ignored > 0 ? 3.5 : ORDER[l.status]);
            return k(a) - k(b) || a.area.localeCompare(b.area);
        });
        const item = l => {
            const noted = l.status === 'unchanged' && l.ignored > 0;
            const what =
                l.status === 'changed'
                    ? summary(l.changes)
                    : noted
                      ? `unchanged: ${l.ignored} object${l.ignored === 1 ? '' : 's'} moved under the tolerance (rounding)`
                      : l.status === 'failed'
                        ? l.error
                        : l.status;
            return h(
                'li',
                { class: `status-${l.status}${l.area === this.selected ? ' on' : ''}` },
                h(
                    'button',
                    { type: 'button', class: 'link', disabled: l.status !== 'changed', onclick: () => this.select(l.area) },
                    h('strong', {}, l.area),
                ),
                h('small', {}, what),
            );
        };
        const shown = sorted.filter(l => l.status !== 'unchanged' || l.ignored > 0);
        const quiet = sorted.filter(l => l.status === 'unchanged' && !(l.ignored > 0));
        fill(
            this.listEl,
            h('ul', { class: 'changes' }, shown.map(item)),
            quiet.length
                ? h('details', {}, h('summary', {}, `${quiet.length} unchanged`), h('ul', { class: 'changes' }, quiet.map(item)))
                : null,
        );
    }

    line(area) {
        return this.result?.results.find(l => l.area === area) ?? null;
    }

    async select(area) {
        this.selected = area;
        this.pictures.clear();
        this.renderList(this.result.results);
        this.renderDetail();
        if (this.drawing && this.pictureId) this.page.engine.cancelJob(this.pictureId);
        try {
            const job = await this.page.engine.comparePictures(this.compareId, area);
            this.pictureId = job.id;
            this.drawing = true;
            this.page.jobs.add(job);
        } catch (err) {
            this.say(String(err?.message ?? err), true);
        }
    }

    /** An image of picture `pic`, or a placeholder while it is drawn. */
    image(pic, cls) {
        if (!pic) return h('div', { class: `${cls} pending` }, this.drawing ? 'Drawing…' : 'Not drawn');
        if (pic.error) return h('div', { class: `${cls} pending error` }, pic.error);
        const img = h('img', { class: cls, alt: '', width: pic.size?.[0], height: pic.size?.[1] });
        this.page.engine.url(pic.out, pic.file).then(u => {
            img.src = u;
        });
        return img;
    }

    renderDetail() {
        const l = this.line(this.selected);
        if (!l) return;
        const r = this.result;
        const get = k => this.pictures.get(k);
        const wa = get('a:whole');
        const wb = get('b:whole');
        const cut = h('input', { type: 'range', min: 0, max: 100, value: this.cut ?? 50, 'aria-label': 'Old to new' });
        const top = this.image(wb, 'slide-b');
        const setCut = () => {
            this.cut = Number(cut.value);
            top.style.clipPath = `inset(0 0 0 ${this.cut}%)`;
            line.style.left = `${this.cut}%`;
        };
        const line = h('div', { class: 'slide-line' });
        cut.addEventListener('input', setCut);
        const slider = h('div', { class: 'slider' }, this.image(wa, 'slide-a'), top, line);
        setCut();
        const regions = l.regions.slice(0, 24);
        const closeUps = regions.map((rect, i) => {
            const words = inRegion(l, rect).map(describe);
            return h(
                'figure',
                { class: 'close-up' },
                h('div', { class: 'pair' }, this.image(get(`a:${i}`), 'shot'), this.image(get(`b:${i}`), 'shot')),
                h(
                    'figcaption',
                    {},
                    h('strong', {}, `Region ${i + 1}`),
                    ` (${rect.map(v => v.toFixed(0)).join(', ')} m): ${words.join('; ')}`,
                ),
            );
        });
        const ready = regions.length > 0 && regions.every((_, i) => get(`a:${i}`)?.file && get(`b:${i}`)?.file);
        const name = wb?.name || wa?.name;
        fill(
            this.detail,
            h(
                'div',
                { class: 'toolbar' },
                h('h3', {}, name ? `${name} ` : '', h('small', { class: 'muted' }, l.area)),
                h('button', { type: 'button', disabled: !ready, onclick: () => this.save(l, name) }, 'Save comparison'),
            ),
            h('p', {}, summary(l.changes), l.ignored ? ` (and ${l.ignored} moved under the tolerance, not shown)` : ''),
            h(
                'p',
                { class: 'legend muted' },
                h('span', { class: 'swatch old' }),
                ' old place ',
                h('span', { class: 'swatch new' }),
                ' new place. The slider: A, the old, left of the line; B, the new, right of it.',
            ),
            h(
                'div',
                { class: 'slide-box' },
                h('div', { class: 'slide-labels' }, h('span', {}, `A: ${r.a}`), h('span', {}, `B: ${r.b}`)),
                slider,
                cut,
            ),
            h('h4', {}, `Close-ups (${l.regions.length})`, l.regions.length > 24 ? ', the first 24 drawn' : ''),
            h('div', { class: 'pair-labels' }, h('span', {}, 'A, old'), h('span', {}, 'B, new')),
            closeUps,
        );
    }

    /** One PNG: a caption (the area, what changed, A and B), then each close-up's old and new side by side. */
    async save(l, name) {
        const r = this.result;
        const regions = l.regions.slice(0, 24);
        const load = async pic => {
            const blob = new Blob([await this.page.engine.bytes(pic.out, pic.file)]);
            const url = URL.createObjectURL(blob);
            const img = new Image();
            img.src = url;
            await img.decode();
            return img;
        };
        try {
            const pairs = [];
            for (let i = 0; i < regions.length; i++) {
                pairs.push([await load(this.pictures.get(`a:${i}`)), await load(this.pictures.get(`b:${i}`)), inRegion(l, regions[i])]);
            }
            const pad = 16;
            const gap = 8;
            const w = Math.max(...pairs.map(([a, b]) => a.naturalWidth + b.naturalWidth)) + gap + 2 * pad;
            const font = '15px system-ui, sans-serif';
            const lines = [
                `${name ? `${name} (${l.area})` : l.area}: ${summary(l.changes)}`,
                `A (old): ${r.a}`,
                `B (new): ${r.b}`,
                'Rings: orange the old place, blue the new.',
            ];
            const lineH = 22;
            const head = pad + lines.length * lineH + 6;
            const rowH = pairs.map(([a, b]) => Math.max(a.naturalHeight, b.naturalHeight) + lineH + gap);
            const c = document.createElement('canvas');
            c.width = w;
            c.height = head + rowH.reduce((s, x) => s + x, 0) + pad;
            const g = c.getContext('2d');
            g.fillStyle = '#ffffff';
            g.fillRect(0, 0, c.width, c.height);
            g.fillStyle = '#1d2230';
            g.textBaseline = 'top';
            lines.forEach((t, i) => {
                g.font = i === 0 ? `bold ${font}` : font;
                g.fillText(t, pad, pad + i * lineH, w - 2 * pad);
            });
            let y = head;
            pairs.forEach(([a, b, changes], i) => {
                g.font = font;
                g.fillText(`Region ${i + 1}: ${changes.map(describe).join('; ')}`, pad, y, w - 2 * pad);
                g.drawImage(a, pad, y + lineH);
                g.drawImage(b, pad + a.naturalWidth + gap, y + lineH);
                y += rowH[i];
            });
            const blob = await new Promise(res => c.toBlob(res, 'image/png'));
            const bytes = new Uint8Array(await blob.arrayBuffer());
            const saved = await this.page.engine.savePng(`${l.area}-changes.png`, bytes);
            if (saved) toast(`Saved ${saved}`);
        } catch (err) {
            toast(String(err?.message ?? err));
        }
    }
}

/** Screen 4 in the page's bar (screens.js). */
export const screen = {
    id: 'changes',
    title: 'Changes',
    order: 40,
    styles: ['changes.css'],
    create: (page, el) => new ChangesScreen(page, el),
    engine: {
        desktop: {
            gitRefs(repo) {
                return this.core.invoke('git_refs', { repo });
            },
            startCompare(spec) {
                return this.core.invoke('start_compare', { spec });
            },
            comparison(id) {
                return this.core.invoke('comparison', { id });
            },
            comparePictures(id, area) {
                return this.core.invoke('compare_pictures', { id, area });
            },
            /** Saves a PNG the page made; answers where, or null when the person cancels. */
            savePng(name, bytes) {
                return this.core.invoke('save_png', bytes, { headers: { name } });
            },
        },
        // (Comparing two versions is the desktop app's for now: the WASI build opens one module a run and has no git.)
        browser: {
            gitRefs() {
                return Promise.reject(new Error('Comparing needs the desktop app for now.'));
            },
            startCompare() {
                return this.gitRefs();
            },
            comparison() {
                return Promise.resolve(null);
            },
            comparePictures() {
                return this.gitRefs();
            },
            /** A download of the picture. */
            async savePng(name, bytes) {
                const a = document.createElement('a');
                a.href = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }));
                a.download = name;
                a.click();
                return name;
            },
        },
    },
};
