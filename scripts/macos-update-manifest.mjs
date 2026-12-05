import { readFile } from 'node:fs/promises';
import { basename } from 'node:path';

const [bundle] = process.argv.slice(2);
if (!bundle || !bundle.endsWith('.app.tar.gz')) {
  throw new Error('Usage: node scripts/macos-update-manifest.mjs <path to signed .app.tar.gz>');
}
const { version } = JSON.parse(await readFile(new URL('../src-tauri/tauri.conf.json', import.meta.url), 'utf8'));
await readFile(bundle);
const signature = (await readFile(`${bundle}.sig`, 'utf8')).trim();
if (!signature) throw new Error('The updater signature is empty.');

const base = 'https://github.com/MrTalecky/AnnaCode/releases/download';
const url = `${base}/v${version}/${encodeURIComponent(basename(bundle))}`;
console.log(JSON.stringify({ version, platforms: { 'darwin-aarch64': { url, signature } } }, null, 2));
