# xdzip 统一素材库

文件关联图标的矢量源位于 `file-associations/`，覆盖格式注册表的全部格式和后缀。已注册的 Windows 和 macOS 文档类型分别使用对应 ICO 和 ICNS，别名可共用同一图标。生成方法与边界见[关联图标规范](../../docs/visual/file-association-icons.md)。

运行图标、原稿参考和演示照片统一维护在本目录；[素材画廊](index.html)按用途展示浅深色、固定尺寸及原稿并排对照。[完整高保真原稿](../hifi/README.md)只保存整幅设计图，不维护另一份运行资源。

| 路径 | 数量 / 规格 | 用途 |
| --- | --- | --- |
| `svg/light`、`svg/dark` | 每主题 74 类；全部 24×24 透明画布 | Qt 界面矢量源 |
| `png/light`、`png/dark` | 每主题 222 张；24/48/72 px | 同一矢量的 1×/2×/3× 透明导出；Qt QRC 使用 3× |
| `png/light/*@9x.png`、`png/dark/*@9x.png` | 每主题 14 张；216 px | 操作窗口大图标；语义清单维护在 `specs/visual/operation-assets.json` |
| `reference` | 36 张图标参考、26 张目录树 B 切片及 6 张操作组件切片 | 保留原像素与背景，供设计对照 |
| `demo` | 3 张照片；保留原始切片分辨率 | 历史设计示例；产品预览服务提供真实图像 |
| `brand` | 应用母版、平台格式及设计参考 | 系统应用图标与界面品牌 |
| `sfx` | 自解包图标的三组尺寸原稿与 16–256 px ICO | 嵌入 Windows ZIP 自解包启动器 |
| `preview` | 1 张素材联系表 | 本次生成的审核预览，不进入产品包 |
| [fonts](fonts/README.md) | Noto 派生界面字体与 OFL-1.1 | 界面字体与 Qt TTF；子集外字形使用系统回退 |
| [manifest.json](manifest.json) | 统一资产及原稿切片清单 | 用途、来源、哈希、画布、倍率、光学边界和实际 Qt 引用 |
| [validation.json（本地／CI 工件）](../../developers/qa/README.md) | 生成一致性与资产检查 | 检查结果和仍需人工 / 原生核对的范围 |

## 目录树 B 设计交付

[目录树图板](../hifi/screens/directory-tree-capsule.png)与[交互规格](../../docs/ux/directory-tree.md)集中说明 26 张 `reference/tree-*.png` 的来源、逻辑尺寸和动态绘制职责。新增分支圆点、实心信息 / 警告及分段转轮四种素材使用统一 24 单位画布；八张浅深色 SVG 与 24 张透明 PNG 已导出，尚未接入目录树消费者。文件夹与箭头复用既有图形；连接线、行状态与文字由组件绘制。

主清单的 `component_reference_coverage` 记录目录树切片和对应组件，`reference_coverage` 记录图标切片和对应矢量。保留的切片可追溯到完整原稿中的像素区域。

## 一份矢量源

Qt 的稳定资源别名保留在 `apps/desktop/ui.qrc`，实际 PNG 全部从本目录输出。缺失共享图标直接报告打包错误，不绘制第二套替代图形。Qt 引用别名写入清单和画廊；其他图标可被设计页面和未来产品组件复用。

图标画布统一为 24×24，物理 PNG 固定 24/48/72 像素；48 像素文件不能直接当作 48 个逻辑像素。PNG 不按墨迹边界重新裁剪，各控件使用统一显示槽，不再按文件类型扭曲宽高或补丁缩放。

文件家族以 `(12,12)` 为中心，PDF、TXT、CODE、Markdown 和图像文件的可见高度统一为 22 单位。天然宽度分别为 PDF 19、TXT 16.5、CODE / Markdown 20、图像 17.6 单位；目录采用 22×约18.86 的横向轮廓，从 17.5×15 等比放大约25.7%，中心和画布不变。不同轮廓不强求相同墨迹宽度。

`app-mark`、`archive` 和 `archive-grey` 分别用于应用品牌、蓝色归档和灰色归档标识；它们采用下述新品牌几何，不属于列表文档家族。操作窗口的插图使用明确的独立语义名称，折角、内侧高光、细边框和渐变在矢量源内定义。校准后的工具栏图标继续使用原几何形状。

## 品牌与平台图标

ZIP 自解包图标使用短圆的闪存盘造型，配有 USB 插头和采用 `brand/mark.svg` 轮廓的机身标记。ICO 内含 16、24、32、48、64、128 和 256 像素图层，小尺寸简化了插头和机身的材质细节。使用已有 Playwright、Pillow 和 Chromium 渲染 `python scripts/build-sfx-icon.py build/xdzip-sfx.ico`。Windows 构建从 `sfx/xdzip-sfx.ico` 生成启动器资源，创建的 `.sfx.exe` 随之携带该图标。

