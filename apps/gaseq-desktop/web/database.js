"use strict";

let dbState = null;
const singleConfig = id => ({priority:[id], single:true, quarantined:false, benchmarks:{}});
const C3_SOURCE = "builtin:c3mech_v4.2.0";
const builtinOrder = [C3_SOURCE,"builtin:nasa22","builtin:nasa21","builtin:nasa23"];
const fileSource = file => ({
  "nasa22_gas_he.yaml":"builtin:nasa22", "nasa21_gas.yaml":"builtin:nasa21",
  "nasa_gas_graphite_23.yaml":"builtin:nasa23",
})[String(file).split(/[\\/]/).pop()];
let activeConfig = null;
let dbConfig = {priority:[],single:false,quarantined:false,benchmarks:{}};

function configureLibraries() {
  if (boot.evidence || boot.action || boot.importDb) return;
  activeConfig = singleConfig(fileSource(model.catalog_id) || "builtin:nasa22");
  dbConfig = structuredClone(activeConfig);
}
let dbVersion = 0;
let dbIndexCache = null;
let dbFallback = "";
let dbExternalError = "";
let dbSourceOrder = [];
let dbPlotMetric = 0;
let dbRequest = 0;
let dbActive = null;
const dbMetricsNames = ["Cp", "H", "S", "G"];

const dbSourceLabel = id => dbState?.sources.find(s => s.id === id)?.label || ({
  [C3_SOURCE]:"C3Mech V4.2.0", "builtin:nasa22":"NASA-22", "builtin:nasa21":"NASA-21",
  "builtin:nasa23":"NASA-23 + C(gr)",
})[id] || id;
const dbOption = (value, label) => '<option value="' + escapeHtml(value) + '">' + escapeHtml(label) + '</option>';

async function refreshThermo(key = selectedSpecies || "CH4") {
  const request = ++dbRequest;
  const state = await invoke("db_view", { config: dbConfig, key });
  if (request !== dbRequest) return;
  dbState = state;
  const ids = new Set(state.sources.map(s => s.id));
  dbSourceOrder = dbSourceOrder.filter(id => ids.has(id));
  if (!dbSourceOrder.length) dbSourceOrder = builtinOrder.filter(id => ids.has(id));
  dbSourceOrder.push(...state.sources.map(s => s.id).filter(id => !dbSourceOrder.includes(id)));
  selectedSpecies = key;
  if (view === "species") renderThermoDb();
  $("feedTag").textContent = activeDbLabel();
}

async function dbAction(action) {
  try { await action(); } catch (error) { toast(String(error), 5500); }
}

async function importThermo(path) {
  if (!dbState) await refreshThermo();
  const id = await invoke("db_import", { path });
  if ((boot.evidence || boot.action || boot.importDb) && !dbConfig.priority.includes(id)) {
    if (!dbConfig.priority.length) dbConfig.priority = dbState.sources.map(source => source.id);
    dbConfig.priority.push(id);
  }
  invalidateDbIndex();
  await refreshThermo();
  return id;
}

function setDbEnabled(id) {
  const active = new Set(dbConfig.priority.length ? dbConfig.priority : dbState.sources.map(s => s.id));
  if (active.has(id)) active.delete(id);
  else active.add(id);
  if (active.size === 0) {
    toast(bi("Enable at least one source.", "至少启用一个来源。"));
    return;
  }
  dbConfig.priority = dbSourceOrder.filter(source => active.has(source));
  dbConfig.benchmarks = Object.fromEntries(Object.entries(dbConfig.benchmarks)
    .filter(([, [source]]) => active.has(source)));
  return refreshThermo();
}

function moveDbSource(index, step) {
  const other = index + step;
  if (other < 0 || other >= dbSourceOrder.length) return;
  const a = dbSourceOrder[index], b = dbSourceOrder[other];
  dbSourceOrder[index] = b;
  dbSourceOrder[other] = a;
  const selected = new Set(dbConfig.priority.length ? dbConfig.priority : dbState.sources.map(s => s.id));
  dbConfig.priority = dbSourceOrder.filter(id => selected.has(id));
  return refreshThermo();
}

