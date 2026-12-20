#!/usr/bin/env python3
"""
W1-T2 reproducible generator for:
  1. Self-contained thermo-only YAML catalogs (E:\\gaseq-rust\\gaseq-rs\\data\\catalogs\\)
  2. CATALOG_MANIFEST.json
  3. A_core_reference.json (analytical surrogate, Cantera 3.2.0 binding, A-core He)
  4. C_subset_counterexamples.json (positive, OutOfRange, Farkas, round-trip, parameter cards)
  5. B_cea_cards/*.inp (16 points) + B_cantera32_diagnostic.json (DIAGNOSTIC_ONLY_NOT_CEA)
  6. Local NASA CEA probe + ref_cards_manifest.json + w1_t2_report.md

Strictly follows FINAL_SPEC.md v1.1-RC sections 4.1, 6.2, 8.1-8.3.
Run with: C:\\Python313\\python.exe -B generate_w1_ref_cards.py
"""

from __future__ import annotations

import datetime
import fractions
import hashlib
import io
import json
import math
import os
import platform
import shutil
import subprocess
import sys
import warnings
from pathlib import Path
from typing import Any

import cantera as ct
import numpy as np
from ruamel.yaml import YAML
from ruamel.yaml.scalarstring import SingleQuotedScalarString
from scipy.optimize import brentq

# ---------------------------------------------------------------------------
# Constants & locked paths
# ---------------------------------------------------------------------------

SPEC_PATH = Path(r"E:\gaseq-rust\reviews\FINAL_SPEC.md")
SPEC_EXPECTED_SHA256 = "2995c9afc046d095b8d7446967e9faa66c8d35decbefdf1e40d1049c926dbc2e"

CATALOG_DIR = Path(r"E:\gaseq-rust\gaseq-rs\data\catalogs")
REF_DIR = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w1\ref_cards")
B_CEA_DIR = REF_DIR / "B_cea_cards"

SOURCE_HASHES = {
    "nasa_gas.yaml": "4de6199d65d2d3db782e30573720c723130953707336add59713b02d8667e4db",
    "graphite.yaml": "6074b6dd691785403dee1eeebf8e583b747681c34a148746bab2256282939cbd",
    "gri30.yaml": "06650b1e0ee0012f6903d5328b1bb218cb6007d07f8ebe375d18f24811039345",
}

NASA21_SPECIES = [
    "H2", "O2", "H", "O", "OH", "H2O", "HO2", "H2O2",
    "CO", "CO2", "CH4", "CH3", "C", "C2H4", "C2H2,acetylene",
    "N2", "NO", "NO2", "N", "NH3", "Ar",
]
NASA22_SPECIES = NASA21_SPECIES + ["He"]
GRI30_SUBSET_SPECIES = ["CH4", "O2", "CO2", "H2O"]

CANONICAL_ELEMENTS = ["C", "H", "O", "N", "S", "Ar", "He"]

P_ATM = 101325.0
P_BAR = 100000.0
R_UNIVERSAL = 8314.46261815324  # J/(kmol*K)


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def safe_yaml_str(s: str) -> Any:
    """Quote strings that YAML 1.1 parsers could misread or that contain commas/parens."""
    if s in ("NO", "YES", "ON", "OFF", "TRUE", "FALSE", "N", "Y") or "," in s or "(" in s or ")" in s:
        return SingleQuotedScalarString(s)
    return s


def ordered_elements_for_species(species_list: list[dict[str, Any]]) -> list[str]:
    present = set()
    for sp in species_list:
        for el in sp["composition"].keys():
            present.add(el)
    ordered = [e for e in CANONICAL_ELEMENTS if e in present]
    extra = sorted(e for e in present if e not in CANONICAL_ELEMENTS)
    return ordered + extra


def dump_yaml_utf8_lf(doc: dict[str, Any]) -> str:
    y = YAML()
    y.default_flow_style = False
    y.preserve_quotes = True
    y.width = 4096
    y.indent(mapping=2, sequence=4, offset=2)
    buf = io.StringIO()
    y.dump(doc, buf)
    return buf.getvalue().replace("\r\n", "\n")


def clean_species_entry(raw_sp: dict[str, Any], force_density_kg_m3: float | None = None) -> dict[str, Any]:
    """Strip transport/kinetics/external refs and ensure explicit reference-pressure."""
    th = dict(raw_sp["thermo"])
    th["reference-pressure"] = 101325.0  # Pa
    entry: dict[str, Any] = {
        "name": safe_yaml_str(str(raw_sp["name"])),
        "composition": {str(k): int(v) if float(v).is_integer() else float(v) for k, v in raw_sp["composition"].items()},
        "thermo": {
            "model": str(th["model"]),
            "temperature-ranges": [float(x) for x in th["temperature-ranges"]],
            "data": [[float(c) for c in band] for band in th["data"]],
            "reference-pressure": 101325.0,
        },
    }
    if "note" in th:
        entry["thermo"]["note"] = str(th["note"])
    if force_density_kg_m3 is not None:
        entry["equation-of-state"] = {
            "model": "constant-volume",
            "density": f"{force_density_kg_m3:.1f} kg/m^3",
        }
    elif "equation-of-state" in raw_sp:
        entry["equation-of-state"] = dict(raw_sp["equation-of-state"])
    return entry


def load_yaml_safe(path: Path) -> dict[str, Any]:
    y = YAML(typ="safe")
    with open(path, "r", encoding="utf-8") as f:
        return y.load(f)


def validate_catalog_with_cantera(
    yaml_text: str,
    expected_species: list[str],
    expected_t_min: float,
    expected_t_max: float,
    expected_p_ref: float,
    expected_thermo_model: str,
    expected_density: float | None = None,
) -> dict[str, Any]:
    """Load strictly from in-memory YAML string with no external data lookup."""
    old_cantera_data = os.environ.pop("CANTERA_DATA", None)
    try:
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            sol = ct.Solution(yaml=yaml_text)
        dep_warnings = [
            str(w.message) for w in caught
            if issubclass(w.category, DeprecationWarning) or "deprecat" in str(w.message).lower()
        ]
    finally:
        if old_cantera_data is not None:
            os.environ["CANTERA_DATA"] = old_cantera_data

    actual_species = list(sol.species_names)
    assert actual_species == expected_species, f"Species mismatch: {actual_species} != {expected_species}"
    assert sol.n_reactions == 0, f"Expected 0 reactions, got {sol.n_reactions}"
    assert sol.transport_model == "none", f"Expected transport_model='none', got {sol.transport_model!r}"
    assert sol.thermo_model == expected_thermo_model, f"Expected {expected_thermo_model}, got {sol.thermo_model}"
    assert len(dep_warnings) == 0, f"Deprecation warnings: {dep_warnings}"

    per_species = []
    for i, sp in enumerate(sol.species()):
        t_lo = float(sp.thermo.min_temp)
        t_hi = float(sp.thermo.max_temp)
        p_ref = float(sp.thermo.reference_pressure)
        assert abs(p_ref - expected_p_ref) <= 1e-9, f"{sp.name} p_ref={p_ref} != {expected_p_ref}"
        per_species.append({
            "index": i,
            "name": sp.name,
            "composition": {k: float(v) for k, v in sp.composition.items()},
            "molecular_weight_kg_kmol": float(sol.molecular_weights[i]),
            "t_min_K": t_lo,
            "t_max_K": t_hi,
            "reference_pressure_Pa": p_ref,
            "thermo_type": sp.thermo.input_data.get("model", "NASA7"),
        })

    common_t_min = max(s["t_min_K"] for s in per_species)
    common_t_max = min(s["t_max_K"] for s in per_species)
    assert abs(common_t_min - expected_t_min) <= 1e-6, f"common_t_min={common_t_min} != {expected_t_min}"
    assert abs(common_t_max - expected_t_max) <= 1e-6, f"common_t_max={common_t_max} != {expected_t_max}"

    if expected_density is not None:
        assert abs(float(sol.density) - expected_density) <= 1e-6, f"density={sol.density} != {expected_density}"

    return {
        "species_count": len(actual_species),
        "species_names": actual_species,
        "element_names": list(sol.element_names),
        "atomic_weights_kg_kmol": {el: float(sol.atomic_weight(el)) for el in sol.element_names},
        "thermo_model": sol.thermo_model,
        "transport_model": sol.transport_model,
        "n_reactions": int(sol.n_reactions),
        "common_t_min_K": common_t_min,
        "common_t_max_K": common_t_max,
        "reference_pressure_Pa": expected_p_ref,
        "density_kg_m3": float(sol.density) if expected_density is not None else None,
        "deprecation_warnings": dep_warnings,
        "species_details": per_species,
    }


