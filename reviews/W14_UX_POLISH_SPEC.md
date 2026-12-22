# W14-A · Gaseq-RS 九项体验升级

交接给 W14-B-IMPL（gpt-6.2-sol）。本文仅定义实现与验收，未构建、运行或截图。路径相对 gaseq-rs，web/ 与 src/ 均在 apps/gaseq-desktop/ 下。以下带“新增”的接口由 B 实现。只核对了指定八文件，verify-v1.js、命令注册、原生文件对话框、高级模式与域层内部由 B 在改动前核对调用点，不假定已有扩展能力。

## 1 · 模式选择与双语提示

- index.html 将 #strip 第一个 label.sel 改为 div.sel#modeWrap，直接子节点依次为原 select#mode[hidden][tabindex=-1]（保留七项 value、HP selected、原标签）、button#modeTrigger[type=button][role=combobox][aria-haspopup=listbox][aria-controls=modeList][aria-expanded=false][data-i18n-aria=strip.modeAria] > span#modeText。沿用 .sel 自动箭头。body 末尾同级放 div#modeList[role=listbox][hidden] > div#modeOpt-{value}[role=option][aria-selected] ×7 和 div#modeTip[role=tooltip][hidden]。列表与触发器同名，选项按原顺序显示原 option 文本。
- app.js 原 #mode.onchange 是唯一模型入口。提交新值只写 .value 并派发一次冒泡 change，同值只关闭。renderAll 写 .value 后同步文本、选中态和禁用态，删除原 title 赋值。外部 .value + change、项目、撤销、语言切换都同步，渲染不派发事件。紧凑断点把 #strip #mode 宽度规则移到触发器，22px 高，右留 18px，短宽用 SHOCK/CJ。
- 焦点留在触发器。点击、Space、Enter、Alt+↓ 打开定位当前项，↑↓ 打开并移动一项，首尾停止，Home/End 跳端点。展开时 aria-activedescendant 指向高亮项，aria-selected 只表示已提交项。指针经过或键盘移动即高亮、滚入视野并更新提示。点击项或 Enter/Space 提交，Esc 取消并留焦，Tab、外点、切页关闭不提交，不抢焦。关闭清理活动引用。拦截已消费的全局快捷键，IME 合成期间忽略。
- 触发器 hover/focus 显示当前解释，列表内显示高亮项解释，显示期间对应节点 aria-describedby=modeTip。两行同时显示，当前语言在前，分别标 lang，i18n.js 两套 strip.modeTitle.{value} 使用下表。移出整个区域且失焦、Esc 或提交隐藏，提示可移入、无交互。

|value|English|中文|
|---|---|---|
|TP|Specified T & P equilibrium|定温定压平衡|
|HP|Constant-pressure adiabatic combustion|定压绝热燃烧|
|UV|Constant-volume adiabatic combustion|定容绝热燃烧|
|SP|Isentropic pressure change|定熵定压（指定终压）|
|SV|Isentropic compression or expansion|绝热定熵压缩/膨胀|
|SHOCK|Incident/reflected shock|正激波与反射激波|
|CJ|Chapman-Jouguet detonation|CJ 爆轰|

浮层共用规则：保持 #strip overflow:hidden。body 浮层 position:fixed，列表/提示 z-index 1000/1001，按 getBoundingClientRect 得到 CSS px，下方间距 4px，空间不足翻上，提示优先右侧 8px、再左侧、再上下，避开当前项。测量实际尺寸后两轴限在可视区内边距 8px，列表最大高度取可用空间与 280px 较小者，纵向滚动，提示可折行。滚动捕获、resize、缩放重算，关闭解绑。使用 var(--bg-elevated)、--text、--secondary、--border-default、--radius-control、--shadow-popover、--bg-row-hover、--bg-row-selected、--border-focus，所有颜色走 var()。浮层继承与应用相同的主题作用域。

## 2 · 添加反应物

