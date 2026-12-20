# W4-T1 气相核心资格报告

2026-12-20 · `FINAL_SPEC.md` v1.2-RC · Cantera 3.2.0/C++17

**结果：双平台全部实测门 PASS。** Windows 11 专业版 build 26200 与 VMware Ubuntu 22.04.5 LTS 均通过 58 张 `gaseq-qual` 卡、29 项 G0-pure 测试和 `gaseq-smoke`。

## 提交与输入绑定

| 项目 | 复核标识 |
|---|---|
| W3 基线提交 SHA | `d08ef191ba8cf3fc91a055708f7681c558ef502a` |
| W4 功能提交 SHA | `git log -1 --format=%H -- evidence/w4/w4_t1_core_report.md` |
| 双平台受测 `crates/` Git tree | `213d032358820cf8ac77a3aeab589a26bac16db7` |
| `Cargo.lock` SHA-256 | `585905a499812031431087a6eba45c2c872f84dbd5e4f28f5496369e649a267d` |
| `A_core_reference.json` SHA-256 | `0ae6036700aa80062048789043b9cf68dd7ae29b77043ec484ce9f4177f7f8d2` |
| `nasa21_gas.yaml` SHA-256 | `38db1502e73452dd74dc0d2d403676623d5c39841113068fb996b0a82fbb98c3` |

W3 先行单独提交。W4 提交包含本报告，表中命令解析其完整 SHA，避免 Git 提交对象自引用。两次提交只纳入源码、轻量证据和 W3 截图、图标。W3 spike 的 `.tmp/` 和 W4 的 `.scratch/` 一并忽略。VM 与 Windows 的变更源码及 Cargo.lock 逐文件核对 SHA-256。 [源码同步回执](synced_source_sha256.txt)

## A-core 导数对照

CH4:1、O2:2、N2:7.52，`nasa21_gas.yaml`，2000 K、100000 Pa。参考取独立卡中 δ=2.5×10⁻⁴ 行。两平台下表数值一致。相对误差为无量纲，放行上限 2×10⁻³。

| 路径 | 量 | 参考 | 实测 | 相对误差 | 最后两档或解析交叉校验的相对差上界 |
|---|---|---:|---:|---:|---:|
| Frozen | cp，J/(kg·K) | 1538.07631015 | 1538.07630728 | 1.872e−9 | 5.614e−9 |
| Frozen | cv，J/(kg·K) | 1237.19272240 | 1237.19271952 | 2.327e−9 | 6.980e−9 |
| Frozen | a，m/s | 864.937071289 | 864.937069770 | 1.757e−9 | 5.257e−9 |
| Frozen | cp/cv | 1.24319864020 | 1.24319864077 | 4.551e−10 | 1.366e−9 |
| Frozen | Γₛ | 1.24319864514 | 1.24319864077 | 3.513e−9 | 1.051e−8 |
| Equilibrium | cp，J/(kg·K) | 1775.10410319 | 1775.10404382 | 3.345e−8 | 4.350e−7 |
| Equilibrium | cv，J/(kg·K) | 1457.21441836 | 1457.21444345 | 1.722e−8 | 4.514e−7 |
| Equilibrium | a，m/s | 856.883137361 | 856.883156816 | 2.271e−8 | 1.141e−8 |
| Equilibrium | cp/cv | 1.21814887420 | 1.21814881248 | 5.066e−8 | 1.638e−8 |
| Equilibrium | Γₛ | 1.21716980294 | 1.21716985822 | 4.541e−8 | 2.281e−8 |

三档均执行 T±、P± 指数扰动、单侧一致性、正性及分母不确定度门。定容点复核体积，SP 通过同一光滑温区内的熵根求得，端点经后验审计并保留同一气相。Frozen 用 NASA7 解析 cp、cv 和声速，经有限差分校验后发布。失败的导数带 `Unavailable` 原因。导数通过 `gaseq_app::responses` 按需计算，批量求解入口保留原有求解开销。 [Windows 卡](windows_cards.jsonl) · [Ubuntu 卡](linux_cards.jsonl)

## Sweep、状态转接与持久化

| 验证 | Windows 11 | Ubuntu 22.04.5 LTS |
|---|---|---|
| B05，1200–2400 K，含端点，1000 点线性 | PASS，1000/1000，21275.547 ms | PASS，1000/1000，11310.802 ms |
| 资格进程至 Sweep 结束峰值内存 | 26050560 B，24.844 MiB | 34217984 B，32.633 MiB |
| 完整扫描 worker / 最大在途 | 1 / 1 | 1 / 1 |
| 取消时已收结果 / 总入队 / 已启动 | 5 / 7 / 6 | 7 / 9 / 8 |
| 取消点 / 取消到返回 / 过期覆盖 | 995 / 0.395 ms / 0 | 993 / 0.316 ms / 0 |
| 温度故障隔离 | OutOfRange、PASS、PASS | OutOfRange、PASS、PASS |
| 反应物 O₂ 量故障隔离 | Infeasible、PASS、Infeasible | Infeasible、PASS、Infeasible |
| P 与 Φ 对数轴，各 5 点 | PASS，2 worker，最大在途 2 | PASS，2 worker，最大在途 2 |
| R » P / R « P | PASS，10 个痕量物种原位保留 | PASS，10 个痕量物种原位保留 |
| schema 1.0 | PASS | PASS |

