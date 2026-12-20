# W1-T1 Windows 资格报告

2026-12-20 · 规范 FINAL_SPEC.md v1.1-RC  
规范 SHA-256 **2995C9AFC046D095B8D7446967E9FAA66C8D35DECBEFDF1E40D1049C926DBC2E**  
工作区 E:\gaseq-rust\gaseq-rs · 依赖前缀 E:\gaseq-rust\envs\ct32-win

## 验收

| 门 | 状态 | 实测结果 | 原始证据 |
|---|---|---|---|
| G0-pure | **PASS** | 清空 CANTERA_PREFIX、CONDA_PREFIX 后，domain、view-model、app 共 5 项测试通过，退出 0。纯层依赖树只有 domain。 | [纯层日志](pure_crates_test.log)、[复核](local_recheck.log) |
| G1-win-link | **PASS** | Windows x64 MSVC，默认 ct32-prod / C++17，Debug 和 Release 均完成真实 cxx 链接。Release 构建使用 --locked --offline。ct32-cxx20 独立目录也通过 Windows 构建和清环境冒烟。误加两个 feature 时构建按契约拒绝。 | [构建日志](win_build.log)、[Debug map](win_debug.map)、[Release map](win_release.map)、[C++20 清环境回执](ct32_cxx20/offline_smoke_receipt.json) |
| G1-pe-crt | **PASS** | Debug、Release、Cantera DLL 均为 8664/x64。两个 EXE 均导入 cantera_shared.dll，桥及生成单元均记录 MSVCRT 指令。所审计导入和实载模块无 Debug CRT。 | [Debug PE](dumpbin_smoke_debug.txt)、[Release PE](dumpbin_smoke_release.txt)、[Cantera PE](dumpbin_cantera_shared.txt)、dumpbin_directives_*.txt |
| G1-offline-smoke | **PASS** | Release 单独进程退出 0、stderr 为空。递归收集 21 个 DLL，进程实载 54 个模块。清除三个 Cantera/Conda 环境变量，仅以 System32 和 Windows 组成 PATH。TP、HP、原生相名异常、桥的非法切片、Rust 非法输入、100 次创建销毁通过。 | [回执](offline_smoke_receipt.json)、[递归 PE 扫描](staging_dumpbin.log)、staging_smoke/ |
| G1-license-inventory | **HOLD** | 初版清册已完成，覆盖实际暂存 DLL、全部实载系统模块与 Cargo.lock 全量依赖。VC/UCRT、dbgeng、HDF5、OpenBLAS/LAPACK、SUNDIALS 等发布授权及通知待逐件签核。 | [初版许可清册](license_inventory.md) |

## 工具链与源码

- Windows NT 10.0.26200，目标 x86_64-pc-windows-msvc。VS v143 VC Tools 14.44.35207，cl 19.44.35221，Windows SDK 10.0.26100.0。
- 在仓库 .local 下安装正式发布的 Rust 1.85.0 和 cargo 1.85.0。rustc 完整提交为 4d91de4e48198da2e33413efdcd9cd2cc0c46688。CXX 与 cxx-build 均锁 1.0.194，cc 锁 1.2.57。Cargo.lock SHA-256 为 585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d。[安装日志](rustup_install.log)、[锁解析日志](cargo_lock.log)
- 源码与 Cargo.lock 本地提交为 ac0652ca4aaddfbb7bc9a0aa6f02cc2815b485d6。资格报告及回执随后的本地证据提交纳入。W1-T2 的目录未纳入本工单提交。二进制、工具与缓存留在本地；源码提交无远端推送。
- 根目录为 Rust 2024、resolver 3、BSD-3-Clause 的虚拟 workspace。纯层 CI 定义覆盖 Ubuntu 22.04 和 Windows 2022，本工单在本机执行 Windows 验证。

| 成员 | 边界 |
|---|---|
| gaseq-domain | 纯 DTO、状态对、元素白名单、SI 转换、后端接口 |
| gaseq-app | 注入 BackendFactory 编排点求解，Mock 验证失败传播 |
| gaseq-view-model | 纯 DTO 展示和单位往返 |
| gaseq-backend-cantera | 唯一 native build.rs、cxx 与 C++ 门面。头文件白名单、版本互斥、C++17 指针加长度与 4.0 span 分支 |
| gaseq-shell | 组合根与 gaseq-smoke CLI，独立复算测试夹具的元素库存与目标残差 |

## Conda 输入和实载身份

Conda 安装事务成功。52 项实际包归档的 SHA-256 均与 conda-meta 核对，清单含包名、版本、build、URL、归档和元数据哈希。[安装日志](conda_install.log)、[SHA-256 清单](conda_ct32_win_manifest.json)、[显式环境快照](conda_ct32_win_explicit.txt)

