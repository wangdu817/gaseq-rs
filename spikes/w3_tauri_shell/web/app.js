"use strict";
const $ = id => document.getElementById(id);
const all = sel => [...document.querySelectorAll(sel)];
const root = document.documentElement;
const invoke = (cmd, args) => window.__TAURI__.core.invoke(cmd, args);
const BOOT = globalThis.__GASEQ_BOOT__ || {};

const icons = {
  sliders:"M3 7h4m4 0h10M3 17h10m4 0h4M11 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0M17 17a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
  wave:"M2 13h4l4-10 4 18 3-8h5",
  book:"M12 6Q8 3 2 5v14q5-2 10 1 5-3 10-1V5q-6-2-10 1v14",
  search:"M18 10A7.5 7.5 0 1 1 3 10a7.5 7.5 0 1 1 15 0M16 16l5 5",
  sun:"M16 12a4 4 0 1 1-8 0 4 4 0 1 1 8 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5",
  moon:"M21 13A9 9 0 0 1 11 3a9 9 0 1 0 10 10Z",
  side:"M3 4h18v16H3zM15 4v16",
  min:"M4 12h16",
  max:"M5 5h14v14H5z",
  x:"M5 5l14 14M19 5 5 19",
  down:"M6 9l6 6 6-6",
  flask:"M9 3h6M10 3v7L4 19q-1 2 2 2h12q3 0 2-2l-6-9V3M8 14h8",
  reset:"M3 4v6h6M3 10a9 9 0 1 1 1 7",
  play:"M6 4v16l14-8z",
  scale:"M4 6l16-2M12 3v18M7 21h10M5 6l-4 9q4 5 8 0L5 6m14-2-4 9q4 5 8 0l-4-9",
  copy:"M9 9h12v12H9zM15 6V3H3v12h3",
  paste:"M8 4H4v17h16V4h-4M8 2h8v4H8zM8 11h8m-8 5h5",
  undo:"M9 5 3 11l6 6M3 11h11q7 0 7 8",
  atom:"M4 4C-2 10 14 26 20 20S10-2 4 4ZM20 4C14-2-2 14 4 20S26 10 20 4ZM11 12h2",
  filter:"M3 5h18M6 12h12m-9 7h6",
  layers:"M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5",
  pulse:"M3 12h5l3-9 4 18 2-9h4",
  pen:"M4 16 17 3l4 4-13 13-5 1zM14 6l4 4",
  arrow:"M5 12h14m-6-6 6 6-6 6",
};

