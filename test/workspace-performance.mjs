import assert from 'node:assert/strict';

// Run after npm run build with ANNACODE_PERF_QA=1 node test/workspace-panels.mjs.
// Use the same WebKit workbench and native bridge fixture as the panel tests.
export async function measureWorkspace(page, engine) {
  const count = Number(process.env.ANNACODE_PERF_TURNS ?? 68);
  assert(Number.isInteger(count) && count >= 2 && count <= 400);
  await page.setViewportSize({width:1240,height:840});
  await page.evaluate(count=>{
    const state = JSON.parse(localStorage.getItem('agent-harness/workbench/v1'));
    const base = state.chats.find(item=>item.id===state.active);
    state.chats = ['Orders','Payments'].map((title,index)=>({
      ...base, title, id:index ? 'b'.repeat(32) : base.id, folder:'/sample/storefront',worktree:null,
      entries:Array.from({length:count}, (_,i)=>[
        {id:'q'+i,kind:'user',text:'Check '+title+' '+i+' and compare both runs.'},
        {id:'trace'+i,kind:'trace',startedAt:1,duration:2100,outcome:'complete',steps:[
          {id:'test'+i,kind:'tool',at:10,name:'run_check',input:'{"executable":"npm","args":["test"]}',status:'succeeded',result:'exit status: 0\n12 passed'}]},
        {id:'answer'+i,kind:'agent',complete:true,text:'**'+title+' run '+i+'** completed. The calculation now subtracts each refund from the gross amount. The public interface stayed the same.\n\n| Local run | Result |\n| --- | --- |\n| Before | One failure |\n| Full suite | 12 passed |\n\nThe full suite ran once after the change. Check the latest CI revision before merging.'}
      ]).flat()
    }));
    sessionStorage.setItem('fixture/workbench-restore',JSON.stringify(state));
  },count);
  await page.reload();
  await page.getByText('Orders run '+(count-1),{exact:true}).waitFor();
  await page.evaluate(()=>document.fonts.ready);
  await page.waitForTimeout(500);
  const samples = await page.evaluate(async count=>{
    const frame = () => new Promise(resolve=>requestAnimationFrame(()=>resolve(performance.now())));
    const activity=()=>document.querySelector('.transcript');
    const nodes=activity().getElementsByTagName('*').length;
    const switching=[], resize=[], work=[];
    let sw=0;
    const next = async () => {
      const title=++sw%2 ? 'Payments' : 'Orders';
      const start=await frame();
      document.querySelector('.chat-item[title="'+title+'"]').click();
      let painted=await frame();
      while(!activity().textContent.includes(title+' run '+(count-1))) {
        if(painted-start>5000) throw new Error('Session did not switch');
        painted=await frame();
      }
      switching.push(painted-start);
      await frame();await frame();await frame();
    };
    for(let i=0;i<8;i++) await next();
    const root=document.querySelector('.workbench');
    const original=root.style.width;
    // Force the grid through the same range in each run, without timing the automation protocol.
    let time=await frame();
    for(let i=0;i<60;i++){
      const before=performance.now();
      root.style.width=(950+Math.abs(i%30-15)*18)+'px';
      void activity().scrollHeight;
      work.push(performance.now()-before);
      const now=await frame();
      resize.push(now-time);
      time=now;
    }
    root.style.width=original;
    return {nodes, switching,resize,work};
  },count);
  const result={engine,count,nodes:samples.nodes};
  for (const key of ['switching','resize','work']) {
    const seq=samples[key].sort((a,b)=>a-b);
    result[key]=[seq[Math.floor(seq.length/2)],seq[Math.ceil(.95*seq.length)-1],seq.at(-1)].map(n=>Number(n.toFixed(2)));
  }
  console.log(JSON.stringify(result));
  if (count > 32) {
    const stream=page.locator('.transcript');
    const first=stream.locator('[data-history-start]');
    assert.equal(await first.count(), 1);
    const boundary = await first.getAttribute('data-history-start');
    await stream.evaluate(el=>{el.scrollTop=32;});
    await page.waitForFunction(old=>document.querySelector('[data-history-start]')?.dataset.historyStart!==old,boundary);
    await page.waitForTimeout(100);
    const top=await stream.evaluate(el=>el.scrollTop);
    assert.ok(top>32, 'prepending older turns must preserve the viewport');
    const head=await first.getAttribute('data-history-start');
    for (const title of ['Payments','Orders']) {
      await page.locator('.chat-item[title="'+title+'"]').first().click();
      await page.getByText(title+' run '+(count-1),{exact:true}).waitFor();
    }
    assert.equal(await first.getAttribute('data-history-start'),head);
    assert.ok(Math.abs(await stream.evaluate(el=>el.scrollTop)-top)<3,'restore the reading position');
    await stream.evaluate(el=>el.dispatchEvent(new Event('reveal-history')));
    await page.getByText('Orders run 0',{exact:true}).waitFor();
    assert.equal(await first.count(),0);
  }
  for (const width of [940,1120,1360,1040,1240]) await page.setViewportSize({width,height:840});
  await page.waitForTimeout(200);
  assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth),1240);
  await page.getByText('Orders run '+(count-1),{exact:true}).waitFor();
}
