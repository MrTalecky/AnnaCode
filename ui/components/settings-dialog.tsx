import { Network, Check, ChevronRight, Download, ChartNoAxesColumn, Code2, FlaskConical, Ghost, Keyboard, Monitor, Moon, Palette, Plug, Search, Settings2, Shield, Sparkles, Sun, UserRound } from 'lucide-react';
import { LayoutGroup, motion } from 'motion/react';
import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import { productCounts, listPlugins, type LocalPlugin, exportConversation, providerKeyStatus, type CredentialTarget, type DictationLanguage, type WebSearchMode } from '../desktop';
import type { Chat } from '../sessions';
import { colorSchemes, contextLimit, paletteRoles, palettes, preferenceChoices, writingProfileLimit, type PaletteRole, type WorkspacePreferences } from '../workspace-preferences';
import { writingPreferenceLimit, writingScopes, type WritingScope } from '../writing-preferences';
import { AppUpdates, type useAppUpdates } from './app-updates';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Input } from './arc/input/input';
import { Select } from './arc/select/select';
import { Switch } from './arc/switch/switch';
import { motionTokens } from './arc/lib/motion-tokens';
import { Textarea } from './arc/textarea/textarea';
import type { ThemePreference } from './arc/user-menu/user-menu';
import type { ComposerPreferences } from './composer';
import { AgentRouting } from './agent-routing';
import { ModelFields, ProviderCredentials } from './model-dialog';
import { OptimizationPanel } from './optimization-panel';
import { UsageSettings } from './usage-settings';

const braveSearch: CredentialTarget = { kind: 'brave_search' };

const sections = [
  { id: 'profile', label: 'Profile', icon: UserRound, search: 'name local account avatar' },
  { id: 'appearance', label: 'Appearance', icon: Palette, search: 'theme scheme anna paper slate palette accent colors fonts interface response transcript width motion contrast accessibility dark light' },
  { id: 'assistant', label: 'Assistant', icon: Sparkles, search: 'instructions memory preferences personalization writing profile tone import export' },
  { id: 'models', label: 'Models & API keys', icon: Settings2, search: 'model connection provider harness guided standard slow timeout key endpoint ollama anthropic openai context code brave search web' },
  { id: 'agents', label: 'Agents', icon: Network, search: 'subagent model routing explorer editor local verifier inherit' },
  { id: 'usage', label: 'Usage', icon: ChartNoAxesColumn, search: 'tokens requests sessions models limits telemetry consumption billing cost' },
  { id: 'composer', label: 'Composer', icon: Code2, search: 'dictation language microphone send enter keyboard' },
  { id: 'privacy', label: 'Privacy', icon: Shield, search: 'statistics analytics incognito data history past chats reference local provider' },
  { id: 'plugins', label: 'Plugins', icon: Plug, search: 'extensions skills connectors mcp import' },
  { id: 'experiments', label: 'Experiments', icon: FlaskConical, search: 'agent improvement insights GEPA HALO эксперименты улучшение агента' },
  { id: 'updates', label: 'Updates', icon: Download, search: 'release version check install restart about' },
  { id: 'shortcuts', label: 'Keyboard shortcuts', icon: Keyboard, search: 'hotkeys key bindings navigation search send shortcuts' },
] as const;
export type SettingsTab = typeof sections[number]['id'];
const themes = [
  { value: 'system', label: 'System theme', icon: <Monitor size={16} aria-hidden="true" /> },
  { value: 'light', label: 'Light theme', icon: <Sun size={16} aria-hidden="true" /> },
  { value: 'dark', label: 'Dark theme', icon: <Moon size={16} aria-hidden="true" /> },
] as const;

function SettingRow({ title, description, children }: { title: string; description?: string; children?: ReactNode }) {
  return <div className="setting-row"><div><strong>{title}</strong>{description && <p>{description}</p>}</div>{children}</div>;
}

