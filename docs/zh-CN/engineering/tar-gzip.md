# TAR/GZIP 实现契约

[English](../../engineering/tar-gzip.md) | 简体中文 | [繁體中文](../../zh-TW/engineering/tar-gzip.md) | [日本語](../../ja-JP/engineering/tar-gzip.md) | [한국어](../../ko-KR/engineering/tar-gzip.md) | [Français](../../fr-FR/engineering/tar-gzip.md) | [Deutsch](../../de-DE/engineering/tar-gzip.md) | [Español](../../es-ES/engineering/tar-gzip.md) | [Português (Brasil)](../../pt-BR/engineering/tar-gzip.md) | [Русский](../../ru-RU/engineering/tar-gzip.md)

本契约定义 TAR／TAR.GZ 的浏览、创建和安全解压边界，平台执行结果与人工验收在 issue／CI 工件登记。沿用 [安全解压](zip-safe-extraction.md)与 [ZIP 创建](zip-creation.md)的输入授权、暂存、冲突、取消及整体提交。

V7 TAR 中，类型标志为 NUL、名称以斜杠结尾且存储大小为零的条目按目录读取。

## 范围与能力

支持 TAR、TAR.GZ 浏览、创建和安全解压。TAR 为容器，GZIP 为一层压缩过滤器，按内容探测，不按后缀选择读取后端。ZIP 行为保持兼容。当前不启用嵌套自动展开、加密或分卷 TAR。普通 GZIP 单文件模式遵守独立的[压缩流契约](single-file-streams.md)。

TAR 头、数字、PAX、流式编码与重写由独立 Rust 记录层实现；GZIP 封装、CRC-32、Deflate 的 LZ77 与 Huffman 由共享 `xdzip-compression` 实现。`tar` 和 `flate2` 仅用于开发测试参照，不进入这两个 crate 的生产依赖闭包。规格、来源及限制见[自研格式契约](independent-rust-codecs.md)。

TAR 可读取普通文件、目录、PAX 路径、GNU 长名称及 GNU PAX 0.0、0.1、1.0 和旧 GNU 格式的稀疏文件。解压会写出完整逻辑字节，包括空洞中的零。Linux 和 macOS 可还原目标位于本次所选条目中的符号链接。 设备、FIFO 与未知类型仍在该配置范围之外。 所有输出名称继续经过 PortablePath 与宿主冲突预检，格式库不获得文件路径或 unpack 权限。目录权限、所有者与特殊 mode 不恢复。日期作为展示元数据，不承诺恢复。

TAR 硬链接在压缩包中解析，解压为独立普通文件。单选硬链接时也可读取压缩包中的唯一普通文件目标的归档数据。

## 有界流式处理

文件名的传统编码、GNU 长名称及 PAX UTF-8/BINARY 声明按[编码契约](filename-encoding.md)统一解析。完整扫描后才发布索引，扫描期间条目数与总量未知。元数据沿用 100,000 条、单名称 4096 字节及累计名称预算；流式来源的编码输入和解码工作各最高 24 GiB，单个 GNU／PAX 扩展头最多 64 KiB，每条最多四个扩展头。全局 PAX 仅接受无文件语义的 comment 注释（兼容 git archive），按记录声明长度完整校验后丢弃，不继承到条目。全局 path、size、mtime、linkpath、稀疏及未知字段仍明确拒绝。全局注释同样计入每条最多四个扩展头及流字节预算，不使未完成的局部扩展变为有效。常见的前置 ./ 在 TAR 名称中规范化，根目录标记不作为输出项。顺序流的读取与跳过同样检查取消和字节预算，不以 seek 绕过损坏流检查。GZIP 必须读至 EOF 验证 CRC 与 ISIZE，多 member 仅作为同一连续 TAR 字节流；尾部非零垃圾、截断及损坏均失败。拒绝未经验证的部分索引。

TAR.GZ 缺少逐项压缩大小，高压缩比准入使用所选声明总量与整份冻结来源大小比较；超过 1000 倍且大于 1 MiB 仍需明确允许，允许也不绕过扫描工作和输出配额。元数据预检不伪造逐项压缩比。

解压按物理顺序处理选择，跳过未选内容仍计量并可取消，不承诺随机读取。PayloadReader 只获得来源与宿主 sink；来源版本在扫描、解码和提交边界仍由宿主验证。每条提交和整体创建失败语义沿用现有安全 I/O 契约。

## 创建与界面

创建窗口启用已有 TAR、TAR.GZ 分段，不改变窗口密度。格式切换同步扩展名；TAR 禁用压缩级别，两个 TAR 格式都禁用密码及分卷并清空相关值。TAR.GZ 使用 GZIP 0／1／6／9 级别。逐条压缩后大小未知，显示为横线，不伪装成 0 字节。同名目标文件夹由 Rust 从来源名称统一生成，经有界桥接用于预览；TAR.GZ 去掉整个复合扩展名，大小写一致处理，空基名回退 archive。UI 不自行推导另一套目标，最终仍由 PortablePath 与授权根复验。主窗口格式标记按真实格式和文字宽度自适应，TAR 日期以 UTC 展示，日期超出既有显示范围时保留未知。创建对 Unicode／长路径显式写 PAX UTF-8 path，大文件写 PAX size，避免参考读取器的本地编码猜测；冻结输入树、流式写入、终止 TAR/GZIP、重新扫描及逐项解码校验，验证成功后才整体发布。冲突改名保留完整复合扩展名。

## 验证与限制

必须覆盖系统 tar／Python tarfile 双向互操作，长路径、Unicode、空目录、重复项、PAX/GNU、特殊项、路径逃逸、截断、CRC、资源限额、取消及旧文件保护；Qt 真实创建、重开与解压复用现有任务和冲突窗口。实际证据只生成到 build/ 或 CI 工件。

桌面操作与辅助功能按[通用验证方法](../../../developers/zh-CN/qa/README.md)选择受影响项复验，原生自动化与离屏检查不代替人工专项。具体执行结果和限制记录于对应 issue，既有桌面验收见 [WP-12 #5](https://github.com/xiaodaozhi/xdzip/issues/5)，不在本契约保留单轮权限或环境阻塞。`v0.1.0` 的历史发行许可复核见 [#4](https://github.com/xiaodaozhi/xdzip/issues/4) 和 [#53](https://github.com/xiaodaozhi/xdzip/issues/53)，未来候选须建立新的发行 issue。


CLI 创建入口接受 .tgz 作为 .tar.gz 的同格式名称别名，复用相同 GZIP 编码、验证和提交，普通非 TAR 的 GZIP 由独立单文件格式适配器处理。
