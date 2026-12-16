import { useEffect, useRef, useState } from 'react';
import { BadgeCheck } from 'lucide-react';
import { listPlugins, cancelService, connectService, type LocalPlugin } from '../desktop';
import { ConnectorGlyph } from './connector-glyph';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Button } from './arc/button/button';
import { Input } from './arc/input/input';
import { MessageLink } from './markdown-reply';
import { Alert } from './arc/alert/alert';

type Service = {
  id: string; name: string; summary: string; host: string;
  method: 'browser' | 'token' | 'desktop' | 'public';
  detail: string; publisher?: string; source?: string; aliases?: string[];
};
const services: Service[] = [
  { id: 'github', name: 'GitHub', summary: 'Repositories, issues and pull requests', method: 'token', host: 'api.githubcopilot.com',
    detail: 'Use a fine-grained personal access token with read access to selected repositories. AnnaCode requests read-only tools.' },
  { id: 'gitlab', name: 'GitLab', summary: 'Projects, issues and merge requests', method: 'token', host: 'gitlab.com',
    detail: 'Use GitLab.com or your company’s HTTPS address. The server must support MCP. Grant MCP Tool → Execute and only the resource permissions you need.' },
  { id: 'canva', name: 'Canva', summary: 'Find and read designs and folders', method: 'browser', host: 'mcp.canva.com',
    detail: 'Review access to your profile, folders and designs in Canva. AnnaCode requests read access.' },
  { id: 'notion', name: 'Notion', summary: 'Pages and workspace knowledge', method: 'browser', host: 'mcp.notion.com',
    detail: 'Choose your workspace and review access in Notion. Depending on your permissions, tools can also edit pages.' },
  { id: 'linear', name: 'Linear', summary: 'Issues, teams and projects', method: 'browser', host: 'mcp.linear.app',
    detail: 'Choose a workspace in Linear. AnnaCode requests read access.' },
  { id: 'figma', name: 'Figma', summary: 'Design context from Figma Desktop', method: 'desktop', host: '127.0.0.1:3845',
    detail: 'Open a design file in Figma Desktop. In Dev Mode, enable the desktop MCP server. Keep Figma running while using the connector.' },
  { id: 'slack', name: 'Slack', summary: 'Workspace search with an approved app', method: 'token', host: 'mcp.slack.com',
    detail: 'Requires a Slack MCP user token from a registered, approved Slack app. Regular bot tokens are not supported. Access depends on your workspace policies.' },
  { id: 'context7', name: 'Context7', publisher: 'Upstash', source: 'https://github.com/upstash/context7',
    aliases: ['контекст7', '@upstash/context7-mcp', 'upstash/context7'], method: 'public', host: 'mcp.context7.com',
    summary: 'Look up current library documentation and examples',
    detail: 'Use the hosted Context7 MCP server for library documentation. Queries go to Upstash. Anonymous usage limits apply.' },
  { id: 'deepwiki', name: 'DeepWiki', summary: 'Explore public GitHub repositories', method: 'public', host: 'mcp.deepwiki.com',
    detail: 'Ask questions about public repositories. Keep private code and internal project details out of queries.' },
  { id: 'openai-docs', name: 'OpenAI Docs', summary: 'API references and developer guides', method: 'public', host: 'developers.openai.com',
    detail: 'Search and read public OpenAI documentation. This does not connect a model or use an API key.' },
  { id: 'cloudflare-docs', name: 'Cloudflare Docs', summary: 'Workers, deployment and platform guides', method: 'public', host: 'docs.mcp.cloudflare.com',
    detail: 'Search public documentation without granting access to your Cloudflare account.' },
];

export function usesServiceAccount(id: string) {
  const method = services.find(service => service.id === id)?.method;
  return method === 'browser' || method === 'token';
}

