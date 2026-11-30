// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Screen 6, characters (desktop only): a `.bic` or `.utc` opened, a creature blueprint of the open module, or a character
// described as `scene`'s `character` object, in 3D from `look`'s parts (character-view.js, loaded with three.js when the
// screen opens). A part number changed is made by the app (only
// that part's file is new); a colour changed is drawn here at once from the PLT and the palettes, and kept by the app for the
// portraits. Animations and a time slider; the equipped items not found, by slot; portraits (PNG) and turntables (animated WebP)
// drawn by `scene`.

import { copy, fill, h, toast } from './dom.js';

/** PLT layers in the look's order, with their names in the app's edits. */
const LAYERS = [
    ['skin', 'Skin'],
    ['hair', 'Hair'],
    ['metal1', 'Metal 1'],
    ['metal2', 'Metal 2'],
    ['cloth1', 'Cloth 1'],
    ['cloth2', 'Cloth 2'],
    ['leather1', 'Leather 1'],
    ['leather2', 'Leather 2'],
    ['tattoo1', 'Tattoo 1'],
    ['tattoo2', 'Tattoo 2'],
];

/** Body and armour parts as the models name them, with a name for people. */
const PARTS = [
    ['neck', 'Neck'],
    ['chest', 'Chest'],
    ['belt', 'Belt'],
    ['pelvis', 'Pelvis'],
    ['shor', 'Right shoulder'],
    ['shol', 'Left shoulder'],
    ['bicepr', 'Right bicep'],
    ['bicepl', 'Left bicep'],
    ['forer', 'Right forearm'],
    ['forel', 'Left forearm'],
    ['handr', 'Right hand'],
    ['handl', 'Left hand'],
    ['legr', 'Right thigh'],
    ['legl', 'Left thigh'],
    ['shinr', 'Right shin'],
    ['shinl', 'Left shin'],
    ['footr', 'Right foot'],
    ['footl', 'Left foot'],
];

/** The description the form starts with. */
const DESCRIBED = { race: 'human', gender: 'male', phenotype: 0, armour: { chest: 5 }, cloak: 1, colours: { cloth1: 41, metal1: 8 } };

