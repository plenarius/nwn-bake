// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The page's theme: the system's (light or dark, as the system says), or Light or Dark whatever it says. A plain script, not a
// module, so it runs before the first paint; the choice is kept in the page's storage, on the desktop and in a browser alike.
(() => {
    const KEY = 'nwn-bake-theme';
    const CHOICES = [
        ['system', 'System'],
        ['light', 'Light'],
        ['dark', 'Dark'],
    ];
    const read = () => {
        try {
            const v = localStorage.getItem(KEY);
            return CHOICES.some(([id]) => id === v) ? v : 'system';
        } catch {
            return 'system';
        }
    };
    const apply = choice => {
        if (choice === 'system') document.documentElement.removeAttribute('data-theme');
        else document.documentElement.setAttribute('data-theme', choice);
    };
    apply(read());
    document.addEventListener('DOMContentLoaded', () => {
        const select = document.getElementById('theme');
        if (!select) return;
        for (const [id, label] of CHOICES) select.add(new Option(label, id));
        select.value = read();
        select.addEventListener('change', () => {
            try {
                localStorage.setItem(KEY, select.value);
            } catch {
                // (Storage refused: the choice lasts until the window closes.)
            }
            apply(select.value);
        });
    });
})();
