import { useSyncExternalStore } from 'react';
import type { WidgetDefinition, WidgetProps } from '../types';
const number = (value: number | null | undefined, unit = '') => value == null ? '—' : `${value.toLocaleString('en-US')}${unit}`;
export function CodecInfo({ context }: WidgetProps<'player.read'>) {
  const store = context.api['player.read'].metadata;
  const state = useSyncExternalStore(store.subscribe, store.getSnapshot);
  const data = state.data;
  return <div className="codec-info">
    {!data ? <p role="status">Waiting for player…</p> : <>
      <p>{data.source ? data.displayName ?? 'Local audio' : data.state === 'loading' ? 'Loading audio…' : 'No audio source loaded.'}</p>
      <p className="widget-muted">{data.state}</p>
      <h4>Source audio</h4><dl>
        <dt>Codec</dt><dd>{data.source?.codec || '—'}</dd>
        <dt>Sample rate</dt><dd>{number(data.source?.sampleRate, ' Hz')}</dd>
        <dt>Bit depth</dt><dd>{number(data.source?.bitsPerSample, '-bit')}</dd>
        <dt>Channels</dt><dd>{number(data.source?.channels)}</dd>
      </dl>
      <h4>Output device</h4><dl>
        <dt>Device</dt><dd>{data.output?.deviceName ?? '—'}</dd>
        <dt>Sample rate</dt><dd>{number(data.output?.sampleRate, ' Hz')}</dd>
        <dt>Sample format</dt><dd>{data.output?.sampleFormat ?? '—'}</dd>
        <dt>Channels</dt><dd>{number(data.output?.channels)}</dd>
      </dl>
      <p className="widget-muted">Source bit depth is shown only when available from matching library metadata.</p>
      {data.lastError && <p role="status">{data.lastError}</p>}
    </>}
  </div>;
}
export const codecInfo: WidgetDefinition<'player.read'> = {
  id: 'core.codec-info', apiVersion: 1, name: 'Codec Info', description: 'Current source format and output device.',
  supportedSlots: ['right.panel', 'sidebar.bottom'], defaultSlot: 'right.panel', defaultEnabled: false,
  capabilities: ['player.read'], Component: CodecInfo,
};
