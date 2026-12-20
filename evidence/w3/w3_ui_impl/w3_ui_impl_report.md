# W3-UI-IMPL Report — Argus × Arke Tauri v2 Desktop Shell, `SV CR=10` & Linux Preflight

> **Date:** 2026-12-20  
> **Scope:** Standalone Tauri v2 (`=2.8.5`) workspace `E:\gaseq-rust\gaseq-rs\spikes\w3_tauri_shell\` referencing read-only `crates/gaseq-domain`.  
> **Isolation Verified:** Zero edits to `crates/`, `Cargo.toml`, `Cargo.lock`, `data/`, `scripts/`, `reviews/`, `evidence/w1/`, `evidence/w2/`, `spikes/w2_ui/`, or `.git/`. Zero dependency on `crates/gaseq-backend-cantera` (parallel `W3-T2`). On Linux VM `wd@192.168.137.128`, writes were restricted exclusively to `/home/wd/gaseq-rs-w1/w3_ui_linux/` (no `sudo apt install`, no Conda changes, no edits to `/home/wd/gaseq-rs-w1/repo/`).

---

## 1. Build Provenance & Checksums

| Artifact | Value |
| --- | --- |
| Windows Host | Microsoft Windows 11 (`10.0.26200.0`, Build 26200) |
| Rust Toolchain | `rustc 1.85.0` / `cargo 1.85.0` (`--offline` using cached W2 registry) |
| Tauri Version | `tauri =2.8.5`, `tauri-runtime =2.8.0`, `tauri-runtime-wry =2.8.1`, `tauri-utils =2.7.0` |
| Executable | `E:\gaseq-rust\gaseq-rs\spikes\w3_tauri_shell\target\debug\w3-tauri-shell.exe` |
| **EXE SHA-256** | **`110F7FB40BC25D715814EC2EB45D680EA7FC67CF57CEDA04FCFF00033C79913F`** |
| Unit Tests | `cargo test --offline -- --nocapture` — **6 passed, 0 failed, 0 warnings** |
| Catalog Read-Only | `data/catalogs/nasa22_gas_he.yaml` (22 species, incl. `C2H2,acetylene`, `Ar`, `He`) |
| B05 CEA2 Reference | `evidence/w2/cea_ref/raw_out/B05_CH4_air_phi1p0_1bar_HP.out` (SHA-256 verified: `9f42df4f...`) |
| Linux Precheck Binary | `/home/wd/gaseq-rs-w1/w3_ui_linux/gaseq-ui-precheck` (zero WebKitGTK/GTK linkage) |
| Linux Precheck SHA-256 | See `evidence/w3/w3_ui_impl/linux_precheck/precheck_sha256.txt` |

---

## 2. Static Redline Scan Proof

Automated regex scan across `spikes/w3_tauri_shell/web/` (`index.html`, `app.css`, `app.js`, `structures.js`), excluding verbatim `tokens.css`:

- **Raw hex / `rgb()` / `rgba()` / `hsl()` / `hsla()` literals outside `tokens.css`:** **0**
- **Emojis:** **0**
- **External/CDN URLs (`http://`, `https://`, fonts, scripts, icons):** **0** (only `xmlns="http://www.w3.org/2000/svg"` XML namespace inside `app.js:818` for standalone vector SVG generation)
- **CSP:** `default-src 'self'; connect-src ipc: http://ipc.localhost; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'`
- **`tokens.css`:** Verbatim copy of `UI_DESIGN_SYSTEM.md` §02 Dark & Light `:root` CSS Token block.

---

## 3. Owner Priority Verifications

