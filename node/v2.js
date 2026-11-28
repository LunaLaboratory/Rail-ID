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
    return [bits, 0, undefined, undefined, force];
  }
  if (time === null) {
    return [bits, 1, undefined, undefined, force];
  }
  if (typeof time === 'string') {
    return [bits, 2, tickIndex(time), undefined, force];
  }
  if (typeof time === 'object') {
    if (time.tick === undefined) {
      throw new TypeError('format.time.tick is required');
    }
    if (time.bits === undefined) {
      throw new TypeError(
        'format.time.bits is required for an object time; use a tick string for the conventional width'
      );
    }
    if (!Number.isInteger(time.bits)) {
      throw new TypeError('format.time.bits must be an integer');
    }
    return [bits, 2, tickIndex(time.tick), time.bits, force];
  }
  throw new TypeError('format.time must be a tick name, an object, null, or undefined');
}

function emitWarnings(warnings) {
  for (const warning of warnings) {
    process.emitWarning(warning.reason, { code: `RAILID_V2_${warning.code}` });
  }
}

module.exports = function createV2(binding) {
  const infoCache = new Map();
  const MAX_CACHE_ENTRIES = 256;

  function presetIndex(format) {
    if (
      format === null ||
      typeof format !== 'object' ||
      format.force ||
      format.time !== undefined
    ) {
      return -1;
    }
    switch (format.bits) {
      case 32:
        return 0;
      case 64:
        return 1;
      case 126:
        return 2;
      case 192:
        return 3;
      case 256:
        return 4;
      case 512:
        return 5;
      default:
        return -1;
    }
  }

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

  // Format construction is deterministic for a given argument tuple. Cache the
  // normalized descriptor so `generateV2` does not rebuild it (and allocate a
  // N-API object) for every ID.
  function cachedInfo(args) {
    const key = args.join('|');
    let info = infoCache.get(key);
    if (info === undefined) {
      if (infoCache.size >= MAX_CACHE_ENTRIES) {
        infoCache.clear();
      }
      info = normalizeInfo(binding.v2Format(...args));
      infoCache.set(key, info);
    }
    return info;
  }

  function formatV2(format) {
    const info = cachedInfo(toNativeArguments(format));
    return { ...info, warnings: info.warnings.map((warning) => ({ ...warning })) };
  }

  // The OS-only profile is the throughput-critical path. Each preset has a
  // dedicated zero-argument N-API entry point so V8 does not pay the argument
  // marshalling cost on every ID.
  const OS_PRESETS = [
    binding.v2InternalPresetB32Os,
    binding.v2InternalPresetB64Os,
    binding.v2InternalPresetB126Os,
    binding.v2InternalPresetB192Os,
    binding.v2InternalPresetB256Os,
    binding.v2InternalPresetB512Os,
  ];

  function presetArgument(preset, profile) {
    return preset | (profile === 'os-only' ? 0x100 : 0);
  }

  function generateV2(format, profile) {
    const preset = presetIndex(format);
    if (preset >= 0) {
      if (profile === 'os-only') {
        return OS_PRESETS[preset]();
      }
      return binding.v2GeneratePreset(presetArgument(preset, profile));
    }
    const args = toNativeArguments(format);
    emitWarnings(cachedInfo(args).warnings);
    return binding.v2Generate(...args, profile === 'os-only');
  }

  function generateV2Buffer(format, profile) {
    const preset = presetIndex(format);
    if (preset >= 0) {
      return binding.v2GeneratePresetBuffer(presetArgument(preset, profile));
    }
    const args = toNativeArguments(format);
    emitWarnings(cachedInfo(args).warnings);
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
