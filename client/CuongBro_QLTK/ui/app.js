import { NRO_MAP_GROUPS, ALL_MAPS, formatMapLabel } from './maps.js';

const tauri = window.__TAURI__;
const invoke = (cmd, args = {}) => tauri.core.invoke(cmd, args);
const listen = (event, cb) => tauri.event.listen(event, cb);

let snapshot = null;
const selectedIds = new Set();
let activeGroup = 'ALL';
let activePlanet = 'ALL';
let activeInvContainer = 'inventory';
let activeInvAccountId = '';
let activeInvFilter = 'all';
let activeWhAccountId = null; // null = ALL accounts, string = single account Show
let activeWhFilter = 'all';
let settingsHydrated = false;
let setupTableDirty = false;

// ---------- Formatting Helpers ----------
function fmtCompact(n) {
  const v = Number(n || 0);
  const abs = Math.abs(v);
  if (abs >= 1_000_000_000) return `${(v / 1_000_000_000).toFixed(2).replace(/\.00$/, '')} tỷ`;
  if (abs >= 1_000_000) return `${(v / 1_000_000).toFixed(2).replace(/\.00$/, '')} tr`;
  if (abs >= 1_000) return `${(v / 1_000).toFixed(1).replace(/\.0$/, '')}k`;
  return v.toLocaleString('vi-VN');
}

function fmtExact(n) {
  return Number(n || 0).toLocaleString('vi-VN');
}

