# xdzip 仓库工作约定

开始前阅读 README.md、docs/README.md 和当前任务涉及的规范。当前基线为 Qt Quick + 薄 C++ + Rust；高保真原稿统一位于 design/hifi；视觉规范位于 docs/visual，机器可读参数位于 specs/visual。框架选型变更须通过架构决策流程。

界面创作与修正必须先读 docs/visual/design-standard.md、docs/visual/design-workflow.md；密度与单位以 specs/visual/layout-scale.json 为准。主窗口和菜单必须同时测量比例，不得把 DPR、浏览器缩放或截图物理像素写入组件逻辑尺寸。

产品能力与边界以 README 及 docs/engineering 的实现契约为准。产品、使用、技术与贡献说明放在 docs/，可重复使用的团队流程放在 developers/。任务进度、实际验收和阶段结论记录在 GitHub issue，生成证据保存在本地或 CI 工件。桌面人工验收按需执行并单独登记，阶段状态以实际验收证据为准。当前开发包保持实验性，工作包完成不自动批准正式发行。

维护者要求同步解压后端补丁、跟进格式修复或复核解压依赖公告时，按[归档后端上游修复与公告复核](developers/zh-CN/engineering/archive-backend-maintenance.md)执行。默认覆盖格式注册表的全部内置格式和包装入口，以及各自的共享算法、宿主边界和实际交付依赖。请求举例中的格式不缩小复核范围。

