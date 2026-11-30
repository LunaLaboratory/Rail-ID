'use strict';

const path = require('node:path');

function linuxLibc() {
  if (process.platform !== 'linux') {
    return '';
  }
  try {
    const report = process.report && process.report.getReport();
    const version = report && report.header && report.header.glibcVersionRuntime;
    return version ? 'gnu' : 'musl';
  } catch {
    return 'gnu';
  }
}

function suffix() {
  const platform = process.platform;
  const arch = process.arch;
  if (platform === 'win32') {
    return `win32-${arch}-msvc`;
  }
  if (platform === 'linux') {
    return `linux-${arch}-${linuxLibc()}`;
  }
  if (platform === 'darwin') {
    return `darwin-${arch}`;
  }
  return `${platform}-${arch}`;
}

function candidates() {
  const tag = suffix();
  if (process.platform === 'win32') {
    return [`railid.${tag}.node`];
  }
  if (process.platform === 'linux') {
    return [`railid-tpm.${tag}.node`, `railid.${tag}.node`];
  }
  return [`railid.${tag}.node`];
}

let binding = null;
let backend = null;
const loadErrors = [];

for (const file of candidates()) {
  try {
    binding = require(path.join(__dirname, file));
    backend = typeof binding.backend === 'function' ? binding.backend() : 'unknown';
    break;
  } catch (error) {
    loadErrors.push(`${file}: ${error.message}`);
  }
}

if (!binding) {
  const error = new Error(
    `No usable RailID native addon for ${process.platform}/${process.arch}. ` +
      `Tried: ${candidates().join(', ')}. ` +
      'Install a prebuilt package or run `npm run build` with Rust and the platform TPM libraries.'
  );
  error.cause = loadErrors.join('\n');
  throw error;
}

const {
  checkCount,
  batchLimit,
  stringBatchLimit,
  wrap,
} = require('./errors.js');

const v2 = require('./v2.js')(binding);
const publicBinding = { ...binding };

// The OS-only preset entry points are selected by the v2 wrapper, and the
// packed preset helpers are binding implementation details. Neither is part of
// the public surface.
for (const key of Object.keys(publicBinding)) {
  if (
    key.startsWith('v2InternalPreset') ||
    key === 'v2GeneratePreset' ||
    key === 'v2GeneratePresetBuffer' ||
    key === 'v2GeneratePacked' ||
    key === 'v2GenerateBufferPacked' ||
    key === 'v2GenerateMany' ||
    key === 'v2GenerateManyEncoded' ||
    key === 'v2GenerateManyEncodedInto' ||
    key === 'generateManyEncodedInto'
  ) {
    delete publicBinding[key];
  }
}

const V1_ENCODED_LEN = 32;

function generateMany(count, osOnly) {
  const degraded = Boolean(osOnly);
  checkCount(count, stringBatchLimit(degraded));
  return binding.generateMany(count, degraded);
}

function generateManyAsync(count, osOnly) {
  const degraded = Boolean(osOnly);
  checkCount(count, stringBatchLimit(degraded));
  return binding.generateManyAsync(count, degraded);
}

function generateManyEncoded(count, osOnly) {
  const degraded = Boolean(osOnly);
  checkCount(count, batchLimit(degraded));
  const buffer = Buffer.allocUnsafe(count * V1_ENCODED_LEN);
  binding.generateManyEncodedInto(buffer, degraded);
  return buffer;
}

function generateManyEncodedAsync(count, osOnly) {
  const degraded = Boolean(osOnly);
  checkCount(count, batchLimit(degraded));
  return binding.generateManyEncodedAsync(count, degraded);
}

function generateV4ManyEncoded(count) {
  checkCount(count, batchLimit(false));
  return binding.generateV4ManyEncoded(count);
}

function generateV4ManyEncodedOsOnly(count) {
  checkCount(count, batchLimit(true));
  return binding.generateV4ManyEncodedOsOnly(count);
}

const api = {
  ...publicBinding,
  generateMany,
  generateManyAsync,
  generateManyEncoded,
  generateManyEncodedAsync,
  generateV4ManyEncoded,
  generateV4ManyEncodedOsOnly,
  // `backend` is the backend compiled into the loaded binary. A TPM build can
  // still return TpmUnavailable at runtime when no TPM device is present.
  backend: () => backend,
  ...v2,
};

// Map native errors to stable `code` values once, at the public boundary.
for (const [key, value] of Object.entries(api)) {
  if (typeof value === 'function') {
    api[key] = wrap(value);
  }
}

module.exports = api;
