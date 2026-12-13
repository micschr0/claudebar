const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');

const wrapper = require('./main/package.json');

test('all npm packages include the third-party notices', () => {
  const platforms = ['darwin-arm64', 'darwin-x64', 'linux-arm64-musl', 'linux-x64-musl'];
  assert.ok(wrapper.files.includes('THIRD_PARTY_NOTICES.txt'));
  for (const platform of platforms) {
    const manifest = require(`./platforms/${platform}/package.json`);
    assert.ok(manifest.files.includes('THIRD_PARTY_NOTICES.txt'), manifest.name);
  }
});

for (const arch of ['x64', 'arm64']) {
  test(`Linux ${arch} package supports both glibc and musl`, () => {
    const manifest = JSON.parse(readFileSync(join(__dirname, `platforms/linux-${arch}-musl/package.json`)));
    assert.equal(manifest.name, `@micschr0/claudebar-linux-${arch}`);
    assert.deepEqual(manifest.os, ['linux']);
    assert.deepEqual(manifest.cpu, [arch]);
    assert.equal(manifest.libc, undefined);
    assert.equal(wrapper.optionalDependencies[manifest.name], wrapper.version);
  });
}
