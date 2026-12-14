import React from "react";
import ReactDOM from "react-dom/client";
import { isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
// Select by native identity, not query parameters. Never mount AppShell/volume in the island.
const island = isTauri() && getCurrentWindow().label === 'quiet-island';
async function mount() {
const Root = (island ? await import('./island/QuietIsland') : await import('./App')).default;
ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode><Root /></React.StrictMode>,
);
}
void mount();
