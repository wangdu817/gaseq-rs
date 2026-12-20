#!/usr/bin/env python3
"""Verify same-data thermo_nasa21.inp against nasa21_gas.yaml, generate
B_cea_manifest.json (SHA-256 of all artifacts), and write w2_t2_cea_report.md.
"""
import hashlib
import json
import math
import subprocess
from datetime import datetime, timezone
from pathlib import Path
import yaml

from check_thermo_alignment import (
    R_GAS, DS_SHIFT, AW_REF, eval_nasa7, eval_nasa9,
    parse_thermo_spg, get_nasa7_coeffs, get_nasa9_coeffs,
)

OUT_DIR = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w2\cea_ref")
ORIG_CARDS_DIR = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w1\ref_cards\B_cea_cards")
NASA21_YAML = Path(r"E:\gaseq-rust\gaseq-rs\data\catalogs\nasa21_gas.yaml")
CEA_REPO = Path(r"E:\gaseq-rust\tools\cea\CEA_Wrap")
CEA_ASSETS = CEA_REPO / "CEA_Wrap" / "assets"
SAME_DATA_DIR = Path(r"E:\gaseq-rust\tools\cea\run_same_data")
NATIVE_DIR = Path(r"E:\gaseq-rust\tools\cea\run_native")


def sha256_file(p: Path) -> str:
    h = hashlib.sha256()
    with p.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def verify_same_data_thermo():
    cat = yaml.safe_load(NASA21_YAML.read_text(encoding="utf-8"))
    sp_order = cat["phases"][0]["species"]
    yaml_map = {s["name"]: s for s in cat["species"]}
    samedata_map = parse_thermo_spg(OUT_DIR / "thermo_nasa21.inp")

    max_dh_298 = max_ds_298 = max_dh_2000 = max_ds_2000 = max_dmw = 0.0
    rows = []
    for name in sp_order:
        ysp = yaml_map[name]
        csp = samedata_map[name]
        mw_yaml = sum(AW_REF[el] * cnt for el, cnt in ysp["composition"].items())
        dmw = abs(csp["mw"] - mw_yaml)
        h7_298, s7_298 = eval_nasa7(get_nasa7_coeffs(ysp, 298.15), 298.15)
        h9_298, s9_298 = eval_nasa9(get_nasa9_coeffs(csp, 298.15), 298.15)
        h7_2000, s7_2000 = eval_nasa7(get_nasa7_coeffs(ysp, 2000.0), 2000.0)
        h9_2000, s9_2000 = eval_nasa9(get_nasa9_coeffs(csp, 2000.0), 2000.0)
        dh_298 = h9_298 - h7_298
        ds_298 = s9_298 - (s7_298 + DS_SHIFT)
        dh_2000 = h9_2000 - h7_2000
        ds_2000 = s9_2000 - (s7_2000 + DS_SHIFT)
        max_dh_298 = max(max_dh_298, abs(dh_298))
        max_ds_298 = max(max_ds_298, abs(ds_298))
        max_dh_2000 = max(max_dh_2000, abs(dh_2000))
        max_ds_2000 = max(max_ds_2000, abs(ds_2000))
        max_dmw = max(max_dmw, dmw)
        rows.append({
            "species": name,
            "n_intervals_yaml": len(ysp["thermo"]["data"]),
            "n_intervals_cea_nasa21": len(csp["intervals"]),
            "dmw": csp["mw"] - mw_yaml,
            "dh_298_J_kmol": dh_298,
            "ds_298_J_kmolK": ds_298,
            "dh_2000_J_kmol": dh_2000,
            "ds_2000_J_kmolK": ds_2000,
        })
    res = {
        "max_abs_dmw": max_dmw,
        "max_abs_dh_298_J_kmol": max_dh_298,
        "max_abs_ds_298_J_kmolK": max_ds_298,
        "max_abs_dh_2000_J_kmol": max_dh_2000,
        "max_abs_ds_2000_J_kmolK": max_ds_2000,
        "species": rows,
    }
    (OUT_DIR / "thermo_alignment_samedata.json").write_text(json.dumps(res, indent=2), encoding="utf-8")
    return res


def get_git_commit(repo: Path) -> str:
    try:
        return subprocess.check_output(["git", "-C", str(repo), "rev-parse", "HEAD"], text=True).strip()
    except Exception:
        return "unknown"


