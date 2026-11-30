// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The app's version in the bar, and a newer release when there is one (app/src/update.rs): the bar offers it, a dialog shows what
// is new and asks, and only a yes downloads and installs it. Desktop only: the browser side has nothing to update.

import { fill, h } from './dom.js';

const RELEASES = 'https://github.com/plenarius/nwn-bake/releases/latest';

export class UpdateBar {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.core = page.engine.side === 'desktop' ? page.engine.core : null;
    }

    /** Shows the version, then asks the app what its check found, again while it is checking or installing. */
    async start(version) {
        if (!this.core) return;
        fill(this.el, h('span', { class: 'muted' }, version));
        this.version = version;
        this.poll();
    }

    async poll() {
        let s;
        try {
            s = await this.core.invoke('update');
        } catch {
            return;
        }
        this.render(s);
        if (s.state === 'checking' || s.state === 'installing') setTimeout(() => this.poll(), s.state === 'checking' ? 3000 : 500);
    }

    render(s) {
        const v = h('span', { class: 'muted' }, this.version);
        if (s.state === 'available') {
            fill(this.el, v, h('button', { type: 'button', class: 'update-offer', onclick: () => this.ask(s) }, `Update to ${s.version}`));
        } else if (s.state === 'installing') {
            const pct = s.total ? ` ${Math.floor((100 * s.done) / s.total)} %` : '';
            fill(this.el, v, h('span', { class: 'muted' }, `Installing ${s.version}${pct}, then the app starts again`));
        } else {
            fill(this.el, v);
        }
    }

    /** What is new in it, and the person's yes or no. */
    ask(s) {
        const close = () => d.remove();
        const install = async () => {
            close();
            try {
                await this.core.invoke('install_update');
            } catch (err) {
                this.render({ ...s, error: String(err?.message ?? err) });
                return this.ask({ ...s, error: String(err?.message ?? err) });
            }
            this.poll();
        };
        const yes =
            s.how === 'install'
                ? h('button', { type: 'button', class: 'update-offer', onclick: install }, 'Install and restart')
                : h('a', { href: RELEASES, target: '_blank', rel: 'noopener' }, 'Download it from the releases page');
        const why =
            s.how === 'deb'
                ? 'This copy was installed from a .deb: install the new .deb as you installed this one.'
                : s.how === 'download'
                  ? 'This copy was not installed by an installer, so it cannot replace itself.'
                  : `NWN Bake downloads ${s.version}, checks its signature, installs it and starts again. Running jobs stop.`;
        const d = h(
            'dialog',
            { class: 'update-dialog', oncancel: close },
            h('h3', {}, `NWN Bake ${s.version} is out`),
            h('p', { class: 'muted' }, `This is ${this.version}. ${why}`),
            s.notes ? h('pre', { class: 'update-notes' }, s.notes) : null,
            s.error ? h('p', { class: 'error' }, s.error) : null,
            h('div', { class: 'buttons' }, yes, h('button', { type: 'button', onclick: close }, 'Not now')),
        );
        document.body.append(d);
        d.showModal();
    }
}
