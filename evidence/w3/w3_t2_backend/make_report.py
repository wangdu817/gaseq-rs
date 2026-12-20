"""Recompute W3-T2 review tables from full per-card and offline loader receipts."""
from collections import Counter
import hashlib
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parent
VM = ROOT / "linux_evidence"


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def dump(path, data):
    path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def sha(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def table(headers, rows):
    return "\n".join([
        "| " + " | ".join(headers) + " |",
        "| " + " | ".join("---" for _ in headers) + " |",
        *["| " + " | ".join(str(v) for v in row) + " |" for row in rows],
    ])


def st(x, digits=5):
    return "—" if x is None else f"{x:.{digits}f}"


def sci(x):
    return "—" if x is None else f"{x:.4e}"


def frac(cards, group):
    subset = [c for c in cards.values() if c["group"] == group]
    return f"{sum(c['status'] == 'PASS' for c in subset)}/{len(subset)}"


def elf_receipt(label):
    prefix = VM / f"linux17_{label}"
    hashes = {}
    for row in prefix.with_name(prefix.name + "_hashes.txt").read_text().splitlines():
        digest, file = row.split(maxsplit=1)
        hashes[file] = digest
    closure = prefix.with_name(prefix.name + "_clean_ldd.log").read_text()
    runpath = prefix.with_name(prefix.name + "_readelf.log").read_text()
    assert "[$ORIGIN/lib]" in runpath and "(RPATH)" not in runpath
    assert "not found" not in closure and "/envs/" not in closure
    for name in ["libcantera.so.3", "libstdc++.so.6", "libgcc_s.so.1", "libblas.so.3"]:
        assert f"/lib/{name} " in closure and "lib/" + name in hashes
    private = sum(key.startswith("lib/") for key in hashes)
    assert private == 36, private
    locale_env = {"LANG": "zh_CN.UTF-8", "LC_ALL": "zh_CN.UTF-8"} if label == "zh" else {}
    environ = {"PATH": "/usr/bin:/bin", **locale_env}
    launch = "env -i " + " ".join(f"{k}={v}" for k, v in environ.items()) + " ./gaseq-qual"
    return {
        "command": launch, "environment": environ,
        "platform": (VM / "linux_platform.txt").read_text().splitlines(),
        "exit_code": int(prefix.with_suffix(".exit").read_text()),
        "stderr": prefix.with_suffix(".stderr").read_text(),
        "runpath": "$ORIGIN/lib",
        "private_library_count": private, "clean_ldd": closure.splitlines(),
        "staged_sha256": hashes, "result": load(prefix.with_suffix(".stdout")),
    }


win = load(ROOT / "win17_qual_receipt.json")
lin = elf_receipt("qual")
zh = elf_receipt("zh")
dump(ROOT / "win_qual_receipt.json", win)
dump(ROOT / "linux_qual_receipt.json", {**lin, "zh_CN_UTF-8_replay": {
    "command": zh["command"], "environment": zh["environment"], "exit_code": zh["exit_code"],
    "stderr": zh["stderr"], "staged_sha256": zh["staged_sha256"],
    "result_equals_clean_except_locale": (
        {k:v for k,v in zh["result"].items() if k not in ("lang_env", "numeric_locale_env")}
        == {k:v for k,v in lin["result"].items() if k not in ("lang_env", "numeric_locale_env")}
    ),
    "result": zh["result"],
}})

wr, lr, zr = [r["result"] for r in (win, lin, zh)]
assert all(r["input_sha256"] == wr["input_sha256"] for r in (lr, zr))
assert all(r["version"] == "3.2.0" for r in (wr, lr, zr))
w, l, z = [{c["id"]: c for c in r["cards"]} for r in (wr, lr, zr)]
assert w.keys() == l.keys() == z.keys()
baseline_errors = []
audit_errors = []
matches = Counter()
for name, x in w.items():
    y = l[name]
    matches[x["group"]] += int(x["status"] == y["status"] == z[name]["status"] == "PASS")
    if x["group"] == "B":
        baseline_errors.extend((platform, name, c.get("delta_T_K"), c.get("relative_P"),
            c.get("relative_rho"), c.get("max_X"), c.get("max_trace_log10_X"), c.get("P_gate_applicable", False))
            for platform, c in (("Win",x),("Linux",y)))
    for endpoint in ("state", "initial", "reverse"):
        left, right = x.get(endpoint),y.get(endpoint)
        if left and right:
            dt = abs(left["T_K"]-right["T_K"])
            dp = abs(left["P_Pa"]/right["P_Pa"]-1)
            dx = max(abs(left["X"].get(k,0)-right["X"].get(k,0)) for k in left["X"].keys()|right["X"].keys())
            audit_errors.append((name,endpoint,dt,dp,dx))


def maxima(items, columns):
    return [max((row[i], *row[:2]) for row in items if row[i] is not None) for i in columns]


baseline_maxima = maxima(baseline_errors, (2, 4, 5, 6))
uv_maximum = maxima([r for r in baseline_errors if r[-1]], (3,))[0]
cross = maxima(audit_errors, (2,3,4))
cross_final = maxima([row for row in audit_errors if row[1] == "state"], (2,3,4))
report_rows = []
for name, x in w.items():
    if x["group"] != "B":
        continue
    y = l[name]
    ref = x.get("reference", {})
    sw, sl = x.get("state", {}), y.get("state", {})
    report_rows.append([
        name, x.get("reference_card","").rsplit("_",1)[-1].replace("TP2000K","TP"),
        st(ref.get("T_K"),3), st(sw.get("T_K"),5), st(sl.get("T_K"),5),
        st(x.get("delta_T_K")), st(y.get("delta_T_K")),
        st(ref.get("P_Pa"),1), st(sw.get("P_Pa"),2), st(sl.get("P_Pa"),2),
        st(ref.get("rho_kg_m3"),6), st(sw.get("rho_kg_m3"),7), st(sl.get("rho_kg_m3"),7),
        sci(x.get("relative_rho")), sci(y.get("relative_rho")),
        sci(max(x.get("max_X",0),y.get("max_X",0))),
        sci(max(x.get("max_trace_log10_X",0),y.get("max_trace_log10_X",0))),
        f'{x["status"]}/{y["status"]}',
    ])

smoke = []
regression_pass = True
for platform in ("Windows","Linux"):
    for profile in ("17","20"):
        if platform == "Windows":
            receipt = load(ROOT / f"win{profile}-smoke-final" / "offline_smoke_receipt.json")
            result = json.loads(receipt["stdout"])
            ok = receipt["status"] == "PASS" and receipt["exit_code"] == 0
            evidence = f"[PE 与实载模块](win{profile}-smoke-final/offline_smoke_receipt.json)"
        else:
            prefix = VM / f"linux{profile}_smoke"
            result = load(prefix.with_suffix(".stdout"))
            ok = (int(prefix.with_suffix(".exit").read_text()) == 0
                and not prefix.with_suffix(".stderr").read_text())
            evidence = f"[ELF 与清洁运行](linux_evidence/linux{profile}_smoke_clean_ldd.log)"
        ok &= (result["status"] == "pass" and result["cantera"]["version"] == "3.2.0"
               and result["create_destroy_cycles"] == 100
               and all(result[k]["kind"] == "InvalidInput" for k in
                       ["invalid_phase","invalid_feed","invalid_bridge_input"]))
        regression_pass &= ok
        smoke.append((platform, f"ct32-{'prod' if profile == '17' else 'cxx20'}",
                      "PASS" if ok else "FAIL", result["create_destroy_cycles"], evidence))
for platform, file in [
    ("Windows", ROOT/"win_g0_pure_final.log"),
    ("Linux", VM/"linux_g0_pure.log"),
]:
    counters = re.findall(r"test result: (ok|FAILED)\. (\d+) passed; (\d+) failed", file.read_text(encoding="utf-8-sig"))
    passed = sum(int(ok) for _,ok,_ in counters)
    failed = sum(int(f) for _,_,f in counters)
    result = passed == 28 and failed == 0 and all(status == "ok" for status,*_ in counters)
    regression_pass &= result
    smoke.append((platform,"G0-pure","PASS" if result else "FAIL",f"{passed} 通过，{failed} 失败",
                  f"[原始输出]({file.relative_to(ROOT).as_posix()})"))

bad = [(platform, c["id"], c["status"], c.get("error","")) for platform, cards in
       (("Windows",w),("Linux",l),("Linux zh_CN",z)) for c in cards.values() if c["status"] != "PASS"]
environment_ok = (win["module_gate"] and not win["stderr"] and not lin["stderr"] and not zh["stderr"]
    and win["exit_code"] == lin["exit_code"] == zh["exit_code"] == 0)
overall = "PASS" if not bad and environment_ok and regression_pass else "HOLD"
win_exe = next(e["sha256"] for e in win["staged_hashes"] if e["name"] == "gaseq-qual.exe")
win_dll = next(e["sha256"] for e in win["staged_hashes"] if e["name"] == "cantera_shared.dll")
assert win_exe == sha(Path(win["workdir"])/"gaseq-qual.exe")
assert win_dll == sha(Path(win["workdir"])/"cantera_shared.dll")
assert lin["staged_sha256"]["gaseq-qual"] == zh["staged_sha256"]["gaseq-qual"]

text = [f"""# W3-T2 Cantera 3.2.0 多物种后端资格报告

**{overall}** · Cantera 3.2.0/C++17。Windows 11 与 Ubuntu 22.04.5 LTS 各执行 {len(w)} 张资格卡。Linux 同一产物另行在显式 `zh_CN.UTF-8` 环境回放。

{table(["资格组","Windows","Linux 最小环境","Linux zh_CN"], [(title,frac(w,group),frac(l,group),frac(z,group)) for group,title in [("B","NASA CEA B"),("C","子集及往返 C"),("He","He 扩展"),("CR10","SV，CR=10"),("D1","§7.3 零碳"),("D2","§7.3 TV 和石墨正例")]])}

资格入口通过 `gaseq-app` 调用冻结的 `solve_problem`，并使用 `audit_state` 复核 NASA7、元素、总质量、归一化、EOS、H−PV、目标与稳定性。原生工作态每次独立构造，资格回执记录自足热力学 YAML 的 SHA-256。生产路径使用 VCS，参数为 `1e-9/50000/100/0`，受拒绝的估计模式和 TV 体积故障有独立路径记录。单气相低温等熵末态出现一维元素势欠秩时，以原始库存投影和精确 NASA7 标准化学势补全该方向，复算痕量、重新审计状态，并逐物种验证 `|Δμ/RT|≤1e-6`。He 的同库参考由独立 Python VCS TP 和 SciPy Brent 生成。

[Windows 逐卡回执](win_qual_receipt.json) · [Linux 双 locale 逐卡回执](linux_qual_receipt.json) · [输入准备脚本](prepare_inputs.py)

## B 组 · 外部 NASA Glenn FCEA2 同数据参考

CEA SHA-256 `{wr['CEA_sha256']}`。压力输入 1/10 bar，B16 为 101325 Pa。甲烷空气使用 `O2:N2=1:3.76`。每点的每物种参照、分档与误差均见两个平台的 JSON。下表温度单位 K、压力 Pa、密度 kg/m³。ΔX 和微量 Δlog₁₀X 取平台较大值。

{table(["卡","对","CEA T","Win T","Linux T","Win ΔT","Linux ΔT","CEA P","Win P","Linux P","CEA ρ","Win ρ","Linux ρ","Win 相对 Δρ","Linux 相对 Δρ","最大 ΔX","最大微量 Δlog₁₀X","门"], report_rows)}

| 最大差 | 数值 | 平台及卡 |
| --- | --- | --- |
| ΔT | {sci(baseline_maxima[0][0])} K | {baseline_maxima[0][1]} {baseline_maxima[0][2]} |
| UV 相对 ΔP | {sci(uv_maximum[0])} | {uv_maximum[1]} {uv_maximum[2]} |
| 相对 Δρ | {sci(baseline_maxima[1][0])} | {baseline_maxima[1][1]} {baseline_maxima[1][2]} |
| ΔX | {sci(baseline_maxima[2][0])} | {baseline_maxima[2][1]} {baseline_maxima[2][2]} |
| 微量 Δlog₁₀X | {sci(baseline_maxima[3][0])} | {baseline_maxima[3][1]} {baseline_maxima[3][2]} |

## C 组

"""]

def c_summary(c):
    if "certificate" in c:
        p = c["certificate"]
        return f"`y={p['y']}`，`Aᵀy={p['A_transpose_y']}`，`bᵀy={p['b_dot_y']}`"
    if c.get("error_kind"):
        return c["error_kind"] + " · " + c.get("message","")
    v = c.get("state")
    if not v:
        return c.get("error","")
    if c.get("roundtrip_relative_T") is not None:
        return f"T={st(v['T_K'])} K，返回相对 ΔT={sci(c['roundtrip_relative_T'])}，ΔP={sci(c['roundtrip_relative_P'])}"
    if c.get("reference_T_K"):
        return f"T={st(v['T_K'],7)} K，外部定组成根 ΔT={sci(c['delta_T_K'])} K"
    if c.get("reference_card"):
        return f"ΔT/T={sci(c['relative_T'])}，ΔP/P={sci(c['relative_P'])}，Δρ/ρ={sci(c['relative_rho'])}，ΔX={sci(c['max_main_X'])}"
    return f"T={st(v['T_K'])} K"

text.append(table(["卡","Windows","Linux","门"], [
    (name,c_summary(w[name]),c_summary(l[name]),f"{w[name]['status']}/{l[name]['status']}")
    for name in w if w[name]["group"] == "C"]))

text.append("""## He 扩展

两种配方均以 300 K、101325 Pa 开始。表中 `max ΔY_He` 为两个平台较大值。气相库存与质量分率分别复核，Ar 与 He 使用独立元素和物种 ID。
""")

def he_row(id):
    a,b = w[id],l[id]
    x,y = a.get("state",{}),b.get("state",{})
    if "certificate" in a:
        p = a["certificate"]
        msg = f"`y={p['y']}`，`bᵀy={p['b_dot_y']}`"
    elif "relative_T" in a and "relative_T" in b:
        msg = f"max ΔT/T={sci(max(a['relative_T'],b['relative_T']))}，max ΔXₘₐⱼ={sci(max(a['max_main_X'],b['max_main_X']))}"
    else:
        msg = a.get("error","库存独立检查")
    return id, st(x.get("T_K")), st(y.get("T_K")), st(x.get("P_Pa"),5), st(y.get("P_Pa"),5), sci(max(a.get("delta_Y_He",0),b.get("delta_Y_He",0))) if "delta_Y_He" in a else "—", msg, f"{a['status']}/{b['status']}"

text.append(table(["卡","Win T/K","Linux T/K","Win P/Pa","Linux P/Pa","max ΔY_He","参考或证书","门"],
                  [he_row(id) for id in w if w[id]["group"] == "He"]))

text.append("""## SV 压缩比 10

来流为 CH4/O2/N2 = 1/2/7.52，298.15 K、1 bar。定 γ 对照以初态 `cp/cv` 为常数。平衡回程以同一元素、同一初始熵及原比容直接求出的平衡态为 T/P 比较基准。初始来流未反应，回程达到该比容后的平衡组成有变化。
""")
cr_rows = []
for id in ("CR10-Frozen","CR10-Equilibrium"):
    for platform, d in (("Windows",w),("Linux",l)):
        c=d[id]
        if "state" not in c:
            cr_rows.append((id,platform,"—","—","—","—","—","—","—",c["status"]))
            continue
        gamma=c.get("constant_gamma") or {}
        eg=c.get("equilibrium_at_v1") or {}
        cr_rows.append((id,platform,st(c["state"]["T_K"],7),st(c["state"]["P_Pa"],4),sci(c["forward_entropy_abs"]),
            sci(c["roundtrip_relative_v"]),st(c["reverse"]["T_K"],7),st(c["reverse"]["P_Pa"],4),
            f"定 γ T/P={st(gamma.get('T_K'),7)} K / {st(gamma.get('P_Pa'),4)} Pa，ΔT={st(gamma.get('variable_cp_minus_constant_gamma_T_K'),7)} K" if gamma else
            f"平衡基准 ΔT/T={sci(eg.get('relative_T'))}，ΔP/P={sci(eg.get('relative_P'))}",c["status"]))
text.append(table(["卡","平台","压缩 T/K","压缩 P/Pa","绝对 Δs","返回相对 Δv","返回 T/K","返回 P/Pa","对照","门"], cr_rows))

text.append("""## §7.3 原始缺陷与生产保护

原始反例在独立子进程运行。诊断 2 将隔离运行测出的 Gibbs TV 体积比送入生产使用的同一体积门，受拒后由生产 `ln P` TP 根恢复。另列原始 VCS 和正常预算新会话。原始内核的预期 FAIL 保留在各平台回执中。
""")
d_rows = []
for id in w:
    for platform, cards in (("Windows",w),("Linux",l)):
        c = cards[id]
        if c["group"] == "D1":
            d = c["protected"]
            d_rows.append((id,platform, "原始 VCS "+c["raw"]["kernel_status"],
                "P 误差 "+sci(d.get("relative_p")) if "-TP-" in id else "v 误差 "+sci(d.get("relative_v")),
                "固碳 "+str(d.get("solid_kmol","—"))+" kmol，气相对照 ΔX "+sci(d.get("gas_only_max_abs_X")), c["status"]))
        if c["group"] == "D2" and "raw_gibbs" in c:
            d_rows.append((id,platform,"Gibbs 相对漂移 "+sci(c["raw_gibbs"].get("relative_volume_drift"))
                +"，VCS "+sci(c["raw_vcs"].get("relative_volume_drift")),
                "TP 恢复相对 Δv "+sci(c["protected_replay_of_rejected_Gibbs_volume"].get("relative_v")),
                "新会话相对 Δv "+sci(c["protected_new_session_normal_budget"].get("relative_v")), c["status"]))
        elif id=="D2-graphite-rich":
            d_rows.append((id,platform,"富燃正例","1200 K / 101325 Pa","固碳 "+sci(c.get("solid_kmol"))+" kmol",c["status"]))
text.append(table(["卡","平台","原始观测","生产复算","对照","门"], d_rows))

text.append(f"""## 跨平台差与清洁环境

{table(["比较范围","max |ΔT|/K","max |ΔP/P|","max |ΔX|"], [
    ("各卡终态",*(sci(m[0])+"（"+m[1]+"）" for m in cross_final)),
    ("各卡初态、终态及回程",*(sci(m[0])+"（"+m[1]+"）" for m in cross)),
])}

Windows 为 {win["os"]["Caption"]}，build {win["os"]["BuildNumber"]}，MSVC 14.44.35207、SDK 10.0.26100.0，Rust 1.85.0。Windows 进程 PATH 仅 Windows 和 System32，验证了 {len(win["loaded_modules"])} 个实载模块及私有 Cantera DLL 的哈希。Linux 为 Ubuntu 22.04.5 LTS，VM 默认 `zh_CN.UTF-8`。Release 以 `--locked --offline` 构建，`RUNPATH=$ORIGIN/lib` 暂存 36 个私有 SO。首轮按 `env -i PATH=/usr/bin:/bin ./gaseq-qual` 运行。第二轮显式带 `LANG=zh_CN.UTF-8 LC_ALL=zh_CN.UTF-8`，验证 locale 影响。

{table(["产物","SHA-256"], [
    ("Windows gaseq-qual.exe",win_exe),("Windows cantera_shared.dll",win_dll),
    ("Linux gaseq-qual",lin["staged_sha256"]["gaseq-qual"]),
    ("Linux libcantera.so.3",lin["staged_sha256"]["lib/libcantera.so.3"]),
    ("Linux libstdc++.so.6",lin["staged_sha256"]["lib/libstdc++.so.6"]),
    ("Linux libgcc_s.so.1",lin["staged_sha256"]["lib/libgcc_s.so.1"]),
    ("Linux libblas.so.3",lin["staged_sha256"]["lib/libblas.so.3"]),
    ("同步源码快照 tar",sha(ROOT/"qualification_source_final.tar")),
])}

[Windows 工具链](win_compilers.txt) · [Linux 平台](linux_evidence/linux_platform.txt) · [Linux 清洁 loader](linux_evidence/linux17_qual_clean_ldd.log) · [Linux 私有库 SHA-256](linux_evidence/linux17_qual_hashes.txt)

## 冒烟与纯 Rust 回归

{table(["平台","构建/门","结果","重复构造析构或用例数","回执"],smoke)}

{("项目验收卡及交付回归均通过。预期的原始 Cantera VCS 零库存异常与 Gibbs TV 体积漂移保留为内核 FAIL。" if overall == "PASS" else "存在未通过的验收项。")}

本次资格覆盖两个 Cantera 3.2 构建配置。4.0 SDK 的隔离迁移资格另属 §7.3 探针工作。
""")
if bad:
    text.append(table(["平台","卡","状态","错误"],bad))
report = ROOT/"w3_t2_backend_report.md"
report.write_text("\n\n".join(text)+"\n",encoding="utf-8")
summary = {
    "status": overall, "win": dict(Counter(c["status"] for c in w.values())),
    "linux": dict(Counter(c["status"] for c in l.values())),
    "linux_zh": dict(Counter(c["status"] for c in z.values())),
    "pass_on_all_by_group": dict(matches), "max_CEA_delta_T": baseline_maxima[0], "max_CEA_UV_relative_P": uv_maximum,
    "max_CEA_relative_rho": baseline_maxima[1], "max_CEA_X": baseline_maxima[2],
    "max_CEA_trace_log": baseline_maxima[3], "max_cross_platform_all_endpoints": cross,
    "max_cross_platform_final": cross_final, "nonpassing": bad,
}
dump(ROOT/"w3_t2_summary.json",summary)
print(json.dumps(summary,indent=2))