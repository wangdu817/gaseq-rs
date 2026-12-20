#!/usr/bin/env python3
"""Construct a same-data NASA9 thermo_nasa21.inp directly from nasa21_gas.yaml
and compile it with genuine NASA Glenn FCEA2.exe into thermo.lib.

Exact NASA7 (P_ref = 101325 Pa) -> NASA9 (P_ref = 100000 Pa) conversion:
    c1 = 0, c2 = 0, c3..c7 = a1..a5
    b1 = a6
    b2 = a7 + ln(101325 / 100000)
so that chemical potential mu_i(T, P, X) and entropy s_i(T, P, X) match
nasa21_gas.yaml identically at every physical (T, P, X).
"""
import math
import shutil
import subprocess
from pathlib import Path
import yaml

R_GAS = 8314.46261815324  # J/(kmol*K)
P_ATM = 101325.0
P_BAR = 100000.0
LN_SHIFT = math.log(P_ATM / P_BAR)

AW_REF = {"C": 12.011, "H": 1.008, "O": 15.999, "N": 14.007, "Ar": 39.948}

NASA21_YAML = Path(r"E:\gaseq-rust\gaseq-rs\data\catalogs\nasa21_gas.yaml")
CEA_ASSETS = Path(r"E:\gaseq-rust\tools\cea\CEA_Wrap\CEA_Wrap\assets")
RUN_DIR = Path(r"E:\gaseq-rust\tools\cea\run_same_data")
OUT_INP = RUN_DIR / "thermo_nasa21.inp"
OUT_EVIDENCE_INP = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w2\cea_ref\thermo_nasa21.inp")


def eval_nasa7_h(coeffs, T):
    a1, a2, a3, a4, a5, a6, _ = coeffs
    h_rt = a1 + a2 * T / 2.0 + a3 * T**2 / 3.0 + a4 * T**3 / 4.0 + a5 * T**4 / 5.0 + a6 / T
    return h_rt * R_GAS * T / 1000.0  # J/mol


def fmt_d16(val: float) -> str:
    # Fortran 16.9D notation, e.g. ' 2.344331120D+00' or '-1.947815100D-05'
    if val == 0.0:
        return " 0.000000000D+00"
    s = f"{val:16.9E}".replace("E", "D")
    assert len(s) == 16, f"Bad length for {val}: '{s}' ({len(s)})"
    return s


def fmt_formula(comp: dict) -> str:
    # Up to 5 element pairs, each 8 chars: 2-char symbol (uppercase left-justified) + 6.2f count
    items = list(comp.items())
    assert len(items) <= 5
    out = ""
    for el, cnt in items:
        sym = el.upper()
        out += f"{sym:<2}{float(cnt):6.2f}"
    while len(out) < 40:
        out += "        "
    return out[:40]


