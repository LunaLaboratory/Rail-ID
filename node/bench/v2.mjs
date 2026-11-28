import { createRequire } from 'node:module';
import os from 'node:os';

const require = createRequire(import.meta.url);
const noTpm = require('../no-tpm');

const CONFIG = {
  iterations: 200_000,
  samples: 7,
  warmups: 3,
};

const scratch = Buffer.alloc(256);
let sink = 0;

function consume(value) {
  const length = scratch.write(value, 0, 'latin1');
  sink = (sink + scratch[0] + scratch[length - 1]) | 0;
}

function timeOnce(fn) {
  const started = process.hrtime.bigint();
  fn();
  return Number(process.hrtime.bigint() - started);
}

function median(values) {
  const sorted = [...values].sort((left, right) => left - right);
  return sorted[Math.floor(sorted.length / 2)];
}

function measure(fn) {
  for (let index = 0; index < CONFIG.warmups; index++) {
    fn();
  }
  const perOperation = [];
  for (let index = 0; index < CONFIG.samples; index++) {
    const elapsed = timeOnce(() => {
      for (let operation = 0; operation < CONFIG.iterations; operation++) {
        fn();
      }
    });
    perOperation.push(elapsed / CONFIG.iterations);
  }
  return median(perOperation);
}

function formatRate(value) {
  if (value >= 1e6) return `${(value / 1e6).toFixed(2)} Mops/s`;
  if (value >= 1e3) return `${(value / 1e3).toFixed(2)} kops/s`;
  return `${value.toFixed(2)} ops/s`;
}

function formatNs(value) {
  if (value >= 1e6) return `${(value / 1e6).toFixed(2)} ms`;
  if (value >= 1e3) return `${(value / 1e3).toFixed(2)} us`;
  return `${value.toFixed(2)} ns`;
}

const workloads = [
  ['v1 OS-only (reference)', null],
  ['B32 (no timestamp)', { bits: 32 }],
  ['B64 (no timestamp)', { bits: 64 }],
  ['B126 (no timestamp)', { bits: 126 }],
  ['B192 (100ms / 44)', { bits: 192 }],
  ['B256 (10ms / 48)', { bits: 256 }],
  ['B512 (1ms / 52)', { bits: 512 }],
  ['B192 (no timestamp, force)', { bits: 192, time: null, force: true }],
  ['B128 (no timestamp, force)', { bits: 128, force: true }],
  ['B192 (1s / 40, force)', { bits: 192, time: { tick: '1s', bits: 40 }, force: true }],
  ['B1024 (0.1ms / 64, force)', { bits: 1024, force: true }],
];

// Force formats emit a warning on every generation by contract. Disable the
// Node warning sink so the benchmark measures generation rather than stderr.
const originalEmitWarning = process.emitWarning;
process.emitWarning = () => {};

const rows = [];
for (const [label, format] of workloads) {
  const info = format ? noTpm.formatV2(format) : null;
  const generate = format
    ? () => consume(noTpm.generateV2(format))
    : () => consume(noTpm.generateOsOnly());
  const ns = measure(generate);
  rows.push({
    label,
    chars: format ? info.encodedLen : 32,
    bits: format ? info.totalBits : 192,
    randomBits: format ? info.randomBits : 150,
    tick: info ? info.tick : '100ms',
    ns,
    rate: 1e9 / ns,
  });
}

process.emitWarning = originalEmitWarning;

console.log('# RailID v2 single-ID benchmark (OS-only)');
console.log('');
console.log(`Generated: ${new Date().toISOString()}`);
console.log('');
console.log('## Environment');
console.log('');
console.log('| Item | Value |');
console.log('|---|---|');
console.log(`| OS | ${os.type()} ${os.release()} (${process.platform} ${process.arch}) |`);
console.log(`| CPU | ${os.cpus()[0]?.model ?? 'unknown'} |`);
console.log(`| Logical CPUs | ${os.cpus().length} |`);
console.log(`| Node.js | ${process.version} |`);
console.log(`| RailID | ${noTpm.version()} (OS-only profile) |`);
console.log(`| Epoch | 2020-01-01T00:00:00Z |`);
console.log('');
console.log('## Method');
console.log('');
console.log(`- ${CONFIG.iterations.toLocaleString()} iterations per sample, ${CONFIG.samples} samples, ${CONFIG.warmups} warmups.`);
console.log('- Every result is written into a fixed buffer before the timer stops.');
console.log('- All rows use the explicit OS-only profile (`@neko-makura/railid/no-tpm`).');
console.log('- `process.emitWarning` is a no-op while force formats run; warning dispatch still runs, but the native warning list is cached.');
console.log('- Throughput is `1 / median per-ID time`.');
console.log('');
console.log('## Results');
console.log('');
console.log('| Workload | Chars | Bits | Random | Tick | Median/ID | Throughput |');
console.log('|---|---:|---:|---:|---|---:|---:|');
for (const row of rows) {
  console.log(
    `| ${row.label} | ${row.chars} | ${row.bits} | ${row.randomBits} | ${row.tick ?? '—'} | ${formatNs(row.ns)} | ${formatRate(row.rate)} |`
  );
}
console.log('');
console.log('## Notes');
console.log('');
console.log('- v1 is 192 bits with a 42-bit 100 ms timestamp and 150 random bits.');
console.log('- v2 presets use the 2020 epoch; B192 is 44-bit timestamp / 148 random bits.');
console.log('- B192/B128/B1024/B192-1s are custom formats and normally emit warnings.');
console.log(`- Checksum: ${sink}`);
