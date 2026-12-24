# WIM、MSI 和安装程序格式的资料与许可

[English](../../engineering/wim-msi-installer-format-sources.md) | 简体中文 | [繁體中文](../../zh-TW/engineering/wim-msi-installer-format-sources.md) | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

本文介绍 WIM、MSI 和安装程序格式的技术资料、许可限制及支持这些格式所需的条件。参考资料保留在 `build/toolchain/references` 或链接到公开规范，不作为产品依赖。

## WIM

- 参考实现：`ebiggers/wimlib`，提交 `cd5e231c348c255ae5088873b5a66ee0eb96fa07`。
- 仓库对项目提供 GPLv3+，对库部分提供有条件的 LGPL-2.1+ 选择。LGPL 选择取决于 `libntfs-3g` 等第三方依赖没有把最终组合强制到 GPL 条件。
- WIM 是镜像容器，不是普通归档。受控读取器需要处理资源表、元数据流、分块资源、Xpress/LZX/LZMS 压缩、完整性表、硬链接元数据和镜像选择，同时不能挂载或恢复安全权限。

参考实现可用于线格式和样本研究，但按当前不引入第三方归档运行时的政策不能链接进 xdzip。WIM **按产品决定明确不支持**：项目不投入其所需的镜像专用读取器、解压放大模型、完整性资源、硬链接语义和完整语料库。除非明确重新作出产品决定，不允许增加 registry、MIME、runtime 或 CLI 入口。

## Compound File 与 MSI

- Microsoft [MS-CFB] 是主要公开规范：https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b 。页面发布 PDF/DOCX 版本，并包含允许实现所述技术的知识产权说明，专利许可仍受适用 Microsoft 计划约束。
- CFB 读取器需要在解释 MSI 之前完成扇区、FAT/DIFAT、目录红黑树、mini-stream 分配、流长度边界和环检测。

独立 CFB 元数据读取器技术上可行，当前已实现为 `xdzip-codec-cfb` 只读切片。它会在发布存储和流记录前验证 CFB 3.0/4.0 头部，包括 512 字节和 4096 字节扇区基址、FAT/DIFAT 链、目录树、mini-stream 分配、流长度边界和环。只有不可变元数据快照匹配后才允许复制原始流。MSI 表、内嵌 CAB、自定义动作和变换仍不在契约中，不执行安装器、自定义动作，不解释安装包脚本，也不回写，`.msi` 后缀不能授予执行权限。codec 和 runtime 的夹具及运行证据均为自动化测试。

## NSIS 与其他 SFX

- NSIS 参考源码：`kichik/nsis`，提交 `a96303eae3115221471bb127fa916a13d8bf9ecd`。
- `COPYRIGHT` 记录大部分源码和 zlib 压缩模块使用 zlib/libpng，bzip2 模块使用 bzip2 许可，LZMA 模块使用 Common Public License 1.0。
- NSIS 文件是带脚本和内嵌载荷语义的可执行安装器。解析器必须停留在执行边界之下，限制头部和载荷跨度，并把压缩方法与安装器行为分开。
- 公开源码定义了固定的 `firstheader` 记录：`flags`、`0xDEADBEEF`、`NullsoftInstallSystem` 签名字、`length_of_header` 和 `length_of_all_following_data`。静态读取器可以在不打开 PE stub 的情况下定位并验证它，但仍需要独立的压缩头部模型和完整自有安装器样本。

XDZip 读取标准 NSIS 3 Unicode 安装包中的普通文件记录，支持 Store、Deflate、NSIS BZip2 和 LZMA，也支持后三种方法的固实归档。读取时核对实际字节范围及安装包声明的 CRC。NSIS Deflate 支持带或不带 `NLEN` 的未压缩块。`$INSTDIR` 对应归档根目录，`$EXEDIR`、`$TEMP` 和 `$PLUGINSDIR` 只作为压缩包中的目录名，不会展开为系统路径。无法确定的路径使用 `NSIS/entries` 下的编号名称。重复的文件指令各自保留为独立条目。其他布局可显示有界的 `NSIS/firstheader` 元数据。静态解压的输入预算为 64 MiB，解码数据预算为 128 MiB。安装器代码和压缩包中的文件均按数据处理。可通过文件选择器或命令行打开安装包。

## 准入门槛

1. 使用参考工具前固定源码提交和许可文本哈希。
2. 每个准入容器和压缩方法都要有完整、可再分发样本，只有头部样本不够。
3. CFB、WIM、NSIS 解析必须独立于 Qt，也不能调用安装、挂载、注册表或脚本执行 API。
4. 只有在准确物理身份、重复项、环边界、累计输入／工作／输出限额、取消、来源变化和终止失败测试通过后，才接入 runtime、CLI 和桌面入口。
5. GPL/LGPL/CPL 参考组件继续保留在 `build/toolchain`，除非另有依赖与许可决策明确改变产品政策。
