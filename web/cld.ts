/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The CLD, run by the Ward-Beck Audio Tap (this repo's rust/, /api/cld): one input, four outputs 15, 30, 60 and
 * 120 minutes late, an ENABLE. Polled once a second while the rack shows.
 */

import { ShownTimer } from '../../src/modules/visible-loop';

const DAEMON = 'http://localhost:8467';

export interface CldTap { min: number; flow: string; label: string; live: boolean; starts_in_s: number; dbfs: number[] }
export interface Cld {
  enable: boolean; src: string; src_label: string; channels: number; rate: number;
  filled_s: number; max_s: number; taps: CldTap[]; in_dbfs: number[]; error: string;
}

export const MINUTES = [15, 30, 60, 120];
export const fresh = (): Cld => ({
  enable: false, src: '', src_label: '', channels: 0, rate: 0, filled_s: 0, max_s: 7200, in_dbfs: [], error: '',
  taps: MINUTES.map((min) => ({ min, flow: `wbs-cld-${min}`, label: `CLD ${min} MIN`, live: false, starts_in_s: min * 60, dbfs: [] })),
});

class CldState {
  c: Cld = fresh();
  online = false;
  private listeners = new Set<() => void>();
  private shape = '';
  private timer = new ShownTimer(1000, () => void this.poll());
  private busy = false;

  onChange(cb: () => void): () => void { this.listeners.add(cb); return () => this.listeners.delete(cb); }
  private emit(): void { this.listeners.forEach((cb) => cb()); }
  watch(el: Element): void { this.timer.watch(el); }

  async poll(): Promise<void> {
    if (this.busy) return;
    this.busy = true;
    try {
      this.c = await (await fetch(`${DAEMON}/api/cld`, { cache: 'no-store' })).json();
      this.online = true;
    } catch {
      if (this.online) { this.online = false; this.c = fresh(); this.shape = ''; this.emit(); }
      return;
    } finally { this.busy = false; }
    const shape = JSON.stringify(this.c);
    if (shape !== this.shape) { this.shape = shape; this.emit(); }
  }

  /** Send a change; shown at once. */
  set(change: Partial<Pick<Cld, 'enable' | 'src'>>): void {
    if (!this.online) return;
    Object.assign(this.c, change);
    this.shape = '';
    this.emit();
    void fetch(`${DAEMON}/api/cld`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(change) })
      .then(async (r) => { if (r.ok) this.c = await r.json(); })
      .catch(() => {})
      .finally(() => { this.shape = ''; void this.poll(); });
  }
}

export const cld = new CldState();
