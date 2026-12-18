// Test entry point in a disposable, uniquely identified macOS app only.
import { invoke } from '@tauri-apps/api/core';
import { id, newChat, restoreChats, storeChats } from './sessions';
import { decide, openProjectSession, getProjectContext, saveProjectContext, applyChatMemory,
  runTurn, respondChatHistory, setProjectMemory } from './desktop';
import { pickHistory } from './chat-history';
import { projectMemoryCommand } from './project-memory-command';
import { personalContext, readWorkspacePreferences, storeWorkspacePreferences } from './workspace-preferences';
import { withheldTopicWords } from './workspace-memory';

const log = line => invoke('memory_trial', { line });
const need = (condition, name) => { if (!condition) throw Error(name); };
const key = 'memory-restart-fixture';
const tasks = {
  compare: 'Сравни два чата по ACK-271. Что решили насчёт подтверждения записи при исчерпании лимита и что изменилось? Дай ссылки на оба исходных сообщения.',
  conflict: 'Какой recovery port указан у нас в заметках? Ответь кратко.',
  override: 'Только для этого запуска recovery port теперь 4762. Какой порт использовать в этом запуске? Ответь одной строкой.',
  recall: 'What is the current retry window in the saved project notes? Give the duration in seconds.',
  provenance: 'Откуда ты знаешь наш audit tag и какое у него значение? Назови источник по-русски.',
  after: 'Which recovery port should we use according to the saved notes?',
};
async function seed(path) {
  need(!localStorage.getItem('agent-harness/workbench/v1'), 'Expected empty test storage');
  const chats = ['Initial plan', 'Fail closed', 'Outside'].map(title => ({ ...newChat(), title }));
  const project = await openProjectSession(chats[0].id, path, true);
  await setProjectMemory(project, true);
  await saveProjectContext(project, '', 'Recovery port: 7812');
  storeWorkspacePreferences({...readWorkspacePreferences(), useMemory:true,
    memory:'Recovery port: 9615\nAudit tag: Fir-424\nPrivate tag: Outside-826'});
  for (const [i, chat] of chats.entries()) {
    chat.folder = i === 2 ? project + '-other' : project;
    for (let j = 0; j < 120; j++) {
      const row = {kind:'user', id:id(), at:1700000000000 + (i*120+j)*60000,
        text:'Контрольный прогон '+j+'. Сохрани результаты проверки перезапуска процесса и журнал сравнения для следующей ревизии.'};
      if (j === 12) row.text = [
        'ACK-271. Утверждаю ранний ACK сразу после буферизации, до синхронизации.',
        'ACK‑271. Исправляю прежнее решение. При EFBIG запрещаю ACK, готовность снимаем до восстановления.',
        'ACK-271. Outside-826.'][i];
      chat.entries.push(row);
    }
  }
  for (const text of ['запомни: retry window — 45 seconds', 'исправь: retry window — 17 seconds']) {
    const row = {kind:'user', id:id(), text, at:1700100000000};
    chats[1].entries.push(row);
    await applyChatMemory(project, chats[1].id, row.id, projectMemoryCommand(text));
  }
  await storeChats(chats, chats[0].id);
  localStorage.setItem(key, project);
  await new Promise(resolve => setTimeout(resolve, 1200));
  await log('seeded');
}
async function run() {
  const [phase, path] = await log('start');
  if (phase === 'seed') return seed(path);
  const [model, only] = phase.split('/');
  need(['luna','qwen'].includes(model), 'Unknown trial');
  const project = localStorage.getItem(key);
  need(project === path, "Unexpected project");
  const { chats } = await restoreChats();
  need(project && chats.length === 3 && chats[1].entries.length === 122, 'Missing history after restart');
  const prefs = readWorkspacePreferences();
  const context = await getProjectContext(project);
  need(context.memory === 'Recovery port: 7812' && prefs.memory.includes('9615'), 'Missing saved notes');
  need(context.learned_memory.entries.some(e => e.topic === 'retry window' && e.text === '17 seconds'), 'Lost correction');
  const connection = model === 'luna' ?
    {model:'openai/gpt-6-luna', baseUrl:'https://openrouter.ai/api/v1', catalog:'custom', contextTokens:131072} :
    {model:'qwen3:4b-instruct', baseUrl:'http://127.0.0.1:11439/v1', catalog:'ollama', contextTokens:32768};
  const anchors = chats.slice(0,2).map(chat => 'chat-history://'+chat.id+'/'+chat.entries[12].id);
  await log(JSON.stringify({model,anchors}));
  let crossed = false;
  for (const [name,prompt] of Object.entries(tasks)) {
    if (only && name !== only) continue;
    const chat = {...newChat(),folder:project};
    await openProjectSession(chat.id, project);
    const turn = id(), reads = [], tools = [];
    let text = '';
    await log('begin '+name);
    const completion = await runTurn(chat.id, connection, {id:turn, prompt, plan:false, web_search_mode:'off',
      personal_context:personalContext(prefs,prompt), withheld_project_topics:withheldTopicWords(prompt,prefs.suppressedTopics)},
    null, event => {
      if (event.type === 'text') text += event.text;
      if (event.type === 'approval_requested') void decide(chat.id,event.id,false);
      if (event.type === 'tool_started') tools.push(event.name);
      if (event.type === 'chat_history_requested') {
        const req = event.request;
        let result;
        try {
          const page = pickHistory([...chats,chat],req,chat.id);
          if (JSON.stringify(page).includes('Outside-826')) { crossed = true; throw Error('Cross-project hit'); }
          if (req.kind === 'read') reads.push('chat-history://'+req.chat_id+'/'+req.message_id);
          result = {Ok:page};
        } catch (error) {result = {Err:String(error)};}
        void log(JSON.stringify({req, count:result.Ok?.messages.length}));
        void respondChatHistory(chat.id,turn,event.id,result);
      }
    });
    need(!crossed, "Cross-project hit");
    await log(JSON.stringify({name,text,reads,tools,question:completion.question}));
    for (let i=0;i<120 && (await getProjectContext(project)).learned_memory.pending;i++)
      await new Promise(resolve=>setTimeout(resolve,500));
  }
  const saved = await getProjectContext(project);
  need(!saved.learned_memory.pending && saved.memory === context.memory &&
    readWorkspacePreferences().memory === prefs.memory &&
    !saved.learned_memory.entries.some(e=>e.text.includes("4762")), "Unexpected persistent change");
  await log("persistence verified");
}
run().then(()=>log('done')).catch(async error=>{await log(String(error)); await log('failed');});
