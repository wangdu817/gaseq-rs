import subprocess
import hashlib
import json
import re
from pathlib import Path

WORKDIR = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w9\prep\cea_ref_def")
EXE = WORKDIR / "FCEA2.exe"

def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()

def run_case(case_id: str, inp_text: str) -> tuple[Path, str]:
    inp_path = WORKDIR / f"{case_id}.inp"
    out_path = WORKDIR / f"{case_id}.out"
    inp_path.write_text(inp_text, encoding="ascii")
    if out_path.exists():
        out_path.unlink()
    proc = subprocess.run(
        [str(EXE)],
        input=f"{case_id}\n",
        text=True,
        capture_output=True,
        cwd=str(WORKDIR),
        timeout=30,
    )
    if not out_path.exists():
        raise RuntimeError(f"{case_id} did not produce .out (rc={proc.returncode}, stdout={proc.stdout}, stderr={proc.stderr})")
    text = out_path.read_text(encoding="ascii", errors="replace")
    return out_path, text

def parse_float_cea(s: str) -> float:
    """Parse CEA compact scientific notation like '1.234-5' or '1.234 5'."""
    s = s.strip()
    # Replace space-separated exponent like '1.2345 -2' or '1.2345  2'
    m = re.match(r'^([+-]?\d+(?:\.\d*)?)\s+([+-]?\d+)$', s)
    if m:
        return float(f"{m.group(1)}e{m.group(2)}")
    m = re.match(r'^([+-]?\d+(?:\.\d*)?)([+-]\d+)$', s)
    if m:
        return float(f"{m.group(1)}e{m.group(2)}")
    return float(s)

def extract_line_numbers(text: str, label_regex: str) -> list[float]:
    m = re.search(label_regex + r"([^\r\n]+)", text)
    if not m:
        return []
    tail = m.group(1)
    # Match floats including CEA style '1.234-5' or '1.2345 -3'
    toks = re.findall(r"[+-]?\d+\.\d*(?:[Ee][+-]?\d+|[+-]\d+|\s+[+-]\d+)?|[+-]?\d+(?:[Ee][+-]?\d+|[+-]\d+)", tail)
    vals = []
    for t in toks:
        try:
            vals.append(parse_float_cea(t))
        except ValueError:
            pass
    return vals

def parse_mole_fractions_section(text: str, marker: str = "MOLE FRACTIONS") -> dict[str, list[float]]:
    idx = text.find(marker)
    if idx < 0:
        return {}
    block = text[idx + len(marker):]
    lines = block.splitlines()
    out = {}
    for ln in lines[1:]:
        s = ln.strip()
        if not s:
            continue
        if s.startswith("* ") or s == "*":
            break
        if s.startswith("THERMODYNAMIC") or s.startswith("PERFORMANCE") or s.startswith("TRACE") or s.startswith("PRODUCTS") or s.startswith("DETONATION") or s.startswith("SHOCK") or s.startswith("INITIAL") or s.startswith("REFLECTED"):
            break
        parts = s.split()
        if len(parts) < 2:
            continue
        name = parts[0]
        # Re-join CEA split exponents like ['0.1234', '-2']
        nums = []
        i = 1
        while i < len(parts):
            tok = parts[i]
            if i + 1 < len(parts) and re.match(r"^[+-]?\d+$", parts[i + 1]) and re.match(r"^[+-]?\d+\.\d*$", tok):
                nums.append(parse_float_cea(f"{tok} {parts[i+1]}"))
                i += 2
            else:
                try:
                    nums.append(parse_float_cea(tok))
                except ValueError:
                    break
                i += 1
        if nums:
            out[name] = nums
    return out

