
"use strict";

const viewportMargin = 8;
const clamp = (value, low, high) => Math.max(low, Math.min(high, value));
const viewportSize = () => ({
  w: Math.min(innerWidth, visualViewport?.width ?? innerWidth),
  h: Math.min(innerHeight, visualViewport?.height ?? innerHeight),
});

function placePopover(node, anchor, list = false) {
  const {w, h} = viewportSize();
  const m = viewportMargin;
  node.style.maxWidth = Math.max(0, w - 2 * m) + "px";
  if (list) {
    const below = h - m - anchor.bottom - 4;
    const above = anchor.top - 4 - m;
    node.style.maxHeight = "280px";
    node.style.minWidth = Math.min(w - 2 * m, anchor.width) + "px";
    const up = node.getBoundingClientRect().height > below && above > below;
    node.style.maxHeight = clamp(up ? above : below, 0, 280) + "px";
    const size = node.getBoundingClientRect();
    node.style.left = clamp(anchor.left, m, w - size.width - m) + "px";
    node.style.top = clamp(up ? anchor.top - 4 - size.height : anchor.bottom + 4, m, h - size.height - m) + "px";
    return;
  }
  node.style.maxHeight = Math.max(0, h - 2 * m) + "px";
  const size = node.getBoundingClientRect();
  const right = anchor.right + m;
  const left = anchor.left - size.width - m;
  const side = right + size.width <= w - m ? right : left >= m ? left : null;
  const y = side !== null ? anchor.top : anchor.bottom + 4 + size.height <= h - m
    ? anchor.bottom + 4 : anchor.top - 4 - size.height;
  node.style.left = clamp(side ?? anchor.left, m, w - size.width - m) + "px";
  node.style.top = clamp(y, m, h - size.height - m) + "px";
}

let modeIndex = -1;
let modeDescribed = null;
let modeTimer;
let modeTracking = false;
let modeSuppressed = false;
const modeOptions = () => Array.from($("mode").options);

function syncMode() {
  const select = $("mode"), trigger = $("modeTrigger");
  const current = select.selectedOptions[0];
  $("modeText").textContent = current?.textContent ?? "";
  $("modeText").dataset.short = current?.value ?? "";
  trigger.disabled = select.disabled;
  modeOptions().forEach(opt => {
    const item = $("modeOpt-" + opt.value);
    item.textContent = opt.textContent;
    item.setAttribute("aria-selected", String(opt.selected));
  });
  if (trigger.disabled) closeMode();
  else if (!$("modeTip").hidden) modeTooltip();
}

function trackMode(enable) {
  if (enable === modeTracking) return;
  modeTracking = enable;
  const method = enable ? "addEventListener" : "removeEventListener";
  window[method]("scroll", layoutMode, true);
  window[method]("resize", layoutMode);
  visualViewport?.[method]("resize", layoutMode);
  visualViewport?.[method]("scroll", layoutMode);
}

function layoutMode() {
  const list = $("modeList"), tip = $("modeTip");
  if (!list.hidden) placePopover(list, $("modeTrigger").getBoundingClientRect(), true);
  if (!tip.hidden && modeDescribed) {
    const row = modeDescribed.getBoundingClientRect();
    if (!list.hidden) {
      const bounds = list.getBoundingClientRect();
      placePopover(tip, {left:bounds.left,right:bounds.right,top:row.top,bottom:row.bottom});
    } else {
      placePopover(tip,row);
    }
  }
}

function hideModeTip() {
  $("modeTip").hidden = true;
  modeDescribed?.removeAttribute("aria-describedby");
  modeDescribed = null;
  if ($("modeList").hidden) trackMode(false);
}

function modeTooltip() {
  if (modeSuppressed || $("modeTrigger").disabled) return;
  const expanded = !$("modeList").hidden && modeIndex >= 0;
  const current = expanded ? modeOptions()[modeIndex] : $("mode").selectedOptions[0];
  if (!current) return;
  const tip = $("modeTip");
  modeDescribed?.removeAttribute("aria-describedby");
  modeDescribed = expanded ? $("modeOpt-" + current.value) : $("modeTrigger");
  tip.replaceChildren(...(i18n.getLang() === "zh" ? ["zh","en"] : ["en","zh"]).map(lang => {
    const line = document.createElement("div");
    line.lang = lang;
    line.textContent = i18n.DICT[lang]["strip.modeTitle." + current.value];
    return line;
  }));
  tip.hidden = false;
  modeDescribed.setAttribute("aria-describedby", "modeTip");
  trackMode(true);
  layoutMode();
}

