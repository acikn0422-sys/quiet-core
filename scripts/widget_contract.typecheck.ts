import type { PlayerSnapshot, QueueSnapshot, WidgetDefinition, WidgetProps } from '../src/widgets/types';
import type * as Accepted from '../docs/design/task-012/contracts/widget-api-v1';
// Bidirectional compile-time compatibility with the accepted 012-A contract.
export const contract: (value: PlayerSnapshot) => Accepted.PlayerSnapshot = value => value;
export const reverse: (value: Accepted.PlayerSnapshot) => PlayerSnapshot = value => value;
export function capabilityCheck(props: WidgetProps<'player.read'>, queue: QueueSnapshot) {
  props.context.api['player.read'].metadata.getSnapshot();
  // @ts-expect-error Undeclared read capability must not be exposed.
  props.context.api['library.read'];
  // @ts-expect-error No control API in v1.
  props.context.api['player.read'].play();
  // @ts-expect-error Nested snapshots must remain immutable.
  queue.entries.push({ id: 'fixture', displayName: 'Fixture', trackId: null });
}
declare const definition: WidgetDefinition<'player.read'>;
// @ts-expect-error Reserved slot is not active.
export const reserved: WidgetDefinition<'player.read'> = { ...definition, defaultSlot: 'nowPlaying.side' };
// @ts-expect-error Reserved write capability is not usable.
export type WriteWidget = WidgetProps<'player.control'>;
