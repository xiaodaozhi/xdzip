# Split-volume reading and temporary opening

English | [简体中文](../zh-CN/engineering/archive-opening.md) | [繁體中文](../zh-TW/engineering/archive-opening.md) | [日本語](../ja-JP/engineering/archive-opening.md) | [한국어](../ko-KR/engineering/archive-opening.md) | [Français](../fr-FR/engineering/archive-opening.md) | [Deutsch](../de-DE/engineering/archive-opening.md) | [Español](../es-ES/engineering/archive-opening.md) | [Português (Brasil)](../pt-BR/engineering/archive-opening.md) | [Русский](../ru-RU/engineering/archive-opening.md)

Desktop file selection, shell requests and the CLI feed the same Rust source-opening rules. The host resolves any allowed volume set, captures source identity and probes the authorized bytes. The selected backend then supplies [browse metadata](readonly-browser.md), sometimes through the [isolated format worker](native-codecs.md). Opening a member creates a verified temporary copy for the selected viewer or associated application. Use a separate [integrity check](archive-checking.md) to verify the archive as a whole.

When opening a `.zip` file, the desktop app offers repair only if the runtime identifies a single-volume ZIP of at most 4 GiB with an invalid directory structure. Confirmation starts a read-only scan of that file. Saving still requires choosing a destination. Permission errors, password problems, missing volumes, resource limits and unsupported formats keep their usual handling. Nested opens and the CLI do not trigger the prompt.

If an apparent TAR header fails the full structural scan, format detection uses the same ordered candidates and shared input budget as an unrecognized source. Standalone LZMA is a final option only when neither a TAR header nor a valid ZIP self-extracting archive has been identified.

On Windows, extraction and temporary opening preserve the source archive's Windows origin zone (Mark of the Web). For split archives, the highest zone on any authorized volume applies. XDZip writes the zone to the private output before publishing it. If the destination cannot store a required marker, the file is not published.

## Browse archives inside archives

The desktop app checks the selected member before opening its private copy. The active path allows up to eight nested archives totaling 8 GiB. Temporary paths stay out of recent files. Extraction defaults to the outer archive’s folder and protects all ancestor volumes. Failed opens leave the parent view in place. The regular temporary file retention rules apply.

To edit in this tab, every level must be editable. Each inner archive must fit within 64 MiB before and after editing. XDZip verifies each level before replacing the outer file and returning to its folder.

The read-only viewer uses EXIF orientation and reads adjacent pages on demand, without preloading encrypted entries. It skips images over 16 MiB in the sequence. Above 100,000 entries, 4,096 eligible images or 1 MiB of image paths, only the selected image opens.

The editor reads UTF-8 and UTF-16 with optional BOMs, GB18030, Big5, Shift_JIS and Windows-1252. Lossy writes are blocked. Above 16 MiB, text stays read-only. Literal search crosses pages, while regular expressions match within each 512 KiB page. JSON formatting accepts up to 1 MiB of UTF-8 and changes only whitespace. Change review shows the changed region, limited to 256 lines per side and 512 characters per line. Hex view reads 4 KiB of saved bytes at a time.

Timestamp scans cache per-page ranges to the second. Byte queries accept up to 4096 bytes. Both scans are cancellable. EXIF fields are limited to orientation, manufacturer, model and date. Comic history is off by default and stores only source and page digests, positions and preferences for up to 100 books. If the source or page identity changes, the requested page stays open.

## Split ZIP

The read layer supports numbered continuous byte streams such as `name.zip.001`, `.002`, and PKZIP volumes such as `name.z01`, `.z02`, and final `name.zip`. Any volume may be used as the open entry point. Volumes must be in the same directory with consecutive names, at most 1,024 volumes; missing volumes, links, and special files are rejected. Extensions are used only to discover adjacent volume sets. The actual container is probed from source bytes and fully scanned by its backend.

When the ZIP64 classic disk number is 0xFFFF, first discover the actual volume set using the bounded total-volume count in the adjacent locator. Do not mistake the placeholder for 65,535 missing volumes. This discovery does not replace full end-record and directory validation.