function renderDbList() {
  if (!dbState) return;
  const query = norm($("query").value);
  const filter = $("dbFilter").value;
  const rowFilter = {"all": () => true, "conflict": r => r[1], "quarantine": r => r[2], "diff": r => r[3]}[filter];
  const list = dbState.list.filter(r => rowFilter(r) && (norm(r[0]).includes(query) ||
    norm(speciesById.get(r[0])?.zh || "").includes(query)));
  $("matches").textContent = String(list.length);
  $("library").innerHTML = list.map(([key, conflict, quarantine, diff, source]) =>
    '<button class="dbitem' + (key === selectedSpecies ? " active" : "") +
    '" data-db-key="' + escapeHtml(key) + '"><span>' + escapeHtml(key) +
    '</span><span class="push meta">' + escapeHtml(quarantine ? bi("Quarantined", "隔离")
      : diff ? "> 1%" : conflict ? dbSourceLabel(source) : "") + '</span></button>').join("");
}

function renderThermoDb() {
  if (!dbState) return;
  $("dbTitle").textContent = bi("Thermo libraries", "热力学库");
  const controls = $("dbControls");
  controls.innerHTML = '<div class="flex"><label class="sel db-select"><select id="dbMode" aria-label="' + bi("Catalog mode", "库模式") + '">' +
    dbOption("merge", bi("Merged", "多库合并")) + dbOption("single", bi("Single library", "单库")) +
    '</select>' + icon("down", 13) + '</label><button id="dbImport" class="push">' + bi("Import .dat / .thr", "导入 .dat / .thr") +
    '</button><button id="dbApply" class="primary">' + bi("Apply to Solver", "应用到求解器") + '</button></div>' +
    '<div id="dbExternal"><button id="dbExternalLink">Burcat</button> · ' +
    bi("Download separately and follow the source terms.", "请自行下载并遵守来源条款。") +
    ' <span id="dbExternalStatus" role="status"></span> <button id="dbRetry">' +
    bi("Retry", "重试") + '</button></div><div class="meta" id="dbActiveLabel">' + escapeHtml(activeDbLabel()) +
    '</div><div class="db-source-scroll scroll">' + dbSourceOrder.map((id, i) => {
      const s = dbState.sources.find(source => source.id === id);
      const enabled = !dbConfig.priority.length || dbConfig.priority.includes(id);
      const selected = enabled && (!dbConfig.single || id === dbConfig.priority[0]);
      const instance = s && (s.quarantine ? s.clean + " + " + s.quarantine : s.clean);
      return '<div class="db-source"><label title="' + escapeHtml(s.label) + '"><input type="checkbox" data-db-on="' +
        escapeHtml(id) + '"' + (selected ? " checked" : "") + '><span>' + escapeHtml(s.label) +
        '</span></label><small title="' + escapeHtml(s.license) + '">' + escapeHtml(s.license) +
        '</small><span class="mono meta">' + instance + '</span><button aria-label="' + bi("Higher priority", "提高优先级") +
        '" data-db-move="' + i + '" data-step="-1">▲</button><button aria-label="' + bi("Lower priority", "降低优先级") +
        '" data-db-move="' + i + '" data-step="1">▼</button>' +
        (dbState.imports?.some(item => item.id === id) ? removeButton(id) : '<span></span>') + '</div>';
    }).join("") + '</div><div class="flex"><label class="flex db-quarantine"><input id="dbAllow" type="checkbox"' +
    (dbConfig.quarantined ? " checked" : "") + (dbConfig.single ? " disabled" : "") + '>' +
    bi("Include quarantined", "纳入隔离项") + '</label><button class="push" id="dbAdd">' +
    bi("Add NASA-7", "新增 NASA-7") + '</button></div>';
  $("dbExternalStatus").textContent = dbExternalText();
  $("dbExternalStatus").insertAdjacentHTML("afterend", (dbState.imports || []).filter(item => !item.loaded)
    .map(item => '<span>' + escapeHtml(item.label) + ' ' + removeButton(item.id) + '</span>').join(""));
  $("dbExternalLink").onclick = () => dbAction(() => invoke("open_thermo_source"));
  $("dbRetry").onclick = () => dbAction(async () => {
    await invoke("db_retry_imports");
    dbExternalError = "";
    invalidateDbIndex();
    await refreshThermo();
  });
  all("[data-db-remove]", controls).forEach(button => button.onclick = () => dbAction(() => removeThermo(button.dataset.dbRemove)));
  $("dbMode").value = dbConfig.single ? "single" : "merge";
  $("dbMode").onchange = () => dbAction(() => {
    dbConfig.single = $("dbMode").value === "single";
    if (dbConfig.single && !dbConfig.priority.length) dbConfig.priority = [dbSourceOrder[0]];
    return refreshThermo();
  });
  $("dbAllow").onchange = () => dbAction(() => { dbConfig.quarantined = $("dbAllow").checked; return refreshThermo(); });
  $("dbImport").onclick = () => dbAction(async () => {
    const path = await invoke("pick_db_path");
    if (!path) return;
    try { await importThermo(path); dbExternalError = ""; }
    catch (e) { dbExternalError = String(e); }
    $("dbExternalStatus").textContent = dbExternalText();
  });
  $("dbApply").onclick = () => dbAction(() => applyThermo(true));
  $("dbAdd").onclick = () => openDbEditor();
  all("[data-db-on]", controls).forEach(input => input.onchange = () => dbAction(async () => {
    const id = input.dataset.dbOn;
    if (dbConfig.single) {
      dbConfig.priority = [id, ...dbConfig.priority.filter(item => item !== id)];
      await refreshThermo();
    } else await setDbEnabled(id);
  }));
  all("[data-db-move]", controls).forEach(button => button.onclick = () =>
    dbAction(() => moveDbSource(Number(button.dataset.dbMove), Number(button.dataset.step))));
  const filter = $("dbFilter").value || "all";
  $("dbFilter").innerHTML = dbOption("all", bi("All", "全部")) + dbOption("conflict", bi("Conflicts", "存在冲突")) +
    dbOption("quarantine", bi("Quarantined", "连续性隔离")) + dbOption("diff", bi("Diff > 1%", "差异 > 1%"));
  $("dbFilter").value = filter;
  renderDbList();
  renderDbDetail();
}