# ---------------------------------------------------------------------------
# D: Graphite C(gr) multiphase equilibrium (6 cases)
# ---------------------------------------------------------------------------
D_CASES = [
    ("D01_CH4_O2_phi3p8_1bar_TP1200", "CH4", 1.9, 1.0, 0.0, "tp", "t,k=1200 p,bar=1.0", "Near-boundary CH4/O2 (O/C=1.053 > 1, pure gas)"),
    ("D02_CH4_O2_phi4p5_1bar_TP1200", "CH4", 2.25, 1.0, 0.0, "tp", "t,k=1200 p,bar=1.0", "Rich CH4/O2 (O/C=0.889 < 1, C(gr) precipitation TP)"),
    ("D03_CH4_O2_phi4p5_1bar_HP", "CH4", 2.25, 1.0, 0.0, "hp", "p,bar=1.0", "Rich CH4/O2 (O/C=0.889 < 1, adiabatic HP with C(gr))"),
    ("D04_C2H2_O2_phi2p4_1bar_TP1800", "C2H2,acetylene", 0.96, 1.0, 0.0, "tp", "t,k=1800 p,bar=1.0", "Near-boundary C2H2/O2 (O/C=1.042 > 1, pure gas)"),
    ("D05_C2H2_O2_phi3p2_1bar_TP1800", "C2H2,acetylene", 1.28, 1.0, 0.0, "tp", "t,k=1800 p,bar=1.0", "Rich C2H2/O2 (O/C=0.781 < 1, C(gr) precipitation TP)"),
    ("D06_C3H8_air_phi5p5_1bar_TP1200", "C3H8", 1.1, 1.0, 3.76, "tp", "t,k=1200 p,bar=1.0", "Rich C3H8/air (O/C=0.606 < 1, C(gr) precipitation TP)"),
]

d_manifest = {
    "group": "D_graphite_multiphase",
    "generator": "run_cea_def.py",
    "cea_exe_sha256": sha256_file(EXE),
    "thermo_lib_sha256": sha256_file(WORKDIR / "thermo.lib"),
    "graphite_source_note": "NASA Glenn thermo.lib native C(gr) record (standard solid graphite, 200-5000 K / 200-6000 K range; compare with Cantera 3.2.0 graphite_c.yaml in manifest notes).",
    "cases": [],
}

print("=== Running D: Graphite C(gr) ===")
for cid, fuel, mf, mo2, mn2, prob, cond, desc in D_CASES:
    n2_line = f"  name=N2 moles={mn2} t,k=298.15\n" if mn2 > 0 else ""
    inp = (
        f"prob case={cid} {prob}\n"
        f"  {cond}\n"
        f"react\n"
        f"  name={fuel} moles={mf} t,k=298.15\n"
        f"  name=O2 moles={mo2} t,k=298.15\n"
        f"{n2_line}"
        f"output trace=1e-12 siunits\n"
        f"end\n"
    )
    out_path, txt = run_case(cid, inp)
    T = extract_line_numbers(txt, r"T,\s*K")
    P = extract_line_numbers(txt, r"P,\s*BAR")
    rho = extract_line_numbers(txt, r"RHO,\s*KG/CU M")
    molar_mass = extract_line_numbers(txt, r"M,\s*\(1/n\)")
    moles = parse_mole_fractions_section(txt, "MOLE FRACTIONS")
    cgr_mol = moles.get("C(gr)", [0.0])[0]
    # Also compute top 6 gas species
    top_gas = sorted(
        [(k, v[0]) for k, v in moles.items() if k != "C(gr)" and v],
        key=lambda x: -x[1],
    )[:6]
    # Approximate mass fraction of C(gr)
    M_val = molar_mass[0] if molar_mass else None
    cgr_mass = (cgr_mol * 12.011 / M_val) if (M_val and cgr_mol > 0) else 0.0
    rec = {
        "case_id": cid,
        "description": desc,
        "problem": prob,
        "fuel": fuel,
        "moles": {"fuel": mf, "O2": mo2, "N2": mn2},
        "T_K": T[0] if T else None,
        "P_bar": P[0] if P else None,
        "rho_kg_m3": rho[0] if rho else None,
        "M_g_mol": M_val,
        "C_gr_mole_fraction": cgr_mol,
        "C_gr_mass_fraction_approx": round(cgr_mass, 6),
        "top_gas_mole_fractions": {k: v for k, v in top_gas},
        "out_file": out_path.name,
        "out_sha256": sha256_file(out_path),
    }
    d_manifest["cases"].append(rec)
    print(f"  {cid}: T={rec['T_K']} K, P={rec['P_bar']} bar, rho={rec['rho_kg_m3']}, X_C(gr)={cgr_mol:.5e}")

