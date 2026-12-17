# Codex Speedbar

[English](README.md) · **简体中文**

Codex Speedbar 是 Codex 桌面版的悬浮速度计，默认固定在 Codex 所在屏幕的右上角。切换本地聊天时，速度、缓存命中率和 Token 用量会跟着切换。悬停可对比上一轮完整问答和当前会话的累计数据。

**预览版 · `0.2.0-preview.9`**　悬浮窗可见时约每 500 毫秒读取一次当前会话及其子任务的增量记录。显示「实时」时，左侧三条短线依次升高、变亮再回落，表示正在测速。开启系统减少动态效果后，图标保持静止，悬浮窗直接展开或收起。实时读数带 `≈` 时包含预测，回复完成后会自动校正。实时窗口结束后，默认显示「上轮」平均速度，包含等待和工具耗时。没有可用的上轮均速时，才显示「最近」请求速度。

<p align="center">
  <img src="docs/images/speedbar-zh-CN.png" width="280" alt="悬浮窗显示实时速度约 52.3 tok/s，最近请求 48.6 tok/s，缓存命中率 94.2%">
  <br>
  <sub>macOS 悬停展开效果，使用模拟数据 · <a href="docs/images/speedbar-live.gif">查看实时动标</a> · <a href="docs/ui/README.md">界面规范</a></sub>
</p>

## 从 GitHub 安装

请先准备好 Codex 桌面版、支持 `plugin` 命令的 Codex CLI，以及能访问 GitHub 的 Git 环境。仓库已包含各平台的原生程序，无需安装 npm 包或额外的语言运行环境，也无需下载 ZIP 或自行编译。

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

> Apple 芯片 Mac 已验证 GitHub 安装和 MCP 服务启动。Intel Mac 和 Windows 仍需桌面实机验证。macOS 程序采用临时签名（ad hoc），预览版尚无经过验证的发布者证书。如果系统阻止启动，请遵循系统的安全策略。

## 使用悬浮窗

| 操作 | 效果 |
| --- | --- |
| 鼠标悬停 | 移入时朝空间更大的一侧展开，移出时收起。速度栏在屏幕下半部时向上展开，在上半部时向下展开。详情依次显示最近完成的问答和当前会话累计。两区分别显示计时、缓存命中率和 Token 用量。 |
| 打开或保存文件 | 检测到文件弹窗时暂时隐藏，关闭后恢复。悬浮窗与主窗口同层，不再全局置顶。 |
| 移动 Codex 窗口 | 默认使用 Codex 窗口占用面积最大的屏幕。同屏移动时，悬浮窗留在右上角。 |
| 拖动悬浮窗 | 可跨屏拖动。松手后记住屏幕和位置，重启后恢复。若该屏幕断开，暂时回到 Codex 所在屏幕的右上角。 |
| 双击悬浮窗 | 清除手动位置，恢复到 Codex 所在屏幕的右上角。 |
| 切换应用或最小化 Codex | 隐藏悬浮窗并暂停采样。返回后，根据仍可读取的本地记录补算用量。 |

### 读懂统计数字

- **实时**按最近 3 秒的滑动窗口计算。把每次请求的输出量按耗时均匀分摊，只计入与窗口重叠的部分。并行子任务的速度会叠加。生成期间优先用同一任务最近 10 分钟内最多 3 次请求的总输出除以总耗时。样本不足时，依次参考本会话内同模型、任意模型最近 30 分钟内最多 10 次请求。没有参考数据时等待实测。预测不会写入累计用量。
- **最近请求**显示主会话最近一次请求的输出量除以请求耗时，包含首字等待。工具返回结果会重置下一次请求的起点。短于 500 毫秒按 500 毫秒算，缺少起点、时间倒序或超过 15 分钟的请求仅统计用量。输出包含推理 Token，无需重复相加。
- **上一轮**保留主会话最近一次已完成的问答。平均速度为该轮输出量除以完整耗时，包含等待和工具执行。末次请求、首字延迟、耗时、缓存命中率和用量都属于这次问答。新问答进行中或取消时，上一轮保持不变。
- **整轮**显示当前会话从开始到现在的累计数据。用量与缓存包含已记录的进行中请求及关联子任务。问答次数、平均首字延迟、累计耗时和均速按主会话已完成的问答计算。均速等于有有效计时的问答总输出除以对应的总耗时，不计两次提问之间的空闲时间。
- **缓存命中率**等于对应范围内的缓存输入除以全部输入。**合计 Token** 等于输入加输出，缓存已包含在输入中。先按原始数值求和，再用 K（千）和 M（百万）缩写，最多保留两位小数。数据不足时显示 `—`。

测速算法参考 [Agent Speed 的测量规范](https://github.com/zoefix/agent-speed/blob/main/spec/METRICS.md) 第 3.3、4.2、6.2 和 6.3 节。所有预测样本限定在当前会话及其子任务内。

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

Speedbar 以只读方式打开 `.codex-global-state.sqlite` 和 `state_5.sqlite`，按当前账户的本地路由查找会话及子任务的日志路径。只读取 `CODEX_HOME`（默认为 `~/.codex`）下 `sessions` 和 `archived_sessions` 中未压缩的 `rollout-*.jsonl` 文件。原始记录可能含有隐私内容。扫描时原始字节会经过内存，插件仅提取时间、计数、事件类型、模型和去重标识，跳过聊天正文、工具参数和工具输出。插件不会写入用量历史，也不会向外部服务发送网络请求。

插件根据前台应用和窗口信息判断是否显示悬浮窗并选择默认屏幕，无需截屏或修改 Codex。手动拖动后，插件在系统用户配置目录下的 `Codex Speedbar/position.json` 中仅保存显示器标识和位置偏移。双击复位时删除该文件。Codex 通过 MCP 启动本地进程，插件不向模型提供工具或资源。

[校验值清单](SHA256SUMS.txt) 包含各平台的[原生程序](plugins/)。在同一版本的仓库根目录中，macOS 用户可运行 `shasum -a 256 -c SHA256SUMS.txt`。Windows 用户可运行 `Get-FileHash -Algorithm SHA256 .\plugins\*\bin\speedbar.exe`，对照清单检查结果。校验值可用于检查文件是否一致，无法证明发布者身份。

## 更新与卸载

更新时先刷新插件市场，再执行一次对应平台的安装命令。

```sh
codex plugin marketplace upgrade speedbar
```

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

开发者可在 macOS 上使用 Go 1.25 或更高版本及 Xcode 命令行工具，在仓库根目录执行以下命令。

```sh
go test -race .
./scripts/build.sh
```

[构建脚本](scripts/build.sh) 会替换插件市场中的 Mac 和 Windows 原生程序，并重新生成 `SHA256SUMS.txt`。不同的编译器和 SDK 版本可能影响校验值。
