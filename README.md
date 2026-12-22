[English](README.md) | [简体中文](README.zh-CN.md)

# Gaseq-RS

**A high-precision, offline-first combustion & chemical equilibrium desktop workbench built in Rust + Cantera 3.2.0.**

[![Version](https://img.shields.io/badge/version-v1.0.1-blue.svg)](#)
[![License](https://img.shields.io/badge/license-BSD--3--Clause-green.svg)](LICENSE)
[![Cantera](https://img.shields.io/badge/engine-Cantera%203.2.0-orange.svg)](https://cantera.org/)
[![Platform](https://img.shields.io/badge/platform-Windows%2011%20%7C%20Ubuntu%2022.04-lightgrey.svg)](#build-from-source)
[![Offline](https://img.shields.io/badge/runtime-offline--first-teal.svg)](#quick-start--offline-installation)

Gaseq-RS modernizes the classic gas-phase chemical equilibrium workflow with deterministic **Cantera 3.2.0** VCS thermodynamics, a pure-Rust multi-catalog NASA-7 database engine (`gaseq-thermo-db`), provenance-tracked project files (`schema 2.0`), and a native bilingual (EN / 中文) desktop interface with Windows 11 Mica dark/light themes.

---

## What's new in v1.0.1

- C3Mech V4.2.0 is the default active library. Element symbols `AR` and `HE` are normalized to `Ar` and `He`.
- **Set Φ** supports multiple fuels and arbitrary catalog species. Confirm species roles and choose whether to scale the fuel or oxidizer group, preserving proportions within that group. Start with any of nine example mixtures and find reactants with the searchable ComboBox.
- Hover over equilibrium modes for explanations. The redesigned **Species** view includes a thermodynamic chart and a single-point calculator. The default temperature sweep is **300–1000 K**.
- **Copy All**, **Copy Properties**, and **Copy Products** share deduplicated TSV output. Product rows include `mass_fraction`.
- The optional Windows update check uses WinHTTP and GitHub Releases. Solving and library access work offline. Installed builds verify the downloaded installer against `SHA256SUMS.txt` before it can be run. Portable users download and check the full ZIP.

## v1.0.1 Feature Matrix

| Category | Capability | Notes |
| --- | --- | --- |
| **Equilibrium & Frozen Modes** | `TP`, `HP`, `UV`, `SP`, `SV (CR)` | Both **Frozen** and **Equilibrium** paths with variable $c_p(T)$ thermodynamics (NASA-7 polynomials) and analytical/FD-verified response derivatives ($c_p$, $c_v$, $a$, $c_p/c_v$, $\Gamma_s$). |
| **State Transfer** | `R » P` and `R « P` | Exact bit-level mole/composition transfer with trace-species preservation, staleness detection, and `DataMismatch` protection. |
| **Parametric Sweep & Export** | Bounded `Sweep` + Vector SVG / PNG | Linear & logarithmic axis sweeps ($T$, $P$, $\Phi$) with fault isolation, instant cancellation, pure vector **SVG** export, and **`2400×1600` PNG** export. |
| **Multiphase Graphite** | Solid `C(gr)` condensation | `nasa_gas_graphite_23.yaml` (21 gas + `C3H8` + pure solid `C(gr)`, $\rho = 2160\text{ kg/m}^3$), verified across fuel-rich phase boundaries. |
| **Normal Shocks** | Incident & Reflected (`Frozen` / `Equilibrium`) | Exact Rankine-Hugoniot solver with **sub-CJ physical-branch guard** (`NoPhysicalBranch`) and overdriven stationary-wall reflection. |
| **Detonation** | **Chapman-Jouguet (CJ)** | 257/513-point scan + golden-section refinement, independent Hugoniot tangent verification, and sonic tangency checks. |
| **Multi-Catalog Workbench** | Built-in + Local Import + Conflict Arbitration | Ships with `NASA-22`, `NASA-23+C(gr)`, and cleaned **`C3Mech V4.2.0-rc.3`** (`5,115` clean / `219` quarantined). Supports one-click local **Burcat `.dat`** import, Burcat 18-col safe header parsing, and **per-species conflict arbitration** (`per_species_override`) with `298.15–3000 K` comparison curves. |
| **Species CRUD & Gate** | Single-species Add / Edit / Delete | Enforced **`30+30` thermodynamic continuity gate** ($\Delta c_p/R$, $\Delta h/RT$, $\Delta s/R$ at $T_{\text{mid}}$), strict Fortran float & element-slot validation. |
| **Project Format** | `.gaseq.json` **`schema 2.0`** | Lossless upgrade from `schema 1.0`, deterministic JSON serialization, embedded 14-coefficient offline snapshots for non-built-in species, SHA-256 verification. |
| **Desktop UX** | Bilingual **EN / 中文**, Mica Dark/Light | High-DPI responsive layout (100% / 150% / 200%), 3-state reviewed molecule SVG card, diagnostics drawer, `Ctrl+K` command palette, and offline-first operation. |

---

## Verification Summary (W2–W9 Measured Results)

All metrics below are copied directly from the accepted cross-platform qualification reports in `evidence/w3/`–`evidence/w9/` (Windows 11 Pro build 26200 & Ubuntu 22.04.5 LTS, Cantera `3.2.0`, Rust `1.85.0`).

| Suite | Coverage | Reference | Max Error / Residual | Status |
| --- | --- | --- | --- | --- |
| **Group B (Gas Core)** | **16/16** (`TP`/`HP`/`UV`) | NASA Glenn `FCEA2.exe` | `max |ΔT| = 0.00468 K` (`B06`), `max |ΔX| = 4.961e-6` (`B09`), `max rel Δρ = 6.237e-5` (`B16`) | PASS (Win & Linux) |
| **Group D (Graphite `C(gr)`)** | **6/6** (`TP`/`HP`) | NASA Glenn `FCEA2.exe` | `max |ΔT| = 0.806 K` (`D03`), `max |ΔX_C(gr)| = 2.41e-4`, element residual **`9.71e-17 kmol/kg`** | PASS (Win & Linux) |
| **Group E (Normal Shocks)** | **10/10** valid original cards | NASA Glenn `FCEA2.exe` / same-thermo CEA | Original CEA **`≤ 0.1547%`** (`E06 T5`), same-thermo CEA **`≤ 0.0077%`**, mass residual **`1.30e-11`** | PASS (Win & Linux) |
| **Group E (Sub-CJ & Overdriven)** | **2/2** sub-CJ guard + **2/2** overdriven positive | CEA `SHCK` unconverged flags + same-thermo CEA | 2/2 sub-CJ cleanly rejected (`NoPhysicalBranch`); 2/2 overdriven **`≤ 0.00982%`** | PASS (Win & Linux) |
| **Group F (CJ Detonation)** | **6/6** (`H2`/`CH4`/`C2H2`) | NASA Glenn `FCEA2.exe` | `D_CJ ≤ 0.0494%`, `P_CJ ≤ 0.1058%`, `T_CJ ≤ 0.1090%`, sonic tangency residual **`7.63e-8`** | PASS (Win & Linux) |
| **Win–Linux Parity** | All `D`/`E`/`F` cards | Cross-platform IEEE-754 | Max relative difference **`1.074e-7`** (`F P_CJ_bar`) | PASS |
| **10,000-Cycle RSS Leak Test** | 5 modes × 2,000 cycles each | Cantera native lifecycle | **Win11**: `+0.1016 MiB` (`2k→10k`), **`+0` handles**, 0 failures<br>**Ubuntu**: **`+0.0000 MiB`** (`2k→10k`), **`+0` FD**, 0 failures | PASS |

> Detailed reports: [W3-T2 Backend](evidence/w3/w3_t2_backend/w3_t2_backend_report.md) · [W4-T1 Core](evidence/w4/w4_t1_core_report.md) · [W7 G4 Hardening](evidence/w7/w7_g4_hardening_report.md) · [W9-T1 Thermo DB](evidence/w9/w9_t1_thermo_db/w9_t1_thermo_db_report.md) · [W9-T2 Shock/CJ/Graphite](evidence/w9/w9_t2_shock_cj_gr/w9_t2_shock_cj_gr_report.md)

---

## Screenshots


| View | Preview |
| --- | --- |
| Gas Core (`B05 HP`, ZH Dark, Molecule Card) | ![B05 HP Chinese Dark](docs/screenshots/v1_zh_dark_b05_mol.png) |
| Multiphase Graphite (`D03`, ZH Dark) | ![Graphite D03 Chinese Dark](docs/screenshots/v1_zh_dark_graphite_d03.png) |
| Overdriven Equilibrium Shock (`E05b`, ZH Dark) | ![Shock E05b Chinese Dark](docs/screenshots/v1_zh_dark_shock_e05b.png) |
| CJ Detonation (`F04`, ZH Dark) | ![CJ Detonation F04 Chinese Dark](docs/screenshots/v1_zh_dark_cj_f04.png) |
| Multi-Catalog Conflict Arbitration (ZH Dark) | ![Thermo DB Conflict Chinese Dark](docs/screenshots/v1_zh_dark_db_conflict.png) |
| Multi-Catalog Conflict Arbitration (ZH Light) | ![Thermo DB Conflict Chinese Light](docs/screenshots/v1_zh_light_db_conflict.png) |

---

## Quick Start & Offline Installation

### Windows Installer (`setup.exe`)
1. Download the [Windows x64 installer](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.1/Gaseq-RS-v1.0.1-windows-x64-setup.exe) and check it against [SHA256SUMS.txt](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.1/SHA256SUMS.txt).
2. Run the native GUI installer built with **Inno Setup 6.7.3**, which replaces the legacy IExpress package. The default per-user install requires no administrator rights and uses `%LOCALAPPDATA%\Programs\Gaseq RS`. Launch from the Start Menu or uninstall from Windows Installed apps.

### Windows Portable Archive (`.zip`)
1. Download the [Windows x64 portable ZIP](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.1/Gaseq-RS-v1.0.1-windows-x64-portable.zip) and check it against [SHA256SUMS.txt](https://github.com/wangdu817/gaseq-rs/releases/download/v1.0.1/SHA256SUMS.txt).
2. Extract the entire ZIP to get a single application folder. Spaces, Unicode paths, and read-only NTFS permissions are supported.
3. Run `Gaseq-RS.exe`, the statically linked Rust launcher, from that folder. The launcher needs no bundled DLLs of its own. Keep the application's private runtime in `bin/` and its catalogs in `data/catalogs/`. Microsoft Edge WebView2 Runtime is required.

### WebView2 Offline Note
- **Windows 11** includes the Microsoft Edge WebView2 Evergreen Runtime out of the box.
- **Air-gapped Windows 10**: If WebView2 Evergreen is not installed, deploy Microsoft's verified x64 **Fixed Version** WebView2 package and set `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` to the folder containing `msedgewebview2.exe`.

### Optional: Local Burcat Thermodynamic Database Import
> **Redistribution Notice**: Due to licensing restrictions, Alexander Burcat's `THERM.DAT` is **NOT bundled** in any Gaseq-RS release or archive.

1. Download the official database directly from **[https://respecth.elte.hu/burcat.php](https://respecth.elte.hu/burcat.php)**.
2. In the **Thermo DB** workbench, import a local NASA-7 Burcat `.dat` or `.thr` file. Imported libraries persist in `%APPDATA%\Gaseq-RS\thermo_dbs\` and load automatically on subsequent starts.
3. Gaseq-RS safely parses Burcat's 18-column header remarks (preventing isomer collisions such as `C2H2` vs `C2H2 Vinylidene`), enforces the `30+30` continuity gate, and embeds 14-coefficient offline snapshots for any non-built-in species you save in a `schema 2.0` project file.

---

## Build from Source

Prerequisites: **Rust `1.85.0`**, **Cantera `3.2.0` C++ SDK** (conda-forge `libcantera-devel`), and a C++17 compiler (MSVC 14.44/v143 on Windows; GCC on Linux).

### Windows (PowerShell)
```powershell
# 1. Pure-Rust multi-catalog thermo DB engine (zero external crates)
cargo test --offline --manifest-path crates/gaseq-thermo-db/Cargo.toml

# 2. Build desktop app (release, locked)
Set-Location apps\gaseq-desktop
cargo build --release --locked --offline

# 3. Package portable ZIP + setup.exe + SHA256SUMS + release notes
Set-Location ..\gaseq-launcher
cargo build --release --locked --offline

Set-Location ..\..
pwsh -NoProfile -File scripts/build_release_v1.ps1 `
  -PortableDir evidence/w10/portable_stage `
  -Version 1.0.1 `
  -OutDir release_dist_v1.0.1
```

### Linux (Ubuntu 22.04 LTS)
System GUI prerequisites: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`.
```bash
cargo test --offline --manifest-path crates/gaseq-thermo-db/Cargo.toml
cargo build --release --locked --offline --workspace
```

---

## License, Citations & Acknowledgments

### Software License
Gaseq-RS source code is licensed under the **[BSD-3-Clause License](LICENSE)**. Third-party dependencies, native runtimes, and catalog provenance are documented in **[`docs/THIRD_PARTY_NOTICES.md`](docs/THIRD_PARTY_NOTICES.md)** and the SPDX 2.3 SBOM **[`docs/sbom.spdx.json`](docs/sbom.spdx.json)**.

### C3Mech V4.2.0 Data Attribution (`CC-BY-4.0`)
The bundled cleaned thermodynamic catalog in `data/catalogs/c3mech_v420/` (`c3mech_v420_clean.dat`, 5,115 clean records, 219 quarantined, `contains_burcat_data: false`) is derived from **C3Mech V4.2.0-rc.3** under **[Creative Commons Attribution 4.0 International (`CC-BY-4.0`)](data/catalogs/c3mech_v420/LICENSE)**. See [`CITATION.cff`](data/catalogs/c3mech_v420/CITATION.cff) and [`USAGE_TERMS.md`](data/catalogs/c3mech_v420/USAGE_TERMS.md). 

Upstream release and pinned commit. [C3Mech V4.2.0](https://github.com/C3Mech/C3Mech/tree/main/RELEASES/V4.2.0) · [`c44ea80f437a9d93a0081145f54883c6e7ffb000`](https://github.com/C3Mech/C3Mech/commit/c44ea80f437a9d93a0081145f54883c6e7ffb000)

Please cite:

- Pratali Maffei, L., Langer, R., Murakami, Y., Wagnon, S. W., Wang, P., Liu, J., Raza, M., Zhu, Y., Girhe, S., Schwenzer, C., Beeckmann, J., Klippenstein, S. J., Faravelli, T., Pitsch, H., Senecal, P. K., & Curran, H. J. (2025). *Modeling combustion chemistry using C3MechV4.0: An extension to mixtures of hydrogen, ammonia, alkanes, and cycloalkanes.* Applications in Energy and Combustion Science, 24, 100385. https://doi.org/10.1016/j.jaecs.2025.100385
- Pratali Maffei, L., et al. (2026). *Corrigendum to "Modeling Combustion Chemistry using C3MechV4.0: An extension to mixtures of hydrogen, ammonia, alkanes, and cycloalkanes".* Applications in Energy and Combustion Science, 26, 100462. https://doi.org/10.1016/j.jaecs.2026.100462
- **Girhe, S., Loffredo, F., Langer, R., & Pitsch, H. (2026).** *Ammonia combustion kinetic model optimization using elementary rate coefficient and global combustion data.* ChemRxiv preprint (under review at Combustion and Flame). https://doi.org/10.26434/chemrxiv.15011965/v1

### Toolchain, Method References & Acknowledgments

- Chris Morley, *Gaseq: A Chemical Equilibrium Program for Windows*. [Original Gaseq](http://www.gaseq.co.uk/)
- D. G. Goodwin, H. K. Moffat, I. Schoegl, R. L. Speth, & B. W. Weber (2025), *Cantera: An Object-oriented Software Toolkit for Chemical Kinetics, Thermodynamics, and Transport Processes*, Version 3.2.0. [Cantera](https://cantera.org/) · [Version DOI](https://doi.org/10.5281/zenodo.17620923) · [Project DOI](https://doi.org/10.5281/zenodo.1174508)
- Gordon, S., & McBride, B. J. (1994). *Computer Program for Calculation of Complex Chemical Equilibrium Compositions and Applications I. Analysis.* NASA RP-1311.
- McBride, B. J., & Gordon, S. (1996). *Computer Program for Calculation of Complex Chemical Equilibrium Compositions and Applications II. Users Manual and Program Description.* NASA RP-1311-P2.
- McBride, B. J., Zehe, M. J., & Gordon, S. (2002). *NASA Glenn Coefficients for Calculating Thermodynamic Properties of Individual Species.* NASA/TP-2002-211556.
- NASA Glenn CEA (`FCEA2`) provides reference benchmarks.
- J. E. Shepherd & S. Browne, *Shock and Detonation Toolbox*, Explosion Dynamics Laboratory, California Institute of Technology. Reference for numerical shock and CJ detonation methods. [SDToolbox](http://shepherd.caltech.edu/EDL/PublicResources/sdt/SDToolbox/)
- A. Burcat & B. Ruscic (2005), *Third Millennium Ideal Gas and Condensed Phase Thermochemical Database for Combustion with Updates from Active Thermochemical Tables*. ANL-05/20 and TAE 960. Local import only. The release does not redistribute this database. [Official mirror](https://respecth.elte.hu/burcat.php)
- Build toolchain and native libraries include Rust `1.85.0`, [Tauri v2](https://tauri.app/), [cxx](https://cxx.rs/), OpenBLAS, SUNDIALS, HDF5, yaml-cpp and fmt. [Third-party notices](docs/THIRD_PARTY_NOTICES.md) · [SPDX SBOM](docs/sbom.spdx.json)