The Rust host holds the identity, length, and modification time of every volume. Logical input reads across volumes on demand without combining the entire archive. PKZIP disk-relative offsets are converted into a bounded single-volume central-directory view. The existing codec continues to check the directory, local headers, CRC, password authentication, and extraction quotas. Revalidate all source volumes on each use and before commit; any change stops the task. All source-volume identities are protected from output overwrite.

PKZIP normalization handles only admitted central records and does not support the central-directory digital-signature end record. This rejection does not mean signature verification failed. A regular single-volume archive can read that record within bounds but does not verify its cryptographic signature and refuses modification to avoid discarding or damaging unknown metadata during relocation.

Acceptance covers numbered volumes, PKZIP, ZIP64, headers and payloads spanning volumes, missing or nonconsecutive volumes, source replacement, invalid disk numbers, Chinese names, and regular single-volume regression.

## 7z and RAR volumes

Numbered 7z volumes use continuous byte streams such as name.7z.001 and .002. RAR uses name.partN.rar or legacy names such as name.rar and name.r00, preserving each physical RAR volume boundary when passing the volumes to the isolated Rust RAR reader. Both locate a same-directory volume set from any existing part. Limits are 1,024 volumes and 100,000 directory-discovery entries. Missing volumes, conflicting name numbers, links, and reparse points are explicitly rejected.

Rust retains each volume handle's identity, length, and timestamps and declares authorized boundaries to the native adapter through ReadSource::volume_lengths(). The native process can request that the host read only authorized ranges; changing volumes does not accept arbitrary host paths from the archive. All volumes participate in source revalidation and output-overwrite protection. A change to the first or any later volume stops the task.

7z and RAR filename encryption may require a password during opening. When ordinary Open returns password_required, no index is published. Qt reuses the password window and resubmits the original selected file and bounded secret with OpenWithPassword; a wrong verification value returns wrong_password. After success, the password is held only by the session and its admitted tasks. Closing the session releases its copy; it is not written to settings or recovery records.

## CAB volumes

CAB volume names come from headers and can be any valid filenames; numbered-volume byte concatenation rules do not apply. The next reference advances one volume at a time. A logical previous reference may point to an earlier volume where a continued file first appeared rather than the immediately preceding one; existing samples may also use adjacent previous references. From any user-selected volume, Rust follows logical previous references backward, then discovers the complete same-directory set forward. After validating set identity, consecutive volume order, and identities, it freezes each volume's length and original name. The decoder verifies all file fragments; a non-adjacent previous volume must be the actual starting volume of a continued file. Limits are 1,024 volumes and 100,000 same-directory discovery entries. Missing, incorrect, cyclic, duplicate-identity, absolute-path, directory-separator, parent-escape, link, and reparse-point cases are rejected. An opened subset is not published as a complete archive.

Worker volume-change callbacks may select names only from this authorized set; each volume provides its own bounded stream. All volumes participate in source revalidation before tasks and file commits and in output-overwrite protection. Native-handler warnings or missing-volume results cannot become a successful index. Single-volume and split CAB archives are read-only.

## Double-clicking regular files

Double-click, Enter and the context menu’s **Open** command share the same file type check as **Open with built-in app**. Known unsupported types go directly to the associated application. Files with no extension or an unrecognized name can still be checked for text.

The built-in text editor and image viewer each run in a separate process. Windows of the same type share a process across tabs. The browser handles passwords, archive reads and saving changes. A viewer process can start in the background and exits after two minutes without an open document.

The independent editor and viewer use this verified output. Text is classified by content, including extensionless UTF-8 and BOM-marked UTF-16. Text over 16 MiB is paged with cross-page search. Eligible edits replace one entry through the same verified archive transaction as other archive updates. Export publishes a copy to the selected file and protects the source volumes. The associated application receives the last saved content. The editor preserves nonbreaking spaces and Unicode line separators. Files containing the Unicode paragraph separator U+2029 open read-only and can be exported with their original bytes.

