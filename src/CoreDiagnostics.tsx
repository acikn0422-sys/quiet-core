import { useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";


type CoreInfo = { crateVersion: string; appVersion: string; platform: string };

function CoreDiagnostics() {
  const [status, setStatus] = useState("Unchecked");
  const [info, setInfo] = useState<CoreInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);

  async function checkCore() {
    setChecking(true);
    setError(null);
    setInfo(null);
    setStatus("Checking…");
    try {
      if (!isTauri()) {
        throw new Error("Open the desktop app with npm run tauri dev to check the Rust core.");
      }
      const [nextStatus, nextInfo] = await Promise.all([
        invoke<string>("core_status"),
        invoke<CoreInfo>("core_info"),
      ]);
      setInfo(nextInfo);
      setStatus(nextStatus);
    } catch (cause) {
      setStatus("Unavailable");
      setError(cause instanceof Error ? cause.message : String(cause));
    } finally {
      setChecking(false);
    }
  }

  return (
    <div>
      <section aria-labelledby="core-heading" aria-busy={checking}>
        <h2 id="core-heading">CORE</h2>
        <dl aria-live="polite">
          <dt>Status</dt><dd>{status}</dd>
          <dt>Crate version</dt><dd>{info?.crateVersion ?? "—"}</dd>
          <dt>App version</dt><dd>{info?.appVersion ?? "—"}</dd>
          <dt>Platform</dt><dd>{info?.platform ?? "—"}</dd>
        </dl>
        <button type="button" onClick={checkCore} disabled={checking}>
          {checking ? "Checking…" : "Check Core"}
        </button>
        {error && <p className="error" role="alert">{error}</p>}
      </section>
    </div>
  );
}

export default CoreDiagnostics;
