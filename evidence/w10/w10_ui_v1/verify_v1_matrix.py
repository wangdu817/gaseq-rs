import hashlib
import json
from pathlib import Path

out = Path(__file__).resolve().parent
root = out.parents[2]
stage = out.parent / "portable_stage"
sha = hashlib.sha256((stage / "gaseq-desktop.exe").read_bytes()).hexdigest()
legacy_file = root / "evidence/w6/w6_ui_i18n/verify_b05.gaseq.json"
lock_sha = hashlib.sha256((root / "Cargo.lock").read_bytes()).hexdigest().upper()
locked = "585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D"
rows = {}

def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8-sig"))

def receipt(name, metric=None):
    capture = read(out / f"capture_{name}.json")
    if capture["exe_sha256"] != sha:
        raise ValueError(f"Receipt for a different EXE: {name}")
    return read(out / (metric or capture["receipt"]))

def check(name, test):
    try:
        passed, observed = test()
        rows[name] = {"pass":bool(passed), "observed":observed}
    except (OSError, ValueError, KeyError, TypeError, AttributeError) as failure:
        rows[name] = {"pass":False, "error":str(failure)}

def b05():
    r = receipt("v1_zh_dark_b05_mol")
    return (r["ok"] and abs(r["t2_k"] - 2224.78) < 0.03 and r["figure"]["svg_rendered"] and
            r["layout"]["header"] == 38 and r["layout"]["strip"] == 32 and
            not (r["figure"]["header_overflow"] or r["figure"]["strip_overflow"])), r

def sv():
    r = receipt("v1_sv_cr10")
    return r["ok"] and r["mode"] == "SV" and abs(r["t2_k"]-685.892) < 0.05 and abs(r["p2_bar"]-23.00493) < 0.01, r

def graphite():
    r = receipt("v1_zh_dark_graphite_d03")
    a = r["advanced"]
    residuals = [abs(item["residual_kmol"]) for item in r["element_balances"]]
    return (r["ok"] and a["soot_formed"] and abs(r["t2_k"]-1007.27) < 0.1 and
            abs(a["x"]-0.0796) < 0.0001 and bool(residuals) and max(residuals) < 1e-8), r

def shock():
    r = receipt("v1_zh_dark_shock_e05b")
    a = r["advanced"]
    first, second = a["incident"], a["reflected"]
    reference = read(root / "evidence/w9/w9_t2_shock_cj_gr/same_data_cea/E_overdrive_manifest.json")["cases"][0]["reference"]
    jump = max(s[n] for s in (first, second) for n in ("mass","momentum","energy"))
    valid_ref = all(abs(computed / expected - 1) < 0.003
                    for computed, expected in ((first["p_pa"]/1e5, reference["incident"]["P2_bar"]),
                                               (second["p_pa"]/1e5, reference["reflected"]["P5_bar"])))
    return r["ok"] and valid_ref and jump < 1e-7 and abs(a["mach1"]-5.5) < 1e-10, r

def sub_cj():
    results = {lang:receipt(f"v1_{lang}_e05") for lang in ("en","zh")}
    return (all(not r["ok"] and r["error_kind"] == "NoPhysicalBranch" and "u₁ < D_CJ" in r["physical_hint"]
                for r in results.values()) and "来流速度" in results["zh"]["physical_hint"]
            and "upstream speed" in results["en"]["physical_hint"]), results

def cj():
    r = receipt("v1_zh_dark_cj_f04")
    a = r["advanced"]
    return (r["ok"] and abs(a["d_cj_m_s"]-1803) < 1 and abs(a["p_cj_pa"]/1e5-17.18) < 0.05
            and abs(a["t_cj_k"]-2777.8) < 1 and a["sonic_rel_err"] < 1e-6), r

def db_visual():
    runs = {theme:receipt(f"v1_zh_{theme}_db_conflict")["db"] for theme in ("dark","light")}
    return all(m["key"] == "CH4" and len(m["candidates"]) >= 4 and m["curves"] == 2 and
               not m["overflow"] and any(s["clean"] == 5115 and s["quarantine"] == 219 and
               s["license"] == "CC-BY-4.0" for s in m["sources"]) for m in runs.values()), runs

def mixed():
    r = receipt("mixed")
    a, s = r["applied"], r["result"]
    origins = a["origins"]
    return (r["saved"]["ok"] and s["ok"] and bool(r["vinylidene"]) and origins["CH4"] == "builtin:c3mech_v4.2.0" and
            origins["H2"].startswith("import:") and abs(s["final_state"]["t_k"]-2224.804) < 0.05), {
                "solver_species_count":len(a["names"]), "origins":origins, "vinylidene":r["vinylidene"],
                "temperature_k":s["final_state"]["t_k"],"pressure_pa":s["final_state"]["p_pa"],
                "native_hash":s["catalog_hash"],"merged_hash":a["merge_hash"],"saved":r["saved"],
            }

