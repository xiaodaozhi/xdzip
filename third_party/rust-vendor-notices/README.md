# Rust vendor 源码的补充许可材料

此目录保存锁定 vendor 源码包在上游固定提交中的许可或作者声明原文，用于为缺少常见名称独立通知文件的包生成逐包索引。包版本、上游提交、原文路径及 SHA-256／Git blob 摘要见 `scripts/rust-vendor-notice-sources.json`。

`r-efi/AUTHORS` 与所交付 `r-efi 6.0.0` 依赖库中的同名文件完全一致。`bytecode-alliance/` 中三份原文同时与固定的 `wasi-rs` 和 `wasm-tools` 提交逐字节一致；索引保留两个项目各自的上游地址。原始 Cargo vendor 文件不被修改。

`alloc-stdlib/LICENSE` 来自该依赖锁定提交的仓库根目录。发布的 0.2.4 子目录没有单独的许可证文件。

这些文件保留上游许可选项，并不宣称每个包都参与了某个平台的运行程序，也不替代实际使用范围、具体许可选择及发行义务复核。

English: These pinned upstream notices supplement source-distributed Cargo vendor packages whose crate archives lack conventionally named notice files. The source index binds each package and upstream revision to exact hashes. The texts preserve upstream license alternatives and do not establish runtime linkage or release approval.
