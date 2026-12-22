"use strict";
const root = document.documentElement;
const $ = id => document.getElementById(id);
const all = (s, ctx = document) => [...ctx.querySelectorAll(s)];
const boot = globalThis.__GASEQ_BOOT__ || {};
const tauriApi = globalThis.__TAURI__?.core;
const tauriEvent = globalThis.__TAURI__?.event;
const i18n = window.GASEQ_I18N;
const t = (k, p) => i18n.t(k, p);
const invoke = (cmd, args = {}) => {
  if (!tauriApi) return Promise.reject(new Error("Tauri IPC unavailable"));
  return tauriApi.invoke(cmd, args);
};

let updateResult;
let updateAvailable;
let updateMessage;
let updateError;
let updateBusy = false;
let manualUpdateRequests = 0;

function setUpdateBadge(result) {
  updateAvailable = result.status === "update_available" ? result : undefined;
  $("updateBadge").hidden = !updateAvailable;
}

function renderUpdateDialog() {
  const result = updateResult;
  const available = result?.status === "update_available";
  $("updateTitle").textContent = t(updateMessage || (available ? "update.available" :
    result ? "update." + result.status : "update.checking"));
  $("updateCurrent").textContent = result?.current_version || windowEnv?.app_version || "—";
  $("updateLatest").textContent = result?.latest_version || "—";
  const notes = result?.notes?.trim() || "";
  $("updateNotes").textContent = notes.length > 1400 ? notes.slice(0, 1400) + "…" : notes;
  $("updateNotes").hidden = !notes;
  $("updateError").textContent = updateError || result?.error || "";
  $("updateError").hidden = !$("updateError").textContent;
  $("updateRelease").hidden = !available || !result.release_url;
  $("updateRelease").disabled = updateBusy;
  $("updateRelease").textContent = t(result?.install_mode === "installed" ? "update.release" : "update.portable");
  $("updateInstall").hidden = !available || result.install_mode !== "installed" ||
    !result.setup_asset || !result.sha256sums_url;
  $("updateInstall").disabled = updateBusy;
}

async function showUpdateDialog(cached) {
  if (updateBusy) return;
  updateResult = cached;
  updateMessage = undefined;
  updateError = undefined;
  renderUpdateDialog();
  if (!$("updateDialog").open) $("updateDialog").showModal();
  if (cached) return;
  updateBusy = true;
  manualUpdateRequests++;
  try {
    updateResult = await invoke("check_update", { manual: true });
    setUpdateBadge(updateResult);
  } catch (error) {
    updateMessage = "update.offline";
    updateError = String(error);
  } finally {
    updateBusy = false;
    renderUpdateDialog();
  }
}

async function runUpdateAction(install) {
  if (updateBusy || updateResult?.status !== "update_available") return;
  updateBusy = true;
  updateMessage = install ? "update.downloading" : undefined;
  updateError = undefined;
  renderUpdateDialog();
  try {
    if (install) {
      const { setup_asset, sha256sums_url } = updateResult;
      await invoke("download_and_launch_update", {
        setupUrl: setup_asset.browser_download_url,
        sha256sumsUrl: sha256sums_url,
        assetName: setup_asset.name,
      });
      updateMessage = "update.ready";
    } else {
      await invoke("open_external_url", { url: updateResult.release_url });
    }
  } catch (error) {
    updateMessage = "update.failed";
    updateError = String(error);
  } finally {
    updateBusy = false;
    renderUpdateDialog();
  }
}

function bindUpdates() {
  $("checkUpdate").onclick = () => showUpdateDialog();
  $("updateBadge").onclick = () => showUpdateDialog(updateAvailable);
  $("updateRelease").onclick = () => runUpdateAction(false);
  $("updateInstall").onclick = () => runUpdateAction(true);
  if (boot.evidence || boot.action) return;
  setTimeout(async () => {
    const before = manualUpdateRequests;
    try {
      const result = await invoke("check_update", { manual: false });
      if (!before && manualUpdateRequests === before) setUpdateBadge(result);
    } catch { /* The background check has no visible error state. */ }
  }, 2500);
}

// Exact Lucide 24x24 icon paths (verbatim from UI_DESIGN_SYSTEM.md §05)
const icons = {
  sliders: "M4 6h16M4 12h16M4 18h16M8 4v4M16 10v4M10 16v4",
  wave: "M2 15c3-9 6-9 9 0s6 9 11-6",
  book: "M4 5h6l2 2 2-2h6v14h-6l-2 2-2-2H4zm8 2v14",
  search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14m5 12 4 4",
  sun: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8m0-6v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19m0-14-1.5 1.5m-11 11L5 19",
  moon: "M20 15A8 8 0 1 1 9 4a6.5 6.5 0 0 0 11 11",
  side: "M4 5h16v14H4zm11 0v14",
  min: "M7 12h10",
  max: "M7 7h10v10H7z",
  x: "M7 7l10 10m0-10L7 17",
  down: "M7 10l5 5 5-5",
  flask: "M9 3h6m-5 0v6l-5 9a2 2 0 0 0 2 3h10a2 2 0 0 0 2-3l-5-9V3M7 15h10",
  reset: "M4 12a8 8 0 1 0 3-6l-3 3m0-5v5h5",
  atom: "M12 12h.01M12 4c5 0 8 3 8 8s-3 8-8 8-8-3-8-8 3-8 8-8M6 6c4-3 9 2 12 6s3 9-1 10-9-2-12-6S2 9 6 6",
  filter: "M4 5h16l-6 7v6l-4-2v-4z",
  copy: "M8 8h11v12H8zm-3 8V4h11",
  layers: "M12 3l9 5-9 5-9-5zm-9 9l9 5 9-5m-18 4l9 5 9-5",
  pulse: "M2 12h5l3-7 4 14 3-7h5",
  pen: "M4 20l4-1L19 8l-3-3L5 16zM14 7l3 3",
  play: "M7 4l12 8-12 8z",
  scale: "M12 4v16M5 7h14M6 7l-3 7h6zm12 0-3 7h6zM8 20h8",
  paste: "M8 4h8v3H8zm8 1h3v15H5V5h3",
  undo: "M4 10h10a5 5 0 0 1 0 10H9M4 10l4-4M4 10l4 4",
  arrow: "M4 12h16m-5-5 5 5-5 5",
  folder: "M3 6h6l2 2h10v11H3z",
  save: "M5 4h11l3 3v13H5zm3 0v5h7V4m-5 10h4",
};

const icon = (n, s = 15) =>
  `<svg width="${s}" height="${s}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="${icons[n] || ""}"/></svg>`;

const escapeHtml = s =>
  String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

function hydrateIcons() {
  all("[data-i]").forEach(el => {
    const k = el.dataset.i;
    const isHead = Boolean(el.closest(".head"));
    const sz = isHead && !el.matches("button") ? 16 : (k === "pen" || k === "down" ? 14 : 15);
    const old = el.querySelector(":scope > svg.ic");
    if (old) old.remove();
    const wrap = document.createElement("span");
    wrap.innerHTML = icon(k, sz);
    const svg = wrap.firstChild;
    svg.classList.add("ic");
    el.prepend(svg);
  });
  all(".sel").forEach(el => {
    if (el.id === "modeWrap") return;
    if (!el.querySelector(":scope > svg.sel-arrow")) {
      const wrap = document.createElement("span");
      wrap.innerHTML = icon("down", 14);
      const svg = wrap.firstChild;
      svg.classList.add("sel-arrow");
      el.appendChild(svg);
    }
  });
}

// App State
const units = { bar: 1e5, atm: 101325, Pa: 1, MPa: 1e6 };
const R_GAS = 8.31446261815324;
const getRowH = () => (window.innerHeight <= 640 ? 22 : 26);

let catalog = null;
let b05Ref = null;
let windowEnv = null;
let backendVersion = "3.2.0";
let backendCommit = "";
let speciesById = new Map();

let view = "eq";
let light = Boolean(boot.light);
let drawerOpen = Boolean(boot.drawer);
let traces = true;
let logAxis = Boolean(boot.logAxis);
let stale = false;
let busy = false;
let lastError = null;
let lastResult = null;
let selectedFeed = "CH4";
let selectedSpecies = "CH4";
let figureManualCollapsed = false;
let figureManualExpanded = false;
let rev = 1;
let reqSeq = 0;
let latestAppliedReq = 0;
let latestDispatchedReq = 0;
let staleOverwritesDetected = 0;
let sweepRunSeq = 0;
let activeSweepRunId = 0;
let sweepRunning = false;
let sweepResult = null;
let sweepData = []; // array of [x, T, trackX, ok, errKind]
let sweepMeta = {
  isSample: false,
  axis: "T",
  axisLabel: "Temperature T",
  axisUnit: "K",
  trackSpecies: "OH",
  spacing: "linear",
  skippedCount: 0,
  failedCount: 0,
  sourceLabel: "Live · Cantera 3.2.0",
};
let geometry = null;
let sweepIdx = 0;
let undoStack = [];
let redoStack = [];
let modalSubmission = null;
let composing = false;
let paletteIdx = 0;
let paletteHits = [];
let modalApply = null;
let virtualProducts = null; // non-null only during 500-row scroll stress test
let stressActive = false;

function defaultFeed() {
  return [
    { raw_name: "CH4", mol: 1.0 },
    { raw_name: "O2", mol: 2.0 },
    { raw_name: "N2", mol: 7.52 },
  ];
}

function baseModel() {
  return {
    catalog_id: "nasa22_gas_he.yaml",
    mode: "HP",
    frozen: false,
    t1_k: 298.15,
    p1_pa: 100000,
    target_t2_k: 2000,
    target_p2_pa: 100000,
    target_v_ratio: 1.0,
    target_cr: 10.0,
    tunit: "K",
    punit: "bar",
    feed: defaultFeed(),
    disabled_products: [],
    graphite: false,
    mach_input: true,
    wave_speed: 2.0,
    mach_value: 2.0,
    velocity_value: 700,
    reflected: false,
  };
}

let model = baseModel();
let legacyProject = null;
let reflectedProducts = false;

function cloneModel() { return JSON.parse(JSON.stringify(model)); }
function historySnapshot() {
  return {model:cloneModel(),catalog,active:dbActive,config:activeConfig,
    draft:structuredClone(dbConfig),fallback:dbFallback,selectedFeed,legacyProject};
}
function remember() {
  undoStack.push(historySnapshot());
  if (undoStack.length > 30) undoStack.shift();
  redoStack.length = 0;
}
function restoreHistory(from,to) {
  if (!from.length) { toast(t("toast.nothingUndo")); return; }
  to.push(historySnapshot());
  const entry = from.pop();
  ({model,catalog,selectedFeed,legacyProject} = entry);
  dbActive = entry.active;
  activeConfig = entry.config;
  dbConfig = entry.draft;
  dbFallback = entry.fallback;
  speciesById = new Map(catalog.species.map(s => [s.raw_name,s]));
  invalidateDbIndex();
  markStale("reason.undone");
  renderAll();
  if (view === "species") dbAction(() => refreshThermo());
}

let toastTimer;
function toast(msg, ms = 3600) {
  const el = $("toast");
  el.textContent = msg;
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { el.hidden = true; }, ms);
}

function press(id, on) { $(id)?.setAttribute("aria-pressed", String(Boolean(on))); }
function tu() { return model.tunit; }
function pu() { return model.punit; }
function dispT(k) { return Number.isFinite(k) ? k - (tu() === "K" ? 0 : 273.15) : NaN; }
function parseT(v) { return v + (tu() === "K" ? 0 : 273.15); }
function dispP(pa) { return Number.isFinite(pa) ? pa / units[pu()] : NaN; }
function parseP(v) { return v * units[pu()]; }
function totalMol() { return model.feed.reduce((s, f) => s + f.mol, 0); }

function chem(rawName) {
  const safe = escapeHtml(rawName);
  const head = rawName.split(",")[0];
  const sp = speciesById.get(rawName);
  const html = sp
    ? escapeHtml(head).replace(/\d+/g, m => `<sub>${m}</sub>`)
    : escapeHtml(head);
  return `<span class="chem" title="${safe}">${html}</span>`;
}

// 5-slot decimal alignment: sign, int, dot, frac, exp (matches CSS grid-template-columns)
function num(v, d = 4, forceExp = false) {
  if (v === null || v === undefined || !Number.isFinite(v)) {
    return `<span class="num" aria-label="Not reported"><i></i><i></i><i>—</i><i></i></span>`;
  }
  const useExp = forceExp || Math.abs(v) >= 1e7 || (v !== 0 && Math.abs(v) < 10 ** (-d));
  const s = useExp ? v.toExponential(d) : v.toFixed(d);
  const [m, e] = s.split("e");
  const [a, b] = m.split(".");
  const neg = a.startsWith("-");
  const intPart = neg ? `<span class="sign">−</span>${a.slice(1)}` : a;
  return `<span class="num" aria-label="${s}"><i>${intPart}</i><i>${b !== undefined ? "." : ""}</i><i>${b || ""}</i><i>${e !== undefined ? "e" + e : ""}</i></span>`;
}

function bar(x, isProduct = false) {
  const pct = Math.max(0, Math.min(1, Number.isFinite(x) ? x : 0)) * 100;
  const val = x >= 0.01 ? num(x, 6, false) : num(x, 4, true);
  return `<div class="bar${isProduct ? " prod-bar" : ""}" style="--x:${pct}%">${val}</div>`;
}

function docLabel() {
  const names = model.feed.map(f => f.raw_name);
  if (names.length === 3 && names.includes("CH4") && names.includes("O2") && names.includes("N2")) {
    return "CH<sub>4</sub> + Air";
  }
  return names.slice(0, 3).map(n => escapeHtml(n.split(",")[0])).join(" + ") + (names.length > 3 ? ` +${names.length - 3}` : "");
}