两平台各完成一次最终 1000 点计时。内存取 Windows PeakWorkingSetSize 和 Linux VmHWM，涵盖进程启动至扫描结束。资格进程没有子进程。运行内存预算 B 为 2 GiB，0.8B 为调度水位。首次扫描为 1 worker，短对数扫描以实测工作集准入 2 worker。结果按索引保留精确 SI 轴输入；取消后旧 revision 的整批回包被拒绝发布。

R » P 检查候选集合修改与旧结果过期。R « P 逐位比对完整气相组成、T/P、revision 与流确认态，跨库和过期分别返回 `DataMismatch`、`Stale`，失败结果返回 `InvalidInput`。G0-pure 另覆盖 1e−200 kmol 痕量。重开校验覆盖 UTF-8 文件名与字段、可选结果快照、未知扩展、二进制负零与最小正次正规数、超过 JS 安全范围的字符串 revision、换库拒绝、同目录原子替换、非法保存后保留原文件及未来版本只读。

为满足锁文件冻结，`gaseq-app` 持有校验门和原子文件事务，`gaseq-shell` 通过该接口提供仓库已有的 `serde_json` 编解码。W3 的 Cargo.lock 中 `gaseq-app` 仅依赖 `gaseq-domain`，直接加依赖会改变锁文件。本次只启用既有 `serde_json` 的保精度特性，零新 crate，`gaseq-domain` 保持零外部依赖。

## 回归与环境

| 门 | Windows 11 | Ubuntu 22.04.5 LTS |
|---|---:|---:|
| G0-pure，Cantera/Conda 三变量清空 | PASS 29/29 | PASS 29/29 |
| B 同库 | PASS 16/16 | PASS 16/16 |
| C 子集与路径 | PASS 10/10 | PASS 10/10 |
| He | PASS 13/13 | PASS 13/13 |
| SV CR=10 Frozen/Equilibrium | PASS 2/2 | PASS 2/2 |
| §7.3 既有 Cantera 3.2 缺陷回归 | PASS 9/9 | PASS 9/9 |
| gaseq-smoke | PASS，100 次建销 | PASS，100 次建销 |

两平台 CR=10 后态冻结为 687.14932594 K、2304710.13229 Pa，平衡为 685.89193192 K、2300492.81282 Pa。Smoke 的 TP、HP 与预期拒绝均通过，HP 焓残差 2.35×10⁻⁶ J/kg。

Rust 均为 1.85.0，构建及测试均使用 `--locked --offline`。Windows 从独立 staging 启动，进程环境只含系统路径与线程控制变量，已观测模块来自 staging 或 System32。Ubuntu 在限定 VM 路径内同步源码，因根分区余量很低，release 构建沿用该路径下已有的离线 Cargo 目标缓存，测试使用 W4 独立目标。运行从 W4 staging 以 `env -i` 启动，动态链接指向 W3 已验收的 staging 库目录，`ldd` 无缺库或 Conda SDK 路径。`w3_ui_linux` 未参与任何文件操作。两个资格进程均在启动前设 BLAS 线程数变量为 1。

第二轮 W4 检查发现最大在途计数重复扣减，双平台 P/Φ 对数轴卡 FAIL。保留当轮 W4 卡，移除重复扣减后重建并全量重跑。本表使用最终轮实测，计时仅代表本轮两台机器。 [Windows 第二轮](windows_attempt2_w4_cards.jsonl) · [Ubuntu 第二轮](linux_attempt2_w4_cards.jsonl)

- Windows [构建](windows_build.log) · [G0-pure](windows_g0_pure.log) · [资格 JSON](windows_qual.json) · [加载及退出回执](windows_qual_receipt.json) · [Smoke](windows_smoke.json) · [Smoke 回执](windows_smoke_receipt.json)
- Ubuntu [构建](linux_build.log) · [G0-pure](linux_g0_pure.log) · [资格 JSON](linux_qual.json) · [动态链接](linux_ldd.log) · [二进制及 SDK 摘要](linux_hashes.txt) · [Smoke](linux_smoke.json) · [资格退出码](linux_qual.exit) · [Smoke 退出码](linux_smoke.exit)

复核命令 `python -B evidence/w4/verify_w4.py` 校验卡片清单与计数、双平台导数、进程退出、Smoke 和 G0-pure 回执。
