'use strict';
// Only remove the regenerable test dependency tree, never source or Rust output.
const fs = require('node:fs');
const path = require('node:path');
const target = path.resolve(__dirname, '..', 'tests', 'node_modules');
try {
  let info;
  try { info = fs.lstatSync(target); }
  catch (error) { if (error.code !== 'ENOENT') throw error; }
  if (!info) {
    console.log('[clean] tests/node_modules is already absent');
  } else {
    if (info.isSymbolicLink() || !info.isDirectory()) {
      throw new Error('Refusing to clean a linked or non-directory tests/node_modules');
    }
    // Node removes nested symlinks themselves, not the directories they reference.
    fs.rmSync(target, { recursive: true, force: true, maxRetries: 3, retryDelay: 200 });
    console.log('[clean] Removed tests/node_modules; npm ci restores it next time');
  }
} catch (error) {
  console.error('[clean] ' + error.message);
  process.exitCode = 1;
}