function renderDbDetail() {
  const records = dbState.records;
  const winner = dbState.winner;
  const safe = escapeHtml;
  const detail = $("detail");
  stopDbCharts();
  const labels = dbMetricsNames.map((name, index) => '<button data-metric="' + index + '" aria-pressed="' +
    (index === dbPlotMetric) + '">' + name + '</button>').join("");
  detail.innerHTML = '<div class="head"><h2>' + safe(selectedSpecies) + '</h2><span class="tag">' +
    bi("NASA-7 · source arbitration", "NASA-7 · 来源仲裁") + '</span><div class="flex push">' + labels + '</div></div>' +
    '<div class="db-detail-body scroll">' +
    (records.length ? '<div class="db-candidates">' + records.map((row, i) =>
      '<div class="db-candidate"><span class="db-line" style="color:' + dbColor(i) + '"></span><b title="' + safe(row.name) + '">' +
      safe(dbSourceLabel(row.source)) + '</b><span class="meta mono" title="' + safe(row.note) + '">' +
      row.temps[0] + '–' + row.temps[2] + ' K</span>' +
      (row.id === winner ? '<span class="tag">' + bi("Benchmark", "基准") + '</span>' :
        row.status === "quarantined" ? '<span class="tag warn">' + bi("Quarantined", "隔离") + '</span>' :
        row.status === "parse_error" ? '<span class="tag bad">' + bi("Parse error", "解析错误") + '</span>' :
        '<button data-benchmark="' + i + '">' + bi("Set Benchmark", "设为本物种基准") + '</button>') +
      '<button data-db-edit="' + i + '">' + (row.source === "local:edited" ? bi("Edit", "编辑") : bi("Copy & edit", "复制并编辑")) + '</button>' +
      '</div>').join("") + '</div>' + dbChartMarkup(records,winner)
      : '<div class="advanced-message">' + bi("Select a species from the enabled libraries.", "从已启用的库中选择物种。") + '</div>') +
    '<footer class="db-footer meta">' + bi("Gas solver scope: compatible NASA-22 species, the current feed and explicitly added species.",
      "气相求解范围：兼容的 NASA-22 物种、当前进料和显式添加的物种。") + '</footer></div>';
  if (records.length) wireDbCharts(records,winner);
  all("[data-metric]", detail).forEach(button => button.onclick = () => {
    dbPlotMetric = Number(button.dataset.metric);
    renderDbDetail();
  });
  all("[data-benchmark]", detail).forEach(button => button.onclick = () => dbAction(async () => {
    const row = records[Number(button.dataset.benchmark)];
    if (!dbConfig.priority.includes(row.source)) dbConfig.priority.push(row.source);
    dbConfig.benchmarks[selectedSpecies] = [row.source, row.id];
    dbConfig.single = false;
    await refreshThermo();
  }));
  all("[data-db-edit]", detail).forEach(button => button.onclick = () => openDbEditor(records[Number(button.dataset.dbEdit)]));
}

