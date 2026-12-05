import { getVersion } from '@tauri-apps/api/app';
import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
import { Button } from './arc/button/button';

type Status = { current: string; available: string | null; installed: boolean };
type Phase = 'idle' | 'checking' | 'current' | 'available' | 'installing' | 'installed';
type Progress = { downloaded: number; total: number | null };
const checkInterval = 6 * 60 * 60 * 1000;

export function useAppUpdates() {
  const supported = isTauri() && /Mac/i.test(navigator.userAgent);
  const [version, setVersion] = useState('');
  const [available, setAvailable] = useState<string>();
  const [phase, setPhase] = useState<Phase>('idle');
  const [progress, setProgress] = useState<Progress>();
  const [error, setError] = useState('');
  const pending = useRef(false);

  async function check() {
    if (pending.current) return;
    pending.current = true;
    setError('');
    setPhase('checking');
    try {
      const status = await invoke<Status>('check_app_update');
      setVersion(status.current);
      setAvailable(status.available ?? undefined);
      setPhase(status.installed ? 'installed' : status.available ? 'available' : 'current');
    } catch (reason) {
      setError(String(reason));
      setAvailable(undefined);
      setPhase('idle');
    } finally {
      pending.current = false;
    }
  }

  useEffect(() => {
    if (!supported) return;
    void getVersion().then(setVersion, () => undefined);
    void check();
    const timer = window.setInterval(() => void check(), checkInterval);
    return () => window.clearInterval(timer);
  }, [supported]);

  async function install() {
    if (!available || pending.current) return;
    pending.current = true;
    setError('');
    setProgress(undefined);
    setPhase('installing');
    try {
      const events = new Channel<Progress>(setProgress);
      await invoke('install_app_update', { version: available, progress: events });
      setPhase('installed');
    } catch (reason) {
      setError(String(reason));
      setPhase('available');
    } finally {
      pending.current = false;
    }
  }

  async function restart() {
    if (pending.current) return;
    pending.current = true;
    setError('');
    try {
      await invoke('restart_after_update');
    } catch (reason) {
      setError(String(reason));
    } finally {
      pending.current = false;
    }
  }

  return { supported, version, available, phase, progress, error, check, install, restart };
}

export function AppUpdates({ update, busy }: { update: ReturnType<typeof useAppUpdates>; busy: boolean }) {
  const { phase, available, progress, error, version } = update;
  const percent = progress?.total ? Math.min(100, Math.floor(100 * progress.downloaded / progress.total)) : undefined;
  const status = {
    idle: 'AnnaCode checks for updates automatically.',
    checking: 'Checking for updates…',
    current: 'AnnaCode is up to date.',
    available: `AnnaCode ${available} is available.`,
    installing: percent === 100 ? 'Verifying and installing…' : percent === undefined ? 'Downloading update…' : `Downloading update · ${percent}%`,
    installed: 'Update installed. Restart AnnaCode to apply it.',
  }[phase];
  return <>
    <div className="setting-row">
      <div><strong>AnnaCode {version}</strong><p role="status">{status}</p></div>
      {phase === 'installed' ?
        <Button size="sm" disabled={busy} onClick={() => void update.restart()}>Restart AnnaCode</Button> :
        <Button size="sm" variant="secondary" disabled={phase === 'installing' || phase === 'checking'} onClick={() => void update.check()}>Check for updates</Button>}
    </div>
    {phase === 'available' && <Button size="sm" onClick={() => void update.install()}>Download and install</Button>}
    {phase === 'installed' && busy && <p className="settings-intro">Finish running chats and close Incognito before restarting.</p>}
    {error && <p role="alert" className="settings-intro">Update could not be completed. {error}</p>}
  </>;
}
