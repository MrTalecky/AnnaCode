import { useEffect, useMemo, useState } from 'react';
import { listModelProfiles, type ModelProfile } from '../desktop';
import { modelConnection, profileModel, type Chat } from '../sessions';
import { Select } from './arc/select/select';
import { Button } from './arc/button/button';
import { ConnectionTest, ProviderCredentials } from './model-dialog';

const roles = [
  ['explorer', 'Explorer', 'Reads project files and reports findings.'],
  ['editor', 'Editor', 'Prepares a patch in a separate worktree in Build mode.'],
  ['verifier', 'Verifier', 'Checks a proposed answer against the available evidence.'],
  ['local', 'Local', 'Runs a local agent definition with its own tool permissions.'],
] as const;

function ProfileAccess({ profile, showKey }: { profile: ModelProfile; showKey: boolean }) {
  const target = useMemo(() => ({ kind: 'custom' as const, baseUrl: profile.baseUrl }), [profile.baseUrl]);
  const [revision, refresh] = useState(0);
  return <div className="connection-fields">
    <h3>{profile.name}</h3>
    <span className="subtle">{profile.baseUrl}</span>
    {showKey && <ProviderCredentials target={target} disabled={false} onChanged={() => refresh(n => n + 1)} />}
    <ConnectionTest key={revision} disabled={false} connection={modelConnection(profileModel(profile))} />
  </div>;
}

export function AgentRouting({ chat, busy, onUpdate }: {
  chat: Chat; busy: boolean; onUpdate: (update: Partial<Chat>) => void;
}) {
  const [profiles, setProfiles] = useState<ModelProfile[]>();
  const [error, setError] = useState('');
  useEffect(() => {
    let current = true;
    listModelProfiles().then(result => { if (current) setProfiles(result); })
      .catch(reason => { if (current) setError(String(reason)); });
    return () => { current = false; };
  }, []);
  const routes = chat.agentRoutes ?? {};
  const selected = profiles?.filter(p => Object.values(routes).some(r =>
    r.profileId === p.id && r.model === p.model && r.baseUrl === p.baseUrl));
  return <>
    <h3>Model routing</h3>
    <p className="settings-intro">For this session only. Inherit uses {chat.connection.profileName || chat.connection.model || 'the main model'}.
      Selected providers can receive tasks, files and tool results. API keys are shared by endpoint.</p>
    {busy && <p role="status" className="settings-intro">Changes apply on the next turn. Running agents keep their model.</p>}
    {chat.connection.chatOnly && <p className="settings-intro">Turn off Chat only in Models &amp; API keys to use agents.</p>}
    {error && <p className="activity-error" role="alert">{error}</p>}
    {!profiles && !error && <p role="status">Loading model profiles…</p>}
    {profiles?.length === 0 && <p className="settings-intro">Add a profile to model-profiles.yaml and restart AnnaCode to choose a different model.</p>}
    {profiles && roles.map(([key, label, description]) => {
      const route = routes[key];
      const available = selected?.find(p => p.id === route?.profileId);
      return <div className="setting-row" key={key}>
        <div><strong>{label}</strong><p>{description}</p>
          {route && !available && <p className="activity-error" role="alert">Profile missing or changed. Choose again before sending.</p>}
        </div>
        <Select label={label + ' model'} value={available?.id ?? (route ? 'missing' : 'inherit')}
          disabled={!profiles.length && !route}
          options={[{value:'inherit', label:'Inherit'}, ...(route && !available ? [{value:'missing', label:'Unavailable', disabled:true}] : []),
            ...profiles.map(p => ({value:p.id, label:p.name}))]}
          onValueChange={value => {
            const next = { ...routes };
            const profile = profiles.find(p => p.id === value);
            if (profile) next[key] = {profileId:profile.id, baseUrl:profile.baseUrl, model:profile.model};
            else if (value === 'inherit') delete next[key];
            else return;
            onUpdate({agentRoutes:next});
          }} />
      </div>;
    })}
    {!!Object.keys(routes).length && <Button type="button" variant="ghost" size="sm"
      onClick={() => onUpdate({agentRoutes:{}})}>Reset all to Inherit</Button>}
    {selected?.map((profile, index) => <ProfileAccess key={profile.id} profile={profile}
      showKey={selected.findIndex(p => p.baseUrl === profile.baseUrl) === index} />)}
  </>;
}
