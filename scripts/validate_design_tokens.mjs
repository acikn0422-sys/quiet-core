import { readFileSync } from 'node:fs';
import { resolve, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const paths=['src/styles/tokens.css','src/styles/typography.css','src/App.css','src/LibraryShell.css','src/styles/base.css','src/styles/widgets.css'];
const css=paths.map(p=>readFileSync(resolve(root,p),'utf8')).join('\n');
const defs=new Map([...css.matchAll(/(--qc-[\w-]+)\s*:\s*([^;{}]+);/g)].map(m=>[m[1],m[2].trim()]));
function expand(name,chain=[]){
 assert(!chain.includes(name),`Cyclic token ${[...chain,name]}`);
 assert(defs.has(name),`Undefined token ${name}`);
 return defs.get(name).replace(/var\((--[\w-]+)\)/g,(_,n)=>expand(n,[...chain,name]));
}
for(const name of defs.keys())expand(name);
for(const [,name] of css.matchAll(/var\((--[\w-]+)/g))expand(name);
function luminance(hex){
 assert(/^#[a-f\d]{6}$/i.test(hex),`Expected opaque sRGB: ${hex}`);
 const c=hex.slice(1).match(/../g).map(v=>parseInt(v,16)/255).map(v=>v<=.04045?v/12.92:((v+.055)/1.055)**2.4);
 return c[0]*.2126+c[1]*.7152+c[2]*.0722;
}
function ratio(a,b){const x=luminance(a),y=luminance(b);return(Math.max(x,y)+.05)/(Math.min(x,y)+.05);}
const backgrounds=['bg-app','bg-sidebar','surface','surface-player','surface-elevated','surface-hover','surface-pressed','surface-selected','surface-active','surface-placeholder'];
const foregrounds=['text-primary','text-secondary','text-muted','accent','accent-soft','status-info','status-success','status-warning','status-error','decoration-sakura'];
const results=[];
for(const bg of backgrounds){
 for(const fg of [...foregrounds,'focus','border-control']){
  const a=expand('--qc-'+fg),b=expand('--qc-'+bg),value=ratio(a,b),minimum=['focus','border-control'].includes(fg)?3:4.5;
  results.push({foreground:fg,background:bg,colors:[a,b],ratio:value,minimum,pass:value>=minimum});
 }
}
const failures=results.filter(r=>!r.pass);
const residual=paths.flatMap(p=>[...readFileSync(resolve(root,p),'utf8').matchAll(/#[a-f\d]{3,8}\b/gi)].map(m=>({file:p,value:m[0]}))).filter(r=>!r.file.endsWith('tokens.css'));
assert.equal(residual.length,0,'Palette values outside tokens');
const report={tokenCount:defs.size,undefinedOrCyclic:0,contrastPairs:results.length,failures,results,legacySecondaryOnCurrent:ratio('#92939A','#302D25'),proposedOriginalMutedOnSurface:ratio('#6F7179','#222328'),residualColors:residual,limitations:'Static opaque sRGB math, not computed browser styles or full WCAG certification. Disabled alpha and decorative borders exempt; native range rendering needs GUI review.'};
console.log(JSON.stringify(report,null,2));
assert.equal(failures.length,0,'Contrast failures');