def offline():
    before = receipt("mixed")["result"]
    r = receipt("offline")
    after = r["result"]
    doc = read(out / "verify_mixed.gaseq.json")
    provenance = doc["catalog_provenance"]["species_provenance"]
    h2 = next((p for p in provenance if p["species_key"] == "H2"), {})
    snapshot = h2.get("snapshot", {})
    count = len(snapshot.get("coeffs_low", [])) + len(snapshot.get("coeffs_high", []))
    return (doc["schema_version"] == "2.0" and r["opened"]["schema_version"] == "2.0" and
            r["opened"]["ok"] and after["ok"] and before["catalog_hash"] == after["catalog_hash"] and
            before["final_state"]["t_k"] == after["final_state"]["t_k"] and count == 14), {
            "schema":r["opened"]["schema_version"],"h2_coefficients":count,
            "native_hash":after["catalog_hash"],"temperature_k":after["final_state"]["t_k"],
            "pressure_pa":after["final_state"]["p_pa"],"fresh_process_without_import":True,
        }

def legacy():
    r = receipt("legacy")
    original = read(legacy_file)
    upgraded = read(out / "verify_legacy_upgraded.gaseq.json")
    changed = [key for key in original if upgraded.get(key) != original[key]]
    return (r["opened"]["ok"] and r["opened"]["schema_version"] == "1.0" and r["result"]["ok"] and
            r["upgraded"]["ok"] and upgraded["schema_version"] == "2.0" and
            set(changed) <= {"schema_version","catalog_hash"}), {
                "input_schema":original["schema_version"], "output_schema":upgraded["schema_version"],
                "changed_legacy_fields":changed, "temperature_k":r["result"]["final_state"]["t_k"],
            }

def alignment():
    grid = {f"{lang}_{scale}":receipt(f"v1_{lang}_{scale}") for lang in ("en","zh") for scale in (100,150,200)}
    fields = ("reactants_X","products_X","products_ppm","props_left","props_right")
    max_css = max(m["alignment"][f] for m in grid.values() for f in fields)
    max_pixels = max(m["alignment"][f]*m["alignment"]["dpr"] for m in grid.values() for f in fields)
    pass_grid = all(m["ok"] and m["lang"] == key[:2] and m["alignment"]["dpr"] == int(key[3:])/100
                    and not m["figure"]["header_overflow"] and not m["figure"]["strip_overflow"]
                    and (m["figure"]["svg_rendered"] if not key.endswith("_200")
                         else m["figure"]["figure_mode"] in {"full","compact","collapsed"})
                    for key,m in grid.items())
    return pass_grid and max_pixels <= 1, {"css_px":max_css,"physical_px":max_pixels,"samples":{
        key:{"alignment":m["alignment"],"figure":m["figure"]} for key,m in grid.items()}}

def package():
    p = read(out / "portable_imports.json")
    return (p["exe_sha256"].lower() == sha and p["private_dll_count"] == 36 and p["debug_crt_hits"] == 0 and
            p["missing_imports"] == 0 and not p["sdk_hash_mismatches"] and not p["unexpected_local_files"] and
            lock_sha == locked), {**{k:v for k,v in p.items() if k!="binaries"}, "root_lock_sha256":lock_sha}

def screens():
    names = ["v1_zh_dark_b05_mol","v1_zh_dark_graphite_d03","v1_zh_dark_shock_e05b","v1_zh_dark_cj_f04",
             "v1_zh_dark_db_conflict","v1_zh_light_db_conflict"]
    records = {}
    for name in names:
        receipt(name)
        meta = read(out / f"capture_{name}.json")
        png = (out / f"{name}.png").read_bytes()
        meta["png_size"] = [int.from_bytes(png[16:20],"big"), int.from_bytes(png[20:24],"big")]
        meta["png_sha256"] = hashlib.sha256(png).hexdigest()
        records[name] = meta
    return all(m["png_size"] == [1280,800] and m["webview_dpr"] == 1.5 and m["capture_api"].startswith("PrintWindow")
               for m in records.values()), records

checks = {"B05_HP":b05,"SV_CR10":sv,"D03_graphite":graphite,"E05b_shock":shock,"E05_sub_CJ_EN_ZH":sub_cj,
          "F04_CJ":cj,"DB_conflict_Dark_Light":db_visual,"multi_DB_hot_load":mixed,"schema_2_offline":offline,
          "schema_1_upgrade":legacy,"bilingual_DPR":alignment,"portable_integrity":package,"screenshots":screens}
for name, test in checks.items():
    check(name,test)
scan = read(out / "section08_scan.json")
rows["section_08_static"] = {"pass":all(scan[k]==0 for k in ("COLOR_HITS","URL_HITS","EMOJI_HITS")), "observed":scan}
status = "PASS" if all(row["pass"] for row in rows.values()) else "FAIL"
(out / "verify_v1_matrix.json").write_text(
    json.dumps({"status":status,"exe_sha256":sha.upper(),"checks":rows},ensure_ascii=False,indent=2), encoding="utf-8")
for name,row in rows.items():
    print(f'{"PASS" if row["pass"] else "FAIL"} {name} {row.get("error","")}')
raise SystemExit(status != "PASS")

