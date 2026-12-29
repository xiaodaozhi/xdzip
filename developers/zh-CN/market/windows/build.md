# Microsoft Store MSIX 构建与提交

[English](../../../market/windows/build.md) | 简体中文

在 GitHub 仓库的 **Settings / Secrets and variables / Actions / Variables** 设置 `XDZIP_STORE_MSIX_NAME`、`XDZIP_STORE_MSIX_PUBLISHER` 和 `XDZIP_STORE_MSIX_PUBLISHER_DISPLAY_NAME`，值取自合作伙伴中心的**产品标识**。任意值缺失时，工作流在构建前停止。

正式 Release 的 Windows 构建完成并通过包验证后，同一运行的 `store-msix` 作业复用已校验的 Windows 运行时，生成独立的 Store MSIX。下载 `windows-store-msix-<包版本>-<运行次数>` Actions 工件，其中包含未签名的 `xdzip-windows-x64.msix`、MSIX 和运行时回执以及原生交接回执。MSIX 不进入 GitHub Release 附件。Actions 工件可由有仓库读取权限的用户下载，不是私有存储。

Store 作业失败时，可在原 Release 运行中单独重试失败作业，复用同一运行的 Windows 构建工件。需要为现有已合入 `main` 的提交单独出包时，仍可手动运行 [Windows Store MSIX](../../../../.github/workflows/windows-store-msix.yml)。使用已发布版本，不为商店打包单独递增版本号。

## 自动发布

先按[素材管理](../../engineering/marketing-archive.md)准备 R2 快照。在 GitHub 创建 `microsoft-store` 环境，仅允许 `main` 分支部署。环境变量 `XDZIP_STORE_PRODUCT_ID` 取合作伙伴中心的 12 位商店 ID，`R2_BUCKET` 填私有桶名。环境密钥包括 `R2_ACCOUNT_ID`、`R2_ACCESS_KEY_ID`、`R2_SECRET_ACCESS_KEY` 和下文的三个 Partner Center 密钥。发布工作流仅使用 R2 只读密钥。

Windows 已有本机 `build/store-api.local.clixml` 时，运行 `./scripts/configure-store.ps1 -Mode ci`，输入只读 Access Key ID 和 Secret Access Key。脚本检查分支限制，使用已登录的 GitHub CLI 通过标准输入配置上述六个密钥，并设置桶名。首次配置微软时可用 PowerShell 7 执行 `Get-Credential -UserName 'TENANT_ID/CLIENT_ID' -Message 'Partner Center' | Export-Clixml -LiteralPath build/store-api.local.clixml`，替换两个 ID 后在密码框输入客户端密钥值。不要将凭据或上传地址放入工件。

正式稳定版在 Release 勾选 `publish_store` 后，公开下载验证与 Store MSIX 都成功才会授权[商店发布工作流](../../../../.github/workflows/windows-store-publish.yml)使用指定工件。默认不勾选。候选、预发布和分叉不自动提交。商店失败时复用原工件。手动操作一律选 `main`。

| 模式 | 行为 |
| --- | --- |
| `plan` | 默认只读。已发布同版时对比一览，指定出包运行还会核对 MSIX。 |
| `draft` | 新包写入和上传后回读，保留草稿。 |
| `publish` | 提交新包认证，认证通过后立即发布。 |
| `listing-only` | 对已发布的相同版本仅更新有差异的一览并提交认证。 |
| `resume` | 填写 `store_run_id` 指向之前的提交运行，复核其草稿和原计划，再继续至提交认证。 |

`release_tag` 默认最新稳定版。`release_run_id` 可指定正式 Release 或独立出包运行。工件保留 30 天，过期后按上文补包。`materials` 默认解析一次 `latest`，也接受指定摘要。明确选择 `keep-existing` 才跳过 R2 读取。续跑固定原摘要和包，不自动删除、接管或重建其他草稿。创建超时且没有所属回执时，先核实服务端草稿。API 草稿只能通过 API 修改。

CI 维护每种语言 `text/` 下的说明、简短描述、功能、关键字和版权文本，图注读取 `scenes.json` 或 `screenshot-captions.csv`，双份冲突即停止。新快照使用十种语言各八张 `promotional/` 成品，按规格中的 `publication_scenes` 固定顺序。保留已验收的历史四图快照读取能力，不允许混用四图与八图语言或将已发布八图缩减为四图。首次从四图更新为八图时新增四个位置，只上传新增及实际变化的图片。版本更新说明来自发布工作流所用主线文档中该版本的十语言变更日志。价格、可用性、品牌图、未管理字段沿用已发布数据。公开原图按十个来源市场逐张比较，只传变化的文件。草稿中对所有地区核对顺序、相对路径、图注和完整字段。只有服务端回读无差异才允许认证。

