// Developer integration test. Always uses a temporary, unsigned-in profile.
import assert from "node:assert/strict";
import { spawn, execFileSync } from "node:child_process";
import {
  mkdtempSync,
  mkdirSync,
  writeFileSync,
  realpathSync,
  readFileSync,
} from "node:fs";
import { rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { createHash } from "node:crypto";
import { once } from "node:events";
const market = realpathSync(resolve(process.argv[2]));
const cwd = realpathSync(mkdtempSync(join(tmpdir(), "speedbar test ")));
const home = join(cwd, "profile"),
  sessions = join(home, "sessions");
mkdirSync(sessions, { recursive: true });
const env = { ...process.env, HOME: cwd, USERPROFILE: cwd, CODEX_HOME: home };
for (const k of [
  "CODEX_THREAD_ID",
  "OPENAI_API_KEY",
  "CODEX_API_KEY",
  "CHATGPT_API_KEY",
  "GITHUB_TOKEN",
  "GH_TOKEN",
])
  delete env[k];
const exe = process.argv[3] ? process.execPath : "codex";
const prefix = process.argv[3] ? [resolve(process.argv[3])] : [];
function plugin(...args) {
  return JSON.parse(
    execFileSync(exe, [...prefix, "plugin", ...args, "--json"], {
      env,
      cwd,
      timeout: 30000,
      encoding: "utf8",
    }),
  );
}
let child, deadline;
try {
  const [hash, name] = readFileSync(join(market, "BINARY-SHA256.txt"), "utf8")
    .trim()
    .split(/\s+/);
  assert.equal(
    createHash("sha256")
      .update(readFileSync(join(market, name)))
      .digest("hex"),
    hash,
  );
  assert.equal(plugin("marketplace", "add", market).marketplaceName, "speedbar-local");
  assert.equal(
    plugin("add", "codex-speedbar@speedbar-local").pluginId,
    "codex-speedbar@speedbar-local",
  );
  child = spawn(exe, [...prefix, "app-server", "--stdio"], {
    env,
    cwd,
    stdio: ["pipe", "pipe", "inherit"],
  });
  deadline = setTimeout(() => child.kill(), 60000);
  const it = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  let seq = 0;
  const send = (msg) => child.stdin.write(JSON.stringify(msg) + "\n");
  async function rpc(method, params) {
    const id = ++seq;
    send({ id, method, params });
    for (;;) {
      const line = await it.next();
      assert(!line.done, "app-server closed early");
      const m = JSON.parse(line.value);
      if (m.id === id) {
        assert(!m.error, JSON.stringify(m.error));
        return m.result;
      }
    }
  }
  await rpc("initialize", {
    clientInfo: { name: "speedbar-tests", version: "0.1" },
    capabilities: { experimentalApi: true },
  });
  send({ method: "initialized" });
  const m = await rpc("mcpServerStatus/list", {});
  const server = m.data.find((v) => v.name === "speedbar");
  assert.ok(server, "missing registered MCP server");
  assert(!server.toolsError, server.toolsError);
  assert.equal(server.tools.speedbar_open._meta["openai/ui"].entrypoints[0].type, "thread");
  assert.deepEqual(server.tools.speedbar_read._meta.ui.visibility, ["app"]);
  const res = await rpc("mcpServer/resource/read", {
    server: "speedbar",
    uri: "ui://codex-speedbar/panel.html",
  });
  assert(res.contents[0].text.includes("ui/initialize"));
  const t = await rpc("thread/start", {
    ephemeral: true,
    cwd,
    approvalPolicy: "never",
    sandbox: "read-only",
  });
  const call = (tool, args) =>
    rpc("mcpServer/tool/call", {
      threadId: t.thread.id,
      server: "speedbar",
      tool,
      arguments: args,
    });
  const read = async (panel, close = false) =>
    (await call("speedbar_read", { panel, close })).structuredContent;
  await call("speedbar_open", {});
  const id = "ab".repeat(16),
    other = "cd".repeat(16);
  const a = await read(id);
  assert(!a.unavailable, "missing isolated CODEX_HOME");
  assert.equal(a.samples, 0);
  const origin = a.since + 1;
  function add(n, child, input, cached, output, duration) {
    const thread = "mock" + n;
    const events = [
      [
        "session_meta",
        { id: thread, originator: "Codex Desktop", thread_source: child ? "subagent" : "user" },
      ],
      ["event_msg", { type: "task_started", turn_id: "a" }],
      [
        "event_msg",
        {
          type: "item_completed",
          turn_id: "a",
          item: { type: "AgentMessage", text: "redacted" },
          started_at_ms: origin,
          completed_at_ms: origin + duration,
        },
      ],
      [
        "token_usage_record",
        {
          turn_id: "a",
          response_id: "id" + n,
          usage: {
            input_tokens: input,
            cached_input_tokens: cached,
            output_tokens: output,
            reasoning_output_tokens: 0,
          },
        },
      ],
    ];
    writeFileSync(
      join(sessions, "rollout-" + thread + ".jsonl"),
      events
        .map(([type, payload], i) =>
          JSON.stringify({
            type,
            payload,
            timestamp: new Date(i < 2 ? origin : origin + duration),
          }),
        )
        .join("\n") + "\n",
    );
  }
  add(1, false, 1000, 900, 100, 2000);
  add(2, true, 9000, 4500, 30, 1000);
  // Let the first response fall completely before the second panel opens.
  await new Promise((r) => setTimeout(r, 2100));
  const b = await read(id);
  assert.equal(b.input, 10000);
  assert.equal(b.output, 130);
  assert.equal(b.cached, 5400);
  assert.equal(b.lastTps, 50);
  assert(!JSON.stringify(b).includes("redacted"));
  assert.equal((await read(other)).samples, 0);
  assert.equal((await read(id)).samples, 2);
  await read(id, true);
  assert.equal((await read(id)).samples, 0);
  console.log(
    "PASS: packaged plugin discovery, app-only tools, embedded resource, independent panels and native MCP telemetry",
  );
} finally {
  clearTimeout(deadline);
  if (child) {
    child.stdin.end();
    if (child.exitCode === null && child.signalCode === null) {
      const timer = setTimeout(() => child.kill(), 5000);
      await once(child, "exit");
      clearTimeout(timer);
    }
  }
  // Windows can keep the host's working directory open until its helpers exit.
  // Yield between attempts so handles inherited by subprocesses can close.
  await rm(cwd, { recursive: true, force: true, maxRetries: 12, retryDelay: 300 });
}
