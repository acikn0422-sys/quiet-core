import type { WidgetDefinition, WidgetProps, WidgetCapability, WidgetSlot, PlayerSnapshot, QueueSnapshot } from './widget-api-v1';
// Intentionally no rendered component: these declarations are compiler examples only.
declare const CodecInfo: (props: WidgetProps<'player.read'>) => null;
declare const LibraryStats: (props: WidgetProps<'library.read'>) => null;
export const codec = {
 id: 'core.codec-info', apiVersion: 1, name: 'Codec Info', description: 'Source and output separately',
 supportedSlots: ['right.panel'], defaultSlot: 'right.panel', defaultEnabled: false,
 capabilities: ['player.read'], Component: CodecInfo,
} as const satisfies WidgetDefinition<'player.read'>;
export const stats = {
 id: 'core.library-stats', apiVersion: 1, name: 'Library Statistics', description: 'Indexed library counts',
 supportedSlots: ['sidebar.bottom', 'right.panel'], defaultSlot: 'sidebar.bottom', defaultEnabled: false,
 capabilities: ['library.read'], Component: LibraryStats,
} as const satisfies WidgetDefinition<'library.read'>;
export const builtinRegistryExample = [codec, stats] as const;
export function capabilityContract(props: WidgetProps<'player.read'>, player: PlayerSnapshot, queue: QueueSnapshot) {
 props.context.api['player.read'].metadata.getSnapshot();
 // @ts-expect-error Undeclared capability is absent.
 props.context.api['library.read'];
 // @ts-expect-error Source bit depth cannot be an output sample format.
 player.source!.bitsPerSample = 'f32';
 // @ts-expect-error Nested snapshot collections are immutable.
 queue.entries.push({ id: 'a', displayName: 'a', trackId: null });
 // @ts-expect-error No transport writes exposed.
 props.context.api['player.read'].play();
}
// @ts-expect-error Reserved control capability is not enabled in v0.1.
export const control: WidgetCapability = 'player.control';
// @ts-expect-error Arbitrary overlays are not slots.
export const overlay: WidgetSlot = 'player.overlay';
// @ts-expect-error Reserved Now Playing slot cannot be mounted in v0.1.
export const reserved: WidgetDefinition<'player.read'> = { ...codec, defaultSlot: 'nowPlaying.side' };
// @ts-expect-error API version is fixed at 1.
export const future: WidgetDefinition<'player.read'> = { ...codec, apiVersion: 2 };
