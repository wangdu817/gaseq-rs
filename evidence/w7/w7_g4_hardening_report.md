# W7 G4 发布加固报告

**发布结论 HOLD。** W5 Windows 便携子门与双平台 SPDX 清册已实测。Win10 Fixed Version、Windows 断网干净账户、Ubuntu GUI 和最终再分发义务仍待签收。W6 便携包由 Carbon 复验。

## 双平台 G0–G4

| 门禁 | Windows 11 Pro build 26200 | Ubuntu 22.04.5 LTS | 证据 |
| --- | --- | --- | --- |
| G0-pure | PASS 29/29 | PASS 29/29 | [Windows](win_g0_pure.log) · [Linux](linux_g0_pure.log) |
| G0 Cantera 3.2.0 资格回归 | PASS 58/58 | PASS 58/58 | [Windows](win_qual.json) · [Linux](linux_qual.json) |
| G1 Windows 链接 | W7 MSVC 14.44/v143 Release 重建，记录 SDK 头、导入库、DLL 哈希。W5 EXE 及全量 PE 扫描 0 Debug CRT。 | Windows 专项 | [构建](win_build.log) · [便携回执](g4_portable_extreme_path.json) |
| G2 Windows 绿色 | W5 净环境、中文空格、只读 NTFS、IO/Sweep 子门 PASS。断网干净账户及 Win10 Fixed Version 实机 HOLD。 | Windows 专项 | [实载模块与只读验证](g4_portable_extreme_path.json) |
| G3 Linux 绿色 | Linux 专项 | CLI PASS，36 个私有 ELF 均通过查验。Ubuntu GUI HOLD。Ubuntu 24.04 未复测。 | [ldd](linux_ldd.log) · [EXE RUNPATH](linux_readelf.log) · [私库 RUNPATH](linux_private_runpath.log) · [GUI 前提](linux_gui_prerequisites.txt) |
| G4-leak | PASS | PASS | [Windows](win_leak_10k.json) · [Linux](linux_leak_10k.json) |
| G4-portable | 已有 Evergreen 的 W5 子门 PASS。完整发布环境 HOLD。 | CLI 进入无网络命名空间。桌面中文空格路径与只读门禁 HOLD。 | [Windows](g4_portable_extreme_path.json) · [Linux](linux_gate.log) |
| G4-sbom | 清册和 SPDX 验证 PASS。VC/UCRT 发布签收 HOLD。 | 清册和 SPDX 验证 PASS。GCC、keyutils 和随包数据发布签收 HOLD。 | [SBOM](../../docs/sbom.spdx.json) · [通知](../../docs/THIRD_PARTY_NOTICES.md) · [独立复核](sbom_validation.json) |

Ubuntu GUI 前提包括 `libwebkit2gtk-4.1-dev`、`libgtk-3-dev`、`libayatana-appindicator3-dev`、`librsvg2-dev` 和无头测试所需 `xvfb`。实际包状态详见 dpkg 回执。VM 磁盘满载后在授权目录的 `tmp` 使用用户和挂载命名空间内的临时内存盘，流式传回原始回执。CLI 用 `env -i` 及 `LANG=zh_CN.UTF-8`，脚本外围用 `LC_ALL=C`。未安装系统软件。首轮 VM 回执归档错误已记录，表中采用修复归档后的完整独立重跑。 [首轮传输诊断](linux_first_transport_failure.txt)

## 10,000 次 Cantera 生命周期

五个平衡求解模式 TP、HP、UV、SP、SV CR=10 各 2,000 次。应用每次开启并析构原生求解后端，每 500 次另外创建并析构上游会话以构造下一轮目标。Windows 采集 Working Set 与句柄计数，Linux 采集 VmRSS 与 FD 数量，扣除采样目录自身的 FD。

| 平台 | RSS KiB（初值 / 2k / 10k） | 句柄或 FD（初值 / 2k / 10k） | 2k→10k RSS MiB | 斜率 KiB/1k | 句柄/FD 差 | 求解失败 | 耗时 s | 判定 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Windows 11 | 12,876 / 16,924 / 17,028 | 159 / 159 / 159 | +0.1016 | -15.31 | +0 | 0 | 907.191 | PASS |
| Ubuntu 22.04.5 LTS | 18,372 / 22,640 / 22,640 | 3 / 3 / 3 | +0.0000 | +0.02 | +0 | 0 | 497.698 | PASS |

硬门为 RSS 增量小于 5.0 MiB、资源增量不超过 4、求解失败为 0。斜率使用 2k 起全部样本的最小二乘回归。规范趋势门另判末三样本连续增长且预热首尾增长超过 5% 的情况。完整异常分支、历史回放和串并行矩阵仍受最终发布范围约束。

## Windows W5 便携

[实时矩阵](portable_run_75ebe2fbeeca4f3794a2af1a063a75d8/verify_live_matrix.json) · [实载模块](portable_run_75ebe2fbeeca4f3794a2af1a063a75d8/loaded_native_modules.json) · [缺 Cantera DLL 负例](g4_portable_missing_dll.json) · [Linux 网络命名空间](linux_network_namespace.txt)

