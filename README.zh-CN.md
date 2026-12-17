# Codex Speedbar

[English](README.md) · **简体中文**

Codex Speedbar 是一个跟随 Codex 桌面窗口的悬浮速度计。平时显示速度和输入缓存命中率。鼠标悬停后，可以对比生成速度和整轮均速，查看首字延迟、本轮耗时和本机多个聊天的累计用量。

**预览版 · `0.1.0-preview.4`**　悬浮窗可见时每 3 秒检查一次本地记录。优先显示**生成**速度，缺少可靠的生成计时时改用**整轮**均速。两者都无法计算时显示**等待测速**。两种读数都在相应的回复或轮次完成后更新。

<p align="center">
  <img src="docs/images/speedbar-zh-CN.png" width="258" alt="悬浮窗显示整轮均速 10.5 tok/s、首字延迟 2.15 秒、本轮耗时 20 秒和缓存命中率 94.2%">
  <br>
  <sub>macOS 悬停展开效果，使用模拟数据</sub>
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

**第三步，在 Codex 桌面版新开一个本地聊天。** 将聊天窗口切到前台，在窗口右上方找到悬浮窗。发送一条纯文字消息，等待回复结束。展开后，某项显示 `—` 表示这项指标暂时无法计算。

> Apple 芯片 Mac 已验证 GitHub 安装和 MCP 服务启动。Intel Mac 和 Windows 仍需桌面实机验证。macOS 程序采用临时签名（ad hoc），预览版尚无经过验证的发布者证书。如果系统阻止启动，请遵循系统的安全策略。

## 使用悬浮窗

| 操作 | 效果 |
| --- | --- |
| 鼠标悬停 | 上半部分对比两种速度、首字延迟和本轮耗时，下半部分显示累计用量。 |
| 拖动 | 在当前窗口内调整悬浮窗的位置。 |
| 双击 | 恢复默认位置。 |
| 切换应用或最小化 Codex | 隐藏悬浮窗并暂停采样。返回后，根据仍可读取的本地记录补算用量。 |

### 读懂统计数字

- **生成**表示最近一次文字回复的估算生成速度。推理 token 只算一次，工具执行时间不计入。例如，生成 100 个输出 token 用了 2 秒，读数为 `≈50.0 tok/s`。
- **整轮**等于本轮输出总量除以整轮耗时，包含首次等待和工具执行时间。例如，一轮对话输出 210 个 token，共用 20 秒，读数为 `10.5 tok/s`。优先采用日志中的本轮输出总量。如果缺少总量，只有完整观察到这一轮时才将各次回复去重后相加。插件在对话中途启动时，仍可使用完整的整轮计数测速，启动前的用量不计入下方累计值。
- **首字延迟**和**本轮耗时**来自 Codex 对同一轮的计时记录。首字延迟已经包含在本轮耗时内，插件不会简单地用两者相减来推算生成速度。
- **缓存**等于累计命中的缓存输入量除以累计输入量。输入量越大的请求，对结果的影响越大。数据不足时显示 `—`。
- **合计 Token** 等于输入量加输出量，缓存部分已计入输入量。插件汇总可识别的本机桌面聊天和子任务，每个响应 ID 只计一次。即使一条回复无法测速，只要用量数据有效，也可以计入合计。

悬浮窗跟随当前窗口，**统计范围覆盖本机多个聊天**。另一个聊天刚刚完成的回复也可能成为最新的速度样本。切换窗口不会清零，负责显示的进程重新启动时会重新累计。如果某次回复在启动前就已开始，无法拆分的用量会被跳过。

## 常见问题

| 现象 | 排查方法 |
| --- | --- |
| 没有看到悬浮窗 | 运行 `codex plugin list --marketplace speedbar --json`，确认对应平台的插件已安装并启用。如果客户端还没刷新插件列表，可以新开本地聊天或重启 Codex 桌面版。 |
| 等待测速 | 悬停查看采样时间。等悬浮窗出现后，再发一条只需要文字回答的消息并等待回复结束。缺少有效计时时，可能只有用量更新。 |
| 为什么显示「整轮」 | 推理或正文的起止时间落在同一毫秒、记录不完整或涉及工具调用时，插件会尝试用整轮耗时测速。较大的读数会缩写，例如 `1.2k` 表示每秒 1,200 个 token。 |
| 提示部分用量不可用或数据暂不可用 | 确认插件和桌面版使用同一个本地 `CODEX_HOME`。旧版日志、压缩文件或超过 8 MiB 的单条记录都可能导致漏计。 |
| 悬浮窗跟错窗口 | 将目标聊天切到前台，关闭重叠的对话框。Windows 版根据前台程序的可执行文件名识别目标窗口。 |

## 隐私与校验

Speedbar 只读扫描 `CODEX_HOME`（默认为 `~/.codex`）下 `sessions` 和 `archived_sessions` 中未压缩的 `rollout-*.jsonl` 文件。原始记录可能含有隐私内容。扫描时原始字节会经过内存，插件仅提取时间、计数、事件类型和去重标识，跳过聊天正文、工具参数和工具输出。插件不会写入用量历史，也不会向外部服务发送网络请求。

悬浮窗通过前台应用标识和窗口位置、大小来定位，无需截屏或修改 Codex。Codex 通过 MCP 启动本地进程，插件不向模型提供工具或资源。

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
