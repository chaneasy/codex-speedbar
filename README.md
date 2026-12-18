# Codex Speedbar

**English** · [简体中文](README.zh-CN.md)

[Quick install](#quick-install) · [Step by step](#install-from-github) · [Metrics](#what-the-numbers-mean) · [Troubleshooting](#troubleshooting) · [Update or uninstall](#update-or-uninstall)

Codex Speedbar follows the selected local chat in Codex Desktop. Switch chats to see that conversation’s speed, cache hit rate and token totals. Hover to compare the last completed turn with the whole session.

## Quick install

Choose one method below. All install options follow the default branch (`main`) on GitHub. You’ll need Codex Desktop, a Codex CLI with the `plugin` command, and Git access to GitHub.

**Ask Codex to install it** by pasting this prompt into a local Codex chat.

```text
Install Codex Speedbar from the default branch (main) of chaneasy/codex-speedbar on GitHub. Detect my operating system and CPU architecture, install only the matching plugin, and verify that it is enabled and follows main.
```

**Or run one command** for your platform.

**macOS** (Apple silicon or Intel) · Terminal

```sh
codex plugin marketplace add chaneasy/codex-speedbar && codex plugin add codex-speedbar@speedbar
```

**Windows x64** · Command Prompt (CMD)

```bat
codex plugin marketplace add chaneasy/codex-speedbar && codex plugin add codex-speedbar-windows@speedbar
```

**Windows ARM64** · Command Prompt (CMD)

```bat
codex plugin marketplace add chaneasy/codex-speedbar && codex plugin add codex-speedbar-windows-arm64@speedbar
```

Open a new local chat in Codex Desktop and send a message to see the meter.

## Meter preview

**Version `0.4.0`** — While visible, the meter responds to log changes, coalesces bursts and rechecks the active thread and its children roughly every 500 ms. During estimation and live sampling, the three strokes rise and brighten in sequence. With reduced motion enabled, the three bars stay still and hover transitions are instant. The header tracks the current turn’s request average. Values with ≈ include an estimate. Once the turn ends, Avg matches Request avg. under Last turn. If unavailable, the meter falls back to the full turn average, then the latest request.

<p align="center">
  <img src="docs/images/speedbar-en.png" width="280" alt="Expanded Speedbar showing a live estimate of 52.3 tokens per second and a 94.2% cache hit rate">
  <br>
  <sub>Expanded macOS view with sample data · <a href="docs/images/speedbar-live.gif">Live icon animation</a> · <a href="docs/images/speedbar-trend.gif">Animated speed trend</a> · <a href="docs/ui/README.md">UI specification (Chinese)</a></sub>
</p>

## Install from GitHub

Skip these steps if you already used [Quick install](#quick-install). The repository includes native executables, so no separate download or build is needed.

**1. Add the plugin marketplace** in Terminal or PowerShell.

```sh
codex plugin marketplace add chaneasy/codex-speedbar
```

**2. Run one install command** for the computer running Codex Desktop.

| Platform | Command |
| --- | --- |
| macOS · Apple silicon or Intel | `codex plugin add codex-speedbar@speedbar` |
| Windows · x64 | `codex plugin add codex-speedbar-windows@speedbar` |
| Windows · ARM64 | `codex plugin add codex-speedbar-windows-arm64@speedbar` |

**3. Open a new local chat** and bring Codex Desktop to the foreground. Look in the upper-right corner of the display containing Codex. Send a text prompt and wait for the reply to finish. A dash (`—`) in the expanded view means that individual metric is unavailable.

> The GitHub install and MCP startup have been checked on Apple silicon. Intel Mac and Windows builds still need desktop testing. The macOS binary has an ad hoc signature. This release has no verified publisher certificate. Follow your system’s security policy if launch is blocked.

## Use the meter

| Action | Result |
| --- | --- |
| Click | Open the [details panel](#details-and-requests) after the system double-click interval. Press Esc or use the close button to dismiss it. |
| Hover | The meter opens upward in the lower half of the screen and downward in the upper half. It folds back when the pointer leaves. Compare timing, cache hit rate and token counts for the last completed turn and the entire session. |
| Open or save a file | The meter stays at the main window’s level and hides while a file dialog is detected. It returns when the dialog closes. |
| Move Codex | By default, the meter stays in the upper-right corner of the display containing the largest part of the Codex window. |
| Drag the meter | Drag the compact or expanded meter across displays. Release to save its position across restarts. If that display disconnects, the meter temporarily uses the default corner. |
| Double-click the meter | Clear the saved position and return to the upper-right corner of the display containing Codex. |
| Switch apps or minimize Codex | Hide the meter and pause sampling. On return, it catches up from available local records. |

### Details and requests

Click the meter to open a native window. Switching apps or minimizing Codex closes it.

- **Overview** plots settled main-thread request speeds. Cycle through 10 minutes, 30 minutes or all retained samples ending at the latest settlement. Select a point or a recent row to inspect it. Other time equals turn duration minus timed requests and may include waits, tools and missing timings.
- **Requests** combines the latest 100 settled requests across the main chat and its subagents, ten per page. Click a column heading to sort by time, speed, duration or total tokens. Click again to reverse. Cycle through models or group by task and turn. With at least five timed speeds in the filtered set, amber marks speeds below half its median. Select any row for exact counts. Missing values show as —.
- **Agents** shows cumulative usage by source. Select a source to see its retained requests. Request and task numbers are local to the current scan. Page with the wheel, arrow keys or footer buttons.

![Requests with a selected row in dark mode, sample data on macOS](docs/images/requests-en.png)

Choose **CSV** or **JSON** to save the filtered request list across pages. Other tabs export all retained requests. Times are Unix milliseconds and task 0 is the main chat. Files include model, timing and usage data. Message text, tool contents, file paths and original thread IDs are excluded.

### What the numbers mean

- **Speed trend** shows up to 24 seconds of the current turn’s header readings on hover. The dot marks the latest reading. The range shows the minimum and maximum, with ≈ if any sample was estimated. A steady speed draws a flat line. The plot freezes when the turn ends and clears on the next turn, a chat switch or when the meter hides. Samples stay in memory. Reduced motion keeps sample updates and disables scrolling and pulsing. On short screens the meter prioritizes the original statistics.
- **Est.** means no valid request in this turn has settled yet. From the main thread’s last ten valid requests lasting at least 500 ms, the meter uses those from the same model within ten minutes. The reference rate is total output divided by total time. With no reference it shows Measuring…
- **Live** tracks the main thread’s request average for this turn. It holds the measured value during tool execution. Subagents contribute only to session usage and cache totals. For a pending request with a reference, the meter divides (measured output + reference rate × estimated seconds) by (measured request seconds + estimated seconds). Estimated seconds are capped at the mean reference duration. The estimate is replaced when usage arrives and never enters usage or history.
- **Final request** divides output by the main chat’s request duration, including the first-token wait. A tool result, stream error or end-of-stream marker after output without new usage resets the start time. Unmarked retry delays can still count. Missing, nonpositive or over-15-minute intervals count only toward usage. Output includes reasoning once.
- **Request avg.** divides summed output by summed request time, including the first-token wait. Only positive outputs with positive measured durations up to 15 minutes count. Short requests count at their actual duration.
- **Final decode** estimates output per second from the first timed reasoning or message item to the end of the final assistant message. It uses only Codex’s local `item_completed` timestamps. Estimates carry `≈`. Windows under one second, tool calls, reasoning-only fragments and incomplete timing show `—`. **Avg. decode** divides summed output by summed time across usable windows. The counts show how many timed requests qualified, such as 12/42 for 12 usable windows out of 42 timed requests.
- **Last turn** keeps the last completed main-thread turn visible while a new turn runs or is canceled. Turn avg. divides that turn’s output by its full duration, including waiting and tools. Final request speed, first-token latency, duration, cache hit rate and tokens all refer to that same turn.
- **Session** includes recorded usage and cache hits from the whole local chat, including work in progress and linked subagents. Turn count, mean first-token latency, cumulative duration and average speed use completed main-thread turns. Speed divides total timed output by the corresponding total duration, excluding idle gaps between turns.
- **Cache hit rate** divides cached input by total input for requests with observed cache data. Partial coverage is labeled, and no usable input gives `—`. **Total tokens** adds input and output. Input already includes cached tokens. Counts use K (thousands) and M (millions) with up to two decimal places. Rounding happens after summing the exact counts. Missing metrics show `—`.

Local usage records give request totals without individual token arrival times. The initial estimate can differ substantially from the final rate. Request aggregation and decode timing draw on [OpenCodex](https://github.com/lidge-jun/opencodex). All usage and timing data come from Codex itself. No proxy is required.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| No meter | Run `codex plugin list --marketplace speedbar --json`. Check that the matching plugin is installed and enabled. Open a new local chat or restart Codex Desktop if the plugin list has not refreshed. |
| No thread | Select a local conversation. An empty chat or an unrecognized route has no data. The meter never falls back to global usage. |
| Measuring or waiting | Wait for a completed request to establish a baseline. If request timing is unavailable, the meter can still show the turn average. |
| Delay after switching | The desktop app needs time to save its last route. Multiple windows, temporary chats and special pages can leave that route pointing to a previous selection. |
| Partial usage or unavailable data | Use the same `CODEX_HOME` as the desktop app. Changes to internal schemas, missing logs, compressed files and individual records over 8 MiB can leave gaps. |
| The meter disappears after switching windows | Bring the intended window forward and close overlapping dialogs. The Windows build matches the foreground executable name. |

## Privacy and verification

Speedbar opens `.codex-global-state.sqlite` and `state_5.sqlite` read-only to resolve the current account’s local route and related log paths. It reads uncompressed `rollout-*.jsonl` files under `sessions` and `archived_sessions` in `CODEX_HOME` (default `~/.codex`). Raw records can contain private text. They pass through memory while the reader extracts timing, counts, event types, models and identifiers for deduplication. It skips message text, tool arguments and tool results. The meter saves usage data only when you explicitly export it. It makes no external network requests.

The plugin uses foreground app and window information to decide when to show the meter and which display to use by default. After a drag, it saves only a display identifier and position offsets in `Codex Speedbar/position.json` under the user configuration directory. Double-clicking the meter deletes this file. It does not capture screen pixels or modify Codex. Codex starts the local process through MCP. The process exposes no model tools or resources.

The [checksum list](SHA256SUMS.txt) covers the [native executables](plugins/). In a checkout of the same revision, run `shasum -a 256 -c SHA256SUMS.txt` on macOS or compare `Get-FileHash -Algorithm SHA256 .\plugins\*\bin\speedbar.exe` with the list on Windows. Matching hashes confirm file integrity. They do not establish who built the files.

## Update or uninstall

Codex checks for Git marketplace updates in the background at startup. Since Speedbar follows `main`, you may receive changes before the next tagged release. To check for updates manually, run this command, then open a new local chat.

```sh
codex plugin marketplace upgrade speedbar
```

If you previously installed from a version tag, remove the plugin and marketplace using the commands below, then run [Quick install](#quick-install) once to switch to `main`.

To uninstall, run **one** matching command and then remove the marketplace if you no longer use it.

| Platform | Command |
| --- | --- |
| macOS | `codex plugin remove codex-speedbar@speedbar` |
| Windows x64 | `codex plugin remove codex-speedbar-windows@speedbar` |
| Windows ARM64 | `codex plugin remove codex-speedbar-windows-arm64@speedbar` |

```sh
codex plugin marketplace remove speedbar
```

## Build from source

The Rust core drives AppKit on macOS and Win32/GDI on Windows. See the [architecture and build notes](docs/architecture.md) and [Go vs Rust benchmarks](docs/performance-rust.md) (Chinese). On macOS with Rust and the Xcode Command Line Tools installed, run the following commands.

```sh
cargo test --locked
cargo build --release --locked
```

The [packaging script](scripts/build.sh) also needs Python 3, LLVM-MinGW and the corresponding Rust targets. It updates all three plugin executables, third-party notices and `SHA256SUMS.txt`. The [benchmark suite](scripts/compare.sh) uses archived measurements and runs without Go.
