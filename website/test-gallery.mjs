import { scenarios } from './scenes.js';
import assert from 'node:assert/strict';
import { chromium, webkit } from 'playwright';

const url = process.argv[2] || 'http://127.0.0.1:8218/';

async function checkSceneLayout(page, width) {
  const tiles = await page.locator('.scene-nav button').evaluateAll(buttons => buttons.map(button => {
    const label = button.querySelector('span');
    const range = document.createRange();
    range.selectNodeContents(label.lastChild);
    const text = range.getBoundingClientRect();
    const icon = label.querySelector('svg').getBoundingClientRect();
    const box = button.getBoundingClientRect();
    return {
      name: label.textContent, lines: range.getClientRects().length,
      inset: Math.min((icon.width ? icon.left : text.left) - box.left, box.right - text.right),
      top: button.offsetTop, left: button.offsetLeft, right: button.offsetLeft + button.offsetWidth,
    };
  }));
  assert.ok(tiles.length);
  for (const [i, tile] of tiles.entries()) {
    const context = `${width}px / ${tile.name}`;
    assert.equal(tile.lines, 1, `${context} label wrapped`);
    assert.ok(tile.inset >= -1, `${context} icon or text escaped its button`);
    const prev = tiles[i - 1];
    if (prev && tile.left > prev.left) {
      assert.equal(tile.top, prev.top, `${context} thumbnails out of alignment`);
      assert.ok(tile.left - prev.right >= 8, `${context} buttons too close`);
    }
  }
  if (width >= 1280) assert.ok(tiles.every(tile => tile.top === tiles[0].top), `${width}px desktop row`);
}

for (const engine of [chromium, webkit]) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    page.setDefaultTimeout(10000);
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    page.on('response', r => { if (r.status() >= 400) errors.push(r.url()); });
    const button = name => page.getByRole('button', { name, exact: true });
    const viewer = page.getByRole('dialog');
    const shot = page.locator('.screen .shot');
    const decode = element => element.evaluate(img => img.decode());
    await page.goto(url, { waitUntil: 'networkidle' });

    await decode(shot);
    assert.ok((await shot.getAttribute('src')).includes('/v0149/anna-trail-light-'));
    const matchesSlide = async (target, index) => {
      const expected = '-' + scenarios[index].id + '-light-';
      await target.locator('img.shot[src*="' + expected + '"]').waitFor();
      await decode(target.locator('.shot'));
    };

    await page.evaluate(() => document.fonts.ready);
    for (const group of await page.locator('.categories button').all()) {
      await group.click();
      for (const width of [1393, 1280, 1024, 761, 760, 581, 580, 390, 360, 320, 1440]) {
        await page.setViewportSize({ width, height: 890 });
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);
        await checkSceneLayout(page, width);
      }
    }
    await page.locator('.categories button').first().click();
    console.log(engine.name(), 'all gallery labels aligned at 11 widths');
    for (const width of [1440, 390]) {
      await page.setViewportSize({ width, height: 890 });
      for (const scheme of ['Paper','Slate','Anna']) {
        await page.locator('.gallery-toolbar .scheme-switch').getByRole('button',{name:scheme}).click();
        await decode(shot);
        assert.ok((await shot.getAttribute('src')).includes('/' + scheme.toLowerCase() + '-'));
        assert.ok((await page.locator('.scene-info a').getAttribute('href')).includes('/' + scheme.toLowerCase() + '-'));
      }
      const paths = new Set();
      for (const group of await page.locator('.categories button').all()) {
        await group.click();
        for (const scene of await page.locator('.scene-nav button').all()) {
          await scene.click();
          for (const theme of ['light', 'dark']) {
            await decode(shot);
            const png = await page.locator('.scene-info a').getAttribute('href');
            assert(png.endsWith('-' + theme + '-retina.png'));
            assert((await shot.getAttribute('src')).includes(png.slice(0, -11)));
            paths.add(png);
            await page.locator('.utilities button').first().click();
          }
        }
      }
      assert.equal(paths.size, scenarios.length * 2);
      await page.locator('.screen').click();
      await viewer.waitFor();
      await decode(viewer.locator('.shot'));
      await button('Zoom in').click();
      await page.waitForFunction(() => document.querySelector('.viewport').scrollLeft > 0);
      const area = await page.locator('.viewport').boundingBox();
      const before = await page.locator('.viewport').evaluate(node => node.scrollLeft);
      await page.mouse.move(area.x + area.width / 2, area.y + area.height / 2);
      await page.mouse.down();
      await page.mouse.move(area.x + area.width / 2 - 60, area.y + area.height / 2, { steps: 4 });
      await page.mouse.up();
      assert(await page.locator('.viewport').evaluate(node => node.scrollLeft) > before);
      await button('Fit screenshot').click();
      await button('Next screenshot').click();
      await matchesSlide(viewer, 0);
      await page.keyboard.press('Escape');
      await viewer.waitFor({ state: 'detached' });
      console.log(engine.name(), width, 'gallery, themes and viewer passed');
    }
    await page.locator('.screen').scrollIntoViewIfNeeded();
    const box = await page.locator('.screen').boundingBox();
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 - 80, box.y + box.height / 2, { steps: 4 });
    await page.mouse.up();
    await matchesSlide(page.locator('.screen'), 1);
    assert.equal(await viewer.count(), 0);
    await button('Take a tour').click();
    await button('Pause tour').waitFor();
    await matchesSlide(viewer, 1);
    await page.keyboard.press('ArrowRight');
    await button('Play tour').waitFor();
    await matchesSlide(viewer, 2);
    await page.keyboard.press('Escape');
    await page.waitForFunction(() => document.activeElement.matches('.tour'));
    await page.emulateMedia({ reducedMotion: 'reduce' });
    for (const story of await page.locator('.story').all()) {
      for (const option of await story.locator('.story-tabs button').all()) {
        await option.click();
        const img = story.locator('.detail .shot');
        await decode(img);
        assert.equal(await img.evaluate(node => node.getAnimations().length), 0);
      }
      const filename = await story.locator('.detail .shot').getAttribute('src');
      await story.locator('.detail').click();
      assert.equal(await viewer.locator('.shot').getAttribute('src'), filename.replace('-preview', '-retina'));
      await button('Close viewer').click();
    }
    for (const width of [1440,390,320]) {
      await page.setViewportSize({width,height:820});
      for (const name of ['Verified','Outside scope','CI missing','Edited later']) {
        await button(name).click();
        assert.equal(await page.locator('.evidence-report small').innerText(), name);
        assert.ok(await page.locator('#task-check').evaluate(node => node.scrollWidth <= node.clientWidth+1));
      }
    }
    assert.deepEqual(errors, []);
    console.log(engine.name(), 'tour, keyboard, reduced motion and details passed');
  } finally { await browser.close(); }
}
