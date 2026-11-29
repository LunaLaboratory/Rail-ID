//! Cached 100 ms timestamp clock.
//!
//! The RailID timestamp has 100 ms resolution. Calling `SystemTime::now` for
//! every ID is unnecessary within one tick, so the default single-ID path uses
//! a thread-local clock. Bulk workers use one clock per worker.
//!
//! The cache is bounded to 100 ms and never moves backwards if the wall clock is
//! adjusted backwards. Explicit-time APIs (`generate_with_profile_and_time` and
//! `generate_with_source`) are unaffected.

#[cfg(not(windows))]
use std::cell::Cell;
use std::time::{Duration, Instant, SystemTime};

use crate::{ticks_from_system_time, RailIdError};

const TICK_DURATION: Duration = Duration::from_millis(100);

#[derive(Clone, Copy)]
pub(crate) struct TickClock {
    next_refresh: Instant,
    ticks: u64,
    generation: u64,
}

impl TickClock {
    pub(crate) fn new() -> Result<Self, RailIdError> {
        let now = Instant::now();
        let ticks = ticks_from_system_time(SystemTime::now())?;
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
            let ticks = ticks_from_system_time(SystemTime::now())?;
            self.ticks = ticks;
            self.next_refresh = Instant::now() + TICK_DURATION;
            return Ok(ticks);
        }

        let now = Instant::now();
        if now < self.next_refresh {
            return Ok(self.ticks);
        }

        let ticks = ticks_from_system_time(SystemTime::now())?;
        // Never emit a timestamp older than one already emitted by this clock.
        self.ticks = self.ticks.max(ticks);
        self.next_refresh = now + TICK_DURATION;
        Ok(self.ticks)
    }
}

#[cfg(not(windows))]
thread_local! {
    static CLOCK: Cell<Option<TickClock>> = const { Cell::new(None) };
}

#[cfg(not(windows))]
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

/// Windows fast path: `GetTickCount64` advances through sleep and costs a few
/// cycles. The wall clock is resynchronized once per 100 ms tick.
#[cfg(windows)]
#[allow(unsafe_code)]
pub(crate) fn current_ticks() -> Result<u64, RailIdError> {
    use std::cell::Cell;
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;

    #[derive(Clone, Copy)]
    struct FastClock {
        ticks: u64,
        synced_ms: u64,
        generation: u64,
    }

    thread_local! {
        static FAST_CLOCK: Cell<Option<FastClock>> = const { Cell::new(None) };
    }

    let milliseconds = unsafe { GetTickCount64() };
    let generation = crate::fork::generation();
    if let Some(clock) = FAST_CLOCK.with(Cell::get) {
        if clock.generation == generation
            && milliseconds >= clock.synced_ms
            && milliseconds - clock.synced_ms < 100
        {
            return Ok(clock.ticks);
        }
    }

    let ticks = ticks_from_system_time(SystemTime::now())?;
    let ticks = FAST_CLOCK.with(|cell| {
        let previous = cell.get().map_or(0, |clock| clock.ticks);
        let ticks = ticks.max(previous);
        cell.set(Some(FastClock {
            ticks,
            synced_ms: milliseconds,
            generation,
        }));
        ticks
    });
    Ok(ticks)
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
}
