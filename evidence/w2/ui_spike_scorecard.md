# W2-T1 · Gaseq-RS UI 同场测评

**决策：UI HOLD。** Windows 本机实证分为 **Tauri 59/100，egui 46/100**。两者均未到 80 分，跨平台硬门也未关闭。GPUI Kit 到限退出。建议先复核 Tauri 的输入、DPI 和离线部署门，正式框架待复核完成后再决策。

依据为 `E:\gaseq-rust\reviews\FINAL_SPEC.md` v1.2-RC §2.3、§6。两套样机使用独立 Cargo workspace，在同一台 Windows 11 Pro 26200、i7-13700F、约 31.7 GiB RAM、RTX 3060 Ti、Rust 1.85.0 x64 MSVC、VC 14.44.35207 / Windows SDK 10.0.26100.0 下复建。构建为同档开发版，无调试符号。桌面截图的客户区均为 1280×800、96 DPI。规范 SHA-256、系统版本、图形驱动、电源方案和运行时版本见 [host_environment.json](host_environment.json)。

## 1. 真实计算和样机回执

|候选|构建与运行|最终 EXE|字节|SHA-256|
|---|---|---|---:|---|
|Tauri v2.8.5 + TypeScript 5.8.3 + ECharts 5.6.0|Windows `cargo build/test --locked --offline` 通过，前端锁定离线恢复及单测通过。实测启动、界面求解、导出。| `E:\gaseq-rust\gaseq-rs\spikes\w2_ui\tauri_v2\target\debug\tauri-spike.exe` |12,156,416|`0f5c7e6f171237ec274e631ec65a4fc6661b3f5d5cb190301964d14609321497`|
|eframe/egui + egui_extras 0.31.1|Windows `cargo build/test --locked --offline` 通过。实测启动、界面求解、导出。| `E:\gaseq-rust\gaseq-rs\spikes\w2_ui\egui_app\target\debug\egui-spike.exe` |15,752,192|`7139df596278dd1f106b8409fe229f386d2edade3f50bc72b6c32d692be840b0`|
|GPUI Kit 1.0.0 / gpui 0.3.0|限时 120 秒，Cargo 最后一行是 `Updating crates.io index`。到限结束进程树，未进入 Rust 编译。|—|—|—|

两个 EXE 的 PE 导入均出现 `cantera_shared.dll`。共同的 Rust 调用链为 `CanteraFactory → evaluate → prepare → solve_pair(Target::Tp)`，计算与 GUI 同进程。1800 K、101325 Pa 的共同工况为 H2 2、O2 1、AR 7 kmol，实测 H2O 产量 **1.995119767337 kmol**，最大元素库存差 **7.82×10⁻¹¹ kmol**。两个 Windows 单测入口另跑 3600 K、230000 Pa，数组随输入改变。Tauri GUI 回执还保存了 DOM 合成 F10 触发 3600 K、101325 Pa 的返回值。egui GUI 回执的自动启动试验调用与 Compute 按钮共用的提交路径。

W1 后端当前只提供内嵌四物种 `smoke-gas`。500 行目录和 1000 点曲线均显示 **SAMPLE**。真实 TP 区显示后端提供的 11 项并列物性，传输关闭。样机工况采用 K/Pa。单位切换、通用 Sweep、全机理、额外物性以及其他 W8 资格待后续交付。[Tauri 构建与原生 TP 单测](tauri_build_receipt.log) · [egui 构建与原生 TP 单测](egui_final_receipt.log) · [Tauri GUI 回执](tauri_evidence_dark_3.json) · [egui GUI 回执](egui_evidence_dark_7.json)

## 2. §2.3 百分制逐项评分

每项按原权重二值记分。下表为 **Windows 已实证分**。★ 的跨平台硬门另须适用平台全部实测，当前 Ubuntu 22.04 缺证据，因此全部共通 ★ 项的跨平台结论为 HOLD，Win11 缺运行时硬门也未通过验证。软件注入的按键、自动化 GUI 证据及单测的覆盖如表所示。

