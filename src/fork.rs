//! Fork detection for buffered randomness and cached timestamps.
//!
//! `fork(2)` copies the whole address space, including the thread-local OS
//! byte pool and the tick caches. Without invalidation the child would replay
//! the parent's buffered bytes and emit duplicate identifiers. A
//! `pthread_atfork` child handler advances a process-wide generation counter;
//! each cache compares that counter with a single atomic load. If registration
//! fails, the OS byte pool is bypassed and fills directly from the OS instead.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Active only when fork safety is ensured: set on successful
/// `pthread_atfork` registration; `true` by default where `fork(2)` does not
/// exist.
static REGISTERED: AtomicBool = AtomicBool::new(!cfg!(unix));

#[cfg(unix)]
#[allow(unsafe_code)]
mod platform {
    //! `pthread_atfork` registration.
    //!
    //! The handler only performs an atomic increment, which is async-signal
    //! safe and does not touch the allocator, locks, or thread-local storage.

    use std::sync::atomic::Ordering;
    use std::sync::Once;

    use super::{GENERATION, REGISTERED};

    type Handler = unsafe extern "C" fn();

    unsafe extern "C" {
        fn pthread_atfork(
            prepare: Option<Handler>,
            parent: Option<Handler>,
            child: Option<Handler>,
        ) -> i32;
    }

    unsafe extern "C" fn child_handler() {
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn ensure_registered() {
        static REGISTER: Once = Once::new();
        REGISTER.call_once(|| {
            // SAFETY: `pthread_atfork` is called once per process with a handler
            // that only performs an atomic operation. If registration fails,
            // the flag stays false and buffered randomness is bypassed so a
            // child cannot replay inherited pool bytes.
            let result = unsafe { pthread_atfork(None, None, Some(child_handler)) };
            if result == 0 {
                REGISTERED.store(true, Ordering::Release);
            }
        });
    }
}

/// Return whether fork-safe pool invalidation is active.
///
/// On platforms without `fork(2)` there is no inherited pool to protect, so
/// this reports `true`. On Unix it reports `true` only after successful
/// `pthread_atfork` registration; a failed registration makes
/// [`crate::rand::SystemRandomSource`] bypass its thread-local pool.
pub(crate) fn atfork_registered() -> bool {
    #[cfg(unix)]
    platform::ensure_registered();
    REGISTERED.load(Ordering::Acquire)
}

#[cfg(test)]
pub(crate) fn set_atfork_registered(value: bool) {
    REGISTERED.store(value, Ordering::Release);
}

/// Return the current fork generation.
pub(crate) fn generation() -> u64 {
    #[cfg(unix)]
    platform::ensure_registered();
    GENERATION.load(Ordering::Relaxed)
}

pub(crate) fn reset() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Discard buffered randomness and cached timestamps after a fork.
///
/// `fork(2)` copies the thread-local OS byte pool and tick caches. On Unix the
/// library registers a `pthread_atfork` child handler that invalidates them
/// automatically. Call this function when:
///
/// - the platform has no `pthread_atfork` but memory is cloned by another
///   mechanism;
/// - the process was forked through a wrapper that does not run atfork
///   handlers;
/// - an embedder manages process state itself and prefers an explicit reset.
///
/// Call it in the child process after `fork()` and before generating IDs.
/// The reset applies process-wide: every thread discards its cached state on
/// the next use.
pub fn reset_after_fork() {
    reset();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_advances_the_generation() {
        let before = generation();
        reset();
        let after = generation();
        assert_ne!(before, after);
        assert!(after > before);
    }
}
