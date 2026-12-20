#!/usr/bin/env python3
"""Run all 16 B-group NASA CEA (FCEA2) cards using the same-data thermo.lib
(compiled from nasa21_gas.yaml), plus optional native thermo.lib sensitivity run.

Never modifies original cards in evidence/w1/ref_cards/B_cea_cards/.
Writes adjusted run copies to evidence/w2/cea_ref/cards_run/.
Writes raw .out files to evidence/w2/cea_ref/raw_out/ (and raw_out_native/).
Writes structured B_cea_reference.json and B_cea_audit.json.
"""
import difflib
import json
import math
import re
import shutil
import subprocess
from datetime import datetime, timezone
from pathlib import Path

ORIG_CARDS_DIR = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w1\ref_cards\B_cea_cards")
DIAG_JSON = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w1\ref_cards\B_cea_cards\B_cantera32_diagnostic.json")

OUT_DIR = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w2\cea_ref")
CARDS_RUN_DIR = OUT_DIR / "cards_run"
RAW_OUT_DIR = OUT_DIR / "raw_out"
RAW_OUT_NATIVE_DIR = OUT_DIR / "raw_out_native"

SAME_DATA_DIR = Path(r"E:\gaseq-rust\tools\cea\run_same_data")
NATIVE_DIR = Path(r"E:\gaseq-rust\tools\cea\run_native")
CEA_ASSETS = Path(r"E:\gaseq-rust\tools\cea\CEA_Wrap\CEA_Wrap\assets")

SPECIES_21 = [
    "H2", "O2", "H", "O", "OH", "H2O", "HO2", "H2O2",
    "CO", "CO2", "CH4", "CH3", "C", "C2H4", "C2H2,acetylene",
    "N2", "NO", "NO2", "N", "NH3", "Ar",
]


def parse_cea_float(tok: str) -> float:
    """Parse CEA compact scientific notation like '1.6655 3' or '5.9295-6' or '1.234E-5'."""
    tok = tok.strip()
    m = re.fullmatch(r"([+-]?\d+(?:\.\d*)?)\s+([+-]?\d+)", tok)
    if m:
        return float(m.group(1)) * (10.0 ** int(m.group(2)))
    m2 = re.fullmatch(r"([+-]?\d+(?:\.\d*)?)([+-]\d+)", tok)
    if m2:
        return float(m2.group(1)) * (10.0 ** int(m2.group(2)))
    return float(tok.replace("D", "E").replace("d", "e"))