- 保持领域和格式逻辑独立于 Qt；QML 只表达界面状态和用户意图。
- 不导入旧实验工作区代码、第三方截图、凭据、用户归档或大型构建产物。
- 所有层级的 dist/ 及其内容均不提交到 Git；build/、target/ 也只存放本地或 CI 生成产物。
- 本地 CLDR／ICU Docker 重建统一使用 `python scripts/rebuild-icu-cldr.py --delivery <目录>`。每轮使用独立的匿名 `/work` 卷，随容器退出自动回收。具名卷 `xdzip-icu-cldr-maven-downloads` 只保留 Maven 下载缓存。日志、校验记录和交付产物写入每轮输出目录，默认位于 `build/icu-cldr-rebuild/`。
- 本地依赖统一放在 `build/toolchain/`：Qt 6.8.2 SDK 与 `qmllint` 位于 `build/toolchain/Qt/6.8.2/<平台子目录>`，共享 Python／`aqtinstall` 环境位于 `build/toolchain/desktop-tools`，Qt 下载暂存位于 `build/toolchain/qt-install-tool`。使用 `scripts/desktop.py` 的默认参数，不为不同开发管线另建 `.cache/Qt` 或其他工具链副本；CI 可显式传入 runner 临时目录。
- macOS 保留 Apple Silicon 原生编译、测试与启动验证；经用户明确要求，可在本地部署 Qt 并生成开发 DMG，允许必需的 ad-hoc 完整性签名，不冒充 Developer ID 或公证。普通 CI 不部署、签名、压缩或上传 Apple Silicon 应用包，仅保留日志与 JSON 验证记录。专用 Release 的例外见下文。
- 修改领域、桥接、格式、文件写入或任务语义时，同时更新规范和对应验收条目。
- 不假装测试、签名或平台验证已经通过；记录实际证据和限制。
- 验收按 `developers/qa/README.md` 确定本次必要的检查和通过条件，只执行用户明确要求、适用规范强制要求及验证本次风险所必需的检查。复用仍适用的构建、工件和验证证据，重验影响结果的部分；失败优先重试受影响项。执行者自行追加的录像、平台或重复轮次不得自动变成交付门槛；历史评论中的建议不等于用户或规范新增要求。真实必需条件不得擅自降低，满足条件并记录限制后继续收尾。
- 对于不改变业务逻辑、数据写入或任务语义的小型界面改动，用户明确采用截图确认时，提供受影响界面的截图，收到用户确认即按本次约定记为验收通过，不再附加繁琐验收流程。复用仍适用的构建与验证证据，仅保留与变更风险相称的最小必要检查，不自行追加完整平台矩阵、录像或重复轮次；截图确认不扩大为未执行平台、人工操作或发行许可的通过结论。
- 小型改动禁止因新建工作树、缺少现成构建或习惯使用默认构建入口，自动扩大为首次完整构建。先核对并复用适用的现有构建与证据，优先增量构建受影响目标并执行必要的定向检查；确有用户明确要求、规范强制要求或受影响风险无法以定向检查覆盖时，才执行相应完整构建，并说明原因。
- 高成本管线前先用最小检查收敛受影响依赖、平台兼容及打包交接风险，覆盖真实入口与默认参数；候选准备完成后再冻结发行，不用完整发行逐错调试。
- 源码修复须核对共享边界、相关调用点及交接链路，以能揭示原缺陷的最小回归确认，再重跑受影响项。
- 执行命令先核对实际入口；使用工件前须等待生成或下载成功，并核对身份与完整性。
- 长时原生 CI 默认至少间隔五分钟查询，按预计耗时等待；只汇报状态变化、结论或阻塞，按需读取日志片段。
- 所有 unsafe/FFI/文件提交解释前提和失败行为；避免重复代码的注释。
- 每个包含应用缺陷修复、功能改进或新增功能的提交必须同时递增 `VERSION.json` 的产品版本与 `build`，一并提交派生的 `Cargo.toml` 和 `Cargo.lock`。纯文档、测试、发布流程等无功能变化的提交不升版。提交前按[版本选择与合并](developers/zh-CN/engineering/repository-hygiene.md#product-version)执行，合并时核对双方版本，即使 Git 未报告冲突也要检查。推送前运行 `python scripts/check-version-commits.py origin/main`。创建 Release 或重试未公开候选时不再升版。渠道晋级与已公开版本重新交付须声明并验证 `Version-Reason`。
- 提交及推送前在本地完成与变更匹配的构建或验证；文档改动检查链接和生成输出，产品改动按 CI 策略执行相关检查。源码发生影响结果的变化后重新验证，不要求安装 Git 钩子。
- 按已授权的完整任务或里程碑连续推进。源码、测试、文档或配置修改完成且必要检查通过后，默认必须完成提交、推送、合入并推送 `main`、核对远端 `main` 包含最终改动，以及本周期收尾，之后才能报告交付完成或将本工作包 issue 标记为完成。分支推送、创建 PR、测试和 CI 通过只是检查点；提交、推送、合并及清理均属默认授权范围，不为这些步骤重复征求确认或要求用户输入“继续”。用户明确限定为本地修改、分支／PR 交付、暂不合并，或必要验收等条件确需用户／外部处理时，在对应边界暂停。保留可恢复的成果，在 issue 和回复中记录当前提交、已完成步骤、具体阻塞或用户指定边界及剩余步骤，按下文处理 issue 状态。
- 研发管线合并并清理分支、PR 和相关 worktree 后，必须清理本周期在 `build/` 下创建的临时目录和文件，再结束任务。先确认没有活动 worktree 或仍需保留的构建回执，使用 `scripts/cleanup-build.py` 预览并按需执行清理；禁止递归删除整个 `build/`。忘记收尾时，用该命令的 `--stale-days` 手动兜底清理过期临时目录。
- 不在日志、提交或 issue 中输出凭据及完整用户路径。保留工作区已有改动。
- 默认中文设计说明，公共 API 标识使用英文；对外英文文档应与中文版本一致。
- `docs/` 下所有文档都面向读者编写，围绕用户要了解或完成的事情说明功能、限制和必要的技术细节；不要将内部工作交接、目录存储规则或阶段记录当作读者说明。工作包、阶段编号等内部术语首次出现时说明含义，非必要时改用具体功能名称。中文文档使用中文说明，技术标识、命令和须保留的原文除外。
- 根 README、变更日志和 `docs/` 按 `resources/ui-languages.json` 维护对应译文。 正式稳定版构建触发前，发行维护者须将该版本的变更同步到所有语言的 `CHANGELOG` 中，各文件使用唯一的 `## X.Y.Z` 标题。正式发行预检和 Microsoft Store 使用同一校验器。`developers/` 和根目录其余双语说明使用默认美式英语和简体中文。标题下的语言导航将当前语言显示为文字，其余语言链接到同一主题。增删或移动文档时同步更新译文、目录、正文链接和章节锚点。README 和 `docs/` 中的维护者链接从简体中文页进入 `developers/zh-CN/`，从其他语言页进入默认英文的 `developers/`。
- 文本信息使用逗号、句号或换行分隔，不使用中点。测试截图、量测数据和验证报告只生成到 build/ 或 dist/，不提交到 Git；设计原稿、素材、规格和测试代码继续纳入版本管理。
- 操作窗口使用共享 OperationButton、OperationFooter、OperationFooterButton、OperationFrame、OperationSelect 和 OperationSegmentedGroup；禁止在窗口中覆盖 footer 按钮的圆角、字号、颜色、描边和密度。
- 新增或修改弹窗时，先查看同类现有窗口及其实际渲染，按标题、正文、说明、字段、列表、正文按钮、底栏和底栏按钮分别复用规格。缺少角色时，先在 specs/visual/layout-scale.json 定义并生成 Theme，再实现和验证。禁止以底栏推算正文尺寸，禁止窗口自行覆盖底栏高度、内距、间距或按钮尺寸。按 developers/zh-CN/qa/README.md 分项量测。

新增或修改任何 QML 窗口（含内联 Window）必须先登记 specs/visual/window-registry.json，明确尺寸依据、例外理由与高保真入口；退出、重启等确认窗口必须复用 OperationConfirmationWindow。提交前运行窗口契约、共享控件和双语多字号布局检查；功能检查通过不能代替视觉验收，禁止将未执行的原生视觉检查记为通过。

自定义单选控件统一使用 IntentRadioButton，将鼠标、键盘和原生辅助功能 press/toggle 路由到同一选择模型；不得仅翻转 checked。回归必须执行 QAccessibleActionInterface 并核对实际行为和互斥状态。

允许按短周期开发需要创建、合并和删除临时分支，可按需使用 PR，合并须遵守仓库保护规则。共享 `main` 禁止强制推送；只有所有者明确授权的历史整理，才可在备份、完整性核验和精确 force-with-lease 保护下例外处理，见 developers/engineering/repository-hygiene.md。遇到远端新提交先同步并复验受影响项；能本地解决的冲突应先整合、验证后继续，确需外部决策时才记录为阻塞。

有明确交付范围的修复、验证和里程碑使用 GitHub issue 跟踪。**同一问题只建一个 issue，禁止重复建单。** 新建前查找开放和已关闭的 issue，后续反馈、方案迭代、补充修正及验证沿用原议题。原议题已关闭且同一问题仍需处理时，重开原议题。只有可独立验收的新问题才另建。具体规则见[同一问题只建一个 issue](developers/zh-CN/engineering/repository-hygiene.md#one-issue-per-problem)。

在 issue 记录范围、验收条件、实际进展、剩余项和最终提交。禁止把任何 issue 悬置在开放状态。仍在推进或已有明确后续安排的事项可保持开放，须记录负责人、下一步和外部阻塞的恢复条件。交付完成或维护者决定停止跟进时，当轮记录结论、已知限制及关闭原因并关闭。具体规则见[议题收尾](developers/zh-CN/engineering/repository-hygiene.md#issue-closeout)。安全利用细节、用户文件及完整私人路径保留在本地或私密交接，不上传公开 issue。工作包与发行许可复核分开管理，不把独立的新缺陷累加为已完成工作包的待办。

开始或恢复工作时，先核对 issue 最新进展、相关分支／PR、远端和现有代码，复用已有成果，明确剩余范围；新建或拆分交付入口前确认必要性并核对成果完整迁移。同一工作包明确一个主要交付入口和执行者，跨设备按修复、验证等职责分工，在 issue 记录必要交接；发现重复开工时停止重复部分并协调合并成果。具体交接见 `developers/engineering/repository-hygiene.md`。

复选控件统一使用 IntentCheckBox（SelectionCheck、OperationCheck 基于此），辅助功能 press/toggle 必须调用原生 click，使 nextCheckState、toggled 和 clicked 与鼠标一致；须提供可读名称，并核对实际选择模型与设置草稿。

专用 Release 工作流经用户明确授权，可在 Apple Silicon runner 原生部署 Qt、作必要的 ad-hoc 完整性签名、打包并上传 app.zip 和 DMG。普通 CI 仍仅保留日志与 JSON，不部署或上传 Mac 应用包。发布顺序与不可变资产要求以 docs/engineering/release-protocol.md 为准。

发行流程不得生成或上传对应源码压缩包；不要为了常规发行验收自行运行源码交付收集器，即使输出仅在本地也不例外。仅在用户针对源码收集另行明确要求时才运行该收集器，仍不得违反用户规定的上传限制。GitHub 自动提供的标签源码快照与项目上传的发行附件分开说明，不得声称前者由发行流水线生成或上传。许可复核应针对实际组件与具体义务，机器报告的通用待复核标记不是已确认的缺陷。
