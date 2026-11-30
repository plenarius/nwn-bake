// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

// The job queue, under every screen: a bar per job from the batch's callback (one event per area), the areas that failed with
// their errors and a retry, cancel, the threads and memory a job may use (`--jobs`, `--cache-mb`) with the README's measurements,
// and the `nwn-bake` command that does the same as each job.

import { copy, fill, h, toast } from './dom.js';

const KINDS = { atlas: 'Atlas', area: 'Area', publish: 'Publish', area3d: '3D', compare: 'Changes' };

export class JobPanel {
    constructor(page, el) {
        this.page = page;
        this.el = el;
        this.list = [];
        this.areaFns = [];
        this.endFns = [];
        // (Events of a job the page doesn't know yet: its first areas can be done before startJob answers.)
        this.early = new Map();
        page.engine.on('job-area', p => (this.byId(p.id) ? this.area(p) : this.keep(p.id, ['area', p])));
        page.engine.on('job', s => (this.byId(s.id) ? this.end(s) : this.keep(s.id, ['end', s])));
    }

    keep(id, e) {
        if (!this.early.has(id)) this.early.set(id, []);
        this.early.get(id).push(e);
    }

    /** Calls `fn(progress, job)` for each area done, and `fn(job)` for each job ended. */
    onArea(fn) {
        this.areaFns.push(fn);
    }

    onEnd(fn) {
        this.endFns.push(fn);
    }

    area(p) {
        const j = this.byId(p.id);
        j.done = Math.max(j.done, p.done);
        // (A comparison learns its count of areas once both versions are open.)
        if (p.total) j.total = p.total;
        if (p.error) j.failed.push([p.area, p.error]);
        for (const fn of this.areaFns) fn(p, j);
        this.later();
    }

    end(s) {
        const i = this.list.findIndex(j => j.id === s.id);
        if (this.list[i]?.total) s.total = this.list[i].total;
        this.list[i] = s;
        if (s.state === 'failed') toast(`${KINDS[s.kind]} job failed: ${s.error ?? ''}`);
        for (const fn of this.endFns) fn(s);
        this.render();
    }

    byId(id) {
        return this.list.find(j => j.id === id) ?? null;
    }

    /** Starts a job (`spec` as the engine takes it) and lists it. Its events that came first are played after the caller has
     *  the job (a task later, so after the caller's own `await`). */
    async start(spec) {
        const s = await this.page.engine.startJob(spec);
        this.add(s);
        return s;
    }

    add(s) {
        this.list.push(s);
        this.render();
        setTimeout(() => {
            for (const [kind, e] of this.early.get(s.id) ?? []) {
                if (kind === 'area') this.area(e);
                else this.end(e);
            }
            this.early.delete(s.id);
        });
    }

    toggle() {
        this.el.hidden = !this.el.hidden;
        this.render();
    }

    later() {
        if (this.timer) return;
        this.timer = setTimeout(() => {
            this.timer = null;
            this.render();
        }, 150);
    }

    render() {
        const running = this.list.filter(j => j.state === 'running').length;
        document.getElementById('jobs-count').textContent = running
            ? `(${running} running)`
            : this.list.length
              ? `(${this.list.length})`
              : '';
        if (this.el.hidden) return;
        fill(
            this.el,
            h('div', { class: 'toolbar' }, h('h2', {}, 'Jobs'), this.settings()),
            [...this.list].reverse().map(j => this.job(j)),
        );
    }

    /** Threads and memory, with what the README measured. */
    settings() {
        const s = this.page.status?.settings;
        if (!s) return null;
        const jobs = h('input', { type: 'number', min: 1, max: this.page.status.cores, value: s.jobs, 'aria-label': 'Threads' });
        const mb = h('input', { type: 'number', min: 0, step: 256, value: s.cache_mb, 'aria-label': 'Cache in MiB' });
        const save = async () => {
            try {
                this.page.status.settings = await this.page.engine.setSettings({ jobs: Number(jobs.value), cache_mb: Number(mb.value) });
                toast('Saved: the next job uses them');
            } catch (err) {
                toast(String(err?.message ?? err));
            }
        };
        return h(
            'form',
            {
                class: 'settings',
                onsubmit: e => {
                    e.preventDefault();
                    save();
                },
            },
            this.page.engine.side === 'browser'
                ? h('span', { class: 'muted' }, 'One area at a time: in a browser nwn-bake runs on one thread.')
                : h('label', {}, 'Areas at a time (--jobs) ', jobs, ` of ${this.page.status.cores} cores`),
            h('label', {}, 'Model and texture caches, MiB (--cache-mb) ', mb),
            h('button', { type: 'submit' }, 'Save'),
            h(
                'p',
                { class: 'muted' },
                'Measured on Linux (README, "Memory"): a 32x32 area peaked at about 1.4 GB; a 40-thread batch of 1,338 areas at 21.5 GB. ' +
                    'The caches are on top of what is being drawn, which grows with the areas at a time. On a small machine, lower the areas ' +
                    'at a time first. The command defaults to 4096 MiB; the app starts at 1024.',
            ),
        );
    }

    job(j) {
        const total = j.total ?? j.areas.length;
        const bar = h('progress', { max: total || 1, value: j.done, 'aria-label': 'Areas done' });
        const cancel =
            j.state === 'running'
                ? h(
                      'button',
                      {
                          type: 'button',
                          onclick: async () => {
                              await this.page.engine.cancelJob(j.id);
                              toast('Cancelling: the areas being drawn finish');
                          },
                      },
                      'Cancel',
                  )
                : null;
        const failed = j.failed.filter(([, e]) => e !== 'cancelled');
        const retry =
            j.state !== 'running' && j.failed.length && j.kind !== 'compare'
                ? h(
                      'button',
                      {
                          type: 'button',
                          onclick: () =>
                              this.start({
                                  kind: j.kind === 'publish' ? 'atlas' : j.kind,
                                  areas: j.failed.map(([a]) => a),
                                  request: j.request,
                              }),
                      },
                      j.state === 'cancelled' ? `Draw the ${j.failed.length} left` : `Retry ${j.failed.length}`,
                  )
                : null;
        const time = j.seconds != null ? ` in ${j.seconds.toFixed(1)} s` : '';
        return h(
            'div',
            { class: `job ${j.state}` },
            h(
                'p',
                {},
                h('strong', {}, `${KINDS[j.kind]} #${j.id}`),
                ` ${j.done} of ${total} areas, ${j.state}${time} `,
                bar,
                ' ',
                cancel,
                ' ',
                retry,
            ),
            j.error ? h('p', { class: 'error' }, j.error) : null,
            failed.length
                ? h(
                      'details',
                      {},
                      h('summary', {}, `${failed.length} failed`),
                      h(
                          'ul',
                          {},
                          failed.map(([a, e]) => h('li', {}, h('code', {}, a), `: ${e}`)),
                      ),
                  )
                : null,
            h(
                'p',
                { class: 'command-line' },
                h('code', {}, j.command),
                ' ',
                h('button', { type: 'button', onclick: () => copy(j.command).then(() => toast('Copied')) }, 'Copy'),
            ),
        );
    }
}
