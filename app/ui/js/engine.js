// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The page's engine object (DESIGN-app.md, question 6): every job goes through it. Two sides with the same methods:
//
// - Desktop: the app's Tauri commands (app/src/main.rs), the library on the app's worker threads, and a `job-area` event per area.
// - Browser: a Worker (worker.js) that runs nwn-bake built for WASI, one request a run, the requests `serve` takes
//   (docs/serve.md). The page then needs no app: it loads as a plain static page.
//
// Methods: status(), pick(what, title), setGame(root, user), setSettings({ jobs, cache_mb }), openModule(path),
// startJob(spec), cancelJob(id), jobs(), publish(dest, request), character(what, args), on(event, fn), url(out, file),
// bytes(out, file); the browser's side also gameModule(path), cacheSize() and clearCache().
// bytes(out, file); for screen 4 (changes.js) gitRefs(repo), startCompare(spec), comparison(id), comparePictures(id, area),
// savePng(name, bytes).
// `spec` is { kind: 'atlas' | 'area' | 'publish', areas: [resref] or null for all, request: serve's area_iso fields }.
//
// Screens 7 and 8 (assets.js, scene.js) call `objects(what, args)`: `what` is one of OBJECT_CALLS. In the browser only the lists
// (`assets_index`, `assets_textures`) run; the pictures need the GPU (question 6).

/** The desktop's commands for screens 7 and 8 (app/src/objects.rs, app/src/scene.rs). */
export const OBJECT_CALLS = [
    'assets_index',
    'assets_textures',
    'assets_texture',
    'assets_palettes',
    'assets_icons',
    'assets_thumbs',
    'assets_thumbs_cancel',
    'scene_draw',
    'scene_pick',
    'scene_save',
    'scene_load',
    'scene_batch',
    'scene_batch_cancel',
];

/** The engine for this page: the desktop's when the app's bridge is there, else the browser's. */
export function createEngine() {
    const tauri = globalThis.__TAURI__;
    return tauri?.core ? new DesktopEngine(tauri) : new BrowserEngine();
}

/** `out` and `file` as one path: `file` is relative to `out` (a manifest's file names), unless it is absolute. */
export function join(out, file) {
    if (/^([a-zA-Z]:)?[\\/]/.test(file)) return file;
    const sep = out.includes('\\') && !out.includes('/') ? '\\' : '/';
    return `${out.replace(/[\\/]+$/, '')}${sep}${file}`;
}

class DesktopEngine {
    side = 'desktop';

    constructor(tauri) {
        this.core = tauri.core;
        this.event = tauri.event;
    }

    status() {
        return this.core.invoke('status');
    }

    pick(what, title) {
        return this.core.invoke('pick', { what, title });
    }

    setGame(root, user) {
        return this.core.invoke('set_game', { root, user: user || null });
    }

    setSettings({ jobs, cache_mb }) {
        return this.core.invoke('set_settings', { jobs, cacheMb: cache_mb });
    }

    openModule(path) {
        return this.core.invoke('open_module', { path });
    }

    startJob(spec) {
        return this.core.invoke('start_job', { spec });
    }

    cancelJob(id) {
        return this.core.invoke('cancel_job', { id });
    }

    jobs() {
        return this.core.invoke('jobs');
    }

    publish(dest, request) {
        return this.core.invoke('publish', { dest, request });
    }

    /** Screen 6 (characters.js): `character(what, args)` calls `character_<what>`. Desktop only: it needs wgpu. */
    character(what, args = {}) {
        return this.core.invoke(`character_${what}`, args);
    }

    /** One of OBJECT_CALLS, its arguments by name. */
    objects(what, args = {}) {
        return this.core.invoke(what, args);
    }

    gitRefs(repo) {
        return this.core.invoke('git_refs', { repo });
    }

    startCompare(spec) {
        return this.core.invoke('start_compare', { spec });
    }

    comparison(id) {
        return this.core.invoke('comparison', { id });
    }

    comparePictures(id, area) {
        return this.core.invoke('compare_pictures', { id, area });
    }

    /** Saves a PNG the page made; answers where, or null when the person cancels. */
    savePng(name, bytes) {
        return this.core.invoke('save_png', bytes, { headers: { name } });
    }

    /** Calls `fn` with each `job-area` (an area done), `job-stage` (a stage of an area) or `job` (a job ended) event's payload. */
    on(name, fn) {
        this.event.listen(name, e => fn(e.payload));
    }

    /** An address the page can show the picture `file` of folder `out` at. */
    async url(out, file) {
        return this.core.convertFileSrc(join(out, file));
    }

    /** The bytes of `file` in `out` (a depth picture). */
    async bytes(out, file) {
        // (Through the asset protocol: the file in the app's cache folder, not a server.)
        const res = await fetch(this.core.convertFileSrc(join(out, file)));
        if (!res.ok) throw new Error(`${file}: ${res.status}`);
        return new Uint8Array(await res.arrayBuffer());
    }
}

/** The browser's side: requests to worker.js, which runs nwn-bake built for WASI (`wasi-request`), answered one at a time. The
 *  visitor picks the game folder and a module with the browser's own file fields (a folder is read a piece at a time as nwn-bake
 *  asks, never copied); the pictures are kept in the site's private storage (OPFS) across visits. */
class BrowserEngine {
    side = 'browser';

