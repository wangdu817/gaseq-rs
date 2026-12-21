# Gaseq-RS v1.0.0

Release artifacts for **Gaseq-RS v1.0.0** (Windows x64, 100% offline-capable).

## Artifacts

| File | Description | SHA-256 |
| --- | --- | --- |
| `Gaseq-RS-v1.0.0-windows-x64-setup.exe` | Windows installer (backend: `iexpress_sfx`; default `%LOCALAPPDATA%\Programs\Gaseq RS`, Start Menu shortcut, `uninstall.ps1`) | `d9d141167810c6e650c15bce4f7d991202a0518efbc8eecaaf9dfa525b8eeaab` |
| `Gaseq-RS-v1.0.0-windows-x64-portable.zip` | Portable ZIP archive (`gaseq-desktop.exe`, 36 private DLLs, `data/catalogs/`, bilingual README, notices, SPDX 2.3 SBOM) | `2e6f237d9556fcfb104fd99aea10558165e511cdc67fbf46ad890d646fa508db` |
| `Gaseq-RS-v1.0.0.nsi` | Reusable NSIS installer template | `1e7d56bb1b59092be067c584fd6dc2e0c35953d09fb9be01b0d849bdf65e9846` |

## Highlights

- **Modes**: `TP`, `HP`, `UV`, `SP`, `SV (CR)` (Frozen & Equilibrium) with variable c_p(T) thermodynamics and bounded `Sweep` + SVG / `2400x1600` PNG export.
- **Multiphase & Waves**: Graphite `C(gr)` multiphase equilibrium (6/6), incident/reflected normal shocks (10/10 + 2/2 sub-CJ guard + 2/2 overdriven), CJ detonation (6/6).
- **Multi-Catalog Workbench**: Built-in `NASA-22`, `NASA-23+C(gr)`, and cleaned **`C3Mech V4.2.0-rc.3`** (`CC-BY-4.0`, 5,115 clean / 219 quarantined), plus one-click local Burcat `.dat` import, per-species conflict arbitration, single-species CRUD with `30+30` continuity gate, and `schema 2.0` project snapshots.
- **Localization & UX**: English / Simplified Chinese switch, Windows 11 Mica dark/light themes, 100% offline.

## Burcat Database Notice

Alexander Burcat's `THERM.DAT` is **not redistributed** in this release. Users can download it from https://respecth.elte.hu/burcat.php and import it locally via the Thermo DB workbench.

## C3Mech V4.2.0 Attribution (`CC-BY-4.0`)

See `data/catalogs/c3mech_v420/LICENSE`, `CITATION.cff`, and `USAGE_TERMS.md`. Cite Pratali Maffei et al. (2025, 2026) and Girhe et al. (2026, ChemRxiv https://doi.org/10.26434/chemrxiv.15011965/v1).