|维度 / 满分|检查项|单项满分|Tauri|egui|证据或待复核项|
|---|---|---:|---:|---:|---|
|科学输入 24|★ 中文 IME 组词和提交无重入|6|0|0|`PENDING_INTERACTIVE_CHECK`。物理中文输入法仍需复核。|
|科学输入|★ F10 / Tab / 回车按焦点|6|0|0|`PENDING_INTERACTIVE_CHECK`。Tauri 合成 F10 已出真实结果，整套物理键盘次序待复核。|
|科学输入|★ 化学标签与原 ID|6|6|6|Tauri 检查 DOM 的 SUB/SUP、CODE 和逗号原名。egui 检查 500 行实际截图的 Unicode 化学标签和独立原 ID。|
|科学输入|★ TSV 极值与符号往返|6|6|6|TSV 单测核 f64 最大有限值、最小非零次正规值、负号、负零、含逗号物种名和可逆转义。Excel/Origin 实际导入待复核。|
|视觉与阅读 20|★ 横向导航、指标带、镜像同屏|5|5|5|两者 1280×800 截图均有横导航、指标带、等宽表和至少八行物性。|
|视觉与阅读|深浅两主题|5|5|5|两者各有实机客户区截图。|
|视觉与阅读|系统材质启用与回退|5|5|0|Tauri 在 Win11 透明开关开启时请求 Mica，前两条工具栏的材质路径与强制 `-Solid` 的实色截图可对照，表区始终实色。egui 实测实色主题，Win11 系统材质未接入。|
|视觉与阅读|★ 小数点对齐及高 DPI 无裁切|5|0|0|`PENDING_INTERACTIVE_CHECK`。100% 可见，150%/200% 系统 DPI、跨屏和像素误差尚未实测。|
|科学图 20|★ Log 跳过非正值|5|5|5|1000 点夹具有 31 个零点和 46 个负点。SVG 中 OH 曲线分成三段，两个空洞有机器检查。|
|科学图|★ 不同量纲双轴和图例绑定|5|5|5|T (K) 左轴实线，X_OH (-) 右轴虚线。两套实际导出均带轴、单位、刻度和图例。|
|科学图|★ 可编辑矢量 SVG|5|5|5|XML 复验有 path 和 text，image / 内嵌位图数为 0。|
|科学图|PNG 高分辨率|5|5|5|两份 PNG 均从文件头和实际解码核为 2400×1600。|
|响应与表格 16|★ 500 行后台滚动最大轮 p95 ≤33 ms|4|4|4|两套各跑 3×30 秒，TP 每 250 ms 触发。见下节 Windows 原始时序。|
|响应与表格|编辑后滚动焦点保持|4|0|0|`PENDING_INTERACTIVE_CHECK`。编辑焦点、选择范围、滚动位置的联合回放待做。|
|响应与表格|1000 点悬停同步|4|4|0|Tauri 以 ECharts showTip 走现有 formatter，GUI 回执显示点 349 的两条原值。egui 已接准星和双原值，现场指针同步待复核。|
|响应与表格|简单两列粘贴校验和撤销|4|4|0|Tauri GUI 回执核负数阻止 Apply，正例应用，Undo 恢复。egui 单测核整批预验证，物理剪贴板到预览、应用和撤销待复核。|
|部署与维护 20|★ Win11 断网缺运行时实测|5|0|0|开发机已有运行时。干净离线镜像上先移除所需运行时再验证。|
|部署与维护|★ Linux 22.04 声明基线启动|5|0|0|`LINUX_VM_PENDING`。需要原生桌面和依赖回执。|
|部署与维护|Win10 离线兼容|5|0|0|Windows 10 离线镜像待实测。|
|部署与维护|依赖锁定及资源门可回放|5|0|0|Cargo/JS 锁、锁定离线构建、三次进程冷启和原始 RSS/帧时已归档。完整部署资源门的二十次可操作冷启、便携包和隔离复验仍待做。|
|**总计**||**100**|**59**|**46**|**两套均 HOLD。**|

截图及可重放证据：[Tauri 暗](tauri_dark.png) · [Tauri 亮](tauri_light.png) · [Tauri 实色回退](tauri_dark_solid.png) · [egui 暗](egui_dark.png) · [egui 亮](egui_light.png) · [egui 物种](egui_dark_species.png) · [egui 双轴](egui_dark_sweep.png) · [TSV 前端测试](tauri_tsv_tests_verified.log) · [锁文件与原生依赖哈希](locked_inputs.json)

## 3. 性能、导出与部署

|本机实测|Tauri|egui|
|---|---:|---:|
|进程冷启首次可见窗口，3 次（ms）|164.51 / 162.66 / 174.74|600.77 / 676.85 / 790.06|
|GUI 自动回执完成（ms，含至少一次 TP 和导出）|2089.91|2065.14|
|500 行滚动每轮 p95（ms）|16.80 / 16.80 / 16.80|17.81 / 18.73 / 18.47|
|500 行滚动三轮最大 p95（ms）|16.80|18.73|
|同一滚动基准的进程树峰值 RSS（MiB）|524.8|143.0|

冷启为退出候选进程后重新启动，保留 OS 文件缓存，Tauri 使用各次独立配置目录。首次可见窗口是采样观察值。Tauri 记录 requestAnimationFrame 间隔，egui 记录原生 UI update 间隔，均为应用端帧代理，未采集 DWM 合成呈现间隔。RSS 对每次采样的根进程及其子进程工作集求和，共享页可能重复计入。筛选 500 行的脚本滚动和模拟每 250 ms 的真实 TP 提交走各自正常渲染及提交路径。预跑及中间换版回执保留以核对，表中使用最终 EXE 对应样本。初次 egui 预跑随构建并行，最大轮 p95 61.415 ms，保留为早期失败观测。[Tauri 原始帧时](tauri_frames.json) · [egui 原始帧时](egui_frames.json) · [Tauri 进程树回执](tauri_bench_dark_2.json) · [egui 进程树回执](egui_bench_dark_7.json) · [egui 初始预跑](egui_bench_dark_1.json)

