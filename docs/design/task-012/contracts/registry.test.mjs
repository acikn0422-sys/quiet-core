import { test } from 'node:test';
import assert from 'node:assert/strict';
import { validateRegistry } from './validate-registry.mjs';
const valid = { id:'core.codec-info', apiVersion:1, name:'Codec', description:'Source', supportedSlots:['right.panel'], defaultSlot:'right.panel', defaultEnabled:false, capabilities:['player.read'], Component:()=>null };
test('accepts two distinct trusted declarations without mutating input', () => {
 const a=Object.freeze(valid), b=Object.freeze({...valid,id:'core.library-stats',capabilities:['library.read']});
 assert.deepEqual(validateRegistry(Object.freeze([a,b])), []);
});
for (const [label,patch] of Object.entries({version:{apiVersion:2},slot:{supportedSlots:['nowPlaying.side']},default:{defaultSlot:'sidebar.bottom'},control:{capabilities:['player.control']},id:{id:'../evil'},empty:{supportedSlots:[]},component:{Component:'url.js'},enabled:{defaultEnabled:'yes'}})) {
 test(`rejects ${label}`, () => assert.ok(validateRegistry([{...valid,...patch}]).length));
}
test('rejects duplicate IDs independent of display name',()=>assert.match(validateRegistry([valid,{...valid,name:'Other'}]).join(),/duplicate/));
test('rejects malformed external value',()=>assert.ok(validateRegistry(null).length));