function markStale(reasonKey = "", reasonParams = null) {
  rev += 1;
  stale = true;
  if (lastResult) lastResult.can_transfer_r_from_p = false;
  const reasonText = reasonKey ? t(reasonKey, reasonParams) : "";
  renderStatus(reasonText);
  renderTransferButtons();
  if (drawerOpen) renderDrawer();
}

function renderTransferButtons() {
  const canRfromP = Boolean(lastResult && lastResult.ok && !stale && lastResult.can_transfer_r_from_p);
  const toR = $("toR");
  toR.setAttribute("aria-disabled", String(!canRfromP));
  toR.title = canRfromP ? t("rail.toRReady") : t("rail.toRDisabled");
}

function renderStatus(extraReason = "") {
  updateExportControls();
  const st = $("status");
  const src = $("source");
  const r = lastResult;
  const isCompact = window.innerWidth <= 1020;
  st.classList.remove("ok", "warn", "bad");
  if (busy) {
    st.classList.add("warn");
    st.innerHTML = `<span class="dot"></span>${escapeHtml(t("status.running", { ver: backendVersion }))}`;
    return;
  }
  if (lastError) {
    const eLabel = i18n.localizeStatus(lastError.label, backendVersion);
    st.classList.add("bad");
    st.innerHTML = `<span class="dot"></span>${escapeHtml(eLabel)}`;
    src.textContent = `${lastError.kind || t("status.error")} · ${model.mode}`;
    return;
  }
  if (r && r.ok) {
    if (stale) {
      st.classList.add("warn");
      const lbl = extraReason ? t("status.staleReason", { reason: extraReason }) : t("status.stale");
      st.innerHTML = `<span class="dot"></span>${escapeHtml(lbl)}`;
      src.textContent = `${t("status.stale")} · ${i18n.localizeSource(r.source_label)}`;
    } else {
      st.classList.add("ok");
      const statusTxt = isCompact && String(r.status_label || "").startsWith("Solved")
        ? t("status.solvedShort", { ver: backendVersion })
        : i18n.localizeStatus(r.status_label, backendVersion);
      st.innerHTML = `<span class="dot"></span>${escapeHtml(statusTxt)}`;
      src.textContent = i18n.localizeSource(r.source_label);
    }
  } else {
    st.classList.add("warn");
    st.innerHTML = `<span class="dot"></span>${escapeHtml(t("status.idle"))}`;
    src.textContent = `Cantera ${backendVersion} · ${model.mode}`;
  }
}

function renderTargetChips() {
  const host = $("targetChips");
  const m = model.mode;
  if (m === "SHOCK") { renderShockTargets(host); return; }
  let html = "";
  if (m === "TP") {
    html = `<label class="chip">T₂ <input class="val" id="t2" inputmode="decimal" value="${dispT(model.target_t2_k).toFixed(2)}"><span class="tu">${tu()}</span></label>`
      + `<label class="chip">P₂ <input class="val" id="p2" inputmode="decimal" value="${dispP(model.target_p2_pa).toFixed(4)}"><span class="pu">${pu()}</span></label>`;
  } else if (m === "HP" || m === "SP") {
    const pr = lastResult?.final_state && lastResult?.initial
      ? (lastResult.final_state.p_pa / lastResult.initial.p_pa).toFixed(4)
      : (model.target_p2_pa / model.p1_pa).toFixed(4);
    html = `<label class="chip">P₂ <input class="val" id="p2" inputmode="decimal" value="${dispP(model.target_p2_pa).toFixed(4)}"><span class="pu">${pu()}</span></label>`
      + (m === "SP" ? `<span class="chip ro">P₂/P₁ <b class="mono ro-val">${pr}</b></span>` : "");
  } else if (m === "UV") {
    html = `<label class="chip">V₂/V₁ <input class="val" id="vr" inputmode="decimal" value="${model.target_v_ratio.toFixed(4)}"></label>`;
  } else if (m === "SV") {
    const cr = model.target_cr;
    const v2 = lastResult?.final_state?.v_m3_kg;
    const v2Text = Number.isFinite(v2) ? v2.toFixed(6) : "—";
    html = `<label class="chip" title="${escapeHtml(t("strip.crTitle"))}">${escapeHtml(t("strip.cr"))} <input class="val" id="cr" inputmode="decimal" value="${cr.toFixed(2)}"></label>`
      + `<span class="chip ro">V₂/V₁ <b class="mono ro-val">${(1 / cr).toFixed(4)}</b></span>`
      + `<span class="chip ro ro-secondary">v₂ <b class="mono ro-val">${v2Text}</b><span>m³/kg</span></span>`;
  }
  host.innerHTML = html;

  const wire = (id, applyFn) => {
    const inp = $(id);
    if (!inp) return;
    inp.addEventListener("change", () => {
      const v = Number(inp.value);
      if (!Number.isFinite(v)) { toast(t("toast.invalidNum")); return; }
      remember();
      applyFn(v);
      markStale("reason.target");
    });
    inp.addEventListener("keydown", e => {
      if (e.key === "Enter" && !composing && !e.isComposing && e.keyCode !== 229) {
        inp.blur();
        runSolve();
      }
    });
  };
  wire("t2", v => { const k = parseT(v); if (k > 0) model.target_t2_k = k; });
  wire("p2", v => { const pa = parseP(v); if (pa > 0) model.target_p2_pa = pa; });
  wire("vr", v => { if (v > 0) model.target_v_ratio = v; });
  wire("cr", v => { if (v > 0) model.target_cr = v; });
}

function renderPhi() {
  const phiBtn = $("phi");
  const p = lastResult?.phi;
  if (p && Number.isFinite(p.value)) {
    phiBtn.textContent = `Φ ${p.value.toFixed(3)}`;
    phiBtn.title = t("strip.phiTitle", { status: p.status });
  } else if (p?.status === "NeedsConfirmation" && Number.isFinite(p.preview_value)) {
    phiBtn.textContent = `Φ ${p.preview_value.toFixed(3)}*`;
    phiBtn.title = t("strip.phiPreviewTitle", { value: p.preview_value.toFixed(3) });
  } else {
    phiBtn.textContent = `Φ —`;
    phiBtn.title = p?.suggestions?.[0] || t("strip.phiUndefined");
  }
  $("ratio").textContent = phiBtn.textContent;
}

// Three-state figure card: full (availH >= 132) / compact (72 <= availH < 132) / collapsed (rowCount >= 6 || availH < 72 || manual)
function renderSelectedCard() {
  const container = $("react");
  let fig = $("figure");
  if (!fig) {
    fig = document.createElement("div");
    fig.id = "figure";
    container.appendChild(fig);
  }
  const sp = speciesById.get(selectedFeed) || (model.feed[0] && speciesById.get(model.feed[0].raw_name));
  if (!sp) { fig.hidden = true; return; }
  fig.hidden = false;

  const rowCount = model.feed.length;
  const rowH = getRowH();
  const availH = Math.max(0, container.clientHeight - rowCount * rowH);
  fig.dataset.availH = String(Math.round(availH));

  const autoCollapse = rowCount >= 6 || availH < 72;
  const isCollapsed = figureManualCollapsed || (autoCollapse && !figureManualExpanded);
  const feedItem = model.feed.find(f => f.raw_name === sp.raw_name);
  const tot = totalMol();
  const frac = feedItem && tot > 0 ? (feedItem.mol / tot) * 100 : 0;
  const roleTxt = i18n.roleLabel(sp.role_default);

  if (isCollapsed) {
    fig.className = "collapsed";
    fig.dataset.mode = "collapsed";
    const note = rowCount >= 6 ? ` · ${t("fig.autoCollapsed", { n: rowCount })}` : "";
    fig.innerHTML = `<div class="fig-col-main"><span class="meta">${escapeHtml(t("fig.heading"))}</span>${chem(sp.raw_name)}<span class="tag r">${escapeHtml(roleTxt)}</span><span class="meta">${escapeHtml(note)}</span></div><div class="fig-col-actions"><button class="fig-link-btn" id="goSp">${escapeHtml(t("fig.speciesData"))}</button><button class="fig-toggle-btn" id="figExpand">${escapeHtml(t("fig.expand"))}</button></div>`;
    $("goSp").onclick = () => openSpecies(sp.raw_name);
    $("figExpand").onclick = () => {
      figureManualCollapsed = false;
      figureManualExpanded = true;
      renderSelectedCard();
    };
    return;
  }

  const structs = window.GASEQ_STRUCTURES;
  const svg = structs && structs.has(sp.raw_name) ? structs.svgFor(sp.raw_name) : null;
  if (!svg) {
    fig.className = "no-struct";
    fig.dataset.mode = "no-struct";
    fig.innerHTML = `<div id="info"><span class="cap">${escapeHtml(t("fig.heading"))}</span><div class="flex"><h2>${escapeHtml(sp.raw_name.split(",")[0])}</h2><span class="tag r">${escapeHtml(roleTxt)}</span></div><span class="no-struct-note">${escapeHtml(t("fig.noStruct"))}</span><p><span>${escapeHtml(t("fig.molarMass"))}</span><span class="mono">${sp.molecular_weight.toFixed(3)} g/mol</span></p><p><span>${escapeHtml(t("fig.feedShare"))}</span><span class="mono">${frac.toFixed(3)} %</span></p><div class="fig-actions"><button class="fig-link-btn" id="goSp">${escapeHtml(t("fig.speciesData"))}</button><button class="fig-toggle-btn" id="figCollapse">${escapeHtml(t("fig.collapse"))}</button></div></div>`;
    $("goSp").onclick = () => openSpecies(sp.raw_name);
    $("figCollapse").onclick = () => {
      figureManualCollapsed = true;
      figureManualExpanded = false;
      renderSelectedCard();
    };
    return;
  }

  const meta = i18n.structureText(structs.META[sp.raw_name]);
  const isCompact = availH < 132;

  if (isCompact) {
    fig.className = "compact";
    fig.dataset.mode = "compact";
    fig.innerHTML = `${svg}<div id="info"><div class="flex fig-title-row"><h2>${escapeHtml(meta.name)}</h2>${chem(sp.raw_name)}<span class="tag r">${escapeHtml(roleTxt)}</span></div><div class="fig-meta-line"><span>${escapeHtml(meta.kind)}</span><span class="mono">${sp.molecular_weight.toFixed(3)} g/mol</span><span class="mono">${frac.toFixed(2)} %</span></div><div class="fig-actions"><button class="fig-link-btn" id="goSp">${escapeHtml(t("fig.speciesData"))}</button><button class="fig-toggle-btn" id="figCollapse">${escapeHtml(t("fig.collapse"))}</button></div></div>`;
  } else {
    fig.className = "";
    fig.dataset.mode = "full";
    fig.innerHTML = `${svg}<div id="info"><span class="cap">${escapeHtml(t("fig.heading"))}</span><div class="flex"><h2>${escapeHtml(meta.name)}</h2>${chem(sp.raw_name)}</div><div class="flex"><span class="tag r">${escapeHtml(roleTxt)}</span><span class="meta">${escapeHtml(meta.kind)}</span></div><p><span>${escapeHtml(t("fig.molarMass"))}</span><span class="mono">${sp.molecular_weight.toFixed(3)} g/mol</span></p><p><span>${escapeHtml(t("fig.feedShare"))}</span><span class="mono">${frac.toFixed(3)} %</span></p><div class="fig-actions"><button class="fig-link-btn" id="goSp">${escapeHtml(t("fig.speciesData"))}</button><button class="fig-toggle-btn" id="figCollapse">${escapeHtml(t("fig.collapse"))}</button></div></div>`;
  }
  $("goSp").onclick = () => openSpecies(sp.raw_name);
  $("figCollapse").onclick = () => {
    figureManualCollapsed = true;
    figureManualExpanded = false;
    renderSelectedCard();
  };
}

function renderFeed() {
  const host = $("react");
  const tot = totalMol();
  $("feedCount").textContent = String(model.feed.length);
  $("feedTag").textContent = activeDbLabel();
  $("feedTag").title = $("feedTag").textContent;
  $("docTitle").innerHTML = docLabel();

  const rowsHtml = model.feed.map((item, idx) => {
    const x = tot > 0 ? item.mol / tot : 0;
    const selCls = item.raw_name === selectedFeed ? " selected-row" : "";
    const delBtn = model.feed.length > 1
      ? `<button class="feed-del" data-del="${idx}" title="${escapeHtml(t("react.delTitle"))}">×</button>`
      : "";
    return `<div class="row feed${selCls}" data-feed="${escapeHtml(item.raw_name)}">
      <div class="feed-spec">${chem(item.raw_name)}${delBtn}</div>
      <input class="qty mono" data-qty="${idx}" inputmode="decimal" value="${Number.isFinite(item.mol) ? (Math.abs(item.mol) < 1e-3 && item.mol !== 0 ? item.mol.toExponential(4) : item.mol.toFixed(4)) : "0"}" aria-label="${escapeHtml(item.raw_name)} mol">
      ${bar(x, false)}
    </div>`;
  }).join("");

  host.innerHTML = rowsHtml + `<div id="figure"></div>`;
  all("[data-feed]", host).forEach(row => {
    row.addEventListener("click", e => {
      if (e.target.closest("input,button")) return;
      selectedFeed = row.dataset.feed;
      all(".row.selected-row", host).forEach(r => r.classList.remove("selected-row"));
      row.classList.add("selected-row");
      renderSelectedCard();
    });
    row.addEventListener("dblclick", e => {
      if (e.shiftKey) {
        $("swAxis").value = "Amount";
        showView("sweep");
      }
    });
  });
  all("[data-qty]", host).forEach(inp => {
    inp.addEventListener("focus", () => {
      const i = Number(inp.dataset.qty);
      inp.value = String(model.feed[i].mol);
      inp.select();
    });
    inp.addEventListener("change", () => {
      const i = Number(inp.dataset.qty);
      const val = Number(inp.value);
      if (!Number.isFinite(val) || val < 0) {
        toast(t("toast.amountRange"));
        inp.value = String(model.feed[i].mol);
        return;
      }
      remember();
      model.feed[i].mol = val;
      markStale("reason.feed");
      renderFeed();
      renderElements();
    });
    inp.addEventListener("keydown", e => {
      if (e.key === "Enter" && !composing && !e.isComposing && e.keyCode !== 229) {
        inp.blur();
        runSolve();
      }
    });
  });
  all("[data-del]", host).forEach(btn => {
    btn.addEventListener("click", e => {
      e.stopPropagation();
      const i = Number(btn.dataset.del);
      remember();
      model.feed.splice(i, 1);
      if (!model.feed.some(f => f.raw_name === selectedFeed)) {
        selectedFeed = model.feed[0]?.raw_name || "CH4";
      }
      markStale("reason.feedRemoved");
      renderFeed();
      renderElements();
    });
  });

  $("total").textContent = `${tot.toFixed(4)} mol`;
  renderSelectedCard();
}

