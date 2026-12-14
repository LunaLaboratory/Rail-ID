//! Effective worker cap for parallel OS-only batch generation.
//!
//! `std::thread::available_parallelism` reports the CPUs visible to the
//! process, but on Windows it ignores a restricted process affinity mask. On
//! Linux it can also overestimate a container that is throttled by a cgroup
//! CPU quota. Spawning more scoped workers than the process may actually run
//! adds startup and contention cost, so the batch paths ask this module for a
//! cap instead of calling `available_parallelism` directly.
//!
//! `RAILID_MAX_WORKERS` is an opt-in override for hosts where the automatic
//! cap is still wrong (for example a container whose quota is not visible in
//! `/sys/fs/cgroup`). It is read once per process, parsed as a decimal
//! `usize`, and clamped to `1..=platform_cpus`. Unset, empty, or invalid values
//! keep the automatic cap.

use std::sync::OnceLock;

/// Opt-in environment variable that caps scoped workers.
pub(crate) const MAX_WORKERS_ENV: &str = "RAILID_MAX_WORKERS";

static EFFECTIVE_CPUS: OnceLock<usize> = OnceLock::new();

/// Return the effective CPU cap for this process, resolved once.
pub(crate) fn effective_cpus() -> usize {
    *EFFECTIVE_CPUS.get_or_init(|| {
        let raw = std::env::var(MAX_WORKERS_ENV).ok();
        resolve_cpus(platform_cpus(), raw.as_deref())
    })
}

/// Apply the optional override to a platform CPU count.
///
/// Pure so the parsing and clamping rules can be tested without mutating the
/// process environment or depending on the host.
fn resolve_cpus(platform_cpus: usize, raw: Option<&str>) -> usize {
    let platform_cpus = platform_cpus.max(1);
    match parse_max_workers(raw) {
        Some(limit) => limit.min(platform_cpus),
        None => platform_cpus,
    }
}

/// Parse `RAILID_MAX_WORKERS`.
///
/// Returns `None` when the variable is absent, empty, or not a decimal
/// integer. `0` is clamped to one worker, matching the lower bound of the
/// worker policy. Values above `usize::MAX` are invalid and fall back to the
/// automatic cap.
fn parse_max_workers(raw: Option<&str>) -> Option<usize> {
    let value = raw?.trim();
    if value.is_empty() {
        return None;
    }
    value.parse::<usize>().ok().map(|parsed| parsed.max(1))
}

/// CPUs the process may actually use: visible parallelism, then the tighter of
/// the process affinity mask and any cgroup CPU quota.
fn platform_cpus() -> usize {
    let visible = std::thread::available_parallelism()
        .map(|count| count.get())
        .unwrap_or(1)
        .max(1);

    #[cfg(windows)]
    {
        if let Some(affinity) = process_affinity_cpus() {
            return visible.min(affinity).max(1);
        }
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(quota) = cgroup_cpu_limit() {
            return visible.min(quota).max(1);
        }
    }

    visible
}

/// Number of CPUs in the current process affinity mask.
///
/// `GetProcessAffinityMask` fails with `ERROR_INVALID_PARAMETER` when the
/// process spans more than one processor group (more than 64 CPUs on x64), in
/// which case the caller keeps the `available_parallelism` estimate.
#[cfg(windows)]
#[allow(unsafe_code)]
fn process_affinity_cpus() -> Option<usize> {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessAffinityMask};

    let mut process_mask = 0usize;
    let mut system_mask = 0usize;
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle for the calling
    // process that needs no cleanup, and both output pointers refer to live,
    // writable `usize` storage. The call does not retain either pointer.
    let ok =
        unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut process_mask, &mut system_mask) };
    if ok == 0 || process_mask == 0 {
        return None;
    }
    Some(process_mask.count_ones() as usize)
}

/// Number of CPUs allowed by a cgroup CPU quota, if one is configured.
///
/// cgroup v2 exposes a single `cpu.max` file (`quota period`, or `max` when
/// unlimited). cgroup v1 splits the values into `cpu.cfs_quota_us` and
/// `cpu.cfs_period_us`. The quota is rounded up because a fractional CPU still
/// allows one worker.
#[cfg(target_os = "linux")]
fn cgroup_cpu_limit() -> Option<usize> {
    if let Ok(text) = std::fs::read_to_string("/sys/fs/cgroup/cpu.max") {
        if let Some(limit) = parse_cgroup_v2_cpu_max(&text) {
            return Some(limit);
        }
    }

    let quota = read_i64("/sys/fs/cgroup/cpu/cpu.cfs_quota_us")?;
    let period = read_i64("/sys/fs/cgroup/cpu/cpu.cfs_period_us")?;
    cpu_limit_from_quota(quota, period)
}

/// Parse the cgroup v2 `cpu.max` format: `"<quota> <period>"` or `"max ..."`.
#[cfg(target_os = "linux")]
fn parse_cgroup_v2_cpu_max(text: &str) -> Option<usize> {
    let mut fields = text.split_whitespace();
    let quota = fields.next()?;
    if quota == "max" {
        return None;
    }
    let quota = quota.parse::<i64>().ok()?;
    let period = fields.next()?.parse::<i64>().ok()?;
    cpu_limit_from_quota(quota, period)
}

