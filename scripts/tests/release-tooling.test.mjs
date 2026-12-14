import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import test from 'node:test';
import Bumper from '@release-it/bumper';

const requireBumper = createRequire(import.meta.resolve('@release-it/bumper'));
const { load } = requireBumper('cheerio');

test('bumper reads and updates only the configured Cargo package version', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'killall-agent-bumper-'));
  try {
    const file = join(directory, 'Cargo.toml');
    const original = '# release fixture\n[package]\nname = "fixture"\nversion = "1.2.3"\n';
    await writeFile(file, original);
    const target = { file, path: 'package.version' };
    const bumper = new Bumper({
      namespace: 'bumper',
      options: { bumper: { in: target, out: target } },
      container: {
        config: { isDryRun: false, getContext: () => ({ latestVersion: '1.2.3' }) },
        log: { exec() {} }
      }
    });

    assert.equal(await bumper.getLatestVersion(), '1.2.3');
    await bumper.bump('1.2.4');
    assert.equal(await readFile(file, 'utf8'), original.replace('1.2.3', '1.2.4'));
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test('bumper selector dependencies retain attribute, traversal and positional matching', () => {
  const $ = load('<releases><release version="1.2.3">old</release><release version="1.2.4">new</release></releases>', { xmlMode: true });

  assert.equal($('releases > release[version="1.2.4"]:not(:first-child)').text(), 'new');
  assert.equal($('release:first').attr('version'), '1.2.3');
  assert.equal($('release').filter(':last').text(), 'new');
});
