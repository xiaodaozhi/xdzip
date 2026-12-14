# 磁盘镜像与其他归档格式的资料和许可

[English](../../engineering/disk-image-archive-format-sources.md) | 简体中文 | [繁體中文](../../zh-TW/engineering/disk-image-archive-format-sources.md) | [日本語](../../ja-JP/engineering/disk-image-archive-format-sources.md) | [한국어](../../ko-KR/engineering/disk-image-archive-format-sources.md) | [Français](../../fr-FR/engineering/disk-image-archive-format-sources.md) | [Deutsch](../../de-DE/engineering/disk-image-archive-format-sources.md) | [Español](../../es-ES/engineering/disk-image-archive-format-sources.md) | [Português (Brasil)](../../pt-BR/engineering/disk-image-archive-format-sources.md) | [Русский](../../ru-RU/engineering/disk-image-archive-format-sources.md)

本文介绍 DAA、ISZ、ZPAQ、PEA、BOND 和 J2J 等格式的公开技术资料、许可限制与支持条件。公开描述数据格式不等于允许发布解码器，参考实现也不一定可以作为产品依赖再分发；下列参考实现均不链接进 xdzip。格式进入产品登记前，须确认源码版本、许可文本、完整样本、资源限制和失败行为。

## DAA 1.0

- **公开规范**：没有找到厂商发布的 DAA 1.0 规范。公开资料把 DAA 描述为 PowerISO 的专有磁盘或归档镜像，通常包含头部、分块长度表和逐块压缩的 ISO 数据。公开记录涉及 zlib、LZMA 和后来的内部版本 110，但没有稳定的 1.0 契约。
- **参考实现**：`daa2iso` 0.1.7e，Debian 和 Fedora 的 GPL-2.0-or-later 软件包。它只能用于历史研究。当前无法从权威公开仓库固定上游 Git 提交，也没有厂商规范可固定。
- **许可和再分发**：实现使用 GPL-2.0-or-later。该许可没有授予 DAA 专有技术的产品权利，项目也没有可把解码器发布到 xdzip 的独立许可记录。
- **完整样本**：公开样本通常是来源和版本未固定的磁盘镜像或多卷归档。当前没有登记覆盖旧头部、版本 110、多卷顺序、zlib、LZMA、混淆、校验和畸形分块的可再分发语料库。
- **净室可行性**：在获得稳定线格式记录和法律结论后，有界 ISO 重建在技术上可能可行。仅依赖 GPL 解码器做逆向，不能作为产品实现依据。
- **能力边界**：按产品决定永久不支持。不得增加 DAA 探测器、codec、登记、MIME、关联、读取器或写入器。历史资料研究不授予后续准入权限。
- **结论**：**按产品决定明确不支持，永久放弃。** xdzip 不再推进 DAA。上述来源、许可和样本结论仅保留为历史研究，不再作为等待解决的交付门槛。

## ISZ

