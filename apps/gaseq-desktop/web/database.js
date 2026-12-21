"use strict";

let dbState = null;
let dbConfig = { priority: [], single: false, quarantined: false, benchmarks: {} };
let dbSourceOrder = [];
let dbPlotMetric = 0;
let dbRequest = 0;
let dbActive = null;
const dbMetricsNames = ["Cp/R", "H/RT", "S/R"];

const dbSourceLabel = id => dbState?.sources.find(s => s.id === id)?.label || id;
const dbOption = (value, label) => '<option value="' + escapeHtml(value) + '">' + escapeHtml(label) + '</option>';

async function refreshThermo(key = selectedSpecies || "CH4") {
  const request = ++dbRequest;
  const state = await invoke("db_view", { config: dbConfig, key });
  if (request !== dbRequest) return;
  dbState = state;
  const ids = new Set(state.sources.map(s => s.id));
  dbSourceOrder = dbSourceOrder.filter(id => ids.has(id));
  const added = state.sources.map(s => s.id).filter(id => !dbSourceOrder.includes(id));
  dbSourceOrder.push(...added);
  dbConfig.priority.push(...added.filter(id => !dbConfig.priority.includes(id)));
  selectedSpecies = key;
  if (view === "species") renderThermoDb();
}

async function dbAction(action) {
  try { await action(); } catch (error) { toast(String(error), 5500); }
}

async function importThermo(path) {
  if (!dbState) await refreshThermo();
  const id = await invoke("db_import", { path });
  if (!dbConfig.priority.includes(id)) dbConfig.priority.push(id);
  await refreshThermo();
  return id;
}

function setDbEnabled(id) {
  const active = new Set(dbConfig.priority);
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
  dbConfig.priority = dbSourceOrder.filter(id => dbConfig.priority.includes(id));
  return refreshThermo();
}

function evaluateNasa(row, temp) {
  if (temp < row.temps[0] || temp > row.temps[2]) return null;
  const [a,b,c,d,e,f,g] = temp < row.temps[1] ? row.low : row.high;
  const cp = a + temp * (b + temp * (c + temp * (d + temp * e)));
  const h = a + temp * (b/2 + temp * (c/3 + temp * (d/4 + temp * e/5))) + f/temp;
  const s = a * Math.log(temp) + temp * (b + temp * (c/2 + temp * (d/3 + temp * e/4))) + g;
  return [cp,h,s][dbPlotMetric];
}

function dbColor(index) {
  return ["var(--accent)", "var(--product)", "var(--solved)", "var(--warning)", "var(--secondary)"][index % 5];
}

