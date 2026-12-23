(() => {
  "use strict";

  const loading = document.querySelector("#loading");
  const message = document.querySelector("#loading-message");
  const retry = document.querySelector("#retry");
  const gameCanvas = document.querySelector("#glcanvas");
  let ready = false;
  let startupTimeout;

  function showError(text) {
    if (ready) return;
    clearTimeout(startupTimeout);
    message.textContent = text;
    retry.hidden = false;
  }

  retry.addEventListener("click", () => location.reload());
  gameCanvas.addEventListener("webglcontextlost", () => {
    ready = false;
    loading.hidden = false;
    showError("Đồ họa game đã bị gián đoạn.");
  });
  window.addEventListener("error", () => showError("Không thể khởi động game trên trình duyệt."));

  if (typeof miniquad_add_plugin !== "function" || typeof WebAssembly !== "object") {
    showError("Trình duyệt không tải được bộ chạy game.");
    return;
  }

  miniquad_add_plugin({
    name: "nro_web",
    version: 1,
    register_plugin(imports) {
      Object.assign(imports.env, {
        nro_web_ready() {
          ready = true;
          loading.hidden = true;
          clearTimeout(startupTimeout);
          // Defer orientation/resize outside wasm_exports.frame() so calling
          // wasm_exports.resize() can never re-enter Macroquad's active RefCell borrow.
          setTimeout(() => {
            syncOrientation();
            gameCanvas.focus({ preventScroll: true });
          }, 0);
        },
      });
    },
  });

  const ua = navigator.userAgent || "";
  const isIOS = /iPhone|iPad|iPod/i.test(ua)
    || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
  const isMobile = isIOS || /Android/i.test(ua) || matchMedia("(pointer: coarse)").matches;
  let forceLandscape = false;

  if (typeof window.mouse_relative_position === "function") {
    const nativeMousePos = window.mouse_relative_position;
    window.mouse_relative_position = function (clientX, clientY) {
      if (!forceLandscape) return nativeMousePos(clientX, clientY);
      const rect = gameCanvas.getBoundingClientRect();
      const dpr = typeof dpi_scale === "function" ? dpi_scale() : (window.devicePixelRatio || 1);
      return {
        x: (clientY - rect.top) * dpr,
        y: (rect.right - clientX) * dpr,
      };
    };
  }

  let resizeTimer = 0;

  function scheduleWasmResize() {
    if (resizeTimer) return;
    resizeTimer = setTimeout(() => {
      resizeTimer = 0;
      if (typeof resize !== "function" || typeof wasm_exports !== "object" || !wasm_exports?.resize) {
        return;
      }
      const dpr = typeof dpi_scale === "function" ? dpi_scale() : (window.devicePixelRatio || 1);
      const targetW = Math.floor(gameCanvas.clientWidth * dpr);
      const targetH = Math.floor(gameCanvas.clientHeight * dpr);
      if (targetW > 0 && targetH > 0 && (gameCanvas.width !== targetW || gameCanvas.height !== targetH)) {
        resize(gameCanvas, wasm_exports.resize);
      }
    }, 0);
  }

  function syncOrientation() {
    const vw = Math.round(window.visualViewport?.width || window.innerWidth);
    const vh = Math.round(window.visualViewport?.height || window.innerHeight);
    forceLandscape = isMobile && vh > vw;
    document.body.classList.toggle("force-landscape", forceLandscape);
    if (forceLandscape) {
      gameCanvas.style.width = `${vh}px`;
      gameCanvas.style.height = `${vw}px`;
    } else {
      gameCanvas.style.width = "";
      gameCanvas.style.height = "";
    }
    scheduleWasmResize();
  }

  syncOrientation();
  window.addEventListener("resize", syncOrientation);
  window.addEventListener("orientationchange", () => setTimeout(syncOrientation, 60));
  window.visualViewport?.addEventListener("resize", syncOrientation);

  if (isMobile && screen.orientation?.lock) {
    window.addEventListener("pointerdown", () => {
      screen.orientation.lock("landscape").catch(() => {});
    }, { once: true, passive: true });
  }

  startupTimeout = setTimeout(() => showError("Tải game quá lâu. Bạn có thể thử lại."), 45_000);

  const iosTip = document.querySelector("#ios-install-tip");
  const iosClose = document.querySelector("#ios-install-close");
  const isStandalone = Boolean(window.navigator.standalone)
    || matchMedia("(display-mode: standalone)").matches;
  let dismissed = false;
  try { dismissed = localStorage.getItem("nro_ios_tip_dismissed") === "1"; } catch {}
  if (iosTip && isIOS && !isStandalone && !dismissed) {
    iosTip.hidden = false;
    iosClose?.addEventListener("click", () => {
      iosTip.hidden = true;
      try { localStorage.setItem("nro_ios_tip_dismissed", "1"); } catch {}
    });
  }

  (async () => {
    if (window.__NRO_FS_READY__) {
      message.textContent = "Đang nạp dữ liệu đã lưu…";
      try {
        await Promise.race([
          window.__NRO_FS_READY__,
          new Promise((resolve) => setTimeout(resolve, 8000)),
        ]);
      } catch {}
    }
    message.textContent = "Đang mở Ngọc Rồng Chill…";
    load("cuongbro-client.wasm?v=20261218-2");
  })();
})();
