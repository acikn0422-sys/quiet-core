# 012-B～I executable roadmap

012-A完成审计/合同；下列实现尚未执行。每步保留Rust权威与既有IPC，不重建项目。

| Task | 交付 / 依赖 | 明确验收出口 |
|---|---|---|
| B Design Tokens | 颜色、文字、spacing、focus、semantic error/warning；审计现有App.css→LibraryShell.css级联；不要一次删旧样式 | AA对比表，CJK字体/长标题，token映射逐组件；主要状态无视觉退化；build通过 |
| C Shell + foundational Widget Runtime | B后：Sidebar分导航/动作，Utility Panel Queue/Widgets tabs；一个store owner，分订阅；静态registry验证、Host、ErrorBoundary、v1 config、CodecInfo/LibraryStats两组件 | 默认全禁用；启用仅声明API；错误隔离/禁用卸载/无多余poll；Queue不可卸载；窄屏Player可达；见widget-architecture验收 |
| D Library refinement | B/C：SongRow抽取、focus-within动作，AlbumCard/ArtistRow，Back记忆filters/page/scroll；Cover请求去重 | 同一完整query播放，第二页起点正确；missing失败不清队列；100条分页；500首库5页；搜索/分页乱序不回退 |
| E Persistent Player | B/C：主Play优先、停止/模式次级，Volume简化、position独立渲染 | Pause/Seek/Volume/Next/Stop保持既有语义；metadata不随clock全树render |
| F Expanded Now Playing | C/E：库内独立低密度页面，identity入口与返回；开放两预留slot另审容量 | 与底部同session/state/queue；开关不中断、不新建owner；两个clock展示一致 |
| G States / motion | B～F：interaction matrix全部状态，集中live反馈，错误恢复，reduced-motion | 键鼠等价、非颜色单一状态；无布局抖动，无position复杂动画 |
| H macOS / responsive / a11y | C～G：真实720×580最小以及900/1024/1280/1440，交通灯/滚动/缩放/屏幕阅读器 | 实机截图与键盘逐项记录；无被遮Player；原生标题栏保留；焦点回退可靠 |
| I regression | B～H：合成截图baseline、真实设备播放与Profiler | UI与功能分开报告；500库/5000queue压力分开；scan+play、EOF、重启持久化、错误恢复；未测不写通过 |

## 小范围架构backlog

先C抽离副作用owner和只读stores，再E抽出clock叶子，最后D细化row。禁止仅给LibraryBrowser加memo却继续每帧传入全新player对象。以Profiler确认metadata未变时row commit不增长，且不能靠冻结对象藏真实状态变化。再合并重复Cover和Advanced overview读；业务有别的Album/Artist布局保持独立。

## 验收依赖 / 非目标

E+F为播放体验里程碑；Widget Runtime在C，不要求先完成F。013技术抽屉、014 Night Mode、015 Companion单独任务；v0.1不做频谱DSP、不联网取封面、不支持安装JS、不迁移数据库/引擎/队列。新权限与真正沙箱另开任务。
