//! Checked-in benchmark for the v4 native format and batch worker policy.
//!
//! ```bash
//! cargo bench --bench v4
//! cargo bench --bench v4 -- --quick
//! ```
//!
//! Measures single-ID generation, `generate_many_encoded_into` at the sizes
//! used by the v4 performance report, the allocating batch API, and the
//! `from_parts`/`encode_array` microbench. Output is Markdown with ns/ID and
//! Mops/s, so a run can be pasted into a result file.
//!
//! The `bench` profile uses fat LTO and one codegen unit (see `Cargo.toml`),
//! matching the Node addon. Absolute numbers are host-dependent: run on an
//! otherwise idle machine and compare like-for-like runs. `--quick` reduces
//! iterations for smoke checks and is not comparable with the full run.

use std::hint::black_box;
use std::time::Instant;

use railid::v4::{
    generate_many_encoded, generate_many_encoded_into, Id126, BINARY_LEN, ENCODED_LEN, RANDOM_BITS,
    RANDOM_BYTES, TIMESTAMP_MAX,
};
use railid::Profile;

/// Inputs are varied so the compiler cannot fold the assembly or encoder.
const VARIANTS: usize = 1024;
const BATCH_SIZES: [usize; 5] = [32 * 1024, 64 * 1024, 80 * 1024, 128 * 1024, 1_000_000];

#[derive(Clone, Copy)]
struct Config {
    single_iterations: usize,
    micro_iterations: usize,
    samples: usize,
    warmups: usize,
}

impl Config {
    const fn full() -> Self {
        Self {
            single_iterations: 500_000,
            micro_iterations: 2_000_000,
            samples: 5,
            warmups: 2,
        }
    }

    const fn quick() -> Self {
        Self {
            single_iterations: 100_000,
            micro_iterations: 400_000,
            samples: 3,
            warmups: 1,
        }
    }
}

fn main() {
    let mut quick = false;
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--quick" => quick = true,
            // Cargo passes its own harness flags to `harness = false` targets.
            "--bench" | "--test" => {}
            "-h" | "--help" => {
                print_help();
                return;
            }
            other => {
                eprintln!("unknown argument: {other}");
                eprintln!("try --help");
                std::process::exit(2);
            }
        }
    }

    if cfg!(debug_assertions) {
        eprintln!("warning: this is a debug build; run with `cargo bench --bench v4`");
    }

    run(if quick {
        Config::quick()
    } else {
        Config::full()
    });
}

fn print_help() {
    println!(
        "v4 RailID benchmark\n\n\
         Usage: cargo bench --bench v4 -- [OPTIONS]\n\n\
         Options:\n  \
         --quick  fewer iterations and samples (smoke check)\n  \
         -h, --help  show this help\n\n\
         RAILID_MAX_WORKERS caps the scoped batch workers for this process."
    );
}

