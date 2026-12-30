const accentColor = {
  ok: "#4ADE80",
  warn: "#FBBF24",
  crit: "#FF4500",
  off: "#C084FC",
  unknown: "#64748B",
};

const state = {
  tiles: [],
  groups: ["All groups"],
  selectedId: null,
  pageIndex: 0,
  tilesPerPage: 6,
  editingId: null,
  layout: "table",
  sortKey: "name",
  sortDir: 1,
  thresholds: { ok: 50, warn: 100, crit: 250 },
  knownGroupNames: [],
  chartHit: null,
  /** Wall-clock ms when `tiles[].points` ages were computed (for live scroll). */
  seriesAtMs: 0,
  uiTheme: "dark",
};

const els = {
  grid: document.getElementById("grid"),
  group: document.getElementById("group"),
  layout: document.getElementById("layout"),
  range: document.getElementById("range"),
  status: document.getElementById("status"),
  pager: document.getElementById("pager"),
  pageText: document.getElementById("pageText"),
  prevPage: document.getElementById("prevPage"),
  nextPage: document.getElementById("nextPage"),
  newHost: document.getElementById("newHost"),
  addHost: document.getElementById("addHost"),
  addHostForm: document.getElementById("addHostForm"),
  openSettings: document.getElementById("openSettings"),
  toggleTheme: document.getElementById("toggleTheme"),
  openHelp: document.getElementById("openHelp"),
  editModal: document.getElementById("editModal"),
  settingsModal: document.getElementById("settingsModal"),
  helpModal: document.getElementById("helpModal"),
  aboutModal: document.getElementById("aboutModal"),
  notifyModal: document.getElementById("notifyModal"),
  notifyCard: document.querySelector("#notifyModal .notify-card"),
  notifyIcon: document.getElementById("notifyIcon"),
  notifyTitle: document.getElementById("notifyTitle"),
  notifyMessage: document.getElementById("notifyMessage"),
  notifyOk: document.getElementById("notifyOk"),
  notifyCancel: document.getElementById("notifyCancel"),
  editGroupCombo: document.getElementById("editGroupCombo"),
  editGroupList: document.getElementById("editGroupList"),
  editGroupToggle: document.getElementById("editGroupToggle"),
  editTag: document.getElementById("editTag"),
  tableView: document.getElementById("tableView"),
  tilesView: document.getElementById("tilesView"),
  hostsBody: document.getElementById("hostsBody"),
  hostsPane: document.getElementById("hostsPane"),
  splitter: document.getElementById("splitter"),
  detailChart: document.getElementById("detailChart"),
  detailHostName: document.getElementById("detailHostName"),
  autoReorder: document.getElementById("autoReorder"),
  chartTip: document.getElementById("chartTip"),
  chartCrosshair: document.getElementById("chartCrosshair"),
  statLast: document.getElementById("statLast"),
  statMin: document.getElementById("statMin"),
  statAvg: document.getElementById("statAvg"),
  statMax: document.getElementById("statMax"),
  statLoss: document.getElementById("statLoss"),
  statPts: document.getElementById("statPts"),
};

const rowActionSvg = {
  edit: `<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M11.7 1.3a1.5 1.5 0 0 1 2.1 2.1l-.4.4-2.1-2.1.4-.4ZM2 11.3 9.8 3.5l2.1 2.1L4.1 13.4H2v-2.1Z"/></svg>`,
  del: `<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M6 2h4l.5 1H14v1.5H2V3h3.5L6 2Zm1 4.5h1.5V13H7V6.5Zm3 0H11.5V13H10V6.5ZM4.5 6.5H6V13H4.5V6.5Z"/></svg>`,
};

function invoke(cmd, args) {
  const api = window.__TAURI__?.core?.invoke;
  if (!api) return Promise.reject(new Error("Tauri API unavailable"));
  return api(cmd, args);
}

function cssVar(name, fallback = "") {
  const v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  return v || fallback;
}

