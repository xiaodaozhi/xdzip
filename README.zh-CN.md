<p align="center">
  <img src="design/assets/brand/xdzip-128.png" width="80" height="80" alt="xdzip 应用图标">
</p>

<h1 align="center">xdzip</h1>

<p align="center"><a href="README.md">English</a> | 简体中文 | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja-JP.md">日本語</a> | <a href="README.ko-KR.md">한국어</a> | <a href="README.fr-FR.md">Français</a> | <a href="README.de-DE.md">Deutsch</a> | <a href="README.es-ES.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a> | <a href="README.ru-RU.md">Русский</a></p>

<p align="center"><strong>打包与解压，都简单一点。</strong></p>

<p align="center">xdzip 是一款开源跨平台压缩包管理工具。它使用 Rust 实现格式处理，无需依赖外部解压程序；支持浏览和搜索压缩包中的文件、选择性解压，还可加密、分卷，或直接编辑受支持格式压缩包中的文件。<br>支持 ZIP、7z、RAR、TAR、CAB、ISO/UDF 等格式，适用于 Windows、macOS 和 Linux。</p>

<p align="center">
  <a href="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml"><img src="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml/badge.svg?branch=main" alt="持续集成"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="Apache License 2.0"></a>
</p>

<p align="center">
  <a href="#下载安装">下载安装</a> / <a href="#使用-xdzip">使用 xdzip</a> / <a href="#格式支持">格式支持</a> / <a href="#从源码构建">从源码构建</a> / <a href="docs/zh-CN/README.md">文档</a> / <a href="https://github.com/xiaodaozhi/xdzip/issues">反馈</a>
</p>

![xdzip 起始页](docs/zh-CN/images/main-window.png)

## 下载安装