function dbPlot(records, winner, delta) {
  const width = 520, height = 135;
  const x0 = 58, y0 = height - 28, x1 = width - 15, y1 = 12;
  const low = Math.min(...records.map(r => r.temps[0]));
  const high = Math.max(...records.map(r => r.temps[2]));
  const ref = records.find(r => r.id === winner) || records[0];
  const curves = records.map(row => Array.from({length: 65}, (_, i) => {
    const temp = low + (high-low) * i/64;
    const value = evaluateNasa(row, temp);
    const base = evaluateNasa(ref, temp);
    return [temp, value === null || (delta && base === null) ? null : value - (delta ? base : 0)];
  }));
  const points = curves.flat().filter(([, value]) => Number.isFinite(value));
  if (!points.length) return "";
  let min = Math.min(...points.map(([, v]) => v));
  let max = Math.max(...points.map(([, v]) => v));
  if (max - min < 1e-12) { min -= 0.01; max += 0.01; }
  const x = temp => x0 + (x1-x0) * (temp-low)/(high-low);
  const y = value => y0 - (y0-y1) * (value-min)/(max-min);
  let marks = "";
  const tick = v => Math.abs(v) >= 0.001 || v === 0 ? Number(v.toPrecision(4)) : v.toExponential(2);
  for (let i = 0; i <= 4; i++) {
    const temp = low + (high-low)*i/4;
    const px = x(temp);
    marks += svgPath("M" + px + " " + y0 + "V" + y1, "var(--border-subtle)");
    marks += svgLabel(px, y0+14, Math.round(temp));
  }
  for (let i = 0; i <= 2; i++) {
    const v = min+(max-min)*i/2, py=y(v);
    marks += svgPath("M" + x0 + " " + py + "H" + x1, "var(--border-default)");
    marks += svgLabel(x0-6, py+4, tick(v), "end");
  }
  curves.forEach((data, index) => {
    let move = true;
    let path = "";
    for (const [temp, value] of data) {
      if (value === null) { move = true; continue; }
      path += (move ? "M" : "L") + x(temp).toFixed(2) + " " + y(value).toFixed(2);
      move = false;
    }
    marks += svgPath(path, dbColor(index), 1.6, ["", "5 3", "2 3", "8 3 2 3"][index % 4]);
  });
  marks += svgLabel((x0+x1)/2, height - 2, "T / K");
  return '<svg class="db-plot" role="img" aria-label="' + (delta ? "Δ " : "") + dbMetricsNames[dbPlotMetric] +
    '" viewBox="0 0 ' + width + ' ' + height + '">' + marks + '</svg>';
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
    '</select>' + icon("down", 13) + '</label><button id="dbImport" class="push">' + bi("Import .dat", "导入 .dat") +
    '</button><button id="dbApply" class="primary">' + bi("Apply to Solver", "应用到求解器") + '</button></div>' +
    '<div class="db-source-scroll scroll">' + dbSourceOrder.map((id, i) => {
      const s = dbState.sources.find(source => source.id === id);
      const enabled = dbConfig.priority.includes(id);
      const selected = enabled && (!dbConfig.single || id === dbConfig.priority[0]);
      const instance = s && (s.quarantine ? s.clean + " + " + s.quarantine : s.clean);
      return '<div class="db-source"><label title="' + escapeHtml(s.label) + '"><input type="checkbox" data-db-on="' +
        escapeHtml(id) + '"' + (selected ? " checked" : "") + '><span>' + escapeHtml(s.label) +
        '</span></label><small title="' + escapeHtml(s.license) + '">' + escapeHtml(s.license) +
        '</small><span class="mono meta">' + instance + '</span><button aria-label="' + bi("Higher priority", "提高优先级") +
        '" data-db-move="' + i + '" data-step="-1">▲</button><button aria-label="' + bi("Lower priority", "降低优先级") +
        '" data-db-move="' + i + '" data-step="1">▼</button></div>';
    }).join("") + '</div><div class="flex"><label class="flex db-quarantine"><input id="dbAllow" type="checkbox"' +
    (dbConfig.quarantined ? " checked" : "") + (dbConfig.single ? " disabled" : "") + '>' +
    bi("Include quarantined", "纳入隔离项") + '</label><button class="push" id="dbAdd">' +
    bi("Add NASA-7", "新增 NASA-7") + '</button></div>';
  $("dbMode").value = dbConfig.single ? "single" : "merge";
  $("dbMode").onchange = () => dbAction(() => { dbConfig.single = $("dbMode").value === "single"; return refreshThermo(); });
  $("dbAllow").onchange = () => dbAction(() => { dbConfig.quarantined = $("dbAllow").checked; return refreshThermo(); });
  $("dbImport").onclick = () => dbAction(async () => {
    const path = await invoke("pick_db_path");
    if (path) await importThermo(path);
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
        '<button data-benchmark="' + i + '">' + bi("Set Benchmark", "设为本物种基准") + '</button>') +
      '<button data-db-edit="' + i + '">' + (row.source === "local:edited" ? bi("Edit", "编辑") : bi("Copy & edit", "复制并编辑")) + '</button>' +
      '</div>').join("") + '</div><div class="db-charts"><h3>' + dbMetricsNames[dbPlotMetric] +
      '</h3>' + dbPlot(records,winner,false) + '<h3>Δ ' + dbMetricsNames[dbPlotMetric] + ' · ' +
      bi("vs. benchmark", "相对基准") + '</h3>' + dbPlot(records,winner,true) + '</div>'
      : '<div class="advanced-message">' + bi("Select a species from the enabled libraries.", "从已启用的库中选择物种。") + '</div>') +
    '<footer class="db-footer meta"><span>' + bi("Gas solver scope: NASA-22 species and current feed.", "气相求解范围：NASA-22 物种及当前进料。") +
    '</span><span>' + bi("Burcat download", "Burcat 官方下载") + ' · ' +
    ["https:", "", "respecth.elte.hu", "burcat.php"].join("/") + '</span></footer></div>';
  all("[data-metric]", detail).forEach(button => button.onclick = () => {
    dbPlotMetric = Number(button.dataset.metric);
    renderDbDetail();
  });
  all("[data-benchmark]", detail).forEach(button => button.onclick = () => dbAction(async () => {
    const row = records[Number(button.dataset.benchmark)];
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
      if (!dbConfig.priority.includes(row.source)) dbConfig.priority.unshift(row.source);
      dbConfig.benchmarks[row.key] = [row.source, row.id];
      dbConfig.single = false;
      $("edit").close();
      await refreshThermo(row.key);
    } catch (error) { $("error").textContent = String(error); return false; }
  };
  if (local) $("dbDelete").onclick = () => dbAction(async () => {
    await invoke("db_edit", {id:existing.id,edit:null});
    if (dbConfig.benchmarks[existing.key]?.[1] === existing.id) delete dbConfig.benchmarks[existing.key];
    $("edit").close();
    await refreshThermo();
  });
  validate();
}

async function applyThermo(show) {
  const applied = await invoke("db_apply", {config:dbConfig, requested:model.feed.map(f => f.raw_name)});
  const result = await invoke("get_catalog", {catalogId:applied.catalog});
  remember();
  catalog = result;
  speciesById = new Map(result.species.map(s => [s.raw_name,s]));
  model.catalog_id = applied.catalog;
  model.feed = model.feed.map(f => ({...f, raw_name:applied.names.find(n => n.toLowerCase() === f.raw_name.toLowerCase()) || f.raw_name}));
  model.disabled_products = [];
  model.graphite = false;
  if (isWave()) model.mode = "HP";
  dbActive = applied;
  markStale("reason.catalog", {file:bi("Merged", "多库合并")});
  if (show) showView("eq");
  return {applied, result: await runSolve({silent:!show})};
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
