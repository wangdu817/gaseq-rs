# W10-UI-V1｜Gaseq-RS v1.0.0 桌面端候选

**验收状态 HOLD。** 便携包已生成。W10 自动验证矩阵为 **PASS**。六张截图均来自 Win11 实机的 Tauri 窗口，WebView2 DPR 为 1.50，Windows 窗口原生 DPI 实测为 96。原生系统 150% DPI 复验仍缺。锁定的 Cantera 构建脚本还产生四条 SDK 取证级 Cargo warning，因此严格的 `0 warnings` 门未过。

- 便携目录 `E:\gaseq-rust\gaseq-rs\evidence\w10\portable_stage\`
- EXE SHA-256 `1BA0051E8F281361FDAB8D8DE9C42DF7FD8DD7AB230BC346242383C2722652BC`
- 根 `Cargo.lock` 操作前后 SHA-256 相同，均为 `585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D`。本工单源文件改动位于独立桌面 workspace，其 lockfile 增加现有路径依赖 `gaseq-thermo-db`，没有新增外部 crate。
- Windows 11 build 26200、Cantera 3.2.0、Rust 1.85.0、MSVC v143。执行独立 workspace 的 `cargo build --release --locked --offline` 成功。Rust 编译器诊断为 0 条 warning。四条 Cargo warning 来自只读后端的 SDK 头文件、导入库、共享库和编译器取证。见 [build.log](build.log)。
- `dumpbin /dependents` 复查 EXE 和 36 个私有 DLL。Debug CRT 0、未解析导入 0，36 个 DLL 与固定 Windows SDK 对应文件 SHA-256 一致。便携目录递归扫描得到 0 个 `burcat*` 文件。C3Mech 清洗数据、隔离数据和 CC-BY-4.0 归属文件随包分发，W9 清单固定的上游版本为 V4.2.0-rc.3。见 [依赖回执](portable_imports.json) 和 [便携包哈希清单](portable_sha256.txt)。

## Windows 实测矩阵

| 用例 | 结果 | 实测 |
|---|---|---|
| B05 HP | PASS | T₂ 2224.7843 K，P₂ 1.0000 bar，CH₄ SVG 已渲染 |
| SV，CR=10 | PASS | T₂ 685.8919 K，P₂ 23.00493 bar |
| D03 HP 石墨 | PASS | T₂ 1007.27387 K，X(C(gr)) 0.07959796，Y(C(gr)) 0.08880285，最大元素残差 5.551e-17 kmol |
| E05b 平衡波 | PASS | 入射 T₂ 3194.159 K、P₂ 3.369461 bar、ρ₂ 0.416690 kg/m³、u₂ 587.641 m/s、M₂ 0.60244。反射 T₅ 3887.555 K、P₅ 14.152611 bar、ρ₅ 1.339499 kg/m³ |
| E05 亚 CJ | PASS | 两种语言均显示 `NoPhysicalBranch` 和 `u₁ < D_CJ`，实测提示随原始回执保存 |
| F04 CJ | PASS | D_CJ 1803.0346 m/s、P_CJ 17.17524 bar、T_CJ 2777.7740 K、Γₛ 1.16817、a_eq 998.2495 m/s，声速切点残差 7.140e-08 |
| 多库热加载 | PASS | CH₄ 来自 C3Mech，H₂ 来自本地导入。C2H2 Vinylidene 独立键检查见矩阵。Cantera HP 实测 2224.803961 K、1.00000 bar |
| schema 2.0 | PASS | 新进程未指定本地导入路径，恢复 H₂ 的 14 个系数，以相同 YAML 哈希和温度重算 |
| schema 1.0 | PASS | 打开 W6 原件并重算，另存 schema 2.0。原始字段变化见矩阵，原件只读 |
| 双主题冲突工作台 | PASS | CH₄ 四个内置来源，Cp/R 和相对基准 Δ 曲线各一个原生 SVG |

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
| 五列小数点 | EN/中文 × 100/150/200% WebView DPR，整组最大列内极差 0 CSS px / 0 物理 px |
| 工况带与表格 | 六组对齐测量同时检查标题和工况带横向溢出。100% / 150% 保留分子 SVG，200% 的 640×400 CSS px 客户区延续 W6 的自动折叠。两主题冲突页独立测量横向溢出 |
| 表和模板基线 | 沿用 W6 的表格、分子结构、主题 token 和 SVG 图标。热力学库使用新增的紧凑筛选、源优先级与对比曲线 |
| 平台与辅助验收 | Windows 原生 150% 缩放、贴靠和跨屏、双平台键盘、IME、高对比、色差比、全量 W6 滚动时序和采样压力测试未重新取证 |

热力学库可浏览完整合并结果。Cantera 平衡求解使用 NASA-22 基准候选和当前进料的可用中性气相子集，目的是保留现有求解器的元素与温区范围。来源仲裁、隔离开关和 NASA-7 录入校验调用 W9 核心；本轮实机矩阵覆盖冲突页、来源覆盖、混合求解和项目往返。原生文件选择器和 CRUD 的逐项点击验收未单独取证。石墨使用锁定 NASA-23 目录，支持 TP 和等压 HP。

## 启动

```powershell
& 'E:\gaseq-rust\gaseq-rs\evidence\w10\w10_ui_v1\run_gaseq_desktop.ps1' -Lang zh
```

同一便携 EXE 的中文 B05 采集记录在隔离 Conda/SDK 的 PATH 下，窗口出现用时 0.29 秒，完成首帧求解用时 1.50 秒。该用时为本机测量。

复现顺序为 `build.cmd build --release --locked --offline`、`stage_portable.ps1`、`verify_dlls.ps1`、`python -B scan_section08.py`、`python -B capture_v1.py`、`python -B verify_v1_matrix.py`。所有证据脚本均位于本报告同目录。
