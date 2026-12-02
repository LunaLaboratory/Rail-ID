'use strict';

// Generate the per-platform npm packages under `npm/<target>/`.
//
//   node scripts/create-npm-dirs.js            # write every target
//   node scripts/create-npm-dirs.js --target linux-arm64-musl
//
// Each directory is one publishable package: it declares `os`, `cpu`, and
// `libc` so npm installs exactly one per machine, and it exposes the addon for
// that target through `index.js`. A release copies the matching `.node` files
// from the repository root into these directories before publishing. See
// docs/../DECISIONS.md ADR-014.

const fs = require('node:fs');
const path = require('node:path');

const { TARGETS, artifactCandidates, npmPlatform, npmCpu, npmLibc } = require('./targets.js');

const nodeDir = path.resolve(__dirname, '..');
const npmDir = path.join(nodeDir, 'npm');

function readRootManifest() {
  return JSON.parse(fs.readFileSync(path.join(nodeDir, 'package.json'), 'utf8'));
}

function packageName(target) {
  return `@neko-makura/railid-${target}`;
}

function manifest(root, target) {
  const libc = npmLibc(target);
  const pkg = {
    name: packageName(target),
    version: root.version,
    description: `Native RailID addon for ${target}`,
    main: 'index.js',
    license: root.license,
    repository: root.repository,
    homepage: root.homepage,
    bugs: root.bugs,
    keywords: [...root.keywords, 'prebuilt', target],
    engines: root.engines,
    os: [npmPlatform(target)],
    cpu: [npmCpu(target)],
    // Declared only for musl builds so glibc hosts, which do not report a libc,
    // can still install the glibc package.
    files: ['index.js', '*.node', 'README.md', 'LICENSE'],
  };
  if (libc) {
    pkg.libc = libc;
  }
  return pkg;
}

function entryPoint(target) {
  const candidates = artifactCandidates(target);
  const list = candidates.map((name) => `'${name}'`).join(', ');
  return `'use strict';

// Entry point for the ${target} addon package.
//
// The published order matters: a TPM build is preferred where one exists, then
// the OS-only build. Both slices come from the same release; the main package's
// backend() reports which one actually loaded.

const path = require('node:path');

const candidates = [${list}];

let binding = null;
const loadErrors = [];

for (const file of candidates) {
  try {
    binding = require(path.join(__dirname, file));
    break;
  } catch (error) {
    loadErrors.push(\`\${file}: \${error.message}\`);
  }
}

if (!binding) {
  const error = new Error(
    \`\${require('./package.json').name} ships no loadable RailID addon. \` +
      \`Tried: \${candidates.join(', ')}.\`
  );
  error.cause = loadErrors.join('\\n');
  throw error;
}

module.exports = binding;
`;
}

function readme(root, target) {
  return `# ${packageName(target)} ${root.version}

Prebuilt N-API addon for RailID on **${target}**.

This package is not meant to be installed directly. The
[\`@neko-makura/railid\`](${root.homepage}) JavaScript package depends on it (as
an optional dependency) and selects it through \`os\`, \`cpu\`, and \`libc\`.

Install the main package instead:

\`\`\`bash
npm install @neko-makura/railid
\`\`\`

Licensed under the MIT license.
`;
}

function parseArgs(argv) {
  let target = null;
  for (let index = 0; index < argv.length; index += 1) {
    const arg = argv[index];
    if (arg === '--target') {
      target = argv[index + 1];
      index += 1;
    } else if (arg.startsWith('--target=')) {
      target = arg.slice('--target='.length);
    } else {
      throw new Error(`unknown argument: ${arg}`);
    }
  }
  return { target };
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  const root = readRootManifest();
  const targets = options.target ? [options.target] : Object.keys(TARGETS);
  const unknown = targets.filter((name) => !TARGETS[name]);
  if (unknown.length > 0) {
    throw new Error(`unsupported target(s): ${unknown.join(', ')}`);
  }

  const license = fs.readFileSync(path.join(nodeDir, 'LICENSE'), 'utf8');

  for (const target of targets) {
    const dir = path.join(npmDir, target);
    fs.mkdirSync(dir, { recursive: true });
    fs.writeFileSync(
      path.join(dir, 'package.json'),
      `${JSON.stringify(manifest(root, target), null, 2)}\n`
    );
    fs.writeFileSync(path.join(dir, 'index.js'), entryPoint(target));
    fs.writeFileSync(path.join(dir, 'README.md'), readme(root, target));
    fs.writeFileSync(path.join(dir, 'LICENSE'), license);
    console.log(`wrote ${path.relative(process.cwd(), dir)}`);
  }
  console.log(`generated ${targets.length} platform package(s) at version ${root.version}`);
}

try {
  main();
} catch (error) {
  console.error(`create-npm-dirs failed: ${error.message}`);
  process.exitCode = 1;
}
