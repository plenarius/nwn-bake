// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The browser's engine (DESIGN-app.md, decision 6): a Worker that runs nwn-bake built for WASI (`nwn-bake.wasm`, beside the page)
// through browser_wasi_shim, one request a run (`nwn-bake wasi-request`, docs/serve.md "One request a run"), and answers the same
// calls as the desktop's commands (engine.js).
//
// What nwn-bake sees:
// - `/game`: the game folder the visitor picked (NWN_ROOT, `--root /game`); `/user`: the user folder, when one was picked;
// - `/module/<id>/<name>`: a module picked (a file, or a module folder);
// - `/cache`: the site's private storage (OPFS), kept across visits: `area-iso/` (the pictures' cache) and `out/` (each job's
//   pictures and manifests, as the desktop keeps them in its cache folder). Only `area-iso/v1/files.json`, the memory of the game
//   files' digests, is never stored: browser_wasi_shim gives every file the time 0, so a hak changed without changing size
//   would keep its old digest. It is kept for this visit only, in memory;
// - `/site/<job>`: a site being published, in memory until it is zipped or written to the folder picked.
// Picked files are read a piece at a time as nwn-bake asks (FileReaderSync), never copied in whole: an install is gigabytes.

import {
    ConsoleStdout,
    Directory,
    File,
    OpenFile,
    PreopenDirectory,
    SyncOPFSFile,
    WASI,
    WASIProcExit,
} from '../vendor/browser_wasi_shim/index.js';
import { zip } from './zip.js';

const enc = new TextEncoder();
const dec = new TextDecoder();
/** The cache's file that stays in memory (see the top). */
const VISIT_ONLY = 'area-iso/v1/files.json';

/** A file (picked, or in OPFS) as the shim's OPFS file wants its handle: read a piece at a time, never written. */
class BlobHandle {
    constructor(blob) {
        this.blob = blob;
    }
    getSize() {
        return this.blob.size;
    }
    read(buf, { at }) {
        const bytes = new Uint8Array(new FileReaderSync().readAsArrayBuffer(this.blob.slice(at, at + buf.length)));
        buf.set(bytes);
        return bytes.length;
    }
    write() {
        throw new Error('read only');
    }
    truncate() {
        throw new Error('read only');
    }
    flush() {}
}

const lazy = blob => new SyncOPFSFile(new BlobHandle(blob), { readonly: true });

/** A picked folder's files (`{ path, file }`, the path from inside the folder picked) as a tree of Directories. */
function treeOf(files) {
    const root = new Directory(new Map());
    for (const { path, file } of files) {
        const parts = path.split('/').filter(Boolean);
        let dir = root;
        for (const p of parts.slice(0, -1)) {
            if (!dir.contents.has(p)) dir.contents.set(p, new Directory(new Map()));
            dir = dir.contents.get(p);
        }
        dir.contents.set(parts.at(-1), lazy(file));
    }
    return root;
}

const state = {
    game: null,
    gameName: null,
    user: null,
    userName: null,
    modules: new Map(),
    module: null,
    moduleInfo: null,
    settings: { root: null, user: null, jobs: 1, cache_mb: 512, recent: [] },
    jobs: [],
    cancelled: new Set(),
    cache: new Directory(new Map()),
    site: new Directory(new Map()),
    saves: new Map(),
    next: 0,
};
let program = null;

const log = text => self.postMessage({ kind: 'log', text });
const emit = (name, payload) => self.postMessage({ kind: 'event', name, payload });

// ---------------------------------------------------------------------------------------------------------------------------------
// The cache in OPFS: read into the tree at the start (each file read when nwn-bake opens it), written back after each run.

/** For each Directory of the cache: the names OPFS has in it. For each file written: the bytes OPFS has. */
const known = new WeakMap();
const stored = new WeakMap();
let opfs = null;

async function loadDir(handle, path) {
    const dir = new Directory(new Map());
    for await (const [name, entry] of handle.entries()) {
        const p = path ? `${path}/${name}` : name;
        if (p === VISIT_ONLY) {
            // (Left by an older page: the digests are never trusted across visits.)
            await handle.removeEntry(name).catch(() => {});
            continue;
        }
        dir.contents.set(name, entry.kind === 'directory' ? await loadDir(entry, p) : lazy(await entry.getFile()));
    }
    known.set(dir, new Set(dir.contents.keys()));
    return dir;
}

