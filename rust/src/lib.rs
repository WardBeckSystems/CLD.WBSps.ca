// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The CLD, the Crazy Long Delay (the XTM's EFFECTS → CLD rack; user, 2026-12-11: "a new module called a CLD … the
//! Crazy long delay. This device takes in 1 signal and has 4 outputs 15 30 60 and 120 minutes delay outputs", "with an
//! enable"). One MXL receiver in, four MXL transmitters out (wbs-cld-15, -30, -60, -120), each the input that many
//! minutes late. N channels, as every routing point here: the outputs are as wide as the input (1 … MAX_CHANNELS).
//!
//!   ENABLE   on: the input goes into the delay line and the outputs play it back as it comes due; off: nothing is
//!            written, the outputs are silence and the line starts empty the next time it is on
//!   OUTPUTS  each silent until its delay has gone by since ENABLE (`starts_in_s`), then live (`live`)
//!
//! Two hours of audio do not fit in memory (48 kHz stereo float: 2.8 GB), so the delay line is a ring on disk beside
//! the log (cld.ring), 16-bit, interleaved: 2 h + 1 s of frames (48 kHz stereo: 1.4 GB). It is made sparse when ENABLE
//! goes on and kept; what was in it is not kept across a TAP restart (the line starts empty).
//!
//! GET  /api/cld                    the CLD: input, enable, how full the line is, each output
//! POST /api/cld {enable?, src?}    src: an MXL flow id ("" nothing). Kept in cld.json beside the log.

mod plugin;
pub use plugin::plug;

use serde_json::{json, Map, Value};
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use wbs_mxl::{engine, MxlFlow};
use wbs_rackio::{lock, peaks, Reader, MAX_BLOCK, MAX_CHANNELS, RING_S};

/// The four outputs, minutes late.
pub const TAPS_MIN: [u32; 4] = [15, 30, 60, 120];
/// The line's length past the longest output: one second, so a block never reads what it is writing.
const SPARE_S: u64 = 1;

pub fn out_flow_id(min: u32) -> String {
    format!("wbs-cld-{min}")
}
fn out_label(min: u32) -> String {
    format!("CLD {min} MIN")
}

#[derive(Default)]
struct Cld {
    src: String,
    src_label: String,
    enable: bool,
    channels: usize,
    rate: u32,
    /// frames written since ENABLE (the line's write head, before the wrap)
    written: u64,
    outs: Vec<Arc<MxlFlow>>,
    in_peak: Vec<f32>,
    out_peak: [Vec<f32>; 4],
    error: String,
    stop: Option<Arc<AtomicBool>>,
}

fn st() -> &'static Mutex<Cld> {
    static S: OnceLock<Mutex<Cld>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Cld::default()))
}

fn db(v: &[f32]) -> Vec<f64> {
    v.iter().map(|p| if *p > 1e-6 { (20.0 * (*p as f64).log10() * 10.0).round() / 10.0 } else { -120.0 }).collect()
}

/// The line's file, beside the log.
fn ring_path() -> PathBuf {
    wbs_log::log_path().with_file_name("cld.ring")
}
/// Frames in the line at this rate.
fn ring_frames(rate: u32) -> u64 {
    (TAPS_MIN[3] as u64 * 60 + SPARE_S) * rate as u64
}

pub fn status() -> Value {
    let g = lock(st());
    let rate = g.rate.max(1) as f64;
    let filled = g.written as f64 / rate;
    let taps: Vec<Value> = TAPS_MIN
        .iter()
        .enumerate()
        .map(|(k, &m)| {
            let d = m as f64 * 60.0;
            json!({"min": m, "flow": out_flow_id(m), "label": out_label(m), "live": g.enable && filled >= d,
                   "starts_in_s": if g.enable { (d - filled).max(0.0).round() } else { d }, "dbfs": db(&g.out_peak[k])})
        })
        .collect();
    let bytes = if g.channels > 0 { ring_frames(g.rate.max(1)) * g.channels as u64 * 2 } else { 0 };
    json!({
        "id": "CLD", "enable": g.enable, "src": g.src, "src_label": g.src_label, "channels": g.channels, "rate": g.rate,
        "filled_s": filled.min(TAPS_MIN[3] as f64 * 60.0).round(), "max_s": TAPS_MIN[3] * 60, "taps": taps,
        "in_dbfs": db(&g.in_peak), "ring": {"path": ring_path().display().to_string(), "bytes": bytes}, "error": g.error,
    })
}

