# 012-A1/A4 — Component / state inventory

审计日期 2026-10-15。证据是本仓库当前文件，不是聊天伪接口。用户确认 011-H 完整验收通过；本轮不重新审定其历史结果。行号以 [source-index](source-index.md) 为准。

| UI / responsibility | 实际文件 | 数据与更新 | 当前状态覆盖 |
|---|---|---|---|
| Shell / Sidebar / global feedback | [App.tsx](../../../src/App.tsx) | 顶层 usePlayback、useSources、useCurrentTrack；本地 view/queueOpen | scan/busy/error/warnings，Diagnostics 是 Advanced 分支 |
| Songs / Recently Added | [LibraryBrowser.tsx](../../../src/features/library/LibraryBrowser.tsx) | Tracks → useLibraryPage → queryApi；100条分页；200ms搜索防抖；recent固定dateAdded desc | loading/error+Retry/empty/missing；Play/Next/+，selection仅本地 |
| Albums grid / detail | 同上 AlbumCards / Albums / Tracks | albums、albumTracks；detail排序albumOrder；Play Album提交完整query | 返回、封面fallback、分页；不存在独立AlbumDetail文件 |
| Artists list / detail | 同上 Artists / ArtistAlbums | artists、artistAlbums、artistTracks；artist→album保留artist对象 | 首字符占位；albums与songs独立分页；无外部头像 |
| Sources / Add Folder / Rescan | [useSources.tsx](../../../src/features/library/useSources.tsx) | overview每次完成后1s；扫描结束才取revision；native folder dialog；operation ref锁 | 扫描/cancelling/failed、路径、错误、重扫；首次overview未到时也显示无目录 |
| Persistent Player / metadata | [PersistentPlayer.tsx](../../../src/PersistentPlayer.tsx) | 单一PlaybackController；entryId+revision查library_queue_track | stopped/loading/playing/paused，direct file名称fallback；无Expanded Now Playing |
| Queue drawer / list | [QueueDrawer.tsx](../../../src/features/queue/QueueDrawer.tsx), [QueuePanel.tsx](../../../src/features/queue/QueuePanel.tsx) | 同一player.queue；>1080 dock，≤1080 modal；队列ID独立于track ID | empty/current/move上下按钮/remove；不是拖拽排序 |
| Playback lifecycle / clock | [FilePlaybackPanel.tsx](../../../src/FilePlaybackPanel.tsx) | usePlayback：queue_status完成后200ms；RAF插值最多250ms；progress JSX由hook返回 | pending ref、防旧响应revision、Stop/Clear抢占；source/output分开 |
| Volume | [VolumeControls.tsx](../../../src/VolumeControls.tsx), [volumeWriter.ts](../../../src/volumeWriter.ts) | 独立volume_status 200ms；writer合并写入 | preview/confirmed/pending/error；Mute aria-pressed；调音量可能解除静音（既有语义） |
| Artwork | [ArtworkPreview.tsx](../../../src/features/library/ArtworkPreview.tsx) | 每个Cover单独library_cover；hash/revision触发；asset URL | no/error同一fallback；Preview repairing/cache_missing每1s重试 |
| Diagnostics | [CoreDiagnostics.tsx](../../../src/CoreDiagnostics.tsx), [AudioPanel.tsx](../../../src/AudioPanel.tsx), [LibraryPanel.tsx](../../../src/features/library/LibraryPanel.tsx), [QueryDiagnostics.tsx](../../../src/features/library/QueryDiagnostics.tsx), [DecodeTestPanel.tsx](../../../src/DecodeTestPanel.tsx) | 旧功能面板只在Advanced挂载；LibraryPanel另有700ms轮询；AudioTestPanel测试音500ms | 输出设备/解码/metadata/artwork/query诊断；保留，不扩为日常导航 |

## 真实 IPC 边界

[queryApi.ts](../../../src/features/library/queryApi.ts) 是 011-F DTO/API v1：TrackSummary / TrackDetail.raw / AlbumSummary / ArtistSummary / Page / LibraryStats。库读取命令：library_query_tracks/albums/artists/album_tracks/artist_tracks/artist_albums、library_recently_added、library_get_track、library_stats、library_revision。

[commands/library.rs](../../../src-tauri/src/commands/library.rs) 的 `call` 使用 spawn_blocking。library_queue 接收 selection、mode、startTrackId，Rust resolve_selection→preflight→LibraryBatch，带 LibraryTicket 和 busy重试，不能在UI拆成clear+append+play。library_queue_track 返回当前队列entry对应的 TrackSummary 或null，不是技术metadata详情。

[commands/queue.rs](../../../src-tauri/src/commands/queue.rs) / [lib.rs](../../../src-tauri/src/lib.rs) 注册 queue_status/replace_and_play/append/play_entry/play_next/remove/move/clear、player_next/previous/set_shuffle/set_repeat。播放暂停、seek、volume命令位于 [commands/audio.rs](../../../src-tauri/src/commands/audio.rs)。Widget v1不暴露以上写入命令。

## 当前与目标（明确区分）

```mermaid
flowchart TD
  Rust[现有 Rust Coordinator / LibraryService] --> IPC[Tauri IPC]
  IPC --> Hook[现有 App 内 usePlayback + useSources]
  Hook --> Library[LibraryBrowser + SongTable]
  Hook --> Bottom[PersistentPlayer]
  Hook --> Queue[QueueDrawer]
  Hook -.012-C抽取共享适配层.-> Store[拟建 metadata / position / queue / stats stores]
  Store --> Future[012-F Now Playing / 012-C WidgetHost]
```

Rust 是唯一权威；React pending、seek preview、filter、panel visibility是展示状态。现有hook共享一份controller，但尚无 external store / useWidgetPlayer。不要再在Now Playing或Widget调用usePlayback。012-C把副作用留一个owner，将metadata、position、queue、stats分域；012-E搬移progress渲染，012-F只订阅。先保持200ms读取行为，后以证据调频；无需改变AudioEngine/SQLite/Queue。

## 生命周期与重复工作

- usePlayback清理RAF/定时器、dispose FileOpener、stopDrop；fileOpen.bindNativeDrop处理异步注册完成晚于卸载，立即unlisten；不是已发现listener泄漏。
- useSources、useLibraryPage、useCurrentTrack、Cover均有active/live guards；search clearTimeout；QueueDrawer清理matchMedia listener。当前IPC不支持物理取消：guard只丢弃迟到响应。
- usePlayback在App内setDisplayMs：播放帧可使App及非memo LibraryBrowser重新render；100条当前页，不是同屏500条。未测Profiler，无fps数字。
- 每个Cover同hash可能重复IPC；012-D按hash+revision合并读取，缓存失效应与artwork版本一致，不能永久缓存失败。
- Advanced LibraryPanel overview轮询与全局useSources重复；012-C复用来源，不取消只在Advanced需要的诊断读取。
- 复用按语义：SongRow统一歌曲身份/动作；AlbumCard、ArtistRow不强行共用“通用Card”；Player controls共用命令但保持紧凑/展开布局不同。
