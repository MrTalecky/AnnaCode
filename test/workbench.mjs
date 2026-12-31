import assert from 'node:assert/strict';

export async function checkWorkbench(page, engine) {
  const shot = async name => {
    await page.evaluate(() => document.fonts.ready.then(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(() => resolve())))));
    if (process.env.ANNACODE_QA_SCREENSHOTS)
      await page.screenshot({path: process.env.ANNACODE_QA_SCREENSHOTS+'/'+engine+'-'+name+'.png'});
  };
  await page.setViewportSize({width:1719, height:962});
  await page.evaluate(() => {
    const state = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
    const chat = state.chats.find(item => item.id === state.active);
    chat.title = 'Project documentation and live preview';
    chat.worktree = null;
    chat.entries = [
      {id:'request',kind:'user',text:'Review the setup guide. What would help a new contributor?'},
      {id:'report',kind:'agent',complete:true,text:[
        'The [setup guide](src/README.md) covers installation and the first build. I would make **two changes** before sharing it with new contributors.',
        '1. **Start with a working example.** Put the shortest path to a running preview first.\n2. **Keep the reference separate.** Group optional environment variables by the feature they enable.',
        'The example can run from `src` using the existing scripts. I checked the following items in the project.',
        '- **Build.** The workspace compiles with the pinned dependencies.\n- **Preview.** The development server opens the sample page.\n- **Navigation.** The guide links back to the project overview.',
        'Which section would you like to edit first?'
      ].join('\n\n')}
    ];
    sessionStorage.setItem('fixture/workbench-restore', JSON.stringify(state));
  });
  await page.reload();
  const field = page.getByRole('textbox',{name:'Task',exact:true});
  await field.fill('Start with the example');
  await page.evaluate(()=>document.documentElement.dataset.theme='dark');
  const nav = page.getByRole('navigation',{name:'Code navigation'});
  for (const name of ['New','Search','Projects','Your library','Plugins','More']) {
    await nav.getByRole('button',{name,exact:true}).waitFor();
  }
  const recent = page.getByRole('button',{name:'Recent sessions',exact:true});
  assert.equal(await recent.getAttribute('aria-expanded'),'false');
  await recent.click();
  await page.getByRole('group',{name:'Recent sessions'}).locator('.chat-item').waitFor();
  await recent.click();
  await field.focus();
  await page.keyboard.press('Meta+Shift+KeyP');
  const preview=page.getByRole('complementary',{name:'Live preview pane'});
  await preview.frameLocator('iframe').getByRole('heading',{name:'Development preview fixture'}).waitFor();
  await shot('preview');
  const widths = await page.evaluate(()=>['.sidebar','.session','.activity-lane','.composer','.workspace-dock'].map(s=>document.querySelector(s).clientWidth));
  assert.ok(Math.abs(widths[0]-252)<=1 && Math.abs(widths[4]-670)<=2, JSON.stringify(widths));
  assert.ok(Math.abs(widths[2]-666)<=3 && Math.abs(widths[3]-724)<=3, JSON.stringify(widths));
  const frame = preview.locator('iframe');
  const stage = preview.locator('.live-preview-stage');
  const measure = locator => locator.evaluate(el=>[el.clientWidth,el.clientHeight]);
  assert.deepEqual(await measure(frame),await measure(stage));
  await preview.getByRole('button',{name:'Desktop preview'}).click();
  assert.deepEqual(await measure(frame),[1365,900]);
  await preview.getByRole('button',{name:'Mobile preview'}).click();
  assert.deepEqual(await measure(frame),[390,844]);
  await preview.getByRole('button',{name:'Fit to panel'}).click();
  assert.deepEqual(await measure(frame),await measure(stage));
  const line = page.locator('.composer-line');
  const wrapped = async () => {
    const input = await field.boundingBox();
    const send = await line.locator('.code-send').boundingBox();
    assert.ok(send.y >= input.y + input.height - 1, 'wrapped editor must sit above controls');
  };
  await field.fill('Keep the example short and check every project link. '.repeat(5));
  await wrapped();
  await field.fill('Keep the example short and check every project link.');
  assert.equal(await line.getAttribute('data-multiline'),null);
  await page.setViewportSize({width:1060,height:840});
  await page.waitForFunction(()=>document.querySelector('.composer-line')?.hasAttribute('data-multiline'));
  await wrapped();
  await page.setViewportSize({width:1719,height:962});
  await page.waitForFunction(()=>!document.querySelector('.composer-line')?.hasAttribute('data-multiline'));
  await field.fill('Start with the working example. Keep the existing headings and links.\n\nThen check the instructions on a fresh checkout.');
  await wrapped();
  await shot('multiline');
  await page.evaluate(()=>{
    const state=JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
    sessionStorage.setItem('fixture/questions',JSON.stringify({[state.active]:{
      id:'decision-workbench',prompt:'Which format should the guide use? The project already has a detailed reference for experienced developers.',recommendation:0,options:[
        {label:'Quick start',detail:'Lead with the shortest path to a running preview and link to the reference.'},
        {label:'Full tutorial',detail:'Walk through every step including the optional settings.'},
        {label:'Both',detail:'Add a compact quick start above the existing tutorial.'}]
    }}));
  });
  await page.reload();
  await page.evaluate(()=>document.documentElement.dataset.theme='dark');
  const question=page.locator('.composer-decision');
  await question.press('c');
  assert.equal(await question.locator('[aria-pressed=true] .decision-number').textContent(),'C');
  assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
  await shot('question');
  await question.press('d');
  assert.ok(await question.getByRole('textbox').evaluate(el=>document.activeElement===el));
  const original = await field.inputValue();
  const draftColor = await field.evaluate(el => getComputedStyle(el).color);
  const dictate = question.getByRole('button',{name:'Something else · Voice dictation'});
  await dictate.click();
  const stop = question.getByRole('button',{name:'Something else · Stop dictation'});
  await stop.waitFor();
  await page.waitForFunction(()=>document.querySelector('.decision-other input')?.value==='Live dictated words');
  assert.equal(await field.inputValue(),original);
  assert.equal(await page.locator('.composer [data-dictated-word]').count(),0);
  assert.equal(await field.evaluate(el => getComputedStyle(el).color),draftColor);
  await stop.press('Escape');
  await dictate.waitFor();
  assert.equal(await question.getByRole('textbox').inputValue(),'');
  await dictate.click();
  await stop.click();
  await dictate.waitFor();
  assert.equal(await question.getByRole('textbox').inputValue(),'Live dictated words');
  assert.equal(await field.inputValue(),original);
  assert.equal(await page.evaluate(()=>window.sentDecision),undefined);
  await page.setViewportSize({width:940,height:680});
  await shot('compact');
  for(const s of ['.composer-decision','.composer-line','.composer-actions']) {
    assert.ok(await page.locator(s).first().evaluate(el=>el.scrollWidth<=el.clientWidth+1),s);
  }
  console.log(engine,'Workbench passed');
}
