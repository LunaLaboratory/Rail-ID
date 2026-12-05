//! Manual fork regression test.
//!
//! `fork()` copies the thread-local OS byte pool and tick caches. The library
//! registers a `pthread_atfork` child handler that invalidates them and the
//! child TPM context is reopened. This test is ignored by default because
//! forking a multithreaded test process is platform-sensitive; run it with:
//!
//! ```text
//! cargo test --test fork -- --ignored --nocapture
//! ```

#![cfg(unix)]

use std::collections::HashSet;
use std::fs;

use railid::v2::{Format, Preset};
use railid::v4::{self, Id126};
use railid::v5::{self, Id126 as V5Id126, Id192 as V5Id192};
use railid::{generate_os_only, Profile};

extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
}

const V1: usize = 4;
const V2: usize = 4;
const V4_SINGLE: usize = 4;
const BATCH: usize = 1024;
const V5_192_SINGLE: usize = 4;
const V5_126_SINGLE: usize = 4;

const V4_START: usize = V1 + V2;
const V5_192_START: usize = V4_START + V4_SINGLE + BATCH;
const V5_126_START: usize = V5_192_START + V5_192_SINGLE + BATCH;
const TOTAL: usize = V5_126_START + V5_126_SINGLE + BATCH;

fn encoded_ids(bytes: Vec<u8>, width: usize) -> Vec<String> {
    bytes
        .chunks_exact(width)
        .map(|chunk| std::str::from_utf8(chunk).expect("ASCII ID").to_owned())
        .collect()
}

fn v4_ids() -> Vec<String> {
    let mut ids = Vec::with_capacity(V4_SINGLE + BATCH);
    for _ in 0..V4_SINGLE {
        ids.push(Id126::generate_os_only().unwrap().encode());
    }
    ids.extend(encoded_ids(
        v4::generate_many_encoded(BATCH, Profile::OsOnlyDegraded).unwrap(),
        21,
    ));
    ids
}

fn v5_ids() -> Vec<String> {
    let mut ids = Vec::with_capacity(V5_192_SINGLE + V5_126_SINGLE + 2 * BATCH);
    for _ in 0..V5_192_SINGLE {
        ids.push(V5Id192::generate_os_only().unwrap().encode());
    }
    ids.extend(encoded_ids(
        v5::generate_many_192_encoded(BATCH, Profile::OsOnlyDegraded).unwrap(),
        32,
    ));
    for _ in 0..V5_126_SINGLE {
        ids.push(V5Id126::generate_os_only().unwrap().encode());
    }
    ids.extend(encoded_ids(
        v5::generate_many_126_encoded(BATCH, Profile::OsOnlyDegraded).unwrap(),
        21,
    ));
    ids
}

fn batch() -> String {
    let mut output = String::new();
    for _ in 0..V1 {
        output.push_str(&generate_os_only().unwrap().encode());
        output.push('\n');
    }
    let format = Format::preset(Preset::B192);
    for _ in 0..V2 {
        let id = railid::v2::generate_with_profile(&format, Profile::OsOnlyDegraded).unwrap();
        output.push_str(&id.encode());
        output.push('\n');
    }
    for id in v4_ids().into_iter().chain(v5_ids()) {
        output.push_str(&id);
        output.push('\n');
    }
    output
}

#[test]
#[ignore = "manual: forks the test process"]
fn fork_does_not_replay_buffered_randomness() {
    // Warm the thread-local pool, the tick clock, and all format paths in the
    // parent, including 1K batches that fill the OS byte pool.
    for _ in 0..V1 {
        let _ = generate_os_only().unwrap();
    }
    let _ = Id126::generate_os_only().unwrap();
    let _ = v4::generate_many_encoded(BATCH, Profile::OsOnlyDegraded).unwrap();
    let _ = V5Id192::generate_os_only().unwrap();
    let _ = V5Id126::generate_os_only().unwrap();
    let _ = v5::generate_many_192_encoded(BATCH, Profile::OsOnlyDegraded).unwrap();
    let _ = v5::generate_many_126_encoded(BATCH, Profile::OsOnlyDegraded).unwrap();

    let parent_path = std::env::temp_dir().join("railid_fork_parent.txt");
    let child_path = std::env::temp_dir().join("railid_fork_child.txt");

    let pid = unsafe { fork() };
    if pid == 0 {
        fs::write(&child_path, batch()).unwrap();
        unsafe { _exit(0) };
    }

    let parent = batch();
    fs::write(&parent_path, &parent).unwrap();

    let mut status = 0;
    unsafe {
        waitpid(pid, &mut status, 0);
    }

    let child = fs::read_to_string(&child_path).unwrap();
    let parent_ids: Vec<&str> = parent.lines().collect();
    let child_ids: Vec<&str> = child.lines().collect();

    assert_eq!(parent_ids.len(), TOTAL);
    assert_eq!(child_ids.len(), TOTAL);

    let parent_set: HashSet<&str> = parent_ids.iter().copied().collect();
    assert_eq!(parent_set.len(), TOTAL, "duplicate ID in the parent");
    assert_eq!(
        child_ids.iter().copied().collect::<HashSet<_>>().len(),
        TOTAL,
        "duplicate ID in the child"
    );
    for child_id in &child_ids {
        assert!(
            !parent_set.contains(child_id),
            "the child replayed a parent ID: {child_id}"
        );
    }

    // Every generated value is well-formed and round-trips. v4 and v5-126
    // share the 21-character shape, so they are checked by position.
    let mut v4_count = 0;
    let mut v5_192_count = 0;
    let mut v5_126_count = 0;
    for ids in [&parent_ids[..], &child_ids[..]] {
        for id in &ids[V4_START..V5_192_START] {
            assert_eq!(Id126::decode(id).expect("well-formed v4 ID").encode(), *id);
            v4_count += 1;
        }
        for id in &ids[V5_192_START..V5_126_START] {
            assert_eq!(
                V5Id192::decode(id).expect("well-formed v5-192 ID").encode(),
                *id
            );
            v5_192_count += 1;
        }
        for id in &ids[V5_126_START..TOTAL] {
            assert_eq!(
                V5Id126::decode(id).expect("well-formed v5-126 ID").encode(),
                *id
            );
            v5_126_count += 1;
        }
    }
    assert_eq!(v4_count, 2 * (V4_SINGLE + BATCH));
    assert_eq!(v5_192_count, 2 * (V5_192_SINGLE + BATCH));
    assert_eq!(v5_126_count, 2 * (V5_126_SINGLE + BATCH));

    let _ = fs::remove_file(parent_path);
    let _ = fs::remove_file(child_path);
}