### 3.1 Dynamic `Selected Reactant` Card (Not a Static Logo)
- Card header explicitly reads **`SELECTED REACTANT`**.
- Reviewed, CSS-variable-only SVG ball-and-stick illustrations are provided for 10 standard feed species: `CH4`, `O2`, `N2`, `H2`, `H2O`, `CO`, `CO2`, `NH3`, `Ar`, `He`.
- **Dynamic switching proof:**
  - `tauri_v3_dark_100.png`: `CH4` selected → tetrahedral illustration, `Fuel`, `Methane · CH₄`, `16.043 g/mol`, `9.506 %`, `Species data →`.
  - `tauri_v3_reactant_o2_or_collapsed.png`: `O2` selected → diatomic double-bond illustration, `Oxidizer`, `Oxygen · O₂`, `31.998 g/mol`, `19.011 %`, `Species data →`.
- **Hard Rule ① (unreviewed species):** Any species outside the 10 reviewed entries automatically hides `#mol` SVG and renders `No reviewed structure · 无已审结构 (illustration hidden)`.
- **Hard Rule ② (auto-collapse):** When feed rows **`>= 6`** OR available remaining height **`< 145px`**, the card collapses into a compact 28px bar (`Selected Reactant | H₂O | Diluent | Auto-collapsed (6 rows ≥ 6) | Species data →`) so data rows retain full visibility. Verified in `tauri_v3_reactant_6rows_collapsed.png` & `metrics_reactant_6rows.json` (`collapsed: true, has_svg: false, height: 28`).

### 3.2 Classic Gaseq Modes & Explicit `SV CR = V₁/V₂` (Variable-$c_p(T)$ Frozen Solver)
- `Problem Type` covers **`TP`**, **`HP`**, **`UV`**, **`SP`**, **`SV`**.
- Dynamic `32px` control strip derives:
  - `TP`: `Target T₂` + `Target P₂`
  - `HP`: `Target P₂`
  - `UV`: `V₂/V₁`
  - `SP`: `Target P₂` + linked read-only `P₂/P₁`
  - **`SV`**: explicit **`CR (V₁/V₂)`** input + linked read-only `V₂/V₁` and `v₂` (with `m³/kg` units)
- When **`Frozen = ON`**, `gaseq-domain` executes real variable-$c_p(T)$ NASA-7 thermo (`evaluate_nasa7`) + safeguarded Brent root finding (`bounded_brent`). All 5 modes pass unit tests (`solves_all_five_frozen_modes`).
- When **`Frozen = OFF`** (Equilibrium): exact unchanged B05 `HP` displays the verified W2-T2 CEA2 reference snapshot (`CEA2 · HP`), with `ELEMENT BALANCES` honestly reporting **`Residuals   Not reported (CEA2 printout)`** (no fabricated `0.00e+0`). Modified/other equilibrium inputs honestly display `W3-T2 Cantera 3.2 backend merge pending` without faking equilibrium results.

#### Real Rust Numerical Log — `CH₄ + 2 O₂ + 7.52 N₂` @ `298.15 K, 1 bar`, `SV`, **`CR = 10.00`**, `Frozen = ON`

| Quantity | Initial State (1) | Compressed State (2) — Variable $c_p(T)$ | Constant-$\gamma_1$ Estimate (`γ₁ = 1.387039`) |
| --- | ---: | ---: | ---: |
| `T` (K) | `298.1500` | **`687.1493`** | `726.8987` (real is **`−39.7494 K`** lower) |
| `P` (bar) | `1.0000` | **`23.0471`** (`2,304,710.13 Pa`) | `24.3803` (real is **`−5.468%`** lower) |
| `v` (m³/kg) | `0.897085` | `0.089708` (`CR = 10.0000`) | — |
| `ρ` (kg/m³) | `1.114722` | `11.147223` (`10×`) | — |
| `s` (kJ/(kg·K)) | `7.24749567` | `7.24749567` | — |
| **`|s₂ − s₁|`** | — | **`1.332e-14 kJ/(kg·K)`** | — |
| `c_p` (kJ/(kg·K)) | `1.078282` | `1.217952` | constant `1.078282` |
| `Γ_s` (`c_p/c_v`) | `1.387039` | `1.328093` | constant `1.387039` |
| `a_frz` (m/s) | `352.7451` | `524.0094` | — |

