# Codex Speedbar

A small floating meter that follows the active Codex Desktop window. Hover to see usage across local chats. Drag the meter to move it or double-click to reset its position.

**Preview 0.1.0-preview.2** · The speed is an estimate for the latest completed response. The overlay checks for new samples every three seconds while visible. Switching apps or minimizing Codex hides it and pauses polling.

[中文安装说明](#中文安装说明)

## Install from GitHub

Add this repository as a plugin marketplace, then install **one** plugin matching the OS and CPU of the desktop machine. While this change is in draft, use the preview branch explicitly.

```sh
codex plugin marketplace add chaneasy/codex-speedbar --ref feat/speedbar-preview
```

| Desktop platform | Install command |
| --- | --- |
| macOS, Apple silicon or Intel | `codex plugin add codex-speedbar@speedbar` |
| Windows x64 | `codex plugin add codex-speedbar-windows@speedbar` |
| Windows ARM64 | `codex plugin add codex-speedbar-windows-arm64@speedbar` |

Open a local chat with Codex Desktop. The overlay starts when Codex initializes the plugin’s local MCP server. An existing chat may need a new session or an app restart to pick up newly enabled plugins. This preview has no sidebar, menu-bar app, login item or web server. It needs no separately installed language runtime, archive extraction, compilation or API key. Installation requires Git access and Codex plugin support.

### Reading the meter

- **Last** shows the latest eligible local response’s estimated average output in tokens per second. Hover for its completion time. A dash means no reliable sample yet. The plugin cannot measure live token streaming.
- **Cache** divides cached input by total input across the measured responses. The breakdown shows input, output and total usage since the overlay began sampling. Reasoning and cached tokens count once.
- All desktop chats with identifiable desktop origin and their recognized subagents contribute usage. A response ID is counted once. The speed is for one completion, never the sum of older response speeds. Changing windows moves the meter without resetting its counters.
- Sampling pauses while hidden. On return, available increments are read from local logs. A response crossing the start of measurement is skipped if its contribution cannot be separated. Totals reset when the active meter process exits or changes.

### Local data

The native executable reads the local desktop session records in `CODEX_HOME` (default `~/.codex`). Raw JSONL bytes can include private text. Only allowlisted event fields needed for timing, counters, phase and deduplication are decoded. Text, tool arguments and tool output are skipped. No usage history is written. The plugin does not contact a remote service or expose tools, resources or chat data to the model.

The meter uses foreground process identity and window geometry. It does not capture screen pixels, modify Codex, request accessibility control or open a debugging port. One process owns the visible meter. Additional connections wait for ownership. Window selection is approximate when multiple desktop windows or dialogs overlap. On Windows, foreground matching uses the desktop executable name.

### Limitations

The reader expects uncompressed `rollout-*.jsonl` logs with desktop metadata, per-response `token_usage_record` IDs and matched timed items. It excludes ambiguous, incomplete and tool-call timing. Usage may be incomplete for older formats, compressed sessions or records over 8 MiB. The preview uses local item timings including reasoning. It cannot recover exact server-side decode time. The Windows executables are cross-compiled and await desktop verification.

### Verify or rebuild

This branch includes native executables in `plugins/*/bin` so users can install directly. The Mac executable is ad-hoc signed. These preview binaries lack publisher certification. Use your OS trust policy. To verify a checkout against its file list, run `shasum -a 256 -c SHA256SUMS.txt` on macOS or compare `Get-FileHash` results on Windows. Checksums confirm file consistency, not publisher identity.

Developers can rebuild on macOS with Go 1.25 and Xcode command line tools. Run `go test -race .` and `./scripts/build.sh` from the repository root. The script writes directly into the marketplace, updates the checksums and creates no archives. Local builds can differ across compiler and SDK versions. There is no CI workflow.

### Remove

Remove the installed plugin in Codex, then remove the marketplace. For macOS the commands are below. On Windows substitute the plugin ID from the table.

```sh
codex plugin remove codex-speedbar@speedbar
codex plugin marketplace remove speedbar
```

## 中文安装说明

Codex Speedbar 是跟随 Codex 桌面窗口的悬浮速度计。直接从 GitHub 安装，免下载 ZIP、免编译、免装运行环境。当前预览版在功能分支上，请先添加插件市场。

```sh
codex plugin marketplace add chaneasy/codex-speedbar --ref feat/speedbar-preview
```

再按系统选择一条安装命令。

| 平台 | 命令 |
| --- | --- |
| Mac（Apple 芯片和 Intel） | `codex plugin add codex-speedbar@speedbar` |
| Windows x64 | `codex plugin add codex-speedbar-windows@speedbar` |
| Windows ARM64 | `codex plugin add codex-speedbar-windows-arm64@speedbar` |

打开本地聊天，Codex 初始化插件的 MCP 服务后，悬浮窗会跟随前台窗口。切换应用或最小化后自动隐藏。旧会话没有加载新插件时，可新开聊天或稍后重启客户端。

- **正常显示**　上次可计时回复的估算均速和缓存命中率。每 3 秒检查新数据，只在回复完成后更新速度。
- **悬停**　查看最近采样时间、输入、输出和总用量。用量汇总本机多个项目、聊天和可识别的子任务，按响应去重。
- **拖动和双击**　拖动调整位置，双击恢复初始位置。位置与用量只保留在内存中。
- **隐私**　仅在本机只读扫描日志。原始字节经过内存，跳过聊天正文与工具内容，不上传、不写入统计历史。插件只获取前台应用标识和窗口几何信息来定位，不截屏。

预览版本包含可校验的原生程序，尚无发行者证书。Windows 版本已交叉编译，仍需在桌面环境验证。