function icon(k, n = 15) {
  return `<svg width="${n}" height="${n}" viewBox="0 0 24 24" aria-hidden="true"><path d="${icons[k]}" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
}
function escapeHtml(s) {
  return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}
function hydrateIcons() {
  all("[data-i]").forEach(e => {
    if (!e.querySelector("svg")) {
      e.insertAdjacentHTML("afterbegin", icon(e.dataset.i, e.closest(".head") ? 16 : 15));
    }
    if (e.title) e.setAttribute("aria-label", e.title);
  });
  all(".sel").forEach(e => {
    if (!e.querySelector("svg")) e.insertAdjacentHTML("beforeend", icon("down", 14));
  });
}

const units = { bar: 1e5, atm: 101325, Pa: 1, MPa: 1e6 };
const R_MOLAR = 8.31446261815324;

let catalog = null;
let speciesById = new Map();
let b05Ref = null;
let windowEnv = null;
let lastResult = null;
let model = null;
let historyStack = [];
let trace = true;
let focusIdx = 0;
let view = "eq";
let busy = false;
let composing = false;
let stale = false;
let invalid = false;
let selectedSpecies = "CH4";
let logAxis = false;
let sweepIdx = 500;
let geometry = null;
let toastTimer = null;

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
    p1_pa: 100000.0,
    target_t2_k: 600.0,
    target_p2_pa: 100000.0,
    target_v_ratio: 1.0,
    target_cr: 1.0,
    tunit: "K",
    punit: "bar",
    feed: defaultFeed(),
    disabled_products: [],
  };
}

function toast(msg) {
  clearTimeout(toastTimer);
  const el = $("toast");
  el.textContent = msg;
  el.hidden = false;
  toastTimer = setTimeout(() => { el.hidden = true; }, 3400);
}
function press(id, b) {
  const el = $(id);
  if (el) el.setAttribute("aria-pressed", String(Boolean(b)));
}
function remember() {
  historyStack.push(JSON.stringify(model));
  if (historyStack.length > 60) historyStack.shift();
}

function chem(rawName) {
  const safe = escapeHtml(rawName);
  const head = rawName.split(",")[0];
  // Only subscript digits on known catalog names (no regex guessing on unknown raw strings)
  const sp = speciesById.get(rawName);
  const html = sp
    ? escapeHtml(head).replace(/\d+/g, m => `<sub>${m}</sub>`)
    : escapeHtml(head);
  return `<span class="chem" title="${safe}">${html}</span>`;
}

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

function tu() { return model.tunit; }
function pu() { return model.punit; }
function dispT(k) { return Number.isFinite(k) ? k - (tu() === "K" ? 0 : 273.15) : NaN; }
function parseT(v) { return v + (tu() === "K" ? 0 : 273.15); }
function dispP(pa) { return Number.isFinite(pa) ? pa / units[pu()] : NaN; }
function parseP(v) { return v * units[pu()]; }
function totalMol() { return model.feed.reduce((s, f) => s + f.mol, 0); }

function docLabel() {
  const names = model.feed.map(f => f.raw_name);
  if (names.length === 3 && names.includes("CH4") && names.includes("O2") && names.includes("N2")) {
    return "CH<sub>4</sub> + Air";
  }
  return names.slice(0, 3).map(n => escapeHtml(n.split(",")[0])).join(" + ") + (names.length > 3 ? ` +${names.length - 3}` : "");
}

function renderStatus() {
  const stEl = $("status");
  const srcEl = $("source");
  if (view !== "eq") {
    stEl.className = "push mute";
    stEl.textContent = view === "sweep" ? "Sample · No solver" : "Layer 0 · Read only";
    return;
  }
  if (busy) {
    stEl.className = "push r";
    stEl.innerHTML = `<span class="dot"></span>Solving…`;
    return;
  }
  if (!lastResult) {
    stEl.className = "push mute";
    stEl.innerHTML = `<span class="dot"></span>Ready`;
    srcEl.textContent = "No result";
    return;
  }
  if (lastResult.equilibrium_pending) {
    stEl.className = "push warn";
    stEl.innerHTML = `<span class="dot"></span>W3-T2 Pending`;
    srcEl.textContent = "Cantera merge pending";
    srcEl.className = "meta push warn";
    return;
  }
  if (!lastResult.ok) {
    stEl.className = "push bad";
    stEl.innerHTML = `<span class="dot"></span>${escapeHtml(lastResult.status_label)}`;
    srcEl.textContent = "Error";
    srcEl.className = "meta push bad";
    return;
  }
  if (stale) {
    stEl.className = "push warn";
    stEl.innerHTML = `<span class="dot"></span>Stale · ${escapeHtml(lastResult.method_label)}`;
    srcEl.textContent = `Stale · ${lastResult.source_label}`;
    srcEl.className = "meta push warn";
  } else {
    stEl.className = "push ok";
    stEl.innerHTML = `<span class="dot"></span>${escapeHtml(lastResult.status_label)}`;
    srcEl.textContent = lastResult.source_label;
    srcEl.className = "meta push";
  }
}

function renderTargetChips() {
  const box = $("targetChips");
  const m = model.mode;
  let html = "";
  if (m === "TP") {
    html = `<label class="chip">Target T₂ <input class="val" id="inpT2" inputmode="decimal" value="${+dispT(model.target_t2_k).toPrecision(8)}"><span>${tu()}</span></label>`
      + `<label class="chip">Target P₂ <input class="val" id="inpP2" inputmode="decimal" value="${+dispP(model.target_p2_pa).toPrecision(8)}"><span>${pu()}</span></label>`;
  } else if (m === "HP") {
    html = `<label class="chip">Target P₂ <input class="val" id="inpP2" inputmode="decimal" value="${+dispP(model.target_p2_pa).toPrecision(8)}"><span>${pu()}</span></label>`;
  } else if (m === "UV") {
    html = `<label class="chip">V₂/V₁ <input class="val" id="inpVr" inputmode="decimal" value="${+model.target_v_ratio.toPrecision(6)}"><span>−</span></label>`;
  } else if (m === "SP") {
    const pr = model.target_p2_pa / model.p1_pa;
    html = `<label class="chip">Target P₂ <input class="val" id="inpP2" inputmode="decimal" value="${+dispP(model.target_p2_pa).toPrecision(8)}"><span>${pu()}</span></label>`
      + `<span class="chip ro" title="Linked pressure ratio P₂/P₁">P₂/P₁ <span class="mono ro-val">${Number.isFinite(pr) ? pr.toFixed(4) : "—"}</span></span>`;
  } else if (m === "SV") {
    const vr = 1.0 / model.target_cr;
    const v1 = lastResult && lastResult.initial ? lastResult.initial.v_m3_kg : NaN;
    const v2Text = Number.isFinite(v1) ? `v₂=${(v1 * vr).toFixed(4)} m³/kg` : `V₂/V₁=${vr.toFixed(4)}`;
    html = `<label class="chip" title="Compression ratio CR = V₁/V₂">CR (V₁/V₂) <input class="val" id="inpCr" inputmode="decimal" value="${+model.target_cr.toPrecision(6)}"></label>`
      + `<span class="chip ro" title="Linked specific volume ratio">V₂/V₁ <span class="mono ro-val">${vr.toFixed(4)}</span><span class="meta">(${v2Text})</span></span>`;
  }
  box.innerHTML = html;
  if ($("inpT2")) bindInput($("inpT2"), v => {
    const k = parseT(v);
    if (k <= 0 || k > 20000) return false;
    model.target_t2_k = k; markStale(); return true;
  });
  if ($("inpP2")) bindInput($("inpP2"), v => {
    const pa = parseP(v);
    if (pa <= 0 || pa > 1e12) return false;
    model.target_p2_pa = pa; markStale(); renderTargetChips(); return true;
  });
  if ($("inpVr")) bindInput($("inpVr"), v => {
    if (v <= 0 || v > 1e6) return false;
    model.target_v_ratio = v; model.target_cr = 1.0 / v; markStale(); return true;
  });
  if ($("inpCr")) bindInput($("inpCr"), v => {
    if (v <= 0 || v > 1e6) return false;
    model.target_cr = v; model.target_v_ratio = 1.0 / v; markStale(); renderTargetChips(); return true;
  });
}

function bindInput(el, onCommit) {
  let prior = el.value;
  el.onfocus = () => { prior = el.value; el.select(); };
  el.onkeydown = ev => {
    if (composing || ev.isComposing || ev.keyCode === 229) return;
    if (ev.key === "Escape") { el.value = prior; el.blur(); }
    if (ev.key === "Enter") { el.blur(); }
  };
  el.onchange = () => {
    if (el.value === prior) return;
    const raw = el.value.trim();
    const z = Number(raw);
    if (!raw || !Number.isFinite(z)) {
      invalid = true; setTimeout(() => { invalid = false; }, 120);
      el.value = prior; toast("Invalid number · check value and unit"); return;
    }
    remember();
    if (!onCommit(z)) {
      historyStack.pop();
      invalid = true; setTimeout(() => { invalid = false; }, 120);
      el.value = prior; toast("Value out of physical bounds"); return;
    }
    prior = el.value;
  };
}

function markStale() {
  stale = true;
  renderStatus();
  renderProps();
  renderDrawer();
}

function renderSelectedCard() {
  const reactEl = $("react");
  const existingFig = $("figure");
  if (existingFig) existingFig.remove();

  const count = model.feed.length;
  const rowsHeight = count * 26;
  const availHeight = reactEl.clientHeight - rowsHeight;
  const shouldCollapse = count >= 6 || (reactEl.clientHeight > 0 && availHeight < 145);

  const idx = Math.max(0, Math.min(focusIdx, count - 1));
  const item = model.feed[idx];
  const sp = speciesById.get(item.raw_name);
  const sum = totalMol() || 1;
  const share = item.mol / sum * 100;
  const shareTxt = share < 0.001 && share > 0 ? share.toExponential(3) : share.toFixed(3);
  const role = sp ? sp.role_default : "Species";
  const structSvg = window.GASEQ_STRUCTURES.svgFor(item.raw_name);
  const structMeta = window.GASEQ_STRUCTURES.META[item.raw_name];

  const div = document.createElement("div");
  div.id = "figure";
  if (shouldCollapse) {
    div.className = "collapsed";
    const reason = count >= 6 ? `${count} rows ≥ 6` : `height ${Math.round(availHeight)}px < 145px`;
    div.innerHTML = `<span class="flex"><span class="cap">Selected Reactant</span>${chem(item.raw_name)}<span class="tag r">${escapeHtml(role)}</span></span>`
      + `<span class="meta">Auto-collapsed (${reason})</span>`
      + `<button id="openDB" class="r" style="height:22px;padding:0 4px;font-size:11px">Species data ${icon("arrow", 12)}</button>`;
    reactEl.appendChild(div);
    $("openDB").onclick = () => openSpecies(item.raw_name);
    return;
  }

  const displayName = structMeta ? structMeta.name : (sp && sp.zh ? sp.zh : item.raw_name);
  const mw = sp ? sp.molecular_weight.toFixed(3) : "—";
  if (!structSvg) {
    div.className = "no-struct";
    div.innerHTML = `<div id="info">
      <div class="flex"><span class="cap">Selected Reactant</span><span class="tag r">${escapeHtml(role)}</span></div>
      <h2>${escapeHtml(displayName)} <span class="mute">·</span> ${chem(item.raw_name)}</h2>
      <span class="no-struct-note">No reviewed structure · 无已审结构 (illustration hidden)</span>
      <p>Molar mass <span class="mono">${mw} g/mol</span></p>
      <p>Feed share <span class="mono">${shareTxt} %</span></p>
      <button id="openDB">Species data ${icon("arrow")}</button>
    </div>`;
  } else {
    div.innerHTML = `${structSvg}
      <div id="info">
        <div class="flex"><span class="cap">Selected Reactant</span><span class="tag r">${escapeHtml(role)}</span></div>
        <h2>${escapeHtml(displayName)} <span class="mute">·</span> ${chem(item.raw_name)}</h2>
        <p>Molar mass <span class="mono">${mw} g/mol</span></p>
        <p>Feed share <span class="mono">${shareTxt} %</span></p>
        <p>Geometry <span class="meta">${escapeHtml(structMeta.kind)}</span></p>
        <button id="openDB">Species data ${icon("arrow")}</button>
      </div>`;
  }
  reactEl.appendChild(div);
  $("openDB").onclick = () => openSpecies(item.raw_name);
}

function renderFeed() {
  $("docTitle").innerHTML = docLabel();
  $("feedCount").textContent = String(model.feed.length);
  const sum = totalMol() || 1;
  $("react").innerHTML = model.feed.map((f, i) => {
    const sel = i === focusIdx ? " selected-row" : "";
    const qtyStr = f.mol > 0 && (f.mol < 0.0001 || f.mol >= 1e5) ? f.mol.toExponential(3) : f.mol.toFixed(4);
    const delBtn = model.feed.length > 1
      ? `<button class="feed-del" data-del="${i}" title="Remove ${escapeHtml(f.raw_name)}" aria-label="Remove ${escapeHtml(f.raw_name)}">×</button>`
      : "";
    return `<div class="row feed${sel}" data-row-idx="${i}">
      <div class="feed-spec">
        <button style="padding:0" data-mol="${i}" class="${i === focusIdx ? "r" : ""}">${chem(f.raw_name)}</button>
        ${delBtn}
      </div>
      <input class="val qty" aria-label="${escapeHtml(f.raw_name)} mol" data-q="${i}" value="${qtyStr}">
      ${bar(f.mol / sum, false)}
    </div>`;
  }).join("");

  all("[data-mol]").forEach(btn => {
    btn.onclick = () => { focusIdx = +btn.dataset.mol; renderFeed(); };
  });
  all("[data-row-idx]").forEach(row => {
    row.onclick = ev => {
      if (ev.target.tagName === "INPUT" || ev.target.closest("[data-del]")) return;
      focusIdx = +row.dataset.rowIdx;
      renderFeed();
    };
  });
  all("[data-del]").forEach(btn => {
    btn.onclick = () => {
      remember();
      model.feed.splice(+btn.dataset.del, 1);
      if (focusIdx >= model.feed.length) focusIdx = model.feed.length - 1;
      markStale();
      renderFeed();
    };
  });
  all(".qty").forEach(inp => {
    const i = +inp.dataset.q;
    bindInput(inp, v => {
      if (v < 0 || v > 1e9) return false;
      model.feed[i].mol = v;
      markStale();
      renderFeed();
      return true;
    });
  });

  $("total").textContent = "Σ " + (totalMol() < 0.0001 ? totalMol().toExponential(3) : totalMol().toFixed(4)) + " mol";
  renderPhiBadges();
  renderElements();
  renderSelectedCard();
}

function renderElements() {
  const present = new Set();
  model.feed.forEach(f => {
    const sp = speciesById.get(f.raw_name);
    if (sp && sp.atoms) Object.keys(sp.atoms).forEach(el => present.add(el));
  });
  const order = ["C", "H", "O", "N", "Ar", "He"];
  $("elemBadges").innerHTML = order.filter(e => present.has(e)).map(e => `<span class="elem">${e}</span>`).join("");
}

function renderPhiBadges() {
  const phi = lastResult ? lastResult.phi : null;
  let txt = "Φ = —";
  if (phi && phi.value !== null && Number.isFinite(phi.value)) {
    const v = phi.value;
    txt = `Φ = ${v < 0.001 || v > 1e3 ? v.toExponential(3) : v.toFixed(3)} (${phi.status})`;
  } else if (phi) {
    txt = `Φ · ${phi.status}`;
  }
  $("phi").textContent = txt;
  $("ratio").textContent = txt;
}

function renderProducts() {
  const list = lastResult && lastResult.products ? lastResult.products : [];
  const filtered = list.filter(p => trace || p.mole_fraction >= 1e-6);
  const traceCount = list.filter(p => p.mole_fraction < 1e-6).length;
  const activeCount = list.filter(p => !model.disabled_products.includes(p.raw_name)).length;
  $("count").textContent = String(activeCount);

  if (!list.length) {
    const note = lastResult && lastResult.equilibrium_pending
      ? "W3-T2 Cantera 3.2 backend merge pending · enable Frozen for live variable-cp(T) NASA-7 solves."
      : (lastResult && !lastResult.ok ? escapeHtml(lastResult.message) : "Press Compute (F10) to solve.");
    $("products").innerHTML = `<div style="padding:20px 16px;color:var(--muted);font-size:12px">${note}</div>`;
    $("traceNote").textContent = "0 shown";
    return;
  }

  $("products").innerHTML = filtered.map(p => {
    const isTrace = p.mole_fraction < 1e-6;
    const checked = !model.disabled_products.includes(p.raw_name);
    return `<div class="row prod ${isTrace ? "mute" : ""}">
      <label class="check flex">
        <input type="checkbox" aria-label="${escapeHtml(p.raw_name)}" value="${escapeHtml(p.raw_name)}" ${checked ? "checked" : ""}>
        ${chem(p.raw_name)}
      </label>
      ${bar(p.mole_fraction, true)}
      <div class="right">${num(p.mole_fraction * 1e6, isTrace ? 4 : 2, isTrace)}</div>
    </div>`;
  }).join("");

  $("traceNote").textContent = trace
    ? `${filtered.length} shown · ${traceCount} trace (< 1e−6)`
    : `${filtered.length} shown · ${traceCount} traces hidden`;

  all(".check input").forEach(cb => {
    cb.onchange = () => {
      remember();
      const set = new Set(model.disabled_products);
      if (cb.checked) set.delete(cb.value); else set.add(cb.value);
      model.disabled_products = [...set];
      markStale();
      renderProducts();
    };
  });
}

function renderProps() {
  const s1 = lastResult ? lastResult.initial : null;
  const s2 = lastResult && lastResult.final_state ? lastResult.final_state : null;
  const pDec = pu() === "Pa" ? 1 : pu() === "atm" ? 6 : 4;
  const rLabel = !lastResult
    ? "—"
    : lastResult.frozen
      ? `Frozen ${lastResult.mode}`
      : lastResult.equilibrium_pending
        ? "Pending W3-T2"
        : stale ? `Stale · ${lastResult.source_label}` : "Equilibrium";

  const coreRows = [
    ["T", "Temperature", tu(), dispT(s1 ? s1.t_k : model.t1_k), dispT(s2 ? s2.t_k : NaN), 2, "temp"],
    ["P", "Pressure", pu(), dispP(s1 ? s1.p_pa : model.p1_pa), dispP(s2 ? s2.p_pa : NaN), pDec, "press"],
    ["ρ", "Density", "kg/m³", s1 ? s1.rho_kg_m3 : NaN, s2 ? s2.rho_kg_m3 : NaN, 5, null],
    ["h", "Enthalpy", "kJ/kg", s1 ? s1.h_kj_kg : NaN, s2 ? s2.h_kj_kg : NaN, 2, null],
    ["u", "Internal energy", "kJ/kg", s1 ? s1.u_kj_kg : NaN, s2 ? s2.u_kj_kg : NaN, 2, null],
    ["s", "Entropy", "kJ/(kg·K)", s1 ? s1.s_kj_kg_k : NaN, s2 ? s2.s_kj_kg_k : NaN, 4, null],
    ["MW", "Molar mass", "kg/kmol", s1 ? s1.mw_kg_kmol : NaN, s2 ? s2.mw_kg_kmol : NaN, 3, null],
    ["c<sub>p</sub>", "Heat capacity", "kJ/(kg·K)", s1 ? s1.cp_kj_kg_k : NaN, s2 ? s2.cp_kj_kg_k : NaN, 4, null],
    ["Γ<sub>s</sub>", "Isentropic exponent", "−", s1 ? s1.gamma_s : NaN, s2 ? s2.gamma_s : NaN, 4, null],
    ["a", "Sound speed", "m/s", s1 ? s1.a_m_s : NaN, s2 ? s2.a_m_s : NaN, 1, null],
  ];

  // Scrollable continuation rows (below 10 visible hero rows)
  const vRatio = s1 && s2 ? s2.v_m3_kg / s1.v_m3_kg : NaN;
  const pRatio = s1 && s2 ? s2.p_pa / s1.p_pa : NaN;
  const nRatio = s1 && s2 && s1.total_mol > 0 ? s2.total_mol / s1.total_mol : NaN;
  const extraRows = [
    ["v", "Specific volume", "m³/kg", s1 ? s1.v_m3_kg : NaN, s2 ? s2.v_m3_kg : NaN, 5, null],
    ["V₂/V₁", "Volume ratio", "−", 1.0, vRatio, 4, null],
    ["P₂/P₁", "Pressure ratio", "−", 1.0, pRatio, 4, null],
    ["N₂/N₁", "Mole ratio", "−", 1.0, nRatio, 4, null],
    ["c<sub>v</sub>", "Heat cap. (V)", "kJ/(kg·K)", s1 ? s1.cv_kj_kg_k : NaN, s2 ? s2.cv_kj_kg_k : NaN, 4, null],
  ];

  const allRows = coreRows.concat(extraRows);
  $("thermal").innerHTML = `<div class="row prop cap">
      <div><span class="dot r"></span>Reactants　<span class="meta">Frozen</span></div>
      <div>Thermodynamic Property</div>
      <div><span class="dot p"></span>Products　<span class="meta">${escapeHtml(rLabel)}</span></div>
    </div>`
    + allRows.map(([sym, name, unit, l, r, d, editId], i) => {
      const hero = i === 0 ? " hero" : "";
      const leftHtml = editId
        ? `<button data-edit="${editId}" title="Edit ${name}">${num(l, d)}${icon("pen", 13)}</button>`
        : num(l, d);
      let rNote = "";
      if (i === 9 && s2 && !lastResult.frozen) rNote = `<span class="prop-note">a<sub>eq</sub></span>`;
      else if (i === 9 && s2 && lastResult.frozen) rNote = `<span class="prop-note">a<sub>frz</sub></span>`;
      else if (i === 0 && lastResult && lastResult.delta_t_k !== null && Number.isFinite(lastResult.delta_t_k)) {
        const dt = lastResult.delta_t_k;
        rNote = `<span class="prop-note">Δ ${dt >= 0 ? "+" : ""}${dt.toFixed(1)} K</span>`;
      }
      return `<div class="row prop${hero}">
        <div class="prop-l">${leftHtml}</div>
        <div class="desc"><b>${sym}</b><span>${name}</span><small>${unit}</small></div>
        <div class="prop-r${i === 0 ? " p" : ""}">${num(r, d)}${rNote}</div>
      </div>`;
    }).join("");

  all("[data-edit]").forEach(b => {
    b.onclick = () => $(b.dataset.edit)?.select();
  });
}

function renderDrawer() {
  const r = lastResult;
  const env = windowEnv || {};
  const balHtml = r && r.element_balances && r.element_balances.length
    ? r.element_balances.map(b => `<p><span>${b.element}</span><span class="mono">${b.residual_kmol.toExponential(2)} kmol</span></p>`).join("")
    : `<p><span>Residuals</span><span class="mute">Not reported (CEA2 printout)</span></p>`;

  const cgHtml = r && r.const_gamma_compare
    ? `<article><span class="cap">var-c<sub>p</sub>(T) vs const-γ₁</span>
        <p>γ₁ (at T₁) <b class="mono">${r.const_gamma_compare.gamma1.toFixed(4)}</b></p>
        <p>T₂ const-γ <b class="mono">${r.const_gamma_compare.t2_const_gamma_k.toFixed(2)} K</b></p>
        <p>ΔT (real − const) <b class="mono r">${r.const_gamma_compare.dt_diff_k >= 0 ? "+" : ""}${r.const_gamma_compare.dt_diff_k.toFixed(2)} K</b></p>
        <p>P₂ const-γ <b class="mono">${(r.const_gamma_compare.p2_const_gamma_pa / 1e5).toFixed(4)} bar</b></p>
        <p>ΔP rel <b class="mono r">${r.const_gamma_compare.dp_rel_pct >= 0 ? "+" : ""}${r.const_gamma_compare.dp_rel_pct.toFixed(2)} %</b></p>
      </article>`
    : "";

  const diagList = r && r.diagnostics ? r.diagnostics.map(d => `<small>${escapeHtml(d)}</small>`).join("") : "";
  const resText = r && r.residual_value !== null && Number.isFinite(r.residual_value)
    ? `${r.residual_value.toExponential(3)} ${r.residual_unit}`
    : (r ? r.residual_unit || "Not reported" : "—");

  $("drawerBody").innerHTML = `
    <article>
      <span class="cap">Solver path</span>
      <p>State <b class="${r && r.ok ? (stale ? "warn" : "ok") : "warn"}">${r ? (stale ? "Stale" : escapeHtml(r.status_label)) : "Idle"}</b></p>
      <p>Backend <b>${r ? escapeHtml(r.method_label) : "gaseq-domain"}</b></p>
      <p>Path <b>${r ? escapeHtml(r.solver_path) : "—"}</b></p>
      <p>Constraint <b>${escapeHtml(model.mode)}${model.frozen ? " · Frozen" : " · Eq"}</b></p>
      <p>${r ? escapeHtml(r.residual_name) : "Residual"} <b class="mono">${escapeHtml(resText)}</b></p>
      <p>Elapsed <span class="mono">${r ? r.elapsed_ms.toFixed(2) + " ms" : "—"}</span></p>
      ${diagList}
    </article>
    ${cgHtml}
    <article>
      <span class="cap">Element balances</span>
      ${balHtml}
    </article>
    <article>
      <span class="cap">Window &amp; Material</span>
      <p>Chrome <b>${env.mica_active ? "Win11 Mica" : "Solid Fallback"}</b></p>
      <small>${escapeHtml(env.mica_reason || "")}</small>
      <p>OS Build <span class="mono">${escapeHtml(env.os_build || "—")}</span></p>
      <p>RDP / HC <span class="mono">${env.is_rdp ? "Yes" : "No"} / ${env.high_contrast ? "Yes" : "No"}</span></p>
    </article>
    <article>
      <span class="cap">Provenance</span>
      <small>Catalog · ${escapeHtml(catalog ? catalog.id : "")} (${catalog ? catalog.species_count : 0} species)</small>
      <code>${escapeHtml(r ? r.catalog_hash : (catalog ? catalog.catalog_hash : ""))}</code>
      <small>Input hash</small>
      <code>${escapeHtml(r ? r.input_hash : "—")}</code>
      <small>CEA2 B05 ref · SHA-256</small>
      <code>${escapeHtml(b05Ref ? b05Ref.sha256 : "—")}</code>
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
  all(".tu").forEach(e => { e.textContent = tu(); });
  all(".pu").forEach(e => { e.textContent = pu(); });
  $("temp").value = +dispT(model.t1_k).toPrecision(8);
  $("press").value = +dispP(model.p1_pa).toPrecision(8);
  renderTargetChips();
}

