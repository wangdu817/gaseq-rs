# Linux 暂存共享库许可增补清册（供 `G4` SBOM 使用）

- **日期**：2026-12-20
- **数据来源**：[conda_manifest.json](conda_manifest.json)（`envs/ct32-linux` 52 个 conda-forge 锁定包）与 [private_elf_staged_hashes.txt](private_elf_staged_hashes.txt)（36 个实际随包暂存私有 `.so`）。
- **目的**：增补 `W1-T4-FIX` 新增暂存的 `libstdc++.so.6`、`libgcc_s.so.1`、`libblas.so.3` 许可说明，并提供全部 36 个暂存 `.so` 的完整 SBOM 许可清单。

## 1. 本次新增暂存的 3 个关键运行库说明

| 暂存 `.so` | Conda-Forge 来源包 | 版本 / Build | SPDX / Conda 声明许可 | `G4` 分发合规要点 |
|---|---|---|---|---|
| `libstdc++.so.6` | `libstdcxx` | `16.2.0` / `h934c35e_8` | `GPL-3.0-only WITH GCC-exception-3.1`（即 `GPL-3.0-with-GCC-exception`） | GCC 运行时库例外条款允许与专有/非 GPL 目标程序动态链接分发，但随包再分发时**须在 `THIRD_PARTY_NOTICES` 中保留 GCC 版权声明、GPLv3 与 GCC Runtime Library Exception 3.1 文本**。 |
| `libgcc_s.so.1` | `libgcc` | `16.2.0` / `ha9f2e26_8` | `GPL-3.0-only WITH GCC-exception-3.1`（即 `GPL-3.0-with-GCC-exception`） | 同上；因 `libcantera.so.3` 与 `libstdc++.so.6` 依赖，随包动态链接分发受 GCC Runtime Library Exception 3.1 保护。 |
| `libblas.so.3` | `libblas`（实际文件来自 `libopenblas`） | `3.11.0` / `12_h4a7cf45_openblas`（`libopenblas 0.3.34` / `pthreads_hf13c14d_2`） | `BSD-3-Clause` | 宽松开源许可；随包保留 OpenBLAS 版权声明与 BSD-3-Clause 许可文本即可。注意 `libblas.so.3` 与 `liblapack.so.3` 均源自 `libopenblasp-r0.3.34.so`。 |

## 2. 全量暂存私有 `.so` 许可清单（共 36 个）

