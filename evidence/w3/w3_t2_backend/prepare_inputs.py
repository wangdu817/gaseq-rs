import hashlib
import json
from pathlib import Path
import shutil
import sys

import cantera as ct
from scipy.optimize import brentq
import yaml

root = Path.cwd()
inputs = Path(sys.argv[1])
inputs.mkdir(parents=True, exist_ok=True)
for file in [
    *sorted((root / "data/catalogs").glob("*.yaml")),
    root / "evidence/w2/cea_ref/B_cea_reference.json",
    root / "evidence/w1/ref_cards/C_subset_counterexamples.json",
]:
    shutil.copyfile(file, inputs / file.name)

gri = Path(sys.argv[2]).read_bytes()
digest = hashlib.sha256(gri).hexdigest()
assert digest == "06650b1e0ee0012f6903d5328b1bb218cb6007d07f8ebe375d18f24811039345"
(inputs / "gri30.yaml").write_bytes(gri)
doc = yaml.load(gri, Loader=yaml.BaseLoader)
phase = doc["phases"][0]
names = phase["species"]
out = [
    "cantera-version: 3.2.0", "source-sha256: " + digest,
    "phases:", "  - name: gas", "    thermo: ideal-gas",
    "    elements:", *["      - " + e for e in phase["elements"]],
    "    species:", *["      - " + repr(s) for s in names],
    "    state:", "      T: 300.0", "      P: 101325.0", "      X:", "        N2: 1.0", "species:",
]
for species in doc["species"]:
    thermo = species["thermo"]
    out += ["  - name: " + repr(species["name"]), "    composition:"]
    out += [f"      {key}: {value}" for key, value in species["composition"].items()]
    out += ["    thermo:", "      model: NASA7", "      temperature-ranges:"]
    out += ["        - " + val for val in thermo["temperature-ranges"]]
    out += ["      data:"]
    for row in thermo["data"]:
        out += ["        -   - " + row[0]] + ["            - " + val for val in row[1:]]
    out += ["      reference-pressure: 101325.0"]
(inputs / "gri30_thermo.yaml").write_text("\n".join(out) + "\n", encoding="utf-8")

assert ct.__version__ == "3.2.0"
source = (inputs / "nasa22_gas_he.yaml").read_text()
reference = {"cantera_version": ct.__version__, "method": "Python Cantera VCS TP, with scipy Brent roots"}
for fuel, composition in [("H2", {"H2": 2, "O2": 1, "He": 7}), ("CH4", {"CH4": 1, "O2": 2, "He": 7.52})]:
    gas = ct.Solution(yaml=source, transport_model=None)
    gas.TPX = 300, ct.one_atm, composition
    h, u, s, rho = gas.enthalpy_mass, gas.int_energy_mass, gas.entropy_mass, gas.density

    def tp(t, p):
        gas.TPX = t, p, composition
        gas.equilibrate("TP", solver="vcs", rtol=1e-11, max_steps=10000)

    def tv(t, density):
        import math

        def error(log_p):
            tp(t, math.exp(log_p))
            return gas.density / density - 1

        guess = math.log(ct.one_atm * density / rho * t / 300)
        lp = brentq(error, guess - 1.5, guess + 1.5, xtol=1e-13)
        error(lp)

    for pair in ["TP", "HP", "UV", "SP", "SV"]:
        if pair == "TP":
            tp(2000, ct.one_atm)
        else:
            def error(t):
                if pair in ("UV", "SV"):
                    tv(t, rho if pair == "UV" else 2*rho)
                else:
                    tp(t, ct.one_atm if pair == "HP" else 2*ct.one_atm)
                return {
                    "HP": gas.enthalpy_mass - h, "UV": gas.int_energy_mass - u,
                    "SP": gas.entropy_mass - s, "SV": gas.entropy_mass - s,
                }[pair]
            lower = 300
            if pair in ("SP", "SV"):
                lower = 250
            t = brentq(error, lower, 5400, xtol=1e-9)
            error(t)
        reference[f"He-{fuel}-{pair}"] = {
            "T_K": gas.T, "P_Pa": gas.P, "rho_kg_m3": gas.density,
            "X": dict(zip(gas.species_names, gas.X)),
        }
(inputs / "he_reference.json").write_text(json.dumps(reference, indent=2) + "\n", encoding="utf-8")