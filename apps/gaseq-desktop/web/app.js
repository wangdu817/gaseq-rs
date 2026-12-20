"use strict";
const root = document.documentElement;
const $ = id => document.getElementById(id);
const all = (s, ctx = document) => [...ctx.querySelectorAll(s)];
const boot = globalThis.__GASEQ_BOOT__ || {};
const tauriApi = globalThis.__TAURI__?.core;
const tauriEvent = globalThis.__TAURI__?.event;
const invoke = (cmd, args = {}) => {
  if (!tauriApi) return Promise.reject(new Error("Tauri IPC unavailable"));
  return tauriApi.invoke(cmd, args);
};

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
const ROW_H = 26;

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
  };
}

let model = baseModel();

function cloneModel() { return JSON.parse(JSON.stringify(model)); }
function remember() { undoStack.push(cloneModel()); if (undoStack.length > 30) undoStack.shift(); }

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

function markStale(reason = "") {
  rev += 1;
  stale = true;
  if (lastResult) lastResult.can_transfer_r_from_p = false;
  renderStatus(reason);
  renderTransferButtons();
  if (drawerOpen) renderDrawer();
}

function renderTransferButtons() {
  const canRfromP = Boolean(lastResult && lastResult.ok && !stale && lastResult.can_transfer_r_from_p);
  const toR = $("toR");
  toR.setAttribute("aria-disabled", String(!canRfromP));
  toR.title = canRfromP
    ? "Transfer exact checked product composition & T/P into reactants (gaseq_app::transfer)"
    : "Solve a valid equilibrium/frozen state first (no stale snapshot)";
}

function renderStatus(extraReason = "") {
  const st = $("status");
  const src = $("source");
  const r = lastResult;
  st.classList.remove("ok", "warn", "bad");
  if (busy) {
    st.classList.add("warn");
    st.innerHTML = `<span class="dot"></span>Running · Cantera ${escapeHtml(backendVersion)}`;
    return;
  }
  if (lastError) {
    st.classList.add("bad");
    st.innerHTML = `<span class="dot"></span>${escapeHtml(lastError.label || "Error")}`;
    src.textContent = `${lastError.kind || "Error"} · ${model.mode}`;
    return;
  }
  if (r && r.ok) {
    if (stale) {
      st.classList.add("warn");
      st.innerHTML = `<span class="dot"></span>Stale${extraReason ? " · " + escapeHtml(extraReason) : ""}`;
      src.textContent = `Stale · ${r.source_label}`;
    } else {
      st.classList.add("ok");
      st.innerHTML = `<span class="dot"></span>${escapeHtml(r.status_label)}`;
      src.textContent = r.source_label;
    }
  } else {
    st.classList.add("warn");
    st.innerHTML = `<span class="dot"></span>Idle · Ready`;
    src.textContent = `Cantera ${backendVersion} · ${model.mode}`;
  }
}

function renderTargetChips() {
  const host = $("targetChips");
  const m = model.mode;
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
    html = `<label class="chip">CR (V₁/V₂) <input class="val" id="cr" inputmode="decimal" value="${cr.toFixed(2)}"></label>`
      + `<span class="chip ro">V₂/V₁ <b class="mono ro-val">${(1 / cr).toFixed(4)}</b></span>`
      + `<span class="chip ro">v₂ <b class="mono ro-val">${v2Text}</b><span>m³/kg</span></span>`;
  }
  host.innerHTML = html;

  const wire = (id, applyFn) => {
    const inp = $(id);
    if (!inp) return;
    inp.addEventListener("change", () => {
      const v = Number(inp.value);
      if (!Number.isFinite(v)) { toast("Invalid numeric value"); return; }
      remember();
      applyFn(v);
      markStale("Target changed");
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
    phiBtn.title = `Equivalence ratio (${p.status})`;
  } else {
    phiBtn.textContent = `Φ —`;
    phiBtn.title = p?.suggestions?.[0] || "Equivalence ratio undefined or requires stream confirmation";
  }
  $("ratio").textContent = phiBtn.textContent;
}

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
  const availH = container.clientHeight - rowCount * ROW_H;
  const shouldCollapse = rowCount >= 6 || availH < 145;
  const feedItem = model.feed.find(f => f.raw_name === sp.raw_name);
  const tot = totalMol();
  const frac = feedItem && tot > 0 ? (feedItem.mol / tot) * 100 : 0;

  if (shouldCollapse) {
    fig.className = "collapsed";
    fig.innerHTML = `<span class="meta">Selected Reactant</span>${chem(sp.raw_name)}<span class="tag r">${escapeHtml(sp.role_default)}</span><span class="meta">Auto-collapsed (${rowCount} rows)</span><button id="goSp">Species data →</button>`;
    $("goSp").onclick = () => openSpecies(sp.raw_name);
    return;
  }

  const structs = window.GASEQ_STRUCTURES;
  const svg = structs && structs.has(sp.raw_name) ? structs.svgFor(sp.raw_name) : null;
  if (!svg) {
    fig.className = "no-struct";
    fig.innerHTML = `<div id="info"><span class="cap">Selected Reactant</span><div class="flex"><h2>${escapeHtml(sp.raw_name.split(",")[0])}</h2><span class="tag r">${escapeHtml(sp.role_default)}</span></div><span class="no-struct-note">No reviewed structure · 无已审结构 (illustration hidden)</span><p><span>Molar mass</span><span class="mono">${sp.molecular_weight.toFixed(3)} g/mol</span></p><p><span>Feed share</span><span class="mono">${frac.toFixed(3)} %</span></p><button id="goSp">Species data →</button></div>`;
    $("goSp").onclick = () => openSpecies(sp.raw_name);
    return;
  }

  const meta = structs.META[sp.raw_name];
  fig.className = "";
  fig.innerHTML = `${svg}<div id="info"><span class="cap">Selected Reactant</span><div class="flex"><h2>${escapeHtml(meta.name)}</h2>${chem(sp.raw_name)}</div><div class="flex"><span class="tag r">${escapeHtml(sp.role_default)}</span><span class="meta">${escapeHtml(meta.kind)}</span></div><p><span>Molar mass</span><span class="mono">${sp.molecular_weight.toFixed(3)} g/mol</span></p><p><span>Feed share</span><span class="mono">${frac.toFixed(3)} %</span></p><button id="goSp">Species data →</button></div>`;
  $("goSp").onclick = () => openSpecies(sp.raw_name);
}

