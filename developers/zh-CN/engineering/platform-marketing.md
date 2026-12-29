# macOS 和 Linux 宣传素材

[English](../../engineering/platform-marketing.md) | 简体中文

此流程为[十种产品语言](../../../resources/ui-languages.json)导出八个场景的截图、底图和宣传图。版式使用[已确认的宣传文案](../../../specs/marketing/eight-scene-artwork.json)，一览文案和字型沿用 [macOS 配置](../../../specs/marketing/macos-store.json)或 [Linux 配置](../../../specs/marketing/linux-store.json)。素材导出与商店提交分开执行。

如需用同一批 Mac 原图制作 Windows 或 Ubuntu 风格的宣传图，见[跨平台宣传截图方案](cross-platform-marketing.md)。

## 归档的图片查看器和文本编辑器宣传素材

[候选文案](../../../specs/marketing/entry-tools-campaign.json)覆盖十种产品语言。四张图依次展示起始页、设置密码的 ZIP、内置图片查看器和内置文本编辑器。使用可写的示例压缩包，编辑器后方保留两个压缩包标签，画面中展示查找结果、替换词和可用的保存按钮。一览文案说明适用的保存条件，以及关联应用打开的是临时副本。

将已审阅的场景图按 `<平台>/<语言>/<场景>.png` 布置，场景 ID 见下文。添加 `scenes.json`，记录 `schema_version: 1`、候选版本的完整源码提交 `source_revision` 和 `images` 数组。逐图记录相对路径 `file`、`sha256` 和 `method`，采集方式取 `native-window`、`macos-cocoa-composite` 或 `platform-composite`。导出到新的目录。

```sh
node scripts/build-entry-tools-campaign.cjs build/candidate-scenes build/entry-tools-campaign
```

导出包含 1920 × 1080 宣传图、截图、一览补充文案、图片说明、英文 Snap 一览草稿和来源清单。各渠道验证的软件包包含这两项功能后，按 [Windows 截图流程](../market/windows/capture.md)和 [Snap Store 流程](../../market/linux/snap-store.md)准备上架图片。

刷新 Windows 和 Linux 的图片查看器及文本编辑器标题栏时，传入宣传素材导出目录和两套原始查看器采集目录。采集目录按语言存放对应的 `03-preview-viewer` 或 `04-workspace-viewer` PNG 和 Qt 量测 JSON。渲染器保留量测到的应用按钮，为目标平台的窗口控件留出空间，并按原尺寸导出受影响的截图和宣传图。

```sh
node scripts/refresh-entry-viewer-marketing.cjs build/campaign-export build/viewer-captures build/editor-captures build/viewer-titlebar-refresh
node scripts/test-marketing-viewer-frame.cjs
```

## 准备图片生成环境

需要 Node.js 及与 Windows 生成器相同的固定版本 `sharp`。请为目标语言安装适合的系统字体，中文、日文和韩文需要相应地区的字形字体，并在使用前检查渲染结果。在共享本地工具链中安装一次：

```sh
npm install --prefix build/toolchain/windows-store-tools --no-save --no-package-lock sharp@0.34.5
```

在仓库根目录执行以下任一或两条命令，即可在没有截图时生成底图和插图。输出目录必须不存在。

```sh
node scripts/build-macos-store-assets.cjs --output build/macos-marketing
node scripts/build-linux-store-assets.cjs --output build/linux-marketing
```

省略 `--output` 时，结果保存到 `build/<平台>-store-assets/` 下的时间戳目录。增加 `--4k` 可额外生成 3840 × 2160 底图、插图和融合图。素材包含文案、带截图框的底图、功能插图、图标、头像、海报、方图和横幅。不提供截图时，不生成截图和融合图。

三平台统一采用 [150% 原生截图比例](marketing-screenshot-scale.md)，记录前须测量实际客户区几何。

## 截取真实应用窗口

在目标操作系统上使用实际的 xdzip 构建。记录器默认采集十种语言，可用 `--languages ja-JP fr-FR` 仅选择所需语言。逐个准备对应语言和场景，并使用不含敏感信息的演示数据。检查窗口内容正确且没有遮挡。macOS 的交互截图使用 `screencapture` 并提示选择窗口。Linux 使用 `gnome-screenshot`，缺少时先安装，在倒计时内激活目标窗口。场景准备和选窗由操作人员完成，此流程不会在其他平台运行 Windows 界面自动化。

