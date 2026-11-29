//! Small command-line helper for RailID.

use std::env;
use std::fs::OpenOptions;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use railid::v2::{Format, Tick, TimeSelection, TimeSpec};
use railid::{decode, generate, generate_many_encoded_batch, generate_os_only, Profile, RailId};

const USAGE: &str = "\
railid - RailID generator and decoder

Usage:
  railid generate [options]       Generate an ID
  railid generate-many <count> [--degraded] [--raw] [--output PATH]
                                 Generate a batch (lines by default)
  railid decode <id> [options]    Validate and print a canonical ID
  railid inspect <id>             Show timestamp and random fields (v1)
  railid --version                Show the RailID version
  railid --help                   Show this help

v1 options:
  --degraded, --os-only           OS randomness only (NOT the TPM profile)

generate-many options:
  --raw                           Write 32-byte records without newlines
  --output PATH                   Write to PATH instead of stdout

v2 options (require --bits):
  --bits N                        Total length in bits, 16..1024
  --time PROFILE                  1d, 1h, 1s, 100ms, 10ms, 1ms, 0.1ms
  --time-bits N                   Timestamp width in bits (with --time)
  --no-time                       No timestamp
  --force                         Allow a custom format; warnings go to stderr
";

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let result = run(&args);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(exit) => {
            eprintln!("{exit}");
            ExitCode::from(2)
        }
    }
}

fn write_error(error: std::io::Error) -> String {
    format!("write failed: {error}")
}

/// FIFOs, character/block devices, and sockets must be written directly; an
/// atomic rename would replace them with a regular file.
fn is_special_file(path: &Path) -> bool {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    let file_type = metadata.file_type();
    !file_type.is_file() && !file_type.is_symlink() && !file_type.is_dir()
}

struct TempOutput {
    temp: PathBuf,
    target: PathBuf,
    committed: bool,
}

