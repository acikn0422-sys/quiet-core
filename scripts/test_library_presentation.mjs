import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import ts from 'typescript';
const source=readFileSync(new URL('../src/features/library/pageState.ts',import.meta.url),'utf8');
const js=ts.transpileModule(source,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}}).outputText;
const {recentMonth,validAddedDate,PageGuard}=await import(`data:text/javascript;base64,${Buffer.from(js).toString('base64')}`);
test('first-import milliseconds group at local month boundaries without heuristic conversion',()=>{
 const epoch=Date.parse('2024-01-31T18:00:00Z');
 assert.equal(recentMonth(epoch,'Asia/Singapore').key,'2024-02');
 assert.equal(recentMonth(epoch,'America/Los_Angeles').key,'2024-01');
 assert.equal(recentMonth(1704067200,'UTC').key,'1970-01');
 assert.equal(recentMonth(0,'UTC').key,'1970-01');
 assert.equal(recentMonth(NaN).key,'unknown');
 assert.equal(validAddedDate(Infinity),null);
 assert.equal(validAddedDate(9e18),null);
});
test('announced revision may refresh same offset; unannounced change must restart',()=>{
 const g=new PageGuard();
 const page={apiVersion:1,libraryRevision:5,offset:400,total:502,limit:100,items:[]};
 const old=g.begin();const current=g.reset(5);
 assert.equal(g.accept(current,page),'accept');
 assert.equal(g.accept(old,page),'stale');
 assert.equal(g.accept(g.begin(),{...page,libraryRevision:6}),'restart');
});