function closeMode(suppress = false) {
  modeSuppressed = suppress;
  modeIndex = -1;
  $("modeList").hidden = true;
  $("modeTrigger").setAttribute("aria-expanded", "false");
  $("modeTrigger").removeAttribute("aria-activedescendant");
  all(".mode-highlight", $("modeList")).forEach(item => item.classList.remove("mode-highlight"));
  hideModeTip();
}

function highlightMode(index, scroll = true) {
  if ($("modeList").hidden) return;
  const options = modeOptions();
  modeIndex = clamp(index, 0, options.length - 1);
  options.forEach((opt, i) => $("modeOpt-" + opt.value).classList.toggle("mode-highlight", i === modeIndex));
  const active = $("modeOpt-" + options[modeIndex].value);
  $("modeTrigger").setAttribute("aria-activedescendant", active.id);
  if (scroll) active.scrollIntoView({block:"nearest"});
  modeTooltip();
}

function openMode(step = 0) {
  modeSuppressed = false;
  $("modeList").hidden = false;
  $("modeTrigger").setAttribute("aria-expanded", "true");
  layoutMode();
  highlightMode($("mode").selectedIndex + step);
}

function commitMode() {
  const select = $("mode");
  const value = modeOptions()[modeIndex].value;
  closeMode(true);
  if (value !== select.value) {
    select.value = value;
    select.dispatchEvent(new Event("change", {bubbles:true}));
  }
}

function wireMode() {
  const trigger = $("modeTrigger"), list = $("modeList"), tip = $("modeTip");
  const region = node => node && [$("modeWrap"), list, tip].some(el => el.contains(node));
  const enter = () => { clearTimeout(modeTimer); modeSuppressed = false; modeTooltip(); };
  const leave = event => {
    if (region(event.relatedTarget)) return;
    modeTimer = setTimeout(() => {
      if (document.activeElement !== trigger && ![trigger,list,tip].some(el => el.matches(":hover"))) hideModeTip();
    }, 110);
  };
  trigger.onfocus = enter;
  trigger.onblur = leave;
  for (const node of [trigger,list,tip]) {
    node.addEventListener("pointerenter", event => {
      clearTimeout(modeTimer);
      if (node === trigger && !region(event.relatedTarget)) enter();
    });
    node.addEventListener("pointerleave", leave);
  }
  trigger.onclick = () => list.hidden ? openMode() : closeMode(true);
  trigger.onkeydown = event => {
    if (composing || event.isComposing || event.keyCode === 229) return;
    const {key, altKey} = event;
    if (key === "Tab") { closeMode(); return; }
    if (key === "Escape") closeMode(true);
    else if (key === " " || key === "Enter") list.hidden ? openMode() : commitMode();
    else if (key === "ArrowDown" || key === "ArrowUp") {
      const step = key === "ArrowDown" ? 1 : -1;
      list.hidden ? openMode(altKey && step === 1 ? 0 : step) : highlightMode(modeIndex + step);
    } else if (!list.hidden && (key === "Home" || key === "End")) {
      highlightMode(key === "Home" ? 0 : modeOptions().length - 1);
    } else return;
    event.preventDefault();
    event.stopPropagation();
  };
  list.onpointerdown = event => event.preventDefault();
  list.onpointermove = event => {
    const row = event.target.closest('[role="option"]');
    if (row) highlightMode(Array.from(list.children).indexOf(row), false);
  };
  list.onclick = event => {
    if (list.hidden) return;
    const row = event.target.closest('[role="option"]');
    if (!row) return;
    highlightMode(Array.from(list.children).indexOf(row), false);
    commitMode();
  };
  document.addEventListener("pointerdown", event => {
    if (!region(event.target) && (!list.hidden || !tip.hidden)) closeMode(true);
  }, true);
}

const searchKey = value => String(value ?? "").normalize("NFKC").trim().toLowerCase();
function speciesMatch(field, query) {
  if (field === query) return 0;
  if (field.startsWith(query)) return 1;
  if (field.includes(query)) return 2;
  let position = 0;
  for (const letter of field) if (letter === query[position]) position += letter.length;
  return position === query.length ? 3 : Infinity;
}

