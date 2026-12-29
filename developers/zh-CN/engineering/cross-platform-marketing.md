# 单平台截图生成三平台宣传图方案

[English](../../engineering/cross-platform-marketing.md) | 简体中文

一次采集十种语言的真实应用界面，即可生成供官网等渠道使用的各平台风格宣传图。由 macOS 派生的 Windows 和 Ubuntu 成品在清单中标记为合成图。目标平台的功能、原生视觉验收和上架须分别验证。三平台采用 [150% 截图比例](marketing-screenshot-scale.md)，保持实际窗口尺寸并记录原生密度。

## 一次采集

合成入口接受[干净构建的完整 macOS 采集回执](platform-marketing.md)，其中应有完整的源码提交号。使用默认浅色外观、字号和经测量的 200% Retina 原图。主窗口应为 1024 × 622 逻辑像素，创建窗口应为 491 × 736，另带 32 逻辑像素高的 macOS 标题栏。保留完整窗口的 PNG 原图和采集回执。[Windows 原生商店采集流程](../market/windows/capture.md)仍按自己的候选版本与证据要求执行。

采集[八个场景及各自的窗口](platform-marketing.md#截取真实应用窗口)。起始页和双栏使用一个标签，全文搜索及各前方窗口背后的主窗使用两个标签，创建窗口使用受控的演示路径。运行 Mac 采集命令时传入 `--capture-scale 2 --source-revision 完整提交号`。

在 `build/` 下记录 JSON 区域图，包含 `schema_version: 1`、`capture-session.json` 的 `source_receipt_sha256` 和以十个语言 ID 为键的 `regions` 对象。每种语言的 `shortcuts` 按打开、创建顺序各列一个矩形，`path` 为创建窗口的保存路径矩形。以完整 PNG 左上角为原点，使用原图物理像素 `[x, y, 宽, 高]`，覆盖原文字及替换所需的留白。合成器会核对边界、背景和留白。

八场景回执还需在每种语言的区域图中加入 `viewers`，分别以 `03-preview` 和 `04-workspace` 为键。各项包括前方窗口 PNG 的 `source_sha256` 和 `audit`。后者沿用[查看器标题栏刷新流程](platform-marketing.md#归档的图片查看器和文本编辑器宣传素材)的 Qt 量测结构，使用对应前窗的尺寸与 `dpr: 2`，列出标题栏、字标和文件名所在的一行及可见应用按钮。合成器核对摘要和尺寸，再重排应用控件并加目标平台窗口按钮。

如需转换第 05 至 08 张的演示路径，在对应语言的 `demo_paths` 中登记路径文字区域。键取场景 ID 或其 `-back` 窗口，值为数组，每项包含 `box` 矩形和可选的相对 `suffix`，例如 `Field notes.zip`。矩形覆盖整条原路径和留白，替换文字使用目标平台的演示目录和路径分隔符。

## 标题区域参数

以下值为逻辑坐标，转换时统一乘以 1.5 并按最终边界取整；不改产品组件尺寸。

| 窗口 | 已确认的实现依据 | 转换要求 |
| --- | --- | --- |
| Windows 主窗口 | 标题高 48，右侧三个按钮各宽 46，图标 18；标签和品牌由 `ArchiveTabs.qml` 布局。 | 重建完整标题区或保留 Windows 原区，右侧依次为最小化、最大化、关闭。 |
| Ubuntu 主窗口 | 标题高 48，右侧间距 6，三个按钮各宽 36、圆形底直径 28；主窗圆角 10。 | 使用仓库的 `WindowCaptionButton.qml` 和现有浅／深色图标、颜色，重新布局设置按钮与标签。 |
| macOS 主窗口 | 标题高 48；品牌左坐标约 78.057，首个标签约 180.589。原生三按钮在左侧，中心由 `MacTitlebar.mm` 对齐到标题高度中线。 | 重建完整标题区并按原生测量放置按钮，不能仅把红黄绿覆盖在 Windows 品牌上。 |
| 创建等操作窗口 | `OperationWindow.qml` 使用原生窗口装饰，当前请求标题栏与关闭按钮，未默认请求最小化或最大化。 | 独立处理操作窗口，区分窗口边框和客户区，不给不具备的操作伪造可用按钮。 |

导出器按共享视觉参数分别重排品牌、标签及设置按钮，使用仓库已有的应用图标和尺寸绘制 Windows 与 Ubuntu 主窗按钮。创建、解压预览和完整性检查窗口使用带本地化标题的目标平台窗框。参数见 [cross-platform-frames.json](../../../specs/marketing/cross-platform-frames.json)。Ubuntu 操作窗框以浅色 Yaru 为参考，实际外观随窗口管理器主题变化。 [Yaru 主题](https://github.com/ubuntu/yaru)及 [GTK X11 窗口装饰说明](https://gnome.pages.gitlab.gnome.org/gtk/gtk3/class.Window.html)。

macOS 按钮坐标、尺寸及配色由 AppKit 和系统外观决定。可在 Mac 上编译并运行仓库的独立测量探针，测量无需读取桌面内容。

```sh
mkdir -p build/marketing-probe
clang -fobjc-arc -framework Cocoa scripts/measure-macos-marketing-titlebar.m -o build/marketing-probe/titlebar
build/marketing-probe/titlebar
```

一次 macOS 27.2.1 的本机探针中，三个按钮初始横坐标分别为 9、32、55，均为 14 × 14；操作窗口的后两个按钮不可用。该坐标以客户区为参照，操作窗口按钮位于客户区上方时纵坐标为负。探针记录 AppKit 初始按钮几何，主窗口最终纵向中心还须按 `MacTitlebar.mm` 的实际布局测量；它不证明按钮像素、系统主题或其他系统版本的外观。平台图形资源应依据项目自有控件或经核对的本机系统参考制作，记录采样平台、外观和版本；系统外观变化时重测，不把单次测量硬编码为所有 macOS 版本的原生事实。

## 导出与同步

从仓库根目录执行下列命令，沿用原生素材导出器的[图像渲染工具](platform-marketing.md#准备图片生成环境)，并使用新的输出目录。

```sh
node scripts/build-windows-store-assets.cjs --composite-from-macos build/macos-captures --composition-layout build/regions.json --output build/windows-marketing
node scripts/build-linux-store-assets.cjs --composite-from-macos build/macos-captures --composition-layout build/regions.json --output build/linux-marketing
```

八场景回执的每种语言导出八张截图和八张 1920 × 1080 宣传图。清单用 `cross-platform-composites` 标记成品，记录每个窗口的来源及区域图和模板摘要。合成时替换窗口装饰、起始页快捷键和创建窗口的保存路径。Mac 原图和回执随采集留存。使用对应的旧回执及区域图可以重新导出历史四场景。

宣传图保留对应平台和窗口类型的实际截图轮廓。渲染器按摆放尺寸的轮廓生成阴影，再把处理好的截图图层放在干净底图上。

如果预览或工作区被面包屑悬停提示遮挡，可选用同一产品版本和构建号的另一份已核对 Mac 原图。在区域图中添加 `alternate_capture`，记录备选回执的 `source_receipt_sha256` 和 `scenes` 列表，条目格式为 `{ "language": "en-US", "scene": "04-workspace" }`。两条命令均追加 `--alternate-macos DIR`。八场景的前后窗来自同一份备选回执，并使用该前窗的量测。每个窗口保留来源摘要和提交标识。

逐一检查八场景、十语言、登记区域之外的画面及输出摘要。对照各平台原生参考图核对窗框。用 `node scripts/test-platform-store-assets.cjs` 运行合成夹具回归。图片通过核对后按[素材归档](marketing-archive.md)更新归档。原流程的验收证据见 [issue #409](https://github.com/xiaodaozhi/xdzip/issues/409)。

## 从 Windows 截图导出 macOS 和 Linux 素材

使用经过校验、以 150% 显示缩放采集的 Windows 八场景导出。保留 `manifest.json`、`SHA256SUMS.txt`、十种语言的清单及各语言 `windows/` 下的窗口图层。量测各语言的快捷键和路径区域，将区域图与 Windows 原图一起保留。

区域图的 `schema_version` 为 `1`，`source_receipt_sha256` 为 Windows 导出清单的摘要，`regions` 按语言和场景组织。每个场景记录前景窗口的 `source_sha256` 和 `boxes`。矩形按像素填写 `[左, 上, 宽, 高]`。`01-welcome` 填打开和创建两个快捷键区域，`06-search` 填三个结果路径，`02-create`、`05-dual-pane`、`07-extract`、`08-check` 各填一个路径。矩形四周留出连续的底色。路径需要保留示例文件或目录名时，在 `suffixes` 中为每个矩形填写一个字符串。

```sh
node scripts/build-macos-store-assets.cjs --composite-from-windows build/windows-export --windows-regions build/windows-regions.json --output build/macos-from-windows
node scripts/build-linux-store-assets.cjs --composite-from-windows build/windows-export --windows-regions build/windows-regions.json --output build/linux-from-windows
```

每种语言导出八张截图和八张 1920 × 1080 宣传图。合成器先转换目标平台的窗口按钮、本地化操作窗口标题、起始页快捷键和示例路径，再绘制窗框与阴影。清单给每个窗口保留 Windows 构建信息和图层摘要，截图标记为合成。原生桌面验收使用对应平台实拍。