---

## 4. Windows 11 Tauri v2 Screenshots & DPI Decimal-Slot Alignment

All screenshots were captured directly from real frameless `w3-tauri-shell.exe` WebView2 windows via Win32 `PrintWindow(PW_CLIENTONLY | PW_RENDERFULLCONTENT)` (no HTML/browser substitution!).

| File | Description | Logical Size | Bytes | Visual QA |
| --- | --- | --- | ---: | --- |
| `tauri_v3_dark_100.png` | Equilibrium `B05` · Dark · Mica active | `1280×800` | `214,452` | PASS |
| `tauri_v3_light_100.png` | Equilibrium `B05` · Light · Opaque white tables | `1280×800` | `222,029` | PASS |
| `tauri_v3_sv_cr10_dark.png` | `SV` + `CR = 10.00` + `Frozen = ON` real var-$c_p(T)$ solve | `1280×800` | `194,093` | PASS |
| `tauri_v3_reactant_o2_or_collapsed.png` | `Selected Reactant` switched to `O₂` (double bond) | `1280×800` | `212,083` | PASS |
| `tauri_v3_reactant_6rows_collapsed.png` | 6 feed rows → auto-collapsed `Selected Reactant` bar | `1280×800` | `122,877` | PASS |
| `tauri_v3_sweep_dark.png` | Sweep Log dual-Y-axis (`77 skipped` break) + toast | `1280×800` | `105,070` | PASS |
| `tauri_v3_species_dark.png` | `Species` `nasa22_gas_he.yaml` · `C2H2,acetylene` · Horner `C_p(T)` | `1280×800` | `109,175` | PASS |
| `tauri_v3_drawer_dark.png` | `268px` right overlay `Diagnostics` drawer (no fake zeros) | `1280×800` | `232,527` | PASS |
| `tauri_v3_solid_fallback.png` | `-Solid` fallback chrome (`--bg-chrome-solid`, no Mica) | `1280×800` | `203,672` | PASS |
| `w3_sweep_log_sample.svg` | Standalone editable vector SVG export (`SAMPLE`) | `1200×800` | `30,412` | Export OK |
| `w3_sweep_log_sample_2400x1600.png` | Standalone PNG export (`SAMPLE`, `2400×1600`) | `2400×1600` | `178,217` | PASS (minor font/legend nits) |

### 5-Slot Decimal-Point Alignment (`getBoundingClientRect().x` spread, target `<= 1.0 px`)

| Case | DPR | Logical Viewport | `reactants_X` | `products_X` | `products_ppm` | `props_left` | `props_right` |
| --- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `dark_100` | `1.0` | `1280×800` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `light_100` | `1.0` | `1280×800` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `sv_cr10_dark` | `1.0` | `1280×800` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `reactant_o2_dark` | `1.0` | `1280×800` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `reactant_6rows` | `1.0` | `1280×800` | **`0 px`** | — | — | **`0 px`** | **`0 px`** |
| `drawer_dark` | `1.0` | `1280×800` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `solid_fallback` | `1.0` | `1280×800` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `dark_150` (`1920×1200` phys) | `1.5` | `1280×800` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `light_150` (`1920×1200` phys) | `1.5` | `1280×800` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `dark_200` (`2560×1600` req*) | `2.0` | `1280×726*` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |
| `light_200` (`2560×1600` req*) | `2.0` | `1280×726*` | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** | **`0 px`** |

> *Note:* During our first pass, `props_left` measured `8 px` due to asymmetric `padding: 0 24px 0 8px` on `.prop button`. Changing to symmetric `padding: 0 24px` reduced every column in every theme and DPR to **exact `0 px`**. At `DPR=2.0`, Windows clamped top-level window height to the monitor's work area (`726` logical px = `1452` physical px).

