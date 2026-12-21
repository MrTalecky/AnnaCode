// Run against the checkout or the scripts directory inside a built .app.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { chromium } from 'playwright';

const scripts = resolve(process.argv[2] || 'scripts');
const root = mkdtempSync(join(tmpdir(), 'anna-builder-'));
const build = (...args) => execFileSync('/bin/sh', [join(scripts, 'web-artifact.sh'), ...args], {
  env: { ...process.env, TMPDIR: root }, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit']
}).trim();
let browser;
try {
  const project = build('init', 'chat-app');
  const app = join(project, 'src/App.tsx');
  const validate = () => execFileSync(process.execPath, [join(scripts, 'validate-web-artifact.cjs'), project]);
  writeFileSync(app, `import { useState } from 'react';
    import { Button } from '@/components/ui/button';
    export default function App() {
      const [n,set] = useState(0);
      return <Button className="p-8" onClick={() => set(n+1)}>Count {n}</Button>
    }`);
  validate();
  const file = build('bundle', project);
  assert.equal(file, join(project, 'bundle.html'));
  const published = readFileSync(file, 'utf8');
  assert.ok(Buffer.byteLength(published) < 1024 * 1024);
  browser = await chromium.launch();
  const page = await browser.newPage({ offline: true });
  await page.goto(pathToFileURL(file).href);
  await page.getByRole('button', { name: 'Count 0' }).click({timeout: 5000});
  assert.equal(await page.locator('button').innerText(), 'Count 1');
  assert.equal(await page.locator('button').evaluate(el => getComputedStyle(el).paddingTop), '32px');
  writeFileSync(app, 'export default function App() { return <');
  assert.throws(validate, /expected|Expression|identifier/i);
  assert.throws(() => build('bundle', project));
  assert.equal(readFileSync(file, 'utf8'), published);
  console.log('PASS offline interaction, CSS, validation and failed rebuild rollback');
} finally {
  await browser?.close();
  rmSync(root, { recursive: true, force: true });
}
