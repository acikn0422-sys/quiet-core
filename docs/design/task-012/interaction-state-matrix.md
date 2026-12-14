# 012-A5 — Interaction matrix / contract

标记：C=现有源码确认；D=设计要求，尚未实施。通用focus-visible 2px暖金outline+3px offset现有；最终Token由012-B统一。hover动作必须同时在focus-within显现，隐藏时不改变布局宽度；不得只用opacity隐藏仍可点击的控件。

| 组件/状态 | 当前 C | 目标 D：视觉、语义、键盘 | Owner |
|---|---|---|---|
| Song normal | Title/Artist组合、Album/Time、三动作恒显 | 标题主、artist/album次；菜单减密度；Enter播放 | D/G |
| hover / focus | 按钮hover边框、focus-visible | hover/focus-within均显示Play/More；菜单Enter/Space开，Escape关并归还焦点 | D/G/H |
| playing | currentTrack ID→●与金色，未检查playback.state | 播放icon+文字可访问名称，不只颜色；current≠playing | D/E/G |
| paused / stopped | 与playing同样● | 暂停icon；stopped只保留current，不声称播放 | D/G |
| selected | 本页selected ID，鼠标背景 | selection与playback独立；不要把普通table当listbox滥用aria-selected；若保留选择需完整键盘模型 | D/H |
| missing | 标题/Play/Next/+禁用；Unavailable原因 | 原因可读、重连Sources入口可键盘到达；不把灰色当唯一提示 | D/G |
| loading / applying | page loading status；player.busy禁用动作 | 保留行身份、aria-busy与单一status，防双击重复提交 | D/G |
| Artwork loading | Cover先置null，同无图placeholder | 固定尺寸中性placeholder，避免跳动；不闪烁skeleton | D/G |
| Artwork ready | img alt=Album artwork | 重复身份图可装饰alt空；独立封面有简短有意义alt | D/H |
| Artwork error / none | 同♫、Artwork unavailable | 视觉可同一占位；技术错误只在可重试详情说明，无图片网络爬取 | D/G |
| Player stopped | Play、Stop、队列保留 | “已停止”与当前选择分离；单一主Play | E/G |
| loading | 主Play禁用；global busy | 单一loading反馈；Stop仍可取消意图；禁止无穷spinner无文本 | E/G |
| playing / paused | Pause / Resume、seek preview | 同一metadata、clock；pause冻结；名称与操作一致 | E/F/G |
| error | lastError、error字段存在；App取部分lastError | 错误为orthogonal状态，不新增Rust state='error'；错误摘要+恢复动作，保留有效播放状态 | E/G |
| Queue empty / normal | 空文案、Add local files / Clear | Queue始终核心功能；Tab进入关闭/列表动作 | C/G |
| Queue current | aria-current + ● | 使用entry ID，重复track可存在；暂停也为current | C/G |
| Queue reordering | 上下移动按钮；无drag | v0.1继续键盘按钮；aria-live一次通报位置；pending锁，失败保留后端次序 | C/G/H |
| Shuffle | aria-pressed | 保留状态；文本/图标同时表达 | E/G |
| Repeat | 文本off/one/all，动态aria-label | 三态不能用单个boolean代替；文本或三选menu，切换后简短播报 | E/G/H |
| Mute | aria-pressed；Unmute/Mute | 状态来自VolumeWriter确认；拖动preview独立；保持调音量解除静音既有行为 | E/G |
| Scan idle / running | banner含processed/discovered | 不逐条assertive播报；导航可继续；扫描非百分比时勿猜ETA | C/G |
| cancelling / failed / done | cancelling、failed可见；done后banner消失 | cancel等待真实settle；成功短暂摘要，revision刷新说明，失败可重试 | C/G |

## 命令、快速双击、轮询

Song标题单击仅选择，双击或Enter播放；行双击排除button，避免同一事件两次play。control有同步pendingRequest ref（不能仅依赖React下一帧busy）。Stop/Clear允许抢占，前端revision与Rust LibraryTicket抵挡旧意图。后续重构必须保留这两层语义。Queue快连点、seek pointerup/blur/keyup、多次Next必须测试，不能把请求次数当播放成功。

queue_status为串行完成后200ms；volume独立200ms；overview完成后1s；不是后端事件推送。EOF由Rust推进，UI轮询不能承担自动下一首。RAF只可作视觉估计，当前最多外推250ms；断开不能无限假播放。

## 键盘验收脚本（待当前构建实测）

1. Tab/Shift+Tab从Sidebar→Search/Sort→歌曲动作→分页→Player；焦点可见且不被裁剪。Enter标题播放，Space按钮执行一次；缺失行原因可读。
2. Queue toggle打开；≤1080当前modal Escape关闭、focus回toggle；宽屏dock不困住焦点；切断点时焦点不可消失。012-C非modal overlay采用focus顺序与Escape，不把整个Player inert。
3. Seek/Volume用箭头、Home/End提交；pending/error后仍能返回主控。Shuffle/Mute读出pressed；Repeat读出三态名称。
4. Album/Artist Back恢复原列表定位；Now Playing返回保留库查询/滚动且不创建新session（012-F）。
5. 系统减少动态效果开启：012-G取消位移/淡入，只允许必要进度反馈；当前CSS无显式reduced-motion规则，也未定义复杂motion，不将缺规则误报为已存在动画违例。