合作伙伴中心为已验收的提交返回 `CommitStarted` 后，Store CI 保存回执，将商店验收议题标记为完成并关闭。在发行议题记录提交编号和工作流运行，其他发行验收通过后即可关闭发行议题。`CommitStarted` 表示微软已受理送审，Microsoft Store 交付完成。

如需核对公开上架，在回执保留的 90 天内手动运行 [Microsoft Store verify](../../../../.github/workflows/windows-store-verify.yml)，填写 Store 发布运行 ID。工作流查询一次状态，若为 `Published`，则核对已发布包、各地区一览和十个来源市场的公开图片摘要、位置及图注。结果记录在运行日志。

## 手动处理

上传前，在 `package-msix.json` 和 `windows-msix.json` 中核对源提交、包版本和 SHA-256，并确认包版本高于商店已发布版本。将 MSIX 上传到合作伙伴中心，等待程序包验证完成，然后更新 Store 一览。

商店字段与素材见[商店材料清单](README.md)。

通过合作伙伴中心操作提交、填写一览和上传材料时，优先使用浏览器扩展插件；扩展不支持所需操作时再使用 computer use 插件。

## 一览验收与认证提交

1. 根据[语言规则和材料清单](README.md)列出本次需要更新的语言地区及其文案、图片来源。确认材料对应本次版本；已有图片仍准确时可以沿用。桌面截图栏使用各语言的八张 1920 × 1080 融合宣传图，新版优先使用已核验 R2 快照。
2. 对每个目标地区检查本次要求的说明、新增功能、产品功能、简短描述、关键字及其他字段。核对素材语言，并将八张桌面截图按 **1. 起始页 / 2. 创建压缩包 / 3. 图片预览 / 4. 工作区 / 5. 双窗格 / 6. 全文搜索 / 7. 解压预览 / 8. 完整性检查** 排列，标题与图片逐张对应。按语言族复用时，确认简体、繁体及其他语言映射正确。
3. 批量导入使用包含全部字段的 CSV。首次更改导入方式时，先选少量地区试验，核对目标变更和已有字段，再扩大范围。此前只包含图片标题行的 CSV 未写入标题，并清空了产品功能和关键字。发现数据丢失时，先恢复并复核，再提交认证。
4. 分批保存并记录已完成的地区、失败项和待处理项。确认保存成功后再转到下一批；操作超时或中断时先重新读取实际状态，再修正并续跑，避免标题和图片错位。
5. 最后一次保存或导入后，按下文对本次草稿执行回读校验。覆盖全部地区且命令返回 `0` 后才能提交认证。缺少地区、读取失败、图片数量或顺序不符、图片或标题不匹配时，停止提交。校验通过后检查程序包版本、验证状态和认证后的发布方式，再提交认证。提交后确认页面进入认证流程，后续按实际状态报告进度。

采用手动发布时，认证通过后选择 **立即发布**。微软签名并分发该包，随后可以在 Windows 上验证实际安装的商店版。

