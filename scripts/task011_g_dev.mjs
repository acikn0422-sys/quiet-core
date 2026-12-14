import { createServer } from 'vite';
import react from '@vitejs/plugin-react';
// Fixture-only server: iCloud hydration must not reload a running native test.
const server = await createServer({
  configFile: false,
  plugins: [react()],
  clearScreen: false,
  server: { host: '127.0.0.1', port: 1420, strictPort: true, watch: null, hmr: false },
});
await server.listen();
server.printUrls();
