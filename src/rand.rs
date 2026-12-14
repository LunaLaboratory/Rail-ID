//! Cryptographically secure randomness acquisition and hybrid combination.

use std::cell::RefCell;

use crate::tpm;
use crate::RailIdError;
use crate::OS_RANDOM_BUFFER_BYTES;

/// Number of bytes acquired from each entropy source for one RailID.
pub const ACQUIRE_BYTES: usize = crate::id::RANDOM_ACQUIRE_BYTES;

/// A thread-local byte pool for the single-ID OS CSPRNG path.
///
/// Bulk generation already uses a bounded 8 KiB buffer per worker. The
/// single-ID path previously called `getrandom` once per ID; that dominated the
/// cost of `generate_os_only`. The pool keeps the same bound and refills only
/// when exhausted.
struct OsBytePool {
    buffer: [u8; OS_RANDOM_BUFFER_BYTES],
    position: usize,
    generation: u64,
}

impl OsBytePool {
    const fn new() -> Self {
        Self {
            buffer: [0u8; OS_RANDOM_BUFFER_BYTES],
            // Start exhausted so the first request refills from the OS.
            position: OS_RANDOM_BUFFER_BYTES,
            generation: 0,
        }
    }

    fn fill(&mut self, out: &mut [u8]) -> Result<(), RailIdError> {
        if out.is_empty() {
            return Ok(());
        }

        // A failed `pthread_atfork` registration means a forked child would not
        // bump the generation counter. Never hand out bytes from the inherited
        // pool in that case: fill directly from the OS with no inherited state.
        if !crate::fork::atfork_registered() {
            return getrandom::fill(out).map_err(|_| RailIdError::OsRandomFailure);
        }

        // A forked child inherits this buffer and its position. Invalidate the
        // buffer so the child refills from the OS instead of replaying the
        // parent's bytes.
        let generation = crate::fork::generation();
        if generation != self.generation {
            self.generation = generation;
            self.position = self.buffer.len();
            self.buffer.fill(0);
        }

        // The public `RandomSource` trait permits arbitrary lengths. Bypass the
        // pool for requests larger than the buffer instead of looping.
        if out.len() > self.buffer.len() {
            return getrandom::fill(out).map_err(|_| RailIdError::OsRandomFailure);
        }

        if self.position + out.len() > self.buffer.len() {
            getrandom::fill(&mut self.buffer).map_err(|_| RailIdError::OsRandomFailure)?;
            self.position = 0;
        }

        let end = self.position + out.len();
        out.copy_from_slice(&self.buffer[self.position..end]);
        self.position = end;
        Ok(())
    }
}

thread_local! {
    static OS_BYTE_POOL: RefCell<OsBytePool> = const { RefCell::new(OsBytePool::new()) };
}

/// A source of the two independent entropy inputs required by the TPM profile.
///
/// Implementations are primarily useful for deterministic tests and for
/// embedding RailID with an alternative TPM transport. Production code should
/// use [`SystemRandomSource`].
pub trait RandomSource {
    /// Fill `out` with cryptographically secure random bytes from the TPM 2.0
    /// RNG (`TPM2_GetRandom`).
    ///
    /// Implementations must handle partial responses and must never substitute
    /// another entropy source on failure.
    fn fill_tpm(&mut self, out: &mut [u8]) -> Result<(), RailIdError>;

    /// Fill `out` with cryptographically secure random bytes from the operating
    /// system CSPRNG.
    fn fill_os(&mut self, out: &mut [u8]) -> Result<(), RailIdError>;
}

/// The system TPM 2.0 device and operating system CSPRNG.
///
/// Without the `tpm` feature, the TPM half returns `TpmUnavailable`.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemRandomSource;

impl RandomSource for SystemRandomSource {
    #[inline]
    fn fill_tpm(&mut self, out: &mut [u8]) -> Result<(), RailIdError> {
        tpm::fill(out)
    }