品牌标记采用四条交错带与开放的 U 形下部，几何统一维护在 `scripts/brand_assets.py`。`brand/mark.svg` 是独立标记，`brand/xdzip.svg` 为应用图标母版；ZIP 文档母版与其他格式统一位于 `file-associations/`。界面的 `app-mark`、`archive`、`archive-grey` 从同一几何定义生成；不在 Qt 中另外手绘。

当前标记使用更修长的 440:660 比例，缩放保留宽高比与光学高度。应用底板和文档徽章共用四角旋转对称、曲率连续的轮廓；表面光照使用完全相同的路径，取消单独描边和开口高光线。`scripts/check-brand-corners.py` 从实际 SVG 检查曲线和轮廓，`--render` 另外检查抗锯齿后的边界位移；测量记录见 [圆角复核（本地／CI 工件）](../../developers/qa/README.md)。

应用图标和界面的 `app-mark` 使用从左上亮蓝 `#3C84ED` 到右下蓝紫 `#474FD6` 的两色渐变，XD 标识为纯白。Windows、macOS 和 Linux 使用这套配色及各自的留白。Microsoft Store 与侧载 MSIX 的应用标志从同一母版的 1024 像素 PNG 生成。

应用图标导出 16 至 1024 像素透明 PNG，并提供 Windows ICO 与 macOS ICNS。各格式文档图标的矢量源和产品使用的 ICO／ICNS 位于 `file-associations/`。16、24、32 像素采用简化表现，各平台表示均纳入主素材清单。

平台导出留白于 2026-10-16 显式修订：1024 母版的取景框由 `0 0 1024 1024` 改为 `32 32 960 960`，主体高度由 84.375% 增至 90%，单侧留白由约 7.8% 降至 5%。应用底板及 ZIP 纸张、折角、徽章、文字整体等比扩大，不拉伸窄文档去填满正方形。保留透明边缘和原有阴影；不把微弱阴影尾部当成主体边界。16／24／32 像素直接从简化矢量渲染，将约 90% 的主体高度对齐到偶数像素，避免半透明边缘使小图标再缩一圈。ICO 与通用 PNG 使用这些导出，不在打包时二次加边；24 单位界面品牌、主窗口与菜单的密度保持原值。

