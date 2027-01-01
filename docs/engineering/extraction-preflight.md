# Extraction preview

English | [简体中文](../zh-CN/engineering/extraction-preflight.md) | [繁體中文](../zh-TW/engineering/extraction-preflight.md) | [日本語](../ja-JP/engineering/extraction-preflight.md) | [한국어](../ko-KR/engineering/extraction-preflight.md) | [Français](../fr-FR/engineering/extraction-preflight.md) | [Deutsch](../de-DE/engineering/extraction-preflight.md) | [Español](../es-ES/engineering/extraction-preflight.md) | [Português (Brasil)](../pt-BR/engineering/extraction-preflight.md) | [Русский](../ru-RU/engineering/extraction-preflight.md)

Exclude extensions, replace existing files only or add missing files only. Remove leading folders or use a single folder. Entries with no remaining components are skipped. Flat output omits empty folders.

## Implementation and boundaries

Desktop preview and extraction share extension rules. Include-only mode requires at least one valid extension and omits unmatched files and empty directories. Switching presets clears approval for high compression ratios. Submission checks the destination identity again. Smart folders cannot be combined with custom output rules.

`xdzip-extract-plan` depends only on domain and metadata interfaces, without Qt, format parsers, or additional third-party dependencies. Input is a session snapshot, a set of physical EntryIds, and cancellation; output is only a bounded report, not paths usable for writing or a “safety approved” flag. `xdzip-runtime` holds the snapshot; Qt calls it through the worker-thread bridge.

With no selection, preview the entire archive. You can also select files and folders, including implicit folders. The expanded scope is limited to 100,000 records.

Preflight runs through the command/event service with bounded admission and independent cancellation. The runtime checks the open source identity before and after inspection. For disk-indexed ZIP, it loads the selected physical records and needed descendants from the index. Changing the selection, query or session clears the report. Results are estimates from recorded metadata. Preflight never decodes member payloads, reserves destination paths or authorizes writes.

For a confirmed large ZIP task, the output rules apply before sizing. The task rechecks the destination identity and free space before creating output. Decoded work and actual output are each capped at 64 GiB, with a 32 GiB file limit. ZIP input reads share a separate 65 GiB limit across attempts. Password failures do not restore the budget. Path, compression ratio, metadata, memory, cancellation and verification checks still apply.
Individual exclusions use physical entry IDs in the current session. They and custom conflict rules apply to this task only. Confirm again after refreshing. Merge or rename directories, and skip or rename non-replaceable items. Content mode compares verified staged data in chunks, skips identical files and safely replaces different files. Date mode replaces only when the source is still newer after subtracting a 14-hour time zone margin. Unknown dates are skipped.

## Rules performed

- Names must resolve to UTF-8, at most 4 KiB, 64 components, and 255 bytes per component; original names are not repaired or rewritten.
- Reject absolute paths, empty components, `.`, `..`, backslashes, colons, control/bidirectional controls, and trailing spaces/dots in components.
- Reject common Windows device names, including extension forms and superscript COM/LPT digits, conservatively applying a cross-platform portable-name subset.
- Report existing metadata warnings and use the record's payload and password capability flags. An encrypted record can report either a supported password requirement or unsupported encryption. A record with known size and an unsupported payload also reports a method finding. Preflight uses the metadata and capabilities projected by the reader. It does not decrypt, authenticate or decode the payload.
- Check exact duplicate names, collisions from Unicode lowercase comparison, parent-directory aliases differing in case, and file/directory conflicts in both insertion orders. An implicit parent directory may be supplemented by an explicit directory of the same name; duplicate explicit directory records still conflict.
- Report declared per-file size above 8 GiB, totals above 20 GiB and integer overflow. For ZIP records, a declared compression ratio above 1000:1 prompts review. Directory sizes do not count toward output bytes.

Unicode lowercase comparison is not full case folding or NFC/NFD filesystem equivalence. Any non-ASCII component adds a notice that destination filesystem equivalence and collision checks are still required. Even a report with no findings does not authorize output.

## Resources and failures

Check at most 100,000 snapshot records; selected/expanded names total at most 4 MiB. Comparison keys and original spelling stored in the collision index total at most 8 MiB, excluding container overhead. Component traversal depth is bounded, and cancellation is checked for each outer record. Reports count all findings, but at most 64 representative issues cross the bridge, containing only physical record IDs and stable reasons, not arbitrary archive error text.

Stale selections, foreign IDs, index limits, or cancellation return errors rather than partially successful reports. Overflowing totals display “Unavailable” rather than truncating to zero. Basic findings are only reported; they do not automatically overwrite, rename, ignore, or skip.

Unknown uncompressed sizes report the stable reason `unknown_size`. `declared_bytes=None` means an unknown total and is distinct from `Some(0)` for a known empty file. Unknown values do not fabricate total-size or unknown-method findings; actual integer overflow still produces a total-limit finding. Output tasks separately reject unknown-size records before decoding, staging, or password interaction.

## Desktop entry point

[Extraction preview](../user-guide/extract.md)  Choose a destination and output rules in the extraction window. Click **Preview** to review projected paths, conflicts, skipped and blocked entries. Preview creates no folders or files.

## Boundary with actual extraction

The estimate includes the full size of replacements and excludes filesystem overhead. Unavailable values appear as unknown. Extraction rechecks the source, destination and conflicts. Changes or interactive decisions can affect final paths. Custom output rules do not restore links. [Actual safe extraction](zip-safe-extraction.md)

## Window and result presentation

Preflight uses a shared operation window 491 logical pixels wide, with a body adapting to content, a maximum client-area height of 600, a scrollable long issue list, and an accessible fixed footer. Data and metadata-phase authorization boundaries are unchanged. See [preflight parameters](../../specs/visual/preflight-reference.json) for parameters and design source.

Preflight explanation placement was revised on 2026-10-15: move “This report checks metadata only…” to the end of the scrollable body using 12-point explanatory text. The footer no longer carries this explanation; it retains only the Back action and matches the height of a shared action-only footer at the same font size, independent of report length.