/// The CLD as a device (GET /api/plugins): one input, four outputs. Cheap: the state under its lock.
pub fn devices() -> Vec<wbs_plugin::Device> {
    let g = lock(st());
    let filled = g.written as f64 / g.rate.max(1) as f64;
    vec![wbs_plugin::Device {
        id: "cld".into(),
        label: "CLD".into(),
        kind: "delay".into(),
        on: g.enable,
        writes: TAPS_MIN.iter().map(|m| out_flow_id(*m)).collect(),
        reads: (!g.src.is_empty()).then(|| g.src.clone()).into_iter().collect(),
        endpoints: vec!["/api/cld".into()],
        extra: json!({"channels": g.channels, "rate": g.rate, "filled_s": filled.min(TAPS_MIN[3] as f64 * 60.0).round(),
            "live": TAPS_MIN.iter().map(|m| g.enable && filled >= *m as f64 * 60.0).collect::<Vec<_>>()}),
    }]
}

/// Apply one POST; the reply is the CLD.
pub fn post(d: &Map<String, Value>) -> Result<Value, String> {
    let mut restart = false;
    {
        let mut g = lock(st());
        if let Some(v) = d.get("enable") {
            let on = v.as_bool().ok_or("enable must be true or false")?;
            if on != g.enable {
                g.enable = on;
                g.written = 0; // on: the line starts empty; off: nothing plays
            }
        }
        if let Some(v) = d.get("src") {
            let s = v.as_str().ok_or("src must be a flow id")?.to_string();
            if s != g.src {
                g.src = s;
                g.src_label.clear();
                restart = true;
            }
        }
    }
    if restart || lock(st()).stop.is_none() {
        run();
    }
    save();
    Ok(status())
}

/// (Re)start the worker.
fn run() {
    let old = lock(st()).stop.take();
    if let Some(s) = old {
        s.store(true, Ordering::Release);
    }
    let stop = Arc::new(AtomicBool::new(false));
    lock(st()).stop = Some(stop.clone());
    std::thread::Builder::new().name("cld".into()).spawn(move || worker(&stop)).ok();
}

/// The four outputs at this width and rate (silence until something is written).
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
    // a new width or rate: the line starts empty
    if g.channels != ch || g.rate != rate {
        g.written = 0;
    }
    g.channels = ch;
    g.rate = rate;
    g.out_peak = Default::default();
}

/// The line on disk: positional reads and writes of 16-bit interleaved frames.
struct Ring {
    file: Option<File>,
    frames: u64,
    ch: usize,
}

