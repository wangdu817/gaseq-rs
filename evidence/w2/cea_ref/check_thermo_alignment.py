#!/usr/bin/env python3
"""Compare all 21 species in nasa21_gas.yaml (NASA7, 101325 Pa) against
CEA2 thermo_spg.inp (NASA9, 100000 Pa) at T = 298.15 K and 2000.0 K.

Explicitly accounts for standard-state pressure shift:
    s0(1 bar) = s0(1 atm) + R * ln(101325 / 100000)
at fixed h0(T).
"""
import json
import math
from pathlib import Path
import yaml

R_GAS = 8314.46261815324  # J / (kmol * K), exact CODATA 2018 / FINAL_SPEC §4.1
P_ATM = 101325.0
P_BAR = 100000.0
DS_SHIFT = R_GAS * math.log(P_ATM / P_BAR)  # J / (kmol * K) added to 1-atm s0 to get 1-bar s0

NASA21_YAML = Path(r"E:\gaseq-rust\gaseq-rs\data\catalogs\nasa21_gas.yaml")
THERMO_SPG = Path(r"E:\gaseq-rust\tools\cea\CEA_Wrap\CEA_Wrap\assets\thermo_spg.inp")
OUT_JSON = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w2\cea_ref\thermo_alignment_native.json")

# Cantera 3.2.0 / CIAAW atomic weights (used for MW comparison)
AW_REF = {"C": 12.011, "H": 1.008, "O": 15.999, "N": 14.007, "Ar": 39.948}


def eval_nasa7(coeffs, T):
    """Return (h_molar [J/kmol], s_molar [J/(kmol*K)]) at T."""
    a1, a2, a3, a4, a5, a6, a7 = coeffs
    h_rt = a1 + a2 * T / 2.0 + a3 * T**2 / 3.0 + a4 * T**3 / 4.0 + a5 * T**4 / 5.0 + a6 / T
    s_r = a1 * math.log(T) + a2 * T + a3 * T**2 / 2.0 + a4 * T**3 / 3.0 + a5 * T**4 / 4.0 + a7
    return h_rt * R_GAS * T, s_r * R_GAS


def eval_nasa9(coeffs9, T):
    """coeffs9 = [a1..a7, b1, b2] for exponents [-2,-1,0,1,2,3,4].
    Return (h_molar [J/kmol], s_molar [J/(kmol*K)]) at T.
    """
    a1, a2, a3, a4, a5, a6, a7, b1, b2 = coeffs9
    h_rt = (
        -a1 / T**2
        + a2 * math.log(T) / T
        + a3
        + a4 * T / 2.0
        + a5 * T**2 / 3.0
        + a6 * T**3 / 4.0
        + a7 * T**4 / 5.0
        + b1 / T
    )
    s_r = (
        -a1 / (2.0 * T**2)
        - a2 / T
        + a3 * math.log(T)
        + a4 * T
        + a5 * T**2 / 2.0
        + a6 * T**3 / 3.0
        + a7 * T**4 / 4.0
        + b2
    )
    return h_rt * R_GAS * T, s_r * R_GAS


def parse_fortran_float(s):
    s = s.strip().replace("D", "E").replace("d", "e")
    if not s:
        return 0.0
    return float(s)