function renderAll() {
  renderControlStrip();
  renderFeed();
  renderProducts();
  renderProps();
  renderStatus();
  renderDrawer();
}

async function runSolve(silent = false) {
  if (busy || invalid) return;
  busy = true;
  renderStatus();
  $("compute").classList.add("busy");
  try {
    const req = {
      catalog_id: model.catalog_id,
      mode: model.mode,
      frozen: model.frozen,
      t1_k: model.t1_k,
      p1_pa: model.p1_pa,
      target_t2_k: model.mode === "TP" ? model.target_t2_k : null,
      target_p2_pa: ["TP", "HP", "SP"].includes(model.mode) ? model.target_p2_pa : null,
      target_v_ratio: model.mode === "UV" ? model.target_v_ratio : (model.mode === "SV" ? 1.0 / model.target_cr : null),
      target_cr: model.mode === "SV" ? model.target_cr : null,
      feed: model.feed,
      disabled_products: model.disabled_products,
    };
    lastResult = await invoke("solve_case", { req });
    stale = false;
    renderAll();
    if (!silent) toast(lastResult.message);
  } catch (err) {
    toast("Solve error: " + String(err));
  } finally {
    busy = false;
    $("compute").classList.remove("busy");
    renderStatus();
  }
}

async function restoreB05() {
  remember();
  model = baseModel();
  trace = true;
  focusIdx = 0;
  press("traces", true);
  await runSolve(true);
  toast("Restored B05 (CH₄ + 2 O₂ + 7.52 N₂ @ 298.15 K, 1 bar)");
}

