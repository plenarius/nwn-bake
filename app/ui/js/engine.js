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
// bytes(out, file).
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

/** The browser's side: requests to worker.js, answered one at a time. Built against the WASI entry point's protocol (one
 *  request a run, `serve`'s requests); not yet run against it, since that entry point is being written alongside this page. */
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
    }

    call(what, ...args) {
        const id = ++this.next;
        return new Promise((resolve, reject) => {
            this.waiting.set(id, { resolve, reject });
            // (Picked folders and files are handles, which a Worker can be given.)
            this.worker.postMessage({ kind: 'call', id, what, args });
        });
    }

    status() {
        return this.call('status');
    }

    /** A folder (the game's, a module's) through the browser's folder picker, or a file through a file field: what the worker
     *  is given is the handle, and the path the page uses is the name the worker mounts it at. */
    async pick(what, title) {
        if (what === 'module' || what === 'area') {
            const file = await chooseFile(what === 'module' ? '.mod,.nwm,.erf' : '.are,.json', title);
            return file ? this.call('mount-file', file) : null;
        }
        if (!globalThis.showDirectoryPicker) throw new Error('This browser has no folder picker: use Chrome, Edge or the app.');
        try {
            const dir = await globalThis.showDirectoryPicker({ mode: what === 'save' ? 'readwrite' : 'read' });
            return this.call('mount-folder', dir, what);
        } catch (err) {
            if (err?.name === 'AbortError') return null;
            throw err;
        }
    }

    setGame(root, user) {
        return this.call('set-game', root, user || null);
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

    publish(dest, request) {
        return this.call('start-job', { kind: 'publish', areas: null, request, dest });
    }

    character() {
        return Promise.reject(new Error('Characters are drawn in the desktop app only.'));
    }

    /** The lists of screen 8 through the worker; the rest needs the GPU, which the browser build has not got. */
    objects(what, args = {}) {
        if (what === 'assets_index' || what === 'assets_textures') return this.call(what, args);
        return Promise.reject(new Error('Pictures of objects and scenes need the GPU: they are drawn in the desktop app only.'));
    }

    on(name, fn) {
        if (!this.listeners.has(name)) this.listeners.set(name, []);
        this.listeners.get(name).push(fn);
    }

    async url(out, file) {
        return URL.createObjectURL(new Blob([await this.bytes(out, file)]));
    }

    bytes(out, file) {
        return this.call('read', join(out, file));
    }
}

/** A file from a file field the page makes for the moment; null when none is chosen. */
function chooseFile(accept, title) {
    return new Promise(resolve => {
        const input = document.createElement('input');
        input.type = 'file';
        input.accept = accept;
        input.title = title;
        input.addEventListener('change', () => resolve(input.files?.[0] ?? null));
        input.addEventListener('cancel', () => resolve(null));
        input.click();
    });
}
