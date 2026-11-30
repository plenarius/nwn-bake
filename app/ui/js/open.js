// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 1, open a module: the game's folder (found as the command finds it, else asked for and kept), a module (a `.mod`, a
// folder, a nasher project or one area file), the recent modules, then the module's haks in load order, its talk table and
// its areas.

import { browserGame, browserOpener } from './open-browser.js';
import { fill, h, toast } from './dom.js';

export class ModuleScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.query = '';
        page.onModule(() => this.render());
    }

    /** Shown again: the browser's cache measured again (jobs on other screens fill it). */
    show() {
        this.measureCache?.();
    }

    render() {
        const s = this.page.status;
        // (In a browser the visitor picks folders and files: no paths to type, no recent list.)
        const web = this.page.engine.side === 'browser';
        const game = web ? browserGame(this, s) : this.game(s);
        const opener = s.game.root ? (web ? browserOpener(this, s) : this.opener(s)) : null;
        fill(this.el, h('h2', {}, 'Open a module'), game, opener, this.contents());
    }

    /** The game's folder: where it was found, or a form that asks for it. */
    game(s) {
        const g = s.game;
        const how = { settings: 'chosen in the settings', NWN_ROOT: 'from NWN_ROOT', search: 'found where the game is usually installed' };
        if (g.root) {
            const change = h('button', { type: 'button', class: 'link', onclick: () => fill(box, this.gameForm(s)) }, 'Change');
            const box = h('div', { class: 'panel' }, h('p', {}, 'Game: ', h('code', {}, g.root), ` (${how[g.by] ?? g.by}) `, change));
            if (s.settings.user) box.append(h('p', {}, 'User folder: ', h('code', {}, s.settings.user)));
            return box;
        }
        return h('div', { class: 'panel' }, this.gameForm(s));
    }

    gameForm(s) {
        const root = h('input', { type: 'text', size: 60, value: s.settings.root ?? '', placeholder: 'The folder with data/ and lang/' });
        const user = h('input', {
            type: 'text',
            size: 60,
            value: s.settings.user ?? '',
            placeholder: 'Optional: the folder with hak/, tlk/ and override/',
        });
        const note = h('p', { class: 'error' }, s.game.problem ?? '');
        const pick = (input, title) =>
            h(
                'button',
                {
                    type: 'button',
                    onclick: async () => {
                        const p = await this.page.engine.pick('folder', title);
                        if (p) input.value = p;
                    },
                },
                'Choose…',
            );
        const save = async () => {
            try {
                await this.page.engine.setGame(root.value, user.value);
                this.page.status = await this.page.engine.status();
                this.render();
            } catch (err) {
                note.textContent = String(err?.message ?? err);
            }
        };
        return h(
            'form',
            {
                class: 'game-form',
                onsubmit: e => {
                    e.preventDefault();
                    save();
                },
            },
            h('p', {}, "NWN Bake needs Neverwinter Nights: Enhanced Edition. It didn't find the game: choose its folder."),
            h('label', {}, 'Game folder ', root, ' ', pick(root, "The game's folder")),
            h('label', {}, 'User folder ', user, ' ', pick(user, 'The user folder')),
            h('button', { type: 'submit' }, 'Use these folders'),
            note,
        );
    }

    /** The buttons that open a module, a path field, and the recent modules. */
    opener(s) {
        const path = h('input', { type: 'text', size: 70, placeholder: 'A .mod, a module folder, a nasher project or an .are file' });
        const choose = (what, title, label) =>
            h(
                'button',
                {
                    type: 'button',
                    onclick: async () => {
                        const p = await this.page.engine.pick(what, title);
                        if (p) this.open(p);
                    },
                },
                label,
            );
        const recent = s.settings.recent.length
            ? h(
                  'div',
                  {},
                  h('h3', {}, 'Recent'),
                  h(
                      'ul',
                      { class: 'recent' },
                      s.settings.recent.map(r =>
                          h('li', {}, h('button', { type: 'button', class: 'link', onclick: () => this.open(r) }, r)),
                      ),
                  ),
              )
            : null;
        this.note = h('p', { class: 'muted', role: 'status' });
        return h(
            'div',
            { class: 'panel' },
            h(
                'p',
                { class: 'buttons' },
                choose('module', 'A module', 'Open a .mod…'),
                choose('folder', 'A module folder or a nasher project', 'Open a folder or project…'),
                choose('area', 'One area file', 'Open an area file…'),
            ),
            h(
                'form',
                {
                    onsubmit: e => {
                        e.preventDefault();
                        this.open(path.value);
                    },
                },
                path,
                ' ',
                h('button', { type: 'submit' }, 'Open'),
            ),
            this.note,
            recent,
        );
    }

    async open(path) {
        if (!path?.trim()) return;
        if (this.note) this.note.textContent = `Opening ${path}…`;
        const t = performance.now();
        try {
            const info = await this.page.engine.openModule(path);
            this.page.status = await this.page.engine.status();
            this.page.setModule(info);
            toast(`Opened in ${((performance.now() - t) / 1000).toFixed(1)} s: ${info.areas.length} areas`);
        } catch (err) {
            if (this.note) {
                this.note.textContent = String(err?.message ?? err);
                this.note.className = 'error';
            }
        }
    }

    /** The open module's haks, talk table and areas. */
    contents() {
        const m = this.page.module;
        if (!m) return null;
        const missing = m.haks.filter(k => !k.found).length;
        const haks = m.haks.length
            ? h(
                  'ol',
                  { class: 'haks' },
                  m.haks.map(k => h('li', { class: k.found ? '' : 'missing' }, k.name, k.found ? '' : ' (not found)')),
              )
            : h('p', { class: 'muted' }, 'No haks.');
        const tlk = m.tlk
            ? h(
                  'p',
                  {},
                  'Talk table: ',
                  h('code', {}, m.tlk),
                  m.tlk_path ? ` (${m.tlk_path})` : h('span', { class: 'missing' }, ' (not found)'),
              )
            : h('p', { class: 'muted' }, 'No custom talk table.');
        const search = h('input', {
            type: 'search',
            placeholder: 'Search the areas',
            value: this.query,
            'aria-label': 'Search the areas',
            oninput: () => {
                this.query = search.value;
                fill(table.tBodies[0], this.rows(m));
            },
        });
        const table = h(
            'table',
            { class: 'areas' },
            h(
                'thead',
                {},
                h(
                    'tr',
                    {},
                    ['Area', 'Resref', 'Tileset', 'Size', 'Kind', 'Transitions'].map(c => h('th', {}, c)),
                ),
            ),
            h('tbody', {}, this.rows(m)),
        );
        return h(
            'div',
            {},
            h('h3', {}, this.page.moduleName(m)),
            m.warnings.length
                ? h(
                      'ul',
                      { class: 'warnings' },
                      m.warnings.map(w => h('li', {}, w)),
                  )
                : null,
            h(
                'div',
                { class: 'columns' },
                h('div', {}, h('h4', {}, `Haks, in load order (${m.haks.length}${missing ? `, ${missing} not found` : ''})`), haks, tlk),
                h(
                    'div',
                    { class: 'grow' },
                    h('h4', {}, `Areas (${m.areas.length}) `, h('a', { href: '#atlas' }, 'Atlas'), ' ', search),
                    h('div', { class: 'scroll' }, table),
                ),
            ),
        );
    }

    rows(m) {
        const q = this.query.trim().toLowerCase();
        return m.areas
            .filter(a => !q || `${a.name ?? ''} ${a.resref} ${a.tileset}`.toLowerCase().includes(q))
            .map(a =>
                h(
                    'tr',
                    { class: a.error ? 'failed' : '' },
                    h('td', {}, h('a', { href: `#area/${encodeURIComponent(a.resref)}` }, a.name ?? a.resref)),
                    h('td', {}, h('code', {}, a.resref)),
                    h('td', {}, a.tileset),
                    h('td', {}, `${a.tiles[0]}x${a.tiles[1]}`),
                    h('td', {}, a.error ?? a.kind),
                    h('td', {}, String(a.links.length)),
                ),
            );
    }
}

/** Screen 1 in the page's bar (screens.js). */
export const screen = { id: 'module', title: 'Module', order: 10, create: (page, el) => new ModuleScreen(page, el) };
