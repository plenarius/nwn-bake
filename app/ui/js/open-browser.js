// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 1 in a browser (DESIGN-app.md, decision 6): the visitor picks the game folder (and the user folder, for haks) with the
// browser's folder field, then a module: one of the game's own, a `.mod` or a module folder. What the browser keeps between
// visits (the pictures and their manifests, in the site's private storage) is shown with a button to clear it.

import { fill, h, toast } from './dom.js';

const MB = 1024 * 1024;

function size(bytes) {
    return bytes >= 100 * MB ? `${Math.round(bytes / MB)} MB` : `${(bytes / MB).toFixed(1)} MB`;
}

/** The game's folder (picked), the user folder, and the cache. */
export function browserGame(screen, s) {
    const engine = screen.page.engine;
    const note = h('p', { class: 'error' });
    const choose = (what, label) =>
        h(
            'button',
            {
                type: 'button',
                onclick: async () => {
                    note.textContent = '';
                    try {
                        if (await engine.pick(what, label)) {
                            screen.page.status = await engine.status();
                            screen.render();
                        }
                    } catch (err) {
                        note.textContent = String(err?.message ?? err);
                    }
                },
            },
            label,
        );
    const cache = h('span', { class: 'muted' }, 'Measuring the cache…');
    const clear = h(
        'button',
        {
            type: 'button',
            class: 'link',
            onclick: async () => {
                await engine.clearCache();
                toast('The cache is cleared.');
                measure();
            },
        },
        'Clear',
    );
    const measure = async () => {
        const c = await engine.cacheSize();
        cache.textContent = c.stored
            ? `Kept in this browser: ${c.files} files, ${size(c.bytes)} of pictures and manifests. `
            : `This browser keeps nothing between visits: ${c.files} files, ${size(c.bytes)} in memory. `;
    };
    measure();
    screen.measureCache = measure;
    const game = s.game.root
        ? h('p', {}, 'Game: ', h('code', {}, s.game.root), ' (picked) ', choose('game', 'Change…'))
        : h(
              'div',
              {},
              h('p', {}, 'NWN Bake needs Neverwinter Nights: Enhanced Edition. Choose its folder (the one with data/ and lang/).'),
              h('p', { class: 'buttons' }, choose('game', 'Choose the game folder…')),
          );
    return h(
        'div',
        { class: 'panel' },
        game,
        h(
            'p',
            {},
            s.settings.user
                ? ['User folder: ', h('code', {}, s.settings.user), ' ']
                : 'No user folder (its hak/ and tlk/ add custom content). ',
            choose('user', s.settings.user ? 'Change…' : 'Choose the user folder…'),
        ),
        h(
            'p',
            { class: 'muted' },
            'The folders stay on this computer: the page reads only the files nwn-bake asks for, as it asks. Pick them again on each visit.',
        ),
        h('p', {}, cache, clear),
        note,
    );
}

/** The game's own modules, a `.mod` or a module folder. */
export function browserOpener(screen, s) {
    const engine = screen.page.engine;
    screen.note = h('p', { class: 'muted', role: 'status' });
    const choose = (what, label) =>
        h(
            'button',
            {
                type: 'button',
                onclick: async () => {
                    try {
                        const p = await engine.pick(what, label);
                        if (p) screen.open(p);
                    } catch (err) {
                        screen.note.textContent = String(err?.message ?? err);
                        screen.note.className = 'error';
                    }
                },
            },
            label,
        );
    const own = s.modules?.length
        ? h(
              'div',
              {},
              h('h3', {}, "The game's modules"),
              h(
                  'ul',
                  { class: 'recent' },
                  s.modules.map(m =>
                      h(
                          'li',
                          {},
                          h(
                              'button',
                              {
                                  type: 'button',
                                  class: 'link',
                                  'data-module': m,
                                  onclick: async () => screen.open(await engine.gameModule(m)),
                              },
                              m,
                          ),
                      ),
                  ),
              ),
          )
        : null;
    return h(
        'div',
        { class: 'panel' },
        h('p', { class: 'buttons' }, choose('module', 'Open a .mod…'), choose('module-folder', 'Open a module folder or project…')),
        screen.note,
        own,
    );
}

/** A screen the browser can't show: a plain note in its place. */
export function desktopOnly(el, what) {
    fill(el, h('p', { class: 'muted' }, `${what} needs the desktop app: this browser version doesn't have it.`));
}
