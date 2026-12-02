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
let nativePackage = null;
const loadErrors = [];

// A local build wins so development and the CI test flows keep working without
// installing anything. Published installs resolve the addon through the
// per-platform package instead (ADR-014).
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
  const tag = suffix();
  nativePackage = `@neko-makura/railid-${tag}`;
  try {
    binding = require(nativePackage);
    backend = typeof binding.backend === 'function' ? binding.backend() : 'unknown';
  } catch (error) {
    loadErrors.push(`${nativePackage}: ${error.message}`);
  }
}

if (!binding) {
  const tag = suffix();
  const error = new Error(
    `No usable RailID native addon for ${process.platform}/${process.arch}. ` +
      `Tried: ${[...candidates(), `@neko-makura/railid-${tag}`].join(', ')}. ` +
      'Install `@neko-makura/railid` again to refresh its optional platform ' +
      'package, or run `npm run build` with Rust and the platform TPM libraries.'
  );
  error.cause = loadErrors.join('\n');
  throw error;
}

// A platform package that lags behind the JavaScript package would silently
// miss entry points, so report the difference instead. Major differences are
// fatal; a patch or minor difference is a warning.
if (typeof binding.version === 'function') {
  const expected = require('./package.json').version;
  const actual = binding.version();
  const differs = actual !== expected;
  const majorDiffers = actual.split('.')[0] !== expected.split('.')[0];
  if (differs) {
    const message =
      `RailID addon version ${actual} does not match @neko-makura/railid ${expected}` +
      `${nativePackage ? ` (loaded from ${nativePackage})` : ' (loaded from a local build)'}.`;
    if (majorDiffers) {
      throw new Error(`${message} Reinstall the package to refresh its platform packages.`);
    }
    process.emitWarning(`${message} Some APIs may be unavailable.`);
  }
}

const {
  checkCount,
  batchLimit,
  stringBatchLimit,
  inputError,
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
    key === 'v2GenerateManyAsync' ||
    key === 'v2GenerateManyEncodedAsync' ||
    key === 'generateManyEncodedInto' ||
    key === 'generateV4ManyEncodedInto' ||
    key === 'generateV4ManyEncodedOsOnlyInto'
  ) {
    delete publicBinding[key];
  }
}

const V1_ENCODED_LEN = 32;
const V4_ENCODED_LEN = 21;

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

function generateV4ManyEncodedAsync(count) {
  checkCount(count, batchLimit(false));
  return binding.generateV4ManyEncodedAsync(count);
}

function generateV4ManyEncodedOsOnlyAsync(count) {
  checkCount(count, batchLimit(true));
  return binding.generateV4ManyEncodedOsOnlyAsync(count);
}

// A v4 target buffer is exactly `count * 21` bytes, so its length determines
// the count. Validate before the native call so an over-limit buffer never
// reaches a TPM operation and a misaligned buffer never gets partially
// written.
function checkV4IntoBuffer(buffer, limit) {
  if (!Buffer.isBuffer(buffer)) {
    throw inputError('buffer must be a Buffer');
  }
  if (buffer.length % V4_ENCODED_LEN !== 0) {
    throw inputError('buffer length must be a multiple of 21');
  }
  const count = buffer.length / V4_ENCODED_LEN;
  checkCount(count, limit, 'v4 into count');
  return count;
}

function generateV4ManyEncodedInto(buffer) {
  checkV4IntoBuffer(buffer, batchLimit(false));
  return binding.generateV4ManyEncodedInto(buffer);
}

function generateV4ManyEncodedOsOnlyInto(buffer) {
  checkV4IntoBuffer(buffer, batchLimit(true));
  return binding.generateV4ManyEncodedOsOnlyInto(buffer);
}

const api = {
  ...publicBinding,
  generateMany,
  generateManyAsync,
  generateManyEncoded,
  generateManyEncodedAsync,
  generateV4ManyEncoded,
  generateV4ManyEncodedOsOnly,
  generateV4ManyEncodedAsync,
  generateV4ManyEncodedOsOnlyAsync,
  generateV4ManyEncodedInto,
  generateV4ManyEncodedOsOnlyInto,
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
