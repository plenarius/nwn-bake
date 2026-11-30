// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// Runs nwn-bake.wasm once on browser_wasi_shim 0.4.2 (served at /shim/): the picked folder read-only at `mount` (each file read
// a piece at a time from the visitor's disk, as it is asked for), each folder in `outputs` empty in memory, the request in /io.
import { Directory, File, OpenFile, PreopenDirectory, SyncOPFSFile, WASI, WASIProcExit, ConsoleStdout } from '/shim/index.js';

// A picked file as the shim's OPFS file wants its handle: reads with FileReaderSync (a worker may block), never writes.
class BlobHandle {
    constructor(blob) {
        this.blob = blob;
        this.reader = new FileReaderSync();
    }
    getSize() {
        return this.blob.size;
    }
    read(buf, { at }) {
        const bytes = new Uint8Array(this.reader.readAsArrayBuffer(this.blob.slice(at, at + buf.length)));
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

// The folder tree of the picked files (`path` is relative to the folder picked, whose own name comes first).
function tree(files) {
    const root = new Map();
    for (const { path, file } of files) {
        const parts = path.split('/').slice(1);
        let dir = root;
        for (const p of parts.slice(0, -1)) {
            if (!dir.has(p)) dir.set(p, new Map());
            dir = dir.get(p);
        }
        dir.set(parts.at(-1), new SyncOPFSFile(new BlobHandle(file), { readonly: true }));
    }
    const build = (m) => new Directory(new Map([...m].map(([k, v]) => [k, v instanceof Map ? build(v) : v])));
    return build(root).contents;
}

// Every file under `dir`, by its path from `prefix`.
function collect(dir, prefix, out) {
    for (const [name, entry] of dir.contents) {
        if (entry instanceof Directory) collect(entry, `${prefix}/${name}`, out);
        else if (entry instanceof File) out[`${prefix}/${name}`] = entry.data;
    }
    return out;
}

onmessage = async (e) => {
    const { mount, files, request, outputs } = e.data;
    const t0 = performance.now();
    const module = await WebAssembly.compileStreaming(fetch('/nwn-bake.wasm'));
    const t1 = performance.now();
    const io = new PreopenDirectory('/io', new Map([['request.json', new File(new TextEncoder().encode(request))]]));
    const outs = outputs.map((o) => new PreopenDirectory(o, new Map()));
    let stderr = '';
    const fds = [
        new OpenFile(new File([])),
        ConsoleStdout.lineBuffered((l) => console.log(l)),
        ConsoleStdout.lineBuffered((l) => {
            stderr += `${l}\n`;
        }),
        new PreopenDirectory(mount, tree(files)),
        io,
        ...outs,
    ];
    const args = ['nwn-bake', 'wasi-request', '/io/request.json', '/io/answer.json', ...(e.data.args ?? [])];
    const wasi = new WASI(args, [], fds, { debug: false });
    const instance = await WebAssembly.instantiate(module, { wasi_snapshot_preview1: wasi.wasiImport });
    const t2 = performance.now();
    let exit = 0;
    try {
        exit = wasi.start(instance);
    } catch (err) {
        if (!(err instanceof WASIProcExit)) {
            stderr += `${err}\n`;
            exit = -1;
        } else exit = err.code;
    }
    const t3 = performance.now();
    const answerFile = io.dir.contents.get('answer.json');
    const answer = answerFile ? new TextDecoder().decode(answerFile.data) : '';
    const out = {};
    outs.forEach((d, i) => collect(d.dir, outputs[i], out));
    postMessage({ answer, stderr, exit, outputs, files: out, compileMs: Math.round(t1 - t0), runMs: Math.round(t3 - t2) });
};
