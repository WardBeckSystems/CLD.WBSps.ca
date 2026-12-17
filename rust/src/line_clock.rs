// Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca).
//! The clock of the delay line: where each frame of the line is on the media clock, and what goes into the line next
//! (the input, silence, or nothing yet).
//!
//! Why a separate file: the rule is one job with no audio in it, so the tests run it over changes of the input.
//! An output plays what is `delay` frames back in the line. That is `delay` in time only when the line has one frame
//! for each frame of the clock: also while the input is gone, stands still, or comes back (XTM.WBSps.ca#167).
//! Used by: worker.rs.

use std::time::Instant;
use wbs_rackio::MAX_BLOCK;

/// An input with no new frames for this long is no input (75 ms at 48 kHz). Why: less than one block, so the silence for
/// this time is one block, and the outputs have no gap.
const STILL: u64 = MAX_BLOCK as u64 * 3 / 4;

/// What the worker does in one pass.
#[derive(Debug, PartialEq)]
pub(crate) enum Pass {
    /// Nothing is due. Look again soon.
    Wait,
    /// `n` frames of silence go into the line. `more`: the line is still behind the clock after them.
    Silence { n: usize, more: bool },
    /// Let `skip` frames of the input go (their time has silence already), then `n` frames go into the line.
    Input { skip: usize, n: usize },
}

/// The place of the line on the media clock.
#[derive(Debug, Default, Clone)]
pub(crate) struct LineClock {
    /// The media-clock sample of the next frame of the line. 0: not started.
    next: u64,
    /// The last frames were silence. Why: the input that follows goes exactly to its time.
    quiet: bool,
    /// The last look at the media clock and at the monotonic clock.
    seen: Option<(u64, Instant)>,
}

impl LineClock {
    /// Tells the line the time: media-clock sample `now`, and the monotonic clock at the same moment.
    ///
    /// Why: the media clock can be set (a step). No audio time goes by in a step, so the line moves with it.
    pub(crate) fn look(&mut self, now: u64, at: Instant, rate: u32) {
        if self.next == 0 {
            self.next = now.saturating_sub(rate as u64 / 200); // The first pass gives 5 ms.
            self.quiet = true;
        }
        if let Some((n0, at0)) = self.seen {
            let step = now as i64 - n0 as i64 - ((at - at0).as_secs_f64() * rate as f64) as i64;
            if step.unsigned_abs() > rate as u64 / 20 {
                self.next = self.next.saturating_add_signed(step);
            }
        }
        self.seen = Some((now, at));
    }

    /// Gives how many frames the line is behind the clock at `now`.
    pub(crate) fn behind(&self, now: u64) -> u64 {
        now.saturating_sub(self.next)
    }

    /// Gives what to do at `now`. `avail`: the new frames of the input, the last of them at `now` (None: no input).
    ///
    /// Why: while the input runs, its blocks follow each other (a block may come up to 50 ms early or late). After
    /// silence, and when a block is further off, it goes to its time: silence fills a gap, and frames whose time is
    /// gone are let go. An input that stands still (`STILL`) is no input.
    pub(crate) fn pass(&self, now: u64, avail: Option<usize>, rate: u32) -> Pass {
        let due = self.behind(now);
        let fill = |gap: u64| match gap.min(MAX_BLOCK as u64) as usize {
            0 => Pass::Wait,
            n => Pass::Silence { n, more: gap > n as u64 },
        };
        match avail {
            None => fill(due),
            Some(0) if self.quiet || due >= STILL => fill(due),
            Some(0) => Pass::Wait,
            Some(a) => {
                let start = now.saturating_sub(a as u64);
                let slack = if self.quiet { 0 } else { rate as u64 / 20 };
                if start > self.next + slack {
                    fill(start - self.next)
                } else if self.next > start + slack {
                    let skip = (self.next - start).min(a as u64) as usize;
                    Pass::Input { skip, n: a - skip }
                } else {
                    Pass::Input { skip: 0, n: a }
                }
            }
        }
    }

    /// Moves the line past the frames that went into it. Why: the worker calls it after each pass that is not Wait.
    pub(crate) fn done(&mut self, p: &Pass) {
        let (n, quiet) = match *p {
            Pass::Wait => return,
            Pass::Silence { n, .. } => (n, true),
            Pass::Input { n, .. } => (n, false),
        };
        self.next += n as u64;
        self.quiet = quiet;
    }

