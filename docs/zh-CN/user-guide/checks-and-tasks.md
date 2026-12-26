# 检查压缩包与管理任务

[English](../../user-guide/checks-and-tasks.md) | 简体中文 | [繁體中文](../../zh-TW/user-guide/checks-and-tasks.md) | [日本語](../../ja-JP/user-guide/checks-and-tasks.md) | [한국어](../../ko-KR/user-guide/checks-and-tasks.md) | [Français](../../fr-FR/user-guide/checks-and-tasks.md) | [Deutsch](../../de-DE/user-guide/checks-and-tasks.md) | [Español](../../es-ES/user-guide/checks-and-tasks.md) | [Português (Brasil)](../../pt-BR/user-guide/checks-and-tasks.md) | [Русский](../../ru-RU/user-guide/checks-and-tasks.md)

## 测试压缩包

1. 打开压缩包，在工具栏选择“测试”。
2. 如有密码提示，按需输入后等待结果。检查读取符合条件的内容，不写出解压文件。
3. 若检查失败，查看显示的原因和相关条目。部分格式支持校验和或认证，另一些只检查结构和可读性。通过结果仅覆盖该格式能验证的内容。[完整性检查规则](../engineering/archive-checking.md)

使用磁盘索引的 ZIP 支持整包测试，也可在任务限额内解压所选普通文件。此类压缩文件仍不支持修改。[大归档限制](../engineering/large-index.md)与[格式支持](../../../README.zh-CN.md#格式支持)。

通过文件选择器或命令行打开安装程序后，可以浏览、检查和解压受支持的 NSIS 3 Unicode 安装包中的普通文件。XDZip 不运行安装程序。检查时会验证安装包中已有的 CRC。如果只列出 [`NSIS/firstheader`](../engineering/wim-msi-installer-format-sources.md#nsis-与其他-sfx)，说明只识别到了头部，无法解压安装文件。

## 进度、取消与结果

通过任务菜单可以回到正在执行的操作或查看结果。关闭压缩包标签页不会终止后台任务。出现密码或重名窗口时，操作可能需要你的决定才能继续。

在任务窗口选择“取消”以请求停止，并等待最终状态。已保存文件可能保留。展开结果详情，区分已完成、已跳过和未完成的条目，再结合数量和原因决定重试范围。清除已完成的历史记录只移除对应任务入口，磁盘中的文件会保留。[任务窗口说明](../ux/task-windows.md)

从任务菜单打开排队中的任务，可以查看位置和等待原因，选择“上移”或“下移”调整顺序，也可以在开始前取消。显示“暂停”时，点击后任务会在下一个安全位置停下。选择“继续”或取消该任务后，后续任务才能执行。只有总量已知且已测得足够进度时，才会显示预计剩余时间。

## 重试解压

解压失败或取消后，保持压缩包打开。在结果窗口点**重试**可继续解压到原位置，也可以先点**更改位置**。只处理未完成的条目，已经写入的文件不会重新写入或移动，已跳过的条目仍会跳过。批量解压时只重试失败的压缩包。
