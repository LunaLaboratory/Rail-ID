//! Dependency-free native benchmark for the v1 OS-only path.
//!
//! ```bash
//! cargo bench --bench native
//! cargo bench --bench native -- --quick
//! cargo bench --bench native --features tpm -- --tpm
//! ```
//!
//! The output is Markdown so it can be redirected to a result file. Absolute
//! numbers are host-dependent; compare runs on an otherwise idle machine.

use std::hint::black_box;
use std::sync::Barrier;
use std::time::Instant;

use railid::v2::{Format, Id as V2Id, Tick, TimeSelection, TimeSpec};
use railid::v4::Id126 as V4Id126;
use railid::v5::{Id126 as V5Id126, Id192 as V5Id192};
use railid::{
    generate, generate_many_encoded_batch, generate_many_encoded_into, generate_os_only, Profile,
    RailId, BINARY_LEN, ENCODED_LEN,
};
use railid::{RandomSource, SystemRandomSource};

#[derive(Clone, Copy)]
struct Config {
    single_iterations: usize,
    samples: usize,
    warmups: usize,
    batch_ids: usize,
    batch_samples: usize,
    thread_total: usize,
    thread_samples: usize,
    tpm_iterations: usize,
    include_tpm: bool,
    single_only: bool,
}

impl Config {
    const fn full() -> Self {
        Self {
            single_iterations: 2_000_000,
            samples: 7,
            warmups: 3,
            batch_ids: 1_000_000,
            batch_samples: 5,
            thread_total: 1_000_000,
            thread_samples: 5,
            tpm_iterations: 50,
            include_tpm: false,
            single_only: false,
        }
    }

    const fn quick() -> Self {
        Self {
            single_iterations: 200_000,
            samples: 3,
            warmups: 2,
            batch_ids: 200_000,
            batch_samples: 3,
            thread_total: 200_000,
            thread_samples: 3,
            tpm_iterations: 10,
            include_tpm: false,
            single_only: false,
        }
    }
}

struct Row {
    name: &'static str,
    output: &'static str,
    ns_per_id: f64,
}

struct ThreadRow {
    workers: usize,
    ns_per_id: f64,
}

