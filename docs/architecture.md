# Speedbar 0.7.0 架构与构建

桌面浮窗、CLI 状态栏和 VS Code 扩展共用 Rust 统计核心。macOS 浮窗使用 Objective-C / AppKit，Windows 浮窗使用 C / Win32 与 GDI。

## 如何隔离会话

- 桌面浮窗使用 `Monitor::poll` 读取桌面端保存的本地路由，读取完成后再次核对路由。桌面应用自身的多个窗口仍共用该路由。
- CLI 每次通过 MCP 的 `resources/read` 请求 `ui://speedbar/statusline`。[状态栏](../src/status.rs) 从 `_meta["com.openai/codex-statusline-state"].thread.id` 获取当前终端显示的会话。日志尚未就绪时仅显示本次请求提供的用量。每个 MCP 连接有自己的读取器，桌面单实例锁只控制浮窗。
- [VS Code 配套扩展](../vscode/extension.js) 监听窗口焦点、活动编辑器组和标签变化。仅接受 `chatgpt.conversationEditor` 的 `openai-codex://route/local/<UUID>`。每次切换先清空显示、关闭旧管道，再启动新订阅。回包时重新核对订阅对象和活动标签，防止从 A 切到 B 再切回 A 时误用 A 的旧结果。没有可用标签时不采样。侧边栏内的导航不在标签事件中。
- 两个新入口都使用 [Monitor::poll_thread](../src/selection.rs) 校验完整 UUID，并通过原有索引和日志头检查。目录、窗口标题、最近写入时间和桌面路由均不参与推断。返回内容限于格式化指标和状态。

运行 `cargo test --locked` 与 `node --test tests/vscode.mjs` 覆盖会话切换和并发读数。运行 `scripts/build.sh` 打包各平台插件，再使用安装了 `vsce` 的环境运行 `scripts/package-vscode.sh` 生成自带本机程序的 VSIX。

## 数据如何到达浮窗

| 层 | 入口 | 职责 |
| --- | --- | --- |
| 生命周期 | [main.rs](../src/main.rs) · [protocol.rs](../src/protocol.rs) | 处理 stdio 初始化、CLI 状态栏发现、浮窗单实例选举、待命接管和 EOF 退出。 |
| 调度 | [sampler.rs](../src/sampler.rs) | 首次显示时创建采样线程。最多一个在途请求，隐藏后丢弃旧结果，补算期间优先调度下一批。 |
| 会话索引 | [selection.rs](../src/selection.rs) | 仅在采样线程中持有两个只读 SQLite 连接。数据库身份变化时重新打开。通过同一连接的 `PRAGMA data_version` 检查其他连接的提交。 |
| 增量读取 | [reader.rs](../src/reader.rs) | 限定日志根目录，核对会话头，按文件身份和偏移量增量读取。每轮预算 32 MiB，每行上限 8 MiB。复用 64 KiB 读取缓冲区，最多保留 16 个已验证的日志句柄。 |
| 指标 | [event.rs](../src/event.rs) · [metrics.rs](../src/metrics.rs) | 按行解析，去重并区分请求、问答与子会话。预估值只参与实时显示，完成的问答才写入会话时长统计。 |
| 请求历史 | [requests.rs](../src/requests.rs) | 在统一去重之后，按结算时间保留最近 100 条请求。另为每个来源维护使用量合计。请求不带消息、原始标识或路径。 |
| 浮窗内容 | [panel.rs](../src/panel.rs) · [layout.rs](../src/panel/layout.rs) · [panel.h](../native/panel.h) | Rust 统一生成绘制指令和点击区域，原生窗口负责事件、缩放、绘制和本地保存对话框。所有页签复用浮窗，收起后释放绘制指令。 |
| 速度趋势 | [trend.rs](../src/trend.rs) · [trend.h](../native/trend.h) | 在主线程接收每次有效采样，按单调时钟合并半秒内的更新，保留 24 秒滚动窗口及左边界前的相邻采样。先计算边界交点，再按可见区间归一化。收起和展开共用同一个帧时钟。 |
| 显示 | [view.rs](../src/view.rs) · [motion.rs](../src/motion.rs) | 生成中英文读数、无障碍描述、三条图标笔画和展开动画进度。 |
| 系统窗口 | [platform.rs](../src/platform.rs) · [bar.h](../native/bar.h) | 窗口留在主线程。原生层接收实时与警告标志、5 个顶栏字段（模式、速度、缓存命中率、会话 ID、会话名称）、无障碍描述、展开区绘制指令和 3 个笔画参数。字符串在调用期间复制。 |

