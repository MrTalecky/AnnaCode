import assert from 'node:assert/strict';

export async function openLibrary(page, name) {
  await page.getByRole('button', { name: 'Your library', exact: true }).click();
  const tabs = page.getByRole('navigation', { name: 'Library', exact: true });
  await tabs.locator('[aria-current=page]').filter({hasText:'Recents'}).waitFor();
  assert.deepEqual(await tabs.getByRole('button').allTextContents(), ['Recents', 'Projects', 'Artifacts']);
  assert.equal(await page.locator('[role="menu"]:visible').count(), 0);
  if (name === 'Design') await page.getByRole('main').getByRole('button', { name, exact: true }).click();
  else if (name !== 'Recents') await tabs.getByRole('button', { name, exact: true }).click();
}

export async function checkChatSidebar(page, engine) {
  await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
    const titles = ['Руины древнего города в горах', 'Обсуждение дизайна главной страницы', 'Captive-портал Wi-Fi на Mac'];
    const chats = Array.from({length: 21}, (_, i) => ({
      id: (100 + i).toString(16).padStart(32, '0'), mode: 'chat', greeting: 0,
      title: titles[i] ?? 'Рабочая встреча ' + i,
      entries: [
        {id: 'request', kind: 'user', text: 'Как устроен античный театр?'},
        {id: 'answer', kind: 'agent', complete: true, text:
          'В античном театре зрители сидели полукругом. Ряды поднимались по склону, чтобы с верхних мест тоже было видно площадку.\n\n' +
          '- **Орхестра** — площадка для хора.\n- **Скена** — постройка за сценой.'},
      ],
      updatedAt: Date.now() - i * 3600000, prompt: '', folder: null, preset: 'custom',
      connection: state.chats[0].connection,
    }));
    state.active = chats[0].id;
    state.chats.push(...chats);
    localStorage.setItem('agent-harness/projects/activity/v1', JSON.stringify({'/tmp/example': {pinned: true, name: 'dashboard'}}));
    sessionStorage.setItem('fixture/workbench-restore', JSON.stringify(state));
  });
  await page.reload();
  const rail = page.locator('#workspace-sidebar');
  const menu = page.locator('.rail-flyout').first();
  const button = name => rail.getByRole('button', { name, exact: true });
  const snap = async name => {
    if (process.env.ANNACODE_QA_SCREENSHOTS) await page.screenshot({
      path: process.env.ANNACODE_QA_SCREENSHOTS + '/' + engine + '-' + name + '.png',
      clip: { x: 0, y: 0, width: name === 'compact' ? 252 : 480, height: 850 },
    });
  };
  await button('Show more').waitFor();
  assert.equal(await page.locator('.toolbar-navigation').getByText('AnnaCode', { exact: true }).count(), 0);
  const modes = page.getByRole('group', {name:'Workspace mode'});
  assert.equal(await modes.getByRole('button').count(), 2);
  assert.equal(await modes.innerText(), '');
  assert.equal(await modes.getByRole('button', {name:'Chat mode'}).getAttribute('aria-pressed'), 'true');
  const recents = rail.getByRole('group', {name:'Recents'});
  assert.equal(await recents.locator('.chat-row').count(), 3);
  const capture = async name => {
    if (!process.env.ANNACODE_QA_SCREENSHOTS) return;
    await page.waitForTimeout(300);
    await page.screenshot({path: process.env.ANNACODE_QA_SCREENSHOTS + '/' + engine + '-' + name + '.png'});
  };
  const font = locator => locator.first().evaluate(el => {
    const {fontSize, fontWeight, lineHeight} = getComputedStyle(el);
    return [parseFloat(fontSize), Number(fontWeight), parseFloat(lineHeight)];
  });
  const checkLabel = async locator => assert.deepEqual((await font(locator)).slice(0, 2), [13, 400]);
  for (const item of [button('New chat'), recents.locator('.chat-item-text strong')]) {
    assert.deepEqual((await font(item)).slice(0, 2), [14, 400]);
  }
  for (const selector of ['.message.agent .assistant-markdown p', '.user-markdown p']) {
    const [size, weight, leading] = await font(page.locator(selector));
    assert.deepEqual([size, weight], [15, 400]);
    assert.ok(leading >= 21.9 && leading <= 22.1, String(leading));
  }
  await capture('transcript');
  await snap('compact');
  const account = rail.locator('.sidebar-account-trigger');
  await account.click();
  const settings = page.getByRole('menuitem', {name:'Settings', exact:true});
  await checkLabel(settings);
  const accountMenu = page.getByRole('menu').filter({has:settings});
  assert.equal((await accountMenu.boundingBox()).width, 250);
  assert.equal((await settings.locator('svg').boundingBox()).width, 16);
  await capture('account');
  await settings.click();
  const dialog = page.getByRole('dialog',{name:'Settings'});
  await dialog.getByRole('button',{name:'Profile',exact:true}).click();
  await checkLabel(dialog.locator('.settings-nav-label'));
  await checkLabel(dialog.getByLabel('Display name'));
  assert.deepEqual((await font(dialog.getByRole('heading',{name:'Profile'}))).slice(0, 2), [14, 500]);
  await capture('profile');
  await dialog.getByRole('button',{name:'Appearance',exact:true}).click();
  await checkLabel(dialog.locator('.setting-row strong'));
  await capture('appearance');
  await dialog.getByRole('combobox',{name:'Text size', exact:true}).click();
  await checkLabel(page.getByRole('option'));
  await page.getByRole('option', {name:'Large',exact:true}).click();
  assert.ok((await font(dialog.locator('.settings-nav-label')))[0] > 13);
  await dialog.getByRole('combobox',{name:'Text size', exact:true}).click();
  await page.getByRole('option',{name:'Compact (default)',exact:true}).click();
  await page.getByRole('listbox').waitFor({state:'hidden'});
  await dialog.getByRole('button',{name:'Close dialog'}).click();
  await page.locator('.workspace-settings').waitFor({state:'detached'});
  await button('Show more').click();
  assert.equal(await recents.locator('.chat-row').count(), 21);
  await rail.locator('.chat-list[data-fade]').waitFor();
  for (const [label, name] of [['Create','create'], ['Filter chats','filter'], ['Manage project dashboard','project']]) {
    const trigger = button(label);
    await trigger.click();
    await menu.waitFor();
    await checkLabel(menu.locator('.chat-context-item'));
    await snap(name);
    const box = await menu.boundingBox();
    assert.ok(box.x >= (await rail.boundingBox()).width && box.y + box.height <= 850, name);
    if (name === 'create') {
      const labels = ['Doc', 'Slides', 'Sheet', 'Design', 'Project'];
      assert.deepEqual(await menu.getByRole('menuitem').allTextContents(), labels);
      const artwork = new Set();
      for (const title of labels) {
        const item = menu.getByRole('menuitem', {name:title, exact:true});
        await item.hover();
        const card = menu.locator(`.create-preview[data-kind="${title}"]`);
        await card.waitFor();
        const rect = await card.boundingBox();
        assert.ok(rect.x > box.x + box.width && rect.x + rect.width <= page.viewportSize().width);
        assert.equal(await menu.locator('.create-preview:visible').count(), 1);
        assert.ok((await card.locator('.create-caption').textContent()).trim());
        const image = await card.locator('.create-art').evaluate(async node => {
          const image = new Image();
          image.src = getComputedStyle(node).backgroundImage.slice(5, -2);
          await image.decode();
          return image.src;
        });
        artwork.add(image);
      }
      assert.equal(artwork.size, labels.length);
      await page.keyboard.press('ArrowUp');
      await menu.locator('.create-preview[data-kind=Design]').waitFor();
      await page.setViewportSize({width:640,height:480});
      await menu.locator('.create-preview').waitFor({state:'hidden'});
      assert.equal(await menu.getByRole('menuitem').count(), labels.length);
      await page.setViewportSize({width:1200,height:850});
    }
    if (name === 'filter') assert.equal(await menu.getByRole('menuitemradio', {checked:true}).count(), 3);
    await page.keyboard.press('Escape');
    await menu.waitFor({state:'hidden'});
  }
  const last = recents.locator('.chat-row').last();
  await last.hover();
  await last.locator('.chat-more').click();
  await menu.waitFor();
  assert.ok((await menu.boundingBox()).y + (await menu.boundingBox()).height <= 850);
  await page.keyboard.press('r');
  const rename = rail.getByRole('textbox',{name:'Rename conversation'});
  await rename.fill('Renamed from sidebar');
  await rename.press('Enter');
  await button('Renamed from sidebar').click();
  await button('Show less').click();
  assert.equal(await recents.locator('.chat-row').count(), 3);
  await button('Renamed from sidebar').waitFor();
  await page.evaluate(() => document.documentElement.dataset.theme = 'dark');
  await button('Create').press('Enter');
  await menu.waitFor();
  const darkBackground = await rail.locator('[data-current]').evaluate(row => {
    const canvas = document.createElement('canvas').getContext('2d');
    canvas.fillStyle = getComputedStyle(row).backgroundColor;
    canvas.fillRect(0, 0, 1, 1);
    return canvas.getImageData(0, 0, 1, 1).data[0];
  });
  assert.ok(darkBackground < 110, 'Selected chat background follows the dark scheme immediately');
  await snap('dark');
  await page.getByRole('menuitem', {name:'Slides', exact:true}).click();
  await page.waitForFunction(() => {
    const state = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
    const chat = state.chats.find(item => item.id === state.active);
    return chat.output === 'artifact' && chat.prompt.startsWith('Create a PPTX');
  });
  await menu.waitFor({state:'hidden'});
  await page.waitForFunction(() => document.activeElement?.matches('.session textarea'), null, {timeout: 2000});
  await page.keyboard.type('product design');
  assert.match(await page.locator('.session textarea').inputValue(), /product design$/);
  await button('Create').press('Enter');
  await menu.locator('.create-preview[data-kind=Doc]').waitFor();
  await page.keyboard.press('ArrowDown');
  await menu.locator('.create-preview[data-kind=Slides]').waitFor();
  await page.keyboard.press('ArrowDown');
  await menu.locator('.create-preview[data-kind=Sheet]').waitFor();
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => {
    const input = document.activeElement;
    return input?.matches('.session textarea') && input.value.includes('.xlsx') && input.selectionStart === input.value.length;
  });
  await button('New chat').click();
  assert.equal(await button('New chat').getAttribute('aria-current'), 'page');
  assert.equal(await recents.locator('[data-current]').count(), 0);
  await button('Create').click();
  await page.getByRole('menuitem', {name:'Project', exact:true}).click();
  await page.getByRole('dialog').waitFor();
  await page.keyboard.press('Escape');
  await page.getByRole('dialog').waitFor({state:'hidden'});
  await page.evaluate(() => {
    window.fixtureArtifacts = {
      files: ['release-notes.md', 'Интервью с пользователями.md', 'budget.csv', 'campaign.md'].map(path =>
        ({path, project:'/tmp/example', catalog:{origin:'project', base_project:'/tmp/example', modified_at:Date.now()}})),
      errors: [],
    };
  });
  await openLibrary(page, 'Artifacts');
  await page.getByRole('main').getByRole('heading', {name:'Your library',exact:true}).waitFor();
  const tabs = page.getByRole('navigation',{name:'Library'});
  await checkLabel(tabs.getByText('Artifacts'));
  await page.getByRole('button', {name:'Preview release-notes.md'}).waitFor();
  await page.locator('.artifact-thumbnail-paper').first().waitFor();
  assert.deepEqual((await font(page.locator('.collection-header h1'))).slice(0, 2), [24, 700]);
  await capture('library-dark');
  await page.evaluate(() => document.documentElement.dataset.theme = 'light');
  await capture('library');
  await page.keyboard.press('Control+f');
  assert.ok(await page.getByLabel('Search artifacts').evaluate(el => document.activeElement === el));
  await page.keyboard.type('budget');
  assert.equal(await page.locator('.artifact-library li').count(), 1);
  await tabs.getByText('Projects').click();
  await page.getByLabel('Filter projects by name or path').waitFor();
  await page.setViewportSize({width:720, height:520});
  for (const name of ['Projects','Artifacts','Recents']) {
    await tabs.getByText(name).click();
    assert.ok(await page.locator('.section').evaluate(el => el.scrollWidth <= el.clientWidth), name);
  }
  await page.setViewportSize({width:1200, height:850});
  await page.getByLabel('Search recents').fill('Captive');
  await page.getByRole('main').getByText(/Captive/).waitFor();
  await tabs.getByText('Artifacts').click();
  await page.getByLabel('New artifact',{exact:true}).click();
  await page.getByRole('menuitem',{name:'Other artifact'}).waitFor();
  await page.keyboard.press('Escape');
  const size = () => rail.locator('.new-session').evaluate(el => getComputedStyle(el).fontSize);
  const chatSize = await size();
  const divider = page.getByRole('separator', {name:'Sidebar width',exact:true});
  for (const key of ['Home', 'ArrowRight', 'ArrowRight', 'ArrowRight', 'ArrowRight']) {
    await divider.press(key);
    const forward = await page.getByRole('button', {name:'Go forward', exact:true}).boundingBox();
    assert.ok(forward.x + forward.width <= (await modes.boundingBox()).x);
    assert.ok((await modes.boundingBox()).x + (await modes.boundingBox()).width <= (await rail.boundingBox()).width);
  }
  await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
    const active = state.chats.find(item => item.id === state.active);
    active.connection.chatOnly = true;
    sessionStorage.setItem('fixture/workbench-restore', JSON.stringify(state));
  });
  await page.reload();
  await button('Create').click();
  await menu.getByText(/turn off Chat only/).waitFor();
  assert.equal(await menu.getByRole('menuitem', {disabled:true}).count(), 4);
  await menu.getByRole('menuitem', {name:'Project',exact:true}).click();
  await page.getByRole('dialog').waitFor();
  await page.keyboard.press('Escape');
  await page.getByRole('dialog').waitFor({state:'hidden'});
  await page.getByRole('button', {name:'Code mode',exact:true}).click();
  await page.getByRole('navigation', {name:'Code navigation'}).waitFor();
  assert.equal(await size(), chatSize);
  await button('Plugins').click();
  await page.getByRole('heading',{name:'Explore',exact:true}).waitFor();
  await page.locator('.explore-links button').first().click();
  await page.locator('.installed-list .plugin-summary').filter({hasText:'Docs fixture'}).click();
  await page.getByRole('region',{name:'MCP servers'}).waitFor();
}
