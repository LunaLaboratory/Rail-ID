'use strict';

// Shared target table for the build, verification, and packaging scripts.
//
// Target names use the same platform tags as the published `.node` files and as
// the per-platform npm packages (`@neko-makura/railid-<target>`). `platform`
// and `arch` are Node.js values; `libc` is the C library tag used in artifact
// and package names.

const TARGETS = {
  'linux-x64-gnu': {
    triple: 'x86_64-unknown-linux-gnu',
    platform: 'linux',
    arch: 'x64',
    libc: 'gnu',
  },
  'linux-x64-musl': {
    triple: 'x86_64-unknown-linux-musl',
    platform: 'linux',
    arch: 'x64',
    libc: 'musl',
  },
  'linux-arm64-gnu': {
    triple: 'aarch64-unknown-linux-gnu',
    platform: 'linux',
    arch: 'arm64',
    libc: 'gnu',
  },
  'linux-arm64-musl': {
    triple: 'aarch64-unknown-linux-musl',
    platform: 'linux',
    arch: 'arm64',
    libc: 'musl',
  },
  'linux-arm-gnu': {
    triple: 'armv7-unknown-linux-gnueabihf',
    platform: 'linux',
    arch: 'arm',
    libc: 'gnu',
  },
  'linux-riscv64-gnu': {
    triple: 'riscv64gc-unknown-linux-gnu',
    platform: 'linux',
    arch: 'riscv64',
    libc: 'gnu',
  },
  'win32-x64-msvc': {
    triple: 'x86_64-pc-windows-msvc',
    platform: 'win32',
    arch: 'x64',
  },
  'win32-arm64-msvc': {
    triple: 'aarch64-pc-windows-msvc',
    platform: 'win32',
    arch: 'arm64',
  },
  'darwin-x64': {
    triple: 'x86_64-apple-darwin',
    platform: 'darwin',
    arch: 'x64',
  },
  'darwin-arm64': {
    triple: 'aarch64-apple-darwin',
    platform: 'darwin',
    arch: 'arm64',
  },
};

// npm's `os` and `cpu` fields use Node.js values, which are the same strings as
// the target table.
function npmPlatform(target) {
  return TARGETS[target].platform;
}

function npmCpu(target) {
  return TARGETS[target].arch;
}

function npmLibc(target) {
  // Only a musl package declares `libc`; a glibc package must stay installable
  // on hosts that do not report libc at all.
  return TARGETS[target].libc === 'musl' ? ['musl'] : null;
}

function detectLibc() {
  if (process.platform !== 'linux') {
    return '';
  }
  try {
    const report = process.report && process.report.getReport();
    return report && report.header && report.header.glibcVersionRuntime ? 'gnu' : 'musl';
  } catch {
    return 'gnu';
  }
}

function hostTargetName() {
  if (process.platform === 'win32') {
    return `win32-${process.arch}-msvc`;
  }
  if (process.platform === 'linux') {
    return `linux-${process.arch}-${detectLibc()}`;
  }
  if (process.platform === 'darwin') {
    return `darwin-${process.arch}`;
  }
  return null;
}

function artifactName(targetName, kind) {
  // Windows has a TPM backend built in and ships a single binary; Linux keeps
  // the TPM and OS-only addons separate so the OS-only one has no libtss2
  // runtime dependency.
  const target = TARGETS[targetName];
  if (kind === 'tpm' && target.platform === 'linux') {
    return `railid-tpm.${targetName}.node`;
  }
  return `railid.${targetName}.node`;
}

// The order a loader should try: a TPM build first where one exists, then the
// OS-only build. Mirrors `index.js` and the per-platform package entry points.
function artifactCandidates(targetName) {
  const target = TARGETS[targetName];
  if (target.platform === 'linux') {
    return [artifactName(targetName, 'tpm'), artifactName(targetName, 'os')];
  }
  return [artifactName(targetName, 'os')];
}

function libraryName(targetName) {
  const target = TARGETS[targetName];
  if (target.platform === 'win32') {
    return 'railid_node.dll';
  }
  if (target.platform === 'darwin') {
    return 'librailid_node.dylib';
  }
  return 'librailid_node.so';
}

module.exports = {
  TARGETS,
  npmPlatform,
  npmCpu,
  npmLibc,
  detectLibc,
  hostTargetName,
  artifactName,
  artifactCandidates,
  libraryName,
};