function esc(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function toast(msg, isError = false) {
  const stack = document.getElementById('toast-stack');
  const el = document.createElement('div');
  el.className = `toast${isError ? ' err' : ''}`;
  el.textContent = msg;
  stack.appendChild(el);
  setTimeout(() => el.remove(), 3200);
}

function targetAccountIds(fallbackAllOnline = false) {
  if (selectedIds.size > 0) return Array.from(selectedIds);
  if (fallbackAllOnline && snapshot) {
    return snapshot.accounts
      .filter((a) => a.live.ipc_connected)
      .map((a) => a.id);
  }
  return [];
}

function parseIds(raw) {
  return raw
    .split(/[\s,;]+/)
    .map((s) => parseInt(s.trim(), 10))
    .filter((n) => Number.isFinite(n) && n >= 0 && n <= 32767);
}

function parseNames(raw) {
  return raw
    .split(/[,;\n]+/)
    .map((s) => s.trim())
    .filter(Boolean);
}

// ---------- Rendering ----------
function renderAll(snap) {
  snapshot = snap;
  // Prune deleted IDs from selection
  const valid = new Set(snap.accounts.map((a) => a.id));
  for (const id of Array.from(selectedIds)) {
    if (!valid.has(id)) selectedIds.delete(id);
  }

  // Sidebar IPC & Summary Strip
  document.getElementById('ipc-status').textContent = `IPC Local :${snap.ipc_port}`;
  document.getElementById('selection-summary').textContent = `Đang chọn: ${selectedIds.size} tài khoản`;
  document.getElementById('fleet-target-badge').textContent =
    selectedIds.size > 0
      ? `${selectedIds.size} acc đã chọn`
      : `Tự chọn ${snap.summary.online_accounts} acc online`;

  document.getElementById('sum-online').textContent =
    `${snap.summary.online_accounts} / ${snap.summary.total_accounts} online`;
  document.getElementById('sum-gold').textContent = fmtCompact(snap.summary.total_gold);
  document.getElementById('sum-bars').textContent = fmtExact(snap.summary.total_gold_bars);
  document.getElementById('sum-gems').textContent = fmtCompact(snap.summary.total_gems);
  document.getElementById('sum-ruby').textContent = fmtCompact(snap.summary.total_ruby);
  document.getElementById('sum-power').textContent = fmtCompact(snap.summary.total_power);
  document.getElementById('sum-yadrat').textContent = `${fmtExact(snap.summary.total_yadrat_points)}${
    snap.summary.total_yadrat_costumes > 0 ? ` • CT:${snap.summary.total_yadrat_costumes}` : ''
  }`;
  document.getElementById('sum-skh').textContent = `${snap.summary.total_skh_items} SKH / ${snap.summary.total_god_items} ĐTL`;

  renderGroupChips();
  renderAccountsTable();
  if (!setupTableDirty) renderSetupTable();
  renderFarmStatusTable();
  renderSpottedBossesTable();
  renderInventoryPanel();
  renderTradeReceiverSelect();
  renderDropPresets();
  if (document.getElementById('modal-warehouse').classList.contains('open')) {
    renderWarehouseModal();
  }

  if (!settingsHydrated) {
    hydrateSettingsForm(snap.settings);
    settingsHydrated = true;
  }
}

function renderGroupChips() {
  const wrap = document.getElementById('group-filter-chips');
  const groups = ['ALL', ...snapshot.groups];
  wrap.innerHTML = groups
    .map((g) => {
      const count =
        g === 'ALL'
          ? snapshot.accounts.length
          : snapshot.accounts.filter((a) => a.group === g).length;
      return `<button class="chip ${activeGroup === g ? 'active' : ''}" data-group="${esc(g)}">${
        g === 'ALL' ? 'Tất cả' : esc(g)
      } (${count})</button>`;
    })
    .join('');
}

function filteredAccounts() {
  const q = document.getElementById('search-accounts').value.trim().toLowerCase();
  return snapshot.accounts.filter((a) => {
    if (activeGroup !== 'ALL' && a.group !== activeGroup) return false;
    if (!q) return true;
    return (
      a.username.toLowerCase().includes(q) ||
      a.label.toLowerCase().includes(q) ||
      a.assets.character_name.toLowerCase().includes(q) ||
      a.note.toLowerCase().includes(q) ||
      a.group.toLowerCase().includes(q)
    );
  });
}

function renderAccountsTable() {
  const tbody = document.getElementById('accounts-tbody');
  const rows = filteredAccounts();
  if (rows.length === 0) {
    tbody.innerHTML = `<tr><td colspan="10" class="empty-state">Chưa có tài khoản nào. Bấm <b>+ Thêm Tài Khoản</b> hoặc <b>Nhập Loạt</b> để bắt đầu quản lý!</td></tr>`;
    return;
  }

  tbody.innerHTML = rows
    .map((a) => {
      const checked = selectedIds.has(a.id);
      const isGame = a.live.ipc_connected && a.live.screen === 'Game';
      let statusBadge = `<span class="badge badge-offline"><span class="dot gray"></span>Offline</span>`;
      if (isGame) {
        statusBadge = a.live.dead
          ? `<span class="badge badge-loading"><span class="dot red"></span>Đã chết</span>`
          : `<span class="badge badge-online"><span class="dot green"></span>Online</span>`;
        if (a.live.mods.auto_attack) {
          statusBadge += ` <span class="badge badge-farm">Tàn sát</span>`;
        }
        if (a.live.mods.auto_goback) {
          statusBadge += ` <span class="badge badge-group">Goback</span>`;
        }
        if (a.live.mods.bo_mong_enabled) {
          statusBadge += ` <span class="badge badge-loading" title="${esc(a.live.mods.bo_mong_status)}">Bò Mộng</span>`;
        }
      } else if (a.live.running) {
        statusBadge = `<span class="badge badge-loading"><span class="dot amber"></span>${esc(
          a.live.screen || 'Đang vào...'
        )}</span>`;
      }

      const charName = a.assets.character_name || a.label || a.username;
      const mapText = isGame
        ? `${formatMapLabel(a.live.map_id, a.live.map_name)} • Khu ${a.live.zone_id}`
        : a.assets.updated_at_ms > 0
        ? `${formatMapLabel(a.assets.map_id, a.assets.map_name)} • Khu ${a.assets.zone_id}`
        : '<span class="acc-sub">—</span>';

      const xmapNote =
        isGame && a.live.mods.pending_goto_map !== null
          ? `<div class="acc-sub" style="color:#fbbf24;">→ Đi map ${a.live.mods.pending_goto_map}${
              a.live.mods.pending_goto_zone !== null ? ` khu ${a.live.mods.pending_goto_zone}` : ''
            }</div>`
          : '';

      const hpPct = a.live.max_hp > 0 ? Math.min(100, Math.round((a.live.hp * 100) / a.live.max_hp)) : 0;
      const mpPct = a.live.max_mp > 0 ? Math.min(100, Math.round((a.live.mp * 100) / a.live.max_mp)) : 0;
      const bars = isGame
        ? `<div class="bars-col">
            <div class="mini-bar hp" title="HP: ${fmtExact(a.live.hp)}/${fmtExact(a.live.max_hp)}"><div style="width:${hpPct}%"></div></div>
            <div class="mini-bar mp" title="KI: ${fmtExact(a.live.mp)}/${fmtExact(a.live.max_mp)}"><div style="width:${mpPct}%"></div></div>
            <div class="acc-sub">${hpPct}% / ${mpPct}%</div>
          </div>`
        : `<span class="acc-sub">—</span>`;

      const setupText =
        a.setup.map_id !== null
          ? `${formatMapLabel(a.setup.map_id)}${a.setup.zone_id !== null ? ` • K${a.setup.zone_id}` : ''}${
              a.setup.auto_goback ? ' • 🔁' : ''
            }`
          : '<span class="acc-sub">Chưa đặt</span>';

      const loginBtn = a.live.running
        ? `<button class="btn btn-sm btn-cyan" data-act="focus" data-id="${a.id}" title="Đưa cửa sổ lên trước">👁 Hiện</button>
           <button class="btn btn-sm btn-danger" data-act="close" data-id="${a.id}" title="Đóng game">✕</button>`
        : `<button class="btn btn-sm btn-green" data-act="login" data-id="${a.id}">▶ Đăng nhập</button>`;

      return `<tr class="${checked ? 'selected-row' : ''}">
        <td><input type="checkbox" class="row-chk" data-id="${a.id}" ${checked ? 'checked' : ''} /></td>
        <td>${statusBadge}</td>
        <td>
          <div class="acc-name">${esc(charName)}</div>
          <div class="acc-sub">${esc(a.username)} • ${a.server_host ? `${esc(a.server_host)}:${a.server_port}` : 'Máy chủ của game'}${
            a.proxy ? ` • <span style="color:#38bdf8;" title="${esc(a.proxy)}">🌐 Proxy</span>` : ''
          }</div>
        </td>
        <td><span class="badge badge-group">${esc(a.group)}</span></td>
        <td><div>${mapText}</div>${xmapNote}</td>
        <td>${bars}</td>
        <td>
          <div class="assets-cell">
            <span><b style="color:#fbbf24;">${fmtCompact(a.assets.gold)}</b> vàng • <b style="color:#fde68a;">${fmtExact(a.assets.gold_bars)}</b> thỏi</span>
            <span><b style="color:#4ade80;">${fmtCompact(a.assets.gems)}</b> ngọc • <b style="color:#fb7185;">${fmtCompact(a.assets.ruby)}</b> hồng</span>
            ${
              a.assets.yadrat_points > 0 || a.assets.yadrat_costumes > 0
                ? `<span><b style="color:#c084fc;">Yadrat: ${fmtExact(a.assets.yadrat_points)}</b>${
                    a.assets.yadrat_costumes > 0 ? ` • CT: ${a.assets.yadrat_costumes}` : ''
                  }</span>`
                : ''
            }
          </div>
        </td>
        <td>
          <div class="acc-name" style="color:#7dd3fc;">${fmtCompact(a.assets.power)}</div>
          ${a.assets.have_pet ? `<div class="acc-sub">Đệ: ${fmtCompact(a.assets.pet_power)}</div>` : ''}
        </td>
        <td><div class="acc-sub" style="color:#e2e8f0;">${setupText}</div></td>
        <td>
          <div class="row-actions" style="justify-content:flex-end;">
            ${loginBtn}
            <button class="btn btn-sm btn-violet" data-act="show" data-id="${a.id}" title="Show chi tiết toàn bộ đồ túi + mặc + rương & SKH">👁 Show</button>
            <button class="btn btn-sm" data-act="bag" data-id="${a.id}" title="Mở tab Hành trang & Vứt đồ">🎒</button>
            <button class="btn btn-sm" data-act="edit" data-id="${a.id}" title="Sửa tài khoản">✎</button>
            <button class="btn btn-sm btn-danger" data-act="delete" data-id="${a.id}" title="Xóa khỏi danh sách">🗑</button>
          </div>
        </td>
      </tr>`;
    })
    .join('');

  const chkAll = document.getElementById('chk-select-all');
  chkAll.checked = rows.length > 0 && rows.every((r) => selectedIds.has(r.id));
}

function mapOptionsHtml(selectedId) {
  let html = `<option value="">-- Chưa chọn map --</option>`;
  for (const g of NRO_MAP_GROUPS) {
    html += `<optgroup label="${esc(g.name)}">`;
    for (const m of g.maps) {
      const sel = Number(selectedId) === m.id && selectedId !== null && selectedId !== '' ? 'selected' : '';
      html += `<option value="${m.id}" ${sel}>[${m.id}] ${esc(m.name)}</option>`;
    }
    html += `</optgroup>`;
  }
  return html;
}

function renderSetupTable() {
  const tbody = document.getElementById('setup-tbody');
  if (!snapshot || snapshot.accounts.length === 0) {
    tbody.innerHTML = `<tr><td colspan="11" class="empty-state">Chưa có tài khoản để cài đặt khu up.</td></tr>`;
    return;
  }
  tbody.innerHTML = snapshot.accounts
    .map((a) => {
      const name = a.assets.character_name || a.label || a.username;
      return `<tr data-setup-id="${a.id}">
        <td>
          <div class="acc-name">${esc(name)}</div>
          <div class="acc-sub">${esc(a.username)} (${esc(a.group)})</div>
        </td>
        <td><select class="setup-map" style="width:100%;min-width:170px;">${mapOptionsHtml(a.setup.map_id)}</select></td>
        <td><input type="number" class="setup-zone" min="0" max="50" style="width:68px;" value="${a.setup.zone_id ?? ''}" placeholder="Khu" /></td>
        <td><input type="number" class="setup-x" style="width:74px;" value="${a.setup.x ?? ''}" placeholder="X" /></td>
        <td><input type="number" class="setup-y" style="width:74px;" value="${a.setup.y ?? ''}" placeholder="Y" /></td>
        <td style="text-align:center;"><input type="checkbox" class="setup-farm" ${a.setup.auto_farm ? 'checked' : ''} /></td>
        <td style="text-align:center;"><input type="checkbox" class="setup-skill-rot" ${a.setup.auto_skill_rotation ? 'checked' : ''} /></td>
        <td style="text-align:center;"><input type="checkbox" class="setup-pick" ${a.setup.auto_pick ? 'checked' : ''} /></td>
        <td style="text-align:center;"><input type="checkbox" class="setup-goback" ${a.setup.auto_goback ? 'checked' : ''} /></td>
        <td style="text-align:center;"><input type="checkbox" class="setup-lite" ${a.setup.lite_mode ? 'checked' : ''} /></td>
        <td style="text-align:right;">
          <div class="row-actions" style="justify-content:flex-end;">
            <button class="btn btn-sm btn-primary btn-save-setup" data-id="${a.id}">💾 Lưu</button>
            <button class="btn btn-sm btn-cyan btn-go-setup-one" data-id="${a.id}" title="Cho acc này đi ngay">🚀</button>
          </div>
        </td>
      </tr>`;
    })
    .join('');
}

function renderFarmStatusTable() {
  const tbody = document.getElementById('farm-status-tbody');
  const online = snapshot.accounts.filter((a) => a.live.ipc_connected);
  if (online.length === 0) {
    tbody.innerHTML = `<tr><td colspan="7" class="empty-state">Chưa có cửa sổ game nào đang kết nối IPC.</td></tr>`;
    return;
  }
  tbody.innerHTML = online
    .map((a) => {
      const m = a.live.mods;
      const lite = m.hide_background && m.reduce_effects;
      return `<tr>
        <td><b>${esc(a.assets.character_name || a.username)}</b></td>
        <td>${formatMapLabel(a.live.map_id, a.live.map_name)} • K${a.live.zone_id}</td>
        <td>${m.auto_attack ? '<span class="badge badge-online">BẬT</span>' : '<span class="badge badge-offline">Tắt</span>'}</td>
        <td>${m.auto_pick ? '<span class="badge badge-online">BẬT</span>' : '<span class="badge badge-offline">Tắt</span>'}</td>
        <td>${lite ? '<span class="badge badge-group">Siêu nhẹ</span>' : '<span class="badge badge-offline">Thường</span>'}</td>
        <td>${m.auto_bean_hp_percent}% / ${m.auto_bean_mp_percent}%</td>
        <td><b style="color:#fbbf24;">${fmtExact(a.live.mobs_killed)}</b></td>
      </tr>`;
    })
    .join('');
}

// ---------- SKH Classification & Warehouse Helpers ----------
function itemMatchesFilter(it, filter) {
  if (filter === 'skh') return !!it.is_skh;
  if (filter === 'god') return !!it.is_god;
  if (filter === 'star4') return Number(it.stars || 0) >= 4;
  if (filter === 'spl') return Number(it.spl_stars || 0) > 0;
  if (filter === 'yadrat') return it.template_id === 590 || (it.template_id >= 592 && it.template_id <= 594);
  return true;
}

function itemBadgesHtml(it) {
  const tags = [];
  if (it.is_skh) tags.push(`<span class="tag-skh">SKH: ${esc(it.skh_set_name || 'Kích Hoạt')}</span>`);
  if (it.is_god) tags.push(`<span class="tag-god">Thần Linh</span>`);
  if (it.stars > 0) tags.push(`<span class="tag-star">${it.stars}★</span>`);
  if (it.spl_stars > 0) tags.push(`<span class="tag-spl">SPL ${it.spl_stars}★</span>`);
  if (it.upgrade_level > 0) tags.push(`<span class="tag-star">+${it.upgrade_level}</span>`);
  return tags.join(' ');
}

function renderSkhSummaryHtml(entries) {
  const bySet = new Map();
  let godCount = 0;
  let star4Count = 0;
  let splCount = 0;
  for (const it of entries) {
    if (it.is_god) godCount++;
    if (it.stars >= 4) star4Count++;
    if (it.spl_stars > 0) splCount++;
    if (!it.is_skh) continue;
    const setName = it.skh_set_name || 'Kích Hoạt';
    if (!bySet.has(setName)) bySet.set(setName, { Áo: 0, Quần: 0, Găng: 0, Giày: 0, Rađa: 0, Khác: 0 });
    const rec = bySet.get(setName);
    const k = rec[it.slot_kind] !== undefined ? it.slot_kind : 'Khác';
    rec[k]++;
  }
  if (bySet.size === 0 && godCount === 0 && star4Count === 0 && splCount === 0) return '';

  const rows = [];
  rows.push(
    `<div class="skh-set-row"><b style="color:#fbbf24;">Tổng quan đồ VIP:</b>
      <span class="tag-skh">SKH: ${Array.from(bySet.values()).reduce((s, r) => s + Object.values(r).reduce((a, b) => a + b, 0), 0)} món</span>
      <span class="tag-god">Thần Linh: ${godCount}</span>
      <span class="tag-star">Từ 4★+: ${star4Count}</span>
      <span class="tag-spl">Có SPL: ${splCount}</span>
    </div>`
  );
  const slotOrder = ['Áo', 'Quần', 'Găng', 'Giày', 'Rađa', 'Khác'];
  for (const [setName, counts] of bySet.entries()) {
    const parts = slotOrder
      .filter((k) => counts[k] > 0)
      .map((k) => (counts[k] > 1 ? `${k} (${counts[k]})` : k));
    const fullSets = Math.min(counts.Áo, counts.Quần, counts.Găng, counts.Giày, counts.Rađa);
    const fullBadge = fullSets > 0 ? ` <span class="tag-spl">✔ Đủ ${fullSets} bộ (5/5)</span>` : '';
    rows.push(
      `<div class="skh-set-row"><span class="tag-skh">Set ${esc(setName)}</span><span>[${esc(parts.join(', '))}]</span>${fullBadge}</div>`
    );
  }
  return rows.join('');
}

function collectAccountItems(acc, container) {
  const mapList = (list, locLabel, locKey) =>
    (list || []).map((it) => ({ ...it, _locLabel: locLabel, _locKey: locKey, _acc: acc }));
  if (container === 'all') {
    return [
      ...mapList(acc.assets.inventory, 'Túi', 'inventory'),
      ...mapList(acc.assets.equipment, 'Mặc', 'equipment'),
      ...mapList(acc.assets.box_items, 'Rương', 'box_items'),
    ];
  }
  const label = container === 'inventory' ? 'Túi' : container === 'equipment' ? 'Mặc' : 'Rương';
  return mapList(acc.assets[container], label, container);
}

function renderWarehouseModal() {
  if (!snapshot) return;
  const titleEl = document.getElementById('modal-wh-title');
  const accounts = activeWhAccountId
    ? snapshot.accounts.filter((a) => a.id === activeWhAccountId)
    : snapshot.accounts;

  if (activeWhAccountId && accounts[0]) {
    const a = accounts[0];
    const cname = a.assets.character_name || a.label || a.username;
    titleEl.textContent = `👁 Show Chi Tiết Kho Đồ — ${cname} (${a.username}) • Yadrat: ${fmtExact(a.assets.yadrat_points)}`;
  } else {
    titleEl.textContent = `📦 Show Full Đồ All Account (${accounts.length} tài khoản • Tổng Yadrat: ${fmtExact(snapshot.summary.total_yadrat_points)})`;
  }

  const allItems = accounts.flatMap((a) => collectAccountItems(a, 'all'));
  document.getElementById('wh-skh-summary').innerHTML = renderSkhSummaryHtml(allItems);

  const q = document.getElementById('wh-search').value.trim().toLowerCase();
  const filtered = allItems.filter((it) => {
    if (!itemMatchesFilter(it, activeWhFilter)) return false;
    if (!q) return true;
    const accName = (it._acc.assets.character_name || it._acc.username || '').toLowerCase();
    return (
      it.name.toLowerCase().includes(q) ||
      String(it.template_id).includes(q) ||
      (it.skh_set_name || '').toLowerCase().includes(q) ||
      accName.includes(q)
    );
  });

  const listEl = document.getElementById('wh-item-list');
  if (filtered.length === 0) {
    listEl.innerHTML = `<div class="empty-state">Không có vật phẩm phù hợp bộ lọc hiện tại.</div>`;
    return;
  }
  listEl.innerHTML = filtered
    .slice(0, 400)
    .map((it) => {
      const accLabel = it._acc.assets.character_name || it._acc.label || it._acc.username;
      const qty = it.quantity > 1 ? ` <b style="color:#fbbf24;">x${fmtExact(it.quantity)}</b>` : '';
      const opts = (it.options || []).slice(0, 4).join(' • ');
      return `<div class="item-row">
        <div class="item-meta">
          <div>
            <span class="badge badge-group">${esc(accLabel)}</span>
            <span class="tag-loc">${it._locLabel} #${it.slot}</span>
            <b>${esc(it.name)}</b> <span class="acc-sub">[#${it.template_id}]</span>${qty}
            ${itemBadgesHtml(it)}
          </div>
          <div class="item-opts" title="${esc((it.options || []).join('\n'))}">${esc(opts || 'Không có chỉ số')}</div>
        </div>
      </div>`;
    })
    .join('');
}

function openWarehouseModal(accountId = null) {
  activeWhAccountId = accountId;
  activeWhFilter = 'all';
  document.querySelectorAll('#wh-filter-chips .chip').forEach((c) => {
    c.classList.toggle('active', c.dataset.whFilter === 'all');
  });
  document.getElementById('wh-search').value = '';
  document.getElementById('modal-warehouse').classList.add('open');
  renderWarehouseModal();
}

function renderInventoryPanel() {
  const sel = document.getElementById('inv-account-select');
  const prev = activeInvAccountId || sel.value;
  sel.innerHTML = snapshot.accounts
    .map((a) => {
      const label = `${a.assets.character_name || a.label || a.username} (${a.live.ipc_connected ? 'Online' : 'Cache'})`;
      return `<option value="${a.id}">${esc(label)}</option>`;
    })
    .join('');

  if (snapshot.accounts.some((a) => a.id === prev)) {
    activeInvAccountId = prev;
    sel.value = prev;
  } else if (snapshot.accounts.length > 0) {
    activeInvAccountId = snapshot.accounts[0].id;
    sel.value = activeInvAccountId;
  } else {
    activeInvAccountId = '';
  }

  const listEl = document.getElementById('inv-item-list');
  const sumEl = document.getElementById('inv-skh-summary');
  const acc = snapshot.accounts.find((a) => a.id === activeInvAccountId);
  if (!acc) {
    sumEl.innerHTML = '';
    listEl.innerHTML = `<div class="empty-state">Hãy thêm và đăng nhập tài khoản để xem hành trang.</div>`;
    return;
  }
  const allAccItems = collectAccountItems(acc, 'all');
  sumEl.innerHTML = renderSkhSummaryHtml(allAccItems);

  const q = document.getElementById('inv-item-search').value.trim().toLowerCase();
  const items = collectAccountItems(acc, activeInvContainer).filter((it) => {
    if (!itemMatchesFilter(it, activeInvFilter)) return false;
    if (!q) return true;
    return (
      it.name.toLowerCase().includes(q) ||
      String(it.template_id).includes(q) ||
      (it.skh_set_name || '').toLowerCase().includes(q)
    );
  });

  if (items.length === 0) {
    listEl.innerHTML = `<div class="empty-state">Không có vật phẩm nào trong mục này${
      acc.assets.updated_at_ms === 0 ? ' (hãy đăng nhập acc 1 lần để đồng bộ)' : ''
    }.</div>`;
    return;
  }

  listEl.innerHTML = items
    .map((it) => {
      const opts = (it.options || []).slice(0, 4).join(' • ');
      const qty = it.quantity > 1 ? ` <b style="color:#fbbf24;">x${fmtExact(it.quantity)}</b>` : '';
      const canAct = acc.live.ipc_connected && it._locKey === 'inventory';
      return `<div class="item-row">
        <div class="item-meta">
          <div>
            ${activeInvContainer === 'all' ? `<span class="tag-loc">${it._locLabel}</span> ` : ''}
            <b>${esc(it.name)}</b> <span class="acc-sub">[#${it.template_id} • ô ${it.slot}]</span>${qty}
            ${itemBadgesHtml(it)}
          </div>
          <div class="item-opts" title="${esc((it.options || []).join('\n'))}">${esc(opts || 'Không có chỉ số')}</div>
        </div>
        <div class="row-actions">
          <button class="btn btn-sm" data-add-drop-id="${it.template_id}" title="Thêm ID vào danh sách vứt">+ List vứt</button>
          ${canAct ? `<button class="btn btn-sm btn-cyan" data-use-slot="${it.slot}">Dùng</button>` : ''}
          ${canAct ? `<button class="btn btn-sm btn-danger" data-drop-slot="${it.slot}">Vứt</button>` : ''}
        </div>
      </div>`;
    })
    .join('');
}

function renderSpottedBossesTable() {
  const tbody = document.getElementById('spotted-bosses-tbody');
  if (!tbody || !snapshot) return;
  const list = snapshot.spotted_bosses || [];
  if (list.length === 0) {
    tbody.innerHTML = `<tr><td colspan="6" class="empty-state">Chưa phát hiện Boss nào trong các khu dàn acc đang đứng. Hãy bấm <b>Bắt Đầu Dò Chia Khu</b>!</td></tr>`;
    return;
  }
  tbody.innerHTML = list
    .map((entry) => {
      const b = entry.boss;
      const pct = b.max_hp > 0 ? Math.min(100, Math.round((b.hp * 100) / b.max_hp)) : 100;
      return `<tr>
        <td><b style="color:#fb7185;">🐉 ${esc(b.name)}</b></td>
        <td><b>${fmtCompact(b.hp)}</b> / ${fmtCompact(b.max_hp)} (${pct}%)</td>
        <td>${formatMapLabel(b.map_id, b.map_name)}</td>
        <td><span class="badge badge-online">Khu ${b.zone_id}</span></td>
        <td><span class="badge badge-group">${esc(entry.account_name)}</span></td>
        <td style="text-align:right;">
          <button class="btn btn-sm btn-primary btn-pull-boss" data-map="${b.map_id}" data-zone="${b.zone_id}" data-x="${b.x}" data-y="${b.y}">⚡ Kéo Dàn Vào Khu ${b.zone_id}</button>
        </td>
      </tr>`;
    })
    .join('');
}

function renderTradeReceiverSelect() {
  const sel = document.getElementById('trade-receiver-select');
  if (!sel || !snapshot) return;
  const prev = sel.value;
  sel.innerHTML = snapshot.accounts
    .map((a) => {
      const label = `${a.assets.character_name || a.label || a.username} (${a.live.ipc_connected ? 'Online' : 'Offline'})`;
      return `<option value="${a.id}">${esc(label)}</option>`;
    })
    .join('');
  if (snapshot.accounts.some((a) => a.id === prev)) sel.value = prev;
}

function renderDropPresets() {
  const wrap = document.getElementById('drop-preset-chips');
  wrap.innerHTML = snapshot.drop_presets
    .map(
      (p) => `<div style="display:inline-flex;align-items:center;gap:4px;">
        <button class="chip" data-load-preset="${p.id}">${esc(p.name)}</button>
        <button class="btn btn-sm btn-danger" data-del-preset="${p.id}" style="padding:2px 6px;">×</button>
      </div>`
    )
    .join('');
}

function hydrateSettingsForm(s) {
  document.getElementById('cfg-client-path').value = s.client_exe_path || '';
  document.getElementById('cfg-default-host').value = s.default_host || '';
  document.getElementById('cfg-default-port').value = s.default_port || 14445;
  document.getElementById('cfg-win-w').value = s.window_width || 720;
  document.getElementById('cfg-win-h').value = s.window_height || 430;
  document.getElementById('cfg-delay-ms').value = s.launch_delay_ms || 1200;
  document.getElementById('cfg-auto-restart').checked = !!s.auto_restart_crashed;
}

// ---------- Fleet Map Selector Setup ----------
function initPlanetAndMapSelectors() {
  const planetWrap = document.getElementById('planet-filter-chips');
  const groups = [{ id: 'ALL', name: 'Tất cả' }, ...NRO_MAP_GROUPS];
  const renderPlanets = () => {
    planetWrap.innerHTML = groups
      .map(
        (g) => `<button class="chip ${activePlanet === g.id ? 'active' : ''}" data-planet="${g.id}">${esc(g.name)}</button>`
      )
      .join('');
  };
  const renderMapSelect = () => {
    const q = document.getElementById('fleet-map-search').value.trim().toLowerCase();
    const sel = document.getElementById('fleet-map-select');
    const prev = sel.value;
    const list = ALL_MAPS.filter((m) => {
      if (activePlanet !== 'ALL' && m.groupId !== activePlanet) return false;
      if (!q) return true;
      return m.name.toLowerCase().includes(q) || String(m.id) === q;
    });
    sel.innerHTML = list
      .map((m) => `<option value="${m.id}">[${m.id}] ${esc(m.name)} (${esc(m.groupName)})</option>`)
      .join('');
    if (list.some((m) => String(m.id) === prev)) sel.value = prev;
  };
  renderPlanets();
  renderMapSelect();
  planetWrap.addEventListener('click', (e) => {
    const btn = e.target.closest('[data-planet]');
    if (!btn) return;
    activePlanet = btn.dataset.planet;
    renderPlanets();
    renderMapSelect();
  });
  document.getElementById('fleet-map-search').addEventListener('input', renderMapSelect);

  // Quick Zone buttons 0..15
  const zoneGrid = document.getElementById('quick-zone-grid');
  zoneGrid.innerHTML = Array.from({ length: 16 }, (_, z) => `<button class="btn btn-sm" data-quick-zone="${z}">Khu ${z}</button>`).join('');

  // Boss scan map dropdown
  const bossMapSel = document.getElementById('boss-map-select');
  if (bossMapSel) {
    bossMapSel.innerHTML = ALL_MAPS.map((m) => `<option value="${m.id}">[${m.id}] ${esc(m.name)} (${esc(m.groupName)})</option>`).join('');
  }
}

// ---------- Modals ----------
function openAccountModal(acc = null) {
  document.getElementById('modal-acc-title').textContent = acc ? 'Chỉnh Sửa Tài Khoản' : 'Thêm Tài Khoản Mới';
  document.getElementById('acc-id').value = acc ? acc.id : '';
  document.getElementById('acc-username').value = acc ? acc.username : '';
  document.getElementById('acc-password').value = '';
  document.getElementById('acc-label').value = acc ? acc.label : '';
  document.getElementById('acc-group').value = acc ? acc.group : activeGroup === 'ALL' ? 'Mặc định' : activeGroup;
  document.getElementById('acc-host').value = acc ? acc.server_host : snapshot?.settings.default_host || '';
  document.getElementById('acc-port').value = acc ? acc.server_port : snapshot?.settings.default_port || 14445;
  updatePortField('acc');
  document.getElementById('acc-proxy').value = acc ? acc.proxy || '' : '';
  document.getElementById('acc-note').value = acc ? acc.note : '';
  document.getElementById('modal-account').classList.add('open');
  document.getElementById('acc-username').focus();
}

function closeAccountModal() {
  document.getElementById('modal-account').classList.remove('open');
}

function openImportModal() {
  document.getElementById('import-host').value = snapshot?.settings.default_host || '';
  document.getElementById('import-port').value = snapshot?.settings.default_port || 14445;
  updatePortField('import');
  document.getElementById('modal-import').classList.add('open');
  document.getElementById('import-textarea').focus();
}

function closeImportModal() {
  document.getElementById('modal-import').classList.remove('open');
}

function updatePortField(prefix) {
  const host = document.getElementById(`${prefix}-host`);
  document.getElementById(`${prefix}-port`).disabled = !host.value.trim();
}

function readServerPort(field) {
  if (field.disabled || field.value === '') return 0;
  if (!field.checkValidity()) throw new Error('Port phải là số nguyên từ 1 đến 65535.');
  return Number(field.value);
}

// ---------- Event Wiring ----------
function wireEvents() {
  for (const prefix of ['acc', 'import']) {
    document.getElementById(`${prefix}-host`).addEventListener('input', () => updatePortField(prefix));
  }
  // Navigation tabs
  document.querySelectorAll('.nav-btn').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('.nav-btn').forEach((b) => b.classList.remove('active'));
      document.querySelectorAll('.tab-view').forEach((v) => v.classList.remove('active'));
      btn.classList.add('active');
      document.getElementById(`tab-${btn.dataset.tab}`).classList.add('active');
      if (btn.dataset.tab === 'fleet') {
        setupTableDirty = false;
        if (snapshot) renderSetupTable();
      }
    });
  });

  // Sidebar quick selection
  document.getElementById('btn-select-all-online').addEventListener('click', () => {
    if (!snapshot) return;
    selectedIds.clear();
    snapshot.accounts.filter((a) => a.live.ipc_connected).forEach((a) => selectedIds.add(a.id));
    renderAll(snapshot);
  });
  document.getElementById('btn-clear-select').addEventListener('click', () => {
    selectedIds.clear();
    if (snapshot) renderAll(snapshot);
  });

  // Group chips & search
  document.getElementById('group-filter-chips').addEventListener('click', (e) => {
    const btn = e.target.closest('[data-group]');
    if (!btn) return;
    activeGroup = btn.dataset.group;
    renderAll(snapshot);
  });
  document.getElementById('search-accounts').addEventListener('input', () => renderAccountsTable());

  // Select all checkbox
  document.getElementById('chk-select-all').addEventListener('change', (e) => {
    const rows = filteredAccounts();
    if (e.target.checked) rows.forEach((r) => selectedIds.add(r.id));
    else rows.forEach((r) => selectedIds.delete(r.id));
    renderAll(snapshot);
  });

  // Table row actions & checkboxes
  document.getElementById('accounts-tbody').addEventListener('click', async (e) => {
    const chk = e.target.closest('.row-chk');
    if (chk) {
      if (chk.checked) selectedIds.add(chk.dataset.id);
      else selectedIds.delete(chk.dataset.id);
      renderAll(snapshot);
      return;
    }
    const btn = e.target.closest('[data-act]');
    if (!btn) return;
    const id = btn.dataset.id;
    const act = btn.dataset.act;
    try {
      if (act === 'login') {
        await invoke('launch_accounts', { accountIds: [id] });
        toast('Đang mở cửa sổ game & tự đăng nhập...');
      } else if (act === 'close') {
        await invoke('close_accounts', { accountIds: [id] });
        toast('Đã đóng cửa sổ game.');
      } else if (act === 'focus') {
        await invoke('focus_window', { accountId: id });
      } else if (act === 'show') {
        openWarehouseModal(id);
      } else if (act === 'bag') {
        activeInvAccountId = id;
        document.querySelector('[data-tab="inventory"]').click();
        renderInventoryPanel();
      } else if (act === 'edit') {
        const acc = snapshot.accounts.find((a) => a.id === id);
        if (acc) openAccountModal(acc);
      } else if (act === 'delete') {
        if (confirm('Xóa tài khoản này khỏi danh sách QLTK?')) {
          await invoke('delete_accounts', { accountIds: [id] });
          selectedIds.delete(id);
          toast('Đã xóa tài khoản.');
        }
      }
    } catch (err) {
      toast(String(err), true);
    }
  });

  // Tab 1 batch toolbar
  document.getElementById('btn-add-account').addEventListener('click', () => openAccountModal(null));
  document.getElementById('btn-bulk-import').addEventListener('click', () => openImportModal());
  document.getElementById('btn-show-all-warehouse').addEventListener('click', () => openWarehouseModal(null));
  document.getElementById('btn-close-wh-modal').addEventListener('click', () => {
    document.getElementById('modal-warehouse').classList.remove('open');
  });
  document.getElementById('wh-filter-chips').addEventListener('click', (e) => {
    const btn = e.target.closest('[data-wh-filter]');
    if (!btn) return;
    activeWhFilter = btn.dataset.whFilter;
    document.querySelectorAll('#wh-filter-chips .chip').forEach((c) => c.classList.remove('active'));
    btn.classList.add('active');
    renderWarehouseModal();
  });
  document.getElementById('wh-search').addEventListener('input', renderWarehouseModal);
  document.getElementById('inv-filter-chips').addEventListener('click', (e) => {
    const btn = e.target.closest('[data-inv-filter]');
    if (!btn) return;
    activeInvFilter = btn.dataset.invFilter;
    document.querySelectorAll('#inv-filter-chips .chip').forEach((c) => c.classList.remove('active'));
    btn.classList.add('active');
    renderInventoryPanel();
  });

  document.getElementById('btn-batch-goback-on').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Không có tài khoản online nào.', true);
    const n = await invoke('fleet_set_goback', { accountIds: ids, enabled: true });
    toast(`Đã bật Auto Goback 24/24 theo khu setup cho ${n} acc!`);
  });

  document.getElementById('btn-batch-login').addEventListener('click', async () => {
    const ids = targetAccountIds(false);
    if (ids.length === 0) return toast('Hãy tích chọn ít nhất 1 tài khoản để đăng nhập!', true);
    try {
      const n = await invoke('launch_accounts', { accountIds: ids });
      toast(`Đã khởi chạy ${n} tài khoản!`);
    } catch (err) {
      toast(String(err), true);
    }
  });

  document.getElementById('btn-batch-setup-go').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Không có tài khoản online nào để điều khiển.', true);
    const n = await invoke('fleet_goto_saved_setup', { accountIds: ids });
    toast(`Đã gửi lệnh đi tới khu up riêng cho ${n} tài khoản!`);
  });

  document.getElementById('btn-batch-farm-on').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Không có tài khoản online nào.', true);
    const n = await invoke('fleet_set_mod', {
      patch: { account_ids: ids, auto_attack: true, auto_pick: true },
    });
    toast(`Đã bật Tàn Sát + Tự Nhặt cho ${n} tài khoản!`);
  });

  document.getElementById('btn-batch-farm-off').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Không có tài khoản online nào.', true);
    const n = await invoke('fleet_set_mod', {
      patch: { account_ids: ids, auto_attack: false, auto_ak: false, dich_chuyen_pem: false },
    });
    toast(`Đã tắt farm cho ${n} tài khoản.`);
  });

  document.getElementById('btn-batch-grid').addEventListener('click', async () => {
    const ids = targetAccountIds(false);
    const preset = snapshot?.settings.grid_preset || 'auto';
    const n = await invoke('arrange_windows', { accountIds: ids, preset });
    toast(`Đã xếp lưới ${n} cửa sổ game!`);
  });

  document.getElementById('btn-batch-close').addEventListener('click', async () => {
    const ids = targetAccountIds(false);
    if (ids.length === 0) return toast('Hãy chọn tài khoản cần đóng.', true);
    await invoke('close_accounts', { accountIds: ids });
    toast(`Đã đóng ${ids.length} tài khoản.`);
  });

  // Account modal submit
  document.getElementById('btn-close-acc-modal').addEventListener('click', closeAccountModal);
  document.getElementById('btn-cancel-acc-modal').addEventListener('click', closeAccountModal);
  document.getElementById('btn-submit-acc').addEventListener('click', async () => {
    const id = document.getElementById('acc-id').value.trim();
    const password = document.getElementById('acc-password').value;
    try {
      await invoke('save_account', {
        input: {
          id: id || null,
          username: document.getElementById('acc-username').value,
          password: password ? password : null,
          label: document.getElementById('acc-label').value,
          group: document.getElementById('acc-group').value,
          server_host: document.getElementById('acc-host').value,
          server_port: readServerPort(document.getElementById('acc-port')),
          proxy: document.getElementById('acc-proxy').value.trim(),
          note: document.getElementById('acc-note').value,
          setup: null,
        },
      });
      closeAccountModal();
      toast(id ? 'Đã cập nhật tài khoản!' : 'Đã thêm tài khoản mới!');
    } catch (err) {
      toast(String(err), true);
    }
  });

  // Bulk import modal
  document.getElementById('btn-close-import-modal').addEventListener('click', closeImportModal);
  document.getElementById('btn-cancel-import-modal').addEventListener('click', closeImportModal);
  document.getElementById('btn-submit-import').addEventListener('click', async () => {
    try {
      const [added] = await invoke('import_accounts_bulk', {
        rawLines: document.getElementById('import-textarea').value,
        group: document.getElementById('import-group').value,
        serverHost: document.getElementById('import-host').value,
        serverPort: readServerPort(document.getElementById('import-port')),
      });
      closeImportModal();
      document.getElementById('import-textarea').value = '';
      toast(`Đã nhập thành công ${added} tài khoản!`);
    } catch (err) {
      toast(String(err), true);
    }
  });

  // Tab 2: Fleet GoTo & Quick Zones & Per-account setup
  document.getElementById('btn-fleet-goto').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có tài khoản online nào.', true);
    const mapId = parseInt(document.getElementById('fleet-map-select').value, 10);
    if (!Number.isFinite(mapId)) return toast('Hãy chọn bản đồ mục tiêu.', true);
    const zRaw = document.getElementById('fleet-zone-input').value.trim();
    const xRaw = document.getElementById('fleet-x-input').value.trim();
    const yRaw = document.getElementById('fleet-y-input').value.trim();
    const n = await invoke('fleet_goto', {
      req: {
        account_ids: ids,
        map_id: mapId,
        zone_id: zRaw === '' ? null : parseInt(zRaw, 10),
        x: xRaw === '' ? null : parseInt(xRaw, 10),
        y: yRaw === '' ? null : parseInt(yRaw, 10),
        lock_pos: document.getElementById('fleet-lock-pos').checked,
        auto_farm: document.getElementById('fleet-autofarm-after').checked ? true : null,
      },
    });
    toast(`Đã điều ${n} acc đi tới ${formatMapLabel(mapId)}${zRaw !== '' ? ` khu ${zRaw}` : ''}!`);
  });

  document.getElementById('btn-fleet-stop').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const n = await invoke('fleet_stop_move', { accountIds: ids });
    toast(`Đã dừng XMap cho ${n} acc.`);
  });

  document.getElementById('quick-zone-grid').addEventListener('click', async (e) => {
    const btn = e.target.closest('[data-quick-zone]');
    if (!btn) return;
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const zoneId = parseInt(btn.dataset.quickZone, 10);
    const n = await invoke('fleet_change_zone', { accountIds: ids, zoneId });
    toast(`Đã chuyển ${n} acc sang Khu ${zoneId}!`);
  });

  const quickAct = async (action, extra = {}) => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_quick_action', { accountIds: ids, action, ...extra });
    toast(`Đã gửi lệnh (${action}) tới ${n} acc.`);
  };
  document.getElementById('btn-quick-empty-zone').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_switch_empty_zone', { accountIds: ids });
    toast(`Đã gửi lệnh tìm & đổi khu vắng nhất cho ${n} acc!`);
  });
  document.getElementById('btn-quick-goback-on').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_set_goback', { accountIds: ids, enabled: true });
    toast(`Đã bật Goback 24/24 cho ${n} acc!`);
  });
  document.getElementById('btn-quick-goback-off').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_set_goback', { accountIds: ids, enabled: false });
    toast(`Đã tắt Goback 24/24 cho ${n} acc.`);
  });
  document.getElementById('btn-quick-home').addEventListener('click', () => quickAct('return_home'));
  document.getElementById('btn-quick-revive').addEventListener('click', () => quickAct('revive'));
  document.getElementById('btn-quick-pet-follow').addEventListener('click', () => quickAct('pet_status', { petStatus: 0 }));
  document.getElementById('btn-quick-pet-protect').addEventListener('click', () => quickAct('pet_status', { petStatus: 1 }));
  document.getElementById('btn-quick-pet-attack').addEventListener('click', () => quickAct('pet_status', { petStatus: 2 }));
  document.getElementById('btn-quick-pet-home').addEventListener('click', () => quickAct('pet_status', { petStatus: 3 }));
  document.getElementById('btn-fleet-chat').addEventListener('click', () => {
    const text = document.getElementById('fleet-chat-input').value.trim();
    if (!text) return;
    quickAct('chat', { text });
    document.getElementById('fleet-chat-input').value = '';
  });

  // Per-account setup table edits
  const setupTbody = document.getElementById('setup-tbody');
  setupTbody.addEventListener('input', () => { setupTableDirty = true; });
  setupTbody.addEventListener('change', () => { setupTableDirty = true; });
  setupTbody.addEventListener('click', async (e) => {
    const saveBtn = e.target.closest('.btn-save-setup');
    const goBtn = e.target.closest('.btn-go-setup-one');
    if (!saveBtn && !goBtn) return;
    const id = (saveBtn || goBtn).dataset.id;
    const tr = setupTbody.querySelector(`tr[data-setup-id="${id}"]`);
    const mVal = tr.querySelector('.setup-map').value;
    const zVal = tr.querySelector('.setup-zone').value.trim();
    const xVal = tr.querySelector('.setup-x').value.trim();
    const yVal = tr.querySelector('.setup-y').value.trim();
    const setup = {
      map_id: mVal === '' ? null : parseInt(mVal, 10),
      zone_id: zVal === '' ? null : parseInt(zVal, 10),
      x: xVal === '' ? null : parseInt(xVal, 10),
      y: yVal === '' ? null : parseInt(yVal, 10),
      lock_pos: xVal !== '' && yVal !== '',
      auto_farm: tr.querySelector('.setup-farm').checked,
      auto_skill_rotation: tr.querySelector('.setup-skill-rot').checked,
      auto_pick: tr.querySelector('.setup-pick').checked,
      auto_goback: tr.querySelector('.setup-goback').checked,
      lite_mode: tr.querySelector('.setup-lite').checked,
      auto_empty_zone: false,
      auto_dodge_boss: false,
    };
    try {
      await invoke('update_account_setup', { accountId: id, setup });
      setupTableDirty = false;
      if (goBtn) {
        const n = await invoke('fleet_goto_saved_setup', { accountIds: [id] });
        toast(n > 0 ? 'Đã lưu & điều acc tới khu up riêng!' : 'Đã lưu khu up (acc chưa online).');
      } else {
        toast('Đã lưu cài đặt khu up riêng!');
      }
    } catch (err) {
      toast(String(err), true);
    }
  });

  document.getElementById('btn-run-selected-setups').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const n = await invoke('fleet_goto_saved_setup', { accountIds: ids });
    toast(`Đã gửi lệnh đi khu riêng cho ${n} acc!`);
  });
  document.getElementById('btn-run-all-online-setups').addEventListener('click', async () => {
    const ids = snapshot.accounts.filter((a) => a.live.ipc_connected).map((a) => a.id);
    const n = await invoke('fleet_goto_saved_setup', { accountIds: ids });
    toast(`Đã điều toàn bộ ${n} acc online về khu up riêng!`);
  });

  // Tab 3: Auto Farm & Mod control
  document.getElementById('btn-apply-mods').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_set_mod', {
      patch: {
        account_ids: ids,
        auto_attack: document.getElementById('mod-auto-attack').checked,
        auto_skill_rotation: document.getElementById('mod-skill-rot').checked,
        auto_ak: document.getElementById('mod-auto-ak').checked,
        dich_chuyen_pem: document.getElementById('mod-dich-chuyen').checked,
        auto_pick: document.getElementById('mod-auto-pick').checked,
        pick_only_mine: document.getElementById('mod-pick-mine').checked,
        avoid_super_mob: document.getElementById('mod-avoid-super').checked,
        auto_dodge_boss: document.getElementById('mod-dodge-boss').checked,
        auto_empty_zone: document.getElementById('mod-empty-zone').checked,
        auto_goback: document.getElementById('mod-auto-goback').checked,
        auto_discard_non_skh: document.getElementById('mod-discard-non-skh').checked,
        auto_discard_god_items: document.getElementById('mod-discard-god').checked,
        auto_harvest_beans: document.getElementById('mod-harvest-beans').checked,
        auto_donate_beans: document.getElementById('mod-donate-beans').checked,
        auto_attack_on_pet_call: document.getElementById('mod-pet-call').checked,
        auto_store_vip_to_box: document.getElementById('mod-store-vip').checked,
        auto_sell_trash_under_4star: document.getElementById('mod-sell-under4').checked,
        auto_reconnect: document.getElementById('mod-auto-reconnect').checked,
        lite_mode: document.getElementById('mod-lite-mode').checked,
        auto_revive_mode: parseInt(document.getElementById('mod-revive-mode').value, 10) || 0,
        auto_bean_hp_percent: parseInt(document.getElementById('mod-bean-hp').value, 10) || 0,
        auto_bean_mp_percent: parseInt(document.getElementById('mod-bean-mp').value, 10) || 0,
      },
    });
    toast(`Đã áp dụng cấu hình farm cho ${n} tài khoản!`);
  });

  document.getElementById('btn-bomong-on').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_set_bo_mong', {
      req: {
        account_ids: ids,
        enabled: true,
        difficulty: parseInt(document.getElementById('bm-difficulty').value, 10) || 0,
        max_mob_count: parseInt(document.getElementById('bm-max-mobs').value, 10) || 150,
        cancel_unreachable_map: document.getElementById('bm-cancel-map').checked,
        cancel_single_mob: document.getElementById('bm-cancel-single').checked,
        auto_quit_when_done: document.getElementById('bm-auto-quit').checked,
      },
    });
    toast(`Đã bật Auto Bò Mộng 24/24 cho ${n} acc!`);
  });
  document.getElementById('btn-bomong-off').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_set_bo_mong', {
      req: {
        account_ids: ids,
        enabled: false,
        difficulty: 0,
        max_mob_count: 150,
        cancel_unreachable_map: true,
        cancel_single_mob: true,
        auto_quit_when_done: true,
      },
    });
    toast(`Đã tắt Auto Bò Mộng cho ${n} acc.`);
  });

  document.getElementById('btn-preset-farm-lite').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const n = await invoke('fleet_set_mod', {
      patch: {
        account_ids: ids,
        auto_attack: true,
        auto_pick: true,
        auto_reconnect: true,
        lite_mode: true,
        auto_bean_hp_percent: 35,
        auto_bean_mp_percent: 25,
      },
    });
    toast(`Đã bật Tàn Sát + Tự Nhặt + Treo Siêu Nhẹ cho ${n} acc!`);
  });

  document.getElementById('btn-preset-farm-stop').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const n = await invoke('fleet_set_mod', {
      patch: {
        account_ids: ids,
        auto_attack: false,
        auto_ak: false,
        dich_chuyen_pem: false,
        auto_pick: false,
      },
    });
    toast(`Đã tắt toàn bộ auto farm cho ${n} acc.`);
  });

  // Tab 4: Boss Hunt, Zone Scan & Skill All Tab
  document.getElementById('btn-boss-scan-start').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào để dò Boss!', true);
    const mapId = parseInt(document.getElementById('boss-map-select').value, 10);
    const totalZones = parseInt(document.getElementById('boss-total-zones').value, 10) || 20;
    const bossFilter = document.getElementById('boss-name-filter').value.trim();
    const autoPull = document.getElementById('boss-auto-pull').checked;
    const n = await invoke('fleet_start_boss_scan', {
      req: {
        account_ids: ids,
        map_id: mapId,
        total_zones: totalZones,
        boss_filter: bossFilter,
        auto_pull_fleet: autoPull,
      },
    });
    toast(`Đã chia ${totalZones} khu cho ${n} acc dò Boss tại Map #${mapId}!`);
  });

  document.getElementById('btn-boss-scan-stop').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const n = await invoke('fleet_stop_boss_scan', { accountIds: ids });
    toast(`Đã dừng dò Boss cho ${n} acc.`);
  });

  document.getElementById('boss-auto-pull').addEventListener('change', async (e) => {
    const ids = targetAccountIds(true);
    await invoke('fleet_set_auto_pull_boss', { enabled: e.target.checked, accountIds: ids });
    toast(e.target.checked ? 'Bật Auto kéo cả dàn vào khu Boss!' : 'Tắt Auto kéo dàn vào khu Boss.');
  });

  document.getElementById('btn-boss-apply-hunt').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_set_boss_hunt', {
      req: {
        account_ids: ids,
        auto_focus_boss: document.getElementById('boss-focus-chk').checked,
        auto_stick_boss: document.getElementById('boss-stick-chk').checked,
        auto_combo_mode: parseInt(document.getElementById('boss-combo-mode').value, 10) || 0,
        boss_filter: document.getElementById('boss-name-filter').value.trim(),
      },
    });
    toast(`Đã bật Focus/Bám/Combo Boss cho ${n} acc!`);
  });

  document.getElementById('btn-boss-combo-1click').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const mode = Math.max(1, parseInt(document.getElementById('boss-combo-mode').value, 10) || 2);
    const n = await invoke('fleet_trigger_combo', { accountIds: ids, mode });
    toast(`🔥 Đã xả COMBO 1 NÚT cho ${n} acc!`);
  });

  document.getElementById('boss-skill-bar').addEventListener('click', async (e) => {
    const btn = e.target.closest('[data-cast-slot]');
    if (!btn) return;
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const slot = parseInt(btn.dataset.castSlot, 10);
    const focusBoss = document.getElementById('boss-focus-chk').checked;
    const n = await invoke('fleet_cast_skill', { accountIds: ids, slot, focusBoss });
    toast(`⚡ Skill ${slot + 1} All Tab (${n} acc)!`);
  });

  document.getElementById('spotted-bosses-tbody').addEventListener('click', async (e) => {
    const btn = e.target.closest('.btn-pull-boss');
    if (!btn) return;
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const mapId = parseInt(btn.dataset.map, 10);
    const zoneId = parseInt(btn.dataset.zone, 10);
    const x = parseInt(btn.dataset.x, 10);
    const y = parseInt(btn.dataset.y, 10);
    await invoke('fleet_stop_boss_scan', { accountIds: ids });
    const n = await invoke('fleet_goto', {
      req: {
        account_ids: ids,
        map_id: mapId,
        zone_id: zoneId,
        x: Number.isFinite(x) ? x : null,
        y: Number.isFinite(y) ? y : null,
        lock_pos: false,
        auto_farm: null,
      },
    });
    toast(`⚡ Đang kéo ${n} acc vào Map #${mapId} Khu ${zoneId}!`);
  });

  // Global keyboard listener for Auto Skill All Tab (keys 1..5 when enabled and not typing in an input)
  window.addEventListener('keydown', async (e) => {
    const syncChk = document.getElementById('boss-hotkey-sync');
    if (!syncChk || !syncChk.checked) return;
    if (['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)) return;
    if (e.key >= '1' && e.key <= '5') {
      const ids = targetAccountIds(true);
      if (ids.length === 0) return;
      const slot = parseInt(e.key, 10) - 1;
      const focusBoss = document.getElementById('boss-focus-chk').checked;
      await invoke('fleet_cast_skill', { accountIds: ids, slot, focusBoss });
    }
  });

  // Tab 5: Inventory & Bulk Drop
  document.getElementById('inv-account-select').addEventListener('change', (e) => {
    activeInvAccountId = e.target.value;
    renderInventoryPanel();
  });
  document.getElementById('inv-container-tabs').addEventListener('click', (e) => {
    const btn = e.target.closest('[data-container]');
    if (!btn) return;
    activeInvContainer = btn.dataset.container;
    document.querySelectorAll('#inv-container-tabs .chip').forEach((c) => c.classList.remove('active'));
    btn.classList.add('active');
    renderInventoryPanel();
  });
  document.getElementById('inv-item-search').addEventListener('input', renderInventoryPanel);

  document.getElementById('inv-item-list').addEventListener('click', async (e) => {
    const addBtn = e.target.closest('[data-add-drop-id]');
    if (addBtn) {
      const inp = document.getElementById('drop-ids-input');
      const cur = parseIds(inp.value);
      const nextId = parseInt(addBtn.dataset.addDropId, 10);
      if (!cur.includes(nextId)) cur.push(nextId);
      inp.value = cur.join(', ');
      toast(`Đã thêm #${nextId} vào danh sách vứt đồ.`);
      return;
    }
    const useBtn = e.target.closest('[data-use-slot]');
    if (useBtn) {
      await invoke('account_use_item', {
        accountId: activeInvAccountId,
        slot: parseInt(useBtn.dataset.useSlot, 10),
      });
      toast('Đã gửi lệnh sử dụng vật phẩm.');
      return;
    }
    const dropBtn = e.target.closest('[data-drop-slot]');
    if (dropBtn) {
      await invoke('fleet_drop_items', {
        req: {
          account_ids: [activeInvAccountId],
          slot: parseInt(dropBtn.dataset.dropSlot, 10),
          template_ids: [],
          name_contains: [],
        },
      });
      toast('Đã gửi lệnh vứt vật phẩm!');
    }
  });

  document.getElementById('drop-preset-chips').addEventListener('click', async (e) => {
    const loadBtn = e.target.closest('[data-load-preset]');
    if (loadBtn) {
      const p = snapshot.drop_presets.find((x) => x.id === loadBtn.dataset.loadPreset);
      if (p) {
        document.getElementById('drop-ids-input').value = p.template_ids.join(', ');
        document.getElementById('drop-names-input').value = p.name_contains.join(', ');
        toast(`Đã nạp preset "${p.name}".`);
      }
      return;
    }
    const delBtn = e.target.closest('[data-del-preset]');
    if (delBtn) {
      await invoke('delete_drop_preset', { presetId: delBtn.dataset.delPreset });
      toast('Đã xóa preset vứt đồ.');
    }
  });

  document.getElementById('btn-drop-now').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const template_ids = parseIds(document.getElementById('drop-ids-input').value);
    const name_contains = parseNames(document.getElementById('drop-names-input').value);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    if (template_ids.length === 0 && name_contains.length === 0) {
      return toast('Hãy nhập ít nhất 1 ID hoặc từ khóa tên vật phẩm cần vứt!', true);
    }
    const n = await invoke('fleet_drop_items', {
      req: { account_ids: ids, slot: null, template_ids, name_contains },
    });
    toast(`Đã gửi lệnh dọn/vứt đồ cho ${n} tài khoản!`);
  });

  document.getElementById('btn-autodrop-on').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const template_ids = parseIds(document.getElementById('drop-ids-input').value);
    const name_contains = parseNames(document.getElementById('drop-names-input').value);
    const n = await invoke('fleet_set_auto_drop', {
      req: { account_ids: ids, enabled: true, template_ids, name_contains },
    });
    toast(`Đã bật Auto Vứt Rác định kỳ (5s) cho ${n} acc!`);
  });

  document.getElementById('btn-autodrop-off').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const n = await invoke('fleet_set_auto_drop', {
      req: { account_ids: ids, enabled: false, template_ids: [], name_contains: [] },
    });
    toast(`Đã tắt Auto Vứt Rác cho ${n} acc.`);
  });

  document.getElementById('btn-save-drop-preset').addEventListener('click', async () => {
    const name = document.getElementById('drop-preset-name').value.trim();
    const template_ids = parseIds(document.getElementById('drop-ids-input').value);
    const name_contains = parseNames(document.getElementById('drop-names-input').value);
    try {
      await invoke('save_drop_preset', {
        preset: { id: '', name, template_ids, name_contains },
      });
      document.getElementById('drop-preset-name').value = '';
      toast(`Đã lưu preset "${name}"!`);
    } catch (err) {
      toast(String(err), true);
    }
  });

  document.getElementById('btn-sell-trash-now').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_sell_trash_now', { accountIds: ids });
    toast(`Đã điều ${n} acc đi bán rác trang bị <4★ và tự về lại map!`);
  });

  document.getElementById('btn-start-trade-collect').addEventListener('click', async () => {
    const senderIds = targetAccountIds(true);
    const receiverId = document.getElementById('trade-receiver-select').value;
    if (!receiverId) return toast('Hãy chọn Acc nhận đồ!', true);
    if (senderIds.length === 0) return toast('Chưa có acc gửi nào online.', true);
    try {
      const n = await invoke('fleet_start_trade_collect', {
        req: {
          sender_ids: senderIds,
          receiver_account_id: receiverId,
          map_id: parseInt(document.getElementById('trade-map-input').value, 10) || 5,
          zone_id: parseInt(document.getElementById('trade-zone-input').value, 10) || 0,
          include_gold: document.getElementById('trade-inc-gold').checked,
          keep_gold: parseInt(document.getElementById('trade-keep-gold').value, 10) || 0,
          include_gold_bars: document.getElementById('trade-inc-bars').checked,
          include_skh: document.getElementById('trade-inc-skh').checked,
          include_god: document.getElementById('trade-inc-god').checked,
          include_star4: document.getElementById('trade-inc-star4').checked,
          include_dragon_balls: document.getElementById('trade-inc-db').checked,
          custom_template_ids: [],
          return_after: document.getElementById('trade-return-after').checked,
        },
      });
      toast(`Đã kích hoạt gom đồ giao dịch từ ${n} acc về Acc nhận!`);
    } catch (err) {
      toast(String(err), true);
    }
  });

  document.getElementById('btn-stop-trade').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const n = await invoke('fleet_stop_trade', { accountIds: ids });
    toast(`Đã dừng giao dịch / bán rác cho ${n} acc.`);
  });

  // Tab 5: Window Manager & Settings
  document.querySelectorAll('[data-grid]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const ids = targetAccountIds(false);
      const n = await invoke('arrange_windows', { accountIds: ids, preset: btn.dataset.grid });
      toast(`Đã xếp lưới (${btn.dataset.grid}) cho ${n} cửa sổ game!`);
    });
  });

  document.getElementById('btn-win-restore').addEventListener('click', async () => {
    const n = await invoke('toggle_windows_visibility', { accountIds: targetAccountIds(false), minimize: false });
    toast(`Đã hiện ${n} cửa sổ game.`);
  });

  document.getElementById('btn-win-minimize').addEventListener('click', async () => {
    const n = await invoke('toggle_windows_visibility', { accountIds: targetAccountIds(false), minimize: true });
    toast(`Đã thu nhỏ ${n} cửa sổ game.`);
  });

  document.getElementById('btn-win-close-all').addEventListener('click', async () => {
    const ids = snapshot.accounts.filter((a) => a.live.running).map((a) => a.id);
    if (ids.length === 0) return toast('Không có cửa sổ game nào đang mở.');
    if (confirm(`Đóng toàn bộ ${ids.length} cửa sổ game đang chạy?`)) {
      await invoke('close_accounts', { accountIds: ids });
      toast(`Đã đóng ${ids.length} cửa sổ game.`);
    }
  });

  document.getElementById('btn-start-upgrade').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_start_auto_upgrade', {
      req: {
        account_ids: ids,
        kind: parseInt(document.getElementById('upg-kind').value, 10) || 0,
        target_slot: parseInt(document.getElementById('upg-slot').value, 10) || 0,
        spl_template_id: parseInt(document.getElementById('upg-spl-id').value, 10) || 441,
        target_stars: parseInt(document.getElementById('upg-stars').value, 10) || 8,
        batch_option: 0,
      },
    });
    toast(`⚒️ Đã bật Auto Đập Đồ cho ${n} acc!`);
  });

  document.getElementById('btn-start-intrinsic').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const n = await invoke('fleet_start_auto_intrinsic', {
      req: {
        account_ids: ids,
        use_vip: document.getElementById('int-vip').checked,
        keyword: document.getElementById('int-keyword').value.trim(),
        min_value: parseInt(document.getElementById('int-min-val').value, 10) || 0,
      },
    });
    toast(`✨ Đã bật Auto Nội Tại cho ${n} acc!`);
  });

  document.getElementById('btn-start-wheel').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    if (ids.length === 0) return toast('Chưa có acc online nào.', true);
    const spins = parseInt(document.getElementById('wheel-spins').value, 10) || 10;
    const n = await invoke('fleet_start_lucky_wheel', { accountIds: ids, spins, batch: 1 });
    toast(`🎡 Đã bật Auto Vòng Quay Thượng Đế (${spins} lượt) cho ${n} acc!`);
  });

  document.getElementById('btn-stop-advanced').addEventListener('click', async () => {
    const ids = targetAccountIds(true);
    const n = await invoke('fleet_stop_advanced_utils', { accountIds: ids });
    toast(`Đã dừng Đập đồ / Nội tại / Vòng quay cho ${n} acc.`);
  });

  document.getElementById('btn-save-settings').addEventListener('click', async () => {
    try {
      await invoke('update_settings', {
        settings: {
          client_exe_path: document.getElementById('cfg-client-path').value.trim(),
          default_host: document.getElementById('cfg-default-host').value.trim(),
          default_port: readServerPort(document.getElementById('cfg-default-port')) || 14445,
          window_width: parseInt(document.getElementById('cfg-win-w').value, 10) || 720,
          window_height: parseInt(document.getElementById('cfg-win-h').value, 10) || 430,
          launch_delay_ms: parseInt(document.getElementById('cfg-delay-ms').value, 10) || 1200,
          auto_restart_crashed: document.getElementById('cfg-auto-restart').checked,
          grid_preset: snapshot?.settings.grid_preset || 'auto',
        },
      });
      toast('Đã lưu cài đặt QLTK!');
    } catch (err) {
      toast(String(err), true);
    }
  });
}

// ---------- Bootstrap ----------
async function boot() {
  initPlanetAndMapSelectors();
  wireEvents();
  const initial = await invoke('get_dashboard_state');
  renderAll(initial);
  await listen('qltk://state', (event) => {
    renderAll(event.payload);
  });
}

boot().catch((err) => {
  console.error(err);
  toast(`Lỗi khởi tạo QLTK: ${err}`, true);
});