    constructor() {
        this.worker = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
        this.next = 0;
        this.waiting = new Map();
        this.listeners = new Map();
        this.worker.onmessage = ev => {
            const m = ev.data;
            if (m.kind === 'reply') {
                const w = this.waiting.get(m.id);
                this.waiting.delete(m.id);
                if (m.error) w?.reject(new Error(m.error));
                else w?.resolve(m.value);
            } else if (m.kind === 'event') {
                for (const fn of this.listeners.get(m.name) ?? []) fn(m.payload);
            } else if (m.kind === 'log') console.info(`nwn-bake: ${m.text}`);
        };
        // (A site published as a zip comes back as a file to save.)
        this.on('download', ({ name, blob }) => {
            const a = document.createElement('a');
            a.href = URL.createObjectURL(blob);
            a.download = name;
            document.body.append(a);
            a.click();
            a.remove();
            setTimeout(() => URL.revokeObjectURL(a.href), 60_000);
        });
    }

    call(what, ...args) {
        const id = ++this.next;
        return new Promise((resolve, reject) => {
            this.waiting.set(id, { resolve, reject });
            this.worker.postMessage({ kind: 'call', id, what, args });
        });
    }

    status() {
        return this.call('status');
    }

    /** `what`: `game` or `user` (a folder), `module` (a `.mod` or `.nwm`), `module-folder` (a module folder or a nasher project)
     *  or `save` (where to publish: a folder where the browser lets a page write one, else `zip`). Null when nothing is chosen. */
    async pick(what, title) {
        if (what === 'save') {
            if (!globalThis.showDirectoryPicker) return 'zip';
            try {
                return this.call('save-folder', await globalThis.showDirectoryPicker({ mode: 'readwrite' }));
            } catch (err) {
                if (err?.name === 'AbortError') return null;
                throw err;
            }
        }
        const folder = what !== 'module';
        const files = await chooseFiles(folder ? null : '.mod,.nwm,.erf', title, folder);
        if (!files?.length) return null;
        if (!folder) return this.call('mount-module', files[0].name, [{ path: files[0].name, file: files[0] }]);
        const name = files[0].webkitRelativePath.split('/')[0];
        const list = files.map(f => ({ path: f.webkitRelativePath.split('/').slice(1).join('/'), file: f }));
        if (what === 'module-folder') return this.call('mount-module', name, list);
        return this.call('set-folder', what, name, list);
    }

    /** One of the game's own modules, by its path in the game folder (`status().modules`). */
    gameModule(path) {
        return this.call('mount-game-module', path);
    }

    /** The folders are given when picked (`pick('game')`): nothing to set. */
    async setGame() {
        return (await this.status()).settings;
    }

    setSettings(s) {
        return this.call('set-settings', s);
    }

    openModule(path) {
        return this.call('open-module', path);
    }

    startJob(spec) {
        return this.call('start-job', spec);
    }

    cancelJob(id) {
        return this.call('cancel-job', id);
    }

    jobs() {
        return this.call('jobs');
    }

    /** `dest` is what `pick('save')` answered: a folder picked, or `zip`. */
    publish(dest, request) {
        return this.call('start-job', { kind: 'publish', areas: null, request, dest: dest || 'zip' });
    }

    character() {
        return Promise.reject(new Error('Characters are drawn in the desktop app only.'));
    }

    /** The lists of screen 8 through the worker; the rest needs the GPU, which the browser build has not got. */
    objects(what, args = {}) {
        if (what === 'assets_index' || what === 'assets_textures') return this.call(what, args);
        return Promise.reject(new Error('Pictures of objects and scenes need the GPU: they are drawn in the desktop app only.'));
    }

    // (Comparing two versions is the desktop app's for now: the WASI build opens one module a run and has no git.)
    gitRefs() {
        return Promise.reject(new Error('Comparing needs the desktop app for now.'));
    }

    startCompare() {
        return this.gitRefs();
    }

    comparison() {
        return Promise.resolve(null);
    }

    comparePictures() {
        return this.gitRefs();
    }

    /** A download of the picture. */
    async savePng(name, bytes) {
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }));
        a.download = name;
        a.click();
        return name;
    }

    on(name, fn) {
        if (!this.listeners.has(name)) this.listeners.set(name, []);
        this.listeners.get(name).push(fn);
    }

    async url(out, file) {
        const type = file.endsWith('.png') ? 'image/png' : file.endsWith('.webp') ? 'image/webp' : '';
        return URL.createObjectURL(new Blob([await this.bytes(out, file)], { type }));
    }

    bytes(out, file) {
        return this.call('read', join(out, file));
    }

    /** What the cache in the site's private storage holds: `{ files, bytes, stored }`. */
    cacheSize() {
        return this.call('cache-size');
    }

    clearCache() {
        return this.call('clear-cache');
    }
}

/** Files from a file field the page makes for the moment (a folder's, with `folder`); null when none are chosen. */
function chooseFiles(accept, title, folder) {
    return new Promise(resolve => {
        const input = document.createElement('input');
        input.type = 'file';
        if (accept) input.accept = accept;
        if (folder) input.webkitdirectory = true;
        input.title = title;
        input.addEventListener('change', () => resolve(input.files ? [...input.files] : null));
        input.addEventListener('cancel', () => resolve(null));
        input.click();
    });
}
