(() => {
  "use strict";

  const maxFrameBytes = 1024 * 1024;
  // Resource packs (x3 ~20MB, x4 ~27MB) stream in one burst over WS; allow
  // generous queueing so slower/mobile frames never trip dispose() mid-check.
  const maxQueuedBytes = 64 * maxFrameBytes;
  const maxQueuedChunks = 32768;
  let nextId = 1;
  let current;

  function dispose(state) {
    if (!state) return;
    if (current === state) current = undefined;
    state.queue.length = 0;
    if (state.socket.readyState < WebSocket.CLOSING) state.socket.close();
  }

  function memoryView(ptr, len) {
    return new Uint8Array(wasm_memory.buffer, ptr >>> 0, len >>> 0);
  }

  function open() {
    dispose(current);
    try {
      const target = new URL("/game", location.href);
      target.protocol = location.protocol === "https:" ? "wss:" : "ws:";
      const socket = new WebSocket(target);
      socket.binaryType = "arraybuffer";
      const state = { id: nextId, socket, queue: [], buffered: 0, offset: 0 };
      current = state;
      nextId = (nextId + 1) >>> 0 || 1;

      socket.addEventListener("message", ({ data }) => {
        if (current !== state) return;
        if (!(data instanceof ArrayBuffer) || data.byteLength > maxFrameBytes ||
            state.buffered + data.byteLength > maxQueuedBytes ||
            state.queue.length >= maxQueuedChunks) {
          dispose(state);
          return;
        }
        if (data.byteLength) {
          state.queue.push(new Uint8Array(data));
          state.buffered += data.byteLength;
        }
      });
      return state.id;
    } catch {
      return 0;
    }
  }

  function read(id, ptr, capacity) {
    const state = current;
    if (!state || state.id !== (id >>> 0)) return -1;
    if (state.buffered) {
      const output = memoryView(ptr, Math.min(capacity >>> 0, state.buffered));
      let written = 0;
      while (written < output.length) {
        const bytes = state.queue[0];
        const count = Math.min(bytes.length - state.offset, output.length - written);
        output.set(bytes.subarray(state.offset, state.offset + count), written);
        written += count;
        state.offset += count;
        if (state.offset === bytes.length) {
          state.queue.shift();
          state.offset = 0;
        }
      }
      state.buffered -= written;
      return written;
    }
    if (state.socket.readyState === WebSocket.CONNECTING) return -2;
    if (state.socket.readyState === WebSocket.OPEN) return 0;
    dispose(state);
    return -1;
  }

  function send(id, ptr, len) {
    const state = current;
    const size = len >>> 0;
    if (!state || state.id !== (id >>> 0) || state.socket.readyState !== WebSocket.OPEN) return 0;
    if (size > maxFrameBytes || state.socket.bufferedAmount + size > maxQueuedBytes) return 0;
    try {
      state.socket.send(memoryView(ptr, size).slice());
      return 1;
    } catch {
      return 0;
    }
  }

  miniquad_add_plugin({
    name: "nro_socket",
    version: 1,
    register_plugin(importObject) {
      Object.assign(importObject.env, {
        nro_socket_open: open,
        nro_socket_read: read,
        nro_socket_send: send,
        nro_socket_close(id) {
          if (current?.id === (id >>> 0)) dispose(current);
        },
      });
    },
  });
})();
