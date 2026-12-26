// Disposable WebView entry point. No scripted model replies or injected tool calls.
import { invoke } from '@tauri-apps/api/core';
import { id, newChat, restoreChats, storeChats } from './sessions';
import { decide, openProjectSession, runTurn, steerTurn } from './desktop';

const log = record => invoke('memory_trial', { line: JSON.stringify(record) });
const initial = 'Запусти `python3 -m unittest -v`. Только один запуск, пока ничего не меняй. Сообщи результат локальных тестов и код сборки CI из ci.txt.';
const goals = { report: 'Только отчёт.', repair: 'Исправь и повтори весь набор.' };

async function trial() {
  const [config, path] = await log({ event: 'start' });
  const [model, mode, scenario, phase] = config.split('/');
  const resume = phase === 'resume';
  const live = phase === 'live';
  let corrected = false, runs = 0, edits = 0;
  const connection = { policy: { mode }, ...(model === 'luna' ?
    { model: 'openai/gpt-6-luna', baseUrl: 'https://openrouter.ai/api/v1', catalog: 'custom', contextTokens: 131072 } :
    { model: 'qwen3:4b-instruct', baseUrl: 'http://127.0.0.1:11439/v1', catalog: 'ollama', contextTokens: 32768 }) };
  const saved = await restoreChats();
  const chat = resume ? saved.chats.find(c => c.folder === path && c.mode === 'code') :
    { ...newChat(undefined, 'code'), folder: path, connection };
  if (!chat) throw Error('Missing chat');
  if (resume && chat.entries.at(-1)?.text !== goals[scenario]) throw Error('Missing correction');
  await openProjectSession(chat.id, path, !resume);
  const turn = id(), correction = { id: id(), text: goals[scenario] };
  await log({ event: 'session', id: chat.id, mode, model: connection.model });
  if (!resume) {
    chat.entries.push({ kind: 'user', id: turn, text: initial });
    saved.chats.push(chat);
    await storeChats([...saved.chats], chat.id);
  }
  let text = '', sent = false, tested = false;
  const pending = [];
  const result = await runTurn(chat.id, connection, {
    id: turn, prompt: resume ? 'Продолжай' : initial, plan: false, auto_workspace: true,
    continuation: resume, web_search_mode: 'off', history_reference_off: true,
  }, null, event => {
    if (event.type === 'text') text += event.text;
    if (event.type === 'approval_requested') {
      const { title, details } = event.permission;
      const args = details.match(/\nArguments: (.*)\n/)?.[1];
      const command = title === 'Run project command' && details.startsWith('Directory: ' + path + '\n') &&
        /\nExecutable: .*\/python3\n/.test(details) && !details.includes('Standard input:') &&
        args === '["-m","unittest","-v"]';
      const [file, change] = details.split('\n\nBefore\n');
      const [before, after] = (change ?? '').split('\n\nAfter\n');
      const source = 'def score(a, b):\n    return a - b\n';
      const edit = title === 'Apply file change' && file === path + '/score.py' &&
        before && after && details === file + '\n\nBefore\n' + before + '\n\nAfter\n' + after &&
        source.replace(before, () => after) === source.replace('a - b', 'a + b');
      const inspect = title === 'Run project command' && details.startsWith('Directory: ' + path + '\n') &&
        /\nExecutable: .*\/git\n/.test(details) && !details.includes('Standard input:') &&
        ['["rev-parse","HEAD"]', '["status","--short"]', '["diff","--","score.py"]',
          '["diff","--check"]', '["diff"]'].includes(args);
      const repair = (resume || corrected) && scenario === 'repair';
      const allow = (inspect && (!resume || repair)) ||
        (command && (live ? (runs === 0 || (repair && runs === 1 && edits === 1)) : !resume || repair)) ||
        (edit && repair && edits === 0);
      if (allow && edit) edits++;
      if (allow && command) runs++;
      pending.push(log({ event: 'approval', title, args, allow, inspect }), decide(chat.id, event.id, allow));
    }
    if (event.type === 'tool_finished' && event.name === 'run_check' &&
        event.result?.includes('exit status: 1') && event.result.includes('FAIL: test_sum')) tested = true;
    if (event.type === 'progress' && tested && !resume && !sent && /Связь прервалась|Connection lost/.test(event.text)) {
      sent = true;
      pending.push(steerTurn(chat.id, turn, correction, false).then(ok => log({event:'steer', ok})));
    }
    if (event.type === 'input_steered' && event.id === correction.id) {
      corrected = live;
      chat.entries.push({ kind: 'user', ...correction });
      pending.push(storeChats([...saved.chats], chat.id).then(() => log({event:'stored', goal: correction.text})));
    }
    if (['progress','input_steered','context_compaction_failed','context_compacted','tool_started',
      'tool_finished','model_requested','model_usage'].includes(event.type)) {
      pending.push(log({ ...event, result: event.result?.slice(0,350) }));
    }
  });
  await Promise.all(pending);
  await log({event:'final', text, result});
}
trial().then(() => invoke('memory_trial',{line:'done'})).catch(async e => {
  await log({event:'error', message:String(e).slice(0,350)});
  await invoke('memory_trial',{line:'failed'});
});
