import { SkillLibrary } from './skill-library';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Check, ChevronDown, ListFilter, MoreHorizontal, Plug, ArrowRight, MessageCircle, BadgeCheck, ChevronLeft, FileArchive, FolderOpen, FileJson, Search, ScrollText } from 'lucide-react';
import { useEffect, useState } from 'react';
import { ConnectorGlyph } from './connector-glyph';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { installPackage, importPlugin, listPlugins, removePlugin, setConnectorEnabled, setPluginEnabled, type LocalPlugin } from '../desktop';
import type { SelectedSkill } from '../sessions';
import { GitHubInstaller } from './github-installer';
import { ServiceDirectory, usesServiceAccount } from './service-directory';
import { McpServers } from './mcp-servers';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';
import type { SkillProposal } from '../chat-cards';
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

const templates: SkillProposal[] = [
  { name: 'review-changes', description: 'Review a diff and identify regressions', instructions: 'Read the current diff and the surrounding code. Prioritize user-visible regressions. For each finding give a file, line, reproduction and suggested test. Separate uncertainty from confirmed findings. Do not edit files.' },
  { name: 'release-notes', description: 'Turn recent commits into release notes', instructions: 'Confirm the version range, then inspect the commits in that range. Group user-visible changes into features, fixes and migration steps. Cite commit IDs. Flag unknowns and return a draft without publishing.' },
  { name: 'meeting-notes', description: 'Extract decisions, owners and open questions', instructions: 'Summarize the supplied notes. List decisions with rationale, then actions with owner and due date. Mark missing details as unknown and end with open questions.' },
  { name: 'test-plan', description: 'Plan checks for a feature or bug fix', instructions: 'Identify acceptance criteria from the request. For each one, give a setup, action and expected outcome. Include a failure case and a boundary case. Mark these as planned checks, never as executed results.' },
];

