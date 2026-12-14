import { useEffect, useRef, useState } from "react";
import type { PlaybackController } from "../../FilePlaybackPanel";
import QueuePanel from "./QueuePanel";
export default function QueueDrawer({ open, close, player }: { open: boolean; close: () => void; player: PlaybackController }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [narrow, setNarrow] = useState(() => matchMedia("(max-width: 1080px)").matches);
  useEffect(() => {
    const media = matchMedia("(max-width: 1080px)");
    const update = () => setNarrow(media.matches);
    media.addEventListener("change", update); return () => media.removeEventListener("change", update);
  }, []);
  useEffect(() => {
    const element = dialog.current;
    if (!element) return;
    const wasOpen = element.open;
    element.close();
    if (open) { if (narrow) element.showModal(); else element.show(); }
    else if (wasOpen) document.getElementById("queue-toggle")?.focus();
  }, [open, narrow]);
  return <dialog ref={dialog} className={`queue-drawer ${narrow ? "overlay" : "docked"}`} aria-labelledby="queue-heading"
    onCancel={event => { event.preventDefault(); close(); }} onKeyDown={event => { if (event.key === "Escape") close(); }}>
    <div className="drawer-heading"><h2 id="queue-heading">Queue</h2><button autoFocus aria-label="Close queue" onClick={close}>×</button></div>
    <QueuePanel queue={player.queue} busy={player.busy} action={(command, args) => void player.control(command, undefined, args)} addFiles={() => player.pickFiles("append")} />
  </dialog>;
}
