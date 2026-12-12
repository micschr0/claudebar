const { spawnSync } = require('node:child_process');
const { createHash } = require('node:crypto');
const { mkdtempSync, readFileSync, rmSync } = require('node:fs');
const { tmpdir } = require('node:os');
const { join, resolve } = require('node:path');

const [packages, channel, registry] = process.argv.slice(2);
const platforms = ['darwin-x64', 'darwin-arm64', 'linux-x64-musl', 'linux-arm64-musl'];

function isRecord(value) {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

async function lookup(name) {
  // These are public packages. Keep metadata reads independent of npm publish credentials.
  const response = await fetch(new URL(encodeURIComponent(name), `${registry}/`), {
    // npm may block the event loop long enough for an idle pooled socket to expire.
    headers: { accept: 'application/vnd.npm.install-v1+json', connection: 'close' },
    cache: 'no-store',
    redirect: 'error',
    signal: AbortSignal.timeout(30_000),
  }).catch(error => {
    throw new Error(`Registry lookup for ${name} failed: ${error.message}`, { cause: error });
  });
  const packument = await response.json().catch(() => null);
  if (response.status === 404 && packument?.error === 'Not found') return null;
  if (!response.ok || packument?.name !== name
      || !isRecord(packument.versions) || !isRecord(packument['dist-tags'])) {
    throw new Error(`Registry lookup for ${name} failed or returned invalid metadata (HTTP ${response.status})`);
  }
  return packument;
}

function verified(packument, name, version, integrity) {
  if (!packument || !Object.hasOwn(packument.versions, version)) return false;
  if (packument.versions[version]?.dist?.integrity !== integrity) {
    throw new Error(`Tarball integrity mismatch for ${name}@${version}`);
  }
  return true;
}

function versionParts(version) {
  // Release tags use YYYY.M.D[-beta.N]; stable sorts after the same day's betas.
  const match = /^(\d+)\.(\d+)\.(\d+)(?:-beta\.(\d+))?$/.exec(version);
  if (!match) throw new Error(`Cannot compare npm release version ${version}`);
  const [, year, month, day, beta] = match;
  return [BigInt(year), BigInt(month), BigInt(day), beta ? 0n : 1n, BigInt(beta ?? 0)];
}

function publishTag(current, version) {
  if (current === undefined) return channel;
  const existing = versionParts(current);
  const intended = versionParts(version);
  const difference = existing.findIndex((part, index) => part !== intended[index]);
  // A per-version tag lets npm publish the backfill without changing the channel.
  return difference !== -1 && existing[difference] > intended[difference] ? `archive-${version}` : channel;
}

// npm can answer 404 for a few seconds after a publish it already accepted.
async function visible(name, version, integrity) {
  for (let attempt = 0; attempt < 5; attempt++) {
    if (attempt) await new Promise(resolve => setTimeout(resolve, 1000 * 2 ** (attempt - 1)));
    if (verified(await lookup(name), name, version, integrity)) return true;
  }
  return false;
}

async function publish(directory, destination) {
  const { name, version } = JSON.parse(readFileSync(join(directory, 'package.json'), 'utf8'));
  const packed = spawnSync('npm', ['pack', directory, '--json', '--ignore-scripts', '--pack-destination', destination], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'inherit'],
  });
  if (packed.status !== 0) throw new Error(`Could not pack ${name}@${version}`, { cause: packed.error });
  const [{ filename }] = JSON.parse(packed.stdout);
  const tarball = join(destination, filename);
  const integrity = `sha512-${createHash('sha512').update(readFileSync(tarball)).digest('base64')}`;

  const current = await lookup(name);
  if (verified(current, name, version, integrity)) {
    console.log(`Verified existing ${name}@${version}`);
    return;
  }

  const tag = publishTag(current?.['dist-tags'][channel], version);
  const result = spawnSync('npm', ['publish', tarball, '--registry', registry, '--access', 'public', '--tag', tag], {
    stdio: ['ignore', 'inherit', 'inherit'],
  });
  // A failed publish may have reached npm, or another run may have won the race.
  if (!await visible(name, version, integrity)) {
    const outcome = result.status === 0 ? 'not yet visible after publishing' : 'publish failed';
    throw new Error(`${name}@${version}: ${outcome}; exact artifact unavailable`, { cause: result.error });
  }
  if (result.status !== 0) console.log(`Verified ${name}@${version} after a publish error`);
}

async function main() {
  const destination = mkdtempSync(join(tmpdir(), 'claudebar-npm-'));
  try {
    for (const platform of platforms) {
      await publish(resolve(packages, platform), destination);
    }
    await publish(resolve(packages, 'main'), destination);
  } finally {
    rmSync(destination, { recursive: true, force: true });
  }
}

main().catch(error => {
  console.error(error);
  process.exitCode = 1;
});
