# Check archives and manage tasks

English | [简体中文](../zh-CN/user-guide/checks-and-tasks.md) | [繁體中文](../zh-TW/user-guide/checks-and-tasks.md) | [日本語](../ja-JP/user-guide/checks-and-tasks.md) | [한국어](../ko-KR/user-guide/checks-and-tasks.md) | [Français](../fr-FR/user-guide/checks-and-tasks.md) | [Deutsch](../de-DE/user-guide/checks-and-tasks.md) | [Español](../es-ES/user-guide/checks-and-tasks.md) | [Português (Brasil)](../pt-BR/user-guide/checks-and-tasks.md) | [Русский](../ru-RU/user-guide/checks-and-tasks.md)

## Test an archive

1. Open the archive and choose **Test** in the toolbar.
2. Follow any password prompt and wait for the result. The task checks eligible contents without writing extracted files.
3. Review the failure reason and the affected entry, if shown. Some formats provide checksums or authentication, while others check structure and readability. A passed check only covers what the format verifies. [Integrity check behavior](../engineering/archive-checking.md)

You can test an entire disk-indexed ZIP or extract selected regular files within the task limits. Editing remains unavailable. [large archive limits](../engineering/large-index.md) and [format support](../../README.md#format-support).

Open an installer through the file picker or CLI. Browse, check and extract ordinary files from supported NSIS 3 Unicode installers. XDZip checks the installer CRC when present without running the installer. If the only entry is [`NSIS/firstheader`](../engineering/wim-msi-installer-format-sources.md#nsis-and-other-sfx), only the header was recognized and installer files cannot be extracted.

## Progress, cancellation and results

Open the task menu to return to work in progress or view results. Closing an archive tab does not cancel its background task. Password and conflict dialogs may need a response before work can continue.

Choose **Cancel** in the task window to request a stop. Wait until the task reports its final state. Files already committed can remain. Expand the result details to distinguish completed, skipped and unfinished items, then use the displayed counts and reasons when deciding what to retry. Clearing finished history removes its task entries and keeps files on disk. [Task window behavior](../ux/task-windows.md)

Open **Task center** from the task menu at the bottom of the main window. It lists tasks across windows. Closing it leaves them running. Choose 1 to 4 parallel tasks in Task settings. The default is one. Independent tasks may overlap while conflicts and resource limits keep others queued.

After an unexpected exit, expand an interrupted item, check the source and destination, then resume, run again or remove the record. Resume rereads ordinary extractions and compares existing files byte for byte. It writes missing files and stops on differences. Run again asks about conflicts and passwords afresh. Split or nested sources, links, extra allowances, special path mappings and temporary exports cannot resume. Large files are read from the beginning.

Filter history by time and result and export JSON. Keep just this session by default or select 1, 7, 30 or 90 days. Extraction, checking and simple unencrypted creation from files can run again when all parameters are available. Start a new task if inputs or outputs change. Clearing history preserves outputs and interrupted records.

Select history entries in the task center to export or clear just those entries. With nothing selected, both actions use the current filter. To clear all history, show all results and all dates. Check the scope and count before confirming. Tasks that finish during confirmation are kept.

Open a waiting task in the task menu to see its position and why it is waiting. Move it up or down, or cancel it before it starts. When Pause is available, the current task stops at the next safe checkpoint and keeps its place. Choose Resume or cancel it to let later tasks proceed. Remaining time appears only when the total is known and enough progress has been measured.

## Retry an extraction

After an extraction fails or is cancelled, keep the archive open. In the result window, choose **Retry** to continue at the original destination or **Change folder** first. Only unfinished entries are retried. Completed and skipped entries stay where they are. For a batch, only failed archives are retried.