Windows 11 x64 用户可以在 Microsoft Store 搜索 **XDZip**。如需直接下载安装包或独立命令行工具，请到 [GitHub 最新稳定版](https://github.com/xiaodaozhi/xdzip/releases/latest)选择对应系统的文件。

| 系统 | 支持范围 | GitHub 下载包 |
| --- | --- | --- |
| Windows | 仍受维护的 Windows 11，x86_64 | 当前用户安装器 `setup.exe` 或便携 `.zip` |
| macOS | macOS 14 及以上，Apple Silicon（arm64），v0.3.2 起支持 Intel（x86_64） | `.dmg`，或 `.app.zip` 应用包 |
| Linux | Ubuntu 24.04 LTS，x86_64，X11，glibc 2.39 及以上 | `.deb` 安装包，或 `.tar.gz` 运行目录 |

桌面包以 `xdzip-<版本>-` 开头，独立[命令行工具](#命令行)以 `xdzip-cli-<版本>-` 开头。直接下载后可用发布页的 `SHA256SUMS` 核对文件。GitHub 的 Windows 安装器未签名，macOS 包采用 ad-hoc 完整性签名，未经过 Apple 公证。各安装包的启动方法和文件关联设置见[安装指南](docs/zh-CN/user-guide/install.md)。

Microsoft Store 负责该渠道的更新，与 GitHub 独立发布。GitHub 版可在“关于 xdzip”中主动检查更新。符合条件的 Windows 当前用户安装版、macOS“应用程序”中的副本及 Ubuntu DEB 安装版可以在应用内安装更新。便携版请手动更新。详见[设置与更新](docs/zh-CN/user-guide/settings-and-updates.md)与[支持政策](docs/zh-CN/engineering/support-policy.md)。

**版本说明**：本页的功能说明基于当前源码，发布包以对应版本的发布说明为准。源码构建属于实验性开发版本。

## 使用 xdzip

打开压缩包后可以浏览目录、搜索和排序，再选择需要解压的条目。升序和降序都将目录排在文件之前。界面提供列表和网格视图、文件属性、浅色和深色主题，以及可调的字号和界面密度。可在设置中选择十种界面语言。自动识别优先使用受支持的系统语言，否则使用美式英语。普通单文件 ZIP／ZIP64 最多可索引一百万条记录供浏览。多数其他格式的上限更低，解压、整包检查和修改也各有独立限制。详见[用户手册](docs/zh-CN/user-guide/README.md)与[大归档索引](docs/zh-CN/engineering/large-index.md)。

- **内容预览**：单选文件时，可见的属性卡自动预览受支持的纯文本、栅格图片或静态 SVG。macOS 还支持 HEIC／HEIF。完整读取并完成格式提供的校验后显示，可取消；格式、大小和解码预算见[预览说明](docs/zh-CN/engineering/content-preview.md)。
- **解压和打开**：选择目标位置与重名策略，查看进度并可请求取消。支持的文本和图片默认在内置窗口打开，可分别在设置中更改打开方式。系统关联程序打开经过校验的临时副本。
- **创建和修改**：可创建 ZIP、TAR、TAR.GZ、GZIP、BZip2、TAR.BZ2、Brotli、TAR.BR、XZ、TAR.XZ、LZ4、TAR.LZ4、Zstandard、TAR.ZST、LZH 和 7z，也能创建 UDF 1.02 / ISO9660/Joliet 数据镜像。Windows x64 还可以创建 ZIP 自解压包。支持对符合条件的普通单文件压缩包添加、替换、移动、重命名和删除条目，也可从列表拖出文件，或拖入文件后确认添加。具体格式和限制见下表。
- **检查**：可在后台测试整包，不写出文件。校验范围取决于格式。TAR、ISO、UDF 和复合文件（MSI）等格式检查结构与可读性，没有逐文件内容校验和。详见[完整性检查](docs/zh-CN/engineering/archive-checking.md)。
- **多个归档**：默认在新标签页打开，也可设置为新窗口。同一登录会话共用应用进程和托盘，关闭浏览页面后后台任务仍可从任务入口访问。
- **文件管理器操作。** Windows 11 安装版可在“显示更多选项”中使用经典菜单，商店版还可以在现代菜单中显示。Ubuntu 通过已安装的 Files（Nautilus）扩展提供操作。macOS 可在系统设置中启用 Finder 扩展，或使用已登记的 Finder 服务。详见[从文件管理器解压](docs/zh-CN/user-guide/extract.md#从文件管理器解压)。

创建或添加时会排除 `.DS_Store` 文件及 `__MACOSX`、`_MACOSX` 目录。解压时执行路径检查、目标授权、重名处理和暂存，支持的格式还会校验内容；特殊对象和链接的处理因格式与平台而异，详见[安全解压契约](docs/zh-CN/engineering/zip-safe-extraction.md)。

## 格式支持

下表可用于确认 xdzip 能否打开、创建或修改某类压缩包。“修改”指向已有压缩包添加、替换、移动、重命名或删除条目。能否读取或检查取决于实际内容、压缩方法和条目类型。后缀只提供探测入口。详细限制见[内置格式登记](docs/zh-CN/engineering/format-registry.md)与[完整性检查指南](docs/zh-CN/user-guide/checks-and-tasks.md)。

| 格式 | 浏览、解压和检查 | 创建 | 修改 |
| --- | --- | --- | --- |
| ZIP 及 ZIPX、XPI、APK、IPA、CBZ 候选 | Store、Deflate、Deflate64、Shrink、Reduce、Implode、DCL Implode、PPMd、BZip2、LZMA、Zstandard、XZ，已准入 ZipCrypto, AES-128/192/256 和分卷配置 | 支持 ZIP，Store、Deflate、Zstandard、AES-256 和编号分卷 | 使用表内方法的符合条件的 ZIP/ZIPX 包 |
| TAR、TAR.GZ（含 `.tgz`） | 支持普通文件与目录。TAR 的 GNU PAX 0.0、0.1、1.0 及旧 GNU 格式的 稀疏条目按逻辑文件字节读取。Linux 和 macOS 可还原目标位于本次所选文件和目录内的 TAR 符号链接。 | 支持，TAR 仅打包 | 符合条件的普通单文件包 |
| GZIP（`.gz`） | 一个逻辑文件，可由串联的 GZIP 成员组成。内部为 TAR 时按目录树浏览。 | 一个普通文件，Deflate 0/1/6/9 | 不支持 |
| BZip2 | 在流与内存限制内读取一个普通文件 | 1/6/9 | 不支持 |
| 独立 LZMA、Lzip v1 | 在流与内存限制内读取一个普通文件 | 不支持 | 不支持 |
| TAR.BZ2 | 支持普通文件与目录 | 1/6/9 | 符合条件的归档 |
| TAR.LZMA、TAR.LZ | 支持普通文件与目录 | 不支持 | 符合条件的归档 |
| XZ、TAR.XZ（含 `.txz`） | 声明的校验、LZMA2、Delta/BCJ 和串联流 | LZMA2 1/6/9 级，XZ 仅一个普通文件 | 仅 TAR.XZ |
| LZ4、TAR.LZ4 | 标准帧、独立块和关联块、串联及声明的校验 | LZ4 1/6/9 级，普通 LZ4 仅一个普通文件 | 仅 TAR.LZ4 |
| Zstandard、TAR.ZST（含 `.tzst`） | 标准帧、已准入窗口、Huffman/FSE、重复偏移及声明的校验 | Zstandard 1/6/9 级，普通 Zstandard 仅一个普通文件 | 仅 TAR.ZST |
| 7z | 支持密码、文件名加密、固实和编号分卷 | 支持加密、固实和编号分卷 | 符合条件的未加密、非分卷包 |
| DEB | 普通 ar 成员、control/data TAR 视图，已准入 GZIP/XZ/Zstandard/BZip2/LZMA 配置 | 不支持 | 不支持 |
| LHA/LZH | 0–3 级头部，Store、LH1–LH7、LZS/LZ5 及声明 CRC | LH5 1/6/9 级，2 级头部，普通文件与目录 | 符合条件的 2 级头部归档，含成员 CRC |
| [PMA](docs/zh-CN/engineering/pma-streams.md) | 0 级头部 PM0/PM1/PM2，准确 CP/M 结构与声明 CRC | 不支持 | 不支持 |
| [ARJ](docs/zh-CN/engineering/arj-streams.md) | Store 和方法 1–4，完整头部校验及成员 CRC-32, XOR | 不支持 | 不支持 |
| [ARC](docs/zh-CN/engineering/arc-streams.md) | 旧/新 Store 与方法 3–9，完整结构及成员 CRC-16 | 不支持 | 不支持 |
| [BH](docs/zh-CN/engineering/bh-containers.md) | `BH 05 07` 普通成员、方法 8 raw Deflate、准确长度与 CRC-32 | 不支持 | 不支持 |
| [ALZ](docs/zh-CN/engineering/ace-alz-egg-format-sources.md) | 单卷及字母编号分卷，支持 Store、原始 Deflate 和 ALZ 改造 BZip2，准确尺寸与 CRC-32, ZipCrypto | 不支持 | 不支持 |
| [EGG](docs/zh-CN/engineering/ace-alz-egg-format-sources.md) | EGG 支持非固实归档中的单块或多块 Store、原始 Deflate、BZip2、AZO 和 LZMA，含 ZipCrypto 及 AES-128／256、LEA-128／256 配置。同目录的 EGG 分卷可从任意一卷打开，XDZip 按卷头中的 ID 组装。固实组也支持上述方法和密码配置，各加密数据段须使用同一密码。 | 不支持 | 不支持 |
| [PEA](docs/zh-CN/engineering/disk-image-archive-format-sources.md) | PEA 1.x 单卷、UTF-8 名称和 PCOMPRESS0–3。密码支持 AES、Twofish 和 Serpent 的 128 位及 256 位 EAX，以及 AES-128 HMAC-SHA1。三重 EAX 还支持 PBKDF2、scrypt 和混合密钥派生。 | 不支持 | 不支持 |
| [复合文件（MSI）](docs/zh-CN/engineering/wim-msi-installer-format-sources.md#compound-file-与-msi) | 浏览存储目录、提取原始数据流，检查结构和可读性 | 不支持 | 不支持 |
| [NSIS（`.exe`）](docs/zh-CN/engineering/wim-msi-installer-format-sources.md#nsis-与其他-sfx) | 浏览、检查和解压受支持的 NSIS 3 Unicode 安装包中的普通文件。 | 不支持 | 不支持 |
| ASAR | 存储文件与目录、共享载荷区间及声明的文件/块 SHA-256 | 不支持 | 不支持 |
| Z、TAR.Z（包括 `.taz`） | Unix compress LZW、9–16 位字典及已准入 CLEAR/对齐配置 | 不支持 | 仅 TAR.Z |
| Brotli、TAR.BR | 普通 RFC 7932 流，10–24 位窗口和全部静态词典变换 | 1/6/9 | 仅 TAR.BR |
| AES Crypt（`.aes`） | 0–3 版，打开密码、完整密文 HMAC 和逐版本长度规则 | 不支持 | 不支持 |
| UU/UUE、XXE | 传统计数行与已准入 begin-base64 封装，包括多成员 | 不支持 | 不支持 |
| RAR | 支持旧版、RAR5 和 RAR 7 格式扩展，包括密码、固实及分卷 | 不支持 | 不支持 |
| [WIM](docs/zh-CN/engineering/wim-msi-installer-format-sources.md) | 支持 WIM、SWM 的无压缩、32 KiB 分块 XPRESS 和 LZX，以及 LZMS 和一个或多个 LZMS 固实资源的 ESD。目录可显示映像名称、架构和版本。桌面端先列出映像，选中映像后再加载目录。根目录搜索和整包测试使用分页索引，最多 8,388,608条。大型索引需要私有临时空间。 | 不支持 | 不支持 |
| VHD, VHDX, GHO | 支持固定、动态和差分 VHD/VHDX 中的 FAT、exFAT、NTFS（含 LZNT1）和正常卸载的 ext2、ext3 和 ext4。实验性支持 GHO/GHS 扇区流。支持 Ghost 11.5.1 单分区和多分区中的 FAT 和 NTFS 文件记录，包括无压缩、快速压缩、高压缩和 GHS 分卷。 输入正确密码即可直接读取支持的 Ghost 11.5.1 FAT 和 NTFS 文件记录及 GHS 分卷，无需安装 Ghost、WSL2 或生成中间 VHD。也可读取已验证布局的 Norton Ghost 2003 未加密 NTFS 文件记录。 | 不支持 | 不支持 |
| CAB | 支持 Store、MSZip、Quantum、LZX 和同目录分卷 | 不支持 | 不支持 |
| ISO | 支持 ISO9660、Joliet 和 Rock Ridge | ISO9660 + Joliet 数据映像 | [XDZip ISO9660/Joliet](docs/zh-CN/engineering/iso-creation.md) |
| UDF | 支持 UDF | UDF 1.02 | 不支持 |
| ZIP SFX | 经校验的 ZIP 自解压包 | Windows x64，Store/Deflate，`.sfx.exe` | 不支持 |

- ZIP 读取支持传统 ZipCrypto 及 WinZip AES-128／192／256。加密覆盖文件内容，文件名仍可见。分卷读取支持 `.zip.001` 及 PKZIP `.z01` 等命名，创建使用编号分卷。详见[密码解压](docs/zh-CN/engineering/password-extraction.md)和[分卷打开](docs/zh-CN/engineering/archive-opening.md)。
- ZIP 默认使用 Deflate。选择 **ZIP (Zstandard)** 或指定 `--method zstd` 可使用方法 93，接收方需要支持该方法的解压工具。ZIP 自解压仅支持 Store 和 Deflate。
- 独立 LZMA、Lzip v1 仍为只读格式。LZMA 没有内容校验和，测试检查结构、尺寸和可读性。后缀、成员、内存限制与识别边界见[单文件流契约](docs/zh-CN/engineering/single-file-streams.md)。
- XZ 验证各流声明的内容校验，声明 None 的流只提供结构与可读性检查。ZIPX 可读取表列方法，包括无损 WAV 的 WavPack 和支持重启、裁剪方式的 PPMd I。编辑时原样保留所留 ZIP/ZIPX 条目的压缩数据和方法，新增条目使用 Deflate。
- 修改 7z 时，保留和新增的文件会分块写入新的压缩文件。单个文件上限为 8 GiB，每次任务累计上限为 20 GiB。对于采用同一密码的 AES-256 ZIP（AE-2）和 7z，修改时可保留原有加密方式。符合条件的编号分卷可将修改另存为新卷组，原组保持只读。详见[归档修改](docs/zh-CN/engineering/archive-transfers.md)。
- RAR 和 CAB 为只读格式。[ISO 创建](docs/zh-CN/engineering/iso-creation.md)支持普通文件与目录、单卷、单文件小于 4 GiB，每个 Joliet 名称分量最多 64 个 UCS-2 字符。只有符合 XDZip ISO9660/Joliet 数据布局的 ISO 映像可以修改。其他 ISO 映像和已有的 UDF 映像保持只读。读取镜像不会挂载或执行内容。格式覆盖和资源限制见 [RAR 契约](docs/zh-CN/engineering/rar-format-sources.md)和[格式后端契约](docs/zh-CN/engineering/native-codecs.md)。
- [自有 SFX 创建](docs/zh-CN/engineering/sfx-creation.md)生成可独立运行的 Windows x64 ZIP 自解压包，无需 Qt 或已安装的 xdzip。支持选择目标目录、冲突处理与取消，绝不执行解压出的文件。不提供密码、分卷和自动运行命令，普通 `.exe` 不参与文件关联。
- DEB 提供 `members/`、`control/`、`data/` 导出视图，全部提取包含原始成员和展开内容，不安装软件包、不执行脚本。control 接受无压缩、GZIP、XZ、Zstandard，data 另接受 BZip2、LZMA。检查验证容器可读性和声明的校验，不代表软件包认证，详见 [DEB 契约](docs/zh-CN/engineering/deb-containers.md)。
- Z 与 TAR.Z 只检查结构与可读性，没有校验和，不提供创建或损坏历史流修复，详见 [Unix compress 契约](docs/zh-CN/engineering/compress-streams.md)。
- UU/UUE 与 XXE 只检查结构与可读性，不提供校验和。头部路径和权限不直接授予输出或执行能力；GNU 编码文件名和多段修复不属于已准入的[文本封装配置](docs/zh-CN/engineering/text-envelopes.md)。
- LHA/LZH 创建采用 LH5、2 级头部和 UTF-8 名称，旧 Windows 工具可能按旧代码页显示这些名称；符合条件的 2 级头部归档可修改。读取时先解码旧名称再解释分隔符，实际解码时验证存在的 CRC，无 CRC 的古老成员只提供结构与可读性检查。密码、分卷和修复配置尚未准入，PMA 使用独立只读配置，详见 [LHA 契约](docs/zh-CN/engineering/lha-containers.md)。
- ARJ 为只读格式，二进制及旧文本成员均交付归档中 CRC 覆盖的原始字节，不按平台转换换行。分卷、恢复/安全配置、链接和特殊对象尚未准入。未知方法保持可见，并阻止整包检查成功。
- ARC 保持只读。用 `xdzip test` 或 `xdzip extract` 的 `--password-stdin` 读取使用 ASCII 密码的 ARC Garble 条目。未提供密码时按普通 ARC 校验。 [ARC](docs/zh-CN/engineering/arc-streams.md)
- BH 仅支持读取 `BH 05 07` 方法 8 的原始 Deflate 配置。未知方法、加密、目录、分卷、尾部和自解压前缀不在范围内。

- 浏览或提取只读 ASAR 不启动其中的应用。外置 `unpacked` 数据和声明的链接可见但不支持提取，不授予相邻目录访问或可执行权限恢复能力。可选摘要检查损坏，无摘要条目只提供结构与可读性检查，详见 [ASAR 契约](docs/zh-CN/engineering/asar-containers.md)。
- 可通过文件选择器打开受支持的 NSIS 安装包。XDZip 按归档数据读取压缩包中的文件，并验证已有的安装包 CRC。
- 使用磁盘索引的 ZIP 支持整包测试，也可在任务限额内解压所选普通文件。此类压缩文件仍不支持修改。[大归档索引](docs/zh-CN/engineering/large-index.md)
- 普通 GZIP 及 XPI/APK/IPA/CBZ 候选遵循[单文件流契约](docs/zh-CN/engineering/single-file-streams.md)。旧编码文件名会尝试识别，但短名称或混合编码无法保证唯一识别，详见[文件名编码](docs/zh-CN/engineering/filename-encoding.md)。

- AES Crypt 在发布元数据前必须提供打开密码并验证完整密文认证码。0–2 版的尾部长度模值未认证，扩展字段不授予权限。详见 [AES Crypt 契约](docs/zh-CN/engineering/aescrypt-envelopes.md)。

- Brotli 和 TAR.BR 的无魔数候选必须完整验证内容，流本身没有校验和。Brotli 写入器使用 64 KiB 窗口、未压缩元块和向后引用，输出可能变大。符合条件的 TAR.BR 可以修改。共享词典与大窗口扩展不在准入 [Brotli 范围](docs/zh-CN/engineering/brotli-streams.md)内。

## 命令行

独立 CLI 无需 Qt 或图形会话，支持列举、解压、创建、添加和测试压缩包，以及 JSON 输出。解开 `xdzip-cli-<版本>-` 下载包后，macOS 或 Linux 运行 `./bin/xdzip --help`，Windows PowerShell 运行 `.\bin\xdzip.exe --help`。保留可执行文件旁的配套工作进程文件。[命令行入门](docs/zh-CN/integration/README.md)提供使用示例及 PATH 设置方法。也可从源码构建：

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/cli.py build
python3 scripts/cli.py test
build/cli/bin/xdzip --help
build/cli/bin/xdzip list archive.zip --json
build/cli/bin/xdzip list archive.zip --include "*.txt" --jsonl
build/cli/bin/xdzip batch jobs.jsonl
build/cli/bin/xdzip volumes data.zip.002 -C output
build/cli/bin/xdzip volumes data.7z.001 -C output --volume-size 10MiB
build/cli/bin/xdzip recover damaged.zip --json
build/cli/bin/xdzip extract archive.zip -C output
```

Windows 使用 `python` 并为可执行文件加 `.exe`。Linux 运行需要系统 OpenSSL 3 和证书，构建还需要 `libssl-dev` 和 `pkg-config`。密码、非交互模式、退出码、命令安装及更新边界见[命令行指南](docs/zh-CN/engineering/command-line.md)。

## 从源码构建

桌面界面使用 Qt Quick/QML，通过薄 C++ 层连接 Rust 核心。格式、查询和任务逻辑独立于 Qt；7z、RAR、CAB、ISO、UDF 读取与 7z 写入使用隔离工作进程，ISO 创建在 Rust 宿主中运行。独立 Windows 自解压程序使用系统对话框，不依赖 Qt。

项目文档位于 `docs/`，供生成和检查使用的视觉参数、术语及依赖清单位于 `specs/`，高保真设计原稿位于 `design/hifi/`。

准备 Python 3.10+、Git、CMake 3.24+、Ninja、rustup 和平台编译器／SDK，然后获取源码并构建。如果已按上面的命令行步骤克隆，直接从 `prepare` 开始：

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/desktop.py prepare --install-rust --install-qt
python3 scripts/desktop.py doctor
python3 scripts/desktop.py build
python3 scripts/desktop.py test
```

Windows 使用 MSVC x64 开发环境；macOS 使用 Apple Silicon 原生终端及 Xcode Command Line Tools。默认 Qt 6.8.2 工具链位于 `build/toolchain/`。已有 Qt 时可指定 `--qt-prefix`。完整依赖、运行入口、打包及验证步骤见[开发构建指南](docs/zh-CN/engineering/developer-build.md)。命令行和桌面构建使用各自的入口；桌面构建也包含私有 CLI，命令入口需显式启用。

开发包不等同于正式 Release。也可按需从 [Qt components 工作流](https://github.com/xiaodaozhi/xdzip/actions/workflows/qt-components.yml)的成功手动运行下载 Windows、Linux 开发工件；日常 CI 不自动生成开发包。

## 文档与参与

| 需要了解 | 入口 |
| --- | --- |
| 桌面使用与脚本集成 | [用户手册](docs/zh-CN/user-guide/README.md)、[命令行与集成](docs/zh-CN/integration/README.md) |
| 产品设计与实现 | [技术参考](docs/zh-CN/reference/README.md) |
| 隐私与数据处理 | [隐私政策](PRIVACY.zh-CN.md)、[Privacy Policy](PRIVACY.md) |
| 开发与贡献 | [开发与贡献指南](docs/zh-CN/contributing/README.md) |
| 版本变化和待办 | [变更日志](CHANGELOG.zh-CN.md)、[GitHub Issues](https://github.com/xiaodaozhi/xdzip/issues) |
| 贡献 | [贡献指南](CONTRIBUTING.zh-CN.md)、[行为规范](CODE_OF_CONDUCT.zh-CN.md) |
| 项目政策 | [项目治理](GOVERNANCE.zh-CN.md)、[安全政策](SECURITY.zh-CN.md) |

欢迎反馈问题或参与贡献。报告缺陷时请提供版本或提交、系统与架构、复现步骤和实际结果；样本请自行生成，避免包含敏感内容。安全问题请通过 [Report a vulnerability](https://github.com/xiaodaozhi/xdzip/security/advisories/new) 私下报告。

## 许可证

项目原创内容采用 [Apache License 2.0](LICENSE)，版权声明见 [COPYRIGHT](COPYRIGHT)。Qt、编解码器、字体及其他依赖遵守各自许可证，来源和通知见[许可证文档](docs/zh-CN/engineering/licensing.md)。正式 Release 不提供单独的对应源码压缩包，相关说明见[源码交付](docs/zh-CN/engineering/source-delivery.md)；这一政策不改变适用的源码、重链接和通知义务。每个发行候选仍须单独复核，历史记录见 [#4](https://github.com/xiaodaozhi/xdzip/issues/4) 和 [#53](https://github.com/xiaodaozhi/xdzip/issues/53)。