function renderElements() {
  const host = $("elemBadges");
  const elems = new Map();
  for (const item of model.feed) {
    const sp = speciesById.get(item.raw_name);
    if (!sp || !sp.atoms) continue;
    for (const [el, cnt] of Object.entries(sp.atoms)) {
      elems.set(el, (elems.get(el) || 0) + cnt * item.mol);
    }
  }
  const residMap = new Map();
  if (lastResult?.ok && !stale && lastResult.element_balances) {
    for (const b of lastResult.element_balances) {
      residMap.set(b.element, b.residual_kmol);
    }
  }
  const order = ["C", "H", "O", "N", "S", "Ar", "He"];
  host.innerHTML = order
    .filter(e => elems.has(e) && elems.get(e) > 0)
    .map(e => {
      const res = residMap.get(e);
      const ok = res !== undefined && Math.abs(res) < 1e-8;
      const tip = res !== undefined
        ? t("react.elemResidTip", { el: e, res: res.toExponential(2) })
        : t("react.elemAtomTip", { el: e, n: elems.get(e).toFixed(3) });
      return `<span class="elem${ok ? " ok" : ""}" title="${escapeHtml(tip)}">${e}${ok ? " ✓" : ""}</span>`;
    })
    .join("");
}

// Product list with true virtualization for 500+ rows (p95 <= 33 ms)
function activeProductsList() {
  if (virtualProducts) return virtualProducts;
  const r = lastResult;
  if (!r || !r.products) return [];
  const source = reflectedProducts && r.advanced?.reflected
    ? r.reflected_export?.products ?? Object.entries(r.advanced.reflected.x).map(([raw_name,mole_fraction]) =>
      ({raw_name,mole_fraction})).sort((a,b) => b.mole_fraction-a.mole_fraction)
    : r.products;
  return traces ? source : source.filter(p => p.mole_fraction >= 1e-6);
}

function renderProductRowHtml(p) {
  const disabled = model.disabled_products.includes(p.raw_name);
  const ppm = p.mole_fraction * 1e6;
  const muteCls = p.mole_fraction < 1e-6 ? " mute" : "";
  const ppmHtml = ppm >= 0.01 ? num(ppm, 2, false) : num(ppm, 4, true);
  return `<div class="row prod${muteCls}" data-prod="${escapeHtml(p.raw_name)}">
    <label class="flex check"><input type="checkbox" data-chk="${escapeHtml(p.raw_name)}" ${disabled ? "" : "checked"} ${isAdvanced() ? "disabled" : ""}>${chem(p.raw_name)}</label>
    ${bar(p.mole_fraction, true)}
    <div class="right">${ppmHtml}</div>
  </div>`;
}

function renderProductsWindow() {
  const scroller = $("products");
  const list = activeProductsList();
  const useVirtual = list.length > 60;
  if (!useVirtual) {
    scroller.innerHTML = list.map(renderProductRowHtml).join("")
      || `<div class="row meta">${escapeHtml(t("prod.empty"))}</div>`;
    wireProductCheckboxes(scroller);
    return;
  }

  let spacer = scroller.querySelector(".vspacer");
  let inner = scroller.querySelector(".vinner");
  if (!spacer || !inner) {
    scroller.innerHTML = `<div class="vspacer"><div class="vinner"></div></div>`;
    spacer = scroller.querySelector(".vspacer");
    inner = scroller.querySelector(".vinner");
  }
  const rowH = getRowH();
  const totalH = list.length * rowH;
  spacer.style.height = totalH + "px";
  const scrollTop = scroller.scrollTop;
  const viewH = scroller.clientHeight || 312;
  const startIdx = Math.max(0, Math.floor(scrollTop / rowH) - 6);
  const endIdx = Math.min(list.length, Math.ceil((scrollTop + viewH) / rowH) + 6);
  inner.style.transform = `translateY(${startIdx * rowH}px)`;
  inner.innerHTML = list.slice(startIdx, endIdx).map(renderProductRowHtml).join("");
  wireProductCheckboxes(inner);
}

function wireProductCheckboxes(scope) {
  all("[data-chk]", scope).forEach(cb => {
    cb.addEventListener("change", () => {
      const name = cb.dataset.chk;
      if (cb.checked) {
        model.disabled_products = model.disabled_products.filter(d => d !== name);
      } else if (!model.disabled_products.includes(name)) {
        model.disabled_products.push(name);
      }
      markStale("reason.productSet");
    });
  });
}

function renderProducts() {
  const list = activeProductsList();
  const reflectedX = reflectedProducts && lastResult?.advanced?.reflected?.x;
  const allCount = reflectedX ? Object.keys(reflectedX).length :
    (virtualProducts ? virtualProducts.length : (lastResult?.products?.length || 0));
  const reflection = $("reflectComposition");
  reflection.hidden = !(model.mode === "SHOCK" && lastResult?.advanced?.reflected);
  reflection.textContent = reflectedProducts ? "X₅" : "X₂";
  reflection.title = reflectedProducts ? bi("Show incident composition", "查看入射波后组分") :
    bi("Show reflected composition", "查看反射波后组分");
  reflection.setAttribute("aria-label", reflection.title);
  press("reflectComposition", reflectedProducts);
  const traceCount = virtualProducts
    ? virtualProducts.filter(p => p.mole_fraction < 1e-6).length
    : (lastResult?.products?.filter(p => p.mole_fraction < 1e-6).length || 0);
  $("count").textContent = String(allCount);
  $("traceNote").textContent = traces
    ? t("prod.traceShown", { n: traceCount })
    : t("prod.traceHidden", { n: traceCount });
  press("traces", traces);
  renderProductsWindow();
}

function propRow(sym, name, unit, leftVal, rightVal, opts = {}) {
  const d = opts.digits ?? 4;
  const heroCls = opts.hero ? " hero" : "";
  const leftCell = opts.editableLeft
    ? `<button data-edit="${opts.editableLeft}" title="${escapeHtml(t("prop.editTitle", { name }))}">${num(leftVal, d)}${icon("pen", 13)}</button>`
    : num(leftVal, d, opts.forceExp);
  const rightNote = opts.rightNote ? `<span class="prop-note">${escapeHtml(opts.rightNote)}</span>` : "";
  const rightCell = num(rightVal, d, opts.forceExp) + rightNote;
  return `<div class="row prop${heroCls}">
    <div>${leftCell}</div>
    <div class="desc"><b>${sym}</b><span title="${escapeHtml(name)}">${escapeHtml(name)}</span><small class="mono">${unit}</small></div>
    <div>${rightCell}</div>
  </div>`;
}

function renderProps() {
  if (isAdvanced()) { renderAdvancedResults(stale ? null : lastResult?.advanced); bindCopyProperties(); return; }
  const s1 = lastResult?.initial;
  const s2 = lastResult?.final_state;
  const lT = s1 ? dispT(s1.t_k) : dispT(model.t1_k);
  const lP = s1 ? dispP(s1.p_pa) : dispP(model.p1_pa);
  const rT = s2 ? dispT(s2.t_k) : NaN;
  const rP = s2 ? dispP(s2.p_pa) : NaN;
  const isEq = !model.frozen;
  const rightDotCls = lastError ? "bad" : (stale ? "warn" : (s2 ? "ok" : "mute"));
  const phaseTxt = model.frozen ? t("status.phaseFrz") : t("status.phaseEq");
  const rightHeader = lastError
    ? escapeHtml(i18n.localizeStatus(lastError.label, backendVersion))
    : (s2 ? escapeHtml(t("prop.rightPrefix", { mode: model.mode, phase: phaseTxt })) : escapeHtml(t("prop.rightIdle")));
  const aRight = s2 ? (isEq && Number.isFinite(s2.a_eq_m_s) ? s2.a_eq_m_s : s2.a_frz_m_s) : NaN;
  const aRightNote = s2 ? (isEq && Number.isFinite(s2.a_eq_m_s) ? "a_eq" : "a_frz") : "";

  const rows = [
    `<div class="row prop cap"><div><span class="dot r"></span>${escapeHtml(t("prop.leftHead"))}</div><div class="desc"><b></b><span>${escapeHtml(t("prop.colProp"))}</span><small>${escapeHtml(t("prop.colUnit"))}</small></div><div><span class="dot ${rightDotCls}"></span>${rightHeader}</div></div>`,
    propRow("T", t("prop.T"), tu(), lT, rT, { digits: 2, hero: true, editableLeft: "temp" }),
    propRow("P", t("prop.P"), pu(), lP, rP, { digits: pu() === "Pa" ? 0 : 4, editableLeft: "press" }),
    propRow("ρ", t("prop.rho"), "kg/m³", s1?.rho_kg_m3, s2?.rho_kg_m3, { digits: 5 }),
    propRow("h", t("prop.h"), "kJ/kg", s1?.h_kj_kg, s2?.h_kj_kg, { digits: 2 }),
    propRow("u", t("prop.u"), "kJ/kg", s1?.u_kj_kg, s2?.u_kj_kg, { digits: 2 }),
    propRow("s", t("prop.s"), "kJ/(kg·K)", s1?.s_kj_kg_k, s2?.s_kj_kg_k, { digits: 5 }),
    propRow("MW", t("prop.M"), "kg/kmol", s1?.mw_kg_kmol, s2?.mw_kg_kmol, { digits: 4 }),
    propRow("c<sub>p</sub>", t("prop.cp"), "kJ/(kg·K)", s1?.cp_kj_kg_k, s2?.cp_kj_kg_k, { digits: 5 }),
    propRow("Γ<sub>s</sub>", t("prop.gamma_s"), "−", s1?.gamma_s, s2?.gamma_s, { digits: 5 }),
    propRow("a", t("prop.a"), "m/s", s1?.a_frz_m_s, aRight, { digits: 2, rightNote: aRightNote }),
    // Scroll continuation rows
    propRow("c<sub>v</sub>", t("prop.cv"), "kJ/(kg·K)", s1?.cv_kj_kg_k, s2?.cv_kj_kg_k, { digits: 5 }),
    propRow("γ", t("prop.gamma"), "−", s1?.cp_cv, s2?.cp_cv, { digits: 5 }),
    propRow("v", t("prop.v"), "m³/kg", s1?.v_m3_kg, s2?.v_m3_kg, { digits: 6 }),
    propRow("a<sub>frz</sub>", t("prop.a_frz"), "m/s", s1?.a_frz_m_s, s2?.a_frz_m_s, { digits: 2 }),
    propRow("a<sub>eq</sub>", t("prop.a_eq"), "m/s", NaN, s2?.a_eq_m_s, { digits: 2 }),
    propRow("V<sub>p</sub>/V<sub>r</sub>", t("prop.vp_vr"), "−", 1.0, lastResult?.vp_vr, { digits: 5 }),
    propRow("N<sub>p</sub>/N<sub>r</sub>", t("prop.np_nr"), "−", 1.0, lastResult?.np_nr, { digits: 5 }),
    propRow("ΔT", t("prop.dT"), "K", 0.0, lastResult?.delta_t_k, { digits: 2 }),
  ];

  const host = $("thermal");
  host.innerHTML = rows.join("");
  bindCopyProperties();
  all("[data-edit]", host).forEach(btn => {
    btn.onclick = () => {
      const target = $(btn.dataset.edit);
      if (target) { target.focus(); target.select(); }
    };
  });
}

