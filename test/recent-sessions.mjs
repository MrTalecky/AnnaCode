import assert from 'node:assert/strict';

export async function checkRecentSessions(page) {
  const first = '1'.repeat(32);
  const second = '2'.repeat(32);
  await page.evaluate(({ first, second }) => {
    const { connection, preset } = JSON.parse(localStorage.getItem('agent-harness/workbench/v1')).chats[0];
    const now = Date.now();
    const session = (title, folder, age, extra = {}) => ({
      id: crypto.randomUUID().replaceAll('-', ''), mode: 'code', title, folder, renamed: true,
      greeting: 0, prompt: '', entries: [], connection, preset, updatedAt: now - age, ...extra,
    });
    const chats = [
      session('Generation', '/tmp/alpha', 1000, { id: first }),
      session('Other project', '/tmp/beta', 2000, { id: second }),
      session('Standalone', null, 3000),
      session('Pinned', '/tmp/beta', 4000, { pinned: true }),
      session('Archived', '/tmp/alpha', 50, { archived: true }),
      session('Archived project', '/tmp/closed', 60),
      session('Different mode', null, 70, { mode: 'chat' }),
      ...Array.from({ length: 13 }, (_, i) => session('Earlier ' + i, '/tmp/alpha', 86400000 + i)),
    ];
    localStorage.setItem('agent-harness/projects/activity/v1', JSON.stringify({ '/tmp/closed': { archived: true } }));
    localStorage.setItem('annacode/collapsed-code-projects', JSON.stringify(['/tmp/alpha']));
    sessionStorage.setItem('fixture/workbench-restore', JSON.stringify({ active: first, chats }));
  }, { first, second });
  await page.reload();

  const sidebar = page.getByRole('complementary', { name: 'Workspace sidebar' });
  const recent = sidebar.getByRole('group', { name: 'Recent sessions' });
  const titles = () => recent.locator('.chat-item-text strong').allTextContents();
  const row = title => recent.locator('.chat-item').filter({ hasText: title });
  await recent.locator('.chat-item').first().waitFor();
  assert.deepEqual((await titles()).slice(0, 4), ['Generation', 'Other project', 'Standalone', 'Pinned']);
  assert.equal((await titles()).length, 12);
  await sidebar.getByRole('button', { name: 'View all 17' }).click();
  assert.deepEqual((await titles()).slice(4), Array.from({ length: 13 }, (_, i) => 'Earlier ' + i));
  await sidebar.getByRole('button', { name: 'Show recent', exact: true }).click();

  const task = page.getByRole('textbox', { name: 'Task', exact: true });
  async function start(title, id) {
    await row(title).click();
    await task.fill('Recent sessions fixture');
    await task.press('Enter');
    await page.waitForFunction(id => !!window.finishRecent?.[id], id);
    await row(title).locator('[data-state=working]').waitFor();
  }
  async function finish(title, id) {
    await page.evaluate(id => window.finishRecent[id](), id);
    await row(title).locator('[data-state=working]').waitFor({ state: 'detached' });
  }
  await start('Generation', first);
  await start('Other project', second);
  await row('Standalone').click();
  assert.deepEqual((await titles()).slice(0, 2), ['Other project', 'Generation']);

  const filter = sidebar.getByRole('button', { name: 'Filter sessions' });
  async function choose(menu, option) {
    await filter.click();
    await page.getByRole('menuitem', { name: menu }).hover();
    await page.getByRole('menuitemradio', { name: option, exact: true }).click();
  }
  // Both would fall outside the first twelve rows under an ordinary alphabetical sort.
  await choose('Sort by Last activity', 'Title');
  assert.deepEqual((await titles()).slice(0, 3), ['Generation', 'Other project', 'Earlier 0']);
  await choose('Sort by Title', 'Last activity');
  await choose('Group by None', 'Date');
  await recent.locator('.conversation-date').first().waitFor();
  await finish('Other project', second);
  // A completed background session must stay in Recents, behind the still-running one.
  assert.deepEqual((await titles()).slice(0, 2), ['Generation', 'Other project']);
  await sidebar.getByRole('button', { name: 'Your library' }).click();
  await page.getByRole('navigation', { name: 'Library' }).getByText('Recents').waitFor();
  const collection = page.locator('.library-recent button span');
  await collection.first().waitFor();
  assert.deepEqual((await collection.allTextContents()).slice(0, 2), ['Generation', 'Other project']);
  assert.equal(await collection.count(), 17);
  await finish('Generation', first);
  assert.deepEqual((await titles()).slice(0, 2), ['Generation', 'Other project']);
  await page.waitForFunction(id => JSON.parse(localStorage.getItem('agent-harness/workbench/v1'))
    .chats.find(chat => chat.id === id).entries.some(entry => entry.text === 'Session finished.'), first);
  await page.reload();
  await recent.locator('.conversation-date').first().waitFor();
  assert.deepEqual((await titles()).slice(0, 2), ['Generation', 'Other project']);

  await filter.click();
  await page.getByRole('menuitem', { name: 'Search titles or projects' }).click();
  await sidebar.getByRole('searchbox', { name: 'Search sessions' }).fill('beta');
  await row('Generation').waitFor({ state: 'detached' });
  assert.deepEqual(await titles(), ['Other project', 'Pinned']);
}
