# Quiet Core — Task 012-A UI Audit & Design Architecture Review

2026-10-15 · 完成源码审计与架构/API合同；当前构建GUI尺寸矩阵与九类合成截图未验收。此状态不等于012-B/C实现完成。

## Scope / provenance

真实checkout是已有 `outputs/quiet-core`。Git branch `codex/task-001` 尚无commit，所有项目文件untracked；git diff为空不代表文件没变。新增前对791个非依赖/构建文件记录SHA-256，完成后复核；没有reset/clean/commit/push，没有改sources镜像、Rust、AppShell或生产CSS。用户确认011-H完整通过作为前提；现存011-G验证文档记载的是更早的部分验收，不覆盖用户新确认，也不据此杜撰011-H日志。

证据等级：S=本轮源码/配置核对；T=本轮工具编译/测试/计算；G=本轮有效当前构建GUI；U=用户确认；D=未来设计。此轮没有合格G截图或Profiler结果。[截图登记](audit-screenshots/README.md)记录实际GUI尝试与阻断；[验证记录](validation.md)记录命令与结果；[源码定位](source-index.md)包含行号和文件hash。

交付索引：[组件清单](component-inventory.md) · [状态矩阵](interaction-state-matrix.md) · [B～I路线](012-B-to-I-roadmap.md) · [Widget架构](widget-architecture.md) · [Widget API](widget-api-v1.md)。

## A1–A8 acceptance status

| 项 | 本轮完成 | 证据 / 未验项 |
|---|---|---|
| A1 Baseline inventory | 9类界面、组件/DTO/来源及状态清单 | S；九类当前GUI合成截图待采集 |
| A2 UX/IA | 五场景审计、目标IA与返回/反馈规则 | S/D；用户实机路径待复验 |
| A3 Visual hierarchy | 具体发现、颜色意图与责任任务 | S/T/D；非视觉实施 |
| A4 Component/state | 真实hook/IPC/cleanup与未来单owner结构图 | S；Profiler待测 |
| A5 Interaction matrix | 状态/焦点/键盘/快速请求规范 | S/D；键盘实机待测 |
| A6 Responsive/macOS | 配置最小尺寸与断点审查、五尺寸预检 | S/D；五尺寸均未声称通过 |
| A7 Accessibility/performance | 语义/对比计算/重复工作/测量方案 | S/T；VoiceOver、Profiler、帧率未测 |
| A8 Formal report | 完整文档、finding ID、decision log、验收记录 | 文档/合同验收；实机证据缺口明确保留 |

## A2 information architecture / journeys

目标：左Sidebar（Songs/Albums/Artists/Recently Added/Sources），中央Library，固定底部Player，右侧可关闭Utility Panel（Queue核心tab、Widgets tab）；Expanded Now Playing为独立低密度视图，与底部共享同一state。Diagnostics留Advanced。

| 场景 | Observed S | Expected D / 验证 |
|---|---|---|
| Find→Search→Play | 输入200ms防抖，100条页；query替换全匹配队列，从startTrackId起；默认all含missing可整批失败 | 保留查询原子性；默认/显式Available引导，失败说清整批原因；第二页中间曲验证全query顺序 |
| Album→Detail→Play | AlbumCards→album state；Play Album完整album query；Back清搜索，Tracks重新挂载 | 保留专辑顺序；返回恢复列表filters/page/scroll；点击Album播放需说明是否忽略当前search（现有忽略） |
| Queue Next/Remove | next优先/独立entry ID，remove基于id；up/down重排 | 区分“下一首播放”与立即播放；操作后短反馈，current保留由Rust决定；重复track分别移除 |
| Background Scan→Update | overview1s、settle后revision更新；busy banner | 扫描不阻断浏览/播放；完成摘要+可见刷新；无全库即时实时更新承诺 |
| Player→Now Playing | identity目前div，没有入口 | F新增可键盘触发入口，返回保留原库位置；共享session、clock，开关不改变音频 |

## A3 findings

优先级：P0=核心使用被阻断且证据明确；P1=关键交互/结构/可访问性风险；P2=清晰度/一致性改进。没有确认的P0，因此没有生产最小修复。S表示观察为源码事实；影响推断与待测明确列出。

