# 同步最新宣传素材

[English](../../engineering/marketing-archive.md) | 简体中文

## 发布素材快照

本地审阅后把完整导出推到 Cloudflare R2 私有桶。Windows 商店 CI 仅读取 R2。Google Drive 可作为人工浏览和备份渠道。三个平台各自维护清单，不把图像、ZIP、密钥或导出目录放进 Git。

在 [R2 控制台](https://dash.cloudflare.com/) 启用 R2，创建默认辖区的私有桶 `xdzip-assets`，保持公开访问关闭。在 R2 概览进入 API Tokens / Manage，按[令牌说明](https://developers.cloudflare.com/r2/api/tokens/)创建两组仅限这个桶的 S3 密钥。本机使用 Object Read & Write，商店发布流程使用 Object Read only。保存账户 ID、两组 Access Key ID 和 Secret Access Key。不要使用全局 API 密钥。

在仓库根目录使用 PowerShell 7 和项目 Python 环境。首次运行 `local` 将读写凭据保存到 Windows 当前用户加密的本地 CLIXML，以后新窗口运行 `load`。其他系统可直接设置进程变量 `R2_ACCOUNT_ID`、`R2_ACCESS_KEY_ID`、`R2_SECRET_ACCESS_KEY`、`R2_BUCKET`。使用 Python 3.11 或更高版本。

```powershell
$python = './build/toolchain/desktop-tools/Scripts/python.exe'
& $python -m pip install --require-hashes --only-binary=:all: -r scripts/store-requirements.txt
./scripts/configure-store.ps1 -Mode local
$source = 'build/store-listing/approved-windows'
& $python scripts/store-assets.py diff --platform windows --input $source
& $python scripts/store-assets.py push --platform windows --input $source
& $python scripts/store-assets.py pull-all --output build/store-listing/restored
```

将 `$source` 改为实际导出目录。`push` 和 `archive` 检查十种语言各自的八张截图、八张宣传图、商店文案、独立底图、功能示意图，以及 `branding/` 下的横幅、图标、海报和方形图。Linux 还必须有共享的 `snap-store/featured-banner.png`。命令按摘要复用相同对象，完整读回新快照的清单及所有文件并校验后，`push` 才条件更新 `latest.json`。若需固定已审核的旧指针，给 `push` 传入 `--expected-latest` 和原快照摘要。默认拒绝文件减少，审阅删除差异后才使用 `--allow-removals`。历史快照继续保留。

如果 Windows 截图审核包缺少品牌与底图，先生成仅含配套图的导出，再把两份已校验的导出合成一份上传包。`prepare` 保留审核包的截图、文案和回执，遇到同路径不同内容的品牌图或底图会停止。

```powershell
node scripts/build-windows-store-assets.cjs --backgrounds-only --output build/store-listing/windows-artwork
& $python scripts/store-assets.py prepare --platform windows --input $source --artwork build/store-listing/windows-artwork --output build/store-listing/windows-complete
```

`pull-all` 把完整素材按平台和语言恢复到同一个新目录，保留所有分类及逐平台的 SHA-256 清单。只取一个平台时，使用 `pull --platform windows --output build/store-listing/windows-restored`。有 `latest.json` 时以它为准，macOS 和 Linux 没有指针时使用最近建立的完整快照。恢复历史或仅包含商店已发布字段的备份时，给 `pull` 加 `--snapshot` 和 64 位摘要。此时按所选快照原样恢复。目标目录必须尚未存在。

只有商店线上文案和旧图时，可执行 `./scripts/configure-store.ps1 -Mode partner`，再运行 `python scripts/store-bootstrap.py --product STORE_PRODUCT_ID --images build/approved --output build/store-listing/approved-windows`。它只读获取线上文案和图注，逐张核对本地宣传图与公开目录原图摘要，并要求全部地区无差异。输出仅用于发布，不能替代原生截图、品牌素材和渲染来源归档。参阅[商店发布](../market/windows/build.md)。

使用 `archive --platform windows --input $source` 可建立独立快照并保留 `latest.json`。`archive`、`push` 和商店初始化共用各平台的 R2 写锁。上传时使用这些入口，避免清理与上传复用同一对象时发生冲突。

## 清理过期素材

`push`、`archive` 或商店初始化成功写入新素材后，会在同一个写锁下检查本次上传的平台，并删除存放至少 30 天且没有被任何快照引用的按摘要存储对象。上传结果会报告清理的对象数和字节数。清理中断时，新快照仍可用，错误信息会指出该快照。可以重新生成清理计划继续处理，也可以等下次上传新素材时再清理。

在本机生成预览可查看具体对象路径、恢复中断的清理，或明确退役历史快照。要退役历史快照，在生成计划时用 `--retire` 逐个指定经确认的 64 位快照摘要。先确认快照已无外部使用者，需要离线留档时先运行 `pull --snapshot`。`latest.json` 指向的快照和按上传时间最新的快照始终保留。退役只删除清单，素材在退役之后才会成为清理候选，仍被任何保留快照引用的对象继续保留。

```powershell
./scripts/configure-store.ps1 -Mode load
$python = './build/toolchain/desktop-tools/Scripts/python.exe'
$plan = 'build/store-listing/macos-retention.json'
& $python scripts/store-asset-retention.py plan --platform macos > $plan
# 审阅计划，需要实际清理时再运行。
& $python scripts/store-asset-retention.py apply --platform macos --plan $plan
```

在预览命令中使用 `--min-age-days` 可调整本次手动计划的保留天数。盘点结果变化或执行中断时，重新生成计划。执行时先取得写锁，复核账户、桶和完整对象清单，并读回确认每项删除。发现无法识别的清单，或快照引用的对象缺失时，停止清理。上传或手动清理前暂停不参与写锁的旧版上传器和其他手动桶写入。上传进程异常结束后，先确认它已停止，再用 `unlock --platform macos --token TOKEN_FROM_LOCK_ERROR` 释放锁。

写锁使用 R2 条件写入。R2 列举操作立即反映删除结果。[R2 条件写入](https://developers.cloudflare.com/r2/api/s3/conditional-operations/)和[一致性模型](https://developers.cloudflare.com/r2/reference/consistency/)。

## 从已发布的 Windows 一览远程初始化

首次填充私有桶时，可用手机浏览器完成配置。只恢复已发布的宣传图、图注和商店管理的文案。保留原始截图、品牌资源和渲染记录的独立备份。日常更新沿用上面的增量同步。

1. 在 GitHub 的 Settings → Environments 创建 `store-assets-init`，部署分支仅允许 `main`。设置环境变量 `R2_BUCKET`，与 `microsoft-store` 指向同一私有桶。发布环境继续使用只读凭据。
2. 在 `store-assets-init` 的 Environment secrets 中添加 `R2_ACCOUNT_ID`、`R2_ACCESS_KEY_ID`、`R2_SECRET_ACCESS_KEY`。使用仅限目标桶的 Object Read & Write 密钥，优先选择短有效期。请勿把密钥填到工作流输入、评论或聊天中。
3. 从已审阅的 Windows 导出取得快照 SHA-256。可用上面的 `diff` 输出中的 `snapshot`。在 Actions 选择 [Initialize Windows Store assets](../../../.github/workflows/windows-store-initialize.yml)，分支选 `main`，在 `snapshot` 输入该摘要。默认只读预演会下载微软原图并校验快照，无需读写密钥。
4. 勾选 `initialize` 再运行。第一个作业核对已发布提交、地区文案和图注。第二个作业使用独立环境，从微软公开目录还原 PNG，核对目标账户、桶名和完整快照摘要，再创建缺失对象并回读每个文件。已有不同快照时停止。相同快照可重复核验。全程不创建或提交商店草稿。
5. 在[商店发布工作流](../../../.github/workflows/windows-store-publish.yml)使用已发布的对应版本、`plan` 和 `latest` 验证零差异。验收后删除 `store-assets-init` 中的三个临时密钥。若专为本次创建了 Cloudflare 令牌，同时在 Cloudflare 撤销它。保留日常发布环境的只读密钥。

## 可选的 Google Drive 备份

将各平台最新的完整导出直接保存到 Google Drive 主账号的 `xdzip/assets/windows/`、`xdzip/assets/macos/` 或 `xdzip/assets/linux/`。保留导出的语言、素材分类目录和文件名，以及截图来源、`manifest.json` 和 `SHA256SUMS.txt`。不要上传 ZIP，也不建立版本目录。仅含底图的导出没有真实截图；包含截图的导出也可能只覆盖部分语言。生成和采集方法见 [Windows 截图指南](../market/windows/capture.md)及 [macOS、Linux 指南](platform-marketing.md)。

本地导出不会连接 Drive。同步时使用已连接的 Google Drive 应用和指定账号，逐个平台操作：

1. 完整列出目标文件夹树及所有分页，在 `build/` 保存 JSON 清单，其 `files` 数组的每项包括相对于平台目录的 `path` 和实际读到的 Drive 文件 `id`。同一文件夹内有重名时停止处理。如已有上次完成的 `manifest.json`，将其下载到 `build/`。不要从文件名猜测 ID。
2. 用实际导出目录、云端清单和上次清单生成计划：

   ```sh
   python3 scripts/plan-marketing-sync.py --platform macos --input build/macos-marketing --remote-inventory build/drive-inventory.json --previous-manifest build/previous-manifest.json > build/marketing-sync-plan.json
   ```

   平台文件夹为空时省略 `--previous-manifest`。命令按 SHA-256 清单校验导出，并拒绝覆盖上次清单未登记的同路径文件；输出所需目录及 `create`、`update`、`trash` 操作，本身不会上传或删除。
3. 创建缺失目录，先创建素材文件或使用已核对的文件 ID 原位更新，避免同名副本。全部素材上传成功后，把上次清单登记但本次已不存在的文件移入回收站，保留其他文件。最后依次更新 `manifest.json`、`SHA256SUMS.txt`。中途失败时停止，重新列出受影响目录，根据实际状态继续，不盲目重复创建。
4. 列出受影响的每个目录，对照导出核对文件名、文件 ID 和大小，并读回清单与校验文本。连接器提供云端摘要时再核对摘要。Drive 的多文件更新不是原子操作，运行过程中可能看到部分更新；素材操作结束后才更新最终清单。文件大小检查不能证明云端摘要一致。

后续同步包含截图的素材时，先确认输入是预期的完整最新导出：上次清单中存在而本次缺少的文件会被移除。不要将生成素材或 Drive 清单提交到 Git。运行 `python3 scripts/test-plan-marketing-sync.py` 可定向检查同步计划。