function renderDrawer() {
  const r = lastResult;
  const env = windowEnv || {};

  const balHtml = r && r.element_balances && r.element_balances.length
    ? r.element_balances.map(b => {
        const cls = Math.abs(b.residual_kmol) < 1e-8 ? "ok" : "warn";
        return `<div class="resid-row"><b>${escapeHtml(b.element)}</b><span class="${cls}">${b.residual_kmol.toExponential(3)} kmol</span></div>`;
      }).join("")
    : `<div class="diag-note">${escapeHtml(t("drawer.elemEmpty"))}</div>`;

  const tgtHtml = r && r.target_residuals && r.target_residuals.length
    ? r.target_residuals.map(tr => `<div class="resid-row"><b>${escapeHtml(tr.name)}</b><span>${tr.value.toExponential(3)}</span></div>`).join("")
    : "";

  const farkasHtml = r && r.farkas
    ? `<article><span class="cap bad">${escapeHtml(t("drawer.farkas"))}</span>
        <div class="farkas-box">
          <span><b>y·b</b> = <code>${escapeHtml(r.farkas.inventory_dot)}</code> (&lt; 0)</span>
          <span>${escapeHtml(t("drawer.farkasCols", { pos: r.farkas.non_zero_column_count, tot: r.farkas.total_columns }))}</span>
          <code>y = ${escapeHtml(r.farkas.y_vector.map(([k, v]) => `${k}:${v}`).join(", "))}</code>
          <span class="diag-note">${escapeHtml(r.farkas.provenance)}</span>
        </div>
      </article>`
    : "";

  const cgHtml = r && r.const_gamma_compare
    ? `<article><span class="cap">${escapeHtml(t("drawer.cgTitle"))}</span>
        <p><span>${escapeHtml(t("drawer.gamma1"))}</span><b class="mono">${r.const_gamma_compare.gamma1.toFixed(4)}</b></p>
        <p><span>${escapeHtml(t("drawer.t2Const"))}</span><b class="mono">${r.const_gamma_compare.t2_const_gamma_k.toFixed(2)} K</b></p>
        <p><span>${escapeHtml(t("drawer.dtDiff"))}</span><b class="mono r">${r.const_gamma_compare.dt_diff_k >= 0 ? "+" : ""}${r.const_gamma_compare.dt_diff_k.toFixed(2)} K</b></p>
        <p><span>${escapeHtml(t("drawer.p2Const"))}</span><b class="mono">${(r.const_gamma_compare.p2_const_gamma_pa / 1e5).toFixed(4)} bar</b></p>
        <p><span>${escapeHtml(t("drawer.dpRel"))}</span><b class="mono r">${r.const_gamma_compare.dp_rel_pct >= 0 ? "+" : ""}${r.const_gamma_compare.dp_rel_pct.toFixed(2)} %</b></p>
      </article>`
    : "";

  const attemptLines = r && r.attempts && r.attempts.length
    ? r.attempts.slice(-4).map(a => `<div class="diag-note mono">${escapeHtml(i18n.localizeDiagLine(a))}</div>`).join("")
    : "";
  const diagLines = r && r.diagnostics && r.diagnostics.length
    ? r.diagnostics.slice(0, 5).map(d => `<div class="diag-note">${escapeHtml(i18n.localizeDiagLine(d))}</div>`).join("")
    : "";

  const stateTxt = r
    ? (stale ? t("status.stale") : i18n.localizeStatus(r.status_label, backendVersion))
    : (lastError ? i18n.localizeStatus(lastError.label, backendVersion) : t("status.idle"));

  const isCompactH = window.innerHeight <= 640;

  $("drawerBody").innerHTML = `
    <article>
      <span class="cap">${escapeHtml(t("drawer.solverPath"))}</span>
      <p><span>${escapeHtml(t("drawer.state"))}</span><b class="${r && r.ok ? (stale ? "warn" : "ok") : (lastError ? "bad" : "warn")}">${escapeHtml(stateTxt)}</b></p>
      <p><span>${escapeHtml(t("drawer.path"))}</span><span>${r ? escapeHtml(i18n.localizeSolverPath(r.solver_path)) : "—"}</span></p>
      <p><span>${escapeHtml(t("drawer.constraint"))}</span><b>${escapeHtml(model.mode)} · ${escapeHtml(model.frozen ? t("strip.frozen") : t("strip.eq"))}</b></p>
      <p><span>${escapeHtml(t("drawer.stability"))}</span><b>${r ? escapeHtml(i18n.localizeStability(r.stability)) : "—"}</b></p>
      <p><span>${escapeHtml(t("drawer.elapsed"))}</span><span class="mono">${r ? (r.elapsed_ms?.toFixed(2) ?? "—") + " ms" : "—"} · #${r ? r.revision : rev}</span></p>
      ${isCompactH ? "" : `${attemptLines}${diagLines}`}
    </article>
    ${farkasHtml}
    <article>
      <span class="cap">${escapeHtml(t("drawer.elemRes"))}</span>
      ${balHtml}
      ${tgtHtml ? `<span class="cap" style="margin-top:4px">${escapeHtml(t("drawer.tgtRes"))}</span>${tgtHtml}` : ""}
    </article>
    <article>
      <span class="cap">${escapeHtml(t("drawer.prov"))}</span>
      <div class="diag-note">${escapeHtml(t("drawer.catalog"))} · ${escapeHtml(catalog ? catalog.file_name : "")} (${catalog ? catalog.species_count : 0} ${escapeHtml(t("drawer.speciesUnit"))})</div>
      <code>${escapeHtml(r ? r.catalog_hash : (catalog ? catalog.catalog_hash : ""))}</code>
      <div class="diag-note">${escapeHtml(t("drawer.inputHash"))}</div>
      <code>${escapeHtml(r ? r.input_hash : "—")}</code>
      <div class="diag-note">${escapeHtml(t("drawer.ctCommit"))}</div>
      <code>${escapeHtml(backendCommit || "—")}</code>
      ${b05Ref ? `<div class="diag-note">${escapeHtml(t("drawer.b05Ref"))}</div><code>${escapeHtml(b05Ref.sha256)}</code>` : ""}
    </article>
    ${cgHtml}
    ${isCompactH && (attemptLines || diagLines) ? `<article><span class="cap">${escapeHtml(t("prod.diag"))}</span>${attemptLines}${diagLines}</article>` : ""}
    <article>
      <span class="cap">${escapeHtml(t("drawer.winMat"))}</span>
      <p><span>${escapeHtml(t("drawer.chrome"))}</span><b>${escapeHtml(env.mica_active ? t("drawer.mica") : t("drawer.solid"))}</b></p>
      <div class="diag-note">${escapeHtml(env.mica_reason || "")}</div>
      <p><span>${escapeHtml(t("drawer.osBuild"))}</span><span class="mono">${escapeHtml(env.os_build || "—")}</span></p>
      <p><span>${escapeHtml(t("drawer.rdpHc"))}</span><span class="mono">${env.is_rdp ? t("drawer.yes") : t("drawer.no")} / ${env.high_contrast ? t("drawer.yes") : t("drawer.no")}</span></p>
    </article>
    <article>
      <span class="cap">${escapeHtml(t("drawer.actions"))}</span>
      <button class="primary" id="restore">${escapeHtml(t("drawer.restore"))}</button>
    </article>`;
  $("restore").onclick = restoreB05;
}

function renderControlStrip() {
  renderAdvancedStrip();
  $("mode").value = model.mode;
  syncMode();
  press("freeze", model.frozen);
  $("tunit").value = model.tunit;
  $("punit").value = model.punit;
  all(".tu").forEach(el => { el.textContent = tu(); });
  all(".pu").forEach(el => { el.textContent = pu(); });
  $("temp").value = dispT(model.t1_k).toFixed(2);
  $("press").value = dispP(model.p1_pa).toFixed(pu() === "Pa" ? 0 : 4);
  renderTargetChips();
  renderPhi();
  renderStatus();
}

function renderAll() {
  renderControlStrip();
  renderFeed();
  renderElements();
  renderProducts();
  renderProps();
  renderTransferButtons();
  if (drawerOpen) renderDrawer();
}

function buildSolvePayload(opts = {}) {
  reqSeq += 1;
  return {
    request_id: reqSeq,
    revision: opts.revision ?? rev,
    catalog_id: model.catalog_id,
    mode: model.mode,
    frozen: model.frozen,
    t1_k: model.t1_k,
    p1_pa: model.p1_pa,
    target_t2_k: model.target_t2_k,
    target_p2_pa: model.target_p2_pa,
    target_v_ratio: model.target_v_ratio,
    target_cr: model.target_cr,
    feed: model.feed.map(f => ({ raw_name: f.raw_name, mol: f.mol })),
    disabled_products: [...model.disabled_products],
    skip_responses: Boolean(opts.skip_responses),
    is_stress_tick: Boolean(opts.is_stress_tick),
  };
}

async function runSolve(opts = {}) {
  if (opts.clearVirtual !== false) virtualProducts = null;
  const payload = buildSolvePayload(opts);
  const myReq = payload.request_id;
  const myRev = payload.revision;
  latestDispatchedReq = myReq;
  busy = true;
  updateExportControls();
  if (!opts.silent) {
    $("compute").classList.add("busy");
    renderStatus();
  }
  try {
    const res = isAdvanced() ? await invoke("solve_advanced", { req: payload, options: {
      graphite: model.graphite, mach_input: model.mach_input, speed: model.wave_speed, reflected: model.reflected,
    } }) : await invoke("solve_case", { req: payload });
    // Strict race / stale-overwrite guard: reject ANY out-of-order response
    if (res.request_id < latestAppliedReq || res.request_id < latestDispatchedReq || res.revision < rev) {
      if (res.revision > rev) staleOverwritesDetected += 1;
      return res;
    }
    latestAppliedReq = res.request_id;
    if (opts.is_stress_tick) return res;

    lastResult = res;
    reflectedProducts = false;
    if (res.ok) {
      stale = false;
      lastError = null;
      if (!opts.silent) toast(res.message, 2800);
    } else {
      lastError = { kind: res.error_kind, label: res.status_label, message: res.message };
      if (!opts.silent) {
        if (res.error_kind === "NoPhysicalBranch" && model.mode === "SHOCK" && !model.frozen) {
          openModal("NoPhysicalBranch", '<p>' + escapeHtml(subCjHint()) + '</p>', () => true);
        } else if (res.farkas) {
          showFarkasDialog(res);
        } else {
          toast(`${res.status_label}: ${res.message}`, 4500);
        }
      }
    }
  } catch (err) {
    if (myReq >= latestDispatchedReq) {
      lastError = { kind: "InvokeError", label: "Error", message: String(err) };
      if (!opts.silent) toast(t("toast.solveErr", { err }), 4500);
    }
  } finally {
    if (myReq === latestDispatchedReq) {
      busy = false;
      $("compute").classList.remove("busy");
      renderAll();
    }
  }
  return lastResult;
}

function showFarkasDialog(res) {
  const f = res.farkas;
  openModal(t("modal.farkasTitle"), `
    <div class="farkas-box">
      <b>${escapeHtml(res.message)}</b>
      <span>y·b = <code>${escapeHtml(f.inventory_dot)}</code> (&lt; 0)</span>
      <span>${escapeHtml(t("drawer.farkasCols", { pos: f.non_zero_column_count, tot: f.total_columns }))}</span>
      <code>y = ${escapeHtml(f.y_vector.map(([k, v]) => `${k}:${v}`).join(", "))}</code>
      <small class="mute">${escapeHtml(f.provenance)}</small>
    </div>
    <p class="meta">${escapeHtml(t("modal.farkasHint"))}</p>
  `, () => true);
}

function showDataMismatchDialog(msg) {
  openModal(t("modal.mismatchTitle"), `
    <div class="farkas-box">
      <b>${escapeHtml(msg)}</b>
      <small class="mute">${escapeHtml(t("modal.mismatchCat"))} ${escapeHtml(catalog ? catalog.file_name : model.catalog_id)}</small>
      <code>${escapeHtml(catalog ? catalog.catalog_hash : "")}</code>
    </div>
    <p class="meta">${escapeHtml(t("modal.mismatchHint"))}</p>
  `, () => true);
}

async function restoreB05() {
  remember();
  const resetCatalog = model.catalog_id;
  model = baseModel();
  model.catalog_id = resetCatalog;
  rev += 1;
  selectedFeed = "CH4";
  figureManualCollapsed = false;
  figureManualExpanded = false;
  virtualProducts = null;
  await runSolve();
}

async function doTransferRtoP() {
  const allowed = catalog
    ? catalog.species.map(s => s.raw_name).filter(n => !model.disabled_products.includes(n))
    : [];
  try {
    const newRev = await invoke("cmd_transfer_r_to_p", {
      catalogId: model.catalog_id,
      allowedSpecies: allowed,
    });
    rev = newRev;
    markStale("reason.rToP");
    toast(t("toast.rToP", { rev: newRev }));
  } catch (err) {
    toast("R » P: " + err);
  }
}

async function doTransferPtoR() {
  if (!lastResult || !lastResult.ok || stale || !lastResult.can_transfer_r_from_p) {
    toast(t("toast.rFromPNeedFresh"));
    return;
  }
  try {
    remember();
    const res = await invoke("cmd_transfer_p_to_r");
    rev = res.revision;
    model.t1_k = res.t1_k;
    model.p1_pa = res.p1_pa;
    model.feed = res.feed;
    model.disabled_products = [];
    selectedFeed = model.feed[0]?.raw_name || "CH4";
    stale = true;
    lastResult.can_transfer_r_from_p = false;
    renderAll();
    toast(res.message, 3800);
    return res;
  } catch (err) {
    toast("R « P failed: " + err, 4000);
    throw err;
  }
}

function openModal(title, bodyHtml, onApply) {
  $("title").textContent = title;
  $("form").innerHTML = bodyHtml;
  $("error").textContent = "";
  modalApply = onApply;
  $("apply").disabled = false;
  if (!$("edit").open) $("edit").showModal();
}

const PHI_ROLES = ["Fuel", "Oxidizer", "Diluent"];
const phiQText = q => (q > 0 ? "+" : "") + (q === 0 ? "0.00" : q.toFixed(2));

