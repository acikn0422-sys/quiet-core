# 012-B Typography 1.0

2026-10-16 · 实际文件 src/styles/typography.css + tokens.css，现有字体大小保持同值迁移。

| 角色 | size px | line-height（新组件） |
|---|---:|---:|
| display | 30 | 1.25 |
| heading1 | 26 | 1.25 |
| heading2 | 20 | 1.25 |
| heading3 | 16 | 1.25 |
| body | 14 | 1.5 |
| secondary | 12 | 1.5 |
| caption | 11 | 1.5 |
| mono | 12 | 按容器继承 |

类 .qc-type-display/heading1/heading2/heading3/body/secondary/caption 可选；旧 h1 28、h2 15、Player 10/11/13、品牌18/9通过 page-title/section/micro/control/brand 等 compatibility tokens 保留。避免替换为26/20后改变当前行高。字重 regular400、medium500、semibold600、bold700；正文已有 line-height1.5/1.6 直接替换，未全局强制行高。

UI 字体 --qc-font-ui：-apple-system → BlinkMacSystemFont → Helvetica Neue → Hiragino Sans → PingFang SC → Microsoft YaHei → Noto Sans CJK JP/SC → system-ui → sans-serif。字形按本机字体与脚本逐字符回退，不下载字体，不保证每个平台完全一致。mono：ui-monospace/SFMono-Regular/Menlo/Consolas，中文日文回退 Hiragino/PingFang；code/pre/.qc-mono 使用此栈。time/duration 保留 tabular-nums，避免进度跳字，不将歌曲标题变成 monospace。

标题 primary、artist/album 次级信息 secondary；已有 strong 保留权重，title-button/text-stack/album-cell 的 ellipsis/nowrap/min-width/tooltip JSX 完全保留。不要对所有 CJK 文字强制 word-break:break-all；现有路径/诊断 overflow-wrap:anywhere 保留。

## Verified specimen

[静态样例](012-B-widget-theme-example.html)实际在内置浏览器1280×720和720×580查看：妄想感傷代償連盟、アンノウン・マザーグース、グリーンライツ・セレナーデ 可见，窄宽长标题省略；数字01:23 / 04:56与48,000 Hz可读。样例为真实 CSS、合成内容，不是完整播放器截图。完整 Library CJK/200%缩放/VoiceOver 仍需原生验收。
