// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The app's page in a browser (DESIGN-app.md, decision 6), driven as a visitor drives it, in headless Chromium: pick the game
// folder (and the user folder), open a module, wait for the atlas, draw one area, publish as a zip; twice, the second visit with
// the first one's private storage (OPFS), to time what the cache saves. Writes a screenshot of each screen, the site's zip and
// `timings.json` into OUT.
//
// Usage: node app.mjs --site <scripts/pack-browser.sh's folder> --game <game folder> [--user <user folder>]
//          (--module <.mod or .nwm file> | --game-module <path in the game folder, e.g. data/nwm/Chapter1.nwm>)
//          [--area <resref>] --out <OUT> [--visits 2]
// Needs playwright-core 1.49 (NODE_PATH, or installed beside it) and its Chromium.
import { createServer } from 'node:http';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { extname, join, normalize } from 'node:path';

const argv = process.argv.slice(2);
const opt = name => {
    const i = argv.indexOf(`--${name}`);
    return i >= 0 ? argv[i + 1] : undefined;
};
for (const need of ['site', 'game', 'out']) if (!opt(need)) throw new Error(`--${need} is needed (see the top of app.mjs)`);
const out = opt('out');
mkdirSync(out, { recursive: true });
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml' };
const server = createServer((req, res) => {
    const path = normalize(new URL(req.url, 'http://x').pathname).replace(/^(\.\.[/\\])+/, '');
    const file = join(opt('site'), path === '/' ? 'index.html' : path);
    try {
        const body = readFileSync(file);
        res.writeHead(200, { 'content-type': types[extname(file)] ?? 'application/octet-stream' });
        res.end(body);
    } catch {
        res.writeHead(404).end();
    }
});
await new Promise(ok => server.listen(0, '127.0.0.1', ok));
const base = `http://127.0.0.1:${server.address().port}/`;
const { chromium } = createRequire(import.meta.url)('playwright-core');
const profile = join(out, 'profile');
rmSync(profile, { recursive: true, force: true });

const timings = [];
const s = ms => Math.round(ms) / 1000;

async function pick(page, button, path) {
    const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.getByRole('button', { name: button }).click()]);
    await chooser.setFiles(path);
}

/** Until no job is running (the job button's count says so). */
async function jobsDone(page, timeout) {
    await page.waitForFunction(() => !document.getElementById('jobs-count').textContent.includes('running'), null, { timeout, polling: 250 });
}