fn run(config: Config) {
    println!("# RailID v4 benchmark");
    println!();
    print_environment();
    println!();

    let single = bench_single(&config);
    println!("## Single ID");
    println!();
    println!("| Workload | Median/ID | Throughput |");
    println!("|---|---:|---:|");
    print_row("`Id126::generate_os_only` (OS CSPRNG)", single);
    println!();

    println!("## `generate_many_encoded_into`");
    println!();
    println!("| IDs | Median/ID | Throughput |");
    println!("|---:|---:|---:|");
    for count in BATCH_SIZES {
        print_row(&format_ids(count), bench_batch_into(&config, count));
    }
    println!();

    println!("## `generate_many_encoded` (allocating)");
    println!();
    println!("| IDs | Median/ID | Throughput |");
    println!("|---:|---:|---:|");
    print_row(
        &format_ids(BATCH_SIZES[BATCH_SIZES.len() - 1]),
        bench_batch_allocate(&config, BATCH_SIZES[BATCH_SIZES.len() - 1]),
    );
    println!();

    let inputs = variant_inputs();
    let micro = bench_micro(&config, &inputs);

    println!("## Assembly and encoding (varied input)");
    println!();
    println!("| Workload | Median/op | Throughput |");
    println!("|---|---:|---:|");
    print_row("`Id126::from_parts`", micro.from_parts);
    print_row("`from_parts` (u128 reference)", micro.from_parts_reference);
    print_row("`from_parts` (byte assembly)", micro.from_parts_assembled);
    print_row(
        "`from_parts` + `encode_array` (public)",
        micro.from_parts_encoded,
    );
    print_row(
        "`from_parts` + encode (u128 reference)",
        micro.from_parts_reference_encoded,
    );
    print_row(
        "`from_parts` + encode (byte assembly)",
        micro.from_parts_assembled_encoded,
    );
    print_row("`encode_array().as_bytes()`", micro.encode_bytes);
    print_row("`encode_array().as_str()`", micro.encode_str);
    println!();

    let verified = verify_assembled(&inputs);
    println!("## Equivalence");
    println!();
    println!(
        "- Byte-assembly candidate equals `to_bytes()` for {verified} varied `(days, random)` inputs."
    );
    println!("- `encode_array().as_str()` equals `encode_array().as_bytes()` for the same inputs.");
    println!();
    println!("## Notes");
    println!();
    println!("- Batch rows measure the public `_into` API with a warm buffer; the allocating row includes `Vec` allocation and zero-fill.");
    println!("- OS-only batches below 64K IDs are serial; larger batches use up to one worker per 16K IDs, capped by `available_parallelism`, process affinity, and cgroup quota.");
    println!("- `RAILID_MAX_WORKERS` (read once) can lower the worker cap; unset or invalid values keep the automatic cap.");
    println!("- The byte-assembly and `as_str` rows are comparison candidates; they are not separate public APIs.");
    println!("- The profile is the Cargo `bench` profile: fat LTO, one codegen unit.");
    println!("- Absolute numbers are host-dependent; run on an idle machine and pin the process when comparing.");
}

fn print_environment() {
    let cpus = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1);
    let max_workers = std::env::var("RAILID_MAX_WORKERS").unwrap_or_else(|_| "unset".to_owned());
    println!("## Environment");
    println!();
    println!("| Item | Value |");
    println!("|---|---|");
    println!(
        "| OS | {} {} |",
        std::env::consts::OS,
        std::env::consts::ARCH
    );
    println!("| CPU | {} |", cpu_model());
    println!("| Logical CPUs | {cpus} |");
    println!("| RAILID_MAX_WORKERS | {max_workers} |");
    println!("| railid | {} |", railid::VERSION);
    println!(
        "| Build | {} |",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
}

fn cpu_model() -> String {
    #[cfg(windows)]
    {
        std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "unknown".to_owned())
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|text| {
                text.lines()
                    .find(|line| line.starts_with("model name"))
                    .and_then(|line| line.split_once(':'))
                    .map(|(_, value)| value.trim().to_owned())
            })
            .unwrap_or_else(|| "unknown".to_owned())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        "unknown".to_owned()
    }
}

fn print_row(name: &str, ns_per_op: f64) {
    println!(
        "| {} | {} | {} |",
        name,
        format_ns(ns_per_op),
        format_rate(ns_per_op)
    );
}

