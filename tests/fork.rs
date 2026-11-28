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

use std::fs;

use railid::v2::{Format, Preset};
use railid::{generate_os_only, Profile};

extern "C" {
    fn fork() -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn _exit(status: i32) -> !;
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
    output
}

#[test]
#[ignore = "manual: forks the test process"]
fn fork_does_not_replay_buffered_randomness() {
    // Warm the thread-local pool and the tick clock in the parent.
    for _ in 0..4 {
        let _ = generate_os_only().unwrap();
    }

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

    assert_eq!(parent_ids.len(), 8);
    assert_eq!(child_ids.len(), 8);
    for (parent_id, child_id) in parent_ids.iter().zip(child_ids.iter()) {
        assert_ne!(
            parent_id, child_id,
            "the child replayed the parent's buffered randomness"
        );
    }

    let _ = fs::remove_file(parent_path);
    let _ = fs::remove_file(child_path);
}