// Only a direct request for a known public connector can open this confirmation.
// Never interpret arbitrary package names, shell commands or model output as installers.
export function requestedConnector(text: string) {
  const match = text.trim().match(/^(?:установи|поставь|подключи|добавь|install|connect|add)\s+(?:(?:глобально|globally)\s+)?(?:mcp(?:[- ](?:сервер|server))?\s+)?(.+?)(?:\s+mcp)?(?:\s+(?:глобально|globally))?[.!]?$/iu);
  if (!match) return;
  const normalize = (s: string) => s.toLowerCase().replace(/[ \t-]+/g, '');
  const target = match[1].replace(/^(?:из|с|from)\s+(?:github|гитхаба)\s+|\s+(?:из|с|from)\s+(?:github|гитхаба)$/giu, '')
    .replace(/\s+(?:глобально|globally)$/iu, '').replace(/^https:\/\/github\.com\//i, '').replace(/(?:\.git)?\/?$/i, '');
  return services.find(s => s.method === 'public' && [s.name, ...(s.aliases ?? [])]
    .some(alias => normalize(alias) === normalize(target)));
}

export type ConnectorRequest = { service: Service; chatId: string; text: string };

export function ServiceDirectory({ plugins, term, busy, onConnected, proposal, onDismiss }: {
  proposal?: ConnectorRequest; onDismiss?: () => void;
  plugins: LocalPlugin[]; term: string; busy: boolean; onConnected: (plugin: LocalPlugin) => void;
}) {
  const [selected, select] = useState<Service | undefined>(proposal?.service);
  const ru = !!proposal && /[а-яё]/iu.test(proposal.text);
  const [host, setHost] = useState('');
  const [error, setError] = useState('');
  const [waiting, setWaiting] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const request = useRef('');
  function cancel() {
    const id = request.current;
    request.current = '';
    if (id) void cancelService(id).catch(() => {});
  }
  useEffect(() => cancel, []);
  function close() {
    cancel();
    if (input.current) input.current.value = '';
    setWaiting(false); setError(''); select(undefined); onDismiss?.();
  }
  async function submit(service: Service) {
    if (request.current) return;
    const id = crypto.randomUUID();
    request.current = id;
    setWaiting(true); setError('');
    try {
      if (proposal) {
        const existing = (await listPlugins()).find(p => p.service === service.id ||
          p.servers.some(server => server.destination === 'https://' + service.host));
        if (request.current !== id) return;
        if (existing) {
          request.current = '';
          setWaiting(false);
          setError(ru ? 'Подключение уже добавлено. Проверить его можно в Plugins → Connectors.' :
            'Already configured. Check the connection in Plugins → Connectors.');
          return;
        }
      }
      const plugin = await connectService(service.id, input.current?.value ?? '', host, id);
      if (request.current === id) {
        request.current = '';
        close();
        onConnected(plugin);
      }
    } catch (problem) {
      if (request.current !== id) return;
      request.current = '';
      setWaiting(false); setError(String(problem));
    }
  }
  const available = proposal ? [] : services.filter(s => !plugins.some(p => p.service === s.id)
    && [s.name, s.id, s.summary, s.host, s.publisher ?? '', ...(s.aliases ?? [])].some(value => value.toLocaleLowerCase().includes(term)));
  return <>
    {!!available.length && <section className="service-directory" aria-label="Available connectors">
      <h2>Available connectors</h2>
      <div className="directory-grid">
        {available.map(s => <button className="directory-entry" type="button" key={s.id}
          aria-label={'Connect ' + s.name} disabled={busy}
          onClick={() => { setHost(s.id === 'gitlab' ? 'https://gitlab.com' : ''); select(s); }}>
          <ConnectorGlyph label={s.name} size={26}/>
          <span><strong>{s.name} <BadgeCheck size={14} aria-label="Built-in configuration"/></strong>
            <small title={s.summary}>{s.summary}</small>
            <small>Connector · By {s.publisher ?? s.name.replace(' Docs', '')}{s.method === 'public' && ' · Public'}</small>
          </span>
        </button>)}
      </div>
    </section>}
    <Dialog open={!!selected} onOpenChange={open => { if (!open) close(); }}>
      <DialogContent title={(ru ? 'Подключить ' : 'Connect ') + (selected?.name ?? '') + (proposal ? '?' : '')}
        description={proposal ? (ru
          ? 'Подключение MCP будет доступно во всех проектах AnnaCode. Запросы к документации отправляются внешнему сервису. Установка через npm не требуется.'
          : 'Connect this MCP server across all AnnaCode projects. Documentation queries go to the external service. No npm installation is needed.') : selected?.detail}>
        {selected && <form className="service-form" onSubmit={e => { e.preventDefault(); void submit(selected); }}>
          {selected.source && <MessageLink href={selected.source}>{selected.publisher} · GitHub ↗</MessageLink>}
          {selected.id === 'gitlab' ? <Input label="GitLab address" type="url" required value={host} disabled={waiting}
            onChange={e => setHost(e.currentTarget.value)} /> :
            <div className="service-endpoint"><ConnectorGlyph label={selected.name} size={17}/>{selected.host}</div>}
          {selected.method === 'token' && <Input ref={input} required disabled={waiting} autoComplete="off" spellCheck={false}
            label={selected.id === 'slack' ? 'Slack MCP user token' : 'Personal access token'} type="password"/>}
          {ru ? <small>Сначала проверю список инструментов. После подключения их можно отключать по отдельности.</small> : <small>{usesServiceAccount(selected.id) ? 'Credentials stay in macOS Keychain. ' : ''}
            Connecting checks the tool list and enables the connector. You can turn individual tools off.</small>}
          {waiting && <small role="status">{ru ? 'Проверяю инструменты…' : selected.method === 'browser' ? 'Complete sign-in in your browser. Waiting for tools…' : 'Checking available tools…'}</small>}
          {error && <Alert tone="danger" title={error}/>}
          <div className="provider-actions">
            <Button type="button" variant="secondary" onClick={close}>{ru ? 'Отмена' : 'Cancel'}</Button>
            <Button type="submit" loading={waiting} disabled={waiting}>{ru ? 'Подключить' : selected.method === 'browser' ? 'Continue in browser' : 'Connect'}</Button>
          </div>
        </form>}
      </DialogContent>
    </Dialog>
  </>;
}
