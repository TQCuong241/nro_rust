(() => {
  "use strict";

  const csrfToken = document.querySelector('meta[name="csrf-token"]')?.content || "";
  const authCard = document.querySelector("[data-auth-card]");
  const sessionCard = document.querySelector("[data-session-card]");
  const sessionName = document.querySelector("[data-session-name]");
  const sessionAddress = document.querySelector("[data-session-address]");
  const modeSwitch = document.querySelector(".mode-switch");
  const modeButtons = [...document.querySelectorAll("[data-mode]")];
  const forms = [...document.querySelectorAll("[data-form]")];
  const message = document.querySelector("[data-message]");
  const title = document.querySelector("#form-title");
  const subtitle = document.querySelector("[data-form-subtitle]");
  const addressButton = document.querySelector("[data-address]");
  let gameAddress = addressButton?.dataset.address || "";
  const toast = document.querySelector("[data-toast]");
  let toastTimer;

  function formatNumber(n) {
    return Number(n || 0).toLocaleString("vi-VN");
  }

  function formatBytes(bytes) {
    const val = Number(bytes || 0);
    if (val <= 0) return "Chưa có tệp";
    if (val < 1024 * 1024) return `${(val / 1024).toFixed(1)} KB`;
    return `${(val / (1024 * 1024)).toFixed(2)} MB`;
  }

  function formatDate(ms) {
    if (!ms) return "--";
    try {
      return new Date(ms).toLocaleString("vi-VN", {
        day: "2-digit",
        month: "2-digit",
        year: "numeric",
        hour: "2-digit",
        minute: "2-digit",
      });
    } catch {
      return "--";
    }
  }

  // Live Server Status + Active Event Multipliers
  async function checkServerStatus() {
    const dot = document.querySelector("#serverLiveDot");
    const text = document.querySelector("#serverStatusText");
    const onlineTag = document.querySelector("#serverOnlineTag");
    const ribbon = document.querySelector("#eventRibbon");
    const ribbonPills = document.querySelector("#eventRibbonPills");
    try {
      const response = await fetch("/api/status", { credentials: "same-origin" });
      const data = await response.json();
      if (data.game_address) {
        gameAddress = data.game_address;
        const addrEl = document.querySelector("#gameAddressDisplay");
        if (addrEl) addrEl.textContent = gameAddress;
        if (sessionAddress) sessionAddress.textContent = gameAddress;
      }

      if (onlineTag) onlineTag.hidden = true;
      if (data.maintenance) {
        if (dot) dot.className = "status-live-dot dot-warn";
        if (text) text.textContent = "Đang bảo trì";
        if (onlineTag) onlineTag.hidden = true;
      } else if (data.game_online) {
        if (dot) dot.className = "status-live-dot dot-online";
        if (text) text.textContent = "Trực tuyến";
        if (onlineTag) {
          onlineTag.textContent = `${formatNumber(data.online_players)} người chơi`;
          onlineTag.hidden = false;
        }
      } else if (data.success) {
        if (dot) dot.className = "status-live-dot dot-online";
        if (text) text.textContent = "Web trực tuyến";
        if (onlineTag) onlineTag.hidden = true;
      } else {
        if (dot) dot.className = "status-live-dot dot-offline";
        if (text) text.textContent = "Ngoại tuyến";
      }

      const exp = Number(data.exp_rate || 1);
      const disc = Number(data.disciple_exp_rate || exp);
      const gold = Number(data.gold_rate_percent || 100);
      const drop = Number(data.item_drop_rate_percent || 100);

      const elExp = document.querySelector("#heroRateExp");
      const elDisc = document.querySelector("#heroRateDisciple");
      const elGold = document.querySelector("#heroRateGold");
      const elDrop = document.querySelector("#heroRateDrop");
      if (elExp) { elExp.textContent = `x${exp}`; elExp.parentElement?.classList.toggle("is-boosted", exp > 1); }
      if (elDisc) { elDisc.textContent = `x${disc}`; elDisc.parentElement?.classList.toggle("is-boosted", disc > 1); }
      if (elGold) { elGold.textContent = `${gold}%`; elGold.parentElement?.classList.toggle("is-boosted", gold > 100); }
      if (elDrop) { elDrop.textContent = `${drop}%`; elDrop.parentElement?.classList.toggle("is-boosted", drop > 100); }

      const boosts = [];
      if (exp > 1) boosts.push(`TNSM x${exp}`);
      if (disc > 1) boosts.push(`Đệ tử x${disc}`);
      if (gold > 100) boosts.push(`Vàng ${gold}%`);
      if (drop > 100) boosts.push(`Rơi đồ ${drop}%`);

      if (ribbon && ribbonPills) {
        if (boosts.length > 0) {
          ribbonPills.innerHTML = boosts.map((b) => `<span class="event-chip">${b}</span>`).join("");
          ribbon.hidden = false;
        } else {
          ribbon.hidden = true;
        }
      }
    } catch {
      if (dot) dot.className = "status-live-dot dot-offline";
      if (text) text.textContent = "Mất kết nối";
      if (onlineTag) onlineTag.hidden = true;
      if (ribbon) ribbon.hidden = true;
    }
  }

  // Live Download Metadata (/api/downloads)
  async function loadDownloadsMeta() {
    try {
      const response = await fetch("/api/downloads", { credentials: "same-origin" });
      if (!response.ok) return;
      const data = await response.json();
      applyDownloadCard("pc", data.pc);
      applyDownloadCard("android", data.android);
      applyIosCard(data.ios);
    } catch {
      // Keep fallback labels
    }
  }

  function applyIosCard(meta) {
    if (!meta) return;
    const badge = document.querySelector("#iosAvailBadge");
    const sizeEl = document.querySelector("#iosFileSize");
    const dateEl = document.querySelector("#iosFileDate");
    const dlBtn = document.querySelector("#iosDownloadBtn");

    if (sizeEl) sizeEl.textContent = meta.available ? formatBytes(meta.size_bytes) : "Chưa bật";
    if (dateEl) dateEl.textContent = meta.available ? formatDate(meta.updated_at_ms) : "--";
    if (badge) {
      badge.textContent = meta.available ? "Chơi ngay" : "Đang cập nhật";
      badge.className = `availability-badge ${meta.available ? "is-ready" : "is-missing"}`;
    }
    if (dlBtn) {
      dlBtn.classList.toggle("is-disabled", !meta.available);
      if (meta.url) dlBtn.href = meta.url;
    }
  }

  function applyDownloadCard(prefix, meta) {
    if (!meta) return;
    const badge = document.querySelector(`#${prefix}AvailBadge`);
    const nameEl = document.querySelector(`#${prefix}FileName`);
    const sizeEl = document.querySelector(`#${prefix}FileSize`);
    const dateEl = document.querySelector(`#${prefix}FileDate`);
    const shaEl = document.querySelector(`#${prefix}FileSha`);
    const copyBtn = document.querySelector(`#${prefix}CopyHashBtn`);
    const dlBtn = document.querySelector(`#${prefix}DownloadBtn`);

    if (nameEl) nameEl.textContent = meta.file_name || "--";
    if (sizeEl) sizeEl.textContent = meta.available ? formatBytes(meta.size_bytes) : "Chưa tải lên";
    if (dateEl) dateEl.textContent = meta.available ? formatDate(meta.updated_at_ms) : "--";
    if (badge) {
      badge.textContent = meta.available ? "Sẵn sàng tải" : "Đang cập nhật";
      badge.className = `availability-badge ${meta.available ? "is-ready" : "is-missing"}`;
    }
    if (shaEl) {
      if (meta.sha256 && meta.sha256.length >= 16) {
        shaEl.textContent = `${meta.sha256.slice(0, 12)}...${meta.sha256.slice(-8)}`;
        shaEl.title = meta.sha256;
      } else {
        shaEl.textContent = "--";
      }
    }
    if (copyBtn) {
      copyBtn.dataset.copyHash = meta.sha256 || "";
      copyBtn.disabled = !meta.sha256;
    }
    if (dlBtn) {
      dlBtn.classList.toggle("is-disabled", !meta.available);
    }
  }

  function detectPlatform() {
    const badge = document.querySelector("#detectedPlatformText");
    const ua = navigator.userAgent || "";
    const isIOS = /iPhone|iPad|iPod/i.test(ua)
      || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
    const isAndroid = /Android/i.test(ua);
    const isWindows = /Windows/i.test(ua);
    if (!badge) return;
    if (isIOS) {
      badge.textContent = "Đề xuất cho bạn · iPhone / iPad";
      document.querySelector("#iosDownloadCard")?.classList.add("recommended-platform");
    } else if (isAndroid) {
      badge.textContent = "Đề xuất cho bạn · Android APK";
      document.querySelector("#androidDownloadCard")?.classList.add("recommended-platform");
    } else if (isWindows) {
      badge.textContent = "Đề xuất cho bạn · Windows PC";
      document.querySelector("#pcDownloadCard")?.classList.add("recommended-platform");
    } else {
      badge.textContent = "Hỗ trợ đa nền tảng: Chọn bản PC, Android APK hoặc iOS Web App";
    }
  }

  function setMode(mode, updateHistory = true) {
    const register = mode === "register";
    modeSwitch?.classList.toggle("is-register", register);
    modeButtons.forEach((button) => {
      const isSelected = button.dataset.mode === mode;
      button.setAttribute("aria-selected", String(isSelected));
      button.classList.toggle("active", isSelected);
    });
    forms.forEach((form) => {
      form.hidden = form.dataset.form !== mode;
    });
    if (title) title.textContent = register ? "Tạo tài khoản mới" : "Chào mừng trở lại!";
    if (subtitle) {
      subtitle.textContent = register
        ? "Dùng chung tài khoản trên PC, Android và iOS."
        : "Đăng nhập bằng tài khoản trong game.";
    }
    clearMessage();
    if (updateHistory) {
      history.replaceState({}, "", register ? "/register" : "/login");
    }
  }

  function showMessage(text, kind = "error", targetEl = message) {
    if (!targetEl) return;
    targetEl.textContent = text;
    targetEl.className = `form-message is-${kind}`;
    targetEl.hidden = false;
  }

  function clearMessage(targetEl = message) {
    if (!targetEl) return;
    targetEl.hidden = true;
    targetEl.textContent = "";
    targetEl.className = "form-message";
  }

  function showToast(text) {
    if (!toast) return;
    clearTimeout(toastTimer);
    toast.textContent = text;
    toast.hidden = false;
    toastTimer = setTimeout(() => {
      toast.hidden = true;
    }, 2800);
  }

  async function copyToClipboard(text, successMsg = "") {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      showToast(successMsg || `Đã sao chép: ${text}`);
    } catch {
      const helper = document.createElement("textarea");
      helper.value = text;
      helper.setAttribute("readonly", "");
      helper.className = "clipboard-helper";
      document.body.append(helper);
      helper.select();
      document.execCommand("copy");
      helper.remove();
      showToast(successMsg || `Đã sao chép: ${text}`);
    }
  }

  async function submitForm(form) {
    if (!form.reportValidity()) return;
    const submit = form.querySelector("button[type='submit']");
    const originalSpan = submit.querySelector("span");
    const originalText = originalSpan ? originalSpan.textContent : "Đang xử lý";
    submit.disabled = true;
    if (originalSpan) originalSpan.textContent = "Đang xác thực...";
    clearMessage();
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 9000);
    try {
      const fd = new FormData(form);
      if (fd.has("confirm_password") && !fd.has("password_confirmation")) {
        fd.set("password_confirmation", fd.get("confirm_password"));
      }
      if (!fd.has("terms")) fd.set("terms", "on");

      const response = await fetch(form.action, {
        method: "POST",
        credentials: "same-origin",
        headers: {
          "Content-Type": "application/x-www-form-urlencoded;charset=UTF-8",
          "X-CSRF-Token": csrfToken,
        },
        body: new URLSearchParams(fd),
        signal: controller.signal,
      });
      const result = await response.json();
      if (!response.ok || !result.success) {
        throw new Error(result.error || "Không thể xử lý yêu cầu.");
      }
      if (form.dataset.form === "register") {
        const username = form.elements.username.value;
        form.reset();
        setMode("login");
        const loginUser = document.querySelector('[data-form="login"] input[name="username"]');
        if (loginUser) loginUser.value = username;
        showMessage(result.message || "Tạo tài khoản thành công! Vui lòng đăng nhập.", "success");
      } else {
        form.reset();
        await inspectSession();
        showToast(result.message || "Đăng nhập thành công!");
      }
    } catch (error) {
      const text = error.name === "AbortError"
        ? "Máy chủ phản hồi quá chậm. Vui lòng thử lại sau."
        : error.message;
      showMessage(text, "error");
    } finally {
      clearTimeout(timeout);
      submit.disabled = false;
      if (originalSpan) originalSpan.textContent = originalText;
    }
  }

  function showSession(data) {
    const username = data.username || "--";
    if (sessionName) sessionName.textContent = username;
    const avatar = document.querySelector("#sessionAvatarLetter");
    if (avatar) avatar.textContent = username.slice(0, 1).toUpperCase() || "★";
    if (sessionAddress && data.game_address) sessionAddress.textContent = data.game_address;

    const activeBadge = document.querySelector("#sessionActiveBadge");
    if (activeBadge) {
      activeBadge.textContent = data.active ? "Đã kích hoạt" : "Chưa kích hoạt";
      activeBadge.className = `badge-pill ${data.active ? "badge-emerald" : "badge-warn"}`;
    }
    const vipBadge = document.querySelector("#sessionVipBadge");
    if (vipBadge) {
      if (data.is_admin) {
        vipBadge.textContent = "ADMIN";
        vipBadge.hidden = false;
      } else if (Number(data.vip_level || 0) > 0) {
        vipBadge.textContent = `VIP ${data.vip_level}`;
        vipBadge.hidden = false;
      } else {
        vipBadge.hidden = true;
      }
    }

    const wgrid = document.querySelector("#warriorStatsGrid");
    const sub = document.querySelector("#sessionCharSubtitle");
    if (data.character && wgrid) {
      const c = data.character;
      document.querySelector("#wstatName").textContent = c.name || "--";
      document.querySelector("#wstatGender").textContent = `Hành tinh ${c.gender || "--"}`;
      document.querySelector("#wstatPower").textContent = formatNumber(c.power);
      document.querySelector("#wstatPotential").textContent = `TN: ${formatNumber(c.potential)}`;
      document.querySelector("#wstatGold").textContent = formatNumber(c.gold);
      document.querySelector("#wstatGems").textContent = `${formatNumber(c.gems)} ngọc`;
      document.querySelector("#wstatRuby").textContent = `Hồng ngọc: ${formatNumber(c.ruby)}`;
      wgrid.hidden = false;
      if (sub) sub.textContent = `Nhân vật ${c.name} • Sức mạnh ${formatNumber(c.power)}`;
    } else if (wgrid) {
      wgrid.hidden = true;
      if (sub) sub.textContent = "Tài khoản sẵn sàng — hãy vào game để tạo nhân vật!";
    }

    if (authCard) authCard.hidden = true;
    if (sessionCard) sessionCard.hidden = false;
  }

  function showAuth() {
    if (sessionCard) sessionCard.hidden = true;
    if (authCard) authCard.hidden = false;
  }

  async function inspectSession() {
    try {
      const response = await fetch("/api/me", { credentials: "same-origin" });
      const result = await response.json();
      if (result.authenticated) {
        showSession(result);
      } else {
        showAuth();
      }
    } catch {
      // Remain on login form
    }
  }

  async function submitChangePassword(form) {
    if (!form.reportValidity()) return;
    const msgEl = document.querySelector("#changePassMessage");
    const btn = form.querySelector("button[type='submit']");
    const span = btn?.querySelector("span");
    const orig = span?.textContent || "Cập nhật mật khẩu";
    clearMessage(msgEl);
    if (btn) btn.disabled = true;
    if (span) span.textContent = "Đang cập nhật...";
    try {
      const response = await fetch("/api/change-password", {
        method: "POST",
        credentials: "same-origin",
        headers: {
          "Content-Type": "application/x-www-form-urlencoded;charset=UTF-8",
          "X-CSRF-Token": csrfToken,
        },
        body: new URLSearchParams(new FormData(form)),
      });
      const result = await response.json();
      if (!response.ok || !result.success) {
        throw new Error(result.error || "Không thể đổi mật khẩu.");
      }
      form.reset();
      showMessage(result.message || "Đổi mật khẩu thành công!", "success", msgEl);
      showToast("Đã cập nhật mật khẩu mới!");
    } catch (err) {
      showMessage(err.message, "error", msgEl);
    } finally {
      if (btn) btn.disabled = false;
      if (span) span.textContent = orig;
    }
  }

  async function logout() {
    try {
      await fetch("/api/logout", {
        method: "POST",
        credentials: "same-origin",
        headers: { "X-CSRF-Token": csrfToken },
      });
    } finally {
      showAuth();
      setMode("login");
      showToast("Đã đăng xuất thành công");
    }
  }

  function updatePasswordStrength(input) {
    const value = input.value;
    let score = 0;
    if (value.length >= 8) score += 1;
    if (value.length >= 12) score += 1;
    if (/[a-z]/.test(value) && /[A-Z]/.test(value)) score += 1;
    if (/\d/.test(value) && /[^A-Za-z0-9]/.test(value)) score += 1;

    document.querySelector(".strength-track")?.setAttribute("data-strength", String(score));
    const ariaText = document.querySelector("#strengthAriaText");
    if (ariaText) {
      const labels = ["Chưa nhập", "Yếu (nên dài hơn)", "Trung bình", "Khá mạnh", "Rất an toàn"];
      ariaText.textContent = `Độ mạnh mật khẩu: ${labels[score]}`;
    }
  }

  function openTermsModal() {
    const modal = document.querySelector("#termsModalBackdrop");
    if (modal) modal.hidden = false;
  }
  function closeTermsModal() {
    const modal = document.querySelector("#termsModalBackdrop");
    if (modal) modal.hidden = true;
  }
  function openIosGuideModal() {
    const modal = document.querySelector("#iosGuideModalBackdrop");
    if (modal) modal.hidden = false;
  }
  function closeIosGuideModal() {
    const modal = document.querySelector("#iosGuideModalBackdrop");
    if (modal) modal.hidden = true;
  }

  // Bindings
  modeButtons.forEach((button) => {
    button.addEventListener("click", () => setMode(button.dataset.mode));
  });
  forms.forEach((form) => {
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      submitForm(form);
    });
  });
  document.querySelector("#changePasswordForm")?.addEventListener("submit", (event) => {
    event.preventDefault();
    submitChangePassword(event.currentTarget);
  });
  document.querySelector("#toggleChangePassBtn")?.addEventListener("click", (event) => {
    const form = document.querySelector("#changePasswordForm");
    const chev = document.querySelector("#changePassChev");
    if (!form) return;
    form.hidden = !form.hidden;
    event.currentTarget.setAttribute("aria-expanded", String(!form.hidden));
    if (chev) chev.textContent = form.hidden ? "▾" : "▴";
  });

  document.querySelectorAll("[data-password-toggle]").forEach((button) => {
    button.addEventListener("click", () => {
      const input = button.parentElement?.querySelector("input");
      if (!input) return;
      const showing = input.type === "text";
      input.type = showing ? "password" : "text";
      button.setAttribute("aria-label", showing ? "Hiện mật khẩu" : "Ẩn mật khẩu");
      button.setAttribute("aria-pressed", String(!showing));
    });
  });

  document.querySelector("[data-new-password]")?.addEventListener("input", (event) => {
    updatePasswordStrength(event.currentTarget);
  });

  addressButton?.addEventListener("click", () => copyToClipboard(gameAddress, `Đã sao chép: ${gameAddress}`));
  document.querySelectorAll("[data-copy-address]").forEach((button) => {
    button.addEventListener("click", () => copyToClipboard(gameAddress, `Đã sao chép: ${gameAddress}`));
  });
  document.querySelectorAll("[data-copy-hash]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const hash = btn.dataset.copyHash;
      if (hash) copyToClipboard(hash, "Đã sao chép mã SHA-256!");
    });
  });
  document.querySelector("[data-logout]")?.addEventListener("click", logout);

  document.querySelector("#openTermsBtn")?.addEventListener("click", openTermsModal);
  document.querySelector("#footerTermsBtn")?.addEventListener("click", openTermsModal);
  document.querySelector("#footerPrivacyBtn")?.addEventListener("click", openTermsModal);
  document.querySelector("#closeTermsModalBtn")?.addEventListener("click", closeTermsModal);
  document.querySelector("#agreeTermsBtn")?.addEventListener("click", closeTermsModal);
  document.querySelector("#termsModalBackdrop")?.addEventListener("click", (e) => {
    if (e.target.id === "termsModalBackdrop") closeTermsModal();
  });
  document.querySelector("#openIosGuideBtn")?.addEventListener("click", openIosGuideModal);
  document.querySelector("#closeIosGuideModalBtn")?.addEventListener("click", closeIosGuideModal);
  document.querySelector("#closeIosGuideFootBtn")?.addEventListener("click", closeIosGuideModal);
  document.querySelector("#iosGuideModalBackdrop")?.addEventListener("click", (e) => {
    if (e.target.id === "iosGuideModalBackdrop") closeIosGuideModal();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      closeTermsModal();
      closeIosGuideModal();
    }
  });

  window.addEventListener("popstate", () => {
    if (location.pathname === "/login" || location.pathname === "/register") {
      setMode(location.pathname === "/register" ? "register" : "login", false);
    }
  });

  // Boot
  setMode(location.pathname === "/register" ? "register" : "login", false);
  inspectSession();
  checkServerStatus();
  loadDownloadsMeta();
  detectPlatform();
  setInterval(checkServerStatus, 15000);
})();
