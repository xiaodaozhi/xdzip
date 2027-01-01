# Create and modify archives

English | [简体中文](../zh-CN/user-guide/create-and-modify.md) | [繁體中文](../zh-TW/user-guide/create-and-modify.md) | [日本語](../ja-JP/user-guide/create-and-modify.md) | [한국어](../ko-KR/user-guide/create-and-modify.md) | [Français](../fr-FR/user-guide/create-and-modify.md) | [Deutsch](../de-DE/user-guide/create-and-modify.md) | [Español](../es-ES/user-guide/create-and-modify.md) | [Português (Brasil)](../pt-BR/user-guide/create-and-modify.md) | [Русский](../ru-RU/user-guide/create-and-modify.md)

## Copy files and folders between archives

Open both archives in the same XDZip instance. Copy the selected files or folders, switch to the other tab or window and paste in the destination folder. You can also drag the selection onto a tab or onto the file list, a folder or the directory tree in another window. Check the destination and conflict policy, then click **Copy**. Matching folders merge. For files, choose to ask, skip, rename or overwrite. The source is preserved. Enter the source password when prompted.

## Create an archive

1. Open the creation window from the welcome page or the New command. Add files or folders and review the input list.
2. Set the output name and location. Choose a format and one of its available compression settings. ZIP is a common choice for sharing. Use the [format table](../../README.md#format-support) to check creation options. A single-file stream such as GZIP takes one regular file.
3. ZIP and 7z offer encryption and split volumes where the selected options allow them. For a data disc image, select ISO. For a self-extracting ZIP, use the Windows x64 SFX profile. Start the operation and check the task result for the files actually saved. [Passwords and volumes](passwords-and-volumes.md)
4. If you have to cancel or retry, check the result first. An archive being built is staged before the finished result is published.

## Convert or save a selection

In **More**, choose **Convert archive**, or convert the open archives in this window together. To save part of an archive, select files or folders and right-click **Save selection as archive**. Choose the destination, format and compression options. Set encryption and volumes again if needed. Each output is independent. Originals and empty folders are kept, but comments, permissions and time precision may be lost.

## Presets and exclusions

In compression options, choose **Manage**, enter a preset name and save. Pick it again after restarting, update it by name or delete it. Presets store format, level, volume size, encryption options, solid mode, naming and exclusions. Choose a manual name, the first item’s name or that name with the date. Enter the password each time. Presets omit passwords, input and destination paths and the actual output name.

Separate rules with semicolons, for example `*.tmp; cache/; **/build/*.o`. Check the finished archive for the actual contents.

Choose **Preview** to review included items, exclusions, matching rules and potentially sensitive names. Checks run locally and use names only. Exclude an item to rescan, or restore it from the excluded list. Review again after changing inputs or rules. Only manual rules apply by default. Optionally use nested `.gitignore` files or enter a rules filename in each selected root.

Create separate archives to get one output per source. Name templates accept `{name}`, `{dir}`, `{date}`, `{time}` and `{n:03}` for the source name, parent, date, time and a three-digit sequence. Save the template in a preset. Add a sequence to avoid duplicates. Cancellation keeps completed outputs and retry skips them. Choose a part size for ZIP and 7z. Estimates use uncompressed sizes, while repartitioning uses the existing stream.

Check the files, destination, format and level. Expand Advanced options for volumes, naming, exclusions or encryption. To rename or copy a preset, select it in the manager and enter a new name. You can reorder presets and choose a default. Deleting the default restores the built-in preset.

Search paths in the preview or select a folder name to narrow the scope. Check multiple items to exclude them or restore them from Manually excluded. Edit the matching rule to restore rule-based exclusions. For separate archives, use the output names to distinguish sources. Results show input and output sizes, space saved or added, ratio and elapsed time.

## Add, replace or move files

Open an eligible ZIP/ZIPX, 7z, LHA/LZH, TAR or compressed TAR archive and navigate to the destination folder inside it. Drop local files or folders onto the list or grid, then review and confirm the addition. An exact archive path match stops the addition and preserves the original archive. To move an existing entry, drag it to another folder inside the same archive and confirm. Dragging outside exports a copy. [Drag-and-drop behavior by platform](../engineering/archive-transfers.md)

Before you choose Add, review the source paths under Name conflicts. The list shows names already taken at the destination, duplicate names in your selection and paths occupied by folders. Remove the affected items or rename them locally and select them again. Use Check again after fixing an unavailable source. Names that differ only in case or Unicode spelling can coexist if the format supports them.

Creation and addition omit `.DS_Store` files and `__MACOSX` and `_MACOSX` directories. Archive modification depends on the format, contents and source. Encrypted, split and disk-indexed archives cannot be edited through the normal modification flow. When editing is unavailable, extract to a new folder and create a new archive. [Modification and drag-and-drop rules](../engineering/archive-transfers.md)

Open a complete numbered ZIP or 7z set and choose **Manage volumes** under **More**. Add files to the root, optionally replacing matching files. For deletion, select entries before opening the dialog. Review the action and new name, then choose **Save a copy**. Eligible numbered archives can be edited as a new set while the original stays read-only.


## Rename or delete entries

In a regular folder of an editable archive, right-click a file or folder in the list or grid. Right-clicking a selected item keeps the selection. Right-clicking an unselected item selects it alone.

- Right-click empty space in a folder to create a folder or blank text file. Select several entries to preview literal or regex replacements, prefixes and suffixes, numbering in display order or case changes. Renaming a folder updates all descendant paths.
- **Delete** accepts one or more selected items. Review the name or selection count before confirming. Deleting a folder also deletes its contents. After deleting every item at the archive root, the archive remains available as an empty archive. Use a compound TAR extension such as `.tar.xz` for an archive whose empty form would otherwise open as a standalone compressed stream.

Select search results to rename, delete, copy or save them as a new archive. [Archive modification rules](../engineering/archive-transfers.md)

## Manage files

Open **Manage files** under **More**. Invert or replace the selection in the current list, including search results. Try `*.txt`, `type:dir` or `ext:jpg,png`. With the file list focused, use Ctrl+Z and Ctrl+Y to undo and redo. On macOS use Command+Z and Shift+Command+Z.

Duplicate cleanup checks file contents. Keep at least one copy per group, choosing by path or date. Sync reads the local folder and keeps archive-only files by default. Mirroring requires separate deletion confirmation. Only differences are applied, but the entire archive is rebuilt.

Up to 10 steps stay in memory in this tab. Undo is unavailable if both versions together exceed 128 MiB, the source changes externally or history is cleared. New edits clear redo. Cleanup only removes verified idle caches older than 7 days.

Before deleting, choose **Save a copy** to put the selection in a new archive and keep the original unchanged. You can also export a copy before saving text or applying external edits. Check the undo conditions in the prompt. Mirror sync shows separate counts for deletions, replacements and additions. Check both task and history counts before clearing finished tasks. Close the menu to cancel.

After a change, the current tab briefly shows the result in the status bar. Undo is available for a valid saved record. If the archive changes elsewhere, reload or defer. Resolve unsaved edits before reloading. After creation, extraction or renaming fails, choose **Review settings** in the status bar if the selection and settings are still valid. Reenter passwords and verify the destination. For partial extraction, retry only unfinished items from the results.
