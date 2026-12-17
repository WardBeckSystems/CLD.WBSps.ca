// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The audio worker of the CLD: one thread reads the input, writes it into the delay line while ENABLE is on, and
//! writes the four outputs.
//!
//! Why a separate file: the audio thread is one job, apart from the API, the line format and the saved state. Used
//! by: lib.rs (`start`), api.rs (`run` after a new source).

use crate::ring::{ring_frames, tap_block, Ring};
use crate::{out_flow_id, out_label, st, TAPS_MIN};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wbs_mxl::{engine, media_now, ClockedWriter, MxlFlow};
use wbs_rackio::{lock, peaks, Reader, MAX_BLOCK, MAX_CHANNELS, RING_S};

/// Starts the worker again: stops the old thread and starts a new one.
///
/// Why: a new source needs a new reader; the start and an idle POST need a worker.
pub(crate) fn run() {
    let old = lock(st()).stop.take();
    if let Some(s) = old {
        s.store(true, Ordering::Release);
    }
    let stop = Arc::new(AtomicBool::new(false));
    lock(st()).stop = Some(stop.clone());
    std::thread::Builder::new().name("cld".into()).spawn(move || worker(&stop)).ok();
}

/// Makes the four outputs at this width and rate (silence until something is written). A new width or rate empties
/// the line.
///
/// Why: the outputs are as wide as the input.
fn open_outs(ch: usize, rate: u32) {
    {
        let g = lock(st());
        if g.outs.len() == 4 && g.channels == ch && g.rate == rate {
            return;
        }
    }
    let old = std::mem::take(&mut lock(st()).outs);
    for f in old {
        wbs_mxl::unregister_flow(&f.flow_id);
        f.close();
    }
    let e = engine();
    let outs: Vec<Arc<MxlFlow>> = TAPS_MIN
        .iter()
        .map(|&m| {
            let f = Arc::new(MxlFlow::new(&e.shm_base_dir(), &e.domain_id(), &out_flow_id(m), &out_label(m), rate, ch, rate as usize * RING_S, 256, "rack"));
            wbs_mxl::register_flow(f.clone());
            f
        })
        .collect();
    wbs_log::info("cld", &format!("writing wbs-cld-15 … -120 ({ch} ch, {rate} Hz)"));
    let mut g = lock(st());
    g.outs = outs;
    // A new width or rate: the line starts empty.
    if g.channels != ch || g.rate != rate {
        g.written = 0;
    }
    g.channels = ch;
    g.rate = rate;
    g.out_peak = Default::default();
}

/// Gives the number of frames of silence that are due at media-clock sample `now`, max. MAX_BLOCK, and moves `clock`
/// past them.
///
/// Why: with no input, the clock is the only pace. The time since the last pass, cut to whole frames, lost part of a
/// frame on each pass (about 0.7 %): each 7 s the outputs were 50 ms behind and counted an underrun. `clock` counts
/// from one place, so nothing gets lost.
fn silence_due(clock: &mut ClockedWriter, now: u64, rate: u32) -> usize {
    let due = clock.due(now, rate);
    let n = due.min(MAX_BLOCK);
    if n > 0 {
        // The end of this block on the clock: `now`, or before it when the block was cut to MAX_BLOCK.
        clock.place(now - (due - n) as u64, n, rate);
    }
    n
}

