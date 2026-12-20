#!/usr/bin/env python3
"""Read-only corpus profiler for D:\\RCCompare\\therm.dat.

Generates:
  - therm_dat_profile.json
  - ck2yaml_diff_summary.json
  - ck2yaml_output.yaml (or ck2yaml_permissive.yaml) in this evidence directory.

Never modifies D:\\RCCompare\\therm.dat or any repository source files.
"""

from __future__ import annotations

import collections
import hashlib
import json
import math
import os
import re
import subprocess
import sys
from pathlib import Path

import cantera as ct

THERM_DAT = Path(r"D:\RCCompare\therm.dat")
OUT_DIR = Path(__file__).resolve().parent
R_J_MOL_K = 8.31446261815324

WHITELIST_ELEMENTS = {"C", "H", "O", "N", "S", "AR", "HE"}
CANONICAL_SYMBOL = {
    "C": "C",
    "H": "H",
    "O": "O",
    "N": "N",
    "S": "S",
    "AR": "Ar",
    "HE": "He",
}

CONTINUITY_THRESH_CP_R = 1e-2
CONTINUITY_THRESH_H_RT = 1e-3
CONTINUITY_THRESH_S_R = 1e-3


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def parse_elements_fixed(raw: str) -> dict[str, float]:
    """Parse NASA7 fixed column 25-44 element field (4 x (2-char sym, 3-char count))."""
    comp: dict[str, float] = {}
    for offset in range(0, 20, 5):
        slot = raw[offset : offset + 5]
        sym = slot[:2].strip()
        cnt = slot[2:].strip()
        if not sym or sym == "0":
            continue
        try:
            val = float(cnt) if cnt else 0.0
        except ValueError:
            continue
        if val == 0.0:
            continue
        key = sym.upper()
        comp[key] = comp.get(key, 0.0) + val
    return comp


def eval_nasa7(t: float, coeffs: list[float]) -> tuple[float, float, float]:
    a1, a2, a3, a4, a5, a6, a7 = coeffs
    cp_r = a1 + a2 * t + a3 * t**2 + a4 * t**3 + a5 * t**4
    h_rt = a1 + a2 * t / 2 + a3 * t**2 / 3 + a4 * t**3 / 4 + a5 * t**4 / 5 + a6 / t
    s_r = a1 * math.log(t) + a2 * t + a3 * t**2 / 2 + a4 * t**3 / 3 + a5 * t**4 / 4 + a7
    return cp_r, h_rt, s_r


def parse_coeff_fields(line: str, count: int) -> tuple[list[float], list[str]]:
    vals: list[float] = []
    issues: list[str] = []
    for i in range(count):
        field = line[i * 15 : (i + 1) * 15]
        s = field.strip()
        if not s:
            issues.append(f"empty_coeff_field_{i + 1}")
            vals.append(float("nan"))
            continue
        if "d" in s.lower():
            issues.append(f"fortran_D_exponent_field_{i + 1}:{s}")
        try:
            vals.append(float(s.replace("D", "E").replace("d", "e")))
        except ValueError:
            issues.append(f"invalid_float_field_{i + 1}:{s}")
            vals.append(float("nan"))
    return vals, issues


