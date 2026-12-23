import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { realpath, stat } from "node:fs/promises";
import { createServer } from "node:http";
import { connect } from "node:net";
import { extname, isAbsolute, relative, resolve, sep } from "node:path";
import { pipeline } from "node:stream";
import { fileURLToPath } from "node:url";

const HOST = "127.0.0.1";
const MAX_FRAME = 1024 * 1024;
const WEB_SOCKET_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const defaultRoot = fileURLToPath(new URL("./dist/", import.meta.url));
const mimeTypes = new Map(Object.entries({
  ".html": "text/html; charset=utf-8",
  ".js": "application/javascript; charset=utf-8",
  ".mjs": "application/javascript; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".wasm": "application/wasm",
  ".json": "application/json",
  ".webmanifest": "application/manifest+json",
  ".png": "image/png",
  ".ico": "image/x-icon",
  ".woff2": "font/woff2",
  ".mp3": "audio/mpeg",
  ".ogg": "audio/ogg",
}));

function port(value, fallback) {
  const number = Number(value ?? fallback);
  if (!Number.isInteger(number) || number < 1 || number > 65535) {
    throw new Error("Preview ports must be integers between 1 and 65535");
  }
  return number;
}

function frame(opcode, payload = Buffer.alloc(0)) {
  const headerSize = payload.length < 126 ? 2 : payload.length <= 65535 ? 4 : 10;
  const header = Buffer.alloc(headerSize);
  header[0] = 0x80 | opcode;
  if (headerSize === 2) {
    header[1] = payload.length;
  } else if (headerSize === 4) {
    header[1] = 126;
    header.writeUInt16BE(payload.length, 2);
  } else {
    header[1] = 127;
    header.writeBigUInt64BE(BigInt(payload.length), 2);
  }
  return Buffer.concat([header, payload]);
}

function bridge(browser, head, gamePort) {
  const game = connect(gamePort, HOST);
  game.setNoDelay();
  browser.setNoDelay();
  let pending = Buffer.alloc(0);
  let fragmentBytes = null;
  let ending = false;
  let waitingForGame = false;

  function close(code) {
    if (ending) return;
    ending = true;
    pending = Buffer.alloc(0);
    browser.pause();
    game.destroy();
    const payload = Buffer.alloc(2);
    payload.writeUInt16BE(code);
    browser.end(frame(8, payload));
    browser.setTimeout(5_000, () => browser.destroy());
  }

  function pump() {
    while (!ending && !waitingForGame && pending.length >= 2) {
      const final = Boolean(pending[0] & 0x80);
      const opcode = pending[0] & 0x0f;
      const control = opcode >= 8;
      const marker = pending[1] & 0x7f;
      if ((pending[0] & 0x70) || !(pending[1] & 0x80) ||
          ![0, 2, 8, 9, 10].includes(opcode) ||
          (control && (!final || marker > 125))) {
        close(1002);
        return;
      }

      const prefix = marker === 126 ? 4 : marker === 127 ? 10 : 2;
      if (pending.length < prefix) return;
      const length = marker === 127 ? pending.readBigUInt64BE(2) :
        BigInt(marker === 126 ? pending.readUInt16BE(2) : marker);
      if (length > BigInt(MAX_FRAME)) {
        close(1009);
        return;
      }
      if ((marker === 126 && length < 126n) || (marker === 127 && length <= 65535n)) {
        close(1002);
        return;
      }
      const size = Number(length);
      const end = prefix + 4 + size;
      if (pending.length < end) return;
      const mask = pending.subarray(prefix, prefix + 4);
      const payload = pending.subarray(prefix + 4, end);
      pending = pending.subarray(end);
      for (let i = 0; i < size; i++) payload[i] ^= mask[i % 4];

      if (opcode === 8) {
        close(size === 1 ? 1002 : 1000);
        return;
      }
      if (opcode === 9 && !browser.write(frame(10, payload))) {
        close(1013);
        return;
      }
      if (control) continue;

      if ((opcode === 2 && fragmentBytes !== null) || (opcode === 0 && fragmentBytes === null)) {
        close(1002);
        return;
      }
      const messageSize = (fragmentBytes ?? 0) + size;
      if (messageSize > MAX_FRAME) {
        close(1009);
        return;
      }
      fragmentBytes = final ? null : messageSize;
      if (size && !game.write(payload)) {
        waitingForGame = true;
        browser.pause();
      }
    }
  }

  function receive(chunk) {
    if (ending) return;
    if (pending.length + chunk.length > MAX_FRAME + 128 * 1024) {
      close(1009);
      return;
    }
    pending = pending.length ? Buffer.concat([pending, chunk]) : chunk;
    pump();
  }

  browser.on("data", receive);
  browser.on("drain", () => {
    if (!ending) game.resume();
  });
  browser.on("error", () => game.destroy());
  browser.on("close", () => game.destroy());
  game.on("data", (chunk) => {
    if (!ending && !browser.write(frame(2, chunk))) game.pause();
  });
  game.on("drain", () => {
    waitingForGame = false;
    pump();
    if (!ending && !waitingForGame) browser.resume();
  });
  game.on("error", () => close(1011));
  game.on("close", () => close(1000));
  if (head.length) receive(head);
}