export function PluginCatalog({ settings, browse, customize, project, connector, disableSelection, onUseSkill, onDeactivate }: {
  settings?: boolean; browse?: () => void; customize?: boolean;
  project?: string;
  connector?: string;
  disableSelection: boolean; onUseSkill: (skill: SelectedSkill) => void; onDeactivate: (folder: string) => void;
}) {
  const [github, setGithub] = useState(false);
  const [plugins, setPlugins] = useState<LocalPlugin[]>();
  const [legacy, setLegacy] = useState(restoreLegacyPlugins);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [recent, setRecent] = useState('');
  const [removing, setRemoving] = useState<LocalPlugin>();
  const [showAll, setShowAll] = useState(false);
  const [kind, setKind] = useState<typeof kinds[number]>(connector ? 'Connectors' : customize ? 'Skills' : 'All');
  const [state, setState] = useState<PluginState>('all');
  const [selectedServer, setSelectedServer] = useState(connector);
  const [skillId, setSkillId] = useState('');
  const [template, setTemplate] = useState<SkillProposal>();
  const [create, setCreate] = useState(0);
  const [query, setQuery] = useState('');
  const term = query.trim().toLocaleLowerCase();
  const added = plugins?.find(item => item.folder === recent);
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

  function installed(plugin: LocalPlugin) {
    setGithub(false);
    setSkillId('');
    setRecent(plugin.folder);
    setSelectedServer(undefined);
    setCreate(0); setKind('All');
    setQuery('');
    setState('all');
    setShowAll(true);
    setPlugins(items => [plugin, ...(items ?? []).filter(item => item.folder !== plugin.folder)]);
    if (legacy.some(item => item.folder === plugin.folder)) forgetLegacy(plugin.folder);
  }

  function add(source: 'folder' | 'package' | 'mcp') {
    void change(async () => {
      const plugin = source === 'folder' ? await importPlugin() : await installPackage(source === 'mcp');
      if (!plugin) return;
      installed(plugin);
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
      setSelectedServer(undefined);
      setRemoving(undefined);
      setPlugins(items => items?.filter(item => item.folder !== folder));
      onDeactivate(folder);
    });
  }

  const pendingImport = legacy.filter(item => !plugins?.some(plugin => plugin.folder === item.folder));
  const serverMatches = (server: LocalPlugin['servers'][number]) =>
    [server.id, server.label, server.profile?.kind, ...(server.profile?.operations ?? []), ...(server.profile?.aliases ?? [])]
      .some(text => text?.toLocaleLowerCase().includes(term));
  const active = (plugin: LocalPlugin) => plugin.enabled && (!plugin.servers.length || plugin.servers.some(s => s.enabled !== false) || !!plugin.skills.length);
  const matches = plugins?.filter(plugin => {
    if (kind === 'Connectors' && !plugin.servers.length) return false;
    if (kind === 'Skills' && !plugin.skills.length) return false;
    if (state !== 'all' && active(plugin) !== (state === 'enabled')) return false;
    if (!term || plugin.servers.some(serverMatches)) return true;
    return [plugin.name, plugin.displayName, plugin.description, plugin.folder,
      ...plugin.skills.flatMap(skill => [skill.name, skill.description])]
      .some(text => text?.toLocaleLowerCase().includes(term));
  }).sort((a, b) => Number(b === focused) - Number(a === focused));

  const rows = (matches ?? []).flatMap(plugin => kind === 'Skills'
    ? plugin.skills.filter(skill => !term || [skill.name, skill.description, plugin.name, plugin.displayName].some(v => v?.toLowerCase().includes(term)))
      .map(skill => ({ ...plugin, skills: [skill] }))
    : [plugin]);
  const attention = (plugin: LocalPlugin) => !!plugin.issues.length;
  const rank = (plugin: LocalPlugin) => attention(plugin) ? 0 : !active(plugin) ? 3 : plugin.servers.length ? 1 : 2;
  rows.sort((a,b) => Number(b === added) - Number(a === added) || rank(a) - rank(b));
  const suggestions = templates.filter(t => !plugins?.some(p => p.skills.some(s => s.name === t.name))
    && (t.name + ' ' + t.description).toLowerCase().includes(term));
  function renderRows(items: LocalPlugin[]) {
    return <ul className="catalog plugin-list installed-list">{items.map(plugin =>
      <PluginRow key={kind === 'Skills' ? plugin.folder + ':' + plugin.skills[0].id : plugin.folder} plugin={plugin} focused={plugin === added}
        busy={busy} kind={kind} disableSelection={disableSelection}
        onOpen={plugin.servers.length && kind !== 'Skills' ? () => {
          setSelectedServer(plugin.servers.find(serverMatches)?.id ?? plugin.servers[0].id);
          setKind('Connectors'); setQuery('');
        } : !settings && kind === 'Skills' ? () => setSkillId(plugin.skills[0].id) : undefined}
        onToggle={() => toggle(plugin, !plugin.enabled)} onToggleConnector={(id, enabled) => toggleConnector(plugin.folder, id, enabled)}
        onRemove={() => plugin.installed ? setRemoving(plugin) : remove(plugin.folder)} onUseSkill={onUseSkill} />)}
    </ul>;
  }
  const inEditor = kind === 'Skills' && (!!skillId || !!create || customize);
  const inspecting = kind === 'Connectors' && !!selectedServer;
  return <div className="plugins-view">
    {!settings && !customize && !inEditor && !inspecting && <section className="explore-home">
      <h1>Explore</h1>
      <h2>Apps and extensions</h2>
      <div className="explore-links">
        {(['Connectors','Skills'] as const).map(type => <button key={type} onClick={() => {
          setKind(type); setState('all'); setQuery(''); setShowAll(false);
          requestAnimationFrame(() => document.querySelector('.explore-home + .catalog-heading')?.scrollIntoView({block:'start'}));
        }}>
          {type === 'Connectors' ? <Plug size={20}/> : <ScrollText size={20}/>}
          {type}<small>{type === 'Connectors' ? 'Services and MCP' : 'Reusable workflows'}</small>
        </button>)}
        <button disabled={busy || disableSelection || (!plugins && !error)} onClick={() => setGithub(true)}>
          <ConnectorGlyph label="GitHub" size={20}/>GitHub<small>Install from a repository</small>
        </button>
        <button disabled={busy || disableSelection || (!plugins && !error)} onClick={() => add('package')}>
          <FileArchive size={20}/>Local package<small>Import a plugin or skill</small>
        </button>
      </div>
    </section>}
    {!settings && <div className="catalog-heading">{customize ? <h1>Customize</h1> : <h2>Plugins</h2>}
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button size="sm" variant="ghost" className="catalog-icon" aria-label="Plugin options"><MoreHorizontal size={17}/></Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" align="end">
          <DropdownMenu.Item className="chat-context-item" disabled={busy} onSelect={() => void change(async () => setPlugins(await listPlugins()))}>Refresh plugins</DropdownMenu.Item>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>
    </div>}
    <div className="plugin-controls">
      <div className="catalog-search project-search">
        <Search size={16} aria-hidden="true" />
        <Input type="search" disabled={!!inEditor} label="Search plugins and skills" placeholder={settings ? 'Filter your plugins' : 'Search'} value={query}
          onChange={event => { setSelectedServer(undefined); setQuery(event.currentTarget.value); }} />
      </div>
      <AnimatedChoices className="catalog-segments" label="Plugin type" value={kind}
        choices={(customize ? (['Skills', 'Connectors', 'All'] as const) : kinds).map(item => ({
          value: item, label: item
        }))} onChange={value => { if (value !== kind || inspecting || inEditor) { setSelectedServer(undefined); setCreate(0); setSkillId(''); setTemplate(undefined); setKind(value); setShowAll(false); } }} />
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button type="button" size="sm" variant="ghost" className="catalog-icon" data-filtered={state !== 'all' || undefined}
          aria-label="Filter plugins by status" title={`Status · ${pluginStates[state]}`}><ListFilter size={16} aria-hidden="true" /></Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" sideOffset={5} align="end">
          <DropdownMenu.RadioGroup value={state} onValueChange={value => { setSelectedServer(undefined); setState(value as PluginState); }}>
            {(Object.keys(pluginStates) as PluginState[]).map(value => <DropdownMenu.RadioItem key={value} value={value}
              className="chat-context-item catalog-choice">{pluginStates[value]}<DropdownMenu.ItemIndicator><Check size={14} aria-hidden="true" /></DropdownMenu.ItemIndicator>
            </DropdownMenu.RadioItem>)}
          </DropdownMenu.RadioGroup>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>
      {!settings && <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button type="button" size="sm" aria-label="Add local plugin or skill" disabled={busy || (!plugins && !error)}>
          Add <ChevronDown size={14} aria-hidden="true"/>
        </Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" align="end" sideOffset={5}>
          <DropdownMenu.Item className="chat-context-item" disabled={disableSelection} onSelect={() => {
            setTemplate(undefined); setSkillId(''); setKind('Skills'); setState('all'); setQuery(''); setCreate(n => n + 1);
          }}><ScrollText size={16} aria-hidden="true"/>Create skill</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" onSelect={() => {
            setKind('Connectors'); setState('all'); setQuery(''); setSelectedServer(undefined);
            requestAnimationFrame(() => document.querySelector('.service-directory')?.scrollIntoView({ block: 'start' }));
          }}><Plug size={16} aria-hidden="true"/>Browse connectors</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" disabled={disableSelection} onSelect={() => setGithub(true)}>
            <ConnectorGlyph label="GitHub" size={16}/>Install from GitHub…</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" onSelect={() => add('package')}>
            <FileArchive size={16} aria-hidden="true"/>Install plugin or skill…</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" onSelect={() => add('mcp')}>
            <FileJson size={16} aria-hidden="true"/>Import MCP configuration…</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" onSelect={() => add('folder')}>
            <FolderOpen size={16} aria-hidden="true"/>Link plugin or skill folder…</DropdownMenu.Item>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>}
    </div>
    {error && <p className="activity-error" role="alert">{error}</p>}
    <Dialog open={!!removing} onOpenChange={open => { if (!open) setRemoving(undefined); }}>
      <DialogContent title={removing?.service ? `Disconnect ${removing.displayName || removing.name}?` : "Uninstall package?"} aria-describedby={undefined}>
        {removing?.service ? <p>Remove {removing.displayName || removing.name} and its local settings from AnnaCode.
          {usesServiceAccount(removing.service) && ' Saved credentials will be deleted from Keychain. To revoke access, use the provider’s account settings.'}</p> :
          <p>Remove the installed copy of {removing?.displayName || removing?.name} and its settings. The original file stays on disk.</p>}
        <div className="provider-actions">
          <Button variant="secondary" disabled={busy} onClick={() => setRemoving(undefined)}>Cancel</Button>
          <Button disabled={busy} onClick={() => removing && remove(removing.folder)}>{removing?.service ? "Disconnect" : "Uninstall"}</Button>
        </div>
      </DialogContent>
    </Dialog>
    {github && <GitHubInstaller onClose={() => setGithub(false)} onInstalled={installed}/>}
    {(inspecting || inEditor) && <Button size="sm" variant="ghost" onClick={() => {
      setSelectedServer(undefined); setSkillId(''); setCreate(0); setTemplate(undefined); if (customize) setKind('All');
    }}><ChevronLeft size={14}/>Back to plugins</Button>}
    {plugins && inEditor ? <SkillLibrary plugins={plugins} busy={busy || disableSelection} initial={skillId} template={template}
      onUse={onUseSkill} onToggle={toggle} create={create}
      onRefresh={items => { setPlugins(items); setState('all'); setQuery(''); }}/> : plugins && inspecting ? <>
      <McpServers plugins={matches ?? []} project={project} focused={selectedServer} busy={busy || disableSelection}
        onPermissions={(id, excluded) => setPlugins(items => items?.map(plugin => ({ ...plugin,
          servers: plugin.servers.map(server => server.id === id ? { ...server, disabled_tools: excluded } : server)
        })))}
        onDisconnect={setRemoving} onToggle={toggleConnector} onEnable={plugin => toggle(plugin, true)}/>
    </> : plugins ? <>
      {added && !term && state === 'all' && <div className="package-review">
        <span role="status"><strong>{added.displayName || added.name}</strong> · {added.installed ? 'Installed' : 'Linked'} · {added.enabled ? 'Enabled' : 'Disabled'}</span>
        <small>{added.enabled ? 'Available to new requests.' : added.servers.length
          ? 'Review these servers before enabling. They can run programs or contact external services.'
          : 'Review the instructions before enabling this package.'}</small>
        <div className="provider-actions">
          {!added.enabled && <Button size="sm" disabled={busy || disableSelection} onClick={() => toggle(added, true)}>Enable package</Button>}
          <Button size="sm" variant="ghost" onClick={() => setRecent('')}>Dismiss</Button>
        </div>
      </div>}
      {settings ? <>
        {['Needs attention','Active','Disabled'].map((title,index) => {
          const group = rows.filter(p => (attention(p) ? 0 : active(p) ? 1 : 2) === index);
          if (!group.length) return null;
          return <section key={title}><h2>{title}</h2>
            {kind === 'All' && index === 1 ? [true,false].map(conn => {
              const subset = group.filter(p => !!p.servers.length === conn);
              return subset.length ? <div key={String(conn)}><h3>{conn ? 'Connectors' : 'Other plugins'}</h3>{renderRows(subset)}</div> : null;
            }) : renderRows(group)}</section>;
        })}
        {browse && <button type="button" className="browse-link" onClick={browse}>Find and add more plugins <ArrowRight size={15}/></button>}
      </> : !!rows.length && <section>
        <div className="plugin-heading"><h2>Your plugins</h2>
          {rows.length > 4 && !term && <Button size="sm" variant="ghost" onClick={() => setShowAll(!showAll)}>
            {showAll ? 'Show fewer' : 'Show all'} <ArrowRight size={15}/>
          </Button>}
        </div>
        {renderRows(showAll || term ? rows : rows.slice(0,4))}
        {!showAll && !term && rows.length > 4 && <button className="more-plugins" onClick={() => setShowAll(true)}>
          {rows.slice(4,7).map(p => kind === 'Skills' ? p.skills[0].name : p.displayName || p.name).join(', ')}
          {rows.length > 7 && ' and ' + (rows.length - 7) + ' more'}
        </button>}
      </section>}
      {!rows.length && <p className="subtle">{term || state !== 'all' ? 'No matching plugins' : 'No installed ' + (kind === 'All' ? 'plugins' : kind.toLowerCase()) + ' yet.'}</p>}
      {!settings && state === 'all' && kind !== 'Skills' && <ServiceDirectory plugins={plugins} busy={busy || disableSelection} term={term} onConnected={plugin => {
        setPlugins(items => [plugin, ...(items ?? []).filter(item => item.folder !== plugin.folder)]);
        setKind('Connectors'); setSelectedServer(plugin.servers[0]?.id); setQuery(''); setRecent('');
        requestAnimationFrame(() => document.querySelector('.mcp-server[open]')?.scrollIntoView({ block: 'nearest' }));
      }}/>}
      {!settings && state === 'all' && kind !== 'Connectors' && !!suggestions.length && <section>
        <h2>Skill templates</h2>
        <div className="directory-grid">{suggestions.map(t => <button key={t.name} className="directory-entry"
          disabled={busy || disableSelection} onClick={() => { setTemplate(t); setKind('Skills'); setCreate(n => n+1); }}>
          <span className="skill-mark"><Plug size={16}/></span><span><strong>{t.name}</strong><small>{t.description}</small><small>Skill · By AnnaCode</small></span>
        </button>)}</div>
      </section>}
    </> : !error && <p role="status">Loading plugins…</p>}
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
  </div>;
}

