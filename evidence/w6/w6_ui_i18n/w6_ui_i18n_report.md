# W6-UI-I18N Verification Report

**Target**: `E:\gaseq-rust\gaseq-rs\apps\gaseq-desktop\`  
**Isolated Portable Stage**: `E:\gaseq-rust\gaseq-rs\evidence\w6\portable_stage\`  
**Evidence Directory**: `E:\gaseq-rust\gaseq-rs\evidence\w6\w6_ui_i18n\`  
**Design Baseline**: `UI_DESIGN_SYSTEM.md` §08 · `FINAL_SPEC.md` `v1.2-RC`  
**Base Commit**: `043ec43` (no `git add` / `git commit` performed per concurrency rule)

---

## 1. Build & Portable Package Artifacts

| Item | Value |
|---|---|
| Build Command | `cargo build --release --locked --offline` (`CARGO_HOME=E:\gaseq-rust\gaseq-rs\spikes\w2_ui\cache\cargo`, Rust `1.85.0`) |
| Compiler Warnings | `0` (only 4 `gaseq-backend-cantera` build-script SDK SHA-256 info lines) |
| Portable EXE | `E:\gaseq-rust\gaseq-rs\evidence\w6\portable_stage\gaseq-desktop.exe` |
| Portable EXE SHA-256 | `CE42FD56B9DB8FB02BABDD092A111B0516AE484D6F0021146DED5C4D080D18E6` |
| Staged Private DLLs | `36` (`DEBUG_CRT_HITS=0`) |
| `nasa22_gas_he.yaml` SHA-256 | `22FC1CE5D86F0563CF14E681FCD96C46DA237A1E829909C771D62B1F5D34F214` |
| `nasa21_gas.yaml` SHA-256 | `38DB1502E73452DD74DC0D2D403676623D5C39841113068FB996B0A82FBB98C3` |
| Root `Cargo.lock` SHA-256 | `585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D` (unchanged) |

---

## 2. Root Cause & Fixes

### Part 1: High-DPI Molecular Diagram Auto-Collapse & Viewport Clipping
- **Root Cause**: Under Win11 `150%` DPI (`dpr: 1.5`), a `1280×800` physical window maps to `854×534` logical pixels. Previously `#app` enforced `min-width: 1000px; min-height: 680px`, `src/main.rs` enforced `min_inner_size(1000.0, 680.0)`, and `#thermal` was fixed at `288px`. That clipped the right/bottom edges and left only `~116 px < 145 px` for `#react`, triggering `shouldCollapse` even for 3-row `B05`.
- **Fixes Applied**:
  - `web/app.css`: `#app` set to `width: 100vw; height: 100vh; min-width: 0; min-height: 0;`; `main` set to `grid-template-rows: minmax(0, 1fr) clamp(204px, 34vh, 288px);`.
  - Added responsive `@container(max-width: 1020px)` / `@container(max-width: 760px)` and `@media(max-height: 640px)` compact rules (22px table/property rows, 76px rail, symmetric `.prop button` padding `0 18px`, `88px` compact feed amount column with `white-space: nowrap` headers, compact above-the-fold diagnostics drawer).
  - `src/main.rs`: lowered `min_inner_size` from `(1000.0, 680.0)` to `(640.0, 400.0)`, added `--lang=zh|en` and `--select-feed=<species>` injected via `__GASEQ_BOOT__`, and pointed error-log fallbacks to `evidence/w6/w6_ui_i18n`.
  - `web/app.js`: replaced hardcoded `ROW_H = 26` with dynamic `getRowH()` (`22` when `innerHeight <= 640`, else `26`) and upgraded `#figure` to a **three-state machine**:
    - **Full** (`availH >= 132px`, `rowCount < 6`, not manually collapsed)
    - **Compact** (`72px <= availH < 132px`, `rowCount < 6`, not manually collapsed — **renders live scaled SVG molecule**)
    - **Collapsed** (`rowCount >= 6`, `availH < 72px`, or user collapsed — `28px` summary bar with explicit **Expand / 展开** button)
    - Preserves honest `No reviewed structure / 无已审结构` fallback (no placeholder fake SVG).

