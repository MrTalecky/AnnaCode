import { SkillLibrary } from './skill-library';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Check, ChevronDown, ListFilter, MoreHorizontal, Plug, ArrowRight, BookOpen, Cable, CalendarDays, Database, Globe, Mail, MessageSquare, Palette, Search, ScrollText, LayoutGrid } from 'lucide-react';
import { useEffect, useState } from 'react';
import { importPlugin, listPlugins, removePlugin, setConnectorEnabled, setPluginEnabled, type LocalPlugin } from '../desktop';
import type { SelectedSkill } from '../sessions';
import { McpServers } from './mcp-servers';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';
import { EmptyState } from './arc/empty-state/empty-state';
import { Input } from './arc/input/input';
import { Switch } from './arc/switch/switch';

const kinds = ['All', 'Connectors', 'Skills'] as const;
const pluginStates = { all: 'Any status', enabled: 'Enabled', disabled: 'Disabled' } as const;
type PluginState = keyof typeof pluginStates;

const legacyPluginKey = 'agent-harness/plugins/v1';

type LegacyPlugin = Pick<LocalPlugin, 'folder' | 'name'>;

function restoreLegacyPlugins(): LegacyPlugin[] {
  try {
    const saved = JSON.parse(localStorage.getItem(legacyPluginKey) ?? '[]');
    return Array.isArray(saved) ? saved.filter(item => typeof item?.folder === 'string' && typeof item?.name === 'string') : [];
  } catch {
    return [];
  }
}

