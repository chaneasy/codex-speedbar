# Codex Speedbar

Open a local Codex conversation in an editor tab. The status bar shows the active tab’s speed, cache hits and token usage. Hover over it for details.

Use **Codex Speedbar: Open Local Chat by ID** to open an existing local thread in the OpenAI Codex editor. Sidebar-only chats and new tabs without a thread ID do not expose an editor route. The extension never selects a thread by recency or project name.

Requires the OpenAI Codex extension on macOS or Windows and local Codex session logs. Remote workspaces and WSL are unsupported. The bundled meter reads local statistics and never sends chat content to a service.
