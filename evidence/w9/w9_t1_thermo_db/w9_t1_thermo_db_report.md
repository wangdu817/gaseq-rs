# W9-T1-THERMO-DB：多热力学库核心引擎交付与验证报告

> **日期**：2026-12-20  
> **独立 Crate**：[crates/gaseq-thermo-db/](file:///E:/gaseq-rust/gaseq-rs/crates/gaseq-thermo-db/)（独立 `[workspace]`，零外部依赖，仅依赖 `std` + 只读路径依赖 `gaseq-domain`）  
> **依据**：[W9_HIGH_LEVEL_RESEARCH_AND_BASELINE.md](file:///E:/gaseq-rust/reviews/W9_HIGH_LEVEL_RESEARCH_AND_BASELINE.md)、[FINAL_SPEC.md](file:///E:/gaseq-rust/reviews/FINAL_SPEC.md) (`v1.2-RC`)  
> **隔离核验**：根 `Cargo.lock` SHA-256 = `585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D`（**未改动**）；未触碰 `gaseq-domain` / `gaseq-backend-cantera` / `gaseq-app` / `gaseq-shell` / `apps/` / 根 `Cargo.toml` / `evidence/w9/w9_t2_shock_cj_gr/`；未执行 `git add` / `git commit`；未触碰 Ubuntu VM。

---

## 1. Crate 结构与构建状态

```text
crates/gaseq-thermo-db/
├── Cargo.toml                  # 独立 [workspace], edition = "2024", 零外部 crates
├── src/
│   ├── lib.rs                  # 公开 API 再导出
│   ├── types.rs                # CatalogSource, PhaseKind, EntryStatus, ThermoEntry, CatalogMode, FilterMode, OverrideSpec, ParsedCatalog, ThermoDbError
│   ├── nasa7.rs                # NASA-7 求值、30+30 连续性门禁、严格 Fortran 浮点解析、SHA-256 内容摘要与 entry_id 构造、Draft/Entry 校验
│   ├── parser.rs               # 固定列 4×80 NASA-7 解析器、Burcat 前 18 列备注安全拆分、Cantera YAML 适配（支持 1-段/2-段）、单物种 CRUD
│   ├── json.rs                 # 零依赖 RFC 8259 确定性 JSON 解析/序列化（按键排序、最短往返 f64）
│   ├── merge.rs                # 单库/多库合并、优先级排序、per_species_override 仲裁、298.15–3000 K 对比曲线、merged_catalog_hash、emit_cantera_yaml
│   ├── schema.rs               # .gaseq.json schema 1.0 无损升级与 schema 2.0 溯源持久化、非内置 14-系数离线快照与 SHA-256 复算校验
│   └── bin/
│       └── build_c3mech_clean.rs # 生成 CC-BY-4.0 清洗版内置 C3Mech V4.2.0 目录包
└── tests/
    └── thermo_db_tests.rs      # 5 项全量端到端集成测试
```

- **离线构建与测试**：Rust `1.85.0`（`.local/rustup` + `.local/cargo`）执行 `cargo test --offline --manifest-path crates/gaseq-thermo-db/Cargo.toml`：
  - **0 warnings**
  - **5 / 5 passed**（耗时 `1.17s`）：
    1. `test_c3mech_v420_full_parse_counts_and_unique_entry_ids` — PASS
    2. `test_burcat_safe_header_and_no_vinylidene_collision` — PASS
    3. `test_merge_conflict_quantification_and_override_changes_hash_and_yaml` — PASS
    4. `test_single_species_crud_and_continuity_gate` — PASS
    5. `test_schema_v1_upgrade_and_v2_offline_snapshot_roundtrip` — PASS

---

## 2. 核心实测结果

### 2.1 C3Mech V4.2.0 全量解析与内置合规清洗包（`data/catalogs/c3mech_v420/`）

- 原始输入：`C3Mech_V4.2.0_SOURCE-C3Mech.THERM`（SHA-256 `aac26dc8cc3543d36705ac86971e0ea3e799b864922c93b50c635b7aa5672f31`）
- 解析计数：**`5,334`** 条原始记录 / **`5,285`** 唯一精确名 / **`49`** 重复精确名 / **`219`** 条 `30+30` 连续性超限隔离 / **`0`** 解析错误 / **`0`** 跳过
  - 49 个重复物种名细查：**39** 个科学系数不同（生成独立内容寻址 `entry_id = "{source_id}:{canonical_key}:{record_sha256_8hex}"`，**无 `#2/#3` 后缀**），**10** 个（`C5H11O-1/2/3` 等）仅原始排版不同且 14 个 `f64` 系数与温区完全一致（幂等共享同一 `entry_id`），共 **`5,324`** 个唯一内容寻址 `entry_id`。
- 清洗包产物（[data/catalogs/c3mech_v420/](file:///E:/gaseq-rust/gaseq-rs/data/catalogs/c3mech_v420/)）：

| 文件 | 字节数 | SHA-256 | 说明 |
| :--- | ---: | :--- | :--- |
| [c3mech_v420_clean.dat](file:///E:/gaseq-rust/gaseq-rs/data/catalogs/c3mech_v420/c3mech_v420_clean.dat) | 1,694,009 | `65ffbc0bcefee55ae8465fadecafba5b5141c735a6bc62263eb29f1433e35901` | 5,115 条干净记录（5,070 唯一精确名 / 45 重复），回读自检 `0` 隔离 / `0` 错误 |
| [c3mech_v420_manifest.json](file:///E:/gaseq-rust/gaseq-rs/data/catalogs/c3mech_v420/c3mech_v420_manifest.json) | 1,284 | — | 源/清洗/隔离 SHA-256、计数与 CC-BY-4.0 许可声明（`contains_burcat_data: false`） |
| [c3mech_v420_quarantine.json](file:///E:/gaseq-rust/gaseq-rs/data/catalogs/c3mech_v420/c3mech_v420_quarantine.json) | 107,709 | `624bd5197d025a9cce22d58fe1beba45311aa69cf039714fa17953eb6521b90e` | 219 条隔离物种明细（`entry_id`, `source_line`, `t_mid`, `dcp_r`, `dh_rt`, `ds_r`, `record_sha256`） |
| [LICENSE](file:///E:/gaseq-rust/gaseq-rs/data/catalogs/c3mech_v420/LICENSE) | 18,650 | `7e7170e3cebf88a9f60c7b8421418323c09304da1af4d5e90f4da1dc1c8a2661` | CC-BY-4.0 原文 |
| [CITATION.cff](file:///E:/gaseq-rust/gaseq-rs/data/catalogs/c3mech_v420/CITATION.cff) | 3,943 | `639da8bde71d67be98b1909cd6535e9b0eb5e8e8a641d38d72856260ecdf7480` | C3Mech 引用元数据原文 |
| [USAGE_TERMS.md](file:///E:/gaseq-rust/gaseq-rs/data/catalogs/c3mech_v420/USAGE_TERMS.md) | 879 | `3b866e85c5f79f8bf64855115b5b1e9756bda5795a18ec43390dada48243b4ad` | RC 阶段使用说明原文 |

> **Burcat 合规核验**：`data/catalogs/c3mech_v420/` 未拷贝或打包任何 `burcat_THERM.DAT` 文件或条目数据。仅在 `c3mech_v420_clean.dat` 的 3 条原始上游 `!` 文献引用注释（第 9156 行 `CYC5H71-3`、第 15528 行 `C5H5OH Cyclo-1,3`、第 19900 行 `N2H4`）中保留了 C3Mech 作者自身标注的参考文献名 `BURCAT`。

### 2.2 Burcat `THERM.DAT` 本地只读导入与防误碰撞

- 仅从 `evidence/w9/prep/raw_sources/burcat_THERM.DAT` 只读测试解析：
  - 成功解析 **`3,387`** 条记录，跳过 **`6`** 条硬解析失败记录（`bad_temp_range: 3`、`bad_coeffs: 3`），**`321`** 条 `30+30` 连续性超限隔离。
  - **严格元素槽校验**发现并隔离 **`5`** 条 `bad_element_slot`（`EntryStatus::ParseError`）：除 W9-PREP 已记录的 `AIR`（行 38）外，额外拦截了 4 条 Burcat 自身错位/非标元素栏（行 8226 `C12H20O10 Cellobi`、行 8230 `C12H22O11 Cellobi`、行 10038 `HT   Tritium Hydri`、行 11578 `NE REF ELEMENT`），以及 `5` 条 `missing_tmid_1000` 警示（总计 16 条严格诊断项，均零 panic 安全隔离）。
- **前 18 列备注安全解析（`split_burcat_name_and_note`）**：
  - `CH4    RRHO` → `key="CH4", note="RRHO", has_variant_note=false`
  - `O2 REF ELEMENT` → `key="O2", note="REF ELEMENT", has_variant_note=false`
  - `H2  REF ELEMENT` → `key="H2", note="REF ELEMENT", has_variant_note=false`
  - `OH HYDROXYL RADI` → `key="OH", note="HYDROXYL RADI", has_variant_note=false`
  - `C2H2 acetylene` → `key="C2H2", note="acetylene", has_variant_note=false`
  - **`C2H2 Vinylidene` → `key="C2H2 Vinylidene", note="Vinylidene", has_variant_note=true`（独立物种键，合并后 `C2H2` 冲突项 `max |ΔH/(RT)| < 1e-3`，完全杜绝异构体误碰撞！）**
- **关键物种冲突与仲裁**：
  - 合并三库在 `298.15–3000 K` 准确复现 `CH4`（`max |ΔCp/R| > 0.3`）、`OH`（`max |ΔH/(RT)| ≈ 0.82572`）、`NO`（`max |ΔH/(RT)| > 0.25`）、`H2`（`max |ΔCp/R| ≈ 0.04495`）、`C3H8`（`max |ΔH/(RT)| ≈ 0.3703`）显著差异；
  - 通过 `per_species_override` 将 `CH4` 切换为 `builtin:c3mech_v4.2.0`、`H2` 切换为 `import:burcat_local` 后，`merged_catalog_hash` 与导出 YAML 均发生确定性变更。

### 2.3 单物种 CRUD 与 `30+30` 门禁

- `add_species` / `update_species` / `delete_species` 验证通过：
  - 正常气相物种增/改/删正确更新记录列表与目录 SHA-256；
  - 重复 `entry_id` 拒绝（`DuplicateEntry`）；
  - `ΔCp/R = 0.5` 超限拒绝（`ContinuityQuarantined`）；
  - 温区倒置（`Tmid < Tlow`）、`NaN` 系数、空元素组成均拒绝（`ValidationFailed`）。

### 2.4 `.gaseq.json` `schema 1.0 → 2.0` 升级与离线快照往返

- 使用真实 `schema 1.0` 项目文件 [verify_b05.gaseq.json](file:///E:/gaseq-rust/gaseq-rs/evidence/w5/w5_ui/verify_b05.gaseq.json) 无损读取并升级为 `schema 2.0`，完整保留 `result_snapshot` 等原字段。
- 保存为 `schema 2.0` 后重载并二次序列化：字节级完全一致（确定性 JSON）；
- 非内置来源（`import:burcat_local` 的 `H2`）自动内嵌完整 14 个 `f64` NASA-7 系数、温区与元素组成快照；内置来源（如 `builtin:nasa22` 的 `O2`）不冗余内嵌；
- **模拟移除本地 Burcat 库**后仅传入内置库 `[&nasa22, &c3mech]` 调用 `restore_offline_entries`：SHA-256 校验通过，`H2` 在 `298.15–3000 K` 全部采样点的 `(Cp/R, H/RT, S/R)` 与原始 Burcat 记录逐位一致；
- 未来主版本 `schema_version: "9.0"` 严格拒绝（`UnsupportedVersion`）。

### 2.5 真 Cantera 3.2.0 `ct.Solution` 加载与平衡求解抽测

> 环境说明：`E:\gaseq-rust\envs\ct32-win\python.exe` 不存在（该目录仅含 C++ `libcantera` 包），实测使用系统 `C:\Python313\python.exe`（**Cantera `3.2.0`**）。

- 导出的混合机制 YAML：[merged_sample_cantera.yaml](file:///E:/gaseq-rust/gaseq-rs/evidence/w9/w9_t1_thermo_db/merged_sample_cantera.yaml)（SHA-256 `5BF74701618B8A936BA7FD4AA5C8CCA34191D330B719B40E3C3CE72021053D0F`，含 `NASA-22` 基底 + `C3Mech V4.2.0` 的 `CH4` + `Burcat` 的 `H2`）：
  - `ct.Solution` 零错误加载 22 物种、6 元素（`['Ar', 'C', 'H', 'He', 'N', 'O']`）。
  - `CH4 + 2 O2 + 7.52 N2`（`298.15 K`, `1 bar`, `HP` 绝热平衡）：

| 工况 | `T_eq` (K) | `P` (Pa) | `ρ` (kg/m³) | `X_CO2` | `X_H2O` |
| :--- | ---: | ---: | ---: | ---: | ---: |
| 混合 YAML（`C3Mech CH4` + `Burcat H2` + `NASA-22` 其余） | **2224.8040** | 100000.0 | 0.148277 | `8.534750e-02` | `1.834644e-01` |
| 基线 `nasa22_gas_he.yaml` | **2224.7843** | 100000.0 | 0.148278 | `8.534972e-02` | `1.834587e-01` |
| 差值 `Δ` | **`+0.0196 K`** | `0.0` | `-1e-6` | `-2.22e-6` | `+5.7e-6` |