// Modal helper
function openModal(title, contentHtml, onApply, submitLabel = "Apply") {
  $("title").textContent = title;
  $("form").innerHTML = contentHtml;
  $("error").textContent = "";
  $("apply").textContent = submitLabel;
  $("apply").onclick = async () => {
    const err = await onApply();
    if (err) $("error").textContent = err;
    else $("edit").close();
  };
  $("edit").showModal();
  $("form").querySelector("input,textarea,select")?.focus();
}
$("cancel").onclick = () => $("edit").close();

// Lossless TSV/CSV export via Rust encoder
async function buildDelimited(format) {
  const list = lastResult && lastResult.products && lastResult.products.length
    ? lastResult.products
    : model.feed.map(f => ({ raw_name: f.raw_name, mole_fraction: f.mol / (totalMol() || 1) }));
  const rows = [
    ["raw_name", "X_mol_per_mol", "ppm_molar", "mode", "frozen", "status", "catalog_hash"],
    ...list.map(p => [
      p.raw_name,
      String(p.mole_fraction),
      String(p.mole_fraction * 1e6),
      model.mode,
      String(model.frozen),
      stale ? "Stale" : (lastResult ? lastResult.status_label : "Draft"),
      lastResult ? lastResult.catalog_hash : (catalog ? catalog.catalog_hash : ""),
    ]),
  ];
  return invoke("format_export", { rows, format });
}

