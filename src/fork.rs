//! Fork detection for buffered randomness and cached timestamps.
//!
//! `fork(2)` copies the whole address space, including the thread-local OS
//! byte pool and the tick caches. Without invalidation the child would replay
//! the parent's buffered bytes and emit duplicate identifiers. A
//! `pthread_atfork` child handler advances a process-wide generation counter;
//! each cache compares that counter with a single atomic load.

use std::sync::atomic::{AtomicU64, Ordering};

static GENERATION: AtomicU64 = AtomicU64::new(0);

#[cfg(unix)]
#[allow(unsafe_code)]
mod platform {
    //! `pthread_atfork` registration.
    //!
    //! The handler only performs an atomic increment, which is async-signal
    //! safe and does not touch the allocator, locks, or thread-local storage.

    use std::sync::atomic::Ordering;
    use std::sync::Once;

    use super::GENERATION;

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
            // that only performs an atomic operation. A registration failure
            // leaves the generation unchanged; callers can still use
            // `reset_after_fork`.
            let _ = unsafe { pthread_atfork(None, None, Some(child_handler)) };
        });
    }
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