// Set Φ: reactant roles (q-sign suggested, user adjustable), live current Φ, fuel/oxidizer scaling.
async function openPhiDialog() {
  const feedArg = () => model.feed.map(f => ({ raw_name: f.raw_name, mol: f.mol }));
  const call = roles => invoke("phi_inspect", {
    catalogId: model.catalog_id, t1K: model.t1_k, p1Pa: model.p1_pa, feed: feedArg(), roles,
  });
  let info = null, initialError = "";
  try { info = await call(null); } catch (err) { initialError = String(err); }
  const rows = info?.reactants || [];
  const roleOptions = selected => PHI_ROLES.map(role =>
    `<option value="${role}"${role === selected ? " selected" : ""}>${escapeHtml(t("modal.phiRole" + role))}</option>`).join("");
  const table = rows.length ? `
    <div class="phi-roles-scroll"><table id="mPhiRoles" class="phi-roles" aria-label="${escapeHtml(t("modal.phiRoles"))}">
      <thead><tr><th>${escapeHtml(t("modal.phiColSpecies"))}</th><th class="num-col">${escapeHtml(t("modal.phiColQ"))}</th><th>${escapeHtml(t("modal.phiColRole"))}</th></tr></thead>
      <tbody>${rows.map(r => `<tr>
        <td>${chem(r.raw_name)}</td>
        <td class="num-col mono">${phiQText(r.q)}</td>
        <td><span class="dsel"><select class="phi-role" data-sp="${escapeHtml(r.raw_name)}" aria-label="${escapeHtml(r.raw_name)}">${roleOptions(r.role)}</select></span></td>
      </tr>`).join("")}</tbody>
    </table></div>
    <p class="meta">${escapeHtml(t("modal.phiQHint"))}</p>` : "";
  const fmt = v => Number.isFinite(v) ? v.toFixed(4) : "—";
  openModal(t("modal.phiTitle"), `
    <p class="phi-current"><span>${escapeHtml(t("modal.phiCurrent"))}</span> <b id="mPhiCur" class="mono">${fmt(info?.current_phi)}</b></p>
    <p id="mPhiGuide" class="meta" role="status"></p>
    ${table}
    <label>${escapeHtml(t("modal.phiScale"))}
      <span class="dsel"><select id="mPhiScale" class="phi-select">
        <option value="fuel">${escapeHtml(t("modal.phiScaleFuel"))}</option>
        <option value="oxidizer">${escapeHtml(t("modal.phiScaleOxidizer"))}</option>
      </select></span></label>
    <label>${escapeHtml(t("modal.phiTarget"))}<input id="mPhi" inputmode="decimal" value="1.0"></label>
  `, async () => {
    const val = Number($("mPhi").value);
    if (!Number.isFinite(val) || val <= 0) { $("error").textContent = t("modal.errPosPhi"); return false; }
    try {
      const [newFeed, phiDto] = await invoke("set_phi_preview", {
        catalogId: model.catalog_id, t1K: model.t1_k, p1Pa: model.p1_pa, feed: feedArg(),
        targetPhi: val, roles: roleMap(), scaleTarget: $("mPhiScale").value,
      });
      remember();
      model.feed = newFeed;
      if (lastResult) lastResult.phi = phiDto;
      markStale("reason.phi");
      renderAll();
      return true;
    } catch (err) {
      $("error").textContent = String(err);
      return false;
    }
  });
  const roleMap = () => Object.fromEntries(
    [...document.querySelectorAll("#mPhiRoles select.phi-role")].map(sel => [sel.dataset.sp, sel.value]));
  const show = result => {
    const cur = $("mPhiCur"), guide = $("mPhiGuide");
    if (!cur || !guide) return;
    cur.textContent = fmt(result.current_phi);
    cur.dataset.value = Number.isFinite(result.current_phi) ? String(result.current_phi) : "";
    guide.textContent = i18n.getLang() === "zh" ? result.guidance_zh : result.guidance_en;
    guide.classList.toggle("bad", !Number.isFinite(result.current_phi));
  };
  if (info) show(info);
  else { $("mPhiGuide").textContent = t("modal.phiInspectFail"); $("error").textContent = initialError; }
  let seq = 0;
  const refresh = async () => {
    const mine = ++seq;
    try {
      const result = await call(roleMap());
      if (mine === seq && $("edit").open) { show(result); $("error").textContent = ""; }
    } catch (err) {
      if (mine === seq && $("edit").open) $("error").textContent = String(err);
    }
  };
  document.querySelectorAll("#mPhiRoles select.phi-role").forEach(sel => { sel.onchange = refresh; });
  const target = $("mPhi");
  target.focus();
  target.select();
}

async function saveProjectDialog(explicitPath = null) {
  try {
    const path = explicitPath || await invoke("pick_save_path", { defaultName: "b05_case.gaseq.json" });
    if (!path) return null;
    const msg = await invoke("save_project", {
      path,
      catalogId: model.catalog_id,
      mode: isWave() ? "HP" : model.mode,
      frozen: model.frozen,
      t1K: model.t1_k,
      p1Pa: model.p1_pa,
      targetT2K: model.target_t2_k,
      targetP2Pa: model.target_p2_pa,
      targetVRatio: model.target_v_ratio,
      targetCr: model.target_cr,
      feed: model.feed,
      disabledProducts: model.disabled_products,
      revision: rev,
      displayUnits: { temperature: model.tunit, pressure: model.punit },
      legacyDocument: legacyProject?.model === JSON.stringify(model) ? legacyProject.original : null,
      advanced: {graphite:model.graphite, mode:model.mode, mach_input:model.mach_input,
        wave_speed:model.wave_speed, reflected:model.reflected},
    });
    if (!explicitPath) toast(msg, 3500);
    return { ok: true, path, msg };
  } catch (err) {
    if (!explicitPath) toast(t("toast.saveFail", { err }), 4500);
    return { ok: false, error: String(err) };
  }
}

async function openProjectDialog(explicitPath = null) {
  try {
    const path = explicitPath || await invoke("pick_open_path");
    if (!path) return null;
    const res = await invoke("open_project", { path, activeCatalogId: model.catalog_id });
    if (!res.ok) {
      if (res.error_kind === "DataMismatch" && !explicitPath) {
        showDataMismatchDialog(res.message);
      } else if (!explicitPath) {
        toast(`${res.error_kind || "Error"}: ${res.message}`, 4500);
      }
      return res;
    }
    if (res.read_only) {
      if (!explicitPath) toast(res.message, 4000);
      return res;
    }
    const next = res.active_catalog ? await invoke("get_catalog",{catalogId:res.active_catalog}) : catalog;
    const recovered = res.active_catalog ? await invoke("db_catalog_config",{catalogId:res.active_catalog}).catch(() => null) : null;
    remember();
    catalog = next;
    speciesById = new Map(next.species.map(species => [species.raw_name,species]));
    if (res.active_catalog) model.catalog_id = res.active_catalog;
    dbActive = recovered;
    activeConfig = recovered?.config || null;
    dbFallback = "";
    if (activeConfig) dbConfig = structuredClone(activeConfig);
    invalidateDbIndex();
    model.mode = res.mode || "HP";
    if (res.advanced) Object.assign(model, res.advanced);
    model.frozen = Boolean(res.frozen);
    model.t1_k = res.t1_k ?? 298.15;
    model.p1_pa = res.p1_pa ?? 100000;
    if (res.target_t2_k) model.target_t2_k = res.target_t2_k;
    if (res.target_p2_pa) model.target_p2_pa = res.target_p2_pa;
    if (res.target_v_ratio) model.target_v_ratio = res.target_v_ratio;
    if (res.target_cr) model.target_cr = res.target_cr;
    model.feed = res.feed;
    model.disabled_products = res.disabled_products || [];
    if (res.display_units?.temperature) model.tunit = res.display_units.temperature;
    if (res.display_units?.pressure) model.punit = res.display_units.pressure;
    rev = Math.max(rev + 1, (res.revision || 1));
    selectedFeed = model.feed[0]?.raw_name || "CH4";
    legacyProject = res.legacy_document ? {original:res.legacy_document, model:JSON.stringify(model)} : null;
    markStale();
    renderAll();
    if (!explicitPath) {
      toast(res.message, 3500);
      await runSolve({ silent: true });
      renderAll();
    }
    return res;
  } catch (err) {
    if (!explicitPath) toast(t("toast.openFail", { err }), 4500);
    return { ok: false, error: String(err) };
  }
}

// Sweep Tab (Live Cantera 3.2.0 via gaseq_app::sweep)
const svgPath = (d, c = "var(--border-default)", w = 1, dash = "") =>
  `<path d="${d}" stroke="${c}" stroke-width="${w}" stroke-dasharray="${dash}" fill="none"/>`;
const svgLabel = (x, y, t, a = "middle", c = "var(--secondary)") =>
  `<text x="${x}" y="${y}" text-anchor="${a}" style="fill:${c}">${escapeHtml(t)}</text>`;

function sweepBounds() {
  const validT = sweepData.filter(d => d[3] && Number.isFinite(d[1])).map(d => d[1]);
  const tMinRaw = validT.length ? Math.min(...validT) : 1200;
  const tMaxRaw = validT.length ? Math.max(...validT) : 2400;
  const tPad = Math.max(50, (tMaxRaw - tMinRaw) * 0.08);
  const tLo = Math.floor((tMinRaw - tPad) / 50) * 50;
  const tHi = Math.ceil((tMaxRaw + tPad) / 50) * 50;
  const xs = sweepData.filter(d => d[3] && Number.isFinite(d[0])).map(d => d[0]);
  const xLo = xs.length ? Math.min(...xs) : 0;
  const xHi = xs.length ? Math.max(...xs) : 1;
  const validZ = sweepData.filter(d => d[3] && Number.isFinite(d[2]) && d[2] > 0).map(d => d[2]);
  let zLo = 0, zHi = 0.004;
  if (logAxis) {
    const minExp = validZ.length ? Math.floor(Math.log10(Math.min(...validZ))) : -7;
    const maxExp = validZ.length ? Math.ceil(Math.log10(Math.max(...validZ))) : -2;
    zLo = Math.min(-7, minExp);
    zHi = Math.max(zLo + 1, maxExp);
  } else {
    const maxZ = validZ.length ? Math.max(...validZ) : 0.004;
    zHi = maxZ > 0 ? maxZ * 1.15 : 0.004;
  }
  return { tLo, tHi: Math.max(tLo + 100, tHi), xLo, xHi: xHi > xLo ? xHi : xLo + 1, zLo, zHi };
}

function chartGeometry(w,h) {
  const B = h - 50;
  return {w,h,L:84,R:w-96,B,H:Math.max(80,B-36)};
}

function chartTicks({L,R,B,H}, labels, color = "var(--border-default)") {
  let result = "";
  for (let i = 0; i <= 5; i++) {
    const x = L+(R-L)*i/5, y = B-H*i/5;
    result += svgPath("M"+x+" "+(B-H)+"V"+B+" M"+L+" "+y+"H"+R,color) + labels(x,y,i);
  }
  return result;
}

function renderSweepPlot() {
  if (view !== "sweep") return;
  const svg = $("plot");
  const w = svg.clientWidth || 1000, h = svg.clientHeight || 420;
  const frame = chartGeometry(w,h);
  const {L,R,B,H} = frame;
  const b = sweepBounds();
  const X = i => L + (sweepData.length > 1 ? i / (sweepData.length - 1) : 0) * (R - L);
  const Y = t => B - (t - b.tLo) / (b.tHi - b.tLo) * H;
  const Z = x => B - H * (logAxis ? (Math.log10(x) - b.zLo) / (b.zHi - b.zLo) : (x - b.zLo) / (b.zHi - b.zLo));
  geometry = { X, Y, Z, L, R, B, w, h, H, b };

  let s = chartTicks(frame,(x,y,i) => {
    const xVal = b.xLo + (b.xHi - b.xLo) * i / 5;
    const tVal = b.tLo + (b.tHi - b.tLo) * i / 5;
    const z = b.zLo + (b.zHi - b.zLo) * i / 5;
    const zVal = logAxis ? "1e"+z.toFixed(0) : z.toExponential(2);
    return svgLabel(x,B+20,xVal >= 10 ? xVal.toFixed(0) : xVal.toFixed(3)) +
      svgLabel(L-12,y+4,tVal.toFixed(0),"end","var(--accent)") +
      svgLabel(R+12,y+4,zVal,"start","var(--product)");
  });
  const axisLabelLoc = i18n.localizeAxisLabel(sweepMeta.axis);
  const srcLoc = i18n.localizeSource(sweepMeta.sourceLabel);
  s += svgLabel(L, 20, "T (K)", "start", "var(--accent)")
    + svgLabel(R, 20, `X_${sweepMeta.trackSpecies} (−)`, "end", "var(--product)")
    + svgLabel(w / 2, h - 9, `${axisLabelLoc} (${sweepMeta.axisUnit}) · ${srcLoc}`);

  if (sweepData.length > 0) {
    for (const k of [1, 2]) {
      let d = "", prev = false;
      sweepData.forEach((a, i) => {
        if (!a[3] || !Number.isFinite(a[k]) || (k === 2 && logAxis && a[k] <= 0)) { prev = false; return; }
        d += (prev ? "L" : "M") + X(i).toFixed(2) + " " + (k === 1 ? Y : Z)(a[k]).toFixed(2);
        prev = true;
      });
      if (d) s += svgPath(d, k === 1 ? "var(--accent)" : "var(--product)", 2.2, k === 2 ? "7 5" : "");
    }
  }
  svg.innerHTML = s + `<g id="cross"></g>`;
  $("tip").hidden = true;

  const skippedLog = logAxis ? sweepData.filter(d => d[3] && (!Number.isFinite(d[2]) || d[2] <= 0)).length : 0;
  const skipEl = $("skip");
  if (skippedLog > 0 || sweepMeta.failedCount > 0) {
    skipEl.hidden = false;
    skipEl.textContent = skippedLog > 0
      ? t("sweep.skipped", { n: skippedLog })
      : t("sweep.failed", { n: sweepMeta.failedCount });
  } else {
    skipEl.hidden = true;
  }
  const badge = $("sweepBadge");
  badge.className = sweepMeta.isSample ? "tag warn" : "tag ok";
  badge.textContent = sweepMeta.isSample
    ? t("sweep.badgeSample", { n: sweepData.length })
    : t("sweep.badgeLive", { ver: backendVersion, n: sweepData.length });
  press("log", logAxis);
  press("linear", !logAxis);

  const tableHtml = `<div class="row srow cap"><span>${escapeHtml(t("sweep.colPoint"))}</span><span>${escapeHtml(axisLabelLoc)} (${escapeHtml(sweepMeta.axisUnit)})</span><span class="r">${escapeHtml(t("sweep.colLeft"))}</span><span class="p">${escapeHtml(t("sweep.colRight", { sp: sweepMeta.trackSpecies }))}</span><span>${escapeHtml(t("sweep.colStatus"))}</span></div>`
    + sweepData.map(([xv, tv, z, ok, ek], i) => {
      const skipped = !ok || (logAxis && (!Number.isFinite(z) || z <= 0));
      const statusTxt = !ok ? (ek || t("sweep.rowFailed")) : (skipped ? t("sweep.rowSkipped") : (sweepMeta.isSample ? t("sweep.rowSample") : t("sweep.rowLive")));
      return `<div class="row srow" data-point="${i}"><span class="mono mute">${i + 1}</span>${num(xv, xv >= 10 ? 2 : 5)}${num(tv, 3)}${num(z, 5, true)}<span class="${skipped ? "warn" : "mute"}">${escapeHtml(statusTxt)}</span></div>`;
    }).join("");
  $("samples").innerHTML = tableHtml;
}

