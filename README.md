<p align="center">
  <img src="design/assets/brand/xdzip-128.png" width="80" height="80" alt="xdzip application icon">
</p>

<h1 align="center">xdzip</h1>

<p align="center">English | <a href="README.zh-CN.md">简体中文</a> | <a href="README.zh-TW.md">繁體中文</a> | <a href="README.ja-JP.md">日本語</a> | <a href="README.ko-KR.md">한국어</a> | <a href="README.fr-FR.md">Français</a> | <a href="README.de-DE.md">Deutsch</a> | <a href="README.es-ES.md">Español</a> | <a href="README.pt-BR.md">Português (Brasil)</a> | <a href="README.ru-RU.md">Русский</a></p>

<p align="center"><strong>Pack and unpack, a little simpler</strong></p>

<p align="center">xdzip is an open-source, cross-platform archive manager. Its Rust format implementations work without external extraction programs. Browse and search archives, extract selected files, work with encrypted and split archives, and modify entries in eligible formats.<br>It supports ZIP, 7z, RAR, TAR, CAB, ISO/UDF and more on Windows, macOS, and Linux.</p>

<p align="center">
  <a href="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml"><img src="https://github.com/xiaodaozhi/xdzip/actions/workflows/docs.yml/badge.svg?branch=main" alt="Continuous integration"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-Apache--2.0-blue.svg" alt="Apache License 2.0"></a>
</p>

<p align="center">
  <a href="#download-and-install">Download</a> / <a href="#using-xdzip">Using xdzip</a> / <a href="#format-support">Format support</a> / <a href="#build-from-source">Build from source</a> / <a href="docs/README.md">Documentation</a> / <a href="https://github.com/xiaodaozhi/xdzip/issues">Feedback</a>
</p>

![xdzip start page](docs/images/main-window.png)

## Download and install

