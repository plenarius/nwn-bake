// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The browser's engine (DESIGN-app.md, question 6): a Worker that runs nwn-bake built for WASI through browser_wasi_shim, one
// request a run, the request on stdin and its answer on stdout, the requests being `serve`'s (docs/serve.md). It answers the same
// calls as the desktop's commands (engine.js).
//
// Not yet run against the program: `nwn-bake wasi-request` (docs/serve.md, "One request a run") landed while this page was
// written. What it assumes:
// - the program is `nwn-bake.wasm` (scripts/build-wasm.sh) beside the page, started as `nwn-bake wasi-request --root /game`
//   (with `--user /user` when a user folder was picked): under WASI the game is only where --root says;
// - the game folder the visitor picks is the preopen `/game` (NWN_ROOT), the user folder `/user` (NWN_HOME), the module
//   `/picked/<n>/<name>`, the output folders `/out/<job>` and the cache `/cache`;
// - `{"module_info": {"module": path}}` answers screen 1's data (`app/src/module.rs`'s Info). serve has no such request yet:
//   the entry point needs it, or the page reads the module itself.
// The game's files are read when nwn-bake opens them (FileReaderSync), not copied in when picked: an install is gigabytes.

import { ConsoleStdout, Directory, File, OpenFile, PreopenDirectory, WASI } from '../vendor/browser_wasi_shim/index.js';

const ENTRY = ['nwn-bake', 'wasi-request', '--root', '/game'];
const enc = new TextEncoder();
const dec = new TextDecoder();

/** A file of a picked folder, read whole the first time nwn-bake opens it. */
class PickedFile extends File {
    constructor(file) {
        super(new ArrayBuffer(0), { readonly: true });
        this.picked = file;
        this.bytes = null;
    }

    get data() {
        if (!this.bytes && this.picked) this.bytes = new Uint8Array(new FileReaderSync().readAsArrayBuffer(this.picked));
        return this.bytes ?? new Uint8Array();
    }

    set data(v) {
        this.bytes = v;
    }

    get size() {
        return BigInt(this.bytes ? this.bytes.byteLength : (this.picked?.size ?? 0));
    }
}

/** A picked folder as a Directory of PickedFiles: listed now, read later. */
async function tree(handle) {
    const contents = new Map();
    for await (const [name, entry] of handle.entries()) {
        contents.set(name, entry.kind === 'directory' ? await tree(entry) : new PickedFile(await entry.getFile()));
    }
    return new Directory(contents);
}

const state = {
    picked: new Map(),
    game: null,
    user: null,
    module: null,
    settings: { root: null, user: null, jobs: 1, cache_mb: 512, recent: [] },
    jobs: [],
    cancelled: new Set(),
    out: new Directory(new Map()),
    cache: new Directory(new Map()),
    next: 0,
};
let program = null;

const log = text => self.postMessage({ kind: 'log', text });
const emit = (name, payload) => self.postMessage({ kind: 'event', name, payload });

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

/** Runs one request: its answer, parsed. */
async function request(req) {
    const module = await compiled();
    const out = [];
    const stdin = new OpenFile(new File(enc.encode(`${JSON.stringify(req)}\n`)));
    const fds = [
        stdin,
        ConsoleStdout.lineBuffered(line => out.push(line)),
        ConsoleStdout.lineBuffered(log),
        new PreopenDirectory('/game', state.game?.contents ?? new Map()),
        new PreopenDirectory('/user', state.user?.contents ?? new Map()),
        new PreopenDirectory('/picked', new Map([...state.picked].map(([k, v]) => [k, v]))),
        new PreopenDirectory('/out', state.out.contents),
        new PreopenDirectory('/cache', state.cache.contents),
    ];
    const env = ['NWN_ROOT=/game', 'NWN_HOME=/user', 'NWN_BAKE_JOBS=1', `NWN_BAKE_CACHE_MB=${state.settings.cache_mb}`];
    const args = state.user ? [...ENTRY, '--user', '/user'] : ENTRY;
    const wasi = new WASI(args, env, fds, { debug: false });
    const inst = await WebAssembly.instantiate(module, { wasi_snapshot_preview1: wasi.wasiImport });
    const code = wasi.start(inst);
    const answer = out.filter(l => l.trim()).at(-1);
    if (!answer) throw new Error(`nwn-bake answered nothing (exit ${code})`);
    const v = JSON.parse(answer);
    if (v.error) throw new Error(v.error);
    return v;
}

/** The file at `path` in the worker's folders. */
function read(path) {
    const [, top, ...rest] = path.split('/');
    const roots = { out: state.out, cache: state.cache };
    let entry = roots[top];
    for (const p of rest) entry = entry?.contents?.get(p);
    if (!(entry instanceof File)) throw new Error(`${path}: not there`);
    return entry.data;
}

