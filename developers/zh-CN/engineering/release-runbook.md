# 发布操作手册

[English](../../engineering/release-runbook.md) | 简体中文

跨平台稳定发行与预发布使用[发布协议 v1](../../../docs/zh-CN/engineering/release-protocol.md)，按完整标签冻结源码，草稿汇集六类平台包、更新材料、通知、许可、SBOM 和部署／验证材料。发行不生成或附带对应源码压缩包；常规发行及验收不运行源码交付收集器，仅用户针对源码收集另行明确要求时可用于本地审查。正式发布在 Release 的单次手动运行中构建三平台工件，每个平台只构建一次。包验收、签名、公开和公开下载复核分别使用该运行的工件。创建标签前完成匹配的预检。全部核验通过后，stable 作为普通 Release 公开并标记 Latest；alpha、beta、rc 作为 Pre-release 公开。公开后下载保留的附件复验哈希。未执行的人工验收按候选实际范围说明，不以自动化测试代替其结论。

开发验收、[发行许可复核](../qa/release-review.md)与发行执行分别记录。许可结论绑定实际候选。公开发布前须解决来源、通知及适用源码与替换义务的具体缺口。

## 选择最少的发行运行

冻结源码包含 Windows x86 发行入口时，Release 使用独立 Windows 作业构建 x86。在分支上以 `candidate=true` 和 `windows_x86_probe=true` 触发 Release，可单独验证该作业。作业在任何 Qt 重建前编译全工作区 i686 Rust 测试，核对锁定的 Qt Network 和图像安全构建，并在一次性 runner 上验证包及更新夹具。x86 安装器使用独立安装目录和注册表身份，桌面与 CLI 签名清单分别为 `release-windows-x86.json` 和 `cli-release-windows-x86.json`。该作业在 Windows x64 上验证 32 位程序。Explorer 扩展和 Microsoft Store 包使用 x64 构建。

触发长时发行或发行预检工作流前，先核对目标、实际入口及默认输入，以及已有运行、源码提交、包身份、环境和验证证据。在发行 issue 记录必要检查和剩余风险。身份、环境和覆盖范围仍适用的证据必须复用；不得把可选诊断、历史建议或执行者习惯变成发行门槛。

已获授权的常规发行，完成适用的本地预检和发布说明后冻结版本，**直接触发一次正式 Release**。不得仅为增加信心、出于习惯或确认正式运行可能通过，就先运行完整的 `candidate=true` 演练、另一次三平台打包或其他等价完整构建。正式运行本身会在签名和公开前构建并验证全部必要平台。对已知风险先用能覆盖真实入口及输入的最小检查收敛。

只有用户明确要求、适用规范强制要求，或具体变更／失败产生的风险无法由必要的定向检查覆盖时，才允许另行运行候选演练。触发前须在 issue 记录具体条件、覆盖范围、较小检查不足的原因及是否计划正式发行。演练不等于发行批准，不得把它增加为默认前置条件。

当前工作流不能将另一运行的候选包直接晋升为正式发行：正式验证、签名和发布只接收本次运行的工件。选择演练**之前**必须核对这一限制。演练通过的适用证据可以复用，但不能代替实际正式包的验收，也不能省去正式运行的构建。不得先启动演练，事后才发现这一规则会导致第二次完整构建。跨运行晋升必须另行实现并验证工作流；不得为避免重复而绕过同次运行身份、包哈希、签名、许可复核或发行授权。

作业失败时保留日志和已通过工件，先定位受影响边界；冻结源码和输入仍有效且工作流支持时，优先在原运行中定向重跑失败作业。若源码、配置、环境变化、工件缺失或其他实际约束使原运行重试无效，须在 issue 说明原因，并用适当的新运行重验受影响范围。不得违反交接契约混用不同提交或运行的工件，也不得将失败或未执行的检查记为通过。