/// Convert a cgroup quota/period pair into a worker limit.
#[cfg(target_os = "linux")]
fn cpu_limit_from_quota(quota: i64, period: i64) -> Option<usize> {
    if quota <= 0 || period <= 0 {
        return None;
    }
    // `i64::div_ceil` is still unstable, and both values are positive here.
    let limit = quota / period + i64::from(quota % period != 0);
    Some(usize::try_from(limit).ok()?.max(1))
}

#[cfg(target_os = "linux")]
fn read_i64(path: &str) -> Option<i64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

/// Run `fill` over disjoint `chunk_len`-byte segments of `output` in scoped
/// worker threads, joining every worker before returning.
///
/// The first worker error (in segment order) is returned. A worker panic —
/// including `scope.spawn` failing when the OS refuses a thread — is
/// contained and reported as `worker_failure`, unless a worker already
/// returned an error. This is the shared supervision used by the v4 and v5
/// parallel batch fills; the caller decides the worker count and chunk size
/// and keeps the serial fallback for small batches.
///
/// # Panics
///
/// Panics if `chunk_len` is zero (via `chunks_mut`).
pub(crate) fn fill_segments<E>(
    output: &mut [u8],
    chunk_len: usize,
    worker_failure: E,
    fill: impl Fn(usize, &mut [u8]) -> Result<(), E> + Sync,
) -> Result<(), E>
where
    E: Clone + Send,
{
    use std::panic::{catch_unwind, AssertUnwindSafe};

    debug_assert!(chunk_len > 0);
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        std::thread::scope(|scope| {
            let segments = output.len().div_ceil(chunk_len);
            let mut handles = Vec::with_capacity(segments);
            for (index, segment) in output.chunks_mut(chunk_len).enumerate() {
                let fill = &fill;
                handles.push(scope.spawn(move || fill(index, segment)));
            }

            // Join every worker so an error in one segment does not leave
            // the others unjoined. Preserve the first error; a panic only
            // becomes `worker_failure` when no worker returned an error.
            let mut first_error = None;
            let mut panicked = false;
            for handle in handles {
                match handle.join() {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => {
                        if first_error.is_none() {
                            first_error = Some(error);
                        }
                    }
                    Err(_) => panicked = true,
                }
            }

            if let Some(error) = first_error {
                Err(error)
            } else if panicked {
                Err(worker_failure.clone())
            } else {
                Ok(())
            }
        })
    }));

    match outcome {
        Ok(result) => result,
        // `scope.spawn` panics when the OS refuses a thread (EAGAIN), and an
        // unexpected panic can surface while the scope unwinds. Contain both.
        Err(_) => Err(worker_failure),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_accepts_decimal_values() {
        assert_eq!(parse_max_workers(Some("1")), Some(1));
        assert_eq!(parse_max_workers(Some("4")), Some(4));
        assert_eq!(parse_max_workers(Some(" 12 ")), Some(12));
    }

    #[test]
    fn parse_clamps_zero_to_one() {
        assert_eq!(parse_max_workers(Some("0")), Some(1));
        assert_eq!(resolve_cpus(12, Some("0")), 1);
    }

    #[test]
    fn parse_rejects_empty_and_invalid_values() {
        for value in ["", " ", "four", "-1", "4.0", "0x4", "4x"] {
            assert_eq!(parse_max_workers(Some(value)), None, "{value:?}");
            assert_eq!(resolve_cpus(12, Some(value)), 12, "{value:?}");
        }
        assert_eq!(parse_max_workers(None), None);
    }

    #[test]
    fn huge_values_are_clamped_or_ignored() {
        // Fits `usize` and is clamped to the platform count.
        assert_eq!(resolve_cpus(12, Some("999999")), 12);
        // Larger than `usize::MAX` is invalid and keeps the automatic cap.
        assert_eq!(resolve_cpus(12, Some("99999999999999999999999999")), 12);
    }

    #[test]
    fn override_can_only_lower_the_cap() {
        assert_eq!(resolve_cpus(12, Some("4")), 4);
        assert_eq!(resolve_cpus(2, Some("4")), 2);
        assert_eq!(resolve_cpus(0, Some("4")), 1);
        assert_eq!(resolve_cpus(0, None), 1);
    }

    #[cfg(windows)]
    #[test]
    fn affinity_cap_never_exceeds_the_process_mask() {
        let affinity = process_affinity_cpus().expect("affinity mask");
        assert!(affinity >= 1);
        eprintln!(
            "process affinity: {affinity}, platform cap: {}",
            platform_cpus()
        );
        assert!(
            platform_cpus() <= affinity,
            "platform_cpus={} affinity={affinity}",
            platform_cpus()
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn cgroup_v2_cpu_max_is_parsed() {
        assert_eq!(parse_cgroup_v2_cpu_max("max 100000\n"), None);
        assert_eq!(parse_cgroup_v2_cpu_max("200000 100000\n"), Some(2));
        assert_eq!(parse_cgroup_v2_cpu_max("150000 100000\n"), Some(2));
        assert_eq!(parse_cgroup_v2_cpu_max("1000 100000\n"), Some(1));
        assert_eq!(parse_cgroup_v2_cpu_max("not a quota"), None);
    }
}