function openDbEditor(existing) {
  const local = existing?.source === "local:edited";
  const labels = [bi("Canonical key", "规范物种名"), bi("Raw name", "原始名称"), bi("Note", "备注"),
    bi("Phase code (G/S/L)", "相别代码（G/S/L）"), bi("Elements JSON", "元素组成 JSON"),
    bi("Tmin, Tmid, Tmax (K)", "最低、中点、最高温度（K）"), bi("Low coefficients (7)", "低温系数（7 项）"),
    bi("High coefficients (7)", "高温系数（7 项）"), bi("Reference pressure (Pa)", "参考压力（Pa）")];
  const fields = [existing?.key || "", existing?.name || "", existing?.note || "", existing?.phase || "G",
    JSON.stringify(existing?.elements || {}), (existing?.temps || [200,1000,6000]).join(", "),
    (existing?.low || []).join(", "), (existing?.high || []).join(", "), existing?.pressure || 101325];
  openModal(bi("NASA-7 species", "NASA-7 物种"),
    '<div class="db-edit-grid">' + labels.map((label, i) => '<label>' + label +
      '<input id="dbEdit' + i + '" value="' + escapeHtml(fields[i]) + '"></label>').join("") +
      '</div><div class="flex"><span id="dbContinuity" class="meta"></span>' + (local ?
        '<button class="push bad" id="dbDelete">' + bi("Delete", "删除") + '</button>' : "") + '</div>', () => false);
  function read() {
    const form = fields.map((_, i) => $("dbEdit" + i).value.trim());
    const numbers = s => s.split(",").map(part => part.trim() === "" ? NaN : Number(part));
    return {key:form[0],name:form[1],note:form[2],phase:form[3].toUpperCase(),elements:JSON.parse(form[4]),
      temps:numbers(form[5]),low:numbers(form[6]),high:numbers(form[7]),pressure:Number(form[8])};
  }
  let sequence = 0;
  const validate = async () => {
    const id = ++sequence;
    try {
      const jump = await invoke("db_validate", {edit: read()});
      if (id === sequence && $("dbContinuity")) $("dbContinuity").textContent =
        "30+30 · Δ = " + jump.map(v => v.toExponential(2)).join(" / ");
    } catch (error) {
      if (id === sequence && $("dbContinuity")) $("dbContinuity").textContent = String(error);
    }
  };
  all(".db-edit-grid input").forEach(input => input.oninput = validate);
  modalApply = async () => {
    try {
      const row = await invoke("db_edit", {id: local ? existing.id : null, edit:read()});
      invalidateDbIndex();
      if (!dbConfig.priority.includes(row.source)) dbConfig.priority.unshift(row.source);
      dbConfig.benchmarks[row.key] = [row.source, row.id];
      dbConfig.single = false;
      $("edit").close();
      await refreshThermo(row.key);
    } catch (error) { $("error").textContent = String(error); return false; }
  };
  if (local) $("dbDelete").onclick = () => dbAction(async () => {
    await invoke("db_edit", {id:existing.id,edit:null});
    invalidateDbIndex();
    if (dbConfig.benchmarks[existing.key]?.[1] === existing.id) delete dbConfig.benchmarks[existing.key];
    $("edit").close();
    await refreshThermo();
  });
  validate();
}