function compareSpeciesKeys(a, b) {
  const left = Array.from(a), right = Array.from(b);
  for (let i = 0; i < Math.min(left.length, right.length); i++) {
    const diff = left[i].codePointAt(0) - right[i].codePointAt(0);
    if (diff) return diff;
  }
  return left.length - right.length;
}

// Example mixtures (C3Mech V4.2.0 species names). Amounts in mol; every preset has Φ = 1.0.
const EXAMPLE_PRESETS = [
  {id:"ch4-air", zh:"甲烷 / 空气", en:"Methane / air", t1_k:298.15, p1_pa:1e5, phi:1.0,
    feed:[["CH4",1.0],["O2",2.0],["N2",7.52]]},
  {id:"ch4-c4h10-air", zh:"甲烷 + 正丁烷双燃料 / 空气", en:"Methane + n-butane dual fuel / air", t1_k:300.0, p1_pa:1e5, phi:1.0,
    feed:[["CH4",1.0],["C4H10",0.5],["O2",5.25],["N2",19.74]]},
  {id:"h2-air", zh:"氢气 / 空气", en:"Hydrogen / air", t1_k:298.15, p1_pa:1e5, phi:1.0,
    feed:[["H2",2.0],["O2",1.0],["N2",3.76]]},
  {id:"h2-o2", zh:"氢氧推进剂", en:"Hydrogen / oxygen propellant", t1_k:298.15, p1_pa:1e5, phi:1.0,
    feed:[["H2",2.0],["O2",1.0]]},
  {id:"c3h8-air", zh:"丙烷 / 空气", en:"Propane / air", t1_k:298.15, p1_pa:1e5, phi:1.0,
    feed:[["C3H8",1.0],["O2",5.0],["N2",18.8]]},
  {id:"nh3-h2-air", zh:"氨 / 氢混燃 + 空气", en:"Ammonia / hydrogen blend + air", t1_k:300.0, p1_pa:1e5, phi:1.0,
    feed:[["NH3",1.0],["H2",0.5],["O2",1.0],["N2",3.76]]},
  {id:"syngas-air", zh:"合成气 (CO + H2) / 空气", en:"Syngas (CO + H2) / air", t1_k:298.15, p1_pa:1e5, phi:1.0,
    feed:[["CO",1.0],["H2",1.0],["O2",1.0],["N2",3.76]]},
  {id:"c2h4-air", zh:"乙烯 / 空气", en:"Ethylene / air", t1_k:298.15, p1_pa:1e5, phi:1.0,
    feed:[["C2H4",1.0],["O2",3.0],["N2",11.28]]},
  {id:"nc7h16-air", zh:"正庚烷 / 空气", en:"n-Heptane / air", t1_k:300.0, p1_pa:1e5, phi:1.0,
    feed:[["NC7H16",1.0],["O2",11.0],["N2",41.36]]},
];
const presetLabel = preset => i18n.getLang() === "zh" ? preset.zh : preset.en;
const presetPressure = pa => (pa / 1e5) + " bar";
const presetSummary = preset => preset.feed.map(([name, mol]) => name + " " + mol).join(" · ") +
  " mol — " + preset.t1_k + " K, " + presetPressure(preset.p1_pa) + ", Φ=" + preset.phi.toFixed(1);

// Rollback-safe: every async step (db_apply expansion) finishes before any state is touched.
async function loadExamplePreset(preset) {
  const names = preset.feed.map(([name]) => name);
  const revision = rev, config = activeConfig, version = dbVersion;
  const lib = activeDbLabel();
  const missing = names.filter(name => !speciesById.has(name));
  let prepared = null;
  if (missing.length) {
    let lacking = missing;
    try {
      if (!config || model.graphite || isWave()) throw Error("no expandable library");
      const subset = catalog.species.map(species => species.raw_name);
      prepared = await prepareThermo(config, [...subset, ...names], true);
      lacking = names.filter(name => !prepared.applied.resolved[name]);
    } catch (error) {
      if (revision !== rev) throw Error(t("preset.errStale"));
      prepared = null;
    }
    if (revision !== rev || activeConfig !== config || dbVersion !== version) throw Error(t("preset.errStale"));
    if (!prepared || lacking.length) throw Error(t("preset.errMissing", {lib, species: (lacking.length ? lacking : missing).join(", ")}));
  }
  const rawOf = name => prepared ? prepared.applied.resolved[name] : name;
  const feed = preset.feed.map(([name, mol]) => ({raw_name:rawOf(name), mol}));
  remember();
  if (prepared) commitThermo(prepared, config);
  model.feed = feed;
  model.t1_k = preset.t1_k;
  model.p1_pa = preset.p1_pa;
  selectedFeed = feed[0].raw_name;
  markStale("reason.preset");
  $("edit").close();
  renderAll();
  toast(t("preset.loaded", {name:presetLabel(preset)}));
  await runSolve();
}

