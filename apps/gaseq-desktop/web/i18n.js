"use strict";
/* Centralized EN/ZH dictionary for Gaseq RS Desktop (W6-UI-I18N).
 * Zero raw colors, zero external URLs, zero emojis.
 * Raw species identifiers, formulas, units, and numeric values are never translated.
 */
window.GASEQ_I18N = (function () {
  const STORAGE_KEY = "gaseq.lang";
  const SUPPORTED = ["en", "zh"];

  const DICT = {
    en: {
      "update.check": "Check Updates",
      "update.checking": "Checking for updates…",
      "update.available": "Update available",
      "update.up_to_date": "You’re up to date",
      "update.offline": "Could not check for updates",
      "update.disabled": "Update checks are disabled",
      "update.current": "Current version",
      "update.latest": "Latest version",
      "update.install": "Download & Install",
      "update.release": "Open Release Page",
      "update.portable": "Open Release Page to Download Portable",
      "update.downloading": "Downloading and verifying the installer…",
      "update.ready": "Verified installer is ready",
      "update.failed": "Update action failed",
      // Chrome / header
      "nav.aria": "Workspace views",
      "nav.eq": "Equilibrium",
      "nav.sweep": "Sweep",
      "nav.species": "Species",
      "search.placeholder": "Search species & commands",
      "search.short": "Search",
      "title.openProj": "Open project (.gaseq.json)",
      "title.saveProj": "Save project (.gaseq.json · schema 1.0)",
      "title.theme": "Switch theme",
      "title.lang": "Switch language (中文 / EN)",
      "btn.langSwitch": "中文",
      "btn.details": "Details",
      "title.min": "Minimize",
      "title.max": "Maximize / Restore",
      "title.close": "Close",

      // Control strip
      "strip.modeAria": "Problem type",
      "strip.modeTitle.TP": "Specified T & P equilibrium",
      "strip.modeTitle.HP": "Constant-pressure adiabatic combustion",
      "strip.modeTitle.UV": "Constant-volume adiabatic combustion",
      "strip.modeTitle.SP": "Isentropic pressure change",
      "strip.modeTitle.SV": "Isentropic compression or expansion",
      "strip.modeTitle.SHOCK": "Incident/reflected shock",
      "strip.modeTitle.CJ": "Chapman-Jouguet detonation",
      "strip.frozen": "Frozen",
      "strip.eq": "Equilibrium",
      "strip.tunitAria": "Temperature unit",
      "strip.punitAria": "Pressure unit",
      "strip.statusTitle": "Inspect solver diagnostics",
      "strip.phiTitle": "Equivalence ratio ({status})",
      "strip.phiUndefined": "Equivalence ratio undefined or requires stream confirmation",
      "strip.cr": "CR",
      "strip.crTitle": "Compression ratio (V₁/V₂)",

      // Status labels
      "status.running": "Running · Cantera {ver}",
      "status.idle": "Idle · Ready",
      "status.stale": "Stale",
      "status.staleReason": "Stale · {reason}",
      "status.solved": "Solved · Cantera {ver}",
      "status.solvedShort": "Solved · {ver}",
      "status.live": "Live · Cantera {ver}",
      "status.infeasible": "Infeasible",
      "status.dataMismatch": "DataMismatch",
      "status.cancelled": "Cancelled",
      "status.error": "Error",
      "status.phaseEq": "Eq",
      "status.phaseFrz": "Frz",

      // Panes & tables
      "react.title": "Reactants",
      "react.readOnly": "Read only",
      "react.add": "+ Add",
      "react.addTitle": "Add reactant species from active catalog",
      "react.resetTitle": "Restore B05",
      "react.colSpecies": "Species",
      "react.colAmount": "Amount · mol",
      "react.colFrac": "Mole fraction",
      "react.elements": "Elements",
      "react.delTitle": "Remove species",
      "react.elemResidTip": "{el}: residual {res} kmol",
      "react.elemAtomTip": "{el}: {n} mol atoms",

      "prod.title": "Products",
      "prod.traces": "Traces",
      "prod.copyTitle": "Copy Products TSV",
      "prod.colSpecies": "Species",
      "prod.colFrac": "Mole fraction",
      "prod.colPpm": "ppm · molar",
      "prod.gasPhase": "Gas phase",
      "prod.traceShown": "{n} trace (< 1 ppm)",
      "prod.traceHidden": "{n} trace hidden",
      "prod.empty": "No product state yet — press Compute (F10)",
      "prod.diag": "Diagnostics",

      // Selected Reactant figure card
      "fig.heading": "Selected Reactant",
      "fig.molarMass": "Molar mass",
      "fig.feedShare": "Feed share",
      "fig.speciesData": "Species data →",
      "fig.noStruct": "No reviewed structure (illustration hidden)",
      "fig.collapse": "Hide",
      "fig.expand": "Expand",
      "fig.autoCollapsed": "Auto-collapsed ({n} rows)",

      // Middle rail
      "rail.compute": "Compute",
      "rail.toP": "R » P",
      "rail.toPTitle": "Copy allowed candidate species set from reactants to products",
      "rail.toR": "R « P",
      "rail.toRReady": "Transfer exact checked product composition & T/P into reactants (gaseq_app::transfer)",
      "rail.toRDisabled": "Solve a valid equilibrium/frozen state first (no stale snapshot)",
      "rail.setPhi": "Set Φ",
      "rail.paste": "Paste",
      "rail.copyAll": "Copy All",
      "prop.copy": "Copy Properties",
      "modal.speciesLoading": "Loading eligible species…",
      "modal.speciesCount": "Showing {shown} / {total}",
      "modal.speciesEmpty": "No matching species",
      "modal.speciesStale": "The active library or case changed. Reopen Add Reactant and try again.",
      "rail.csv": "CSV",
      "rail.undo": "Undo",

      // Properties table
      "prop.aria": "Thermodynamic properties",
      "prop.leftHead": "Reactants · Feed",
      "prop.colProp": "Property",
      "prop.colUnit": "Unit",
      "prop.rightIdle": "Products · Idle",
      "prop.rightPrefix": "Products · {mode} {phase}",
      "prop.editTitle": "Edit {name}",
      "prop.T": "Temperature",
      "prop.P": "Pressure",
      "prop.rho": "Density",
      "prop.h": "Enthalpy",
      "prop.u": "Internal energy",
      "prop.s": "Entropy",
      "prop.M": "Molar mass",
      "prop.cp": "Heat capacity",
      "prop.gamma_s": "Isentropic exp.",
      "prop.a": "Sound speed",
      "prop.cv": "Const-vol heat cap.",
      "prop.gamma": "Ratio cₚ/cᵥ",
      "prop.v": "Specific volume",
      "prop.a_frz": "Frozen sound speed",
      "prop.a_eq": "Equil. sound speed",
      "prop.vp_vr": "Volume ratio",
      "prop.np_nr": "Mole ratio",
      "prop.dT": "Temperature Δ",

      // Diagnostics drawer
      "drawer.title": "Diagnostics",
      "drawer.closeTitle": "Close details",
      "drawer.solverPath": "Solver path",
      "drawer.state": "State",
      "drawer.backend": "Backend",
      "drawer.path": "Path",
      "drawer.constraint": "Constraint",
      "drawer.stability": "Stability",
      "drawer.revision": "Revision",
      "drawer.elapsed": "Elapsed",
      "drawer.farkas": "Farkas certificate",
      "drawer.farkasCols": "Columns: {pos}/{tot} positive, 0 negative",
      "drawer.cgTitle": "var-cₚ(T) vs const-γ₁",
      "drawer.gamma1": "γ₁ (at T₁)",
      "drawer.t2Const": "T₂ const-γ",
      "drawer.dtDiff": "ΔT (real−const)",
      "drawer.p2Const": "P₂ const-γ",
      "drawer.dpRel": "ΔP rel",
      "drawer.elemRes": "Element residuals",
      "drawer.elemEmpty": "No solved element balances yet.",
      "drawer.tgtRes": "Target residuals",
      "drawer.winMat": "Window & Material",
      "drawer.chrome": "Chrome",
      "drawer.mica": "Win11 Mica",
      "drawer.solid": "Solid Fallback",
      "drawer.osBuild": "OS Build",
      "drawer.rdpHc": "RDP / HC",
      "drawer.yes": "Yes",
      "drawer.no": "No",
      "drawer.prov": "Provenance",
      "drawer.catalog": "Catalog",
      "drawer.speciesUnit": "species",
      "drawer.inputHash": "Input hash",
      "drawer.ctCommit": "Cantera commit",
      "drawer.b05Ref": "CEA2 B05 ref · SHA-256",
      "drawer.actions": "Actions",
      "drawer.restore": "Restore B05",

      // Sweep view
      "sweep.title": "Sweep",
      "sweep.axisTitle": "Sweep axis",
      "sweep.from": "From",
      "sweep.to": "To",
      "sweep.pts": "Pts",
      "sweep.trackTitle": "Track species mole fraction on right axis",
      "sweep.run": "Run",
      "sweep.cancel": "Cancel",
      "sweep.linear": "Linear",
      "sweep.log": "Log",
      "sweep.expSvgTitle": "Export pure vector SVG",
      "sweep.expPngTitle": "Export 2400×1600 PNG",
      "sweep.chartAria": "Sweep, arrow keys inspect points",
      "sweep.skipped": "{n} skipped",
      "sweep.failed": "{n} failed",
      "sweep.badgeLive": "Live · Cantera {ver} · {n} pts",
      "sweep.badgeSample": "SAMPLE · {n}",
      "sweep.colPoint": "Point",
      "sweep.colLeft": "T (K) · Left",
      "sweep.colRight": "X_{sp} (−) · Right",
      "sweep.colStatus": "Status",
      "sweep.rowLive": "Live",
      "sweep.rowSample": "SAMPLE",
      "sweep.rowSkipped": "Skipped · X ≤ 0",
      "sweep.rowFailed": "Failed",
      "sweep.axisT": "Temperature T",
      "sweep.axisP": "Pressure P",
      "sweep.axisPhi": "Equivalence Ratio Φ",
      "sweep.axisAmount": "Amount n",
      "sweep.svgTitle": "Gaseq RS · {axis} Sweep ({src} · {n} pts · {scale})",
      "sweep.svgLeftLegend": "T (K) · Left axis (solid)",
      "sweep.svgRightLegend": "X_{sp} (−) · Right axis (dashed)",
      "sweep.svgSkipped": "{n} skipped (X_{sp} ≤ 0)",

      // Species browser
      "sp.title": "Species",
      "sp.layerBadge": "Layer 0 · Read only",
      "sp.catTitle": "Switch read-only thermo catalog",
      "sp.filterPlaceholder": "Filter by raw name or 中文",
      "sp.filterAria": "Filter species",
      "sp.coeff": "Coeff",
      "sp.singleRange": "Single range {lo}–{hi} K",
      "sp.lowRange": "Low {lo}–{hi} K",
      "sp.highRange": "High {lo}–{hi} K",
      "sp.cpNote": "Horner NASA-7 · 301 pts · J/(mol·K)",
      "sp.hash": "Hash",

      // Command palette
      "pal.placeholder": "Species or command · 物种 / 命令",
      "pal.aria": "Search",
      "pal.ime": "中 / EN",
      "pal.imeComposing": "IME composing",
      "pal.footer": "↑ ↓ Navigate　 Enter Open　 Esc Close",
      "pal.layer": "Layer 0 · Read only",
      "pal.cmd.compute": "Compute (F10)",
      "pal.cmd.computeSub": "Run live Cantera solve",
      "pal.cmd.transfer": "R « P · Transfer products",
      "pal.cmd.transferSub": "gaseq_app::transfer",
      "pal.cmd.sweep": "Open Sweep view",
      "pal.cmd.sweepSub": "Live parameter sweep",
      "pal.cmd.drawer": "Toggle Diagnostics drawer",
      "pal.cmd.drawerSub": "Residuals & provenance",
      "pal.cmd.save": "Save project (.gaseq.json)",
      "pal.cmd.saveSub": "schema 1.0 atomic write",
      "pal.cmd.open": "Open project (.gaseq.json)",
      "pal.cmd.openSub": "schema 1.0 load",
      "pal.cmd.b05": "Restore B05 baseline",
      "pal.cmd.b05Sub": "CH4 + Air, 298.15 K, 1 bar HP",
      "pal.cmd.lang": "Switch language (EN ↔ 中文)",
      "pal.cmd.langSub": "Persist to gaseq.lang",

      // Modals
      "modal.cancel": "Cancel",
      "modal.apply": "Apply",
      "modal.addTitle": "Add Reactant Species",
      "modal.species": "Species",
      "modal.amountMol": "Amount (mol)",
      "modal.errPosAmount": "Amount must be > 0",
      "modal.phiTitle": "Set Equivalence Ratio (Φ)",
      "modal.phiCurrent": "Current Φ:",
      "modal.phiTarget": "Target Φ",
      "modal.phiRoles": "Reactant roles",
      "modal.phiColSpecies": "Reactant",
      "modal.phiColQ": "q",
      "modal.phiColRole": "Role",
      "modal.phiRoleFuel": "Fuel",
      "modal.phiRoleOxidizer": "Oxidizer",
      "modal.phiRoleDiluent": "Diluent",
      "modal.phiScale": "Scaling target",
      "modal.phiScaleFuel": "Scale fuels proportionally (keeps the multi-fuel ratio)",
      "modal.phiScaleOxidizer": "Keep fuels fixed, scale oxidizer and diluent",
      "modal.phiQHint": "q = oxidation equivalent per mol: q > 0 fuel, q < 0 oxidizer, q = 0 diluent.",
      "modal.phiInspectFail": "Φ analysis unavailable",
      "strip.phiPreviewTitle": "Φ ≈ {value} using suggested roles (q sign). Click to confirm or adjust the roles.",
      "preset.title": "Example mixtures",
      "preset.load": "Load preset",
      "preset.hint": "Replaces the feed, T1 and P1 (undo with Ctrl+Z).",
      "preset.choose": "Choose an example…",
      "preset.loaded": "Loaded example: {name}",
      "preset.errMissing": "The active thermo library ({lib}) has no {species}. Switch to a library that contains it (e.g. the merged C3Mech V4.2.0 library) and try again. Nothing was changed.",
      "preset.errStale": "The case or library changed while loading the example. Nothing was changed - please try again.",
      "modal.errPosPhi": "Φ must be > 0",
      "modal.pasteTitle": "Paste Two-Column Feed",
      "modal.pasteHint": "One species and mole amount per line (tab/space/comma). C2H2,acetylene supported.",
      "modal.errRow": "Invalid row: {line}",
      "modal.errUnknown": "Unknown species: {name}",
      "modal.errInvalidMol": "Invalid mol: {val}",
      "modal.errNoRows": "No rows parsed",
      "modal.farkasTitle": "Infeasible · Farkas Certificate",
      "modal.farkasHint": "Re-enable required product species or adjust reactant composition before computing.",
      "modal.mismatchTitle": "DataMismatch · Catalog Hash Rejected",
      "modal.mismatchCat": "Active catalog:",
      "modal.mismatchHint": "Switch to the matching catalog in Species tab before opening this project file.",

      // Toasts & stale reasons
      "toast.invalidNum": "Invalid numeric value",
      "toast.amountRange": "Amount must be finite and >= 0 mol",
      "toast.nothingUndo": "Nothing to undo",
      "toast.copiedTsv": "Copied {n} product rows (TSV)",
      "toast.tsvFallback": "TSV formatted (clipboard unavailable in headless context)",
      "toast.exportedCsv": "Exported CSV: {name}",
      "toast.exportedSvg": "Exported vector SVG: {name}",
      "toast.exportedPng": "Exported 2400×1600 PNG: {name}",
      "toast.invalidBounds": "Invalid sweep bounds",
      "toast.rToP": "R » P updated candidate selection (rev {rev})",
      "toast.rFromPNeedFresh": "R « P requires a fresh checked product snapshot",
      "toast.loadedCat": "Loaded {file} ({n} species · {hash}…)",
      "toast.saveFail": "Save failed: {err}",
      "toast.openFail": "Open failed: {err}",
      "toast.solveErr": "Solve error: {err}",
      "toast.sweepStartFail": "Sweep start failed: {err}",
      "toast.catSwitchFail": "Catalog switch failed: {err}",
      "toast.initFail": "Initialization failed: {err}",
      "reason.target": "Target changed",
      "reason.feed": "Feed edited",
      "reason.feedRemoved": "Feed removed",
      "reason.feedAdded": "Feed added",
      "reason.feedPasted": "Feed pasted",
      "reason.productSet": "Product set changed",
      "reason.rToP": "R » P updated",
      "reason.mode": "Mode changed",
      "reason.frozenOn": "Frozen ON",
      "reason.eq": "Equilibrium",
      "reason.t1": "T₁ edited",
      "reason.p1": "P₁ edited",
      "reason.undone": "Undone",
      "reason.phi": "Set Φ applied",
      "reason.preset": "Example mixture loaded",
      "reason.catalog": "Switched to {file}",

      // Roles
      "role.Fuel": "Fuel",
      "role.Oxidizer": "Oxidizer",
      "role.Diluent": "Diluent",
      "role.Species": "Species",
    },

    zh: {
      "update.check": "检查更新",
      "update.checking": "正在检查更新…",
      "update.available": "有可用更新",
      "update.up_to_date": "已是最新版本",
      "update.offline": "无法检查更新",
      "update.disabled": "更新检查已禁用",
      "update.current": "当前版本",
      "update.latest": "最新版本",
      "update.install": "下载并校验安装",
      "update.release": "打开 Release 页面",
      "update.portable": "打开 Release 页面下载便携版",
      "update.downloading": "正在下载并校验安装程序…",
      "update.ready": "安装程序已通过校验",
      "update.failed": "更新操作失败",
      // Chrome / header
      "nav.aria": "工作区视图",
      "nav.eq": "平衡计算",
      "nav.sweep": "参数扫描",
      "nav.species": "物种库",
      "search.placeholder": "搜索物种与命令",
      "search.short": "搜索",
      "title.openProj": "打开工程 (.gaseq.json)",
      "title.saveProj": "保存工程 (.gaseq.json · schema 1.0)",
      "title.theme": "切换主题",
      "title.lang": "切换语言 (中文 / EN)",
      "btn.langSwitch": "EN",
      "btn.details": "详情",
      "title.min": "最小化",
      "title.max": "最大化 / 还原",
      "title.close": "关闭",

      // Control strip
      "strip.modeAria": "问题类型",
      "strip.modeTitle.TP": "定温定压平衡",
      "strip.modeTitle.HP": "定压绝热燃烧",
      "strip.modeTitle.UV": "定容绝热燃烧",
      "strip.modeTitle.SP": "定熵定压（指定终压）",
      "strip.modeTitle.SV": "绝热定熵压缩/膨胀",
      "strip.modeTitle.SHOCK": "正激波与反射激波",
      "strip.modeTitle.CJ": "CJ 爆轰",
      "strip.frozen": "冻结态",
      "strip.eq": "平衡态",
      "strip.tunitAria": "温度单位",
      "strip.punitAria": "压力单位",
      "strip.statusTitle": "查看求解诊断",
      "strip.phiTitle": "当量比 ({status})",
      "strip.phiUndefined": "当量比未定义或需确认流股",
      "strip.cr": "CR",
      "strip.crTitle": "压缩比 (V₁/V₂)",

      // Status labels
      "status.running": "求解中 · Cantera {ver}",
      "status.idle": "就绪 · 空闲",
      "status.stale": "已过期",
      "status.staleReason": "已过期 · {reason}",
      "status.solved": "已求解 · Cantera {ver}",
      "status.solvedShort": "已求解 · {ver}",
      "status.live": "实时 · Cantera {ver}",
      "status.infeasible": "不可行",
      "status.dataMismatch": "目录哈希不匹配",
      "status.cancelled": "已取消",
      "status.error": "错误",
      "status.phaseEq": "平衡态",
      "status.phaseFrz": "冻结态",

      // Panes & tables
      "react.title": "反应物",
      "react.readOnly": "只读",
      "react.add": "+ 添加",
      "react.addTitle": "从当前目录添加反应物",
      "react.resetTitle": "恢复 B05",
      "react.colSpecies": "物种",
      "react.colAmount": "用量 · mol",
      "react.colFrac": "摩尔分数",
      "react.elements": "元素",
      "react.delTitle": "移除物种",
      "react.elemResidTip": "{el}：残差 {res} kmol",
      "react.elemAtomTip": "{el}：{n} mol 原子",

      "prod.title": "产物",
      "prod.traces": "痕量",
      "prod.copyTitle": "复制产物 TSV",
      "prod.colSpecies": "物种",
      "prod.colFrac": "摩尔分数",
      "prod.colPpm": "ppm · 摩尔",
      "prod.gasPhase": "气相",
      "prod.traceShown": "{n} 痕量 (< 1 ppm)",
      "prod.traceHidden": "已隐藏 {n} 痕量",
      "prod.empty": "暂无产物状态 — 按计算 (F10)",
      "prod.diag": "诊断",

      // Selected Reactant figure card
      "fig.heading": "当前选中反应物",
      "fig.molarMass": "摩尔质量",
      "fig.feedShare": "进料占比",
      "fig.speciesData": "物种数据 →",
      "fig.noStruct": "无已审结构（已隐藏示意）",
      "fig.collapse": "收起",
      "fig.expand": "展开",
      "fig.autoCollapsed": "已自动折叠（{n} 行）",

      // Middle rail
      "rail.compute": "计算",
      "rail.toP": "R » P",
      "rail.toPTitle": "将反应物候选集合复制到产物",
      "rail.toR": "R « P",
      "rail.toRReady": "将勾选的产物组成与温压精确回传至反应物 (gaseq_app::transfer)",
      "rail.toRDisabled": "请先求解有效的平衡/冻结状态（禁止过期快照）",
      "rail.setPhi": "设定 Φ",
      "rail.paste": "粘贴",
      "rail.copyAll": "复制全部",
      "prop.copy": "复制物性",
      "modal.speciesLoading": "正在加载可用物种…",
      "modal.speciesCount": "显示 {shown} / {total}",
      "modal.speciesEmpty": "没有匹配的物种",
      "modal.speciesStale": "活动库或算例已更改。请重新打开添加反应物后重试。",
      "rail.csv": "导出 CSV",
      "rail.undo": "撤销",

      // Properties table
      "prop.aria": "热力学物性",
      "prop.leftHead": "反应物 · 进料",
      "prop.colProp": "物性",
      "prop.colUnit": "单位",
      "prop.rightIdle": "产物 · 就绪",
      "prop.rightPrefix": "产物 · {mode} {phase}",
      "prop.editTitle": "编辑 {name}",
      "prop.T": "温度",
      "prop.P": "压力",
      "prop.rho": "密度",
      "prop.h": "比焓",
      "prop.u": "比内能",
      "prop.s": "比熵",
      "prop.M": "摩尔质量",
      "prop.cp": "定压比热",
      "prop.gamma_s": "等熵指数",
      "prop.a": "声速",
      "prop.cv": "定容比热",
      "prop.gamma": "比热比 cₚ/cᵥ",
      "prop.v": "比容",
      "prop.a_frz": "冻结声速",
      "prop.a_eq": "平衡声速",
      "prop.vp_vr": "体积比",
      "prop.np_nr": "摩尔比",
      "prop.dT": "温升 ΔT",

      // Diagnostics drawer
      "drawer.title": "诊断",
      "drawer.closeTitle": "关闭详情",
      "drawer.solverPath": "求解路径",
      "drawer.state": "状态",
      "drawer.backend": "后端",
      "drawer.path": "路径",
      "drawer.constraint": "约束",
      "drawer.stability": "稳定性",
      "drawer.revision": "修订",
      "drawer.elapsed": "耗时",
      "drawer.farkas": "Farkas 不可行证书",
      "drawer.farkasCols": "列检查：{pos}/{tot} 严格为正，0 负项",
      "drawer.cgTitle": "变 cₚ(T) 与常 γ₁ 对比",
      "drawer.gamma1": "γ₁（T₁ 处）",
      "drawer.t2Const": "常 γ 终温 T₂",
      "drawer.dtDiff": "ΔT（真实−常 γ）",
      "drawer.p2Const": "常 γ 终压 P₂",
      "drawer.dpRel": "ΔP 相对差",
      "drawer.elemRes": "元素残差",
      "drawer.elemEmpty": "暂无已求解元素守恒数据。",
      "drawer.tgtRes": "目标残差",
      "drawer.winMat": "窗口与材质",
      "drawer.chrome": "外观",
      "drawer.mica": "Win11 云母",
      "drawer.solid": "实色回退",
      "drawer.osBuild": "系统版本",
      "drawer.rdpHc": "远程 / 高对比",
      "drawer.yes": "是",
      "drawer.no": "否",
      "drawer.prov": "溯源信息",
      "drawer.catalog": "目录",
      "drawer.speciesUnit": "物种",
      "drawer.inputHash": "输入哈希",
      "drawer.ctCommit": "Cantera 提交",
      "drawer.b05Ref": "CEA2 B05 基准 · SHA-256",
      "drawer.actions": "操作",
      "drawer.restore": "恢复 B05",

      // Sweep view
      "sweep.title": "参数扫描",
      "sweep.axisTitle": "扫描轴",
      "sweep.from": "起点",
      "sweep.to": "终点",
      "sweep.pts": "点数",
      "sweep.trackTitle": "右轴追踪物种摩尔分数",
      "sweep.run": "运行",
      "sweep.cancel": "取消",
      "sweep.linear": "线性",
      "sweep.log": "对数",
      "sweep.expSvgTitle": "导出纯矢量 SVG",
      "sweep.expPngTitle": "导出 2400×1600 PNG",
      "sweep.chartAria": "参数扫描图，方向键移动游标",
      "sweep.skipped": "跳过 {n} 点",
      "sweep.failed": "失败 {n} 点",
      "sweep.badgeLive": "实时 · Cantera {ver} · {n} 点",
      "sweep.badgeSample": "示例 · {n}",
      "sweep.colPoint": "序号",
      "sweep.colLeft": "T (K) · 左轴",
      "sweep.colRight": "X_{sp} (−) · 右轴",
      "sweep.colStatus": "状态",
      "sweep.rowLive": "实时",
      "sweep.rowSample": "示例",
      "sweep.rowSkipped": "跳过 · X ≤ 0",
      "sweep.rowFailed": "失败",
      "sweep.axisT": "温度 T",
      "sweep.axisP": "压力 P",
      "sweep.axisPhi": "当量比 Φ",
      "sweep.axisAmount": "用量 n",
      "sweep.svgTitle": "Gaseq RS · {axis} 扫描 ({src} · {n} 点 · {scale})",
      "sweep.svgLeftLegend": "T (K) · 左轴（实线）",
      "sweep.svgRightLegend": "X_{sp} (−) · 右轴（虚线）",
      "sweep.svgSkipped": "跳过 {n} 点 (X_{sp} ≤ 0)",

      // Species browser
      "sp.title": "物种库",
      "sp.layerBadge": "第 0 层 · 只读",
      "sp.catTitle": "切换只读热力学目录",
      "sp.filterPlaceholder": "按原始名称或中文筛选",
      "sp.filterAria": "筛选物种",
      "sp.coeff": "系数",
      "sp.singleRange": "单温区 {lo}–{hi} K",
      "sp.lowRange": "低温区 {lo}–{hi} K",
      "sp.highRange": "高温区 {lo}–{hi} K",
      "sp.cpNote": "Horner NASA-7 · 301 点 · J/(mol·K)",
      "sp.hash": "哈希",

      // Command palette
      "pal.placeholder": "物种或命令 · Species / Command",
      "pal.aria": "搜索",
      "pal.ime": "中 / EN",
      "pal.imeComposing": "中文组词中",
      "pal.footer": "↑ ↓ 选择　 Enter 打开　 Esc 关闭",
      "pal.layer": "第 0 层 · 只读",
      "pal.cmd.compute": "计算 (F10)",
      "pal.cmd.computeSub": "执行实时 Cantera 求解",
      "pal.cmd.transfer": "R « P · 产物回传",
      "pal.cmd.transferSub": "gaseq_app::transfer",
      "pal.cmd.sweep": "打开参数扫描",
      "pal.cmd.sweepSub": "实时多点扫描",
      "pal.cmd.drawer": "切换诊断抽屉",
      "pal.cmd.drawerSub": "残差与溯源信息",
      "pal.cmd.save": "保存工程 (.gaseq.json)",
      "pal.cmd.saveSub": "schema 1.0 原子写入",
      "pal.cmd.open": "打开工程 (.gaseq.json)",
      "pal.cmd.openSub": "schema 1.0 读取",
      "pal.cmd.b05": "恢复 B05 基准",
      "pal.cmd.b05Sub": "CH4 + Air, 298.15 K, 1 bar HP",
      "pal.cmd.lang": "切换语言 (中文 ↔ EN)",
      "pal.cmd.langSub": "持久化至 gaseq.lang",

      // Modals
      "modal.cancel": "取消",
      "modal.apply": "应用",
      "modal.addTitle": "添加反应物物种",
      "modal.species": "物种",
      "modal.amountMol": "用量 (mol)",
      "modal.errPosAmount": "用量必须 > 0",
      "modal.phiTitle": "设定当量比 (Φ)",
      "modal.phiCurrent": "当前 Φ：",
      "modal.phiTarget": "目标 Φ",
      "modal.phiRoles": "反应物角色",
      "modal.phiColSpecies": "反应物",
      "modal.phiColQ": "q",
      "modal.phiColRole": "角色",
      "modal.phiRoleFuel": "燃料",
      "modal.phiRoleOxidizer": "氧化剂",
      "modal.phiRoleDiluent": "稀释气",
      "modal.phiScale": "缩放目标",
      "modal.phiScaleFuel": "按比例缩放燃料（保持多燃料配比）",
      "modal.phiScaleOxidizer": "保持燃料不变，缩放氧化剂与稀释气",
      "modal.phiQHint": "q 为每 mol 的氧化当量：q>0 为燃料，q<0 为氧化剂，q=0 为稀释气。",
      "modal.phiInspectFail": "无法分析 Φ",
      "strip.phiPreviewTitle": "按建议角色（q 的正负）估算 Φ ≈ {value}。点击可确认或调整角色。",
      "preset.title": "示例混合物预设",
      "preset.load": "导入示例",
      "preset.hint": "将替换进料、T1 与 P1（可用 Ctrl+Z 撤销）。",
      "preset.choose": "选择示例…",
      "preset.loaded": "已导入示例：{name}",
      "preset.errMissing": "当前热力学库（{lib}）不含 {species}。请切换到包含该物种的库（如合并的 C3Mech V4.2.0 库）后重试。未做任何更改。",
      "preset.errStale": "导入示例期间算例或库已变化，未做任何更改，请重试。",
      "modal.errPosPhi": "Φ 必须 > 0",
      "modal.pasteTitle": "粘贴双列进料",
      "modal.pasteHint": "每行一个物种与摩尔数（制表符/空格分隔），支持 C2H2,acetylene。",
      "modal.errRow": "无效行：{line}",
      "modal.errUnknown": "未知物种：{name}",
      "modal.errInvalidMol": "无效摩尔数：{val}",
      "modal.errNoRows": "未解析到有效行",
      "modal.farkasTitle": "不可行 · Farkas 证书",
      "modal.farkasHint": "请重新启用必要产物物种或调整反应物组成后再计算。",
      "modal.mismatchTitle": "数据不匹配 · 目录哈希被拒绝",
      "modal.mismatchCat": "当前活动目录：",
      "modal.mismatchHint": "请先在物种库页签切换到匹配的目录再打开该工程文件。",

      // Toasts & stale reasons
      "toast.invalidNum": "请输入有效数值",
      "toast.amountRange": "用量须为有限非负值 (mol)",
      "toast.nothingUndo": "没有可撤销的操作",
      "toast.copiedTsv": "已复制 {n} 行产物 (TSV)",
      "toast.tsvFallback": "已生成 TSV（当前无头环境剪贴板不可用）",
      "toast.exportedCsv": "已导出 CSV：{name}",
      "toast.exportedSvg": "已导出矢量 SVG：{name}",
      "toast.exportedPng": "已导出 2400×1600 PNG：{name}",
      "toast.invalidBounds": "扫描区间无效",
      "toast.rToP": "R » P 已更新候选集合（修订 {rev}）",
      "toast.rFromPNeedFresh": "R « P 需要有效的最新产物快照",
      "toast.loadedCat": "已加载 {file}（{n} 物种 · {hash}…）",
      "toast.saveFail": "保存失败：{err}",
      "toast.openFail": "打开失败：{err}",
      "toast.solveErr": "求解错误：{err}",
      "toast.sweepStartFail": "扫描启动失败：{err}",
      "toast.catSwitchFail": "切换目录失败：{err}",
      "toast.initFail": "初始化失败：{err}",
      "reason.target": "目标已更改",
      "reason.feed": "进料已编辑",
      "reason.feedRemoved": "已移除进料",
      "reason.feedAdded": "已添加进料",
      "reason.feedPasted": "已粘贴进料",
      "reason.productSet": "产物集合已更改",
      "reason.rToP": "R » P 已更新",
      "reason.mode": "模式已更改",
      "reason.frozenOn": "已开启冻结态",
      "reason.eq": "已切回平衡态",
      "reason.t1": "T₁ 已编辑",
      "reason.p1": "P₁ 已编辑",
      "reason.undone": "已撤销",
      "reason.phi": "已应用 Φ",
      "reason.preset": "已导入示例混合物",
      "reason.catalog": "已切换至 {file}",

      // Roles
      "role.Fuel": "燃料",
      "role.Oxidizer": "氧化剂",
      "role.Diluent": "稀释气",
      "role.Species": "物种",
    },
  };

  let current = "en";

  function normalize(v) {
    const s = String(v || "").trim().toLowerCase();
    return SUPPORTED.includes(s) ? s : null;
  }

  function initLang(bootLang) {
    const fromBoot = normalize(bootLang);
    let fromStore = null;
    try {
      fromStore = normalize(window.localStorage.getItem(STORAGE_KEY));
    } catch {
      fromStore = null;
    }
    current = fromBoot || fromStore || "en";
    if (fromBoot) {
      try { window.localStorage.setItem(STORAGE_KEY, current); } catch {}
    }
    document.documentElement.lang = current === "zh" ? "zh-CN" : "en";
    return current;
  }

  function getLang() {
    return current;
  }

  function setLang(next) {
    const norm = normalize(next) || (current === "en" ? "zh" : "en");
    current = norm;
    try { window.localStorage.setItem(STORAGE_KEY, current); } catch {}
    document.documentElement.lang = current === "zh" ? "zh-CN" : "en";
    return current;
  }

  function t(key, params) {
    const tbl = DICT[current] || DICT.en;
    let s = tbl[key] !== undefined ? tbl[key] : (DICT.en[key] !== undefined ? DICT.en[key] : key);
    if (params) {
      for (const [k, v] of Object.entries(params)) {
        s = s.replaceAll(`{${k}}`, String(v));
      }
    }
    return s;
  }

  function roleLabel(role) {
    return t("role." + (role || "Species"));
  }

  function localizeStatus(rawLabel, ver) {
    const s = String(rawLabel || "");
    if (!s) return t("status.idle");
    if (s.startsWith("Solved")) return t("status.solved", { ver: ver || "3.2.0" });
    if (s.startsWith("Live")) return t("status.live", { ver: ver || "3.2.0" });
    if (s === "Infeasible") return t("status.infeasible");
    if (s === "DataMismatch") return t("status.dataMismatch");
    if (s === "Cancelled") return t("status.cancelled");
    if (s === "Idle") return t("status.idle");
    if (s === "Error") return t("status.error");
    return s;
  }

  function localizeSource(rawSource) {
    const s = String(rawSource || "");
    if (current === "en") return s;
    return s
      .replace(/^Solved\b/, "已求解")
      .replace(/^Live\b/, "实时")
      .replace(/^Stale\b/, "已过期")
      .replace(/\bFrozen\b/g, "冻结态")
      .replace(/\bFrz\b/g, "冻结态")
      .replace(/\bEq\b/g, "平衡态");
  }

  function localizeAxisLabel(axis) {
    if (axis === "T") return t("sweep.axisT");
    if (axis === "P") return t("sweep.axisP");
    if (axis === "Phi") return t("sweep.axisPhi");
    return t("sweep.axisAmount");
  }

  function localizeSolverPath(p) {
    const s = String(p || "—");
    if (current === "en") return s;
    return s
      .replace("native pair independently audited", "原生求解对已独立审计")
      .replace("direct equilibrium", "直接平衡求解")
      .replace("frozen state", "冻结态计算")
      .replace("infeasible", "不可行");
  }

  function localizeStability(st) {
    const s = String(st || "—");
    if (current === "en") return s;
    return s
      .replace(/^Stable$/i, "稳定")
      .replace(/^Unstable$/i, "不稳定")
      .replace(/^Marginal$/i, "临界")
      .replace(/^Unknown$/i, "未知");
  }

  function localizeDiagLine(line) {
    const s = String(line || "");
    if (current === "en") return s;
    return s
      .replace(/^Live solve:\s*/i, "实时求解：")
      .replace(/·\s*catalog\s+/g, "· 目录 ")
      .replace(/^Stability:\s*Stable$/i, "稳定性：稳定")
      .replace(/^Stability:\s*/i, "稳定性：")
      .replace("Phase I: scaled Bland basis, exact primal reconstruction", "阶段 I：缩放 Bland 基，精确原始重构")
      .replace("native pair independently audited", "原生求解对已独立审计")
      .replace(/^check:\s*reconstructed inventory, mass,/i, "校验：已重构元素库存、质量，");
  }

  function structureText(meta) {
    if (!meta) return { name: "", kind: "" };
    if (current === "zh") {
      return { name: meta.name_zh || meta.name, kind: meta.kind_zh || meta.kind };
    }
    return { name: meta.name, kind: meta.kind };
  }

  function applyStaticDom() {
    document.querySelectorAll("[data-i18n]").forEach(el => {
      el.textContent = t(el.dataset.i18n);
    });
    document.querySelectorAll("[data-i18n-title]").forEach(el => {
      el.title = t(el.dataset.i18nTitle);
    });
    document.querySelectorAll("[data-i18n-placeholder]").forEach(el => {
      el.placeholder = t(el.dataset.i18nPlaceholder);
    });
    document.querySelectorAll("[data-i18n-aria]").forEach(el => {
      el.setAttribute("aria-label", t(el.dataset.i18nAria));
    });
  }

  return {
    STORAGE_KEY,
    SUPPORTED,
    DICT,
    initLang,
    getLang,
    setLang,
    t,
    roleLabel,
    localizeStatus,
    localizeSource,
    localizeAxisLabel,
    localizeSolverPath,
    localizeStability,
    localizeDiagLine,
    structureText,
    applyStaticDom,
  };
})();
