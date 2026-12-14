# 012-A validation record

2026-10-15，实际已有仓库执行；仅新增docs/design/task-012。没有更改App.tsx、CSS、Rust、DB或Queue生产行为。

| 检查 | 结果 / 限制 |
|---|---|
| npm run check | exit 0，tsc --noEmit通过 |
| npm run build | exit 0；Vite v8.3.2，44 modules；生成dist，未构建新的macOS app |
| tsc -p docs/design/task-012/contracts/tsconfig.json | exit 0；真实DTO import + 正/负类型断言通过 |
| node --test docs/design/task-012/contracts/registry.test.mjs | 11 passed / 0 failed；纯注册输入验证，没有Host运行时 |
| contrast | 32对sRGB计算；current row secondary=4.492:1未达正常小字AA，A-14；拟议muted也不适合正文 |
| 原有文件保留 | 新增前791文件SHA-256与完成后比对，无改变/删除；排除.git/node_modules/target/dist等构建依赖 |
| 文档相对路径 | check-audit.py检查所有本地Markdown链接真实存在；source-index含路径、行号、hash |
| 原生合成smoke | **未通过全程**；8项成功后Timed out: album grid；[native-smoke.json](native-smoke.json)原始报告。使用现有二进制，不是本轮重新编译Rust |
| 当前GUI截图/五尺寸/VoiceOver | 未验收；详见[audit-screenshots登记](audit-screenshots/README.md) |
| 性能 | 没有Profiler、fps或p95数字；仅代码路径分析及后续测量步骤 |
| 历史011-H | 用户明确确认通过，本轮未获得对应原始日志，未重做或撤销其结论 |

构建资源：JS 300.66kB（gzip89.08），CSS14.18kB（gzip3.68）。这是Vite构建输出，不是运行内存或性能测量。未安装新依赖。检查命令不接触用户音乐文件。

## Manual follow-up protocol

1. 使用与当前源码匹配的macOS构建/独立fixture；确认窗口是Library Shell，不是旧Core面板或空白dev bundle。完整复跑现有native harness，定位album grid超时是fixture/native读取/前端哪一层后再宣称通过。
2. 按截图登记取得9类纯合成数据截图；补loading/empty/error/playing/paused/missing，原图检查隐私后再加入docs。
3. 1440×900、1280×800、1024×680、900×600、真实min720×580逐一开关Queue，长日文标题、横向/纵向滚动、交通灯安全区、底栏全部按钮与Tab/Shift+Tab/Enter/Escape。
4. 500首库（当前页100条）做Profiler；5000项队列另测。不得以旧日志/本轮8个断言代替这些检查。

## Scope outcome

A1–A8的源码审计/设计交付已完成，A1/A6/A7的实机证据缺口保留，不能表述为“全部GUI验收通过”。W1 Slots、W2 Registry contract、W3 Shared API、W4 Host/config设计、W5 Developer examples/acceptance均已形成可验证文档与独立合同。B设计Tokens与C基础Runtime均未实施。
