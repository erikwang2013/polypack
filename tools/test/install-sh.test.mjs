// scripts/install.sh regression test: checksum pass / mismatch against a local file:// mirror.
// Linux x86_64 only (the script supports Linux x86_64, macOS arm64, Windows x86_64 Git Bash);
// other hosts skip.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import crypto from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const INSTALLER = path.join(ROOT, 'scripts', 'install.sh');
const TARGET = 'x86_64-unknown-linux-gnu';
const ASSET = `polypack-${TARGET}.tar.gz`;

const supported = process.platform === 'linux' && process.arch === 'x64';

/** Build a fake release dir: tar.gz with an executable that prints `polypack <version>`. */
function makeRelease(dir, version) {
  const stage = fs.mkdtempSync(path.join(os.tmpdir(), 'polypack-install-stage-'));
  const bin = path.join(stage, `polypack-${TARGET}`);
  fs.writeFileSync(bin, `#!/bin/sh\necho "polypack ${version}"\n`, { mode: 0o755 });
  const archive = path.join(dir, ASSET);
  const tar = spawnSync('tar', ['-czf', archive, '-C', stage, `polypack-${TARGET}`]);
  assert.equal(tar.status, 0, `tar failed: ${tar.stderr}`);
  fs.rmSync(stage, { recursive: true, force: true });
  const digest = crypto.createHash('sha256').update(fs.readFileSync(archive)).digest('hex');
  fs.writeFileSync(path.join(dir, 'SHA256SUMS.txt'), `${digest}  ${ASSET}\n`);
  return digest;
}

function runInstaller(releaseDir, installDir) {
  return spawnSync('bash', [INSTALLER], {
    encoding: 'utf8',
    env: {
      ...process.env,
      POLYPACK_VERSION: 'v9.9.9',
      POLYPACK_RELEASE_BASE_URL: `file://${releaseDir}`,
      POLYPACK_INSTALL_DIR: installDir,
      HOME: path.dirname(installDir),
    },
  });
}

test('install.sh installs a verified archive from a local mirror', { skip: !supported }, () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'polypack-install-ok-'));
  try {
    const releaseDir = path.join(tmp, 'release');
    const installDir = path.join(tmp, 'bin');
    fs.mkdirSync(releaseDir);
    makeRelease(releaseDir, '9.9.9');

    const result = runInstaller(releaseDir, installDir);
    assert.equal(result.status, 0, result.stderr);
    const installed = path.join(installDir, 'polypack');
    assert.ok(fs.existsSync(installed), 'binary installed');
    const version = spawnSync(installed, ['--version'], { encoding: 'utf8' });
    assert.match(version.stdout, /polypack 9\.9\.9/);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test('install.sh aborts on a checksum mismatch and installs nothing', { skip: !supported }, () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'polypack-install-bad-'));
  try {
    const releaseDir = path.join(tmp, 'release');
    const installDir = path.join(tmp, 'bin');
    fs.mkdirSync(releaseDir);
    makeRelease(releaseDir, '9.9.9');
    fs.writeFileSync(
      path.join(releaseDir, 'SHA256SUMS.txt'),
      `${'0'.repeat(64)}  ${ASSET}\n`,
    );

    const result = runInstaller(releaseDir, installDir);
    assert.notEqual(result.status, 0, 'must fail closed');
    assert.match(result.stderr, /SHA-256 mismatch/);
    assert.ok(!fs.existsSync(path.join(installDir, 'polypack')), 'no binary installed');
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