参考 [Microsoft 图标构建规范](https://learn.microsoft.com/en-us/windows/apps/design/iconography/app-icon-construction)的多尺寸、透明背景和逐尺寸采样，以及 [Apple 应用图标指南](https://developer.apple.com/design/human-interface-guidelines/app-icons)的画布与平台呈现原则。90% 是本项目通用 PNG／ICO 的光学校准值，不是平台统一强制比例；当前未迁移 Icon Composer 的分层图标。验证以 `alpha >= 128` 的主体边界为准，允许 1.25 物理像素的抗锯齿与取整误差，并验证透明角、每项来源凭据以及全部 ICO／ICNS 表示可解码。修订前后联系表与边界量测只输出到 `build/review/icon-padding/`，原始设计参考不改写。

macOS Dock 实测反馈后的修订：ICNS 与 Qt 运行时 Dock 图标改用 `brand/macos/` 下的独立 PNG，1024 画布主体高度约 832 像素（81.2%），取景框 `-20 -20 1064 1064`。小尺寸仍直接渲染并做像素对齐。此比例按用户提供的同一 Dock 截图校准，避免比相邻图标大一圈；不将它称为 Apple 强制比例。ICNS 的所有表示均取自 macOS PNG，Windows ICO 与 Linux PNG 保留 90%。Qt 的 macOS 分支必须选择 `assets/app-icon-macos.png`，否则 `setWindowIcon` 会在运行时覆盖 bundle 图标，重新出现尺寸不一致。容器、运行时资源映射及两套主体边界同时验证，不能只解码 ICNS 后宣称 Dock 已验收。历史设计参考与界面图标几何不改写。

[品牌对照图](brand/identity-reference.png) 从当前应用与 ZIP 文档的 ICO 生成。上方展示 256 px，下面从左到右展示 64、48、32、24 px，均使用实际导出的尺寸。当前应用图标以 [应用母版](brand/xdzip.svg) 为准。

主窗口与起始页使用同一套横排字标。左侧复用界面的 XD 图标，右侧 [字样轮廓](brand/wordmark-lettering.svg) 取自 [Bruno Ace Regular](https://github.com/google/fonts/tree/main/ofl/brunoace) 的 02 微加粗稿，字面高度比初稿放大 10%。标题栏和起始页分别在 24 和 26 逻辑单位的高度下显示，随界面字号等比放大。浅深色 SVG 使用对应主题的正文色，由 `build-design-assets.py` 从共享图标和字样轮廓合成。

应用图标接入 Qt 窗口、macOS app bundle、Windows 可执行资源与 Linux 桌面启动项 / hicolor 目录；文档图标和关联行为见[平台接入说明](../../apps/desktop/packaging/README.md)。默认应用仍由用户选择。

## 参考素材覆盖

主清单的 `reference_coverage` 为 36 张图标切片记录对应语义及浅深色 SVG。归档操作和 PDF 插图使用折角纸张，添加、下载、校验和警告由小徽章标记。浏览素材画廊可查看当前矢量与透明导出。

`windows-document` 和 `document-conflict` 复用 `archive` 的纸张及原位 XD 标识。右下角标各自使用细线向下箭头和琥珀底上的深色感叹号。感叹号的竖笔和圆点之间留出空隙。显示使用统一的 24 单位画布。

补齐主题浅 / 深、已有归档、Windows / Linux 文档、取消大图、选中复选框、成功、选中 / 未选中单选框、冲突 PDF、冲突警告和进度图片十三种语义。取消大图保留方形停止符号；主题系统图标展示完整窗口结构。成功、部分成功、跳过、停止、警告、停止中及系统主题七类既有图标调整渐变、高光或结构，实际表现与仍存在的差异见 [品牌与素材复核（本地／CI 工件）](../../developers/qa/README.md)。

## 原稿与参考的关系

完整原稿位于 `design/hifi/screens`。保留的参考切片和 3 张演示照片沿用原始 PNG。原稿的坐标与 SHA-256、切片的 SHA-256 均在清单中。图标的显示尺寸以逻辑槽为准。

原稿没有可恢复的 alpha 图层，参考切片的白底、淡蓝选中背景和阴影属于原像素。它们供独立对照，不进行全局去白，也不伪称为透明运行图层。只有独立重建的 SVG 与对应透明 PNG 用于运行图标。

照片是生成设计中的示例画面。预览切片只有 351×277 原像素，不是文案中的 6000×4000 源照片；不提供虚假的高清多倍率版本。复选框、单选框、控件背景、文字、进度条与系统窗口按钮由界面 / 平台绘制，参考切片不作为整块控件贴图。

## 生成与检查

在仓库根目录执行：

```sh
python3 scripts/build-brand-assets.py
python3 scripts/build-design-assets.py
python3 scripts/build-design-assets.py --metadata-only
python3 scripts/render-design-assets.py
python3 scripts/check-design-assets.py
python3 scripts/check-asset-integration.py
# Embed the existing gallery images for offline / mobile review.
python3 scripts/render-design-assets.py --gallery-only --standalone dist/xdzip-assets.html
```

仅更新 QRC 使用映射时可单独执行 `build-design-assets.py --metadata-only`；它核对既有文件的 SHA-256，再刷新清单和画廊，不重新裁图或渲染素材。

仅更新品牌对照图时，运行 `build-brand-assets.py --identity-only`，再运行 `build-design-assets.py --metadata-only` 刷新清单和画廊。`build-brand-assets.py --check` 会将参考图像素与当前 ICO 的合成结果逐一核对。

`asset_definitions.py` 维护界面形状、参考坐标及固定光学边界，`brand_assets.py` 维护共用品牌几何与平台导出规格。构建工具依赖 Pillow；透明导出和联系表依赖 Playwright / Chromium。使用 `XDZIP_CHROMIUM` 指定浏览器，使用 `XDZIP_FONTCONFIG_FILE` 指定画廊字体配置；这套工具不进入产品运行时。`build-brand-assets.py --check` 只校验品牌母版、透明 PNG、来源凭据及 ICO / ICNS 容器，不写回文件。

`build-design-assets.py --check` 验证定义、SVG、清单和画廊同步，不改写文件。完整检查还核对原稿裁剪像素、全部画布及透明通道，并验证文件家族在浅深色和三个倍率的光学边界与中心。光学边界统一按 `alpha > 8` 测量；像素边界包含抗锯齿尾部与采样取整，采用固定 1.5 物理像素容差并按倍率收紧，中心容差另行验证，不改变矢量目标边界。[折角采样实测（本地／CI 工件）](../../developers/qa/README.md)记录 SVG 几何及 1×/2×/3× 外沿；独立原稿对照的容差保持原值。

画廊是直接展示当前运行素材的复核入口。结构 / 坐标检查不代表与原稿逐像素一致；独立视觉对照、Qt 的真实渲染和目标系统窗口验收分别记录，不能相互替代。

项目原创素材与工具采用 [Apache-2.0](LICENSE)。字体单独按 `fonts/OFL.txt` 的 OFL-1.1 交付；不包含第三方图标集合。

## 扁平任务状态圆盘

完成、部分完成、警告、跳过、停止、取消和校验通过改用纯色圆盘与白色标记；没有渐变、高光、外圈或阴影。色值与几何以 [status-icons.json](../../specs/visual/status-icons.json) 为准。浅深主题与三档透明 PNG 从同一 SVG 定义生成；画廊的原稿列保留历史外观，运行图标使用当前扁平导出。
