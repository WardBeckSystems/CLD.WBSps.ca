// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The delay line of the CLD: a ring on disk (cld.ring next to the log), 16-bit interleaved frames, with positional
//! reads and writes, and the block that each output plays from it.
//!
//! Why a separate file: the file format and the wrap are one job, and the tests check it with a short line alone.
//! Used by: worker.rs (the line), api.rs (its path and size).

use crate::TAPS_MIN;
use std::fs::File;
use std::path::PathBuf;

/// The length of the line after the longest output: one second. Why: a block must never read what it writes.
const SPARE_S: u64 = 1;

/// Gives the path of the line, next to the log.
pub(crate) fn ring_path() -> PathBuf {
    wbs_log::log_path().with_file_name("cld.ring")
}
/// Gives the number of frames in the line at this rate.
pub(crate) fn ring_frames(rate: u32) -> u64 {
    (TAPS_MIN[3] as u64 * 60 + SPARE_S) * rate as u64
}

/// The line on disk: positional reads and writes of 16-bit interleaved frames.
///
/// Why: two hours of audio do not fit in memory.
pub(crate) struct Ring {
    file: Option<File>,
    pub(crate) frames: u64,
    pub(crate) ch: usize,
}

impl Ring {
    /// Opens (or makes) the line for `ch` channels at `rate`, and sets its length. The file is sparse.
    pub(crate) fn open(ch: usize, rate: u32) -> Result<Ring, String> {
        let frames = ring_frames(rate);
        let p = ring_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        f.set_len(frames * ch as u64 * 2).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(Ring { file: Some(f), frames, ch })
    }
    /// Gives the byte offset of line frame `frame`, after the wrap.
    fn at(&self, frame: u64) -> u64 {
        (frame % self.frames) * self.ch as u64 * 2
    }
    /// Writes n frames (planar) at line frame `from`, split at the wrap.
    pub(crate) fn write(&self, from: u64, data: &[Vec<f32>], n: usize) -> std::io::Result<()> {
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
    /// Reads n frames (planar, f64) from line frame `from`, split at the wrap.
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

/// Writes all of `buf` at offset `off` (Unix). Why: the worker writes the line without a seek.
#[cfg(unix)]
fn write_at(f: &File, buf: &[u8], off: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::write_all_at(f, buf, off)
}
/// Reads all of `buf` at offset `off` (Unix).
#[cfg(unix)]
fn read_at(f: &File, buf: &mut [u8], off: u64) -> std::io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(f, buf, off)
}
/// Writes all of `buf` at offset `off` (Windows).
#[cfg(windows)]
fn write_at(f: &File, mut buf: &[u8], mut off: u64) -> std::io::Result<()> {
    while !buf.is_empty() {
        let n = std::os::windows::fs::FileExt::seek_write(f, buf, off)?;
        buf = &buf[n..];
        off += n as u64;
    }
    Ok(())
}
/// Reads `buf` at offset `off` (Windows). It stops at the end of the file.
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

/// Gives what an output plays for the n frames after line frame `w` (written up to now): the input `delay` frames
/// ago where it was written, silence before.
///
/// Why: an output must be silent until its delay has gone by after ENABLE.
pub(crate) fn tap_block(ring: &Ring, w: u64, n: usize, delay: u64) -> std::io::Result<Vec<Vec<f64>>> {
    let ch = ring.ch;
    if w + n as u64 <= delay {
        return Ok(vec![vec![0.0; n]; ch]);
    }
    // The first frame of this block with a delayed frame: (delay - w) frames in, while the line fills.
    let skip = delay.saturating_sub(w) as usize;
    let from = w + skip as u64 - delay;
    let got = ring.read(from, n - skip)?;
    Ok(got.into_iter().map(|c| { let mut v = vec![0.0; skip]; v.extend(c); v }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::out_flow_id;

    #[test]
    fn a_tap_plays_what_was_written_its_delay_ago() {
        let p = std::env::temp_dir().join(format!("cld-test-{}.ring", std::process::id()));
        let f = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&p).unwrap();
        // A short line: 10 frames, 1 channel, delay 4.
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
        // Silence for the first 4 frames, then 1, 2, 3 … (each 4 frames late), across the wrap.
        assert_eq!(heard, vec![0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14]);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn the_line_holds_two_hours_and_a_second() {
        assert_eq!(ring_frames(48000), (7200 + 1) * 48000);
        assert_eq!(out_flow_id(120), "wbs-cld-120");
    }
}