def parse_cea_out(text: str) -> dict:
    """Parse a single-point FCEA2 SIUNITS .out file."""
    lines = text.splitlines()
    res = {
        "fatal_error": any("FATAL" in ln for ln in lines),
        "warnings": [ln.strip() for ln in lines if "WARNING!!" in ln],
        "reactants_read": [],
        "species_considered": None,
        "trace_threshold": None,
        "P_Pa": None,
        "T_K": None,
        "rho_kg_m3": None,
        "h_J_kg": None,
        "u_J_kg": None,
        "s_J_kgK": None,
        "MW_kg_kmol": None,
        "cp_eq_J_kgK": None,
        "gamma_s": None,
        "a_eq_m_s": None,
        "X": {},
    }
    in_react = False
    in_mole_frac = False
    for ln in lines:
        s = ln.strip()
        if s.startswith("TRACE="):
            m = re.search(r"TRACE=\s*([0-9.E+-]+)", s)
            if m:
                res["trace_threshold"] = float(m.group(1))
        if "REACTANT" in ln and "MOLES" in ln and "TEMP,K" in ln:
            in_react = True
            continue
        if in_react:
            if not s:
                in_react = False
            elif s.startswith(("F:", "O:", "N:")) or re.match(r"^[A-Z]:\s", s):
                parts = s.split()
                if len(parts) >= 4:
                    res["reactants_read"].append({
                        "role": parts[0],
                        "name": parts[1],
                        "moles": float(parts[2]),
                        "T_K": float(parts[4]) if len(parts) >= 5 else None,
                    })
        if s.startswith("MOLE FRACTIONS"):
            in_mole_frac = True
            continue
        if in_mole_frac:
            if not s:
                continue
            if s.startswith("*") or "THERMODYNAMIC PROPERTIES" in s or s.startswith("PRODUCTS"):
                if res["X"]:
                    in_mole_frac = False
                continue
            # Format: '*H2                5.9295-6' or 'H2O                1.1844-1' or 'Ar                 0.0000 0'
            m = re.match(r"^\*?([A-Za-z0-9,]+)\s+([+-]?\d+(?:\.\d*)?(?:\s+[+-]?\d+|[+-]\d+)?)$", s)
            if m:
                sp_name = m.group(1)
                val = parse_cea_float(m.group(2))
                res["X"][sp_name] = val
            else:
                if res["X"]:
                    in_mole_frac = False

        # Thermodynamic properties (SI units)
        if ln.startswith(" P, BAR"):
            val = parse_cea_float(ln[15:].strip())
            res["P_Pa"] = val * 1.0e5
        elif ln.startswith(" T, K"):
            res["T_K"] = parse_cea_float(ln[15:].strip())
        elif ln.startswith(" RHO, KG/CU M"):
            res["rho_kg_m3"] = parse_cea_float(ln[15:].strip())
        elif ln.startswith(" H, KJ/KG"):
            res["h_J_kg"] = parse_cea_float(ln[15:].strip()) * 1000.0
        elif ln.startswith(" U, KJ/KG"):
            res["u_J_kg"] = parse_cea_float(ln[15:].strip()) * 1000.0
        elif ln.startswith(" S, KJ/(KG)(K)"):
            res["s_J_kgK"] = parse_cea_float(ln[15:].strip()) * 1000.0
        elif ln.startswith(" M, (1/n)"):
            res["MW_kg_kmol"] = parse_cea_float(ln[15:].strip())
        elif ln.startswith(" Cp, KJ/(KG)(K)"):
            res["cp_eq_J_kgK"] = parse_cea_float(ln[15:].strip()) * 1000.0
        elif ln.startswith(" GAMMAs"):
            res["gamma_s"] = parse_cea_float(ln[15:].strip())
        elif ln.startswith(" SON VEL,M/SEC"):
            res["a_eq_m_s"] = parse_cea_float(ln[15:].strip())

    # Count species listed under "SPECIES BEING CONSIDERED"
    m_sp = re.search(
        r"LAST thermo\.inp UPDATE:.*?\n\n(.*?)\n\n\s*O/F",
        text,
        flags=re.S,
    )
    if m_sp:
        raw_tokens = re.findall(r"(?:\*?[A-Za-z][A-Za-z0-9,]*)", m_sp.group(1))
        # Filter out ref codes like TPIS78, L, 8/89, etc. - better: match entries preceded by ref date
        # Actually just count tokens matching our 21 species case-insensitively
        s21_low = {sp.lower(): sp for sp in SPECIES_21}
        found = []
        for t in raw_tokens:
            clean = t.lstrip("*").lower()
            if clean in s21_low and s21_low[clean] not in found:
                found.append(s21_low[clean])
        res["species_considered"] = found
    return res


def adjust_card_text(orig_text: str) -> str:
    """Minimal syntax adjustment for FCEA2 parser:
    Remove redundant 'reac ' prefix on reactant lines inside the 'react' block.
    Wait: also ensure lines are <= 80 chars or check if FCEA2 wraps 'only' cleanly.
    """
    out_lines = []
    in_react = False
    for line in orig_text.splitlines():
        stripped = line.strip()
        low = stripped.lower()
        if low == "react":
            in_react = True
            out_lines.append(line)
            continue
        if in_react and low.startswith("reac "):
            # Remove leading 'reac ' while preserving indentation
            new_line = re.sub(r"^(\s*)reac\s+", r"\1", line, count=1, flags=re.I)
            out_lines.append(new_line)
            continue
        if in_react and (low.startswith("only") or low.startswith("output") or low.startswith("end")):
            in_react = False
        out_lines.append(line)
    return "\n".join(out_lines) + "\n"


def run_fcea2_case(run_dir: Path, case_stem: str, card_text: str) -> tuple[int, str]:
    inp_path = run_dir / f"{case_stem}.inp"
    out_path = run_dir / f"{case_stem}.out"
    plt_path = run_dir / f"{case_stem}.plt"
    for p in (out_path, plt_path):
        if p.exists():
            p.unlink()
    inp_path.write_text(card_text, encoding="ascii")
    proc = subprocess.run(
        [str(run_dir / "FCEA2.exe")],
        input=f"{case_stem}\n",
        cwd=str(run_dir),
        text=True,
        capture_output=True,
        timeout=30,
    )
    out_text = out_path.read_text(encoding="ascii", errors="replace") if out_path.exists() else ""
    return proc.returncode, out_text


