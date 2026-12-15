import { useEffect, useMemo, useState } from 'react';
import { listModelProfiles, probeModel, providerKeyStatus, setProviderKey, type CloudProvider, type CredentialTarget, type ModelPolicy, type ModelProbe, type ModelProfile, type ProviderConnection } from '../desktop';
import { cloudProvider, defaultConnections, modelConnection, profileEffort, profileModel, providerNames, type Chat, type Preset } from '../sessions';
import { Badge } from './arc/badge/badge';
import { Button } from './arc/button/button';
import { Input } from './arc/input/input';
import { Select } from './arc/select/select';
import { Switch } from './arc/switch/switch';

const defaultPolicy: ModelPolicy = { mode: 'auto', connectSecs: 8, firstSecs: 180, idleSecs: 180, summarySecs: 90 };
const waits = [
  ['connectSecs', 'Connection', [8, 15, 30, 60]],
  ['firstSecs', 'First response', [30, 90, 180, 300, 600, 1200, 3600]],
  ['idleSecs', 'Stream inactivity', [30, 90, 180, 300, 600, 1200]],
  ['summarySecs', 'Context summary', [30, 90, 180, 300, 600, 1200]],
] as const;

const choices = Object.entries(providerNames).map(([value, label]) => ({ value, label }));

function keyTarget(provider: CloudProvider | null, baseUrl: string): CredentialTarget {
  return provider ? { kind: 'cloud', provider } : { kind: 'custom', baseUrl };
}

export function ProviderCredentials({ target, label = 'API key', disabled, onChanged }: {
  target: CredentialTarget; label?: string; disabled: boolean; onChanged?: () => void;
}) {
  const [present, setPresent] = useState<boolean | null>(null);
  const [draft, setDraft] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    let current = true;
    providerKeyStatus(target).then(saved => {
      if (current) setPresent(saved);
    }).catch(problem => {
      if (current) {
        setError(String(problem));
      }
    });
    return () => { current = false; };
  }, [target]);

  async function save(key: string | null) {
    setSaving(true);
    setError('');
    try {
      await setProviderKey(target, key);
      setPresent(key !== null);
      setDraft('');
      onChanged?.();
    } catch (problem) {
      setError(String(problem));
    } finally {
      setSaving(false);
    }
  }

  return <section className="provider-settings" aria-label="API credentials">
    <Input label={label} type="password" autoComplete="off" spellCheck={false} value={draft}
      disabled={disabled || saving || present === null}
      placeholder={present ? 'Saved in Keychain' : 'Paste an API key'}
      onChange={event => setDraft(event.currentTarget.value)} />
    <div className="provider-actions">
      <Button type="button" size="sm" variant="secondary" disabled={disabled || saving || present === null || !draft.trim()}
        onClick={() => void save(draft)}>Save key</Button>
      {present && <Button type="button" size="sm" variant="ghost" disabled={disabled || saving}
        onClick={() => void save(null)}>Remove key</Button>}
    </div>
    {error && <p className="activity-error" role="alert">{error}</p>}
  </section>;
}

export function ConnectionTest({ connection, disabled, applied, onApply }: {
  connection: ProviderConnection; disabled: boolean; applied?: number; onApply?: (tokens: number) => void;
}) {
  const [checking, setChecking] = useState(false);
  const [result, setResult] = useState<ModelProbe>();
  const [error, setError] = useState('');

  async function test() {
    setChecking(true);
    setResult(undefined);
    setError('');
    try {
      setResult(await probeModel(connection));
    } catch (problem) {
      setError(String(problem));
    } finally {
      setChecking(false);
    }
  }

  return <section className="provider-settings" aria-label="Connection test">
    <div className="provider-actions">
      <Button type="button" size="sm" variant="secondary" disabled={disabled || checking || !connection.model.trim()}
        onClick={() => void test()}>{checking ? 'Testing…' : 'Test connection'}</Button>
      <span className="subtle">Uses sample text and a test tool.</span>
    </div>
    {result && <div className="provider-result" role="status">
      <div className="provider-actions">
        <Badge size="sm" tone={result.streaming ? 'success' : 'neutral'}>{result.streaming ? 'Streaming works' : 'Streaming unconfirmed'}</Badge>
        <Badge size="sm" tone={result.tools ? 'success' : 'neutral'}>{result.tools ? 'Tools work' : 'Tools unconfirmed'}</Badge>
      </div>
      <span className="subtle">{result.detail}</span>
      {onApply && result.context_tokens && <div className="provider-actions">
        <span className="subtle">Reported context {result.context_tokens.toLocaleString()} tokens</span>
        <Button type="button" size="sm" variant="ghost" disabled={disabled || result.context_tokens === applied}
          onClick={() => { if (result.context_tokens) onApply(result.context_tokens); }}>Apply limit</Button>
      </div>}
    </div>}
    {error && <p className="activity-error" role="alert">{error}</p>}
  </section>;
}

