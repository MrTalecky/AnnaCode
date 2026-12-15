import { useEffect, useState } from 'react';
import { ConnectorGlyph } from './connector-glyph';
import { ChevronDown, FileText, Network, Plus, X } from 'lucide-react';
import { addProjectReferences, getProjectContext, inspectConnectorTools, removeProjectReference, setConnectorToolEnabled,
  type LocalPlugin, type McpToolMetadata, type ProjectContext } from '../desktop';
import { Button } from './arc/button/button';
import { Switch } from './arc/switch/switch';
import { Alert } from './arc/alert/alert';

type ServerInfo = LocalPlugin['servers'][number];
type Catalog = { tools: McpToolMetadata[]; excluded: string[] };
const tokens = (tools: McpToolMetadata[]) => Math.ceil(tools.reduce((sum, t) => sum + t.schemaBytes, 0) / 4);

function ToolSummary({ tool }: { tool: McpToolMetadata }) {
  const description = tool.description?.replace(/\x60([^\x60]+)\x60|\*\*(.+?)\*\*/g, '$1$2').replace(/\s+/g, ' ').trim();
  const preview = description?.match(/^.*?[.!?](?=\s|$)/)?.[0] || description;
  if (!description || (preview === description && description.length <= 64)) {
    return <span className="tool-copy"><strong>{tool.name}</strong>{description && <small>{description}</small>}</span>;
  }
  return <details className="tool-copy">
    <summary>
      <strong>{tool.name}<ChevronDown size={13} aria-hidden="true"/></strong>
      <small>{preview}</small>
    </summary>
    <small>{description}</small>
  </details>;
}

function Knowledge({ project }: { project: string }) {
  const [context, setContext] = useState<ProjectContext>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    let active = true;
    getProjectContext(project).then(value => { if (active) setContext(value); }).catch(e => { if (active) setError(String(e)); });
    return () => { active = false; };
  }, [project]);
  async function update(id?: string) {
    setBusy(true); setError('');
    try {
      const next = id ? await removeProjectReference(project, id) : await addProjectReferences(project);
      if (next) setContext(next);
    } catch (e) { setError(String(e)); } finally { setBusy(false); }
  }
  return <section className="mcp-knowledge"><header><h3>Project knowledge</h3>
    <Button size="sm" variant="ghost" disabled={busy} onClick={() => void update()}><Plus size={14}/>Add file</Button></header>
    <small>{project}</small>
    {context?.files.map(file => <div className="mcp-file" key={file.id}><FileText size={16}/><span>{file.name}</span>
      <Button size="sm" variant="ghost" disabled={busy} aria-label={'Remove ' + file.name} onClick={() => void update(file.id)}><X size={14}/></Button></div>)}
    {error && <Alert tone="danger" title={error}/>}
  </section>;
}