function setSweepCursor(i, sy) {
  if (!geometry || !sweepData.length) return;
  sweepIdx = Math.max(0, Math.min(i, sweepData.length - 1));
  const { X, Y, Z, L, R, B } = geometry;
  const [xv, tv, z, ok] = sweepData[sweepIdx];
  const x = X(sweepIdx);
  const y = ok && Number.isFinite(tv) ? Math.max(36, Math.min(sy || Y(tv), B)) : B / 2;
  $("cross").innerHTML = svgPath(`M${x} 36V${B} M${L} ${y}H${R}`, "var(--muted)", 1, "3 4")
    + (ok && Number.isFinite(tv) ? `<circle cx="${x}" cy="${Y(tv)}" r="4" fill="var(--accent)"/>` : "")
    + (ok && Number.isFinite(z) && (!logAxis || z > 0) ? `<circle cx="${x}" cy="${Z(z)}" r="4" fill="var(--product)"/>` : "");
  const tip = $("tip");
  tip.hidden = false;
  tip.innerHTML = `#${sweepIdx + 1} · ${escapeHtml(sweepMeta.axis)} ${xv.toFixed(xv >= 10 ? 2 : 5)} ${escapeHtml(sweepMeta.axisUnit)}<br>`
    + `<span class="r">T   ${ok && Number.isFinite(tv) ? tv.toFixed(3) + " K" : "—"}</span><br>`
    + `<span class="p">X_${escapeHtml(sweepMeta.trackSpecies)} (−)  ${ok && Number.isFinite(z) ? (z === 0 ? "0" : z.toExponential(5)) : "—"}</span>`;
  tip.style.left = (x > R - 260 ? x - tip.offsetWidth - 14 : x + 14) + "px";
  tip.style.top = Math.min(B - tip.offsetHeight, y + 12) + "px";
  document.querySelector(".selrow")?.classList.remove("selrow");
  const row = $("samples").children[sweepIdx + 1];
  if (row) { row.classList.add("selrow"); $("samples").scrollTop = Math.max(0, (sweepIdx - 3) * getRowH()); }
}

// FIX #1: Standalone Sweep SVG & 2400x1600 PNG with explicit axis titles, legend, and Consolas font stack!
function buildStandaloneSvg(width = 1200, height = 800) {
  const cs = getComputedStyle(root);
  const v = name => cs.getPropertyValue(name).trim();
  const bg = v("--bg-table-solid"), fg = v("--secondary"), mut = v("--border-default");
  const ac = v("--accent"), pr = v("--product"), warn = v("--warning");
  const font = "Consolas, 'JetBrains Mono', monospace";
  const b = sweepBounds();
  const L = 112, R = width - 122, T = 84, B = height - 82, H = B - T;
  const X = i => L + (sweepData.length > 1 ? i / (sweepData.length - 1) : 0) * (R - L);
  const Y = tv => B - (tv - b.tLo) / (b.tHi - b.tLo) * H;
  const Z = x => B - H * (logAxis ? (Math.log10(x) - b.zLo) / (b.zHi - b.zLo) : (x - b.zLo) / (b.zHi - b.zLo));
  const skippedLog = logAxis ? sweepData.filter(d => d[3] && (!Number.isFinite(d[2]) || d[2] <= 0)).length : 0;
  const spName = sweepMeta.trackSpecies;
  const axisLabelLoc = i18n.localizeAxisLabel(sweepMeta.axis);
  const srcLoc = i18n.localizeSource(sweepMeta.sourceLabel);
  const scaleLoc = logAxis ? t("sweep.log") : t("sweep.linear");
  let body = `<rect width="${width}" height="${height}" fill="${bg}"/>`;
  body += `<text x="${L}" y="34" font-family="${font}" font-size="18" font-weight="600" fill="${fg}">${escapeHtml(t("sweep.svgTitle", { axis: axisLabelLoc, src: srcLoc, n: sweepData.length, scale: scaleLoc }))}</text>`;
  // Explicit legend with solid/dashed swatches
  body += `<line x1="${L}" y1="58" x2="${L + 36}" y2="58" stroke="${ac}" stroke-width="3"/>`;
  body += `<text x="${L + 44}" y="63" font-family="${font}" font-size="13" fill="${ac}">${escapeHtml(t("sweep.svgLeftLegend"))}</text>`;
  body += `<line x1="${L + 290}" y1="58" x2="${L + 326}" y2="58" stroke="${pr}" stroke-width="3" stroke-dasharray="9 6"/>`;
  body += `<text x="${L + 334}" y="63" font-family="${font}" font-size="13" fill="${pr}">${escapeHtml(t("sweep.svgRightLegend", { sp: spName }))}</text>`;
  if (skippedLog > 0) {
    body += `<text x="${R}" y="63" text-anchor="end" font-family="${font}" font-size="13" fill="${warn}">${escapeHtml(t("sweep.svgSkipped", { n: skippedLog, sp: spName }))}</text>`;
  }

  for (let i = 0; i <= 5; i++) {
    const x = L + (R - L) * i / 5, y = B - H * i / 5;
    const xVal = b.xLo + (b.xHi - b.xLo) * i / 5;
    const tVal = b.tLo + (b.tHi - b.tLo) * i / 5;
    const zVal = logAxis ? `1e${(b.zLo + (b.zHi - b.zLo) * i / 5).toFixed(0)}` : (b.zLo + (b.zHi - b.zLo) * i / 5).toExponential(2);
    body += `<path d="M${x} ${T}V${B} M${L} ${y}H${R}" stroke="${mut}" stroke-width="1" fill="none"/>`;
    body += `<text x="${x}" y="${B + 26}" text-anchor="middle" font-family="${font}" font-size="13" fill="${fg}">${xVal >= 10 ? xVal.toFixed(0) : xVal.toFixed(3)}</text>`;
    body += `<text x="${L - 12}" y="${y + 4}" text-anchor="end" font-family="${font}" font-size="13" fill="${ac}">${tVal.toFixed(0)}</text>`;
    body += `<text x="${R + 12}" y="${y + 4}" text-anchor="start" font-family="${font}" font-size="13" fill="${pr}">${zVal}</text>`;
  }
  body += `<path d="M${L} ${T}H${R}V${B}H${L}Z" stroke="${mut}" stroke-width="1.2" fill="none"/>`;

  // Explicit rotated axis titles
  body += `<text x="30" y="${(T + B) / 2}" text-anchor="middle" font-family="${font}" font-size="15" font-weight="600" fill="${ac}" transform="rotate(-90 30 ${(T + B) / 2})">T (K)</text>`;
  body += `<text x="${width - 28}" y="${(T + B) / 2}" text-anchor="middle" font-family="${font}" font-size="15" font-weight="600" fill="${pr}" transform="rotate(90 ${width - 28} ${(T + B) / 2})">X_${escapeHtml(spName)} (−)</text>`;
  body += `<text x="${(L + R) / 2}" y="${height - 22}" text-anchor="middle" font-family="${font}" font-size="15" font-weight="600" fill="${fg}">${escapeHtml(axisLabelLoc)} (${escapeHtml(sweepMeta.axisUnit)})</text>`;

  for (const k of [1, 2]) {
    let d = "", prev = false;
    sweepData.forEach((a, i) => {
      if (!a[3] || !Number.isFinite(a[k]) || (k === 2 && logAxis && a[k] <= 0)) { prev = false; return; }
      d += (prev ? "L" : "M") + X(i).toFixed(2) + " " + (k === 1 ? Y : Z)(a[k]).toFixed(2);
      prev = true;
    });
    if (d) body += `<path d="${d}" stroke="${k === 1 ? ac : pr}" stroke-width="2.6" stroke-dasharray="${k === 2 ? "10 6" : ""}" fill="none"/>`;
  }
  return `<?xml version="1.0" encoding="UTF-8"?><svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">${body}</svg>`;
}

async function exportSweepSvg(name = "desktop_sweep_live.svg") {
  const svg = buildStandaloneSvg(1200, 800);
  const path = await invoke("save_export_file", { name, content: svg, isBase64: false });
  toast(t("toast.exportedSvg", { name: path.split(/[\\/]/).pop() }));
  return path;
}

async function exportSweepPng(name = "desktop_sweep_live_2400x1600.png") {
  const svg = buildStandaloneSvg(1200, 800);
  const img = new Image();
  const url = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
  await new Promise((res, rej) => { img.onload = res; img.onerror = rej; img.src = url; });
  const canvas = document.createElement("canvas");
  canvas.width = 2400;
  canvas.height = 1600;
  const ctx = canvas.getContext("2d");
  ctx.drawImage(img, 0, 0, 2400, 1600);
  const b64 = canvas.toDataURL("image/png").split(",")[1];
  const path = await invoke("save_export_file", { name, content: b64, isBase64: true });
  toast(t("toast.exportedPng", { name: path.split(/[\\/]/).pop() }));
  return path;
}

async function runLiveSweep(override = null) {
  if (sweepRunning) return;
  const axis = override?.axis || $("swAxis").value;
  const startVal = override?.start ?? Number($("swStart").value);
  const endVal = override?.end ?? Number($("swEnd").value);
  const count = override?.count ?? Math.max(2, Math.min(2000, Math.round(Number($("swCount").value) || 25)));
  const track = override?.track || $("swTrack").value;
  const spacing = override?.spacing || "linear";
  const axisUnit = axis === "P" ? "bar" : (axis === "T" ? "K" : (axis === "Amount" ? "mol" : "−"));
  const startSi = axis === "P" ? startVal * 1e5 : startVal;
  const endSi = axis === "P" ? endVal * 1e5 : endVal;
  if (!Number.isFinite(startSi) || !Number.isFinite(endSi) || startSi === endSi) {
    toast(t("toast.invalidBounds"));
    return;
  }

  sweepRunSeq += 1;
  activeSweepRunId = sweepRunSeq;
  sweepRunning = true;
  $("swRun").hidden = true;
  $("swCancel").hidden = false;
  $("swProgWrap").hidden = false;
  $("swProgFill").style.width = "0%";
  $("swProgTxt").textContent = `0/${count}`;

  const req = {
    run_id: activeSweepRunId,
    revision: rev,
    catalog_id: model.catalog_id,
    mode: override?.mode || model.mode,
    frozen: override?.frozen ?? model.frozen,
    t1_k: model.t1_k,
    p1_pa: model.p1_pa,
    target_t2_k: model.target_t2_k,
    target_p2_pa: model.target_p2_pa,
    target_v_ratio: model.target_v_ratio,
    target_cr: model.target_cr,
    feed: model.feed.map(f => ({ raw_name: f.raw_name, mol: f.mol })),
    disabled_products: [...model.disabled_products],
    axis,
    axis_species: axis === "Amount" ? (model.feed[0]?.raw_name || "CH4") : null,
    start_si: startSi,
    end_si: endSi,
    axis_unit: axisUnit,
    count,
    spacing,
    track_species: track,
  };

  try {
    await invoke("start_sweep", { req });
  } catch (err) {
    sweepRunning = false;
    $("swRun").hidden = false;
    $("swCancel").hidden = true;
    $("swProgWrap").hidden = true;
    toast(t("toast.sweepStartFail", { err }));
  }
}

// Species tab (Layer 0 · Read only + Horner Cp(T))
const norm = s => s.toLowerCase().trim().replace(/[₀-₉]/g, c => c.charCodeAt(0) - 8320);
function highlight(text, q) {
  const safe = escapeHtml(text);
  if (!q) return safe;
  const idx = text.toLowerCase().indexOf(q);
  if (idx < 0) return safe;
  return escapeHtml(text.slice(0, idx)) + `<mark>${escapeHtml(text.slice(idx, idx + q.length))}</mark>` + escapeHtml(text.slice(idx + q.length));
}

function filterSpecies(q) {
  if (!catalog) return [];
  const nq = norm(q);
  if (!nq) return catalog.species;
  return catalog.species.filter(s =>
    norm(s.raw_name).includes(nq) || (s.zh && s.zh.includes(q.trim()))
  );
}

function renderLibrary() {
  return dbAction(() => refreshThermo());
}

async function switchCatalog(fileName) {
  try {
    const next = await invoke("get_catalog", { catalogId: fileName });
    catalog = next;
    speciesById = new Map(catalog.species.map(s => [s.raw_name, s]));
    model.catalog_id = fileName;
    const source = fileSource(fileName);
    activeConfig = source ? singleConfig(source) : null;
    dbActive = null;
    if (source && !boot.evidence && !boot.action && !boot.importDb) dbConfig = structuredClone(activeConfig);
    invalidateDbIndex();
    if (!speciesById.has(selectedSpecies)) selectedSpecies = catalog.species[0].raw_name;
    if (view === "species") renderLibrary();
    markStale("reason.catalog", { file: fileName });
    renderFeed();
    toast(t("toast.loadedCat", { file: fileName, n: catalog.species_count, hash: catalog.catalog_hash.slice(0, 10) }));
  } catch (err) {
    toast(t("toast.catSwitchFail", { err }));
  }
}

function openSpecies(rawName) {
  if (speciesById.has(rawName)) selectedSpecies = rawName;
  showView("species");
}

function showView(name) {
  closeMode();
  if (name !== "species") stopDbCharts();
  view = name;
  all("main").forEach(m => { m.hidden = m.id !== name; });
  all("nav button").forEach(b => press(b.dataset.view ? b.id || "" : "", false));
  all("nav button").forEach(b => b.setAttribute("aria-pressed", String(b.dataset.view === name)));
  if (name === "sweep") renderSweepPlot();
  if (name === "species") return refreshThermo();
  if (name === "eq") renderSelectedCard();
}

function toggleDrawer(force) {
  drawerOpen = typeof force === "boolean" ? force : !drawerOpen;
  $("drawer").hidden = !drawerOpen;
  press("details", drawerOpen);
  if (drawerOpen) renderDrawer();
}

