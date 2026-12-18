# Speedbar 0.5.0 架构与构建

发布程序由 Rust 核心和系统原生窗口组成。macOS 使用 Objective-C / AppKit，Windows 使用 C / Win32 与 GDI。程序沿用插件入口、MCP 协议、会话选择规则和位置文件格式。开发、打包和性能复测都不需要 Go。

## 数据如何到达浮窗

| 层 | 入口 | 职责 |
| --- | --- | --- |
| 生命周期 | [main.rs](../src/main.rs) · [protocol.rs](../src/protocol.rs) | 处理 stdio 初始化、单实例选举、待命接管和 EOF 退出。MCP 不提供读取数据的工具。 |
| 调度 | [sampler.rs](../src/sampler.rs) | 首次显示时创建采样线程。最多一个在途请求，隐藏后丢弃旧结果，补算期间优先调度下一批。 |
| 会话索引 | [selection.rs](../src/selection.rs) | 仅在采样线程中持有两个只读 SQLite 连接。数据库身份变化时重新打开。通过同一连接的 `PRAGMA data_version` 检查其他连接的提交。 |
| 增量读取 | [reader.rs](../src/reader.rs) | 限定日志根目录，核对会话头，按文件身份和偏移量增量读取。每轮预算 32 MiB，每行上限 8 MiB。复用 64 KiB 读取缓冲区，最多保留 16 个已验证的日志句柄。 |
| 指标 | [event.rs](../src/event.rs) · [metrics.rs](../src/metrics.rs) | 按行解析，去重并区分请求、问答与子会话。预估值只参与实时显示，完成的问答才写入会话时长统计。 |
| 请求历史 | [requests.rs](../src/requests.rs) | 在统一去重之后，按结算时间保留最近 100 条请求。另为每个来源维护使用量合计。请求不带消息、原始标识或路径。 |
| 浮窗内容 | [panel.rs](../src/panel.rs) · [layout.rs](../src/panel/layout.rs) · [panel.h](../native/panel.h) | Rust 统一生成绘制指令和点击区域，原生窗口负责事件、缩放、绘制和本地保存对话框。所有页签复用浮窗，收起后释放绘制指令。 |
| 速度趋势 | [trend.rs](../src/trend.rs) · [trend.h](../native/trend.h) | 在主线程接收每次有效采样，按单调时钟合并半秒内的更新，最多保留最近 24 秒的 48 个点。展开时复用图标的帧时钟，独立传递归一化坐标、范围和动效状态。 |
| 显示 | [view.rs](../src/view.rs) · [motion.rs](../src/motion.rs) | 生成中英文读数、无障碍描述、三条图标笔画和展开动画进度。 |
| 系统窗口 | [platform.rs](../src/platform.rs) · [bar.h](../native/bar.h) | 窗口留在主线程。原生层接收 3 个顶栏字段、无障碍描述、展开区绘制指令和 3 个笔画参数。字符串在调用期间复制。 |

切换到历史、请求或子任务页时，采样线程额外传递共享的只读请求快照。仅当新增结算且有窗口持有旧快照时才复制内容。切换会话或重建游标会重置筛选与选择。

采样线程向主线程传递数值快照及当前已验证日志的路径。路径只用于系统文件变更通知，不进入可访问性文本或 MCP 响应。读取结束时再次确认当前会话。若用户在补算期间切换了聊天，旧结果不会作为新会话的数据发布。

[macOS](../native/bar_darwin.m) 监听主日志的写入、移动和删除事件，用应用激活通知唤醒隐藏窗口。[Windows](../native/bar_windows.c) 监听主日志所在目录的写入、大小和文件名变化，复用同一 DPI 下的字体。两端都合并密集通知，事件触发的常规扫描最短间隔为 80 ms。约 500 ms 的定时复核覆盖路由和子会话变化，实际触发还受窗口事件循环与在途扫描影响。隐藏期间停止调度并取消日志监听。恢复时立即请求复核。

## 开发与打包

在 macOS 上使用 Rust、Cargo 和 Xcode 命令行工具。此版本在 Rust 1.99.0 上验证。若使用独立 Command Line Tools，可在当前 shell 运行 `export DEVELOPER_DIR=/Library/Developer/CommandLineTools`。

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo build --release --locked
target/release/speedbar --version
target/release/speedbar --self-test live > target/preview.png
target/release/speedbar --self-test live trend-ms=6000 > target/early-trend.png
target/release/speedbar --self-test overview > target/overview.png
target/release/speedbar --self-test requests en dark > target/requests.png
target/release/speedbar --self-test tasks > target/tasks.png
```

跨平台打包需要 Python 3 和 LLVM-MinGW 的 macOS 工具链（含 `bin` 和 `LICENSE.TXT`）。本次使用 LLVM-MinGW 20261215 UCRT。把 `LLVM_MINGW` 指向解压后的工具链目录，或将其 `bin` 加入 `PATH`。在仓库根目录执行以下命令。

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin aarch64-pc-windows-gnullvm x86_64-pc-windows-gnullvm
./scripts/build.sh
shasum -a 256 -c SHA256SUMS.txt
```

[打包脚本](../scripts/build.sh) 对 macOS 两个架构执行合并和临时签名，检查 Windows GUI 子系统和外部运行时依赖，再更新 `plugins/`、第三方声明和校验值。Windows 的 SQLite 编入 EXE。macOS 使用系统 SQLite。打包不会安装插件，也不会向远程仓库发布。

## 行为对照与性能复测

日常回归测试直接读取 [150 组合成样本和预期结果](../tests/data/parity.json)，核对中英文显示字段、警告标志和无障碍文本。运行 `cargo test --locked` 即可。Rust [基准数据生成器](../tests/common/data.rs) 会在计时前校验合成数据的 SHA-256，确保与原始测试输入一致。

在 macOS 图形会话中将 Codex 保持在后台，运行以下命令复测当前实现。可选环境变量 `RUST_BIN` 指定用于进程测量和截图检查的可执行文件绝对路径。

```sh
./scripts/compare.sh
```

脚本将新测量的 Rust 结果与 [0.2.1 的已归档数据](benchmarks/0.3.0-darwin-arm64/go.txt) 对比，写入独立的 `target/comparison.*` 目录。见 [历史基准](performance.md) 和 [迁移对照报告](performance-rust.md)。