def audit_case(case_id: str, prob: str, cea: dict, ct: dict) -> dict:
    ct_eq = ct["eq_state"]
    t_ref = cea["T_K"]
    t_ct = ct_eq["T_K"]
    dt = t_ct - t_ref
    t_tol = max(2.0, 0.001 * t_ref)
    t_pass = abs(dt) <= t_tol

    p_ref = cea["P_Pa"]
    p_ct = ct_eq["P_Pa"]
    dp_rel = abs(p_ct - p_ref) / p_ref
    p_pass = True if prob != "UV" else (dp_rel <= 0.002)

    rho_ref = cea["rho_kg_m3"]
    rho_ct = ct_eq["rho_kg_m3"]
    drho_rel = abs(rho_ct - rho_ref) / rho_ref
    rho_pass = drho_rel <= 0.002

    # Normalize CEA species map (case-insensitive to canonical 21)
    s21_low = {sp.lower(): sp for sp in SPECIES_21}
    cea_X = {}
    for k, v in cea["X"].items():
        ck = s21_low.get(k.lower(), k)
        cea_X[ck] = v

    major_max_dx = 0.0
    major_worst_sp = None
    major_fails = []
    trace_max_dlog = 0.0
    trace_worst_sp = None
    trace_fails = []
    trace_holds = []

    for sp in SPECIES_21:
        x_ct = ct_eq["X"].get(sp, 0.0)
        x_cea = cea_X.get(sp, None)  # None means NOT printed by CEA (below trace threshold)
        x_max = max(x_ct, x_cea if x_cea is not None else 0.0)
        if x_max >= 1e-3:
            if x_cea is None:
                major_fails.append({"species": sp, "x_ct": x_ct, "x_cea": None, "reason": "missing_major"})
            else:
                dx = abs(x_ct - x_cea)
                if dx > major_max_dx:
                    major_max_dx = dx
                    major_worst_sp = sp
                if dx > 5e-4:
                    major_fails.append({"species": sp, "x_ct": x_ct, "x_cea": x_cea, "dx": dx})
        elif x_max >= 1e-8:
            if x_cea is None or x_cea <= 0.0:
                # CEA did not print this species (trace threshold is 1e-12; could be precision/output omission)
                trace_holds.append({
                    "species": sp,
                    "x_ct": x_ct,
                    "x_cea": x_cea,
                    "reason": "unprinted_in_cea_output",
                })
            elif x_ct <= 0.0:
                trace_fails.append({
                    "species": sp,
                    "x_ct": x_ct,
                    "x_cea": x_cea,
                    "reason": "true_zero_in_cantera_vs_positive_in_cea",
                })
            else:
                dlog = abs(math.log10(x_ct) - math.log10(x_cea))
                if dlog > trace_max_dlog:
                    trace_max_dlog = dlog
                    trace_worst_sp = sp
                if dlog > 0.1:
                    trace_fails.append({
                        "species": sp,
                        "x_ct": x_ct,
                        "x_cea": x_cea,
                        "dlog10": dlog,
                    })

    if not t_pass or not p_pass or not rho_pass or major_fails or trace_fails or cea["fatal_error"]:
        status = "FAIL"
    elif trace_holds:
        status = "HOLD"
    else:
        status = "PASS"

    return {
        "id": case_id,
        "problem": prob,
        "status": status,
        "T_cea_K": t_ref,
        "T_ct_K": t_ct,
        "dT_K": dt,
        "T_tol_K": t_tol,
        "T_pass": t_pass,
        "P_cea_Pa": p_ref,
        "P_ct_Pa": p_ct,
        "dP_rel": dp_rel,
        "P_pass": p_pass,
        "rho_cea_kg_m3": rho_ref,
        "rho_ct_kg_m3": rho_ct,
        "drho_rel": drho_rel,
        "rho_pass": rho_pass,
        "major_max_abs_dX": major_max_dx,
        "major_worst_sp": major_worst_sp,
        "major_fails": major_fails,
        "trace_max_abs_dlog10X": trace_max_dlog,
        "trace_worst_sp": trace_worst_sp,
        "trace_fails": trace_fails,
        "trace_holds": trace_holds,
        "cea_warnings": cea["warnings"],
        "cea_reactants_count": len(cea["reactants_read"]),
        "cea_species_considered_count": len(cea["species_considered"]) if cea["species_considered"] else 0,
    }


