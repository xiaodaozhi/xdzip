# Extract all or selected files

English | [简体中文](../zh-CN/user-guide/extract.md) | [繁體中文](../zh-TW/user-guide/extract.md) | [日本語](../ja-JP/user-guide/extract.md) | [한국어](../ko-KR/user-guide/extract.md) | [Français](../fr-FR/user-guide/extract.md) | [Deutsch](../de-DE/user-guide/extract.md) | [Español](../es-ES/user-guide/extract.md) | [Português (Brasil)](../pt-BR/user-guide/extract.md) | [Русский](../ru-RU/user-guide/extract.md)

## From the archive window

1. Open the archive. The main toolbar button extracts the current selection when you have one, or the whole archive when nothing is selected. Use the arrow next to the button to explicitly choose **Extract all** or **Extract selected**.
2. Confirm the scope and choose a writable destination. Select the option to create an archive-named folder if you want one and the option is available.
3. Choose a conflict policy. **Ask what to do** pauses for a decision, **Skip existing files** keeps the existing file, **Rename and keep both versions** saves a separate file, and **Overwrite existing files** replaces an eligible file after verification.
4. Start extraction and check the task result. A failure or cancellation can leave earlier files in place. Use the result details to identify what remains before retrying. [Checks, tasks and results](checks-and-tasks.md)

In the extraction window, choose **Manage** to save, update or delete up to 24 named presets. Include or exclude file extensions and preview again after switching presets. Paths, passwords and capacity approvals are never saved. Only successful runs with output and no skipped files can open a folder, locate a file, play a sound or close an unmodified source tab. Batch actions run once.

With no selection, preview the entire archive. You can also select files and folders, including implicit folders. The expanded scope is limited to 100,000 records. Choose a destination and output rules in the extraction window. Click **Preview** to review projected paths, conflicts, skipped and blocked entries. Preview creates no folders or files.

Exclude extensions, replace existing files only or add missing files only. Remove leading folders or use a single folder. Entries with no remaining components are skipped. Flat output omits empty folders. The estimate includes the full size of replacements and excludes filesystem overhead. Unavailable values appear as unknown. Extraction rechecks the source, destination and conflicts. Changes or interactive decisions can affect final paths. Custom output rules do not restore links. [Preflight and extraction limits](../engineering/extraction-preflight.md)

Large disk-indexed ZIP archives can extract selected regular files within task limits. When the whole archive exceeds the extraction limit, select a smaller group. If the source changes or is replaced, reopen it and make a new selection. [Large archive limits](../engineering/large-index.md)

In the desktop extraction dialog, choose **Preview** or start extraction. Above 8 GiB per file or 20 GiB per task, ZIP and ZIP64 selections without links require a separate confirmation. Review the largest file, total and available space. Allow room for the entire selection, including files that might be skipped. If space is insufficient or unknown, choose another destination. To cancel, go back without confirming.

Confirmation applies once, up to 32 GiB per file and 64 GiB per task. For another attempt, reopen the extraction dialog. Other formats, quick extraction, the CLI, temporary opening, integrity checks and conversion keep their usual limits.
Choose a common or recent folder. Select a recent folder to remove it from history. Private mode does not read or add recent destinations. In Preview, filter by outcome, exclude or restore individual files, and adjust write and conflict rules. Batch previews show totals only. Expand the result details to filter by cause, search paths, locate saved files or copy errors. Filters do not change the retry scope.

## From the file manager

On Windows 11, look under **Show more options** for the classic menu. The Store edition can also show actions in the modern menu. Ubuntu uses the Nautilus extension. On macOS, enable the Finder extension in system settings or use the registered Finder Service. If the menu is unavailable, open the archive in XDZip and extract from its window.

The file-manager menu can extract into each archive's current directory, create a separate directory per archive, use a smart directory, or let you choose a destination. Smart extraction skips the wrapper only when the validated output already contains exactly one top-level folder. A batch shows a result per archive and continues after an individual failure. Cancel to stop later items and request a stop to current work. [File-manager actions and settings](../engineering/shell-actions.md)