export function PluginCatalog({ customize, project, connector, disableSelection, onUseSkill, onDeactivate }: {
  customize?: boolean;
  project?: string;
  connector?: string;
  disableSelection: boolean; onUseSkill: (skill: SelectedSkill) => void; onDeactivate: (folder: string) => void;
}) {
  const [plugins, setPlugins] = useState<LocalPlugin[]>();
  const [legacy, setLegacy] = useState(restoreLegacyPlugins);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [showAll, setShowAll] = useState(false);
  const [kind, setKind] = useState<typeof kinds[number]>(connector ? 'Connectors' : customize ? 'Skills' : 'All');
  const [state, setState] = useState<PluginState>('all');
  const [selectedServer, setSelectedServer] = useState(connector);
  const [allServers, setAllServers] = useState(false);
  const [create, setCreate] = useState(0);
  const [query, setQuery] = useState('');
  const term = query.trim().toLocaleLowerCase();
  const focused = plugins?.find(plugin => plugin.servers.some(server => server.id === selectedServer));

  useEffect(() => {
    let current = true;
    listPlugins().then(items => { if (current) setPlugins(items); })
      .catch(error => { if (current) setError(String(error)); });
    return () => { current = false; };
  }, []);

  function forgetLegacy(folder: string) {
    const remaining = legacy.filter(item => item.folder !== folder);
    localStorage.setItem(legacyPluginKey, JSON.stringify(remaining));
    setLegacy(remaining);
  }

  async function change(operation: () => Promise<void>) {
    setBusy(true);
    setError('');
    try {
      await operation();
    } catch (problem) {
      setError(String(problem));
    } finally {
      setBusy(false);
    }
  }

  function add() {
    void change(async () => {
      const plugin = await importPlugin();
      if (!plugin) return;
      setCreate(0); setKind('All');
      setQuery('');
      setState('all');
      setShowAll(true);
      setPlugins(items => [...(items ?? []).filter(item => item.folder !== plugin.folder), plugin]);
      if (legacy.some(item => item.folder === plugin.folder)) forgetLegacy(plugin.folder);
    });
  }

  function toggle(plugin: LocalPlugin, enabled: boolean) {
    void change(async () => {
      await setPluginEnabled(plugin.folder, enabled);
      setPlugins(items => items?.map(item => item.folder === plugin.folder ? { ...item, enabled } : item));
      if (!enabled) onDeactivate(plugin.folder);
    });
  }

  function toggleConnector(folder: string, serverId: string, enabled: boolean) {
    void change(async () => {
      await setConnectorEnabled(folder, serverId, enabled);
      setPlugins(items => items?.map(plugin => plugin.folder === folder
        ? { ...plugin, servers: plugin.servers.map(server => server.id === serverId ? { ...server, enabled } : server) }
        : plugin));
    });
  }

  function remove(folder: string) {
    void change(async () => {
      await removePlugin(folder);
      setPlugins(items => items?.filter(item => item.folder !== folder));
      onDeactivate(folder);
    });
  }

  const pendingImport = legacy.filter(item => !plugins?.some(plugin => plugin.folder === item.folder));
  const serverMatches = (server: LocalPlugin['servers'][number]) =>
    [server.id, server.label, server.profile?.kind, ...(server.profile?.operations ?? []), ...(server.profile?.aliases ?? [])]
      .some(text => text?.toLocaleLowerCase().includes(term));
  const matches = plugins?.filter(plugin => {
    if (kind === 'Connectors' && !plugin.servers.length) return false;
    if (kind === 'Skills' && !plugin.skills.length) return false;
    if (state !== 'all' && plugin.enabled !== (state === 'enabled')) return false;
    if (!term || plugin.servers.some(serverMatches)) return true;
    return [plugin.name, plugin.displayName, plugin.description, plugin.folder,
      ...plugin.skills.flatMap(skill => [skill.name, skill.description])]
      .some(text => text?.toLocaleLowerCase().includes(term));
  }).sort((a, b) => Number(b === focused) - Number(a === focused));

  const connections = (matches ?? []).flatMap(plugin => plugin.servers
    .filter(server => !term || serverMatches(server))
    .map(server => ({plugin, server})));
  const connectorPlugins = kind === 'Connectors' && term ? matches?.map(plugin => {
    const servers = plugin.servers.filter(serverMatches);
    return servers.length ? { ...plugin, servers } : plugin;
  }) : matches;
  const overview = kind === 'All' && !term && state === 'all' && !!connections.length;
  return <>
    <div className="catalog-heading"><h1>{customize ? 'Customize' : 'Plugins'}</h1>
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button size="sm" variant="ghost" className="catalog-icon" aria-label="Plugin options"><MoreHorizontal size={17}/></Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" align="end">
          <DropdownMenu.Item className="chat-context-item" disabled={busy} onSelect={() => void change(async () => setPlugins(await listPlugins()))}>Refresh plugins</DropdownMenu.Item>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>
    </div>
    <div className="plugin-controls">
      <div className="catalog-search project-search">
        <Search size={16} aria-hidden="true" />
        <Input type="search" label="Search plugins and skills" placeholder="Search" value={query}
          onChange={event => { setSelectedServer(undefined); setQuery(event.currentTarget.value); }} />
      </div>
      <AnimatedChoices className="catalog-segments" label="Plugin type" value={kind}
        choices={(customize ? (['Skills', 'Connectors', 'All'] as const) : kinds).map(item => ({
          value: item, label: item, icon: <span className="customize-destination">
            {item === 'Skills' ? <ScrollText size={15}/> : item === 'Connectors' ? <Plug size={15}/> : <LayoutGrid size={15}/>}
            {item}</span>
        }))} onChange={value => { if (value !== kind) { setSelectedServer(undefined); setCreate(0); setKind(value); setShowAll(false); } }} />
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button type="button" size="sm" variant="ghost" className="catalog-icon" data-filtered={state !== 'all' || undefined}
          aria-label="Filter plugins by status" title={`Status · ${pluginStates[state]}`}><ListFilter size={16} aria-hidden="true" /></Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" sideOffset={5} align="end">
          <DropdownMenu.RadioGroup value={state} onValueChange={value => setState(value as PluginState)}>
            {(Object.keys(pluginStates) as PluginState[]).map(value => <DropdownMenu.RadioItem key={value} value={value}
              className="chat-context-item catalog-choice">{pluginStates[value]}<DropdownMenu.ItemIndicator><Check size={14} aria-hidden="true" /></DropdownMenu.ItemIndicator>
            </DropdownMenu.RadioItem>)}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button type="button" size="sm" aria-label="Add local plugin or skill" disabled={busy || (!plugins && !error)}>
          Add <ChevronDown size={14} aria-hidden="true"/>
        </Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" align="end" sideOffset={5}>
          <DropdownMenu.Item className="chat-context-item" disabled={disableSelection} onSelect={() => {
            setKind('Skills'); setState('all'); setQuery(''); setCreate(n => n + 1);
          }}>Create skill</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" onSelect={add}>Import plugin or skill folder</DropdownMenu.Item>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>
    </div>
    {error && <p className="activity-error" role="alert">{error}</p>}
    {plugins && kind === 'Skills' ? <SkillLibrary plugins={matches ?? []} busy={busy || disableSelection}
      onUse={onUseSkill} onToggle={toggle} create={create}
      onRefresh={items => { setPlugins(items); setState('all'); setQuery(''); }}/> : plugins && kind === 'Connectors' ? <McpServers plugins={connectorPlugins ?? []} project={project} focused={selectedServer} busy={busy || disableSelection} onToggle={toggleConnector} onEnable={plugin => toggle(plugin, true)}/> : plugins ? <section className="catalog-group plugin-group tab-reveal" key={kind}>
      <div className="plugin-heading"><h2>Your plugins</h2>
        {matches && (overview || matches.length > 4) && !term && <Button type="button" size="sm" variant="ghost" onClick={() => setShowAll(value => !value)}>
          {showAll ? 'Show fewer' : 'Show all'} <ArrowRight size={15} aria-hidden="true"/>
        </Button>}
      </div>
      {overview && !showAll && matches ? <p className="plugin-included">Included: {matches.slice(0,3).map(plugin => plugin.displayName || plugin.name).join(', ')}{matches.length > 3 && ' and ' + (matches.length - 3) + ' more'}</p> : matches?.length ? <ul className="catalog plugin-list">
        {(showAll || term ? matches : matches.slice(0, 4)).map(plugin => <PluginRow key={plugin.folder} plugin={plugin} focused={plugin === focused} busy={busy} kind={kind} disableSelection={disableSelection}
          onToggle={() => toggle(plugin, !plugin.enabled)} onToggleConnector={(id, enabled) => toggleConnector(plugin.folder, id, enabled)} onRemove={() => remove(plugin.folder)} onUseSkill={onUseSkill} />)}
      </ul> : <EmptyState className="page-empty" icon={<Plug size={23} />} title={plugins.length ? 'No matching plugins' : 'No plugins or skills installed'}
        description={plugins.length ? 'Try another search or filter.' : 'Add a local plugin folder or a folder with SKILL.md.'} />}
    </section> : !error && <p className="subtle" role="status">Loading plugins…</p>}
    {kind === 'All' && connections.length > 0 && <section className="plugin-group catalog-group">
      <div className="plugin-heading"><h2>Connectors</h2>
        {connections.length > 12 && <Button size="sm" variant="ghost" onClick={() => setAllServers(value => !value)}>
          {allServers ? 'Show fewer' : 'Show all'} <ArrowRight size={15} aria-hidden="true"/>
        </Button>}
      </div>
      <ul className="catalog plugin-list">
        {connections.slice(0, allServers || term ? undefined : 12).map(({plugin, server}) => {
          const label = server.label || server.id.split(':').pop() || server.id;
          const Icon = connectorIcon(label);
          const description = server.profile?.operations.join(', ').replaceAll('_', ' ') || plugin.description || 'Manage tools and permissions';
          return <li key={plugin.folder + ':' + server.id} className="plugin-card">
            <button type="button" className="plugin-summary" onClick={() => {
              setSelectedServer(server.id);
              setKind('Connectors');
              setQuery(label);
            }}>
              <Icon size={23} aria-hidden="true"/>
              <span className="catalog-copy"><strong>{label}</strong>
                <small title={description}>{description}</small>
                <small>Connector · {plugin.displayName || plugin.name}{(!plugin.enabled || server.enabled === false) && ' · Disabled'}</small>
              </span>
            </button>
          </li>;
        })}
      </ul>
    </section>}
    {!!pendingImport.length && <details className="catalog-group legacy-plugins">
      <summary>Previously imported ({pendingImport.length})</summary>
      <p className="subtle">Import these folders again to enable their tools and skills.</p>
      <ul className="catalog">
        {pendingImport.map(item => <li key={item.folder} className="catalog-row">
          <span className="catalog-copy"><strong>{item.name}</strong><small>{item.folder}</small></span>
          <Button size="sm" variant="ghost" aria-label={`Remove previous entry ${item.name}`}
            disabled={busy} onClick={() => void change(async () => forgetLegacy(item.folder))}>Remove</Button>
        </li>)}
      </ul>
    </details>}
  </>;
}

