export type IslandReady = { epoch: number; nativeHover: boolean; inside: boolean };
type HoverController = { enter(): void; leavePointer(): void; dispose(): void };
/** One pair of listeners per mount. System boundaries replace only the transient
 * geometry controller, never the playback subscription or its snapshot state. */
export function connectIslandHover(port: {
  listen: (receive: (inside: boolean) => void) => Promise<() => void>;
  listenLifecycle?: (receive: (ready: IslandReady) => void) => Promise<() => void>;
  ready: () => Promise<IslandReady>;
  connect: (ready: IslandReady) => HoverController;
  failed: (error: unknown) => void;
}) {
  let active = true;
  const stops: (() => void)[] = [];
  let controller: HoverController | undefined;
  let latest: boolean | undefined;
  let boundary: IslandReady | undefined;
  let epoch = -1;
  const cleanup = () => { for (const stop of stops.splice(0)) stop(); };
  const receive = (inside: boolean) => {
    if (!active) return;
    latest = inside;
    if (inside) controller?.enter(); else controller?.leavePointer();
  };
  const adopt = (ready: IslandReady) => {
    if (!active || ready.epoch <= epoch) return;
    controller?.dispose(); epoch = ready.epoch;
    controller = port.connect(ready);
    if (ready.nativeHover) receive(latest ?? ready.inside);
  };
  const lifecycle = (ready: IslandReady) => {
    if (!active || ready.epoch <= (boundary?.epoch ?? epoch)) return;
    boundary = ready; latest = ready.inside;
    if (controller) adopt(ready);
  };
  const register = async (registration: Promise<() => void>) => {
    const stop = await registration;
    if (!active) { stop(); return false; }
    stops.push(stop); return true;
  };
  void (async () => {
    try {
      if (!await register(port.listen(receive))) return;
      if (port.listenLifecycle && !await register(port.listenLifecycle(lifecycle))) return;
      const ready = await port.ready();
      if (!active) return;
      adopt(boundary && boundary.epoch > ready.epoch ? boundary : ready);
    } catch (error) { if (active) { cleanup(); port.failed(error); } }
  })();
  return () => { active = false; cleanup(); controller?.dispose(); controller = undefined; };
}
