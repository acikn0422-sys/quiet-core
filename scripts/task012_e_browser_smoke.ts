/// <reference types="vite/client" />
// Opt-in browser-only evidence. No native playback, library or production preference writes.
import '../src/styles/index.css';
import { runPlayerRuntimeTests } from './task012_e_runtime_tests';

const output = document.getElementById('report')!;
const widths = [720, 900, 1024, 1280, 1440];
type RuntimeError = { message: string; source: string; stack: string | null };
type Report = { width: number; passed: boolean; checks: string[]; error: string | null; runtimeErrors: RuntimeError[] };
const runtimeErrors = (): RuntimeError[] => JSON.parse(document.documentElement.dataset.runtimeErrors || '[]');
const marker = 'quiet-core-synthetic-player-report';
if (new URLSearchParams(location.search).has('child')) {
  output.hidden = true;
  const result: Report = { width: innerWidth, passed: false, checks: [], error: null, runtimeErrors: [] };
  try {
    await runPlayerRuntimeTests((ok, name) => {
      if (!ok) throw new Error(name);
      result.checks.push(name);
    });
    result.passed = true;
  } catch (error) { result.error = String(error); }
  result.runtimeErrors = runtimeErrors();
  result.passed = result.passed && result.runtimeErrors.length === 0;
  parent.postMessage({ marker, result }, location.origin);
} else {
  const results: Report[] = [];
  for (const width of widths) {
    const frame = document.createElement('iframe');
    frame.title = `Synthetic player checks at ${width}px`;
    frame.style.cssText = `display:block;width:${width}px;height:580px;border:0`;
    const result = await new Promise<Report>(resolve => {
      const finish = (report: Report) => { clearTimeout(timer); window.removeEventListener('message', receive); resolve(report); };
      const receive = (event: MessageEvent) => {
        if (event.origin === location.origin && event.source === frame.contentWindow && event.data?.marker === marker) finish(event.data.result);
      };
      const timer = setTimeout(() => finish({ width, passed: false, checks: [], error: 'Component checks timed out', runtimeErrors: [] }), 20000);
      window.addEventListener('message', receive);
      frame.src = `${location.pathname}?child=1`;
      document.body.append(frame);
    });
    results.push(result);
    frame.remove();
    output.textContent = `Completed ${results.length}/${widths.length} viewports…`;
  }
  const report = document.createElement('pre');
  report.id = 'browser-report';
  report.style.whiteSpace = 'pre-wrap';
  const errors = runtimeErrors();
  const passed = results.every(r => r.passed) && errors.length === 0;
  report.textContent = JSON.stringify({ evidence: 'synthetic browser component tests; no native IPC or listening', passed, runtimeErrors: errors, results }, null, 2);
  output.textContent = passed ? 'PASS — synthetic browser checks' : 'FAIL — synthetic browser checks';
  document.body.append(report);
}