- **公开规范**：EZB Systems，《ISZ File Format Specification》1.00 版，修订日期为 2006 年 7 月 3 日，定义 `IsZ!` 签名、固定头部、可选分段定义表、块定义表和数据块。头部包含扇区尺寸、总扇区数、密码模式、分段尺寸、块数、块尺寸、指针长度、分段号、表偏移和数据偏移。块标志区分零块、存储块、zlib 块和 BZip2 块。可见 [ImgBurn 规范副本](https://forum.imgburn.com/topic/14260-isz-images-supporting/#comment-115553)。
- **参考实现**：CDEmu `libmirage` 的 ISZ 过滤器，提交 `39fcffe09739e1dc40bef4781646f9ffb8b7dc4e`，以及 Play- 的 `IszImageStream`，提交 `5bb010f27d8e2309f37b1f8eba0f74ecd546b29b`。二者只用于参考分析。`Helias/isz-tool` 是 Python 读取器，但本环境未能取得权威不可变提交和许可记录。
- **许可和再分发**：EZB 规范第 8 节写明，把 ISZ 技术并入产品需要联系 EZB，取得带条件的免费许可。公开文本或宽松许可的独立读取器，都不能自动取消产品许可门槛。CDEmu 和 Play- 不作为 xdzip 依赖。
- **完整样本**：可以用公开工具生成有效的 Store、zlib 和 BZip2 块，但完整可再分发矩阵还需要单卷和分段镜像、零块、不同指针长度、精确尾块、密码模式、表混淆、截断、偏移越界和来源变化样本。仓库尚未登记这样的自有语料库。
- **净室可行性**：无加密、单卷、只读子集在技术上可以与 ISO 浏览分开。首个实现可以把四种有文档的块解码成一个虚拟 `image.iso` 文件，不挂载，也不执行启动镜像。但在编码前必须取得法律许可、固定不可变参考和完整夹具集。
- **能力边界**：门槛通过前，不登记 `.isz`，不因 `IsZ!` 自动宣称支持，也不开放密码、AES、分段、写入或直接光盘浏览。未来准入时必须验证头部和版本、指针表与分段表、XOR 或反混淆规则、块和数据范围、逻辑尺寸运算、完整块结束、取消以及输入、工作和输出额度。
- **结论**：**按产品决定明确不支持**。本工作包不推进 ISZ，也不联系 EZB 取得产品许可。除非重新作出决定，不得增加 `.isz` 探测器或登记项。

## ZPAQ

- **公开规范**：Matt Mahoney，《The ZPAQ Open Standard Format for Highly Compressed Data》2.03 和 2.06 版。格式在块头中保存 ZPAQL 解压程序，支持固实块、日志更新、去重、SHA-1 记录，较新级别还涉及加密和分卷。
- **参考实现**：`zpaq/zpaq` 的 `6.22` 标签及对应 `libzpaq` 源码。本评估把该标签作为固定研究参考，但真正开始实现前仍需记录提交哈希和许可文本哈希。
- **许可和再分发**：参考实现和配置文件使用 GPLv3。按当前不引入第三方归档运行时的政策，不能链接进产品。公开标准支持净室分析，但解码虚拟机和配置语料仍需独立实现与复核。
- **完整样本**：有效语料库需要覆盖 1、2 级块、任意 ZPAQL 程序、日志更新、去重、加密和分卷记录、SHA-1 校验，以及畸形虚拟机和块边界。仓库没有这套自有语料库。
- **净室可行性**：理论上可行，但这是虚拟机和资源计量项目，不是小型容器解析器。必须分别计量字节码执行、模型内存、解压输出、历史窗口和去重状态。
- **能力边界**：未来第一切片只能是只读、无加密、非分卷、非日志更新，并声明支持的虚拟机子集。不自动获得创建、更新、密码或无界固实解压能力。
- **结论**：**按产品决定明确不支持**。xdzip 不实现 ZPAQL 虚拟机，也不接受依赖虚拟机的 ZPAQ 配置。除非重新作出决定，不得增加 `.zpaq` 探测器或登记项。

## PEA

- **公开规范**：PeaZip，《Pack, Encrypt, Authenticate》规范，覆盖 PEA 1.x、仍处于提案状态的 PEA 2.0 流、多流和分卷控制、对象控制、结束标记以及 PCOMPRESS 级别。规范见 [`pea_help.pdf`](https://peazip.github.io/pea_help.pdf)，摘要见 [pea-file-format.html](https://peazip.github.io/pea-file-format.html)。当前官方页面明确说明 PEA 和 PCOMPRESS 规范属于公有领域。
- **参考实现**：`peazip/PeaZip`，提交 `0b9724245c50db0b5c085d771ab1c9615c34e00e`，包含 `peazip-sources/dev/pea_utils.pas` 和 `pea.pas`。实现使用 LGPLv3，随附的 Wolfgang Ehrhardt 密码单元使用 zlib/libpng 许可。源码发布地址为 [peazip-11.5.0.src.zip](https://github.com/peazip/PeaZip/releases/download/11.5.0/peazip-11.5.0.src.zip)。固定源码只作参考分析材料。
- **许可和再分发**：格式规范本身没有产品许可阻塞，但 LGPLv3 引擎和密码依赖不能默认复制或链接进当前产品。净室 Rust 实现应依据公有领域格式记录并独立选择算法，参考程序只用于测试，不能成为运行时依赖。

PEA 1.x 单卷或顺序编号的分卷、UTF-8 和旧编码名称和 PCOMPRESS0–3。密码支持 AES、Twofish 和 Serpent 的 128 位及 256 位 EAX，以及 AES-128 HMAC-SHA1。三重 EAX 还支持 PBKDF2、scrypt 和混合密钥派生。

XDZip 在展示文件名之前检查卷和流，在发布解压文件之前检查对象。三个层级均支持 Adler-32、CRC-32、CRC-64/WE、MD5、RIPEMD-160、SHA-1、SHA-256、SHA-512、Whirlpool、SHA3-256、SHA3-512、BLAKE2s 和 BLAKE2b。认证加密流也可同时使用卷和对象校验。命令行的 `list`、`test` 和 `extract` 可用 `--keyfile 路径` 指定 PEA 密钥文件。另有口令时加上 `--password-stdin`。XDZip 与 Pea 一样，只读取密钥文件的前 2048 字节。暂不支持 PEA 2.0、创建和修改。

将 `name.000001.pea`、`name.000002.pea` 等分卷放在同一目录后，可打开其中任意一卷。XDZip 先逐卷核对已声明的校验，再组装为一个流。

PBKDF2 允许每种密码算法最多增加 100 万轮。scrypt 与混合派生接受 0–2 级，scrypt 工作内存最多为 256 MiB，同一进程同时执行一次级联密钥派生。

PEA PCOMPRESS1–3 验证各块边界以及 zlib 流的 Adler-32。同一归档根目录下的绝对路径按共同父目录改为相对路径，只写入选定的解压目标。

## BOND

- **公开规范**：没有找到 Bandizip BOND 归档的规范、签名、版本或压缩契约。Bandizip 近期更新说明提到“某些 BOND 文件”漏洞，但这不是线格式定义。公开 `.bond` 扩展数据库主要描述 Microsoft Bond 模式数据，与归档格式不同。
- **参考实现**：没有找到能够证明其为归档格式、拥有固定版本和可再分发许可的参考实现。
- **许可和再分发**：未知。在格式所有者、技术权利和参考条款明确前，不得准入产品或解码器。
- **完整样本**：没有可信、版本化来源的完整样本。仅凭文件名扩展不能确定夹具身份。
- **净室可行性**：在无法区分归档、Microsoft Bond 数据或其他二进制载荷前，无法评估。
- **能力边界**：不识别，不登记后缀，不浏览，不解压，不检查，不创建，不处理密码或分卷。
- **结论**：**按产品决定明确不支持，且尚未确认是 Bandizip 归档格式**。本工作包不增加 `.bond` 探测器或登记项。

## J2J

- **公开规范**：没有找到 J2J 归档的规范、签名、版本或开发者记录。历史 Bandizip 功能列表曾把 J2J 列为只解压，现代官方格式页面没有技术定义。其他 J2J 搜索结果指向 job-to-job 数据集或 JPEG-to-JPEG 工具，与归档无关。
- **参考实现**：没有找到能与 Bandizip 归档读取器对应、具有固定版本和许可的参考实现。
- **许可和再分发**：未知。第三方扩展页面和旧软件列表不是许可授权。
- **完整样本**：仓库没有可信、可再分发的样本矩阵。`.j2j` 文件名不能建立容器身份。
- **净室可行性**：在签名、记录模型、压缩或加密行为和完整语料库明确前，无法评估。
- **能力边界**：不识别，不登记后缀，不浏览，不解压，不检查，不创建，不处理密码或分卷。
- **结论**：**按产品决定明确不支持，且尚未确认是 Bandizip 归档格式**。本工作包不增加 `.j2j` 探测器或登记项。

## 格式支持条件

1. 记录权威规范或经过法律复核的净室协议。博客、扩展名数据库或单个解码器源码都不够。
2. 每个研究来源固定到不可变提交或内容哈希，并记录适用许可文本。
3. 为每个声称支持的方法、版本、分卷模式、加密状态和终止条件建立完整可再分发夹具矩阵。只有头部或 Store 样本不能证明互操作。
4. 为输入读取、元数据、解压工作、内存、逻辑输出、历史、密码状态和取消定义有界资源模型。在发布前拒绝畸形偏移、环、溢出和来源变化。
5. 所有解码器独立于 Qt、挂载、启动、安装器、脚本、注册表和任意进程执行 API。
6. 只有 codec、快照身份、准确载荷行为和失败分类通过定向自动化后，才能接入 runtime、CLI、关联入口和用户文档。
7. 阻塞候选继续在评估中标为阻塞。不能因为 Bandizip 或第三方列表出现名称，就获得后缀、MIME 或产品能力。

仓库回归命令 `python scripts/test-m10-source-gates.py` 会检查六项双语记录是否保留必要证据字段，每项结论是否明确为阻塞、明确不支持或已准入，以及阻塞或明确不支持的候选是否误加入 `specs/engineering/archive-formats.json`。
