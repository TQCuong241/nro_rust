import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:net";
import { request } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

test("serves browser assets and bridges binary packets to loopback TCP", { timeout: 10_000 }, async (t) => {
  const echo = createServer((socket) => socket.pipe(socket));
  const reservation = createServer();
  for (const server of [echo, reservation]) {
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
  }
  t.after(() => echo.close());
  const httpPort = reservation.address().port;
  await new Promise((done) => reservation.close(done));
  const root = await mkdtemp(join(tmpdir(), "nro-preview-"));
  t.after(() => rm(root, { recursive: true }));
  await writeFile(join(root, "index.html"), "preview");
  await writeFile(join(root, "module.wasm"), new Uint8Array([0, 97, 115, 109]));

  const script = fileURLToPath(new URL("./gateway.mjs", import.meta.url));
  const gateway = spawn(process.execPath, [script, root], {
    env: { ...process.env, NRO_PREVIEW_GAME_PORT: String(echo.address().port), NRO_PREVIEW_HTTP_PORT: String(httpPort) },
  });
  t.after(() => gateway.kill());
  await Promise.race([
    once(gateway.stdout, "data"),
    once(gateway, "exit").then(([code]) => { throw new Error("Gateway exited with code " + code); }),
  ]);

  const origin = "http://127.0.0.1:" + httpPort;
  assert.equal(await (await fetch(origin)).text(), "preview");
  const wasm = await fetch(origin + "/module.wasm", { method: "HEAD" });
  assert.equal(wasm.headers.get("content-type"), "application/wasm");

  const denied = await new Promise((resolve, reject) => {
    const check = request(origin + "/game", {
      headers: { Connection: "Upgrade", Upgrade: "websocket", Origin: "http://example.com" },
    }, (response) => {
      response.resume();
      resolve(response.statusCode);
    });
    check.on("error", reject);
    check.end();
  });
  assert.equal(denied, 403);

  const ws = new WebSocket(origin.replace("http", "ws") + "/game", { headers: { Origin: origin } });
  ws.binaryType = "arraybuffer";
  t.after(() => ws.close());
  await once(ws, "open");
  const payload = Buffer.alloc(96_000, 0x93);
  const received = await new Promise((resolve, reject) => {
    const chunks = [];
    let length = 0;
    ws.addEventListener("error", reject, { once: true });
    ws.addEventListener("message", ({ data }) => {
      chunks.push(Buffer.from(data));
      length += data.byteLength;
      if (length >= payload.length) resolve(Buffer.concat(chunks));
    });
    ws.send(payload);
  });
  assert.deepEqual(received, payload);
  const closed = once(ws, "close");
  ws.close();
  await closed;
});
