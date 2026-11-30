// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The page's screens, a line each, in the order of their files' names (the bar's order is each screen's own `order`). A
// screen's file exports `screen`:
//
// - `id`: its name in the address (`#<id>/...`) and its section's (`screen-<id>`);
// - `title`: its link in the bar; `order`: where the link is (the bar sorts by it);
// - `styles`: its stylesheets beside index.html, if any (one named by two screens loads once);
// - `desktopOnly`: what to call it in the note a browser shows instead, for a screen only the desktop app can show;
// - `create(page, el)`: makes the screen in its section, an object with `el` and, if it has one, `show(rest)` (the address's
//   parts after the id);
// - `engine`: its own engine methods, `{ desktop: {...}, browser: {...} }`, put on the page's engine (engine.js, addMethods).
//
// A new screen is its file, its stylesheet and a line here; the app's side is in app/src/ (README, "Development").

export { screen as area } from './area.js';
export { screen as area3d } from './area3d.js';
export { screen as assets } from './assets.js';
export { screen as atlas } from './atlas.js';
export { screen as changes } from './changes.js';
export { screen as characters } from './characters.js';
export { screen as module } from './open.js';
export { screen as publish } from './publish.js';
export { screen as scene } from './scene.js';
