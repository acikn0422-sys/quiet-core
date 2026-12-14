# 012-B Design System Foundation 1.0

2026-10-16 · 已实施 B1/B3/B4/B5/B7。本文件是实施规范，A 文档仍为历史审计。

## Loading and taxonomy

`src/App.tsx` 仅导入 `src/styles/index.css`。顺序：tokens → typography → App.css → LibraryShell.css → base → widgets。只有 tokens.css 定义根级 token；reduced-motion 媒体规则只覆盖 duration。组件中旧 --bg/--text/--line 等短名已替换，不另保留平行 palette。

Primitive 层（neutral/gold/pink/red/green/blue）只供主题实现。应用用 semantic 层（bg/surface/text/border/accent/focus/status）；Widget 用公开 --qc-widget-*。改变 --qc-text-secondary 会同时影响 Sidebar label、Library metadata、Player time 和 Queue note；改变 --qc-border-subtle 会影响 Sidebar、表格、Queue、Player 分隔。应用不得复制 palette 到局部 :root。

## Decisions and migration

- 保留 app #18191C、sidebar #151619、surface #222328、player #1C1D21；elevated/hover #292A30，selected #26272D，current #302D25，pressed #303139。hover 仍保留既有金色边界反馈，新增 pressed 只影响普通按钮，排除标题和封面按钮。
- secondary 从 #92939A 改为 #A2A3AB，修复 A-14；muted 不采用原拟议 #6F7179，改为 #9B9CA4。标题 primary > artist/album secondary，muted 用说明，避免表达不可用状态仅靠颜色。
- 控件边界 #80828C 与装饰分隔 #36373D 分开。最初试验 #777983 在 pressed 面不足 3:1，验证后已修正。不要用 subtle border 作为唯一控件辨识或焦点标识。
- Warm Gold 用于焦点/当前曲/少量操作；Sakura 只作 artist initial 装饰；错误独立 status-error，其他状态也有 info/success/warning。
- focus-visible 使用 2px outline，offset 3px，不改尺寸或 pointer-events；保留原生 slider、select、滚动条和 macOS 标题栏。selected title / aria-pressed button 追加下划线非颜色提示；nav/current 继续保留边线、●及 ARIA。未解决 A-10 的完整行键盘选择模型，留 D/H。
- disabled opacity .48 + 原生 disabled，loading 保留既有文本/status/aria-busy，不新增 spinner。reduced-motion duration=0；没有新 transition/animation，不冒充 G。
- 间距只将既有 4/8/12/16/20/24/32/40/48 数值替换为同值 tokens。thumb 38、player artwork 52、search minimum 35 已接入。nav/song/control minimum 为未来组件建议，不强行应用以改变 hitbox。library gap 8 / now-playing gap 24 为密度扩展点，非 Night Mode。
- 形状提供 4px compatibility、6/10/14/18、pill；现有 8px/3px 或圆形特殊封面保持原值，避免重排。浮层 shadow 仅提供可选值，现有 Queue 不额外加阴影。
- Diagnostics 旧浅色声明迁移到相同语义色；既有重叠 selector 顺序保留，未进行全局 reset 重写。新 base 只处理颜色模式、字体合成、box sizing、margin、焦点与状态。

## Remaining literal audit

生产 CSS 除 tokens.css 外没有硬编码 hex 色；验证脚本检查此约束。保留的数字按用途分类：

| 类别 | 例子 | 原因 / owner |
|---|---|---|
| 布局约束 | sidebar210/164、queue300/310、player106/110、breakpoint1080/820、table470/430 | 保持已验收几何；C/E/H 负责后续调整 |
| 控件细部 | 7px/10px/6px padding、1px border、38px thumbnail、3px artwork radius | 保留密度，不为了4px步长改变当前布局 |
| 排版细部 | .04/.12em tracking、已有9/10/13/15/18/28px兼容角色 | 后续C/D/E确认再切换全局角色 |
| 唯一图片/无障碍/层级 | preview128、album110、1px sr-only、inset50%、z-index5/100 | 逻辑/媒体/可访问性尺寸，不属于 palette |
| 滚动与列宽 | minmax、百分比、vh/dvh、flex ratios | 结构布局，不需要任意 token 化 |

## Token table

