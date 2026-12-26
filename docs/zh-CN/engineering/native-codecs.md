# 隔离格式工作进程契约

[English](../../engineering/native-codecs.md) | 简体中文 | [繁體中文](../../zh-TW/engineering/native-codecs.md) | [日本語](../../ja-JP/engineering/native-codecs.md) | [한국어](../../ko-KR/engineering/native-codecs.md) | [Français](../../fr-FR/engineering/native-codecs.md) | [Deutsch](../../de-DE/engineering/native-codecs.md) | [Español](../../es-ES/engineering/native-codecs.md) | [Português (Brasil)](../../pt-BR/engineering/native-codecs.md) | [Русский](../../ru-RU/engineering/native-codecs.md)

7z、RAR、CAB 和 ISO／UDF 的读取由隔离工作进程内的[内置 Rust 实现](independent-rust-codecs.md)通过共享 CXX 边界提供。7z 写入也经该工作进程执行，任务由宿主控制。ZIP、TAR、压缩流、DEB 和[新建 UDF 1.02 / ISO9660/Joliet 映像](iso-creation.md)在 Rust 宿主进程内处理。格式按内置规则选择，所有路径均不会从 PATH 寻找命令行解码工具。

CAB 产品固定执行独立 Rust 路由，没有测试开关、官方处理器或失败回退。完整帧、共享算法和资源边界见[自研契约](independent-rust-codecs.md#cab只读规格)，来源及参考分析角色见[CAB 格式来源](cab-format-sources.md)。

宿主可在运行时启动前登记一个已验证的绝对工作进程路径。重复登记相同路径成功，相对路径或冲突路径被拒绝且保留原选择。显式开发环境覆盖仍优先，其次使用已登记路径，仅未登记时才查找可执行文件旁的工作进程。桌面内置 CLI 通过宿主登记共享桌面工作进程；独立包保留本地副本，不根据附近目录猜测其他桌面安装。

## 构建与来源

统一准备入口运行 `scripts/prepare-native-codecs.py`。[产品源码清单](../../../scripts/native-codec-sources.json)当前为空，准备步骤不下载或解包官方格式源码；离线构建同样不需要 UnRAR 或 7-Zip 归档。通用来源工具保留有界解包及摘要校验，用于明确声明的来源材料，不能据缓存内容自动加入产品。

产品不编译或链接官方 UnRAR、7-Zip 容器、算法、通用设施、文件适配器或格式注册表，7z、RAR、CAB、ISO、UDF 均固定使用 Rust，没有运行失败回退。CMake 内部的 `XDZIP_7Z_BACKEND=rust`、`XDZIP_RAR_BACKEND=rust` 与 `XDZIP_CAB_BACKEND=rust` 记录固定身份。生成的 `native-codec-source-list.txt` 完整记录七个项目自有胶水文件，门禁核对路径与集合，拒绝官方来源和已退出的 `host_file.cpp` 重新进入。`platform_time.cpp` 与 `platform_encoding.cpp` 仅将 OS 本地日历和字符集映射交回 Rust，不解释归档时间格式或密码字节规则。共享 Zstandard/FSE/Huffman/XXH64、LZ4/XXH32、Deflate/Deflate64、LZMA、BZip2、PPMd、LZX、Quantum 按实际格式复用，不重复引入格式库。

来源对应材料随实际部署版本交付，不能只交付下载链接。历史构建与独立官方参考工具继续按各自原始条款处理，当前产品源码清单为空不改变既有交付材料的义务。

## 权力与生命周期

Rust 核心持有来源授权、分卷身份、目标授权、暂存和提交能力。Rust 7z/RAR/CAB/光盘后端在独立工作进程运行，通过有界协议读取授权流及输出当前批准条目的数据，不获得用户目标路径或任意文件访问接口。CXX 同步借用的字符串与切片只在调用期间有效，不保存其指针。C++ 异常和 Rust unwind 转成稳定错误；OOM/abort 使工作进程失败，宿主丢弃不完整暂存。

宿主对初始来源 seek、工作进程随机读取、创建输入及 EOF 探测统一保留 typed 限额、取消、不支持和来源变更错误；即使外层 I/O kind 是 Interrupted，也不抹掉其 typed 原因。只有没有 typed 原因的 Interrupted 可在检查取消后重试，预先计入的来源工作不退款。Scan 保留 SourceChanged，内容读取按现有来源错误语义返回，创建按来源错误拒绝提交。

工作进程不接收命令行密码，不输出归档提供的任意诊断文本，也不继承应用凭据和代理环境。错误映射为稳定错误码，打开加密目录的密码只保留在当前会话及其关联任务的归零容器中，不跨启动持久化；关闭会话和任务终态分别释放各自容器。取消停止读取与输出，超时后终止工作进程并等待回收；进程失败不得产生成功终态。进程隔离不等同于操作系统沙箱，不宣称能阻止已被攻陷的进程访问所有同用户资源。

工作进程的 UTF-8 与宽字符转换严格检查 Unicode scalar。Windows 使用 UTF-16 代理项对，macOS 和 Linux 使用 32 位宽字符；非法 UTF-8、孤立代理项和越界 scalar 抛出 `std::range_error`，由工作进程边界映射为协议错误 2，不发布成功终态。转换本身保留嵌入的 NUL，名称的路径安全检查仍由宿主负责。

7z 创建通过 EncodeOutput::write_at 将有界偏移与数据块写入宿主私有暂存，原生进程只保存流位置，不在内存中累积整个输出归档。宿主分别累计实际写入量和归档长度高水位，头部回写不增加分卷内容长度；偏移、块大小、累计输出量和取消均在主机端重新检查。未提供随机写能力的输出明确拒绝。

任务延续宿主条目、路径、元数据和实际字节预算，默认 native 预算为 1 GiB。Windows 使用 Job Object 提交内存限制，Linux 使用绝对虚拟地址空间限制，macOS 使用启动时虚拟地址空间基线加预算，排除 dyld 预留；Unix 地址空间限制不等同于 RSS 计量。字典及固实工作区在分配前准入，无法在预算内完成的操作明确失败，不静默降级为无界磁盘暂存。重试和固实跳过均累计实际工作量。

RAR 现代实际算法 1 可用[有界精确分页历史](rar-format-sources.md#大逻辑字典的精确存储)表示大逻辑字典，逻辑声明不等于实际内存许可。目录、保留页与临时峰值有独立上限，原 worker 预算和动态失败行为不变。

算法初始化和控制处理的实际辅助工作使用独立 `AUX_WORK=24`，当前仅允许 RAR 负载使用；宿主与 runtime 分别累计辅助预算，不将其计入文件解码、膨胀比、公开进度或预计费信用。完整协议、重试生命周期与必须保持的验收条件见[算法辅助工作计量](auxiliary-decoding-work.md)。


## 能力边界

7z 的浏览、解压、完整性测试和创建分别声明，创建使用 LZMA2，默认正常级别、非固实、不加密、不分卷。固实、内容加密、文件名加密和编号分卷作为独立能力验证。文件名加密必须设置密码。文件名加密包在元数据打开阶段请求密码，未完成扫描不能发布部分索引。

可安全保留所有条目的单卷 7z 支持添加、替换、移动、重命名和删除。固实内容通过有界重建处理。链接和不支持的特殊记录会阻止修改。复查来源并完整验证后才在同一卷上原子替换。详见[归档修改](archive-transfers.md)。

RAR 固定使用 `xdzip-codec-rar`，只读且没有官方后端回退。旧格式、RAR5 及 RAR 7 扩展，密码、头部加密、固实和分卷分别验证，算法及兼容性限制以[自研规格](independent-rust-codecs.md#rar只读规格)为准。不提供创建、修改、修复或密码恢复。RAR 的初始化和控制工作走辅助通道；真实解码输出使用 WORK 与预付交付，不将模型初始化计入文件大小或膨胀比。

CAB 支持 Store、MSZip、Quantum 和 LZX，单卷与同目录分卷均只读。分卷先由 Rust 根据头部关系验证和冻结授权集合，再向工作进程传递原始卷名及各卷边界。缺卷和不匹配卷不能发布部分索引，详见[分卷契约](archive-opening.md)。CAB 原始名字和 UTF-8 声明保留，旧编码采用[统一文件名解析](filename-encoding.md)，不调用宿主代码页猜测输出路径。

ISO9660、Joliet、Rock Ridge 和 UDF 的解析由 `xdzip-codec-optical` 执行，不链接官方 Iso/Udf 处理器。混合镜像优先 UDF 命名空间，已识别的 UDF 损坏不静默回退 ISO。按内容识别，不依赖扩展名授权。ISO/UDF 读取支持浏览、解压、临时打开、导出和测试，不挂载磁盘、不执行启动镜像。只有符合 XDZip ISO9660/Joliet 数据布局的 ISO 映像可以修改。其他 ISO 映像和已有的 UDF 映像保持只读。启动镜像记录仅作为可读取文件，链接及特殊对象保持不可输出。镜像测试检查结构、范围及实际内容可读取性，不声称普通文件具有内容校验和保证。分区映射和不支持扩展的明确边界见[自研规格](independent-rust-codecs.md#iso与udf只读规格)。


## 验证与交付

实际支持声明须由官方工具互操作、已知输出字节、损坏和资源限制样本支撑。仅识别魔数、调用返回成功或使用同一后端自读自写不足以独立验证互操作。三平台核心和 Qt 检查、部署验证、原生视觉及桌面拖放分别记录，阶段证据保留在 issue 和本地或 CI 工件。

CTest 的 `native_unicode_conversion` 直接编译工作进程转换实现，覆盖 UTF-8 各长度边界、非 BMP、嵌入 NUL、非法序列和平台宽字符边界；`native_unicode_protocol` 向实际工作进程发送非法创建名称，核对错误响应和失败退出。Windows、macOS、Linux 分别运行，不能以单一平台代替两种宽字符宽度的验证。

RAR 路由验收必须覆盖实际 worker 的扫描、测试与安全解压，包含小文件、PPM 初始化、密码和授权分卷。小文件及 PPM 初始化不得单独触发高膨胀比，辅助工作不得增加公开字节计数；失败不得发布文件。源码门禁同时核对空产品清单、固定 Rust 身份、完整编译来源及薄 RAR 入口，不能只据符号或输出成功判断官方代码已退出。


Foundation 使用 `scripts/check-rar-rust-interop.py --worker <built-worker> --output build/<evidence>` 运行原有完整 `native_backend_tests` 显式批次。入口先按 `scripts/rar-rust-fixtures.json` 固定 URL、大小和 SHA-256 准备公开小型 PPM、大 PPM 与旧密码样本，再生成仅含原有压缩流的单成员子集、自有数学未知尺寸和已知空文件头，以及自有 20/26 夹具所需环境。网络单响应最多 512 KiB，准备文件与证据仅进入 build，不生成 2 GiB 明文，不执行作者工具。缺失或身份不符必须失败，不能以跳过测试替代环境准备。包装还必须实际运行辅助工作恶意 worker、未知尺寸协议、Native 小文件计量、固实重读、自有 E8E9 全字节摘要和真实 OS 字符映射探针。探针只使用当前 worker 旁固定 Rust 输出目录的 CXX 头文件与严格唯一的 Release 静态库，记录头文件、静态库和探针摘要；缺失或歧义必须失败。大 26 的组件完整 SHA 验证单独运行，runtime 批次通过实际 worker 检查一次完整大文件的计数、CRC 和零暂存行为；可显式追加 `--large-digest` 验证 worker 完整 SHA。


互操作检查使用固定 26.05 官方参考工具，独立于产品工作进程。Windows 从同一官方发布下载并核对 7zr.exe 摘要，再从已核验的 7z2605-extra.7z 仅提取 x64/7za.exe，并复核该成员的独立 SHA-256。此流程不依赖系统 tar 的 LZMA 支持，不运行安装器，也不从 PATH 借用未固定工具。Linux 与 macOS 从已核验 tar.xz 仅读取指定 7zz 成员。下载、缓存和提取结果任一摘要不符均停止；这些参考文件只保留于 build/ 测试目录，不进入产品部署。

开发包维持实验性。组件许可、对应源码和重链接要求按实际构建单独复核，本功能完成不自动批准正式发行。

[runtime 工作进程验证入口](../../../developers/zh-CN/qa/runtime-worker-tests.md)自动准备完整集成清单及固定输入，代替直接执行未准备前提的 `native_backend_tests --ignored` 批次。可选的完整库模式要求零 ignored 结果。