function ProductStatistics() {
  const [view, setView] = useState<Awaited<ReturnType<typeof productCounts>>>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(false);
  useEffect(() => {
    let mounted = true;
    productCounts().then(status => { if (mounted) setView(status); })
      .catch(() => { if (mounted) setError(true); });
    return () => { mounted = false; };
  }, []);
  async function change(enabled: boolean) {
    setBusy(true);
    try { setView(await productCounts(enabled)); setError(false); }
    catch { setError(true); }
    finally { setBusy(false); }
  }
  const summary = (values: Record<string, number>) =>
    Object.entries(values).map(([label, count]) => label[0].toUpperCase() + label.slice(1) + ' ' + count.toLocaleString()).join(' · ');
  return <>
    {view && <SettingRow title="App statistics" description={(view.remote
      ? 'Send mode, outcome and app version to AnnaCode. The host can see network metadata.'
      : 'Count modes and outcomes only on this device. Nothing is sent.')
      + ' Excludes incognito and background runs. Turning this off clears local counts.'}>
      <Switch aria-label="App statistics" checked={view.counts.enabled} disabled={busy}
        onCheckedChange={enabled => void change(enabled)} />
    </SettingRow>}
    {view?.counts.enabled && <details className="privacy-info">
      <summary>Local counts<ChevronRight size={15} aria-hidden="true" /></summary>
      <p>{summary(view.counts.modes) || 'No turns recorded yet.'}</p>
      <p>{summary(view.counts.outcomes)}</p>
    </details>}
    {error && <p role="alert">App statistics are unavailable. Reopen Settings to retry.</p>}
  </>;
}

function Appearance({ preferences, theme, onTheme, onPreferences }: {
  preferences: WorkspacePreferences; theme: ThemePreference;
  onTheme: (theme: ThemePreference, trigger: HTMLButtonElement) => void; onPreferences: (updates: Partial<WorkspacePreferences>) => void;
}) {
  const controls = {
    fontSize: 'Text size', agentSize: 'Agent row size', interfaceFont: 'Interface font', responseFont: 'Chat font', transcriptWidth: 'Transcript width',
    motion: 'Motion', contrast: 'Contrast',
  } as const;
  const labels = { motion: 'Controls transitions and animated status indicators.', contrast: 'Makes text and controls easier to distinguish.' };
  const draw = (field: keyof typeof controls) => <SettingRow key={field} title={controls[field]}
    description={field === 'motion' || field === 'contrast' ? labels[field] : undefined}>
    <Select label={controls[field]} value={preferences[field]} options={[...preferenceChoices[field]]}
      onValueChange={value => onPreferences({ [field]: value })} />
  </SettingRow>;
  return <><h2>General</h2>
    <SettingRow title="Theme"><AnimatedChoices choices={themes} value={theme} label="Theme" onChange={onTheme} /></SettingRow>
    <h3>Color scheme</h3>
    <div className="scheme-choices" role="group" aria-label="Color scheme">
      {(Object.keys(colorSchemes) as WorkspacePreferences['scheme'][]).map(id =>
        <button key={id} type="button" aria-pressed={preferences.scheme === id} onClick={() => onPreferences({scheme: id})}>
          <span className="scheme-sample" data-swatch={id} aria-hidden="true"><i /><i /><i /></span>
          <span>{colorSchemes[id]}{preferences.scheme === id && <Check size={14} aria-hidden="true" />}</span>
        </button>)}
    </div>
    <SettingRow title="Accent color">
      <Select label="Accent color" value={preferences.palette}
        options={[{ value: 'scheme', label: 'Match scheme' }, ...Object.entries(palettes).map(([value, { label }]) => ({ value, label })), { value: 'custom', label: 'Custom' }]}
        onValueChange={palette => onPreferences({ palette: palette as WorkspacePreferences['palette'] })} />
    </SettingRow>
    {preferences.palette === 'custom' && <div className="appearance-colors" aria-label="Palette colors">
      {(Object.keys(paletteRoles) as PaletteRole[]).map(role => <label key={role}>
        <input type="color" aria-label={paletteRoles[role]} value={preferences.customPalette[role]}
          onChange={event => {
            onPreferences({ customPalette: { ...preferences.customPalette, [role]: event.currentTarget.value } });
          }} />
        <span>{paletteRoles[role]}</span>
      </label>)}
    </div>}
    <h3>Typography</h3>
    {(['fontSize', 'agentSize', 'interfaceFont', 'responseFont', 'transcriptWidth'] as const).map(draw)}
    <h3>Accessibility</h3>{(['motion', 'contrast'] as const).map(draw)}
  </>;
}