async function copyTsv() {
  const s = await buildDelimited("tsv");
  try {
    await navigator.clipboard.writeText(s);
    toast(`Copied TSV (${s.split("\r\n").length - 2} rows, lossless raw_name)`);
  } catch {
    openModal("Copy TSV · Ctrl+C", `<textarea rows="9" class="mono">${escapeHtml(s)}</textarea>`, () => null, "Done");
  }
}
async function exportCsv() {
  const s = await buildDelimited("csv");
  try {
    const path = await invoke("save_export_file", {
      name: `gaseq_export_${model.mode}_${model.frozen ? "frozen" : "eq"}.csv`,
      content: s,
      isBase64: false,
    });
    toast("Saved lossless CSV: " + path.split(/[\\/]/).pop());
  } catch (e) {
    openModal("Export CSV · Ctrl+C", `<textarea rows="9" class="mono">${escapeHtml(s)}</textarea>`, () => null, "Done");
  }
}

// Sweep tab (1,000 SAMPLE points — dual axis Linear/Log with 77 skipped breaks)
const sweepData = Array.from({ length: 1000 }, (_, i) => {
  const f = 0.5 + i / 999;
  const t = 1410 + 850 * Math.exp(-(((f - 1.04) / (f < 1.04 ? 0.38 : 0.5)) ** 2));
  const oh = i >= 323 && i < 400 ? 0 : 0.0034 * Math.exp(-(((f - 0.94) / 0.18) ** 2));
  return [f, t, oh];
});
const svgPath = (d, c = "var(--border-default)", w = 1, dash = "") =>
  `<path d="${d}" stroke="${c}" stroke-width="${w}" stroke-dasharray="${dash}" fill="none"/>`;
const svgLabel = (x, y, t, a = "middle", c = "var(--secondary)") =>
  `<text x="${x}" y="${y}" text-anchor="${a}" style="fill:${c}">${t}</text>`;

function renderSweepPlot() {
  if (view !== "sweep") return;
  const svg = $("plot");
  const w = svg.clientWidth || 1000, h = svg.clientHeight || 420;
  const L = 78, R = w - 90, B = h - 50, H = Math.max(80, B - 32);
  const X = i => L + i / 999 * (R - L);
  const Y = t => B - (t - 1200) / 1200 * H;
  const Z = x => B - H * (logAxis ? (Math.log10(x) + 7) / 5 : x / 0.004);
  geometry = { X, Y, Z, L, R, B, w, h, H };
  let s = "";
  for (let i = 0; i <= 5; i++) {
    const x = L + (R - L) * i / 5, y = B - H * i / 5;
    s += svgPath(`M${x} 32V${B} M${L} ${y}H${R}`)
      + svgLabel(x, B + 20, (0.5 + i * 0.2).toFixed(1))
      + svgLabel(L - 12, y + 4, String(1200 + i * 240), "end", "var(--accent)")
      + svgLabel(R + 12, y + 4, logAxis ? `1e${i - 7}` : (0.0008 * i).toFixed(4), "start", "var(--product)");
  }
  s += svgLabel(L, 20, "T (K)", "start", "var(--accent)")
    + svgLabel(R, 20, "X_OH (−)", "end", "var(--product)")
    + svgLabel(w / 2, h - 9, "Equivalence ratio Φ (−) · SAMPLE");
  for (const k of [1, 2]) {
    let d = "", prev = false;
    sweepData.forEach((a, i) => {
      if (k === 2 && logAxis && a[k] <= 0) { prev = false; return; }
      d += (prev ? "L" : "M") + X(i).toFixed(2) + " " + (k === 1 ? Y : Z)(a[k]).toFixed(2);
      prev = true;
    });
    s += svgPath(d, k === 1 ? "var(--accent)" : "var(--product)", 2.2, k === 2 ? "7 5" : "");
  }
  svg.innerHTML = s + `<g id="cross"></g>`;
  $("tip").hidden = true;
  $("skip").hidden = !logAxis;
  press("log", logAxis);
  press("linear", !logAxis);

  $("samples").innerHTML = `<div class="row srow cap"><span>Point</span><span>Φ (−)</span><span class="r">T (K) · Left</span><span class="p">X_OH (−) · Right</span><span>Status</span></div>`
    + sweepData.map(([f, t, z], i) => `<div class="row srow" data-point="${i}"><span class="mono mute">${i + 1}</span>${num(f, 6)}${num(t, 3)}${num(z, 5, true)}<span class="${logAxis && !z ? "warn" : "mute"}">${logAxis && !z ? "Skipped · X ≤ 0" : "SAMPLE"}</span></div>`).join("");
}

function setSweepCursor(i, sy) {
  if (!geometry) return;
  sweepIdx = Math.max(0, Math.min(i, 999));
  const { X, Y, Z, L, R, B } = geometry;
  const [f, t, z] = sweepData[sweepIdx];
  const x = X(sweepIdx), y = Math.max(32, Math.min(sy || Y(t), B));
  $("cross").innerHTML = svgPath(`M${x} 32V${B} M${L} ${y}H${R}`, "var(--muted)", 1, "3 4")
    + `<circle cx="${x}" cy="${Y(t)}" r="4" fill="var(--accent)"/>`
    + (logAxis && !z ? "" : `<circle cx="${x}" cy="${Z(z)}" r="4" fill="var(--product)"/>`);
  const tip = $("tip");
  tip.hidden = false;
  tip.innerHTML = `#${sweepIdx + 1} · Φ ${f.toFixed(6)}<br><span class="r">T　 ${t.toFixed(3)} K</span><br><span class="p">X_OH (−)　${z === 0 ? "0" : z.toExponential(5)} ${logAxis && !z ? "· skipped" : ""}</span>`;
  tip.style.left = (x > R - 290 ? x - tip.offsetWidth - 14 : x + 14) + "px";
  tip.style.top = Math.min(B - tip.offsetHeight, y + 12) + "px";
  document.querySelector(".selrow")?.classList.remove("selrow");
  const row = $("samples").children[sweepIdx + 1];
  if (row) { row.classList.add("selrow"); $("samples").scrollTop = Math.max(0, (sweepIdx - 3) * 26); }
}

function buildStandaloneSvg(width = 1200, height = 800) {
  const cs = getComputedStyle(root);
  const v = name => cs.getPropertyValue(name).trim();
  const bg = v("--bg-table-solid"), fg = v("--secondary"), mut = v("--border-default");
  const ac = v("--accent"), pr = v("--product"), warn = v("--warning");
  const L = 96, R = width - 110, T = 56, B = height - 68, H = B - T;
  const X = i => L + i / 999 * (R - L);
  const Y = t => B - (t - 1200) / 1200 * H;
  const Z = x => B - H * (logAxis ? (Math.log10(x) + 7) / 5 : x / 0.004);
  let body = `<rect width="${width}" height="${height}" fill="${bg}"/>`;
  body += `<text x="${L}" y="30" font-family="monospace" font-size="16" fill="${fg}">Gaseq RS · Sweep Φ (SAMPLE · 1,000 pts · ${logAxis ? "Log · 77 skipped" : "Linear"})</text>`;
  for (let i = 0; i <= 5; i++) {
    const x = L + (R - L) * i / 5, y = B - H * i / 5;
    body += `<path d="M${x} ${T}V${B} M${L} ${y}H${R}" stroke="${mut}" stroke-width="1" fill="none"/>`;
    body += `<text x="${x}" y="${B + 24}" text-anchor="middle" font-family="monospace" font-size="13" fill="${fg}">${(0.5 + i * 0.2).toFixed(1)}</text>`;
    body += `<text x="${L - 12}" y="${y + 4}" text-anchor="end" font-family="monospace" font-size="13" fill="${ac}">${1200 + i * 240}</text>`;
    body += `<text x="${R + 12}" y="${y + 4}" text-anchor="start" font-family="monospace" font-size="13" fill="${pr}">${logAxis ? `1e${i - 7}` : (0.0008 * i).toFixed(4)}</text>`;
  }
  if (logAxis) body += `<text x="${R}" y="30" text-anchor="end" font-family="monospace" font-size="14" fill="${warn}">77 skipped (X_OH ≤ 0)</text>`;
  for (const k of [1, 2]) {
    let d = "", prev = false;
    sweepData.forEach((a, i) => {
      if (k === 2 && logAxis && a[k] <= 0) { prev = false; return; }
      d += (prev ? "L" : "M") + X(i).toFixed(2) + " " + (k === 1 ? Y : Z)(a[k]).toFixed(2);
      prev = true;
    });
    body += `<path d="${d}" stroke="${k === 1 ? ac : pr}" stroke-width="2.5" stroke-dasharray="${k === 2 ? "9 6" : ""}" fill="none"/>`;
  }
  body += `<text x="${width / 2}" y="${height - 16}" text-anchor="middle" font-family="monospace" font-size="14" fill="${fg}">Equivalence ratio Φ (−) · SAMPLE</text>`;
  return `<?xml version="1.0" encoding="UTF-8"?><svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">${body}</svg>`;
}

