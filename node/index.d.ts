export type Backend = "tpm" | "os-only";

/**
 * Stable `error.code` values set by the bindings. Native N-API failures are
 * mapped to these codes at the JavaScript boundary; `TpmUnavailable` is the
 * fail-closed signal from the TPM hybrid profile.
 */
export type RailIdErrorCode =
  | "TpmUnavailable"
  | "TpmRandomFailure"
  | "OsRandomFailure"
  | "TimestampOutOfRange"
  | "InvalidInput"
  | "CapacityOverflow"
  | "WorkerFailure";

/**
 * Errors thrown by the bindings carry one of the {@link RailIdErrorCode}
 * values in `code`.
 */
export interface RailIdError extends Error {
  code: RailIdErrorCode;
}

export interface DecodedRailId {
  /** Unix timestamp in milliseconds. */
  timestampMs: number;
  /** 150-bit random field as 38 lowercase hex characters. */
  randomHex: string;
  /** Canonical 32-character Base64URL encoding. */
  encoded: string;
}

/** Generate one RailID with the standard TPM hybrid profile. */
export declare function generate(): string;

/** Generate one RailID with the explicitly degraded OS-only profile. */
export declare function generateOsOnly(): string;

/** Generate one TPM-profile RailID as 32 ASCII bytes, without a JS string. */
export declare function generateBuffer(): Buffer;

/** Generate one OS-only RailID as 32 ASCII bytes, without a JS string. */
export declare function generateOsOnlyBuffer(): Buffer;


/** Generate one timestamp-less 192-bit v5 RailID (32 characters) with TPM hybrid. */
export declare function generateV5192(): string;

/** Generate one timestamp-less 192-bit v5 RailID with the OS-only profile. */
export declare function generateV5192OsOnly(): string;

/** Generate one timestamp-less 126-bit v5 RailID (21 characters) with TPM hybrid. */
export declare function generateV5126(): string;

/** Generate one timestamp-less 126-bit v5 RailID with the OS-only profile. */
export declare function generateV5126OsOnly(): string;

/** Generate one v5-192 value as 32 ASCII bytes with the TPM hybrid profile. */
export declare function generateV5192Buffer(): Buffer;

/** Generate one v5-192 value as 32 ASCII bytes with the OS-only profile. */
export declare function generateV5192BufferOsOnly(): Buffer;

/** Generate one v5-126 value as 21 ASCII bytes with the TPM hybrid profile. */
export declare function generateV5126Buffer(): Buffer;

/** Generate one v5-126 value as 21 ASCII bytes with the OS-only profile. */
export declare function generateV5126BufferOsOnly(): Buffer;

/** Generate `count` v5-192 IDs as one contiguous `count * 32` Buffer. */
export declare function generateV5192ManyEncoded(count: number): Buffer;

/** Generate `count` v5-192 IDs with the OS-only profile. */
export declare function generateV5192ManyEncodedOsOnly(count: number): Buffer;

/** Generate `count` v5-126 IDs as one contiguous `count * 21` Buffer. */
export declare function generateV5126ManyEncoded(count: number): Buffer;

/** Generate `count` v5-126 IDs with the OS-only profile. */
export declare function generateV5126ManyEncodedOsOnly(count: number): Buffer;

/** Validate a v5-192 string and return its canonical spelling. */
export declare function decodeV5192(input: string): string;

/** Validate a v5-126 string and return its canonical spelling. */
export declare function decodeV5126(input: string): string;

/**
 * Generate one 126-bit v4 RailID as a 21-character string with the TPM hybrid
 * profile. Throws `TpmUnavailable` rather than falling back to OS-only.
 */
export declare function generateV4(): string;

/** Generate one 126-bit v4 RailID as a 21-character string with the OS-only profile. */
export declare function generateV4OsOnly(): string;

/** Generate one 126-bit v4 RailID as 21 ASCII bytes with the TPM hybrid profile. */
export declare function generateV4Buffer(): Buffer;

/** Generate one 126-bit v4 RailID as 21 ASCII bytes with the OS-only profile. */
export declare function generateV4BufferOsOnly(): Buffer;

/**
 * Generate `count` v4 IDs as one contiguous `count * 21` Buffer with the TPM
 * hybrid profile. Capped at 1,024 IDs and fails closed without a TPM.
 * Counts are validated before allocation; invalid counts throw `InvalidInput`.
 *
 * The returned Buffer's external allocation is reported to V8 so repeated
 * batches raise GC pressure instead of growing RSS silently. For sustained
 * throughput, prefer `generateV4ManyEncodedInto` to avoid the `count * 21`
 * allocation entirely.
 */
export declare function generateV4ManyEncoded(count: number): Buffer;

/**
 * Generate `count` v4 IDs as one contiguous `count * 21` Buffer with the
 * explicitly degraded OS-only profile. Capped at 1,000,000 IDs. Invalid
 * counts throw `InvalidInput`.
 */
export declare function generateV4ManyEncodedOsOnly(count: number): Buffer;

/**
 * Generate `count` v4 IDs asynchronously with the TPM hybrid profile. The
 * batch runs on a libuv worker thread and resolves to a `count * 21` Buffer.
 * Capped at 1,024 IDs. Fails closed with `TpmUnavailable` when no TPM is
 * usable; invalid counts throw `InvalidInput` synchronously.
 */