fn main() {
    let mut quick = false;
    let mut include_tpm = false;
    let mut single_only = false;
    for argument in std::env::args().skip(1) {
        match argument.as_str() {
            "--quick" => quick = true,
            "--tpm" => include_tpm = true,
            "--single" => single_only = true,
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

    let mut config = if quick {
        Config::quick()
    } else {
        Config::full()
    };
    config.include_tpm = include_tpm;
    config.single_only = single_only;

    if cfg!(debug_assertions) {
        eprintln!("warning: this is a debug build; run with `cargo bench --bench native`");
    }

    run(config);
}

fn print_help() {
    println!(
        "native RailID benchmark\n\n\
         Usage: cargo bench --bench native [--features tpm] -- [OPTIONS]\n\n\
         Options:\n  \
         --quick  fewer iterations and samples\n  \
         --single  only the single-thread rows (useful with CPU pinning)\n  \
         --tpm    include the TPM hybrid single-ID row\n  \
         -h, --help  show this help"
    );
}

fn run(config: Config) {
    println!("# RailID native benchmark");
    println!();
    print_environment();
    println!();

    let fill19 = bench_fill_os(config, 19);
    let fill24 = bench_fill_os(config, 24);
    let single = bench_single(config);
    let encoded = bench_encoded(config);
    let encode_only = bench_encode(config);
    let v5_192_generate = bench_v5_generate_192(config);
    let v5_126_generate = bench_v5_generate_126(config);
    let v5_192_generate_encoded = bench_v5_generate_encoded_192(config);
    let v5_126_generate_encoded = bench_v5_generate_encoded_126(config);
    let v5_192_encode = bench_v5_encode_192(config);
    let v5_126_encode = bench_v5_encode_126(config);
    let v5_192_decode = bench_v5_decode_192(config);
    let v5_126_decode = bench_v5_decode_126(config);
    let v1_decode = bench_v1_decode(config);
    let v4_encoded = bench_v4_generate_encoded(config);
    let v4_encode = bench_v4_encode(config);
    let v4_decode = bench_v4_decode(config);
    let v2_encoded = bench_v2_generate_encoded(config);
    let v2_encode = bench_v2_encode(config);
    let v2_decode = bench_v2_decode(config);
    let v2_random_bytes = bench_v2_random_bytes(config);
    let v2_192_encoded = bench_v2_192_generate_encoded(config);
    let v2_192_encode = bench_v2_192_encode(config);
    let v2_192_decode = bench_v2_192_decode(config);
    let v2_force = bench_v2_force(config);
    let v2_force_quiet = bench_v2_force_quiet(config);
    let v2_force_warnings = bench_v2_force_warnings(config);

    println!("## Single-thread");
    println!();
    println!("| Workload | Output | Median/ID | Throughput |");
    println!("|---|---:|---:|---:|");
    print_row(&fill19);
    print_row(&fill24);
    print_row(&single);
    print_row(&encoded);
    print_row(&encode_only);
    print_row(&v5_192_generate);
    print_row(&v5_126_generate);
    print_row(&v5_192_generate_encoded);
    print_row(&v5_126_generate_encoded);
    print_row(&v5_192_encode);
    print_row(&v5_126_encode);
    print_row(&v5_192_decode);
    print_row(&v5_126_decode);
    println!();
    println!("### Other formats (same harness)\n");
    println!("| Workload | Output | Median/ID | Throughput |");
    println!("|---|---:|---:|---:|");
    print_row(&v1_decode);
    print_row(&v4_encoded);
    print_row(&v4_encode);
    print_row(&v4_decode);
    print_row(&v2_encoded);
    print_row(&v2_encode);
    print_row(&v2_decode);
    print_row(&v2_random_bytes);
    print_row(&v2_192_encoded);
    print_row(&v2_192_encode);
    print_row(&v2_192_decode);
    print_row(&v2_force);
    print_row(&v2_force_quiet);
    print_row(&v2_force_warnings);
    println!();

    if config.single_only {
        print_notes();
        return;
    }

    let (allocate, reuse) = bench_batch(config);
    let v5_192_batch = bench_v5_batch_192(config);
    let v5_126_batch = bench_v5_batch_126(config);
    println!("## Batch ({} IDs)", format_count(config.batch_ids));
    println!();
    println!("| Workload | Output | Median/ID | Throughput |");
    println!("|---|---:|---:|---:|");
    print_row(&allocate);
    print_row(&reuse);
    print_row(&v5_192_batch);
    print_row(&v5_126_batch);
    println!();

    let threads = bench_threads(config);
    println!("## Thread scaling (single-ID API, encoded)");
    println!();
    println!("| Workers | Median/ID | Throughput | Scaling |");
    println!("|---:|---:|---:|---:|");
    let base = threads
        .iter()
        .find(|row| row.workers == 1)
        .map_or(threads[0].ns_per_id, |row| row.ns_per_id);
    for row in &threads {
        println!(
            "| {} | {} | {} | {:.2}x |",
            row.workers,
            format_ns(row.ns_per_id),
            format_rate(row.ns_per_id),
            base / row.ns_per_id
        );
    }
    println!();

    if config.include_tpm {
        println!("## TPM hybrid single-thread");
        println!();
        match bench_tpm(config) {
            Some(row) => {
                println!("| Workload | Output | Median/ID | Throughput |");
                println!("|---|---:|---:|---:|");
                print_row(&row);
                println!();
            }
            None => {
                println!("TPM unavailable; skipped.");
                println!();
            }
        }
    }

    print_notes();
}

fn print_notes() {
    println!("## Notes");
    println!();
    println!("- Single-ID rows call the Rust API directly; they do not include N-API, a JavaScript string allocation, or the Node benchmark's ASCII copy.");
    println!("- Encoded rows consume every output byte into a checksum so the encoder's stores cannot be eliminated.");
    println!("- The encode-only row includes a 24-byte `from_bytes` copy and the output checksum.");
    println!("- The bench profile uses fat LTO and one codegen unit, matching the Node addon.");
    println!("- `generate_many_encoded_batch` includes the output allocation; `generate_many_encoded_into` writes into a caller-owned buffer.");
    println!(
        "- Thread scaling uses the single-ID API, with one thread-local 8 KiB OS pool per worker."
    );
    println!("- Absolute values are host-dependent. Run on an idle machine and pin the process when comparing.");
}

fn print_environment() {
    let cpus = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1);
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
                let field = |prefix: &str| {
                    text.lines()
                        .find(|line| line.starts_with(prefix))
                        .and_then(|line| line.split_once(':'))
                        .map(|(_, value)| value.trim().to_owned())
                };
                field("model name")
                    .or_else(|| field("Model"))
                    .or_else(|| field("Hardware"))
            })
            .unwrap_or_else(|| "unknown".to_owned())
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        "unknown".to_owned()
    }
}

