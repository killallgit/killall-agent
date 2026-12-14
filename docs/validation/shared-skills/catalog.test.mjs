import { test } from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { inspectCatalog } from './catalog.mjs';

function fixture(t) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'skills-catalog-'));
  t.after(() => fs.rmSync(root, { recursive: true, force: true }));
  fs.mkdirSync(path.join(root, 'example', 'references'), { recursive: true });
  fs.writeFileSync(path.join(root, 'example', 'SKILL.md'), 'instructions');
  return root;
}

test('hash changes when a companion file changes', t => {
  const root = fixture(t);
  const reference = path.join(root, 'example', 'references', 'guide.md');
  fs.writeFileSync(reference, 'first');
  const before = inspectCatalog(root);
  fs.writeFileSync(reference, 'second');
  const after = inspectCatalog(root);
  assert.notEqual(before.sha256, after.sha256);
  assert.deepEqual(before.names, ['example']);
  assert.equal(before.companionFiles, 1);
});

test('rejects a link that escapes the mounted catalog', t => {
  const root = fixture(t);
  fs.symlinkSync('/etc/hosts', path.join(root, 'example', 'outside'));
  assert.throws(() => inspectCatalog(root), /escapes catalog/);
});

test('hash is stable across repeated reads', t => {
  const root = fixture(t);
  assert.deepEqual(inspectCatalog(root), inspectCatalog(root));
});
