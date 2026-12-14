// The WebKit screen coordinates and macOS geometry service both use top-left points.
// Capture one grab offset for the whole gesture, including across hover transitions.
export type DragPoint = { x: number; y: number };
export function islandDrag(move: (point: DragPoint) => Promise<void>, failed: (error: unknown) => void) {
  let grab: DragPoint | null = null;
  let start: DragPoint | null = null;
  let queued: DragPoint | null = null;
  let writing = false;
  let active = true;
  async function drain() {
    if (writing) return;
    writing = true;
    try {
      while (queued && active) {
        const point = queued;
        queued = null;
        await move(point);
      }
    } catch (error) { if (active) failed(error); }
    finally { writing = false; }
  }
  return {
    begin(screen: DragPoint, offset: DragPoint) { start = screen; grab = offset; },
    update(screen: DragPoint) {
      if (!active || !grab) return;
      if (start && Math.hypot(screen.x - start.x, screen.y - start.y) < 3) return;
      start = null;
      queued = { x: screen.x - grab.x, y: screen.y - grab.y };
      void drain();
    },
    end() { grab = null; start = null; },
    dispose() { active = false; queued = null; grab = null; },
  };
}
