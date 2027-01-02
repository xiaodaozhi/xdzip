# Browse, select and preview files

English | [简体中文](../zh-CN/user-guide/browse.md) | [繁體中文](../zh-TW/user-guide/browse.md) | [日本語](../ja-JP/user-guide/browse.md) | [한국어](../ko-KR/user-guide/browse.md) | [Français](../fr-FR/user-guide/browse.md) | [Deutsch](../de-DE/user-guide/browse.md) | [Español](../es-ES/user-guide/browse.md) | [Português (Brasil)](../pt-BR/user-guide/browse.md) | [Русский](../ru-RU/user-guide/browse.md)

1. Open an archive. Enter a folder from the directory tree or by double-clicking its row. Use the breadcrumb to go back to a parent folder.
2. Type part of a filename and press Enter. Search covers the current folder and its descendants. Use list or grid view and choose a sort order. Folders stay ahead of files in both directions.
3. Select entries with their checkboxes or use your platform's selection keys. **Select All** applies to the current query, including rows outside the visible view. Check the selection count before extracting.
4. With file properties visible, select one file to see its preview. Hover over the preview and use the refresh icon at the upper right to reload it. If you select several items, the card shows a selection message. Supported text must be UTF-8 or BOM-marked UTF-16 and at most 256 KiB. Images have separate size limits. Static SVG is limited to the supported subset, and HEIC/HEIF is available on macOS. If a preview is unavailable, you can still extract the file when its archive entry supports extraction. [Preview formats and limits](../engineering/content-preview.md)

Select a TTF or OTF file in Properties to change the sample and font size. Slashed boxes mark missing glyphs. For audio or video, choose **View media info** to see available duration, codecs, dimensions, frame rate, sample rate and channels by track. Files never play automatically.

Double-click a file, press Enter, or choose **Open** from its menu. Supported text files, images and PDFs open in their built-in windows by default. Under **Settings / General**, choose separately whether text files, images and PDFs open with the built-in tools or the system. All three viewers offer **Export** and **More / Open with associated application**. The associated application opens a temporary copy of the saved entry. **Save** in the built-in editor replaces the archive entry. Text larger than 16 MiB and text in read-only archives can be browsed and exported. [Temporary opening](../engineering/archive-opening.md)

In the built-in text editor, press Ctrl+G to jump to a line. The footer shows the line, column, encoding and line ending. Use **More** for word wrap, syntax highlighting and JSON formatting. Select `.*` in Find for regular expressions. In replacements, `$1` inserts the first group and `$$` inserts a dollar sign.

In More, choose Go to timestamp and enter `12:34:56` or `2026-03-21 12:34:56` for the first match. You can return to the previous position. Highlight up to eight keywords of 64 characters each, separated by semicolons. Apply an empty field to clear. Hex view finds bytes such as `50 4B` across pages and accepts zero-based offsets such as `16` or `0x10`. Select one to eight bytes to see unsigned little-endian (LE) and big-endian (BE) values. Copy preserves byte order.

If text looks wrong, choose **Reopen with encoding** before editing. **Save with encoding** changes the draft’s output encoding. **Review changes** compares the draft with saved text. **Hex view** shows the saved bytes. If conversion would lose data, choose UTF-8. For unsupported files, open the hex view from the context menu.

Click a line number to highlight the entire logical line, including any wrapped text. Click it again to remove the highlight. You can mark multiple lines, including in read-only files. Line highlights can appear alongside search matches and are cleared when the editor window closes.

For a single open, right-click the file and choose **Open with / Open with built-in viewer** or **Open with / Open with associated application**.

Archives open in tabs by default. Change the setting to open them in separate windows. An ordinary single-file ZIP/ZIP64 can index up to one million physical records. Large indexes load rows on demand. You can test an entire disk-indexed ZIP or extract selected regular files within the task limits. Editing remains unavailable. [Large archive limits](../engineering/large-index.md)

Use Alt+Left or Alt+Right in the viewer to follow the current list in order, skipping other file types. Save edits first. In More, you can enable or disable remembering the cursor, reading position and word wrap, or clear all text reading history. Recording is off by default and blocked in private mode. A changed source starts at the beginning. Search matches take priority.

