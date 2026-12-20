"""Recompute W9-T2 tables from the platform receipts and the same-data CEA replay."""
import json
import re
from collections import Counter
from pathlib import Path

OUT = Path(__file__).resolve().parent
SAME = OUT / "same_data_cea"
REF = OUT.parent / "prep" / "cea_ref_def"
CATALOG = OUT.parents[2] / "data" / "catalogs" / "nasa_gas_graphite_23.yaml"


def load(name):
    return json.loads((OUT / name).read_text(encoding="utf-8-sig"))


def fmt(x):
    return f"{x:.7g}" if x is not None else "—"


def g0(platform):
    text = (OUT / f"{platform}_g0_pure.log").read_text()
    rows = re.findall(r"test result: (\w+)\. (\d+) passed; (\d+) failed; (\d+) ignored;", text)
    assert rows and all(status == "ok" and failed == ignored == "0" for status, _, failed, ignored in rows)
    return sum(int(n) for _, n, _, _ in rows)


def cea_mole_fractions(path):
    section = path.read_text(encoding="ascii").split("\n MOLE FRACTIONS", 1)[1].split(
        "THERMODYNAMIC PROPERTIES", 1)[0]
    rows = re.findall(r"^\s*(\S+)\s+([+-]?\d+\.\d+)([+-]\d+)?\s*$", section, re.M)
    return {key.lstrip("*"): float(mantissa + ("e" + exp if exp else ""))
            for key, mantissa, exp in rows}


win, linux = (load(f"{platform}_def_qual.json") for platform in ("win", "linux"))
platforms = (("Windows 11", "win", win), ("Ubuntu 22.04.5 LTS", "linux", linux))
assert len(win["cards"]) == 24
assert [r["id"] for r in win["cards"]] == [r["id"] for r in linux["cards"]]
for key in ("catalog_sha256", "manifest_sha256", "cea_exe_sha256", "thermo_lib_sha256"):
    assert win[key] == linux[key], key
over_win, over_linux = (load(f"{platform}_overdrive.json") for platform in ("win", "linux"))
for base, add in ((win, over_win), (linux, over_linux)):
    assert len(add["cards"]) == 2 and add["catalog_sha256"] == base["catalog_sha256"]
    assert add["cea_exe_sha256"] == base["cea_exe_sha256"]
    assert [r["id"] for r in add["cards"]] == [
        "E05b_H2_O2_Ar_M5p5/equilibrium", "E06b_CH4_air_M6p0/equilibrium"]
    assert add["status"] == "PASS", add["cards"]
assert over_win["manifest_sha256"] == over_linux["manifest_sha256"]
assert over_win["thermo_lib_sha256"] == over_linux["thermo_lib_sha256"]

def is_verified_negative(row):
    return (
        row["status"] == "HOLD"
        and row["id"] in {"E05_H2_O2_Ar_M3p5/equilibrium", "E06_CH4_air_M4p0/equilibrium"}
        and row["solver_error"].startswith("NoPhysicalBranch:")
        and row["results"] is None
        and any("NO CONVERGENCE" in warning for warning in row["reference_warnings"])
        and row["cea_incident_rh_diagnostic"]["momentum_rel"] > 0.1
    )

negative = [[row for row in base["cards"] if is_verified_negative(row)]
            for base in (win, linux)]
assert all(len(rows) == 2 for rows in negative)
assert win["count"] == linux["count"] == {"pass": 22, "hold": 2, "fail": 0}
paired_cards = list(zip(win["cards"] + over_win["cards"],
                        linux["cards"] + over_linux["cards"], strict=True))