function AssistantPreferences({ preferences, onPreferences }: {
  preferences: WorkspacePreferences; onPreferences: (updates: Partial<WorkspacePreferences>) => void;
}) {
  const [scope, setScope] = useState<WritingScope>('workEmail');
  const file = useRef<HTMLInputElement>(null);
  const [feedback, setFeedback] = useState('');
  const [busy, setBusy] = useState(false);

  async function importMemory(input: HTMLInputElement) {
    const selected = input.files?.[0];
    input.value = '';
    if (!selected || busy) return;
    setBusy(true);
    try {
      if (selected.size > contextLimit * 4) throw new Error(`Memory notes can contain up to ${contextLimit} characters.`);
      const contents = await selected.text();
      const joined = [preferences.memory.trim(), contents.trim()].filter(Boolean).join('\n\n');
      if (joined.length > contextLimit) throw new Error(`Combined notes exceed ${contextLimit} characters.`);
      if (!contents.trim()) throw new Error('The selected file is empty.');
      onPreferences({ memory: joined });
      setFeedback('Imported notes into workspace memory.');
    } catch (error) { setFeedback(error instanceof Error ? error.message : String(error)); }
    finally { setBusy(false); }
  }

  async function exportMemory() {
    setBusy(true);
    setFeedback('');
    try {
      if (await exportConversation('Workspace memory', preferences.memory)) setFeedback('Saved memory as Markdown.');
    } catch (error) { setFeedback(String(error)); }
    finally { setBusy(false); }
  }

  return <div className="settings-fields assistant-preferences">
    <Textarea label="Instructions" description="Add preferences for the assistant to follow in regular chats and code sessions." maxLength={contextLimit}
      placeholder="For example, keep explanations brief and include verification steps." value={preferences.instructions}
      onChange={event => onPreferences({ instructions: event.currentTarget.value })} />
    <Textarea label="Writing profile" description="Describe how you write emails, posts, or messages. Applies when the assistant drafts in your voice." maxLength={writingProfileLimit}
      placeholder="For example, use short paragraphs in work emails and sign off with my first name." value={preferences.writingProfile}
      onChange={event => onPreferences({ writingProfile: event.currentTarget.value })} />
    <h3>Writing preferences by type</h3>
    <AnimatedChoices label="Writing type" value={scope} onChange={setScope}
      choices={(Object.keys(writingScopes) as WritingScope[]).map(value => ({ value, label: writingScopes[value] }))} />
    <Textarea placeholder="Add preferences for this type of writing…"
      key={scope} label={writingScopes[scope]} maxLength={writingPreferenceLimit}
      value={preferences.writingPreferences[scope] ?? ''}
      onChange={event => onPreferences({
        writingPreferences: { ...preferences.writingPreferences, [scope]: event.currentTarget.value },
      })} />
    <h3>Memory</h3>
    <SettingRow title="Use workspace memory" description="Include matching workspace notes in regular conversations.">
      <Switch aria-label="Use workspace memory" checked={preferences.useMemory} onCheckedChange={useMemory => onPreferences({ useMemory })} />
    </SettingRow>
    <Textarea label="Memory notes" description="Use one topic per line. Write “Topic: detail” to match a named topic. Other lines are used for direct personal questions." maxLength={contextLimit} value={preferences.memory}
      onChange={event => onPreferences({ memory: event.currentTarget.value })} />
    {preferences.suppressedTopics.length > 0 && <div><p>Only on direct request</p>{preferences.suppressedTopics.map(topic =>
      <Button key={topic} size="sm" variant="secondary" onClick={() => onPreferences({ suppressedTopics: preferences.suppressedTopics.filter(value => value !== topic) })}>Allow topic: {topic}</Button>)}</div>}
    <div className="provider-actions">
      <input hidden ref={file} type="file" accept=".md,.txt,text/markdown,text/plain" onChange={event => void importMemory(event.currentTarget)} />
      <Button type="button" size="sm" variant="secondary" disabled={busy} onClick={() => file.current?.click()}>Import notes…</Button>
      <Button type="button" size="sm" variant="secondary" disabled={busy || !preferences.memory.trim()} onClick={() => void exportMemory()}>Export notes…</Button>
    </div>
    {feedback && <p className="subtle" role="status">{feedback}</p>}
  </div>;
}