def format_species_record(sp: dict) -> list[str]:
    name = sp["name"]
    comp = sp["composition"]
    note = sp["thermo"].get("note", "").strip()
    ranges = list(sp["thermo"]["temperature-ranges"])
    data = list(sp["thermo"]["data"])
    # FCEA2 requires >= 2 temperature intervals for gas products above 1000 K;
    # if a NASA7 species has a single interval [200, 6000] (like Ar), split it
    # into two identical intervals [200, 1000] and [1000, 6000] with the exact same coefficients.
    if len(data) == 1 and ranges[0] < 1000.0 < ranges[1]:
        ranges = [ranges[0], 1000.0, ranges[1]]
        data = [data[0], data[0]]
    n_int = len(data)
    mw = sum(AW_REF[el] * cnt for el, cnt in comp.items())
    # Hf(298.15) in J/mol using low-T interval
    hf298 = eval_nasa7_h(data[0], 298.15)
    # Line 1: 18-char name + comment (total <= 80)
    line1 = f"{name:<18}from nasa21_gas.yaml (Cantera 3.2.0 nasa_gas.yaml) {note}"
    line1 = line1[:80].ljust(80)
    # Line 2: I2 n_int, 1X, A6 ref_code, 1X, 40-char formula, I2 phase (0=gas), F13.7 MW, F15.3 Hf298
    # Match exact columns of thermo_spg.inp:
    # ' 3 g10/97 AG  1.00    0.00    0.00    0.00    0.00 0  107.8682000     284900.000'
    ref_code = (note[:6] if note else "n21   ").ljust(6)
    # Wait: thermo_spg.inp has cols 1-2 n_int, col 3 blank, cols 4-9 ref_code, col 10 blank, cols 11-50 formula (40 chars), col 51 blank, col 52 phase ('0'), cols 53-65 MW (13 chars), cols 66-80 Hf298 (15 chars)
    line2 = f"{n_int:2d} {ref_code} {fmt_formula(comp)} 0{mw:13.7f}{hf298:15.3f}"
    assert len(line2) == 80, f"line2 len {len(line2)}: '{line2}'"
    lines = [line1, line2]
    for idx in range(n_int):
        t_low = float(ranges[idx])
        t_high = float(ranges[idx + 1])
        a1, a2, a3, a4, a5, a6, a7 = data[idx]
        # tline matching thermo_spg.inp:
        # '    200.000   1000.0007 -2.0 -1.0  0.0  1.0  2.0  3.0  4.0  0.0         6197.428'
        tline = f"{t_low:11.3f}{t_high:11.3f}7 -2.0 -1.0  0.0  1.0  2.0  3.0  4.0  0.0            0.000"
        assert len(tline) == 80, f"tline len {len(tline)}: '{tline}'"
        # c1line: a(-2), a(-1), a(0)=a1, a(1)=a2, a(2)=a3
        c1line = fmt_d16(0.0) + fmt_d16(0.0) + fmt_d16(a1) + fmt_d16(a2) + fmt_d16(a3)
        assert len(c1line) == 80
        # c2line: a(3)=a4, a(4)=a5, 16 blanks, b1=a6, b2=a7+ln(101325/100000)
        c2line = fmt_d16(a4) + fmt_d16(a5) + (" " * 16) + fmt_d16(a6) + fmt_d16(a7 + LN_SHIFT)
        assert len(c2line) == 80
        lines.extend([tline, c1line, c2line])
    return lines


def main():
    RUN_DIR.mkdir(parents=True, exist_ok=True)
    cat = yaml.safe_load(NASA21_YAML.read_text(encoding="utf-8"))
    sp_order = cat["phases"][0]["species"]
    yaml_map = {s["name"]: s for s in cat["species"]}

    out_lines = [
        "! Gaseq-RS W2-T2 same-data NASA9 thermo library generated from nasa21_gas.yaml".ljust(80),
        "! Source: Cantera 3.2.0 nasa_gas.yaml (21 ideal-gas species, 200-6000 K)".ljust(80),
        "! b2 shifted by +ln(101325/100000) so s0(1 bar) gives exact 101325 Pa mu/s".ljust(80),
        "thermo".ljust(80),
        "    200.00   1000.00   6000.00  20000.     12/20/26".ljust(80),
    ]
    for name in sp_order:
        out_lines.extend(format_species_record(yaml_map[name]))
    out_lines.append("END PRODUCTS".ljust(80))
    out_lines.append("END REACTANTS".ljust(80))

    text = "\n".join(out_lines) + "\n"
    OUT_INP.write_text(text, encoding="ascii")
    OUT_EVIDENCE_INP.write_text(text, encoding="ascii")
    print(f"Wrote {OUT_INP} ({len(sp_order)} species, {len(out_lines)} lines)")

    # Copy FCEA2.exe and trans.lib to RUN_DIR
    shutil.copy2(CEA_ASSETS / "FCEA2.exe", RUN_DIR / "FCEA2.exe")
    shutil.copy2(CEA_ASSETS / "trans.lib", RUN_DIR / "trans.lib")

    # Remove any old thermo.lib before compiling
    old_lib = RUN_DIR / "thermo.lib"
    if old_lib.exists():
        old_lib.unlink()

    # Compile thermo_nasa21.inp -> thermo.lib using FCEA2.exe
    proc = subprocess.run(
        [str(RUN_DIR / "FCEA2.exe")],
        input="thermo_nasa21\n",
        cwd=str(RUN_DIR),
        text=True,
        capture_output=True,
        timeout=30,
    )
    print(f"FCEA2 compile exit code: {proc.returncode}")
    out_log = (RUN_DIR / "thermo_nasa21.out").read_text(encoding="ascii", errors="replace")
    print("--- thermo_nasa21.out (tail) ---")
    print("\n".join(out_log.splitlines()[-25:]))
    lib_path = RUN_DIR / "thermo.lib"
    if lib_path.exists():
        print(f"SUCCESS: Compiled {lib_path} ({lib_path.stat().st_size} bytes)")
    else:
        print("FAILED: thermo.lib was not created!")
        raise SystemExit(1)


if __name__ == "__main__":
    main()
