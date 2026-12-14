import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import assert from 'node:assert/strict';

export function inspectCatalog(directory) {
  const root = fs.realpathSync(directory);
  function filesAt(location, ancestors = []) {
    const resolved = fs.realpathSync(location);
    assert(resolved === root || resolved.startsWith(root + path.sep), `Path escapes catalog: ${location}`);
    assert(!ancestors.includes(resolved), `Link cycle: ${location}`);
    if (fs.statSync(location).isDirectory()) {
      return fs.readdirSync(location).sort().flatMap(name => filesAt(path.join(location, name), [...ancestors, resolved]));
    }
    assert(fs.statSync(location).isFile(), `Not a regular file: ${location}`);
    return [location];
  }
  const files = filesAt(root);
  const hash = crypto.createHash('sha256');
  for (const file of files) {
    const bytes = fs.readFileSync(file);
    hash.update(path.relative(root, file) + '\0' + bytes.length + '\0');
    hash.update(bytes);
  }
  const names = fs.readdirSync(root).filter(name => fs.existsSync(path.join(root, name, 'SKILL.md'))).sort();
  return { names, skillCount: names.length, files: files.length,
    companionFiles: files.filter(file => path.basename(file) !== 'SKILL.md').length,
    sha256: hash.digest('hex') };
}
