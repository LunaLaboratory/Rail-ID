'use strict';

// Shared validation and error-code mapping for the public JavaScript surface.
//
// N-API only exposes a small set of status strings (`GenericFailure`,
// `InvalidArg`, ...), so the bindings would otherwise report every failure as
// `GenericFailure`. The native functions throw our own crates' exact error
// messages; this module maps them once, at the boundary, to stable codes that
// callers can switch on.

const MAX_COUNT = 0xffffffff;
const TPM_BATCH_LIMIT = 1_024;
const OS_ONLY_BATCH_LIMIT = 1_000_000;
const OS_ONLY_STRING_BATCH_LIMIT = 100_000;

const ERROR_CODES = Object.freeze({
  TpmUnavailable: 'TpmUnavailable',
  TpmRandomFailure: 'TpmRandomFailure',
  OsRandomFailure: 'OsRandomFailure',
  TimestampOutOfRange: 'TimestampOutOfRange',
  InvalidInput: 'InvalidInput',
  CapacityOverflow: 'CapacityOverflow',
  WorkerFailure: 'WorkerFailure',
});

// Ordered: the first matching rule wins. Capacity and timestamp rules must run
// before the generic invalid-input rule.
const RULES = [
  [/TPM 2\.0 is unavailable/i, ERROR_CODES.TpmUnavailable],
  [/TPM 2\.0 random generation failed/i, ERROR_CODES.TpmRandomFailure],
  [/operating system CSPRNG failed/i, ERROR_CODES.OsRandomFailure],
  [/worker (?:thread )?panicked/i, ERROR_CODES.WorkerFailure],
  [/too large|capacity overflow|allocation failed/i, ERROR_CODES.CapacityOverflow],
  [
    /timestamp (?:is|does|arithmetic)|outside the 24-bit day range/i,
    ERROR_CODES.TimestampOutOfRange,
  ],
  [
    /invalid|must be|required|out of range|non-canonical|non-zero|padding|exceeds binding limit|buffer length|length does not match|unknown tick|unknown preset/i,
    ERROR_CODES.InvalidInput,
  ],
];

function inputError(message) {
  const error = new TypeError(message);
  error.code = ERROR_CODES.InvalidInput;
  return error;
}

function classify(message) {
  for (const [pattern, code] of RULES) {
    if (pattern.test(message)) {
      return code;
    }
  }
  return null;
}

function decorate(error) {
  if (error === null || typeof error !== 'object') {
    return error;
  }
  // JS validation errors already carry a stable code. Native errors arrive as
  // `GenericFailure` (or `InvalidArg` if a native check used that status); map
  // those to the documented public code.
  const current = error.code;
  if (
    typeof current === 'string' &&
    current !== 'GenericFailure' &&
    current !== 'InvalidArg'
  ) {
    return error;
  }
  const message = typeof error.message === 'string' ? error.message : String(error);
  const code = classify(message);
  if (code === null) {
    return error;
  }
  try {
    error.code = code;
  } catch {
    try {
      Object.defineProperty(error, 'code', {
        value: code,
        enumerable: true,
        configurable: true,
        writable: true,
      });
    } catch {
      // A frozen/native error object keeps its original code; the message is
      // still available. This should not happen for N-API errors.
    }
  }
  return error;
}

// Wrap a native/public function so synchronous throws and rejected promises
// carry the documented `code` property.
function wrap(fn) {
  return function wrapped(...args) {
    let result;
    try {
      result = fn.apply(this, args);
    } catch (error) {
      throw decorate(error);
    }
    if (result !== null && typeof result === 'object' && typeof result.then === 'function') {
      return result.catch((error) => {
        throw decorate(error);
      });
    }
    return result;
  };
}

function checkCount(count, limit, name = 'count') {
  if (
    typeof count !== 'number' ||
    !Number.isSafeInteger(count) ||
    count < 0 ||
    count > MAX_COUNT
  ) {
    throw inputError(`${name} must be an integer between 0 and 4294967295`);
  }
  if (count > limit) {
    throw inputError(`${name} ${count} exceeds binding limit ${limit}`);
  }
  return count;
}

function batchLimit(osOnly) {
  return osOnly ? OS_ONLY_BATCH_LIMIT : TPM_BATCH_LIMIT;
}

function stringBatchLimit(osOnly) {
  return osOnly ? OS_ONLY_STRING_BATCH_LIMIT : TPM_BATCH_LIMIT;
}

module.exports = {
  ERROR_CODES,
  MAX_COUNT,
  TPM_BATCH_LIMIT,
  OS_ONLY_BATCH_LIMIT,
  OS_ONLY_STRING_BATCH_LIMIT,
  inputError,
  classify,
  decorate,
  wrap,
  checkCount,
  batchLimit,
  stringBatchLimit,
};