---

## 5. Linux VM WebKitGTK 4.1 Probe & Standalone Precheck

- **VM:** `wd@192.168.137.128` — Ubuntu 22.04.5 LTS (`6.8.0-149-generic`, `x86_64`)
- **Workspace:** `/home/wd/gaseq-rs-w1/w3_ui_linux/` (no system packages installed, no Conda/repo edits)
- **Environment State:**
  - **Runtime `.so` libs INSTALLED:** `libwebkit2gtk-4.1-0 (2.50.4)`, `libgtk-3-0 (3.24.33)`, `libjavascriptcoregtk-4.1-0 (2.50.4)`, `libsoup-3.0-0 (3.0.7)`, `libayatana-appindicator3-1 (0.5.90)`
  - **Chinese fonts INSTALLED:** 74 CJK families (`Noto Sans CJK`, `AR PL UKai CN`, `AR PL UMing CN`, `Droid Sans Fallback`)
  - **Display/Session:** `DISPLAY=<unset>`, `WAYLAND_DISPLAY=<unset>`, `XDG_SESSION_TYPE=tty`, `Xvfb`/`xvfb-run` missing
  - **Build `-dev` headers & tools MISSING:** `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libjavascriptcoregtk-4.1-dev`, `libsoup-3.0-dev`, `pkg-config`, `xvfb`
- **Standalone Prechecker (`gaseq-ui-precheck`):**
  - Compiled cleanly with `/home/wd/gaseq-rs-w1/.rustup/toolchains/1.85.0-x86_64-unknown-linux-gnu/bin/rustc --edition=2021 -O`.
  - **`ldd.log`:** Only `linux-vdso.so.1`, `libgcc_s.so.1`, `libc.so.6`, `ld-linux-x86-64.so.2` — **strictly zero linkage to WebKitGTK/GTK**.
  - **`precheck_runtime.log`:** **`EXIT_CODE=0`** (runtime libs verified present; prints missing optional dev/xvfb packages).
  - **`precheck_build.log`:** **`EXIT_CODE=2`** (safely blocked; exact apt list printed).
  - **`precheck_sim_missing.log`:** **`EXIT_CODE=2`** (simulated missing runtime libs safely intercepted with bilingual diagnostics and offline apt package list).
- **Linux Tauri v2 GUI Build/Launch Status:** **HOLD** — accurately blocked by missing `libwebkit2gtk-4.1-dev` / `pkg-config` / `xvfb` (not installed per read-only constraint; never faked). Exact install command recorded by prechecker:
  ```bash
  sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libjavascriptcoregtk-4.1-dev libsoup-3.0-dev pkg-config xvfb
  ```

---

## 6. `UI_DESIGN_SYSTEM.md` §08 Anti-Freehand Redline Checklist