For Windows 11 x64, search for **XDZip** in Microsoft Store. For direct downloads and the standalone CLI, choose your system on the [latest stable GitHub release](https://github.com/xiaodaozhi/xdzip/releases/latest).

| System | Supported scope | GitHub download |
| --- | --- | --- |
| Windows | Maintained versions of Windows 11, x86_64 | Per-user `setup.exe` or portable `.zip` |
| macOS | macOS 14 and later, Apple Silicon (arm64), Intel (x86_64) from v0.3.2 | `.dmg` or `.app.zip` application bundle |
| Linux | Ubuntu 24.04 LTS, x86_64, X11, glibc 2.39 or later | `.deb` package or `.tar.gz` runtime directory |

Desktop assets start with `xdzip-<version>-`. Standalone [CLI](#command-line) assets start with `xdzip-cli-<version>-`. Use `SHA256SUMS` on the release page to verify a direct download. The Windows GitHub installer is unsigned. The macOS download uses ad-hoc integrity signing and is not notarized. See the [installation guide](docs/user-guide/install.md) for how to launch each package and set file associations.

Microsoft Store handles updates for its edition and publishes independently of GitHub. For GitHub downloads, use **About xdzip** to check for updates. In-app installation is available to eligible Windows per-user installations, macOS apps installed in Applications, and Ubuntu DEB installations. Use a manual upgrade for portable copies. See [settings and updates](docs/user-guide/settings-and-updates.md) and the [support policy](docs/engineering/support-policy.md).

**Version note:** Features on this page describe the current source tree. Consult the release notes for the corresponding release package. Builds from source are experimental development versions.

## Using xdzip

Open an archive to browse its folders, search and sort entries, and select what to extract. Sorting keeps folders first in both directions. The interface offers list and grid views, file properties, ten interface languages in Settings, light and dark themes, and adjustable font size and density. The default language follows the system when supported and falls back to English (US). An ordinary single-file ZIP/ZIP64 can index up to one million records for browsing. Most other archive routes have lower limits. Extraction, whole-archive checks and modification have separate limits. See the [user manual](docs/user-guide/README.md) and [large archive indexing](docs/engineering/large-index.md).

- **Content preview:** Selecting one file automatically previews supported plain text, raster images, or static SVG in the visible properties card. macOS also supports HEIC/HEIF. Preview appears after the content is fully read and any checks provided by the format are complete, and it can be canceled. See [preview](docs/engineering/content-preview.md) for formats, sizes, and decoding budgets.
- **Extract and open:** Choose a destination and name-conflict policy, view progress, and request cancellation. Supported text and images open in built-in windows by default. Choose the opening method per type in Settings. An associated application opens a verified temporary copy.
- **Create and modify:** Create ZIP, TAR, TAR.GZ, GZIP, BZip2, TAR.BZ2, Brotli, TAR.BR, XZ, TAR.XZ, LZ4, TAR.LZ4, Zstandard, TAR.ZST, LZH and 7z archives, and UDF 1.02 / ISO9660/Joliet data images. Windows x64 can also create ZIP self-extracting files. Add, replace, move, rename, or delete entries in eligible regular single-file archives. You can also drag files out of the list or drag files in and confirm adding them. See the table below for formats and limits.
- **Check:** Test an entire archive in the background without writing files. The checks depend on the format. Formats such as TAR, ISO, UDF and Compound File (MSI) provide structure and readability checks without per-file content checksums. See [archive integrity checks](docs/engineering/archive-checking.md).
- **Multiple archives:** Open archives in new tabs by default or configure them to open in new windows. A login session shares the application process and tray; background tasks remain accessible from the task entry point after browser pages close.
- **File-manager actions.** Use **Show more options** for the classic Windows 11 menu in installed editions. The Store edition can also appear in the modern menu. On Ubuntu use Files (Nautilus) with the installed extension. On macOS enable the Finder extension in system settings or use the registered Finder Service. See [file-manager extraction](docs/user-guide/extract.md#from-the-file-manager).

`.DS_Store` files and `__MACOSX` and `_MACOSX` directories are excluded when creating archives or adding files. Extraction checks paths and destination authorization, handles name conflicts, and stages output; supported formats also verify content. Handling of special objects and links varies by format and platform. See the [safe extraction contract](docs/engineering/zip-safe-extraction.md).

## Format support

Use the table to check whether xdzip can open, create or edit an archive. “Modify” covers adding, replacing, moving, renaming or deleting entries in an existing archive. Read and check support depends on the actual contents, compression method and record type. Opening a file by suffix starts detection. For the detailed limits, see the [built-in format registry](docs/engineering/format-registry.md) and [integrity check guide](docs/user-guide/checks-and-tasks.md).

| Format | Browse, extract, and check | Create | Modify |
| --- | --- | --- | --- |
| ZIP and ZIPX/XPI/APK/IPA/CBZ candidates | Store, Deflate, Deflate64, Shrink, Reduce, Implode, DCL Implode, PPMd, Zstandard, BZip2, LZMA, XZ; admitted ZipCrypto, AES-128/192/256 and split profiles | ZIP with Store, Deflate, Zstandard, AES-256 and numbered volumes | Eligible ZIP/ZIPX archives using the listed methods |
| TAR, TAR.GZ (including `.tgz`) | Regular files and directories. GNU PAX sparse 0.0, 0.1 and 1.0, and old GNU sparse TAR entries are read as logical file bytes. POSIX TAR symbolic links can be restored on Linux and macOS when their targets resolve inside the selected files and directories. | Supported; TAR only packs files | Eligible regular single-file archives |
| GZIP (`.gz`) | One logical file, including concatenated GZIP members. TAR inside GZIP exposes a TAR tree. | One regular file, Deflate 0/1/6/9 | Not supported |
| BZip2 | One regular file, within stream and memory limits | 1/6/9 | Not supported |
| LZMA Alone, Lzip v1 | One regular file, within stream and memory limits | Not supported | Not supported |
| TAR.BZ2 | Regular files and directories | 1/6/9 | Eligible archives |
| TAR.LZMA, TAR.LZ | Regular files and directories | Not supported | Eligible archives |
| XZ, TAR.XZ (including `.txz`) | Declared checks, LZMA2, Delta/BCJ and concatenated streams | LZMA2 levels 1/6/9, XZ with one regular file | TAR.XZ |
| LZ4, TAR.LZ4 | Standard frames, independent/linked blocks, concatenation and declared checks | LZ4 levels 1/6/9, ordinary LZ4 with one regular file | TAR.LZ4 |
| Zstandard, TAR.ZST (including `.tzst`) | Standard frames, admitted windows, Huffman/FSE, repeat offsets and declared checks | Zstandard levels 1/6/9, ordinary Zstandard with one regular file | TAR.ZST |
| 7z | Passwords, encrypted filenames, solid archives, and numbered volumes | Encryption, solid archives, and numbered volumes | Eligible unencrypted, non-split archives |
| DEB | Common ar members, control/data TAR views, admitted GZIP/XZ/Zstandard/BZip2/LZMA profiles | Not supported | Not supported |
| LHA/LZH | Headers 0–3, Store, LH1–LH7, LZS/LZ5 and declared CRCs | LH5 levels 1/6/9, level-2 headers, regular files/directories | Eligible level-2 archives with member CRCs |
| [PMA](docs/engineering/pma-streams.md) | Level-0 PM0/PM1/PM2, exact CP/M framing and declared CRCs | Not supported | Not supported |
| [ARJ](docs/engineering/arj-streams.md) | Store and methods 1–4, validated headers and full member CRC-32, XOR | Not supported | Not supported |
| [ARC](docs/engineering/arc-streams.md) | Old/new Store and methods 3–9, exact framing and full member CRC-16 | Not supported | Not supported |
| [BH](docs/engineering/bh-containers.md) | `BH 05 07` ordinary members, method 8 raw Deflate, exact sizes and CRC-32 | Not supported | Not supported |
| [ALZ](docs/engineering/ace-alz-egg-format-sources.md) | Single-volume and lettered volumes using Store, raw Deflate and ALZ-modified BZip2, exact sizes and CRC-32, ZipCrypto | Not supported | Not supported |
| [EGG](docs/engineering/ace-alz-egg-format-sources.md) | EGG reads Store, raw Deflate, BZip2, AZO and LZMA blocks in non-solid archives, including ZipCrypto and AES-128/256, LEA-128/256 profiles. Open any part of a same-directory EGG volume set. XDZip follows linked IDs recorded in the volume headers. Solid groups support the same compression and password profiles when all encrypted portions share a password. | Not supported | Not supported |
| [PEA](docs/engineering/disk-image-archive-format-sources.md) | PEA 1.x single volume, UTF-8 names and PCOMPRESS0–3. Password support covers AES, Twofish and Serpent EAX at 128 and 256 bits, plus AES-128 HMAC-SHA1. Triple EAX also supports PBKDF2, scrypt and hybrid key derivation. | Not supported | Not supported |
| [Compound File (MSI)](docs/engineering/wim-msi-installer-format-sources.md#compound-file-and-msi) | Browse storages and extract raw streams. Check structure and readability. | Not supported | Not supported |
| [NSIS (`.exe`)](docs/engineering/wim-msi-installer-format-sources.md#nsis-and-other-sfx) | Browse, check and extract ordinary files from supported NSIS 3 Unicode installers. | Not supported | Not supported |
| ASAR | Stored files/directories, shared payload ranges and declared file/block SHA-256 | Not supported | Not supported |
| Z, TAR.Z (including `.taz`) | Unix compress LZW, 9–16-bit dictionaries and admitted CLEAR/alignment profiles | Not supported | TAR.Z |
| Brotli, TAR.BR | Ordinary RFC 7932 streams, 10–24-bit windows and all static dictionary transforms | 1/6/9 | TAR.BR |
| AES Crypt (`.aes`) | Versions 0–3, opening password, full ciphertext HMAC and version-specific length rules | Not supported | Not supported |
| UU/UUE, XXE | Traditional counted lines and admitted begin-base64 envelopes, including multiple members | Not supported | Not supported |
| RAR | Legacy, RAR5, and RAR 7 format extensions, including passwords, solid and split archives | Not supported | Not supported |
| [WIM](docs/engineering/wim-msi-installer-format-sources.md) | WIM and SWM, Store, 32 KiB XPRESS/LZX, LZMS and one or more solid LZMS packs in ESD. Image labels can include name, architecture and version. The desktop lists images first and loads directories on selection. Root search and verification use a paged index of up to 8,388,608 entries. Large indexes require private temporary storage. | Not supported | Not supported |
| VHD, VHDX, GHO | Fixed, dynamic and differencing VHD/VHDX with FAT, exFAT, NTFS (including LZNT1) or clean ext2, ext3 or ext4. Experimental GHO/GHS sector streams. Reads FAT and NTFS records in single and multi-partition dumps in stored, fast and high-compression Ghost 11.5.1 images, including numbered GHS spans. Enter the correct password to read supported Ghost 11.5.1 FAT and NTFS file records and numbered GHS parts directly. No Ghost installation, WSL2 or intermediate VHD is needed. The reader also supports unencrypted NTFS file records in the tested Norton Ghost 2003 layout. | Not supported | Not supported |
| CAB | Store, MSZip, Quantum, LZX, and volumes in the same directory | Not supported | Not supported |
| ISO | ISO9660, Joliet and Rock Ridge | ISO9660 + Joliet data image | [XDZip ISO9660/Joliet](docs/engineering/iso-creation.md) |
| UDF | UDF | UDF 1.02 | Not supported |
| ZIP SFX | Validated ZIP self-extracting archives | Windows x64, Store/Deflate, `.sfx.exe` | Not supported |

- ZIP reading supports traditional ZipCrypto and WinZip AES-128/192/256. ZIP encryption protects content, and filenames remain visible. Split archives can be read using `.zip.001`, PKZIP `.z01`, and related naming conventions; creation uses numbered volumes. See [password extraction](docs/engineering/password-extraction.md) and [opening split archives](docs/engineering/archive-opening.md).
- ZIP defaults to Deflate. Select **ZIP (Zstandard)** or use `--method zstd` for method 93. The recipient needs a compatible reader. ZIP SFX supports Store and Deflate only.
- Standalone LZMA Alone and Lzip v1 are read-only. LZMA has no content checksum; testing establishes structure, sizes and readability. See the [stream contract](docs/engineering/single-file-streams.md) for suffixes, members, memory limits and admission.
- XZ verifies each declared content check; streams declaring None provide structure/readability checks only. ZIPX reads the listed ZIP methods, including WavPack for lossless WAV and PPMd I with restart or cut-off restoration. Edits retain the compressed data and method of kept ZIP/ZIPX records. New entries use Deflate.
- Modifying a 7z archive streams retained and added files into a new archive. The limits are 8 GiB per file and 20 GiB per task. Eligible AES-256 ZIP (AE-2) and 7z archives using one password retain their protection during edits. Eligible numbered archives can be edited as a new set while the original stays read-only. See [archive modification](docs/engineering/archive-transfers.md).
- RAR and CAB are read-only. [ISO creation](docs/engineering/iso-creation.md) supports ordinary files and directories, single volume, files smaller than 4 GiB and Joliet names of at most 64 UCS-2 characters per component. Only ISO images that match the XDZip ISO9660/Joliet data layout can be edited. Other ISO images and existing UDF images stay read-only. Reading an image never mounts or executes it. See the [RAR contract](docs/engineering/rar-format-sources.md) and [format backend contract](docs/engineering/native-codecs.md).
- [Owned SFX creation](docs/engineering/sfx-creation.md) produces a standalone Windows x64 ZIP extractor without Qt or installed xdzip. It selects a destination, handles conflicts and supports cancellation, and never runs extracted files. Passwords, volumes and automatic launch commands are unavailable. Generic `.exe` files remain outside file associations.
- DEB exposes `members/`, `control/` and `data/` as export views. Extracting all includes raw members and expanded content; no installation or script execution occurs. Control accepts none/GZIP/XZ/Zstandard, data additionally BZip2/LZMA. Checks validate container readability and declared checks, without package authentication. See the [DEB contract](docs/engineering/deb-containers.md).
- Z and TAR.Z checks cover structure and readability without checksums. Standalone Z creation and damaged legacy-stream repair are unavailable; see the [Unix compress contract](docs/engineering/compress-streams.md).
- UU/UUE and XXE validate structure and readability without checksums. Header paths and modes grant no output or execution authority; GNU encoded filenames and multipart repair are outside the admitted [text envelope profile](docs/engineering/text-envelopes.md).
- Opening or extracting read-only ASAR does not launch its application. External `unpacked` data and declared links are visible but unsupported; no adjacent directory access or executable-mode restoration is granted. Optional hashes detect corruption, and hashless records provide structure/readability only. See the [ASAR contract](docs/engineering/asar-containers.md).
- Open supported NSIS installers through the file picker. XDZip reads their files as inert archive data and verifies the installer CRC when present.
- LHA/LZH creation uses LH5 and UTF-8 names with level-2 headers. Legacy Windows tools may display these names using their old code page. Eligible level-2 archives can be modified. Legacy names are decoded before separators, and present CRCs are verified during actual decoding; ancient members without CRC provide structure/readability only. Passwords, volumes and repair profiles are not admitted. PMA has a separate read-only profile. See the [LHA contract](docs/engineering/lha-containers.md).
- ARJ is read only. Binary and legacy text members deliver the archive's CRC-covered bytes without platform newline conversion. Volumes, recovery/security profiles, links and special objects are not admitted. Unknown methods remain visible and prevent whole-archive check success.
- ARC remains read only. To read ARC Garble with an ASCII password, pass `--password-stdin` to `xdzip test` or `xdzip extract`. Without that option, the reader checks the data as ordinary ARC. [ARC](docs/engineering/arc-streams.md)
- BH reading supports the `BH 05 07` method-8 raw Deflate profile. It excludes unknown methods, encryption, directories, volumes, trailers and SFX prefixes.

- You can test an entire disk-indexed ZIP or extract selected regular files within the task limits. Editing remains unavailable. [large archive indexing](docs/engineering/large-index.md)
- Ordinary GZIP and ZIP-derived XPI/APK/IPA/CBZ candidates follow the [single-file stream contract](docs/engineering/single-file-streams.md). Legacy filename encodings are detected where possible, but short names and mixed encodings cannot be identified uniquely in every case; see [filename encoding](docs/engineering/filename-encoding.md).

- AES Crypt requires an opening password before metadata is published. All ciphertext MACs must pass; versions 0–2 leave the final length modulo unauthenticated, and extensions grant no authority. See the [AES Crypt contract](docs/engineering/aescrypt-envelopes.md).

- Brotli and TAR.BR require complete content validation during weak discovery and have no checksum. The Brotli writer uses a 64 KiB window, uncompressed meta-blocks and backward references. Output can grow. Eligible TAR.BR archives can be edited. Shared dictionaries and large-window extensions are outside the admitted [Brotli profile](docs/engineering/brotli-streams.md).

## Command line

The standalone CLI runs without Qt or a graphical session. It lists, extracts, creates, adds to and tests archives, and supports JSON output. Unpack the `xdzip-cli-<version>-` asset and run `./bin/xdzip --help` on macOS or Linux, or `.\bin\xdzip.exe --help` in Windows PowerShell. Keep the bundled worker alongside the executable. The [CLI quick start](docs/integration/README.md) covers first commands and installation on PATH. You can also build from source:

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/cli.py build
python3 scripts/cli.py test
build/cli/bin/xdzip --help
build/cli/bin/xdzip list archive.zip --json
build/cli/bin/xdzip list archive.zip --include "*.txt" --jsonl
build/cli/bin/xdzip batch jobs.jsonl
build/cli/bin/xdzip volumes data.zip.002 -C output
build/cli/bin/xdzip volumes data.7z.001 -C output --volume-size 10MiB
build/cli/bin/xdzip recover damaged.zip --json
build/cli/bin/xdzip extract archive.zip -C output
```

On Windows, use `python` and add `.exe` to the executable name. Running on Linux requires system OpenSSL 3 and certificates. Building also requires `libssl-dev` and `pkg-config`. See the [CLI guide](docs/engineering/command-line.md) for passwords, non-interactive use, exit codes, command installation, and update limits.

## Build from source

The desktop interface uses Qt Quick/QML, connected to the Rust core through a thin C++ layer. Format, query, and task logic are independent of Qt. The 7z, RAR, CAB, ISO and UDF readers and the 7z writer use isolated worker processes; ISO creation runs in the Rust host. The standalone Windows SFX uses system dialogs without Qt.

Project documentation is in `docs/`; visual parameters, terminology, and dependency lists used by generators and checks are in `specs/`; high-fidelity designs are in `design/hifi/`.

Install Python 3.10+, Git, CMake 3.24+, Ninja, rustup, and your platform compiler/SDK, then obtain the source and build it. If you already cloned it for the CLI steps above, start with `prepare`:

```sh
git clone https://github.com/xiaodaozhi/xdzip.git
cd xdzip
python3 scripts/desktop.py prepare --install-rust --install-qt
python3 scripts/desktop.py doctor
python3 scripts/desktop.py build
python3 scripts/desktop.py test
```

On Windows, use an MSVC x64 development environment. On macOS, use a native Apple Silicon terminal and Xcode Command Line Tools. The default Qt 6.8.2 toolchain is in `build/toolchain/`; pass `--qt-prefix` if you already have Qt. See the [developer build guide](docs/engineering/developer-build.md) for dependencies, launching, packaging, and verification. The CLI and desktop builds use separate entry points. The desktop build also includes a private CLI whose command entry point must be explicitly enabled.

Development packages are not official releases. Windows and Linux development artifacts may also be downloaded from successful manual runs of the [Qt components workflow](https://github.com/xiaodaozhi/xdzip/actions/workflows/qt-components.yml). Daily CI does not automatically produce development packages.

## Documentation and contributing

| Topic | Start here |
| --- | --- |
| Desktop use and scripting | [User manual](docs/user-guide/README.md), [command-line integration](docs/integration/README.md) |
| Product design and implementation | [Technical reference](docs/reference/README.md) |
| Privacy and data handling | [Privacy Policy](PRIVACY.md), [Chinese version](PRIVACY.zh-CN.md) |
| Build and contribute | [Contributor guide](docs/contributing/README.md) |
| Changes and planned work | [Changelog](CHANGELOG.md), [GitHub Issues](https://github.com/xiaodaozhi/xdzip/issues) |
| Contributing | [Contributing guide](CONTRIBUTING.md), [code of conduct](CODE_OF_CONDUCT.md) |
| Project policy | [Governance](GOVERNANCE.md), [security](SECURITY.md) |

Feedback and contributions are welcome. When reporting a bug, include the version or commit, system and architecture, reproduction steps, and actual results. Generate your own samples and avoid including sensitive information. Report security issues privately through [Report a vulnerability](https://github.com/xiaodaozhi/xdzip/security/advisories/new).

## License

Original project content is licensed under the [Apache License 2.0](LICENSE); see [COPYRIGHT](COPYRIGHT). Qt, codecs, fonts, and other dependencies are subject to their own licenses; see the [license documentation](docs/engineering/licensing.md) for sources and notices. Official releases do not provide a separate corresponding-source archive; see [source delivery](docs/engineering/source-delivery.md). This policy does not change applicable source, relinking, or notice obligations. Each release candidate still requires its own review; historical records are in [#4](https://github.com/xiaodaozhi/xdzip/issues/4) and [#53](https://github.com/xiaodaozhi/xdzip/issues/53).