# ---------------------------------------------------------------------------
# E: Incident / Reflected Shock (frozen & equilibrium, 6 cases)
# ---------------------------------------------------------------------------
E_CASES = [
    ("E01_N2_M3p0", [("N2", 1.0)], 298.15, 0.1, "mach1=3.0", "Pure N2 shock M1=3.0"),
    ("E02_N2_M6p0", [("N2", 1.0)], 298.15, 0.1, "mach1=6.0", "Pure N2 strong shock M1=6.0 (dissociation check)"),
    ("E03_Air_M2p5", [("O2", 1.0), ("N2", 3.76)], 298.15, 0.1, "mach1=2.5", "Explicit air O2:N2=1:3.76 M1=2.5"),
    ("E04_Air_M5p0", [("O2", 1.0), ("N2", 3.76)], 298.15, 0.1, "mach1=5.0", "Explicit air O2:N2=1:3.76 M1=5.0"),
    ("E05_H2_O2_Ar_M3p5", [("H2", 2.0), ("O2", 1.0), ("Ar", 7.0)], 298.15, 0.1, "mach1=3.5", "2H2+O2+7Ar shock M1=3.5"),
    ("E06_CH4_air_M4p0", [("CH4", 1.0), ("O2", 2.0), ("N2", 7.52)], 298.15, 0.1, "mach1=4.0", "Stoich CH4/air shock M1=4.0"),
]

def parse_shock_block(block: str) -> dict:
    def first_val(pat):
        vals = extract_line_numbers(block, pat)
        return vals[0] if vals else None
    def last_val(pat):
        vals = extract_line_numbers(block, pat)
        return vals[-1] if vals else None
    # Note: in CEA shock output, columns are usually condition 1, 2 (incident), 5 (reflected)
    return {
        "u1_m_s": first_val(r"U1,\s*M/SEC"),
        "mach1": first_val(r"MACH NUMBER1"),
        "P2_bar": first_val(r"P2,\s*BAR") if "P2," in block else None,
        "T2_K": first_val(r"T2,\s*K") if "T2," in block else None,
        "rho2_kg_m3": first_val(r"RHO2,\s*KG/CU M") if "RHO2," in block else None,
        "u2_m_s": first_val(r"U2,\s*M/SEC") if "U2," in block else None,
        "P5_bar": first_val(r"P5,\s*BAR") if "P5," in block else None,
        "T5_K": first_val(r"T5,\s*K") if "T5," in block else None,
        "rho5_kg_m3": first_val(r"RHO5,\s*KG/CU M") if "RHO5," in block else None,
        "u5_plus_v2_m_s": first_val(r"U5\+V2,\s*M/SEC") if "U5+V2," in block else None,
        "P_bar_row": extract_line_numbers(block, r"P,\s*BAR"),
        "T_K_row": extract_line_numbers(block, r"T,\s*K"),
        "rho_row": extract_line_numbers(block, r"RHO,\s*KG/CU M"),
        "gamma_s_row": extract_line_numbers(block, r"GAMMAs"),
        "son_vel_row": extract_line_numbers(block, r"SON VEL,M/SEC"),
        "v2_m_s": first_val(r"V2,\s*M/SEC") if "V2," in block else None,
    }

e_manifest = {
    "group": "E_shock_incident_reflected",
    "generator": "run_cea_def.py",
    "cea_exe_sha256": sha256_file(EXE),
    "thermo_lib_sha256": sha256_file(WORKDIR / "thermo.lib"),
    "cases": [],
}