| ID / priority | 源码位置（详见source-index） | Observed → Expected / 影响 | 建议 / owner / 验证 / 证据 |
|---|---|---|---|
| A-01 P1 | FilePlaybackPanel usePlayback RAF; App调用 | displayMs在App owner更新，LibraryBrowser非memo且player对象变化 → clock局部订阅；可能造成无谓row render | C/E共享分域store；Profiler固定500库、当前100行30秒播放对比commit；S，性能影响未计量 |
| A-02 P1 | QueueDrawer showModal; LibraryShell .overlay | ≤1080全高modal，覆盖底部且使其inert → panel不挡基本播放 | C/H限定内容区非modal overlay及焦点回退；900/1024下开Queue仍可键盘Pause；S，实机待测 |
| A-03 P1 | LibraryBrowser SongTable aria-current | 仅currentTrack匹配，playing/paused/stopped同●/暖金 → 状态明确 | D/G区分current/playing/paused；三态切换并VoiceOver读出；S |
| A-04 P1 | App key=view; LibraryBrowser Back/Tracks key | 切导航remount、Back清search，分页/定位丢失 → 返回恢复浏览上下文 | C/D页面状态容器，album↔artist返回；验证filters/page/scroll不丢；S |
| A-05 P2 | LibraryBrowser row-actions; LibraryShell widths | Play/Next/+每行恒显127px，主内容拥挤 → title为主，焦点可达动作 | D/G预留动作区Play/More，hover或focus-within显示；Tab/Enter/Escape验收；S |
| A-06 P2 | App nav-sources/brand; LibraryBrowser heading/filters | 导航与Add/Rescan/File actions密集；LOCAL LIBRARY+page title重复 → 导航/操作分组，紧凑toolbar | C/D减少重复label，保留表单名称；比较小窗可见行与识别；S |
| A-07 P2 | PersistentPlayer transport; VolumeControls | 主Play与Stop/Shuffle/Repeat权重接近；preview技术文字常驻 → 主控突出、次控收敛 | E/G三栏语义保留，状态详情移Advanced；验证所有原动作仍可达；S |
| A-08 P2 | ArtworkPreview Cover | 同hash每实例invoke，loading/no/error同placeholder → 合并缓存、区分可恢复错误 | D/G hash+revision dedupe；统计IPC并测试失效/错误恢复；S |
| A-09 P2 | LibraryPanel poll + useSources poll | Advanced重复overview读取 → 一个来源共享 | C复用overview adapter；开关Advanced测调用数；S |
| A-10 P2 | SongTable selected/title; QueuePanel Remove | mouse selection无键盘模型；重复Remove按钮无曲名label → 明确选择用途、动作命名 | D/H原生按钮保持；移除动作可读曲名，selection若有业务须实现键盘规范；S |
| A-11 P2 | useSources Sources; App scan-banner | overview null也显示No folders，完成后banner消失 → loading/empty不同、完成短反馈 | C/G独立状态；慢响应/成功/失败测试；S |
| A-12 P2 | App.css + LibraryShell.css | 多代全局button/label/section覆盖 → semantic tokens和受控scope | B逐项迁移不批量删；contrast与Advanced回归；S/T |
| A-13 P2 | PersistentPlayer now-playing div | 无Now Playing入口 → 独立低密度展示共用state | F加可访问按钮和返回；session不变；S/D，计划能力非既有回归 |

| A-14 P1 | LibraryShell .text-stack span / .duration / current row | secondary #92939A在current背景#302D25上4.492:1，正常小字号低于4.5 → current状态仍满足AA | B/G调高次级文字或调整current背景；用未舍入数值重算并做实机检查；S/T |

## Visual direction / contrast

当前LibraryShell已存在主色，不需要本轮替换：Background #18191C、Sidebar #151619、Surface #222328、Offwhite #E8E6E2、secondary #92939A、gold #B8A06A、rose #B69AAB；elevated #292A30。金色只标状态/少量主操作；樱粉极少点缀。Title/Artist保持组合；Album/Duration次级、时间tabular；系统CJK fallback，封面固定比例及统一无图占位。正式tokens与字号是B，非本轮承诺已实施。

