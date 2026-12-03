'use strict';

const assert = require('node:assert');
const railid = require('./index');

function assertCode(fn, code, label) {
  assert.throws(
    fn,
    (error) => {
      assert.equal(error.code, code, `${label}: ${error.message}`);
      return true;
    },
    label
  );
}


function testV5() {
  assert.equal(railid.generateV5192OsOnly().length, 32);
  assert.equal(railid.generateV5126OsOnly().length, 21);
  assert.equal(railid.generateV5192BufferOsOnly().length, 32);
  assert.equal(railid.generateV5126BufferOsOnly().length, 21);
  const batch192 = railid.generateV5192ManyEncodedOsOnly(4);
  assert.equal(batch192.length, 4 * 32);
  const batch126 = railid.generateV5126ManyEncodedOsOnly(4);
  assert.equal(batch126.length, 4 * 21);
  const id = railid.generateV5192OsOnly();
  assert.equal(railid.decodeV5192(id), id);
  const id126 = railid.generateV5126OsOnly();
  assert.equal(railid.decodeV5126(id126), id126);
  assert.throws(() => railid.decodeV5192('bad'), (error) => error.code === 'InvalidInput');
  console.log('v5: 32/21 characters, buffers, batches, decode OK');
}

async function main() {
  assert.match(railid.version(), /^\d+\.\d+\.\d+/);
  assert.ok(['tpm', 'os-only'].includes(railid.backend()));

  const osId = railid.generateOsOnly();
  assert.match(osId, /^[A-Za-z0-9_-]{32}$/);
  const osBuffer = railid.generateOsOnlyBuffer();
  assert.ok(Buffer.isBuffer(osBuffer));
  assert.equal(osBuffer.length, 32);
  assert.equal(railid.decode(osBuffer.toString('ascii')).encoded, osBuffer.toString('ascii'));
  const decoded = railid.decode(osId);
  assert.equal(decoded.encoded, osId);
  assert.ok(decoded.timestampMs > 0);
  assert.match(decoded.randomHex, /^[0-9a-f]{38}$/);

  assert.equal(railid.generateManyEncoded(0, true).length, 0);
  assert.deepEqual(railid.generateMany(0, true), []);

  const many = railid.generateMany(8, true);
  assert.equal(many.length, 8);
  for (const encoded of many) {
    assert.match(encoded, /^[A-Za-z0-9_-]{32}$/);
  }

  const batch = railid.generateManyEncoded(8, true);
  assert.ok(Buffer.isBuffer(batch));
  assert.equal(batch.length, 8 * 32);
  for (let index = 0; index < 8; index++) {
    const encoded = batch.toString('ascii', index * 32, (index + 1) * 32);
    assert.equal(railid.decode(encoded).encoded, encoded);
  }

  const asyncMany = await railid.generateManyAsync(8, true);
  assert.equal(asyncMany.length, 8);
  for (const encoded of asyncMany) {
    assert.match(encoded, /^[A-Za-z0-9_-]{32}$/);
  }

  const asyncBatch = await railid.generateManyEncodedAsync(8, true);
  assert.ok(Buffer.isBuffer(asyncBatch));
  assert.equal(asyncBatch.length, 8 * 32);

  assertCode(() => railid.decode('not-a-railid'), 'InvalidInput', 'decode');

  // Count validation: N-API `u32` would silently wrap these values.
  const badCounts = [2 ** 32, 2 ** 32 + 1, 1.5, -1, NaN, Infinity];
  for (const count of badCounts) {
    for (const [label, fn] of [
      ['v1 strings', () => railid.generateMany(count, true)],
      ['v1 encoded', () => railid.generateManyEncoded(count, true)],
      ['v1 async strings', () => railid.generateManyAsync(count, true)],
      ['v1 async encoded', () => railid.generateManyEncodedAsync(count, true)],
      ['v4 os-only', () => railid.generateV4ManyEncodedOsOnly(count)],
      ['v4 tpm', () => railid.generateV4ManyEncoded(count)],
      ['v4 async os-only', () => railid.generateV4ManyEncodedOsOnlyAsync(count)],
      ['v4 async tpm', () => railid.generateV4ManyEncodedAsync(count)],
    ]) {
      assertCode(fn, 'InvalidInput', `${label} count ${count}`);
    }
  }

  // Documented caps are enforced before allocation and before touching a TPM.
  assertCode(
    () => railid.generateMany(1_025),
    'InvalidInput',
    'v1 TPM string cap'
  );
  assertCode(
    () => railid.generateManyEncoded(1_025),
    'InvalidInput',
    'v1 TPM encoded cap'
  );
  assertCode(
    () => railid.generateManyEncoded(1_000_001, true),
    'InvalidInput',
    'v1 OS-only encoded cap'
  );
  assertCode(
    () => railid.generateMany(100_001, true),
    'InvalidInput',
    'v1 OS-only string cap'
  );
  assertCode(
    () => railid.generateV4ManyEncoded(1_025),
    'InvalidInput',
    'v4 TPM cap'
  );
  assertCode(
    () => railid.generateV4ManyEncodedOsOnly(1_000_001),
    'InvalidInput',
    'v4 OS-only cap'
  );


  // RailID v4: the native 126-bit format is a separate 21-character string
  // API. v1 `generate()`/`generateOsOnly()` remain the 192-bit API.
  const v4OsId = railid.generateV4OsOnly();
  assert.equal(typeof v4OsId, 'string');
  assert.match(v4OsId, /^[A-Za-z0-9_-]{21}$/);
  assert.equal(Buffer.byteLength(v4OsId, 'latin1'), 21);

  // v4 buffers contain the 21 encoded ASCII bytes, not the raw 16-byte value.
  const v4OsBuffer = railid.generateV4BufferOsOnly();
  assert.ok(Buffer.isBuffer(v4OsBuffer));
  assert.equal(v4OsBuffer.length, 21);
  assert.match(v4OsBuffer.toString('ascii'), /^[A-Za-z0-9_-]{21}$/);

  // v4 batches use a fixed 21-byte stride with no separators.
  assert.equal(railid.generateV4ManyEncodedOsOnly(0).length, 0);
  const v4Batch = railid.generateV4ManyEncodedOsOnly(64);
  assert.ok(Buffer.isBuffer(v4Batch));
  assert.equal(v4Batch.length, 64 * 21);
  for (let index = 0; index < 64; index++) {
    const encoded = v4Batch.toString('ascii', index * 21, (index + 1) * 21);
    assert.match(encoded, /^[A-Za-z0-9_-]{21}$/);
  }
  assert.throws(
    () => railid.generateV4ManyEncoded(1_025),
    /exceeds binding limit/
  );
  assert.throws(
    () => railid.generateV4ManyEncodedOsOnly(1_000_001),
    /exceeds binding limit/
  );

  // v4 async batches resolve to one contiguous Buffer, including counts above
  // the old 65,536-ID parallel threshold.
  const v4AsyncSmall = await railid.generateV4ManyEncodedOsOnlyAsync(8);
  assert.ok(Buffer.isBuffer(v4AsyncSmall));
  assert.equal(v4AsyncSmall.length, 8 * 21);
  const v4AsyncLarge = await railid.generateV4ManyEncodedOsOnlyAsync(70_000);
  assert.equal(v4AsyncLarge.length, 70_000 * 21);
  for (const index of [0, 1, 69_999]) {
    const value = v4AsyncLarge.toString('ascii', index * 21, (index + 1) * 21);
    assert.match(value, /^[A-Za-z0-9_-]{21}$/);
  }

  // Caller-provided buffers are filled exactly, never reallocated.
  const v4Into = Buffer.alloc(64 * 21, 0);
  assert.equal(railid.generateV4ManyEncodedOsOnlyInto(v4Into), undefined);
  assert.equal(v4Into.length, 64 * 21);
  for (let index = 0; index < 64; index++) {
    const value = v4Into.toString('ascii', index * 21, (index + 1) * 21);
    assert.match(value, /^[A-Za-z0-9_-]{21}$/);
  }
  // Zero count is a no-op and does not touch a TPM.
  const v4IntoEmpty = Buffer.alloc(0);
  assert.equal(railid.generateV4ManyEncodedInto(v4IntoEmpty), undefined);
  assert.equal(railid.generateV4ManyEncodedOsOnlyInto(v4IntoEmpty), undefined);
  assert.equal(v4IntoEmpty.length, 0);
  // Misaligned and over-limit buffers are rejected before any write.
  assertCode(
    () => railid.generateV4ManyEncodedOsOnlyInto(Buffer.alloc(20)),
    'InvalidInput',
    'v4 into misaligned 20'
  );
  assertCode(
    () => railid.generateV4ManyEncodedOsOnlyInto(Buffer.alloc(22)),
    'InvalidInput',
    'v4 into misaligned 22'
  );
  assertCode(
    () => railid.generateV4ManyEncodedOsOnlyInto(Buffer.allocUnsafe(1_000_001 * 21)),
    'InvalidInput',
    'v4 into OS-only cap'
  );
  assertCode(
    () => railid.generateV4ManyEncodedInto(Buffer.alloc(1_025 * 21)),
    'InvalidInput',
    'v4 into TPM cap'
  );
  assertCode(
    () => railid.generateV4ManyEncodedOsOnlyInto('not a buffer'),
    'InvalidInput',
    'v4 into type'
  );
  // Validation must not write to a rejected buffer.
  const rejected = Buffer.alloc(20, 0x7f);
  assertCode(
    () => railid.generateV4ManyEncodedOsOnlyInto(rejected),
    'InvalidInput',
    'v4 into leaves rejected buffer untouched'
  );
  assert.ok(rejected.every((byte) => byte === 0x7f));

  // TPM-less entry point: every generator must use the OS-only profile and
  // must ignore the default entry point's fail-closed behavior.
  const noTpm = require('./no-tpm');
  assert.equal(noTpm.backend(), 'os-only');
  assert.equal(noTpm.version(), railid.version());
  const noTpmId = noTpm.generate();
  assert.match(noTpmId, /^[A-Za-z0-9_-]{32}$/);
  assert.equal(noTpm.decode(noTpmId).encoded, noTpmId);
  assert.equal(noTpm.generateOsOnly().length, 32);
  assert.equal(noTpm.generateBuffer().length, 32);
  assert.equal(noTpm.generateOsOnlyBuffer().length, 32);
  // `generateV4` maps to the OS-only v4 generator, not the fail-closed TPM one.
  assert.equal(noTpm.generateV4, railid.generateV4OsOnly);
  assert.match(noTpm.generateV4(), /^[A-Za-z0-9_-]{21}$/);
  assert.match(noTpm.generateV4OsOnly(), /^[A-Za-z0-9_-]{21}$/);
  assert.equal(noTpm.generateV4Buffer, railid.generateV4BufferOsOnly);
  assert.equal(noTpm.generateV4Buffer().length, 21);
  assert.equal(noTpm.generateV4ManyEncoded(2_048).length, 2_048 * 21);
  assert.equal(noTpm.generateV4ManyEncoded(0).length, 0);
  assert.equal(
    noTpm.generateV4ManyEncodedOsOnly,
    railid.generateV4ManyEncodedOsOnly
  );
  assert.throws(
    () => noTpm.generateV4ManyEncoded(1_000_001),
    /exceeds binding limit/
  );
  // The unsuffixed async/into helpers map to the OS-only variants, so the
  // 1,000,000-ID OS-only cap applies instead of the 1,024-ID TPM cap.
  const noTpmV4Async = await noTpm.generateV4ManyEncodedAsync(2_048);
  assert.equal(noTpmV4Async.length, 2_048 * 21);
  const noTpmV4AsyncOsOnly = await noTpm.generateV4ManyEncodedOsOnlyAsync(2_048);
  assert.equal(noTpmV4AsyncOsOnly.length, 2_048 * 21);
  const noTpmV4Into = Buffer.alloc(2_048 * 21, 0);
  assert.equal(noTpm.generateV4ManyEncodedInto(noTpmV4Into), undefined);
  assert.match(
    noTpmV4Into.toString('ascii', 0, 21),
    /^[A-Za-z0-9_-]{21}$/
  );
  const noTpmV4IntoOsOnly = Buffer.alloc(2_048 * 21, 0);
  assert.equal(noTpm.generateV4ManyEncodedOsOnlyInto(noTpmV4IntoOsOnly), undefined);
  assert.match(
    noTpmV4IntoOsOnly.toString('ascii', 2_047 * 21, 2_048 * 21),
    /^[A-Za-z0-9_-]{21}$/
  );
  assert.throws(
    () => noTpm.generateV4ManyEncodedInto(Buffer.alloc(20)),
    /multiple of 21/
  );
  assert.throws(
    () => noTpm.generateV4ManyEncodedInto(Buffer.allocUnsafe(1_000_001 * 21)),
    /exceeds binding limit/
  );
  assert.equal(noTpm.generateMany(8).length, 8);
  assert.equal(noTpm.generateManyEncoded(8).length, 8 * 32);
  assert.equal((await noTpm.generateManyAsync(8)).length, 8);
  assert.equal((await noTpm.generateManyEncodedAsync(8)).length, 8 * 32);
  // The OS-only limit applies, not the 1,024-ID TPM batch cap.
  assert.equal(noTpm.generateManyEncoded(2_048).length, 2_048 * 32);
  assert.throws(
    () => noTpm.generateManyEncoded(0xffffffff),
    /exceeds binding limit/
  );

  // RailID v2: format validation, generation, decoding, and warnings.
  const fmt192 = railid.formatV2({ bits: 192 });
  assert.equal(fmt192.totalBits, 192);
  assert.equal(fmt192.timestampBits, 44);
  assert.equal(fmt192.randomBits, 148);
  assert.equal(fmt192.tick, '100ms');
  assert.equal(fmt192.encodedLen, 32);
  assert.deepEqual(fmt192.warnings, []);

  const v2id = noTpm.generateV2({ bits: 192 });
  assert.match(v2id, /^[A-Za-z0-9_-]{32}$/);
  const v2decoded = railid.decodeV2(v2id, { bits: 192 });
  assert.equal(v2decoded.encoded, v2id);
  assert.equal(v2decoded.bits, 192);
  assert.equal(v2decoded.timestampBits, 44);
  assert.equal(v2decoded.randomBits, 148);
  assert.ok(v2decoded.ticks.length > 0);
  assert.ok(BigInt(v2decoded.timestampMs) > 0n);
  assert.equal(v2decoded.randomHex.length, 38);

  assert.equal(noTpm.generateV2({ bits: 256 }).length, 43);
  assert.equal(noTpm.generateV2({ bits: 126 }).length, 21);
  assert.equal(noTpm.generateV2Buffer({ bits: 512 }).length, 86);

  // Every preset goes through the zero-argument OS-only fast path.
  for (const bits of [32, 64, 126, 192, 256, 512]) {
    const encodedLen = Math.ceil(bits / 6);
    const id = noTpm.generateV2({ bits });
    assert.equal(id.length, encodedLen);
    const decoded = railid.decodeV2(id, { bits });
    assert.equal(decoded.bits, bits);
    assert.equal(decoded.encoded, id);
    assert.equal(noTpm.generateV2Buffer({ bits }).length, encodedLen);
  }

  // The custom-format cache must follow mutations instead of reusing a stale
  // descriptor.
  const mutable = { bits: 192, time: null, force: true };
  assert.equal(noTpm.generateV2(mutable).length, 32);
  mutable.bits = 128;
  assert.equal(noTpm.generateV2(mutable).length, 22);
  mutable.bits = 128.5;
  assert.throws(() => noTpm.generateV2(mutable), /bits/);

  // v2 batches: string arrays and one contiguous Buffer with a shared stride.
  const v2Strings = noTpm.generateV2Many({ bits: 192 }, 128);
  assert.equal(v2Strings.length, 128);
  assert.equal(v2Strings[0].length, 32);
  assert.equal(railid.decodeV2(v2Strings[0], { bits: 192 }).bits, 192);
  assert.equal(railid.decodeV2(v2Strings[127], { bits: 192 }).bits, 192);

  const v2Buffer = noTpm.generateV2ManyEncoded({ bits: 32 }, 1024);
  assert.equal(v2Buffer.length, 1024 * 6);
  for (const index of [0, 1, 511, 1023]) {
    const start = index * 6;
    const value = v2Buffer.subarray(start, start + 6).toString('latin1');
    assert.equal(railid.decodeV2(value, { bits: 32 }).bits, 32);
  }
  assert.equal(noTpm.generateV2ManyEncoded({ bits: 512 }, 0).length, 0);
  assert.throws(() => noTpm.generateV2Many({ bits: 192 }, -1), /count/);
  assert.throws(() => noTpm.generateV2Many({ bits: 192 }, 1.5), /count/);
  for (const count of badCounts) {
    assertCode(
      () => noTpm.generateV2Many({ bits: 192 }, count),
      'InvalidInput',
      `v2 strings count ${count}`
    );
    assertCode(
      () => noTpm.generateV2ManyEncoded({ bits: 192 }, count),
      'InvalidInput',
      `v2 encoded count ${count}`
    );
  }
  assertCode(
    () => railid.generateV2Many({ bits: 32 }, 1_025),
    'InvalidInput',
    'v2 TPM cap'
  );
  assertCode(
    () => noTpm.generateV2Many({ bits: 32 }, 1_000_001),
    'InvalidInput',
    'v2 OS-only string cap'
  );
  assertCode(
    () => noTpm.generateV2ManyEncoded({ bits: 32 }, 1_000_001),
    'InvalidInput',
    'v2 OS-only encoded cap'
  );

  // Async v2 batches resolve with the same shapes as the sync APIs.
  const v2AsyncStrings = await noTpm.generateV2ManyAsync({ bits: 192 }, 128);
  assert.equal(v2AsyncStrings.length, 128);
  assert.equal(v2AsyncStrings[0].length, 32);
  assert.equal(railid.decodeV2(v2AsyncStrings[0], { bits: 192 }).bits, 192);
  assert.equal(railid.decodeV2(v2AsyncStrings[127], { bits: 192 }).bits, 192);

  const v2AsyncBuffer = await noTpm.generateV2ManyEncodedAsync({ bits: 32 }, 1024);
  assert.ok(Buffer.isBuffer(v2AsyncBuffer));
  assert.equal(v2AsyncBuffer.length, 1024 * 6);
  for (const index of [0, 1, 511, 1023]) {
    const start = index * 6;
    const value = v2AsyncBuffer.subarray(start, start + 6).toString('latin1');
    assert.equal(railid.decodeV2(value, { bits: 32 }).bits, 32);
  }
  assert.deepEqual(await noTpm.generateV2ManyAsync({ bits: 192 }, 0), []);
  assert.equal(
    (await noTpm.generateV2ManyEncodedAsync({ bits: 512 }, 0)).length,
    0
  );
  for (const count of badCounts) {
    assertCode(
      () => noTpm.generateV2ManyAsync({ bits: 192 }, count),
      'InvalidInput',
      `v2 async strings count ${count}`
    );
    assertCode(
      () => noTpm.generateV2ManyEncodedAsync({ bits: 192 }, count),
      'InvalidInput',
      `v2 async encoded count ${count}`
    );
  }
  assertCode(
    () => railid.generateV2ManyAsync({ bits: 32 }, 1_025),
    'InvalidInput',
    'v2 async TPM cap'
  );
  assertCode(
    () => railid.generateV2ManyEncodedAsync({ bits: 32 }, 1_025),
    'InvalidInput',
    'v2 async TPM encoded cap'
  );
  assertCode(
    () => noTpm.generateV2ManyAsync({ bits: 32 }, 1_000_001),
    'InvalidInput',
    'v2 async OS-only string cap'
  );
  assertCode(
    () => noTpm.generateV2ManyEncodedAsync({ bits: 32 }, 1_000_001),
    'InvalidInput',
    'v2 async OS-only encoded cap'
  );
  assert.strictEqual(
    railid.decodeV2(noTpm.generateV2({ bits: 126 }), { bits: 126 }).timestampMs,
    null
  );
  assert.strictEqual(
    railid.formatV2({ bits: 192, time: null, force: true }).tick,
    null
  );

  const forced = railid.formatV2({ bits: 128, force: true });
  assert.equal(forced.totalBits, 128);
  assert.equal(forced.timestampBits, 0);
  assert.deepEqual(forced.warnings.map((warning) => warning.code), ['CUSTOM_LENGTH']);

  const noTime = railid.formatV2({ bits: 192, time: null, force: true });
  assert.equal(noTime.randomBits, 192);
  assert.deepEqual(noTime.warnings.map((warning) => warning.code), ['NO_TIME_ON_LONG']);

  const customTime = railid.formatV2({
    bits: 192,
    time: { tick: '1s', bits: 40 },
    force: true,
  });
  assert.equal(customTime.timestampBits, 40);
  assert.deepEqual(customTime.warnings.map((warning) => warning.code), ['NON_DEFAULT_TIME']);

  assert.throws(() => railid.formatV2({ bits: 128 }), /invalid v2 format/);
  assert.throws(() => railid.decodeV2(v2id, { bits: 256 }), /length/);
  assertCode(
    () => railid.formatV2({ bits: 128 }),
    'InvalidInput',
    'v2 format error code'
  );
  assertCode(
    () => railid.decodeV2(v2id, { bits: 256 }),
    'InvalidInput',
    'v2 decode error code'
  );
  assert.throws(
    () => railid.formatV2({ bits: 192, time: { tick: '1s' }, force: true }),
    /bits is required/
  );

  // `formatV2` returns warnings; `generateV2` emits them on every call.
  const originalEmitWarning = process.emitWarning;
  let warningCount = 0;
  process.emitWarning = () => {
    warningCount += 1;
  };
  try {
    railid.formatV2({ bits: 192, time: '1s', force: true });
    assert.equal(warningCount, 0);
    noTpm.generateV2({ bits: 192, time: '1s', force: true });
    noTpm.generateV2({ bits: 192, time: '1s', force: true });
    assert.equal(warningCount, 2);
  } finally {
    process.emitWarning = originalEmitWarning;
  }

  let tpmNote = 'TPM profile not exercised';
  try {
    const tpmId = railid.generate();
    assert.match(tpmId, /^[A-Za-z0-9_-]{32}$/);
    const tpmBuffer = railid.generateBuffer();
    assert.ok(Buffer.isBuffer(tpmBuffer));
    assert.equal(tpmBuffer.length, 32);
    const tpmBatch = railid.generateManyEncoded(4, false);
    assert.equal(tpmBatch.length, 4 * 32);
    const tpmMany = railid.generateMany(4);
    assert.equal(tpmMany.length, 4);
    const tpmAsync = await railid.generateManyAsync(2);
    assert.equal(tpmAsync.length, 2);
    const tpmV4 = railid.generateV4();
    assert.match(tpmV4, /^[A-Za-z0-9_-]{21}$/);
    const tpmV4Buffer = railid.generateV4Buffer();
    assert.ok(Buffer.isBuffer(tpmV4Buffer));
    assert.equal(tpmV4Buffer.length, 21);
    const tpmV4Batch = railid.generateV4ManyEncoded(4);
    assert.equal(tpmV4Batch.length, 4 * 21);
    const tpmV4Into = Buffer.alloc(4 * 21, 0);
    assert.equal(railid.generateV4ManyEncodedInto(tpmV4Into), undefined);
    assert.match(tpmV4Into.toString('ascii', 0, 21), /^[A-Za-z0-9_-]{21}$/);
    const tpmV2 = await railid.generateV2ManyAsync({ bits: 32 }, 4);
    assert.equal(tpmV2.length, 4);
    assert.equal(tpmV2[0].length, 6);
    const tpmV2Buffer = await railid.generateV2ManyEncodedAsync({ bits: 32 }, 4);
    assert.equal(tpmV2Buffer.length, 4 * 6);
    tpmNote = 'TPM profile OK';
  } catch (error) {
    if (process.env.RAILID_REQUIRE_TPM === '1') {
      throw error;
    }
    // A missing TPM must be programmatically distinguishable from other
    // runtime failures without parsing free-form text.
    if (/TPM 2\.0 is unavailable/.test(error.message)) {
      assert.equal(error.code, 'TpmUnavailable');
    }
    tpmNote = `TPM profile unavailable: ${error.message}`;
  }

  // The async v4 batch must not block the event loop. Start a timer, then
  // launch a 1,024-ID TPM batch (the cap). On a TPM-less host the promise
  // rejects, but it must still be a Promise and let the timer run.
  let settled = false;
  let timerFired = false;
  let firedBeforeSettlement = false;
  const timer = new Promise((resolve) => {
    setTimeout(() => {
      timerFired = true;
      firedBeforeSettlement = !settled;
      resolve();
    }, 0);
  });
  // Attach both handlers immediately: a rejection must not become an
  // unhandled rejection while the timer is awaited on a TPM-less host.
  const outcome = railid.generateV4ManyEncodedAsync(1_024).then(
    (buffer) => {
      settled = true;
      return { buffer };
    },
    (error) => {
      settled = true;
      return { error };
    }
  );
  assert.equal(typeof outcome.then, 'function', 'v4 async returns a Promise');
  await timer;
  assert.equal(timerFired, true);
  const result = await outcome;
  if (result.error) {
    if (result.error.code !== 'TpmUnavailable') {
      throw result.error;
    }
    tpmNote = `TPM async unavailable: ${result.error.message}`;
  } else {
    assert.equal(result.buffer.length, 1_024 * 21);
    if (railid.backend() === 'tpm') {
      assert.equal(
        firedBeforeSettlement,
        true,
        'timer must run before a 1,024-ID TPM batch resolves'
      );
    }
  }

  // The async v2 encoded batch must also stay off the JS thread. A zero-delay
  // timer has to run before a large OS-only batch resolves; 750,000 512-bit
  // values keep the worker busy well past the first timer tick (and past the
  // coarse Windows scheduler tick) without relying on TPM availability.
  let v2Settled = false;
  let v2TimerFired = false;
  let v2TimerBeforeSettlement = false;
  const v2Timer = new Promise((resolve) => {
    setTimeout(() => {
      v2TimerFired = true;
      v2TimerBeforeSettlement = !v2Settled;
      resolve();
    }, 0);
  });
  const v2Outcome = noTpm
    .generateV2ManyEncodedAsync({ bits: 512 }, 750_000)
    .then((buffer) => {
      v2Settled = true;
      return buffer;
    });
  assert.equal(typeof v2Outcome.then, 'function', 'v2 async returns a Promise');
  await v2Timer;
  const v2Large = await v2Outcome;
  assert.equal(v2Large.length, 750_000 * 86);
  assert.equal(v2TimerFired, true);
  assert.equal(
    v2TimerBeforeSettlement,
    true,
    'timer must run before a 750,000-ID v2 batch resolves'
  );

  console.log(`railid ${railid.version()} (${railid.backend()} backend)`);
  console.log(`OS-only: ${osId}`);
  console.log(`encoded batch: ${batch.length} bytes`);
  console.log(`async batch: ${asyncBatch.length} bytes`);
  console.log(tpmNote);
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});

testV5();