function systemTheme() {
  return window.matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

function resolveTheme(pref) {
  if (pref === "light" || pref === "dark") return pref;
  return systemTheme();
}

function redrawChartsForTheme() {
  document.querySelectorAll("canvas").forEach((canvas) => {
    canvas._chartFp = null;
  });
  if (state.layout === "tiles") renderTiles();
  else renderDetailChart();
}

function syncAccentColors() {
  accentColor.ok = cssVar("--ok", "#4ade80");
  accentColor.warn = cssVar("--warn", "#fbbf24");
  accentColor.crit = cssVar("--crit", "#ff4500");
  accentColor.off = cssVar("--off", "#c084fc");
  accentColor.unknown = cssVar("--disabled-text", "#64748b");
}

async function applyTheme(pref, { persistLocal = true, syncWindow = true } = {}) {
  const next = pref === "light" || pref === "system" ? pref : "dark";
  state.uiTheme = next;
  if (persistLocal) {
    try {
      localStorage.setItem("hummingbird.uiTheme", next);
    } catch (_) {}
  }
  const resolved = resolveTheme(next);
  document.documentElement.setAttribute("data-theme", resolved);
  syncAccentColors();
  if (syncWindow) {
    try {
      await appWindow()?.setTheme?.(resolved);
    } catch (_) {}
  }
  redrawChartsForTheme();
}

async function toggleThemeQuick() {
  const resolved = resolveTheme(state.uiTheme);
  const next = resolved === "light" ? "dark" : "light";
  await applyTheme(next);
  try {
    await invoke("set_ui_theme", { uiTheme: next });
  } catch (_) {}
}

function appWindow() {
  return window.__TAURI__?.window?.getCurrentWindow?.() ?? null;
}

async function syncMaximizeIcon() {
  const win = appWindow();
  if (!win) return;
  try {
    const maximized = await win.isMaximized();
    document.getElementById("winMaxIcon").classList.toggle("hidden", maximized);
    document.getElementById("winRestoreIcon").classList.toggle("hidden", !maximized);
    document.getElementById("winMax").title = maximized ? "Restore" : "Maximize";
  } catch (_) {}
}

function wireWindowChrome() {
  const win = appWindow();
  if (!win) return;
  document.getElementById("winMin").addEventListener("click", () => win.minimize());
  document.getElementById("winMax").addEventListener("click", async () => {
    await win.toggleMaximize();
    await syncMaximizeIcon();
  });
  document.getElementById("winClose").addEventListener("click", () => win.close());
  document.querySelector(".titlebar-drag")?.addEventListener("dblclick", async () => {
    await win.toggleMaximize();
    await syncMaximizeIcon();
  });
  win.onResized?.(() => syncMaximizeIcon());
  syncMaximizeIcon();
}

function currentGroup() {
  return els.group.value || "All groups";
}

function filteredTiles() {
  // Server already filters by group in get_dashboard.
  return state.tiles;
}

function pageCount() {
  return Math.max(1, Math.ceil(filteredTiles().length / Math.max(1, state.tilesPerPage)));
}

function visibleTiles() {
  const all = sortHostRows(filteredTiles().slice());
  const pages = pageCount();
  if (state.pageIndex >= pages) state.pageIndex = pages - 1;
  if (state.pageIndex < 0) state.pageIndex = 0;
  const start = state.pageIndex * state.tilesPerPage;
  return all.slice(start, start + state.tilesPerPage);
}

function updatePager() {
  const pages = pageCount();
  els.pageText.textContent = `Page ${state.pageIndex + 1} / ${pages}`;
  els.prevPage.disabled = state.pageIndex <= 0;
  els.nextPage.disabled = state.pageIndex >= pages - 1;
}

function estimateCapacity() {
  if (state.layout !== "tiles" || !els.grid) return;
  const rect = els.grid.getBoundingClientRect();
  if (rect.width < 40 || rect.height < 40) return;
  const cols = Math.max(1, Math.floor(rect.width / 280));
  const rows = Math.max(1, Math.floor(rect.height / 180));
  state.tilesPerPage = Math.max(1, cols * rows);
}

function formatMs(ms) {
  return ms == null || Number.isNaN(ms) ? "—" : `${Number(ms).toFixed(ms < 10 ? 1 : 0)}ms`;
}

function tableStatusLabel(accent, status, enabled = true) {
  if (enabled === false) return "Disabled";
  switch (accent) {
    case "ok":
      return "Ok";
    case "warn":
      return "Warning";
    case "crit":
      return "Critical";
    case "off":
      return "Offline";
    default:
      return status || "Unknown";
  }
}

function statusRank(accent) {
  switch (accent) {
    case "off":
      return 0;
    case "crit":
      return 1;
    case "warn":
      return 2;
    case "unknown":
      return 3;
    default:
      return 4;
  }
}

/** Disabled hosts always sort after enabled ones. */
function enabledRank(row) {
  return row.enabled === false ? 1 : 0;
}

function sortValue(row, key) {
  switch (key) {
    case "name":
      return String(row.name || "").toLowerCase();
    case "address":
      return String(row.address || "").toLowerCase();
    case "status":
      return statusRank(row.accent);
    case "last":
      return row.lastMs == null ? Number.POSITIVE_INFINITY : Number(row.lastMs);
    case "min":
      return row.minMs == null ? Number.POSITIVE_INFINITY : Number(row.minMs);
    case "max":
      return row.maxMs == null ? Number.POSITIVE_INFINITY : Number(row.maxMs);
    case "avg":
      return row.avgMs == null ? Number.POSITIVE_INFINITY : Number(row.avgMs);
    case "loss":
      return Number(row.lossPercent || 0);
    default:
      return String(row.name || "").toLowerCase();
  }
}

function compareRows(a, b, key, dir) {
  const av = sortValue(a, key);
  const bv = sortValue(b, key);
  let cmp = 0;
  if (typeof av === "number" && typeof bv === "number") {
    cmp = av - bv;
  } else {
    cmp = String(av).localeCompare(String(bv), undefined, { numeric: true });
  }
  if (cmp === 0 && key !== "name") {
    cmp = String(a.name || "").localeCompare(String(b.name || ""), undefined, {
      numeric: true,
    });
  }
  return cmp * dir;
}

function sortHostRows(rows) {
  if (els.autoReorder?.checked) {
    rows.sort((a, b) => {
      const e = enabledRank(a) - enabledRank(b);
      if (e !== 0) return e;
      const r = statusRank(a.accent) - statusRank(b.accent);
      if (r !== 0) return r;
      return String(a.name || "").localeCompare(String(b.name || ""), undefined, {
        numeric: true,
      });
    });
  } else {
    rows.sort((a, b) => {
      const e = enabledRank(a) - enabledRank(b);
      if (e !== 0) return e;
      return compareRows(a, b, state.sortKey, state.sortDir);
    });
  }
  return rows;
}

function tableRows() {
  return sortHostRows(filteredTiles().slice());
}

function syncSortHeaders() {
  const auto = !!els.autoReorder?.checked;
  document.querySelectorAll(".hosts-table thead th[data-sort]").forEach((th) => {
    th.classList.toggle("sortable", !auto);
    th.classList.toggle("sorted", !auto && th.dataset.sort === state.sortKey);
    th.classList.toggle("asc", !auto && th.dataset.sort === state.sortKey && state.sortDir > 0);
    th.classList.toggle("desc", !auto && th.dataset.sort === state.sortKey && state.sortDir < 0);
    if (auto) {
      th.removeAttribute("aria-sort");
      th.title = "Turn off Status order to sort by column";
    } else {
      th.title = `Sort by ${th.textContent}`;
      if (th.dataset.sort === state.sortKey) {
        th.setAttribute("aria-sort", state.sortDir > 0 ? "ascending" : "descending");
      } else {
        th.removeAttribute("aria-sort");
      }
    }
  });
}

function setSortKey(key) {
  if (els.autoReorder?.checked) return;
  if (state.sortKey === key) {
    state.sortDir *= -1;
  } else {
    state.sortKey = key;
    state.sortDir = 1;
  }
  renderTable();
}

function ensureSelection() {
  const rows = filteredTiles();
  if (!rows.length) {
    state.selectedId = null;
    return;
  }
  if (!rows.some((t) => t.id === state.selectedId)) {
    state.selectedId = rows[0].id;
  }
}

function applyLayout() {
  state.layout = els.layout.value === "tiles" ? "tiles" : "table";
  els.tableView.classList.toggle("hidden", state.layout !== "table");
  els.tilesView.classList.toggle("hidden", state.layout !== "tiles");
  els.pager.classList.toggle("hidden", state.layout !== "tiles");
  // Switching away from tiles: drop per-host spark payloads immediately.
  if (state.layout === "table") {
    state.tiles = state.tiles.map((t) =>
      t.id === state.selectedId || !t.points?.length ? t : { ...t, points: [] }
    );
  }
  renderDashboard();
}

function renderDashboard() {
  ensureSelection();
  if (state.layout === "tiles") {
    estimateCapacity();
    renderTiles();
  } else {
    renderTable();
  }
}

function updateDetailStats(host) {
  if (!host) {
    els.statLast.textContent = "—";
    els.statMin.textContent = "—";
    els.statAvg.textContent = "—";
    els.statMax.textContent = "—";
    els.statLoss.textContent = "—";
    els.statPts.textContent = "0";
    return;
  }
  els.statLast.textContent = formatMs(host.lastMs);
  els.statMin.textContent = formatMs(host.minMs);
  els.statAvg.textContent = formatMs(host.avgMs);
  els.statMax.textContent = formatMs(host.maxMs);
  els.statLoss.textContent = `${Number(host.lossPercent || 0).toFixed(1)}%`;
  els.statPts.textContent = String((host.points || []).length);
}

/** Shift frozen sample ages left with wall clock so the timeline keeps moving between refreshes. */
function livePoints(points) {
  if (!points?.length || !state.seriesAtMs) return points || [];
  const drift = (Date.now() - state.seriesAtMs) / 1000;
  if (drift < 0.04) return points;
  const out = [];
  for (const p of points) {
    const x = p[0] - drift;
    if (x >= -0.5) out.push([x, p[1], p[2]]);
  }
  return out;
}

function renderDetailChart(force = false) {
  const host = state.tiles.find((t) => t.id === state.selectedId);
  if (!host) {
    setTextIfChanged(els.detailHostName, "Select a host");
    updateDetailStats(null);
    state.chartHit = null;
    hideChartTip();
    state.chartHit = drawChart(els.detailChart, [], {
      accent: "unknown",
      timeoutMs: 1000,
      detailed: true,
      force,
    });
    return;
  }
  setTextIfChanged(els.detailHostName, `${host.name} · ${host.address}`);
  updateDetailStats(host);
  state.chartHit = drawChart(els.detailChart, livePoints(host.points), {
    accent: host.accent,
    timeoutMs: host.timeoutMs,
    detailed: true,
    force,
  });
}

/** Redraw visible charts with live time drift (no backend fetch). */
function tickLiveCharts() {
  if (document.visibilityState === "hidden") return;
  if (isBlockingModalOpen()) return;
  if (state.layout === "table") {
    renderDetailChart(true);
    return;
  }
  for (const el of els.grid.querySelectorAll(".tile")) {
    const id = Number(el.dataset.id);
    const t = state.tiles.find((x) => x.id === id);
    const canvas = el.querySelector("canvas");
    if (!t || !canvas) continue;
    canvas._chartHit = drawSpark(
      canvas,
      livePoints(t.points),
      t.accent,
      t.timeoutMs,
      true
    );
  }
}

function setTextIfChanged(el, value) {
  const next = value == null ? "" : String(value);
  if (el.textContent !== next) el.textContent = next;
}

function setClassIfChanged(el, value) {
  if (el.className !== value) el.className = value;
}

function renderTable() {
  syncSortHeaders();
  const rows = tableRows();
  const existing = new Map(
    [...els.hostsBody.querySelectorAll("tr")].map((el) => [el.dataset.id, el])
  );
  const keep = new Set();
  const ordered = [];

  for (const t of rows) {
    const id = String(t.id);
    keep.add(id);
    let el = existing.get(id);
    if (!el) {
      el = document.createElement("tr");
      el.dataset.id = id;
      el.innerHTML = `
        <td class="name"></td>
        <td class="addr"></td>
        <td><span class="st"></span></td>
        <td class="last"></td>
        <td class="min"></td>
        <td class="max"></td>
        <td class="avg"></td>
        <td class="loss">
          <span class="loss-text"></span>
          <div class="row-actions">
            <button type="button" class="row-action" data-action="edit" title="Edit host" aria-label="Edit host">${rowActionSvg.edit}</button>
            <button type="button" class="row-action row-action-danger" data-action="delete" title="Delete host" aria-label="Delete host">${rowActionSvg.del}</button>
          </div>
        </td>`;
      el.addEventListener("click", (e) => {
        if (e.target.closest(".row-action")) return;
        selectHost(Number(el.dataset.id));
      });
      el.querySelector('[data-action="edit"]').addEventListener("click", (e) => {
        e.stopPropagation();
        openEdit(Number(el.dataset.id));
      });
      el.querySelector('[data-action="delete"]').addEventListener("click", (e) => {
        e.stopPropagation();
        const label =
          el.querySelector(".name")?.textContent ||
          el.querySelector(".addr")?.textContent ||
          "this host";
        deleteHost(Number(el.dataset.id), label);
      });
    }

    ordered.push(el);

    const selected = state.selectedId === t.id;
    const disabled = t.enabled === false;
    setClassIfChanged(
      el,
      `accent-${t.accent || "unknown"}${selected ? " selected" : ""}${
        disabled ? " disabled" : ""
      }`
    );
    setTextIfChanged(el.querySelector(".name"), t.name);
    setTextIfChanged(el.querySelector(".addr"), t.address);
    const st = el.querySelector(".st");
    setClassIfChanged(st, `st ${disabled ? "disabled" : t.accent || "unknown"}`);
    setTextIfChanged(st, tableStatusLabel(t.accent, t.status, t.enabled));
    setTextIfChanged(el.querySelector(".last"), formatMs(t.lastMs));
    setTextIfChanged(el.querySelector(".min"), formatMs(t.minMs));
    setTextIfChanged(el.querySelector(".max"), formatMs(t.maxMs));
    setTextIfChanged(el.querySelector(".avg"), formatMs(t.avgMs));
    setTextIfChanged(
      el.querySelector(".loss-text"),
      `${Number(t.lossPercent || 0).toFixed(1)}%`
    );
  }

  // Only touch DOM order when sort/auto-reorder actually changed it.
  // Re-appending every heartbeat remounts rows and flickers hover/selection.
  const current = [...els.hostsBody.children];
  const orderChanged =
    current.length !== ordered.length ||
    ordered.some((el, i) => current[i] !== el);
  if (orderChanged) {
    const frag = document.createDocumentFragment();
    for (const el of ordered) frag.appendChild(el);
    els.hostsBody.appendChild(frag);
  }

  for (const [id, el] of existing) {
    if (!keep.has(id)) el.remove();
  }
  // Detach hover hit payloads for removed rows (detail chart is separate).
  renderDetailChart();
}

function wireSplitter() {
  let dragging = false;
  let raf = 0;
  els.splitter.addEventListener("pointerdown", (e) => {
    dragging = true;
    els.splitter.setPointerCapture(e.pointerId);
    e.preventDefault();
  });
  els.splitter.addEventListener("pointermove", (e) => {
    if (!dragging) return;
    const split = els.tableView.getBoundingClientRect();
    const next = e.clientX - split.left;
    const min = 280;
    const max = split.width - 286;
    if (max <= min) return;
    els.hostsPane.style.width = `${Math.min(max, Math.max(min, next))}px`;
    if (raf) return;
    raf = requestAnimationFrame(() => {
      raf = 0;
      renderDetailChart(true);
    });
  });
  const stop = () => {
    dragging = false;
    if (raf) {
      cancelAnimationFrame(raf);
      raf = 0;
    }
    renderDetailChart(true);
  };
  els.splitter.addEventListener("pointerup", stop);
  els.splitter.addEventListener("pointercancel", stop);
}

function selectHost(id) {
  if (state.selectedId === id) return;
  state.selectedId = id;
  if (state.layout === "table") {
    for (const tr of els.hostsBody.querySelectorAll("tr")) {
      tr.classList.toggle("selected", Number(tr.dataset.id) === id);
    }
    // Table polls without all-host points — fetch series for the new selection.
    const existing = state.tiles.find((t) => t.id === id);
    if (existing?.points?.length) {
      renderDetailChart(true);
    } else {
      refresh({ force: true });
    }
  } else {
    for (const el of els.grid.querySelectorAll(".tile")) {
      el.classList.toggle("selected", Number(el.dataset.id) === id);
    }
  }
}

function ageLabel(age) {
  if (age <= 0.5) return "0s";
  if (age < 60) return `${Math.round(age)}s`;
  if (age < 3600) return `${(age / 60).toFixed(age < 600 ? 0 : 1)}m`;
  if (age < 86400) return `${(age / 3600).toFixed(1)}h`;
  if (age < 86400 * 45) return `${(age / 86400).toFixed(age < 86400 * 10 ? 1 : 0)}d`;
  if (age < 86400 * 365) return `${(age / (86400 * 30)).toFixed(1)}mo`;
  return `${(age / (86400 * 365)).toFixed(1)}y`;
}

// Time-axis steps (seconds) that give round labels: 30s, 1m, 2m, 5m, 15m, 1h, 6h, 1d, 7d, 1mo ...
const TIME_STEPS = [
  5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200,
  86400, 172800, 604800, 1209600, 2592000, 5184000, 7776000, 15552000,
];

function timeStep(span, targetTicks) {
  const raw = span / Math.max(1, targetTicks);
  return TIME_STEPS.find((s) => s >= raw) ?? TIME_STEPS[TIME_STEPS.length - 1];
}

// Exact label for an axis tick (a multiple of a TIME_STEPS value), so no two ticks read the same.
function axisAgeLabel(age) {
  const s = Math.round(age);
  if (s === 0) return "0s";
  if (s % 86400 === 0) {
    const d = s / 86400;
    return d % 30 === 0 ? `${d / 30}mo` : `${d}d`;
  }
  if (s % 3600 === 0) return `${s / 3600}h`;
  if (s > 3600 && s % 60 === 0) return `${Math.floor(s / 3600)}h${(s % 3600) / 60}m`;
  if (s % 60 === 0) return `${s / 60}m`;
  if (s > 60) return `${Math.floor(s / 60)}m${s % 60}s`;
  return `${s}s`;
}

function niceStep(span, targetTicks) {
  const raw = span / Math.max(1, targetTicks);
  const pow = Math.pow(10, Math.floor(Math.log10(Math.max(raw, 1e-6))));
  const n = raw / pow;
  const step = n <= 1 ? 1 : n <= 2 ? 2 : n <= 5 ? 5 : 10;
  return step * pow;
}

function pointOk(p) {
  return p.length < 3 || p[2] >= 0.5;
}

function colorForLatency(ms, thresholds) {
  if (ms <= thresholds.ok) return accentColor.ok;
  if (ms <= thresholds.warn) return accentColor.warn;
  if (ms <= thresholds.crit) return accentColor.crit;
  return accentColor.off;
}

function statusForPoint(p, thresholds = state.thresholds) {
  if (!pointOk(p)) {
    return { key: "off", label: "Offline", color: accentColor.off };
  }
  const ms = Number(p[1]);
  const ok = Math.max(1, thresholds.ok || 50);
  const warn = Math.max(ok, thresholds.warn || 100);
  const crit = Math.max(warn, thresholds.crit || 250);
  if (ms <= ok) return { key: "ok", label: "OK", color: accentColor.ok };
  if (ms <= warn) return { key: "warn", label: "Warn", color: accentColor.warn };
  if (ms <= crit) return { key: "crit", label: "Crit", color: accentColor.crit };
  return { key: "off", label: "Offline", color: accentColor.off };
}

const statusTipIcons = {
  ok: `<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="7" fill="currentColor" opacity="0.22"/><path fill="currentColor" d="M11.2 5.4 7.1 9.7 4.9 7.5l-.9.9 3.1 3.1 5.1-5.3-.9-.8Z"/></svg>`,
  warn: `<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8.9 2.2a1 1 0 0 0-1.8 0L1.3 12.3A1 1 0 0 0 2.2 13.8h11.6a1 1 0 0 0 .9-1.5L8.9 2.2ZM7.4 6.2h1.2v3.4H7.4V6.2Zm0 4.5h1.2V12H7.4v-1.3Z"/></svg>`,
  crit: `<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="7" fill="currentColor" opacity="0.22"/><path fill="currentColor" d="M7.25 4.2h1.5l-.2 5.2h-1.1l-.2-5.2Zm0 6.3h1.5V12h-1.5v-1.5Z"/></svg>`,
  off: `<svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="8" cy="8" r="7" fill="currentColor" opacity="0.22"/><path fill="currentColor" d="M5.2 5.2l5.6 5.6-.9.9-5.6-5.6.9-.9Zm5.6 0 .9.9-5.6 5.6-.9-.9 5.6-5.6Z"/></svg>`,
};

function hideChartOverlay(wrap) {
  if (!wrap) {
    document.querySelectorAll(".chart-crosshair, .chart-tip").forEach((el) => {
      el.classList.add("hidden");
    });
    return;
  }
  wrap.querySelector(".chart-crosshair")?.classList.add("hidden");
  wrap.querySelector(".chart-tip")?.classList.add("hidden");
}

function hideChartTip() {
  hideChartOverlay(els.detailChart?.parentElement);
}

function showChartCrosshair(wrap, hit, xPx, yPx) {
  const ch = wrap?.querySelector(".chart-crosshair");
  if (!ch || !hit) return;
  const v = ch.querySelector(".crosshair-v");
  const h = ch.querySelector(".crosshair-h");
  const dot = ch.querySelector(".crosshair-dot");
  const left = hit.padL;
  const top = hit.padT;
  const right = hit.padL + hit.plotW;
  const bottom = hit.padT + hit.plotH;
  const cx = Math.min(right, Math.max(left, xPx));
  const cy = Math.min(bottom, Math.max(top, yPx));

  v.style.left = `${cx}px`;
  v.style.top = `${top}px`;
  v.style.height = `${hit.plotH}px`;

  h.style.top = `${cy}px`;
  h.style.left = `${left}px`;
  h.style.width = `${hit.plotW}px`;

  dot.style.left = `${cx}px`;
  dot.style.top = `${cy}px`;
  ch.classList.remove("hidden");
}

function chartOverlayHtml() {
  return `
    <div class="chart-crosshair hidden" aria-hidden="true">
      <div class="crosshair-v"></div>
      <div class="crosshair-h"></div>
      <div class="crosshair-dot"></div>
    </div>
    <div class="chart-tip hidden"></div>`;
}

function wireChartHover(wrap, getHit) {
  if (!wrap || wrap.dataset.chartHoverWired === "1") return;
  wrap.dataset.chartHoverWired = "1";
  const canvas = wrap.querySelector("canvas");
  const tip = wrap.querySelector(".chart-tip");
  if (!canvas || !tip) return;

  const onMove = (e) => {
    const hit = typeof getHit === "function" ? getHit() : null;
    if (!hit) {
      hideChartOverlay(wrap);
      return;
    }
    const rect = canvas.getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const my = e.clientY - rect.top;
    if (
      mx < hit.padL ||
      mx > hit.padL + hit.plotW ||
      my < hit.padT ||
      my > hit.padT + hit.plotH
    ) {
      hideChartOverlay(wrap);
      return;
    }

    let crossX = mx;
    let crossY = my;

    if (hit.points?.length) {
      const xVal = ((mx - hit.padL) / hit.plotW) * hit.xMax;
      let best = null;
      let bestDist = Infinity;
      for (const p of hit.points) {
        const d = Math.abs(p[0] - xVal);
        if (d < bestDist) {
          bestDist = d;
          best = p;
        }
      }
      const pxTol = (18 / hit.plotW) * hit.xMax;
      if (best && bestDist <= pxTol) {
        const ok = pointOk(best);
        const status = statusForPoint(best, state.thresholds);
        crossX = hit.padL + (best[0] / hit.xMax) * hit.plotW;
        crossY = ok
          ? hit.padT + hit.plotH - (Math.min(best[1], hit.yMax) / hit.yMax) * hit.plotH
          : hit.padT + hit.plotH - 9;
        const msText = ok ? formatMs(best[1]) : "timeout / offline";
        const age = ageLabel(hit.xMax - best[0]);
        const icon = statusTipIcons[status.key] || statusTipIcons.off;
        tip.className = `chart-tip tip-${status.key}`;
        tip.innerHTML = `
          <div class="tip-status">
            <span class="tip-icon" style="color:${status.color}">${icon}</span>
            <span class="tip-label">${status.label}</span>
          </div>
          <div class="tip-ms">${msText}</div>
          <div class="tip-age">${age} ago</div>`;
        tip.classList.remove("hidden");
        tip.style.left = `${Math.min(rect.width - 8, Math.max(8, crossX))}px`;
        tip.style.top = `${crossY}px`;
        const dot = wrap.querySelector(".crosshair-dot");
        if (dot) dot.style.background = status.color;
      } else {
        tip.classList.add("hidden");
      }
    } else {
      tip.classList.add("hidden");
    }

    showChartCrosshair(wrap, hit, crossX, crossY);
  };

  wrap.addEventListener("pointermove", onMove);
  wrap.addEventListener("pointerleave", () => hideChartOverlay(wrap));
}

/** Nudge the oldest sample to x=0 only when it already sits near the left edge.
 * Extending across a large empty gap (e.g. 1h of data on a 7d range) invents a
 * flat "history" and makes real samples look like a thin strip of columns. */
function pinSeriesToTimeline(pts, xMax) {
  if (!pts.length) return pts;
  const out = pts.map((p) => [p[0], p[1], p[2]]);
  const first = out[0];
  const nearLeft = first[0] <= Math.max(1, xMax * 0.02);
  if (nearLeft) {
    if (first[0] > 0) out.unshift([0, first[1], first[2]]);
    else out[0][0] = 0;
  }
  return out;
}

function chartFingerprint(points, opts, thresholds, cssW, cssH, dpr) {
  const first = points.length ? points[0] : null;
  const last = points.length ? points[points.length - 1] : null;
  // Include oldest + newest so a sliding window still invalidates when the live edge moves.
  return [
    points.length,
    first ? `${first[0]}:${first[1]}:${first[2]}` : "",
    last ? `${last[0]}:${last[1]}:${last[2]}` : "",
    opts.accent || "",
    opts.timeoutMs || 0,
    thresholds.ok,
    thresholds.warn,
    thresholds.crit,
    els.range.value,
    document.documentElement.getAttribute("data-theme") || "dark",
    cssW,
    cssH,
    dpr,
  ].join("|");
}

function drawChart(canvas, points, opts = {}) {
  const detailed = !!opts.detailed;
  const force = !!opts.force;
  const accent = opts.accent || "unknown";
  const timeoutMs = opts.timeoutMs || 1000;
  const thresholds = state.thresholds;
  const okMax = Math.max(1, thresholds.ok || 50);
  const warnMax = Math.max(okMax, thresholds.warn || 100);
  const critMax = Math.max(warnMax, thresholds.crit || 250);

  const dpr = window.devicePixelRatio || 1;
  const cssW = canvas.clientWidth || 280;
  const cssH = canvas.clientHeight || (detailed ? 280 : 100);
  const fp = chartFingerprint(points, opts, thresholds, cssW, cssH, dpr);
  if (!force && canvas._chartFp === fp && canvas._chartHit) {
    return canvas._chartHit;
  }
  canvas._chartFp = fp;

  const needW = Math.floor(cssW * dpr);
  const needH = Math.floor(cssH * dpr);
  if (canvas.width !== needW || canvas.height !== needH) {
    canvas.width = needW;
    canvas.height = needH;
  }
  const ctx = canvas.getContext("2d");
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);

  const padL = detailed ? 26 : 24;
  const padR = detailed ? 2 : 2;
  const padT = detailed ? 3 : 2;
  const padB = detailed ? 14 : 12;
  const plotW = Math.max(1, cssW - padL - padR);
  const plotH = Math.max(1, cssH - padT - padB);

  // Fixed window: left = range ago, right = now. Do not expand from sparse samples.
  const xMax = Math.max(1, Number(els.range.value) * 60);

  let dataMax = 0;
  let successCount = 0;
  for (const p of points) {
    if (pointOk(p)) {
      dataMax = Math.max(dataMax, p[1] || 0);
      successCount += 1;
    }
  }
  // Prefer latency scale so low RTT is readable; timeouts use bands/markers instead.
  let yMax = Math.max(critMax, dataMax, 20);
  if (successCount === 0 && points.length) {
    yMax = Math.max(critMax, timeoutMs, 20);
  }
  yMax *= 1.12;

  const xOf = (x) => padL + (x / xMax) * plotW;
  const yOf = (y) => padT + plotH - (Math.min(y, yMax) / yMax) * plotH;

  // Threshold bands
  const bands = [
    { y0: 0, y1: okMax, fill: "rgba(50, 205, 50, 0.10)" },
    { y0: okMax, y1: warnMax, fill: "rgba(255, 165, 0, 0.10)" },
    { y0: warnMax, y1: Math.min(critMax, yMax), fill: "rgba(255, 69, 0, 0.10)" },
  ];
  for (const b of bands) {
    if (b.y0 >= yMax) continue;
    const top = yOf(Math.min(b.y1, yMax));
    const bot = yOf(b.y0);
    ctx.fillStyle = b.fill;
    ctx.fillRect(padL, top, plotW, Math.max(1, bot - top));
  }

  // Timeout / RTO: thin baseline ribbon for outage stretches (no full-height bars).
  const failXs = points.filter((p) => !pointOk(p)).map((p) => p[0]);
  if (failXs.length) {
    const half = Math.max(0.35, Math.min(xMax / 140, 6));
    const merge = half * 2.2;
    const ordered = failXs.slice().sort((a, b) => a - b);
    let a = ordered[0] - half;
    let b = ordered[0] + half;
    const ribbonH = detailed ? 4 : 3;
    const paintRibbon = (x0, x1) => {
      const left = xOf(Math.max(0, x0));
      const right = xOf(Math.min(xMax, x1));
      ctx.fillStyle = "rgba(192, 132, 252, 0.35)";
      ctx.fillRect(left, padT + plotH - ribbonH, Math.max(1, right - left), ribbonH);
    };
    for (let i = 1; i < ordered.length; i++) {
      const x = ordered[i];
      if (x - b <= merge) {
        b = x + half;
      } else {
        paintRibbon(a, b);
        a = x - half;
        b = x + half;
      }
    }
    paintRibbon(a, b);
  }

  const gridColor = cssVar("--chart-grid", "rgba(100,116,139,0.22)");
  const gridSoft = cssVar("--chart-grid-soft", "rgba(100,116,139,0.12)");
  const labelColor = cssVar("--chart-label", "rgba(226,232,240,0.7)");
  const areaFill = cssVar("--chart-fill", "rgba(56, 189, 248, 0.08)");

  // Grid + axis labels
  const yTicks = detailed ? 5 : 3;
  const yStep = niceStep(yMax, yTicks);
  ctx.font = `${detailed ? 10 : 9}px Segoe UI, system-ui, sans-serif`;
  for (let v = 0; v <= yMax + yStep * 0.01; v += yStep) {
    const y = yOf(v);
    ctx.strokeStyle = gridColor;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + plotW, y);
    ctx.stroke();
    ctx.fillStyle = labelColor;
    ctx.textAlign = "right";
    ctx.textBaseline = "middle";
    ctx.fillText(String(Math.round(v)), padL - 5, y);
  }

  // Threshold guide lines
  for (const [val, color] of [
    [okMax, accentColor.ok],
    [warnMax, accentColor.warn],
    [critMax, accentColor.crit],
  ]) {
    if (val <= 0 || val >= yMax) continue;
    const y = yOf(val);
    ctx.strokeStyle = color;
    ctx.globalAlpha = 0.45;
    ctx.setLineDash([4, 3]);
    ctx.beginPath();
    ctx.moveTo(padL, y);
    ctx.lineTo(padL + plotW, y);
    ctx.stroke();
    ctx.setLineDash([]);
    ctx.globalAlpha = 1;
  }

  const xTickCount = detailed ? 6 : 3;
  // Ticks count back from "now" (the right edge) in whole time steps, so labels are round and distinct.
  const xStep = timeStep(xMax, xTickCount);
  ctx.textAlign = "center";
  ctx.textBaseline = "top";
  ctx.fillStyle = labelColor;
  for (let age = 0; age <= xMax + xStep * 0.01; age += xStep) {
    const v = xMax - age;
    const x = xOf(v);
    if (detailed) {
      ctx.strokeStyle = gridSoft;
      ctx.beginPath();
      ctx.moveTo(x, padT);
      ctx.lineTo(x, padT + plotH);
      ctx.stroke();
    }
    ctx.fillText(axisAgeLabel(age), x, padT + plotH + 4);
  }

  const successPts = points.filter(pointOk);
  // Pin series to both timeline ends so the live edge is "now" and the fill spans the window.
  const drawPts = pinSeriesToTimeline(successPts, xMax);
  const bridge = detailed && xMax <= 15 * 60 && drawPts.length >= 2;

  // Area under latency
  if (drawPts.length >= 2) {
    ctx.beginPath();
    drawPts.forEach((p, i) => {
      const x = xOf(p[0]);
      const y = yOf(p[1]);
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    const last = drawPts[drawPts.length - 1];
    const first = drawPts[0];
    ctx.lineTo(xOf(last[0]), padT + plotH);
    ctx.lineTo(xOf(first[0]), padT + plotH);
    ctx.closePath();
    ctx.fillStyle = areaFill;
    ctx.fill();
  }

  // Latency polyline — color-bridged for short windows, solid status color otherwise
  if (drawPts.length >= 2) {
    if (bridge) {
      for (let i = 1; i < drawPts.length; i++) {
        const a = drawPts[i - 1];
        const b = drawPts[i];
        ctx.strokeStyle = colorForLatency(b[1], {
          ok: okMax,
          warn: warnMax,
          crit: critMax,
        });
        ctx.lineWidth = detailed ? 1.15 : 1.0;
        ctx.beginPath();
        ctx.moveTo(xOf(a[0]), yOf(a[1]));
        ctx.lineTo(xOf(b[0]), yOf(b[1]));
        ctx.stroke();
      }
      if (detailed) {
        for (const p of successPts) {
          ctx.fillStyle = colorForLatency(p[1], {
            ok: okMax,
            warn: warnMax,
            crit: critMax,
          });
          ctx.beginPath();
          ctx.arc(xOf(p[0]), yOf(p[1]), 1.15, 0, Math.PI * 2);
          ctx.fill();
        }
      }
    } else {
      ctx.strokeStyle = accentColor[accent] || accentColor.unknown;
      ctx.lineWidth = detailed ? 1.15 : 1.0;
      ctx.beginPath();
      drawPts.forEach((p, i) => {
        const x = xOf(p[0]);
        const y = yOf(p[1]);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      ctx.stroke();
    }
  } else if (drawPts.length === 1) {
    const p = drawPts[0];
    ctx.fillStyle = accentColor[accent] || accentColor.unknown;
    ctx.beginPath();
    ctx.arc(xOf(p[0]), yOf(p[1]), detailed ? 3 : 2.2, 0, Math.PI * 2);
    ctx.fill();
  }

  // Timeout / RTO pins on the timeline (mark when, not latency height).
  for (const p of points) {
    if (pointOk(p)) continue;
    const x = xOf(p[0]);
    const baseY = padT + plotH;
    const pinH = detailed ? 9 : 6;
    const pinR = detailed ? 2.6 : 2;
    ctx.fillStyle = accentColor.off;
    ctx.beginPath();
    ctx.moveTo(x, baseY);
    ctx.lineTo(x - pinR, baseY - pinH + pinR);
    ctx.arc(x, baseY - pinH, pinR, Math.PI, 0, false);
    ctx.lineTo(x + pinR, baseY - pinH + pinR);
    ctx.closePath();
    ctx.fill();
    if (detailed) {
      ctx.fillStyle = "#f8fafc";
      ctx.beginPath();
      ctx.arc(x, baseY - pinH, 1.1, 0, Math.PI * 2);
      ctx.fill();
    }
  }

  if (!points.length) {
    ctx.fillStyle = "rgba(148,163,184,0.75)";
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.font = "12px Segoe UI, system-ui, sans-serif";
    ctx.fillText("No samples in this range", padL + plotW / 2, padT + plotH / 2);
  }

  const hit = {
    padL,
    padT,
    plotW,
    plotH,
    xMax,
    yMax,
    points,
    cssW,
    cssH,
  };
  canvas._chartHit = hit;
  return hit;
}

function drawSpark(canvas, points, accent, timeoutMs, force = false) {
  return drawChart(canvas, points, { accent, timeoutMs, detailed: false, force });
}

function renderTiles() {
  updatePager();
  const tiles = visibleTiles();
  const existing = new Map(
    [...els.grid.querySelectorAll(".tile")].map((el) => [el.dataset.id, el])
  );
  const keep = new Set();

  for (const t of tiles) {
    const id = String(t.id);
    keep.add(id);
    let el = existing.get(id);
    if (!el) {
      el = document.createElement("div");
      el.className = "tile";
      el.dataset.id = id;
      el.innerHTML = `
        <div class="tile-head">
          <div class="tile-meta">
            <div class="name"></div>
            <div class="addr"></div>
          </div>
          <div class="tile-actions">
            <button type="button" class="tile-action" data-action="edit" title="Edit host" aria-label="Edit host">
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path fill="currentColor" d="M11.7 1.3a1.5 1.5 0 0 1 2.1 2.1l-.4.4-2.1-2.1.4-.4ZM2 11.3 9.8 3.5l2.1 2.1L4.1 13.4H2v-2.1Z"/>
              </svg>
            </button>
            <button type="button" class="tile-action tile-action-danger" data-action="delete" title="Delete host" aria-label="Delete host">
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path fill="currentColor" d="M6 2h4l.5 1H14v1.5H2V3h3.5L6 2Zm1 4.5h1.5V13H7V6.5Zm3 0H11.5V13H10V6.5ZM4.5 6.5H6V13H4.5V6.5Z"/>
              </svg>
            </button>
          </div>
        </div>
        <div class="chart">
          <canvas></canvas>
          ${chartOverlayHtml()}
        </div>
        <div class="tile-foot">
          <span class="uptime"></span>
          <span class="status"></span>
        </div>`;
      const chartWrap = el.querySelector(".chart");
      wireChartHover(chartWrap, () => chartWrap.querySelector("canvas")?._chartHit || null);
      el.addEventListener("click", (e) => {
        if (e.target.closest(".tile-action")) return;
        selectHost(Number(el.dataset.id));
      });
      el.querySelector('[data-action="edit"]').addEventListener("click", (e) => {
        e.stopPropagation();
        openEdit(Number(el.dataset.id));
      });
      el.querySelector('[data-action="delete"]').addEventListener("click", (e) => {
        e.stopPropagation();
        const label =
          el.querySelector(".name")?.textContent ||
          el.querySelector(".addr")?.textContent ||
          "this host";
        deleteHost(Number(el.dataset.id), label);
      });
      els.grid.appendChild(el);
    }

    const disabled = t.enabled === false;
    setClassIfChanged(
      el,
      `tile ${t.accent}${state.selectedId === t.id ? " selected" : ""}${
        disabled ? " disabled" : ""
      }`
    );
    setTextIfChanged(el.querySelector(".name"), t.name);
    setTextIfChanged(el.querySelector(".addr"), t.address);
    setTextIfChanged(el.querySelector(".uptime"), t.uptimeText);
    const st = el.querySelector(".status");
    setClassIfChanged(st, `status ${disabled ? "disabled" : t.accent}`);
    setTextIfChanged(st, disabled ? "Disabled" : t.status);
    const canvas = el.querySelector("canvas");
    canvas._chartHit = drawSpark(canvas, livePoints(t.points), t.accent, t.timeoutMs);
  }

  for (const [id, el] of existing) {
    if (!keep.has(id)) {
      const canvas = el.querySelector("canvas");
      if (canvas) {
        canvas._chartHit = null;
        canvas._chartFp = null;
      }
      el.remove();
    }
  }
}

function syncGroups(groups) {
  const current = els.group.value || "All groups";
  const nextFilter = groups.slice();
  const prevFilter = [...els.group.options].map((o) => o.value);
  const filterChanged =
    nextFilter.length !== prevFilter.length ||
    nextFilter.some((g, i) => g !== prevFilter[i]);
  if (filterChanged) {
    els.group.innerHTML = "";
    for (const g of groups) {
      const opt = document.createElement("option");
      opt.value = g;
      opt.textContent = g;
      els.group.appendChild(opt);
    }
  }
  els.group.value = groups.includes(current) ? current : "All groups";

  state.knownGroupNames = groups.filter(
    (x) => x !== "All groups" && x !== "Ungrouped"
  );
}

function isBlockingModalOpen() {
  return (
    !els.editModal.classList.contains("hidden") ||
    !els.settingsModal.classList.contains("hidden") ||
    !els.helpModal.classList.contains("hidden") ||
    !els.aboutModal.classList.contains("hidden") ||
    !els.notifyModal.classList.contains("hidden")
  );
}

let refreshInFlight = false;
let refreshQueued = false;

async function refresh(opts = {}) {
  const force = !!opts.force;
  if (!force && isBlockingModalOpen()) return;
  if (refreshInFlight) {
    refreshQueued = true;
    return;
  }
  refreshInFlight = true;
  try {
    const rangeMinutes = Number(els.range.value) || 5;
    const dash = await invoke("get_dashboard", {
      rangeMinutes,
      groupFilter: currentGroup(),
      selectedHostId: state.selectedId,
      // Table: points only for selected host. Tiles: points for all filtered hosts.
      includeAllPoints: state.layout === "tiles",
    });
    // Drop chart series we don't need so prior tile-view payloads cannot linger in RAM.
    state.tiles = (dash.tiles || []).map((t) => {
      if (
        state.layout === "table" &&
        t.id !== state.selectedId &&
        Array.isArray(t.points) &&
        t.points.length
      ) {
        return { ...t, points: [] };
      }
      return t;
    });
    // Ages in points are relative to server "now" at fetch — scroll from this wall clock.
    state.seriesAtMs = Date.now();
    state.groups = dash.groups || ["All groups"];
    state.thresholds = {
      ok: Number(dash.okMaxMs) || 50,
      warn: Number(dash.warningMaxMs) || 100,
      crit: Number(dash.criticalMaxMs) || 250,
    };
    if (!force && isBlockingModalOpen()) return;
    syncGroups(state.groups);
    renderDashboard();
  } catch (err) {
    console.error("refresh failed", err);
  } finally {
    refreshInFlight = false;
    if (refreshQueued) {
      refreshQueued = false;
      refresh(opts);
    }
  }
}

async function syncProbeScope() {
  try {
    await invoke("set_group_filter", { groupFilter: currentGroup() });
  } catch (_) {}
}

const notifyIcons = {
  info: `<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13ZM7.25 4.5h1.5v1.5h-1.5V4.5Zm0 3h1.5V12h-1.5V7.5Z"/></svg>`,
  warn: `<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8.87 2.4a1 1 0 0 0-1.74 0L1.2 12.2A1 1 0 0 0 2.07 13.7h11.86a1 1 0 0 0 .87-1.5L8.87 2.4ZM7.25 6.2h1.5v3.3h-1.5V6.2Zm0 4.5h1.5V12h-1.5v-1.3Z"/></svg>`,
  danger: `<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13Zm-1.1 3.2h2.2l-.25 5.1H7.15l-.25-5.1ZM7.25 11h1.5v1.5h-1.5V11Z"/></svg>`,
  ok: `<svg viewBox="0 0 16 16" aria-hidden="true"><path fill="currentColor" d="M8 1.5a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13Zm3.05 4.35-3.7 3.9a.75.75 0 0 1-1.08.02L4.9 8.35l1.02-.98 1.28 1.33 3.18-3.35 1.07 1Z"/></svg>`,
};

let notifyResolver = null;

function resolveNotify(result) {
  const resolve = notifyResolver;
  notifyResolver = null;
  if (resolve) resolve(result);
}

function closeNotify(result = false) {
  els.notifyModal.classList.add("hidden");
  resolveNotify(result);
}

function showNotify(title, message, opts = {}) {
  const {
    tone = "warn",
    confirm = false,
    okLabel = "OK",
    cancelLabel = "Cancel",
    danger = false,
  } = opts;

  if (notifyResolver) resolveNotify(false);

  els.notifyTitle.textContent = title || "Notice";
  els.notifyMessage.textContent = message || "";
  els.notifyIcon.innerHTML = notifyIcons[tone] || notifyIcons.info;
  els.notifyCard.className = `modal-card notify-card tone-${tone}`;
  els.notifyOk.textContent = okLabel;
  els.notifyOk.className = danger ? "danger" : "primary";
  els.notifyCancel.textContent = cancelLabel;
  els.notifyCancel.classList.toggle("hidden", !confirm);
  els.notifyModal.classList.remove("hidden");
  els.notifyOk.focus();

  return new Promise((resolve) => {
    notifyResolver = resolve;
  });
}

function showConfirm(title, message, opts = {}) {
  return showNotify(title, message, {
    tone: "danger",
    confirm: true,
    danger: true,
    okLabel: "Delete",
    ...opts,
  });
}

function isDuplicateAddressError(err) {
  const text = String(err || "");
  return /already monitored/i.test(text);
}

function normalizeAddress(value) {
  return String(value || "").trim().toLowerCase();
}

function findDuplicateLocally(address, excludeId = null) {
  const key = normalizeAddress(address);
  if (!key) return null;
  return (
    state.tiles.find(
      (t) =>
        normalizeAddress(t.address) === key &&
        (excludeId == null || t.id !== excludeId)
    ) || null
  );
}

async function onAddHost() {
  const address = els.newHost.value.trim();
  if (!address) return;
  const dup = findDuplicateLocally(address);
  if (dup) {
    showNotify(
      "Duplicate address",
      `“${address}” is already in the list as “${dup.name}”.\nOnly one host per IP/address is allowed.`
    );
    return;
  }
  try {
    await invoke("add_host", { address });
    els.newHost.value = "";
    await refresh();
  } catch (err) {
    if (isDuplicateAddressError(err)) {
      showNotify(
        "Duplicate address",
        String(err).replace(/^Error:\s*/i, "")
      );
      return;
    }
    els.status.textContent = `Add failed: ${err}`;
  }
}

async function openEdit(id) {
  try {
    const host = await invoke("get_host", { id });
    state.editingId = host.id;
    document.getElementById("editName").value = host.displayName || "";
    document.getElementById("editAddress").value = host.address || "";
    document.getElementById("editTag").value = host.tag || "";
    document.getElementById("editInterval").value = host.intervalMs;
    document.getElementById("editTimeout").value = host.timeoutMs;
    document.getElementById("editEnabled").checked = !!host.enabled;
    els.editModal.classList.remove("hidden");
  } catch (err) {
    els.status.textContent = `Edit failed: ${err}`;
  }
}

function closeEdit() {
  state.editingId = null;
  hideGroupCombo();
  els.editModal.classList.add("hidden");
}

function groupSuggestions(query = "") {
  const q = String(query || "").trim().toLowerCase();
  const all = state.knownGroupNames || [];
  if (!q) return all.slice();
  return all.filter((g) => g.toLowerCase().includes(q));
}

function hideGroupCombo() {
  els.editGroupList?.classList.add("hidden");
}

function showGroupCombo() {
  if (!els.editGroupList || !els.editTag) return;
  const items = groupSuggestions(els.editTag.value);
  els.editGroupList.innerHTML = "";
  if (!items.length) {
    const empty = document.createElement("li");
    empty.className = "combo-empty";
    empty.textContent = state.knownGroupNames.length
      ? "No matching groups"
      : "Type a new group name";
    els.editGroupList.appendChild(empty);
  } else {
    for (const g of items) {
      const li = document.createElement("li");
      li.setAttribute("role", "option");
      li.textContent = g;
      li.addEventListener("mousedown", (e) => {
        e.preventDefault();
        els.editTag.value = g;
        hideGroupCombo();
        els.editTag.focus();
      });
      els.editGroupList.appendChild(li);
    }
  }
  els.editGroupList.classList.remove("hidden");
}

function wireGroupCombo() {
  if (!els.editTag || !els.editGroupToggle || !els.editGroupList) return;
  els.editTag.addEventListener("focus", showGroupCombo);
  els.editTag.addEventListener("input", showGroupCombo);
  els.editTag.addEventListener("keydown", (e) => {
    if (e.key === "Escape") hideGroupCombo();
    if (e.key === "ArrowDown") {
      e.preventDefault();
      showGroupCombo();
    }
  });
  els.editGroupToggle.addEventListener("mousedown", (e) => {
    e.preventDefault();
    if (els.editGroupList.classList.contains("hidden")) {
      showGroupCombo();
      els.editTag.focus();
    } else {
      hideGroupCombo();
    }
  });
  document.addEventListener("mousedown", (e) => {
    if (!els.editGroupCombo?.contains(e.target)) hideGroupCombo();
  });
}

async function saveEdit() {
  if (state.editingId == null) return;
  const address = document.getElementById("editAddress").value.trim();
  const dup = findDuplicateLocally(address, state.editingId);
  if (dup) {
    showNotify(
      "Duplicate address",
      `“${address}” is already in the list as “${dup.name}”.\nOnly one host per IP/address is allowed.`
    );
    return;
  }
  try {
    await invoke("update_host", {
      host: {
        id: state.editingId,
        displayName: document.getElementById("editName").value,
        address,
        tag: document.getElementById("editTag").value,
        enabled: document.getElementById("editEnabled").checked,
        intervalMs: Number(document.getElementById("editInterval").value) || 1000,
        timeoutMs: Number(document.getElementById("editTimeout").value) || 1000,
      },
    });
    closeEdit();
    await refresh();
  } catch (err) {
    if (isDuplicateAddressError(err)) {
      showNotify(
        "Duplicate address",
        String(err).replace(/^Error:\s*/i, "")
      );
      return;
    }
    els.status.textContent = `Save host failed: ${err}`;
  }
}

async function deleteHost(id, label) {
  const name = label || "this host";
  const ok = await showConfirm(
    "Delete host",
    `Delete “${name}”? This cannot be undone.`
  );
  if (!ok) return;
  try {
    await invoke("delete_host", { id });
    if (state.editingId === id) closeEdit();
    if (state.selectedId === id) state.selectedId = null;
    await refresh();
  } catch (err) {
    els.status.textContent = `Delete failed: ${err}`;
  }
}

async function openSettings() {
  try {
    const s = await invoke("get_settings");
    document.getElementById("setOk").value = s.okMaxMs;
    document.getElementById("setWarn").value = s.warningMaxMs;
    document.getElementById("setCrit").value = s.criticalMaxMs;
    document.getElementById("setInterval").value = s.defaultIntervalMs;
    document.getElementById("setTimeout").value = s.defaultTimeoutMs;
    document.getElementById("setConcurrent").value = s.maxConcurrentProbes;
    document.getElementById("setMonitorAll").checked = !!s.monitorAllHosts;
    document.getElementById("setPersistHistory").checked = s.persistProbeHistory !== false;
    document.getElementById("setRetentionDays").value =
      s.retentionDays == null ? 0 : Number(s.retentionDays);
    document.getElementById("setUiTheme").value = s.uiTheme || state.uiTheme || "dark";
    document.getElementById("setDbPath").textContent = s.databasePath || "—";
    document.getElementById("setBackupFolder").value = s.backupFolder || "";
    document.getElementById("setBackupFreq").value = s.backupFrequency || "Off";
    document.getElementById("setBackupKeep").value = s.backupKeepCount;
    document.getElementById("setLastBackup").textContent = s.lastBackupText || "";
    showSettingsTab("monitoring");
    els.settingsModal.classList.remove("hidden");
  } catch (err) {
    els.status.textContent = `Settings failed: ${err}`;
  }
}

function showSettingsTab(name) {
  document.querySelectorAll(".settings-tab").forEach((btn) => {
    const active = btn.dataset.tab === name;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.querySelectorAll(".settings-panel").forEach((panel) => {
    const active = panel.id === `settingsTab${name[0].toUpperCase()}${name.slice(1)}`;
    panel.classList.toggle("active", active);
    panel.hidden = !active;
  });
}

function closeSettings() {
  els.settingsModal.classList.add("hidden");
}

function showHelpTab(name) {
  const panelIds = {
    usage: "helpTabUsage",
    attributions: "helpTabAttributions",
    limits: "helpTabLimits",
  };
  document.querySelectorAll(".help-tab").forEach((btn) => {
    const active = btn.dataset.helpTab === name;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.querySelectorAll(".help-panel").forEach((panel) => {
    const active = panel.id === panelIds[name];
    panel.classList.toggle("active", active);
    panel.hidden = !active;
  });
}

function openHelp() {
  showHelpTab("usage");
  els.helpModal.classList.remove("hidden");
}

function closeHelp() {
  els.helpModal.classList.add("hidden");
}

function openAbout() {
  loadAbout();
  els.aboutModal.classList.remove("hidden");
}

function closeAbout() {
  els.aboutModal.classList.add("hidden");
}

let aboutLoaded = false;
async function loadAbout() {
  if (aboutLoaded) return;
  try {
    const info = await invoke("app_info");
    document.getElementById("aboutVersion").textContent = info.version;
    const link = (id, text, url) => {
      const a = document.getElementById(id);
      a.textContent = text;
      a.dataset.url = url;
    };
    link("aboutAuthor", info.author, `mailto:${info.author}`);
    link("aboutRepository", info.repository, info.repository);
    aboutLoaded = true;
  } catch (_) {
    // Leave the placeholders; updates below still work.
  }
}

async function openExternalUrl(url) {
  if (!url) return;
  try {
    await invoke("open_url", { url });
  } catch (err) {
    showNotify("Could not open link", String(err));
  }
}

async function saveSettings() {
  try {
    const result = await invoke("save_settings", {
      dto: {
        okMaxMs: Number(document.getElementById("setOk").value),
        warningMaxMs: Number(document.getElementById("setWarn").value),
        criticalMaxMs: Number(document.getElementById("setCrit").value),
        defaultIntervalMs: Number(document.getElementById("setInterval").value),
        defaultTimeoutMs: Number(document.getElementById("setTimeout").value),
        maxConcurrentProbes: Number(document.getElementById("setConcurrent").value),
        monitorAllHosts: document.getElementById("setMonitorAll").checked,
        persistProbeHistory: document.getElementById("setPersistHistory").checked,
        retentionDays: (() => {
          const n = Number(document.getElementById("setRetentionDays").value);
          return Number.isFinite(n) && n > 0 ? Math.floor(n) : null;
        })(),
        uiTheme: document.getElementById("setUiTheme").value || "dark",
        backupFrequency: document.getElementById("setBackupFreq").value,
        backupKeepCount: Number(document.getElementById("setBackupKeep").value),
        backupFolder: document.getElementById("setBackupFolder").value,
      },
    });
    closeSettings();
    await applyTheme(document.getElementById("setUiTheme").value || "dark");
    if (result?.restartRequired && result?.message) {
      await showNotify("Restart required", result.message, { tone: "info" });
    }
    await syncProbeScope();
    await refresh({ force: true });
  } catch (err) {
    await showNotify("Save settings failed", String(err), { tone: "danger" });
  }
}

els.addHostForm.addEventListener("submit", (e) => {
  e.preventDefault();
  onAddHost();
});
els.newHost.addEventListener("keydown", (e) => {
  if (e.key === "Enter" || e.code === "Enter" || e.keyCode === 13) {
    e.preventDefault();
    e.stopPropagation();
    onAddHost();
  }
});
els.group.addEventListener("change", async () => {
  state.pageIndex = 0;
  await syncProbeScope();
  await refresh({ force: true });
});
els.range.addEventListener("change", refresh);
els.layout.addEventListener("change", () => {
  applyLayout();
  // Refetch with the correct includeAllPoints flag for the new layout.
  refresh({ force: true });
});
els.autoReorder.addEventListener("change", () => {
  if (state.layout === "table") renderTable();
});
document.querySelectorAll(".hosts-table thead th[data-sort]").forEach((th) => {
  th.addEventListener("click", () => setSortKey(th.dataset.sort));
});
els.prevPage.addEventListener("click", () => {
  state.pageIndex -= 1;
  renderTiles();
});
els.nextPage.addEventListener("click", () => {
  state.pageIndex += 1;
  renderTiles();
});
els.openSettings.addEventListener("click", openSettings);
els.toggleTheme?.addEventListener("click", () => {
  toggleThemeQuick();
});
els.openHelp.addEventListener("click", openHelp);
document.getElementById("openAbout").addEventListener("click", openAbout);
document.getElementById("aboutClose").addEventListener("click", closeAbout);
document.getElementById("editCancel").addEventListener("click", closeEdit);
document.getElementById("editSave").addEventListener("click", saveEdit);
document.getElementById("settingsCancel").addEventListener("click", closeSettings);
document.getElementById("settingsSave").addEventListener("click", saveSettings);
document.getElementById("helpClose").addEventListener("click", closeHelp);
els.notifyOk.addEventListener("click", () => closeNotify(true));
els.notifyCancel.addEventListener("click", () => closeNotify(false));
document.querySelectorAll(".settings-tab").forEach((btn) => {
  if (btn.classList.contains("help-tab")) return;
  btn.addEventListener("click", () => showSettingsTab(btn.dataset.tab));
});
document.querySelectorAll(".help-tab").forEach((btn) => {
  btn.addEventListener("click", () => showHelpTab(btn.dataset.helpTab));
});
els.helpModal.addEventListener("click", (e) => {
  const link = e.target.closest(".help-link");
  if (link) {
    e.preventDefault();
    openExternalUrl(link.dataset.url || link.getAttribute("href"));
    return;
  }
  if (e.target === els.helpModal) closeHelp();
});
els.aboutModal.addEventListener("click", (e) => {
  const link = e.target.closest(".help-link");
  if (link) {
    e.preventDefault();
    openExternalUrl(link.dataset.url);
    return;
  }
  if (e.target === els.aboutModal) closeAbout();
});

// Edit host: do not close on outside click — unsaved field edits would be lost.
els.settingsModal.addEventListener("click", (e) => {
  if (e.target === els.settingsModal) closeSettings();
});
els.notifyModal.addEventListener("click", (e) => {
  if (e.target === els.notifyModal) closeNotify(false);
});
window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    if (!els.notifyModal.classList.contains("hidden")) {
      closeNotify(false);
      return;
    }
    if (!els.helpModal.classList.contains("hidden")) {
      closeHelp();
      return;
    }
    if (!els.aboutModal.classList.contains("hidden")) {
      closeAbout();
      return;
    }
    closeEdit();
    closeSettings();
  }
});
window.addEventListener("resize", () => {
  if (state.layout === "tiles") {
    estimateCapacity();
    renderTiles();
  } else {
    renderDetailChart();
  }
});

function wireDetailChartHover() {
  const wrap = els.detailChart?.parentElement;
  if (!wrap) return;
  wireChartHover(wrap, () => state.chartHit);
}

async function wireDashboardEvents() {
  const listen = window.__TAURI__?.event?.listen;
  if (!listen) {
    console.warn("Tauri event API unavailable; falling back to polling only");
    return;
  }
  await listen("dashboard-dirty", () => {
    if (document.visibilityState === "hidden") return;
    refresh();
  });
}

wireWindowChrome();
wireSplitter();
wireDetailChartHover();
wireGroupCombo();
applyLayout();
wireDashboardEvents();

// Theme: localStorage already applied in <head>; sync from hummingbird.json and follow OS when System.
invoke("get_settings")
  .then((s) => applyTheme(s.uiTheme || "dark"))
  .catch(() => applyTheme(localStorage.getItem("hummingbird.uiTheme") || "dark"));
window
  .matchMedia("(prefers-color-scheme: light)")
  .addEventListener("change", () => {
    if (state.uiTheme === "system") applyTheme("system");
  });

syncProbeScope().then(() => refresh({ force: true }));
// Slow safety-net poll only — live sample updates come from dashboard-dirty events.
setInterval(() => {
  if (document.visibilityState === "hidden") return;
  refresh();
}, 10000);
// Keep the timeline scrolling between probes so charts look live.
setInterval(tickLiveCharts, 250);
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "visible") refresh({ force: true });
});