const cacheReady = (async () => {
    try {
        // (In a folder of its own, `cache`, so nothing else the site keeps is taken for the cache or cleared with it.)
        opfs = await (await navigator.storage.getDirectory()).getDirectoryHandle('cache', { create: true });
        state.cache = await loadDir(opfs, '');
    } catch (err) {
        log(`no private storage, the cache lasts this visit only: ${err?.message ?? err}`);
    }
})();

async function writeFile(dirHandle, name, data) {
    const fh = await dirHandle.getFileHandle(name, { create: true });
    const h = await fh.createSyncAccessHandle();
    try {
        h.truncate(0);
        h.write(data, { at: 0 });
        h.flush();
    } finally {
        h.close();
    }
}

/** Makes OPFS hold what `dir` holds: files new or rewritten written, names gone removed. */
async function persist(dir, handle, path) {
    const had = known.get(dir) ?? new Set();
    for (const name of had) {
        if (!dir.contents.has(name)) await handle.removeEntry(name, { recursive: true }).catch(() => {});
    }
    for (const [name, entry] of dir.contents) {
        const p = path ? `${path}/${name}` : name;
        if (p === VISIT_ONLY) continue;
        if (entry instanceof Directory) await persist(entry, await handle.getDirectoryHandle(name, { create: true }), p);
        else if (entry instanceof File && stored.get(entry) !== entry.data) {
            await writeFile(handle, name, entry.data);
            stored.set(entry, entry.data);
        }
    }
    known.set(dir, new Set([...dir.contents.keys()].filter(n => (path ? `${path}/${n}` : n) !== VISIT_ONLY)));
}

async function save() {
    if (!opfs) return;
    try {
        await persist(state.cache, opfs, '');
    } catch (err) {
        log(`the cache wasn't stored: ${err?.message ?? err}`);
    }
}