print("\n=== Running E: Shock (Frozen + Equilibrium, Incident + Reflected) ===")
for cid, reacts, t1, p1, mspec, desc in E_CASES:
    rlines = "\n".join(f"  name={sp} moles={m} t,k={t1}" for sp, m in reacts)
    # Run frozen and equilibrium separately for crisp, unambiguous parsing
    mode_results = {}
    for mode, flags in [("frozen", "froz incd refl"), ("equilibrium", "eql incd refl")]:
        mcid = f"{cid}_{mode[:2]}"
        inp = (
            f"prob case={mcid} shock {flags}\n"
            f"  t,k={t1} p,bar={p1} {mspec}\n"
            f"react\n{rlines}\n"
            f"output trace=1e-12 siunits\n"
            f"end\n"
        )
        out_path, txt = run_case(mcid, inp)
        inc_idx = txt.find("SHOCKED GAS (2)--INCIDENT--")
        refl_idx = txt.find("REFLECTED")
        parsed_inc = {}
        parsed_refl = {}
        def grab(pat, s):
            vals = extract_line_numbers(s, pat)
            return vals[0] if vals else None
        inc_block = txt[inc_idx:refl_idx] if (inc_idx >= 0 and refl_idx > inc_idx) else (txt[inc_idx:] if inc_idx >= 0 else "")
        refl_block = txt[refl_idx:] if refl_idx >= 0 else ""
        parsed_inc = {
            "u1_m_s": grab(r"U1,\s*M/SEC", txt),
            "mach1": grab(r"MACH NUMBER1", txt),
            "P2_bar": grab(r"P,\s*BAR", inc_block),
            "T2_K": grab(r"T,\s*K", inc_block),
            "rho2_kg_m3": grab(r"RHO,\s*KG/CU M", inc_block),
            "u2_m_s": grab(r"U2,\s*M/SEC", inc_block),
            "v2_m_s": grab(r"V2,\s*M/SEC", inc_block),
            "gamma_s2": grab(r"GAMMAs", inc_block),
            "a2_m_s": grab(r"SON VEL,M/SEC", inc_block),
        }
        if parsed_inc["u2_m_s"] is not None and parsed_inc["a2_m_s"]:
            parsed_inc["M2_shock_frame"] = round(parsed_inc["u2_m_s"] / parsed_inc["a2_m_s"], 5)
        parsed_refl = {
            "P5_bar": grab(r"P,\s*BAR", refl_block),
            "T5_K": grab(r"T,\s*K", refl_block),
            "rho5_kg_m3": grab(r"RHO,\s*KG/CU M", refl_block),
            "gamma_s5": grab(r"GAMMAs", refl_block),
            "a5_m_s": grab(r"SON VEL,M/SEC", refl_block),
            "u5_plus_v2_m_s": grab(r"U5\+V2,\s*M/SEC", refl_block),
        }
        mode_results[mode] = {
            "incident": parsed_inc,
            "reflected": parsed_refl,
            "out_file": out_path.name,
            "out_sha256": sha256_file(out_path),
        }
        print(f"  {mcid}: T2={parsed_inc['T2_K']} K, P2={parsed_inc['P2_bar']} bar, T5={parsed_refl['T5_K']} K, P5={parsed_refl['P5_bar']} bar")
    e_manifest["cases"].append({
        "case_id": cid,
        "description": desc,
        "initial": {"T1_K": t1, "P1_bar": p1, "spec": mspec, "reactants": dict(reacts)},
        "results": mode_results,
    })

