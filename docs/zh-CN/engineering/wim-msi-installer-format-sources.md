# WIM、MSI 和安装程序格式的资料与许可

[English](../../engineering/wim-msi-installer-format-sources.md) | 简体中文 | [繁體中文](../../zh-TW/engineering/wim-msi-installer-format-sources.md) | [日本語](../../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../../ru-RU/engineering/wim-msi-installer-format-sources.md)

本文介绍 WIM、MSI 和安装程序格式的技术资料、许可限制及支持这些格式所需的条件。参考资料保留在 `build/toolchain/references` 或链接到公开规范，不作为产品依赖。

## WIM

- 参考实现：`ebiggers/wimlib`，提交 `cd5e231c348c255ae5088873b5a66ee0eb96fa07`。
- 仓库对项目提供 GPLv3+，对库部分提供有条件的 LGPL-2.1+ 选择。LGPL 选择取决于 `libntfs-3g` 等第三方依赖没有把最终组合强制到 GPL 条件。

支持 WIM、SWM 的无压缩、32 KiB 分块 XPRESS 和 LZX，以及 LZMS 和一个或多个 LZMS 固实资源的 ESD。目录可显示映像名称、架构和版本。桌面端先列出映像，选中映像后再加载目录。根目录搜索和整包测试使用分页索引，最多 8,388,608条。大型索引需要私有临时空间。

**VHD, VHDX, GHO**

支持固定、动态和差分 VHD/VHDX 中的 FAT、exFAT、NTFS（含 LZNT1）和正常卸载的 ext2、ext3 和 ext4。实验性支持 GHO/GHS 扇区流。支持 Ghost 11.5.1 单分区和多分区中的 FAT 和 NTFS 文件记录，包括无压缩、快速压缩、高压缩和 GHS 分卷。也可读取已验证布局的 Norton Ghost 2003 未加密 NTFS 文件记录。

将 `disk001.ghs` 或 `disk0001.ghs` 等续卷放在同一目录，打开首卷 `disk.gho`。FAT 短文件名优先使用 GBK，无法解码时回退到 CP437。属性列显示镜像信息。差分盘可用 `disk.parent.vhdx` 指定父盘，也可将环境变量 `XDZIP_VHD_PARENT` 设为同目录下的父盘文件名。未指定时最多检查 1024 个同目录候选文件，仅接受标识唯一匹配的父盘。VHD 规则相同，最多 1024 层。VHDX 日志重放可以扩展内存中的视图，不改动源盘。 也可在问题诊断中选择其他目录的父盘，或指定绝对路径。自动搜索仅限同目录，逐层核对标识。多层时可按父盘顺序设置 `XDZIP_VHD_PARENTS`，用系统路径列表分隔符分隔。VHD 和 VHDX 按需展开目录。个别文件系统损坏时仍可读取其他独立分区，请用整盘测试检查所有分区。

也可打开同目录下带编号的 GHS 或 SWM 续卷。分卷已改名或位于不同目录时，按顺序将首卷和所有续卷的绝对路径写入环境变量 `XDZIP_IMAGE_PARTS`，用系统路径列表分隔符隔开，再打开列表中的首卷。读取器会重新核对卷头和顺序。属性列可显示卷标和父盘数量。个别 FAT 或 NTFS 条目损坏时会显示警告，仍可读取独立的正常文件。对于支持的 Ghost NTFS 多流文件，校验覆盖各个已分配的数据流，仅将未命名的主数据流提取到文件。

输入正确密码即可直接读取支持的 Ghost 11.5.1 FAT 和 NTFS 文件记录及 GHS 分卷，无需安装 Ghost、WSL2 或生成中间 VHD。

其他布局可在 Linux 或安装了 WSL2 的 Windows 上，通过问题诊断或下方脚本调用已获授权的 DOS 版 Ghost 和 FreeDOS 1.3。生成的 VHD 未加密，请妥善保管。输入合计达到 4 GiB 时需要 NTFS-3G，含预留空间的临时磁盘须小于 2 TiB。

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

