/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The CLD rack (EFFECTS → CLD; user, 2026-12-11: "a new rack with a new module called a CLD … the Crazy long delay.
 * This device takes in 1 signal and has 4 outputs 15 30 60 and 120 minutes delay outputs", "with an enable").
 *
 *   INPUT    its screen: the flow it delays (green while heard); a click lists the flows
 *   ENABLE   the delay line runs: on, it fills from empty; off, the outputs are silence
 *   FILL     how much of the two hours the line holds
 *   OUTPUTS  15 · 30 · 60 · 120 MIN: green and live once the line holds that long, red with the time to go before
 *
 * The TAP does it (this repo's rust/ → /api/cld): the line is a ring on disk, the outputs MXL flows wbs-cld-<min>.
 */

import { registerApiHover, type ApiTarget } from '../../src/app/api-hover';
import { dotName } from '../../src/views/xtm/lib/dot-name';
import { openDotMenu, dotMenuOpenFrom, closeDotMenu, type DotChoice } from '../../src/views/xtm/lib/dot-select';
import { racks } from '../../src/audio/engine/racks';
import { cld } from './cld';

const esc = (v: unknown): string =>
  String(v ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));
/** 754 s → "12:34", 4000 s → "1:06:40" */
const clock = (s: number): string => {
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), x = Math.floor(s % 60);
  const p = (n: number) => String(n).padStart(2, '0');
  return h ? `${h}:${p(m)}:${p(x)}` : `${m}:${p(x)}`;
};

function moduleHtml(): string {
  const c = cld.c;
  const on = cld.online;
  const idle = on ? '' : ' ir-idle';
  const heard = on && !!c.src && !c.error && c.channels > 0;
  const inName = !on ? 'NO TAP' : c.src ? (c.src_label || c.src) : 'NO INPUT';
  const inTitle = !on ? 'needs the Ward-Beck Audio Tap: it holds the delay line' : c.error || (c.src ? `${c.src_label || c.src} · ${c.channels} ch · ${c.rate / 1000} kHz` : 'Pick the flow to delay');
  const fill = Math.min(1, c.filled_s / Math.max(1, c.max_s));
  const outs = c.taps.map((t) => {
    const txt = t.live ? `${t.min} MIN` : c.enable ? clock(t.starts_in_s) : `${t.min} MIN`;
    const why = !c.enable ? 'ENABLE is off: silence' : t.live ? `live, ${t.min} minutes late (${t.flow})` : `starts in ${clock(t.starts_in_s)} (${t.flow})`;
    return `<div class="cld-row" title="${esc(`${t.label}: ${why}`)}"><i class="cld-lamp${t.live ? ' lit' : ''}"></i>${dotName(txt, 7, '', t.live ? 'green' : 'red')}</div>`;
  }).join('');
  return `<section class="wbs-mod ir-mod cld-mod" data-rack-units="1" aria-label="CLD Crazy Long Delay">
    <div class="wbs-mod-top"><span>WBS</span><i class="wbs-screw"></i><span>CLD</span></div>
    <div class="wbs-mod-does">Crazy Long Delay</div>
    <div class="wbs-mod-grp${idle}" data-title="INPUT">
      <span class="cld-src" data-cld-src role="button" tabindex="0" title="${esc(inTitle)}">${dotName(inName, 8, '', heard ? 'green' : 'red')}</span>
    </div>
    <div class="wbs-mod-grp${idle}">
      <button type="button" class="wbs-key cld-enable${c.enable ? ' active' : ''}" data-cld-enable aria-pressed="${c.enable}" title="${esc(c.enable ? 'The delay line runs: press to stop it (the outputs go silent, the line empties)' : 'Start the delay line: it fills from empty, each output comes live once it holds that long')}">ENABLE</button>
    </div>
    <div class="wbs-mod-grp${idle}" data-title="FILL">
      <div class="cld-fill" title="${esc(`the line holds ${clock(c.filled_s)} of ${clock(c.max_s)}`)}"><i style="height:${(fill * 100).toFixed(1)}%"></i>${MARKS}</div>
    </div>
    <div class="wbs-mod-grp cld-outs${idle}" data-title="OUTPUTS">${outs}</div>
  </section>`;
}
/** the fill gauge's marks at the four outputs (of 120 minutes) */
const MARKS = [15, 30, 60, 120].map((m) => `<b style="bottom:${(m / 120 * 100).toFixed(1)}%"></b>`).join('');

export class CldView {
  constructor(private el: HTMLElement) {}

  build(): this {
    cld.onChange(() => this.render());
    cld.watch(this.el);
    racks.watch(this.el); // the flows for INPUT
    this.render();
    this.el.addEventListener('click', (e) => this.click(e));
    this.el.addEventListener('keydown', (e) => { if ((e.key === 'Enter' || e.key === ' ') && (e.target as HTMLElement).matches('[data-cld-src]')) this.click(e); });
    registerApiHover((el) => this.apiOf(el));
    return this;
  }

  private render(): void {
    if (document.querySelector('.dm-menu')) return;
    this.el.innerHTML = `<div class="wbs-bay ir-bay cld-bay">${moduleHtml()}</div>`;
  }

  private click(e: Event): void {
    const t = e.target as HTMLElement;
    const src = t.closest<HTMLElement>('[data-cld-src]');
    if (src) {
      e.preventDefault();
      if (dotMenuOpenFrom(src)) { closeDotMenu(); return; }
      if (!cld.online) return;
      const choices: DotChoice[] = [{ value: '', label: 'NO INPUT' }, ...racks.flows
        .filter((f) => !f.id.startsWith('wbs-cld-'))
        .map((f) => ({ value: f.id, label: `${f.label || f.id}${f.channels ? ` (${f.channels})` : ''}`, title: `${f.id} · ${f.rate / 1000} kHz` }))];
      openDotMenu(src, choices, cld.c.src, (v) => cld.set({ src: v }), undefined, 'CLD input');
      return;
    }
    if (t.closest('[data-cld-enable]')) cld.set({ enable: !cld.c.enable });
  }

  private apiOf(el: Element): ApiTarget | null {
    if (!this.el.contains(el)) return null;
    const h = el as HTMLElement;
    const module = 'CLD Crazy Long Delay', does = 'One input, four outputs 15, 30, 60 and 120 minutes late (MXL flows wbs-cld-15 … -120)';
    if (h.dataset?.cldSrc !== undefined) return { module, does, control: 'INPUT', value: cld.c.src || 'nothing', range: 'an MXL flow id; "" nothing', method: 'POST', path: '/api/cld', body: { src: cld.c.src || '<flow id>' }, read: '/api/cld → .src' };
    if (h.dataset?.cldEnable !== undefined) return { module, does, control: 'ENABLE', value: String(cld.c.enable), range: 'true | false', method: 'POST', path: '/api/cld', body: { enable: !cld.c.enable }, read: '/api/cld → .enable' };
    return null;
  }
}
