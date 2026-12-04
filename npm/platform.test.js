const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { join } = require('node:path');
const { test } = require('node:test');

const wrapper = require('./main/package.json');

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
