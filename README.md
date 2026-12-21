# Codex Speedbar

**English** · [简体中文](README.zh-CN.md)

Codex Speedbar shows live speed, cache hit rate and token usage for local Codex chats on macOS and Windows across Codex Desktop, Codex CLI and VS Code.

| Client | Display | Session selection |
| --- | --- | --- |
| [Codex Desktop](#codex-desktop) | Floating meter | All desktop windows share the last selected local chat |
| [Codex CLI](#codex-cli) | Terminal footer | The displayed thread in each terminal, including integrated terminals in VS Code |
| [Codex extension for VS Code](#vs-code) | Editor status bar | The active Codex editor tab with a local thread ID in the focused window |

**Upgrading from 0.5.0?** [Update the plugin](#update-or-uninstall), then select Speedbar in `/statusline` for the CLI. VS Code chat tabs use a separate [VSIX extension](vscode/codex-speedbar.vsix) that works independently.

## Desktop preview

### Dynamic demo

<p align="center">
  <img src="docs/images/speedbar-demo-en.gif" width="280" alt="Codex Speedbar demo with mock data">
  <br>
  <sub>macOS sample data · <a href="docs/images/compact-en.png">Compact header</a> · <a href="docs/images/speedbar-live-en.gif">Live icon</a> · <a href="docs/images/speedbar-trend-en.gif">24-second trend at 5× speed</a> · <a href="docs/ui/README.md">UI specification (Chinese)</a></sub>
</p>

### Static preview

<p align="center">
  <img src="docs/images/overview-en.png" width="280" alt="Overview · Last turn and current session">
  <img src="docs/images/history-en.png" width="280" alt="History · Request speed over time">
  <img src="docs/images/requests-en.png" width="280" alt="Requests · Recent requests">
  <img src="docs/images/tasks-en.png" width="280" alt="Agents · Token share by source">
</p>

## What it shows

- **Overview** compares the last completed turn with the current session side by side, with hoverable `ⓘ` hints for timing, decode and cache metrics.
- **History** plots settled main-thread request speed over 10 minutes, 30 minutes or the full retained window, with point hover tooltips and click-through to request details.
- **Requests** scrolls smoothly through the latest 100 settled requests across the main chat and subagents, supports sorting by time, speed, duration or tokens, and opens full per-request token breakdowns.
- **Agents** compares cumulative usage by source with token share bars and filters Requests to a selected source.

The compact header always displays the current mode, speed, an inline 24-second live speed trend, cache hit rate, local chat name and chat ID. Hover over the meter to expand it; move the pointer away to fold it back. History, Requests and Agents support **CSV** and **JSON** export.

## Install the Desktop and CLI plugin

Use a Codex CLI that supports `plugin`. Only the floating meter requires Codex Desktop. Installing from GitHub also requires Git access to GitHub. For VS Code chat tabs alone, skip to the [companion extension](#vs-code).

### Ask Codex to install

Paste this into a local Codex chat.

~~~text
Install Codex Speedbar from the main branch of chaneasy/codex-speedbar on GitHub. Detect my operating system and CPU architecture, install only the matching plugin, and verify its source, version and enabled status.
~~~

### Install from a terminal

**1. Choose one marketplace source.**

To install from the `main` branch on GitHub, run the following command.

~~~sh
codex plugin marketplace add chaneasy/codex-speedbar
~~~

To use the plugin files in a local checkout, skip the GitHub command and run this from the repository root.

~~~sh
codex plugin marketplace add .
~~~

**2. Run only the command for your platform.**

**macOS** (Apple silicon or Intel)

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

**3. Verify the installation.**

~~~sh
codex plugin list --marketplace speedbar --json
~~~

Check `marketplaceSource` and `version`, then confirm that `installed` and `enabled` are both `true`.

## Codex CLI

With Speedbar 0.7.0 or later, open a fresh interactive CLI session. Run `/statusline` and select **Choose a status line provider → Codex Speedbar**. If the picker is missing, check that your CLI supports custom status line providers. Select **Default status line** to restore the original display.

Each terminal follows its own displayed thread, even when multiple terminals share a working directory. While a new chat is waiting for its first local log, the footer shows any usage supplied by the CLI. Measured speed becomes available after a timed request completes.

## VS Code

1. Install the OpenAI Codex extension. Download the [Codex Speedbar extension](vscode/codex-speedbar.vsix), run **Extensions: Install from VSIX...** in the Command Palette and select the file.
2. Open an existing local Codex chat in an editor tab, or run **Codex Speedbar: Open Local Chat by ID** and paste the full thread ID.
3. Switch windows or tabs to follow the active chat editor. Hover over the status bar item to check the thread ID, input and output tokens, request count and timing. The meter hides when the window loses focus or you switch to a regular file.

Sidebar-only chats and new tabs without an ID cannot be tracked automatically. To follow a sidebar chat, use the command above to open it in an editor tab. Remote workspaces and WSL are unsupported. The extension reads local records from `CODEX_HOME`, which defaults to `~/.codex`.

## Codex Desktop

Open a new local chat and send a message. Keep the chat in the foreground to see the meter near the upper-right corner of the screen.

- Hover over the meter to expand it; it opens upward near the bottom of the screen and downward near the top.
- Click a tab to switch views, or scroll through Requests and Agents with a trackpad or mouse wheel.
- Click a history point, request row or source to inspect details, or export retained requests as **CSV** or **JSON**.
- Drag the header across displays to save a custom position; double-click the header to restore the default corner.

The meter reads local Codex records directly and does not use a proxy. Request aggregation and decode timing draw on [OpenCodex](https://github.com/lidge-jun/opencodex).

## Privacy and verification

Speedbar opens `.codex-global-state.sqlite` and `state_5.sqlite` read-only to resolve verified local chat IDs, chat names and rollout log paths. It reads uncompressed `rollout-*.jsonl` files under `sessions` and `archived_sessions` in `CODEX_HOME` (default `~/.codex`), extracting only timing, token counts, event types, model slugs and deduplication IDs while skipping message text, tool arguments and tool results. Chat names and IDs are shown only in the local desktop window and never returned over the CLI statusline resource or the VS Code pipe. Speedbar saves usage files only when you explicitly export them and makes no external network requests.

The [checksum list](SHA256SUMS.txt) covers the [native executables](plugins/). In a checkout of the same revision, run `shasum -a 256 -c SHA256SUMS.txt` on macOS or compare `Get-FileHash -Algorithm SHA256 .\plugins\*\bin\speedbar.exe` with the list on Windows. Matching hashes confirm file integrity. They do not establish who built the files.

## Update or uninstall

### VS Code companion extension

Install the new [VSIX](vscode/codex-speedbar.vsix) to update. To uninstall, search for `@id:speedbar.codex-speedbar` in the Extensions panel and select **Uninstall**. This leaves the Desktop and CLI plugin in place.

### Desktop and CLI plugin

For a GitHub installation, refresh the marketplace with the following command.

~~~sh
codex plugin marketplace upgrade speedbar
~~~

For a local installation, update the plugin files in your checkout. For either source, rerun the [installation command for your platform](#install-from-a-terminal) and start a new CLI session or local desktop chat. Verify the version and enabled status with `codex plugin list --marketplace speedbar --json`.

To uninstall, remove the plugin and then its marketplace. This example is for macOS.

~~~sh
codex plugin remove codex-speedbar@speedbar
codex plugin marketplace remove speedbar
~~~

For Windows, replace the plugin name with `codex-speedbar-windows` or `codex-speedbar-windows-arm64`.

## Build from source

The Rust core drives AppKit on macOS, Win32/GDI on Windows, the Codex CLI MCP statusline resource and the VS Code status bar pipe. See the [architecture and build notes](docs/architecture.md), [UI specification](docs/ui/README.md) and [Go vs Rust benchmarks](docs/performance-rust.md) (Chinese). On macOS with Rust, Node.js and the Xcode Command Line Tools installed, run the following commands.

~~~sh
cargo test --locked
node --test tests/vscode.mjs
cargo build --release --locked
~~~

The [packaging script](scripts/build.sh) also needs Python 3, LLVM-MinGW and the corresponding Rust targets to update all three plugin executables, third-party notices and `SHA256SUMS.txt`. Run [scripts/package-vscode.sh](scripts/package-vscode.sh) with `vsce` to rebuild `vscode/codex-speedbar.vsix`, or [scripts/render-previews.sh](scripts/render-previews.sh) with FFmpeg on macOS to regenerate the preview images.
