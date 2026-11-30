//! Cached 100 ms timestamp clock.
//!
//! The RailID timestamp has 100 ms resolution. Calling `SystemTime::now` for
//! every ID is unnecessary within one tick, so the default single-ID path uses
//! a thread-local clock. Bulk workers use one clock per worker.
//!
//! The cache is bounded to 100 ms and never moves backwards if the wall clock is
//! adjusted backwards. Explicit-time APIs (`generate_with_profile_and_time` and
//! `generate_with_source`) are unaffected.

use std::cell::Cell;
use std::time::{Duration, Instant, SystemTime};

use crate::{ticks_from_system_time_raw, RailIdError};

const TICK_DURATION: Duration = Duration::from_millis(100);

/// Per-worker clock used by bulk generation and by platforms without a coarse
/// monotonic counter.
#[derive(Clone, Copy)]
pub(crate) struct TickClock {
    next_refresh: Instant,
    ticks: u64,
    generation: u64,
}

impl TickClock {
    pub(crate) fn new() -> Result<Self, RailIdError> {
        let now = Instant::now();
        let ticks = ticks_from_system_time_raw(SystemTime::now())?;
        Ok(Self {
            next_refresh: now + TICK_DURATION,
            ticks,
            generation: crate::fork::generation(),
        })
    }

    pub(crate) fn now(&mut self) -> Result<u64, RailIdError> {
        // A forked child inherits the cached tick. Recompute it once so the
        // child never reuses a value cached by the parent.
        let generation = crate::fork::generation();
        if generation != self.generation {
            self.generation = generation;
            let ticks = ticks_from_system_time_raw(SystemTime::now())?;
            self.ticks = ticks;
            self.next_refresh = Instant::now() + TICK_DURATION;
            return Ok(ticks);
        }

        let now = Instant::now();
        if now < self.next_refresh {
            return Ok(self.ticks);
        }

        let ticks = ticks_from_system_time_raw(SystemTime::now())?;
        // Never emit a timestamp older than one already emitted by this clock.
        self.ticks = self.ticks.max(ticks);
        self.next_refresh = now + TICK_DURATION;
        Ok(self.ticks)
    }
}

// Fast single-ID clock: Windows, macOS, and 64-bit Linux expose a cheap
// monotonic counter. `None` from the platform function means the counter is
// unavailable, in which case the wall clock is sampled on every call.
#[cfg(any(
    windows,
    target_os = "macos",
    all(target_os = "linux", target_pointer_width = "64")
))]
#[derive(Clone, Copy)]
struct FastClock {
    ticks: u64,
    synced_ms: u64,
    generation: u64,
}

#[cfg(any(
    windows,
    target_os = "macos",
    all(target_os = "linux", target_pointer_width = "64")
))]
thread_local! {
    static FAST_CLOCK: Cell<Option<FastClock>> = const { Cell::new(None) };
}