async function exportSweepSvg() {
  const svg = buildStandaloneSvg(1200, 800);
  const path = await invoke("save_export_file", {
    name: `w3_sweep_${logAxis ? "log" : "linear"}_sample.svg`,
    content: svg,
    isBase64: false,
  });
  toast("Exported vector SVG: " + path.split(/[\\/]/).pop());
}

async function exportSweepPng() {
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
  const path = await invoke("save_export_file", {
    name: `w3_sweep_${logAxis ? "log" : "linear"}_sample_2400x1600.png`,
    content: b64,
    isBase64: true,
  });
  toast("Exported 2400×1600 PNG: " + path.split(/[\\/]/).pop());
}

// Species tab (real Rust-loaded nasa22_gas_he.yaml + Horner Cp(T))
const norm = s => s.toLowerCase().trim().replace(/[₀-₉]/g, c => c.charCodeAt(0) - 8320);
function highlight(text, q) {
  const safe = escapeHtml(text);
  if (!q) return safe;
  const idx = text.toLowerCase().indexOf(q);
  if (idx < 0) return safe;
  return escapeHtml(text.slice(0, idx)) + "<mark>" + escapeHtml(text.slice(idx, idx + q.length)) + "</mark>" + escapeHtml(text.slice(idx + q.length));
}
function filterSpecies(q) {
  if (!catalog) return [];
  const nq = norm(q);
  return catalog.species.filter(s =>
    s.raw_name.toLowerCase().includes(nq) || (s.zh || "").includes(nq)
  );
}
function renderCpPlot() {
  if (view !== "species" || !catalog) return;
  const sp = speciesById.get(selectedSpecies) || catalog.species[0];
  const svg = $("cp");
  if (!svg) return;
  const w = svg.clientWidth || 700, h = svg.clientHeight || 220;
  const L = 58, R = w - 48, B = h - 34;
  const lo = sp.ranges[0], hi = sp.ranges[sp.ranges.length - 1];
  const mid = sp.single_range ? hi : sp.ranges[1];
  const evalCp = t => {
    const coeffs = (sp.single_range || t <= mid) ? sp.coefficients[0] : sp.coefficients[1];
    // Horner method: a1 + T(a2 + T(a3 + T(a4 + T*a5))) * R (a6, a7 do not enter Cp)
    return (coeffs[0] + t * (coeffs[1] + t * (coeffs[2] + t * (coeffs[3] + t * coeffs[4])))) * R_MOLAR;
  };
  const vals = Array.from({ length: 301 }, (_, i) => evalCp(lo + (hi - lo) * i / 300));
  const min = Math.floor(Math.min(...vals) - 1);
  const max = Math.ceil(Math.max(...vals) + 1);
  const X = t => L + (R - L) * (t - lo) / (hi - lo);
  const Y = v => B - (B - 14) * (v - min) / (max - min || 1);
  let s = "";
  for (let j = 0; j <= 4; j++) {
    const v = min + (max - min) * j / 4;
    s += svgPath(`M${L} ${Y(v)}H${R}`) + svgLabel(L - 8, Y(v) + 4, v.toFixed(1), "end");
  }
  const ticks = sp.single_range ? [lo, 1000, 2000, 3000, 4000, 5000, hi] : [lo, mid, 2000, 3000, 4000, 5000, hi];
  const uniqTicks = [...new Set(ticks)].sort((a, b) => a - b);
  for (const t of uniqTicks) {
    s += svgLabel(X(t), B + 20, String(t)) + svgPath(`M${X(t)} 14V${B}`, (!sp.single_range && t === mid) ? "var(--product)" : "var(--border-subtle)", 1, "4 4");
  }
  const d = vals.map((v, i) => (i ? "L" : "M") + X(lo + (hi - lo) * i / 300).toFixed(2) + " " + Y(v).toFixed(2)).join("");
  svg.innerHTML = s + svgPath(d, "var(--accent)", 2.25) + svgLabel(R + 30, B + 20, "K");
}

function renderLibrary() {
  if (!catalog) return;
  const q = norm($("query").value);
  const hits = filterSpecies(q);
  $("matches").textContent = `${hits.length} / ${catalog.species_count}`;
  $("library").innerHTML = hits.map(sp =>
    `<button data-key="${escapeHtml(sp.raw_name)}" class="dbitem${selectedSpecies === sp.raw_name ? " active" : ""}">${chem(sp.raw_name)}<span class="mono mute">${highlight(sp.raw_name, q)}</span><span class="push mute">${highlight(sp.zh, q)}</span></button>`
  ).join("") || `<article>No results · 无匹配</article>`;

  all(".dbitem").forEach(btn => {
    btn.onclick = () => { selectedSpecies = btn.dataset.key; renderLibrary(); };
  });

  const sp = speciesById.get(selectedSpecies) || catalog.species[0];
  const lo = sp.ranges[0], hi = sp.ranges[sp.ranges.length - 1];
  const mid = sp.single_range ? hi : sp.ranges[1];
  const rowsHtml = [0, 1, 2, 3, 4, 5, 6].map(i =>
    `<div class="row crow"><span>a<sub>${i + 1}</sub></span>${num(sp.coefficients[0][i], 8, true)}${sp.single_range ? "<span>—</span>" : num(sp.coefficients[1][i], 8, true)}</div>`
  ).join("");
  $("detail").innerHTML = `
    <div class="head">
      <h2>${chem(sp.raw_name)}</h2>
      <span class="mono">${escapeHtml(sp.raw_name)}</span>
      <span class="tag r">NASA-7</span>
      <span class="push mono">${+sp.molecular_weight.toPrecision(8)} g/mol</span>
    </div>
    <div class="flex mute" style="padding:0 16px;align-items:center;border-bottom:1px solid var(--border-subtle);font-size:12px">
      ${escapeHtml(catalog.id)} · ${escapeHtml(sp.source_note)} <span class="push mono">${lo} – ${hi} K</span>
    </div>
    <div>
      <div class="row cap crow"><span>Coefficient</span><span class="r">${lo} – ${mid} K</span><span class="p">${sp.single_range ? "Single range" : `${mid} – ${hi} K`}</span></div>
      ${rowsHtml}
    </div>
    <div class="flex"><h3>Heat capacity · C<sub>p</sub>(T)</h3><span class="mute">J/(mol·K) · Horner · 301 pts</span><span class="push meta">${sp.single_range ? "Single range (no extrapolation)" : `Boundary · ${mid} K`}</span></div>
    <div class="chart"><svg id="cp" class="plot"></svg></div>`;
  renderCpPlot();
}

