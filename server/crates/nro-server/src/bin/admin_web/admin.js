(() => {
  'use strict';

  /* ==================== CONSTANTS & CATALOG MAPS ==================== */
  const MAP_NAMES = Object.freeze({
    0: 'Làng Aru', 1: 'Đồi hoa cúc', 2: 'Thung lũng tre', 3: 'Rừng nấm', 4: 'Rừng xương',
    5: 'Đảo Kamê', 6: 'Đông Karin', 7: 'Làng Mori', 8: 'Đồi nấm tím', 9: 'Thị trấn Moori',
    10: 'Thung lũng Namếc', 11: 'Thung lũng Maima', 12: 'Vực maima', 13: 'Đảo Guru',
    14: 'Làng Kakarot', 15: 'Đồi hoang', 16: 'Làng Plant', 17: 'Rừng nguyên sinh',
    18: 'Rừng thông Xayda', 19: 'Thành phố Vegeta', 20: 'Vách núi đen',
    21: 'Nhà Gôhan', 22: 'Nhà Moori', 23: 'Nhà Broly', 45: 'Thần điện', 46: 'Tháp Karin',
    47: 'Rừng Karin', 48: 'Hành tinh Kaio', 50: 'Thánh địa Kaio', 52: 'Đại hội võ thuật',
    84: 'Siêu Thị', 102: 'Nhà Bunma', 103: 'Võ đài Xên bọ hung', 126: 'Thành phố Santa',
    154: 'Hành tinh Bill', 155: 'Hành tinh ngục tù', 169: 'Vùng Đất Hủy Diệt'
  });

  const COMMON_OPTIONS = Object.freeze({
    0: 'Tấn công +#', 5: '+#% sát thương chí mạng', 6: 'HP +#', 7: 'KI +#',
    8: 'Hút #% HP, KI xung quanh', 10: 'Chính xác +#', 14: 'Chí mạng +#%',
    16: 'Tốc độ di chuyển +#%', 17: 'Né đòn +#', 19: 'Tấn công +#% khi đánh quái',
    30: 'Không thể giao dịch', 47: 'Giáp +#', 50: 'Sức đánh +#%', 73: 'Không hiển thị',
    77: 'HP +#%', 86: 'Không thể ký gửi', 93: 'HSD # ngày', 94: 'Giảm #% sát thương',
    95: 'Biến #% tấn công thành HP', 96: 'Biến #% tấn công thành KI', 97: 'Phản #% sát thương',
    98: 'Xuyên giáp #% chưởng', 99: 'Xuyên giáp #% cận chiến', 103: 'KI +#%',
    106: 'Chống lạnh', 107: '# Sao Pha Lê',
    210: '🎲 # Dòng ngẫu nhiên / chỉ số ẩn (Goku Blue)'
  });

  const RANDOM_HIDDEN_OPTION_ID = 210;
  const RANDOM_HIDDEN_MAX_LINES = 19;

  const BUFF_PRESETS = Object.freeze({
    random_10: [{ id: 210, param: 10 }],
    random_5: [{ id: 210, param: 5 }],
    goku_blue: [
      { id: 50, param: 30 }, { id: 77, param: 30 }, { id: 103, param: 30 },
      { id: 106, param: 0 }, { id: 210, param: 10 }, { id: 30, param: 0 }
    ],
    than_linh: [{ id: 50, param: 15 }, { id: 77, param: 15 }, { id: 103, param: 15 }, { id: 14, param: 5 }],
    full_8_sao: [{ id: 107, param: 8 }],
    hut_hp_ki: [{ id: 95, param: 15 }, { id: 96, param: 15 }],
    phan_sat_thuong: [{ id: 97, param: 20 }, { id: 77, param: 20 }],
    set_songoku: [{ id: 129, param: 0 }, { id: 141, param: 100 }],
    set_beerus: [{ id: 273, param: 0 }, { id: 274, param: 0 }],
    khoa_gd: [{ id: 30, param: 0 }],
    hsd_7: [{ id: 93, param: 7 }],
    hsd_30: [{ id: 93, param: 30 }]
  });

  const GC_MAX_OPTIONS = 32;
  const GC_MAX_STARS = 8;
  const GC_STAR_OPTION_IDS = new Set([102, 107]);
  const GC_CURRENCY_ITEMS = Object.freeze({
    '-1': { id: -1, name: 'Vàng (Gold)', type: -1, type_label: 'Tiền tệ', icon_id: -1, emoji: '🪙' },
    '-2': { id: -2, name: 'Ngọc xanh (Gems)', type: -2, type_label: 'Tiền tệ', icon_id: -1, emoji: '💎' },
    '-3': { id: -3, name: 'Hồng ngọc (Ruby)', type: -3, type_label: 'Tiền tệ', icon_id: -1, emoji: '♦️' }
  });
  const GC_OPTION_PRESETS = Object.freeze({
    random_10: [{ id: 210, param: 10 }],
    random_5: [{ id: 210, param: 5 }],
    goku_blue: [
      { id: 50, param: 30 }, { id: 77, param: 30 }, { id: 103, param: 30 },
      { id: 106, param: 0 }, { id: 210, param: 10 }, { id: 30, param: 0 }
    ],
    ct_vip: [
      { id: 50, param: 30 }, { id: 77, param: 30 }, { id: 103, param: 30 },
      { id: 95, param: 10 }, { id: 96, param: 10 }, { id: 5, param: 15 }
    ],
    sd_25: [{ id: 50, param: 25 }],
    hp_25: [{ id: 77, param: 25 }],
    ki_25: [{ id: 103, param: 25 }],
    hut_mau: [{ id: 95, param: 15 }, { id: 96, param: 15 }],
    crit_combo: [{ id: 14, param: 10 }, { id: 5, param: 20 }],
    phan_st: [{ id: 97, param: 20 }],
    xuyen_giap: [{ id: 98, param: 15 }, { id: 99, param: 15 }],
    full_8_sao: [{ id: 107, param: 8 }],
    khoa_gd: [{ id: 30, param: 0 }],
    hsd_7: [{ id: 93, param: 7 }],
    hsd_30: [{ id: 93, param: 30 }]
  });

  const SHOP_UNMIGRATED_TAGS = new Set(['BILL', 'SHOP_VND', 'SHOP_NHS', 'DIEM_DANH']);
  const SHOP_CURRENCY_LABELS = Object.freeze({ 0: 'Vàng', 1: 'Ngọc xanh', 3: 'Hồng ngọc', 4: 'Coupon' });
  const SANTA_EXCLUSIVE_ITEMS = new Set([
    457, 1535, 1553, 1590, 1591, 1592, 1594, 1635, 1693, 1696,
    ...Array.from({ length: 27 }, (_, i) => 1763 + i),
    ...Array.from({ length: 6 }, (_, i) => 1793 + i)
  ]);

  const DEFAULT_LUCKY_SPIN = Object.freeze({
    enabled: true,
    spin_cost_gold: 5000000,
    spin_cost_gems: 5,
    daily_free_spins: 1,
    announcement_threshold_percent: 5,
    rewards: [
      { id: 1, item_id: 457, name: 'Thỏi vàng', quantity: 1, weight: 200, broadcast: false },
      { id: 2, item_id: 16, name: 'Ngọc rồng 3 sao', quantity: 1, weight: 100, broadcast: false },
      { id: 3, item_id: 15, name: 'Ngọc rồng 2 sao', quantity: 1, weight: 50, broadcast: true },
      { id: 4, item_id: 14, name: 'Ngọc rồng 1 sao', quantity: 1, weight: 20, broadcast: true },
      { id: 5, item_id: 74, name: 'Gà quay nướng', quantity: 10, weight: 350, broadcast: false },
      { id: 6, item_id: 595, name: 'Đậu thần cấp 10', quantity: 20, weight: 250, broadcast: false },
      { id: 7, item_id: 1228, name: 'Cải trang Siêu VIP', quantity: 1, weight: 10, broadcast: true },
      { id: 8, item_id: 987, name: 'Đá nâng cấp ngũ sắc', quantity: 5, weight: 20, broadcast: true }
    ]
  });

  const VIEW_META = Object.freeze({
    overview: { title: 'Tổng quan máy chủ', sub: 'Ngọc Rồng Chill' },
    buff: { title: 'Buff nhân vật', sub: 'Tra cứu chiến binh, gửi vật phẩm và cập nhật chỉ số' },
    events: { title: 'Quản lý sự kiện', sub: 'Điều chỉnh EXP/Vàng/Drop, thông báo, phát quà, bật/tắt sự kiện & bảo trì' },
    accounts: { title: 'Tài khoản & Bảo mật', sub: 'Quản lý truy cập, số dư và hoạt động của người chơi' },
    bosses: { title: 'Boss & quái', sub: 'Radar Boss thời gian thực, tạo Boss sự kiện & tinh chỉnh quái theo bản đồ' },
    drops: { title: 'Bản đồ & Rơi đồ', sub: 'Quản lý luật rơi Live Ops riêng từng map, toàn server & drop mặc định' },
    economy: { title: 'Cửa hàng & BXH', sub: 'Ghi đè giá cửa hàng, cấu hình ép 8 sao, tra cứu 21 Set Kích Hoạt & 5 BXH' },
    rewards: { title: 'Giftcode & Vòng quay', sub: 'Phát hành Giftcode trực tiếp khi server đang chạy & chỉnh tỷ lệ Vòng quay' },
    system: { title: 'Dữ liệu & nhật ký', sub: 'Tra cứu dữ liệu và lịch sử vận hành' }
  });

  /* ==================== GLOBAL STATE ==================== */
  const state = {
    view: 'overview',
    subtabs: { economy: 'shop', rewards: 'giftcodes', system: 'db' },
    adminToken: '',
    runtimeStatus: null,
    liveOps: null,
    catalogsLoaded: false,
    catalogsPromise: null,
    itemCatalog: [],
    itemById: new Map(),
    optionTemplates: [],
    optionById: new Map(),
    maps: [],
    mapById: new Map(),
    mobById: new Map(),

    // Buff Studio
    currentPlayer: null,
    recentPlayers: [],
    selectedBuffItemId: null,
    buffOptions: [],
    buffQueue: [],

    // Events
    events: [],

    // Accounts
    accPage: 1,
    accPages: 1,
    accSearch: '',
    accStatus: 'all',
    accounts: [],

    // Bosses
    bosses: [],
    bossMeta: {},
    bossSearch: '',
    bossFilter: 'all',

    // Drops
    dropSearch: '',
    selectedDropMap: null,
    engineDrops: null,

    // Economy
    activationSets: [],
    combineConfig: null,
    shopMode: 'add',
    shopSelectedNewItemId: null,
    shopOptions: [],

    // Rewards
    giftcodes: [],
    giftcodeRecords: [],
    giftRewards: [],
    gcEditing: null,
    luckySpin: null,

    // System / DB
    collections: [],
    dbCollection: '',
    dbPage: 1,
    dbPages: 1,
    dbTotal: 0,
    dbSearch: '',
    dbHealth: 'all',
    dbRecords: [],
    editorRecord: null,
    dangerCallback: null,
    activity: [],
    unreadActivity: 0,
    pollTimer: null
  };

  /* ==================== HELPERS ==================== */
  const $ = (id) => document.getElementById(id);

  function esc(val) {
    if (val === null || val === undefined) return '';
    return String(val)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function fmtNum(v) {
    const n = Number(v);
    return Number.isFinite(n) ? n.toLocaleString('vi-VN') : '0';
  }

  function fmtBytes(bytes) {
    const n = Number(bytes);
    if (!Number.isFinite(n) || n <= 0) return '0 B';
    const units = ['B', 'KB', 'MB', 'GB'];
    const i = Math.min(Math.floor(Math.log(n) / Math.log(1024)), units.length - 1);
    return `${(n / Math.pow(1024, i)).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
  }

  function fmtUptime(sec) {
    const s = Math.max(0, Math.floor(Number(sec) || 0));
    const d = Math.floor(s / 86400);
    const h = Math.floor((s % 86400) / 3600);
    const m = Math.floor((s % 3600) / 60);
    if (d > 0) return `${d}d ${h}h ${m}m`;
    if (h > 0) return `${h}h ${m}m`;
    return `${m}m ${s % 60}s`;
  }

  function timeAgo(ms) {
    if (!ms) return '--';
    const diff = Math.max(0, Math.floor((Date.now() - Number(ms)) / 1000));
    if (diff < 5) return 'vừa xong';
    if (diff < 60) return `${diff}s trước`;
    if (diff < 3600) return `${Math.floor(diff / 60)}p trước`;
    if (diff < 86400) return `${Math.floor(diff / 3600)}g trước`;
    return `${Math.floor(diff / 86400)} ngày trước`;
  }

  function debounce(fn, wait = 200) {
    let t;
    return (...args) => { clearTimeout(t); t = setTimeout(() => fn(...args), wait); };
  }

  function reqId() {
    return window.crypto?.randomUUID
      ? window.crypto.randomUUID()
      : `${Date.now()}-${Math.random().toString(16).slice(2)}`;
  }

  function itemTypeLabel(type) {
    const map = { 0: 'Áo', 1: 'Quần', 2: 'Găng', 3: 'Giày', 4: 'Rada', 5: 'Cải trang', 6: 'Đậu thần', 12: 'Ngọc rồng' };
    return map[Number(type)] || `Loại ${type ?? '?'}`;
  }

  function mapGroupName(map) {
    const p = Number(map.planet_id);
    if (p === 0) return 'Trái Đất';
    if (p === 1) return 'Namếc';
    if (p === 2) return 'Xayda';
    return 'Khu vực đặc biệt';
  }

  function extractMapMobIds(map) {
    if (!Array.isArray(map.mobs)) return [];
    const ids = map.mobs.map(raw => {
      try {
        const arr = Array.isArray(raw) ? raw : JSON.parse(raw);
        return Number(arr[0]);
      } catch { return NaN; }
    });
    return [...new Set(ids.filter(Number.isFinite))];
  }

  function mapName(mapId) {
    const id = Number(mapId);
    return state.mapById.get(id)?.name || MAP_NAMES[id] || `Map #${id}`;
  }

  function itemIconHtml(item, lg = false) {
    const iconId = Number(item?.icon_id);
    const url = Number.isInteger(iconId) && iconId >= 0 ? `/assets/item-icon/${iconId}.png` : '';
    return `<span class="game-icon-box${lg ? ' icon-lg' : ''}"><span class="game-icon-fallback">?</span>${url ? `<img src="${esc(url)}" alt="" loading="lazy" data-game-icon>` : ''}</span>`;
  }

  function resolveBossIconId(boss) {
    // Prefer the game server's portrait. Older snapshots may lack it or use
    // Cooler 2 for both forms of Cumber.
    const name = String(boss?.name || '').trim().toLowerCase();
    const raw = boss?.icon_id;
    const id = raw == null || String(raw).trim() === '' ? -1 : Number(raw);
    const valid = Number.isInteger(id) && id > 0;
    if (name.includes('cumber') && (!valid || id === 3177)) {
      return name.includes('super') || name.includes('ssj') ? 11530 : 11529;
    }
    if (valid) return id;
    if (name.startsWith('super broly')) return 2924;
    if (name === 'broly') return 2893;
    return -1;
  }

  function bossIconHtml(boss) {
    const iconId = resolveBossIconId(boss);
    const url = iconId >= 0 ? `/assets/boss-icon/${iconId}.png?v=x4` : '';
    return `<span class="game-icon-box icon-lg"><span class="game-icon-fallback">${esc(Array.from(String(boss?.name || "?").trim())[0] || "?")}</span>${url ? `<img src="${esc(url)}" alt="" loading="lazy" data-game-icon>` : ''}</span>`;
  }

  function formatOptionText(optId, param) {
    const id = Number(optId);
    const val = Number(param) || 0;
    if (id === RANDOM_HIDDEN_OPTION_ID) {
      return `🎲 ${fmtNum(val)} Dòng ngẫu nhiên (Goku Blue)`;
    }
    const tpl = state.optionById.get(id)?.name || COMMON_OPTIONS[id];
    if (tpl) {
      return tpl.includes('#') ? tpl.replace('#', fmtNum(val)) : (val !== 0 ? `${tpl} (${fmtNum(val)})` : tpl);
    }
    return `Option #${id}${val !== 0 ? `: ${fmtNum(val)}` : ''}`;
  }

  function normalizeOptionParam(id, rawParam, notify = true) {
    let param = Math.trunc(Number(rawParam) || 0);
    if (GC_STAR_OPTION_IDS.has(id) && param > GC_MAX_STARS) {
      param = GC_MAX_STARS;
      if (notify) showToast('Giới hạn sao trang bị', `Option #${id} tối đa ${GC_MAX_STARS} sao.`, 'warn');
    } else if (id === RANDOM_HIDDEN_OPTION_ID) {
      if (param < 1) param = 10;
      else if (param > RANDOM_HIDDEN_MAX_LINES) {
        param = RANDOM_HIDDEN_MAX_LINES;
        if (notify) showToast('Giới hạn dòng ngẫu nhiên', `Option #210 hỗ trợ tối đa ${RANDOM_HIDDEN_MAX_LINES} dòng ngẫu nhiên (mặc định Goku Blue là 10).`, 'warn');
      }
    }
    return param;
  }

  function parseOptionsStr(str) {
    if (!str || typeof str !== 'string') return [];
    return str.split(',').map(s => s.trim()).filter(Boolean).map(part => {
      const [a, b] = part.split(':');
      const id = Number(a);
      const param = Number(b) || 0;
      return Number.isFinite(id) ? { id, param } : null;
    }).filter(Boolean);
  }

  function serializeOptions(list) {
    return (list || []).map(o => `${o.id}:${o.param}`).join(',');
  }

  /* ==================== TOAST & AUDIT LOG ==================== */
  function showToast(title, msg, tone = 'info') {
    const stack = $('toastStack');
    if (!stack) return;
    const el = document.createElement('div');
    el.className = `toast-item toast-${tone}`;
    el.innerHTML = `<div class="toast-content"><strong>${esc(title)}</strong><p>${esc(msg)}</p></div><button class="toast-close" type="button" aria-label="Đóng">×</button>`;
    el.querySelector('.toast-close').addEventListener('click', () => el.remove());
    stack.appendChild(el);
    setTimeout(() => el.remove(), 4500);
  }

  function logActivity(title, detail, icon = '⚡', category = 'data') {
    const entry = {
      title,
      detail,
      icon,
      category,
      time: new Date().toLocaleTimeString('vi-VN', { hour: '2-digit', minute: '2-digit', second: '2-digit' })
    };
    state.activity.unshift(entry);
    if (state.activity.length > 100) state.activity.pop();
    state.unreadActivity += 1;
    const badge = $('activityBadge');
    if (badge) {
      badge.textContent = String(state.unreadActivity);
      badge.hidden = false;
    }
    renderActivityViews();
  }

  function renderActivityViews() {
    const rowHtml = (a) => `<div class="activity-row"><div class="activity-row-left"><span class="activity-ico">${a.icon}</span><div style="min-width:0"><strong>${esc(a.title)}</strong><div class="muted-text">${esc(a.detail)}</div></div></div><small class="muted-text">${esc(a.time)}</small></div>`;
    const recent = state.activity.slice(0, 8);
    const ov = $('ovActivityList');
    if (ov) ov.innerHTML = recent.length ? recent.map(rowHtml).join('') : '<div class="empty-inline">Chưa có thao tác nào trong phiên làm việc.</div>';
    const dr = $('activityDrawerList');
    if (dr) dr.innerHTML = state.activity.length ? state.activity.slice(0, 30).map(rowHtml).join('') : '<div class="empty-inline">Chưa có nhật ký.</div>';

    const full = $('auditFullList');
    if (full) {
      const q = ($('auditSearchInput')?.value || '').trim().toLowerCase();
      const cat = $('auditFilterSelect')?.value || 'all';
      const filtered = state.activity.filter(a => {
        if (cat !== 'all' && a.category !== cat) return false;
        if (q && !a.title.toLowerCase().includes(q) && !a.detail.toLowerCase().includes(q)) return false;
        return true;
      });
      if ($('auditCountMeta')) $('auditCountMeta').textContent = `${filtered.length} thao tác`;
      full.innerHTML = filtered.length ? filtered.map(rowHtml).join('') : '<div class="empty-inline">Không có nhật ký phù hợp.</div>';
    }
  }

  /* ==================== AUTH & API CLIENT ==================== */
  function getToken() {
    return state.adminToken || sessionStorage.getItem('nro_admin_token') || localStorage.getItem('nro_admin_token') || '';
  }

  function setToken(token, remember) {
    state.adminToken = token.trim();
    if (remember) {
      localStorage.setItem('nro_admin_token', state.adminToken);
      sessionStorage.removeItem('nro_admin_token');
    } else {
      sessionStorage.setItem('nro_admin_token', state.adminToken);
      localStorage.removeItem('nro_admin_token');
    }
  }

  function setConnectionUI(mode, label) {
    const pill = $('connectionPill');
    const dot = $('connectionDot');
    const txt = $('connectionLabel');
    if (!pill) return;
    pill.className = 'pill ' + (mode === 'ok' ? 'pill-online' : mode === 'err' ? 'pill-danger' : 'pill-warn');
    if (dot) dot.className = 'pulse-dot ' + (mode === 'ok' ? 'dot-online' : mode === 'err' ? 'dot-danger' : 'dot-warn');
    if (txt) txt.textContent = label;
  }

  function openTokenModal(err = '') {
    $('tokenModal').hidden = false;
    $('tokenInput').type = 'password';
    $('toggleTokenEyeBtn').setAttribute('aria-label', 'Hiện mã quản trị');
    $('tokenInput').value = getToken();
    const errBox = $('tokenErrorBox');
    if (err) { errBox.textContent = err; errBox.hidden = false; } else { errBox.hidden = true; }
    $('tokenInput').focus();
  }

  async function api(path, options = {}) {
    const token = getToken();
    if (!token) {
      setConnectionUI('warn', 'Chưa xác thực');
      openTokenModal();
      throw new Error('Chưa có Admin Token');
    }
    const headers = new Headers(options.headers || {});
    headers.set('Authorization', `Bearer ${token}`);
    const res = await fetch(path, { ...options, credentials: 'same-origin', headers });
    if (res.status === 401) {
      setConnectionUI('err', 'Token không hợp lệ');
      openTokenModal('Admin Token không đúng hoặc đã thay đổi.');
      throw new Error('Admin Token không hợp lệ');
    }
    const text = await res.text();
    let data = {};
    try { data = text ? JSON.parse(text) : {}; } catch { data = { raw: text }; }
    if (!res.ok) {
      throw new Error(data.error || data.message || `Lỗi HTTP ${res.status}`);
    }
    return data;
  }

  async function runCmd(action, fields = {}, opts = {}) {
    const body = new URLSearchParams({ action, request_id: reqId() });
    Object.entries(fields).forEach(([k, v]) => {
      if (v !== undefined && v !== null && String(v).trim() !== '') {
        body.set(k, String(v));
      }
    });
    const res = await api('/api/runtime/command', {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded; charset=UTF-8' },
      body: body.toString()
    });
    if (res?.success === false) throw new Error(res.error || `Lệnh ${action} thất bại`);
    if (!opts.silent) {
      showToast('Thực thi thành công', res.message || `Đã chạy lệnh ${action}`, 'success');
      logActivity(opts.logTitle || `Runtime: ${action}`, res.message || JSON.stringify(fields).slice(0, 90), opts.icon || '⚡', opts.category || 'data');
    }
    return res;
  }

  async function accountApiAction(operation, fields = {}) {
    const body = new URLSearchParams({ operation, request_id: reqId() });
    Object.entries(fields).forEach(([k, v]) => {
      if (v !== undefined && v !== null) body.set(k, String(v));
    });
    const res = await api('/api/accounts/action', {
      method: 'POST',
      headers: { 'Content-Type': 'application/x-www-form-urlencoded; charset=UTF-8' },
      body: body.toString()
    });
    if (res?.success === false) throw new Error(res.error || `Thao tác ${operation} thất bại`);
    showToast('Tài khoản đã cập nhật', res.message || `Hoàn tất ${operation}`, 'success');
    logActivity(`Tài khoản: ${operation}`, res.message || fields.username || fields.ip || 'Hệ thống', '👥', 'account');
    return res;
  }

  /* ==================== CATALOG LOADER ==================== */
  async function loadAllDocs(collection) {
    const limit = 250;
    const first = await api(`/api/data?collection=${encodeURIComponent(collection)}&page=1&limit=${limit}`);
    const pages = Math.max(1, Number(first.pages || 1));
    const chunks = [first];
    if (pages > 1) {
      const rest = await Promise.all(
        Array.from({ length: pages - 1 }, (_, i) =>
          api(`/api/data?collection=${encodeURIComponent(collection)}&page=${i + 2}&limit=${limit}`)
        )
      );
      chunks.push(...rest);
    }
    const docs = [];
    for (const c of chunks) {
      for (const rec of (c.records || [])) {
        if (rec.valid === false || typeof rec.raw !== 'string') continue;
        try { docs.push({ _record: rec, ...JSON.parse(rec.raw) }); } catch {}
      }
    }
    return docs;
  }

  async function ensureCatalogs() {
    if (state.catalogsLoaded) return;
    if (state.catalogsPromise) return state.catalogsPromise;
    state.catalogsPromise = Promise.all([
      loadAllDocs('item_template'),
      loadAllDocs('map_template'),
      loadAllDocs('mob_template'),
      loadAllDocs('item_option_template').catch(() => [])
    ]).then(([items, maps, mobs, opts]) => {
      state.itemCatalog = items
        .map(it => ({
          id: Number(it._id ?? it.id),
          name: String(it.name || `Item #${it._id}`),
          type: Number(it.type),
          gender: Number(it.gender),
          level: Number(it.level || 0),
          icon_id: Number(it.icon_id),
          type_label: itemTypeLabel(it.type)
        }))
        .filter(it => Number.isInteger(it.id))
        .sort((a, b) => a.id - b.id);
      state.itemById = new Map(state.itemCatalog.map(it => [it.id, it]));

      state.optionTemplates = opts
        .map(o => ({ id: Number(o._id ?? o.id), name: String(o.name || `Option #${o._id}`) }))
        .filter(o => Number.isInteger(o.id))
        .sort((a, b) => a.id - b.id);
      state.optionById = new Map(state.optionTemplates.map(o => [o.id, o]));

      state.mobById = new Map(mobs.map(m => [Number(m._id ?? m.id), m]).filter(([id]) => Number.isInteger(id)));

      state.maps = maps
        .map(m => {
          const id = Number(m._id ?? m.id);
          return {
            map_id: id,
            name: String(m.name || MAP_NAMES[id] || `Bản đồ #${id}`),
            zones: Number(m.zones || 0),
            group_name: mapGroupName(m),
            mob_ids: extractMapMobIds(m)
          };
        })
        .filter(m => Number.isInteger(m.map_id))
        .sort((a, b) => a.map_id - b.map_id);
      state.mapById = new Map(state.maps.map(m => [m.map_id, m]));

      state.catalogsLoaded = true;
      populateGlobalCatalogSelects();
    }).catch(err => {
      state.catalogsPromise = null;
      throw err;
    });
    return state.catalogsPromise;
  }

  function populateGlobalCatalogSelects() {
    if ($('buffCatalogCount')) $('buffCatalogCount').textContent = `${fmtNum(state.itemCatalog.length)} vật phẩm`;
    populateOptionSelect('');
    populateItemSelect($('bcItemSelect'), '', 'Không gửi kèm vật phẩm');
    populateItemSelect($('drItemSelect'), '', 'Chọn vật phẩm rơi...');
    populateItemSelect($('spinAddItemSelect'), '', 'Chọn vật phẩm thêm vào vòng quay...');

    const mapHtml = state.maps.map(m => `<option value="${m.map_id}">[#${m.map_id}] ${esc(m.name)} (${esc(m.group_name)})</option>`).join('');
    if ($('cbMapSelect')) $('cbMapSelect').innerHTML = mapHtml;
    if ($('mobOverrideMapSelect')) {
      $('mobOverrideMapSelect').innerHTML = mapHtml;
      syncMobOverrideMobs();
    }
    renderBuffItemGrid();
    renderGiftItemBrowser();
    populateShopOptionSelect('');
    renderShopNewItemGrid();
  }

  function populateItemSelect(selectEl, query = '', placeholder = 'Chọn vật phẩm...') {
    if (!selectEl) return;
    const prev = selectEl.value;
    const q = query.trim().toLowerCase();
    const list = q
      ? state.itemCatalog.filter(it => it.name.toLowerCase().includes(q) || String(it.id).includes(q)).slice(0, 250)
      : state.itemCatalog.slice(0, 400);
    selectEl.innerHTML = `<option value="">${esc(placeholder)}</option>` +
      list.map(it => `<option value="${it.id}">[${it.id}] ${esc(it.name)} (${esc(it.type_label)})</option>`).join('');
    if (prev && [...selectEl.options].some(o => o.value === prev)) selectEl.value = prev;
  }

  function populateOptionSelect(query = '') {
    const sel = $('buffOptSelect');
    if (!sel) return;
    sel.innerHTML = buildOptionSelectOptionsHtml(query);
    if (query.trim() && sel.options.length > 1) sel.selectedIndex = 1;
  }

  /* ==================== RUNTIME STATUS & POLLING ==================== */
  function toggleNavigation(open) {
    const wasOpen = $('sidebar').classList.contains('is-open');
    $('sidebar').classList.toggle('is-open', open);
    $('openSidebarBtn').setAttribute('aria-expanded', String(open));
    if (open) $('closeSidebarBtn').focus();
    else if (wasOpen) $('openSidebarBtn').focus();
  }

  // Keep only this tab's last 30 minutes. Do not fill gaps with invented values.
  const samples = [];
  let runtimeAvailable = false;

  function addPlayerSample(st) {
    const count = Number(st.online_players);
    const stamp = Number(st.updated_at_ms) || Date.now();
    runtimeAvailable = st.online === true && st.online_players != null
      && Number.isSafeInteger(count) && count >= 0 && Number.isFinite(stamp);
    if (runtimeAvailable) {
      const last = samples[samples.length - 1];
      if (last && stamp < last.time) samples.length = 0;
      if (last && stamp === last.time) last.count = count;
      else samples.push({ time: stamp, count });
      while (samples.length > 360 || samples[0].time < stamp - 1800000) samples.shift();
    }
    if (state.view === 'overview') drawPlayerTrend();
  }

  function drawPlayerTrend() {
    const panel = $('playerTrend');
    const summary = $('trendSummary');
    const minutes = Number($('trendRange').value);
    const end = samples.at(-1)?.time ?? Date.now();
    const start = end - minutes * 60000;
    const list = samples.filter(s => s.time >= start);
    if (!runtimeAvailable || list.length < 2) {
      const line = runtimeAvailable ? 'Đã ghi nhận mẫu đầu tiên' : 'Chưa có dữ liệu trực tuyến';
      summary.textContent = 'Cập nhật mỗi 10 giây';
      panel.textContent = line + (runtimeAvailable ? '. Biểu đồ sẽ hiện ở lần cập nhật tiếp theo.' : '.');
      panel.setAttribute('aria-label', panel.textContent);
      return;
    }
    const counts = list.map(s => s.count);
    const min = Math.min(...counts);
    const max = Math.max(...counts);
    const step = Math.max(1, Math.ceil((max - min + 1) / 4));
    const base = Math.max(0, Math.floor((min + max) / 2) - 2 * step);
    const formatter = new Intl.DateTimeFormat('vi-VN', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
    summary.textContent = 'Thấp nhất ' + fmtNum(min) + '   ·   Cao nhất ' + fmtNum(max);
    panel.setAttribute('aria-label', 'Số người chơi trong ' + minutes + ' phút qua. ' + summary.textContent);
    const groups = [];
    for (const [i, sample] of list.entries()) {
      if (!i || sample.time - list[i - 1].time > 25000) groups.push([]);
      groups.at(-1).push({
        x: ((sample.time - start) * 600 / (end - start)).toFixed(2),
        y: (170 - (sample.count - base) * 40 / step).toFixed(2)
      });
    }
    const ticks = [0,1,2,3,4];
    const yLabels = ticks.map(n => '<span>' + fmtNum(base + step * (4 - n)) + '</span>').join('');
    const times = ticks.map(n => '<span>' + formatter.format(start + n * minutes * 15000) + '</span>').join('');
    const grid = ticks.map(n => '<path d="M0 ' + (10 + 40 * n) + 'h600"/>').join('');
    const paths = groups.map(points => {
      const line = 'M' + points.map(p => p.x + ',' + p.y).join(' L');
      const last = points.at(-1);
      return '<path fill="url(#onlineArea)" d="' + line + ' V170 H' + points[0].x + ' Z"/>' +
        '<path class="trend-line" d="' + line + '"/>' +
        '<circle cx="' + last.x + '" cy="' + last.y + '" r="5" fill="#265fec" stroke="white" stroke-width="2"/>';
    }).join('');
    panel.innerHTML = '<div class="trend-axis">' + yLabels + '</div>' +
      '<svg viewBox="0 0 600 190" preserveAspectRatio="none" aria-hidden="true">' +
      '<defs><linearGradient id="onlineArea" x2="0" y2="1"><stop stop-color="#3572ff" stop-opacity=".26"/>' +
      '<stop offset="1" stop-color="#3572ff" stop-opacity=".015"/></linearGradient></defs>' +
      '<g class="trend-grid">' + grid + '</g>' + paths + '</svg><div class="trend-times">' + times + '</div>';
  }


  async function refreshRuntimeStatus(silent = true) {
    try {
      const st = await api('/api/runtime/status');
      state.runtimeStatus = st;
      renderRuntimeEverywhere();
    } catch (err) {
      state.runtimeStatus = { online: false };
      renderRuntimeEverywhere();
      if (!silent) showToast('Game Server chưa phản hồi', err.message, 'warn');
    }
  }

  function renderRuntimeEverywhere() {
    const st = state.runtimeStatus || {};
    const online = st.online === true;

    addPlayerSample(st);

    // Sidebar status card
    const sDot = $('sidebarEngineDot');
    const sTxt = $('sidebarEngineText');
    if (sDot) sDot.className = 'pulse-dot ' + (online ? 'dot-online' : 'dot-danger');
    if (sTxt) sTxt.textContent = online ? `Máy chủ (${fmtNum(st.online_players || 0)} online)` : 'Máy chủ ngoại tuyến';

    const exp = st.exp_rate ?? '--';
    const dExp = st.disciple_exp_rate ?? exp;
    const goldPct = st.gold_rate_percent ?? '--';
    const dropPct = st.item_drop_rate_percent ?? '--';

    if ($('sbRateExp')) $('sbRateExp').textContent = `x${exp}`;
    if ($('sbRateGold')) $('sbRateGold').textContent = `${goldPct}%`;
    if ($('sbRateDrop')) $('sbRateDrop').textContent = `${dropPct}%`;
    if ($('navOnlineBadge')) $('navOnlineBadge').textContent = online ? fmtNum(st.online_players || 0) : 'OFF';

    // Topbar maintenance pill
    const mtPill = $('maintenanceBannerPill');
    if (mtPill) {
      if (st.maintenance || st.maintenance_countdown_secs != null) {
        mtPill.hidden = false;
        $('maintenanceBannerText').textContent = st.maintenance_countdown_secs != null
          ? `Bảo trì sau ${st.maintenance_countdown_secs}s`
          : 'Đang chế độ Bảo trì';
      } else {
        mtPill.hidden = true;
      }
    }

    // Overview KPIs & Telemetry
    if ($('ovEnginePill')) {
      $('ovEnginePill').className = 'status-pill ' + (online ? 'pill-online' : 'pill-danger');
      $('ovEnginePill').textContent = online ? 'Máy chủ hoạt động' : 'Máy chủ ngoại tuyến';
    }
    if ($('ovUpdatedText')) $('ovUpdatedText').textContent = st.updated_at_ms ? `Cập nhật ${timeAgo(st.updated_at_ms)}` : 'Chưa có dữ liệu';
    if ($('ovExpRate')) $('ovExpRate').textContent = `x${exp}`;
    if ($('ovDiscipleRate')) $('ovDiscipleRate').textContent = `x${dExp}`;
    if ($('ovGoldRate')) $('ovGoldRate').textContent = `${goldPct}%`;
    if ($('ovDropRate')) $('ovDropRate').textContent = `${dropPct}%`;

    if ($('ovOnlinePlayers')) $('ovOnlinePlayers').textContent = online ? fmtNum(st.online_players || 0) : '0';
    if ($('ovSessionsSub')) $('ovSessionsSub').textContent = `Phiên: ${fmtNum(st.connected_sessions || 0)} · Đã chạy ${fmtUptime(st.uptime_seconds)}`;
    if ($('ovTickP99')) $('ovTickP99').textContent = `${fmtNum(st.world_tick_p99_us || 0)} µs`;
    if ($('ovTickSub')) $('ovTickSub').textContent = `P95: ${fmtNum(st.world_tick_p95_us || 0)} µs · Max: ${fmtNum(st.world_max_tick_us || 0)} µs · Trễ: ${fmtNum(st.world_overruns || 0)}`;
    if ($('ovAcAlerts')) $('ovAcAlerts').textContent = fmtNum(st.anticheat_alerts || 0);
    if ($('ovAcSub')) $('ovAcSub').textContent = `Kick: ${fmtNum(st.anticheat_kicks || 0)} • Chặn: ${fmtNum((st.anticheat_dropped_moves || 0) + (st.anticheat_dropped_attacks || 0))}`;

    const strictBtn = $('ovToggleAcStrictBtn');
    if (strictBtn) {
      const strict = Boolean(st.anticheat_strict_mode);
      strictBtn.textContent = strict ? 'Kiểm tra nghiêm ngặt · Đang bật' : 'Kiểm tra nghiêm ngặt · Đang tắt';
      strictBtn.className = 'btn btn-sm ' + (strict ? 'btn-danger' : 'btn-secondary');
    }

    if ($('teleCpu')) $('teleCpu').textContent = `${st.cpu_threads || '--'} CPU / ${st.runtime_workers || 7} workers`;
    if ($('teleTicks')) $('teleTicks').textContent = fmtNum(st.world_ticks || 0);
    if ($('teleCmds')) $('teleCmds').textContent = fmtNum(st.world_commands || 0);
    if ($('teleQueue')) $('teleQueue').textContent = `${fmtNum(st.world_queue_depth || 0)} / ${fmtNum(st.world_max_queue || 0)}`;
    if ($('teleAutosave')) $('teleAutosave').textContent = `${fmtNum(st.autosave_runs || 0)} runs / ${fmtNum(st.autosave_saved || 0)} saved`;
    if ($('teleDirty')) $('teleDirty').textContent = `${fmtNum(st.pending_dirty_players || 0)} dirty / ${fmtNum(st.autosave_failed || 0)} lỗi`;
    if ($('telePending')) $('telePending').textContent = fmtNum(st.pending_rewards || 0);
    if ($('teleLiveCounts')) $('teleLiveCounts').textContent = `${st.drop_rules || 0} drop / ${st.shop_overrides || 0} shop / ${st.custom_bosses || 0} boss`;
    if ($('teleNetBlocks')) $('teleNetBlocks').textContent = `${fmtNum(st.net_flood_disconnects || 0)} flood / ${fmtNum(st.net_rate_limit_rejects || 0)} rate`;
    if ($('teleNetBanned')) $('teleNetBanned').textContent = `${fmtNum(st.net_banned_rejects || 0)} IP ban / ${fmtNum(st.net_slow_clients_closed || 0)} slow`;
    if ($('teleAcMoves')) $('teleAcMoves').textContent = fmtNum(st.anticheat_dropped_moves || 0);
    if ($('teleAcAttacks')) $('teleAcAttacks').textContent = fmtNum(st.anticheat_dropped_attacks || 0);

    // Sync Events view rate inputs only if user is not currently typing in them
    const actPct = st.activation_drop_rate_percent ?? state.liveOps?.activation_drop_rate_percent ?? 100;
    if (online && document.activeElement?.closest('#ratesForm') == null) {
      if ($('rateExpInput') && st.exp_rate) $('rateExpInput').value = st.exp_rate;
      if ($('rateDiscipleInput') && st.disciple_exp_rate) $('rateDiscipleInput').value = st.disciple_exp_rate;
      if ($('rateGoldInput') && st.gold_rate_percent) $('rateGoldInput').value = st.gold_rate_percent;
      if ($('rateDropInput') && st.item_drop_rate_percent) $('rateDropInput').value = st.item_drop_rate_percent;
      if ($('rateActivationInput') && st.activation_drop_rate_percent != null) $('rateActivationInput').value = st.activation_drop_rate_percent;
    }
    if (document.activeElement?.closest('#skhRateForm') == null && $('skhRateInput')) {
      $('skhRateInput').value = actPct;
    }
    if ($('setsLiveRatePill')) {
      const mult = (Number(actPct) / 100).toFixed(2).replace(/\.?0+$/, '');
      $('setsLiveRatePill').textContent = Number(actPct) === 0 ? 'Hiện tại: 0% (Đã tắt SKH)' : `Hiện tại: ${actPct}% (x${mult})`;
    }
    if (document.activeElement?.closest('#maintenanceForm') == null) {
      if ($('mtEnabledCheck')) $('mtEnabledCheck').checked = Boolean(st.maintenance);
      if ($('mtMessageInput') && st.maintenance_message) $('mtMessageInput').value = st.maintenance_message;
    }
    const cdPill = $('mtCountdownPill');
    if (cdPill) {
      if (st.maintenance_countdown_secs != null) {
        cdPill.hidden = false;
        cdPill.textContent = `⏳ Còn ${st.maintenance_countdown_secs}s`;
      } else {
        cdPill.hidden = true;
      }
    }
  }

  async function loadLiveOpsState(silent = true) {
    try {
      const res = await runCmd('liveops.inspect', {}, { silent: true });
      state.liveOps = res.data || null;
      if ($('navDropsBadge')) $('navDropsBadge').textContent = fmtNum((state.liveOps?.drop_rules || []).length);
      if ($('bossCustomMetric')) {
        $('bossCustomMetric').textContent = `${(state.liveOps?.custom_bosses || []).length} / ${(state.liveOps?.mob_overrides || []).length}`;
      }
      renderShopSelects();
      renderShopOverridesList();
      renderMobOverridesList();
      renderDropMapList();
      if (state.selectedDropMap) renderMapGoldCard(state.selectedDropMap);
      if (state.liveOps?.activation_drop_rate_percent != null) {
        const pct = state.liveOps.activation_drop_rate_percent;
        if (document.activeElement?.closest('#ratesForm') == null && $('rateActivationInput')) $('rateActivationInput').value = pct;
        if (document.activeElement?.closest('#skhRateForm') == null && $('skhRateInput')) $('skhRateInput').value = pct;
        if ($('setsLiveRatePill')) {
          const mult = (Number(pct) / 100).toFixed(2).replace(/\.?0+$/, '');
          $('setsLiveRatePill').textContent = Number(pct) === 0 ? 'Hiện tại: 0% (Đã tắt SKH)' : `Hiện tại: ${pct}% (x${mult})`;
        }
      }
    } catch (err) {
      if (!silent) showToast('Chưa đọc được LiveOps', err.message, 'warn');
    }
  }

  /* ==================== VIEW 1: OVERVIEW ==================== */
  async function loadOverview() {
    try {
      const [status, cols] = await Promise.all([api('/api/status'), api('/api/collections')]);
      setConnectionUI('ok', 'Đã kết nối');
      if ($('serverServiceMeta')) $('serverServiceMeta').textContent = `${status.service || 'NRO Admin'} v${status.version || '0.1.0'}`;
      state.collections = cols.collections || [];
      const sum = cols.summary || {};
      if ($('ovDbDocs')) $('ovDbDocs').textContent = fmtNum(sum.documents || 0);
      if ($('ovDbSub')) {
        $('ovDbSub').textContent = `${fmtNum(sum.collections || state.collections.length)} bảng • ${fmtBytes(sum.bytes || 0)} • ${sum.invalid ? `${sum.invalid} lỗi` : '100% hợp lệ'}`;
      }
      if (!state.dbCollection && state.collections.length) state.dbCollection = state.collections[0].name;
      await Promise.allSettled([refreshRuntimeStatus(true), loadLiveOpsState(true), loadAccounts(true), loadBosses(true)]);
      startAutoPoll();
    } catch (err) {
      if (!String(err.message).includes('Token')) {
        setConnectionUI('err', 'Mất kết nối');
        showToast('Lỗi kết nối Admin Server', err.message, 'error');
      }
    }
  }

  function startAutoPoll() {
    if (state.pollTimer) return;
    state.pollTimer = setInterval(() => {
      if (getToken() && !document.hidden) {
        refreshRuntimeStatus(true);
        if (state.view === 'bosses') loadBosses(true);
      }
    }, 10000);
  }

  /* ==================== VIEW 2: BUFF ĐỒ & NHÂN VẬT ==================== */
  async function loadBuffView() {
    try {
      await ensureCatalogs();
      renderBuffItemGrid();
      renderBuffOptionsChips();
      renderBuffQueue();
    } catch (err) {
      showToast('Không thể tải danh mục vật phẩm', err.message, 'error');
    }
  }

  async function inspectPlayer(target) {
    const clean = String(target || '').trim();
    if (!clean) return;
    $('buffTargetInput').value = clean;
    try {
      await ensureCatalogs();
      const res = await runCmd('player.inspect', { target: clean }, { silent: true });
      const player = res.data;
      state.currentPlayer = player;
      if (player?.name && !state.recentPlayers.some(p => p.id === player.id)) {
        state.recentPlayers.unshift({ id: player.id, name: player.name });
        if (state.recentPlayers.length > 6) state.recentPlayers.pop();
        renderRecentPlayers();
      }
      renderWarriorProfile();
      renderPlayerBag();
      showToast('Đã tải hồ sơ chiến binh', `${player.name} (#${player.id}) • ${player.online ? 'Đang Online' : 'Offline'}`, 'success');
    } catch (err) {
      state.currentPlayer = null;
      renderWarriorProfile();
      renderPlayerBag();
      showToast('Không tìm thấy nhân vật', err.message, 'error');
    }
  }

  function renderRecentPlayers() {
    const row = $('recentPlayersRow');
    if (!row) return;
    if (!state.recentPlayers.length) { row.hidden = true; return; }
    row.hidden = false;
    row.innerHTML = '<span class="muted-text">Gần đây:</span>' + state.recentPlayers.map(p =>
      `<button type="button" class="chip chip-cyan" data-pick-player="${esc(p.name)}">${esc(p.name)} #${p.id}</button>`
    ).join('');
  }

  function renderWarriorProfile() {
    const card = $('warriorProfileCard');
    if (!card) return;
    const p = state.currentPlayer;
    if (!p) {
      card.innerHTML = `<div class="empty-state-compact"><div class="empty-ico">🥋</div><strong>Chưa chọn nhân vật mục tiêu</strong><p>Nhập tên nhân vật hoặc Player ID ở trên (hoặc bấm nút <b>⚡ Buff</b> từ danh sách Tài khoản) để xem đầy đủ chỉ số, túi đồ và bắt đầu buff đồ trực quan.</p></div>`;
      return;
    }
    const hpPct = Math.max(0, Math.min(100, Math.round(((p.hp || 0) / Math.max(1, p.max_hp || 1)) * 100)));
    const mpPct = Math.max(0, Math.min(100, Math.round(((p.mp || 0) / Math.max(1, p.max_mp || 1)) * 100)));
    const initials = (p.name || 'N').slice(0, 2).toUpperCase();
    card.innerHTML = `
      <div class="warrior-layout">
        <div class="warrior-top">
          <div class="warrior-identity">
            <div class="warrior-avatar">${esc(initials)}</div>
            <div>
              <div class="warrior-name-row">
                <h3>${esc(p.name)}</h3>
                <span class="pill ${p.online ? 'pill-online' : 'pill-muted'}">${p.online ? '● Online' : '○ Offline'}</span>
                <span class="pill pill-gold">ID #${p.id}</span>
                <span class="pill pill-cyan">${esc(p.gender || 'Chiến binh')}</span>
              </div>
              <div class="muted-text" style="margin-top:3px">Account #${p.account_id} • ${esc(mapName(p.map_id))} (Map ${p.map_id}, Khu ${p.zone_id}) • Túi ${p.inventory_used}/${p.inventory_capacity}</div>
            </div>
          </div>
          <div class="chip-row">
            <button type="button" class="chip chip-gold" data-quick-buff="gold100m">+100M Vàng</button>
            <button type="button" class="chip chip-gold" data-quick-buff="gold1b">+1 Tỷ Vàng</button>
            <button type="button" class="chip chip-cyan" data-quick-buff="gems1k">+1.000 Ngọc</button>
            <button type="button" class="chip chip-purple" data-quick-buff="ruby1k">+1.000 Hồng Ngọc</button>
            <button type="button" class="chip chip-cyan" data-quick-buff="tnsm1b">+1 Tỷ TNSM</button>
            <button type="button" class="chip" data-quick-buff="fullvital">❤️ Full HP/KI</button>
            ${p.online ? `<button type="button" class="btn btn-xs btn-danger" data-kick-player="${p.id}">⚡ Kick</button>` : ''}
          </div>
        </div>
        <div class="warrior-bars">
          <div class="vital-bar-wrap">
            <div class="vital-bar-head"><span>HP</span><strong>${fmtNum(p.hp)} / ${fmtNum(p.max_hp)} (${hpPct}%)</strong></div>
            <div class="vital-track"><div class="vital-fill vital-hp" style="width:${hpPct}%"></div></div>
          </div>
          <div class="vital-bar-wrap">
            <div class="vital-bar-head"><span>KI</span><strong>${fmtNum(p.mp)} / ${fmtNum(p.max_mp)} (${mpPct}%)</strong></div>
            <div class="vital-track"><div class="vital-fill vital-mp" style="width:${mpPct}%"></div></div>
          </div>
        </div>
        <div class="warrior-stats-strip">
          <div class="ws-box"><span>Sức mạnh (Pow)</span><strong class="text-danger">${fmtNum(p.power)}</strong></div>
          <div class="ws-box"><span>Tiềm năng (TN)</span><strong class="text-emerald">${fmtNum(p.potential)}</strong></div>
          <div class="ws-box"><span>Sức đánh / Giáp</span><strong>${fmtNum(p.base_damage)} / ${fmtNum(p.base_defense)}</strong></div>
          <div class="ws-box"><span>Chí mạng gốc</span><strong class="text-gold">${p.base_critical || 0}%</strong></div>
          <div class="ws-box"><span>Vàng (Gold)</span><strong class="text-gold">${fmtNum(p.gold)}</strong></div>
          <div class="ws-box"><span>Ngọc / Hồng Ngọc</span><strong class="text-cyan">${fmtNum(p.gems)} / ${fmtNum(p.ruby)}</strong></div>
        </div>
      </div>`;
  }

  function renderPlayerBag() {
    const grid = $('buffBagGrid');
    const meta = $('buffBagMeta');
    if (!grid) return;
    const p = state.currentPlayer;
    if (!p) {
      if (meta) meta.textContent = 'Chưa có dữ liệu túi đồ';
      grid.innerHTML = '<div class="empty-inline">Tra cứu nhân vật để xem toàn bộ vật phẩm &amp; chỉ số trong túi.</div>';
      return;
    }
    const inv = Array.isArray(p.inventory) ? p.inventory : [];
    const q = ($('buffBagSearch')?.value || '').trim().toLowerCase();
    const filtered = inv.filter(slot => {
      if (!q) return true;
      const tpl = state.itemById.get(Number(slot.template_id));
      return String(slot.template_id).includes(q) || (tpl?.name || '').toLowerCase().includes(q) || String(slot.slot) === q;
    });
    if (meta) meta.textContent = `${inv.length} / ${p.inventory_capacity || 0} ô đang dùng (${filtered.length} hiển thị)`;
    if (!filtered.length) {
      grid.innerHTML = '<div class="empty-inline">Không có vật phẩm nào trong túi khớp bộ lọc.</div>';
      return;
    }
    grid.innerHTML = filtered.map(it => {
      const tpl = state.itemById.get(Number(it.template_id)) || { id: it.template_id, name: `Vật phẩm #${it.template_id}`, icon_id: -1 };
      const opts = parseOptionsStr(it.options || '').filter(o => o.id !== 73);
      return `<div class="bag-item-card">
        <div class="bag-item-top">
          ${itemIconHtml(tpl)}
          <div style="min-width:0;flex:1">
            <strong>${esc(tpl.name)}</strong>
            <small>Ô #${it.slot} • ID ${it.template_id} • SL: <b class="text-gold">${fmtNum(it.quantity)}</b></small>
          </div>
        </div>
        ${opts.length ? `<div class="bag-item-opts">${opts.map(o => `<span class="bag-opt-tag">${esc(formatOptionText(o.id, o.param))}</span>`).join('')}</div>` : ''}
        <div class="bag-item-foot">
          <button type="button" class="btn btn-xs btn-ghost" data-clone-bag-item="${it.template_id}" data-clone-opts="${esc(it.options || '')}">📋 Copy để Buff</button>
          ${p.online ? `<button type="button" class="btn btn-xs btn-danger" data-recall-slot="${it.slot}" data-recall-tpl="${it.template_id}" data-recall-pid="${p.id}">Thu hồi</button>` : '<span class="muted-text">Offline</span>'}
        </div>
      </div>`;
    }).join('');
  }

  function renderBuffItemGrid() {
    const grid = $('buffItemGrid');
    if (!grid) return;
    const q = ($('buffItemSearch')?.value || '').trim().toLowerCase();
    const cat = $('buffItemCategory')?.value || 'all';
    const filtered = state.itemCatalog.filter(it => {
      if (cat === 'gear' && !(it.type >= 0 && it.type <= 4)) return false;
      if (cat === 'disguise' && it.type !== 5) return false;
      if (cat === 'dragonball' && it.type !== 12) return false;
      if (cat === 'consumable' && !(it.type === 6 || it.type === 27 || it.type === 29 || it.type === 31)) return false;
      if (cat === 'other' && ((it.type >= 0 && it.type <= 6) || it.type === 12)) return false;
      if (q && !it.name.toLowerCase().includes(q) && !String(it.id).includes(q)) return false;
      return true;
    }).slice(0, 120);

    if (!filtered.length) {
      grid.innerHTML = '<div class="empty-inline">Không tìm thấy vật phẩm phù hợp.</div>';
      return;
    }
    grid.innerHTML = filtered.map(it => `
      <button type="button" class="item-tile${state.selectedBuffItemId === it.id ? ' is-selected' : ''}" data-pick-buff-item="${it.id}">
        ${itemIconHtml(it)}
        <span class="item-tile-meta">
          <strong>${esc(it.name)}</strong>
          <small>#${it.id} • ${esc(it.type_label)}</small>
        </span>
      </button>
    `).join('');
  }

  function selectBuffItem(itemId) {
    const it = state.itemById.get(Number(itemId));
    if (!it) {
      showToast('Không thấy vật phẩm', `ID #${itemId} không có trong item_template.`, 'warn');
      return;
    }
    state.selectedBuffItemId = it.id;
    $('buffSelectedIcon').innerHTML = itemIconHtml(it, true);
    $('buffSelectedName').textContent = `[#${it.id}] ${it.name}`;
    $('buffSelectedMeta').textContent = `${it.type_label} • Icon ${it.icon_id} • Cấp ${it.level}`;
    renderBuffItemGrid();
  }

  function renderBuffOptionsChips() {
    const wrap = $('buffOptionsChips');
    const raw = $('buffOptionsRaw');
    if (raw && document.activeElement !== raw) {
      raw.value = serializeOptions(state.buffOptions);
    }
    if (!wrap) return;
    if (!state.buffOptions.length) {
      wrap.innerHTML = '<span class="muted-text">Mặc định không có option (server tự gắn 73:0).</span>';
      return;
    }
    wrap.innerHTML = state.buffOptions.map((o, idx) => {
      const gold = [50, 77, 103, 14, 107, 5].includes(o.id);
      return `<span class="opt-pill${gold ? ' is-gold' : ''}"><span>${esc(formatOptionText(o.id, o.param))} <small>[${o.id}:${o.param}]</small></span><button type="button" data-del-buff-opt="${idx}" aria-label="Xóa">×</button></span>`;
    }).join('');
  }

  function renderBuffQueue() {
    const list = $('buffQueueList');
    const cnt = $('buffQueueCount');
    const sendBtn = $('buffSendQueueBtn');
    if (cnt) cnt.textContent = String(state.buffQueue.length);
    if (sendBtn) sendBtn.disabled = state.buffQueue.length === 0;
    if (!list) return;
    if (!state.buffQueue.length) {
      list.innerHTML = '<div class="empty-inline">Thêm nhiều vật phẩm vào đây để phát 1 lần duy nhất cho nhân vật.</div>';
      return;
    }
    list.innerHTML = state.buffQueue.map((entry, idx) => {
      const it = state.itemById.get(entry.template_id) || { id: entry.template_id, name: `Item #${entry.template_id}`, icon_id: -1 };
      return `<div class="queue-row">
        <div class="queue-row-left">
          ${itemIconHtml(it)}
          <div style="min-width:0">
            <strong>${esc(it.name)} × ${fmtNum(entry.quantity)}</strong>
            <small>${entry.options ? esc(parseOptionsStr(entry.options).map(o => formatOptionText(o.id, o.param)).join(' • ')) : 'Không option phụ'}</small>
          </div>
        </div>
        <button type="button" class="btn btn-xs btn-danger" data-del-queue="${idx}">✕</button>
      </div>`;
    }).join('');
  }

  function currentBuffTarget() {
    return $('buffTargetInput').value.trim() || (state.currentPlayer ? String(state.currentPlayer.id) : '');
  }

  async function executeQuickBuff(kind) {
    const target = currentBuffTarget();
    if (!target) return showToast('Thiếu nhân vật', 'Vui lòng tra cứu nhân vật trước.', 'warn');
    const p = state.currentPlayer;
    const map = {
      gold100m: { mode: 'add', gold: 100000000 },
      gold1b: { mode: 'add', gold: 1000000000 },
      gems1k: { mode: 'add', gems: 1000 },
      ruby1k: { mode: 'add', ruby: 1000 },
      tnsm1b: { mode: 'add', power: 1000000000, potential: 1000000000 },
      fullvital: { mode: 'set', hp: p?.max_hp || 999999999, mp: p?.max_mp || 999999999 }
    };
    const fields = map[kind];
    if (!fields) return;
    try {
      const res = await runCmd('player.adjust', { target, ...fields }, { logTitle: `Buff nhanh (${kind})`, icon: '⚡', category: 'buff' });
      state.currentPlayer = res.data;
      renderWarriorProfile();
    } catch (err) {
      showToast('Lỗi buff nhanh', err.message, 'error');
    }
  }

  /* ==================== VIEW 3: EVENTS, RATES & MAINTENANCE ==================== */
  let newsEdited = false;
  const newsPost = () => ({
    title:$('eventTitle').value.trim(), summary:$('eventSummary').value.trim(),
    body:$('eventBody').value.trim(), published:$('eventPublished').checked
  });
  function previewPost() {
    const view = $('newsPreview'), post = newsPost();
    view.querySelector('h3').textContent = post.title;
    view.querySelector('p').textContent = post.summary;
    view.querySelector('div').textContent = post.body;
  }
  async function loadEventNews() {
    if (newsEdited) return;
    try {
      const post = await api('/api/event-news',{cache:'no-store'});
      if (newsEdited) return;
      $('eventTitle').value = post.title;
      $('eventSummary').value = post.summary;
      $('eventBody').value = post.body;
      $('eventPublished').checked = post.published;
      $('saveNews').disabled = false;
      $('newsFeedback').textContent = post.published ? 'Bài đang hiển thị trên web người chơi.' : 'Bài đã ẩn.';
      previewPost();
    } catch (error) {
      $('newsFeedback').textContent = 'Chưa đọc được thông báo. ' + error.message;
    }
  }
  async function loadEventsView() {
    await Promise.allSettled([ensureCatalogs(), refreshRuntimeStatus(true), loadEventsRegistry(), loadEventNews()]);
  }

  const noelLocal = sec => new Date((sec + 7 * 3600) * 1000).toISOString().slice(0,16);
  // Use elapsed time since the server response. Leave an administrator's edits intact.
  let noelClock = null;
  function trackNoelStatus(ev) {
    clearInterval(noelClock);
    if (!ev || !ev.enabled) return;
    const received = performance.now();
    noelClock = setInterval(() => {
      const card = $('noelSchedule');
      const pill = card?.querySelector('[data-noel-status]');
      if (!pill) { clearInterval(noelClock); return; }
      const now = ev.now_sec + Math.floor((performance.now() - received) / 1000);
      const active = now >= ev.start_sec && now < ev.end_sec + 60;
      if (active === ev.active) return;
      ev.active = active;
      card.classList.toggle('is-active',active);
      pill.className = 'pill ' + (active ? 'pill-online' : 'pill-muted');
      pill.textContent = active ? 'Đang chạy' : 'Đã kết thúc';
      const count = state.events.filter(e => e.active).length;
      if ($('navEventsBadge')) {
        $('navEventsBadge').hidden = !count;
        $('navEventsBadge').textContent = String(count);
      }
    }, 1000);
  }
  function noelCard(ev) {
    const status = !ev.enabled ? 'Tạm tắt' : ev.active ? 'Đang chạy' : ev.now_sec < ev.start_sec ? 'Chờ mở' : 'Đã kết thúc';
    return `<article id="noelSchedule" class="event-card${ev.active ? ' is-active' : ''}" style="grid-column:1/-1">
      <div class="event-card-head"><div><h4>${esc(ev.name)}</h4><small>Giờ Việt Nam (UTC+7)</small></div>
      <span class="pill ${ev.active ? 'pill-online' : 'pill-muted'}" data-noel-status>${status}</span></div>
      <div class="muted-text">${esc(ev.description)}</div>
      <div style="display:flex;gap:14px;flex-wrap:wrap;align-items:end">
      <label class="field-stack" style="flex:1 1 200px"><span>Bắt đầu</span><input id="noelStart" type="datetime-local" class="input" required min="2020-01-01T07:00" max="2099-12-31T23:59" value="${noelLocal(ev.start_sec)}"></label>
      <label class="field-stack" style="flex:1 1 200px"><span>Kết thúc (hết phút này)</span><input id="noelEnd" type="datetime-local" class="input" required min="2020-01-01T07:00" max="2099-12-31T23:59" value="${noelLocal(ev.end_sec)}"></label>
      <button type="button" class="btn btn-primary" id="saveNoelSchedule">Lưu lịch Noel</button></div>
      <div class="event-card-foot"><small class="muted-text">Lưu lịch không đổi trạng thái bật/tắt.</small>
      <button type="button" class="btn btn-sm ${ev.enabled ? 'btn-danger' : 'btn-emerald'}" data-toggle-event="noel_2026" data-next-enabled="${!ev.enabled}">${ev.enabled ? 'Tắt Noel' : 'Bật Noel'}</button></div></article>`;
  }
  async function saveNoelSchedule(btn) {
    const start=$('noelStart'), end=$('noelEnd');
    if (!start.reportValidity() || !end.reportValidity()) return;
    const seconds = el => Date.parse(el.value + ':00+07:00') / 1000;
    const start_sec=seconds(start), end_sec=seconds(end);
    if (!(start_sec < end_sec)) return showToast('Lịch không hợp lệ','Thời gian kết thúc phải sau thời gian bắt đầu.','error');
    btn.disabled=true;
    try {
      await runCmd('events.schedule', {event_id:'noel_2026', start_sec, end_sec}, {logTitle:'Lưu lịch Noel 2026',category:'event'});
      await loadEventsRegistry();
    } catch(err) { showToast('Không thể lưu lịch Noel',err.message,'error'); }
    finally {btn.disabled=false;}
  }
  async function loadEventsRegistry() {
    const grid = $('eventsCardsGrid');
    if (!grid) return;
    try {
      const res = await api('/api/events');
      const list = Array.isArray(res) ? res : (Array.isArray(res?.data) ? res.data : []);
      state.events = list;
      trackNoelStatus(list.find(ev => ev.id === "noel_2026"));
      const activeCnt = list.filter(e => e.active).length;
      if ($('navEventsBadge')) {
        $('navEventsBadge').hidden = !activeCnt;
        $('navEventsBadge').textContent = String(activeCnt);
      }
      if (!list.length) {
        grid.innerHTML = '<div class="empty-inline">Chưa có sự kiện nào được đăng ký trong server.</div>';
        return;
      }
      grid.innerHTML = list.map(ev => {
        if (ev.id === 'noel_2026') return noelCard(ev);
        const nextTxt = ev.next_run_seconds ? new Date(ev.next_run_seconds * 1000).toLocaleString('vi-VN') : 'Luôn mở / Theo lịch';
        return `<article class="event-card${ev.active ? ' is-active' : ''}">
          <div class="event-card-head">
            <div>
              <h4>${esc(ev.name)}</h4>
              <code>${esc(ev.id)}</code>
            </div>
            <span class="pill ${ev.active ? 'pill-online' : 'pill-muted'}">${ev.active ? '● Đang chạy' : '○ Tạm ngưng'}</span>
          </div>
          <div class="muted-text">${esc(ev.description || 'Sự kiện tự động theo lịch máy chủ.')}</div>
          <div class="event-card-meta">
            <span class="pill pill-gold">Thưởng ×${ev.reward_multiplier ?? 1}</span>
            <span class="pill pill-muted">Ưu tiên: ${ev.priority ?? 0}</span>
            ${ev.exclusivity_group ? `<span class="pill pill-purple">Nhóm: ${esc(ev.exclusivity_group)}</span>` : ''}
          </div>
          <div class="event-card-foot">
            <small class="muted-text">Lịch tới: ${esc(nextTxt)}</small>
            <button type="button" class="btn btn-sm ${ev.enabled ? 'btn-danger' : 'btn-emerald'}" data-toggle-event="${esc(ev.id)}" data-next-enabled="${!ev.enabled}">
              ${ev.enabled ? '⏸ Tắt sự kiện' : '▶ Bật sự kiện'}
            </button>
          </div>
        </article>`;
      }).join('');
    } catch (err) {
      grid.innerHTML = `<div class="empty-inline text-danger">Không thể tải sự kiện: ${esc(err.message)}</div>`;
    }
  }

  /* ==================== VIEW 4: ACCOUNTS ==================== */
  async function loadAccounts(silent = false) {
    try {
      const q = new URLSearchParams({
        page: String(state.accPage),
        limit: '25',
        search: state.accSearch,
        status: state.accStatus
      });
      const data = await api(`/api/accounts?${q.toString()}`);
      state.accounts = data.accounts || [];
      state.accPage = Number(data.page || 1);
      state.accPages = Number(data.pages || 1);
      renderAccounts(data);
    } catch (err) {
      if (!silent) showToast('Lỗi tải tài khoản', err.message, 'error');
    }
  }

  function renderAccounts(data) {
    const s = data.stats || {};
    if ($('navAccountsBadge')) $('navAccountsBadge').textContent = fmtNum(s.total || data.total || 0);
    if ($('accTotalMetric')) $('accTotalMetric').textContent = fmtNum(s.total || 0);
    if ($('accActiveSub')) $('accActiveSub').textContent = `${fmtNum(s.active || 0)} đã kích hoạt`;
    if ($('accOnlineMetric')) $('accOnlineMetric').textContent = fmtNum(s.online || 0);
    if ($('accDauSub')) $('accDauSub').textContent = `DAU: ${fmtNum(s.dau || 0)} • WAU: ${fmtNum(s.wau || 0)}`;
    if ($('accBannedMetric')) $('accBannedMetric').textContent = fmtNum(s.banned || 0);
    if ($('accAdminSub')) $('accAdminSub').textContent = `${fmtNum(s.admins || 0)} Admin / Founder`;
    if ($('accRevenueMetric')) $('accRevenueMetric').textContent = `${fmtNum(s.revenue || 0)} đ`;
    if ($('accTodayRevSub')) $('accTodayRevSub').textContent = `Hôm nay: ${fmtNum(s.revenue_today || 0)} đ`;

    const tbody = $('accTableBody');
    if (!tbody) return;
    if ($('accResultMeta')) $('accResultMeta').textContent = `${fmtNum(data.filtered ?? data.total ?? 0)} tài khoản khớp bộ lọc`;
    if ($('accPageText')) $('accPageText').textContent = `Trang ${state.accPage} / ${state.accPages}`;
    if ($('accPrevBtn')) $('accPrevBtn').disabled = state.accPage <= 1;
    if ($('accNextBtn')) $('accNextBtn').disabled = state.accPage >= state.accPages;
    const start = (state.accPage - 1) * 25 + 1;
    const end = start + state.accounts.length - 1;
    if ($('accRangeText')) $('accRangeText').textContent = state.accounts.length ? `Hiển thị ${start}–${end} / ${fmtNum(data.filtered ?? data.total ?? 0)}` : 'Không có bản ghi';

    if (!state.accounts.length) {
      tbody.innerHTML = '<tr><td colspan="8" class="empty-cell">Không tìm thấy tài khoản nào phù hợp.</td></tr>';
      return;
    }
    tbody.innerHTML = state.accounts.map(a => {
      const role = a.is_founder ? '<span class="pill pill-gold">Founder</span>'
        : a.is_admin ? '<span class="pill pill-purple">Admin</span>'
        : '<span class="pill pill-muted">Người chơi</span>';
      const status = a.banned ? '<span class="pill pill-danger">Bị khóa</span>'
        : a.online ? '<span class="pill pill-online">Trực tuyến</span>'
        : a.active ? '<span class="pill pill-cyan">Đã kích hoạt</span>'
        : '<span class="pill pill-warn">Chưa kích hoạt</span>';
      const playerCell = a.player_name
        ? `<button type="button" class="btn btn-xs btn-ghost" data-jump-buff="${esc(a.player_name)}" title="Mở Buff Đồ cho nhân vật này">${esc(a.player_name)} <small>#${a.player_id}</small></button>`
        : '<span class="muted-text">Chưa tạo NV</span>';
      return `<tr>
        <td><code>#${a.id}</code></td>
        <td><strong>${esc(a.username)}</strong></td>
        <td>${playerCell}</td>
        <td>${role}</td>
        <td><strong class="text-gold">${fmtNum(a.cash || 0)} đ</strong><br><small class="muted-text">Nạp: ${fmtNum(a.danap || 0)} đ</small></td>
        <td><code>${esc(a.ip_address || '--')}</code></td>
        <td>${status}</td>
        <td class="text-right">
          <div class="btn-group" style="justify-content:flex-end">
            <button type="button" class="btn btn-xs btn-secondary" data-acc-act="balance" data-user="${esc(a.username)}" title="Nạp/Trừ Cash">Số dư</button>
            <button type="button" class="btn btn-xs btn-secondary" data-acc-act="reset_pass" data-user="${esc(a.username)}" title="Đổi mật khẩu">Mật khẩu</button>
            <button type="button" class="btn btn-xs ${a.active ? 'btn-ghost' : 'btn-emerald'}" data-acc-act="${a.active ? 'deactivate' : 'activate'}" data-user="${esc(a.username)}" title="${a.active ? 'Hủy kích hoạt' : 'Kích hoạt'}">${a.active ? 'Hủy kích hoạt' : 'Kích hoạt'}</button>
            <button type="button" class="btn btn-xs ${a.banned ? 'btn-cyan' : 'btn-danger'}" data-acc-act="${a.banned ? 'unban' : 'ban'}" data-user="${esc(a.username)}" title="${a.banned ? 'Mở khóa' : 'Khóa tài khoản'}">${a.banned ? 'Mở khóa' : 'Khóa'}</button>
          </div>
        </td>
      </tr>`;
    }).join('');
  }

  /* ==================== VIEW 5: BOSSES & MOBS ==================== */
  async function loadBosses(silent = false) {
    try {
      await ensureCatalogs().catch(() => {});
      const data = await api('/api/bosses');
      state.bosses = Array.isArray(data) ? data : (data.bosses || []);
      state.bossMeta = Array.isArray(data) ? {} : data;
      renderBosses();
      if (!silent) await loadLiveOpsState(true);
    } catch (err) {
      if (!silent) showToast('Lỗi tải Boss Radar', err.message, 'error');
    }
  }

  function renderBosses() {
    const grid = $('bossRadarGrid');
    const all = state.bosses;
    const alive = all.filter(b => b.hp > 0);
    const low = alive.filter(b => (b.hp / Math.max(1, b.max_hp || 1)) < 0.3);
    const uniqMaps = new Set(all.map(b => b.map_id)).size;
    if ($('navBossesBadge')) $('navBossesBadge').textContent = fmtNum(alive.length);
    if ($('bossAliveMetric')) $('bossAliveMetric').textContent = fmtNum(alive.length);
    if ($('bossRegSub')) $('bossRegSub').textContent = `Tổng đăng ký: ${fmtNum(state.bossMeta.registered_bosses || all.length)}`;
    if ($('bossLowMetric')) $('bossLowMetric').textContent = fmtNum(low.length);
    if ($('bossMapsMetric')) $('bossMapsMetric').textContent = fmtNum(uniqMaps);
    if ($('bossUpdatedSub')) $('bossUpdatedSub').textContent = state.bossMeta.updated_at_ms ? `Cập nhật ${timeAgo(state.bossMeta.updated_at_ms)}` : 'Offline';

    const customIds = new Set((state.liveOps?.custom_bosses || []).map(c => Number(c.id)));
    if ($('bossCustomMetric')) $('bossCustomMetric').textContent = `${customIds.size} / ${(state.liveOps?.mob_overrides || []).length}`;

    if (!grid) return;
    const q = state.bossSearch.toLowerCase();
    const filtered = all.filter(b => {
      if (state.bossFilter === 'alive' && b.hp <= 0) return false;
      if (state.bossFilter === 'dead' && b.hp > 0) return false;
      if (q && !(b.name || '').toLowerCase().includes(q) && !mapName(b.map_id).toLowerCase().includes(q) && !String(b.id).includes(q) && !String(b.map_id).includes(q)) return false;
      return true;
    });
    if ($('bossResultMeta')) $('bossResultMeta').textContent = `Hiển thị ${filtered.length} / ${all.length} Boss`;
    if (!filtered.length) {
      grid.innerHTML = '<div class="empty-inline">Không có Boss nào khớp bộ lọc.</div>';
      return;
    }
    grid.innerHTML = filtered.map(b => {
      const isAlive = b.hp > 0;
      const pct = Math.max(0, Math.min(100, Math.round(((b.hp || 0) / Math.max(1, b.max_hp || 1)) * 100)));
      const isCustom = customIds.has(Number(b.id));
      return `<article class="boss-card ${isAlive ? 'boss-alive' : 'boss-dead'}">
        <div class="boss-head">
          ${bossIconHtml(b)}
          <div class="boss-head-info">
            <strong>${esc(b.name || `Boss #${b.id}`)} ${isCustom ? '<span class="pill pill-purple" style="padding:1px 6px;font-size:10px">Event</span>' : ''}</strong>
            <small>${esc(b.map_name || mapName(b.map_id))} (#${b.map_id}) • Khu ${b.zone_id ?? 0} • X:${b.x ?? 0} Y:${b.y ?? 0}</small>
          </div>
          <span class="pill ${isAlive ? 'pill-online' : 'pill-muted'}">${isAlive ? 'SỐNG' : 'HẠ'}</span>
        </div>
        <div class="vital-track"><div class="vital-fill vital-hp" style="width:${pct}%"></div></div>
        <div class="boss-hp-meta"><span>HP: ${fmtNum(b.hp || 0)} / ${fmtNum(b.max_hp || 0)}</span><span>${pct}%</span></div>
        <div class="boss-actions">
          <button type="button" class="btn btn-xs btn-emerald" data-boss-act="respawn" data-boss-id="${b.id}">🔄 Hồi sinh</button>
          <button type="button" class="btn btn-xs btn-cyan" data-boss-act="spawn" data-boss-id="${b.id}" data-boss-map="${b.map_id}">📍 Gọi map...</button>
          <button type="button" class="btn btn-xs btn-secondary" data-boss-act="config" data-boss-id="${b.id}" data-boss-hp="${b.max_hp || 0}">⚙️ Chỉnh HP/Công</button>
          ${isCustom ? `<button type="button" class="btn btn-xs btn-danger" data-boss-act="delete" data-boss-id="${b.id}">🗑 Xóa</button>` : ''}
        </div>
      </article>`;
    }).join('');
  }

  function syncMobOverrideMobs() {
    const mapId = Number($('mobOverrideMapSelect')?.value);
    const mobSel = $('mobOverrideMobSelect');
    if (!mobSel) return;
    const m = state.mapById.get(mapId);
    const mobs = (m?.mob_ids || []).map(id => ({ id, name: state.mobById.get(id)?.name || `Quái #${id}` }));
    mobSel.innerHTML = '<option value="">Tất cả quái trong map</option>' +
      mobs.map(mb => `<option value="${mb.id}">[${mb.id}] ${esc(mb.name)}</option>`).join('');
  }

  function renderMobOverridesList() {
    const wrap = $('mobOverridesList');
    if (!wrap) return;
    const list = state.liveOps?.mob_overrides || [];
    if (!list.length) {
      wrap.innerHTML = '<div class="empty-inline">Chưa có tùy chỉnh quái nào.</div>';
      return;
    }
    wrap.innerHTML = list.map(o => {
      const mobLabel = o.mob_template_id != null
        ? `${state.mobById.get(Number(o.mob_template_id))?.name || 'Quái'} (#${o.mob_template_id})`
        : 'Tất cả quái';
      return `<div class="override-row">
        <div>
          <strong>${esc(mapName(o.map_id))} (#${o.map_id}) — ${esc(mobLabel)}</strong>
          <div class="muted-text">HP: ${o.max_hp ? fmtNum(o.max_hp) : 'Gốc'} • Công: ${o.damage_percent ?? 100}% • TN: ${o.potential_percent ?? 100}% • Rate: ${o.reward_rate_percent ?? 100}%</div>
        </div>
        <button type="button" class="btn btn-xs btn-danger" data-del-mob-ov="${o.map_id}" data-mob-tpl="${o.mob_template_id ?? ''}">↩ Khôi phục gốc</button>
      </div>`;
    }).join('');
  }

  /* ==================== VIEW 6: DROP ATLAS ==================== */
  async function loadDropsView() {
    try {
      await ensureCatalogs();
      await Promise.allSettled([
        loadLiveOpsState(true),
        state.engineDrops ? Promise.resolve() : api('/api/engine-drops').then(d => { state.engineDrops = d || {}; }).catch(() => { state.engineDrops = {}; })
      ]);
      renderDropMapList();
      if (!state.selectedDropMap && state.maps.length) selectDropMap(state.maps[0]);
      else if (state.selectedDropMap) selectDropMap(state.mapById.get(state.selectedDropMap.map_id) || state.selectedDropMap);
    } catch (err) {
      showToast('Lỗi tải Bản đồ rơi đồ', err.message, 'error');
    }
  }

  function renderDropMapList() {
    const list = $('dropMapList');
    if (!list) return;
    const q = state.dropSearch.toLowerCase();
    const goldOvIds = new Set((state.liveOps?.map_gold_overrides || []).map(x => Number(x.map_id)));
    const dropRuleCounts = new Map();
    for (const r of (state.liveOps?.drop_rules || [])) {
      if (r.map_id != null) dropRuleCounts.set(Number(r.map_id), (dropRuleCounts.get(Number(r.map_id)) || 0) + 1);
    }
    const filtered = state.maps.filter(m => !q || m.name.toLowerCase().includes(q) || String(m.map_id).includes(q) || m.group_name.toLowerCase().includes(q));
    if ($('dropMapCountMeta')) $('dropMapCountMeta').textContent = `${filtered.length} / ${state.maps.length} bản đồ`;
    list.innerHTML = filtered.map(m => {
      const hasGold = goldOvIds.has(m.map_id);
      const rc = dropRuleCounts.get(m.map_id) || 0;
      const tags = `${hasGold ? ' 🪙' : ''}${rc ? ` • ${rc} luật` : ''}`;
      return `
      <button type="button" class="map-row-btn${state.selectedDropMap?.map_id === m.map_id ? ' active' : ''}" data-sel-drop-map="${m.map_id}">
        <span class="map-row-id">#${m.map_id}</span>
        <span class="map-row-meta"><strong>${esc(m.name)}${hasGold ? ' <span class="text-gold" title="Đã chỉnh vàng rơi riêng">🪙</span>' : ''}</strong><small>${esc(m.group_name)} • ${m.zones} khu${tags}</small></span>
      </button>`;
    }).join('');
  }

  function renderMapGoldCard(m) {
    if (!m || !$('mapGoldCard')) return;
    const overrides = state.liveOps?.map_gold_overrides || [];
    const ov = overrides.find(x => Number(x.map_id) === Number(m.map_id));
    const defaults = state.liveOps?.default_map_gold_ranges || {};
    const defRange = defaults[String(m.map_id)] || null;
    const globalGoldPct = state.liveOps?.gold_rate_percent ?? state.runtimeStatus?.gold_rate_percent ?? 100;
    const hasRegularMobs = (m.mob_ids || []).some(id => Number(id) !== 0);

    const defText = defRange
      ? `Mặc định gốc: ${fmtNum(defRange.min)} – ${fmtNum(defRange.max)} vàng / bãi (tỷ lệ 20%/quái) • Nhân hệ số Vàng server ${globalGoldPct}%`
      : (hasRegularMobs
          ? `Map không có bảng vàng mặc định riêng • Nếu bật override sẽ rơi theo mức bên dưới (× ${globalGoldPct}% hệ số vàng server).`
          : `Map này không có quái đánh thường (trừ Mộc nhân #0).`);
    if ($('mapGoldDefaultMeta')) $('mapGoldDefaultMeta').textContent = defText;

    const pill = $('mapGoldStatusPill');
    if (pill) {
      if (ov) {
        pill.className = ov.drop_chance_percent === 0 ? 'pill pill-danger' : 'pill pill-gold';
        pill.textContent = ov.drop_chance_percent === 0
          ? '🚫 Đã tắt rơi vàng'
          : `🪙 Đang tùy chỉnh: ${fmtNum(ov.gold_min)}–${fmtNum(ov.gold_max)} (${ov.drop_chance_percent}%)`;
      } else {
        pill.className = 'pill pill-muted';
        pill.textContent = 'Mặc định gốc';
      }
    }
    if ($('mapGoldResetBtn')) $('mapGoldResetBtn').hidden = !ov;

    if (document.activeElement?.closest('#mapGoldForm') == null) {
      const minVal = ov ? ov.gold_min : (defRange ? defRange.min : 1000);
      const maxVal = ov ? ov.gold_max : (defRange ? defRange.max : 5000);
      const chanceVal = ov ? ov.drop_chance_percent : 20;
      if ($('mapGoldMinInput')) $('mapGoldMinInput').value = String(minVal);
      if ($('mapGoldMaxInput')) $('mapGoldMaxInput').value = String(maxVal);
      if ($('mapGoldChanceInput')) $('mapGoldChanceInput').value = String(chanceVal);
    }

    const summary = $('mapGoldOverridesSummary');
    if (summary) {
      if (!overrides.length) {
        summary.hidden = true;
        summary.innerHTML = '';
      } else {
        summary.hidden = false;
        summary.innerHTML = `
          <span class="quick-strip-label">Đang tùy chỉnh (${overrides.length} map):</span>
          ${overrides.map(item => {
            const mp = state.mapById.get(Number(item.map_id));
            const label = mp ? mp.name : `Map #${item.map_id}`;
            const rangeText = item.drop_chance_percent === 0 ? '0%' : `${fmtNum(item.gold_min)}–${fmtNum(item.gold_max)} (${item.drop_chance_percent}%)`;
            return `<button type="button" class="chip ${Number(item.map_id) === Number(m.map_id) ? 'chip-gold' : ''}" data-jump-map-gold="${item.map_id}">#${item.map_id} ${esc(label)}: ${esc(rangeText)}</button>`;
          }).join('')}`;
      }
    }
  }

  function renderDropRuleRow(r) {
    const it = state.itemById.get(Number(r.template_id)) || { id: r.template_id, name: `Item #${r.template_id}`, icon_id: -1 };
    const rate = (Number(r.chance_per_million || 0) / 10000).toFixed(4).replace(/\.?0+$/, '');
    const srcLabel = r.source === 'boss'
      ? (r.source_id != null ? `Boss #${r.source_id}` : 'Mọi Boss')
      : (r.source_id != null ? `${state.mobById.get(Number(r.source_id))?.name || 'Quái'} (#${r.source_id})` : 'Mọi quái');
    const opts = parseOptionsStr(r.options || '');
    return `<div class="drop-card${r.enabled === false ? ' is-disabled' : ''}">
      <div class="drop-card-left">
        ${itemIconHtml(it)}
        <div style="min-width:0">
          <div style="display:flex;align-items:center;gap:6px;flex-wrap:wrap">
            <strong>${esc(it.name)}</strong>
            <span class="pill ${r.enabled !== false ? 'pill-online' : 'pill-muted'}" style="padding:1px 7px;font-size:11px">${r.enabled !== false ? 'Bật' : 'Tắt'}</span>
            ${r.option_profile ? `<span class="pill pill-purple" style="padding:1px 7px;font-size:11px">${esc(r.option_profile)}</span>` : ''}
            ${r.public ? '<span class="pill pill-cyan" style="padding:1px 7px;font-size:11px">Công khai</span>' : ''}
          </div>
          <small class="muted-text">Luật #${r.id} • Item #${r.template_id} • ${esc(srcLabel)} ${r.description ? `• ${esc(r.description)}` : ''}</small>
          ${opts.length ? `<div class="bag-item-opts" style="margin-top:4px">${opts.map(o => `<span class="bag-opt-tag">${esc(formatOptionText(o.id, o.param))}</span>`).join('')}</div>` : ''}
        </div>
      </div>
      <div class="drop-card-right">
        <div class="text-right">
          <div class="drop-rate-tag">${rate}%</div>
          <small class="muted-text">SL: ${r.quantity_min}–${r.quantity_max}</small>
        </div>
        <div class="btn-group">
          <button type="button" class="btn btn-xs btn-secondary" data-drop-edit="${r.id}">Sửa</button>
          <button type="button" class="btn btn-xs ${r.enabled !== false ? 'btn-ghost' : 'btn-emerald'}" data-drop-toggle="${r.id}">${r.enabled !== false ? 'Tắt' : 'Bật'}</button>
          <button type="button" class="btn btn-xs btn-danger" data-drop-del="${r.id}">Xóa</button>
        </div>
      </div>
    </div>`;
  }

  function selectDropMap(m) {
    state.selectedDropMap = m;
    if ($('dropSelMapId')) $('dropSelMapId').textContent = `#${m.map_id}`;
    if ($('dropSelMapName')) $('dropSelMapName').textContent = m.name;
    if ($('dropSelMapMeta')) $('dropSelMapMeta').textContent = `${m.group_name} • ${m.zones} khu vực`;
    if ($('dropSelMapMobs')) {
      $('dropSelMapMobs').innerHTML = m.mob_ids.length
        ? m.mob_ids.map(id => `<span class="pill pill-muted">👾 ${esc(state.mobById.get(id)?.name || `Quái #${id}`)} (#${id})</span>`).join('')
        : '<span class="muted-text">Map này không có quái thường.</span>';
    }
    const rules = state.liveOps?.drop_rules || [];
    const specific = rules.filter(r => r.map_id != null && Number(r.map_id) === m.map_id);
    const global = rules.filter(r => r.map_id == null);
    const eng = (state.engineDrops && state.engineDrops[String(m.map_id)]) || [];

    const engHtml = eng.length
      ? eng.map(g => `<div class="drop-card">
          <div class="drop-card-left">
            <div>
              <strong>⚙️ ${esc(g.label)}</strong>
              <div class="muted-text">${esc((g.items || []).map(i => i.name).join(', '))}${g.condition ? ` • ${esc(g.condition)}` : ''}</div>
            </div>
          </div>
          <div class="drop-card-right">
            <div class="text-right"><div class="drop-rate-tag text-cyan">${esc(g.rate)}</div><small class="muted-text">SL: ${esc(g.quantity)}</small></div>
            <span class="pill pill-muted">Engine</span>
          </div>
        </div>`).join('')
      : '<div class="empty-inline">Không có drop engine đặc biệt tại map này.</div>';

    $('dropRulesContainer').innerHTML = `
      <div>
        <h4 class="drop-group-title">📍 Rơi riêng tại ${esc(m.name)} <span class="pill pill-gold">${specific.length}</span></h4>
        ${specific.length ? specific.map(renderDropRuleRow).join('') : '<div class="empty-inline">Chưa có luật rơi riêng cho map này.</div>'}
      </div>
      <div>
        <h4 class="drop-group-title">🌐 Rơi chung toàn Server <span class="pill pill-cyan">${global.length}</span></h4>
        ${global.length ? global.map(renderDropRuleRow).join('') : '<div class="empty-inline">Chưa có luật rơi toàn server.</div>'}
      </div>
      <div>
        <h4 class="drop-group-title">⚙️ Drop mặc định từ Rust Engine <span class="pill pill-muted">${eng.length}</span></h4>
        ${engHtml}
      </div>`;
    renderMapGoldCard(m);
    renderDropMapList();
  }

  function openDropModal(rule = null) {
    const m = state.selectedDropMap || state.maps[0];
    $('drId').value = rule ? String(rule.id) : '';
    $('dropModalTitle').textContent = rule ? `✎ Chỉnh sửa Luật Rơi #${rule.id}` : '＋ Thêm Luật Rơi Vật Phẩm';
    $('drScope').value = rule && rule.map_id == null ? 'global' : 'specific';
    $('drMapId').value = rule ? (rule.map_id ?? '') : (m?.map_id ?? 0);
    $('drMapId').disabled = $('drScope').value === 'global';
    $('drSource').value = rule?.source || 'mob';
    $('drMobWrap').hidden = $('drSource').value === 'boss';
    $('drBossWrap').hidden = $('drSource').value !== 'boss';

    // Populate map mobs & bosses
    const mapObj = state.mapById.get(Number($('drMapId').value)) || m;
    $('drMobSelect').innerHTML = '<option value="">Mọi quái trong map</option>' +
      (mapObj?.mob_ids || []).map(id => `<option value="${id}">[${id}] ${esc(state.mobById.get(id)?.name || `Quái #${id}`)}</option>`).join('');
    $('drBossSelect').innerHTML = '<option value="">Mọi Boss</option>' +
      state.bosses.map(b => `<option value="${b.id}">[${b.id}] ${esc(b.name)}</option>`).join('');
    if (rule?.source === 'boss') $('drBossSelect').value = rule.source_id != null ? String(rule.source_id) : '';
    else $('drMobSelect').value = rule?.source_id != null ? String(rule.source_id) : '';

    $('drItemSearch').value = '';
    populateItemSelect($('drItemSelect'), '', 'Chọn vật phẩm rơi...');
    if (rule?.template_id != null) {
      if (![...$('drItemSelect').options].some(o => o.value === String(rule.template_id))) {
        const it = state.itemById.get(Number(rule.template_id));
        $('drItemSelect').insertAdjacentHTML('beforeend', `<option value="${rule.template_id}">[${rule.template_id}] ${esc(it?.name || `Item #${rule.template_id}`)}</option>`);
      }
      $('drItemSelect').value = String(rule.template_id);
    }
    $('drRate').value = rule ? (Number(rule.chance_per_million || 0) / 10000).toFixed(4).replace(/\.?0+$/, '') : '10';
    $('drMinQty').value = rule?.quantity_min || 1;
    $('drMaxQty').value = rule?.quantity_max || 1;
    $('drProfile').value = rule?.option_profile || '';
    $('drOptions').value = rule?.options || '';
    $('drDesc').value = rule?.description || (m ? `Rơi tại ${m.name}` : '');
    $('drPublic').checked = Boolean(rule?.public);
    $('drEnabled').checked = rule ? rule.enabled !== false : true;
    $('dropRuleModal').hidden = false;
  }

  /* ==================== VIEW 7: ECONOMY (SHOP, COMBINE, SETS, RANKINGS) ==================== */
  const SHOP_MAX_OPTIONS = 30;

  function itemGenderLabel(g) {
    const n = Number(g);
    if (n === 0) return 'Trái Đất';
    if (n === 1) return 'Namếc';
    if (n === 2) return 'Xayda';
    return 'Mọi hành tinh';
  }

  async function ensureActivationSetsLoaded() {
    if (state.activationSets.length) return;
    try {
      const res = await api('/api/activation-sets');
      if (Array.isArray(res)) state.activationSets = res;
    } catch {}
  }

  async function loadEconomyView() {
    await ensureCatalogs().catch(() => {});
    const tab = state.subtabs.economy;
    if (tab === 'shop') {
      await Promise.allSettled([loadLiveOpsState(false), ensureActivationSetsLoaded()]);
      populateShopSetSelect();
      populateShopOptionSelect($('shopOptSearch')?.value || '');
      renderShopNewItemGrid();
      setShopMode(state.shopMode || 'add', true);
    } else if (tab === 'combine') {
      await loadCombineConfig();
    } else if (tab === 'sets') {
      await Promise.allSettled([loadActivationSets(), refreshRuntimeStatus(true)]);
    } else if (tab === 'rankings') {
      await loadRankings();
    }
  }

  function currentShopObj() {
    return (state.liveOps?.shops || []).find(s => String(s.id) === String($('shopSelect')?.value || ''));
  }

  function currentShopTabObj() {
    const shop = currentShopObj();
    return (shop?.tabs || []).find(t => String(t.id) === String($('shopTabSelect')?.value || ''));
  }

  function findCatalogOffer(shop, itemId) {
    if (!shop) return null;
    for (const t of (shop.tabs || [])) {
      const found = (t.offers || []).find(o => Number(o.item_id) === Number(itemId));
      if (found) return { tab: t, offer: found };
    }
    return null;
  }

  function findShopOverride(shopId, itemId) {
    return (state.liveOps?.shop_overrides || []).find(
      o => Number(o.shop_id) === Number(shopId) && Number(o.item_id) === Number(itemId)
    ) || null;
  }

  function formatShopPrice(shop, offer) {
    if (!offer) return '--';
    const cost = fmtNum(offer.cost ?? 0);
    if (Number(shop?.shop_type) === 3) {
      const payId = Number(offer.icon_item_id || 0);
      const payName = payId === 861
        ? 'Hồng ngọc'
        : (payId === 76 || payId === 188 || payId === 189 || payId === 190
            ? 'Vàng'
            : (state.itemById.get(payId)?.name || `Item #${payId}`));
      return `${cost} × ${payName}`;
    }
    const cur = SHOP_CURRENCY_LABELS[Number(offer.currency_type)] || `Tiền #${offer.currency_type}`;
    return `${cost} ${cur}`;
  }

  function effectiveTabOffers(shop, tab) {
    if (!shop || !tab) return [];
    const overrides = (state.liveOps?.shop_overrides || []).filter(o => Number(o.shop_id) === Number(shop.id));
    const ovByItem = new Map(overrides.map(o => [Number(o.item_id), o]));
    const result = [];
    for (const offer of (tab.offers || [])) {
      const id = Number(offer.item_id);
      if (ovByItem.has(id)) continue;
      result.push({ ...offer, tab_id: tab.id, _source: 'catalog' });
    }
    for (const ov of overrides) {
      if (ov.removed) continue;
      if (Number(ov.tab_id) !== Number(tab.id)) continue;
      const inCatalog = Boolean(findCatalogOffer(shop, ov.item_id));
      result.push({ ...ov, _source: inCatalog ? 'edited' : 'new' });
    }
    return result;
  }

  function currentShopItemId() {
    if (state.shopMode === 'add') return state.shopSelectedNewItemId;
    const raw = $('shopItemSelect')?.value;
    return raw !== '' && raw != null ? Number(raw) : null;
  }

  function populateShopOptionSelect(query = '') {
    const sel = $('shopOptSelect');
    if (!sel) return;
    sel.innerHTML = buildOptionSelectOptionsHtml(query);
    if (String(query || '').trim() && sel.options.length > 1) sel.selectedIndex = 1;
  }

  function populateShopSetSelect() {
    const sel = $('shopSetSelect');
    if (!sel) return;
    const sets = state.activationSets || [];
    sel.innerHTML = `<option value="">✨ Gắn nhanh 1 trong ${sets.length || 21} Set Kích Hoạt...</option>` +
      sets.map((s, idx) => `<option value="${idx}">${esc(s.name)} — ${esc(s.bonus)}</option>`).join('');
  }

  function renderShopNewItemGrid() {
    const grid = $('shopNewItemGrid');
    if (!grid) return;
    const q = ($('shopNewItemSearch')?.value || '').trim().toLowerCase();
    const cat = $('shopNewItemCategory')?.value || 'all';
    const list = state.itemCatalog.filter(it => {
      if (cat === 'gear' && !(it.type >= 0 && it.type <= 4)) return false;
      if (cat === 'disguise' && it.type !== 5) return false;
      if (cat === 'dragonball' && it.type !== 12) return false;
      if (cat === 'consumable' && !(it.type === 6 || it.type === 27 || it.type === 29 || it.type === 31)) return false;
      if (cat === 'other' && ((it.type >= 0 && it.type <= 6) || it.type === 12)) return false;
      if (q && !it.name.toLowerCase().includes(q) && !String(it.id).includes(q)) return false;
      return true;
    }).slice(0, 80);

    if (!list.length) {
      grid.innerHTML = '<div class="empty-inline">Không tìm thấy vật phẩm khớp bộ lọc.</div>';
      return;
    }
    grid.innerHTML = list.map(it => `
      <button type="button" class="item-tile${Number(state.shopSelectedNewItemId) === it.id ? ' is-selected' : ''}" data-shop-pick-new="${it.id}">
        ${itemIconHtml(it)}
        <span class="item-tile-meta"><strong>${esc(it.name)}</strong><small>#${it.id} • ${esc(it.type_label)}</small></span>
      </button>`).join('');
  }

  function renderShopOptionsChips(skipRaw = false) {
    const wrap = $('shopOptionsChips');
    if (wrap) {
      if (!state.shopOptions.length) {
        wrap.innerHTML = '<span class="muted-text">Chưa gắn dòng phụ (server dùng mặc định).</span>';
      } else {
        wrap.innerHTML = state.shopOptions.map((o, i) => {
          const tone = optionPillToneClass(o.id);
          const tpl = state.optionById.get(Number(o.id))?.name || COMMON_OPTIONS[Number(o.id)] || `Option #${o.id}`;
          const hasParam = tpl.includes('#') || Number(o.param) !== 0;
          return `<span class="gc-opt-pill-edit ${tone}" title="[#${o.id}] ${esc(formatOptionText(o.id, o.param))}">
            <span>${esc(formatOptionTemplateLabel(o.id))}</span>
            ${hasParam ? `<input type="number" class="gc-opt-param-input" value="${Number(o.param) || 0}" data-shop-opt-param="${i}" aria-label="Giá trị option #${o.id}">` : ''}
            <small>[#${o.id}]</small>
            <button type="button" class="gc-opt-del-btn" data-shop-opt-del="${i}" aria-label="Xóa dòng">×</button>
          </span>`;
        }).join('');
      }
    }
    if (!skipRaw && $('shopOptionsInput') && document.activeElement !== $('shopOptionsInput')) {
      $('shopOptionsInput').value = serializeOptions(state.shopOptions);
    }
  }

  function mergeShopOptions(list) {
    for (const rawOpt of (list || [])) {
      const id = Math.trunc(Number(rawOpt.id));
      if (!Number.isFinite(id)) continue;
      const param = normalizeOptionParam(id, rawOpt.param, true);
      const existing = state.shopOptions.find(o => o.id === id);
      if (existing) {
        existing.param = param;
      } else {
        if (state.shopOptions.length >= SHOP_MAX_OPTIONS) {
          showToast('Đạt giới hạn dòng', `Mỗi sản phẩm shop tối đa ${SHOP_MAX_OPTIONS} dòng chỉ số.`, 'warn');
          break;
        }
        state.shopOptions.push({ id, param });
      }
    }
    renderShopOptionsChips();
  }

  function updateShopPricingUI() {
    const shop = currentShopObj();
    const itemId = currentShopItemId();
    const isExchange = Number(shop?.shop_type) === 3;
    const isUnmigrated = shop && (SHOP_UNMIGRATED_TAGS.has(shop.tag_name) || (Number(shop.shop_type) !== 0 && Number(shop.shop_type) !== 3));
    const isSantaWarn = shop && itemId != null && SANTA_EXCLUSIVE_ITEMS.has(Number(itemId)) && Number(shop.npc_id) !== 39;

    if ($('shopCurrencyWrap')) $('shopCurrencyWrap').hidden = isExchange;
    if ($('shopCostQuickRow')) $('shopCostQuickRow').hidden = isExchange;
    if ($('shopPayItemQuickRow')) $('shopPayItemQuickRow').hidden = !isExchange;
    if ($('shopCostLabel')) $('shopCostLabel').textContent = isExchange ? 'Số lượng item thanh toán' : 'Giá bán';
    if ($('shopIconItemLabel')) $('shopIconItemLabel').textContent = isExchange ? 'ID vật phẩm thanh toán (bắt buộc)' : 'Icon hiển thị (tự lấy theo item)';

    const notice = $('shopTypeNotice');
    if (notice) {
      if (isUnmigrated) {
        notice.hidden = false;
        notice.className = 'shop-type-notice is-warn';
        notice.innerHTML = `⚠️ Shop <b>${esc(shop.npc_name || shop.tag_name)}</b> (Loại ${shop.shop_type}${shop.tag_name ? ` / ${esc(shop.tag_name)}` : ''}) chưa hỗ trợ bán trực tiếp. Hãy chọn shop Loại 0 (Bunma, Santa, Uron, Bà Hạt Mít...) hoặc Loại 3 (Quy Lão, Fide, Bardock...).`;
      } else if (isSantaWarn) {
        notice.hidden = false;
        notice.className = 'shop-type-notice is-warn';
        notice.innerHTML = `🎅 Vật phẩm <b>#${itemId}</b> thuộc danh sách độc quyền <b>Shop Santa (NPC #39)</b> nên sẽ bị lọc nếu thêm vào NPC khác. <button type="button" class="btn btn-xs btn-gold" data-shop-jump-santa="1" style="margin-left:6px">Chuyển sang Shop Santa</button>`;
      } else if (isExchange) {
        notice.hidden = false;
        notice.className = 'shop-type-notice';
        notice.innerHTML = `🔄 <b>Shop Đổi Vật Phẩm (Loại 3):</b> Người chơi dùng <b>Số lượng</b> × <b>Vật phẩm thanh toán</b> (VD: Thỏi vàng #457, Hồng ngọc #861, Xu NRO Chill #1705) để mua.`;
      } else {
        notice.hidden = true;
        notice.innerHTML = '';
      }
    }
    if ($('shopSubmitBtn')) $('shopSubmitBtn').disabled = Boolean(isUnmigrated);
  }

  function setShopMode(mode, keepSelection = false) {
    state.shopMode = mode === 'edit' ? 'edit' : 'add';
    const isAdd = state.shopMode === 'add';
    if ($('shopModeAddBtn')) {
      $('shopModeAddBtn').className = `btn btn-sm ${isAdd ? 'btn-emerald' : 'btn-secondary'}`;
    }
    if ($('shopModeEditBtn')) {
      $('shopModeEditBtn').className = `btn btn-sm ${!isAdd ? 'btn-cyan' : 'btn-secondary'}`;
    }
    if ($('shopAddPickerWrap')) $('shopAddPickerWrap').hidden = !isAdd;
    if ($('shopEditPickerWrap')) $('shopEditPickerWrap').hidden = isAdd;

    if (isAdd) {
      if (!keepSelection && state.shopSelectedNewItemId == null && state.itemCatalog.length) {
        selectShopNewItem(1228);
      } else {
        syncShopOfferFields();
      }
    } else {
      renderShopOffers();
    }
  }

  function selectShopNewItem(id) {
    const numId = Number(id);
    if (!Number.isInteger(numId)) return;
    state.shopSelectedNewItemId = numId;
    const shop = currentShopObj();
    const existingOv = shop ? findShopOverride(shop.id, numId) : null;
    const existingCat = shop ? findCatalogOffer(shop, numId)?.offer : null;
    const existing = existingOv || existingCat;

    if (existing) {
      $('shopCurrencySelect').value = String(existing.currency_type ?? 0);
      $('shopCostInput').value = existing.cost ?? 0;
      $('shopIconItemInput').value = existing.icon_item_id ?? numId;
      $('shopIsNewCheck').checked = Boolean(existing.is_new);
      $('shopIsSellCheck').checked = existing.is_sell !== false;
      state.shopOptions = parseOptionsStr(existing.options || '').filter(o => o.id !== 73);
    } else {
      const isExchange = Number(shop?.shop_type) === 3;
      if (isExchange) {
        const curPay = Number($('shopIconItemInput')?.value || 0);
        if (!curPay || curPay === numId) $('shopIconItemInput').value = '457';
        $('shopCostInput').value = '10';
      } else {
        $('shopIconItemInput').value = String(numId);
        if (!$('shopCostInput').value || Number($('shopCostInput').value) <= 0) $('shopCostInput').value = '100';
      }
      $('shopIsNewCheck').checked = true;
      $('shopIsSellCheck').checked = true;
      state.shopOptions = [];
    }
    renderShopOptionsChips();
    renderShopNewItemGrid();
    syncShopOfferFields();
  }

  function renderShopSelects() {
    const shops = state.liveOps?.shops || [];
    const sel = $('shopSelect');
    if (!sel) return;
    const prev = sel.value;
    sel.innerHTML = '<option value="">Chọn NPC Shop...</option>' +
      shops.map(s => {
        const unmig = SHOP_UNMIGRATED_TAGS.has(s.tag_name) || (Number(s.shop_type) !== 0 && Number(s.shop_type) !== 3);
        const typeTag = Number(s.shop_type) === 3 ? 'Đổi Item' : `Loại ${s.shop_type}`;
        return `<option value="${s.id}">[#${s.id}] ${esc(s.npc_name || s.tag_name || 'Shop')}${s.tag_name ? ` (${esc(s.tag_name)})` : ''} — ${typeTag}${unmig ? ' [Chỉ xem]' : ''}</option>`;
      }).join('');
    if (prev && shops.some(s => String(s.id) === prev)) {
      sel.value = prev;
    } else if (shops.length) {
      const preferred = shops.find(s => Number(s.npc_id) === 39 && Number(s.shop_type) === 0)
        || shops.find(s => Number(s.shop_type) === 0 && !SHOP_UNMIGRATED_TAGS.has(s.tag_name))
        || shops[0];
      sel.value = String(preferred.id);
    }
    renderShopTabs();
  }

  function renderShopTabs() {
    const shop = currentShopObj();
    const sel = $('shopTabSelect');
    if (!sel) return;
    const prev = sel.value;
    const tabs = shop?.tabs || [];
    sel.innerHTML = tabs.map(t => {
      const count = effectiveTabOffers(shop, t).length;
      return `<option value="${t.id}">Tab ${Number(t.index) + 1}: ${esc((t.name || `#${t.id}`).replace(/\n/g, ' '))} (${count} món)</option>`;
    }).join('');
    if (prev && tabs.some(t => String(t.id) === prev)) sel.value = prev;
    renderShopOffers();
    renderShopTabLiveGrid();
  }

  function renderShopOffers() {
    const shop = currentShopObj();
    const tab = currentShopTabObj();
    const sel = $('shopItemSelect');
    if (!sel) return;
    const prev = sel.value;
    const offers = effectiveTabOffers(shop, tab);
    sel.innerHTML = offers.length
      ? offers.map(o => {
          const it = state.itemById.get(Number(o.item_id));
          const prefix = o._source === 'new' ? '[MỚI] ' : (o._source === 'edited' ? '[ĐÃ SỬA] ' : '');
          return `<option value="${o.item_id}">${prefix}[${o.item_id}] ${esc(it?.name || `Item #${o.item_id}`)} — ${esc(formatShopPrice(shop, o))}</option>`;
        }).join('')
      : '<option value="">Tab này chưa có mặt hàng nào</option>';
    if (prev && offers.some(o => String(o.item_id) === prev)) sel.value = prev;
    syncShopOfferFields();
    renderShopTabLiveGrid();
  }

  function syncShopOfferFields() {
    const shop = currentShopObj();
    const tab = currentShopTabObj();
    const preview = $('shopOfferPreview');
    const isAdd = state.shopMode === 'add';
    const itemId = currentShopItemId();

    if (itemId == null || !shop) {
      if (preview) preview.hidden = true;
      if ($('shopHideItemBtn')) $('shopHideItemBtn').hidden = true;
      if ($('shopResetItemBtn')) $('shopResetItemBtn').hidden = true;
      updateShopPricingUI();
      return;
    }

    const it = state.itemById.get(Number(itemId)) || { id: itemId, name: `Item #${itemId}`, icon_id: -1, gender: 3, type_label: 'Vật phẩm' };
    const ov = findShopOverride(shop.id, itemId);
    const catMatch = findCatalogOffer(shop, itemId);
    const effective = ov && !ov.removed ? ov : (catMatch?.offer || null);

    if (!isAdd && effective) {
      $('shopCurrencySelect').value = String(effective.currency_type ?? 0);
      $('shopCostInput').value = effective.cost ?? 0;
      $('shopIconItemInput').value = effective.icon_item_id ?? itemId;
      $('shopIsNewCheck').checked = Boolean(effective.is_new);
      $('shopIsSellCheck').checked = effective.is_sell !== false;
      state.shopOptions = parseOptionsStr(effective.options || '').filter(o => o.id !== 73);
      renderShopOptionsChips();
    }

    if (preview) {
      preview.hidden = false;
      $('shopOfferIcon').innerHTML = itemIconHtml(it, true);
      $('shopOfferName').textContent = `[#${it.id}] ${it.name}`;
      const genderText = itemGenderLabel(it.gender);
      $('shopOfferMeta').textContent = effective
        ? `${it.type_label || 'Vật phẩm'} • ${genderText} • Đang bán: ${formatShopPrice(shop, effective)}`
        : `${it.type_label || 'Vật phẩm'} • ${genderText} • Thêm mới vào ${shop.npc_name || 'Shop'} / ${(tab?.name || 'Tab').replace(/\n/g, ' ')}`;
    }

    const pill = $('shopOfferStatusPill');
    if (pill) {
      if (ov?.removed) {
        pill.className = 'pill pill-danger';
        pill.textContent = '🙈 Đang bị ẩn';
      } else if (ov && !catMatch) {
        pill.className = 'pill pill-online';
        pill.textContent = '➕ Mới thêm Live';
      } else if (ov && catMatch) {
        pill.className = 'pill pill-gold';
        pill.textContent = '✏️ Đã sửa Live';
      } else if (catMatch) {
        pill.className = 'pill pill-cyan';
        pill.textContent = '📦 Hàng gốc Shop';
      } else {
        pill.className = 'pill pill-online';
        pill.textContent = '➕ Sản phẩm mới';
      }
    }

    if ($('shopSubmitBtn')) {
      $('shopSubmitBtn').textContent = (catMatch || (ov && !ov.removed))
        ? '💾 Cập nhật sản phẩm trong Shop'
        : '➕ Thêm sản phẩm vào Shop ngay';
    }
    if ($('shopHideItemBtn')) $('shopHideItemBtn').hidden = !(catMatch || (ov && !ov.removed));
    if ($('shopResetItemBtn')) {
      $('shopResetItemBtn').hidden = !ov;
      $('shopResetItemBtn').textContent = (ov && !catMatch) ? '🗑 Gỡ sản phẩm đã thêm' : '↩ Trả về gốc';
    }
    updateShopPricingUI();
  }

  function renderShopOverridesList() {
    const wrap = $('shopOverridesList');
    if (!wrap) return;
    const list = state.liveOps?.shop_overrides || [];
    const shops = state.liveOps?.shops || [];
    if ($('shopOverridesMeta')) {
      $('shopOverridesMeta').textContent = list.length
        ? `${list.length} tùy chỉnh Live đang hoạt động (tự lưu bền vững)`
        : 'Các sản phẩm mới thêm, đổi giá hoặc ẩn khỏi Shop.';
    }
    if (!list.length) {
      wrap.innerHTML = '<div class="empty-inline">Chưa có sản phẩm nào được thêm mới, chỉnh giá hoặc ẩn.</div>';
      return;
    }
    wrap.innerHTML = list.map(o => {
      const it = state.itemById.get(Number(o.item_id)) || { id: o.item_id, name: `Item #${o.item_id}`, icon_id: -1 };
      const shop = shops.find(s => Number(s.id) === Number(o.shop_id));
      const tab = (shop?.tabs || []).find(t => Number(t.id) === Number(o.tab_id));
      const inCatalog = Boolean(findCatalogOffer(shop, o.item_id));
      const badge = o.removed
        ? '<span class="pill pill-danger" style="padding:1px 6px;font-size:10px">🙈 Đã ẩn</span>'
        : (!inCatalog
            ? '<span class="pill pill-online" style="padding:1px 6px;font-size:10px">➕ Mới thêm</span>'
            : '<span class="pill pill-gold" style="padding:1px 6px;font-size:10px">✏️ Đã sửa</span>');
      const opts = parseOptionsStr(o.options || '').filter(x => x.id !== 73);
      return `<div class="shop-override-card">
        <div class="shop-override-head">
          <div class="queue-row-left">
            ${itemIconHtml(it)}
            <div>
              <strong>${esc(it.name)} ${badge}</strong>
              <small>${esc(shop?.npc_name || `Shop #${o.shop_id}`)} • ${esc((tab?.name || `Tab #${o.tab_id}`).replace(/\n/g, ' '))}${!o.removed ? ` • Giá: <b class="text-gold">${esc(formatShopPrice(shop, o))}</b>` : ''}</small>
            </div>
          </div>
          <div class="btn-group">
            ${!o.removed ? `<button type="button" class="btn btn-xs btn-cyan" data-shop-edit-ov="${o.shop_id}:${o.tab_id}:${o.item_id}">✏️ Sửa</button>` : ''}
            <button type="button" class="btn btn-xs btn-ghost" data-shop-reset="${o.shop_id}" data-shop-item="${o.item_id}">${!inCatalog && !o.removed ? '🗑 Gỡ' : '↩ Trả gốc'}</button>
          </div>
        </div>
        ${opts.length ? `<div class="bag-item-opts">${opts.map(x => `<span class="bag-opt-tag">${esc(formatOptionText(x.id, x.param))}</span>`).join('')}</div>` : ''}
      </div>`;
    }).join('');
  }

  function renderShopTabLiveGrid() {
    const grid = $('shopTabLiveGrid');
    if (!grid) return;
    const shop = currentShopObj();
    const tab = currentShopTabObj();
    if (!shop || !tab) {
      grid.innerHTML = '<div class="empty-inline">Chọn NPC Shop và Tab để xem danh sách mặt hàng đang bán.</div>';
      return;
    }
    const q = ($('shopTabGridSearch')?.value || '').trim().toLowerCase();
    const allOffers = effectiveTabOffers(shop, tab);
    const filtered = allOffers.filter(o => {
      if (!q) return true;
      const it = state.itemById.get(Number(o.item_id));
      return String(o.item_id).includes(q) || (it?.name || '').toLowerCase().includes(q);
    });
    if ($('shopTabGridMeta')) {
      $('shopTabGridMeta').textContent = `${filtered.length} / ${allOffers.length} mặt hàng tại ${shop.npc_name || `Shop #${shop.id}`} — ${(tab.name || `Tab #${tab.id}`).replace(/\n/g, ' ')}`;
    }
    if (!filtered.length) {
      grid.innerHTML = '<div class="empty-inline">Tab này chưa có mặt hàng nào khớp bộ lọc.</div>';
      return;
    }
    grid.innerHTML = filtered.map(o => {
      const it = state.itemById.get(Number(o.item_id)) || { id: o.item_id, name: `Item #${o.item_id}`, icon_id: -1 };
      const opts = parseOptionsStr(o.options || '').filter(x => x.id !== 73);
      const badge = o._source === 'new'
        ? '<span class="pill pill-online" style="padding:1px 6px;font-size:10px">➕ Mới</span>'
        : (o._source === 'edited'
            ? '<span class="pill pill-gold" style="padding:1px 6px;font-size:10px">✏️ Sửa</span>'
            : (o.is_new ? '<span class="pill pill-cyan" style="padding:1px 6px;font-size:10px">NEW</span>' : ''));
      const cls = o._source === 'new' ? ' is-new-live' : (o._source === 'edited' ? ' is-edited-live' : '');
      return `<button type="button" class="shop-offer-card${cls}" data-shop-pick-tab-offer="${o.item_id}">
        <div class="shop-offer-card-top">
          ${itemIconHtml(it)}
          <div class="shop-offer-card-meta">
            <strong>${esc(it.name)}</strong>
            <small>#${o.item_id} • ${esc(itemGenderLabel(it.gender))}</small>
          </div>
          ${badge}
        </div>
        <div class="shop-offer-card-price">${esc(formatShopPrice(shop, o))}${o.is_sell === false ? ' <span class="text-danger">(Ngừng bán)</span>' : ''}</div>
        ${opts.length ? `<div class="bag-item-opts">${opts.slice(0, 3).map(x => `<span class="bag-opt-tag">${esc(formatOptionText(x.id, x.param))}</span>`).join('')}${opts.length > 3 ? `<span class="bag-opt-tag">+${opts.length - 3} dòng</span>` : ''}</div>` : ''}
      </button>`;
    }).join('');
  }

  async function loadCombineConfig() {
    try {
      const res = await api('/api/combine-config');
      const cfg = res.data || res;
      state.combineConfig = cfg;
      $('combineReq228Check').checked = Boolean(cfg.require_option_228_for_high_star_upgrade);
      const ratios = cfg.pha_le_hoa_ratios || [70, 50, 30, 20, 10, 5, 0.5, 0.25];
      const golds = cfg.pha_le_hoa_golds || [];
      const gems = cfg.pha_le_hoa_gems || [];
      const ep = cfg.ep_sao_gem_costs || [];
      $('combineTableBody').innerHTML = [0, 1, 2, 3, 4, 5, 6, 7].map(s => `<tr>
        <td><strong>Sao ${s} → ${s + 1}</strong></td>
        <td><input type="number" step="0.01" min="0.01" max="100" class="input-inline" id="cbRatio_${s}" value="${ratios[s] ?? 1}"> %</td>
        <td><input type="number" min="0" class="input-inline" id="cbGold_${s}" value="${golds[s] ?? 0}"></td>
        <td><input type="number" min="0" class="input-inline" id="cbGem_${s}" value="${gems[s] ?? 0}"></td>
        <td><input type="number" min="0" class="input-inline" id="cbEp_${s}" value="${ep[s] ?? 10}"></td>
      </tr>`).join('');
    } catch (err) {
      showToast('Không thể tải cấu hình Combine', err.message, 'error');
    }
  }

  async function loadActivationSets() {
    try {
      if (!state.activationSets.length) {
        const res = await api('/api/activation-sets');
        state.activationSets = Array.isArray(res) ? res : [];
      }
      renderActivationSets();
    } catch (err) {
      showToast('Lỗi tải Set Kích Hoạt', err.message, 'error');
    }
  }

  function renderActivationSets() {
    const q = ($('setsSearchInput')?.value || '').trim().toLowerCase();
    const list = state.activationSets.filter(s =>
      !q || s.name.toLowerCase().includes(q) || s.bonus.toLowerCase().includes(q) || (s.options || []).join(',').includes(q)
    );
    $('setsTableBody').innerHTML = list.map(s => {
      const ok = s.consumer === 'implemented';
      const optStr = (s.options || []).map(o => `${o}:0`).join(',');
      return `<tr>
        <td><strong>${esc(s.name)}</strong></td>
        <td>${(s.options || []).map(o => `<code>${o}</code>`).join(' ')}</td>
        <td>${esc(s.bonus)}</td>
        <td><span class="pill ${ok ? 'pill-online' : 'pill-warn'}">${ok ? 'Đã kích hoạt' : 'Chưa chạy (No-op)'}</span></td>
        <td class="text-right"><button type="button" class="btn btn-xs btn-gold" data-apply-set-opts="${esc(optStr)}">🎁 Buff Set này</button></td>
      </tr>`;
    }).join('');
  }

  async function loadRankings() {
    try {
      const res = await runCmd('rankings.inspect', {}, { silent: true });
      const d = res.data || {};
      const renderList = (id, rows, fmtVal) => {
        const el = $(id);
        if (!el) return;
        if (!rows?.length) { el.innerHTML = '<div class="empty-inline">Chưa có dữ liệu BXH.</div>'; return; }
        el.innerHTML = rows.slice(0, 10).map((r, i) => `
          <div class="rank-row">
            <span class="rank-num ${i < 3 ? `r${i + 1}` : ''}">${i + 1}</span>
            <button type="button" class="rank-name" data-jump-buff="${esc(r.name || r.player_id)}">${esc(r.name || `Player #${r.player_id}`)}</button>
            <span class="rank-score">${esc(fmtVal(r))}</span>
          </div>`).join('');
      };
      renderList('rankMasterPower', d.master_power, r => fmtNum(r.score));
      renderList('rankDisciplePower', d.disciple_power, r => fmtNum(r.score));
      renderList('rankMissions', d.missions, r => `NV ${r.mission_id}.${r.mission_index} (${r.mission_count})`);
      renderList('rankGoldBars', d.gold_bars, r => `${fmtNum(r.score)} thỏi`);
      renderList('rankBossKills', d.boss_kills, r => `${fmtNum(r.score)} boss`);
    } catch (err) {
      showToast('Không thể đọc BXH', err.message, 'warn');
    }
  }

  /* ==================== VIEW 8: GIFTCODES & LUCKY SPIN ==================== */
  async function loadRewardsView() {
    await ensureCatalogs().catch(() => {});
    if (state.subtabs.rewards === 'giftcodes') await loadGiftcodes();
    else await loadLuckySpin();
  }

  function resolveGiftItemMeta(tempId) {
    const id = Number(tempId);
    if (GC_CURRENCY_ITEMS[String(id)]) return { ...GC_CURRENCY_ITEMS[String(id)] };
    const found = state.itemById.get(id);
    if (found) return { ...found };
    return { id, name: `Vật phẩm #${id}`, type: -99, type_label: 'Vật phẩm', icon_id: -1 };
  }

  function gcIconHtml(item) {
    if (item?.emoji) {
      return `<span class="game-icon-box"><span class="gc-currency-ico">${item.emoji}</span></span>`;
    }
    return itemIconHtml(item);
  }

  function isOptionFriendlyItem(it) {
    const t = Number(it?.type);
    return (t >= 0 && t <= 5) || t === 11 || t === 21 || t === 23 || t === 24 || t === 72;
  }

  function optionPillToneClass(optId) {
    const id = Number(optId);
    if ([50, 77, 103, 14, 5, 107, 102, 0, 6, 7].includes(id)) return 'is-gold';
    if (id === RANDOM_HIDDEN_OPTION_ID || [95, 96, 97, 98, 99].includes(id) || (id >= 127 && id <= 144) || (id >= 240 && id <= 254)) return 'is-purple';
    return '';
  }

  function buildOptionSelectOptionsHtml(query = '') {
    const q = String(query || '').trim().toLowerCase();
    const src = state.optionTemplates.length
      ? state.optionTemplates
      : Object.entries(COMMON_OPTIONS).map(([id, name]) => ({ id: Number(id), name }));
    const randomLabel = '🎲 # Dòng ngẫu nhiên / chỉ số ẩn (kiểu Goku Blue, 1–19 dòng)';
    const decorated = src.map(o => o.id === RANDOM_HIDDEN_OPTION_ID
      ? { id: o.id, name: randomLabel, keywords: 'ngẫu nhiên ngau nhien random an ẩn goku blue 210 chi so an chỉ số ẩn' }
      : { id: o.id, name: o.name, keywords: o.name.toLowerCase() });
    if (!decorated.some(o => o.id === RANDOM_HIDDEN_OPTION_ID)) {
      decorated.unshift({ id: RANDOM_HIDDEN_OPTION_ID, name: randomLabel, keywords: 'ngẫu nhiên ngau nhien random an ẩn goku blue 210 chi so an chỉ số ẩn' });
    } else {
      const idx = decorated.findIndex(o => o.id === RANDOM_HIDDEN_OPTION_ID);
      if (idx > 0) {
        const [item] = decorated.splice(idx, 1);
        decorated.unshift(item);
      }
    }
    const list = q
      ? decorated.filter(o => o.name.toLowerCase().includes(q) || o.keywords.includes(q) || String(o.id).includes(q))
      : decorated;
    return `<option value="">Chọn từ ${src.length} dòng chỉ số...</option>` +
      list.map(o => `<option value="${o.id}">[${o.id}] ${esc(o.name)}</option>`).join('');
  }

  function formatOptionTemplateLabel(optId) {
    const id = Number(optId);
    if (id === RANDOM_HIDDEN_OPTION_ID) return '🎲 … Dòng ngẫu nhiên (Goku Blue)';
    const tpl = state.optionById.get(id)?.name || COMMON_OPTIONS[id] || `Option #${id}`;
    return tpl.replace('#', '…');
  }

  function mergeGiftRewardOptions(reward, list) {
    if (!reward || Number(reward.id) < 0) return;
    if (!Array.isArray(reward.options)) reward.options = [];
    for (const rawOpt of (list || [])) {
      const id = Math.trunc(Number(rawOpt.id));
      if (!Number.isFinite(id)) continue;
      const param = normalizeOptionParam(id, rawOpt.param, true);
      const existing = reward.options.find(o => o.id === id);
      if (existing) {
        existing.param = param;
      } else {
        if (reward.options.length >= GC_MAX_OPTIONS) {
          showToast('Đạt giới hạn dòng', `Mỗi vật phẩm trong Giftcode tối đa ${GC_MAX_OPTIONS} dòng chỉ số.`, 'warn');
          break;
        }
        reward.options.push({ id, param });
      }
    }
  }

  function updateGiftSummaryCounters() {
    if ($('gcRewardCount')) $('gcRewardCount').textContent = String(state.giftRewards.length);
    const totalOpts = state.giftRewards.reduce((sum, r) => sum + (Array.isArray(r.options) ? r.options.length : 0), 0);
    if ($('gcOptionTotalCount')) $('gcOptionTotalCount').textContent = String(totalOpts);
    if ($('gcSubmitBtn')) {
      $('gcSubmitBtn').disabled = state.giftRewards.length === 0;
      $('gcSubmitBtn').textContent = state.gcEditing ? '💾 Lưu thay đổi Giftcode' : '🚀 Phát hành Giftcode';
    }
  }

  function renderGiftOptionPillsHtml(r, idx) {
    const opts = Array.isArray(r.options) ? r.options : [];
    if (!opts.length) {
      return '<span class="muted-text">Chưa gắn dòng phụ (mặc định server gắn 73:0).</span>';
    }
    return opts.map((o, oIdx) => {
      const tone = optionPillToneClass(o.id);
      const tpl = state.optionById.get(Number(o.id))?.name || COMMON_OPTIONS[Number(o.id)] || `Option #${o.id}`;
      const hasParam = tpl.includes('#') || Number(o.param) !== 0;
      return `<span class="gc-opt-pill-edit ${tone}" title="[#${o.id}] ${esc(formatOptionText(o.id, o.param))}">
        <span>${esc(formatOptionTemplateLabel(o.id))}</span>
        ${hasParam
          ? `<input type="number" class="gc-opt-param-input" value="${Number(o.param) || 0}" data-gc-opt-param="${idx}:${oIdx}" aria-label="Giá trị option #${o.id}">`
          : ''}
        <small>[#${o.id}]</small>
        <button type="button" class="gc-opt-del-btn" data-gc-opt-del="${idx}:${oIdx}" aria-label="Xóa dòng">×</button>
      </span>`;
    }).join('');
  }

  function syncGiftRewardInlineUI(idx, skipRaw = false) {
    const r = state.giftRewards[idx];
    if (!r) return;
    const card = document.querySelector(`[data-gc-card="${idx}"]`);
    if (card) {
      const pillsWrap = card.querySelector(`[data-gc-pills="${idx}"]`);
      if (pillsWrap) pillsWrap.innerHTML = renderGiftOptionPillsHtml(r, idx);
      const countBadge = card.querySelector(`[data-gc-opt-badge="${idx}"]`);
      if (countBadge) {
        const cnt = (r.options || []).length;
        countBadge.textContent = cnt ? `✨ ${cnt} dòng` : 'Mặc định';
        countBadge.className = `pill gc-opt-count-pill ${cnt ? 'pill-gold' : 'pill-muted'}`;
      }
      const toggleBtn = card.querySelector(`[data-gc-toggle-opts="${idx}"]`);
      if (toggleBtn) {
        const cnt = (r.options || []).length;
        toggleBtn.textContent = r.expanded ? `▾ Ẩn dòng (${cnt})` : `✨ Thêm dòng (${cnt})`;
      }
      if (!skipRaw) {
        const rawInput = card.querySelector(`[data-gc-opt-raw="${idx}"]`);
        if (rawInput && document.activeElement !== rawInput) {
          rawInput.value = serializeOptions(r.options || []);
        }
      }
    }
    updateGiftSummaryCounters();
  }

  function cancelGiftEditMode() {
    state.gcEditing = null;
    if ($('gcEditBanner')) $('gcEditBanner').hidden = true;
    updateGiftSummaryCounters();
  }

  function loadGiftcodeIntoForm(doc, isEdit) {
    if (!doc) return;
    const code = String(doc.code || '').toUpperCase();
    if (isEdit && doc._record) {
      state.gcEditing = {
        _id: doc._id,
        datecreate: doc.datecreate,
        line: doc._record.line,
        etag: doc._record.etag,
        code
      };
      if ($('gcEditCodeLabel')) $('gcEditCodeLabel').textContent = code;
      if ($('gcEditBanner')) $('gcEditBanner').hidden = false;
      $('gcCodeInput').value = code;
    } else {
      cancelGiftEditMode();
      $('gcCodeInput').value = `${code.slice(0, 34)}_COPY`;
    }
    $('gcCountInput').value = String(doc.count_left ?? 100);
    if ($('gcTypeSelect')) $('gcTypeSelect').value = String(Number(doc.type) === 1 ? 1 : 0);
    if (doc.expired) {
      const iso = String(doc.expired).trim().replace(' ', 'T').slice(0, 16);
      if (iso.length === 16) $('gcExpiryInput').value = iso;
    }
    state.giftRewards = (Array.isArray(doc.detail) ? doc.detail : []).map(item => {
      const meta = resolveGiftItemMeta(item.temp_id);
      const opts = Array.isArray(item.options)
        ? item.options
            .map(o => ({ id: Math.trunc(Number(o.id ?? o.option_id)), param: Math.trunc(Number(o.param) || 0) }))
            .filter(o => Number.isFinite(o.id) && o.id !== 73)
        : [];
      return {
        ...meta,
        quantity: Math.max(1, Number(item.quantity) || 1),
        options: opts,
        expanded: opts.length > 0 || isOptionFriendlyItem(meta),
        optSearch: '',
        optVal: 15
      };
    });
    renderGiftRewards();
    $('giftcodeForm')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
    showToast(
      isEdit ? `Đang sửa Giftcode ${code}` : `Đã nhân bản Giftcode ${code}`,
      `Đã nạp ${state.giftRewards.length} món cùng toàn bộ dòng chỉ số vào trình dựng.`,
      'info'
    );
  }

  async function loadGiftcodes() {
    try {
      const [docs] = await Promise.all([
        loadAllDocs('giftcode'),
        state.activationSets.length
          ? Promise.resolve()
          : api('/api/activation-sets').then(res => { if (Array.isArray(res)) state.activationSets = res; }).catch(() => {})
      ]);
      state.giftcodes = docs.sort((a, b) => Number(b._id || 0) - Number(a._id || 0));
      renderGiftItemBrowser();
      renderGiftRewards();
      renderGiftHistory();
      if (!$('gcExpiryInput').value) {
        const d = new Date(Date.now() + 30 * 86400 * 1000);
        d.setMinutes(d.getMinutes() - d.getTimezoneOffset());
        $('gcExpiryInput').value = d.toISOString().slice(0, 16);
      }
    } catch (err) {
      showToast('Lỗi tải Giftcode', err.message, 'error');
    }
  }

  function renderGiftItemBrowser() {
    const el = $('gcItemBrowser');
    if (!el) return;
    const q = ($('gcItemSearch')?.value || '').trim().toLowerCase();
    const cat = $('gcItemCategory')?.value || 'all';
    const list = state.itemCatalog.filter(it => {
      if (cat === 'gear' && !(it.type >= 0 && it.type <= 4)) return false;
      if (cat === 'disguise' && it.type !== 5) return false;
      if (cat === 'dragonball' && it.type !== 12) return false;
      if (cat === 'consumable' && !(it.type === 6 || it.type === 27 || it.type === 29 || it.type === 31)) return false;
      if (cat === 'other' && ((it.type >= 0 && it.type <= 6) || it.type === 12)) return false;
      if (q && !it.name.toLowerCase().includes(q) && !String(it.id).includes(q)) return false;
      return true;
    }).slice(0, 80);
    el.innerHTML = list.map(it => `
      <button type="button" class="item-tile" data-gc-add="${it.id}">
        ${itemIconHtml(it)}
        <span class="item-tile-meta"><strong>${esc(it.name)}</strong><small>#${it.id} • ${esc(it.type_label)} • ＋ Thêm</small></span>
      </button>`).join('') || '<div class="empty-inline">Không tìm thấy vật phẩm phù hợp.</div>';
  }

  function renderGiftRewards() {
    const list = $('gcRewardList');
    updateGiftSummaryCounters();
    if (!list) return;
    if (!state.giftRewards.length) {
      list.innerHTML = '<div class="empty-inline">Chọn vật phẩm (Cải trang, Trang bị, Tiền tệ...) ở trên để thêm vào gói Giftcode và gắn dòng chỉ số.</div>';
      return;
    }
    const setOptionsHtml = state.activationSets.length
      ? `<option value="">✨ Chọn nhanh 1 trong ${state.activationSets.length} Set Kích Hoạt...</option>` +
        state.activationSets.map((s, sIdx) => `<option value="${sIdx}">${esc(s.name)} — ${esc(s.bonus)}</option>`).join('')
      : '';
    const hasBuffOpts = state.buffOptions.length > 0;

    list.innerHTML = state.giftRewards.map((r, idx) => {
      const isCurrency = Number(r.id) < 0;
      const opts = Array.isArray(r.options) ? r.options : [];
      const optCnt = opts.length;
      const expanded = !isCurrency && Boolean(r.expanded);

      return `<div class="gc-reward-card${expanded ? ' is-expanded' : ''}" data-gc-card="${idx}">
        <div class="gc-reward-head">
          <div class="queue-row-left">
            ${gcIconHtml(r)}
            <div>
              <strong>${esc(r.name)}${!isCurrency ? `<span class="pill gc-opt-count-pill ${optCnt ? 'pill-gold' : 'pill-muted'}" data-gc-opt-badge="${idx}">${optCnt ? `✨ ${optCnt} dòng` : 'Mặc định'}</span>` : ''}</strong>
              <small>ID #${r.id} • ${esc(r.type_label || 'Vật phẩm')}</small>
            </div>
          </div>
          <div class="btn-group">
            <input type="number" class="input-inline gc-qty-input" min="1" max="2000000000" value="${r.quantity}" data-gc-qty="${idx}" title="Số lượng">
            ${!isCurrency ? `<button type="button" class="btn btn-xs ${expanded ? 'btn-gold' : 'btn-cyan'}" data-gc-toggle-opts="${idx}">${expanded ? `▾ Ẩn dòng (${optCnt})` : `✨ Thêm dòng (${optCnt})`}</button>` : ''}
            <button type="button" class="btn btn-xs btn-danger" data-gc-del="${idx}" title="Xóa món này">✕</button>
          </div>
        </div>

        ${!isCurrency && !expanded && optCnt > 0 ? `
          <div class="opt-pills-wrap" data-gc-pills="${idx}">
            ${renderGiftOptionPillsHtml(r, idx)}
          </div>` : ''}

        ${expanded ? `
          <div class="gc-opt-panel">
            <div class="gc-opt-panel-head">
              <strong>✨ Chọn dòng chỉ số cho ${esc(r.name)} (tối đa ${GC_MAX_OPTIONS} dòng)</strong>
              <div class="btn-group">
                ${hasBuffOpts ? `<button type="button" class="btn btn-xs btn-secondary" data-gc-copy-buff="${idx}">📋 Copy từ Buff Đồ (${state.buffOptions.length})</button>` : ''}
                <button type="button" class="btn btn-xs btn-ghost" data-gc-opt-clear="${idx}">Xóa hết dòng</button>
              </div>
            </div>

            <div class="chip-row">
              <button type="button" class="chip chip-purple" data-gc-preset="${idx}:random_10">🎲 10 Dòng ngẫu nhiên (Goku Blue)</button>
              <button type="button" class="chip chip-purple" data-gc-preset="${idx}:random_5">🎲 5 Dòng ngẫu nhiên</button>
              <button type="button" class="chip chip-cyan" data-gc-preset="${idx}:goku_blue">🔵 Combo Goku Blue</button>
              <button type="button" class="chip chip-gold" data-gc-preset="${idx}:ct_vip">🎭 Combo Cải Trang VIP</button>
              <button type="button" class="chip chip-gold" data-gc-preset="${idx}:sd_25">⚔️ Sức đánh +25%</button>
              <button type="button" class="chip chip-gold" data-gc-preset="${idx}:hp_25">❤️ HP +25%</button>
              <button type="button" class="chip chip-cyan" data-gc-preset="${idx}:ki_25">💧 KI +25%</button>
              <button type="button" class="chip chip-purple" data-gc-preset="${idx}:hut_mau">🩸 Hút máu &amp; KI 15%</button>
              <button type="button" class="chip chip-gold" data-gc-preset="${idx}:crit_combo">💥 CM 10% + SĐCM 20%</button>
              <button type="button" class="chip chip-purple" data-gc-preset="${idx}:phan_st">🛡️ Phản ST 20%</button>
              <button type="button" class="chip chip-purple" data-gc-preset="${idx}:xuyen_giap">🗡️ Xuyên giáp 15%</button>
              <button type="button" class="chip chip-gold" data-gc-preset="${idx}:full_8_sao">⭐ 8 Sao Pha Lê</button>
              <button type="button" class="chip" data-gc-preset="${idx}:khoa_gd">🔒 Khóa GD</button>
              <button type="button" class="chip" data-gc-preset="${idx}:hsd_7">⏳ HSD 7 ngày</button>
              <button type="button" class="chip" data-gc-preset="${idx}:hsd_30">⏳ HSD 30 ngày</button>
            </div>

            ${setOptionsHtml ? `
              <div class="gc-set-row">
                <select class="input input-sm" data-gc-set-select="${idx}">${setOptionsHtml}</select>
                <button type="button" class="btn btn-xs btn-secondary" data-gc-set-add="${idx}">＋ Gắn Set KH</button>
              </div>` : ''}

            <div class="ob-add-row">
              <div class="ob-search-wrap">
                <input type="search" class="input input-sm" value="${esc(r.optSearch || '')}" data-gc-opt-search="${idx}" placeholder="Tìm dòng (hút máu, sức đánh, HP, tốc độ, 50, 95)...">
                <select class="input input-sm" data-gc-opt-select="${idx}">${buildOptionSelectOptionsHtml(r.optSearch || '')}</select>
              </div>
              <input type="number" class="input input-sm ob-param" value="${r.optVal ?? 15}" data-gc-opt-val="${idx}" placeholder="Giá trị">
              <button type="button" class="btn btn-sm btn-cyan" data-gc-opt-add="${idx}">＋ Thêm dòng</button>
            </div>

            <div class="opt-pills-wrap" data-gc-pills="${idx}">
              ${renderGiftOptionPillsHtml(r, idx)}
            </div>

            <div class="gc-raw-row">
              <input type="text" class="input input-mono input-sm" value="${esc(serializeOptions(opts))}" data-gc-opt-raw="${idx}" placeholder="Hoặc gõ nhanh dạng 50:30,77:30,95:15,96:15,93:7">
            </div>
          </div>` : ''}
      </div>`;
    }).join('');
  }

  function renderGiftHistory() {
    const list = $('gcHistoryList');
    const q = ($('gcHistorySearch')?.value || '').trim().toLowerCase();
    const filtered = state.giftcodes.filter(g => {
      if (!q) return true;
      if (String(g.code || '').toLowerCase().includes(q) || String(g._id || '').includes(q)) return true;
      return (Array.isArray(g.detail) ? g.detail : []).some(item => {
        const meta = resolveGiftItemMeta(item.temp_id);
        return meta.name.toLowerCase().includes(q) || String(item.temp_id).includes(q);
      });
    });
    if ($('gcHistoryMeta')) {
      $('gcHistoryMeta').textContent = q
        ? `${filtered.length} / ${state.giftcodes.length} mã khớp bộ lọc`
        : `${state.giftcodes.length} mã`;
    }
    if (!list) return;
    if (!filtered.length) {
      list.innerHTML = `<div class="empty-inline">${state.giftcodes.length ? 'Không tìm thấy Giftcode khớp bộ lọc.' : 'Chưa có Giftcode nào.'}</div>`;
      return;
    }
    const now = Date.now();
    list.innerHTML = filtered.map(g => {
      const expDate = g.expired ? new Date(String(g.expired).replace(' ', 'T')) : null;
      const countLeft = Number(g.count_left ?? 0);
      const isUnlimited = countLeft === -1;
      const active = (isUnlimited || countLeft > 0) && (!expDate || Number.isNaN(expDate.getTime()) || expDate.getTime() > now);
      const details = Array.isArray(g.detail) ? g.detail : [];
      const itemsHtml = details.map(item => {
        const meta = resolveGiftItemMeta(item.temp_id);
        const opts = (Array.isArray(item.options) ? item.options : [])
          .map(o => ({ id: Number(o.id ?? o.option_id), param: Number(o.param) || 0 }))
          .filter(o => Number.isFinite(o.id) && o.id !== 73);
        const optsHtml = opts.length
          ? `<div class="gc-hist-item-opts">${opts.map(o => {
              const tone = optionPillToneClass(o.id);
              const cls = tone === 'is-gold' ? 'gc-opt-tag-gold' : tone === 'is-purple' ? 'gc-opt-tag-purple' : 'bag-opt-tag';
              return `<span class="${cls}">${esc(formatOptionText(o.id, o.param))}</span>`;
            }).join('')}</div>`
          : '';
        return `<div class="gc-hist-item-row">
          <div class="gc-hist-item-head">
            <span class="gc-hist-item-name">${meta.emoji ? `${meta.emoji} ` : ''}${esc(meta.name)} <small class="muted-text">#${item.temp_id}</small></span>
            <strong class="text-gold">×${fmtNum(item.quantity)}</strong>
          </div>
          ${optsHtml}
        </div>`;
      }).join('');

      return `<div class="gc-history-card">
        <div class="gc-history-top">
          <div>
            <div class="gc-history-title-row">
              <code class="gc-history-code">${esc(g.code || `#${g._id}`)}</code>
              <span class="pill ${active ? 'pill-online' : 'pill-muted'}">${active ? 'Hoạt động' : 'Hết hạn/lượt'}</span>
              ${Number(g.type) === 1 ? '<span class="pill pill-purple">VIP</span>' : ''}
            </div>
            <small class="muted-text">${isUnlimited ? 'Không giới hạn lượt' : `Còn ${fmtNum(countLeft)} lượt`} • ${details.length} món • Hạn: ${esc(g.expired || '--')}</small>
          </div>
          <div class="btn-group">
            <button type="button" class="btn btn-xs btn-secondary" data-copy-text="${esc(g.code || '')}" title="Sao chép mã">📋 Copy</button>
            ${g._record ? `<button type="button" class="btn btn-xs btn-cyan" data-edit-giftcode="${g._id}" title="Chỉnh sửa trực tiếp">✏️ Sửa</button>` : ''}
            <button type="button" class="btn btn-xs btn-ghost" data-clone-giftcode="${g._id}" title="Nhân bản sang mã mới">📄 Nhân bản</button>
            ${g._record ? `<button type="button" class="btn btn-xs btn-danger" data-del-giftcode="${g._record.line}" data-gc-etag="${esc(g._record.etag)}" title="Xóa Giftcode">🗑</button>` : ''}
          </div>
        </div>
        ${details.length ? `<div class="gc-hist-items">${itemsHtml}</div>` : ''}
      </div>`;
    }).join('');
  }

  async function loadLuckySpin() {
    try {
      const cfg = await api('/api/lucky-spin');
      state.luckySpin = cfg && Array.isArray(cfg.rewards) ? cfg : JSON.parse(JSON.stringify(DEFAULT_LUCKY_SPIN));
    } catch {
      state.luckySpin = JSON.parse(JSON.stringify(DEFAULT_LUCKY_SPIN));
    }
    const c = state.luckySpin;
    $('spinEnabledCheck').checked = c.enabled !== false;
    $('spinGoldCost').value = c.spin_cost_gold ?? 5000000;
    $('spinGemCost').value = c.spin_cost_gems ?? 5;
    $('spinDailyFree').value = c.daily_free_spins ?? 1;
    $('spinThreshold').value = c.announcement_threshold_percent ?? 5;
    renderLuckySpinTable();
  }

  function renderLuckySpinTable() {
    const rewards = state.luckySpin?.rewards || [];
    const totalW = rewards.reduce((s, r) => s + Math.max(1, Number(r.weight) || 1), 0) || 1;
    if ($('spinSlotCount')) $('spinSlotCount').textContent = String(rewards.length);
    if ($('spinTotalWeight')) $('spinTotalWeight').textContent = fmtNum(totalW);
    if ($('navSpinBadge')) $('navSpinBadge').textContent = String(rewards.length);
    const body = $('spinRewardsBody');
    if (!body) return;
    body.innerHTML = rewards.map((r, i) => {
      const it = state.itemById.get(Number(r.item_id)) || { id: r.item_id, name: r.name || `Item #${r.item_id}`, icon_id: r.icon_id };
      const pct = ((Math.max(1, Number(r.weight) || 1) / totalW) * 100).toFixed(2);
      return `<tr>
        <td><code>#${i + 1}</code></td>
        <td><div class="queue-row-left">${itemIconHtml(it)}<div><strong>${esc(it.name)}</strong><small>ID #${it.id}</small></div></div></td>
        <td><input type="number" class="input-inline" style="width:80px" min="1" value="${r.quantity || 1}" data-spin-qty="${i}"></td>
        <td><input type="number" class="input-inline" style="width:90px" min="1" value="${r.weight || 1}" data-spin-weight="${i}"></td>
        <td><strong class="text-gold" data-spin-pct="${i}">${pct}%</strong></td>
        <td><input type="checkbox" ${r.broadcast ? 'checked' : ''} data-spin-bc="${i}"></td>
        <td class="text-right"><button type="button" class="btn btn-xs btn-danger" data-spin-del="${i}">✕</button></td>
      </tr>`;
    }).join('');
  }

  /* ==================== VIEW 9: SYSTEM (DB, TRADES, RECALL, DANGER, AUDIT) ==================== */
  async function loadSystemView() {
    const tab = state.subtabs.system;
    if (tab === 'db') await loadCollectionsPanel();
    else if (tab === 'trades') await loadTrades();
    else if (tab === 'audit') renderActivityViews();
  }

  async function loadCollectionsPanel() {
    try {
      const res = await api('/api/collections');
      state.collections = res.collections || [];
      if ($('dbColSummary')) $('dbColSummary').textContent = `${state.collections.length} bảng • ${fmtBytes(res.summary?.bytes || 0)}`;
      renderCollectionsList();
      if (!state.dbCollection && state.collections.length) state.dbCollection = state.collections[0].name;
      if (state.dbCollection) await loadCollectionDocs();
    } catch (err) {
      showToast('Lỗi tải Collections', err.message, 'error');
    }
  }

  function renderCollectionsList() {
    const wrap = $('dbColList');
    if (!wrap) return;
    const q = ($('dbColSearch')?.value || '').trim().toLowerCase();
    const list = state.collections.filter(c => !q || c.name.toLowerCase().includes(q));
    wrap.innerHTML = list.map(c => `
      <button type="button" class="map-row-btn${state.dbCollection === c.name ? ' active' : ''}" data-sel-col="${esc(c.name)}">
        <span class="map-row-meta"><strong>${esc(c.name)}</strong><small>${fmtNum(c.count)} docs • ${fmtBytes(c.bytes)}${c.invalid ? ` • ⚠️ ${c.invalid}` : ''}</small></span>
      </button>`).join('');
  }

  async function loadCollectionDocs() {
    if (!state.dbCollection) return;
    $('dbCurColTitle').textContent = `Collection: ${state.dbCollection}`;
    const q = new URLSearchParams({
      collection: state.dbCollection,
      page: String(state.dbPage),
      limit: '25',
      search: state.dbSearch,
      health: state.dbHealth
    });
    try {
      const res = await api(`/api/data?${q.toString()}`);
      state.dbRecords = res.records || [];
      state.dbTotal = Number(res.total || 0);
      state.dbPages = Math.max(1, Number(res.pages || 1));
      $('dbCurColMeta').textContent = `${fmtNum(state.dbTotal)} bản ghi khớp bộ lọc (Tổng bảng: ${fmtNum(res.collection_total || state.dbTotal)})`;
      $('dbPageText').textContent = `Trang ${state.dbPage} / ${state.dbPages}`;
      $('dbPrevBtn').disabled = state.dbPage <= 1;
      $('dbNextBtn').disabled = state.dbPage >= state.dbPages;
      const start = (state.dbPage - 1) * 25 + 1;
      $('dbRangeText').textContent = state.dbRecords.length ? `Hiển thị ${start}–${start + state.dbRecords.length - 1} / ${fmtNum(state.dbTotal)}` : 'Không có dữ liệu';

      const tbody = $('dbTableBody');
      if (!state.dbRecords.length) {
        tbody.innerHTML = '<tr><td colspan="5" class="empty-cell">Không tìm thấy document nào.</td></tr>';
        return;
      }
      tbody.innerHTML = state.dbRecords.map((rec, i) => {
        let idStr = `#${rec.line}`;
        let preview = '';
        try {
          const obj = JSON.parse(rec.raw);
          idStr = String(obj._id ?? obj.id ?? obj.username ?? obj.code ?? `#${rec.line}`);
          preview = Object.entries(obj).slice(0, 4).map(([k, v]) => `<code>${esc(k)}</code>: ${esc(typeof v === 'object' ? '{...}' : String(v).slice(0, 32))}`).join(' · ');
        } catch {
          preview = `<span class="text-danger">${esc(rec.raw.slice(0, 80))}</span>`;
        }
        return `<tr>
          <td>${start + i}</td>
          <td><code>${esc(idStr)}</code></td>
          <td>${preview}</td>
          <td><span class="pill ${rec.valid ? 'pill-online' : 'pill-danger'}">${rec.valid ? 'Hợp lệ' : 'Lỗi'}</span></td>
          <td class="text-right">
            <div class="btn-group" style="justify-content:flex-end">
              <button type="button" class="btn btn-xs btn-secondary" data-doc-edit="${rec.line}">✎ Sửa</button>
              <button type="button" class="btn btn-xs btn-danger" data-doc-del="${rec.line}">🗑</button>
            </div>
          </td>
        </tr>`;
      }).join('');
    } catch (err) {
      showToast('Không thể đọc collection', err.message, 'error');
    }
  }

  function openJsonDrawer(record = null) {
    state.editorRecord = record;
    $('jsonDrawerTitle').textContent = record ? `Sửa Document dòng #${record.line}` : `Thêm Document (${state.dbCollection})`;
    $('jsonDrawerSub').textContent = record ? `Collection ${state.dbCollection} • ETag ${record.etag}` : `Collection ${state.dbCollection}`;
    $('jsonStatusLabel').textContent = '';
    if (record) {
      try { $('jsonEditorArea').value = JSON.stringify(JSON.parse(record.raw), null, 2); }
      catch { $('jsonEditorArea').value = record.raw; }
    } else {
      $('jsonEditorArea').value = '{\n  "_id": 1\n}';
    }
    $('jsonDrawer').classList.add('is-open');
    $('drawerBackdrop').hidden = false;
  }

  function closeDrawers() {
    $('jsonDrawer')?.classList.remove('is-open');
    $('activityDrawer')?.classList.remove('is-open');
    if ($('drawerBackdrop')) $('drawerBackdrop').hidden = true;
    state.editorRecord = null;
  }

  async function loadTrades() {
    const tbody = $('tradesTableBody');
    if (!tbody) return;
    try {
      await ensureCatalogs().catch(() => {});
      const q = ($('tradeSearchInput')?.value || '').trim();
      const res = await api('/api/trades' + (q ? `?search=${encodeURIComponent(q)}` : ''));
      const list = Array.isArray(res) ? res : (Array.isArray(res?.data) ? res.data : []);
      if (!list.length) {
        tbody.innerHTML = '<tr><td colspan="5" class="empty-cell">Chưa có lịch sử giao dịch nào khớp bộ lọc.</td></tr>';
        return;
      }
      const fmtItems = (arr) => (arr || []).map(it => {
        const tpl = state.itemById.get(Number(it.template_id));
        return `${tpl ? tpl.name : `#${it.template_id}`} ×${fmtNum(it.quantity)}`;
      }).join(', ') || 'Không';
      tbody.innerHTML = list.map(t => `<tr>
        <td><small>${new Date(t.timestamp_ms).toLocaleString('vi-VN')}</small></td>
        <td><strong>${esc(t.player_a_name)}</strong><br><small class="muted-text">#${t.player_a_id}</small></td>
        <td><strong>${esc(t.player_b_name)}</strong><br><small class="muted-text">#${t.player_b_id}</small></td>
        <td><small>A: <b class="text-gold">${fmtNum(t.player_a_gold || 0)}</b><br>B: <b class="text-gold">${fmtNum(t.player_b_gold || 0)}</b></small></td>
        <td><small>A→B: ${esc(fmtItems(t.player_a_items))}<br>B→A: ${esc(fmtItems(t.player_b_items))}</small></td>
      </tr>`).join('');
    } catch (err) {
      tbody.innerHTML = `<tr><td colspan="5" class="empty-cell text-danger">${esc(err.message)}</td></tr>`;
    }
  }

  function openDangerConfirm(title, desc, fn) {
    $('dangerTitle').textContent = title;
    $('dangerDesc').textContent = desc;
    $('dangerConfirmInput').value = '';
    $('dangerExecuteBtn').disabled = true;
    state.dangerCallback = fn;
    $('dangerModal').hidden = false;
    $('dangerConfirmInput').focus();
  }

  /* ==================== NAVIGATION ==================== */
  function switchView(viewName) {
    const previousView = state.view;
    state.view = viewName;
    document.querySelectorAll('.view-page').forEach(p => { p.hidden = p.dataset.page !== viewName; });
    document.querySelectorAll('.side-nav .nav-item[data-view]').forEach(b => b.classList.toggle('active', b.dataset.view === viewName));
    const meta = VIEW_META[viewName] || { title: viewName, sub: '' };
    if ($('topbarTitle')) $('topbarTitle').textContent = meta.title;
    if ($('topbarSubtitle')) $('topbarSubtitle').textContent = meta.sub;
    document.title = `NRO Chill Admin — ${meta.title}`;
    toggleNavigation(false);
    if (previousView !== viewName) window.scrollTo(0, 0);

    if (viewName === 'overview') loadOverview();
    else if (viewName === 'buff') loadBuffView();
    else if (viewName === 'events') loadEventsView();
    else if (viewName === 'accounts') loadAccounts();
    else if (viewName === 'bosses') loadBosses();
    else if (viewName === 'drops') loadDropsView();
    else if (viewName === 'economy') loadEconomyView();
    else if (viewName === 'rewards') loadRewardsView();
    else if (viewName === 'system') loadSystemView();
  }

  function switchSubtab(group, tab) {
    state.subtabs[group] = tab;
    document.querySelectorAll(`.subtab-bar[data-tab-group="${group}"] .subtab-btn`).forEach(b => {
      b.classList.toggle('active', b.dataset.tab === tab);
    });
    document.querySelectorAll(`.subtab-panel[data-tab-panel^="${group}:"]`).forEach(p => {
      p.hidden = p.dataset.tabPanel !== `${group}:${tab}`;
    });
    if (group === 'economy') loadEconomyView();
    else if (group === 'rewards') loadRewardsView();
    else if (group === 'system') loadSystemView();
  }

  /* ==================== EVENT BINDINGS ==================== */
  function bindAllEvents() {
    // Sidebar & layout
    $('collapseSidebarBtn')?.addEventListener('click', () => {
      $('appShell').classList.toggle('sidebar-collapsed');
      localStorage.setItem('nro_admin_sb', $('appShell').classList.contains('sidebar-collapsed') ? '1' : '0');
    });
    if (localStorage.getItem('nro_admin_sb') === '1') $('appShell')?.classList.add('sidebar-collapsed');
    $('openSidebarBtn').addEventListener('click', () => toggleNavigation(true));
    $('closeSidebarBtn').addEventListener('click', () => toggleNavigation(false));
    $('navShade').addEventListener('click', () => toggleNavigation(false));
    window.matchMedia('(max-width: 980px)').addEventListener('change', () => toggleNavigation(false));
    $('trendRange').addEventListener('change', drawPlayerTrend);
    $('refreshAllBtn')?.addEventListener('click', () => { showToast('Đang làm mới', 'Cập nhật dữ liệu trang hiện tại...', 'info'); switchView(state.view); });
    $('openTokenDialogBtn')?.addEventListener('click', () => openTokenModal());
    $('openActivityBtn')?.addEventListener('click', () => {
      state.unreadActivity = 0;
      if ($('activityBadge')) $('activityBadge').hidden = true;
      $('activityDrawer').classList.add('is-open');
      $('drawerBackdrop').hidden = false;
    });
    $('closeActivityDrawerBtn')?.addEventListener('click', closeDrawers);
    $('closeJsonDrawerBtn')?.addEventListener('click', closeDrawers);
    $('cancelJsonBtn')?.addEventListener('click', closeDrawers);
    $('drawerBackdrop')?.addEventListener('click', closeDrawers);

    // Token modal
    $('tokenCancelBtn')?.addEventListener('click', () => { $('tokenModal').hidden = true; });
    $('toggleTokenEyeBtn')?.addEventListener('click', () => {
      const inp = $('tokenInput');
      inp.type = inp.type === 'password' ? 'text' : 'password';
      $('toggleTokenEyeBtn').setAttribute('aria-label', inp.type === 'text' ? 'Ẩn mã quản trị' : 'Hiện mã quản trị');
    });
    $('tokenForm')?.addEventListener('submit', (e) => {
      e.preventDefault();
      const token = $('tokenInput').value.trim();
      if (token.length < 8) {
        $('tokenErrorBox').textContent = 'Admin Token quá ngắn.';
        $('tokenErrorBox').hidden = false;
        return;
      }
      setToken(token, $('tokenRememberCheck').checked);
      $('tokenModal').hidden = true;
      showToast('Đã lưu Token', 'Đang kết nối tới máy chủ…', 'success');
      switchView(state.view);
    });

    // Overview quick controls
    $('ovHotReloadBtn')?.addEventListener('click', () => runCmd('liveops.reload', {}, { logTitle: 'Hot-Reload LiveOps', icon: '⚡', category: 'event' }).then(() => refreshRuntimeStatus(true)).catch(e => showToast('Lỗi', e.message, 'error')));
    $('ovToggleAcStrictBtn')?.addEventListener('click', async () => {
      const next = !Boolean(state.runtimeStatus?.anticheat_strict_mode);
      try {
        await runCmd('anticheat.strict', { enabled: String(next) }, { logTitle: 'Anti-Cheat Strict Mode', icon: '🛡️', category: 'data' });
        await refreshRuntimeStatus(true);
      } catch (e) { showToast('Lỗi Anti-Cheat', e.message, 'error'); }
    });

    // Buff Studio events
    $('playerLookupForm')?.addEventListener('submit', (e) => { e.preventDefault(); inspectPlayer($('buffTargetInput').value); });
    $('buffRefreshPlayerBtn')?.addEventListener('click', () => inspectPlayer(currentBuffTarget()));
    $('buffItemSearch')?.addEventListener('input', debounce(renderBuffItemGrid, 150));
    $('buffItemCategory')?.addEventListener('change', renderBuffItemGrid);
    $('buffBagSearch')?.addEventListener('input', debounce(renderPlayerBag, 150));
    $('buffOptSearch')?.addEventListener('input', debounce(() => populateOptionSelect($('buffOptSearch').value), 120));

    $('buffAddOptBtn')?.addEventListener('click', () => {
      const id = Number($('buffOptSelect').value);
      if (!$('buffOptSelect').value || !Number.isInteger(id)) return showToast('Chọn chỉ số', 'Hãy chọn 1 chỉ số từ danh sách 277 option.', 'warn');
      const param = normalizeOptionParam(id, $('buffOptParam').value, true);
      const ex = state.buffOptions.find(o => o.id === id);
      if (ex) ex.param = param;
      else state.buffOptions.push({ id, param });
      renderBuffOptionsChips();
    });
    $('buffClearOptionsBtn')?.addEventListener('click', () => { state.buffOptions = []; renderBuffOptionsChips(); });
    $('buffOptionsRaw')?.addEventListener('input', () => {
      state.buffOptions = parseOptionsStr($('buffOptionsRaw').value);
      renderBuffOptionsChips();
    });

    $('buffAddToQueueBtn')?.addEventListener('click', () => {
      if (state.selectedBuffItemId == null) return showToast('Chưa chọn vật phẩm', 'Nhấn vào 1 vật phẩm để thêm vào hàng đợi.', 'warn');
      const qty = Math.max(1, Number($('buffItemQty').value) || 1);
      state.buffQueue.push({ template_id: state.selectedBuffItemId, quantity: qty, options: $('buffOptionsRaw').value.trim() });
      renderBuffQueue();
    });
    $('buffClearQueueBtn')?.addEventListener('click', () => { state.buffQueue = []; renderBuffQueue(); });

    $('buffSendSingleBtn')?.addEventListener('click', async () => {
      const target = currentBuffTarget();
      if (!target) return showToast('Thiếu nhân vật', 'Vui lòng nhập tên hoặc ID nhân vật ở phía trên.', 'warn');
      if (state.selectedBuffItemId == null) return showToast('Thiếu vật phẩm', 'Hãy chọn vật phẩm cần buff.', 'warn');
      try {
        const res = await runCmd('player.item', {
          target,
          template_id: state.selectedBuffItemId,
          quantity: Math.max(1, Number($('buffItemQty').value) || 1),
          options: $('buffOptionsRaw').value.trim()
        }, { logTitle: `Buff đồ cho ${target}`, icon: '🎁', category: 'buff' });
        state.currentPlayer = res.data;
        renderWarriorProfile();
        renderPlayerBag();
      } catch (e) { showToast('Không thể buff vật phẩm', e.message, 'error'); }
    });

    $('buffSendQueueBtn')?.addEventListener('click', async () => {
      const target = currentBuffTarget();
      if (!target) return showToast('Thiếu nhân vật', 'Vui lòng chọn nhân vật mục tiêu.', 'warn');
      if (!state.buffQueue.length) return;
      const btn = $('buffSendQueueBtn');
      btn.disabled = true;
      let ok = 0;
      const failed = [];
      for (const item of state.buffQueue) {
        try {
          const res = await runCmd('player.item', { target, template_id: item.template_id, quantity: item.quantity, options: item.options }, { silent: true });
          state.currentPlayer = res.data;
          ok += 1;
        } catch (err) {
          failed.push(`#${item.template_id}: ${err.message}`);
        }
      }
      state.buffQueue = [];
      renderBuffQueue();
      renderWarriorProfile();
      renderPlayerBag();
      logActivity(`Buff hàng loạt (${ok} món)`, `Nhân vật: ${target}${failed.length ? ` • Lỗi: ${failed.length}` : ''}`, '🚀', 'buff');
      showToast('Hoàn tất gửi hàng đợi', `Thành công ${ok} món${failed.length ? ` • Thất bại ${failed.length}: ${failed[0]}` : ''}`, failed.length ? 'warn' : 'success');
    });

    $('buffStatsForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const target = currentBuffTarget();
      if (!target) return showToast('Thiếu nhân vật', 'Vui lòng chọn nhân vật trước.', 'warn');
      const map = {
        adjGold: 'gold', adjGems: 'gems', adjRuby: 'ruby', adjPower: 'power', adjPotential: 'potential',
        adjBaseHp: 'base_hp', adjBaseMp: 'base_mp', adjBaseDamage: 'base_damage',
        adjBaseDefense: 'base_defense', adjBaseCrit: 'base_critical', adjHp: 'hp', adjMp: 'mp'
      };
      const fields = { target, mode: $('buffAdjustMode').value };
      let hasVal = false;
      Object.entries(map).forEach(([id, key]) => {
        const v = $(id)?.value?.trim();
        if (v !== '' && v != null) { fields[key] = v; hasVal = true; }
      });
      if (!hasVal) return showToast('Chưa nhập chỉ số', 'Hãy điền ít nhất 1 ô chỉ số hoặc tiền tệ.', 'warn');
      try {
        const res = await runCmd('player.adjust', fields, { logTitle: `Chỉnh chỉ số (${target})`, icon: '📊', category: 'buff' });
        state.currentPlayer = res.data;
        renderWarriorProfile();
        e.target.reset();
      } catch (err) { showToast('Lỗi chỉnh chỉ số', err.message, 'error'); }
    });

    // Events, Rates, Broadcast & Maintenance
    $('ratesForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      try {
        await runCmd('rates.set', {
          exp_rate: $('rateExpInput').value,
          disciple_exp_rate: $('rateDiscipleInput').value,
          gold_rate_percent: $('rateGoldInput').value,
          item_drop_rate_percent: $('rateDropInput').value,
          activation_drop_rate_percent: $('rateActivationInput')?.value ?? '100'
        }, { logTitle: 'Cập nhật Tỷ lệ Server & SKH', icon: '⚡', category: 'event' });
        await refreshRuntimeStatus(true);
        await loadLiveOpsState(true);
      } catch (err) { showToast('Lỗi cập nhật tỷ lệ', err.message, 'error'); }
    });

    $('skhRateForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const val = Math.trunc(Number($('skhRateInput').value));
      if (!Number.isFinite(val) || val < 0 || val > 10000) {
        return showToast('Tỷ lệ SKH không hợp lệ', 'Nhập số từ 0 đến 10000% (0 = tắt, 100 = mặc định).', 'warn');
      }
      try {
        await runCmd('rates.set', {
          activation_drop_rate_percent: String(val)
        }, { logTitle: `Chỉnh tỷ lệ rơi SKH → ${val}%`, icon: '✨', category: 'event' });
        await refreshRuntimeStatus(true);
        await loadLiveOpsState(true);
      } catch (err) { showToast('Lỗi cập nhật tỷ lệ SKH', err.message, 'error'); }
    });

    $('announceForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const msg = $('announceMessage').value.trim();
      if (!msg) return;
      try {
        await runCmd('broadcast.announce', { message: msg }, { logTitle: 'Thông báo toàn server', icon: '📣', category: 'event' });
        $('announceMessage').value = '';
      } catch (err) { showToast('Lỗi gửi thông báo', err.message, 'error'); }
    });

    $('bcItemSearch')?.addEventListener('input', debounce(() => populateItemSelect($('bcItemSelect'), $('bcItemSearch').value, 'Không gửi kèm vật phẩm'), 140));
    $('broadcastRewardForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const fields = {
        gold: Number($('bcGold').value) || 0,
        gems: Number($('bcGems').value) || 0,
        ruby: Number($('bcRuby').value) || 0,
        template_id: $('bcItemSelect').value,
        quantity: $('bcQty').value,
        options: $('bcOptions').value.trim(),
        message: $('bcMessage').value.trim()
      };
      if (!fields.gold && !fields.gems && !fields.ruby && !fields.template_id) {
        return showToast('Gói quà trống', 'Nhập vàng/ngọc/hồng ngọc hoặc chọn 1 vật phẩm.', 'warn');
      }
      if (!confirm('Xác nhận phát gói quà này cho TẤT CẢ người chơi đang online?')) return;
      try {
        await runCmd('broadcast.reward', fields, { logTitle: 'Phát quà toàn server', icon: '🎁', category: 'event' });
      } catch (err) { showToast('Lỗi phát quà', err.message, 'error'); }
    });

    $('maintenanceForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      try {
        await runCmd('maintenance.set', {
          enabled: $('mtEnabledCheck').checked ? 'true' : 'false',
          message: $('mtMessageInput').value.trim()
        }, { logTitle: 'Cập nhật Bảo trì', icon: '🚧', category: 'event' });
        await refreshRuntimeStatus(true);
      } catch (err) { showToast('Lỗi bảo trì', err.message, 'error'); }
    });

    $('mtStartCountdownBtn')?.addEventListener('click', async () => {
      const seconds = Number($('mtCountdownSecs').value) || 60;
      if (!confirm(`Bắt đầu đếm ngược bảo trì sau ${seconds} giây?`)) return;
      try {
        await runCmd('maintenance.countdown', { seconds, message: $('mtMessageInput').value.trim() }, { logTitle: `Đếm ngược bảo trì ${seconds}s`, icon: '⏳', category: 'event' });
        await refreshRuntimeStatus(true);
      } catch (err) { showToast('Lỗi đếm ngược', err.message, 'error'); }
    });
    $('mtCancelCountdownBtn')?.addEventListener('click', () => runCmd('maintenance.cancel', {}, { logTitle: 'Hủy đếm ngược bảo trì', icon: '✅', category: 'event' }).then(() => refreshRuntimeStatus(true)).catch(e => showToast('Lỗi', e.message, 'error')));
    $('mtHotReloadBtn')?.addEventListener('click', () => runCmd('liveops.reload', {}, { logTitle: 'Hot-Reload LiveOps', icon: '⚡', category: 'event' }).then(() => refreshRuntimeStatus(true)).catch(e => showToast('Lỗi', e.message, 'error')));
    $('mtCatalogReloadBtn')?.addEventListener('click', () => {
      if (!confirm('Nạp lại toàn bộ Game Catalog từ thư mục data?')) return;
      runCmd('catalog.reload', {}, { logTitle: 'Nạp lại Game Catalog', icon: '📚', category: 'event' }).catch(e => showToast('Lỗi', e.message, 'error'));
    });
    $('refreshEventsBtn')?.addEventListener('click', loadEventsView);
    $('newsEditForm')?.addEventListener('input', () => {
      newsEdited = true;
      $('newsFeedback').textContent = 'Có thay đổi chưa lưu.';
      previewPost();
    });
    $('newsPreviewBtn')?.addEventListener('click', () => {
      const view = $('newsPreview');
      view.hidden = !view.hidden;
      $('newsPreviewBtn').textContent = view.hidden ? 'Xem trước' : 'Đóng bản xem trước';
      previewPost();
      if (!view.hidden) view.scrollIntoView({block:'nearest'});
    });
    $('newsEditForm')?.addEventListener('submit', async event => {
      event.preventDefault();
      const button = $('saveNews');
      if (button.disabled) return;
      button.disabled = true;
      const body = JSON.stringify(newsPost());
      try {
        const post = await api('/api/event-news', {method:'POST', headers:{'Content-Type':'application/json'}, body});
        newsEdited = body !== JSON.stringify(newsPost());
        $('newsFeedback').textContent = newsEdited ? 'Vẫn còn thay đổi chưa lưu.' :
          post.published ? 'Đã đăng trong mục Sự kiện trên web người chơi.' : 'Đã lưu và ẩn thông báo.';
        showToast('Đã lưu thông báo', $('newsFeedback').textContent, 'success');
      } catch (err) {
        $('newsFeedback').textContent = 'Chưa lưu được. ' + err.message;
        showToast('Chưa lưu được thông báo', err.message, 'error');
      } finally { button.disabled = false; }
    });

    // Accounts
    $('accSearchInput')?.addEventListener('input', debounce(() => { state.accSearch = $('accSearchInput').value.trim(); state.accPage = 1; loadAccounts(); }, 220));
    $('accStatusFilter')?.addEventListener('change', () => { state.accStatus = $('accStatusFilter').value; state.accPage = 1; loadAccounts(); });
    $('accPrevBtn')?.addEventListener('click', () => { if (state.accPage > 1) { state.accPage -= 1; loadAccounts(); } });
    $('accNextBtn')?.addEventListener('click', () => { if (state.accPage < state.accPages) { state.accPage += 1; loadAccounts(); } });
    $('openCreateAccBtn')?.addEventListener('click', () => { $('createAccForm').reset(); $('createAccModal').hidden = false; $('newAccUser').focus(); });

    $('createAccForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      try {
        await accountApiAction('create_account', {
          username: $('newAccUser').value.trim(),
          password: $('newAccPass').value,
          activate: $('newAccActive').checked ? 'true' : 'false'
        });
        $('createAccModal').hidden = true;
        await loadAccounts(true);
      } catch (err) { showToast('Không thể tạo tài khoản', err.message, 'error'); }
    });

    $('resetPassForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      try {
        await accountApiAction('reset_password', { username: $('rpUsername').value.trim(), password: $('rpPassword').value });
        $('resetPassModal').hidden = true;
        $('rpPassword').value = '';
      } catch (err) { showToast('Không thể đổi mật khẩu', err.message, 'error'); }
    });

    $('accBalanceForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const amount = Number($('accBalAmount').value);
      if (!amount) return showToast('Số tiền không hợp lệ', 'Nhập số khác 0.', 'warn');
      try {
        await accountApiAction('balance', { username: $('accBalUser').value.trim(), amount });
        $('accBalAmount').value = '';
        await loadAccounts(true);
      } catch (err) { showToast('Lỗi cập nhật số dư', err.message, 'error'); }
    });

    $('accBanIpForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const ip = $('accBanIpInput').value.trim();
      if (!ip || !confirm(`Khóa toàn bộ tài khoản liên quan IP ${ip}?`)) return;
      try {
        await accountApiAction('ban_ip', { ip });
        e.target.reset();
        await loadAccounts(true);
      } catch (err) { showToast('Lỗi khóa IP', err.message, 'error'); }
    });

    $('accCloneForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      if ($('accCloneConfirm').value.trim().toUpperCase() !== 'KHOA CLONE') {
        return showToast('Chưa xác nhận', 'Gõ chính xác chữ KHOA CLONE.', 'warn');
      }
      try {
        await accountApiAction('ban_clone_ips', { threshold: $('accCloneThreshold').value });
        $('accCloneConfirm').value = '';
        await loadAccounts(true);
      } catch (err) { showToast('Lỗi khóa clone', err.message, 'error'); }
    });

    // Bosses & Mobs
    $('bossSearchInput')?.addEventListener('input', debounce(() => { state.bossSearch = $('bossSearchInput').value.trim(); renderBosses(); }, 150));
    $('bossFilterSelect')?.addEventListener('change', () => { state.bossFilter = $('bossFilterSelect').value; renderBosses(); });
    $('bossRespawnAllBtn')?.addEventListener('click', () => {
      if (!confirm('Hồi sinh toàn bộ Boss trên server ngay lập tức?')) return;
      runCmd('boss.respawn', { boss_id: 'all' }, { logTitle: 'Hồi sinh toàn bộ Boss', icon: '🐉', category: 'boss' })
        .then(() => loadBosses(true)).catch(e => showToast('Lỗi', e.message, 'error'));
    });
    $('openCreateBossBtn')?.addEventListener('click', () => { $('createBossModal').hidden = false; $('cbName').focus(); });
    $('createBossForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      try {
        const res = await runCmd('boss.create', {
          id: $('cbId').value, name: $('cbName').value.trim(), gender: $('cbGender').value,
          head: $('cbHead').value, body: $('cbBody').value, leg: $('cbLeg').value,
          map_id: $('cbMapSelect').value, zone_id: $('cbZone').value.trim(),
          x: $('cbX').value, y: $('cbY').value, max_hp: $('cbHp').value,
          attack: $('cbAttack').value, respawn_delay_ms: $('cbRespawn').value
        }, { logTitle: `Tạo Boss ${$('cbName').value}`, icon: '🐉', category: 'boss' });
        state.liveOps = res.data || state.liveOps;
        $('createBossModal').hidden = true;
        await loadBosses(true);
      } catch (err) { showToast('Lỗi tạo Boss', err.message, 'error'); }
    });

    $('mobOverrideMapSelect')?.addEventListener('change', syncMobOverrideMobs);
    $('mobOverrideForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      try {
        const res = await runCmd('mob.configure', {
          map_id: $('mobOverrideMapSelect').value,
          mob_template_id: $('mobOverrideMobSelect').value,
          max_hp: $('mobOverrideHp').value.trim(),
          damage_percent: $('mobOverrideDmg').value.trim(),
          potential_percent: $('mobOverridePot').value.trim(),
          reward_rate_percent: $('mobOverrideRate').value.trim()
        }, { logTitle: `Chỉnh quái Map #${$('mobOverrideMapSelect').value}`, icon: '👾', category: 'boss' });
        state.liveOps = res.data || state.liveOps;
        renderMobOverridesList();
      } catch (err) { showToast('Lỗi chỉnh quái', err.message, 'error'); }
    });

    // Drops & Per-Map Gold
    $('dropMapSearch')?.addEventListener('input', debounce(() => { state.dropSearch = $('dropMapSearch').value.trim(); renderDropMapList(); }, 150));
    $('mapGoldForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const m = state.selectedDropMap;
      if (!m) return showToast('Chưa chọn bản đồ', 'Hãy chọn 1 bản đồ ở danh sách bên trái.', 'warn');
      const goldMin = Math.trunc(Number($('mapGoldMinInput').value));
      const goldMax = Math.trunc(Number($('mapGoldMaxInput').value));
      const chance = Math.trunc(Number($('mapGoldChanceInput').value));
      if (!Number.isFinite(goldMin) || goldMin < 1 || !Number.isFinite(goldMax) || goldMax < goldMin) {
        return showToast('Mức vàng không hợp lệ', 'Vàng tối thiểu phải ≥ 1 và không được lớn hơn Vàng tối đa.', 'warn');
      }
      if (!Number.isFinite(chance) || chance < 0 || chance > 100) {
        return showToast('Tỷ lệ rơi không hợp lệ', 'Nhập tỷ lệ rơi vàng từ 0 đến 100%.', 'warn');
      }
      try {
        const res = await runCmd('map_gold.upsert', {
          map_id: String(m.map_id),
          gold_min: String(goldMin),
          gold_max: String(goldMax),
          drop_chance_percent: String(chance)
        }, { logTitle: `Chỉnh vàng rơi ${m.name} (#${m.map_id})`, icon: '🪙', category: 'data' });
        state.liveOps = res.data || state.liveOps;
        renderMapGoldCard(m);
        renderDropMapList();
      } catch (err) { showToast('Lỗi lưu vàng rơi Map', err.message, 'error'); }
    });
    $('mapGoldResetBtn')?.addEventListener('click', async () => {
      const m = state.selectedDropMap;
      if (!m) return;
      if (!confirm(`Khôi phục vàng rơi mặc định cho ${m.name} (#${m.map_id})?`)) return;
      try {
        const res = await runCmd('map_gold.delete', { map_id: String(m.map_id) }, { logTitle: `Khôi phục vàng gốc Map #${m.map_id}`, icon: '↩', category: 'data' });
        state.liveOps = res.data || state.liveOps;
        renderMapGoldCard(m);
        renderDropMapList();
      } catch (err) { showToast('Lỗi khôi phục vàng Map', err.message, 'error'); }
    });
    $('openAddDropBtn')?.addEventListener('click', () => openDropModal(null));
    $('drScope')?.addEventListener('change', () => {
      const isGlobal = $('drScope').value === 'global';
      $('drMapId').disabled = isGlobal;
      if (isGlobal) $('drMapId').value = '';
      else if (state.selectedDropMap) $('drMapId').value = state.selectedDropMap.map_id;
    });
    $('drSource')?.addEventListener('change', () => {
      const isBoss = $('drSource').value === 'boss';
      $('drMobWrap').hidden = isBoss;
      $('drBossWrap').hidden = !isBoss;
    });
    $('drItemSearch')?.addEventListener('input', debounce(() => populateItemSelect($('drItemSelect'), $('drItemSearch').value, 'Chọn vật phẩm rơi...'), 140));
    $('dropRuleForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const rate = Number($('drRate').value);
      if (!Number.isFinite(rate) || rate <= 0 || rate > 100) return showToast('Tỷ lệ không hợp lệ', 'Nhập từ 0.0001 đến 100%.', 'warn');
      const source = $('drSource').value;
      const fields = {
        source,
        template_id: $('drItemSelect').value,
        quantity_min: $('drMinQty').value,
        quantity_max: $('drMaxQty').value,
        chance_per_million: String(Math.round(rate * 10000)),
        public: $('drPublic').checked ? 'true' : 'false',
        enabled: $('drEnabled').checked ? 'true' : 'false',
        description: $('drDesc').value.trim(),
        option_profile: $('drProfile').value,
        options: $('drProfile').value ? '' : $('drOptions').value.trim()
      };
      if ($('drId').value) fields.id = $('drId').value;
      if ($('drScope').value === 'specific' && $('drMapId').value.trim()) fields.map_id = $('drMapId').value.trim();
      const srcId = source === 'boss' ? $('drBossSelect').value : $('drMobSelect').value;
      if (srcId) fields.source_id = srcId;
      try {
        const res = await runCmd('drop.upsert', fields, { logTitle: 'Lưu luật rơi đồ', icon: '🗺️', category: 'data' });
        state.liveOps = res.data || state.liveOps;
        $('dropRuleModal').hidden = true;
        if (state.selectedDropMap) selectDropMap(state.selectedDropMap);
      } catch (err) { showToast('Lỗi lưu luật rơi', err.message, 'error'); }
    });

    // Economy: Shop, Combine, Sets, Rankings
    $('shopSelect')?.addEventListener('change', () => {
      renderShopTabs();
      const shop = currentShopObj();
      if (state.shopMode === 'add' && Number(shop?.shop_type) === 3) {
        const curPay = Number($('shopIconItemInput')?.value || 0);
        if (!curPay || curPay === Number(state.shopSelectedNewItemId)) {
          $('shopIconItemInput').value = '457';
        }
      }
      syncShopOfferFields();
    });
    $('shopTabSelect')?.addEventListener('change', renderShopOffers);
    $('shopItemSelect')?.addEventListener('change', syncShopOfferFields);
    $('shopNewItemSearch')?.addEventListener('input', debounce(renderShopNewItemGrid, 140));
    $('shopNewItemCategory')?.addEventListener('change', renderShopNewItemGrid);
    $('shopTabGridSearch')?.addEventListener('input', debounce(renderShopTabLiveGrid, 140));
    $('shopOptSearch')?.addEventListener('input', debounce(() => populateShopOptionSelect($('shopOptSearch').value), 120));
    $('shopAddOptBtn')?.addEventListener('click', () => {
      const id = Number($('shopOptSelect').value);
      const param = Math.trunc(Number($('shopOptParam').value) || 0);
      if (!$('shopOptSelect').value || !Number.isInteger(id)) {
        return showToast('Chọn chỉ số', 'Hãy tìm và chọn 1 dòng chỉ số từ danh sách.', 'warn');
      }
      mergeShopOptions([{ id, param }]);
    });
    $('shopClearOptsBtn')?.addEventListener('click', () => {
      state.shopOptions = [];
      renderShopOptionsChips();
    });
    $('shopCopyBuffOptsBtn')?.addEventListener('click', () => {
      if (!state.buffOptions.length) {
        return showToast('Buff Đồ đang trống', 'Chưa có dòng chỉ số nào trong mục Buff Đồ để copy.', 'warn');
      }
      mergeShopOptions(state.buffOptions);
      showToast('Đã copy dòng từ Buff Đồ', `Đã gắn ${state.buffOptions.length} dòng sang sản phẩm Shop.`, 'success');
    });
    $('shopSetAddBtn')?.addEventListener('click', () => {
      const sel = $('shopSetSelect');
      if (!sel || sel.value === '') {
        return showToast('Chưa chọn Set Kích Hoạt', 'Chọn 1 Set từ danh sách rồi bấm Gắn Set KH.', 'warn');
      }
      const setDef = state.activationSets[Number(sel.value)];
      if (setDef && Array.isArray(setDef.options)) {
        mergeShopOptions(setDef.options.map(id => ({ id: Number(id), param: 0 })));
        showToast('Đã gắn Set Kích Hoạt', `${setDef.name} đã được thêm vào sản phẩm Shop.`, 'success');
      }
    });
    $('shopOptionsInput')?.addEventListener('input', () => {
      state.shopOptions = parseOptionsStr($('shopOptionsInput').value).slice(0, SHOP_MAX_OPTIONS);
      renderShopOptionsChips(true);
    });
    $('shopOverrideForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const shop = currentShopObj();
      const tab = currentShopTabObj();
      const itemId = currentShopItemId();
      if (!shop || !tab) return showToast('Thiếu Shop / Tab', 'Vui lòng chọn NPC Shop và Tab.', 'warn');
      if (itemId == null || !Number.isInteger(itemId)) {
        return showToast('Chưa chọn sản phẩm', state.shopMode === 'add' ? 'Hãy nhấn chọn 1 vật phẩm từ danh mục ở trên.' : 'Hãy chọn 1 mặt hàng trong Tab.', 'warn');
      }
      const cost = Math.trunc(Number($('shopCostInput').value));
      if (!Number.isFinite(cost) || cost < 0) {
        return showToast('Giá không hợp lệ', 'Giá bán phải là số ≥ 0.', 'warn');
      }
      const isExchange = Number(shop.shop_type) === 3;
      const iconItemId = $('shopIconItemInput').value.trim()
        ? Math.trunc(Number($('shopIconItemInput').value))
        : (isExchange ? 457 : itemId);
      if (isExchange && (!Number.isFinite(iconItemId) || iconItemId <= 0)) {
        return showToast('Thiếu vật phẩm thanh toán', 'Shop đổi vật phẩm (Loại 3) cần ID item thanh toán (VD: 457 Thỏi vàng).', 'warn');
      }
      const parsedOpts = parseOptionsStr($('shopOptionsInput').value.trim());
      if (parsedOpts.length > SHOP_MAX_OPTIONS) {
        return showToast('Quá nhiều dòng chỉ số', `Mỗi sản phẩm Shop tối đa ${SHOP_MAX_OPTIONS} dòng.`, 'warn');
      }
      for (const o of parsedOpts) {
        if (GC_STAR_OPTION_IDS.has(o.id) && (o.param < 0 || o.param > GC_MAX_STARS)) {
          return showToast('Số sao vượt giới hạn', `Option #${o.id} chỉ cho phép 0–${GC_MAX_STARS} sao.`, 'warn');
        }
      }
      const itName = state.itemById.get(itemId)?.name || `Item #${itemId}`;
      const isNewAdd = !findCatalogOffer(shop, itemId) && !findShopOverride(shop.id, itemId);
      try {
        const res = await runCmd('shop.upsert', {
          shop_id: String(shop.id),
          tab_id: String(tab.id),
          item_id: String(itemId),
          icon_item_id: String(iconItemId),
          currency_type: isExchange ? '0' : String($('shopCurrencySelect').value),
          cost: String(cost),
          is_new: $('shopIsNewCheck').checked ? 'true' : 'false',
          is_sell: $('shopIsSellCheck').checked ? 'true' : 'false',
          options: serializeOptions(parsedOpts)
        }, { logTitle: `${isNewAdd ? 'Thêm' : 'Cập nhật'} ${itName} → ${shop.npc_name || `Shop #${shop.id}`}`, icon: '🏪', category: 'data' });
        state.liveOps = res.data || state.liveOps;
        renderShopTabs();
        renderShopOverridesList();
        syncShopOfferFields();
      } catch (err) { showToast('Lỗi cập nhật shop', err.message, 'error'); }
    });
    $('shopHideItemBtn')?.addEventListener('click', async () => {
      const shop = currentShopObj();
      const itemId = currentShopItemId();
      if (!shop || itemId == null) return;
      if (!confirm(`Ẩn vật phẩm #${itemId} khỏi ${shop.npc_name || `Shop #${shop.id}`}?`)) return;
      try {
        const res = await runCmd('shop.delete', { shop_id: String(shop.id), item_id: String(itemId) }, { logTitle: `Ẩn #${itemId} khỏi Shop #${shop.id}`, icon: '🙈', category: 'data' });
        state.liveOps = res.data || state.liveOps;
        renderShopTabs();
        renderShopOverridesList();
      } catch (err) { showToast('Lỗi ẩn shop', err.message, 'error'); }
    });
    $('shopResetItemBtn')?.addEventListener('click', async () => {
      const shop = currentShopObj();
      const itemId = currentShopItemId();
      if (!shop || itemId == null) return;
      try {
        const res = await runCmd('shop.reset', { shop_id: String(shop.id), item_id: String(itemId) }, { logTitle: `Gỡ/Khôi phục #${itemId} Shop #${shop.id}`, icon: '↩', category: 'data' });
        state.liveOps = res.data || state.liveOps;
        renderShopTabs();
        renderShopOverridesList();
      } catch (err) { showToast('Lỗi khôi phục shop', err.message, 'error'); }
    });

    $('reloadCombineBtn')?.addEventListener('click', loadCombineConfig);
    $('combineConfigForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const fields = {
        require_option_228_for_high_star_upgrade: $('combineReq228Check').checked ? 'true' : 'false',
        max_stars: '8'
      };
      for (let s = 0; s < 8; s++) {
        fields[`ratio_${s}`] = $(`cbRatio_${s}`)?.value;
        fields[`gold_${s}`] = $(`cbGold_${s}`)?.value;
        fields[`gem_${s}`] = $(`cbGem_${s}`)?.value;
        fields[`epgem_${s}`] = $(`cbEp_${s}`)?.value;
      }
      try {
        await runCmd('combine.configure', fields, { logTitle: 'Cập nhật Combine 8 Sao', icon: '⭐', category: 'data' });
        await loadCombineConfig();
      } catch (err) { showToast('Lỗi lưu Combine', err.message, 'error'); }
    });

    $('scan9StarBtn')?.addEventListener('click', async () => {
      $('starMigrationResult').textContent = 'Đang quét toàn bộ người chơi online...';
      try {
        const res = await runCmd('migration.stars.inspect', {}, { silent: true });
        const d = res.data || {};
        $('starMigrationResult').innerHTML = `<strong>Kết quả Dry-Run:</strong> Giới hạn chuẩn <b>${d.max_stars || 8} sao</b> • Vật phẩm vượt mốc: <b class="text-danger">${fmtNum(d.items_above_eight || 0)}</b> • Người chơi bị ảnh hưởng: <b>${fmtNum(d.players_affected || 0)}</b>`;
      } catch (err) { $('starMigrationResult').innerHTML = `<span class="text-danger">${esc(err.message)}</span>`; }
    });
    $('apply9StarBtn')?.addEventListener('click', async () => {
      if (!confirm('Chuẩn hóa tất cả vật phẩm >8 sao về 8 sao và lưu lại ngay?')) return;
      try {
        const res = await runCmd('migration.stars.apply', { policy: 'clamp' }, { logTitle: 'Migration 8 Sao', icon: '🧹', category: 'data' });
        const d = res.data || {};
        $('starMigrationResult').innerHTML = `<span class="text-emerald"><strong>Hoàn tất!</strong> Đã chuẩn hóa <b>${fmtNum(d.items_clamped || 0)}</b> vật phẩm trên <b>${fmtNum(d.players_migrated || 0)}</b> người chơi.</span>`;
      } catch (err) { showToast('Lỗi migration', err.message, 'error'); }
    });

    $('setsSearchInput')?.addEventListener('input', debounce(renderActivationSets, 140));
    $('refreshRankingsBtn')?.addEventListener('click', loadRankings);

    // Giftcodes & Lucky Spin
    $('gcItemSearch')?.addEventListener('input', debounce(renderGiftItemBrowser, 140));
    $('gcItemCategory')?.addEventListener('change', renderGiftItemBrowser);
    $('gcHistorySearch')?.addEventListener('input', debounce(renderGiftHistory, 140));
    $('gcRefreshBtn')?.addEventListener('click', loadGiftcodes);
    $('gcCancelEditBtn')?.addEventListener('click', () => {
      cancelGiftEditMode();
      $('gcCodeInput').value = '';
      showToast('Đã hủy chế độ sửa', 'Form đã chuyển sang tạo Giftcode mới.', 'info');
    });
    $('gcClearRewardsBtn')?.addEventListener('click', () => {
      state.giftRewards = [];
      renderGiftRewards();
    });
    $('gcRandomBtn')?.addEventListener('click', () => {
      const d = new Date();
      const stamp = `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, '0')}${String(d.getDate()).padStart(2, '0')}`;
      $('gcCodeInput').value = `NRO_${stamp}_${Math.random().toString(36).slice(2, 7).toUpperCase()}`;
    });
    $('giftcodeForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const code = $('gcCodeInput').value.trim().toUpperCase();
      const count = Math.trunc(Number($('gcCountInput').value));
      const exp = $('gcExpiryInput').value;
      const giftType = Number($('gcTypeSelect')?.value) === 1 ? 1 : 0;
      if (!/^[A-Z0-9_-]{1,40}$/.test(code) || (!Number.isFinite(count) || (count !== -1 && count < 1)) || !exp || !state.giftRewards.length) {
        return showToast('Giftcode chưa hợp lệ', 'Kiểm tra mã (A-Z, 0-9, _, -), số lượt (-1 hoặc ≥ 1), hạn dùng và danh sách vật phẩm.', 'warn');
      }

      const detail = [];
      for (const r of state.giftRewards) {
        const tempId = Math.trunc(Number(r.id));
        const qty = Math.max(1, Math.trunc(Number(r.quantity) || 1));
        const cleanOpts = [];
        if (tempId >= 0 && Array.isArray(r.options)) {
          if (r.options.length > GC_MAX_OPTIONS) {
            return showToast('Quá nhiều dòng chỉ số', `${r.name} có ${r.options.length} dòng (tối đa ${GC_MAX_OPTIONS} dòng/món).`, 'warn');
          }
          for (const o of r.options) {
            const optId = Math.trunc(Number(o.id));
            const param = Math.trunc(Number(o.param) || 0);
            if (!Number.isFinite(optId) || optId < -32768 || optId > 32767) {
              return showToast('Option ID không hợp lệ', `${r.name} chứa Option ID ngoài giới hạn i16.`, 'warn');
            }
            if (!Number.isFinite(param) || param < -2147483648 || param > 2147483647) {
              return showToast('Giá trị Option quá lớn', `${r.name} (Option #${optId}) có giá trị ngoài giới hạn i32.`, 'warn');
            }
            if (GC_STAR_OPTION_IDS.has(optId) && (param < 0 || param > GC_MAX_STARS)) {
              return showToast('Số sao vượt giới hạn', `${r.name}: Option #${optId} chỉ cho phép 0–${GC_MAX_STARS} sao.`, 'warn');
            }
            cleanOpts.push({ id: optId, param });
          }
        }
        detail.push({ temp_id: tempId, quantity: qty, options: cleanOpts });
      }

      const pad = n => String(n).padStart(2, '0');
      const now = new Date();
      const nowFormatted = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())} ${pad(now.getHours())}:${pad(now.getMinutes())}:${pad(now.getSeconds())}`;
      const expired = exp.replace('T', ' ') + (exp.length === 16 ? ':00' : '');
      const editing = state.gcEditing;
      const datecreate = editing?.datecreate || nowFormatted;
      const nextId = editing ? editing._id : (Math.max(0, ...state.giftcodes.map(g => Number(g._id) || 0)) + 1);
      const doc = {
        _id: nextId,
        code,
        count_left: count,
        detail,
        datecreate,
        expired,
        type: giftType
      };
      const q = new URLSearchParams({ collection: 'giftcode' });
      if (editing) {
        q.set('line', String(editing.line));
        q.set('etag', editing.etag);
      }
      const totalOpts = detail.reduce((sum, item) => sum + item.options.length, 0);
      try {
        await api(`/api/document?${q.toString()}`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(doc) });
        state.giftRewards = [];
        cancelGiftEditMode();
        $('gcCodeInput').value = '';
        showToast(
          editing ? 'Đã cập nhật Giftcode' : 'Đã phát hành Giftcode',
          `Mã ${code} (${detail.length} món, ${totalOpts} dòng chỉ số) đã sẵn sàng sử dụng ngay!`,
          'success'
        );
        logActivity(editing ? 'Cập nhật Giftcode' : 'Phát hành Giftcode', `${code} (${count === -1 ? 'vô hạn' : `${count} lượt`} • ${detail.length} món • ${totalOpts} dòng)`, '🎟️', 'event');
        await loadGiftcodes();
      } catch (err) { showToast('Không thể lưu Giftcode', err.message, 'error'); }
    });

    $('spinAddSlotBtn')?.addEventListener('click', () => {
      const id = Number($('spinAddItemSelect').value) || 457;
      const it = state.itemById.get(id) || { id, name: `Item #${id}`, icon_id: -1 };
      state.luckySpin.rewards.push({ id: state.luckySpin.rewards.length + 1, item_id: it.id, name: it.name, icon_id: it.icon_id, quantity: 1, weight: 100, broadcast: false });
      renderLuckySpinTable();
    });
    $('spinResetBtn')?.addEventListener('click', () => {
      state.luckySpin = JSON.parse(JSON.stringify(DEFAULT_LUCKY_SPIN));
      renderLuckySpinTable();
      showToast('Đã đặt lại mặc định', 'Nhấn Lưu để ghi xuống máy chủ.', 'info');
    });
    $('spinSaveBtn')?.addEventListener('click', async () => {
      const cfg = {
        enabled: $('spinEnabledCheck').checked,
        spin_cost_gold: Math.max(0, Number($('spinGoldCost').value) || 0),
        spin_cost_gems: Math.max(0, Number($('spinGemCost').value) || 0),
        daily_free_spins: Math.max(0, Number($('spinDailyFree').value) || 0),
        announcement_threshold_percent: Math.max(1, Number($('spinThreshold').value) || 5),
        rewards: (state.luckySpin.rewards || []).map((r, i) => ({ ...r, id: i + 1, quantity: Math.max(1, Number(r.quantity) || 1), weight: Math.max(1, Number(r.weight) || 1) }))
      };
      try {
        await api('/api/lucky-spin', { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(cfg, null, 2) });
        showToast('Đã lưu Vòng quay', 'Cấu hình Vòng quay may mắn đã được cập nhật.', 'success');
        logActivity('Cập nhật Vòng quay', `${cfg.rewards.length} ô phần thưởng`, '🎰', 'event');
      } catch (err) { showToast('Lỗi lưu Vòng quay', err.message, 'error'); }
    });

    // System: DB, Trades, Recall, Danger, Audit
    $('dbColSearch')?.addEventListener('input', debounce(renderCollectionsList, 140));
    $('dbDocSearch')?.addEventListener('input', debounce(() => { state.dbSearch = $('dbDocSearch').value.trim(); state.dbPage = 1; loadCollectionDocs(); }, 220));
    $('dbHealthFilter')?.addEventListener('change', () => { state.dbHealth = $('dbHealthFilter').value; state.dbPage = 1; loadCollectionDocs(); });
    $('dbPrevBtn')?.addEventListener('click', () => { if (state.dbPage > 1) { state.dbPage -= 1; loadCollectionDocs(); } });
    $('dbNextBtn')?.addEventListener('click', () => { if (state.dbPage < state.dbPages) { state.dbPage += 1; loadCollectionDocs(); } });
    $('dbAddDocBtn')?.addEventListener('click', () => openJsonDrawer(null));
    $('dbNewColBtn')?.addEventListener('click', () => { $('newColName').value = ''; $('newColModal').hidden = false; $('newColName').focus(); });
    $('newColForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const name = $('newColName').value.trim();
      try {
        await api(`/api/collection?name=${encodeURIComponent(name)}`, { method: 'POST' });
        $('newColModal').hidden = true;
        state.dbCollection = name;
        showToast('Đã tạo Collection', name, 'success');
        await loadCollectionsPanel();
      } catch (err) { showToast('Không thể tạo Collection', err.message, 'error'); }
    });
    $('dbExportBtn')?.addEventListener('click', async () => {
      if (!state.dbCollection) return;
      try {
        const res = await fetch(`/api/export?collection=${encodeURIComponent(state.dbCollection)}`, { headers: { Authorization: `Bearer ${getToken()}` } });
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const url = URL.createObjectURL(await res.blob());
        const a = document.createElement('a'); a.href = url; a.download = `${state.dbCollection}.ndjson`; a.click(); URL.revokeObjectURL(url);
      } catch (err) { showToast('Lỗi xuất file', err.message, 'error'); }
    });
    $('formatJsonBtn')?.addEventListener('click', () => {
      try {
        $('jsonEditorArea').value = JSON.stringify(JSON.parse($('jsonEditorArea').value), null, 2);
        $('jsonStatusLabel').textContent = '✓ JSON hợp lệ';
      } catch (err) { $('jsonStatusLabel').textContent = `Lỗi: ${err.message}`; }
    });
    $('copyJsonBtn')?.addEventListener('click', () => navigator.clipboard.writeText($('jsonEditorArea').value).then(() => showToast('Đã sao chép', 'JSON đã nằm trong clipboard.', 'success')));
    $('saveJsonBtn')?.addEventListener('click', async () => {
      let obj;
      try { obj = JSON.parse($('jsonEditorArea').value); }
      catch (err) { $('jsonStatusLabel').textContent = `JSON lỗi: ${err.message}`; return; }
      const q = new URLSearchParams({ collection: state.dbCollection });
      if (state.editorRecord) { q.set('line', String(state.editorRecord.line)); q.set('etag', state.editorRecord.etag); }
      try {
        await api(`/api/document?${q.toString()}`, { method: 'PUT', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(obj) });
        showToast('Đã lưu Document', `Collection ${state.dbCollection}`, 'success');
        logActivity('Lưu Document', state.dbCollection, '🗄️', 'data');
        closeDrawers();
        await loadCollectionDocs();
      } catch (err) { showToast('Không thể lưu Document', err.message, 'error'); }
    });

    $('refreshTradesBtn')?.addEventListener('click', loadTrades);
    $('tradeSearchInput')?.addEventListener('keydown', (e) => { if (e.key === 'Enter') loadTrades(); });

    $('recallForm')?.addEventListener('submit', async (e) => {
      e.preventDefault();
      const dryRun = $('recallDryRun').checked;
      if (!dryRun && !confirm('XÁC NHẬN THU HỒI THẬT vật phẩm từ người chơi online?')) return;
      try {
        const res = await runCmd('items.recall', {
          player_id: $('recallPlayerId').value.trim(),
          template_id: $('recallTemplateId').value.trim(),
          slot: $('recallSlot').value.trim(),
          created_at_ms: $('recallCreatedAt').value.trim(),
          reason: $('recallReason').value.trim(),
          dry_run: dryRun ? 'true' : 'false'
        }, { logTitle: dryRun ? 'Kiểm tra thu hồi (Dry-Run)' : 'Thu hồi vật phẩm', icon: '🧹', category: 'buff' });
        const d = res.data || {};
        const box = $('recallResultBox');
        box.hidden = false;
        box.innerHTML = `<strong>${esc(res.message || 'Hoàn tất')}</strong><br>Tìm thấy: <b>${d.items_found || 0}</b> • Đã xóa: <b class="text-danger">${d.items_removed || 0}</b>` +
          (d.affected_items?.length ? `<div style="margin-top:8px">${d.affected_items.map(it => `<div>• ${esc(it.player_name)} (#${it.player_id}) — Ô #${it.slot}, Item #${it.template_id} ×${fmtNum(it.quantity)}</div>`).join('')}</div>` : '');
      } catch (err) { showToast('Lỗi thu hồi', err.message, 'error'); }
    });

    // Danger Zone (100% real!)
    $('dangerConfirmInput')?.addEventListener('input', (e) => {
      $('dangerExecuteBtn').disabled = e.target.value.trim().toUpperCase() !== 'XAC NHAN';
    });
    $('dangerExecuteBtn')?.addEventListener('click', async () => {
      const fn = state.dangerCallback;
      $('dangerModal').hidden = true;
      state.dangerCallback = null;
      if (fn) await fn();
    });
    $('dangerKickAllBtn')?.addEventListener('click', () => openDangerConfirm(
      '🚨 Ngắt kết nối TOÀN BỘ người chơi',
      'Server sẽ lưu dữ liệu toàn bộ người chơi đang online xuống MongoDB rồi ngắt kết nối ngay lập tức.',
      () => runCmd('player.kick_all', { reason: 'Quản trị viên ngắt kết nối toàn bộ phiên để bảo trì.' }, { logTitle: 'Kick All Players', icon: '🚨', category: 'event' }).then(() => refreshRuntimeStatus(true)).catch(e => showToast('Lỗi', e.message, 'error'))
    ));
    $('dangerMtKickBtn')?.addEventListener('click', () => openDangerConfirm(
      '🚧 Bảo trì khẩn cấp + Kick All',
      'Bật chế độ bảo trì (khóa đăng nhập mới) và lưu + ngắt kết nối toàn bộ người chơi ngay lập tức.',
      async () => {
        try {
          await runCmd('maintenance.set', { enabled: 'true', message: 'Máy chủ bảo trì khẩn cấp!' }, { silent: true });
          await runCmd('player.kick_all', { reason: 'Máy chủ bảo trì khẩn cấp. Dữ liệu đã được lưu an toàn.' }, { logTitle: 'Bảo trì khẩn cấp + Kick All', icon: '🚧', category: 'event' });
          await refreshRuntimeStatus(true);
        } catch (e) { showToast('Lỗi', e.message, 'error'); }
      }
    ));
    $('dangerMtOnlyBtn')?.addEventListener('click', () => openDangerConfirm(
      '🔒 Bật Bảo trì khẩn cấp',
      'Bật cờ bảo trì để chặn đăng nhập mới ngay lập tức (không ngắt kết nối người đang chơi).',
      () => runCmd('maintenance.set', { enabled: 'true', message: 'Máy chủ đang bảo trì nâng cấp.' }, { logTitle: 'Bật bảo trì khẩn cấp', icon: '🔒', category: 'event' }).then(() => refreshRuntimeStatus(true)).catch(e => showToast('Lỗi', e.message, 'error'))
    ));

    $('auditSearchInput')?.addEventListener('input', debounce(renderActivityViews, 140));
    $('auditFilterSelect')?.addEventListener('change', renderActivityViews);
    $('auditClearBtn')?.addEventListener('click', () => { state.activity = []; state.unreadActivity = 0; $('activityBadge').hidden = true; renderActivityViews(); });

    /* ==================== GLOBAL EVENT DELEGATION (100% CSP-SAFE) ==================== */
    document.addEventListener('click', async (e) => {
      // Navigation
      const nav = e.target.closest('.side-nav .nav-item[data-view]');
      if (nav) { switchView(nav.dataset.view); return; }

      const jump = e.target.closest('[data-jump-view]');
      if (jump) { switchView(jump.dataset.jumpView); return; }

      const subtab = e.target.closest('.subtab-btn[data-tab]');
      if (subtab) {
        const group = subtab.closest('.subtab-bar')?.dataset.tabGroup;
        if (group) switchSubtab(group, subtab.dataset.tab);
        return;
      }

      const closeModal = e.target.closest('[data-close-modal]');
      if (closeModal) { const m = $(closeModal.dataset.closeModal); if (m) m.hidden = true; return; }

      // Jump to Buff player
      const jumpBuff = e.target.closest('[data-jump-buff]');
      if (jumpBuff) {
        const target = jumpBuff.dataset.jumpBuff;
        switchView('buff');
        inspectPlayer(target);
        return;
      }

      // Buff Studio delegated clicks
      const pickRecent = e.target.closest('[data-pick-player]');
      if (pickRecent) { inspectPlayer(pickRecent.dataset.pickPlayer); return; }

      const quickItem = e.target.closest('[data-quick-item]');
      if (quickItem) { selectBuffItem(quickItem.dataset.quickItem); return; }

      const pickBuff = e.target.closest('[data-pick-buff-item]');
      if (pickBuff) { selectBuffItem(pickBuff.dataset.pickBuffItem); return; }

      const setQty = e.target.closest('[data-set-qty]');
      if (setQty) { $('buffItemQty').value = setQty.dataset.setQty; return; }

      const preset = e.target.closest('[data-buff-preset]');
      if (preset) {
        const list = BUFF_PRESETS[preset.dataset.buffPreset] || [];
        list.forEach(o => {
          const ex = state.buffOptions.find(x => x.id === o.id);
          if (ex) ex.param = o.param;
          else state.buffOptions.push({ ...o });
        });
        renderBuffOptionsChips();
        return;
      }

      const appendOpt = e.target.closest('[data-append-opt-input]');
      if (appendOpt) {
        const inp = $(appendOpt.dataset.appendOptInput);
        if (inp) {
          const existing = parseOptionsStr(inp.value);
          const toAdd = parseOptionsStr(appendOpt.dataset.appendOptVal || '');
          for (const o of toAdd) {
            const found = existing.find(x => x.id === o.id);
            if (found) found.param = o.param;
            else existing.push({ ...o });
          }
          inp.value = serializeOptions(existing);
          showToast('Đã gắn dòng ngẫu nhiên', `${inp.value} — khi người chơi mặc/dùng sẽ mở ngẫu nhiên chỉ số VIP.`, 'info');
        }
        return;
      }

      const delOpt = e.target.closest('[data-del-buff-opt]');
      if (delOpt) { state.buffOptions.splice(Number(delOpt.dataset.delBuffOpt), 1); renderBuffOptionsChips(); return; }

      const delQueue = e.target.closest('[data-del-queue]');
      if (delQueue) { state.buffQueue.splice(Number(delQueue.dataset.delQueue), 1); renderBuffQueue(); return; }

      const quickBuff = e.target.closest('[data-quick-buff]');
      if (quickBuff) { executeQuickBuff(quickBuff.dataset.quickBuff); return; }

      const kickBtn = e.target.closest('[data-kick-player]');
      if (kickBtn) {
        const pid = kickBtn.dataset.kickPlayer;
        const reason = prompt(`Nhập lý do Kick nhân vật #${pid}:`, 'Bạn đã bị ngắt kết nối bởi quản trị viên.');
        if (reason === null) return;
        try {
          await runCmd('player.kick', { target: pid, reason }, { logTitle: `Kick #${pid}`, icon: '⚡', category: 'buff' });
          inspectPlayer(pid);
        } catch (err) { showToast('Lỗi Kick', err.message, 'error'); }
        return;
      }

      const cloneBag = e.target.closest('[data-clone-bag-item]');
      if (cloneBag) {
        selectBuffItem(cloneBag.dataset.cloneBagItem);
        state.buffOptions = parseOptionsStr(cloneBag.dataset.cloneOpts || '').filter(o => o.id !== 73);
        renderBuffOptionsChips();
        showToast('Đã copy vào Buff Studio', 'Bạn có thể chỉnh sửa thêm chỉ số rồi bấm Buff ngay.', 'info');
        return;
      }

      const recallSlot = e.target.closest('[data-recall-slot]');
      if (recallSlot) {
        const pid = recallSlot.dataset.recallPid;
        const slot = recallSlot.dataset.recallSlot;
        const tpl = recallSlot.dataset.recallTpl;
        if (!confirm(`Thu hồi vật phẩm #${tpl} tại ô túi #${slot} của nhân vật #${pid}?`)) return;
        try {
          await runCmd('items.recall', { player_id: pid, slot, template_id: tpl, dry_run: 'false', reason: 'Thu hồi trực tiếp từ Buff Studio' }, { logTitle: `Thu hồi ô #${slot}`, icon: '🧹', category: 'buff' });
          inspectPlayer(pid);
        } catch (err) { showToast('Lỗi thu hồi', err.message, 'error'); }
        return;
      }

      // Events & Rates delegated clicks
      const ratePreset = e.target.closest('[data-rate-preset]');
      if (ratePreset) {
        const [ex, dex, g, dr, skh] = ratePreset.dataset.ratePreset.split(',');
        $('rateExpInput').value = ex;
        $('rateDiscipleInput').value = dex;
        $('rateGoldInput').value = g;
        $('rateDropInput').value = dr;
        if (skh != null && $('rateActivationInput')) $('rateActivationInput').value = skh;
        showToast('Đã điền mẫu tỷ lệ', 'Nhấn "Áp dụng Tỷ lệ ngay" để kích hoạt trên server.', 'info');
        return;
      }

      const skhPreset = e.target.closest('[data-skh-preset]');
      if (skhPreset) {
        if ($('skhRateInput')) $('skhRateInput').value = skhPreset.dataset.skhPreset;
        showToast('Đã chọn mẫu tỷ lệ SKH', `Mức ${skhPreset.dataset.skhPreset}% — nhấn "Áp dụng tỷ lệ SKH" để lưu ngay.`, 'info');
        return;
      }

      const annTpl = e.target.closest('[data-announce-tpl]');
      if (annTpl) { $('announceMessage').value = annTpl.dataset.announceTpl; $('announceMessage').focus(); return; }

      const mtSecs = e.target.closest('[data-mt-secs]');
      if (mtSecs) { $('mtCountdownSecs').value = mtSecs.dataset.mtSecs; return; }

      const saveNoel=e.target.closest('#saveNoelSchedule');
      if (saveNoel) { await saveNoelSchedule(saveNoel); return; }
      const toggleEv = e.target.closest('[data-toggle-event]');
      if (toggleEv) {
        const id = toggleEv.dataset.toggleEvent;
        const enabled = toggleEv.dataset.nextEnabled;
        try {
          await runCmd('events.toggle', { event_id:id, enabled }, { logTitle: `${enabled === 'true' ? 'Bật' : 'Tắt'} sự kiện ${id}`, icon: '🎉', category: 'event' });
          await loadEventsRegistry();
        } catch (err) { showToast('Lỗi bật/tắt sự kiện', err.message, 'error'); }
        return;
      }

      // Accounts delegated clicks
      const accAct = e.target.closest('[data-acc-act]');
      if (accAct) {
        const act = accAct.dataset.accAct;
        const user = accAct.dataset.user;
        if (act === 'balance') {
          $('accBalUser').value = user;
          $('accBalAmount').focus();
          $('accBalanceForm').scrollIntoView({ behavior: 'smooth', block: 'center' });
        } else if (act === 'reset_pass') {
          $('rpUsername').value = user;
          $('rpPassword').value = '';
          $('resetPassModal').hidden = false;
          $('rpPassword').focus();
        } else if (act === 'ban' || act === 'unban' || act === 'activate' || act === 'deactivate') {
          if ((act === 'ban' || act === 'deactivate') && !confirm(`Xác nhận thực hiện "${act}" với tài khoản ${user}?`)) return;
          try { await accountApiAction(act, { username: user }); await loadAccounts(true); }
          catch (err) { showToast('Lỗi tài khoản', err.message, 'error'); }
        }
        return;
      }

      // Bosses delegated clicks
      const bossAct = e.target.closest('[data-boss-act]');
      if (bossAct) {
        const act = bossAct.dataset.bossAct;
        const id = bossAct.dataset.bossId;
        try {
          if (act === 'respawn') {
            await runCmd('boss.respawn', { boss_id: id }, { logTitle: `Hồi sinh Boss #${id}`, icon: '🐉', category: 'boss' });
          } else if (act === 'spawn') {
            const m = prompt(`Nhập Map ID để gọi Boss #${id}:`, bossAct.dataset.bossMap || '0');
            if (m === null) return;
            await runCmd('boss.spawn', { boss_id: id, map_id: m }, { logTitle: `Gọi Boss #${id} → Map ${m}`, icon: '📍', category: 'boss' });
          } else if (act === 'config') {
            const hp = prompt(`Nhập HP tối đa mới cho Boss #${id} (để trống = giữ nguyên):`, bossAct.dataset.bossHp || '');
            if (hp === null) return;
            const atk = prompt(`Nhập Sức đánh mới cho Boss #${id} (để trống = giữ nguyên):`, '');
            if (atk === null) return;
            if (!hp.trim() && !atk.trim()) return;
            await runCmd('boss.configure', { boss_id: id, max_hp: hp.trim(), attack: atk.trim() }, { logTitle: `Chỉnh Boss #${id}`, icon: '⚙️', category: 'boss' });
          } else if (act === 'delete') {
            if (!confirm(`Xóa Boss sự kiện #${id}?`)) return;
            const res = await runCmd('boss.delete', { boss_id: id }, { logTitle: `Xóa Boss #${id}`, icon: '🗑', category: 'boss' });
            state.liveOps = res.data || state.liveOps;
          }
          await loadBosses(true);
        } catch (err) { showToast('Lỗi điều khiển Boss', err.message, 'error'); }
        return;
      }

      const delMobOv = e.target.closest('[data-del-mob-ov]');
      if (delMobOv) {
        try {
          const res = await runCmd('mob.delete', { map_id: delMobOv.dataset.delMobOv, mob_template_id: delMobOv.dataset.mobTpl }, { logTitle: 'Khôi phục Quái gốc', icon: '↩', category: 'boss' });
          state.liveOps = res.data || state.liveOps;
          renderMobOverridesList();
        } catch (err) { showToast('Lỗi khôi phục quái', err.message, 'error'); }
        return;
      }

      // Drops & Per-Map Gold delegated clicks
      const selDropMap = e.target.closest('[data-sel-drop-map]');
      if (selDropMap) {
        const m = state.mapById.get(Number(selDropMap.dataset.selDropMap));
        if (m) selectDropMap(m);
        return;
      }
      const jumpMapGold = e.target.closest('[data-jump-map-gold]');
      if (jumpMapGold) {
        const m = state.mapById.get(Number(jumpMapGold.dataset.jumpMapGold));
        if (m) selectDropMap(m);
        return;
      }
      const mapGoldPreset = e.target.closest('[data-map-gold-preset]');
      if (mapGoldPreset) {
        const [minG, maxG, ch] = mapGoldPreset.dataset.mapGoldPreset.split(',');
        if ($('mapGoldMinInput')) $('mapGoldMinInput').value = minG;
        if ($('mapGoldMaxInput')) $('mapGoldMaxInput').value = maxG;
        if ($('mapGoldChanceInput')) $('mapGoldChanceInput').value = ch;
        showToast('Đã điền mẫu vàng rơi Map', 'Nhấn "Lưu vàng rơi Map" để áp dụng ngay.', 'info');
        return;
      }
      const drRate = e.target.closest('[data-dr-rate]');
      if (drRate) { $('drRate').value = drRate.dataset.drRate; return; }

      const dropEdit = e.target.closest('[data-drop-edit]');
      if (dropEdit) {
        const r = (state.liveOps?.drop_rules || []).find(x => String(x.id) === dropEdit.dataset.dropEdit);
        if (r) openDropModal(r);
        return;
      }
      const dropToggle = e.target.closest('[data-drop-toggle]');
      if (dropToggle) {
        try {
          const res = await runCmd('drop.toggle', { id: dropToggle.dataset.dropToggle }, { logTitle: `Bật/tắt luật rơi #${dropToggle.dataset.dropToggle}`, icon: '🗺️', category: 'data' });
          state.liveOps = res.data || state.liveOps;
          if (state.selectedDropMap) selectDropMap(state.selectedDropMap);
        } catch (err) { showToast('Lỗi', err.message, 'error'); }
        return;
      }
      const dropDel = e.target.closest('[data-drop-del]');
      if (dropDel) {
        if (!confirm(`Xóa luật rơi #${dropDel.dataset.dropDel}?`)) return;
        try {
          const res = await runCmd('drop.delete', { id: dropDel.dataset.dropDel }, { logTitle: `Xóa luật rơi #${dropDel.dataset.dropDel}`, icon: '🗑', category: 'data' });
          state.liveOps = res.data || state.liveOps;
          if (state.selectedDropMap) selectDropMap(state.selectedDropMap);
        } catch (err) { showToast('Lỗi', err.message, 'error'); }
        return;
      }

      // Shop Studio delegated clicks & Set quick buff
      const shopModeBtn = e.target.closest('[data-shop-mode]');
      if (shopModeBtn) {
        setShopMode(shopModeBtn.dataset.shopMode);
        return;
      }
      const shopPickNew = e.target.closest('[data-shop-pick-new]');
      if (shopPickNew) {
        selectShopNewItem(shopPickNew.dataset.shopPickNew);
        return;
      }
      const shopCostBtn = e.target.closest('[data-shop-cost]');
      if (shopCostBtn && $('shopCostInput')) {
        $('shopCostInput').value = shopCostBtn.dataset.shopCost;
        return;
      }
      const shopPayItem = e.target.closest('[data-shop-pay-item]');
      if (shopPayItem && $('shopIconItemInput')) {
        $('shopIconItemInput').value = shopPayItem.dataset.shopPayItem;
        return;
      }
      const jumpSanta = e.target.closest('[data-shop-jump-santa]');
      if (jumpSanta) {
        const santa = (state.liveOps?.shops || []).find(s => Number(s.npc_id) === 39 && Number(s.shop_type) === 0)
          || (state.liveOps?.shops || []).find(s => Number(s.npc_id) === 39);
        if (santa && $('shopSelect')) {
          $('shopSelect').value = String(santa.id);
          renderShopTabs();
          syncShopOfferFields();
          showToast('Đã chuyển sang Shop Santa', `${santa.npc_name || 'Santa'} (#${santa.id}) hỗ trợ toàn bộ vật phẩm.`, 'success');
        }
        return;
      }
      const shopPreset = e.target.closest('[data-shop-preset]');
      if (shopPreset) {
        const list = GC_OPTION_PRESETS[shopPreset.dataset.shopPreset];
        if (list) mergeShopOptions(list);
        return;
      }
      const shopOptDel = e.target.closest('[data-shop-opt-del]');
      if (shopOptDel) {
        state.shopOptions.splice(Number(shopOptDel.dataset.shopOptDel), 1);
        renderShopOptionsChips();
        return;
      }
      const shopEditOv = e.target.closest('[data-shop-edit-ov]');
      if (shopEditOv) {
        const [sid, tid, iid] = shopEditOv.dataset.shopEditOv.split(':');
        if ($('shopSelect')) $('shopSelect').value = sid;
        renderShopTabs();
        if ($('shopTabSelect')) $('shopTabSelect').value = tid;
        setShopMode('edit', true);
        if ($('shopItemSelect')) $('shopItemSelect').value = iid;
        syncShopOfferFields();
        $('shopOverrideForm')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
        return;
      }
      const shopPickOffer = e.target.closest('[data-shop-pick-tab-offer]');
      if (shopPickOffer) {
        setShopMode('edit', true);
        if ($('shopItemSelect')) $('shopItemSelect').value = shopPickOffer.dataset.shopPickTabOffer;
        syncShopOfferFields();
        $('shopOverrideForm')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
        return;
      }
      const shopReset = e.target.closest('[data-shop-reset]');
      if (shopReset) {
        try {
          const res = await runCmd('shop.reset', { shop_id: shopReset.dataset.shopReset, item_id: shopReset.dataset.shopItem }, { logTitle: 'Gỡ/Khôi phục Shop', icon: '↩', category: 'data' });
          state.liveOps = res.data || state.liveOps;
          renderShopTabs();
          renderShopOverridesList();
        } catch (err) { showToast('Lỗi', err.message, 'error'); }
        return;
      }
      const applySet = e.target.closest('[data-apply-set-opts]');
      if (applySet) {
        state.buffOptions = parseOptionsStr(applySet.dataset.applySetOpts);
        switchView('buff');
        renderBuffOptionsChips();
        showToast('Đã nạp mã Option Set Kích Hoạt', 'Chọn vật phẩm & nhân vật ở Buff Đồ rồi gửi ngay!', 'success');
        return;
      }

      // Giftcodes & Lucky Spin
      const gcAdd = e.target.closest('[data-gc-add]');
      if (gcAdd) {
        const tempId = Number(gcAdd.dataset.gcAdd);
        const defaultQty = Math.max(1, Number(gcAdd.dataset.gcDefaultQty) || 1);
        const meta = resolveGiftItemMeta(tempId);
        if (meta) {
          const ex = state.giftRewards.find(r => Number(r.id) === tempId);
          if (ex) {
            ex.quantity = Math.max(1, Number(ex.quantity) || 1) + defaultQty;
            if (tempId >= 0) ex.expanded = true;
          } else {
            state.giftRewards.push({
              ...meta,
              quantity: defaultQty,
              options: [],
              expanded: tempId >= 0 && isOptionFriendlyItem(meta),
              optSearch: '',
              optVal: 15
            });
          }
          renderGiftRewards();
        }
        return;
      }
      const gcDel = e.target.closest('[data-gc-del]');
      if (gcDel) { state.giftRewards.splice(Number(gcDel.dataset.gcDel), 1); renderGiftRewards(); return; }

      const gcToggleOpts = e.target.closest('[data-gc-toggle-opts]');
      if (gcToggleOpts) {
        const r = state.giftRewards[Number(gcToggleOpts.dataset.gcToggleOpts)];
        if (r && Number(r.id) >= 0) {
          r.expanded = !r.expanded;
          renderGiftRewards();
        }
        return;
      }

      const gcPreset = e.target.closest('[data-gc-preset]');
      if (gcPreset) {
        const [idxStr, presetKey] = gcPreset.dataset.gcPreset.split(':');
        const idx = Number(idxStr);
        const r = state.giftRewards[idx];
        const list = GC_OPTION_PRESETS[presetKey];
        if (r && list) {
          mergeGiftRewardOptions(r, list);
          syncGiftRewardInlineUI(idx);
        }
        return;
      }

      const gcOptAdd = e.target.closest('[data-gc-opt-add]');
      if (gcOptAdd) {
        const idx = Number(gcOptAdd.dataset.gcOptAdd);
        const r = state.giftRewards[idx];
        const card = document.querySelector(`[data-gc-card="${idx}"]`);
        const sel = card?.querySelector(`[data-gc-opt-select="${idx}"]`);
        const valInput = card?.querySelector(`[data-gc-opt-val="${idx}"]`);
        const optId = Number(sel?.value);
        if (!r || !sel?.value || !Number.isFinite(optId)) {
          return showToast('Chưa chọn dòng chỉ số', 'Hãy tìm và chọn 1 dòng từ danh sách chỉ số trước.', 'warn');
        }
        const param = Math.trunc(Number(valInput?.value) || 0);
        r.optVal = param;
        mergeGiftRewardOptions(r, [{ id: optId, param }]);
        syncGiftRewardInlineUI(idx);
        return;
      }

      const gcOptDel = e.target.closest('[data-gc-opt-del]');
      if (gcOptDel) {
        const [idxStr, oIdxStr] = gcOptDel.dataset.gcOptDel.split(':');
        const idx = Number(idxStr);
        const r = state.giftRewards[idx];
        if (r && Array.isArray(r.options)) {
          r.options.splice(Number(oIdxStr), 1);
          syncGiftRewardInlineUI(idx);
        }
        return;
      }

      const gcOptClear = e.target.closest('[data-gc-opt-clear]');
      if (gcOptClear) {
        const idx = Number(gcOptClear.dataset.gcOptClear);
        const r = state.giftRewards[idx];
        if (r) {
          r.options = [];
          syncGiftRewardInlineUI(idx);
        }
        return;
      }

      const gcSetAdd = e.target.closest('[data-gc-set-add]');
      if (gcSetAdd) {
        const idx = Number(gcSetAdd.dataset.gcSetAdd);
        const r = state.giftRewards[idx];
        const card = document.querySelector(`[data-gc-card="${idx}"]`);
        const sel = card?.querySelector(`[data-gc-set-select="${idx}"]`);
        if (!r || !sel || sel.value === '') {
          return showToast('Chưa chọn Set Kích Hoạt', 'Chọn 1 Set Kích Hoạt từ danh sách rồi bấm Gắn Set KH.', 'warn');
        }
        const setDef = state.activationSets[Number(sel.value)];
        if (setDef && Array.isArray(setDef.options)) {
          mergeGiftRewardOptions(r, setDef.options.map(id => ({ id: Number(id), param: 0 })));
          syncGiftRewardInlineUI(idx);
          showToast('Đã gắn Set Kích Hoạt', `${setDef.name} → ${r.name}`, 'success');
        }
        return;
      }

      const gcCopyBuff = e.target.closest('[data-gc-copy-buff]');
      if (gcCopyBuff) {
        const idx = Number(gcCopyBuff.dataset.gcCopyBuff);
        const r = state.giftRewards[idx];
        if (r && state.buffOptions.length) {
          mergeGiftRewardOptions(r, state.buffOptions);
          syncGiftRewardInlineUI(idx);
          showToast('Đã copy dòng từ Buff Đồ', `Đã gắn ${state.buffOptions.length} dòng sang ${r.name}.`, 'success');
        }
        return;
      }

      const editGc = e.target.closest('[data-edit-giftcode]');
      if (editGc) {
        const doc = state.giftcodes.find(g => String(g._id) === editGc.dataset.editGiftcode);
        if (doc) loadGiftcodeIntoForm(doc, true);
        return;
      }

      const cloneGc = e.target.closest('[data-clone-giftcode]');
      if (cloneGc) {
        const doc = state.giftcodes.find(g => String(g._id) === cloneGc.dataset.cloneGiftcode);
        if (doc) loadGiftcodeIntoForm(doc, false);
        return;
      }

      const copyTxt = e.target.closest('[data-copy-text]');
      if (copyTxt) { navigator.clipboard.writeText(copyTxt.dataset.copyText).then(() => showToast('Đã sao chép', copyTxt.dataset.copyText, 'success')); return; }

      const delGc = e.target.closest('[data-del-giftcode]');
      if (delGc) {
        if (!confirm('Xóa Giftcode này khỏi hệ thống?')) return;
        try {
          await api(`/api/document?collection=giftcode&line=${delGc.dataset.delGiftcode}&etag=${encodeURIComponent(delGc.dataset.gcEtag)}`, { method: 'DELETE' });
          if (state.gcEditing && String(state.gcEditing.line) === delGc.dataset.delGiftcode) cancelGiftEditMode();
          showToast('Đã xóa Giftcode', 'Xóa thành công.', 'success');
          await loadGiftcodes();
        } catch (err) { showToast('Lỗi xóa Giftcode', err.message, 'error'); }
        return;
      }

      const spinDel = e.target.closest('[data-spin-del]');
      if (spinDel) {
        if ((state.luckySpin?.rewards || []).length <= 1) return showToast('Tối thiểu 1 ô', 'Vòng quay phải có ít nhất 1 phần thưởng.', 'warn');
        state.luckySpin.rewards.splice(Number(spinDel.dataset.spinDel), 1);
        renderLuckySpinTable();
        return;
      }

      // DB Explorer
      const selCol = e.target.closest('[data-sel-col]');
      if (selCol) {
        state.dbCollection = selCol.dataset.selCol;
        state.dbPage = 1;
        renderCollectionsList();
        loadCollectionDocs();
        return;
      }
      const docEdit = e.target.closest('[data-doc-edit]');
      if (docEdit) {
        const rec = state.dbRecords.find(r => String(r.line) === docEdit.dataset.docEdit);
        if (rec) openJsonDrawer(rec);
        return;
      }
      const docDel = e.target.closest('[data-doc-del]');
      if (docDel) {
        const rec = state.dbRecords.find(r => String(r.line) === docDel.dataset.docDel);
        if (!rec || !confirm(`Xóa document dòng #${rec.line} khỏi ${state.dbCollection}?`)) return;
        try {
          await api(`/api/document?collection=${encodeURIComponent(state.dbCollection)}&line=${rec.line}&etag=${encodeURIComponent(rec.etag)}`, { method: 'DELETE' });
          showToast('Đã xóa Document', `Dòng #${rec.line}`, 'success');
          await loadCollectionDocs();
        } catch (err) { showToast('Lỗi xóa Document', err.message, 'error'); }
      }
    });

    // Delegated inputs (Shop options, Giftcode qty, item options & Lucky Spin inline edits)
    document.addEventListener('input', (e) => {
      const shopOptParam = e.target.closest('[data-shop-opt-param]');
      if (shopOptParam) {
        const idx = Number(shopOptParam.dataset.shopOptParam);
        const opt = state.shopOptions[idx];
        if (opt) {
          let val = Math.trunc(Number(shopOptParam.value) || 0);
          if (GC_STAR_OPTION_IDS.has(opt.id) && val > GC_MAX_STARS) {
            val = GC_MAX_STARS;
            shopOptParam.value = String(val);
          } else if (opt.id === RANDOM_HIDDEN_OPTION_ID && val > RANDOM_HIDDEN_MAX_LINES) {
            val = RANDOM_HIDDEN_MAX_LINES;
            shopOptParam.value = String(val);
          }
          opt.param = val;
          if ($('shopOptionsInput')) $('shopOptionsInput').value = serializeOptions(state.shopOptions);
        }
        return;
      }
      const gcQty = e.target.closest('[data-gc-qty]');
      if (gcQty) {
        const r = state.giftRewards[Number(gcQty.dataset.gcQty)];
        if (r) r.quantity = Math.max(1, Math.trunc(Number(gcQty.value) || 1));
        return;
      }
      const gcOptParam = e.target.closest('[data-gc-opt-param]');
      if (gcOptParam) {
        const [idxStr, oIdxStr] = gcOptParam.dataset.gcOptParam.split(':');
        const idx = Number(idxStr);
        const oIdx = Number(oIdxStr);
        const r = state.giftRewards[idx];
        const opt = r?.options?.[oIdx];
        if (opt) {
          let val = Math.trunc(Number(gcOptParam.value) || 0);
          if (GC_STAR_OPTION_IDS.has(opt.id) && val > GC_MAX_STARS) {
            val = GC_MAX_STARS;
            gcOptParam.value = String(val);
          } else if (opt.id === RANDOM_HIDDEN_OPTION_ID && val > RANDOM_HIDDEN_MAX_LINES) {
            val = RANDOM_HIDDEN_MAX_LINES;
            gcOptParam.value = String(val);
          }
          opt.param = val;
          const card = document.querySelector(`[data-gc-card="${idx}"]`);
          const rawInput = card?.querySelector(`[data-gc-opt-raw="${idx}"]`);
          if (rawInput) rawInput.value = serializeOptions(r.options);
        }
        return;
      }
      const gcOptSearch = e.target.closest('[data-gc-opt-search]');
      if (gcOptSearch) {
        const idx = Number(gcOptSearch.dataset.gcOptSearch);
        const r = state.giftRewards[idx];
        if (r) {
          r.optSearch = gcOptSearch.value;
          const card = document.querySelector(`[data-gc-card="${idx}"]`);
          const sel = card?.querySelector(`[data-gc-opt-select="${idx}"]`);
          if (sel) {
            sel.innerHTML = buildOptionSelectOptionsHtml(r.optSearch);
            if (r.optSearch.trim() && sel.options.length > 1) sel.selectedIndex = 1;
          }
        }
        return;
      }
      const gcOptVal = e.target.closest('[data-gc-opt-val]');
      if (gcOptVal) {
        const r = state.giftRewards[Number(gcOptVal.dataset.gcOptVal)];
        if (r) r.optVal = Math.trunc(Number(gcOptVal.value) || 0);
        return;
      }
      const gcOptRaw = e.target.closest('[data-gc-opt-raw]');
      if (gcOptRaw) {
        const idx = Number(gcOptRaw.dataset.gcOptRaw);
        const r = state.giftRewards[idx];
        if (r) {
          r.options = parseOptionsStr(gcOptRaw.value).slice(0, GC_MAX_OPTIONS);
          syncGiftRewardInlineUI(idx, true);
        }
        return;
      }
      const spQty = e.target.closest('[data-spin-qty]');
      if (spQty && state.luckySpin?.rewards) {
        const r = state.luckySpin.rewards[Number(spQty.dataset.spinQty)];
        if (r) r.quantity = Math.max(1, Number(spQty.value) || 1);
        return;
      }
      const spW = e.target.closest('[data-spin-weight]');
      if (spW && state.luckySpin?.rewards) {
        const idx = Number(spW.dataset.spinWeight);
        if (state.luckySpin.rewards[idx]) {
          state.luckySpin.rewards[idx].weight = Math.max(1, Number(spW.value) || 1);
          const totalW = state.luckySpin.rewards.reduce((s, r) => s + Math.max(1, Number(r.weight) || 1), 0) || 1;
          if ($('spinTotalWeight')) $('spinTotalWeight').textContent = fmtNum(totalW);
          state.luckySpin.rewards.forEach((r, i) => {
            const cell = document.querySelector(`[data-spin-pct="${i}"]`);
            if (cell) cell.textContent = `${((Math.max(1, Number(r.weight) || 1) / totalW) * 100).toFixed(2)}%`;
          });
        }
      }
    });

    document.addEventListener('change', (e) => {
      const spBc = e.target.closest('[data-spin-bc]');
      if (spBc && state.luckySpin?.rewards) {
        const r = state.luckySpin.rewards[Number(spBc.dataset.spinBc)];
        if (r) r.broadcast = spBc.checked;
      }
    });

    // Prevent Enter inside inline option/search inputs from accidentally submitting parent forms
    document.addEventListener('keydown', (e) => {
      if (e.key !== 'Enter') return;
      if (e.target.closest('#shopOptSearch, #shopOptParam')) {
        e.preventDefault();
        $('shopAddOptBtn')?.click();
        return;
      }
      if (e.target.closest('#shopNewItemSearch, #shopTabGridSearch, #shopOptionsInput, [data-shop-opt-param]')) {
        e.preventDefault();
        return;
      }
      const gcOptAddTrigger = e.target.closest('[data-gc-opt-search], [data-gc-opt-val]');
      if (gcOptAddTrigger) {
        e.preventDefault();
        const idx = gcOptAddTrigger.dataset.gcOptSearch ?? gcOptAddTrigger.dataset.gcOptVal;
        const addBtn = document.querySelector(`[data-gc-opt-add="${idx}"]`);
        if (addBtn) addBtn.click();
        return;
      }
      if (e.target.closest('#gcItemSearch, [data-gc-qty], [data-gc-opt-param], [data-gc-opt-raw]')) {
        e.preventDefault();
      }
    });

    // CSP-safe game icon load/error handlers
    document.addEventListener('load', (e) => {
      const img = e.target;
      if (img instanceof HTMLImageElement && img.hasAttribute('data-game-icon')) {
        img.parentElement?.classList.add('is-loaded');
      }
    }, true);
    document.addEventListener('error', (e) => {
      const img = e.target;
      if (img instanceof HTMLImageElement && img.hasAttribute('data-game-icon')) {
        img.hidden = true;
      }
    }, true);

    // Keyboard shortcuts
    document.addEventListener('keydown', (e) => {
      if (e.key === 'Escape') {
        ['tokenModal', 'createAccModal', 'resetPassModal', 'createBossModal', 'dropRuleModal', 'dangerModal', 'newColModal'].forEach(id => {
          const el = $(id);
          if (el) el.hidden = true;
        });
        closeDrawers();
        toggleNavigation(false);
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'b') {
        e.preventDefault();
        $('collapseSidebarBtn')?.click();
      }
    });
  }

  /* ==================== INIT ==================== */
  document.addEventListener('DOMContentLoaded', () => {
    state.adminToken = getToken();
    bindAllEvents();
    logActivity('Mở trang quản trị', 'Bắt đầu phiên làm việc.', '✓', 'data');
    loadOverview();
  });
})();
