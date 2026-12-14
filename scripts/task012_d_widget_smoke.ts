import { invoke } from '@tauri-apps/api/core';
import type { QueueStatus } from '../src/FilePlaybackPanel';
import { runRuntimeTests } from './task012_c_runtime_tests';
const pause = (ms = 120) => new Promise(resolve => setTimeout(resolve, ms));
async function until<T>(read: () => T | Promise<T>, name: string): Promise<T> {
  for (let i = 0; i < 150; i++) { const result = await read(); if (result) return result; await pause(50); }
  throw new Error(`Timed out: ${name}`);
}
function click(selector: string, scope: ParentNode = document) { const el = scope.querySelector(selector) as HTMLElement; if (!el) throw new Error(`Missing ${selector}`); el.click(); }
function select(select: HTMLSelectElement, value: string) { select.value = value; select.dispatchEvent(new Event('change', { bubbles: true })); }
export async function runWidgetSmoke(assert: (ok: unknown, name: string) => void) {
  await invoke('player_pause');
  await runRuntimeTests(assert);
  await invoke('player_resume');
  assert(document.querySelector('.persistent-player') && document.querySelector('.song-table'), 'native: runtime render-error fixture leaves main Player and Songs mounted');
  const counts: Record<string, number> = (window as any).__QC_TEST_IPC_COUNTS__;
  const renders = () => ({ ...((window as any).__QC_TEST_RENDER_COUNTS__ ?? {}) });
  try {
    const state = await invoke<QueueStatus>('queue_status');
    assert(!document.querySelector('[data-widget-id]'), 'native: both production widgets default disabled');
    const before = counts.queue_status ?? 0; await pause(1000); const offPolls = (counts.queue_status ?? 0) - before;
    click('#queue-toggle'); await pause(); click('#utility-widgets-tab'); await pause();
    const inputs = [...document.querySelectorAll<HTMLInputElement>('.widget-settings input[type="checkbox"]')]; inputs.forEach(input => input.click()); await pause();
    await until(() => document.querySelector('[data-widget-id="core.codec-info"]')?.textContent?.includes('Source audio'), 'codec mount');
    await until(async () => document.querySelector('[data-widget-id="core.library-stats"]')?.textContent?.includes(String((await invoke<any>('library_stats')).tracks)), 'stats counts');
    const codec = document.querySelector('[data-widget-id="core.codec-info"]')!;
    assert(codec.textContent?.includes(String(state.player.source?.sampleRate?.toLocaleString('en-US'))) && codec.textContent.includes(state.player.output?.sampleFormat ?? '—'), 'native: Codec source rate and separate output format match backend');
    const beforeOn = counts.queue_status ?? 0, beforeStats = counts.library_stats ?? 0, renderStart = renders();
    await pause(1100); const onPolls = (counts.queue_status ?? 0) - beforeOn, renderEnd = renders();
    assert(onPolls <= offPolls + 2 && onPolls <= 7, `native: shared queue polling with two widgets (off=${offPolls}, on=${onPolls})`);
    assert((counts.library_stats ?? 0) === beforeStats, 'native: library stats does not poll on clock ticks');
    assert(renderStart.SongTable === renderEnd.SongTable && renderStart.CodecInfo === renderEnd.CodecInfo, 'native: instrumented SongTable and CodecInfo render counts unchanged across position ticks');
    await invoke('player_pause');
    for (const [width, height] of [[1440,900],[1280,800],[1024,680],[900,600],[720,580]]) {
      await invoke('fixture_resize', { width, height }); await pause();
      const footer = document.querySelector('.persistent-player')!.getBoundingClientRect(); const panel = document.querySelector('.utility-panel')!.getBoundingClientRect();
      const pauseButton = document.querySelector('.primary-play') as HTMLButtonElement; const buttonBox = pauseButton.getBoundingClientRect();
      assert(panel.bottom <= footer.top + 1 && footer.bottom <= innerHeight + 1 && document.elementFromPoint(buttonBox.x + buttonBox.width / 2, buttonBox.y + buttonBox.height / 2) === pauseButton, `native: ${width}×${height} utility panel does not cover Player [panelBottom=${panel.bottom}, playerTop=${footer.top}, playerBottom=${footer.bottom}, viewport=${innerHeight}]`);
      assert(!document.querySelector('dialog:modal'), `native: ${width} panel is nonmodal`);
    }
    await invoke('fixture_resize', { width: 1240, height: 800 }); await pause();
    click('#utility-queue-tab'); await pause(); assert(!document.querySelector('[data-widget-slot="right.panel"]'), 'native: Queue tab unmounts right widget');
    click('#utility-widgets-tab'); await pause(); click('[aria-label="Close utility panel"]'); await pause();
    assert(!document.querySelector('[data-widget-slot="right.panel"]') && document.activeElement?.id === 'queue-toggle', 'native: closing utility unmounts widget and restores focus');
    click('#queue-toggle'); await pause(); assert(document.querySelector('[data-widget-id="core.codec-info"]'), 'native: reopening restores chosen widget');
    document.querySelector('.utility-panel')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await pause(); assert((document.querySelector('.utility-panel') as HTMLElement).hidden, 'native: Escape closes utility');
    click('#queue-toggle'); await pause();
    const picker = document.querySelector('.widget-select select') as HTMLSelectElement;
    const locations = [...document.querySelectorAll<HTMLSelectElement>('.widget-settings select')];
    select(locations[1], 'right.panel'); await pause(); select(picker, 'core.library-stats'); await pause();
    assert(document.querySelector('[data-widget-slot="right.panel"]')?.getAttribute('data-widget-id') === 'core.library-stats' && !document.querySelector('[data-widget-id="core.codec-info"]'), 'native: selector and slot move mount exactly one right widget');
    const prefs = JSON.parse(localStorage.getItem('quiet-core.widget-layout.v1')!);
    assert(prefs.activeWidgetId === 'core.library-stats' && prefs.widgets.every((w: any) => w.enabled), 'native: real WebView localStorage persists selection, slot and enabled state');
    const queueAfter = await invoke<QueueStatus>('queue_status'); assert(queueAfter.player.sessionId === state.player.sessionId && queueAfter.entries.length === state.entries.length, 'native: widget lifecycle preserves native audio session and queue');
    // Restore disabled defaults for the rest of the established native regression suite.
    [...document.querySelectorAll<HTMLInputElement>('.widget-settings input[type="checkbox"]')].filter(i => i.checked).forEach(i => i.click()); await pause();
    click('#utility-queue-tab'); await pause(); click('[aria-label="Close utility panel"]'); await pause();
  } finally { if ((await invoke<QueueStatus>('queue_status')).player.state === 'paused') await invoke('player_resume'); }
}
