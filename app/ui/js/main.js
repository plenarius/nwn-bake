// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The page: its screens (`#module`, `#atlas`, `#area/<resref>`, `#area3d/<resref>`, `#publish`, `#characters`), the job
// panel, and what they share (the engine, the open module, the app's status).

import { AreaScreen } from './area.js';
import { Area3dScreen } from './area3d.js';
import { AssetsScreen } from './assets.js';
import { AtlasScreen } from './atlas.js';
import { CharacterScreen } from './characters.js';
import { h } from './dom.js';
import { createEngine } from './engine.js';
import { JobPanel } from './jobs.js';
import { ModuleScreen } from './open.js';
import { PublishScreen } from './publish.js';
import { SceneScreen } from './scene.js';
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
        document.getElementById('module-name').textContent = info ? info.path : '';
        for (const fn of this.listeners) fn(info);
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
const screens = {
    module: new ModuleScreen(page, document.getElementById('screen-module')),
    atlas: new AtlasScreen(page, document.getElementById('screen-atlas')),
    area: new AreaScreen(page, document.getElementById('screen-area')),
    area3d: new Area3dScreen(page, document.getElementById('screen-area3d')),
    publish: new PublishScreen(page, document.getElementById('screen-publish')),
    characters: new CharacterScreen(page, document.getElementById('screen-characters')),
    scene: new SceneScreen(page, document.getElementById('screen-scene')),
    assets: new AssetsScreen(page, document.getElementById('screen-assets')),
};
page.screens = screens;

function show() {
    const [name, ...rest] = location.hash.replace(/^#/, '').split('/');
    const key = screens[name] ? name : 'module';
    for (const [k, s] of Object.entries(screens)) {
        s.el.hidden = k !== key;
        document.querySelector(`nav a[data-screen="${k}"]`)?.classList.toggle('on', k === key);
    }
    screens[key].show?.(rest.map(decodeURIComponent));
}

document.getElementById('jobs-toggle').addEventListener('click', () => page.jobs.toggle());
window.addEventListener('hashchange', show);

async function start() {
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
}

start();
