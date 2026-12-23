(() => {
  "use strict";

  const PAGE_SIZE = 24;
  const siteViews = [...document.querySelectorAll("section[data-site-view]")];
  const siteTabs = [...document.querySelectorAll("[data-site-tab]")];
  const farmSearch = document.querySelector("[data-farm-search]");
  const farmSort = document.querySelector("[data-farm-sort]");
  const farmFilters = [...document.querySelectorAll("[data-farm-filter]")];
  const farmGrid = document.querySelector("[data-farm-grid]");
  const farmLoading = document.querySelector("[data-farm-loading]");
  const farmEmpty = document.querySelector("[data-farm-empty]");
  const farmCount = document.querySelector("[data-farm-count]");
  const farmClear = document.querySelector("[data-farm-clear]");

  // Drawer elements
  const farmDrawer = document.querySelector("#farmDrawer");
  const farmDrawerBackdrop = document.querySelector("#farmDrawerBackdrop");
  const closeFarmDrawerBtn = document.querySelector("#closeFarmDrawerBtn");
  const drawerTitle = document.querySelector("#drawerTitle");
  const drawerSubtitle = document.querySelector("#drawerSubtitle");
  const drawerCategoryTag = document.querySelector("#drawerCategoryTag");
  const drawerBody = document.querySelector("#drawerBody");

  let sourceRecords = [];
  let visibleSources = [];
  let itemRecords = [];
  let farmLoaded = false;
  let farmLoadingPromise;
  let activeFilter = "map";
  let activeSort = "popular";
  let activeQuery = "";
  let lastFocusedCard = null;

  const news = id => document.getElementById(id);
  const dateVN = new Intl.DateTimeFormat("vi-VN", {
    timeZone: "Asia/Ho_Chi_Minh", hour:"2-digit",minute:"2-digit",day:"2-digit",month:"2-digit",year:"numeric"
  });
  function showSchedule(schedule) {
    const { start_sec: start, end_sec: end, enabled, now_sec: now } = schedule;
    const status = !enabled ? "Tạm dừng" : now < start ? "Sắp diễn ra" : now >= end + 60 ? "Đã kết thúc" : "Đang diễn ra";
    news("newsStatus").textContent = status;
    news("newsStatus").classList.toggle("is-live", status === "Đang diễn ra");
    news("newsDates").textContent = start && end ? dateVN.format(start*1000) + " – " + dateVN.format(end*1000) + "  ·  Giờ Việt Nam" : "Chờ cập nhật lịch";
  }
  async function loadEventNews() {
    const reload = news("newsReload"), page = news("newsPage"), loading = news("newsLoading");
    if (reload.disabled) return;
    reload.disabled = true;
    loading.hidden = false;
    loading.textContent = "Đang tải thông báo…";
    try {
      const res = await fetch("/api/events", { cache:"no-store" });
      if (!res.ok) throw Error();
      const post = await res.json();
      if (!post.published) {
        page.hidden = true;
        loading.textContent = "Chưa có thông báo sự kiện mới.";
        return;
      }
      showSchedule(post.schedule);
      news("newsTitle").textContent = post.title;
      news("newsIntro").textContent = post.summary;
      const article = news("newsArticle");
      article.replaceChildren();
      for (const paragraph of post.body.split(/\r?\n\s*\r?\n/)) {
        const lines = paragraph.split(/\r?\n/);
        if (lines.length > 1 && lines[0].length < 90) {
          const header = document.createElement("h3");
          header.textContent = lines.shift();
          article.append(header);
        }
        const text = document.createElement("p");
        text.textContent = lines.join("\n");
        article.append(text);
      }
      const card = news("newsCostumes");
      card.replaceChildren();
      ["Rengoku","Shinobu","Muichiro","Giyu","Tengen","Gyomei","Sanemi"].forEach((name, i) => {
        const figure = document.createElement("figure"), image = new Image(), caption = document.createElement("figcaption");
        image.src = "/assets/item-icon/" + (1833+i) + ".png";
        image.alt = "";
        caption.textContent = name;
        figure.append(image,caption);
        card.append(figure);
      });
      loading.hidden = true;
      page.hidden = false;
    } catch {
      page.hidden = true;
      loading.textContent = "Chưa tải được thông báo. Hãy bấm Cập nhật để thử lại.";
    } finally { reload.disabled = false; }
  }
  news("newsReload").addEventListener("click", loadEventNews);
  window.setInterval(() => {
    if (!document.hidden && !news("eventsView").hidden) loadEventNews();
  }, 60000);

  function siteViewFromPath(pathname) {
    if (pathname === "/events" || pathname === "/su-kien") return "events";
    if (pathname === "/farm") return "farm";
    if (pathname === "/download") return "download";
    return "account";
  }

  function setSiteView(view, updateHistory = true) {
    if (farmDrawer?.classList.contains("is-open")) closeDrawer();
    const selected = ["account", "events", "farm", "download"].includes(view) ? view : "account";
    siteViews.forEach((panel) => {
      panel.hidden = (panel.dataset.siteView !== selected);
    });
    siteTabs.forEach((tab) => {
      const isCurrent = tab.dataset.siteTab === selected;
      tab.classList.toggle("active", isCurrent);
      if (isCurrent) tab.setAttribute("aria-selected", "true");
      else tab.setAttribute("aria-selected", "false");
    });
    document.body.dataset.siteView = selected;
    document.title = {
      account: "Ngọc Rồng Chill - Tài khoản",
      events: "Sự kiện - Ngọc Rồng Chill",
      farm: "Cẩm nang Farm - Ngọc Rồng Chill",
      download: "Tải Game - Ngọc Rồng Chill",
    }[selected];

    if (updateHistory) {
      const urlMap = { account: document.querySelector('[data-mode="register"]')?.classList.contains("active") ? "/register" : "/login", events: "/events", farm: "/farm", download: "/download" };
      history.pushState({}, "", urlMap[selected]);
    }

    if (selected === "events") loadEventNews();
    if (selected === "farm") {
      loadFarmInfo();
      // Only focus search on desktop non-touch devices
      const isTouch = ('ontouchstart' in window) || (navigator.maxTouchPoints > 0);
      if (!isTouch) {
        setTimeout(() => farmSearch?.focus({ preventScroll: true }), 80);
      }
    }

    // Smooth scrolling respecting prefers-reduced-motion
    const prefersReducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    window.scrollTo({ top: 0, behavior: prefersReducedMotion ? "auto" : "smooth" });
  }

  function normalizeSearch(value) {
    return String(value)
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/đ/g, "d")
      .replace(/Đ/g, "D")
      .toLowerCase()
      .trim();
  }

  function formatRate(rate) {
    return rate != null && rate !== "" ? escapeHtml(String(rate)) : "Tỷ lệ chuẩn";
  }

  async function loadFarmInfo() {
    if (farmLoaded) return;
    if (farmLoadingPromise) return farmLoadingPromise;

    if (farmLoading) farmLoading.hidden = false;
    if (farmGrid) farmGrid.hidden = true;
    if (farmEmpty) farmEmpty.hidden = true;

    farmLoadingPromise = fetch("/api/farm-info", { credentials: "same-origin" })
      .then((res) => {
        if (!res.ok) throw new Error("Không thể tải thông tin farm.");
        return res.json();
      })
      .then((data) => {
        if (!Array.isArray(data.sources) && Array.isArray(data.maps)) {
          sourceRecords = [];
          const itemMap = new Map();

          data.maps.forEach(m => {
            const flatDrops = [];
            (m.drops || []).forEach(g => {
              (g.items || []).forEach(it => {
                flatDrops.push({
                  item_id: it.id,
                  item_name: it.name,
                  rate: g.rate,
                  quantity: g.quantity,
                  condition: g.condition,
                  group_label: g.label
                });
                if (!itemMap.has(it.id)) {
                  itemMap.set(it.id, { id: it.id, name: it.name, sources: [] });
                }
                itemMap.get(it.id).sources.push({
                  kind: "map",
                  title: m.name,
                  map_id: m.id,
                  map_name: m.name,
                  rate: g.rate,
                  condition: g.condition,
                  quantity: g.quantity,
                  group_label: g.label
                });
              });
            });
            sourceRecords.push({
              kind: "map",
              id: `map_${m.id}`,
              map_id: m.id,
              title: m.name,
              map_name: m.name,
              mobs: m.mobs || [],
              drops: flatDrops,
              drop_groups: m.drops || []
            });
          });

          (data.bosses || []).forEach(b => {
            const flatDrops = [];
            (b.drops || []).forEach(g => {
              (g.items || []).forEach(it => {
                flatDrops.push({
                  item_id: it.id,
                  item_name: it.name,
                  rate: g.rate,
                  quantity: g.quantity,
                  condition: g.condition,
                  group_label: g.label
                });
                if (!itemMap.has(it.id)) {
                  itemMap.set(it.id, { id: it.id, name: it.name, sources: [] });
                }
                itemMap.get(it.id).sources.push({
                  kind: "boss",
                  title: `${b.name} (Phase ${b.phase})`,
                  boss_id: b.id,
                  phase: b.phase,
                  map_name: (b.maps || []).map(x => x.name).join(', ') || 'Nhiều Map',
                  rate: g.rate,
                  condition: g.condition,
                  quantity: g.quantity,
                  group_label: g.label
                });
              });
            });
            sourceRecords.push({
              kind: "boss",
              id: `boss_${b.id}_${b.phase}`,
              boss_id: b.id,
              title: b.name,
              phase: b.phase,
              icon: b.icon,
              map_name: (b.maps || []).map(x => x.name).join(', ') || 'Nhiều Map',
              mobs: (b.notes || []).length ? b.notes : [`Phase ${b.phase}`],
              drops: flatDrops,
              drop_groups: b.drops || []
            });
          });

          itemRecords = Array.from(itemMap.values());
        } else {
          sourceRecords = Array.isArray(data.sources) ? data.sources : [];
          itemRecords = Array.isArray(data.items) ? data.items : [];
        }
        farmLoaded = true;

        const statMaps = document.querySelector('[data-farm-stat="maps"]');
        const statBosses = document.querySelector('[data-farm-stat="bosses"]');
        const statGroups = document.querySelector('[data-farm-stat="drop_groups"]');
        if (statMaps) statMaps.textContent = data.summary?.maps || sourceRecords.filter(s => s.kind === "map").length;
        if (statBosses) statBosses.textContent = data.summary?.bosses || sourceRecords.filter(s => s.kind === "boss").length;
        if (statGroups) statGroups.textContent = data.summary?.drop_groups || itemRecords.length;

        updateTabCounts();
        applyFiltersAndRender();
      })
      .catch((err) => {
        if (farmCount) farmCount.textContent = "Lỗi kết nối máy chủ";
        console.error(err);
      })
      .finally(() => {
        if (farmLoading) farmLoading.hidden = true;
      });

    return farmLoadingPromise;
  }

  function updateTabCounts() {
    const mapCount = sourceRecords.filter(s => s.kind === "map").length;
    const bossCount = sourceRecords.filter(s => s.kind === "boss").length;
    const itemCount = itemRecords.length;

    const mapBadge = document.querySelector('[data-farm-tab-count="map"]');
    const bossBadge = document.querySelector('[data-farm-tab-count="boss"]');
    const itemBadge = document.querySelector('[data-farm-tab-count="item"]');

    if (mapBadge) mapBadge.textContent = mapCount;
    if (bossBadge) bossBadge.textContent = bossCount;
    if (itemBadge) itemBadge.textContent = itemCount;
  }

  function applyFiltersAndRender() {
    const query = normalizeSearch(activeQuery);
    let list = [];

    if (activeFilter === "item") {
      list = itemRecords.filter(item => {
        if (!query) return true;
        return normalizeSearch(item.name).includes(query) ||
               String(item.id).includes(query) ||
               (item.sources && item.sources.some(s => normalizeSearch(s.title).includes(query)));
      });

      if (activeSort === "name_asc") {
        list.sort((a, b) => (a.name || "").localeCompare(b.name || ""));
      } else if (activeSort === "rate_high") {
        list.sort((a, b) => (b.sources?.length || 0) - (a.sources?.length || 0));
      }
    } else {
      list = sourceRecords.filter(source => {
        if (activeFilter === "map" && source.kind !== "map") return false;
        if (activeFilter === "boss" && source.kind !== "boss") return false;
        if (!query) return true;
        const matchTitle = normalizeSearch(source.title).includes(query);
        const matchMap = source.map_name && normalizeSearch(source.map_name).includes(query);
        const matchMobs = source.mobs && source.mobs.some(m => normalizeSearch(m).includes(query));
        const matchDrops = source.drops && source.drops.some(d => normalizeSearch(d.item_name).includes(query));
        return matchTitle || matchMap || matchMobs || matchDrops;
      });

      if (activeSort === "name_asc") {
        list.sort((a, b) => (a.title || "").localeCompare(b.title || ""));
      } else if (activeSort === "rate_high") {
        list.sort((a, b) => (b.drops?.length || 0) - (a.drops?.length || 0));
      }
    }

    renderGrid(list);
  }

  function renderGrid(list) {
    if (!farmGrid) return;
    visibleSources = activeFilter === "item" ? [] : list;

    if (farmClear) farmClear.hidden = !activeQuery;
    if (farmCount) {
      farmCount.textContent = `Tìm thấy ${list.length} kết quả`;
    }

    if (list.length === 0) {
      farmGrid.hidden = true;
      if (farmEmpty) farmEmpty.hidden = false;
      return;
    }

    if (farmEmpty) farmEmpty.hidden = true;
    farmGrid.hidden = false;

    if (activeFilter === "item") {
      farmGrid.innerHTML = list.map(item => `
        <article class="farm-card item-card" tabindex="0" role="button" data-open-item="${item.id}" aria-label="Xem chi tiết ${escapeHtml(item.name)}">
          <div class="card-top">
            <div class="item-icon-frame">
              <img src="/assets/item-icon/${item.id}.png" alt="" data-farm-img>
              <span>${item.id}</span>
            </div>
            <div class="card-titles">
              <h3 class="card-name">${escapeHtml(item.name)}</h3>
              <small class="card-subtitle">ID Vật phẩm: ${item.id}</small>
            </div>
            <span class="card-tag tag-item">${item.sources?.length || 0} Nơi rơi</span>
          </div>
          <div class="card-drop-preview">
            ${(item.sources || []).slice(0, 3).map(s => `<span class="preview-chip">${escapeHtml(s.title)}</span>`).join('')}
            ${(item.sources?.length || 0) > 3 ? `<span class="preview-chip chip-more">+${item.sources.length - 3}</span>` : ''}
          </div>
          <div class="card-footer">
            <span>Nhấn để xem chi tiết tỷ lệ rơi</span>
            <span class="card-arrow">→</span>
          </div>
        </article>
      `).join('');
    } else {
      farmGrid.innerHTML = list.map((source, index) => {
        const isBoss = source.kind === "boss";
        const drops = source.drops || [];
        return `
          <article class="farm-card ${isBoss ? 'boss-card-theme' : 'map-card-theme'}" tabindex="0" role="button" data-open-source="${index}" aria-label="Xem chi tiết ${escapeHtml(source.title)}">
            <div class="card-top">
              <div class="source-icon-badge ${isBoss ? 'badge-boss' : 'badge-map'}">
                <span class="badge-fallback">${isBoss ? '<svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6l5 4 4-6 4 6 5-4-2 12H5ZM6 21h12"/></svg>' : '<svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 6Q7 3 2 5v14q5-2 10 1 5-3 10-1V5q-5-2-10 1v14"/></svg>'}</span>
                ${isBoss && source.icon ? `<img src="${escapeHtml(source.icon)}?v=x4" alt="" loading="lazy" data-farm-img>` : ''}
              </div>
              <div class="card-titles">
                <h3 class="card-name">${escapeHtml(source.title)}</h3>
                <small class="card-subtitle">${escapeHtml(source.map_name || `Map ID: ${source.map_id}`)}</small>
              </div>
              <span class="card-tag ${isBoss ? 'tag-boss' : 'tag-map'}">${isBoss ? 'BOSS' : 'MAP'}</span>
            </div>

            <div class="card-mobs-row">
              ${(source.mobs || []).slice(0, 3).map(m => `<span class="mob-pill">${escapeHtml(m)}</span>`).join('')}
            </div>

            <div class="card-drop-preview">
              ${drops.slice(0, 3).map(d => `
                <span class="preview-item-chip">
                  <img src="/assets/item-icon/${d.item_id}.png" alt="" data-farm-img>
                  <span>${escapeHtml(d.item_name || `Item ${d.item_id}`)}</span>
                  <strong>${formatRate(d.rate)}</strong>
                </span>
              `).join('')}
              ${drops.length > 3 ? `<span class="preview-chip chip-more">+${drops.length - 3} món khác</span>` : ''}
            </div>

            <div class="card-footer">
              <span>Tỷ lệ và điều kiện rơi</span>
              <span class="card-arrow">→</span>
            </div>
          </article>
        `;
      }).join('');
    }
  }

  function openSourceDrawer(source, triggerElem) {
    lastFocusedCard = triggerElem;
    drawerCategoryTag.textContent = source.kind === "boss" ? "VẬT PHẨM TỪ BOSS" : "VẬT PHẨM THEO BẢN ĐỒ";
    drawerTitle.textContent = source.title;
    drawerSubtitle.textContent = `${source.map_name || `Map ID: ${source.map_id}`} • ${(source.drops || []).length} vật phẩm rơi`;

    const mobsHtml = (source.mobs || []).length ? `
      <div class="drawer-section">
        <h4>Quái vật &amp; Boss xuất hiện</h4>
        <div class="drawer-chip-row">
          ${source.mobs.map(m => `<span class="drawer-chip">${escapeHtml(m)}</span>`).join('')}
        </div>
      </div>
    ` : '';

    const drops = source.drops || [];
    const dropsHtml = drops.length ? `
      <div class="drawer-section">
        <h4>Danh sách vật phẩm rơi &amp; Tỷ lệ</h4>
        <div class="drawer-drops-table">
          ${drops.map(d => `
            <div class="drawer-drop-row">
              <div class="dd-left">
                <img src="/assets/item-icon/${d.item_id}.png" alt="" data-farm-img>
                <div>
                  <strong>${escapeHtml(d.item_name || `Vật phẩm #${d.item_id}`)}</strong>
                  <small>ID: ${d.item_id} ${d.condition ? `• Điều kiện: ${escapeHtml(d.condition)}` : ''}</small>
                </div>
              </div>
              <div class="dd-right">
                <span class="dd-rate-badge">${formatRate(d.rate)}</span>
                <small>${d.min_qty ? `SL: ${d.min_qty} - ${d.max_qty}` : 'SL: 1'}</small>
              </div>
            </div>
          `).join('')}
        </div>
      </div>
    ` : '<div class="drawer-section"><p>Không có vật phẩm rơi đặc biệt.</p></div>';

    drawerBody.innerHTML = mobsHtml + dropsHtml;
    farmDrawer.classList.add("is-open");
    farmDrawer.setAttribute("aria-hidden", "false");
    farmDrawerBackdrop.hidden = false;
    closeFarmDrawerBtn?.focus();
  }

  function openItemDrawer(item, triggerElem) {
    lastFocusedCard = triggerElem;
    drawerCategoryTag.textContent = "NƠI RƠI VẬT PHẨM";
    drawerTitle.textContent = item.name;
    drawerSubtitle.textContent = `ID Vật phẩm: ${item.id} • Có tại ${(item.sources || []).length} địa điểm`;

    const sources = item.sources || [];
    const html = `
      <div class="drawer-section">
        <div class="drawer-item-hero">
          <img src="/assets/item-icon/${item.id}.png" alt="" data-farm-img>
          <div>
            <h3>${escapeHtml(item.name)}</h3>
            <small>Mã template: ${item.id}</small>
          </div>
        </div>
      </div>
      <div class="drawer-section">
        <h4>Các nơi rơi vật phẩm này</h4>
        <div class="drawer-drops-table">
          ${sources.map(s => `
            <div class="drawer-drop-row">
              <div class="dd-left">
                <span class="dd-pin-icon">📍</span>
                <div>
                  <strong>${escapeHtml(s.title)}</strong>
                  <small>${escapeHtml(s.map_name || 'Toàn bản đồ')}</small>
                </div>
              </div>
              <div class="dd-right">
                <span class="dd-rate-badge">${formatRate(s.rate)}</span>
              </div>
            </div>
          `).join('')}
        </div>
      </div>
    `;

    drawerBody.innerHTML = html;
    farmDrawer.classList.add("is-open");
    farmDrawer.setAttribute("aria-hidden", "false");
    farmDrawerBackdrop.hidden = false;
    closeFarmDrawerBtn?.focus();
  }

  function closeDrawer() {
    farmDrawer.classList.remove("is-open");
    farmDrawer.setAttribute("aria-hidden", "true");
    farmDrawerBackdrop.hidden = true;
    lastFocusedCard?.focus();
  }

  function escapeHtml(str) {
    if (!str) return "";
    return String(str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  // Event Listeners
  siteTabs.forEach((tab) => {
    tab.addEventListener("click", (e) => {
      e.preventDefault();
      setSiteView(tab.dataset.siteTab);
    });
  });

  document.querySelectorAll("[data-site-tab-link]").forEach((link) => {
    link.addEventListener("click", (e) => {
      e.preventDefault();
      setSiteView(link.dataset.siteTabLink);
    });
  });

  // Filter Buttons
  farmFilters.forEach((btn) => {
    btn.addEventListener("click", () => {
      farmFilters.forEach(b => {
        b.classList.remove("active");
        b.setAttribute("aria-selected", "false");
      });
      btn.classList.add("active");
      btn.setAttribute("aria-selected", "true");
      activeFilter = btn.dataset.farmFilter;
      applyFiltersAndRender();
    });
  });

  // Sort
  farmSort?.addEventListener("change", (e) => {
    activeSort = e.target.value;
    applyFiltersAndRender();
  });

  // Search input debouncing
  let searchTimer;
  farmSearch?.addEventListener("input", (e) => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      activeQuery = e.target.value;
      applyFiltersAndRender();
    }, 180);
  });

  farmClear?.addEventListener("click", () => {
    if (farmSearch) farmSearch.value = "";
    activeQuery = "";
    applyFiltersAndRender();
  });

  // Suggestion chips
  document.querySelectorAll("[data-suggest]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const term = btn.dataset.suggest;
      if (farmSearch) farmSearch.value = term;
      activeQuery = term;
      applyFiltersAndRender();
    });
  });

  document.querySelector("[data-farm-reset]")?.addEventListener("click", () => {
    if (farmSearch) farmSearch.value = "";
    activeQuery = "";
    applyFiltersAndRender();
  });

  // Grid Card click delegation
  farmGrid?.addEventListener("click", (e) => {
    const sourceCard = e.target.closest("[data-open-source]");
    if (sourceCard) {
      const idx = Number(sourceCard.dataset.openSource);
      if (visibleSources[idx]) openSourceDrawer(visibleSources[idx], sourceCard);
      return;
    }
    const itemCard = e.target.closest("[data-open-item]");
    if (itemCard) {
      const id = Number(itemCard.dataset.openItem);
      const item = itemRecords.find(i => i.id === id);
      if (item) openItemDrawer(item, itemCard);
    }
  });

  farmGrid?.addEventListener("keydown", (e) => {
    if (e.key === "Enter" || e.key === " ") {
      const card = e.target.closest(".farm-card");
      if (card) {
        e.preventDefault();
        card.click();
      }
    }
  });

  closeFarmDrawerBtn?.addEventListener("click", closeDrawer);
  farmDrawerBackdrop?.addEventListener("click", closeDrawer);

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && farmDrawer.classList.contains("is-open")) {
      closeDrawer();
    }
    if (e.key === "/" && document.body.dataset.siteView === "farm" && document.activeElement !== farmSearch) {
      e.preventDefault();
      farmSearch?.focus();
    }
  });

  // Reveal crisp avatar and hide missing farm icons without inline handlers (CSP-safe)
  document.addEventListener("load", (e) => {
    const target = e.target;
    if (target instanceof HTMLImageElement && target.hasAttribute("data-farm-img")) {
      target.closest(".source-icon-badge")?.classList.add("has-avatar");
    }
  }, true);

  document.addEventListener("error", (e) => {
    const target = e.target;
    if (target instanceof HTMLImageElement && target.hasAttribute("data-farm-img")) {
      target.hidden = true;
    }
  }, true);

  // Back/forward browser navigation
  window.addEventListener("popstate", () => {
    setSiteView(siteViewFromPath(location.pathname), false);
  });

  // Initial routing
  setSiteView(siteViewFromPath(location.pathname), false);
})();
