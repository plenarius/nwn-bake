// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The page: its screens (screens.js: `#module`, `#atlas`, `#area/<resref>`, ...), the job panel, and what they share (the
// engine, the open module, the app's status).

import { h } from './dom.js';
import { addMethods, createEngine } from './engine.js';
import { JobPanel } from './jobs.js';
import { desktopOnly } from './open-browser.js';
import * as registry from './screens.js';
import { UpdateBar } from './update.js';

/** What every screen shares. */
export class Page {
    constructor() {
        this.engine = createEngine();
        this.status = null;
        this.module = null;
        this.listeners = [];
        document.body.dataset.side = this.engine.side;
    }

    /** Calls `fn` when a module opens. */
    onModule(fn) {
        this.listeners.push(fn);
    }

    setModule(info) {
        this.module = info;
        document.getElementById('module-name').textContent = info ? this.moduleName(info) : '';
        for (const fn of this.listeners) fn(info);
    }

    /** How the page names the module: its path, or in a browser its file name (the path is where the page mounted it). */
    moduleName(info) {
        return this.engine.side === 'browser' ? info.path.split('/').at(-1) : info.path;
    }

    /** An area of the open module by resref. */
    area(resref) {
        return this.module?.areas.find(a => a.resref === resref) ?? null;
    }

    go(hash) {
        if (location.hash !== hash) location.hash = hash;
        else show();
    }
}

const page = new Page();
page.jobs = new JobPanel(page, document.getElementById('jobs'));
// (The bar, the sections and the stylesheets come from screens.js, in each screen's `order`.)
const kinds = Object.values(registry).sort((a, b) => a.order - b.order);
const styles = [...new Set(kinds.flatMap(k => k.styles ?? []))].map(href => {
    const link = h('link', { rel: 'stylesheet', href });
    document.head.append(link);
    return new Promise(done => {
        link.onload = done;
        link.onerror = done;
    });
});
const screens = {};
for (const k of kinds) {
    addMethods(page.engine, k);
    document.querySelector('nav.screens').append(h('a', { href: `#${k.id}`, 'data-screen': k.id }, k.title));
    const el = h('section', { id: `screen-${k.id}`, class: 'screen' });
    document.querySelector('main').append(el);
    screens[k.id] = k.create(page, el);
    if (k.desktopOnly) screens[k.id].desktopOnly = k.desktopOnly;
}
page.screens = screens;

function show() {
    const [name, ...rest] = location.hash.replace(/^#/, '').split('/');
    const key = screens[name] ? name : 'module';
    for (const [k, s] of Object.entries(screens)) {
        s.el.hidden = k !== key;
        document.querySelector(`nav a[data-screen="${k}"]`)?.classList.toggle('on', k === key);
    }
    // (A screen that sets `desktopOnly` (its name) shows a note in a browser instead.)
    if (screens[key].desktopOnly && page.engine.side === 'browser') desktopOnly(screens[key].el, screens[key].desktopOnly);
    else screens[key].show?.(rest.map(decodeURIComponent));
}

document.getElementById('jobs-toggle').addEventListener('click', () => page.jobs.toggle());
window.addEventListener('hashchange', show);

async function start() {
    await Promise.all(styles);
    try {
        page.status = await page.engine.status();
    } catch (err) {
        screens.module.el.append(h('p', { class: 'error' }, `The engine didn't start: ${err?.message ?? err}`));
        return;
    }
    screens.module.render();
    new UpdateBar(page, document.getElementById('update')).start(page.status.version);
    if (page.status.module) page.setModule(page.status.module);
    else if (page.status.start_module && page.status.game.root) await screens.module.open(page.status.start_module);
    show();
    if (page.status.start_compare) screens.changes.run(page.status.start_compare);
}

start();