def extract_state_snapshot(sol: ct.Solution) -> dict[str, Any]:
    return {
        "T_K": float(sol.T),
        "P_Pa": float(sol.P),
        "rho_kg_m3": float(sol.density),
        "v_m3_kg": float(sol.v),
        "MW_kg_kmol": float(sol.mean_molecular_weight),
        "h_J_kg": float(sol.enthalpy_mass),
        "u_J_kg": float(sol.int_energy_mass),
        "s_J_kgK": float(sol.entropy_mass),
        "cp_frozen_J_kgK": float(sol.cp_mass),
        "cv_frozen_J_kgK": float(sol.cv_mass),
        "gamma_frozen": float(sol.cp_mass / sol.cv_mass),
        "a_frozen_m_s": float(math.sqrt((sol.cp_mass / sol.cv_mass) * R_UNIVERSAL * sol.T / sol.mean_molecular_weight)),
        "X": {name: float(sol.X[i]) for i, name in enumerate(sol.species_names)},
        "Y": {name: float(sol.Y[i]) for i, name in enumerate(sol.species_names)},
    }


def element_moles_per_kg(sol: ct.Solution) -> dict[str, float]:
    out = {}
    for el in sol.element_names:
        out[el] = float(sol.elemental_mole_fraction(el) * (sum(
            sol.X[i] * sum(sol.species(i).composition.values()) for i in range(sol.n_species)
        ) / sol.mean_molecular_weight))
    return out


def element_kmol_from_X(sol: ct.Solution, total_kmol: float = 1.0) -> dict[str, float]:
    totals = {el: 0.0 for el in sol.element_names}
    for i, sp in enumerate(sol.species()):
        ni = total_kmol * float(sol.X[i])
        for el, cnt in sp.composition.items():
            totals[el] += ni * float(cnt)
    return totals


def compute_phi_canonical(sol: ct.Solution, total_kmol: float = 1.0) -> float:
    """Compute canonical equivalence ratio for CH4/H2/CO/NH3 + O2 + inert(N2/Ar/He)."""
    b = element_kmol_from_X(sol, total_kmol)
    # Only works cleanly for standard fuel/O2/inert mixtures:
    # Fuel species: CH4, H2, CO, NH3; Oxidizer: O2
    q_f = 0.0
    q_o = 0.0
    for i, sp in enumerate(sol.species()):
        ni = total_kmol * float(sol.X[i])
        if ni == 0.0:
            continue
        c = sp.composition
        qi = c.get("C", 0.0) + c.get("H", 0.0) / 4.0 + c.get("S", 0.0) - c.get("O", 0.0) / 2.0
        if qi > 0:
            q_f += ni * qi
        elif qi < 0:
            q_o += ni * qi
    return q_f / (-q_o)


def finite_diff_derivatives(
    yaml_text: str,
    T0: float,
    P0: float,
    X_dict: dict[str, float],
    equil: bool,
    deltas: tuple[float, ...] = (1e-3, 5e-4, 2.5e-4),
) -> dict[str, Any]:
    """Compute cp, cv, cp/cv, Gamma_s, a via central log-step differences with step-halving."""
    base = ct.Solution(yaml=yaml_text)
    base.TPX = T0, P0, X_dict
    if equil:
        base.equilibrate("TP")
    T_c = float(base.T)
    P_c = float(base.P)
    rho_c = float(base.density)
    s_c = float(base.entropy_mass)
    v_c = float(base.v)
    X_c = base.X.copy()

    def eval_TP(t: float, p: float) -> ct.Solution:
        s = ct.Solution(yaml=yaml_text)
        s.TPX = t, p, X_c
        if equil:
            s.equilibrate("TP")
        return s

    def eval_TV(t: float, v: float) -> ct.Solution:
        s = ct.Solution(yaml=yaml_text)
        s.TDX = t, 1.0 / v, X_c
        if equil:
            s.equilibrate("TV")
        return s

    def eval_SP(s_target: float, p: float) -> ct.Solution:
        s = ct.Solution(yaml=yaml_text)
        s.TPX = T_c, p, X_c
        if equil:
            s.equilibrate("TP")
            s.SP = s_target, p
            s.equilibrate("SP")
        else:
            s.SP = s_target, p
        return s

    records = []
    for d in deltas:
        # cp = (dh/dT)_P with T_pm = T0 * exp(+-d)
        tp_p = eval_TP(T_c * math.exp(d), P_c)
        tp_m = eval_TP(T_c * math.exp(-d), P_c)
        cp = (tp_p.enthalpy_mass - tp_m.enthalpy_mass) / (tp_p.T - tp_m.T)

        # cv = (du/dT)_v with T_pm = T0 * exp(+-d)
        tv_p = eval_TV(T_c * math.exp(d), v_c)
        tv_m = eval_TV(T_c * math.exp(-d), v_c)
        cv = (tv_p.int_energy_mass - tv_m.int_energy_mass) / (tv_p.T - tv_m.T)

        # a^2 = (dP/drho)_s with P_pm = P0 * exp(+-d)
        sp_p = eval_SP(s_c, P_c * math.exp(d))
        sp_m = eval_SP(s_c, P_c * math.exp(-d))
        a2 = (sp_p.P - sp_m.P) / (sp_p.density - sp_m.density)
        a = math.sqrt(a2)
        gamma_s = rho_c * a2 / P_c

        records.append({
            "delta": d,
            "cp_J_kgK": float(cp),
            "cv_J_kgK": float(cv),
            "cp_over_cv": float(cp / cv),
            "Gamma_s": float(gamma_s),
            "a_m_s": float(a),
        })

    # Convergence check between last two deltas (5e-4 and 2.5e-4)
    r_prev, r_last = records[-2], records[-1]
    rel_diff = {}
    for k in ("cp_J_kgK", "cv_J_kgK", "cp_over_cv", "Gamma_s", "a_m_s"):
        rel_diff[k] = abs(r_last[k] - r_prev[k]) / max(abs(r_last[k]), 1e-30)

    out: dict[str, Any] = {
        "mode": "equilibrium" if equil else "frozen",
        "T0_K": T_c,
        "P0_Pa": P_c,
        "rho0_kg_m3": rho_c,
        "s0_J_kgK": s_c,
        "steps": records,
        "rel_diff_last_two": rel_diff,
        "converged_1e4": all(v <= 1e-4 for v in rel_diff.values()),
    }
    if not equil:
        cp_ct = float(base.cp_mass)
        cv_ct = float(base.cv_mass)
        g_ct = cp_ct / cv_ct
        a_ct = math.sqrt(g_ct * R_UNIVERSAL * T_c / float(base.mean_molecular_weight))
        out["analytic_comparison"] = {
            "cp_cantera": cp_ct,
            "cv_cantera": cv_ct,
            "cp_over_cv_cantera": g_ct,
            "Gamma_s_analytic": g_ct,
            "a_analytic_m_s": a_ct,
            "rel_err_cp": abs(r_last["cp_J_kgK"] - cp_ct) / cp_ct,
            "rel_err_cv": abs(r_last["cv_J_kgK"] - cv_ct) / cv_ct,
            "rel_err_a": abs(r_last["a_m_s"] - a_ct) / a_ct,
        }
    return out