    #[inline]
    fn fill_os(&mut self, out: &mut [u8]) -> Result<(), RailIdError> {
        OS_BYTE_POOL.with(|pool| pool.borrow_mut().fill(out))
    }
}

/// XOR two 19-byte buffers and retain the 150 most significant bits.
///
/// The result is a right-aligned 150-bit value in 19 bytes, so the top two bits
/// of byte 0 are always zero. The two excess least-significant bits are
/// discarded after the XOR; this is an unbiased reduction of a uniform 152-bit
/// value.
pub(crate) fn combine_hybrid(
    tpm_random: &[u8; ACQUIRE_BYTES],
    os_random: &[u8; ACQUIRE_BYTES],
) -> [u8; ACQUIRE_BYTES] {
    let mut random = [0u8; ACQUIRE_BYTES];
    let mut carry = 0u8;

    for (index, output) in random.iter_mut().enumerate() {
        let mixed = tpm_random[index] ^ os_random[index];
        *output = (mixed >> 2) | (carry << 6);
        carry = mixed & 0x03;
    }

    random
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    static POOL_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn lock_pool_tests() -> MutexGuard<'static, ()> {
        POOL_TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Restore the process-wide fork flag even if the test panics.
    struct RegistrationGuard(bool);

    impl Drop for RegistrationGuard {
        fn drop(&mut self) {
            crate::fork::set_atfork_registered(self.0);
        }
    }

    #[test]
    fn hybrid_reduction_keeps_upper_150_bits() {
        let mut tpm = [0u8; ACQUIRE_BYTES];
        let os = [0u8; ACQUIRE_BYTES];
        tpm[0] = 0xff;
        tpm[18] = 0xff;

        let random = combine_hybrid(&tpm, &os);

        // 0xff at byte 0 contributes 6 bits plus two bits carried into byte 1.
        assert_eq!(random[0], 0x3f);
        assert_eq!(random[1], 0xc0);
        // The two lowest bits of the final byte are discarded.
        assert_eq!(random[18], 0x3f);
    }

    #[test]
    fn hybrid_reduction_is_xor_before_truncation() {
        let tpm = [0x55u8; ACQUIRE_BYTES];
        let os = [0xaau8; ACQUIRE_BYTES];

        // XOR is 0xff everywhere, then reduced to 150 bits.
        let random = combine_hybrid(&tpm, &os);
        assert_eq!(random[0], 0x3f);
        assert_eq!(random[1], 0xff);
        assert_eq!(random[18], 0xff);
    }

    #[test]
    fn fork_generation_invalidates_the_pool() {
        let _lock = lock_pool_tests();
        let mut pool = OsBytePool::new();
        let mut output = [0u8; 8];
        pool.fill(&mut output).expect("initial fill");

        let generation = pool.generation;
        crate::fork::reset();
        pool.fill(&mut output).expect("fill after reset");

        assert_ne!(pool.generation, generation);
        assert_eq!(pool.position, output.len());
    }

    #[test]
    fn unregistered_atfork_bypasses_the_pool_without_consuming_it() {
        let _lock = lock_pool_tests();
        // Capture the real registration state and restore it on drop.
        let _guard = RegistrationGuard(crate::fork::atfork_registered());

        // Poison the pool so a pooled read would be detectable.
        let mut pool = OsBytePool::new();
        pool.position = 0;
        pool.buffer.fill(0xAB);
        let generation = pool.generation;

        crate::fork::set_atfork_registered(false);
        let mut output = [0u8; 8];
        pool.fill(&mut output)
            .expect("direct OS fill without fork registration");

        // Bytes came from the OS, not the inherited buffer, and the pool was
        // neither drained nor refilled.
        assert_ne!(output, [0xAB; 8]);
        assert_eq!(pool.position, 0);
        assert_eq!(pool.generation, generation);
        assert!(pool.buffer.iter().all(|&byte| byte == 0xAB));
    }
}