def main():
    CARDS_RUN_DIR.mkdir(parents=True, exist_ok=True)
    RAW_OUT_DIR.mkdir(parents=True, exist_ok=True)
    RAW_OUT_NATIVE_DIR.mkdir(parents=True, exist_ok=True)
    NATIVE_DIR.mkdir(parents=True, exist_ok=True)

    # Prepare native thermo.lib run dir for cross-library sensitivity check
    for fn in ("FCEA2.exe", "thermo.lib", "trans.lib"):
        shutil.copy2(CEA_ASSETS / fn, NATIVE_DIR / fn)

    diag = json.loads(DIAG_JSON.read_text(encoding="utf-8"))
    ct_by_id = {c["id"]: c for c in diag["cases"]}

    inp_files = sorted(ORIG_CARDS_DIR.glob("B*.inp"))
    assert len(inp_files) == 16, f"Expected 16 inp files, found {len(inp_files)}"

    card_diffs = []
    ref_cases = []
    audit_cases = []
    native_sens_cases = []

    for inp_path in inp_files:
        case_id = inp_path.stem
        orig_text = inp_path.read_text(encoding="ascii")
        run_text = adjust_card_text(orig_text)
        run_card_path = CARDS_RUN_DIR / inp_path.name
        run_card_path.write_text(run_text, encoding="ascii")

        diff_lines = list(difflib.unified_diff(
            orig_text.splitlines(),
            run_text.splitlines(),
            fromfile=f"orig/{inp_path.name}",
            tofile=f"cards_run/{inp_path.name}",
            lineterm="",
        ))
        card_diffs.append({"file": inp_path.name, "diff": diff_lines})

        # 1) Same-data run
        rc, out_text = run_fcea2_case(SAME_DATA_DIR, case_id, run_text)
        (RAW_OUT_DIR / f"{case_id}.out").write_text(out_text, encoding="ascii")
        parsed = parse_cea_out(out_text)
        ct_case = ct_by_id[case_id]
        prob = ct_case["problem"]
        aud = audit_case(case_id, prob, parsed, ct_case)
        ref_cases.append({
            "id": case_id,
            "problem": prob,
            "inp_orig": inp_path.name,
            "inp_run": f"cards_run/{inp_path.name}",
            "raw_out": f"raw_out/{case_id}.out",
            "exit_code": rc,
            "cea_result": parsed,
        })
        audit_cases.append(aud)

        # 2) Native thermo.lib cross-library sensitivity run
        rc_n, out_n = run_fcea2_case(NATIVE_DIR, case_id, run_text)
        (RAW_OUT_NATIVE_DIR / f"{case_id}.out").write_text(out_n, encoding="ascii")
        pn = parse_cea_out(out_n)
        dt_n = ct_case["eq_state"]["T_K"] - pn["T_K"] if pn["T_K"] is not None else None
        dt_n_rel = abs(dt_n) / pn["T_K"] if (dt_n is not None and pn["T_K"]) else None
        native_sens_cases.append({
            "id": case_id,
            "problem": prob,
            "T_native_K": pn["T_K"],
            "T_samedata_K": parsed["T_K"],
            "dT_native_minus_samedata_K": (pn["T_K"] - parsed["T_K"]) if (pn["T_K"] and parsed["T_K"]) else None,
            "dT_native_vs_ct_rel": dt_n_rel,
            "P_native_Pa": pn["P_Pa"],
            "rho_native_kg_m3": pn["rho_kg_m3"],
        })

        print(
            f"{case_id:<32} [{aud['status']:<4}] "
            f"T_cea={parsed['T_K']:.2f} T_ct={ct_case['eq_state']['T_K']:.2f} dT={aud['dT_K']:+.2f}K | "
            f"dP={aud['dP_rel']*100:.4f}% drho={aud['drho_rel']*100:.4f}% | "
            f"max|dX|={aud['major_max_abs_dX']:.2e} ({aud['major_worst_sp']}) | "
            f"max|dlog10|={aud['trace_max_abs_dlog10X']:.3f} ({aud['trace_worst_sp']})"
        )

    counts = {s: sum(1 for c in audit_cases if c["status"] == s) for s in ("PASS", "FAIL", "HOLD")}
    summary = {
        "counts": counts,
        "max_abs_dT_K": max(abs(c["dT_K"]) for c in audit_cases),
        "max_abs_dP_rel_UV": max((c["dP_rel"] for c in audit_cases if c["problem"] == "UV"), default=0.0),
        "max_abs_dP_rel_all": max(c["dP_rel"] for c in audit_cases),
        "max_abs_drho_rel": max(c["drho_rel"] for c in audit_cases),
        "max_major_abs_dX": max(c["major_max_abs_dX"] for c in audit_cases),
        "max_trace_abs_dlog10X": max(c["trace_max_abs_dlog10X"] for c in audit_cases),
    }

    now_utc = datetime.now(timezone.utc).isoformat()
    (OUT_DIR / "B_cea_reference.json").write_text(json.dumps({
        "label": "NASA_CEA_FCEA2_SAME_DATA_NASA21",
        "generated_at_utc": now_utc,
        "solver": "NASA-Glenn Chemical Equilibrium Program CEA2 (May 21, 2004, FCEA2.exe)",
        "thermo_lib_mode": "same_data_nasa21_gas_yaml",
        "cases_count": len(ref_cases),
        "cases": ref_cases,
    }, indent=2), encoding="utf-8")

    (OUT_DIR / "B_cea_audit.json").write_text(json.dumps({
        "generated_at_utc": now_utc,
        "spec": "FINAL_SPEC v1.2-RC §8.1-8.3",
        "diagnostic_baseline": str(DIAG_JSON),
        "summary": summary,
        "card_diffs": card_diffs,
        "cases": audit_cases,
        "native_thermo_sensitivity": native_sens_cases,
    }, indent=2), encoding="utf-8")

    print("\n=== SUMMARY ===")
    print(json.dumps(summary, indent=2))


if __name__ == "__main__":
    main()