切换到历史、请求或子任务页时，采样线程额外传递共享的只读请求快照。仅当新增结算且有窗口持有旧快照时才复制内容。切换会话或重建游标会重置筛选与选择。

采样线程向主线程传递数值快照、复核后的本地主会话 ID、名称及当前已验证日志的路径。ID 和名称仅进入本地显示和无障碍描述。名称取自当前主会话的 `threads.name`，最多读取 128 个字符，缺失时显示「未命名会话」。仅重命名时保留已有速度曲线。路径只用于系统文件变更通知，不进入可访问性文本或 MCP 响应。读取结束时再次确认当前会话。若用户在补算期间切换了聊天，旧结果不会作为新会话的数据发布。

[macOS](../native/bar_darwin.m) 监听主日志的写入、移动和删除事件，用应用激活通知唤醒隐藏窗口。[Windows](../native/bar_windows.c) 监听主日志所在目录的写入、大小和文件名变化，复用同一 DPI 下的字体。两端都合并密集通知，事件触发的常规扫描最短间隔为 80 ms。请求中约 150 ms、其他状态约 500 ms 的定时复核覆盖路由和子会话变化，实际触发还受窗口事件循环与在途扫描影响。隐藏期间停止调度并取消日志监听。恢复时立即请求复核。

请求与子任务列表共用一个纵向滚动偏移量，切换页签和排序时重置。Rust 只为当前可见行生成绘制指令，裁剪行的点击区域。AppKit 和 GDI 用相同的列表边界裁剪绘制内容。触控板与滚轮在每帧内累计位移，固定区域不随行移动。

## 开发与打包

在 macOS 上需要 Rust 和 Xcode 命令行工具。

```sh
cargo test --locked
cargo build --release --locked
target/release/speedbar --version
target/release/speedbar --self-test live > target/preview.png
target/release/speedbar --self-test live compact > target/compact.png
target/release/speedbar --self-test live compact long-name > target/long-name.png
target/release/speedbar --self-test live trend-ms=6000 > target/early-trend.png
target/release/speedbar --self-test overview > target/overview.png
target/release/speedbar --self-test requests en dark > target/requests.png
target/release/speedbar --self-test tasks > target/tasks.png
target/release/speedbar --self-test requests scroll=12 > target/partial-row.png
target/release/speedbar --self-test live hover=40 requests > target/hover-request.png
target/release/speedbar --self-test live history hover=42 > target/hover-point.png
target/release/speedbar --self-test live requests task=1 > target/source.png
```

跨平台打包需要 Python 3 和 LLVM-MinGW 的 macOS 工具链（含 `bin` 和 `LICENSE.TXT`）。本次使用 LLVM-MinGW 20261215 UCRT。把 `LLVM_MINGW` 指向解压后的工具链目录，或将其 `bin` 加入 `PATH`。在仓库根目录执行以下命令。

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin aarch64-pc-windows-gnullvm x86_64-pc-windows-gnullvm
scripts/build.sh
shasum -a 256 -c SHA256SUMS.txt
```

[打包脚本](../scripts/build.sh) 对 macOS 两个架构执行合并和临时签名，检查 Windows GUI 子系统和外部运行时依赖，再更新 `plugins/`、第三方声明和校验值。Windows 的 SQLite 编入 EXE。macOS 使用系统 SQLite。打包不会安装插件，也不会向远程仓库发布。

## 行为对照与性能复测

- `tests/parity.rs` 覆盖 150 个合成场景，对照 43 个视图字段、中英文无障碍文案、实时标志和警告标志。
- `tests/monitor.rs` 覆盖只读索引、数据库替换、本地路由筛选、目录边界、符号链接、大行跳过、部分行重试、截断重建、主子会话归并和预测过期。
- `scripts/compare.sh` 运行保存的基准、Rust 堆分配统计和 macOS 离屏采样，并输出 [性能对比说明](performance-rust.md)。运行该脚本时将 Codex 留在后台。