收尾时，在 GitHub 议题中记录已发布的包版本、一览核验结果及已知限制。维护者决定停止跟进商店差异时，记录该决定，并按[议题收尾规则](../../engineering/repository-hygiene.md#issue-closeout)在本轮关闭议题。

## 批量更新商店一览

[地区映射表](../../../../specs/marketing/windows-store-locales.json)按素材语言记录已观察到的 337 个地区一览。草稿导出和映射不一致时，先对照语言选择器，再更新映射。生成器同时核对 MSIX 清单中声明的语言和营销规格中的素材语言。

将整个草稿导出为 UTF-8 CSV 并保留，便于恢复。使用已验证的 MSIX 运行[一览生成器](../../../../scripts/prepare-windows-store-listings.py)。生成器保留所有字段行、默认值和它不负责更新的属性。生成完整一览时，通过 `--release-notes` 提供与该 MSIX 版本对应的更新说明，JSON 以十种素材语言为键。`--materials` 可选，用来对照素材导出的清单校验宣传图。生成计划在 `build/` 下记录变更与输入摘要。

```sh
python scripts/prepare-windows-store-listings.py prepare --baseline build/store-before.csv --package build/xdzip-windows-x64.msix --release-notes build/store-release-notes.json --output build/store-listing-update
python scripts/prepare-windows-store-listings.py verify --baseline build/store-before.csv --intended build/store-listing-update/listing.csv --actual build/store-after.csv --product-id STORE_PRODUCT_ID --submission-id DRAFT_SUBMISSION_ID
```

将生成的 `listing.csv` 导入草稿。默认更新文案和图片标题，并保留导出中的截图 URL。只更新图片标题时可加 `--images-only`，生成的 CSV 仍包含全部字段行。需要先在少量地区试验时，可用 `--only` 指定地区代码。更换图片时，先为受影响的一览上传已审核的四张宣传图并核对内容和顺序，再重新导出，生成文案和图片标题更新。每次操作使用最新导出作为基线。地区清单不符或缺少图片 URL 时，先核对再生成。生成的 CSV 和 JSON 保存在本地工作目录。

[三个地区的草稿试验](https://github.com/xiaodaozhi/xdzip/issues/440)已验证，全字段 CSV 保留了原有一览字段，修改后的图片标题也成功保存。使用 `--reuse-source-urls` 后，合作伙伴中心为 `fr-ca` 保存了四个不同的新 URL，四张图与 `fr-fr` 相同。`zh-hant-hk` 和 `zh-hans-sg` 导出的 URL 保持原样。将复用 URL 的选项限于草稿试验，并核对实际图片及其顺序。仅凭导出的 URL 无法判断页面最终显示了哪些图片。

导入时，将四张图片引用及对应标题分别填入 `DesktopScreenshot1` 至 `4`、`DesktopScreenshotCaption1` 至 `4` 的同一编号。导入后重新导出，用 `verify` 比较全部 CSV 字段，并通过 MSIX API 回读同一草稿，覆盖本次未上传的地区。CSV 中的槽位可能保持原样，而后台预览顺序已经改变。对在合作伙伴中心编辑的草稿，如果发现乱序，在对应地区拖放排序，保存后重新打开核对，再用最新导出重跑校验。[微软 MSIX 导入导出说明](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/import-and-export-store-listings)和[截图排序说明](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msix/screenshots-and-images)介绍了这些操作。

## 提交 API 与独立回读

Windows 应用商店提交 API 需要[关联到合作伙伴中心的 Microsoft Entra 应用](https://learn.microsoft.com/en-us/windows/uwp/monetize/create-and-manage-submissions-using-windows-store-services#how-to-associate-an-azure-ad-application-with-your-partner-center-account)，并为应用授予管理员（Manager）角色。若个人开发者帐户尚未关联租户，先向 [Microsoft Store 开发者支持](https://learn.microsoft.com/en-us/windows/apps/publish/partner-center/open-a-developer-account#need-help-contact-us)确认帐户是否支持这项授权，再配置租户或应用。评估 API 期间仍可使用 CSV 流程。

为 `verify` 和 `api-report` 从受保护的存储加载 `PARTNER_CENTER_TENANT_ID`、`PARTNER_CENTER_CLIENT_ID` 和 `PARTNER_CENTER_CLIENT_SECRET`。通过 API 更新时，以写入前准备的全量目标 CSV 为参照，在各地区的 `baseListing.images` 数组中按目标顺序写入四条桌面 `Screenshot` 记录。提交认证前回读同一草稿。

```sh
python scripts/prepare-windows-store-listings.py api-report --export build/store-listing-update/listing.csv --product-id STORE_PRODUCT_ID --submission-id DRAFT_SUBMISSION_ID
```

两个命令都按 API 实际返回的数组顺序核对数量、上传文件名和对应标题。素材文件名统一使用营销规格 `publication_scenes` 中八个场景的 `<场景>-1920x1080.png`；已发布的历史四图使用前四项。API 提供图片元数据。更换素材时，还须对照已审核的素材核对 PNG 内容和语言。诊断时可用 `--submission-json` 代替 `--product-id` 回放原始 MSIX GET 响应。发布验收以最后一次编辑后的实时回读为准。

报告还检查地区、文案及 API 是否返回 `runFullTrust`。首次运行先用只读计划核对来源，真实写入限已获授权的发行。已有待处理草稿时仅可续跑已核实归属的 API 提交。顶层 `msstore publish` 命令可能替换待处理草稿。[微软提交 API 指南](https://learn.microsoft.com/en-us/windows/uwp/monetize/manage-app-submissions)和 [CLI 命令](https://learn.microsoft.com/en-us/windows/apps/publish/msstore-dev-cli/commands)列出了可用操作。