impl TempOutput {
    fn create(target: &Path) -> Result<(Self, std::fs::File), String> {
        let name = target
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("railid");
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        for attempt in 0..8 {
            let temp = target.with_file_name(format!(
                ".{name}.{}.{nonce}.{attempt}.tmp",
                std::process::id()
            ));
            match OpenOptions::new().write(true).create_new(true).open(&temp) {
                Ok(file) => {
                    if let Ok(metadata) = std::fs::metadata(target) {
                        if metadata.is_file() {
                            let _ = std::fs::set_permissions(&temp, metadata.permissions());
                        }
                    }
                    return Ok((
                        Self {
                            temp,
                            target: target.to_owned(),
                            committed: false,
                        },
                        file,
                    ));
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => {
                    return Err(format!("cannot create {}: {error}", temp.display()));
                }
            }
        }
        Err(format!(
            "cannot create a temporary file for {}",
            target.display()
        ))
    }

    fn commit(mut self) -> Result<(), String> {
        std::fs::rename(&self.temp, &self.target)
            .map_err(|error| format!("cannot replace {}: {error}", self.target.display()))?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for TempOutput {
    fn drop(&mut self) {
        if !self.committed {
            let _ = std::fs::remove_file(&self.temp);
        }
    }
}

struct V2Options {
    bits: u16,
    selection: TimeSelection,
    force: bool,
}

struct GenerateOptions {
    degraded: bool,
    v2: Option<V2Options>,
}

fn run(args: &[String]) -> Result<(), String> {
    match args.first().map(String::as_str) {
        Some("generate" | "gen") => {
            let options = parse_generate(&args[1..])?;
            if let Some(v2) = options.v2 {
                let format = Format::build(v2.bits, v2.selection, v2.force)
                    .map_err(|error| format!("invalid v2 format: {error}"))?;
                print_warnings(&format);
                let profile = if options.degraded {
                    eprintln!("warning: degraded profile: OS CSPRNG only, TPM not used");
                    Profile::OsOnlyDegraded
                } else {
                    Profile::TpmHybrid
                };
                let id = railid::v2::generate_with_profile(&format, profile)
                    .map_err(|error| format!("generation failed: {error}"))?;
                println!("{id}");
                return Ok(());
            }

            let id = if options.degraded {
                eprintln!("warning: degraded profile: OS CSPRNG only, TPM not used");
                generate_os_only()
            } else {
                generate()
            }
            .map_err(|error| format!("generation failed: {error}"))?;

            println!("{id}");
            Ok(())
        }
        Some("generate-many") => {
            let count_text = args.get(1).ok_or(
                "usage: railid generate-many <count> [--degraded] [--raw] [--output PATH]",
            )?;
            let count: usize = count_text
                .parse()
                .map_err(|_| format!("invalid count: {count_text}"))?;
            let mut degraded = false;
            let mut raw = false;
            let mut output = None;
            let mut index = 2;
            while index < args.len() {
                match args[index].as_str() {
                    "--degraded" | "--os-only" => degraded = true,
                    "--raw" => raw = true,
                    "--output" => {
                        index += 1;
                        output = Some(args.get(index).ok_or("--output requires a path")?.as_str());
                    }
                    other => return Err(format!("unknown option: {other}")),
                }
                index += 1;
            }

            if degraded {
                eprintln!("warning: degraded profile: OS CSPRNG only, TPM not used");
            }
            let profile = if degraded {
                Profile::OsOnlyDegraded
            } else {
                Profile::TpmHybrid
            };

            let mut temp_output = None;
            let mut writer: Box<dyn Write> = match output {
                Some(path) => {
                    let target = Path::new(path);
                    if is_special_file(target) {
                        let file =
                            OpenOptions::new()
                                .write(true)
                                .open(target)
                                .map_err(|error| {
                                    format!("cannot open {}: {error}", target.display())
                                })?;
                        Box::new(file)
                    } else {
                        let (temp, file) = TempOutput::create(target)?;
                        temp_output = Some(temp);
                        Box::new(file)
                    }
                }
                None => Box::new(io::stdout()),
            };

            // Bound peak memory for large counts and use the parallel batch
            // path for each chunk.
            const CHUNK_IDS: usize = 1_000_000;
            {
                let mut writer = BufWriter::new(&mut writer);
                let mut remaining = count;
                while remaining > 0 {
                    let chunk = remaining.min(CHUNK_IDS);
                    let batch = generate_many_encoded_batch(chunk, profile)
                        .map_err(|error| format!("generation failed: {error}"))?;
                    if raw {
                        writer.write_all(batch.as_bytes()).map_err(write_error)?;
                    } else {
                        for id in batch.iter() {
                            writer.write_all(id.as_bytes()).map_err(write_error)?;
                            writer.write_all(b"\n").map_err(write_error)?;
                        }
                    }
                    remaining -= chunk;
                }
                writer.flush().map_err(write_error)?;
            }
            drop(writer);
            if let Some(temp) = temp_output {
                temp.commit()?;
            }
            Ok(())
        }
        Some("decode") => {
            let input = args
                .get(1)
                .ok_or("usage: railid decode <id> [--bits N ...]")?;
            if let Some(v2) = parse_v2(&args[2..])? {
                let format = Format::build(v2.bits, v2.selection, v2.force)
                    .map_err(|error| format!("invalid v2 format: {error}"))?;
                print_warnings(&format);
                let id = railid::v2::decode(&format, input)
                    .map_err(|error| format!("decode failed: {error}"))?;
                println!("{id}");
                return Ok(());
            }

            let id = decode(input).map_err(|error| format!("decode failed: {error}"))?;
            println!("{id}");
            Ok(())
        }
        Some("inspect") => {
            let input = args.get(1).ok_or("usage: railid inspect <id>")?;
            let id = RailId::decode(input).map_err(|error| format!("decode failed: {error}"))?;
            print_inspection(&id);
            Ok(())
        }
        Some("--help" | "-h" | "help") | None => {
            print!("{USAGE}");
            Ok(())
        }
        Some("--version" | "-V") => {
            println!("railid {}", railid::VERSION);
            Ok(())
        }
        Some(other) => Err(format!("unknown command: {other}\n\n{USAGE}")),
    }
}

fn parse_generate(arguments: &[String]) -> Result<GenerateOptions, String> {
    let mut degraded = false;
    let mut v2_arguments = Vec::new();
    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--degraded" | "--os-only" => {
                degraded = true;
                index += 1;
            }
            flag if flag.starts_with("--") && is_v2_flag(flag) => {
                v2_arguments.push(arguments[index].clone());
                if flag_takes_value(flag) {
                    let value = arguments
                        .get(index + 1)
                        .ok_or_else(|| format!("{flag} requires a value"))?;
                    v2_arguments.push(value.clone());
                    index += 2;
                } else {
                    index += 1;
                }
            }
            other => return Err(format!("unknown option: {other}")),
        }
    }

