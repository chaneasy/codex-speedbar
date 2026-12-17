# Codex Speedbar

A local sidebar panel for Codex Desktop on macOS and Windows. See the estimated output speed of the latest timed response, token totals across desktop chats, and the fraction of input served from cache.

**Preview · updates after completion.** The panel checks for new measurements every three seconds while visible. The current adapter receives completed usage records. The timestamp identifies the most recent measured response. The panel does not present this as live throughput.

[中文说明](#中文说明) · [How the numbers work](#measurements) · [Build and test](#development)

## Try a preview bundle

Use the ZIP for your computer. Each package contains one native executable, a sidebar embedded in that executable, and an installable local marketplace. No separate app, Node.js, Python, API key or system service is required to use it.

| Computer | Filename ending |
| --- | --- |
| Apple Silicon | `macos-arm64.zip` |
| Intel Mac | `macos-amd64.zip` |
| Windows x64 | `windows-amd64.zip` |
| Windows on Arm | `windows-arm64.zip` |

1. Check the archive against `SHA256SUMS.txt`. Extract it into a permanent location. The extracted `codex-speedbar` directory contains `.agents/plugins/marketplace.json`. Keep hidden files intact.
2. In Codex, add that directory as a local plugin marketplace and enable **Codex Speedbar**. Alternatively, from that directory, run the two commands below with an existing Codex CLI.
3. In a desktop chat, open the side panel’s **+** menu and choose **Codex Speedbar**. It needs a host that supports MCP Apps thread entrypoints. The first reading needs a new, complete, timed response after the panel connects.

```sh
codex plugin marketplace add .
codex plugin add codex-speedbar@speedbar-local
```

The source checkout alone is not an installable marketplace. The preview binaries have no publisher certificate or notarization. Follow your system’s trust policy. If the host has not refreshed its plugin list, open a new chat or restart it when convenient.

To uninstall, remove the plugin and its local marketplace in Codex, or run these commands.

```sh
codex plugin remove codex-speedbar@speedbar-local
codex plugin marketplace remove speedbar-local
```

## Measurements

- **Speed** uses the most recent eligible text response in any local desktop chat. Output tokens, including reasoning once, are divided by the measured interval from the first matching reasoning or message item to the final message completion. This is a client-side estimate. It excludes tool calls and rejects incomplete, ambiguous or unmatched timing. A timestamp identifies the last valid sample. A dash means there is no trustworthy reading yet.
- **Usage** adds each distinct response ID once across desktop projects and identifiable subagents. It counts input plus output. Cached input is already part of input. A response can count toward usage even if it has no eligible speed sample.
- **Cache hit rate** is total cached input divided by total input across counted responses. Zero input or missing cache data yields a dash.
- **Scope** begins at each panel’s first successful connection. Responses crossing that boundary are skipped if they cannot be split. Hiding the panel pauses requests. Showing it again reads available increments. Closing it discards that panel’s state. A server restart, a destroyed view, or an inactive session evicted after 24 hours starts a new baseline.

## Data boundaries

The local stdio process reads supported, uncompressed `rollout-*.jsonl` files below `sessions` and `archived_sessions` in `CODEX_HOME` (default `~/.codex`). These files can contain private content. Raw lines pass through memory. The decoder skips message text, instructions, commands and results. The view receives aggregate numbers, timestamps and status flags only. No statistics are persisted, and the plugin has no HTTP listener, analytics, model calls, or external requests.

This preview depends on desktop source markers, `token_usage_record` with response IDs, and item timing in local logs. Cloud sessions, CLI/IDE sessions and unsupported log formats are outside the measured scope. A damaged record, an unsupported compressed file or a record larger than 8 MiB can leave totals incomplete. A completed response can still have no usable timing. Use these estimates for local monitoring only.

## Development

Use Go 1.25 or later. Node.js 22 and a Codex CLI are needed only for the developer integration tests. The plugin itself uses the Go standard library and embedded HTML.

```sh
go vet ./...
go test -count=1 ./...
node --test scripts/panel.test.mjs
go run ./cmd/bundle
```

The build writes four ZIPs and `SHA256SUMS.txt` to `dist/`. Each archive includes a checksum for its executable. To compare builds, use the same Go toolchain, target, default architecture settings and source revision. The builder disables cgo and omits local paths and VCS information.

After extracting the matching archive, run `node scripts/host.mjs /path/to/codex-speedbar`. The test uses a temporary Codex home, installs the bundle there and exercises the real App Server with synthetic session files. CI runs that test on macOS and Windows. It cannot confirm the desktop host’s visible tab, OS trust prompts, or the accuracy of measurements on each desktop version.

## 中文说明

Codex Speedbar 在 Codex 桌面版的会话侧栏中显示**最近一次可计时回复的估算均速**，并汇总本机不同项目、窗口及可识别子任务的输入、输出、合计用量和缓存命中率。

此预览版**仅在回复完成后更新读数**。面板可见时每 3 秒检查一次。没有可靠计时就显示「—」，不推算实时速度，也不显示未经验证的活跃任务数量。点击右上角的信息图标可查看统计说明。

### 安装与使用

1. 选择对应系统和芯片的压缩包，核对 SHA-256 后解压到长期保留的目录。安装包已附带本地程序，无需另装运行环境或填写 API Key。
2. 在 Codex 的插件管理中，将解压出的 `codex-speedbar` 目录添加为本地插件市场，安装并启用 **Codex Speedbar**。如果使用 Codex CLI，可在这个目录里执行上方的两条安装命令。
3. 打开桌面会话，在侧栏的 **+** 菜单中选择 **Codex Speedbar**。首次统计从面板连接时开始。客户端需要支持 MCP Apps 会话入口。

每个面板单独累计。隐藏时暂停，恢复后补算可核对的增量，关闭后清零。无法拆分的跨界回复会被排除。缓存命中率采用累计缓存输入除以累计输入，推理和缓存均不重复计数。

插件只读扫描本机日志。原始记录经过内存，跳过正文和工具内容，统计数据不落盘、不外发。旧格式、压缩记录或不完整计时可能导致漏计。预览包尚无发行者证书，桌面端实际显示及不同版本兼容性仍需验证。
