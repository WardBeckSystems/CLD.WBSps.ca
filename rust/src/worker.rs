// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The audio worker of the CLD: one thread reads the input, writes it into the delay line while ENABLE is on, and
//! writes the four outputs.
//!
//! Why a separate file: the audio thread is one job, apart from the API, the line format and the saved state. Used
//! by: lib.rs (`start`), api.rs (`run` after a new source).

use crate::line_clock::{LineClock, Pass};
use crate::ring::{ring_frames, tap_block, Ring};
use crate::{out_flow_id, out_label, st, TAPS_MIN};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wbs_mxl::{engine, media_now, MxlFlow};
use wbs_rackio::{lock, peaks, Reader, MAX_BLOCK, MAX_CHANNELS, RING_S};

/// The worker that runs holds this. Why: the worker of a new source goes on in the same line, where the old one stopped.
static WORKING: Mutex<()> = Mutex::new(());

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
    std::thread::Builder::new().name("cld".into()).spawn(move || {
        let _one = lock(&WORKING);
        worker(&stop);
    }).ok();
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
    if g.rate != rate {
        g.clock = LineClock::default();
    }
    g.channels = ch;
    g.rate = rate;
    g.out_peak = Default::default();
}

/// The loop of the CLD until `stop`: opens the input (again each second while it is missing or stands still), reads a
/// block (or silence, line_clock.rs), reads the four taps, writes the block into the line while ENABLE is on, and writes the
/// outputs.
///
/// Why: the line must run on even when the input is gone, with one frame for each frame of the clock.
fn worker(stop: &AtomicBool) {
    let src = lock(st()).src.clone();
    let mut r: Option<Reader> = None;
    let mut cursor = 0usize;
    let mut tries = Instant::now() - Duration::from_secs(10);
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
        // The new frames of the input (None: no input), then the time, then what is due.
        let mut avail = None;
        if let Some(x) = &r {
            match x.head() {
                Some(head) => {
                    let len = x.len().max(1);
                    let a = (head + len - cursor) % len;
                    if a > MAX_BLOCK {
                        cursor = (head + len - MAX_BLOCK) % len;
                    }
                    avail = Some(a.min(MAX_BLOCK));
                }
                None => r = None,
            }
        }
        let (enable, ch, rate, w, outs, mut clock) = { let g = lock(st()); (g.enable, g.channels.max(1), g.rate.max(1), g.written, g.outs.clone(), g.clock.clone()) };
        let now = media_now(rate);
        clock.look(now, Instant::now(), rate);
        // After a gap longer than the line (the Tap slept), nothing in it is of use: it starts empty.
        let lost = clock.behind(now) > ring_frames(rate);
        if lost {
            clock.jump(now);
        }
        let pass = clock.pass(now, avail, rate);
        let (block, more) = match (&pass, &r) {
            (Pass::Input { skip, n }, Some(x)) => {
                let len = x.len().max(1);
                let from = (cursor + skip) % len;
                cursor = (from + n) % len;
                let mut c = x.read(from, *n);
                c.resize(ch, Vec::new()); // A flow that closed under the read gives no channels: silence.
                c.iter_mut().for_each(|c| c.resize(*n, 0.0));
                (c, false)
            }
            (Pass::Silence { n, more }, _) => (vec![vec![0.0f32; *n]; ch], *more),
            _ => (Vec::new(), false),
        };
        clock.done(&pass);
        // An input that stands still is opened again each second. Why: a flow that was made again has a new ring.
        if matches!(pass, Pass::Silence { .. }) && avail == Some(0) && tries.elapsed() >= Duration::from_secs(1) {
            r = None;
        }
        let n = block.first().map_or(0, Vec::len);
        {
            let mut g = lock(st());
            g.clock = clock;
            if lost {
                g.written = 0;
            }
        }
        if n == 0 {
            std::thread::sleep(Duration::from_millis(5));
            continue;
        }
        let w = if lost { 0 } else { w };
        let mut played: Vec<Vec<Vec<f64>>> = vec![vec![vec![0.0; n]; ch]; 4];
        if enable {
            if ring.as_ref().is_none_or(|x| x.ch != ch || x.frames != ring_frames(rate)) {
                match Ring::open(ch, rate) {
                    Ok(x) => ring = Some(x),
                    Err(e) => { lock(st()).error = format!("the delay line: {e}"); ring = None; }
                }
            }
            if let Some(line) = &ring {
                // Read the four taps before this block is written over the oldest frames (not while the line catches up).
                for (k, &m) in TAPS_MIN.iter().enumerate().filter(|_| !more) {
                    match tap_block(line, w, n, m as u64 * 60 * rate as u64) {
                        Ok(b) => played[k] = b,
                        Err(e) => lock(st()).error = format!("the delay line: {e}"),
                    }
                }
                if let Err(e) = line.write(w, &block, n) {
                    lock(st()).error = format!("the delay line: {e}");
                }
                // (ENABLE came off or on in this pass: the line starts empty, so keep its 0)
                let mut g = lock(st());
                if g.written == w {
                    g.written = w + n as u64;
                }
            }
        } else {
            ring = None; // Off: the file is closed (it stays on disk, sparse).
        }
        // The line catches up with the clock: the time of these frames is gone, so they are not for the outputs.
        if more {
            continue;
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