async function visit(n) {
    const ctx = await chromium.launchPersistentContext(profile, {
        headless: true,
        // (WebGL for the 3D screen with no GPU: SwiftShader.)
        args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader'], viewport: { width: 1280, height: 820 }, acceptDownloads: true });
    // (A folder picker no headless browser can answer: a folder of the site's private storage stands in for the one picked.)
    await ctx.addInitScript(() => {
        window.showDirectoryPicker = async () => (await navigator.storage.getDirectory()).getDirectoryHandle('published', { create: true });
    });
    const page = ctx.pages()[0] ?? (await ctx.newPage());
    page.on('console', m => {
        if (m.type() === 'error' || /failed|error/i.test(m.text())) console.log(`page: ${m.text()}`);
    });
    page.on('pageerror', e => console.log(`page error: ${e.message}`));
    const t = { visit: n };
    const shot = name => page.screenshot({ path: join(out, `visit${n}-${name}.png`) });
    let t0 = performance.now();
    await page.goto(base);
    await page.getByRole('button', { name: 'Choose the game folder…' }).waitFor();
    await pick(page, 'Choose the game folder…', opt('game'));
    await page.getByText('(picked)').waitFor();
    if (opt('user')) {
        await pick(page, 'Choose the user folder…', opt('user'));
        await page.getByText('User folder:').waitFor();
    }
    t.pick_s = s(performance.now() - t0);
    await page.getByText(/Kept in this browser|keeps nothing/).waitFor();
    t.cache_before = await page.locator('text=/Kept in this browser|keeps nothing/').textContent();
    t0 = performance.now();
    if (opt('module')) await pick(page, 'Open a .mod…', opt('module'));
    else await page.locator(`button[data-module="${opt('game-module')}"]`).click();
    await page.locator('table.areas tbody tr').first().waitFor({ timeout: 300_000 });
    t.open_s = s(performance.now() - t0);
    t.areas = await page.locator('table.areas tbody tr').count();
    // (The atlas starts as the module opens.)
    await shot('1-module');
    await page.goto(`${base}#atlas`);
    await jobsDone(page, 1_800_000);
    t.atlas_s = s(performance.now() - t0 - t.open_s * 1000);
    await page.waitForFunction(() => [...document.querySelectorAll('#screen-atlas img')].every(i => i.complete), null, { timeout: 60_000 });
    t.atlas_cards = await page.locator('#screen-atlas .card').count();
    await shot('2-atlas');
    const area = opt('area') ?? (await page.locator('table.areas tbody tr td code').first().textContent());
    t0 = performance.now();
    await page.goto(`${base}#area/${encodeURIComponent(area)}`);
    await page.locator('#screen-area').getByText(/^(rendered|cached|current):/).waitFor({ timeout: 900_000 });
    t.area = area;
    t.area_s = s(performance.now() - t0);
    t.area_note = await page.locator('#screen-area').getByText(/^(rendered|cached|current):/).textContent();
    await page.waitForFunction(() => [...document.querySelectorAll('#screen-area img')].every(i => i.complete && i.naturalWidth > 0));
    await shot('3-area');
    t0 = performance.now();
    await page.goto(`${base}#area3d/${encodeURIComponent(area)}`);
    const baked = page.locator('#screen-area3d').getByText(/^(baked|current|cached) in [\d.]+ s/);
    await baked.first().waitFor({ timeout: 900_000 });
    t.area3d_s = s(performance.now() - t0);
    await page.waitForTimeout(1500);
    t.area3d_note = await baked.first().textContent();
    await shot('3-area3d');
    await page.goto(`${base}#publish`);
    await page.getByLabel('Where to').selectOption('zip');
    t0 = performance.now();
    const failed = page
        .getByText(/^The job (failed|cancelled)/)
        .waitFor({ timeout: 1_800_000 })
        .then(async () => {
            throw new Error(`publishing: ${await page.getByText(/^The job/).textContent()}`);
        });
    const [download] = await Promise.all([
        Promise.race([page.waitForEvent('download', { timeout: 1_800_000 }), failed]),
        page.getByRole('button', { name: 'Publish' }).click(),
    ]);
    failed.catch(() => {});
    await download.saveAs(join(out, `visit${n}-${download.suggestedFilename()}`));
    await page.getByText(/^Done in/).waitFor();
    t.publish_s = s(performance.now() - t0);
    t.publish_note = await page.getByText(/^Done in/).textContent();
    await shot('4-publish');
    // (The same site to a folder, where the browser lets a page write one.)
    await page.getByLabel('Where to').selectOption('folder');
    t0 = performance.now();
    await page.getByRole('button', { name: 'Publish' }).click();
    await page.getByText(/^Done in .*published\/index\.html/).waitFor({ timeout: 1_800_000 });
    t.publish_folder_s = s(performance.now() - t0);
    t.publish_folder_files = await page.evaluate(async () => {
        const count = async d => {
            let n = 0;
            for await (const e of d.values()) n += e.kind === 'directory' ? await count(e) : 1;
            return n;
        };
        return count(await (await navigator.storage.getDirectory()).getDirectoryHandle('published'));
    });
    await page.goto(`${base}#module`);
    await page.getByText(/Kept in this browser/).waitFor();
    // (Measured again: the module screen draws it when shown.)
    await page.waitForTimeout(500);
    t.cache_after = await page.locator('text=/Kept in this browser/').textContent();
    await shot('5-cache');
    t.jobs = await page.evaluate(() => document.getElementById('jobs-count').textContent);
    timings.push(t);
    console.log(JSON.stringify(t));
    await ctx.close();
}

try {
    const visits = Number(opt('visits') ?? 2);
    for (let n = 1; n <= visits; n++) await visit(n);
} finally {
    server.close();
    writeFileSync(join(out, 'timings.json'), `${JSON.stringify(timings, null, 2)}\n`);
    rmSync(profile, { recursive: true, force: true });
}
