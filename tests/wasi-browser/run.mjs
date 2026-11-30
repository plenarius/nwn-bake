// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The browser build's proof: runs one request in headless Chromium, in the test page's worker, on a folder picked as a visitor
// picks one, and writes the answer and every file it made under OUT_DIR (to compare with the native build's).
//
// Usage: node run.mjs --wasm nwn-bake.wasm --shim <browser_wasi_shim 0.4.2's dist/> --pick <folder> --mount <path>
//          --request <request.json> --out <OUT_DIR> [--screenshot <png>] [-- nwn-bake arguments...]
// Needs playwright-core 1.49 (NODE_PATH, or installed beside it) and its Chromium.
import { createServer } from 'node:http';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createRequire } from 'node:module';

const argv = process.argv.slice(2);
const dash = argv.indexOf('--');
const extra = dash >= 0 ? argv.slice(dash + 1) : [];
const opt = (name) => {
    const i = argv.indexOf(`--${name}`);
    return i >= 0 && (dash < 0 || i < dash) ? argv[i + 1] : undefined;
};
for (const need of ['wasm', 'shim', 'pick', 'mount', 'request', 'out']) {
    if (!opt(need)) throw new Error(`--${need} is needed (see the top of run.mjs)`);
}
const here = dirname(fileURLToPath(import.meta.url));
const types = { '.html': 'text/html', '.js': 'text/javascript', '.wasm': 'application/wasm' };
const server = createServer((req, res) => {
    const url = new URL(req.url, 'http://x').pathname;
    const file = url === '/nwn-bake.wasm' ? opt('wasm') : url.startsWith('/shim/') ? join(opt('shim'), url.slice(6)) : join(here, url === '/' ? 'index.html' : url.slice(1));
    try {
        const body = readFileSync(file);
        res.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' });
        res.end(body);
    } catch {
        res.writeHead(404).end();
    }
});
await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
const require = createRequire(import.meta.url);
const { chromium } = require('playwright-core');
const browser = await chromium.launch({ headless: true });
try {
    const page = await browser.newPage({ viewport: { width: 1400, height: 1000 } });
    page.on('console', (m) => console.log(`page: ${m.text()}`));
    await page.goto(`http://127.0.0.1:${server.address().port}/`);
    await page.setInputFiles('#folder', opt('pick'));
    await page.fill('#mount', opt('mount'));
    const request = readFileSync(opt('request'), 'utf8');
    const parsed = JSON.parse(request);
    const job = parsed.area_iso ?? parsed.area_iso_key ?? parsed.area_3d ?? {};
    const outputs = [job.out, job.cache].filter(Boolean);
    const result = await page.evaluate(
        async ([r, o, a]) => {
            const res = await window.bake(r, o, a);
            return { ...res, files: Object.fromEntries(Object.entries(res.files).map(([k, v]) => [k, Array.from(v)])) };
        },
        [request, outputs, extra],
    );
    const out = opt('out');
    mkdirSync(out, { recursive: true });
    writeFileSync(join(out, 'answer.json'), result.answer);
    for (const [path, bytes] of Object.entries(result.files)) {
        const to = join(out, 'files', path);
        mkdirSync(dirname(to), { recursive: true });
        writeFileSync(to, Uint8Array.from(bytes));
    }
    console.log(JSON.stringify({ exit: result.exit, compileMs: result.compileMs, runMs: result.runMs, files: Object.keys(result.files).length }));
    if (result.stderr) console.log(result.stderr);
    if (opt('screenshot')) {
        await page.waitForFunction(() => [...document.images].every((i) => i.complete));
        await page.screenshot({ path: opt('screenshot'), fullPage: true });
    }
    process.exitCode = result.exit === 0 ? 0 : 1;
} finally {
    await browser.close();
    server.close();
}