**数据契约**　新增异步 db_species(config: Config) -> Result<Value,String>，同 db_view 注入 DesktopDb、spawn_blocking + with_db。JS 传 {config:activeConfig}，返回 {hash,items:[{key,raw_name,canonical_key,zh,source,entry_id}]}。hash 为 merged_catalog_hash，key 为 merged.entries 的实际键，每键仅取当前 winner。共用第 3 节校验，排除隔离、解析失败、凝聚相、离子及不支持元素。engine::species_zh 改 pub(crate)，按 raw_name 再 canonical_key 查询，未知为空。一次返回全量紧凑索引，不传系数，不按键调用 IPC。按已应用配置快照、库版本和 hash 缓存，切库、编辑、导入、删除、恢复时失效，丢弃旧请求。不得把尚未 Apply 的 dbConfig 当活动库。

**交互**　#addFeed 仍调用 openModal，在 dialog#edit 内 #form 放 label[for=mSp]、input#mSp[role=combobox][autocomplete=off][aria-autocomplete=list][aria-controls=mSpList][aria-expanded=false]、div#mSpCount[role=status]、div#mSpList[role=listbox] > div#mSpOpt-{i}[role=option]，保留 #mMol=0.5、#error、#apply 和 #cancel。列表在对话框内占位，最大高度 min(240px,32vh)，自身滚动。打开聚焦并列出候选，加载/无结果/错误可辨，未选择禁止提交。输入与三字段均 NFKC、trim、转小写，仅用于匹配。按精确、前缀、包含、顺序子序列四档取最佳，再按 key 码点排序。空串按 key，计数“显示 min(60,N) / N”，最多挂载 60 项，显示原名、中文名、来源及不同的键。文本转义。↑↓ 限位、aria-activedescendant、aria-selected、滚入视野，Enter 或点击选中并填回原名，保存独立 key，焦点移至数量。编辑清空选择。Esc 先收列表并阻止 dialog cancel，再按关闭。沿用 #find 的 IME 防护，不让 Enter 同时提交。

**提交事务**　沿用异步 modalApply，先校验有限正 mol，锁重复提交。已在子集按确切求解名合并 mol。缺失时调用 db_apply({config:activeConfig,requested:去重后的现有子集全部键 + 当前 feed 键 + 新 key})，再 get_catalog({catalogId:applied.catalog})。校验 merge_hash、选中 entry_id、旧物种和 feed 全部可映射，按发起时 rev、活动库和对话框实例防竞态。成功才 remember 一次，同步 catalog、speciesById、model.catalog_id、dbActive、feed、selectedFeed，保留禁用项、模式、边界和单位，markStale + renderAll，等待用户求解。失败返回 false 在 #error 提示，原状态不变。抽取 applyThermo 的准备阶段，禁止直接调用其清空禁用项、切 HP 和求解的路径。撤销/重做同时恢复库快照与映射。固定石墨专用路径仅允许原有气相集，不能转换成 gas session。

## 3 · C3Mech 默认与元素规范化

