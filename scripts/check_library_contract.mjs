// Check real Rust serialization against frontend types, including extra/missing fields.
import { readFileSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
const path='validation/task011-f/contract-check.ts';
const data=JSON.parse(readFileSync('validation/task011-f/contract.json','utf8'));
const types={detail:'TrackDetail',tracks:'Page<TrackSummary>',albums:'Page<AlbumSummary>',artists:'Page<ArtistSummary>',stats:'LibraryStats',query:'TrackQuery',groupQuery:'GroupQuery'};
let code='import type { TrackDetail, Page, TrackSummary, AlbumSummary, ArtistSummary, LibraryStats, TrackQuery, GroupQuery } from "../../src/features/library/queryApi";\n';
for (const [name,type] of Object.entries(types)) code+=`export const ${name} = ${JSON.stringify(data[name])} satisfies ${type};\n`;
writeFileSync(path,code);
const result=spawnSync(process.execPath,['node_modules/typescript/bin/tsc','--ignoreConfig','--noEmit','--strict','--skipLibCheck','--target','ES2020','--module','ESNext','--moduleResolution','bundler',path],{encoding:'utf8'});
process.stdout.write(result.stdout);process.stderr.write(result.stderr);
if(result.status!==0) process.exit(result.status??1);
console.log('PASS: real Rust serde outputs satisfy 7 frontend contract types (nested summaries, raw NULLs, exact nanosecond string, artwork reference, pagination, stats, query enums).');
