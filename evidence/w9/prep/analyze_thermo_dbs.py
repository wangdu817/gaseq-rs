import csv
import hashlib
import json
import math
import re
from collections import Counter, defaultdict
from pathlib import Path

import yaml

PREP = Path(r"E:\gaseq-rust\gaseq-rs\evidence\w9\prep")
RAW = PREP / "raw_sources"
NASA22_PATH = Path(r"E:\gaseq-rust\gaseq-rs\data\catalogs\nasa22_gas_he.yaml")

KEY_SPECIES = ["CH4", "O2", "N2", "CO2", "H2O", "CO", "OH", "NO", "H2", "C2H2", "C3H8"]
SAMPLE_TEMPS = [298.15, 400.0, 600.0, 800.0, 1000.0, 1500.0, 2000.0, 2500.0, 3000.0]

# Continuity thresholds (matching FINAL_SPEC.md §4.6 / W1-T3)
CP_JUMP_LIM = 1e-2
H_JUMP_LIM = 1e-3
S_JUMP_LIM = 1e-3

def sha256_file(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()

def nasa7_eval(coeffs, T: float):
    """Evaluate dimensionless (Cp/R, H/RT, S/R) at temperature T (K)."""
    a1, a2, a3, a4, a5, a6, a7 = coeffs
    t2 = T * T
    t3 = t2 * T
    t4 = t3 * T
    cp_r = a1 + a2 * T + a3 * t2 + a4 * t3 + a5 * t4
    h_rt = a1 + a2 * T / 2.0 + a3 * t2 / 3.0 + a4 * t3 / 4.0 + a5 * t4 / 5.0 + a6 / T
    s_r = a1 * math.log(T) + a2 * T + a3 * t2 / 2.0 + a4 * t3 / 3.0 + a5 * t4 / 4.0 + a7
    return cp_r, h_rt, s_r

def eval_entry(entry: dict, T: float):
    tmin, tmid, tmax = entry["T_low"], entry["T_mid"], entry["T_high"]
    if T < tmin - 1e-6 or T > tmax + 1e-6:
        return None
    coeffs = entry["coeffs_low"] if T <= tmid else entry["coeffs_high"]
    return nasa7_eval(coeffs, T)

def parse_float_fortran(s: str):
    s = s.strip().replace("D", "E").replace("d", "e")
    if not s:
        return None
    return float(s)

def parse_nasa7_chemkin(path: Path, label: str):
    text = path.read_text(encoding="latin-1", errors="replace")
    lines = text.splitlines()
    header_lines = []
    global_temps = None
    records = []
    anomalies = []
    in_thermo = False
    i = 0
    while i < len(lines):
        raw = lines[i]
        s = raw.strip()
        if not in_thermo:
            if s.upper().startswith("THERMO"):
                in_thermo = True
                # Next non-comment non-empty line may be global temps
                i += 1
                continue
            header_lines.append(raw)
            i += 1
            continue
        if not s or s.startswith("!"):
            i += 1
            continue
        if s.upper().startswith("END"):
            break
        # Global temperature line right after THERMO
        if global_temps is None and re.match(r"^\s*\d+(\.\d+)?\s+\d+(\.\d+)?\s+\d+(\.\d+)?\s*$", s):
            global_temps = [float(x) for x in s.split()]
            i += 1
            continue
        # Detect record start (line 1 ending with '1' at col 80 or index >=79)
        if len(raw) >= 79 and raw[79:80] == "1":
            # Collect next 3 non-comment lines
            block = [(i + 1, raw)]
            j = i + 1
            while j < len(lines) and len(block) < 4:
                nxt = lines[j]
                if not nxt.strip() or nxt.strip().startswith("!"):
                    j += 1
                    continue
                block.append((j + 1, nxt))
                j += 1
            if len(block) < 4:
                anomalies.append({"line": i + 1, "type": "truncated_record", "text": raw[:80]})
                i = j
                continue
            ln1_no, l1 = block[0]
            ln2_no, l2 = block[1]
            ln3_no, l3 = block[2]
            ln4_no, l4 = block[3]
            # Check trailing line indicators
            if (len(l2) < 80 or l2[79:80] != "2" or
                len(l3) < 80 or l3[79:80] != "3" or
                len(l4) < 80 or l4[79:80] != "4"):
                anomalies.append({"line": ln1_no, "type": "bad_line_marker", "name": l1[:18].strip()})
            raw_name = l1[0:18].strip()
            name = raw_name
            canon_name = raw_name.split()[0] if (label.startswith("burcat") and raw_name) else raw_name
            # Handle rare species with name spilling into cols 18..24 when non-standard
            elem_raw = l1[24:44]
            elements = {}
            elem_bad = False
            for k in range(0, 20, 5):
                slot = elem_raw[k:k+5]
                esym = slot[0:2].strip()
                ecnt_s = slot[2:5].strip()
                if not esym:
                    continue
                try:
                    ecnt = float(ecnt_s) if "." in ecnt_s else int(ecnt_s)
                    if ecnt != 0:
                        elements[esym.upper()] = ecnt
                except ValueError:
                    elem_bad = True
            # Also check extended element slot 73..78 if present
            phase = l1[44:45]
            try:
                t_low = float(l1[45:55].strip())
                t_high = float(l1[55:65].strip())
                t_mid_s = l1[65:73].strip()
                if t_mid_s:
                    t_mid = float(t_mid_s)
                elif global_temps and t_low < global_temps[1] < t_high:
                    t_mid = global_temps[1]
                    anomalies.append({"line": ln1_no, "type": "missing_tmid_fallback", "name": name, "t_mid": t_mid})
                else:
                    t_mid = 1000.0
                    anomalies.append({"line": ln1_no, "type": "missing_tmid_1000", "name": name})
            except ValueError:
                anomalies.append({"line": ln1_no, "type": "bad_temp_range", "name": name, "raw": l1[45:73]})
                i = j
                continue
            try:
                c_hi = [parse_float_fortran(l2[k:k+15]) for k in range(0, 75, 15)]
                c_hi += [parse_float_fortran(l3[k:k+15]) for k in range(0, 30, 15)]
                c_lo = [parse_float_fortran(l3[k:k+15]) for k in range(30, 75, 15)]
                c_lo += [parse_float_fortran(l4[k:k+15]) for k in range(0, 60, 15)]
                if any(v is None for v in c_hi + c_lo):
                    raise ValueError("missing coeff")
            except Exception as e:
                anomalies.append({"line": ln1_no, "type": "bad_coeffs", "name": name, "err": str(e)})
                i = j
                continue

            # Continuity jump at T_mid
            cp_l, h_l, s_l = nasa7_eval(c_lo, t_mid)
            cp_h, h_h, s_h = nasa7_eval(c_hi, t_mid)
            dcp = abs(cp_h - cp_l)
            dh = abs(h_h - h_l)
            ds = abs(s_h - s_l)
            cont_fail = (dcp > CP_JUMP_LIM) or (dh > H_JUMP_LIM) or (ds > S_JUMP_LIM)

            if elem_bad:
                anomalies.append({"line": ln1_no, "type": "bad_element_slot", "name": name, "elem_raw": elem_raw})

            # Detect ions (electron element E)
            is_ion = ("E" in elements) or ("+" in name) or ("-" in name and name.endswith("-"))

            records.append({
                "name": name,
                "canon_name": canon_name,
                "line": ln1_no,
                "phase": phase,
                "elements": elements,
                "is_ion": is_ion,
                "has_comma": "," in name,
                "T_low": t_low,
                "T_mid": t_mid,
                "T_high": t_high,
                "coeffs_high": c_hi,
                "coeffs_low": c_lo,
                "dcp_r": dcp,
                "dh_rt": dh,
                "ds_r": ds,
                "cont_fail": cont_fail,
            })
            i = j
            continue
        else:
            # Stray non-comment line
            if len(s) > 0:
                anomalies.append({"line": i + 1, "type": "skipped_nonstandard_line", "text": s[:80]})
            i += 1

    # Build summary stats
    name_counts = Counter(r["name"] for r in records)
    name_ci_counts = Counter(r["name"].upper() for r in records)
    dup_exact = {k: v for k, v in name_counts.items() if v > 1}
    dup_ci = {k: v for k, v in name_ci_counts.items() if v > 1}
    phase_counts = Counter(r["phase"] for r in records)
    elem_set = sorted({e for r in records for e in r["elements"].keys()})
    cont_fails = [r for r in records if r["cont_fail"]]
    top_cont = sorted(cont_fails, key=lambda r: -max(r["dcp_r"], r["dh_rt"], r["ds_r"]))[:15]
    anom_types = Counter(a["type"] for a in anomalies)
    gas_count = sum(1 for r in records if r["phase"].upper() == "G")
    cond_count = sum(1 for r in records if r["phase"].upper() in ("S", "L", "C"))
    other_phase = len(records) - gas_count - cond_count
    ion_count = sum(1 for r in records if r["is_ion"])
    comma_examples = [r["name"] for r in records if r["has_comma"]][:15]
    lower_phase_examples = [(r["name"], r["line"], r["phase"]) for r in records if r["phase"].islower()][:15]

    summary = {
        "label": label,
        "file": str(path),
        "bytes": path.stat().st_size,
        "line_count": len(lines),
        "sha256": sha256_file(path),
        "global_temps": global_temps,
        "header_preview": header_lines[:15],
        "total_records": len(records),
        "unique_exact": len(name_counts),
        "unique_case_insensitive": len(name_ci_counts),
        "duplicate_exact_count": len(dup_exact),
        "duplicate_exact_examples": list(dup_exact.items())[:20],
        "duplicate_ci_count": len(dup_ci),
        "duplicate_ci_examples": list(dup_ci.items())[:20],
        "phase_counts": dict(phase_counts),
        "gas_count": gas_count,
        "condensed_count": cond_count,
        "other_phase_count": other_phase,
        "ion_count": ion_count,
        "element_count": len(elem_set),
        "elements": elem_set,
        "comma_species_count": sum(1 for r in records if r["has_comma"]),
        "comma_examples": comma_examples,
        "lowercase_phase_count": sum(1 for r in records if r["phase"].islower()),
        "lowercase_phase_examples": lower_phase_examples,
        "continuity_fail_count": len(cont_fails),
        "continuity_fail_cp": sum(1 for r in records if r["dcp_r"] > CP_JUMP_LIM),
        "continuity_fail_h": sum(1 for r in records if r["dh_rt"] > H_JUMP_LIM),
        "continuity_fail_s": sum(1 for r in records if r["ds_r"] > S_JUMP_LIM),
        "top_continuity_jumps": [
            {
                "name": r["name"],
                "line": r["line"],
                "T_mid": r["T_mid"],
                "dcp_r": round(r["dcp_r"], 6),
                "dh_rt": round(r["dh_rt"], 6),
                "ds_r": round(r["ds_r"], 6),
            }
            for r in top_cont
        ],
        "anomaly_counts": dict(anom_types),
        "anomaly_samples": anomalies[:20],
    }
    return summary, records

def parse_nasa22_yaml(path: Path):
    data = yaml.safe_load(path.read_text(encoding="utf-8"))
    records = []
    for sp in data.get("species", []):
        name = sp["name"]
        th = sp["thermo"]
        tr = th["temperature-ranges"]
        if len(tr) == 2:
            t_low, t_mid, t_high = float(tr[0]), float(tr[1]), float(tr[1])
            c_lo = th["data"][0]
            c_hi = th["data"][0]
            dcp, dh, ds = 0.0, 0.0, 0.0
        else:
            t_low, t_mid, t_high = float(tr[0]), float(tr[1]), float(tr[2])
            c_lo, c_hi = th["data"][0], th["data"][1]
            cp_l, h_l, s_l = nasa7_eval(c_lo, t_mid)
            cp_h, h_h, s_h = nasa7_eval(c_hi, t_mid)
            dcp, dh, ds = abs(cp_h - cp_l), abs(h_h - h_l), abs(s_h - s_l)
        records.append({
            "name": name,
            "phase": "G",
            "elements": sp.get("composition", {}),
            "is_ion": False,
            "has_comma": "," in name,
            "T_low": t_low,
            "T_mid": t_mid,
            "T_high": t_high,
            "coeffs_low": [float(x) for x in c_lo],
            "coeffs_high": [float(x) for x in c_hi],
            "dcp_r": dcp,
            "dh_rt": dh,
            "ds_r": ds,
            "cont_fail": (dcp > CP_JUMP_LIM) or (dh > H_JUMP_LIM) or (ds > S_JUMP_LIM),
        })
    summary = {
        "label": "nasa22_gas_he",
        "file": str(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
        "total_records": len(records),
        "unique_exact": len({r["name"] for r in records}),
        "elements": sorted({e for r in records for e in r["elements"].keys()}),
        "continuity_fail_count": sum(1 for r in records if r["cont_fail"]),
    }
    return summary, records

def lookup_species(index_exact, index_ci, sp: str):
    """Find best match handling common aliases like C2H2 <-> C2H2,acetylene."""
    candidates = [sp]
    if sp == "C2H2":
        candidates.append("C2H2,acetylene")
    for c in candidates:
        if c in index_exact:
            return c, index_exact[c]
    for c in candidates:
        if c.upper() in index_ci:
            r = index_ci[c.upper()]
            return r["name"], r
    return None, None

def compare_pair(name_a, rec_a, name_b, rec_b):
    max_dcp = 0.0
    max_dh = 0.0
    max_ds = 0.0
    compared = 0
    for T in SAMPLE_TEMPS:
        va = eval_entry(rec_a, T)
        vb = eval_entry(rec_b, T)
        if va is None or vb is None:
            continue
        compared += 1
        max_dcp = max(max_dcp, abs(va[0] - vb[0]))
        max_dh = max(max_dh, abs(va[1] - vb[1]))
        max_ds = max(max_ds, abs(va[2] - vb[2]))
    return compared, max_dcp, max_dh, max_ds

print("Parsing nasa22_gas_he.yaml...")
s_n22, r_n22 = parse_nasa22_yaml(NASA22_PATH)
print("Parsing C3Mech V4.2.0 SOURCE-C3Mech.THERM...")
s_c3, r_c3 = parse_nasa7_chemkin(RAW / "C3Mech_V4.2.0_SOURCE-C3Mech.THERM", "c3mech_v4.2.0")
print("Parsing Burcat THERM.DAT...")
s_bu, r_bu = parse_nasa7_chemkin(RAW / "burcat_THERM.DAT", "burcat_2026_03_respecth")

# Build first-occurrence maps for overlap & conflict analysis
def first_maps(recs, use_canon=False):
    ex, ci = {}, {}
    for r in recs:
        k = r.get("canon_name", r["name"]) if use_canon else r["name"]
        ex.setdefault(k, r)
        ci.setdefault(k.upper(), r)
    return ex, ci

ex_n22, ci_n22 = first_maps(r_n22, use_canon=False)
ex_c3, ci_c3 = first_maps(r_c3, use_canon=False)
ex_bu_raw, ci_bu_raw = first_maps(r_bu, use_canon=False)
ex_bu, ci_bu = first_maps(r_bu, use_canon=True)

# Prefer REF ELEMENT / RRHO / exact-match records for Burcat canonical lookup of key species
def build_preferred_burcat(recs):
    groups = defaultdict(list)
    for r in recs:
        groups[r["canon_name"].upper()].append(r)
    pref = {}
    for k, lst in groups.items():
        # Prefer exact match, then REF ELEMENT, then RRHO, then ground/first
        def score(r):
            nm = r["name"].upper()
            if nm == k:
                return 0
            if "REF ELEMENT" in nm or "REF.ELEM" in nm:
                return 1
            if "RRHO" in nm:
                return 2
            if "HYDROXYL RADI" in nm:
                return 2
            if "SINGLET" in nm or "A 2SIGMA" in nm or "EXCITED" in nm:
                return 10
            return 5
        lst_sorted = sorted(lst, key=score)
        pref[k] = lst_sorted[0]
    return pref

bu_pref_ci = build_preferred_burcat(r_bu)
bu_pref_ex = {v["canon_name"]: v for v in bu_pref_ci.values()}

overlap = {
    "c3_vs_burcat_raw_exact": len(set(ex_c3) & set(ex_bu_raw)),
    "c3_vs_burcat_token_exact": len(set(ex_c3) & set(ex_bu)),
    "c3_vs_burcat_token_ci": len(set(ci_c3) & set(ci_bu)),
    "c3_vs_burcat_exact": len(set(ex_c3) & set(ex_bu)),
    "c3_vs_burcat_ci": len(set(ci_c3) & set(ci_bu)),
    "c3_vs_nasa22_exact": len(set(ex_c3) & set(ex_n22)),
    "c3_vs_nasa22_ci": len(set(ci_c3) & set(ci_n22)),
    "burcat_vs_nasa22_raw_exact": len(set(ex_bu_raw) & set(ex_n22)),
    "burcat_vs_nasa22_token_exact": len(set(ex_bu) & set(ex_n22)),
    "burcat_vs_nasa22_exact": len(set(ex_bu) & set(ex_n22)),
    "burcat_vs_nasa22_ci": len(set(ci_bu) & set(ci_n22)),
    "burcat_comment_in_name_count": sum(1 for r in r_bu if r["name"] != r["canon_name"]),
    "case_diff_collisions_c3_bu": sorted([
        (ci_c3[k]["name"], ci_bu[k]["name"])
        for k in (set(ci_c3) & set(ci_bu))
        if ci_c3[k]["name"] != ci_bu[k]["name"]
    ])[:40],
    "case_diff_collisions_c3_bu_total": sum(
        1 for k in (set(ci_c3) & set(ci_bu))
        if ci_c3[k]["name"] != ci_bu[k]["name"]
    ),
    "alias_checks": {
        "C2H2_in_nasa22": [k for k in ex_n22 if "C2H2" in k.upper()],
        "C2H2_in_c3mech": [k for k in ex_c3 if k.upper().startswith("C2H2")],
        "C2H2_in_burcat": [k for k in ex_bu if k.upper().startswith("C2H2")][:10],
        "AR_in_all": {
            "nasa22": [k for k in ex_n22 if k.upper() == "AR"],
            "c3mech": [k for k in ex_c3 if k.upper() == "AR"],
            "burcat": [k for k in ex_bu if k.upper() == "AR"],
        },
        "C_gr_in_all": {
            "nasa22": [k for k in ex_n22 if "C(GR)" in k.upper() or "C(S)" in k.upper()],
            "c3mech": [k for k in ex_c3 if "C(GR)" in k.upper() or "C(S)" in k.upper()],
            "burcat": [k for k in ex_bu if "C(GR)" in k.upper() or "C(S)" in k.upper()],
        },
    },
}

# Quantify thermo differences across ALL exact/ci overlapping species (C3Mech vs Burcat)
sig_diff_count = 0
sig_diff_examples = []
for k in sorted(set(ci_c3) & set(ci_bu)):
    ra, rb = ci_c3[k], ci_bu[k]
    n_t, dcp, dh, ds = compare_pair(ra["name"], ra, rb["name"], rb)
    if n_t > 0 and (dcp > 1e-2 or dh > 1e-1 or ds > 1e-1):
        sig_diff_count += 1
        sig_diff_examples.append((max(dcp, dh, ds), ra["name"], rb["name"], round(dcp, 5), round(dh, 5), round(ds, 5)))
sig_diff_examples.sort(reverse=True)
overlap["c3_vs_burcat_significant_diff_count"] = sig_diff_count
overlap["c3_vs_burcat_significant_diff_top15"] = [
    {"c3": a, "bu": b, "max_dcp_r": dcp, "max_dh_rt": dh, "max_ds_r": ds}
    for _, a, b, dcp, dh, ds in sig_diff_examples[:15]
]

# Key combustion species pairwise diff table
diff_rows = []
for sp in KEY_SPECIES:
    n_n, r_n = lookup_species(ex_n22, ci_n22, sp)
    n_c, r_c = lookup_species(ex_c3, ci_c3, sp)
    n_b, r_b = lookup_species(bu_pref_ex, bu_pref_ci, sp)
    if r_b is not None:
        n_b = r_b["name"]
    pairs = [
        ("c3mech_vs_nasa22", n_c, r_c, n_n, r_n),
        ("burcat_vs_nasa22", n_b, r_b, n_n, r_n),
        ("c3mech_vs_burcat", n_c, r_c, n_b, r_b),
    ]
    for plabel, na, ra, nb, rb in pairs:
        if ra is None or rb is None:
            diff_rows.append({
                "species": sp, "pair": plabel, "name_a": na or "MISSING", "name_b": nb or "MISSING",
                "n_temps": 0, "max_dcp_r": None, "max_dh_rt": None, "max_ds_r": None, "flag": "MISSING"
            })
            continue
        nt, dcp, dh, ds = compare_pair(na, ra, nb, rb)
        flag = "SIGNIFICANT" if (dcp > 1e-2 or dh > 1e-2 or ds > 1e-2) else ("MINOR" if (dcp > 1e-4 or dh > 1e-4 or ds > 1e-4) else "EXACT")
        diff_rows.append({
            "species": sp, "pair": plabel, "name_a": na, "name_b": nb,
            "n_temps": nt,
            "max_dcp_r": round(dcp, 6),
            "max_dh_rt": round(dh, 6),
            "max_ds_r": round(ds, 6),
            "flag": flag,
        })

# Write CSV
csv_path = PREP / "key_species_diff.csv"
with csv_path.open("w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=["species", "pair", "name_a", "name_b", "n_temps", "max_dcp_r", "max_dh_rt", "max_ds_r", "flag"])
    w.writeheader()
    w.writerows(diff_rows)

# Write JSON
out = {
    "databases": {
        "nasa22_gas_he": s_n22,
        "c3mech_v4.2.0": s_c3,
        "burcat_2026_03_respecth": s_bu,
    },
    "overlap_and_conflicts": overlap,
    "key_species_diffs": diff_rows,
}
json_path = PREP / "thermo_db_profile.json"
json_path.write_text(json.dumps(out, indent=2), encoding="utf-8")

print("\n=== SUMMARY ===")
print(f"NASA-22: total={s_n22['total_records']}, cont_fail={s_n22['continuity_fail_count']}")
print(f"C3Mech V4.2.0: total={s_c3['total_records']}, unique={s_c3['unique_exact']}, gas={s_c3['gas_count']}, cond={s_c3['condensed_count']}, ion={s_c3['ion_count']}, lower_phase={s_c3['lowercase_phase_count']}, comma={s_c3['comma_species_count']}, cont_fail={s_c3['continuity_fail_count']}, dup_exact={s_c3['duplicate_exact_count']}, dup_ci={s_c3['duplicate_ci_count']}, elems={s_c3['elements']}")
print(f"Burcat (ReSpecTh 2026-03): total={s_bu['total_records']}, unique={s_bu['unique_exact']}, gas={s_bu['gas_count']}, cond={s_bu['condensed_count']}, ion={s_bu['ion_count']}, lower_phase={s_bu['lowercase_phase_count']}, comma={s_bu['comma_species_count']}, cont_fail={s_bu['continuity_fail_count']}, dup_exact={s_bu['duplicate_exact_count']}, dup_ci={s_bu['duplicate_ci_count']}, elem_count={s_bu['element_count']}")
print(f"Overlap C3 vs Burcat: exact={overlap['c3_vs_burcat_exact']}, ci={overlap['c3_vs_burcat_ci']}, case_diff={overlap['case_diff_collisions_c3_bu_total']}, sig_diff={overlap['c3_vs_burcat_significant_diff_count']}")
print(f"Overlap C3 vs NASA22: exact={overlap['c3_vs_nasa22_exact']}, ci={overlap['c3_vs_nasa22_ci']}")
print(f"Overlap Burcat vs NASA22: exact={overlap['burcat_vs_nasa22_exact']}, ci={overlap['burcat_vs_nasa22_ci']}")
print(f"WROTE {json_path}")
print(f"WROTE {csv_path}")
print("\n=== Key Species Significant Diffs ===")
for r in diff_rows:
    if r["flag"] in ("SIGNIFICANT", "MISSING"):
        print(" ", r)
