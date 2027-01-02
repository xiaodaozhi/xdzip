# WIM, MSI, and installer format sources and licenses

English | [简体中文](../zh-CN/engineering/wim-msi-installer-format-sources.md) | [繁體中文](../zh-TW/engineering/wim-msi-installer-format-sources.md) | [日本語](../ja-JP/engineering/wim-msi-installer-format-sources.md) | [한국어](../ko-KR/engineering/wim-msi-installer-format-sources.md) | [Français](../fr-FR/engineering/wim-msi-installer-format-sources.md) | [Deutsch](../de-DE/engineering/wim-msi-installer-format-sources.md) | [Español](../es-ES/engineering/wim-msi-installer-format-sources.md) | [Português (Brasil)](../pt-BR/engineering/wim-msi-installer-format-sources.md) | [Русский](../ru-RU/engineering/wim-msi-installer-format-sources.md)

This page describes technical references, licensing restrictions, and requirements for supporting WIM, MSI, and installer formats. References stay in `build/toolchain/references` or link to public specifications; none is a product dependency.

## WIM

- Reference implementation: `ebiggers/wimlib`, commit `cd5e231c348c255ae5088873b5a66ee0eb96fa07`.
- The repository offers GPLv3+ for the project and a conditional LGPL-2.1+ choice for the library portion. The LGPL choice is conditional on third-party dependencies such as `libntfs-3g` not forcing GPL terms.

WIM and SWM, Store, 32 KiB XPRESS/LZX, LZMS and one or more solid LZMS packs in ESD. Image labels can include name, architecture and version. The desktop lists images first and loads directories on selection. Root search and verification use a paged index of up to 8,388,608 entries. Large indexes require private temporary storage.

**VHD, VHDX, GHO**

Fixed, dynamic and differencing VHD/VHDX with FAT, exFAT, NTFS (including LZNT1) or clean ext2, ext3 or ext4. Experimental GHO/GHS sector streams. Reads FAT and NTFS records in single and multi-partition dumps in stored, fast and high-compression Ghost 11.5.1 images, including numbered GHS spans. The reader also supports unencrypted NTFS file records in the tested Norton Ghost 2003 layout.

Open the first `disk.gho` beside `disk001.ghs` or `disk0001.ghs`. FAT short names prefer GBK and fall back to CP437. The attributes column shows image details. For differencing disks, use `disk.parent.vhdx` or set `XDZIP_VHD_PARENT` to a file name in the same folder. Otherwise XDZip checks up to 1024 siblings for a unique matching ID. VHD follows the same rules. Chains are limited to 1024 layers. VHDX replay can extend the in-memory view only. Diagnostics can select an external parent by absolute path. Automatic lookup stays local and every ID must match. Use `XDZIP_VHD_PARENTS` for a list in chain order separated by the system path separator. VHD and VHDX load directories on demand. A damaged filesystem may leave other partitions readable. Test the whole image to check all partitions.

You can also open a numbered GHS or SWM part next to its primary. To supply renamed parts or parts in other folders, set `XDZIP_IMAGE_PARTS` to all absolute paths in order, separated by the system path list separator. Open the first path. The reader checks the headers and order again. The Attributes column shows available volume labels and parent counts. Individually damaged FAT or NTFS entries may show warnings while healthy files remain readable. For supported Ghost NTFS records with named streams, verification covers all allocated streams and extraction writes only the unnamed stream.

Enter the correct password to read supported Ghost 11.5.1 FAT and NTFS file records and numbered GHS parts directly. No Ghost installation, WSL2 or intermediate VHD is needed.

For other layouts, Diagnostics or the script below can use a licensed DOS Ghost and FreeDOS 1.3 on Linux or Windows with WSL2. Protect the new unencrypted VHD. At 4 GiB or more of combined input, install NTFS-3G. The staging disk with overhead must fit below 2 TiB.

Linux / WSL2, Python 3.10+, QEMU x86, mtools, dosfstools. Ghost 11.5.1 DOS, FreeDOS 1.3.