# ---------------------------------------------------------------------------
# F: CJ Detonation (6 cases)
# ---------------------------------------------------------------------------
F_CASES = [
    ("F01_2H2_O2_1bar", [("H2", 2.0), ("O2", 1.0)], 298.15, 1.0, "Stoich H2/O2 CJ detonation"),
    ("F02_2H2_O2_7Ar_1bar", [("H2", 2.0), ("O2", 1.0), ("Ar", 7.0)], 298.15, 1.0, "2H2+O2+7Ar standard SDToolbox benchmark"),
    ("F03_CH4_2O2_1bar", [("CH4", 1.0), ("O2", 2.0)], 298.15, 1.0, "Stoich CH4/O2 CJ detonation"),
    ("F04_CH4_air_1bar", [("CH4", 1.0), ("O2", 2.0), ("N2", 7.52)], 298.15, 1.0, "Stoich CH4/air CJ detonation"),
    ("F05_C2H2_2p5O2_1bar", [("C2H2,acetylene", 1.0), ("O2", 2.5)], 298.15, 1.0, "Stoich C2H2/O2 CJ detonation"),
    ("F06_2H2_O2_7Ar_0p2bar", [("H2", 2.0), ("O2", 1.0), ("Ar", 7.0)], 298.15, 0.2, "Low-pressure 2H2+O2+7Ar CJ detonation"),
]

f_manifest = {
    "group": "F_detonation_CJ",
    "generator": "run_cea_def.py",
    "cea_exe_sha256": sha256_file(EXE),
    "thermo_lib_sha256": sha256_file(WORKDIR / "thermo.lib"),
    "cases": [],
}

print("\n=== Running F: CJ Detonation ===")
for cid, reacts, t1, p1, desc in F_CASES:
    rlines = "\n".join(f"  name={sp} moles={m} t,k={t1}" for sp, m in reacts)
    inp = (
        f"prob case={cid} det\n"
        f"  t,k={t1} p,bar={p1}\n"
        f"react\n{rlines}\n"
        f"output trace=1e-12 siunits\n"
        f"end\n"
    )
    out_path, txt = run_case(cid, inp)
    det_idx = txt.find("DETONATION PARAMETERS")
    burned_idx = txt.find("BURNED GAS")
    b_block = txt[burned_idx:det_idx] if (burned_idx >= 0 and det_idx > burned_idx) else txt
    d_block = txt[det_idx:] if det_idx >= 0 else txt
    def grab(pat, s):
        vals = extract_line_numbers(s, pat)
        return vals[0] if vals else None
    moles = parse_mole_fractions_section(txt, "MOLE FRACTIONS")
    top_prod = sorted([(k, v[0]) for k, v in moles.items() if v], key=lambda x: -x[1])[:8]
    rec = {
        "case_id": cid,
        "description": desc,
        "initial": {"T1_K": t1, "P1_bar": p1, "reactants": dict(reacts)},
        "D_CJ_m_s": grab(r"DET VEL,M/SEC", d_block),
        "M_CJ": grab(r"DET MACH NUMBER", d_block),
        "P_CJ_bar": grab(r"P,\s*BAR", b_block),
        "T_CJ_K": grab(r"T,\s*K", b_block),
        "rho_CJ_kg_m3": grab(r"RHO,\s*KG/CU M", b_block),
        "gamma_s_CJ": grab(r"GAMMAs", b_block),
        "a_eq_CJ_m_s": grab(r"SON VEL,M/SEC", b_block),
        "P_ratio_CJ_1": grab(r"P/P1", d_block),
        "T_ratio_CJ_1": grab(r"T/T1", d_block),
        "rho_ratio_CJ_1": grab(r"RHO/RHO1", d_block),
        "top_product_mole_fractions": {k: v for k, v in top_prod},
        "out_file": out_path.name,
        "out_sha256": sha256_file(out_path),
    }
    f_manifest["cases"].append(rec)
    print(f"  {cid}: D_CJ={rec['D_CJ_m_s']} m/s, M_CJ={rec['M_CJ']}, P_CJ={rec['P_CJ_bar']} bar, T_CJ={rec['T_CJ_K']} K, a_eq={rec['a_eq_CJ_m_s']} m/s")

# Write manifests
for fname, obj in [
    ("D_graphite_manifest.json", d_manifest),
    ("E_shock_manifest.json", e_manifest),
    ("F_detonation_manifest.json", f_manifest),
]:
    p = WORKDIR / fname
    p.write_text(json.dumps(obj, indent=2), encoding="utf-8")
    print(f"\nWROTE {p} | sha256={sha256_file(p)}")