def parse_thermo_spg(path: Path):
    lines = path.read_text(encoding="ascii", errors="replace").splitlines()
    species = {}
    i = 0
    # Skip header comments until 'thermo' line
    while i < len(lines) and not lines[i].strip().lower().startswith("thermo"):
        i += 1
    i += 2  # skip 'thermo' and global temp line
    while i < len(lines):
        line = lines[i]
        if not line.strip() or line.strip().startswith("!"):
            i += 1
            continue
        if line.strip().lower().startswith("end"):
            break
        name = line[:18].strip()
        if i + 1 >= len(lines):
            break
        meta = lines[i + 1]
        n_int_str = meta[:2].strip()
        if not n_int_str.isdigit():
            i += 1
            continue
        n_int = int(n_int_str)
        ref_code = meta[3:9].strip()
        mw = parse_fortran_float(meta[52:65])
        hf298 = parse_fortran_float(meta[65:80])
        if n_int == 0:
            # Condensed/reactant-only record with 1 extra line
            i += 3
            continue
        intervals = []
        j = i + 2
        for _ in range(n_int):
            tline = lines[j]
            c1line = lines[j + 1]
            c2line = lines[j + 2]
            t_low = parse_fortran_float(tline[0:11])
            t_high = parse_fortran_float(tline[11:22])
            c_a1_5 = [parse_fortran_float(c1line[k * 16 : (k + 1) * 16]) for k in range(5)]
            c_a6_7 = [parse_fortran_float(c2line[k * 16 : (k + 1) * 16]) for k in range(2)]
            # cols 48-64: b1, cols 64-80: b2
            b1 = parse_fortran_float(c2line[48:64])
            b2 = parse_fortran_float(c2line[64:80])
            intervals.append((t_low, t_high, c_a1_5 + c_a6_7 + [b1, b2]))
            j += 3
        species[name] = {
            "name": name,
            "ref_code": ref_code,
            "mw": mw,
            "hf298_J_mol": hf298,
            "intervals": intervals,
        }
        i = j
    return species


def get_nasa7_coeffs(sp_dict, T):
    ranges = sp_dict["thermo"]["temperature-ranges"]
    data = sp_dict["thermo"]["data"]
    if len(ranges) == 2:
        return data[0]
    for idx in range(len(data)):
        if ranges[idx] <= T <= ranges[idx + 1]:
            return data[idx]
    raise ValueError(f"T={T} out of range for {sp_dict['name']}")


def get_nasa9_coeffs(cea_sp, T):
    for t_low, t_high, coeffs in cea_sp["intervals"]:
        if t_low <= T <= t_high:
            return coeffs
    raise ValueError(f"T={T} out of range for CEA {cea_sp['name']}")


