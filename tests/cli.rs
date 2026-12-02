//! End-to-end checks for the `railid` command-line helper.

use std::process::Command;

use railid::v4::Id126;
use railid::RailId;

fn railid() -> Command {
    Command::new(env!("CARGO_BIN_EXE_railid"))
}

#[test]
fn version_flag_prints_crate_version() {
    let output = railid().arg("--version").output().expect("run railid");
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("utf-8");
    assert!(stdout.starts_with("railid "));
    assert!(stdout.contains(railid::VERSION));
}

#[test]
fn help_is_printed_for_no_arguments() {
    let output = railid().output().expect("run railid");
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).expect("utf-8");
    assert!(stdout.contains("railid generate"));
}

#[test]
fn degraded_generation_and_batch_are_valid() {
    let single = railid()
        .args(["generate", "--degraded"])
        .output()
        .expect("run railid");
    assert!(single.status.success());
    let single = String::from_utf8(single.stdout).expect("utf-8");
    let single = single.trim();
    assert_eq!(single.len(), 32);
    RailId::decode(single).expect("valid generated ID");

    let batch = railid()
        .args(["generate-many", "3", "--degraded"])
        .output()
        .expect("run railid");
    assert!(batch.status.success());
    let batch = String::from_utf8(batch.stdout).expect("utf-8");
    let lines: Vec<_> = batch.lines().collect();
    assert_eq!(lines.len(), 3);
    for line in lines {
        assert_eq!(line.len(), 32);
        RailId::decode(line).expect("valid batch ID");
    }
}

#[test]
fn raw_batch_has_no_separators() {
    let output = railid()
        .args(["generate-many", "3", "--degraded", "--raw"])
        .output()
        .expect("run railid");
    assert!(output.status.success());
    assert_eq!(output.stdout.len(), 3 * 32);
    for chunk in output.stdout.chunks_exact(32) {
        assert!(chunk.is_ascii());
        RailId::decode(std::str::from_utf8(chunk).expect("utf-8")).expect("valid raw ID");
    }
}

#[test]
fn batch_can_be_written_to_a_file() {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("railid-cli-{}-{unique}.txt", std::process::id()));
    std::fs::write(&path, b"old content").expect("seed output file");

    let output = railid()
        .args(["generate-many", "2", "--degraded", "--output"])
        .arg(&path)
        .output()
        .expect("run railid");
    assert!(output.status.success());
    assert!(output.stdout.is_empty());

    let text = std::fs::read_to_string(&path).expect("read batch file");
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 2);
    for line in lines {
        RailId::decode(line).expect("valid file ID");
    }
    let _ = std::fs::remove_file(&path);
}

#[cfg(unix)]
#[test]
fn output_replaces_a_symlink_without_following_it() {
    use std::os::unix::fs::symlink;

    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let directory = std::env::temp_dir().join(format!(
        "railid-cli-symlink-{}-{unique}",
        std::process::id()
    ));
    std::fs::create_dir_all(&directory).expect("temp directory");
    let target = directory.join("target.txt");
    let link = directory.join("link.txt");
    std::fs::write(&target, b"keep").expect("target");
    symlink(&target, &link).expect("symlink");

    let output = railid()
        .args(["generate-many", "1", "--degraded", "--output"])
        .arg(&link)
        .output()
        .expect("run railid");
    assert!(output.status.success());
    assert_eq!(std::fs::read(&target).expect("target after"), b"keep");
    let generated = std::fs::read_to_string(&link).expect("link after");
    RailId::decode(generated.trim()).expect("valid ID");
    let _ = std::fs::remove_dir_all(&directory);
}

#[cfg(unix)]
#[test]
fn output_to_dev_null_keeps_the_device() {
    use std::os::unix::fs::FileTypeExt;

    let output = railid()
        .args(["generate-many", "1", "--degraded", "--output", "/dev/null"])
        .output()
        .expect("run railid");
    assert!(output.status.success());
    let metadata = std::fs::metadata("/dev/null").expect("device metadata");
    assert!(metadata.file_type().is_char_device());
}

#[test]
fn decode_and_inspect_round_trip() {
    let id = RailId::from_parts(42, [0u8; 19]).expect("known ID");
    let encoded = id.encode();

    let decoded = railid()
        .args(["decode", &encoded])
        .output()
        .expect("run railid");
    assert!(decoded.status.success());
    assert_eq!(
        String::from_utf8(decoded.stdout).expect("utf-8").trim(),
        encoded
    );

    let inspected = railid()
        .args(["inspect", &encoded])
        .output()
        .expect("run railid");
    assert!(inspected.status.success());
    let inspected = String::from_utf8(inspected.stdout).expect("utf-8");
    assert!(inspected.contains("timestamp_ticks: 42"));
    assert!(inspected.contains(&encoded));
}

#[test]
fn invalid_input_exits_with_code_two() {
    let invalid = railid()
        .args(["decode", "not-a-railid"])
        .output()
        .expect("run railid");
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("decode failed"));

    let unknown = railid().arg("wat").output().expect("run railid");
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown command"));
}

#[test]
fn v4_degraded_generation_is_21_ascii_characters() {
    let output = railid()
        .args(["generate", "--v4", "--degraded"])
        .output()
        .expect("run railid");
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).expect("utf-8");
    let id = text.trim();
    assert_eq!(id.len(), 21);
    assert!(id.is_ascii());
    Id126::decode(id).expect("valid generated v4 ID");
}