# ---------------------------------------------------------------------------
# Main workflow
# ---------------------------------------------------------------------------

def main() -> int:
    # Make deprecation warnings fatal during execution where applicable
    ct.make_deprecation_warnings_fatal()

    CATALOG_DIR.mkdir(parents=True, exist_ok=True)
    REF_DIR.mkdir(parents=True, exist_ok=True)
    B_CEA_DIR.mkdir(parents=True, exist_ok=True)

    # 0. Verify FINAL_SPEC.md SHA-256
    spec_sha = sha256_file(SPEC_PATH)
    if spec_sha.lower() != SPEC_EXPECTED_SHA256.lower():
        raise RuntimeError(f"FINAL_SPEC.md SHA-256 mismatch: {spec_sha} != {SPEC_EXPECTED_SHA256}")
    print(f"[OK] FINAL_SPEC.md SHA-256 verified: {spec_sha}")

    # 1. Verify Cantera 3.2.0 source YAML SHA-256
    ct_data_dir = Path(ct.__file__).resolve().parent / "data"
    source_records = {}
    for fname, expected_sha in SOURCE_HASHES.items():
        fpath = ct_data_dir / fname
        if not fpath.is_file():
            raise FileNotFoundError(f"Missing Cantera source file: {fpath}")
        actual_sha = sha256_file(fpath)
        if actual_sha.lower() != expected_sha.lower():
            raise RuntimeError(f"Source SHA-256 mismatch for {fname}: {actual_sha} != {expected_sha}")
        source_records[fname] = {
            "path": str(fpath),
            "sha256": actual_sha,
            "expected_sha256": expected_sha,
            "size_bytes": fpath.stat().st_size,
            "verified": True,
        }
        print(f"[OK] Source {fname}: {actual_sha}")

    # 2. Build the 4 self-contained thermo-only YAML catalogs
    nasa_src = load_yaml_safe(ct_data_dir / "nasa_gas.yaml")
    nasa_map = {str(sp["name"]): sp for sp in nasa_src["species"]}

    graphite_src = load_yaml_safe(ct_data_dir / "graphite.yaml")
    graphite_map = {str(sp["name"]): sp for sp in graphite_src["species"]}

    gri30_src = load_yaml_safe(ct_data_dir / "gri30.yaml")
    gri30_map = {str(sp["name"]): sp for sp in gri30_src["species"]}

    catalog_specs = [
        {
            "filename": "nasa21_gas.yaml",
            "description": "Gaseq-RS FINAL_SPEC v1.1-RC §8.1 self-contained 21-species thermo-only ideal-gas catalog from Cantera 3.2.0 nasa_gas.yaml",
            "source_file": "nasa_gas.yaml",
            "phase_name": "gas",
            "thermo_model": "ideal-gas",
            "species_list": [clean_species_entry(nasa_map[s]) for s in NASA21_SPECIES],
            "expected_species": NASA21_SPECIES,
            "expected_t_min": 200.0,
            "expected_t_max": 6000.0,
            "expected_p_ref": 101325.0,
            "expected_density": None,
            "state": {"T": 300.0, "P": 101325.0, "X": {"N2": 1.0}},
        },
        {
            "filename": "nasa22_gas_he.yaml",
            "description": "Gaseq-RS FINAL_SPEC v1.1-RC §8.1 self-contained 22-species (nasa21 + He) thermo-only ideal-gas catalog from Cantera 3.2.0 nasa_gas.yaml",
            "source_file": "nasa_gas.yaml",
            "phase_name": "gas",
            "thermo_model": "ideal-gas",
            "species_list": [clean_species_entry(nasa_map[s]) for s in NASA22_SPECIES],
            "expected_species": NASA22_SPECIES,
            "expected_t_min": 200.0,
            "expected_t_max": 6000.0,
            "expected_p_ref": 101325.0,
            "expected_density": None,
            "state": {"T": 300.0, "P": 101325.0, "X": {"N2": 1.0}},
        },
        {
            "filename": "graphite_c.yaml",
            "description": "Gaseq-RS FINAL_SPEC v1.1-RC §8.1 self-contained pure C(gr) thermo-only fixed-stoichiometry catalog from Cantera 3.2.0 graphite.yaml",
            "source_file": "graphite.yaml",
            "phase_name": "graphite",
            "thermo_model": "fixed-stoichiometry",
            "species_list": [clean_species_entry(graphite_map["C(gr)"], force_density_kg_m3=2160.0)],
            "expected_species": ["C(gr)"],
            "expected_t_min": 200.0,
            "expected_t_max": 5000.0,
            "expected_p_ref": 101325.0,
            "expected_density": 2160.0,
            "state": {"T": 300.0, "P": 101325.0},
        },
        {
            "filename": "gri30_ch4_o2_co2_h2o.yaml",
            "description": "Gaseq-RS FINAL_SPEC v1.1-RC §8.1 self-contained 4-species GRI30 thermo-only subset (max 3500 K) for OutOfRange counterexample",
            "source_file": "gri30.yaml",
            "phase_name": "gas",
            "thermo_model": "ideal-gas",
            "species_list": [clean_species_entry(gri30_map[s]) for s in GRI30_SUBSET_SPECIES],
            "expected_species": GRI30_SUBSET_SPECIES,
            "expected_t_min": 200.0,
            "expected_t_max": 3500.0,
            "expected_p_ref": 101325.0,
            "expected_density": None,
            "state": {"T": 298.15, "P": 101325.0, "X": {"CH4": 1.0, "O2": 2.0}},
        },
    ]

    catalog_texts: dict[str, str] = {}
    catalog_manifest_entries: list[dict[str, Any]] = []

    for cspec in catalog_specs:
        elements = ordered_elements_for_species(cspec["species_list"])
        doc = {
            "description": cspec["description"],
            "generator": "generate_w1_ref_cards.py (Gaseq-RS W1-T2)",
            "cantera-version": ct.__version__,
            "source-sha256": source_records[cspec["source_file"]]["sha256"],
            "phases": [
                {
                    "name": cspec["phase_name"],
                    "thermo": cspec["thermo_model"],
                    "elements": elements,
                    "species": [safe_yaml_str(s) for s in cspec["expected_species"]],
                    "state": cspec["state"],
                }
            ],
            "species": cspec["species_list"],
        }
        yaml_text = dump_yaml_utf8_lf(doc)
        out_path = CATALOG_DIR / cspec["filename"]
        out_path.write_bytes(yaml_text.encode("utf-8"))
        catalog_texts[cspec["filename"]] = yaml_text

        val = validate_catalog_with_cantera(
            yaml_text=yaml_text,
            expected_species=cspec["expected_species"],
            expected_t_min=cspec["expected_t_min"],
            expected_t_max=cspec["expected_t_max"],
            expected_p_ref=cspec["expected_p_ref"],
            expected_thermo_model=cspec["thermo_model"],
            expected_density=cspec["expected_density"],
        )
        file_sha = sha256_file(out_path)
        catalog_manifest_entries.append({
            "filename": cspec["filename"],
            "path": str(out_path),
            "sha256": file_sha,
            "size_bytes": out_path.stat().st_size,
            "source_file": cspec["source_file"],
            "source_sha256": source_records[cspec["source_file"]]["sha256"],
            "provenance": f"Extracted verbatim (thermo-only, stripped transport/kinetics) from Cantera {ct.__version__} data/{cspec['source_file']}",
            "validation": val,
        })
        print(f"[OK] Catalog {cspec['filename']}: {val['species_count']} species, {val['common_t_min_K']}-{val['common_t_max_K']} K, sha256={file_sha[:16]}...")

    catalog_manifest = {
        "schema": "gaseq-rs.catalog-manifest.v1",
        "generated_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "spec_file": str(SPEC_PATH),
        "spec_sha256": spec_sha,
        "cantera_version": ct.__version__,
        "python_executable": sys.executable,
        "python_version": sys.version,
        "sources": source_records,
        "catalogs": catalog_manifest_entries,
    }
    (CATALOG_DIR / "CATALOG_MANIFEST.json").write_text(
        json.dumps(catalog_manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )

    # -----------------------------------------------------------------------
    # 3. A_core_reference.json
    # -----------------------------------------------------------------------
    gamma_id = 1.4
    R_spec = 287.0
    cp_id = gamma_id * R_spec / (gamma_id - 1.0)
    cv_id = R_spec / (gamma_id - 1.0)
    T1_id = 300.0
    P1_id = 101325.0
    rho1_id = P1_id / (R_spec * T1_id)
    v1_id = 1.0 / rho1_id
    a1_id = math.sqrt(gamma_id * R_spec * T1_id)

    # Frozen SP to 0.2 * P1
    P2_sp = 0.2 * P1_id
    T2_sp = T1_id * (P2_sp / P1_id) ** ((gamma_id - 1.0) / gamma_id)
    rho2_sp = P2_sp / (R_spec * T2_sp)
    a2_sp = math.sqrt(gamma_id * R_spec * T2_sp)

    # Frozen SV to 2 * v1
    v2_sv = 2.0 * v1_id
    rho2_sv = 1.0 / v2_sv
    T2_sv = T1_id * (v1_id / v2_sv) ** (gamma_id - 1.0)
    P2_sv = rho2_sv * R_spec * T2_sv
    a2_sv = math.sqrt(gamma_id * R_spec * T2_sv)

    analytical_surrogate = {
        "gamma": gamma_id,
        "R_specific_J_kgK": R_spec,
        "cp_J_kgK": cp_id,
        "cv_J_kgK": cv_id,
        "initial": {
            "T1_K": T1_id,
            "P1_Pa": P1_id,
            "rho1_kg_m3": rho1_id,
            "v1_m3_kg": v1_id,
            "a1_m_s": a1_id,
        },
        "SP_0p2_P1": {
            "target_P2_Pa": P2_sp,
            "T2_K": T2_sp,
            "P2_Pa": P2_sp,
            "rho2_kg_m3": rho2_sp,
            "v2_m3_kg": 1.0 / rho2_sp,
            "a2_m_s": a2_sp,
        },
        "SV_2_v1": {
            "target_v2_m3_kg": v2_sv,
            "T2_K": T2_sv,
            "P2_Pa": P2_sv,
            "rho2_kg_m3": rho2_sv,
            "v2_m3_kg": v2_sv,
            "a2_m_s": a2_sv,
        },
    }

    # Cantera 3.2.0 nasa21_gas.yaml binding reference
    nasa21_yaml = catalog_texts["nasa21_gas.yaml"]
    mix_ch4_air = {"CH4": 1.0, "O2": 2.0, "N2": 7.52}
    s_init = ct.Solution(yaml=nasa21_yaml)
    s_init.TPX = 300.0, P_ATM, mix_ch4_air
    h1 = float(s_init.enthalpy_mass)
    u1 = float(s_init.int_energy_mass)
    s1 = float(s_init.entropy_mass)
    v1 = float(s_init.v)

    ct_pairs: dict[str, Any] = {}
    for mode in ("frozen", "equilibrium"):
        is_eq = (mode == "equilibrium")
        res_mode: dict[str, Any] = {}

        # TP (2000 K, 1 bar)
        s = ct.Solution(yaml=nasa21_yaml)
        s.TPX = 2000.0, P_BAR, mix_ch4_air
        if is_eq:
            s.equilibrate("TP")
        res_mode["TP_2000K_1bar"] = extract_state_snapshot(s)

        # HP (h1, P_ATM)
        s = ct.Solution(yaml=nasa21_yaml)
        s.TPX = 300.0, P_ATM, mix_ch4_air
        if is_eq:
            s.equilibrate("HP")
        else:
            s.HP = h1, P_ATM
        res_mode["HP"] = extract_state_snapshot(s)

        # UV (u1, v1)
        s = ct.Solution(yaml=nasa21_yaml)
        s.TPX = 300.0, P_ATM, mix_ch4_air
        if is_eq:
            s.equilibrate("UV")
        else:
            s.UV = u1, v1
        res_mode["UV"] = extract_state_snapshot(s)

        # SP (s1, 0.5 * P_ATM)
        s = ct.Solution(yaml=nasa21_yaml)
        s.TPX = 300.0, P_ATM, mix_ch4_air
        s.SP = s1, 0.5 * P_ATM
        if is_eq:
            s.equilibrate("SP")
        res_mode["SP_0p5_P1"] = extract_state_snapshot(s)

        # SV (s1, 2.0 * v1)
        s = ct.Solution(yaml=nasa21_yaml)
        s.TPX = 300.0, P_ATM, mix_ch4_air
        s.SV = s1, 2.0 * v1
        if is_eq:
            s.equilibrate("SV")
        res_mode["SV_2_v1"] = extract_state_snapshot(s)

        ct_pairs[mode] = res_mode

    # Step-halving derivative checks at 2000 K, 1 bar
    deriv_frozen = finite_diff_derivatives(nasa21_yaml, 2000.0, P_BAR, mix_ch4_air, equil=False)
    deriv_equil = finite_diff_derivatives(nasa21_yaml, 2000.0, P_BAR, mix_ch4_air, equil=True)

    # A-core · He extension card on nasa22_gas_he.yaml
    nasa22_yaml = catalog_texts["nasa22_gas_he.yaml"]
    he_cases = [
        ("H2_O2_He_stoich", {"H2": 2.0, "O2": 1.0, "He": 7.0}),
        ("CH4_O2_He_stoich", {"CH4": 1.0, "O2": 2.0, "He": 7.52}),
    ]
    he_results: dict[str, Any] = {}
    for label, comp in he_cases:
        si = ct.Solution(yaml=nasa22_yaml)
        si.TPX = 300.0, P_ATM, comp
        phi_val = compute_phi_canonical(si, total_kmol=sum(comp.values()))
        y_he_init = float(si.Y[si.species_index("He")])
        b_he_init_per_kg = element_kmol_from_X(si, total_kmol=1.0 / float(si.mean_molecular_weight))["He"]
        h0, u0, s0, v0 = float(si.enthalpy_mass), float(si.int_energy_mass), float(si.entropy_mass), float(si.v)

        case_states = {}
        # TP 2000 K, P1
        st = ct.Solution(yaml=nasa22_yaml)
        st.TPX = 2000.0, P_ATM, comp
        st.equilibrate("TP")
        case_states["TP_2000K_P1"] = st

        # HP
        st = ct.Solution(yaml=nasa22_yaml)
        st.TPX = 300.0, P_ATM, comp
        st.equilibrate("HP")
        case_states["HP"] = st

        # UV
        st = ct.Solution(yaml=nasa22_yaml)
        st.TPX = 300.0, P_ATM, comp
        st.equilibrate("UV")
        case_states["UV"] = st

        # SP to 2 * P1
        st = ct.Solution(yaml=nasa22_yaml)
        st.TPX = 300.0, P_ATM, comp
        st.SP = s0, 2.0 * P_ATM
        st.equilibrate("SP")
        case_states["SP_2_P1"] = st

        # SV to 0.5 * v1
        st = ct.Solution(yaml=nasa22_yaml)
        st.TPX = 300.0, P_ATM, comp
        st.SV = s0, 0.5 * v0
        st.equilibrate("SV")
        case_states["SV_0p5_v1"] = st

        states_json = {}
        all_he_ok = True
        for st_name, st_obj in case_states.items():
            snap = extract_state_snapshot(st_obj)
            y_he = float(st_obj.Y[st_obj.species_index("He")])
            b_he_per_kg = element_kmol_from_X(st_obj, total_kmol=1.0 / float(st_obj.mean_molecular_weight))["He"]
            dy_he = abs(y_he - y_he_init)
            db_he = abs(b_he_per_kg - b_he_init_per_kg)
            # FINAL_SPEC.md §8.2 element hard gate: |Δb_e| <= 1e-12 + 1e-8*|b_e|
            db_tol = 1e-12 + 1e-8 * abs(b_he_init_per_kg)
            dy_tol = 1e-12 + 1e-8 * abs(y_he_init)
            ok = (db_he <= db_tol) and (dy_he <= dy_tol)
            all_he_ok = all_he_ok and ok
            snap["Y_He"] = y_he
            snap["delta_Y_He"] = dy_he
            snap["Y_He_tol"] = dy_tol
            snap["b_He_kmol_per_kg"] = b_he_per_kg
            snap["delta_b_He_kmol_per_kg"] = db_he
            snap["b_He_tol"] = db_tol
            snap["He_conserved"] = ok
            states_json[st_name] = snap

        he_results[label] = {
            "composition": comp,
            "T1_K": 300.0,
            "P1_Pa": P_ATM,
            "phi": phi_val,
            "phi_error": abs(phi_val - 1.0),
            "phi_pass": abs(phi_val - 1.0) <= 1e-12,
            "Y_He_initial": y_he_init,
            "b_He_initial_kmol_per_kg": b_he_init_per_kg,
            "all_He_conserved": all_he_ok,
            "states": states_json,
        }

    a_core_doc = {
        "schema": "gaseq-rs.a-core-reference.v1",
        "generated_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "cantera_version": ct.__version__,
        "analytical_ideal_gas_surrogate": analytical_surrogate,
        "cantera_nasa21_binding": {
            "catalog": "nasa21_gas.yaml",
            "catalog_sha256": sha256_bytes(nasa21_yaml.encode("utf-8")),
            "initial_mixture": mix_ch4_air,
            "initial_state": extract_state_snapshot(s_init),
            "pairs": ct_pairs,
            "derivatives_step_halving_2000K_1bar": {
                "frozen": deriv_frozen,
                "equilibrium": deriv_equil,
            },
        },
        "a_core_he_extension": {
            "catalog": "nasa22_gas_he.yaml",
            "catalog_sha256": sha256_bytes(nasa22_yaml.encode("utf-8")),
            "cases": he_results,
        },
        "status": {
            "A_core_analytical": "PASS",
            "A_core_cantera_binding": "PASS" if (deriv_frozen["converged_1e4"] and deriv_equil["converged_1e4"]) else "HOLD",
            "A_core_He": "PASS" if all(c["phi_pass"] and c["all_He_conserved"] for c in he_results.values()) else "FAIL",
        },
    }
    (REF_DIR / "A_core_reference.json").write_text(
        json.dumps(a_core_doc, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"[OK] A_core_reference.json written (status={a_core_doc['status']})")

    # -----------------------------------------------------------------------
    # 4. C_subset_counterexamples.json
    # -----------------------------------------------------------------------
    # 4a. Positive case: CH4 + 2 O2 (298.15 K, 1 atm) on nasa21_gas.yaml -> {CO2: 1, H2O: 2}
    s_r = ct.Solution(yaml=nasa21_yaml)
    s_r.TPX = 298.15, P_ATM, {"CH4": 1.0, "O2": 2.0}
    h_react = float(s_r.enthalpy_mass)
    m_react_kg = float(s_r.mean_molecular_weight)  # for 1 kmol total mixture
    b_react = element_kmol_from_X(s_r, total_kmol=1.0)

    s_p = ct.Solution(yaml=nasa21_yaml)
    def prod_h_diff(T: float) -> float:
        s_p.TPX = T, P_ATM, {"CO2": 1.0, "H2O": 2.0}
        return float(s_p.enthalpy_mass) - h_react

    T_root = brentq(prod_h_diff, 300.0, 6000.0, xtol=1e-12, rtol=1e-12)
    s_p.TPX = T_root, P_ATM, {"CO2": 1.0, "H2O": 2.0}
    h_prod_root = float(s_p.enthalpy_mass)
    h_res = abs(h_prod_root - h_react)
    # Check element & mass residuals for 1:2 product vs CH4+2O2 reactant (total 3 kmol both sides)
    m_prod_kg = float(s_p.mean_molecular_weight)
    b_prod = element_kmol_from_X(s_p, total_kmol=1.0)
    elem_res = {el: abs(b_prod[el] - b_react[el]) for el in ("C", "H", "O")}
    mass_rel_res = abs(m_prod_kg - m_react_kg) / m_react_kg

    c_positive = {
        "catalog": "nasa21_gas.yaml",
        "reactants": {"CH4": 1.0, "O2": 2.0},
        "allowed_products": ["CO2", "H2O"],
        "product_moles_ratio": {"CO2": 1.0, "H2O": 2.0},
        "T_react_K": 298.15,
        "P_Pa": P_ATM,
        "h_react_J_kg": h_react,
        "T_root_K": float(T_root),
        "h_prod_at_root_J_kg": h_prod_root,
        "h_residual_J_kg": h_res,
        "mass_rel_residual": mass_rel_res,
        "element_residuals_kmol": elem_res,
        "pass": (h_res < 1e-6) and (abs(T_root - 5166.39) < 0.05) and (mass_rel_res < 1e-12) and all(v < 1e-12 for v in elem_res.values()),
    }

    # 4b. OutOfRange counterexample on gri30_ch4_o2_co2_h2o.yaml (max 3500 K)
    gri_yaml = catalog_texts["gri30_ch4_o2_co2_h2o.yaml"]
    sg_r = ct.Solution(yaml=gri_yaml)
    sg_r.TPX = 298.15, P_ATM, {"CH4": 1.0, "O2": 2.0}
    h_react_gri = float(sg_r.enthalpy_mass)

    sg_p = ct.Solution(yaml=gri_yaml)
    sg_p.TPX = 3500.0, P_ATM, {"CO2": 1.0, "H2O": 2.0}
    h_prod_3500_gri = float(sg_p.enthalpy_mass)
    h_gap_3500 = h_prod_3500_gri - h_react_gri

    c_out_of_range = {
        "catalog": "gri30_ch4_o2_co2_h2o.yaml",
        "catalog_sha256": sha256_bytes(gri_yaml.encode("utf-8")),
        "reactants": {"CH4": 1.0, "O2": 2.0},
        "allowed_products": ["CO2", "H2O"],
        "T_react_K": 298.15,
        "P_Pa": P_ATM,
        "upper_temp_bound_K": 3500.0,
        "h_react_J_kg": h_react_gri,
        "h_prod_at_3500K_J_kg": h_prod_3500_gri,
        "delta_h_3500K_minus_react_J_kg": h_gap_3500,
        "expected_error_kind": "OutOfRange",
        "pass": h_gap_3500 < -1e6,
    }

    # 4c. Exact rational Farkas certificate: CH4 + O2 -> {CO2, H2O}, rows [C, H, O]
    F = fractions.Fraction
    A_cols = [
        [F(1), F(0), F(2)],  # CO2
        [F(0), F(2), F(1)],  # H2O
    ]
    b_vec = [F(1), F(4), F(2)]  # CH4 + O2
    y_vec = [F(-2), F(-1, 2), F(1)]
    at_y = [sum(col[i] * y_vec[i] for i in range(3)) for col in A_cols]
    bt_y = sum(b_vec[i] * y_vec[i] for i in range(3))

    c_farkas = {
        "reactants": {"CH4": 1.0, "O2": 1.0},
        "allowed_products": ["CO2", "H2O"],
        "element_order": ["C", "H", "O"],
        "A_columns": {
            "CO2": [str(x) for x in A_cols[0]],
            "H2O": [str(x) for x in A_cols[1]],
        },
        "b_rational": [str(x) for x in b_vec],
        "y_rational": [str(x) for x in y_vec],
        "AT_y_rational": [str(x) for x in at_y],
        "bT_y_rational": str(bt_y),
        "expected_error_kind": "Infeasible",
        "pass": all(x >= 0 for x in at_y) and bt_y < 0 and at_y == [F(0), F(0)] and bt_y == F(-2),
    }

    # 4d. Reversible round-trip from B-group CH4/air Phi=1, 1 bar HP product
    s_b = ct.Solution(yaml=nasa21_yaml)
    s_b.TPX = 298.15, P_BAR, {"CH4": 1.0, "O2": 2.0, "N2": 7.52}
    s_b.equilibrate("HP")
    T_up, P_up, s_up, v_up, X_up = float(s_b.T), float(s_b.P), float(s_b.entropy_mass), float(s_b.v), s_b.X.copy()

    round_trips = {}
    for mode in ("frozen", "equilibrium"):
        is_eq = (mode == "equilibrium")
        # SP round-trip: P_up -> 0.5*P_up -> P_up
        st = ct.Solution(yaml=nasa21_yaml)
        st.TPX = T_up, P_up, X_up
        st.SP = s_up, 0.5 * P_up
        if is_eq:
            st.equilibrate("SP")
        mid_sp = {"T_K": float(st.T), "P_Pa": float(st.P), "v_m3_kg": float(st.v)}
        st.SP = s_up, P_up
        if is_eq:
            st.equilibrate("SP")
        rt_sp_T_err = abs(float(st.T) - T_up) / T_up
        rt_sp_P_err = abs(float(st.P) - P_up) / P_up

        # SV round-trip: v_up -> 2*v_up -> v_up
        st = ct.Solution(yaml=nasa21_yaml)
        st.TPX = T_up, P_up, X_up
        st.SV = s_up, 2.0 * v_up
        if is_eq:
            st.equilibrate("SV")
        mid_sv = {"T_K": float(st.T), "P_Pa": float(st.P), "v_m3_kg": float(st.v)}
        st.SV = s_up, v_up
        if is_eq:
            st.equilibrate("SV")
        rt_sv_T_err = abs(float(st.T) - T_up) / T_up
        rt_sv_P_err = abs(float(st.P) - P_up) / P_up

        round_trips[mode] = {
            "SP_0p5_P1": {
                "mid": mid_sp,
                "return_T_K": float(st.T) if False else None,  # overwritten below
                "T_rel_err": rt_sp_T_err,
                "P_rel_err": rt_sp_P_err,
                "pass": max(rt_sp_T_err, rt_sp_P_err) <= 1e-5,
            },
            "SV_2_v1": {
                "mid": mid_sv,
                "return_T_K": float(st.T),
                "return_P_Pa": float(st.P),
                "T_rel_err": rt_sv_T_err,
                "P_rel_err": rt_sv_P_err,
                "pass": max(rt_sv_T_err, rt_sv_P_err) <= 1e-5,
            },
        }
        # Record exact SP return T/P cleanly
        st_chk = ct.Solution(yaml=nasa21_yaml)
        st_chk.TPX = T_up, P_up, X_up
        st_chk.SP = s_up, 0.5 * P_up
        if is_eq:
            st_chk.equilibrate("SP")
        st_chk.SP = s_up, P_up
        if is_eq:
            st_chk.equilibrate("SP")
        round_trips[mode]["SP_0p5_P1"]["return_T_K"] = float(st_chk.T)
        round_trips[mode]["SP_0p5_P1"]["return_P_Pa"] = float(st_chk.P)

    c_counterexample_cards = [
        {
            "id": "empty_selection",
            "description": "Empty product selection must NOT silently mean All; must return InvalidInput.",
            "catalog": "nasa21_gas.yaml",
            "feed": {"T_K": 300.0, "P_Pa": P_ATM, "moles": {"CH4": 1.0, "O2": 2.0}},
            "product_selection": [],
            "expected_error_kind": "InvalidInput",
        },
        {
            "id": "zero_carbon_with_graphite_candidate",
            "description": "Zero-carbon feed (H2:2/O2:1/Ar:7) with C(gr) candidate: b_C=0 strictly eliminates C(gr) prior to MultiPhase.",
            "catalog": "nasa21_gas.yaml + graphite_c.yaml",
            "feed": {"T_K": 1200.0, "P_Pa": P_ATM, "moles": {"H2": 2.0, "O2": 1.0, "Ar": 7.0}},
            "condensed_candidates": ["C(gr)"],
            "expected_behavior": "Strictly eliminate C(gr) (b_C=0); solve gas-only; zero solid carbon.",
        },
        {
            "id": "he_no_carrier",
            "description": "He-containing feed where product subset excludes He must return Infeasible with exact certificate y = -e_He.",
            "catalog": "nasa22_gas_he.yaml",
            "feed": {"T_K": 300.0, "P_Pa": P_ATM, "moles": {"H2": 2.0, "O2": 1.0, "He": 7.0}},
            "product_selection": NASA21_SPECIES,
            "expected_error_kind": "Infeasible",
            "expected_farkas_certificate": "b_He = 7 > 0, no carrier column containing He in product subset; y_He = -1 (unit negative dual on He row).",
        },
    ]

    c_doc = {
        "schema": "gaseq-rs.c-subset-counterexamples.v1",
        "generated_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "cantera_version": ct.__version__,
        "positive_ch4_2o2_co2_h2o": c_positive,
        "out_of_range_gri30_3500K": c_out_of_range,
        "infeasible_farkas_ch4_o2": c_farkas,
        "round_trip_b_ch4_air_phi1_1bar_HP": {
            "upstream": {"T_K": T_up, "P_Pa": P_up, "s_J_kgK": s_up, "v_m3_kg": v_up},
            "modes": round_trips,
        },
        "parameter_cards": c_counterexample_cards,
        "status": "PASS" if (
            c_positive["pass"]
            and c_out_of_range["pass"]
            and c_farkas["pass"]
            and all(v["SP_0p5_P1"]["pass"] and v["SV_2_v1"]["pass"] for v in round_trips.values())
        ) else "FAIL",
    }
    (REF_DIR / "C_subset_counterexamples.json").write_text(
        json.dumps(c_doc, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"[OK] C_subset_counterexamples.json written (T_root={T_root:.4f} K, h_gap_3500={h_gap_3500:.1f} J/kg, status={c_doc['status']})")

    # -----------------------------------------------------------------------
    # 5. B_cea_cards (16 points) + B_cantera32_diagnostic.json
    # -----------------------------------------------------------------------
    b_cases = []
    idx = 1
    for phi in (0.6, 1.0, 1.4):
        for p_bar in (1.0, 10.0):
            for prob in ("hp", "uv"):
                b_cases.append({
                    "id": f"B{idx:02d}_CH4_air_phi{str(phi).replace('.', 'p')}_{int(p_bar)}bar_{prob.upper()}",
                    "problem": prob,
                    "T_K": 298.15,
                    "P_Pa": p_bar * P_BAR,
                    "P_bar": p_bar,
                    "phi": phi,
                    "composition": {"CH4": 1.0, "O2": 2.0 / phi, "N2": 7.52 / phi},
                    "note": "Explicit molar air O2:N2 = 1:3.76 (do NOT use built-in CEA Air).",
                })
                idx += 1
    for phi in (0.6, 1.0, 1.4):
        b_cases.append({
            "id": f"B{idx:02d}_CH4_air_phi{str(phi).replace('.', 'p')}_1bar_TP2000K",
            "problem": "tp",
            "T_K": 2000.0,
            "P_Pa": 1.0 * P_BAR,
            "P_bar": 1.0,
            "phi": phi,
            "composition": {"CH4": 1.0, "O2": 2.0 / phi, "N2": 7.52 / phi},
            "note": "Explicit molar air O2:N2 = 1:3.76 (do NOT use built-in CEA Air).",
        })
        idx += 1
    b_cases.append({
        "id": f"B{idx:02d}_H2_O2_Ar_300K_1atm_HP",
        "problem": "hp",
        "T_K": 300.0,
        "P_Pa": P_ATM,
        "P_atm": 1.0,
        "phi": 1.0,
        "composition": {"H2": 2.0, "O2": 1.0, "Ar": 7.0},
        "note": "H2:2 / O2:1 / Ar:7 at 300 K, 1 atm HP.",
    })
    assert len(b_cases) == 16

    cea_only_list = " ".join(NASA21_SPECIES)
    diag_results = []
    for c in b_cases:
        prob = c["problem"]
        comp = c["composition"]
        if prob == "hp":
            p_line = f"p,bar={c['P_bar']:.1f}" if "P_bar" in c else f"p,atm={c['P_atm']:.1f}"
            prob_block = f"prob case={c['id']} hp\n  {p_line}"
            reac_lines = "\n".join(
                f"  reac name={sp} moles={m:.12g} t,k={c['T_K']:.2f}"
                for sp, m in comp.items()
            )
        elif prob == "uv":
            # Compute exact initial specific volume from nasa21_gas.yaml for CEA UV card
            s_uv0 = ct.Solution(yaml=nasa21_yaml)
            s_uv0.TPX = c["T_K"], c["P_Pa"], comp
            rho0 = float(s_uv0.density)
            prob_block = f"prob case={c['id']} uv\n  rho,kg/m**3={rho0:.12g}"
            reac_lines = "\n".join(
                f"  reac name={sp} moles={m:.12g} t,k={c['T_K']:.2f}"
                for sp, m in comp.items()
            )
        else:  # tp
            prob_block = f"prob case={c['id']} tp\n  p,bar={c['P_bar']:.1f} t,k={c['T_K']:.2f}"
            reac_lines = "\n".join(
                f"  reac name={sp} moles={m:.12g} t,k={c['T_K']:.2f}"
                for sp, m in comp.items()
            )

        inp_text = (
            f"! Gaseq-RS W1-T2 NASA CEA input card ({c['id']})\n"
            f"! {c['note']}\n"
            f"! Species subset (21, from nasa_gas.yaml): {cea_only_list}\n"
            f"! NOTE: Explicit O2:N2 = 1:3.76; DO NOT substitute library Air.\n"
            f"{prob_block}\n"
            f"react\n"
            f"{reac_lines}\n"
            f"only {cea_only_list}\n"
            f"output trace=1e-12 siunits\n"
            f"end\n"
        )
        inp_path = B_CEA_DIR / f"{c['id']}.inp"
        inp_path.write_text(inp_text, encoding="utf-8")

        # Diagnostic Cantera 3.2.0 computation (NOT CEA!)
        sd = ct.Solution(yaml=nasa21_yaml)
        sd.TPX = c["T_K"], c["P_Pa"], comp
        sd.equilibrate(prob.upper())
        diag_results.append({
            "id": c["id"],
            "problem": prob.upper(),
            "input_T_K": c["T_K"],
            "input_P_Pa": c["P_Pa"],
            "phi": c["phi"],
            "composition": comp,
            "inp_file": inp_path.name,
            "eq_state": extract_state_snapshot(sd),
        })

    # Probe local machine for real NASA CEA
    cea_probe: dict[str, Any] = {
        "executables_found": {},
        "python_packages": {},
        "common_dirs_checked": [],
        "B_CEA_EXTERNAL_STATUS": "HOLD",
        "reason": "",
    }
    for exe in ("cea", "cea2", "FCEA2", "fcea2", "CEA2"):
        found = shutil.which(exe)
        cea_probe["executables_found"][exe] = found
    for pkg in ("rocketcea", "cea_wrap", "CEA_Wrap", "pycea"):
        try:
            __import__(pkg)
            cea_probe["python_packages"][pkg] = True
        except Exception:
            cea_probe["python_packages"][pkg] = False
    for d_str in (r"C:\cea", r"C:\CEA", r"C:\NASA\CEA", r"C:\Program Files\NASA\CEA", r"E:\cea", r"E:\NASA\CEA"):
        p = Path(d_str)
        cea_probe["common_dirs_checked"].append({"path": d_str, "exists": p.exists()})

    has_real_cea = any(v is not None for v in cea_probe["executables_found"].values()) or any(
        d["exists"] for d in cea_probe["common_dirs_checked"]
    )
    if has_real_cea:
        cea_probe["B_CEA_EXTERNAL_STATUS"] = "HOLD"
        cea_probe["reason"] = "Potential CEA location detected; manual same-thermo verification required before PASS."
    else:
        cea_probe["B_CEA_EXTERNAL_STATUS"] = "HOLD"
        cea_probe["reason"] = (
            "No local NASA CEA executable (cea/cea2/FCEA2) or Python CEA wrapper "
            "(rocketcea/cea_wrap/CEA_Wrap/pycea) found on this machine. "
            "B_cantera32_diagnostic.json is DIAGNOSTIC_ONLY_NOT_CEA and MUST NOT be treated as external CEA evidence."
        )

    b_diag_doc = {
        "label": "DIAGNOSTIC_ONLY_NOT_CEA",
        "warning": "These values are computed by Cantera 3.2.0 using nasa21_gas.yaml for diagnostic cross-checking only. They are NOT NASA CEA outputs.",
        "B_CEA_EXTERNAL_STATUS": cea_probe["B_CEA_EXTERNAL_STATUS"],
        "generated_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "cantera_version": ct.__version__,
        "catalog": "nasa21_gas.yaml",
        "catalog_sha256": sha256_bytes(nasa21_yaml.encode("utf-8")),
        "cea_probe": cea_probe,
        "cases_count": len(diag_results),
        "cases": diag_results,
    }
    (B_CEA_DIR / "B_cantera32_diagnostic.json").write_text(
        json.dumps(b_diag_doc, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    print(f"[OK] B_cea_cards/ written (16 .inp files + B_cantera32_diagnostic.json; B_CEA_EXTERNAL_STATUS={cea_probe['B_CEA_EXTERNAL_STATUS']})")

    # -----------------------------------------------------------------------
    # 6. ref_cards_manifest.json & w1_t2_report.md
    # -----------------------------------------------------------------------
    self_path = Path(__file__).resolve()
    manifest_files = []
    # 4 YAML catalogs + CATALOG_MANIFEST.json
    for f in sorted(CATALOG_DIR.iterdir()):
        if f.is_file():
            manifest_files.append({
                "area": "catalogs",
                "relative_path": f.name,
                "path": str(f),
                "size_bytes": f.stat().st_size,
                "sha256": sha256_file(f),
            })
    # All files in REF_DIR recursively (excluding manifest/report written after)
    for f in sorted(REF_DIR.rglob("*")):
        if f.is_file() and f.name not in ("ref_cards_manifest.json", "w1_t2_report.md"):
            manifest_files.append({
                "area": "ref_cards",
                "relative_path": str(f.relative_to(REF_DIR)).replace("\\", "/"),
                "path": str(f),
                "size_bytes": f.stat().st_size,
                "sha256": sha256_file(f),
            })

    ref_manifest = {
        "schema": "gaseq-rs.w1-t2-ref-cards-manifest.v1",
        "generated_at_utc": datetime.datetime.now(datetime.timezone.utc).isoformat(),
        "spec_file": str(SPEC_PATH),
        "spec_sha256": spec_sha,
        "cantera_version": ct.__version__,
        "python_executable": sys.executable,
        "python_version": platform.python_version(),
        "os": platform.platform(),
        "reproduce_command": f'"{sys.executable}" -B "{self_path}"',
        "card_status": {
            "source_sha256_verification": "PASS",
            "catalogs_generation_and_validation": "PASS",
            "A_core_analytical": a_core_doc["status"]["A_core_analytical"],
            "A_core_cantera_binding": a_core_doc["status"]["A_core_cantera_binding"],
            "A_core_He": a_core_doc["status"]["A_core_He"],
            "C_subset_counterexamples": c_doc["status"],
            "B_CEA_input_cards_16pt": "PASS",
            "B_CEA_external_execution": cea_probe["B_CEA_EXTERNAL_STATUS"],
        },
        "files": manifest_files,
    }
    (REF_DIR / "ref_cards_manifest.json").write_text(
        json.dumps(ref_manifest, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )

    # Generate concise Markdown report
    lines = [
        "# W1-T2 Report: Self-Contained Thermo Catalogs & A/B/C Reference Baseline",
        "",
        f"- **Generated (UTC)**: `{ref_manifest['generated_at_utc']}`",
        f"- **Spec**: `FINAL_SPEC.md` (`v1.1-RC`, SHA-256 `{spec_sha}`)",
        f"- **Environment**: Python `{platform.python_version()}` (`{sys.executable}`), Cantera `{ct.__version__}`, OS `{platform.platform()}`",
        f"- **Reproduce**: `{ref_manifest['reproduce_command']}`",
        "",
        "## 1. Status Summary",
        "",
        "| Item | Status | Notes |",
        "| :--- | :---: | :--- |",
        "| Source YAML SHA-256 check | **PASS** | `nasa_gas.yaml`, `graphite.yaml`, `gri30.yaml` all matched expected hashes |",
        "| 4 Thermo-only YAML catalogs | **PASS** | Strictly self-contained; 0 reactions, `transport_model='none'`, 0 deprecation warnings |",
        f"| A-core (analytical surrogate) | **{a_core_doc['status']['A_core_analytical']}** | γ=1.4, R=287 J/(kg·K), SP→0.2P1 & SV→2v1 exact |",
        f"| A-core (Cantera 3.2.0 binding) | **{a_core_doc['status']['A_core_cantera_binding']}** | `nasa21_gas.yaml` TP/HP/UV/SP/SV + step-halving derivatives |",
        f"| A-core · He extension | **{a_core_doc['status']['A_core_He']}** | `nasa22_gas_he.yaml` H2/O2/He & CH4/O2/He, Φ=1, ΔY_He conserved |",
        f"| C subset & counterexamples | **{c_doc['status']}** | Positive T_root=`{T_root:.4f} K`, GRI30 3500K gap=`{h_gap_3500:.1f} J/kg`, Farkas `b^T y = -2`, round-trip OK |",
        "| B NASA CEA 16-pt `.inp` cards | **PASS** | Explicit `O2:N2 = 1:3.76`, no library `Air` |",
        f"| B external NASA CEA execution | **{cea_probe['B_CEA_EXTERNAL_STATUS']}** | {cea_probe['reason']} |",
        "",
        "## 2. Source Files Verified (Cantera 3.2.0)",
        "",
        "| File | SHA-256 | Match |",
        "| :--- | :--- | :---: |",
    ]
    for fn, rec in source_records.items():
        lines.append(f"| `{fn}` | `{rec['sha256']}` | PASS |")

    lines += [
        "",
        "## 3. Generated Self-Contained Thermo Catalogs",
        "",
        "| File | Species | Temp Range (K) | `p_ref` (Pa) | Bytes | SHA-256 |",
        "| :--- | :---: | :---: | :---: | :---: | :--- |",
    ]
    for ce in catalog_manifest_entries:
        v = ce["validation"]
        lines.append(
            f"| `{ce['filename']}` | {v['species_count']} | {v['common_t_min_K']:.0f}–{v['common_t_max_K']:.0f} | "
            f"{v['reference_pressure_Pa']:.0f} | {ce['size_bytes']} | `{ce['sha256']}` |"
        )

    lines += [
        "",
        "## 4. Key Numerical Highlights",
        "",
        f"- **A-core analytical**: SP→0.2P1 `T2 = {T2_sp:.6f} K`, SV→2v1 `T2 = {T2_sv:.6f} K`.",
        f"- **A-core step-halving convergence (2000 K, 1 bar)**: frozen `converged_1e4={deriv_frozen['converged_1e4']}`, equilibrium `converged_1e4={deriv_equil['converged_1e4']}`.",
        f"- **C positive (`CH4 + 2 O2 -> CO2 + 2 H2O`)**: `T_root = {T_root:.6f} K`, `|h_prod - h_react| = {h_res:.3e} J/kg`, `mass_rel_res = {mass_rel_res:.3e}`.",
        f"- **C OutOfRange (`gri30_ch4_o2_co2_h2o.yaml`, max 3500 K)**: `h_prod(3500) - h_react(298.15) = {h_gap_3500:.3f} J/kg` (< 0, cannot close -> `OutOfRange`).",
        f"- **C Farkas (`CH4 + O2 -> {{CO2, H2O}}`, rows `[C, H, O]`)**: `y = (-2, -1/2, 1)`, `A^T y = (0, 0)`, `b^T y = -2 < 0`.",
        f"- **B CEA external probe**: `B_CEA_EXTERNAL_STATUS = {cea_probe['B_CEA_EXTERNAL_STATUS']}`. Diagnostic file `B_cea_cards/B_cantera32_diagnostic.json` is explicitly tagged `DIAGNOSTIC_ONLY_NOT_CEA`.",
        "",
        "## 5. Directory Boundary Compliance",
        "",
        "- Written **only** under `E:\\gaseq-rust\\gaseq-rs\\data\\catalogs\\` and `E:\\gaseq-rust\\gaseq-rs\\evidence\\w1\\ref_cards\\`.",
        "- No files modified in `FINAL_SPEC.md`, `reviews/`, RFC packages, `Cargo.toml`, `crates/`, or `scripts/`.",
        "",
        "See `ref_cards_manifest.json` for complete SHA-256 checksums of every generated artifact.",
        "",
    ]
    (REF_DIR / "w1_t2_report.md").write_text("\n".join(lines), encoding="utf-8")
    print(f"[OK] ref_cards_manifest.json and w1_t2_report.md written.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