const gamePort = port(process.env.NRO_PREVIEW_GAME_PORT, 14445);
const httpPort = port(process.env.NRO_PREVIEW_HTTP_PORT, 8787);
const host = `${HOST}:${httpPort}`;
const origin = `http://${host}`;
const root = await realpath(resolve(process.argv[2] ?? defaultRoot));
const headers = { "X-Content-Type-Options": "nosniff" };

function status(response, code) {
  response.writeHead(code, headers).end();
}

const server = createServer(async (request, response) => {
  if (request.headers.host !== host) return status(response, 403);
  if (request.method !== "GET" && request.method !== "HEAD") {
    return status(response, 405);
  }
  try {
    const pathname = decodeURIComponent(new URL(request.url, origin).pathname);
    const filename = await realpath(resolve(root, `.${pathname === "/" ? "/index.html" : pathname}`));
    const rel = relative(root, filename);
    if (rel === ".." || rel.startsWith(`..${sep}`) || isAbsolute(rel)) {
      return status(response, 403);
    }
    if (rel.split(sep).some((part) => part.startsWith("."))) return status(response, 404);
    const info = await stat(filename);
    if (!info.isFile()) return status(response, 404);
    response.writeHead(200, {
      ...headers,
      "Content-Type": mimeTypes.get(extname(filename).toLowerCase()) ?? "application/octet-stream",
      "Content-Length": info.size,
      "Cache-Control": "no-cache",
    });
    if (request.method === "HEAD") return response.end();
    pipeline(createReadStream(filename), response, () => {});
  } catch (error) {
    if (!response.headersSent) status(response, error instanceof URIError ? 400 : 404);
    else response.destroy();
  }
});

let active = 0;
server.on("upgrade", (request, socket, head) => {
  socket.on("error", () => socket.destroy());
  const originMatches = request.headers.host === host && request.headers.origin === origin;
  const key = request.headers["sec-websocket-key"];
  if (!originMatches) return socket.end("HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n");
  if (request.method !== "GET" || request.url !== "/game" ||
      request.headers.upgrade?.toLowerCase() !== "websocket" ||
      request.headers["sec-websocket-version"] !== "13" ||
      typeof key !== "string" || !/^[A-Za-z0-9+/]{22}==$/.test(key)) {
    return socket.end("HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n");
  }
  if (active >= 32) return socket.end("HTTP/1.1 503 Service Unavailable\r\nConnection: close\r\n\r\n");

  active++;
  socket.once("close", () => active--);
  const accept = createHash("sha1").update(key + WEB_SOCKET_GUID).digest("base64");
  socket.write(
    `HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`,
  );
  bridge(socket, head, gamePort);
});
server.listen(httpPort, HOST, () => {
  console.log(`Preview: ${origin} | /game -> ${HOST}:${gamePort} | files: ${root}`);
});