In image, PDF and document previews, use Ctrl++ and Ctrl+- to zoom, Ctrl+1 for actual size, Ctrl+2 to fit width and Ctrl+0 to reset. Text reflows and PDF rendering limits still apply.

After external edits, you can update a writable original only if just the temporary copy changed. If the original changed, export the temporary copy elsewhere.

## Document previews

In Settings, under General, use **Open PDF files** to choose the built-in viewer or the system app. Upgrades keep your previous text file choice until you change either setting independently. Use the bottom bar to turn pages, zoom, rotate or refresh. The title bar’s More menu offers single pages, continuous reading and plain text. Find supports case sensitivity, whole words and regular expressions. PDFs are read-only.

Open a PDF in the built-in viewer to read static pages, zoom, rotate or search the text layer. Scans have no searchable text without a text layer. PDF actions and scripts do not run. Export preserves the original file.

In the text editor, select **Preview** to browse Markdown headings, filter CSV or TSV records, or expand JSON or XML nodes and copy paths. Return to the source to edit your draft. Markdown images must use relative paths within the same archive.

## Search and filter entries

Click the arrow by the magnifier for a quick filter or choose **Add condition**. Edit the highlighted value and press Enter. Save up to 12 applied filters locally. To remove one, apply it and choose **Remove this filter**.

Search includes the current folder and its descendants. Plain text matches part of the path, ignoring case. Use `*` for any sequence and `?` for one character. A pattern containing `/` matches the full path. Combine conditions with spaces, quote phrases and use `-` to exclude. Prefix a literal search with `literal:`.

```text
ext:jpg,png size:>=1M -draft
*.txt date:2025-01-01..2025-12-31
type:file encrypted:yes -warning:yes
method:store size:1K..10M
```

Use integer sizes in bytes or binary `K`, `M`, `G`. Dates use the displayed calendar day. Ranges include both ends. Unknown values do not match a size or date test. `method:store` selects effective method 0.

Right-click a result and choose **Open containing folder**. **Back to results** restores the search, sort and exact file, including duplicate names. With nothing selected, **Extract matches** and quick extraction use matching files only. A folder hit does not add its descendants.

Pause typing to filter names or press Enter to search immediately. Open the menu beside the magnifier. Active conditions appear at the top. Click a condition to select its original text for editing or use the adjacent close button to remove it.

Choose **Full-text search** in the search menu to combine case-sensitive text with existing filters. Select the current folder, open tabs, archives directly in a local folder, or the selection. Optionally set a nesting depth. Case matching is on by default. You can also match whole words or regular expressions. Browse results during the scan, expand the match count and double-click a snippet to select it. Returning restores the tab’s filters and position. Leave the content blank to match metadata only. **Export file list** reruns the current criteria. Choose source, paths, size and SHA-256, then save as CSV, JSON, TXT or HTML under a new name.

## Browse archives inside archives

Under **Settings / General**, choose how to open nested archives. Right-click **Open with** to override it once. The default browses the current tab. **Open with xdzip** sends a verified copy through the normal tab or window preference. The associated application follows the system default, which can also be xdzip.

Use the breadcrumb to jump back, or go up one level with Alt+Up (Command+Up on macOS). You can search, preview and extract files at each level. To edit in this tab, every level must be editable. Each inner archive must fit within 64 MiB before and after editing. XDZip verifies each level before replacing the outer file and returning to its folder.

Keep the original tab open. After an associated application edits a temporary copy (up to 64 MiB), choose Update, Ignore or Export. Updating requires confirmation and an unchanged source.

## Read images and CBZ comics

Open an image in the built-in viewer. It follows natural filename order (2 before 10) within the folder, or across the entire CBZ. Use the Left and Right keys or the wheel to turn pages, Ctrl+wheel to zoom in single-page mode, Home/End to jump and Space to toggle a four-second slideshow. F11 toggles full screen and Esc exits. Show thumbnails in the footer. Under **More / Reading mode**, choose one page, continuous scrolling, two pages or right-to-left reading.

In More, flip the image horizontally, inspect JPEG EXIF or compare images. The left image stays pinned as you browse on the right. Zoom is linked and export keeps the original. Enable CBZ progress in the reading mode menu. Opening the first page restores the page, zoom, layout and direction. Disabling recent history stops recording. Clearing history clears comic progress too.

