// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 9, publish (maps and area pages only, in this version): a folder of static pages, the batch layout `area-iso --all`
// writes plus `index.html` and a page per area, that works from `file://` and from any static host.

import { fill, h } from './dom.js';

export class PublishScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.dest = '';
        page.jobs.onEnd(j => {
            if (j.id === this.jobId) this.ended(j);
        });
    }

    show() {
        if (!this.page.module) {
            fill(this.el, h('p', { class: 'muted' }, 'Open a module first.'));
            return;
        }
        const web = this.page.engine.side === 'browser';
        const dest = h('input', { type: 'text', size: 70, value: this.dest, placeholder: 'The folder to write the site to' });
        const scale = h('input', { type: 'number', min: 0.5, max: 32, step: 0.5, value: 8, 'aria-label': 'Scale' });
        const top = h('input', { type: 'checkbox', checked: true });
        this.note = h('p', { class: 'muted', role: 'status' });
        const choose = h(
            'button',
            {
                type: 'button',
                onclick: async () => {
                    const p = await this.page.engine.pick('save', 'The folder to publish to');
                    if (p) dest.value = p;
                },
            },
            'Choose…',
        );
        // (In a browser: a zip to download, or a folder picked where the browser lets a page write one.)
        const where = web ? this.where() : h('label', {}, 'Folder ', dest, ' ', choose);
        const go = async () => {
            this.dest = web ? await this.destination() : dest.value.trim();
            if (this.dest == null) return;
            const request = { views: top.checked ? ['sw', 'se', 'ne', 'nw', 'top'] : ['sw', 'se', 'ne', 'nw'], scale: Number(scale.value) };
            try {
                const j = await this.page.engine.publish(this.dest, request);
                this.jobId = j.id;
                this.page.jobs.add(j);
                this.note.textContent = `Publishing ${j.areas.length} areas to ${j.out}…`;
                this.note.className = 'muted';
            } catch (err) {
                this.note.textContent = String(err?.message ?? err);
                this.note.className = 'error';
            }
        };
        fill(
            this.el,
            h('h2', {}, 'Publish'),
            h(
                'p',
                {},
                'Writes a folder of static pages: every area from the four corners (and the top), as ',
                h('code', {}, 'nwn-bake area-iso --all'),
                ' lays them out, an atlas page (index.html) and one page per area with its transitions as links. ',
                'It opens from the folder itself and from any static host. The pictures come from the ',
                web ? 'browser’s cache' : 'app’s cache',
                ' where they are there already.',
            ),
            h(
                'form',
                {
                    class: 'panel',
                    onsubmit: e => {
                        e.preventDefault();
                        go();
                    },
                },
                where,
                h('label', {}, 'Scale (pixels a metre) ', scale),
                h('label', {}, 'The top view too ', top),
                h('button', { type: 'submit' }, 'Publish'),
                this.note,
            ),
        );
    }

    /** The browser's choice: `zip`, or a folder (where the browser has a folder picker). */
    where() {
        const folder = !!globalThis.showDirectoryPicker;
        this.to = h(
            'select',
            { 'aria-label': 'Where to' },
            h('option', { value: 'zip' }, 'A zip file to download'),
            folder ? h('option', { value: 'folder' }, 'A folder on this computer (chosen when you publish)') : null,
        );
        return h('label', {}, 'Write the site to ', this.to);
    }

    async destination() {
        if (this.to.value === 'zip') return 'zip';
        return this.page.engine.pick('save', 'The folder to publish to');
    }

    ended(j) {
        if (!this.note) return;
        if (j.state === 'done') {
            const failed = j.failed.length ? ` (${j.failed.length} areas failed)` : '';
            const open =
                this.page.engine.side === 'browser' && j.out.endsWith('.zip') ? `saved ${j.out}: unzip it and open ` : `open ${j.out}/`;
            this.note.textContent = `Done in ${j.seconds.toFixed(1)} s: ${open}index.html${failed}`;
            this.note.className = 'muted';
        } else {
            this.note.textContent = `The job ${j.state}${j.error ? `: ${j.error}` : ''}`;
            this.note.className = 'error';
        }
    }
}

/** The last screen in the page's bar (screens.js). */
export const screen = {
    id: 'publish',
    title: 'Publish',
    order: 90,
    create: (page, el) => new PublishScreen(page, el),
    engine: {
        desktop: {
            publish(dest, request) {
                return this.core.invoke('publish', { dest, request });
            },
        },
        browser: {
            /** `dest` is what `pick('save')` answered: a folder picked, or `zip`. */
            publish(dest, request) {
                return this.call('start-job', { kind: 'publish', areas: null, request, dest: dest || 'zip' });
            },
        },
    },
};
