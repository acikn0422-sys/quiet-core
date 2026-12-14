import { useEffect, useState } from 'react';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { fileOpenMessage } from '../fileOpen';
type Settings = { mode: 'always' | 'minimized-only' | 'off'; error: string | null };
export default function IslandSettings() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let active = true;
    const read = () => { if (isTauri()) void invoke<Settings>('quiet_island_settings').then(s => { if (active) setSettings(s); }).catch(e => { if (active) setError(fileOpenMessage(e)); }); };
    read(); window.addEventListener('focus', read);
    return () => { active = false; window.removeEventListener('focus', read); };
  }, []);
  async function change(mode: Settings['mode']) {
    if (busy) return; setBusy(true); setError(null);
    try { setSettings(await invoke<Settings>('quiet_island_set_mode', { mode })); }
    catch (e) { setError(fileOpenMessage(e)); }
    finally { setBusy(false); }
  }
  return <div className="island-settings" style={{ padding: '12px 0', fontSize: 'var(--qc-text-secondary-size)' }}>
    <label htmlFor="quiet-island-mode">Quiet Island</label>
    <select id="quiet-island-mode" style={{ width: '100%', marginTop: 6 }} value={settings?.mode ?? 'always'} disabled={!settings || busy} onChange={e => void change(e.target.value as Settings['mode'])}>
      <option value="always">Always</option><option value="minimized-only">Minimized Only</option><option value="off">Off</option>
    </select>
    {(error || settings?.error) && <div role="status">{error || settings?.error}<button onClick={() => void change(settings?.mode ?? 'always')} disabled={busy}>Retry Quiet Island</button></div>}
  </div>;
}