fn bench_fill_os(config: Config, bytes: usize) -> Row {
    let mut source = SystemRandomSource;
    let mut buffer = vec![0u8; bytes];
    for _ in 0..config.warmups {
        source.fill_os(&mut buffer).expect("OS randomness");
        black_box(&buffer);
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            source.fill_os(&mut buffer).expect("OS randomness");
            black_box(&buffer);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    Row {
        name: match bytes {
            19 => "`fill_os` 19 bytes",
            24 => "`fill_os` 24 bytes",
            _ => "`fill_os`",
        },
        output: "OS bytes",
        ns_per_id: median(&mut samples),
    }
}

fn bench_single(config: Config) -> Row {
    for _ in 0..config.warmups {
        black_box(generate_os_only().expect("OS randomness"));
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            black_box(generate_os_only().expect("OS randomness"));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }

    Row {
        name: "`generate_os_only`",
        output: "24-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn bench_encoded(config: Config) -> Row {
    let mut output = [0u8; ENCODED_LEN];
    for _ in 0..config.warmups {
        let id = generate_os_only().expect("OS randomness");
        id.encode_into(&mut output);
        black_box(consume_encoded(&output));
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            let id = generate_os_only().expect("OS randomness");
            id.encode_into(&mut output);
            black_box(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }

    Row {
        name: "`generate_os_only` + `encode_into`",
        output: "32-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_encode(config: Config) -> Row {
    // Runtime data prevents the compiler from folding the encoder; the
    // checksum reads every output byte so the stores are live.
    let inputs: Vec<[u8; BINARY_LEN]> = (0..1024u32)
        .map(|index| {
            let mut bytes = [0x5a; BINARY_LEN];
            bytes[0] = index as u8;
            bytes
        })
        .collect();
    let mut output = [0u8; ENCODED_LEN];
    let mut sink = 0u8;

    for _ in 0..config.warmups {
        for input in &inputs {
            let id = RailId::from_bytes(*input);
            id.encode_into(&mut output);
            sink = sink.wrapping_add(consume_encoded(&output));
        }
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = RailId::from_bytes(inputs[index & 1023]);
            id.encode_into(&mut output);
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);

    Row {
        name: "`encode_into` (varied input)",
        output: "32-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_generate_192(config: Config) -> Row {
    for _ in 0..config.warmups {
        black_box(V5Id192::generate_os_only().expect("v5-192 generation"));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            black_box(V5Id192::generate_os_only().expect("v5-192 generation"));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    Row {
        name: "`v5-192 generate_os_only`",
        output: "24-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_generate_126(config: Config) -> Row {
    for _ in 0..config.warmups {
        black_box(V5Id126::generate_os_only().expect("v5-126 generation"));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            black_box(V5Id126::generate_os_only().expect("v5-126 generation"));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    Row {
        name: "`v5-126 generate_os_only`",
        output: "16-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_generate_encoded_192(config: Config) -> Row {
    let mut output = [0u8; 32];
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        let id = V5Id192::generate_os_only().expect("v5-192 generation");
        output.copy_from_slice(id.encode_array().as_bytes());
        sink = sink.wrapping_add(consume_encoded(&output));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            let id = V5Id192::generate_os_only().expect("v5-192 generation");
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v5-192 generate_os_only` + encode",
        output: "32-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_generate_encoded_126(config: Config) -> Row {
    let mut output = [0u8; 21];
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        let id = V5Id126::generate_os_only().expect("v5-126 generation");
        output.copy_from_slice(id.encode_array().as_bytes());
        sink = sink.wrapping_add(consume_encoded(&output));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            let id = V5Id126::generate_os_only().expect("v5-126 generation");
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v5-126 generate_os_only` + encode",
        output: "21-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_encode_192(config: Config) -> Row {
    let inputs: Vec<[u8; 24]> = (0..1024u32)
        .map(|index| {
            let mut bytes = [0x5a; 24];
            bytes[0] = index as u8;
            bytes
        })
        .collect();
    let mut output = [0u8; 32];
    let mut sink = 0u8;

    for _ in 0..config.warmups {
        for input in &inputs {
            V5Id192::from_parts(*input).encode_into(&mut output);
            sink = sink.wrapping_add(consume_encoded(&output));
        }
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            V5Id192::from_parts(inputs[index & 1023]).encode_into(&mut output);
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);

    Row {
        name: "`v5-192 encode_into`",
        output: "32-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_encode_126(config: Config) -> Row {
    let inputs: Vec<[u8; 16]> = (0..1024u32)
        .map(|index| {
            let mut bytes = [0x5a; 16];
            bytes[0] = index as u8;
            bytes[15] &= 0xfc;
            bytes
        })
        .collect();
    let mut output = [0u8; 21];
    let mut sink = 0u8;

    for _ in 0..config.warmups {
        for input in &inputs {
            V5Id126::from_parts(*input).encode_into(&mut output);
            sink = sink.wrapping_add(consume_encoded(&output));
        }
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            V5Id126::from_parts(inputs[index & 1023]).encode_into(&mut output);
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);

    Row {
        name: "`v5-126 encode_into`",
        output: "21-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_decode_192(config: Config) -> Row {
    let inputs: Vec<String> = (0..1024u32)
        .map(|index| {
            let mut bytes = [0x5a; 24];
            bytes[0] = index as u8;
            V5Id192::from_parts(bytes).encode()
        })
        .collect();
    let mut sink = 0u8;

    for _ in 0..config.warmups {
        for input in &inputs {
            sink = sink.wrapping_add(V5Id192::decode(input).expect("decode").random()[0]);
        }
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = V5Id192::decode(&inputs[index & 1023]).expect("decode");
            sink = sink.wrapping_add(id.random()[0]);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);

    Row {
        name: "`v5-192 decode`",
        output: "24-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_decode_126(config: Config) -> Row {
    let inputs: Vec<String> = (0..1024u32)
        .map(|index| {
            let mut bytes = [0x5a; 16];
            bytes[0] = index as u8;
            bytes[15] &= 0xfc;
            V5Id126::from_parts(bytes).encode()
        })
        .collect();
    let mut sink = 0u8;

    for _ in 0..config.warmups {
        for input in &inputs {
            sink = sink.wrapping_add(V5Id126::decode(input).expect("decode").random()[0]);
        }
    }

    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = V5Id126::decode(&inputs[index & 1023]).expect("decode");
            sink = sink.wrapping_add(id.random()[0]);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);

    Row {
        name: "`v5-126 decode`",
        output: "16-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn random_inputs_24() -> Vec<[u8; 24]> {
    (0..1024u32)
        .map(|index| {
            let mut bytes = [0x5a; 24];
            bytes[0] = index as u8;
            bytes
        })
        .collect()
}

fn bench_v1_decode(config: Config) -> Row {
    let inputs: Vec<String> = random_inputs_24()
        .into_iter()
        .map(|bytes| RailId::from_bytes(bytes).encode())
        .collect();
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        for input in &inputs {
            sink = sink.wrapping_add(RailId::decode(input).expect("decode").random()[0]);
        }
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = RailId::decode(&inputs[index & 1023]).expect("decode");
            sink = sink.wrapping_add(id.random()[0]);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`decode` (v1)",
        output: "24-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v4_generate_encoded(config: Config) -> Row {
    let mut output = [0u8; 21];
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        let id = V4Id126::generate_os_only().expect("v4 generation");
        output.copy_from_slice(id.encode_array().as_bytes());
        sink = sink.wrapping_add(consume_encoded(&output));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            let id = V4Id126::generate_os_only().expect("v4 generation");
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v4 generate_os_only` + encode",
        output: "21-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v4_encode(config: Config) -> Row {
    let inputs: Vec<[u8; 13]> = (0..1024u32)
        .map(|index| {
            let mut bytes = [0x5a; 13];
            bytes[0] = index as u8;
            bytes
        })
        .collect();
    let mut output = [0u8; 21];
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        for input in &inputs {
            let id = V4Id126::from_parts(0, *input).expect("v4 parts");
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = V4Id126::from_parts(0, inputs[index & 1023]).expect("v4 parts");
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v4 encode_into` (varied input)",
        output: "21-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v4_decode(config: Config) -> Row {
    let inputs: Vec<String> = (0..1024u32)
        .map(|index| {
            V4Id126::from_parts(0, [index as u8; 13])
                .expect("v4 parts")
                .encode()
        })
        .collect();
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        for input in &inputs {
            sink = sink.wrapping_add(V4Id126::decode(input).expect("decode").random()[0]);
        }
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = V4Id126::decode(&inputs[index & 1023]).expect("decode");
            sink = sink.wrapping_add(id.random()[0]);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v4 decode`",
        output: "16-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn b126_format() -> Format {
    Format::build(126, TimeSelection::None, false).expect("B126 preset")
}

fn bench_v2_generate_encoded(config: Config) -> Row {
    let format = b126_format();
    let mut output = [0u8; 21];
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        let id = railid::v2::generate_with_profile(&format, Profile::OsOnlyDegraded)
            .expect("v2 generation");
        output.copy_from_slice(id.encode_array().as_bytes());
        sink = sink.wrapping_add(consume_encoded(&output));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            let id = railid::v2::generate_with_profile(&format, Profile::OsOnlyDegraded)
                .expect("v2 generation");
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v2 B126 generate` + encode",
        output: "21-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v2_encode(config: Config) -> Row {
    let format = b126_format();
    let inputs: Vec<V2Id> = (0..1024u32)
        .map(|index| V2Id::from_parts(&format, None, &[index as u8; 16]).expect("v2 parts"))
        .collect();
    let mut output = [0u8; 21];
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        for id in &inputs {
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = &inputs[index & 1023];
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v2 B126 encode` (varied input)",
        output: "21-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v2_random_bytes(config: Config) -> Row {
    let format = b126_format();
    let inputs: Vec<V2Id> = (0..1024u32)
        .map(|index| V2Id::from_parts(&format, None, &[index as u8; 16]).expect("v2 parts"))
        .collect();
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        for id in &inputs {
            sink = sink.wrapping_add(id.random_bytes()[0]);
        }
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            sink = sink.wrapping_add(inputs[index & 1023].random_bytes()[0]);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v2 B126 random_bytes`",
        output: "16-byte field",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v2_decode(config: Config) -> Row {
    let format = b126_format();
    let inputs: Vec<String> = (0..1024u32)
        .map(|index| {
            V2Id::from_parts(&format, None, &[index as u8; 16])
                .expect("v2 parts")
                .encode()
        })
        .collect();
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        for input in &inputs {
            let id = railid::v2::decode(&format, input).expect("decode");
            sink = sink.wrapping_add(id.as_bytes()[0]);
        }
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = railid::v2::decode(&format, &inputs[index & 1023]).expect("decode");
            sink = sink.wrapping_add(id.as_bytes()[0]);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v2 B126 decode`",
        output: "16-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn v2_192_format() -> Format {
    Format::force(192, TimeSelection::None).expect("v2 custom 192")
}

fn bench_v2_192_generate_encoded(config: Config) -> Row {
    let format = v2_192_format();
    let mut output = [0u8; 32];
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        let id = railid::v2::generate_with_profile(&format, Profile::OsOnlyDegraded)
            .expect("v2 generation");
        output.copy_from_slice(id.encode_array().as_bytes());
        sink = sink.wrapping_add(consume_encoded(&output));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            let id = railid::v2::generate_with_profile(&format, Profile::OsOnlyDegraded)
                .expect("v2 generation");
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v2 192 generate` + encode",
        output: "32-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v2_192_encode(config: Config) -> Row {
    let format = v2_192_format();
    let inputs: Vec<V2Id> = (0..1024u32)
        .map(|index| V2Id::from_parts(&format, None, &[index as u8; 24]).expect("v2 parts"))
        .collect();
    let mut output = [0u8; 32];
    let mut sink = 0u8;
    for _ in 0..config.warmups {
        for id in &inputs {
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = &inputs[index & 1023];
            output.copy_from_slice(id.encode_array().as_bytes());
            sink = sink.wrapping_add(consume_encoded(&output));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v2 192 encode` (varied input)",
        output: "32-byte string",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v2_192_decode(config: Config) -> Row {
    let format = v2_192_format();
    let inputs: Vec<String> = (0..1024u32)
        .map(|index| {
            V2Id::from_parts(&format, None, &[index as u8; 24])
                .expect("v2 parts")
                .encode()
        })
        .collect();
    let mut sink = 0u8;
    for input in &inputs {
        let id = railid::v2::decode(&format, input).expect("decode");
        sink = sink.wrapping_add(id.as_bytes()[0]);
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for index in 0..config.single_iterations {
            let id = railid::v2::decode(&format, &inputs[index & 1023]).expect("decode");
            sink = sink.wrapping_add(id.as_bytes()[0]);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    black_box(sink);
    Row {
        name: "`v2 192 decode`",
        output: "24-byte ID",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v2_force(config: Config) -> Row {
    for _ in 0..config.warmups {
        black_box(Format::force(192, TimeSelection::Default).expect("v2 force"));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            black_box(Format::force(192, TimeSelection::Default).expect("v2 force"));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    Row {
        name: "`v2 force` (192-bit default)",
        output: "Format",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v2_force_quiet(config: Config) -> Row {
    for _ in 0..config.warmups {
        black_box(Format::force_quiet(200, TimeSelection::Default).expect("v2 force_quiet"));
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            black_box(Format::force_quiet(200, TimeSelection::Default).expect("v2 force_quiet"));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    Row {
        name: "`v2 force_quiet` (200-bit default)",
        output: "Format",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v2_force_warnings(config: Config) -> Row {
    let selection = TimeSelection::Specified(TimeSpec::new(Tick::Second, 12));
    for _ in 0..config.warmups {
        let format = Format::force(16, selection).expect("v2 force");
        black_box(format.warnings().len());
    }
    let mut samples = Vec::with_capacity(config.samples);
    for _ in 0..config.samples {
        let started = Instant::now();
        for _ in 0..config.single_iterations {
            let format = Format::force(16, selection).expect("v2 force");
            black_box(format.warnings().len());
            black_box(&format);
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.single_iterations as f64);
    }
    Row {
        name: "`v2 force` + first `warnings()` (16-bit)",
        output: "Format + 5 warnings",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_batch_192(config: Config) -> Row {
    let mut buffer = vec![0u8; config.batch_ids * 32];
    let mut samples = Vec::with_capacity(config.batch_samples);
    for _ in 0..config.batch_samples {
        let started = Instant::now();
        railid::v5::generate_many_192_encoded_into(
            config.batch_ids,
            Profile::OsOnlyDegraded,
            &mut buffer,
        )
        .expect("v5-192 batch");
        samples.push(started.elapsed().as_nanos() as f64 / config.batch_ids as f64);
        black_box(&buffer[..32]);
    }
    Row {
        name: "`v5-192 generate_many_encoded_into`",
        output: "32-byte slice",
        ns_per_id: median(&mut samples),
    }
}

fn bench_v5_batch_126(config: Config) -> Row {
    let mut buffer = vec![0u8; config.batch_ids * 21];
    let mut samples = Vec::with_capacity(config.batch_samples);
    for _ in 0..config.batch_samples {
        let started = Instant::now();
        railid::v5::generate_many_126_encoded_into(
            config.batch_ids,
            Profile::OsOnlyDegraded,
            &mut buffer,
        )
        .expect("v5-126 batch");
        samples.push(started.elapsed().as_nanos() as f64 / config.batch_ids as f64);
        black_box(&buffer[..21]);
    }
    Row {
        name: "`v5-126 generate_many_encoded_into`",
        output: "21-byte slice",
        ns_per_id: median(&mut samples),
    }
}

fn bench_batch(config: Config) -> (Row, Row) {
    let mut allocate = Vec::with_capacity(config.batch_samples);
    let mut reuse = Vec::with_capacity(config.batch_samples);
    let mut buffer = vec![0u8; config.batch_ids * ENCODED_LEN];

    for _ in 0..config.batch_samples {
        let started = Instant::now();
        let batch =
            generate_many_encoded_batch(config.batch_ids, Profile::OsOnlyDegraded).expect("batch");
        let elapsed = started.elapsed().as_nanos() as f64 / config.batch_ids as f64;
        black_box(batch.as_bytes());
        allocate.push(elapsed);

        let started = Instant::now();
        generate_many_encoded_into(config.batch_ids, Profile::OsOnlyDegraded, &mut buffer)
            .expect("batch into");
        let elapsed = started.elapsed().as_nanos() as f64 / config.batch_ids as f64;
        black_box(buffer.as_slice());
        reuse.push(elapsed);
    }

    (
        Row {
            name: "`generate_many_encoded_batch`",
            output: "32-byte slice",
            ns_per_id: median(&mut allocate),
        },
        Row {
            name: "`generate_many_encoded_into`",
            output: "32-byte slice",
            ns_per_id: median(&mut reuse),
        },
    )
}

fn bench_threads(config: Config) -> Vec<ThreadRow> {
    let cpus = std::thread::available_parallelism()
        .map(|value| value.get())
        .unwrap_or(1);
    let mut counts = vec![1usize, 2, 4, 8, cpus];
    counts.retain(|workers| *workers <= cpus);
    counts.sort_unstable();
    counts.dedup();

    counts
        .into_iter()
        .map(|workers| {
            let per_worker = (config.thread_total / workers).max(1);
            let mut samples = Vec::with_capacity(config.thread_samples);
            for _ in 0..config.thread_samples {
                samples.push(bench_thread_sample(workers, per_worker));
            }
            ThreadRow {
                workers,
                ns_per_id: median(&mut samples),
            }
        })
        .collect()
}

fn bench_thread_sample(workers: usize, per_worker: usize) -> f64 {
    let start = Barrier::new(workers + 1);
    let go = Barrier::new(workers + 1);

    let elapsed = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let start = &start;
            let go = &go;
            handles.push(scope.spawn(move || {
                // Initialize this thread's clock and OS byte pool outside the
                // measured window.
                for _ in 0..1024 {
                    black_box(generate_os_only().expect("OS randomness"));
                }

                start.wait();
                go.wait();

                let mut sink = 0u8;
                let mut output = [0u8; ENCODED_LEN];
                for _ in 0..per_worker {
                    let id = generate_os_only().expect("OS randomness");
                    id.encode_into(&mut output);
                    sink ^= consume_encoded(&output);
                }
                sink
            }));
        }

        start.wait();
        let started = Instant::now();
        go.wait();
        for handle in handles {
            black_box(handle.join().expect("worker"));
        }
        started.elapsed()
    });

    elapsed.as_nanos() as f64 / (workers * per_worker) as f64
}

fn bench_tpm(config: Config) -> Option<Row> {
    match generate() {
        Ok(id) => {
            black_box(id);
        }
        Err(error) => {
            println!("TPM error: {error}");
            return None;
        }
    }

    let mut samples = Vec::with_capacity(config.samples.min(3));
    for _ in 0..config.samples.min(3) {
        let started = Instant::now();
        for _ in 0..config.tpm_iterations {
            black_box(generate().expect("TPM randomness"));
        }
        samples.push(started.elapsed().as_nanos() as f64 / config.tpm_iterations as f64);
    }

    Some(Row {
        name: "`generate` (TPM hybrid)",
        output: "24-byte ID",
        ns_per_id: median(&mut samples),
    })
}

fn median(samples: &mut [f64]) -> f64 {
    samples.sort_by(|left, right| left.partial_cmp(right).expect("no NaN samples"));
    samples[samples.len() / 2]
}

/// Consume every encoded byte so the encoder's stores cannot be eliminated.
#[inline(always)]
fn consume_encoded(output: &[u8]) -> u8 {
    output.iter().fold(0u8, |checksum, byte| checksum ^ byte)
}

fn print_row(row: &Row) {
    println!(
        "| {} | {} | {} | {} |",
        row.name,
        row.output,
        format_ns(row.ns_per_id),
        format_rate(row.ns_per_id)
    );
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

fn format_count(count: usize) -> String {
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
