import { createServer } from 'vite';
import react from '@vitejs/plugin-react';
// Test server only: render counters are injected into actual components, absent in production bundles.
const server = await createServer({
 configFile: false,
 plugins: [{ name: 'd-fixture-entry', configureServer(server) { server.middlewares.use((req, _res, next) => { if (req.url?.startsWith('/scripts/task012_c_ui_smoke.ts')) req.url = req.url.replace('task012_c_ui_smoke', 'task012_d_ui_smoke'); next(); }); } }, { name: 'fixture-render-counters', enforce: 'pre', resolveId(id) { if (id === '@tauri-apps/api/core') return new URL('./task012_c_tauri.ts', import.meta.url).pathname; }, transform(source, id) {
  if (id.endsWith('/src/main.tsx')) return "localStorage.removeItem('quiet-core.widget-layout.v1');\n" + source;
  if (id.endsWith('/src/features/library/LibraryBrowser.tsx')) return source.replace('  const [selected, setSelected]', "  (window.__QC_TEST_RENDER_COUNTS__ ??= {}).SongTable = (window.__QC_TEST_RENDER_COUNTS__.SongTable ?? 0) + 1;\n  const [selected, setSelected]");
  if (id.endsWith('/src/widgets/builtins/CodecInfo.tsx')) return source.replace("  const store =", "  (window.__QC_TEST_RENDER_COUNTS__ ??= {}).CodecInfo = (window.__QC_TEST_RENDER_COUNTS__.CodecInfo ?? 0) + 1;\n  const store =");
 } }, react()], clearScreen: false,
 optimizeDeps: { exclude: ['@tauri-apps/api/core'] },
 server: { host: '127.0.0.1', port: 1421, strictPort: true, watch: null, hmr: false },
});
await server.listen(); server.printUrls();