```sh
python3 scripts/import-ghost.py disk.gho new.vhd --size-mib 4096 --protected --boot boot.img --ghost GHOST.EXE
```

Set `--size-mib` to the disk or partition capacity, not the compressed size. Use `--partition 2 --partition-type ntfs` if partition 2 uses NTFS. Supply each GHS in order with `--span`. Allow private temporary space for the input media. Keep the output in a trusted directory on a filesystem that supports hard links.

VHD, VHDX and GHO support up to 8,388,608 indexed entries. Pages share a 4 GiB temporary index budget. Each scan can read up to 8 GiB of metadata. NTFS streams the master file table and limits the memory held for live records. A complex image can reach a budget earlier. Selection limits still apply. WIM resources are checked with SHA-1 on read. No mounting or writeback.

## Compound File and MSI

- Microsoft [MS-CFB] is the primary public specification: https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b . The page publishes PDF/DOCX revisions and an Intellectual Property Rights notice that permits implementation of the described technology, while patent licenses remain governed by the applicable Microsoft programs.
- A CFB reader needs sector/FAT/DIFAT allocation, directory red-black tree traversal, mini-stream allocation, stream-size bounds and cycle detection before any MSI-specific interpretation.

A standalone CFB metadata reader is technically feasible and is now implemented as the `xdzip-codec-cfb` read-only slice. It validates CFB 3.0/4.0 headers, including the 512-byte and 4096-byte sector bases, FAT/DIFAT chains, directory tree, mini-stream allocation, stream-size bounds and cycles before exposing storage and stream rows. Raw stream copying is available only after the immutable metadata snapshot matches. MSI tables, embedded cabinets, custom actions and transforms remain outside the contract: there is no installer execution, custom-action interpretation, package installation or write-back, and the `.msi` suffix grants no execution authority. The fixture and runtime evidence are automated in the codec and runtime tests.

## NSIS and other SFX

- NSIS reference source: `kichik/nsis`, commit `a96303eae3115221471bb127fa916a13d8bf9ecd`.
- Its `COPYRIGHT` records zlib/libpng for most source and the zlib compressor, bzip2 for the bzip2 module, and Common Public License 1.0 for the LZMA module.
- NSIS files are executable installers with script and embedded payload semantics. A parser must stay below the execution boundary, bound header and payload spans, and keep compression methods separate from installer behavior.
- The public source defines the fixed `firstheader` record: `flags`, `0xDEADBEEF`, `NullsoftInstallSystem` signature words, `length_of_header` and `length_of_all_following_data`. XDZip validates this record and parses supported headers and file records without running the PE startup code.

XDZip reads ordinary file records from standard NSIS 3 Unicode installers. Store, Deflate, NSIS BZip2 and LZMA are supported, including solid Deflate, BZip2 and LZMA. The reader verifies the physical range and the installer CRC when present. NSIS Deflate accepts stored blocks with or without `NLEN`. `$INSTDIR` maps to the archive root. `$EXEDIR`, `$TEMP` and `$PLUGINSDIR` are literal archive folders and never resolve to system paths. Unresolved paths get numbered names under `NSIS/entries`. Repeated file instructions remain separate entries. Layouts outside this profile can still expose a bounded `NSIS/firstheader` row. Static extraction has an input budget of 64 MiB and a decoded-data budget of 128 MiB. Installer code and files are treated as data. Open an installer through the file picker or CLI.

## Admission gates

1. Pin source revisions and license text hashes before using a reference tool.
2. Create complete, redistributable fixtures for each admitted container and compression method; a header-only sample is insufficient.
3. Keep CFB/WIM/NSIS parsing independent from Qt and from installer, mount, registry or script execution APIs.
4. Add runtime, CLI and desktop entries only after exact physical identity, duplicate entries, cycle bounds, cumulative input/work/output limits, cancellation, source mutation and terminal failure tests pass.
5. Keep GPL/LGPL/CPL reference components in build/toolchain unless a separate dependency and license decision explicitly changes the product policy.