/** Files and bytes under `dir` (the file kept for this visit only aside). */
function measure(dir, path = '') {
    let files = 0;
    let bytes = 0;
    for (const [name, entry] of dir.contents) {
        const p = path ? `${path}/${name}` : name;
        if (entry instanceof Directory) {
            const m = measure(entry, p);
            files += m.files;
            bytes += m.bytes;
        } else if (p !== VISIT_ONLY) {
            files += 1;
            bytes += Number(entry.size);
        }
    }
    return { files, bytes };
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Runs.

async function compiled() {
    if (program) return program;
    const url = new URL('../nwn-bake.wasm', import.meta.url);
    try {
        program = await WebAssembly.compileStreaming(fetch(url));
    } catch {
        const res = await fetch(url);
        if (!res.ok) throw new Error(`nwn-bake for the browser (nwn-bake.wasm) isn't beside this page: ${res.status}`);
        program = await WebAssembly.compile(await res.arrayBuffer());
    }
    return program;
}

/** Runs one request (an object as `serve` takes it): its answer, parsed. `user`: give `--user /user` even when no user folder was
 *  picked (an empty one): the requests on the game itself (placeables, textures) need one, the area requests don't. */
async function request(req, { user = false } = {}) {
    await cacheReady;
    const module = await compiled();
    if (!state.game) throw new Error('Choose the game folder first.');
    const io = new PreopenDirectory('/io', new Map([['request.json', new File(enc.encode(JSON.stringify(req)))]]));
    const fds = [
        new OpenFile(new File([])),
        ConsoleStdout.lineBuffered(log),
        ConsoleStdout.lineBuffered(log),
        new PreopenDirectory('/game', state.game.contents),
        new PreopenDirectory('/user', state.user?.contents ?? new Map()),
        new PreopenDirectory('/module', new Map([...state.modules].map(([id, m]) => [id, m.dir]))),
        new PreopenDirectory('/cache', state.cache.contents),
        new PreopenDirectory('/site', state.site.contents),
        io,
    ];
    const args = ['nwn-bake', 'wasi-request', '/io/request.json', '/io/answer.json', '--root', '/game'];
    if (state.user || user) args.push('--user', '/user');
    const env = ['NWN_BAKE_JOBS=1', `NWN_BAKE_CACHE_MB=${state.settings.cache_mb}`];
    const wasi = new WASI(args, env, fds, { debug: false });
    const inst = await WebAssembly.instantiate(module, { wasi_snapshot_preview1: wasi.wasiImport });
    let code = 0;
    try {
        code = wasi.start(inst);
    } catch (err) {
        if (!(err instanceof WASIProcExit)) throw err;
        code = err.code;
    }
    await save();
    const answer = io.dir.contents.get('answer.json');
    if (!answer) throw new Error(`nwn-bake answered nothing (exit ${code})`);
    const v = JSON.parse(dec.decode(answer.data));
    if (v.error) throw new Error(v.error);
    return v;
}

/** The entry at `path` in the worker's folders. */
function entryAt(path) {
    const [, top, ...rest] = path.split('/');
    let entry = { cache: state.cache, site: state.site }[top];
    for (const p of rest.filter(Boolean)) entry = entry?.contents?.get(p);
    return entry ?? null;
}

/** The bytes of a file entry: in memory, or read from its picked or stored file. */
function bytesOf(entry) {
    if (entry instanceof File) return entry.data;
    if (entry instanceof SyncOPFSFile) return new Uint8Array(new FileReaderSync().readAsArrayBuffer(entry.handle.blob));
    return null;
}

/** The bytes of the file at `path`. */
function read(path) {
    const bytes = bytesOf(entryAt(path));
    if (!bytes) throw new Error(`${path}: not there`);
    return bytes;
}

/** A short id of `s` (FNV-1a, 32 bits, hex): folder names for modules and options. */
function shortId(s) {
    let h = 0x811c9dc5;
    for (const b of enc.encode(s)) h = Math.imul(h ^ b, 0x01000193) >>> 0;
    return h.toString(16).padStart(8, '0');
}

/** The command line that does what a job does, as the desktop's (app/src/jobs.rs, `command_line`) writes it. */
function commandLine(spec, out, cache) {
    const word = v => (v !== '' && /^[\w\-./:,=@+#]+$/.test(v) ? v : `'${v.replace(/'/g, "'\\''")}'`);
    const text = v => (v === true ? 'on' : v === false ? 'off' : Array.isArray(v) ? v.join(',') : String(v));
    const w = ['nwn-bake', 'area-iso', state.module.split('/').at(-1), ...(spec.areas ?? ['--all'])];
    const opt = (flag, v) => w.push(`--${flag}`, text(v));
    opt('out', out);
    opt('cache', cache);
    const r = spec.request ?? {};
    const flags = [
        ['views', 'view'],
        ['scale', 'scale'],
        ['quality', 'supersample'],
        ['light', 'light'],
        ['shadows', 'shadows'],
        ['roof', 'roof'],
        ['exposure', 'exposure'],
        ['objects', 'objects'],
        ['background', 'background'],
        ['format', 'format'],
        ['layout', 'layout'],
    ];
    for (const [key, flag] of flags) if (r[key] != null) opt(flag, r[key]);
    if (r.look?.sun != null) opt('sun', r.look.sun);
    if (r.look?.shadow_length != null) opt('shadow-length', r.look.shadow_length);
    opt('jobs', 1);
    opt('cache-mb', state.settings.cache_mb);
    opt('root', state.gameName ?? 'game');
    if (state.userName) opt('user', state.userName);
    return w.map(v => word(String(v))).join(' ');
}

/** The JSON file at `path`, parsed. */
function readJson(path) {
    return JSON.parse(new TextDecoder().decode(read(path)));
}

/** One area of a 3D job: serve's `area_3d` request; its manifest is read back from the worker's folders. */
async function bake3d(job, spec, area) {
    // (Its textures in `<out>/tex`, shared by the module's areas, as `area-3d` keeps them by default.)
    const r = await request({ area_3d: { ...spec.request, module: state.module, areas: [area], out: job.dir, cache: '/cache/area-3d' } });
    const a = r.areas[0];
    if (a.error) throw new Error(a.error);
    return { ...readJson(a.manifest), action: a.action, seconds: a.seconds };
}

async function runJob(job, spec) {
    // (Several areas a run, one game opened for them: a run of one area opens the game again, and on a visit with the pictures
    // kept that takes longer than checking them. The batch grows while a run takes under two seconds, so the first card is quick.)
    let size = 1;
    let i = 0;
    while (i < job.areas.length) {
        const batch = job.areas.slice(i, i + size);
        const started = performance.now();
        let answers;
        if (state.cancelled.has(job.id)) answers = batch.map(() => ({ error: 'cancelled' }));
        else {
            const req = area => ({ area_iso: { ...spec.request, module: state.module, area, out: job.dir, cache: '/cache/area-iso' } });
            try {
                answers =
                    spec.kind === 'area3d'
                        ? await Promise.all(batch.map(a => bake3d(job, spec, a).catch(err => ({ error: String(err?.message ?? err) }))))
                        : await request(batch.map(req));
            } catch (err) {
                answers = batch.map(() => ({ error: String(err?.message ?? err) }));
            }
        }
        const took = (performance.now() - started) / 1000;
        for (const [k, area] of batch.entries()) {
            const m = answers[k] ?? { error: 'no answer' };
            const p = m.error
                ? { action: state.cancelled.has(job.id) ? 'cancelled' : 'failed', error: m.error, manifest: null }
                : { action: m.action, error: null, manifest: m };
            const seconds = { total: took / batch.length, ...(m.seconds ?? { check: 0, scene: 0, render: took / batch.length, write: 0 }) };
            job.done = i + k + 1;
            if (p.error) job.failed.push([area, p.error]);
            emit('job-area', { id: job.id, done: job.done, total: job.areas.length, area, seconds, ...p });
        }
        i += batch.length;
        if (took < 2) size = Math.min(size * 2, 32);
    }
    if (job.kind === 'publish' && !state.cancelled.has(job.id)) {
        try {
            await request({
                site: { module: state.module, out: job.dir, views: spec.request.views, failed: Object.fromEntries(job.failed) },
            });
            await deliver(job, spec.dest);
        } catch (err) {
            job.state = 'failed';
            job.error = String(err?.message ?? err);
        }
        state.site.contents.delete(String(job.id));
    }
    job.seconds = (performance.now() - job.started) / 1000;
    if (job.state === 'running') job.state = state.cancelled.has(job.id) ? 'cancelled' : 'done';
    emit('job', publicJob(job));
}

/** Every file under `dir`, by its path from it. */
function filesOf(dir, prefix = '', out = []) {
    for (const [name, entry] of dir.contents) {
        const p = prefix ? `${prefix}/${name}` : name;
        if (entry instanceof Directory) filesOf(entry, p, out);
        // (A picture the cache had is the cache's own file, linked in.)
        else out.push([p, bytesOf(entry)]);
    }
    return out;
}

/** A published site to where the visitor chose: a folder picked (where the browser lets a page write one), else a zip. */
async function deliver(job, dest) {
    const dir = state.site.contents.get(String(job.id));
    const files = filesOf(dir);
    const handle = dest && dest !== 'zip' ? state.saves.get(dest) : null;
    if (handle) {
        for (const [p, data] of files) {
            const parts = p.split('/');
            let h = handle;
            for (const d of parts.slice(0, -1)) h = await h.getDirectoryHandle(d, { create: true });
            const w = await (await h.getFileHandle(parts.at(-1), { create: true })).createWritable();
            await w.write(data);
            await w.close();
        }
        job.out = handle.name;
        return;
    }
    const name = `${
        state.moduleInfo?.path
            .split('/')
            .at(-1)
            .replace(/\.[^.]*$/, '') ?? 'areas'
    }-site.zip`;
    emit('download', { name, blob: new Blob([zip(files)], { type: 'application/zip' }) });
    job.out = name;
}

const publicJob = j => {
    const { dir, started, ...rest } = j;
    return { ...rest };
};

const calls = {
    status: async () => {
        await cacheReady;
        return {
            version: 'browser',
            game: { root: state.gameName, by: state.game ? 'picked' : null, problem: null },
            settings: state.settings,
            cache_dir: opfs ? "the site's private storage" : 'memory',
            cores: 1,
            module: state.moduleInfo,
            modules: state.game ? modulesIn() : [],
        };
    },
    /** A folder picked: `files` as { path, file }, the path from inside it. Answers the name it is known by. */
    'set-folder': (what, name, files) => {
        const tree = treeOf(files);
        if (what === 'game') {
            if (!tree.contents.get('data')?.contents?.has('nwn_base.key') && !tree.contents.has('lang')) {
                throw new Error(`${name} isn't the game's folder: it has no data/nwn_base.key or lang/.`);
            }
            state.game = tree;
            state.gameName = name;
            state.settings.root = name;
        } else {
            state.user = tree;
            state.userName = name;
            state.settings.user = name;
        }
        return name;
    },
    /** A module: a file, or a folder's files. Answers its path as nwn-bake sees it. */
    'mount-module': (name, files) => {
        const first = files[0]?.file;
        const id = shortId(`${name} ${files.length} ${first?.size ?? 0} ${first?.lastModified ?? 0}`);
        const single = files.length === 1 && !files[0].path.includes('/');
        const dir = single ? new Directory(new Map([[name, lazy(first)]])) : new Directory(new Map([[name, treeOf(files)]]));
        state.modules.set(id, { dir });
        return `/module/${id}/${name}`;
    },
    /** One of the game's own modules (`data/nwm/`, `modules/`), by its path in the game folder. */
    'mount-game-module': path => {
        const parts = path.split('/');
        let entry = state.game;
        for (const p of parts) entry = entry?.contents?.get(p);
        if (!(entry instanceof SyncOPFSFile)) throw new Error(`${path}: not in the game folder`);
        const id = shortId(`game ${path} ${entry.handle.blob.size}`);
        state.modules.set(id, { dir: new Directory(new Map([[parts.at(-1), entry]])) });
        return `/module/${id}/${parts.at(-1)}`;
    },
    'save-folder': handle => {
        const n = `save-${++state.next}`;
        state.saves.set(n, handle);
        return n;
    },
    'set-settings': s => {
        state.settings.cache_mb = s.cache_mb;
        return state.settings;
    },
    'open-module': async path => {
        state.moduleInfo = await request({ module_info: { module: path } });
        state.module = path;
        return state.moduleInfo;
    },
    'start-job': spec => {
        const id = ++state.next;
        const areas = spec.areas ?? state.moduleInfo?.areas.map(a => a.resref) ?? [];
        const options = shortId(JSON.stringify(spec.request));
        const kind = spec.kind === 'atlas' ? 'atlas' : spec.kind === 'area3d' ? '3d' : 'area';
        // (3D jobs share one folder a module, so an area baked before is current.)
        const where = kind === '3d' ? '3d' : `${kind}-${options}`;
        const dir = spec.kind === 'publish' ? `/site/${id}` : `/cache/out/${shortId(state.module)}/${where}`;
        if (spec.kind === 'publish') state.site.contents.set(String(id), new Directory(new Map()));
        const job = {
            id,
            kind: spec.kind,
            areas,
            command:
                kind === '3d'
                    ? `nwn-bake area-3d ${state.module.split('/').at(-1)} ${areas.join(' ')} --out out/3d --cache cache/area-3d --root ${state.gameName ?? 'game'}`
                    : commandLine(spec, spec.kind === 'publish' ? 'site' : `out/${kind}`, 'cache'),
            out: spec.kind === 'publish' ? (spec.dest === 'zip' ? 'a zip file' : 'the folder chosen') : dir,
            dir,
            done: 0,
            state: 'running',
            failed: [],
            error: null,
            seconds: null,
            request: spec.request,
            started: performance.now(),
        };
        state.jobs.push(job);
        // (Each job's areas run one after another, the jobs in turn; the answer is the job as it starts.)
        const before = state.queue ?? Promise.resolve();
        state.queue = before.then(() => runJob(job, spec)).catch(err => log(String(err)));
        return publicJob(job);
    },
    'cancel-job': id => {
        state.cancelled.add(id);
        return true;
    },
    jobs: () => state.jobs.map(publicJob),
    read,
    // (Screen 8's lists: serve's `placeables_index`, written to a file and read back, and `textures_of`.)
    assets_index: async () => {
        await request({ placeables_index: '/site/placeables.json' }, { user: true });
        const placeables = JSON.parse(dec.decode(read('/site/placeables.json')));
        return { module: false, placeables, command: 'nwn-bake placeables placeables.json --root <game>' };
    },
    assets_textures: async ({ row }) => {
        const t = await request({ textures_of: row }, { user: true });
        return { ...t, command: `nwn-bake textures ${row} --root <game>` };
    },
    'cache-size': async () => {
        await cacheReady;
        return { ...measure(state.cache), stored: !!opfs };
    },
    'clear-cache': async () => {
        await cacheReady;
        if (opfs) {
            for await (const name of opfs.keys()) await opfs.removeEntry(name, { recursive: true }).catch(() => {});
        }
        state.cache.contents.clear();
        known.set(state.cache, new Set());
        return measure(state.cache);
    },
};

/** The game's own modules: `data/nwm/*.nwm` and `modules/*.mod`, by their paths in the game folder. */
function modulesIn() {
    const out = [];
    for (const [folder, ext] of [
        ['data/nwm', '.nwm'],
        ['modules', '.mod'],
    ]) {
        let d = state.game;
        for (const p of folder.split('/')) d = d?.contents?.get(p);
        for (const name of d?.contents?.keys() ?? []) if (name.toLowerCase().endsWith(ext)) out.push(`${folder}/${name}`);
    }
    return out.sort();
}

self.onmessage = async ev => {
    const m = ev.data;
    if (m.kind !== 'call') return;
    try {
        const fn = calls[m.what];
        if (!fn) throw new Error(`no call ${m.what}`);
        const value = await fn(...m.args);
        self.postMessage({ kind: 'reply', id: m.id, value });
    } catch (err) {
        self.postMessage({ kind: 'reply', id: m.id, error: String(err?.message ?? err) });
    }
};