[contrast.json](contrast.json)按sRGB线性亮度公式逐对计算；正常文字目标≥4.5:1，大字≥3:1；非文字控件关键轮廓≥3:1需逐场景判断。所有测值是静态颜色数学，不是浏览器computed-style或完整WCAG认证。焦点金色跨三背景亦检查；低对比装饰分隔线不是文字失败。拟议muted #6F7179不可无条件用作小字号正文。禁用opacity不套用正常启用文字结论；hover/current背景另验。当前CSS无复杂motion，G加入动效前必须补reduced-motion。

## A6 window review (S, not GUI pass)

Tauri配置默认1240×800，min720×580；无自定义titleBarStyle，保留原生交通灯/拖动区域。不把新控件放进原生标题栏；自定义标题栏另议。

| 目标viewport | 现有规则 / 风险预检 | 待验证 |
|---|---|---|
| 1440×900 | sidebar210、queue300 dock、player106高，main关闭Queue≈1230、打开≈930（扣内边距前） | 长标题省略、Queue独立滚动、焦点完整 |
| 1280×800 | 同上，queue开main≈770（扣sidebar+queue后）；可用表格宽再减48 | toolbar换行/album grid/底栏文字 |
| 1024×680 | ≤1080 overlay，sidebar210；player min140+300+170 + gaps28 + padding28=666 | modal覆盖Player风险，主滚动和焦点 |
| 900×600 | 同断点；内容高度494 | Sidebar actions、长标题、Queue按钮触达 |
| 720×580 | ≤820 sidebar164、player110；main556再减28=528；table min430 | Footer三栏min135+275+145 +20 gap+28padding=603，内部按钮实际最小宽仍需测 |

1440开Queue main=930（1440-210-300），关=1230；1280开=770。以上均是CSS几何初检，不覆盖字体intrinsic width和原生frame inset。建议沿用1080边界作起点而非无证据改1200；H依据实际overflow定阈值。长日文、无空格文本、200%文字、缩放/Retina、底部105/110高状态提示都需实测。

## A7 performance measurement procedure

现有分页100，不宣称同屏500；用500合成曲库及多张相同原创封面，单独测5000队列传输。React DevTools Profiler记录stopped/playing各30s，分别关/开Queue、切Advanced；记录App/Tracks/SongTable/Clock/CodecInfo commits、actualDuration分布、长任务与请求计数。数据文件保存时间、构建hash、viewport、机型和步骤，不能预填fps/p95。C前后同环境比较：位置帧只更新clock，metadata/row无语义变化不commit；Widget数增加不新增poll，Artwork同key并发只一读。按事件注册/cleanup计数和StrictMode反复mount验证无泄漏。当前无Profiler实测。

## Decision log / keep-change-defer

- D01：保留Rust Library/Queue/Player权威、现有原子library_queue与票据，不改AudioEngine/DB/Queue；UI审计不牵动稳定核心。
- D02：保留Sidebar/Library/底部结构；Queue是核心，Utility Panel通过tab容纳Widget，避免扩展关闭导致队列不可用。
- D03：C先分频订阅再挂Widget；不是再建一份Player state。D/E/F读取相同adapter。
- D04：4个slot名，v0.1只开放2个；播放器区域锁定；Companion overlay暂不开放。
- D05：compile-time trusted React扩展，不提供任意JS加载；capability不是沙箱；control与modify保留。
- D06：本轮合同放docs/contracts，独立tsc验证，无生产import/副作用；示例只typecheck，不虚报运行。
- D07：视觉颜色记设计意图；B实施Tokens、C实施Runtime；A仅必要P0可修，当前无确认P0。
- D08：截图未取得是验收证据缺口，不以旧构建或浏览器mock冒充真实macOS通过；后续I仍需实机验收。

## External specification references

- [W3C WCAG 2.2 Contrast Minimum](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html)：正常文字4.5:1，大字3:1，不将4.492舍入成合格4.5；装饰/禁用例外单独判断。
- [React useSyncExternalStore](https://react.dev/reference/react/useSyncExternalStore)：稳定snapshot与订阅清理依据。
- [React Error Boundary](https://react.dev/reference/react/Component#catching-rendering-errors-with-an-error-boundary)：render错误边界及异步限制依据。

本轮核验：2026-10-15。A-14为静态对比缺口，尚未修改颜色。