function invalidateDbIndex() {
  dbVersion++;
  dbIndexCache = null;
}

function activeDbLabel() {
  const label = model.graphite ? dbSourceLabel("builtin:nasa23") :
    activeConfig?.single ? dbSourceLabel(activeConfig.priority[0]) :
    activeConfig ? bi("Merged libraries", "多库合并") :
    dbActive ? bi("Restored subset · Apply a library to expand", "已恢复子集 · 应用库后可扩展") :
    dbSourceLabel(fileSource(model.catalog_id) || "builtin:nasa22");
  const pending = activeConfig && JSON.stringify(activeConfig) !== JSON.stringify(dbConfig);
  return [label, (catalog?.species_count ?? 0) + bi(" species", " 个物种"),
    pending && bi("Pending Apply", "待应用"),dbFallback].filter(Boolean).join(" · ");
}

async function speciesIndex(graphite, wave) {
  const config = activeConfig;
  if (!config || graphite || wave) {
    const fixed = graphite || wave ? await invoke("get_catalog", {catalogId:"nasa_gas_graphite_23.yaml"}) : catalog;
    return {hash:dbActive?.merge_hash,items:fixed.species.filter(s => s.raw_name !== "C(gr)").map(s => ({
      key:s.raw_name,raw_name:s.raw_name,canonical_key:s.raw_name,zh:s.zh,
      source:graphite || wave ? "builtin:nasa23" : dbActive?.origins?.[s.raw_name] || fileSource(model.catalog_id),
    }))};
  }
  const key = JSON.stringify([config,dbVersion,dbActive?.merge_hash]);
  if (dbIndexCache?.key !== key) {
    const entry = {key,promise:null};
    entry.promise = invoke("db_species", {config}).catch(error => {
      if (dbIndexCache === entry) dbIndexCache = null;
      throw error;
    });
    dbIndexCache = entry;
  }
  return dbIndexCache.promise;
}

async function prepareThermo(config, requested, preserveSelection = false) {
  const revision = rev;
  const feed = model.feed.map(item => ({...item}));
  const disabled = preserveSelection ? [...model.disabled_products] : [];
  const applied = await invoke("db_apply", {config,requested:[...new Set([...requested,...feed.map(f => f.raw_name)])]});
  const next = await invoke("get_catalog", {catalogId:applied.catalog});
  if (revision !== rev) throw Error(t("modal.speciesStale"));
  const ids = new Set(next.species.map(s => s.raw_name));
  const mapped = name => {
    const raw = applied.resolved[name] || (ids.has(name) ? name : null);
    if (!raw || !ids.has(raw) || !applied.entry_ids[raw]) throw Error(t("modal.speciesStale") + " " + name);
    return raw;
  };
  return {applied,next,feed:feed.map(f => ({...f,raw_name:mapped(f.raw_name)})),
    disabled:disabled.map(mapped), selected:applied.resolved[selectedFeed] || selectedFeed};
}