### Part 2: Complete EN / ZH Bilingual UI Switching
- Added centralized zero-dependency dictionary module `apps/gaseq-desktop/web/i18n.js` (`window.GASEQ_I18N`), covering 100% of visible UI chrome, control strip, reactant/product tables, 3-state figure card, middle rail, 18 thermodynamic property rows, Diagnostics drawer (including solver path, stability, and diagnostic messages), Sweep view & SVG export labels, Species browser, `Ctrl+K` command palette, modals (`Add`, `Set Φ`, `Paste`, `DataMismatch`, `Infeasible` Farkas), toasts, and stale reasons.
- Updated `apps/gaseq-desktop/web/structures.js` with localized Chinese names & geometry descriptions (`name_zh`, `kind_zh`) for all 10 reviewed molecules (`CH4`, `O2`, `N2`, `H2`, `H2O`, `CO`, `CO2`, `NH3`, `Ar`, `He`).
- Added compact `#langBtn` toggle (`中文` / `EN`) in the `38px` title bar, persisted to `localStorage` key `gaseq.lang` (default `"en"`), overridable via `--lang=zh|en` and `-Lang zh|en`.
- Preserved raw species identifiers (`C2H2,acetylene`), chemical formulas, physical symbols, units, and shortest round-trip `f64` values untranslated.

---

## 3. DOM Molecule Card Metrics (150% DPI, `1280×800` Physical / `854×534` Logical)

| Screenshot Tag | Lang | Selected | `figure_mode` | `svg_rendered` | `avail_h` | `figure_box` (w×h) | `svg_box` (w×h) | Header/Strip Overflow |
|---|---|---|---|---|---|---|---|---|
| `desktop_zh_dark_b05_mol` | `zh` | `CH4` | `compact` | `true` | `93 px` | `381.7 × 92.7` | `100.8 × 84.0` | `false / false` |
| `desktop_zh_light_o2_mol` | `zh` | `O2` | `compact` | `true` | `93 px` | `381.7 × 92.7` | `100.8 × 84.0` | `false / false` |
| `desktop_en_dark_b05_mol` | `en` | `CH4` | `compact` | `true` | `93 px` | `381.7 × 92.7` | `100.8 × 84.0` | `false / false` |
| `desktop_zh_sv_cr10_eq_dark` | `zh` | `CH4` | `compact` | `true` | `93 px` | `381.7 × 92.7` | `100.8 × 84.0` | `false / false` |
| `desktop_zh_drawer_live_dark` | `zh` | `CH4` | `compact` | `true` | `93 px` | `381.7 × 92.7` | `100.8 × 84.0` | `false / false` |

---

## 4. Bilingual 5-Column Decimal Alignment Matrix (100% / 150% / 200% DPR)

| Case | Lang | DPR | Logical VP | `reactants_X` | `products_X` | `products_ppm` | `props_left` | `props_right` | `figure_mode` | SVG Box |
|---|---|---|---|---:|---:|---:|---:|---:|---|---|
| `dpr_en_100` | `en` | `1.0` | `1280×800` | `0 px` | `0 px` | `0 px` | `0 px` | `0 px` | `full` | `256.7 × 213.9` |
| `dpr_en_150` | `en` | `1.5` | `854×534` | `0 px` | `0 px` | `0 px` | `0 px` | `0 px` | `compact` | `100.8 × 84.0` |
| `dpr_en_200` | `en` | `2.0` | `640×400` | `0 px` | `0 px` | `0 px` | `0 px` | `0 px` | `collapsed` | `null` |
| `dpr_zh_100` | `zh` | `1.0` | `1280×800` | `0 px` | `0 px` | `0 px` | `0 px` | `0 px` | `full` | `256.7 × 213.9` |
| `dpr_zh_150` | `zh` | `1.5` | `854×534` | `0 px` | `0 px` | `0 px` | `0 px` | `0 px` | `compact` | `100.8 × 84.0` |
| `dpr_zh_200` | `zh` | `2.0` | `640×400` | `0 px` | `0 px` | `0 px` | `0 px` | `0 px` | `collapsed` | `null` |

*Note*: An initial run flagged `props_left = 5 px` at `150%/200%` DPR due to asymmetric padding (`0 18px 0 8px`) on `.prop button` inside `@container(max-width: 1020px)`. Switching to symmetric `padding: 0 18px` restored `0 px` across all 6 cells (`ALL_ALIGN_LE_1PX = True`).

---

## 5. Live Matrix Regression (`verify_live_matrix.json`)

