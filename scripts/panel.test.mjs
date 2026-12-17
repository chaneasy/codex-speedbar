import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import test from "node:test";
import { webcrypto } from "node:crypto";
const html = readFileSync(new URL("../web/panel.html", import.meta.url), "utf8");
const script = html.match(/<script>([\s\S]*?)<\/script>/)[1];
const flush = () => new Promise((r) => setImmediate(r));
function mock() {
  const elements = {},
    events = {},
    requests = [],
    timers = new Map();
  let index = 0;
  for (const [, id] of html.matchAll(/id="(\w+)"/g))
    elements[id] = { style: {}, classList: { toggle() {} }, setAttribute() {} };
  const parent = { postMessage: (m) => requests.push(m) };
  const window = { parent, addEventListener: (key, fn) => (events[key] = fn) };
  const document = {
    body: { dataset: {} },
    hidden: false,
    documentElement: { style: {} },
    getElementById: (id) => elements[id],
    addEventListener: window.addEventListener,
  };
  runInNewContext(script, {
    document,
    window,
    navigator: { language: "en" },
    crypto: webcrypto,
    setTimeout(fn, ms) {
      timers.set(++index, { fn, ms });
      return index;
    },
    clearTimeout: (id) => timers.delete(id),
  });
  const send = (m, origin = "https://app.example") =>
    events.message({ data: { jsonrpc: "2.0", ...m }, source: parent, origin });
  const respond = async (result) => {
    send({ id: requests.at(-1).id, result });
    await flush();
  };
  return { events, requests, elements, timers, document, send, respond };
}
const init = { protocolVersion: "2026-01-26", hostContext: { locale: "zh-CN", theme: "dark" } };
const example = {
  structuredContent: {
    mode: "completed",
    since: Date.now() - 9000,
    samples: 2,
    input: 10000,
    output: 130,
    cached: 5400,
    lastTps: 50,
    lastAt: Date.now() - 3000,
  },
};
test("handshake, host identity, bilingual labels, weighted cache, no inferred live TPS", async () => {
  const h = mock();
  assert.equal(h.requests[0].method, "ui/initialize");
  await h.respond(init);
  const r = h.requests.at(-1);
  assert.equal(r.params.name, "speedbar_read");
  assert.match(r.params.arguments.panel, /^[0-9a-f]{32}$/);
  h.send({ id: r.id, result: example }, "https://other.example");
  await flush();
  assert.equal(h.elements.speed.textContent, "—");
  await h.respond(example);
  assert.equal(h.elements.speed.textContent, "50.0");
  assert.equal(h.elements.mode.textContent, "仅完成后更新");
  assert.equal(h.elements.ratio.textContent, "54.0%");
  assert.equal(h.elements.total.textContent, "10.1K");
  h.send({
    method: "ui/notifications/host-context-changed",
    params: { locale: "en", theme: "light" },
  });
  assert.equal(h.elements.mode.textContent, "Updates after completion only");
  assert.equal(h.document.documentElement.style.colorScheme, "light");
});
test("hidden panels pause, resume uses same key, teardown clears state", async () => {
  const h = mock();
  await h.respond(init);
  await h.respond(example);
  const k = h.requests.at(-1).params.arguments.panel;
  assert.equal([...h.timers.values()][0].ms, 3000);
  h.document.hidden = true;
  h.events.visibilitychange();
  assert.equal(h.timers.size, 0);
  h.document.hidden = false;
  h.events.visibilitychange();
  assert.equal(h.requests.at(-1).params.arguments.panel, k);
  await h.respond({
    structuredContent: { ...example.structuredContent, lastTps: null, cacheUnknown: true },
  });
  assert.equal(h.elements.ratio.textContent, "—");
  assert.equal(h.elements.speed.textContent, "—");
  h.send({ method: "ui/resource-teardown", id: 81 });
  assert.equal(h.requests.at(-2).params.arguments.close, true);
  assert.equal(h.requests.at(-1).id, 81);
  assert.equal(h.timers.size, 0);
});
test("an interruption offers retry without sending messages to the model", async () => {
  const h = mock();
  await h.respond(init);
  await h.respond({ isError: true });
  assert.equal(h.elements.retry.hidden, false);
  assert.equal(h.elements.mode.textContent, "连接已中断");
  h.elements.retry.onclick();
  await h.respond(example);
  assert.equal(h.elements.retry.hidden, true);
  assert(!h.requests.some((r) => r.method === "ui/message"));
});