[tauri_sweep.svg](tauri_sweep.svg) · [tauri_sweep.png](tauri_sweep.png) · [egui_sweep.svg](egui_sweep.svg) · [egui_sweep.png](egui_sweep.png) · [PNG 解码、SVG 元素和断线校验](export_validation.json)

- **Tauri** 的化学排版、焦点和样式主要用原生 HTML，500 行目录只挂载可见区及缓冲行，本机样本为 27 行。IPC 仅初始化批数据、TP 批请求和导出文件。ECharts、TypeScript 编译输出及 CSS 均为本地资源。Tauri 家族配套 crate 有显式锁定，早期宽解析造成 runtime trait 不匹配，修复前日志保留。Windows 上多进程 WebView 的 RSS 开销见上表。
- **egui** 使用原生窗口、TableBuilder 虚拟行、系统 Microsoft YaHei 与 Segoe UI Symbol 回退和等宽数值。两套曲线共享点数据，egui 的绘制及 SVG/PNG 导出由 Rust 实现，后续要持续复核屏幕与导出的刻度、单位、间断及交互等价性。比较便携包要等依赖闭包齐备，表中 EXE 字节仅用于核实产物。
- **Windows 离线**。本机注册表 WebView2 Evergreen 为 **159.0.4402.72**。启动脚本可检测 Evergreen 或接收 `-FixedWebView2` 私有完整目录。Win10 x64 分支需锁定经审核的微软 Fixed Version、文件清单和哈希，验证目录结构、运行权限、断网启动、升级和回滚。Win11 干净镜像也需分别验证缺失与已有场景。egui 无 WebView2 依赖，离线图形、字体、VC 和 Cantera 依赖闭包同样要验证。[Microsoft WebView2 分发文档](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution)
- **Ubuntu 22.04**。Tauri 声明 WebKitGTK 4.1，独立预检和离线包版本仍待核。egui 要核实际 X11/Wayland 会话、GL 图形驱动、CJK 字体与 Cantera 私有库。需要在 Ubuntu 22.04 桌面下各跑启动、真实 TP、字体、键盘及导出，状态为 `LINUX_VM_PENDING`。[Tauri Linux 构建前置依赖](https://v2.tauri.app/start/prerequisites/)
- **GPUI Kit**。独立 probe 的清单锁定 Kit 1.0.0，上游发布清单钉住默认 gpui 0.3.0。120 秒停在 crates.io 索引，编译和 MSRV 结论未知。官方有 DataTable 及 Input，Windows 中文组词、可编辑滚动表、Mica/高对比回退均缺本机证据。按 §2.3 从 W2 候选退出。[原始 stdout](gpui_probe_stdout.log) · [原始 stderr](gpui_probe_stderr.log) · [限时结果](gpui_probe_outcome.txt) · [GPUI Kit 上游](https://github.com/longbridge/gpui-kit)

## 4. Owner 本地复核

在 PowerShell 分别执行，脚本自动向子进程 PATH 注入 `ct32-win\Library\bin`。默认打开 Equilibrium，按 F10 或 Compute 跑真实 TP。两窗口打开后可以移动并并排查看。两条脚本均已实际启动并在 10 秒内观察到窗口。[一键启动回执](launcher_smoke_titled.json)

```powershell
& 'E:\gaseq-rust\gaseq-rs\evidence\w2\run_tauri_spike.ps1'
& 'E:\gaseq-rust\gaseq-rs\evidence\w2\run_egui_spike.ps1'
```

|两分钟顺序|现场检查|
|---|---|
|0:00–0:35|根窗口按 F10，核状态和产物。切入物种过滤框，使用本机拼音逐字组词，组合期间试 Enter、F10 和 Esc，确认只提交一次且无意外求解。|
|0:35–1:10|回 Equilibrium，Tab 和 Shift+Tab 遍历输入，Enter 提交、Esc 取消。粘贴两列 H2 / 3、O2 / 0.5，预览、应用、Undo，再用负值检查整批拒绝。|
|1:10–2:00|切暗亮主题及 Details，滚动 Species，返回后确认编辑与滚动焦点。Sweep 切 Log 并悬停点 220 和 349，核断线计数 77 和两条同点原值。|

系统 150%/200% DPI、跨屏、Win10/Win11 隔离离线、Ubuntu 22.04 和资源门在独立复核场次留原始样本。