lines = [
    "# W9-T2 石墨多相平衡、激波与 CJ 验证", "",
    "**扩展验收 PASS**。原始 24 卡含 22 张有效参考卡和 2 张 CEA 未收敛卡。"
    "两张未收敛卡分别通过亚 CJ 负分支验证，新增两张同源 CEA 超驱正例均通过。",
    "以原始 24 张卡全作正例的放行门仍为 HOLD。", "",
    "| 平台 | G0-pure | 既有回归 | D | 原始 E 有效 | E 负分支 | E 超驱正例 | F | 原始 DEF |",
    "|---|---:|---:|---:|---:|---:|---:|---:|---|",
]
for label, platform, receipt in platforms:
    legacy = load(f"{platform}_qual.json")
    old_pass = sum(row["status"] == "PASS" for row in legacy["cards"])
    assert legacy["status"] == "PASS" and old_pass == len(legacy["cards"]) == 58
    groups = Counter(row["group"] for row in receipt["cards"] if row["status"] == "PASS")
    lines.append(
        f"| {label} | {g0(platform)} PASS | {old_pass}/58 | "
        f"{groups['D']}/6 | {groups['E']}/10 | 2/2 | 2/2 | {groups['F']}/6 | 22 PASS，2 HOLD |"
    )

metrics = {
    "D": ("T_K", "P_bar", "rho_kg_m3", "X_C(gr)", "Y_C(gr)"),
    "E": ("T2_K", "P2_bar", "rho2_kg_m3", "u2_m_s", "M2_shock_frame",
          "T5_K", "P5_bar", "rho5_kg_m3"),
    "F": ("D_CJ_m_s", "M_CJ", "P_CJ_bar", "T_CJ_K", "rho_CJ_kg_m3",
          "gamma_s_CJ", "a_eq_CJ_m_s"),
}
for group, fields in metrics.items():
    lines += [
        "", f"## {group} 逐卡对照", "",
        "数值顺序 " + " / ".join(fields) + "。完整逐项误差和门限见平台 JSON。", "",
        "| 卡 | CEA | Windows | Ubuntu | Win / Linux |",
        "|---|---|---|---|---|",
    ]
    for w, l in paired_cards:
        if w["group"] != group:
            continue
        c = w.get("comparison", l.get("comparison", {}))
        if c:
            ref = " / ".join(fmt(c[key]["reference"]) for key in fields)
        elif w.get("reference"):
            raw = w["reference"]["incident"] | w["reference"]["reflected"]
            ref = " / ".join(fmt(raw[key]) for key in fields) + " †"
        else:
            ref = "见原始 manifest"
        calculated = [
            " / ".join(fmt(row["comparison"][k]["actual"]) for k in fields)
            if row.get("comparison") else "—" for row in (w, l)
        ]
        lines.append(f"| {w['id']} | {ref} | {' | '.join(calculated)} | {w['status']} / {l['status']} |")
    if group == "E":
        lines += ["", "† CEA SHCK 明确标记未收敛。原始打印值供审计，排除在可靠参考误差统计外。"]
        for w, l in zip(win["cards"], linux["cards"]):
            if w["group"] == group and w.get("reference_warnings"):
                raw = w["cea_incident_rh_diagnostic"]
                warnings = " / ".join(w["reference_warnings"])
                lines.append(f"- {w['id']}。CEA 警示为 {warnings}。CEA 打印态质量、动量相对残差为 "
                             f"{fmt(raw['mass_rel'])}、{fmt(raw['momentum_rel'])}。"
                             f"Windows {w.get('solver_error')}。Ubuntu {l.get('solver_error')}。")
        for w, _ in zip(over_win["cards"], over_linux["cards"]):
            ref = w["cea_cj_reference"]
            mach = w["comparison"]["mach1"]["reference"]
            lines.append(f"- {w['id']}。同温同压下 CEA 的 M1 / M_CJ 为 "
                         f"{fmt(mach)} / {fmt(ref['mach'])}，两端均求得静壁反射压缩支。")

