# Codex Speedbar

**English** · [简体中文](README.zh-CN.md)

Codex Speedbar adds a floating meter to the active Codex Desktop window. Check response speed and cache hits at a glance. Hover to compare generation speed with the full turn average, see time to first token, and review token totals across local chats.

**Preview · `0.1.0-preview.4`** — Speedbar checks local records every three seconds while visible. It prefers **Gen**, falls back to **Turn** when generation timing is unavailable, and shows **Waiting** if neither rate can be calculated. Both rates describe completed work.

<p align="center">
  <img src="docs/images/speedbar-en.png" width="258" alt="Expanded Speedbar showing an estimated 48.6 tokens per second and a 94.2% cache hit rate">
  <br>
  <sub>Expanded macOS view with sample data</sub>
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

**3. Open a new local chat** and bring Codex Desktop to the foreground. Look near the upper-right corner of the window. Send a text prompt and wait for the reply to finish. A dash (`—`) in the expanded view means that individual metric is unavailable.

> The GitHub install and MCP startup have been checked on Apple silicon. Intel Mac and Windows builds still need desktop testing. The macOS binary has an ad hoc signature. The preview has no verified publisher certificate. Follow your system’s security policy if launch is blocked.

## Use the meter

| Action | Result |
| --- | --- |
| Hover | Compare both rates, first-token latency and turn duration above the cumulative token totals. |
| Drag | Move the meter within the active window. |
| Double-click | Restore the default position. |
| Switch apps or minimize Codex | Hide the meter and pause sampling. On return, it catches up from available local records. |

### What the numbers mean

- **Gen** estimates the most recent text response’s output per second of generation, including reasoning once. It excludes tool time. For example, 100 tokens in two seconds gives `≈50.0 tok/s`.
- **Turn** divides output tokens for the entire turn by its full duration, including initial waiting and tool execution. For example, 210 tokens over 20 seconds gives `10.5 tok/s`. Speedbar uses the logged turn total or, when the complete turn was observed, sums distinct responses. A turn that spans startup may have a reported speed even if its earlier usage is excluded from the counters below.
- **Time to first token** and **Turn duration** use the timestamps reported by Codex for that same turn. The first-token delay is already included in the duration. It is never subtracted to estimate generation speed.
- **Cache** is the total cached input divided by total input. Larger requests have proportionally more weight. The meter shows `—` when the ratio is unknown.
- **Total tokens** equals input plus output. Cached tokens are already included in input. Usage counts each response ID once across recognized desktop chats and subagents, even when no speed can be calculated.

The window determines **where** the meter appears. Another chat can supply the latest sample. Switching windows keeps the totals. A new meter process starts a new count and skips usage it cannot separate from activity before startup.

## Troubleshooting

| Symptom | What to check |
| --- | --- |
| No meter | Run `codex plugin list --marketplace speedbar --json`. Check that the matching plugin is installed and enabled. Open a new local chat or restart Codex Desktop if the plugin list has not refreshed. |
| Waiting | Hover to check the sample time. Try a new text-only reply and wait for completion. Missing timing data can leave the rates blank while usage still updates. |
| Turn appears instead of Gen | Zero-duration items, incomplete timestamps or tool calls can prevent a generation estimate. The meter then uses the entire turn if possible. A reading of `1.2k` means 1,200 tokens per second. |
| Partial usage or missing data | Check that the desktop app and plugin use the same local `CODEX_HOME`. Older log formats, compressed files and individual records over 8 MiB can leave gaps. |
| The meter follows the wrong window | Bring the intended window forward and close overlapping dialogs. The Windows build matches the foreground executable name. |

## Privacy and verification

Speedbar reads uncompressed `rollout-*.jsonl` files under `sessions` and `archived_sessions` in `CODEX_HOME` (default `~/.codex`). Raw records can contain private text. They pass through memory while the reader extracts timing, counts, event types and identifiers for deduplication. It skips message text, tool arguments and tool results. The meter writes no usage history and makes no external network requests.

The plugin uses foreground app identity and window bounds for positioning. It does not capture screen pixels or modify Codex. Codex starts the local process through MCP. The process exposes no model tools or resources.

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