| Case | Result | Key Values |
|---|---|---|
| `b05_hp` | PASS | `T2 = 2224.784311520392 K`, `P2 = 1 bar` |
| `save` / `open_match` | PASS | `schema 1.0` round-trip (`verify_b05.gaseq.json`) |
| `open_mismatch` | PASS | Rejected with `error_kind = DataMismatch` |
| `infeasible_farkas` | PASS | `error_kind = Infeasible`, `has_farkas = true` |
| `sv_cr10_frozen` | PASS | `T2 = 687.1493259431415 K`, `P2 = 23.047101322929453 bar` |
| `sv_cr10_eq` | PASS | `T2 = 685.8919319232915 K`, `P2 = 23.004928128215383 bar` |
| `r_from_p_sp` | PASS | `T1 = 2224.784311520392 K`, `T2 = 1993.1137499179138 K`, `P2 = 0.5 bar` |

---

## 6. `UI_DESIGN_SYSTEM.md` §08 Redline Checklist & Static Scan

| Check | Status | Evidence |
|---|---|---|
| Zero raw color literals outside `tokens.css` | PASS | `COLOR_HITS=0` across `index.html`, `app.css`, `i18n.js`, `structures.js`, `app.js` |
| Zero remote URLs / CDNs | PASS | `URL_HITS=0` (only XML SVG namespace URI allowed) |
| Zero emojis | PASS | `EMOJI_HITS=0` (Unicode check `✓` U+2713 retained from W5 baseline) |
| 5-column decimal alignment `<= 1 px` (EN & ZH, 100/150/200%) | PASS | `0 px` across all 30 measurements |
| `38px` chrome / `32px` strip / responsive bottom properties / `268px` drawer | PASS | Confirmed in DOM metrics & Win11 `PrintWindow` captures |
| Honest molecular card (no fake placeholders) | PASS | Reviewed SVGs only; `no-struct` message otherwise |
| Offline isolated portable execution | PASS | 36 private DLLs, 0 Debug CRT, Conda/Cantera env vars cleared |

---

## 7. Visual QA (`PrintWindow` `1280×800`, `150%` DPI)

Independent visual audit verdict: **PASS** (all 6 screenshots):
1. `desktop_zh_dark_b05_mol.png` — PASS (Chinese Dark, `HP = 2224.78 K`, `CH4` SVG clearly visible, zero clipping)
2. `desktop_zh_light_o2_mol.png` — PASS (Chinese Light, `O2` double-bond SVG dynamically rendered, strong contrast)
3. `desktop_en_dark_b05_mol.png` — PASS (English Dark, `AMOUNT · MOL` single-line unclipped, `CH4` SVG visible, `中文` switcher)
4. `desktop_zh_sv_cr10_eq_dark.png` — PASS (Chinese Dark, `SV CR=10` equilibrium `685.89 K`, `23.0049 bar`, unclipped)
5. `desktop_zh_sweep_live_dark.png` — PASS (Chinese Dark, live 25-point `T` sweep, dual curves & toolbar unclipped)
6. `desktop_zh_drawer_live_dark.png` — PASS (Chinese Dark, Diagnostics drawer localized, `C/H/O/N` residuals, target residuals, and provenance hashes visible above the fold)

---

## 8. Quick Launch Commands (Isolated Offline Mode)

```powershell
# Chinese Dark (default B05 + CH4 molecular diagram)
powershell -NoProfile -ExecutionPolicy Bypass -File E:\gaseq-rust\gaseq-rs\evidence\w6\w6_ui_i18n\run_gaseq_desktop.ps1 -Lang zh

# Chinese Light with O2 selected
powershell -NoProfile -ExecutionPolicy Bypass -File E:\gaseq-rust\gaseq-rs\evidence\w6\w6_ui_i18n\run_gaseq_desktop.ps1 -Lang zh -Light -SelectFeed O2

# English Dark
powershell -NoProfile -ExecutionPolicy Bypass -File E:\gaseq-rust\gaseq-rs\evidence\w6\w6_ui_i18n\run_gaseq_desktop.ps1 -Lang en

# Chinese SV CR=10 Equilibrium
powershell -NoProfile -ExecutionPolicy Bypass -File E:\gaseq-rust\gaseq-rs\evidence\w6\w6_ui_i18n\run_gaseq_desktop.ps1 -Lang zh -Mode SV -Cr 10
```
