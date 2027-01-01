# Bandizip 格式清单与 xdzip 可行性评估

[English](../../engineering/bandizip-format-assessment.md) | 简体中文 | [繁體中文](../../zh-TW/engineering/bandizip-format-assessment.md) | [日本語](../../ja-JP/engineering/bandizip-format-assessment.md) | [한국어](../../ko-KR/engineering/bandizip-format-assessment.md) | [Français](../../fr-FR/engineering/bandizip-format-assessment.md) | [Deutsch](../../de-DE/engineering/bandizip-format-assessment.md) | [Español](../../es-ES/engineering/bandizip-format-assessment.md) | [Português (Brasil)](../../pt-BR/engineering/bandizip-format-assessment.md) | [Русский](../../ru-RU/engineering/bandizip-format-assessment.md)

本文比较 Bandizip 列出的压缩格式与 xdzip 的实现范围，并说明需要通过源码、样本和自动化验证的能力边界。清单来自 Bandizip 产品页及格式帮助页，核对日期为 2026-11-15：

- [Bandizip 产品页](https://www.bandisoft.com/bandizip/) 列出：`7Z`、`ACE`、`AES`、`ALZ`、`ARJ`、`BH`、`BIN`、`BR`、`BZ`、`BZ2`、`CAB`、`Compound(MSI)`、`DAA(1.0)`、`DEB`、`EGG`、`GZ`、`IMG`、`ISO`、`ISZ`、`LHA`、`LZ`、`LZH`、`LZMA`、`PMA`、`RAR`、`RAR5`、`SFX(EXE)`、`TAR`、`TBZ/TBZ2`、`TGZ`、`TLZ`、`TXZ`、`UDF`、`WIM`、`XPI`、`XZ`、`Z`、`ZIP`、`ZIPX`、`ZPAQ`、`PEA`、`UU`、`UUE`、`XXE`、`ASAR`、`ZSTD`、`NSIS` 和 `LZ4`。
- 同一页面说明 Bandizip 可创建 `ZIP`、`7Z`、`ZIPX`、`EXE（SFX）`、`TAR`、`TGZ`、`LZH`、`ISO`、`GZ` 和 `XZ`，较长的清单主要是解压清单。
- [Bandizip ALZ 和 EGG 帮助](https://www.bandisoft.com/bandizip/help/how-to-open-alz-and-egg-files/) 说明 ALZ 的 Deflate、混淆 Deflate、BZip2 与 ZipCrypto，以及 EGG 的 Deflate、BZip2、LZMA、AZO、AES/LEA 加密、固实和分卷。
- [Bandizip ZPAQ 帮助](https://cn.bandisoft.com/bandizip/help/what-is-a-zpaq/) 将 ZPAQ 说明为独立的日志式归档格式，并列出 Bandizip 可处理的压缩方法。
- [磁盘镜像及其他归档格式资料](disk-image-archive-format-sources.md)记录了 DAA、ISZ、ZPAQ、PEA、BOND 和 J2J 的公开资料、许可、样本和净室检查。BOND 与 J2J 尚未确认是当前官方 Bandizip 归档条目，只保留为历史线索。

## xdzip 当前结论

表格中的含义如下。“已准入”表示当前登记、runtime、CLI 和桌面路径已有自动化证据，且只承诺表中配置。“别名/配置”表示通过现有容器入口准入，仍以内容验证为准。“候选”表示后续入口，当前不声明解码。“阻塞”表示在公开、可独立测试的线格式规范以及兼容实现或自有算法可用前，不能负责任地准入。“明确不支持”表示项目已经明确决定不支持该格式，除非重新作出产品决定，不登记入口或探测器。

| Bandizip 名称 | xdzip 状态 | 当前可负责的范围或原因 |
| --- | --- | --- |
| 7Z | 已准入 | 自研 Rust 7z 后端，覆盖已声明的密码、固实和分卷配置。 |
| ACE | 明确不支持 | 产品决定永久放弃 ACE，不增加解码器、探测器、后缀、MIME 或关联入口。 |
| AES | 已准入 | AES Crypt 0–3 版、密码和 HMAC 配置；这是 `.aes` 封装，不是任意加密归档。 |
| ALZ | 已准入 | ALZ 的 Store 和原始 Deflate 支持 ZipCrypto。 |
| ARJ | 已准入 | ARJ 的 Store 和方法 1–4 支持传统 XOR、GOST-40 和两种 GOST-256 密码配置。 |
| BH | 已准入 | 只读 `BH 05 07` 普通成员、方法 8 raw Deflate、准确尺寸和 CRC-32，不含 Store、加密、分卷及其他方法。 |
| BIN | 候选 | 扩展名可能表示磁盘、可执行文件或普通数据，只能在验证内部格式后处理，不能注册通用 BIN 归档解码。 |
| BR | 已准入 | 有界 Brotli 流和 TAR.BR。 |
| BZ / BZ2 | 已准入 | BZip2 单文件流及登记的 TAR.BZ2 别名。 |
| CAB | 已准入 | 自研 Rust CAB 后端，覆盖 Store、MSZip、Quantum、LZX 和已授权卷集合。 |
| Compound(MSI) | 已准入 | 对经内容验证的 `.msi` 提供只读 CFB 结构、存储/流名称和有界原始流复制。MSI 表、内嵌 CAB 解释、变换、自定义动作和安装仍不在能力范围。 |
| DAA(1.0) | 排除 | 按产品决定永久不支持，不准入探测器、codec、登记、读取器或写入器。 |
| DEB | 已准入 | 普通 `ar` 封装、control/data 视图及已准入压缩成员。 |
| EGG | 已准入 | EGG 支持非固实归档中的单块或多块 Store、原始 Deflate、BZip2、AZO 和 LZMA，含 ZipCrypto 及 AES-128／256、LEA-128／256 配置。同目录的 EGG 分卷可从任意一卷打开，XDZip 按卷头中的 ID 组装。固实组也支持上述方法和密码配置，各加密数据段须使用同一密码。 |
| GZ | 已准入 | GZIP 成员，包括串联流和 TAR.GZ。 |
| IMG | 候选 | 磁盘镜像扩展名含义不唯一，ISO/UDF 按内容准入不代表通用 IMG 支持。 |
| ISO | 已准入 | 支持 ISO9660、Joliet、Rock Ridge 读取，以及普通 ISO9660 + Joliet 数据映像创建。仅可修改符合 XDZip 数据布局的 [ISO](iso-creation.md) 映像。 |
| ISZ | 明确不支持 | 产品决定放弃 ISZ，不增加探测器、登记项或密钥处理。 |
| LHA / LZH | 已准入 | LHA 0–3 级头部、Store、LH1–LH7、LZS/LZ5，并支持 LH5 创建。 |
| LZ | 已准入 | Lzip v1 和 TAR.LZ。 |
| LZMA | 已准入 | LZMA Alone 和 TAR.LZMA。 |
| PMA | 已准入 | PM0/PM1/PM2 只读配置、CP/M 结构和 CRC 检查。 |
| RAR / RAR5 | 已准入 | 自研 Rust RAR 后端，覆盖声明范围内的旧版、RAR5、RAR7 扩展、密码、固实和分卷。 |
| SFX(EXE) | 别名/配置 | ZIP SFX 前缀由 ZIP 读取器验证，不允许通用可执行文件提取或执行；自有 Windows x64 Store/Deflate ZIP 创建通过显式 `.sfx.exe` 配置提供，不自动运行载荷。 |
| TAR | 已准入 | TAR 及登记的 TAR.GZ、TAR.BZ2、TAR.LZMA、TAR.LZ、TAR.XZ、TAR.Z、TAR.BR、TAR.LZ4、TAR.ZST 配置。 |
| TBZ / TBZ2 | 别名/配置 | BZip2 过滤的 TAR 别名。 |
| TGZ | 别名/配置 | GZIP 过滤的 TAR 别名。 |
| TLZ | 别名/配置 | LZMA 过滤的 TAR 别名。 |
| TXZ | 别名/配置 | XZ 过滤的 TAR 别名。 |
| UDF | 已准入 | 可创建 [UDF 1.02](iso-creation.md) 数据映像。已有的 UDF 和混合映像只读。 |
| WIM | 已准入 | 支持 WIM、SWM 的无压缩、32 KiB 分块 XPRESS 和 LZX，以及 LZMS 和单一 LZMS 固实资源的 ESD。目录可显示映像名称、架构和版本。桌面端先列出映像，选中映像后再加载目录。根目录搜索和整包测试使用分页索引，最多 8,388,608条。大型索引需要私有临时空间。 |
| XPI | 别名/配置 | XPI 后缀下的 ZIP 内容，仍以内容验证为准。 |
| XZ | 已准入 | XZ 和 TAR.XZ，覆盖 LZMA2、声明校验及已准入过滤器。 |
| Z | 已准入 | Unix compress LZW 和 TAR.Z/TAZ 别名。 |
| ZIP | 已准入 | ZIP/ZIP64、AES-256、支持的分卷、方法及修改配置。 |
| ZIPX | 别名/配置 | ZIPX 通过已验证的 ZIP 方法（如 XZ）准入，不是独立容器；当前不提供 ZIPX 创建。 |
| ZPAQ | 明确不支持 | 产品决定不实现该固实、日志式格式所需的 ZPAQL 虚拟机。 |
| PEA | 已准入 | PEA 1.x 单卷或顺序编号的分卷、UTF-8 和旧编码名称和 PCOMPRESS0–3。密码支持 AES、Twofish 和 Serpent 的 128 位及 256 位 EAX，以及 AES-128 HMAC-SHA1。三重 EAX 还支持 PBKDF2、scrypt 和混合密钥派生。 支持卷、流和对象完整性校验。 |
| UU / UUE | 已准入 | 有界 UU/UUE 封装、物理成员和行结构验证。 |
| XXE | 已准入 | 有界 XXE 封装。 |
| ASAR | 已准入 | 有序元数据、存储范围和声明 SHA-256 检查。 |
| ZSTD | 已准入 | 标准 Zstandard 帧和 TAR.ZST/TZST。 |
| NSIS | 已准入 | 浏览、检查和解压受支持的 NSIS 3 Unicode 安装包中的普通文件。 |
| LZ4 | 已准入 | 标准 LZ4 帧和 TAR.LZ4。 |

因此不能仅因为扩展名加入通用 `BIN`、`IMG` 或 `SFX(EXE)` 处理器。这些名称可能指向可执行文件、磁盘镜像或安装器，扩展名不足以建立归档能力。XDZip 按内容识别 NSIS 3 Unicode 安装包，静态读取支持的普通文件，不执行安装脚本。`.exe` 不参与拖放识别和系统文件关联。Compound(MSI) 已具备按内容验证的 CFB 读取器，但 `.msi` 后缀仍不授予执行权限。

DAA、ISZ、ZPAQ、PEA、BOND 和 J2J 的判断依据见[磁盘镜像及其他归档格式资料](disk-image-archive-format-sources.md)。PEA 仅支持文档所述的保守只读配置。ACE、DAA、ISZ 和 ZPAQ 按产品决定不予支持。BOND 和 J2J 尚未确认为 Bandizip 归档格式，按产品决定不予支持。

## 详细推进方案

1. **清单与登记门槛。** 每个已准入配置在 `specs/engineering/archive-formats.json` 中保留一个机器可读条目，生成 Rust、C++、JavaScript 和关联入口消费者，然后运行两项格式登记检查。每个新格式同时增加格式契约和验收条目。
2. **先定线格式契约。** 固定公开源码 revision 和 SHA-256，记录头部字段、名称编码、物理结束、方法、校验和、重复身份和资源限额。参考工具只有在产出完整自有样本时才作为证据，崩溃或单一 Store 样本只能记录为限制。
3. **先做原始算法自动测试。** Qt 之外实现有界读取器，覆盖空和边界载荷、每个准入方法、准确输入/输出/工作/内存限额、取消、类型化 I/O、来源变化、截断、尾随字节、CRC 和失败终止。未知方法保留可见性，不获得载荷权限。
4. **再做容器和产品准入。** 增加 codec crate、runtime 强/弱探测、CLI list/test/extract、桌面标签和关联 fixture。验证冻结元数据与物理重复选择，再执行必要的自动 Qt 和布局检查。本次研究与格式切片无需人工视觉验收。
5. **候选优先级。** ALZ 的保守 Store/raw Deflate 切片、EGG 的无加密且非固实 Store/raw Deflate 切片、CFB/Compound(MSI) 元数据切片、PEA 保守存储配置和 NSIS已经准入。ACE、DAA、ISZ、ZPAQ、BOND 与 J2J 按产品决定永久不支持。ZIPX 创建仍不在当前写入器范围。[自有 SFX 写入器](sfx-creation.md)已单独实现，不会因读取别名自动获得。
6. **发行边界。** 候选格式在 codec、runtime、CLI 和桌面证据完成前不进入公开能力表。未知方法和参考工具限制记录在 issue 中，不能静默回退到 Store 或其他容器。

当前 BH 切片遵循这套方案：只读、无密码和分卷路径，使用独立有界的 Deflate 读取器，强制 CRC-32 和准确物理结束。Compound(MSI) 切片遵循同一边界：CFB FAT/DIFAT、目录树、mini-stream 和环检测独立于 Qt，只有在不可变元数据快照匹配后才复制原始流。NSIS 核对支持的文件记录能否读取，并验证安装包已有的 CRC。
