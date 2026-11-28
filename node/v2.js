'use strict';

const TICKS = ['1d', '1h', '1s', '100ms', '10ms', '1ms', '0.1ms'];

function tickIndex(name) {
  const index = TICKS.indexOf(name);
  if (index < 0) {
    throw new TypeError(
      `unknown tick: ${String(name)} (expected ${TICKS.join(', ')})`
    );
  }
  return index;
}

function toNativeArguments(format) {
  if (format === null || typeof format !== 'object') {
    throw new TypeError('format must be an object');
  }
  const bits = format.bits;
  if (!Number.isInteger(bits) || bits < 16 || bits > 1024) {
    throw new TypeError('format.bits must be an integer between 16 and 1024');
  }
  const force = Boolean(format.force);
  const time = format.time;

  if (time === undefined) {
    return [bits, 'default', undefined, undefined, force];
  }
  if (time === null) {
    return [bits, 'none', undefined, undefined, force];
  }
  if (typeof time === 'string') {
    return [bits, 'custom', tickIndex(time), undefined, force];
  }
  if (typeof time === 'object') {
    if (time.tick === undefined) {
      throw new TypeError('format.time.tick is required');
    }
    if (time.bits !== undefined && !Number.isInteger(time.bits)) {
      throw new TypeError('format.time.bits must be an integer');
    }
    return [bits, 'custom', tickIndex(time.tick), time.bits, force];
  }
  throw new TypeError('format.time must be a tick name, an object, null, or undefined');
}

const emittedWarnings = new Set();

function emitWarnings(warnings) {
  for (const warning of warnings) {
    const key = `${warning.code}:${warning.reason}`;
    if (emittedWarnings.has(key)) {
      continue;
    }
    emittedWarnings.add(key);
    process.emitWarning(warning.reason, { code: `RAILID_V2_${warning.code}` });
  }
}

module.exports = function createV2(binding) {
  function normalizeInfo(info) {
    return {
      ...info,
      tick: info.tick ?? null,
      warnings: info.warnings ?? [],
    };
  }

  function normalizeDecoded(decoded) {
    return {
      ...decoded,
      ticks: decoded.ticks ?? null,
      timestampMs: decoded.timestampMs ?? null,
      timestampUs: decoded.timestampUs ?? null,
    };
  }

  function formatV2(format) {
    return normalizeInfo(binding.v2Format(...toNativeArguments(format)));
  }

  function generateV2(format, profile) {
    const args = toNativeArguments(format);
    emitWarnings(binding.v2Format(...args).warnings);
    return binding.v2Generate(...args, profile === 'os-only');
  }

  function generateV2Buffer(format, profile) {
    const args = toNativeArguments(format);
    emitWarnings(binding.v2Format(...args).warnings);
    return binding.v2GenerateBuffer(...args, profile === 'os-only');
  }

  function decodeV2(input, format) {
    if (typeof input !== 'string') {
      throw new TypeError('input must be a string');
    }
    return normalizeDecoded(binding.v2Decode(input, ...toNativeArguments(format)));
  }

  return { generateV2, generateV2Buffer, decodeV2, formatV2 };
};
