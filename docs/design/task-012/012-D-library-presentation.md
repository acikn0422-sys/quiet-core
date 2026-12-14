# Task 012-D — Library Presentation System v1.0

2026-10-20. Implementation in the existing checkout. User-confirmed A/B/C acceptance is the baseline. This increment does not change production Rust, IPC signatures, SQLite, scanner, audio, queue ownership or Widget Runtime.

## Components and data flow

Reuse LibraryBrowser's page-heading/filters, SongTable, AlbumCards, Artists, ArtistAlbums, PageFooter and QueryState rather than creating a parallel framework. TrackActions is the only extracted interaction component. New Library-scoped CSS loads after accepted theme contracts; 012-B semantic color, spacing, typography and focus tokens remain authoritative. No remote assets, new dependencies or global polling.

Songs: 42px art, approximately 59px standard rows, 14px title, 12px artist, tabular duration. Unavailable/recent rows may grow to retain their extra information. Album and time columns yield to content at narrow Library container widths. Full strings remain in title attributes. Selection has underline and a left edge; current identity uses the existing current-track lookup bound to the backend current queue entry, with Playing/Paused/Current text. Duplicate queue entries remain distinct in Queue; Library identifies their shared track only.

Play and More occupy a fixed-width cell. Mouse hover, keyboard focus-within and touch reveal controls without geometry changes. More is a native button with menu semantics; Enter/Space open it, ArrowDown/ArrowUp/Home/End move focus, Escape closes and restores trigger focus, Tab leaves normally, outside pointer dismisses. Unavailable actions expose aria-disabled and explanatory text. No row click dispatches playback; title Enter and double-click retain full filtered-query atomic library_queue selection, not a page-sized queue.

Albums use fixed square covers and a quiet responsive grid. The full card navigates to detail. Detail retains albumOrder ASC from Rust (disc, track, ID), displays supplied disc/track numbers, and calls the existing atomic adapter for whole-album replace/append. AlbumSummary contains no year; none is inferred. Parent grids and artist tracks stay mounted but hidden while drilling down, preserving page/selection. Parent filters, search and scroll restore on Back. Switching sidebar sections retains the established reset behavior; cross-section session persistence is not introduced.

Artists retain opaque backend keys, actual counts, neutral initials and chevrons. Artist albums describe the full-album navigation semantics; no alias or feat. parsing is introduced.

Recent groups adjacent backend-ordered rows by local calendar month; page boundaries may repeat the same month heading. API v1 timestamps are milliseconds, including 0; no seconds/ISO magnitude guessing or updatedAt fallback. Invalid timestamps display Unknown date. Month tests cover UTC boundary differences in Singapore and Los Angeles. Rescan and tag writes never create UI dates.

## Query and state contract

Search still debounces at 200ms; active request generation suppresses stale successes and failures. Query changes reset pagination. Announced revision/retry refreshes retain the offset; an unannounced database revision mismatch still restarts safely at page zero. If deletion removes the page, clamp to the final valid page. Same-query rows remain visible while refreshing to preserve scroll geometry. Query errors expose Retry and do not issue player commands.

| State | Presentation / behavior |
|---|---|
| Loading / refreshing | status text, retained rows for same query |
| Empty library / detail | Nothing here yet + Sources guidance |
| No search/filter results | distinct matching message + clear action |
| Selected | title underline, left edge, aria-pressed on title |
| Playing / paused | explicit symbols and words, aria-current |
| Missing | availability/reconnect/rescan text, disabled playback |
| Artwork loading / missing / error | fixed geometry, loading label, music placeholder; changed URL can recover |
| Query error | alert + Retry, audio untouched |
| Scanner/revision | existing shell banner; refetch with generation checks |
| Keyboard / focus | existing gold token ring; menus restore focus on Escape/action |

## Audit mapping and boundaries

A-06 repeated row controls: replaced by Play + More. A-10 mouse-only selection: title focus selects and native buttons retain keyboard actions. A-08 artwork states: loading/error/no-image are explicit; cross-instance cover request deduplication remains an optimization not claimed here. A-12 styles: scoped library additions, no global palette or reset. A-14 contrast: existing B token fix retained.

012-E owns Persistent Player visual rearrangement. F owns Expanded Now Playing and slots; G full motion; H full responsive/navigation model; I final broad visual regression. No Technical Drawer, Night Mode, Companion, networking, virtualized list or second player state.

## Reproduction

Frontend: npm run check; npm test; npm run lint; npm run check:widgets; npm run build; node scripts/validate_design_tokens.mjs.
Native opt-in: start node scripts/task012_c_dev.mjs, then cargo run --locked --offline --example task012_d_ui -- <new-temporary-fixture-directory>, using the existing launcher toolchain environment. D has its own example/smoke files and preserves C fixtures/evidence. All audio is generated silence, initially muted. 500 available + 2 missing tracks; pages remain 100 rows. Never use the production database for fixture tests.
