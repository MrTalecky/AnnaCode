import * as Menu from '@radix-ui/react-dropdown-menu';
import { Check, ChevronRight, Globe, Plug, Settings2, Shield } from 'lucide-react';
import { useRef, useState } from 'react';
import { setConnectorEnabled, type LocalPlugin } from '../desktop';
import type { WorkspacePreferences } from '../workspace-preferences';

type SourcePreferences = Pick<WorkspacePreferences, 'useMemory' | 'referenceHistory' | 'webSearchMode'>;

export function ComposerSourcesMenu({ plugins, catalogError, busy, chatOnly, preferences, onPreferences, onConnectorChange, onManagePlugins, onSettings }: {
  plugins: LocalPlugin[] | undefined;
  catalogError: string;
  busy: boolean;
  chatOnly: boolean;
  preferences: SourcePreferences;
  onPreferences: (updates: Partial<SourcePreferences>) => void;
  onConnectorChange: (folder: string, serverId: string, enabled: boolean) => void;
  onManagePlugins: () => void;
  onSettings: (tab: 'assistant' | 'models') => void;
}) {
  const changeInFlight = useRef(false);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState('');
  const connectors = plugins?.flatMap(plugin => plugin.servers.map(server => ({ plugin, server }))) ?? [];
  const hasIssues = plugins?.some(plugin => plugin.issues.length > 0);

  async function changeConnector(folder: string, serverId: string, enabled: boolean) {
    if (busy || changeInFlight.current) return;
    changeInFlight.current = true;
    setPending(true);
    setError('');
    try {
      await setConnectorEnabled(folder, serverId, enabled);
      onConnectorChange(folder, serverId, enabled);
    } catch (problem) {
      setError(String(problem));
    } finally {
      changeInFlight.current = false;
      setPending(false);
    }
  }

  return <>
    <Menu.Sub>
      <Menu.SubTrigger className="chat-context-item chat-sub-trigger">
        <Plug size={15} aria-hidden="true" /><span>Connectors</span><ChevronRight size={14} aria-hidden="true" />
      </Menu.SubTrigger>
      <Menu.Portal><Menu.SubContent className="chat-context chat-submenu composer-sources-menu" aria-label="Connectors"
        collisionPadding={8} sideOffset={4}>
        {connectors.map(({ plugin, server }) => {
          const checked = plugin.enabled && server.enabled !== false && !chatOnly;
          const status = !plugin.enabled ? 'Plugin disabled' : server.enabled === false ? 'Off'
            : chatOnly ? 'Unavailable for this model' : 'Approval required on use';
          return <Menu.CheckboxItem className="chat-context-item composer-source-option" key={server.id} checked={checked}
            textValue={server.label ?? server.id} disabled={busy || pending || !plugin.enabled || chatOnly}
            onSelect={event => event.preventDefault()} onCheckedChange={enabled => void changeConnector(plugin.folder, server.id, enabled)}>
            <span className="composer-source-check"><Menu.ItemIndicator><Check size={14} aria-hidden="true" /></Menu.ItemIndicator></span>
            <span><strong>{server.label ?? server.id.split(':').at(-1)}</strong><small>{plugin.displayName || plugin.name} · {status}</small></span>
          </Menu.CheckboxItem>;
        })}
        {!connectors.length && !catalogError && <Menu.Label className="composer-menu-note">
          {plugins ? 'No connectors installed' : 'Loading connectors…'}
        </Menu.Label>}
        {hasIssues && <Menu.Label className="composer-menu-note">Review plugin configuration in Plugins.</Menu.Label>}
        {(catalogError || error) && <div className="composer-menu-note" role="alert">{catalogError || error}</div>}
        <Menu.Separator className="chat-context-divider" />
        <Menu.Item className="chat-context-item" onSelect={onManagePlugins}><Settings2 size={15} aria-hidden="true" />Manage plugins…</Menu.Item>
      </Menu.SubContent></Menu.Portal>
    </Menu.Sub>
    <Menu.Sub>
      <Menu.SubTrigger className="chat-context-item chat-sub-trigger">
        <Shield size={15} aria-hidden="true" /><span>Memory and history</span><ChevronRight size={14} aria-hidden="true" />
      </Menu.SubTrigger>
      <Menu.Portal><Menu.SubContent className="chat-context chat-submenu composer-sources-menu" aria-label="Memory and history"
        collisionPadding={8} sideOffset={4}>
        <Menu.Label className="composer-menu-note">Workspace preferences</Menu.Label>
        <Menu.CheckboxItem className="chat-context-item composer-source-option" checked={preferences.referenceHistory}
          onSelect={event => event.preventDefault()} onCheckedChange={referenceHistory => onPreferences({ referenceHistory })}>
          <span className="composer-source-check"><Menu.ItemIndicator><Check size={14} aria-hidden="true" /></Menu.ItemIndicator></span>
          Search and reference past chats
        </Menu.CheckboxItem>
        <Menu.CheckboxItem className="chat-context-item composer-source-option" checked={preferences.useMemory}
          onSelect={event => event.preventDefault()} onCheckedChange={useMemory => onPreferences({ useMemory })}>
          <span className="composer-source-check"><Menu.ItemIndicator><Check size={14} aria-hidden="true" /></Menu.ItemIndicator></span>
          Use workspace memory
        </Menu.CheckboxItem>
        <Menu.Item className="chat-context-item" onSelect={() => onSettings('assistant')}>
          <Settings2 size={15} aria-hidden="true" />Memory settings…
        </Menu.Item>
      </Menu.SubContent></Menu.Portal>
    </Menu.Sub>
    <Menu.Item className="chat-context-item composer-source-option" onSelect={() => onSettings('models')}>
      <Globe size={15} aria-hidden="true" />Web search settings…
      {preferences.webSearchMode === 'off' && <small className="composer-source-trailing">Off</small>}
    </Menu.Item>
  </>;
}
