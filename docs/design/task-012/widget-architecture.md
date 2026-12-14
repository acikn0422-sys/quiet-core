# Widget System v0.1 architecture (012-A)

状态：已确定设计和可检查合同；尚无WidgetHost挂载、配置持久化、共享external store或可运行示例。源码可信、编译时注册；capabilities是开发约定与类型约束，不是OS/JS安全沙箱。React组件仍与应用同进程/JS realm；不能承诺恶意源码被阻止import invoke/fs。禁止运行时下载/安装/eval第三方JS；真正不可信插件以后独立WebView/进程、最小权限和可审计消息协议。

## W1 Slots / layout

| Slot | 开放阶段 | 尺寸与容量合同 |
|---|---|---|
| sidebar.bottom | C开放 | Sidebar宽度内，≤160px高，1个启用实例；内容独立overflow:auto；不足高度导航优先，可折叠slot |
| right.panel | C开放 | 桌面建议300–360px，剩余内容高度内滚动；可注册多个但一次挂载1个主要Widget；选择切换卸载旧Widget |
| nowPlaying.side | F预留 | 尚不可注册/配置；F建议280–320px，1个；窄屏转下方必须另定迁移规则 |
| nowPlaying.bottom | F预留 | 尚不可注册/配置；F建议≤240px高，1个；与内容共同滚动 |

WidgetSlot包含4个稳定名称；ActiveWidgetSlot只含前2个，类型与验证器都拒绝将预留slot用作当前支持项。一个ID最多一个实例/位置；order决定right.panel选择器顺序，sidebar冲突仅保留order最小（相同按ID排序），其余禁用并给诊断。

Queue是不可卸载核心Utility Panel tab；Widgets是另一tab，关闭/崩溃/禁用Widget不能删除Queue。tab切换卸载非活动Widget，重新打开不重建核心store。宽屏dock不占Player底行；窄屏panel建议非modal overlay只覆盖main内容区、bottom inset=Player高度，Escape与关闭按钮可达，不能沿用当前全高modal挡Player。需要modal的未来特性另审。固定全屏、任意portal、覆盖seek/volume/play禁止；Host限制box/overflow/局部stacking，可信源码review禁止position:fixed越界（CSS容器不是安全隔离）。Companion overlay未开放。

## W2 Static registry / lifecycle

定义在 [类型合同](contracts/widget-api-v1.ts)，开发流程：创建纯React组件→声明WidgetDefinition→加入immutable builtin tuple→build时校验；AppShell只知道slot，新增组件无需改Shell。静态导入，无全局register副作用。metadata数组及配置启动时validate；重复ID、非法slot、default不在supported、未知capability、apiVersion不等1均拒绝，不静默覆盖。函数/class component作为v0.1边界；memo等对象包装需未来明确验证规则。

Registry在core模块加载之后建立一次。开发/CI invalid导致测试失败；生产发现坏builtin registry则整个Widget层fail closed并给Advanced诊断，核心播放器继续可用。默认非必要Widget均禁用。

启用→验证definition/config→创建能力限定context→mount；禁用/换tab/换slot/关闭Utility Panel→unmount，unsubscribe、AbortController.abort、clearTimeout/Interval、cancelRAF。Host维护实例生命周期；Widget也必须在effect cleanup释放自身资源。不可在render启动IPC/计时器。StrictMode重复mount/unmount不多出poll owner。

## W3 Shared adapter / ownership

```mermaid
flowchart LR
 R[Rust authoritative state] --> I[Existing IPC commands]
 I --> O[One app-owned adapter]
 O --> M[metadata store]
 O --> P[position store]
 O --> Q[queue store]
 O --> L[stats store]
 M --> B[Bottom Player / Now Playing / row identity]
 P --> T[clock leaves]
 M --> H[Capability context → WidgetHost]
 Q --> H
 L --> H
```

当前App usePlayback只作为迁移起点，不可把全controller透传给Widget。单一owner继续确认后端命令/轮询；Widget数增加不得增加queue_status/volume_status周期任务。metadata按session/entry/source/output/track信息变化发布；position分开；queue按语义内容更新且不携带player clock；stats按libraryRevision缓存、in-flight合并。返回Object.is稳定snapshot；useSyncExternalStore是C实现选择，不是假称已有hook。

## W4 Host resilience / config

Host：固定slot边界、标题/关闭/重试UI、每实例ErrorBoundary、能力context、唯一key=id、局部loading/error。ErrorBoundary捕获后代render/constructor/lifecycle错误；不捕获event handler、Promise rejection、setTimeout、所有async错误，也不能防止死循环阻塞主线程。事件/异步必须try/catch→Result/错误状态；Host不能宣称能隔离恶意源码。失败Widgetfallback仍保留tab与关闭按钮，重试显式重挂载；其它组件/音频继续。

配置schema见WidgetLayoutV1：version=1，widgets[{id,enabled,slot,order}]；只存布局偏好，不存源码、路径、快照、音频。C实现独立偏好存储key `quiet-core.widget-layout.v1`（可先localStorage，读写均捕获异常）；不写SQLite音乐库。整数order>=0、有上界10000，widgets最多64；重复ID、未知ID、非法slot、预留slot删除该条并记录原因；某条损坏只回退该条。整体JSON损坏、未知version或非数组→默认全禁用；未来版本不可自动降级覆写，保留原字符串供恢复但不展示私密内容。可用项按order/ID确定顺序；sidebar容量冲突按W1回退。写入失败继续会话内配置并提示未保存，不能阻止播放。C实现JSON解析/normalize及迁移测试；A的纯validator只覆盖注册输入，不冒充配置运行时。

## W5 DX / 012-C acceptance

[examples.typecheck.ts](contracts/examples.typecheck.ts)仅编译声明：core.codec-info(player.read)和core.library-stats(library.read)，都defaultEnabled=false；没有可见React UI。未来CodecInfo读取metadata.store，经useSyncExternalStore订阅，分别展示SOURCE codec/rate/channels/bit depth与OUTPUT device/rate/format；LibraryStats复用011-F的tracks/available/missing/errors/albums等字段。

C必须逐项实测：

1. 注册这两个真实组件；仅编辑registry即可在选择器出现；重复ID/不兼容version/非法slot/控制capability均拒绝。
2. 初始不挂Widget；开启CodecInfo后与真实Player source/output一致，未知bits显示—；切换曲目不闪前一曲metadata；暂停/Seek保持同session。
3. 同时两个只读消费者时基础poll请求数不增加；CodecInfo不被position帧更新；Stats相同revision并发请求合并，扫描结束刷新一次。
4. ErrorBoundary注入render throw后核心Queue/Player仍可用；async错误转Result，不造成unhandled rejection；重试可恢复。
5. tab/关闭/禁用/slot切换/StrictMode反复20次后listener/timer数回基线，迟到IPC不得写回已卸载实例；abort不取消其他消费者。
6. 配置正常重启恢复；未知ID、损坏JSON、未来version、重复、容量冲突、quota失败按W4回退。
7. 1440/1280/1024/900/720宽与长日文内容，Player永远可达；Tab/Shift+Tab/Escape和焦点归还；默认关闭Widget仍是完整播放器。

长期v2：先收集真实扩展需求再考虑control、queue.modify；需命令序列化/错误语义和权限review，不得仅把保留字符串加入union。频谱需独立可丢帧数据通道，不轮询巨型音频数组；不在Audio callback运行Widget代码。
