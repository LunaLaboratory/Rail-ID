'use strict';

// Entry point for the linux-riscv64-gnu addon package.
//
// The published order matters: a TPM build is preferred where one exists, then
// the OS-only build. Both slices come from the same release; the main package's
// backend() reports which one actually loaded.

const path = require('node:path');

const candidates = ['railid-tpm.linux-riscv64-gnu.node', 'railid.linux-riscv64-gnu.node'];

let binding = null;
const loadErrors = [];

for (const file of candidates) {
  try {
    binding = require(path.join(__dirname, file));
    break;
  } catch (error) {
    loadErrors.push(`${file}: ${error.message}`);
  }
}

if (!binding) {
  const error = new Error(
    `${require('./package.json').name} ships no loadable RailID addon. ` +
      `Tried: ${candidates.join(', ')}.`
  );
  error.cause = loadErrors.join('\n');
  throw error;
}

module.exports = binding;