function openSpecies(rawName) {
  selectedSpecies = rawName;
  $("query").value = "";
  showView("species");
  document.querySelector(".dbitem.active")?.scrollIntoView({ block: "nearest" });
}
function showView(v) {
  view = v;
  ["eq", "sweep", "species"].forEach(k => { $(k).hidden = k !== view; });
  all("nav button").forEach(b => b.setAttribute("aria-pressed", String(v === b.dataset.view)));
  toggleDrawer(false);
  renderStatus();
  if (v === "species") renderLibrary();
  if (v === "sweep") requestAnimationFrame(renderSweepPlot);
  if (v === "eq") requestAnimationFrame(renderSelectedCard);
}
function toggleDrawer(open) {
  $("drawer").hidden = !open;
  press("details", open);
  if (open) renderDrawer();
}

// Command palette (Ctrl+K) with IME guard
let palHit = 0;
function renderPalette() {
  $("find").dataset.last = $("find").value;
  const q = norm($("find").value);
  palHit = 0;
  const cmds = [
    ["Equilibrium", "平衡", () => showView("eq")],
    ["Sweep", "扫描", () => showView("sweep")],
    ["Species", "物种", () => showView("species")],
    ["Details", "诊断", () => toggleDrawer(true)],
    ["Theme", "主题", () => $("theme").click()],
    ["SV CR=10 Frozen", "等熵压缩 10", () => {
      model.mode = "SV"; model.frozen = true; model.target_cr = 10; model.target_v_ratio = 0.1;
      showView("eq"); runSolve();
    }],
  ].filter(([a, b]) => a.toLowerCase().includes(q) || b.includes(q));
  const spHits = filterSpecies(q).map(s => [s.raw_name, s.zh, () => openSpecies(s.raw_name)]);
  const allHits = cmds.concat(spHits);
  $("hits").innerHTML = allHits.map(([a, b], i) =>
    `<button class="${i ? "" : "active"}">${speciesById.has(a) ? chem(a) : icon("arrow")}<span>${highlight(a, q)}</span><span class="mute push">${highlight(b, q)}</span></button>`
  ).join("") || `<p>No results · 无匹配</p>`;
  all("#hits button").forEach((btn, i) => {
    btn.onclick = () => { $("palette").close(); allHits[i][2](); };
  });
}

// Evidence measurement (decimal-point slot spread <= 1px across all columns)
async function collectAndReportEvidence() {
  const spread = selector => {
    const dots = all(selector).map(el => el.getBoundingClientRect()).filter(r => r.width > 0 || r.height > 0);
    if (!dots.length) return { count: 0, spread_px: 0, min_x: null, max_x: null };
    const xs = dots.map(r => r.x);
    const min = Math.min(...xs), max = Math.max(...xs);
    return { count: dots.length, spread_px: +(max - min).toFixed(4), min_x: +min.toFixed(3), max_x: +max.toFixed(3) };
  };
  const fig = $("figure");
  const payload = {
    tag: BOOT.tag || "default",
    view,
    theme: root.dataset.theme,
    devicePixelRatio: window.devicePixelRatio,
    innerWidth: window.innerWidth,
    innerHeight: window.innerHeight,
    window_env: windowEnv,
    dot_slots: {
      reactants_X: spread("#react .bar .num > i:nth-child(2)"),
      products_X: spread("#products .bar .num > i:nth-child(2)"),
      products_ppm: spread("#products .prod > div.right .num > i:nth-child(2)"),
      props_left: spread("#thermal .prop-l .num > i:nth-child(2)"),
      props_right: spread("#thermal .prop-r .num > i:nth-child(2)"),
    },
    selected_reactant_card: fig ? {
      collapsed: fig.classList.contains("collapsed"),
      no_struct: fig.classList.contains("no-struct"),
      has_svg: Boolean(fig.querySelector("#mol")),
      height: Math.round(fig.getBoundingClientRect().height),
      text: fig.innerText.replace(/\s+/g, " ").trim().slice(0, 120),
    } : null,
    panel_boxes: {
      header: Math.round(document.querySelector("header").getBoundingClientRect().height),
      strip: Math.round($("strip").getBoundingClientRect().height),
      drawer: $("drawer").hidden ? 0 : Math.round($("drawer").getBoundingClientRect().width),
      thermal: Math.round($("thermal").getBoundingClientRect().height),
    },
    solve_summary: lastResult ? {
      ok: lastResult.ok,
      mode: lastResult.mode,
      frozen: lastResult.frozen,
      status_label: lastResult.status_label,
      t2_k: lastResult.final_state ? lastResult.final_state.t_k : null,
      p2_pa: lastResult.final_state ? lastResult.final_state.p_pa : null,
      residual_name: lastResult.residual_name,
      residual_value: lastResult.residual_value,
      residual_unit: lastResult.residual_unit,
      const_gamma_compare: lastResult.const_gamma_compare,
    } : null,
    species_count: catalog ? catalog.species_count : 0,
  };
  await invoke("report_evidence", {
    kind: `metrics_${BOOT.tag || "default"}.json`,
    payload: JSON.stringify(payload, null, 2),
  });
}