const searchProviders = [
  { value: 'automatic', label: 'Automatic' },
  { value: 'exa', label: 'Exa' },
  { value: 'brave', label: 'Brave Search' },
  { value: 'off', label: 'Off' },
];

function WebSearchSettings({ selected, busy, onChange }: {
  selected?: WebSearchMode; busy: boolean; onChange: (mode: WebSearchMode) => void;
}) {
  const [legacyMode, setLegacyMode] = useState<WebSearchMode>();
  useEffect(() => {
    if (selected) return;
    let active = true;
    providerKeyStatus(braveSearch).then(
      present => { if (active) setLegacyMode(present ? 'brave' : 'automatic'); },
      () => { if (active) setLegacyMode('automatic'); },
    );
    return () => { active = false; };
  }, [selected]);

  const mode = selected ?? legacyMode;
  return <section className="settings-group" aria-labelledby="web-search-heading">
    <h3 id="web-search-heading">Web search</h3>
    <p className="settings-intro">{mode === 'off'
      ? 'Public search is off. You can still ask to open a known public page or check the weather.'
      : 'Automatic search uses Exa and can switch to Tavily if Exa hits a limit or has a temporary error. The provider receives the public search query.'}</p>
    <Select label="Search provider" value={mode ?? 'automatic'} options={searchProviders}
      disabled={busy || !mode} onValueChange={value => {
        if (value === 'automatic' || value === 'exa' || value === 'brave' || value === 'off') onChange(value);
      }} />
    {mode === 'brave' && <ProviderCredentials target={braveSearch} label="Brave Search API key" disabled={busy} />}
  </section>;
}

