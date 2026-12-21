import json
from pathlib import Path

out = Path(__file__).resolve().parent
matrix = json.loads((out / "verify_v1_matrix.json").read_bytes())
checks = matrix["checks"]

def obs(key):
    return checks[key].get("observed", {})

def fmt(value, digits=5):
    return "—" if value is None else f"{value:.{digits}f}"

def science(key):
    data = obs(key)
    return data, data.get("advanced") or {}

d03, g = science("D03_graphite")
e05b, shock = science("E05b_shock")
f04, cj = science("F04_CJ")
inc, refl = shock.get("incident", {}), shock.get("reflected", {})
mx, off, old = map(obs, ("multi_DB_hot_load","schema_2_offline","schema_1_upgrade"))
alignment, package = map(obs, ("bilingual_DPR","portable_integrity"))
screens = obs("screenshots")
b05 = obs("B05_HP")
sv = obs("SV_CR10")
e05 = obs("E05_sub_CJ_EN_ZH")
def ref_bar(data, field):
    return data[field]/1e5 if field in data else None

def max_res(values):
    return max((abs(r["residual_kmol"]) for r in values), default=float("nan"))

def lab(key):
    return "PASS" if checks[key]["pass"] else "FAIL"

path = out / "w10_ui_v1_report.md"
content = f"""# W10-UI-V1｜Gaseq-RS v1.0.0 桌面端候选

**验收状态 HOLD。** 便携包已生成。W10 自动验证矩阵为 **{matrix["status"]}**。六张截图均来自 Win11 实机的 Tauri 窗口，WebView2 DPR 为 1.50，Windows 窗口原生 DPI 实测为 96。原生系统 150% DPI 复验仍缺。锁定的 Cantera 构建脚本还产生四条 SDK 取证级 Cargo warning，因此严格的 `0 warnings` 门未过。

- 便携目录 `E:\\gaseq-rust\\gaseq-rs\\evidence\\w10\\portable_stage\\`
- EXE SHA-256 `{matrix["exe_sha256"]}`
- 根 `Cargo.lock` 操作前后 SHA-256 相同，均为 `{package.get("root_lock_sha256", "待核对")}`。本工单源文件改动位于独立桌面 workspace，其 lockfile 增加现有路径依赖 `gaseq-thermo-db`，没有新增外部 crate。
- Windows 11 build 26200、Cantera 3.2.0、Rust 1.85.0、MSVC v143。执行独立 workspace 的 `cargo build --release --locked --offline` 成功。Rust 编译器诊断为 0 条 warning。四条 Cargo warning 来自只读后端的 SDK 头文件、导入库、共享库和编译器取证。见 [build.log](build.log)。
- `dumpbin /dependents` 复查 EXE 和 36 个私有 DLL。Debug CRT {package.get("debug_crt_hits", "—")}、未解析导入 {package.get("missing_imports", "—")}，36 个 DLL 与固定 Windows SDK 对应文件 SHA-256 一致。便携目录递归扫描得到 0 个 `burcat*` 文件。C3Mech 清洗数据、隔离数据和 CC-BY-4.0 归属文件随包分发，W9 清单固定的上游版本为 V4.2.0-rc.3。见 [依赖回执](portable_imports.json) 和 [便携包哈希清单](portable_sha256.txt)。

## Windows 实测矩阵

| 用例 | 结果 | 实测 |
|---|---|---|
| B05 HP | {lab("B05_HP")} | T₂ {fmt(b05.get("t2_k"), 4)} K，P₂ {fmt(b05.get("p2_bar"), 4)} bar，CH₄ SVG 已渲染 |
| SV，CR=10 | {lab("SV_CR10")} | T₂ {fmt(sv.get("t2_k"), 4)} K，P₂ {fmt(sv.get("p2_bar"), 5)} bar |
| D03 HP 石墨 | {lab("D03_graphite")} | T₂ {fmt(d03.get("t2_k"), 5)} K，X(C(gr)) {fmt(g.get("x"), 8)}，Y(C(gr)) {fmt(g.get("y"), 8)}，最大元素残差 {max_res(d03.get("element_balances",[])):.3e} kmol |
| E05b 平衡波 | {lab("E05b_shock")} | 入射 T₂ {fmt(inc.get("t_k"), 3)} K、P₂ {fmt(ref_bar(inc,"p_pa"), 6)} bar、ρ₂ {fmt(inc.get("rho_kg_m3"), 6)} kg/m³、u₂ {fmt(inc.get("u_wave_m_s"), 3)} m/s、M₂ {fmt(inc.get("mach"), 5)}。反射 T₅ {fmt(refl.get("t_k"), 3)} K、P₅ {fmt(ref_bar(refl,"p_pa"), 6)} bar、ρ₅ {fmt(refl.get("rho_kg_m3"), 6)} kg/m³ |
| E05 亚 CJ | {lab("E05_sub_CJ_EN_ZH")} | 两种语言均显示 `NoPhysicalBranch` 和 `u₁ < D_CJ`，实测提示随原始回执保存 |
| F04 CJ | {lab("F04_CJ")} | D_CJ {fmt(cj.get("d_cj_m_s"), 4)} m/s、P_CJ {fmt(ref_bar(cj,"p_cj_pa"), 5)} bar、T_CJ {fmt(cj.get("t_cj_k"), 4)} K、Γₛ {fmt(cj.get("gamma_s_cj"), 5)}、a_eq {fmt(cj.get("a_eq_cj_m_s"), 4)} m/s，声速切点残差 {cj.get("sonic_rel_err", float("nan")):.3e} |
| 多库热加载 | {lab("multi_DB_hot_load")} | CH₄ 来自 C3Mech，H₂ 来自本地导入。C2H2 Vinylidene 独立键检查见矩阵。Cantera HP 实测 {fmt(mx.get("temperature_k"), 6)} K、{fmt(ref_bar(mx,"pressure_pa"), 5)} bar |
| schema 2.0 | {lab("schema_2_offline")} | 新进程未指定本地导入路径，恢复 H₂ 的 {off.get("h2_coefficients", "—")} 个系数，以相同 YAML 哈希和温度重算 |
| schema 1.0 | {lab("schema_1_upgrade")} | 打开 W6 原件并重算，另存 schema 2.0。原始字段变化见矩阵，原件只读 |
| 双主题冲突工作台 | {lab("DB_conflict_Dark_Light")} | CH₄ 四个内置来源，Cp/R 和相对基准 Δ 曲线各一个原生 SVG |

[完整验证矩阵](verify_v1_matrix.json)包含原始回执和截图哈希。混合算例的导入来源从 W9 路径只读加载。`verify_mixed.gaseq.json` 含离线项目快照，仅存于验收证据目录。

## 截图复核

六张图均为 Win32 `PrintWindow(PW_CLIENTONLY | PW_RENDERFULLCONTENT)` 原图，PNG 尺寸为 **1280×800**。在这一物理客户区内，DPR 1.50 对应 WebView 约 854×534 CSS px。逐张复核列标题、工况带、数字、曲线轴、单位及中文标签。工况带和标题栏均完整，表格尾部经各自滚动区访问。

| 原图 | 视觉复查 |
|---|---|
| [v1_zh_dark_b05_mol.png](v1_zh_dark_b05_mol.png) | 默认深色 B05。CH₄ 紧凑分子 SVG 完整，输入、产物和十行物性可经原表滚动访问 |
| [v1_zh_dark_graphite_d03.png](v1_zh_dark_graphite_d03.png) | 已析碳、凝聚相摩尔及质量分数、C/H/O 残差在可见区。CH₄ 清晰 |
| [v1_zh_dark_shock_e05b.png](v1_zh_dark_shock_e05b.png) | 入射与反射两列完整，三项守恒残差可读，H₂ 分子图清晰 |
| [v1_zh_dark_cj_f04.png](v1_zh_dark_cj_f04.png) | D_CJ、P_CJ、T_CJ 和声速切点残差可读，CH₄ 清晰 |
| [v1_zh_dark_db_conflict.png](v1_zh_dark_db_conflict.png) | CH₄ 选中，许可、优先级、基准、两幅 SVG 及轴标签可见 |
| [v1_zh_light_db_conflict.png](v1_zh_light_db_conflict.png) | 同一组来源和选中状态，浅色曲线和轴标签完整 |

## §08 红线和测试范围

| 项目 | 结果 |
|---|---|
| 38 px 自绘无边框 Win11 Mica 标题、32 px 工况带、三页签和双栏 | 实机 B05 验证。各内置物种图继续使用 W6 审定结构 |
| 裸色、远程加载、emoji | `COLOR_HITS=0`、`URL_HITS=0`、`EMOJI_HITS=0`。[扫描回执](section08_scan.json)。Burcat 下载地址为纯文本 |
| 五列小数点 | EN/中文 × 100/150/200% WebView DPR，整组最大列内极差 {alignment.get("css_px","—")} CSS px / {alignment.get("physical_px","—")} 物理 px |
| 工况带与表格 | 六组对齐测量同时检查标题和工况带横向溢出。100% / 150% 保留分子 SVG，200% 的 640×400 CSS px 客户区延续 W6 的自动折叠。两主题冲突页独立测量横向溢出 |
| 表和模板基线 | 沿用 W6 的表格、分子结构、主题 token 和 SVG 图标。热力学库使用新增的紧凑筛选、源优先级与对比曲线 |
| 平台与辅助验收 | Windows 原生 150% 缩放、贴靠和跨屏、双平台键盘、IME、高对比、色差比、全量 W6 滚动时序和采样压力测试未重新取证 |

热力学库可浏览完整合并结果。Cantera 平衡求解使用 NASA-22 基准候选和当前进料的可用中性气相子集，目的是保留现有求解器的元素与温区范围。来源仲裁、隔离开关和 NASA-7 录入校验调用 W9 核心；本轮实机矩阵覆盖冲突页、来源覆盖、混合求解和项目往返。原生文件选择器和 CRUD 的逐项点击验收未单独取证。石墨使用锁定 NASA-23 目录，支持 TP 和等压 HP。

## 启动

```powershell
& 'E:\\gaseq-rust\\gaseq-rs\\evidence\\w10\\w10_ui_v1\\run_gaseq_desktop.ps1' -Lang zh
```

同一便携 EXE 的中文 B05 采集记录在隔离 Conda/SDK 的 PATH 下，窗口出现用时 {fmt(screens.get("v1_zh_dark_b05_mol",{}).get("window_seconds"),2)} 秒，完成首帧求解用时 {fmt(screens.get("v1_zh_dark_b05_mol",{}).get("ready_seconds"),2)} 秒。该用时为本机测量。

复现顺序为 `build.cmd build --release --locked --offline`、`stage_portable.ps1`、`verify_dlls.ps1`、`python -B scan_section08.py`、`python -B capture_v1.py`、`python -B verify_v1_matrix.py`。所有证据脚本均位于本报告同目录。
"""
path.write_text(content, encoding="utf-8")