export function ModelFields({ chat, busy, onUpdate }: {
  chat: Chat; busy: boolean; onUpdate: (updates: Partial<Chat>) => void;
}) {
  const provider = cloudProvider(chat.preset);
  const customAddress = chat.preset === 'custom' ? chat.connection.baseUrl.trim() : '';
  const [credentialRevision, setCredentialRevision] = useState(0);
  const [profiles, setProfiles] = useState<ModelProfile[]>([]);
  const [profileError, setProfileError] = useState('');
  const target = useMemo(() => keyTarget(provider, customAddress), [provider, customAddress]);

  useEffect(() => {
    let current = true;
    listModelProfiles().then(models => { if (current) setProfiles(models); })
      .catch(error => { if (current) setProfileError(String(error)); });
    return () => { current = false; };
  }, []);

  const profile = profiles.find(model => model.id === chat.connection.profileId);
  const policy = { ...defaultPolicy, ...chat.connection.policy };
  const updatePolicy = (patch: Partial<ModelPolicy>) =>
    onUpdate({ connection: { ...chat.connection, policy: { ...policy, ...patch } } });
  const selected = profile ? `profile:${profile.id}` : chat.preset;
  const options = [...choices, ...profiles.map(model => ({ value: `profile:${model.id}`, label: model.name }))];

  return <div className="connection-fields">
    <Select label="Provider" value={selected} disabled={busy} options={options}
      onValueChange={value => {
        const profile = profiles.find(model => value === `profile:${model.id}`);
        if (profile) {
          onUpdate(profileModel(profile, chat.connection.chatOnly));
          return;
        }
        const preset = value as Preset;
        onUpdate(preset === 'custom' ? { preset, connection: {
          ...chat.connection, profileId: undefined, profileName: undefined, reasoningEffort: undefined,
        } } : { preset, connection: defaultConnections[preset] });
      }} />
    {profileError && <p className="activity-error" role="alert">{profileError}</p>}
    <Input label="Base URL" type="url" disabled={busy || !!provider || !!chat.connection.profileId} spellCheck={false} value={chat.connection.baseUrl}
      onChange={event => onUpdate({ connection: { ...chat.connection, baseUrl: event.currentTarget.value, contextWindow: undefined } })} />
    <Input label="Model ID" disabled={busy || !!chat.connection.profileId} spellCheck={false} value={chat.connection.model}
      onChange={event => onUpdate({ connection: { ...chat.connection, model: event.currentTarget.value, contextWindow: undefined } })} />
    {!!profile?.efforts.length && <Select label="Reasoning effort" disabled={busy}
      value={profileEffort(profile, chat.connection.reasoningEffort) ?? ''}
      onValueChange={reasoningEffort => onUpdate({ connection: { ...chat.connection, reasoningEffort } })}
      options={profile.efforts.map(value => ({ value, label: value[0].toUpperCase() + value.slice(1) }))} />}
    {profile?.apiKeyEnv && <small className="subtle">Uses {profile.apiKeyEnv} or the API key saved below.</small>}
    {(provider || customAddress) && <ProviderCredentials key={provider ?? customAddress} target={target} disabled={busy}
      onChanged={() => setCredentialRevision(revision => revision + 1)} />}
    <div className="model-policy">
      <Select label="Harness mode" disabled={busy} value={policy.mode}
        options={[{value:'auto',label:'Auto'}, {value:'standard',label:'Standard'}, {value:'guided',label:'Guided'}]}
        onValueChange={mode => updatePolicy({ mode: mode as ModelPolicy['mode'] })} />
      <small className="subtle">{policy.mode === 'auto' ? 'Guides small models and steps in when a tool call fails.'
        : policy.mode === 'guided' ? 'Focuses on one step at a time and checks tool inputs before execution.'
        : 'Uses the normal instructions and tool selection.'}</small>
      <details>
        <summary>Response timeouts</summary>
        <div className="model-waits">
          {waits.map(([field, label, values]) => <Select key={field} label={label} disabled={busy}
            value={String(policy[field])} onValueChange={v => updatePolicy({ [field]: Number(v) })}
            options={values.map(v => ({ value: String(v), label: v % 60 ? v + ' s' : (v / 60) + ' min' }))} />)}
        </div>
        <small className="subtle">Active streams continue while new events arrive. Stop remains available.</small>
        <div className="model-policy-actions">
          <Button type="button" size="sm" variant="secondary" disabled={busy}
            onClick={() => updatePolicy({connectSecs:30,firstSecs:600,idleSecs:300,summarySecs:300})}>Slow model</Button>
          <Button type="button" size="sm" variant="secondary" disabled={busy}
            onClick={() => updatePolicy({...defaultPolicy,mode:policy.mode})}>Reset timeouts</Button>
        </div>
      </details>
    </div>
    <Input label="Context limit in tokens" type="number" min={1} max={4294967295} step={1} disabled={busy}
      placeholder="Optional" value={chat.connection.contextWindow?.tokens ?? ''}
      description={chat.connection.contextWindow?.source === 'reported' ? 'Reported by the server during the connection test.' : undefined}
      onChange={event => {
        const tokens = event.currentTarget.valueAsNumber;
        if (event.currentTarget.value === '' || (Number.isInteger(tokens) && tokens > 0 && tokens <= 4294967295)) {
          onUpdate({ connection: { ...chat.connection, contextWindow: tokens ? { tokens, source: 'manual' } : undefined } });
        }
      }} />
    <div className="provider-actions">
      <Switch type="button" aria-label="Chat only" checked={!!chat.connection.chatOnly} disabled={busy}
        onCheckedChange={chatOnly => onUpdate({ connection: { ...chat.connection, chatOnly }, ...(chatOnly ? { plan: false } : {}) })} />
      <span className="subtle">Chat only · text responses without tools</span>
    </div>
    <ConnectionTest key={JSON.stringify([chat.preset, chat.connection.baseUrl, chat.connection.model, chat.connection.reasoningEffort, credentialRevision])}
      connection={modelConnection(chat)} disabled={busy} applied={chat.connection.contextWindow?.tokens}
      onApply={tokens => onUpdate({ connection: { ...chat.connection, contextWindow: { tokens, source: 'reported' } } })} />
  </div>;
}