function wireEvents() {
  // Real native frameless window controls
  $("winMin").onclick = () => invoke("win_minimize");
  $("winMax").onclick = () => invoke("win_toggle_maximize");
  $("winClose").onclick = () => invoke("win_close");

  // Theme toggle
  $("theme").onclick = () => {
    const goDark = root.dataset.theme === "light";
    root.dataset.theme = goDark ? "dark" : "light";
    $("theme").innerHTML = icon(goDark ? "sun" : "moon");
  };

  all("nav button").forEach(b => { b.onclick = () => showView(b.dataset.view); });
  $("details").onclick = $("diag").onclick = $("status").onclick = () => toggleDrawer($("drawer").hidden);
  $("dismiss").onclick = () => toggleDrawer(false);

  $("mode").onchange = e => {
    remember();
    model.mode = e.target.value;
    if (model.mode === "SV" && model.target_cr <= 1.0) {
      model.target_cr = 10.0;
      model.target_v_ratio = 0.1;
    }
    markStale();
    renderControlStrip();
  };
  $("freeze").onclick = () => {
    remember();
    model.frozen = !model.frozen;
    press("freeze", model.frozen);
    markStale();
    renderProps();
  };
  $("tunit").onchange = e => { model.tunit = e.target.value; renderAll(); };
  $("punit").onchange = e => { model.punit = e.target.value; renderAll(); };
  bindInput($("temp"), v => {
    const k = parseT(v);
    if (k <= 0 || k > 20000) return false;
    model.t1_k = k; markStale(); return true;
  });
  bindInput($("press"), v => {
    const pa = parseP(v);
    if (pa <= 0 || pa > 1e12) return false;
    model.p1_pa = pa; markStale(); renderTargetChips(); return true;
  });

  $("traces").onclick = () => { trace = !trace; press("traces", trace); renderProducts(); };
  $("reset").onclick = restoreB05;
  $("undo").onclick = () => {
    if (!historyStack.length) return toast("No edits to undo");
    model = JSON.parse(historyStack.pop());
    markStale();
    renderAll();
  };
  $("compute").onclick = () => runSolve(false);

  $("addFeed").onclick = () => {
    const existing = new Set(model.feed.map(f => f.raw_name));
    const opts = catalog.species
      .filter(s => !existing.has(s.raw_name))
      .map(s => `<option value="${escapeHtml(s.raw_name)}">${escapeHtml(s.raw_name)} ${s.zh ? "· " + escapeHtml(s.zh) : ""}</option>`)
      .join("");
    if (!opts) return toast("All 22 species already in feed");
    openModal("Add Reactant · nasa22_gas_he", `<label style="display:grid;gap:6px">Species<select id="addSp" style="background:var(--bg-input);border:1px solid var(--border-default);height:28px;border-radius:6px">${opts}</select></label><label style="display:grid;gap:6px">Amount (mol)<input id="addMol" value="0.5"></label>`, () => {
      const name = $("addSp").value;
      const mol = Number($("addMol").value);
      if (!Number.isFinite(mol) || mol <= 0 || mol > 1e9) return "Enter positive finite amount in mol";
      remember();
      model.feed.push({ raw_name: name, mol });
      focusIdx = model.feed.length - 1;
      markStale();
      renderFeed();
      return null;
    }, "Add");
  };

  $("phi").onclick = $("setPhi").onclick = () => {
    const curPhi = lastResult && lastResult.phi && lastResult.phi.value ? lastResult.phi.value : 1.0;
    openModal("Set equivalence ratio (gaseq-domain::phi)", `<label style="display:grid;gap:6px">Target Φ<input id="newPhi" value="${curPhi}"></label><small>Scales fuel stream proportionally; oxidizer &amp; diluent fixed.</small>`, async () => {
      const x = Number($("newPhi").value);
      if (!Number.isFinite(x) || x <= 0 || x > 100) return "Enter Φ in (0, 100]";
      try {
        const [newFeed, phiDto] = await invoke("set_phi_preview", {
          catalogId: model.catalog_id,
          t1K: model.t1_k,
          p1Pa: model.p1_pa,
          feed: model.feed,
          targetPhi: x,
        });
        remember();
        model.feed = newFeed;
        if (lastResult) lastResult.phi = phiDto;
        markStale();
        renderFeed();
        toast(`Set Φ = ${phiDto.value.toFixed(4)} (scaled fuel stream)`);
        return null;
      } catch (e) {
        return String(e);
      }
    });
  };

  $("toP").onclick = () => {
    if (!lastResult || !lastResult.products.length) return toast("No products to filter");
    openModal("R » P · Candidate selection", "<p>Keep only species present in the current feed within the displayed product set.</p>", () => {
      const keep = new Set(model.feed.map(f => f.raw_name));
      remember();
      model.disabled_products = lastResult.products.map(p => p.raw_name).filter(k => !keep.has(k));
      markStale();
      renderProducts();
      return null;
    });
  };
  $("toR").onclick = () => toast("R « P unavailable · full transfer snapshot requires W3-T2 equilibrium backend");
  $("paste").onclick = () => {
    const def = model.feed.map(f => `${f.raw_name}\t${f.mol}`).join("\n");
    openModal("Paste TSV · Feed", `<small>One raw ID and positive mol amount per row · Tab separated</small><textarea rows="6" id="tsv" class="mono">${escapeHtml(def)}</textarea>`, () => {
      const lines = $("tsv").value.trim().split(/\r?\n/).filter(Boolean);
      const next = [], seen = new Set();
      for (const line of lines) {
        const [k, v, ...extra] = line.split("\t");
        const val = Number(v);
        if (!speciesById.has(k) || extra.length || seen.has(k) || !Number.isFinite(val) || val <= 0 || val > 1e9) {
          return `Invalid row: ${line}`;
        }
        seen.add(k);
        next.push({ raw_name: k, mol: val });
      }
      if (!next.length) return "Feed cannot be empty";
      remember();
      model.feed = next;
      focusIdx = 0;
      markStale();
      renderFeed();
      return null;
    });
  };
  $("copy").onclick = $("pcopy").onclick = copyTsv;
  $("exportCsv").onclick = exportCsv;

  // Sweep controls
  $("linear").onclick = () => { logAxis = false; renderSweepPlot(); };
  $("log").onclick = () => { logAxis = true; renderSweepPlot(); };
  $("expSvg").onclick = exportSweepSvg;
  $("expPng").onclick = exportSweepPng;
  $("chart").onpointermove = e => {
    if (!geometry) return;
    const box = $("plot").getBoundingClientRect();
    setSweepCursor(Math.round((e.clientX - box.left - geometry.L) * 999 / (geometry.R - geometry.L)), e.clientY - box.top);
  };
  $("chart").onpointerleave = () => { if ($("cross")) $("cross").innerHTML = ""; $("tip").hidden = true; };
  $("chart").onkeydown = e => {
    if (e.key.startsWith("Arrow")) { e.preventDefault(); setSweepCursor(sweepIdx + (e.key === "ArrowLeft" ? -1 : 1)); }
  };
  $("samples").onclick = e => {
    const row = e.target.closest("[data-point]");
    if (row) setSweepCursor(+row.dataset.point);
  };

  // Species filter with IME guard
  $("query").oninput = e => {
    if (!composing && !e.isComposing) {
      const hits = filterSpecies(e.target.value);
      if (hits.length) selectedSpecies = hits[0].raw_name;
      renderLibrary();
    }
  };

  // Search palette with IME guard
  $("search").onclick = () => {
    $("find").value = "";
    renderPalette();
    $("palette").showModal();
    $("find").focus();
  };
  $("find").oninput = e => {
    if (!composing && !e.isComposing && $("find").value !== $("find").dataset.last) renderPalette();
  };
  document.addEventListener("compositionstart", () => {
    composing = true;
    $("ime").textContent = "中文组词中";
  });
  document.addEventListener("compositionend", e => {
    composing = false;
    $("ime").textContent = "中 / EN";
    if (e.target === $("find")) renderPalette();
    if (e.target === $("query")) $("query").oninput(e);
  });
  document.addEventListener("keydown", e => {
    if (composing || e.isComposing || e.keyCode === 229) return;
    if ($("edit").open) return;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault(); $("search").click(); return;
    }
    if ($("palette").open) {
      const btns = all("#hits button");
      if (!btns.length || e.target !== $("find")) return;
      if (e.key === "Enter") { e.preventDefault(); btns[palHit].click(); }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        btns[palHit].classList.remove("active");
        palHit = (palHit + (e.key === "ArrowDown" ? 1 : -1) + btns.length) % btns.length;
        btns[palHit].classList.add("active");
        btns[palHit].scrollIntoView({ block: "nearest" });
      }
      return;
    }
    if (e.key === "Escape") toggleDrawer(false);
    if (view === "eq" && e.key === "F10") {
      e.preventDefault();
      if (!e.repeat) { document.activeElement?.blur(); runSolve(false); }
    }
  });

  new ResizeObserver(() => {
    if (view === "eq") renderSelectedCard();
    if (view === "sweep") renderSweepPlot();
    if (view === "species") renderCpPlot();
  }).observe($("app"));
}

async function init() {
  hydrateIcons();
  const data = await invoke("bootstrap");
  catalog = data.catalog;
  speciesById = new Map(catalog.species.map(s => [s.raw_name, s]));
  b05Ref = data.b05;
  windowEnv = data.window_env;

  const isSolid = Boolean(BOOT.solid || !windowEnv.mica_active);
  $("app").classList.add(isSolid ? "solid" : "mica");
  if (isSolid) document.body.classList.add("solid-mode");
  if (BOOT.light) {
    root.dataset.theme = "light";
    $("theme").innerHTML = icon("moon");
  }

  model = baseModel();
  if (BOOT.mode) model.mode = BOOT.mode;
  if (BOOT.frozen) model.frozen = true;
  if (BOOT.cr && Number.isFinite(BOOT.cr)) {
    model.target_cr = BOOT.cr;
    model.target_v_ratio = 1.0 / BOOT.cr;
  }
  if (BOOT.addFeed6) {
    model.feed = [
      { raw_name: "CH4", mol: 1.0 },
      { raw_name: "O2", mol: 2.0 },
      { raw_name: "N2", mol: 7.52 },
      { raw_name: "H2O", mol: 0.2 },
      { raw_name: "CO2", mol: 0.1 },
      { raw_name: "Ar", mol: 0.09 },
    ];
  }
  if (typeof BOOT.selectMol === "number") {
    focusIdx = Math.max(0, Math.min(BOOT.selectMol, model.feed.length - 1));
  }
  if (BOOT.logAxis) logAxis = true;
  if (BOOT.species && speciesById.has(BOOT.species)) selectedSpecies = BOOT.species;

  wireEvents();
  await runSolve(true);
  if (BOOT.view && BOOT.view !== "eq") showView(BOOT.view);
  if (BOOT.drawer) toggleDrawer(true);

  if (BOOT.evidence) {
    setTimeout(async () => {
      await collectAndReportEvidence().catch(() => {});
      if (BOOT.view === "sweep" && BOOT.logAxis) {
        await exportSweepSvg().catch(() => {});
        await exportSweepPng().catch(() => {});
      }
    }, 350);
  }
}

init().catch(err => {
  document.body.innerHTML = `<pre style="padding:20px">${escapeHtml(String(err))}</pre>`;
});
