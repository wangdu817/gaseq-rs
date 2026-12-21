"use strict";

const bi = (en, zh) => i18n.getLang() === "zh" ? zh : en;
const isWave = () => model.mode === "SHOCK" || model.mode === "CJ";
const isAdvanced = () => isWave() || model.graphite;
const subCjHint = () => bi(
  "NoPhysicalBranch · The upstream speed is below the CJ speed (u₁ < D_CJ). An equilibrium incident shock has no physical branch at this speed.",
  "NoPhysicalBranch · 来流速度低于 CJ 速度（u₁ < D_CJ）。该速度下的平衡入射激波不存在物理分支。"
);

function renderAdvancedStrip() {
  const wave = isWave();
  $("graphite").hidden = wave || !["TP", "HP"].includes(model.mode);
  $("graphite").disabled = model.frozen;
  $("graphiteLabel").textContent = bi("C(gr)", "石墨");
  $("mode").querySelector('[value="SHOCK"]').textContent = bi("Shock", "激波");
  $("mode").querySelector('[value="CJ"]').textContent = bi("CJ", "CJ 爆轰");
  $("freeze").hidden = model.mode === "CJ" || model.graphite;
  $("freezeLbl").textContent = wave && !model.frozen ? bi("Equilibrium", "平衡") : t("strip.frozen");
  $("phi").hidden = wave;
  press("graphite", model.graphite);
}

function renderShockTargets(host) {
  host.innerHTML = '<label class="sel"><select id="waveInput" aria-label="' + bi("Upstream speed type", "来流速度类型") +
    '"><option>M₁</option><option>u₁ (m/s)</option></select></label><label class="chip"><input class="val" id="waveSpeed" inputmode="decimal" aria-label="' +
    bi("Upstream speed", "来流速度") + '"></label><button id="reflect">' + bi("Reflected", "反射激波") + '</button>';
  $("waveInput").selectedIndex = model.mach_input ? 0 : 1;
  $("waveSpeed").value = model.wave_speed;
  press("reflect", model.reflected);
  $("waveInput").onchange = () => {
    remember();
    model.mach_input = $("waveInput").selectedIndex === 0;
    model.wave_speed = model.mach_input ? model.mach_value : model.velocity_value;
    $("waveSpeed").value = model.wave_speed;
    markStale("reason.target");
  };
  $("waveSpeed").onchange = () => {
    const value = Number($("waveSpeed").value);
    if (!Number.isFinite(value) || value <= 0) {
      $("waveSpeed").value = model.wave_speed;
      toast(t("toast.invalidNum"));
      return;
    }
    remember();
    model.wave_speed = value;
    model[model.mach_input ? "mach_value" : "velocity_value"] = value;
    markStale("reason.target");
  };
  $("reflect").onclick = () => {
    remember();
    model.reflected = !model.reflected;
    press("reflect", model.reflected);
    markStale("reason.target");
  };
}