export function McpServers({ plugins, project, focused, busy, onEnable, onToggle, onDisconnect, onPermissions }: {
  plugins: LocalPlugin[]; project?: string; focused?: string; busy: boolean; onEnable: (plugin: LocalPlugin) => void;
  onDisconnect: (plugin: LocalPlugin) => void;
  onPermissions: (id: string, excluded: string[]) => void;
  onToggle: (folder: string, server: string, enabled: boolean) => void;
}) {
  const [updated, setCatalogs] = useState<Record<string, Catalog>>({});
  const [loading, setLoading] = useState<Record<string, boolean>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  const servers = plugins.flatMap(plugin => plugin.servers.map(server => ({ plugin, server })))
    .sort((a, b) => Number(b.server.id === focused) - Number(a.server.id === focused));
  const catalogs: Record<string, Catalog> = {};
  for (const { plugin, server } of servers) {
    if (updated[server.id]) catalogs[server.id] = updated[server.id];
    else if (plugin.inspectedTools) catalogs[server.id] = { tools: plugin.inspectedTools, excluded: server.disabled_tools ?? [] };
  }
  const totals = servers.flatMap(({ plugin, server }) => plugin.enabled && server.enabled && catalogs[server.id]
    ? catalogs[server.id].tools.filter(t => !catalogs[server.id].excluded.includes(t.name)) : []);
  async function change(plugin: LocalPlugin, server: ServerInfo, tool?: string, enabled = true) {
    const id = server.id;
    setLoading(prev => ({ ...prev, [id]: true }));
    setErrors(prev => ({ ...prev, [id]: '' }));
    try {
      if (tool) {
        await setConnectorToolEnabled(plugin.folder, id, tool, enabled);
        const current = catalogs[id];
        const excluded = enabled ? current.excluded.filter(name => name !== tool) : [...current.excluded, tool];
        setCatalogs(prev => ({ ...prev, [id]: { ...current, excluded } }));
        onPermissions(id, excluded);
      } else {
        const tools = await inspectConnectorTools(plugin.folder, id);
        setCatalogs(prev => ({ ...prev, [id]: { tools, excluded: prev[id]?.excluded ?? server.disabled_tools ?? [] } }));
      }
    } catch (e) { setErrors(prev => ({ ...prev, [id]: String(e) })); }
    finally { setLoading(prev => ({ ...prev, [id]: false })); }
  }
  return <section className="mcp-directory" aria-label="MCP servers">
    <header><h2><Network size={18}/> MCP servers</h2><small>{servers.length} configured</small></header>
    {!!Object.keys(catalogs).length && <p>{totals.length} enabled tools in inspected catalogs · approximately {tokens(totals).toLocaleString()} schema tokens</p>}
    {totals.length > 0 && <div className="mcp-schema-share" aria-label="Share of inspected schema context by server">
      {servers.map(({ plugin, server }) => {
        const catalog = catalogs[server.id];
        if (!catalog || !plugin.enabled || !server.enabled) return null;
        const weight = tokens(catalog.tools.filter(t => !catalog.excluded.includes(t.name)));
        return weight > 0 && <span key={server.id} style={{ flexGrow: weight }} title={`${server.label || server.id} · about ${weight} tokens`}/>;
      })}
    </div>}
    {!servers.length && <p>No configured servers in this view.</p>}
    {servers.map(({ plugin, server }) => {
      const catalog = catalogs[server.id];
      const enabled = plugin.enabled && server.enabled;
      const title = (plugin.service && plugin.displayName) || server.label || server.id;
      const status = !enabled ? 'Disabled' : loading[server.id] ? 'Inspecting…'
        : errors[server.id] ? /authoriz|sign.in/i.test(errors[server.id]) ? 'Authorization required' : 'Inspection failed'
        : catalog ? 'Inspected' : 'Ready to inspect';
      return <details className="mcp-server" key={server.id} open={focused === server.id || undefined}><summary>
        <span className="connector-icon" aria-hidden="true"><ConnectorGlyph label={title} local={server.transport === 'stdio'}/></span>
        <span className="mcp-title"><strong>{title}</strong><small>{server.transport === 'stdio' ? 'Local process' : 'Remote HTTP'}
          {server.destination && ' · ' + server.destination}
          {catalog && ' · ' + catalog.tools.filter(t => !catalog.excluded.includes(t.name)).length + ' / ' + catalog.tools.length + ' tools'}
        </small></span>
        <span className="connector-status" data-state={!enabled ? 'off' : errors[server.id] ? 'error' : catalog ? 'ready' : 'idle'}>{status}</span>
        <ChevronDown size={15} aria-hidden="true"/>
      </summary><div className="mcp-body">
        <header>{!plugin.enabled && <Button size="sm" variant="secondary" disabled={busy} onClick={() => onEnable(plugin)}>Enable package</Button>}<Switch aria-label={'Allow ' + title + ' connector'} checked={enabled} disabled={busy || !plugin.enabled}
          onCheckedChange={v => onToggle(plugin.folder, server.id, v)}/>
          <Button size="sm" variant="secondary" disabled={!enabled || loading[server.id]} onClick={() => void change(plugin, server)}>
            {loading[server.id] ? 'Working…' : errors[server.id] ? 'Retry inspection' : catalog ? 'Refresh tools' : 'Connect and inspect tools'}</Button>
          {plugin.service && <Button size="sm" variant="ghost" disabled={busy || loading[server.id]} onClick={() => onDisconnect(plugin)}>Disconnect…</Button>}
        </header>
        {errors[server.id] && <Alert tone="danger" title={errors[server.id]}/>}
        {catalog && <div className="mcp-tools">{catalog.tools.map(tool => <div key={tool.name}>
          <ToolSummary tool={tool}/>
          <Switch aria-label={'Allow tool ' + tool.name} checked={enabled && !catalog.excluded.includes(tool.name)} disabled={!enabled || loading[server.id]}
            onCheckedChange={v => void change(plugin, server, tool.name, v)}/>
        </div>)}</div>}
      </div></details>;
    })}
    {project && <Knowledge key={project} project={project}/>}
  </section>;
}