1. src/database.rs 新增 normalize_symbol，trim 后只接受非空 ASCII 字母，首字母大写、余下小写，AR/ar/Ar → Ar，HE/he → He，CL → Cl。对规范串调用 Element::try_from(symbol.as_str())，仍按域层白名单拒绝未知元素，不放宽为任意元素。数量须 finite、>0、整数，规范后重复符号报错。db_apply 与 db_species 复用同一判定，错误带物种、原符号及原因。register 发射前在临时副本规范化所选 entries.elements，确保 emit_cantera_yaml 的元素表与 composition 一致，restore 同路。保留原始记录、ID、合并哈希与 provenance，不改物种名大小写。仅当域层自身拒绝标准拼写时在 crates/gaseq-domain/src/lib.rs 的 Element 转换入口统一相同规则，测试旧拼写兼容。
2. 保留 db_apply(config:Config,requested:Vec<String>) → {catalog,names,origins,merge_hash}，新增 resolved（输入名→实际求解名）和 entry_ids（键→entry_id）。匹配先精确 merged key，再唯一精确 canonical/raw，再唯一忽略大小写匹配，歧义报错。隐式 NASA-22 基集按交集仅取兼容项，显式请求缺失或不兼容必须报错。稳定排序去重，仍经 register 的 ThermoCatalog 与 CanteraWaveGas 两道验证。5115 clean + 219 quarantine 是解析清单，搜索数量按实际合格 winner 计算，禁止全库注入求解。
3. 普通交互启动在 bootstrap、configureExample 和参数处理后，首次 renderAll/runSolve 前，以 {priority:["builtin:c3mech_v4.2.0"],single:true,quarantined:false,benchmarks:{}} 对默认 CH4/O2/N2 或实际 feed 做上述准备并提交，不写撤销栈、不多求解。#feedTag 与库页明确显示 C3Mech V4.2.0、子集数和待应用状态，不显示 session 摘要冒充库名。失败保留已加载 NASA-22 并持续显示降级原因。dbSourceOrder 先 C3，再 builtin:nasa22、builtin:nasa21、builtin:nasa23（NASA-23 + C(gr)），再外部库。refreshThermo 不再把新增来源无条件塞入 priority，单库查询只用首项（含隔离列表），合并按显式勾选和排序，保留仲裁。空选择不得触发全库合并。
4. 不改 engine::DEFAULT_CATALOG_FILE、baseModel、bootstrap 的 NASA-22 基线。boot.evidence 或非空 boot.action 跳过 C3 自动应用和用户库自动加载，保留原空 priority 合并浏览、db_conflict、显式 boot.importDb（仅内存）、boot.catalog 优先与 verifyV1(boot.action) 顺序。后端按实际启动参数判定隔离，不能靠前端隐藏来源。显式 catalog/importDb 启动也跳过普通 C3 替换。文件库按文件映射单库配置。项目打开沿用 open_project({path,activeCatalogId})、DataMismatch/read_only 和 res.active_catalog，成功按恢复的 provenance 重建 activeConfig、键及子集，不再套默认。无法无损恢复配置时只搜当前子集并说明需重新 Apply，禁止跨库补齐。持久源须在项目解析前可用。

## 4 · 物种曲线与单点检查

- database.js 保留 renderDbDetail 的 .head、候选来源、编辑、设基准、诊断和 data-metric。#detail > .db-detail-body 纵向滚动，依次为候选、图例、.db-charts 两幅 svg.db-plot（绝对值、相对 winner 的有符号差）、section#dbPoint、页脚。无记录显示空态。db_view({config,key}) 保留 sources/list/records/winner/hash，records 按 entry_id 去重并确保包含 winner 与所有启用来源对应候选。基准只认 dbState.winner 与 row.id，缺失禁止用 records[0] 代替。隔离预览标明状态，不能隐式当基准。
- 与 app.js renderSweepPlot 共用纯几何和网格函数，不共享全局 geometry 或 cursor 状态。按容器 CSS px 设置 viewBox，w 至少 420（更窄仅图内横滚）、h 至少 206，L=84、R=w−96、B=h−50、H=max(80,B−36)，横纵各 5 等分 6 刻度。横坐标 T/K 用所有有效温区并集的最小至最大值，纵坐标按有限数据加 5% 留白，常数取 ±max(0.01,|值|×0.05)，差图含零线。刻度 11px var(--mono)、tabular-nums，防重叠用科学计数法。网格 1px --border-subtle，轴字 --secondary，曲线 2px 按 dbColor 的 --accent/--product/--solved/--warning/--secondary 循环，重复色加不同虚线，基准 3px。图例用 --radius-pill、--bg-input 和同线型色样，来源名、基准标志、aria-pressed 控制显隐，仅影响绘图。ResizeObserver 按帧重绘，切页解绑，不按 DPI 乘坐标。
- 将 evaluateNasa(row,T) 改为返回 {cp,h,s,g}，沿用现有 NASA-7 Horner 公式，前三者依次 Cp/R、H/RT、S/R，g=h−s。只在有限正 T 且 Tmin≤T≤Tmax 时取值，T<Tmid 用 low，否则 high。SI 取 R=8.31446261815324 J/(mol·K)，Cp、S 乘 R，H、G 乘 RT/1000。按各 row.pressure 原参考压显示，不隐式换压，参考压不同时标注并将差值留空。差值统一为转换后本来源减基准，逐量同单位，非百分比。按来源分段采样每段至少 128 点，包含端点、分界左右极限，差图按两者分界切段且限交集，断点与无效区不连线。
- pointermove 用 SVG 逆屏幕变换求连续 T，绘图区内双图联动竖线、当前图水平线与曲线圆点，body > #dbTip[role=tooltip] 复用浮层规则、pointer-events:none，显示 T、量纲、各来源实算值及 Δ，离开隐藏，悬停不改表。点击任一图固定 T（就近 0.01 K，限制在图域），双图保留固定线。#dbPointT[type=number][step=any] 默认 298.15，Enter/change 或 [data-db-temp] 298.15/1000/2000 同步更新。非正或非有限报错，清空旧结果。#dbUnits 切 SI（默认）/Dimensionless，同步图、提示和表，保留 T 与指标。指标 Cp/H/S/G，单位依次 J/(mol·K)、kJ/mol、J/(mol·K)、kJ/mol 或 Cp/R、H/RT、S/R、G/RT。
- #dbPointTable 每候选一行，列 source、entry_id、p_ref_Pa、T_K、benchmark、Cp、H、S、G、ΔCp、ΔH、ΔS、ΔG，量名附所选单位。数值右对齐、等宽小数 6 位，过长按列统一指数格式，表外包独立横滚。超范围显示“—”和温区，基准越界只空差值。#dbPointCopy “Copy Point TSV / 复制单点 TSV”复制相同列和全部候选，缺值用空字符串，保留原始精度，无有效点禁用。切物种、单位或基准立即重算。