function connectorIcon(label: string) {
  if (/mail/i.test(label)) return Mail;
  if (/calendar/i.test(label)) return CalendarDays;
  if (/design|figma|canva/i.test(label)) return Palette;
  if (/sql|database|supabase/i.test(label)) return Database;
  if (/slack|chat|telegram/i.test(label)) return MessageSquare;
  if (/web|browser|search/i.test(label)) return Globe;
  if (/doc|notion|memory/i.test(label)) return BookOpen;
  return Cable;
}

function PluginRow({ plugin, focused, busy, kind, disableSelection, onToggle, onToggleConnector, onRemove, onUseSkill }: {
  plugin: LocalPlugin;
  focused: boolean;
  busy: boolean;
  kind: typeof kinds[number];
  disableSelection: boolean;
  onToggle: () => void;
  onToggleConnector: (serverId: string, enabled: boolean) => void;
  onRemove: () => void;
  onUseSkill: (skill: SelectedSkill) => void;
}) {
  const [expanded, setExpanded] = useState(focused);
  const name = plugin.displayName || plugin.name;
  const skills = kind !== 'Connectors' ? plugin.skills : [];
  const servers = kind !== 'Skills' ? plugin.servers : [];
  const capabilities = [
    plugin.servers.length && `${plugin.servers.length} MCP ${plugin.servers.length === 1 ? 'connector' : 'connectors'}`,
    plugin.skills.length && `${plugin.skills.length} ${plugin.skills.length === 1 ? 'skill' : 'skills'}`,
    plugin.version && `v${plugin.version}`,
  ].filter(Boolean).join(' · ') || 'Local plugin';
  return <li className="plugin-card" data-expanded={expanded || undefined}>
    <div className="catalog-row">
      <button className="plugin-summary" type="button" aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
        {skills.length ? <BookOpen size={22} aria-hidden="true"/> : <Plug size={22} aria-hidden="true"/>}
        <span className="catalog-copy"><strong title={name}>{name}</strong><small>{plugin.description || skills[0]?.description || capabilities}</small>
          <small>{plugin.description || skills[0]?.description ? capabilities : 'Local plugin'} · {plugin.enabled ? 'Enabled' : 'Disabled'}</small></span>
        <ChevronDown size={14} aria-hidden="true" className="plugin-chevron" />
      </button>

      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button type="button" size="sm" variant="ghost" className="catalog-icon"
          aria-label={`Actions for plugin ${name}`} disabled={busy}><MoreHorizontal size={17} aria-hidden="true" /></Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" sideOffset={5} align="end">
          <DropdownMenu.Item className="chat-context-item" onSelect={onToggle}>{plugin.enabled ? 'Disable plugin' : 'Enable plugin'}</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" data-danger onSelect={onRemove}>Remove from workspace</DropdownMenu.Item>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>
    </div>
    {expanded && <div className="plugin-components">
      {plugin.description && <p>{plugin.description}</p>}
      {skills.map(skill => <div key={skill.id} className="plugin-component">
        <span className="catalog-copy"><strong>{skill.name}</strong><small>{skill.description}</small></span>
        <Button type="button" size="sm" variant="secondary" aria-label={`Use skill ${skill.name}`}
          disabled={!plugin.enabled || busy || disableSelection}
          onClick={() => onUseSkill({ id: skill.id, name: skill.name, folder: plugin.folder })}>Use skill</Button>
      </div>)}
      {!!servers.length && <ul className="plugin-servers" aria-label="MCP connectors">
        {servers.map(server => {
          const label = server.label ?? server.id.split(':').at(-1);
          const enabled = plugin.enabled && server.enabled !== false;
          return <li key={server.id}>
            <span>{label}</span>
            <small>{[server.profile && { web: 'Web', browser: 'Browser', connector: 'Connector', native_app: 'Desktop app' }[server.profile.kind],
              server.transport === 'http' ? 'HTTP' : 'Local process',
              !plugin.enabled ? 'Plugin disabled' : enabled ? 'Approval required on use' : 'Off'].filter(Boolean).join(' · ')}</small>
            <Switch aria-label={`Allow ${label} connector`} checked={enabled} disabled={!plugin.enabled || busy || disableSelection}
              onCheckedChange={value => onToggleConnector(server.id, value)} />
          </li>;
        })}
      </ul>}
      {plugin.agents.map(agent => <div key={agent.id} className="plugin-component">
        <span className="catalog-copy"><strong>{agent.name}</strong><small>{agent.description} · {agent.readFiles ? 'Reads project files' : 'No tools'}</small></span>
        <Button type="button" size="sm" variant="secondary" aria-label={`Use agent ${agent.name}`}
          disabled={!plugin.enabled || busy || disableSelection}
          onClick={() => onUseSkill({ id: agent.id, name: agent.name, folder: plugin.folder, kind: 'agent' })}>Use agent</Button>
      </div>)}
      {plugin.issues.map((message, index) => <p className="subtle" key={`${index}:${message}`}>{message}</p>)}
      <p className="subtle">{plugin.folder}</p>
    </div>}
  </li>;
}