function presetBarHtml() {
  const title = escapeHtml(t("preset.title"));
  return '<div id="mPresetBar" class="preset-bar" role="group" aria-labelledby="mPresetLabel">' +
    '<label id="mPresetLabel" for="mPreset" title="示例混合物预设 / Example Mixtures">' + title + '</label>' +
    '<div class="preset-row"><span class="dsel"><select id="mPreset" class="preset-select"><option value="">' + escapeHtml(t("preset.choose")) + '</option>' +
    EXAMPLE_PRESETS.map(p => '<option value="' + p.id + '">' + escapeHtml(presetLabel(p)) + '</option>').join("") +
    '</select></span><button type="button" id="mPresetApply" class="preset-apply" disabled title="导入示例 / Load Preset">' +
    escapeHtml(t("preset.load")) + '</button></div>' +
    '<small id="mPresetInfo" class="preset-info">' + escapeHtml(t("preset.hint")) + '</small></div>';
}

function wirePresetBar() {
  const select = $("mPreset"), apply = $("mPresetApply"), info = $("mPresetInfo");
  const chosen = () => EXAMPLE_PRESETS.find(p => p.id === select.value);
  let loading = false;
  select.onchange = () => {
    const preset = chosen();
    apply.disabled = !preset;
    info.textContent = preset ? presetSummary(preset) : t("preset.hint");
    $("error").textContent = "";
  };
  apply.onclick = async () => {
    const preset = chosen();
    if (!preset || loading) return;
    loading = true;
    apply.disabled = true;
    $("error").textContent = "";
    try {
      await loadExamplePreset(preset);
    } catch (error) {
      if ($("edit").open && $("mPreset") === select) $("error").textContent = String(error?.message ?? error);
    } finally {
      loading = false;
      if ($("mPreset") === select) apply.disabled = !chosen();
    }
  };
}