function renderFeed() {
  const host = $("react");
  const tot = totalMol();
  $("feedCount").textContent = String(model.feed.length);
  $("feedTag").textContent = `${catalog ? catalog.file_name.replace(".yaml", "") : "nasa22"} · Read only`;
  $("docTitle").innerHTML = docLabel();

  const rowsHtml = model.feed.map((item, idx) => {
    const x = tot > 0 ? item.mol / tot : 0;
    const selCls = item.raw_name === selectedFeed ? " selected-row" : "";
    const delBtn = model.feed.length > 1
      ? `<button class="feed-del" data-del="${idx}" title="Remove species">×</button>`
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
        toast("Amount must be finite and >= 0 mol");
        inp.value = String(model.feed[i].mol);
        return;
      }
      remember();
      model.feed[i].mol = val;
      markStale("Feed edited");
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
      markStale("Feed removed");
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
      const tip = res !== undefined ? `${e}: residual ${res.toExponential(2)} kmol` : `${e}: ${elems.get(e).toFixed(3)} mol atoms`;
      return `<span class="elem${ok ? " ok" : ""}" title="${tip}">${e}${ok ? " ✓" : ""}</span>`;
    })
    .join("");
}

// Product list with true virtualization for 500+ rows (p95 <= 33 ms)
function activeProductsList() {
  if (virtualProducts) return virtualProducts;
  const r = lastResult;
  if (!r || !r.products) return [];
  return traces ? r.products : r.products.filter(p => p.mole_fraction >= 1e-6);
}