function renderAdvancedResults(result) {
  const rows = [];
  const row = (symbol, name, unit, left, right, digits = 4, forceExp = false) =>
    rows.push(propRow(symbol, name, unit, left, right, { digits, forceExp, hero: symbol === "T" || symbol === "D<sub>CJ</sub>" }));
  const heading = (left, right) => rows.push('<div class="row prop cap"><div>' + left +
    '</div><div class="desc"><b></b><span>' + escapeHtml(t("prop.colProp")) +
    '</span><small>' + escapeHtml(t("prop.colUnit")) + '</small></div><div>' + right + '</div></div>');
  if (result?.kind === "shock") {
    const a = result.incident;
    const b = result.reflected;
    heading(bi("Incident · State 2", "入射波后 · 状态 2"), b ? bi("Reflected · State 5", "反射波后 · 状态 5") : "—");
    row("T", t("prop.T"), tu(), dispT(a.t_k), b ? dispT(b.t_k) : null, 2);
    row("P", t("prop.P"), pu(), dispP(a.p_pa), b ? dispP(b.p_pa) : null);
    row("ρ", t("prop.rho"), "kg/m³", a.rho_kg_m3, b?.rho_kg_m3, 5);
    row("u", bi("Wave-frame velocity", "波系速度"), "m/s", a.u_wave_m_s, b?.u_wave_m_s, 2);
    row("M", bi("Wave-frame Mach", "波系马赫数"), "—", a.mach, b?.mach, 5);
    row("Δm", bi("Mass residual", "质量守恒残差"), "—", a.mass, b?.mass, 3, true);
    row("Δp", bi("Momentum residual", "动量守恒残差"), "—", a.momentum, b?.momentum, 3, true);
    row("Δe", bi("Energy residual", "能量守恒残差"), "—", a.energy, b?.energy, 3, true);
  } else if (result?.kind === "cj") {
    heading(bi("Upstream", "入口"), bi("CJ products", "CJ 产物"));
    row("D<sub>CJ</sub>", bi("Detonation speed", "爆轰速度"), "m/s", null, result.d_cj_m_s, 2);
    row("M<sub>CJ</sub>", bi("CJ Mach", "CJ 马赫数"), "—", null, result.m_cj, 5);
    row("T", t("prop.T"), tu(), dispT(model.t1_k), dispT(result.t_cj_k), 2);
    row("P", t("prop.P"), pu(), dispP(model.p1_pa), dispP(result.p_cj_pa));
    row("ρ", t("prop.rho"), "kg/m³", null, result.rho_cj, 5);
    row("Γ<sub>s,CJ</sub>", t("prop.gamma_s"), "—", null, result.gamma_s_cj, 5);
    row("a<sub>eq,CJ</sub>", bi("Equilibrium sound speed", "平衡声速"), "m/s", null, result.a_eq_cj_m_s, 2);
    row("ε<sub>CJ</sub>", bi("Sonic residual |u₂/a−1|", "声速切点残差"), "—", null, result.sonic_rel_err, 3, true);
  } else if (result?.kind === "graphite") {
    heading(bi("Feed", "进料"), result.soot_formed ? bi("Soot Formed", "已析碳") : bi("Pure Gas", "纯气相"));
    const a = lastResult.initial;
    const b = lastResult.final_state;
    row("T", t("prop.T"), tu(), dispT(a.t_k), dispT(b.t_k), 2);
    row("P", t("prop.P"), pu(), dispP(a.p_pa), dispP(b.p_pa));
    row("ρ", t("prop.rho"), "kg/m³", a.rho_kg_m3, b.rho_kg_m3, 5);
    row("X<sub>C(gr)</sub>", bi("Condensed mole fraction", "凝聚相摩尔分数"), "—", null, result.x, 6);
    row("Y<sub>C(gr)</sub>", bi("Condensed mass fraction", "凝聚相质量分数"), "—", null, result.y, 6);
    for (const bal of lastResult.element_balances.filter(b => b.in_kmol || b.out_kmol || b.residual_kmol)) {
      row(bal.element, bi("Element residual", "元素守恒残差"), "kmol", null, bal.residual_kmol, 3, true);
    }
  } else {
    $("thermal").innerHTML = '<div class="advanced-message" role="status">' + escapeHtml(
      lastError?.kind === "NoPhysicalBranch" ? subCjHint() :
      (lastError?.message || bi("Enter the upstream conditions and compute.", "输入来流工况并计算。"))
    ) + '</div>';
    return;
  }
  $("thermal").innerHTML = rows.join("");
}

function configureExample(name) {
  if (!["d03", "e05b", "e05", "f04"].includes(name)) return false;
  model = baseModel();
  if (name === "d03") {
    model.graphite = true;
    model.feed = [{raw_name:"CH4", mol:2.25}, {raw_name:"O2", mol:1}];
  } else if (name === "f04") {
    model.mode = "CJ";
  } else {
    model.mode = "SHOCK";
    model.p1_pa = 10000;
    model.wave_speed = name === "e05" ? 3.5 : 5.5;
    model.mach_value = model.wave_speed;
    model.reflected = true;
    model.feed = [{raw_name:"H2", mol:2}, {raw_name:"O2", mol:1}, {raw_name:"Ar", mol:7}];
  }
  selectedFeed = model.feed[0].raw_name;
  rev += 1;
  return true;
}