各平台的原生会话检查分别在独立作业中运行，使用本次发行构建生成的测试运行环境。会话作业失败时，等运行结束后重跑该作业即可，作业会恢复已有交接工件，无需重新编译应用。签名和候选组装门禁要求会话结果、已验证包与当前构建回执一致。如果重跑原生构建，应针对新构建重跑受影响的平台包验证和会话作业，再继续发行。

## 分阶段恢复发行

工作流和冻结源码必须同时支持第三版回执。旧标签缺少新预检和交接代码，须沿用原工作流及对应回执。

1. 冻结源码后，`licenses` 在原生构建和契约编译前核验全部文本。本地先运行 `python scripts/preflight-qt-licenses.py`，再加 `--offline` 复核。Ubuntu 缓存键由 `qt-license-v1-` 和 `scripts/qt-license-sources.json` 的哈希组成，清单已包含 Qt 版本和上游提交。文本与平台无关，各平台按 ID 下载同次工件并逐份重算 SHA-256。缓存命中但缺文件、出现多余条目或摘要错误时停止构建。保留错误，核查锁定值，确认缓存损坏后先隔离再重新预检。禁止用失败响应更新锁定哈希。
2. 瞬态 HTTP 或连接故障可按许可 ID、尝试次数和状态定位。每份最多尝试四次，依次退避 1、2、4 秒，在 90 秒重试预算内遵守更长的 Retry-After。作业上限十分钟。瞬态故障耗尽重试时定向重跑 `licenses`，404 等永久错误先查原因。
3. 各平台分别完成编译、功能测试和桌面打包后，即可并行执行本平台包验证与原生会话。对照作业创建、开始和各步骤时间。Intel runner 排队期间没有测试结论。已经开始执行时查看失败的浏览器或 Shell 组及日志。保留真实原生会话、全部用例、浏览器每组 150 秒和 Shell 每组 90 秒的期限及独立 Cocoa 检查。会话失败只重跑该平台完整会话作业。重新构建后即使字节相同，该平台也须重做两项验证。
4. 记录运行 ID、各平台构建尝试编号、工件 ID 和回执哈希。后续尝试可以复用同次运行较早成功的构建。组装和签名要求成功作业交付十二个不同 ID 的工件。启用 Windows x86 时还须收到 x86 验收工件。各平台分别核对仓库、运行、提交、版本与构建号、架构、Rust 通道、许可清单、Qt 和构建指纹、构建尝试编号及包哈希。门禁还核对会话输入归档身份，对哈希匹配的报告重新检查覆盖范围，汇总时逐个核对资产。ID 缺失、被替换或过期时从受影响的生产作业恢复。禁止以诊断工件或其他运行的工件代替。
5. 签名、发布或公开验证失败时，核对草稿和公开状态后从失败阶段恢复。保持更新签名、公开资产校验、Snap 核验和 Store 交接。禁止替换公开资产。另行授权正式运行前，可用候选重试探针演练 Windows 验证恢复。

### 恢复独立 CLI 打包

原生构建仍编译 CLI、执行完整测试，核验程序身份与工作进程哈希。桌面打包后，`cli.py stage-package` 收集程序、对应测试报告、锁定 Cargo 离线依赖图中的声明，以及 Windows 已核验的应用本地运行库。交接清单覆盖全部暂存文件。生产作业另行输出包和会话各自的回执 SHA-256，正式消费端在解包前必须与对应作业输出匹配。诊断工作流只可解包存档会话用于排查，不能签发验收回执。

对应平台的 `release_handoff.py finish-cli` 重新检查生产身份、输入清单、版本、必需程序、声明和测试报告，再生成独立归档与回执。原有安装及包验证仍然执行。归档或验证失败时可在干净检出中重跑对应 verify 作业，按原工件 ID 和回执哈希复用输入，无需重编译。工件丢失或损坏须从生产作业恢复。禁止在部分完成的打包目录上继续。

