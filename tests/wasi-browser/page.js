// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The test page's side: hands the picked folder's files and the request to a new worker, one run each, and shows the answer and
// the pictures. `window.bake(request, outputs, args)` is what run.mjs calls.
const $ = (id) => document.getElementById(id);

function run(request, outputs, args) {
    const files = [...$('folder').files].map((f) => ({ path: f.webkitRelativePath, file: f }));
    const worker = new Worker('worker.js', { type: 'module' });
    return new Promise((resolve, reject) => {
        worker.onmessage = (e) => {
            worker.terminate();
            resolve(e.data);
        };
        worker.onerror = (e) => {
            worker.terminate();
            reject(new Error(e.message));
        };
        worker.postMessage({ mount: $('mount').value, files, request, outputs, args });
    });
}

function show(result) {
    $('answer').textContent = `${result.answer}\n${result.stderr}\ncompile ${result.compileMs} ms, run ${result.runMs} ms, exit ${result.exit}`;
    $('pictures').replaceChildren();
    for (const [path, bytes] of Object.entries(result.files)) {
        if (!/\.(webp|png)$/.test(path) || !path.startsWith(result.outputs[0])) continue;
        const img = document.createElement('img');
        img.src = URL.createObjectURL(new Blob([bytes], { type: path.endsWith('.png') ? 'image/png' : 'image/webp' }));
        img.title = path;
        img.style.maxWidth = '30%';
        $('pictures').append(img);
    }
}

window.bake = async (request, outputs, args) => {
    const result = await run(request, outputs, args);
    show(result);
    return result;
};

$('run').onclick = async () => {
    const request = $('request').value;
    const parsed = JSON.parse(request);
    const job = parsed.area_iso ?? parsed.area_iso_key ?? parsed.area_3d ?? {};
    show(await run(request, [job.out, job.cache].filter(Boolean), $('args').value.split(' ').filter(Boolean)));
};