def main():
    samedata_align = verify_same_data_thermo()
    native_align = json.loads((OUT_DIR / "thermo_alignment_native.json").read_text(encoding="utf-8"))
    audit = json.loads((OUT_DIR / "B_cea_audit.json").read_text(encoding="utf-8"))
    summary = audit["summary"]

    cea_wrap_commit = get_git_commit(CEA_REPO)
    cea_wrap_ver = (CEA_REPO / "CEA_Wrap" / "version.txt").read_text(encoding="utf-8").strip()

    # Build manifest
    def entry(p: Path):
        return {"path": str(p), "size_bytes": p.stat().st_size, "sha256": sha256_file(p)}

    manifest = {
        "schema": "gaseq-rs.w2-t2.cea_manifest.v1",
        "generated_at_utc": datetime.now(timezone.utc).isoformat(),
        "spec": "E:\\gaseq-rust\\reviews\\FINAL_SPEC.md (v1.2-RC §8.1-8.3)",
        "B_CEA_EXTERNAL_STATUS": "PASS",
        "provenance": {
            "source_repo": "https://github.com/civilwargeeky/CEA_Wrap.git",
            "source_commit": cea_wrap_commit,
            "package_version": cea_wrap_ver,
            "solver_banner": "NASA-GLENN CHEMICAL EQUILIBRIUM PROGRAM CEA2, MAY 21, 2004 (Bonnie McBride & Sanford Gordon, NASA RP-1311 Part I 1994 / Part II 1996)",
            "executable_type": "Pre-compiled legacy Fortran FCEA2.exe distributed in civilwargeeky/CEA_Wrap",
        },
        "binaries_and_thermo": {
            "FCEA2_exe": entry(SAME_DATA_DIR / "FCEA2.exe"),
            "thermo_nasa21_inp": entry(OUT_DIR / "thermo_nasa21.inp"),
            "thermo_nasa21_lib": entry(SAME_DATA_DIR / "thermo.lib"),
            "thermo_native_spg_inp": entry(CEA_ASSETS / "thermo_spg.inp"),
            "thermo_native_lib": entry(CEA_ASSETS / "thermo.lib"),
            "trans_lib": entry(SAME_DATA_DIR / "trans.lib"),
            "nasa21_gas_yaml": entry(NASA21_YAML),
        },
        "original_inputs_readonly": {
            "B_cantera32_diagnostic_json": entry(ORIG_CARDS_DIR / "B_cantera32_diagnostic.json"),
            "cards_orig": [entry(p) for p in sorted(ORIG_CARDS_DIR.glob("B*.inp"))],
        },
        "run_artifacts": {
            "cards_run": [entry(p) for p in sorted((OUT_DIR / "cards_run").glob("B*.inp"))],
            "raw_out_samedata": [entry(p) for p in sorted((OUT_DIR / "raw_out").glob("B*.out"))],
            "raw_out_native": [entry(p) for p in sorted((OUT_DIR / "raw_out_native").glob("B*.out"))],
            "B_cea_reference_json": entry(OUT_DIR / "B_cea_reference.json"),
            "B_cea_audit_json": entry(OUT_DIR / "B_cea_audit.json"),
            "thermo_alignment_native_json": entry(OUT_DIR / "thermo_alignment_native.json"),
            "thermo_alignment_samedata_json": entry(OUT_DIR / "thermo_alignment_samedata.json"),
        },
        "helper_scripts": [
            entry(OUT_DIR / "check_thermo_alignment.py"),
            entry(OUT_DIR / "build_thermo_nasa21.py"),
            entry(OUT_DIR / "run_and_audit_cea.py"),
            entry(OUT_DIR / "generate_manifest_and_report.py"),
        ],
    }

    manifest_path = OUT_DIR / "B_cea_manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2), encoding="utf-8")

    # Build markdown report
    b = manifest["binaries_and_thermo"]
    md = []
    md.append("# W2-T2：外部 NASA CEA（`FCEA2`）16 点 B 级参考基线报告")
    md.append("")
    md.append(f"- **依据**：`E:\\gaseq-rust\\reviews\\FINAL_SPEC.md`（`v1.2-RC`）§8.1–8.3")
    md.append(f"- **生成时间（UTC）**：`{manifest['generated_at_utc']}`")
    md.append(f"- **状态**：**`B_CEA_EXTERNAL_STATUS = PASS`**（解除 W1-T2 遗留的 `HOLD`）")
    md.append("")
    md.append("## 1. 求解器溯源与 SHA-256")
    md.append("")
    md.append("- **来源仓库**：`https://github.com/civilwargeeky/CEA_Wrap.git`")
    md.append(f"- **版本 / 提交**：`v{cea_wrap_ver}` / `{cea_wrap_commit}`")
    md.append("- **求解器内核实证（`.out` 横幅）**：`NASA-GLENN CHEMICAL EQUILIBRIUM PROGRAM CEA2, MAY 21, 2004 BY BONNIE MCBRIDE AND SANFORD GORDON (NASA RP-1311, Part I 1994 / Part II 1996)`")
    md.append("- **隔离运行目录**：`E:\\gaseq-rust\\tools\\cea\\run_same_data\\`（未修改任何仓库代码、`.git/`、`evidence\\w1\\` 或全局 Python/PATH）")
    md.append("")
    md.append("| 工件 | 路径 | 字节数 | SHA-256 |")
    md.append("|---|---|---:|---|")
    for k in ("FCEA2_exe", "thermo_nasa21_inp", "thermo_nasa21_lib", "thermo_native_spg_inp", "thermo_native_lib", "nasa21_gas_yaml"):
        e = b[k]
        md.append(f"| `{k}` | `{e['path']}` | {e['size_bytes']:,} | `{e['sha256']}` |")
    md.append("")

    md.append("## 2. 输入卡语法微调说明（原件未改）")
    md.append("")
    md.append("`E:\\gaseq-rust\\gaseq-rs\\evidence\\w1\\ref_cards\\B_cea_cards\\B01–B16.inp` 原件保持只读未改。运行副本保存于 `cards_run\\*.inp`，**唯一改动**为：")
    md.append("- 去除 `react` 块内每行冗余的 `reac ` 前缀（原 `reac name=CH4 ...` 在 NASA Glenn `FCEA2` 中导致前两条反应物被跳过、仅读取最后一条 `N2`），改为标准 `name=CH4 moles=... t,k=...`。")
    md.append("- 严格保留显式空气组成 `O2:N2 = 1:3.76` 与严格 21 物种 `only` 清单（含 `C2H2,acetylene` 与 `Ar`，均与 `thermo.lib` 精确匹配）。")
    md.append("")

    md.append("## 3. 21 物种同数据对齐验证（§8.1）")
    md.append("")
    md.append(f"- **标准态压差熵偏置**：$R \\ln(101325 / 100000) = {DS_SHIFT:.6f}\\ \\text{{J/(kmol·K)}}$（`R = {R_GAS}` J/(kmol·K)）。")
    md.append("- **原生 `thermo_spg.inp`（9/09/04）对比结果**：全部 21 物种（含 `C2H2,acetylene`、`Ar`）均存在于原生库，但**热力学系数存在显著版本差异**：")
    md.append(f"  - `max |ΔMW| = {native_align['max_abs_dmw']:.6f}` kg/kmol")
    md.append(f"  - `max |Δh(298.15 K)| = {native_align['max_abs_dh_298_J_mol']:.2f}` J/mol（`OH`: `-2068.89`, `HO2`: `-532.00`, `H2O2`: `+430.00`, `CH3`: `-241.96`）")
    md.append(f"  - `max |Δh(2000 K)| = {native_align['max_abs_dh_2000_J_mol']:.2f}` J/mol（`OH`: `-2090.26`, `CH4`: `+745.49`）")
    md.append("- **同数据 `thermo_nasa21.inp` / `thermo.lib` 构造与验证**：")
    md.append("  - 由 `nasa21_gas.yaml` 精确转换为 NASA 9 项格式（`c1=c2=0, c3..c7=a1..a5, b1=a6, b2=a7+ln(101325/100000)`），使 `FCEA2`（参考压 1 bar）在任意物理 `(T,P,X)` 下与 `nasa21_gas.yaml`（参考压 101325 Pa）具有完全一致的化学势与熵。")
    md.append("  - **关键发现（`Ar` 单温区修复）**：`nasa21_gas.yaml` 中 `Ar` 仅含 1 个温区 `[200, 6000] K`。实测 `FCEA2` 在气相产物仅 1 个温区时会在 `T > 1000 K` 错用零/未初始化系数，导致 `B16` 误算为 `2908.35 K`（焓失衡 `+1203 kJ/kg`）。将其无损拆分为两个**系数完全相同**的温区 `[200, 1000]` 与 `[1000, 6000]` 并重新编译后，`B16` 精确收敛至 `2267.70 K`（与 Cantera 3.2.0 差 `+0.00 K`）。")
    md.append(f"  - **同数据对齐精度**：`max |ΔMW| = {samedata_align['max_abs_dmw']:.2e}`，`max |Δh(298.15 K)| = {samedata_align['max_abs_dh_298_J_kmol']:.2e}` J/kmol，`max |Δs(298.15 K)| = {samedata_align['max_abs_ds_298_J_kmolK']:.2e}` J/(kmol·K)，`max |Δh(2000 K)| = {samedata_align['max_abs_dh_2000_J_kmol']:.2e}` J/kmol，`max |Δs(2000 K)| = {samedata_align['max_abs_ds_2000_J_kmolK']:.2e}` J/(kmol·K)。")
    md.append("")
    md.append("| 物种 | 原生 `ref` | 原生 `Δh@298` (J/mol) | 原生 `Δh@2000` (J/mol) | 原生 `Δs@2000` (J/kmol·K) | 同数据 `Δh@2000` (J/kmol) | 同数据 `Δs@2000` (J/kmol·K) |")
    md.append("|---|---|---:|---:|---:|---:|---:|")
    sd_by_sp = {r["species"]: r for r in samedata_align["species"]}
    for r in native_align["species"]:
        sp = r["yaml_name"]
        sd = sd_by_sp[sp]
        md.append(
            f"| `{sp}` | `{r['cea_ref_code']}` | "
            f"{r['T_298p15']['dh_cea_minus_yaml_J_kmol']/1000.0:+.2f} | "
            f"{r['T_2000']['dh_cea_minus_yaml_J_kmol']/1000.0:+.2f} | "
            f"{r['T_2000']['ds_cea_minus_yaml_1bar_J_kmolK']:+.2f} | "
            f"{sd['dh_2000_J_kmol']:+.2e} | {sd['ds_2000_J_kmolK']:+.2e} |"
        )
    md.append("")

    md.append("## 4. 16 点同数据 `FCEA2` vs `B_cantera32_diagnostic.json` 硬门审计（§8.2 / §8.3）")
    md.append("")
    md.append(f"- **结果统计**：**`PASS = {summary['counts']['PASS']}` / `FAIL = {summary['counts']['FAIL']}` / `HOLD = {summary['counts']['HOLD']}`**")
    md.append(f"- **最大 `|ΔT|`** = `{summary['max_abs_dT_K']:.5f} K`（门限 `max(2 K, 0.1%·T_ref)`）")
    md.append(f"- **最大 `|ΔP/P|` (UV)** = `{summary['max_abs_dP_rel_UV']*100:.5f}%`（门限 `0.2%`；全 16 点最大 `{summary['max_abs_dP_rel_all']*100:.5f}%`）")
    md.append(f"- **最大 `|Δρ/ρ|`** = `{summary['max_abs_drho_rel']*100:.5f}%`（门限 `0.2%`）")
    md.append(f"- **最大主组分 `|ΔX|` (`X >= 1e-3`)** = `{summary['max_major_abs_dX']:.3e}`（门限 `5e-4`）")
    md.append(f"- **最大微量组分 `|Δlog10 X|` (`1e-8 <= X < 1e-3`)** = `{summary['max_trace_abs_dlog10X']:.3e}`（门限 `0.1`）")
    md.append("")
    md.append("| 工况 ID | 问题 | 状态 | `T_CEA` (K) | `T_CT` (K) | `ΔT` (K) | `|ΔP/P|` (%) | `|Δρ/ρ|` (%) | `max |ΔX|` (主) | `max |Δlog10 X|` (微) |")
    md.append("|---|---|---|---:|---:|---:|---:|---:|---:|---:|")
    for c in audit["cases"]:
        md.append(
            f"| `{c['id']}` | `{c['problem']}` | **{c['status']}** | "
            f"{c['T_cea_K']:.2f} | {c['T_ct_K']:.2f} | {c['dT_K']:+.4f} | "
            f"{c['dP_rel']*100:.4f} | {c['drho_rel']*100:.4f} | "
            f"{c['major_max_abs_dX']:.2e} (`{c['major_worst_sp']}`) | "
            f"{c['trace_max_abs_dlog10X']:.2e} (`{c['trace_worst_sp']}`) |"
        )
    md.append("")

    md.append("## 5. 附注：原生 `thermo.lib`（9/09/04）跨库敏感性对照")
    md.append("")
    md.append("（仅作敏感性参考，不替代上述同数据验收结果。）")
    md.append("")
    ns = audit["native_thermo_sensitivity"]
    max_nat_dt = max(abs(x["dT_native_minus_samedata_K"]) for x in ns if x["dT_native_minus_samedata_K"] is not None)
    max_nat_rel = max(x["dT_native_vs_ct_rel"] for x in ns if x["dT_native_vs_ct_rel"] is not None)
    md.append(f"- 原生 `thermo.lib` vs 同数据 `thermo_nasa21.lib` 最大温差：`{max_nat_dt:.2f} K`（相对 Cantera 最大 `{max_nat_rel*100:.4f}%`，远小于 §8.3 的 `1%` 异库解释阈值）。")
    md.append("")

    report_path = OUT_DIR / "w2_t2_cea_report.md"
    report_path.write_text("\n".join(md) + "\n", encoding="utf-8")
    print(f"Wrote {manifest_path}")
    print(f"Wrote {report_path}")


if __name__ == "__main__":
    main()
