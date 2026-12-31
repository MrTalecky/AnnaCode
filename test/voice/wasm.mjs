// Run the unmodified upstream demo from a pinned, local checkout with all network requests intercepted.
import { chromium, webkit } from 'playwright';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs/promises';
import assert from 'node:assert/strict';
import path from 'node:path';

const root = process.env.VOICE_DATA;
const upstream = path.join(root, 'tinyasr');
assert.equal(execFileSync('git', ['-C', upstream, 'rev-parse', 'HEAD'], {encoding:'utf8'}).trim(),
  'c2e03f26442ab2e4b9e14c3919a85eede2f86d84');
const rows = JSON.parse(await fs.readFile(path.join(root, 'data/corpus.json')));
for (const engine of [chromium, webkit]) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({serviceWorkers:'block'});
    const blocked = [];
    await page.route(/^https?:/, route => {
      const url = new URL(route.request().url());
      if (url.origin !== 'https://voice.test' || route.request().method() !== 'GET' ||
          !/^\/(web|models)\/[\w.-]+$/.test(url.pathname)) {
        blocked.push(url.hostname);
        return route.abort();
      }
      return route.fulfill({path:path.join(upstream,url.pathname)});
    });
    await page.goto('https://voice.test/web/index.html');
    for (const group of ['ru','en']) {
      const row = rows.find(r => r.group === group);
      const buffer = execFileSync('ffmpeg',['-v','error','-f','f32le','-ar','16000','-ac','1',
        '-i',path.join(root,'data',row.id+'.pcm'),'-f','wav','-'], {maxBuffer:4000000});
      await page.waitForSelector('#file:enabled',{state:'attached'});
      await page.selectOption('#model','0');
      await page.selectOption('#lang',group);
      await page.setInputFiles('#file',{name:'sample.wav',mimeType:'audio/wav',buffer});
      await page.waitForSelector('#out .w');
      await page.waitForSelector('#file:enabled',{state:'attached'});
      const result = await page.innerText('#out');
      const words = new Set(result.toLowerCase().match(/\p{L}+/gu));
      const matches = row.reference.toLowerCase().match(/\p{L}+/gu).filter(w => words.has(w));
      assert.ok(matches.length >= 2, result);
      console.log(engine.name(),row.id,matches.length,'matching words');
      await page.click('#clear');
    }
    assert.deepEqual(blocked,[]);
  } finally { await browser.close(); }
}
