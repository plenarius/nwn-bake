// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The page's engine object (DESIGN-app.md, question 6): every job goes through it. Two sides with the same methods:
//
// - Desktop: the app's Tauri commands (app/src/), the library on the app's worker threads, and a `job-area` event per area.
// - Browser: a Worker (worker.js) that runs nwn-bake built for WASI, one request a run, the requests `serve` takes
//   (docs/serve.md). The page then needs no app: it loads as a plain static page.
//
// The methods every screen shares are here: status(), pick(what, title), setGame(root, user), setSettings({ jobs, cache_mb }),
// openModule(path), startJob(spec), cancelJob(id), jobs(), on(event, fn), url(out, file), bytes(out, file); the browser's side
// also gameModule(path), cacheSize() and clearCache(). `spec` is { kind: 'atlas' | 'area' | 'publish', areas: [resref] or null
// for all, request: serve's area_iso fields }.
//
// A screen's own methods are in the screen's file (its `screen.engine`, screens.js), one set for each side; `addMethods` puts
// them on the engine as the page starts, so a new screen's calls need no change here.

/** The engine for this page: the desktop's when the app's bridge is there, else the browser's. */
export function createEngine() {
    const tauri = globalThis.__TAURI__;
    return tauri?.core ? new DesktopEngine(tauri) : new BrowserEngine();
}

/** Puts a screen's own engine methods (`screen.engine.desktop` or `.browser`, for the engine's side) on `engine`. Both sides
 *  must name the same methods, and no two screens the same one. */
export function addMethods(engine, screen) {
    const desktop = Object.keys(screen.engine?.desktop ?? {});
    const browser = Object.keys(screen.engine?.browser ?? {});
    const odd = [...desktop.filter(m => !browser.includes(m)), ...browser.filter(m => !desktop.includes(m))];
    if (odd.length) throw new Error(`screen ${screen.id}: ${odd.join(', ')} must be on both sides of its engine`);
    for (const [name, fn] of Object.entries(screen.engine?.[engine.side] ?? {})) {
        if (name in engine) throw new Error(`screen ${screen.id}: the engine already has ${name}`);
        engine[name] = fn.bind(engine);
    }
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
        // (The folder picker asks "let the site view files?"; the folder field below makes the browser call it an upload.)
        if (folder && globalThis.showDirectoryPicker) {
            let dir;
            try {
                dir = await globalThis.showDirectoryPicker({ id: what, mode: 'read' });
            } catch (err) {
                if (err?.name === 'AbortError') return null;
                throw err;
            }
            return this.mountFolder(what, dir.name, await handleFiles(dir));
        }
        const files = await chooseFiles(folder ? null : '.mod,.nwm,.erf', title, folder);
        if (!files?.length) return null;
        if (!folder) return this.call('mount-module', files[0].name, [{ path: files[0].name, file: files[0] }]);
        const name = files[0].webkitRelativePath.split('/')[0];
        const list = files.map(f => ({ path: f.webkitRelativePath.split('/').slice(1).join('/'), file: f }));
        return this.mountFolder(what, name, list);
    }

    /** A file or folder dropped on the page (`DataTransferItem.webkitGetAsEntry()`, taken in the drop event): no browser asks
     *  anything for it. `what`: `module` (a `.mod` or a module folder) or `folder` (the game's folder, else a user folder).
     *  Answers what `pick` would, with `what` set to what it was taken for. */
    async drop(what, entry) {
        if (!entry) return null;
        if (entry.isFile) {
            if (what !== 'module') throw new Error(`${entry.name} is a file: drop a folder here.`);
            const file = await new Promise((ok, fail) => entry.file(ok, fail));
            return { what: 'module', value: await this.call('mount-module', file.name, [{ path: file.name, file }]) };
        }
        const list = await entryFiles(entry);
        const top = new Set(list.map(f => f.path.split('/')[0]));
        let as = 'module-folder';
        if (what !== 'module') {
            if (list.some(f => f.path === 'data/nwn_base.key') || top.has('lang')) as = 'game';
            else if (['hak', 'tlk', 'override', 'modules', 'nwn.ini'].some(n => top.has(n))) as = 'user';
            else throw new Error(`${entry.name} is neither the game's folder (data/ and lang/) nor a user folder (hak/, tlk/).`);
        }
        return { what: as, value: await this.mountFolder(as, entry.name, list) };
    }

    mountFolder(what, name, list) {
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
/** A folder from showDirectoryPicker as `{ path, file }`, the path from inside it. A File is read only when nwn-bake asks. */
async function handleFiles(dir, prefix = '') {
    const out = [];
    for await (const [name, handle] of dir.entries()) {
        if (handle.kind === 'file') out.push({ path: prefix + name, file: await handle.getFile() });
        else out.push(...(await handleFiles(handle, `${prefix}${name}/`)));
    }
    return out;
}

/** A folder dropped (a FileSystemDirectoryEntry), the same way. */
async function entryFiles(dir, prefix = '') {
    const reader = dir.createReader();
    const out = [];
    for (;;) {
        // (readEntries answers a batch at a time, an empty one at the end.)
        const batch = await new Promise((ok, fail) => reader.readEntries(ok, fail));
        if (!batch.length) return out;
        for (const e of batch) {
            if (e.isFile) out.push({ path: prefix + e.name, file: await new Promise((ok, fail) => e.file(ok, fail)) });
            else out.push(...(await entryFiles(e, `${prefix}${e.name}/`)));
        }
    }
}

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