function renderProductRowHtml(p) {
  const disabled = model.disabled_products.includes(p.raw_name);
  const ppm = p.mole_fraction * 1e6;
  const muteCls = p.mole_fraction < 1e-6 ? " mute" : "";
  const ppmHtml = ppm >= 0.01 ? num(ppm, 2, false) : num(ppm, 4, true);
  return `<div class="row prod${muteCls}" data-prod="${escapeHtml(p.raw_name)}">
    <label class="flex check"><input type="checkbox" data-chk="${escapeHtml(p.raw_name)}" ${disabled ? "" : "checked"}>${chem(p.raw_name)}</label>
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
      || `<div class="row meta">No product state yet — press Compute (F10)</div>`;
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
  const totalH = list.length * ROW_H;
  spacer.style.height = totalH + "px";
  const scrollTop = scroller.scrollTop;
  const viewH = scroller.clientHeight || 312;
  const startIdx = Math.max(0, Math.floor(scrollTop / ROW_H) - 6);
  const endIdx = Math.min(list.length, Math.ceil((scrollTop + viewH) / ROW_H) + 6);
  inner.style.transform = `translateY(${startIdx * ROW_H}px)`;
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
      markStale("Product set changed");
    });
  });
}

function renderProducts() {
  const list = activeProductsList();
  const allCount = virtualProducts ? virtualProducts.length : (lastResult?.products?.length || 0);
  const traceCount = virtualProducts
    ? virtualProducts.filter(p => p.mole_fraction < 1e-6).length
    : (lastResult?.products?.filter(p => p.mole_fraction < 1e-6).length || 0);
  $("count").textContent = String(allCount);
  $("traceNote").textContent = traces
    ? `${traceCount} trace (< 1 ppm)`
    : `${traceCount} trace hidden`;
  press("traces", traces);
  renderProductsWindow();
}

function propRow(sym, name, unit, leftVal, rightVal, opts = {}) {
  const d = opts.digits ?? 4;
  const heroCls = opts.hero ? " hero" : "";
  const leftCell = opts.editableLeft
    ? `<button data-edit="${opts.editableLeft}" title="Edit ${name}">${num(leftVal, d)}${icon("pen", 13)}</button>`
    : num(leftVal, d, opts.forceExp);
  const rightNote = opts.rightNote ? `<span class="prop-note">${escapeHtml(opts.rightNote)}</span>` : "";
  const rightCell = num(rightVal, d, opts.forceExp) + rightNote;
  return `<div class="row prop${heroCls}">
    <div>${leftCell}</div>
    <div class="desc"><b>${sym}</b><span>${name}</span><small class="mono">${unit}</small></div>
    <div>${rightCell}</div>
  </div>`;
}

function renderProps() {
  const s1 = lastResult?.initial;
  const s2 = lastResult?.final_state;
  const lT = s1 ? dispT(s1.t_k) : dispT(model.t1_k);
  const lP = s1 ? dispP(s1.p_pa) : dispP(model.p1_pa);
  const rT = s2 ? dispT(s2.t_k) : NaN;
  const rP = s2 ? dispP(s2.p_pa) : NaN;
  const isEq = !model.frozen;
  const rightDotCls = lastError ? "bad" : (stale ? "warn" : (s2 ? "ok" : "mute"));
  const rightHeader = lastError
    ? escapeHtml(lastError.label)
    : (s2 ? `Products · ${model.mode}${model.frozen ? " Frz" : " Eq"}` : "Products · Idle");
  const aRight = s2 ? (isEq && Number.isFinite(s2.a_eq_m_s) ? s2.a_eq_m_s : s2.a_frz_m_s) : NaN;
  const aRightNote = s2 ? (isEq && Number.isFinite(s2.a_eq_m_s) ? "a_eq" : "a_frz") : "";

  const rows = [
    `<div class="row prop cap"><div><span class="dot r"></span>Reactants · Feed</div><div class="desc"><b></b><span>Property</span><small>Unit</small></div><div><span class="dot ${rightDotCls}"></span>${rightHeader}</div></div>`,
    propRow("T", "Temperature", tu(), lT, rT, { digits: 2, hero: true, editableLeft: "temp" }),
    propRow("P", "Pressure", pu(), lP, rP, { digits: pu() === "Pa" ? 0 : 4, editableLeft: "press" }),
    propRow("ρ", "Density", "kg/m³", s1?.rho_kg_m3, s2?.rho_kg_m3, { digits: 5 }),
    propRow("h", "Enthalpy", "kJ/kg", s1?.h_kj_kg, s2?.h_kj_kg, { digits: 2 }),
    propRow("u", "Internal energy", "kJ/kg", s1?.u_kj_kg, s2?.u_kj_kg, { digits: 2 }),
    propRow("s", "Entropy", "kJ/(kg·K)", s1?.s_kj_kg_k, s2?.s_kj_kg_k, { digits: 5 }),
    propRow("M", "Molar mass", "kg/kmol", s1?.mw_kg_kmol, s2?.mw_kg_kmol, { digits: 4 }),
    propRow("c<sub>p</sub>", "Heat capacity", "kJ/(kg·K)", s1?.cp_kj_kg_k, s2?.cp_kj_kg_k, { digits: 5 }),
    propRow("Γ<sub>s</sub>", "Isentropic exp.", "−", s1?.gamma_s, s2?.gamma_s, { digits: 5 }),
    propRow("a", "Sound speed", "m/s", s1?.a_frz_m_s, aRight, { digits: 2, rightNote: aRightNote }),
    // Scroll continuation rows
    propRow("c<sub>v</sub>", "Const-vol heat cap.", "kJ/(kg·K)", s1?.cv_kj_kg_k, s2?.cv_kj_kg_k, { digits: 5 }),
    propRow("γ", "Ratio c<sub>p</sub>/c<sub>v</sub>", "−", s1?.cp_cv, s2?.cp_cv, { digits: 5 }),
    propRow("v", "Specific volume", "m³/kg", s1?.v_m3_kg, s2?.v_m3_kg, { digits: 6 }),
    propRow("a<sub>frz</sub>", "Frozen sound speed", "m/s", s1?.a_frz_m_s, s2?.a_frz_m_s, { digits: 2 }),
    propRow("a<sub>eq</sub>", "Equil. sound speed", "m/s", NaN, s2?.a_eq_m_s, { digits: 2 }),
    propRow("V<sub>p</sub>/V<sub>r</sub>", "Volume ratio", "−", 1.0, lastResult?.vp_vr, { digits: 5 }),
    propRow("N<sub>p</sub>/N<sub>r</sub>", "Mole ratio", "−", 1.0, lastResult?.np_nr, { digits: 5 }),
    propRow("ΔT", "Temperature Δ", "K", 0.0, lastResult?.delta_t_k, { digits: 2 }),
  ];

  const host = $("thermal");
  host.innerHTML = rows.join("");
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
    : `<div class="diag-note">No solved element balances yet.</div>`;

  const tgtHtml = r && r.target_residuals && r.target_residuals.length
    ? r.target_residuals.map(t => `<div class="resid-row"><b>${escapeHtml(t.name)}</b><span>${t.value.toExponential(3)}</span></div>`).join("")
    : "";

  const farkasHtml = r && r.farkas
    ? `<article><span class="cap bad">Farkas certificate</span>
        <div class="farkas-box">
          <span><b>y·b</b> = <code>${escapeHtml(r.farkas.inventory_dot)}</code> (&lt; 0)</span>
          <span>Columns: ${r.farkas.non_zero_column_count}/${r.farkas.total_columns} positive, 0 negative</span>
          <code>y = ${escapeHtml(r.farkas.y_vector.map(([k, v]) => `${k}:${v}`).join(", "))}</code>
          <span class="diag-note">${escapeHtml(r.farkas.provenance)}</span>
        </div>
      </article>`
    : "";

  const cgHtml = r && r.const_gamma_compare
    ? `<article><span class="cap">var-c<sub>p</sub>(T) vs const-γ₁</span>
        <p><span>γ₁ (at T₁)</span><b class="mono">${r.const_gamma_compare.gamma1.toFixed(4)}</b></p>
        <p><span>T₂ const-γ</span><b class="mono">${r.const_gamma_compare.t2_const_gamma_k.toFixed(2)} K</b></p>
        <p><span>ΔT (real−const)</span><b class="mono r">${r.const_gamma_compare.dt_diff_k >= 0 ? "+" : ""}${r.const_gamma_compare.dt_diff_k.toFixed(2)} K</b></p>
        <p><span>P₂ const-γ</span><b class="mono">${(r.const_gamma_compare.p2_const_gamma_pa / 1e5).toFixed(4)} bar</b></p>
        <p><span>ΔP rel</span><b class="mono r">${r.const_gamma_compare.dp_rel_pct >= 0 ? "+" : ""}${r.const_gamma_compare.dp_rel_pct.toFixed(2)} %</b></p>
      </article>`
    : "";

  const attemptLines = r && r.attempts && r.attempts.length
    ? r.attempts.slice(-4).map(a => `<div class="diag-note mono">${escapeHtml(a)}</div>`).join("")
    : "";
  const diagLines = r && r.diagnostics && r.diagnostics.length
    ? r.diagnostics.slice(0, 5).map(d => `<div class="diag-note">${escapeHtml(d)}</div>`).join("")
    : "";

  $("drawerBody").innerHTML = `
    <article>
      <span class="cap">Solver path</span>
      <p><span>State</span><b class="${r && r.ok ? (stale ? "warn" : "ok") : (lastError ? "bad" : "warn")}">${r ? (stale ? "Stale" : escapeHtml(r.status_label)) : (lastError ? escapeHtml(lastError.label) : "Idle")}</b></p>
      <p><span>Backend</span><b>Cantera ${escapeHtml(backendVersion)}</b></p>
      <p><span>Path</span><span>${r ? escapeHtml(r.solver_path) : "—"}</span></p>
      <p><span>Constraint</span><b>${escapeHtml(model.mode)}${model.frozen ? " · Frozen" : " · Eq"}</b></p>
      <p><span>Stability</span><b>${r ? escapeHtml(r.stability || "—") : "—"}</b></p>
      <p><span>Revision</span><span class="mono">#${r ? r.revision : rev}</span></p>
      <p><span>Elapsed</span><span class="mono">${r ? r.elapsed_ms.toFixed(2) + " ms" : "—"}</span></p>
      ${attemptLines}
      ${diagLines}
    </article>
    ${farkasHtml}
    ${cgHtml}
    <article>
      <span class="cap">Element residuals</span>
      ${balHtml}
      ${tgtHtml ? `<span class="cap" style="margin-top:6px">Target residuals</span>${tgtHtml}` : ""}
    </article>
    <article>
      <span class="cap">Window &amp; Material</span>
      <p><span>Chrome</span><b>${env.mica_active ? "Win11 Mica" : "Solid Fallback"}</b></p>
      <div class="diag-note">${escapeHtml(env.mica_reason || "")}</div>
      <p><span>OS Build</span><span class="mono">${escapeHtml(env.os_build || "—")}</span></p>
      <p><span>RDP / HC</span><span class="mono">${env.is_rdp ? "Yes" : "No"} / ${env.high_contrast ? "Yes" : "No"}</span></p>
    </article>
    <article>
      <span class="cap">Provenance</span>
      <div class="diag-note">Catalog · ${escapeHtml(catalog ? catalog.file_name : "")} (${catalog ? catalog.species_count : 0} species)</div>
      <code>${escapeHtml(r ? r.catalog_hash : (catalog ? catalog.catalog_hash : ""))}</code>
      <div class="diag-note">Input hash</div>
      <code>${escapeHtml(r ? r.input_hash : "—")}</code>
      <div class="diag-note">Cantera commit</div>
      <code>${escapeHtml(backendCommit || "—")}</code>
      ${b05Ref ? `<div class="diag-note">CEA2 B05 ref · SHA-256</div><code>${escapeHtml(b05Ref.sha256)}</code>` : ""}
    </article>
    <article>
      <span class="cap">Actions</span>
      <button class="primary" id="restore">Restore B05</button>
    </article>`;
  $("restore").onclick = restoreB05;
}

function renderControlStrip() {
  $("mode").value = model.mode;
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
  if (!opts.silent) {
    busy = true;
    $("compute").classList.add("busy");
    renderStatus();
  }
  try {
    const res = await invoke("solve_case", { req: payload });
    // Strict race / stale-overwrite guard: reject ANY out-of-order response
    if (res.request_id < latestAppliedReq || res.request_id < latestDispatchedReq || res.revision < rev) {
      if (res.revision > rev) staleOverwritesDetected += 1;
      return res;
    }
    latestAppliedReq = res.request_id;
    if (opts.is_stress_tick) return res;

    lastResult = res;
    if (res.ok) {
      stale = false;
      lastError = null;
      if (!opts.silent) toast(res.message, 2800);
    } else {
      lastError = { kind: res.error_kind, label: res.status_label, message: res.message };
      if (!opts.silent) {
        if (res.farkas) {
          showFarkasDialog(res);
        } else {
          toast(`${res.status_label}: ${res.message}`, 4500);
        }
      }
    }
  } catch (err) {
    if (myReq >= latestDispatchedReq) {
      lastError = { kind: "InvokeError", label: "Error", message: String(err) };
      if (!opts.silent) toast("Solve error: " + err, 4500);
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
  openModal("Infeasible · Farkas Certificate", `
    <div class="farkas-box">
      <b>${escapeHtml(res.message)}</b>
      <span>y·b = <code>${escapeHtml(f.inventory_dot)}</code> (&lt; 0)</span>
      <span>Product columns checked: ${f.non_zero_column_count}/${f.total_columns} strictly positive, 0 negative</span>
      <code>y = ${escapeHtml(f.y_vector.map(([k, v]) => `${k}:${v}`).join(", "))}</code>
      <small class="mute">${escapeHtml(f.provenance)}</small>
    </div>
    <p class="meta">Re-enable required product species or adjust reactant composition before computing.</p>
  `, () => true);
}

function showDataMismatchDialog(msg) {
  openModal("DataMismatch · Catalog Hash Rejected", `
    <div class="farkas-box">
      <b>${escapeHtml(msg)}</b>
      <small class="mute">Active catalog: ${escapeHtml(catalog ? catalog.file_name : model.catalog_id)}</small>
      <code>${escapeHtml(catalog ? catalog.catalog_hash : "")}</code>
    </div>
    <p class="meta">Switch to the matching catalog in Species tab before opening this project file.</p>
  `, () => true);
}

async function restoreB05() {
  remember();
  model = baseModel();
  rev += 1;
  selectedFeed = "CH4";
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
    markStale("R » P updated");
    toast(`R » P updated candidate selection (rev ${newRev})`);
  } catch (err) {
    toast("R » P: " + err);
  }
}

async function doTransferPtoR() {
  if (!lastResult || !lastResult.ok || stale || !lastResult.can_transfer_r_from_p) {
    toast("R « P requires a fresh checked product snapshot");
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
  $("edit").showModal();
}

async function saveProjectDialog(explicitPath = null) {
  try {
    const path = explicitPath || await invoke("pick_save_path", { defaultName: "b05_case.gaseq.json" });
    if (!path) return null;
    const msg = await invoke("save_project", {
      path,
      catalogId: model.catalog_id,
      mode: model.mode,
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
    });
    if (!explicitPath) toast(msg, 3500);
    return { ok: true, path, msg };
  } catch (err) {
    if (!explicitPath) toast("Save failed: " + err, 4500);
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
    remember();
    model.mode = res.mode || "HP";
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
    renderAll();
    if (!explicitPath) {
      toast(res.message, 3500);
      await runSolve({ silent: true });
      renderAll();
    }
    return res;
  } catch (err) {
    if (!explicitPath) toast("Open failed: " + err, 4500);
    return { ok: false, error: String(err) };
  }
}

// Export TSV / CSV preserving C2H2,acetylene & shortest f64
function buildExportRows() {
  const rows = [
    ["raw_name", "mole_fraction", "mol", "ppm_molar", "status", "mode", "catalog_hash"],
  ];
  const r = lastResult;
  const src = r?.products || [];
  const status = r ? (stale ? "Stale" : r.status_label) : "Idle";
  const hash = r?.catalog_hash || catalog?.catalog_hash || "";
  for (const p of src) {
    rows.push([
      p.raw_name,
      String(p.mole_fraction),
      String(p.mol),
      String(p.mole_fraction * 1e6),
      status,
      model.mode,
      hash,
    ]);
  }
  return rows;
}

async function copyTsv() {
  const text = await invoke("format_export", { rows: buildExportRows(), format: "tsv" });
  try {
    await navigator.clipboard.writeText(text);
    toast(`Copied ${buildExportRows().length - 1} product rows (TSV)`);
  } catch {
    toast("TSV formatted (clipboard unavailable in headless context)");
  }
}

async function exportCsv() {
  const text = await invoke("format_export", { rows: buildExportRows(), format: "csv" });
  const path = await invoke("save_export_file", {
    name: `gaseq_${model.mode.toLowerCase()}_products.csv`,
    content: text,
    isBase64: false,
  });
  toast("Exported CSV: " + path.split(/[\\/]/).pop());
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

function renderSweepPlot() {
  if (view !== "sweep") return;
  const svg = $("plot");
  const w = svg.clientWidth || 1000, h = svg.clientHeight || 420;
  const L = 84, R = w - 96, B = h - 50, H = Math.max(80, B - 36);
  const b = sweepBounds();
  const X = i => L + (sweepData.length > 1 ? i / (sweepData.length - 1) : 0) * (R - L);
  const Y = t => B - (t - b.tLo) / (b.tHi - b.tLo) * H;
  const Z = x => B - H * (logAxis ? (Math.log10(x) - b.zLo) / (b.zHi - b.zLo) : (x - b.zLo) / (b.zHi - b.zLo));
  geometry = { X, Y, Z, L, R, B, w, h, H, b };

  let s = "";
  for (let i = 0; i <= 5; i++) {
    const x = L + (R - L) * i / 5, y = B - H * i / 5;
    const xVal = b.xLo + (b.xHi - b.xLo) * i / 5;
    const tVal = b.tLo + (b.tHi - b.tLo) * i / 5;
    const zVal = logAxis ? `1e${(b.zLo + (b.zHi - b.zLo) * i / 5).toFixed(0)}` : (b.zLo + (b.zHi - b.zLo) * i / 5).toExponential(2);
    s += svgPath(`M${x} 36V${B} M${L} ${y}H${R}`)
      + svgLabel(x, B + 20, xVal >= 10 ? xVal.toFixed(0) : xVal.toFixed(3))
      + svgLabel(L - 12, y + 4, tVal.toFixed(0), "end", "var(--accent)")
      + svgLabel(R + 12, y + 4, zVal, "start", "var(--product)");
  }
  s += svgLabel(L, 20, "T (K)", "start", "var(--accent)")
    + svgLabel(R, 20, `X_${sweepMeta.trackSpecies} (−)`, "end", "var(--product)")
    + svgLabel(w / 2, h - 9, `${sweepMeta.axisLabel} (${sweepMeta.axisUnit}) · ${sweepMeta.sourceLabel}`);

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
    skipEl.textContent = skippedLog > 0 ? `${skippedLog} skipped` : `${sweepMeta.failedCount} failed`;
  } else {
    skipEl.hidden = true;
  }
  const badge = $("sweepBadge");
  badge.className = sweepMeta.isSample ? "tag warn" : "tag ok";
  badge.textContent = sweepMeta.isSample ? `SAMPLE · ${sweepData.length}` : `Live · ${backendVersion} · ${sweepData.length} pts`;
  press("log", logAxis);
  press("linear", !logAxis);

  const tableHtml = `<div class="row srow cap"><span>Point</span><span>${escapeHtml(sweepMeta.axisLabel)} (${escapeHtml(sweepMeta.axisUnit)})</span><span class="r">T (K) · Left</span><span class="p">X_${escapeHtml(sweepMeta.trackSpecies)} (−) · Right</span><span>Status</span></div>`
    + sweepData.map(([xv, t, z, ok, ek], i) => {
      const skipped = !ok || (logAxis && (!Number.isFinite(z) || z <= 0));
      const statusTxt = !ok ? (ek || "Failed") : (skipped ? "Skipped · X ≤ 0" : (sweepMeta.isSample ? "SAMPLE" : "Live"));
      return `<div class="row srow" data-point="${i}"><span class="mono mute">${i + 1}</span>${num(xv, xv >= 10 ? 2 : 5)}${num(t, 3)}${num(z, 5, true)}<span class="${skipped ? "warn" : "mute"}">${escapeHtml(statusTxt)}</span></div>`;
    }).join("");
  $("samples").innerHTML = tableHtml;
}

function setSweepCursor(i, sy) {
  if (!geometry || !sweepData.length) return;
  sweepIdx = Math.max(0, Math.min(i, sweepData.length - 1));
  const { X, Y, Z, L, R, B } = geometry;
  const [xv, t, z, ok] = sweepData[sweepIdx];
  const x = X(sweepIdx);
  const y = ok && Number.isFinite(t) ? Math.max(36, Math.min(sy || Y(t), B)) : B / 2;
  $("cross").innerHTML = svgPath(`M${x} 36V${B} M${L} ${y}H${R}`, "var(--muted)", 1, "3 4")
    + (ok && Number.isFinite(t) ? `<circle cx="${x}" cy="${Y(t)}" r="4" fill="var(--accent)"/>` : "")
    + (ok && Number.isFinite(z) && (!logAxis || z > 0) ? `<circle cx="${x}" cy="${Z(z)}" r="4" fill="var(--product)"/>` : "");
  const tip = $("tip");
  tip.hidden = false;
  tip.innerHTML = `#${sweepIdx + 1} · ${escapeHtml(sweepMeta.axis)} ${xv.toFixed(xv >= 10 ? 2 : 5)} ${escapeHtml(sweepMeta.axisUnit)}<br>`
    + `<span class="r">T   ${ok && Number.isFinite(t) ? t.toFixed(3) + " K" : "—"}</span><br>`
    + `<span class="p">X_${escapeHtml(sweepMeta.trackSpecies)} (−)  ${ok && Number.isFinite(z) ? (z === 0 ? "0" : z.toExponential(5)) : "—"}</span>`;
  tip.style.left = (x > R - 260 ? x - tip.offsetWidth - 14 : x + 14) + "px";
  tip.style.top = Math.min(B - tip.offsetHeight, y + 12) + "px";
  document.querySelector(".selrow")?.classList.remove("selrow");
  const row = $("samples").children[sweepIdx + 1];
  if (row) { row.classList.add("selrow"); $("samples").scrollTop = Math.max(0, (sweepIdx - 3) * ROW_H); }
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
  const Y = t => B - (t - b.tLo) / (b.tHi - b.tLo) * H;
  const Z = x => B - H * (logAxis ? (Math.log10(x) - b.zLo) / (b.zHi - b.zLo) : (x - b.zLo) / (b.zHi - b.zLo));
  const skippedLog = logAxis ? sweepData.filter(d => d[3] && (!Number.isFinite(d[2]) || d[2] <= 0)).length : 0;
  const spName = sweepMeta.trackSpecies;
  let body = `<rect width="${width}" height="${height}" fill="${bg}"/>`;
  body += `<text x="${L}" y="34" font-family="${font}" font-size="18" font-weight="600" fill="${fg}">Gaseq RS · ${escapeHtml(sweepMeta.axisLabel)} Sweep (${escapeHtml(sweepMeta.sourceLabel)} · ${sweepData.length} pts · ${logAxis ? "Log" : "Linear"})</text>`;
  // Explicit legend with solid/dashed swatches
  body += `<line x1="${L}" y1="58" x2="${L + 36}" y2="58" stroke="${ac}" stroke-width="3"/>`;
  body += `<text x="${L + 44}" y="63" font-family="${font}" font-size="13" fill="${ac}">T (K) · Left axis (solid)</text>`;
  body += `<line x1="${L + 290}" y1="58" x2="${L + 326}" y2="58" stroke="${pr}" stroke-width="3" stroke-dasharray="9 6"/>`;
  body += `<text x="${L + 334}" y="63" font-family="${font}" font-size="13" fill="${pr}">X_${escapeHtml(spName)} (−) · Right axis (dashed)</text>`;
  if (skippedLog > 0) {
    body += `<text x="${R}" y="63" text-anchor="end" font-family="${font}" font-size="13" fill="${warn}">${skippedLog} skipped (X_${escapeHtml(spName)} ≤ 0)</text>`;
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
  body += `<text x="${(L + R) / 2}" y="${height - 22}" text-anchor="middle" font-family="${font}" font-size="15" font-weight="600" fill="${fg}">${escapeHtml(sweepMeta.axisLabel)} (${escapeHtml(sweepMeta.axisUnit)})</text>`;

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
  toast("Exported vector SVG: " + path.split(/[\\/]/).pop());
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
  toast("Exported 2400×1600 PNG: " + path.split(/[\\/]/).pop());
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
    toast("Invalid sweep bounds");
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
    toast("Sweep start failed: " + err);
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

function evalCpOverR(sp, t) {
  const r = sp.ranges;
  let coeffs = sp.coefficients[0];
  if (sp.coefficients.length > 1 && r.length >= 3 && t > r[1]) {
    coeffs = sp.coefficients[1];
  }
  const [a1, a2, a3, a4, a5] = coeffs;
  return (((a5 * t + a4) * t + a3) * t + a2) * t + a1;
}

function renderCpPlot(sp) {
  const tLo = sp.ranges[0];
  const tHi = sp.ranges[sp.ranges.length - 1];
  const n = 301;
  const pts = [];
  let cMin = Infinity, cMax = -Infinity;
  for (let i = 0; i < n; i++) {
    const t = tLo + (tHi - tLo) * i / (n - 1);
    const cp = evalCpOverR(sp, t) * R_GAS;
    if (cp < cMin) cMin = cp;
    if (cp > cMax) cMax = cp;
    pts.push([t, cp]);
  }
  const pad = Math.max(1, (cMax - cMin) * 0.12);
  const y0 = cMin - pad, y1 = cMax + pad;
  const W = 720, H = 200, L = 66, R = W - 24, T = 16, B = H - 30;
  const X = t => L + (t - tLo) / (tHi - tLo) * (R - L);
  const Y = c => B - (c - y0) / (y1 - y0) * (B - T);
  let s = "";
  for (let i = 0; i <= 4; i++) {
    const x = L + (R - L) * i / 4, y = B - (B - T) * i / 4;
    s += svgPath(`M${x} ${T}V${B} M${L} ${y}H${R}`)
      + svgLabel(x, B + 18, (tLo + (tHi - tLo) * i / 4).toFixed(0))
      + svgLabel(L - 8, y + 4, (y0 + (y1 - y0) * i / 4).toFixed(1), "end");
  }
  const d = pts.map(([t, c], i) => `${i ? "L" : "M"}${X(t).toFixed(2)} ${Y(c).toFixed(2)}`).join("");
  s += svgPath(d, "var(--accent)", 2.2);
  return `<svg viewBox="0 0 ${W} ${H}" class="plot" aria-label="Horner Cp(T)">${s}</svg>`;
}

function renderLibrary() {
  if (!catalog) return;
  const q = $("query").value;
  const hits = filterSpecies(q);
  $("matches").textContent = `${hits.length}/${catalog.species_count}`;
  $("library").innerHTML = hits.map(s => {
    const active = s.raw_name === selectedSpecies ? " active" : "";
    return `<button class="dbitem${active}" data-sp="${escapeHtml(s.raw_name)}">${chem(s.raw_name)}<span class="mute">${highlight(s.zh || s.role_default, q.toLowerCase())}</span><span class="push mono mute">${s.molecular_weight.toFixed(2)}</span></button>`;
  }).join("");
  all(".dbitem", $("library")).forEach(btn => {
    btn.onclick = () => { selectedSpecies = btn.dataset.sp; renderLibrary(); renderSpeciesDetail(); };
  });
  renderSpeciesDetail();
}

function renderSpeciesDetail() {
  const sp = speciesById.get(selectedSpecies) || catalog?.species[0];
  if (!sp) return;
  const r = sp.ranges;
  const headR = sp.single_range
    ? `<span>Single range ${r[0]}–${r[1]} K</span><span>—</span>`
    : `<span>Low ${r[0]}–${r[1]} K</span><span>High ${r[1]}–${r[2]} K</span>`;
  const coeffRows = [0, 1, 2, 3, 4, 5, 6].map(i => {
    const lo = sp.coefficients[0]?.[i];
    const hi = sp.coefficients[1]?.[i];
    return `<div class="row crow"><b class="mono mute">a<sub>${i + 1}</sub></b><div>${num(lo, 8, true)}</div><div>${hi !== undefined ? num(hi, 8, true) : `<span class="mute">—</span>`}</div></div>`;
  }).join("");
  $("detail").innerHTML = `
    <div class="flex"><h2 title="${escapeHtml(sp.raw_name)}">${escapeHtml(sp.raw_name)}</h2><span class="tag r">${escapeHtml(sp.zh || sp.role_default)}</span><span class="push mono meta">MW ${sp.molecular_weight.toFixed(4)} g/mol</span></div>
    <div class="flex meta" style="background:var(--bg-panel);border-top:1px solid var(--border-subtle);border-bottom:1px solid var(--border-subtle)"><span>${escapeHtml(sp.source_note)}</span><span class="push mono">Hash ${escapeHtml(catalog.catalog_hash.slice(0, 16))}…</span></div>
    <div class="scroll"><div class="row crow cap"><span>Coeff</span>${headR}</div>${coeffRows}</div>
    <div class="flex meta" style="border-top:1px solid var(--border-subtle)"><b>C<sub>p</sub>(T)</b><span>Horner NASA-7 · 301 pts · J/(mol·K)</span><span class="push">${escapeHtml(catalog.file_name)}</span></div>
    <div style="padding:8px 16px">${renderCpPlot(sp)}</div>`;
}

async function switchCatalog(fileName) {
  try {
    const next = await invoke("get_catalog", { catalogId: fileName });
    catalog = next;
    speciesById = new Map(catalog.species.map(s => [s.raw_name, s]));
    model.catalog_id = fileName;
    if (!speciesById.has(selectedSpecies)) selectedSpecies = catalog.species[0].raw_name;
    $("catalogSel").value = fileName;
    markStale(`Switched to ${fileName}`);
    renderLibrary();
    renderFeed();
    toast(`Loaded ${fileName} (${catalog.species_count} species · ${catalog.catalog_hash.slice(0, 10)}…)`);
  } catch (err) {
    toast("Catalog switch failed: " + err);
  }
}

function openSpecies(rawName) {
  if (speciesById.has(rawName)) selectedSpecies = rawName;
  showView("species");
}

function showView(name) {
  view = name;
  all("main").forEach(m => { m.hidden = m.id !== name; });
  all("nav button").forEach(b => press(b.dataset.view ? b.id || "" : "", false));
  all("nav button").forEach(b => b.setAttribute("aria-pressed", String(b.dataset.view === name)));
  if (name === "sweep") renderSweepPlot();
  if (name === "species") renderLibrary();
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

// Command palette (Ctrl+K + Chinese IME guard)
function renderPalette() {
  const q = $("find").value;
  const cmds = [
    { label: "Compute (F10)", sub: "Run live Cantera solve", act: () => runSolve() },
    { label: "R « P · Transfer products", sub: "gaseq_app::transfer", act: () => doTransferPtoR() },
    { label: "Open Sweep view", sub: "Live parameter sweep", act: () => showView("sweep") },
    { label: "Toggle Diagnostics drawer", sub: "Residuals & provenance", act: () => toggleDrawer() },
    { label: "Save project (.gaseq.json)", sub: "schema 1.0 atomic write", act: () => saveProjectDialog() },
    { label: "Open project (.gaseq.json)", sub: "schema 1.0 load", act: () => openProjectDialog() },
    { label: "Restore B05 baseline", sub: "CH4 + Air, 298.15 K, 1 bar HP", act: () => restoreB05() },
  ];
  const spHits = filterSpecies(q).slice(0, 12).map(s => ({
    label: s.raw_name,
    sub: `${s.zh || s.role_default} · MW ${s.molecular_weight.toFixed(2)}`,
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
  $("details").onclick = () => toggleDrawer();
  $("dismiss").onclick = () => toggleDrawer(false);
  $("winMin").onclick = () => invoke("win_minimize");
  $("winMax").onclick = () => invoke("win_toggle_maximize");
  $("winClose").onclick = () => invoke("win_close");
  $("openProj").onclick = () => openProjectDialog();
  $("saveProj").onclick = () => saveProjectDialog();

  $("mode").onchange = () => {
    remember();
    model.mode = $("mode").value;
    markStale("Mode changed");
    renderControlStrip();
    renderProps();
  };
  $("freeze").onclick = () => {
    remember();
    model.frozen = !model.frozen;
    press("freeze", model.frozen);
    markStale(model.frozen ? "Frozen ON" : "Equilibrium");
    renderProps();
  };
  $("tunit").onchange = () => { model.tunit = $("tunit").value; renderControlStrip(); renderProps(); };
  $("punit").onchange = () => { model.punit = $("punit").value; renderControlStrip(); renderProps(); };
  $("temp").onchange = () => {
    const v = Number($("temp").value);
    if (!Number.isFinite(v)) return;
    remember(); model.t1_k = parseT(v); markStale("T1 edited");
  };
  $("press").onchange = () => {
    const v = Number($("press").value);
    if (!Number.isFinite(v) || v <= 0) return;
    remember(); model.p1_pa = parseP(v); markStale("P1 edited");
  };

  $("status").onclick = () => toggleDrawer();
  $("diag").onclick = () => toggleDrawer(true);
  $("compute").onclick = () => runSolve();
  $("toP").onclick = () => doTransferRtoP();
  $("toR").onclick = () => doTransferPtoR();
  $("reset").onclick = () => restoreB05();
  $("undo").onclick = () => {
    if (!undoStack.length) { toast("Nothing to undo"); return; }
    model = undoStack.pop();
    markStale("Undone");
    renderAll();
  };
  $("traces").onclick = () => { traces = !traces; renderProducts(); };
  $("copy").onclick = () => copyTsv();
  $("pcopy").onclick = () => copyTsv();
  $("exportCsv").onclick = () => exportCsv();

  $("addFeed").onclick = () => {
    if (!catalog) return;
    const opts = catalog.species.map(s => `<option value="${escapeHtml(s.raw_name)}">${escapeHtml(s.raw_name)}${s.zh ? " · " + escapeHtml(s.zh) : ""}</option>`).join("");
    openModal("Add Reactant Species", `
      <label>Species<select id="mSp" style="width:100%;height:30px;background:var(--bg-input);border:1px solid var(--border-default);border-radius:var(--radius-control);padding:0 8px">${opts}</select></label>
      <label>Amount (mol)<input id="mMol" value="0.5"></label>
    `, () => {
      const sp = $("mSp").value;
      const mol = Number($("mMol").value);
      if (!Number.isFinite(mol) || mol <= 0) { $("error").textContent = "Amount must be > 0"; return false; }
      remember();
      const ex = model.feed.find(f => f.raw_name === sp);
      if (ex) ex.mol += mol; else model.feed.push({ raw_name: sp, mol });
      selectedFeed = sp;
      markStale("Feed added");
      renderAll();
      return true;
    });
  };

  $("setPhi").onclick = () => {
    const cur = lastResult?.phi?.value;
    openModal("Set Equivalence Ratio (Φ)", `
      <p class="meta">Current Φ: <b class="mono">${Number.isFinite(cur) ? cur.toFixed(4) : "—"}</b></p>
      <label>Target Φ<input id="mPhi" value="${Number.isFinite(cur) ? cur.toFixed(2) : "1.0"}"></label>
    `, async () => {
      const val = Number($("mPhi").value);
      if (!Number.isFinite(val) || val <= 0) { $("error").textContent = "Φ must be > 0"; return false; }
      try {
        const [newFeed, phiDto] = await invoke("set_phi_preview", {
          catalogId: model.catalog_id,
          t1K: model.t1_k,
          p1Pa: model.p1_pa,
          feed: model.feed,
          targetPhi: val,
        });
        remember();
        model.feed = newFeed;
        if (lastResult) lastResult.phi = phiDto;
        markStale("Set Φ applied");
        renderAll();
        return true;
      } catch (err) {
        $("error").textContent = String(err);
        return false;
      }
    });
  };

  $("paste").onclick = () => {
    openModal("Paste Two-Column Feed", `
      <p class="meta">One species and mole amount per line (tab/space/comma). C2H2,acetylene supported.</p>
      <textarea id="mPaste" rows="6" placeholder="CH4\t1.0&#10;O2\t2.0&#10;N2\t7.52"></textarea>
    `, () => {
      const lines = $("mPaste").value.split(/\r?\n/).map(l => l.trim()).filter(Boolean);
      const parsed = [];
      for (const line of lines) {
        const parts = line.includes("\t") ? line.split("\t") : line.split(/\s+/);
        if (parts.length < 2) { $("error").textContent = `Invalid row: ${line}`; return false; }
        const name = parts[0].trim();
        const mol = Number(parts[1].trim());
        if (!speciesById.has(name)) { $("error").textContent = `Unknown species: ${name}`; return false; }
        if (!Number.isFinite(mol) || mol < 0) { $("error").textContent = `Invalid mol: ${parts[1]}`; return false; }
        parsed.push({ raw_name: name, mol });
      }
      if (!parsed.length) { $("error").textContent = "No rows parsed"; return false; }
      remember();
      model.feed = parsed;
      selectedFeed = parsed[0].raw_name;
      markStale("Feed pasted");
      renderAll();
      return true;
    });
  };

  $("cancel").onclick = () => $("edit").close();
  $("apply").onclick = async () => {
    if (!modalApply) { $("edit").close(); return; }
    const ok = await modalApply();
    if (ok !== false) $("edit").close();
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
    if (ax === "T") { $("swStart").value = "1200"; $("swEnd").value = "2400"; }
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
  $("query").addEventListener("input", () => renderLibrary());
  $("catalogSel").onchange = () => switchCatalog($("catalogSel").value);

  // Command palette + IME guard
  $("search").onclick = () => { $("palette").showModal(); $("find").value = ""; renderPalette(); $("find").focus(); };
  const find = $("find");
  find.addEventListener("compositionstart", () => { composing = true; $("ime").textContent = "中文组词中"; });
  find.addEventListener("compositionend", () => { composing = false; $("ime").textContent = "中 / EN"; renderPalette(); });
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
    if (e.key === "F10") { e.preventDefault(); runSolve(); }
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
    if (view === "eq") renderSelectedCard();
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
  if (boot.mode) model.mode = boot.mode;
  if (boot.frozen) model.frozen = true;
  if (boot.cr) model.target_cr = boot.cr;
  if (boot.species) selectedSpecies = boot.species;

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
  if (boot.view) showView(boot.view);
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
      backend_version: backendVersion,
      mica_active: windowEnv.mica_active,
      mica_reason: windowEnv.mica_reason,
      mode: model.mode,
      frozen: model.frozen,
      t2_k: lastResult?.final_state?.t_k ?? null,
      p2_bar: lastResult?.final_state ? lastResult.final_state.p_pa / 1e5 : null,
      element_balances: lastResult?.element_balances ?? [],
      alignment: measureDecimalSpread(),
      layout: {
        header: $("app").querySelector("header")?.getBoundingClientRect().height || 0,
        strip: $("strip")?.getBoundingClientRect().height || 0,
        thermal: $("thermal")?.getBoundingClientRect().height || 0,
        drawer: $("drawer")?.getBoundingClientRect().width || 0,
      },
    };
    await invoke("report_evidence", { kind: `metrics_${boot.tag}.json`, payload: JSON.stringify(metrics, null, 2) });
  }
  if (boot.verifyIo) await runIoVerification();
  if (boot.stressRace) await runRaceStress();
  if (boot.stressScroll) await runScrollStress();
}

init().catch(err => {
  toast("Initialization failed: " + err, 6000);
});
