# W5-UI Report — Formal Argus × Arke Tauri v2 Desktop App (Live Cantera 3.2.0)

> **Date:** 2026-12-20  
> **App Workspace:** `E:\gaseq-rust\gaseq-rs\apps\gaseq-desktop\` (independent `[workspace]`, `resolver = "3"`)  
> **Design Baseline:** `UI_DESIGN_SYSTEM.md` (`W3-UI-SPEC · 1.0`, verbatim `tokens.css`)  
> **Backend:** In-process **Cantera 3.2.0** (`gaseq-backend-cantera`, `features = ["ct32-prod"]`) + `gaseq-domain` + `gaseq-app` + `gaseq-view-model` + `gaseq-shell::project_json`  
> **Root Isolation Verified:** **0 edits** to `crates/`, root `Cargo.toml`, root `Cargo.lock` (SHA-256 `585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D` unchanged), `data/`, `scripts/`, `reviews/`, `spikes/`, `evidence/w1/`–`w4/`.

---

## 1. 3-Second Offline Portable Launch Command

No Conda, no `CANTERA_PREFIX`, no `CANTERA_DATA`, no internet required:

```powershell
& 'E:\gaseq-rust\gaseq-rs\evidence\w5\w5_ui\run_gaseq_desktop.ps1'
# Options: -Light | -Solid | -View sweep|species | -Mode SV -Cr 10 -Frozen | -Drawer
```

---

## 2. Build Provenance & Portable Stage (`G2`)

| Item | Value |
| --- | --- |
| Windows Host | Microsoft Windows 11 (Build 26200) |
| Rust Toolchain | `rustc 1.85.0` / `cargo 1.85.0` (`--release --locked --offline`, **0 warnings**) |
| Offline Crate Cache | `spikes/w2_ui/cache/cargo` (all 470 deps incl. `tauri =2.8.5`, `cxx =1.0.194`, `base64 =0.22.1`) |
| Final EXE Path | `E:\gaseq-rust\gaseq-rs\evidence\w5\portable_stage\gaseq-desktop.exe` |
| Final EXE Size | `10,964,992 B` (`10.46 MiB`) |
| **Final EXE SHA-256** | **`3031B610B8F13ED53AB4D489CA06C59B1154CDCEC1E483BF5D8495626B52148F`** |
| Debug CRT Hits | **`0`** (`dumpbin /dependents` recursive BFS scan) |
| Bundled Catalogs | `data/catalogs/nasa22_gas_he.yaml` (default, 22 species), `data/catalogs/nasa21_gas.yaml` (switchable, 21 species) |
| Root `G0-pure` Regression | **`29/29 PASS`** (`gaseq-app` 2, `gaseq-domain` 4+7+7+7, `gaseq-view-model` 2) |
| Root `Cargo.lock` SHA-256 | **`585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D`** (unchanged) |

### Staged & Live-Loaded Private DLLs (`dumpbin /dependents` + `Get-Process.Modules`)

36 private DLLs staged in `evidence/w5/portable_stage/` (0 Debug CRT). Key runtime libraries verified live-loaded exclusively from `portable_stage\` (zero hits from `envs\ct32-win` or Conda; see `loaded_native_modules.json`):

- `cantera_shared.dll` (`6,737,408 B`, `011F0BA896E0AD976AE25E8F70493E95F376C6BD1AA7662712F567B332005A96`)
- `openblas.dll` (`28,410,880 B`), `liblapack.dll` (`180,736 B`)
- `sundials_core.dll`, `sundials_cvodes.dll`, `sundials_idas.dll`, `sundials_sunlinsollapackdense.dll`, `sundials_sunlinsollapackband.dll`, `sundials_sunmatrixdense.dll`, `sundials_sunmatrixband.dll`
- `hdf5.dll`, `fmt.dll`, `yaml-cpp.dll`, `zlib.dll`, `szip.dll`
- `libcurl.dll`, `libcrypto-3-x64.dll`, `libssh2.dll`, `psl-5.dll`, `icuuc79.dll`, `icudt79.dll`
- Release VC Runtime & UCRT forwarders: `MSVCP140.dll`, `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll`, `api-ms-win-core-synch-l1-2-0.dll`, `api-ms-win-crt-*.dll` (11 DLLs)

---

## 3. Live Cantera 3.2.0 Verification Results (`verify_live_matrix.json` & `metrics_*.json`)

| Case | Mode / Conditions | Expected | Observed Live Cantera 3.2.0 | Status |
| --- | --- | --- | --- | :---: |
| **`B05 HP`** | `CH₄ + 2 O₂ + 7.52 N₂`, `298.15 K, 1 bar` | `2224.78 K` | **`2224.7843 K`** / `1.0000 bar` (real residuals: `C −8.24e-18`, `H +2.95e-17`, `O −3.47e-18`, `N −2.78e-17 kmol`) | **PASS** |
| **`SV CR=10 Frozen`** | `CR = V₁/V₂ = 10`, `Frozen = ON` | `687.15 K / 23.0471 bar` | **`687.1493 K / 23.0471 bar`** | **PASS** |
| **`SV CR=10 Eq`** | `CR = V₁/V₂ = 10`, `Frozen = OFF` | `685.89 K / 23.0049 bar` | **`685.8919 K / 23.0049 bar`** (residuals `≤ 1.11e-16 kmol`) | **PASS** |
| **`R « P → SP 0.5 bar`** | `B05 HP` → `R « P` → `SP 0.5 bar` | `~1993.11 K` | **`2224.7843 K → 1993.1137 K`** / `0.5000 bar` (`20` species incl. `10` trace) | **PASS** |
| **Live `T` Sweep** | `B05`, `TP`, `1200–2400 K`, 25 pts | `25/25` live | **`25/25 succeeded`, `0 failed`, `305.45 ms`** (`Live · Cantera 3.2.0`) | **PASS** |
| **`.gaseq.json` Save/Open** | `schema 1.0` atomic save & reload | Roundtrip ok | **`ok: true`, `has_snapshot: true`**, feed/units/mode preserved | **PASS** |
| **`DataMismatch` Guard** | Switch to `nasa21_gas.yaml`, open `nasa22` file | Rejected | **`error_kind: "DataMismatch"`**, `"project and active catalog hashes differ"` | **PASS** |
| **`Infeasible` Farkas** | Disable all C-bearing products | Farkas proof | **`error_kind: "Infeasible"`**, `y·b = -1/1000 < 0`, `y = [C: -1]`, `0/15` negative (`exact missing-carrier proof`) | **PASS** |

---

## 4. Stress, Race & Alignment Gates (§2.3 / §6.3)

### 4.1 500-Row Virtual Scroll `3 × 30 s` + Background Cantera `TP` Every `250 ms` (`stress_scroll_500.json`)

| Round | Frames | `p50` (ms) | `p95` (ms) | `p99` (ms) | Background `TP` Completed |
| :---: | :---: | :---: | :---: | :---: | :---: |
| 1 | `1,678` | `17.6` | **`18.2`** | `18.6` | `119 / 120` |
| 2 | `1,701` | `17.6` | **`18.2`** | `18.6` | `119 / 120` |
| 3 | `1,705` | `17.6` | **`18.2`** | `18.6` | `119 / 120` |

**Worst-round `p95 = 18.2 ms` (`<= 33 ms` PASS)**.

### 4.2 `100×` Rapid Edit / Compute / Cancel Race (`stress_race_100.json`)

- **Iterations:** `100` (`start_rev: 1 → end_rev: 101`, cancel interleaved every 7th request)
- **Completed:** `100 / 100`
- **Stale Overwrites:** **`0`** (**PASS**)

### 4.3 5-Slot Decimal-Point Alignment (`getBoundingClientRect().x` spread, target `<= 1 px`)

| Case | DPR | `reactants_X` | `products_X` | `products_ppm` | `props_left` | `props_right` |
| --- | :---: | :---: | :---: | :---: | :---: | :---: |
| `desktop_dark_b05_live` (`1280×800`) | `1.0` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `desktop_light_b05_live` (`1280×800`) | `1.0` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `desktop_sv_cr10_eq_dark` (`1280×800`) | `1.0` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `desktop_r_from_p_sp_dark` (`1280×800`) | `1.0` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `desktop_solid_fallback` (`1280×800`) | `1.0` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `dpr_150` (`force-device-scale-factor=1.5`) | `1.5` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `dpr_200` (`force-device-scale-factor=2.0`) | `2.0` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |

---

## 5. Fixes for `W3-UI-IMPL` Minor Visual Items & Screenshot Proofs

1. **Sweep SVG & `2400×1600` PNG Export:** Now uses `font-family="Consolas, 'JetBrains Mono', monospace"`, explicit left (`T (K)`), right (`X_OH (−)`), and bottom (`Temperature T (K)`) axis titles, and explicit solid/dashed legend. Verified programmatically: `SVG_BYTES=5413`, `SVG_HAS_PATH=True`, `SVG_HAS_TEXT=True`, `SVG_HAS_IMAGE=False`, `SVG_HAS_CONSOLAS=True`, `PNG_SIZE=(2400, 1600)`.
2. **Diagnostics Drawer Spacing:** Dedicated `.resid-row` and `.diag-note` spacing with subtle hairlines for `SOLVER PATH`, `ELEMENT RESIDUALS`, and `TARGET RESIDUALS`.
3. **`PPM · MOLAR` Exponent Spacing:** Unified `padding-left: .6ch` on `.num i:last-child` with `5ch` exponent slot so `4.9715 e-1` / `3.5146 e-6` matches `Xᵢ` while preserving **`0 px`** decimal alignment.

### Real Tauri v2 `1280×800` `PrintWindow` Captures (`evidence/w5/w5_ui/`)

- `desktop_dark_b05_live.png` (`211,753 B`, Dark · Mica · `Solved · Cantera 3.2.0` · `2224.78 K`)
- `desktop_light_b05_live.png` (`219,191 B`, Light · opaque white tables)
- `desktop_sv_cr10_eq_dark.png` (`213,965 B`, `SV CR=10 Eq = 685.89 K / 23.0049 bar`)
- `desktop_r_from_p_sp_dark.png` (`162,088 B`, `R « P → SP 0.5 bar = 1993.11 K`)
- `desktop_sweep_live_dark.png` (`88,779 B`, live Cantera `T` Sweep `1200–2400 K`, crisp `Run` button)
- `desktop_drawer_live_dark.png` (`223,929 B`, real element residuals & provenance hashes)
- `desktop_solid_fallback.png` (`200,858 B`, `-Solid` fallback chrome without Mica)
- `desktop_sweep_live.svg` (`5,413 B`, pure vector SVG, `0` `<image>`)
- `desktop_sweep_live_2400x1600.png` (`197,403 B`, `2400×1600` RGBA PNG)

---

## 6. `UI_DESIGN_SYSTEM.md` §08 Anti-Freehand Redline Checklist

| # | Requirement | Status | Evidence |
| --- | --- | :---: | --- |
| 1 | Token-only colors outside verbatim `tokens.css`; no arbitrary shadows/gradients | **PASS** | Static regex scan: `COLOR_HITS=0` |
| 2 | 38px frameless titlebar, 3 tabs, 32px strip, 96px rail, twin tables, 268px overlay drawer | **PASS** | DOM boxes: `header=38`, `strip=32`, `thermal=288`, `drawer=268` |
| 3 | 1280×800 first frame: 10 prop rows, units, input markers, Φ, elements, checkboxes, opaque tables, bars | **PASS** | Verified in `desktop_dark_b05_live.png` & `desktop_light_b05_live.png` |
| 4 | Exact fonts/row height/icons; 0 emoji; dot spread ≤1px; HC & reduced-motion media rules | **PASS** | `EMOJI_HITS=0`; `0 px` across DPR `1.0 / 1.5 / 2.0` |
| 5 | Raw names (`C2H2,acetylene`), catalog hash binding, IME guard, real residuals, no fake zeros | **PASS** | Real `1e-17` residuals; `DataMismatch` & `Infeasible` Farkas verified |
| 6 | Dual-axis curve, Log break/count, `Live · Cantera 3.2.0` vs `SAMPLE`, Species read-only Horner plot | **PASS** | Live `25/25` sweep + pure vector SVG + `2400×1600` PNG |
| 7 | Fully offline (`0` CDN/remote URLs), frameless drag/min/max/close, Mica + `-Solid` fallback | **PASS** | `URL_HITS=0`; isolated portable run (`loaded_native_modules.json`) |
| 8 | Real `1280×800` Dark+Light Tauri screenshots, drawer, SV, R«P, sweep, solid fallback | **PASS** | All 7 `PrintWindow` PNGs captured & visually reviewed |
| 9 | 500-row scroll `3×30s` `p95 <= 33 ms`, `100×` race `0` stale overwrites, editable SVG, `2400×1600` PNG | **PASS** | Worst `p95 = 18.2 ms`; `0` stale overwrites |