## 5 · Burcat 用户导入与持久化

- #dbControls 首行下新增可换行 #dbExternal，固定外链 https://respecth.elte.hu/burcat.php 由系统浏览器打开，提示用户自行下载并遵守来源条款。沿用 #dbImport 单击 pick_db_path() → String|null，再 db_import({path}) → 来源 id，通用导入按钮接受 .dat/.thr（扩展名大小写无关），取消无变更。#dbExternalStatus[role=status] 显示未导入、已加载名称/条数/短哈希、失败原因与重试。来源行 [data-db-remove] 仅对用户文件开放。自动加载表示可选，默认不启用、不抢占 C3。不得下载、内嵌、提交、打包或随项目分发外部原文、系数或衍生库。
- src/database.rs 统一目录为 (GASEQ_USER_DATA_DIR 若非空，否则 %APPDATA%\Gaseq-RS)\thermo_dbs\，无可用根时提示禁用持久化，禁止回退 cwd。弹窗过滤与 Database::import 同步。复用原 Burcat 检测并补 .thr，按 NASA-7、101325 Pa 解析，沿用隔离与诊断。拒绝空库、无可读记录和非法文件。原字节 SHA-256，全哈希去重，保留 import:<前16位>，短码冲突拒绝。manifest.json 为 {version:1,entries:[{id,label,sha256,ext,burcat}]}，ext 仅 dat/thr，label 只存原文件名。数据文件 <64位小写哈希>.<ext>，不接受清单提供路径。只读普通文件，拒绝目录逃逸、链接和重解析点。
- 串行化目录写操作，重读清单，同目录临时写入、刷盘、原子替换，数据成功再提交清单，最后更新内存。失败回滚本次新文件并报告，损坏清单不得静默覆盖。Database::load 内置库后按清单逐条校验全哈希、ID 和格式，用存储的 label/burcat 重解析，不重复持久化。缺失/损坏逐项跳过，db_view 增加 warnings、imports（含损坏项）用于重试或移除，不阻断内置库。
- 新增 db_remove(id:String) → Result<(),String>，invoke("db_remove",{id})。二次确认说明历史项目可能需重新导入。只接受清单中用户项，活动配置依赖时要求先切库，内置/编辑来源拒绝。仅移除托管副本和清单项，原始下载文件永不删除。先将副本同目录暂存，清单提交失败恢复，成功清理暂存，清理失败明确提示并重试。已缺失文件允许移除记录。同步 sources、dbSourceOrder、priority、benchmarks、索引与视图，失效依赖已移除源的撤销快照。运行期 session YAML 保持临时目录隔离，不进入发布物。