export class CharacterScreen {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.state = null;
        this.busy = Promise.resolve();
        page.onModule(() => {
            if (this.built) this.listBlueprints();
        });
    }

    /** `#characters/describe`, `#characters/blueprint/<resref>` or `#characters/file/<path>` opens a character at once; steps
     *  after it (`body=chest:2`, `armour=chest:3`, `colour=cloth1:20`, `pose=walk:0.4`, `portrait=bust`,
     *  `turntable=full`) are done in turn, each
     *  after the one before has drawn: for the smoke test's pictures (NWN_BAKE_APP_SCREEN). */
    show(rest = []) {
        if (!this.built) this.build();
        if (!rest.length || this.page.engine.side !== 'desktop' || this.ran === rest.join('/')) return;
        this.ran = rest.join('/');
        const [from, ...more] = rest;
        const arg = from === 'describe' ? null : more.shift();
        this.open(
            from === 'describe' ? { from, character: DESCRIBED } : from === 'blueprint' ? { from, resref: arg } : { from, path: arg },
        );
        for (const step of more) this.step(step);
    }

    step(step) {
        const [what, value = ''] = step.split('=');
        const [part, n] = value.split(':');
        if (what === 'portrait' || what === 'turntable') {
            this.queue('Drawing', () => {
                this.framing.value = part || 'full';
                return this.pictureNow(what === 'turntable' ? 36 : null);
            });
        } else if (what === 'colour') {
            const layer = LAYERS.findIndex(([k]) => k === part);
            this.queue('Recolouring', async () => {
                const started = performance.now();
                if (layer >= 0) await this.viewer.recolour(this.state.look, layer, Number(n));
                console.info(`recoloured ${part} in ${(performance.now() - started).toFixed(0)} ms`);
                return this.editNow([{ kind: 'colour', part, value: Number(n) }]);
            });
        } else if (what === 'pose') {
            this.queue('Posing', async () => {
                this.anim.value = part;
                this.time.value = Number(n);
                this.timeText.textContent = `${Number(n).toFixed(2)} s`;
                return this.editNow([], part, Number(n));
            });
        } else this.queue('Making the parts', () => this.editNow([{ kind: what, part, value: Number(n) }]));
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
                h('h2', {}, 'Characters'),
                h(
                    'p',
                    { class: 'muted' },
                    'Characters are drawn in the desktop app only: they need a GPU, which the browser build has not got.',
                ),
            );
            return;
        }
        this.blueprints = h('select', { 'aria-label': 'Creature blueprints' });
        this.describeText = h(
            'textarea',
            { rows: 6, spellcheck: 'false', 'aria-label': 'Description' },
            JSON.stringify(DESCRIBED, null, 1),
        );
        const open = h(
            'div',
            { class: 'panel' },
            h('h3', {}, 'Open'),
            h('div', { class: 'buttons' }, h('button', { type: 'button', onclick: () => this.openFile() }, 'A .bic or .utc file…')),
            h(
                'label',
                {},
                "The module's creatures ",
                this.blueprints,
                ' ',
                h('button', { type: 'button', onclick: () => this.openBlueprint() }, 'Open'),
            ),
            h('label', {}, 'Described (', h('code', {}, 'scene'), "'s character)", this.describeText),
            h('button', { type: 'button', onclick: () => this.openDescribed() }, 'Describe'),
        );
        this.partsPanel = h('div', { class: 'panel', hidden: true });
        this.coloursPanel = h('div', { class: 'panel', hidden: true });
        this.missingPanel = h('div', { class: 'panel', hidden: true });
        this.picturePanel = this.pictureForm();
        this.view = h('div', { class: 'viewer' });
        this.anim = h('select', { 'aria-label': 'Animation', onchange: () => this.pose(this.anim.value, 0) });
        this.time = h('input', { type: 'range', min: 0, max: 1, step: 0.01, value: 0, 'aria-label': 'Time' });
        this.timeText = h('span', { class: 'muted time' }, '0.00 s');
        this.time.addEventListener('input', () => {
            this.timeText.textContent = `${Number(this.time.value).toFixed(2)} s`;
        });
        this.time.addEventListener('change', () => this.pose(null, Number(this.time.value)));
        this.note = h('p', { class: 'muted' }, 'Open a character.');
        this.command = h('code', { class: 'command' });
        fill(
            this.el,
            h('div', { class: 'toolbar' }, h('h2', {}, 'Characters'), this.note),
            h(
                'div',
                { class: 'columns characters' },
                h('div', { class: 'side' }, open, this.missingPanel, this.partsPanel, this.coloursPanel),
                h(
                    'div',
                    { class: 'grow stage' },
                    h(
                        'div',
                        { class: 'toolbar' },
                        h('label', {}, 'Animation ', this.anim),
                        h('label', { class: 'grow' }, 'Time ', this.time, ' ', this.timeText),
                        h('button', { type: 'button', onclick: () => this.viewer?.frame() }, 'Frame'),
                    ),
                    this.view,
                    h('p', { class: 'muted' }, 'The same from the command line: ', this.command),
                    this.picturePanel,
                ),
            ),
        );
        // (three.js is loaded when the screen opens; every call waits for it.)
        this.busy = import('./character-view.js').then(({ CharacterView }) => {
            this.viewer = new CharacterView(this.view, (dir, file) => this.page.engine.url(dir, file));
            if (this.viewer.error) this.view.append(h('p', { class: 'error' }, this.viewer.error));
        });
        this.listBlueprints();
    }

    async listBlueprints() {
        let list = [];
        try {
            if (this.page.module) list = await this.page.engine.character('blueprints');
        } catch (err) {
            this.say(String(err?.message ?? err), true);
        }
        fill(
            this.blueprints,
            list.length
                ? list.map(b => h('option', { value: b.resref }, b.name ? `${b.name} (${b.resref})` : b.resref))
                : h('option', { value: '' }, this.page.module ? 'none in this module' : 'open a module first'),
        );
        this.blueprints.disabled = !list.length;
        if (this.chosen) this.blueprints.value = this.chosen;
    }

    /** Runs the app's calls one after another, so an edit never overtakes the one before it. */
    queue(what, fn) {
        this.busy = this.busy.then(async () => {
            this.say(`${what}…`);
            try {
                await fn();
            } catch (err) {
                this.say(String(err?.message ?? err), true);
            }
        });
        return this.busy;
    }

    async openFile() {
        const path = await this.page.engine.pick('character', 'A character (.bic) or creature blueprint (.utc)');
        if (path) this.open({ from: 'file', path });
    }

    openBlueprint() {
        if (this.blueprints.value) this.open({ from: 'blueprint', resref: this.blueprints.value });
    }

    openDescribed() {
        let character;
        try {
            character = JSON.parse(this.describeText.value);
        } catch (err) {
            this.say(`The description isn't JSON: ${err.message}`, true);
            return;
        }
        this.open({ from: 'describe', character });
    }

    open(source) {
        // (The list may still be loading: it picks this one when it fills.)
        if (source.from === 'blueprint') {
            this.chosen = source.resref;
            this.blueprints.value = source.resref;
        }
        return this.queue('Opening', async () => {
            const s = await this.page.engine.character('open', { source });
            await this.take(s, true);
        });
    }

    /** Part numbers and colours to the app, which answers the look again. */
    edit(edits, anim = null, t = null) {
        return this.queue('Making the parts', () => this.editNow(edits, anim, t));
    }

    async editNow(edits, anim = null, t = null) {
        const s = await this.page.engine.character('edit', { edits, anim, t });
        await this.take(s, false);
    }

    pose(anim, t) {
        if (anim) {
            const a = this.state?.anims.find(([n]) => n === anim);
            this.time.max = a ? Math.max(0.01, a[1]).toFixed(2) : 1;
            this.time.value = 0;
            this.timeText.textContent = '0.00 s';
        }
        this.edit([], anim, t);
    }

    async take(s, fresh) {
        this.state = s;
        await this.viewer.show(s.look, s.dir);
        if (fresh) this.viewer.frame();
        this.say(`${s.label}: ${s.look.parts.length + 1} parts, ${s.made} made, in ${s.seconds.toFixed(2)} s`);
        this.command.textContent = s.command;
        if (fresh) {
            fill(
                this.anim,
                s.anims.map(([n, len]) => h('option', { value: n, selected: n === s.look.anim }, `${n} (${len.toFixed(2)} s)`)),
            );
            const a = s.anims.find(([n]) => n === s.look.anim);
            this.time.max = a ? Math.max(0.01, a[1]).toFixed(2) : 1;
        }
        this.showParts();
        this.showColours();
        this.showMissing();
        for (const p of [this.partsPanel, this.coloursPanel, this.missingPanel]) p.hidden = false;
    }

    showParts() {
        const f = this.state.fields;
        const num = (value, edit, max = 255) =>
            h('input', {
                type: 'number',
                min: 0,
                max,
                value,
                onchange: e => this.edit([{ ...edit, value: Number(e.target.value) }]),
            });
        const rows = [h('tr', {}, h('th', {}, 'Head'), h('td', {}, num(f.head, { kind: 'head' })), h('td'))];
        for (const [part, name] of PARTS) {
            rows.push(
                h(
                    'tr',
                    {},
                    h('th', {}, name),
                    h('td', {}, num(f.body[part], { kind: 'body', part })),
                    h('td', {}, f.armour ? num(f.armour[part], { kind: 'armour', part }) : ''),
                ),
            );
        }
        if (f.robe != null) rows.push(h('tr', {}, h('th', {}, 'Robe'), h('td'), h('td', {}, num(f.robe, { kind: 'robe' }))));
        if (f.cloak != null) rows.push(h('tr', {}, h('th', {}, 'Cloak'), h('td'), h('td', {}, num(f.cloak, { kind: 'cloak' }))));
        fill(
            this.partsPanel,
            h('h3', {}, 'Parts'),
            h(
                'table',
                { class: 'parts' },
                h('thead', {}, h('tr', {}, h('th'), h('th', {}, 'Body'), h('th', {}, f.armour ? 'Armour' : ''))),
                h('tbody', {}, rows),
            ),
            f.armour ? null : h('p', { class: 'muted' }, 'It wears no armour: only the body has parts to change.'),
        );
    }

    showColours() {
        const f = this.state.fields;
        const rows = LAYERS.map(([key, name], layer) => {
            if (f.colours[key] == null) return null;
            const input = h('input', {
                type: 'number',
                min: 0,
                max: 175,
                value: f.colours[key],
                'aria-label': name,
            });
            input.addEventListener('change', async () => {
                const n = Math.max(0, Math.min(175, Number(input.value)));
                const started = performance.now();
                await this.viewer.recolour(this.state.look, layer, n);
                this.say(`${name} ${n}: recoloured in ${(performance.now() - started).toFixed(0)} ms`);
                this.edit([{ kind: 'colour', part: key, value: n }]);
            });
            return h('label', { class: 'colour' }, h('span', {}, name), input);
        });
        fill(this.coloursPanel, h('h3', {}, 'Colours'), h('div', { class: 'colours' }, rows));
    }

    showMissing() {
        const s = this.state;
        fill(
            this.missingPanel,
            h('h3', {}, 'Equipped items left off'),
            s.missing_items.length
                ? h(
                      'ul',
                      { class: 'missing-items' },
                      s.missing_items.map(m =>
                          h(
                              'li',
                              {},
                              h('strong', {}, m.slot),
                              `: ${m.resref}`,
                              m.taken_off ? ` (the game takes it off: ${m.taken_off})` : m.error ? ` (${m.error})` : ' (not found)',
                          ),
                      ),
                  )
                : h('p', { class: 'muted' }, 'None: every equipped item was found and is worn.'),
            h('p', { class: 'muted' }, 'Looked for in ', s.looked_in.join(', then '), '.'),
        );
    }

    pictureForm() {
        const select = options =>
            h(
                'select',
                {},
                options.map(([v, t]) => h('option', { value: v }, t)),
            );
        this.framing = select([
            ['full', 'Full'],
            ['bust', 'Bust'],
            ['head', 'Head'],
        ]);
        this.bgKind = select([
            ['transparent', 'Transparent'],
            ['colour', 'Colour'],
        ]);
        this.bgColour = h('input', { type: 'color', value: '#1a1c24', 'aria-label': 'Background colour' });
        this.light = select([
            ['day', 'Day'],
            ['warm', 'Warm'],
            ['cool', 'Cool'],
            ['dusk', 'Dusk'],
        ]);
        this.size = h('input', { type: 'number', min: 64, max: 2048, step: 16, value: 512, 'aria-label': 'Size' });
        this.result = h('div', { class: 'portrait' });
        return h(
            'div',
            { class: 'panel' },
            h('h3', {}, 'Portrait'),
            h(
                'div',
                { class: 'toolbar' },
                h('label', {}, 'Framing ', this.framing),
                h('label', {}, 'Background ', this.bgKind, ' ', this.bgColour),
                h('label', {}, 'Light ', this.light),
                h('label', {}, 'Size ', this.size),
                h('button', { type: 'button', onclick: () => this.picture(null) }, 'Portrait (PNG)'),
                h('button', { type: 'button', onclick: () => this.picture(36) }, 'Turntable (WebP)'),
            ),
            this.result,
        );
    }

    picture(frames) {
        return this.queue(frames ? 'Drawing the turntable' : 'Drawing the portrait', () => this.pictureNow(frames));
    }

    async pictureNow(frames) {
        if (!this.state) throw new Error('Open a character first.');
        const size = Number(this.size.value) || 512;
        const framing = this.framing.value;
        // (A full figure is taller than wide; a head or a bust square.)
        const [width, height] = framing === 'full' ? [Math.round((size * 3) / 4 / 2) * 2, size] : [size, size];
        const picture = {
            framing,
            background: this.bgKind.value === 'colour' ? this.bgColour.value : 'transparent',
            light: this.light.value,
            bounds: this.viewer.bounds() ?? [
                [-0.5, -0.5, 0],
                [0.5, 0.5, 1.8],
            ],
            width,
            height,
            turn: this.viewer.turn(),
            frames,
        };
        {
            const r = await this.page.engine.character('picture', { picture });
            const url = `${await this.page.engine.url('/', r.out)}?${Date.now()}`;
            const cmd = h('code', { class: 'command' }, r.command);
            fill(
                this.result,
                h('img', { src: url, alt: 'The picture', class: 'picture' }),
                h(
                    'div',
                    {},
                    h('p', {}, `${r.width} × ${r.height} in ${r.seconds.toFixed(1)} s: `, h('code', {}, r.out)),
                    h('p', { class: 'muted' }, 'The same from the command line:'),
                    cmd,
                    h(
                        'div',
                        { class: 'buttons' },
                        h('button', { type: 'button', onclick: () => copy(r.command).then(() => toast('Copied')) }, 'Copy the command'),
                        h('button', { type: 'button', onclick: () => this.save(r.out) }, 'Save to a folder…'),
                    ),
                ),
            );
            this.say(`${frames ? 'Turntable' : 'Portrait'} drawn in ${r.seconds.toFixed(1)} s`);
        }
    }

    async save(file) {
        const folder = await this.page.engine.pick('folder', 'Save the picture in');
        if (!folder) return;
        try {
            toast(`Saved ${await this.page.engine.character('save', { file, folder })}`);
        } catch (err) {
            this.say(String(err?.message ?? err), true);
        }
    }
}

/** Screen 6 in the page's bar (screens.js). */
export const screen = {
    id: 'characters',
    title: 'Characters',
    order: 60,
    create: (page, el) => new CharacterScreen(page, el),
    engine: {
        desktop: {
            /** `character(what, args)` calls `character_<what>`. Desktop only: it needs wgpu. */
            character(what, args = {}) {
                return this.core.invoke(`character_${what}`, args);
            },
        },
        browser: {
            character() {
                return Promise.reject(new Error('Characters are drawn in the desktop app only.'));
            },
        },
    },
};
