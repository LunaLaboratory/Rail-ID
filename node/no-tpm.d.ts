import type { DecodedRailId, RailIdError, RailIdErrorCode } from "./index";

export type { DecodedRailId, RailIdError, RailIdErrorCode };
export type Backend = "os-only";

/** Generate one RailID with the explicitly degraded OS-only profile. */
export declare function generate(): string;

/** Same as `generate()`; kept for symmetry with the default entry point. */
export declare function generateOsOnly(): string;

/** Generate one OS-only RailID as 32 ASCII bytes, without a JS string. */
export declare function generateBuffer(): Buffer;

/** Same as `generateBuffer()`; kept for symmetry. */
export declare function generateOsOnlyBuffer(): Buffer;


/** Generate one timestamp-less 192-bit v5 value (32 characters). */
export declare function generateV5192(): string;
/** Generate one timestamp-less 192-bit v5 value as 32 ASCII bytes. */
export declare function generateV5192Buffer(): Buffer;
/** Generate `count` v5-192 IDs as one contiguous `count * 32` Buffer. */
export declare function generateV5192ManyEncoded(count: number): Buffer;
/** Generate one timestamp-less 126-bit v5 value (21 characters). */
export declare function generateV5126(): string;
/** Generate one timestamp-less 126-bit v5 value as 21 ASCII bytes. */
export declare function generateV5126Buffer(): Buffer;
/** Generate `count` v5-126 IDs as one contiguous `count * 21` Buffer. */
export declare function generateV5126ManyEncoded(count: number): Buffer;
/** Validate a v5-192 string and return its canonical spelling. */
export declare function decodeV5192(input: string): string;
/** Validate a v5-126 string and return its canonical spelling. */
export declare function decodeV5126(input: string): string;

/** Generate one 126-bit v4 RailID as a 21-character string with the OS-only profile. */
export declare function generateV4(): string;

/** Same as `generateV4()`; kept for symmetry. */
export declare function generateV4OsOnly(): string;

/** Generate one 126-bit v4 RailID as 21 ASCII bytes with the OS-only profile. */
export declare function generateV4Buffer(): Buffer;

/** Same as `generateV4Buffer()`; kept for symmetry. */
export declare function generateV4BufferOsOnly(): Buffer;

/**
 * Generate `count` v4 IDs as one contiguous `count * 21` Buffer with the
 * OS-only profile. Capped at 1,000,000 IDs.
 */
export declare function generateV4ManyEncoded(count: number): Buffer;

/** Same as `generateV4ManyEncoded()`; kept for symmetry. */
export declare function generateV4ManyEncodedOsOnly(count: number): Buffer;

/**
 * Generate `count` v4 IDs asynchronously with the OS-only profile. Resolves to
 * a `count * 21` Buffer after running on the libuv thread pool. Capped at
 * 1,000,000 IDs; invalid counts throw `InvalidInput` synchronously.
 */
export declare function generateV4ManyEncodedAsync(count: number): Promise<Buffer>;

/** Same as `generateV4ManyEncodedAsync()`; kept for symmetry. */
export declare function generateV4ManyEncodedOsOnlyAsync(
  count: number,
): Promise<Buffer>;

/**
 * Generate v4 IDs with the OS-only profile into a caller-provided Buffer. The
 * buffer length must be an exact multiple of 21 and determines the count;
 * capped at 1,000,000 IDs. Nothing is returned. Invalid lengths throw
 * `InvalidInput` before any bytes are written. This avoids the `count * 21`
 * external allocation and is the recommended high-throughput path.
 */
export declare function generateV4ManyEncodedInto(buffer: Buffer): void;

/** Same as `generateV4ManyEncodedInto()`; kept for symmetry. */
export declare function generateV4ManyEncodedOsOnlyInto(buffer: Buffer): void;

/** Generate `count` IDs synchronously as strings. */
export declare function generateMany(count: number): string[];

/** Generate `count` IDs synchronously as one contiguous `count * 32` Buffer. */
export declare function generateManyEncoded(count: number): Buffer;

/** Generate `count` IDs asynchronously as strings. */
export declare function generateManyAsync(count: number): Promise<string[]>;

/** Generate `count` IDs asynchronously as one contiguous `count * 32` Buffer. */
export declare function generateManyEncodedAsync(count: number): Promise<Buffer>;

/** Decode and validate a RailID. */
export declare function decode(input: string): DecodedRailId;

/** RailID crate version. */
export declare function version(): string;

/** Always `"os-only"` for this entry point. */
export declare function backend(): Backend;

import type { V2Decoded, V2Format, V2FormatInfo } from "./index";

export type { V2Decoded, V2Format, V2FormatInfo };

/** Generate one OS-only v2 value. */
export declare function generateV2(format: V2Format): string;

/** Generate one OS-only v2 value as 3-171 ASCII bytes. */
export declare function generateV2Buffer(format: V2Format): Buffer;

/** Generate `count` OS-only v2 values as a string array. */
export declare function generateV2Many(format: V2Format, count: number): string[];

/** Generate `count` OS-only v2 values as one contiguous `count * encodedLen` Buffer. */
export declare function generateV2ManyEncoded(format: V2Format, count: number): Buffer;

/**
 * Generate `count` OS-only v2 values asynchronously as a string array. The
 * batch runs on a libuv worker thread and is capped at 1,000,000 IDs. Invalid
 * formats and counts throw `InvalidInput` synchronously.
 */
export declare function generateV2ManyAsync(
  format: V2Format,
  count: number,
): Promise<string[]>;

/**
 * Generate `count` OS-only v2 values asynchronously as one contiguous
 * `count * encodedLen` Buffer. The batch runs on a libuv worker thread and is
 * capped at 1,000,000 IDs. Invalid formats and counts throw `InvalidInput`
 * synchronously.
 */
export declare function generateV2ManyEncodedAsync(
  format: V2Format,
  count: number,
): Promise<Buffer>;

/** Decode a v2 value with the expected format. */
export declare function decodeV2(input: string, format: V2Format): V2Decoded;

/** Normalize and validate a v2 format. */
export declare function formatV2(format: V2Format): V2FormatInfo;
