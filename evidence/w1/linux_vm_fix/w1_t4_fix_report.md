# W1-T4-FIX：Linux 打包缺陷修复与 VMware Ubuntu 22.04.5 复测报告

- **日期**：2026-12-20
- **依据规范**：`E:\gaseq-rust\reviews\FINAL_SPEC.md`（`v1.1-RC`）§7.1–7.3
- **VM 目标**：`wd@192.168.137.128`（Ubuntu 22.04.5 LTS，默认 `LANG=zh_CN.UTF-8` / `LANGUAGE=zh_CN:en`，**未**施加外部 `LC_ALL=C` 覆盖）
- **修复文件**：`E:\gaseq-rust\gaseq-rs\scripts\verify_linux_w1.sh`（7912 bytes，纯 LF，CR 计数 `0`，`bash -n` 退出码 `0`）
- **VM 证据目录**：`/home/wd/gaseq-rs-w1/evidence-linux-v2/`（未触碰其他 VM 目录或全局 Conda 环境）
- **本地证据目录**：`E:\gaseq-rust\gaseq-rs\evidence\w1\linux_vm_fix\`（仅回收轻量文本/JSON/日志，不含 `.so` 与 `target/`）
- **并发隔离声明**：未执行任何 `git add`/`git commit` 或触碰 `.git/`，未修改 `crates/`、`Cargo.toml`、`Cargo.lock`、`spikes/`、`data/`、`reviews/`、`evidence\w1\linux_vm\`。

## 1. 修复内容摘要

1. **Locale 锁定**：在 `scripts/verify_linux_w1.sh` 顶部增加 `export LC_ALL=C LANG=C LANGUAGE=C`，确保在 VM 默认 `zh_CN.UTF-8` / `LANGUAGE=zh_CN:en` 环境下 `readelf` / `ldd` / `grep` 稳定输出与解析英文标签。
2. **随私有 `lib/` 暂存 `libstdc++.so.*`、`libgcc_s.so.*` 与 `libblas.so.*`**：
   - 将 `libstdc++.so.*`、`libgcc_s.so.*` 从宿主跳过列表移除（仅保留核心 glibc 系统库：`libc.so.*|libdl.so.*|libm.so.*|libpthread.so.*|librt.so.*|libresolv.so.*|libutil.so.*`）；
   - 抽取 `stage_private_so()` 辅助函数，统一对暂存的 **36 个**私有 `.so` 执行 `patchelf --set-rpath '$ORIGIN'` 并逐个校验 `RUNPATH=[$ORIGIN]`；
   - **根因补漏**：`envs/ct32-linux/lib/` 中 `libblas.so.3` 与 `liblapack.so.3` 均为指向 `libopenblasp-r0.3.34.so`（`SONAME=libopenblas.so.0`）的软链接，导致 `ldd` 在 `development_ldd.txt` 中按 inode/别名去重而省略 `libblas.so.3`。脚本在 `ldd` 闭环后显式核验并从 `$CANTERA_PREFIX/lib/` 补齐 `libstdc++.so.6`、`libgcc_s.so.1`、`libblas.so.3`。
3. **强化 `staged_ldd.txt` 校验断言**：
   - 零 `not found`；
   - 零 `$prefix/` 与 `realpath($prefix)/` 路径泄漏；
   - 强制断言 `libcantera.so*`、`libstdc++.so.6`、`libgcc_s.so.1`、`libblas.so.3` 全部解析到 `$stage/lib/`；
   - 禁止解析到 `/lib/x86_64-linux-gnu/libblas.so.3` 或 `/lib/x86_64-linux-gnu/libstdc++.so.6`。
4. **额外实测修复（`set -x` 污染 stderr）**：首次全绿复测时，`env -i ./gaseq-smoke` 已以退出码 `0` 正常通过，但脚本顶层 `set -x` 将 `+ cd -- ...` 与 `+ env -i ...` 跟踪行写入了 `offline_smoke.stderr.log`（97 bytes）。在冒烟调用前临时 `set +x +e`、调用后恢复 `set -e -x`，使 `offline_smoke.stderr.log` 严格保持 **0 字节**。

## 2. 修复前后门禁状态对比表

| 门禁 | W1-T4（修复前） | W1-T4-FIX（修复后） | 实测依据与关键变化 |
|---|---|---|---|
| `G0-pure-linux` | PASS（需外部 `LC_ALL=C`） | **PASS**（默认 locale 原生通过） | `gaseq-app`: 1 passed, `gaseq-domain`: 2 passed, `gaseq-view-model`: 2 passed, doc-tests: 0。见 [linux_w1.log](linux_w1.log)。 |
| `G3-conda-pins` | PASS | **PASS** | 52 个 conda-forge 包归档 SHA-256 与 `conda-meta` 精确匹配；锁定 `libcantera=3.2.0=h5f241fa_0` 与 `libcantera-devel=3.2.0=h56f8a46_0`。见 [conda_manifest.json](conda_manifest.json)、[sdk_hashes.txt](sdk_hashes.txt)。 |
| `G3-linux-link` | PASS | **PASS** | `gaseq-shell`（`ct32-prod`）Debug/Release 均 `--locked --offline` 构建成功，`NEEDED` 含 `libcantera.so.3`。见 [release_readelf.txt](release_readelf.txt)、[exe_hashes.txt](exe_hashes.txt)。 |
| `G3-elf-runpath` | PASS（仅外部 `LC_ALL=C`；默认 locale **FAIL**） | **PASS**（默认 locale 原生通过） | `gaseq-smoke` 具备 `DT_RUNPATH=[$ORIGIN/lib]`、无 `DT_RPATH`；全部 **36** 个暂存 `.so` 均已设 `RUNPATH=[$ORIGIN]` 并逐个通过校验。 |
| `G3-offline-smoke` | **FAIL**（缺失 `GLIBCXX_3.4.32`/`CXXABI_1.3.15`；`libblas.so.3` 落入系统路径） | **PASS** | `env -i PATH=/usr/bin:/bin ./gaseq-smoke` 退出码 `0`、stderr **0 字节**、`status == "pass"`、`version == "3.2.0"`、`git_commit == "9da1e98"`、`create_destroy_cycles == 100`。见 [offline_smoke.stdout.json](offline_smoke.stdout.json)、[offline_smoke.exit](offline_smoke.exit)、[offline_smoke.stderr.log](offline_smoke.stderr.log)。 |
| `ct32-cxx20-linux` | **FAIL**（复用旧 staging 缺失 `GLIBCXX_3.4.32`） | **PASS** | 复用 `/home/wd/gaseq-rs-w1/evidence-linux/target-cxx20/release/gaseq-smoke` 结合新 `staging/lib/` 在 `env -i PATH=/usr/bin:/bin` 下退出码 `0`、stderr **0 字节**、`status == "pass"`、`create_destroy_cycles == 100`。见 [ct32_cxx20/offline_smoke.stdout.json](ct32_cxx20/offline_smoke.stdout.json)、[ct32_cxx20/staged_ldd.txt](ct32_cxx20/staged_ldd.txt)。 |

## 3. `staged_ldd.txt` 关键库解析路径核验

### 3.1 `ct32-prod`（[staged_ldd.txt](staged_ldd.txt)）

- 零 `not found`：✅
- 零 `/home/wd/gaseq-rs-w1/envs/ct32-linux/` 路径泄漏：✅
- 零 `/lib/x86_64-linux-gnu/libblas.so.3` 与 `/lib/x86_64-linux-gnu/libstdc++.so.6`：✅
- 关键库解析路径：
  - `libcantera.so.3 => /home/wd/gaseq-rs-w1/evidence-linux-v2/staging/lib/libcantera.so.3`
  - `libstdc++.so.6 => /home/wd/gaseq-rs-w1/evidence-linux-v2/staging/lib/libstdc++.so.6`
  - `libgcc_s.so.1 => /home/wd/gaseq-rs-w1/evidence-linux-v2/staging/lib/libgcc_s.so.1`
  - `libblas.so.3 => /home/wd/gaseq-rs-w1/evidence-linux-v2/staging/lib/libblas.so.3`
  - `liblapack.so.3 => /home/wd/gaseq-rs-w1/evidence-linux-v2/staging/lib/liblapack.so.3`
- 仍从宿主解析的仅限核心 glibc 系统库：`libc.so.6`、`libdl.so.2`、`libm.so.6`、`libpthread.so.0`、`libresolv.so.2`、`/lib64/ld-linux-x86-64.so.2`（以及内核 `linux-vdso.so.1`）。

### 3.2 `ct32-cxx20`（[ct32_cxx20/staged_ldd.txt](ct32_cxx20/staged_ldd.txt)）

- `libcantera.so.3 => /home/wd/gaseq-rs-w1/evidence-linux-v2/ct32_cxx20/staging/lib/libcantera.so.3`
- `libstdc++.so.6 => /home/wd/gaseq-rs-w1/evidence-linux-v2/ct32_cxx20/staging/lib/libstdc++.so.6`
- `libgcc_s.so.1 => /home/wd/gaseq-rs-w1/evidence-linux-v2/ct32_cxx20/staging/lib/libgcc_s.so.1`
- `libblas.so.3 => /home/wd/gaseq-rs-w1/evidence-linux-v2/ct32_cxx20/staging/lib/libblas.so.3`
- 零 `not found`、零 `$prefix/` 泄漏、零系统 `libblas.so.3`/`libstdc++.so.6`：✅

## 4. 关键可执行文件与 SDK SHA-256

| 对象 | SHA-256 |
|---|---|
| `Cargo.lock` | `585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d` |
| `envs/ct32-linux/include/cantera/base/config.h` | `81a4e67de6ce3abbaabac747e7ab16b17b93e899dc0992e88102a4c45c4d7d21` |
| `envs/ct32-linux/lib/libcantera.so` | `c2e23ccb87e7579d64d8f1c91a21984fdfb1526a6228662ecf308dadde7f32cf` |
| `ct32-prod` Release `gaseq-smoke` | `5b47d934377a6feb85a861e9f7d4a2bddb7b474369b2873f74da263d0d0ff927` |
| `ct32-prod` Debug `gaseq-smoke` | `e4e922462c39c4bc91969d938d43d56bbefb45f360b7bae000b56f3adc6ac3f9` |
| `ct32-cxx20` Release `gaseq-smoke` | `6c6a3783cf93b8dd71400dea69c91feb752e942880f2c34f5f5b4c83d72780ad` |

## 5. 全量暂存私有 `.so` 清单（共 36 个，SHA-256 均为 `patchelf --set-rpath '$ORIGIN'` 后）

完整来源见 [private_elf_staged_hashes.txt](private_elf_staged_hashes.txt)（原始哈希见 [private_elf_original_hashes.txt](private_elf_original_hashes.txt)）。

| # | 文件名 | Staged SHA-256 |
|---|---|---|
| 1 | `libcantera.so.3` | `a50ec4511ef5d8120d8b768f7f956ec876757bd08ab4692b08c2efc6f551e571` |
| 2 | `libstdc++.so.6` | `ca35440c28a096de9ee4052ccd62139e12452dc363bfc9aefad739c6dbe56d4c` |
| 3 | `libgcc_s.so.1` | `b14e41ad49159fa6324c646919ea7c27f9b9703930fb9c0f69ad65b5dd0b150e` |
| 4 | `libgomp.so.1` | `be59ee5ada6179fd3430ca4d2497e3a57c0bdd456d4197d62eb17f0dbd73fdca` |
| 5 | `libsundials_cvodes.so.7` | `20afd2123a90ae44a83f0c8d1a99ebaa4077af62eee2451e72fd15d65d9b3e5b` |
| 6 | `libsundials_idas.so.6` | `ff4971865a5d8d95574896afb769f87250077ad9c08fd956dd93acb8b92f365d` |
| 7 | `libsundials_nvecserial.so.7` | `134c2d8b5f10b6ead8dab58a749db95dd8911ffe23d28e578a9df2b95171eae4` |
| 8 | `libsundials_core.so.7` | `d28e978779d2b8b10528266e157a142b71d386c2b30aaa5b7cb095032403af5d` |
| 9 | `libsundials_sunlinsollapackdense.so.5` | `d5492593f5e5356ea8df387f86a045c8905b79c7599dd54e6107443121b5229e` |
| 10 | `libsundials_sunlinsollapackband.so.5` | `05b27c84eda121b5e0d4fcb90cdb69cb4844bde75f99da604e2eb8820c49698f` |
| 11 | `libhdf5.so.310` | `3b0ad2a3b18b06b7fb11701e785aa2955ffc1baf3d1b9adc1cd70fb8e77cbcec` |
| 12 | `libfmt.so.12` | `00d92eae49a4995493519854570d86312af1c4004a08ef356e16f676e7bbcedd` |
| 13 | `libyaml-cpp.so.0.8` | `03e9b5c65d24ad3448eac7d9c69cd5a1cc0843942ad6b0447bd5d1924619733a` |
| 14 | `liblapack.so.3` | `8350599fe3018dc0fe7f2a87e5e155bd4e9588733b2398d5901142b021605524` |
| 15 | `libsundials_sunmatrixdense.so.5` | `dbc83f17fdce90241ed24717e2e7a16a611326a618ac2f535461d073a3c59c2f` |
| 16 | `libsundials_sunmatrixband.so.5` | `5341cfc3b422c6f15e97027a7d73674e73e17dad775e46f7aafb75243ebf9f98` |
| 17 | `libcrypto.so.3` | `b0f602636be92a028ad3a6f8915e9e5d79fe1d87606633be9792ebac283407dd` |
| 18 | `libcurl.so.4` | `a40d7ecd60d1bb9bb594a082d18e0fe70114d798d3c08411e99910bb17b500c8` |
| 19 | `libsz.so.2` | `3170b7ba7484c91e3a08a361d55d17a990fa8e58edfd8718c38a18cb6c5f4391` |
| 20 | `libz.so.1` | `8b2b05d01e11c1541bee858731598d67769a6bcd78ff502c95c066cee575408f` |
| 21 | `libgfortran.so.5` | `678cfabb91c72906f2c7d16f8bf18481708bf3d6be5a77f45a2af070becf9339` |
| 22 | `libnghttp2.so.14` | `6dd12bc317cdfd90aca53a47f723ff2d94dbec1be2298d31d40354af2775d16a` |
| 23 | `libssh2.so.1` | `4cc81aa2acc9229457049d96b0e0f7124e08b158df76e51f3586631b4e54eb68` |
| 24 | `libpsl.so.5` | `cd86d7c00e2b91596d62f1f8ee6e86755f87c744963a9e862e3ee990080ed083` |
| 25 | `libssl.so.3` | `f94f1b622c8f4caad3f8c34d47dffacc447b07081373ff6d5cd3b346067112a8` |
| 26 | `libgssapi_krb5.so.2` | `17ded90c8ed0ae84300474cd3ce60d20fcab09328ddf247f45182a7a7b4db889` |
| 27 | `libzstd.so.1` | `c46a2bc42d4039bed1e740b96c8ca83d6eaf7015d76ca50b2cf31ec11f4ad7ef` |
| 28 | `libquadmath.so.0` | `ebc3dbdfab361d57d89adfe0b391bd00d8deea66afadbbc00ab83d62ecf9bbe7` |
| 29 | `libicuuc.so.79` | `3ec9d4ea108ee554298255e7775a45383c0b93684819f098bc20615c7a5b664c` |
| 30 | `libkrb5.so.3` | `ac39dab6b69f610873e225d23c1ca2191e6985b17f6dac5ff6a969b9941aa96b` |
| 31 | `libk5crypto.so.3` | `027fdb77dba715fab59ed139c96a1a66eea88a1a7f0694da64c208219af0f701` |
| 32 | `libcom_err.so.3` | `6a9ec7a3c591174d761bd251a4d70e14ad07a93d36c06fadf1b878dc66a35a87` |
| 33 | `libkrb5support.so.0` | `90996af2429ccd11ae0b4afbfe6d31217c22460bd1f57f43689741ce95270325` |
| 34 | `libkeyutils.so.1` | `189cb9c80dbefb4cdd28663a06cbb469234147847db6cfddc742f2532d8f4fb3` |
| 35 | `libicudata.so.79` | `f36a54e2e60aec292b01834b5027950461fdab041167709b9da935cddad794c2` |
| 36 | `libblas.so.3` | `8350599fe3018dc0fe7f2a87e5e155bd4e9588733b2398d5901142b021605524` |

> **说明**：`liblapack.so.3` 与 `libblas.so.3` 均由 `envs/ct32-linux/lib/libopenblasp-r0.3.34.so` 经 `cp -L` 与 `patchelf --set-rpath '$ORIGIN'` 生成，因此二者 staged SHA-256 完全一致（`8350599fe3018dc0fe7f2a87e5e155bd4e9588733b2398d5901142b021605524`）。

## 6. 冒烟数值摘要（`ct32-prod` 与 `ct32-cxx20` 一致）

- `status = "pass"`, `cantera.version = "3.2.0"`, `cantera.git_commit = "9da1e98"`, `create_destroy_cycles = 100`
- `fixture_sha256 = "cc80e7aab574d3f5334b3ae5b19bca8d338198521b26308fdd619641431f323c"`
- `TP`: `T = 1800.0000000000005 K`, `P = 101324.99999985532 Pa`, `H2O = 0.2216198876694422`, `max_element_residual_kmol = 7.82207631999654e-11`
- `HP`: `T = 2987.3085371731654 K`, `P = 101325.00000027074 Pa`, `H2O = 0.17602310235436683`, `hp_enthalpy_residual_j_per_kg = 2.3490283638238907e-6`, `max_element_residual_kmol = 9.052758542793526e-13`
- 错误传播：`invalid_phase`、`invalid_feed`、`invalid_bridge_input` 均为 `InvalidInput`。

相关许可增补清册见 [linux_license_addendum.md](linux_license_addendum.md)。
