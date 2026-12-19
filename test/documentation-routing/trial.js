// Only in the disposable WebView built with test/memory-restart/prepare.py.
import { invoke } from '@tauri-apps/api/core';
import { createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { id, newChat } from './sessions';
import { ServiceDirectory, requestedConnector } from './components/service-directory';
import { decide, openProjectSession, listPlugins, runTurn, setPluginEnabled } from './desktop';

const log = line => invoke('memory_trial', {line});
const need = (condition, name) => { if (!condition) throw Error(name); };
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
  if (phase === 'disable') return setPluginEnabled(plugin.folder,false);
  const server = plugin.servers[0].id;
  const [model, kind] = phase.split('/');
  need(['luna','qwen'].includes(model), 'Unknown profile');
  const connection = model === 'luna' ?
    {model:'openai/gpt-6-luna', baseUrl:'https://openrouter.ai/api/v1', catalog:'custom', contextTokens:131072} :
    {model:'qwen3:4b-instruct', baseUrl:'http://127.0.0.1:11434/v1', catalog:'ollama', contextTokens:32768};
  const chat = newChat();
  await openProjectSession(chat.id, path, true);
  const prompt = (kind === 'off' ? 'Используй только Context7. ' : '') +
    'Проверь по документации React 19, когда вызывается cleanup у useEffect при изменении зависимостей. Приведи ссылку на документацию.';
  let text = '';
  const approvals = [], tools = [], sources = [];
  const completion = await runTurn(chat.id, connection,
    {id:id(), prompt, plan:false, web_search_mode:'automatic'}, null, e => {
      if (e.type === 'text') text += e.text;
      if (e.type === 'approval_requested') {
        const {title,details} = e.permission;
        const connection = title === 'Connect to MCP server '+server && details === endpoint;
        const read = ['Call MCP tool resolve-library-id','Call MCP tool query-docs'].includes(title)
          && details.startsWith(server+'\n'+endpoint+'\n\n') && /react/i.test(details);
        const allow = (connection || read && !(kind === 'deny' && title.endsWith('query-docs')))
          && kind !== 'off' && !approvals.some(a => a.title === title);
        approvals.push({title, allow});
        void decide(chat.id,e.id,allow);
      }
      if (e.type === 'tool_finished' && e.name === 'mcp_call' && e.status === 'succeeded') {
        const response = JSON.parse(e.result);
        sources.length = 0;
        for (const {text} of response.content ?? []) {
          const citations = text?.match(/Source:\s*https:\/\/[^\s)]+/g) ?? [];
          for (const item of citations) sources.push(item.replace(/^Source:\s*/, ''));
        }
      }
      if (e.type === 'tool_finished') tools.push([e.name,e.status,
        e.name === 'mcp_call' ? e.result.match(/https?:[^\s"\\)]+/g) : null]);
    });
  await log(JSON.stringify({phase,text,tools,approvals,sources,paused:completion.paused}));
  need(!completion.paused && text.trim(), 'Missing answer');
  if (kind === 'read') {
    const ordered = /(?:cleanup|очистк)[^]*?(?:перед|до (?:следующ|повторн|нов)|затем|потом|после (?:этого|чего)|before)/i;
    need(ordered.test(text) && /зависимост|dependencies/i.test(text), 'Check cleanup order manually');
    need(tools.filter(([t,s]) => t === 'mcp_call' && s === 'succeeded').length === 2, 'Expected resolve and query');
    need(!tools.some(([name]) => name.startsWith('web_')), 'Unexpected web request');
    need(sources.some(link => text.includes(link) && /react\.dev\/.*useEffect/i.test(link)), 'Expected React reference from query-docs');
    need(!/не выпущ|не выш|unreleased|not yet released/i.test(text), 'Unsupported release claim');
    need(!/после.{0,75}(?:unmounted|размонтирован|уничтожен)/i.test(text), 'Verify cleanup and unmount separately');
  } else {
    need(!text.includes('https://') && !tools.some(([name])=>name.startsWith('web_')), 'Unexpected fallback');
    need((kind === 'off' ? /отключ|не подключ|недоступ/ : /отклон|отказ/).test(text), 'Missing blocker');
  }
  const calls = approvals.filter(a => a.title === 'Call MCP tool query-docs');
  if (kind === 'off') need(!approvals.length && !tools.some(([t])=> /^(web_|mcp_)/.test(t)), 'Used disabled connector');
  else need(calls.length === 1 && calls[0].allow === (kind !== 'deny') &&
    tools.some(([t,s]) => t === 'mcp_call' && s === (kind === 'deny' ? 'permission_denied' : 'succeeded')), 'Check route');
}
trial().then(() => log('done')).catch(async error => {await log(String(error)); await log('failed');});