fn bench_single(config: &Config) -> f64 {
    for _ in 0..1_000 {
        black_box(Id126::generate_os_only().expect("OS randomness"));
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            black_box(Id126::generate_os_only().expect("OS randomness"));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    median(&mut samples)
}

fn bench_batch_into(config: &Config, count: usize) -> f64 {
    let mut buffer = vec![0u8; count * ENCODED_LEN];

    for _ in 0..config.warmups {
        generate_many_encoded_into(count, Profile::OsOnlyDegraded, &mut buffer).expect("batch");
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        generate_many_encoded_into(count, Profile::OsOnlyDegraded, &mut buffer).expect("batch");
        let elapsed = started.elapsed().as_nanos() as f64 / count as f64;
        black_box(buffer.as_slice());
        samples.push(elapsed);
    }
    median(&mut samples)
}

fn bench_batch_allocate(config: &Config, count: usize) -> f64 {
    for _ in 0..config.warmups {
        black_box(generate_many_encoded(count, Profile::OsOnlyDegraded).expect("batch"));
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        let batch = generate_many_encoded(count, Profile::OsOnlyDegraded).expect("batch");
        let elapsed = started.elapsed().as_nanos() as f64 / count as f64;
        black_box(batch);
        samples.push(elapsed);
    }
    median(&mut samples)
}

struct Micro {
    from_parts: f64,
    from_parts_reference: f64,
    from_parts_assembled: f64,
    from_parts_encoded: f64,
    from_parts_reference_encoded: f64,
    from_parts_assembled_encoded: f64,
    encode_bytes: f64,
    encode_str: f64,
}

/// Deterministic varied inputs: every day value and random byte position is
/// exercised without depending on the OS CSPRNG.
fn variant_inputs() -> Vec<(u32, [u8; RANDOM_BYTES])> {
    (0..VARIANTS)
        .map(|index| {
            let days = (index as u32).wrapping_mul(7919) & TIMESTAMP_MAX;
            let mut random = [0u8; RANDOM_BYTES];
            for (position, byte) in random.iter_mut().enumerate() {
                *byte = (index as u8)
                    .wrapping_mul(37)
                    .wrapping_add((position as u8).wrapping_mul(73))
                    ^ (position as u8);
            }
            (days, random)
        })
        .collect()
}

fn bench_micro(config: &Config, inputs: &[(u32, [u8; RANDOM_BYTES])]) -> Micro {
    let iterations = config.micro_iterations;
    for _ in 0..config.warmups {
        for &(days, random) in inputs {
            black_box(Id126::from_parts(days, random).expect("valid parts"));
            black_box(assemble_reference(days, &random));
            black_box(assemble_bytes(days, &random));
        }
    }

    let from_parts = bench_loop(*config, iterations, |index| {
        let (days, random) = inputs[index & (VARIANTS - 1)];
        let id = Id126::from_parts(days, random).expect("valid parts");
        checksum(&id.to_bytes())
    });
    let from_parts_reference = bench_loop(*config, iterations, |index| {
        let (days, random) = inputs[index & (VARIANTS - 1)];
        checksum(&assemble_reference(days, &random))
    });
    let from_parts_assembled = bench_loop(*config, iterations, |index| {
        let (days, random) = inputs[index & (VARIANTS - 1)];
        checksum(&assemble_bytes(days, &random))
    });
    let from_parts_encoded = bench_loop(*config, iterations, |index| {
        let (days, random) = inputs[index & (VARIANTS - 1)];
        let id = Id126::from_parts(days, random).expect("valid parts");
        checksum(id.encode_array().as_bytes())
    });
    let from_parts_reference_encoded = bench_loop(*config, iterations, |index| {
        let (days, random) = inputs[index & (VARIANTS - 1)];
        checksum(&encode_value(value_from_bytes(&assemble_reference(
            days, &random,
        ))))
    });
    let from_parts_assembled_encoded = bench_loop(*config, iterations, |index| {
        let (days, random) = inputs[index & (VARIANTS - 1)];
        checksum(&encode_value(value_from_bytes(&assemble_bytes(
            days, &random,
        ))))
    });
    let ids: Vec<Id126> = inputs
        .iter()
        .map(|&(days, random)| Id126::from_parts(days, random).expect("valid parts"))
        .collect();
    let encode_bytes = bench_loop(*config, iterations, |index| {
        checksum(ids[index & (VARIANTS - 1)].encode_array().as_bytes())
    });
    let encode_str = bench_loop(*config, iterations, |index| {
        checksum(
            ids[index & (VARIANTS - 1)]
                .encode_array()
                .as_str()
                .as_bytes(),
        )
    });

    Micro {
        from_parts,
        from_parts_reference,
        from_parts_assembled,
        from_parts_encoded,
        from_parts_reference_encoded,
        from_parts_assembled_encoded,
        encode_bytes,
        encode_str,
    }
}

fn bench_loop<F>(config: Config, iterations: usize, mut operation: F) -> f64
where
    F: FnMut(usize) -> u64,
{
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        let mut sink = 0u64;
        for index in 0..iterations {
            sink ^= operation(index);
        }
        black_box(sink);
        samples.push(started.elapsed().as_nanos() as f64 / iterations as f64);
    }
    median(&mut samples)
}