Double-clicking a directory still enters it. Double-clicking a regular file submits a background extraction task containing only that physical entry, outputting to a randomly named directory in the user's private cache. Links and special objects cannot be opened through this entry point. Password, CRC, authentication, cancellation, and application-level serial heavy-task admission still apply; the user need not select an extraction destination.

When opening with the system, invoke the association after successful output using a local file URL, without a command interpreter. Automatically hide the corresponding task-progress window only if the system accepts the open request. Extraction failure, cancellation, or system refusal leaves it visible with a readable error. System acceptance does not mean the external application has finished reading the file; the temporary file cannot be deleted when the request is sent.

Temporary directories use unpredictable 128-bit random names, with payload and identity marker separated. The output payload directory allows access only to the current user and trusted system principals. On Windows, set a protected DACL through the held handle only on an empty directory exclusively created for this operation, and recheck before writing plaintext; do not modify shared permissions on a user-selected directory. POSIX uses 0700 and checks inherited macOS ACLs. Refuse output if permissions cannot be ensured; see the [Win32 DACL API](https://learn.microsoft.com/en-us/windows/win32/api/aclapi/nf-aclapi-setsecurityinfo).

Do not clean while a lock is held. Retain completed output for at least seven days, then clean expired unlocked directories during a later temporary open. The cache retains at most 256 entries and explicitly refuses at the limit; each scan is limited to 4,096 entries. Cleanup validates private permissions, markers, and names and does not traverse links.

Keep the original tab open. After an associated application edits a temporary copy (up to 64 MiB), choose Update, Ignore or Export. Updating requires confirmation and an unchanged source.

Temporary-file cleanup is limited to the application-created private cache; it does not scan or delete user extraction directories. Acceptance covers automatic hiding on success, retaining windows on failure, cancellation, password retries, duplicate filenames, Unicode and special characters, task routing after page closure, temporary-directory safety, and exit cleanup policy.

Read-only [Brotli/TAR.BR](brotli-streams.md) admission validates headerless candidates completely before publishing rows, shares the Brotli/LZMA candidate-read ledger, preserves strong source and valid TAR/ZIP discovery priority, and never downgrades damaged decoded TAR to an ordinary stream.

[LHA/LZH](lha-containers.md) proposals require complete bounded header/name validation before publication, including a single-zero empty archive. Weak LHA, Brotli and LZMA proposals share one actual-read ledger. Strong valid container discovery retains priority; complete LHA admission can disambiguate an invalid raw TAR marker. No password, volume or repair profile is admitted.

[PMA](pma-streams.md) uses the same shared weak-probe ledger and complete metadata admission, with an exact zero terminator and optional bounded CP/M fill. Level-0 PM0/PM1/PM2 content is supported; unknown methods remain visible but unsupported. A padded empty CP/M container identifies PMA; an indistinguishable one-byte zero terminator retains the earlier LZH choice. No creation, password, volume, modification or repair profile is admitted.

Open any member of a complete numbered ZIP or 7z set (starting at .001) or a supported PKZIP set (.z01 through .zip). In More, choose “Join or re-split volumes”. XDZip checks all entries, normalizes PKZIP offsets and preserves the compressed data and encryption. For RAR or CAB use format conversion when available.

For a recognized local archive, confirm the proposed extension to rename and reopen without replacing an existing file. Split sets, nested files and ambiguous formats are excluded. Choose Types and risks from Space analysis or a file’s context menu. This read-only check compares names with up to 512 header bytes. A report tries up to 64 files within a 16 MiB source budget and shows up to 128 entries, warnings first. Encrypted or unreadable content stays unchecked. A signature neither verifies integrity nor establishes safety.

## Diagnostics and recovery

After a failed open, check the volume list. Only proven gaps are marked missing. The last volume may be unknown. Rescanning opens the original selection again without renaming files. Copied diagnostics contain a code and guidance, with no filenames, paths or passwords. When output and staging space runs low, supported desktop streams pause before writing. Free space and recheck to continue. If space is unknown, writing can still fail. A phase that cannot pause stops safely on insufficient space. Retry only unfinished extraction items when offered.