| Token | Value / alias |
|---|---|
| `--qc-neutral-950` | `#151619` |
| `--qc-neutral-900` | `#18191C` |
| `--qc-neutral-850` | `#1C1D21` |
| `--qc-neutral-800` | `#222328` |
| `--qc-neutral-750` | `#26272D` |
| `--qc-neutral-700` | `#292A30` |
| `--qc-neutral-650` | `#2C2D33` |
| `--qc-neutral-600` | `#303139` |
| `--qc-neutral-500` | `#36373D` |
| `--qc-neutral-400` | `#80828C` |
| `--qc-neutral-300` | `#9B9CA4` |
| `--qc-neutral-200` | `#A2A3AB` |
| `--qc-neutral-100` | `#E8E6E2` |
| `--qc-gold-400` | `#B8A06A` |
| `--qc-gold-200` | `#D8BF84` |
| `--qc-gold-950` | `#302D25` |
| `--qc-pink-300` | `#B69AAB` |
| `--qc-red-300` | `#F4A49C` |
| `--qc-green-300` | `#9ACBA8` |
| `--qc-blue-300` | `#A3C5EF` |
| `--qc-bg-app` | `var(--qc-neutral-900)` |
| `--qc-bg-sidebar` | `var(--qc-neutral-950)` |
| `--qc-surface` | `var(--qc-neutral-800)` |
| `--qc-surface-player` | `var(--qc-neutral-850)` |
| `--qc-surface-elevated` | `var(--qc-neutral-700)` |
| `--qc-surface-hover` | `var(--qc-neutral-700)` |
| `--qc-surface-pressed` | `var(--qc-neutral-600)` |
| `--qc-surface-selected` | `var(--qc-neutral-750)` |
| `--qc-surface-active` | `var(--qc-gold-950)` |
| `--qc-surface-placeholder` | `var(--qc-neutral-650)` |
| `--qc-text-primary` | `var(--qc-neutral-100)` |
| `--qc-text-secondary` | `var(--qc-neutral-200)` |
| `--qc-text-muted` | `var(--qc-neutral-300)` |
| `--qc-border-subtle` | `var(--qc-neutral-500)` |
| `--qc-border-divider` | `var(--qc-neutral-700)` |
| `--qc-border-control` | `var(--qc-neutral-400)` |
| `--qc-accent` | `var(--qc-gold-400)` |
| `--qc-accent-soft` | `var(--qc-gold-200)` |
| `--qc-decoration-sakura` | `var(--qc-pink-300)` |
| `--qc-focus` | `var(--qc-gold-400)` |
| `--qc-status-info` | `var(--qc-blue-300)` |
| `--qc-status-success` | `var(--qc-green-300)` |
| `--qc-status-warning` | `var(--qc-gold-200)` |
| `--qc-status-error` | `var(--qc-red-300)` |
| `--qc-overlay-backdrop` | `#0008` |
| `--qc-overlay-drop` | `#151619ed` |
| `--qc-font-ui` | `-apple-system, BlinkMacSystemFont, "Helvetica Neue", "Hiragino Sans", "PingFang SC", "Microsoft YaHei", "Noto Sans CJK JP", "Noto Sans CJK SC", system-ui, sans-serif` |
| `--qc-font-mono` | `ui-monospace, "SFMono-Regular", Menlo, Consolas, "Hiragino Sans", "PingFang SC", monospace` |
| `--qc-weight-regular` | `400` |
| `--qc-weight-medium` | `500` |
| `--qc-weight-semibold` | `600` |
| `--qc-weight-bold` | `700` |
| `--qc-text-display-size` | `30px` |
| `--qc-text-heading1-size` | `26px` |
| `--qc-text-heading2-size` | `20px` |
| `--qc-text-heading3-size` | `16px` |
| `--qc-text-body-size` | `14px` |
| `--qc-text-secondary-size` | `12px` |
| `--qc-text-caption-size` | `11px` |
| `--qc-text-mono-size` | `12px` |
| `--qc-leading-heading` | `1.25` |
| `--qc-leading-body` | `1.5` |
| `--qc-leading-relaxed` | `1.6` |
| `--qc-text-page-title-size` | `28px` |
| `--qc-text-section-size` | `15px` |
| `--qc-text-control-size` | `13px` |
| `--qc-text-micro-size` | `10px` |
| `--qc-text-brand-size` | `18px` |
| `--qc-text-brand-caption-size` | `9px` |
| `--qc-text-drop-size` | `22px` |
| `--qc-space-1` | `4px` |
| `--qc-space-2` | `8px` |
| `--qc-space-3` | `12px` |
| `--qc-space-4` | `16px` |
| `--qc-space-5` | `20px` |
| `--qc-space-6` | `24px` |
| `--qc-space-8` | `32px` |
| `--qc-space-10` | `40px` |
| `--qc-space-12` | `48px` |
| `--qc-radius-xs` | `4px` |
| `--qc-radius-sm` | `6px` |
| `--qc-radius-md` | `10px` |
| `--qc-radius-lg` | `14px` |
| `--qc-radius-xl` | `18px` |
| `--qc-radius-pill` | `999px` |
| `--qc-border-width` | `1px` |
| `--qc-elevation-popover` | `0 8px 24px #0006` |
| `--qc-focus-width` | `2px` |
| `--qc-focus-offset` | `3px` |
| `--qc-disabled-opacity` | `.48` |
| `--qc-loading-opacity` | `1` |
| `--qc-motion-duration` | `120ms` |
| `--qc-motion-easing` | `ease-out` |
| `--qc-nav-row-min-height` | `36px` |
| `--qc-song-row-min-height` | `59px` |
| `--qc-artwork-thumb-size` | `38px` |
| `--qc-artwork-player-size` | `52px` |
| `--qc-control-min-height` | `32px` |
| `--qc-search-min-height` | `35px` |
| `--qc-panel-padding` | `var(--qc-space-4)` |
| `--qc-panel-gap` | `var(--qc-space-3)` |
| `--qc-density-library-gap` | `var(--qc-space-2)` |
| `--qc-density-now-playing-gap` | `var(--qc-space-6)` |
| `--qc-motion-duration` | `0ms` |

## Boundaries

C 实现 App Shell、共享 adapter、WidgetHost/Registry；D 完整 Library；E Player 重排；F Expanded Now Playing；G 完整 motion/states；H responsive/keyboard模型；I 最终视觉验收。Technical Drawer、Night Mode、Companion 不在本轮。