lines += [
    "", "## 最大误差", "",
    "统计包含有计算值的 FAIL。跨平台相对差用同一 CEA 参考值作分母。", "",
    "| 指标 | Win 绝对差 | Linux 绝对差 | Win 相对差 | Linux 相对差 | Win–Linux 绝对差 | Win–Linux 相对差 |",
    "|---|---:|---:|---:|---:|---:|---:|",
]
for group, fields in metrics.items():
    for field in fields:
        w, l = ([r["comparison"].get(field) for r in side
                 if r["group"] == group and "comparison" in r] for side in zip(*paired_cards))
        errors = [max((record[key] for record in platform
                       if record and record[key] is not None), default=None)
                  for key in ("abs_error", "rel_error") for platform in (w, l)]
        pairs = [(a["comparison"][field], b["comparison"][field])
                 for a, b in paired_cards
                 if a["group"] == group and field in a.get("comparison", {})
                 and field in b.get("comparison", {})]
        across = [abs(a["actual"] - b["actual"]) for a, b in pairs]
        rel = [d / abs(a["reference"]) for d, (a, _) in zip(across, pairs) if a["reference"]]
        errors.extend([max(across, default=None), max(rel, default=None)])
        lines.append(f"| {group} {field} | " + " | ".join(map(fmt, errors)) + " |")

lines += ["", "## 守恒、切点和相界", ""]
for label, platform, receipt in platforms:
    added = over_win if platform == "win" else over_linux
    rows = receipt["cards"] + added["cards"]
    shocks = [row["results"][station] for row in rows if row["group"] == "E" and row.get("results")
              for station in ("incident", "reflected") if row["results"].get(station)]
    cj = [row["results"] for row in rows if row["group"] == "F" and row.get("results")]
    graphite = [row["results"] for row in rows if row["group"] == "D" and row.get("results")]
    for name, states in (("激波", shocks), ("CJ", [r["state"] for r in cj])):
        if states:
            residuals = [fmt(max(state["RH"][key] for state in states))
                         for key in ("mass", "momentum", "energy")]
            lines.append(f"- {label} {name}最大质量、动量、能量相对残差 " + " / ".join(residuals) + "。")
    if cj:
        parts = [fmt(max(result[key] for result in cj))
                 for key in ("sonic_rel_err", "tangency_rel_err", "grid_speed_rel_err")]
        lines.append(f"- {label} CJ 最大声速、独立切线、加倍网格相对误差 " + " / ".join(parts) + "。")
    if graphite:
        inv = max(abs(x) for result in graphite
                  for x in result["state"]["audit"]["inventory_residual_kmol_per_kg"].values())
        lines.append(f"- {label} D 最大元素库存式残差 {fmt(inv)} kmol/kg。")
    boundary = receipt["graphite_boundary"]
    observed = boundary.get("CH4_TP_1200K_1bar", [])
    sweep = "、".join(f"{fmt(r['O_C_atomic'])}→{fmt(r['X_C(gr)'])}" for r in observed)
    lines.append(f"- {label} CH4/O2 1200 K、1 bar 相界扫描 {boundary['status']}。"
                 + (f"O/C→X(C(gr)) 为 {sweep}，零碳凝聚摩尔数 {boundary['zero_carbon_condensed_moles']}。"
                    if observed else f" {boundary.get('error')}。"))

lines += [
    "", "## 同热力学数据复算", "",
    "复用已建的 NASA21 同源 CEA thermo.lib，保留独立输入输出及库哈希。所有原始 CEA manifest 继续作为外部对照。",
    "这组复算同时控制了气相物种集合与多项式。它可以区分合计热库偏移与求解器差异，仍不能把偏移精确拆给单个物种。",
    "", "| CJ 卡 | Win vs 原生 CEA 最大 ΔX | 同源 CEA vs Win 最大 ΔX | 同源 CEA vs Win 波速绝对差 m/s |",
    "|---|---:|---:|---:|",
]
for row in win["cards"]:
    if row["group"] != "F" or not row.get("results"):
        continue
    path = SAME / row["reference_file"]
    if not path.exists():
        continue
    state = row["results"]["state"]
    got = state["gas"]["X"]
    matched = cea_mole_fractions(path)
    assert matched, path
    native = row["results"]["native_cea_composition"]["fields"]
    same_x = max(abs(x - got.get(name, 0.0)) for name, x in matched.items())
    speed = float(re.search(r"DET VEL,M/SEC\s+([\d.]+)", path.read_text(encoding="ascii"))[1])
    lines.append(f"| {row['id']} | {fmt(max(r['abs_error'] for r in native.values()))} | "
                 f"{fmt(same_x)} | {fmt(abs(speed-state['D_lab_m_s']))} |")