#[test]
fn v4_decode_round_trips() {
    let id = Id126::from_parts(42, [0x5Au8; 13]).expect("known v4 ID");
    let encoded = id.encode();

    let decoded = railid()
        .args(["decode", "--v4", &encoded])
        .output()
        .expect("run railid");
    assert!(decoded.status.success());
    assert_eq!(
        String::from_utf8(decoded.stdout).expect("utf-8").trim(),
        encoded
    );

    // The flag may also follow the ID.
    let trailing = railid()
        .args(["decode", &encoded, "--v4"])
        .output()
        .expect("run railid");
    assert!(trailing.status.success());
    assert_eq!(
        String::from_utf8(trailing.stdout).expect("utf-8").trim(),
        encoded
    );
}

#[test]
fn v4_inspect_prints_day_and_random_fields() {
    let random = [0xABu8; 13];
    let id = Id126::from_parts(42, random).expect("known v4 ID");
    let encoded = id.encode();

    let inspected = railid()
        .args(["inspect", "--v4", &encoded])
        .output()
        .expect("run railid");
    assert!(inspected.status.success());
    let text = String::from_utf8(inspected.stdout).expect("utf-8");

    let seconds = railid::v4::EPOCH_UNIX_SECONDS + 42 * 86_400;
    let millis = railid::v4::EPOCH_UNIX_MILLIS + 42 * 86_400_000;
    assert!(text.contains(&format!("id:              {encoded}")));
    assert!(text.contains("timestamp_days:  42"));
    assert!(text.contains(&format!("unix_seconds:    {seconds}")));
    assert!(text.contains(&format!("unix_millis:     {millis}")));
    // 102-bit masked random: 0xAB & 0x3F == 0x2B, then 12 bytes of 0xAB.
    assert!(text.contains(&format!("random_hex:      2b{}", "ab".repeat(12))));
}

#[test]
fn v4_rejects_v2_options() {
    let output = railid()
        .args(["generate", "--v4", "--bits", "126"])
        .output()
        .expect("run railid");
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--v4 cannot be combined"));
}

#[test]
fn v4_malformed_ids_are_rejected() {
    for input in [
        "AAAAAAAAAAAAAAAAAAAA",
        "AAAAAAAAAAAAAAAAAAAA=",
        "!!!!!!!!!!!!!!!!!!!!!",
    ] {
        let output = railid()
            .args(["decode", "--v4", input])
            .output()
            .expect("run railid");
        assert_eq!(output.status.code(), Some(2), "input: {input}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("decode failed"));
    }
}

#[test]
fn v4_default_profile_is_fail_closed_without_tpm() {
    let output = railid()
        .args(["generate", "--v4"])
        .output()
        .expect("run railid");

    #[cfg(not(feature = "tpm"))]
    {
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("generation failed"));
        assert!(stderr.contains("TPM 2.0 is unavailable"));
        assert!(output.stdout.is_empty());
    }

    // With the TPM backend linked, a machine without a usable TPM must still
    // fail closed; a machine with one produces a valid 21-character ID.
    #[cfg(feature = "tpm")]
    {
        if output.status.success() {
            let text = String::from_utf8(output.stdout).expect("utf-8");
            let id = text.trim();
            assert_eq!(id.len(), 21);
            Id126::decode(id).expect("valid TPM v4 ID");
        } else {
            assert_eq!(output.status.code(), Some(2));
            assert!(output.stdout.is_empty());
            assert!(String::from_utf8_lossy(&output.stderr).contains("generation failed"));
        }
    }
}

#[test]
fn v5_generation_and_explicit_decoding() {
    for (flag, len) in [("--v5-192", 32usize), ("--v5-126", 21)] {
        let output = railid()
            .args(["generate", flag, "--degraded"])
            .output()
            .expect("run railid");
        assert!(
            output.status.success(),
            "{flag}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8(output.stdout).expect("utf-8");
        let id = text.trim();
        assert_eq!(id.len(), len);

        let decoded = railid()
            .args(["decode", flag, id])
            .output()
            .expect("run railid");
        assert!(decoded.status.success());
        assert_eq!(String::from_utf8(decoded.stdout).expect("utf-8").trim(), id);

        let inspected = railid()
            .args(["inspect", flag, id])
            .output()
            .expect("run railid");
        assert!(inspected.status.success());
        let report = String::from_utf8(inspected.stdout).expect("utf-8");
        assert!(report.contains("timestamp:       none"));
        assert!(report.contains("random_hex:"));
    }
}

#[test]
fn v5_decode_requires_the_explicit_selector() {
    let id = "A".repeat(32);
    let output = railid()
        .args(["decode", "--v5-192", &id])
        .output()
        .expect("run railid");
    assert!(output.status.success());

    // Without a selector the 32-character string is read as v1, which is a
    // different format. This is why callers must store an external format tag.
    let output = railid().args(["decode", &id]).output().expect("run railid");
    assert!(output.status.success());

    let invalid = railid()
        .args(["decode", "--v5-126", "AAAA"])
        .output()
        .expect("run railid");
    assert_eq!(invalid.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&invalid.stderr).contains("decode failed"));
}

#[test]
fn v5_flags_cannot_be_combined_with_other_formats() {
    for extra in [&["--v4"][..], &["--bits", "126", "--force"][..]] {
        let mut args: Vec<&str> = vec!["generate", "--v5-192"];
        args.extend_from_slice(extra);
        let output = railid().args(&args).output().expect("run railid");
        assert_eq!(output.status.code(), Some(2), "args: {args:?}");
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot be combined"));
    }
}
