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
        const go = async () => {
            this.dest = dest.value.trim();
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
                'It opens from the folder itself and from any static host. The pictures come from the app’s cache where they are there already.',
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
                h('label', {}, 'Folder ', dest, ' ', choose),
                h('label', {}, 'Scale (pixels a metre) ', scale),
                h('label', {}, 'The top view too ', top),
                h('button', { type: 'submit' }, 'Publish'),
                this.note,
            ),
        );
    }

    ended(j) {
        if (!this.note) return;
        if (j.state === 'done') {
            this.note.textContent = `Done in ${j.seconds.toFixed(1)} s: open ${j.out}/index.html${j.failed.length ? ` (${j.failed.length} areas failed)` : ''}`;
            this.note.className = 'muted';
        } else {
            this.note.textContent = `The job ${j.state}${j.error ? `: ${j.error}` : ''}`;
            this.note.className = 'error';
        }
    }
}
