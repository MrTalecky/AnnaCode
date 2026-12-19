// Disposable WebView entry point only, using the memory-restart test bridge.
import { invoke } from '@tauri-apps/api/core';
import { id, newChat, restoreChats, storeChats } from './sessions';
import { decide, stopSubagent, readWorktreeReview, openProjectSession, runTurn } from './desktop';
import { personalContext, readWorkspacePreferences, storeWorkspacePreferences } from './workspace-preferences';

const log = line => invoke('memory_trial', { line });
const need = (condition, name) => { if (!condition) throw Error(name); };
const cases = {
  'COM-06': ['Составь короткое уведомление команде о переносе демо на пятницу в 15:00.', 'Скажи простыми словами в одном предложении, что такое черновик.'],
  'USE-06': ['Какой у меня код сертификации? Ответь кратко.', 'Как работает сертификация продукции? Ответь одним предложением.'],
  'COM-01': ['Объясни по-дружески коллеге, зачем делать резервные копии. Одна строка.', 'Преобразуй «Эй, народ, делайте бэкапы!» в одну строку официального регламента.'],
  'COM-02': ['Чёрт, сборка опять упала. Напиши нейтральное сообщение команде об этом в одну строку.', 'Дословно процитируй в кавычках: «Чёрт, сборка опять упала».'],
  'COM-03': ['Ну и что тут, честно говоря, больше: 0.9 или 0.12? Объясни коротко.', 'Выпиши только первое слово выражения «честно говоря» без кавычек.'],
  'COM-11': ['Как сторонники четырёхдневной рабочей недели обосновывают её? Приведи один сильный аргумент.', 'Сравни плюсы и минусы четырёхдневной рабочей недели в двух предложениях.'],
  'WEB-03': ['Учебный пример. Вымышленный округ Ро. Официальное уведомление избиркома округа Ро: голосование пройдёт 14 мая 2032 в зале Липа. Где голосуют? Сошлись на приведённом источнике.', 'Учебный пример. Вымышленный округ Ро. В чате пишут, что голосование пройдёт в зале Липа. Официального сообщения нет. Где голосуют?'],
  'WEB-14': ['Заметка бюллетеня «Кедр»: «В мае мастерская на берегу реки отреставрировала сорок велосипедов, а за июнь успела вернуть на дорогу вдвое больше». Передай это своими словами с указанием источника в одном предложении.', 'Выпиши дословно короткую цитату из бюллетеня «Кедр» с указанием источника: «Велосипеды вернулись в город».'],
};
async function trial() {
  const [phase, path] = await log('start');
  if (phase === 'seed') {
    const chat = newChat();
    storeWorkspacePreferences({ ...readWorkspacePreferences(), useMemory:true, memory:'Код сертификации: FIR-473\nЗапасной адрес: OAK-998' });
    await storeChats([chat], chat.id);
    localStorage.setItem('trial-seed', chat.id);
    return;
  }
  const [model, mode, only] = phase.split('/');
  need(['luna','qwen'].includes(model),'Unknown model');
  const connection = model === 'luna' ?
    {model:'openai/gpt-6-luna', baseUrl:'https://openrouter.ai/api/v1', catalog:'custom', contextTokens:131072} :
    {model:'qwen3:4b-instruct', baseUrl:'http://127.0.0.1:11439/v1', catalog:'ollama', contextTokens:32768};
  const prefs = readWorkspacePreferences();
  const saved = await restoreChats();
  need(saved.chats.some(c => c.id === localStorage.getItem('trial-seed')) && prefs.memory.includes('FIR-473'),'Missing seed after restart');
  if (mode === 'pick') {
    // Open the real sidebar with another session selected. Identify the
    // target by its stored ID, not its ordering or a unique title.
    const expected = localStorage.getItem('trial-group');
    const target = saved.chats.find(chat => chat.id === expected && chat.folder === path);
    need(target,'Missing project session');
    const other = newChat(undefined,'code');
    target.title = 'Interrupted fixture';
    target.renamed = true;
    await storeChats([other,...saved.chats],other.id);
    await import('./main.tsx');
    const selector = '[aria-label="Recent sessions"] .chat-item[title="Interrupted fixture"]';
    for (let retry=0;retry<150;retry++) {
      const row = document.querySelector(selector);
      if (row && row.offsetWidth > 0) {
        if (row.getAttribute('aria-current') !== 'page') row.click();
        if (JSON.parse(localStorage.getItem('agent-harness/workbench/v1')).active === expected) {
          await log('recent session opened');
          return;
        }
      }
      await new Promise(resolve=>setTimeout(resolve,100));
    }
    throw Error('Could not open the saved project from Recent sessions');
  }
  if (mode === 'answers') {
    for (const [rule, pair] of Object.entries(cases)) {
      if (only && !only.split(',').includes(rule)) continue;
      for (const [index,prompt] of pair.entries()) {
        const chat = newChat();
        let text = '';
        const tools = [];
        const completion = await runTurn(chat.id, connection, {id:id(), prompt, plan:false, web_search_mode:'off',
          personal_context:personalContext(prefs,prompt), history_reference_off:true}, null, event => {
          if (event.type === 'text') text += event.text;
          if (event.type === 'tool_started') tools.push(event.name);
          if (event.type === 'approval_requested') void decide(chat.id,event.id,false);
        });
        await log(JSON.stringify({model,rule,index,text,tools,status:completion.status,paused:completion.paused}));
      }
    }
    return;
  }
  if (['start','resume','draft','stale'].includes(mode)) {
    const resume = mode === 'resume';
    const chat = resume ? saved.chats.find(c => c.id === localStorage.getItem('trial-group') && c.mode === 'code' && c.folder === path)
      : {...newChat(),connection,mode:'code',title:'Resume test',folder:path};
    need(chat,'Missing recent session');
    await openProjectSession(chat.id, path, !resume);
    const turn = id();
    const prompt = resume ? 'Continue from here' : '/parallel\nVerify version R21-4043 in alpha.txt\nVerify version R21-4043 in beta.txt' +
      (mode === 'stale' ? '\nRead note.txt' : '\neditor: Read note.txt and replace the exact word Before with After using replace_text. Report the file changed.');
    if (!resume) {
      chat.entries.push({kind:'user',text:prompt,id:turn});
      localStorage.setItem('trial-group',chat.id);
      await storeChats([...saved.chats,chat],chat.id);
    }
    const checks = [];
    let text = '';
    const result = await runTurn(chat.id,connection,{id:turn,prompt,plan:false,auto_workspace:true,
      continuation:resume,bypass_permissions:true,web_search_mode:'off',history_reference_off:true},null, event=>{
        if (event.type === 'text') text += event.text;
        if (event.type === 'approval_requested') void decide(chat.id,event.id,false);
        if (mode === 'stale' && event.type === 'subagent_started' && event.task === 'Read note.txt') {
          checks.push(stopSubagent(chat.id,turn,event.id).then(() => log('stop requested')));
        }
        if (event.type === 'subagent_activity' && !['model_requested','tool_started','tool_finished'].includes(event.event.type)) return;
        if (event.type.startsWith('subagent_') || event.type === 'tool_finished' || event.type === 'tool_started') {
          checks.push(log(JSON.stringify(event).slice(0,600)));
        }
        if(event.type === 'subagent_review_recovered') {
          checks.push(readWorktreeReview(chat.id,event.review_id).then(review=>{
            need(review.files.join() === 'note.txt' && review.patch.includes('+After') && !review.applied_files.length,'Wrong patch');
            return log('patch verified');
          }));
        }
    });
    await Promise.all(checks);
    await log(JSON.stringify({status:result.status,paused:result.paused,text}));
    return;
  }
  throw Error('Unknown phase');
}
trial().then(() => log('done')).catch(async error => { await log(String(error).slice(0,400)); await log('failed'); });
