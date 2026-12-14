# Widget API v1 — normative specification

[TypeScript合同](contracts/widget-api-v1.ts)为规范草案，直接import type现有DTO，不引入生产运行时代码。[架构](widget-architecture.md)规定Host和配置。API v1与011-F library apiVersion不是同一版本域；adapter须分别检查。

## PlayerSnapshot / PositionSnapshot

| 字段 | 真实来源 / 转换 | 不得推断 |
|---|---|---|
| state/sessionId | PlaybackStatus from queue_status.player | 后端只有stopped/loading/playing/paused；error不是第五个state |
| currentEntryId | QueueView.currentEntry | 不等于TrackSummary.id，不拿文件路径作identity |
| track/displayName | 既有useCurrentTrack的library_queue_track/entry.library + entry.displayName fallback | 未入库的直接文件可track=null，禁止把文件名猜成Artist |
| source.codec/sampleRate/channels | PlaybackStatus.source | source rate不是output rate |
| source.bitsPerSample | 当前track ID的library_get_track.raw.bitsPerSample，bitsOrigin=library | 当前PlaybackStatus.source不含bit depth；无可靠匹配为null/unknown；不把output.sampleFormat=f32写为source 32-bit |
| output | PlaybackStatus.output，原DTO字段deviceName/sampleRate/sampleFormat/channels | 不是DAC物理测量、不是bit-perfect认证 |
| lastError | PlaybackStatus.lastError（兼容error可在adapter统一映射） | 不因旧错误把state强制改stopped |
| positionMs/durationMs/positionSource/seeking/seekGeneration | 同一queue_status.player | 毫秒；source字符串保留；不以decoded/buffered位置替代播放位置 |

metadata API刻意不提供currentFile/path、raw完整对象。QueueSnapshot去除path/history/warnings等不必要字段，entries只含id/displayName/trackId；保留playbackOrder、currentEntry、shuffle/repeat/revision。库Stats直接复用011-F LibraryStats的计数与unknownDurationCount，不能将tracks- missing当available（还有errors）。DeepReadonly覆盖嵌套数组，运行时对象需由adapter拷贝/冻结，类型不是防恶意修改机制。

## 请求、缓存、订阅

ReadStore.getSnapshot为同步纯读，返回稳定Resource<T>，不能启动invoke。subscribe返回幂等unsubscribe；listener只提示snapshot变更，不送可变payload。React未来通过useSyncExternalStore(store.subscribe, store.getSnapshot)读取；方法引用稳定且不依赖this。客户端Tauri无SSR承诺。

Resource：idle=data null/error null；loading可以保留同identity旧data且stale=true；ready有data且error null/stale false；error可保留同identity旧data但stale=true，或null。跨session/entry时先清空不匹配metadata，禁止上一曲短暂标成新曲。API不能throw IPC错误给render；Result为请求返回的显式success/error。

position与metadata订阅不同：后端采样周期保留当前完成后200ms语义；共享clock只在需要显示时插值（目前最大250ms），不可更新metadata对象。暂停/停止/seek立即冻结/重锚；每份position携带sessionId，消费者拒绝与metadata不同session的数据。当前state也须在metadata中及时变化，不等track切换。

library.read.stats缓存key=libraryRevision；owner复用useSources的revision更新策略（扫描settle后），扫描中允许stale旧统计；read结果自身libraryRevision优先，迟到旧版本丢弃/重读。metadata缓存key=trackId+libraryRevision，换曲先失效；source/output同session也可能变化，按字段比较。queue snapshot当前revision的保证应结合内容比对，不按计时值发新对象；多domain批量更新后通知，跨域使用sessionId/entryId检查一致性。

refreshStats({signal})启动或加入单一共享读取，成功返回深只读LibraryStats；不允许Widget自行轮询。AbortSignal已取消立即Result aborted；中途取消只移除当前消费者，底层Tauri Promise通常不可撤销，结果可进入有效共享cache但不能通知过期实例。无消费者且无核心需要时可停stats订阅工作；基础播放器poll由App生命周期拥有。忙错误采用现有retryRead的有界策略，不无限排队。

错误code统一unavailable/busy/incompatible/aborted/internal，message为简洁已清理用户路径文本，retryable明确；内部详细原因仅Advanced。后端library_query_busy→busy；API版本不兼容→incompatible；断开/桌面不可用→unavailable。未知错误internal。不得将错误当0首歌或stopped。

## Capability typing / versioning

WidgetDefinition<C>的Component接收WidgetProps<C>；context.api仅包含Pick<CapabilityMap,C>。例如codec只能访问api['player.read']，不能读stats或调用play。v1支持三个read；player.control/queue.modify只在ReservedCapability中记录，不可声明。WidgetId类型的模板字符串不足以验证完整grammar，必须用纯validator检查 `^[a-z][a-z0-9-]*\.[a-z][a-z0-9-]*$` 与唯一性。supportedSlots非空且defaultSlot属于它；v1只允许ActiveWidgetSlot。

新增字段只可兼容添加；删除/改语义/变类型升apiVersion，旧版本有明确adapter或禁用fallback，不能强制cast。DTO若修改导致合同编译失败，应重新评审映射，而不是复制新字段来绕过类型错误。

## 本轮可复验

从仓库根运行：

```sh
npx --no-install tsc -p docs/design/task-012/contracts/tsconfig.json
node --test docs/design/task-012/contracts/registry.test.mjs
```

无需新依赖。负向类型断言检查未授权stats、控制操作、nested mutation、未知slot、保留slot和apiVersion。registry测试校验输入；不声称Host、store去重或配置持久化已通过，相关运行时验收属于C。