| # | Redline Requirement | Status | Evidence / Notes |
| --- | --- | :---: | --- |
| 1 | Token-only colors outside `tokens.css`; no arbitrary shadows/blue CTA/gradients | **PASS** | Static regex scan: 0 raw color literals outside verbatim `tokens.css`. |
| 2 | 38px frameless titlebar, 3 horizontal tabs, 32px strip, 96px rail, twin tables, 268px overlay drawer | **PASS** | Verified in DOM boxes (`header=38`, `strip=32`, `drawer=268`, `thermal=288`). Note: 96px rail adds `CSV` button per task's explicit TSV/CSV export requirement. |
| 3 | 1280×800 first frame: 10 prop rows, units, input markers, Φ, elements, checkboxes, opaque tables, proportion bars | **PASS** | Verified in `tauri_v3_dark_100.png` & `tauri_v3_light_100.png`; 12 complete product rows, 10 visible prop rows, zero bleed-through. |
| 4 | Exact fonts/scale/row height/icons/line widths; zero emoji; dot spread ≤1px; contrast/HC/reduced-motion | **PASS** | 0 emoji; Lucide inline SVG paths verbatim; all 5 columns `0 px` at 100%/150%/200%. HC & reduced-motion CSS media rules included. |
| 5 | Raw names (`C2H2,acetylene`), catalog binding, IME guard, no fake zeros/stale overwrite/silent phase drop | **PASS** | `C2H2,acetylene` preserved in Species & RFC 4180 CSV/TSV; IME guard wired (`compositionstart`/`compositionend`/`isComposing`/`229`); CEA2 residuals honestly `Not reported`. |
| 6 | Dual-axis curve, Log non-positive break + count, `SAMPLE` labeled, Species read-only Horner plot | **PASS** | `77 skipped` Log break in `tauri_v3_sweep_dark.png`; `w3_sweep_log_sample.svg` + `2400×1600` PNG exported. Minor note: standalone PNG/SVG uses `monospace` fallback font (serif on this host) and omits explicit `T (K)`/`X_OH (−)` axis unit titles; Species plot uses `J/(mol·K)` matching `ui_design_preview.html`. |
| 7 | Fully offline (0 CDN/remote fonts), real frameless drag/min/max/close, Win11 Mica + `-Solid` fallback | **PASS** | 0 external URLs; `decorations:false`; Win32 `Mica active (Win11 build 26200)` verified in `dark_100`, `Fallback: -Solid flag requested` verified in `solid_fallback`. |
| 8 | Real 1280×800 Dark+Light Tauri screenshots, 100/150/200% checks, drawer, species comma name, solid fallback | **PASS (partial minor)** | All 9 real Tauri v2 `PrintWindow` screenshots + 100/150/200% DOM metrics included. Interactive OS IME candidate popup & real Windows High Contrast toggle remain manual checks (`HOLD` for W5-UI). |
| 9 | Dual-platform keyboard, cross-screen, offline disconnect, 500-row scroll 30s×3 p95 ≤33ms, 100× edit/compute race | **HOLD** | Deferred to W5-UI / W8 formal qualification gates per §08 ("未测不得给分"). |

---

## 7. Quick 3-Second Launch Commands

```powershell
# Default Dark · Win11 Mica
E:\gaseq-rust\gaseq-rs\evidence\w3\w3_ui_impl\run_w3_tauri_shell.ps1

# Light Theme
E:\gaseq-rust\gaseq-rs\evidence\w3\w3_ui_impl\run_w3_tauri_shell.ps1 -Light

# Solid Fallback (no Mica)
E:\gaseq-rust\gaseq-rs\evidence\w3\w3_ui_impl\run_w3_tauri_shell.ps1 -Solid

# SV Compression Ratio CR=10 (Frozen variable-cp(T))
E:\gaseq-rust\gaseq-rs\evidence\w3\w3_ui_impl\run_w3_tauri_shell.ps1 -Mode SV -Frozen -Cr 10

# Species View (C2H2,acetylene)
E:\gaseq-rust\gaseq-rs\evidence\w3\w3_ui_impl\run_w3_tauri_shell.ps1 -View species -Species "C2H2,acetylene"
```

### Minor Notes Logged for Next Iteration (W5-UI)
1. Standalone exported `w3_sweep_log_sample_2400x1600.png`: add explicit `T (K)` / `X_OH (−)` axis titles, legend, and `"Consolas, monospace"` font declaration.
2. Diagnostics drawer `SOLVER PATH` row: slight extra horizontal gap for `Element residuals` / `Not reported (CEA printout)`.
3. `Species` plot label alignment: decide in W5-UI between `C_p(T)` in `J/(mol·K)` (current `ui_design_preview.html` 1:1) vs dimensionless `C_p/R` (§06 prose).
4. `PPM · MOLAR` scientific rows (`4.9715e-1`) can match `Xᵢ` spacing (`4.9715 e-7`) if desired in a future visual revision signed by Astra/Carbon.