本次仅为 CLI 打包输入提供不依赖原工作区的相对路径。桌面 CMake/Ninja 构建、测试和部署仍在生产机执行。会话恢复仍要求原工作区和 SDK 路径匹配。各构建保留原工具链指纹，更换工具链须重新构建并验收。

## 可选私有依赖缓存

默认关闭。缓存仅保存经批准的原始字节，不能作为发行授权。[R2 S3 接口](https://developers.cloudflare.com/r2/api/s3/api/)支持原子条件写入。使用现有私有桶 `xdzip-assets` 和固定前缀 `ci-cache/`。相同内容跨运行共享同一对象键。商店原有路径和回执与缓存分开。只缓存已核对的依赖文件，排除签名材料和应用构建。写入前确认各上游允许该用途。

- 使用[限定存储桶的令牌](https://developers.cloudflare.com/r2/api/tokens/)。仅可信维护机或 main 上手动触发的许可证写入步骤使用存储桶的现有读写授权，脚本使用 `If-None-Match: *` 写入，冲突时读取并校验已有对象。服务端读写范围比脚本宽，只在写入步骤注入。消费端独立使用对象只读令牌。禁止将密钥写入命令行。
- 在新的 Python 3.11+ 虚拟环境中执行 `python -m pip install --only-binary=:all: --require-hashes --no-deps -r scripts/ci-r2-requirements.txt`，离线测试用 `python scripts/test-ci-r2.py`。维护机独立注入账户 ID `XDZIP_CI_R2_ACCOUNT`、写入密钥对 `XDZIP_CI_R2_SEED_KEY` 和 `XDZIP_CI_R2_SEED_SECRET`。对已批准的正常准备结果执行 `python scripts/ci_r2.py --mode seed --scope licenses` 或 `--scope native`。仅上传本地存在并通过哈希校验的文件，核查 absent-local 数量。main 上手动触发 [R2 dependency cache](../../../.github/workflows/dependency-cache.yml) 仅填充锁定的许可证，并在新的检出中使用现有只读授权验证每个命中。
- 通过仓库变量 `XDZIP_CI_R2_READ=true` 启用读取。仅在本仓库 main 触发、冻结 SHA 等于触发 SHA 的正式自动构建中，依赖读取步骤使用受保护的 `microsoft-store` 环境提供的现有只读 R2 授权。该环境只允许 main，缓存读取不创建部署。候选和强制冷路径绕过 R2。关闭读取变量即可停用；本地读取将命令中的 `seed` 改为 `read`，并注入只读凭据。
- 自动回填需要设置 `XDZIP_CI_R2_FILL=true`，并沿用仅限 main 的 `store-assets-init` 环境提供的桶写入授权。无需预先填充。main 正式构建通过上游校验后暂存依赖，由独立作业再次校验并只创建新对象。R2 服务不可用时继续出包，缓存输入不符合完整性要求则拒绝写入。支持锁定的许可文本、已经下载的 Cargo 原包和 Qt 源码。设置 `XDZIP_CI_R2_QT=true` 后也支持已核对的 Qt SDK 原包。Python wheel 和编译后的 Qt、Sparkle 依赖不走这条回填路径。编译依赖继续沿用现有 Actions 工件复用。

- 规范清单绑定来源 URL、版本、类型、大小和已审 SHA-256，内容键仅用 SHA-256。始终使用本地锁定值和类型大小上限。无凭据、可选 SDK 安装失败、清单未命中或服务不可用时由既有上游流程继续。每次请求最多三次尝试，读取共享 90 秒预算，步骤限时三分钟。内容损坏、清单引用的对象丢失或身份不符时停止，核查来源和锁定值，禁止迁就缓存更改哈希。
- native 范围覆盖 Qt 模块源码和 Cargo 标准稀疏索引缓存中的 crates.io 原包。licenses 仅补充冷缓存。Qt SDK 原包另设独立开关。解压后的 SDK 和编译产物不跨架构共用。Qt Network、ImageFormats、Sparkle 保留现有生产者和工具链校验。未锁定 wheel 哈希的通用 Python 包、apt 索引、签名输入和商店数据均排除。
- 按平台读取 JSON 中的命中字节、本地文件、未命中、服务不可用、命中率和耗时。指标不含后续上游流量。以四平台冷下载约 2.4 GB 为参考，建议预留 3–5 GB。保留策略应覆盖清单引用的哈希、当前与回滚版本和活跃运行窗口，未引用对象与中断写入的孤立对象须单独复核后再授权清理。脚本不执行删除或生命周期操作。

### Qt 6.8.2 原包试点

1. 先确认 Qt 条款、授权范围和内部留存许可。私有桶仅供有权使用这些原包的构建环境访问，不提供公开镜像。核对 `scripts/qt-sdk-archives.json` 中 22 个原始 URL 对应的 Qt 官方 `.mirrorlist` 路径、字节数和 SHA-256。受信维护机运行 `python scripts/qt_sdk.py`，将官方 Updates.xml 的两个包及全部下载记录与锁文件按 URL 比对。遇到差异、元数据缺失或新解压路径立即停用并复核，不自动更新锁文件。
2. 维护机使用 aqtinstall 3.3.0。例如 `python -m aqt install-qt linux desktop 6.8.2 linux_gcc_64 -O build/seed-qt --modules qtimageformats --keep --archive-dest build/qt-sdk-cache/linux`。其他组合使用 windows 与 win64_msvc2022_64 或 mac 与 clang_64，同步替换缓存目录末级。准备时不注入写凭据。单独在写入环境运行 `python scripts/ci_r2.py --mode seed --scope sdk-linux`，其他范围为 sdk-windows、sdk-mac。确认无缺包，分别为 8、8、6 份。两个 Mac 只存一组 Universal 原包。
3. 在上述只读条件外还须单独批准并设置变量 `XDZIP_CI_R2_QT=true`。原生读取入口加 `--with-qt`，先读 SDK，与其他原生输入共用 90 秒预算。分范围记录传输和命中。整组命中后才向后续步骤写入 `XDZIP_PINNED_QT`。缺清单或超时则整组回到原 aqt 上游流程，不混用部分命中。损坏或校验失败直接停止。关闭该变量即可撤回 SDK 接入。
4. 安装前再次核对长度和 SHA-256。仅本次 aqt 进程使用 127.0.0.1 上按白名单生成的最小索引、归档和 SHA-256，备用地址也指向同一端口。安装、路径修补和平台验收仍在各自 runner 执行。先在隔离环境用 aqtinstall 3.3.0 和缓存测试依赖运行 `python scripts/test-qt-sdk-cache.py`。正式试用前还需独立验证真实四平台安装、许可、磁盘占用、吞吐和回退。候选演练不读生产缓存。

## 触发并核验发行

创建版本标签前，用候选的锁定输入执行适用本地检查。在仓库根目录校验派生版本文件及已审阅的发布说明：

```sh
python3 scripts/sync-version.py --check
python3 scripts/check-version-commits.py --release-candidate
python3 scripts/publish-release.py --check-notes
```

上次发行后修改过 QML 时，冻结前还须执行 `scripts/desktop.py test` 中完整的 `qmllint` 入口：使用锁定的 Qt SDK、`--max-warnings 0`、已配置的 `build/desktop/qml` 导入路径及 `apps/desktop/ui/*.qml` 的全部文件。复用兼容的现有配置；离屏渲染检查不能代替此 lint 入口。

上次发行后修改过共享控件、窗口交互或相关测试时，冻结前必须在拟打标签的最终源码提交上运行受影响的完整组件套件。沿用正式 Release 的 CTest 入口、锁定 Qt SDK、测试环境和时限。Qt Quick 组件改动按发行视觉审计的配置，在默认缩放和 `QT_SCALE_FACTOR=1.25`、`2` 下分别运行完整的 `qt_task_components`，覆盖各缩放下的用例执行顺序和共享状态。受影响的交互由其他套件覆盖时也运行对应的完整套件，例如归档浏览与窗口交互涉及的 `qt_zip_browser`。

已有通过记录的提交、平台、环境及套件覆盖范围与最终候选一致时直接复用。缺少的证据在冻结前通过本地或定向 CI 补齐。在发行议题登记源码 SHA、平台、套件名称、通过日志或运行链接。后续改动影响测试输入时，在更新后的候选提交上重跑受影响套件。Lint、契约检查和单个用例结果不能作为完整组件套件通过的证据。

[发行组件检查工作流](../../../.github/workflows/release-components.yml)按候选完整 SHA 检出源码，构建受影响的测试目标，并保留所选平台的日志。例如在 Ubuntu 上运行两套测试时使用以下命令。

```sh
gh workflow run release-components.yml --ref main -f revision=FULL_CANDIDATE_SHA -f platform=ubuntu-24.04 -f browser=true
```

版本预检需要 Python 3.11+ 和完整 Git 历史。它从确立当前版本的提交开始复查至 HEAD，包含其后的测试和发布准备。回放范围内的提交须满足[版本选择与合并](repository-hygiene.md#product-version)。正式工作流从触发时的 `main` 读取检查脚本，在冻结源码前还要确认完整标签及其指向。创建草稿前拒绝覆盖已公开版本。未公开候选重试无需再次升版。

获得明确发行授权后，推送指向目标源码提交的版本标签。从 `main` 触发 [Release](../../../.github/workflows/release.yml)。将 `vX.Y.Z` 换成完整标签，预发布时保留后缀：

```sh
python3 scripts/check-version-commits.py --release-tag vX.Y.Z
gh workflow run release.yml --ref main -f tag=vX.Y.Z
```

工作流从标签取产品源码，从触发工作流的提交取已审阅说明。记录两处提交 SHA 和运行 ID。核对本次运行的草稿、原生构建和部署回执，以及发行契约检查。在最终汇总前确认六项桌面资产和三平台独立 CLI 包齐全。受保护的 `release-signing` 环境提供更新签名权限，更新签名和 macOS 的 ad-hoc 包完整性验证分别有各自用途。见[候选材料](release-candidate.md)和[签名契约](../../../docs/zh-CN/engineering/release-protocol.md#可信更新附件)。

稳定版触发前，在 `release-signing` 配置 [Snap Store 发布凭据](../market/linux/snap-store.md#准备并发布修订)。正式发布任务会将同一运行中已经核验的 amd64 Snap 发布到 `latest/stable` 和 `latest/beta`，并记录两个渠道共同的商店修订。如果 GitHub 已公开而 Snap 步骤失败，在原运行中重试失败的任务即可。重试先核对公开的 GitHub Release，再重试 Snap 上传。

公开后核对发布状态、说明、资产清单及重新下载文件的 `SHA256SUMS`。工作流的 `verify-public` 作业调用[发布脚本](../../../scripts/publish-release.py)单独下载复验。已公开版本保留原资产，需要修正内容时使用新版本。在[变更日志](../../../CHANGELOG.zh-CN.md)登记已公开版本，将待发布的变更保留在[未发布章节](../../../CHANGELOG.zh-CN.md#unreleased)，并同步更新所有语言版本。

发行包含 Microsoft Store 时，合作伙伴中心为已验收的提交返回 `CommitStarted` 即认定该渠道交付成功，并停止主动跟进。其他发行验收通过后即可关闭发行议题。公开上架以核验后的 `Published` 状态为准。[Microsoft Store 流程](../market/windows/build.md)

## 候选复核

GitHub 安装包遵循项目的分发政策。Windows 安装器未签名，macOS 安装包使用 Apple Silicon 所需的 ad-hoc 完整性签名。当前政策不包含 Developer ID、公证和付费签名账号。具体发行仍需明确授权，并核对版本、提交、包哈希、实际许可义务和安全条件。

1. 按[版本机制](../../../docs/zh-CN/engineering/versioning.md)核对功能提交中已递增的版本及派生值。创建 Release 沿用未发布的候选版本。渠道晋级或已公开版本的重新交付按[版本合并规则](repository-hygiene.md#product-version)分配新版本。确认版本范围与能力矩阵，关闭或标记未达门槛的特性。准备 `release-notes/<完整版本>.md`，记录一致的 version/build 元数据与中英文说明，按平台和提交引用真实验收；运行 `python3 scripts/publish-release.py --check-notes`，缺失说明时不能沿用旧版内容。
2. 核对本次运行提供指定提交的桌面包、独立 CLI 包、SBOM、通知、依赖许可证及验证记录。包通过原生核验后由 Linux 的 `sign` 作业生成更新签名。发行附件禁止生成或上传对应源码压缩包。
3. 记录工具链、哈希、features、目标和基准环境；验证源码可重建未签名部分。
4. 核验未正式签名的交付方式：验证 macOS ad-hoc 完整性签名，明确 Windows 安装器未签名，在发布说明中如实说明系统可能出现的安全提示和已验证的安装限制。不要求用户关闭系统安全保护，不宣称获得平台发行者信任。
5. 核对发行工作流实际执行的安装、首开、关联、升级／卸载和依赖检查；按变更选择补充桌面或干净环境检查，并记录未覆盖项。
6. 核对安全、互操作与缺陷回归结果，记录实际执行范围和已知限制。
7. 核对版本专属发布说明、已知限制、完整安装/下载体积及校验和，经发布负责人确认后上传。草稿与说明文件不一致时停止，先显式对齐已审阅输入；不会自动覆盖草稿中的人工修订。
8. 发行后确认下载工件与已验证哈希一致；发生问题撤回问题渠道并说明影响，保留诊断证据。

GitHub 桌面版从“关于”主动检查更新。符合条件的安装版下载并交接已校验的候选包。便携版和不满足安装身份或信任要求的构建手动安装。独立 CLI 与桌面附带 CLI 的更新对象各不相同。Windows 和 Linux 商店版通过各自的商店发布和更新，见 [Microsoft Store](../market/windows/build.md) 和 [Snap Store](../market/linux/snap-store.md) 流程。活动任务使安装等待时，用户可取消等待。回退前核对设置 schema 兼容性并保留可运行旧版。见[桌面更新契约](../../../docs/zh-CN/engineering/software-update.md)和[CLI 更新契约](../../../docs/zh-CN/engineering/command-line.md)。

按[桌面验证方法](../qa/private-test-manual.md)为实际候选选择相关场景。只有身份和范围仍适用时才引用已有证据。用最终包核对[部署 SBOM 与文件清单](../../../docs/zh-CN/engineering/deployment-audit.md)，定位具体组件、通知和再分发缺口。按平台要求核对安装版及便携版行为。macOS 单独验证交付 app 和 DMG 的部署与 ad-hoc 完整性，SDK 模式验证另行记录。

用户明确要求时，可在本地 Mac 生成[开发 DMG](../../../docs/zh-CN/engineering/macos-deployment.md)。只有所有者另行明确请求本地源码审查时才运行[交付收集器](../../../docs/zh-CN/engineering/source-delivery.md)。发布受影响的二进制前，按[发行许可复核](../qa/release-review.md)解决实际组件义务。项目在 Mac 上使用 ad-hoc 完整性签名，当前 GitHub 分发政策不包含 Developer ID 与公证。

## 候选演练与失败续跑

只检查 Qt Network 准备时，对待验证分支运行无签名候选探针：

```sh
gh workflow run release.yml --ref BRANCH -f candidate=true -f qt_network_probe=true
```

探针在 Windows x64 和两种原生 Mac 架构上运行，使用更新回归工作流的 Qt Network 工件查找机制，在验证后结束。`qt-network-prepare.json` 记录命中或源码构建结果。传入 `-f dependencies=cold` 可强制源码编译。

Windows x64、两种 Mac 架构和 Ubuntu x64 的候选与正式构建共用原生依赖准备入口。先生成 Qt Network、Qt ImageFormats 和 Mac 的 Sparkle SDK 工件，生产提交进入 `main` 后，在新 runner 上验证跨运行命中。

```sh
gh workflow run release.yml --ref BRANCH -f candidate=true -f native_dependencies=seed
gh workflow run release.yml --ref main -f candidate=true -f native_dependencies=hit
```

默认 `dependencies=auto` 接收依赖键完全匹配的工件，工件的原生生产作业必须成功，且生产提交须已进入 `main`。使用前校验工件摘要、原始 Qt SDK、ABI 和原生架构。Sparkle 还要验证锁定的框架回执和严格代码签名。Ubuntu 使用宿主 runner 生成的工件。缺失或拒收时从锁定源码构建，`dependencies=cold` 可直接走源码。`dependencies.json` 记录每个依赖的结果。探针验证 PNG 和 TIFF 解码像素，常规候选和正式发行仍在当次运行构建、部署并验证应用和 CLI 包。

正式发行使用 `dependencies=auto` 且标签指向本次调度的 `main` 提交时，构建会将新编译的依赖保存 30 天。后续构建只接收原生作业和对应上传步骤均成功的工件。命中已有依赖、普通候选构建和强制冷编译均不刷新工件。可选上传失败不阻断发行，可在发行前用 seed 命令补齐缺失的工件。

在 Windows x64 和原生 macOS Intel 上测量 Qt ImageFormats 复用时，运行图片模块探针：

```sh
gh workflow run release.yml --ref BRANCH -f candidate=true -f qt_image_probe=true
```

每个平台从源码构建补丁版 QtGui 和 TIFF 插件，用预览程序验证后，再在同一轮的新 runner 上恢复两个模块及其许可证。恢复要求 Qt SDK 二进制、图片模块构建输入和工具链一致。预览程序核对 PNG、TIFF 的解码像素，并确认 TIFF 插件来自选定的 SDK。通过 `image-timing.json` 比较模块准备耗时，通过工件下载步骤查看传输耗时。探针在桌面端和 CLI 打包前结束，复用仅在探针中启用。

只有满足上述条件确需演练时，才在包含工作流变更的分支或其他待核查的候选上运行专用 Release 工作流：

```sh
gh workflow run release.yml --ref BRANCH -f candidate=true
```

### 隔离四平台重试演练

等当前正式发行结束并确认启动时点。使用包含审阅提交的独立非 main 分支，不带标签，不开 PR。核对分支 SHA 和工作流触发范围。[手动触发的工作流](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow)须已存在于默认分支，再显式选择隔离 ref。仅在新分支新增工作流不够。操作者须有仓库写权限，细粒度令牌[触发](https://docs.github.com/en/rest/actions/workflows)和[定向重跑](https://docs.github.com/en/rest/actions/workflow-runs)需要 Actions 写权限，创建含工作流改动的分支还须具备写入内容和工作流的权限。禁止扩大工作流令牌权限。无法触发时先停止，另行安排不含生产凭据的私有演练仓库，使默认分支已有该工作流，另选候选分支。

获准后将以下占位符换成核实的非 main 分支、运行 ID 与失败的 Windows 作业 ID。执行重跑命令前先验收首次运行。

```sh
gh workflow run release.yml --repo xiaodaozhi/xdzip --ref BRANCH -f candidate=true -f retry_probe=true -f publish_store=false -f dependencies=auto
gh run view RUN_ID --repo xiaodaozhi/xdzip --attempt 1 --json headSha,headBranch,conclusion,jobs
gh run rerun RUN_ID --repo xiaodaozhi/xdzip --job JOB_ID
gh run view RUN_ID --repo xiaodaozhi/xdzip --attempt 2 --json headSha,headBranch,conclusion,jobs
gh api repos/xiaodaozhi/xdzip/actions/runs/RUN_ID/artifacts --paginate
```

1. 确认独立冷缓存 503 样例恢复，随后离线复核零请求。真实许可证预检仍须通过，R2 关闭。核查 Windows x64、Ubuntu x64 和两种 Mac 构建与会话、其余三个平台包验收及契约测试。只允许 Windows verify 在解包后、CLI 打包前按计划中断。另有失败时单独排查，不以其他尝试顺序冒充本次演练通过。
2. 运行停止后仅重跑该 Windows verify 作业，GitHub 会一并调度依赖它的作业。核对 Windows 继续使用同一构建工件 ID、回执和归档哈希。CLI 打包、安装测试、组装和候选回下载均须成功。将 `candidate-retry-audit-2` 与两次尝试及工件 API 对照。四平台构建与会话均应来自首次尝试，仅 Windows 验证来自第二次。逐项核对资产哈希与候选字节，检查分组覆盖和报告哈希。保留作业 ID、时间与结论，排队时长与测试时长分开计算。
3. 确认无草稿、生产签名、正式发布、Store MSIX 或交接、Snap 上传。仍保留 Mac 必需的 ad-hoc 完整性校验。候选字节不得晋升正式发行。

组装结果可从 Actions 运行的 `release-candidate` 工件下载。`candidate-download` 作业重新下载并校验每个文件。候选包不含发行更新签名，演练不会创建草稿或公开 Release。正式发行在 `main` 上使用已授权标签，并使用当次运行中核验通过的工件。

### Intel 桌面恢复演练

默认保持 `intel_checkpoint=false`。单独启用后，预检通过才会启动只读 Intel 编译作业。只有成功作业才能交付检查点，按尝试编号命名，保留七天，按不可变 ID 下载。消费作业重新准备依赖，核对源码、引用、标签、模式、版本、工作区和 SDK 绝对路径、工具链、归档及 CTest 计划。不得改写 CMake 路径、替换诊断包或跨运行恢复。遇到不符、过期或生产者冲突须重新干净构建。

获准后分两次独立演练。先做上述 Windows CLI 演练，再对同一隔离提交单独执行桌面演练。

```sh
gh workflow run release.yml --repo xiaodaozhi/xdzip --ref BRANCH -f candidate=true -f intel_checkpoint=true -f retry_probe=false -f publish_store=false -f dependencies=auto
```

1. 首次应通过 Intel 编译，在 native (macos-15-intel) 恢复检查点后主动停止。其余平台均应通过。核查源码、Intel 的 release-build-evidence 恢复记录，不签名、不发布、不读生产缓存、不提交商店。
2. 两轮演练各自在补跑前后使用上方 run view 命令及 `gh api --paginate --slurp repos/xiaodaozhi/xdzip/actions/runs/RUN_ID/artifacts > artifacts-ATTEMPT.json` 留档。记录运行号、原始 SHA、引用、作业 ID、生产尝试和各类工件（含诊断）的 ID、名称、digest、size_in_bytes、created_at、expires_at、expired。成功输入必须未过期且未变化。内层归档 SHA-256 与 Actions 外层 ZIP 摘要分别核对。
3. 使用上方补跑命令仅指定失败的 Intel native 作业。原编译作业、其他成功平台作业及工件保持不变。逐项比对两次 intel-restore.json 的 CTest 计划和摘要。要求第一次生产、第二次消费、检查点 ID 和摘要一致、计时含 desktop-restore 且无桌面编译命令。全部组件测试、浏览器 900 秒截止、真实原生会话、打包、验证与候选组装均须通过。额外尝试不能作为本次演练通过的证据。超时仍失败。分片退出时间以等待进程返回时的观测为准，缺失记录视为未知。
4. 不迁移 Ninja 构建树。依赖准备与 Rust 工作区测试编译仍可能重复。实际演练通过并复核额外 Intel 机时成本前，不在正式发行启用。回滚时在新运行关闭此输入，原运行保持原工作流。
