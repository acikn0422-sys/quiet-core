// Focused architectural lint, not a general-purpose formatter/style linter.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
const root = new URL('../src/widgets/', import.meta.url);
for (const name of readdirSync(new URL('builtins/', root)).filter(n => /\.tsx?$/.test(n))) {
 const source = readFileSync(new URL('builtins/' + name, root), 'utf8');
 assert.doesNotMatch(source, /@tauri|\binvoke\s*\(|\bfetch\s*\(|setInterval|setTimeout|requestAnimationFrame|\beval\s*\(/, `Forbidden widget side effect: ${name}`);
}
const css = readFileSync(new URL('runtime.css', root), 'utf8');
assert.doesNotMatch(css, /position:\s*fixed/);
const shell = readFileSync(new URL('../shell/AppShell.tsx', root), 'utf8');
assert.doesNotMatch(shell, /core\.codec-info|core\.library-stats|usePlayback\(|useSources\(/);
console.log('PASS: widget capability boundary, static shell registration, and panel positioning checks.');
