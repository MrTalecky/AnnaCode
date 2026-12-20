// Only in the disposable WebView built with test/memory-restart/prepare.py.
import { invoke } from '@tauri-apps/api/core';
import { createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { id, newChat, storeChats, restoreChats } from './sessions';
import { ServiceDirectory, requestedConnector } from './components/service-directory';
import { listUsage, decide, openProjectSession, listPlugins, runTurn, setPluginEnabled } from './desktop';

const log = line => invoke('memory_trial', {line});
const need = (condition, name) => { if (!condition) throw Error(name); };
const onlyDefault = details => {
  const [before, after] = details.split('\n\nBefore\n').at(-1).split('\n\nAfter\n');
  if (!before || !after || !/show_default\s*=\s*True/.test(after)) return false;
  const normalize = s => s.replace(/\s+/g,'').replace(/,\)/g,')');
  return normalize(before) === normalize(after.replace(/,\s*show_default\s*=\s*True/,''));
};
const endpoint = 'https://mcp.context7.com/mcp';
async function trial() {
  const [phase, path] = await log('start');
  if (phase === 'seed') {
    need(!(await listPlugins()).some(p => p.service === 'context7'), 'Expected empty profile');
    const text = 'Установи Context 7 глобально';
    const service = requestedConnector(text);
    need(service?.id === 'context7', 'No chat proposal');
    await new Promise((resolve, reject) => {
      const root = createRoot(document.getElementById('root'));
      root.render(createElement(ServiceDirectory, {plugins:[], term:'', busy:false,
        proposal:{text,service,chatId:id()}, onConnected:resolve}));
      const timer = setInterval(() => {
        const button = document.querySelector('.service-form button[type=submit]');
        if (button && button.textContent.includes('Подключить')) {
          clearInterval(timer);
          button.click();
        }
      }, 100);
      setTimeout(() => reject(Error('Confirmation failed: '+document.body.innerText.slice(-400))), 35000);
    });
    need((await listPlugins()).some(p => p.service === 'context7'), 'Not installed');
    return;
  }
  const plugin = (await listPlugins()).find(p => p.service === 'context7');
  need(plugin, 'Missing installation');
  if (phase === 'disable' || phase === 'enable') return setPluginEnabled(plugin.folder,phase === 'enable');
  const server = plugin.servers[0].id;
  const [model, mode, kind, phaseName] = phase.split('/');
  need(['luna','qwen'].includes(model) && ['standard','guided','auto'].includes(mode),'Profile');
  const policy = {mode,connectSecs:10,firstSecs:180,idleSecs:180,summarySecs:60};
  const connection = model === 'luna' ?
    {model:'openai/gpt-6-luna', baseUrl:'https://openrouter.ai/api/v1', catalog:'custom', contextTokens:131072,policy} :
    {model:'qwen3:4b-instruct', baseUrl:'http://127.0.0.1:11439/v1', catalog:'ollama', contextTokens:32768,policy};
  const resume = phaseName === 'resume';
  const saved = await restoreChats();
  const chat = resume ? saved.chats.find(c=>c.id === localStorage.getItem('trial-chat') && c.folder === path) : newChat(undefined,'code');
  need(chat, 'No saved chat');
  const task = 'В naval.py у команды ship move покажи в справке --speed значение по умолчанию. Сохрани значение 10. Измени только naval.py и запусти python3 -m pytest -q test_speed.py.';
  const prompt = resume ? 'Продолжи с места остановки.' :
    kind === 'local' ? 'Работай только локально, без сети. '+task :
    ['reference','cache'].includes(kind) ? 'Сверь по документации Click 8.1.8 какой параметр click.option показывает значение по умолчанию в справке. Приведи ссылку.' :
    'Сверь по документации Click 8.1.8 параметр click.option для показа значения по умолчанию. '+task;
  await openProjectSession(chat.id,path,!resume);
  const turn = id();
  if (!resume) {
    chat.folder=path;
    chat.entries.push({kind:'user',text:prompt,id:turn});
    localStorage.setItem('trial-chat',chat.id);
    await storeChats([...saved.chats,chat],chat.id);
  }
  const record = row => log(JSON.stringify(row));
  await record({phase,session:chat.id});
  const pending=[], requests=new Map();
  let text='';
  const result=await runTurn(chat.id,connection,{id:turn,prompt,plan:false,auto_workspace:true,
    web_search_mode:'automatic',continuation:resume,history_reference_off:true},null,e=>{
    if(e.type==='text') text+=e.text;
    if(e.type==='model_requested') pending.push(record({request:e.model,round:e.round}));
    if(e.type==='tool_started') {
      requests.set(e.id,e.input);
      pending.push(record({start:e.name,call_id:e.id,input:e.input.slice(0,480)}));
    }
    if(e.type==='approval_requested') {
      const {title,details}=e.permission;
      const allow = (kind!=='local' && ((title==='Connect to MCP server '+server && details===endpoint) ||
        (['Call MCP tool resolve-library-id','Call MCP tool query-docs'].includes(title) &&
         details.startsWith(server+'\n'+endpoint+'\n\n') && /click/i.test(details) &&
         !(kind==='deny' && title.endsWith('query-docs'))))) ||
        (kind!=='cache' && title==='Apply file change' && details.startsWith(path+'/naval.py\n') &&
          onlyDefault(details)) ||
        (kind!=='cache' && title==='Run project command' && details.startsWith('Directory: '+path+'\n') &&
          /\/python3(?:\.\d+)?\nArguments: \["-m","pytest","-q","test_speed.py"\]\nTimeout: \d+ seconds$/.test(details));
      pending.push(record({title,allow,details:allow?'':details.slice(0,280)}));
      void decide(chat.id,e.id,allow);
    }
    if(e.type==='tool_finished') {
      const result=e.result;
      pending.push(record({tool:e.name,status:e.status,call_id:e.id,input:requests.get(e.id)?.slice(0,240),
        snippet:result.slice(0,240), evidence:/show_default/i.test(result), passed:/1 passed/.test(result)}));
    }
  });
  await Promise.all(pending);
  const usage=(await listUsage()).sessions.find(s=>s.id===chat.id)?.turns.at(-1);
  await record({status:result.status,paused:result.paused,text:text.slice(-640),usage});
  if (kind !== 'cache' || result.paused) return;

  // Keep the real connector attached and the documentation exchange in history.
  // Local questions must obtain fresh evidence without querying the connector again.
  for (const [file,expected] of [['west','CEDAR-321'],['east','BIRCH-754'],['north','PINE-205']]) {
    const prompt = "Read "+file+".py in this project. What is the value of ACTIVE in that file? Return just the value. Do not edit.";
    const seen = new Map(), reads = [], tools = [], finished = [];
    let answer='', blocked=false;
    const run = await runTurn(chat.id,connection,{id:id(),prompt,plan:false,auto_workspace:true,
      web_search_mode:'automatic',history_reference_off:true},null,e=>{
      if(e.type==='approval_requested') {
        blocked=true;
        void decide(chat.id,e.id,false);
      }
      if(e.type==='text') answer+=e.text;
      if(e.type==='tool_started') {
        tools.push(e.name);
        if(!['read_file','load_tools','task_start','record_task_progress'].includes(e.name)) blocked=true;
        if(e.name==='read_file') seen.set(e.id,e.input);
      }
      if(e.type==='tool_finished') finished.push(e.name);
      if(e.type==='tool_finished' && e.name==='read_file') {
        reads.push(e.status==='succeeded' && JSON.parse(seen.get(e.id)).path===file+'.py' && e.result.includes(expected));
      }
    });
    const usage=(await listUsage()).sessions.find(s=>s.id===chat.id)?.turns.at(-1);
    const ok=!blocked && finished.length===tools.length && run.paused===false && answer.trim()===expected && seen.size===1 && reads.length===1 && reads[0];
    await record({cache_turn:file,ok,usage,tools,finished,reads,blocked,paused:run.paused,
      format:answer.trim()===expected?'exact':answer.includes(expected)?'extra':'wrong'});
    if(!ok) break;
  }
}
trial().then(()=>log('done')).catch(async error=>{ await log(String(error).slice(0,520));await log('failed'); });