    let v2 = parse_v2(&v2_arguments)?;
    Ok(GenerateOptions { degraded, v2 })
}

fn is_v2_flag(flag: &str) -> bool {
    matches!(
        flag,
        "--bits" | "--time" | "--time-bits" | "--no-time" | "--force"
    )
}

fn flag_takes_value(flag: &str) -> bool {
    matches!(flag, "--bits" | "--time" | "--time-bits")
}

fn parse_v2(arguments: &[String]) -> Result<Option<V2Options>, String> {
    let mut bits = None;
    let mut time = None;
    let mut time_bits = None;
    let mut no_time = false;
    let mut force = false;

    let mut index = 0;
    while index < arguments.len() {
        match arguments[index].as_str() {
            "--bits" => {
                let value = arguments.get(index + 1).ok_or("--bits requires a value")?;
                bits = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| format!("invalid --bits value: {value}"))?,
                );
                index += 2;
            }
            "--time" => {
                let value = arguments.get(index + 1).ok_or("--time requires a value")?;
                time = Some(value.clone());
                index += 2;
            }
            "--time-bits" => {
                let value = arguments
                    .get(index + 1)
                    .ok_or("--time-bits requires a value")?;
                time_bits = Some(
                    value
                        .parse::<u8>()
                        .map_err(|_| format!("invalid --time-bits value: {value}"))?,
                );
                index += 2;
            }
            "--no-time" => {
                no_time = true;
                index += 1;
            }
            "--force" => {
                force = true;
                index += 1;
            }
            other => return Err(format!("unknown option: {other}")),
        }
    }

    let bits = match bits {
        Some(value) => value,
        None => {
            if time.is_some() || time_bits.is_some() || no_time || force {
                return Err("--bits is required with v2 options".to_owned());
            }
            return Ok(None);
        }
    };

    if no_time && (time.is_some() || time_bits.is_some()) {
        return Err("--no-time cannot be combined with --time or --time-bits".to_owned());
    }
    if time.is_none() && time_bits.is_some() {
        return Err("--time-bits requires --time".to_owned());
    }

    let selection = if no_time {
        TimeSelection::None
    } else if let Some(name) = time {
        let tick = Tick::from_name(&name).ok_or_else(|| format!("unknown time profile: {name}"))?;
        let width = time_bits.unwrap_or_else(|| tick.conventional_bits());
        TimeSelection::Specified(TimeSpec::new(tick, width))
    } else {
        TimeSelection::Default
    };

    Ok(Some(V2Options {
        bits,
        selection,
        force,
    }))
}

fn print_warnings(format: &Format) {
    for warning in format.warnings() {
        eprintln!("warning: {}: {}", warning.code().as_str(), warning.reason());
    }
}

fn print_inspection(id: &RailId) {
    println!("id:              {id}");
    println!("timestamp_ticks: {}", id.timestamp());
    println!("unix_millis:     {}", id.timestamp_millis());
    println!("random_hex:      {}", hex(&id.random()));
}

fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        use std::fmt::Write;
        let _ = write!(output, "{byte:02x}");
    }
    output
}