/** The JSON file at `path`, parsed. */
function readJson(path) {
    return JSON.parse(new TextDecoder().decode(read(path)));
}

/** One area of a 3D job: serve's `area_3d` request; its manifest is read back from the worker's folders. */
async function bake3d(job, spec, area) {
    const r = await request({
        area_3d: { ...spec.request, module: state.module, areas: [area], out: job.out, tex_dir: '/out/3d-tex', cache: '/cache/area-3d' },
    });
    const a = r.areas[0];
    if (a.error) throw new Error(a.error);
    return { action: a.action, error: null, manifest: readJson(a.manifest), seconds: a.seconds };
}

async function runJob(job, spec) {
    for (const [i, area] of job.areas.entries()) {
        const started = performance.now();
        let p;
        if (state.cancelled.has(job.id)) {
            p = { action: 'failed', error: 'cancelled', manifest: null };
        } else {
            try {
                if (spec.kind === 'area3d') p = await bake3d(job, spec, area);
                else {
                    const m = await request({ area_iso: { ...spec.request, module: state.module, area, out: job.out, cache: '/cache' } });
                    p = { action: m.action, error: null, manifest: m };
                }
            } catch (err) {
                p = { action: 'failed', error: String(err?.message ?? err), manifest: null };
            }
        }
        const total = (performance.now() - started) / 1000;
        const seconds = p.seconds ?? { check: 0, scene: 0, render: total, write: 0, total };
        job.done = i + 1;
        if (p.error) job.failed.push([area, p.error]);
        emit('job-area', { id: job.id, done: i + 1, total: job.areas.length, area, ...p, seconds });
    }
    job.state = state.cancelled.has(job.id) ? 'cancelled' : 'done';
    emit('job', job);
}

const calls = {
    status: () => ({
        version: 'browser',
        game: { root: state.game ? '/game' : null, by: state.game ? 'settings' : null, problem: null },
        settings: state.settings,
        cache_dir: '/cache',
        cores: 1,
        module: state.moduleInfo ?? null,
    }),
    'mount-file': file => {
        const n = String(++state.next);
        state.picked.set(n, new Directory(new Map([[file.name, new PickedFile(file)]])));
        return `/picked/${n}/${file.name}`;
    },
    'mount-folder': async (handle, what) => {
        const n = String(++state.next);
        state.picked.set(n, what === 'save' ? new Directory(new Map()) : await tree(handle));
        return `/picked/${n}`;
    },
    'set-game': (root, user) => {
        const at = p => state.picked.get(p?.split('/')[2]) ?? null;
        state.game = at(root);
        state.user = user ? at(user) : null;
        if (!state.game) throw new Error('Choose the game folder with the button: a browser reads only folders it was given.');
        state.settings.root = root;
        state.settings.user = user;
        return state.settings;
    },
    'set-settings': s => {
        state.settings.cache_mb = s.cache_mb;
        return state.settings;
    },
    'open-module': async path => {
        state.module = path;
        state.moduleInfo = await request({ module_info: { module: path } });
        return state.moduleInfo;
    },
    'start-job': spec => {
        const id = ++state.next;
        const areas = spec.areas ?? state.moduleInfo?.areas.map(a => a.resref) ?? [];
        // (3D jobs share one folder, so an area baked before is current.)
        const out = spec.kind === 'area3d' ? '/out/3d' : `/out/${spec.kind}-${id}`;
        const which = spec.areas ? spec.areas.join(' ') : '--all';
        const command =
            spec.kind === 'area3d'
                ? `nwn-bake area-3d ${state.module} ${which} --out ${out} --tex-dir /out/3d-tex --cache /cache/area-3d`
                : `nwn-bake area-iso ${state.module} ${which} --out ${out} --cache /cache`;
        const job = {
            id,
            kind: spec.kind,
            areas,
            command,
            out,
            done: 0,
            state: 'running',
            failed: [],
            error: null,
            seconds: null,
            request: spec.request,
        };
        state.jobs.push(job);
        // (Each job's areas run one after another; the answer is the job as it starts.)
        queueMicrotask(() => runJob(job, spec));
        return { ...job };
    },
    'cancel-job': id => {
        state.cancelled.add(id);
        return true;
    },
    jobs: () => state.jobs,
    read,
    // (Screen 8's lists: serve's `placeables_index`, written to a file and read back, and `textures_of`.)
    assets_index: async () => {
        await request({ placeables_index: '/out/placeables.json' });
        const placeables = JSON.parse(dec.decode(read('/out/placeables.json')));
        return { module: false, placeables, command: 'nwn-bake placeables placeables.json --root <game>' };
    },
    assets_textures: async ({ row }) => {
        const t = await request({ textures_of: row });
        return { ...t, command: `nwn-bake textures ${row} --root <game>` };
    },
};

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