lines += [
    "", "| 激波卡 | 同源 CEA 最大相对 Δ(T2, P2, ρ2, T5, P5, ρ5) |",
    "|---|---:|",
]
for row in win["cards"]:
    if row["group"] != "E" or not row.get("comparison"):
        continue
    path = SAME / row["reference_file"]
    if not path.exists():
        continue
    text = path.read_text(encoding="ascii")
    assert "NO CONVERGENCE" not in text, path
    data = {}
    for label, fields in ((r"T, K", ("T2_K", "T5_K")),
                          (r"P, BAR", ("P2_bar", "P5_bar")),
                          (r"RHO, KG/CU M", ("rho2_kg_m3", "rho5_kg_m3"))):
        matches = re.findall(r"^ " + label + r"[ ]+([+-]?\d+\.\d+)([-+ ]\d+)?", text, re.M)
        assert len(matches) == 3, (path, label, matches)
        for name, (mantissa, exponent) in zip(fields, matches[1:]):
            data[name] = float(mantissa + ("e" + exponent.strip() if exponent else ""))
    error = max(abs(row["comparison"][name]["actual"] - value) / value
                for name, value in data.items())
    lines.append(f"| {row['id']} | {fmt(error)} |")

lines += ["", "## 原生 CEA 痕量物种截断", "",
          "| 卡 | 目录未含物种的总 X | 前三大未含物种 |", "|---|---:|---|"]
species_block = CATALOG.read_text(encoding="utf-8").split("\nspecies:\n")[1]
species = {name.strip("'") for name in re.findall(r"^  - name: (.+)", species_block, re.M)}
for row in win["cards"]:
    if row["group"] not in ("D", "F") or not row.get("reference_file"):
        continue
    original = cea_mole_fractions(REF / row["reference_file"])
    omitted = sorted(((x, name) for name, x in original.items() if name not in species), reverse=True)
    total = sum(x for x, _ in omitted)
    leading = "、".join(f"{name} {fmt(x)}" for x, name in omitted[:3]) or "—"
    lines.append(f"| {row['id']} | {fmt(total)} | {leading} |")

lines += ["", "## 原始 CEA 正例门保留项", ""]
for label, platform, receipt in platforms:
    for row in receipt["cards"]:
        if row["status"] != "PASS":
            details = row.get("error", row.get("reason", "、".join(row.get("failed_fields", []))))
            lines.append(f"- {label} {row['id']} {row['status']}。{details}。")