function commitThermo(prepared, config) {
  catalog = prepared.next;
  speciesById = new Map(catalog.species.map(s => [s.raw_name,s]));
  model.catalog_id = prepared.applied.catalog;
  model.feed = prepared.feed;
  model.disabled_products = prepared.disabled;
  selectedFeed = prepared.selected;
  dbActive = prepared.applied;
  activeConfig = structuredClone(config);
  dbFallback = "";
  invalidateDbIndex();
}

async function applyThermo(show) {
  const config = structuredClone(dbConfig);
  const prepared = await prepareThermo(config, []);
  if (JSON.stringify(config) !== JSON.stringify(dbConfig)) throw Error(t("modal.speciesStale"));
  remember();
  commitThermo(prepared,config);
  model.graphite = false;
  if (isWave()) model.mode = "HP";
  markStale("reason.catalog", {file:activeDbLabel()});
  if (show) showView("eq");
  return {applied:prepared.applied,result:await runSolve({silent:!show})};
}

function removeButton(id) {
  return '<button data-db-remove="' + escapeHtml(id) + '" title="' + bi("Remove library", "移除库") +
    '" aria-label="' + bi("Remove library", "移除库") + '">×</button>';
}

function dbExternalText() {
  return [dbExternalError, ...(dbState.warnings || []),
    ...(dbState.imports || []).map(item => {
      const source = dbState.sources.find(s => s.id === item.id);
      return item.label + " · " + (source ? source.clean + source.quarantine : bi("Unavailable", "不可用")) +
        " · " + item.sha256.slice(0,10);
    })].filter(Boolean).join(" · ") || bi("No user library imported", "尚未导入用户库");
}

async function removeThermo(id) {
  if (activeConfig?.priority.includes(id) || Object.values(dbActive?.origins || {}).includes(id)) {
    throw Error(bi("Apply a library selection that excludes this source before removing it.", "请先应用不含此来源的库配置。"));
  }
  const question = bi("Remove the managed library? Historical projects may require reimporting this source.",
    "移除托管库？历史项目可能需要重新导入此来源。");
  if (!confirm(question) || !confirm(bi("Confirm removal from the user library store.", "确认从用户库目录移除此来源。"))) return;
  await invoke("db_remove", {id});
  dbSourceOrder = dbSourceOrder.filter(source => source !== id);
  dbConfig.priority = dbConfig.priority.filter(source => source !== id);
  if (!dbConfig.priority.length) dbConfig = structuredClone(activeConfig || singleConfig(C3_SOURCE));
  dbConfig.benchmarks = Object.fromEntries(Object.entries(dbConfig.benchmarks).filter(([,value]) => value[0] !== id));
  const depends = snapshot => snapshot.config?.priority.includes(id) || Object.values(snapshot.active?.origins || {}).includes(id);
  undoStack = undoStack.filter(snapshot => !depends(snapshot));
  redoStack = redoStack.filter(snapshot => !depends(snapshot));
  invalidateDbIndex();
  await refreshThermo();
}

function wireThermoDb() {
  $("query").oninput = renderDbList;
  $("dbFilter").onchange = renderDbList;
  $("library").onclick = event => {
    const row = event.target.closest("[data-db-key]");
    if (row) dbAction(() => refreshThermo(row.dataset.dbKey));
  };
}

function dbMetrics() {
  return {sources:dbState?.sources, key:selectedSpecies, curves:all("#detail svg").length,
    candidates:dbState?.records.map(row => row.source), hash:dbState?.hash, active:dbActive,
    overflow:["dbControls", "detail", "species"].filter(id => $(id).scrollWidth > $(id).clientWidth + 1)};
}
