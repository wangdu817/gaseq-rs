# W1-T4 Linux VM（Ubuntu 22.04.5 LTS）`G0/G3` 与 `ct32-cxx20` 实测报告

- **日期**：2026-12-20
- **依据规范**：`E:\gaseq-rust\reviews\FINAL_SPEC.md`（`v1.1-RC`）§7.1–7.3
- **VM 目标**：`wd@192.168.137.128`（仅写入 `/home/wd/gaseq-rs-w1/`，未触碰既有项目或 Conda 环境）
- **本地证据目录**：`E:\gaseq-rust\gaseq-rs\evidence\w1\linux_vm\`（未修改主仓 `crates/`、`Cargo.toml`、`scripts/`、`reviews/` 或 `data/catalogs/`）
- **脚本换行检查**：`scripts/verify_linux_w1.sh` 上传前已确认无 CR（纯 LF，6616 bytes），直接 `chmod +x` 执行，未做任何修改。

## 1. VM 环境与隔离工具链

| 项目 | 实测版本 / 路径 |
|---|---|
| OS / Kernel | Ubuntu 22.04.5 LTS (`jammy`), `Linux wd-virtual-machine 6.8.0-149-generic x86_64` |
| 系统默认 Locale | `LANG=zh_CN.UTF-8`, `LANGUAGE=zh_CN:en`（导致未设 `LC_ALL=C` 时 `readelf` 输出中文标签） |
| Rust / Cargo（隔离） | `rustc 1.85.0 (4d91de4e4 2025-02-17)` / `cargo 1.85.0 (d73d2caf9 2024-12-31)`，LLVM `19.1.7`（`/home/wd/gaseq-rs-w1/.cargo` & `.rustup`） |
| patchelf（隔离） | `patchelf 0.19.3`（`/home/wd/gaseq-rs-w1/tools`） |
| GCC / G++ | `gcc (Ubuntu 11.4.0-1ubuntu1~22.04.5) 11.4.0` / `g++ 11.4.0` |
| GLIBC | `ldd (Ubuntu GLIBC 2.35-0ubuntu3.19) 2.35` |
| 系统 `libstdc++.so.6` 最高符号 | `GLIBCXX_3.4.30` / `CXXABI_1.3.13`（`/lib/x86_64-linux-gnu/libstdc++.so.6`） |
| Python | `Python 3.10.12`（系统）；脚本内由 `/home/wd/anaconda3/bin/python3` 执行校验 |

**重要说明（`.cargo/config.toml`）**：上传源码后补充上传了仓库根 `.cargo/config.toml`（含 `rustflags = ["-C", "link-arg=-Wl,--enable-new-dtags,-rpath,$ORIGIN/lib"]`），否则 Release ELF 不会带有 `DT_RUNPATH=[$ORIGIN/lib]`。

## 2. 最大所需 `GLIBC` / `GLIBCXX` / `CXXABI` / `GCC` 符号版本

| 二进制 / 共享库 | 最大 `GLIBC` | 最大 `GLIBCXX` | 最大 `CXXABI` | 最大 `GCC` |
|---|---|---|---|---|
| `gaseq-smoke`（`ct32-prod` Release） | `GLIBC_2.34` | `GLIBCXX_3.4.21` | `CXXABI_1.3.9` | `GCC_4.2.0` |
| `libcantera.so.3`（conda-forge `3.2.0`） | `GLIBC_2.14` | **`GLIBCXX_3.4.32`** | **`CXXABI_1.3.15`** | `GCC_3.3` |
| `libicuuc.so.79` | `GLIBC_2.14` | `GLIBCXX_3.4.30` | `CXXABI_1.3.9` | `GCC_3.0` |
| `libyaml-cpp.so.0.8` | `GLIBC_2.14` | `GLIBCXX_3.4.29` | `CXXABI_1.3` | `GCC_3.0` |
| `libfmt.so.12` | `GLIBC_2.14` | `GLIBCXX_3.4.21` | `CXXABI_1.3.9` | `GCC_3.0` |
| 其余 28 个暂存 `.so` | `<= GLIBC_2.17` | 无 | 无 | `<= GCC_4.3.0`（`libgfortran.so.5`） |

> **关键不兼容点**：Ubuntu 22.04.5 LTS 系统 `libstdc++.so.6` 最高仅提供 `GLIBCXX_3.4.30` 与 `CXXABI_1.3.13`，而 conda-forge `libcantera=3.2.0=h5f241fa_0` 硬依赖 **`GLIBCXX_3.4.32`** 与 **`CXXABI_1.3.15`**（由 conda 前缀内 `libstdcxx-16.2.0-h934c35e_8` 的 `libstdc++.so.6.0.36` 提供）。

## 3. 门禁状态总表

| 门禁 | 状态 | 实测结论与依据 | 证据文件 |
|---|---|---|---|
| `G0-pure-linux` | **PASS** | `cargo test --locked --offline -p gaseq-domain -p gaseq-app -p gaseq-view-model` 全部通过（`gaseq-app`: 1 passed, `gaseq-domain`: 2 passed, `gaseq-view-model`: 2 passed, doc-tests: 0）。 | [linux_w1.log](linux_w1.log) |
| `G3-conda-pins` | **PASS** | 52 个 conda-forge 包归档 SHA-256 与 `conda-meta` 全量匹配；锁定 `libcantera=3.2.0=h5f241fa_0`（`9b810bbe82eb34f44dfa9ee58c5a7d259ba5161174d997c9ba58410f9c72885e`）与 `libcantera-devel=3.2.0=h56f8a46_0`（`33b30c9116524bf756e2196337065debbdd59f0d0036c86da3f604fb756a5cae`）精确匹配。 | [conda_manifest.json](conda_manifest.json), [sdk_hashes.txt](sdk_hashes.txt) |
| `G3-linux-link` | **PASS** | `gaseq-shell`（`ct32-prod`）Debug 与 Release 均使用 `--locked --offline` 完成真实 `cxx` 链接。Release ELF 为 `ELF64` `X86-64`，`NEEDED` 含 `libcantera.so.3`。 | [linux_w1.log](linux_w1.log), [release_readelf.txt](release_readelf.txt), [exe_hashes.txt](exe_hashes.txt) |
| `G3-elf-runpath` | **PASS** | 在 `LC_ALL=C` 下，`gaseq-smoke` 的 `DT_RUNPATH` 为 `[$ORIGIN/lib]`、无 `DT_RPATH`；全部 33 个暂存私有 `.so` 均已 `patchelf --set-rpath '$ORIGIN'` 并通过 `RUNPATH=[$ORIGIN]` 校验。（注：默认 `zh_CN.UTF-8` locale 下脚本自身 `grep` 失败，见 §5.1） | [release_readelf.txt](release_readelf.txt), [private_elf_staged_hashes.txt](private_elf_staged_hashes.txt), [linux_w1_default_locale_fail.log](linux_w1_default_locale_fail.log) |
| `G3-offline-smoke` | **FAIL**（严格原脚本） | 未修改的 `verify_linux_w1.sh` 排除了 `libstdc++.so.*` 与 `libgcc_s.so.*`，在 Ubuntu 22.04.5 LTS 清环境 `env -i PATH=/usr/bin:/bin` 下 `ldd` 报错缺失 `GLIBCXX_3.4.32` 和 `CXXABI_1.3.15`（退出码 `1`）。**诊断复核**：在独立副本中补齐 conda `libstdc++.so.6` 与 `libgcc_s.so.1`（均设为 `RUNPATH=$ORIGIN`）后，`env -i PATH=/usr/bin:/bin ./gaseq-smoke` **退出码 `0`、stderr 0 字节、`status=="pass"`、`version=="3.2.0"`、`git_commit=="9da1e98"`、100 次创建销毁通过**。 | [staged_ldd.txt](staged_ldd.txt), [linux_w1.log](linux_w1.log), [diag_with_libstdcxx/diag_smoke.stdout.json](diag_with_libstdcxx/diag_smoke.stdout.json) |
| `ct32-cxx20-linux` | **FAIL**（复用严格 staging）/ **PASS**（诊断补齐 `libstdc++`） | 使用真实 feature `--no-default-features --features ct32-cxx20`（`Cargo.toml` 透传 `gaseq-backend-cantera/ct32-cxx20`）在独立 `target-cxx20` 完成 Release 构建（`exe` SHA-256 `6c6a3783cf93b8dd71400dea69c91feb752e942880f2c34f5f5b4c83d72780ad`）。复用原 33 个 `.so` 时同样因系统 `libstdc++.so.6` 缺失 `GLIBCXX_3.4.32`/`CXXABI_1.3.15` 失败（退出码 `1`）；独立诊断副本补齐 conda `libstdc++.so.6` + `libgcc_s.so.1` 后，`env -i PATH=/usr/bin:/bin ./gaseq-smoke` 退出码 `0`、stderr 0 字节、`status=="pass"`、100 次创建销毁通过。 | [ct32_cxx20/build.log](ct32_cxx20/build.log), [ct32_cxx20/offline_smoke.stderr.log](ct32_cxx20/offline_smoke.stderr.log), [ct32_cxx20/diag_smoke.stdout.json](ct32_cxx20/diag_smoke.stdout.json) |

## 4. 关键哈希与冒烟数值摘要

### 4.1 关键 SHA-256

| 对象 | SHA-256 |
|---|---|
| `Cargo.lock` | `585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d` |
| `envs/ct32-linux/include/cantera/base/config.h` | `81a4e67de6ce3abbaabac747e7ab16b17b93e899dc0992e88102a4c45c4d7d21` |
| `envs/ct32-linux/lib/libcantera.so` | `c2e23ccb87e7579d64d8f1c91a21984fdfb1526a6228662ecf308dadde7f32cf` |
| `staging/lib/libcantera.so.3`（经 `patchelf` 后） | `a50ec4511ef5d8120d8b768f7f956ec876757bd08ab4692b08c2efc6f551e571` |
| `ct32-prod` Release `gaseq-smoke` | `fe9aea9d7b6edb4ee6454193aec67bcf22267dc4ac3f705a139e6baa639a8782` |
| `ct32-prod` Debug `gaseq-smoke` | `a16403be3f8a476449b8c2f36449d1eed2cdd5b9a0d06ea8d5d54125c41562de` |
| `ct32-cxx20` Release `gaseq-smoke` | `6c6a3783cf93b8dd71400dea69c91feb752e942880f2c34f5f5b4c83d72780ad` |

### 4.2 诊断冒烟数值（`ct32-prod` 与 `ct32-cxx20` 完全一致）

- `cantera`: `version = "3.2.0"`, `git_commit = "9da1e98"`
- `create_destroy_cycles`: `100`
- `fixture_sha256`: `cc80e7aab574d3f5334b3ae5b19bca8d338198521b26308fdd619641431f323c`
- **TP**：`T = 1800.0000000000005 K`, `P = 101324.99999985532 Pa`, `H2O = 0.2216198876694422`, `max_element_residual_kmol = 7.82207631999654e-11`
- **HP**：`T = 2987.3085371731654 K`, `P = 101325.00000027074 Pa`, `H2O = 0.17602310235436683`, `hp_enthalpy_residual_j_per_kg = 2.3490283638238907e-6`, `max_element_residual_kmol = 9.052758542793526e-13`
- **错误传播**：`invalid_phase` / `invalid_feed` / `invalid_bridge_input` 均为 `InvalidInput`。

## 5. 发现的脚本 / 打包问题（未擅自修改主仓脚本）

### 5.1 `scripts/verify_linux_w1.sh` Locale 敏感 Bug
VM 默认 `LANG=zh_CN.UTF-8` / `LANGUAGE=zh_CN:en` 时，`readelf -h -d` 输出中文标签（如 `系统架构:`、`共享库：`），导致脚本 `grep -E 'Machine:.*X86-64'` 报错退出（exit 1）。首次失败日志保留在 [linux_w1_default_locale_fail.log](linux_w1_default_locale_fail.log)。  
**建议修复**：在 `scripts/verify_linux_w1.sh` 顶部增加 `export LC_ALL=C LANG=C LANGUAGE=C`。

### 5.2 `scripts/verify_linux_w1.sh` 排除 `libstdc++.so.*` 导致 Ubuntu 22.04.5 LTS 离线加载失败
脚本第 97 行排除了 `libstdc++.so.*` 与 `libgcc_s.so.*`，依赖目标机系统库。但 conda-forge `libcantera=3.2.0=h5f241fa_0` 编译期链接了更新的 `libstdcxx`（要求 `GLIBCXX_3.4.32` / `CXXABI_1.3.15`），高于 Ubuntu 22.04.5 LTS 系统库上限（`GLIBCXX_3.4.30` / `CXXABI_1.3.13`）。  
**建议决策**（留待 Owner / 架构评审）：
1. 在 Linux 打包策略中随私有 `staging/lib` 一起暂存 `libstdc++.so.6` 与 `libgcc_s.so.1`（并补入许可清册 `GCC Runtime Library Exception`），或
2. 提升 Linux 支持基线至更高 GLIBCXX 发行版（如 Ubuntu 24.04，需另行验证）。

### 5.3 其他观察
- `staged_ldd.txt` 中 `libblas.so.3` 解析到了系统 `/lib/x86_64-linux-gnu/libblas.so.3`（而 `conda_manifest.json` 内有 `libblas-3.11.0-12_h4a7cf45_openblas`），发布前建议进一步核对 BLAS/OpenBLAS 解析一致性。
- 严格遵守隔离红线，本次未在主仓修改任何代码或脚本，且仅回收了轻量文本/JSON/日志证据。

## 6. 暂存私有 `.so` 清单（33 个）与 Windows 21 个 DLL 对照

Linux `verify_linux_w1.sh` 暂存的 33 个私有 `.so`（完整哈希见 [private_elf_staged_hashes.txt](private_elf_staged_hashes.txt)）：

1. **核心与数学求解（9）**：`libcantera.so.3`, `libgomp.so.1`, `libgfortran.so.5`, `libquadmath.so.0`, `liblapack.so.3`, `libfmt.so.12`, `libyaml-cpp.so.0.8`, `libhdf5.so.310`, `libsz.so.2`
2. **SUNDIALS（8）**：`libsundials_core.so.7`, `libsundials_cvodes.so.7`, `libsundials_idas.so.6`, `libsundials_nvecserial.so.7`, `libsundials_sunlinsollapackband.so.5`, `libsundials_sunlinsollapackdense.so.5`, `libsundials_sunmatrixband.so.5`, `libsundials_sunmatrixdense.so.5`
3. **压缩 / 网络 / TLS / Kerberos / ICU 传递依赖（16）**：`libz.so.1`, `libzstd.so.1`, `libcurl.so.4`, `libnghttp2.so.14`, `libssh2.so.1`, `libpsl.so.5`, `libssl.so.3`, `libcrypto.so.3`, `libgssapi_krb5.so.2`, `libkrb5.so.3`, `libk5crypto.so.3`, `libcom_err.so.3`, `libkrb5support.so.0`, `libkeyutils.so.1`, `libicuuc.so.79`, `libicudata.so.79`

**与 Windows 21 个 DLL 的对照说明**：
- Windows（[w1_t1_report.md](../w1_t1_report.md)）仅暂存 **21** 个 DLL，主要因为 Windows 下 `libcurl` 使用 Schannel/WinSSL 或更精简的系统网络栈，无需 POSIX 侧的 Kerberos（`libgssapi_krb5`/`libkrb5`/`libk5crypto`/`libcom_err`/`libkrb5support`/`libkeyutils`）、ICU（`libicuuc`/`libicudata`）以及 `libgomp`/`libgfortran`/`libquadmath` 等 GNU 运行时库。
- 若后续决定在 Linux 下将 conda 的 `libstdc++.so.6` 与 `libgcc_s.so.1` 纳入私有暂存，则 Linux 私有 `.so` 数量将为 **35** 个。
