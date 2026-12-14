import {createServer} from 'vite';
import react from '@vitejs/plugin-react';
// Opt-in test server. Existing private C fixture supplies real Rust IPC and generated silence.
const server=await createServer({configFile:false,plugins:[{
 name:'e-fixture',enforce:'pre',
 configureServer(server){server.middlewares.use((req,_res,next)=>{if(req.url?.startsWith('/scripts/task012_c_ui_smoke.ts'))req.url=req.url.replace('task012_c_ui_smoke','task012_e_ui_smoke');next();});},
 resolveId(id){if(id==='@tauri-apps/api/core')return new URL('./task012_e_tauri.ts',import.meta.url).pathname;},
 transform(source,id){
  if(id.endsWith('/src/main.tsx'))return "localStorage.removeItem('quiet-core.widget-layout.v1');\n"+source;
  const counts={ '/src/features/library/LibraryBrowser.tsx':['  const [selected, setSelected]','SongTable'], '/src/widgets/builtins/CodecInfo.tsx':['  const store =','CodecInfo'], '/src/shell/AppShell.tsx':['  const [view, setView]','AppShell'] };
  for(const [suffix,[marker,name]] of Object.entries(counts))if(id.endsWith(suffix))return source.replace(marker,`  (window.__QC_TEST_RENDER_COUNTS__ ??= {}).${name} = (window.__QC_TEST_RENDER_COUNTS__.${name} ?? 0) + 1;\n${marker}`);
 }
},react()],optimizeDeps:{exclude:['@tauri-apps/api/core']},server:{host:'127.0.0.1',port:1421,strictPort:true,watch:null,hmr:false}});
await server.listen();server.printUrls();
