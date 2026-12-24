// SPDX-License-Identifier: AGPL-3.0-or-later
// confastcat, 2026-12-15. Admission for concurrent Windows decoders.
// Time only the transfer (including the wait for D3D11), not packet reads,
// seeks, software filtering or gaps between requests.
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::Work;

#[derive(Clone, Copy)]
struct Times {
    idle: u64,
    kernel: u64,
    user: u64,
}

impl Times {
    fn busy_since(self, old: Self) -> Option<u64> {
        // GetSystemTimes includes idle ticks in kernel time.
        let total = self
            .kernel
            .checked_sub(old.kernel)?
            .checked_add(self.user.checked_sub(old.user)?)?;
        let busy = total.checked_sub(self.idle.checked_sub(old.idle)?)?;
        busy.checked_mul(100)?.checked_div(total)
    }
}

#[cfg(windows)]
fn system_times() -> Option<Times> {
    #[repr(C)]
    #[derive(Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> i32;
    }

    let mut idle = FileTime::default();
    let mut kernel = FileTime::default();
    let mut user = FileTime::default();
    // SAFETY: Three distinct writable FILETIME values, valid for this call.
    if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
        return None;
    }
    let ticks = |v: FileTime| u64::from(v.high) << 32 | u64::from(v.low);
    Some(Times {
        idle: ticks(idle),
        kernel: ticks(kernel),
        user: ticks(user),
    })
}

#[cfg(not(windows))]
fn system_times() -> Option<Times> {
    None
}

#[derive(Default)]
struct Load {
    previous: Option<(Instant, Times)>,
    cpu: Option<u64>,
    latest: Option<Instant>,
    slow: u8,
    samples: u8,
    pressure: bool,
}

impl Load {
    fn sample_cpu(&mut self, now: Instant) {
        if self
            .previous
            .is_some_and(|(at, _)| now.duration_since(at) < Duration::from_millis(300))
        {
            return;
        }
        let current = system_times();
        self.cpu = self
            .previous
            .take()
            .filter(|(at, _)| now.duration_since(*at) <= Duration::from_secs(2))
            .and_then(|(_, old)| current?.busy_since(old));
        self.previous = current.map(|v| (now, v));
    }

    fn recent(&self, now: Instant) -> bool {
        self.latest
            .is_some_and(|at| now.duration_since(at) < Duration::from_secs(1))
    }

    fn record(&mut self, now: Instant, elapsed: Duration) {
        if !self.recent(now) {
            self.pressure = false;
            self.samples = 0;
            self.slow = 0;
        }
        self.latest = Some(now);
        self.samples += 1;
        self.slow += u8::from(elapsed >= Duration::from_millis(6));
        if self.samples == 8 {
            if self.slow >= 4 {
                self.pressure = true;
            } else if self.slow <= 1 {
                self.pressure = false;
            }
            self.samples = 0;
            self.slow = 0;
        }
    }

    fn redirect(&self, now: Instant, work: Work, light_avc: bool) -> bool {
        self.recent(now)
            && self.pressure
            && self.cpu.is_some_and(|cpu| match work {
                Work::Proxy => cpu < 65,
                Work::Preview => light_avc && cpu < 45,
                _ => false,
            })
    }
}

fn load() -> &'static Mutex<Load> {
    static LOAD: std::sync::OnceLock<Mutex<Load>> = std::sync::OnceLock::new();
    LOAD.get_or_init(|| Mutex::new(Load::default()))
}

pub(super) fn observe(started: Instant) {
    let elapsed = started.elapsed();
    if let Ok(mut load) = load().lock() {
        let now = Instant::now();
        load.sample_cpu(now);
        load.record(now, elapsed);
    }
}

// One extra software stream at a time. This is separate from the mandatory
// software fallback when the card cannot accept a stream.
static EXTRA: super::hardware::Seats = super::hardware::Seats::new(1);

pub(super) fn spare(work: Work, light_avc: bool) -> Option<super::Seat> {
    let mut load = load().lock().ok()?;
    let now = Instant::now();
    load.sample_cpu(now);
    if !load.redirect(now, work, light_avc) {
        return None;
    }
    let seat = EXTRA.take()?;
    log::info!(
        "decode: D3D11 transfers delayed, CPU {:?}%, routing {work:?} to software",
        load.cpu?
    );
    Some(seat)
}

#[cfg(test)]
mod confastcat_balance {
    use super::*;

    #[test]
    fn idle_counts_inside_kernel_and_bad_samples_are_ignored() {
        let old = Times {
            idle: 5,
            kernel: 10,
            user: 2,
        };
        assert_eq!(old.busy_since(old), None);
        let new = Times {
            idle: 65,
            kernel: 80,
            user: 32,
        };
        assert_eq!(new.busy_since(old), Some(40));
        assert_eq!(old.busy_since(new), None);
    }

    #[test]
    fn redirects_only_under_recent_sustained_pressure_with_cpu_headroom() {
        let now = Instant::now();
        let mut load = Load {
            cpu: Some(20),
            ..Load::default()
        };
        for _ in 0..7 {
            load.record(now, Duration::from_millis(7));
        }
        assert!(!load.redirect(now, Work::Preview, true));
        load.record(now, Duration::ZERO);
        assert!(load.redirect(now, Work::Preview, true));
        assert!(!load.redirect(now, Work::Preview, false));
        assert!(!load.redirect(now, Work::Standard, true));
        assert!(!load.redirect(now + Duration::from_secs(1), Work::Proxy, true));
        load.cpu = Some(50);
        assert!(load.redirect(now, Work::Proxy, false));
        assert!(!load.redirect(now, Work::Preview, true));
        for busy in [Some(90), None] {
            load.cpu = busy;
            assert!(!load.redirect(now, Work::Proxy, true));
        }
        load.cpu = Some(10);
        for _ in 0..8 {
            load.record(now, Duration::ZERO);
        }
        assert!(!load.redirect(now, Work::Preview, true));
    }
}
