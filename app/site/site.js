// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// A published site's script (NWN Bake, screen 9): the atlas's filter on index.html, and on an area's page its views, its
// transitions as links over the picture and the game point under the pointer on the top view. Each page carries its data in
// <script id="data">, so it works from file:// too. Plain script, no modules: a module can't load from file:// in every browser.

(() => {
    const el = (tag, attrs = {}, ...kids) => {
        const e = document.createElement(tag);
        for (const [k, v] of Object.entries(attrs)) {
            if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
            else if (k === 'class') e.className = v;
            else e.setAttribute(k, v);
        }
        e.append(...kids);
        return e;
    };

    const filter = document.getElementById('filter');
    if (filter) {
        filter.addEventListener('input', () => {
            const q = filter.value.trim().toLowerCase();
            for (const c of document.querySelectorAll('#grid .card')) c.hidden = !!q && !(c.dataset.search ?? '').includes(q);
        });
    }

    const data = document.getElementById('data');
    const main = document.getElementById('area');
    if (!data || !main) return;
    const area = JSON.parse(data.textContent);
    const toPixel = (m, [x, y, z]) => [
        m[0][0] * x + m[0][1] * y + m[0][2] * z + m[0][3],
        m[1][0] * x + m[1][1] * y + m[1][2] * z + m[1][3],
    ];
    const tabs = el('div', { class: 'tabs' });
    const stage = el('div', { class: 'stage' });
    const point = el('code', { class: 'point' });
    const links = el('ul', { class: 'links' });
    for (const l of area.links) {
        const label = `${l.kind} ${l.name ?? l.tag}`;
        links.append(
            el('li', {}, l.to ? el('a', { href: `${l.to}.html` }, `${label} → ${l.to_name ?? l.to}`) : `${label} → ${l.tag} (no area)`),
        );
    }
    const show = v => {
        for (const b of tabs.children) b.classList.toggle('on', b.textContent === v.view);
        const img = el('img', { src: v.file, alt: `${area.name} from ${v.view}`, width: v.width, height: v.height });
        const marks = area.links.map(l => {
            const [x, y] = toPixel(v.matrix, l.at);
            const m = l.to
                ? el('a', { class: 'mark', href: `${l.to}.html`, title: `${l.name ?? l.tag} → ${l.to_name ?? l.to}` })
                : el('span', { class: 'mark dead', title: l.tag });
            m.style.left = `${(x / v.width) * 100}%`;
            m.style.top = `${(y / v.height) * 100}%`;
            return m;
        });
        stage.replaceChildren(img, ...marks);
        point.textContent = v.view === 'top' ? '' : 'The game point is shown on the top view.';
        stage.onmousemove =
            v.view !== 'top'
                ? null
                : e => {
                      const r = img.getBoundingClientRect();
                      const px = ((e.clientX - r.left) / r.width) * v.width;
                      const py = ((e.clientY - r.top) / r.height) * v.height;
                      const m = v.matrix;
                      const det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
                      const u = px - m[0][3];
                      const w = py - m[1][3];
                      const x = (m[1][1] * u - m[0][1] * w) / det;
                      const y = (m[0][0] * w - m[1][0] * u) / det;
                      point.textContent = `${x.toFixed(2)}, ${y.toFixed(2)}`;
                  };
    };
    for (const v of area.views) tabs.append(el('button', { type: 'button', onclick: () => show(v) }, v.view));
    main.append(
        el('div', { class: 'bar' }, tabs, point),
        stage,
        el('h2', {}, 'Transitions'),
        area.links.length ? links : el('p', {}, 'None.'),
    );
    if (area.views.length) show(area.views[0]);
})();