## View the archive comment

Open a ZIP or RAR archive and choose **More / View archive comment** in the toolbar. You can select and copy the text. For a writable, ordinary ZIP, ZIP64 or ZIPX archive, edit the text and choose **Save**. Clear it and save to remove it. The limit is 65,535 bytes in UTF-8. Split, self-extracting, encrypted and large disk-indexed ZIPs, signed or derived packages, and RAR comments are read-only.

## Space analysis

Choose **More / Space analysis**. The treemap groups known original sizes by immediate parent folder or file extension. Select a tile to locate its largest file, or a row to select a specific file. Export the report as JSON. Low savings means a packed size of at least 90% of the original. Possible duplicates share a nonzero size and declared CRC32. Only two examples per group are shown. Compare their contents before removing anything.

## Compare files

Choose **More / Compare files** and select a baseline archive or local folder. The open archive is the current version. Files with the same relative path are paired in occurrence order. Quick comparison flags differences in size or comparable checksums. A matching checksum or a time difference alone leaves content unverified. Choose **Compare contents** to verify bytes and select a changed file to see available text changes. Choose all additions and changes, the current filter or checked files. Verify the count before extracting, copying to another tab, updating the baseline, saving a new archive or exporting JSON. Only added and changed files can be written. Filtering preserves checks.

## Dual pane and navigation

Open an archive and select **Dual pane** beside List and Grid, or press Ctrl+Shift+D. Single pane is the default. The right pane starts at another tab’s location or the folder containing the archive. Use either address menu to open an archive, a local folder or a copy of a tab’s location. You can browse nested archives or two folders of the same archive independently. Drag the divider to resize. A narrow window temporarily shows the original view. At the root of the outermost archive, choose Up to switch that pane to the local folder containing the archive.

Returning to a folder restores your position and valid selections. In a list or grid, type a name prefix to jump to an item. Repeat a letter to cycle through matches. Click the selection count to review selected items, or right-click empty space to clear the selection. Hover over shortened names to see them in full.

Press Ctrl+L to edit the active path, Tab to complete a folder, Enter to open it or Esc to cancel. Use paths from the current archive root or absolute system paths. Right-click the path to copy it or a parent. In dual view a highlight marks the active pane. Use the folder button to focus the destination after a transfer.

Right-click a tab to pin it in the current window. Closing other tabs or tabs to the right keeps pinned tabs. Press Ctrl+Shift+A to find a tab by name and Enter to open the first match.

In a local pane, double-click an item or press Enter. Folders and files with recognized archive extensions open in the current pane. Other files open in their system-associated app.

Select items and use the labelled transfer button, drag them across or press F5. Check the destination before confirming. Transfers keep the originals. Local copies stop at a name conflict and keep completed files. Direct copying between two views of the same archive is disabled. **Compare files** compares the two displayed folders recursively. With two local folders you can filter and export the report.

Open **More / Navigation and bookmarks**. Use Alt+Left and Alt+Right to revisit folders and searches. Save a location, including nested archives, then use the menu to rename or remove it. Ctrl+Shift+T reopens a closed tab. Startup restoration is optional and requires recent history. Passwords are never stored.

Drag headers to reorder columns and drag their edges to resize. Right-click a header to hide columns or reset the layout. Right-click a read-only path or focus it and press Enter to copy the full value or open a local folder if available.

## Checksums and manifests

Choose Checksums on the welcome page for local files. Right-click selected files or folders to calculate their digests, or use More to process the entire archive. Choose an algorithm, then copy a digest or save a new manifest. Verification looks up paths relative to the manifest folder or the archive root. When creating an archive, you can include a separate SHA-256 manifest with one record per volume.

## Recent archives and status bar

Use the star to add a favorite and the pin to keep an archive at the top of the recent list. Pinned items come first, then favorites. Within each group the most recently opened archive comes first. Under **Settings / Privacy**, turn on **Remember the last folder** to return to it when reopening an archive. If the folder is gone, the archive opens at its root. Nested archives do not change the saved folder.

The status bar shows the selection, the current list count, the packed percentage of original file sizes, packed bytes and free space on the outer archive’s volume at opening. Hover over the figures for details. Missing sizes and ratios with a zero denominator are unknown.
