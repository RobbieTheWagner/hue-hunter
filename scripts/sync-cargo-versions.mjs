// release-plan bumps the version in each crate's package.json. This copies
// those versions into the crates' Cargo.toml files, including the version of
// every dependency on another crate in this workspace, then updates
// Cargo.lock. With --check it changes nothing and fails if any are out of
// sync.

import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const crateDirs = ['rust-sampler', 'tauri-plugin'];
const check = process.argv.includes('--check');

const crates = crateDirs.map((dir) => {
  const { name, version } = JSON.parse(
    readFileSync(join(dir, 'package.json'), 'utf8'),
  );
  return { dir, name, version, manifest: join(dir, 'Cargo.toml') };
});

function escape(text) {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

function replaceOnce(toml, pattern, version, what) {
  if (!pattern.test(toml)) {
    throw new Error(`Could not find ${what}`);
  }
  return toml.replace(pattern, `$1${version}$2`);
}

const mismatches = [];

for (const crate of crates) {
  const before = readFileSync(crate.manifest, 'utf8');
  let after = replaceOnce(
    before,
    new RegExp(
      `^(\\[package\\]\\r?\\nname = "${escape(crate.name)}"\\r?\\nversion = ")[^"]*(")`,
      'm',
    ),
    crate.version,
    `the package version in ${crate.manifest}`,
  );
  for (const dep of crates) {
    const pattern = new RegExp(
      `^(${escape(dep.name)} = \\{[^}\\n]*\\bversion = ")[^"]*(")`,
      'm',
    );
    if (pattern.test(after)) {
      after = replaceOnce(after, pattern, dep.version, dep.name);
    }
  }
  if (after !== before) {
    mismatches.push(crate.manifest);
    if (!check) {
      writeFileSync(crate.manifest, after);
    }
  }
}

if (check) {
  const lock = readFileSync('Cargo.lock', 'utf8');
  for (const crate of crates) {
    const locked = new RegExp(
      `^\\[\\[package\\]\\]\\r?\\nname = "${escape(crate.name)}"\\r?\\nversion = "${escape(crate.version)}"`,
      'm',
    );
    if (!locked.test(lock)) {
      mismatches.push(`Cargo.lock (${crate.name})`);
    }
  }
  if (mismatches.length > 0) {
    console.error(
      `Out of sync with package.json: ${mismatches.join(', ')}. Run \`node scripts/sync-cargo-versions.mjs\`.`,
    );
    process.exit(1);
  }
  console.log('Cargo.toml and Cargo.lock versions match package.json.');
} else {
  execFileSync('cargo', ['update', '--workspace'], { stdio: 'inherit' });
  for (const crate of crates) {
    console.log(`${crate.name} ${crate.version}`);
  }
}