function openFeedPicker() {
  if (!catalog) return;
  const speciesLabel = escapeHtml(t("modal.species"));
  openModal(t("modal.addTitle"),
    presetBarHtml() + '<label for="mSp">' + speciesLabel + '</label><input id="mSp" role="combobox" autocomplete="off" ' +
    'aria-autocomplete="list" aria-controls="mSpList" aria-expanded="false">' +
    '<div id="mSpCount" class="meta" role="status"></div><div id="mSpList" role="listbox" aria-label="' + speciesLabel + '" hidden></div>' +
    '<label>' + escapeHtml(t("modal.amountMol")) + '<input id="mMol" inputmode="decimal" value="0.5"></label>', null);
  wirePresetBar();
  const input = $("mSp"), list = $("mSpList"), count = $("mSpCount");
  const current = () => $("edit").open && $("mSp") === input;
  const config = activeConfig, indexVersion = dbVersion, graphite = model.graphite, wave = isWave();
  let entries = null, hits = [], chosen = null, highlight = -1, submitting = false, ime = false;
  let mergeHash = null;
  const closeList = () => {
    list.hidden = true;
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
  };
  const setHighlight = index => {
    if (!hits.length) return;
    highlight = clamp(index, 0, hits.length - 1);
    Array.from(list.children).forEach((row, i) => row.setAttribute("aria-selected", String(i === highlight)));
    const row = list.children[highlight];
    input.setAttribute("aria-activedescendant", row.id);
    row.scrollIntoView({block:"nearest"});
  };
  const choose = index => {
    if (!hits[index]) return;
    chosen = hits[index];
    input.value = chosen.raw_name;
    closeList();
    $("apply").disabled = false;
    $("mMol").focus();
    $("mMol").select();
  };
  const render = () => {
    if (!entries || !current()) return;
    const query = searchKey(input.value);
    const ranked = entries.map(item => ({item, rank:query ? Math.min(...item.fields.map(f => speciesMatch(f, query))) : 0}))
      .filter(hit => Number.isFinite(hit.rank))
      .sort((a,b) => a.rank - b.rank || compareSpeciesKeys(a.item.key,b.item.key));
    hits = ranked.slice(0,60).map(hit => hit.item);
    highlight = -1;
    input.removeAttribute("aria-activedescendant");
    count.textContent = t("modal.speciesCount", {shown:hits.length,total:ranked.length}) +
      (hits.length ? "" : " · " + t("modal.speciesEmpty"));
    list.innerHTML = hits.map((item,i) => '<div id="mSpOpt-' + i + '" role="option" aria-selected="false">' +
      '<b>' + escapeHtml(item.raw_name) + '</b> <span>' + escapeHtml(item.zh) + '</span>' +
      '<small>' + escapeHtml([item.key !== item.raw_name ? item.key : "", dbSourceLabel(item.source)].filter(Boolean).join(" · ")) + '</small></div>').join("");
    list.scrollTop = 0;
    list.hidden = false;
    input.setAttribute("aria-expanded", "true");
  };
  const changed = () => {
    chosen = null;
    $("apply").disabled = true;
    $("error").textContent = "";
    if (!ime) render();
  };
  input.oninput = changed;
  input.oncompositionstart = () => { ime = true; };
  input.oncompositionend = () => { ime = false; changed(); };
  input.onkeydown = event => {
    if (ime || event.isComposing || event.keyCode === 229) { event.stopPropagation(); return; }
    if (event.key === "Escape" && !list.hidden) closeList();
    else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (list.hidden) render();
      setHighlight(highlight < 0 ? (event.key === "ArrowUp" ? hits.length - 1 : 0) :
        highlight + (event.key === "ArrowDown" ? 1 : -1));
    } else if (event.key === "Enter" && !list.hidden) choose(highlight);
    else return;
    event.preventDefault();
    event.stopPropagation();
  };
  list.onpointerdown = event => event.preventDefault();
  list.onclick = event => {
    if (list.hidden) return;
    const row = event.target.closest('[role="option"]');
    if (row) choose(Array.from(list.children).indexOf(row));
  };
  $("mMol").onkeydown = event => {
    if (event.key === "Enter" && !event.isComposing && chosen) {
      event.preventDefault();
      event.stopPropagation();
      $("apply").click();
    }
  };
  modalApply = async () => {
    if (submitting || !chosen) return false;
    const mol = Number($("mMol").value);
    const revision = rev;
    if (!Number.isFinite(mol) || mol <= 0) { $("error").textContent = t("modal.errPosAmount"); return false; }
    const item = chosen;
    submitting = true;
    $("apply").disabled = true;
    try {
      const guard = () => {
        if (!current() || revision !== rev || activeConfig !== config || dbVersion !== indexVersion || chosen !== item) {
          throw Error(t("modal.speciesStale"));
        }
      };
      guard();
      let prepared, rawName = speciesById.has(item.key) ? item.key : item.raw_name;
      if (!speciesById.has(rawName)) {
        if (!config || graphite || wave) throw Error(t("modal.speciesStale"));
        const subset = catalog.species.map(species => species.raw_name);
        prepared = await prepareThermo(config, [...subset, item.key], true);
        rawName = prepared.applied.resolved[item.key];
        if (prepared.applied.merge_hash !== mergeHash || prepared.applied.entry_ids[rawName] !== item.entry_id ||
            subset.some(name => !prepared.applied.resolved[name])) throw Error(t("modal.speciesStale"));
      }
      guard();
      const previous = (prepared?.feed || model.feed).find(f => f.raw_name === rawName);
      const nextMol = (previous?.mol || 0) + mol;
      if (!Number.isFinite(nextMol)) throw Error(t("modal.errPosAmount"));
      remember();
      if (prepared) commitThermo(prepared, config);
      if (previous) previous.mol = nextMol;
      else model.feed.push({raw_name:rawName,mol});
      selectedFeed = rawName;
      markStale("reason.feedAdded");
      renderAll();
      return true;
    } catch (e) {
      if (current()) $("error").textContent = String(e);
      return false;
    } finally {
      submitting = false;
      if (current()) $("apply").disabled = !chosen;
    }
  };
  $("apply").disabled = true;
  count.textContent = t("modal.speciesLoading");
  input.focus();
  speciesIndex(graphite, wave).then(index => {
    if (!current()) return;
    if (activeConfig !== config || dbVersion !== indexVersion) throw Error(t("modal.speciesStale"));
    mergeHash = index.hash;
    entries = index.items.map(item => ({...item, fields:[item.key,item.raw_name,item.canonical_key,item.zh].map(searchKey)}));
    render();
  }).catch(error => { if (current()) count.textContent = String(error); });
}

