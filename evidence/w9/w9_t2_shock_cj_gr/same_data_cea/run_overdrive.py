"""Replay FCEA2 in the isolated same-data directory and bind the shock/CJ references."""
import hashlib
import json
from pathlib import Path
import re
import subprocess

DIRECTORY = Path(__file__).resolve().parent
T1 = 298.15
P1 = 0.1


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def run(case, problem, species):
    name = DIRECTORY / (case + ".inp")
    output = name.with_suffix(".out")
    lines = [f"prob case={case} {problem}", "react",
             *(f"  name={key} moles={n} t,k={T1}" for key, n in species.items()),
             "output trace=1e-12 siunits", "end"]
    name.write_bytes(("\r\n".join(lines) + "\r\n").encode("ascii"))
    result = subprocess.run([str(DIRECTORY / "FCEA2.exe")], input=case + "\n",
                            cwd=DIRECTORY, text=True, capture_output=True, timeout=20)
    name.with_suffix(".log").write_text(result.stdout + result.stderr, encoding="ascii")
    result.check_returncode()
    text = output.read_text(encoding="ascii")
    if re.search(r"NO CONVERGENCE|ANSWERS NOT RELIABLE|CALCULATIONS WERE STOPPED", text):
        raise RuntimeError(f"CEA did not converge for {case}")
    return text, output


def scalar(text, label):
    match = re.search(r"^\s*" + re.escape(label) + r"[ \t]+([+-]?\d+(?:\.\d+)?)([-+ ]\d+)?", text, re.M)
    if not match:
        raise ValueError(f"Missing CEA field {label}")
    value, exponent = match.groups()
    return float(value + ("e" + exponent.strip() if exponent else ""))


def make_card(case, mach, species):
    cj, cj_file = run(case + "_cj", f"det t,k={T1} p,bar={P1}", species)
    cj_mach = scalar(cj, "DET MACH NUMBER")
    cj_velocity = scalar(cj, "DET VEL,M/SEC")
    assert mach > cj_mach
    text, output = run(case + "_eq", f"shock eql incd refl t,k={T1} p,bar={P1} mach1={mach}", species)
    a = text.index("SHOCKED GAS (2)--INCIDENT--EQUILIBRIUM")
    b = text.index("SHOCKED GAS (5)--REFLECTED--EQUILIBRIUM", a)
    i, r = text[a:b], text[b:]
    incident = {"u1_m_s": scalar(text, "U1, M/SEC"), "mach1": scalar(text, "MACH NUMBER1"),
                "P2_bar": scalar(i, "P, BAR"), "T2_K": scalar(i, "T, K"),
                "rho2_kg_m3": scalar(i, "RHO, KG/CU M"), "u2_m_s": scalar(i, "U2, M/SEC"),
                "v2_m_s": scalar(i, "V2, M/SEC"), "gamma_s2": scalar(i, "GAMMAs"),
                "a2_m_s": scalar(i, "SON VEL,M/SEC")}
    incident["M2_shock_frame"] = incident["u2_m_s"] / incident["a2_m_s"]
    reflected = {"P5_bar": scalar(r, "P, BAR"), "T5_K": scalar(r, "T, K"),
                 "rho5_kg_m3": scalar(r, "RHO, KG/CU M"),
                 "gamma_s5": scalar(r, "GAMMAs"), "a5_m_s": scalar(r, "SON VEL,M/SEC")}
    assert incident["P2_bar"] > P1 and reflected["P5_bar"] > incident["P2_bar"]
    return {"case_id": case, "initial": {"T1_K": T1, "P1_bar": P1, "spec": f"mach1={mach}",
                                         "reactants": species},
            "cj": {"mach": cj_mach, "velocity_m_s": cj_velocity, "out_file": cj_file.name,
                   "out_sha256": sha(cj_file), "in_sha256": sha(cj_file.with_suffix(".inp"))},
            "reference": {"incident": incident, "reflected": reflected, "out_file": output.name,
                          "out_sha256": sha(output), "in_sha256": sha(output.with_suffix(".inp"))}}


def main():
    manifest = {"cea_exe_sha256": sha(DIRECTORY / "FCEA2.exe"),
                "thermo_lib_sha256": sha(DIRECTORY / "thermo.lib"),
                "cases": [make_card("E05b_H2_O2_Ar_M5p5", 5.5, {"H2": 2, "O2": 1, "Ar": 7}),
                          make_card("E06b_CH4_air_M6p0", 6.0, {"CH4": 1, "O2": 2, "N2": 7.52})]}
    (DIRECTORY / "E_overdrive_manifest.json").write_text(
        json.dumps(manifest, indent=2) + "\n", encoding="ascii")


if __name__ == "__main__":
    main()
