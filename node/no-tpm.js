'use strict';

// TPM-less entry point.
//
// The default entry point keeps the fail-closed TPM hybrid profile: `generate()`
// throws when no TPM is available. This module is the explicit opt-in for hosts
// that never have a TPM. Every generator here uses the degraded OS-only
// profile, and the choice is visible at the import site.
const core = require('./index.js');

module.exports = {
  ...core,
  generate: core.generateOsOnly,
  generateBuffer: core.generateOsOnlyBuffer,
  // The v4 default profile is fail-closed too; this entry point is the
  // explicit OS-only opt-in.
  generateV4: core.generateV4OsOnly,
  generateV4Buffer: core.generateV4BufferOsOnly,
  generateV4ManyEncoded: (count) => core.generateV4ManyEncodedOsOnly(count),
  generateV4ManyEncodedAsync: (count) => core.generateV4ManyEncodedOsOnlyAsync(count),
  generateV4ManyEncodedInto: (buffer) => core.generateV4ManyEncodedOsOnlyInto(buffer),
  // v5 is timestamp-less; these entry points never touch the TPM.
  generateV5192: () => core.generateV5192OsOnly(),
  generateV5192Buffer: () => core.generateV5192BufferOsOnly(),
  generateV5192ManyEncoded: (count) => core.generateV5192ManyEncodedOsOnly(count),
  generateV5126: () => core.generateV5126OsOnly(),
  generateV5126Buffer: () => core.generateV5126BufferOsOnly(),
  generateV5126ManyEncoded: (count) => core.generateV5126ManyEncodedOsOnly(count),
  // The `osOnly` argument is accepted for signature compatibility and always
  // resolves to the OS-only profile.
  generateMany: (count) => core.generateMany(count, true),
  generateManyEncoded: (count) => core.generateManyEncoded(count, true),
  generateManyAsync: (count) => core.generateManyAsync(count, true),
  generateManyEncodedAsync: (count) => core.generateManyEncodedAsync(count, true),
  // v2 generation uses the OS-only profile; decoding is profile-independent.
  generateV2: (format) => core.generateV2(format, 'os-only'),
  generateV2Buffer: (format) => core.generateV2Buffer(format, 'os-only'),
  generateV2Many: (format, count) => core.generateV2Many(format, count, 'os-only'),
  generateV2ManyEncoded: (format, count) =>
    core.generateV2ManyEncoded(format, count, 'os-only'),
  generateV2ManyAsync: (format, count) =>
    core.generateV2ManyAsync(format, count, 'os-only'),
  generateV2ManyEncodedAsync: (format, count) =>
    core.generateV2ManyEncodedAsync(format, count, 'os-only'),
  // The loaded binary may still contain the TPM backend, but this module never
  // calls it.
  backend: () => 'os-only',
};