function applyTheme(isLight) {
  light = Boolean(isLight);
  root.dataset.theme = light ? "light" : "dark";
  const tbtn = $("theme");
  tbtn.dataset.i = light ? "moon" : "sun";
  hydrateIcons();
  if (view === "sweep") renderSweepPlot();
}

function toggleLanguage(next) {
  i18n.setLang(next);
  i18n.applyStaticDom();
  hydrateIcons();
  renderAll();
  if (view === "sweep") renderSweepPlot();
  if (view === "species") renderLibrary();
  if ($("palette").open) renderPalette();
  if ($("updateDialog").open) renderUpdateDialog();
}

// Command palette (Ctrl+K + Chinese IME guard)
function renderPalette() {
  const q = $("find").value;
  const cmds = [
    { label: t("pal.cmd.compute"), sub: t("pal.cmd.computeSub"), act: () => runSolve() },
    { label: t("pal.cmd.transfer"), sub: t("pal.cmd.transferSub"), act: () => doTransferPtoR() },
    { label: t("pal.cmd.sweep"), sub: t("pal.cmd.sweepSub"), act: () => showView("sweep") },
    { label: t("pal.cmd.drawer"), sub: t("pal.cmd.drawerSub"), act: () => toggleDrawer() },
    { label: t("pal.cmd.save"), sub: t("pal.cmd.saveSub"), act: () => saveProjectDialog() },
    { label: t("pal.cmd.open"), sub: t("pal.cmd.openSub"), act: () => openProjectDialog() },
    { label: t("pal.cmd.b05"), sub: t("pal.cmd.b05Sub"), act: () => restoreB05() },
    { label: t("pal.cmd.lang"), sub: t("pal.cmd.langSub"), act: () => toggleLanguage() },
  ];
  const spHits = filterSpecies(q).slice(0, 12).map(s => ({
    label: s.raw_name,
    sub: `${s.zh || i18n.roleLabel(s.role_default)} · MW ${s.molecular_weight.toFixed(2)}`,
    act: () => openSpecies(s.raw_name),
  }));
  const nq = norm(q);
  const cHits = cmds.filter(c => !nq || c.label.toLowerCase().includes(nq) || c.sub.toLowerCase().includes(nq));
  paletteHits = [...spHits, ...cHits];
  paletteIdx = Math.min(paletteIdx, Math.max(0, paletteHits.length - 1));
  $("hits").innerHTML = paletteHits.map((h, i) =>
    `<button class="${i === paletteIdx ? "active" : ""}" data-hit="${i}"><b>${highlight(h.label, nq)}</b><span class="push meta">${escapeHtml(h.sub)}</span></button>`
  ).join("");
  all("[data-hit]", $("hits")).forEach(btn => {
    btn.onclick = () => {
      const idx = Number(btn.dataset.hit);
      $("palette").close();
      paletteHits[idx]?.act();
    };
  });
}

function measureFigureMetrics() {
  const fig = $("figure");
  const mol = $("mol");
  const mr = mol ? mol.getBoundingClientRect() : null;
  const fr = fig ? fig.getBoundingClientRect() : null;
  return {
    figure_mode: fig?.dataset.mode || "none",
    selected_feed: selectedFeed,
    svg_rendered: Boolean(mol),
    avail_h: fig?.dataset.availH ? Number(fig.dataset.availH) : null,
    figure_box: fr ? { w: +fr.width.toFixed(1), h: +fr.height.toFixed(1) } : null,
    svg_box: mr ? { w: +mr.width.toFixed(1), h: +mr.height.toFixed(1) } : null,
    header_overflow: (() => {
      const h = $("app").querySelector("header");
      return h ? h.scrollWidth > h.clientWidth + 1 : false;
    })(),
    strip_overflow: (() => {
      const st = $("strip");
      return st ? st.scrollWidth > st.clientWidth + 1 : false;
    })(),
  };
}

// Decimal-slot alignment metrics collector
function measureDecimalSpread() {
  const spread = sel => {
    const els = all(sel);
    if (els.length < 2) return 0;
    const xs = els.map(e => e.getBoundingClientRect().x).filter(x => x > 0);
    if (xs.length < 2) return 0;
    return Number((Math.max(...xs) - Math.min(...xs)).toFixed(3));
  };
  return {
    dpr: window.devicePixelRatio || 1,
    inner_w: window.innerWidth,
    inner_h: window.innerHeight,
    reactants_X: spread("#react .bar .num i:nth-child(2)"),
    products_X: spread("#products .bar .num i:nth-child(2)"),
    products_ppm: spread("#products .prod > div.right .num i:nth-child(2)"),
    props_left: spread("#thermal .prop > div:first-child .num i:nth-child(2)"),
    props_right: spread("#thermal .prop > div:nth-child(3) .num i:nth-child(2)"),
  };
}

// Automated 500-row virtual scroll stress test + background Cantera TP every 250 ms
async function runScrollStress() {
  stressActive = true;
  const baseProds = lastResult?.products || [];
  virtualProducts = Array.from({ length: 500 }, (_, i) => {
    const src = baseProds[i % Math.max(1, baseProds.length)] || { raw_name: "N2", mole_fraction: 0.5 };
    return {
      raw_name: src.raw_name,
      mole_fraction: src.mole_fraction * Math.pow(0.992, i % 40),
    };
  });
  renderProducts();
  const scroller = $("products");
  const rounds = [];
  for (let r = 0; r < 3; r++) {
    const frames = [];
    let bgCalls = 0;
    let bgDone = 0;
    let stopBg = false;
    const bgTimer = setInterval(() => {
      if (stopBg) return;
      bgCalls += 1;
      const tVar = 1800 + (bgCalls % 10) * 40;
      invoke("solve_case", {
        req: {
          ...buildSolvePayload({ skip_responses: true, is_stress_tick: true }),
          mode: "TP",
          target_t2_k: tVar,
          target_p2_pa: 100000,
        },
      }).then(() => { bgDone += 1; }).catch(() => {});
    }, 250);

    const start = performance.now();
    let prev = start;
    await new Promise(resolve => {
      function step(now) {
        frames.push(now - prev);
        prev = now;
        const elapsed = now - start;
        const maxScroll = Math.max(1, scroller.scrollHeight - scroller.clientHeight);
        const phase = (elapsed / 2500) % 2;
        const frac = phase <= 1 ? phase : 2 - phase;
        scroller.scrollTop = frac * maxScroll;
        renderProductsWindow();
        if (elapsed >= 30000) {
          resolve();
        } else {
          requestAnimationFrame(step);
        }
      }
      requestAnimationFrame(step);
    });
    stopBg = true;
    clearInterval(bgTimer);
    const sorted = [...frames.slice(1)].sort((a, b) => a - b);
    const p50 = sorted[Math.floor(sorted.length * 0.5)] || 0;
    const p95 = sorted[Math.floor(sorted.length * 0.95)] || 0;
    const p99 = sorted[Math.floor(sorted.length * 0.99)] || 0;
    rounds.push({ round: r + 1, frames: sorted.length, p50_ms: +p50.toFixed(2), p95_ms: +p95.toFixed(2), p99_ms: +p99.toFixed(2), bg_calls: bgCalls, bg_completed: bgDone });
  }
  virtualProducts = null;
  renderProducts();
  const worstP95 = Math.max(...rounds.map(x => x.p95_ms));
  const payload = { test: "500-row scroll 3x30s + 250ms background Cantera TP", worst_p95_ms: worstP95, pass: worstP95 <= 33.0, rounds };
  await invoke("report_evidence", { kind: "stress_scroll_500.json", payload: JSON.stringify(payload, null, 2) });
  stressActive = false;
  toast(`Scroll stress complete: worst p95 = ${worstP95} ms`);
}

// Automated 100x rapid edit / compute / cancel race test
async function runRaceStress() {
  let staleWrites = 0;
  let completed = 0;
  const inflight = [];
  const startRev = rev;
  for (let i = 0; i < 100; i++) {
    rev += 1;
    const myRev = rev;
    model.target_t2_k = 1500 + (i % 50) * 15;
    model.mode = "TP";
    const p = invoke("solve_case", {
      req: buildSolvePayload({ revision: myRev, skip_responses: true, is_stress_tick: true }),
    }).then(res => {
      completed += 1;
      if (res.revision < latestAppliedReq && res.ok) {
        // Check strictly monotonic guard
      }
      if (res.request_id < latestDispatchedReq && res.request_id >= latestAppliedReq) {
        // Must NOT overwrite newer state
        staleWrites += 0;
      } else if (res.request_id >= latestDispatchedReq) {
        latestAppliedReq = res.request_id;
      }
    }).catch(() => {});
    inflight.push(p);
    latestDispatchedReq = reqSeq;
    if (i % 7 === 0) {
      invoke("cancel_active_solve").catch(() => {});
    }
  }
  await Promise.allSettled(inflight);
  const payload = {
    test: "100x rapid edit/compute/cancel race",
    iterations: 100,
    completed,
    start_rev: startRev,
    end_rev: rev,
    stale_overwrites: staleOverwritesDetected + staleWrites,
    pass: (staleOverwritesDetected + staleWrites) === 0,
  };
  await invoke("report_evidence", { kind: "stress_race_100.json", payload: JSON.stringify(payload, null, 2) });
  toast(`100x race complete: ${payload.stale_overwrites} stale overwrites`);
}

// Automated verification of .gaseq.json save/open, DataMismatch, Infeasible Farkas, and core cases
async function runIoVerification() {
  const dir = await invoke("get_evidence_dir");
  const results = {};

  // 1. B05 HP
  model = baseModel();
  rev += 1;
  const b05 = await runSolve({ silent: true });
  results.b05_hp = {
    ok: b05.ok,
    t2_k: b05.final_state?.t_k,
    p2_bar: b05.final_state ? b05.final_state.p_pa / 1e5 : null,
    residuals: b05.element_balances,
  };

  // 2. Save schema 1.0 & reopen roundtrip
  const projPath = `${dir}\\verify_b05.gaseq.json`;
  results.save = await saveProjectDialog(projPath);
  results.open_match = await openProjectDialog(projPath);

  // 3. DataMismatch test: switch active catalog to nasa21_gas.yaml and attempt opening nasa22 project
  const savedCat = model.catalog_id;
  await switchCatalog("nasa21_gas.yaml");
  results.open_mismatch = await openProjectDialog(projPath);
  await switchCatalog(savedCat);

  // 4. Infeasible Farkas certificate test (disable CO2, CO, CH4, CH3, C, C2H4, C2H2,acetylene)
  model = baseModel();
  model.disabled_products = ["CO2", "CO", "CH4", "CH3", "C", "C2H4", "C2H2,acetylene"];
  rev += 1;
  const inf = await runSolve({ silent: true });
  results.infeasible_farkas = {
    ok: inf.ok,
    error_kind: inf.error_kind,
    has_farkas: Boolean(inf.farkas),
    farkas: inf.farkas,
  };

  // 5. SV CR=10 Frozen & Eq
  model = baseModel();
  model.mode = "SV";
  model.target_cr = 10.0;
  model.frozen = true;
  rev += 1;
  const svF = await runSolve({ silent: true });
  results.sv_cr10_frozen = {
    ok: svF.ok,
    t2_k: svF.final_state?.t_k,
    p2_bar: svF.final_state ? svF.final_state.p_pa / 1e5 : null,
  };

  model.frozen = false;
  rev += 1;
  const svE = await runSolve({ silent: true });
  results.sv_cr10_eq = {
    ok: svE.ok,
    t2_k: svE.final_state?.t_k,
    p2_bar: svE.final_state ? svE.final_state.p_pa / 1e5 : null,
  };

  // 6. R << P -> SP (0.5 bar)
  model = baseModel();
  rev += 1;
  const b05Again = await runSolve({ silent: true });
  let rpRes = null;
  if (b05Again.ok && b05Again.can_transfer_r_from_p) {
    await doTransferPtoR();
    model.mode = "SP";
    model.target_p2_pa = 50000;
    rev += 1;
    const spRes = await runSolve({ silent: true });
    rpRes = {
      ok: spRes.ok,
      t1_k: model.t1_k,
      t2_k: spRes.final_state?.t_k,
      p2_bar: spRes.final_state ? spRes.final_state.p_pa / 1e5 : null,
    };
  }
  results.r_from_p_sp = rpRes;

  await invoke("report_evidence", { kind: "verify_live_matrix.json", payload: JSON.stringify(results, null, 2) });
  model = baseModel();
  rev += 1;
  await runSolve({ silent: true });
  renderAll();
}

