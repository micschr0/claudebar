const assert = require('node:assert/strict');
const { spawn } = require('node:child_process');
const { createHash } = require('node:crypto');
const { once } = require('node:events');
const { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } = require('node:fs');
const { createServer } = require('node:http');
const { tmpdir } = require('node:os');
const { join } = require('node:path');
const { test } = require('node:test');

const platforms = ['darwin-x64', 'darwin-arm64', 'linux-x64-musl', 'linux-arm64-musl'];
const wrapper = '@micschr0/claudebar';
const first = `${wrapper}-${platforms[0]}`;
const second = `${wrapper}-${platforms[1]}`;
const version = '2026.11.29-beta.2';
const wrongIntegrity = `sha512-${createHash('sha512').update('different artifact').digest('base64')}`;

async function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'npm-release-test-'));
  const packages = join(dir, 'npm-publish');
  mkdirSync(packages);
  for (const platform of [...platforms, 'main']) {
    const source = platform === 'main' ? 'main' : `platforms/${platform}`;
    const destination = join(packages, platform);
    cpSync(join(__dirname, source), destination, { recursive: true });
    const manifest = join(destination, 'package.json');
    writeFileSync(manifest, readFileSync(manifest, 'utf8').replaceAll('0.0.0', version));
    if (platform !== 'main') {
      writeFileSync(join(destination, 'claudebar'), `fixture: ${platform}\n`, { mode: 0o755 });
    }
  }

  const registry = new Map();
  const uploads = [];
  const faults = {};
  // Reads a registry answers 404 for after accepting a write, as npm does while
  // the publish is still being processed.
  const lag = new Map();
  const server = createServer(async (req, res) => {
    const name = decodeURIComponent(new URL(req.url, 'http://localhost').pathname.slice(1));
    const reply = (status, data) => res.writeHead(status, { 'Content-Type': 'application/json' })
      .end(JSON.stringify(data));
    const current = registry.get(name);
    if (req.method === 'GET' && lag.get(name)) {
      lag.set(name, lag.get(name) - 1);
      return reply(404, { error: 'Not found' });
    }
    if (req.method === 'GET') {
      const status = faults.read?.(name);
      if (status) return reply(status, { error: 'mock read failure' });
      if (name.includes('/-/')) {
        const [packageName, filename] = name.split('/-/');
        const attachment = registry.get(packageName)?._attachments?.[filename];
        if (attachment) return res.writeHead(200, { 'Content-Type': 'application/octet-stream' })
          .end(Buffer.from(attachment.data, 'base64'));
      }
      if (!current) return reply(404, { error: 'Not found' });
      // npm's abbreviated packuments omit libc, even when the tarball has it.
      const versions = Object.fromEntries(Object.entries(current.versions).map(([version, manifest]) => {
        const { libc, ...abbreviated } = manifest;
        return [version, abbreviated];
      }));
      return reply(200, { name, versions, 'dist-tags': current['dist-tags'] });
    }
    if (req.method !== 'PUT' || req.headers.authorization !== 'Bearer mock-token') {
      return reply(401, { error: 'unauthorized' });
    }
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const { versions, 'dist-tags': tags, _attachments: attachments } = JSON.parse(Buffer.concat(chunks));
    const [target] = Object.keys(versions);
    const [attachment] = Object.values(attachments);
    const integrity = `sha512-${createHash('sha512').update(Buffer.from(attachment.data, 'base64')).digest('base64')}`;
    if (integrity !== versions[target].dist.integrity) return reply(400, { error: 'bad integrity' });
    uploads.push(name);
    const status = faults.write?.(name);
    if (status && status !== 409) return reply(status, { error: 'mock write failure' });
    if (current?.versions[target]) return reply(409, { error: 'duplicate version' });
    const packument = current ?? { name, versions: {}, 'dist-tags': {} };
    for (const [filename, file] of Object.entries(attachments)) {
      versions[target].dist.tarball = `${url}/${name}/-/${filename}`;
      packument._attachments ??= {};
      packument._attachments[filename] = file;
    }
    if (faults.raceMismatch === name) versions[target].dist.integrity = wrongIntegrity;
    Object.assign(packument.versions, versions);
    Object.assign(packument['dist-tags'], tags);
    registry.set(name, packument);
    const pending = faults.lagAfterWrite?.(name);
    if (pending) lag.set(name, pending);
    return reply(status ?? 201, {});
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => {
    server.close();
    rmSync(dir, { recursive: true, force: true });
  });
  const host = `127.0.0.1:${server.address().port}`;
  const url = `http://${host}`;
  const userconfig = join(dir, '.npmrc');
  writeFileSync(userconfig, `//${host}/:_authToken=\${NODE_AUTH_TOKEN}\n`);
  const env = {
    PATH: process.env.PATH,
    HOME: dir,
    TMPDIR: dir,
    npm_config_cache: join(dir, 'cache'),
    npm_config_userconfig: userconfig,
    npm_config_globalconfig: join(dir, 'unused-global-npmrc'),
    npm_config_registry: url,
    npm_config_fetch_retries: '0',
    NODE_AUTH_TOKEN: 'mock-token',
  };
  async function run(command, args) {
    const child = spawn(command, args, {
      cwd: dir,
      env,
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let output = '';
    child.stdout.on('data', chunk => { output += chunk; });
    child.stderr.on('data', chunk => { output += chunk; });
    const [code] = await once(child, 'close');
    return { code, output };
  }
  const publish = () => run(process.execPath, [join(__dirname, 'publish.js'), packages, 'beta', url]);
  // Match the old workflow's directory-based publish for pre-fix artifacts.
  const legacyPublish = () => run('npm', ['publish', join(packages, platforms[0]), '--access', 'public', '--tag', 'beta']);
  return { publish, legacyPublish, registry, uploads, faults, lag, run, packages, url };
}

test('resumes after a failed platform upload, then skips a complete release', async t => {
  const { publish, registry, uploads, faults } = await fixture(t);
  faults.write = name => name === second ? 503 : undefined;
  const interrupted = await publish();
  assert.notEqual(interrupted.code, 0, interrupted.output);
  assert.match(interrupted.output, /503/);
  assert.deepEqual([...registry.keys()], [first]);
  faults.write = undefined;

  const resumed = await publish();
  assert.equal(resumed.code, 0, resumed.output);
  assert.deepEqual([...registry.keys()], [
    `${wrapper}-darwin-x64`, `${wrapper}-darwin-arm64`, `${wrapper}-linux-x64`, `${wrapper}-linux-arm64`, wrapper,
  ]);
  assert.equal(registry.get(wrapper)['dist-tags'].beta, version);
  assert.equal(uploads.filter(name => name === first).length, 1);
  uploads.length = 0;
  const complete = await publish();
  assert.equal(complete.code, 0, complete.output);
  assert.deepEqual(uploads, []);
});

test('version becomes visible only after n attempts', async t => {
  const { publish, registry, faults, lag } = await fixture(t);
  faults.lagAfterWrite = name => name === first ? 2 : 0;
  const result = await publish();
  assert.equal(result.code, 0, result.output);
  assert.ok(registry.get(wrapper).versions[version]);
  // Zero left means both lagging reads were served, so the check retried them.
  assert.equal(lag.get(first), 0);
});

test('aborts after five visibility checks and does not publish the wrapper', async t => {
  const { publish, registry, faults, lag } = await fixture(t);
  faults.lagAfterWrite = name => name === first ? 99 : 0;
  const result = await publish();
  assert.notEqual(result.code, 0, result.output);
  assert.match(result.output, /not yet visible after publishing/);
  assert.equal(registry.get(wrapper)?.versions[version], undefined);
  assert.equal(lag.get(first), 99 - 5);
});

test('stops at a conflicting exact version and does not publish the wrapper', async t => {
  const { publish, registry, uploads } = await fixture(t);
  registry.set(first, { name: first, versions: { [version]: { dist: { integrity: wrongIntegrity } } }, 'dist-tags': {} });
  const result = await publish();
  assert.notEqual(result.code, 0, result.output);
  assert.match(result.output, /integrity mismatch/);
  assert.deepEqual(uploads, []);
});

test('resumes a platform tarball uploaded by the previous workflow', async t => {
  const { legacyPublish, publish, registry, uploads } = await fixture(t);
  const legacy = await legacyPublish();
  assert.equal(legacy.code, 0, legacy.output);
  const resumed = await publish();
  assert.equal(resumed.code, 0, resumed.output);
  assert.ok(registry.get(wrapper).versions[version]);
  assert.equal(uploads.filter(name => name === first).length, 1);
});

for (const status of [401, 404, 503]) {
  test(`treats a registry ${status} as a lookup failure, not a missing version`, async t => {
    const { publish, uploads, faults } = await fixture(t);
    faults.read = () => status;
    const result = await publish();
    assert.notEqual(result.code, 0, result.output);
    assert.match(result.output, new RegExp(`lookup.*${status}`));
    assert.deepEqual(uploads, []);
  });
}

test('accepts a failed upload only when the exact tarball is now published', async t => {
  const { publish, registry, faults } = await fixture(t);
  faults.write = name => name === first ? 409 : undefined;
  const result = await publish();
  assert.equal(result.code, 0, result.output);
  assert.ok(registry.get(wrapper).versions[version]);
});

test('rejects a conflicting artifact from a racing publisher', async t => {
  const { publish, registry, faults } = await fixture(t);
  faults.write = name => name === first ? 409 : undefined;
  faults.raceMismatch = first;
  const result = await publish();
  assert.notEqual(result.code, 0, result.output);
  assert.match(result.output, /integrity mismatch/);
  assert.equal(registry.has(wrapper), false);
});

test('backfills an older version without moving a newer channel tag', async t => {
  const { publish, registry } = await fixture(t);
  const newer = '2026.11.29-beta.10';
  registry.set(wrapper, { name: wrapper, versions: { [newer]: {} }, 'dist-tags': { beta: newer } });
  const result = await publish();
  assert.equal(result.code, 0, result.output);
  assert.ok(registry.get(wrapper).versions[version]);
  assert.equal(registry.get(wrapper)['dist-tags'].beta, newer);
});

test('pnpm installs and runs the Linux binary using abbreviated registry metadata', {
  skip: process.platform !== 'linux' || process.arch !== 'x64'
    || !process.report.getReport().header.glibcVersionRuntime,
}, async t => {
  const { publish, run, packages, url } = await fixture(t);
  writeFileSync(join(packages, 'linux-x64-musl', 'claudebar'),
    '#!/bin/sh\nprintf "claudebar fixture 42\\n"\n', { mode: 0o755 });
  const published = await publish();
  assert.equal(published.code, 0, published.output);
  const installed = await run('pnpm', ['add', '--registry', url, '--ignore-scripts', '--save-exact', `${wrapper}@${version}`]);
  assert.equal(installed.code, 0, installed.output);
  const result = await run(join(packages, '..', 'node_modules/.bin/claudebar'), ['--version']);
  assert.equal(result.code, 0, result.output);
  assert.equal(result.output.trim(), 'claudebar fixture 42');
});
