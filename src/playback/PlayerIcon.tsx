/** Local, decorative icons. Accessible names belong to the actual controls. */
const lineIcons = {
  'play-next': 'm4 3 6 4-6 4ZM13 7h8M4 15h17M4 20h13',
  'queue-add': 'M3 5h17M3 11h12M3 17h7m7-4v8m-4-4h8',
  songs: 'M9 18V6l11-3v12M9 10l11-3M9 17c0 4-6 5-6 2s6-5 6-2Zm11-3c0 4-6 5-6 2s6-5 6-2Z',
  albums: 'M4 4h16v16H4ZM16 12a4 4 0 1 0-8 0 4 4 0 0 0 8 0Z',
  artists: 'M13 7a3 3 0 1 0-6 0 3 3 0 0 0 6 0ZM3 20v-2a7 7 0 0 1 14 0v2M16 4a3 3 0 0 1 0 6m2 3a6 6 0 0 1 3 5',
  recent: 'M21 12a9 9 0 1 0-18 0 9 9 0 0 0 18 0ZM12 6v6l4 2',
  sources: 'M3 6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z',
  'folder-add': 'M3 6a2 2 0 0 1 2-2h5l2 3h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2ZM12 10v7m-3.5-3.5h7',
  rescan: 'M20 9a8 8 0 0 0-14-3L3 9m0-5v5h5m-4 6a8 8 0 0 0 14 3l3-3m0 5v-5h-5',
  'file-open': 'M13 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-9Zm0 0v7h6M8 15h6m-3-3 3 3-3 3',
  output: 'M4 14V11a8 8 0 0 1 16 0v3M4 12h4v8H6a2 2 0 0 1-2-2Zm16 0h-4v8h2a2 2 0 0 0 2-2Z',
  diagnostics: 'M3 7h7m4 0h7M10 4v6M3 17h11m4 0h3m-7-3v6',
  search: 'M17 10.5a6.5 6.5 0 1 0-13 0 6.5 6.5 0 0 0 13 0Zm-1 5.5 4.5 4.5',
  chevron: 'm6 9 6 6 6-6',
  'sort-asc': 'M12 6h3m-3 6h6m-6 6h9M6 5v14M2 9l4-4 4 4',
  'sort-desc': 'M12 6h9m-9 6h6m-6 6h3M6 5v14m-4-4 4 4 4-4',
};
export type PlayerIconName = keyof typeof lineIcons | 'play' | 'pause' | 'previous' | 'next' | 'stop' | 'shuffle' | 'repeat' | 'volume' | 'muted' | 'queue' | 'loading';
export default function PlayerIcon({ name }: { name: PlayerIconName }) {
  return <svg className="player-icon" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true" focusable="false">
    {name in lineIcons && <path d={lineIcons[name as keyof typeof lineIcons]} />}
    {name === 'play' && <path d="m9 5 11 7-11 7Z" fill="currentColor" stroke="none" />}
    {name === 'pause' && <><path d="M8 5v14M16 5v14" strokeWidth="4" /></>}
    {name === 'previous' && <><path d="M5 5v14" /><path className="skip-arrow" d="m19 5-11 7 11 7Z" fill="currentColor" stroke="none" /></>}
    {name === 'next' && <><path d="M19 5v14" /><path className="skip-arrow" d="m5 5 11 7-11 7Z" fill="currentColor" stroke="none" /></>}
    {name === 'stop' && <rect x="6" y="6" width="12" height="12" rx="1" />}
    {name === 'shuffle' && <><path d="M3 6h3c5 0 7 12 12 12h3m-4-4 4 4-4 4M3 18h3c2 0 3-2 4-4m4-4c1-2 2-4 4-4h3m-4-4 4 4-4 4" /></>}
    {name === 'repeat' && <path d="M4 10V8a3 3 0 0 1 3-3h13m-4-4 4 4-4 4M20 14v2a3 3 0 0 1-3 3H4m4-4-4 4 4 4" />}
    {(name === 'volume' || name === 'muted') && <><path d="M3 9h4l5-4v14l-5-4H3Z" />{name === 'volume' ? <path d="M16 8a6 6 0 0 1 0 8m3-11a10 10 0 0 1 0 14" /> : <path d="m16 9 6 6m0-6-6 6" />}</>}
    {name === 'queue' && <><path d="M3 5h18M3 11h12M3 17h8m5-2 5 3-5 3Z" /></>}
    {name === 'loading' && <><circle cx="5" cy="12" r="1" /><circle cx="12" cy="12" r="1" /><circle cx="19" cy="12" r="1" /></>}
  </svg>;
}