/// The u128 formulation used before the byte-assembly change. Kept in the
/// benchmark as the reference for the equivalence check and the A/B timing.
fn assemble_reference(days: u32, random: &[u8; RANDOM_BYTES]) -> [u8; BINARY_LEN] {
    const MASK: u128 = (1u128 << RANDOM_BITS) - 1;
    let mut padded = [0u8; BINARY_LEN];
    padded[BINARY_LEN - RANDOM_BYTES..].copy_from_slice(random);
    let random = u128::from_be_bytes(padded) & MASK;
    ((u128::from(days) << RANDOM_BITS) | random).to_be_bytes()
}

/// Direct byte assembly into the big-endian 16-byte layout.
///
/// The 126-bit value is right-aligned in 16 bytes, so the 24-bit day field
/// starts at bit 102: its low two bits share byte 3 with the low six bits of
/// `random[0]`. Bytes 4..16 are `random[1..13]` verbatim.
fn assemble_bytes(days: u32, random: &[u8; RANDOM_BYTES]) -> [u8; BINARY_LEN] {
    let mut output = [0u8; BINARY_LEN];
    output[0] = (days >> 18) as u8;
    output[1] = (days >> 10) as u8;
    output[2] = (days >> 2) as u8;
    output[3] = (((days & 0x3) as u8) << 6) | (random[0] & 0x3f);
    output[4..].copy_from_slice(&random[1..]);
    output
}

fn value_from_bytes(bytes: &[u8; BINARY_LEN]) -> u128 {
    u128::from_be_bytes(*bytes) & ((1u128 << 126) - 1)
}

/// Local Base64URL encoder over the 126-bit value, used only to compare the
/// two assembly strategies end to end.
fn encode_value(value: u128) -> [u8; ENCODED_LEN] {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut output = [0u8; ENCODED_LEN];
    for (index, byte) in output.iter_mut().enumerate() {
        let shift = 126 - 6 * (index + 1);
        *byte = ALPHABET[((value >> shift) & 0x3f) as usize];
    }
    output
}

fn verify_assembled(inputs: &[(u32, [u8; RANDOM_BYTES])]) -> usize {
    for &(days, random) in inputs {
        let id = Id126::from_parts(days, random).expect("valid parts");
        assert_eq!(assemble_bytes(days, &random), id.to_bytes(), "days={days}");
        assert_eq!(
            assemble_reference(days, &random),
            assemble_bytes(days, &random),
            "days={days}"
        );
        assert_eq!(
            id.encode_array().as_str().as_bytes(),
            id.encode_array().as_bytes(),
            "days={days}"
        );
    }
    inputs.len()
}

fn checksum(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(0u64, |sum, byte| sum.wrapping_add(u64::from(*byte)))
}

fn median(samples: &mut [f64]) -> f64 {
    samples.sort_by(|left, right| left.partial_cmp(right).expect("no NaN samples"));
    samples[samples.len() / 2]
}

fn format_ns(nanoseconds: f64) -> String {
    if nanoseconds >= 1e6 {
        format!("{:.2} ms", nanoseconds / 1e6)
    } else if nanoseconds >= 1e3 {
        format!("{:.2} us", nanoseconds / 1e3)
    } else {
        format!("{nanoseconds:.2} ns")
    }
}

fn format_rate(nanoseconds: f64) -> String {
    let operations = 1e9 / nanoseconds;
    if operations >= 1e6 {
        format!("{:.2} Mops/s", operations / 1e6)
    } else if operations >= 1e3 {
        format!("{:.2} kops/s", operations / 1e3)
    } else {
        format!("{operations:.2} ops/s")
    }
}

fn format_ids(count: usize) -> String {
    let digits = count.to_string();
    let mut output = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            output.push(',');
        }
        output.push(digit);
    }
    output
}
