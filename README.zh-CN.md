# Codex Speedbar

[English](README.md) · **简体中文**

[动图演示](#浮窗预览) · [一键安装](#一键安装) · [分步安装](#从-github-安装) · [指标说明](#读懂统计数字) · [常见问题](#常见问题) · [更新与卸载](#更新与卸载)

Codex Speedbar 是 Codex 桌面版的悬浮速度计，默认固定在 Codex 所在屏幕的右上角。切换本地聊天时，速度、缓存命中率和 Token 用量会跟着切换。悬停可对比上一轮完整问答和当前会话的累计数据。

## 浮窗预览

**Codex Speedbar 0.5.0** · [更新说明与下载](https://github.com/chaneasy/codex-speedbar/releases/tag/v0.5.0)

悬停展开浮窗，把鼠标移到指标名后的 ⓘ 上查看说明。点击「历史」切换时间范围，点开「请求」中的一行查看用量，或在「子任务」里比较各来源的 Token 占比。

<p align="center">
  <img src="docs/images/speedbar-demo-zh-CN.gif" width="280" height="352" alt="浮窗操作演示：查看生成速度说明，将历史范围切换到 30 分钟，展开单条请求，查看子任务占比，移出收起再悬停展开">
  <br>
  <sub>macOS 模拟数据 · <a href="docs/images/speedbar-zh-CN.png">静态截图</a> · <a href="docs/images/speedbar-live.gif">实时动标</a> · <a href="docs/images/speedbar-trend.gif">24 秒趋势（5 倍速）</a> · <a href="docs/ui/README.md">界面规范</a></sub>
</p>

顶栏显示本轮主会话的请求均速，≈ 表示含估算。问答结束后，顶栏的「均速」与概览中上一轮的「请求均速」一致。缺少请求计时时，依次尝试显示「上轮」问答均速和「最近」请求速度。

## 一键安装

任选一种方式安装，均跟随 GitHub 默认分支 `main` 更新。请先准备好 Codex 桌面版、支持 `plugin` 命令的 Codex CLI 和能访问 GitHub 的 Git 环境。

**让 Codex 安装**　复制下面这段话，发送到本机的 Codex 聊天。

```text
请从 GitHub 仓库 chaneasy/codex-speedbar 的默认分支 main 安装 Codex Speedbar。检测本机操作系统和 CPU 架构，只安装匹配的插件，并确认插件已启用且跟随 main 分支更新。
```

**或在终端执行一行命令**　只运行与你的电脑匹配的那一条。

**macOS**（Apple 芯片或 Intel） · 终端

```sh
codex plugin marketplace add chaneasy/codex-speedbar && codex plugin add codex-speedbar@speedbar
```

**Windows x64** · 命令提示符（CMD）

```bat
codex plugin marketplace add chaneasy/codex-speedbar && codex plugin add codex-speedbar-windows@speedbar
```

**Windows ARM64** · 命令提示符（CMD）

```bat
codex plugin marketplace add chaneasy/codex-speedbar && codex plugin add codex-speedbar-windows-arm64@speedbar
```

安装后，在 Codex 桌面版新开本地聊天，发送一条消息即可查看浮窗。

## 从 GitHub 安装

已完成[一键安装](#一键安装)的用户可跳过本节。仓库已包含各平台的原生程序，无需另行下载或编译。

**第一步，在终端或 PowerShell 中添加插件市场。**

```sh
codex plugin marketplace add chaneasy/codex-speedbar
```

**第二步，根据运行 Codex 桌面版的电脑，选择一条安装命令。**

| 平台 | 安装命令 |
| --- | --- |
| macOS · Apple 芯片或 Intel | `codex plugin add codex-speedbar@speedbar` |
| Windows · x64 | `codex plugin add codex-speedbar-windows@speedbar` |
| Windows · ARM64 | `codex plugin add codex-speedbar-windows-arm64@speedbar` |

**第三步，在 Codex 桌面版新开一个本地聊天。** 将聊天窗口切到前台，在 Codex 所在屏幕的右上角找到悬浮窗。发送一条纯文字消息，等待回复结束。展开后，某项显示 `—` 表示这项指标暂时无法计算。

> Apple 芯片 Mac 已验证 GitHub 安装和 MCP 服务启动。Intel Mac 和 Windows 仍需桌面实机验证。macOS 程序采用临时签名（ad hoc），尚无经过验证的发布者证书。如果系统阻止启动，请遵循系统的安全策略。

## 使用悬浮窗

| 操作 | 效果 |
| --- | --- |
| 鼠标悬停 | 在屏幕上半部向下展开，在下半部向上展开。概览并排对照上一轮和当前会话。移出后收起。 |
| 单击浮窗 | 点击[页签或记录](#浮窗内的详情)可在浮窗内切换内容。点击顶栏或空白处不打开新窗口。 |
| 打开或保存文件 | 检测到文件弹窗时暂时隐藏，关闭后恢复。悬浮窗与主窗口同层，不再全局置顶。 |
| 移动 Codex 窗口 | 默认使用 Codex 窗口占用面积最大的屏幕。同屏移动时，悬浮窗留在右上角。 |
| 拖动悬浮窗 | 收起和展开时均可跨屏拖动。松手后记住屏幕和位置，重启后恢复。若该屏幕断开，暂时回到 Codex 所在屏幕的右上角。 |
| 双击速度栏 | 清除手动位置，恢复到 Codex 所在屏幕的右上角。 |
| 切换应用或最小化 Codex | 隐藏悬浮窗并暂停采样。返回后，根据仍可读取的本地记录补算用量。 |

### 浮窗内的详情

浮窗完全收起后再次悬停，默认回到「概览」。

- **[概览](docs/images/overview-zh-CN.png)** 并排显示上一轮与当前会话的速度、计时、缓存命中率和 Token 用量。速度、计时和缓存命中率保留单位。输入、输出和合计只显示数字，K 表示千，M 表示百万。鼠标移到前六项指标名后的 ⓘ 上，[简短说明](docs/images/overview-help-zh-CN.png)会紧贴图标上方显示，左右两列读数保持可见。没有会话时只显示一行状态提示。
- **[历史](docs/images/history-zh-CN.png)** 显示主会话逐请求速度。用右上角的[下拉框](docs/images/history-ranges-zh-CN.png)选择最近 10 分钟、30 分钟或全部保留样本。时间范围截至最近一次请求结算。点击数据点查看单条请求。「上一轮其余耗时」为总耗时减去有效请求耗时，可能包含工具执行、等待和缺失计时。
- **请求** 合并主会话和子任务最近 100 条已结算记录，每页 5 条。模型名在数字下方完整显示，名称需要换行时每页 4 条。点击时间、速度、耗时或 Token 表头排序，再次点击切换方向。至少有 5 个有效速度时，低于当前列表中位数一半的读数标为橙色。点击一行查看[请求详情](docs/images/request-detail-zh-CN.png)，点击「返回」回到列表。
- **[子任务](docs/images/tasks-zh-CN.png)** 按来源汇总整个会话。点击来源查看它在最近 100 条内的记录，再点「请求」恢复全部来源。请求和任务编号仅在本次读取中使用。列表可用滚轮或底部按钮翻页。

<img src="docs/images/requests-zh-CN.png" width="280" alt="浮窗内的请求列表，macOS 模拟数据">

点击 **CSV** 或 **JSON** 后自行选择保存位置。请求页导出所有匹配记录，历史和子任务页导出最近 100 条请求。时间戳为 Unix 毫秒，任务 0 表示主会话。导出含模型、时间和用量等统计信息，不含聊天正文、工具内容、文件路径或原始会话标识。

### 读懂统计数字

- **耗时**按原始毫秒四舍五入到整秒，例如 1,740.57 秒显示为 1,741 秒。大于零且不足 1 秒时显示 `<1 秒`，首字延迟保留两位小数。耗时和完整计数使用逗号分隔千位。计算和排序使用原始数据，CSV 和 JSON 中的 `duration_ms` 仍以毫秒为单位。
- **速度趋势**在悬停时显示本轮顶栏请求均速最近 24 秒的变化。曲线从左端开始向右延伸，满 24 秒后向左滚动。圆点代表最新读数，右上角显示最低值和最高值。范围带 ≈ 表示图中含估算。速度不变时曲线为水平线。问答结束后曲线定格，开始新一轮测速、切换会话或隐藏浮窗时清空。趋势只保存在内存中。启用「减少动态效果」后，曲线随采样更新，停止连续滚动和圆点脉动。屏幕可用高度不足时优先显示原有统计项。
- **采样**随日志变化更新。浮窗可见时，程序约每 500 毫秒复核当前会话及其子任务。预估和实时测速期间，左侧三条短线依次升高、变亮再回落。启用「减少动态效果」后图标保持静止，浮窗直接展开或收起。
- **预估**表示本轮还没有有效请求完成。插件从主会话最近 10 次耗时至少 500 毫秒的有效请求中，选取近 10 分钟内同模型的样本，用总输出除以总耗时。没有可用样本时显示「正在测速」。
- **实时**跟踪本轮主会话已完成请求的均速。工具执行期间保留实测值，子任务只计入会话用量和缓存。请求进行中，若有参考样本，用（已完成输出量 + 参考速度 × 估算秒数）除以（已完成请求总秒数 + 估算秒数）。估算秒数取当前请求已用时间与参考样本平均耗时的较小值。带 ≈ 的读数会在请求结算时校正，估算不写入用量或历史统计。
- **末次请求**显示主会话最近一次请求的输出量除以请求耗时，包含首字等待。工具返回、流式错误或已输出但没有新增用量的流结束标记会重置计时起点。缺少重试标记时，等待仍可能被计入。缺少起点、耗时非正或超过 15 分钟的请求仅统计用量。输出包含推理 Token，无需重复相加。
- **请求均速**用有效请求的总输出除以对应的总耗时，包含首字等待。按本地事件时间计算，排除没有输出、耗时非正、缺少起点或超过 15 分钟的请求。短请求按实际耗时计入均速。
- **生成速度**在「上一轮」显示末次请求的估算值，在「当前会话」显示生成均速。末次请求的估算值用输出量除以从推理开始到回答结束的时间。没有推理时从回答开始算。只使用 Codex 的 `item_completed` 计时，估算值带 `≈`。窗口不足 1 秒、包含工具调用、缺少必要计时或只有推理片段时显示「—」。**生成均速**按可用窗口的总输出除以总时长。历史页显示可用生成样本数和有效请求数，例如 12/42 表示 42 条有效请求中有 12 条可估算生成速度。
- **上一轮**保留主会话最近一次已完成的问答。问答均速为该轮输出量除以完整耗时，包含等待和工具执行。末次请求、首字延迟、耗时、缓存命中率和用量都属于这次问答。新问答进行中或取消时，上一轮保持不变。
- **当前会话**显示当前会话从开始到现在的累计数据。用量与缓存包含已记录的进行中请求及关联子任务。问答次数、平均首字延迟、累计耗时和均速按主会话已完成的问答计算。均速等于有有效计时的问答总输出除以对应的总耗时，不计两次提问之间的空闲时间。
- **缓存命中率**只用已知缓存数据的请求计算，分子是缓存输入，分母是这些请求的全部输入。数据不全时用星号标注，没有有效样本时显示「—」。**合计 Token** 等于输入加输出，缓存已包含在输入中。先按原始数值求和，再用 K（千）和 M（百万）缩写，最多保留两位小数。数据不足时显示 `—`。

本地日志按请求记录用量，没有逐个 Token 的到达时间。首个请求结算前，预估值可能与最终结果相差较大。请求均速和生成窗口的算法参考 [OpenCodex](https://github.com/lidge-jun/opencodex)，浮窗只读取 Codex 本地会话数据，无需安装或连接代理。

## 常见问题

| 现象 | 排查方法 |
| --- | --- |
| 没有看到悬浮窗 | 运行 `codex plugin list --marketplace speedbar --json`，确认对应平台的插件已安装并启用。如果客户端还没刷新插件列表，可以新开本地聊天或重启 Codex 桌面版。 |
| 等待会话 | 选择已发送消息的本地聊天。新聊天、非本地路由或无法识别的页面没有可用数据，不会改用全部聊天的统计。 |
| 正在测速或等待测速 | 第一次生成时可能还没有历史样本。完成一次请求后即可获得有效读数。缺少请求计时时会尝试显示整轮均速。 |
| 切换后稍有延迟 | 需要等待桌面端写入当前路由。路由是应用内部的最近页面记录，多窗口、临时聊天和特殊页面可能保留上次的选择。 |
| 部分用量不可用或数据暂不可用 | 确认桌面端与插件使用同一 `CODEX_HOME`。内部数据库结构变化、日志缺失、压缩文件和超过 8 MiB 的单条记录都可能影响读数。 |
| 切换窗口后悬浮窗消失 | 将目标聊天切到前台，关闭重叠的对话框。Windows 版根据前台程序的可执行文件名识别目标窗口。 |

## 隐私与校验

Speedbar 以只读方式打开 `.codex-global-state.sqlite` 和 `state_5.sqlite`，按当前账户的本地路由查找会话及子任务的日志路径。只读取 `CODEX_HOME`（默认为 `~/.codex`）下 `sessions` 和 `archived_sessions` 中未压缩的 `rollout-*.jsonl` 文件。原始记录可能含有隐私内容。扫描时原始字节会经过内存，插件仅提取时间、计数、事件类型、模型和去重标识，跳过聊天正文、工具参数和工具输出。插件不自动保存用量历史，仅在你主动导出时写入统计文件。插件不会向外部服务发送网络请求。

插件根据前台应用和窗口信息判断是否显示悬浮窗并选择默认屏幕，无需截屏或修改 Codex。手动拖动后，插件在系统用户配置目录下的 `Codex Speedbar/position.json` 中仅保存显示器标识和位置偏移。双击速度栏复位时删除该文件。Codex 通过 MCP 启动本地进程，插件不向模型提供工具或资源。

[发布页](https://github.com/chaneasy/codex-speedbar/releases/tag/v0.5.0)提供各平台的 ZIP 压缩包，随附的 `SHA256SUMS.txt` 用于校验这些压缩包。

[校验值清单](SHA256SUMS.txt) 包含各平台的[原生程序](plugins/)。在同一版本的仓库根目录中，macOS 用户可运行 `shasum -a 256 -c SHA256SUMS.txt`。Windows 用户可运行 `Get-FileHash -Algorithm SHA256 .\plugins\*\bin\speedbar.exe`，对照清单检查结果。校验值可用于检查文件是否一致，无法证明发布者身份。

## 更新与卸载

Codex 启动时会在后台检查 Git 插件市场的更新。Speedbar 跟随 `main`，因此可能在下一个正式版发布前收到改动。如需手动检查更新，运行以下命令，然后新开一个本地聊天。

```sh
codex plugin marketplace upgrade speedbar
```

如果之前安装时指定了版本标签，请先按下方说明移除插件和市场，再执行一次[一键安装](#一键安装)，即可改为跟随 `main`。

卸载时，先在下表选择一条对应的命令。如果不再使用这个插件市场，再移除市场。

| 平台 | 卸载命令 |
| --- | --- |
| macOS | `codex plugin remove codex-speedbar@speedbar` |
| Windows x64 | `codex plugin remove codex-speedbar-windows@speedbar` |
| Windows ARM64 | `codex plugin remove codex-speedbar-windows-arm64@speedbar` |

```sh
codex plugin marketplace remove speedbar
```

## 从源码构建

核心使用 Rust，macOS 通过 AppKit 绘制，Windows 通过 Win32/GDI 绘制。见 [架构和构建说明](docs/architecture.md) 及 [Go 与 Rust 性能对比](docs/performance-rust.md)。在 macOS 上准备 Rust 和 Xcode 命令行工具，然后运行以下命令。

```sh
cargo test --locked
cargo build --release --locked
```

[打包脚本](scripts/build.sh) 需要 Python 3、LLVM-MinGW 和相应 Rust 目标。它会更新仓库中的三个插件程序、第三方声明和 `SHA256SUMS.txt`。[性能复测](scripts/compare.sh) 使用保存的历史基准，全程无需安装 Go。
