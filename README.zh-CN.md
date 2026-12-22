[English](README.md) | [简体中文](README.zh-CN.md)

# Gaseq-RS

**基于 Rust + Cantera 3.2.0 的高精度、离线优先燃烧与化学平衡桌面工作台。**

[![Version](https://img.shields.io/badge/version-v1.0.1-blue.svg)](#)
[![License](https://img.shields.io/badge/license-BSD--3--Clause-green.svg)](LICENSE)
[![Cantera](https://img.shields.io/badge/engine-Cantera%203.2.0-orange.svg)](https://cantera.org/)
[![Platform](https://img.shields.io/badge/platform-Windows%2011%20%7C%20Ubuntu%2022.04-lightgrey.svg)](#从源码构建)
[![Offline](https://img.shields.io/badge/runtime-离线优先-teal.svg)](#快速开始与离线安装)

Gaseq-RS 以现代 Rust 架构重构经典气相化学平衡工作流，内置确定性 **Cantera 3.2.0** VCS 求解器、纯 Rust 零外部依赖多热力学库引擎（`gaseq-thermo-db`）、带完整溯源快照的项目文件（`schema 2.0`），以及支持中英双语切换与 Windows 11 Mica 暗/亮双主题的原生桌面界面。

---

## v1.0.1 更新内容

- 默认启用 C3Mech V4.2.0 热力学库，并将元素符号 `AR`、`HE` 规范为 `Ar`、`He`。
- **设置 Φ** 支持多燃料及热力学库中的任意物种。确认物种角色后，可选择按组缩放燃料或氧化剂，并保持组内比例。可载入 9 个示例混合物，通过可搜索的反应物组合框查找物种。
- 悬停在平衡模式上可查看说明。**物种**页面重做了热力学图表，并提供单点计算器。温度扫描默认范围为 **300–1000 K**。
- **复制全部**、**复制物性**和**复制产物**共用去重后的 TSV 输出逻辑，产物行包含 `mass_fraction`。
- Windows 版可通过 WinHTTP 查询 GitHub Releases。求解和热力学库可离线使用。安装版下载更新后，先用 `SHA256SUMS.txt` 验证安装器再运行。便携版请下载并校验完整 ZIP。

## v1.0.1 完整特性矩阵

| 模块 | 核心能力 | 说明 |
| --- | --- | --- |
| **冻结与平衡求解** | `TP`、`HP`、`UV`、`SP`、`SV (CR)` | 支持冻结（Frozen）与平衡（Equilibrium）双路径、NASA-7 变物性 $c_p(T)$，并提供经解析/有限差分交叉校验的导数（$c_p$、$c_v$、$a$、$c_p/c_v$、$\Gamma_s$）。 |
| **状态转接** | `R » P` 与 `R « P` | 精确组成与温压转接，原位保留痕量物种，自带过期（Stale）与 `DataMismatch` 跨库保护。 |
| **有界扫描与导出** | `Sweep` + 纯矢量 SVG / PNG | 支持 $T$、$P$、$\Phi$ 线性/对数轴扫描、单点故障隔离、即时取消，一键导出纯矢量 **SVG** 与 **`2400×1600` PNG**。 |
| **石墨多相平衡** | 固相 `C(gr)` 凝聚 | 内置 `nasa_gas_graphite_23.yaml`（21 气相 + `C3H8` + 纯固相石墨 `C(gr)`，$\rho = 2160\text{ kg/m}^3$），通过富燃相界连续扫描验证。 |
| **正激波计算** | 入射 / 反射激波（Frozen & Equilibrium） | 精确 Rankine-Hugoniot 求解，内置**亚-CJ 无物理分支保护**（`NoPhysicalBranch`）与超驱静壁反射求解。 |
| **爆轰计算** | **CJ 爆轰（Chapman-Jouguet）** | 257/513 点全局扫描 + 黄金分割精修、独立 Hugoniot 切线验证及平衡声速切点校验。 |
| **多热力学库工作台** | 内置三库 + 本地导入 + 冲突仲裁 | 内置 `NASA-22`、`NASA-23+C(gr)` 与清洗版 **`C3Mech V4.2.0-rc.3`**（`5,115` 条干净 / `219` 条隔离）；支持一键导入本地 **Burcat `.dat`**（前 18 列备注安全拆分防误碰撞），提供 `298.15–3000 K` 曲线对比与**逐物种冲突基准仲裁**（`per_species_override`）。 |
| **单物种 CRUD 与门禁** | 增 / 改 / 删 | 强制执行 **`30+30` 热力学连续性门禁**（$T_{\text{mid}}$ 处 $\Delta c_p/R$、$\Delta h/RT$、$\Delta s/R$）及严格 Fortran 浮点与元素槽校验。 |
| **项目格式** | `.gaseq.json` **`schema 2.0`** | 兼容无损升级 `schema 1.0`；确定性 JSON 序列化；非内置来源自动内嵌 14 系数离线快照并附 SHA-256 复算校验。 |
| **桌面交互体验** | EN / 中文、Mica 暗/亮双主题 | 适配 100% / 150% / 200% 高 DPI（三态已审分子 SVG 卡片），提供诊断抽屉与 `Ctrl+K` 命令面板，支持离线优先运行。 |

---

## 真实精度验证总表（引用自 W2–W9 已验收报告）

以下全部数据直接取自 `evidence/w3/`–`evidence/w9/` 中的双平台实测报告（Windows 11 Pro build 26200 & Ubuntu 22.04.5 LTS，Cantera `3.2.0`，Rust `1.85.0`）。

| 验证组 | 覆盖规模 | 参考基准 | 实测最大误差 / 残差 | 判定 |
| --- | --- | --- | --- | --- |
| **B 组（气相核心）** | **16/16**（`TP`/`HP`/`UV`） | NASA Glenn `FCEA2.exe` | `max |ΔT| = 0.00468 K`（`B06`）、`max |ΔX| = 4.961e-6`（`B09`）、`max rel Δρ = 6.237e-5`（`B16`） | PASS（Win & Linux） |
| **D 组（石墨 `C(gr)`）** | **6/6**（`TP`/`HP`） | NASA Glenn `FCEA2.exe` | `max |ΔT| = 0.806 K`（`D03`）、`max |ΔX_C(gr)| = 2.41e-4`、元素残差 **`9.71e-17 kmol/kg`** | PASS（Win & Linux） |
| **E 组（正激波）** | **10/10** 有效原卡 | NASA Glenn `FCEA2.exe` / 同热库 CEA | 原生 CEA **`≤ 0.1547%`**（`E06 T5`）、同热库 **`≤ 0.0077%`**、质量守恒残差 **`1.30e-11`** | PASS（Win & Linux） |
| **E 组（亚-CJ & 超驱）** | **2/2** 亚-CJ 拦截 + **2/2** 超驱正例 | CEA `SHCK` 未收敛标记 + 同热库 CEA | 2/2 亚-CJ 负例安全拦截（`NoPhysicalBranch`）；2/2 超驱正例 **`≤ 0.00982%`** | PASS（Win & Linux） |
| **F 组（CJ 爆轰）** | **6/6**（`H2`/`CH4`/`C2H2`） | NASA Glenn `FCEA2.exe` | `D_CJ ≤ 0.0494%`、`P_CJ ≤ 0.1058%`、`T_CJ ≤ 0.1090%`、声速切点残差 **`7.63e-8`** | PASS（Win & Linux） |
| **Win–Linux 一致性** | 全部 `D`/`E`/`F` 卡 | 双平台跨机对比 | 最大相对差 **`1.074e-7`**（`F P_CJ_bar`） | PASS |
| **10,000 次生命周期压测** | 5 模式 × 2,000 次 | Cantera 原生建销 | **Win11**：`+0.1016 MiB`（`2k→10k`）、**`+0` 句柄**、0 失败<br>**Ubuntu**：**`+0.0000 MiB`**（`2k→10k`）、**`+0` FD**、0 失败 | PASS |

> 完整验收报告：[W3-T2 后端](evidence/w3/w3_t2_backend/w3_t2_backend_report.md) · [W4-T1 核心](evidence/w4/w4_t1_core_report.md) · [W7 G4 加固](evidence/w7/w7_g4_hardening_report.md) · [W9-T1 热力学库](evidence/w9/w9_t1_thermo_db/w9_t1_thermo_db_report.md) · [W9-T2 激波/CJ/石墨](evidence/w9/w9_t2_shock_cj_gr/w9_t2_shock_cj_gr_report.md)

---

## 界面截图展示


| 界面 | 预览 |
| --- | --- |
| 气相核心（`B05 HP`，中文暗色 + 分子结构卡） | ![B05 HP 中文暗色](docs/screenshots/v1_zh_dark_b05_mol.png) |
| 石墨多相平衡（`D03`，中文暗色） | ![石墨 D03 中文暗色](docs/screenshots/v1_zh_dark_graphite_d03.png) |
| 超驱平衡激波（`E05b`，中文暗色） | ![激波 E05b 中文暗色](docs/screenshots/v1_zh_dark_shock_e05b.png) |
| CJ 爆轰（`F04`，中文暗色） | ![CJ 爆轰 F04 中文暗色](docs/screenshots/v1_zh_dark_cj_f04.png) |
| 多热力学库冲突仲裁（中文暗色） | ![热力学库冲突仲裁 中文暗色](docs/screenshots/v1_zh_dark_db_conflict.png) |
| 多热力学库冲突仲裁（中文亮色） | ![热力学库冲突仲裁 中文亮色](docs/screenshots/v1_zh_light_db_conflict.png) |

---

## 快速开始与离线安装

### Windows 安装包（`setup.exe`）
1. 下载 [Windows x64 安装器](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.1/Gaseq-RS-v1.0.1-windows-x64-setup.exe)，并用 [SHA256SUMS.txt](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.1/SHA256SUMS.txt) 校验。
2. 运行由 **Inno Setup 6.7.3** 构建的原生图形安装器，旧版 IExpress 安装方式已替换。默认按当前用户安装到 `%LOCALAPPDATA%\Programs\Gaseq RS`，无需管理员权限。可从开始菜单启动，也可在 Windows「已安装的应用」中卸载。

### Windows 免安装绿色便携版（`.zip`）
1. 下载 [Windows x64 便携 ZIP](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.1/Gaseq-RS-v1.0.1-windows-x64-portable.zip)，并用 [SHA256SUMS.txt](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.1/SHA256SUMS.txt) 校验。
2. 完整解压 ZIP 后会得到一个应用文件夹，支持中文、空格路径及只读 NTFS 目录。
3. 在解压目录中运行静态链接的 Rust 启动器 `Gaseq-RS.exe`。启动器自身无需随附 DLL。请保留同级的 `bin/` 私有运行库和 `data/catalogs/` 热力学库，并确保已安装 Microsoft Edge WebView2 运行时。

### WebView2 离线运行提示
- **Windows 11** 系统已内置 Microsoft Edge WebView2 Evergreen 运行时，开箱即用。
- **断网 Windows 10** 环境：若未安装 Evergreen，请预先部署经微软签名校验的 x64 **Fixed Version** 运行时包，并将环境变量 `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` 指向包含 `msedgewebview2.exe` 的目录。

### 可选：Burcat 官方数据库下载与本地导入
> **合规与再分发声明**：因许可限制，Alexander Burcat 热力学数据库（`THERM.DAT`）**不随本软件公开 Release、仓库或便携包分发**。

1. 请前往官方页面自行下载：**[https://respecth.elte.hu/burcat.php](https://respecth.elte.hu/burcat.php)**。
2. 在**热力学库工作台**导入本地 NASA-7 格式的 Burcat `.dat` 或 `.thr` 文件。导入库保存在 `%APPDATA%\Gaseq-RS\thermo_dbs\`，后续启动时自动加载。
3. 程序内置 Burcat 前 18 列备注安全解析（防止 `C2H2` 与 `C2H2 Vinylidene` 等异构体误碰撞）和 `30+30` 连续性门禁；保存为 `schema 2.0` 项目时会自动内嵌非内置物种的 14 系数离线快照，确保跨机离线可重现。

---

## 从源码构建

环境依赖：**Rust `1.85.0`**、**Cantera `3.2.0` C++ SDK**（conda-forge `libcantera-devel`）及 C++17 编译器（Windows 为 MSVC 14.44/v143，Linux 为 GCC）。

### Windows（PowerShell）
```powershell
# 1. 运行纯 Rust 多热力学库引擎测试（零外部 crate 依赖）
cargo test --offline --manifest-path crates/gaseq-thermo-db/Cargo.toml

# 2. 编译桌面端 Release 版本
Set-Location apps\gaseq-desktop
cargo build --release --locked --offline

# 3. 打包便携 ZIP + 安装器 setup.exe + SHA256SUMS + Release Notes
Set-Location ..\gaseq-launcher
cargo build --release --locked --offline

Set-Location ..\..
pwsh -NoProfile -File scripts/build_release_v1.ps1 `
  -PortableDir evidence/w10/portable_stage `
  -Version 1.0.1 `
  -OutDir release_dist_v1.0.1
```

### Linux（Ubuntu 22.04 LTS）
GUI 系统依赖：`libwebkit2gtk-4.1-dev`、`libgtk-3-dev`、`libayatana-appindicator3-dev`、`librsvg2-dev`。
```bash
cargo test --offline --manifest-path crates/gaseq-thermo-db/Cargo.toml
cargo build --release --locked --offline --workspace
```

---

## 许可证、署名引用与致谢

### 软件许可证
Gaseq-RS 源代码采用 **[BSD-3-Clause 许可证](LICENSE)**。全部第三方依赖、原生运行库与热力学数据来源清单详见 **[`docs/THIRD_PARTY_NOTICES.md`](docs/THIRD_PARTY_NOTICES.md)** 与 SPDX 2.3 SBOM **[`docs/sbom.spdx.json`](docs/sbom.spdx.json)**。

### C3Mech V4.2.0 数据署名（`CC-BY-4.0`）
内置清洗版热力学库 `data/catalogs/c3mech_v420/`（`c3mech_v420_clean.dat`，5,115 条干净记录、219 条隔离，`contains_burcat_data: false`）源自 **C3Mech V4.2.0-rc.3**，遵循 **[Creative Commons Attribution 4.0 International (`CC-BY-4.0`)](data/catalogs/c3mech_v420/LICENSE)**。详见 [`CITATION.cff`](data/catalogs/c3mech_v420/CITATION.cff) 与 [`USAGE_TERMS.md`](data/catalogs/c3mech_v420/USAGE_TERMS.md)。

上游发布与固定提交。[C3Mech V4.2.0](https://github.com/C3Mech/C3Mech/tree/main/RELEASES/V4.2.0) · [`c44ea80f437a9d93a0081145f54883c6e7ffb000`](https://github.com/C3Mech/C3Mech/commit/c44ea80f437a9d93a0081145f54883c6e7ffb000)

使用该数据时请引用：

- Pratali Maffei, L., Langer, R., Murakami, Y., Wagnon, S. W., Wang, P., Liu, J., Raza, M., Zhu, Y., Girhe, S., Schwenzer, C., Beeckmann, J., Klippenstein, S. J., Faravelli, T., Pitsch, H., Senecal, P. K., & Curran, H. J. (2025). *Modeling combustion chemistry using C3MechV4.0: An extension to mixtures of hydrogen, ammonia, alkanes, and cycloalkanes.* Applications in Energy and Combustion Science, 24, 100385. https://doi.org/10.1016/j.jaecs.2025.100385
- Pratali Maffei, L., et al. (2026). *Corrigendum to "Modeling Combustion Chemistry using C3MechV4.0: An extension to mixtures of hydrogen, ammonia, alkanes, and cycloalkanes".* Applications in Energy and Combustion Science, 26, 100462. https://doi.org/10.1016/j.jaecs.2026.100462
- **Girhe, S., Loffredo, F., Langer, R., & Pitsch, H. (2026).** *Ammonia combustion kinetic model optimization using elementary rate coefficient and global combustion data.* ChemRxiv preprint (under review at Combustion and Flame). https://doi.org/10.26434/chemrxiv.15011965/v1

### 工具链、方法参考与致谢

- Chris Morley, *Gaseq: A Chemical Equilibrium Program for Windows*. [Original Gaseq](http://www.gaseq.co.uk/)
- D. G. Goodwin, H. K. Moffat, I. Schoegl, R. L. Speth, & B. W. Weber (2025), *Cantera: An Object-oriented Software Toolkit for Chemical Kinetics, Thermodynamics, and Transport Processes*, Version 3.2.0. [Cantera](https://cantera.org/) · [Version DOI](https://doi.org/10.5281/zenodo.17620923) · [Project DOI](https://doi.org/10.5281/zenodo.1174508)
- Gordon, S., & McBride, B. J. (1994). *Computer Program for Calculation of Complex Chemical Equilibrium Compositions and Applications I. Analysis.* NASA RP-1311.
- McBride, B. J., & Gordon, S. (1996). *Computer Program for Calculation of Complex Chemical Equilibrium Compositions and Applications II. Users Manual and Program Description.* NASA RP-1311-P2.
- McBride, B. J., Zehe, M. J., & Gordon, S. (2002). *NASA Glenn Coefficients for Calculating Thermodynamic Properties of Individual Species.* NASA/TP-2002-211556.
- NASA Glenn CEA (`FCEA2`) 为参考基准程序。
- J. E. Shepherd & S. Browne, *Shock and Detonation Toolbox*, Explosion Dynamics Laboratory, California Institute of Technology. 激波与 CJ 爆轰数值方法参考。 [SDToolbox](http://shepherd.caltech.edu/EDL/PublicResources/sdt/SDToolbox/)
- A. Burcat & B. Ruscic (2005), *Third Millennium Ideal Gas and Condensed Phase Thermochemical Database for Combustion with Updates from Active Thermochemical Tables*. ANL-05/20 and TAE 960. 仅支持本地导入，发布包不分发该数据库。 [Official mirror](https://respecth.elte.hu/burcat.php)
- 工具链和原生运行库包括 Rust `1.85.0`, [Tauri v2](https://tauri.app/), [cxx](https://cxx.rs/), OpenBLAS, SUNDIALS, HDF5、yaml-cpp 和 fmt。 [Third-party notices](docs/THIRD_PARTY_NOTICES.md) · [SPDX SBOM](docs/sbom.spdx.json)
