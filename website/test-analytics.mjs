import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { chromium } from 'playwright';

const source = await readFile(new URL('./analytics.js', import.meta.url), 'utf8');
const browser = await chromium.launch();
const collector = 'https://collector.example/ingest';
try {
  for (const mode of ['normal', 'dnt', 'gpc', 'blocked-storage', 'unconfigured', 'automation']) {
    const context = await browser.newContext();
    const page = await context.newPage();
    const sent = [];
    await context.addInitScript(mode => {
      Object.defineProperty(navigator, 'webdriver', { get: () => mode === 'automation' });
      Object.defineProperty(navigator, 'doNotTrack', { get: () => mode === 'dnt' ? '1' : null });
      Object.defineProperty(navigator, 'globalPrivacyControl', { get: () => mode === 'gpc' });
      if (mode === 'blocked-storage') Storage.prototype.setItem = () => { throw new Error('Storage blocked'); };
    }, mode);
    await context.route('https://annacode.dev/**', async route => {
      const url = new URL(route.request().url());
      let body, contentType;
      if (url.pathname === '/analytics.js') { body = source; contentType = 'text/javascript'; }
      else if (url.pathname === '/analytics-config.js') {
        body = 'export const analyticsConfig = ' + JSON.stringify(mode === 'unconfigured' ? {} : { endpoint: collector, publicKey: 'public-test-key' });
        contentType = 'text/javascript';
      } else {
        body = '<footer><a href="/privacy/">Privacy</a></footer><a target="_blank" id="download" href="https://github.com/MrTalecky/AnnaCode/releases/download/v0.1.7/AnnaCode_0.1.7_arm64-local.dmg">Download</a><script type="module" src="/analytics.js"></script>';
        contentType = 'text/html';
      }
      await route.fulfill({ contentType, body });
    });
    await context.route('https://github.com/**', route => route.fulfill({ body: 'Example download' }));
    await context.route(collector, async route => {
      if (route.request().method() === 'POST') sent.push(route.request().postDataJSON());
      await route.fulfill({ status: 204, headers: {
        'Access-Control-Allow-Origin': 'https://annacode.dev',
        'Access-Control-Allow-Headers': 'authorization, apikey, content-type',
      } });
    });
    await page.goto('https://annacode.dev/download/?private=excluded');
    await page.waitForLoadState('networkidle');
    if (mode === 'normal') {
      assert.equal(sent.length, 1);
      assert.equal(sent[0].event, 'page_view');
      assert.equal(sent[0].page, '/download/');
      assert.deepEqual(Object.keys(sent[0]).sort(), ['event', 'event_id', 'installation', 'page', 'source']);
      const installation = sent[0].installation;
      const other = await context.newPage();
      await other.goto('https://annacode.dev/?other=tab');
      await other.waitForLoadState('networkidle');
      assert.equal(sent.length, 2);
      await page.locator('#download').click();
      await page.waitForTimeout(100);
      assert.equal(sent.length, 3);
      assert.equal(sent[2].event, 'download_click');
      assert.equal(sent[2].installation, installation);
      await page.getByRole('button', { name: 'Anonymous statistics on', exact: true }).click();
      await other.getByRole('button', { name: 'Anonymous statistics off', exact: true }).waitFor();
      await other.locator('#download').click();
      await page.reload();
      await page.waitForLoadState('networkidle');
      assert.equal(sent.length, 3);
      await page.getByRole('button', { name: 'Anonymous statistics off', exact: true }).click();
      await page.reload();
      await page.waitForLoadState('networkidle');
      assert.equal(sent.length, 4);
      assert.equal(sent[3].installation, installation);
    } else assert.equal(sent.length, 0, mode);
    await context.close();
    console.log(mode + ': passed');
  }
} finally { await browser.close(); }