lines += [
    "", "## 来源与重放", "",
    "- 自足目录保留 Cantera 3.2.0 的 21 种 NASA7 气相系数，加入 C3H8 L 6/90 与纯 C(gr) n 4/83，固相密度 2160 kg/m³。对照 CEA 原生库的 OH g 4/02，Cantera 目录采用 OH TPIS78。",
    "- D 的 CEA 气体和固体 X 以总气固摩尔数归一化。manifest 近似 Y 用气相总摩尔数对应的 M=(1/n) 直接换算。表中 Y 参考值除以 (1−X_C(gr))，原近似值仍在回执中。E 的入射 u2 为波系速度，v2 为实验室速度。静壁反射验实验室速度和 RH 守恒。CEA 反射段的 U5+V2 使用 CEA 自身的速度定义。",
    "- E 采用 §8 的 0.2% 相对门。初次诊断额外使用 0.1% 冻结波门，原生 CEA 表中 E04 P5 与 E06 T5、ρ5 越过该诊断线。E04 与 E06 的同源复算用于核对这一偏移。",
    "- CJ 使用 257／513 点扫描、局部黄金分割、独立 Hugoniot 切线以及两种步长重新求解 SP 的平衡声速。分支判断限于目录的有效温区及有限采样。F 的原生 CEA 组分偏差以单独字段逐项记录。D/E/F 数值门和诊断字段定义见 JSON。",
    "- Windows 清除继承环境后使用同目录私有 DLL。Ubuntu 在工作目录上的私有 tmpfs 中构建并以 env -i LANG=zh_CN.UTF-8 执行，运行依赖见 linux_ldd.log。",
    "- 较早的空 Ubuntu JSON 对应被终止的试跑，归档中的退出码为 143。完整原始卡回执的退出码为 1，JSON 记录 22 PASS 和 2 HOLD。归档脚本单独保留进程退出码，并验证收到的 JSON 非空且可解析。",
    "- 同源 CEA 复算保留原始输入、输出、生成的 NASA9 热库文本与二进制库。其 thermo.lib SHA-256 461026D5A3AB7EE5DBC3C885A7062A7AA655B76E147DE1CB444D72C62E7BADDE。",
    f"- NASA CEA EXE SHA-256 {win['cea_exe_sha256']}。CEA thermo.lib SHA-256 {win['thermo_lib_sha256']}。",
    f"- 自足目录 SHA-256 {win['catalog_sha256']}。Cantera 原始 nasa_gas.yaml SHA-256 4de6199d65d2d3db782e30573720c723130953707336add59713b02d8667e4db，原始 graphite.yaml SHA-256 6074b6dd691785403dee1eeebf8e583b747681c34a148746bab2256282939cbd。",
    "- 根 Cargo.lock SHA-256 585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D。根 Cargo.toml SHA-256 12C3EA514093E2FB3F080F9A9B9F3D9FA83679A8A78DE4EB025F7CC4BD952D18。见双平台根文件哈希回执。",
    "- 公开入口为 gaseq_app::solve_graphite、solve_shock、solve_detonation。请求／结果类型分别为 MultiphaseSolveRequest／GraphiteResult、ShockRequest／ShockResult、DetonationRequest／DetonationResult。波系热物性后端为 CanteraWaveGas。重放命令 gaseq-qual --def-qual <原始CEA目录> <YAML> 与 gaseq-qual --def-qual-overdrive <同源CEA目录> <YAML>。前者记录原始 HOLD 的非零退出码，Linux 脚本完整归档 JSON。后者双平台均退出 0。",
]
def compare_platforms(pairs):
    per_field = {}
    cards = []
    for windows, ubuntu in pairs:
        assert windows["id"] == ubuntu["id"]
        row = {"id": windows["id"], "group": windows["group"],
               "windows_status": windows["status"], "linux_status": ubuntu["status"]}
        a = windows.get("comparison", {}).copy()
        b = ubuntu.get("comparison", {}).copy()
        if windows["group"] == "F":
            for fields, side in ((a, windows), (b, ubuntu)):
                fields.update(side["results"]["native_cea_composition"]["fields"])
        assert a.keys() == b.keys()
        differences = {}
        for key, left in a.items():
            right = b[key]
            assert left["reference"] == right["reference"], (row["id"], key)
            delta = abs(left["actual"] - right["actual"])
            reference = left["reference"]
            diff = {"win": left["actual"], "linux": right["actual"], "abs": delta,
                    "relative_to_cea": delta / abs(reference) if reference else None}
            differences[key] = diff
            maximum = per_field.setdefault(row["group"] + ":" + key,
                                           {"abs": 0.0, "relative_to_cea": None})
            maximum["abs"] = max(maximum["abs"], delta)
            if diff["relative_to_cea"] is not None:
                maximum["relative_to_cea"] = max(maximum["relative_to_cea"] or 0.0, diff["relative_to_cea"])
        if not differences and is_verified_negative(windows):
            assert is_verified_negative(ubuntu)
            diagnostics = ("mass_rel", "momentum_rel")
            row["negative_branch"] = {
                key: abs(windows["cea_incident_rh_diagnostic"][key]
                         - ubuntu["cea_incident_rh_diagnostic"][key]) for key in diagnostics}
        row["differences"] = differences
        cards.append(row)
    return {"count": len(cards), "maximum_by_group_and_field": per_field, "cards": cards}

cross = compare_platforms(paired_cards)
(OUT / "def_cross_platform.json").write_text(
    json.dumps(cross, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
lines += ["- 双平台全卡逐项差值见 def_cross_platform.json。"]
(OUT / "w9_t2_shock_cj_gr_report.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