#[cfg(any(
    windows,
    target_os = "macos",
    all(target_os = "linux", target_pointer_width = "64")
))]
fn fast_ticks(milliseconds: Option<u64>) -> Result<u64, RailIdError> {
    let generation = crate::fork::generation();
    if let (Some(milliseconds), Some(clock)) = (milliseconds, FAST_CLOCK.with(Cell::get)) {
        if clock.generation == generation
            && milliseconds >= clock.synced_ms
            && milliseconds - clock.synced_ms < 100
        {
            return Ok(clock.ticks);
        }
    }

    let ticks = ticks_from_system_time_raw(SystemTime::now())?;
    let ticks = FAST_CLOCK.with(|cell| {
        // A forked child must not inherit the parent's cached tick as a floor.
        let previous = cell
            .get()
            .filter(|clock| clock.generation == generation)
            .map_or(0, |clock| clock.ticks);
        let ticks = ticks.max(previous);
        if let Some(milliseconds) = milliseconds {
            cell.set(Some(FastClock {
                ticks,
                synced_ms: milliseconds,
                generation,
            }));
        }
        ticks
    });
    Ok(ticks)
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn current_ticks() -> Result<u64, RailIdError> {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;

    // SAFETY: `GetTickCount64` has no preconditions and cannot fail.
    let milliseconds = unsafe { GetTickCount64() };
    fast_ticks(Some(milliseconds))
}

#[cfg(all(
    not(windows),
    any(
        target_os = "macos",
        all(target_os = "linux", target_pointer_width = "64")
    )
))]
pub(crate) fn current_ticks() -> Result<u64, RailIdError> {
    fast_ticks(monotonic_millis())
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[allow(unsafe_code)]
fn monotonic_millis() -> Option<u64> {
    #[repr(C)]
    struct Timespec {
        tv_sec: i64,
        tv_nsec: i64,
    }

    // Linux: CLOCK_MONOTONIC_COARSE (6) has a 1-4 ms resolution, which is well
    // below the 100 ms clock cache window. It excludes suspend time, matching
    // the previous Instant-based clock; a resumed process may therefore reuse a
    // pre-suspend tick for up to 100 ms of monotonic time.
    const CLOCK_MONOTONIC_COARSE: i32 = 6;

    extern "C" {
        fn clock_gettime(clock_id: i32, time: *mut Timespec) -> i32;
    }

    let mut time = std::mem::MaybeUninit::<Timespec>::uninit();
    // SAFETY: `time` points to writable storage of the correct type, and the
    // clock id is a valid Linux clock.
    let result = unsafe { clock_gettime(CLOCK_MONOTONIC_COARSE, time.as_mut_ptr()) };
    if result != 0 {
        return None;
    }
    // SAFETY: a zero return means `clock_gettime` initialized the struct.
    let time = unsafe { time.assume_init() };
    if !(0..1_000_000_000).contains(&time.tv_nsec) {
        return None;
    }
    Some(
        (time.tv_sec as u64)
            .wrapping_mul(1000)
            .wrapping_add((time.tv_nsec / 1_000_000) as u64),
    )
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
fn monotonic_millis() -> Option<u64> {
    #[repr(C)]
    struct MachTimebaseInfo {
        numer: u32,
        denom: u32,
    }

    extern "C" {
        fn mach_continuous_time() -> u64;
        fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
    }

    static TIMEBASE: std::sync::OnceLock<Option<(u32, u32)>> = std::sync::OnceLock::new();
    let (numer, denom) = (*TIMEBASE.get_or_init(|| {
        let mut info = MachTimebaseInfo { numer: 0, denom: 0 };
        // SAFETY: `info` points to writable storage of the correct type.
        let result = unsafe { mach_timebase_info(&mut info) };
        if result == 0 && info.denom != 0 {
            Some((info.numer, info.denom))
        } else {
            None
        }
    }))?;

    // mach_continuous_time includes time spent asleep, matching GetTickCount64.
    // SAFETY: the symbol has no preconditions and cannot fail.
    let ticks = unsafe { mach_continuous_time() };
    let nanos = (u128::from(ticks) * u128::from(numer) / u128::from(denom)) as u64;
    Some(nanos / 1_000_000)
}

#[cfg(all(
    not(windows),
    not(target_os = "macos"),
    not(all(target_os = "linux", target_pointer_width = "64"))
))]
thread_local! {
    static CLOCK: Cell<Option<TickClock>> = const { Cell::new(None) };
}

#[cfg(all(
    not(windows),
    not(target_os = "macos"),
    not(all(target_os = "linux", target_pointer_width = "64"))
))]
pub(crate) fn current_ticks() -> Result<u64, RailIdError> {
    CLOCK.with(|cell| {
        let mut clock = match cell.get() {
            Some(clock) => clock,
            None => TickClock::new()?,
        };
        let ticks = clock.now()?;
        cell.set(Some(clock));
        Ok(ticks)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_clock_does_not_go_backwards_within_a_tick() {
        let mut clock = TickClock::new().expect("clock");
        let first = clock.now().expect("first tick");
        let second = clock.now().expect("second tick");
        assert_eq!(first, second);
    }

    #[test]
    fn current_tick_is_non_decreasing() {
        let first = current_ticks().expect("first tick");
        let second = current_ticks().expect("second tick");
        assert!(second >= first);
    }

    #[test]
    fn fork_generation_refreshes_the_clock() {
        let mut clock = TickClock::new().expect("clock");
        let generation = clock.generation;
        crate::fork::reset();
        let _ = clock.now().expect("tick after reset");
        assert_ne!(clock.generation, generation);
    }

    #[cfg(any(
        target_os = "macos",
        all(target_os = "linux", target_pointer_width = "64")
    ))]
    #[test]
    fn monotonic_millis_is_non_decreasing() {
        if let (Some(first), Some(second)) = (monotonic_millis(), monotonic_millis()) {
            assert!(second >= first);
        }
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn linux_coarse_clock_is_uptime_not_wall_time() {
        let monotonic = monotonic_millis().expect("monotonic clock");
        let wall = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("wall clock")
            .as_millis() as u64;
        assert!(
            wall.saturating_sub(monotonic) > 1_000_000_000,
            "clock resembles wall time: wall={wall} monotonic={monotonic}"
        );
    }
}