impl Ring {
    fn open(ch: usize, rate: u32) -> Result<Ring, String> {
        let frames = ring_frames(rate);
        let p = ring_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        f.set_len(frames * ch as u64 * 2).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(Ring { file: Some(f), frames, ch })
    }
    fn at(&self, frame: u64) -> u64 {
        (frame % self.frames) * self.ch as u64 * 2
    }
    /// write n frames (planar) at line frame `from`, split at the wrap
    fn write(&self, from: u64, data: &[Vec<f32>], n: usize) -> std::io::Result<()> {
        let Some(f) = &self.file else { return Ok(()) };
        let mut buf = vec![0u8; n * self.ch * 2];
        for i in 0..n {
            for c in 0..self.ch {
                let v = data.get(c).and_then(|d| d.get(i)).copied().unwrap_or(0.0);
                let s = (v.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                buf[(i * self.ch + c) * 2..][..2].copy_from_slice(&s.to_le_bytes());
            }
        }
        let first = ((self.frames - from % self.frames) as usize).min(n);
        write_at(f, &buf[..first * self.ch * 2], self.at(from))?;
        if first < n {
            write_at(f, &buf[first * self.ch * 2..], 0)?;
        }
        Ok(())
    }
    /// read n frames (planar, f64) from line frame `from`, split at the wrap
    fn read(&self, from: u64, n: usize) -> std::io::Result<Vec<Vec<f64>>> {
        let mut out = vec![vec![0.0f64; n]; self.ch];
        let Some(f) = &self.file else { return Ok(out) };
        let mut buf = vec![0u8; n * self.ch * 2];
        let first = ((self.frames - from % self.frames) as usize).min(n);
        read_at(f, &mut buf[..first * self.ch * 2], self.at(from))?;
        if first < n {
            read_at(f, &mut buf[first * self.ch * 2..], 0)?;
        }
        for i in 0..n {
            for (c, o) in out.iter_mut().enumerate() {
                let k = (i * self.ch + c) * 2;
                o[i] = i16::from_le_bytes([buf[k], buf[k + 1]]) as f64 / 32767.0;
            }
        }
        Ok(out)
    }
}

#[cfg(unix)]
fn write_at(f: &File, buf: &[u8], off: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(f, buf, off)
}
#[cfg(unix)]
fn read_at(f: &File, buf: &mut [u8], off: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(f, buf, off)
}
#[cfg(windows)]
fn write_at(f: &File, mut buf: &[u8], mut off: u64) -> std::io::Result<()> {
    while !buf.is_empty() {
        let n = std::os::windows::fs::FileExt::seek_write(f, buf, off)?;
        buf = &buf[n..];
        off += n as u64;
    }
    Ok(())
}
#[cfg(windows)]
fn read_at(f: &File, mut buf: &mut [u8], mut off: u64) -> std::io::Result<()> {
    while !buf.is_empty() {
        let n = std::os::windows::fs::FileExt::seek_read(f, buf, off)?;
        if n == 0 {
            break;
        }
        buf = &mut buf[n..];
        off += n as u64;
    }
    Ok(())
}

/// What output `k` plays for the n frames after line frame `w` (written so far): the input `delay` frames ago where
/// that has been written, silence before.
fn tap_block(ring: &Ring, w: u64, n: usize, delay: u64) -> std::io::Result<Vec<Vec<f64>>> {
    let ch = ring.ch;
    if w + n as u64 <= delay {
        return Ok(vec![vec![0.0; n]; ch]);
    }
    // the first frame of this block that has a delayed one: (delay - w) frames in, while the line fills
    let skip = delay.saturating_sub(w) as usize;
    let from = w + skip as u64 - delay;
    let got = ring.read(from, n - skip)?;
    Ok(got.into_iter().map(|c| { let mut v = vec![0.0; skip]; v.extend(c); v }).collect())
}

fn worker(stop: &AtomicBool) {
    let src = lock(st()).src.clone();
    let mut r: Option<Reader> = None;
    let mut cursor = 0usize;
    let mut tries = Instant::now() - Duration::from_secs(10);
    let mut quiet = Instant::now();
    let mut ring: Option<Ring> = None;
    while !stop.load(Ordering::Acquire) {
        // (re)open the input, every second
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
        // the block: the input's new frames, or silence on the clock while it has none (the line runs on)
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
                quiet = Instant::now();
                c
            }
            None => {
                let (ch, rate) = { let g = lock(st()); (g.channels.max(1), g.rate.max(1)) };
                let n = ((rate as f64 * quiet.elapsed().as_secs_f64()) as usize).min(MAX_BLOCK);
                if n == 0 {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                }
                quiet = Instant::now();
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
                // read the four taps before this block is written over the oldest frames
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
            ring = None; // off: the file is let go (it stays on disk, sparse)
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

fn file() -> PathBuf {
    wbs_log::log_path().with_file_name("cld.json")
}

fn save() {
    let v = { let g = lock(st()); json!({"src": g.src, "enable": g.enable}) };
    if let Err(e) = std::fs::write(file(), serde_json::to_string_pretty(&v).unwrap_or_default()) {
        wbs_log::warn("cld", &format!("could not save {}: {e}", file().display()));
    }
}

/// The CLD as it was saved, transmitting (its four outputs are always there for the router and the receivers).
pub fn start() {
    if let Ok(text) = std::fs::read_to_string(file()) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            let mut g = lock(st());
            g.src = v.get("src").and_then(Value::as_str).unwrap_or_default().to_string();
            g.enable = v.get("enable").and_then(Value::as_bool).unwrap_or(false);
        }
    }
    run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_the_one_cld() {
        let d = devices();
        assert_eq!(d.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["cld"]);
        assert_eq!(d[0].writes, ["wbs-cld-15", "wbs-cld-30", "wbs-cld-60", "wbs-cld-120"]);
    }

    #[test]
    fn a_tap_plays_what_was_written_its_delay_ago() {
        let p = std::env::temp_dir().join(format!("cld-test-{}.ring", std::process::id()));
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&p).unwrap();
        // a short line: 10 frames, 1 channel, delay 4
        f.set_len(10 * 2).unwrap();
        let ring = Ring { file: Some(f), frames: 10, ch: 1 };
        let mut w = 0u64;
        let mut heard = Vec::new();
        for blk in 0..6 {
            let data = vec![(0..3).map(|i| ((blk * 3 + i + 1) as f32) / 100.0).collect::<Vec<_>>()];
            let out = tap_block(&ring, w, 3, 4).unwrap();
            ring.write(w, &data, 3).unwrap();
            w += 3;
            heard.extend(out[0].iter().map(|v| (v * 100.0).round() as i32));
        }
        // silence for the first 4 frames, then 1, 2, 3 … (each 4 frames late), across the wrap
        assert_eq!(heard, vec![0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn the_line_holds_two_hours_and_a_second() {
        assert_eq!(ring_frames(48000), (7200 + 1) * 48000);
        assert_eq!(out_flow_id(120), "wbs-cld-120");
    }
}