| # | 暂存 `.so` | Conda-Forge 包名 | 版本 / Build | Conda 声明许可 |
|---|---|---|---|---|
| 1 | `libcantera.so.3` | `libcantera` | `3.2.0` / `h5f241fa_0` | `BSD-3-Clause` |
| 2 | `libstdc++.so.6` | `libstdcxx` | `16.2.0` / `h934c35e_8` | `GPL-3.0-only WITH GCC-exception-3.1` |
| 3 | `libgcc_s.so.1` | `libgcc` | `16.2.0` / `ha9f2e26_8` | `GPL-3.0-only WITH GCC-exception-3.1` |
| 4 | `libgomp.so.1` | `libgomp` | `16.2.0` / `he0feb66_8` | `GPL-3.0-only WITH GCC-exception-3.1` |
| 5 | `libsundials_cvodes.so.7` | `sundials` | `7.5.0` / `h8bc8c85_1` | `BSD-3-Clause` |
| 6 | `libsundials_idas.so.6` | `sundials` | `7.5.0` / `h8bc8c85_1` | `BSD-3-Clause` |
| 7 | `libsundials_nvecserial.so.7` | `sundials` | `7.5.0` / `h8bc8c85_1` | `BSD-3-Clause` |
| 8 | `libsundials_core.so.7` | `sundials` | `7.5.0` / `h8bc8c85_1` | `BSD-3-Clause` |
| 9 | `libsundials_sunlinsollapackdense.so.5` | `sundials` | `7.5.0` / `h8bc8c85_1` | `BSD-3-Clause` |
| 10 | `libsundials_sunlinsollapackband.so.5` | `sundials` | `7.5.0` / `h8bc8c85_1` | `BSD-3-Clause` |
| 11 | `libsundials_sunmatrixdense.so.5` | `sundials` | `7.5.0` / `h8bc8c85_1` | `BSD-3-Clause` |
| 12 | `libsundials_sunmatrixband.so.5` | `sundials` | `7.5.0` / `h8bc8c85_1` | `BSD-3-Clause` |
| 13 | `libhdf5.so.310` | `hdf5` | `1.14.6` / `nompi_h8b857d7_111` | `BSD-3-Clause` |
| 14 | `libfmt.so.12` | `fmt` | `12.0.0` / `h2b0788b_0` | `MIT` |
| 15 | `libyaml-cpp.so.0.8` | `yaml-cpp` | `0.8.0` / `h54a6638_1` | `MIT` |
| 16 | `liblapack.so.3` | `liblapack`（实为 `libopenblas`） | `3.11.0` / `12_h47877c9_openblas`（`0.3.34`） | `BSD-3-Clause` |
| 17 | `libblas.so.3` | `libblas`（实为 `libopenblas`） | `3.11.0` / `12_h4a7cf45_openblas`（`0.3.34`） | `BSD-3-Clause` |
| 18 | `libcrypto.so.3` | `openssl` | `3.6.5` / `h781a0a9_0` | `Apache-2.0` |
| 19 | `libssl.so.3` | `openssl` | `3.6.5` / `h781a0a9_0` | `Apache-2.0` |
| 20 | `libcurl.so.4` | `libcurl` | `8.24.0` / `h4c5f8ca_0` | `curl` |
| 21 | `libsz.so.2` | `libaec` | `1.1.8` / `h659bb9a_1` | `BSD-2-Clause` |
| 22 | `libz.so.1` | `libzlib` | `1.3.2` / `hc0fcb76_4` | `Zlib` |
| 23 | `libgfortran.so.5` | `libgfortran5` | `16.2.0` / `h6b99dfc_8` | `GPL-3.0-only WITH GCC-exception-3.1` |
| 24 | `libquadmath.so.0` | `libgcc` | `16.2.0` / `ha9f2e26_8` | `GPL-3.0-only WITH GCC-exception-3.1` |
| 25 | `libnghttp2.so.14` | `libnghttp2` | `1.71.0` / `hc5e5977_1` | `MIT` |
| 26 | `libssh2.so.1` | `libssh2` | `1.11.1` / `h1814cea_3` | `BSD-3-Clause` |
| 27 | `libpsl.so.5` | `libpsl` | `0.23.1` / `h7fe8442_4` | `MIT` |
| 28 | `libgssapi_krb5.so.2` | `krb5` | `1.22.3` / `hcdfc7bb_1` | `MIT` |
| 29 | `libkrb5.so.3` | `krb5` | `1.22.3` / `hcdfc7bb_1` | `MIT` |
| 30 | `libk5crypto.so.3` | `krb5` | `1.22.3` / `hcdfc7bb_1` | `MIT` |
| 31 | `libcom_err.so.3` | `krb5` | `1.22.3` / `hcdfc7bb_1` | `MIT` |
| 32 | `libkrb5support.so.0` | `krb5` | `1.22.3` / `hcdfc7bb_1` | `MIT` |
| 33 | `libkeyutils.so.1` | `keyutils` | `1.6.3` / `h7cc23a3_1` | `LGPL-2.1-or-later` |
| 34 | `libzstd.so.1` | `zstd` | `1.6.0` / `h5c3369b_0` | `BSD-3-Clause` |
| 35 | `libicuuc.so.79` | `icu` | `79.1` / `py314hb486520_0` | `MIT` |
| 36 | `libicudata.so.79` | `icu` | `79.1` / `py314hb486520_0` | `MIT` |

## 3. `G4` 重点合规提示

- **GCC 运行时例外组（5 个）**：`libstdc++.so.6`、`libgcc_s.so.1`、`libgomp.so.1`、`libgfortran.so.5`、`libquadmath.so.0` 均为 `GPL-3.0-only WITH GCC-exception-3.1`。
- **LGPL 动态链接组（1 个）**：`libkeyutils.so.1` 为 `LGPL-2.1-or-later`（通过 `libkrb5` 传递依赖，保持独立 `.so` 动态链接并允许用户替换以满足 LGPL 义务）。
- **未随包暂存的 Conda 传递包**：`conda_manifest.json` 中存在若干 `GPL`/`LGPL` 套件（如 `gmp`、`mpfr`、`suitesparse` 系列 `libumfpack`/`libspqr`/`libparu`/`librbio`/`libcholmod`），均**未**出现在 `gaseq-smoke` 运行时 `NEEDED` 闭环及 `staging/lib/` 中；`G4` 生成正式发布包与 SBOM 时应继续按实际随包 `.so` 清单核验，避免引入非必要的 copyleft 库。
