# 命令行运行契约

[English](../../engineering/command-line.md) | 简体中文 | [繁體中文](../../zh-TW/engineering/command-line.md) | [日本語](../../ja-JP/engineering/command-line.md) | [한국어](../../ko-KR/engineering/command-line.md) | [Français](../../fr-FR/engineering/command-line.md) | [Deutsch](../../de-DE/engineering/command-line.md) | [Español](../../es-ES/engineering/command-line.md) | [Português (Brasil)](../../pt-BR/engineering/command-line.md) | [Русский](../../ru-RU/engineering/command-line.md)

CLI 是独立的 Rust 宿主，通过同一个 `xdzip-runtime` 服务调用格式和安全 I/O，不依赖 Qt、QML 或显示会话。7z、RAR、CAB、ISO、UDF 继续使用随包提供的隔离工作进程，不搜索 PATH 中的替代解包工具。平台和架构沿用[支持政策](support-policy.md)，独立 Linux CLI 不要求 X11；运行需要系统 OpenSSL 3 和证书，构建另需 libssl-dev、pkg-config。

自 `v0.2.0` 起，正式发行提供三平台独立 CLI 包，桌面包也包含私有 CLI；更早版本的附件不会因此改变。下载入口见[发布页](https://github.com/xiaodaozhi/xdzip/releases)，源码构建、安装与更新边界见下文及[发布协议](release-protocol.md)。具体实现与验收进度登记在 [#254](https://github.com/xiaodaozhi/xdzip/issues/254)。

创建或添加成功时，`data.output` 返回实际归档路径，包括发生重名后的新名称。分卷返回第一卷。同组已有任一编号的卷都会触发重名处理，整组改名保留 ZIP 或 7z 后缀。显式跳过整个输出时操作成功，跳过计数为一个归档，输出卷数为零，输出路径为空。主动取消的退出码仍为 130。文本和 JSON 校验结果均按格式声明的校验能力说明。

## 使用与输出

```sh
xdzip --help
xdzip version
xdzip list archive.zip --json
xdzip volumes data.zip.002 -C output
xdzip volumes data.7z.001 -C output --volume-size 10MiB
xdzip add data.zip.001 notes.txt --save-as edited.zip
xdzip add data.zip.001 notes.txt --conflict overwrite --save-as revised.zip
xdzip delete data.7z.002 notes.txt --save-as cleaned.7z
xdzip rename data.zip.001 old.txt new.txt --save-as renamed.zip
xdzip recover damaged.zip --json
xdzip recover damaged.zip -C output --json
xdzip analyze archive.zip --json
xdzip diff old.zip current.zip --text --json
xdzip diff ./baseline current.zip --extract-to ./changes
xdzip find archive.zip "ext:txt,md -draft" --in docs --limit 20 --json
xdzip search archive.zip "invoice" --filter ext:txt --depth 1 --jsonl
xdzip duplicates archive.zip --json
xdzip sync archive.zip ./source --dry-run --json
xdzip sync archive.zip ./source --apply --proof PREVIEW_PROOF
xdzip extract archive.zip docs/ -C output
xdzip extract archive.zip --entry-id 3 -C output
xdzip extract archive.zip -C output --dry-run --json
xdzip extract archive.zip -C output --exclude-type log --strip-components 1 --new-only
xdzip extract archive.zip -C output --flat --update-only --dry-run
xdzip create backup.7z docs/ --level normal
xdzip create data.iso docs/
xdzip create data.udf docs/
xdzip add data.iso extra.txt --into docs
xdzip create portable.sfx.exe docs/ --level normal
xdzip create private.zip docs/ --encrypt --password-stdin
xdzip create project.zip docs --method zstd --level best
xdzip create notes.txt.bz2 notes.txt
xdzip create docs.tar.bz2 docs
xdzip create notes.txt.br notes.txt
xdzip create docs.tar.br docs
xdzip add backup.zip notes.txt --into docs
xdzip add protected.7z notes.txt --password-stdin
xdzip test backup.zip
xdzip update --check
xdzip update --download --output downloads
xdzip update --yes
xdzip update --status
xdzip gui archive.zip
```

**解压预览**  不选择条目时预览整个压缩包。也可以选择文件或目录，包括没有独立记录的目录。展开后最多处理 100,000 条记录。预计写入量包含替换文件的全部数据，不含文件系统开销。无法查询时显示未知。实际解压会重新检查来源、目标和重名，文件变化或交互选择都可能影响最终路径。自定义输出规则不支持恢复链接。

`--dry-run`  预览不会写入文件。加上 `--json` 后，在 `data.entries` 中查看每个条目的处理方式，在 `summary` 中查看空间估算、冲突和无法处理的条目数。

| 选项 | 作用 |
| --- | --- |
| `--exclude-type log,tmp` | 按扩展名排除文件 |
| `--update-only` | 仅替换已有文件 |
| `--new-only` | 仅添加缺失文件 |
| `--strip-components 1` | 去掉指定层数的目录 |
| `--flat` | 将文件平铺到同一目录 |

去掉全部路径组件的条目会跳过，平铺不保留空目录。

`--output` 仅用于 `update --download`。托管安装使用私有缓存，在实际解码的文件上核对签名清单中的摘要。`setup` 中断后可继续匹配的登记，或移除遗留的登记文件。

不带参数或使用 `--help` 时显示帮助。`version`、`--version` 和 `--version-json` 根据 `VERSION.json` 及构建时的 Git 状态报告版本身份。`--version-json` 返回独立对象，包含 product、version、build、revision、dirty、component、channel、configuration、distribution、platform 和 architecture。可用 `--language zh-CN|en-US` 选择帮助和消息的语言。默认按 `LC_ALL`、`LC_MESSAGES`、`LANG` 的顺序取值，所用值以 `zh` 开头时使用中文。公开标识和错误码使用英文。`l`、`x`、`c`、`a`、`t` 分别是 `list`、`extract`、`create`、`add`、`test` 的别名。用 `--` 传递字面文件参数。

使用 `--json` 时，stdout 只输出一个 JSON 对象，字段固定为 schema_version（1）、command、status、error_code、data、summary、warnings。未知大小使用 null，包括共享压缩 TAR 流的子项；原始 DEB ar 成员保留精确压缩尺寸。列表 data 包含 format 和 entries；每条保留 id、path、display_name、size、packed_size、method、effective_method、directory、link、payload_supported、encrypted、warning。path 是冻结的有效名称，异常或未解析名称为 null；display_name 只用于转义展示。任务 summary 包含实际读取、解码、校验、提交、跳过、目录与分卷计数，并保留清理警告及不确定结果。

对 WinZip AES 条目，method 保留 ZIP 头部的方法号。effective_method 提供可识别的实际压缩方法号，没有独立内层方法时为 null。

进度、错误和交互提示写入 stderr。JSON、非终端或 `--non-interactive` 禁止询问，缺少密码或冲突决定时取消等待中的任务，等待清理后返回 interaction_required。退出码为 0（成功或明确交接）、1（失败、部分完成或清理警告）、2（参数错误）、3（缺少交互、授权或安装条件）、130（已确认取消）。显式 skip 是已执行的策略，跳过数量仍单独报告。取消未被接纳且提交已完成时保留真实完成结果。

## 归档行为

`search` 在每个文本文件中查找首个匹配项，按原文匹配，区分大小写。用 `--in` 限定目录，`--filter` 筛选文件，`--depth` 指定嵌套层数（0 至 8，默认 0）。JSON 中行号从 1 开始，列偏移从 0 开始，按 UTF-16 码元计算。`duplicates` 按核实后的内容分组，不修改文件。检查不完整时返回 1。

`sync ARCHIVE DIRECTORY` 默认预演将本地目录中的内容同步到已有压缩文件。写入需加 `--apply`，覆盖有变化的文件还需 `--overwrite`。默认保留压缩文件中独有的文件。如需删除，先用 `--mirror` 预演，再用 `--apply --mirror --delete` 执行。缺少授权返回 3。执行时用 `--proof` 传入预演的 `data.proof`，计划发生变化时会拒绝写入。

`search`、`duplicates`、`sync`、`find`、`diff` 和 `analyze` 支持 `--json` 或 `--jsonl`。后者将 `data` 下各个顶层数组的元素逐条输出，`type` 为数组名。即使结果为空，末行仍输出含 `exit_code` 的 `summary` 记录。此模式下，未生成报告的错误写入 `stderr`。

`diff`按基准、新版的顺序比较文件，其中一侧可以是目录。`--exact` 读取配对文件，`--text` 额外显示限量的文本差异，`--extract-to` 先精确比对再从第二个压缩包提取。读取失败时退出码为 1，不执行提取。每侧最多 20,000 个文件，路径和显示名共限 4 MiB。精确读取每个文件最多 64 MiB，每次比较双方合计最多 512 MiB。

`analyze`只分析普通文件的索引元数据。JSON 的 `data` 与桌面导出报告一致。`ratio_percent` 是压缩大小占原始大小的百分比。缺失值、无法分摊的共享压缩大小和分母为零的压缩率均为 `null`。每项排行最多列出 20 个文件或分组。目录和类型各保留最多 8192 个不同的标签，标签总长度各限 4 MiB。超出限制或未上榜的分组计入 `other`。

`find` 与桌面端共用搜索规则。`--in` 限定压缩包中的目录，`--offset` 和 `--limit` 对命中结果分页。重名时用 `id` 区分。`find` 支持通配符，`extract` 仍按精确路径选择。 [高级搜索与快速筛选](../user-guide/browse.md)

`list` 返回物理记录并保留重名条目。`extract` 接受完整、精确、区分大小写的有效压缩包中的路径，使用正斜杠。目录递归展开，保留根目录下的层级。精确重名返回 `ambiguous_member`。可用 `--entry-id` 传入 `list` 返回的数字 ID（从 1 开始），选择多个 ID 时重复该参数。无法解析指定路径或 ID 时，会在创建目标目录前失败。当前不支持从 stdin 读取整个归档，或将解压内容写到 stdout。

指定 `--limit` 或 `--offset` 均启用分页。偏移量从 0 开始，最大为 1,000,000。只指定 `--limit` 时从 0 开始，只指定 `--offset` 时每页最多返回 128 条。`--limit` 的取值为 1～4,096。JSON 的 `data` 包含 `offset`、`total` 和可为空的 `next_offset`，`summary.entries` 是实际返回的行数。普通单文件 ZIP／ZIP64 可索引一百万条，未分页的列举在总量超过十万条时失败。两种模式下，序列化后的 JSON 行与格式化文本合计均限 16 MiB。超限返回 `resource_limit`，不返回部分结果。分页不改变物理 ID，详见[大归档索引](large-index.md)。

extract 默认输出到当前目录，`-C` 指定缺失目录时，从最近已存在的安全父目录逐级获得授权，不使用无条件递归建目录。目标、源身份、链接、Unicode／大小写碰撞、暂存、校验及提交继续遵守[安全解压](zip-safe-extraction.md)和[文件名编码](filename-encoding.md)。解压默认在重名时使用新名称，`--conflict ask|skip|rename|overwrite` 显式选择策略。`--allow-high-ratio` 只确认高压缩比，不取消硬资源限制。

`create` 按输出[后缀](format-registry.md)选择创建配置，要求目标父目录已经存在。`--level store|fast|normal|best` 按所选配置校验。普通 TAR 和 ISO 可省略级别，或显式使用 `store`。LHA（`.lzh` 或 `.lha`）的 `fast`、`normal`、`best` 对应 LH5 的 1、6、9 级。ZIP 和 7z 支持 `--encrypt`、`--volume-size`。7z 还可按配置使用 `--encrypt-names`、`--solid`。分卷大小接受正整数字节数，或带 `KiB`、`MiB`、`GiB` 后缀的值。不适用于所选配置的参数会在写入前被拒绝。

ZIP 默认使用 Deflate。选择 **ZIP (Zstandard)** 或指定 `--method zstd` 可使用方法 93，接收方需要支持该方法的解压工具。ZIP 自解压仅支持 Store 和 Deflate。

每条[创建排除规则](zip-creation.md)使用一个 `--exclude`。给模式加引号，避免命令行提前展开。无效规则返回 `invalid_exclusion`。

```sh
xdzip create project.zip project --exclude "*.tmp" --exclude "cache/" --json
```

密码只通过终端隐藏输入或 `--password-stdin` 的一行 UTF-8 输入传递，移除行结束符但不裁剪密码本身。创建交互加密包时确认两次。拒绝明文密码参数，不读取密码环境变量，不写设置或日志。密码长度与归零规则沿用[密码契约](password-extraction.md)和[创建契约](zip-creation.md)。

`add` 提交宿主更新，默认写入压缩包中的根目录。`--into` 按压缩包中的相对名称选择已有的安全目录。压缩包中的路径完全重名时，添加会报错。移动文件是桌面操作。CLI 复用[归档修改](archive-transfers.md)的格式与记录限制，以及输入保护、临时重建和最终替换流程。`test` 检查整包，不写出归档条目。检查成功后，JSON 的 `data.check_kind` 报告实际检查强度，见[完整性检查](archive-checking.md)。

交互终端中的 `test` 会显示校验进度。JSON 的 `summary.physical_records` 表示全部物理记录数，包括显式目录和同名记录。`summary.verified_records` 只统计已完成校验的记录，失败或取消时也保留实际数量。`summary.verified_files` 不计目录。

每次 CLI 操作拥有独立运行时，不加入桌面浏览会话。Ctrl+C／终止信号请求协作取消，等待任务终态、清理和运行时 join；先前已提交的文件保留。共享服务的 submit_wait 仅串行获得短状态锁，不等待队列容量，不改变 GUI 的非阻塞准入。Catalog 每页最多 128 个物理条目，SelectMembers 的数量和名称预算沿用既有上限，所有请求绑定不可变会话身份。

## 构建与命令安装

```sh
python3 scripts/cli.py build
python3 scripts/cli.py test
python3 scripts/cli.py package --output build/package/cli
build/cli/bin/xdzip --help
```

该入口使用仓库锁定的 Rust、CMake、平台 C++ 工具链及现有隔离 worker，无需安装 Qt。Windows 打包还需通过既有 prepare-windows-runtime.py 准备固定、附带原许可的 app-local VC++ 运行库。Qt 的统一构建入口也构建 CLI 并放入私有 cli 目录，GUI 可执行文件、应用图标与关联入口不改名。

macOS 的内置 CLI 可执行文件位于 `Contents/Helpers/cli/`，普通上下文 JSON 位于 `Contents/Resources/xdzip-cli-context.json`，由应用资源签名封装。CLI 只在固定的 Contents／Helpers／cli 布局查找该资源，继续核对 schema、desktop kind 与固定 GUI 相对路径；缺少标记按便携身份处理，非法标记拒绝。重复构建清除 Helpers 下的旧生成标记，不能通过放宽签名验证解决布局错误。

新的桌面包在上下文中增加 `worker_relative`，内置 CLI 与桌面共享一个格式工作进程。只接受固定平台相对路径：Windows 为桌面旁的工作进程，macOS 为 `Contents/MacOS/xdzip-native-codec`，Linux 为构建目录旁或部署目录 `bin/` 中的工作进程。目标缺失、为链接或路径不符时拒绝上下文，不搜索 PATH 或其他副本。旧上下文没有该字段时，以及独立或管理式 CLI 包，保留原有的同目录查找。显式开发环境覆盖仍优先。使用 `scripts/check-cli.py --default-worker` 验证部署后的实际查找，普通测试路径覆盖不能替代该检查。

独立包展开后运行 bin/xdzip，Windows 加 .exe。运行 `bin/xdzip setup` 显式安装用户级稳定入口及版本化运行目录。Unix 默认入口为 ~/.local/bin，Windows 默认位于用户 LocalAppData 下的 xdzip/cli/bin；管理目录使用平台用户数据位置。--bin-dir 和 --install-dir 可显式指定位置。用户自行将目录加入 PATH，工具不修改 Shell 启动文件。已有入口或登记文件一律拒绝覆盖。

管理式身份要求有效的 installation.json；目录恰好名为 versions 而没有登记文件时仍视为便携运行。

Windows 撤销正在运行的启动器时，将哈希仍匹配的自有副本移到同一命令目录的私有 .xdzip-retired 子目录，入口立即撤销，结果记录 retained_launcher。后续显式 setup 只按有界回执回收哈希仍匹配且已退出的副本，修改过的文件保留并拒绝覆盖；保留版本目录中的 CLI 可重新执行 setup 恢复入口。

版本身份的 distribution 区分 source 与 release。普通源码构建即使使用 Release 配置并保持干净，也只保留检查与下载；只有专用 Release 管线标记的发行身份、有效管理式安装和受信目标签名共同满足时才自动替换。

桌面安装器的 Windows PATH 选项默认不勾选，并拒绝与其他 xdzip 命令冲突。Mac/Linux 可运行桌面包私有 CLI 的 setup；它只登记桌面安装内的 CLI，不复制出独立可升级核心。`setup --remove` 只删除经哈希确认、属于本工具的入口和登记文件。版本目录及恢复资料保留，不删除用户输入或仍可能被进程使用的运行目录。

稳定启动器不经过 Shell 转义，在 Unix exec 实际 CLI，在 Windows 等待控制台子进程并转发取消及退出码。当前运行目录由原子 current.json 指针选择；初次安装、新版自检或文件提交失败不能产生已安装成功的结果。

## 更新、桌面交接与恢复

update 针对当前安装，独立 CLI 只升级 CLI，桌面版自带的 CLI 更新整套桌面版。--check 查询，--download 下载并验证，默认确认后安装，--status 核对回执和实际身份。--yes 只确认本次更新，不替代系统授权。便携、dirty、源码或身份不明构建只允许检查和下载；独立自动替换要求管理式、干净 Release 安装。

CLI 使用固定公开 GitHub Releases、渠道与单调 build 规则。CLI 三平台资产使用单独的 cli-release.json 与 cli-release.json.sig，内置公钥验证原始字节，再检查大小与 SHA-256。缺签名或未受信密钥只提供人工获取信息，错误签名明确失败。桌面六包 release.json 不加入 CLI 条目，旧客户端继续使用原协议。

在 Windows 上，`xdzip update --download --output` 可以保存到具有共享写入权限的本地 NTFS 普通目录。XDZip 验证下载包后再发布包、清单和签名。三个文件名中有任何一个已被占用时，下载会保留已有文件。 在 macOS 上，显式下载也可以保存到符合条件的[本地 APFS 共享目录](zip-safe-extraction.md#macos-shared-output)。

网络使用系统证书，默认读取标准代理环境变量，--proxy 选择无凭据 HTTP／SOCKS5，--no-proxy 直连，--mirror 选择无凭据、无查询和片段的 HTTPS 前缀。原始 GitHub 地址、重定向主机、响应大小、超时和下载预算继续有界。网络、TLS、离线、限流与无兼容新版本分别报告，不自动轮询或重试。

独立更新在用户拥有的私有目录暂存，以同一归档运行时安全解包，验证完整固定文件清单及每文件摘要，核对产品、组件、本机平台架构和签名清单渠道，运行新版 --version-json 自检后才切换版本指针。事务互斥，回执绑定目标身份；失败保持原指针或明确进入恢复状态，不伪造自动回滚。

桌面检查与下载只查询主程序的无 GUI 安装身份入口，不创建 QApplication 或消费安装回执。安装意图通过原有同用户单实例通道传递，只接受有界请求目录和候选版本；不接受任意命令、包文件或信任根。请求／结果文件复用 Rust 原生目录授权与安全提交。桌面控制器独立重新检查并核对候选，复用关于页、安装器、Sparkle 与全部任务 join 屏障。桌面 CLI 任务也持有安装占用保护，安装不能破坏它们。

终端收到 accepted 仅报告 handed_off。实际安装与恢复由桌面回执和实际运行身份判断，不能把下载或交接记为 installed。无交互模式拒绝需要图形界面或系统授权的桌面安装。安装安全及原生验收边界见[更新契约](software-update.md)。

`.iso` 配置以固定的 0 级创建无压缩 ISO9660/Joliet 数据映像，可省略 `--level` 或使用 `--level store`。Windows x64 的 `.sfx.exe` 配置使用随包部署的相邻 `xdzip-sfx.exe` 封装 Store 或 Deflate ZIP，拒绝加密、固实和分卷。详见 [ISO 创建](iso-creation.md)与[自有 SFX 创建](sfx-creation.md)。

UDF 1.02 单卷数据映像，单个文件小于 4 GiB。名称最多 127 个 UCS-2 字符，且 UTF-8 编码不超过 255 字节。不支持启动映像。只有符合 XDZip ISO9660/Joliet 数据布局的 ISO 映像可以修改。其他 ISO 映像和已有的 UDF 映像保持只读。

## 文件摘要与校验清单

默认使用 SHA-256。CRC32 使用 SFV 格式，其余算法使用十六进制摘要、两个空格和相对路径。单个目录按该目录为根，多个输入保留各自名称。验证时可指定一个本地根目录。清单必须为 UTF-8，禁止绝对路径、上级目录、链接和重复名称。缺失或不匹配返回 1。清单只写入新文件。创建时清单与压缩包一起提交，不支持覆盖已有文件。

```text
xdzip hash -a sha256 -o SHA256SUMS photos
xdzip hash --check SHA256SUMS photos
xdzip hash --archive backup.zip --member docs/ -a crc32 -o docs.sfv
xdzip hash --archive backup.zip --check docs.sfv
xdzip create backup.zip docs --sha256
```

`--algorithm` / `-a`  `crc32`, `md5`, `sha1`, `sha256`, `sha512`, `blake3`

在桌面版的文件校验窗口选择识别到的清单并开始验证。同目录清单只校验当前压缩包。压缩包中的清单以清单所在目录为基准，只校验列出的文件。摘要一致无法证明来源可信。

## 压缩包恢复

7z 和 RAR 需要索引可读。只有长度和 CRC-32 均匹配的未加密普通文件才能导出。固实压缩中，前面的损坏可能影响后续文件。TAR 只报告首处损坏前可读的记录，缺少逐文件校验依据，因此不导出文件。

`offset` = `null` (7z, RAR, TAR).

不带 `-C` 时只读扫描。使用 `-C` 指定已有目录，有可恢复文件时才新建独立的 `Recovered` 文件夹。取消时保留已提交的文件。无文件可恢复或写入失败时退出码为 1。执行成功时也应检查每项结果。

`data.entries[]` — `offset`, `name`, `size`, `status` (`verified`, `unverified`, `failed`), `reason`, `output`.

`summary` — `verified`, `unverified`, `failed`, `exported`, `write_failed`.

[ZIP 恢复](zip-safe-extraction.md)

`volumes` 默认合并为单卷。使用 `--volume-size` 指定新分卷大小，最多生成 1024 卷，总大小不超过 24 GiB。用 `-C` 选择已有目录，用 `--source-password-stdin` 读取密码。重名时自动改名。批量转换和分卷操作均按来源卷组去重。

`add`, `delete`, `rename` (`--save-as`) 指定不含卷号的新名称。`--conflict overwrite` 仅替换副本中的同名文件，不能覆盖已有卷组。 至少需要两卷，从 .001 连续编号，除末卷可更短外，每卷等长。保留原卷大小和受支持的加密设置。写入前校验所有原始文件，重建后解码全部内容并逐卷读回。先发布末卷，最后发布首卷。目标已有同名分卷时拒绝写入。

## 条目修改与管道

`rename` 在原目录内改名，新名称不能含路径。`delete` 可一次删除同一目录下的多个条目，删除目录会同时删除其内容。仅限支持修改的压缩文件。请使用精确路径或 `--entry-id`，重名或校验失败时保留原文件。

```sh
xdzip rename sample.zip docs/notes.txt readme.txt
xdzip delete sample.zip docs/readme.txt
xdzip list sample.zip --include "*.txt" --exclude "temp/" --jsonl
```

`list`、`extract` 和 `convert` 支持重复使用 `--include` 和 `--exclude`，区分大小写，排除优先。单个星号匹配名称，两个星号匹配多层目录。筛选输出只处理匹配文件，不能同时指定精确条目，无匹配时不会写出文件。

`list`、`find`、`search`、`duplicates`、`test`、`analyze` 和 `extract` 用 `-` 读取标准输入。`create` 和 `add` 用 `--stdin-name` 指定输入文件名。输入最多 24 GiB，需要临时空间，不能与密码共用标准输入。`extract --stdout` 只接受一个普通文件，`create -` 需要 `--format`。校验通过后才输出二进制，诊断写入 `stderr`。流式输出不能和 `--json` 同用。

```sh
xdzip create - --format zip --stdin-name data.bin < data.bin > data.zip
xdzip extract - data.bin --stdout < data.zip > restored.bin
xdzip batch jobs.jsonl --fail-fast
```

`list --jsonl` 每个条目输出一行。`batch` 从文件或标准输入逐行读取 JSON 字符串数组，不执行 Shell 命令。每行最多 1 MiB。任务按顺序独立提交，禁用交互、嵌套批处理及占用管道的子命令。结果包含行号 `line` 和退出码 `exit_code`。全部成功返回 0，部分失败返回 1，`--fail-fast` 在首次失败时返回该任务的退出码。取消返回 130。

```jsonl
["list","data.zip","--include","*.bin"]
["test","data.zip"]
```