- 安装目录 `evidence/w7/_tmp_stage/测试 目录/Gaseq RS 便携版`。递归加只读属性并施加当前用户写入拒绝 ACL。创建探针被拒绝。前后清单、大小、哈希、mtime 和属性比对为 **0 新建、0 修改、0 删除**。已清理临时安装目录。WebView2 用户数据单独写入 `%TEMP%\gaseq-g4-wv2\<run>`。
- 子进程 PATH 仅含 System32 和中文空格安装目录。WebView2 用不可用回环代理并关闭后台联网，宿主网络保持原状态。宿主断网和全新 Windows 用户独立待验。
- B05 HP **2224.784311520392 K**。冻结/平衡 SV CR=10、R«P→SP、`.gaseq.json` 往返、DataMismatch、Infeasible Farkas、Sweep **25/25** 及 SVG/PNG 导出全部通过。
- 36 个 DLL 随 W5 包，实测 24 个私有 DLL 从该安装目录加载，0 Conda、0 意外外载、0 Debug CRT。宿主 WinSxS COMCTL32.dll 和已注册 EmbeddedBrowserWebView.dll 具有效微软签名。
- HKLM WOW6432Node Evergreen `pv=159.0.4402.72`。原生 HKLM 视图和 HKCU 无有效 pv。无网 Win10 应预置经校验的 x64 Fixed Version 包，展开后以 `-FixedWebView2Dir` 指向包含 msedgewebview2.exe 的目录。脚本核验微软签名并为子进程设置 WEBVIEW2_BROWSER_EXECUTABLE_FOLDER。缺 Evergreen 和 Fixed Version 时预检失败。部署端需核版本适用的 AppContainer 读执行权限，管理版本与更新。 [Microsoft WebView2 离线分发](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)

## G4-sbom

- **548 项**，两份锁文件去重后 472 个 Rust 包，36 个 Windows DLL，36 个 Ubuntu 私有 ELF，4 个 YAML。466 个外部 crate 归档全部匹配锁中 SHA-256，296 个命中既有缓存、170 个按锁定版本补齐。
- 主要声明为 MIT OR Apache-2.0 255 项、MIT 124 项、BSD-3-Clause 34 项、Apache-2.0 OR MIT 27 项、Unicode-3.0 18 项。Microsoft VC Runtime 3 项、Windows SDK 12 项、YAML NOASSERTION 4 项。 [完整分布](sbom_inventory.json)
- Conda 包级声明含 5 个 GPL-3.0-only WITH GCC-exception-3.1 ELF 和动态链接的 LGPL-2.1-or-later libkeyutils.so.1。已记录完整条款、替换及对应源码义务。libquadmath.so.0 所属 Conda libgcc 的包级声明与 GCC 16.2.0 libquadmath/COPYING.LIB 存在差异。确切构建的文件级许可仍待确认。 [GCC 16.2.0 libquadmath 许可](https://github.com/gcc-mirror/gcc/blob/releases/gcc-16.2.0/libquadmath/COPYING.LIB)
- 每个 Layer 0 YAML 均列出源 YAML 和哈希。W5 便携实际随包仅 nasa21_gas.yaml 和 nasa22_gas_he.yaml。Gas Core MVP 排除 C3MechV3.5、C3MechV4.2.0 与 Burcat。数据授权、VC 适用条款与 GPL/LGPL 源码履约仍待签收。

[双平台数值与发布回执重算](g4_recomputed.json)

## 根文件完整性与复跑

- 根 Cargo.lock SHA-256 `585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d`。
- 根 Cargo.toml SHA-256 `12c3ea514093e2fb3f080f9a9b9f3d9fa83679a8a78de4eb025f7cc4bd952d18`。
- 根工作区的 gaseq-qual 是 gaseq-shell 的二进制 target。W7 在授权暂存副本接入 `crates/gaseq-qual` 扩展，沿用原有依赖和资格卡。两个根文件前后哈希一致，未 Git 暂存或提交。
- Windows 复跑 `pwsh -NoProfile -File crates/gaseq-qual/verify_windows.ps1`。便携门禁 `pwsh -NoProfile -File scripts/verify_g4_portable.ps1 -PortableDir <stage>`。VM 执行 `bash scripts/verify_g4_linux.sh <source-root> /home/wd/gaseq-rs-w1 [output-directory]`，源码树包含冻结 crate、data/catalogs、C_subset_counterexamples.json 及 W7 源码。磁盘满时从 Windows 执行 `pwsh -NoProfile -File crates/gaseq-qual/run_linux_vm.ps1` 流式复跑。
- 证据复核 `python -B crates/gaseq-qual/verify_receipts.py`。SBOM 补归档和生成分别用 `fetch_crate_archives.py` 与 `create_sbom.py`。

Windows 锁定 Conda 的运行时 `gitCommit()` 回报 `unknown`。实际 Cantera SDK 和加载对象以构建记录及二进制 SHA-256 绑定。Ubuntu 运行时 Git 短 SHA 为 `9da1e98`。 [Windows DLL 哈希](win_qual_hashes.json) · [Linux ELF 哈希](linux_hashes.txt)

