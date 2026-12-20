# W1-T2 Report: Self-Contained Thermo Catalogs & A/B/C Reference Baseline

- **Generated (UTC)**: `2026-12-20T00:09:03.441640+00:00`
- **Spec**: `FINAL_SPEC.md` (`v1.1-RC`, SHA-256 `2995c9afc046d095b8d7446967e9faa66c8d35decbefdf1e40d1049c926dbc2e`)
- **Environment**: Python `3.13.3` (`C:\Python313\python.exe`), Cantera `3.2.0`, OS `Windows-11-10.0.26200-SP0`
- **Reproduce**: `"C:\Python313\python.exe" -B "E:\gaseq-rust\gaseq-rs\evidence\w1\ref_cards\generate_w1_ref_cards.py"`

## 1. Status Summary

| Item | Status | Notes |
| :--- | :---: | :--- |
| Source YAML SHA-256 check | **PASS** | `nasa_gas.yaml`, `graphite.yaml`, `gri30.yaml` all matched expected hashes |
| 4 Thermo-only YAML catalogs | **PASS** | Strictly self-contained; 0 reactions, `transport_model='none'`, 0 deprecation warnings |
| A-core (analytical surrogate) | **PASS** | γ=1.4, R=287 J/(kg·K), SP→0.2P1 & SV→2v1 exact |
| A-core (Cantera 3.2.0 binding) | **PASS** | `nasa21_gas.yaml` TP/HP/UV/SP/SV + step-halving derivatives |
| A-core · He extension | **PASS** | `nasa22_gas_he.yaml` H2/O2/He & CH4/O2/He, Φ=1, ΔY_He conserved |
| C subset & counterexamples | **PASS** | Positive T_root=`5166.3896 K`, GRI30 3500K gap=`-3818807.6 J/kg`, Farkas `b^T y = -2`, round-trip OK |
| B NASA CEA 16-pt `.inp` cards | **PASS** | Explicit `O2:N2 = 1:3.76`, no library `Air` |
| B external NASA CEA execution | **HOLD** | No local NASA CEA executable (cea/cea2/FCEA2) or Python CEA wrapper (rocketcea/cea_wrap/CEA_Wrap/pycea) found on this machine. B_cantera32_diagnostic.json is DIAGNOSTIC_ONLY_NOT_CEA and MUST NOT be treated as external CEA evidence. |

## 2. Source Files Verified (Cantera 3.2.0)

| File | SHA-256 | Match |
| :--- | :--- | :---: |
| `nasa_gas.yaml` | `4de6199d65d2d3db782e30573720c723130953707336add59713b02d8667e4db` | PASS |
| `graphite.yaml` | `6074b6dd691785403dee1eeebf8e583b747681c34a148746bab2256282939cbd` | PASS |
| `gri30.yaml` | `06650b1e0ee0012f6903d5328b1bb218cb6007d07f8ebe375d18f24811039345` | PASS |

## 3. Generated Self-Contained Thermo Catalogs

| File | Species | Temp Range (K) | `p_ref` (Pa) | Bytes | SHA-256 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| `nasa21_gas.yaml` | 21 | 200–6000 | 101325 | 13127 | `38db1502e73452dd74dc0d2d403676623d5c39841113068fb996b0a82fbb98c3` |
| `nasa22_gas_he.yaml` | 22 | 200–6000 | 101325 | 13500 | `22fc1ce5d86f0563cf14e681fcd96c46da237a1e829909c771d62b1f5d34f214` |
| `graphite_c.yaml` | 1 | 200–5000 | 101325 | 1136 | `8c094f201b6ca41ce73603492eb79cbc968cc5041756c1a64a6b538cd828b32b` |
| `gri30_ch4_o2_co2_h2o.yaml` | 4 | 200–3500 | 101325 | 2969 | `5e77c1bd0d986739a884dc94a99fe71c46a9ceabb4f55556f5d8868e3baeb4b2` |

## 4. Key Numerical Highlights

- **A-core analytical**: SP→0.2P1 `T2 = 189.415511 K`, SV→2v1 `T2 = 227.357485 K`.
- **A-core step-halving convergence (2000 K, 1 bar)**: frozen `converged_1e4=True`, equilibrium `converged_1e4=True`.
- **C positive (`CH4 + 2 O2 -> CO2 + 2 H2O`)**: `T_root = 5166.389579 K`, `|h_prod - h_react| = 3.155e-07 J/kg`, `mass_rel_res = 0.000e+00`.
- **C OutOfRange (`gri30_ch4_o2_co2_h2o.yaml`, max 3500 K)**: `h_prod(3500) - h_react(298.15) = -3818807.612 J/kg` (< 0, cannot close -> `OutOfRange`).
- **C Farkas (`CH4 + O2 -> {CO2, H2O}`, rows `[C, H, O]`)**: `y = (-2, -1/2, 1)`, `A^T y = (0, 0)`, `b^T y = -2 < 0`.
- **B CEA external probe**: `B_CEA_EXTERNAL_STATUS = HOLD`. Diagnostic file `B_cea_cards/B_cantera32_diagnostic.json` is explicitly tagged `DIAGNOSTIC_ONLY_NOT_CEA`.

## 5. Directory Boundary Compliance

- Written **only** under `E:\gaseq-rust\gaseq-rs\data\catalogs\` and `E:\gaseq-rust\gaseq-rs\evidence\w1\ref_cards\`.
- No files modified in `FINAL_SPEC.md`, `reviews/`, RFC packages, `Cargo.toml`, `crates/`, or `scripts/`.

See `ref_cards_manifest.json` for complete SHA-256 checksums of every generated artifact.
