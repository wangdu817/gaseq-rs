
"use strict";

const exportCell = value => typeof value === "number" ? Number.isFinite(value) ? String(value) : "" :
  value == null ? "" : String(value).replace(/[\t\r\n]+/g," ").trimStart();

function resultForExport() {
  if (!lastResult?.ok || busy || stale || lastError) return null;
  const r = lastResult;
  if (!reflectedProducts) return r;
  if (!r.reflected_export?.final_state || !r.reflected_export?.products) return null;
  const end = r.reflected_export.final_state;
  return {...r, ...r.reflected_export,
    vp_vr:end.volume_m3 / r.initial?.volume_m3,
    np_nr:end.total_mol / r.initial?.total_mol, delta_t_k:end.t_k-r.initial?.t_k};
}

function exportReason() {
  if (lastResult?.ok && reflectedProducts && !lastResult.reflected_export) {
    return bi("Reflected composition and properties are unavailable.", "缺少同一反射态的组分及物性。");
  }
  return "";
}

function updateExportControls() {
  const r = resultForExport();
  for (const id of ["copy","pcopy","exportCsv","copyProps"]) {
    const button = $(id);
    if (!button) continue;
    const properties = id === "copyProps";
    button.disabled = !(r && (properties ? r.final_state : id === "copy" ? r.products && r.final_state : r.products));
    const reason = exportReason();
    if (reason) button.title = reason;
    else if (id === "pcopy") button.title = t("prod.copyTitle");
    else if (id === "copyProps") button.title = t("prop.copy");
    else button.removeAttribute("title");
  }
}

function buildExportRows(r = resultForExport()) {
  if (!r?.products) throw Error(exportReason() || bi("A fresh solution is required.","请先完成求解。"));
  return [["raw_name","mole_fraction","mass_fraction","mol","ppm_molar","status","mode"],
    ...r.products.map(p => {
      const mw = speciesById.get(p.raw_name)?.molecular_weight;
      const mean = r.final_state?.mw_kg_kmol;
      const fallback = !r.advanced && Number.isFinite(mw) && mw > 0 && Number.isFinite(mean) && mean > 0
        ? p.mole_fraction * mw / mean : NaN;
      const y = p.mass_fraction ?? fallback;
      if (!Number.isFinite(y) || !Number.isFinite(p.mole_fraction) || !Number.isFinite(p.mol)) {
        throw Error(bi("Incomplete product data for ", "产物数据不完整：") + p.raw_name);
      }
      return [p.raw_name,p.mole_fraction,y,p.mol,p.mole_fraction*1e6,r.status_label,r.mode ?? model.mode].map(exportCell);
    })];
}

const exportProperties = [
  ["t_k","K"],["p_pa","Pa"],["rho_kg_m3","kg/m³"],["h_kj_kg","kJ/kg"],["u_kj_kg","kJ/kg"],
  ["s_kj_kg_k","kJ/(kg·K)"],["mw_kg_kmol","kg/kmol"],["cp_kj_kg_k","kJ/(kg·K)"],["gamma_s","−"],
  ["cv_kj_kg_k","kJ/(kg·K)"],["cp_cv","−"],["v_m3_kg","m³/kg"],["a_frz_m_s","m/s"],["a_eq_m_s","m/s"],
  ["total_mol","mol"],["volume_m3","m³"],
];

function buildPropsRows(r) {
  return [["property","unit","reactants","products"],
    ...exportProperties.map(([key,unit]) => [key,unit,r.initial?.[key],r.final_state?.[key]]),
    ["vp_vr","−",1,r.vp_vr],["np_nr","−",1,r.np_nr],["delta_t_k","K",0,r.delta_t_k]]
    .map(row => row.map(exportCell));
}

function buildCaseRows(r) {
  const targets = ({
    TP:[["target_t2_k","K"],["target_p2_pa","Pa"]],HP:[["target_p2_pa","Pa"]],
    SP:[["target_p2_pa","Pa"]],SV:[["target_cr","−"]],UV:[["target_v_ratio","−"]],
    SHOCK:[[model.mach_input ? "mach1" : "speed_m_s",model.mach_input ? "−" : "m/s",model.wave_speed]],
  })[model.mode] || [];
  return [["field","value","unit"],["mode",r.mode ?? model.mode,""],["frozen",model.frozen,""],
    ["status",r.status_label,""],["catalog_id",isAdvanced() ? "nasa_gas_graphite_23.yaml" : model.catalog_id,""],
    ...model.feed.map(f => ["feed."+f.raw_name,f.mol,"mol"]),
    ...targets.map(([key,unit,value]) => [key,value ?? model[key],unit]),
    ["initial.t_k",r.initial?.t_k,"K"],["initial.p_pa",r.initial?.p_pa,"Pa"],
    ["final_state.t_k",r.final_state?.t_k,"K"],["final_state.p_pa",r.final_state?.p_pa,"Pa"],
    ["phi.value",r.phi?.value,"−"],["elapsed_ms",r.elapsed_ms,"ms"]].map(row => row.map(exportCell));
}

async function writeReport(makeText, count) {
  try {
    const text = await makeText();
    if (!resultForExport()) return;
    await navigator.clipboard.writeText(text);
    toast(count == null ? bi("Copied TSV.", "已复制 TSV。") : t("toast.copiedTsv",{n:count}));
  } catch (error) { toast(String(error),5000); }
}

function copyTsv() {
  const r = resultForExport();
  if (!r?.products) return;
  return writeReport(() => invoke("format_export",{rows:buildExportRows(r),format:"tsv"}),r.products.length);
}

function copyPropsTsv() {
  const r = resultForExport();
  if (!r?.final_state) return;
  return writeReport(() => invoke("format_export",{rows:buildPropsRows(r),format:"tsv"}));
}

function copyFullReportTsv() {
  const r = resultForExport();
  if (!r?.final_state || !r?.products) return;
  return writeReport(async () => {
    const tables = [
      ["Case & Equilibrium State",buildCaseRows(r)],
      ["Thermodynamic Properties",buildPropsRows(r)],
      ["Products Composition",buildExportRows(r)],
    ];
    const blocks = await Promise.all(tables.map(async ([title,rows]) =>
      title + "\r\n" + (await invoke("format_export",{rows,format:"tsv"})).replace(/\r\n$/,"")));
    return blocks.join("\r\n\r\n") + "\r\n";
  });
}

function bindCopyProperties() {
  let header = $("thermal").querySelector(".row.prop.cap .desc");
  if (!header) {
    $("thermal").insertAdjacentHTML("afterbegin",'<div class="row prop cap"><div></div><div class="desc"></div><div></div></div>');
    header = $("thermal").querySelector(".row.prop.cap .desc");
  }
  header.insertAdjacentHTML("beforeend",'<button id="copyProps" type="button">' + escapeHtml(t("prop.copy")) + '</button>');
  $("copyProps").onclick = copyPropsTsv;
  updateExportControls();
}

async function exportCsv() {
  const r = resultForExport();
  if (!r?.products) return;
  try {
    const text = await invoke("format_export",{rows:buildExportRows(r),format:"csv"});
    if (!resultForExport()) return;
    const path = await invoke("save_export_file",{name:"gaseq_"+model.mode.toLowerCase()+"_products.csv",content:text,isBase64:false});
    toast(t("toast.exportedCsv",{name:path.split(/[/\\]/).pop()}));
  } catch (error) { toast(String(error),5000); }
}

