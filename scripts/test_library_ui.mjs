import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {test} from 'node:test';
import ts from 'typescript';
const source=readFileSync(new URL('../src/features/library/pageState.ts',import.meta.url),'utf8');
const js=ts.transpileModule(source,{compilerOptions:{target:ts.ScriptTarget.ES2022,module:ts.ModuleKind.ES2022}}).outputText;
const {PageGuard,retryRead,dateAddedLabel}=await import(`data:text/javascript;base64,${Buffer.from(js).toString('base64')}`);
const page=(offset,revision=1)=>({apiVersion:1,libraryRevision:revision,offset,limit:100,total:250,items:[]});
test('old search/page responses cannot overwrite a newer query, including errors/retries',()=>{
 const guard=new PageGuard();const old=guard.begin();const latest=guard.reset();
 assert.equal(guard.accept(latest,page(0,2)),'accept');assert.equal(guard.accept(old,page(100,1)),'stale');
 const a=guard.begin(),b=guard.begin();assert.equal(guard.accept(b,page(100,2)),'accept');assert.equal(guard.accept(a,page(0,1)),'stale');
});
test('pages from a changed SQLite revision restart at page zero',()=>{
 const guard=new PageGuard();assert.equal(guard.accept(guard.begin(),page(0,1)),'accept');
 assert.equal(guard.accept(guard.begin(),page(100,2)),'restart');
 assert.equal(guard.accept(guard.reset(),page(0,2)),'accept');assert.equal(guard.accept(guard.begin(),page(100,2)),'accept');
});
test('API versions rejected; offset pages without a baseline cannot be merged',()=>{
 const guard=new PageGuard();assert.equal(guard.accept(guard.begin(),page(100)),'restart');
 assert.throws(()=>guard.accept(guard.begin(),{...page(0),apiVersion:2}),/Unsupported/);
});
test('busy query retry is bounded; ordinary errors never loop',async()=>{
 let count=0;assert.equal(await retryRead(async()=>{if(++count<3)throw {code:'library_query_busy'};return 42;}),42);
 count=0;await assert.rejects(retryRead(async()=>{count++;throw {code:'library_db'};}));assert.equal(count,1);
 count=0;await assert.rejects(retryRead(async()=>{count++;throw {code:'library_query_busy'};}));assert.equal(count,4);
});
test('disposed generation cancels queued retries',async()=>{
 let active=true,count=0;await assert.rejects(retryRead(async()=>{count++;active=false;throw {code:'library_query_busy'};},()=>active),/superseded/);assert.equal(count,1);
});
test('first-import dates use milliseconds unchanged',()=>{
 const epoch=1704067200123;assert.equal(dateAddedLabel(epoch),new Date(epoch).toLocaleString());
});
