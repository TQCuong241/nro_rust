(() => {
  "use strict";

  const touchDevice = matchMedia("(pointer: coarse)");
  const sentinel = "\u200b";
  const keys = {
    Escape: 256, Enter: 257, Tab: 258, Backspace: 259, Delete: 261,
    ArrowRight: 262, ArrowLeft: 263, ArrowDown: 264, ArrowUp: 265,
    Home: 268, End: 269,
  };
  let bar;
  let input;
  let mode;
  let composing = false;

  function sendKey(key) {
    const code = keys[key];
    if (!code) return;
    wasm_exports.key_down(code, 0, false);
    wasm_exports.key_up(code, 0);
  }

  function resetInput() {
    input.value = sentinel;
    input.setSelectionRange(1, 1);
  }

  function flushInput() {
    const value = input.value;
    resetInput();
    for (const ch of value) {
      if (ch !== sentinel) wasm_exports.key_press(ch.codePointAt(0));
    }
  }

  function placeBar() {
    if (!bar) return;
    const top = Math.max(0, window.visualViewport?.offsetTop ?? 0);
    bar.style.top = `calc(${top}px + max(8px, env(safe-area-inset-top)))`;
  }

  function createBar() {
    bar = document.createElement("form");
    bar.hidden = true;
    bar.setAttribute("aria-label", "Bàn phím trò chơi");
    Object.assign(bar.style, {
      position: "fixed", zIndex: "1000", left: "50%", transform: "translateX(-50%)",
      width: "min(420px, calc(100% - 24px))", padding: "6px",
      background: "#302011", border: "1px solid #e0b36f", borderRadius: "10px",
      boxShadow: "0 3px 14px #0008", boxSizing: "border-box",
    });

    input = document.createElement("input");
    input.type = "text";
    input.autocomplete = "off";
    input.autocapitalize = "none";
    input.spellcheck = false;
    input.enterKeyHint = "done";
    input.setAttribute("aria-label", "Chạm để mở bàn phím");
    Object.assign(input.style, {
      minWidth: "0", width: "calc(100% - 110px)", height: "38px",
      font: "16px system-ui", color: "#1b160f", background: "#fff6e5",
      border: "1px solid #c8965c", borderRadius: "6px", padding: "0 8px",
      boxSizing: "border-box",
    });
    bar.append(input);

    for (const [label, type] of [["Xong", "submit"], ["Ẩn", "button"]]) {
      const button = document.createElement("button");
      button.textContent = label;
      button.type = type;
      Object.assign(button.style, {
        marginLeft: "5px", width: "50px", height: "38px",
        color: "#fff7dc", background: "#925223", border: "1px solid #d29c5d",
        borderRadius: "6px", font: "bold 13px system-ui",
      });
      if (type === "button") {
        button.addEventListener("click", () => {
          input.blur();
          document.querySelector("#glcanvas")?.focus({ preventScroll: true });
        });
      }
      bar.append(button);
    }
    document.body.append(bar);

    bar.addEventListener("submit", (event) => {
      event.preventDefault();
      if (composing) return;
      sendKey("Enter");
      input.blur();
    });
    input.addEventListener("focus", resetInput);
    input.addEventListener("blur", () => {
      composing = false;
      input.value = "";
    });
    input.addEventListener("compositionstart", () => { composing = true; });
    input.addEventListener("compositionend", () => {
      composing = false;
      if (input.value) flushInput();
    });
    input.addEventListener("keydown", (event) => {
      if (composing || event.isComposing) return;
      if (event.key === "Enter") return; // Let the form submit.
      if (!keys[event.key]) return;
      event.preventDefault();
      sendKey(event.key);
      if (event.key === "Escape") input.blur();
    });
    input.addEventListener("beforeinput", (event) => {
      if (composing || event.isComposing) return;
      if (event.inputType === "deleteContentBackward" || event.inputType === "deleteContentForward") {
        event.preventDefault();
        sendKey(event.inputType === "deleteContentBackward" ? "Backspace" : "Delete");
        resetInput();
      }
    });
    input.addEventListener("input", (event) => {
      if (!composing && !event.isComposing) flushInput();
    });
    window.visualViewport?.addEventListener("resize", placeBar);
    window.visualViewport?.addEventListener("scroll", placeBar);
    placeBar();
  }

  function show(open, nextMode) {
    if (!open || !touchDevice.matches) {
      if (bar && !bar.hidden) {
        input.blur();
        input.value = "";
        bar.hidden = true;
      }
      return;
    }
    if (!bar) createBar();
    if (mode !== nextMode) {
      mode = nextMode;
      input.type = mode === 2 ? "password" : "text";
      input.inputMode = mode === 1 ? "numeric" : "text";
      input.placeholder = mode === 2 ? "Chạm để nhập mật khẩu" : "Chạm để nhập";
      if (document.activeElement === input) resetInput();
    }
    bar.hidden = false;
  }

  miniquad_add_plugin({
    name: "nro_keyboard",
    version: 1,
    register_plugin(importObject) {
      importObject.env.nro_keyboard_show = show;
    },
  });
})();
