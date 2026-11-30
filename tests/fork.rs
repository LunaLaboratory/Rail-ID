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
use railid::{generate_os_only, Profile};

extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
}

fn v4_ids() -> Vec<String> {
    let mut ids = Vec::with_capacity(4 + 1024);
    for _ in 0..4 {
        ids.push(Id126::generate_os_only().unwrap().encode());
    }
    let batch = v4::generate_many_encoded(1024, Profile::OsOnlyDegraded).unwrap();
    for segment in batch.chunks_exact(21) {
        ids.push(
            std::str::from_utf8(segment)
                .expect("ASCII v4 batch")
                .to_owned(),
        );
    }
    ids
}

fn batch() -> String {
    let mut output = String::new();
    for _ in 0..4 {
        output.push_str(&generate_os_only().unwrap().encode());
        output.push('\n');
    }
    let format = Format::preset(Preset::B192);
    for _ in 0..4 {
        let id = railid::v2::generate_with_profile(&format, Profile::OsOnlyDegraded).unwrap();
        output.push_str(&id.encode());
        output.push('\n');
    }
    for id in v4_ids() {
        output.push_str(&id);
        output.push('\n');
    }
    output
}

#[test]
#[ignore = "manual: forks the test process"]
fn fork_does_not_replay_buffered_randomness() {
    // Warm the thread-local pool, the tick clock, and the v4 day path in the
    // parent, including a 1K v4 batch that fills the OS byte pool.
    for _ in 0..4 {
        let _ = generate_os_only().unwrap();
    }
    let _ = Id126::generate_os_only().unwrap();
    let _ = v4::generate_many_encoded(1024, Profile::OsOnlyDegraded).unwrap();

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

    // 4 v1 + 4 v2 + 4 single v4 + 1024 v4 batch IDs.
    const TOTAL: usize = 4 + 4 + 4 + 1024;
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

    // Every v4 value is well-formed and round-trips.
    let mut v4_count = 0;
    for id in parent_ids.iter().chain(child_ids.iter()) {
        if id.len() == 21 {
            let decoded = Id126::decode(id).expect("well-formed v4 ID");
            assert_eq!(decoded.encode(), *id);
            v4_count += 1;
        }
    }
    assert_eq!(v4_count, 2 * (4 + 1024));

    let _ = fs::remove_file(parent_path);
    let _ = fs::remove_file(child_path);
}
