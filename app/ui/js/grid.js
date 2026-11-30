// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// A virtual grid of cards, as the atlas's: only the rows on screen have elements, so 1,500 placeables make about 40 cards.

import { h } from './dom.js';

export class VirtualGrid {
    /** Cards `w` by `h` pixels; `card(item, i)` makes one; `shown(first, last)` is told which items are on screen. */
    constructor({ w, h: height, gap = 10, card, shown }) {
        Object.assign(this, { w, h: height, gap, make: card, shown });
        this.items = [];
        this.cards = new Map();
        this.spacer = h('div', { class: 'spacer' });
        this.el = h('div', { class: 'atlas', onscroll: () => this.draw() }, this.spacer);
        new ResizeObserver(() => this.draw()).observe(this.el);
    }

    set(items) {
        this.items = items;
        this.el.scrollTop = 0;
        this.draw(true);
    }

    /** The cards on screen made again where `test(item)` holds (a picture arrived). */
    refresh(test) {
        for (const [i, card] of this.cards) {
            if (!test(this.items[i])) continue;
            const fresh = this.make(this.items[i], i);
            fresh.style.cssText = card.style.cssText;
            fresh.dataset.cols = card.dataset.cols;
            card.replaceWith(fresh);
            this.cards.set(i, fresh);
        }
    }

    draw(all = false) {
        if (!this.el.isConnected || this.el.clientWidth === 0) return;
        const { w, h: ch, gap } = this;
        const cols = Math.max(1, Math.floor((this.el.clientWidth - gap) / (w + gap)));
        const rows = Math.ceil(this.items.length / cols);
        this.spacer.style.height = `${rows * (ch + gap) + gap}px`;
        const first = Math.max(0, Math.floor(this.el.scrollTop / (ch + gap)) - 1);
        const last = Math.min(rows, Math.ceil((this.el.scrollTop + this.el.clientHeight) / (ch + gap)) + 1);
        const want = new Set();
        for (let r = first; r < last; r++) for (let c = 0; c < cols; c++) if (r * cols + c < this.items.length) want.add(r * cols + c);
        for (const [i, card] of this.cards) {
            if (all || !want.has(i) || card.dataset.cols !== String(cols)) {
                card.remove();
                this.cards.delete(i);
            }
        }
        for (const i of want) {
            if (this.cards.has(i)) continue;
            const card = this.make(this.items[i], i);
            card.dataset.cols = String(cols);
            card.style.width = `${w}px`;
            card.style.height = `${ch}px`;
            card.style.transform = `translate(${gap + (i % cols) * (w + gap)}px, ${gap + Math.floor(i / cols) * (ch + gap)}px)`;
            this.el.append(card);
            this.cards.set(i, card);
        }
        this.shown?.(first * cols, Math.min(this.items.length, last * cols));
    }
}
