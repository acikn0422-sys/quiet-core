# Screenshot evidence register

本轮已通过macOS GUI工具观察两个同bundle ID应用。`outputs/Quiet Core.app`显示早期浅色Core面板；仓库内`src-tauri/target/debug/bundle/macos/Quiet Core.app`显示空白深色内容区、原生交通灯。进程路径已核对；没有证据能把这两个旧/开发构建视为当前源码的011-H通过构建。没有将其复制成九张“验收图”。

因此九类当前界面截图 **未取得**；GUI访问本身可用，但有效当前构建截图未建立。本轮以当前源码审计为准；未使用参考聊天里不可见的截图像素作证据，也没有保存私人音乐库截图。此目录只保存证据登记，不伪造占位图片。旧窗口观察不计为当前产品P0（构建来源/开发服务缺失尚未定位）。

| 计划文件 | 类型 / 合成场景 | 当前证据 |
|---|---|---|
| 01-songs.png | 合成500首库，100条页，长日文、missing、搜索排序 | 源码，待当前构建截图 |
| 02-albums.png | 原创纯色封面/无图grid | 同上 |
| 03-album-detail.png | 合成专辑，disc/track顺序、Back | 同上 |
| 04-artists.png | 合成Artist A、Unknown Artist | 同上 |
| 05-artist-detail.png | 专辑/歌曲两区 | 同上 |
| 06-recent.png | 可控dateAdded与分页 | 同上 |
| 07-sources.png | 临时合成目录、扫描反馈，不显示真实路径 | 同上 |
| 08-queue-player.png | 两条重复track、独立entry ID，paused/playing/empty补图 | 同上 |
| 09-diagnostics.png | Advanced摘要，路径/设备标识检查后保存 | 同上 |

复验时用现有 [synthetic harness](../../../../src-tauri/examples/task011_g_ui.rs) 与 [dev server](../../../../scripts/task011_g_dev.mjs) 的独立临时库思路，必要时新增专门capture harness；不要对production DB注入数据。现有harness只有252条并自动执行smoke，不能冒称500条Profiler。最终只导出合成窗口，检查图内无个人目录/曲库、API token或设备唯一标识，再保存png。不要将原图带到Git后才脱敏。

尺寸集合1440×900、1280×800、1024×680、900×600、720×580均待实机验证；必须记录CSS viewport与外框像素/Retina scale，不能将截图物理像素当逻辑尺寸。

补充真实原生测试：随后启动已有task011_g_ui二进制+当前源码Vite，独立临时库250个静音WAV+2个missing。前8项通过，等待album grid超时（见[原始结果](../native-smoke.json)）。CUA无法将独立example可执行文件绑定为macOS App（Invalid app），因此没有取得此窗口截图；没有把DOM断言当截图。该binary本轮未重编译，不证明完整当前Rust源码。服务与本轮fixture进程已停止。