| 场景 | 应用中需准备的内容 |
| --- | --- |
| `01-welcome` | 在打开压缩包前显示起始页。 |
| `02-create` | 添加两个演示文件，选择 ZIP 和演示保存位置。滚回顶部，显示标题、文件和保存位置。 |
| `03-preview` | 先选取显示两个标签页的压缩包浏览窗口，再选取已放大图片的查看器。 |
| `04-workspace` | 先选取显示两个标签页的压缩包浏览窗口，再选取打开了查找和替换、已有未保存修改的编辑器。 |
| `05-dual-pane` | 左侧显示演示压缩包，右侧显示本地演示文件夹。 |
| `06-search` | 跨已打开的压缩包搜索文字，显示命中高亮和右侧行列号。 |
| `07-extract` | 先选取已勾选文件的浏览窗口，再选取显示目标位置和待写入文件的解压预览。 |
| `08-check` | 先选取演示压缩包的浏览窗口，再选取显示检查结果和验证数量的完整性检查窗口。 |

先计算程序的 SHA-256，macOS 使用 `shasum -a 256 /path/to/xdzip`，Linux 使用 `sha256sum /path/to/xdzip`。替换下列平台、路径和摘要占位符：

```sh
python3 scripts/capture-platform-store-assets.py --platform macos --executable /path/to/xdzip --expected-sha256 LOWERCASE_SHA256 --capture-scale 2 --interactive --output build/macos-captures
python3 scripts/capture-platform-store-assets.py --platform linux --executable /path/to/xdzip --expected-sha256 LOWERCASE_SHA256 --capture-scale 1.5 --interactive --output build/linux-captures
```

macOS 请指定 `.app/Contents/MacOS/` 中的可执行文件。记录器读取其 `--version-json` 身份，截图前后检查摘要，并记录操作系统、架构、场景、语言、PNG 尺寸及摘要。可使用 `--source-revision` 记录与程序短提交号匹配的完整提交号。记录的身份属于所选程序，不能证明截图来自哪个窗口；操作人员必须核对截图主体和场景。

每轮使用实际量测的原生缩放比例。每种语言采八个主题窗口和四个后方窗口。双窗场景先单独截图主窗口，再单独截图前方窗口，保留各自完整的原生标题栏。每种语言共十二张原图。

导入已有截图时，主题图放在 `<语言>/<场景>.png`，后方窗口放在 `<语言>/<场景>-back.png`。在对应系统使用实际构建运行记录器，将 `--interactive` 换成 `--from-directory /path/to/images`。回执标记为操作人员提供。需要记录或导入旧四场景时使用 `--legacy-four-scenes`。

完成的平台素材请参阅[素材快照与备份](marketing-archive.md)归档到 R2。

## 导出和检查

```sh
node scripts/build-macos-store-assets.cjs --captures build/macos-captures --output build/macos-marketing-with-screenshots
node scripts/build-linux-store-assets.cjs --captures build/linux-captures --output build/linux-marketing-with-screenshots
```

如果 `02-create` 只有客户区、缺少原生标题栏，在导出命令后增加 `--create-client-only`，按目标平台样式补绘 150% 的操作窗口标题栏。清单记录此合成处理并保留来源原图；交互选窗采集默认包含标题栏。导入已有 PNG 时，若创建窗口已包含标题栏则传 `--create-window`；若缺少标题栏则传 `--create-client-only`，不允许在未声明的情况下猜测。

导出器检查每种语言的场景、窗口图层、PNG 尺寸及摘要。八场景采集每种语言生成八张展示截图和八张宣传图。双窗保持相对尺寸，分别处理圆角、边框和阴影，前后窗口的右边与下边错开。`capture-source/` 保留原始回执和 PNG。

各语言目录包含 `screenshots/`、`backgrounds/`、`promotional/`、`feature-illustrations/`、`branding/` 和 `text/`。`manifest.json` 记录各窗口的来源和摆放位置，`SHA256SUMS.txt` 覆盖包括清单在内的全部导出文件。导出不会覆盖已有目录，旧四场景回执自动使用原导出配置。单独导出旧四场景底图时加 `--legacy-four-scenes`。

合成时保留截图已有的窗口透明轮廓。对于不透明截图，按平台和窗口类型的圆角处理。把窗口缩放到摆放尺寸，依据该尺寸的透明轮廓生成阴影，再将窗口及阴影作为一个图层放到底图上。逐一核对成品的四角、直边与阴影过渡。截图不得放大，截图和导出结果仅在本地或工件中保存。

执行 `python3 scripts/test-platform-store-captures.py` 和 `node scripts/test-platform-store-assets.cjs` 可定向检查截图记录和渲染。渲染测试使用合成夹具，公开使用前仍需在目标桌面核对真实画面和各语言的窗口布局。