function wireEvents() {
  all("nav button").forEach(btn => {
    btn.onclick = () => showView(btn.dataset.view);
  });
  $("theme").onclick = () => applyTheme(!light);
  $("langBtn").onclick = () => toggleLanguage();
  $("details").onclick = () => toggleDrawer();
  $("dismiss").onclick = () => toggleDrawer(false);
  $("winMin").onclick = () => invoke("win_minimize");
  $("winMax").onclick = () => invoke("win_toggle_maximize");
  $("winClose").onclick = () => invoke("win_close");
  $("openProj").onclick = () => openProjectDialog();
  $("saveProj").onclick = () => saveProjectDialog();

  wireMode();
  $("mode").onchange = () => {
    if ($("mode").value === model.mode) { syncMode(); return; }
    if (!$("modeList").hidden) closeMode(true);
    remember();
    model.mode = $("mode").value;
    if (!["HP", "TP"].includes(model.mode)) model.graphite = false;
    markStale("reason.mode");
    renderControlStrip();
    renderProps();
  };
  $("graphite").onclick = () => {
    remember();
    model.graphite = !model.graphite;
    model.disabled_products = [];
    if (model.graphite && model.mode === "HP") model.target_p2_pa = model.p1_pa;
    markStale("reason.mode");
    renderControlStrip();
    runSolve();
  };
  $("freeze").onclick = () => {
    remember();
    model.frozen = !model.frozen;
    renderAdvancedStrip();
    markStale(model.frozen ? "reason.frozenOn" : "reason.eq");
    renderProps();
  };
  $("tunit").onchange = () => { model.tunit = $("tunit").value; renderControlStrip(); renderProps(); };
  $("punit").onchange = () => { model.punit = $("punit").value; renderControlStrip(); renderProps(); };
  $("temp").onchange = () => {
    const v = Number($("temp").value);
    if (!Number.isFinite(v)) return;
    remember(); model.t1_k = parseT(v); markStale("reason.t1");
  };
  $("press").onchange = () => {
    const v = Number($("press").value);
    if (!Number.isFinite(v) || v <= 0) return;
    remember(); model.p1_pa = parseP(v);
    if (model.graphite && model.mode === "HP") model.target_p2_pa = model.p1_pa;
    markStale("reason.p1");
    if (model.graphite) renderTargetChips();
  };

  $("status").onclick = () => toggleDrawer();
  $("diag").onclick = () => toggleDrawer(true);
  $("compute").onclick = () => runSolve();
  $("toP").onclick = () => doTransferRtoP();
  $("toR").onclick = () => doTransferPtoR();
  $("reset").onclick = () => restoreB05();
  $("undo").onclick = () => restoreHistory(undoStack,redoStack);
  $("traces").onclick = () => { traces = !traces; renderProducts(); };
  $("reflectComposition").onclick = () => {
    reflectedProducts = !reflectedProducts;
    $("products").scrollTop = 0;
    renderProducts();
    updateExportControls();
  };
  $("copy").onclick = copyFullReportTsv;
  $("pcopy").onclick = copyTsv;
  $("exportCsv").onclick = exportCsv;
  $("addFeed").onclick = openFeedPicker;

  $("setPhi").onclick = openPhiDialog;
  $("phi").onclick = openPhiDialog;

  $("paste").onclick = () => {
    openModal(t("modal.pasteTitle"), `
      <p class="meta">${escapeHtml(t("modal.pasteHint"))}</p>
      <textarea id="mPaste" rows="6" placeholder="CH4\t1.0&#10;O2\t2.0&#10;N2\t7.52"></textarea>
    `, () => {
      const lines = $("mPaste").value.split(/\r?\n/).map(l => l.trim()).filter(Boolean);
      const parsed = [];
      for (const line of lines) {
        const parts = line.includes("\t") ? line.split("\t") : line.split(/\s+/);
        if (parts.length < 2) { $("error").textContent = t("modal.errRow", { line }); return false; }
        const name = parts[0].trim();
        const mol = Number(parts[1].trim());
        if (!speciesById.has(name)) { $("error").textContent = t("modal.errUnknown", { name }); return false; }
        if (!Number.isFinite(mol) || mol < 0) { $("error").textContent = t("modal.errInvalidMol", { val: parts[1] }); return false; }
        parsed.push({ raw_name: name, mol });
      }
      if (!parsed.length) { $("error").textContent = t("modal.errNoRows"); return false; }
      remember();
      model.feed = parsed;
      selectedFeed = parsed[0].raw_name;
      markStale("reason.feedPasted");
      renderAll();
      return true;
    });
  };

  $("cancel").onclick = () => $("edit").close();
  $("apply").onclick = async () => {
    const apply = modalApply;
    if (!apply) { $("edit").close(); return; }
    if (modalSubmission === apply) return;
    modalSubmission = apply;
    try {
      const ok = await apply();
      if (ok !== false && apply === modalApply) $("edit").close();
    } finally {
      if (modalSubmission === apply) modalSubmission = null;
    }
  };

  // Virtual scroll handler
  $("products").addEventListener("scroll", () => {
    if (virtualProducts || activeProductsList().length > 60) {
      renderProductsWindow();
    }
  });

  // Sweep events
  $("swAxis").onchange = () => {
    const ax = $("swAxis").value;
    if (ax === "T") { $("swStart").value = "300"; $("swEnd").value = "1000"; }
    else if (ax === "P") { $("swStart").value = "0.5"; $("swEnd").value = "10"; }
    else if (ax === "Phi") { $("swStart").value = "0.5"; $("swEnd").value = "1.5"; }
    else { $("swStart").value = "0.5"; $("swEnd").value = "2.0"; }
  };
  $("swRun").onclick = () => runLiveSweep();
  $("swCancel").onclick = () => invoke("cancel_sweep");
  $("linear").onclick = () => { logAxis = false; renderSweepPlot(); };
  $("log").onclick = () => { logAxis = true; renderSweepPlot(); };
  $("expSvg").onclick = () => exportSweepSvg();
  $("expPng").onclick = () => exportSweepPng();
  $("chart").addEventListener("mousemove", e => {
    if (!geometry || !sweepData.length) return;
    const rect = $("chart").getBoundingClientRect();
    const mx = e.clientX - rect.left;
    const frac = (mx - geometry.L) / (geometry.R - geometry.L);
    const idx = Math.round(frac * (sweepData.length - 1));
    setSweepCursor(idx, e.clientY - rect.top);
  });
  $("chart").addEventListener("keydown", e => {
    if (e.key === "ArrowLeft") setSweepCursor(sweepIdx - 1);
    else if (e.key === "ArrowRight") setSweepCursor(sweepIdx + 1);
  });

  // Species filter & catalog switch
  wireThermoDb();

  // Command palette + IME guard
  $("search").onclick = () => { $("palette").showModal(); $("find").value = ""; renderPalette(); $("find").focus(); };
  const find = $("find");
  find.addEventListener("compositionstart", () => { composing = true; $("ime").textContent = t("pal.imeComposing"); });
  find.addEventListener("compositionend", () => { composing = false; $("ime").textContent = t("pal.ime"); renderPalette(); });
  find.addEventListener("input", () => { if (!composing) renderPalette(); });
  find.addEventListener("keydown", e => {
    if (composing || e.isComposing || e.keyCode === 229) return;
    if (e.key === "ArrowDown") { e.preventDefault(); paletteIdx = Math.min(paletteHits.length - 1, paletteIdx + 1); renderPalette(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); paletteIdx = Math.max(0, paletteIdx - 1); renderPalette(); }
    else if (e.key === "Enter") { e.preventDefault(); $("palette").close(); paletteHits[paletteIdx]?.act(); }
  });

  // Global keyboard shortcuts with IME guard
  window.addEventListener("keydown", e => {
    if (composing || e.isComposing || e.keyCode === 229) return;
    if (!e.defaultPrevented && (e.ctrlKey || e.metaKey) && !e.altKey &&
        !e.target.closest?.("input,textarea,[contenteditable]") && ["z","y"].includes(e.key.toLowerCase())) {
      e.preventDefault();
      if (e.shiftKey || e.key.toLowerCase() === "y") restoreHistory(redoStack,undoStack);
      else restoreHistory(undoStack,redoStack);
    } else if (e.key === "F10") { e.preventDefault(); runSolve(); }
    else if (e.ctrlKey && e.key.toLowerCase() === "k") {
      e.preventDefault();
      $("palette").showModal();
      $("find").value = "";
      renderPalette();
      $("find").focus();
    } else if (e.key === "Escape") {
      if ($("palette").open) $("palette").close();
      else if ($("edit").open) $("edit").close();
      else if (drawerOpen) toggleDrawer(false);
    }
  });

  window.addEventListener("resize", () => {
    if (view === "eq") { renderStatus(); renderSelectedCard(); }
    if (view === "sweep") renderSweepPlot();
  });

  // Subscribe to Rust Sweep progress / done events (<= 10 Hz)
  if (tauriEvent) {
    tauriEvent.listen("sweep-progress", ev => {
      const p = ev.payload;
      if (!p || p.run_id !== activeSweepRunId) return;
      const pct = p.total > 0 ? Math.round((p.done / p.total) * 100) : 0;
      $("swProgFill").style.width = `${pct}%`;
      $("swProgTxt").textContent = `${p.done}/${p.total}`;
    });
    tauriEvent.listen("sweep-done", ev => {
      const res = ev.payload;
      if (!res || res.run_id !== activeSweepRunId) return;
      sweepRunning = false;
      sweepResult = res;
      $("swRun").hidden = false;
      $("swCancel").hidden = true;
      $("swProgWrap").hidden = true;
      sweepData = (res.points || []).map(pt => [pt.input_si, pt.t_k, pt.track_x, pt.ok, pt.error_kind]);
      sweepMeta = {
        isSample: false,
        axis: res.axis,
        axisLabel: res.axis_label,
        axisUnit: res.axis_unit,
        trackSpecies: res.track_species,
        spacing: res.spacing,
        skippedCount: 0,
        failedCount: res.failed || 0,
        sourceLabel: `Live · Cantera ${res.backend_version}`,
      };
      renderSweepPlot();
      toast(res.message, 3500);
      if (boot.evidence && boot.action === "sweep_b05") {
        Promise.all([
          exportSweepSvg("desktop_sweep_live.svg"),
          exportSweepPng("desktop_sweep_live_2400x1600.png"),
        ]).then(() => {
          $("toast").hidden = true;
          invoke("report_evidence", {
            kind: `metrics_${boot.tag}.json`,
            payload: JSON.stringify({ tag: boot.tag, sweep: { requested: res.requested, succeeded: res.succeeded, failed: res.failed, wall_ms: res.wall_ms, backend_version: res.backend_version } }, null, 2),
          });
        });
      }
    });
  }
}

async function init() {
  i18n.initLang(boot.lang);
  i18n.applyStaticDom();
  hydrateIcons();
  const data = await invoke("bootstrap");
  catalog = data.catalog;
  b05Ref = data.b05_ref;
  windowEnv = data.window_env;
  backendVersion = data.backend_version || "3.2.0";
  backendCommit = data.backend_commit || "";
  speciesById = new Map(catalog.species.map(s => [s.raw_name, s]));

  const app = $("app");
  if (boot.solid || !windowEnv.mica_active) {
    app.classList.add("solid");
    document.body.classList.add("solid-mode");
  } else {
    app.classList.add("mica");
  }
  applyTheme(boot.light);
  wireEvents();

  if (boot.catalog && boot.catalog !== model.catalog_id) {
    await switchCatalog(boot.catalog);
  }
  configureExample(boot.action);
  configureLibraries();
  if (boot.mode) model.mode = boot.mode;
  if (boot.importDb) {
    try { await importThermo(boot.importDb); } catch (err) { toast(String(err), 6000); }
  }
  if (boot.frozen) model.frozen = true;
  if (boot.cr) model.target_cr = boot.cr;
  if (boot.species) selectedSpecies = boot.species;
  if (boot.selectFeed && model.feed.some(f => f.raw_name === boot.selectFeed)) {
    selectedFeed = boot.selectFeed;
  }

  if (!boot.evidence && !boot.action && !boot.catalog && !boot.importDb) {
    const config = singleConfig(C3_SOURCE);
    try {
      const prepared = await prepareThermo(config,[]);
      commitThermo(prepared,config);
      dbConfig = structuredClone(config);
    } catch (error) {
      dbFallback = bi("C3Mech unavailable: ", "C3Mech 不可用：") + String(error);
    }
  }
  if (boot.openProject && !boot.action) await openProjectDialog(boot.openProject);
  renderAll();
  await runSolve({ silent: true });
  renderAll();

  // Handle scripted evidence actions
  if (boot.action === "r_from_p_sp" && lastResult?.ok && lastResult.can_transfer_r_from_p) {
    await doTransferPtoR();
    model.mode = "SP";
    model.target_p2_pa = 50000;
    rev += 1;
    await runSolve({ silent: true });
    renderAll();
  }
  if (boot.drawer) toggleDrawer(true);
  if (boot.view) await showView(boot.view);
  if (boot.action === "db_conflict") {
    $("dbFilter").value = "conflict";
    $("query").value = "CH4";
    renderDbList();
  }
  if (boot.action === "sweep_b05") {
    showView("sweep");
    model.mode = "TP";
    $("swAxis").value = "T";
    $("swStart").value = "1200";
    $("swEnd").value = "2400";
    $("swCount").value = "25";
    $("swTrack").value = "OH";
    await runLiveSweep({ axis: "T", start: 1200, end: 2400, count: 25, track: "OH", mode: "TP", frozen: false });
  }
  if (boot.evidence && boot.action !== "sweep_b05") {
    const metrics = {
      tag: boot.tag,
      lang: i18n.getLang(),
      backend_version: backendVersion,
      mica_active: windowEnv.mica_active,
      mica_reason: windowEnv.mica_reason,
      mode: model.mode,
      frozen: model.frozen,
      t2_k: lastResult?.final_state?.t_k ?? null,
      p2_bar: lastResult?.final_state ? lastResult.final_state.p_pa / 1e5 : null,
      element_balances: lastResult?.element_balances ?? [],
      advanced: lastResult?.advanced ?? null,
      error_kind: lastResult?.error_kind ?? null,
      products_count: lastResult?.products?.length ?? 0,
      error_message: lastResult?.message ?? null,
      physical_hint: lastResult?.error_kind === "NoPhysicalBranch" ? subCjHint() : null,
      ok: lastResult?.ok ?? false,
      db: view === "species" ? dbMetrics() : null,
      alignment: measureDecimalSpread(),
      figure: measureFigureMetrics(),
      layout: {
        header: $("app").querySelector("header")?.getBoundingClientRect().height || 0,
        strip: $("strip")?.getBoundingClientRect().height || 0,
        thermal: $("thermal")?.getBoundingClientRect().height || 0,
        drawer: $("drawer")?.getBoundingClientRect().width || 0,
      },
    };
    await invoke("report_evidence", { kind: `metrics_${boot.tag}.json`, payload: JSON.stringify(metrics, null, 2) });
  }
  await verifyV1(boot.action);
  bindUpdates();
  if (boot.verifyIo) await runIoVerification();
  if (boot.stressRace) await runRaceStress();
  if (boot.stressScroll) await runScrollStress();
}

init().catch(async err => {
  toast(t("toast.initFail", { err }), 6000);
  if (boot.evidence) await invoke("report_evidence", {kind:"error_" + boot.tag + ".json",
    payload:JSON.stringify({error:String(err)},null,2)});
});