def profile_therm_dat() -> dict:
    raw_bytes = THERM_DAT.read_bytes()
    file_size = len(raw_bytes)
    file_sha256 = hashlib.sha256(raw_bytes).hexdigest()

    non_ascii_lines: list[dict] = []
    text = raw_bytes.decode("utf-8", errors="replace")
    lines = text.splitlines()
    total_lines = len(lines)
    for ln, line in enumerate(lines, start=1):
        try:
            line.encode("ascii")
        except UnicodeEncodeError:
            non_ascii_lines.append({"line": ln, "preview": line[:100]})

    header_comments: list[str] = []
    global_t_line = None
    thermo_keyword_line = None
    end_line = None

    entries: list[dict] = []
    anomalies: list[dict] = []
    skipped_lines: list[dict] = []

    i = 0
    in_thermo = False
    while i < len(lines):
        ln = i + 1
        line = lines[i]
        stripped = line.strip()

        if not in_thermo:
            if stripped.startswith("!"):
                header_comments.append(line)
            elif stripped.upper().startswith("THERMO"):
                thermo_keyword_line = {"line": ln, "text": line}
                in_thermo = True
                # Next non-comment non-empty line may be global T line
                j = i + 1
                while j < len(lines) and (
                    not lines[j].strip() or lines[j].strip().startswith("!")
                ):
                    j += 1
                if j < len(lines):
                    cand = lines[j].split()
                    if len(cand) >= 3:
                        try:
                            vals = [float(x) for x in cand[:3]]
                            global_t_line = {
                                "line": j + 1,
                                "raw": lines[j],
                                "Tmin": vals[0],
                                "Tmid": vals[1],
                                "Tmax": vals[2],
                            }
                            i = j + 1
                            continue
                        except ValueError:
                            pass
            i += 1
            continue

        if not stripped or stripped.startswith("!"):
            i += 1
            continue
        if stripped.upper().startswith("END"):
            end_line = {"line": ln, "text": line}
            break

        # Detect line 1 of a NASA7 entry
        col80 = line[79] if len(line) >= 80 else ""
        if col80 == "1" or (len(line) >= 45 and i + 3 < len(lines)):
            if i + 3 >= len(lines):
                anomalies.append({
                    "type": "truncated_entry",
                    "line": ln,
                    "detail": line[:80],
                })
                break
            l1, l2, l3, l4 = lines[i], lines[i + 1], lines[i + 2], lines[i + 3]
            l_nums = [ln, ln + 1, ln + 2, ln + 3]

            entry_issues: list[str] = []
            for k, lk in enumerate((l1, l2, l3, l4), start=1):
                if len(lk) < 80:
                    entry_issues.append(f"line{k}_len_{len(lk)}_lt_80")
                elif lk[79] != str(k):
                    entry_issues.append(f"line{k}_col80_{lk[79]!r}_ne_{k}")
                if len(lk) > 80 and lk[80:].strip():
                    entry_issues.append(f"line{k}_trailing_text_after_col80:{lk[80:].strip()[:30]}")

            name_raw = l1[0:18]
            name = name_raw.strip()
            # Check for non-standard whitespace/special chars in name
            if not name:
                entry_issues.append("empty_species_name")
            if "," in name:
                entry_issues.append("comma_in_species_name")

            date_code = l1[18:24].strip()
            elem_raw = l1[24:44]
            elements = parse_elements_fixed(elem_raw)
            if not elements:
                entry_issues.append(f"no_elements_parsed:{elem_raw!r}")

            # Check if column 74-79 has non-blank text (extension/extra element slot)
            col74_79 = l1[73:79] if len(l1) >= 79 else ""
            if col74_79.strip():
                entry_issues.append(f"col74_79_nonblank:{col74_79.strip()!r}")

            phase = l1[44:45].strip() if len(l1) >= 45 else ""
            tmin_s = l1[45:55].strip() if len(l1) >= 55 else ""
            tmax_s = l1[55:65].strip() if len(l1) >= 65 else ""
            tmid_s = l1[65:73].strip() if len(l1) >= 73 else ""
            # Also check col 65:75 in case Tmid overflows col 73
            tmid_wide = l1[65:75].strip() if len(l1) >= 75 else tmid_s
            if tmid_wide != tmid_s and tmid_wide:
                entry_issues.append(f"tmid_extends_past_col73:{tmid_wide!r}")

            t_min = t_max = t_mid = None
            tmid_missing = False
            try:
                t_min = float(tmin_s)
            except ValueError:
                entry_issues.append(f"bad_tmin:{tmin_s!r}")
            try:
                t_max = float(tmax_s)
            except ValueError:
                entry_issues.append(f"bad_tmax:{tmax_s!r}")
            if tmid_s:
                try:
                    t_mid = float(tmid_s)
                except ValueError:
                    entry_issues.append(f"bad_tmid:{tmid_s!r}")
            else:
                tmid_missing = True
                entry_issues.append("missing_tmid_used_global")
                if global_t_line:
                    t_mid = global_t_line["Tmid"]

            c2, i2 = parse_coeff_fields(l2, 5)
            c3, i3 = parse_coeff_fields(l3, 5)
            c4, i4 = parse_coeff_fields(l4, 4)
            entry_issues.extend(i2 + i3 + i4)

            high_coeffs = c2 + c3[:2]
            low_coeffs = c3[2:5] + c4

            # Continuity check at Tmid
            cont = None
            if (
                t_min is not None
                and t_mid is not None
                and t_max is not None
                and t_min > 0
                and t_mid > 0
                and all(math.isfinite(x) for x in high_coeffs + low_coeffs)
            ):
                cp_l, h_l, s_l = eval_nasa7(t_mid, low_coeffs)
                cp_h, h_h, s_h = eval_nasa7(t_mid, high_coeffs)
                dcp = abs(cp_h - cp_l)
                dh = abs(h_h - h_l)
                ds = abs(s_h - s_l)
                cont = {
                    "d_cp_R": dcp,
                    "d_h_RT": dh,
                    "d_s_R": ds,
                    "exceed_cp": dcp > CONTINUITY_THRESH_CP_R,
                    "exceed_h": dh > CONTINUITY_THRESH_H_RT,
                    "exceed_s": ds > CONTINUITY_THRESH_S_R,
                }
                cont["any_exceed"] = (
                    cont["exceed_cp"] or cont["exceed_h"] or cont["exceed_s"]
                )

            temp_order_ok = (
                t_min is not None
                and t_mid is not None
                and t_max is not None
                and 0 < t_min < t_mid < t_max
            )
            if not temp_order_ok:
                entry_issues.append(f"invalid_T_order:{t_min},{t_mid},{t_max}")

            entries.append({
                "name": name,
                "name_upper": name.upper(),
                "date_code": date_code,
                "elements_raw": elem_raw,
                "elements": elements,
                "phase": phase,
                "Tmin": t_min,
                "Tmid": t_mid,
                "Tmax": t_max,
                "tmid_missing": tmid_missing,
                "line_numbers": l_nums,
                "issues": entry_issues,
                "continuity": cont,
                "high_coeffs": high_coeffs,
                "low_coeffs": low_coeffs,
            })
            i += 4
            continue

        skipped_lines.append({"line": ln, "text": line[:100]})
        i += 1

    # Aggregate statistics
    total_entries = len(entries)
    name_counts_case_sensitive = collections.Counter(e["name"] for e in entries)
    name_counts_ci = collections.Counter(e["name_upper"] for e in entries)
    dups_cs = {k: v for k, v in name_counts_case_sensitive.items() if v > 1}
    dups_ci = {k: v for k, v in name_counts_ci.items() if v > 1}
    dup_details = []
    for key_ci, cnt in sorted(dups_ci.items()):
        matching = [e for e in entries if e["name_upper"] == key_ci]
        dup_details.append({
            "name_upper": key_ci,
            "count": cnt,
            "occurrences": [
                {
                    "name": m["name"],
                    "line": m["line_numbers"][0],
                    "phase": m["phase"],
                    "Tmin": m["Tmin"],
                    "Tmid": m["Tmid"],
                    "Tmax": m["Tmax"],
                    "date_code": m["date_code"],
                    "elements": m["elements"],
                }
                for m in matching
            ],
        })

    phase_counts = collections.Counter(e["phase"] for e in entries)
    elem_species_counts: dict[str, int] = collections.Counter()
    for e in entries:
        for el in e["elements"]:
            elem_species_counts[el] += 1

    elements_in_whitelist = {}
    elements_outside_whitelist = {}
    for el, cnt in sorted(elem_species_counts.items()):
        if el in WHITELIST_ELEMENTS:
            elements_in_whitelist[CANONICAL_SYMBOL.get(el, el)] = cnt
        else:
            elements_outside_whitelist[el] = cnt

    outside_species_count = sum(
        1 for e in entries if any(el not in WHITELIST_ELEMENTS for el in e["elements"])
    )
    inside_only_species_count = total_entries - outside_species_count

    # Temperature range distributions
    tmin_dist = collections.Counter(e["Tmin"] for e in entries)
    tmid_dist = collections.Counter(e["Tmid"] for e in entries)
    tmax_dist = collections.Counter(e["Tmax"] for e in entries)
    triplet_dist = collections.Counter(
        f"{e['Tmin']}/{e['Tmid']}/{e['Tmax']}" for e in entries
    )

    # Continuity violations
    cont_exceed_cp = [e for e in entries if e["continuity"] and e["continuity"]["exceed_cp"]]
    cont_exceed_h = [e for e in entries if e["continuity"] and e["continuity"]["exceed_h"]]
    cont_exceed_s = [e for e in entries if e["continuity"] and e["continuity"]["exceed_s"]]
    cont_exceed_any = [e for e in entries if e["continuity"] and e["continuity"]["any_exceed"]]

    worst_cp = sorted(
        [e for e in entries if e["continuity"]],
        key=lambda x: x["continuity"]["d_cp_R"],
        reverse=True,
    )[:15]
    worst_h = sorted(
        [e for e in entries if e["continuity"]],
        key=lambda x: x["continuity"]["d_h_RT"],
        reverse=True,
    )[:15]
    worst_s = sorted(
        [e for e in entries if e["continuity"]],
        key=lambda x: x["continuity"]["d_s_R"],
        reverse=True,
    )[:15]

    # Issue summary
    issue_type_counts = collections.Counter()
    issue_examples: dict[str, list[dict]] = collections.defaultdict(list)
    for e in entries:
        for iss in e["issues"]:
            prefix = iss.split(":")[0]
            issue_type_counts[prefix] += 1
            if len(issue_examples[prefix]) < 10:
                issue_examples[prefix].append({
                    "species": e["name"],
                    "line": e["line_numbers"][0],
                    "issue": iss,
                })

    profile = {
        "source_file": str(THERM_DAT),
        "file_size_bytes": file_size,
        "total_lines": total_lines,
        "sha256": file_sha256,
        "non_ascii_line_count": len(non_ascii_lines),
        "non_ascii_lines_sample": non_ascii_lines[:10],
        "header_comments": header_comments,
        "thermo_keyword_line": thermo_keyword_line,
        "global_t_line": global_t_line,
        "end_line": end_line,
        "total_entries": total_entries,
        "unique_species_case_sensitive": len(name_counts_case_sensitive),
        "unique_species_case_insensitive": len(name_counts_ci),
        "duplicate_count_case_sensitive": len(dups_cs),
        "duplicate_count_case_insensitive": len(dups_ci),
        "duplicate_details": dup_details,
        "phase_distribution": dict(phase_counts.most_common()),
        "element_whitelist_final_spec": sorted(CANONICAL_SYMBOL.values()),
        "elements_in_whitelist_species_counts": elements_in_whitelist,
        "elements_outside_whitelist_species_counts": elements_outside_whitelist,
        "species_within_whitelist_only": inside_only_species_count,
        "species_with_outside_whitelist_elements": outside_species_count,
        "Tmin_distribution": {str(k): v for k, v in sorted(tmin_dist.items(), key=lambda x: (-x[1], str(x[0])))},
        "Tmid_distribution": {str(k): v for k, v in sorted(tmid_dist.items(), key=lambda x: (-x[1], str(x[0])))},
        "Tmax_distribution": {str(k): v for k, v in sorted(tmax_dist.items(), key=lambda x: (-x[1], str(x[0])))},
        "T_triplet_top20": dict(triplet_dist.most_common(20)),
        "continuity_thresholds": {
            "cp_R": CONTINUITY_THRESH_CP_R,
            "h_RT": CONTINUITY_THRESH_H_RT,
            "s_R": CONTINUITY_THRESH_S_R,
        },
        "continuity_summary": {
            "exceed_cp_R_count": len(cont_exceed_cp),
            "exceed_h_RT_count": len(cont_exceed_h),
            "exceed_s_R_count": len(cont_exceed_s),
            "exceed_any_count": len(cont_exceed_any),
            "exceed_any_examples": [
                {
                    "species": e["name"],
                    "line": e["line_numbers"][0],
                    "Tmid": e["Tmid"],
                    "d_cp_R": e["continuity"]["d_cp_R"],
                    "d_h_RT": e["continuity"]["d_h_RT"],
                    "d_s_R": e["continuity"]["d_s_R"],
                }
                for e in sorted(
                    cont_exceed_any,
                    key=lambda x: max(
                        x["continuity"]["d_cp_R"] / CONTINUITY_THRESH_CP_R,
                        x["continuity"]["d_h_RT"] / CONTINUITY_THRESH_H_RT,
                        x["continuity"]["d_s_R"] / CONTINUITY_THRESH_S_R,
                    ),
                    reverse=True,
                )[:30]
            ],
            "worst_cp_R": [
                {
                    "species": e["name"],
                    "line": e["line_numbers"][0],
                    "Tmid": e["Tmid"],
                    "d_cp_R": e["continuity"]["d_cp_R"],
                }
                for e in worst_cp
            ],
            "worst_h_RT": [
                {
                    "species": e["name"],
                    "line": e["line_numbers"][0],
                    "Tmid": e["Tmid"],
                    "d_h_RT": e["continuity"]["d_h_RT"],
                }
                for e in worst_h
            ],
            "worst_s_R": [
                {
                    "species": e["name"],
                    "line": e["line_numbers"][0],
                    "Tmid": e["Tmid"],
                    "d_s_R": e["continuity"]["d_s_R"],
                }
                for e in worst_s
            ],
        },
        "format_issue_counts": dict(issue_type_counts.most_common()),
        "format_issue_examples": {k: v for k, v in issue_examples.items()},
        "skipped_lines_count": len(skipped_lines),
        "skipped_lines_sample": skipped_lines[:20],
        "anomalies": anomalies,
    }
    return profile, entries


