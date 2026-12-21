# W11-DOCS-PACK 交付报告：`v1.0.0` 双语 README、SBOM 更新与打包自动化

> **日期**：2026-12-20  
> **隔离核验**：仅写入允许白名单路径；根 `Cargo.lock` SHA-256 = `585905A499812031431087A6EBA45C2C872F84DBD5E4F28F5496369E649A267D`（**未改动**）；未修改 `apps/gaseq-desktop/`、`crates/`、`data/`、根 `Cargo.toml`、`.gitignore`、`reviews/`、`evidence/w1/`–`w10/`；未执行 `git add` / `git commit` / `git push` / `gh release create`。

---

## 1. 交付产物清单

| 产物 | 路径 | 状态 |
| --- | --- | --- |
| 英文出版级 README | [README.md](file:///E:/gaseq-rust/gaseq-rs/README.md) | DONE |
| 简体中文出版级 README | [README.zh-CN.md](file:///E:/gaseq-rust/gaseq-rs/README.zh-CN.md) | DONE |
| 第三方声明（追加 `v1.0.0` 增补） | [THIRD_PARTY_NOTICES.md](file:///E:/gaseq-rust/gaseq-rs/docs/THIRD_PARTY_NOTICES.md) | DONE |
| SPDX 2.3 SBOM | [sbom.spdx.json](file:///E:/gaseq-rust/gaseq-rs/docs/sbom.spdx.json) | DONE（556 包，PASS） |
| SBOM 校验回执 | [sbom_v1_validation.json](file:///E:/gaseq-rust/gaseq-rs/evidence/w11/w11_docs_pack/sbom_v1_validation.json) | DONE |
| 本机打包工具链探测 | [packaging_toolchain_survey.json](file:///E:/gaseq-rust/gaseq-rs/evidence/w11/w11_docs_pack/packaging_toolchain_survey.json) | DONE |
| Windows 发布打包脚本 | [build_release_v1.ps1](file:///E:/gaseq-rust/gaseq-rs/scripts/build_release_v1.ps1) | DONE |
| Dry-run 验证回执 | [dryrun_verify.json](file:///E:/gaseq-rust/gaseq-rs/evidence/w11/w11_docs_pack/dryrun_verify.json) · [release_manifest_v1.0.0.json](file:///E:/gaseq-rust/gaseq-rs/evidence/w11/w11_docs_pack/dryrun_out/release_manifest_v1.0.0.json) · [SHA256SUMS.txt](file:///E:/gaseq-rust/gaseq-rs/evidence/w11/w11_docs_pack/dryrun_out/SHA256SUMS.txt) | DONE |

---

## 2. 双语 `README.md` 与 `README.zh-CN.md`

- 顶部互链：`[English](README.md) | [简体中文](README.zh-CN.md)`；
- 完整覆盖 `v1.0.0` 特性矩阵：`TP`/`HP`/`UV`/`SP`/`SV(CR)` 冻结与平衡、变物性 $c_p(T)$、有界 `Sweep` + 纯矢量 SVG / `2400×1600` PNG、石墨 `C(gr)`、入射/反射激波（含亚-CJ 分支保护）、CJ 爆轰、多热力学库工作台（内置 `NASA-22`/`NASA-23+C(gr)`/清洗版 `C3Mech V4.2.0` + 一键导入本地 Burcat `.dat` & 逐物种冲突基准仲裁）、单物种 CRUD + `30+30` 门禁、`schema 2.0`（兼容 `1.0`）、EN / 中文切换、Win11 Mica 暗/亮双主题、全离线运行；
- 精度总表全部引自 `W3`–`W9` 实测报告（`B` 组 16/16、`D` 组 6/6、`E` 组 10/10 + 2/2 亚-CJ 拦截 + 2/2 超驱正例、`F` 组 6/6、Win–Linux 最大相对差 `1.074e-7`、双平台 10,000 次 RSS 压测）；
- 截图展示区引用 `docs/screenshots/` 下全部 6 个 `W10-UI-V1` 目标文件名；
- 包含 Windows 安装包与绿色便携 ZIP 说明、WebView2 离线提示、Burcat 官方下载与本地导入指引（`https://respecth.elte.hu/burcat.php`，明确不随包分发）、源码构建指南、`BSD-3-Clause` 许可证、`C3Mech V4.2.0`（`CC-BY-4.0`）与 Girhe et al. (2026) 完整引用、Cantera & NASA Glenn 致谢。

---

## 3. `docs/sbom.spdx.json` 与 `docs/THIRD_PARTY_NOTICES.md` 更新

- SPDX 2.3 严格校验结果：**PASS**（0 错误）
- 包总数：**`556`**（较 W7 的 `548` 新增 `8` 项），`relationships` 总数：**`556`**
  - `Rust`: `473`（新增 `gaseq-thermo-db`，`BSD-3-Clause`，0 外部 crate 依赖）
  - `WindowsDll`: `36`
  - `LinuxSo`: `36`
  - `Catalog`: `11`（新增 `nasa_gas_graphite_23.yaml` 与 `data/catalogs/c3mech_v420/` 下 6 个文件，均记录实测 SHA-256，`CC-BY-4.0`）
- `burcat_included`: **`false`**
- `THIRD_PARTY_NOTICES.md` 顶部已插入 `v1.0.0 Release Addendum`，完整保留原有 W7 条目并补充 `C3Mech V4.2.0` 署名、Girhe et al. (2026) 引用及 Burcat 不随公开 Release 再分发声明。
- `sbom.spdx.json` SHA-256：`5ab3b750e6bccc11e1f151a44a8ac46d28686667bec3f169d66f62089db01652`

---

## 4. 本机打包工具链与 `gh` 认证状态

- **已安装**：`iexpress.exe`（`C:\Windows\system32\iexpress.exe`）、`Compress-Archive`、`gh.exe`（`E:\Program Files\GitHub CLI\gh.exe`）、`git.exe`、`pwsh.exe`
- **未安装**：`makensis.exe`（NSIS）、`ISCC.exe`（Inno Setup）、`wix.exe` / `candle.exe` / `light.exe`（WiX）、`cargo-tauri.exe`、`7z.exe`
- **`gh` 认证就绪**：**是**（账号 `wangdu817`，未打印任何 token 或凭证）
- **`setup.exe` 实际后端**：因未安装第三方安装器编译器，`build_release_v1.ps1` 自动回退至 Windows 内置免依赖 **`iexpress_sfx`** 自解压安装器，内嵌 `payload.zip` 与 `install.ps1` / `install.cmd`（支持默认 `%LOCALAPPDATA%\Programs\Gaseq RS`、安装目录选择、开始菜单快捷方式及 `uninstall.ps1`），并同步输出可复用 NSIS 模板 **`Gaseq-RS-v1.0.0.nsi`**。

---

## 5. `build_release_v1.ps1` Dry-Run 验证结果（`evidence/w6/portable_stage`）

- 打包前强校验：**PASS**（`gaseq-desktop.exe` 存在、36 个 DLL、0 Debug CRT、0 `burcat*`、`data/catalogs/c3mech_v420/` 完整）
- 退出码：**`0`**
- 便携 ZIP 内部校验：`54` 项、`36` 个 DLL、**`0` 个 `burcat*`**、必备文件 **`0` 缺失**
- `SHA256SUMS.txt` 复算校验：**PASS**（`true`）

| 产物 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `Gaseq-RS-v1.0.0-windows-x64-portable.zip` | `33,991,225` | `2e6f237d9556fcfb104fd99aea10558165e511cdc67fbf46ad890d646fa508db` |
| `Gaseq-RS-v1.0.0-windows-x64-setup.exe`（`iexpress_sfx`） | `33,705,984` | `d9d141167810c6e650c15bce4f7d991202a0518efbc8eecaaf9dfa525b8eeaab` |
| `Gaseq-RS-v1.0.0.nsi` | `963` | `1e7d56bb1b59092be067c584fd6dc2e0c35953d09fb9be01b0d849bdf65e9846` |

> 验证完成后已清理 `dryrun_out/` 下的大体积临时 `.zip` 与 `.exe`，保留 `Gaseq-RS-v1.0.0.nsi`、`release_manifest_v1.0.0.json`、`RELEASE_NOTES_v1.0.0.md`、`SHA256SUMS.txt` 及验证日志。

---

## 6. 调试修正记录

1. 初次 dry-run 捕获 `.sed` 模板内 `$Version?` 未加花括号，已修正为 `${Version}?`。
2. 次轮捕获 `RELEASE_NOTES` here-string 内 `\$c_p(T)\$` 触发 PowerShell 变量解析，已修正为纯文本 `c_p(T)`。
3. 同时捕获 `iexpress.exe` 异步写入阶段 `Test-Path` 提前命中（172 KB），已改为 `Start-Process -Wait -PassThru`、添加 `SourceFiles0` 尾部反斜杠 `\` 并增加 `setup.exe >= 0.9 * payload.zip` 体积防截断校验，最终实测 `setup.exe` 为 `33,705,984` 字节且退出码 `0`。
