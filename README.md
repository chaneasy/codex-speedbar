# Codex Speedbar

**English** · [简体中文](README.zh-CN.md)

[Install](#install-from-github) · [Metrics](#what-the-numbers-mean) · [Troubleshooting](#troubleshooting) · [Update or uninstall](#update-or-uninstall)

Codex Speedbar follows the selected local chat in Codex Desktop. Switch chats to see that conversation’s speed, cache hit rate and token totals. Hover to compare the last completed turn with the whole session.

**Stable · `0.2.0`** — While visible, the meter checks for new records roughly every 500 ms. While live, the three strokes rise and brighten in sequence. With reduced motion enabled, the three bars stay still and hover transitions are instant. A live rate with `≈` includes an estimate. After the live window ends, the meter shows the last completed turn’s average speed, including waits and tools. It falls back to the last request speed when the turn average is unavailable.

<p align="center">
  <img src="docs/images/speedbar-en.png" width="280" alt="Expanded Speedbar showing a live estimate of 52.3 tokens per second and a 94.2% cache hit rate">
  <br>
  <sub>Expanded macOS view with sample data · <a href="docs/images/speedbar-live.gif">Live icon animation</a> · <a href="docs/ui/README.md">UI specification (Chinese)</a></sub>
</p>

## Install from GitHub

You need Codex Desktop, a Codex CLI with the `plugin` command, and Git access to GitHub. Speedbar includes native executables. You can skip npm, language runtimes, ZIP downloads and local builds.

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
| Hover | The meter opens upward in the lower half of the screen and downward in the upper half. It folds back when the pointer leaves. Compare timing, cache hit rate and token counts for the last completed turn and the entire session. |
| Open or save a file | The meter stays at the main window’s level and hides while a file dialog is detected. It returns when the dialog closes. |
| Move Codex | By default, the meter stays in the upper-right corner of the display containing the largest part of the Codex window. |
| Drag the meter | Drag the compact or expanded meter across displays. Release to save its position across restarts. If that display disconnects, the meter temporarily uses the default corner. |
| Double-click the meter | Clear the saved position and return to the upper-right corner of the display containing Codex. |
| Switch apps or minimize Codex | Hide the meter and pause sampling. On return, it catches up from available local records. |

### What the numbers mean

- **Live** averages the last three seconds. Each completed request contributes output in proportion to its overlap with that window. Parallel subagent rates add up. During generation the estimate uses the last three measured requests from that agent within ten minutes, dividing total output by total time. Without those samples it uses up to ten requests from the past 30 minutes in this chat, preferring the same model. With no samples it waits. Estimates never change token totals.
- **Final request** divides output by the main chat’s request duration, including the first-token wait. A tool result, stream error or end-of-stream marker after output without new usage resets the start time. Unmarked retry delays can still count. Durations under 500 ms use a 500 ms minimum. Missing, reversed or over-15-minute intervals count only toward usage. Output includes reasoning once.
- **Request avg.** divides summed output by summed request time, including the first-token wait. Only positive outputs with positive measured durations up to 15 minutes count. The 500 ms floor applies only to live and individual request readings.
- **Final decode** estimates output per second from the first timed reasoning or message item to the end of the final assistant message. It uses only Codex’s local `item_completed` timestamps. Estimates carry `≈`. Windows under one second, tool calls, reasoning-only fragments and incomplete timing show `—`. **Avg. decode** divides summed output by summed time across usable windows. The counts show how many timed requests qualified, such as 12/42 for 12 usable windows out of 42 timed requests.
- **Last turn** keeps the last completed main-thread turn visible while a new turn runs or is canceled. Turn avg. divides that turn’s output by its full duration, including waiting and tools. Final request speed, first-token latency, duration, cache hit rate and tokens all refer to that same turn.
- **Session** includes recorded usage and cache hits from the whole local chat, including work in progress and linked subagents. Turn count, mean first-token latency, cumulative duration and average speed use completed main-thread turns. Speed divides total timed output by the corresponding total duration, excluding idle gaps between turns.
- **Cache hit rate** divides cached input by total input for requests with observed cache data. Partial coverage is labeled, and no usable input gives `—`. **Total tokens** adds input and output. Input already includes cached tokens. Counts use K (thousands) and M (millions) with up to two decimal places. Rounding happens after summing the exact counts. Missing metrics show `—`.

Live rates follow sections 3.3, 4.2, 6.2 and 6.3 of the [Agent Speed measurement specification](https://github.com/zoefix/agent-speed/blob/main/spec/METRICS.md). All reference samples stay within this chat and its subagents. Request aggregation and decode timing draw on [OpenCodex](https://github.com/lidge-jun/opencodex). All usage and timing data come from Codex itself. No proxy is required.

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

Speedbar opens `.codex-global-state.sqlite` and `state_5.sqlite` read-only to resolve the current account’s local route and related log paths. It reads uncompressed `rollout-*.jsonl` files under `sessions` and `archived_sessions` in `CODEX_HOME` (default `~/.codex`). Raw records can contain private text. They pass through memory while the reader extracts timing, counts, event types, models and identifiers for deduplication. It skips message text, tool arguments and tool results. The meter writes no usage history and makes no external network requests.

The plugin uses foreground app and window information to decide when to show the meter and which display to use by default. After a drag, it saves only a display identifier and position offsets in `Codex Speedbar/position.json` under the user configuration directory. Double-clicking the meter deletes this file. It does not capture screen pixels or modify Codex. Codex starts the local process through MCP. The process exposes no model tools or resources.

The [checksum list](SHA256SUMS.txt) covers the [native executables](plugins/). In a checkout of the same revision, run `shasum -a 256 -c SHA256SUMS.txt` on macOS or compare `Get-FileHash -Algorithm SHA256 .\plugins\*\bin\speedbar.exe` with the list on Windows. Matching hashes confirm file integrity. They do not establish who built the files.

## Update or uninstall

To refresh the marketplace, run the following command and repeat the install command for your platform.

```sh
codex plugin marketplace upgrade speedbar
```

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

For development on macOS, use Go 1.25 or later and the Xcode Command Line Tools. Run these commands at the repository root.

```sh
go test -race .
./scripts/build.sh
```

The [build script](scripts/build.sh) replaces the Mac and Windows binaries in the marketplace and regenerates `SHA256SUMS.txt`. Compiler and SDK versions can affect the resulting hashes.