def run_ck2yaml_and_compare(entries: list[dict]) -> dict:
    strict_yaml = OUT_DIR / "ck2yaml_strict.yaml"
    permissive_yaml = OUT_DIR / "ck2yaml_permissive.yaml"
    for p in (strict_yaml, permissive_yaml):
        if p.exists():
            p.unlink()

    def run_cmd(out_yaml: Path, permissive: bool) -> dict:
        cmd = [
            sys.executable,
            "-B",
            "-m",
            "cantera.ck2yaml",
            f"--thermo={THERM_DAT}",
            f"--output={out_yaml}",
        ]
        if permissive:
            cmd.append("--permissive")
        proc = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=120,
        )
        species_count = None
        load_error = None
        species_names: list[str] = []
        if proc.returncode == 0 and out_yaml.exists():
            try:
                sp_list = ct.Species.list_from_file(str(out_yaml))
                species_count = len(sp_list)
                species_names = [s.name for s in sp_list]
            except Exception as exc:
                load_error = str(exc)
        return {
            "command": cmd,
            "returncode": proc.returncode,
            "stdout": proc.stdout,
            "stderr": proc.stderr,
            "output_exists": out_yaml.exists(),
            "output_size_bytes": out_yaml.stat().st_size if out_yaml.exists() else None,
            "output_sha256": sha256_file(out_yaml) if out_yaml.exists() else None,
            "species_count": species_count,
            "load_error": load_error,
            "_species_names": species_names,
        }

    strict_res = run_cmd(strict_yaml, permissive=False)
    perm_res = run_cmd(permissive_yaml, permissive=True)

    # Compare representative species against Cantera built-in nasa_gas.yaml and gri30.yaml
    target_species = [
        ("CH4", "CH4"),
        ("H2O", "H2O"),
        ("CO2", "CO2"),
        ("CO", "CO"),
        ("O2", "O2"),
        ("N2", "N2"),
        ("H2", "H2"),
        ("OH", "OH"),
        ("NO", "NO"),
        ("NH3", "NH3"),
        ("C2H2", "C2H2,acetylene"),
        ("C2H4", "C2H4"),
        ("AR", "Ar"),
        ("HE", "He"),
    ]
    sample_temps = [300.0, 1000.0, 2000.0, 3000.0]

    yaml_for_compare = (
        strict_yaml
        if strict_res["returncode"] == 0 and strict_yaml.exists()
        else permissive_yaml
        if perm_res["returncode"] == 0 and permissive_yaml.exists()
        else None
    )

    comparisons: dict[str, dict] = {}
    if yaml_for_compare is not None:
        therm_species_map = {
            s.name.upper(): s for s in ct.Species.list_from_file(str(yaml_for_compare))
        }
        nasa_species_map = {
            s.name.upper(): s for s in ct.Species.list_from_file("nasa_gas.yaml")
        }
        gri_species_map = {
            s.name.upper(): s for s in ct.Species.list_from_file("gri30.yaml")
        }

        for t_name, nasa_name in target_species:
            sp_t = therm_species_map.get(t_name.upper())
            sp_n = nasa_species_map.get(nasa_name.upper())
            sp_g = gri_species_map.get(t_name.upper())

            rec: dict = {
                "therm_dat_name": sp_t.name if sp_t else None,
                "nasa_gas_name": sp_n.name if sp_n else None,
                "gri30_name": sp_g.name if sp_g else None,
                "therm_dat_T_range": [sp_t.thermo.min_temp, sp_t.thermo.max_temp] if sp_t else None,
                "nasa_gas_T_range": [sp_n.thermo.min_temp, sp_n.thermo.max_temp] if sp_n else None,
                "gri30_T_range": [sp_g.thermo.min_temp, sp_g.thermo.max_temp] if sp_g else None,
                "vs_nasa_gas": [],
                "vs_gri30": [],
            }
            if sp_t:
                for T in sample_temps:
                    if not (sp_t.thermo.min_temp <= T <= sp_t.thermo.max_temp):
                        continue
                    cp_t = sp_t.thermo.cp(T) / 1000.0  # J/mol-K
                    h_t = sp_t.thermo.h(T) / 1000.0    # J/mol
                    s_t = sp_t.thermo.s(T) / 1000.0    # J/mol-K
                    if sp_n and sp_n.thermo.min_temp <= T <= sp_n.thermo.max_temp:
                        cp_n = sp_n.thermo.cp(T) / 1000.0
                        h_n = sp_n.thermo.h(T) / 1000.0
                        s_n = sp_n.thermo.s(T) / 1000.0
                        rec["vs_nasa_gas"].append({
                            "T_K": T,
                            "d_cp_J_mol_K": cp_t - cp_n,
                            "d_h_J_mol": h_t - h_n,
                            "d_s_J_mol_K": s_t - s_n,
                            "rel_d_cp": (cp_t - cp_n) / max(abs(cp_n), 1e-12),
                            "rel_d_h": (h_t - h_n) / max(abs(h_n), 1.0),
                            "rel_d_s": (s_t - s_n) / max(abs(s_n), 1e-12),
                        })
                    if sp_g and sp_g.thermo.min_temp <= T <= sp_g.thermo.max_temp:
                        cp_g = sp_g.thermo.cp(T) / 1000.0
                        h_g = sp_g.thermo.h(T) / 1000.0
                        s_g = sp_g.thermo.s(T) / 1000.0
                        rec["vs_gri30"].append({
                            "T_K": T,
                            "d_cp_J_mol_K": cp_t - cp_g,
                            "d_h_J_mol": h_t - h_g,
                            "d_s_J_mol_K": s_t - s_g,
                            "rel_d_cp": (cp_t - cp_g) / max(abs(cp_g), 1e-12),
                            "rel_d_h": (h_t - h_g) / max(abs(h_g), 1.0),
                            "rel_d_s": (s_t - s_g) / max(abs(s_g), 1e-12),
                        })
            comparisons[t_name] = rec

    # Check which species from parsed therm.dat were dropped/skipped by ck2yaml
    parsed_names_upper = {e["name_upper"] for e in entries}
    strict_set = {n.upper() for n in strict_res.pop("_species_names")}
    perm_set = {n.upper() for n in perm_res.pop("_species_names")}
    dropped_in_perm = sorted(parsed_names_upper - perm_set) if perm_set else []
    dropped_in_strict = sorted(parsed_names_upper - strict_set) if strict_set else []

    # Categorize warnings from stderr/stdout
    combined_perm_log = (perm_res["stdout"] + "\n" + perm_res["stderr"]).splitlines()
    warning_lines_perm = [ln for ln in combined_perm_log if "warning" in ln.lower() or "error" in ln.lower() or "discontinu" in ln.lower()]

    return {
        "cantera_version": ct.__version__,
        "python_executable": sys.executable,
        "python_version": sys.version,
        "strict": strict_res,
        "permissive": perm_res,
        "dropped_in_strict_count": len(dropped_in_strict),
        "dropped_in_strict_sample": dropped_in_strict[:30],
        "dropped_in_permissive_count": len(dropped_in_perm),
        "dropped_in_permissive_sample": dropped_in_perm[:30],
        "permissive_warning_error_line_count": len(warning_lines_perm),
        "permissive_warning_error_lines_sample": warning_lines_perm[:50],
        "yaml_used_for_comparison": str(yaml_for_compare) if yaml_for_compare else None,
        "representative_species_comparisons": comparisons,
    }


def main() -> None:
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    profile, entries = profile_therm_dat()
    (OUT_DIR / "therm_dat_profile.json").write_text(
        json.dumps(profile, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(f"Wrote therm_dat_profile.json: {profile['total_entries']} entries, "
          f"{profile['unique_species_case_insensitive']} unique (CI), "
          f"phases={profile['phase_distribution']}")

    ck_summary = run_ck2yaml_and_compare(entries)
    (OUT_DIR / "ck2yaml_diff_summary.json").write_text(
        json.dumps(ck_summary, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(
        f"Wrote ck2yaml_diff_summary.json: strict_rc={ck_summary['strict']['returncode']} "
        f"(species={ck_summary['strict']['species_count']}), "
        f"perm_rc={ck_summary['permissive']['returncode']} "
        f"(species={ck_summary['permissive']['species_count']})"
    )


if __name__ == "__main__":
    main()