export declare function generateV4ManyEncodedAsync(count: number): Promise<Buffer>;

/**
 * Generate `count` v4 IDs asynchronously with the OS-only profile. The batch
 * runs on a libuv worker thread and resolves to a `count * 21` Buffer. Capped
 * at 1,000,000 IDs. Invalid counts throw `InvalidInput` synchronously.
 */
export declare function generateV4ManyEncodedOsOnlyAsync(
  count: number,
): Promise<Buffer>;

/**
 * Generate v4 IDs with the TPM hybrid profile into a caller-provided Buffer.
 * The buffer length must be an exact multiple of 21 and determines the count;
 * it is capped at 1,024 IDs. Nothing is returned. Invalid lengths throw
 * `InvalidInput` before any bytes are written. Fails closed with
 * `TpmUnavailable` without a TPM.
 *
 * This is the recommended high-throughput path: it avoids allocating and
 * handing a `count * 21` external Buffer to V8 on every call.
 */
export declare function generateV4ManyEncodedInto(buffer: Buffer): void;

/**
 * Generate v4 IDs with the OS-only profile into a caller-provided Buffer.
 * The buffer length must be an exact multiple of 21 and determines the count;
 * it is capped at 1,000,000 IDs. Nothing is returned. Invalid lengths throw
 * `InvalidInput` before any bytes are written.
 */
export declare function generateV4ManyEncodedOsOnlyInto(buffer: Buffer): void;

/** Generate `count` IDs synchronously as strings. OS-only strings cap at 100,000. */
export declare function generateMany(count: number, osOnly?: boolean): string[];

/** Generate `count` IDs synchronously as one contiguous `count * 32` Buffer. */
export declare function generateManyEncoded(count: number, osOnly?: boolean): Buffer;

/** Generate `count` IDs asynchronously as strings. */
export declare function generateManyAsync(count: number, osOnly?: boolean): Promise<string[]>;

/** Generate `count` IDs asynchronously as one contiguous `count * 32` Buffer. */
export declare function generateManyEncodedAsync(
  count: number,
  osOnly?: boolean,
): Promise<Buffer>;

/** Decode and validate a RailID. */
export declare function decode(input: string): DecodedRailId;

/** RailID crate version. */
export declare function version(): string;

/** Native backend compiled into the loaded addon. */
export declare function backend(): Backend;

export type V2Tick = "1d" | "1h" | "1s" | "100ms" | "10ms" | "1ms" | "0.1ms";

/** A timestamp tick and field width. */
export interface V2TimeSpec {
  tick: V2Tick;
  bits: number;
}

/** A v2 format description. `time` omitted means the default for `bits`. */
export interface V2Format {
  bits: number;
  time?: V2Tick | V2TimeSpec | null;
  force?: boolean;
}

/** A non-fatal v2 format warning. */
export interface V2Warning {
  code: string;
  reason: string;
}

/** A normalized v2 format. */
export interface V2FormatInfo {
  totalBits: number;
  timestampBits: number;
  randomBits: number;
  tick: V2Tick | null;
  encodedLen: number;
  warnings: V2Warning[];
}

/** Decoded v2 fields. Timestamps are decimal strings for full precision. */
export interface V2Decoded {
  encoded: string;
  bits: number;
  timestampBits: number;
  randomBits: number;
  ticks: string | null;
  timestampMs: string | null;
  timestampUs: string | null;
  randomHex: string;
}

/** Generate one v2 value. */
export declare function generateV2(format: V2Format): string;

/** Generate one v2 value as 3-171 ASCII bytes. */
export declare function generateV2Buffer(format: V2Format): Buffer;

/** Generate `count` v2 values as a string array. Capped at 1,024 (TPM) or 1,000,000 (OS-only). */
export declare function generateV2Many(format: V2Format, count: number): string[];

/** Generate `count` v2 values as one contiguous `count * encodedLen` Buffer. */
export declare function generateV2ManyEncoded(format: V2Format, count: number): Buffer;

/**
 * Generate `count` v2 values asynchronously as a string array with the TPM
 * hybrid profile. The batch runs on a libuv worker thread. Capped at 1,024
 * IDs; fails closed with `TpmUnavailable` when no TPM is usable. Invalid
 * formats and counts throw `InvalidInput` synchronously, before any work is
 * scheduled.
 */
export declare function generateV2ManyAsync(
  format: V2Format,
  count: number,
): Promise<string[]>;

/**
 * Generate `count` v2 values asynchronously as one contiguous
 * `count * encodedLen` Buffer with the TPM hybrid profile. The batch runs on a
 * libuv worker thread. Capped at 1,024 IDs; fails closed with
 * `TpmUnavailable` when no TPM is usable. Invalid formats and counts throw
 * `InvalidInput` synchronously, before any work is scheduled.
 */
export declare function generateV2ManyEncodedAsync(
  format: V2Format,
  count: number,
): Promise<Buffer>;

/** Decode a v2 value with the expected format. */
export declare function decodeV2(input: string, format: V2Format): V2Decoded;

/** Normalize and validate a v2 format. */
export declare function formatV2(format: V2Format): V2FormatInfo;