| 对象 | SHA-256 |
|---|---|
| win-64/libcantera-3.2.0-h0728cb6_0.conda | 0cfe977dafd292b0ebce93e9263449564de8d70b3d579da1af20991d4e0da85a |
| win-64/libcantera-devel-3.2.0-h088445d_0.conda | ee1c7f401ecf09f10ebc977e23b194b6efe8d47e3a48006df2942fee0713f30b |
| Library/include/cantera/base/config.h | d118719b58a25bab04b1e802538fedc2dcad4b8126644d81a0cd522ea49a2872 |
| Library/lib/cantera_shared.lib | 8c7ba0afde8215bf8e941607de86b8faffd1e2b7d5797aaf0ba2c27c976f5111 |
| Library/bin/cantera_shared.dll | 011f0ba896e0ad976ae25e8f70493e95f376c6bd1aa7662712f567b332005a96 |
| Debug gaseq-smoke.exe | a3d669c35aa470a9c4d6bbea91d9324968a03c7df50d1a4b4bb54f25f6f9adbc |
| Release gaseq-smoke.exe | b5a1d5a262fe975bedc276ad12796a5729b66103a8ed469694667ec65c5c0113 |

运行时 version() 为 3.2.0，gitCommit() 为 unknown。按 §3.3 使用源包回执补证。固定 Conda 归档内的 recipe 标明 v3.2.0 源包，实际下载源包 SHA-256 等于 recipe 的 f01e25e33f9d5e37db7ababe5af36b60caabff52dba04bb221d53e44735f60ec。上游标签解引用得到 4a8358eb80cfeb50474386b5f9ec0b3a83519889。实载 DLL 哈希与已锁 Conda 包安装文件及 staging 副本相同。[构建 recipe](conda_libcantera_win_recipe.yaml)、[上游标签回执](cantera_upstream_tag.txt)、[实载模块回执](offline_smoke_receipt.json)

## 冒烟结果与适用范围

内存 YAML 使用单相常热容 H2/O2/H2O/Ar 夹具。输入 1200 K、101325 Pa，H2/O2/Ar 分别为 2/1/7 kmol。桥使用明确的单相 element_potential 求解器，无外部机理、动力学或输运文件。fixture_sha256 字段绑定含内嵌 YAML 的 C++ 输入文件。

| 检查 | 实测 |
|---|---|
| TP | 1800 K，H2O 摩尔分数 0.2216199，最大元素残差 7.82×10⁻¹¹ kmol |
| HP | 2987.30854 K，H2O 摩尔分数 0.1760231，最大元素残差 9.05×10⁻¹³ kmol，比焓残差 2.35×10⁻⁶ J/kg |
| 非法输入与销毁 | 错相名由 Cantera MultiPhase::phaseIndex 抛出并经 cxx::Result 进入 InvalidInput。桥拒绝错误长度的切片，纯层拒绝负温输入。100 次会话析构完成。 |
| 运行时 | VCRUNTIME140、VCRUNTIME140_1、MSVCP140 和 dbgeng 来自宿主 System32。此回执覆盖本机清环境进程，宿主离线网络隔离和干净 Windows 镜像留到发布测试。 |

4.0 探针 **DEFERRED**。兼容头使用私有 span，构建器要求独立 CANTERA_PREFIX、独立构建目录和该前缀内的 gaseq-ct40-probe.json。记录键为 source_commit、source_archive_sha256、target、link_stem、config_sha256、link_sha256、runtime_sha256。待用 bfb2c2991fcad214b0bde4ce22048ddfaefe892a 与规范 codeload SHA 构建该 SDK，并验证完整 tree/gitlink、真实签名与运行回执。Windows 的 C++20 对照实际使用 3.2.0。

Linux VM **HOLD**。脚本已通过 Git Bash 的 bash -n；两个指定 Linux 归档已下载并核对 SHA-256，包内路径清单证实 libcantera.so 和实际版本库由 runtime 包提供。Linux 构建、DT_RUNPATH 及 ABI/运行回执须在授权 VMware 中实测。[Linux runtime 包清单](linux_sdk_h5f241fa_0.json)、[Linux devel 包清单](linux_sdk_h56f8a46_0.json)

## 复现

在仓库根运行下列命令。Windows 验证脚本写入窗口构建与纯层日志。staging 命令使用新证据目录。

~~~powershell
Set-Location 'E:\gaseq-rust\gaseq-rs'
pwsh -NoProfile -File scripts/verify_win_w1.ps1 -Mode Pure
pwsh -NoProfile -File scripts/verify_win_w1.ps1 -Mode Native
$dumpbin = 'E:\Program Files\VSC\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\dumpbin.exe'
pwsh -NoProfile -File scripts/stage_win_smoke.ps1 -Dumpbin $dumpbin -SourceManifest "$PWD\evidence\w1\conda_ct32_win_manifest.json" -Evidence "$PWD\target\w1-replay"
~~~

Conda 新前缀可使用 conda_ct32_win_explicit.txt 的完整构建锁回放。归档按 manifest 的 SHA-256 重核，生产构建另核对已安装 SDK 文件。

~~~bash
bash scripts/verify_linux_w1.sh /absolute/isolated/ct32-linux /absolute/new/w1-linux-evidence
~~~

初次运行捕获过 vcvars 命令行引号、MSVC 长路径 include 和 .o 指令路径问题。初版扫描将 dbgeng.dll 当作私有库并显式拒绝；核对 System32 来源后添加了系统项并重跑。失败日志留在 win_build_attempt*.log、pure_crates_test_attempt01.log 和 staging_attempt01/。最终复核重新计算 Release EXE 及全部 staging 文件哈希并比对回执。[复核日志](local_recheck.log)