将 `--size-mib` 设为磁盘或所选分区的容量，单位为 MiB，不能按压缩文件大小填写。如果第 2 个分区是 NTFS，单独导入它时加上 `--partition 2 --partition-type ntfs`。分卷依次用 `--span` 指定。为输入副本预留私有临时空间，输出目录须可信且支持硬链接。

VHD、VHDX 和 GHO 最多索引 8,388,608 条记录。各页共用 4 GiB 临时索引空间，每次扫描最多读取 8 GiB 元数据。NTFS 分页读取主文件表，按有效记录占用的内存限制用量。结构复杂的镜像可能提前达到资源上限。批量选择仍受任务上限约束。读取 WIM 资源时核对 SHA-1。无需挂载，不写回镜像。

## Compound File 与 MSI

- Microsoft [MS-CFB] 是主要公开规范：https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b 。页面发布 PDF/DOCX 版本，并包含允许实现所述技术的知识产权说明，专利许可仍受适用 Microsoft 计划约束。
- CFB 读取器需要在解释 MSI 之前完成扇区、FAT/DIFAT、目录红黑树、mini-stream 分配、流长度边界和环检测。

独立 CFB 元数据读取器技术上可行，当前已实现为 `xdzip-codec-cfb` 只读切片。它会在发布存储和流记录前验证 CFB 3.0/4.0 头部，包括 512 字节和 4096 字节扇区基址、FAT/DIFAT 链、目录树、mini-stream 分配、流长度边界和环。只有不可变元数据快照匹配后才允许复制原始流。MSI 表、内嵌 CAB、自定义动作和变换仍不在契约中，不执行安装器、自定义动作，不解释安装包脚本，也不回写，`.msi` 后缀不能授予执行权限。codec 和 runtime 的夹具及运行证据均为自动化测试。

## NSIS 与其他 SFX

- NSIS 参考源码：`kichik/nsis`，提交 `a96303eae3115221471bb127fa916a13d8bf9ecd`。
- `COPYRIGHT` 记录大部分源码和 zlib 压缩模块使用 zlib/libpng，bzip2 模块使用 bzip2 许可，LZMA 模块使用 Common Public License 1.0。
- NSIS 文件是带脚本和内嵌载荷语义的可执行安装器。解析器必须停留在执行边界之下，限制头部和载荷跨度，并把压缩方法与安装器行为分开。
- 公开源码定义了固定的 `firstheader` 记录：`flags`、`0xDEADBEEF`、`NullsoftInstallSystem` 签名字、`length_of_header` 和 `length_of_all_following_data`。XDZip 静态验证此记录，再解析受支持的头部和文件记录，整个过程不会运行 PE 启动代码。

XDZip 读取标准 NSIS 3 Unicode 安装包中的普通文件记录，支持 Store、Deflate、NSIS BZip2 和 LZMA，也支持后三种方法的固实归档。读取时核对实际字节范围及安装包声明的 CRC。NSIS Deflate 支持带或不带 `NLEN` 的未压缩块。`$INSTDIR` 对应归档根目录，`$EXEDIR`、`$TEMP` 和 `$PLUGINSDIR` 只作为压缩包中的目录名，不会展开为系统路径。无法确定的路径使用 `NSIS/entries` 下的编号名称。重复的文件指令各自保留为独立条目。其他布局可显示有界的 `NSIS/firstheader` 元数据。静态解压的输入预算为 64 MiB，解码数据预算为 128 MiB。安装器代码和压缩包中的文件均按数据处理。可通过文件选择器或命令行打开安装包。

## 准入门槛

1. 使用参考工具前固定源码提交和许可文本哈希。
2. 每个准入容器和压缩方法都要有完整、可再分发样本，只有头部样本不够。
3. CFB、WIM、NSIS 解析必须独立于 Qt，也不能调用安装、挂载、注册表或脚本执行 API。
4. 只有在准确物理身份、重复项、环边界、累计输入／工作／输出限额、取消、来源变化和终止失败测试通过后，才接入 runtime、CLI 和桌面入口。
5. GPL/LGPL/CPL 参考组件继续保留在 `build/toolchain`，除非另有依赖与许可决策明确改变产品政策。