## 6 · Sweep 默认值

index.html #swStart/#swEnd 与 app.js #swAxis.onchange 的 T 分支均为 300 / 1000 K。P、Phi、其余轴、计数与用户已输入值不受重绘影响。boot.action === "sweep_b05" 仍强制 TP、非冻结、1200→2400 K、25 点、OH，保留 runLiveSweep 显式 override、证据名与导出流程。

## 7 · 第 7–9 项复制与质量分数

- #copy 保持 ID 与图标，改“Copy All / 复制全部”→ copyFullReportTsv()。#pcopy 仅调 copyTsv()，title 和 aria-label 为“Copy Products TSV / 复制产物 TSV”。#thermal 动态 .row.prop.cap 中间 .desc 内加 #copyProps “Copy Properties / 复制物性”→ copyPropsTsv()，不增加第四列，不改变 .num i 定位。每次 renderProps 重建后绑定，覆盖 renderAdvancedResults 早退分支。#exportCsv 仍仅产物。所有按钮在无成功结果、求解中、stale、错误时禁用，处理函数再次校验。
- src/engine.rs 给 ProductItemDto 增加 pub mass_fraction: f64，更新全部构造点。标准单气相从同一 tc.catalog.species 按 raw_name 建 MW 表（molecular_weight.si()），每个 final_checked 产物取 x × MW_i / final_dto.mw_kg_kmol，全程 f64，无预舍入、阈值截断或显示值回算。旧 DTO 缺字段时 JS 用 speciesById.get(raw_name).molecular_weight 和 r.final_state.mw_kg_kmol 同式，0 是有效值。多相不能套相内 X 与整体 MW，按全相 mol_i/Σmol 和 mol_i×MW_i/Σ(mol×MW) 统一基准，含固相。缺失 MW、无效分母、非有限结果明确报错，禁止填零。高级模式若当前显示 reflected，须绑定同一反射态组成、状态和总 mol，禁止混用入射态。缺少对应数据时禁用受影响导出并说明。
- buildExportRows() 首行严格为 raw_name、mole_fraction、mass_fraction、mol、ppm_molar、status、mode，后续完整 r.products（对应状态，含 trace，保持顺序），ppm_molar=X×1e6，status=r.status_label，mode=r.mode。删除 hash 列与局部变量，保留 DTO、抽屉、项目和证据中的 catalog_hash。产品 TSV、CSV、全报告末段共用同一生成器。
- 全报告三个区块，每块首行为单格英文标题，块间一个空行。① Case & Equilibrium State，表头 field/value/unit，顺序 mode、frozen、status、catalog_id、各 feed.<raw_name> (mol)、适用的目标参数（K、Pa、比例）、initial.t_k、initial.p_pa、final_state.t_k、final_state.p_pa、phi.value、elapsed_ms。② Thermodynamic Properties，表头 property/unit/reactants/products，按 initial、final_state 的 t_k、p_pa、rho_kg_m3、h_kj_kg、u_kj_kg、s_kj_kg_k、mw_kg_kmol、cp_kj_kg_k、gamma_s、cv_kj_kg_k、cp_cv、v_m3_kg、a_frz_m_s、a_eq_m_s、total_mol、volume_m3 顺序，单位按字段 SI 或 kJ，末加 vp_vr、np_nr、delta_t_k，左值分别 1、1、0，右值用结果顶层字段。copyPropsTsv() 单独输出该表含列头，不含区块标题。③ Products Composition，直接追加产品表含列头。
- 统一 String(有限数值)、小数点、不分组、不可用留空。文本字段清理制表符与换行并防电子表格公式注入，负数保持数值。沿用 invoke("format_export",{rows,format:"tsv"|"csv"}) 及原剪贴板/保存路径，全报告按块格式化再用双换行连接，避免不同列宽被拒。一次写入，成功后提示，失败显示错误。

## 8 · W14-B-IMPL 交接与验收