function PluginRow({ onOpen, plugin, focused, busy, kind, disableSelection, onToggle, onToggleConnector, onRemove, onUseSkill }: {
  plugin: LocalPlugin;
  onOpen?: () => void; focused: boolean;
  busy: boolean;
  kind: typeof kinds[number];
  disableSelection: boolean;
  onToggle: () => void;
  onToggleConnector: (serverId: string, enabled: boolean) => void;
  onRemove: () => void;
  onUseSkill: (skill: SelectedSkill) => void;
}) {
  const [expanded, setExpanded] = useState(focused);
  useEffect(() => { if (focused) setExpanded(true); }, [focused]);
  const name = kind === 'Skills' ? plugin.skills[0].name : plugin.displayName || plugin.name;
  const skills = kind !== 'Connectors' ? plugin.skills : [];
  const servers = kind !== 'Skills' ? plugin.servers : [];
  const single = skills.length === 1 && !servers.length ? skills[0] : undefined;
  const subtitle = plugin.service ? 'Connector · By ' + name.replace(' Docs','') :
    servers.length ? (servers[0].transport === 'stdio' ? 'Local dev · Local MCP server' : 'Connector · Remote MCP server') :
    single ? 'Skill · ' + (single.id.startsWith('personal:') ? 'By you' : plugin.name) : 'Plugin · ' + plugin.name;
  return <li className="plugin-card" data-expanded={expanded || undefined}>
    <div className="catalog-row">
      <button className="plugin-summary" type="button" aria-expanded={onOpen ? undefined : expanded} onClick={onOpen ?? (() => setExpanded(!expanded))}>
        {servers.length ? <ConnectorGlyph label={plugin.service || servers[0].label || servers[0].id} size={26}/> : <span className="skill-mark"><Plug size={16}/></span>}
        <span className="catalog-copy"><strong title={name}>{name} {plugin.service && <BadgeCheck size={14} aria-label="Built-in configuration"/>}</strong>
          <small>{subtitle}</small></span>
      </button>
      {!!plugin.issues.length && <small title={plugin.issues.join(' · ')}>Needs attention</small>}
      {(!plugin.enabled || (servers.length > 0 && servers.every(s => s.enabled === false))) && <small>Disabled</small>}
      {single && plugin.enabled && <Button size="sm" variant="ghost" className="catalog-icon quick-use" disabled={disableSelection || busy}
        aria-label={'Chat with ' + single.name} onClick={() => onUseSkill({ id: single.id, name: single.name, folder: plugin.folder })}><MessageCircle size={16}/></Button>}
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button type="button" size="sm" variant="ghost" className="catalog-icon"
          aria-label={`Actions for plugin ${name}`} disabled={busy}><MoreHorizontal size={17} aria-hidden="true" /></Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" sideOffset={5} align="end">
          <DropdownMenu.Item className="chat-context-item" onSelect={() => setExpanded(!expanded)}>{expanded ? 'Hide details' : 'Show details'}</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" disabled={disableSelection} onSelect={onToggle}>{plugin.enabled ? 'Disable plugin' : 'Enable plugin'}</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" data-danger onSelect={onRemove}>{plugin.service ? 'Disconnect…' : plugin.installed ? 'Uninstall…' : 'Remove from workspace'}</DropdownMenu.Item>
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
              server.transport === 'http' ? 'HTTP' : 'Local process', server.destination,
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
      {!plugin.installed && <p className="subtle">{plugin.folder}</p>}
    </div>}
  </li>;
}