    /// Puts the line at `now`. Why: the line starts empty after a gap longer than itself.
    pub(crate) fn jump(&mut self, now: u64) {
        self.next = now;
        self.quiet = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const T0: u64 = 86_000_000_000_000;

    /// Runs the line for `secs` in passes of 2 … 5 ms. `input(t)`: true while the source is there and writes; it
    /// writes `chunk` frames at a time. `gone`: a source that stops is no flow any more (else its head stands still).
    /// Gives the line: the media-clock sample (from T0) of each input frame, -1 for silence; and the last `now`.
    fn run(rate: u32, secs: u64, chunk: u64, gone: bool, input: impl Fn(Duration) -> bool) -> (Vec<i64>, u64) {
        let (mut c, at0) = (LineClock::default(), Instant::now());
        let (mut line, mut t, mut now) = (Vec::new(), Duration::ZERO, 0);
        // The source: its head (a media-clock sample), and the worker's place in it (None: not open).
        let (mut head, mut cursor) = (0u64, None::<u64>);
        for k in 0u32.. {
            now = (t.as_nanos() * rate as u128 / 1_000_000_000) as u64;
            c.look(T0 + now, at0 + t, rate);
            let on = input(t);
            if on {
                head = now / chunk * chunk;
            }
            let there = on || !gone;
            cursor = if there { cursor.or(Some(head)) } else { None };
            let avail = cursor.map(|p| {
                let p = p.max(head.saturating_sub(MAX_BLOCK as u64)); // A late reader skips, as the worker does.
                cursor = Some(p);
                (head - p) as usize
            });
            let p = c.pass(T0 + now, avail, rate);
            match p {
                Pass::Silence { n, .. } => line.extend(std::iter::repeat_n(-1, n)),
                Pass::Input { skip, n } => {
                    let from = cursor.unwrap() + skip as u64;
                    line.extend((from..from + n as u64).map(|s| s as i64));
                    cursor = Some(from + n as u64);
                }
                Pass::Wait => {}
            }
            c.done(&p);
            if t > Duration::from_secs(secs) && !matches!(p, Pass::Silence { more: true, .. }) {
                break;
            }
            if !matches!(p, Pass::Silence { more: true, .. }) {
                t += Duration::from_nanos(2_061_337 + (k as u64 % 4) * 1_000_003);
            }
        }
        (line, now)
    }

    /// Why: on the live Tap, the idle CLD counted about 13,500 underruns a day (2026-12-17).
    #[test]
    fn silence_keeps_the_pace_of_the_clock() {
        for rate in [44_100, 48_000, 96_000] {
            let (line, now) = run(rate, 60, 1, true, |_| false);
            assert_eq!(line.len() as u64, now + rate as u64 / 200, "{rate} Hz");
        }
    }

    /// The input goes and comes back each 1.7 s, for 60 s: each input frame is at its own time in the line, to the
    /// frame, so each output plays it exactly its delay later.
    #[test]
    fn the_delay_is_exact_over_each_change_of_the_input() {
        for (rate, gone) in [(48_000, true), (48_000, false), (44_100, true), (44_100, false)] {
            let (line, now) = run(rate, 60, 1, gone, |t| (t.as_millis() / 1700) % 2 == 1);
            let first = rate as i64 / 200; // The line starts 5 ms before T0.
            let heard = line.iter().enumerate().filter(|(_, s)| **s >= 0).map(|(k, s)| (k as i64 - first, *s)).collect::<Vec<_>>();
            assert!(heard.len() > 28 * rate as usize, "{rate} Hz: {} frames of the input", heard.len());
            for (k, s) in heard {
                assert_eq!(k, s, "{rate} Hz, gone {gone}, at {:.3} s", s as f64 / rate as f64);
            }
            assert!(line.len() as u64 >= now, "the line is behind the clock");
        }
    }

    /// A source that writes 40 ms at a time (a browser): no frame is lost while it runs, and the place of its frames
    /// stays within its block over the changes.
    #[test]
    fn a_source_with_big_blocks_runs_on_without_a_gap() {
        let (line, _) = run(48_000, 60, 1920, false, |t| t.as_secs() % 20 < 15);
        let jumps = line.windows(2).filter(|w| w[0] >= 0 && w[1] >= 0 && w[1] != w[0] + 1).count();
        assert_eq!(jumps, 0);
        assert!(line.iter().enumerate().filter(|(_, s)| **s >= 0).all(|(k, s)| (k as i64 - 240 - s).abs() <= 1920 + 480));
        let runs = line.windows(2).filter(|w| w[0] < 0 && w[1] >= 0).count();
        assert_eq!(runs, 4, "one start for each time that the source came on");
    }

    /// Why: a clock that is set one hour on or back is not one hour of audio.
    #[test]
    fn a_step_of_the_clock_is_no_audio() {
        for step in [3600i64 * 48_000, -3600 * 48_000] {
            let (mut c, at) = (LineClock::default(), Instant::now());
            c.look(T0, at, 48_000);
            c.done(&c.pass(T0, None, 48_000));
            let now = T0.saturating_add_signed(step) + 240;
            c.look(now, at + Duration::from_millis(5), 48_000);
            assert_eq!(c.pass(now, None, 48_000), Pass::Silence { n: 240, more: false });
        }
    }
}