|文件|执行范围|
|---|---|
|web/index.html|模式触发与浮层、复制入口、T 默认值|
|web/tokens.css|只复用既有变量，无需改主题定义|
|web/app.css|触发器与浮层、对话框列表、物性头、来源条、图例、SVG、表格和紧凑断点|
|web/app.js|模式同步、启动与恢复、添加事务和撤销、共享绘图几何、复制与导出、T 轴|
|web/database.js|活动/草稿分离、索引、准备与应用、导入删除、图表和检查器|
|web/i18n.js|两语言同步新增按钮、提示、计数、状态、错误和无障碍名称|
|src/database.rs|规范化、索引、应用映射、视图、用户存储和删除|
|src/engine.rs|中文名查找可见性、ProductItemDto 和所有产物构造|
|B 按引用定位的接线文件|Tauri generate_handler! 注册 db_species/db_remove，启动参数隔离、win_dialog::open_thermo_dialog 扩展过滤、必要的项目恢复配置及高级 DTO 构造点。域层仅按 §3 条件修改|

**B 验收清单**（本稿未执行）

1. 全新目录普通启动显示 C3 单库且默认 HP 求解成功，确认 origins、session 及首解次数。AR/Ar、HE/He 同效，未知、分数、零、离子、凝聚相和隔离项拒绝。三个 NASA 库逐一切换、合并、设基准，保存重开含新增物种项目，核对哈希、禁用项、DataMismatch 与只读行为。
2. 七模式鼠标与纯键盘逐项验证，检查 #mode.value + change 只触发一次。以 Rust 合格 winner 数对照空搜索计数，列表 ≤60，实测中文 IME、别名、末尾物种、重复合并、Esc、过期请求、失败回滚、撤销重做。新增一个基集外合格物种后确认旧集合仍在且可求解。
3. 独立按 NASA-7 系数复算三个预设、Tmin/Tmid/Tmax 及越界，检查 G=H−TS（换算单位）、基准差零、基准缺失留空、点击与表及 TSV 一致。检查 dbMetrics() 的 curves、candidates、active、hash 和 overflow（空数组），保留 #detail svg 统计与原属性列对齐检测。
4. 用隔离 GASEQ_USER_DATA_DIR 与 GASEQ_SESSION_DIR 在仓库外验证两扩展名、重复、重启、损坏、只读目录、删除再启动和原件不变。用用户合法本地文件或自造非受限样本，不将数据写入测试夹具。正常 T 轴往返恢复 300–1000；复跑既有 --evidence / --action、db_conflict、sweep_b05 和 verify-v1.js 现有动作，比较原基线、项目不匹配和证据输出，不改基准或放宽阈值。
5. 对含微量物种的完整产品验证 |ΣX−1|、|ΣY−1| ≤ 1e−10，逐行核对 f64 公式及旧 DTO 回退，比较产品 TSV、CSV 和全报告末段解析后七列相同，属性单表与第二段相同，Excel/Origin 粘贴分列正常。覆盖冻结、反射、多相及不可用值。
6. 截图矩阵为 dark/light × 100%/150%/200% × 下表四场景，共 24 张，记录窗口 CSS 尺寸与缩放，检查无截断、焦点清楚、浮层不越界。截图仅由 B 生成。

|场景|同帧必须可见|
|---|---|
|模式|展开七项、SHOCK 高亮、双语提示和完整 strip|
|添加|中文或别名查询、命中计数、键盘高亮、mol|
|默认求解|C3Mech V4.2.0 活动标识、HP 成功、物性与三个复制入口|
|物种|多来源图例、绝对与差图、十字线和 #dbTip、1000 K 固定点及比较表，使用足够高窗口|

**放行边界**　根 Cargo.lock 内容与工作前相同。仓库、dist、安装包展开目录大小写不敏感匹配 burcat* 文件数均为 0，另查改名数据、缓存和资源清单，不得携带受限数据。新增/修改的组件 CSS、内联样式和 SVG 中裸颜色字面量为 0，既有 tokens.css 调色板定义保持不动。任何缺证项标待验，不宣称通过。