/// The loop of the CLD until `stop`: opens the input (again each second while it is missing), reads a block (or
/// silence on the clock), reads the four taps, writes the block into the line while ENABLE is on, and writes the
/// outputs.
///
/// Why: the line must run on even when the input is gone.
fn worker(stop: &AtomicBool) {
    let src = lock(st()).src.clone();
    let mut r: Option<Reader> = None;
    let mut cursor = 0usize;
    let mut tries = Instant::now() - Duration::from_secs(10);
    let mut quiet = ClockedWriter::default();
    let mut ring: Option<Ring> = None;
    while !stop.load(Ordering::Acquire) {
        // Open the input (again), each second.
        if !src.is_empty() && r.is_none() && tries.elapsed() >= Duration::from_secs(1) {
            tries = Instant::now();
            match Reader::open(&src) {
                Some(x) if (1..=MAX_CHANNELS).contains(&x.channels()) => {
                    cursor = x.head().unwrap_or(0);
                    let mut g = lock(st());
                    g.src_label = x.label();
                    g.error.clear();
                    drop(g);
                    open_outs(x.channels(), x.rate());
                    ring = None;
                    r = Some(x);
                }
                Some(x) => lock(st()).error = format!("INPUT: {} channels (1 … {MAX_CHANNELS})", x.channels()),
                None => lock(st()).error = format!("INPUT: {src} not found"),
            }
        }
        if lock(st()).outs.is_empty() {
            open_outs(2, 48000);
        }
        // The block: the new frames of the input, or silence on the clock while it has none (the line runs on).
        let block: Vec<Vec<f32>> = match &r {
            Some(x) => {
                let Some(head) = x.head() else {
                    r = None;
                    continue;
                };
                let len = x.len().max(1);
                let mut a = (head + len - cursor) % len;
                if a > MAX_BLOCK {
                    cursor = (head + len - MAX_BLOCK) % len;
                    a = MAX_BLOCK;
                }
                if a == 0 {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                let c = x.read(cursor, a);
                cursor = (cursor + a) % len;
                quiet = ClockedWriter::default(); // The input is the pace. Silence starts again at the clock's now.
                c
            }
            None => {
                let (ch, rate) = { let g = lock(st()); (g.channels.max(1), g.rate.max(1)) };
                let n = silence_due(&mut quiet, media_now(rate), rate);
                if n == 0 {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                vec![vec![0.0f32; n]; ch]
            }
        };
        let n = block.first().map_or(0, Vec::len);
        let (enable, ch, rate, w, outs) = { let g = lock(st()); (g.enable, g.channels.max(1), g.rate.max(1), g.written, g.outs.clone()) };
        let mut played: Vec<Vec<Vec<f64>>> = vec![vec![vec![0.0; n]; ch]; 4];
        if enable {
            if ring.as_ref().is_none_or(|x| x.ch != ch || x.frames != ring_frames(rate)) {
                match Ring::open(ch, rate) {
                    Ok(x) => ring = Some(x),
                    Err(e) => { lock(st()).error = format!("the delay line: {e}"); ring = None; }
                }
            }
            if let Some(line) = &ring {
                // Read the four taps before this block is written over the oldest frames.
                for (k, &m) in TAPS_MIN.iter().enumerate() {
                    match tap_block(line, w, n, m as u64 * 60 * rate as u64) {
                        Ok(b) => played[k] = b,
                        Err(e) => lock(st()).error = format!("the delay line: {e}"),
                    }
                }
                if let Err(e) = line.write(w, &block, n) {
                    lock(st()).error = format!("the delay line: {e}");
                }
                lock(st()).written = w + n as u64;
            }
        } else {
            ring = None; // Off: the file is closed (it stays on disk, sparse).
        }
        {
            let mut g = lock(st());
            peaks(&block, &mut g.in_peak);
            for (k, b) in played.iter().enumerate() {
                let f: Vec<Vec<f32>> = b.iter().map(|c| c.iter().map(|v| *v as f32).collect()).collect();
                peaks(&f, &mut g.out_peak[k]);
            }
        }
        for (f, b) in outs.iter().zip(played.iter()) {
            wbs_mxl::write_planar(f, b);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Why: on the live Tap, the idle CLD counted about 13,500 underruns a day (2026-12-17).
    #[test]
    fn silence_keeps_the_pace_of_the_clock() {
        for rate in [44_100u32, 48_000, 96_000] {
            let mut clock = ClockedWriter::default();
            let (t0, mut t, mut sum) = (1_800_000_000_000_000_000u128, 0u128, 0u64);
            let at = |t: u128| ((t0 + t) * rate as u128 / 1_000_000_000) as u64;
            // 60 s of passes of 2 … 5 ms, none a whole number of frames.
            for pass in 0.. {
                sum += silence_due(&mut clock, at(t), rate) as u64;
                let gone = at(t) - at(0);
                // The first pass gives 5 ms; from then on, each frame of the clock one time.
                assert_eq!(sum, gone + rate as u64 / 200, "{rate} Hz, {} ms", t / 1_000_000);
                if t > 60_000_000_000 {
                    break;
                }
                t += 2_061_337 + (pass % 4) * 1_000_003;
            }
            assert_eq!(clock.slips, 0);
        }
    }
}
