# Codex Speedbar

[English](README.md) · **简体中文**

Codex Speedbar 显示当前本地会话的实时速度、缓存命中率和 Token 用量，支持 macOS 和 Windows，覆盖 Codex Desktop、Codex CLI 与 VS Code。

| 客户端 | 显示位置 | 如何选择会话 |
| --- | --- | --- |
| [Codex Desktop](#codex-desktop) | 悬浮窗 | 多个桌面窗口共用最近选中的本地聊天 |
| [Codex CLI](#codex-cli) | 终端底部状态栏 | 每个终端独立跟随当前会话 ID，包括 VS Code 集成终端 |
| [VS Code 的 Codex 扩展](#vs-code) | 编辑器底部状态栏 | 跟随前台窗口中带有本地会话 ID 的 Codex 聊天标签 |

**从 0.5.0 升级**时，请先[更新插件](#更新或卸载)。CLI 需要在 `/statusline` 中选中 Speedbar。VS Code 聊天标签使用单独的 [VSIX 扩展包](vscode/codex-speedbar.vsix)，可以独立安装。

## 桌面浮窗预览

### 动态演示

<p align="center">
  <img src="docs/images/speedbar-demo-zh-CN.gif" width="280" alt="Codex Speedbar 动态演示（模拟数据）">
  <br>
  <sub>macOS 模拟数据 · <a href="docs/images/compact-zh-CN.png">收起顶栏</a> · <a href="docs/images/speedbar-live.gif">实时动标</a> · <a href="docs/images/speedbar-trend.gif">24 秒趋势（5× 速）</a> · <a href="docs/ui/README.md">UI 规范</a></sub>
</p>

### 静态预览

<p align="center">
  <img src="docs/images/overview-zh-CN.png" width="280" alt="概览 · 上一轮与当前会话对比">
  <img src="docs/images/history-zh-CN.png" width="280" alt="历史 · 请求速度趋势">
  <img src="docs/images/requests-zh-CN.png" width="280" alt="请求 · 最近请求列表">
  <img src="docs/images/tasks-zh-CN.png" width="280" alt="子任务 · 各来源的 Token 占比">
</p>

## 浮窗显示内容

- **概览** 并排对比上一轮已完成问答和当前会话，悬停指标旁的 `ⓘ` 可查看简短说明。
- **历史** 展示主会话已完成请求的速度曲线，支持切换 10 分钟、30 分钟或全部范围，悬停查看数据点并点击直达单条请求详情。
- **请求** 平滑滚动浏览主会话与子任务最近 100 条已完成请求，支持按时间、速度、耗时或 Token 排序，点击可打开单次请求的完整明细。
- **子任务** 按来源统计累计用量和 Token 占比，点击来源可筛选对应的请求记录。

收起状态常驻显示当前模式、速度、内嵌 24 秒实时速度趋势曲线、缓存命中率、本地会话名称和会话 ID。鼠标悬停展开，移出自动收起。历史、请求和子任务页均支持导出 **CSV** 或 **JSON**。

## 安装桌面端和 CLI 插件

需要支持 `plugin` 命令的 Codex CLI。只有使用悬浮窗时才需要 Codex Desktop。从 GitHub 安装还需要 Git 和访问 GitHub 的网络环境。只使用 VS Code 聊天标签时，可直接[安装配套扩展](#vs-code)。

### 让 Codex 安装

将下面这段话发送到本地 Codex 聊天。

~~~text
请从 GitHub 仓库 chaneasy/codex-speedbar 的 main 分支安装 Codex Speedbar。检测本机操作系统和 CPU 架构，只安装匹配的插件，并确认安装来源、版本和启用状态。
~~~

### 在终端安装

**1. 选择一个插件市场来源。**

从 GitHub 的 `main` 分支安装，运行以下命令。

~~~sh
codex plugin marketplace add chaneasy/codex-speedbar
~~~

如需使用本地仓库副本中的插件，请在仓库根目录执行下面的命令，跳过上面的 GitHub 命令。

~~~sh
codex plugin marketplace add .
~~~

**2. 只运行与你的平台匹配的一条命令。**

**macOS**（Apple 芯片或 Intel）

~~~sh
codex plugin add codex-speedbar@speedbar
~~~

**Windows x64**

~~~bat
codex plugin add codex-speedbar-windows@speedbar
~~~

**Windows ARM64**

~~~bat
codex plugin add codex-speedbar-windows-arm64@speedbar
~~~

**3. 验证安装。**

~~~sh
codex plugin list --marketplace speedbar --json
~~~

确认 `marketplaceSource` 和 `version` 符合预期，且 `installed` 和 `enabled` 均为 `true`。

## Codex CLI

使用 0.7.0 或更高版本的 Speedbar。新开交互式 Codex CLI，输入 `/statusline`，选择 **Choose a status line provider → Codex Speedbar**。如果没有提供程序选项，请确认 CLI 支持自定义状态栏。选择 **Default status line** 可恢复默认显示。

即使多个终端打开同一个目录，各自的状态栏也只读取当前会话。新会话的日志尚未就绪时，状态栏显示等待提示和 CLI 已提供的用量。首个有计时数据的请求完成后即可显示实测速度。

## VS Code

1. 安装 OpenAI 的 Codex 扩展，下载 [Codex Speedbar 扩展包](vscode/codex-speedbar.vsix)。在命令面板中运行 **Extensions: Install from VSIX...** 并选择该文件。
2. 在编辑器标签中打开已有的本地 Codex 聊天。也可以运行 **Codex Speedbar: Open Local Chat by ID**，粘贴完整会话 ID。
3. 切换窗口或标签时，状态栏跟随当前聊天标签。悬停可核对会话 ID、输入和输出用量、请求次数及耗时。窗口失去焦点或切换到普通文件时，读数会隐藏。

侧边栏里的聊天和没有会话 ID 的新建标签无法自动跟踪。只在侧边栏打开的聊天，可用上面的命令在编辑器标签中打开。远程工作区和 WSL 暂不支持。扩展使用本机的 `CODEX_HOME`，默认是 `~/.codex`。

## Codex Desktop

新建本地聊天并发送消息。保持聊天窗口在前台，浮窗默认显示在屏幕右上方。

- 悬停浮窗展开详情；位于屏幕下半区时向上展开，上半区时向下展开。
- 点击页签切换页面，使用触控板或鼠标滚轮平滑滚动请求与子任务列表。
- 点击历史数据点、请求行或来源查看详情，也可将保留的请求导出为 **CSV** 或 **JSON**。
- 跨屏拖动顶栏可保存自定义位置；双击顶栏恢复默认右上角位置。

浮窗直接读取本地 Codex 记录，无需安装或连接代理。请求均速和生成窗口算法参考 [OpenCodex](https://github.com/lidge-jun/opencodex)。

## 隐私与校验

Speedbar 以只读方式打开 `.codex-global-state.sqlite` 和 `state_5.sqlite`，解析已验证的本地主会话 ID、会话名称和关联日志路径。只读取 `CODEX_HOME`（默认为 `~/.codex`）下 `sessions` 和 `archived_sessions` 中未压缩的 `rollout-*.jsonl` 文件，仅提取时间、Token 计数、事件类型、模型名和去重标识，跳过聊天正文、工具参数和工具输出。会话名称和 ID 只在本地桌面浮窗内显示，不会通过 CLI 状态栏资源或 VS Code 管道返回。程序仅在你主动导出时写入统计文件，不会向外部服务发送网络请求。

[校验值清单](SHA256SUMS.txt) 包含各平台的[原生程序](plugins/)。在同一版本的仓库根目录中，macOS 用户可运行 `shasum -a 256 -c SHA256SUMS.txt`。Windows 用户可运行 `Get-FileHash -Algorithm SHA256 .\plugins\*\bin\speedbar.exe`，对照清单检查结果。校验值可用于检查文件是否一致，无法证明发布者身份。

## 更新或卸载

### VS Code 配套扩展

重新安装新版 [VSIX](vscode/codex-speedbar.vsix) 即可更新。卸载时，在 VS Code 扩展面板中搜索 `@id:speedbar.codex-speedbar` 并选择卸载。此操作不影响桌面端或 CLI。

### 桌面端和 CLI 插件

从 GitHub 安装的用户可运行以下命令刷新插件市场。

~~~sh
codex plugin marketplace upgrade speedbar
~~~

从本地目录安装的用户请先更新本地插件文件。更新来源后，重新执行[对应平台的安装命令](#在终端安装)，然后新开 CLI 会话或桌面端本地聊天。用 `codex plugin list --marketplace speedbar --json` 确认版本和启用状态。

卸载时，先移除插件，再移除市场。以下以 macOS 为例。

~~~sh
codex plugin remove codex-speedbar@speedbar
codex plugin marketplace remove speedbar
~~~

Windows 用户将插件名替换为 `codex-speedbar-windows` 或 `codex-speedbar-windows-arm64`。

## 从源码构建

统计核心使用 Rust，统一驱动 macOS AppKit 浮窗、Windows Win32/GDI 浮窗、Codex CLI 状态栏资源与 VS Code 状态栏管道。详见 [架构和构建说明](docs/architecture.md)、[悬浮窗 UI 规范](docs/ui/README.md) 及 [Go 与 Rust 性能对比](docs/performance-rust.md)。在 macOS 上准备 Rust、Node.js 和 Xcode 命令行工具，然后运行以下命令。

~~~sh
cargo test --locked
node --test tests/vscode.mjs
cargo build --release --locked
~~~

[打包脚本](scripts/build.sh) 需要 Python 3、LLVM-MinGW 和相应 Rust 目标，用于更新三个插件程序、第三方声明和 `SHA256SUMS.txt`。在安装了 `vsce` 的环境中运行 [scripts/package-vscode.sh](scripts/package-vscode.sh) 可重新生成 `vscode/codex-speedbar.vsix`；在安装了 FFmpeg 的 macOS 上运行 [scripts/render-previews.sh](scripts/render-previews.sh) 可重新渲染预览图。
