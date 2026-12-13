/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The client of the CLD. The Ward-Beck Audio Tap runs it (rust/ of this repo, /api/cld): one input, four outputs 15,
 * 30, 60 and 120 minutes late, and an ENABLE. The client polls once a second while the rack shows.
 *
 * Why a separate file: the TAP client is apart from the face. Used by: index.ts.
 */

import { ShownTimer } from '../../src/modules/visible-loop';
import { tapBase } from '../../src/core/tap-base';

/** The address of the TAP. */
const DAEMON = tapBase();

/** One output of the CLD, as GET /api/cld gives it. */
export interface CldTap { min: number; flow: string; label: string; live: boolean; starts_in_s: number; dbfs: number[] }
/** The state of the CLD, as GET /api/cld gives it. */
export interface Cld {
  enable: boolean; src: string; src_label: string; channels: number; rate: number;
  filled_s: number; max_s: number; taps: CldTap[]; in_dbfs: number[]; error: string;
}

/** The delays of the four outputs, minutes. */
export const MINUTES = [15, 30, 60, 120];
/** Makes the CLD before the TAP answers: no input, ENABLE off. Why: the face draws before the first answer. */
export const fresh = (): Cld => ({
  enable: false, src: '', src_label: '', channels: 0, rate: 0, filled_s: 0, max_s: 7200, in_dbfs: [], error: '',
  taps: MINUTES.map((min) => ({ min, flow: `wbs-cld-${min}`, label: `CLD ${min} MIN`, live: false, starts_in_s: min * 60, dbfs: [] })),
});

/** The poller and sender of /api/cld. Why: one client keeps one state for the view. */
class CldState {
  c: Cld = fresh();
  online = false;
  private listeners = new Set<() => void>();
  private shape = '';
  private timer = new ShownTimer(1000, () => void this.poll());
  private busy = false;

  /** Adds a listener for a change, and gives the function that removes it. */
  onChange(cb: () => void): () => void { this.listeners.add(cb); return () => this.listeners.delete(cb); }
  /** Calls each listener. */
  private emit(): void { this.listeners.forEach((cb) => cb()); }
  /** Polls only while `el` shows. Why: hidden views must not load the TAP. */
  watch(el: Element): void { this.timer.watch(el); }

  /** Gets /api/cld once. With no answer, the state goes offline and fresh. */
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

  /** Sends a change and shows it at once. Why: the ENABLE key and the input pick go through here. */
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

/** The one client of the CLD. */
export const cld = new CldState();