export function SettingsDialog({ tab, chat, chats, busy, incognito, preferences, composer, theme, updates, restartBusy, onTab, onClose, onTheme, onPreferences, onComposer, onModel, onPlugins, onIncognito, onRestoreFocus }: {
  tab: SettingsTab | null; chat: Chat; chats: Chat[]; busy: boolean; incognito: boolean; preferences: WorkspacePreferences; composer: ComposerPreferences; theme: ThemePreference;
  updates: ReturnType<typeof useAppUpdates>; restartBusy: boolean;
  onTab: (tab: SettingsTab) => void; onClose: () => void; onTheme: (theme: ThemePreference, trigger: HTMLButtonElement) => void;
  onPreferences: (updates: Partial<WorkspacePreferences>) => void; onComposer: (value: ComposerPreferences) => void; onModel: (updates: Partial<Chat>) => void;
  onPlugins: () => void; onIncognito: () => void; onRestoreFocus: () => void;
}) {
  const [query, setQuery] = useState('');
  const sectionId = useId();
  const current = sections.find(item => item.id === tab);
  const term = query.trim().toLocaleLowerCase();
  const matches = sections.filter(item => (item.id !== 'agents' || (!incognito && chat.mode === 'code')) && (item.id !== 'updates' || updates.supported) && `${item.label} ${item.search}`.toLocaleLowerCase().includes(term));
  const selected = matches.find(item => item.id === tab) ?? matches[0];
  const scroll = useRef<HTMLDivElement>(null);

  function select(next: SettingsTab) {
    scroll.current?.scrollTo(0, 0);
    onTab(next);
  }

  let content: ReactNode;
  switch (selected?.id) {
    case 'profile':
      content = <div className="settings-fields">
        <Input label="Display name" maxLength={80} placeholder="Local workspace" value={preferences.profileName}
          onChange={event => onPreferences({ profileName: event.currentTarget.value })} />
        <Input label="What should the assistant call you?" maxLength={80} value={preferences.preferredName}
          onChange={event => onPreferences({ preferredName: event.currentTarget.value })} />
      </div>;
      break;
    case 'appearance':
      content = <Appearance preferences={preferences} theme={theme} onTheme={onTheme} onPreferences={onPreferences} />;
      break;
    case 'assistant':
      content = <><AssistantPreferences preferences={preferences} onPreferences={onPreferences} />
        <SettingRow title="Check completed Code tasks" description="Blastcheck compares local file changes with your scope and checks recorded test results.">
          <Switch aria-label="Check completed Code tasks" checked={preferences.codeAudit !== 'off'}
            onCheckedChange={enabled => onPreferences({ codeAudit: enabled ? 'on' : 'off' })} />
        </SettingRow>
      </>;
      break;
    case 'models':
      content = <><p className="settings-intro">Connection for {incognito ? 'this incognito chat' : chat.mode === 'code' ? 'this code session' : 'this chat'}.</p>
        <ModelFields key={chat.id} chat={chat} busy={busy} onUpdate={onModel} />
        {!incognito && <WebSearchSettings selected={preferences.webSearchMode} busy={busy}
          onChange={webSearchMode => onPreferences({ webSearchMode })} />}</>;
      break;
    case 'agents':
      content = <AgentRouting key={chat.id} chat={chat} busy={busy} onUpdate={onModel} />;
      break;
    case 'usage':
      content = tab && <UsageSettings chats={chats} />;
      break;
    case 'composer':
      content = <>
        <SettingRow title="Send with">
          <Select label="Send with" value={composer.enterSends ? 'enter' : 'shortcut'}
            options={[{ value: 'enter', label: 'Enter (Shift + Enter for a new line)' }, { value: 'shortcut', label: '⌘ / Ctrl + Enter' }]}
            onValueChange={value => onComposer({ ...composer, enterSends: value === 'enter' })} />
        </SettingRow>
        <SettingRow title="Dictation language">
          <Select label="Dictation language" value={composer.language}
            options={[{ value: 'auto', label: 'Auto' }, { value: 'ru', label: 'Russian' }, { value: 'en', label: 'English' }]}
            onValueChange={value => onComposer({ ...composer, language: value as DictationLanguage })} />
        </SettingRow>
      </>;
      break;
    case 'privacy':
      content = <>
        <p className="settings-intro">Choose when AnnaCode can use past conversations and start a private chat.</p>
        <details className="privacy-info" open>
          <summary>What stays on this device<ChevronRight size={15} aria-hidden="true" /></summary>
          <ul>
            <li>Regular chats and drafts are saved on this device.</li>
            <li>Incognito chats stay in memory until you close them.</li>
          </ul>
        </details>
        <details className="privacy-info">
          <summary>What goes to the model<ChevronRight size={15} aria-hidden="true" /></summary>
          <p>AnnaCode sends your request and relevant context to the model you select. This also applies to incognito chats.</p>
        </details>
        <h3>Preferences</h3>
        <SettingRow title="Search and reference past chats" description="Let the assistant look up saved chats in this project, or chats without a project when you are outside one.">
          <Switch aria-label="Search and reference past chats" checked={preferences.referenceHistory}
            onCheckedChange={referenceHistory => onPreferences({ referenceHistory })} />
        </SettingRow>
        <ProductStatistics />
        <h3>Private conversations</h3>
        <SettingRow title="Incognito chat" description="Incognito keeps conversations in memory and clears them when you close the chat.">
          <Button type="button" size="sm" variant="secondary" disabled={incognito} onClick={onIncognito}><Ghost size={15} aria-hidden="true" />Open incognito</Button>
        </SettingRow>
      </>;
      break;
    case 'plugins':
      content = <><PluginSummary/><SettingRow title="Manage plugins" description="Import local packages and manage skills or MCP connectors.">
        <Button type="button" size="sm" variant="secondary" disabled={incognito} onClick={onPlugins}>Open Plugins</Button>
      </SettingRow></>;
      break;
    case 'experiments':
      content = <>
        <SettingRow title="Session insights" description="Offer to search the project when repeated reads cannot find a file at its given path. This check runs on this device.">
          <Switch aria-label="Session insights" checked={preferences.sessionInsights !== false}
            onCheckedChange={sessionInsights => onPreferences({ sessionInsights })} />
        </SettingRow>
        {tab && !incognito && <OptimizationPanel entries={chat.entries} key={chat.id} sessionId={chat.id}
          canApply={chat.mode === 'code' && !!chat.folder && !chat.archived} />}
      </>;
      break;
    case 'updates':
      content = <AppUpdates update={updates} busy={restartBusy} />;
      break;
    case 'shortcuts':
      content = <dl className="shortcut-list">
        {[
          ['New chat or session', '⌘ / Ctrl', 'N'], ['Search workspace', '⌘ / Ctrl', 'K'], ['Incognito chat', '⌘ / Ctrl', 'Shift', 'I'],
          ['Toggle Code preview', '⌘ / Ctrl', 'Shift', 'P'], ['Toggle Code diff', '⌘ / Ctrl', 'Shift', 'D'],
          ['Toggle Code terminal', 'Ctrl', '`'],
          ['Settings', '⌘ / Ctrl', ','], ['Keyboard shortcuts', '⌘ / Ctrl', '/'],
          ['Send message', ...(composer.enterSends ? ['Enter'] : ['⌘ / Ctrl', 'Enter'])],
          ['Insert a new line', ...(composer.enterSends ? ['Shift', 'Enter'] : ['Enter'])],
          ['Use suggested reply', 'Tab'], ['Close dialog or discard dictation', 'Esc'],
        ].map(([label, ...keys]) => <div key={label}><dt>{label}</dt><dd>{keys.map(key => <kbd key={key}>{key}</kbd>)}</dd></div>)}
      </dl>;
  }

  return <Dialog open={!!current} onOpenChange={open => { if (!open) { setQuery(''); onClose(); } }}>
    <DialogContent title="Settings" aria-describedby={undefined} className="workspace-settings"
      onCloseAutoFocus={event => { event.preventDefault(); onRestoreFocus(); }}>
      <div className="settings-layout">
        <aside className="settings-sidebar">
          <div className="catalog-search project-search"><Search size={16} aria-hidden="true" />
            <Input type="search" label="Search settings" placeholder="Search" value={query}
              onChange={event => { setQuery(event.currentTarget.value); scroll.current?.scrollTo(0, 0); }} />
          </div>
          <LayoutGroup id={sectionId}><nav aria-label="Settings sections">
            {matches.map(({ id, label, icon: Icon }) => <button key={id} type="button" className="settings-nav-item"
              data-divider={!query.trim() && (id === 'appearance' || id === 'plugins') || undefined}
              aria-current={selected?.id === id ? 'page' : undefined} aria-controls={sectionId} onClick={() => select(id)}>
              {selected?.id === id && <motion.span layoutId="selection" className="choice-highlight" transition={motionTokens.spring.morph} aria-hidden="true" />}
              <Icon size={16} aria-hidden="true" /><span className="settings-nav-label">{label}</span>
            </button>)}
          </nav></LayoutGroup>
        </aside>
        <div ref={scroll} className="settings-scroll" id={sectionId}>
          <section className="settings-panel workspace-content-in" key={selected?.id ?? 'empty'} aria-label={selected?.label ?? 'Search results'}>
            {selected?.id !== 'appearance' && <h2>{selected?.label ?? 'No settings found'}</h2>}
            {content}
          </section>
        </div>
      </div>
    </DialogContent>
  </Dialog>;
}


function PluginSummary() {
  const [items, setItems] = useState<LocalPlugin[]>();
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let active = true;
    listPlugins().then(data => { if (active) setItems(data); })
      .catch(() => { if (active) setFailed(true); });
    return () => { active = false; };
  }, []);
  if (!items) return <p role="status">{failed ? 'Could not load plugins.' : 'Loading plugins…'}</p>;
  if (!items.length) return <p className="subtle">No plugins installed yet.</p>;
  return <SettingRow title={items.filter(item => item.enabled).length + ' of ' + items.length + ' plugins enabled'}
    description={items.map(item => item.displayName || item.name).join(', ')}>
    <span>{items.flatMap(item => item.skills).length} skills · {items.flatMap(item => item.servers).length} connectors</span>
  </SettingRow>;
}
