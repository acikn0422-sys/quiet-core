# Widget Theme API 1.0

2026-10-16 · CSS-only contract；与 [012-A architecture](widget-architecture.md) / [read-only API](widget-api-v1.md) 对齐。Theme版本与Widget apiVersion=1、Library API版本分开；未改动 TypeScript 合同。

## Public properties

| Public token | Semantic alias |
|---|---|
| `--qc-widget-bg` | `--qc-surface` |
| `--qc-widget-text` | `--qc-text-primary` |
| `--qc-widget-muted` | `--qc-text-muted` |
| `--qc-widget-accent` | `--qc-accent` |
| `--qc-widget-border` | `--qc-border-subtle` |
| `--qc-widget-focus` | `--qc-focus` |
| `--qc-widget-radius` | `--qc-radius-md` |
| `--qc-widget-padding` | `--qc-panel-padding` |
| `--qc-widget-gap` | `--qc-panel-gap` |
| `--qc-widget-font` | `--qc-font-ui` |
| `--qc-widget-font-mono` | `--qc-font-mono` |
| `--qc-widget-font-size` | `--qc-text-body-size` |
| `--qc-widget-line-height` | `--qc-leading-body` |

在可信编译时组件最外层加 `.qc-widget`，自己的 selector 使用唯一组件类，例如 `.codec-info .metadata`。公共别名在边界定义，后代继承；Host未来可在祖先覆盖 semantic token，具体Widget可用 `.qc-widget.codec-info { --qc-widget-padding: var(--qc-space-2); }` 覆盖公开变量。不从 primitive 或任意内部 --qc-* 推导 palette，不向 :root/html/body 写样式，不写全局 button/p/section。

默认border/padding/font/radius由边界提供，容器 min-width:0 支持长文本。Widget内部布局自行使用 public gap；边界不提供position:fixed/portal/安全隔离。选中、loading、error应有文本/ARIA；contrast必须对覆盖后的实际背景复验。namespace是开发约定，不是CSS或JS沙箱。

稳定性：v1的以上名字、用途、单位类别保留；新增可选token为minor；调整视觉数值在对比度/布局验证后可兼容更新；删除/改语义/类型须Theme major升级并提供迁移说明或兼容alias，不能静默打断旧Widget。主题只承诺受支持边界内的这些公开变量；没有公开 --qc-neutral-*。

## Example and acceptance

[可运行静态样例](012-B-widget-theme-example.html)使用真实应用样式，可在仓库 `npm run dev` 后访问 `/docs/design/task-012/012-B-widget-theme-example.html`。展示默认及compact两种padding、CJK/ellipsis、mono时间、focus/disabled/pressed，纯HTML无API依赖。不将此样例注册到生产应用。

实测720px：两Widget各328px，默认padding16px/compact8px；背景rgb(34,35,40)、文字rgb(232,230,226)相同；Tab获得2px暖金焦点，并跳过disabled按钮到输入框。由真实CSS继承，无复制palette。

C 仅开放 sidebar.bottom / right.panel；nowPlaying.side/bottom仍预留。Theme不改变slot容量，不提供Host生命周期、ErrorBoundary、store、配置或插件安装。C接入时在slot约束内挂此class，必须另测overflow、卸载清理和焦点回退；Queue不能依赖Widget启用状态。