def main():
    cat = yaml.safe_load(NASA21_YAML.read_text(encoding="utf-8"))
    sp_order = cat["phases"][0]["species"]
    yaml_map = {s["name"]: s for s in cat["species"]}
    cea_map = parse_thermo_spg(THERMO_SPG)
    cea_lower = {k.lower(): k for k in cea_map}

    rows = []
    max_dh_298 = max_ds_298 = max_dh_2000 = max_ds_2000 = max_dmw = 0.0
    print(f"Loaded {len(cea_map)} species from thermo_spg.inp")
    print(f"Entropy shift R*ln(101325/100000) = {DS_SHIFT:.6f} J/(kmol*K)\n")
    hdr = f"{'Species':<16} {'CEA_name':<16} {'ref':<7} {'dMW':>9} {'dH@298':>12} {'dS@298':>10} {'dH@2000':>12} {'dS@2000':>10}"
    print(hdr)
    print("-" * len(hdr))
    for name in sp_order:
        ysp = yaml_map[name]
        # Lookup CEA name (case-insensitive)
        cea_key = name if name in cea_map else cea_lower.get(name.lower())
        if cea_key is None:
            print(f"{name:<16} MISSING IN thermo_spg.inp")
            rows.append({"yaml_name": name, "cea_name": None, "found": False})
            continue
        csp = cea_map[cea_key]
        mw_yaml = sum(AW_REF[el] * cnt for el, cnt in ysp["composition"].items())
        dmw = csp["mw"] - mw_yaml

        h7_298, s7_298 = eval_nasa7(get_nasa7_coeffs(ysp, 298.15), 298.15)
        h9_298, s9_298 = eval_nasa9(get_nasa9_coeffs(csp, 298.15), 298.15)
        s7_298_1bar = s7_298 + DS_SHIFT

        h7_2000, s7_2000 = eval_nasa7(get_nasa7_coeffs(ysp, 2000.0), 2000.0)
        h9_2000, s9_2000 = eval_nasa9(get_nasa9_coeffs(csp, 2000.0), 2000.0)
        s7_2000_1bar = s7_2000 + DS_SHIFT

        # Differences in kJ/kmol (J/mol) and J/(kmol*K)
        dh_298 = (h9_298 - h7_298) / 1000.0
        ds_298 = s9_298 - s7_298_1bar
        dh_2000 = (h9_2000 - h7_2000) / 1000.0
        ds_2000 = s9_2000 - s7_2000_1bar

        max_dh_298 = max(max_dh_298, abs(dh_298))
        max_ds_298 = max(max_ds_298, abs(ds_298))
        max_dh_2000 = max(max_dh_2000, abs(dh_2000))
        max_ds_2000 = max(max_ds_2000, abs(ds_2000))
        max_dmw = max(max_dmw, abs(dmw))

        print(f"{name:<16} {cea_key:<16} {csp['ref_code']:<7} {dmw:>9.5f} {dh_298:>12.2f} {ds_298:>10.2f} {dh_2000:>12.2f} {ds_2000:>10.2f}")
        rows.append({
            "yaml_name": name,
            "cea_name": cea_key,
            "found": True,
            "cea_ref_code": csp["ref_code"],
            "yaml_note": ysp["thermo"].get("note", ""),
            "mw_yaml_ref": mw_yaml,
            "mw_cea": csp["mw"],
            "dmw": dmw,
            "T_298p15": {
                "h_yaml_J_kmol": h7_298,
                "h_cea_J_kmol": h9_298,
                "dh_cea_minus_yaml_J_kmol": h9_298 - h7_298,
                "s_yaml_1atm_J_kmolK": s7_298,
                "s_yaml_1bar_J_kmolK": s7_298_1bar,
                "s_cea_1bar_J_kmolK": s9_298,
                "ds_cea_minus_yaml_1bar_J_kmolK": ds_298,
            },
            "T_2000": {
                "h_yaml_J_kmol": h7_2000,
                "h_cea_J_kmol": h9_2000,
                "dh_cea_minus_yaml_J_kmol": h9_2000 - h7_2000,
                "s_yaml_1atm_J_kmolK": s7_2000,
                "s_yaml_1bar_J_kmolK": s7_2000_1bar,
                "s_cea_1bar_J_kmolK": s9_2000,
                "ds_cea_minus_yaml_1bar_J_kmolK": ds_2000,
            },
        })

    print("-" * len(hdr))
    print(f"Units: dH in J/mol (= kJ/kmol), dS in J/(kmol*K) (= mJ/(mol*K))")
    print(f"Max |dMW| = {max_dmw:.6f}, |dH@298| = {max_dh_298:.2f} J/mol, |dS@298| = {max_ds_298:.2f} J/(kmol*K)")
    print(f"Max |dH@2000| = {max_dh_2000:.2f} J/mol, |dS@2000| = {max_ds_2000:.2f} J/(kmol*K)")
    OUT_JSON.write_text(json.dumps({
        "R_GAS_J_kmolK": R_GAS,
        "ds_shift_1atm_to_1bar_J_kmolK": DS_SHIFT,
        "source_yaml": str(NASA21_YAML),
        "source_cea_thermo": str(THERMO_SPG),
        "max_abs_dmw": max_dmw,
        "max_abs_dh_298_J_mol": max_dh_298,
        "max_abs_ds_298_J_kmolK": max_ds_298,
        "max_abs_dh_2000_J_mol": max_dh_2000,
        "max_abs_ds_2000_J_kmolK": max_ds_2000,
        "species": rows,
    }, indent=2), encoding="utf-8")
    print(f"\nSaved: {OUT_JSON}")


if __name__ == "__main__":
    main()
