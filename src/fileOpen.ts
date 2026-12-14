// One reservation covers a native multi-picker/drop, queue import, and authoritative refresh.
export const AUDIO_EXTENSIONS = [
  "flac", "mp3", "wav", "wave", "m4a", "mp4", "aac", "ogg", "oga",
  "aiff", "aif", "caf", "mka", "mkv", "mp1", "mp2",
];
export function fileOpenMessage(cause: unknown): string {
  if (cause && typeof cause === "object" && "message" in cause) {
    const error = cause as { code?: string; message: unknown };
    return `${error.code ? `${error.code}: ` : ""}${String(error.message)}`;
  }
  return String(cause);
}
type Callbacks<S> = {
  busy: (phase: "selecting" | "opening" | null) => void;
  status: (status: S) => void;
  error: (message: string | null) => void;
};
export class FileOpener<S> {
  private active: symbol | null = null;
  private generation = 0;
  private disposed = false;
  constructor(private play: (paths: string[], mode: "replace" | "append") => Promise<unknown>, private refresh: () => Promise<S>, private callbacks: Callbacks<S>) {}
  get busy() { return this.active !== null; }
  invalidate() { ++this.generation; }
  dispose() { this.disposed = true; this.invalidate(); }
  private async reserve(phase: "selecting" | "opening", operation: (token: symbol, generation: number) => Promise<void>) {
    if (this.disposed) return;
    if (this.active) { this.callbacks.error("A file is already being opened. Please wait."); return; }
    const token = Symbol("open");
    this.active = token;
    const generation = ++this.generation;
    this.callbacks.error(null);
    this.callbacks.busy(phase);
    try { await operation(token, generation); }
    catch (cause) {
      if (!this.disposed && generation === this.generation) this.callbacks.error(fileOpenMessage(cause));
    } finally {
      this.active = null;
      if (!this.disposed) this.callbacks.busy(null);
    }
  }
  async pickFile(select: () => Promise<string | string[] | null>, mode: "replace" | "append" = "replace") {
    await this.reserve("selecting", async (token, generation) => {
      const selected = await select();
      if (this.disposed || generation !== this.generation || selected === null) return;
      await this.openLocalFiles(typeof selected === "string" ? [selected] : selected, mode, token, generation);
    });
  }
  async openLocalFile(path: string): Promise<void> { return this.openLocalFiles([path]); }
  async openLocalFiles(paths: string[], mode: "replace" | "append" = "replace", token?: symbol, generation?: number): Promise<void> {
    if (!token) return this.reserve("opening", (owner, revision) => this.openLocalFiles(paths, mode, owner, revision));
    if (this.disposed || token !== this.active || generation !== this.generation) return;
    // Preserve native paths exactly, including Unicode and leading/trailing spaces.
    if (!paths.length || paths.some(path => !path || path.includes("\0"))) throw new Error("Choose a valid local audio file path.");
    this.callbacks.busy("opening");
    let failure: unknown = null;
    try { await this.play(paths, mode); }
    catch (cause) {
      failure = cause;
      if (!this.disposed && generation === this.generation) this.callbacks.error(fileOpenMessage(cause));
    } finally {
      if (!this.disposed && generation === this.generation) {
        try {
          const status = await this.refresh();
          if (!this.disposed && generation === this.generation) {
            this.callbacks.status(status);
            this.callbacks.error(failure === null ? null : fileOpenMessage(failure));
          }
        } catch (cause) {
          if (!this.disposed && generation === this.generation) this.callbacks.error(`Could not refresh player status: ${fileOpenMessage(cause)}`);
        }
      }
    }
  }
  async dropFiles(paths: string[]) {
    if (this.disposed) return;
    await this.openLocalFiles(paths);
  }
}

// The listener can finish registering after unmount. Disable delivery immediately,
// and unlisten as soon as asynchronous registration finishes, even in StrictMode.
export function bindNativeDrop<E>(register: (handler: (event: E) => void) => Promise<() => void>, handle: (event: E) => void, fail: (error: unknown) => void): () => void {
  let live = true;
  let unlisten: (() => void) | undefined;
  void register((event) => { if (live) handle(event); }).then((stop) => {
    if (live) unlisten = stop;
    else stop();
  }).catch((cause) => { if (live) fail(cause); });
  return () => { live = false; unlisten?.(); unlisten = undefined; };
}
