(() => {
  "use strict";

  const DB_NAME = "nro_chill_fs_v1";
  const DB_VERSION = 1;
  const STORE_NAME = "files";
  const LS_PREFIX = "nro_cfg:";
  const FLUSH_DELAY_MS = 120;
  const FLUSH_MAX_OPS = 64;
  const FLUSH_MAX_BYTES = 4 * 1024 * 1024;
  const MAX_LS_FILE_BYTES = 32 * 1024;

  const textEncoder = new TextEncoder();
  const textDecoder = new TextDecoder();

  let db = null;
  let idbUnavailable = false;
  let snapshot = [];
  let flushTimer = 0;
  let flushing = false;
  let pendingBytes = 0;
  let pendingClearAll = false;
  const pendingDeletePrefixes = new Set();
  const pendingOps = new Map(); // normalizedPath -> Uint8Array | null

  function normalizePath(raw) {
    if (typeof raw !== "string") return "";
    let p = raw.replace(/\\/g, "/").replace(/\/+/g, "/");
    while (p.startsWith("./")) p = p.slice(2);
    while (p.startsWith("/")) p = p.slice(1);
    while (p.endsWith("/")) p = p.slice(0, -1);
    return p;
  }

  function isTempPath(path) {
    return path.endsWith(".tmp") || path.includes(".tmp-");
  }

  function isFastConfigPath(path) {
    if (!path || isTempPath(path)) return false;
    const base = path.slice(path.lastIndexOf("/") + 1).toLowerCase();
    return (
      base === "client_config.txt" ||
      base === "accounts.bin" ||
      base === "guest_accounts.txt" ||
      base === "mod_prefs.txt" ||
      base === "low_graphics.txt" ||
      base === "is_play_sound.txt" ||
      base === "mobile_mode.txt"
    );
  }

  function isUrgentFlushPath(path) {
    if (!path || isTempPath(path)) return false;
    const base = path.slice(path.lastIndexOf("/") + 1).toLowerCase();
    return base === "current.txt" || base === "manifest.txt" || isFastConfigPath(path);
  }

  function bytesToBase64(bytes) {
    let binary = "";
    const chunk = 0x8000;
    for (let i = 0; i < bytes.length; i += chunk) {
      binary += String.fromCharCode.apply(null, bytes.subarray(i, i + chunk));
    }
    return btoa(binary);
  }

  function base64ToBytes(b64) {
    const binary = atob(b64);
    const out = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) {
      out[i] = binary.charCodeAt(i);
    }
    return out;
  }

  function saveLocalConfig(path, bytes) {
    if (!isFastConfigPath(path) || bytes.length > MAX_LS_FILE_BYTES) return;
    try {
      localStorage.setItem(LS_PREFIX + path, bytesToBase64(bytes));
    } catch {}
  }

  function deleteLocalConfig(path) {
    try {
      localStorage.removeItem(LS_PREFIX + path);
    } catch {}
  }

  function deleteLocalPrefix(prefix) {
    try {
      const target = prefix ? prefix + "/" : "";
      const toRemove = [];
      for (let i = 0; i < localStorage.length; i++) {
        const key = localStorage.key(i);
        if (!key || !key.startsWith(LS_PREFIX)) continue;
        const path = key.slice(LS_PREFIX.length);
        if (!prefix || path === prefix || path.startsWith(target)) {
          toRemove.push(key);
        }
      }
      for (const key of toRemove) {
        localStorage.removeItem(key);
      }
    } catch {}
  }

  function openDatabase() {
    if (typeof indexedDB === "undefined") {
      idbUnavailable = true;
      return Promise.resolve(null);
    }
    return new Promise((resolve) => {
      try {
        const req = indexedDB.open(DB_NAME, DB_VERSION);
        req.onupgradeneeded = () => {
          const database = req.result;
          if (!database.objectStoreNames.contains(STORE_NAME)) {
            database.createObjectStore(STORE_NAME);
          }
        };
        req.onsuccess = () => {
          db = req.result;
          db.onversionchange = () => {
            try { db.close(); } catch {}
            db = null;
          };
          resolve(db);
        };
        req.onerror = () => {
          idbUnavailable = true;
          resolve(null);
        };
        req.onblocked = () => {
          resolve(null);
        };
      } catch {
        idbUnavailable = true;
        resolve(null);
      }
    });
  }

  function readAllFromIndexedDB(database) {
    if (!database) return Promise.resolve(new Map());
    return new Promise((resolve) => {
      const entries = new Map();
      try {
        const tx = database.transaction(STORE_NAME, "readonly");
        const store = tx.objectStore(STORE_NAME);
        if (typeof store.getAllKeys === "function" && typeof store.getAll === "function") {
          const keysReq = store.getAllKeys();
          const valsReq = store.getAll();
          let keys = null;
          let vals = null;
          const finish = () => {
            if (!keys || !vals) return;
            const len = Math.min(keys.length, vals.length);
            for (let i = 0; i < len; i++) {
              const path = normalizePath(String(keys[i]));
              const val = vals[i];
              if (!path || val == null) continue;
              if (val instanceof Uint8Array) {
                entries.set(path, val);
              } else if (val instanceof ArrayBuffer) {
                entries.set(path, new Uint8Array(val));
              } else if (ArrayBuffer.isView(val)) {
                entries.set(path, new Uint8Array(val.buffer, val.byteOffset, val.byteLength));
              }
            }
            resolve(entries);
          };
          keysReq.onsuccess = () => { keys = keysReq.result || []; finish(); };
          valsReq.onsuccess = () => { vals = valsReq.result || []; finish(); };
          keysReq.onerror = () => resolve(entries);
          valsReq.onerror = () => resolve(entries);
          tx.onerror = () => resolve(entries);
          tx.onabort = () => resolve(entries);
        } else {
          const cursorReq = store.openCursor();
          cursorReq.onsuccess = () => {
            const cursor = cursorReq.result;
            if (!cursor) {
              resolve(entries);
              return;
            }
            const path = normalizePath(String(cursor.key));
            const val = cursor.value;
            if (path && val != null) {
              if (val instanceof Uint8Array) entries.set(path, val);
              else if (val instanceof ArrayBuffer) entries.set(path, new Uint8Array(val));
              else if (ArrayBuffer.isView(val)) {
                entries.set(path, new Uint8Array(val.buffer, val.byteOffset, val.byteLength));
              }
            }
            cursor.continue();
          };
          cursorReq.onerror = () => resolve(entries);
        }
      } catch {
        resolve(entries);
      }
    });
  }

  function mergeLocalStorageConfigs(entries) {
    try {
      for (let i = 0; i < localStorage.length; i++) {
        const key = localStorage.key(i);
        if (!key || !key.startsWith(LS_PREFIX)) continue;
        const path = normalizePath(key.slice(LS_PREFIX.length));
        if (!path || isTempPath(path)) continue;
        const raw = localStorage.getItem(key);
        if (raw == null) continue;
        try {
          // localStorage is written synchronously on every config save, so it is
          // always at least as fresh as IndexedDB (even after an abrupt iOS kill).
          entries.set(path, base64ToBytes(raw));
        } catch {}
      }
    } catch {}
  }

  function scheduleFlush(immediate) {
    if (idbUnavailable) return;
    if (immediate) {
      if (flushTimer) {
        clearTimeout(flushTimer);
        flushTimer = 0;
      }
      flushPending();
      return;
    }
    if (pendingOps.size >= FLUSH_MAX_OPS || pendingBytes >= FLUSH_MAX_BYTES) {
      if (flushTimer) {
        clearTimeout(flushTimer);
        flushTimer = 0;
      }
      flushPending();
      return;
    }
    if (!flushTimer) {
      flushTimer = setTimeout(() => {
        flushTimer = 0;
        flushPending();
      }, FLUSH_DELAY_MS);
    }
  }

  function flushPending() {
    if (flushing || idbUnavailable || !db) return;
    if (!pendingClearAll && pendingDeletePrefixes.size === 0 && pendingOps.size === 0) return;

    flushing = true;
    const clearAll = pendingClearAll;
    pendingClearAll = false;
    const prefixes = Array.from(pendingDeletePrefixes);
    pendingDeletePrefixes.clear();
    const ops = Array.from(pendingOps.entries());
    pendingOps.clear();
    pendingBytes = 0;

    try {
      const tx = db.transaction(STORE_NAME, "readwrite");
      const store = tx.objectStore(STORE_NAME);

      const applyOps = () => {
        for (const [path, data] of ops) {
          if (data === null) {
            store.delete(path);
          } else {
            store.put(data, path);
          }
        }
      };

      if (clearAll) {
        store.clear();
        applyOps();
      } else if (prefixes.length > 0 && typeof IDBKeyRange !== "undefined") {
        let remaining = prefixes.length;
        const afterPrefix = () => {
          remaining -= 1;
          if (remaining === 0) applyOps();
        };
        for (const prefix of prefixes) {
          store.delete(prefix);
          try {
            const range = IDBKeyRange.bound(prefix + "/", prefix + "/\uffff");
            const req = store.delete(range);
            req.onsuccess = afterPrefix;
            req.onerror = afterPrefix;
          } catch {
            afterPrefix();
          }
        }
      } else {
        applyOps();
      }

      const done = () => {
        flushing = false;
        if (pendingClearAll || pendingDeletePrefixes.size > 0 || pendingOps.size > 0) {
          scheduleFlush(false);
        }
      };
      tx.oncomplete = done;
      tx.onerror = done;
      tx.onabort = done;
    } catch {
      flushing = false;
    }
  }

  // Flush eagerly when iOS Safari hides/suspends or leaves the page.
  window.addEventListener("pagehide", () => flushPending());
  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "hidden") flushPending();
  });

  function memoryView(ptr, len) {
    return new Uint8Array(wasm_memory.buffer, ptr >>> 0, len >>> 0);
  }

  function decodeWasmPath(ptr, len) {
    const size = len >>> 0;
    if (!size) return "";
    return normalizePath(textDecoder.decode(memoryView(ptr, size)));
  }

  function putFile(pathPtr, pathLen, dataPtr, dataLen) {
    const path = decodeWasmPath(pathPtr, pathLen);
    if (!path || isTempPath(path)) return;
    const size = dataLen >>> 0;
    const copy = size > 0 ? memoryView(dataPtr, size).slice() : new Uint8Array(0);
    saveLocalConfig(path, copy);
    if (!idbUnavailable) {
      const prev = pendingOps.get(path);
      if (prev instanceof Uint8Array) pendingBytes = Math.max(0, pendingBytes - prev.byteLength);
      pendingOps.set(path, copy);
      pendingBytes += copy.byteLength;
      scheduleFlush(isUrgentFlushPath(path));
    }
  }

  function deleteFile(pathPtr, pathLen) {
    const path = decodeWasmPath(pathPtr, pathLen);
    if (!path || isTempPath(path)) return;
    deleteLocalConfig(path);
    if (!idbUnavailable) {
      const prev = pendingOps.get(path);
      if (prev instanceof Uint8Array) pendingBytes = Math.max(0, pendingBytes - prev.byteLength);
      pendingOps.set(path, null);
      scheduleFlush(isFastConfigPath(path));
    }
  }

  function deletePrefix(prefixPtr, prefixLen) {
    const prefix = decodeWasmPath(prefixPtr, prefixLen);
    deleteLocalPrefix(prefix);
    if (idbUnavailable) return;
    if (!prefix) {
      pendingClearAll = true;
      pendingDeletePrefixes.clear();
      pendingOps.clear();
      pendingBytes = 0;
      scheduleFlush(true);
      return;
    }
    const slash = prefix + "/";
    for (const [key, val] of pendingOps.entries()) {
      if (key === prefix || key.startsWith(slash)) {
        if (val instanceof Uint8Array) pendingBytes = Math.max(0, pendingBytes - val.byteLength);
        pendingOps.delete(key);
      }
    }
    pendingDeletePrefixes.add(prefix);
    scheduleFlush(true);
  }

  if (typeof miniquad_add_plugin === "function") {
    miniquad_add_plugin({
      name: "nro_storage",
      version: 1,
      register_plugin(importObject) {
        Object.assign(importObject.env, {
          nro_fs_snapshot_count() {
            return snapshot.length >>> 0;
          },
          nro_fs_snapshot_path_len(index) {
            const item = snapshot[index >>> 0];
            return item ? (item.pathBytes.byteLength >>> 0) : 0;
          },
          nro_fs_snapshot_data_len(index) {
            const item = snapshot[index >>> 0];
            return item ? (item.data.byteLength >>> 0) : 0;
          },
          nro_fs_snapshot_copy(index, pathPtr, pathLen, dataPtr, dataLen) {
            const item = snapshot[index >>> 0];
            if (!item) return 0;
            if ((pathLen >>> 0) !== item.pathBytes.byteLength ||
                (dataLen >>> 0) !== item.data.byteLength) {
              return 0;
            }
            if (item.pathBytes.byteLength > 0) {
              memoryView(pathPtr, item.pathBytes.byteLength).set(item.pathBytes);
            }
            if (item.data.byteLength > 0) {
              memoryView(dataPtr, item.data.byteLength).set(item.data);
            }
            return 1;
          },
          nro_fs_snapshot_clear() {
            snapshot = [];
          },
          nro_fs_put: putFile,
          nro_fs_delete: deleteFile,
          nro_fs_delete_prefix: deletePrefix,
        });
      },
    });
  }

  // Request persistent storage so iOS Safari / Chrome avoids evicting game data.
  try {
    if (navigator.storage && typeof navigator.storage.persist === "function") {
      navigator.storage.persist().catch(() => {});
    }
  } catch {}

  async function initStorage() {
    const database = await openDatabase();
    const entries = await readAllFromIndexedDB(database);
    mergeLocalStorageConfigs(entries);
    const list = [];
    for (const [path, data] of entries.entries()) {
      if (!path || isTempPath(path)) continue;
      list.push({
        pathBytes: textEncoder.encode(path),
        data,
      });
    }
    snapshot = list;
    return list.length;
  }

  window.__NRO_FS_READY__ = initStorage().catch(() => 0);
  window.__NRO_FS_FLUSH__ = flushPending;
})();
